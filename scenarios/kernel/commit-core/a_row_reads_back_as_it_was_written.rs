//! covers = ["S-LOG-04"]
//! route = "dst"
//!
//! A commit's row has one form, which reads back as what was written, every kind of value and every kind of
//! follow-on: a byte lost or a kind read as another shows here and nowhere else, since most of what a row can hold no
//! other scenario writes. Each such move's commit holds exactly the values its effects wrote and the follow-ons its
//! action declares, on the node that wrote it, on the node that restored it and in what a read answers. A row with
//! bytes left over at its end is no row, so a log that holds one fails instead of answering from the rest.
//!
//! On every view of every log, under the seed's faults, each row reads back to the same bytes and refuses to read
//! with anything after them.
use crate::Ending;
use crate::kernel_commit_core::books::{
    self, AUDIT, Script, action, from, int, move_of, name, request_of, script_then_faults, set,
};
use crate::kernel_commit_core::orders::{LogRule, LogView};
use std::collections::{BTreeMap, BTreeSet};
use temper_ir::kinds::App;
use temper_ir::kinds::action::{FollowOn, GrantChange, ModulePaths, OutcomePaths, Target};
use temper_ir::kinds::expr::Expr;
use temper_ir::kinds::message::AppMessage;
use temper_ir::kinds::policy::{Grantable, GroupRef, RoleRef};
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::limits::Bytes;
use temper_ir::values::{Blob, Int, Name, OpaqueId, Time, Type, Value};
use temper_kernel::commit::{CommitRecord, MachineFrom, MoveTable, Serving};
use temper_kernel::outcome::{CallEnded, ReadOutcome, ReadRequest, read_outcome};
use temper_sim::{Failure, Request, Schedule, Step};
use temper_step::{Planned, TransitionTable};

const ACCOUNT: &str = "kinds";
const ACCOUNTS: [&str; 2] = ["w0", "w1"];
const LEASE_PASSED_MS: u64 = 25_000;

fn id(text: &str) -> OpaqueId {
    OpaqueId::new(text.to_owned())
}

fn big(value: i128) -> Int {
    Int::from_i128(value)
}

/// One field of each type, and the value `Everything` writes on it. No two are alike, in sign or in length.
fn every_kind() -> Vec<(&'static str, Type, Value)> {
    let record_type = BTreeMap::from([(name("number"), Type::Int), (name("word"), Type::Text)]);
    let some_or_none: BTreeMap<Name, Option<Type>> =
        BTreeMap::from([(name("Nothing"), None), (name("Something"), Some(Type::Int))]);
    vec![
        ("yes", Type::Bool, Value::Bool(true)),
        ("no", Type::Bool, Value::Bool(false)),
        ("below", Type::Int, Value::Int(big(-1_234_567_890_123_456_789_012))),
        (
            "text",
            Type::Text,
            Value::Text("words \u{e9} \u{1f600}, and a comma".into()),
        ),
        ("when", Type::Time, Value::Time(Time(big(1_700_000_000_123)))),
        ("wait", Type::Milliseconds, Value::Milliseconds(big(86_400_000))),
        (
            "file",
            Type::Blob,
            Value::Blob(Blob {
                hash: vec![7; 32],
                size: Bytes(4_242),
            }),
        ),
        (
            "both",
            Type::Record(record_type.into()),
            Value::Record(
                BTreeMap::from([
                    (name("number"), Value::Int(big(9))),
                    (name("word"), Value::Text("nine".into())),
                ])
                .into(),
            ),
        ),
        (
            "list",
            Type::List(Box::new(Type::Int)),
            Value::List(vec![Value::Int(big(3)), Value::Int(big(1)), Value::Int(big(3))]),
        ),
        (
            "unique",
            Type::Set(Box::new(Type::Text)),
            Value::Set(BTreeSet::from([Value::Text("a".into()), Value::Text("b".into())]).into()),
        ),
        (
            "table",
            Type::Map(Box::new(Type::Text), Box::new(Type::Bool)),
            Value::Map(
                BTreeMap::from([
                    (Value::Text("on".into()), Value::Bool(true)),
                    (Value::Text("off".into()), Value::Bool(false)),
                ])
                .into(),
            ),
        ),
        (
            "maybe",
            Type::Sum(some_or_none.into()),
            Value::Sum {
                variant: name("Something"),
                payload: Some(Box::new(Value::Int(big(5)))),
            },
        ),
        (
            "same",
            Type::Id(name("Entry")),
            Value::Id {
                record: name("Entry"),
                id: id("an-entry"),
            },
        ),
        (
            "there",
            Type::ForeignId(name("elsewhere")),
            Value::ForeignId {
                alias: name("elsewhere"),
                id: id("their-id"),
            },
        ),
        ("person", Type::User, Value::User(id("person-3"))),
        (
            "caller",
            Type::Principal,
            Value::Principal(Principal::verified(
                CallerKind::AgentForPerson,
                id("agent-9"),
                Some(id("person-9")),
            )),
        ),
    ]
}

