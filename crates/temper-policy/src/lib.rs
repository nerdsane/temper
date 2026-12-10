#![forbid(unsafe_code)]

mod statements;

use core::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use cedar_policy_core::ast as cedar;
use cedar_policy_core::authorizer::{AuthorizationError, Authorizer as CedarEngine, Decision};
use cedar_policy_core::entities::{Entities, NoEntitiesSchema, TCComputation};
use cedar_policy_core::extensions::Extensions;

use temper_ir::errors::LimitReached;
use temper_ir::kinds::App;
use temper_ir::kinds::policy::{AppChange, Decision as Says, Who};
use temper_ir::kinds::principal::{CallerKind, Cause};
use temper_ir::kinds::record::Stamp;
use temper_ir::limits::{Count, DepthLeft, POLICY_REQUEST_DEPTH, POLICY_REQUEST_VALUES, POLICY_WORK};
use temper_ir::values::{Name, OpaqueId, Time, Value};
use temper_kernel::commit::{MoveMachine, Serving, StatelessAuthorizer};
use temper_kernel::policy::{
    ActingFor, Authority, Authorizer, AuthorizerFactory, ChangeRequest, DecidedBy, PartRequest, PolicyAnswer,
    PolicyRequest, ReadAnswer, ReadRequest, RequestPrincipal, RequestResource,
};
use temper_kernel::scope::{AppScope, ScopeHandle};
use temper_step::TransitionTable;
use temper_step::authorized::{Authorized, NotAuthorized, WriteRecord};
use temper_step::interpret::cedar_form::{ACTING_FOR, CAUSE, INPUT, NOW, PERSON, RESOURCE};

use statements::{
    Types, attributes, built_in_statements, covered_read_fields, fields_read, of_the_record, policy_of, record_of,
    statement_name, value_of,
};

#[derive(Clone, Debug)]
enum Undecided {
    TypesUnread,
    StatementUnbuilt { name: String },
    Limit(LimitReached),
    PastTheBudget { work: Count, budget: Count },
    RequestUnbuilt,
    Evaluation(cedar::PolicyID),
}

impl Undecided {
    fn why(&self) -> String {
        match self {
            Self::TypesUnread => "the authorizer's own types did not read".to_owned(),
            Self::StatementUnbuilt { name } => format!("{name} did not become Cedar's policy"),
            Self::Limit(limit) => format!("{limit:?}"),
            Self::PastTheBudget { work, budget } => {
                format!(
                    "one evaluation would spend {}, past the app's budget of {}",
                    work.0, budget.0
                )
            }
            Self::RequestUnbuilt => "the request could not be put in the evaluator's form".to_owned(),
            Self::Evaluation(statement) => format!("{statement} could not be evaluated"),
        }
    }
}

impl From<LimitReached> for Undecided {
    fn from(limit: LimitReached) -> Self {
        Self::Limit(limit)
    }
}

#[derive(Clone, Debug)]
struct ReadFieldPlan {
    action: cedar::EntityUID,
    group: usize,
    nodes: u64,
}

