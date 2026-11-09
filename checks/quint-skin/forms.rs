//! `checks/49-quint-forms` (S-IR-02): what `forms/forms.qnt` writes, through the real loader and the real step,
//! and what a spec past a limit comes to. The script builds this against the real crates.
//!
//! Each move's result is worked out by hand here. A spec nested past a limit, in its types, its expressions or
//! the helpers a value inlines, is refused for that limit at a place in the file, however deep it goes. Nothing
//! it holds can overflow the stack, since each level spends the typed depth.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::ExitCode;

use temper_check::loader::{BundleFile, LoadRefusal, load};
use temper_check::loader_checks::Ceilings;
use temper_ir::kinds::principal::{CallerKind, Cause, Principal};
use temper_ir::limits::{DepthLeft, Milliseconds, RECURSION};
use temper_ir::schema::ServerValues;
use temper_ir::values::{Int, Name, OpaqueId, Time, Value};
use temper_quint::Reason;
use temper_quint::types::{Nominal, Ty, show};
use temper_quint_parser::ParseErrorKind;
use temper_step::{ActorRecords, Move, Refusal, StepOutcome, TransitionTable, step};

const CEILINGS: Ceilings = Ceilings {
    destination_deadline: Milliseconds(30_000),
};

fn name(text: &str) -> Name {
    Name::parse(text).expect("a fixture's name is a name")
}

fn file(path: &str, text: &str) -> BundleFile {
    BundleFile {
        path: path.to_string(),
        text: text.to_string(),
    }
}

fn a_move(table: &TransitionTable, action: &str, keys: &[(&str, Value)]) -> Move {
    let action = table.app().action(&name(action)).expect("a fixture's action is declared");
    let request: Vec<(String, Value)> = keys.iter().map(|(key, value)| (key.to_string(), value.clone())).collect();
    let principal = Principal::verified(CallerKind::Person, OpaqueId::new("someone".to_string()), None);
    let now = Time(Int::from_i128(0));
    let server = ServerValues {
        principal: principal.clone(),
        commit_time: now.clone(),
        stored_bytes: None,
    };
    Move {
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
    let (Ok(spec), Ok(shop), Ok(score), Ok(charge)) =
        (read("forms/forms.qnt"), read("shop/shop.qnt"), read("shop/score.rs"), read("shop/charge.rs"))
    else {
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
    let files = [file("shop.qnt", &not_a_hash), file("score.rs", &score), file("charge.rs", &charge)];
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
