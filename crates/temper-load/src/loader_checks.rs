use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use temper_ir::errors::LimitReached;
use temper_ir::kinds::action::{Action, Effect, FollowOn, GrantChange, OutcomePaths, Sources, Target, import_times};
use temper_ir::kinds::converter::Converter;
use temper_ir::kinds::expr::{BinaryOp, Expr, MatchArm, UnaryOp};
use temper_ir::kinds::integration::{
    Destination, Endpoint, Integration, PLATFORM_HOOKS, PLATFORM_TYPES, RESERVED_ROUTE_PREFIXES, Reach, Route, WireHint,
};
use temper_ir::kinds::message::AppMessage;
use temper_ir::kinds::module::{ModuleContract, ModuleForm};
use temper_ir::kinds::policy::{Decision, Grantable, ReadFields, Statement, What, Who};
use temper_ir::kinds::principal::Cause;
use temper_ir::kinds::record::{Field, KERNEL_COMMIT_ACTION, OUTSIDE_CHANGE_RECORD, Record, STAMP_NAMES};
use temper_ir::kinds::rule::{Rule, RuleForm};
use temper_ir::kinds::timer::{Timer, TimerWhen};
use temper_ir::kinds::{App, BundleLimit, KINDS, Kind};
use temper_ir::limits::{BLOB_SIZE_CEILING, Bytes, DepthLeft, Milliseconds, RECURSION};
use temper_ir::schema::{InputSchema, InputSource, ServerSource};
use temper_ir::sorted::SortedMap;
use temper_ir::values::{Name, Type};
use temper_step::interpret::cedar_form::without_form;
use temper_step::interpret::reads_and_writes::is_own_child_id;
use temper_step::interpret::reads_and_writes::{follow_on_exprs, is_lookup, is_parent_of, is_the_parent_id};
use temper_step::interpret::{connective_parts, on_record};

use crate::expr_walk::{aggregate_form, counts_records, subexpressions};

pub mod raising;

pub mod sheet_reads;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ceilings {
    pub destination_deadline: Milliseconds,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoaderRefusal {
    pub kind: Kind,
    pub within: Name,
    pub problem: Problem,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    Repeated(Name),
    Undeclared(Name),
    FieldTakesStampName(Name),
    FieldTakesKernelName(Name),
    RecordTakesKernelName(Name),
    NamesPlatform(Name),
    ClaimsReservedRoute(Name),
    StatusNotPayloadFree(Name),
    PersonalOwnerNotAUser(Name),
    PersonalFieldCannotBeErased(Name),
    TextFormOnNoNumber(Name),
    ConditionOnAppPart,
    /// A policy statement's condition reads this key of its move's input, which the request gives. No author can write
    /// one in Quint yet, so admission refuses it and no node decides on one (S-AUTH-05).
    PolicyReadsInput(Name),
    ElementOwnersNotListsOfUsers(Name),
    NothingDestroysItsKey(Name),
    EmptyAlternateId(Name),
    OwnershipCycle(Name),
    InitialNotOfItsType(Name),
    SizeBudgetOnNonBlob(Name),
    /// A blob field's size budget above `BLOB_SIZE_CEILING`, the most an object store takes in one PUT (S-READ-08,
    /// C-04): no upload could ever be stored at it.
    SizeBudgetPastOnePut(Name),
    NoSourceStatus,
    CallerKeyHoldsServerValue(Name),
    CallerKeyNamesServerField(Name),
    ServerSourceNotOfItsType(Name),
    NoSentence,
    OutsideItsActor(Name),
    NextStateOutsideAStepRule(Name),
    NoRecordHere,
    ContextOutsideAMove,
    OwnIdOutsideAMakesId,
    /// A child's parent's id anywhere but the key of a lookup of its parent's table or an intent's target, in a move of
    /// the child's type (decision 204 (c)).
    ParentIdOutsideALookup,
    MakesItselfUnderItsOwnId(Name),
    MadeIdNotOwnOrMinted(Name),
    SenderOutsideAMessage,
    AnswersItsSenderAsAnotherType(Name),
    AgentKindReadStops(Name),
    Unbound(Name),
    RuleReadsFormatText,
    CountOutsideTheAggregateForms,
    OpeningWithNoBlankValue(Name),
    /// An import action whose input does not declare this one of its record's times as a Time (S-EVOLVE-05).
    ImportWithoutTime(Name),
    /// A second import action of this record type, which has one already (S-EVOLVE-05).
    TwoImportActions(Name),
    FollowOnGivesServerKey(Name),
    FollowOnLeavesKeyOut(Name),
    ServerFieldFromCaller(Name),
    FieldLeftUnset(Name),
    /// A spawn of a type with no parent, or under an id that is not `child_id(v.id, part)` of the record whose child type
    /// it is (S-COMMIT-04).
    SpawnsNonChild(Name),
    OutlineOutsideLiveness,
    NoDeadline,
    DeadlineOverCeiling,
    KeepsKeysItDoesNotHonour,
    HostNotFixed,
    PathPrefixNotFixed,
    RoutePathNotPlain,
    TwoRoutesOnOnePath(Name),
    /// A route lists no move, so every delivery it took would move nothing.
    RouteMovesNothing,
    /// This move of a route can never run: an earlier move's conditions are all among its own, so whatever lets this
    /// one through takes the earlier one first.
    RouteMoveNeverRuns(Name),
    /// An inbound route names no verifying middleware (S-DOOR-05, decision 224).
    RouteWithoutMiddleware,
    /// A destination's or route's middleware names no signing or verifying module.
    NotMiddleware(Name),
    /// A move calls a signing or verifying module, which only its integration runs (S-DOOR-10, S-DOOR-05).
    CallsMiddleware(Name),
    /// A destination names keys or parameters but no middleware, which alone would be handed them (S-DOOR-10).
    KeysWithoutMiddleware,
    /// A middleware module's input or answer is not the one its form fixes.
    MiddlewareTypes,
    /// A route's input names a key the action takes from the kernel, not its caller.
    RouteSetsAServerKey(Name),
    WrongIntegrationKind(Name),
    PersonalValueToUndeclaredDestination {
        action: Name,
        field: Name,
    },
    StreamedInCallingContract(Name),
    SpecWritesKernelValue,
    ActionOfAnotherRecord(Name),
    /// A statement whose condition holds this part, which Cedar has no form for: the authorizer would answer every request
    /// that reaches the statement with an engine error, those another permit lets through among them (S-POLICY-02).
    NoCedarForm {
        decision: Decision,
        who: Who,
        what: What,
        part: &'static str,
    },
    MakesNoRootRecord(Name),
    MakesByNoInitialAction(Name),
    StatusesBeforeNoFollowOn,
    StatusesNotOneSet,
    HoldsBeforeNoMessage,
    StatusTimerOnAChild(Name),
    FiresFromAnotherStatus(Name),
    ArmsATimerOnAStatus(Name),
    ConvertsATimedStatus(Name),
    Limit(LimitReached),
}

impl Problem {
    pub const fn suggestion(&self) -> Option<&'static str> {
        if matches!(self, Problem::CountOutsideTheAggregateForms) {
            return Some("keep a count by message, or read it from an index");
        }
        if matches!(self, Problem::NoCedarForm { .. }) {
            return Some("use fields, comparisons, and, or, not, if and contains; keep counts and lookups in a field");
        }
        if matches!(self, Problem::PolicyReadsInput(_)) {
            return Some("check the input in the move's guard, or read the record, the caller or the cause");
        }
        None
    }
}

impl LoaderRefusal {
    /// Plain-language explanation for common loader-check refusals, before the raw reason.
    pub fn plain_words(&self) -> Option<String> {
        if let Problem::CallerKeyHoldsServerValue(key) = &self.problem {
            return Some(format!(
                "move `{}` takes caller input `{}` with a server-only type (`Blob` or `Principal`); mark it with `KeyStoredBytes` or `KeyFromPrincipal` in `marks`, or read `c.principal` from `Ctx`",
                self.within.as_str(),
                key.as_str()
            ));
        }
        if let Problem::CallerKeyNamesServerField(key) = &self.problem {
            return Some(format!(
                "move `{}` takes caller input `{}` matching a `ServerDerived` field; mark it as server-provided in `marks` or rename the input key",
                self.within.as_str(),
                key.as_str()
            ));
        }
        None
    }
}

pub fn check_app(app: &App, ceilings: &Ceilings) -> Result<(), LoaderRefusal> {
    for kind in KINDS {
        check_kind(app, kind, ceilings)?;
    }
    Ok(())
}

fn check_kind(app: &App, kind: Kind, ceilings: &Ceilings) -> Result<(), LoaderRefusal> {
    match kind {
        Kind::Record => check_records(app),
        Kind::Action => check_actions(app),
        Kind::Rule => check_rules(app),
        Kind::Timer => check_timers(app),
        Kind::Message => check_messages(app),
        Kind::Integration => check_integrations(app, ceilings),
        Kind::ModuleContract => check_module_contracts(app),
        Kind::Converter => check_converters(app),
        Kind::Policy => check_policy(app),
        Kind::PrincipalAndCause => {
            check_no_platform_name(app)?;
            check_no_kernel_value_in_spec(app)
        }
    }
}

fn refuse<T>(kind: Kind, within: &Name, problem: Problem) -> Result<T, LoaderRefusal> {
    Err(LoaderRefusal {
        kind,
        within: within.clone(),
        problem,
    })
}

fn refuse_if((kind, within): (Kind, &Name), when: bool, problem: Problem) -> Result<(), LoaderRefusal> {
    if when { refuse(kind, within, problem) } else { Ok(()) }
}

fn no_repeats<'a>(kind: Kind, names: impl Iterator<Item = &'a Name>) -> Result<(), LoaderRefusal> {
    let mut seen = BTreeSet::new();
    for name in names {
        if !seen.insert(name) {
            return refuse(kind, name, Problem::Repeated(name.clone()));
        }
    }
    Ok(())
}

fn action_of<'a>(
    app: &'a App,
    kind: Kind,
    within: &Name,
    record: &Name,
    name: &Name,
) -> Result<&'a Action, LoaderRefusal> {
    if let Some(declared) = app.action(record, name) {
        return Ok(declared);
    }
    let elsewhere = app.actions.iter().any(|one| one.name == *name);
    refuse(
        kind,
        within,
        if elsewhere {
            Problem::ActionOfAnotherRecord(name.clone())
        } else {
            Problem::Undeclared(name.clone())
        },
    )
}

