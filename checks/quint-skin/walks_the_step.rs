//! `checks/49-quint-walks-the-step` (S-VERIFY-05): what the pinned Quint does with a sample app is what the one step does.
//!
//! `quint run --mbt` writes, for each step of a walk, the state after it, the action it took and what it picked. Each
//! such move goes through the one loader's IR and the one step on the state before it, and what the step leaves must
//! be what Quint's next state holds, record by record, with the follow-ons it asks for. The script builds this against
//! v2's crates. Each argument past the first two is a spec to walk in place of the samples, so that the private
//! corpus can be walked where it lives.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::process::{Child, Command, ExitCode, Stdio};

use temper_check::loader::{BundleFile, generate_marked_part, load};
use temper_check::loader_checks::Ceilings;
use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Effect, Target};
use temper_ir::kinds::expr::{Context, Expr, UnaryOp};
use temper_ir::kinds::principal::{CallerKind, Cause, Principal};
use temper_ir::limits::Milliseconds;
use temper_ir::schema::{InputSource, ServerSource, ServerValues};
use temper_ir::values::{Blob, Int, Name, OpaqueId, Time, Type, Value};
use temper_step::interpret::Tables;
use temper_step::one_move::{rule_reads_true, step_rule_reads_true};
use temper_step::rule_checks::CheckOver;
use temper_step::{ActorRecords, Move, Planned, Refusal, StepError, StepOutcome, TransitionTable, step};

const CEILINGS: Ceilings = Ceilings {
    destination_deadline: Milliseconds(30_000),
};
/// The samples walked, each with its own file, and how many seeds and steps each takes.
const SAMPLES: [(&str, &[&str]); 13] = [
    ("checks/quint-skin/apps/parcels.qnt", &[]),
    ("checks/quint-skin/apps/shelves.qnt", &[]),
    ("checks/quint-skin/apps/pagers.qnt", &[]),
    // The retired sample's makes took ids from its fields, which a typed make refuses (decision 191 (p)), so this walks
    // the same app with each make under the tour's own id.
    ("checks/quint-skin/apps/tours.qnt", &[]),
    ("checks/quint-skin/apps/watchers.qnt", &[]),
    ("checks/admission-binary/app.qnt", &[]),
    ("checks/kernel-generic/registry/registry.qnt", &[]),
    // A child a request makes, whose move names its parent's id: none is made under an id that names no parent.
    ("checks/group-reads/peg.qnt", &[]),
    // A child whose move reads its own type's records in its group.
    ("checks/group-reads/shelf.qnt", &[]),
    // A group three types deep, whose middle record's guard reads the seats of its whole group.
    ("checks/group-reads/hall.qnt", &[]),
    // A timer on a status, whose arming and cancel the step works out and the generator's wrapper writes too.
    ("checks/status-timers/waits.qnt", &[]),
    // A wait counted from other waits: a sum and a difference of two durations, and a choice between them.
    ("checks/quint-skin/apps/waits_counted.qnt", &[]),
    (
        "checks/quint-skin/shop/shop.qnt",
        &["checks/quint-skin/shop/score.rs", "checks/quint-skin/shop/charge.rs"],
    ),
];
const SEEDS: u64 = 12;
/// How many of a sample's walks Quint makes at once. Each is still read in the order of its seed, and none past the
/// first that fails, so what this finds is what one walk at a time would find.
const WALKS_AT_ONCE: usize = 4;
const STEPS: usize = 40;
/// So few moves compared would say nothing of the step.
const MOVES_AT_LEAST: u64 = 100;
/// Later moves of a child, which Quint takes only on the ids of the children its parent made: a book's two, which read
/// the other books of its shelf, a label's scan, and a room's add_seat, a middle record's, which reads its whole hall:
/// names no other sample's move has.
const CHILD_MOVES: [&str; 4] = ["lend", "bring_back", "scan", "add_seat"];
/// The times the kernel keeps on a record, which are not Quint's: its stubs read as this.
const STAMPS: [&str; 2] = ["created", "updated"];

/// Just enough JSON for what Quint writes.
#[derive(Clone, Debug, PartialEq)]
enum Json {
    Null,
    Bool(bool),
    Number(i128),
    Str(String),
    Arr(Vec<Json>),
    Obj(BTreeMap<String, Json>),
}

impl Json {
    fn parse(text: &str) -> Result<Self, String> {
        let bytes = text.as_bytes();
        let mut at = 0;
        let value = Self::value(bytes, &mut at)?;
        Ok(value)
    }

    fn spaces(bytes: &[u8], at: &mut usize) {
        while bytes.get(*at).is_some_and(u8::is_ascii_whitespace) {
            *at += 1;
        }
    }

