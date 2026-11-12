//! Evaluates the IR's typed policy with Cedar (S-POLICY-02, S-AUTH-11).
//!
//! [`machine_for`] is what a host calls to make an app's actor machine: the one step under this app's
//! policy, its grants and its budget. The kernel builds each request (S-AUTH-05), and [`CedarDoor`] answers
//! it. An engine error or an exhausted budget is an answer of its own, never a permit, and Cedar's habit of
//! skipping a policy that errors stops here: any error at all is the answer, whatever else matched.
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

/// Why the app's policy reached no decision. Each is an answer of its own, never a permit, and holds no value of
/// the request, since a caller may hear it (C-03).
#[derive(Clone, Debug)]
enum Undecided {
    /// The door's own types did not read.
    TypesUnread,
    /// A statement did not become Cedar's policy.
    StatementUnbuilt { name: String },
    /// The request is past what may reach the evaluator.
    Limit(LimitReached),
    /// Evaluating it would spend more than the app's budget.
    PastTheBudget { work: Count, budget: Count },
    /// The request could not be put in Cedar's form.
    RequestUnbuilt,
    /// Cedar could not evaluate this statement, and it is never skipped.
    Evaluation(cedar::PolicyID),
}

impl Undecided {
    /// Where it stopped, in words.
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

/// One app's policy as Cedar holds it. Nothing here came from text.
#[derive(Debug)]
struct Compiled {
    types: Types,
    set: cedar::PolicySet,
    weights: Vec<Weight>,
    /// The name of each statement with a condition.
    on_condition: BTreeSet<String>,
    /// The name of each statement whose condition reads the record it is asked of.
    reads_the_record: BTreeSet<String>,
    /// If this is a policy as it is asked of a record that isn't there, the fields each record's type declares, which
    /// are all a read of it can be asked about.
    declared: Option<BTreeMap<Name, Vec<Name>>>,
}

/// Which record a [`Compiled`] policy is asked of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AskedOf {
    /// A record that is there, or what a move would make.
    ARecord,
    /// A record that isn't there. A statement that reads one holds nothing, and stays out. One with a part that has no
    /// form stays in, since that is an error whatever it reads and it is never dropped.
    Nothing,
}

impl Compiled {
    /// Each statement of the bundle, and under them the library's built-in statements (S-POLICY-09), under the name what
    /// it says gives it in this scope, so two that say the same thing are one to Cedar (S-POLICY-01). Each still weighs
    /// what it would, so a bundle's repeats spend its budget and can't carry a request past the ceiling.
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

    /// What Cedar's decision comes to: a forbid if one made it, named as the first by its name, so that which one
    /// never turns on the order Cedar's own sets give them.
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

    /// What evaluating this action on this many values may spend. One for each value and each statement, and
    /// each node of a condition this action reaches may compare every value.
    fn work(&self, action: &cedar::EntityUID, values: u64) -> u64 {
        let on_this = self.weights.iter().filter(|weight| weight.covers.contains(action));
        let nodes = on_this.fold(0_u64, |total, weight| total.saturating_add(weight.nodes));
        let statements = u64::try_from(self.weights.len()).unwrap_or(u64::MAX);
        values
            .saturating_mul(nodes.saturating_add(1))
            .saturating_add(statements)
    }
}

/// The fields each record's type declares, its stamps among them, as a read statement covers them.
fn declared_fields(app: &App) -> BTreeMap<Name, Vec<Name>> {
    let stamps: Vec<Name> = Stamp::BOTH.iter().map(|stamp| stamp.name()).collect();
    let of_each = app.records.iter().map(|record| {
        let declared = record.fields.iter().map(|field| field.name.clone());
        let fields: Vec<Name> = declared.chain(stamps.iter().cloned()).collect();
        (record.name.clone(), fields)
    });
    of_each.collect()
}