fn action_in_actor<'a>(
    app: &'a App,
    kind: Kind,
    within: &Name,
    (from, record): (&Name, &Name),
    name: &Name,
) -> Result<&'a Action, LoaderRefusal> {
    if let Some(declared) = app.action(record, name) {
        return Ok(declared);
    }
    let named = || app.actions.iter().filter(|one| one.name == *name);
    let problem = if named().next().is_none() {
        Problem::Undeclared(name.clone())
    } else if named().all(|one| !app.same_group(from, &one.record)) {
        Problem::OutsideItsActor(name.clone())
    } else {
        Problem::ActionOfAnotherRecord(name.clone())
    };
    refuse(kind, within, problem)
}

fn must_declare(found: bool, kind: Kind, within: &Name, name: &Name) -> Result<(), LoaderRefusal> {
    refuse_if((kind, within), !found, Problem::Undeclared(name.clone()))
}

fn must_have_sentence(blank: bool, kind: Kind, within: &Name) -> Result<(), LoaderRefusal> {
    refuse_if((kind, within), blank, Problem::NoSentence)
}

fn check_type(app: &App, ty: &Type, kind: Kind, within: &Name) -> Result<(), LoaderRefusal> {
    for part in ty.with_every_part() {
        if let Type::Id(record) = part {
            must_declare(app.record(record).is_some(), kind, within, record)?;
        }
        if let Type::ForeignId(alias) = part {
            must_declare(app.import(alias).is_some(), kind, within, alias)?;
        }
    }
    Ok(())
}

#[derive(Clone, Copy)]
enum Tables<'a> {
    None,
    GroupOf(&'a Name),
    Any,
}

#[derive(Clone, Copy)]
struct Site<'a> {
    app: &'a App,
    kind: Kind,
    within: &'a Name,
    this: Option<&'a Name>,
    tables: Tables<'a>,
    next_tables: bool,
    input: Option<&'a InputSchema>,
    context: bool,
    own_id: bool,
    sender: bool,
    format_text: Option<&'a FormatText<'a>>,
    reads_old_version: bool,
    /// The parent type of the child whose move this is, whose record its parent's id names (decision 204 (c)).
    parent: Option<&'a Name>,
}

impl<'a> Site<'a> {
    fn new(app: &'a App, kind: Kind, within: &'a Name) -> Self {
        Self {
            app,
            kind,
            within,
            this: None,
            tables: Tables::None,
            next_tables: false,
            input: None,
            context: false,
            own_id: false,
            sender: false,
            format_text: None,
            reads_old_version: false,
            parent: None,
        }
    }

    fn refuse<T>(&self, problem: Problem) -> Result<T, LoaderRefusal> {
        refuse(self.kind, self.within, problem)
    }

    fn tables_reach(&self, record: &Name) -> bool {
        match self.tables {
            Tables::None => false,
            Tables::GroupOf(root) => self.app.same_group(root, record),
            Tables::Any => true,
        }
    }

    fn check_table(&self, record: &Name) -> Result<(), LoaderRefusal> {
        must_declare(self.app.record(record).is_some(), self.kind, self.within, record)?;
        if self.tables_reach(record) {
            Ok(())
        } else {
            self.refuse(Problem::OutsideItsActor(record.clone()))
        }
    }

    fn check_field(&self, record: &Name, field: &Name) -> Result<(), LoaderRefusal> {
        let declared = self.app.record(record);
        must_declare(declared.is_some(), self.kind, self.within, record)?;
        if self.this != Some(record) && !self.tables_reach(record) {
            return self.refuse(Problem::OutsideItsActor(record.clone()));
        }
        if !self.reads_old_version {
            let has_field = declared.is_some_and(|found| found.field(field).is_some());
            must_declare(has_field, self.kind, self.within, field)?;
        }
        if let Some(format_text) = self.format_text
            && format_text.fields.contains(&(record, field))
        {
            return self.refuse(Problem::RuleReadsFormatText);
        }
        Ok(())
    }

    fn check(&self, expr: &Expr) -> Result<(), LoaderRefusal> {
        walk(expr, self, &mut Vec::new(), DepthLeft::of(RECURSION))
    }

    fn parent_table(&self, table: &Expr) -> bool {
        matches!(table, Expr::Table(record) if self.parent == Some(record))
    }

    fn parent_target(&self, follow_on: &FollowOn) -> bool {
        matches!(follow_on, FollowOn::Intent { on: Target::Child { record, .. }, .. } if self.parent == Some(record))
    }

    fn check_with_bound(&self, expr: &Expr, bound: &Name) -> Result<(), LoaderRefusal> {
        walk(expr, self, &mut alloc::vec![bound], DepthLeft::of(RECURSION))
    }
}

/// The table a lookup reads and its key: `table.get(key)` or `table.keys().contains(key)`.
fn lookup_of(expr: &Expr) -> Option<(&Expr, &Expr)> {
    if let Expr::Binary(BinaryOp::Get, table, key) = expr {
        return Some((table, key));
    }
    if let Expr::Binary(BinaryOp::Contains, keys, key) = expr
        && let Expr::Unary(UnaryOp::Keys, table) = keys.as_ref()
    {
        return Some((table, key));
    }
    None
}

/// The parts of a key made of `parent_of` steps, at least one, from an id bound in scope and then `child_id` steps
/// down: the parts the steps down add, which are read as any other value.
fn climbed_from_a_bound<'e>(key: &'e Expr, scope: &[&Name]) -> Option<Vec<&'e Expr>> {
    let (mut key, mut parts) = (key, Vec::new());
    while let Expr::Binary(BinaryOp::ChildId, parent, part) = key {
        parts.push(part.as_ref());
        key = parent;
    }
    let mut climbed = false;
    while let Expr::Unary(op, child) = key
        && is_parent_of(*op)
    {
        key = child;
        climbed = true;
    }
    (climbed && matches!(key, Expr::Bound(name) if scope.contains(&name))).then_some(parts)
}

fn walk<'e>(expr: &'e Expr, site: &Site<'_>, scope: &mut Vec<&'e Name>, depth: DepthLeft) -> Result<(), LoaderRefusal> {
    let below = match depth.deeper() {
        Ok(below) => below,
        Err(reached) => return site.refuse(Problem::Limit(reached)),
    };
    // An ancestor's id climbed to from an id bound here only as the key of a lookup, so no field, answer or comparison
    // reads it either (decision 204 (c)); its table is checked as any other.
    if let Some((table, key)) = lookup_of(expr)
        && let Some(parts) = climbed_from_a_bound(key, scope)
    {
        walk(table, site, scope, below.child())?;
        for part in parts {
            walk(part, site, scope, below.child())?;
        }
        return Ok(());
    }
    match expr {
        // A child's parent's id only as the key of a lookup of its parent's table, which is in its group (decision 204 (c)).
        Expr::Binary(op, of, key) if is_lookup(*op) && is_the_parent_id(key) && site.parent_table(of) => return Ok(()),
        Expr::Unary(op, _) if is_parent_of(*op) => return site.refuse(Problem::ParentIdOutsideALookup),
        Expr::Bound(name) => {
            if !scope.contains(&name) {
                return site.refuse(Problem::Unbound(name.clone()));
            }
        }
        Expr::This => {
            if site.this.is_none() {
                return site.refuse(Problem::NoRecordHere);
            }
        }
        Expr::OwnId => {
            if !site.own_id {
                return site.refuse(Problem::OwnIdOutsideAMakesId);
            }
        }
        Expr::Sender => {
            if !site.sender {
                return site.refuse(Problem::SenderOutsideAMessage);
            }
        }
        Expr::Table(record) => site.check_table(record)?,
        Expr::NextTable(record) => {
            if !site.next_tables {
                return site.refuse(Problem::NextStateOutsideAStepRule(record.clone()));
            }
            site.check_table(record)?;
        }
        Expr::Input(key) => {
            let declared = site.input.and_then(|schema| schema.key(key));
            must_declare(declared.is_some(), site.kind, site.within, key)?;
            if site.kind == Kind::Policy && declared.is_some_and(|key| the_request_gives(&key.source)) {
                return site.refuse(Problem::PolicyReadsInput(key.clone()));
            }
        }
        Expr::Context(_) | Expr::CausedBy(_) | Expr::CallerIs(_) | Expr::AgentKindIs(_) => {
            if !site.context {
                return site.refuse(Problem::ContextOutsideAMove);
            }
        }
        Expr::Field { record, field, .. } => site.check_field(record, field)?,
        Expr::Format { .. } | Expr::Digest(_) | Expr::Calendar { .. } => {
            if site.format_text.is_some() {
                return site.refuse(Problem::RuleReadsFormatText);
            }
        }
        Expr::CronNext { timer, .. } => {
            must_declare(site.app.timer(timer).is_some(), site.kind, site.within, timer)?;
        }
        Expr::Bind { over, bound, body, .. } => {
            walk(over, site, scope, below.child())?;
            scope.push(bound);
            let body_result = walk(body, site, scope, below.child());
            scope.pop();
            return body_result;
        }
        Expr::Fold {
            over,
            start,
            total,
            bound,
            body,
        } => {
            walk(over, site, scope, below.child())?;
            walk(start, site, scope, below.child())?;
            scope.push(total);
            scope.push(bound);
            let body_result = walk(body, site, scope, below.child());
            scope.pop();
            scope.pop();
            return body_result;
        }
        Expr::Match { on, arms } => {
            walk(on, site, scope, below.child())?;
            for arm in arms {
                let holds_a_value = arm.bound.is_some();
                scope.extend(arm.bound.iter());
                let arm_result = walk(&arm.body, site, scope, below.child());
                if holds_a_value {
                    scope.pop();
                }
                arm_result?;
            }
            return Ok(());
        }
        Expr::Literal(_)
        | Expr::Stamp { .. }
        | Expr::Unary(..)
        | Expr::Binary(..)
        | Expr::Many(..)
        | Expr::If { .. }
        | Expr::MakeRecord(_)
        | Expr::With { .. }
        | Expr::MakeMap(_)
        | Expr::Put { .. }
        | Expr::Variant { .. } => {}
    }
    for part in expr.parts() {
        walk(part, site, scope, below.child())?;
    }
    Ok(())
}

/// Whether a key's value is the request's: its body's, or worked out from the bytes it uploads. The kernel fills the
/// rest.
const fn the_request_gives(source: &InputSource) -> bool {
    match source {
        InputSource::Caller | InputSource::Server(ServerSource::StoredBytes) => true,
        InputSource::Server(
            ServerSource::Principal | ServerSource::ActingFor | ServerSource::CommitTime | ServerSource::Spec(_),
        ) => false,
    }
}