    fn value(bytes: &[u8], at: &mut usize) -> Result<Self, String> {
        Self::spaces(bytes, at);
        match bytes.get(*at) {
            Some(b'{') => {
                *at += 1;
                let mut fields = BTreeMap::new();
                loop {
                    Self::spaces(bytes, at);
                    match bytes.get(*at) {
                        Some(b'}') => {
                            *at += 1;
                            return Ok(Self::Obj(fields));
                        }
                        Some(b',') => *at += 1,
                        _ => {
                            let Self::Str(key) = Self::value(bytes, at)? else {
                                return Err(format!("a key at byte {at}"));
                            };
                            Self::spaces(bytes, at);
                            *at += 1;
                            fields.insert(key, Self::value(bytes, at)?);
                        }
                    }
                }
            }
            Some(b'[') => {
                *at += 1;
                let mut items = Vec::new();
                loop {
                    Self::spaces(bytes, at);
                    match bytes.get(*at) {
                        Some(b']') => {
                            *at += 1;
                            return Ok(Self::Arr(items));
                        }
                        Some(b',') => *at += 1,
                        _ => items.push(Self::value(bytes, at)?),
                    }
                }
            }
            Some(b'"') => {
                *at += 1;
                let mut text = Vec::new();
                loop {
                    match bytes.get(*at).copied() {
                        Some(b'"') => {
                            *at += 1;
                            return String::from_utf8(text).map(Self::Str).map_err(|why| why.to_string());
                        }
                        Some(b'\\') => {
                            *at += 1;
                            match bytes.get(*at).copied() {
                                Some(b'n') => text.push(b'\n'),
                                Some(b't') => text.push(b'\t'),
                                Some(other) => text.push(other),
                                None => return Err("an escape at the end".to_string()),
                            }
                            *at += 1;
                        }
                        Some(byte) => {
                            text.push(byte);
                            *at += 1;
                        }
                        None => return Err("a text with no end".to_string()),
                    }
                }
            }
            Some(b't') => {
                *at += 4;
                Ok(Self::Bool(true))
            }
            Some(b'f') => {
                *at += 5;
                Ok(Self::Bool(false))
            }
            Some(b'n') => {
                *at += 4;
                Ok(Self::Null)
            }
            Some(_) => {
                let start = *at;
                while bytes.get(*at).is_some_and(|byte| byte.is_ascii_digit() || *byte == b'-') {
                    *at += 1;
                }
                let digits = std::str::from_utf8(&bytes[start..*at]).map_err(|why| why.to_string())?;
                digits.parse().map(Self::Number).map_err(|_| format!("what is at byte {start}"))
            }
            None => Err("the end of the text".to_string()),
        }
    }

    fn get(&self, key: &str) -> &Self {
        static NOTHING: Json = Json::Null;
        match self {
            Self::Obj(fields) => fields.get(key).unwrap_or(&NOTHING),
            _ => &NOTHING,
        }
    }

    /// What a value of an option holds, if it holds anything.
    fn some(&self) -> Option<&Self> {
        (self.get("tag") == &Self::Str("Some".to_string())).then(|| self.get("value"))
    }

    fn int(&self) -> Option<i128> {
        match (self, self.get("#bigint")) {
            (Self::Number(number), _) => Some(*number),
            (_, Self::Str(digits)) => digits.parse().ok(),
            _ => None,
        }
    }

    fn text(&self) -> Option<&str> {
        match self {
            Self::Str(text) => Some(text),
            _ => None,
        }
    }

    fn items(&self) -> &[Self] {
        match self {
            Self::Arr(items) => items,
            _ => &[],
        }
    }
}

fn name(text: &str) -> Result<Name, String> {
    Name::parse(text).map_err(|why| format!("{text}: {why:?}"))
}

/// A child's id as the step makes one, from its parent's and a part: an id is a path to Quint and opaque to the IR.
fn id_of_path(path: &[Json]) -> Option<OpaqueId> {
    let mut parts = path.iter().map(Json::text);
    let mut id = parts.next()??.to_string();
    for part in parts {
        id = format!("{id}.{}", part?);
    }
    Some(OpaqueId::new(id))
}

/// The actor of an id, which is its first part, and its id.
fn actor_and_id(json: &Json) -> Option<(String, OpaqueId)> {
    let path = json.get("value").items();
    Some((path.first()?.text()?.to_string(), id_of_path(path)?))
}

/// Each name the spec gives a wire name for, as Quint has it and as the IR does.
type Wires = BTreeMap<String, String>;

