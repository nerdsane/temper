//! The official Quint simulator against the step (S-VERIFY-05). Quint reads a spec as Quint does, on its TypeScript
//! backend, whose integers are unbounded as the IR's are, and it never decides anything: a difference fails the checks.
//!
//! - The fixture's fixed list as Quint tests, each line one `run`, against the key written by hand.
//! - Random traces of each Quint file an app can be loaded from, each move replayed through the one step: the next
//!   records must be Quint's, and no move Quint takes may be one the step refuses, unless a generated rule check does,
//!   which Quint's wrapper has no copy of and where a trace stops counting.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::process::Command;

use temper_ir::kinds::App;
use temper_ir::kinds::action::Action;
use temper_ir::kinds::principal::{CallerKind, Cause, Principal};
use temper_ir::schema::{InputSource, ServerValues};
use temper_ir::values::{Int, Name, OpaqueId, Time, Type, Value};
use temper_step::interpret::Refusal;
use temper_step::{ActorRecords, Move, StepOutcome, TransitionTable, step};

use super::itf::Json;

fn name(text: &str) -> Name {
    Name::parse(text).expect("a name Quint gives back is a name")
}

/// One line of the key.
pub struct Line {
    pub action: String,
    pub input: Option<(String, String)>,
    /// The next record's phase, count, flag and items if it applies, and nothing if it is refused.
    pub next: Option<[String; 4]>,
}

/// The key's lines, as `fixture_key.rs` holds them.
pub fn key_lines(key: &str) -> Vec<Line> {
    let mut lines = Vec::new();
    for line in key
        .lines()
        .filter(|line| !line.starts_with('#') && !line.trim().is_empty())
    {
        let words: Vec<&str> = line.split_whitespace().collect();
        let [action, input, decision, rest @ ..] = words.as_slice() else {
            panic!("a line of the key is too short: {line}");
        };
        let input = input
            .split_once('=')
            .map(|(key, value)| (key.to_owned(), value.to_owned()));
        let next = (*decision == "applied").then(|| {
            let [phase, count, flag, items] = rest else {
                panic!("a next record in the key is four words: {line}");
            };
            [
                (*phase).to_owned(),
                (*count).to_owned(),
                (*flag).to_owned(),
                (*items).to_owned(),
            ]
        });
        lines.push(Line {
            action: (*action).to_owned(),
            input,
            next,
        });
    }
    lines
}

fn move_call(line: &Line) -> String {
    let input = match &line.input {
        Some((key, value)) => format!("{{ {key}: {value} }}"),
        None => "Nothing".to_owned(),
    };
    format!("do_{}(the_id, {input}, the_context)", line.action)
}

fn next_record(next: &[String; 4]) -> String {
    let [phase, count, flag, items] = next;
    let items = items.replace(',', ", ");
    format!("{{ phase: {phase}, count: {count}, flag: {flag}, items: {items} }}")
}

/// Runs the list as tests, each line from the lines applied before it. `broken_rule` says which rule the step refuses a
/// line for, since a rule's check is the kernel's and Quint's action has no copy of it: there Quint must take the move
/// and find the rule broken. Gives each line's test, by its place in the key.
fn test_module(lines: &[Line], broken_rule: &dyn Fn(usize) -> Option<String>) -> (String, Vec<usize>) {
    let mut text = String::from(
        "\nmodule key_runs {\n  import temper.* from \"./temper\"\n  import counter_record.*\n  pure val the_id: Id = IdOf([\"r0\"])\n  pure val the_context: Ctx = { now: 0, principal: Person(UserOf(\"p0\")), cause: ByRequest }\n",
    );
    let mut applied = String::from("counter_record_init");
    let mut tests = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        let number = line
            .input
            .as_ref()
            .is_none_or(|(_, value)| value.parse::<i128>().is_ok());
        if !number
            || !["create", "increment", "decrement", "toggle", "push", "close", "reset"].contains(&line.action.as_str())
        {
            continue;
        }
        tests.push(index);
        let call = move_call(line);
        match (&line.next, broken_rule(index)) {
            (Some(next), _) => {
                let chained = format!("{applied}.then({call})");
                let expected = next_record(next);
                text.push_str(&format!(
                    "  run line_{index} = {chained}.expect(counter_record_rows.get(the_id) == {expected})\n"
                ));
                applied = chained;
            }
            (None, Some(rule)) => {
                text.push_str(&format!(
                    "  run line_{index} = {applied}.then({call}).expect(not({rule}))\n"
                ));
            }
            (None, None) => {
                text.push_str(&format!("  run line_{index} = {applied}.then({call}.fail())\n"));
            }
        }
    }
    text.push_str("}\n");
    (text, tests)
}

