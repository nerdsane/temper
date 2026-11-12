//! An app's policy sheet (S-POLICY-08), rendered from the IR the one loader took and what admission found, and never
//! written by hand. It reads the same typed data Cedar and the prover do, and only reads it: what it needs of an
//! effect or a follow-on is in `loader_checks::sheet_reads`, and an expression with no sentence goes by its one printed
//! form.
//!
//! Admission renders it, since only admission knows each rule's verdict, and journals its lines in the verdict's
//! record, which is what a serving node reads (C-15). A node links none of this crate.
//!
//! The sheet says nothing of any record, so an answer holding it holds no record data and has nothing for the read
//! door to withhold (S-READ-01).

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

use temper_ir::kinds::action::{Action, Sources};
use temper_ir::kinds::door::{Destination, Door, KeyPlace, Reach, Scheme, VerifierKind};
use temper_ir::kinds::message::{Import, PublishedKey};
use temper_ir::kinds::module::{ModuleContract, ModuleForm};
use temper_ir::kinds::policy::{Decision, Grantable, GroupRef, ReadFields, RoleRef, Statement, What, Who};
use temper_ir::kinds::principal::CallerKind;
use temper_ir::kinds::record::{Record, Superstate};
use temper_ir::kinds::rule::{Rule, RuleForm};
use temper_ir::kinds::{App, Sentence};
use temper_ir::limits::{DepthLeft, RECURSION};
use temper_ir::values::{Name, OpaqueId, Type};
use temper_ir::verdict_record::{RuleOutcome, VerdictRecord};
use temper_step::interpret::printed_form::printed;

use crate::loader::TemplateUse;
use crate::loader_checks::sheet_reads::{
    StatusAfter, grant_changes, is_personal, personal_flows, personal_inputs, starting_status, status_writes,
};

/// What the checks run off the admission path found in an app (S-VERIFY-04, S-VERIFY-10). None is a check that has
/// not run, which says nothing of the app: a surviving mutant refuses nothing and only shows here.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OffPathFindings {
    pub guided_search: Option<Vec<String>>,
    pub surviving_mutants: Option<Vec<String>>,
}

/// What a sheet is rendered from.
#[derive(Clone, Copy, Debug)]
pub struct SheetFacts<'a> {
    pub app: &'a App,
    pub templates: &'a [TemplateUse],
    pub record: &'a VerdictRecord,
    pub off_path: &'a OffPathFindings,
}

/// Where a row of the table starts from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FromState {
    /// A first move, on an absent record.
    Absent,
    Status(Name),
}

/// Where a transition goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ToState {
    Status(Name),
    /// To whichever status the move computes.
    Computed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Transition {
    pub from: FromState,
    pub action: Name,
    pub to: ToState,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatusShown {
    pub name: Name,
    /// No action leaves it.
    pub is_final: bool,
    pub says: Option<String>,
}

/// One record type's state diagram.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StateDiagram {
    pub record: Name,
    pub status_field: Name,
    pub statuses: Vec<StatusShown>,
    pub superstates: Vec<Superstate>,
    pub transitions: Vec<Transition>,
}

/// One input key of a shape, as another app sends it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShapeKey {
    pub name: Name,
    pub ty: String,
    pub personal: bool,
}

/// An action another app may message, with its shape.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PublishedAction {
    pub action: Name,
    pub record: Name,
    pub says: Option<String>,
    pub keys: Vec<ShapeKey>,
}

/// One message input an import's pinned contract holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PinnedInput {
    pub action: Name,
    pub keys: Vec<ShapeKey>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportShown {
    pub alias: Name,
    pub app_id: OpaqueId,
    pub inputs: Vec<PinnedInput>,
}

/// One cell of the table of action by principal by from-state. None for `who` is an action no statement names, so
/// its moves are refused to everyone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MoveCell {
    /// The record type whose action it is: an action is named by its record type and its name (S-IR-05).
    pub record: Name,
    pub action: Name,
    pub who: Option<Who>,
    pub from: FromState,
    pub decision: Decision,
    /// The condition it holds under, printed.
    pub when: Option<String>,
}

/// What a read is of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReadOf {
    Field {
        record: Name,
        field: Name,
        personal: bool,
    },
    /// What the kernel keeps for the app.
    Part(Name),
}

/// One row of the table of who may read what. None for `who` is a field no statement lets anyone read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReadCell {
    pub of: ReadOf,
    pub who: Option<Who>,
    pub decision: Decision,
    pub when: Option<String>,
}

/// One action's guard, link by link, by the sentence the spec writes for each.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GuardShown {
    /// The record type whose action it is (S-IR-05).
    pub record: Name,
    pub action: Name,
    pub says: Option<String>,
    pub sentences: Vec<String>,
}

/// One rule, by its sentence and with its verdict. No verdict is a rule whose step never ran.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuleShown {
    pub name: String,
    pub sentence: String,
    pub form: String,
    pub verdict: Option<RuleOutcome>,
}

/// What a module's contract proves, and what it leaves (S-MODULE-08).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModuleShown {
    pub name: String,
    pub form: String,
    pub source_hash: String,
    pub proves: Vec<String>,
    /// Guards at the boundary check these on the move that takes the answer, and nothing proves them.
    pub checked_at_the_boundary: Vec<String>,
    pub leaves_unchecked: Vec<String>,
}