#[derive(Debug)]
struct Compiled {
    types: Types,
    groups: Vec<(cedar::PolicySet, u64)>,
    group_reads_record: Vec<bool>,
    /// By each group, the record's fields its statements read, each by name, or None when one reads the record's id or
    /// the record whole: what a list keys one decision of the group by across its rows (`ListAuthorizer`).
    group_fields: Vec<Option<Vec<String>>>,
    by_action: BTreeMap<cedar::EntityUID, usize>,
    nodes_by_action: BTreeMap<cedar::EntityUID, u64>,
    read_fields_by_record: BTreeMap<Name, BTreeMap<Name, ReadFieldPlan>>,
    statement_count: u64,
    on_condition: Vec<String>,
    reads_the_record: Vec<String>,
    declared: Option<BTreeMap<Name, Vec<Name>>>,
    /// By each role, the names of the statements that permit to its holders; and the names of those that permit to an
    /// agent of a kind: all a capped caller's permits count by (S-AUTH-08).
    permits_by_role: BTreeMap<Name, Vec<String>>,
    permits_by_kind: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AskedOf {
    ARecord,
    Nothing,
}

impl Compiled {
    /// Policies are grouped by the actions they cover, and a request is evaluated against its action's group only.
    /// That is exact while no action entity has a parent (`Asked::parts` stores only the principal) and no
    /// condition reads `action` (CedarForm has no action variable). Adding either breaks the grouping.
    fn of(app: &App, (serving_in, itself): (&str, Option<&OpaqueId>), asked_of: AskedOf) -> Result<Self, Undecided> {
        let types = Types::new().ok_or(Undecided::TypesUnread)?;
        let mut policies: Vec<(String, cedar::StaticPolicy, bool, Option<BTreeSet<String>>)> = Vec::new();
        let mut covers_by_action: BTreeMap<cedar::EntityUID, Vec<usize>> = BTreeMap::new();
        let mut nodes_by_action: BTreeMap<cedar::EntityUID, u64> = BTreeMap::new();
        let mut read_keys: BTreeMap<Name, BTreeSet<Name>> = BTreeMap::new();
        let mut statement_count = 0_u64;
        let mut named = BTreeSet::new();
        let mut on_condition = BTreeSet::new();
        let mut reads_the_record = BTreeSet::new();
        let mut permits_by_role: BTreeMap<Name, BTreeSet<String>> = BTreeMap::new();
        let mut permits_by_kind = BTreeSet::new();
        let built_in = built_in_statements();
        for statement in app.policy.statements.iter().chain(&built_in) {
            let of_it = statement.condition.as_ref().map(of_the_record);
            if asked_of == AskedOf::Nothing && of_it.is_some_and(|of_it| of_it.reads_it && !of_it.has_no_form) {
                continue;
            }
            let name = statement_name(serving_in, statement);
            if of_it.is_some_and(|of_it| of_it.reads_it) {
                reads_the_record.insert(name.clone());
            }
            let reads_any_record_part = of_it.is_some_and(|of_it| of_it.reads_it || of_it.reads_id);
            let unbuilt = |_| Undecided::StatementUnbuilt { name: name.clone() };
            let (policy, weight) = policy_of(&types, (app, itself), &name, statement).map_err(unbuilt)?;
            statement_count = statement_count.saturating_add(1);
            for action in &weight.covers {
                let entry = nodes_by_action.entry(action.clone()).or_insert(0);
                *entry = entry.saturating_add(weight.nodes);
            }
            if let Some((record, fields)) = covered_read_fields(app, statement) {
                read_keys.entry(record).or_default().extend(fields);
            }
            if named.insert(name.clone()) {
                let idx = policies.len();
                for action in weight.covers {
                    covers_by_action.entry(action).or_default().push(idx);
                }
                let fields = statement
                    .condition
                    .as_ref()
                    .map_or_else(|| Some(BTreeSet::new()), fields_read);
                policies.push((name.clone(), policy, reads_any_record_part, fields));
            }
            match (statement.decision, &statement.who) {
                (Says::Permit, Who::Role(role)) => {
                    permits_by_role.entry(role.0.clone()).or_default().insert(name.clone());
                }
                (Says::Permit, Who::AgentOfKind(_)) => {
                    permits_by_kind.insert(name.clone());
                }
                (Says::Permit, Who::Caller(_) | Who::ImportedApp(_) | Who::Group(_) | Who::Owners)
                | (Says::Forbid, _) => {}
            }
            if statement.condition.is_some() {
                on_condition.insert(name);
            }
        }
        let mut groups: Vec<(cedar::PolicySet, u64)> = Vec::new();
        let mut group_reads_record: Vec<bool> = Vec::new();
        let mut group_fields: Vec<Option<Vec<String>>> = Vec::new();
        let mut by_signature: BTreeMap<Vec<usize>, usize> = BTreeMap::new();
        let mut by_action: BTreeMap<cedar::EntityUID, usize> = BTreeMap::new();
        for (action, indices) in covers_by_action {
            let group = match by_signature.get(&indices).copied() {
                Some(existing) => existing,
                None => {
                    let mut group_set = cedar::PolicySet::new();
                    let mut reads_record = false;
                    let mut fields = Some(BTreeSet::new());
                    for &idx in &indices {
                        if let Some((name, policy, policy_reads, policy_fields)) = policies.get(idx) {
                            reads_record |= *policy_reads;
                            fields = fields.zip(policy_fields.as_ref()).map(|(mut all, more)| {
                                all.extend(more.iter().cloned());
                                all
                            });
                            group_set
                                .add_static(policy.clone())
                                .map_err(|_| Undecided::StatementUnbuilt { name: name.clone() })?;
                        }
                    }
                    let count = u64::try_from(indices.len()).unwrap_or(u64::MAX);
                    let id = groups.len();
                    groups.push((group_set, count));
                    group_reads_record.push(reads_record);
                    group_fields.push(fields.map(|all| all.into_iter().collect()));
                    by_signature.insert(indices, id);
                    id
                }
            };
            by_action.insert(action, group);
        }
        let mut read_fields_by_record: BTreeMap<Name, BTreeMap<Name, ReadFieldPlan>> = BTreeMap::new();
        for (record, fields) in read_keys {
            let mut plans = BTreeMap::new();
            for field in fields {
                let action = types.read_of(&record, field.as_str());
                if let Some(&group) = by_action.get(&action) {
                    let nodes = nodes_by_action.get(&action).copied().unwrap_or(0);
                    plans.insert(field, ReadFieldPlan { action, group, nodes });
                }
            }
            if !plans.is_empty() {
                read_fields_by_record.insert(record, plans);
            }
        }
        let declared = (asked_of == AskedOf::Nothing).then(|| declared_fields(app));
        Ok(Self {
            types,
            groups,
            group_reads_record,
            group_fields,
            by_action,
            nodes_by_action,
            read_fields_by_record,
            statement_count,
            on_condition: on_condition.into_iter().collect(),
            reads_the_record: reads_the_record.into_iter().collect(),
            declared,
            permits_by_role: permits_by_role
                .into_iter()
                .map(|(role, names)| (role, names.into_iter().collect()))
                .collect(),
            permits_by_kind: permits_by_kind.into_iter().collect(),
        })
    }

    /// The statements a capped principal's permit counts by (S-AUTH-08, focus-temper-v2, a Forum post): a
    /// role's permit for a role it claims, which only one its person holds satisfies, since a role's statement asks for
    /// the role; and an agent kind's, which holds only for a kind its binding lists. A permit to a caller's kind (any
    /// agent, any person), to an imported app, to a group or to the owners never counts for it. None is no cap.
    fn hired_for(&self, principal: &RequestPrincipal) -> Option<BTreeSet<&str>> {
        let only = principal.only_roles.as_ref()?;
        let by_roles = only.iter().filter_map(|role| self.permits_by_role.get(role)).flatten();
        Some(by_roles.chain(&self.permits_by_kind).map(String::as_str).collect())
    }

