//! covers = ["S-AUTH-08", "S-POLICY-09"]
//! route = "dst"
//!
//! Sesh, decision 164 (d): an agent acting for an app's owner may do "Everything an owner can", giving and taking grants
//! and roles and changing the owners, as it holds that person's grants at the door (decision 134). On a real node's
//! control actor, Olga's agent gives Zoe the filer role and takes it back, makes Zoe an owner and takes her ownership
//! again, and each is committed with the agent as its principal acting for Olga. While Zoe owns, her agent changes Carl's
//! role; once she doesn't, it changes nothing. An agent of a person who owns nothing gets nothing more: Carl's, and one
//! whose own id is Olga's acting for Carl. No one takes the last owner. Olga and Carl, calling as themselves, are as
//! before: Olga's own changes commit as hers, and Carl's are refused. Then the same are asked in the order the seed
//! draws, under its faults, and every change the log holds was a current owner's or an agent's for one; after them, the
//! same again on what the node kept.
use super::world::{
    Drawn, Script, app_of_persons, carols_agent, could_not_start, id, name, person, served, with_faults,
};
use crate::Ending;
use temper_ir::kinds::App;
use temper_ir::kinds::policy::{ActionRef, Decision, Grantable, ReadFields, RecordRef, RoleRef, Statement, What, Who};
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_kernel::commit::CommitRecord;
use temper_kernel::control::{ControlRefusal, ControlReply, ControlRequest, GrantAsked, grants_in, owners_in};
use temper_kernel::log::LOG_PREFIX;
use temper_kernel::served::{HeldBundle, ServedMachine};
use temper_sim::{Event, Failure, Options, Schedule};

const TENANT: u128 = 9;
const APP: u128 = 92;
const FILER: &str = "filer";
const OLGA: &str = "olga";
const ZOE: &str = "zoe";
const CARL: &str = "carl";
const OLGAS_AGENT: &str = "agent-of-olga";
const ZOES_AGENT: &str = "agent-of-zoe";

type Node = Script<ServedMachine>;

/// Whether a change gives its grant or takes it.
#[derive(Clone, Copy)]
enum Change {
    Gives,
    Takes,
}

impl Change {
    const fn back(self) -> Self {
        match self {
            Self::Gives => Self::Takes,
            Self::Takes => Self::Gives,
        }
    }
}

fn actor_of(called: &str) -> String {
    format!("t{TENANT:032x}-a{APP:032x}-{called}")
}

fn agent(own: &str, of: &str) -> Principal {
    Principal::verified_agent(id(own), id(of), None)
}

fn filer() -> Grantable {
    Grantable::Role(RoleRef(name(FILER)))
}

fn role_of(holder: &str) -> GrantAsked {
    GrantAsked::of(id(holder), filer())
}

fn ownership_of(holder: &str) -> GrantAsked {
    GrantAsked::of(id(holder), Grantable::Ownership)
}

/// Who owns nothing, and the agents of those who own nothing, whatever their own ids.
fn others() -> [Principal; 4] {
    [
        person(CARL),
        agent("agent-of-carl", CARL),
        agent(OLGA, CARL),
        carols_agent(),
    ]
}

/// The world's case app, which declares the filer role, so the control actor may give it. A filer makes a case's moves,
/// and any person reads.
fn filers_app() -> App {
    let mut app = app_of_persons();
    app.policy.roles = vec![name(FILER)];
    app.policy.statements = vec![
        Statement {
            decision: Decision::Permit,
            who: Who::Role(RoleRef(name(FILER))),
            what: What::Moves {
                record: RecordRef(name(super::world::CASE)),
                actions: ["File", "Log", "Hold", "Release"]
                    .iter()
                    .map(|one| ActionRef(name(one)))
                    .collect(),
            },
            condition: None,
        },
        Statement {
            decision: Decision::Permit,
            who: Who::Caller(CallerKind::Person),
            what: What::Reads {
                record: RecordRef(name(super::world::CASE)),
                fields: ReadFields::All,
            },
            condition: None,
        },
    ];
    app
}

/// Who a principal is, in a failure's words.
fn said(who: &Principal) -> String {
    match (who.kind(), who.acting_for()) {
        (CallerKind::AgentForPerson, Some(person)) => format!("{} acting for {}", who.id().as_str(), person.as_str()),
        _ => format!("{} ({:?})", who.id().as_str(), who.kind()),
    }
}

/// The control actor's log as the node holds it, which it holds once the actor has answered there.
fn control_log(run: &Node) -> Result<Vec<CommitRecord>, Failure> {
    let control = actor_of("control");
    let world = run.sim.world();
    let nodes = world.nodes();
    let rows = nodes.first().map(|view| view.rows(&control, LOG_PREFIX));
    let Some(Ok(Some(rows))) = rows else {
        return run.fail(format!("no log of {control} to read: {rows:?}"));
    };
    rows.iter()
        .map(|(_, row)| CommitRecord::from_row(row).or_else(|why| run.fail(format!("a row does not read: {why:?}"))))
        .collect()
}

