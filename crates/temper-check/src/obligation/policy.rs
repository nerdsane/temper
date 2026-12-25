//! A rule about the policy (S-VERIFY-10) as solver questions, over what the app's authorizer decides: its own statements and
//! the built-in ones, as `temper-policy`'s authorizer turns them into Cedar and decides with them. A question is about any one
//! request the rule's caller and moves or reads cover, and is unsatisfiable only when the authorizer decides as the rule says
//! for every such request.
//!
//! What a request can be is read as widely as the authorizer could see it, so a proof holds of every real request:
//! - its caller's kind, groups, roles, ownership, agent kind (or none), the roles a capped credential claims, its cause,
//!   and whether an app caller is the app itself or one an import names, are each free, within what the authorizer's own
//!   entities allow: one kind, one cause, at most one agent kind, and an agent of no known kind in the authorizer's
//!   `NoAgentKind`;
//! - a statement's condition is read exactly where it is made only of truths, the caller's kind or agent kind, the
//!   move's cause, `not`, `and` and `or`, none of which Cedar can fail on. Any other condition is a free truth that may
//!   also fail to evaluate, which, as the authorizer decides, refuses the whole request (`Undecided::Evaluation`);
//! - an authorizer may know no app as itself (`CedarAuthorizer::new`), so whether it does is free too.
//!
//! So a rule that needs some condition to hold, or to stay unevaluated, is not proven, which leaves it as unproven as
//! before and never proves a false one. What a proof does not cover is the authorizer's limits on one request (its values,
//! depth and work): a request past them is refused as an engine error, as no statement says.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use temper_ir::kinds::App;
use temper_ir::kinds::policy::{AppChange, AppPart, Decision, ReadFields, Statement, What, Who, built_in_statements};
use temper_ir::kinds::principal::{CallerKind, Cause};
use temper_ir::kinds::record::STAMP_NAMES;
use temper_ir::limits::{DepthLeft, RECURSION};
use temper_ir::values::{Name, Value};
use temper_step::interpret::cedar_form::{CAUSE, CedarForm, CedarTwo, forbidden_as_of_kind, form_of};

use super::questions::{Asking, NoQuestion};

const KINDS: [CallerKind; 6] = [
    CallerKind::Person,
    CallerKind::AgentForPerson,
    CallerKind::App,
    CallerKind::Platform,
    CallerKind::Anonymous,
    CallerKind::Hook,
];

pub(super) const CAUSES: [Cause; 6] = [
    Cause::Request,
    Cause::TimerFire,
    Cause::IntentDelivery,
    Cause::Message,
    Cause::ModuleAnswer,
    Cause::EffectAnswer,
];

fn kind_word(kind: CallerKind) -> &'static str {
    match kind {
        CallerKind::Person => "pk_person",
        CallerKind::AgentForPerson => "pk_agent",
        CallerKind::App => "pk_app",
        CallerKind::Platform => "pk_platform",
        CallerKind::Anonymous => "pk_anonymous",
        CallerKind::Hook => "pk_hook",
    }
}

fn cause_word(cause: Cause) -> &'static str {
    match cause {
        Cause::Request => "pc_request",
        Cause::TimerFire => "pc_timer",
        Cause::IntentDelivery => "pc_intent",
        Cause::Message => "pc_message",
        Cause::ModuleAnswer => "pc_module",
        Cause::EffectAnswer => "pc_effect",
    }
}

const OWNER: &str = "p_owner";
const HAS_AGENT_KIND: &str = "p_has_kind";
const CAPPED: &str = "p_capped";
const OWN_KEY: &str = "p_own_key";
const NO_ITSELF: &str = "p_no_itself";
const ITSELF: &str = "p_itself";

/// What one request asks of the authorizer, as the authorizer names it: one Cedar action.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Asked {
    Move(Name, Name),
    Read(Name, String),
    Part(AppPart),
    Change(AppChange),
}

/// Who a question's request comes from.
pub enum Asker<'a> {
    /// Any caller the rule names.
    Named(&'a Who),
    /// Whoever could have armed a timer, as its fire asks for them: a caller with no capped credential, of what some
    /// permit of a move names that a caller can't change between an arming and its fire (its kind, being this app, or
    /// being an app it imports). What can change (groups, roles, ownership) is left free.
    Arming,
}

