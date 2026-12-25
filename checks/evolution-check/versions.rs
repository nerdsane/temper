//! `checks/49-evolution-check` (S-EVOLVE-02): the install checks' evolution step, `temper_check::gate::compared_with`,
//! the one admission runs over a version's parent, against every single change of a fixture version, each told what
//! the strand definition says of it. Every status of every type dropped, every field's type changed, every action and
//! timer that work its moves leave names taken away, every type's group changed, every type given a unique key and every
//! type dropped: each must be refused naming the type and the part of the definition it fails,
//! and the converter that would fix a status or a field must take that refusal away. Additive changes, and the version
//! itself, and a changed rule, must pass naming what was not checked. So a step that checks the new version alone, or skips a kind of change, is caught.
//! Through the whole gate, `verdict_on`, over a parent given beside it: a version that adds a field to a stored type with
//! no initial value and no converter must be refused, and one that gives it an initial value, one that changes a field's
//! type with no converter and one that adds a new type must be admitted.
//!
//! Exit 1 means a change was judged otherwise than the strand definition says, and exit 2 that this could not run.

use std::process::ExitCode;

use temper_check::gate::{
    NotOverStored, PARENT, Parent, REPLACED, STORED_RECORDS, bundle_hash, bundle_of_files, compared_with, verdict_on,
};
use temper_check::loader::BundleFile;
use temper_ir::kinds::App;
use temper_ir::kinds::Sentence;
use temper_ir::kinds::action::{Action, Effect, FollowOn, OutcomePaths, Sources, Target};
use temper_ir::kinds::converter::Converter;
use temper_ir::kinds::expr::{BinaryOp, Expr};
use temper_ir::kinds::policy::Policy;
use temper_ir::kinds::record::{AlternateId, Field, Record};
use temper_ir::kinds::rule::{Rule, RuleForm};
use temper_ir::kinds::timer::{Timer, TimerWhen};
use temper_ir::schema::InputSchema;
use temper_ir::values::{Int, Name, Type, Value};

const PARENT_HASH: &[u8] = b"hash-of-the-version-it-replaces";

fn name(text: &str) -> Name {
    Name::parse(text).expect("a fixture's name is a name")
}

fn field(called: &str, ty: Type, initial: Option<Value>) -> Field {
    Field {
        name: name(called),
        ty,
        index: false,
        server_derived: false,
        personal_to: None,
        initial,
        elements_owned_by: None,
        third_party: None,
        short_lived: None,
        sentence: None,
    }
}

fn record(called: &str, parent: Option<&str>, statuses: &[&str]) -> Record {
    let sum = Type::Sum(statuses.iter().map(|status| (name(status), None)).collect());
    Record {
        name: name(called),
        fields: vec![
            field("status", sum, None),
            field("note", Type::Text, Some(Value::Text("".into()))),
            field("count", Type::Int, Some(Value::Int(Int::from_i128(0)))),
        ],
        status: name("status"),
        status_sentences: Default::default(),
        superstates: vec![],
        alternate_ids: vec![],
        parent: parent.map(name),
    }
}

fn to_status(variant: &str) -> Effect {
    Effect::Set {
        on: Target::This,
        field: name("status"),
        value: Expr::Variant {
            name: name(variant),
            payload: None,
        },
    }
}

fn action(called: &str, of: &str, from: Option<&[&str]>, to: &str, follow_ons: Vec<FollowOn>) -> Action {
    Action {
        name: name(called),
        record: name(of),
        sources: from.map_or(Sources::Absent, |from| {
            Sources::Statuses(from.iter().map(|status| name(status)).collect())
        }),
        input: InputSchema { keys: vec![] },
        guard: vec![],
        effects: vec![to_status(to)],
        follow_ons,
        published: false,
        sentence: None,
    }
}

fn line_a() -> Target {
    Target::Child {
        record: name("Line"),
        id: Expr::Literal(Value::Id {
            record: name("Line"),
            id: temper_ir::values::OpaqueId::new("o.a".to_owned()),
        }),
    }
}