/// A caller's change, as the control actor is asked it, under this key.
fn change_body(who: &Principal, grant: GrantAsked, change: Change, key: String) -> Result<Vec<u8>, String> {
    let principal = who.clone();
    let asked = match change {
        Change::Gives => ControlRequest::Give { grant, principal, key },
        Change::Takes => ControlRequest::Take { grant, principal, key },
    };
    asked.to_bytes().map_err(|why| format!("no form: {why:?}"))
}

/// What the control actor answers this caller's change, asked under a key of its own.
fn asked(run: &mut Node, who: &Principal, grant: GrantAsked, change: Change) -> Result<ControlReply, Failure> {
    let key = run.ear.next_key();
    let body = change_body(who, grant, change, key).or_else(|why| run.fail(why))?;
    match run.call(&actor_of("control"), &body)? {
        Event::Answered { reply, .. } => {
            ControlReply::from_bytes(&reply).or_else(|why| run.fail(format!("a control reply did not read: {why:?}")))
        }
        other => run.fail(format!("the control actor was asked and ended in {other:?}")),
    }
}

/// The app's first owner, as its making records her.
fn olga_owns_the_app(run: &mut Node) -> Result<(), Failure> {
    let first = ControlRequest::first_owner(0, id(OLGA)).or_else(|why| run.fail(format!("{why:?}")))?;
    let body = first.to_bytes().or_else(|why| run.fail(format!("{why:?}")))?;
    let answered = run.call(&actor_of("control"), &body)?;
    match &answered {
        Event::Answered { reply, .. }
            if matches!(ControlReply::from_bytes(reply), Ok(ControlReply::Committed { .. })) =>
        {
            Ok(())
        }
        other => run.fail(format!("the app's first owner was not recorded: {other:?}")),
    }
}

/// This change commits, and the commit it answers with is this caller's, as the log holds it: an agent as its principal
/// acting for its person, and a person as themselves.
fn commits(run: &mut Node, who: &Principal, grant: GrantAsked, change: Change, what: &str) -> Result<(), Failure> {
    let reply = asked(run, who, grant, change)?;
    let ControlReply::Committed { position } = reply else {
        return run.fail(format!(
            "{what}, by {}, must commit, and the control actor said {reply:?}",
            said(who)
        ));
    };
    let log = control_log(run)?;
    let Some(made) = log.iter().find(|commit| commit.position == position) else {
        return run.fail(format!(
            "{what} answered at {position}, and the log holds no commit there"
        ));
    };
    if made.principal != *who {
        return run.fail(format!(
            "{what} must be recorded as {}'s, and the log holds it as {:?}",
            said(who),
            made.principal
        ));
    }
    Ok(())
}

/// This change is refused, as no current owner's, and leaves the log as it was.
fn refused(run: &mut Node, who: &Principal, grant: GrantAsked, change: Change, what: &str) -> Result<(), Failure> {
    let before = control_log(run)?.len();
    let reply = asked(run, who, grant, change)?;
    let ControlReply::Refused {
        reason: ControlRefusal::NotAnOwner,
    } = reply
    else {
        return run.fail(format!(
            "{what}, by {}, must be refused as no owner's, and the control actor said {reply:?}",
            said(who)
        ));
    };
    let after = control_log(run)?.len();
    if after != before {
        return run.fail(format!(
            "{what} was refused, and the log went from {before} commits to {after}"
        ));
    }
    Ok(())
}

/// Who holds the filer role, and who owns the app, at the end of the control actor's log, as the kernel reads them.
fn standing(run: &Node) -> Result<(Vec<String>, Vec<String>), Failure> {
    let log = control_log(run)?;
    let roles = grants_in(&log)
        .into_iter()
        .filter(|one| one.gives == filer())
        .map(|one| one.holder.as_str().to_owned())
        .collect();
    let owners = owners_in(&log).iter().map(|one| one.as_str().to_owned()).collect();
    Ok((roles, owners))
}

fn stands(run: &Node, roles: &[&str], owners: &[&str], after: &str) -> Result<(), Failure> {
    let (held, owning) = standing(run)?;
    if held != roles || owning != owners {
        return run.fail(format!(
            "after {after}, the filer role must be {roles:?}'s and the app {owners:?}'s, and the log says {held:?} and {owning:?}"
        ));
    }
    Ok(())
}

