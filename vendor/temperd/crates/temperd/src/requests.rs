//! Turning a finished request into a `Response`, and to which actor. A core with no I/O: `System` feeds it how each handler's
//! message ended and carries out what it says, and a test can drive it step by step.
//!
//! The kept value travels with a request and stays on the sender's node, in memory. It holds the frame name of the `Response`
//! and the actor's label. `from`, which Messaging also keeps, says which actor asked.
//!
//! Nothing here is saved, so a crash forgets every request in flight and every `Response` on its way. A `Response` that cannot
//! get through is dropped after its budget. The actor's timer is what recovers from either, and this core only counts them.
use crate::frame::{self, ResponseBody, ResponseKind};
use prost::Message as _;
use std::collections::BTreeMap;
use temperd_execution::MessageId;
use temperd_messaging::{NeverRan, SendError};
use temperd_probe::Reached;

temperd_probe::probes! {
    /// The rare branches this core takes. A storm's list of probes it never takes names the ones that would be a bug.
    pub enum Probe {
        RequestEndedNeverRan => "requests: a request ended never-ran",
        RequestEndedUnknown => "requests: a request ended unknown",
        RequestEndedHandlerFailed => "requests: a request ended with its handler's failure",
        ReplyTooLarge => "requests: a reply was too large to carry back",
        KeptUnreadable => "requests: a kept value could not be read",
        PlainSendLost => "requests: a plain send ended in an error",
        ResponseLostNeverRan => "requests: a Response never ran",
        ResponseLostBudget => "requests: a Response used up its budget",
        ResponseLostUnknown => "requests: a Response ended unknown",
        ResponseHandlerFailed => "requests: a Response's handler failed",
        EndingForNoCall => "requests: an ending came for a call this core does not hold",
    }
}

/// Calls this core makes up sit here, apart from application code's and from the top bit, which the router keeps for itself.
const RESPONSE_CALLS: u64 = 1 << 62;

/// What the core hears.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// A handler's message ended.
    Ended {
        /// The actor that sent it.
        from: String,
        /// The handler's name for it.
        message: MessageId,
        /// What it left with, which a plain send does not have.
        kept: Option<Vec<u8>>,
        /// How it ended.
        result: Result<Vec<u8>, SendError>,
    },
    /// A `Response` this core asked for has ended.
    ResponseEnded {
        /// The call `Effect::Respond` named.
        call: u64,
        /// How it ended.
        result: Result<Vec<u8>, SendError>,
    },
}

/// What the core asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    /// Send this body to this actor, the way the retry helper does, so it waits out a full mailbox or a moving actor.
    Respond {
        /// The name to report its ending under.
        call: u64,
        /// The actor that made the request.
        to: String,
        /// A frame holding the `Response`.
        body: Vec<u8>,
        /// How long it may keep trying.
        budget_ms: u64,
    },
    /// A `Response` did not get through, or its handler failed. Only the actor's timer can recover from this.
    ResponseLost {
        /// The actor that made the request.
        to: String,
        /// The label it gave.
        label: String,
        /// How the `Response` ended.
        error: SendError,
    },
    /// A plain send ended in an error. Nobody waits for it, so this is the only trace of it.
    SendLost {
        /// The actor that sent it.
        from: String,
        /// The handler's name for it.
        message: MessageId,
        /// How it ended.
        error: SendError,
    },
    /// A kept value this build cannot read. Only `Ctx::request` writes them on this node, so this is a bug in the library.
    BadKept {
        /// The actor that made the request.
        from: String,
        /// Why it cannot be read.
        error: String,
    },
}

/// What has happened, for whoever runs the node. No crate here has a logger, so this is what they can read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    /// `Response`s asked for.
    pub responses_sent: u64,
    /// `Response`s whose handler returned.
    pub responses_delivered: u64,
    /// `Response`s that ended any other way.
    pub responses_lost: u64,
    /// Replies too large to carry back, whose `Response` says so.
    pub replies_too_large: u64,
    /// Plain sends that ended in an error.
    pub sends_lost: u64,
    /// Kept values nobody could read.
    pub bad_kept: u64,
}

#[derive(Debug)]
struct Waiting {
    to: String,
    label: String,
}

/// The core. One for each node.
#[derive(Debug)]
pub struct Requests {
    max_message_bytes: usize,
    budget_ms: u64,
    next_call: u64,
    waiting: BTreeMap<u64, Waiting>,
    counts: Counts,
    reached: Reached<Probe>,
}