fn every_expression(app: &App) -> Vec<(&Name, &Expr)> {
    let mut found: Vec<(&Name, &Expr)> = Vec::new();
    for action in &app.actions {
        let mut held: Vec<&Expr> = action.guard.iter().map(|require| &require.condition).collect();
        for effect in &action.effects {
            match effect {
                Effect::Set { on, value, .. } => {
                    held.push(value);
                    held.extend(target_id(on));
                }
                Effect::Spawn { id, fields, .. } => {
                    held.push(id);
                    held.extend(fields.values());
                }
            }
        }
        for follow_on in &action.follow_ons {
            held.extend(follow_on_exprs(follow_on));
        }
        found.extend(held.into_iter().map(|expr| (&action.name, expr)));
    }
    for rule in &app.rules {
        found.extend(rule_expressions(rule).into_iter().map(|expr| (&rule.name, expr)));
    }
    for timer in &app.timers {
        match &timer.when {
            TimerWhen::Wait { after } | TimerWhen::WhileIn { after, .. } => found.push((&timer.name, after)),
            TimerWhen::Cron { .. } => {}
        }
    }
    for contract in &app.module_contracts {
        found.extend(
            contract
                .constraints
                .iter()
                .map(|constraint| (&contract.name, &constraint.holds)),
        );
    }
    for converter in &app.converters {
        found.extend(converter.fields.values().map(|value| (&converter.record, value)));
    }
    for statement in &app.policy.statements {
        let Some(record) = statement_record(statement) else {
            continue;
        };
        found.extend(statement.condition.iter().map(|condition| (record, condition)));
    }
    found
}

fn statement_record(statement: &Statement) -> Option<&Name> {
    match &statement.what {
        What::Moves { record, .. } | What::Reads { record, .. } => Some(&record.0),
        What::ReadsOfApp(_) | What::ChangesOfApp(_) => None,
    }
}

fn target_id(on: &Target) -> Option<&Expr> {
    match on {
        Target::This => None,
        Target::Child { id, .. } => Some(id),
    }
}

fn rule_expressions(rule: &Rule) -> Vec<&Expr> {
    let mut found: Vec<&Expr> = Vec::new();
    match &rule.form {
        RuleForm::SingleRecord { holds, .. } | RuleForm::CrossRecord { holds } | RuleForm::Step { holds, .. } => {
            found.push(holds);
        }
        RuleForm::Liveness { when, leads_to } | RuleForm::RecordLiveness { when, leads_to, .. } => {
            found.push(when);
            found.push(leads_to);
        }
        RuleForm::Policy { .. } => {}
    }
    found.extend(rule.helper_facts.iter().map(|fact| &fact.holds));
    found.extend(rule.proof_steps.iter().map(|step| &step.claim));
    found.extend(rule.leads_to_outline.iter());
    found
}

#[derive(Default)]
struct FormatText<'a> {
    fields: BTreeSet<(&'a Name, &'a Name)>,
    inputs: BTreeSet<(&'a Name, &'a Name, &'a Name)>,
}

impl<'a> FormatText<'a> {
    fn of(app: &'a App) -> Self {
        let mut found = Self::default();
        loop {
            let before = found.fields.len().saturating_add(found.inputs.len());
            for action in &app.actions {
                found.follow(app, action);
            }
            for converter in &app.converters {
                found.follow_converter(converter);
            }
            if found.fields.len().saturating_add(found.inputs.len()) == before {
                return found;
            }
        }
    }

    fn follow(&mut self, app: &'a App, action: &'a Action) {
        for effect in &action.effects {
            match effect {
                Effect::Set { on, field, value } => {
                    if self.holds_text(Some((&action.record, &action.name)), value) {
                        self.fields.insert((on_record(action, on), field));
                    }
                }
                Effect::Spawn { record, fields, .. } => {
                    for (field, value) in fields {
                        if self.holds_text(Some((&action.record, &action.name)), value) {
                            self.fields.insert((record, field));
                        }
                    }
                }
            }
        }
        for follow_on in &action.follow_ons {
            let reached = match follow_on {
                FollowOn::Intent {
                    action: target,
                    on,
                    input,
                } => Some(((on_record(action, on), target), input)),
                FollowOn::Message {
                    record, action, input, ..
                }
                | FollowOn::Make {
                    record, action, input, ..
                } => Some(((record, action), input)),
                FollowOn::ArmTimer { timer, input } => {
                    app.timer(timer).map(|timer| ((&timer.record, &timer.fires), input))
                }
                FollowOn::ToOtherApp(_)
                | FollowOn::CancelTimer { .. }
                | FollowOn::OutsideCall { .. }
                | FollowOn::ModuleCall { .. }
                | FollowOn::Grant(_)
                | FollowOn::WhenLeft { .. }
                | FollowOn::WhenHolds { .. } => None,
            };
            let Some(((target_type, target), input)) = reached else {
                continue;
            };
            for (key, value) in input {
                if self.holds_text(Some((&action.record, &action.name)), value) {
                    self.inputs.insert((target_type, target, key));
                }
            }
        }
    }

    fn follow_converter(&mut self, converter: &'a Converter) {
        for (field, value) in &converter.fields {
            if self.holds_text(None, value) {
                self.fields.insert((&converter.record, field));
            }
        }
    }

    fn holds_text(&self, action: Option<(&Name, &Name)>, expr: &Expr) -> bool {
        subexpressions(expr).any(|current| {
            matches!(current, Expr::Format { .. } | Expr::Digest(_) | Expr::Calendar { .. })
                || matches!(current, Expr::Field { record, field, .. } if self.fields.contains(&(record, field)))
                || matches!(current, Expr::Input(key)
                    if action.is_some_and(|(record, name)| self.inputs.contains(&(record, name, key))))
        })
    }
}

fn check_records(app: &App) -> Result<(), LoaderRefusal> {
    let kind = Kind::Record;
    no_repeats(kind, app.records.iter().map(|record| &record.name))?;
    for record in &app.records {
        let at = (kind, &record.name);
        refuse_if(
            at,
            record.name == *OUTSIDE_CHANGE_RECORD || record.name == *KERNEL_COMMIT_ACTION,
            Problem::RecordTakesKernelName(record.name.clone()),
        )?;
        no_repeats(kind, record.fields.iter().map(|field| &field.name))?;
        for field in &record.fields {
            check_field_marks(app, record, field)?;
        }
        check_status(record)?;
        no_repeats(kind, record.superstates.iter().map(|superstate| &superstate.name))?;
        for superstate in &record.superstates {
            for status in &superstate.statuses {
                let declared = record.statuses().is_some_and(|statuses| statuses.contains_key(status));
                must_declare(declared, kind, &record.name, status)?;
            }
        }
        no_repeats(kind, record.alternate_ids.iter().map(|alternate| &alternate.name))?;
        for alternate in &record.alternate_ids {
            refuse_if(
                at,
                alternate.fields.is_empty(),
                Problem::EmptyAlternateId(alternate.name.clone()),
            )?;
            for field in &alternate.fields {
                must_declare(record.field(field).is_some(), kind, &record.name, field)?;
            }
        }
        check_owner(app, record)?;
    }
    for limit in &app.limits {
        if let BundleLimit::BlobSize { record, field, size } = limit {
            check_blob_size(app, record, field, *size)?;
        }
    }
    Ok(())
}

/// The field this names as a value's owner is one of the record's own, and holds a user.
fn owned_by_a_user(record: &Record, owner: &Name, kind: Kind) -> Result<(), LoaderRefusal> {
    let Some(owner_field) = record.field(owner) else {
        return refuse(kind, &record.name, Problem::Undeclared(owner.clone()));
    };
    refuse_if(
        (kind, &record.name),
        owner_field.ty != Type::User,
        Problem::PersonalOwnerNotAUser(owner.clone()),
    )
}

fn check_field_marks(app: &App, record: &Record, field: &Field) -> Result<(), LoaderRefusal> {
    let kind = Kind::Record;
    let at = (kind, &record.name);
    refuse_if(
        at,
        STAMP_NAMES.contains(&field.name.as_str()),
        Problem::FieldTakesStampName(field.name.clone()),
    )?;
    refuse_if(
        at,
        field.name == *KERNEL_COMMIT_ACTION,
        Problem::FieldTakesKernelName(field.name.clone()),
    )?;
    check_type(app, &field.ty, kind, &record.name)?;
    if let Some(owner) = &field.personal_to {
        owned_by_a_user(record, owner, kind)?;
        refuse_if(
            at,
            !field.ty.includes_erased_value(),
            Problem::PersonalFieldCannotBeErased(field.name.clone()),
        )?;
    }
    if let Some(owners) = &field.elements_owned_by {
        let Some(owners_field) = record.field(owners) else {
            return refuse(kind, &record.name, Problem::Undeclared(owners.clone()));
        };
        let both_lists =
            matches!(&field.ty, Type::List(_)) && matches!(&owners_field.ty, Type::List(item) if **item == Type::User);
        refuse_if(at, !both_lists, Problem::ElementOwnersNotListsOfUsers(owners.clone()))?;
    }
    if let Some(third_party) = &field.third_party {
        check_destroyed_by(
            app,
            record,
            field,
            third_party.owner.is_some(),
            &third_party.destroyed_by,
        )?;
        if let Some(owner) = &third_party.owner {
            owned_by_a_user(record, owner, kind)?;
        }
    }
    if let Some(short_lived) = &field.short_lived {
        let expires = short_lived.expires_after.is_some();
        check_destroyed_by(app, record, field, expires, &short_lived.destroyed_by)?;
    }
    if let Some(sentence) = &field.sentence {
        must_have_sentence(sentence.is_blank(), kind, &record.name)?;
    }
    if let Some(initial) = &field.initial {
        let fits = initial.conforms_to(&field.ty, DepthLeft::of(RECURSION));
        match fits {
            Ok(true) => {}
            Ok(false) => return refuse(kind, &record.name, Problem::InitialNotOfItsType(field.name.clone())),
            Err(reached) => return refuse(kind, &record.name, Problem::Limit(reached)),
        }
    }
    Ok(())
}

fn check_destroyed_by(
    app: &App,
    record: &Record,
    field: &Field,
    destroyed_otherwise: bool,
    destroyed_by: &Option<Name>,
) -> Result<(), LoaderRefusal> {
    let kind = Kind::Record;
    let Some(action) = destroyed_by else {
        return refuse_if(
            (kind, &record.name),
            !destroyed_otherwise,
            Problem::NothingDestroysItsKey(field.name.clone()),
        );
    };
    action_of(app, kind, &record.name, &record.name, action).map(drop)
}

fn check_status(record: &Record) -> Result<(), LoaderRefusal> {
    let kind = Kind::Record;
    let Some(status) = record.field(&record.status) else {
        return refuse(kind, &record.name, Problem::Undeclared(record.status.clone()));
    };
    refuse_if(
        (kind, &record.name),
        !status.ty.is_payload_free_sum(),
        Problem::StatusNotPayloadFree(record.status.clone()),
    )?;
    for (named, sentence) in &record.status_sentences {
        let declared = record.statuses().is_some_and(|statuses| statuses.contains_key(named));
        must_declare(declared, kind, &record.name, named)?;
        must_have_sentence(sentence.is_blank(), kind, &record.name)?;
    }
    Ok(())
}