/// Every name a statement or a rule reads of a caller, each given its own truth.
#[derive(Default)]
struct Names {
    groups: Vec<Name>,
    roles: Vec<Name>,
    kinds: Vec<Name>,
}

impl Names {
    fn at(list: &mut Vec<Name>, name: &Name) -> usize {
        if let Some(at) = list.iter().position(|held| held == name) {
            return at;
        }
        list.push(name.clone());
        list.len().saturating_sub(1)
    }

    fn group(&mut self, name: &Name) -> String {
        format!("pg_{}", Self::at(&mut self.groups, name))
    }

    fn role(&mut self, name: &Name) -> String {
        format!("pr_{}", Self::at(&mut self.roles, name))
    }

    fn claims(&mut self, name: &Name) -> String {
        format!("pq_{}", Self::at(&mut self.roles, name))
    }

    fn agent_kind(&mut self, name: &Name) -> String {
        format!("pa_{}", Self::at(&mut self.kinds, name))
    }
}

fn all_of(items: &[String]) -> String {
    match items {
        [] => "true".to_string(),
        [one] => one.clone(),
        _ => format!("(and {})", items.join(" ")),
    }
}

fn any_of(items: &[String]) -> String {
    match items {
        [] => "false".to_string(),
        [one] => one.clone(),
        _ => format!("(or {})", items.join(" ")),
    }
}

fn not(one: &str) -> String {
    format!("(not {one})")
}

fn exactly_one(words: &[&str]) -> Vec<String> {
    let mut said = alloc::vec![any_of(
        &words.iter().map(|word| (*word).to_string()).collect::<Vec<_>>()
    )];
    said.extend(at_most_one(words));
    said
}

fn at_most_one(words: &[&str]) -> Vec<String> {
    let mut said = Vec::new();
    for (at, one) in words.iter().enumerate() {
        for other in words.iter().skip(at.saturating_add(1)) {
            said.push(not(&format!("(and {one} {other})")));
        }
    }
    said
}

/// A condition Cedar evaluates with no failure, as a truth over the request's own truths; or none, where it might fail
/// or reads anything else.
fn exactly(form: &CedarForm<'_>, names: &mut Names, depth: DepthLeft) -> Option<String> {
    let below = depth.deeper().ok()?;
    let each = |items: &[CedarForm<'_>], names: &mut Names| {
        items
            .iter()
            .map(|item| exactly(item, names, below.child()))
            .collect::<Option<Vec<String>>>()
    };
    match form {
        CedarForm::Truth(truth) | CedarForm::Literal(Value::Bool(truth)) => Some(truth.to_string()),
        CedarForm::IsCaller(of, kind) => matches!(**of, CedarForm::Principal).then(|| kind_word(*kind).to_string()),
        CedarForm::AgentOfKind(kind) => Some(names.agent_kind(kind)),
        CedarForm::AgentOfNoKnownKind => Some(no_known_kind()),
        CedarForm::Not(one) => exactly(one, names, below.child()).map(|one| not(&one)),
        CedarForm::And(items) if !items.is_empty() => each(items, names).map(|items| all_of(&items)),
        CedarForm::Or(items) if !items.is_empty() => each(items, names).map(|items| any_of(&items)),
        CedarForm::Two(CedarTwo::Equal, one, other) => cause_of(one, other).or_else(|| cause_of(other, one)),
        CedarForm::NoForm(_)
        | CedarForm::Literal(_)
        | CedarForm::Text(_)
        | CedarForm::Cause(_)
        | CedarForm::Principal
        | CedarForm::Resource
        | CedarForm::Context
        | CedarForm::Attribute(..)
        | CedarForm::Negate(_)
        | CedarForm::Two(..)
        | CedarForm::If(..)
        | CedarForm::And(_)
        | CedarForm::Or(_)
        | CedarForm::Set(_)
        | CedarForm::Record(_) => None,
    }
}