    fn decided_by(&self, reached: &Reached) -> DecidedBy {
        if reached.allowed {
            return DecidedBy::Permit;
        }
        reached
            .forbids
            .first()
            .map_or(DecidedBy::NoStatement, |statement| DecidedBy::Forbid {
                statement: statement.clone(),
                on_condition: self.on_condition.binary_search(statement).is_ok(),
            })
    }

    fn work(&self, action: &cedar::EntityUID, values: u64) -> u64 {
        let nodes = self.nodes_by_action.get(action).copied().unwrap_or(0);
        values
            .saturating_mul(nodes.saturating_add(1))
            .saturating_add(self.statement_count)
    }
}

fn declared_fields(app: &App) -> BTreeMap<Name, Vec<Name>> {
    let stamps: Vec<Name> = Stamp::BOTH.iter().map(|stamp| stamp.name()).collect();
    let of_each = app.records.iter().map(|record| {
        let declared = record.fields.iter().map(|field| field.name.clone());
        let fields: Vec<Name> = declared.chain(stamps.iter().cloned()).collect();
        (record.name.clone(), fields)
    });
    of_each.collect()
}

/// Counts of Cedar authorizer calls and policy evaluations made while answering a request.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EvalCount {
    pub authorizer_calls: u64,
    pub statement_evaluations: u64,
}

#[derive(Debug)]
pub struct CedarAuthorizer {
    compiled: Result<Arc<Compiled>, Undecided>,
    budget: Count,
    converted: Vec<Name>,
    of_nothing: Option<Box<Self>>,
}

struct Asked<'a> {
    principal: &'a RequestPrincipal,
    acting_for: &'a ActingFor,
    cause: Cause,
    now: &'a Time,
    resource: Option<&'a RequestResource>,
    input: Option<&'a BTreeMap<Name, Value>>,
}

impl<'a> Asked<'a> {
    /// What a request asks of who asks it, when and why, of no record and with no input.
    const fn by(principal: &'a RequestPrincipal, acting_for: &'a ActingFor, cause: Cause, now: &'a Time) -> Self {
        Asked {
            principal,
            acting_for,
            cause,
            now,
            resource: None,
            input: None,
        }
    }

    fn values(&self) -> Result<u64, LimitReached> {
        let identity = self.principal.groups.len().saturating_add(self.principal.roles.len());
        let identity = identity.saturating_add(self.principal.agent_kind.iter().count());
        let mut counted = u64::try_from(identity).unwrap_or(u64::MAX);
        POLICY_REQUEST_VALUES.within(Count(counted))?;
        let fields = self.resource.into_iter().flat_map(|resource| resource.fields.values());
        let input = self.input.into_iter().flat_map(BTreeMap::values);
        for value in fields.chain(input) {
            count_values(value, DepthLeft::of(POLICY_REQUEST_DEPTH), &mut counted)?;
        }
        Ok(counted)
    }

    fn parts(&self, types: &Types) -> Option<(cedar::EntityUID, cedar::Context, Entities)> {
        let principal_uid = types.principal(self.principal.kind, &self.principal.id);
        let mut principal = cedar::Entity::with_uid(principal_uid.clone());
        for group in &self.principal.groups {
            principal.add_parent(types.group(group));
        }
        for role in &self.principal.roles {
            principal.add_parent(types.role(role));
        }
        if self.principal.owner {
            principal.add_parent(types.owners());
        }
        match (&self.principal.agent_kind, self.principal.kind) {
            (Some(kind), _) => principal.add_parent(types.agent_kind(kind)),
            (None, CallerKind::AgentForPerson) => principal.add_parent(types.no_agent_kind()),
            (
                None,
                CallerKind::Person | CallerKind::App | CallerKind::Platform | CallerKind::Anonymous | CallerKind::Hook,
            ) => {}
        }
        let entities = Entities::from_entities(
            [principal],
            None::<&NoEntitiesSchema>,
            TCComputation::AssumeAlreadyComputed,
            Extensions::none(),
        )
        .ok()?;
        let context = self.context(types)?;
        Some((principal_uid, context, entities))
    }

    fn context(&self, types: &Types) -> Option<cedar::Context> {
        let levels = DepthLeft::of(POLICY_REQUEST_DEPTH).deeper().ok()?;
        let acting_for = match self.acting_for {
            ActingFor::Person(person) => types.user(person),
            ActingFor::NoPerson => types.no_person(),
        };
        let person = person_of(types, self.principal, self.acting_for);
        let input = self.input.into_iter().flatten();
        let mut pairs = vec![
            (ACTING_FOR, cedar::RestrictedExpr::val(acting_for)),
            (CAUSE, cedar::RestrictedExpr::val(types.cause(self.cause))),
            (PERSON, cedar::RestrictedExpr::val(person)),
            (INPUT, record_of(attributes(types, input, &levels))?),
        ];
        if let Some(resource) = self.resource {
            let fields = attributes(types, resource.fields.iter(), &levels);
            pairs.push((RESOURCE, record_of(fields)?));
        }
        if let Some(now) = value_of(types, &Value::Time(self.now.clone()), levels.child()) {
            pairs.push((NOW, now));
        }
        let record = record_of(pairs)?;
        cedar::Context::from_expr(record.as_borrowed(), Extensions::none()).ok()
    }
}