fn check_owner(app: &App, record: &Record) -> Result<(), LoaderRefusal> {
    let kind = Kind::Record;
    let Some(parent) = &record.parent else {
        return Ok(());
    };
    must_declare(app.record(parent).is_some(), kind, &record.name, parent)?;
    let mut current = parent;
    for _ in &app.records {
        match app.record(current).and_then(|found| found.parent.as_ref()) {
            Some(next) => current = next,
            None => return Ok(()),
        }
    }
    refuse(kind, &record.name, Problem::OwnershipCycle(record.name.clone()))
}

fn check_blob_size(app: &App, record: &Name, field: &Name, size: Bytes) -> Result<(), LoaderRefusal> {
    let kind = Kind::Record;
    let Some(declared) = app.record(record) else {
        return refuse(kind, record, Problem::Undeclared(record.clone()));
    };
    let Some(blob) = declared.field(field) else {
        return refuse(kind, record, Problem::Undeclared(field.clone()));
    };
    refuse_if(
        (kind, record),
        blob.ty != Type::Blob,
        Problem::SizeBudgetOnNonBlob(field.clone()),
    )?;
    refuse_if(
        (kind, record),
        BLOB_SIZE_CEILING.within(size).is_err(),
        Problem::SizeBudgetPastOnePut(field.clone()),
    )
}

fn check_actions(app: &App) -> Result<(), LoaderRefusal> {
    let kind = Kind::Action;
    let mut seen = BTreeSet::new();
    for action in &app.actions {
        if !seen.insert((&action.record, &action.name)) {
            return refuse(kind, &action.name, Problem::Repeated(action.name.clone()));
        }
    }
    let mut imported = BTreeSet::new();
    for action in &app.actions {
        if matches!(action.sources, Sources::Imported) && !imported.insert(&action.record) {
            return refuse(kind, &action.name, Problem::TwoImportActions(action.record.clone()));
        }
    }
    no_repeats(
        kind,
        app.actions
            .iter()
            .filter(|action| action.published)
            .map(|action| &action.name),
    )?;
    for action in &app.actions {
        must_declare(app.record(&action.record).is_some(), kind, &action.name, &action.record)?;
    }
    for action in &app.actions {
        let Some(record) = app.record(&action.record) else {
            return refuse(kind, &action.name, Problem::Undeclared(action.record.clone()));
        };
        if let Some(sentence) = &action.sentence {
            must_have_sentence(sentence.is_blank(), kind, &action.name)?;
        }
        check_sources(action, record)?;
        check_input_schema(app, action, record)?;
        check_import_times(action)?;
        let this = match &action.sources {
            Sources::Absent | Sources::Imported => None,
            Sources::Statuses(_) | Sources::Opening(_) => Some(&action.record),
        };
        let site = Site {
            this,
            tables: Tables::GroupOf(&action.record),
            input: Some(&action.input),
            context: true,
            parent: record.parent.as_ref(),
            ..Site::new(app, kind, &action.name)
        };
        let by_message = link_saying_a_message_caused_it(app, action);
        for (at, require) in action.guard.iter().enumerate() {
            must_have_sentence(require.sentence.is_blank(), kind, &action.name)?;
            let link = Site {
                sender: by_message.is_some_and(|said| at > said),
                ..site
            };
            link.check(&require.condition)?;
            check_agent_kind_reads(&require.condition, Leaning::LetsThrough, kind, &action.name)?;
        }
        let site = Site {
            sender: by_message.is_some(),
            ..site
        };
        check_effects(app, action, record, &site)?;
        for follow_on in &action.follow_ons {
            check_follow_on(app, action, follow_on, &site)?;
        }
        check_conditions(action, record)?;
    }
    Ok(())
}

fn link_saying_a_message_caused_it(app: &App, action: &Action) -> Option<usize> {
    if action.published {
        return None;
    }
    let mut messaged = false;
    for (sender, one) in app
        .actions
        .iter()
        .flat_map(|sender| sender.follow_ons.iter().map(move |one| (sender, one)))
    {
        messaged |= sends_to(one, action);
        let a_path = sender.record == action.record;
        if a_path && names_a_path(one, &action.name) {
            return None;
        }
    }
    if !messaged {
        return None;
    }
    action
        .guard
        .iter()
        .position(|link| link.condition == Expr::CausedBy(Cause::Message))
}

/// Whether this follow-on is a message or a make that runs this action, on its own record type.
fn sends_to(follow_on: &FollowOn, action: &Action) -> bool {
    match follow_on {
        FollowOn::Message {
            record, action: target, ..
        }
        | FollowOn::Make {
            record, action: target, ..
        } => *record == action.record && *target == action.name,
        FollowOn::Intent { .. }
        | FollowOn::ToOtherApp(_)
        | FollowOn::ArmTimer { .. }
        | FollowOn::CancelTimer { .. }
        | FollowOn::OutsideCall { .. }
        | FollowOn::ModuleCall { .. }
        | FollowOn::Grant(_)
        | FollowOn::WhenLeft { .. }
        | FollowOn::WhenHolds { .. } => false,
    }
}

fn names_a_path(follow_on: &FollowOn, action: &Name) -> bool {
    let paths = match follow_on {
        FollowOn::ModuleCall { paths, .. } => return paths.named().any(|path| path == action),
        FollowOn::Message { paths, .. } | FollowOn::OutsideCall { paths, .. } | FollowOn::Make { paths, .. } => paths,
        FollowOn::ToOtherApp(message) => &message.paths,
        FollowOn::Grant(change) => &change.paths,
        FollowOn::Intent { .. }
        | FollowOn::ArmTimer { .. }
        | FollowOn::CancelTimer { .. }
        | FollowOn::WhenLeft { .. }
        | FollowOn::WhenHolds { .. } => return false,
    };
    paths.named().any(|path| path == action)
}

fn reads_the_sender(expr: &Expr) -> bool {
    subexpressions(expr).any(|current| *current == Expr::Sender)
}

fn sender_types<'a>(app: &'a App, action: &'a Action) -> impl Iterator<Item = &'a Name> {
    app.actions.iter().filter_map(move |sender| {
        let sends = sender.follow_ons.iter().any(|one| sends_to(one, action));
        sends.then_some(&sender.record)
    })
}

fn check_conditions(action: &Action, record: &Record) -> Result<(), LoaderRefusal> {
    let kind = Kind::Action;
    let at = (kind, &action.name);
    for (index, follow_on) in action.follow_ons.iter().enumerate() {
        let next = action.follow_ons.get(index.saturating_add(1));
        let statuses = match follow_on {
            FollowOn::WhenLeft { statuses } => statuses,
            FollowOn::WhenHolds { of, variant } => {
                refuse_if(
                    at,
                    !next.is_some_and(|next| is_a_message_if_any(next, of, variant)),
                    Problem::HoldsBeforeNoMessage,
                )?;
                continue;
            }
            FollowOn::Intent { .. }
            | FollowOn::Message { .. }
            | FollowOn::ToOtherApp(_)
            | FollowOn::ArmTimer { .. }
            | FollowOn::CancelTimer { .. }
            | FollowOn::OutsideCall { .. }
            | FollowOn::ModuleCall { .. }
            | FollowOn::Grant(_)
            | FollowOn::Make { .. } => continue,
        };
        refuse_if(
            at,
            next.is_none_or(|next| matches!(next, FollowOn::WhenLeft { .. } | FollowOn::WhenHolds { .. })),
            Problem::StatusesBeforeNoFollowOn,
        )?;
        let one_set = !statuses.is_empty()
            && statuses
                .iter()
                .zip(statuses.iter().skip(1))
                .all(|(one, next)| one < next);
        refuse_if(at, !one_set, Problem::StatusesNotOneSet)?;
        for status in statuses {
            let declared = record.statuses().is_some_and(|all| all.contains_key(status));
            must_declare(declared, kind, &action.name, status)?;
        }
    }
    Ok(())
}

fn is_a_message_if_any(follow_on: &FollowOn, of: &Expr, variant: &Name) -> bool {
    let one_arm = |arms: &[MatchArm]| {
        arms.len() == 1
            && arms.iter().all(|arm| {
                arm.variant == *variant
                    && arm
                        .bound
                        .as_ref()
                        .is_some_and(|bound| arm.body == Expr::Bound(bound.clone()))
            })
    };
    matches!(
        follow_on,
        FollowOn::Message {
            to: Expr::Match { on, arms },
            ..
        } if **on == *of && one_arm(arms)
    )
}

fn check_sources(action: &Action, record: &Record) -> Result<(), LoaderRefusal> {
    let kind = Kind::Action;
    let from = match &action.sources {
        Sources::Absent | Sources::Imported => return Ok(()),
        Sources::Statuses(from) | Sources::Opening(from) => from,
    };
    refuse_if((kind, &action.name), from.is_empty(), Problem::NoSourceStatus)?;
    no_repeats(kind, from.iter())?;
    for status in from {
        let declared = record.statuses().is_some_and(|statuses| statuses.contains_key(status));
        must_declare(declared, kind, &action.name, status)?;
    }
    if matches!(action.sources, Sources::Opening(_))
        && let Some(field) = record.fields.iter().find(|field| field.initial.is_none())
    {
        return refuse(kind, &action.name, Problem::OpeningWithNoBlankValue(field.name.clone()));
    }
    Ok(())
}

/// An import action carries its record's times as inputs, each a Time (S-EVOLVE-05).
fn check_import_times(action: &Action) -> Result<(), LoaderRefusal> {
    if !matches!(action.sources, Sources::Imported) {
        return Ok(());
    }
    let keys = &action.input.keys;
    for time in import_times() {
        let declared = keys.iter().any(|key| key.name == time && key.ty == Type::Time);
        refuse_if(
            (Kind::Action, &action.name),
            !declared,
            Problem::ImportWithoutTime(time),
        )?;
    }
    Ok(())
}

fn check_input_schema(app: &App, action: &Action, record: &Record) -> Result<(), LoaderRefusal> {
    let kind = Kind::Action;
    let at = (kind, &action.name);
    no_repeats(kind, action.input.keys.iter().map(|key| &key.name))?;
    for key in &action.input.keys {
        check_type(app, &key.ty, kind, &action.name)?;
        match &key.source {
            InputSource::Caller => {
                refuse_if(
                    at,
                    key.ty.holds_server_only_value(),
                    Problem::CallerKeyHoldsServerValue(key.name.clone()),
                )?;
                refuse_if(
                    at,
                    record.field(&key.name).is_some_and(|field| field.server_derived),
                    Problem::CallerKeyNamesServerField(key.name.clone()),
                )?;
            }
            InputSource::Server(source) => refuse_if(
                at,
                !source.gives(&key.ty),
                Problem::ServerSourceNotOfItsType(key.name.clone()),
            )?,
        }
    }
    Ok(())
}

