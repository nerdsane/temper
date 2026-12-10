//! `checks/49-quint-forms` (S-IR-02): what `forms/forms.qnt` writes and what `forms/operators.qnt` works out, through
//! the one loader and the one step, and what a spec past a limit comes to. The script builds this against v2's
//! crates.
//!
//! Each move's result is worked out by hand here, and every closed operator has an answer here: a skin that lowers one
//! to another's meaning gives another answer, and an operator with no answer fails this. A spec nested past a limit, in its types, its expressions or
//! the helpers a value inlines, is refused for that limit at a place in the file, however deep it goes. Nothing
//! it holds can overflow the stack, since each level spends the typed depth.

#[path = "../one-authorizer/with_authorizer.rs"]
mod with_authorizer;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::process::ExitCode;
use std::sync::{Arc, Mutex};

use temper_kernel::caller::CauseStanding;
use temper_kernel::commit::{
    CommitCause, CommitKey, CommitRecord, MoveReply, MoveRequest, MoveWatch, RefusedFor, Serving, WrittenRecord,
};
use temper_kernel::claims::actor_name_of;
use temper_kernel::dedup::{follow_on_key, minted_id};
use temper_kernel::effects::WAKE_TIMER;
use temper_kernel::log::log_key;
use temper_kernel::{ActorMachine, DueTimer, MachineError, Row, Txn};
use with_authorizer::with_authorizer;

use temper_check::loader::{BundleFile, LoadRefusal, generate_marked_part, load};
use temper_check::loader_checks::Ceilings;
use temper_check::one_meaning::{Disagreement, compare_message_move, compare_move};
use temper_ir::kinds::App;
use temper_ir::kinds::action::FollowOn;
use temper_ir::kinds::principal::{CallerKind, Cause, Principal};
use temper_ir::kinds::rule::RuleForm;
use temper_ir::limits::{DepthLeft, Milliseconds, RECURSION};
use temper_ir::schema::ServerValues;
use temper_ir::values::{Int, Name, OpaqueId, Time, Value};
use temper_quint::Reason;
use temper_quint::closed::{FORMS, OPERATORS};
use temper_quint::types::{Nominal, Ty, show};
use temper_quint_parser::ParseErrorKind;
use temper_step::{ActorRecords, Move, Planned, Refusal, StepOutcome, TransitionTable, step, step_on_message};

const CEILINGS: Ceilings = Ceilings {
    destination_deadline: Milliseconds(30_000),
};
/// SHA-256 of "abc", FIPS 180's own example.
const DIGEST_OF_ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
/// What `checks/quint-skin/through_the_step.rs` holds to known dates, on the whole-form fixture: Quint only stands in
/// for these, and its stand-in is a number, so the one file Quint's simulator reads here can't hold them.
const ANSWERED_ON_THE_WHOLE_FORM: [&str; 7] =
    ["utc_year", "utc_month", "utc_day", "utc_hour", "utc_minute", "utc_second", "utc_weekday"];

fn name(text: &str) -> Name {
    Name::parse(text).expect("a fixture's name is a name")
}

fn file(path: &str, text: &str) -> BundleFile {
    BundleFile {
        path: path.to_string(),
        text: text.to_string(),
    }
}

/// The record type that declares the action of this name. These fixtures loaded when an action was named by its name
/// alone, so one type declares each name.
fn type_declaring<'a>(table: &'a TransitionTable, action: &str) -> &'a Name {
    let declared = table.app().actions.iter().find(|one| one.name.as_str() == action);
    &declared.expect("a fixture's action is declared").record
}

fn a_move(table: &TransitionTable, action: &str, keys: &[(&str, Value)]) -> Move {
    let action = table.app().action(type_declaring(table, action), &name(action)).expect("a fixture's action is declared");
    let request: Vec<(String, Value)> = keys.iter().map(|(key, value)| (key.to_string(), value.clone())).collect();
    let principal = Principal::verified(CallerKind::Person, OpaqueId::new("someone".to_string()), None);
    let now = Time(Int::from_i128(0));
    let server = ServerValues {
        principal: principal.clone(),
        commit_time: now.clone(),
        stored_bytes: None,
    };
    Move {
        set: action.record.clone(),
        action: action.name.clone(),
        record: OpaqueId::new("t".to_string()),
        input: action.input.check_request(&request, &server).expect("a fixture's request fits"),
        now,
        principal,
        cause: Cause::Request,
    }
}

fn number(value: i128) -> Value {
    Value::Int(Int::from_i128(value))
}

fn text(value: &str) -> Value {
    Value::Text(value.to_string().into())
}

fn keyed(key: &str, n: i128) -> Vec<(&'static str, Value)> {
    vec![("key", text(key)), ("n", number(n))]
}

fn moved(table: &TransitionTable, actor: &ActorRecords, one: &Move) -> Result<ActorRecords, Refusal> {
    match step(table, actor, one) {
        StepOutcome::Applied(done) => Ok(done.next_records().clone()),
        StepOutcome::Refused(refused) => Err(refused.refusal),
    }
}

fn field(actor: &ActorRecords, called: &str) -> Option<Value> {
    actor.record(&name("Thing"), &OpaqueId::new("t".to_string()))?.get(&name(called)).cloned()
}

fn holds(actor: &ActorRecords, called: &str, wanted: &Value, doing: &str, broken: &mut Vec<String>) {
    let held = field(actor, called);
    if held.as_ref() != Some(wanted) {
        broken.push(format!("{doing}: {called} is {held:?}, and it should be {wanted:?}"));
    }
}

fn tally_of(pairs: &[(&str, i128)]) -> Value {
    Value::Map(pairs.iter().map(|(key, n)| (text(key), number(*n))).collect())
}

/// Each form through the step, on one record.
fn the_forms(table: &TransitionTable, broken: &mut Vec<String>) -> Option<()> {
    let start = ActorRecords::new();
    let mut note = |step: Result<ActorRecords, Refusal>, doing: &str| match step {
        Ok(next) => Some(next),
        Err(refusal) => {
            broken.push(format!("{doing} is refused: {refusal:?}"));
            None
        }
    };
    let opened = note(moved(table, &start, &a_move(table, "open", &[("note", text("first"))])), "open")?;
    let one = a_move(table, "set_one", &keyed("k", 3));
    let set = note(moved(table, &opened, &one), "set_one")?;
    let added = note(moved(table, &set, &a_move(table, "add_one", &keyed("k", 4))), "add_one")?;
    let big = note(moved(table, &set, &a_move(table, "set_one", &keyed("big", 100))), "a big number that says so")?;
    let over = note(moved(table, &added, &a_move(table, "either", &keyed("z", 9))), "either, over five")?;
    let under = note(moved(table, &added, &a_move(table, "either", &keyed("z", 1))), "either, under five")?;

    holds(&set, "tally", &tally_of(&[("k", 3)]), "put", broken);
    holds(&set, "count", &number(6), "a definition in front of a value", broken);
    holds(&added, "tally", &tally_of(&[("k", 7)]), "setBy", broken);
    holds(&added, "count", &number(7), "field", broken);
    holds(&big, "tally", &tally_of(&[("k", 3), ("big", 100)]), "or", broken);
    holds(&over, "count", &number(9), "the branch taken", broken);
    holds(&over, "note", &text("first"), "what the branch taken leaves", broken);
    holds(&under, "note", &text("z"), "the other branch taken", broken);
    holds(&under, "count", &number(7), "what the other branch leaves", broken);

    for (doing, on, action, key, n) in [
        ("a number below zero, which `and` refuses", &opened, "set_one", "k", -1),
        ("a big number that doesn't say so, which `or` refuses", &opened, "set_one", "k", 100),
        ("adding to what isn't there", &opened, "add_one", "nothing", 1),
    ] {
        let refused = moved(table, on, &a_move(table, action, &keyed(key, n)));
        if !matches!(refused, Err(Refusal::Guard { .. })) {
            broken.push(format!("{doing} should stop at the guard, and it came to {:?}", refused.map(|_| "a move")));
        }
    }
    Some(())
}

fn truths(values: &[bool]) -> Value {
    Value::List(values.iter().map(|value| Value::Bool(*value)).collect())
}

fn numbers(values: &[i128]) -> Value {
    Value::List(values.iter().map(|value| number(*value)).collect())
}

fn set_of(values: &[i128]) -> Value {
    Value::Set(values.iter().map(|value| number(*value)).collect())
}

fn sums_id(id: &str) -> Value {
    Value::Id { record: name("Sums"), id: OpaqueId::new(id.to_string()) }
}

