//! What no scenario or other check reaches, under `checks/49-paths-nothing-else-runs`, each held to what it
//! must do. The script builds this against the real crates.
use std::collections::BTreeMap;
use std::fs;
use std::process::ExitCode;

use temper_admission::gate::verdict_on;
use temper_admission::store::{JournalFailure, journal};
use temper_api::refusal::of_control;
use temper_api::{Api, ApiRequest, Turn};
use temper_check::checker::text::{TermReader, read_sexps};
use temper_check::checker::verdict::{Assumes, Exploration, Facts, ProofOutcome, Reach, RefusedAs, RuleKind, Verdict, verdict_of};
use temper_check::loader::{BundleFile, load};
use temper_check::loader_checks::Ceilings;
use temper_check::obligation::{Asking, NoQuestion, obligations_of, reach_of};
use temper_host::scope::{app_bucket_prefix, tenant_bucket_prefix};
use temper_ir::encoding::Canonical;
use temper_ir::json::{Json, json_from_text};
use temper_ir::kinds::App;
use temper_ir::kinds::action::Require;
use temper_ir::kinds::expr::{BinaryOp, BindOp, Expr, UnaryOp};
use temper_ir::kinds::rule::RuleForm;
use temper_ir::kinds::policy::Policy;
use temper_ir::limits::{DepthLeft, Milliseconds, RECURSION};
use temper_ir::values::{Int, Name, OpaqueId, Value};
use temper_kernel::commit::{MachineFrom, MoveReply, MoveTable, RefusedFor, Serving};
use temper_kernel::control::ControlRefusal;
use temper_kernel::refusal::{RefusedBy, TypedRefusal};
use temper_kernel::scope::{RunningScope, mint_running};
use temper_kernel::seal::{KeyMaterial, Nonce};
use temper_kernel::served::NodeBundles;
use temper_kernel::start::NothingStored;
use temper_kernel::{ActorMachine, DueTimer, MakesMachine, MachineError, Txn};
use temper_quint_parser::parse;
use temper_step::TransitionTable;
use temper_step::terms::Terms;

/// The name the runtime holds an actor under, as `checks/48-scope` holds it to be.
fn runtime_name(tenant: u128, app: u128, actor: &str) -> String {
    format!("t{tenant:032x}-a{app:032x}-{actor}")
}

/// Where the runtime keeps an actor's files, as `temper_host::scope` says it does.
fn in_the_bucket(name: &str) -> String {
    format!("actors/{name}")
}

fn name(text: &str) -> Name {
    Name::parse(text).expect("a fixture's name is a name")
}

/// A machine that says nothing of a request on no rows, as most but a node's real machines do.
struct SaysNothing;

impl ActorMachine for SaysNothing {
    fn handle(&mut self, _request: &[u8], _txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
        Ok(Vec::new())
    }
    fn on_timer(&mut self, _timer: &DueTimer, _txn: &mut impl Txn) -> Result<(), MachineError> {
        Ok(())
    }
}

/// The one real machine, serving an app with no records.
struct NoRecords;

impl MoveTable for NoRecords {
    fn table() -> TransitionTable {
        TransitionTable::new(App {
            records: Vec::new(),
            actions: Vec::new(),
            rules: Vec::new(),
            timers: Vec::new(),
            imports: Vec::new(),
            doors: Vec::new(),
            module_contracts: Vec::new(),
            converters: Vec::new(),
            policy: Policy::default(),
            limits: Vec::new(),
        })
    }
    fn serving() -> Serving {
        Serving {
            bundle: "no-records".to_owned(),
            control_position: 1,
        }
    }
}

fn status_of(turn: Turn) -> Option<u16> {
    match turn {
        Turn::Done(answer) => Some(answer.status),
        Turn::Ask(_) | Turn::Admit(_) => None,
    }
}

