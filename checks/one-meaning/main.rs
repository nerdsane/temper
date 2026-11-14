//! `checks/49-one-meaning` (S-VERIFY-05), what can't run inside a scenario, whose binary takes nothing from the OS but its
//! arguments and exit code:
//!
//! - An app in the IR with every operation of the value trait, and each way a move stops, runs through v2's step
//!   over values and v2's step over solver terms: the invariant's comparison must hold on each, and must fail on the
//!   same moves when the program serves a table that means something else.
//! - The evaluator against an actual solver, on the terms of those moves (`solver.rs`).
//! - The official Quint simulator against the step, and against the fixture's key (`quint.rs`).
//! - Each path admission's search reports on those apps, as a Quint test (`paths.rs`).
//! - Ethos and Logos on the proofs the install checks' rule step stores for them (`proofs.rs`).
//!
//! The script builds this against v2's crates. Exit 1 is a broken promise, and exit 2 a run that could not tell.

mod app;
mod itf;
mod paths;
mod proofs;
mod quint;
mod solver;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::process::{Command, ExitCode};

use temper_admission::explore_app::{AppMove, AppOnTheStep, Pick, slot_id};
use temper_admission::solvers::Tools;
use temper_check::evaluator::Evaluator;
use temper_check::explorer::replay::replay;
use temper_check::explorer::report::Defect;
use temper_check::loader::{BundleFile, generate_marked_part, load};
use temper_check::loader_checks::Ceilings;
use temper_check::obligation::on_terms::move_over_terms;
use temper_check::one_meaning::{Disagreement, compare_move, values_of_the_move};
use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Effect, FollowOn, Target};
use temper_ir::kinds::expr::Expr;
use temper_ir::kinds::principal::{CallerKind, Cause, Principal};
use temper_ir::kinds::record::STAMP_NAMES;
use temper_ir::limits::DESTINATION_DEADLINE_CEILING;
use temper_ir::values::{Int, Name, OpaqueId, Value};
use temper_quint::library::TEXT as LIBRARY;
use temper_step::explore::{ExploreStep, InputValues, Instance, RecordSlots};
use temper_step::interpret::{Decided, Refusal};
use temper_step::{ActorRecords, Move, StepOutcome, TransitionTable, step};

use app::{CHILD, RECORD, STORED_ID, TOO_BIG, a_move, expected, name, records_before, someone, the_app};
use paths::{PathTally, reported_paths_as_tests};
use proofs::{ProofTally, stored_proofs_through_the_judges};

fn plain_person() -> Principal {
    Principal::verified(CallerKind::Person, OpaqueId::new("a-person".to_owned()), None)
}

fn nobody() -> Principal {
    Principal::verified(CallerKind::Anonymous, OpaqueId::new("nobody".to_owned()), None)
}

/// Every action of the app under each kind of caller and cause that tells moves apart.
fn every_move(table: &TransitionTable) -> Vec<Move> {
    let mut moves = Vec::new();
    for action in &table.app().actions {
        let schema = &action.input;
        let named = action.name.as_str();
        moves.push(a_move(named, STORED_ID, someone(), Cause::Request, schema));
        moves.push(a_move(named, STORED_ID, plain_person(), Cause::TimerFire, schema));
        moves.push(a_move(named, STORED_ID, nobody(), Cause::Message, schema));
        moves.push(a_move(named, "absent", someone(), Cause::Request, schema));
    }
    let schema = &table.app().actions[0].input;
    moves.push(a_move("no_such_action", STORED_ID, someone(), Cause::Request, schema));
    moves
}

