//! Vacuity bound checks (checks/85-vacuity-bound):
//! 1. A bound variable that holds a plain value (such as a fold accumulator/item or a table key) does not turn off
//!    decision 153 (2)'s one-value treatment for copy-only inputs elsewhere in the app, while a bound row read whole
//!    still makes the analysis unsure.
//! 2. An action past the per-rule assignment budget stops only that action (reporting it as vacuity not shown with its
//!    assignment count) and still shows vacuity for the other actions in its group, while never falsely refusing
//!    downstream unreached actions as dead.
use std::fs;
use std::process::ExitCode;

use temper_admission::explore_app::AppOnTheStep;
use temper_admission::vacuity::vacuity_of;
use temper_check::explorer::bounds::instance_for;
use temper_check::loader::{BundleFile, generate_marked_part, load};
use temper_check::loader_checks::Ceilings;
use temper_check::vacuity::inputs_nothing_reads;
use temper_ir::kinds::App;
use temper_ir::kinds::expr::{BinaryOp, BindOp, Expr, ManyOp, UnaryOp};
use temper_ir::limits::DESTINATION_DEADLINE_CEILING;
use temper_ir::values::{Name, Value};
use temper_step::explore::{ExploreStep, RuleFacts, RuleKind};
use temper_step::interpret::reads_and_writes::Reads;

fn name(text: &str) -> Name {
    Name::parse(text).expect("fixture name is valid")
}

fn load_qnt(path: &str) -> Result<App, String> {
    let raw = fs::read_to_string(path).map_err(|err| format!("{path}: {err}"))?;
    let whole = generate_marked_part(&raw).map_err(|err| format!("{path}: generate_marked_part: {err:?}"))?;
    let files = [BundleFile {
        path: "spec.qnt".to_string(),
        text: whole,
    }];
    let ceilings = Ceilings {
        destination_deadline: DESTINATION_DEADLINE_CEILING.value(),
    };
    load(&files, &ceilings)
        .map(|admitted| admitted.ir)
        .map_err(|err| format!("{path}: load: {err:?}"))
}