fn paths(tail: &str) -> OutcomePaths {
    OutcomePaths {
        applied: Some(name(&format!("Heard{tail}"))),
        failed: None,
        unknown: Some(name(&format!("Unsure{tail}"))),
        refused: Some(name(&format!("Turned{tail}"))),
    }
}

/// A module call's paths: `paths`'s, each outcome's a list of its one move, or of none.
fn module_paths(tail: &str) -> ModulePaths {
    let one = paths(tail);
    ModulePaths {
        applied: one.applied.into_iter().collect(),
        failed: one.failed.into_iter().collect(),
        unknown: one.unknown.into_iter().collect(),
        refused: one.refused.into_iter().collect(),
    }
}

fn literal(value: &Value) -> Expr {
    Expr::Literal(value.clone())
}

fn the_grants() -> Vec<(bool, Grantable)> {
    vec![
        (true, Grantable::Group(GroupRef(name("a_group")))),
        (false, Grantable::Role(RoleRef(name("a_role")))),
        (true, Grantable::ConsequenceClass(name("a_class"))),
        (
            false,
            Grantable::KeyUse {
                module: name("a_module"),
                destination: name("a_destination"),
            },
        ),
        (true, Grantable::Ownership),
        (false, Grantable::Approver),
    ]
}

fn its_scope() -> Value {
    Value::Text("a scope".into())
}

fn when_it_ends() -> Value {
    Value::Time(Time(big(1_800_000_000_000)))
}

/// Every kind of follow-on, as `Everything`'s action declares them, and as its commit must hold them.
fn every_follow_on() -> (Vec<FollowOn>, Vec<Planned<Value>>) {
    let input = int(21);
    let foreign = Value::ForeignId {
        alias: name("elsewhere"),
        id: id("their-id"),
    };
    let the_audit = Value::Id {
        record: name("Audit"),
        id: id(AUDIT),
    };
    let takes = || BTreeMap::from([(name("amount"), input.clone())]);
    let declares = || BTreeMap::from([(name("amount"), literal(&input))]);
    let mut declared = vec![
        FollowOn::Message {
            record: name("Audit"),
            action: name("Told"),
            to: literal(&the_audit),
            input: declares().into(),
            paths: paths("One"),
        },
        FollowOn::Intent {
            action: name("Settle"),
            on: Target::This,
            input: declares().into(),
        },
        FollowOn::ToOtherApp(AppMessage {
            alias: name("elsewhere"),
            action: name("Noted"),
            foreign_id: Some(literal(&foreign)),
            input: declares().into(),
            paths: paths("Two"),
        }),
        FollowOn::ToOtherApp(AppMessage {
            alias: name("elsewhere"),
            action: name("Begun"),
            foreign_id: None,
            input: declares().into(),
            paths: paths("Three"),
        }),
        FollowOn::OutsideCall {
            destination: name("a_destination"),
            request: literal(&its_scope()),
            paths: paths("Four"),
        },
        FollowOn::ModuleCall {
            module: name("a_module"),
            input: literal(&input),
            paths: module_paths("Five"),
        },
    ];
    let mut planned = vec![
        Planned::Message {
            action: name("Told"),
            to: the_audit,
            input: takes(),
            paths: paths("One"),
        },
        Planned::Intent {
            action: name("Settle"),
            on: None,
            input: takes(),
        },
        Planned::ToOtherApp {
            alias: name("elsewhere"),
            action: name("Noted"),
            foreign_id: Some(foreign),
            input: takes(),
            paths: paths("Two"),
        },
        Planned::ToOtherApp {
            alias: name("elsewhere"),
            action: name("Begun"),
            foreign_id: None,
            input: takes(),
            paths: paths("Three"),
        },
        Planned::OutsideCall {
            destination: name("a_destination"),
            request: its_scope(),
            paths: paths("Four"),
        },
        Planned::ModuleCall {
            module: name("a_module"),
            input: input.clone(),
            paths: module_paths("Five"),
        },
    ];
    for (gives, what) in the_grants() {
        let holder = Value::User(id("person-4"));
        declared.push(FollowOn::Grant(Box::new(GrantChange {
            gives,
            holder: literal(&holder),
            what: what.clone(),
            scope: Some(literal(&its_scope())),
            expiry: Some(literal(&when_it_ends())),
            budget: Some(literal(&input)),
            paths: paths("Six"),
        })));
        planned.push(Planned::Grant {
            gives,
            holder,
            what,
            scope: Some(its_scope()),
            expiry: Some(when_it_ends()),
            budget: Some(input.clone()),
            paths: paths("Six"),
        });
    }
    (declared, planned)
}

fn app() -> App {
    let mut app = books::app();
    let (follow_ons, _) = every_follow_on();
    let mut effects = vec![];
    for (called, ty, value) in every_kind() {
        if let Some(account) = app.records.iter_mut().find(|record| record.name == name("Account")) {
            account.fields.push(books::field(called, ty, None));
        }
        effects.push(set(called, literal(&value)));
    }
    app.actions
        .push(action("Everything", "Account", from(&["Active"]), effects, follow_ons));
    // Under a real default deny these moves need their permits. Who may move is not what this scenario asks.
    app.policy = books::everyone_moves(&app.actions);
    app
}

