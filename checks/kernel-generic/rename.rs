//! `checks/49-kernel-generic` and `checks/49-no-evolution-in-kernel`, the part that runs: the production skin, loader,
//! step and machine on fixture bundles, over rows behind the transaction, the one thing this program stands in
//! for.
//!
//! `rename`: renaming every declared name of an app must leave its trace unchanged apart from names (C-05). Every
//! identifier of a spec that is no word of the library, and every name its IR holds, is renamed by turning each
//! letter to its mirror in the alphabet, so the new names sort the opposite way and a kernel that goes by the
//! order of names shows up too. What a name is derived from follows it: `<move>_guard`, `<move>_apply`,
//! `<timer>_wait`, `<module>_rows`, `<Record>Id` and `Do<Move>`. The skin writes the marked part of both, and the one loader
//! takes both. A seeded walk of moves made from the first app's IR runs on both, the second with its names
//! renamed, and every read, every write and every reply must match. The walk's values come from each key's type,
//! under every cause, a follow-on's move coming from the commit that left it by the machine's own path for its cause
//! (`one-step/delivered.rs`). A fixture that declares no word of the library has no name left unrenamed, and each move of
//! a type no parent owns must apply at least once, so a walk that does nothing can't pass.
//!
//! This also holds what the loader takes (no TLA+, TOML or CSDL), that the IR's kinds are the closed set, and that
//! no app can declare the library's optional type under its own two variants, the one name the IR knows.
//!
//! `reads`: on the same walk, with what the machine does on bad bytes too, every row the machine reads or lists
//! sits under what it also writes (S-EVOLVE-14). A location only ever read is a slot v1 left behind.
//!
//! The script builds this file against v2's crates and runs it. Exit 1 is a broken rule and exit 2 means this
//! could not run.

#[path = "../one-authorizer/with_authorizer.rs"]
mod with_authorizer;
#[path = "../one-step/delivered.rs"]
mod delivered;

use delivered::{FixtureLog, deliver_follow_on, log_span};
use with_authorizer::with_authorizer;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::process::ExitCode;

use temper_check::loader::{Admitted, BundleFile, LoadRefusal, generate_marked_part, load};
use temper_check::loader_checks::Ceilings;
use temper_ir::kinds::principal::{CallerKind, Cause, Principal};
use temper_ir::kinds::{App, KINDS};
use temper_ir::limits::Milliseconds;
use temper_ir::schema::InputSource;
use temper_ir::values::{Int, Name, OpaqueId, Time, Type, Value};
use temper_kernel::caller::CauseStanding;
use temper_kernel::commit::{
    CommitCause, CommitKey, CommitRecord, MoveReply, MoveRequest, RefusedFor, Serving, fire_key,
};
use temper_kernel::log::{LOG_PREFIX, log_key};
use temper_kernel::{ActorMachine, DueTimer, MachineError, Row, Txn};
use temper_quint::Reason;
use temper_quint::library::TEXT as LIBRARY;
use temper_step::{Planned, TransitionTable};

const CEILINGS: Ceilings = Ceilings {
    destination_deadline: Milliseconds(30_000),
};
/// How many moves a walk makes.
const WALK: usize = 600;
/// Where a walk starts. Any number does, and this one never changes, so a failure replays.
const SEED: u64 = 0x5eed_0c05;
/// What the skin finds by a name its author chose and these endings.
const DERIVED_ENDINGS: [&str; 5] = ["_guard", "_apply", "_wait", "_rows", "Id"];
/// What the skin finds by `Do` and a move's name, its first letter in upper case.
const MOVE_SUM: &str = "Do";
/// S-IR-04's kinds.
const CLOSED_KINDS: [&str; 10] = [
    "Record",
    "Action",
    "Rule",
    "Timer",
    "Message",
    "Integration",
    "ModuleContract",
    "Converter",
    "Policy",
    "PrincipalAndCause",
];
/// Files a bundle does not hold, whichever way an old loader took them.
const DROPPED_INPUTS: [&str; 4] = ["app.tla", "app.toml", "app.csdl", "app.xml"];
/// The library's optional type, whose variants a value of an `Opt` field holds and no app declares.
const THE_LIBRARY_OPTION: [&str; 2] = ["None", "Some"];
/// What each declared name of this fixture must be, so it can't lose the names the plant goes by.
const WHAT_V1_SPECIAL_CASED: [&str; 5] = ["Repository", "Ref", "ToolDefinition", "Deleted", "Owner"];

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let [_, mode, bundles @ ..] = args.as_slice() else {
        eprintln!("usage: run rename|reads <bundle directory>...");
        return ExitCode::from(2);
    };
    let outcome = match mode.as_str() {
        "rename" => rename(bundles),
        "reads" => reads(bundles),
        other => Err(format!("no mode {other}")),
    };
    match outcome {
        Ok(broken) if broken.is_empty() => {
            println!("{mode}: ok");
            ExitCode::SUCCESS
        }
        Ok(broken) => {
            for line in broken {
                println!("{mode}: {line}");
            }
            ExitCode::FAILURE
        }
        Err(why) => {
            eprintln!("{mode}: {why}");
            ExitCode::from(2)
        }
    }
}

// ---- reading a bundle ----

/// A bundle's files, its spec's marked part written.
struct Bundle {
    name: String,
    spec_path: String,
    spec: String,
    rest: Vec<BundleFile>,
}

