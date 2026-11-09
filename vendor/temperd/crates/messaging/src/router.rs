//! One `Messaging` and one `Engine`, working as one. Both the simulator and production call only
//! this, the way `Engine` joins `Execution` and `Node`.
//!
//! The two sides never call each other. Each one's output becomes the other's input here, and
//! everything that touches the outside world leaves as an [`Output`]. `step` is a pure function of
//! the state and its input, so a recorded list of inputs replays to the same outputs.
use crate::{
    Config, Local, SendError, WireId,
    core::{Effect, Event, Messaging},
    wire::{Answer, Envelope},
};
use std::collections::{BTreeMap, VecDeque};
use temperd_execution::{
    Message, MessageId, Outcome, READ_POINTER,
    engine::{Engine, Input as EngineInput, Output as EngineOutput},
};
use temperd_ownership::{Activation, Effect as OwnerEffect, Now, Process};
use temperd_storage::node::IoId;

/// Calls the router makes up for a handler's messages sit in the top half, apart from its callers'.
const DELIVERY_CALLS: u64 = 1 << 63;
/// The same for what a start hook asks of an app's control actor.
const HOOK_CALLS: u64 = 1 << 62;

#[derive(Clone, Debug)]
pub enum Input {
    /// Boot, the timer, a shutdown, a bucket's answer, or the executor's report.
    Engine(EngineInput),
    /// Code on this node sends a message.
    Send {
        call: u64,
        actor: String,
        body: Vec<u8>,
        limit_ms: Option<u64>,
        wait_ms: Option<u64>,
        has_caller: bool,
        retry_ms: Option<u64>,
    },
    Opened {
        peer: u64,
    },
    OpenFailed {
        peer: u64,
    },
    Broke {
        peer: u64,
    },
    Answered {
        id: WireId,
        answer: Answer,
    },
    Arrived {
        stream: u64,
        envelope: Envelope,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Output {
    /// Everything the engine says, as it says it. A lookup's read leaves as its `Send`.
    Engine(EngineOutput),
    /// For observers: this message goes to Execution now, under this name.
    Received(Message),
    Open {
        peer: u64,
        address: String,
    },
    Transmit {
        peer: u64,
        envelope: Envelope,
    },
    Respond {
        stream: u64,
        answer: Answer,
    },
    /// How a caller's message ended.
    Finish {
        call: u64,
        result: Result<Vec<u8>, SendError>,
    },
    /// How a handler's message ended, for a log line. It has nobody to tell.
    DeliveryEnded {
        from: String,
        message: MessageId,
        result: Result<Vec<u8>, SendError>,
    },
}

#[derive(Debug)]
enum Todo {
    Core(Event),
    /// The engine's word on an actor can change while this waits, so it is read at the last moment.
    AskLocal(String),
    Deliver {
        call: u64,
        actor: String,
        body: Vec<u8>,
    },
    /// The same goes for a wake on its way out.
    Wake {
        actor: String,
        entry: String,
    },
    /// And for whether this node can take a wake that got here.
    TakeWake {
        message: MessageId,
        actor: String,
        entry: String,
    },
    /// A start hook's read of the app's pointer, from the control actor's holder wherever it is.
    AskPointer {
        call: u64,
        actor: String,
    },
    Engine(EngineInput),
}

#[derive(Debug)]
pub struct Router {
    core: Messaging,
    engine: Engine,
    deliveries: BTreeMap<u64, (String, MessageId)>,
    next_delivery: u64,
    /// The activation whose start hook each of these calls is for.
    hooks: BTreeMap<u64, Activation>,
    next_hook: u64,
    /// How long a start hook's read may take.
    hook_limit_ms: u64,
    todo: VecDeque<Todo>,
    out: Vec<Output>,
}

impl Router {
    pub fn new(
        process: Process,
        address: impl Into<String>,
        messaging: Config,
        execution: temperd_execution::Config,
        storage: temperd_storage::Config,
    ) -> Self {
        let config = Config {
            loaded_limit: execution.loaded_limit,
            ..messaging
        };
        Self {
            core: Messaging::new(process, config),
            engine: Engine::new(process, address, execution, storage),
            deliveries: BTreeMap::new(),
            next_delivery: 0,
            hooks: BTreeMap::new(),
            next_hook: 0,
            hook_limit_ms: execution.hook_limit_ms,
            todo: VecDeque::new(),
            out: vec![],
        }
    }
    #[must_use]
    pub const fn engine(&self) -> &Engine {
        &self.engine
    }
    #[must_use]
    pub const fn messaging(&self) -> &Messaging {
        &self.core
    }
    /// The delay until the next timer anywhere in here.
    #[must_use]
    pub fn next_wakeup_ms(&self, now: Now) -> Option<u64> {
        match (
            self.core.next_wakeup_ms(now),
            self.engine.next_wakeup_ms(now),
        ) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }
    fn local(&self, actor: &str) -> Local {
        let execution = self.engine.execution();
        Local {
            holds: execution.holds(actor),
            room: execution.has_room(),
        }
    }

    pub fn step(&mut self, now: Now, input: Input) -> Vec<Output> {
        match input {
            Input::Engine(EngineInput::Completed(IoId::Messaging(id), response)) => {
                self.todo
                    .push_back(Todo::Core(Event::Completed(id, response)));
            }
            Input::Engine(EngineInput::Timer) => {
                self.todo.push_back(Todo::Core(Event::Timer));
                self.todo.push_back(Todo::Engine(EngineInput::Timer));
            }
            Input::Engine(input) => self.todo.push_back(Todo::Engine(input)),
            Input::Send {
                call,
                actor,
                body,
                limit_ms,
                wait_ms,
                has_caller,
                retry_ms,
            } => {
                let local = self.local(&actor);
                self.todo.push_back(Todo::Core(Event::Send {
                    call,
                    actor,
                    body,
                    limit_ms,
                    wait_ms,
                    has_caller,
                    retry_ms,
                    local,
                }));
            }
            Input::Opened { peer } => self.todo.push_back(Todo::Core(Event::Opened { peer })),
            Input::OpenFailed { peer } => {
                self.todo.push_back(Todo::Core(Event::OpenFailed { peer }));
            }
            Input::Broke { peer } => self.todo.push_back(Todo::Core(Event::Broke { peer })),
            Input::Answered { id, answer } => {
                self.todo
                    .push_back(Todo::Core(Event::Answered { id, answer }));
            }
            Input::Arrived { stream, envelope } => {
                let local = self.local(&envelope.actor);
                self.todo.push_back(Todo::Core(Event::Arrived {
                    stream,
                    envelope,
                    local,
                }));
            }
        }
        while let Some(todo) = self.todo.pop_front() {
            match todo {
                Todo::Core(event) => {
                    for effect in self.core.step(now, event) {
                        self.effect(effect);
                    }
                }
                Todo::AskLocal(actor) => {
                    let local = self.local(&actor);
                    for effect in self.core.step(now, Event::LocalIs { actor, local }) {
                        self.effect(effect);
                    }
                }
                Todo::Deliver { call, actor, body } => {
                    let local = self.local(&actor);
                    let event = Event::Send {
                        call,
                        actor,
                        body,
                        limit_ms: None,
                        wait_ms: None,
                        has_caller: false,
                        retry_ms: None,
                        local,
                    };
                    for effect in self.core.step(now, event) {
                        self.effect(effect);
                    }
                }
                Todo::Wake { actor, entry } => {
                    let local = self.local(&actor);
                    let event = Event::Wake {
                        actor,
                        entry,
                        local,
                    };
                    for effect in self.core.step(now, event) {
                        self.effect(effect);
                    }
                }
                Todo::AskPointer { call, actor } => {
                    let local = self.local(&actor);
                    let event = Event::Send {
                        call,
                        actor,
                        body: READ_POINTER.to_vec(),
                        limit_ms: None,
                        wait_ms: Some(self.hook_limit_ms),
                        has_caller: false,
                        retry_ms: None,
                        local,
                    };
                    for effect in self.core.step(now, event) {
                        self.effect(effect);
                    }
                }
                Todo::TakeWake {
                    message,
                    actor,
                    entry,
                } => {
                    // A wake's load answers nobody, so a node that admits nothing says so here, as
                    // `receive` does for a message. Its sender then drops the route and looks again,
                    // and a later scan finds the owner's lease run out.
                    let event = match self.engine.execution().refusal() {
                        Some(reason) => Event::Refuse { message, reason },
                        None => {
                            for output in self.engine.step(now, EngineInput::Wake { actor, entry })
                            {
                                self.engine_output(output);
                            }
                            Event::Reply {
                                message,
                                outcome: Outcome::Ok(vec![]),
                            }
                        }
                    };
                    for effect in self.core.step(now, event) {
                        self.effect(effect);
                    }
                }
                Todo::Engine(input) => {
                    for output in self.engine.step(now, input) {
                        self.engine_output(output);
                    }
                }
            }
        }
        std::mem::take(&mut self.out)
    }

    fn effect(&mut self, effect: Effect) {
        match effect {
            Effect::Read(request) => self.out.push(Output::Engine(EngineOutput::Send(
                IoId::Messaging(request.id),
                request.operation,
            ))),
            Effect::GiveUp { actor, etag, epoch } => {
                self.todo
                    .push_back(Todo::Engine(EngineInput::GiveUp { actor, etag, epoch }));
            }
            Effect::AskLocal { actor } => self.todo.push_back(Todo::AskLocal(actor)),
            Effect::Open { peer, address } => self.out.push(Output::Open { peer, address }),
            Effect::Transmit { peer, envelope } => {
                self.out.push(Output::Transmit { peer, envelope });
            }
            Effect::Respond { stream, answer } => self.out.push(Output::Respond { stream, answer }),
            Effect::Receive(message) => {
                self.out.push(Output::Received(message.clone()));
                self.todo
                    .push_back(Todo::Engine(EngineInput::Receive(message)));
            }
            Effect::Wake {
                message,
                actor,
                entry,
            } => {
                self.todo.push_back(Todo::TakeWake {
                    message,
                    actor,
                    entry,
                });
            }
            Effect::WakeNotSent { entry } => {
                self.todo
                    .push_back(Todo::Engine(EngineInput::WakeNotSent { entry }));
            }
            Effect::Finish { call, result } => {
                if let Some(activation) = self.hooks.remove(&call) {
                    let pointer = match result {
                        Ok(bytes) => Ok((!bytes.is_empty()).then_some(bytes)),
                        Err(error) => Err(format!("{error:?}")),
                    };
                    self.todo.push_back(Todo::Engine(EngineInput::PointerRead {
                        activation,
                        pointer,
                    }));
                    return;
                }
                match self.deliveries.remove(&call) {
                    Some((from, message)) => self.out.push(Output::DeliveryEnded {
                        from,
                        message,
                        result,
                    }),
                    None => self.out.push(Output::Finish { call, result }),
                }
            }
        }
    }

    fn engine_output(&mut self, output: EngineOutput) {
        // A wake's way from here is this layer's, so no executor hears of it.
        if let EngineOutput::Wake { actor, entry } = output {
            self.todo.push_back(Todo::Wake { actor, entry });
            return;
        }
        match &output {
            EngineOutput::Reply { message, outcome } => {
                self.todo.push_back(Todo::Core(Event::Reply {
                    message: *message,
                    outcome: outcome.clone(),
                }));
            }
            EngineOutput::Refuse { message, reason } => {
                self.todo.push_back(Todo::Core(Event::Refuse {
                    message: *message,
                    reason: reason.clone(),
                }));
            }
            EngineOutput::GaveUp { actor, result } => {
                self.todo.push_back(Todo::Core(Event::GaveUp {
                    actor: actor.clone(),
                    result: *result,
                }));
            }
            EngineOutput::Deliver { from, message } => {
                self.next_delivery += 1;
                let call = DELIVERY_CALLS | self.next_delivery;
                self.deliveries.insert(call, (from.clone(), message.id));
                self.todo.push_back(Todo::Deliver {
                    call,
                    actor: message.to.clone(),
                    body: message.body.clone(),
                });
            }
            EngineOutput::PointerWanted {
                activation,
                control,
            } => {
                self.next_hook += 1;
                let call = HOOK_CALLS | self.next_hook;
                self.hooks.insert(call, activation.clone());
                self.todo.push_back(Todo::AskPointer {
                    call,
                    actor: control.clone(),
                });
            }
            EngineOutput::WakeMoved {
                actor,
                node,
                address,
                entries,
            } => {
                for entry in entries {
                    self.todo.push_back(Todo::Core(Event::WakeMoved {
                        actor: actor.clone(),
                        node: *node,
                        address: address.clone(),
                        entry: entry.clone(),
                    }));
                }
            }
            EngineOutput::Owner(OwnerEffect::Stopped(_)) => {
                self.todo.push_back(Todo::Core(Event::Stop));
            }
            _ => {}
        }
        self.out.push(Output::Engine(output));
    }
}