fn sums_move(table: &TransitionTable, action: &str, keys: &[(&str, Value)], now: i128, principal: &Principal, cause: Cause) -> Move {
    let action = table.app().action(&name("Sums"), &name(action)).expect("a fixture's action is declared");
    let request: Vec<(String, Value)> = keys.iter().map(|(key, value)| (key.to_string(), value.clone())).collect();
    let now = Time(Int::from_i128(now));
    let server = ServerValues {
        principal: principal.clone(),
        commit_time: now.clone(),
        stored_bytes: None,
    };
    Move {
        set: action.record.clone(),
        action: action.name.clone(),
        record: OpaqueId::new("r".to_string()),
        input: action.input.check_request(&request, &server).expect("a fixture's request fits"),
        now,
        principal: principal.clone(),
        cause,
    }
}

fn sums_field(actor: &ActorRecords, called: &str) -> Option<Value> {
    actor.record(&name("Sums"), &OpaqueId::new("r".to_string()))?.get(&name(called)).cloned()
}

/// Each closed operator through the one step, against what it comes to by hand. Returns the operators answered.
fn the_operators(table: &TransitionTable, broken: &mut Vec<String>) -> BTreeSet<&'static str> {
    let mut answered: BTreeSet<&'static str> = ANSWERED_ON_THE_WHOLE_FORM.into_iter().collect();
    let person = Principal::verified(CallerKind::Person, OpaqueId::new("someone".to_string()), None);
    let opened = sums_move(table, "work_out", &[("whom", sums_id("w"))], 1000, &person, Cause::Request);
    let worked = match moved(table, &ActorRecords::new(), &opened) {
        Ok(worked) => worked,
        Err(refusal) => {
            broken.push(format!("work_out is refused: {refusal:?}"));
            return answered;
        }
    };
    let (t, f) = (true, false);
    let map = |pairs: &[(&str, i128)]| tally_of(pairs);
    let answers: Vec<(&[&'static str], &str, Value)> = vec![
        (&["and"], "and_call", truths(&[t, f, f, f])),
        (&["and"], "and_sign", truths(&[t, f, f, f])),
        (&["and"], "and_block", truths(&[t, f])),
        (&["or"], "or_call", truths(&[t, t, t, f])),
        (&["or"], "or_sign", truths(&[t, t, t, f])),
        (&["or"], "or_block", truths(&[t, f])),
        (&["not"], "not_is", truths(&[f, t])),
        (&["implies"], "implies_call", truths(&[t, f, t, t])),
        (&["implies"], "implies_sign", truths(&[t, f, t, t])),
        (&["iff"], "iff_call", truths(&[t, f, f, t])),
        (&["iff"], "iff_sign", truths(&[t, f, f, t])),
        (&["eq"], "eq_call", truths(&[t, f])),
        (&["eq"], "eq_sign", truths(&[t, f])),
        (&["neq"], "neq_call", truths(&[f, t])),
        (&["neq"], "neq_sign", truths(&[f, t])),
        (&["if"], "if_is", numbers(&[1, 2])),
        (&["match"], "match_is", numbers(&[1, 5])),
        (&["iadd"], "iadd_call", number(9)),
        (&["iadd"], "iadd_sign", number(9)),
        (&["isub"], "isub_call", number(5)),
        (&["isub"], "isub_sign", number(5)),
        (&["imul"], "imul_call", number(14)),
        (&["imul"], "imul_sign", number(14)),
        (&["idiv"], "idiv_call", number(3)),
        (&["idiv"], "idiv_sign", number(3)),
        (&["imod"], "imod_call", number(1)),
        (&["imod"], "imod_sign", number(1)),
        (&["iuminus"], "iuminus_call", number(-7)),
        (&["iuminus"], "iuminus_sign", number(-7)),
        (&["ilt"], "ilt_call", truths(&[t, f, f])),
        (&["ilt"], "ilt_sign", truths(&[t, f, f])),
        (&["ilte"], "ilte_call", truths(&[t, t, f])),
        (&["ilte"], "ilte_sign", truths(&[t, t, f])),
        (&["igt"], "igt_call", truths(&[f, f, t])),
        (&["igt"], "igt_sign", truths(&[f, f, t])),
        (&["igte"], "igte_call", truths(&[f, t, t])),
        (&["igte"], "igte_sign", truths(&[f, t, t])),
        (&["Set"], "make_set", set_of(&[1, 2])),
        (&["contains"], "contains_is", truths(&[t, f])),
        (&["in"], "in_is", truths(&[t, f])),
        (&["union"], "union_is", set_of(&[1, 2, 3, 4])),
        (&["intersect"], "intersect_is", set_of(&[2, 3])),
        (&["exclude"], "exclude_is", set_of(&[1])),
        (&["subseteq"], "subseteq_is", truths(&[t, f])),
        (&["size"], "size_is", number(3)),
        (&["filter"], "filter_is", set_of(&[2, 3])),
        (&["map"], "map_is", set_of(&[10, 20, 30])),
        (&["forall"], "forall_is", truths(&[t, f])),
        (&["exists"], "exists_is", truths(&[t, f])),
        (&["fold"], "fold_is", number(6)),
        (&["List"], "make_list", numbers(&[5, 6])),
        (&["nth"], "nth_is", number(6)),
        (&["nth"], "index_is", number(6)),
        (&["append"], "append_is", numbers(&[5, 6, 7])),
        (&["concat"], "concat_is", numbers(&[5, 6, 7])),
        (&["head"], "head_is", number(5)),
        (&["tail"], "tail_is", numbers(&[6, 7])),
        (&["length"], "length_is", number(3)),
        (&["select"], "select_is", numbers(&[6, 7])),
        (&["foldl"], "foldl_is", number(567)),
        (&["Map"], "make_map", map(&[("a", 1)])),
        (&["keys"], "keys_is", Value::Set(["a", "b"].into_iter().map(text).collect())),
        (&["get"], "get_is", number(2)),
        (&["put"], "put_is", map(&[("a", 1), ("b", 2), ("c", 3)])),
        (&["set"], "set_is", map(&[("a", 9), ("b", 2)])),
        (&["setBy"], "set_by_is", map(&[("a", 11), ("b", 2)])),
        (&["mapBy"], "map_by_is", Value::Map([(number(1), number(2)), (number(2), number(4))].into_iter().collect())),
        (&["after"], "after_is", Value::Time(Time(Int::from_i128(3000)))),
        (&["between"], "between_is", Value::Milliseconds(Int::from_i128(60_000))),
        (&["milliseconds"], "milliseconds_is", Value::Milliseconds(Int::from_i128(5))),
        (&["seconds"], "seconds_is", Value::Milliseconds(Int::from_i128(2000))),
        (&["minutes"], "minutes_is", Value::Milliseconds(Int::from_i128(120_000))),
        (&["hours"], "hours_is", Value::Milliseconds(Int::from_i128(7_200_000))),
        (&["whole_days"], "whole_days_is", Value::Milliseconds(Int::from_i128(172_800_000))),
        (&["person_of"], "owner", Value::User(OpaqueId::new("someone".to_string()))),
        (&["acting_for"], "acting", Value::User(OpaqueId::new("someone".to_string()))),
    ];
    for (operators, called, wanted) in &answers {
        if sums_field(&worked, called).as_ref() == Some(wanted) {
            answered.extend(operators.iter().copied());
        } else {
            broken.push(format!("{}: {called} is {:?}, and by hand it is {wanted:?}", operators.join(", "), sums_field(&worked, called)));
        }
    }

    // Whose person it is, when the caller is an agent, and that one with no person stops at the guard `require` makes.
    let agent = Principal::verified_agent(OpaqueId::new("a".to_string()), OpaqueId::new("p".to_string()), Some(name("helper")));
    let by_agent = sums_move(table, "work_out", &[("whom", sums_id("w"))], 1000, &agent, Cause::Request);
    match moved(table, &ActorRecords::new(), &by_agent) {
        Ok(next) => {
            let wanted = Some(Value::User(OpaqueId::new("p".to_string())));
            if sums_field(&next, "owner") != wanted || sums_field(&next, "acting") != wanted {
                broken.push(format!("an agent's person is {:?} and {:?}", sums_field(&next, "owner"), sums_field(&next, "acting")));
            }
        }
        Err(refusal) => broken.push(format!("work_out by an agent is refused: {refusal:?}")),
    }
    let an_app = Principal::verified(CallerKind::App, OpaqueId::new("x".to_string()), None);
    let by_app = sums_move(table, "work_out", &[("whom", sums_id("w"))], 1000, &an_app, Cause::Request);
    match moved(table, &ActorRecords::new(), &by_app) {
        Err(Refusal::Guard { sentence }) if sentence.0 == "A person or an agent works it out.".into() => {
            answered.insert("require");
        }
        other => broken.push(format!("require, on a caller it stops: {:?}", other.map(|_| "a move"))),
    }

    the_callers_and_causes(table, &worked, &mut answered, broken);
    what_quint_stands_in_for(table, &worked, &mut answered, broken);
    answered
}