/// The first part: each move's two readings agree, and what each case is said to come to, it comes to.
fn every_operation_agrees(table: &TransitionTable, broken: &mut Vec<String>) {
    let before = records_before();
    for one in every_move(table) {
        let outcome = step(table, &before, &one);
        // Past what a term can hold there is no second reading, and that must never pass for one that agreed.
        if one.action.as_str() == TOO_BIG {
            if one.record.as_str() == STORED_ID
                && one.cause == Cause::Request
                && compare_move(table, &before, &one, &outcome) != Err(Disagreement::NoAnswer)
            {
                broken.push("a term too big to be one must come to no answer".to_owned());
            }
            continue;
        }
        if let Err(parted) = compare_move(table, &before, &one, &outcome) {
            broken.push(format!(
                "{} on {} as {:?}, {:?}: the two readings parted: {parted:?}, over values {}",
                one.action.as_str(),
                one.record.as_str(),
                one.principal.kind(),
                one.cause,
                summary(&outcome)
            ));
        }
    }
    let (applied, refused) = expected();
    for action in &table.app().actions {
        let named = action.name.as_str();
        let one = a_move(named, STORED_ID, someone(), Cause::Request, &action.input);
        let outcome = step(table, &before, &one);
        let applies = matches!(outcome, StepOutcome::Applied(_));
        if applied.contains(named) && !applies {
            broken.push(format!("{named}: this case should apply: {}", summary(&outcome)));
        }
        if refused.contains(named) && applies {
            broken.push(format!("{named}: this case should be refused"));
        }
    }
    let fresh = table
        .app()
        .action(&name(RECORD), &name("make"))
        .map(|action| a_move("make", "fresh", someone(), Cause::Request, &action.input));
    if let Some(one) = fresh {
        let outcome = step(table, &ActorRecords::new(), &one);
        if !matches!(outcome, StepOutcome::Applied(_)) {
            broken.push(format!("a first move should apply: {}", summary(&outcome)));
        }
        if let Err(parted) = compare_move(table, &ActorRecords::new(), &one, &outcome) {
            broken.push(format!("a first move: the two readings parted: {parted:?}"));
        }
    }
}

fn summary(outcome: &StepOutcome) -> String {
    match outcome {
        StepOutcome::Applied(_) => "applied".to_owned(),
        StepOutcome::Refused(refused) => format!("refused: {:?}", refused.refusal),
    }
}

/// The app with one action's effects or follow-ons changed, which is a second meaning of it.
fn with_action(change: impl FnOnce(&mut Action), named: &str) -> TransitionTable {
    let mut app = the_app();
    let action = app
        .actions
        .iter_mut()
        .find(|action| action.name.as_str() == named)
        .expect("the fixture has this action");
    change(action);
    TransitionTable::new(app)
}

/// The comparison has to fail where the program serves a table that means something else, in each way it can.
fn a_second_meaning_is_seen(as_written: &TransitionTable, broken: &mut Vec<String>) {
    let other_value = |action: &mut Action| {
        action.effects = vec![Effect::Set {
            on: Target::This,
            field: name("out"),
            value: Expr::Literal(Value::Int(Int::from_i128(123))),
        }];
    };
    let no_guard = |action: &mut Action| action.guard.clear();
    let a_guard = |action: &mut Action| {
        action.guard = vec![temper_ir::kinds::action::Require {
            condition: Expr::Literal(Value::Bool(false)),
            sentence: temper_ir::kinds::Sentence("no".to_owned().into()),
        }];
    };
    let other_follow_on = |action: &mut Action| {
        action.follow_ons = vec![FollowOn::CancelTimer {
            timer: name("each_day"),
        }];
    };
    let cases: [(&str, TransitionTable, &dyn Fn(&Disagreement) -> bool); 4] = [
        ("subtract", with_action(other_value, "subtract"), &|parted| {
            matches!(parted, Disagreement::NextRecords { .. })
        }),
        ("guard_refuses", with_action(no_guard, "guard_refuses"), &|parted| {
            *parted
                == Disagreement::Decision {
                    applied_over_values: true,
                }
        }),
        ("add", with_action(a_guard, "add"), &|parted| {
            *parted
                == Disagreement::Decision {
                    applied_over_values: false,
                }
        }),
        ("intent", with_action(other_follow_on, "intent"), &|parted| {
            *parted == Disagreement::FollowOns
        }),
    ];
    let before = records_before();
    for (named, served, parted_as) in cases {
        let action = as_written
            .app()
            .action(&name(RECORD), &name(named))
            .expect("the fixture has this action");
        let one = a_move(named, STORED_ID, someone(), Cause::Request, &action.input);
        let outcome = step(&served, &before, &one);
        match compare_move(as_written, &before, &one, &outcome) {
            Err(parted) if parted_as(&parted) => {}
            said => broken.push(format!("{named}: a second meaning came to {said:?}")),
        }
    }
}

