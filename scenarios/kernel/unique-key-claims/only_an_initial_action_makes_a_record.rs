//! covers = ["S-COMMIT-04"]
//! route = "dst"
//!
//! A record exists only once a move of one of its type's declared initial actions commits, in the actor its id
//! names. Any other action on an absent id is not found, under every action the seed draws, and leaves no row and no
//! claim (L2-066, upstream lead 16). A first move whose input breaks its schema leaves nothing either (ARN-467). A
//! create with no id reaches the actor of a digest of its principal and key, so its repeat reaches the same one, and
//! a child's id names its group's actor from the id alone. A record made straight into a timed status has its timer
//! in that commit (L2-042). A create or spawn onto an id that is there is a typed conflict, and every record stays
//! as it was (L2-113). An action declared opening makes its record on an absent id, and moves it on a present one.
use super::accounts::{Checks, Run, app, body_of, email_written, move_of, name, person, register, scripted};
use crate::Ending;
use temper_ir::values::OpaqueId;
use temper_kernel::claims::{actor_of_record, created_id};
use temper_kernel::commit::{MoveReply, RefusedFor};
use temper_sim::{Failure, Schedule};
use temper_step::Planned;

const NOT_INITIAL: [(&str, Option<&str>); 4] = [
    ("Touch", None),
    ("Rename", Some("nobody@a")),
    ("AddSeat", None),
    ("Expired", None),
];

pub fn run(seed: u64) -> Ending {
    scripted(seed, Checks::default(), script)
}

fn script(run: &mut Run) -> Result<(), Failure> {
    ids_name_their_actors(run)?;
    nothing_else_makes_a_record(run)?;
    made_by_its_initial_action(run)?;
    onto_what_is_there(run)?;
    opening(run)
}

fn holds(run: &Run, what: &str, fact: bool) -> Result<(), Failure> {
    if fact { Ok(()) } else { run.stop(what) }
}

fn ids_name_their_actors(run: &mut Run) -> Result<(), Failure> {
    let (one, two) = (person("one"), person("two"));
    let drawn = created_id(None, None, &one, "k1");
    let given = OpaqueId::new("given".to_owned());
    let root = OpaqueId::new("root.with.dots".to_owned());
    let whole = OpaqueId::new("root.with.dots.seat".to_owned());
    let child = created_id(Some(&root), None, &one, "k1");
    let facts = [
        ("a create with no id drew none", !drawn.as_str().is_empty()),
        (
            "a repeat of a create with no id reached another actor",
            drawn == created_id(None, None, &one, "k1"),
        ),
        (
            "another key's create with no id reached the same actor",
            drawn != created_id(None, None, &one, "k2"),
        ),
        (
            "another principal's create with no id reached the same actor",
            drawn != created_id(None, None, &two, "k1"),
        ),
        (
            "a create that gives its id was not made there",
            created_id(None, Some(&given), &one, "k1") == given,
        ),
        (
            "a first move of a child that names its whole id was not made there",
            created_id(Some(&root), Some(&whole), &one, "k1") == whole,
        ),
        (
            "a child with no id has an id without its parent's in front, or an own part with a dot",
            child
                .as_str()
                .strip_prefix("root.with.dots.")
                .is_some_and(|own| !own.is_empty() && !own.contains('.')),
        ),
    ];
    for (what, fact) in facts {
        holds(run, what, fact)?;
    }
    let of = app();
    holds(
        run,
        "a child's id does not name its group's actor from the right",
        actor_of_record(&of, &name("Seat"), &whole) == root,
    )?;
    holds(
        run,
        "a root's id with dots in it does not name its own actor",
        actor_of_record(&of, &name("Account"), &root) == root,
    )?;
    let actor = drawn.as_str().to_owned();
    let first = run.committed("a create with no id", &actor, register(&actor, "k1", "drawn@a"))?;
    let again = run.moved(&actor, register(&actor, "k1", "drawn@a"))?;
    let reached_it = match again {
        MoveReply::Applied { position } => position == first,
        MoveReply::Refused {
            reason: RefusedFor::RecordExists,
        } => true,
        MoveReply::Refused { .. } => false,
    };
    holds(
        run,
        "a create's repeat was not answered from its first attempt",
        reached_it,
    )?;
    holds(
        run,
        "a create's repeat made a second commit",
        run.log(&actor)?.len() == 1,
    )
}