/// One app's typed policy, and the work one evaluation of it may spend: at the least one for each value in
/// the request, and never past the ceiling, `temper_ir::limits::POLICY_WORK`.
#[derive(Debug)]
pub struct CedarDoor {
    compiled: Result<Compiled, Undecided>,
    budget: Count,
    /// The records this version's converters map, which is what lets a conversion move write them (S-AUTH-04).
    converted: Vec<Name>,
    /// This policy as it is asked of a record that isn't there. It is itself none only in the door that is that.
    of_nothing: Option<Box<Self>>,
}

/// What a request holds that Cedar reads.
struct Asked<'a> {
    principal: &'a RequestPrincipal,
    acting_for: &'a ActingFor,
    cause: Cause,
    now: &'a Time,
    resource: Option<&'a RequestResource>,
    input: Option<&'a BTreeMap<Name, Value>>,
}

impl Asked<'_> {
    /// How many values this request holds, stopping at the first limit it passes, so what passes one never reaches
    /// the evaluator and walking it costs no more than the limit.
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

    /// The request's principal, what is beside it, and what Cedar knows of it: only what it is in. Record data and
    /// the person it acts for sit in the context, so no two of them can meet.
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
            (None, CallerKind::Person | CallerKind::App | CallerKind::Platform | CallerKind::Anonymous) => {}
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

    /// The request's context. What a condition reads is here and not on the entities, which Cedar builds only from
    /// what decides in hash order.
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
        // A read of a part of the app is about no record, and a statement that read one would error.
        if let Some(resource) = self.resource {
            let fields = attributes(types, resource.fields.iter(), &levels);
            pairs.push((RESOURCE, record_of(fields)?));
        }
        // A time Cedar can't hold stays out, as any value does.
        if let Some(now) = value_of(types, &Value::Time(self.now.clone()), levels.child()) {
            pairs.push((NOW, now));
        }
        let record = record_of(pairs)?;
        cedar::Context::from_expr(record.as_borrowed(), Extensions::none()).ok()
    }
}

/// The person a principal is, or acts for, or the value that says there is none.
fn person_of(types: &Types, principal: &RequestPrincipal, acting_for: &ActingFor) -> cedar::EntityUID {
    match (principal.kind, acting_for) {
        (CallerKind::Person, _) => types.user(&principal.id),
        (
            CallerKind::AgentForPerson | CallerKind::App | CallerKind::Platform | CallerKind::Anonymous,
            ActingFor::Person(person),
        ) => types.user(person),
        (
            CallerKind::AgentForPerson | CallerKind::App | CallerKind::Platform | CallerKind::Anonymous,
            ActingFor::NoPerson,
        ) => types.no_person(),
    }
}