/// A value of Quint's as the IR holds a value of this type.
fn value_of(json: &Json, ty: &Type, wires: &Wires) -> Result<Value, String> {
    let wrong = || format!("{json:?} is no {ty:?}");
    let int = || json.int().map(Int::from_i128).ok_or_else(wrong);
    Ok(match ty {
        Type::Bool => match json {
            Json::Bool(value) => Value::Bool(*value),
            _ => return Err(wrong()),
        },
        Type::Int => Value::Int(int()?),
        Type::Text => Value::Text(json.text().ok_or_else(wrong)?.to_string().into()),
        Type::Time => Value::Time(Time(int()?)),
        Type::Milliseconds => Value::Milliseconds(int()?),
        Type::Blob => {
            let blob = json.get("value");
            let hash = blob.get("hash").text().ok_or_else(wrong)?.as_bytes().to_vec();
            let size = blob.get("size").int().ok_or_else(wrong)?;
            Value::Blob(Blob {
                hash,
                size: temper_ir::limits::Bytes(u64::try_from(size).map_err(|_| wrong())?),
            })
        }
        // Quint holds bytes as `BytesOf(List[int])`, one int per byte.
        Type::Bytes => Value::Bytes(
            json.get("value")
                .items()
                .iter()
                .map(|one| one.int().and_then(|byte| u8::try_from(byte).ok()))
                .collect::<Option<_>>()
                .ok_or_else(wrong)?,
        ),
        Type::Record(fields) => {
            let mut held = BTreeMap::new();
            for (field, ty) in fields {
                held.insert(field.clone(), value_of(json.get(field.as_str()), ty, wires)?);
            }
            Value::Record(held.into())
        }
        Type::List(item) => {
            Value::List(json.items().iter().map(|one| value_of(one, item, wires)).collect::<Result<_, _>>()?)
        }
        Type::Set(item) => Value::Set(
            json.get("#set").items().iter().map(|one| value_of(one, item, wires)).collect::<Result<_, _>>()?,
        ),
        Type::Map(key, value) => {
            let mut held = BTreeMap::new();
            for entry in json.get("#map").items() {
                let [one, other] = entry.items() else {
                    return Err(wrong());
                };
                held.insert(value_of(one, key, wires)?, value_of(other, value, wires)?);
            }
            Value::Map(held.into())
        }
        Type::Sum(variants) => {
            let tag = json.get("tag").text().ok_or_else(wrong)?;
            let variant = name(wires.get(tag).map_or(tag, String::as_str))?;
            let payload = variants.get(&variant).ok_or_else(wrong)?;
            Value::Sum {
                payload: match payload {
                    Some(ty) => Some(Box::new(value_of(json.get("value"), ty, wires)?)),
                    None => None,
                },
                variant,
            }
        }
        Type::Id(record) => Value::Id {
            record: record.clone(),
            id: actor_and_id(json).ok_or_else(wrong)?.1,
        },
        Type::ForeignId(alias) => Value::ForeignId {
            alias: alias.clone(),
            id: OpaqueId::new(json.get("value").text().ok_or_else(wrong)?.to_string()),
        },
        Type::User => Value::User(OpaqueId::new(json.get("value").text().ok_or_else(wrong)?.to_string())),
        Type::Principal => Value::Principal(principal_of(json).ok_or_else(wrong)?),
    })
}

fn principal_of(json: &Json) -> Option<Principal> {
    let person = |of: &Json| Some(OpaqueId::new(of.get("value").text()?.to_string()));
    let value = json.get("value");
    Some(match json.get("tag").text()? {
        "Person" => Principal::verified(CallerKind::Person, person(value)?, person(value)),
        "AgentFor" => Principal::verified(
            CallerKind::AgentForPerson,
            OpaqueId::new(value.get("agent").text()?.to_string()),
            person(value.get("person")),
        ),
        "FromApp" => Principal::verified(CallerKind::App, OpaqueId::new(value.text()?.to_string()), None),
        "ThePlatform" => Principal::verified(CallerKind::Platform, OpaqueId::new("platform".to_string()), None),
        "Nobody" => Principal::verified(CallerKind::Anonymous, OpaqueId::new("nobody".to_string()), None),
        _ => return None,
    })
}

/// A sample read: what the one loader made of it and where Quint keeps each record type's table.
struct Spec {
    table: TransitionTable,
    /// The variable of each record type's rows and the one of what its last move left, by the type.
    variables: BTreeMap<Name, String>,
    wires: Wires,
    main: String,
    text: String,
}

/// Each wire name the spec declares. A plain reading of a file the loader has taken.
fn wires_of(text: &str) -> Wires {
    let quoted = |rest: &str| rest.split('"').next().unwrap_or_default().to_string();
    let mut wires = Wires::new();
    for line in text.lines() {
        // A spec may list several on one line.
        for entry in line.split("quint: \"").skip(1) {
            if let Some((quint, wire)) = entry.split_once("wire: \"") {
                wires.insert(quoted(quint), quoted(wire));
            }
        }
    }
    wires
}