/// `own_id` and `sender`, on `forms/sender.qnt` (S-IR-02, S-WORK-05, decisions 164 (s) and 191 (j)): a note's first move
/// makes its entry under the note's own id, typed (decision 191 (p)), and a later move makes it again if missing under the
/// same id, an id of the entry's type in each, never text the step parses. The entry's
/// first move, which that make caused, answers the record the kernel hands it as its sender, the note, whatever the note
/// wrote; the same move with no message behind it is refused by its guard, and with no sender handed it is refused by the
/// name of the answer it can't plan. The
/// note, told so by a message, keeps who told it. Each comes out of the one step as worked out by hand here.
fn the_own_id_and_sender(dir: &Path, answered: &mut BTreeSet<&'static str>, broken: &mut Vec<String>) {
    let read = fs::read_to_string(dir.join("forms/sender.qnt")).map_err(|why| why.to_string());
    let written = read.and_then(|text| generate_marked_part(&text).map_err(|why| format!("{why:?}")));
    let loaded = written.and_then(|text| load(&[file("sender.qnt", &text)], &CEILINGS).map_err(|why| format!("{why:?}")));
    let table = match loaded {
        Ok(admitted) => TransitionTable::new(admitted.ir),
        Err(why) => {
            broken.push(format!("own_id and sender: forms/sender.qnt does not load: {why}"));
            return;
        }
    };
    let id = |record: &str, of: &str| Value::Id { record: name(record), id: OpaqueId::new(of.to_string()) };
    let on = |action: &str, record: &str, keys: &[(&str, Value)], cause: Cause| {
        let mut one = a_move(&table, action, keys);
        one.record = OpaqueId::new(record.to_string());
        one.cause = cause;
        one
    };
    let made = |planned: &Planned<Value>| match planned {
        Planned::Make { to, input, .. } => Some((to.clone(), input.get(&name("note")).cloned())),
        _ => None,
    };
    let added = match step(&table, &ActorRecords::new(), &on("add", "n1", &[], Cause::Request)) {
        StepOutcome::Applied(done) => done,
        StepOutcome::Refused(refused) => {
            broken.push(format!("own_id: a note's first move is refused: {:?}", refused.refusal));
            return;
        }
    };
    let restated = match step(&table, added.next_records(), &on("restate", "n1", &[], Cause::Request)) {
        StepOutcome::Applied(done) => done,
        StepOutcome::Refused(refused) => {
            broken.push(format!("own_id: a note's later move is refused: {:?}", refused.refusal));
            return;
        }
    };
    let first: Vec<_> = added.follow_ons().iter().map(made).collect();
    let again: Vec<_> = restated.follow_ons().iter().map(made).collect();
    let by_hand = (
        vec![Some((id("Entry", "n1"), Some(text("first"))))],
        vec![Some((id("Entry", "n1"), Some(text("again"))))],
    );
    if (first.clone(), again.clone()) == by_hand {
        answered.insert("own_id");
    } else {
        broken.push(format!("own_id: the first move planned {first:?} and the later one {again:?}, and by hand they are {by_hand:?}"));
    }
    the_sender(&table, restated.next_records(), answered, broken);
}

/// `parent_of`, on `checks/group-reads/space.qnt` (S-IR-04, decision 204 (c)): in a child's move, the key of a lookup of its
/// parent's table and an intent's target. A task's start reads its space by it and applies while the space is open, and a
/// seat's take reads it so too, refused by that guard's link while its space is paused, and plans its intent on its space
/// by it, through the step on the group's one actor's records, as worked out by hand here.
fn the_parent_of(dir: &Path, answered: &mut BTreeSet<&'static str>, broken: &mut Vec<String>) {
    let read = fs::read_to_string(dir.join("../group-reads/space.qnt")).map_err(|why| why.to_string());
    let written = read.and_then(|text| generate_marked_part(&text).map_err(|why| format!("{why:?}")));
    let loaded = written.and_then(|text| load(&[file("space.qnt", &text)], &CEILINGS).map_err(|why| format!("{why:?}")));
    let table = match loaded {
        Ok(admitted) => TransitionTable::new(admitted.ir),
        Err(why) => {
            broken.push(format!("parent_of: checks/group-reads/space.qnt does not load: {why}"));
            return;
        }
    };
    let id = |record: &str, of: &str| Value::Id { record: name(record), id: OpaqueId::new(of.to_string()) };
    let on = |set: &str, action: &str, record: &str, keys: &[(&str, Value)], cause: Cause| -> Option<Move> {
        let declared = table.app().action(&name(set), &name(action))?;
        let principal = Principal::verified(CallerKind::Person, OpaqueId::new("someone".to_string()), None);
        let request: Vec<(String, Value)> = keys.iter().map(|(key, value)| (key.to_string(), value.clone())).collect();
        let now = Time(Int::from_i128(0));
        let server = ServerValues { principal: principal.clone(), commit_time: now.clone(), stored_bytes: None };
        let input = declared.input.check_request(&request, &server).ok()?;
        let record = OpaqueId::new(record.to_string());
        Some(Move { set: declared.record.clone(), action: declared.name.clone(), record, input, now, principal, cause })
    };
    let made = [
        on("Space", "open", "s1", &[], Cause::Request),
        on("Seat", "place", "s1.a", &[], Cause::IntentDelivery),
        on("Task", "post", "s1.t", &[], Cause::IntentDelivery),
    ];
    let mut open = Some(ActorRecords::new());
    for one in &made {
        open = match (open, one) {
            (Some(group), Some(one)) => moved(&table, &group, one).ok(),
            _ => None,
        };
    }
    let (Some(open), Some(start), Some(pause), Some(take)) = (
        open,
        on("Task", "start", "s1.t", &[], Cause::Request),
        on("Space", "pause", "s1", &[], Cause::Request),
        on("Seat", "take", "s1.a", &[], Cause::Request),
    ) else {
        broken.push("parent_of: the space, its seat and its task could not be made".to_string());
        return;
    };
    let intent_of = |outcome: StepOutcome| match outcome {
        StepOutcome::Applied(done) => done.follow_ons().iter().find_map(|planned| match planned {
            Planned::Intent { action, on: Some((record, which)), .. } => Some((action.clone(), record.clone(), which.clone())),
            _ => None,
        }),
        StepOutcome::Refused(_) => None,
    };
    let started = matches!(step(&table, &open, &start), StepOutcome::Applied(_));
    let taken = intent_of(step(&table, &open, &take));
    let paused = moved(&table, &open, &pause).map(|group| step(&table, &group, &take));
    let refused_there = matches!(&paused, Ok(StepOutcome::Refused(refused))
        if refused.refusal == Refusal::Guard { sentence: temper_ir::kinds::Sentence("Its space is open.".to_string().into()) });
    let by_hand = Some((name("noted"), name("Space"), id("Space", "s1")));
    if started && taken == by_hand && refused_there {
        answered.insert("parent_of");
    } else {
        broken.push(format!(
            "parent_of: a task's start applied: {started}, a seat's take planned {taken:?} and a take in a paused space gave {paused:?}, and by hand they are true, {by_hand:?} and a refusal: its space is open"
        ));
    }
}