/// The second part: what the evaluator says of each term, a solver must find it can't be otherwise.
fn evaluator_against_a_solver(
    table: &TransitionTable,
    solver_path: &str,
    broken: &mut Vec<String>,
) -> Result<(), String> {
    let before = records_before();
    let mut questions = Vec::new();
    let mut left_out = 0_u64;
    for action in &table.app().actions {
        if action.name.as_str() == TOO_BIG {
            continue;
        }
        let one = a_move(
            action.name.as_str(),
            STORED_ID,
            someone(),
            Cause::Request,
            &action.input,
        );
        let tables = before.tables_for_group(table.app(), &action.record);
        let over_terms = move_over_terms(table, action, tables.keys()).map_err(|why| format!("{why:?}"))?;
        let id = Value::Id {
            record: action.record.clone(),
            id: one.record.clone(),
        };
        let side = &over_terms.side;
        let assigned = values_of_the_move(&over_terms, &tables, &one, id);
        let mut reader = Evaluator::new(side.terms(), side.definitions(), assigned.clone());
        let mut terms: Vec<(String, _)> = side
            .conditions()
            .iter()
            .enumerate()
            .map(|(place, term)| (format!("{}, condition {place}", action.name.as_str()), *term))
            .collect();
        if let Ok(Decided::Applied(moved)) = &over_terms.decided {
            for (record, term) in &moved.next {
                terms.push((format!("{}, next {}", action.name.as_str(), record.as_str()), *term));
            }
        }
        for (what, term) in terms {
            let asked = solver::question_of(what, side.terms(), side.definitions(), &assigned, &mut reader, term);
            match asked {
                Some(question) => questions.push(question),
                None => left_out = left_out.saturating_add(1),
            }
        }
    }
    if questions.is_empty() {
        return Err("the sample holds no term".to_owned());
    }
    let said = solver::ask(solver_path, &questions)?;
    println!(
        "one-meaning: the evaluator and Z3 on {} terms, and {left_out} that hold what a solver is told nothing of",
        questions.len()
    );
    if said.len() != questions.len() {
        return Err(format!(
            "Z3 answered {} of {} questions: {}",
            said.len(),
            questions.len(),
            said.iter()
                .filter(|line| line.contains("error"))
                .cloned()
                .collect::<Vec<_>>()
                .join("; ")
        ));
    }
    for (question, answer) in questions.iter().zip(said) {
        if answer != "true" {
            broken.push(format!(
                "{}: Z3 says {answer} of what the evaluator said",
                question.what
            ));
        }
    }
    // That it can say otherwise: a value none of these is.
    let not_so = solver::Question {
        what: "a term that is not what is asked".to_owned(),
        text: "(check-sat)\n(eval (= (number_of (of_number 1)) 2))\n".to_owned(),
    };
    if solver::ask(solver_path, &[not_so])? != ["false"] {
        broken.push("Z3's evaluation does not say false of what is false".to_owned());
    }
    Ok(())
}

fn between_the_quotes(path: &Path) -> Result<String, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let start = text
        .find("r#\"")
        .ok_or_else(|| format!("{}: no text in it", path.display()))?;
    let held = &text[start + 3..];
    let end = held
        .find("\"#")
        .ok_or_else(|| format!("{}: its text does not end", path.display()))?;
    Ok(held[..end].to_owned())
}