fn read_bundle(directory: &str) -> Result<Bundle, String> {
    let mut spec = None;
    let mut rest = Vec::new();
    let mut paths: Vec<_> = fs::read_dir(directory)
        .map_err(|e| format!("{directory}: {e}"))?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .collect();
    paths.sort();
    for path in paths {
        let name = path.file_name().unwrap_or_default().to_string_lossy().to_string();
        let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        if name.ends_with(".qnt") {
            spec = Some((name, text));
        } else {
            rest.push(BundleFile { path: name, text });
        }
    }
    let (spec_path, spec) = spec.ok_or_else(|| format!("{directory} holds no spec"))?;
    let spec = generate_marked_part(&spec).map_err(|why| format!("{directory}: its marked part: {why:?}"))?;
    let name = Path::new(directory).file_name().unwrap_or_default().to_string_lossy().to_string();
    Ok(Bundle {
        name,
        spec_path,
        spec,
        rest,
    })
}

fn load_with_spec(bundle: &Bundle, spec: &str) -> Result<Admitted, LoadRefusal> {
    let mut files = vec![BundleFile {
        path: bundle.spec_path.clone(),
        text: spec.to_string(),
    }];
    files.extend(bundle.rest.iter().cloned());
    load(&files, &CEILINGS)
}

/// Every name an IR holds. Read from what the compiler derives, so a field the IR gains later is read too.
fn names_in(app: &App) -> BTreeSet<String> {
    let printed = format!("{app:?}");
    let mut names = BTreeSet::new();
    let mut rest = printed.as_str();
    while let Some(at) = rest.find("Name(\"") {
        rest = &rest[at + "Name(\"".len()..];
        let Some(end) = rest.find('"') else {
            break;
        };
        names.insert(rest[..end].to_string());
        rest = &rest[end..];
    }
    names
}

// ---- renaming ----

/// One app's rename: what stays, and what is declared.
struct Renaming {
    /// Every word the library says, in its code or its comments, and so every form's own word.
    library: BTreeSet<String>,
    /// Every declared name that is not one.
    declared: BTreeSet<String>,
}

fn words_of(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_alphanumeric() && c != '_').filter(|word| !word.is_empty())
}

impl Renaming {
    fn of(spec: &str, app: &App) -> Self {
        let library: BTreeSet<String> = words_of(LIBRARY).map(str::to_string).chain(QUINT_WORDS.map(str::to_string)).collect();
        // A name the IR holds and the spec does not say is the skin's own, a bound variable it made.
        let said_as_strings = strings_in(spec);
        let mut declared: BTreeSet<String> = names_in(app).into_iter().filter(|name| said_as_strings.contains(name)).collect();
        each_identifier(spec, |word| {
            declared.insert(word.to_string());
            // A move named only in strings is declared by the definitions its name starts.
            if let Some(base) = DERIVED_ENDINGS.iter().find_map(|ending| word.strip_suffix(ending))
                && !base.is_empty()
            {
                declared.insert(base.to_string());
            }
            if let Some(rest) = word.strip_prefix(MOVE_SUM)
                && rest.starts_with(char::is_uppercase)
            {
                declared.insert(first_lower(rest));
            }
        });
        declared.retain(|word| !library.contains(word));
        Self { library, declared }
    }

    /// A word's new form, whatever it is. Only a word the library says stays as it is.
    fn word(&self, word: &str) -> String {
        if self.library.contains(word) {
            return word.to_string();
        }
        for ending in DERIVED_ENDINGS {
            if let Some(base) = word.strip_suffix(ending)
                && !base.is_empty()
            {
                return format!("{}{ending}", self.word(base));
            }
        }
        if let Some(rest) = word.strip_prefix(MOVE_SUM)
            && rest.starts_with(char::is_uppercase)
        {
            return format!("{MOVE_SUM}{}", first_upper(&self.word(&first_lower(rest))));
        }
        word.chars().map(mirror).collect()
    }

    /// What a name in a value or a reply turns into: only what the app declared changes.
    fn name_or_word(&self, word: &str) -> String {
        if self.declared.contains(word) { self.word(word) } else { word.to_string() }
    }

    fn name(&self, name: &Name) -> Result<Name, String> {
        Name::parse(&self.name_or_word(name.as_str())).map_err(|why| format!("{}: {why:?}", name.as_str()))
    }

    /// The spec with every identifier renamed, and each string that is exactly a declared name.
    fn spec(&self, spec: &str) -> String {
        let mut out = String::new();
        walk_spec(
            spec,
            |piece| out.push_str(piece),
            |word, said| said.push_str(&self.word(word)),
            |literal, said| said.push_str(&self.name_or_word(literal)),
        );
        out
    }
}

/// Quint's own words, which the library's text may not happen to say.
const QUINT_WORDS: [&str; 30] = [
    "action", "all", "and", "any", "as", "assume", "bool", "const", "def", "do", "else", "false", "from", "if", "implies", "import",
    "int", "match", "module", "nondet", "not", "or", "pure", "run", "str", "temporal", "true", "type", "val", "var",
];

/// A letter's mirror in the alphabet, `a` for `z`, each case on its own.
fn mirror(c: char) -> char {
    let mirrored = |first: u8, last: u8, byte: u8| char::from(first + (last - byte));
    if c.is_ascii_lowercase() {
        mirrored(b'a', b'z', c as u8)
    } else if c.is_ascii_uppercase() {
        mirrored(b'A', b'Z', c as u8)
    } else {
        c
    }
}