#[derive(Debug)]
struct EveryKindApp;
impl MoveTable for EveryKindApp {
    fn table() -> TransitionTable {
        TransitionTable::new(app())
    }
    fn serving() -> Serving {
        Serving {
            bundle: books::BUNDLE.to_owned(),
            control_position: books::CONTROL_POSITION,
        }
    }
}

type EveryKind = MachineFrom<EveryKindApp>;

/// What this commit's move left that it should not have, if anything.
fn holds_every_kind(commit: &CommitRecord) -> Result<(), String> {
    let wrote = commit.written.iter().find(|one| one.record == name("Account"));
    let Some(wrote) = wrote else {
        return Err("it wrote no account".to_owned());
    };
    for (called, _, value) in every_kind() {
        if wrote.fields.get(&name(called)) != Some(&value) {
            return Err(format!(
                "its effect wrote {value:?} on {called}, and its row holds {:?}",
                wrote.fields.get(&name(called))
            ));
        }
    }
    let (_, planned) = every_follow_on();
    if commit.follow_ons != planned {
        return Err(format!(
            "its action declares {planned:?}, and its row holds {:?}",
            commit.follow_ons
        ));
    }
    Ok(())
}

#[derive(Debug, Default)]
struct OneFormEach {
    next_key: u64,
    /// How many views held this move's commit whole.
    seen: u64,
}

impl OneFormEach {
    fn hold(&mut self, commit: &CommitRecord) -> Result<(), String> {
        let row = commit.to_row().map_err(|why| format!("it has no form: {why:?}"))?;
        let read = CommitRecord::from_row(&row).map_err(|why| format!("its form does not read: {why:?}"))?;
        if read != *commit {
            return Err(format!("it reads back as {read:?}"));
        }
        let mut longer = row;
        longer.push(0);
        if CommitRecord::from_row(&longer).is_ok() {
            return Err("its form with a byte after its end reads as a row".to_owned());
        }
        if commit.action == name("Everything") {
            holds_every_kind(commit)?;
            self.seen += 1;
        }
        Ok(())
    }
}

impl LogRule for OneFormEach {
    fn view(&mut self, view: &LogView) -> Result<(), String> {
        for commit in &view.commits {
            self.hold(commit).map_err(|why| {
                format!(
                    "{} on node {}, {} at position {}: {why}",
                    view.actor,
                    view.node,
                    commit.action.as_str(),
                    commit.position
                )
            })?;
        }
        Ok(())
    }
    fn next(&mut self, rng: &mut Schedule) -> Option<Request> {
        self.next_key += 1;
        let key = format!("work-{}", self.next_key);
        let account = ACCOUNTS[rng.choose(ACCOUNTS.len())];
        let action = ["Open", "Everything", "Note"][rng.choose(3)];
        Some(request_of(&move_of(action, account, &key, vec![])))
    }
}

type Run = Script<EveryKind, OneFormEach>;

fn moved(run: &mut Run, action: &str, key: &str) -> Result<u64, Failure> {
    run.moved(1, &move_of(action, ACCOUNT, key, vec![]))
}

/// A read answers every kind of value as its effect wrote it.
fn read_holds_every_kind(run: &mut Run, node: u64) -> Result<(), Failure> {
    let read = ReadRequest {
        record: name("Account"),
        id: id(ACCOUNT),
        principal: books::the_agent(),
    };
    let body = read.to_bytes().expect("a read of this app has a form");
    let told = run.ask(node, ACCOUNT, &body)?;
    match read_outcome(ACCOUNT, CallEnded::Replied(&told)) {
        ReadOutcome::Found { fields, .. } => {
            for (called, _, value) in every_kind() {
                if fields.get(&name(called)) != Some(&value) {
                    return run.fail(format!(
                        "on node {node} a read answered {:?} for {called}, and the move wrote {value:?}",
                        fields.get(&name(called))
                    ));
                }
            }
            Ok(())
        }
        other => run.fail(format!("on node {node} a read of what is there answered {other:?}")),
    }
}

fn script(run: &mut Run) -> Result<(), Failure> {
    moved(run, "Open", "open")?;
    moved(run, "Everything", "everything")?;
    read_holds_every_kind(run, 1)?;
    moved(run, "Note", "after")?;
    read_holds_every_kind(run, 2)?;
    // The node that held it goes, and the next inherits every kind of value from the bucket.
    run.sim.apply(Step::Crash(1), &mut run.eyes)?;
    run.sim.pass(LEASE_PASSED_MS, &[2, 3], &mut run.eyes)?;
    read_holds_every_kind(run, 2)?;
    run.sim.apply(Step::Boot(1), &mut run.eyes)?;
    run.settle()?;
    if run.eyes.rule.seen == 0 {
        return run.fail("no view held the move: nothing tested");
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    script_then_faults::<EveryKind, _>(seed, books::under_faults(), OneFormEach::default(), script)
}
