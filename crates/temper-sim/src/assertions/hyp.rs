//! The guest socket of hyp, an outside whole-system rig, as a backend. It only hears: no outcome here
//! can fail a run, and only the simulator can stop a change.
//!
//! This needs std, so it stays out of the core crates. It writes to any `Write` and opens nothing,
//! since only the I/O crate may touch a socket: a rig's guest program opens the guest socket and hands
//! it over. Every frame is one line: `rig_ready`, `assert <property> held` or
//! `assert <property> broken <why>`. The two methods below are the only writes, so nothing else can
//! tell the rig anything.
use std::io::Write;

use super::sealed::Sealed;
use super::{Backend, Judged, Outcome};

/// One end of the guest socket.
#[derive(Debug)]
pub struct Hyp<S: Write> {
    socket: S,
    unsent: u64,
}

impl<S: Write> Hyp<S> {
    pub const fn over(socket: S) -> Self {
        Self { socket, unsent: 0 }
    }
    #[must_use]
    pub const fn socket(&self) -> &S {
        &self.socket
    }
    /// How many frames the socket refused. They fail nothing, since hyp stops nothing, but a rig that
    /// lost its frames has seen less than it thinks.
    #[must_use]
    pub const fn unsent(&self) -> u64 {
        self.unsent
    }
}

impl<S: Write> Sealed for Hyp<S> {}
impl<S: Write> Backend for Hyp<S> {
    fn rig_ready(&mut self) {
        let sent = self.socket.write_all(b"rig_ready\n");
        self.unsent += u64::from(sent.is_err());
    }
    fn assert(&mut self, judged: &Judged) {
        let property = judged.property();
        let frame = match judged.outcome() {
            Outcome::Held => format!("assert {property} held\n"),
            Outcome::Broken(why) => format!("assert {property} broken {}\n", why.replace('\n', " ")),
        };
        let sent = self.socket.write_all(frame.as_bytes());
        self.unsent += u64::from(sent.is_err());
    }
}