/// The third part: the fixture through Quint, against the key and against the step.
fn quint_against_the_fixture(
    fixtures: &Path,
    scratch: &Path,
    tools: &Tools,
    tallies: &mut (PathTally, ProofTally),
    broken: &mut Vec<String>,
) -> Result<(), String> {
    let spec = between_the_quotes(&fixtures.join("fixture_app.rs"))?;
    let key = between_the_quotes(&fixtures.join("fixture_key.rs"))?;
    let files = [BundleFile {
        path: "fixture.qnt".to_owned(),
        text: spec.clone(),
    }];
    let ceilings = Ceilings {
        destination_deadline: DESTINATION_DEADLINE_CEILING.value(),
    };
    let admitted = load(&files, &ceilings).map_err(|why| format!("the fixture does not load: {why:?}"))?;
    let lines = quint::key_lines(&key);
    explorer_against_the_key(admitted.ir.clone(), &lines, broken)?;
    let table = TransitionTable::new(admitted.ir);
    let dir = scratch.join("fixture");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;

    // Which rule the step refuses a line for, reading the list as the key's own order runs it.
    let mut rules: BTreeMap<usize, String> = BTreeMap::new();
    let mut records = ActorRecords::new();
    for (index, line) in lines.iter().enumerate() {
        let Some(action) = table.app().action(&name("Counter"), &name(&line.action)) else {
            continue;
        };
        let value = match &line.input {
            Some((key, value)) => match value.parse::<i128>() {
                Ok(number) => vec![(key.clone(), Value::Int(Int::from_i128(number)))],
                Err(_) => continue,
            },
            None => vec![],
        };
        let server = temper_ir::schema::ServerValues {
            principal: plain_person(),
            commit_time: temper_ir::values::Time(Int::from_i128(0)),
            stored_bytes: None,
        };
        let Ok(input) = action.input.check_request(&value, &server) else {
            continue;
        };
        let one = Move {
            set: action.record.clone(),
            action: action.name.clone(),
            record: OpaqueId::new("r0".to_owned()),
            input,
            now: server.commit_time.clone(),
            principal: plain_person(),
            cause: Cause::Request,
        };
        match step(&table, &records, &one) {
            StepOutcome::Applied(moved) => records = moved.next_records().clone(),
            StepOutcome::Refused(refused) => {
                if let Refusal::RuleBroken { rule, .. } = refused.refusal {
                    rules.insert(index, rule.as_str().to_owned());
                }
            }
        }
    }
    let broken_rule = |index: usize| rules.get(&index).cloned();
    let against = quint::fixture_against_the_key(&dir, LIBRARY, &spec, &key, &broken_rule)?;
    println!(
        "one-meaning: the official Quint simulator read the key's {} lines it can be asked",
        lines.len().saturating_sub(2)
    );
    broken.extend(against);

    traces_against_the_step(&dir, "fixture.qnt", "fixture", &spec, &table, broken)?;
    reported_paths_as_tests(&dir, "fixture.qnt", "fixture", &spec, table.app(), &mut tallies.0)?;
    stored_proofs_through_the_judges("fixture.qnt", table.app(), tools, &mut tallies.1)
}

/// Random traces of one file through the step.
fn traces_against_the_step(
    dir: &Path,
    file: &str,
    main: &str,
    spec: &str,
    table: &TransitionTable,
    broken: &mut Vec<String>,
) -> Result<(), String> {
    fs::write(dir.join(file), spec).map_err(|e| e.to_string())?;
    let tables = quint::tables_of(spec);
    let mut tally = quint::TraceTally::default();
    let traces = quint::traces(dir, file, main, 300, 1)?;
    let count = traces.len();
    for trace in &traces {
        if quint::replay_trace(table, &tables, trace, &mut tally).is_none() {
            return Err(format!("a trace of {file} does not read as the app's types say"));
        }
    }
    if tally.moves == 0 {
        return Err(format!("the traces of {file} hold no move"));
    }
    println!(
        "one-meaning: {count} traces of {file} on Quint's TypeScript backend, {} moves through the step, {} stopping at a rule's check and {} at what only the kernel gives",
        tally.moves, tally.stopped_at_a_rule, tally.stopped_at_what_cant_be_asked
    );
    broken.extend(tally.broken);
    Ok(())
}