fn person_of(types: &Types, principal: &RequestPrincipal, acting_for: &ActingFor) -> cedar::EntityUID {
    match (principal.kind, acting_for) {
        (CallerKind::Person, _) => types.user(&principal.id),
        (
            CallerKind::AgentForPerson
            | CallerKind::App
            | CallerKind::Platform
            | CallerKind::Anonymous
            | CallerKind::Hook,
            ActingFor::Person(person),
        ) => types.user(person),
        (
            CallerKind::AgentForPerson
            | CallerKind::App
            | CallerKind::Platform
            | CallerKind::Anonymous
            | CallerKind::Hook,
            ActingFor::NoPerson,
        ) => types.no_person(),
    }
}

fn count_values(value: &Value, depth: DepthLeft, counted: &mut u64) -> Result<(), LimitReached> {
    let below = depth.deeper()?;
    *counted = counted.saturating_add(1);
    POLICY_REQUEST_VALUES.within(Count(*counted))?;
    for part in value.parts() {
        count_values(part, below.child(), counted)?;
    }
    Ok(())
}

impl CedarAuthorizer {
    /// An authorizer that serves no app's scope, so it knows no app as itself: a permit for the app lets no one in, and a
    /// forbid holds for every app.
    pub fn new(app: &App, budget: Count) -> Self {
        Self::named_in(app, budget, ("", None))
    }

    pub fn serving(app: &App, budget: Count, serving_in: &ScopeHandle<AppScope>) -> Self {
        let itself = serving_in.scope().app().principal_id();
        Self::named_in(app, budget, (&serving_in.app_key_prefix(), Some(&itself)))
    }

    fn named_in(app: &App, budget: Count, serving_in: (&str, Option<&OpaqueId>)) -> Self {
        let converted: Vec<Name> = app.converters.iter().map(|one| one.record.clone()).collect();
        let of_nothing = Self {
            compiled: Compiled::of(app, serving_in, AskedOf::Nothing).map(Arc::new),
            budget,
            converted: converted.clone(),
            of_nothing: None,
        };
        Self {
            compiled: Compiled::of(app, serving_in, AskedOf::ARecord).map(Arc::new),
            budget,
            converted,
            of_nothing: Some(Box::new(of_nothing)),
        }
    }

    /// A read authorizer prepared for repeated reads of `template.resource.record` by `template`'s caller, cause, and time
    /// (S-POLICY-02, S-READ-02).
    #[must_use]
    pub fn list_authorizer(&self, template: &ReadRequest) -> ListAuthorizer {
        let of_nothing = self.of_nothing.as_deref().map(|authorizer| {
            Box::new(Self {
                compiled: authorizer.compiled.clone(),
                budget: authorizer.budget,
                converted: Vec::new(),
                of_nothing: None,
            })
        });
        let fallback = Self {
            compiled: self.compiled.clone(),
            budget: self.budget,
            converted: Vec::new(),
            of_nothing,
        };
        ListAuthorizer::new(fallback, template)
    }

    /// Same answer as [`Authorizer::readable`], paired with the Cedar evaluation counts it took.
    pub fn readable_counted(&self, request: &ReadRequest) -> (ReadAnswer, EvalCount) {
        let mut count = EvalCount::default();
        let answer = match self.fields_readable(request, &mut count) {
            Ok(fields) => ReadAnswer::Fields(fields),
            Err(undecided) => ReadAnswer::EngineError { why: undecided.why() },
        };
        (answer, count)
    }

    fn afford(&self, work: u64) -> Result<(), Undecided> {
        POLICY_WORK.within(Count(work))?;
        if work > self.budget.0 {
            return Err(Undecided::PastTheBudget {
                work: Count(work),
                budget: self.budget,
            });
        }
        Ok(())
    }

    fn decide_move(&self, request: &PolicyRequest) -> Result<bool, Undecided> {
        Ok(self.reach_move(request, false)?.allowed)
    }

    /// What the policy says of one action on one resource, once the request is affordable: the action and resource are
    /// the types' own, named by `entities`.
    fn reach(
        &self,
        asked: &Asked<'_>,
        need_forbids: bool,
        entities: impl FnOnce(&Types) -> (cedar::EntityUID, cedar::EntityUID),
    ) -> Result<Reached, Undecided> {
        let compiled = self.compiled.as_ref().map_err(Clone::clone)?;
        let values = asked.values()?;
        let (action, resource) = entities(&compiled.types);
        self.afford(compiled.work(&action, values))?;
        let (principal, context, held) = asked.parts(&compiled.types).ok_or(Undecided::RequestUnbuilt)?;
        let Some(group) = compiled.by_action.get(&action).copied() else {
            return Ok(Reached::default());
        };
        let mut count = EvalCount::default();
        let wants = Wants {
            forbids: need_forbids,
            hired_for: compiled.hired_for(asked.principal),
        };
        reached(
            compiled,
            group,
            (principal, action, resource),
            context,
            &held,
            &wants,
            &mut count,
        )
    }

    fn reach_move(&self, request: &PolicyRequest, need_forbids: bool) -> Result<Reached, Undecided> {
        let asked = Asked {
            resource: Some(&request.resource),
            input: Some(&request.input),
            ..Asked::by(&request.principal, &request.acting_for, request.cause, &request.now)
        };
        self.reach(&asked, need_forbids, |types| {
            (
                types.action(&request.set, &request.action.0),
                types.record(&request.resource.record, &request.resource.id),
            )
        })
    }

    fn part_permitted(&self, request: &PartRequest) -> Result<bool, Undecided> {
        let asked = Asked::by(&request.principal, &request.acting_for, request.cause, &request.now);
        let part = request.part;
        Ok(self
            .reach(&asked, false, |types| (types.read_of_part(part), types.part(part)))?
            .allowed)
    }

