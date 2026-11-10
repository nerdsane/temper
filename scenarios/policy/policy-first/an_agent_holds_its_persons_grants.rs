//! covers = ["S-AUTH-08", "S-POLICY-03"]
//! route = "dst"
//!
//! Sesh, decision 134: "I think it gets the person's roles." An agent acting for a person holds that person's grants at
//! the policy door: its roles, its groups and its ownership. So an agent acting for Fay, a filer, makes a filer's moves,
//! first moves included. An agent acting for Gus, who holds nothing, is refused. A move the policy reserves for a
//! person, here a forbid of every agent beside the filer's permit, refuses Fay's agent though Fay holds the role, and Fay
//! makes it herself. A stranger's agent borrows no one's role, not even one whose own id is Fay's. Every move Fay's agent
//! commits keeps the agent as its principal and Fay as who it acts for. It holds under the seed's faults.
use super::world::{
    Script, amount, app_of_persons, could_not_start, id, n, name, person, reply_of, served, with_faults,
};
use crate::Ending;
use temper_ir::kinds::App;
use temper_ir::kinds::policy::{ActionRef, Decision, Grantable, ReadFields, RecordRef, RoleRef, Statement, What, Who};
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::limits::POLICY_WORK;
use temper_kernel::commit::CommitRecord;
use temper_kernel::commit::{MachineFrom, MoveReply, MoveTable, RefusedFor, Serving};
use temper_kernel::log::LOG_PREFIX;
use temper_kernel::policy::{Authority, HeldGrant, PolicyDoor};
use temper_policy::CedarDoor;
use temper_sim::{Failure, Schedule};
use temper_step::TransitionTable;

const FILER: &str = "filer";
/// The world's ear holds Carol, her agent and Dave to one answer as strangers, so these are others.
const FAY: &str = "fay";
const GUS: &str = "gus";
const HAL: &str = "hal";

fn moves(decision: Decision, who: Who, actions: &[&str]) -> Statement {
    Statement {
        decision,
        who,
        what: What::Moves {
            record: RecordRef(name(super::world::CASE)),
            actions: actions.iter().map(|one| ActionRef(name(one))).collect(),
        },
        condition: None,
    }
}

/// The world's case app, where only a filer makes a case's moves, and only a person who is a filer closes one.
fn filers_app() -> App {
    let mut app = app_of_persons();
    let filer = || Who::Role(RoleRef(name(FILER)));
    app.policy.roles = vec![name(FILER)];
    app.policy.statements = vec![
        moves(
            Decision::Permit,
            filer(),
            &["File", "Log", "Hold", "Release", "Settle", "Close"],
        ),
        moves(Decision::Forbid, Who::Caller(CallerKind::AgentForPerson), &["Close"]),
        Statement {
            decision: Decision::Permit,
            who: filer(),
            what: What::Reads {
                record: RecordRef(name(super::world::CASE)),
                fields: ReadFields::All,
            },
            condition: None,
        },
    ];
    app
}

/// Fay is a filer. No grant names anyone else.
fn grants() -> Authority {
    Authority::of(vec![HeldGrant {
        holder: id(FAY),
        gives: Grantable::Role(RoleRef(name(FILER))),
    }])
}

#[derive(Debug)]
pub struct Filers;
impl MoveTable for Filers {
    fn table() -> TransitionTable {
        TransitionTable::new(filers_app())
    }
    fn serving() -> Serving {
        served()
    }
    fn policy() -> Option<(Box<dyn PolicyDoor>, Authority)> {
        Some((Box::new(CedarDoor::new(&filers_app(), POLICY_WORK.value())), grants()))
    }
}

type Run = Script<MachineFrom<Filers>>;

fn agent(own: &str, of: &str) -> Principal {
    Principal::verified_agent(id(own), id(of), None)
}

fn applies(
    run: &mut Run,
    who: &Principal,
    action: &str,
    case: &str,
    given: &[(&str, temper_ir::values::Value)],
) -> Result<(), Failure> {
    let answered = run.moved(who, action, case, given)?;
    match reply_of(&answered) {
        Some(MoveReply::Applied { .. }) => Ok(()),
        other => run.fail(format!(
            "{} acting for {:?} moving {action} on {case} must apply, and it answered {other:?}",
            who.id().as_str(),
            who.person().map(|one| one.as_str())
        )),
    }
}