/// An app its author left for the generator to finish, as an authoring tool finishes it before it proposes one. A file with
/// a part already written stands as it is, so what the loader refuses of it, it still refuses.
fn with_its_generated_part(spec: &str) -> Option<String> {
    let lines: Vec<&str> = spec.lines().collect();
    let left_empty = lines
        .windows(2)
        .any(|pair| pair[0].trim() == "// temper:generated begin" && pair[1].trim() == "// temper:generated end");
    let has_no_part = !spec.contains("// temper:generated begin");
    if left_empty || has_no_part {
        generate_marked_part(spec).ok()
    } else {
        None
    }
}

/// Every Quint file in the tree an app loads from, beside the fixture: the module last in it is what its wrapper steps.
fn every_other_app_in_the_tree(
    scratch: &Path,
    tools: &Tools,
    tallies: &mut (PathTally, ProofTally),
    broken: &mut Vec<String>,
) -> Result<(), String> {
    let listed = Command::new("git")
        .args(["ls-files", "*.qnt"])
        .output()
        .map_err(|e| format!("git: {e}"))?;
    let listed = String::from_utf8_lossy(&listed.stdout).into_owned();
    let ceilings = Ceilings {
        destination_deadline: DESTINATION_DEADLINE_CEILING.value(),
    };
    for (place, path) in listed.lines().enumerate() {
        let spec = fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
        let finished = with_its_generated_part(&spec);
        let wrote_its_part = finished.is_some();
        let spec = finished.unwrap_or(spec);
        let files = [BundleFile {
            path: "app.qnt".to_owned(),
            text: spec.clone(),
        }];
        let Ok(admitted) = load(&files, &ceilings) else {
            continue;
        };
        let last_module = spec.lines().filter_map(|line| line.strip_prefix("module ")).last();
        let main = last_module.and_then(|line| line.split_whitespace().next());
        let main = main.ok_or_else(|| format!("{path} has no module"))?;
        let dir = scratch.join(format!("app_{place}"));
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        fs::write(dir.join("temper.qnt"), LIBRARY).map_err(|e| e.to_string())?;
        let table = TransitionTable::new(admitted.ir);
        println!("one-meaning: {path}");
        // A file that stands as an author wrote it. The others' traces are `checks/49-quint-walks-the-step`'s, which reads
        // what a caller with no person comes to, and what only the kernel gives.
        if !wrote_its_part {
            traces_against_the_step(&dir, "app.qnt", main, &spec, &table, broken)?;
        }
        reported_paths_as_tests(&dir, "app.qnt", main, &spec, table.app(), &mut tallies.0)?;
        stored_proofs_through_the_judges(path, table.app(), tools, &mut tallies.1)?;
    }
    Ok(())
}

/// The paths' comparison has to fail where Quint reads the app otherwise than the explorer did: here the explorer reads a
/// lamp's mending as written, and Quint a line that leaves its `exp` alone, so the run that breaks `exp_stays_zero` is no
/// such run to Quint.
fn a_path_fails_where_quint_reads_otherwise(scratch: &Path, broken: &mut Vec<String>) -> Result<(), String> {
    let path = "checks/explorer/gate_apps/lamps.qnt";
    let spec = fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    let spec = generate_marked_part(&spec).map_err(|why| format!("{path}: {why:?}"))?;
    let (line, changed) = ("status: Off, exp: 1 }", "status: Off, exp: 0 }");
    if !spec.contains(line) {
        return Err(format!("{path} no longer holds {line}"));
    }
    let files = [BundleFile {
        path: "app.qnt".to_owned(),
        text: spec.clone(),
    }];
    let ceilings = Ceilings {
        destination_deadline: DESTINATION_DEADLINE_CEILING.value(),
    };
    let admitted = load(&files, &ceilings).map_err(|why| format!("{path}: {why:?}"))?;
    let dir = scratch.join("read_otherwise");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    fs::write(dir.join("temper.qnt"), LIBRARY).map_err(|e| e.to_string())?;
    let mut tally = PathTally::default();
    let read_otherwise = spec.replace(line, changed);
    reported_paths_as_tests(&dir, "app.qnt", "lamps", &read_otherwise, &admitted.ir, &mut tally)?;
    if !tally.broken.iter().any(|said| said.contains("exp_stays_zero")) {
        broken.push(format!(
            "a path still ran as a Quint test where Quint reads {path} otherwise: {:?}",
            tally.broken
        ));
    }
    Ok(())
}