/// Counts a value and all it holds, within both of a policy request's limits.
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

    /// The door of an app a host serves: its statements are named as this tenant's and this app's.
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

    /// Would this much work stay inside the app's budget, and under the ceiling?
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
            principal: &request.principal,
            acting_for: &request.acting_for,
            cause: request.cause,
            now: &request.now,
            resource: Some(&request.resource),
            input: Some(&request.input),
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
        let asked = Asked {
            principal: &request.principal,
            acting_for: &request.acting_for,
            cause: request.cause,
            now: &request.now,
            resource: None,
            input: None,
        };
        let values = asked.values()?;
        let action = compiled.types.read_of_part(request.part);
        self.afford(compiled.work(&action, values))?;
        let (principal, context, entities) = asked.parts(&compiled.types).ok_or(Undecided::RequestUnbuilt)?;
        let resource = compiled.types.part(request.part);
        permitted(compiled, (principal, action, resource), context, &entities)
    }

    fn change_allowed(&self, request: &ChangeRequest) -> Result<bool, Undecided> {
        let compiled = self.compiled.as_ref().map_err(Clone::clone)?;
        let asked = Asked {
            principal: &request.principal,
            acting_for: &request.acting_for,
            cause: request.cause,
            now: &request.now,
            resource: None,
            input: None,
        };
        let values = asked.values()?;
        let action = compiled.types.change_of_app(request.change);
        self.afford(compiled.work(&action, values))?;
        let (principal, context, entities) = asked.parts(&compiled.types).ok_or(Undecided::RequestUnbuilt)?;
        let resource = compiled.types.the_app();
        let reached = reached(compiled, (principal, action, resource), context, &entities)?;
        // The library's built-in for a person's own per-user key (S-POLICY-09) sits under the app's statements: it lets the
        // write through where none of them decided it, and a forbid of the app's still stops it.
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

    /// What Cedar decides of each field of a record this read is of.
    fn reach_each_field(&self, request: &ReadRequest) -> Result<Vec<(Name, Reached)>, Undecided> {
        let compiled = self.compiled.as_ref().map_err(Clone::clone)?;
        let asked = Asked {
            principal: &request.principal,
            acting_for: &request.acting_for,
            cause: request.cause,
            now: &request.now,
            resource: Some(&request.resource),
            input: None,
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

    /// What decided a read, of the record as a whole.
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

/// What Cedar decided, when it reached a decision, with the forbids that made it, by name.
struct Reached {
    allowed: bool,
    forbids: Vec<String>,
}

/// Cedar's decision, when it reached one with nothing going wrong. Cedar skips a policy that errors and decides
/// from the rest, so any error here ends it, even when a permit matched. The answer names the statement and no
/// value, since a value is what Cedar's own message may hold (C-03).
fn permitted(
    compiled: &Compiled,
    parts: (cedar::EntityUID, cedar::EntityUID, cedar::EntityUID),
    context: cedar::Context,
    entities: &Entities,
) -> Result<bool, Undecided> {
    Ok(reached(compiled, parts, context, entities)?.allowed)
}

/// The same, with the statements that decided it. A deny that names none is one no statement permits. A forbid that
/// reads the record says what the record holds, so it is named only to a caller a permit here lets through but for it,
/// and to anyone else it decided nothing they hadn't heard (Sesh, decision 99).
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
    // Cedar's own API reads these errors as unordered, so the statement named is the least by name of those that failed,
    // and which one never turns on the order a bundle lists them in or Cedar walks them in.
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
        // Which statements decided it, as what that answer is made from says: its own set of them reads in hash order.
        Decision::Deny => {
            let core = authorizer.is_authorized_core(request, &compiled.set, entities);
            // Read through Cedar's own iterator, so no hash map is walked here and no order of one is relied on.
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

    /// The one place an [`Authorized`] value is made: when Cedar has permitted the write it names. A policy that has left
    /// out what reads a record lets nothing be written.
    fn authorize(&self, request: &PolicyRequest, position: u64) -> Result<Authorized<WriteRecord>, NotAuthorized> {
        if self.of_nothing.is_none() {
            return Err(NotAuthorized::Undecided {
                why: "what is asked of a record that isn't there writes nothing".to_owned(),
            });
        }
        // A conversion takes its value from the version whose converter it applies, and no statement says anything of it
        // (S-AUTH-04). Only the kernel asks under this action, which the loader lets no app declare.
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

/// What a host hands every machine it starts: Cedar, over the policy of the bundle that machine serves, and at most
/// the ceiling of work an evaluation may spend until an app has a budget of its own.
#[derive(Debug, Default)]
pub struct CedarDoors;

impl MakesDoors for CedarDoors {
    type Door = CedarDoor;
    fn door_of(&self, app: &App, serving_in: &ScopeHandle<AppScope>) -> CedarDoor {
        CedarDoor::serving(app, POLICY_WORK.value(), serving_in)
    }
}

/// The actor machine of an app: every move it runs goes through this app's policy, under these grants, and
/// each evaluation spends this much of the app's budget at most. It names no deployed bundle and no control
/// position, since this takes none: a host that has them makes the machine with `MoveMachine::new` and
/// [`CedarDoor::new`].
pub fn machine_for(app: App, authority: Authority, budget: Count) -> MoveMachine {
    let door = CedarDoor::new(&app, budget);
    let serving = Serving {
        bundle: String::new(),
        control_position: 0,
    };
    MoveMachine::new(TransitionTable::new(app), serving).under_policy(Box::new(door), authority)
}
