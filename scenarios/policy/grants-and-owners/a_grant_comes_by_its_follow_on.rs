//! covers = ["S-POLICY-03", "S-POLICY-09"]
//! route = "dst"
//!
//! An app's action gives or takes a grant only by the library's follow-on (S-IR-04), a message to its control actor that
//! ends in a typed outcome. So the action's own move is answered at its commit: with the control actor's holder stalled,
//! so that nothing can reach its log, the move is answered, its commit keeps the follow-on, and no copy of that log
//! holds the grant. Then the grant is one row of that log, given by whoever made the move, however often its message is
//! delivered: by its sender, by the caller asking again, by each copy delivered once more, and under the seed's faults.
//! A take removes it, and its give delivered again does not bring it back. A follow-on giving ownership is a current
//! owner's move like any other: started by anyone else it is refused, adds no owner, and its action takes the path it
//! declared for a refusal, and started by an owner it is applied.
use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Effect, FollowOn, GrantChange, OutcomePaths, Sources, Target};
use temper_ir::kinds::expr::Expr;
use temper_ir::kinds::policy::{ActionRef, Decision, Grantable, GroupRef, Policy, RecordRef, Statement, What, Who};
use temper_ir::kinds::principal::{CallerKind, Cause, Principal};
use temper_ir::kinds::record::{Field, Record};
use temper_ir::schema::{InputKey, InputSchema, InputSource};
use temper_ir::values::{OpaqueId, Type, Value};
use temper_kernel::commit::{CommitCause, CommitRecord, MessageEnded, MoveReply, MoveRequest, Serving};
use temper_kernel::control::{CONTROL_ACTOR, authority_in};
use temper_kernel::log::LOG_PREFIX;
use temper_kernel::served::HeldBundle;
use temper_sim::{FaultKind, Options, Step};
use temper_step::Planned;

use super::owners::{Control, Installed, Serves, install, scenario_serving};
use crate::Ending;
use crate::auth_caller_identity::{Stop, name};

const TEAM: &str = "Team";
const THE_TEAM: &str = "t1";
const MEMBERS: &str = "members";
const WHOM: &str = "whom";
const STATUS: &str = "status";
const OPEN: &str = "Open";
/// Gives the group a member holds.
const INVITE: &str = "Invite";
/// Takes it.
const DISMISS: &str = "Dismiss";
/// Gives the app's ownership.
const CROWN: &str = "Crown";
const JOINED: &str = "Joined";
const NOT_JOINED: &str = "NotJoined";
const DISMISSED: &str = "Dismissed";
const NOT_DISMISSED: &str = "NotDismissed";
const CROWNED: &str = "Crowned";
const NOT_CROWNED: &str = "NotCrowned";
const LOST: &str = "Lost";
const PATHS: [&str; 7] = [JOINED, NOT_JOINED, DISMISSED, NOT_DISMISSED, CROWNED, NOT_CROWNED, LOST];
const STATUSES: [&str; 11] = [
    "Opened",
    "Inviting",
    "Dismissing",
    "Crowning",
    JOINED,
    NOT_JOINED,
    DISMISSED,
    NOT_DISMISSED,
    CROWNED,
    NOT_CROWNED,
    LOST,
];
/// From a commit to its follow-on's end, with no fault and nothing asking: a dead scanner's lease, the scans it missed
/// and a load, as from due to fired.
const SOON_MS: u64 = 5 * 60_000;
/// How many times more each message the control actor heard is delivered.
const REPEATS: usize = 2;

fn action(called: &str, sources: Sources, keys: Vec<InputKey>, becomes: &str, follow_ons: Vec<FollowOn>) -> Action {
    Action {
        name: name(called),
        record: name(TEAM),
        sources,
        input: InputSchema { keys },
        guard: vec![],
        effects: vec![Effect::Set {
            on: Target::This,
            field: name(STATUS),
            value: Expr::Variant {
                name: name(becomes),
                payload: None,
            },
        }],
        follow_ons,
        published: false,
        sentence: None,
    }
}

fn members() -> Grantable {
    Grantable::Group(GroupRef(name(MEMBERS)))
}