/// Each record module's name, by the record it declares, and the last module, the app's. A plain reading of a file the
/// loader has taken.
fn modules_of(text: &str) -> Result<(BTreeMap<Name, String>, String), String> {
    let mut variables = BTreeMap::new();
    let mut last = None;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("module ") {
            last = rest.split_whitespace().next().map(str::to_string);
        }
        if let Some(rest) = line.trim_start().strip_prefix("pure val record: RecordDecl = { name: \"") {
            let record = rest.split('"').next().unwrap_or_default();
            let module = last.clone().ok_or("a record before any module")?;
            variables.insert(name(record)?, module);
        }
    }
    Ok((variables, last.ok_or("no module")?))
}

fn read_spec(path: &Path, modules: &[String]) -> Result<Spec, String> {
    let authored = fs::read_to_string(path).map_err(|why| format!("{}: {why}", path.display()))?;
    let text = generate_marked_part(&authored).map_err(|why| format!("{}: {why:?}", path.display()))?;
    let mut files = vec![BundleFile {
        path: "spec.qnt".to_string(),
        text: text.clone(),
    }];
    for module in modules {
        files.push(BundleFile {
            path: module.clone(),
            text: fs::read_to_string(module).map_err(|why| format!("{module}: {why}"))?,
        });
    }
    let admitted = load(&files, &CEILINGS).map_err(|why| format!("{}: {why:?}", path.display()))?;
    let (variables, main) = modules_of(&text)?;
    Ok(Spec {
        table: TransitionTable::new(admitted.ir),
        variables,
        wires: wires_of(&text),
        main,
        text,
    })
}

/// One record of a state, as a stored record holds it: its fields, and the kernel's two times as Quint's stubs read.
fn stored_fields(app: &App, record: &Name, row: &Json, wires: &Wires) -> Result<BTreeMap<Name, Value>, String> {
    let declared = app.record(record).ok_or_else(|| format!("{} is not declared", record.as_str()))?;
    let mut fields = BTreeMap::new();
    for field in &declared.fields {
        // A row holds a field by its Quint name, where the spec gives it another on the wire.
        let quint = wires.iter().find(|(_, wire)| wire.as_str() == field.name.as_str());
        let label = quint.map_or(field.name.as_str(), |(quint, _)| quint.as_str());
        fields.insert(field.name.clone(), value_of(row.get(label), &field.ty, wires)?);
    }
    for stamp in STAMPS {
        fields.insert(name(stamp)?, Value::Time(Time(Int::from_i128(0))));
    }
    Ok(fields)
}

/// Each record of this actor, by type and id, in this state.
fn rows_of(spec: &Spec, state: &Json, actor: &str) -> Result<BTreeMap<(Name, OpaqueId), BTreeMap<Name, Value>>, String> {
    let mut rows = BTreeMap::new();
    for (record, variable) in &spec.variables {
        for entry in state.get(&format!("{variable}_rows")).get("#map").items() {
            let [key, row] = entry.items() else {
                return Err("a table's entry is no pair".to_string());
            };
            let (of, id) = actor_and_id(key).ok_or("a row's id is no id")?;
            if of == actor {
                rows.insert((record.clone(), id), stored_fields(spec.table.app(), record, row, &spec.wires)?);
            }
        }
    }
    Ok(rows)
}

fn without_stamps(fields: &BTreeMap<Name, Value>) -> BTreeMap<Name, Value> {
    let mut left = fields.clone();
    left.retain(|field, _| !STAMPS.contains(&field.as_str()));
    left
}

/// The action a walk's move takes, by the name Quint's template has for it. A wire name is the same word in another form.
fn action_named<'a>(app: &'a App, quint: &str) -> Option<&'a Action> {
    let plain = |text: &str| text.replace('_', "").to_ascii_lowercase();
    app.actions.iter().find(|action| plain(action.name.as_str()) == plain(quint))
}

/// A table of this actor's records for each type of its group, as a rule reads them.
fn tables_of(spec: &Spec, state: &Json, actor: &str) -> Result<Tables<Value>, String> {
    let mut tables: Tables<Value> = Tables::new();
    for record in spec.variables.keys() {
        tables.entry(record.clone()).or_insert_with(|| Value::Map(BTreeMap::new().into()));
    }
    for ((record, id), fields) in rows_of(spec, state, actor)? {
        if let Some(Value::Map(rows)) = tables.get_mut(&record) {
            rows.insert(Value::Id { record, id }, Value::Record(fields.into()));
        }
    }
    Ok(tables)
}