/// `sender`, on the entry and the note of `forms/sender.qnt`, through the one step as the kernel runs a move a message
/// caused, handed the record that sent it (decision 191 (j)).
fn the_sender(table: &TransitionTable, notes: &ActorRecords, answered: &mut BTreeSet<&'static str>, broken: &mut Vec<String>) {
    let id = |record: &str, of: &str| Value::Id { record: name(record), id: OpaqueId::new(of.to_string()) };
    let on = |action: &str, record: &str, keys: &[(&str, Value)], cause: Cause| {
        let mut one = a_move(table, action, keys);
        one.record = OpaqueId::new(record.to_string());
        one.cause = cause;
        one
    };
    let answers = |outcome: &StepOutcome| match outcome {
        StepOutcome::Applied(done) => Ok(done
            .follow_ons()
            .iter()
            .map(|planned| match planned {
                Planned::Message { action, to, input, .. } => Some((action.clone(), to.clone(), input.get(&name("by")).cloned())),
                _ => None,
            })
            .collect::<Vec<_>>()),
        StepOutcome::Refused(refused) => Err(refused.refusal.clone()),
    };
    let log = on("log", "n1", &[("note", text("first"))], Cause::Message);
    let logged = answers(&step_on_message(table, &ActorRecords::new(), &log, &id("Note", "n1")));
    let unasked = answers(&step(table, &ActorRecords::new(), &on("log", "n1", &[("note", text("first"))], Cause::Request)));
    let unsent = answers(&step(table, &ActorRecords::new(), &log));
    let noted = on("noted", "n1", &[("by", text("its entry"))], Cause::Message);
    let heard = match step_on_message(table, notes, &noted, &id("Entry", "n1")) {
        StepOutcome::Applied(done) => done.next_records().record(&name("Note"), &OpaqueId::new("n1".to_string())),
        StepOutcome::Refused(_) => None,
    };
    let heard = heard.and_then(|fields| fields.get(&name("heard")).cloned());
    let by_hand = Ok(vec![Some((name("noted"), id("Note", "n1"), Some(text("its entry"))))]);
    let guarded = matches!(&unasked, Err(Refusal::Guard { .. }));
    // With no sender handed, the follow-on that answers it can't be planned, and the step refuses the move by its name.
    let stopped = unsent
        == Err(Refusal::EffectCannotApply {
            effect: name("noted"),
        });
    let (delivered, handed) = match the_sender_delivered(table) {
        Ok((left, handed)) => (Ok(left), handed),
        Err(why) => (Err(why), Vec::new()),
    };
    // The kernel's own delivery: the note's commit leaves the make, the note's wake-up sends its copy, and the entry's
    // machine receives it. The entry's answer goes to the record whose commit sent it, by its type and id.
    let delivered_by_hand = Ok(vec![Planned::Message {
        action: name("noted"),
        to: id("Note", "n7"),
        input: [(name("by"), text("its entry"))].into_iter().collect(),
        paths: Default::default(),
    }]);
    if delivered != delivered_by_hand {
        broken.push(format!(
            "sender: through the kernel's delivery the entry's commit left {delivered:?}, and by hand it answers the sending record, {delivered_by_hand:?}"
        ));
        return;
    }
    // The step answers a sender by the message's own type (`id_as`), so only what the machine was handed says whether
    // the kernel named the sender by its type as well as its id.
    let the_note = Value::Id { record: name("Note"), id: OpaqueId::new("n7".to_string()) };
    if handed != [Some(the_note.clone())] {
        broken.push(format!(
            "sender: the entry's machine was handed {handed:?} as the sender of the move the message caused, where the \
             record whose commit sent it is {the_note:?}, by its type and its id"
        ));
        return;
    }
    if logged == by_hand && guarded && stopped && heard == Some(text("its entry from n1")) {
        answered.insert("sender");
    } else {
        broken.push(format!(
            "sender: the entry made by a message answered {logged:?}, by a request {unasked:?}, with no sender handed {unsent:?}, and the note heard {heard:?}; by hand the first is {by_hand:?}, the second a guard's refusal, the third its answer's EffectCannotApply and the last \"its entry from n1\""
        ));
    }
}

/// What the entry's commit left when its first move came as a make through the kernel's own path, each machine v2's
/// own under the one integration: a note's commit, as its log holds it, wrote note n7 and left the make of entry n1; the note's
/// wake-up sends the make's copy; the entry's machine receives it. The sender is of another type than its receiver, so
/// a kernel that named the receiver's type, or the receiver, as the sender is seen here. S-VERIFY-05's watch hears the
/// entry's machine, as the simulator's does, so a watch that can't read a move a message caused as it was decided is seen
/// here too.
fn the_sender_delivered(table: &TransitionTable) -> Result<(Vec<Planned<Value>>, Vec<Option<Value>>), String> {
    let serving = Serving {
        bundle: "sender".to_string(),
        control_position: 0,
    };
    let heard = Arc::new(Mutex::new(Vec::new()));
    let senders = Arc::new(Mutex::new(Vec::new()));
    let watch = BothReadings {
        as_written: table.clone(),
        heard: Arc::clone(&heard),
        senders: Arc::clone(&senders),
    };
    let entry = with_authorizer(table.clone(), serving.clone()).heard_by(Box::new(watch));
    let (mut entry, mut note) = (entry, with_authorizer(table.clone(), serving.clone()));
    let principal = Principal::verified(CallerKind::Person, OpaqueId::new("someone".to_string()), None);
    let made = Planned::Make {
        action: name("log"),
        to: Value::Id { record: name("Entry"), id: OpaqueId::new("n1".to_string()) },
        input: [(name("note"), text("first"))].into_iter().collect(),
        paths: Default::default(),
        if_missing: false,
    };
    let sending = CommitRecord {
        position: 0,
        action: name("add"),
        cause: CommitCause::Move(Cause::Request),
        principal,
        commit_time: Time(Int::from_i128(1_000)),
        written: vec![WrittenRecord {
            record: name("Note"),
            id: OpaqueId::new("n7".to_string()),
            fields: BTreeMap::new(),
        }],
        key: CommitKey::Caller("the note's add".to_string()),
        params_digest: Vec::new(),
        bundle: serving.bundle.clone(),
        control_position: serving.control_position,
        platform_positions: Vec::new(),
        follow_ons: vec![made],
        follow_on_keys: vec![CommitKey::Kernel(b"the make's own key".to_vec())],
        next_due: None,
        trace_context: Vec::new(),
        refused: None,
        fired: None,
        caused_by: None,
        message_outcome: None,
        claims: Vec::new(),
        asked_effects: Vec::new(),
        effect_journal: Vec::new(),
        previous_hash: Vec::new(),
        asked_modules: Vec::new(),
        module_journal: Vec::new(),
        egress_journal: Vec::new(),
        moved: None,
        standing: CauseStanding::MayChangeApps,
    };
    let mut notes = Rows::default();
    notes.rows.insert(log_key(0), sending.to_row().map_err(|why| why.0)?);
    let wake_up = DueTimer {
        name: WAKE_TIMER.to_string(),
        deadline_ms: 1_000,
        attempt: 0,
        payload: Vec::new(),
    };
    note.on_timer(&wake_up, &mut notes).map_err(|why| why.0)?;
    let [(_, copy)] = notes.sent.as_slice() else {
        return Err(format!("the note's wake-up sent {} copies", notes.sent.len()));
    };
    let mut entries = Rows::default();
    entry.handle(copy, &mut entries).map_err(|why| why.0)?;
    let logged = entries.commit_at(0).map_err(|why| why.0)?;
    let handed = senders.lock().map_err(|_| "the watch's senders were poisoned".to_string())?.clone();
    let compared = heard.lock().map_err(|_| "the watch's tally was poisoned".to_string())?.clone();
    if compared.is_empty() || compared.iter().any(Result::is_err) {
        return Err(format!(
            "S-VERIFY-05's watch on the entry's machine compared the step over solver terms with the step over values on \
             the move the message caused, and heard {compared:?}: each must agree"
        ));
    }
    match logged.refused {
        None if logged.cause == CommitCause::Move(Cause::Message) => Ok((logged.follow_ons, handed)),
        None => Err(format!("the entry's commit came of {:?}", logged.cause)),
        Some(reason) => Err(format!("the entry's move was refused: {reason:?}")),
    }
}

/// S-VERIFY-05's invariant on a machine, as the simulator's is: each move its one step decides is read again as the
/// spec is written, over solver terms, and held to what the step over values did.
#[derive(Debug)]
struct BothReadings {
    as_written: TransitionTable,
    heard: Arc<Mutex<Vec<Result<(), Disagreement>>>>,
    /// The sender each move it heard was handed, as the kernel's delivery wrote it in the copy.
    senders: Arc<Mutex<Vec<Option<Value>>>>,
}

impl MoveWatch for BothReadings {
    fn decided(&mut self, before: &ActorRecords, (one, sender): (&Move, Option<&Value>), outcome: &StepOutcome) {
        let compared = match sender {
            Some(sender) => compare_message_move(&self.as_written, before, (one, sender), outcome),
            None => compare_move(&self.as_written, before, one, outcome),
        };
        if let Ok(mut heard) = self.heard.lock() {
            heard.push(compared);
        }
        if let Ok(mut senders) = self.senders.lock() {
            senders.push(sender.cloned());
        }
    }
}