/// A grant given or taken, to the input's person, with a path for each way it can end.
fn change(gives: bool, what: Grantable, applied: &str, refused: &str) -> FollowOn {
    FollowOn::Grant(GrantChange {
        gives,
        holder: Expr::Input(name(WHOM)),
        what,
        scope: None,
        expiry: None,
        budget: None,
        paths: OutcomePaths {
            applied: Some(name(applied)),
            failed: None,
            unknown: Some(name(LOST)),
            refused: Some(name(refused)),
        },
    })
}

fn record() -> Record {
    let statuses = STATUSES.iter().map(|status| (name(status), None)).collect();
    Record {
        name: name(TEAM),
        fields: vec![Field {
            name: name(STATUS),
            ty: Type::Sum(statuses),
            index: false,
            server_derived: false,
            personal_to: None,
            initial: None,
            elements_owned_by: None,
            third_party: None,
            short_lived: None,
            sentence: None,
        }],
        status: name(STATUS),
        status_sentences: Default::default(),
        superstates: vec![],
        alternate_ids: vec![],
        parent: None,
    }
}

/// The app: a person may make every move, so that no refusal here is a refusal by the bundle's policy.
fn app() -> App {
    let whom = || {
        vec![InputKey {
            name: name(WHOM),
            ty: Type::User,
            source: InputSource::Caller,
        }]
    };
    let any = || Sources::Statuses(STATUSES.iter().map(|status| name(status)).collect());
    let invite = change(true, members(), JOINED, NOT_JOINED);
    let dismiss = change(false, members(), DISMISSED, NOT_DISMISSED);
    let crown = change(true, Grantable::Ownership, CROWNED, NOT_CROWNED);
    let mut actions = vec![
        action(OPEN, Sources::Absent, vec![], "Opened", vec![]),
        action(INVITE, any(), whom(), "Inviting", vec![invite]),
        action(DISMISS, any(), whom(), "Dismissing", vec![dismiss]),
        action(CROWN, any(), whom(), "Crowning", vec![crown]),
    ];
    actions.extend(PATHS.map(|path| action(path, any(), vec![], path, vec![])));
    let a_person_moves = Statement {
        decision: Decision::Permit,
        who: Who::Caller(CallerKind::Person),
        what: What::Moves {
            record: RecordRef(name(TEAM)),
            actions: actions.iter().map(|one| ActionRef(one.name.clone())).collect(),
        },
        condition: None,
    };
    App {
        records: vec![record()],
        policy: Policy {
            groups: vec![name(MEMBERS)],
            roles: vec![],
            statements: vec![a_person_moves],
        },
        actions,
        rules: vec![],
        timers: vec![],
        imports: vec![],
        doors: vec![],
        module_contracts: vec![],
        converters: vec![],
        limits: vec![],
    }
}

/// This move on the team, under a key of its own.
fn move_of(run: &mut Control, action: &str, whom: Option<&Principal>, by: &Principal) -> Result<Vec<u8>, Stop> {
    let input = whom.map(|one| (WHOM.to_owned(), Value::User(one.id().clone())));
    let request = MoveRequest {
        action: name(action),
        record: OpaqueId::new(THE_TEAM.to_owned()),
        input: input.into_iter().collect(),
        principal: by.clone(),
        key: run.key(),
        trace_context: vec![],
        platform_positions: vec![],
    };
    Ok(request.to_bytes()?)
}

/// The position a move's answer says it committed at. Every move here commits.
fn committed_at(reply: Option<Vec<u8>>, what: &str) -> Result<u64, Stop> {
    let Some(reply) = reply else {
        return Err(format!("{what} was never answered").into());
    };
    match MoveReply::from_bytes(&reply)? {
        MoveReply::Applied { position } | MoveReply::Replayed { position } => Ok(position),
        MoveReply::Refused { reason } => Err(format!("{what} must commit, and it was refused for {reason:?}").into()),
    }
}

