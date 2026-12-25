//! Vacuity bound checks (checks/85-vacuity-bound):
//! 1. A bound variable that holds a plain value (such as a fold accumulator/item or a table key) does not turn off
//!    decision 153 (2)'s one-value treatment for copy-only inputs elsewhere in the app, while a bound row read whole
//!    still makes the analysis unsure.
//! 2. An action past the per-rule assignment budget stops only that action (reporting it as vacuity not shown with its
//!    assignment count) and still shows vacuity for the other actions in its group, while never falsely refusing
//!    downstream unreached actions as dead.
//! 3. The verdict's typed lists of the actions not shown and skipped read back from a journaled record as its search
//!    lines name them, and a line that opens as theirs but does not read is refused.
//! 4. For a set its first search did not finish, runs a solver plans, each replayed through the step, show enabled an
//!    action that search skipped, and never refuse one: an action no state enables stays not shown, and a dead action
//!    is refused by the first search alone, with or without solvers. With none, an action past the budget stays not
//!    shown and is never called dead.
use std::fs;
use std::process::ExitCode;

use temper_admission::explore_app::AppOnTheStep;
use temper_admission::solvers::Tools;
use temper_admission::tool_lock::compare_at;
use temper_admission::vacuity::{vacuity_of, vacuity_with};
use temper_check::explorer::bounds::instance_for;
use temper_check::loader::{BundleFile, load};
use temper_check::loader_checks::Ceilings;
use temper_check::vacuity::inputs_nothing_reads;
use temper_ir::errors::SeedStepError;
use temper_ir::kinds::App;
use temper_ir::kinds::expr::{BinaryOp, BindOp, Expr, ManyOp, UnaryOp};
use temper_ir::limits::DESTINATION_DEADLINE_CEILING;
use temper_ir::values::{Name, Value};
use temper_ir::verdict_record::{
    BadVacuityLine, Basis, ModuleReviews, SkippedAction, THIS_RELEASE, VerdictKey, VerdictRecord, not_shown_line,
    skipped_line,
};
use temper_step::explore::{ExploreStep, RuleFacts, RuleKind};
use temper_step::interpret::reads_and_writes::Reads;

fn name(text: &str) -> Name {
    Name::parse(text).expect("fixture name is valid")
}