/// Does this rule, as the app's table checks it, hold of what Quint's next state leaves? The two states' rows hold the
/// same two times, so all that differs between them is what the move changed.
fn holds_on_quints_state(
    spec: &Spec,
    rule: &Name,
    (before, after): (&Json, &Json),
    actor: &str,
    one: &Move,
) -> Result<bool, String> {
    let Some(check) = spec.table.checks().iter().find(|check| check.rule() == rule) else {
        return Err(format!("the step refused for the rule {}, which has no check", rule.as_str()));
    };
    let (was, next) = (tables_of(spec, before, actor)?, tables_of(spec, after, actor)?);
    let (now, who) = (&one.now, &one.principal);
    Ok(match check.over() {
        CheckOver::EachRecordWritten { record } => {
            let rows = rows_of(spec, after, actor)?;
            let mut mine = rows.iter().filter(|((of, _), _)| of == record);
            mine.all(|((of, id), fields)| {
                let row = Value::Record(fields.clone().into());
                let id = Value::Id {
                    record: of.clone(),
                    id: id.clone(),
                };
                rule_reads_true(&spec.table, check.holds(), &next, Some((&row, &id)), now, who)
            })
        }
        CheckOver::NextTables { .. } => rule_reads_true(&spec.table, check.holds(), &next, None, now, who),
        CheckOver::BeforeAndAfter { .. } => step_rule_reads_true(&spec.table, check.holds(), (&was, &next), now, who),
    })
}

/// This expression, and each inside it, wherever it goes.
fn any_part(expr: &Expr, found: &impl Fn(&Expr) -> bool) -> bool {
    found(expr) || expr.parts().into_iter().any(|part| any_part(part, found))
}

/// The library's opaque functions, which the kernel computes and Quint's stubs can't. S-VERIFY-05 leaves their values out.
fn is_opaque(expr: &Expr) -> bool {
    matches!(
        expr,
        Expr::Format { .. } | Expr::Digest(_) | Expr::Calendar { .. } | Expr::CronNext { .. } | Expr::OwnId | Expr::Sender
    )
}

/// The fields this action writes from what an opaque function gives, by record type and name.
fn opaque_fields(action: &Action) -> BTreeSet<(Name, Name)> {
    let mut opaque = BTreeSet::new();
    for effect in &action.effects {
        match effect {
            Effect::Set { on, field, value } if any_part(value, &is_opaque) => {
                let record = match on {
                    Target::This => action.record.clone(),
                    Target::Child { record, .. } => record.clone(),
                };
                opaque.insert((record, field.clone()));
            }
            Effect::Spawn { record, fields, .. } => {
                let held = fields.iter().filter(|(_, value)| any_part(value, &is_opaque));
                opaque.extend(held.map(|(field, _)| (record.clone(), field.clone())));
            }
            Effect::Set { .. } => {}
        }
    }
    opaque
}

/// Whether this effect of this action, by what the step names it, is written from what `reads` finds: a set by its
/// field, a spawn by its record or any of its fields.
fn writes_from(action: &Action, effect: &Name, reads: impl Fn(&Expr) -> bool) -> bool {
    action.effects.iter().any(|one| match one {
        Effect::Set { field, value, .. } => field == effect && any_part(value, &reads),
        Effect::Spawn { record, fields, .. } => {
            record == effect && fields.values().any(|value| any_part(value, &reads))
        }
    })
}

/// A cron's next time, which the step has no function for yet (S-WORK-10).
fn writes_a_cron(action: &Action, effect: &Name) -> bool {
    writes_from(action, effect, |expr| matches!(expr, Expr::CronNext { .. }))
}

/// Whether this reads the person a principal is.
fn reads_a_person(expr: &Expr) -> bool {
    matches!(expr, Expr::Unary(UnaryOp::PersonOf, _) | Expr::Context(Context::ActingFor))
}

/// An effect written from the person a principal is.
fn writes_a_person(action: &Action, effect: &Name) -> bool {
    writes_from(action, effect, reads_a_person)
}

/// A guard that reads the person a principal is.
fn guard_reads_a_person(action: &Action) -> bool {
    action.guard.iter().any(|one| any_part(&one.condition, &reads_a_person))
}

/// What the step reads as no person: anyone but a person, who acts for none.
fn has_no_person(who: &Principal) -> bool {
    who.kind() != CallerKind::Person && who.acting_for().is_none()
}

