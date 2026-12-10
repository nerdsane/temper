//! `checks/49-quint-skin`, last part (S-IR-02): what a spec's new forms do, from the one loader through the one step.
//!
//! `visit_record` in the whole-form fixture holds an action declared opening, the digest and each UTC calendar
//! part, and `cart_record` an opening action of a record that owns children. On an absent id an opening action runs
//! from the record's `initial`, on a present id as a normal move, and every other action on an absent id stays not
//! found. A digest and a calendar part give the known answers here, and a rule may not read what either built. The
//! script builds this against v2's crates.

use std::fs;
use std::path::Path;
use std::process::ExitCode;

use temper_check::loader::{BundleFile, LoadRefusal, load};
use temper_check::loader_checks::{Ceilings, LoaderRefusal, Problem};
use temper_ir::kinds::principal::{CallerKind, Cause, Principal};
use temper_ir::limits::Milliseconds;
use temper_ir::schema::ServerValues;
use temper_ir::values::{Int, Name, OpaqueId, Time, Value};
use temper_step::{ActorRecords, Move, Refusal, StepError, StepOutcome, TransitionTable, step};

const CEILINGS: Ceilings = Ceilings {
    destination_deadline: Milliseconds(30_000),
};
/// SHA-256 of "abc", FIPS 180's own example.
const DIGEST_OF_ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
/// Each is a moment and what it is on the Gregorian calendar in UTC, with Monday as 1.
const KNOWN_DATES: [(i128, [i128; 7]); 7] = [
    (1_709_211_909_250, [2024, 2, 29, 13, 5, 9, 4]),
    (-1, [1969, 12, 31, 23, 59, 59, 3]),
    (0, [1970, 1, 1, 0, 0, 0, 4]),
    (951_868_800_000, [2000, 3, 1, 0, 0, 0, 3]),
    (4_107_587_445_000, [2100, 3, 1, 12, 30, 45, 1]),
    (-11_670_994_677_000, [1600, 2, 29, 1, 2, 3, 2]),
    (-62_135_596_800_000, [1, 1, 1, 0, 0, 0, 1]),
];
const PARTS: [&str; 7] = ["year", "month", "day", "hour", "minute", "second", "weekday"];

fn name(text: &str) -> Name {
    Name::parse(text).expect("a fixture's name is a name")
}

fn file(path: &str, text: &str) -> BundleFile {
    BundleFile {
        path: path.to_string(),
        text: text.to_string(),
    }
}

fn the_move(table: &TransitionTable, action: &str, id: &str, note: Option<&str>, now: i128) -> Move {
    let keys: Vec<(&str, &str)> = note.iter().map(|note| ("note", *note)).collect();
    a_move(table, action, id, &keys, now)
}

/// The record type that declares the action of this name. The fixture loaded when an action was named by its name
/// alone, so one type declares each name.
fn type_declaring<'a>(table: &'a TransitionTable, action: &str) -> &'a Name {
    let declared = table.app().actions.iter().find(|one| one.name.as_str() == action);
    &declared.expect("a fixture's action is declared").record
}

