//! `checks/49-rules-on-every-move` (S-VERIFY-06): the one generator and the one step on fixture apps
//! that the one loader admits, with no mock.
//!
//! Every safety rule whose reads stay in one actor has one check, whose reads and whose expression are the
//! rule's own in the IR, as this program reads them for itself. For each such rule a move that breaks it
//! is refused under every cause, a kernel move's refusal keeping its cause and its typed reason for the
//! journal, and the same move short of breaking it is applied. So a generator or a step that reads another
//! field, reads the request, or reads the records before the move, fails here. The apps stand in for the
//! corpus until the skin and the corpus land.
//!
//! Each of those moves also goes through the kernel's actor machine, over rows behind its transaction, the one
//! thing this program stands in for, each by the path its cause takes on a node: a request through the seam, a
//! fire as its arming's timer, and an intent, a message, a module's answer and an effect's answer from the commit
//! that left it, stored in the log (`delivered.rs`). A request is answered with the rule's name and writes
//! nothing, and a kernel move commits a row holding its cause and its typed outcome, sends nothing of its own and
//! changes no record. Only a move that some commit of the actor's could have left reaches it: no commit of an
//! actor that holds nothing left it an intent or a call. A move that
//! commits lands exactly the records `step` returns for it, and moves in a row, from no record at all, read
//! what the ones before them landed, so a group's rule holds on the machine and not only in the step. A move
//! whose action is on a child, which a parent's intent may name, meets every rule of the child's group. And
//! a typed view, whatever row it is told, lands on no commit row, so a log's fold never reads one. A move on
//! another actor of the same app is applied, under every cause, though a group's rules read records it does
//! not hold: a rule runs on its own actor's moves and on no other's.
//!
//! The script builds this file against v2's crates and runs it.

#[path = "../one-authorizer/with_authorizer.rs"]
mod with_authorizer;
mod delivered;

use delivered::{FixtureLog, INSTRUCTIONS, MODULE, SENDER, deliver_follow_on, log_span};
use with_authorizer::with_authorizer;
use std::collections::{BTreeMap, BTreeSet};
use std::process::ExitCode;

use temper_check::loader_checks::{Ceilings, check_app};
use temper_ir::kinds::action::{Action, Effect, Require, Sources, Target};
use temper_ir::kinds::expr::{BinaryOp, BindOp, Expr};
use temper_ir::kinds::policy::Policy;
use temper_ir::kinds::principal::{CallerKind, Cause, Principal};
use temper_ir::kinds::record::{Field, Record};
use temper_ir::kinds::rule::{HelperFact, ProofStep, Rule, RuleForm};
use temper_ir::kinds::{App, Sentence};
use temper_ir::limits::{Caps, Count, Milliseconds};
use temper_ir::schema::{InputKey, InputSchema, InputSource, ServerValues};
use temper_ir::values::{Int, Name, OpaqueId, Time, Type, Value};
use temper_ir::views::{Shown, View, ViewWriter};
use temper_kernel::caller::CauseStanding;
use temper_kernel::commit::{
    CommitCause, CommitKey, CommitRecord, MoveMachine, MoveReply, MoveRequest, RefusedFor, Serving, WrittenRecord,
    checkpoint_of, fire_key,
};
use temper_kernel::effects::{AttemptEnd, EffectEntry, EffectOutcome, WAKE_TIMER};
use temper_kernel::journal::JournalWriter;
use temper_kernel::log::{LOG_PREFIX, log_key};
use temper_kernel::module_call::{ModuleEnded, ModuleEntry};
use temper_kernel::chain::chain_head;
use temper_kernel::commit::dedup_bucket_entries;
use temper_kernel::dedup::{DedupEntry, bucket_of};
use temper_kernel::read_models::{DEDUP_BUCKET_PREFIX, checkpoint_key, dedup_bucket_key};
use temper_kernel::{ActorMachine, DueTimer, MachineError, Row, Txn};
use temper_step::interpret::Refusal;
use temper_step::rule_checks::Reads;
use temper_step::value_side::StepError;
use temper_step::{ActorRecords, Move, Moved, Planned, StepOutcome, TransitionTable, step};

const EVERY_CAUSE: [Cause; 6] = [
    Cause::Request,
    Cause::TimerFire,
    Cause::IntentDelivery,
    Cause::Message,
    Cause::ModuleAnswer,
    Cause::EffectAnswer,
];
const NOW: i128 = 5_000;
const EARLIER: i128 = 1_000;
/// The action named on the commit row that holds a fixture's records.
const SEEDED_BY: &str = "SeedRecords";
/// The id of `acct`'s child named `first`: the count of its parent's id, the parent's id, then its part.
const FIRST_ENTRY: &str = "acct.first";
/// The key a fixture's moves come with.
const A_KEY: &str = "a fixture's key";
/// The key of a move that keeps a rule, after the same move broke it.
const KEPT_KEY: &str = "a fixture's other key";
/// The bundle a fixture's moves run under.
const BUNDLE: &str = "a fixture's bundle";
/// The position of the control actor's log a fixture's moves run under.
const CONTROL_POSITION: u64 = 3;
/// The timer a fixture's fire comes from.
const FIRE: &str = "fire";

// ---- writing an app ----

fn name(text: &str) -> Name {
    Name::parse(text).expect("a fixture's name is a name")
}

fn int(value: i128) -> Value {
    Value::Int(Int::from_i128(value))
}

fn number(value: i128) -> Expr {
    Expr::Literal(int(value))
}

fn binary(op: BinaryOp, one: Expr, two: Expr) -> Expr {
    Expr::Binary(op, Box::new(one), Box::new(two))
}

fn field_of(of: Expr, record: &str, field: &str) -> Expr {
    Expr::Field {
        of: Box::new(of),
        record: name(record),
        field: name(field),
    }
}

fn this(record: &str, field: &str) -> Expr {
    field_of(Expr::This, record, field)
}

fn input(key: &str) -> Expr {
    Expr::Input(name(key))
}

