#![forbid(unsafe_code)]

mod statements;

use std::collections::{BTreeMap, BTreeSet};

use cedar_policy_core::ast as cedar;
use cedar_policy_core::authorizer::{AuthorizationError, Authorizer, Decision};
use cedar_policy_core::entities::{Entities, NoEntitiesSchema, TCComputation};
use cedar_policy_core::extensions::Extensions;

use temper_ir::errors::LimitReached;
use temper_ir::kinds::App;
use temper_ir::kinds::policy::AppChange;
use temper_ir::kinds::principal::{CallerKind, Cause};
use temper_ir::kinds::record::KERNEL_COMMIT_ACTION;
use temper_ir::kinds::record::Stamp;
use temper_ir::limits::{Count, DepthLeft, POLICY_REQUEST_DEPTH, POLICY_REQUEST_VALUES, POLICY_WORK};
use temper_ir::values::{Name, Time, Value};
use temper_kernel::commit::{DoorOfAnyRecord, DoorOfNothing, MoveMachine, Serving};
use temper_kernel::policy::{
    ActingFor, Authority, ChangeRequest, DecidedBy, MakesDoors, PartRequest, PolicyAnswer, PolicyDoor, PolicyRequest,
    ReadAnswer, ReadRequest, RequestPrincipal, RequestResource,
};
use temper_kernel::scope::{AppScope, ScopeHandle};
use temper_step::TransitionTable;
use temper_step::authorized::{Authorized, NotAuthorized, WriteRecord};
use temper_step::interpret::cedar_form::{ACTING_FOR, CAUSE, INPUT, NOW, PERSON, RESOURCE};