    fn change_allowed(&self, request: &ChangeRequest) -> Result<bool, Undecided> {
        let compiled = self.compiled.as_ref().map_err(Clone::clone)?;
        let asked = Asked::by(&request.principal, &request.acting_for, request.cause, &request.now);
        let change = request.change;
        let reached = self.reach(&asked, true, |types| (types.change_of_app(change), types.the_app()))?;
        let own_key = request.own_key
            && request.change == AppChange::WriteVaultKey
            && request.principal.kind == CallerKind::Person;
        Ok(reached.allowed || (own_key && compiled.decided_by(&reached) == DecidedBy::NoStatement))
    }

    fn fields_readable(&self, request: &ReadRequest, count: &mut EvalCount) -> Result<Vec<Name>, Undecided> {
        let each = self.reach_each_field(request, false, count)?;
        Ok(each
            .into_iter()
            .filter(|(_, reached)| reached.allowed)
            .map(|(field, _)| field)
            .collect())
    }

    fn reach_each_field(
        &self,
        request: &ReadRequest,
        need_forbids: bool,
        count: &mut EvalCount,
    ) -> Result<Vec<(Name, Reached)>, Undecided> {
        let compiled = self.compiled.as_ref().map_err(Clone::clone)?;
        let asked = Asked {
            resource: Some(&request.resource),
            ..Asked::by(&request.principal, &request.acting_for, request.cause, &request.now)
        };
        let values = asked.values()?;
        let record = &request.resource.record;
        let each_field: Vec<&Name> = match &compiled.declared {
            Some(declared) => declared.get(record).into_iter().flatten().collect(),
            None => request.resource.fields.keys().collect(),
        };
        let reads: Vec<(&Name, cedar::EntityUID)> = each_field
            .into_iter()
            .map(|field| (field, compiled.types.read_of(record, field.as_str())))
            .collect();
        let work = reads.iter().fold(0_u64, |total, (_, read)| {
            total.saturating_add(compiled.work(read, values))
        });
        self.afford(work)?;
        let (principal, context, entities) = asked.parts(&compiled.types).ok_or(Undecided::RequestUnbuilt)?;
        let resource = compiled.types.record(&request.resource.record, &request.resource.id);
        let wants = Wants {
            forbids: need_forbids,
            hired_for: compiled.hired_for(&request.principal),
        };
        let mut seen: BTreeMap<usize, Reached> = BTreeMap::new();
        let mut each = Vec::new();
        for (field, read) in reads {
            let outcome = match compiled.by_action.get(&read).copied() {
                None => Reached::default(),
                Some(group) => match seen.get(&group) {
                    Some(cached) => cached.clone(),
                    None => {
                        let parts = (principal.clone(), read, resource.clone());
                        let got = reached(compiled, group, parts, context.clone(), &entities, &wants, count)?;
                        seen.insert(group, got.clone());
                        got
                    }
                },
            };
            each.push((field.clone(), outcome));
        }
        Ok(each)
    }

    fn read_decision(&self, request: &ReadRequest) -> Result<DecidedBy, Undecided> {
        let compiled = self.compiled.as_ref().map_err(Clone::clone)?;
        let mut count = EvalCount::default();
        let each = self.reach_each_field(request, true, &mut count)?;
        if each.iter().any(|(_, reached)| reached.allowed) {
            return Ok(DecidedBy::Permit);
        }
        if each.is_empty() || each.iter().any(|(_, reached)| reached.forbids.is_empty()) {
            return Ok(DecidedBy::NoStatement);
        }
        let first = each.iter().min_by_key(|(_, reached)| reached.forbids.first());
        Ok(first.map_or(DecidedBy::NoStatement, |(_, reached)| compiled.decided_by(reached)))
    }
}

#[derive(Clone, Default)]
struct Reached {
    allowed: bool,
    forbids: Vec<String>,
}

/// What an evaluation is asked for past its decision: the forbids that refused it, and, for a capped principal, the
/// statements whose permit counts ([`Compiled::hired_for`]).
struct Wants<'a> {
    forbids: bool,
    hired_for: Option<BTreeSet<&'a str>>,
}

fn reached(
    compiled: &Compiled,
    group: usize,
    (principal, action, resource): (cedar::EntityUID, cedar::EntityUID, cedar::EntityUID),
    context: cedar::Context,
    entities: &Entities,
    wants: &Wants<'_>,
    count: &mut EvalCount,
) -> Result<Reached, Undecided> {
    let Some((set, set_size)) = compiled.groups.get(group) else {
        return Ok(Reached::default());
    };
    let known = |uid| cedar::EntityUIDEntry::known(uid, None);
    let request = cedar::Request::new_unchecked(known(principal), known(action), known(resource), Some(context));
    let authorizer = CedarEngine::new();
    count.authorizer_calls = count.authorizer_calls.saturating_add(1);
    count.statement_evaluations = count.statement_evaluations.saturating_add(*set_size);
    let response = authorizer.is_authorized(request.clone(), set, entities);
    let failed = response
        .diagnostics
        .errors
        .iter()
        .map(|AuthorizationError::PolicyEvaluationError { id, .. }| id)
        .min();
    if let Some(id) = failed {
        return Err(Undecided::Evaluation(id.clone()));
    }
    Ok(match response.decision {
        // No forbid holds, and a capped principal is let through only by a permit of a role it was hired for, every
        // other one no permit of its (S-AUTH-08).
        Decision::Allow => Reached {
            allowed: wants.hired_for.as_ref().is_none_or(|hired| {
                let reason = response.diagnostics.reason.iter();
                reason.map(ToString::to_string).any(|id| hired.contains(id.as_str()))
            }),
            forbids: Vec::new(),
        },
        Decision::Deny => {
            if !wants.forbids {
                return Ok(Reached::default());
            }
            count.authorizer_calls = count.authorizer_calls.saturating_add(1);
            count.statement_evaluations = count.statement_evaluations.saturating_add(*set_size);
            let core = authorizer.is_authorized_core(request, set, entities);
            let holds_a_permit = core
                .definitely_satisfied()
                .any(|statement| statement.effect() == cedar::Effect::Permit);
            let by_name: BTreeSet<String> = core
                .must_be_determining()
                .map(|statement| statement.id().to_string())
                .collect();
            let named =
                |statement: &String| holds_a_permit || compiled.reads_the_record.binary_search(statement).is_err();
            Reached {
                allowed: false,
                forbids: by_name.into_iter().filter(named).collect(),
            }
        }
    })
}