fn plain_field(field: &str, ty: Type, initial: Option<Value>) -> Field {
    Field {
        name: name(field),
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

fn status_type(statuses: &[&str]) -> Type {
    Type::Sum(statuses.iter().map(|status| (name(status), None)).collect())
}

fn status_value(status: &str) -> Value {
    Value::Sum {
        variant: name(status),
        payload: None,
    }
}

fn record(record: &str, parent: Option<&str>, statuses: &[&str], fields: Vec<Field>) -> Record {
    let [first, ..] = statuses else {
        panic!("a fixture's record has a status");
    };
    let mut all = vec![plain_field("status", status_type(statuses), Some(status_value(first)))];
    all.extend(fields);
    Record {
        name: name(record),
        fields: all,
        status: name("status"),
        superstates: Vec::new(),
        alternate_ids: Vec::new(),
        parent: parent.map(name),
        status_sentences: Default::default(),
    }
}

fn action(
    action: &str,
    record: &str,
    sources: Sources,
    keys: &[(&str, Type)],
    guard: Vec<Require>,
    effects: Vec<Effect>,
) -> Action {
    Action {
        name: name(action),
        record: name(record),
        sources,
        input: InputSchema {
            keys: keys
                .iter()
                .map(|(key, ty)| InputKey {
                    name: name(key),
                    ty: ty.clone(),
                    source: InputSource::Caller,
                })
                .collect(),
        },
        guard,
        effects,
        follow_ons: Vec::new(),
        published: false,
        sentence: None,
    }
}

fn from(status: &str) -> Sources {
    Sources::Statuses(vec![name(status)])
}

fn set(field: &str, value: Expr) -> Effect {
    Effect::Set {
        on: Target::This,
        field: name(field),
        value,
    }
}

fn spawn_entry(part: &str, amount: &str) -> Effect {
    Effect::Spawn {
        record: name("Entry"),
        id: binary(BinaryOp::ChildId, Expr::This, input(part)),
        fields: [(name("amount"), input(amount))].into(),
    }
}

fn rule(rule: &str, form: RuleForm) -> Rule {
    Rule {
        name: name(rule),
        sentence: Sentence(format!("the sentence of {rule}").into()),
        form,
        helper_facts: Vec::new(),
        proof_steps: Vec::new(),
        leads_to_outline: Vec::new(),
    }
}

fn app(records: Vec<Record>, actions: Vec<Action>, rules: Vec<Rule>) -> App {
    App {
        records,
        actions,
        rules,
        timers: Vec::new(),
        imports: Vec::new(),
        integrations: Vec::new(),
        module_contracts: Vec::new(),
        converters: Vec::new(),
        policy: Policy::default(),
        limits: Vec::new(),
    }
}

/// What every id of a table, bound as `id`, holds of this expression.
fn for_each_id(table: Expr, bound: &str, body: Expr) -> Expr {
    Expr::Bind {
        op: BindOp::ForAll,
        over: Box::new(Expr::Unary(temper_ir::kinds::expr::UnaryOp::Keys, Box::new(table))),
        bound: name(bound),
        body: Box::new(body),
    }
}

fn get(table: Expr, id: &str) -> Expr {
    binary(BinaryOp::Get, table, Expr::Bound(name(id)))
}

/// A rule as an agent's proof leaves it, with a helper fact and a proof step, which change nothing about
/// its check on a move.
fn held_below_a_thousand() -> Rule {
    let holds = binary(BinaryOp::Less, this("Account", "held"), number(1_000));
    let mut proven = rule(
        "held_below_a_thousand",
        RuleForm::SingleRecord {
            record: name("Account"),
            holds: holds.clone(),
        },
    );
    proven.helper_facts = vec![HelperFact {
        name: name("held_stays_small"),
        holds: holds.clone(),
    }];
    proven.proof_steps = vec![ProofStep {
        claim: holds,
        cites: vec![name("held_stays_small")],
    }];
    proven
}

/// An account and the entries it owns are one actor, a ledger another. Each rule has a field of its own,
/// beside a field that would pass, so that reading the wrong one shows.
fn accounts() -> App {
    let ledger_cover = for_each_id(
        Expr::Table(name("Account")),
        "a",
        for_each_id(
            Expr::Table(name("Ledger")),
            "l",
            binary(
                BinaryOp::LessOrEqual,
                field_of(get(Expr::Table(name("Account")), "a"), "Account", "balance"),
                field_of(get(Expr::Table(name("Ledger")), "l"), "Ledger", "total"),
            ),
        ),
    );
    let entries_total = Expr::Fold {
        over: Box::new(Expr::Unary(
            temper_ir::kinds::expr::UnaryOp::Keys,
            Box::new(Expr::Table(name("Entry"))),
        )),
        start: Box::new(number(0)),
        total: name("so_far"),
        bound: name("e"),
        body: Box::new(binary(
            BinaryOp::Add,
            Expr::Bound(name("so_far")),
            field_of(get(Expr::Table(name("Entry")), "e"), "Entry", "amount"),
        )),
    };
    app(
        vec![
            record(
                "Account",
                None,
                &["Open", "Closed"],
                vec![
                    plain_field("balance", Type::Int, Some(int(0))),
                    plain_field("limit", Type::Int, Some(int(100))),
                    plain_field("held", Type::Int, Some(int(0))),
                ],
            ),
            record(
                "Entry",
                Some("Account"),
                &["Held"],
                vec![plain_field("amount", Type::Int, None)],
            ),
            record(
                "Ledger",
                None,
                &["Live"],
                vec![plain_field("total", Type::Int, Some(int(0)))],
            ),
        ],
        vec![
            action(
                "Open",
                "Account",
                Sources::Absent,
                &[("limit", Type::Int)],
                Vec::new(),
                vec![set("limit", input("limit"))],
            ),
            action(
                "Deposit",
                "Account",
                from("Open"),
                &[("amount", Type::Int)],
                Vec::new(),
                vec![set(
                    "balance",
                    binary(BinaryOp::Add, this("Account", "balance"), input("amount")),
                )],
            ),
            action(
                "CappedDeposit",
                "Account",
                from("Open"),
                &[("amount", Type::Int)],
                Vec::new(),
                vec![set(
                    "balance",
                    binary(
                        BinaryOp::Add,
                        this("Account", "balance"),
                        Expr::If {
                            condition: Box::new(binary(BinaryOp::Greater, input("amount"), number(10))),
                            then: Box::new(number(10)),
                            otherwise: Box::new(input("amount")),
                        },
                    ),
                )],
            ),
            action(
                "SetLimit",
                "Account",
                from("Open"),
                &[("limit", Type::Int)],
                Vec::new(),
                vec![set("limit", input("limit"))],
            ),
            action(
                "Hold",
                "Account",
                from("Open"),
                &[("held", Type::Int)],
                vec![Require {
                    condition: binary(BinaryOp::NotEqual, input("held"), number(77)),
                    sentence: Sentence("never hold 77".to_string().into()),
                }],
                vec![set("held", input("held"))],
            ),
            action(
                "AddEntry",
                "Account",
                from("Open"),
                &[("part", Type::Text), ("amount", Type::Int)],
                Vec::new(),
                vec![spawn_entry("part", "amount")],
            ),
            action(
                "AddTwoEntries",
                "Account",
                from("Open"),
                &[
                    ("part", Type::Text),
                    ("amount", Type::Int),
                    ("other_part", Type::Text),
                    ("other_amount", Type::Int),
                ],
                Vec::new(),
                vec![spawn_entry("part", "amount"), spawn_entry("other_part", "other_amount")],
            ),
            action(
                "ChangeEntry",
                "Account",
                from("Open"),
                &[("part", Type::Text), ("amount", Type::Int)],
                Vec::new(),
                vec![Effect::Set {
                    on: Target::Child {
                        record: name("Entry"),
                        id: binary(BinaryOp::ChildId, Expr::This, input("part")),
                    },
                    field: name("amount"),
                    value: input("amount"),
                }],
            ),
            // A move on the child itself, as a parent's intent may name it.
            action(
                "ResizeEntry",
                "Entry",
                from("Held"),
                &[("amount", Type::Int)],
                Vec::new(),
                vec![set("amount", input("amount"))],
            ),
            // A move on another actor, which holds none of the records the group's rules read.
            action(
                "SetTotal",
                "Ledger",
                from("Live"),
                &[("total", Type::Int)],
                Vec::new(),
                vec![set("total", input("total"))],
            ),
        ],
        vec![
            rule(
                "balance_within_limit",
                RuleForm::SingleRecord {
                    record: name("Account"),
                    holds: binary(
                        BinaryOp::LessOrEqual,
                        this("Account", "balance"),
                        this("Account", "limit"),
                    ),
                },
            ),
            rule(
                "held_not_negative",
                RuleForm::SingleRecord {
                    record: name("Account"),
                    holds: binary(BinaryOp::GreaterOrEqual, this("Account", "held"), number(0)),
                },
            ),
            held_below_a_thousand(),
            rule(
                "entry_amount_positive",
                RuleForm::SingleRecord {
                    record: name("Entry"),
                    holds: binary(BinaryOp::Greater, this("Entry", "amount"), number(0)),
                },
            ),
            rule(
                "entries_within_limit",
                RuleForm::CrossRecord {
                    holds: for_each_id(
                        Expr::Table(name("Account")),
                        "a",
                        binary(
                            BinaryOp::LessOrEqual,
                            entries_total,
                            field_of(get(Expr::Table(name("Account")), "a"), "Account", "limit"),
                        ),
                    ),
                },
            ),
            rule(
                "balance_grows_by_at_most_fifty",
                RuleForm::Step {
                    record: name("Account"),
                    holds: for_each_id(
                        Expr::Table(name("Account")),
                        "a",
                        binary(
                            BinaryOp::LessOrEqual,
                            field_of(get(Expr::NextTable(name("Account")), "a"), "Account", "balance"),
                            binary(
                                BinaryOp::Add,
                                field_of(get(Expr::Table(name("Account")), "a"), "Account", "balance"),
                                number(50),
                            ),
                        ),
                    ),
                },
            ),
            rule(
                "entry_shrinks_by_at_most_fifty",
                RuleForm::Step {
                    record: name("Entry"),
                    holds: for_each_id(
                        Expr::Table(name("Entry")),
                        "e",
                        binary(
                            BinaryOp::GreaterOrEqual,
                            field_of(get(Expr::NextTable(name("Entry")), "e"), "Entry", "amount"),
                            binary(
                                BinaryOp::Subtract,
                                field_of(get(Expr::Table(name("Entry")), "e"), "Entry", "amount"),
                                number(50),
                            ),
                        ),
                    ),
                },
            ),
            rule(
                "total_not_negative",
                RuleForm::SingleRecord {
                    record: name("Ledger"),
                    holds: binary(BinaryOp::GreaterOrEqual, this("Ledger", "total"), number(0)),
                },
            ),
            rule("ledger_covers_accounts", RuleForm::CrossRecord { holds: ledger_cover }),
            rule(
                "balance_is_eventually_zero",
                RuleForm::Liveness {
                    when: binary(BinaryOp::Equal, number(1), number(1)),
                    leads_to: binary(BinaryOp::Equal, number(1), number(1)),
                },
            ),
        ],
    )
}

/// A rule false only far past what admission's search reaches, and over a square, which no linear
/// reasoning proves. So it would be admitted as runtime-enforced, and the check is all that holds it.
fn far_past_the_bounds() -> App {
    app(
        vec![record(
            "Far",
            None,
            &["Live"],
            vec![plain_field("value", Type::Int, Some(int(0)))],
        )],
        vec![action(
            "SetValue",
            "Far",
            from("Live"),
            &[("value", Type::Int)],
            Vec::new(),
            vec![set("value", input("value"))],
        )],
        vec![rule(
            "square_is_not_the_bad_one",
            RuleForm::SingleRecord {
                record: name("Far"),
                holds: binary(
                    BinaryOp::NotEqual,
                    binary(BinaryOp::Multiply, this("Far", "value"), this("Far", "value")),
                    number(FAR_VALUE * FAR_VALUE),
                ),
            },
        )],
    )
}

const FAR_VALUE: i128 = 3_000_000_019;

/// A rule on fields of its own names, and one that can't be read on some records.
fn another_shape() -> App {
    app(
        vec![record(
            "Thing",
            None,
            &["Here"],
            vec![
                plain_field("size", Type::Int, Some(int(1))),
                plain_field("per", Type::Int, Some(int(1))),
            ],
        )],
        vec![action(
            "Resize",
            "Thing",
            from("Here"),
            &[("size", Type::Int), ("per", Type::Int)],
            Vec::new(),
            vec![set("size", input("size")), set("per", input("per"))],
        )],
        vec![
            rule(
                "size_is_small",
                RuleForm::SingleRecord {
                    record: name("Thing"),
                    holds: binary(BinaryOp::Less, this("Thing", "size"), number(10)),
                },
            ),
            rule(
                "share_is_whole",
                RuleForm::SingleRecord {
                    record: name("Thing"),
                    holds: binary(
                        BinaryOp::Equal,
                        binary(BinaryOp::Remainder, this("Thing", "size"), this("Thing", "per")),
                        number(0),
                    ),
                },
            ),
        ],
    )
}

// ---- running a move ----

fn someone() -> Principal {
    Principal::verified(CallerKind::Person, OpaqueId::new("someone".to_string()), None)
}

/// The record type that declares the action of this name. These fixtures loaded when an action was named by its name
/// alone, so one type declares each name.
fn type_declaring<'a>(table: &'a TransitionTable, action: &str) -> &'a Name {
    let declared = table.app().actions.iter().find(|one| one.name.as_str() == action);
    &declared.expect("a fixture's action is declared").record
}