/// That these two parts read something: `checks/explorer/gate_apps/lamps.qnt` holds rules false on requests alone, and
/// `checks/one-meaning/bells.qnt` rules false only past each kind of follow-on, and the tree's apps hold rules a solver proves.
fn paths_and_proofs_were_read(tallies: (PathTally, ProofTally), broken: &mut Vec<String>) {
    let (paths, proofs) = tallies;
    println!(
        "one-meaning: {} paths admission reports ran as Quint tests, {} moves: {} requests, {} fires, {} deliveries, {} answers, and {} refused; {} read their rule at the end, and the rest their moves alone",
        paths.paths,
        paths.moves,
        paths.requests,
        paths.fires,
        paths.deliveries,
        paths.answers,
        paths.refused,
        paths.read_their_rule
    );
    println!(
        "one-meaning: Ethos and Logos each judged {} of the {} proofs the install checks' rule step stored",
        proofs.judged, proofs.stored
    );
    broken.extend(paths.broken);
    broken.extend(proofs.broken);
    let false_rules = [
        "exp_stays_zero",
        "only_one_lit",
        "no_bell_rings",
        "no_bell_is_struck",
        "no_ringer_is_told_no",
        "no_ringer_hears",
    ];
    for rule in false_rules {
        if !paths.rules_read.contains(rule) {
            broken.push(format!("{rule} is false, and no path of it ran as a Quint test"));
        }
    }
    if paths.fires == 0 || paths.deliveries == 0 || paths.answers == 0 || paths.refused == 0 {
        broken.push(format!(
            "the paths held {} fires, {} deliveries, {} answers and {} refused deliveries, and each must be read",
            paths.fires, paths.deliveries, paths.answers, paths.refused
        ));
    }
    if proofs.judged == 0 {
        broken.push("the tree's apps gave Ethos and Logos no stored proof".to_owned());
    }
}

/// What the key says a record holds after a line.
fn fields_in_the_key(next: &[String; 4]) -> Result<BTreeMap<Name, Value>, String> {
    let [phase, count, flag, items] = next;
    let number = |text: &str| {
        text.parse::<i128>()
            .map(|value| Value::Int(Int::from_i128(value)))
            .map_err(|_| format!("{text} is no number in the key"))
    };
    let items = items.trim_start_matches('[').trim_end_matches(']');
    let items: Result<Vec<Value>, String> = items.split(',').filter(|item| !item.is_empty()).map(number).collect();
    Ok(BTreeMap::from([
        (
            name("phase"),
            Value::Sum {
                variant: name(phase),
                payload: None,
            },
        ),
        (name("count"), number(count)?),
        (name("flag"), Value::Bool(flag == "true")),
        (name("items"), Value::List(items?)),
    ]))
}