fn first_upper(word: &str) -> String {
    let mut chars = word.chars();
    chars.next().map(|first| first.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

fn first_lower(word: &str) -> String {
    let mut chars = word.chars();
    chars.next().map(|first| first.to_lowercase().chain(chars).collect()).unwrap_or_default()
}

fn each_identifier(spec: &str, mut visit: impl FnMut(&str)) {
    walk_spec(spec, |_| {}, |word, _| visit(word), |_, _| {});
}

fn strings_in(spec: &str) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    walk_spec(
        spec,
        |_| {},
        |_, _| {},
        |literal, _| {
            found.insert(literal.to_string());
        },
    );
    found
}

/// Reads a spec as Quint's lexer would for these purposes: comments and everything else pass through, an identifier
/// and a string's text go to their readers.
fn walk_spec(
    spec: &str,
    mut pass: impl FnMut(&str),
    mut identifier: impl FnMut(&str, &mut String),
    mut literal: impl FnMut(&str, &mut String),
) {
    let chars: Vec<char> = spec.chars().collect();
    let piece = |from: usize, to: usize| chars[from..to].iter().collect::<String>();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '/' && chars.get(i + 1) == Some(&'/') {
            let end = (i..chars.len()).find(|&j| chars[j] == '\n').unwrap_or(chars.len());
            pass(&piece(i, end));
            i = end;
        } else if c == '"' {
            let mut end = i + 1;
            while end < chars.len() && chars[end] != '"' {
                end += if chars[end] == '\\' { 2 } else { 1 };
            }
            let mut said = String::new();
            literal(&piece(i + 1, end), &mut said);
            pass("\"");
            pass(&said);
            pass("\"");
            i = end + 1;
        } else if c.is_alphabetic() || c == '_' {
            let mut end = i;
            while end < chars.len() && (chars[end].is_alphanumeric() || chars[end] == '_') {
                end += 1;
            }
            let mut said = String::new();
            identifier(&piece(i, end), &mut said);
            pass(&said);
            i = end;
        } else if c.is_ascii_digit() {
            let mut end = i;
            while end < chars.len() && (chars[end].is_alphanumeric() || chars[end] == '_') {
                end += 1;
            }
            pass(&piece(i, end));
            i = end;
        } else {
            pass(&c.to_string());
            i += 1;
        }
    }
}

// ---- the walk ----

/// A small generator, so the same seed walks the same way on any machine.
struct Walker(u64);

impl Walker {
    fn below(&mut self, count: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % u64::try_from(count.max(1)).unwrap_or(1)).unwrap_or(0)
    }
}

/// One step of a walk: a move under its cause.
#[derive(Clone)]
struct Step {
    cause: Cause,
    request: MoveRequest,
}

fn int(number: usize) -> Int {
    Int::from_i128(i128::try_from(number).unwrap_or(0))
}

/// A value of this type a caller may give, or none for what only the kernel knows.
fn sample(ty: &Type, walker: &mut Walker) -> Option<Value> {
    Some(match ty {
        Type::Bool => Value::Bool(walker.below(2) == 0),
        Type::Int => Value::Int(int(walker.below(3))),
        Type::Text => Value::Text(format!("w{}", walker.below(3)).into()),
        Type::Time => Value::Time(Time(int(walker.below(1000)))),
        Type::Milliseconds => Value::Milliseconds(int(walker.below(1000))),
        Type::Bytes => Value::Bytes(format!("b{}", walker.below(3)).into_bytes()),
        Type::Blob | Type::Principal => return None,
        Type::Record(fields) => {
            let mut sampled = BTreeMap::new();
            for (name, field) in fields {
                sampled.insert(name.clone(), sample(field, walker)?);
            }
            Value::Record(sampled.into())
        }
        Type::List(item) => {
            let count = walker.below(3);
            Value::List((0..count).map(|_| sample(item, walker)).collect::<Option<_>>()?)
        }
        Type::Set(item) => {
            let count = walker.below(3);
            Value::Set((0..count).map(|_| sample(item, walker)).collect::<Option<_>>()?)
        }
        Type::Map(key, value) => {
            let count = walker.below(3);
            let entries = (0..count).map(|_| Some((sample(key, walker)?, sample(value, walker)?)));
            Value::Map(entries.collect::<Option<_>>()?)
        }
        Type::Sum(variants) => {
            let (variant, payload) = variants.iter().nth(walker.below(variants.len()))?;
            let payload = match payload {
                Some(payload) => Some(Box::new(sample(payload, walker)?)),
                None => None,
            };
            Value::Sum {
                variant: variant.clone(),
                payload,
            }
        }
        Type::Id(record) => Value::Id {
            record: record.clone(),
            id: OpaqueId::new(format!("r{}", walker.below(3))),
        },
        Type::ForeignId(alias) => Value::ForeignId {
            alias: alias.clone(),
            id: OpaqueId::new(format!("f{}", walker.below(2))),
        },
        Type::User => Value::User(OpaqueId::new(format!("u{}", walker.below(2)))),
    })
}

fn principal(walker: &mut Walker) -> Principal {
    let person = || OpaqueId::new("person".to_string());
    match walker.below(8) {
        0 => Principal::verified(CallerKind::Anonymous, OpaqueId::new("nobody".to_string()), None),
        1 => Principal::verified(CallerKind::App, OpaqueId::new("app".to_string()), None),
        2 => Principal::verified(CallerKind::Platform, OpaqueId::new("platform".to_string()), None),
        3 | 4 => Principal::verified(CallerKind::AgentForPerson, OpaqueId::new("agent".to_string()), Some(person())),
        _ => Principal::verified(CallerKind::Person, person(), Some(person())),
    }
}