fn refused_by_policy(
    run: &mut Run,
    who: &Principal,
    action: &str,
    case: &str,
    given: &[(&str, temper_ir::values::Value)],
) -> Result<(), Failure> {
    let (refused, _) = run.refused(who, action, case, given)?;
    if refused.reason != RefusedFor::PolicyRefused {
        return run.fail(format!(
            "{} acting for {:?} moving {action} on {case} must be refused by the policy, and heard {refused:?}",
            who.id().as_str(),
            who.person().map(|one| one.as_str())
        ));
    }
    Ok(())
}

/// Every commit on this case that Fay's agent made keeps it as the principal, acting for Fay.
fn recorded_as_the_agent(run: &Run, case: &str, agent_id: &str) -> Result<(), Failure> {
    let world = run.sim.world();
    let nodes = world.nodes();
    let rows = nodes.first().map(|view| view.rows(case, LOG_PREFIX));
    let Some(Ok(Some(rows))) = rows else {
        return run.fail(format!("no log of {case} to read: {rows:?}"));
    };
    let mut seen = 0;
    for (_, row) in &rows {
        let commit = CommitRecord::from_row(row).or_else(|why| run.fail(format!("a row does not read: {why:?}")))?;
        if commit.principal.id().as_str() != agent_id {
            continue;
        }
        seen += 1;
        if commit.principal.kind() != CallerKind::AgentForPerson || commit.principal.person() != Some(&id(FAY)) {
            return run.fail(format!(
                "a move of Fay's agent was recorded as {:?}, and it must keep the agent acting for Fay",
                commit.principal
            ));
        }
    }
    if seen == 0 {
        return run.fail(format!("no commit on {case} names Fay's agent"));
    }
    Ok(())
}

fn script(run: &mut Run) -> Result<(), Failure> {
    let mut rng = Schedule::stream(run.seed, "an_agent_holds_its_persons_grants");
    let number = rng.choose(1_000);
    let (fay, fays_agent) = (person(FAY), agent("agent-of-fay", FAY));
    let case = format!("c{number}");

    // Fay's agent holds Fay's role: a first move, and moves on what it made.
    applies(run, &fays_agent, "File", &case, &amount(1))?;
    applies(run, &fays_agent, "Log", &case, &n(1))?;
    applies(run, &fays_agent, "Hold", &case, &[])?;
    applies(run, &fays_agent, "Release", &case, &[])?;

    // An agent of a person who holds nothing holds nothing, and so does Gus.
    for who in [agent("agent-of-gus", GUS), person(GUS)] {
        refused_by_policy(run, &who, "File", &format!("d{number}"), &amount(1))?;
        refused_by_policy(run, &who, "Log", &case, &n(1))?;
    }

    // A move reserved for a person: Fay's agent may not close, though Fay holds the role, and Fay may.
    refused_by_policy(run, &fays_agent, "Close", &case, &[])?;
    applies(run, &fay, "Log", &case, &n(2))?;
    applies(run, &fay, "Settle", &case, &[])?;
    applies(run, &fay, "Close", &case, &[])?;

    // A stranger's agent borrows no one's role, not even one whose own id is Fay's.
    for stranger in [agent("agent-of-hal", HAL), agent(FAY, HAL)] {
        refused_by_policy(run, &stranger, "File", &format!("e{number}"), &amount(1))?;
        refused_by_policy(run, &stranger, "Reopen", &case, &[])?;
    }

    recorded_as_the_agent(run, &case, "agent-of-fay")?;

    // The same under the seed's faults, on a case of its own.
    run.sim.run(&mut run.ear)?;
    let after = format!("after-{number}");
    applies(run, &fays_agent, "File", &after, &amount(2))?;
    refused_by_policy(run, &agent("agent-of-gus", GUS), "Log", &after, &n(1))?;
    refused_by_policy(run, &fays_agent, "Close", &after, &[])?;
    recorded_as_the_agent(run, &after, "agent-of-fay")
}

pub fn run(seed: u64) -> Ending {
    let mut run = match Run::start(seed, with_faults()) {
        Ok(run) => run,
        Err(failure) => return could_not_start(failure),
    };
    let went = script(&mut run);
    run.ended(went)
}