/// `minted_id`, on `forms/minted.qnt`, through the one loader, the one step and the kernel's own commit and delivery
/// (decisions 174 and 191 (p) 8; the made-records model's rules `a_minted_id_takes_the_senders_full_name`,
/// `the_commit_stores_the_made_type` and `a_given_id_in_the_minted_form_is_refused`). A desk's first move makes a note
/// under its own id and two under ids it leaves to the kernel, called and as a method: the loader holds the two as no id,
/// the step plans them by the type they make, and the desk's commit, decided by the kernel machine under the one integration,
/// stores them so, with a key each, which is the follow-on key of the desk's actor by its type and id, the caller's key,
/// the position and the step, worked out here apart from the commit. Its wake-up sends each to the id that make's stored
/// key mints, of the type its commit stored, the two apart and apart from the own id's, and a second holder reading the
/// same log, under a bundle that calls the note a card, sends them to the same notes. A shelf under the desk's id, asked
/// under the same key at the same position, mints at the same step apart from the desk, by its type alone. A caller's
/// first move under an id of the minted form is refused as an id no record can have, and one under a plain id, or under
/// an id that starts as the minted form does and isn't one (too short, or upper-case hex), is not; a later move on an
/// absent id of the minted form is not found, as any later move on an absent record is.
fn the_minted_id(dir: &Path, answered: &mut BTreeSet<&'static str>, broken: &mut Vec<String>) {
    let read = fs::read_to_string(dir.join("forms/minted.qnt")).map_err(|why| why.to_string());
    let written = read.and_then(|text| generate_marked_part(&text).map_err(|why| format!("{why:?}")));
    let loaded = written.and_then(|text| load(&[file("minted.qnt", &text)], &CEILINGS).map_err(|why| format!("{why:?}")));
    let app = match loaded {
        Ok(admitted) => admitted.ir,
        Err(why) => return broken.push(format!("minted_id: forms/minted.qnt does not load: {why}")),
    };
    let ids: Option<Vec<(bool, bool)>> = app.action(&name("Desk"), &name("open_desk")).map(|action| {
        let makes = action.follow_ons.iter().filter_map(|one| match one {
            FollowOn::Make { id, if_missing, .. } => Some((id.is_some(), *if_missing)),
            _ => None,
        });
        makes.collect()
    });
    if ids != Some(vec![(true, false), (false, false), (false, true)]) {
        return broken.push(format!(
            "minted_id: open_desk's makes give ids {ids:?}, and only the first gives one, its own: the others leave it to the kernel"
        ));
    }
    let table = TransitionTable::new(app);
    let mut opened = a_move(&table, "open_desk", &[]);
    opened.record = OpaqueId::new("d-1".to_string());
    let shape = |one: &Planned<Value>| match one {
        Planned::Make { to, if_missing, .. } => Some((Some(to.clone()), None, *if_missing)),
        Planned::MakeMinted { record, if_missing, .. } => Some((None, Some(record.clone()), *if_missing)),
        _ => None,
    };
    let planned: Vec<_> = match step(&table, &ActorRecords::new(), &opened) {
        StepOutcome::Applied(done) => done.follow_ons().iter().filter_map(shape).collect(),
        StepOutcome::Refused(refused) => return broken.push(format!("minted_id: open_desk is refused: {:?}", refused.refusal)),
    };
    let own = Value::Id { record: name("Note"), id: OpaqueId::new("d-1".to_string()) };
    let by_hand = vec![(Some(own), None, false), (None, Some(name("Note")), false), (None, Some(name("Note")), true)];
    if planned != by_hand {
        return broken.push(format!(
            "minted_id: open_desk plans its makes as {planned:?}, and by hand they are {by_hand:?}: the two left to the kernel by the type they make"
        ));
    }
    let read_again = fs::read_to_string(dir.join("forms/minted.qnt")).map_err(|why| why.to_string());
    let renamed = read_again.map(|text| text.replace("Note", "Card"));
    let renamed = renamed.and_then(|text| generate_marked_part(&text).map_err(|why| format!("{why:?}")));
    let renamed = renamed.and_then(|text| load(&[file("minted.qnt", &text)], &CEILINGS).map_err(|why| format!("{why:?}")));
    let another = match renamed {
        Ok(admitted) => TransitionTable::new(admitted.ir),
        Err(why) => return broken.push(format!("minted_id: forms/minted.qnt with its note called a card does not load: {why}")),
    };
    match the_minted_ids_delivered(&table, &another) {
        Ok(()) => {
            answered.insert("minted_id");
        }
        Err(why) => broken.push(format!("minted_id: {why}")),
    }
}