/// What a move's follow-ons are, as far as the two of them can each say: their kind and what they name.
fn planned_said(follow_ons: &[Planned<Value>]) -> Vec<String> {
    let plain = |text: &str| text.replace('_', "").to_ascii_lowercase();
    follow_ons
        .iter()
        .map(|planned| match planned {
            Planned::Intent { action, .. } => format!("intent {}", plain(action.as_str())),
            Planned::ArmTimer { timer, .. } => format!("arm {}", plain(timer.as_str())),
            Planned::CancelTimer { timer } => format!("cancel {}", plain(timer.as_str())),
            Planned::Message { action, .. } => format!("send {}", plain(action.as_str())),
            Planned::ToOtherApp { action, .. } => format!("to another app {}", plain(action.as_str())),
            Planned::OutsideCall { destination, .. } => format!("call {}", plain(destination.as_str())),
            Planned::ModuleCall { module, .. } => format!("run {}", plain(module.as_str())),
            Planned::Grant { gives, .. } => format!("grant {gives}"),
            Planned::GiveUp { .. } => "give up".to_string(),
            Planned::Make {
                action, if_missing, ..
            }
            | Planned::MakeMinted {
                action, if_missing, ..
            } => format!(
                "make {}{}",
                if *if_missing { "if missing " } else { "" },
                plain(action.as_str())
            ),
        })
        .collect()
}

fn quint_said(follow_ons: &Json) -> Vec<String> {
    let plain = |text: &str| text.replace('_', "").to_ascii_lowercase();
    let move_of = |json: &Json| {
        let tag = json.get("tag").text().unwrap_or_default();
        plain(tag.strip_prefix("Do").unwrap_or(tag))
    };
    follow_ons
        .items()
        .iter()
        .filter_map(|one| {
            let value = one.get("value");
            Some(match one.get("tag").text().unwrap_or_default() {
                "Intent" => format!("intent {}", move_of(value)),
                "IntentOnChild" => format!("intent {}", move_of(value.get("msg"))),
                "SendToRecord" => format!("send {}", move_of(value.get("msg"))),
                // Sent only while its `to` holds an id, as the library's file says, and with none it is nothing.
                "SendToRecordIfAny" => match value.get("to").get("tag").text() {
                    Some("Some") => format!("send {}", move_of(value.get("msg"))),
                    Some("None") => return None,
                    other => format!("what is a message if any to {other:?}"),
                },
                "SendToApp" => format!("to another app {}", move_of(value.get("msg"))),
                "ArmTimer" => format!("arm {}", plain(value.get("timer").text().unwrap_or_default())),
                "CancelTimer" => format!("cancel {}", plain(value.text().unwrap_or_default())),
                "CallOutside" => format!("call {}", plain(value.get("destination").text().unwrap_or_default())),
                "RunModule" => format!("run {}", plain(value.get("mod").text().unwrap_or_default())),
                "GiveGrant" => "grant true".to_string(),
                "TakeGrant" => "grant false".to_string(),
                "Make" => format!("make {}", move_of(value.get("msg"))),
                "MakeIfMissing" => format!("make if missing {}", move_of(value.get("msg"))),
                other => format!("what is {other}"),
            })
        })
        .collect()
}

#[derive(Debug, Default)]
struct Count {
    compared: u64,
    stopped_by_a_rule: u64,
    /// Moves that spawned onto an id one holds, which Quint's `put` writes over.
    spawned_over: u64,
    /// Moves the step refused for writing the person of someone who is no person.
    no_person: u64,
    /// Moves that wrote a cron's next time, which waits on the step having a function for it.
    waits_on_cron: u64,
    actions: BTreeSet<String>,
    /// Every way the two differed, each once, with how often.
    differed: BTreeMap<String, u64>,
}