/// `context.cause == <cause>`, which is how `form_of` writes a move's cause and holds no failure.
fn cause_of(one: &CedarForm<'_>, other: &CedarForm<'_>) -> Option<String> {
    let (CedarForm::Attribute(of, key), CedarForm::Cause(cause)) = (one, other) else {
        return None;
    };
    (*key == CAUSE && matches!(**of, CedarForm::Context)).then(|| cause_word(*cause).to_string())
}

/// An agent whose kind is unknown is in the authorizer's `NoAgentKind`, and only an agent for a person can be one.
fn no_known_kind() -> String {
    format!("(and {} (not {HAS_AGENT_KIND}))", kind_word(CallerKind::AgentForPerson))
}

/// One statement as the authorizer holds it: when its scope holds of the request, whether it holds, and whether it fails.
struct Held {
    permits: bool,
    covers: Vec<Asked>,
    applies: String,
    fails: String,
    /// A permit that counts for a capped caller (`Compiled::hired_for`): a role's for a role it claims, an agent
    /// kind's always.
    hired: String,
}

fn covers(app: &App, what: &What) -> Vec<Asked> {
    match what {
        What::Moves { record, actions } => actions
            .iter()
            .map(|action| Asked::Move(record.0.clone(), action.0.clone()))
            .collect(),
        What::Reads { record, fields } => read_fields(app, &record.0, fields)
            .into_iter()
            .map(|field| Asked::Read(record.0.clone(), field))
            .collect(),
        What::ReadsOfApp(part) => alloc::vec![Asked::Part(*part)],
        What::ChangesOfApp(change) => alloc::vec![Asked::Change(*change)],
    }
}

fn read_fields(app: &App, record: &Name, fields: &ReadFields) -> Vec<String> {
    match fields {
        ReadFields::Only(fields) => fields.iter().map(|field| field.as_str().to_string()).collect(),
        ReadFields::All => {
            let declared = app.record(record).into_iter().flat_map(|one| &one.fields);
            let named = declared.map(|field| field.name.as_str().to_string());
            named
                .chain(STAMP_NAMES.iter().map(|stamp| (*stamp).to_string()))
                .collect()
        }
    }
}

/// Whether the caller is this app, which an import's alias names.
fn imported(app: &App, alias: &Name) -> Option<String> {
    app.imports
        .iter()
        .position(|import| import.alias == *alias)
        .map(|at| format!("pi_{at}"))
}

fn held(app: &App, at: usize, statement: &Statement, names: &mut Names) -> Held {
    let permits = statement.decision == Decision::Permit;
    let app_kind = kind_word(CallerKind::App);
    let mut always_fails = false;
    let mut condition = statement.condition.as_ref();
    let scope = match &statement.who {
        // `policy_of`: the app itself only, and an authorizer that knows no app as itself lets none in by its permit, whose
        // condition is then `false`, and holds its forbid for every app.
        Who::Caller(CallerKind::App) if permits => format!("(and {app_kind} (not {NO_ITSELF}) {ITSELF})"),
        Who::Caller(CallerKind::App) => format!("(and {app_kind} (or {NO_ITSELF} {ITSELF}))"),
        Who::Caller(kind) => kind_word(*kind).to_string(),
        Who::AgentOfKind(kind) if permits => names.agent_kind(kind),
        // A forbid's condition is its kind's, for an agent of it or of no known kind, before its own (`policy_of`).
        Who::AgentOfKind(kind) => {
            let forbidden = exactly(&forbidden_as_of_kind(kind), names, DepthLeft::of(RECURSION));
            let forbidden = forbidden.unwrap_or_else(|| "true".to_string());
            format!("(and {} {forbidden})", kind_word(CallerKind::AgentForPerson))
        }
        Who::Group(group) => names.group(&group.0),
        Who::Role(role) => names.role(&role.0),
        Who::Owners => OWNER.to_string(),
        Who::ImportedApp(alias) => match imported(app, alias) {
            Some(it) => format!("(and {app_kind} {it})"),
            // No import of the alias: its condition is one Cedar can't read, which fails on every request.
            None => {
                always_fails = true;
                condition = None;
                "true".to_string()
            }
        },
    };
    let hired = match &statement.who {
        Who::Role(role) if permits => names.claims(&role.0),
        Who::AgentOfKind(_) if permits => "true".to_string(),
        Who::Role(_) | Who::AgentOfKind(_) | Who::Caller(_) | Who::Group(_) | Who::ImportedApp(_) | Who::Owners => {
            "false".to_string()
        }
    };
    let covered = covers(app, &statement.what);
    let (applies, fails) = if always_fails {
        ("false".to_string(), scope)
    } else {
        match condition {
            None => (scope, "false".to_string()),
            Some(condition) => {
                let form = form_of(condition, DepthLeft::of(RECURSION));
                match exactly(&form, names, DepthLeft::of(RECURSION)) {
                    Some(says) => (format!("(and {scope} {says})"), "false".to_string()),
                    None => (
                        format!("(and {scope} ps_{at} (not pe_{at}))"),
                        format!("(and {scope} pe_{at})"),
                    ),
                }
            }
        }
    };
    Held {
        permits,
        covers: covered,
        applies,
        fails,
        hired,
    }
}