/// One outside door and what it declares.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DoorShown {
    pub name: String,
    pub reach: String,
    pub may_repeat: bool,
    pub may_carry_personal_data: bool,
    pub resends: String,
    pub deadline_ms: u64,
}

/// A personal value a move hands to a door.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FlowShown {
    pub action: Name,
    pub record: Name,
    pub field: Name,
    pub door: Name,
    pub through: Option<Name>,
    /// Is the door declared to carry personal data? S-LOG-08 refuses a flow into one that is not.
    pub declared: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SecretShown {
    pub handle: String,
    pub place: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RouteShown {
    pub name: Name,
    pub path: String,
    pub verifier: VerifierKind,
    pub key: Name,
    pub action: Name,
}

/// A power the app holds as the app principal: only what its statements and its grant moves say, and nothing it says of
/// itself. Inside a follow-on with no person behind it the app has these and no others (S-POLICY-07).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PowerShown {
    pub what: String,
    pub decision: Decision,
    pub when: Option<String>,
}

/// Each section of an app's sheet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PolicySheet {
    pub bundle: String,
    pub refused_at: Option<String>,
    pub templates: Vec<String>,
    pub diagrams: Vec<StateDiagram>,
    pub imports: Vec<ImportShown>,
    pub published: Vec<PublishedAction>,
    pub moves: Vec<MoveCell>,
    pub reads: Vec<ReadCell>,
    pub guards: Vec<GuardShown>,
    pub rules: Vec<RuleShown>,
    pub modules: Vec<ModuleShown>,
    pub doors: Vec<DoorShown>,
    pub flows: Vec<FlowShown>,
    pub secrets: Vec<SecretShown>,
    pub routes: Vec<RouteShown>,
    pub powers: Vec<PowerShown>,
    pub off_path: OffPathFindings,
    /// What the verdicts rest on, each list by its heading.
    pub basis: Vec<(&'static str, Vec<String>)>,
}

/// A type in the words a shape shows it.
fn type_words(ty: &Type, depth: DepthLeft) -> String {
    let Ok(below) = depth.deeper() else {
        return "...".to_string();
    };
    let shown = |part: &Type| type_words(part, below.child());
    match ty {
        Type::Bool => "bool".to_string(),
        Type::Int => "int".to_string(),
        Type::Text => "text".to_string(),
        Type::Time => "time".to_string(),
        Type::Milliseconds => "milliseconds".to_string(),
        Type::Blob => "blob".to_string(),
        Type::User => "user".to_string(),
        Type::Principal => "principal".to_string(),
        Type::Id(record) => format!("id of {}", record.as_str()),
        Type::ForeignId(alias) => format!("id in {}", alias.as_str()),
        Type::List(item) => format!("list of {}", shown(item)),
        Type::Set(item) => format!("set of {}", shown(item)),
        Type::Map(key, value) => format!("map of {} to {}", shown(key), shown(value)),
        Type::Record(fields) => {
            let each: Vec<String> = fields
                .iter()
                .map(|(name, field)| format!("{}: {}", name.as_str(), shown(field)))
                .collect();
            format!("{{ {} }}", each.join(", "))
        }
        Type::Sum(variants) => {
            let each: Vec<String> = variants
                .iter()
                .map(|(name, payload)| match payload {
                    Some(payload) => format!("{}({})", name.as_str(), shown(payload)),
                    None => name.as_str().to_string(),
                })
                .collect();
            each.join(" | ")
        }
    }
}

fn type_shown(ty: &Type) -> String {
    type_words(ty, DepthLeft::of(RECURSION))
}

fn sentence_text(sentence: &Sentence) -> String {
    sentence.0.to_string()
}