/// The version the proposals here replace: an order with its lines, a timer, an intent to a line, and a message to a
/// depot with its paths.
fn parent() -> App {
    let paths = OutcomePaths {
        applied: Some(name("TellApplied")),
        failed: None,
        unknown: None,
        refused: Some(name("TellRefused")),
    };
    let tell = FollowOn::Message {
        record: name("Depot"),
        action: name("Told"),
        to: Expr::Literal(Value::Id {
            record: name("Depot"),
            id: temper_ir::values::OpaqueId::new("d".to_owned()),
        }),
        input: Default::default(),
        paths,
    };
    let arm = FollowOn::ArmTimer {
        timer: name("expiry"),
        input: Default::default(),
    };
    let nudge = FollowOn::Intent {
        action: name("Nudged"),
        on: line_a(),
        input: Default::default(),
    };
    const ANY: &[&str] = &["Open", "Waiting", "Done"];
    let rule = Rule {
        name: name("counts_stay_positive"),
        sentence: Sentence("a count is never below zero".into()),
        form: RuleForm::SingleRecord {
            record: name("Order"),
            holds: Expr::Binary(
                BinaryOp::LessOrEqual,
                Box::new(Expr::Literal(Value::Int(Int::from_i128(0)))),
                Box::new(Expr::Field {
                    of: Box::new(Expr::This),
                    record: name("Order"),
                    field: name("count"),
                }),
            ),
        },
        helper_facts: vec![],
        proof_steps: vec![],
        leads_to_outline: vec![],
    };
    App {
        records: vec![
            record("Order", None, &["Open", "Waiting", "Done"]),
            record("Line", Some("Order"), &["Fresh", "Done"]),
            record("Depot", None, &["Ready"]),
        ],
        actions: vec![
            action("Open", "Order", None, "Open", vec![]),
            action("Wait", "Order", Some(&["Open"]), "Waiting", vec![arm]),
            action("Expired", "Order", Some(&["Waiting"]), "Done", vec![]),
            action("Nudge", "Order", Some(ANY), "Open", vec![nudge]),
            action("Tell", "Order", Some(ANY), "Open", vec![tell]),
            action("TellApplied", "Order", Some(ANY), "Done", vec![]),
            action("TellRefused", "Order", Some(ANY), "Open", vec![]),
            action("LineOpen", "Line", None, "Fresh", vec![]),
            action("Nudged", "Line", Some(&["Fresh", "Done"]), "Done", vec![]),
            action("Stock", "Depot", None, "Ready", vec![]),
            action("Told", "Depot", Some(&["Ready"]), "Ready", vec![]),
        ],
        rules: vec![rule],
        timers: vec![Timer {
            name: name("expiry"),
            record: name("Order"),
            when: TimerWhen::Wait {
                after: Expr::Literal(Value::Milliseconds(Int::from_i128(30_000))),
            },
            fires: name("Expired"),
        }],
        imports: vec![],
        integrations: vec![],
        module_contracts: vec![],
        converters: vec![],
        policy: Policy {
            groups: vec![],
            roles: vec![],
            statements: vec![],
        },
        limits: vec![],
    }
}

/// A converter on this type from the parent that sets this field.
fn converter(record: &str, sets: &str, to: Expr) -> Converter {
    Converter {
        record: name(record),
        from_version: PARENT_HASH.to_vec(),
        fields: [(name(sets), to)].into_iter().collect(),
    }
}

/// What a change must come to: passed, or refused with each of these in the refusal's words.
enum Says {
    Passes,
    Refused(Vec<String>),
}

struct Change {
    what: String,
    new: App,
    says: Says,
}

fn refused(parts: &[&str]) -> Says {
    Says::Refused(parts.iter().map(|part| (*part).to_owned()).collect())
}

fn record_mut<'a>(app: &'a mut App, called: &str) -> &'a mut Record {
    app.records
        .iter_mut()
        .find(|record| record.name == name(called))
        .expect("the fixture declares it")
}

