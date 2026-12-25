//! Soundness check for `Table::get` and `Map::get` in rules (`t-v2-rule-get-guard`).
//!
//! At runtime (`temper_step::one_move::rule_reads_true`), evaluating a rule that hits `MissingKey` on `Map::get` or
//! `Table::get` returns `false`. The SMT obligations (`temper_check::obligation::obligations_of`) must therefore never
//! prove an unguarded missing-key rule safe (neither directly, nor under `not(...)`, nor under `exists`/`not(forall)`),
//! while guarded `get` expressions (`if has(k)`, `has(k) implies`, `forall id in table.keys()`, `forall k in m.keys()`)
//! continue to prove.

use std::collections::BTreeMap;
use std::io::Write;
use std::process::{Command, ExitCode, Stdio};

use temper_check::obligation::{Asking, obligations_of};
use temper_ir::kinds::action::{Action, Effect, Sources, Target};
use temper_ir::kinds::expr::{BinaryOp, BindOp, Expr, ManyOp, UnaryOp};
use temper_ir::kinds::policy::Policy;
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::kinds::record::{Field, Record};
use temper_ir::kinds::rule::{Rule, RuleForm};
use temper_ir::kinds::{App, Sentence};
use temper_ir::schema::{InputKey, InputSchema, InputSource};
use temper_ir::values::{Int, Name, OpaqueId, Text, Time, Type, Value};
use temper_step::TransitionTable;
use temper_step::interpret::Tables;
use temper_step::one_move::rule_reads_true;