fn check_effects(app: &App, action: &Action, record: &Record, site: &Site<'_>) -> Result<(), LoaderRefusal> {
    let kind = Kind::Action;
    let at = (kind, &action.name);
    let mut set_here: Vec<(&Target, &Name)> = Vec::new();
    for effect in &action.effects {
        match effect {
            Effect::Set { on, field, value } => {
                let written = check_target(app, action, on, site)?;
                let Some(declared) = written.field(field) else {
                    return refuse(kind, &action.name, Problem::Undeclared(field.clone()));
                };
                refuse_if(at, set_here.contains(&(on, field)), Problem::Repeated(field.clone()))?;
                set_here.push((on, field));
                check_field_value(app, action, declared, value)?;
                site.check(value)?;
            }
            Effect::Spawn {
                record: spawned,
                id,
                fields,
            } => {
                site.check(id)?;
                check_spawn(app, action, spawned, id, fields)?;
                for value in fields.values() {
                    site.check(value)?;
                }
            }
        }
    }
    if matches!(action.sources, Sources::Absent | Sources::Imported) {
        for field in record.fields.iter().filter(|field| field.initial.is_none()) {
            let is_set = set_here
                .iter()
                .any(|(on, name)| matches!(on, Target::This) && *name == &field.name);
            refuse_if(at, !is_set, Problem::FieldLeftUnset(field.name.clone()))?;
        }
    }
    Ok(())
}

fn check_target<'a>(app: &'a App, action: &Action, on: &Target, site: &Site<'_>) -> Result<&'a Record, LoaderRefusal> {
    let kind = Kind::Action;
    let written = match on {
        Target::This => &action.record,
        Target::Child { record, id } => {
            refuse_if(
                (kind, &action.name),
                !app.same_group(&action.record, record),
                Problem::OutsideItsActor(record.clone()),
            )?;
            site.check(id)?;
            record
        }
    };
    match app.record(written) {
        Some(record) => Ok(record),
        None => refuse(kind, &action.name, Problem::Undeclared(written.clone())),
    }
}

fn check_spawn(
    app: &App,
    action: &Action,
    spawned: &Name,
    id: &Expr,
    fields: &SortedMap<Name, Expr>,
) -> Result<(), LoaderRefusal> {
    let kind = Kind::Action;
    let at = (kind, &action.name);
    let Some(record) = app.record(spawned) else {
        return refuse(kind, &action.name, Problem::Undeclared(spawned.clone()));
    };
    refuse_if(at, record.parent.is_none(), Problem::SpawnsNonChild(spawned.clone()))?;
    refuse_if(
        at,
        !app.same_group(&action.record, spawned),
        Problem::OutsideItsActor(spawned.clone()),
    )?;
    // A child's id is its parent's and a part (S-COMMIT-04), so a record spawns only its own type's children, under its
    // own id: `child_id(v.id, part)`, which names it as their parent and their actor as its.
    let own = is_own_child_id(id);
    refuse_if(
        at,
        !own || record.parent.as_ref() != Some(&action.record),
        Problem::SpawnsNonChild(spawned.clone()),
    )?;
    for (name, value) in fields {
        let Some(field) = record.field(name) else {
            return refuse(kind, &action.name, Problem::Undeclared(name.clone()));
        };
        check_field_value(app, action, field, value)?;
    }
    for field in record.fields.iter().filter(|field| field.initial.is_none()) {
        refuse_if(
            at,
            !fields.contains_key(&field.name),
            Problem::FieldLeftUnset(field.name.clone()),
        )?;
    }
    Ok(())
}

fn check_field_value(app: &App, action: &Action, field: &Field, value: &Expr) -> Result<(), LoaderRefusal> {
    if !field.server_derived {
        return Ok(());
    }
    let from_caller = subexpressions(value).any(|current| {
        if let Expr::Input(key) = current {
            return action
                .input
                .key(key)
                .is_some_and(|found| matches!(found.source, InputSource::Caller));
        }
        if let Expr::Field {
            record, field: read, ..
        } = current
        {
            let derived = app.record(record).and_then(|found| found.field(read));
            return !derived.is_some_and(|read_field| read_field.server_derived);
        }
        false
    });
    refuse_if(
        (Kind::Action, &action.name),
        from_caller,
        Problem::ServerFieldFromCaller(field.name.clone()),
    )
}

fn check_follow_on(app: &App, action: &Action, follow_on: &FollowOn, site: &Site<'_>) -> Result<(), LoaderRefusal> {
    let kind = Kind::Action;
    let at = (kind, &action.name);
    match follow_on {
        FollowOn::Intent {
            action: target,
            on,
            input,
        } => {
            let on = on_record(action, on);
            action_in_actor(app, kind, &action.name, (&action.record, on), target)?;
            refuse_if(
                at,
                !app.same_group(&action.record, on),
                Problem::OutsideItsActor(target.clone()),
            )?;
            check_action_input(app, action, (on, target), input)?;
        }
        FollowOn::Message {
            record,
            action: target,
            to,
            input,
            paths,
        } => {
            must_declare(app.record(record).is_some(), kind, &action.name, record)?;
            action_of(app, kind, &action.name, record, target)?;
            check_action_input(app, action, (record, target), input)?;
            check_paths(app, action, paths)?;
            if reads_the_sender(to) {
                let other = sender_types(app, action).find(|sender| *sender != record);
                refuse_if(
                    at,
                    other.is_some(),
                    Problem::AnswersItsSenderAsAnotherType(target.clone()),
                )?;
            }
        }
        FollowOn::ToOtherApp(message) => check_paths(app, action, &message.paths)?,
        FollowOn::ArmTimer { timer, input } => {
            let Some(declared) = app.timer(timer) else {
                return refuse(kind, &action.name, Problem::Undeclared(timer.clone()));
            };
            refuse_if(
                at,
                is_on_a_status(app, timer),
                Problem::ArmsATimerOnAStatus(timer.clone()),
            )?;
            refuse_if(
                at,
                !app.same_group(&action.record, &declared.record),
                Problem::OutsideItsActor(timer.clone()),
            )?;
            check_action_input(app, action, (&declared.record, &declared.fires), input)?;
        }
        FollowOn::CancelTimer { timer } => {
            must_declare(app.timer(timer).is_some(), kind, &action.name, timer)?;
            refuse_if(
                at,
                is_on_a_status(app, timer),
                Problem::ArmsATimerOnAStatus(timer.clone()),
            )?;
        }
        FollowOn::OutsideCall { destination, paths, .. } => {
            check_destination_named(app, Kind::Action, &action.name, destination)?;
            check_paths(app, action, paths)?;
        }
        FollowOn::ModuleCall { module, paths, .. } => {
            let contract = app.module_contracts.iter().find(|contract| contract.name == *module);
            must_declare(contract.is_some(), kind, &action.name, module)?;
            refuse_if(
                at,
                contract.is_some_and(|contract| matches!(contract.form, ModuleForm::Signing | ModuleForm::Verifying)),
                Problem::CallsMiddleware(module.clone()),
            )?;
            for path in paths.named() {
                action_in_actor(app, Kind::Action, &action.name, (&action.record, &action.record), path)?;
            }
        }
        FollowOn::Grant(change) => check_grant(app, action, change)?,
        FollowOn::Make {
            record,
            id,
            action: target,
            input,
            paths,
            ..
        } => {
            let Some(made) = app.record(record) else {
                return refuse(kind, &action.name, Problem::Undeclared(record.clone()));
            };
            refuse_if(at, made.parent.is_some(), Problem::MakesNoRootRecord(record.clone()))?;
            if let Some(id) = id {
                refuse_if(at, !is_the_own_id(id), Problem::MadeIdNotOwnOrMinted(record.clone()))?;
                refuse_if(
                    at,
                    *record == action.record,
                    Problem::MakesItselfUnderItsOwnId(record.clone()),
                )?;
            }
            let first = action_of(app, kind, &action.name, record, target)?;
            // A follow-on has no V1 times to carry, so it makes a record only by a plain initial action.
            refuse_if(
                at,
                !matches!(first.sources, Sources::Absent),
                Problem::MakesByNoInitialAction(target.clone()),
            )?;
            check_action_input(app, action, (record, target), input)?;
            check_paths(app, action, paths)?;
        }
        FollowOn::WhenLeft { .. } | FollowOn::WhenHolds { .. } => {}
    }
    // A made record's id, a module call's input and a child intent's target are each the first of `follow_on_exprs`.
    let (made_under, module_input) = match follow_on {
        FollowOn::Make { id, .. } => (id.is_some(), false),
        FollowOn::ModuleCall { .. } => (false, true),
        FollowOn::Message { .. }
        | FollowOn::Intent { .. }
        | FollowOn::ToOtherApp(_)
        | FollowOn::ArmTimer { .. }
        | FollowOn::CancelTimer { .. }
        | FollowOn::OutsideCall { .. }
        | FollowOn::Grant(_)
        | FollowOn::WhenLeft { .. }
        | FollowOn::WhenHolds { .. } => (false, false),
    };
    let own = Site { own_id: true, ..*site };
    for (at, expr) in follow_on_exprs(follow_on).into_iter().enumerate() {
        // A child's intent on its parent names it by the parent's id, which only the kernel reads (decision 204 (c)).
        if at == 0 && is_the_parent_id(expr) && site.parent_target(follow_on) {
            continue;
        }
        if at == 0 && made_under {
            own.check(expr)?;
        } else if at == 0 && module_input {
            check_module_input(site, &own, expr)?;
        } else {
            site.check(expr)?;
        }
    }
    Ok(())
}

const fn is_the_own_id(expr: &Expr) -> bool {
    matches!(expr, Expr::OwnId)
}

fn check_module_input<'s>(site: &Site<'s>, own: &Site<'s>, input: &Expr) -> Result<(), LoaderRefusal> {
    if is_the_own_id(input) {
        return own.check(input);
    }
    if let Expr::MakeRecord(fields) = input {
        let below = match DepthLeft::of(RECURSION).deeper() {
            Ok(below) => below,
            Err(reached) => return site.refuse(Problem::Limit(reached)),
        };
        let mut scope = Vec::new();
        for value in fields.values() {
            let at = if is_the_own_id(value) { own } else { site };
            walk(value, at, &mut scope, below.child())?;
        }
        return Ok(());
    }
    site.check(input)
}