fn nothing_else_makes_a_record(run: &mut Run) -> Result<(), Failure> {
    let mut turns = Schedule::stream(run.seed, "absent ids");
    for at in 0..2 * NOT_INITIAL.len() {
        let (called, email) = NOT_INITIAL[turns.choose(NOT_INITIAL.len())];
        let id = format!("absent{at}");
        let from = 1 + u64::try_from(turns.choose(3)).unwrap_or(0);
        let reply = run.ask(from, &id, &body_of(&move_of(called, &id, &format!("{id}-key"), email)))?;
        let said = MoveReply::from_bytes(&reply);
        holds(
            run,
            &format!("{called} on an absent id answered {said:?}, and must be not found"),
            matches!(
                said,
                Ok(MoveReply::Refused {
                    reason: RefusedFor::NoSuchRecord
                })
            ),
        )?;
        holds(
            run,
            &format!("{called} on an absent id left a row in its log"),
            run.log(&id)?.is_empty(),
        )?;
    }
    let reply = run.ask(
        1,
        "badinput",
        &body_of(&move_of("Register", "badinput", "bad-key", None)),
    )?;
    let said = MoveReply::from_bytes(&reply);
    holds(
        run,
        &format!("a first move with no email answered {said:?}, and its schema must refuse it"),
        matches!(
            said,
            Ok(MoveReply::Refused {
                reason: RefusedFor::BadInput { .. }
            })
        ),
    )?;
    holds(run, "a refused first move left a row", run.log("badinput")?.is_empty())?;
    let registry = super::accounts::the_registry();
    holds(
        run,
        "a move that could not commit claimed a value",
        run.facts(&registry)?.is_empty(),
    )
}

fn made_by_its_initial_action(run: &mut Run) -> Result<(), Failure> {
    run.committed("a create", "made", register("made", "made-key", "made@a"))?;
    let log = run.log("made")?;
    holds(
        run,
        "a create is not one commit of its initial action",
        log.len() == 1 && log[0].action == name("Register"),
    )?;
    let timed = move_of("RegisterWaiting", "timed", "timed-key", Some("timed@a"));
    run.committed("a create into a timed status", "timed", timed)?;
    let log = run.log("timed")?;
    let armed = log.first().is_some_and(|commit| {
        let each = commit.follow_ons.iter();
        each.clone()
            .any(|one| matches!(one, Planned::ArmTimer { timer, .. } if *timer == name("expiry")))
    });
    holds(run, "a create into a timed status has no timer in its commit", armed)?;
    run.logs_hold(&["made".to_owned(), "timed".to_owned()])
}

fn onto_what_is_there(run: &mut Run) -> Result<(), Failure> {
    let before = run.log("made")?;
    let claims_before = run.facts(&super::accounts::the_registry())?.len();
    let reply = run.moved("made", register("made", "made-again", "other@a"))?;
    holds(
        run,
        &format!("a create onto an id that is there answered {reply:?}, and must be a typed conflict"),
        matches!(
            reply,
            MoveReply::Refused {
                reason: RefusedFor::RecordExists
            }
        ),
    )?;
    let after = run.log("made")?;
    holds(
        run,
        "a create onto an id that is there changed its record",
        after == before,
    )?;
    holds(
        run,
        "a create onto an id that is there claimed a value",
        run.facts(&super::accounts::the_registry())?.len() == claims_before,
    )?;
    holds(
        run,
        "the record lost its email to a create onto its id",
        after
            .iter()
            .any(|commit| email_written(commit, "made").as_deref() == Some("made@a")),
    )?;
    run.committed("a spawn", "made", move_of("AddSeat", "made", "seat-1", None))?;
    let seated = run.log("made")?;
    let reply = run.moved("made", move_of("AddSeat", "made", "seat-2", None))?;
    holds(
        run,
        &format!("a spawn onto a child that is there answered {reply:?}, and must be a typed conflict"),
        matches!(
            reply,
            MoveReply::Refused {
                reason: RefusedFor::ChildExists { .. }
            }
        ),
    )?;
    holds(
        run,
        "a spawn onto a child that is there wrote",
        run.log("made")? == seated,
    )
}

fn opening(run: &mut Run) -> Result<(), Failure> {
    let reply = run.moved("guest", move_of("Leave", "guest", "leave-1", None))?;
    holds(
        run,
        &format!("a move no one declared opening answered {reply:?} on an absent id"),
        matches!(
            reply,
            MoveReply::Refused {
                reason: RefusedFor::NoSuchRecord
            }
        ),
    )?;
    let first = run.committed(
        "an opening action on an absent id",
        "guest",
        move_of("Visit", "guest", "visit-1", None),
    )?;
    let second = run.committed(
        "an opening action on a present id",
        "guest",
        move_of("Visit", "guest", "visit-2", None),
    )?;
    holds(run, "an opening action's two moves are not two commits", second > first)?;
    run.committed(
        "a move on what an opening action made",
        "guest",
        move_of("Leave", "guest", "leave-2", None),
    )?;
    Ok(())
}