/// The explorer's replay of the fixture's list, on the one step the explorer drives, against the key: the third reading
/// beside the machine's, which the scenario holds, and Quint's.
fn explorer_against_the_key(app: App, lines: &[quint::Line], broken: &mut Vec<String>) -> Result<(), String> {
    let stepper = AppOnTheStep::new(app.clone());
    let facts = stepper.facts();
    let numbers: BTreeSet<i128> = lines
        .iter()
        .filter_map(|line| line.input.as_ref().and_then(|(_, value)| value.parse().ok()))
        .collect();
    let values: Vec<Pick> = numbers
        .iter()
        .map(|number| Pick::Value(Value::Int(Int::from_i128(*number))))
        .collect();
    let instance = Instance {
        records: vec![RecordSlots {
            record_type: 0,
            first_slot: 0,
            count: 1,
        }],
        inputs: facts
            .action_inputs
            .iter()
            .map(|(_, input)| InputValues {
                input: *input,
                values: values.clone(),
            })
            .collect(),
    };
    let record = name("Counter");
    let id = slot_id(0);
    let mut starts = stepper.start(&instance);
    let mut state = starts.pop().ok_or("the explorer's step starts nowhere")?;
    let mut read = 0_u64;
    for (index, line) in lines.iter().enumerate() {
        if app.action(&record, &name(&line.action)).is_none() {
            continue;
        }
        let mut input = BTreeMap::new();
        if let Some((key, value)) = &line.input {
            let Ok(number) = value.parse::<i128>() else {
                continue;
            };
            input.insert(name(key), Value::Int(Int::from_i128(number)));
        }
        let one = AppMove::Request {
            set: record.clone(),
            action: name(&line.action),
            record: id.clone(),
            input: std::sync::Arc::new(input),
        };
        let before = state.record(&record, &id).cloned();
        let after = match replay(&stepper, &instance, &state, std::slice::from_ref(&one)) {
            Ok(mut states) => states.pop(),
            Err(Defect::DoesNotReplay { .. }) => None,
            Err(defect) => return Err(format!("line {index} of the key stopped the replay: {defect:?}")),
        };
        if let Some(after) = after {
            state = after;
        }
        read = read.saturating_add(1);
        let held = state.record(&record, &id);
        let holds_what_it_should = match &line.next {
            Some(next) => {
                let next = fields_in_the_key(next)?;
                held.is_some_and(|fields| {
                    let mut fields = fields.clone();
                    fields.retain(|field, _| !STAMP_NAMES.contains(&field.as_str()));
                    fields == next
                })
            }
            None => held == before.as_ref(),
        };
        if !holds_what_it_should {
            broken.push(format!(
                "line {index} of the key, {}: the explorer's replay left {held:?}",
                line.action
            ));
        }
    }
    println!("one-meaning: the explorer's replay read the key's {read} lines it can be asked");
    Ok(())
}

fn judge(fixtures: &Path, scratch: &Path, solvers: &str) -> Result<Vec<String>, String> {
    let tools = Tools {
        cvc5: format!("{solvers}/cvc5"),
        z3: format!("{solvers}/z3"),
        ethos: format!("{solvers}/ethos"),
        logos: format!("{solvers}/logos"),
        calculus: format!("{solvers}/cpc/Cpc.eo"),
        scratch: scratch.display().to_string(),
    };
    let mut broken = Vec::new();
    let mut tallies = (PathTally::default(), ProofTally::default());
    let table = TransitionTable::new(the_app());
    every_operation_agrees(&table, &mut broken);
    a_second_meaning_is_seen(&table, &mut broken);
    evaluator_against_a_solver(&table, &tools.z3, &mut broken)?;
    quint_against_the_fixture(fixtures, scratch, &tools, &mut tallies, &mut broken)?;
    every_other_app_in_the_tree(scratch, &tools, &mut tallies, &mut broken)?;
    paths_and_proofs_were_read(tallies, &mut broken);
    a_path_fails_where_quint_reads_otherwise(scratch, &mut broken)?;
    println!(
        "one-meaning: {RECORD} and {CHILD}, {} actions",
        table.app().actions.len()
    );
    Ok(broken)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [fixtures, scratch, solvers] = args.as_slice() else {
        eprintln!("one-meaning: needs the fixture's directory, a directory to work in and where the solvers are");
        return ExitCode::from(2);
    };
    match judge(Path::new(fixtures), Path::new(scratch), solvers) {
        Ok(broken) if broken.is_empty() => {
            println!("one-meaning: ok");
            println!(
                "one-meaning: not yet: the policy encoding against Cedar, on the prover's encoding of policy, which isn't built; and Stateright and TLC on the corpus apps, which no check can read, since they are private"
            );
            ExitCode::SUCCESS
        }
        Ok(broken) => {
            for line in broken {
                println!("one-meaning: {line}");
            }
            ExitCode::FAILURE
        }
        Err(why) => {
            eprintln!("one-meaning: {why}");
            ExitCode::from(2)
        }
    }
}