fn answered(decision: Result<bool, Undecided>) -> PolicyAnswer {
    match decision {
        Ok(true) => PolicyAnswer::Permit,
        Ok(false) => PolicyAnswer::Refuse,
        Err(undecided) => PolicyAnswer::EngineError { why: undecided.why() },
    }
}

impl Authorizer for CedarAuthorizer {
    fn decide(&self, request: &PolicyRequest) -> PolicyAnswer {
        answered(self.decide_move(request))
    }

    fn authorize(&self, request: &PolicyRequest, position: u64) -> Result<Authorized<WriteRecord>, NotAuthorized> {
        if self.of_nothing.is_none() {
            return Err(NotAuthorized::Undecided {
                why: "what is asked of a record that isn't there writes nothing".to_owned(),
            });
        }
        match self.decide_move(request) {
            Ok(true) => Ok(Authorized::mint(
                request.resource.record.clone(),
                request.resource.id.clone(),
                position,
            )),
            Ok(false) => Err(NotAuthorized::Refused),
            Err(undecided) => Err(NotAuthorized::Undecided { why: undecided.why() }),
        }
    }

    fn decided_by(&self, request: &PolicyRequest) -> DecidedBy {
        let (Ok(compiled), Ok(reached)) = (&self.compiled, self.reach_move(request, true)) else {
            return DecidedBy::Undecided;
        };
        compiled.decided_by(&reached)
    }

    fn read_decided_by(&self, request: &ReadRequest) -> DecidedBy {
        self.read_decision(request).unwrap_or(DecidedBy::Undecided)
    }

    fn readable(&self, request: &ReadRequest) -> ReadAnswer {
        self.readable_counted(request).0
    }

    fn part_readable(&self, request: &PartRequest) -> PolicyAnswer {
        answered(self.part_permitted(request))
    }

    fn change_permitted(&self, request: &ChangeRequest) -> PolicyAnswer {
        answered(self.change_allowed(request))
    }

    fn of_nothing(&self) -> StatelessAuthorizer<'_> {
        StatelessAuthorizer::new(match &self.of_nothing {
            Some(authorizer) => authorizer.as_ref(),
            None => self,
        })
    }

    fn for_list(&self, template: &ReadRequest) -> Option<Box<dyn Authorizer>> {
        self.of_nothing.as_ref()?;
        Some(Box::new(self.list_authorizer(template)))
    }

    fn for_conversion(&self) -> Option<Box<dyn Authorizer>> {
        self.of_nothing.as_ref()?;
        Some(Box::new(ConversionAuthorizer {
            converted: self.converted.clone(),
        }))
    }
}

/// The authorizer a bundle's declared converters write through (S-EVOLVE-02): authorizes only platform-initiated
/// writes to record types this bundle declares a converter for, independent of any action name.
#[derive(Debug)]
struct ConversionAuthorizer {
    converted: Vec<Name>,
}

impl Authorizer for ConversionAuthorizer {
    fn decide(&self, _request: &PolicyRequest) -> PolicyAnswer {
        PolicyAnswer::Refuse
    }

    fn authorize(&self, request: &PolicyRequest, position: u64) -> Result<Authorized<WriteRecord>, NotAuthorized> {
        if request.principal.kind != CallerKind::Platform {
            return Err(NotAuthorized::Refused);
        }
        if self.converted.contains(&request.resource.record) {
            Ok(Authorized::mint(
                request.resource.record.clone(),
                request.resource.id.clone(),
                position,
            ))
        } else {
            Err(NotAuthorized::Refused)
        }
    }

    fn decided_by(&self, _request: &PolicyRequest) -> DecidedBy {
        DecidedBy::NoStatement
    }

    fn read_decided_by(&self, _request: &ReadRequest) -> DecidedBy {
        DecidedBy::NoStatement
    }

    fn readable(&self, _request: &ReadRequest) -> ReadAnswer {
        ReadAnswer::Fields(Vec::new())
    }

    fn part_readable(&self, _request: &PartRequest) -> PolicyAnswer {
        PolicyAnswer::Refuse
    }

    fn change_permitted(&self, _request: &ChangeRequest) -> PolicyAnswer {
        PolicyAnswer::Refuse
    }

    fn of_nothing(&self) -> StatelessAuthorizer<'_> {
        StatelessAuthorizer::new(self)
    }

    fn for_list(&self, _template: &ReadRequest) -> Option<Box<dyn Authorizer>> {
        None
    }

    fn for_conversion(&self) -> Option<Box<dyn Authorizer>> {
        None
    }
}