/// The Quint tests of the fixture's list: each must have run and passed.
pub fn fixture_against_the_key(
    dir: &Path,
    library: &str,
    spec: &str,
    key: &str,
    broken_rule: &dyn Fn(usize) -> Option<String>,
) -> Result<Vec<String>, String> {
    let lines = key_lines(key);
    fs::write(dir.join("temper.qnt"), library).map_err(|e| e.to_string())?;
    let (module, tests_of_lines) = test_module(&lines, broken_rule);
    let file = dir.join("fixture_key.qnt");
    fs::write(&file, format!("{spec}{module}")).map_err(|e| e.to_string())?;
    let said = tests(dir, "fixture_key.qnt", "key_runs", "^line_")?;
    let mut broken = Vec::new();
    for index in tests_of_lines {
        let test = format!("line_{index}");
        if !said.passed.contains(&test) {
            let line = &lines[index];
            broken.push(format!(
                "line {index} of the key, {}: Quint did not read it as the key does",
                line.action
            ));
        }
    }
    if !said.succeeded && broken.is_empty() {
        return Err(format!("quint test stopped: {}", said.output));
    }
    Ok(broken)
}

/// What one `quint test` said.
pub struct TestsSaid {
    pub passed: BTreeSet<String>,
    pub succeeded: bool,
    pub output: String,
}

/// Runs a file's tests on the TypeScript backend. A file Quint could not read runs no test, which is no failure of a test.
pub fn tests(dir: &Path, file: &str, main: &str, matching: &str) -> Result<TestsSaid, String> {
    let output = Command::new("quint")
        .current_dir(dir)
        .args([
            "test",
            "--backend=typescript",
            &format!("--main={main}"),
            &format!("--match={matching}"),
            "--max-samples=1",
            "--seed=1",
            "--verbosity=3",
            file,
        ])
        .output()
        .map_err(|e| format!("quint: {e}"))?;
    let said = String::from_utf8_lossy(&output.stdout).into_owned();
    let everything = format!("{said}{}", String::from_utf8_lossy(&output.stderr));
    if !output.status.success() && !said.contains(" passing") && !said.contains(" failed") {
        return Err(format!("quint test could not read {file}: {everything}"));
    }
    let mut passed = BTreeSet::new();
    for line in said.lines() {
        let mut words = line.split_whitespace();
        if words.next() == Some("ok") {
            passed.extend(words.next().map(str::to_owned));
        }
    }
    Ok(TestsSaid {
        passed,
        succeeded: output.status.success(),
        output: everything,
    })
}

fn number(json: &Json) -> Option<i128> {
    json.get("#bigint").and_then(Json::as_str)?.parse().ok()
}

fn tag(json: &Json) -> Option<(&str, &Json)> {
    Some((json.get("tag")?.as_str()?, json.get("value")?))
}

/// What an `Id` of Quint's says, as the kernel names it: each part after the first goes after its parent's, as
/// `child_id` writes it.
fn opaque_id(json: &Json) -> Option<OpaqueId> {
    let (tagged, parts) = tag(json)?;
    if tagged != "IdOf" {
        return None;
    }
    let parts = parts.as_array()?;
    let mut made = parts.first()?.as_str()?.to_owned();
    for part in &parts[1..] {
        made = format!("{made}.{}", part.as_str()?);
    }
    Some(OpaqueId::new(made))
}

