//! The simulated network: each connection, frame and answer between nodes, one step at a time.
//!
//! The transport's promises are the only ones made here. A frame on a live connection arrives, an
//! answer on a live connection arrives, and a dead peer shows only when the connection breaks,
//! which a schedule decides. A frame already sent can still arrive after its connection broke,
//! because the receiving node may have read it first.
use std::collections::{BTreeMap, BTreeSet};
use temperd_messaging::router::Output;
use temperd_messaging::wire::{Answer, Envelope, envelope};
use temperd_ownership::Process;

/// One direction of connection: who opened it, to whom.
pub type Link = (u64, u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Opening,
    /// To this process, which can die with the connection left standing until someone notices.
    Open(Process),
}

#[derive(Clone, Debug)]
struct Connection {
    from: Process,
    state: State,
    generation: u64,
    /// When keepalive gives up on this connection, if its peer has stopped answering.
    stalled_until_ms: Option<u64>,
}

/// A frame on its way to a node.
#[derive(Clone, Debug)]
pub struct Frame {
    pub link: Link,
    pub from: Process,
    pub to: Process,
    pub generation: u64,
    pub envelope: Envelope,
    /// A second copy of a frame.
    pub copy: bool,
}

impl Frame {
    /// The entry this frame's wake names, if it carries a wake.
    #[must_use]
    pub fn wake_entry(&self) -> Option<String> {
        entry_of_wake(&self.envelope)
    }
}

fn entry_of_wake(sent: &Envelope) -> Option<String> {
    match &sent.kind {
        Some(envelope::Kind::Wake(entry)) => Some(String::from_utf8_lossy(entry).into_owned()),
        _ => None,
    }
}

/// The actor and the entry of the wake this output sends, if it sends one.
#[must_use]
pub fn wake_sent(output: &Output) -> Option<(String, String)> {
    let Output::Transmit { envelope, .. } = output else {
        return None;
    };
    entry_of_wake(envelope).map(|entry| (envelope.actor.clone(), entry))
}

/// A frame the receiving node read, and where its answer goes.
#[derive(Clone, Copy, Debug)]
struct Stream {
    from: Process,
    /// The node that read the frame.
    reader: u64,
    generation: u64,
    sequence: u64,
}

#[derive(Clone, Debug)]
pub struct WaitingAnswer {
    pub to: Process,
    /// The node that answered.
    pub by: u64,
    pub sequence: u64,
    pub answer: Answer,
}

#[derive(Debug, Default)]
pub struct Net {
    connections: BTreeMap<Link, Connection>,
    pub frames: BTreeMap<u64, Frame>,
    streams: BTreeMap<u64, Stream>,
    pub answers: BTreeMap<u64, WaitingAnswer>,
    answer_generation: BTreeMap<u64, u64>,
    /// Connections that have not broken.
    live: BTreeSet<u64>,
    next_generation: u64,
    next_frame: u64,
    next_stream: u64,
    /// These nodes reach no others, and the others reach none of them.
    split: BTreeSet<u64>,
    /// Links whose keepalive runs out because of the split, if it lasts.
    split_stalled: BTreeSet<Link>,
    /// Frames that wait, with when they may go on, on global time.
    held: BTreeMap<u64, u64>,
}