/// A read authorizer prepared for repeated reads of one record type by one caller, cause, and time (S-POLICY-02, S-READ-02).
///
/// Policy groups whose statements inspect neither the record's fields nor its id are evaluated once when this authorizer is
/// built; per-row value/depth/work budgets and present-field intersections still run on every row so every verdict matches
/// [`CedarAuthorizer::readable`] identically. A group whose statements read the record only by its fields' names is decided
/// once for each set of those fields' values the rows hold: the decision
/// reads nothing else that differs between rows of one list. A group that reads the record's id or the record whole is
/// still decided on every row.
#[derive(Debug)]
pub struct ListAuthorizer {
    authorizer: CedarAuthorizer,
    record: Name,
    principal: RequestPrincipal,
    acting_for: ActingFor,
    cause: Cause,
    now: Time,
    base_parts_ok: bool,
    cached: BTreeMap<usize, Result<bool, Undecided>>,
    /// The decisions of record-reading groups so far in this list, by group and the values of the fields it reads (None
    /// where a row lacks one). It lives as long as the list does and no other list sees it.
    remembered: RefCell<BTreeMap<RememberedBy, Result<bool, Undecided>>>,
    prep_count: EvalCount,
}

/// How many decisions one list remembers. Each holds the values of the fields its group reads, so a list of many rows that
/// all differ would otherwise hold a copy of those fields of each; past this, a row is decided by Cedar, as every row was
/// before lists remembered.
const LIST_REMEMBERS: usize = 1024;

/// A group, and the values of the fields it reads as one row holds them: None where the row lacks one.
type RememberedBy = (usize, Vec<Option<Value>>);

struct RowParts<'a> {
    principal: cedar::EntityUID,
    context: cedar::Context,
    entities: Entities,
    resource: cedar::EntityUID,
    wants: Wants<'a>,
}

impl ListAuthorizer {
    fn new(authorizer: CedarAuthorizer, template: &ReadRequest) -> Self {
        let mut cached = BTreeMap::new();
        let mut prep_count = EvalCount::default();
        let mut base_parts_ok = false;
        let empty_resource = RequestResource {
            record: template.resource.record.clone(),
            id: OpaqueId::new(String::new()),
            fields: BTreeMap::new(),
        };
        let base_asked = Asked {
            resource: Some(&empty_resource),
            ..Asked::by(&template.principal, &template.acting_for, template.cause, &template.now)
        };
        if let Ok(compiled) = &authorizer.compiled
            && let Some((principal_uid, base_context, entities)) = base_asked.parts(&compiled.types)
        {
            base_parts_ok = true;
            let mut group_actions: BTreeMap<usize, cedar::EntityUID> = BTreeMap::new();
            if let Some(plans) = compiled.read_fields_by_record.get(&template.resource.record) {
                for plan in plans.values() {
                    if !compiled.group_reads_record.get(plan.group).copied().unwrap_or(true) {
                        group_actions.entry(plan.group).or_insert_with(|| plan.action.clone());
                    }
                }
            }
            let resource_uid = compiled.types.record(&template.resource.record, &empty_resource.id);
            let wants = Wants {
                forbids: false,
                hired_for: compiled.hired_for(&template.principal),
            };
            for (group, action) in group_actions {
                let parts = (principal_uid.clone(), action, resource_uid.clone());
                let outcome = reached(
                    compiled,
                    group,
                    parts,
                    base_context.clone(),
                    &entities,
                    &wants,
                    &mut prep_count,
                );
                cached.insert(group, outcome.map(|got| got.allowed));
            }
        }
        Self {
            authorizer,
            record: template.resource.record.clone(),
            principal: template.principal.clone(),
            acting_for: template.acting_for.clone(),
            cause: template.cause,
            now: template.now.clone(),
            base_parts_ok,
            cached,
            remembered: RefCell::new(BTreeMap::new()),
            prep_count,
        }
    }

    /// The Cedar evaluation counts spent preparing this list authorizer before any row was checked.
    #[must_use]
    pub const fn prep_eval_count(&self) -> EvalCount {
        self.prep_count
    }

    /// Same answer as [`Authorizer::readable`], paired with the Cedar evaluation counts spent on this row.
    pub fn readable_counted(&self, request: &ReadRequest) -> (ReadAnswer, EvalCount) {
        let mut count = EvalCount::default();
        let answer = match self.fields_readable(request, &mut count) {
            Ok(fields) => ReadAnswer::Fields(fields),
            Err(undecided) => ReadAnswer::EngineError { why: undecided.why() },
        };
        (answer, count)
    }

    fn matches_template(&self, request: &ReadRequest) -> bool {
        request.resource.record == self.record
            && request.principal == self.principal
            && request.acting_for == self.acting_for
            && request.cause == self.cause
            && request.now == self.now
    }