/// Every change of a grant the log holds was made by a current owner, as themselves or through an agent acting for
/// them, judged at the point of the log it stands at; the platform's record of the first owner is no caller's change.
fn each_change_was_an_owners(run: &Node, during: &str) -> Result<(), Failure> {
    let log = control_log(run)?;
    for (at, commit) in log.iter().enumerate() {
        let by = &commit.principal;
        let person = match by.kind() {
            CallerKind::Platform => continue,
            CallerKind::Person => Some(by.id()),
            CallerKind::AgentForPerson => by.acting_for(),
            CallerKind::App | CallerKind::Anonymous => None,
        };
        let owners = log.get(..at).map(owners_in).unwrap_or_default();
        if !person.is_some_and(|person| owners.contains(person)) {
            return run.fail(format!(
                "{during}, the log holds a change at {} by {}, who was no owner or owner's agent then: owners {owners:?}",
                commit.position,
                said(by)
            ));
        }
    }
    Ok(())
}

/// Olga's agent makes Zoe an owner and takes it back, and Zoe's agent may change Carl's role only between.
fn an_owner_made_and_unmade(run: &mut Node, olgas_agent: &Principal, carl_holds: bool) -> Result<(), Failure> {
    let zoes_agent = agent(ZOES_AGENT, ZOE);
    let (held, change, now_held): (&[&str], Change, &[&str]) = if carl_holds {
        (&[CARL], Change::Takes, &[])
    } else {
        (&[], Change::Gives, &[CARL])
    };
    commits(
        run,
        olgas_agent,
        ownership_of(ZOE),
        Change::Gives,
        "making Zoe an owner",
    )?;
    stands(run, held, &[OLGA, ZOE], "Olga's agent made Zoe an owner")?;
    let what = "Zoe's agent changing Carl's role while Zoe owns";
    commits(run, &zoes_agent, role_of(CARL), change, what)?;
    stands(run, now_held, &[OLGA, ZOE], "Zoe's agent changed Carl's role")?;
    commits(
        run,
        olgas_agent,
        ownership_of(ZOE),
        Change::Takes,
        "taking Zoe's ownership",
    )?;
    stands(run, now_held, &[OLGA], "Olga's agent took Zoe's ownership")?;
    let what = "Zoe's agent, once Zoe owns nothing, changing Carl's role";
    refused(run, &zoes_agent, role_of(CARL), change.back(), what)?;
    let what = "Zoe's agent, once Zoe owns nothing, making Zoe an owner";
    refused(run, &zoes_agent, ownership_of(ZOE), Change::Gives, what)
}

/// Anyone who isn't an owner or an owner's agent changes nothing, whatever its own id.
fn no_one_else_changes_anything(run: &mut Node) -> Result<(), Failure> {
    for who in &others() {
        refused(run, who, ownership_of(CARL), Change::Gives, "making Carl an owner")?;
        refused(run, who, role_of(ZOE), Change::Gives, "giving Zoe the filer role")?;
        refused(run, who, ownership_of(OLGA), Change::Takes, "taking Olga's ownership")?;
    }
    Ok(())
}

/// The last owner stays, whoever asks.
fn the_last_owner_stays(run: &mut Node, olga: &Principal, olgas_agent: &Principal) -> Result<(), Failure> {
    for who in [olgas_agent, olga] {
        let reply = asked(run, who, ownership_of(OLGA), Change::Takes)?;
        if !matches!(
            reply,
            ControlReply::Refused {
                reason: ControlRefusal::LastOwner
            }
        ) {
            return run.fail(format!(
                "{} took Olga's ownership, the last, and the control actor said {reply:?}",
                said(who)
            ));
        }
    }
    Ok(())
}