/// The desk's commit through the kernel machine, its wake-up's copies, another holder's under another bundle, a shelf's
/// commit under the same id and key, and a caller's first moves.
fn the_minted_ids_delivered(table: &TransitionTable, another: &TransitionTable) -> Result<(), String> {
    let serving = Serving {
        bundle: "minted".to_string(),
        control_position: 0,
    };
    let principal = Principal::verified(CallerKind::Person, OpaqueId::new("someone".to_string()), None);
    let request = |action: &str, record: &str, input: Vec<(String, Value)>| MoveRequest {
        set: type_declaring(table, action).clone(),
        action: name(action),
        record: OpaqueId::new(record.to_string()),
        input,
        principal: principal.clone(),
        key: format!("the caller's key for {record}"),
        trace_context: Vec::new(),
        platform_positions: Vec::new(),
        stored_bytes: None,
        only_roles: None,
        standing: CauseStanding::MayChangeApps,
        asked: None,
    };
    let mut desks = Rows::default();
    let mut desk = with_authorizer(table.clone(), serving.clone());
    let reply = desk.handle(&request("open_desk", "d-1", Vec::new()).to_bytes().map_err(|why| why.0)?, &mut desks);
    let reply = MoveReply::from_bytes(&reply.map_err(|why| why.0)?).map_err(|why| why.0)?;
    if !matches!(reply, MoveReply::Applied { .. }) {
        return Err(format!("the desk's first move answered {reply:?}"));
    }
    let commit = desks.commit_at(0).map_err(|why| why.0)?;
    let stored: Vec<bool> = commit.follow_ons.iter().map(|one| matches!(one, Planned::MakeMinted { .. })).collect();
    if stored != [false, true, true] || commit.follow_on_keys.len() != stored.len() {
        return Err(format!("the desk's commit holds {:?} under {} keys", commit.follow_ons, commit.follow_on_keys.len()));
    }
    let desk_d1 = OpaqueId::new("d-1".to_string());
    let caller_key = CommitKey::Caller("the caller's key for d-1".to_string());
    let keyed: Vec<CommitKey> = (0_u64..3)
        .map(|step| follow_on_key(&actor_name_of(table.app(), &name("Desk"), &desk_d1), &caller_key, 0, step))
        .collect();
    if commit.follow_on_keys != keyed {
        return Err(format!(
            "the desk's commit stores the keys {:?}; by hand they are its actor's, by its type and id, the caller's key, position 0 and each step: {keyed:?}",
            commit.follow_on_keys
        ));
    }
    let minted: Vec<OpaqueId> = commit.follow_on_keys[1..]
        .iter()
        .map(minted_id)
        .collect::<Result<_, _>>()
        .map_err(|why| format!("a stored key mints no id: {why:?}"))?;
    let wake_up = DueTimer {
        name: WAKE_TIMER.to_string(),
        deadline_ms: 1_000,
        attempt: 0,
        payload: Vec::new(),
    };
    desk.on_timer(&wake_up, &mut desks).map_err(|why| why.0)?;
    let to: Vec<String> = desks.sent.iter().map(|(to, _)| to.clone()).collect();
    let note = |id: &OpaqueId| actor_name_of(table.app(), &name("Note"), id);
    let by_hand = vec![note(&OpaqueId::new("d-1".to_string())), note(&minted[0]), note(&minted[1])];
    let apart = minted[0] != minted[1] && minted.iter().all(|id| id.as_str().starts_with('~'));
    if to != by_hand || !apart {
        return Err(format!(
            "the desk's wake-up sent to {to:?}; by hand its own id's make goes to its note d-1 and the others to the notes {minted:?}, each apart: {by_hand:?}"
        ));
    }
    let mut restored = Rows {
        rows: desks.rows.clone(),
        sent: Vec::new(),
    };
    let mut next_holder = with_authorizer(another.clone(), serving.clone());
    next_holder.on_timer(&wake_up, &mut restored).map_err(|why| why.0)?;
    let again: Vec<String> = restored.sent.iter().map(|(to, _)| to.clone()).collect();
    if again != to {
        return Err(format!(
            "a second holder of the desk's log, under a bundle that calls the note a card, sent to {again:?}, and the first to {to:?}"
        ));
    }
    let mut shelves = Rows::default();
    let mut shelf = with_authorizer(table.clone(), serving.clone());
    let stocked = shelf.handle(&request("stock", "d-1", Vec::new()).to_bytes().map_err(|why| why.0)?, &mut shelves);
    let stocked = MoveReply::from_bytes(&stocked.map_err(|why| why.0)?).map_err(|why| why.0)?;
    let shelved = shelves.commit_at(0).map_err(|why| why.0)?;
    // The shelf's minted make is its step 1, as the desk's first is, so only the sender's type tells the two apart.
    let shelf_minted = shelved.follow_on_keys.get(1).map(minted_id).transpose().map_err(|why| format!("{why:?}"))?;
    let shelf_is_minted = matches!(shelved.follow_ons.get(1), Some(Planned::MakeMinted { .. }));
    if !matches!(stocked, MoveReply::Applied { .. })
        || !shelf_is_minted
        || shelf_minted.is_none()
        || shelf_minted.as_ref() == Some(&minted[0])
    {
        return Err(format!(
            "the shelf d-1's first move, under the desk's key at the desk's position, answered {stocked:?} and minted {shelf_minted:?} at step 1, and the desk minted {:?} at step 1: one id of two types must mint apart",
            minted[0]
        ));
    }
    let line = vec![("line".to_string(), Value::Int(Int::from_i128(1)))];
    let mut notes = Rows::default();
    let mut note = with_authorizer(table.clone(), serving.clone());
    let forged = format!("~{}", "ab".repeat(minted[0].as_str().len().saturating_sub(1) / 2));
    let asked = request("write", &forged, line.clone()).to_bytes().map_err(|why| why.0)?;
    let refused = MoveReply::from_bytes(&note.handle(&asked, &mut notes).map_err(|why| why.0)?).map_err(|why| why.0)?;
    let asked = request("write", "n-plain", line.clone()).to_bytes().map_err(|why| why.0)?;
    let taken = MoveReply::from_bytes(&note.handle(&asked, &mut notes).map_err(|why| why.0)?).map_err(|why| why.0)?;
    let hex = minted[0].as_str().len().saturating_sub(1);
    let not_the_form = [
        "~ab".to_string(),
        format!("~{}", "a".repeat(hex.saturating_sub(1))),
        format!("~{}", "a".repeat(hex.saturating_add(1))),
        format!("~{}", "AB".repeat(hex / 2)),
    ];
    let mut others = Vec::new();
    for id in &not_the_form {
        let mut rows = Rows::default();
        let asked = request("write", id, line.clone()).to_bytes().map_err(|why| why.0)?;
        others.push(MoveReply::from_bytes(&note.handle(&asked, &mut rows).map_err(|why| why.0)?).map_err(|why| why.0)?);
    }
    let mut absent = Rows::default();
    let asked = request("rewrite", &forged, Vec::new()).to_bytes().map_err(|why| why.0)?;
    let later = MoveReply::from_bytes(&note.handle(&asked, &mut absent).map_err(|why| why.0)?).map_err(|why| why.0)?;
    let others_applied = others.iter().all(|one| matches!(one, MoveReply::Applied { .. }));
    match (&refused, &taken, &later) {
        (MoveReply::Refused { reason: RefusedFor::InvalidId }, MoveReply::Applied { .. }, MoveReply::Refused { reason: RefusedFor::NoSuchRecord })
            if others_applied =>
        {
            Ok(())
        }
        _ => Err(format!(
            "a caller's first move under {forged}, of the minted form, answered {refused:?}, one under a plain id {taken:?}, ones under {not_the_form:?}, which are not of that form, {others:?}, and a later move on the absent {forged} {later:?}; by hand the first is refused as an invalid id, the plain and the not-the-form ones applied and the later one not found"
        )),
    }
}

/// One actor's rows behind the transaction: all a machine sees of the world.
#[derive(Default)]
struct Rows {
    rows: BTreeMap<Vec<u8>, Vec<u8>>,
    /// What left with them, to whom.
    sent: Vec<(String, Vec<u8>)>,
}

impl Txn for Rows {
    fn now(&self) -> u64 {
        1_000
    }

    fn epoch(&self) -> u64 {
        1
    }

    fn get(&mut self, key: &[u8]) -> Result<Option<Vec<u8>>, MachineError> {
        Ok(self.rows.get(key).cloned())
    }

    fn put(&mut self, key: &[u8], value: &[u8]) -> Result<(), MachineError> {
        self.rows.insert(key.to_vec(), value.to_vec());
        Ok(())
    }

    fn delete(&mut self, key: &[u8]) -> Result<(), MachineError> {
        self.rows.remove(key);
        Ok(())
    }

    fn list(&mut self, prefix: &[u8], start: &[u8], most: usize) -> Result<Vec<Row>, MachineError> {
        let under = self.rows.iter().filter(|(key, _)| key.starts_with(prefix) && key.as_slice() >= start);
        Ok(under.take(most).map(|(key, value)| (key.clone(), value.clone())).collect())
    }

    fn send(&mut self, to: &str, _id: u64, body: Vec<u8>) -> Result<(), MachineError> {
        self.sent.push((to.to_string(), body));
        Ok(())
    }

    fn set_timer(&mut self, _name: &str, _deadline_ms: u64, _payload: &[u8], _retries: u32) -> Result<(), MachineError> {
        Ok(())
    }

    fn cancel_timer(&mut self, _name: &str) -> Result<(), MachineError> {
        Ok(())
    }
}

impl Rows {
    fn commit_at(&self, position: u64) -> Result<CommitRecord, MachineError> {
        let row = self.rows.get(&log_key(position));
        CommitRecord::from_row(row.ok_or_else(|| MachineError(format!("no commit at {position}")))?)
    }
}