/// A value of Quint's trace, read by the type the IR says it has.
pub fn value_of(json: &Json, ty: &Type) -> Option<Value> {
    Some(match ty {
        Type::Bool => Value::Bool(json.as_bool()?),
        Type::Int => Value::Int(Int::from_i128(number(json)?)),
        Type::Text => Value::Text(json.as_str()?.to_owned().into()),
        Type::Time => Value::Time(Time(Int::from_i128(number(json)?))),
        Type::Milliseconds => Value::Milliseconds(Int::from_i128(number(json)?)),
        Type::Record(fields) => {
            let mut made = BTreeMap::new();
            for (field, field_type) in fields {
                made.insert(field.clone(), value_of(json.get(field.as_str())?, field_type)?);
            }
            Value::Record(made.into())
        }
        Type::List(item) => {
            let items: Option<Vec<Value>> = json.as_array()?.iter().map(|one| value_of(one, item)).collect();
            Value::List(items?)
        }
        Type::Set(item) => {
            let items = json.get("#set")?.as_array()?;
            let items: Option<_> = items.iter().map(|one| value_of(one, item)).collect();
            Value::Set(items?)
        }
        Type::Map(key, held) => {
            let mut made = BTreeMap::new();
            for pair in json.get("#map")?.as_array()? {
                let [one, two] = pair.as_array()? else {
                    return None;
                };
                made.insert(value_of(one, key)?, value_of(two, held)?);
            }
            Value::Map(made.into())
        }
        Type::Sum(variants) => {
            let (variant, payload) = tag(json)?;
            let declared = variants.get(&name(variant))?;
            Value::Sum {
                variant: name(variant),
                payload: match declared {
                    Some(held) => Some(Box::new(value_of(payload, held)?)),
                    None => None,
                },
            }
        }
        Type::Id(record) => Value::Id {
            record: record.clone(),
            id: opaque_id(json)?,
        },
        Type::ForeignId(alias) => Value::ForeignId {
            alias: alias.clone(),
            id: OpaqueId::new(tag(json)?.1.as_str()?.to_owned()),
        },
        Type::User => Value::User(OpaqueId::new(tag(json)?.1.as_str()?.to_owned())),
        Type::Blob | Type::Bytes | Type::Principal => return None,
    })
}

fn principal_of(json: &Json) -> Option<Principal> {
    let (who, held) = tag(json)?;
    let id = |text: &str| OpaqueId::new(text.to_owned());
    Some(match who {
        "Person" => Principal::verified(CallerKind::Person, id(tag(held)?.1.as_str()?), None),
        "AgentFor" => Principal::verified_agent(
            id(held.get("agent")?.as_str()?),
            id(tag(held.get("person")?)?.1.as_str()?),
            match tag(held.get("kind")?)? {
                ("Some", kind) => Some(name(kind.as_str()?)),
                _ => None,
            },
        ),
        "FromApp" => Principal::verified(CallerKind::App, id(held.as_str()?), None),
        "ThePlatform" => Principal::verified(CallerKind::Platform, id("the_platform"), None),
        "Nobody" => Principal::verified(CallerKind::Anonymous, id("nobody"), None),
        _ => return None,
    })
}

fn pick<'a>(picks: &'a Json, key: &str) -> Option<&'a Json> {
    let (present, value) = tag(picks.get(key)?)?;
    (present == "Some").then_some(value)
}

/// What the traces of one file came to against the step.
#[derive(Debug, Default)]
pub struct TraceTally {
    pub moves: u64,
    pub stopped_at_a_rule: u64,
    /// Traces given up at a move this can't ask the step: one whose input only the kernel can give.
    pub stopped_at_what_cant_be_asked: u64,
    pub broken: Vec<String>,
}

/// Each record type's field this can read back from Quint: a blob's hash and a principal Quint only stands in for.
fn fields_compared(app: &App, record: &Name) -> BTreeMap<Name, Type> {
    let fields = app
        .record(record)
        .map(|declared| declared.fields.as_slice())
        .unwrap_or_default();
    fields
        .iter()
        .filter(|field| !field.ty.holds_server_only_value())
        .map(|field| (field.name.clone(), field.ty.clone()))
        .collect()
}

/// The actor of the top record of this id: the first part of an `IdOf`.
fn actor_of(json: &Json) -> Option<String> {
    let (_, parts) = tag(json)?;
    Some(parts.as_array()?.first()?.as_str()?.to_owned())
}

/// Each record of this type the step's actors hold, by id, with the fields this compares and what is left out here.
fn rows_of_the_step(
    app: &App,
    actors: &BTreeMap<String, ActorRecords>,
    record: &Name,
    compared: &BTreeMap<Name, Type>,
) -> BTreeMap<OpaqueId, BTreeMap<Name, Value>> {
    let mut rows = BTreeMap::new();
    for actor in actors.values() {
        if let Some(Value::Map(held)) = actor.tables_for_group(app, record).get(record) {
            for (id, row) in held {
                if let (Value::Id { id, .. }, Value::Record(fields)) = (id, row) {
                    let held_here = fields.iter().filter(|(field, _)| compared.contains_key(*field));
                    let fields = held_here.map(|(field, value)| (field.clone(), value.clone())).collect();
                    rows.insert(id.clone(), fields);
                }
            }
        }
    }
    rows
}