fn the_move(table: &TransitionTable, action: &str, record: &str, keys: &[(&str, Value)], cause: Cause) -> Move {
    let principal = someone();
    let action = table.app().action(type_declaring(table, action), &name(action)).expect("a fixture's action is declared");
    let request: Vec<(String, Value)> = keys.iter().map(|(key, value)| (key.to_string(), value.clone())).collect();
    let server = ServerValues {
        principal: principal.clone(),
        commit_time: Time(Int::from_i128(NOW)),
        stored_bytes: None,
    };
    Move {
        set: action.record.clone(),
        action: action.name.clone(),
        record: OpaqueId::new(record.to_string()),
        input: action.input.check_request(&request, &server).expect("a fixture's request fits"),
        now: Time(Int::from_i128(NOW)),
        principal,
        cause,
    }
}

fn stored(status: &str, fields: &[(&str, i128)]) -> BTreeMap<Name, Value> {
    let mut made: BTreeMap<Name, Value> = fields.iter().map(|(field, value)| (name(field), int(*value))).collect();
    made.insert(name("status"), status_value(status));
    made.insert(name("created"), Value::Time(Time(Int::from_i128(EARLIER))));
    made.insert(name("updated"), Value::Time(Time(Int::from_i128(EARLIER))));
    made
}

fn account_id() -> OpaqueId {
    OpaqueId::new("acct".to_string())
}

/// What an actor holds, by type and id, a later record over an earlier one of the same id.
type Held = Vec<(Name, OpaqueId, BTreeMap<Name, Value>)>;

fn records_of(held: &Held) -> ActorRecords {
    held.iter().fold(ActorRecords::new(), |records, (record, id, fields)| {
        records.with_stored(record, id, fields.clone())
    })
}

/// An open account with room to move, as the store would give it.
fn an_account() -> Held {
    vec![(
        name("Account"),
        account_id(),
        stored("Open", &[("balance", 10), ("limit", 100), ("held", 0)]),
    )]
}

/// What the actor holds after a move that must be applied.
fn applied(table: &TransitionTable, actor: &ActorRecords, one: &Move, broken: &mut Vec<String>) -> ActorRecords {
    match step(table, actor, one) {
        StepOutcome::Applied(moved) => moved.next_records().clone(),
        StepOutcome::Refused(refused) => {
            broken.push(format!("{} was refused and is no breach: {:?}", one.action.as_str(), refused.refusal));
            actor.clone()
        }
    }
}