use statements::{
    Types, attributes, built_in_statements, of_the_record, policy_of, record_of, statement_name, value_of,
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
            Self::TypesUnread => "the door's own types did not read".to_owned(),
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

#[derive(Debug)]
struct Compiled {
    types: Types,
    groups: Vec<(cedar::PolicySet, u64)>,
    by_action: BTreeMap<cedar::EntityUID, usize>,
    nodes_by_action: BTreeMap<cedar::EntityUID, u64>,
    statement_count: u64,
    on_condition: Vec<String>,
    reads_the_record: Vec<String>,
    declared: Option<BTreeMap<Name, Vec<Name>>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AskedOf {
    ARecord,
    Nothing,
    /// Any record of the type, the record unknown: each permit's condition holds and each forbid with a condition stops
    /// no one, so what this refuses no record's state could let through (S-CLUSTER-02).
    AnyRecord,
}

impl Compiled {
    /// Policies are grouped by the actions they cover, and a request is evaluated against its action's group only.
    /// That is exact while no action entity has a parent (`Asked::parts` stores only the principal) and no
    /// condition reads `action` (CedarForm has no action variable). Adding either breaks the grouping.
    fn of(app: &App, serving_in: &str, asked_of: AskedOf) -> Result<Self, Undecided> {
        let types = Types::new().ok_or(Undecided::TypesUnread)?;
        let mut policies: Vec<(String, cedar::StaticPolicy)> = Vec::new();
        let mut covers_by_action: BTreeMap<cedar::EntityUID, Vec<usize>> = BTreeMap::new();
        let mut nodes_by_action: BTreeMap<cedar::EntityUID, u64> = BTreeMap::new();
        let mut statement_count = 0_u64;
        let mut named = BTreeSet::new();
        let mut on_condition = BTreeSet::new();
        let mut reads_the_record = BTreeSet::new();
        let built_in = built_in_statements();
        for statement in app.policy.statements.iter().chain(&built_in) {
            let relaxed;
            let statement = match (asked_of, &statement.condition, statement.decision) {
                (AskedOf::AnyRecord, Some(_), temper_ir::kinds::policy::Decision::Forbid) => continue,
                (AskedOf::AnyRecord, Some(_), temper_ir::kinds::policy::Decision::Permit) => {
                    relaxed = temper_ir::kinds::policy::Statement {
                        condition: None,
                        ..statement.clone()
                    };
                    &relaxed
                }
                _ => statement,
            };
            let of_it = statement.condition.as_ref().map(of_the_record);
            if asked_of == AskedOf::Nothing && of_it.is_some_and(|of_it| of_it.reads_it && !of_it.has_no_form) {
                continue;
            }
            let name = statement_name(serving_in, statement);
            if of_it.is_some_and(|of_it| of_it.reads_it) {
                reads_the_record.insert(name.clone());
            }
            let unbuilt = |_| Undecided::StatementUnbuilt { name: name.clone() };
            let (policy, weight) = policy_of(&types, app, &name, statement).map_err(unbuilt)?;
            statement_count = statement_count.saturating_add(1);
            for action in &weight.covers {
                let entry = nodes_by_action.entry(action.clone()).or_insert(0);
                *entry = entry.saturating_add(weight.nodes);
            }
            if named.insert(name.clone()) {
                let idx = policies.len();
                for action in weight.covers {
                    covers_by_action.entry(action).or_default().push(idx);
                }
                policies.push((name.clone(), policy));
            }
            if statement.condition.is_some() {
                on_condition.insert(name);
            }
        }
        let mut groups: Vec<(cedar::PolicySet, u64)> = Vec::new();
        let mut by_signature: BTreeMap<Vec<usize>, usize> = BTreeMap::new();
        let mut by_action: BTreeMap<cedar::EntityUID, usize> = BTreeMap::new();
        for (action, indices) in covers_by_action {
            let group = match by_signature.get(&indices).copied() {
                Some(existing) => existing,
                None => {
                    let mut group_set = cedar::PolicySet::new();
                    for &idx in &indices {
                        if let Some((name, policy)) = policies.get(idx) {
                            group_set
                                .add_static(policy.clone())
                                .map_err(|_| Undecided::StatementUnbuilt { name: name.clone() })?;
                        }
                    }
                    let count = u64::try_from(indices.len()).unwrap_or(u64::MAX);
                    let id = groups.len();
                    groups.push((group_set, count));
                    by_signature.insert(indices, id);
                    id
                }
            };
            by_action.insert(action, group);
        }
        let declared = (asked_of != AskedOf::ARecord).then(|| declared_fields(app));
        Ok(Self {
            types,
            groups,
            by_action,
            nodes_by_action,
            statement_count,
            on_condition: on_condition.into_iter().collect(),
            reads_the_record: reads_the_record.into_iter().collect(),
            declared,
        })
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
pub struct CedarDoor {
    compiled: Result<Compiled, Undecided>,
    budget: Count,
    converted: Vec<Name>,
    of_nothing: Option<Box<Self>>,
    /// This policy asked of any record of a type, the record unknown ([`PolicyDoor::of_any_record`]).
    of_any: Option<Box<Self>>,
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

impl CedarDoor {
    pub fn new(app: &App, budget: Count) -> Self {
        Self::named_in(app, budget, "")
    }

    pub fn serving(app: &App, budget: Count, serving_in: &ScopeHandle<AppScope>) -> Self {
        Self::named_in(app, budget, &serving_in.app_key_prefix())
    }

    fn named_in(app: &App, budget: Count, serving_in: &str) -> Self {
        let converted: Vec<Name> = app.converters.iter().map(|one| one.record.clone()).collect();
        let asked_of = |asked_of| Self {
            compiled: Compiled::of(app, serving_in, asked_of),
            budget,
            converted: converted.clone(),
            of_nothing: None,
            of_any: None,
        };
        let (of_nothing, of_any) = (asked_of(AskedOf::Nothing), asked_of(AskedOf::AnyRecord));
        Self {
            compiled: Compiled::of(app, serving_in, AskedOf::ARecord),
            budget,
            converted,
            of_nothing: Some(Box::new(of_nothing)),
            of_any: Some(Box::new(of_any)),
        }
    }

    /// Same answer as [`PolicyDoor::readable`], paired with the Cedar evaluation counts it took.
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
        reached(
            compiled,
            group,
            (principal, action, resource),
            context,
            &held,
            need_forbids,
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
        let mut seen: BTreeMap<usize, Reached> = BTreeMap::new();
        let mut each = Vec::new();
        for (field, read) in reads {
            let outcome = match compiled.by_action.get(&read).copied() {
                None => Reached::default(),
                Some(group) => match seen.get(&group) {
                    Some(cached) => cached.clone(),
                    None => {
                        let parts = (principal.clone(), read, resource.clone());
                        let got = reached(compiled, group, parts, context.clone(), &entities, need_forbids, count)?;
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

fn reached(
    compiled: &Compiled,
    group: usize,
    (principal, action, resource): (cedar::EntityUID, cedar::EntityUID, cedar::EntityUID),
    context: cedar::Context,
    entities: &Entities,
    need_forbids: bool,
    count: &mut EvalCount,
) -> Result<Reached, Undecided> {
    let Some((set, set_size)) = compiled.groups.get(group) else {
        return Ok(Reached::default());
    };
    let known = |uid| cedar::EntityUIDEntry::known(uid, None);
    let request = cedar::Request::new_unchecked(known(principal), known(action), known(resource), Some(context));
    let authorizer = Authorizer::new();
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
        Decision::Allow => Reached {
            allowed: true,
            forbids: Vec::new(),
        },
        Decision::Deny => {
            if !need_forbids {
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

impl PolicyDoor for CedarDoor {
    fn decide(&self, request: &PolicyRequest) -> PolicyAnswer {
        answered(self.decide_move(request))
    }

    fn authorize(&self, request: &PolicyRequest, position: u64) -> Result<Authorized<WriteRecord>, NotAuthorized> {
        if self.of_nothing.is_none() {
            return Err(NotAuthorized::Undecided {
                why: "what is asked of a record that isn't there writes nothing".to_owned(),
            });
        }
        let allowed = if request.action.0.as_str() == KERNEL_COMMIT_ACTION {
            Ok(self.converted.contains(&request.resource.record))
        } else {
            self.decide_move(request)
        };
        match allowed {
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

    fn of_nothing(&self) -> DoorOfNothing<'_> {
        DoorOfNothing::new(match &self.of_nothing {
            Some(door) => door.as_ref(),
            None => self,
        })
    }

    fn of_any_record(&self) -> Option<DoorOfAnyRecord<'_>> {
        let door: &dyn PolicyDoor = self.of_any.as_deref()?;
        Some(DoorOfAnyRecord::new(door))
    }
}

#[derive(Debug, Default)]
pub struct CedarDoors;

impl MakesDoors for CedarDoors {
    type Door = CedarDoor;
    fn door_of(&self, app: &App, serving_in: &ScopeHandle<AppScope>) -> CedarDoor {
        CedarDoor::serving(app, POLICY_WORK.value(), serving_in)
    }
}

pub fn machine_for(app: App, authority: Authority, budget: Count) -> MoveMachine {
    let door = CedarDoor::new(&app, budget);
    let serving = Serving {
        bundle: String::new(),
        control_position: 0,
    };
    MoveMachine::new(TransitionTable::new(app), serving).under_policy(Box::new(door), authority)
}