/// Bytes as the sheet shows a hash.
fn hex_of(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn from_states(sources: &Sources) -> Vec<FromState> {
    let statuses = |list: &[Name]| list.iter().cloned().map(FromState::Status).collect::<Vec<_>>();
    match sources {
        Sources::Absent => vec![FromState::Absent],
        Sources::Statuses(list) => statuses(list),
        Sources::Opening(list) => {
            let mut all = vec![FromState::Absent];
            all.extend(statuses(list));
            all
        }
    }
}

/// The edges of a status write from these states. An unnamed one goes to what the move computes.
fn edges(action: &Name, from: &[FromState], after: &StatusAfter, out: &mut Vec<Transition>) {
    for start in from {
        let targets: Vec<ToState> = match after {
            StatusAfter::OneOf(statuses) => statuses.iter().cloned().map(ToState::Status).collect(),
            StatusAfter::Computed => vec![ToState::Computed],
        };
        for to in targets {
            out.push(Transition {
                from: start.clone(),
                action: action.clone(),
                to,
            });
        }
    }
}

/// Every edge of one record type's diagram, its own moves' and those of a parent's moves that write a child.
fn transitions_of(app: &App, record: &Record) -> Vec<Transition> {
    let mut out = Vec::new();
    let every_status: Vec<FromState> = record
        .statuses()
        .into_iter()
        .flat_map(|statuses| statuses.keys().cloned().map(FromState::Status))
        .collect();
    for action in &app.actions {
        let writes = status_writes(app, action);
        if action.record == record.name {
            let own = writes.iter().find(|write| write.own_record);
            let from = from_states(&action.sources);
            match own {
                Some(write) => edges(&action.name, &from, &write.after, &mut out),
                None => {
                    for start in from {
                        let to = match &start {
                            FromState::Status(status) => ToState::Status(status.clone()),
                            FromState::Absent => match starting_status(record) {
                                StatusAfter::OneOf(statuses) => {
                                    statuses.into_iter().next().map_or(ToState::Computed, ToState::Status)
                                }
                                StatusAfter::Computed => ToState::Computed,
                            },
                        };
                        out.push(Transition {
                            from: start,
                            action: action.name.clone(),
                            to,
                        });
                    }
                }
            }
        }
        let of_a_child = writes
            .iter()
            .filter(|write| !write.own_record && write.record.name == record.name);
        for write in of_a_child {
            if write.spawned {
                edges(&action.name, &[FromState::Absent], &write.after, &mut out);
            } else {
                edges(&action.name, &every_status, &write.after, &mut out);
            }
        }
    }
    out
}

fn diagram_of(app: &App, record: &Record) -> StateDiagram {
    let final_ones = app.final_statuses(record);
    let statuses = record.statuses().into_iter().flat_map(|statuses| statuses.keys());
    StateDiagram {
        record: record.name.clone(),
        status_field: record.status.clone(),
        statuses: statuses
            .map(|status| StatusShown {
                name: status.clone(),
                is_final: final_ones.contains(&status),
                says: record.status_sentences.get(status).map(sentence_text),
            })
            .collect(),
        superstates: record.superstates.clone(),
        transitions: transitions_of(app, record),
    }
}

fn import_shown(import: &Import) -> ImportShown {
    let key = |key: &PublishedKey| ShapeKey {
        name: key.name.clone(),
        ty: type_shown(&key.ty),
        personal: key.personal,
    };
    ImportShown {
        alias: import.alias.clone(),
        app_id: import.app_id.clone(),
        inputs: import
            .contract
            .inputs
            .iter()
            .map(|input| PinnedInput {
                action: input.action.clone(),
                keys: input.keys.iter().map(key).collect(),
            })
            .collect(),
    }
}

fn published_shown(app: &App, action: &Action) -> PublishedAction {
    let personal = personal_inputs(app, action);
    PublishedAction {
        action: action.name.clone(),
        record: action.record.clone(),
        says: action.sentence.as_ref().map(sentence_text),
        keys: action
            .input
            .keys
            .iter()
            .map(|key| ShapeKey {
                name: key.name.clone(),
                ty: type_shown(&key.ty),
                personal: personal.contains(&key.name),
            })
            .collect(),
    }
}

/// A statement's condition, printed.
fn when_of(statement: &Statement) -> Option<String> {
    statement.condition.as_ref().map(printed)
}

/// Each cell of the table of action by principal by from-state.
fn move_cells(app: &App) -> Vec<MoveCell> {
    let mut cells = Vec::new();
    for action in &app.actions {
        let naming: Vec<&Statement> = app
            .policy
            .statements
            .iter()
            .filter(|statement| match &statement.what {
                What::Moves { record, actions } => {
                    record.0 == action.record && actions.iter().any(|named| named.0 == action.name)
                }
                What::Reads { .. } | What::ReadsOfApp(_) | What::ChangesOfApp(_) => false,
            })
            .collect();
        for from in from_states(&action.sources) {
            for statement in &naming {
                cells.push(MoveCell {
                    record: action.record.clone(),
                    action: action.name.clone(),
                    who: Some(statement.who.clone()),
                    from: from.clone(),
                    decision: statement.decision,
                    when: when_of(statement),
                });
            }
            if naming.is_empty() {
                cells.push(MoveCell {
                    record: action.record.clone(),
                    action: action.name.clone(),
                    who: None,
                    from,
                    decision: Decision::Forbid,
                    when: None,
                });
            }
        }
    }
    cells
}

/// Each row of the table of who may read which records and fields. A field no statement permits still has its row,
/// since no one may read it.
fn read_cells(app: &App) -> Vec<ReadCell> {
    let mut cells = Vec::new();
    for record in &app.records {
        for field in &record.fields {
            let of = ReadOf::Field {
                record: record.name.clone(),
                field: field.name.clone(),
                personal: is_personal(field),
            };
            let before = cells.len();
            for statement in &app.policy.statements {
                let names_it = match &statement.what {
                    What::Reads { record: named, fields } => {
                        named.0 == record.name
                            && match fields {
                                ReadFields::All => true,
                                ReadFields::Only(listed) => listed.contains(&field.name),
                            }
                    }
                    What::Moves { .. } | What::ReadsOfApp(_) | What::ChangesOfApp(_) => false,
                };
                if names_it {
                    cells.push(ReadCell {
                        of: of.clone(),
                        who: Some(statement.who.clone()),
                        decision: statement.decision,
                        when: when_of(statement),
                    });
                }
            }
            if cells.len() == before {
                cells.push(ReadCell {
                    of,
                    who: None,
                    decision: Decision::Forbid,
                    when: None,
                });
            }
        }
    }
    for statement in &app.policy.statements {
        if let What::ReadsOfApp(part) = &statement.what {
            cells.push(ReadCell {
                of: ReadOf::Part(part.name()),
                who: Some(statement.who.clone()),
                decision: statement.decision,
                when: None,
            });
        }
    }
    cells
}

fn decision_word(decision: Decision) -> &'static str {
    match decision {
        Decision::Permit => "permit",
        Decision::Forbid => "forbid",
    }
}

