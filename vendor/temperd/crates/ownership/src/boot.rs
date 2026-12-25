//! A node's boot number. The operator names a node, and the bucket counts its starts.
//!
//! [`Raise`] takes one read and one conditional write of `boots/<node>.json`. A number belongs to a start only once that
//! start's own write came back [`Response::Stored`], so two starts of one node number never hold one boot number, whatever
//! order their requests land in and whichever answers are lost:
//!
//! - The write names the record it read, by its ETag, or names no record for the first start. One write from each record
//!   can land, and the losers read again.
//! - A write with an unknown outcome is never trusted. The start reads again and takes a higher number, so a write that lands
//!   late at most leaves a number nobody uses.
//! - An ETag is a hash of the content, and the content only grows, so a record never comes back to an ETag a write still names.
//!
//! This says nothing about who may run. Two processes configured with one node number both get a number here, and the lease
//! settles the rest: see `docs/ownership.md`. A deleted record starts counting again from 1.
use crate::store::{Condition, Operation, Response};
use crate::{Lease, lease_key};
use serde::{Deserialize, Serialize};

/// How many requests that come back unknown or conflicted a start tolerates before it gives up.
pub const RAISE_TRIES: u32 = 5;

/// `boots/<node>.json`. Outside `nodes/`, which Messaging lists to find the leases.
#[must_use]
pub fn boot_key(node: u64) -> String {
    format!("boots/{node}.json")
}

#[derive(Debug, Serialize, Deserialize)]
struct Counter {
    boot: u64,
}

/// What to do after a request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Next {
    /// Run this operation and pass its response to [`Raise::step`].
    Send(Operation),
    /// The number is this start's, and no other start's.
    Boot(u64),
    /// This node cannot start.
    Failed(String),
}

/// One start raising its node's counter. It performs no I/O: an executor runs what it asks for.
#[derive(Debug)]
pub struct Raise {
    node: u64,
    /// What the number must be above, unread until the lease is, for a start that reads it.
    floor: Option<u64>,
    tries: u32,
    /// The number the write in flight is asking for.
    writing: Option<u64>,
}