/// Whether the authorizer lets this one request through, as `CedarAuthorizer` decides it: no statement it evaluates fails, a permit
/// holds and no forbid does, a capped caller's permit is one it was hired for; and a person's write of its own vault
/// key that no statement decides.
fn allowed(statements: &[Held], asked: &Asked) -> String {
    let covering = |held: &&Held| held.covers.contains(asked);
    let permits: Vec<String> = statements
        .iter()
        .filter(covering)
        .filter(|held| held.permits)
        .map(|held| held.applies.clone())
        .collect();
    let hired: Vec<String> = statements
        .iter()
        .filter(covering)
        .filter(|held| held.permits)
        .map(|held| format!("(and {} {})", held.applies, held.hired))
        .collect();
    let forbids: Vec<String> = statements
        .iter()
        .filter(covering)
        .filter(|held| !held.permits)
        .map(|held| held.applies.clone())
        .collect();
    // A read fails whole when a statement over any field the authorizer reads of the record fails (`reach_each_field`).
    let evaluated = |held: &&Held| match asked {
        Asked::Read(record, _) => held
            .covers
            .iter()
            .any(|one| matches!(one, Asked::Read(of, _) if of == record)),
        Asked::Move(..) | Asked::Part(_) | Asked::Change(_) => held.covers.contains(asked),
    };
    let fails: Vec<String> = statements
        .iter()
        .filter(evaluated)
        .map(|held| held.fails.clone())
        .collect();
    let (fails, forbids) = (any_of(&fails), any_of(&forbids));
    let through = all_of(&[
        not(&fails),
        any_of(&permits),
        not(&forbids),
        format!("(or (not {CAPPED}) {})", any_of(&hired)),
    ]);
    if *asked == Asked::Change(AppChange::WriteVaultKey) {
        let own = all_of(&[
            not(&fails),
            OWN_KEY.to_string(),
            kind_word(CallerKind::Person).to_string(),
            not(&forbids),
        ]);
        return any_of(&[through, own]);
    }
    through
}

fn who_is(app: &App, who: &Who, names: &mut Names) -> Result<String, NoQuestion> {
    Ok(match who {
        Who::Caller(kind) => kind_word(*kind).to_string(),
        Who::AgentOfKind(kind) => format!(
            "(and {} {})",
            kind_word(CallerKind::AgentForPerson),
            names.agent_kind(kind)
        ),
        Who::Group(group) => names.group(&group.0),
        Who::Role(role) => names.role(&role.0),
        Who::Owners => OWNER.to_string(),
        Who::ImportedApp(alias) => match imported(app, alias) {
            Some(it) => format!("(and {} {it})", kind_word(CallerKind::App)),
            None => return Err(NoQuestion::ReadsWhatHasNoForm),
        },
    })
}