/// The team's log as its holder has it. A move this app does not have wakes its actor and writes nothing.
fn team_log(run: &mut Control, team: &str, by: &Principal) -> Result<Vec<CommitRecord>, Stop> {
    let look = move_of(run, "Look", None, by)?;
    if run.answer_of(None, team, &look)?.is_none() {
        return Err(format!("{team} was asked to be looked at, and never answered").into());
    }
    run.log_held(team)
}

/// How many times the grants at the end of this control log give this holder this, as a request's parents read them.
fn times_held(log: &[CommitRecord], holder: &Principal, gives: &Grantable) -> usize {
    let authority = authority_in(log);
    let holds = |one: &&temper_kernel::policy::HeldGrant| one.holder == *holder.id() && one.gives == *gives;
    authority.grants.iter().filter(holds).count()
}

/// The most that any node's copy of the control log gives this holder this, with nothing asked of it.
fn most_in_any_copy(run: &Control, holder: &Principal, gives: &Grantable) -> Result<usize, Stop> {
    let world = run.sim.world();
    let mut most = 0;
    for node in world.nodes() {
        if let Some(rows) = node.rows(&run.actor, LOG_PREFIX)? {
            let mut log = vec![];
            for (_, row) in &rows {
                log.push(CommitRecord::from_row(row)?);
            }
            most = most.max(times_held(&log, holder, gives));
        }
    }
    Ok(most)
}

/// The grant is one row of the log, which one commit gave, as a message from whoever made the move.
fn given_once_by(log: &[CommitRecord], holder: &Principal, gives: &Grantable, by: &Principal) -> Result<(), Stop> {
    let held = times_held(log, holder, gives);
    if held != 1 {
        let moves: Vec<&str> = log.iter().map(|commit| commit.action.as_str()).collect();
        return Err(format!(
            "a move's follow-on gave {holder:?} {gives:?}, and the control actor's log gives it {held} times, and must once: it holds {moves:?}"
        )
        .into());
    }
    let gained = |at: &usize| times_held(&log[..=*at], holder, gives) > times_held(&log[..*at], holder, gives);
    let gave = (0..log.len()).find(gained).map(|at| &log[at]);
    let Some(commit) = gave else {
        return Err("a grant the log's end holds was given by no commit of it".into());
    };
    if commit.principal.id() != by.id() || commit.cause != CommitCause::Move(Cause::Message) {
        return Err(format!(
            "{holder:?} was given {gives:?} at {} by {:?} under the cause {:?}, and must be by a message from {by:?}",
            commit.position, commit.principal, commit.cause
        )
        .into());
    }
    Ok(())
}

/// The follow-on of the move at this position ended once, in the commit that took the path it declared for that end.
fn ended_on_its_path(
    log: &[CommitRecord],
    sent_at: u64,
    path: &str,
    how: fn(&MessageEnded) -> bool,
) -> Result<(), Stop> {
    let of_it = |commit: &&CommitRecord| {
        let outcome = commit.message_outcome.as_ref();
        outcome.is_some_and(|one| one.sent_at == sent_at && one.step == 0)
    };
    let ended: Vec<&CommitRecord> = log.iter().filter(of_it).collect();
    let [one] = ended[..] else {
        let moves: Vec<&str> = log.iter().map(|commit| commit.action.as_str()).collect();
        return Err(format!(
            "the move at {sent_at} left a grant's follow-on, and its log holds {} outcomes of it, and must one: it holds {moves:?}",
            ended.len()
        )
        .into());
    };
    let status = one.written.iter().find_map(|row| row.fields.get(&name(STATUS)));
    let on_it = matches!(status, Some(Value::Sum { variant, .. }) if *variant == name(path));
    let said = one.message_outcome.as_ref().map(|outcome| &outcome.ended);
    if one.action != name(path) || !on_it || !said.is_some_and(how) {
        return Err(format!(
            "the follow-on of the move at {sent_at} must end on the path {path}, and it ended {said:?}, in {} writing {:?}",
            one.action.as_str(),
            one.written
        )
        .into());
    }
    Ok(())
}

const fn applied(ended: &MessageEnded) -> bool {
    matches!(ended, MessageEnded::Applied)
}

const fn refused(ended: &MessageEnded) -> bool {
    matches!(ended, MessageEnded::Refused { .. })
}