fn load_qnt(path: &str) -> Result<App, String> {
    let whole = fs::read_to_string(path).map_err(|err| format!("{path}: {err}"))?;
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

/// The solvers in this directory, each compared with the lock's row for it, as admission runs them.
fn tools_at(solvers: &str) -> Result<Tools, String> {
    let tools = Tools {
        cvc5: format!("{solvers}/cvc5"),
        z3: format!("{solvers}/z3"),
        ethos: String::new(),
        logos: String::new(),
        calculus: String::new(),
        scratch: String::new(),
    };
    for (tool, path) in [("cvc5", &tools.cvc5), ("z3", &tools.z3)] {
        compare_at(tool, path).map_err(|refusal| format!("{path}: {refusal}"))?;
    }
    Ok(tools)
}

fn main() -> ExitCode {
    let tools = match std::env::args().nth(1).map(|solvers| tools_at(&solvers)) {
        Some(Ok(tools)) => tools,
        Some(Err(err)) => {
            eprintln!("vacuity-bound: {err}");
            return ExitCode::from(2);
        }
        None => {
            eprintln!("vacuity-bound: usage: check <the solvers' directory>");
            return ExitCode::from(2);
        }
    };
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
    match vacuity_with(&group_app, Some(&tools)) {
        Ok(lines) => {
            let joined = lines.join("\n");
            // The search stops on bulk's 32,768 assignments; a run a solver plans, replayed through the step, shows it
            // enabled.
            let all_shown = lines
                .iter()
                .any(|line| line.contains("and each of 3 actions is enabled"));
            let planned = lines.iter().any(|line| {
                line.starts_with("vacuity: shown enabled by runs a solver planned, each replayed through the step")
                    && line.contains("bulk (")
            });
            check(
                "group-past-budget shows open, close and bulk enabled, bulk by a run a solver planned",
                all_shown && planned,
                joined,
            );
        }
        Err(err) => check("group-past-budget vacuity_with succeeds", false, format!("{err:?}")),
    }
    // With no solver, bulk stays not shown, with its assignments, and open and close are shown by the search.
    match vacuity_of(&group_app) {
        Ok(lines) => {
            let joined = lines.join("\n");
            let not_shown: Vec<&String> = lines
                .iter()
                .filter(|line| line.starts_with("vacuity: vacuity not shown for "))
                .collect();
            check(
                "group-past-budget with no solver keeps bulk alone not shown, never dead",
                matches!(not_shown.as_slice(), [line] if line.starts_with("vacuity: vacuity not shown for bulk: ")
                    && line.contains("32768 assignments")),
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
            // With no solver, fit, past the budget, and the moves after it stay not shown, each with its line, and none
            // is called dead.
            let all_not_shown = ["fit", "switch_on", "dim", "switch_off"].iter().all(|action| {
                lines
                    .iter()
                    .any(|line| line.starts_with(&format!("vacuity: vacuity not shown for {action}: ")))
            });
            check(
                "read-inputs still admits without falsely refusing downstream actions as dead",
                all_not_shown,
                joined,
            );
        }
        Err(err) => check("read-inputs vacuity_of succeeds", false, format!("{err:?}")),
    }
    // With solvers, a run each planned shows fit and every move after it enabled.
    match vacuity_with(&read_inputs_app, Some(&tools)) {
        Ok(lines) => {
            let joined = lines.join("\n");
            check(
                "read-inputs with solvers shows fit and every move after it enabled",
                lines.iter().any(|line| line.contains("and each of 4 actions is enabled")),
                joined,
            );
        }
        Err(err) => check("read-inputs vacuity_with succeeds", false, format!("{err:?}")),
    }

    // 3. The verdict's two vacuity lists, by kind: what vacuity_of writes reads back from a journaled record's text as
    // the actions its search lines name, no other line reads as one of them, and a line that opens as one but does not
    // read as one is refused, never dropped or read as an empty label.
    let record_of = |bounds: Vec<String>| VerdictRecord {
        key: VerdictKey {
            bundle: "00".repeat(32),
            versions: THIS_RELEASE,
        },
        refused_at: None,
        rules: Vec::new(),
        log_positions: Vec::new(),
        compared_with: None,
        basis: Basis {
            trusted_base: vec!["checks/85-vacuity-bound".to_string()],
            not_yet_proven: vec!["checks/85-vacuity-bound".to_string()],
            bounds,
            ..Basis::default()
        },
        sheet: Vec::new(),
        published: Vec::new(),
        stored: None,
        review: ModuleReviews::default(),
        modules: Vec::new(),
    };
    let journaled = |bounds: Vec<String>| {
        record_of(bounds)
            .text()
            .ok()
            .and_then(|text| VerdictRecord::read(&text))
    };
    let fixtures: [(&str, &App, Option<(Vec<String>, Vec<SkippedAction>)>); 4] = [
        ("fold-unread", &fold_app, Some((Vec::new(), Vec::new()))),
        ("split-unread", &split_app, Some((Vec::new(), Vec::new()))),
        ("group-past-budget", &group_app, Some((Vec::new(), Vec::new()))),
        ("read-inputs", &read_inputs_app, None),
    ];
    for (fixture, app, expected) in fixtures {
        let lines = match vacuity_with(app, Some(&tools)) {
            Ok(lines) => lines,
            Err(err) => {
                check(
                    &format!("{fixture} vacuity_with succeeds for its lists"),
                    false,
                    format!("{err:?}"),
                );
                continue;
            }
        };
        let joined = lines.join("\n");
        // The actions the search lines name, as they said it before the lists were written.
        let searched: Vec<String> = lines
            .iter()
            .filter_map(|line| line.strip_prefix("vacuity: vacuity not shown for "))
            .filter_map(|rest| rest.split_once(": its search stopped at its budget"))
            .map(|(action, _)| action.to_string())
            .collect();
        let Some(record) = journaled(lines.clone()) else {
            check(&format!("{fixture} record reads back from its text"), false, joined);
            continue;
        };
        let (not_shown, skipped) = (record.not_shown(), record.skipped());
        check(
            &format!("{fixture} not-shown list reads back as the actions its search lines name"),
            not_shown.as_ref() == Ok(&searched),
            format!("read {not_shown:?}, the search lines name {searched:?}\n{joined}"),
        );
        let skipped_are_not_shown = skipped
            .as_ref()
            .is_ok_and(|skipped| skipped.iter().all(|one| searched.contains(&one.action)));
        check(
            &format!("{fixture} each skipped action is one not shown"),
            skipped_are_not_shown,
            format!("read {skipped:?}, the search lines name {searched:?}\n{joined}"),
        );
        if let Some((want_not_shown, want_skipped)) = expected {
            check(
                &format!("{fixture} lists are {want_not_shown:?} and {want_skipped:?}"),
                not_shown.as_ref() == Ok(&want_not_shown) && skipped.as_ref() == Ok(&want_skipped),
                format!("read {not_shown:?} and {skipped:?}\n{joined}"),
            );
        }
        // Only the two lists' writers write a line opening as theirs: as many such lines as the lists hold.
        let list_lines = lines
            .iter()
            .filter(|line| line.starts_with("vacuity: not-shown ") || line.starts_with("vacuity: skipped "))
            .count();
        let held = not_shown.as_ref().map_or(0, Vec::len) + skipped.as_ref().map_or(0, Vec::len);
        check(
            &format!("{fixture} no other line opens as a list's line"),
            list_lines == held,
            format!("{list_lines} lines open as a list's, the lists hold {held}\n{joined}"),
        );
    }
    let uncountable = SkippedAction {
        action: "add of Task".to_string(),
        assignments: None,
    };
    let read_uncountable = journaled(vec![skipped_line(&uncountable), not_shown_line("add of Task")]);
    check(
        "a skipped action past 64 bits and a label of words read back",
        read_uncountable.as_ref().map(VerdictRecord::skipped) == Some(Ok(vec![uncountable.clone()]))
            && read_uncountable.as_ref().map(VerdictRecord::not_shown) == Some(Ok(vec!["add of Task".to_string()])),
        format!("{read_uncountable:?}"),
    );
    let empty_label = "vacuity: not-shown ";
    let read_empty = record_of(vec![empty_label.to_string()]).not_shown();
    check(
        &format!("not-shown line {empty_label:?} is refused"),
        read_empty
            == Err(BadVacuityLine {
                line: empty_label.to_string(),
            }),
        format!("{read_empty:?}"),
    );
    for bad in [
        "vacuity: skipped bulk",
        "vacuity: skipped bulk many",
        "vacuity: skipped  32768",
        "vacuity: skipped bulk -1",
    ] {
        let read = record_of(vec![bad.to_string()]).skipped();
        check(
            &format!("skipped line {bad:?} is refused"),
            read == Err(BadVacuityLine { line: bad.to_string() }),
            format!("{read:?}"),
        );
    }

    // 4. Planned runs (item 1 of t-v2-admission-search-drops-over-budget): for a set the search did not finish, a run a
    // solver plans, replayed through the step, shows enabled an action the search skipped, while an action no state
    // enables stays not shown and admitted, never refused; a set the search finished refuses as it did.
    let tray_app = match load_qnt("checks/vacuity-bound/sum-past-budget.qnt") {
        Ok(app) => app,
        Err(err) => {
            eprintln!("vacuity-bound: {err}");
            return ExitCode::from(2);
        }
    };
    match vacuity_with(&tray_app, Some(&tools)) {
        Ok(lines) => {
            let record = journaled(lines.clone());
            let lists = record.as_ref().map(|record| (record.not_shown(), record.skipped()));
            check(
                "sum-past-budget shows pick enabled and keeps stuck not shown, admitted",
                lists == Some((Ok(vec!["stuck".to_string()]), Ok(Vec::new()))),
                format!("read {lists:?}\n{}", lines.join("\n")),
            );
        }
        Err(err) => check(
            "sum-past-budget shows pick enabled and keeps stuck not shown, admitted",
            false,
            format!("refused: {err:?}"),
        ),
    }
    let lamp_app = match load_qnt("checks/vacuity-and-seeds/dead-action.qnt") {
        Ok(app) => app,
        Err(err) => {
            eprintln!("vacuity-bound: {err}");
            return ExitCode::from(2);
        }
    };
    for (with, refused) in [
        ("no solver", vacuity_of(&lamp_app)),
        ("solvers", vacuity_with(&lamp_app, Some(&tools))),
    ] {
        let dim_refused = matches!(
            &refused,
            Err(SeedStepError::NeverEnabled { action: Some(action), search, .. })
                if action.as_str() == "dim" && search.iter().any(|line| line.contains("the actions of Lamp"))
        );
        check(
            &format!("dead-action is refused for dim by the search alone, with {with}"),
            dim_refused,
            format!("{refused:?}"),
        );
    }

    if broken { ExitCode::FAILURE } else { ExitCode::SUCCESS }
}