/// The seed's faults, with the control actor asked all along, in the order the seed draws: Olga's agent makes Zoe an
/// owner and takes it back and changes the role, Zoe's agent changes Carl's role, and everyone else tries to change
/// something. Each ask keeps its key, so it lands at most once. Some change of Olga's agent's must land. Then the faults
/// end, with the node up again.
fn under_the_seeds_faults(run: &mut Node, olgas_agent: &Principal) -> Result<(), Failure> {
    let control = actor_of("control");
    let mut asks = vec![
        (olgas_agent.clone(), ownership_of(ZOE), Change::Gives),
        (olgas_agent.clone(), ownership_of(ZOE), Change::Takes),
        (olgas_agent.clone(), role_of(ZOE), Change::Takes),
        (olgas_agent.clone(), role_of(CARL), Change::Gives),
        (agent(ZOES_AGENT, ZOE), role_of(CARL), Change::Takes),
    ];
    for who in others() {
        asks.push((who.clone(), ownership_of(CARL), Change::Gives));
        asks.push((who, role_of(ZOE), Change::Takes));
    }
    let mut load = Vec::new();
    for (who, grant, change) in asks {
        let key = run.ear.next_key();
        let body = change_body(&who, grant, change, key).or_else(|why| run.fail(why))?;
        load.push(Drawn::Body(control.clone(), body));
    }
    let before = control_log(run)?.len();
    run.ear.load = load;
    run.sim.run(&mut run.ear)?;
    // The faults end, and the node is up and serving again, as its supervisor brings it back.
    run.ear.load = Vec::new();
    run.sim.quiet(&mut run.ear)?;
    // A refusal asks the actor where it is now, before its log is read.
    let reply = asked(run, &person(CARL), ownership_of(CARL), Change::Gives)?;
    if !matches!(
        reply,
        ControlReply::Refused {
            reason: ControlRefusal::NotAnOwner
        }
    ) {
        return run.fail(format!(
            "after the seed's faults, Carl made himself an owner, and the control actor said {reply:?}"
        ));
    }
    let log = control_log(run)?;
    let agents = log
        .iter()
        .skip(before)
        .filter(|one| one.principal == *olgas_agent)
        .count();
    if agents == 0 {
        return run.fail("no change of Olga's agent's landed under the seed's faults, so this says nothing of them");
    }
    each_change_was_an_owners(run, "under the seed's faults")
}

/// What the faults left, put back to the role with no one and the app with Olga alone, by Olga's agent.
fn put_back(run: &mut Node, olgas_agent: &Principal) -> Result<(), Failure> {
    let (roles, owners) = standing(run)?;
    if owners.iter().any(|one| one == ZOE) {
        commits(
            run,
            olgas_agent,
            ownership_of(ZOE),
            Change::Takes,
            "taking Zoe's ownership after the faults",
        )?;
    }
    for holder in roles {
        let what = format!("taking {holder}'s filer role after the faults");
        commits(run, olgas_agent, role_of(&holder), Change::Takes, &what)?;
    }
    stands(run, &[], &[OLGA], "Olga's agent put back what the faults left")
}

fn script(run: &mut Node) -> Result<(), Failure> {
    let mut rng = Schedule::stream(run.seed, "an_owners_agent_does_all_an_owner_does");
    let (olga, olgas_agent) = (person(OLGA), agent(OLGAS_AGENT, OLGA));
    olga_owns_the_app(run)?;

    // Olga's agent gives a role and takes it back, as Olga would.
    commits(
        run,
        &olgas_agent,
        role_of(ZOE),
        Change::Gives,
        "giving Zoe the filer role",
    )?;
    stands(run, &[ZOE], &[OLGA], "Olga's agent gave Zoe the filer role")?;
    commits(
        run,
        &olgas_agent,
        role_of(ZOE),
        Change::Takes,
        "taking Zoe's filer role",
    )?;
    stands(run, &[], &[OLGA], "Olga's agent took Zoe's filer role")?;

    // It changes the owners, and an owner it makes holds the same through an agent of her own.
    an_owner_made_and_unmade(run, &olgas_agent, false)?;
    no_one_else_changes_anything(run)?;
    the_last_owner_stays(run, &olga, &olgas_agent)?;

    // Olga as herself, as before an agent could: she gives Zoe the role and takes Carl's, in the order the seed draws.
    let gives_zoes = (role_of(ZOE), Change::Gives, "giving Zoe the filer role herself");
    let takes_carls = (role_of(CARL), Change::Takes, "taking Carl's filer role herself");
    let both = if rng.choose(2) == 0 {
        [gives_zoes, takes_carls]
    } else {
        [takes_carls, gives_zoes]
    };
    for (grant, change, what) in both {
        commits(run, &olga, grant, change, what)?;
    }
    stands(run, &[ZOE], &[OLGA], "Olga changed the role herself")?;
    each_change_was_an_owners(run, "before the seed's faults")?;

    // The seed's faults, then the same on what the node keeps.
    under_the_seeds_faults(run, &olgas_agent)?;
    put_back(run, &olgas_agent)?;
    commits(
        run,
        &olgas_agent,
        role_of(CARL),
        Change::Gives,
        "giving Carl the filer role after the faults",
    )?;
    an_owner_made_and_unmade(run, &olgas_agent, true)?;
    no_one_else_changes_anything(run)?;
    the_last_owner_stays(run, &olga, &olgas_agent)?;
    each_change_was_an_owners(run, "after the seed's faults")
}

pub fn run(seed: u64) -> Ending {
    let options = Options {
        apps: vec![(actor_of("any"), HeldBundle::of(filers_app(), served()))],
        seam: true,
        ..with_faults()
    };
    let mut run = match Node::start(seed, options) {
        Ok(run) => run,
        Err(failure) => return could_not_start(failure),
    };
    let went = script(&mut run);
    run.ended(went)
}