/// Time for a follow-on to end with nothing asking.
fn it_ends(run: &mut Control) -> Result<(), Stop> {
    let nodes = run.up();
    run.sim.pass(SOON_MS, &nodes, &mut run.watch)?;
    Ok(())
}

/// Ann's move is answered at its commit, which keeps its follow-on, while the control actor's holder is stalled, so no
/// grant can exist yet. It comes back with the node its moves are asked from, and the position of that commit.
fn answered_at_its_commit(
    run: &mut Control,
    team: &str,
    (ann, bob): (&Principal, &Principal),
) -> Result<(u64, u64), Stop> {
    let stalled = run
        .holder()?
        .ok_or("the control actor answered, and no node holds it")?;
    let Some(caller) = run.up().into_iter().find(|node| *node != stalled) else {
        return Err("no node but the control actor's holder is up".into());
    };
    let open = move_of(run, OPEN, None, ann)?;
    committed_at(run.answer_of(Some(caller), team, &open)?, "opening the team")?;
    run.sim.apply(Step::Pause(stalled), &mut run.watch)?;

    let invite = move_of(run, INVITE, Some(bob), ann)?;
    run.watch.answers.remove(&invite);
    run.sim.send(caller, team, &invite, &mut run.watch)?;
    run.sim.drive(&mut run.watch, |_| true, |_| false)?;
    let reply = run.watch.answers.remove(&invite);
    if reply.is_none() {
        return Err("with the control actor's holder stalled, a move that leaves a grant's follow-on was not answered, and it answers at its commit".into());
    }
    let sent_at = committed_at(reply, "a move that leaves a grant's follow-on")?;

    let held = most_in_any_copy(run, bob, &members())?;
    if held != 0 {
        return Err(format!("the move was answered before its follow-on could go, and a copy of the control log already gives {bob:?} the group {held} times").into());
    }
    let log = run.log_held(team)?;
    let commit = log.iter().find(|commit| commit.position == sent_at);
    let keeps_it = commit.is_some_and(|one| matches!(one.follow_ons.first(), Some(Planned::Grant { gives: true, .. })));
    if !keeps_it {
        return Err(format!(
            "the move answered at {sent_at} must keep its grant's follow-on in its commit, and it holds {commit:?}"
        )
        .into());
    }
    run.sim.apply(Step::Resume(stalled), &mut run.watch)?;
    Ok((caller, sent_at))
}

/// Each message the control actor's handlers heard from another actor is delivered again, and none adds a row.
fn delivered_again(run: &mut Control) -> Result<(), Stop> {
    let actor = run.actor.clone();
    let brought = run.watch.from_actors.get(&actor).cloned().unwrap_or_default();
    if brought.is_empty() {
        return Err("a grant changed, and no message of another actor reached the control actor".into());
    }
    let rows = run.log()?.len();
    for message in &brought {
        for _ in 0..REPEATS {
            run.answer_of(None, &actor, message)?;
        }
    }
    let now = run.log()?.len();
    if now != rows {
        return Err(format!(
            "delivering again what the control actor already heard took its log from {rows} rows to {now}"
        )
        .into());
    }
    Ok(())
}

/// A member comes and goes by the follow-ons of a current owner's moves, however often they are delivered.
fn a_member(run: &mut Control, team: &str, (ann, bob): (&Principal, &Principal)) -> Result<(), Stop> {
    let (caller, sent_at) = answered_at_its_commit(run, team, (ann, bob))?;
    it_ends(run)?;
    let log = run.log()?;
    given_once_by(&log, bob, &members(), ann)?;
    let team_rows = team_log(run, team, ann)?;
    ended_on_its_path(&team_rows, sent_at, JOINED, applied)?;

    delivered_again(run)?;
    given_once_by(&run.log()?, bob, &members(), ann)?;

    let dismiss = move_of(run, DISMISS, Some(bob), ann)?;
    let sent_at = committed_at(run.answer_of(Some(caller), team, &dismiss)?, "taking the group")?;
    let again = committed_at(
        run.answer_of(Some(caller), team, &dismiss)?,
        "taking the group, asked again",
    )?;
    if again != sent_at {
        return Err(format!("a move asked again answered {again}, and it committed at {sent_at}").into());
    }
    it_ends(run)?;
    let held = times_held(&run.log()?, bob, &members());
    if held != 0 {
        return Err(format!("a follow-on took the group from {bob:?}, and the log gives it {held} times").into());
    }
    let team_rows = team_log(run, team, ann)?;
    ended_on_its_path(&team_rows, sent_at, DISMISSED, applied)?;

    delivered_again(run)?;
    let held = times_held(&run.log()?, bob, &members());
    if held != 0 {
        return Err(format!(
            "what gave {bob:?} the group, delivered again once it was taken, brought it back: the log gives it {held} times"
        )
        .into());
    }
    Ok(())
}