/// Each record of a table in Quint's state, as the same.
fn rows_in_quint(
    state: &Json,
    var: &str,
    compared: &BTreeMap<Name, Type>,
) -> Option<BTreeMap<OpaqueId, BTreeMap<Name, Value>>> {
    let row_type = Type::Record(compared.clone().into());
    let mut rows = BTreeMap::new();
    for pair in state.get(var)?.get("#map")?.as_array()? {
        let [key, row] = pair.as_array()? else {
            return None;
        };
        let Value::Record(fields) = value_of(row, &row_type)? else {
            return None;
        };
        rows.insert(opaque_id(key)?, fields.into_entries().into_iter().collect());
    }
    Some(rows)
}

/// The action a wrapper's move names: its own name, or for a first move on an absent id, that with `_first` after it.
fn action_taken<'a>(app: &'a App, taken: &str) -> Option<&'a Action> {
    let named = taken.strip_prefix("do_")?;
    let declared = |called: Name| app.action(type_declaring(app, &called)?, &called);
    declared(name(named)).or_else(|| declared(name(named.strip_suffix("_first")?)))
}

/// The record type that declares an action of this name. A wrapper's move names no type, and each app here loaded
/// when an action was named by its name alone, so one type declares each name.
fn type_declaring<'a>(app: &'a App, called: &Name) -> Option<&'a Name> {
    app.actions.iter().find(|action| action.name == *called).map(|action| &action.record)
}

/// Does this action compute what Quint's stubs can't, the library's format or a cron's next time? What those give stays
/// out of the comparison.
fn holds_what_quint_stubs(action: &Action) -> bool {
    let read = format!("{action:?}");
    read.contains("Format {") || read.contains("CronNext {")
}

/// Takes out of the comparison the text and time fields that differ, after such an action.
fn leave_out_what_was_stubbed(
    left_out: &mut BTreeSet<(OpaqueId, Name)>,
    compared: &BTreeMap<Name, Type>,
    in_quint: &BTreeMap<OpaqueId, BTreeMap<Name, Value>>,
    of_the_step: &BTreeMap<OpaqueId, BTreeMap<Name, Value>>,
) {
    for (id, row) in in_quint {
        let Some(other) = of_the_step.get(id) else {
            continue;
        };
        for (field, value) in row {
            let is_stubbed_type = matches!(compared.get(field), Some(Type::Text | Type::Time));
            if is_stubbed_type && other.get(field) != Some(value) {
                left_out.insert((id.clone(), field.clone()));
            }
        }
    }
}

fn without_left_out(
    rows: &BTreeMap<OpaqueId, BTreeMap<Name, Value>>,
    left_out: &BTreeSet<(OpaqueId, Name)>,
) -> BTreeMap<OpaqueId, BTreeMap<Name, Value>> {
    let mut kept = rows.clone();
    for (id, row) in &mut kept {
        row.retain(|field, _| !left_out.contains(&(id.clone(), field.clone())));
    }
    kept
}