fn what_words(what: &What) -> String {
    match what {
        What::Moves { record, actions } => {
            let names: Vec<&str> = actions.iter().map(|action| action.0.as_str()).collect();
            format!("moves {} of {}", names.join(", "), record.0.as_str())
        }
        What::Reads { record, fields } => match fields {
            ReadFields::All => format!("reads of every field of {}", record.0.as_str()),
            ReadFields::Only(listed) => {
                let names: Vec<&str> = listed.iter().map(Name::as_str).collect();
                format!("reads of {} of {}", names.join(", "), record.0.as_str())
            }
        },
        What::ReadsOfApp(part) => format!("reads of the app's {}", part.name().as_str()),
        What::ChangesOfApp(change) => format!("changes of the app: {}", change.name().as_str()),
    }
}

/// Who a statement is about, in the words of the sheet. A statement on every person covers guests too, so this says so
/// (S-POLICY-11).
fn who_words(who: &Who) -> String {
    match who {
        Who::Caller(CallerKind::Person) => "any person, guests included".to_string(),
        Who::Caller(CallerKind::AgentForPerson) => "any agent acting for a person".to_string(),
        Who::Caller(CallerKind::App) => "any app, this one included".to_string(),
        Who::Caller(CallerKind::Platform) => "the platform".to_string(),
        Who::Caller(CallerKind::Anonymous) => "anyone with no credential".to_string(),
        Who::AgentOfKind(kind) => format!("an agent of kind {}", kind.as_str()),
        Who::Group(GroupRef(group)) => format!("group {}", group.as_str()),
        Who::Role(RoleRef(role)) => format!("role {}", role.as_str()),
        Who::ImportedApp(alias) => format!("the app imported as {}", alias.as_str()),
        Who::Owners => "the app's owners".to_string(),
    }
}

fn form_words(form: &RuleForm) -> String {
    match form {
        RuleForm::SingleRecord { record, .. } => format!("each {}", record.as_str()),
        RuleForm::CrossRecord { .. } => "across records".to_string(),
        RuleForm::Liveness { .. } => "liveness".to_string(),
        RuleForm::Step { record, .. } => format!("each move on {}", record.as_str()),
        RuleForm::Policy { who, what, decides } => format!(
            "about the policy: {} {} {}",
            who_words(who),
            decision_word(*decides),
            what_words(what)
        ),
    }
}

fn rule_shown(rule: &Rule, record: &VerdictRecord) -> RuleShown {
    let verdict = record.rules.iter().find(|verdict| rule.name == *verdict.rule.as_str());
    RuleShown {
        name: rule.name.as_str().to_string(),
        sentence: sentence_text(&rule.sentence),
        form: form_words(&rule.form),
        verdict: verdict.map(|verdict| verdict.outcome),
    }
}

/// What a contract proves, and what it leaves. Its types are all it promises unless a constraint says more, so a
/// contract that proves one small claim of a module that does much else says only that one (S-MODULE-08).
fn module_shown(contract: &ModuleContract) -> ModuleShown {
    let mut proves = vec![format!(
        "given any {}, it answers only a {}",
        type_shown(&contract.input),
        type_shown(&contract.answer)
    )];
    let mut checked_at_the_boundary = Vec::new();
    for constraint in &contract.constraints {
        let says = format!("{}: {}", constraint.answer.as_str(), printed(&constraint.holds));
        if constraint.must_never_fail {
            proves.push(says);
        } else {
            checked_at_the_boundary.push(says);
        }
    }
    let mut leaves_unchecked = vec!["anything else of what it computes".to_string()];
    let form = match &contract.form {
        ModuleForm::Pure => "pure".to_string(),
        ModuleForm::Calling { destinations } => {
            leaves_unchecked.push(
                "how many calls it makes, which is enforced at run time and not proved (S-MODULE-09)".to_string(),
            );
            let names: Vec<&str> = destinations.iter().map(Name::as_str).collect();
            format!("calling, through {}", names.join(", "))
        }
    };
    ModuleShown {
        name: contract.name.as_str().to_string(),
        form,
        source_hash: hex_of(&contract.source_hash),
        proves,
        checked_at_the_boundary,
        leaves_unchecked,
    }
}

fn reach_words(reach: &Reach) -> String {
    match reach {
        Reach::Endpoint(endpoint) => {
            let scheme = match endpoint.scheme {
                Scheme::Http => "http",
                Scheme::Https => "https",
            };
            format!("{scheme}://{}:{}{}", endpoint.host, endpoint.port, endpoint.path_prefix)
        }
        Reach::ConnectionService { service, tool } => {
            format!("tool {} of the service {}", tool.as_str(), service.as_str())
        }
    }
}