fn main() -> ExitCode {
    let mut broken = false;
    let mut check = |what: &str, holds: bool, detail: String| {
        if holds {
            println!("vacuity-bound: {what}: ok");
        } else {
            println!("vacuity-bound: {what}: FAILED: {detail}");
            broken = true;
        }
    };

    // 1. Defect 1: unrelated foldl must not disable one-value treatment for copy-only inputs.
    let fold_app = match load_qnt("checks/vacuity-bound/fold-unread.qnt") {
        Ok(app) => app,
        Err(err) => {
            eprintln!("vacuity-bound: {err}");
            return ExitCode::from(2);
        }
    };
    let unread = inputs_nothing_reads(&fold_app);
    let has_bytes = unread.contains(&(name("Sensor"), name("report"), name("bytes")));
    let has_digest = unread.contains(&(name("Sensor"), name("report"), name("digest")));
    check(
        "fold-unread inputs_nothing_reads finds bytes and digest",
        has_bytes && has_digest,
        format!("got {unread:?}"),
    );

    let step = AppOnTheStep::trying_one_value_of(fold_app.clone());
    let facts = step.facts();
    let sensor_type = facts
        .record_types
        .iter()
        .position(|record| record == "Sensor")
        .expect("Sensor record exists");
    let instance = instance_for(
        &facts,
        &RuleFacts {
            name: "Sensor".to_string(),
            kind: RuleKind::Safety,
            mentions: vec![sensor_type],
            compares: Vec::new(),
            at_least: 0,
        },
    );
    let count_for = |label: &str| {
        facts
            .inputs
            .iter()
            .position(|input| input.name == label)
            .map(|idx| instance.how_many_values_of(idx))
    };
    let bytes_values = count_for("bytes of report");
    let digest_values = count_for("digest of report");
    check(
        "fold-unread bytes and digest each get one value",
        bytes_values == Some(1) && digest_values == Some(1),
        format!("bytes={bytes_values:?}, digest={digest_values:?}"),
    );

    match vacuity_of(&fold_app) {
        Ok(lines) => {
            let joined = lines.join("\n");
            let one_value_line = lines.iter().any(|line| {
                line.contains("one value tried")
                    && line.contains("bytes of report")
                    && line.contains("digest of report")
            });
            check(
                "fold-unread vacuity_of reports one-value treatment and all actions enabled",
                one_value_line && lines.iter().any(|line| line.contains("each of 4 actions is enabled")),
                joined,
            );
        }
        Err(err) => check("fold-unread vacuity_of succeeds", false, format!("{err:?}")),
    }

    // Soundness checks on Reads::of:
    // (a) A bound key from Table.keys() used in Table.get(k).field is not a whole-row read.
    let key_exists = Expr::Bind {
        op: BindOp::Exists,
        over: Box::new(Expr::Unary(UnaryOp::Keys, Box::new(Expr::Table(name("Sensor"))))),
        bound: name("k"),
        body: Box::new(Expr::Field {
            of: Box::new(Expr::Binary(
                BinaryOp::Get,
                Box::new(Expr::Table(name("Sensor"))),
                Box::new(Expr::Bound(name("k"))),
            )),
            record: name("Sensor"),
            field: name("ok"),
        }),
    };
    let key_reads = Reads::of([&key_exists]);
    check(
        "bound table key in keys().exists(k => table.get(k).field) is not bound_whole",
        !key_reads.bound_whole,
        format!("got {key_reads:?}"),
    );

    // (b) A bound row (from MakeSet([This])) read whole MUST stay bound_whole = true.
    let bound_row_whole = Expr::Bind {
        op: BindOp::Exists,
        over: Box::new(Expr::Many(ManyOp::MakeSet, vec![Expr::This])),
        bound: name("r"),
        body: Box::new(Expr::Binary(
            BinaryOp::Equal,
            Box::new(Expr::Bound(name("r"))),
            Box::new(Expr::Bound(name("r"))),
        )),
    };
    let row_reads = Reads::of([&bound_row_whole]);
    check(
        "bound row from MakeSet([This]) read whole stays bound_whole",
        row_reads.bound_whole,
        format!("got {row_reads:?}"),
    );

    // (c) An unbound Expr::Bound(_) (unknown origin) MUST stay bound_whole = true.
    let unknown_bound = Expr::Bound(name("mystery"));
    let unknown_reads = Reads::of([&unknown_bound]);
    check(
        "unbound Expr::Bound stays bound_whole (sound default)",
        unknown_reads.bound_whole,
        format!("got {unknown_reads:?}"),
    );

    // (d) keys() of a map keyed by a row MUST stay bound_whole = true, while keys() of a plain map stays plain.
    let row_keyed_map = Expr::Bind {
        op: BindOp::Exists,
        over: Box::new(Expr::Unary(
            UnaryOp::Keys,
            Box::new(Expr::MakeMap(vec![(Expr::This, Expr::Literal(Value::Bool(true)))])),
        )),
        bound: name("r"),
        body: Box::new(Expr::Binary(
            BinaryOp::Equal,
            Box::new(Expr::Bound(name("r"))),
            Box::new(Expr::Bound(name("r"))),
        )),
    };
    let row_key_reads = Reads::of([&row_keyed_map]);
    check(
        "keys() of row-keyed map stays bound_whole",
        row_key_reads.bound_whole,
        format!("got {row_key_reads:?}"),
    );

    let plain_keyed_map = Expr::Bind {
        op: BindOp::Exists,
        over: Box::new(Expr::Unary(
            UnaryOp::Keys,
            Box::new(Expr::MakeMap(vec![(
                Expr::Literal(Value::Bool(true)),
                Expr::Literal(Value::Bool(false)),
            )])),
        )),
        bound: name("k"),
        body: Box::new(Expr::Binary(
            BinaryOp::Equal,
            Box::new(Expr::Bound(name("k"))),
            Box::new(Expr::Literal(Value::Bool(true))),
        )),
    };
    let plain_key_reads = Reads::of([&plain_keyed_map]);
    check(
        "keys() of plain-keyed map is not bound_whole",
        !plain_key_reads.bound_whole,
        format!("got {plain_key_reads:?}"),
    );

    // 1b. P1 soundness: an input computed with in a set (e.g. `share: t.total / i.parts` where nothing reads `share`)
    // must NOT be treated as copy-only, or one-value (0) would divide by zero and falsely refuse `split` as NeverEnabled.
    let split_app = match load_qnt("checks/vacuity-bound/split-unread.qnt") {
        Ok(app) => app,
        Err(err) => {
            eprintln!("vacuity-bound: {err}");
            return ExitCode::from(2);
        }
    };
    let split_unread = inputs_nothing_reads(&split_app);
    check(
        "split-unread does not treat computed-with input parts as copy-only",
        !split_unread.contains(&(name("Pool"), name("split"), name("parts"))),
        format!("got {split_unread:?}"),
    );
    match vacuity_of(&split_app) {
        Ok(lines) => {
            let joined = lines.join("\n");
            check(
                "split-unread vacuity_of admits Pool.split as enabled",
                lines.iter().any(|line| line.contains("each of 4 actions is enabled")),
                joined,
            );
        }
        Err(err) => check(
            "split-unread vacuity_of admits Pool.split as enabled",
            false,
            format!("{err:?}"),
        ),
    }

    // 2. Defect 2: one over-budget action in a group must not hide vacuity of small actions in the same group.
    let group_app = match load_qnt("checks/vacuity-bound/group-past-budget.qnt") {
        Ok(app) => app,
        Err(err) => {
            eprintln!("vacuity-bound: {err}");
            return ExitCode::from(2);
        }
    };
    match vacuity_of(&group_app) {
        Ok(lines) => {
            let joined = lines.join("\n");
            let only_one_not_shown = lines
                .iter()
                .any(|line| line.contains("of 3 actions, 1 were not shown enabled or dead"));
            let bulk_reported = lines
                .iter()
                .any(|line| line.contains("vacuity not shown for bulk") && line.contains("32768 assignments"));
            let open_shown = !lines.iter().any(|line| line.contains("vacuity not shown for open"));
            let close_shown = !lines.iter().any(|line| line.contains("vacuity not shown for close"));
            check(
                "group-past-budget shows open and close enabled and reports bulk with 32768 assignments",
                only_one_not_shown && bulk_reported && open_shown && close_shown,
                joined,
            );
        }
        Err(err) => check("group-past-budget vacuity_of succeeds", false, format!("{err:?}")),
    }

    // Soundness check for Defect 2: when the over-budget action is the only FirstMove (read-inputs.qnt),
    // downstream unreached actions must stay not_shown and must NOT be falsely refused as dead.
    let read_inputs_app = match load_qnt("checks/vacuity-and-seeds/read-inputs.qnt") {
        Ok(app) => app,
        Err(err) => {
            eprintln!("vacuity-bound: {err}");
            return ExitCode::from(2);
        }
    };
    match vacuity_of(&read_inputs_app) {
        Ok(lines) => {
            let joined = lines.join("\n");
            let fit_not_shown = lines
                .iter()
                .any(|line| line.contains("vacuity not shown for fit: its search stopped at its budget:"));
            check(
                "read-inputs still admits without falsely refusing downstream actions as dead",
                fit_not_shown,
                joined,
            );
        }
        Err(err) => check("read-inputs vacuity_of succeeds", false, format!("{err:?}")),
    }

    if broken { ExitCode::FAILURE } else { ExitCode::SUCCESS }
}