const EVERY_CAUSE: [Cause; 6] = [
    Cause::Request,
    Cause::TimerFire,
    Cause::IntentDelivery,
    Cause::Message,
    Cause::ModuleAnswer,
    Cause::EffectAnswer,
];

/// A walk of moves made from one app's IR, requests above all, with one in eight refused for its input.
fn walk_over(app: &App) -> Result<Vec<Step>, String> {
    if app.actions.is_empty() {
        return Err("an app with no action walks nowhere".to_string());
    }
    let mut walker = Walker(SEED);
    let mut steps = Vec::new();
    for _ in 0..WALK {
        let action = &app.actions[walker.below(app.actions.len())];
        let mut input = Vec::new();
        for key in &action.input.keys {
            if !matches!(key.source, InputSource::Caller) {
                continue;
            }
            if let Some(value) = sample(&key.ty, &mut walker) {
                input.push((key.name.as_str().to_string(), value));
            }
        }
        match walker.below(8) {
            0 => {
                input.pop();
            }
            1 => input.push(("no_such_key".to_string(), Value::Bool(true))),
            _ => {}
        }
        let cause = if walker.below(4) == 0 { EVERY_CAUSE[walker.below(EVERY_CAUSE.len())] } else { Cause::Request };
        steps.push(Step {
            cause,
            request: MoveRequest {
                set: action.record.clone(),
                action: action.name.clone(),
                record: OpaqueId::new(format!("r{}", walker.below(3))),
                input,
                principal: principal(&mut walker),
                key: format!("a walk's key {}", steps.len()),
                trace_context: Vec::new(),
                platform_positions: Vec::new(),
                stored_bytes: None,
                only_roles: None,
                standing: CauseStanding::MayChangeApps,
                asked: None,
            },
        });
    }
    Ok(steps)
}

/// This walk with its names renamed, for the renamed app.
fn renamed_walk(steps: &[Step], renaming: &Renaming) -> Result<Vec<Step>, String> {
    let mut renamed = Vec::new();
    for step in steps {
        let mut input = Vec::new();
        for (key, value) in &step.request.input {
            input.push((renaming.name_or_word(key), renamed_value(value, renaming)?));
        }
        renamed.push(Step {
            cause: step.cause,
            request: MoveRequest {
                set: renaming.name(&step.request.set)?,
                action: renaming.name(&step.request.action)?,
                record: step.request.record.clone(),
                input,
                principal: step.request.principal.clone(),
                key: step.request.key.clone(),
                trace_context: step.request.trace_context.clone(),
                platform_positions: step.request.platform_positions.clone(),
                stored_bytes: None,
                only_roles: None,
                standing: CauseStanding::MayChangeApps,
                asked: None,
            },
        });
    }
    Ok(renamed)
}

fn renamed_value(value: &Value, renaming: &Renaming) -> Result<Value, String> {
    let each = |value: &Value| renamed_value(value, renaming);
    Ok(match value {
        Value::Record(fields) => {
            let mut renamed = BTreeMap::new();
            for (name, field) in fields {
                renamed.insert(renaming.name(name)?, each(field)?);
            }
            Value::Record(renamed.into())
        }
        Value::List(items) => Value::List(items.iter().map(each).collect::<Result<_, _>>()?),
        Value::Set(items) => Value::Set(items.iter().map(each).collect::<Result<_, _>>()?),
        Value::Map(entries) => {
            let mut renamed = BTreeMap::new();
            for (key, entry) in entries {
                renamed.insert(each(key)?, each(entry)?);
            }
            Value::Map(renamed.into())
        }
        Value::Sum { variant, payload } => Value::Sum {
            variant: renaming.name(variant)?,
            payload: match payload {
                Some(payload) => Some(Box::new(each(payload)?)),
                None => None,
            },
        },
        Value::Id { record, id } => Value::Id {
            record: renaming.name(record)?,
            id: id.clone(),
        },
        Value::ForeignId { alias, id } => Value::ForeignId {
            alias: renaming.name(alias)?,
            id: id.clone(),
        },
        Value::Bool(_) | Value::Int(_) | Value::Text(_) | Value::Time(_) | Value::Milliseconds(_) | Value::Blob(_) | Value::Bytes(_) | Value::User(_) | Value::Principal(_) => {
            value.clone()
        }
    })
}

/// One actor's rows behind the transaction, with all that crossed it.
struct Rows<'a> {
    rows: BTreeMap<Vec<u8>, Vec<u8>>,
    now: u64,
    /// Says what crossed, names turned the way the other app's are.
    said: Vec<String>,
    read: BTreeSet<Vec<u8>>,
    written: BTreeSet<Vec<u8>>,
    names: &'a dyn Fn(&str) -> String,
    shown: &'a dyn Fn(&CommitRecord) -> String,
}