fn name(text: &str) -> Name {
    Name::parse(text).expect("fixture name")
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

fn text(value: &str) -> Expr {
    Expr::Literal(Value::Text(Text::from(value)))
}

fn id_val(rec: &str, value: &str) -> Value {
    Value::Id {
        record: name(rec),
        id: OpaqueId::new(value.to_owned()),
    }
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

fn unary(op: UnaryOp, one: Expr) -> Expr {
    Expr::Unary(op, Box::new(one))
}

fn put(map: Expr, key: Expr, value: Expr) -> Expr {
    Expr::Put {
        map: Box::new(map),
        key: Box::new(key),
        value: Box::new(value),
    }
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

fn app_with_rule(records: Vec<Record>, actions: Vec<Action>, form: RuleForm) -> App {
    App {
        records,
        actions,
        timers: Vec::new(),
        rules: vec![Rule {
            name: name("the_rule"),
            sentence: Sentence("the rule".to_owned().into()),
            form,
            helper_facts: Vec::new(),
            proof_steps: Vec::new(),
            leads_to_outline: Vec::new(),
        }],
        imports: Vec::new(),
        integrations: Vec::new(),
        module_contracts: Vec::new(),
        converters: Vec::new(),
        policy: Policy::default(),
        limits: Vec::new(),
    }
}

fn item_record() -> Record {
    record(
        "item",
        vec![
            plain("status", statuses()),
            plain("count", Type::Int),
            plain("target", Type::Id(name("target"))),
            plain("bag", Type::Map(Box::new(Type::Text), Box::new(Type::Int))),
        ],
    )
}

fn target_record() -> Record {
    record("target", vec![plain("status", statuses()), plain("count", Type::Int)])
}

fn open_variant() -> Expr {
    Expr::Variant {
        name: name("Open"),
        payload: None,
    }
}

fn create_item() -> Action {
    Action {
        name: name("create"),
        record: name("item"),
        sources: Sources::Absent,
        input: InputSchema {
            keys: vec![InputKey {
                name: name("t"),
                ty: Type::Id(name("target")),
                source: InputSource::Caller,
            }],
        },
        guard: Vec::new(),
        effects: vec![
            set("status", open_variant()),
            set("count", int(0)),
            set("target", Expr::Input(name("t"))),
            set("bag", put(Expr::MakeMap(Vec::new()), text("a"), int(10))),
        ],
        follow_ons: Vec::new(),
        published: false,
        sentence: None,
    }
}

fn create_target() -> Action {
    Action {
        name: name("create"),
        record: name("target"),
        sources: Sources::Absent,
        input: InputSchema { keys: Vec::new() },
        guard: Vec::new(),
        effects: vec![set("status", open_variant()), set("count", int(0))],
        follow_ons: Vec::new(),
        published: false,
        sentence: None,
    }
}

fn base_records() -> Vec<Record> {
    vec![item_record(), target_record()]
}

fn base_actions() -> Vec<Action> {
    vec![create_item(), create_target()]
}

fn sample_item_row() -> Value {
    let mut fields = BTreeMap::new();
    fields.insert(
        name("status"),
        Value::Sum {
            variant: name("Open"),
            payload: None,
        },
    );
    fields.insert(name("count"), Value::Int(Int::from_i128(0)));
    fields.insert(name("target"), id_val("target", "t1"));
    let mut bag = BTreeMap::new();
    bag.insert(Value::Text(Text::from("a")), Value::Int(Int::from_i128(10)));
    fields.insert(name("bag"), Value::Map(bag.into()));
    Value::Record(fields.into())
}

fn sample_tables() -> Tables<Value> {
    let mut tables = Tables::new();
    let mut items = BTreeMap::new();
    items.insert(id_val("item", "i1"), sample_item_row());
    tables.insert(name("item"), Value::Map(items.into()));
    // Intentionally leave `target` empty so `t1` is absent in the table.
    tables.insert(name("target"), Value::Map(BTreeMap::new().into()));
    tables
}

fn z3_says(z3: &str, question: &str) -> Result<String, String> {
    let mut child = Command::new(z3)
        .arg("-in")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|why| format!("could not start Z3: {why}"))?;
    child
        .stdin
        .take()
        .ok_or("Z3 took no input")?
        .write_all(format!("{question}(check-sat)\n").as_bytes())
        .map_err(|why| format!("could not write to Z3: {why}"))?;
    let out = child
        .wait_with_output()
        .map_err(|why| format!("Z3 did not end: {why}"))?;
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

fn map_a_10() -> Expr {
    put(Expr::MakeMap(Vec::new()), text("a"), int(10))
}

fn map_b_10() -> Expr {
    put(Expr::MakeMap(Vec::new()), text("b"), int(10))
}

fn map_b_99() -> Expr {
    put(Expr::MakeMap(Vec::new()), text("b"), int(99))
}

fn set_a_b() -> Expr {
    Expr::Many(ManyOp::MakeSet, vec![text("a"), text("b")])
}

struct Case {
    label: &'static str,
    form: RuleForm,
    /// Expected runtime result on `sample_tables()` (with `item/i1` present and `target/t1` absent).
    runtime_holds: bool,
    /// Whether SMT (`obligations_of` + Z3) must prove the rule (`true`) or must NOT prove it (`false`).
    must_prove: bool,
}

fn cases() -> Vec<Case> {
    vec![
        // --- Part A: Unguarded missing-key `get` (holds in empty Init, runtime false after create -> SMT must NOT prove) ---
        Case {
            label: "unguarded Map::get missing key (Map().put(a,10).get(b) == 10)",
            form: RuleForm::SingleRecord {
                record: name("item"),
                holds: binary(BinaryOp::Equal, binary(BinaryOp::Get, map_a_10(), text("b")), int(10)),
            },
            runtime_holds: false,
            must_prove: false,
        },
        Case {
            label: "negated unguarded Map::get missing key (not(Map().put(a,10).get(b) == 99))",
            form: RuleForm::SingleRecord {
                record: name("item"),
                holds: unary(
                    UnaryOp::Not,
                    binary(BinaryOp::Equal, binary(BinaryOp::Get, map_a_10(), text("b")), int(99)),
                ),
            },
            runtime_holds: false,
            must_prove: false,
        },
        Case {
            label: "unguarded Map::get on field inside CrossRecord forall (forall id in item.keys(): item.get(id).bag.get(b) == 10)",
            form: RuleForm::CrossRecord {
                holds: Expr::Bind {
                    op: BindOp::ForAll,
                    over: Box::new(unary(UnaryOp::Keys, Expr::Table(name("item")))),
                    bound: name("id"),
                    body: Box::new(binary(
                        BinaryOp::Equal,
                        binary(
                            BinaryOp::Get,
                            field_of(
                                binary(BinaryOp::Get, Expr::Table(name("item")), Expr::Bound(name("id"))),
                                "item",
                                "bag",
                            ),
                            text("b"),
                        ),
                        int(10),
                    )),
                },
            },
            runtime_holds: false,
            must_prove: false,
        },
        Case {
            label: "unguarded Table::get missing row (target.get(this.target).count == target.get(this.target).count)",
            form: RuleForm::SingleRecord {
                record: name("item"),
                holds: binary(
                    BinaryOp::Equal,
                    field_of(
                        binary(
                            BinaryOp::Get,
                            Expr::Table(name("target")),
                            field_of(Expr::This, "item", "target"),
                        ),
                        "target",
                        "count",
                    ),
                    field_of(
                        binary(
                            BinaryOp::Get,
                            Expr::Table(name("target")),
                            field_of(Expr::This, "item", "target"),
                        ),
                        "target",
                        "count",
                    ),
                ),
            },
            runtime_holds: false,
            must_prove: false,
        },
        Case {
            label: "unguarded Map::get inside exists over unordered set (exists k in {b,a}: Map().put(b,10).get(k) == 10)",
            form: RuleForm::SingleRecord {
                record: name("item"),
                holds: Expr::Bind {
                    op: BindOp::Exists,
                    over: Box::new(Expr::Many(ManyOp::MakeSet, vec![text("b"), text("a")])),
                    bound: name("k"),
                    body: Box::new(binary(
                        BinaryOp::Equal,
                        binary(BinaryOp::Get, map_b_10(), Expr::Bound(name("k"))),
                        int(10),
                    )),
                },
            },
            runtime_holds: false,
            must_prove: false,
        },
        Case {
            label: "unguarded Map::get inside not(forall) over unordered set",
            form: RuleForm::SingleRecord {
                record: name("item"),
                holds: unary(
                    UnaryOp::Not,
                    Expr::Bind {
                        op: BindOp::ForAll,
                        over: Box::new(set_a_b()),
                        bound: name("k"),
                        body: Box::new(binary(
                            BinaryOp::Equal,
                            binary(BinaryOp::Get, map_b_99(), Expr::Bound(name("k"))),
                            int(10),
                        )),
                    },
                ),
            },
            runtime_holds: false,
            must_prove: false,
        },
        Case {
            label: "unguarded cross-table Table::get inside forall (forall id in item.keys(): target.get(item.get(id).target).count == target.get(item.get(id).target).count)",
            form: RuleForm::CrossRecord {
                holds: Expr::Bind {
                    op: BindOp::ForAll,
                    over: Box::new(unary(UnaryOp::Keys, Expr::Table(name("item")))),
                    bound: name("id"),
                    body: Box::new(binary(
                        BinaryOp::Equal,
                        field_of(
                            binary(
                                BinaryOp::Get,
                                Expr::Table(name("target")),
                                field_of(
                                    binary(BinaryOp::Get, Expr::Table(name("item")), Expr::Bound(name("id"))),
                                    "item",
                                    "target",
                                ),
                            ),
                            "target",
                            "count",
                        ),
                        field_of(
                            binary(
                                BinaryOp::Get,
                                Expr::Table(name("target")),
                                field_of(
                                    binary(BinaryOp::Get, Expr::Table(name("item")), Expr::Bound(name("id"))),
                                    "item",
                                    "target",
                                ),
                            ),
                            "target",
                            "count",
                        ),
                    )),
                },
            },
            runtime_holds: false,
            must_prove: false,
        },
        // --- Part B: Guarded `get` (runtime true -> SMT must still prove) ---
        Case {
            label: "guarded Map::get via if has(b)",
            form: RuleForm::CrossRecord {
                holds: Expr::If {
                    condition: Box::new(binary(BinaryOp::Contains, unary(UnaryOp::Keys, map_a_10()), text("b"))),
                    then: Box::new(binary(
                        BinaryOp::Equal,
                        binary(BinaryOp::Get, map_a_10(), text("b")),
                        int(10),
                    )),
                    otherwise: Box::new(Expr::Literal(Value::Bool(true))),
                },
            },
            runtime_holds: true,
            must_prove: true,
        },
        Case {
            label: "guarded Map::get via implies",
            form: RuleForm::CrossRecord {
                holds: binary(
                    BinaryOp::Implies,
                    binary(BinaryOp::Contains, unary(UnaryOp::Keys, map_a_10()), text("b")),
                    binary(BinaryOp::Equal, binary(BinaryOp::Get, map_a_10(), text("b")), int(10)),
                ),
            },
            runtime_holds: true,
            must_prove: true,
        },
        Case {
            label: "guarded Table::get inside forall id in item.keys()",
            form: RuleForm::CrossRecord {
                holds: Expr::Bind {
                    op: BindOp::ForAll,
                    over: Box::new(unary(UnaryOp::Keys, Expr::Table(name("item")))),
                    bound: name("id"),
                    body: Box::new(binary(
                        BinaryOp::GreaterOrEqual,
                        field_of(
                            binary(BinaryOp::Get, Expr::Table(name("item")), Expr::Bound(name("id"))),
                            "item",
                            "count",
                        ),
                        int(0),
                    )),
                },
            },
            runtime_holds: true,
            must_prove: true,
        },
        Case {
            label: "guarded Map::get inside forall k in this.bag.keys()",
            form: RuleForm::SingleRecord {
                record: name("item"),
                holds: Expr::Bind {
                    op: BindOp::ForAll,
                    over: Box::new(unary(UnaryOp::Keys, field_of(Expr::This, "item", "bag"))),
                    bound: name("k"),
                    body: Box::new(binary(
                        BinaryOp::GreaterOrEqual,
                        binary(
                            BinaryOp::Get,
                            field_of(Expr::This, "item", "bag"),
                            Expr::Bound(name("k")),
                        ),
                        int(0),
                    )),
                },
            },
            runtime_holds: true,
            must_prove: true,
        },
        Case {
            label: "guarded cross-table Table::get inside forall via implies",
            form: RuleForm::CrossRecord {
                holds: Expr::Bind {
                    op: BindOp::ForAll,
                    over: Box::new(unary(UnaryOp::Keys, Expr::Table(name("item")))),
                    bound: name("id"),
                    body: Box::new(binary(
                        BinaryOp::Implies,
                        binary(
                            BinaryOp::Contains,
                            unary(UnaryOp::Keys, Expr::Table(name("target"))),
                            field_of(
                                binary(BinaryOp::Get, Expr::Table(name("item")), Expr::Bound(name("id"))),
                                "item",
                                "target",
                            ),
                        ),
                        binary(
                            BinaryOp::Equal,
                            field_of(
                                binary(
                                    BinaryOp::Get,
                                    Expr::Table(name("target")),
                                    field_of(
                                        binary(BinaryOp::Get, Expr::Table(name("item")), Expr::Bound(name("id"))),
                                        "item",
                                        "target",
                                    ),
                                ),
                                "target",
                                "count",
                            ),
                            field_of(
                                binary(
                                    BinaryOp::Get,
                                    Expr::Table(name("target")),
                                    field_of(
                                        binary(BinaryOp::Get, Expr::Table(name("item")), Expr::Bound(name("id"))),
                                        "item",
                                        "target",
                                    ),
                                ),
                                "target",
                                "count",
                            ),
                        ),
                    )),
                },
            },
            runtime_holds: true,
            must_prove: true,
        },
    ]
}

fn check_case(z3: &str, case: &Case) -> Result<(), String> {
    let app = app_with_rule(base_records(), base_actions(), case.form.clone());
    let table = TransitionTable::new(app.clone());
    let tables = sample_tables();
    let now = Time(Int::from_i128(1_000));
    let principal = Principal::verified(CallerKind::Platform, OpaqueId::new("platform".to_owned()), None);
    let row = sample_item_row();
    let row_id = id_val("item", "i1");
    let (expr, this) = match &case.form {
        RuleForm::CrossRecord { holds } => (holds, None),
        RuleForm::SingleRecord { holds, .. } => (holds, Some((&row, &row_id))),
        _ => return Err(format!("{}: unexpected rule form", case.label)),
    };
    let runtime = rule_reads_true(&table, expr, &tables, this, &now, &principal);
    if runtime != case.runtime_holds {
        return Err(format!(
            "{}: runtime rule_reads_true returned {runtime}, expected {}",
            case.label, case.runtime_holds
        ));
    }

    let obligations = obligations_of(&app, Asking::OnePerRule);
    if obligations.is_empty() {
        return Err(format!("{}: obligations_of returned nothing", case.label));
    }
    let mut all_proved = true;
    for obligation in obligations {
        match obligation.questions {
            Ok(questions) => {
                if questions.is_empty() {
                    all_proved = false;
                    continue;
                }
                for question in questions {
                    let said = z3_says(z3, &question)?;
                    if said != "unsat" {
                        all_proved = false;
                    }
                    if case.must_prove && said != "unsat" {
                        return Err(format!(
                            "{}: guarded rule failed to prove (Z3 said {said}):\n{question}",
                            case.label
                        ));
                    }
                }
            }
            Err(why) => {
                all_proved = false;
                if case.must_prove {
                    return Err(format!("{}: guarded rule had no question: {why:?}", case.label));
                }
            }
        }
    }
    if !case.must_prove && all_proved {
        return Err(format!(
            "{}: FALSE PROOF — Z3 proved every obligation unsat even though runtime rule_reads_true is false",
            case.label
        ));
    }
    Ok(())
}

fn main() -> ExitCode {
    let Some(z3) = std::env::args().nth(1) else {
        eprintln!("usage: rule_get_guard <z3>");
        return ExitCode::from(2);
    };
    let all = cases();
    let mut failed = 0usize;
    for case in &all {
        if let Err(why) = check_case(&z3, case) {
            eprintln!("rule-get-guard: {why}");
            failed += 1;
        }
    }
    if failed > 0 {
        return ExitCode::from(1);
    }
    println!(
        "rule-get-guard: ok ({} cases: unguarded missing-key rules not proven, guarded rules proven)",
        all.len()
    );
    ExitCode::SUCCESS
}
