//! One word of a question means one thing, or a solver can prove what is false. Each app here has a rule a move breaks,
//! and each way a question's words could name two things with one word. The solver must not call any of those rules safe.

use std::collections::BTreeMap;
use std::io::Write;
use std::process::{Command, ExitCode, Stdio};

use temper_check::obligation::{Asking, Gap, NoQuestion, obligations_of};
use temper_ir::kinds::action::{Action, Effect, Sources, Target};
use temper_ir::kinds::expr::{BinaryOp, Expr};
use temper_ir::kinds::policy::Policy;
use temper_ir::kinds::record::{Field, Record};
use temper_ir::kinds::rule::{Rule, RuleForm};
use temper_ir::kinds::{App, Sentence};
use temper_ir::schema::{InputKey, InputSchema, InputSource};
use temper_ir::values::{Int, Name, Type, Value};

/// Two texts whose SHA-256 starts with the same eight bytes, found by a search and written down, which are one word if
/// a question goes by that much of a hash.
const ONE_SHORT_HASH: [&str; 2] = [
    "a text and another under one word 9145dcca297e9f93",
    "a text and another under one word 3b6e1b96e223e566",
];
/// Two variants that make two types with the same eight bytes of their text's SHA-256, found the same way.
const ONE_TYPE_HASH: [&str; 2] = ["v1b00a9dd29a7691b", "v8384fc6c308bf349"];

fn name(text: &str) -> Name {
    Name::parse(text).expect("a fixture's name is a name")
}

fn plain(called: &str, ty: Type) -> Field {
    Field {
        name: name(called),
        ty,
        index: false,
        server_derived: false,
        personal_to: None,
        initial: None,
        elements_owned_by: None,
        third_party: None,
        short_lived: None,
        sentence: None,
    }
}

fn int(value: i128) -> Expr {
    Expr::Literal(Value::Int(Int::from_i128(value)))
}

fn field_of(of: Expr, record: &str, called: &str) -> Expr {
    Expr::Field {
        of: Box::new(of),
        record: name(record),
        field: name(called),
    }
}

fn binary(op: BinaryOp, one: Expr, two: Expr) -> Expr {
    Expr::Binary(op, Box::new(one), Box::new(two))
}

fn set(called: &str, value: Expr) -> Effect {
    Effect::Set {
        on: Target::This,
        field: name(called),
        value,
    }
}

fn statuses() -> Type {
    Type::Sum([(name("Open"), None), (name("Done"), None)].into_iter().collect())
}

fn record(called: &str, fields: Vec<Field>) -> Record {
    Record {
        name: name(called),
        fields,
        status: name("status"),
        status_sentences: BTreeMap::new().into(),
        superstates: Vec::new(),
        alternate_ids: Vec::new(),
        parent: None,
    }
}

fn action(called: &str, on: &str, sources: Sources, keys: &[&str], effects: Vec<Effect>) -> Action {
    Action {
        name: name(called),
        record: name(on),
        sources,
        input: InputSchema {
            keys: keys
                .iter()
                .map(|key| InputKey {
                    name: name(key),
                    ty: Type::Int,
                    source: InputSource::Caller,
                })
                .collect(),
        },
        guard: Vec::new(),
        effects,
        follow_ons: Vec::new(),
        published: false,
        sentence: None,
    }
}

fn from_open() -> Sources {
    Sources::Statuses(vec![name("Open")])
}

fn rule(holds: RuleForm) -> Rule {
    Rule {
        name: name("the_rule"),
        sentence: Sentence("the rule".to_owned().into()),
        form: holds,
        helper_facts: Vec::new(),
        proof_steps: Vec::new(),
        leads_to_outline: Vec::new(),
    }
}

fn app(records: Vec<Record>, actions: Vec<Action>, the_rule: Rule) -> App {
    App {
        records,
        actions,
        rules: vec![the_rule],
        timers: Vec::new(),
        imports: Vec::new(),
        integrations: Vec::new(),
        module_contracts: Vec::new(),
        converters: Vec::new(),
        policy: Policy::default(),
        limits: Vec::new(),
    }
}

/// Field `b` of field `a`, and field `a_b`: `flip` takes one from the other, and `z` stays nothing only if they are one.
fn a_field_of_a_field() -> App {
    let inner: BTreeMap<Name, Type> = [(name("b"), Type::Int)].into_iter().collect();
    let this = || Expr::This;
    app(
        vec![record(
            "T",
            vec![
                plain("status", statuses()),
                plain("z", Type::Int),
                plain("a_b", Type::Int),
                plain("a", Type::Record(inner.into())),
            ],
        )],
        vec![action(
            "flip",
            "T",
            from_open(),
            &[],
            vec![set(
                "z",
                binary(
                    BinaryOp::Subtract,
                    field_of(this(), "T", "a_b"),
                    field_of(field_of(this(), "T", "a"), "T", "b"),
                ),
            )],
        )],
        rule(RuleForm::SingleRecord {
            record: name("T"),
            holds: binary(BinaryOp::Equal, field_of(Expr::This, "T", "z"), int(0)),
        }),
    )
}