fn a_move(table: &TransitionTable, action: &str, id: &str, keys: &[(&str, &str)], now: i128) -> Move {
    let action = table.app().action(type_declaring(table, action), &name(action)).expect("a fixture's action is declared");
    let request: Vec<(String, Value)> = keys.iter().map(|(key, text)| (key.to_string(), Value::Text(text.to_string().into()))).collect();
    let principal = Principal::verified(CallerKind::Person, OpaqueId::new("someone".to_string()), None);
    let server = ServerValues {
        principal: principal.clone(),
        commit_time: Time(Int::from_i128(now)),
        stored_bytes: None,
    };
    Move {
        set: action.record.clone(),
        action: action.name.clone(),
        record: OpaqueId::new(id.to_string()),
        input: action.input.check_request(&request, &server).expect("a fixture's request fits"),
        now: Time(Int::from_i128(now)),
        principal,
        cause: Cause::Request,
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let Some(fixtures) = args.get(1) else {
        eprintln!("quint-skin: needs the fixtures");
        return ExitCode::from(2);
    };
    let dir = Path::new(fixtures).join("shop");
    let read = |name: &str| fs::read_to_string(dir.join(name));
    let (Ok(spec), Ok(score), Ok(charge), Ok(paid_verify)) =
        (read("shop.qnt"), read("score.rs"), read("charge.rs"), read("paid_verify.rs"))
    else {
        eprintln!("quint-skin: the whole-form fixture is not there");
        return ExitCode::from(2);
    };
    let loaded = |text: &str| {
        load(
            &[
                file("shop.qnt", text),
                file("score.rs", &score),
                file("charge.rs", &charge),
                file("paid_verify.rs", &paid_verify),
            ],
            &CEILINGS,
        )
    };
    let table = match loaded(&spec) {
        Ok(admitted) => TransitionTable::new(admitted.ir),
        Err(refusal) => {
            println!("quint-skin: the whole-form bundle is refused: {refusal:?}");
            return ExitCode::FAILURE;
        }
    };
    let mut broken = Vec::new();
    opening_moves(&table, &mut broken);
    opening_with_children(&table, &mut broken);
    known_answers(&table, &mut broken);

    // A rule may not read what these built, directly or through a field that holds it.
    let app_rule = "  pure val groups: List[str] = [\"staff\"]\n";
    if !spec.contains(app_rule) {
        println!("quint-skin: the whole-form fixture has changed, so a rule can't be added to it");
        return ExitCode::FAILURE;
    }
    for (what, rule) in [
        ("a digest", "digest(\"a\") == \"a\""),
        (
            "a calendar part",
            "every(visit_record::visit_record_rows, one => utc_year(created_at(one)) > 0)",
        ),
        (
            "a field that holds a digest",
            "every(visit_record::visit_record_rows, one => one.mark != \"\")",
        ),
        (
            "a field that holds a calendar part",
            "every(visit_record::visit_record_rows, one => one.year > 0)",
        ),
    ] {
        let line = format!("  val opaque_read: bool = rule({rule}, \"It holds.\")\n{app_rule}");
        match loaded(&spec.replacen(app_rule, &line, 1)) {
            Err(LoadRefusal::Checks(LoaderRefusal {
                problem: Problem::RuleReadsFormatText,
                ..
            })) => {}
            other => broken.push(format!("a rule that reads {what}: {:?}", other.map(|_| "it loads"))),
        }
    }

    if broken.is_empty() {
        println!("quint-skin: opening moves, the digest and the calendar ok");
        return ExitCode::SUCCESS;
    }
    for line in &broken {
        println!("quint-skin: {line}");
    }
    ExitCode::FAILURE
}

/// The outcome of one move, or what it was refused for.
fn moved(table: &TransitionTable, actor: &ActorRecords, one: &Move) -> Result<ActorRecords, Refusal> {
    match step(table, actor, one) {
        StepOutcome::Applied(done) => Ok(done.next_records().clone()),
        StepOutcome::Refused(refused) => Err(refused.refusal),
    }
}

fn field(actor: &ActorRecords, id: &str, field: &str) -> Option<Value> {
    actor.record(&name("Visit"), &OpaqueId::new(id.to_string()))?.get(&name(field)).cloned()
}

fn number(value: i128) -> Option<Value> {
    Some(Value::Int(Int::from_i128(value)))
}

fn opening_moves(table: &TransitionTable, broken: &mut Vec<String>) {
    let empty = ActorRecords::new();
    let visit = |id: &str, note: &str| the_move(table, "visit", id, Some(note), 0);
    let leave = |id: &str| the_move(table, "leave", id, None, 0);

    let Ok(once) = moved(table, &empty, &visit("v", "abc")) else {
        broken.push("an opening action on an absent id is refused".to_string());
        return;
    };
    if field(&once, "v", "times") != number(1) {
        broken.push(format!(
            "an opening action on an absent id did not start from `initial`: times is {:?}",
            field(&once, "v", "times")
        ));
    }
    if !matches!(moved(table, &empty, &visit("v", "")), Err(Refusal::Guard { .. })) {
        broken.push("an opening action's guard does not hold on an absent id".to_string());
    }
    match moved(table, &empty, &leave("v")) {
        Err(Refusal::NoSuchRecord) => {}
        other => broken.push(format!("another action on an absent id: {other:?}, and it stays not found")),
    }
    let Ok(twice) = moved(table, &once, &visit("v", "abc")) else {
        broken.push("an opening action on a present id, from a status it names, is refused".to_string());
        return;
    };
    if field(&twice, "v", "times") != number(2) {
        broken.push(format!(
            "an opening action on a present id did not read the record: times is {:?}",
            field(&twice, "v", "times")
        ));
    }
    if !matches!(moved(table, &twice, &visit("v", "")), Err(Refusal::Guard { .. })) {
        broken.push("an opening action's guard does not hold on a present id".to_string());
    }
    let Ok(gone) = moved(table, &twice, &leave("v")) else {
        broken.push("a move from a present record is refused".to_string());
        return;
    };
    match moved(table, &gone, &visit("v", "abc")) {
        Err(Refusal::WrongStatus) => {}
        other => broken.push(format!("an opening action from a status it does not name: {other:?}")),
    }
}

/// A parent that does not exist yet has no children, and what its move writes lands with it.
fn opening_with_children(table: &TransitionTable, broken: &mut Vec<String>) {
    let add = |part: &str| a_move(table, "add_line", "c", &[("part", part)], 0);
    let lines_of = |actor: &ActorRecords| {
        let stored = actor.record(&name("Cart"), &OpaqueId::new("c".to_string()));
        stored.and_then(|cart| cart.get(&name("lines")).cloned())
    };
    let Ok(once) = moved(table, &ActorRecords::new(), &add("first")) else {
        broken.push("an opening action of a record that owns children is refused on an absent id".to_string());
        return;
    };
    let Ok(twice) = moved(table, &once, &add("second")) else {
        broken.push("an opening action of a record that owns children is refused on a present id".to_string());
        return;
    };
    if (lines_of(&once), lines_of(&twice)) != (number(1), number(2)) {
        broken.push(format!("a parent's opening action counts {:?} and then {:?}", lines_of(&once), lines_of(&twice)));
    }
}

fn known_answers(table: &TransitionTable, broken: &mut Vec<String>) {
    let empty = ActorRecords::new();
    for (now, expected) in KNOWN_DATES {
        let Ok(after) = moved(table, &empty, &the_move(table, "visit", "v", Some("abc"), now)) else {
            broken.push(format!("a move at {now} is refused"));
            continue;
        };
        if field(&after, "v", "mark") != Some(Value::Text(DIGEST_OF_ABC.to_string().into())) {
            broken.push(format!("the digest of abc is {:?}", field(&after, "v", "mark")));
        }
        for (part, value) in PARTS.iter().zip(expected) {
            if field(&after, "v", part) != number(value) {
                broken.push(format!("{part} of {now} is {:?}, not {value}", field(&after, "v", part)));
            }
        }
    }
    for far_off in [1_i128 << 64, -(1_i128 << 60)] {
        match moved(table, &empty, &the_move(table, "visit", "v", Some("abc"), far_off)) {
            Err(Refusal::CouldNotRun(StepError::TimeOffTheCalendar)) => {}
            other => broken.push(format!("a time off the calendar, {far_off}: {other:?}")),
        }
    }
}