/// What any caller who can make a move at all is, by what it can't change: so whoever arms a timer, as every move traces
/// back to a request some permit of a move let through.
fn arming(app: &App) -> Result<Vec<String>, NoQuestion> {
    let mut said = Vec::new();
    for statement in &app.policy.statements {
        if statement.decision != Decision::Permit || !matches!(statement.what, What::Moves { .. }) {
            continue;
        }
        said.push(match &statement.who {
            Who::Caller(CallerKind::App) => format!("(and {} {ITSELF})", kind_word(CallerKind::App)),
            Who::Caller(kind) => kind_word(*kind).to_string(),
            Who::AgentOfKind(_) => kind_word(CallerKind::AgentForPerson).to_string(),
            Who::ImportedApp(alias) => match imported(app, alias) {
                Some(it) => format!("(and {} {it})", kind_word(CallerKind::App)),
                None => return Err(NoQuestion::ReadsWhatHasNoForm),
            },
            Who::Group(_) | Who::Role(_) | Who::Owners => "true".to_string(),
        });
    }
    Ok(said)
}

/// The questions that the authorizer decides `decides` for every request from `asker` of each of `what`, under `cause` if
/// one is given and under any cause if not: one for the rule, or one for each action or field it names.
pub fn questions_of_policy(
    app: &App,
    asker: &Asker<'_>,
    what: &What,
    decides: Decision,
    cause: Option<Cause>,
    asking: Asking,
) -> Result<Vec<String>, NoQuestion> {
    let mut names = Names::default();
    let built_in = built_in_statements();
    let statements: Vec<Held> = app
        .policy
        .statements
        .iter()
        .chain(&built_in)
        .enumerate()
        .map(|(at, statement)| held(app, at, statement, &mut names))
        .collect();
    let mut facts = Vec::new();
    facts.extend(exactly_one(&KINDS.map(kind_word)));
    facts.extend(exactly_one(&CAUSES.map(cause_word)));
    match asker {
        Asker::Named(who) => facts.push(who_is(app, who, &mut names)?),
        Asker::Arming => {
            facts.push(not(CAPPED));
            facts.push(any_of(&arming(app)?));
        }
    }
    if let Some(cause) = cause {
        facts.push(cause_word(cause).to_string());
    }
    let kinds: Vec<String> = (0..names.kinds.len()).map(|at| format!("pa_{at}")).collect();
    facts.extend(at_most_one(&kinds.iter().map(String::as_str).collect::<Vec<_>>()));
    facts.extend(kinds.iter().map(|kind| format!("(=> {kind} {HAS_AGENT_KIND})")));
    // Two aliases of one app name one caller.
    for (at, one) in app.imports.iter().enumerate() {
        for (other_at, other) in app.imports.iter().enumerate().skip(at.saturating_add(1)) {
            if one.app_id == other.app_id {
                facts.push(format!("(= pi_{at} pi_{other_at})"));
            }
        }
    }
    let mut breaks = Vec::new();
    for asked in covers(app, what) {
        let through = allowed(&statements, &asked);
        breaks.push(match decides {
            Decision::Permit => not(&through),
            Decision::Forbid => through,
        });
    }
    let mut declared = String::new();
    let mut words: Vec<String> = KINDS.iter().map(|kind| kind_word(*kind).to_string()).collect();
    words.extend(CAUSES.iter().map(|cause| cause_word(*cause).to_string()));
    for word in [OWNER, HAS_AGENT_KIND, CAPPED, OWN_KEY, NO_ITSELF, ITSELF] {
        words.push(word.to_string());
    }
    words.extend((0..names.groups.len()).map(|at| format!("pg_{at}")));
    words.extend((0..names.roles.len()).flat_map(|at| [format!("pr_{at}"), format!("pq_{at}")]));
    words.extend(kinds);
    words.extend((0..app.imports.len()).map(|at| format!("pi_{at}")));
    words.extend((0..statements.len()).flat_map(|at| [format!("ps_{at}"), format!("pe_{at}")]));
    for word in &words {
        declared.push_str(&format!("(declare-const {word} Bool)\n"));
    }
    let question = |broken: &str| {
        let mut text = declared.clone();
        for fact in &facts {
            text.push_str(&format!("(assert {fact})\n"));
        }
        text.push_str(&format!("(assert {broken})\n"));
        text
    };
    Ok(match asking {
        Asking::OnePerRule => alloc::vec![question(&any_of(&breaks))],
        Asking::OnePerMove => breaks.iter().map(|broken| question(broken)).collect(),
    })
}