/// What the kernel does after an unknown outcome, by what the destination declares (S-DOOR-12).
fn resends_words(destination: &Destination) -> String {
    if destination.at_most_once {
        return "never: an unknown outcome is final".to_string();
    }
    let keeps = destination
        .keeps_keys_for
        .map(|keeps| format!(", while its target keeps keys, {} ms", keeps.0));
    match &destination.status_query {
        Some(query) => format!(
            "with the same key, after asking {}{}",
            query.path,
            keeps.unwrap_or_default()
        ),
        None => format!("with the same key{}", keeps.unwrap_or_default()),
    }
}

fn door_shown(destination: &Destination) -> DoorShown {
    DoorShown {
        name: destination.name.as_str().to_string(),
        reach: reach_words(&destination.reach),
        may_repeat: destination.may_repeat(),
        may_carry_personal_data: destination.may_carry_personal_data,
        resends: resends_words(destination),
        deadline_ms: destination.deadline.0,
    }
}

fn destinations_of(app: &App) -> impl Iterator<Item = &Destination> {
    app.doors.iter().filter_map(|door| match door {
        Door::Destination(destination) => Some(destination),
        Door::Route(_) | Door::KeyHandle(_) | Door::Mark(_) => None,
    })
}

fn flows_shown(app: &App) -> Vec<FlowShown> {
    let declared = |door: &Name| destinations_of(app).any(|one| one.name == *door && one.may_carry_personal_data);
    personal_flows(app)
        .into_iter()
        .map(|flow| FlowShown {
            action: flow.action.clone(),
            record: flow.record.clone(),
            field: flow.field.clone(),
            door: flow.destination.clone(),
            through: flow.through.cloned(),
            declared: declared(flow.destination),
        })
        .collect()
}

fn secrets_shown(app: &App) -> Vec<SecretShown> {
    let handle = |door: &Door| match door {
        Door::KeyHandle(handle) => Some(SecretShown {
            handle: handle.name.as_str().to_string(),
            place: match &handle.place {
                KeyPlace::Header(header) => format!("header {header}"),
                KeyPlace::QueryParameter(parameter) => format!("query parameter {parameter}"),
                KeyPlace::HeaderOf {
                    destination,
                    header,
                    prefix,
                } => format!("header {header} of {}, behind \"{prefix}\"", destination.as_str()),
                KeyPlace::BasicPasswordOf { destination, user } => {
                    format!("basic-auth password of {}, as {user}", destination.as_str())
                }
                KeyPlace::JsonFieldOf { destination, field } => {
                    format!("JSON field {field} of {}", destination.as_str())
                }
                KeyPlace::FormFieldOf { destination, field } => {
                    format!("form field {field} of {}", destination.as_str())
                }
            },
        }),
        Door::Route(_) | Door::Destination(_) | Door::Mark(_) => None,
    };
    app.doors.iter().filter_map(handle).collect()
}

fn routes_shown(app: &App) -> Vec<RouteShown> {
    let route = |door: &Door| match door {
        Door::Route(route) => Some(RouteShown {
            name: route.name.clone(),
            path: route.path.to_string(),
            verifier: route.verifier.kind,
            key: route.verifier.key.clone(),
            action: route.action.clone(),
        }),
        Door::KeyHandle(_) | Door::Destination(_) | Door::Mark(_) => None,
    };
    app.doors.iter().filter_map(route).collect()
}

fn grantable_words(what: &Grantable) -> String {
    match what {
        Grantable::Group(GroupRef(group)) => format!("group {}", group.as_str()),
        Grantable::Role(RoleRef(role)) => format!("role {}", role.as_str()),
        Grantable::ConsequenceClass(class) => format!("the consequence class {}", class.as_str()),
        Grantable::KeyUse { module, destination } => {
            format!("the use of a key from {} for {}", module.as_str(), destination.as_str())
        }
        Grantable::Ownership => "ownership".to_string(),
        Grantable::Approver => "the approver's place".to_string(),
    }
}

/// What this app may do as the app principal: what a statement on the app kind says, and each grant one of its moves
/// asks its control actor for.
fn powers_shown(app: &App) -> Vec<PowerShown> {
    let on_the_app = app
        .policy
        .statements
        .iter()
        .filter(|statement| statement.who == Who::Caller(CallerKind::App));
    let mut powers: Vec<PowerShown> = on_the_app
        .map(|statement| PowerShown {
            what: what_words(&statement.what),
            decision: statement.decision,
            when: when_of(statement),
        })
        .collect();
    for action in &app.actions {
        // A move of a name another type declares too is named by its type as well (decision 191 (o); DST findings 197).
        let shared = app
            .actions
            .iter()
            .any(|other| other.name == action.name && other.record != action.record);
        let named = if shared {
            format!("{} of {}", action.name.as_str(), action.record.as_str())
        } else {
            action.name.as_str().to_string()
        };
        for change in grant_changes(action) {
            let verb = if change.gives { "gives" } else { "takes" };
            powers.push(PowerShown {
                what: format!("the move {named} {verb} {}", grantable_words(&change.what)),
                decision: Decision::Permit,
                when: None,
            });
        }
    }
    powers
}