    fn fields_readable(&self, request: &ReadRequest, count: &mut EvalCount) -> Result<Vec<Name>, Undecided> {
        if !self.matches_template(request) {
            return self.authorizer.fields_readable(request, count);
        }
        let compiled = self.authorizer.compiled.as_ref().map_err(Clone::clone)?;
        let asked = Asked {
            resource: Some(&request.resource),
            ..Asked::by(&request.principal, &request.acting_for, request.cause, &request.now)
        };
        let values = asked.values()?;
        let record_fields = compiled.read_fields_by_record.get(&self.record);
        let mut work = 0_u64;
        for field in request.resource.fields.keys() {
            let nodes = record_fields
                .and_then(|by_field| by_field.get(field))
                .map_or(0, |plan| plan.nodes);
            let field_work = values
                .saturating_mul(nodes.saturating_add(1))
                .saturating_add(compiled.statement_count);
            work = work.saturating_add(field_work);
        }
        self.authorizer.afford(work)?;
        if !self.base_parts_ok {
            return Err(Undecided::RequestUnbuilt);
        }
        let mut allowed = Vec::new();
        let mut row_seen: BTreeMap<usize, bool> = BTreeMap::new();
        let mut row_parts: Option<RowParts<'_>> = None;
        for field in request.resource.fields.keys() {
            let Some(plan) = record_fields.and_then(|by_field| by_field.get(field)) else {
                continue;
            };
            let permitted = if let Some(outcome) = self.cached.get(&plan.group) {
                outcome.clone()?
            } else if let Some(&seen) = row_seen.get(&plan.group) {
                seen
            } else if let Some(outcome) = self.recall(plan.group, request).and_then(|key| self.recalled(&key)) {
                let permitted = outcome?;
                row_seen.insert(plan.group, permitted);
                permitted
            } else {
                let row = match row_parts.as_ref() {
                    Some(parts) => parts,
                    None => {
                        let (principal, context, entities) =
                            asked.parts(&compiled.types).ok_or(Undecided::RequestUnbuilt)?;
                        let resource = compiled.types.record(&request.resource.record, &request.resource.id);
                        let wants = Wants {
                            forbids: false,
                            hired_for: compiled.hired_for(&request.principal),
                        };
                        row_parts.insert(RowParts {
                            principal,
                            context,
                            entities,
                            resource,
                            wants,
                        })
                    }
                };
                let parts = (row.principal.clone(), plan.action.clone(), row.resource.clone());
                let got = reached(
                    compiled,
                    plan.group,
                    parts,
                    row.context.clone(),
                    &row.entities,
                    &row.wants,
                    count,
                )
                .map(|got| got.allowed);
                if let Some(key) = self.recall(plan.group, request) {
                    self.remember(key, &got);
                }
                let permitted = got?;
                row_seen.insert(plan.group, permitted);
                permitted
            };
            if permitted {
                allowed.push(field.clone());
            }
        }
        Ok(allowed)
    }

    /// What this group's decision on this row is remembered by, if the group reads the record only by its fields' names.
    fn recall(&self, group: usize, request: &ReadRequest) -> Option<RememberedBy> {
        let compiled = self.authorizer.compiled.as_ref().ok()?;
        let fields = compiled.group_fields.get(group)?.as_ref()?;
        let of_each = fields.iter().map(|field| {
            let mut held = request.resource.fields.iter();
            held.find(|(name, _)| name.as_str() == field)
                .map(|(_, value)| value.clone())
        });
        Some((group, of_each.collect()))
    }

    fn recalled(&self, key: &RememberedBy) -> Option<Result<bool, Undecided>> {
        self.remembered.try_borrow().ok()?.get(key).cloned()
    }

    fn remember(&self, key: RememberedBy, outcome: &Result<bool, Undecided>) {
        if let Ok(mut remembered) = self.remembered.try_borrow_mut()
            && remembered.len() < LIST_REMEMBERS
        {
            remembered.insert(key, outcome.clone());
        }
    }
}

impl Authorizer for ListAuthorizer {
    fn decide(&self, request: &PolicyRequest) -> PolicyAnswer {
        self.authorizer.decide(request)
    }

    fn authorize(&self, _request: &PolicyRequest, _position: u64) -> Result<Authorized<WriteRecord>, NotAuthorized> {
        Err(NotAuthorized::Undecided {
            why: "a list authorizer writes nothing".to_owned(),
        })
    }

    fn decided_by(&self, request: &PolicyRequest) -> DecidedBy {
        self.authorizer.decided_by(request)
    }

    fn read_decided_by(&self, request: &ReadRequest) -> DecidedBy {
        self.authorizer.read_decided_by(request)
    }

    fn readable(&self, request: &ReadRequest) -> ReadAnswer {
        self.readable_counted(request).0
    }

    fn part_readable(&self, request: &PartRequest) -> PolicyAnswer {
        self.authorizer.part_readable(request)
    }

    fn change_permitted(&self, request: &ChangeRequest) -> PolicyAnswer {
        self.authorizer.change_permitted(request)
    }

    fn of_nothing(&self) -> StatelessAuthorizer<'_> {
        self.authorizer.of_nothing()
    }

    /// Already a list authorizer: it is asked of the rows it was made for.
    fn for_list(&self, _template: &ReadRequest) -> Option<Box<dyn Authorizer>> {
        None
    }

    fn for_conversion(&self) -> Option<Box<dyn Authorizer>> {
        None
    }
}

#[derive(Debug, Default)]
pub struct CedarAuthorizers;

impl AuthorizerFactory for CedarAuthorizers {
    type Authorizer = CedarAuthorizer;
    fn authorizer_for(&self, app: &App, serving_in: &ScopeHandle<AppScope>) -> CedarAuthorizer {
        CedarAuthorizer::serving(app, POLICY_WORK.value(), serving_in)
    }
}

pub fn machine_for(app: App, authority: Authority, budget: Count) -> MoveMachine {
    let authorizer = CedarAuthorizer::new(&app, budget);
    let serving = Serving {
        bundle: String::new(),
        control_position: 0,
    };
    MoveMachine::new(TransitionTable::new(app), serving).under_policy(Box::new(authorizer), authority)
}