fn check_action_input(
    app: &App,
    action: &Action,
    (record, target): (&Name, &Name),
    input: &SortedMap<Name, Expr>,
) -> Result<(), LoaderRefusal> {
    let kind = Kind::Action;
    let at = (kind, &action.name);
    let Some(declared) = app.action(record, target) else {
        return refuse(kind, &action.name, Problem::Undeclared(target.clone()));
    };
    for key in input.keys() {
        let Some(found) = declared.input.key(key) else {
            return refuse(kind, &action.name, Problem::Undeclared(key.clone()));
        };
        refuse_if(
            at,
            matches!(found.source, InputSource::Server(_)),
            Problem::FollowOnGivesServerKey(key.clone()),
        )?;
    }
    for key in &declared.input.keys {
        refuse_if(
            at,
            matches!(key.source, InputSource::Caller)
                && !input.contains_key(&key.name)
                && key.ty.left_out_value().is_none(),
            Problem::FollowOnLeavesKeyOut(key.name.clone()),
        )?;
    }
    Ok(())
}

fn check_paths(app: &App, action: &Action, paths: &OutcomePaths) -> Result<(), LoaderRefusal> {
    for path in paths.named() {
        action_in_actor(app, Kind::Action, &action.name, (&action.record, &action.record), path)?;
    }
    Ok(())
}

fn check_grant(app: &App, action: &Action, change: &GrantChange) -> Result<(), LoaderRefusal> {
    let kind = Kind::Action;
    match &change.what {
        Grantable::Group(group) => {
            must_declare(app.policy.groups.contains(&group.0), kind, &action.name, &group.0)?;
        }
        Grantable::Role(role) => {
            must_declare(app.policy.roles.contains(&role.0), kind, &action.name, &role.0)?;
        }
        Grantable::KeyUse { module, destination } => {
            let declared = app.module_contracts.iter().any(|contract| contract.name == *module);
            must_declare(declared, kind, &action.name, module)?;
            check_destination_named(app, kind, &action.name, destination)?;
        }
        Grantable::ConsequenceClass(_) | Grantable::Ownership | Grantable::Approver => {}
    }
    check_paths(app, action, &change.paths)
}

fn check_destination_named(app: &App, kind: Kind, within: &Name, name: &Name) -> Result<(), LoaderRefusal> {
    match app.integration(name) {
        None => refuse(kind, within, Problem::Undeclared(name.clone())),
        Some(Integration::Destination(_)) => Ok(()),
        Some(Integration::Route(_) | Integration::KeyHandle(_) | Integration::Mark(_)) => {
            refuse(kind, within, Problem::WrongIntegrationKind(name.clone()))
        }
    }
}

fn check_rules(app: &App) -> Result<(), LoaderRefusal> {
    let kind = Kind::Rule;
    no_repeats(kind, app.rules.iter().map(|rule| &rule.name))?;
    let format_text = FormatText::of(app);
    for rule in &app.rules {
        must_have_sentence(rule.sentence.is_blank(), kind, &rule.name)?;
        let plain = Site {
            format_text: Some(&format_text),
            ..Site::new(app, kind, &rule.name)
        };
        let site = match &rule.form {
            RuleForm::SingleRecord { record, .. } | RuleForm::RecordLiveness { record, .. } => {
                must_declare(app.record(record).is_some(), kind, &rule.name, record)?;
                Site {
                    this: Some(record),
                    ..plain
                }
            }
            RuleForm::CrossRecord { .. } | RuleForm::Liveness { .. } => Site {
                tables: Tables::Any,
                ..plain
            },
            RuleForm::Step { record, .. } => {
                must_declare(app.record(record).is_some(), kind, &rule.name, record)?;
                Site {
                    tables: Tables::GroupOf(record),
                    next_tables: true,
                    ..plain
                }
            }
            RuleForm::Policy { who, what, .. } => {
                check_policy_names(app, kind, who, what)?;
                plain
            }
        };
        refuse_if(
            (kind, &rule.name),
            !rule.leads_to_outline.is_empty()
                && !matches!(rule.form, RuleForm::Liveness { .. } | RuleForm::RecordLiveness { .. }),
            Problem::OutlineOutsideLiveness,
        )?;
        for expr in rule_expressions(rule) {
            site.check(expr)?;
            check_counts(expr, &rule.name)?;
        }
        no_repeats(kind, rule.helper_facts.iter().map(|fact| &fact.name))?;
        for step in &rule.proof_steps {
            for cited in &step.cites {
                let declared = rule.helper_facts.iter().any(|fact| fact.name == *cited)
                    || app.rules.iter().any(|other| other.name == *cited);
                must_declare(declared, kind, &rule.name, cited)?;
            }
        }
    }
    Ok(())
}

fn check_counts(expr: &Expr, rule: &Name) -> Result<(), LoaderRefusal> {
    let outside = subexpressions(expr).any(|current| counts_records(current) && aggregate_form(current).is_none());
    refuse_if((Kind::Rule, rule), outside, Problem::CountOutsideTheAggregateForms)
}

fn check_timers(app: &App) -> Result<(), LoaderRefusal> {
    let kind = Kind::Timer;
    no_repeats(kind, app.timers.iter().map(|timer| &timer.name))?;
    for timer in &app.timers {
        check_timer(app, timer)?;
    }
    Ok(())
}

fn check_timer(app: &App, timer: &Timer) -> Result<(), LoaderRefusal> {
    let kind = Kind::Timer;
    must_declare(app.record(&timer.record).is_some(), kind, &timer.name, &timer.record)?;
    if let TimerWhen::WhileIn { status, .. } = &timer.when {
        status_timer_is_placed(app, timer, status)?;
    }
    let fires = action_in_actor(app, kind, &timer.name, (&timer.record, &timer.record), &timer.fires)?;
    let site = Site {
        this: Some(&timer.record),
        tables: Tables::GroupOf(&timer.record),
        context: true,
        ..Site::new(app, kind, &timer.name)
    };
    match &timer.when {
        TimerWhen::Wait { after } => site.check(after),
        TimerWhen::Cron { .. } => Ok(()),
        TimerWhen::WhileIn { status, after } => {
            check_status_timer(app, timer, fires, status)?;
            site.check(after)
        }
    }
}

fn status_timer_is_placed(app: &App, timer: &Timer, status: &Name) -> Result<(), LoaderRefusal> {
    let kind = Kind::Timer;
    let Some(record) = app.record(&timer.record) else {
        return refuse(kind, &timer.name, Problem::Undeclared(timer.record.clone()));
    };
    refuse_if(
        (kind, &timer.name),
        record.parent.is_some(),
        Problem::StatusTimerOnAChild(timer.record.clone()),
    )?;
    let declared = record.statuses().is_some_and(|statuses| statuses.contains_key(status));
    must_declare(declared, kind, &timer.name, status)
}

fn check_status_timer(app: &App, timer: &Timer, fires: &Action, status: &Name) -> Result<(), LoaderRefusal> {
    let kind = Kind::Timer;
    let at = (kind, &timer.name);
    status_timer_is_placed(app, timer, status)?;
    refuse_if(
        at,
        fires.record != timer.record,
        Problem::ActionOfAnotherRecord(fires.name.clone()),
    )?;
    let starts_there = match &fires.sources {
        Sources::Statuses(from) | Sources::Opening(from) => from.contains(status),
        Sources::Absent | Sources::Imported => false,
    };
    refuse_if(at, !starts_there, Problem::FiresFromAnotherStatus(fires.name.clone()))?;
    for key in &fires.input.keys {
        refuse_if(
            at,
            matches!(key.source, InputSource::Caller) && key.ty.left_out_value().is_none(),
            Problem::FollowOnLeavesKeyOut(key.name.clone()),
        )?;
    }
    Ok(())
}

fn is_on_a_status(app: &App, timer: &Name) -> bool {
    app.timer(timer)
        .is_some_and(|declared| matches!(declared.when, TimerWhen::WhileIn { .. }))
}

fn check_messages(app: &App) -> Result<(), LoaderRefusal> {
    let kind = Kind::Message;
    no_repeats(kind, app.imports.iter().map(|import| &import.alias))?;
    for import in &app.imports {
        no_repeats(kind, import.contract.inputs.iter().map(|input| &input.action))?;
        for input in &import.contract.inputs {
            no_repeats(kind, input.keys.iter().map(|key| &key.name))?;
            for key in &input.keys {
                check_type(app, &key.ty, kind, &import.alias)?;
            }
        }
    }
    for action in &app.actions {
        for follow_on in &action.follow_ons {
            if let FollowOn::ToOtherApp(message) = follow_on {
                check_app_message(app, action, message)?;
            }
        }
    }
    Ok(())
}

fn check_app_message(app: &App, action: &Action, message: &AppMessage) -> Result<(), LoaderRefusal> {
    let kind = Kind::Message;
    let Some(import) = app.import(&message.alias) else {
        return refuse(kind, &action.name, Problem::Undeclared(message.alias.clone()));
    };
    let published = import
        .contract
        .inputs
        .iter()
        .find(|input| input.action == message.action);
    let Some(published) = published else {
        return refuse(kind, &action.name, Problem::Undeclared(message.action.clone()));
    };
    for key in message.input.keys() {
        let declared = published.keys.iter().any(|published_key| published_key.name == *key);
        must_declare(declared, kind, &action.name, key)?;
    }
    for key in &published.keys {
        refuse_if(
            (kind, &action.name),
            !message.input.contains_key(&key.name) && key.ty.left_out_value().is_none(),
            Problem::FollowOnLeavesKeyOut(key.name.clone()),
        )?;
    }
    Ok(())
}

fn check_integrations(app: &App, ceilings: &Ceilings) -> Result<(), LoaderRefusal> {
    no_repeats(Kind::Integration, app.integrations.iter().filter_map(Integration::name))?;
    no_repeats(Kind::Integration, app.integrations.iter().filter_map(reply_mark_of))?;
    check_route_paths(app)?;
    for integration in &app.integrations {
        match integration {
            Integration::Route(route) => check_route(app, route)?,
            Integration::KeyHandle(_) => {}
            Integration::Destination(destination) => check_destination(app, destination, ceilings)?,
            Integration::Mark(mark) => check_wire_hint(app, mark)?,
        }
    }
    check_personal_flows(app)
}

fn check_personal_flows(app: &App) -> Result<(), LoaderRefusal> {
    let declared = |named: &Name| {
        let mut destinations = app.integrations.iter().filter_map(Integration::destination);
        destinations.any(|integration| integration.name == *named && integration.may_carry_personal_data)
    };
    for flow in sheet_reads::personal_flows(app) {
        if !declared(flow.destination) {
            let problem = Problem::PersonalValueToUndeclaredDestination {
                action: flow.action.clone(),
                field: flow.field.clone(),
            };
            return refuse(Kind::Integration, flow.destination, problem);
        }
    }
    Ok(())
}