/// What the verdicts rest on, each list by its heading (S-VERIFY-03).
fn basis_shown(record: &VerdictRecord) -> Vec<(&'static str, Vec<String>)> {
    let basis = &record.basis;
    let tools = basis
        .pinned_tools
        .iter()
        .map(|tool| format!("{} {} {}", tool.name, tool.version, tool.sha256));
    vec![
        ("Steps not run", basis.steps_not_run.clone()),
        ("Pinned tools", tools.collect()),
        ("Trusted base", basis.trusted_base.clone()),
        ("Not yet proven", basis.not_yet_proven.clone()),
        ("Kernel facts assumed", basis.kernel_facts.clone()),
        ("Bounds", basis.bounds.clone()),
    ]
}

/// The sheet of this app, from nothing but these facts.
pub fn policy_sheet(facts: &SheetFacts<'_>) -> PolicySheet {
    let app = facts.app;
    let doors: Vec<DoorShown> = destinations_of(app).map(door_shown).collect();
    let published = app.actions.iter().filter(|action| action.published);
    PolicySheet {
        bundle: facts.record.key.bundle.clone(),
        refused_at: facts.record.refused_at.clone(),
        templates: facts
            .templates
            .iter()
            .map(|template| format!("{} {}", template.prefix.as_str(), hex_of(&template.hash)))
            .collect(),
        diagrams: app.records.iter().map(|record| diagram_of(app, record)).collect(),
        imports: app.imports.iter().map(import_shown).collect(),
        published: published.map(|action| published_shown(app, action)).collect(),
        moves: move_cells(app),
        reads: read_cells(app),
        guards: app
            .actions
            .iter()
            .map(|action| GuardShown {
                record: action.record.clone(),
                action: action.name.clone(),
                says: action.sentence.as_ref().map(sentence_text),
                sentences: action.guard.iter().map(|link| sentence_text(&link.sentence)).collect(),
            })
            .collect(),
        rules: app.rules.iter().map(|rule| rule_shown(rule, facts.record)).collect(),
        modules: app.module_contracts.iter().map(module_shown).collect(),
        doors,
        flows: flows_shown(app),
        secrets: secrets_shown(app),
        routes: routes_shown(app),
        powers: powers_shown(app),
        off_path: facts.off_path.clone(),
        basis: basis_shown(facts.record),
    }
}

// ---- the sheet's lines ----

/// An author's or a declaration's words as one cell of one line: a record holds a value per line, and a table's bar
/// is its own.
fn cell(text: &str) -> String {
    let mut out = String::new();
    for character in text.chars() {
        if character == '|' {
            out.push('\\');
            out.push('|');
        } else if character.is_control() {
            out.push(' ');
        } else {
            out.push(character);
        }
    }
    out
}

fn yes_or_no(truth: bool) -> String {
    let word = if truth { "yes" } else { "no" };
    word.to_string()
}

fn says_or_nothing(says: Option<&String>) -> String {
    says.map(|says| cell(says)).unwrap_or_default()
}

fn row(cells: &[String]) -> String {
    format!("| {} |", cells.join(" | "))
}

/// A table, or a line that says it has no rows, so nothing reads as left out.
fn table(out: &mut Vec<String>, columns: &[&str], rows: Vec<Vec<String>>) {
    if rows.is_empty() {
        out.push("None.".to_string());
        return;
    }
    let heads: Vec<String> = columns.iter().map(ToString::to_string).collect();
    let rules: Vec<String> = columns.iter().map(|_| "---".to_string()).collect();
    out.push(row(&heads));
    out.push(row(&rules));
    out.extend(rows.iter().map(|cells| row(cells)));
}

fn heading(out: &mut Vec<String>, words: &str) {
    out.push(String::new());
    out.push(format!("## {words}"));
}

fn from_word(from: &FromState) -> String {
    match from {
        FromState::Absent => "absent".to_string(),
        FromState::Status(status) => status.as_str().to_string(),
    }
}

/// What a transition's end reads as in the diagram, whose names are all a declared name's characters.
const COMPUTED: &str = "computed_by_the_move";

fn diagram_lines(diagram: &StateDiagram, out: &mut Vec<String>) {
    heading(
        out,
        &format!(
            "State diagram of {}, by its status field {}",
            diagram.record.as_str(),
            diagram.status_field.as_str()
        ),
    );
    out.push("```mermaid".to_string());
    out.push("stateDiagram-v2".to_string());
    let computed = diagram.transitions.iter().any(|edge| edge.to == ToState::Computed);
    if computed {
        out.push(format!(
            "    state \"whichever status the move computes\" as {COMPUTED}"
        ));
    }
    for edge in &diagram.transitions {
        let from = match &edge.from {
            FromState::Absent => "[*]",
            FromState::Status(status) => status.as_str(),
        };
        let to = match &edge.to {
            ToState::Status(status) => status.as_str(),
            ToState::Computed => COMPUTED,
        };
        out.push(format!("    {from} --> {to}: {}", edge.action.as_str()));
    }
    for status in diagram.statuses.iter().filter(|status| status.is_final) {
        out.push(format!("    {} --> [*]", status.name.as_str()));
    }
    out.push("```".to_string());
    let rows = diagram.statuses.iter().map(|status| {
        vec![
            status.name.as_str().to_string(),
            yes_or_no(status.is_final),
            says_or_nothing(status.says.as_ref()),
        ]
    });
    table(out, &["status", "final", "what it says"], rows.collect());
    for superstate in &diagram.superstates {
        let statuses: Vec<&str> = superstate.statuses.iter().map(Name::as_str).collect();
        out.push(format!(
            "Superstate {}: {}.",
            superstate.name.as_str(),
            statuses.join(", ")
        ));
    }
}