/// Replays one trace through the step, every table after each move. `tables` says which variable holds which type.
pub fn replay_trace(
    table: &TransitionTable,
    tables: &BTreeMap<Name, String>,
    trace: &Json,
    tally: &mut TraceTally,
) -> Option<()> {
    let app = table.app();
    let states = trace.get("states")?.as_array()?;
    let mut actors: BTreeMap<String, ActorRecords> = BTreeMap::new();
    let mut left_out: BTreeSet<(OpaqueId, Name)> = BTreeSet::new();
    for pair in states.windows(2) {
        let [before, after] = pair else {
            return None;
        };
        let taken = after.get("mbt::actionTaken")?.as_str()?;
        let Some(action) = action_taken(app, taken) else {
            continue;
        };
        let picks = after.get("mbt::nondetPicks")?;
        let id_picked = pick(picks, "id")?;
        let id = opaque_id(id_picked)?;
        let principal = principal_of(pick(picks, "principal")?)?;
        let now = Time(Int::from_i128(number(before.get("now")?)?));
        let mut given = Vec::new();
        let mut only_the_kernel = false;
        for key in &action.input.keys {
            only_the_kernel |= matches!(key.source, InputSource::Server(_));
            match pick(picks, &format!("k_{}", key.name.as_str())).map(|value| value_of(value, &key.ty)) {
                Some(Some(value)) if matches!(key.source, InputSource::Caller) => {
                    given.push((key.name.as_str().to_owned(), value));
                }
                Some(None) => only_the_kernel = true,
                Some(Some(_)) | None => {}
            }
        }
        if only_the_kernel {
            tally.stopped_at_what_cant_be_asked = tally.stopped_at_what_cant_be_asked.saturating_add(1);
            return Some(());
        }
        let server = ServerValues {
            principal: principal.clone(),
            commit_time: now.clone(),
            stored_bytes: None,
        };
        let Ok(input) = action.input.check_request(&given, &server) else {
            tally
                .broken
                .push(format!("{taken}: its input from Quint does not fit its schema"));
            return Some(());
        };
        let one = Move {
            set: action.record.clone(),
            action: action.name.clone(),
            record: id.clone(),
            input,
            now,
            principal,
            cause: Cause::Request,
        };
        let records = actors.entry(actor_of(id_picked)?).or_default();
        tally.moves = tally.moves.saturating_add(1);
        match step(table, records, &one) {
            StepOutcome::Refused(refused) => {
                if matches!(
                    refused.refusal,
                    Refusal::RuleBroken { .. } | Refusal::RuleUnreadable { .. }
                ) {
                    tally.stopped_at_a_rule = tally.stopped_at_a_rule.saturating_add(1);
                    return Some(());
                }
                if !left_out.is_empty() {
                    tally.stopped_at_what_cant_be_asked = tally.stopped_at_what_cant_be_asked.saturating_add(1);
                    return Some(());
                }
                tally.broken.push(format!(
                    "{taken} on {}: Quint took it, and the step refused it for {:?}",
                    id.as_str(),
                    refused.refusal
                ));
                return Some(());
            }
            StepOutcome::Applied(moved) => *records = moved.next_records().clone(),
        }
        for (record, var) in tables {
            let compared = fields_compared(app, record);
            let in_quint = rows_in_quint(after, var, &compared)?;
            let of_the_step = rows_of_the_step(app, &actors, record, &compared);
            if holds_what_quint_stubs(action) {
                leave_out_what_was_stubbed(&mut left_out, &compared, &in_quint, &of_the_step);
            }
            let (in_quint, of_the_step) = (
                without_left_out(&in_quint, &left_out),
                without_left_out(&of_the_step, &left_out),
            );
            if in_quint != of_the_step {
                tally.broken.push(format!(
                    "{taken} on {}: Quint's {} are {in_quint:?}, and the step's {of_the_step:?}",
                    id.as_str(),
                    record.as_str()
                ));
                return Some(());
            }
        }
    }
    Some(())
}

/// Which module's table holds which record type: `module <name> {` and the `RecordDecl` under it.
pub fn tables_of(spec: &str) -> BTreeMap<Name, String> {
    let mut tables = BTreeMap::new();
    let mut module = None;
    for line in spec.lines() {
        if let Some(rest) = line.strip_prefix("module ") {
            module = rest.split_whitespace().next();
        }
        if let (Some(module), Some(rest)) = (module, line.split_once("RecordDecl = { name: \"")) {
            if let Some((record, _)) = rest.1.split_once('"') {
                tables.insert(name(record), format!("{module}_rows"));
            }
        }
    }
    tables
}

/// Random traces of one file on Quint's TypeScript backend, as files in `dir`.
pub fn traces(dir: &Path, file: &str, main: &str, samples: u32, seed: u32) -> Result<Vec<Json>, String> {
    let out = dir.join(format!("{main}_{{seq}}.itf.json"));
    let output = Command::new("quint")
        .current_dir(dir)
        .args([
            "run",
            "--backend=typescript",
            "--mbt",
            "--max-steps=30",
            &format!("--max-samples={samples}"),
            &format!("--n-traces={samples}"),
            &format!("--seed={seed}"),
            &format!("--main={main}"),
            &format!("--out-itf={}", out.display()),
            file,
        ])
        .output()
        .map_err(|e| format!("quint: {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "quint run on {file} stopped: {}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    let mut found = Vec::new();
    let prefix = format!("{main}_");
    for entry in fs::read_dir(dir).map_err(|e| e.to_string())? {
        let path = entry.map_err(|e| e.to_string())?.path();
        let is_a_trace = path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with(&prefix) && name.ends_with(".itf.json"));
        if is_a_trace {
            let text = fs::read_to_string(&path).map_err(|e| e.to_string())?;
            found.push(Json::parse(&text)?);
        }
    }
    if found.is_empty() {
        return Err(format!("quint run on {file} wrote no trace"));
    }
    Ok(found)
}