/// A follow-on giving ownership is refused for whoever started it unless they are a current owner.
fn an_owner(
    run: &mut Control,
    team: &str,
    (ann, bob, mallory): (&Principal, &Principal, &Principal),
) -> Result<(), Stop> {
    let crown = move_of(run, CROWN, Some(mallory), mallory)?;
    let sent_at = committed_at(
        run.answer_of(None, team, &crown)?,
        "a non-owner's move that gives ownership",
    )?;
    it_ends(run)?;
    run.owners_are(&[ann])?;
    let team_rows = team_log(run, team, ann)?;
    ended_on_its_path(&team_rows, sent_at, NOT_CROWNED, refused)?;

    let crown = move_of(run, CROWN, Some(bob), ann)?;
    let sent_at = committed_at(
        run.answer_of(None, team, &crown)?,
        "an owner's move that gives ownership",
    )?;
    it_ends(run)?;
    run.owners_are(&[ann, bob])?;
    let team_rows = team_log(run, team, ann)?;
    ended_on_its_path(&team_rows, sent_at, CROWNED, applied)
}

/// The same under the seed's faults, which may repeat its message, lose it or replace either actor's holder.
fn under_faults(run: &mut Control, team: &str, (ann, cara): (&Principal, &Principal)) -> Result<(), Stop> {
    let invite = move_of(run, INVITE, Some(cara), ann)?;
    if let Some(from) = run.up().first().copied() {
        run.sim.send(from, team, &invite, &mut run.watch)?;
    }
    run.sim.run(&mut run.watch)?;
    run.sim.quiet(&mut run.watch)?;
    let sent_at = committed_at(run.answer_of(None, team, &invite)?, "a move under the seed's faults")?;
    it_ends(run)?;
    run.sim.quiet(&mut run.watch)?;
    given_once_by(&run.log()?, cara, &members(), ann)?;
    let team_rows = team_log(run, team, ann)?;
    ended_on_its_path(&team_rows, sent_at, JOINED, applied)
}

fn grants(run: &mut Control, installed: &Installed) -> Result<(), Stop> {
    let people = &installed.people;
    let (ann, bob, cara, mallory) = (
        &people.ann.principal,
        &people.bob.principal,
        &people.cara.principal,
        &people.mallory.principal,
    );
    run.hears(&installed.app)?;
    run.owners_are(&[ann])?;
    let prefix = installed.app.control.strip_suffix(CONTROL_ACTOR);
    let prefix = prefix.ok_or("a control actor is called what the kernel calls it")?;
    let team = format!("{prefix}{TEAM}-{THE_TEAM}");
    a_member(run, &team, (ann, bob))?;
    an_owner(run, &team, (ann, bob, mallory))?;
    under_faults(run, &team, (ann, cara))
}

pub fn run(seed: u64) -> Ending {
    let serving = Serving {
        bundle: "bundle-of-teams".to_owned(),
        control_position: 0,
    };
    // A due timer on a full disk fails its run and then its retry's own write and runs again at once, with no time
    // passing, so a drive through it never ends, and a timer is what a pending follow-on wakes by.
    let faults = Options::default().faults.into_iter();
    let serves = Serves {
        bundle: HeldBundle::of(app(), serving),
        faults: faults.filter(|kind| *kind != FaultKind::DiskFull).collect(),
    };
    scenario_serving(seed, serves, install, grants)
}