fn main() -> ExitCode {
    let Some(built) = std::env::args().nth(1) else {
        eprintln!("paths: needs a directory to write in");
        return ExitCode::from(2);
    };
    let mut broken = false;
    let mut expect = |what: &str, holds: bool, said: String| {
        if !holds {
            println!("paths-nothing-else-runs: {what}: {said}");
            broken = true;
        }
    };

    // A store that can't be written is the store's failure, and no verdict is taken for journaled.
    let not_a_directory = format!("{built}/a-file");
    if fs::write(&not_a_directory, "").is_err() {
        eprintln!("paths: can't write in {built}");
        return ExitCode::from(2);
    }
    let said = journal(&not_a_directory, &verdict_on(b"module fixture { }\n", Vec::new()));
    expect(
        "a verdict store that can't be written",
        matches!(said, Err(JournalFailure::Io(_))),
        format!("{said:?}"),
    );

    // A byte's one form is itself, and it reads back as what it was and says where it ends.
    let depth = || DepthLeft::of(RECURSION);
    let mut out = vec![1];
    let encoded = 7u8.encode(&mut out, depth());
    expect("a byte's form", encoded.is_ok() && out == [1, 7], format!("{out:?}"));
    let read = u8::decode(&out, 1, depth());
    expect("a byte read back", read == Ok((7, 2)), format!("{read:?}"));

    // What a tenant and an app keep in the bucket holds their actors' files and no neighbour's.
    let actor = runtime_name(1, 2, "one");
    let Ok(RunningScope::Actor(handle)) = mint_running(&actor) else {
        eprintln!("paths: {actor} is no actor's name");
        return ExitCode::from(2);
    };
    let (app, tenant) = (handle.app(), handle.app().tenant());
    let (app_prefix, tenant_prefix) = (app_bucket_prefix(&app), tenant_bucket_prefix(&tenant));
    for (what, prefix) in [("its app's", &app_prefix), ("its tenant's", &tenant_prefix)] {
        expect(
            &format!("an actor's files under {what} prefix"),
            in_the_bucket(&actor).starts_with(prefix),
            format!("{actor} and {prefix}"),
        );
    }
    expect(
        "an app's prefix under its tenant's",
        app_prefix.starts_with(&tenant_prefix),
        format!("{app_prefix} and {tenant_prefix}"),
    );
    for (what, neighbour, prefix) in [
        ("another app of the tenant", runtime_name(1, 3, "one"), &app_prefix),
        ("another tenant", runtime_name(2, 2, "one"), &tenant_prefix),
    ] {
        expect(
            &format!("{what}'s files under this prefix"),
            !in_the_bucket(&neighbour).starts_with(prefix),
            format!("{neighbour} and {prefix}"),
        );
    }

    // A file the parser refuses says where, and why in words.
    let at_line_two = parse("\n  $").err().map(|error| error.to_string());
    expect(
        "a character that starts no token",
        at_line_two.as_deref() == Some("line 2, column 3: a character that starts no token"),
        format!("{at_line_two:?}"),
    );
    let wrong_start = parse("nope").err().map(|error| error.to_string());
    expect(
        "a file that opens no module",
        wrong_start
            .as_deref()
            .is_some_and(|said| said.starts_with("line 1, column 1: found ") && said.ends_with(", wanted module")),
        format!("{wrong_start:?}"),
    );

    // A term of a proof reads as one, and what is not one is refused.
    let lets = BTreeMap::new();
    let mut terms = Terms::new();
    let mut reader = TermReader {
        terms: &mut terms,
        lets: &lets,
        in_question: false,
    };
    for (text, reads) in [("(and true false)", true), ("(and true", false), ("(nothing true)", false)] {
        let read = read_sexps(text).ok().and_then(|sexps| {
            let [sexp] = sexps.as_slice() else {
                return None;
            };
            reader.read(sexp, &mut Vec::new(), depth()).ok()
        });
        expect(&format!("{text} as a term"), read.is_some() == reads, format!("{read:?}"));
    }

    // A `\u` escape in the IR's JSON, a whole character or the two halves of one, and half of one on its own.
    let escaped = json_from_text(br#""\u0041\uD83D\uDE00""#, depth());
    expect(
        "two escapes",
        escaped == Ok(Json::Text("A\u{1F600}".to_owned())),
        format!("{escaped:?}"),
    );
    let half = json_from_text(br#""\uD83D""#, depth());
    expect("half a character", half.is_err(), format!("{half:?}"));

    // A body's escape and number, as the API reads them. A name it can read goes on to who is asking, and one it
    // can't is malformed whoever asks.
    let api = Api::new(KeyMaterial::from_bytes([1; 32]));
    let nonce = Nonce([1; 12]);
    let of_body = |path: &str, body: &str| {
        let request = ApiRequest {
            method: "POST".to_owned(),
            path: path.to_owned(),
            headers: vec![("idempotency-key".to_owned(), "the-key".to_owned())],
            body: body.as_bytes().to_vec(),
        };
        status_of(api.begin(&request, 1, &nonce))
    };
    const MALFORMED: Option<u16> = Some(400);
    const MOVE_PATH: &str = "/apps/1/tdata/Order('o')/App.start";
    for (what, path, body, reads) in [
        ("an escape", "/apps", r#"{"readable_name": "\u0041pp"}"#, true),
        ("half an escape", "/apps", r#"{"readable_name": "\u00"}"#, false),
        ("a number", MOVE_PATH, r#"{"count": -5}"#, true),
        ("half a number", MOVE_PATH, r#"{"count": -}"#, false),
    ] {
        let status = of_body(path, body);
        expect(
            &format!("{what} in a request's body"),
            status != Some(404) && (status != MALFORMED) == reads,
            format!("{status:?}"),
        );
    }

    // What a caller hears of what a control actor refused it.
    for (reason, status, code) in [
        (ControlRefusal::Caller, 403, "not_allowed"),
        (ControlRefusal::NoSuchProposal, 404, "no_such_proposal"),
        (ControlRefusal::NotAdmitted, 422, "not_admitted"),
        (ControlRefusal::NotCompiled, 422, "not_compiled"),
        (ControlRefusal::NotABundle, 422, "not_a_bundle"),
        (ControlRefusal::NoKey, 422, "no_key"),
        (ControlRefusal::KeyConflict, 409, "key_conflict"),
    ] {
        let heard = of_control(&reason);
        expect(
            &format!("a control actor's {reason:?}"),
            heard.status == status && String::from_utf8_lossy(&heard.body).contains(code),
            format!("{heard:?}"),
        );
    }

    // A value another record holds, as a refused caller reads it, and a reply whose refusal is corrupt.
    let key = name("email");
    let held = TypedRefusal::of_key_held(&key, Some(&OpaqueId::new("other".to_owned())));
    expect(
        "a key another record holds",
        matches!(&held.refused_by, RefusedBy::KeyHeld { key: named, by: Some(_) } if *named == key)
            && held.words().contains("email"),
        format!("{held:?}"),
    );
    let reply = MoveReply::Refused {
        reason: RefusedFor::InvalidId,
    };
    let plain = reply.to_bytes(None).expect("a reply has a form");
    let mut corrupt = plain.clone();
    if let Some(says_a_refusal_follows) = corrupt.last_mut() {
        *says_a_refusal_follows = 1;
    }
    corrupt.push(u8::MAX);
    expect(
        "a plain refused reply",
        MoveReply::from_bytes(&plain).is_ok_and(|read| read == reply),
        format!("{plain:?}"),
    );
    let read = MoveReply::from_bytes(&corrupt);
    expect(
        "a reply whose refusal is corrupt",
        read.as_ref().is_err_and(|error| error.0.contains("what refused a request")),
        format!("{read:?}"),
    );

    // What a machine does on an actor with no files: most say nothing, and it holds no row and takes none.
    let told = SaysNothing.told_on_nothing(None, b"anything", 1);
    expect("a machine with nothing to say", matches!(told, Ok(None)), format!("{told:?}"));
    let mut nothing = NothingStored { now_ms: 1, wrote: false };
    let read = nothing.get(b"any key");
    expect(
        "a read on no files",
        matches!(read, Ok(None)) && !nothing.wrote,
        format!("{read:?}, wrote {}", nothing.wrote),
    );
    let leaves: [(&str, fn(&mut NothingStored) -> Result<(), MachineError>); 3] = [
        ("a delete", |txn| txn.delete(b"any key")),
        ("a send", |txn| txn.send("anyone", 1, Vec::new())),
        ("a timer cancelled", |txn| txn.cancel_timer("any timer")),
    ];
    for (what, leave) in leaves {
        let mut nothing = NothingStored { now_ms: 1, wrote: false };
        let done = leave(&mut nothing);
        expect(
            &format!("{what} on no files says it tried to leave something"),
            done.is_ok() && nothing.wrote,
            format!("{done:?}, wrote {}", nothing.wrote),
        );
    }

    // An app of every form as the solver's questions: each rule gets them or a named reason it has none, and a
    // rule that reaches into a group's children is read for how far it reaches.
    let bundle: Vec<BundleFile> = ["shop.qnt", "score.rs", "charge.rs"]
        .iter()
        .filter_map(|file| {
            let text = fs::read_to_string(format!("checks/quint-skin/shop/{file}")).ok()?;
            Some(BundleFile {
                path: (*file).to_owned(),
                text,
            })
        })
        .collect();
    let ceilings = Ceilings {
        destination_deadline: Milliseconds(30_000),
    };
    let Ok(admitted) = load(&bundle, &ceilings) else {
        eprintln!("paths: the whole-form fixture did not load");
        return ExitCode::from(2);
    };
    let app = &admitted.ir;
    for asking in [Asking::OnePerRule, Asking::OnePerMove] {
        let obligations = obligations_of(app, asking);
        expect(
            "a question or a reason for every rule",
            obligations.len() == app.rules.len(),
            format!("{} of {}", obligations.len(), app.rules.len()),
        );
        for (rule, wanted) in [
            ("anonymous_never_closes", false),
            ("total_not_below_zero", true),
        ] {
            let found = obligations.iter().find(|obligation| obligation.rule.as_str() == rule);
            let holds = found.is_some_and(|obligation| match &obligation.questions {
                Ok(_) => wanted,
                Err(NoQuestion::PolicyIsReadByItsOwnCheck) => !wanted,
                Err(_) => false,
            });
            expect(rule, holds, format!("{:?}", found.map(|obligation| &obligation.questions)));
        }
    }
    // A rule is one actor's when it ranges over its group's root by one binder and reads a table otherwise only by a
    // lookup written in place, keyed by as many ChildId steps over that bound id as the table is below the root: a
    // count, a sum, a binder over a child's keys alone, or any other lookup may read another actor's records (DST
    // findings 205, 206). A childless root bound once stays across actors, as before.
    let mut reaches = app.clone();
    let childless = app
        .records
        .iter()
        .find(|record| record.parent.is_none() && !app.records.iter().any(|other| other.parent.as_ref() == Some(&record.name)))
        .map(|record| record.name.clone());
    let keys_of = |record: &str| Box::new(Expr::Unary(UnaryOp::Keys, Box::new(Expr::Table(name(record)))));
    let every_of = |record: &str| Expr::Bind {
        op: BindOp::ForAll,
        over: keys_of(record),
        bound: name("id"),
        body: Box::new(Expr::Literal(Value::Bool(true))),
    };
    let count_of = |record: &str| {
        Expr::Binary(
            BinaryOp::GreaterOrEqual,
            Box::new(Expr::Unary(UnaryOp::Size, keys_of(record))),
            Box::new(Expr::Literal(Value::Int(Int::from_i128(0)))),
        )
    };
    // Order bound once as o, and its total read through a lookup: of Order by o itself or by a field of o's, of Item by
    // a child's id one step below o, by o itself or by an id two steps below, and of a table not written in place.
    let order_of = |key: Expr| Expr::Binary(BinaryOp::Get, Box::new(Expr::Table(name("Order"))), Box::new(key));
    let field_of = |of: Expr, record: &str, field: &str| Expr::Field {
        of: Box::new(of),
        record: name(record),
        field: name(field),
    };
    let every_order = |body: Expr| Expr::Bind {
        op: BindOp::ForAll,
        over: keys_of("Order"),
        bound: name("o"),
        body: Box::new(Expr::Binary(
            BinaryOp::GreaterOrEqual,
            Box::new(body),
            Box::new(Expr::Literal(Value::Int(Int::from_i128(0)))),
        )),
    };
    let own = || order_of(Expr::Bound(name("o")));
    let through_a_field = order_of(field_of(own(), "Order", "total"));
    let child_of_o = Expr::Binary(
        BinaryOp::ChildId,
        Box::new(Expr::Bound(name("o"))),
        Box::new(Expr::Literal(Value::Text("first".to_string().into()))),
    );
    let item_of_o = Expr::Binary(BinaryOp::Get, Box::new(Expr::Table(name("Item"))), Box::new(child_of_o.clone()));
    // The same lookups with the table not written in place, or with a key that is not that table's own: each may name
    // another actor's record.
    let either = Expr::If {
        condition: Box::new(Expr::Literal(Value::Bool(true))),
        then: Box::new(Expr::Table(name("Order"))),
        otherwise: Box::new(Expr::Table(name("Order"))),
    };
    let put = Expr::Put {
        map: Box::new(Expr::Table(name("Order"))),
        key: Box::new(Expr::Bound(name("o"))),
        value: Box::new(own()),
    };
    let through = |table: Expr| Expr::Binary(BinaryOp::Get, Box::new(table), Box::new(Expr::Bound(name("o"))));
    let order_by_child_id = order_of(child_of_o);
    let item_by_root_id = Expr::Binary(BinaryOp::Get, Box::new(Expr::Table(name("Item"))), Box::new(Expr::Bound(name("o"))));
    // An Item two steps below o is the child of the Order child_id(o, "x"), another order and another actor's.
    let two_steps = Expr::Binary(
        BinaryOp::ChildId,
        Box::new(Expr::Binary(
            BinaryOp::ChildId,
            Box::new(Expr::Bound(name("o"))),
            Box::new(Expr::Literal(Value::Text("x".to_string().into()))),
        )),
        Box::new(Expr::Literal(Value::Text("y".to_string().into()))),
    );
    let item_two_steps_below = Expr::Binary(BinaryOp::Get, Box::new(Expr::Table(name("Item"))), Box::new(two_steps));
    let childless_name = childless.as_ref().map_or("none", Name::as_str).to_string();
    let like = reaches.rules.first().cloned();
    for (called, holds) in [
        ("childless_bound_once", every_of(&childless_name)),
        ("childless_counted", count_of(&childless_name)),
        ("orders_bound_once", every_of("Order")),
        ("items_bound_alone", every_of("Item")),
        ("orders_by_their_own_id", every_order(field_of(own(), "Order", "total"))),
        ("orders_through_a_field", every_order(field_of(through_a_field, "Order", "total"))),
        ("items_by_a_child_id", every_order(field_of(item_of_o, "Item", "quantity"))),
        ("orders_through_a_choice", every_order(field_of(through(either), "Order", "total"))),
        ("orders_through_a_put", every_order(field_of(through(put), "Order", "total"))),
        ("orders_by_a_child_id", every_order(field_of(order_by_child_id, "Order", "total"))),
        ("items_by_the_root_id", every_order(field_of(item_by_root_id, "Item", "quantity"))),
        ("items_two_steps_below", every_order(field_of(item_two_steps_below, "Item", "quantity"))),
    ] {
        reaches.rules.extend(like.clone().map(|mut rule| {
            rule.name = name(called);
            rule.form = RuleForm::CrossRecord { holds };
            rule
        }));
    }
    expect("the whole-form fixture has a root with no children", childless.is_some(), format!("{childless:?}"));
    for (called, wanted) in [
        ("item_count", Reach::AcrossActorsUncovered),
        ("large_item_count", Reach::AcrossActorsUncovered),
        ("item_total", Reach::AcrossActorsUncovered),
        ("total_not_below_zero", Reach::OneActor),
        ("totals_and_customers", Reach::AcrossActorsUncovered),
        ("childless_bound_once", Reach::AcrossActorsUncovered),
        ("childless_counted", Reach::AcrossActorsUncovered),
        ("orders_bound_once", Reach::OneActor),
        ("items_bound_alone", Reach::AcrossActorsUncovered),
        ("orders_by_their_own_id", Reach::OneActor),
        ("orders_through_a_field", Reach::AcrossActorsUncovered),
        ("items_by_a_child_id", Reach::OneActor),
        ("orders_through_a_choice", Reach::AcrossActorsUncovered),
        ("orders_through_a_put", Reach::AcrossActorsUncovered),
        ("orders_by_a_child_id", Reach::AcrossActorsUncovered),
        ("items_by_the_root_id", Reach::AcrossActorsUncovered),
        ("items_two_steps_below", Reach::AcrossActorsUncovered),
    ] {
        let reach = reaches.rules.iter().find(|rule| rule.name.as_str() == called).map(|rule| reach_of(&reaches, rule));
        expect(called, reach == Some(wanted), format!("{reach:?}"));
    }
    // A rule that reaches another order through a field holding its id is not proven here, and so would be
    // runtime-enforced on one actor's records, where the other order is not, were it one actor's (DST findings 206).
    let through = reaches.rules.iter().find(|rule| rule.name.as_str() == "orders_through_a_field");
    let verdict = through.map(|rule| {
        verdict_of(&Facts {
            kind: RuleKind::Safety,
            reach: reach_of(&reaches, rule),
            exploration: Exploration::NoRunWithinItsBounds,
            proof: ProofOutcome::NotTried,
            assumes: Assumes::OnlyWhatTheKernelDoes,
        })
    });
    let refused = Verdict::Rejected(RefusedAs::NeedsCoordination);
    expect("a rule reaching another order through a field needs coordination", verdict == Some(refused), format!("{verdict:?}"));

    // A move's guard that asks of the caller is in the question it comes to, and a person of what no principal is
    // written as is still someone.
    let mut built = app.clone();
    for action in &mut built.actions {
        if let Some(sentence) = action.guard.first().map(|require| require.sentence.clone()) {
            action.guard.push(Require {
                condition: Expr::AgentKindIs(name("helper")),
                sentence,
            });
        }
    }
    let person_of_no_principal = || Expr::Unary(UnaryOp::PersonOf, Box::new(Expr::MakeRecord(Default::default())));
    let like = built.rules.first().cloned();
    built.rules.extend(like.map(|mut rule| {
        rule.name = name("someone_is_someone");
        rule.form = RuleForm::CrossRecord {
            holds: Expr::Binary(
                BinaryOp::Equal,
                Box::new(person_of_no_principal()),
                Box::new(person_of_no_principal()),
            ),
        };
        rule
    }));
    let obligations = obligations_of(&built, Asking::OnePerRule);
    for (rule, writes) in [("total_not_below_zero", "k_agent_kind_is"), ("someone_is_someone", "k_some")] {
        let questions = obligations.iter().find(|obligation| obligation.rule.as_str() == rule);
        let asked = questions.is_some_and(|obligation| {
            matches!(&obligation.questions, Ok(asked) if asked.iter().any(|question| question.contains(writes)))
        });
        expect(&format!("{rule}'s question says {writes}"), asked, format!("{:?}", questions.map(|q| &q.questions)));
    }

    // A machine prints the same on every run, whatever address a function has, and so does what a node holds.
    let machine = MachineFrom::<NoRecords>::machine();
    let printed = format!("{machine:?}");
    expect(
        "a machine as it prints",
        printed.contains("BundleOf") && !printed.contains("0x"),
        printed.clone(),
    );
    let holds = format!("{:?}", NodeBundles::default());
    expect("what a node holds as it prints", holds == "NodeBundles { .. }", holds.clone());

    if broken { ExitCode::FAILURE } else { ExitCode::SUCCESS }
}