fn shape_words(keys: &[ShapeKey]) -> String {
    if keys.is_empty() {
        return "no input".to_string();
    }
    let each = keys.iter().map(|key| {
        let personal = if key.personal { " (personal)" } else { "" };
        format!("{}: {}{personal}", key.name.as_str(), cell(&key.ty))
    });
    each.collect::<Vec<String>>().join(", ")
}

fn condition_words(decision: Decision, when: Option<&String>) -> String {
    match when {
        Some(when) => format!("{} when {}", decision_word(decision), cell(when)),
        None => decision_word(decision).to_string(),
    }
}

fn who_or_no_one(who: Option<&Who>) -> String {
    who.map_or_else(|| "no one: no statement names it".to_string(), who_words)
}

fn read_of_words(of: &ReadOf) -> (String, String, String) {
    match of {
        ReadOf::Field {
            record,
            field,
            personal,
        } => (
            record.as_str().to_string(),
            field.as_str().to_string(),
            yes_or_no(*personal),
        ),
        ReadOf::Part(part) => ("the app".to_string(), part.as_str().to_string(), yes_or_no(false)),
    }
}

/// What `found` says of a check that ran or did not.
fn off_path_lines(out: &mut Vec<String>, check: &str, found: Option<&Vec<String>>) {
    match found {
        None => out.push(format!("{check}: has not run.")),
        Some(found) if found.is_empty() => out.push(format!("{check}: found nothing.")),
        Some(found) => {
            out.push(format!("{check}:"));
            out.extend(found.iter().map(|one| format!("- {}", cell(one))));
        }
    }
}

fn verdict_word(verdict: Option<RuleOutcome>) -> String {
    verdict.map_or_else(
        || "no verdict: its step did not run".to_string(),
        |verdict| verdict.word().to_string(),
    )
}

impl PolicySheet {
    /// What anyone holding the app's id may read of it (S-TENANT-02): each action it publishes, with its shape.
    pub fn published_lines(&self) -> Vec<String> {
        let rows = self.published.iter().map(|action| {
            vec![
                action.action.as_str().to_string(),
                action.record.as_str().to_string(),
                shape_words(&action.keys),
                says_or_nothing(action.says.as_ref()),
            ]
        });
        let mut out = Vec::new();
        table(&mut out, &["action", "record", "input", "what it says"], rows.collect());
        out
    }

    /// The whole sheet, one line of text at a time, each of them able to sit on one line of a record.
    pub fn lines(&self) -> Vec<String> {
        let mut out = vec![
            format!("# Policy sheet of bundle {}", cell(&self.bundle)),
            "Rendered from this bundle's IR by admission. Nothing here is written by hand.".to_string(),
        ];
        match &self.refused_at {
            Some(step) => out.push(format!("Admission refused this bundle at: {}", cell(step))),
            None => out.push("Admission admitted this bundle.".to_string()),
        }
        heading(&mut out, "Templates");
        let templates = self.templates.iter().map(|template| vec![cell(template)]);
        table(&mut out, &["prefix and hash"], templates.collect());
        for diagram in &self.diagrams {
            diagram_lines(diagram, &mut out);
        }
        self.declared_lines(&mut out);
        self.judged_lines(&mut out);
        self.door_lines(&mut out);
        self.found_lines(&mut out);
        out
    }

    /// Imports, what the app publishes, and who may do and read what.
    fn declared_lines(&self, out: &mut Vec<String>) {
        heading(out, "Imports, each with its pinned contract");
        let imports = self.imports.iter().map(|import| {
            let inputs: Vec<String> = import
                .inputs
                .iter()
                .map(|input| format!("{} ({})", input.action.as_str(), shape_words(&input.keys)))
                .collect();
            vec![
                import.alias.as_str().to_string(),
                cell(import.app_id.as_str()),
                if inputs.is_empty() {
                    "an alias only, with no message inputs".to_string()
                } else {
                    inputs.join("; ")
                },
            ]
        });
        table(out, &["alias", "app", "message inputs it pins"], imports.collect());
        heading(out, "Actions this app publishes");
        out.extend(self.published_lines());
        heading(out, "Who may make each move");
        out.push("A move no permit here covers is refused, and a forbid wins over a permit.".to_string());
        let moves = self.moves.iter().map(|one| {
            vec![
                one.action.as_str().to_string(),
                who_or_no_one(one.who.as_ref()),
                from_word(&one.from),
                condition_words(one.decision, one.when.as_ref()),
            ]
        });
        table(out, &["action", "principal", "from", "decision"], moves.collect());
        heading(out, "Who may read which records and fields");
        out.push("A read no permit here covers is withheld, and a forbid wins over a permit.".to_string());
        let reads = self.reads.iter().map(|one| {
            let (record, field, personal) = read_of_words(&one.of);
            vec![
                record,
                field,
                personal,
                who_or_no_one(one.who.as_ref()),
                condition_words(one.decision, one.when.as_ref()),
            ]
        });
        table(
            out,
            &["record", "field", "personal", "principal", "decision"],
            reads.collect(),
        );
    }