impl Txn for Rows<'_> {
    fn now(&self) -> u64 {
        self.now
    }

    fn epoch(&self) -> u64 {
        1
    }

    fn get(&mut self, key: &[u8]) -> Result<Option<Vec<u8>>, MachineError> {
        self.said.push(format!("get {}", word_by_word(&String::from_utf8_lossy(key), self.names)));
        self.read.insert(key.to_vec());
        Ok(self.rows.get(key).cloned())
    }

    fn put(&mut self, key: &[u8], value: &[u8]) -> Result<(), MachineError> {
        let shown = if key.starts_with(LOG_PREFIX) {
            (self.shown)(&CommitRecord::from_row(value)?)
        } else {
            bag_of_words(value, self.names)
        };
        self.said.push(format!("put {} = {shown}", word_by_word(&String::from_utf8_lossy(key), self.names)));
        self.written.insert(key.to_vec());
        self.rows.insert(key.to_vec(), value.to_vec());
        Ok(())
    }

    fn delete(&mut self, key: &[u8]) -> Result<(), MachineError> {
        self.said.push(format!("delete {}", word_by_word(&String::from_utf8_lossy(key), self.names)));
        self.rows.remove(key);
        Ok(())
    }

    fn list(&mut self, prefix: &[u8], start: &[u8], most: usize) -> Result<Vec<Row>, MachineError> {
        self.said.push(format!(
            "list {} from {} at most {most}",
            word_by_word(&String::from_utf8_lossy(prefix), self.names),
            word_by_word(&String::from_utf8_lossy(start), self.names),
        ));
        self.read.insert(prefix.to_vec());
        let under = self.rows.iter().filter(|(key, _)| key.starts_with(prefix) && key.as_slice() >= start);
        Ok(under.take(most).map(|(key, value)| (key.clone(), value.clone())).collect())
    }

    fn send(&mut self, to: &str, id: u64, body: Vec<u8>) -> Result<(), MachineError> {
        self.said.push(format!("send {} {id} {}", word_by_word(to, self.names), bag_of_words(&body, self.names)));
        Ok(())
    }

    fn set_timer(&mut self, name: &str, deadline_ms: u64, payload: &[u8], retries: u32) -> Result<(), MachineError> {
        self.said.push(format!(
            "set timer {} at {deadline_ms} retries {retries}: {}",
            word_by_word(name, self.names),
            bag_of_words(payload, self.names),
        ));
        Ok(())
    }

    fn cancel_timer(&mut self, name: &str) -> Result<(), MachineError> {
        self.said.push(format!("cancel timer {}", word_by_word(name, self.names)));
        Ok(())
    }
}

/// This text with each word turned, the rest as it is.
/// The walk's log, as a follow-on's delivery stores the commit that left it: beside the machine, so it crosses nothing
/// the trace reads, as `armed_in_the_log` stores a fire's arming.
impl FixtureLog for Rows<'_> {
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
        let row = self.rows.get(&log_key(position));
        CommitRecord::from_row(row.ok_or_else(|| MachineError(format!("no commit at {position}")))?)
    }
}

fn word_by_word(text: &str, turn: &dyn Fn(&str) -> String) -> String {
    let mut out = String::new();
    let mut word = String::new();
    for c in text.chars() {
        if c.is_alphanumeric() || c == '_' {
            word.push(c);
        } else {
            out.push_str(&turn(&word));
            word.clear();
            out.push(c);
        }
    }
    out.push_str(&turn(&word));
    out
}

/// What bytes that hold names say, in no order: a row's bytes put a map's fields in their names' order, and that
/// order is what a rename changes.
fn bag_of_words(bytes: &[u8], turn: &dyn Fn(&str) -> String) -> String {
    let text = String::from_utf8_lossy(bytes);
    let mut words: Vec<String> = words_of(&text).map(turn).collect();
    words.sort();
    words.join(" ")
}

/// Debug text of what an error says, each word inside quotes turned: the rest is the type's own words.
fn quoted_words(text: &str, turn: &dyn Fn(&str) -> String) -> String {
    let parts = text.split('"').enumerate();
    let turned = parts.map(|(at, part)| if at % 2 == 1 { word_by_word(part, turn) } else { part.to_string() });
    turned.collect::<Vec<_>>().join("\"")
}

/// What a value says with its names turned, in an order the names do not decide.
fn show_value(value: &Value, turn: &dyn Fn(&str) -> String) -> String {
    let each = |value: &Value| show_value(value, turn);
    match value {
        Value::Bool(held) => held.to_string(),
        Value::Int(number) => format!("{number:?}"),
        Value::Text(text) => format!("{:?}", turn(text)),
        Value::Time(time) => format!("{time:?}"),
        Value::Milliseconds(number) => format!("ms {number:?}"),
        Value::Blob(blob) => format!("{blob:?}"),
        Value::Bytes(bytes) => format!("{bytes:?}"),
        Value::Record(fields) => {
            let mut shown: Vec<String> = fields.iter().map(|(name, field)| format!("{}: {}", turn(name.as_str()), each(field))).collect();
            shown.sort();
            format!("{{{}}}", shown.join(", "))
        }
        Value::List(items) => format!("[{}]", items.iter().map(each).collect::<Vec<_>>().join(", ")),
        Value::Set(items) => {
            let mut shown: Vec<String> = items.iter().map(each).collect();
            shown.sort();
            format!("set({})", shown.join(", "))
        }
        Value::Map(entries) => {
            let mut shown: Vec<String> = entries.iter().map(|(key, entry)| format!("{} -> {}", each(key), each(entry))).collect();
            shown.sort();
            format!("map({})", shown.join(", "))
        }
        Value::Sum { variant, payload } => match payload {
            Some(payload) => format!("{}({})", turn(variant.as_str()), each(payload)),
            None => turn(variant.as_str()),
        },
        Value::Id { record, id } => format!("{}#{}", turn(record.as_str()), id.as_str()),
        Value::ForeignId { alias, id } => format!("{}##{}", turn(alias.as_str()), id.as_str()),
        Value::User(id) => format!("user {}", id.as_str()),
        Value::Principal(principal) => format!("{principal:?}"),
    }
}