impl Raise {
    #[must_use]
    pub const fn new(node: u64) -> Self {
        Self::with(node, Some(0))
    }
    /// Read the node's lease first, and allocate above both the stored counter and the lease's boot, even when that
    /// boot came from a clock that has since gone back.
    #[must_use]
    pub const fn above_lease(node: u64) -> Self {
        Self::with(node, None)
    }
    const fn with(node: u64, floor: Option<u64>) -> Self {
        Self {
            node,
            floor,
            tries: RAISE_TRIES,
            writing: None,
        }
    }
    /// The first request.
    #[must_use]
    pub fn read(&self) -> Operation {
        Operation::get(self.reading())
    }
    fn reading(&self) -> String {
        match self.floor {
            None => lease_key(self.node),
            Some(_) => boot_key(self.node),
        }
    }
    /// Take the response to the last request.
    pub fn step(&mut self, response: Response) -> Next {
        // A boot number is raised before any check, and a refusal here only costs a try, as a failure does.
        let response = response.unless_refused();
        match (self.writing.take(), self.floor) {
            (Some(boot), _) => self.write_ended(boot, response),
            (None, None) => self.lease_ended(response),
            (None, Some(floor)) => self.read_ended(floor, response),
        }
    }
    fn lease_ended(&mut self, response: Response) -> Next {
        if let Response::Failed(why) = response {
            return self.again(&why);
        }
        let floor = match response.object::<Lease>() {
            Ok(None) => 0,
            Ok(Some((lease, _))) if lease.holder.node == self.node => lease.holder.boot,
            Ok(Some(_)) => {
                return Next::Failed(format!("{} names another node", lease_key(self.node)));
            }
            Err(why) => return Next::Failed(format!("{}: {why}", lease_key(self.node))),
        };
        self.floor = Some(floor);
        self.tries = RAISE_TRIES;
        Next::Send(self.read())
    }
    fn read_ended(&mut self, floor: u64, response: Response) -> Next {
        if let Response::Failed(why) = response {
            return self.again(&why);
        }
        let (last, condition) = match response.object::<Counter>() {
            Ok(None) => (0, Condition::Absent),
            Ok(Some((counter, etag))) => (counter.boot, Condition::Matches(etag)),
            Err(why) => return Next::Failed(format!("{}: {why}", boot_key(self.node))),
        };
        match last.max(floor).checked_add(1) {
            Some(boot) => self.write(boot, condition),
            None => Next::Failed(format!("{} is exhausted", boot_key(self.node))),
        }
    }
    fn write_ended(&mut self, boot: u64, response: Response) -> Next {
        match response {
            Response::Stored { .. } => Next::Boot(boot),
            Response::Conflict | Response::Contended => {
                self.again("another start wrote the counter first")
            }
            Response::Failed(why) => self.again(&why),
            other => Next::Failed(format!("unexpected response to a PUT: {other:?}")),
        }
    }
    fn write(&mut self, boot: u64, condition: Condition) -> Next {
        self.writing = Some(boot);
        let counter = Counter { boot };
        Next::Send(Operation::json(boot_key(self.node), condition, &counter))
    }
    fn again(&mut self, why: &str) -> Next {
        self.tries = self.tries.saturating_sub(1);
        if self.tries == 0 {
            return Next::Failed(format!(
                "{} after {RAISE_TRIES} tries: {why}",
                self.reading()
            ));
        }
        Next::Send(self.read())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    /// One object, whose ETag is a hash of its content as on S3: here the content itself.
    fn apply(store: &mut Option<Vec<u8>>, operation: &Operation) -> Response {
        let etag = |bytes: &[u8]| String::from_utf8(bytes.to_vec()).unwrap();
        match operation {
            Operation::Get { .. } => {
                store
                    .as_ref()
                    .map_or(Response::Missing, |bytes| Response::Found {
                        etag: etag(bytes),
                        bytes: bytes.clone(),
                    })
            }
            Operation::Put {
                condition, bytes, ..
            } => {
                let holds = match condition {
                    Condition::Absent => store.is_none(),
                    Condition::Matches(tag) => store.as_deref().is_some_and(|b| etag(b) == *tag),
                };
                if holds {
                    *store = Some(bytes.clone());
                    Response::Stored { etag: etag(bytes) }
                } else {
                    Response::Conflict
                }
            }
            other => panic!("a raise does not ask for {other:?}"),
        }
    }

    #[test]
    fn a_409_on_the_counter_counts_as_a_try_as_a_conflict_does() {
        let run = |answer: &Response| {
            let mut raise = Raise::new(1);
            let mut next = raise.step(Response::Missing);
            let mut seen = vec![];
            for _ in 0..RAISE_TRIES {
                next = raise.step(answer.clone());
                seen.push(next.clone());
                if matches!(next, Next::Failed(_)) {
                    break;
                }
                next = raise.step(Response::Missing);
            }
            (seen, next)
        };
        let conflict = run(&Response::Conflict);
        assert!(matches!(conflict.1, Next::Failed(_)), "{conflict:?}");
        assert_eq!(run(&Response::Contended), conflict);
    }

    #[derive(Clone, Debug)]
    struct Start {
        raise: RaiseCopy,
        /// The request it is waiting on, not yet at the store.
        out: Option<Operation>,
        /// What the store said, not yet heard.
        answer: Option<Response>,
        ended: Option<Next>,
    }
    #[derive(Clone, Debug)]
    struct RaiseCopy {
        tries: u32,
        writing: Option<u64>,
    }
    impl RaiseCopy {
        fn step(&mut self, response: Response) -> Next {
            let mut raise = Raise {
                node: 1,
                floor: Some(0),
                tries: self.tries,
                writing: self.writing,
            };
            let next = raise.step(response);
            (self.tries, self.writing) = (raise.tries, raise.writing);
            next
        }
    }
    #[derive(Clone, Debug)]
    struct World {
        store: Option<Vec<u8>>,
        starts: Vec<Start>,
        /// Writes whose sender was told the outcome is unknown. Each can still land, once.
        late: Vec<Operation>,
        losses_left: u32,
    }

    #[derive(Default)]
    struct Seen {
        /// Worlds already explored, since many orders meet in one.
        visited: BTreeSet<String>,
        endings: u64,
        lost_write_landed_late: u64,
        pairs_finished: u64,
        numbers: BTreeSet<u64>,
    }

    /// Every order of every step, with up to `losses_left` answers lost in each order, some of them with the write landing
    /// and some with it landing later. Two starts never end with one number, and nothing is reported as a number that
    /// its start's own write did not store.
    fn explore(world: &World, seen: &mut Seen) {
        if !seen.visited.insert(format!("{world:?}")) {
            return;
        }
        let mut stepped = false;
        for i in 0..world.starts.len() {
            let start = &world.starts[i];
            if start.ended.is_some() {
                continue;
            }
            // The request reaches the store.
            if let Some(operation) = &start.out {
                stepped = true;
                let mut next = world.clone();
                let answer = apply(&mut next.store, operation);
                next.starts[i].out = None;
                next.starts[i].answer = Some(answer);
                explore(&next, seen);
                if world.losses_left > 0 {
                    // The request lands, and its answer is lost.
                    let mut next = world.clone();
                    let _ = apply(&mut next.store, operation);
                    next.starts[i].out = None;
                    next.starts[i].answer = Some(Response::Failed("lost".into()));
                    next.losses_left -= 1;
                    explore(&next, seen);
                    // The sender gives up, and the request is still on its way.
                    let mut next = world.clone();
                    if matches!(operation, Operation::Put { .. }) {
                        next.late.push(operation.clone());
                    }
                    next.starts[i].out = None;
                    next.starts[i].answer = Some(Response::Failed("no answer".into()));
                    next.losses_left -= 1;
                    explore(&next, seen);
                }
            }
            // It hears its answer.
            if let Some(answer) = &start.answer {
                stepped = true;
                let mut next = world.clone();
                next.starts[i].answer = None;
                match next.starts[i].raise.step(answer.clone()) {
                    Next::Send(operation) => next.starts[i].out = Some(operation),
                    ended => next.starts[i].ended = Some(ended),
                }
                explore(&next, seen);
            }
        }
        // A write its sender gave up on lands now.
        for i in 0..world.late.len() {
            stepped = true;
            let mut next = world.clone();
            let operation = next.late.remove(i);
            let before = next.store.clone();
            let _ = apply(&mut next.store, &operation);
            if next.store != before {
                seen.lost_write_landed_late += 1;
            }
            explore(&next, seen);
        }
        if !stepped {
            seen.endings += 1;
            let mut numbers = BTreeSet::new();
            let mut finished = 0;
            for start in &world.starts {
                if let Some(Next::Boot(boot)) = start.ended {
                    finished += 1;
                    assert!(numbers.insert(boot), "two starts hold boot {boot}");
                    seen.numbers.insert(boot);
                }
            }
            if finished == world.starts.len() {
                seen.pairs_finished += 1;
            }
            let stored: Counter = world.store.as_ref().map_or(Counter { boot: 0 }, |bytes| {
                serde_json::from_slice(bytes).unwrap()
            });
            for boot in numbers {
                assert!(boot <= stored.boot, "boot {boot} over the counter");
            }
        }
    }

    fn world(starts: usize, losses: u32, store: Option<u64>) -> World {
        let raise = Raise::new(1);
        World {
            store: store.map(|boot| serde_json::to_vec(&Counter { boot }).unwrap()),
            starts: vec![
                Start {
                    raise: RaiseCopy {
                        tries: raise.tries,
                        writing: None,
                    },
                    out: Some(raise.read()),
                    answer: None,
                    ended: None,
                };
                starts
            ],
            late: vec![],
            losses_left: losses,
        }
    }

    #[test]
    fn two_starts_never_hold_one_number_in_any_order_with_no_answers_lost() {
        let mut seen = Seen::default();
        explore(&world(2, 0, None), &mut seen);
        assert_eq!(seen.numbers, BTreeSet::from([1, 2]));
        assert!(seen.pairs_finished > 0);
    }

    #[test]
    fn two_starts_never_hold_one_number_with_answers_lost_and_writes_landing_late() {
        for store in [None, Some(7)] {
            let mut seen = Seen::default();
            explore(&world(2, 2, store), &mut seen);
            assert!(seen.endings > 10, "{}", seen.endings);
            assert!(seen.lost_write_landed_late > 0);
            assert!(seen.pairs_finished > 0);
        }
    }

    #[test]
    fn three_starts_never_hold_one_number() {
        let mut seen = Seen::default();
        explore(&world(3, 0, Some(1)), &mut seen);
        assert!(seen.pairs_finished > 0);
    }

    #[test]
    fn the_first_start_gets_one_and_each_start_one_read_and_one_write() {
        let mut store = None;
        for expected in 1..=3 {
            let mut raise = Raise::new(7);
            let mut operation = raise.read();
            let mut requests = 0;
            let boot = loop {
                requests += 1;
                let response = apply(&mut store, &operation);
                match raise.step(response) {
                    Next::Send(next) => operation = next,
                    Next::Boot(boot) => break boot,
                    Next::Failed(why) => panic!("{why}"),
                }
            };
            assert_eq!((boot, requests), (expected, 2));
        }
    }

    #[test]
    fn a_write_that_may_have_landed_is_never_trusted() {
        let mut raise = Raise::new(7);
        assert!(matches!(raise.step(Response::Missing), Next::Send(_)));
        let again = raise.step(Response::Failed("no answer".into()));
        assert_eq!(again, Next::Send(Operation::get("boots/7.json")));
        // It landed after all, so the read finds it, and this start asks for the next number.
        let found = Response::Found {
            etag: "e".into(),
            bytes: br#"{"boot":1}"#.to_vec(),
        };
        let Next::Send(Operation::Put {
            condition, bytes, ..
        }) = raise.step(found)
        else {
            panic!("a write");
        };
        assert_eq!(condition, Condition::Matches("e".into()));
        assert_eq!(bytes, br#"{"boot":2}"#);
        assert_eq!(
            raise.step(Response::Stored { etag: "f".into() }),
            Next::Boot(2)
        );
    }

    #[test]
    fn a_counter_it_cannot_raise_stops_the_start() {
        let unreadable = Response::Found {
            etag: "e".into(),
            bytes: b"not a counter".to_vec(),
        };
        assert!(matches!(
            Raise::new(7).step(unreadable),
            Next::Failed(why) if why.contains("boots/7.json")
        ));
        let full = Response::Found {
            etag: "e".into(),
            bytes: format!(r#"{{"boot":{}}}"#, u64::MAX).into_bytes(),
        };
        assert!(matches!(
            Raise::new(7).step(full),
            Next::Failed(why) if why.contains("exhausted")
        ));
    }

    #[test]
    fn a_bucket_it_cannot_reach_ends_the_tries() {
        let mut raise = Raise::new(7);
        for _ in 1..RAISE_TRIES {
            assert!(matches!(
                raise.step(Response::Failed("down".into())),
                Next::Send(_)
            ));
        }
        assert!(matches!(
            raise.step(Response::Failed("down".into())),
            Next::Failed(why) if why.contains("down")
        ));
    }

    #[test]
    fn a_start_above_a_lease_reads_it_again_after_a_failure_and_counts_from_its_boot() {
        let lease = Response::Found {
            etag: "l".into(),
            bytes: br#"{"holder":{"node":7,"boot":40},"revision":1,"expires_ms":1,"address":"a","loaded_actors":0}"#.to_vec(),
        };
        let mut raise = Raise::above_lease(7);
        assert_eq!(raise.read(), Operation::get(lease_key(7)));
        assert_eq!(
            raise.step(Response::Failed("slow".into())),
            Next::Send(Operation::get(lease_key(7)))
        );
        assert_eq!(raise.step(lease), Next::Send(Operation::get(boot_key(7))));
        let Next::Send(Operation::Put { bytes, .. }) = raise.step(Response::Missing) else {
            panic!("a write");
        };
        assert_eq!(bytes, br#"{"boot":41}"#);
        assert_eq!(
            raise.step(Response::Stored { etag: "b".into() }),
            Next::Boot(41)
        );
    }

    #[test]
    fn a_start_above_a_lease_it_cannot_read_takes_no_number() {
        let found = |bytes: &[u8]| Response::Found {
            etag: "l".into(),
            bytes: bytes.to_vec(),
        };
        for bad in [
            &b"not a lease"[..],
            br#"{"holder":{"node":8,"boot":40},"revision":1,"expires_ms":1,"address":"a","loaded_actors":0}"#,
        ] {
            assert!(matches!(
                Raise::above_lease(7).step(found(bad)),
                Next::Failed(why) if why.contains("nodes/7.json")
            ));
        }
        let mut raise = Raise::above_lease(7);
        for _ in 1..RAISE_TRIES {
            assert!(matches!(
                raise.step(Response::Failed("down".into())),
                Next::Send(_)
            ));
        }
        assert!(matches!(
            raise.step(Response::Failed("down".into())),
            Next::Failed(why) if why.contains("nodes/7.json")
        ));
    }
}
