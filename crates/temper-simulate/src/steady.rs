//! The steady-input check (t-temper-v2-steady-input-dst), which the seed program runs before its seeds: from each start
//! admission's explorer gives, the app's timers fire again and again, every outside answer held the same and each module
//! run as a node runs it, and the kernel's own step checks the app's own rules on every move. The clock is the run's own,
//! so a quarter hour between fires costs what a second does.

use core::fmt;
use std::collections::BTreeMap;

use temper_ir::json::Json;
use temper_ir::kinds::App;
use temper_ir::kinds::principal::{CallerKind, Cause, Principal};
use temper_ir::limits::{POLICY_WORK, STEADY_FIRES, STEPS_ONE_SIMULATION_RUNS};
use temper_ir::seed_answer::SteadyAsked as Asked;
use temper_ir::values::{Name, OpaqueId};
use temper_kernel::commit::RefusedFor;
use temper_kernel::policy::Authority;
use temper_kernel::read::UnderPolicy;
use temper_policy::CedarAuthorizer;
use temper_step::one_move::TransitionTable;
use temper_wasm::{AppModules, ModuleHost, NamedArtefact};

use crate::world::{Actors, EgressReplies, Event, Grants, Shared, World, label, record_name, request_of};

/// Who asks the moves that reach a start, as the explorer's person asks them.
const STEADY_CALLER: &str = "the_steady_caller";

/// Why the check did not pass.
#[derive(Debug)]
pub enum SteadyFailed {
    /// No module engine started here.
    NoEngine,
    /// A module did not load, by its name: a node would refuse to serve the app.
    NotLoaded(Name),
    /// A move the fires led to would break one of the app's own rules: the start's asked moves, the move and its cause,
    /// its record, how many times the timers had fired by then, and the rule and its sentence.
    RuleBroken {
        asked: Vec<String>,
        action: Name,
        cause: &'static str,
        record: String,
        fires: u64,
        rule: Name,
        sentence: String,
    },
}

impl fmt::Display for SteadyFailed {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoEngine => write!(out, "no module engine started, so no module could run"),
            Self::NotLoaded(module) => write!(
                out,
                "module {} did not load, so no node would serve it",
                module.as_str()
            ),
            Self::RuleBroken {
                asked,
                action,
                cause,
                record,
                fires,
                rule,
                sentence,
            } => write!(
                out,
                "rule {} (\"{sentence}\") broke under steady input: after {}, with every outside answer held the same \
                 and each module run as a node runs it, the {cause} move {} on {record}, after its timers fired \
                 {fires} times, would break it, so the kernel refuses it: fix the move, or the rule",
                rule.as_str(),
                asked.join(", then "),
                action.as_str(),
            ),
        }
    }
}

/// The check on an app as a node holds it, with what admission compiled of its modules, from these starts, each outside
/// answer the one `replies` gives.
pub fn steady_of<R: EgressReplies>(
    app: &App,
    artefacts: &[NamedArtefact],
    starts: &[Vec<Asked>],
    mut replies: impl FnMut() -> R,
) -> Result<(), SteadyFailed> {
    if starts.is_empty() {
        return Ok(());
    }
    let host;
    let loaded = if app.module_contracts.is_empty() {
        None
    } else {
        host = ModuleHost::new().map_err(|_| SteadyFailed::NoEngine)?;
        let loaded = AppModules::load(&host, app, artefacts);
        Some(loaded.map_err(|refused| SteadyFailed::NotLoaded(refused.module))?)
    };
    let table = TransitionTable::new(app.clone());
    let authority = Authority::default();
    let shared = Shared {
        app,
        table: &table,
        modules: loaded.as_ref(),
        grants: Grants::Fixed(&authority),
        actors: Actors::Fresh,
        now_ms: 0,
    };
    let caller = Principal::verified(CallerKind::Person, OpaqueId::new(STEADY_CALLER.to_string()), None);
    let mut authorizer = Some(UnderPolicy::of(
        Box::new(CedarAuthorizer::new(app, POLICY_WORK.value())),
        Authority::default(),
    ));
    for start in starts {
        let Some(this_authorizer) = authorizer.take() else {
            return Ok(());
        };
        let mut world = World::new(&shared, this_authorizer, STEPS_ONE_SIMULATION_RUNS.value().0, replies());
        let broke = run_from(&mut world, start, &caller);
        authorizer = world.into_policy();
        broke?;
    }
    Ok(())
}

/// One run: the start's asked moves, then each armed timer fired until it has fired [`STEADY_FIRES`] times, none is
/// armed, or the run's steps run out; a move a fire led to that the app's own rule refuses ends it.
fn run_from<R: EgressReplies>(
    world: &mut World<'_, R>,
    start: &[Asked],
    caller: &Principal,
) -> Result<(), SteadyFailed> {
    let mut asked = Vec::new();
    for (set, action, record, input) in start {
        world.ask(
            0,
            request_of(set, action, record, input.clone(), caller),
            (Json::Null, 0),
        );
        asked.push(format!("{} {}", action.as_str(), record_name(set, record)));
    }
    let most = STEADY_FIRES.value().0;
    let mut fires: BTreeMap<(Name, OpaqueId, Name), u64> = BTreeMap::new();
    let mut read = 0;
    loop {
        for event in world.events.get(read..).unwrap_or_default() {
            let Event::Moved {
                cause,
                record: (set, id),
                action,
                ended,
                ..
            } = event
            else {
                continue;
            };
            if *cause == Cause::TimerFire {
                let fired = fires.entry((set.clone(), id.clone(), action.clone())).or_default();
                *fired = fired.saturating_add(1);
            }
            // A start's own asked move the rule refuses is the rules step's to judge; what the fires led to is this one's.
            if *cause != Cause::Request
                && let Err(RefusedFor::RuleBroken { rule, sentence }) = ended
            {
                return Err(SteadyFailed::RuleBroken {
                    asked,
                    action: action.clone(),
                    cause: label(*cause),
                    record: record_name(set, id),
                    fires: fires.values().sum(),
                    rule: rule.clone(),
                    sentence: sentence.0.trim().to_owned(),
                });
            }
        }
        read = world.events.len();
        let due = world
            .armed()
            .filter(|&(set, id, action, _)| {
                let key = (set.clone(), id.clone(), action.clone());
                fires.get(&key).copied().unwrap_or(0) < most
            })
            .map(|(.., due)| due)
            .min();
        let Some(due) = due else {
            return Ok(());
        };
        world.finish(due);
        if world.events.len() == read {
            return Ok(());
        }
    }
}