/// `is_person` and its like, each true of its own kind alone, `by_request` of its own cause, and an agent's kind.
fn the_callers_and_causes(table: &TransitionTable, worked: &ActorRecords, answered: &mut BTreeSet<&'static str>, broken: &mut Vec<String>) {
    let id = |text: &str| OpaqueId::new(text.to_string());
    let callers: [(&'static str, Principal); 5] = [
        ("is_person", Principal::verified(CallerKind::Person, id("someone"), None)),
        ("is_agent", Principal::verified_agent(id("a"), id("p"), None)),
        ("is_app", Principal::verified(CallerKind::App, id("x"), None)),
        ("is_platform", Principal::verified(CallerKind::Platform, id("the_platform"), None)),
        ("is_anonymous", Principal::verified(CallerKind::Anonymous, id("nobody"), None)),
    ];
    for (at, (operator, principal)) in callers.iter().enumerate() {
        let asked = moved(table, worked, &sums_move(table, "ask", &[], 2000, principal, Cause::Request));
        let held = asked.as_ref().ok().and_then(|next| sums_field(next, "callers"));
        let wanted: Vec<bool> = (0..callers.len()).map(|one| one == at).collect();
        if held == Some(truths(&wanted)) {
            answered.insert(operator);
        } else {
            broken.push(format!("{operator}: of its own kind alone it should be true, and the five read {held:?}"));
        }
    }
    let causes: [(&'static str, Cause); 6] = [
        ("by_request", Cause::Request),
        ("by_timer", Cause::TimerFire),
        ("by_intent", Cause::IntentDelivery),
        ("by_message", Cause::Message),
        ("by_module_answer", Cause::ModuleAnswer),
        ("by_effect_answer", Cause::EffectAnswer),
    ];
    let person = Principal::verified(CallerKind::Person, id("someone"), None);
    for (at, (operator, cause)) in causes.iter().enumerate() {
        let asked = moved(table, worked, &sums_move(table, "ask", &[], 2000, &person, *cause));
        let held = asked.as_ref().ok().and_then(|next| sums_field(next, "causes"));
        let wanted: Vec<bool> = (0..causes.len()).map(|one| one == at).collect();
        if held == Some(truths(&wanted)) {
            answered.insert(operator);
        } else {
            broken.push(format!("{operator}: of its own cause alone it should be true, and the six read {held:?}"));
        }
    }
    let of_a_kind = |kind: Option<&str>| {
        let agent = Principal::verified_agent(id("a"), id("p"), kind.map(name));
        let asked = moved(table, worked, &sums_move(table, "ask", &[], 2000, &agent, Cause::Request));
        asked.ok().and_then(|next| sums_field(&next, "kind_is"))
    };
    let kinds = [of_a_kind(Some("helper")), of_a_kind(Some("service")), of_a_kind(None)];
    if kinds == [Some(Value::Bool(true)), Some(Value::Bool(false)), Some(Value::Bool(false))] {
        answered.insert("agent_kind_is");
    } else {
        broken.push(format!("agent_kind_is of helper, of another kind and of no known kind reads {kinds:?}"));
    }
}

/// What the kernel computes and Quint only stands in for, a record's own times, and a record's fields by name.
fn what_quint_stands_in_for(table: &TransitionTable, worked: &ActorRecords, answered: &mut BTreeSet<&'static str>, broken: &mut Vec<String>) {
    let person = Principal::verified(CallerKind::Person, OpaqueId::new("someone".to_string()), None);
    let stamp = sums_move(table, "stamp", &[("whom", sums_id("r"))], 5000, &person, Cause::Request);
    let stamped = match moved(table, worked, &stamp) {
        Ok(stamped) => stamped,
        Err(refusal) => {
            broken.push(format!("stamp is refused: {refusal:?}"));
            return;
        }
    };
    let time = |at: i128| Value::Time(Time(Int::from_i128(at)));
    let answers: [(&[&'static str], &str, Value); 7] = [
        (&["format", "as_text"], "said", text("9 and b")),
        (&["digest"], "mark", text(DIGEST_OF_ABC)),
        (&["created_at"], "born", time(1000)),
        (&["updated_at"], "moved", time(1000)),
        // The parent's id, a dot and the part, as a child's opaque id is written.
        (&["child_id"], "kid", sums_id("r.x")),
        (&["field"], "field_is", number(10)),
        (&["with"], "with_is", number(3)),
    ];
    for (operators, called, wanted) in &answers {
        if sums_field(&stamped, called).as_ref() == Some(wanted) {
            answered.extend(operators.iter().copied());
        } else {
            broken.push(format!("{}: {called} is {:?}, and by hand it is {wanted:?}", operators.join(", "), sums_field(&stamped, called)));
        }
    }
    // A second stamp, so `updated_at` reads the first stamp's time and `created_at` still the first move's.
    let again = sums_move(table, "stamp", &[("whom", sums_id("r"))], 9000, &person, Cause::Request);
    match moved(table, &stamped, &again) {
        Ok(next) if (sums_field(&next, "born"), sums_field(&next, "moved")) == (Some(time(1000)), Some(time(5000))) => {}
        Ok(next) => broken.push(format!(
            "after a second stamp, created_at reads {:?} and updated_at {:?}",
            sums_field(&next, "born"),
            sums_field(&next, "moved")
        )),
        Err(refusal) => broken.push(format!("a second stamp is refused: {refusal:?}")),
    }
}

/// Whether this reads the one record it is about, `Expr::This`, and no table.
fn reads_this(expr: &temper_ir::kinds::expr::Expr) -> bool {
    let mut pending = vec![expr];
    let mut this = false;
    while let Some(current) = pending.pop() {
        match current {
            temper_ir::kinds::expr::Expr::This => this = true,
            temper_ir::kinds::expr::Expr::Table(_) | temper_ir::kinds::expr::Expr::NextTable(_) => return false,
            _ => {}
        }
        pending.extend(current.parts());
    }
    this
}

/// Each form of a rule comes to the rule it says, by the name it was declared under.
fn the_rules(app: &App, answered: &mut BTreeSet<&'static str>, broken: &mut Vec<String>) {
    let mut one = |operator: &'static str, called: &str, is_it: &dyn Fn(&temper_ir::kinds::rule::Rule) -> bool| {
        match app.rules.iter().find(|rule| rule.name.as_str() == called) {
            Some(rule) if is_it(rule) => {
                answered.insert(operator);
            }
            Some(rule) => broken.push(format!("{operator}: {called} came to {:?}", rule.form)),
            None => broken.push(format!("{operator}: {called} is not among the app's rules")),
        }
    };
    one("rule", "sums_are_not_below_zero", &|rule| {
        matches!(&rule.form, RuleForm::SingleRecord { record, .. } if record.as_str() == "Sums") && rule.proof_steps.is_empty()
    });
    one("rule_proved", "sums_by_a_fact", &|rule| {
        matches!(rule.form, RuleForm::SingleRecord { .. } | RuleForm::CrossRecord { .. })
            && !rule.proof_steps.is_empty()
            && !rule.helper_facts.is_empty()
    });
    one("step_rule", "sums_stay", &|rule| matches!(&rule.form, RuleForm::Step { record, .. } if record.as_str() == "Sums"));
    one("leads_to", "worked_stays", &|rule| matches!(rule.form, RuleForm::Liveness { .. }) && rule.leads_to_outline.is_empty());
    one("leads_to_by", "worked_stays_by", &|rule| matches!(rule.form, RuleForm::Liveness { .. }) && !rule.leads_to_outline.is_empty());
    let each_sum = |rule: &temper_ir::kinds::rule::Rule| {
        matches!(&rule.form, RuleForm::RecordLiveness { record, when, leads_to }
            if record.as_str() == "Sums" && reads_this(when) && reads_this(leads_to))
    };
    one("each_leads_to", "worked_each_stays", &|rule| each_sum(rule) && rule.leads_to_outline.is_empty());
    one("each_leads_to_by", "worked_each_stays_by", &|rule| {
        each_sum(rule) && rule.leads_to_outline.len() == 1 && rule.leads_to_outline.iter().all(reads_this)
    });
    one("policy_rule", "nobody_unknown_works", &|rule| matches!(rule.form, RuleForm::Policy { .. }));
}

/// What the spec comes to, with the marked part as the generator writes it, as far as a limit goes.
fn reason_of(spec: &str) -> Option<Reason> {
    match load(&[file("forms.qnt", spec)], &CEILINGS) {
        Err(LoadRefusal::Spec(refusal)) => Some(refusal.reason),
        _ => None,
    }
}

/// `spec` with this line instead of the guard that says `true`, with `before` above it in the record's module.
fn with_guard(spec: &str, before: &str, guard: &str) -> String {
    let line = "  pure def either_guard(t: Row, i: SetIn, c: Ctx): bool = true\n";
    assert!(spec.contains(line), "the fixture has changed, so this can't put a guard in it");
    spec.replacen(line, &format!("{before}  pure def either_guard(t: Row, i: SetIn, c: Ctx): bool = {guard}\n"), 1)
}

fn nested(depth: usize, open: &str, middle: &str, close: &str) -> String {
    format!("{}{middle}{}", open.repeat(depth), close.repeat(depth))
}

fn lets(depth: usize, inside: &str) -> String {
    let mut body = inside.to_string();
    for level in 0..depth {
        body = format!("{{ val l{level} = {body}  l{level} }}");
    }
    body
}

fn record_types(depth: usize) -> String {
    let mut types = "  type Deep0 = { a: int }\n".to_string();
    for level in 1..depth {
        types.push_str(&format!("  type Deep{level} = {{ a: Deep{} }}\n", level - 1));
    }
    let top = depth - 1;
    types.push_str(&format!("  pure def same(x: Deep{top}, y: Deep{top}): bool = x == y\n"));
    types
}

fn helpers(depth: usize) -> String {
    let mut chain = "  pure def h0(x: int): int = x + 1\n".to_string();
    for level in 1..depth {
        chain.push_str(&format!("  pure def h{level}(x: int): int = h{}(x)\n", level - 1));
    }
    chain
}

/// Helpers that each wrap their argument in twice the lists of the last, past what a type may hold, in a file
/// nested no deeper than a few levels.
fn wrapping(wraps: usize) -> String {
    let lists = |depth: usize| format!("{}a{}", "List[".repeat(depth), "]".repeat(depth));
    let mut helpers = "  pure def w1(x: a): List[a] = [x]\n".to_string();
    let mut depth = 1;
    while depth < wraps {
        let twice = depth * 2;
        helpers.push_str(&format!("  pure def w{twice}(x: a): {} = w{depth}(w{depth}(x))\n", lists(twice)));
        depth = twice;
    }
    helpers
}

/// Helpers that each use their argument four times, so a value of a few lines lowers to more nodes than a file may hold.
fn copying(copies: usize) -> String {
    let mut helpers = "  pure def c0(x: int): int = x + x + x + x\n".to_string();
    for level in 1..copies {
        let below = format!("c{}(x)", level - 1);
        helpers.push_str(&format!("  pure def c{level}(x: int): int = {below} + {below} + {below} + {below}\n"));
    }
    helpers
}

/// However deep it goes, it is refused for the limit, and goes no further.
fn past_the_limits(spec: &str, broken: &mut Vec<String>) {
    let deep = RECURSION.value().0 as usize;
    let mut each = |what: &str, one: &dyn Fn(usize) -> String| {
        let mut refused_for_it = false;
        for depth in 1..=(deep * 2) {
            match reason_of(&one(depth)) {
                Some(Reason::Limit(_) | Reason::Parse(ParseErrorKind::TooDeep(_))) => refused_for_it = true,
                _ if refused_for_it => broken.push(format!("{what} {depth} deep is past a limit, and this one was not")),
                _ => {}
            }
        }
        if !refused_for_it {
            broken.push(format!("{what} nested {} deep was never refused for a limit", deep * 2));
        }
    };
    let holding = |condition: String| format!("require({condition}, \"It holds.\")");
    each("a sum", &|depth| with_guard(spec, "", &holding(format!("{}1 > 0", "1 + ".repeat(depth)))));
    each("a call", &|depth| with_guard(spec, "", &holding(nested(depth, "not(", "true", ")"))));
    each("definitions", &|depth| with_guard(spec, "", &holding(lets(depth, "true"))));
    for around in 1..=3 {
        each("a call inside definitions", &|depth| {
            with_guard(spec, "", &holding(lets(around, &nested(depth, "not(", "true", ")"))))
        });
    }
    each("definitions inside a call", &|depth| {
        with_guard(spec, "", &holding(nested(depth, "not(", &lets(1, "true"), ")")))
    });
    each("a call inside a comparison", &|depth| {
        with_guard(spec, "", &holding(format!("true == {}", nested(depth, "not(", "true", ")"))))
    });
    each("a helper's type at the end of a call", &|depth| {
        with_guard(spec, &wrapping(32), &holding(nested(depth, "not(", "w32(true) == w32(true)", ")")))
    });
    each("definitions at the end of a sum", &|depth| {
        with_guard(spec, "", &holding(format!("{{ val l = 1  l }}{} > 0", " + 1".repeat(depth))))
    });
    let same = "  pure def same(x: int): int = x\n";
    each("a helper's call at the end of a sum", &|depth| {
        with_guard(spec, same, &holding(format!("same(1){} > 0", " + 1".repeat(depth))))
    });
    for sign in ["", "-"] {
        each("a helper's call", &|depth| {
            with_guard(spec, same, &holding(format!("0 == {sign}{}", nested(depth, "same(", "1", ")"))))
        });
    }
    each("record types", &|depth| with_guard(spec, &record_types(depth.max(1)), "true"));
    each("helpers", &|depth| {
        let inlined = spec.replacen("count: t.field(\"count\") + 1,", &format!("count: h{}(t.count),", depth - 1), 1);
        with_guard(&inlined, &helpers(depth), "true")
    });
}

/// A library's types read as themselves where the file gives them no plain form.
fn types_with_no_plain_form(broken: &mut Vec<String>) {
    let plain = BTreeMap::new();
    let shown = show(&Ty::Nominal(Nominal::Time, None), &plain, DepthLeft::of(RECURSION));
    if shown.as_deref() != Ok("Time") {
        broken.push(format!("a time with no plain form reads as {shown:?}"));
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let Some(fixtures) = args.get(1) else {
        eprintln!("quint-forms: needs the fixtures");
        return ExitCode::from(2);
    };
    let dir = Path::new(fixtures);
    let read = |path: &str| fs::read_to_string(dir.join(path));
    let (Ok(spec), Ok(operators), Ok(shop), Ok(score), Ok(charge), Ok(paid_verify)) = (
        read("forms/forms.qnt"),
        read("forms/operators.qnt"),
        read("shop/shop.qnt"),
        read("shop/score.rs"),
        read("shop/charge.rs"),
        read("shop/paid_verify.rs"),
    ) else {
        eprintln!("quint-forms: the fixtures are not there");
        return ExitCode::from(2);
    };
    let table = match load(&[file("forms.qnt", &spec)], &CEILINGS) {
        Ok(admitted) => TransitionTable::new(admitted.ir),
        Err(refusal) => {
            println!("quint-forms: the fixture is refused: {refusal:?}");
            return ExitCode::FAILURE;
        }
    };
    let mut broken = Vec::new();
    the_forms(&table, &mut broken);
    let shop_ir = load(
        &[
            file("shop.qnt", &shop),
            file("score.rs", &score),
            file("charge.rs", &charge),
            file("paid_verify.rs", &paid_verify),
        ],
        &CEILINGS,
    )
        .map(|admitted| admitted.ir)
        .ok();
    match load(&[file("operators.qnt", &operators)], &CEILINGS) {
        Ok(admitted) => {
            let mut answered = the_operators(&TransitionTable::new(admitted.ir.clone()), &mut broken);
            the_rules(&admitted.ir, &mut answered, &mut broken);
            // The step has no cron function yet, so this can only hold what the skin makes of one, on the whole form.
            let settled = shop_ir.as_ref().and_then(|app| app.action(&name("Order"), &name("settled")));
            if settled.is_some_and(|action| format!("{action:?}").contains("CronNext { timer: Name(\"nightly\")")) {
                answered.insert("cron_next");
            }
            the_own_id_and_sender(dir, &mut answered, &mut broken);
            the_minted_id(dir, &mut answered, &mut broken);
            the_parent_of(dir, &mut answered, &mut broken);
            println!("quint-forms: not yet: cron_next's answer through the step, which waits on S-WORK-10's cron function");
            for operator in OPERATORS.iter().chain(FORMS.iter()).filter(|operator| !answered.contains(*operator)) {
                broken.push(format!("the closed operator {operator} has no answer worked out by hand that holds"));
            }
        }
        Err(refusal) => broken.push(format!("the operators' fixture is refused: {refusal:?}")),
    }
    past_the_limits(&spec, &mut broken);
    types_with_no_plain_form(&mut broken);

    // What must be a literal, written as a name for one.
    let declared = "  pure val record: RecordDecl = { name: \"Thing\", status: \"status\" }\n";
    if !spec.contains(declared) {
        println!("quint-forms: the fixture has changed, so a declaration can't be changed in it");
        return ExitCode::FAILURE;
    }
    let by_a_name = format!("{declared}  pure val no_marks: List[Mark] = []\n  pure val marks: List[Mark] = no_marks\n");
    match reason_of(&spec.replacen(declared, &by_a_name, 1)) {
        Some(Reason::NotLiteral) => {}
        other => broken.push(format!("marks that are no literal: {other:?}")),
    }
    // A type built up by helpers, past what a type may hold, from a few lines nested no deeper than these.
    let built_up = with_guard(
        &spec,
        &wrapping(32),
        "require({ val deep = w32(w32(w32(w32(w32(w32(1))))))  deep == deep }, \"It holds.\")",
    );
    match reason_of(&built_up) {
        Some(Reason::Limit(_)) => {}
        other => broken.push(format!("a type built up past the limit: {other:?}")),
    }
    // A value that copies what it is given, past what a file may lower to.
    let copied = spec.replacen("count: t.field(\"count\") + 1,", "count: c12(t.count),", 1);
    match reason_of(&with_guard(&copied, &copying(13), "true")) {
        Some(Reason::Limit(_)) => {}
        other => broken.push(format!("a helper that copies its argument past the budget: {other:?}")),
    }
    // What is no hash, where a module says what it hashes to.
    let hash = "ef218e2c7f7e82ecd358a2accece9fb2a2cf8485fb72c7e599f417bb80563c00";
    if !shop.contains(hash) {
        println!("quint-forms: the whole-form fixture has changed, so a module's hash can't be changed in it");
        return ExitCode::FAILURE;
    }
    let not_a_hash = shop.replacen(hash, "zz", 1);
    let files = [
        file("shop.qnt", &not_a_hash),
        file("score.rs", &score),
        file("charge.rs", &charge),
        file("paid_verify.rs", &paid_verify),
    ];
    match load(&files, &CEILINGS) {
        Err(LoadRefusal::Spec(refusal)) if refusal.reason == Reason::NotAHash => {}
        other => broken.push(format!("a module's hash that is no hash: {:?}", other.map(|_| "it loads"))),
    }

    if broken.is_empty() {
        println!("quint-forms: ok");
        return ExitCode::SUCCESS;
    }
    for line in &broken {
        println!("quint-forms: {line}");
    }
    ExitCode::FAILURE
}
