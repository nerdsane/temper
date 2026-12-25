//! How far a rule reaches, under `checks/43-rule-reach`, each held to the reach it reads as. A verdict rests on
//! it: a rule not proven is runtime-enforced on one actor's records, or refused as needing coordination where it may
//! read another's (S-VERIFY-03, S-VERIFY-06). The script builds this against v2's crates.
//! Exit 1 means a promise is broken, and exit 2 means this could not run.
use std::fs;
use std::process::ExitCode;

use temper_check::checker::verdict::{Assumes, Exploration, Facts, ProofOutcome, Reach, RefusedAs, RuleKind, Verdict, verdict_of};
use temper_check::loader::{BundleFile, load};
use temper_check::loader_checks::Ceilings;
use temper_check::obligation::reach_of;
use temper_ir::kinds::expr::{BinaryOp, BindOp, Expr, UnaryOp};
use temper_ir::kinds::rule::RuleForm;
use temper_ir::limits::Milliseconds;
use temper_ir::values::{Int, Name, Value};

fn name(text: &str) -> Name {
    Name::parse(text).expect("a fixture's name is a name")
}

fn main() -> ExitCode {
    let mut broken = false;
    let mut expect = |what: &str, holds: bool, said: String| {
        if !holds {
            println!("rule-reach: {what}: {said}");
            broken = true;
        }
    };

    // The app of every form that checks/49-paths-nothing-else-runs reads as the solver's questions.
    let bundle: Vec<BundleFile> = ["shop.qnt", "score.rs", "charge.rs", "paid_verify.rs"]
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
        eprintln!("rule-reach: the whole-form fixture did not load");
        return ExitCode::from(2);
    };
    let app = &admitted.ir;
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

    if broken {
        return ExitCode::from(1);
    }
    println!("rule-reach: each rule reaches as far as it reads");
    ExitCode::SUCCESS
}