/// A refusal with its names turned. A sentence is what its author wrote, which a rename does not touch.
fn show_refusal(reason: &RefusedFor, turn: &dyn Fn(&str) -> String) -> String {
    match reason {
        RefusedFor::UndeclaredAction => "undeclared action".to_string(),
        RefusedFor::InvalidId => "invalid id".to_string(),
        RefusedFor::BadInput { why } => format!("bad input {}", quoted_words(why, turn)),
        RefusedFor::RecordExists => "record exists".to_string(),
        RefusedFor::NoSuchRecord => "no such record".to_string(),
        RefusedFor::WrongStatus => "wrong status".to_string(),
        RefusedFor::Guard { sentence } => format!("guard {:?}", sentence.0),
        RefusedFor::NoSuchChild { record } => format!("no such child {}", turn(record.as_str())),
        RefusedFor::ChildExists { record } => format!("child exists {}", turn(record.as_str())),
        RefusedFor::ChildOfAnother { record } => format!("child of another {}", turn(record.as_str())),
        RefusedFor::RuleBroken { rule, sentence } => format!("rule {} broken: {:?}", turn(rule.as_str()), sentence.0),
        RefusedFor::RuleUnreadable { rule, why } => format!("rule {} unreadable: {}", turn(rule.as_str()), quoted_words(why, turn)),
        RefusedFor::EffectCannotApply { effect } => format!("effect {} cannot apply", turn(effect.as_str())),
        RefusedFor::CouldNotRun { why } => format!("could not run: {}", quoted_words(why, turn)),
        RefusedFor::PolicyRefused => "policy refused".to_string(),
        RefusedFor::EngineError { why } => format!("engine error: {}", quoted_words(why, turn)),
        RefusedFor::NoKey => "no key".to_string(),
        RefusedFor::KeyConflict => "key conflict".to_string(),
        RefusedFor::RecordMoved => "record moved".to_string(),
        RefusedFor::AppHeld => "app held".to_string(),
        RefusedFor::NeedsClaims { position, claims, .. } => {
            let keys: Vec<String> = claims.iter().map(|one| turn(one.key.as_str())).collect();
            format!("needs claims at {position} on {keys:?}")
        }
        RefusedFor::KeyHeld { key, .. } => format!("key {} held", turn(key.as_str())),
        RefusedFor::DispatchTransient => "dispatch transient".to_string(),
    }
}

fn show_commit(commit: &CommitRecord, turn: &dyn Fn(&str) -> String) -> String {
    let mut written: Vec<String> = commit
        .written
        .iter()
        .map(|one| {
            format!(
                "{}#{} {}",
                turn(one.record.as_str()),
                one.id.as_str(),
                show_value(&Value::Record(one.fields.clone().into()), turn),
            )
        })
        .collect();
    written.sort();
    format!(
        "at {} {} by {:?} as {:?} at {:?} wrote [{}] refused {}",
        commit.position,
        turn(commit.action.as_str()),
        commit.cause,
        commit.principal,
        commit.commit_time,
        written.join("; "),
        commit.refused.as_ref().map(|reason| show_refusal(reason, turn)).unwrap_or_default(),
    )
}

fn show_reply(reply: &MoveReply, turn: &dyn Fn(&str) -> String) -> String {
    match reply {
        MoveReply::Applied { position } => format!("applied at {position}"),
        MoveReply::Replayed { position } => format!("replayed {position}"),
        MoveReply::Refused { reason } => format!("refused {}", show_refusal(reason, turn)),
        MoveReply::BeforeItsKey { why } => format!("before its key: {why}"),
    }
}

/// What a walk did.
struct Trace {
    said: Vec<String>,
    applied: BTreeSet<String>,
    read: BTreeSet<Vec<u8>>,
    written: BTreeSet<Vec<u8>>,
}

fn serving() -> Serving {
    Serving {
        bundle: "a fixture's bundle".to_string(),
        control_position: 0,
    }
}

/// The timer a walk's fires come from, by a name no rename touches.
const FIRE: &str = "fire";

