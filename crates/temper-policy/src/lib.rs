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
use temper_kernel::commit::{DoorOfNothing, MoveMachine, Serving};
use temper_kernel::policy::{
    ActingFor, Authority, ChangeRequest, DecidedBy, MakesDoors, PartRequest, PolicyAnswer, PolicyDoor, PolicyRequest,
    ReadAnswer, ReadRequest, RequestPrincipal, RequestResource,
};
use temper_kernel::scope::{AppScope, ScopeHandle};
use temper_step::TransitionTable;
use temper_step::authorized::{Authorized, NotAuthorized, WriteRecord};
use temper_step::interpret::cedar_form::{ACTING_FOR, CAUSE, INPUT, NOW, PERSON, RESOURCE};

use statements::{
    Types, Weight, attributes, built_in_statements, of_the_record, policy_of, record_of, statement_name, value_of,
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
    set: cedar::PolicySet,
    weights: Vec<Weight>,
    on_condition: BTreeSet<String>,
    reads_the_record: BTreeSet<String>,
    declared: Option<BTreeMap<Name, Vec<Name>>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AskedOf {
    ARecord,
    Nothing,
}

impl Compiled {
    fn of(app: &App, serving_in: &str, asked_of: AskedOf) -> Result<Self, Undecided> {
        let types = Types::new().ok_or(Undecided::TypesUnread)?;
        let mut set = cedar::PolicySet::new();
        let mut weights = Vec::new();
        let mut named = BTreeSet::new();
        let mut on_condition = BTreeSet::new();
        let mut reads_the_record = BTreeSet::new();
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
            let unbuilt = |_| Undecided::StatementUnbuilt { name: name.clone() };
            let (policy, weight) = policy_of(&types, app, &name, statement).map_err(unbuilt)?;
            weights.push(weight);
            if named.insert(name.clone()) {
                set.add_static(policy)
                    .map_err(|_| Undecided::StatementUnbuilt { name: name.clone() })?;
            }
            if statement.condition.is_some() {
                on_condition.insert(name);
            }
        }
        let declared = (asked_of == AskedOf::Nothing).then(|| declared_fields(app));
        Ok(Self {
            types,
            set,
            weights,
            on_condition,
            reads_the_record,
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
                on_condition: self.on_condition.contains(statement),
            })
    }

    fn work(&self, action: &cedar::EntityUID, values: u64) -> u64 {
        let on_this = self.weights.iter().filter(|weight| weight.covers.contains(action));
        let nodes = on_this.fold(0_u64, |total, weight| total.saturating_add(weight.nodes));
        let statements = u64::try_from(self.weights.len()).unwrap_or(u64::MAX);
        values
            .saturating_mul(nodes.saturating_add(1))
            .saturating_add(statements)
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

#[derive(Debug)]
pub struct CedarDoor {
    compiled: Result<Compiled, Undecided>,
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

impl CedarDoor {
    pub fn new(app: &App, budget: Count) -> Self {
        Self::named_in(app, budget, "")
    }

    pub fn serving(app: &App, budget: Count, serving_in: &ScopeHandle<AppScope>) -> Self {
        Self::named_in(app, budget, &serving_in.app_key_prefix())
    }

    fn named_in(app: &App, budget: Count, serving_in: &str) -> Self {
        let of_nothing = Self {
            compiled: Compiled::of(app, serving_in, AskedOf::Nothing),
            budget,
            converted: app.converters.iter().map(|one| one.record.clone()).collect(),
            of_nothing: None,
        };
        Self {
            compiled: Compiled::of(app, serving_in, AskedOf::ARecord),
            budget,
            converted: app.converters.iter().map(|one| one.record.clone()).collect(),
            of_nothing: Some(Box::new(of_nothing)),
        }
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
        Ok(self.reach_move(request)?.allowed)
    }

    fn reach_move(&self, request: &PolicyRequest) -> Result<Reached, Undecided> {
        let compiled = self.compiled.as_ref().map_err(Clone::clone)?;
        let asked = Asked {
            resource: Some(&request.resource),
            input: Some(&request.input),
            ..Asked::by(&request.principal, &request.acting_for, request.cause, &request.now)
        };
        let values = asked.values()?;
        let action = compiled.types.action(&request.set, &request.action.0);
        self.afford(compiled.work(&action, values))?;
        let (principal, context, entities) = asked.parts(&compiled.types).ok_or(Undecided::RequestUnbuilt)?;
        let resource = compiled.types.record(&request.resource.record, &request.resource.id);
        reached(compiled, (principal, action, resource), context, &entities)
    }

    fn part_permitted(&self, request: &PartRequest) -> Result<bool, Undecided> {
        let compiled = self.compiled.as_ref().map_err(Clone::clone)?;
        let asked = Asked::by(&request.principal, &request.acting_for, request.cause, &request.now);
        let values = asked.values()?;
        let action = compiled.types.read_of_part(request.part);
        self.afford(compiled.work(&action, values))?;
        let (principal, context, entities) = asked.parts(&compiled.types).ok_or(Undecided::RequestUnbuilt)?;
        let resource = compiled.types.part(request.part);
        permitted(compiled, (principal, action, resource), context, &entities)
    }

    fn change_allowed(&self, request: &ChangeRequest) -> Result<bool, Undecided> {
        let compiled = self.compiled.as_ref().map_err(Clone::clone)?;
        let asked = Asked::by(&request.principal, &request.acting_for, request.cause, &request.now);
        let values = asked.values()?;
        let action = compiled.types.change_of_app(request.change);
        self.afford(compiled.work(&action, values))?;
        let (principal, context, entities) = asked.parts(&compiled.types).ok_or(Undecided::RequestUnbuilt)?;
        let resource = compiled.types.the_app();
        let reached = reached(compiled, (principal, action, resource), context, &entities)?;
        let own_key = request.own_key
            && request.change == AppChange::WriteVaultKey
            && request.principal.kind == CallerKind::Person;
        Ok(reached.allowed || (own_key && compiled.decided_by(&reached) == DecidedBy::NoStatement))
    }

    fn fields_readable(&self, request: &ReadRequest) -> Result<Vec<Name>, Undecided> {
        let each = self.reach_each_field(request)?;
        Ok(each
            .into_iter()
            .filter(|(_, reached)| reached.allowed)
            .map(|(field, _)| field)
            .collect())
    }

    fn reach_each_field(&self, request: &ReadRequest) -> Result<Vec<(Name, Reached)>, Undecided> {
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
        let mut each = Vec::new();
        for (field, read) in reads {
            let parts = (principal.clone(), read, resource.clone());
            each.push((field.clone(), reached(compiled, parts, context.clone(), &entities)?));
        }
        Ok(each)
    }

    fn read_decision(&self, request: &ReadRequest) -> Result<DecidedBy, Undecided> {
        let compiled = self.compiled.as_ref().map_err(Clone::clone)?;
        let each = self.reach_each_field(request)?;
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

struct Reached {
    allowed: bool,
    forbids: Vec<String>,
}

fn permitted(
    compiled: &Compiled,
    parts: (cedar::EntityUID, cedar::EntityUID, cedar::EntityUID),
    context: cedar::Context,
    entities: &Entities,
) -> Result<bool, Undecided> {
    Ok(reached(compiled, parts, context, entities)?.allowed)
}

fn reached(
    compiled: &Compiled,
    (principal, action, resource): (cedar::EntityUID, cedar::EntityUID, cedar::EntityUID),
    context: cedar::Context,
    entities: &Entities,
) -> Result<Reached, Undecided> {
    let known = |uid| cedar::EntityUIDEntry::known(uid, None);
    let request = cedar::Request::new_unchecked(known(principal), known(action), known(resource), Some(context));
    let authorizer = Authorizer::new();
    let response = authorizer.is_authorized(request.clone(), &compiled.set, entities);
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
            let core = authorizer.is_authorized_core(request, &compiled.set, entities);
            let holds_a_permit = core
                .definitely_satisfied()
                .any(|statement| statement.effect() == cedar::Effect::Permit);
            let by_name: BTreeSet<String> = core
                .must_be_determining()
                .map(|statement| statement.id().to_string())
                .collect();
            let named = |statement: &String| holds_a_permit || !compiled.reads_the_record.contains(statement);
            Reached {
                allowed: false,
                forbids: by_name.into_iter().filter(named).collect(),
            }
        }
    })
}

impl PolicyDoor for CedarDoor {
    fn decide(&self, request: &PolicyRequest) -> PolicyAnswer {
        match self.decide_move(request) {
            Ok(true) => PolicyAnswer::Permit,
            Ok(false) => PolicyAnswer::Refuse,
            Err(undecided) => PolicyAnswer::EngineError { why: undecided.why() },
        }
    }

    fn authorize(&self, request: &PolicyRequest, position: u64) -> Result<Authorized<WriteRecord>, NotAuthorized> {
        if self.of_nothing.is_none() {
            return Err(NotAuthorized::Undecided {
                why: "what is asked of a record that isn't there writes nothing".to_owned(),
            });
        }
        if request.action.0.as_str() == KERNEL_COMMIT_ACTION {
            if !self.converted.contains(&request.resource.record) {
                return Err(NotAuthorized::Refused);
            }
            return Ok(Authorized::mint(
                request.resource.record.clone(),
                request.resource.id.clone(),
                position,
            ));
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
        let (Ok(compiled), Ok(reached)) = (&self.compiled, self.reach_move(request)) else {
            return DecidedBy::Undecided;
        };
        compiled.decided_by(&reached)
    }

    fn read_decided_by(&self, request: &ReadRequest) -> DecidedBy {
        self.read_decision(request).unwrap_or(DecidedBy::Undecided)
    }

    fn readable(&self, request: &ReadRequest) -> ReadAnswer {
        match self.fields_readable(request) {
            Ok(fields) => ReadAnswer::Fields(fields),
            Err(undecided) => ReadAnswer::EngineError { why: undecided.why() },
        }
    }

    fn part_readable(&self, request: &PartRequest) -> PolicyAnswer {
        match self.part_permitted(request) {
            Ok(true) => PolicyAnswer::Permit,
            Ok(false) => PolicyAnswer::Refuse,
            Err(undecided) => PolicyAnswer::EngineError { why: undecided.why() },
        }
    }

    fn change_permitted(&self, request: &ChangeRequest) -> PolicyAnswer {
        match self.change_allowed(request) {
            Ok(true) => PolicyAnswer::Permit,
            Ok(false) => PolicyAnswer::Refuse,
            Err(undecided) => PolicyAnswer::EngineError { why: undecided.why() },
        }
    }

    fn of_nothing(&self) -> DoorOfNothing<'_> {
        DoorOfNothing::new(match &self.of_nothing {
            Some(door) => door.as_ref(),
            None => self,
        })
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