fn claims_reserved_prefix(path: &str) -> bool {
    let mut segments: Vec<&str> = Vec::new();
    for segment in path.split('/').filter(|segment| !segment.is_empty() && *segment != ".") {
        if segment == ".." {
            segments.pop();
        } else {
            segments.push(segment);
        }
    }
    RESERVED_ROUTE_PREFIXES.iter().any(|prefix| {
        let mut reserved = prefix.split('/').filter(|segment| !segment.is_empty());
        let mut held = segments.iter();
        reserved.all(|wanted| held.next().is_some_and(|segment| segment.eq_ignore_ascii_case(wanted)))
    })
}

fn reply_mark_of(integration: &Integration) -> Option<&Name> {
    match integration {
        Integration::Mark(WireHint::ShortLivedReply { of, .. }) => Some(of),
        Integration::Mark(WireHint::KeepsTextForm { .. })
        | Integration::Route(_)
        | Integration::KeyHandle(_)
        | Integration::Destination(_) => None,
    }
}

fn check_wire_hint(app: &App, mark: &WireHint) -> Result<(), LoaderRefusal> {
    let kind = Kind::Integration;
    match mark {
        WireHint::KeepsTextForm { record, field } => {
            let Some(declared) = app.record(record) else {
                return refuse(kind, record, Problem::Undeclared(record.clone()));
            };
            let Some(declared) = declared.field(field) else {
                return refuse(kind, record, Problem::Undeclared(field.clone()));
            };
            refuse_if(
                (kind, record),
                !matches!(declared.ty, Type::Int | Type::Time | Type::Milliseconds),
                Problem::TextFormOnNoNumber(field.clone()),
            )
        }
        WireHint::ShortLivedReply { of, mark } => {
            let at = (kind, of);
            let is_destination = matches!(app.integration(of), Some(Integration::Destination(_)));
            let is_module = app.module_contracts.iter().any(|contract| contract.name == *of);
            must_declare(is_destination || is_module, kind, of, of)?;
            if let Some(action) = &mark.destroyed_by {
                let named = app.actions.iter().filter(|one| one.name == *action).count();
                must_declare(named > 0, kind, of, action)?;
                refuse_if(at, named > 1, Problem::Repeated(action.clone()))?;
            }
            refuse_if(
                at,
                mark.destroyed_by.is_none() && mark.expires_after.is_none(),
                Problem::NothingDestroysItsKey(of.clone()),
            )
        }
    }
}

fn check_route_paths(app: &App) -> Result<(), LoaderRefusal> {
    let mut seen: BTreeMap<Vec<&str>, &Name> = BTreeMap::new();
    for integration in &app.integrations {
        if let Integration::Route(route) = integration {
            let path = route.path.split('/').filter(|segment| !segment.is_empty()).collect();
            if let Some(first) = seen.insert(path, &route.name) {
                return refuse(
                    Kind::Integration,
                    &route.name,
                    Problem::TwoRoutesOnOnePath(first.clone()),
                );
            }
        }
    }
    Ok(())
}

fn check_route(app: &App, route: &Route) -> Result<(), LoaderRefusal> {
    let kind = Kind::Integration;
    let at = (kind, &route.name);
    refuse_if(
        at,
        claims_reserved_prefix(&route.path),
        Problem::ClaimsReservedRoute(route.name.clone()),
    )?;
    refuse_if(at, !is_plain_path(&route.path), Problem::RoutePathNotPlain)?;
    refuse_if(at, route.moves.is_empty(), Problem::RouteMovesNothing)?;
    for (index, later) in route.moves.iter().enumerate() {
        let shadowed = route.moves[..index]
            .iter()
            .any(|earlier| earlier.when.iter().all(|condition| later.when.contains(condition)));
        refuse_if(at, shadowed, Problem::RouteMoveNeverRuns(later.action.clone()))?;
    }
    for one in &route.moves {
        must_declare(app.record(&one.record).is_some(), kind, &route.name, &one.record)?;
        let Some(action) = app.action(&one.record, &one.action) else {
            return refuse(kind, &route.name, Problem::Undeclared(one.action.clone()));
        };
        for field in one.inputs.keys() {
            match action.input.keys.iter().find(|key| key.name == *field) {
                None => return refuse(kind, &route.name, Problem::Undeclared(field.clone())),
                Some(key) if key.source != InputSource::Caller => {
                    return refuse(kind, &route.name, Problem::RouteSetsAServerKey(field.clone()));
                }
                Some(_) => {}
            }
        }
    }
    match &route.verifier.middleware {
        Some(module) => must_be_verifying(at, app, module)?,
        None => return refuse(kind, &route.name, Problem::RouteWithoutMiddleware),
    }
    no_repeats(kind, route.verifier.keys.iter())?;
    for key in &route.verifier.keys {
        must_be_a_key(at, app, key)?;
    }
    Ok(())
}

/// An inbound route's middleware, which must be a verifying module the bundle declares.
fn must_be_verifying((kind, within): (Kind, &Name), app: &App, module: &Name) -> Result<(), LoaderRefusal> {
    match app.module_contracts.iter().find(|contract| contract.name == *module) {
        None => refuse(kind, within, Problem::Undeclared(module.clone())),
        Some(contract) => match &contract.form {
            ModuleForm::Verifying => Ok(()),
            ModuleForm::Pure | ModuleForm::Calling { .. } | ModuleForm::Signing => {
                refuse(kind, within, Problem::NotMiddleware(module.clone()))
            }
        },
    }
}

/// A destination's middleware, which must be a signing module the bundle declares.
fn must_be_signing((kind, within): (Kind, &Name), app: &App, module: &Name) -> Result<(), LoaderRefusal> {
    match app.module_contracts.iter().find(|contract| contract.name == *module) {
        None => refuse(kind, within, Problem::Undeclared(module.clone())),
        Some(contract) => match &contract.form {
            ModuleForm::Signing => Ok(()),
            ModuleForm::Pure | ModuleForm::Calling { .. } | ModuleForm::Verifying => {
                refuse(kind, within, Problem::NotMiddleware(module.clone()))
            }
        },
    }
}

/// A name an integration uses as a key, which must be a key handle the bundle declares.
fn must_be_a_key((kind, within): (Kind, &Name), app: &App, key: &Name) -> Result<(), LoaderRefusal> {
    match app.integration(key) {
        None => refuse(kind, within, Problem::Undeclared(key.clone())),
        Some(Integration::KeyHandle(_)) => Ok(()),
        Some(Integration::Route(_) | Integration::Destination(_) | Integration::Mark(_)) => {
            refuse(kind, within, Problem::WrongIntegrationKind(key.clone()))
        }
    }
}

fn check_destination(app: &App, destination: &Destination, ceilings: &Ceilings) -> Result<(), LoaderRefusal> {
    let kind = Kind::Integration;
    let name = &destination.name;
    let at = (kind, name);
    match &destination.middleware {
        Some(module) => must_be_signing(at, app, module)?,
        None => refuse_if(
            at,
            !destination.keys.is_empty() || !destination.params.is_empty(),
            Problem::KeysWithoutMiddleware,
        )?,
    }
    no_repeats(kind, destination.keys.iter())?;
    for key in &destination.keys {
        must_be_a_key(at, app, key)?;
    }
    refuse_if(at, destination.deadline == Milliseconds(0), Problem::NoDeadline)?;
    refuse_if(
        at,
        destination.deadline > ceilings.destination_deadline,
        Problem::DeadlineOverCeiling,
    )?;
    refuse_if(
        at,
        destination.keeps_keys_for.is_some() && !destination.honours_keys,
        Problem::KeepsKeysItDoesNotHonour,
    )?;
    let query_is_plain = destination
        .status_query
        .as_ref()
        .is_none_or(|query| is_plain_path(&query.path));
    refuse_if(at, !query_is_plain, Problem::PathPrefixNotFixed)?;
    match &destination.reach {
        Reach::ConnectionService { .. } => Ok(()),
        Reach::Endpoint(endpoint) => check_endpoint(name, endpoint),
    }
}

fn is_plain_path(path: &str) -> bool {
    path.starts_with('/')
        && !path.contains(['?', '#', '\\'])
        && !path.split('/').any(|segment| segment == "." || segment == "..")
}

fn check_endpoint(name: &Name, endpoint: &Endpoint) -> Result<(), LoaderRefusal> {
    let kind = Kind::Integration;
    let at = (kind, name);
    let host_is_fixed = !endpoint.host.is_empty()
        && endpoint
            .host
            .chars()
            .all(|part| part.is_ascii_alphanumeric() || part == '.' || part == '-');
    refuse_if(at, !host_is_fixed, Problem::HostNotFixed)?;
    refuse_if(at, !is_plain_path(&endpoint.path_prefix), Problem::PathPrefixNotFixed)
}

fn check_module_contracts(app: &App) -> Result<(), LoaderRefusal> {
    let kind = Kind::ModuleContract;
    no_repeats(kind, app.module_contracts.iter().map(|contract| &contract.name))?;
    for contract in &app.module_contracts {
        check_module_contract(app, contract)?;
    }
    for limit in &app.limits {
        let module = match limit {
            BundleLimit::ModuleFuel { module, .. }
            | BundleLimit::ModuleMemory { module, .. }
            | BundleLimit::ModuleCalls { module, .. } => module,
            BundleLimit::ChainBound { .. } | BundleLimit::BlobSize { .. } => continue,
        };
        let declared = app.module_contracts.iter().any(|contract| contract.name == *module);
        must_declare(declared, kind, module, module)?;
    }
    Ok(())
}

fn check_module_contract(app: &App, contract: &ModuleContract) -> Result<(), LoaderRefusal> {
    let kind = Kind::ModuleContract;
    check_type(app, &contract.input, kind, &contract.name)?;
    check_type(app, &contract.answer, kind, &contract.name)?;
    if let Some(fixed) = contract.form.fixed_types() {
        refuse_if(
            (kind, &contract.name),
            (contract.input.clone(), contract.answer.clone()) != fixed,
            Problem::MiddlewareTypes,
        )?;
    }
    match &contract.form {
        ModuleForm::Pure | ModuleForm::Signing | ModuleForm::Verifying => {}
        ModuleForm::Calling { destinations } => {
            for name in destinations {
                check_destination_named(app, kind, &contract.name, name)?;
                let is_streamed = matches!(
                    app.integration(name),
                    Some(Integration::Destination(Destination {
                        reach: Reach::Endpoint(Endpoint { streamed: Some(_), .. }),
                        ..
                    }))
                );
                refuse_if(
                    (kind, &contract.name),
                    is_streamed,
                    Problem::StreamedInCallingContract(name.clone()),
                )?;
            }
        }
    }
    let site = Site::new(app, kind, &contract.name);
    for constraint in &contract.constraints {
        site.check_with_bound(&constraint.holds, &constraint.answer)?;
    }
    Ok(())
}