/// What a request leaves with: the name of its `Response`, and the label.
pub(crate) fn keep(response_tag: &str, label: &str) -> crate::Result<Vec<u8>> {
    frame::encode(response_tag, label.as_bytes())
}

fn answer(result: Result<Vec<u8>, SendError>) -> (ResponseKind, Vec<u8>, String) {
    match result {
        Ok(reply) => (ResponseKind::Reply, reply, String::new()),
        Err(SendError::Handler(error)) => (ResponseKind::HandlerFailed, vec![], error),
        Err(SendError::NeverRan(reason)) => (ResponseKind::NeverRan, vec![], format!("{reason:?}")),
        Err(SendError::Unknown(error)) => (ResponseKind::Unknown, vec![], error),
    }
}

fn response(
    tag: &str,
    label: &str,
    kind: ResponseKind,
    reply: Vec<u8>,
    error: String,
) -> crate::Result<Vec<u8>> {
    let value = ResponseBody {
        label: label.to_owned(),
        kind: kind as i32,
        reply,
        error,
    };
    frame::encode(tag, &value.encode_to_vec())
}

impl Requests {
    /// `max_message_bytes` is Messaging's limit on a body, and `budget_ms` is how long a `Response` keeps trying.
    #[must_use]
    pub const fn new(max_message_bytes: usize, budget_ms: u64) -> Self {
        Self {
            max_message_bytes,
            budget_ms,
            next_call: 0,
            waiting: BTreeMap::new(),
            counts: Counts {
                responses_sent: 0,
                responses_delivered: 0,
                responses_lost: 0,
                replies_too_large: 0,
                sends_lost: 0,
                bad_kept: 0,
            },
            reached: Reached::new(),
        }
    }
    /// Whether this call is one of this core's, so its ending comes back here.
    #[must_use]
    pub const fn owns(call: u64) -> bool {
        call & RESPONSE_CALLS != 0
    }
    /// What has happened so far.
    #[must_use]
    pub const fn counts(&self) -> Counts {
        self.counts
    }
    /// The rare branches taken so far.
    pub fn probes(&self) -> impl Iterator<Item = Probe> + '_ {
        self.reached.iter()
    }
    /// `Response`s that have not ended.
    #[must_use]
    pub fn in_flight(&self) -> usize {
        self.waiting.len()
    }
    /// Take one event.
    pub fn step(&mut self, event: Event) -> Vec<Effect> {
        match event {
            Event::Ended {
                from,
                message,
                kept: None,
                result,
            } => match result {
                Ok(_) => vec![],
                Err(error) => {
                    self.counts.sends_lost += 1;
                    self.reached.hit(Probe::PlainSendLost);
                    vec![Effect::SendLost {
                        from,
                        message,
                        error,
                    }]
                }
            },
            Event::Ended {
                from,
                kept: Some(kept),
                result,
                ..
            } => self.ended(from, &kept, result),
            Event::ResponseEnded { call, result } => {
                let Some(waiting) = self.waiting.remove(&call) else {
                    self.reached.hit(Probe::EndingForNoCall);
                    return vec![];
                };
                match result {
                    Ok(_) => {
                        self.counts.responses_delivered += 1;
                        vec![]
                    }
                    Err(error) => {
                        self.counts.responses_lost += 1;
                        self.reached.hit(match error {
                            SendError::NeverRan(NeverRan::BudgetUsed) => Probe::ResponseLostBudget,
                            SendError::NeverRan(_) => Probe::ResponseLostNeverRan,
                            SendError::Unknown(_) => Probe::ResponseLostUnknown,
                            SendError::Handler(_) => Probe::ResponseHandlerFailed,
                        });
                        vec![Effect::ResponseLost {
                            to: waiting.to,
                            label: waiting.label,
                            error,
                        }]
                    }
                }
            }
        }
    }
    fn ended(
        &mut self,
        from: String,
        kept: &[u8],
        result: Result<Vec<u8>, SendError>,
    ) -> Vec<Effect> {
        match &result {
            Ok(_) => {}
            Err(SendError::NeverRan(_)) => self.reached.hit(Probe::RequestEndedNeverRan),
            Err(SendError::Unknown(_)) => self.reached.hit(Probe::RequestEndedUnknown),
            Err(SendError::Handler(_)) => self.reached.hit(Probe::RequestEndedHandlerFailed),
        }
        let read = frame::decode(kept).and_then(|(tag, label)| {
            let label = std::str::from_utf8(label).map_err(|e| e.to_string())?;
            let (kind, reply, error) = answer(result);
            self.body(tag, label, kind, reply, error)
                .map(|body| (label.to_owned(), body))
        });
        let (label, body) = match read {
            Ok(read) => read,
            Err(error) => {
                self.counts.bad_kept += 1;
                self.reached.hit(Probe::KeptUnreadable);
                return vec![Effect::BadKept { from, error }];
            }
        };
        self.next_call += 1;
        let call = RESPONSE_CALLS | self.next_call;
        self.counts.responses_sent += 1;
        self.waiting.insert(
            call,
            Waiting {
                to: from.clone(),
                label,
            },
        );
        vec![Effect::Respond {
            call,
            to: from,
            body,
            budget_ms: self.budget_ms,
        }]
    }
    /// A reply can be as large as a body may be, and its `Response` adds a name and a label. Messaging would refuse that and
    /// the actor would hear nothing, so it hears that a handler may have run, which is true.
    fn body(
        &mut self,
        tag: &str,
        label: &str,
        kind: ResponseKind,
        reply: Vec<u8>,
        error: String,
    ) -> crate::Result<Vec<u8>> {
        let body = response(tag, label, kind, reply, error)?;
        if body.len() <= self.max_message_bytes {
            return Ok(body);
        }
        self.counts.replies_too_large += 1;
        self.reached.hit(Probe::ReplyTooLarge);
        response(
            tag,
            label,
            ResponseKind::Unknown,
            vec![],
            "the handler's reply was too large to carry back".to_owned(),
        )
    }
    /// What must always hold, for a harness to check after every step.
    ///
    /// # Errors
    /// One of them does not.
    pub fn validate(&self) -> crate::Result {
        let ended = self.counts.responses_delivered + self.counts.responses_lost;
        if ended + self.waiting.len() as u64 != self.counts.responses_sent {
            return Err(format!(
                "{} responses sent, {ended} ended and {} in flight",
                self.counts.responses_sent,
                self.waiting.len()
            ));
        }
        if let Some(call) = self.waiting.keys().find(|call| !Self::owns(**call)) {
            return Err(format!("call {call} is outside this core's range"));
        }
        if let Some(call) = self
            .waiting
            .keys()
            .find(|call| *call & !RESPONSE_CALLS > self.next_call)
        {
            return Err(format!("call {call} was never handed out"));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use temperd_execution::RefuseReason;

    const TAG: &str = "r:bank.Credit";

    fn core() -> Requests {
        Requests::new(4 * 1024, 20_000)
    }
    fn ended(result: Result<Vec<u8>, SendError>) -> Event {
        Event::Ended {
            from: "account/1".into(),
            message: 1,
            kept: Some(keep(TAG, "t7").unwrap()),
            result,
        }
    }
    /// The one `Response` this ending makes: who it goes to, its call, and what it holds.
    fn sent(
        core: &mut Requests,
        result: Result<Vec<u8>, SendError>,
    ) -> (String, u64, ResponseBody) {
        let effects = core.step(ended(result));
        core.validate().unwrap();
        let [
            Effect::Respond {
                call,
                to,
                body,
                budget_ms,
            },
        ] = effects.as_slice()
        else {
            panic!("one Response: {effects:?}");
        };
        assert_eq!(*budget_ms, 20_000);
        assert!(Requests::owns(*call));
        let (tag, value) = frame::decode(body).unwrap();
        assert_eq!(tag, TAG, "the name the request kept");
        (to.clone(), *call, ResponseBody::decode(value).unwrap())
    }

    #[test]
    fn a_reply_goes_back_to_the_actor_that_asked_under_its_label() {
        let (to, _, body) = sent(&mut core(), Ok(b"reply".to_vec()));
        assert_eq!(to, "account/1");
        assert_eq!(body.label, "t7");
        assert_eq!(body.kind(), ResponseKind::Reply);
        assert_eq!(body.reply, b"reply");
        assert_eq!(body.error, "");
    }

    #[test]
    fn a_handlers_failure_says_so() {
        let (_, _, body) = sent(&mut core(), Err(SendError::Handler("no".into())));
        assert_eq!(body.kind(), ResponseKind::HandlerFailed);
        assert_eq!(body.error, "no");
        assert_eq!(body.reply, b"");
    }

    #[test]
    fn each_way_of_never_running_says_so() {
        for reason in [
            NeverRan::Refused(RefuseReason::LoadFailed),
            NeverRan::Refused(RefuseReason::MailboxFull),
            NeverRan::NoConnection,
            NeverRan::BudgetUsed,
            NeverRan::TooLarge,
            NeverRan::TooManyWaiting,
        ] {
            let (_, _, body) = sent(&mut core(), Err(SendError::NeverRan(reason.clone())));
            assert_eq!(body.kind(), ResponseKind::NeverRan, "{reason:?}");
            assert_eq!(body.error, format!("{reason:?}"));
        }
    }

    #[test]
    fn an_unknown_ending_says_a_handler_may_have_run() {
        let (_, _, body) = sent(
            &mut core(),
            Err(SendError::Unknown("the connection broke".into())),
        );
        assert_eq!(body.kind(), ResponseKind::Unknown);
        assert_eq!(body.error, "the connection broke");
    }

    #[test]
    fn a_reply_too_large_to_carry_back_still_gets_a_response() {
        let mut core = core();
        let (_, _, body) = sent(&mut core, Ok(vec![7; 4 * 1024]));
        assert_eq!(body.kind(), ResponseKind::Unknown);
        assert!(body.error.contains("too large"), "{}", body.error);
        assert_eq!(body.label, "t7");
        assert_eq!(core.counts().replies_too_large, 1);
    }

    #[test]
    fn a_plain_send_gets_no_response_and_only_its_error_leaves_a_trace() {
        let mut core = core();
        let plain = |result| Event::Ended {
            from: "account/1".into(),
            message: 9,
            kept: None,
            result,
        };
        assert_eq!(core.step(plain(Ok(vec![]))), []);
        let error = SendError::Unknown("broke".into());
        assert_eq!(
            core.step(plain(Err(error.clone()))),
            [Effect::SendLost {
                from: "account/1".into(),
                message: 9,
                error,
            }]
        );
        assert_eq!(core.counts().sends_lost, 1);
        assert_eq!(core.in_flight(), 0);
        core.validate().unwrap();
    }

    #[test]
    fn a_response_that_arrives_ends_quietly() {
        let mut core = core();
        let (_, call, _) = sent(&mut core, Ok(vec![]));
        assert_eq!(core.in_flight(), 1);
        assert_eq!(
            core.step(Event::ResponseEnded {
                call,
                result: Ok(vec![])
            }),
            []
        );
        assert_eq!(core.in_flight(), 0);
        assert_eq!(core.counts().responses_delivered, 1);
        core.validate().unwrap();
    }

    #[test]
    fn a_response_that_does_not_get_through_is_reported_once_and_not_sent_again() {
        for error in [
            SendError::NeverRan(NeverRan::BudgetUsed),
            SendError::Unknown("broke".into()),
            SendError::Handler("the Response's own handler failed".into()),
        ] {
            let mut core = core();
            let (_, call, _) = sent(&mut core, Ok(vec![]));
            let end = Event::ResponseEnded {
                call,
                result: Err(error.clone()),
            };
            assert_eq!(
                core.step(end.clone()),
                [Effect::ResponseLost {
                    to: "account/1".into(),
                    label: "t7".into(),
                    error,
                }]
            );
            assert_eq!(core.counts().responses_lost, 1);
            core.validate().unwrap();
            assert_eq!(
                core.step(end),
                [],
                "an ending for a call it no longer holds"
            );
        }
    }

    #[test]
    fn a_kept_value_nobody_can_read_sends_nothing() {
        for kept in [
            vec![],
            vec![0, 9, b'x'],
            frame::encode(TAG, &[0xff]).unwrap(),
        ] {
            let mut core = core();
            let effects = core.step(Event::Ended {
                from: "account/1".into(),
                message: 1,
                kept: Some(kept),
                result: Ok(vec![]),
            });
            assert!(
                matches!(effects.as_slice(), [Effect::BadKept { from, .. }] if from == "account/1"),
                "{effects:?}"
            );
            assert_eq!(core.in_flight(), 0);
            assert_eq!(core.counts().bad_kept, 1);
            core.validate().unwrap();
        }
    }

    #[test]
    fn each_response_has_its_own_call_and_they_end_in_any_order() {
        let mut core = core();
        let (_, first, _) = sent(&mut core, Ok(vec![]));
        let (_, second, _) = sent(&mut core, Ok(vec![]));
        assert_ne!(first, second);
        core.step(Event::ResponseEnded {
            call: second,
            result: Ok(vec![]),
        });
        core.validate().unwrap();
        core.step(Event::ResponseEnded {
            call: first,
            result: Ok(vec![]),
        });
        core.validate().unwrap();
        assert_eq!(core.counts().responses_delivered, 2);
    }

    #[test]
    fn its_calls_stay_clear_of_the_routers_and_of_application_codes() {
        assert!(!Requests::owns(1));
        assert!(!Requests::owns(1 << 40));
        assert_eq!(RESPONSE_CALLS & (1 << 63), 0);
    }
}