/// One move of a walk, on the state before it.
fn one_move(spec: &Spec, before: &Json, after: &Json, count: &mut Count) -> Result<(), String> {
    let taken = after.get("mbt::actionTaken").text().ok_or("a walk's step names no action")?;
    let Some(quint) = taken.strip_prefix("do_") else {
        return Ok(());
    };
    let app = spec.table.app();
    // An action declared opening has a second template, for its first move, and one wire name.
    let named = |quint: &str| action_named(app, spec.wires.get(quint).map_or(quint, String::as_str));
    let action = named(quint)
        .or_else(|| quint.strip_suffix("_first").and_then(named))
        .ok_or_else(|| format!("{quint} is no action of the table"))?;
    let picks = after.get("mbt::nondetPicks");
    let id = picks.get("id").some().ok_or("a move picked no id")?;
    let (actor, record) = actor_and_id(id).ok_or("a move's id is no id")?;
    let who = picks.get("principal").some().and_then(principal_of).ok_or("a move picked no principal")?;
    let mut input = Vec::new();
    let mut stored_bytes = None;
    for key in &action.input.keys {
        let quint = spec.wires.iter().find(|(_, wire)| wire.as_str() == key.name.as_str());
        let label = quint.map_or(key.name.as_str(), |(quint, _)| quint.as_str());
        let picked = picks.get(&format!("k_{label}")).some();
        match (&key.source, picked) {
            (InputSource::Caller, Some(picked)) => {
                input.push((key.name.as_str().to_string(), value_of(picked, &key.ty, &spec.wires)?));
            }
            // What the upload route would hand in, which the wrapper picks.
            (InputSource::Server(ServerSource::StoredBytes), Some(picked)) => {
                if let Value::Blob(blob) = value_of(picked, &key.ty, &spec.wires)? {
                    stored_bytes = Some(blob);
                }
            }
            _ => {}
        }
    }
    let now = Time(Int::from_i128(before.get("now").int().ok_or("a state with no now")?));
    let server = ServerValues {
        principal: who.clone(),
        commit_time: now.clone(),
        stored_bytes,
    };
    let checked = action.input.check_request(&input, &server).map_err(|why| {
        format!("{quint}: Quint took this input and its schema refuses it: {why:?}")
    })?;
    let was = rows_of(spec, before, &actor)?;
    let mut records = ActorRecords::new();
    for ((record, id), fields) in &was {
        records = records.with_stored(record, id, fields.clone());
    }
    let one = Move {
        set: action.record.clone(),
        action: action.name.clone(),
        record: record.clone(),
        input: checked,
        now,
        principal: who,
        cause: Cause::Request,
    };
    let who = &one.principal;
    let moved = match step(&spec.table, &records, &one) {
        StepOutcome::Applied(moved) => moved,
        StepOutcome::Refused(refused) => {
            match refused.refusal {
                // A rule is only an invariant to Quint, whose wrapper takes the move, but it has to be broken there too.
                Refusal::RuleBroken { ref rule, .. } if !holds_on_quints_state(spec, rule, (before, after), &actor, &one)? => {
                    count.stopped_by_a_rule += 1;
                }
                // Quint's `put` writes over a row, and S-COMMIT-04 refuses a spawn onto an id one holds.
                Refusal::ChildExists { .. } => count.spawned_over += 1,
                // S-AUTH-05's default line: `person_of` on a caller with no person refuses the move, and the library's
                // `UserOf("")` is a stand-in. Only that: the caller has no person, and what refused it is a guard or an effect
                // the action writes from a person. Any other refusal, and any other person's value, still fails this.
                Refusal::EffectCannotApply { ref effect } if has_no_person(who) && writes_a_person(action, effect) => {
                    count.no_person += 1;
                }
                Refusal::CouldNotRun(StepError::NoPerson) if has_no_person(who) && guard_reads_a_person(action) => {
                    count.no_person += 1;
                }
                // S-WORK-10's unit has yet to land the function. Only an effect the action writes from a cron's next time.
                Refusal::EffectCannotApply { ref effect } if writes_a_cron(action, effect) => count.waits_on_cron += 1,
                refusal => {
                    return Err(format!(
                        "{quint} on {}: Quint took it and the step refuses it for {refusal:?}",
                        record.as_str()
                    ));
                }
            }
            return Ok(());
        }
    };
    let opaque = opaque_fields(action);
    let without_opaque = |record: &Name, fields: BTreeMap<Name, Value>| {
        let mut left = fields;
        left.retain(|field, _| !opaque.contains(&(record.clone(), field.clone())));
        left
    };
    let next = rows_of(spec, after, &actor)?;
    for ((record, id), fields) in &next {
        let Some(says) = moved.next_records().record(record, id) else {
            return Err(format!("{quint}: Quint's next state holds a {} at {} and the step's does not", record.as_str(), id.as_str()));
        };
        let (says, said) = (without_opaque(record, without_stamps(&says)), without_opaque(record, without_stamps(fields)));
        if says != said {
            return Err(format!(
                "{quint} on {}: the {} at {} differs: Quint has {said:?} and the step has {says:?}",
                one.record.as_str(),
                record.as_str(),
                id.as_str()
            ));
        }
    }
    for (record, id) in moved.written() {
        let Value::Id { id, .. } = id else {
            return Err(format!("the step wrote a {} under no id", record.as_str()));
        };
        if !next.contains_key(&(record.clone(), id.clone())) {
            return Err(format!("{quint}: the step wrote a {} at {} and Quint's next state has none", record.as_str(), id.as_str()));
        }
    }
    let group_of = app.group_root(&action.record).clone();
    let of_this: Vec<&String> = spec.variables.iter().filter(|(record, _)| app.same_group(record, &group_of)).map(|(_, variable)| variable).collect();
    let mut said = Vec::new();
    for variable in of_this {
        said.extend(quint_said(after.get(&format!("{variable}_out"))));
    }
    let mut says = planned_said(moved.follow_ons());
    said.sort();
    says.sort();
    if said != says {
        return Err(format!("{quint}: Quint's follow-ons are {said:?} and the step's are {says:?}"));
    }
    count.compared += 1;
    count.actions.insert(quint.to_string());
    Ok(())
}