/// Every single change of the parent this check knows, each with what the strand definition says of it.
fn changes() -> Vec<Change> {
    let base = parent();
    let mut all = vec![Change {
        what: "the version itself".to_owned(),
        new: base.clone(),
        says: Says::Passes,
    }];
    for was in &base.records {
        let statuses: Vec<Name> = was.statuses().expect("a status").keys().cloned().collect();
        for status in &statuses {
            let kept: Vec<&str> = statuses.iter().filter(|one| *one != status).map(Name::as_str).collect();
            let mut new = base.clone();
            record_mut(&mut new, was.name.as_str()).fields[0].ty =
                Type::Sum(kept.iter().map(|one| (name(one), None)).collect());
            all.push(Change {
                what: format!("{} drops its status {}", was.name.as_str(), status.as_str()),
                new: new.clone(),
                says: refused(&[was.name.as_str(), status.as_str(), "declares no such status", "converter"]),
            });
            let first = kept.first().copied().unwrap_or("Open");
            new.converters.push(converter(
                was.name.as_str(),
                "status",
                Expr::Variant {
                    name: name(first),
                    payload: None,
                },
            ));
            all.push(Change {
                what: format!(
                    "{} drops its status {} with a converter that sets its status",
                    was.name.as_str(),
                    status.as_str()
                ),
                new,
                says: Says::Passes,
            });
        }
        for at in 1..was.fields.len() {
            let field = &was.fields[at];
            let mut new = base.clone();
            record_mut(&mut new, was.name.as_str()).fields[at].ty = Type::Bool;
            all.push(Change {
                what: format!("{}'s {} changes its type", was.name.as_str(), field.name.as_str()),
                new: new.clone(),
                says: refused(&[was.name.as_str(), field.name.as_str(), "would not be of its type"]),
            });
            new.converters.push(converter(
                was.name.as_str(),
                field.name.as_str(),
                Expr::Literal(Value::Bool(false)),
            ));
            all.push(Change {
                what: format!(
                    "{}'s {} changes its type with a converter that sets it",
                    was.name.as_str(),
                    field.name.as_str()
                ),
                new,
                says: Says::Passes,
            });
        }
        let mut new = base.clone();
        record_mut(&mut new, was.name.as_str())
            .fields
            .push(field("added", Type::Int, Some(Value::Int(Int::from_i128(1)))));
        all.push(Change {
            what: format!("{} gains a field with an initial value", was.name.as_str()),
            new,
            says: Says::Passes,
        });
        let mut new = base.clone();
        record_mut(&mut new, was.name.as_str())
            .fields
            .push(field("added", Type::Int, None));
        all.push(Change {
            what: format!("{} gains a field with no initial value", was.name.as_str()),
            new,
            says: refused(&[was.name.as_str(), "added", "adds it with no initial value"]),
        });
        let mut new = base.clone();
        let regrouped = record_mut(&mut new, was.name.as_str());
        regrouped.parent = match &was.parent {
            Some(_) => None,
            None => Some(name("Depot")).filter(|_| was.name != name("Depot")).or(Some(name("Order"))),
        };
        all.push(Change {
            what: format!("{} changes its group", was.name.as_str()),
            new,
            says: refused(&[was.name.as_str(), "would move its stored records to another actor"]),
        });
        let mut new = base.clone();
        record_mut(&mut new, was.name.as_str()).alternate_ids.push(AlternateId {
            name: name("by_note"),
            fields: vec![name("note")],
        });
        all.push(Change {
            what: format!("{} gains a unique key", was.name.as_str()),
            new,
            says: refused(&[was.name.as_str(), "by_note", "hold no claim"]),
        });
        let mut new = base.clone();
        new.records.retain(|record| record.name != was.name);
        all.push(Change {
            what: format!("{} is dropped", was.name.as_str()),
            new,
            says: refused(&[was.name.as_str(), "declares no such type"]),
        });
    }
    // Each action that work a move leaves names, and the timer: the record whose move leaves it strands.
    for (gone, sender) in [
        ("Expired", "Order"),
        ("Nudged", "Order"),
        ("Told", "Order"),
        ("TellApplied", "Order"),
        ("TellRefused", "Order"),
    ] {
        let mut new = base.clone();
        new.actions.retain(|one| one.name != name(gone));
        all.push(Change {
            what: format!("{gone}, which work of an {sender} names, is dropped"),
            new,
            says: refused(&[sender, gone, "lacks"]),
        });
    }
    let mut new = base.clone();
    new.timers.clear();
    all.push(Change {
        what: "the timer an Order's move arms is dropped".to_owned(),
        new,
        says: refused(&["Order", "expiry", "lacks"]),
    });
    let mut new = base.clone();
    new.rules[0].sentence = Sentence("a count is never below zero, said again".into());
    if let RuleForm::SingleRecord { holds, .. } = &mut new.rules[0].form {
        *holds = Expr::Literal(Value::Bool(true));
    }
    all.push(Change {
        what: "a rule changes".to_owned(),
        new,
        // A changed rule strands nothing it can name: it is proved of the new version, and whether it holds of every
        // state the old one allowed is said as not checked (Rita, 27 Nov 2026, "edit freely like v1").
        says: Says::Passes,
    });
    let mut new = base.clone();
    new.actions.push(action("Reopen", "Order", Some(&["Done"]), "Open", vec![]));
    all.push(Change {
        what: "an action is added".to_owned(),
        new,
        says: Says::Passes,
    });
    let mut new = base.clone();
    record_mut(&mut new, "Order").fields[0].ty = Type::Sum(
        ["Open", "Waiting", "Done", "Archived"]
            .iter()
            .map(|one| (name(one), None))
            .collect(),
    );
    all.push(Change {
        what: "a status is added".to_owned(),
        new,
        says: Says::Passes,
    });
    all
}