    /// Guards and rules by their sentences, with each rule's verdict and what it rests on, and each module's contract.
    fn judged_lines(&self, out: &mut Vec<String>) {
        heading(out, "Guards, each by its sentence");
        let mut guards = Vec::new();
        for guard in &self.guards {
            if guard.sentences.is_empty() {
                guards.push(vec![
                    guard.action.as_str().to_string(),
                    says_or_nothing(guard.says.as_ref()),
                    "no guard".to_string(),
                ]);
            }
            for sentence in &guard.sentences {
                guards.push(vec![
                    guard.action.as_str().to_string(),
                    says_or_nothing(guard.says.as_ref()),
                    cell(sentence),
                ]);
            }
        }
        table(out, &["action", "what it says", "guard"], guards);
        heading(out, "Rules, each by its sentence and with its verdict");
        let rules = self.rules.iter().map(|rule| {
            vec![
                rule.name.clone(),
                cell(&rule.sentence),
                cell(&rule.form),
                verdict_word(rule.verdict),
            ]
        });
        table(out, &["rule", "sentence", "over", "verdict"], rules.collect());
        for (title, lines) in &self.basis {
            heading(out, title);
            let each: Vec<Vec<String>> = lines.iter().map(|line| vec![cell(line)]).collect();
            table(out, &[*title], each);
        }
        heading(out, "Module contracts: what each proves and what it leaves unchecked");
        let modules = self.modules.iter().map(|module| {
            let one_list = |list: &[String]| {
                let cells: Vec<String> = list.iter().map(|one| cell(one)).collect();
                cells.join("; ")
            };
            vec![
                module.name.clone(),
                module.form.clone(),
                module.source_hash.clone(),
                one_list(&module.proves),
                one_list(&module.checked_at_the_boundary),
                one_list(&module.leaves_unchecked),
            ]
        });
        table(
            out,
            &[
                "module",
                "form",
                "source",
                "proves",
                "checked by a guard at the boundary",
                "leaves unchecked",
            ],
            modules.collect(),
        );
    }

    /// Outside doors, the personal values that flow into them, secret handles, inbound routes and the app's powers.
    fn door_lines(&self, out: &mut Vec<String>) {
        heading(out, "Outside doors");
        let doors = self.doors.iter().map(|door| {
            vec![
                door.name.clone(),
                cell(&door.reach),
                if door.may_repeat {
                    "may repeat"
                } else {
                    "does not repeat"
                }
                .to_string(),
                yes_or_no(door.may_carry_personal_data),
                cell(&door.resends),
                door.deadline_ms.to_string(),
            ]
        });
        table(
            out,
            &[
                "door",
                "reaches",
                "repeats",
                "may carry personal data",
                "after an unknown outcome, resends",
                "deadline in ms",
            ],
            doors.collect(),
        );
        heading(out, "Personal values flowing into a door");
        let flows = self.flows.iter().map(|flow| {
            vec![
                flow.action.as_str().to_string(),
                format!("{} of {}", flow.field.as_str(), flow.record.as_str()),
                flow.door.as_str().to_string(),
                flow.through
                    .as_ref()
                    .map(|module| module.as_str().to_string())
                    .unwrap_or_default(),
                yes_or_no(flow.declared),
            ]
        });
        table(
            out,
            &[
                "move",
                "personal value",
                "door",
                "through the module",
                "door declared to carry it",
            ],
            flows.collect(),
        );
        heading(out, "Secret handles");
        let secrets = self
            .secrets
            .iter()
            .map(|secret| vec![secret.handle.clone(), cell(&secret.place)]);
        table(out, &["handle", "where it goes"], secrets.collect());
        heading(out, "Inbound routes");
        let routes = self.routes.iter().map(|route| {
            vec![
                route.name.as_str().to_string(),
                cell(&route.path),
                route.verifier.word().to_string(),
                route.key.as_str().to_string(),
                route.action.as_str().to_string(),
            ]
        });
        table(
            out,
            &["route", "path", "verifier", "key handle", "action"],
            routes.collect(),
        );
        heading(out, "Powers the app holds as the app principal");
        out.push("Nothing else: a follow-on with no person behind it acts as the app with only these.".to_string());
        let powers = self
            .powers
            .iter()
            .map(|power| vec![cell(&power.what), condition_words(power.decision, power.when.as_ref())]);
        table(out, &["power", "decision"], powers.collect());
    }

    /// What the checks off the admission path found.
    fn found_lines(&self, out: &mut Vec<String>) {
        heading(out, "What checks off the admission path found");
        off_path_lines(out, "Guided search (S-VERIFY-04)", self.off_path.guided_search.as_ref());
        off_path_lines(
            out,
            "Surviving mutants (S-VERIFY-10)",
            self.off_path.surviving_mutants.as_ref(),
        );
    }
}