/// One input key `k`, a record holding `x`, and another key `k_x`, in one action.
fn a_key_of_a_key() -> App {
    let inner: BTreeMap<Name, Type> = [(name("x"), Type::Int)].into_iter().collect();
    let mut flip = action(
        "flip",
        "T",
        from_open(),
        &["k_x"],
        vec![set(
            "z",
            binary(
                BinaryOp::Subtract,
                Expr::Input(name("k_x")),
                field_of(Expr::Input(name("k")), "T", "x"),
            ),
        )],
    );
    flip.input.keys.push(InputKey {
        name: name("k"),
        ty: Type::Record(inner.into()),
        source: InputSource::Caller,
    });
    app(
        vec![record("T", vec![plain("status", statuses()), plain("z", Type::Int)])],
        vec![flip],
        rule(RuleForm::SingleRecord {
            record: name("T"),
            holds: binary(BinaryOp::Equal, field_of(Expr::This, "T", "z"), int(0)),
        }),
    )
}

/// Two literals with one short hash. The move writes one, and the rule says the field holds the other.
fn two_literals() -> App {
    let text = |at: usize| Expr::Literal(Value::Text(ONE_SHORT_HASH[at].to_owned().into()));
    app(
        vec![record("T", vec![plain("status", statuses()), plain("note", Type::Text)])],
        vec![action("write", "T", from_open(), &[], vec![set("note", text(0))])],
        rule(RuleForm::SingleRecord {
            record: name("T"),
            holds: binary(BinaryOp::Equal, field_of(Expr::This, "T", "note"), text(1)),
        }),
    )
}

/// Two sums with one short hash, which a datatype of the one would say the other's values are.
fn two_types() -> App {
    let sum = |at: usize| Type::Sum([(name(ONE_TYPE_HASH[at]), None)].into_iter().collect());
    app(
        vec![record(
            "T",
            vec![
                plain("status", statuses()),
                plain("one", sum(0)),
                plain("two", sum(1)),
                plain("z", Type::Int),
            ],
        )],
        vec![action("flip", "T", from_open(), &[], vec![set("z", int(1))])],
        rule(RuleForm::SingleRecord {
            record: name("T"),
            holds: binary(
                BinaryOp::Equal,
                field_of(Expr::This, "T", "one"),
                field_of(Expr::This, "T", "two"),
            ),
        }),
    )
}

/// What Z3 says of a question.
fn z3_says(z3: &str, question: &str) -> Result<String, String> {
    let mut child = Command::new(z3)
        .args(["-in", "-smt2"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|why| format!("could not start Z3: {why}"))?;
    child
        .stdin
        .take()
        .ok_or("Z3 took no input")?
        .write_all(format!("{question}(check-sat)\n").as_bytes())
        .map_err(|why| format!("could not write to Z3: {why}"))?;
    let out = child.wait_with_output().map_err(|why| format!("Z3 did not end: {why}"))?;
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

/// Each question the app's rule has must be one a solver can't call safe.
fn no_question_calls_it_safe(z3: &str, called: &str, the_app: &App, wants_a_question: bool) -> Result<(), String> {
    for obligation in obligations_of(the_app, Asking::OnePerRule) {
        match obligation.questions {
            Ok(questions) => {
                if questions.is_empty() {
                    return Err(format!("{called}: a move breaks the rule, and its question asks nothing"));
                }
                for question in questions {
                    let said = z3_says(z3, &question)?;
                    if said != "sat" {
                        return Err(format!("{called}: Z3 said {said} of a rule a move breaks:\n{question}"));
                    }
                }
                println!("question-words: {called}: Z3 finds the move that breaks the rule");
            }
            Err(why) => {
                if wants_a_question {
                    return Err(format!("{called}: there should be a question, and there is none: {why:?}"));
                }
                // Two texts that would take one word are named as that, and nothing else names a gap here.
                if !matches!(
                    why,
                    NoQuestion::ReadsWhatHasNoForm
                        | NoQuestion::Untranslatable(Gap::TextsShareAName)
                        | NoQuestion::StepCouldNotRun
                ) {
                    return Err(format!("{called}: no question, for no reason it can have: {why:?}"));
                }
                println!("question-words: {called}: the second thing under one word is not written ({why:?})");
            }
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    let Some(z3) = std::env::args().nth(1) else {
        eprintln!("usage: question_words <z3>");
        return ExitCode::from(2);
    };
    let apps: [(&str, App, bool); 4] = [
        ("a field of a field and a field", a_field_of_a_field(), true),
        ("a key of a key and a key", a_key_of_a_key(), true),
        ("two literals with one short hash", two_literals(), false),
        ("two types with one short hash", two_types(), false),
    ];
    for (called, the_app, wants_a_question) in &apps {
        if let Err(why) = no_question_calls_it_safe(&z3, called, the_app, *wants_a_question) {
            eprintln!("question-words: {why}");
            return ExitCode::from(1);
        }
    }
    println!("question-words: ok");
    ExitCode::SUCCESS
}