/// A commit in the log that arms this move's fire, due by now and writing nothing, and the move as that arming
/// fires it. A delivery with no arming fires nothing, so a walk's fire would show nothing of the path it is here
/// for. The commit is the fixture's, so it goes into the rows behind the seam and crosses nothing the trace reads.
fn armed_in_the_log(one: &MoveRequest, rows: &mut Rows<'_>) -> Result<MoveRequest, String> {
    let timer = Name::parse(FIRE).map_err(|why| format!("{why:?}"))?;
    let armed_at = u64::try_from(rows.rows.len()).map_err(|why| format!("{why:?}"))?;
    let due = Time(Int::from_i128(i128::from(rows.now)));
    let arming = CommitRecord {
        position: armed_at,
        action: one.action.clone(),
        cause: CommitCause::Move(Cause::Request),
        principal: one.principal.clone(),
        commit_time: due.clone(),
        written: Vec::new(),
        key: CommitKey::Caller(format!("a walk's arming {armed_at}")),
        params_digest: Vec::new(),
        bundle: serving().bundle,
        control_position: serving().control_position,
        platform_positions: Vec::new(),
        follow_ons: vec![Planned::ArmTimer {
            timer: timer.clone(),
            at: Value::Time(due.clone()),
            input: BTreeMap::new(),
        }],
        follow_on_keys: vec![CommitKey::Kernel(format!("a walk's fire {armed_at}").into_bytes())],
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
    let row = arming.to_row().map_err(|why| format!("{why:?}"))?;
    // It stands in for the commit that armed it, so the next commit's reading its head is a read of what this log wrote.
    rows.written.insert(log_key(armed_at));
    rows.rows.insert(log_key(armed_at), row);
    Ok(MoveRequest {
        key: fire_key(armed_at, &timer),
        ..one.clone()
    })
}

/// One walk on the kernel machine. `turn` says a name the way the trace to compare with does.
fn run_walk(app: &App, steps: &[Step], turn: &dyn Fn(&str) -> String) -> Result<Trace, String> {
    let mut machine = with_authorizer(TransitionTable::new(app.clone()), serving());
    // Another actor of the app, which sends the walk's messages.
    let mut sender = with_authorizer(TransitionTable::new(app.clone()), serving());
    let shown = |commit: &CommitRecord| show_commit(commit, turn);
    let mut rows = Rows {
        rows: BTreeMap::new(),
        now: 1_000,
        said: Vec::new(),
        read: BTreeSet::new(),
        written: BTreeSet::new(),
        names: turn,
        shown: &shown,
    };
    let mut applied = BTreeSet::new();
    for step in steps {
        rows.now = rows.now.saturating_add(1_000);
        let reply = match step.cause {
            Cause::Request => {
                let bytes = step.request.to_bytes().map_err(|why| format!("{why:?}"))?;
                machine.handle(&bytes, &mut rows).and_then(|reply| MoveReply::from_bytes(&reply))
            }
            Cause::TimerFire => {
                let fire = armed_in_the_log(&step.request, &mut rows)?;
                let timer = DueTimer {
                    name: FIRE.to_string(),
                    deadline_ms: rows.now,
                    attempt: 0,
                    payload: fire.to_bytes().map_err(|why| format!("{why:?}"))?,
                };
                machine.on_timer(&timer, &mut rows).map(|()| MoveReply::Applied { position: 0 })
            }
            Cause::IntentDelivery | Cause::Message | Cause::ModuleAnswer | Cause::EffectAnswer => {
                let machines = (&mut machine, &mut sender);
                deliver_follow_on(machines, (app, &serving()), &step.request, step.cause, &mut rows)
                    .map(|(reply, _)| reply)
            }
        };
        let said = match &reply {
            Ok(reply) => show_reply(reply, turn),
            Err(why) => quoted_words(&format!("could not run: {why:?}"), turn),
        };
        rows.said.push(said);
        if let Ok(MoveReply::Applied { .. }) = reply
            && step.cause == Cause::Request
        {
            applied.insert(step.request.action.as_str().to_string());
        }
    }
    Ok(Trace {
        said: rows.said,
        applied,
        read: rows.read,
        written: rows.written,
    })
}

// ---- rename ----

fn rename(bundles: &[String]) -> Result<Vec<String>, String> {
    if bundles.is_empty() {
        return Err("no bundle to rename".to_string());
    }
    let mut broken = closed_kinds();
    for directory in bundles {
        let bundle = read_bundle(directory)?;
        broken.extend(dropped_inputs(&bundle));
        broken.extend(own_option_refused(&bundle));
        broken.extend(rename_one(&bundle)?);
    }
    Ok(broken)
}

fn closed_kinds() -> Vec<String> {
    let kinds: Vec<String> = KINDS.iter().map(|kind| format!("{kind:?}")).collect();
    if kinds == CLOSED_KINDS.map(str::to_string) {
        Vec::new()
    } else {
        vec![format!("the IR's kinds are {kinds:?}, and a new one is a SPEC change")]
    }
}

fn dropped_inputs(bundle: &Bundle) -> Vec<String> {
    let mut broken = Vec::new();
    for path in DROPPED_INPUTS {
        let mut files = vec![BundleFile {
            path: bundle.spec_path.clone(),
            text: bundle.spec.clone(),
        }];
        files.extend(bundle.rest.iter().cloned());
        files.push(BundleFile {
            path: path.to_string(),
            text: "a file v2 drops".to_string(),
        });
        match load(&files, &CEILINGS) {
            Err(LoadRefusal::NotOfABundle { path: refused }) if refused == path => {}
            other => broken.push(format!(
                "{}: a bundle holding {path} must be refused as no part of a bundle, and was {:?}",
                bundle.name,
                other.map(|_| "taken")
            )),
        }
    }
    broken
}

/// The IR reads a key's optional type by its two variants' names, so no app may declare them: if one could, the
/// kernel would be keying on a name an app chose.
fn own_option_refused(bundle: &Bundle) -> Vec<String> {
    let declaring = bundle.spec.replacen("type Msg = NoMsgs", "type Maybe = None | Some(int)\n  type Msg = NoMsgs", 1);
    if declaring == bundle.spec {
        return vec![format!("{}: nowhere to declare a type of the library's variants", bundle.name)];
    }
    match generate_marked_part(&declaring) {
        Err(refusal) if refusal.reason == Reason::RepeatedName => Vec::new(),
        Err(refusal) => vec![format!("{}: an app's own None and Some are refused as {refusal:?}", bundle.name)],
        Ok(_) => vec![format!(
            "{}: an app declared its own None and Some, and the IR would read them as the library's optional type",
            bundle.name
        )],
    }
}

fn rename_one(bundle: &Bundle) -> Result<Vec<String>, String> {
    let name = &bundle.name;
    let first = load_with_spec(bundle, &bundle.spec).map_err(|why| format!("{name}: {why:?}"))?;
    let renaming = Renaming::of(&bundle.spec, &first.ir);
    let renamed_spec = generate_marked_part(&renaming.spec(&bundle.spec)).map_err(|why| format!("{name}, renamed: {why:?}"))?;
    let second = load_with_spec(bundle, &renamed_spec).map_err(|why| format!("{name}, renamed: {why:?}"))?;

    let mut broken = Vec::new();
    let first_names = names_in(&first.ir);
    let second_names = names_in(&second.ir);
    let expected: BTreeSet<String> = first_names.iter().map(|word| renaming.name_or_word(word)).collect();
    if expected != second_names {
        let missing: Vec<_> = expected.difference(&second_names).collect();
        let extra: Vec<_> = second_names.difference(&expected).collect();
        broken.push(format!("{name}: renamed, its IR's names differ: {missing:?} went and {extra:?} came"));
    }
    if name == "registry" {
        let kept: Vec<_> = first_names.intersection(&renaming.library).filter(|word| !THE_LIBRARY_OPTION.contains(&word.as_str())).collect();
        if !kept.is_empty() {
            return Err(format!("{name} declares words of the library, which a rename leaves alone: {kept:?}"));
        }
        for wanted in WHAT_V1_SPECIAL_CASED {
            if !first_names.contains(wanted) {
                return Err(format!("{name} no longer declares {wanted}"));
            }
        }
    }

    let steps = walk_over(&first.ir)?;
    let renamed_steps = renamed_walk(&steps, &renaming)?;
    let turned = |text: &str| renaming.name_or_word(text);
    let same = |text: &str| text.to_string();
    let one = run_walk(&first.ir, &steps, &turned)?;
    let two = run_walk(&second.ir, &renamed_steps, &same)?;
    let mut differences = 0;
    for (at, (said, other)) in one.said.iter().zip(&two.said).enumerate() {
        if said != other {
            differences += 1;
            if differences <= 3 {
                broken.push(format!("{name}: renaming changed the trace at line {at}:\n  {said}\n  {other}"));
            }
        }
    }
    if one.said.len() != two.said.len() {
        broken.push(format!("{name}: renaming changed the trace's length, {} to {}", one.said.len(), two.said.len()));
    }
    if one.applied.is_empty() {
        broken.push(format!("{name}: no move of the walk applied, so it shows nothing"));
    }
    if name == "registry" {
        for action in &first.ir.actions {
            let owned = first.ir.record(&action.record).is_some_and(|record| record.parent.is_some());
            if !owned && !one.applied.contains(action.name.as_str()) {
                broken.push(format!("{name}: {} never applied, so the walk shows nothing of it", action.name.as_str()));
            }
        }
    }
    println!(
        "{name}: {} declared names renamed, {} trace lines, {} moves applied",
        renaming.declared.len(),
        one.said.len(),
        one.applied.len()
    );
    Ok(broken)
}

// ---- reads ----

fn reads(bundles: &[String]) -> Result<Vec<String>, String> {
    let mut broken = Vec::new();
    for directory in bundles {
        let bundle = read_bundle(directory)?;
        let name = &bundle.name;
        let app = load_with_spec(&bundle, &bundle.spec).map_err(|why| format!("{name}: {why:?}"))?.ir;
        let same = |text: &str| text.to_string();
        let trace = run_walk(&app, &walk_over(&app)?, &same)?;
        let on_bad_bytes = bad_bytes(&app, &same);
        if trace.read.is_empty() || trace.written.is_empty() {
            broken.push(format!("{name}: the walk read or wrote nothing, so it shows nothing"));
        }
        for read in trace.read.iter().chain(&on_bad_bytes) {
            let text = String::from_utf8_lossy(read).to_string();
            if read.is_empty() {
                broken.push(format!("{name}: the machine read under no prefix at all"));
            } else if !trace.written.iter().any(|written| written.starts_with(read)) {
                broken.push(format!("{name}: the machine read {text:?}, under which it writes nothing"));
            }
        }
    }
    Ok(broken)
}

/// What the machine reads when what it was handed is no move: where a reader of an old layout would look.
fn bad_bytes(app: &App, same: &dyn Fn(&str) -> String) -> BTreeSet<Vec<u8>> {
    let mut machine = with_authorizer(TransitionTable::new(app.clone()), serving());
    let shown = |commit: &CommitRecord| show_commit(commit, same);
    let mut rows = Rows {
        rows: BTreeMap::new(),
        now: 1_000,
        said: Vec::new(),
        read: BTreeSet::new(),
        written: BTreeSet::new(),
        names: same,
        shown: &shown,
    };
    // Whatever becomes of these, only where they look counts here.
    drop(machine.handle(b"not a move", &mut rows));
    let timer = DueTimer {
        name: "fire".to_string(),
        deadline_ms: 0,
        attempt: 0,
        payload: b"not a move".to_vec(),
    };
    drop(machine.on_timer(&timer, &mut rows));
    rows.read
}