/// One move that must break one rule, under every cause, and the same with a value short of it.
struct Breach {
    rule: &'static str,
    actor: fn() -> Held,
    action: &'static str,
    record: &'static str,
    breaks: Vec<(&'static str, Value)>,
    keeps: Vec<(&'static str, Value)>,
}

fn run_breach(table: &TransitionTable, breach: &Breach, broken: &mut Vec<String>) {
    let actor = records_of(&(breach.actor)());
    if let Err(why) = breach_on_the_machine(table, breach, broken) {
        broken.push(format!("{} on the machine could not run: {why:?}", breach.action));
    }
    for cause in EVERY_CAUSE {
        let one = the_move(table, breach.action, breach.record, &breach.breaks, cause);
        match step(table, &actor, &one) {
            StepOutcome::Refused(refused) => {
                let wanted = Refusal::RuleBroken {
                    rule: name(breach.rule),
                    sentence: Sentence(format!("the sentence of {}", breach.rule).into()),
                };
                if refused.refusal != wanted {
                    broken.push(format!(
                        "{} under {cause:?} must break {}, and was refused for {:?}",
                        breach.action, breach.rule, refused.refusal
                    ));
                }
                if refused.cause != cause || refused.is_kernel_move() != (cause != Cause::Request) {
                    broken.push(format!(
                        "{}'s refusal under {cause:?} lost what the journal needs: its cause",
                        breach.action
                    ));
                }
            }
            StepOutcome::Applied(_) => broken.push(format!(
                "{} under {cause:?} breaks {} and was applied",
                breach.action, breach.rule
            )),
        }
        let one = the_move(table, breach.action, breach.record, &breach.keeps, cause);
        if let StepOutcome::Refused(refused) = step(table, &actor, &one) {
            broken.push(format!(
                "{} under {cause:?} keeps {} and was refused: {:?}",
                breach.action, breach.rule, refused.refusal
            ));
        }
    }
}

// ---- the same moves on the machine ----

/// One actor's rows, and what left with them, behind the transaction: all a machine sees of the world.
#[derive(Clone, Default, PartialEq)]
struct Rows {
    rows: BTreeMap<Vec<u8>, Vec<u8>>,
    /// Whom each send went to, in order.
    sent: Vec<String>,
    /// Each timer set or cancelled, by name, in order.
    timers: Vec<String>,
    /// The commit rows a checkpoint took out of the log (S-LOG-10), so the fixture still names the records its
    /// earlier moves wrote.
    taken: BTreeMap<Vec<u8>, Vec<u8>>,
}

impl Txn for Rows {
    fn in_files(&self) -> Result<temper_kernel::InFiles, temper_kernel::MachineError> {
        Ok(temper_kernel::InFiles::AT_ONCE)
    }

    fn now(&self) -> u64 {
        u64::try_from(NOW).unwrap_or_default()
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
        if let Some(row) = self.rows.remove(key).filter(|_| key.starts_with(LOG_PREFIX)) {
            self.taken.insert(key.to_vec(), row);
        }
        Ok(())
    }

    fn list(&mut self, prefix: &[u8], start: &[u8], most: usize) -> Result<Vec<Row>, MachineError> {
        let under = self.rows.iter().filter(|(key, _)| key.starts_with(prefix) && key.as_slice() >= start);
        Ok(under.take(most).map(|(key, value)| (key.clone(), value.clone())).collect())
    }

    fn send(&mut self, to: &str, _id: u64, _body: Vec<u8>) -> Result<(), MachineError> {
        self.sent.push(to.to_string());
        Ok(())
    }

    fn set_timer(&mut self, name: &str, _deadline_ms: u64, _payload: &[u8], _retries: u32) -> Result<(), MachineError> {
        self.timers.push(name.to_string());
        Ok(())
    }

    fn cancel_timer(&mut self, name: &str) -> Result<(), MachineError> {
        self.timers.push(name.to_string());
        Ok(())
    }
}

impl FixtureLog for Rows {
    fn next_position(&self) -> u64 {
        log_span(&self.rows).1
    }

    fn first_position(&self) -> u64 {
        log_span(&self.rows).0
    }

    fn store(&mut self, commit: &CommitRecord) -> Result<(), MachineError> {
        self.rows.insert(log_key(commit.position), commit.to_row()?);
        Ok(())
    }

    fn commit_at(&self, position: u64) -> Result<CommitRecord, MachineError> {
        commit_at(self, position)
    }

    fn history(&self) -> Result<Vec<CommitRecord>, MachineError> {
        let logged = self.taken.iter().chain(&self.rows).filter(|(key, _)| key.starts_with(LOG_PREFIX));
        let mut commits = logged.map(|(_, row)| CommitRecord::from_row(row)).collect::<Result<Vec<_>, _>>()?;
        commits.sort_by_key(|commit| commit.position);
        Ok(commits)
    }
}

/// An actor's rows holding these records, one commit at the log's first position, which the machine folds
/// for itself. An actor that holds nothing has no row.
fn rows_holding(held: &Held) -> Result<Rows, MachineError> {
    let mut rows = Rows::default();
    if held.is_empty() {
        return Ok(rows);
    }
    let written = held.iter().map(|(record, id, fields)| WrittenRecord {
        record: record.clone(),
        id: id.clone(),
        fields: fields.clone(),
    });
    let seed = CommitRecord {
        position: 0,
        action: name(SEEDED_BY),
        cause: CommitCause::Move(Cause::Request),
        principal: someone(),
        commit_time: Time(Int::from_i128(EARLIER)),
        written: written.collect(),
        key: CommitKey::Caller(SEEDED_BY.to_string()),
        params_digest: Vec::new(),
        bundle: BUNDLE.to_string(),
        control_position: CONTROL_POSITION,
        platform_positions: Vec::new(),
        follow_ons: Vec::new(),
        follow_on_keys: Vec::new(),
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
    rows.store(&seed)?;
    Ok(rows)
}

fn request_of(table: &TransitionTable, breach: &Breach, keys: &[(&str, Value)], key: &str) -> MoveRequest {
    MoveRequest {
        set: type_declaring(table, breach.action).clone(),
        action: name(breach.action),
        record: OpaqueId::new(breach.record.to_string()),
        input: keys.iter().map(|(key, value)| (key.to_string(), value.clone())).collect(),
        principal: someone(),
        key: key.to_string(),
        trace_context: Vec::new(),
        platform_positions: Vec::new(),
        stored_bytes: None,
        only_roles: None,
        standing: CauseStanding::MayChangeApps,
        asked: None,
    }
}

fn serving() -> Serving {
    Serving {
        bundle: BUNDLE.to_string(),
        control_position: CONTROL_POSITION,
    }
}

/// What a fire needs in the log before it can reach the machine: its arming, in a commit at the log's next position
/// that writes nothing, due by now, since a delivery with no arming fires nothing. A fire commits under the key its
/// arming stored, here the one every other cause's move comes with. Comes back with that commit's position.
fn arm_a_fire(rows: &mut Rows) -> Result<u64, MachineError> {
    let position = rows.next_position();
    let due = Time(Int::from_i128(NOW));
    let arming = CommitRecord {
        position,
        action: name(SEEDED_BY),
        cause: CommitCause::Move(Cause::Request),
        principal: someone(),
        commit_time: due.clone(),
        written: Vec::new(),
        key: CommitKey::Caller(format!("{SEEDED_BY} {position}")),
        params_digest: Vec::new(),
        bundle: BUNDLE.to_string(),
        control_position: CONTROL_POSITION,
        platform_positions: Vec::new(),
        follow_ons: vec![Planned::ArmTimer {
            timer: name(FIRE),
            at: Value::Time(due.clone()),
            input: BTreeMap::new(),
        }],
        follow_on_keys: vec![CommitKey::Kernel(A_KEY.as_bytes().to_vec())],
        next_due: Some(due),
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
    rows.store(&arming)?;
    Ok(position)
}

/// The machines a fixture's moves run on: the actor's own, and another of the same app, whose actor sends it messages.
struct Machines {
    own: MoveMachine,
    sender: MoveMachine,
}

fn machines(table: &TransitionTable) -> Machines {
    Machines {
        own: with_authorizer(table.clone(), serving()),
        sender: with_authorizer(table.clone(), serving()),
    }
}

/// Can a move under this cause reach an actor that holds these? Any can reach one that holds a record. One that holds
/// nothing has committed no move, so nothing of its own left it an intent, a module call or an outside effect.
fn reaches(cause: Cause, held: &Held) -> bool {
    !held.is_empty() || matches!(cause, Cause::Request | Cause::TimerFire | Cause::Message)
}

/// One move as its cause reaches the machine, and the position its commit fills, or would have: a request through the
/// seam, a timer's fire as the timer the commit before it armed (`arm_a_fire`), and any other cause from the commit that
/// left it, by the machine's own path for that cause (`deliver_follow_on`).
fn deliver(
    machines: &mut Machines,
    table: &TransitionTable,
    request: &MoveRequest,
    cause: Cause,
    rows: &mut Rows,
) -> Result<(MoveReply, u64), MachineError> {
    match cause {
        Cause::Request => {
            let position = rows.next_position();
            let reply = MoveReply::from_bytes(&machines.own.handle(&request.to_bytes()?, rows)?)?;
            Ok((reply, position))
        }
        Cause::TimerFire => {
            let armed_at = arm_a_fire(rows)?;
            let fire = MoveRequest {
                key: fire_key(armed_at, &name(FIRE)),
                ..request.clone()
            };
            let timer = DueTimer {
                name: FIRE.to_string(),
                deadline_ms: 0,
                attempt: 0,
                payload: fire.to_bytes()?,
            };
            machines.own.on_timer(&timer, rows)?;
            // A timer has nobody to answer, so what became of it is in its row.
            let position = rows.next_position().saturating_sub(1);
            let commit = commit_at(rows, position)?;
            let reply = commit.refused.map_or(MoveReply::Applied { position }, |reason| MoveReply::Refused { reason });
            Ok((reply, position))
        }
        Cause::IntentDelivery | Cause::Message | Cause::ModuleAnswer | Cause::EffectAnswer => deliver_follow_on(
            (&mut machines.own, &mut machines.sender),
            (table.app(), &serving()),
            request,
            cause,
            rows,
        ),
    }
}

/// The keys of the actor's dedup bucket rows, if each is what the log's commits give (a Forum post): only a
/// checkpoint writes buckets, so there is one when there is any bucket; each reads as a bucket's row holding at least
/// one entry, and each entry falls in that bucket and is the entry and chain head of a commit `through` the
/// checkpoint. None when one is not.
fn buckets_from_the_log(
    rows: &Rows,
    through: &[CommitRecord],
    has_checkpoint: bool,
) -> Result<Option<Vec<Vec<u8>>>, MachineError> {
    let mut keys = Vec::new();
    for (key, row) in rows.rows.iter().filter(|(key, _)| key.starts_with(DEDUP_BUCKET_PREFIX)) {
        let entries = dedup_bucket_entries(row)?;
        if !has_checkpoint || entries.is_empty() {
            return Ok(None);
        }
        for (entry, head) in entries {
            let Some(commit) = through.iter().find(|commit| commit.position == entry.position) else {
                return Ok(None);
            };
            let its_head = chain_head(&commit.previous_hash, &commit.to_row()?);
            if dedup_bucket_key(bucket_of(&entry.key, Caps::Production)?) != *key || DedupEntry::of(commit)? != entry || its_head != head {
                return Ok(None);
            }
        }
        keys.push(key.clone());
    }
    Ok(Some(keys))
}

fn commit_at(rows: &Rows, position: u64) -> Result<CommitRecord, MachineError> {
    let row = rows.rows.get(&log_key(position));
    CommitRecord::from_row(row.ok_or_else(|| MachineError(format!("no commit at {position}")))?)
}

/// What the step says a move leaves: each record it wrote, as its next records hold it.
fn written_by(moved: &Moved) -> Vec<WrittenRecord> {
    let written = moved.written().iter().filter_map(|(record, written)| {
        let Value::Id { id, .. } = written else {
            return None;
        };
        Some(WrittenRecord {
            record: record.clone(),
            id: id.clone(),
            fields: moved.next_records().record(record, id)?.clone(),
        })
    });
    written.collect()
}

fn broke(rule: &str) -> RefusedFor {
    RefusedFor::RuleBroken {
        rule: name(rule),
        sentence: Sentence(format!("the sentence of {rule}").into()),
    }
}

/// The breach through the kernel machine, where it must break its rule.
fn breach_on_the_machine(table: &TransitionTable, breach: &Breach, broken: &mut Vec<String>) -> Result<(), MachineError> {
    refused_on_the_machine(table, breach, &broke(breach.rule), broken)
}

/// The row a refused kernel move under this cause journals at this position: its cause and why, the key and the cause
/// its delivery carried, what it journals of the call it answers, and nothing written, left or asked. The chain head it
/// names is the log's, and an answer's key is the one the kernel makes of its call's, both read from the row.
fn refusal_row(cause: Cause, at: u64, request: &MoveRequest, wanted: &RefusedFor, journaled: &CommitRecord) -> CommitRecord {
    let caused_by = match cause {
        Cause::TimerFire | Cause::IntentDelivery | Cause::ModuleAnswer => at.checked_sub(1),
        // The commit that asked it, before the one that journaled its attempt's start.
        Cause::EffectAnswer => at.checked_sub(2),
        Cause::Request | Cause::Message => None,
    };
    let key = match cause {
        Cause::ModuleAnswer | Cause::EffectAnswer => journaled.key.clone(),
        Cause::Request | Cause::TimerFire | Cause::IntentDelivery | Cause::Message => {
            CommitKey::Kernel(request.key.clone().into_bytes())
        }
    };
    let answer: BTreeMap<Name, Value> = request.input.iter().map(|(key, value)| (name(key), value.clone())).collect();
    let module_journal = (cause == Cause::ModuleAnswer).then(|| ModuleEntry {
        key: request.key.clone(),
        module: name(MODULE),
        ended: ModuleEnded::Answered(Some(Value::Record(answer.into()))),
        instructions: Count(INSTRUCTIONS),
    });
    let effect_journal = if cause == Cause::EffectAnswer {
        vec![
            EffectEntry::Ended {
                key: request.key.clone(),
                attempt: 1,
                end: AttemptEnd::Answered,
                retry_at: None,
            },
            EffectEntry::Outcome {
                key: request.key.clone(),
                outcome: EffectOutcome::Answered,
            },
        ]
    } else {
        Vec::new()
    };
    CommitRecord {
        position: at,
        action: request.action.clone(),
        cause: CommitCause::Move(cause),
        principal: someone(),
        commit_time: Time(Int::from_i128(NOW)),
        written: Vec::new(),
        key,
        params_digest: Vec::new(),
        bundle: BUNDLE.to_string(),
        control_position: CONTROL_POSITION,
        platform_positions: Vec::new(),
        follow_ons: Vec::new(),
        follow_on_keys: Vec::new(),
        next_due: None,
        trace_context: Vec::new(),
        refused: Some(wanted.clone()),
        fired: (cause == Cause::TimerFire).then(|| name(FIRE)),
        caused_by,
        message_outcome: None,
        claims: Vec::new(),
        asked_effects: Vec::new(),
        effect_journal,
        previous_hash: journaled.previous_hash.clone(),
        asked_modules: Vec::new(),
        module_journal: module_journal.into_iter().collect(),
        egress_journal: Vec::new(),
        // A journaled move names the record it moved, so that a timer it arms is that record's (S-WORK-01).
        moved: Some((request.set.clone(), request.record.clone())),
        standing: CauseStanding::MayChangeApps,
    }
}

/// A request hears why through its reply's bytes and writes nothing, a kernel move under every cause that can reach
/// the actor journals its cause and its typed outcome, sends nothing but a message's answer and changes no record,
/// and the move short of it commits, after such a refusal too, with exactly the records `step` returns for it.
fn refused_on_the_machine(
    table: &TransitionTable,
    breach: &Breach,
    wanted: &RefusedFor,
    broken: &mut Vec<String>,
) -> Result<(), MachineError> {
    let held = records_of(&(breach.actor)());
    let before = rows_holding(&(breach.actor)())?;
    let breaking = request_of(table, breach, &breach.breaks, A_KEY);
    // A key of its own: a receiver answers a message whose key it holds from that key's entry, as a repeat.
    let keeping = request_of(table, breach, &breach.keeps, KEPT_KEY);
    let mut machines = machines(table);
    let refused = MoveReply::Refused { reason: wanted.clone() };
    let action = breach.action;
    let rule = breach.rule;
    for cause in EVERY_CAUSE.into_iter().filter(|cause| reaches(*cause, &(breach.actor)())) {
        let mut rows = before.clone();
        let (reply, at) = deliver(&mut machines, table, &breaking, cause, &mut rows)?;
        if reply != refused {
            broken.push(format!("{action} under {cause:?} must break {rule} on the machine, and answered {reply:?}"));
        }
        if cause == Cause::Request {
            if rows != before {
                broken.push(format!("{action}'s refused request wrote something"));
            }
        } else {
            let journaled = commit_at(&rows, at)?;
            let wanted_row = refusal_row(cause, at, &breaking, wanted, &journaled);
            if journaled != wanted_row {
                broken.push(format!("{action}'s refused move under {cause:?} journaled {journaled:?}"));
            }
            // A receiver answers the message's sender, and an effect's attempt keeps the actor's one wake-up.
            let answered: Vec<String> = (cause == Cause::Message).then(|| SENDER.to_string()).into_iter().collect();
            let only_kernel_timers = rows.timers.iter().all(|timer| timer == WAKE_TIMER);
            // Its rows are the log's commits through its own and the checkpoint the log starts at, which a log past 0
            // has, its own move's included when one fell due: the fold of the log through it and nothing else (S-LOG-10).
            let first = rows.first_position();
            let checkpoint = checkpoint_key(first);
            let history = rows.history()?;
            let through: Vec<CommitRecord> = history.into_iter().filter(|commit| commit.position <= first).collect();
            let folded = match rows.rows.get(&checkpoint) {
                Some(row) => *row == checkpoint_of(table.app(), &through)?,
                None => first == 0,
            };
            let buckets = buckets_from_the_log(&rows, &through, rows.rows.contains_key(&checkpoint))?;
            let kept = (first..=at).map(log_key).chain(rows.rows.contains_key(&checkpoint).then_some(checkpoint));
            let kept = kept.chain(buckets.iter().flatten().cloned());
            let only_its_journal =
                folded && buckets.is_some() && rows.rows.keys().cloned().eq(kept.collect::<BTreeSet<_>>());
            if rows.next_position() != at + 1 || !only_its_journal || rows.sent != answered || !only_kernel_timers {
                broken.push(format!("{action}'s refused move under {cause:?} did more than journal its outcome"));
            }
        }
        // What it keeps commits, at the log's next position after what it journaled, on the same records.
        let (reply, after) = deliver(&mut machines, table, &keeping, cause, &mut rows)?;
        if reply != (MoveReply::Applied { position: after }) {
            broken.push(format!("{action} under {cause:?} keeps {rule} on the machine, and answered {reply:?}"));
        }
        let committed = commit_at(&rows, after)?;
        if committed.cause != CommitCause::Move(cause) || committed.refused.is_some() || committed.written.is_empty() {
            broken.push(format!("{action} under {cause:?} committed {committed:?}"));
        }
        let the_same = the_move(table, action, breach.record, &breach.keeps, cause);
        match step(table, &held, &the_same) {
            StepOutcome::Applied(moved) if committed.written == written_by(&moved) => {}
            other => broken.push(format!("{action} under {cause:?} landed {committed:?}, and the step gave {other:?}")),
        }
    }
    Ok(())
}

/// Moves in a row on the machine, from no record at all, each with the rule it must break if any. Each folds
/// what the ones before it landed, so the group's rule reads a child a move spawned and a child a move changed.
/// The first, on an actor that holds nothing, comes by request under a cause that can't reach such an actor.
fn moves_in_a_row(table: &TransitionTable, cause: Cause, broken: &mut Vec<String>) -> Result<(), MachineError> {
    const OVER_THE_LIMIT: Option<&str> = Some("entries_within_limit");
    let entry = |part: &str, amount| vec![("part", Value::Text(part.to_string().into())), ("amount", int(amount))];
    let moves = [
        ("Open", vec![("limit", int(100))], None),
        ("AddEntry", entry("first", 60), None),
        ("AddEntry", entry("second", 60), OVER_THE_LIMIT),
        ("AddEntry", entry("third", 60), OVER_THE_LIMIT),
        ("ChangeEntry", entry("first", 30), None),
        ("AddEntry", entry("second", 60), None),
        ("ChangeEntry", entry("first", 41), OVER_THE_LIMIT),
    ];
    let mut machines = machines(table);
    let mut rows = Rows::default();
    // What the actor holds by the step alone, one move's records after another's, with no row in it.
    let mut held: Held = Vec::new();
    for (index, (action, keys, breaks)) in moves.into_iter().enumerate() {
        let request = MoveRequest {
            set: name("Account"),
            action: name(action),
            record: account_id(),
            input: keys.iter().map(|(key, value)| (key.to_string(), value.clone())).collect(),
            principal: someone(),
            key: format!("{A_KEY} {index}"),
            trace_context: Vec::new(),
            platform_positions: Vec::new(),
            stored_bytes: None,
            only_roles: None,
            standing: CauseStanding::MayChangeApps,
            asked: None,
        };
        let this_cause = if reaches(cause, &held) { cause } else { Cause::Request };
        let (reply, position) = deliver(&mut machines, table, &request, this_cause, &mut rows)?;
        let one = the_move(table, action, account_id().as_str(), &keys, this_cause);
        let outcome = step(table, &records_of(&held), &one);
        match (breaks, outcome) {
            (None, StepOutcome::Applied(moved)) => {
                let landed = written_by(&moved);
                let committed = commit_at(&rows, position)?;
                if reply != (MoveReply::Applied { position }) || committed.written != landed {
                    broken.push(format!(
                        "{action} in a row under {this_cause:?} answered {reply:?} and landed {committed:?}, and the step left {landed:?}"
                    ));
                }
                held.extend(landed.into_iter().map(|written| (written.record, written.id, written.fields)));
            }
            (Some(rule), StepOutcome::Refused(_)) => {
                let wanted = MoveReply::Refused { reason: broke(rule) };
                if reply != wanted {
                    broken.push(format!("{action} in a row under {this_cause:?} must break {rule}, and answered {reply:?}"));
                }
            }
            (wanted, outcome) => broken.push(format!(
                "{action} in a row under {this_cause:?} must break {wanted:?}, and the step gave {outcome:?}"
            )),
        }
    }
    Ok(())
}

fn with_an_entry() -> Held {
    with_a_first_entry_of(5)
}

fn with_a_large_entry() -> Held {
    with_a_first_entry_of(60)
}

fn with_a_first_entry_of(amount: i128) -> Held {
    let table = TransitionTable::new(accounts());
    let added = the_move(
        &table,
        "AddEntry",
        "acct",
        &[("part", Value::Text("first".to_string().into())), ("amount", int(amount))],
        Cause::Request,
    );
    let mut held = an_account();
    // Refused, the moves that need this entry then fail for themselves, and say so.
    if let StepOutcome::Applied(moved) = step(&table, &records_of(&held), &added) {
        held.extend(written_by(&moved).into_iter().map(|written| (written.record, written.id, written.fields)));
    }
    held
}

fn nothing_yet() -> Held {
    Vec::new()
}

fn a_ledger() -> Held {
    vec![(name("Ledger"), OpaqueId::new("book".to_string()), stored("Live", &[("total", 10)]))]
}

fn a_far_one() -> Held {
    vec![(name("Far"), OpaqueId::new("far".to_string()), stored("Live", &[("value", 0)]))]
}

fn a_thing() -> Held {
    vec![(name("Thing"), OpaqueId::new("thing".to_string()), stored("Here", &[("size", 1), ("per", 1)]))]
}

fn each_rule_breach(broken: &mut Vec<String>) {
    let table = TransitionTable::new(accounts());
    let text = |part: &str| Value::Text(part.to_string().into());
    let breaches = [
        Breach {
            rule: "balance_within_limit",
            actor: an_account,
            action: "SetLimit",
            record: "acct",
            breaks: vec![("limit", int(9))],
            keeps: vec![("limit", int(10))],
        },
        Breach {
            rule: "balance_within_limit",
            actor: nothing_yet,
            action: "Open",
            record: "acct",
            breaks: vec![("limit", int(-1))],
            keeps: vec![("limit", int(0))],
        },
        Breach {
            rule: "held_not_negative",
            actor: an_account,
            action: "Hold",
            record: "acct",
            breaks: vec![("held", int(-1))],
            keeps: vec![("held", int(0))],
        },
        // Checked though it carries what a proof needs: every rule is, proven or not.
        Breach {
            rule: "held_below_a_thousand",
            actor: an_account,
            action: "Hold",
            record: "acct",
            breaks: vec![("held", int(1_000))],
            keeps: vec![("held", int(999))],
        },
        Breach {
            rule: "entry_amount_positive",
            actor: an_account,
            action: "AddEntry",
            record: "acct",
            breaks: vec![("part", text("new")), ("amount", int(0))],
            keeps: vec![("part", text("new")), ("amount", int(1))],
        },
        Breach {
            rule: "entry_amount_positive",
            actor: with_an_entry,
            action: "ChangeEntry",
            record: "acct",
            breaks: vec![("part", text("first")), ("amount", int(0))],
            keeps: vec![("part", text("first")), ("amount", int(1))],
        },
        // Both entries of one move are read, whichever of them breaks the rule.
        Breach {
            rule: "entry_amount_positive",
            actor: an_account,
            action: "AddTwoEntries",
            record: "acct",
            breaks: vec![
                ("part", text("new")),
                ("amount", int(1)),
                ("other_part", text("other")),
                ("other_amount", int(0)),
            ],
            keeps: vec![
                ("part", text("new")),
                ("amount", int(1)),
                ("other_part", text("other")),
                ("other_amount", int(1)),
            ],
        },
        Breach {
            rule: "entry_amount_positive",
            actor: an_account,
            action: "AddTwoEntries",
            record: "acct",
            breaks: vec![
                ("part", text("new")),
                ("amount", int(0)),
                ("other_part", text("other")),
                ("other_amount", int(1)),
            ],
            keeps: vec![
                ("part", text("new")),
                ("amount", int(1)),
                ("other_part", text("other")),
                ("other_amount", int(1)),
            ],
        },
        Breach {
            rule: "entries_within_limit",
            actor: with_an_entry,
            action: "AddEntry",
            record: "acct",
            breaks: vec![("part", text("second")), ("amount", int(96))],
            keeps: vec![("part", text("second")), ("amount", int(95))],
        },
        Breach {
            rule: "balance_grows_by_at_most_fifty",
            actor: an_account,
            action: "Deposit",
            record: "acct",
            breaks: vec![("amount", int(51))],
            keeps: vec![("amount", int(50))],
        },
        // A move on a child meets its group's rules, a rule on the child and over the group, on the next
        // records and before and after, as a move on the parent does.
        Breach {
            rule: "entries_within_limit",
            actor: with_an_entry,
            action: "ResizeEntry",
            record: FIRST_ENTRY,
            breaks: vec![("amount", int(101))],
            keeps: vec![("amount", int(100))],
        },
        Breach {
            rule: "entry_amount_positive",
            actor: with_an_entry,
            action: "ResizeEntry",
            record: FIRST_ENTRY,
            breaks: vec![("amount", int(0))],
            keeps: vec![("amount", int(1))],
        },
        Breach {
            rule: "entry_shrinks_by_at_most_fifty",
            actor: with_a_large_entry,
            action: "ResizeEntry",
            record: FIRST_ENTRY,
            breaks: vec![("amount", int(9))],
            keeps: vec![("amount", int(10))],
        },
        // Another actor's move meets its own rule. What it keeps is applied, under every cause and on the
        // machine, so no rule of the accounts' group ran on it: that group's records are not in this actor.
        Breach {
            rule: "total_not_negative",
            actor: a_ledger,
            action: "SetTotal",
            record: "book",
            breaks: vec![("total", int(-1))],
            keeps: vec![("total", int(5))],
        },
    ];
    for breach in &breaches {
        run_breach(&table, breach, broken);
    }
    for cause in EVERY_CAUSE {
        if let Err(why) = moves_in_a_row(&table, cause, broken) {
            broken.push(format!("moves in a row under {cause:?} could not run: {why:?}"));
        }
    }
    let every_rule_breached: BTreeSet<&str> = breaches.iter().map(|breach| breach.rule).collect();
    for check in table.checks() {
        if !every_rule_breached.contains(check.rule().as_str()) {
            broken.push(format!("no move here breaks {}", check.rule().as_str()));
        }
    }

    let far = TransitionTable::new(far_past_the_bounds());
    run_breach(
        &far,
        &Breach {
            rule: "square_is_not_the_bad_one",
            actor: a_far_one,
            action: "SetValue",
            record: "far",
            breaks: vec![("value", int(FAR_VALUE))],
            keeps: vec![("value", int(FAR_VALUE + 1))],
        },
        broken,
    );
}

/// A check reads the next record, never the request (L2-154): a request far past the limit whose effect
/// caps it is applied, and what it leaves is the exact next record.
fn checks_read_the_next_record(broken: &mut Vec<String>) {
    let table = TransitionTable::new(accounts());
    let one = the_move(&table, "CappedDeposit", "acct", &[("amount", int(1_000_000))], Cause::Request);
    let next = applied(&table, &records_of(&an_account()), &one, broken);
    let fields = next.record(&name("Account"), &account_id());
    let balance = fields.as_ref().and_then(|fields| fields.get(&name("balance")));
    if balance != Some(&int(20)) {
        broken.push(format!("a capped deposit left the balance at {balance:?}, and 20 is what it computes"));
    }
    let updated = fields.as_ref().and_then(|fields| fields.get(&name("updated")));
    if updated != Some(&Value::Time(Time(Int::from_i128(NOW)))) {
        broken.push(format!("a move left its record's updated time at {updated:?}"));
    }
}

/// What is not a one-actor safety rule is not checked on a move, and a guard's refusal is a guard's.
fn what_is_not_a_check(broken: &mut Vec<String>) {
    let table = TransitionTable::new(accounts());
    let breaks_the_ledger = the_move(&table, "Deposit", "acct", &[("amount", int(5))], Cause::Request);
    let actor = records_of(&an_account()).with_stored(
        &name("Ledger"),
        &OpaqueId::new("book".to_string()),
        stored("Live", &[("total", 0)]),
    );
    if let StepOutcome::Refused(refused) = step(&table, &actor, &breaks_the_ledger) {
        broken.push(format!("a rule over two actors was checked on one's move: {:?}", refused.refusal));
    }
    let hold = the_move(&table, "Hold", "acct", &[("held", int(77))], Cause::TimerFire);
    let wanted = Refusal::Guard {
        sentence: Sentence("never hold 77".to_string().into()),
    };
    match step(&table, &records_of(&an_account()), &hold) {
        StepOutcome::Refused(refused) if refused.refusal == wanted => {}
        other => broken.push(format!("a false guard gave {other:?}")),
    }
}

/// The generator copies what the IR says, so another app's rules are what its moves meet, and a rule that
/// can't be read on a record refuses the move and never passes it.
fn from_the_ir_and_failing_closed(broken: &mut Vec<String>) {
    let table = TransitionTable::new(another_shape());
    let actor = records_of(&a_thing());
    run_breach(
        &table,
        &Breach {
            rule: "size_is_small",
            actor: a_thing,
            action: "Resize",
            record: "thing",
            breaks: vec![("size", int(10)), ("per", int(1))],
            keeps: vec![("size", int(9)), ("per", int(1))],
        },
        broken,
    );
    for cause in EVERY_CAUSE {
        let one = the_move(&table, "Resize", "thing", &[("size", int(4)), ("per", int(0))], cause);
        let wanted = Refusal::RuleUnreadable {
            rule: name("share_is_whole"),
            why: StepError::DivideByZero,
        };
        match step(&table, &actor, &one) {
            StepOutcome::Refused(refused) if refused.refusal == wanted => {}
            other => broken.push(format!("a rule that can't be read under {cause:?} gave {other:?}")),
        }
    }
    // And the machine says which rule it could not read, through its reply and its row, under every cause.
    let unreadable = Breach {
        rule: "share_is_whole",
        actor: a_thing,
        action: "Resize",
        record: "thing",
        breaks: vec![("size", int(4)), ("per", int(0))],
        keeps: vec![("size", int(4)), ("per", int(1))],
    };
    let wanted = RefusedFor::RuleUnreadable {
        rule: name("share_is_whole"),
        why: format!("{:?}", StepError::DivideByZero),
    };
    if let Err(why) = refused_on_the_machine(&table, &unreadable, &wanted, broken) {
        broken.push(format!("a rule that can't be read on the machine could not run: {why:?}"));
    }
}

/// A view told a commit's own key lands beside the log, so the machine's fold reads no view as a commit and
/// the first move takes the log's first position.
fn a_view_reaches_no_commit_row(broken: &mut Vec<String>) {
    let mut rows = Rows::default();
    let fields = [("count", Shown::Number(1))];
    let view = View {
        what: "counted",
        fields: &fields,
    };
    if let Err(why) = JournalWriter::at(&mut rows, &log_key(0)).write(&view) {
        broken.push(format!("a view could not be written: {why:?}"));
    }
    if rows.rows.contains_key(&log_key(0)) || rows.rows.len() != 1 {
        broken.push(format!("a view told a commit's key left {:?}", rows.rows.keys().collect::<Vec<_>>()));
    }
    let open = MoveRequest {
        set: name("Account"),
        action: name("Open"),
        record: account_id(),
        input: vec![("limit".to_string(), int(100))],
        principal: someone(),
        key: A_KEY.to_string(),
        trace_context: Vec::new(),
        platform_positions: Vec::new(),
        stored_bytes: None,
        only_roles: None,
        standing: CauseStanding::MayChangeApps,
        asked: None,
    };
    let table = TransitionTable::new(accounts());
    match deliver(&mut machines(&table), &table, &open, Cause::Request, &mut rows) {
        Ok((MoveReply::Applied { position: 0 }, 0)) => {}
        other => broken.push(format!("the first move beside a view answered {other:?}")),
    }
}

// ---- what a check reads against what its rule reads ----

/// What the rule reads, walked here over the IR, apart from the generator.
fn reads_in_the_ir(holds: &Expr) -> Reads {
    let mut reads = Reads::default();
    let mut pending = vec![holds];
    while let Some(current) = pending.pop() {
        if let Expr::Field { record, field, .. } = current {
            reads.fields.insert((record.clone(), field.clone()));
        }
        if let Expr::Table(record) = current {
            reads.tables.insert(record.clone());
        }
        if let Expr::NextTable(record) = current {
            reads.next_tables.insert(record.clone());
        }
        pending.extend(current.parts());
    }
    reads
}

/// Does this rule get a check? A safety rule whose reads stay in one entity group does.
fn is_checked_on_moves<'a>(app: &App, rule: &'a Rule) -> Option<&'a Expr> {
    match &rule.form {
        RuleForm::SingleRecord { holds, .. } | RuleForm::Step { holds, .. } => Some(holds),
        RuleForm::CrossRecord { holds } => {
            let reads = reads_in_the_ir(holds);
            let mut roots = reads.tables.iter().map(|table| app.group_root(table));
            let first = roots.next();
            roots.all(|root| Some(root) == first).then_some(holds)
        }
        RuleForm::Liveness { .. } | RuleForm::RecordLiveness { .. } | RuleForm::Policy { .. } => None,
    }
}

fn reads_compared(app: App, broken: &mut Vec<String>) {
    let table = TransitionTable::new(app);
    let app = table.app();
    let mut expected = 0;
    for rule in &app.rules {
        let mine: Vec<_> = table.checks().iter().filter(|check| check.rule() == &rule.name).collect();
        match (is_checked_on_moves(app, rule), mine.as_slice()) {
            (None, []) => {}
            (Some(holds), [check]) => {
                expected += 1;
                if check.holds() != holds {
                    broken.push(format!("{}'s check holds another expression than its rule", rule.name.as_str()));
                }
                if *check.reads() != reads_in_the_ir(holds) {
                    broken.push(format!(
                        "{}'s check reads {:?}, and the rule reads {:?} in the IR",
                        rule.name.as_str(),
                        check.reads(),
                        reads_in_the_ir(holds)
                    ));
                }
            }
            (Some(_), _) => broken.push(format!("{} has {} checks, and must have one", rule.name.as_str(), mine.len())),
            (None, _) => broken.push(format!("{} must have no check on a move", rule.name.as_str())),
        }
    }
    if expected == 0 || table.checks().len() != expected {
        broken.push(format!("{} checks where {expected} rules have one", table.checks().len()));
    }
}

fn main() -> ExitCode {
    let mut broken = Vec::new();
    let ceilings = Ceilings {
        destination_deadline: Milliseconds(1),
    };
    for app in [accounts(), far_past_the_bounds(), another_shape()] {
        if let Err(refusal) = check_app(&app, &ceilings) {
            println!("rules-on-every-move: the loader refuses a fixture: {refusal:?}");
            return ExitCode::from(2);
        }
        reads_compared(app, &mut broken);
    }
    each_rule_breach(&mut broken);
    checks_read_the_next_record(&mut broken);
    what_is_not_a_check(&mut broken);
    from_the_ir_and_failing_closed(&mut broken);
    a_view_reaches_no_commit_row(&mut broken);
    if broken.is_empty() {
        println!("rules-on-every-move: ok");
        return ExitCode::SUCCESS;
    }
    for line in &broken {
        println!("rules-on-every-move: {line}");
    }
    ExitCode::FAILURE
}