fn check_converters(app: &App) -> Result<(), LoaderRefusal> {
    let mut seen = BTreeSet::new();
    for converter in &app.converters {
        check_converter(app, converter)?;
        refuse_if(
            (Kind::Converter, &converter.record),
            !seen.insert((&converter.record, &converter.from_version)),
            Problem::Repeated(converter.record.clone()),
        )?;
    }
    Ok(())
}

fn check_converter(app: &App, converter: &Converter) -> Result<(), LoaderRefusal> {
    let kind = Kind::Converter;
    let Some(record) = app.record(&converter.record) else {
        return refuse(kind, &converter.record, Problem::Undeclared(converter.record.clone()));
    };
    let site = Site {
        this: Some(&converter.record),
        reads_old_version: true,
        ..Site::new(app, kind, &converter.record)
    };
    let timed = app
        .timers
        .iter()
        .any(|timer| timer.record == converter.record && matches!(timer.when, TimerWhen::WhileIn { .. }));
    for (field, value) in &converter.fields {
        must_declare(record.field(field).is_some(), kind, &converter.record, field)?;
        refuse_if(
            (kind, &converter.record),
            timed && *field == record.status,
            Problem::ConvertsATimedStatus(field.clone()),
        )?;
        site.check(value)?;
    }
    Ok(())
}

fn check_policy(app: &App) -> Result<(), LoaderRefusal> {
    let kind = Kind::Policy;
    no_repeats(kind, app.policy.groups.iter())?;
    no_repeats(kind, app.policy.roles.iter())?;
    for statement in &app.policy.statements {
        check_statement(app, statement)?;
    }
    Ok(())
}

fn check_statement(app: &App, statement: &Statement) -> Result<(), LoaderRefusal> {
    let kind = Kind::Policy;
    if let What::ReadsOfApp(part) = &statement.what {
        refuse_if(
            (kind, &part.name()),
            statement.condition.is_some(),
            Problem::ConditionOnAppPart,
        )?;
    }
    if let What::ChangesOfApp(change) = &statement.what {
        refuse_if(
            (kind, &change.name()),
            statement.condition.is_some(),
            Problem::ConditionOnAppPart,
        )?;
    }
    let record = check_policy_names(app, kind, &statement.who, &statement.what)?;
    if let Some(condition) = &statement.condition {
        check_statement_condition(app, statement, &record, condition)?;
        let leaning = match statement.decision {
            Decision::Permit => Leaning::LetsThrough,
            Decision::Forbid => Leaning::Stops,
        };
        check_agent_kind_reads(condition, leaning, kind, &record)?;
        if let Some(part) = without_form(condition) {
            let named = Problem::NoCedarForm {
                decision: statement.decision,
                who: statement.who.clone(),
                what: statement.what.clone(),
                part,
            };
            return refuse(kind, &record, named);
        }
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Leaning {
    LetsThrough,
    Stops,
    Either,
}

impl Leaning {
    const fn denied(self) -> Self {
        match self {
            Self::LetsThrough => Self::Stops,
            Self::Stops => Self::LetsThrough,
            Self::Either => Self::Either,
        }
    }
}

fn check_agent_kind_reads(expr: &Expr, leaning: Leaning, kind: Kind, within: &Name) -> Result<(), LoaderRefusal> {
    let mut pending = alloc::vec![(expr, leaning)];
    while let Some((one, leaning)) = pending.pop() {
        if let Some(parts) = connective_parts(one) {
            pending.extend(
                parts
                    .into_iter()
                    .map(|(part, against)| (part, if against { leaning.denied() } else { leaning })),
            );
            continue;
        }
        match one {
            Expr::AgentKindIs(read) => refuse_if(
                (kind, within),
                leaning != Leaning::LetsThrough,
                Problem::AgentKindReadStops(read.clone()),
            )?,
            Expr::If {
                condition,
                then,
                otherwise,
            } => {
                pending.push((condition, Leaning::Either));
                pending.push((then, leaning));
                pending.push((otherwise, leaning));
            }
            Expr::Literal(_)
            | Expr::Bound(_)
            | Expr::This
            | Expr::OwnId
            | Expr::Sender
            | Expr::Table(_)
            | Expr::NextTable(_)
            | Expr::Input(_)
            | Expr::Context(_)
            | Expr::CausedBy(_)
            | Expr::CallerIs(_)
            | Expr::Field { .. }
            | Expr::Stamp { .. }
            | Expr::Unary(..)
            | Expr::Binary(..)
            | Expr::Many(..)
            | Expr::MakeRecord(_)
            | Expr::With { .. }
            | Expr::MakeMap(_)
            | Expr::Put { .. }
            | Expr::Variant { .. }
            | Expr::Match { .. }
            | Expr::Bind { .. }
            | Expr::Fold { .. }
            | Expr::Format { .. }
            | Expr::CronNext { .. }
            | Expr::Digest(_)
            | Expr::Calendar { .. } => pending.extend(one.parts().into_iter().map(|part| (part, Leaning::Either))),
        }
    }
    Ok(())
}

fn check_policy_names(app: &App, kind: Kind, who: &Who, what: &What) -> Result<Name, LoaderRefusal> {
    let record = match what {
        What::Moves { record, actions } => {
            must_declare(app.record(&record.0).is_some(), kind, &record.0, &record.0)?;
            for action in actions {
                action_of(app, kind, &record.0, &record.0, &action.0)?;
            }
            record.0.clone()
        }
        What::Reads { record, fields } => {
            let Some(declared) = app.record(&record.0) else {
                return refuse(kind, &record.0, Problem::Undeclared(record.0.clone()));
            };
            match fields {
                ReadFields::All => {}
                ReadFields::Only(names) => {
                    for field in names {
                        must_declare(declared.field(field).is_some(), kind, &record.0, field)?;
                    }
                }
            }
            record.0.clone()
        }
        What::ReadsOfApp(part) => part.name(),
        What::ChangesOfApp(change) => change.name(),
    };
    match who {
        Who::Caller(_) | Who::AgentOfKind(_) | Who::Owners => {}
        Who::Group(group) => must_declare(app.policy.groups.contains(&group.0), kind, &record, &group.0)?,
        Who::Role(role) => must_declare(app.policy.roles.contains(&role.0), kind, &record, &role.0)?,
        Who::ImportedApp(alias) => must_declare(app.import(alias).is_some(), kind, &record, alias)?,
    }
    Ok(record)
}

fn check_statement_condition(
    app: &App,
    statement: &Statement,
    record: &Name,
    condition: &Expr,
) -> Result<(), LoaderRefusal> {
    let site = Site {
        this: Some(record),
        context: true,
        ..Site::new(app, Kind::Policy, record)
    };
    let What::Moves { record: of, actions } = &statement.what else {
        return site.check(condition);
    };
    for action in actions {
        let input = app.action(&of.0, &action.0).map(|declared| &declared.input);
        Site { input, ..site }.check(condition)?;
    }
    Ok(())
}

fn names_in_type(ty: &Type) -> Vec<&Name> {
    let mut names = Vec::new();
    for part in ty.with_every_part() {
        match part {
            Type::Record(fields) => names.extend(fields.keys()),
            Type::Sum(variants) => names.extend(variants.keys()),
            Type::Bool
            | Type::Int
            | Type::Text
            | Type::Time
            | Type::Milliseconds
            | Type::Blob
            | Type::Bytes
            | Type::List(_)
            | Type::Set(_)
            | Type::Map(..)
            | Type::Id(_)
            | Type::ForeignId(_)
            | Type::User
            | Type::Principal => {}
        }
    }
    names
}

fn declared_names(app: &App) -> Vec<(Kind, &Name)> {
    let mut found: Vec<(Kind, &Name)> = Vec::new();
    for record in &app.records {
        let mut names = alloc::vec![&record.name];
        for field in &record.fields {
            names.push(&field.name);
            names.extend(names_in_type(&field.ty));
        }
        names.extend(record.superstates.iter().map(|superstate| &superstate.name));
        names.extend(record.alternate_ids.iter().map(|alternate| &alternate.name));
        found.extend(names.into_iter().map(|name| (Kind::Record, name)));
    }
    for action in &app.actions {
        found.push((Kind::Action, &action.name));
        for key in &action.input.keys {
            found.push((Kind::Action, &key.name));
            found.extend(names_in_type(&key.ty).into_iter().map(|name| (Kind::Action, name)));
        }
    }
    for rule in &app.rules {
        found.push((Kind::Rule, &rule.name));
        found.extend(rule.helper_facts.iter().map(|fact| (Kind::Rule, &fact.name)));
    }
    found.extend(app.timers.iter().map(|timer| (Kind::Timer, &timer.name)));
    found.extend(app.imports.iter().map(|import| (Kind::Message, &import.alias)));
    found.extend(
        app.integrations
            .iter()
            .filter_map(Integration::name)
            .map(|name| (Kind::Integration, name)),
    );
    found.extend(
        app.module_contracts
            .iter()
            .map(|contract| (Kind::ModuleContract, &contract.name)),
    );
    let policy = app.policy.groups.iter().chain(&app.policy.roles);
    found.extend(policy.map(|name| (Kind::Policy, name)));
    found
}

fn check_no_platform_name(app: &App) -> Result<(), LoaderRefusal> {
    for (kind, name) in declared_names(app) {
        let at = (kind, name);
        refuse_if(
            at,
            PLATFORM_HOOKS
                .iter()
                .chain(PLATFORM_TYPES.iter())
                .any(|word| name.as_str().eq_ignore_ascii_case(word)),
            Problem::NamesPlatform(name.clone()),
        )?;
    }
    Ok(())
}

fn check_no_kernel_value_in_spec(app: &App) -> Result<(), LoaderRefusal> {
    let kind = Kind::PrincipalAndCause;
    let problem = || Problem::SpecWritesKernelValue;
    for record in &app.records {
        for field in &record.fields {
            let holds_one = field
                .initial
                .as_ref()
                .is_some_and(|initial| initial.holds_kernel_value());
            refuse_if((kind, &record.name), holds_one, problem())?;
        }
    }
    for action in &app.actions {
        for key in &action.input.keys {
            let holds_one =
                matches!(&key.source, InputSource::Server(ServerSource::Spec(value)) if value.holds_kernel_value());
            refuse_if((kind, &action.name), holds_one, problem())?;
        }
    }
    for (within, expr) in every_expression(app) {
        let holds_one =
            subexpressions(expr).any(|current| matches!(current, Expr::Literal(value) if value.holds_kernel_value()));
        refuse_if((kind, within), holds_one, problem())?;
    }
    Ok(())
}