fn walk(spec: &Spec, trace: &Path, count: &mut Count) -> Result<(), String> {
    let text = fs::read_to_string(trace).map_err(|why| format!("{}: {why}", trace.display()))?;
    let json = Json::parse(&text).map_err(|why| format!("{}: {why}", trace.display()))?;
    // Each move starts from Quint's state, so a difference at one move says nothing of the next, and all are told.
    for pair in json.get("states").items().windows(2) {
        if let Err(why) = one_move(spec, &pair[0], &pair[1], count) {
            *count.differed.entry(why).or_default() += 1;
        }
    }
    Ok(())
}

fn walk_sample(root: &Path, built: &Path, (sample, modules): (&str, &[&str]), count: &mut Count) -> Result<(), String> {
    let modules: Vec<String> = modules.iter().map(|module| root.join(module).display().to_string()).collect();
    let spec = read_spec(&root.join(sample), &modules)?;
    let dir = built.join(sample.replace('/', "-"));
    fs::create_dir_all(&dir).map_err(|why| why.to_string())?;
    let file = dir.join("spec.qnt");
    fs::write(&file, &spec.text).map_err(|why| why.to_string())?;
    fs::write(dir.join("temper.qnt"), temper_quint::library::TEXT).map_err(|why| why.to_string())?;
    let seeds: Vec<u64> = (1..=SEEDS).collect();
    for some in seeds.chunks(WALKS_AT_ONCE) {
        let mut started: Vec<(u64, std::io::Result<Child>)> = some
            .iter()
            .map(|&seed| {
                let trace = dir.join(format!("walk-{seed}.itf.json"));
                let child = Command::new("quint")
                    .args(["run", "--backend=typescript", "--mbt", "--max-samples=1", "--verbosity=0"])
                    .arg(format!("--main={}", spec.main))
                    .arg(format!("--max-steps={STEPS}"))
                    .arg(format!("--seed={seed}"))
                    .arg(format!("--out-itf={}", trace.display()))
                    .arg(&file)
                    .current_dir(&dir)
                    .stdin(Stdio::null())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::piped())
                    .spawn();
                (seed, child)
            })
            .collect();
        started.reverse();
        while let Some((seed, child)) = started.pop() {
            let read = child
                .and_then(Child::wait_with_output)
                .map_err(|why| format!("quint: {why}"))
                .and_then(|ran| {
                    let trace = dir.join(format!("walk-{seed}.itf.json"));
                    if !trace.exists() {
                        return Err(format!("{sample}: Quint wrote no walk at seed {seed}: {}", String::from_utf8_lossy(&ran.stderr)));
                    }
                    walk(&spec, &trace, count).map_err(|why| format!("{sample} seed {seed} {why}"))
                });
            if let Err(why) = read {
                // What one at a time would not have started yet is stopped, and nothing it said is read.
                for (_, child) in started.iter_mut() {
                    if let Ok(child) = child {
                        child.kill().ok();
                        child.wait().ok();
                    }
                }
                return Err(why);
            }
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let (Some(root), Some(built)) = (args.get(1), args.get(2)) else {
        println!("quint-walks-the-step: usage: walks <root> <built> [spec...]");
        return ExitCode::from(2);
    };
    let others: Vec<(&str, &[&str])> = args.iter().skip(3).map(|other| (other.as_str(), [].as_slice())).collect();
    let walks_all = others.is_empty();
    let samples = if walks_all { SAMPLES.to_vec() } else { others };
    let mut count = Count::default();
    for sample in samples {
        match walk_sample(Path::new(root), Path::new(built), sample, &mut count) {
            Ok(()) => {}
            Err(why) => {
                println!("quint-walks-the-step: {why}");
                return ExitCode::FAILURE;
            }
        }
    }
    if !count.differed.is_empty() {
        for (why, times) in &count.differed {
            println!("quint-walks-the-step: {times} times: {why}");
        }
        return ExitCode::FAILURE;
    }
    if count.compared < MOVES_AT_LEAST {
        println!("quint-walks-the-step: {} moves compared, too few to say anything", count.compared);
        return ExitCode::FAILURE;
    }
    let never: Vec<&str> = CHILD_MOVES.into_iter().filter(|one| !count.actions.iter().any(|took| took.ends_with(one))).collect();
    if walks_all && !never.is_empty() {
        println!("quint-walks-the-step: no walk compared a child's {never:?}, so a child's later moves went unwalked");
        return ExitCode::FAILURE;
    }
    println!(
        "quint-walks-the-step: ok: {} moves compared over {} actions, {} stopped by a rule, {} a spawn onto an id one holds, {} the person of no person, {} a cron's next time",
        count.compared,
        count.actions.len(),
        count.stopped_by_a_rule,
        count.spawned_over,
        count.no_person,
        count.waits_on_cron
    );
    ExitCode::SUCCESS
}