/// A version of one type, `Tally`, whose field `a` starts at 0, as an author writes it; each version over it below
/// changes these lines.
const TALLIES: &str = r#"module tally_record {
  import temper.* from "./temper"

  type TallyId = Id
  type Phase = Open | Closed
  type Row = { phase: Phase, a: int }
  type Msg = NoMsgs
  type Ask = NoAsks

  pure val record: RecordDecl = { name: "Tally", status: "phase" }
  pure val moves: List[MoveDecl[Phase]] = [
    { name: "start", from: FirstMove },
    { name: "close", from: Statuses([Open]) },
  ]
  pure val initial: { a: int } = { a: 0 }

  pure def start_guard(i: NoInput, c: Ctx): bool = true
  pure def start_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { phase: Open, a: 0 }, follow: [] }
  pure def close_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def close_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: Closed }, follow: [] }
  // temper:generated begin
  // temper:generated end
}

module tallies {
  import temper.* from "./temper"
  import tally_record as tally_record

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Tally", moves: ["start", "close"] }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
"#;

/// The version over [`TALLIES`] these replacements make, its marked part written as an author's tool writes it.
fn tallies_with(replaced: &[(&str, &str)]) -> Result<String, String> {
    let mut text = TALLIES.to_owned();
    for (was, now) in replaced {
        if !text.contains(was) {
            return Err(format!("the fixture holds no {was:?} to replace"));
        }
        text = text.replace(was, now);
    }
    Ok(text)
}

/// What admission's whole gate, `temper_check::gate::verdict_on`, says of a version given over [`TALLIES`] with that
/// version's files beside it, as a proposal over a deployed version is: refused, with why, or admitted, with its bounds.
fn over_tallies(parent: &str, child: &str) -> Result<Option<String>, Vec<String>> {
    let file = |path: &str, text: &str| BundleFile {
        path: path.to_owned(),
        text: text.to_owned(),
    };
    let given = bundle_of_files(&[
        file(PARENT, &bundle_hash(parent.as_bytes())),
        file(&format!("{REPLACED}spec.qnt"), parent),
        file("spec.qnt", child),
    ]);
    let verdict = verdict_on(&given, Vec::new());
    match verdict.refused_at {
        Some(why) => Ok(Some(why)),
        None => Err(verdict.basis.bounds),
    }
}

/// Over the parent, admission refuses a version that adds a field to a stored type with neither an initial value nor
/// a converter, naming the type, the field and the fix; the same field with an initial value is admitted, and so is a
/// field whose type changes with no converter (Rita, 27 Nov 2026), its verdict saying what changed. Err when a fixture
/// can't be made or the parent is not admitted on its own, so nothing here was judged.
fn over_a_parent(broken: &mut Vec<String>) -> Result<(), String> {
    let parent = tallies_with(&[])?;
    if let Some(why) = verdict_on(parent.as_bytes(), Vec::new()).refused_at {
        return Err(format!("the parent fixture is refused on its own: {why}"));
    }
    let row = "type Row = { phase: Phase, a: int }";
    let started = "{ phase: Open, a: 0 }";
    let added = tallies_with(&[
        (row, "type Row = { phase: Phase, a: int, b: int }"),
        (started, "{ phase: Open, a: 0, b: 0 }"),
    ])?;
    match over_tallies(&parent, &added) {
        Ok(Some(why)) => {
            let missing: Vec<&str> = [STORED_RECORDS, "Tally's b", "initial value"]
                .into_iter()
                .filter(|part| !why.contains(part))
                .collect();
            if !missing.is_empty() {
                broken.push(format!(
                    "over the parent, Tally gains b with no initial value: refused without naming {missing:?}: {why}"
                ));
            }
        }
        Ok(None) => {}
        Err(bounds) => broken.push(format!(
            "over the parent, Tally gains b with no initial value: admitted, and every stored Tally would stop any move that reads b: {bounds:?}"
        )),
    }
    let with_initial = tallies_with(&[
        (row, "type Row = { phase: Phase, a: int, b: int }"),
        (started, "{ phase: Open, a: 0, b: 0 }"),
        (
            "pure val initial: { a: int } = { a: 0 }",
            "pure val initial: { a: int, b: int } = { a: 0, b: 0 }",
        ),
    ])?;
    if let Ok(Some(why)) = over_tallies(&parent, &with_initial) {
        broken.push(format!(
            "over the parent, Tally gains b with an initial value: refused, and it strands nothing: {why}"
        ));
    }
    let retyped = tallies_with(&[
        (row, "type Row = { phase: Phase, a: bool }"),
        (started, "{ phase: Open, a: false }"),
        ("pure val initial: { a: int } = { a: 0 }", "pure val initial: { a: bool } = { a: false }"),
    ])?;
    match over_tallies(&parent, &retyped) {
        Ok(Some(why)) => broken.push(format!(
            "over the parent, Tally's a changes its type with no converter: refused, though Rita's default of 27 Nov admits it: {why}"
        )),
        Ok(None) => {}
        Err(bounds) => {
            let said = bounds.iter().any(|bound| {
                bound.contains("admitted as it changes the version it replaces")
                    && bound.contains("Tally's a")
                    && bound.contains("would not be of its type")
            });
            if !said {
                broken.push(format!(
                    "over the parent, Tally's a changes its type with no converter: admitted, and its verdict does not say what changed: {bounds:?}"
                ));
            }
        }
    }
    // A type the parent never had has no stored records, so a field of it with no initial value strands nothing.
    let new_type = tallies_with(&[
        (
            "module tallies {",
            "module mark_record {\n  import temper.* from \"./temper\"\n\n  type MarkId = Id\n  type Phase = Placed | Gone\n  type Row = { phase: Phase, n: int }\n  type Msg = NoMsgs\n  type Ask = NoAsks\n\n  pure val record: RecordDecl = { name: \"Mark\", status: \"phase\" }\n  pure val moves: List[MoveDecl[Phase]] = [{ name: \"place\", from: FirstMove }]\n\n  pure def place_guard(i: NoInput, c: Ctx): bool = true\n  pure def place_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { phase: Placed, n: 1 }, follow: [] }\n  // temper:generated begin\n  // temper:generated end\n}\n\nmodule tallies {",
        ),
        (
            "import tally_record as tally_record",
            "import tally_record as tally_record\n  import mark_record as mark_record",
        ),
    ])?;
    if let Ok(Some(why)) = over_tallies(&parent, &new_type) {
        broken.push(format!(
            "over the parent, a new type Mark with a field of no initial value: refused, and it has no stored records to strand: {why}"
        ));
    }
    Ok(())
}

fn main() -> ExitCode {
    let old = parent();
    let parent = Parent {
        app: &old,
        hash: PARENT_HASH,
    };
    let mut broken = Vec::new();
    let mut judged = 0_u32;
    for change in changes() {
        judged += 1;
        let said = compared_with(&change.new, &parent);
        match (&change.says, &said) {
            (Says::Passes, Ok(lines)) if lines.iter().any(|line| line.contains("not checked")) => {}
            (Says::Passes, Ok(lines)) => broken.push(format!(
                "{}: it passed and its verdict claims what was not checked: {lines:?}",
                change.what
            )),
            (Says::Passes, Err(NotOverStored(why))) => {
                broken.push(format!("{}: refused, and it strands nothing: {why}", change.what))
            }
            (Says::Refused(parts), Err(NotOverStored(why))) => {
                let missing: Vec<&String> = parts.iter().filter(|part| !why.contains(part.as_str())).collect();
                if !missing.is_empty() {
                    broken.push(format!("{}: refused without naming {missing:?}: {why}", change.what));
                }
            }
            (Says::Refused(parts), Ok(lines)) => broken.push(format!(
                "{}: it passed, and it must be refused naming {parts:?}: {lines:?}",
                change.what
            )),
        }
    }
    if let Err(why) = over_a_parent(&mut broken) {
        println!("{why}, so nothing over a parent was judged");
        return ExitCode::from(2);
    }
    if judged < 40 {
        println!("only {judged} changes were judged, so this checked too little");
        return ExitCode::from(2);
    }
    if broken.is_empty() {
        println!("the evolution step judged all {judged} changes as the strand definition says");
        return ExitCode::SUCCESS;
    }
    for line in &broken {
        println!("{line}");
    }
    ExitCode::from(1)
}
