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
use std::{
    collections::{BTreeMap, VecDeque},
    sync::Arc,
};
use temperd_execution::{
    Message, MessageId, READ_POINTER,
    actor::Release,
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
        /// A request at this node's edge waits on its answer (Execution's `Message::live`).
        live: bool,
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
    /// How a handler's message ended. `kept` is what `Outgoing::kept` held, so whoever runs the node
    /// can turn the ending into something for the actor that sent it. With none, it is for a log line.
    DeliveryEnded {
        from: String,
        message: MessageId,
        kept: Option<Vec<u8>>,
        result: Result<Vec<u8>, SendError>,
    },
    /// How a wake ended, for observers. Any ending but a loaded actor drops it, and a later scan
    /// sends it again.
    WakeEnded {
        actor: String,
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
        limit_ms: Option<u64>,
    },
    /// The same goes for a wake on its way out.
    Wake {
        actor: String,
        entry: String,
    },
    /// A start hook's read of the app's pointer, from the control actor's holder wherever it is, live when the
    /// load it serves is.
    AskPointer {
        call: u64,
        actor: String,
        live: bool,
    },
    Engine(EngineInput),
}

/// A handler's message on its way, and what goes back when it ends.
#[derive(Debug)]
struct Delivery {
    from: String,
    message: MessageId,
    kept: Option<Vec<u8>>,
}

#[derive(Debug)]
pub struct Router {
    core: Messaging,
    engine: Engine,
    deliveries: BTreeMap<u64, Delivery>,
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
    /// What this node's release can run. Its leases list those types from now on, and Messaging checks each message before any
    /// claim or handler.
    pub fn set_release(&mut self, release: Arc<dyn Release>) {
        self.engine.set_actor_types(release.types());
        self.core.set_release(release);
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
                live,
            } => {
                // Refuse before route lookup, including a cached remote route.
                // Existing sends, handler deliveries and budgeted retries continue.
                if has_caller
                    && retry_ms.is_none()
                    && self.engine.execution().refusal()
                        == Some(temperd_execution::RefuseReason::ShuttingDown)
                {
                    return vec![Output::Finish {
                        call,
                        result: Err(SendError::NeverRan(crate::NeverRan::Refused(
                            temperd_execution::RefuseReason::ShuttingDown,
                        ))),
                    }];
                }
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
                    live,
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
            self.carry(now, todo);
        }
        std::mem::take(&mut self.out)
    }

    fn carry(&mut self, now: Now, todo: Todo) {
        {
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
                Todo::Deliver {
                    call,
                    actor,
                    body,
                    limit_ms,
                } => {
                    let local = self.local(&actor);
                    let event = Event::Send {
                        call,
                        actor,
                        body,
                        limit_ms,
                        wait_ms: None,
                        has_caller: false,
                        retry_ms: None,
                        local,
                        // A handler's message leaves after its commit, and no request at the edge waits on it.
                        live: false,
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
                Todo::AskPointer { call, actor, live } => {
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
                        live,
                    };
                    for effect in self.core.step(now, event) {
                        self.effect(effect);
                    }
                }
                Todo::Engine(input) => {
                    let mut said = self.todo.len();
                    for output in self.engine.step(now, input) {
                        // An actor's let-go waits for what this step said before it: its sends, then its
                        // answers. Otherwise its owner hears the actor unloaded before a call into it ends,
                        // and a later step may load it again first (DST-FINDINGS 311).
                        if let EngineOutput::Owner(
                            OwnerEffect::Evicted(_)
                            | OwnerEffect::HandedOff(_)
                            | OwnerEffect::Unload { .. },
                        ) = &output
                        {
                            let before: Vec<Todo> = self.todo.drain(said..).collect();
                            for todo in before {
                                self.carry(now, todo);
                            }
                            said = self.todo.len();
                        }
                        self.engine_output(output);
                    }
                }
            }
        }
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
            Effect::Wake { actor, entry } => {
                self.todo
                    .push_back(Todo::Engine(EngineInput::Wake { actor, entry }));
            }
            Effect::WakeEnded { actor, result } => {
                self.out.push(Output::WakeEnded { actor, result });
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
                    Some(Delivery {
                        from,
                        message,
                        kept,
                    }) => self.out.push(Output::DeliveryEnded {
                        from,
                        message,
                        kept,
                        result,
                    }),
                    None => self.out.push(Output::Finish { call, result }),
                }
            }
        }
    }

    fn engine_output(&mut self, output: EngineOutput) {
        match &output {
            // The engine has handed this over, so nobody else carries it.
            EngineOutput::Wake { actor, entry } => {
                self.todo.push_back(Todo::Wake {
                    actor: actor.clone(),
                    entry: entry.clone(),
                });
                return;
            }
            EngineOutput::WakeTaken { actor } => {
                self.todo.push_back(Todo::Core(Event::WakeTaken {
                    actor: actor.clone(),
                }));
            }
            EngineOutput::WakeRefused { actor } => {
                self.todo.push_back(Todo::Core(Event::WakeRefused {
                    actor: actor.clone(),
                }));
            }
            EngineOutput::WakeMoved {
                actor,
                node,
                address,
            } => {
                self.todo.push_back(Todo::Core(Event::WakeMoved {
                    actor: actor.clone(),
                    node: *node,
                    address: address.clone(),
                }));
            }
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
                self.deliveries.insert(
                    call,
                    Delivery {
                        from: from.clone(),
                        message: message.id,
                        kept: message.kept.clone(),
                    },
                );
                self.todo.push_back(Todo::Deliver {
                    call,
                    actor: message.to.clone(),
                    body: message.body.clone(),
                    limit_ms: message.limit_ms,
                });
            }
            EngineOutput::PointerWanted {
                activation,
                control,
                live,
            } => {
                self.next_hook += 1;
                let call = HOOK_CALLS | self.next_hook;
                self.hooks.insert(call, activation.clone());
                self.todo.push_back(Todo::AskPointer {
                    call,
                    actor: control.clone(),
                    live: *live,
                });
            }
            EngineOutput::Owner(OwnerEffect::Stopped(_)) => {
                self.todo.push_back(Todo::Core(Event::Stop));
            }
            _ => {}
        }
        self.out.push(Output::Engine(output));
    }
}