impl Net {
    pub(super) fn open(&mut self, from: Process, peer: u64) {
        self.next_generation += 1;
        self.connections.insert(
            (from.node, peer),
            Connection {
                from,
                state: State::Opening,
                generation: self.next_generation,
                stalled_until_ms: None,
            },
        );
    }
    /// The connection is open to `to`, or the attempt failed. Returns who asked.
    pub(super) fn opened(&mut self, link: Link, to: Process) -> Result<Process, String> {
        let c = self
            .connections
            .get_mut(&link)
            .ok_or("no such connection")?;
        if c.state != State::Opening {
            return Err("this connection is already open".into());
        }
        c.state = State::Open(to);
        self.live.insert(c.generation);
        Ok(c.from)
    }
    pub(super) fn open_failed(&mut self, link: Link) -> Result<Process, String> {
        let c = self.connections.get(&link).ok_or("no such connection")?;
        if c.state != State::Opening {
            return Err("this connection is already open".into());
        }
        let from = c.from;
        self.connections.remove(&link);
        Ok(from)
    }
    /// A frame leaves. The core sends only on a connection it has heard open.
    pub(super) fn transmit(
        &mut self,
        from: Process,
        peer: u64,
        envelope: Envelope,
    ) -> Result<(), String> {
        let link = (from.node, peer);
        let c = self
            .connections
            .get(&link)
            .filter(|c| c.from == from)
            .ok_or_else(|| format!("a frame went out on no connection: {link:?}"))?;
        let State::Open(to) = c.state else {
            return Err(format!(
                "a frame went out on a connection still opening: {link:?}"
            ));
        };
        self.next_frame += 1;
        self.frames.insert(
            self.next_frame,
            Frame {
                link,
                from,
                to,
                generation: c.generation,
                envelope,
                copy: false,
            },
        );
        Ok(())
    }
    /// The next frame to arrive on each connection. Order holds within one connection.
    pub(super) fn next_frames(&self) -> impl Iterator<Item = u64> + '_ {
        let mut seen = BTreeSet::new();
        self.frames
            .iter()
            .filter(move |(_, f)| seen.insert(f.generation))
            .map(|(id, _)| *id)
    }
    /// The stream the next frame a node reads gets.
    pub const fn next_stream_id(&self) -> u64 {
        self.next_stream + 1
    }
    /// Frames with an earlier one ahead of them on their connection.
    pub(super) fn frames_behind(&self) -> impl Iterator<Item = u64> + '_ {
        let next: BTreeSet<u64> = self.next_frames().collect();
        self.frames
            .keys()
            .copied()
            .filter(move |id| !next.contains(id))
    }
    /// A second copy of this frame is on its way, as behind a proxy that retries.
    pub(super) fn duplicate(&mut self, frame: u64) -> Result<(), String> {
        let mut copy = self.frames.get(&frame).ok_or("no such frame")?.clone();
        copy.copy = true;
        self.next_frame += 1;
        self.frames.insert(self.next_frame, copy);
        Ok(())
    }
    /// A receiving node read this frame, so it gets a stream for its answer. It comes in the
    /// connection's order unless it may pass the frames ahead of it.
    pub(super) fn take_frame(
        &mut self,
        frame: u64,
        may_pass: bool,
    ) -> Result<(Frame, u64), String> {
        let generation = self.frames.get(&frame).ok_or("no such frame")?.generation;
        if !may_pass
            && self
                .frames
                .iter()
                .any(|(id, f)| f.generation == generation && *id < frame)
        {
            return Err("a frame passed an earlier one on its connection".into());
        }
        let f = self.frames.remove(&frame).ok_or("no such frame")?;
        self.held.remove(&frame);
        self.next_stream += 1;
        self.streams.insert(
            self.next_stream,
            Stream {
                from: f.from,
                reader: f.to.node,
                generation: f.generation,
                sequence: f.envelope.sequence,
            },
        );
        Ok((f, self.next_stream))
    }
    pub(super) fn lose(&mut self, frame: u64) -> Result<(), String> {
        let f = self.frames.get(&frame).ok_or("no such frame")?;
        if self.live.contains(&f.generation) {
            return Err("a live connection does not lose a frame".into());
        }
        self.frames.remove(&frame);
        self.held.remove(&frame);
        Ok(())
    }
    /// A node answers. An answer for a broken connection goes nowhere. Returns whether it left.
    pub(super) fn respond(&mut self, stream: u64, answer: Answer) -> Result<bool, String> {
        let s = self.streams.remove(&stream).ok_or("no such stream")?;
        let live = self.live.contains(&s.generation);
        if live {
            self.answers.insert(
                stream,
                WaitingAnswer {
                    to: s.from,
                    by: s.reader,
                    sequence: s.sequence,
                    answer,
                },
            );
            self.answer_generation.insert(stream, s.generation);
        }
        Ok(live)
    }
    pub(super) fn take_answer(&mut self, stream: u64) -> Result<WaitingAnswer, String> {
        self.answer_generation.remove(&stream);
        self.answers
            .remove(&stream)
            .ok_or_else(|| "no such answer".into())
    }
    /// The connection is gone, and with it every answer that had not arrived. Returns who to tell,
    /// and whether any answer went with it.
    pub(super) fn broke(&mut self, link: Link) -> Result<(Process, bool), String> {
        let c = self.connections.remove(&link).ok_or("no such connection")?;
        let lost = self.forget(c.generation);
        Ok((c.from, lost))
    }
    /// From now on the connection breaks at this time, if nothing has broken it sooner.
    pub(super) fn stall(&mut self, link: Link, until_ms: u64) -> Result<(), String> {
        let c = self
            .connections
            .get_mut(&link)
            .ok_or("no such connection")?;
        c.stalled_until_ms = Some(until_ms);
        Ok(())
    }
    /// Its peer answers pings again, so keepalive has nothing to give up on.
    pub(super) fn answers_again(&mut self, link: Link) {
        if let Some(c) = self.connections.get_mut(&link) {
            c.stalled_until_ms = None;
        }
    }
    #[must_use]
    pub fn stall_ended(&self, link: Link, now_ms: u64) -> bool {
        self.connections
            .get(&link)
            .and_then(|c| c.stalled_until_ms)
            .is_some_and(|until| now_ms >= until)
    }
    fn forget(&mut self, generation: u64) -> bool {
        self.live.remove(&generation);
        let answers = &mut self.answers;
        let mut lost = false;
        self.answer_generation.retain(|stream, g| {
            let keep = *g != generation;
            if !keep {
                answers.remove(stream);
                lost = true;
            }
            keep
        });
        lost
    }
    /// Its own connections end with it. Connections to it stand until their senders hear.
    pub(super) fn process_died(&mut self, process: Process) {
        let own: Vec<Link> = self
            .connections
            .iter()
            .filter(|(_, c)| c.from == process)
            .map(|(link, _)| *link)
            .collect();
        for link in own {
            if let Some(c) = self.connections.remove(&link) {
                self.forget(c.generation);
            }
        }
    }
    /// These nodes are cut off from the others. No nodes at all ends a split, and a connection
    /// whose keepalive has not run out goes on as it was.
    pub(super) fn set_split(&mut self, side: Vec<u64>, keepalive_ends: impl Fn(u64) -> u64) {
        for link in std::mem::take(&mut self.split_stalled) {
            if let Some(c) = self.connections.get_mut(&link) {
                c.stalled_until_ms = None;
            }
        }
        self.split = side.into_iter().collect();
        let cut: Vec<Link> = self
            .connections
            .keys()
            .filter(|(from, to)| self.is_split(*from, *to))
            .copied()
            .collect();
        for link in cut {
            if let Some(c) = self.connections.get_mut(&link)
                && c.stalled_until_ms.is_none()
            {
                c.stalled_until_ms = Some(keepalive_ends(link.0));
                self.split_stalled.insert(link);
            }
        }
    }
    /// A split lies between these two nodes.
    #[must_use]
    pub fn is_split(&self, a: u64, b: u64) -> bool {
        self.split.contains(&a) != self.split.contains(&b)
    }
    /// This frame waits until this time, on global time.
    pub(super) fn hold(&mut self, frame: u64, until_ms: u64) -> Result<(), String> {
        if !self.frames.contains_key(&frame) {
            return Err("no such frame".into());
        }
        self.held.insert(frame, until_ms);
        Ok(())
    }
    /// This frame was held, and how long it may yet wait.
    #[must_use]
    pub fn held_until(&self, frame: u64) -> Option<u64> {
        self.held.get(&frame).copied()
    }
    /// Who a connection goes to, if it has opened.
    #[must_use]
    pub fn peer_of(&self, link: Link) -> Option<Process> {
        match self.connections.get(&link)?.state {
            State::Open(to) => Some(to),
            State::Opening => None,
        }
    }
    pub(super) fn opening(&self) -> impl Iterator<Item = Link> + '_ {
        self.connections
            .iter()
            .filter(|(_, c)| c.state == State::Opening)
            .map(|(link, _)| *link)
    }
    pub(super) fn links(&self) -> impl Iterator<Item = (Link, Process)> + '_ {
        self.connections.iter().map(|(link, c)| (*link, c.from))
    }
    /// Frames a broken connection may still lose.
    pub(super) fn frames_on_broken(&self) -> impl Iterator<Item = u64> + '_ {
        self.frames
            .iter()
            .filter(|(_, f)| !self.live.contains(&f.generation))
            .map(|(id, _)| *id)
    }
    #[must_use]
    pub fn is_quiet(&self) -> bool {
        self.frames.is_empty() && self.answers.is_empty()
    }
}
