//! The loader's checks of one app's IR, each kind in its turn (S-IR-04, S-IR-06).
//!
//! These only read the IR's typed lists. They compute no next record and no obligation, which is the
//! step's and the obligation builder's work. A bundle that fails any of them is refused at the first
//! such error with a typed reason, with no warning and no lenient mode. Line and column in the authored
//! file are the skin's to add (S-IR-02).
//!
//! What this can't see: whole records compared without a field being named, in a rule that reads text
//! the format function built. The IR's expressions carry no inferred types, and the skin's typechecker
//! holds those. Reads a reference makes at run time are the step's too: the types here say only that a
//! guard or effect can't name a record type outside its action's entity group (S-READ-01).

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::vec::Vec;

use temper_ir::errors::LimitReached;
use temper_ir::kinds::action::{Action, Effect, FollowOn, GrantChange, OutcomePaths, Sources, Target};
use temper_ir::kinds::converter::Converter;
use temper_ir::kinds::door::{
    Destination, Door, DoorMark, Endpoint, KeyHandle, PLATFORM_HOOKS, PLATFORM_TYPES, RESERVED_ROUTE_PREFIXES, Reach,
    Route,
};
use temper_ir::kinds::expr::{Expr, MatchArm};
use temper_ir::kinds::message::AppMessage;
use temper_ir::kinds::module::{ModuleContract, ModuleForm};
use temper_ir::kinds::policy::{Decision, Grantable, ReadFields, Statement, What, Who};
use temper_ir::kinds::principal::Cause;
use temper_ir::kinds::record::{
    Field, KERNEL_COMMIT_ACTION, OUTSIDE_BLOB_FIELD, OUTSIDE_CHANGE_FIELD, OUTSIDE_CHANGE_RECORD, Record, STAMP_NAMES,
};
use temper_ir::kinds::rule::{Rule, RuleForm};
use temper_ir::kinds::timer::{Timer, TimerWhen};
use temper_ir::kinds::{App, BundleLimit, KINDS, Kind};
use temper_ir::limits::{DepthLeft, Milliseconds, RECURSION};
use temper_ir::schema::{InputSchema, InputSource, ServerSource};
use temper_ir::sorted::SortedMap;
use temper_ir::values::{ERASED_VALUE, Name, Type};
use temper_step::interpret::connective_parts;
use temper_step::interpret::reads_and_writes::follow_on_exprs;

use crate::obligation::{aggregate_form, counts_records};

pub mod raising;

pub mod sheet_reads;

/// What the host allows, handed in by whatever runs the loader, since each limit is read from one
/// place and a loader that kept its own would be a second copy (C-04).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ceilings {
    /// How long a destination may declare its calls take.
    pub destination_deadline: Milliseconds,
}

/// Why a bundle is refused: the kind whose check refused it, the declaration, and what is wrong.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoaderRefusal {
    pub kind: Kind,
    pub within: Name,
    pub problem: Problem,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    /// Two declarations share this name.
    Repeated(Name),
    /// This is named here and declared nowhere.
    Undeclared(Name),
    /// A field takes the name of a time the kernel keeps on every record.
    FieldTakesStampName(Name),
    /// A record takes the name of the type the kernel journals its outside changes under.
    RecordTakesKernelName(Name),
    /// A declaration takes a name only the kernel writes or knows.
    DeclaresKernelName(Name),
    /// A declaration names a hook or a type of the platform's (S-AUTH-03).
    NamesPlatform(Name),
    /// A route claims a prefix reserved for the platform (S-AUTH-03).
    ClaimsReservedRoute(Name),
    /// A record's status mark names a field that is not a payload-free sum.
    StatusNotPayloadFree(Name),
    /// A personal field names an owner that is not a user field.
    PersonalOwnerNotAUser(Name),
    /// A personal field's type does not include the library's erased value (S-LOG-08).
    PersonalFieldCannotBeErased(Name),
    /// A field that keeps a text form holds no number, the only values the JSON table gives one to.
    TextFormOnNoNumber(Name),
    /// A statement about a part of the app, or about a change to it, holds a condition, and it has no record to read one
    /// against.
    ConditionOnAppPart,
    /// A list's element owners are not a list of users, or the field they own is no list.
    ElementOwnersNotListsOfUsers(Name),
    /// A sealed field names nothing that can destroy its key.
    NothingDestroysItsKey(Name),
    /// An alternate id with no field.
    EmptyAlternateId(Name),
    /// A record type owns itself, by any number of steps.
    OwnershipCycle(Name),
    /// A field's initial value is not of its type.
    InitialNotOfItsType(Name),
    /// A blob field's size budget names a field that is not a blob.
    SizeBudgetOnNonBlob(Name),
    /// An action on an existing record lists no status it may start from.
    NoSourceStatus,
    /// A key a caller gives holds a value only the kernel knows.
    CallerKeyHoldsServerValue(Name),
    /// A key a caller gives takes the name of a server-derived field.
    CallerKeyNamesServerField(Name),
    /// A server-derived key's source can't give its declared type.
    ServerSourceNotOfItsType(Name),
    /// A guard or a rule has no sentence.
    NoSentence,
    /// This record type or action is outside the actor's entity group.
    OutsideItsActor(Name),
    /// The records after the move are read outside a step rule.
    NextStateOutsideAStepRule(Name),
    /// `This` is read where there is no one record to read.
    NoRecordHere,
    /// What the kernel hands a move is read outside a move.
    ContextOutsideAMove,
    /// A move's own id is read other than in a make's id (S-IR-02, S-WORK-05, decision 164 (s)) or, as it is, in a
    /// module call's input: in a message's input too, whose receiver reads its sender instead (decision 191 (j)).
    OwnIdOutsideAMakesId,
    /// A make of the sender's own type under the sender's own id, which names the sender itself: the sender's own id
    /// names a record of another type (S-WORK-05, decision 164 (s)).
    MakesItselfUnderItsOwnId(Name),
    /// A make of this record type under an id that is not the maker's own, `Expr::OwnId` as it is: an id a field or the
    /// input holds, or one built from text, which the step would have to parse at run time. A make's id is typed, the
    /// maker's own or one the kernel mints (S-IR-02, S-IR-05, S-WORK-05, decision 191 (p)).
    MadeIdNotOwnOrMinted(Name),
    /// A move's sender is read other than in a move a message caused, after the guard's `by_message` link: by a move
    /// that is no message's receiver, by one a request, a timer, an intent or how a message ended could start, by a
    /// published action, which another app may message, or outside a move (S-IR-02, S-WORK-05, decision 191 (j)).
    SenderOutsideAMessage,
    /// A message to the move's sender runs an action of this record type, and a record of another type sends this move
    /// its message, so the answer would name an action its sender has none of (decision 191 (j)).
    AnswersItsSenderAsAnotherType(Name),
    /// A guard or a statement's condition reads this agent kind where its being true stops a move or could. It reads
    /// false for a caller whose kind is unknown, so that caller would get past what stops one of this kind.
    AgentKindReadStops(Name),
    /// No binder holds this name.
    Unbound(Name),
    /// A rule reads what one of the library's opaque functions built: format's text, a digest or a
    /// calendar part.
    RuleReadsFormatText,
    /// A rule counts records outside the closed set of aggregate forms. See [`Problem::suggestion`].
    CountOutsideTheAggregateForms,
    /// An action declared opening runs from the type's blank record, and this field has no initial value.
    OpeningWithNoBlankValue(Name),
    /// A follow-on gives a server-derived key of what it starts.
    FollowOnGivesServerKey(Name),
    /// A follow-on leaves out a key the caller gives of what it starts.
    FollowOnLeavesKeyOut(Name),
    /// A server-derived field takes a value a caller could choose.
    ServerFieldFromCaller(Name),
    /// A new record's move leaves this field with no value and no initial value.
    FieldLeftUnset(Name),
    /// An effect spawns a type no parent owns.
    SpawnsNonChild(Name),
    /// A leads-to outline on a rule that is not a liveness rule.
    OutlineOutsideLiveness,
    /// A destination's deadline is zero.
    NoDeadline,
    /// A destination's deadline is over the host's ceiling.
    DeadlineOverCeiling,
    /// A destination says how long its target keeps keys it does not honour.
    KeepsKeysItDoesNotHonour,
    /// A destination does not fix its host.
    HostNotFixed,
    /// A destination's path prefix is not a plain absolute path.
    PathPrefixNotFixed,
    /// A route's path is not a plain absolute path.
    RoutePathNotPlain,
    /// Two routes share one path, so what reaches it could run under either's verifier and action. This names
    /// the first.
    TwoRoutesOnOnePath(Name),
    /// This name is a key handle's and not what it is used as, or the other way round.
    WrongKindOfDoor(Name),
    /// A move hands this personal field's value to this door, whose destination is not declared to carry personal data
    /// (S-LOG-08).
    PersonalValueByAnUndeclaredDoor { action: Name, field: Name },
    /// A calling module's contract names a streamed destination (S-DOOR-13).
    StreamedInCallingContract(Name),
    /// A spec writes a value only the kernel knows.
    SpecWritesKernelValue,
    /// A statement names an action of another record type.
    ActionOfAnotherRecord(Name),
    /// A make names this, which is no root record type: a child is spawned in its group (S-COMMIT-01, decision 146).
    MakesNoRootRecord(Name),
    /// A make's action is this, which is no initial action of the type it makes, an opening one included.
    MakesByNoInitialAction(Name),
    /// A follow-on's statuses stand last, or right before more of them, so no follow-on is theirs (S-IR-04).
    StatusesBeforeNoFollowOn,
    /// A follow-on's statuses are none, out of their order, or repeated, so they are no one set (S-IR-04).
    StatusesNotOneSet,
    /// A condition on what a value holds stands before no message to the record that variant's payload names, read by
    /// a match on that same value with that one arm, so no message if any is its own (S-IR-04, decision 146).
    HoldsBeforeNoMessage,
    /// A timer is declared on a status of this child type, whose records share their parent's actor and its timers, and
    /// whose status a parent's move may change (S-WORK-01).
    StatusTimerOnAChild(Name),
    /// A timer on a status fires this move, which can't start in that status, so its fire would always be refused.
    FiresFromAnotherStatus(Name),
    /// A follow-on arms or cancels this timer, which is declared on a status, so only the step arms and cancels it
    /// (S-WORK-01, decision 191 (p) item 4).
    ArmsATimerOnAStatus(Name),
    /// A converter writes this, the status of a record type with a timer on a status: a conversion leaves nothing for
    /// later, so a record it moved into or out of that status would keep the wrong timers (S-EVOLVE-03, S-WORK-01).
    ConvertsATimedStatus(Name),
    /// A declaration nests past the limit.
    Limit(LimitReached),
}

impl Problem {
    /// What to do instead, where a refusal has one thing to suggest (S-VERIFY-03).
    pub const fn suggestion(&self) -> Option<&'static str> {
        if matches!(self, Problem::CountOutsideTheAggregateForms) {
            return Some("keep a count by message, or read it from an index");
        }
        None
    }
}

/// Reads every kind in its turn. A later kind's check may rest on an earlier one's: an action's on its
/// record type having a status field and no ownership cycle.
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
        Kind::Door => check_doors(app, ceilings),
        Kind::ModuleContract => check_module_contracts(app),
        Kind::Converter => check_converters(app),
        Kind::Policy => check_policy(app),
        Kind::PrincipalAndCause => {
            check_no_kernel_name(app)?;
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

fn refuse_if(when: bool, kind: Kind, within: &Name, problem: Problem) -> Result<(), LoaderRefusal> {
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

/// The action this record type declares under this name. An action is named by its record type and its name, so a name
/// no type declares is undeclared, and one only other types declare is an action of another record (S-IR-05).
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

/// The action this record type, of the actor `from` is in, declares under this name: what moves the record of that type
/// a follow-on or a fire names. A name no type of that actor declares is outside its actor.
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
    refuse_if(!found, kind, within, Problem::Undeclared(name.clone()))
}

fn must_have_sentence(blank: bool, kind: Kind, within: &Name) -> Result<(), LoaderRefusal> {
    refuse_if(blank, kind, within, Problem::NoSentence)
}

/// A type names only record types and imports this bundle declares.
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

// ---- expressions ----

/// Which tables an expression may read.
#[derive(Clone, Copy)]
enum Tables<'a> {
    None,
    /// The entity group of this record type: a guard or effect sees only its own actor.
    GroupOf(&'a Name),
    /// Any: a rule that is a pure value over the generated tables.
    Any,
}

/// Where an expression sits, which says what it may read.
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
    /// In a make's id, or as it is in a module call's input, the places a move's own id may be read.
    own_id: bool,
    /// In a move a message caused, past its guard's `by_message` link, the one place its sender may be read.
    sender: bool,
    /// In a rule: what the format function's text reached, which a rule may not read.
    format_text: Option<&'a FormatText<'a>>,
    /// In a converter: field reads name the old version's fields.
    reads_old_version: bool,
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

    /// A field read is held to the same actor as a table read, since a reference can hold a record of
    /// any type. Where no table is in reach, only the one record `This` reads is.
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

    fn check_with_bound(&self, expr: &Expr, bound: &Name) -> Result<(), LoaderRefusal> {
        walk(expr, self, &mut alloc::vec![bound], DepthLeft::of(RECURSION))
    }
}

/// Checks one expression and everything inside it against what its site may read.
fn walk<'e>(expr: &'e Expr, site: &Site<'_>, scope: &mut Vec<&'e Name>, depth: DepthLeft) -> Result<(), LoaderRefusal> {
    let below = match depth.deeper() {
        Ok(below) => below,
        Err(reached) => return site.refuse(Problem::Limit(reached)),
    };
    match expr {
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
        // A first move's own id is the one it makes its record under, so a first move may read it too.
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
            let declared = site.input.is_some_and(|schema| schema.key(key).is_some());
            must_declare(declared, site.kind, site.within, key)?;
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

/// Every expression an app's declarations hold, with the declaration that holds it, for what holds of
/// each whatever site it sits in.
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

/// The record a statement is about, if it is about one: only such a statement can hold a condition.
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
        RuleForm::Liveness { when, leads_to } => {
            found.push(when);
            found.push(leads_to);
        }
        // It says who may do what in the policy's own typed terms, and holds no expression.
        RuleForm::Policy { .. } => {}
    }
    found.extend(rule.helper_facts.iter().map(|fact| &fact.holds));
    found.extend(rule.proof_steps.iter().map(|step| &step.claim));
    found.extend(rule.leads_to_outline.iter());
    found
}

// ---- format's text ----

/// Where text the library's format function built can reach, through effects, follow-on inputs and
/// converters: the fields that may hold it, by type and name, and the inputs, by action and key. This
/// errs on the side of refusal: an expression that reads such text at all counts as holding it.
#[derive(Default)]
struct FormatText<'a> {
    fields: BTreeSet<(&'a Name, &'a Name)>,
    /// Each input that may hold such text, by its action's record type, the action's name and its key: one name may name
    /// a move of each type (decision 191 (o); DST findings 197).
    inputs: BTreeSet<(&'a Name, &'a Name, &'a Name)>,
}

impl<'a> FormatText<'a> {
    /// Each pass can only add, and there are only so many fields and keys.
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
                        self.fields.insert((target_record(action, on), field));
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
                } => Some(((target_record(action, on), target), input)),
                FollowOn::Message {
                    record, action, input, ..
                }
                | FollowOn::Make {
                    record, action, input, ..
                } => Some(((record, action), input)),
                FollowOn::ArmTimer { timer, input } => {
                    app.timer(timer).map(|timer| ((&timer.record, &timer.fires), input))
                }
                // What leaves the app, and what comes back from outside it, is not this app's format text.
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

    /// What a converter writes is a stored record's field like any other. It reads the old version's
    /// fields, which go by name, so a name that held such text there counts here too, and it has no input.
    fn follow_converter(&mut self, converter: &'a Converter) {
        for (field, value) in &converter.fields {
            if self.holds_text(None, value) {
                self.fields.insert((&converter.record, field));
            }
        }
    }

    /// Whether this expression may hold such text, read in this action's move, by its type and name: none for a converter,
    /// which takes no input.
    fn holds_text(&self, action: Option<(&Name, &Name)>, expr: &Expr) -> bool {
        let mut pending = alloc::vec![expr];
        while let Some(current) = pending.pop() {
            if matches!(current, Expr::Format { .. } | Expr::Digest(_) | Expr::Calendar { .. }) {
                return true;
            }
            if let Expr::Field { record, field, .. } = current
                && self.fields.contains(&(record, field))
            {
                return true;
            }
            if let Expr::Input(key) = current
                && let Some((record, name)) = action
                && self.inputs.contains(&(record, name, key))
            {
                return true;
            }
            pending.extend(current.parts());
        }
        false
    }
}

fn target_record<'a>(action: &'a Action, on: &'a Target) -> &'a Name {
    match on {
        Target::This => &action.record,
        Target::Child { record, .. } => record,
    }
}

// ---- Record ----

fn check_records(app: &App) -> Result<(), LoaderRefusal> {
    let kind = Kind::Record;
    no_repeats(kind, app.records.iter().map(|record| &record.name))?;
    for record in &app.records {
        refuse_if(
            record.name == *OUTSIDE_CHANGE_RECORD,
            kind,
            &record.name,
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
                alternate.fields.is_empty(),
                kind,
                &record.name,
                Problem::EmptyAlternateId(alternate.name.clone()),
            )?;
            for field in &alternate.fields {
                must_declare(record.field(field).is_some(), kind, &record.name, field)?;
            }
        }
        check_owner(app, record)?;
    }
    for limit in &app.limits {
        if let BundleLimit::BlobSize { record, field, .. } = limit {
            check_blob_size(app, record, field)?;
        }
    }
    Ok(())
}

fn check_field_marks(app: &App, record: &Record, field: &Field) -> Result<(), LoaderRefusal> {
    let kind = Kind::Record;
    refuse_if(
        STAMP_NAMES.contains(&field.name.as_str()),
        kind,
        &record.name,
        Problem::FieldTakesStampName(field.name.clone()),
    )?;
    check_type(app, &field.ty, kind, &record.name)?;
    if let Some(owner) = &field.personal_to {
        let Some(owner_field) = record.field(owner) else {
            return refuse(kind, &record.name, Problem::Undeclared(owner.clone()));
        };
        refuse_if(
            owner_field.ty != Type::User,
            kind,
            &record.name,
            Problem::PersonalOwnerNotAUser(owner.clone()),
        )?;
        refuse_if(
            !field.ty.includes_erased_value(),
            kind,
            &record.name,
            Problem::PersonalFieldCannotBeErased(field.name.clone()),
        )?;
    }
    if let Some(owners) = &field.elements_owned_by {
        let Some(owners_field) = record.field(owners) else {
            return refuse(kind, &record.name, Problem::Undeclared(owners.clone()));
        };
        let both_lists =
            matches!(&field.ty, Type::List(_)) && matches!(&owners_field.ty, Type::List(item) if **item == Type::User);
        refuse_if(
            !both_lists,
            kind,
            &record.name,
            Problem::ElementOwnersNotListsOfUsers(owners.clone()),
        )?;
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
            let Some(owner_field) = record.field(owner) else {
                return refuse(kind, &record.name, Problem::Undeclared(owner.clone()));
            };
            refuse_if(
                owner_field.ty != Type::User,
                kind,
                &record.name,
                Problem::PersonalOwnerNotAUser(owner.clone()),
            )?;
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

/// A sealed field's key has something that destroys it, and a move that does is one of this record's.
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
            !destroyed_otherwise,
            kind,
            &record.name,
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
        !status.ty.is_payload_free_sum(),
        kind,
        &record.name,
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
    // A walk up from here that has met every type and still has an owner has gone round.
    let mut current = parent;
    for _ in &app.records {
        match app.record(current).and_then(|found| found.parent.as_ref()) {
            Some(next) => current = next,
            None => return Ok(()),
        }
    }
    refuse(kind, &record.name, Problem::OwnershipCycle(record.name.clone()))
}

fn check_blob_size(app: &App, record: &Name, field: &Name) -> Result<(), LoaderRefusal> {
    let kind = Kind::Record;
    let Some(declared) = app.record(record) else {
        return refuse(kind, record, Problem::Undeclared(record.clone()));
    };
    let Some(blob) = declared.field(field) else {
        return refuse(kind, record, Problem::Undeclared(field.clone()));
    };
    refuse_if(
        blob.ty != Type::Blob,
        kind,
        record,
        Problem::SizeBudgetOnNonBlob(field.clone()),
    )
}

// ---- Action ----

fn check_actions(app: &App) -> Result<(), LoaderRefusal> {
    let kind = Kind::Action;
    // An action is named by its record type and its name, so only one type declaring one name twice is a repeat
    // (S-IR-05, decision 191 (o)). Another app names a published one by its name alone (S-TENANT-02), so a name is
    // published once.
    let mut seen = BTreeSet::new();
    for action in &app.actions {
        if !seen.insert((&action.record, &action.name)) {
            return refuse(kind, &action.name, Problem::Repeated(action.name.clone()));
        }
    }
    no_repeats(
        kind,
        app.actions
            .iter()
            .filter(|action| action.published)
            .map(|action| &action.name),
    )?;
    // Every action's own record type is declared before any form that names an action by its type and its name is read,
    // so an action on an undeclared type is refused as that, and not as a form elsewhere that names it under the type it
    // lost (S-IR-05).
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
        // A first move's record does not exist yet, so there is nothing for `This` to read.
        let this = match &action.sources {
            Sources::Absent => None,
            Sources::Statuses(_) | Sources::Opening(_) => Some(&action.record),
        };
        let site = Site {
            this,
            tables: Tables::GroupOf(&action.record),
            input: Some(&action.input),
            context: true,
            ..Site::new(app, kind, &action.name)
        };
        // Only a move a message caused has a sender, so the guard reads it only past the link that says the move is one.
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

/// Where this action's guard first says that a message caused its move, if every move of it is one a message of this app
/// caused (decision 191 (j)): a link that is `by_message` alone stops a request, a timer, an intent, a module's or an
/// effect's answer, and no follow-on of the app takes this action as a path, since how a message ended runs as a message
/// too and was sent by none. A published action may be messaged by another app, whose record no id of this one names,
/// and an action no message of this app names is no message's receiver.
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
        match one {
            // An action is named by its record type and its name (S-IR-05).
            FollowOn::Message {
                record, action: target, ..
            }
            | FollowOn::Make {
                record, action: target, ..
            } => {
                messaged |= *record == action.record && *target == action.name;
            }
            FollowOn::Intent { .. }
            | FollowOn::ToOtherApp(_)
            | FollowOn::ArmTimer { .. }
            | FollowOn::CancelTimer { .. }
            | FollowOn::OutsideCall { .. }
            | FollowOn::ModuleCall { .. }
            | FollowOn::Grant(_)
            | FollowOn::WhenLeft { .. }
            | FollowOn::WhenHolds { .. } => {}
        }
        // A path is an action of its sender's own record type.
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

/// Whether a follow-on's outcome goes on to this action: one of its paths, or one of a module call's candidates.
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

/// Does this expression read the move's sender anywhere inside it?
fn reads_the_sender(expr: &Expr) -> bool {
    let mut pending = alloc::vec![expr];
    while let Some(current) = pending.pop() {
        if *current == Expr::Sender {
            return true;
        }
        pending.extend(current.parts());
    }
    false
}

/// The record types whose moves message this action, by a message or a make, each of which is a sender it may have.
fn sender_types<'a>(app: &'a App, action: &'a Action) -> impl Iterator<Item = &'a Name> {
    app.actions.iter().filter_map(move |sender| {
        let sends = sender.follow_ons.iter().any(|one| match one {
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
        });
        sends.then_some(&sender.record)
    })
}

/// Each condition on a follow-on stands right before the follow-on it is for, which is no condition itself, so a
/// follow-on stands under one at most (S-IR-04, S-WORK-01): a `WhenLeft` names its record's statuses, as one set in
/// their order, and a `WhenHolds` stands before a message whose receiver is the payload of that variant of that same
/// value, read by a match with that one arm, so the message is read only where the condition holds.
fn check_conditions(action: &Action, record: &Record) -> Result<(), LoaderRefusal> {
    let kind = Kind::Action;
    for (at, follow_on) in action.follow_ons.iter().enumerate() {
        let next = action.follow_ons.get(at.saturating_add(1));
        let statuses = match follow_on {
            FollowOn::WhenLeft { statuses } => statuses,
            FollowOn::WhenHolds { of, variant } => {
                refuse_if(
                    !next.is_some_and(|next| is_a_message_if_any(next, of, variant)),
                    kind,
                    &action.name,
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
            next.is_none_or(|next| matches!(next, FollowOn::WhenLeft { .. } | FollowOn::WhenHolds { .. })),
            kind,
            &action.name,
            Problem::StatusesBeforeNoFollowOn,
        )?;
        let one_set = !statuses.is_empty()
            && statuses
                .iter()
                .zip(statuses.iter().skip(1))
                .all(|(one, next)| one < next);
        refuse_if(!one_set, kind, &action.name, Problem::StatusesNotOneSet)?;
        for status in statuses {
            let declared = record.statuses().is_some_and(|all| all.contains_key(status));
            must_declare(declared, kind, &action.name, status)?;
        }
    }
    Ok(())
}

/// Whether this follow-on is a message to the record the payload of this variant of this value names: its receiver
/// a match on that same value with one arm, of that variant, giving what it binds. Any other follow-on is none.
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
        Sources::Absent => return Ok(()),
        Sources::Statuses(from) | Sources::Opening(from) => from,
    };
    refuse_if(from.is_empty(), kind, &action.name, Problem::NoSourceStatus)?;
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

/// The schema is closed by its type. What the loader adds is what a declared key may be: a caller gives
/// no stored bytes' hash, no principal and no server-derived field's value, and a server-derived key
/// has the type its source gives (S-IR-06).
fn check_input_schema(app: &App, action: &Action, record: &Record) -> Result<(), LoaderRefusal> {
    let kind = Kind::Action;
    no_repeats(kind, action.input.keys.iter().map(|key| &key.name))?;
    for key in &action.input.keys {
        check_type(app, &key.ty, kind, &action.name)?;
        match &key.source {
            InputSource::Caller => {
                refuse_if(
                    key.ty.holds_server_only_value(),
                    kind,
                    &action.name,
                    Problem::CallerKeyHoldsServerValue(key.name.clone()),
                )?;
                refuse_if(
                    record.field(&key.name).is_some_and(|field| field.server_derived),
                    kind,
                    &action.name,
                    Problem::CallerKeyNamesServerField(key.name.clone()),
                )?;
            }
            InputSource::Server(source) => refuse_if(
                !source.gives(&key.ty),
                kind,
                &action.name,
                Problem::ServerSourceNotOfItsType(key.name.clone()),
            )?,
        }
    }
    Ok(())
}

fn check_effects(app: &App, action: &Action, record: &Record, site: &Site<'_>) -> Result<(), LoaderRefusal> {
    let kind = Kind::Action;
    let mut set_here: Vec<(&Target, &Name)> = Vec::new();
    for effect in &action.effects {
        match effect {
            Effect::Set { on, field, value } => {
                let written = check_target(app, action, on, site)?;
                let Some(declared) = written.field(field) else {
                    return refuse(kind, &action.name, Problem::Undeclared(field.clone()));
                };
                // Every effect reads the state before the move, so one field has one value.
                refuse_if(
                    set_here.contains(&(on, field)),
                    kind,
                    &action.name,
                    Problem::Repeated(field.clone()),
                )?;
                set_here.push((on, field));
                check_field_value(app, action, declared, value)?;
                site.check(value)?;
            }
            Effect::Spawn {
                record: spawned,
                id,
                fields,
            } => {
                check_spawn(app, action, spawned, fields)?;
                site.check(id)?;
                for value in fields.values() {
                    site.check(value)?;
                }
            }
        }
    }
    if matches!(action.sources, Sources::Absent) {
        for field in record.fields.iter().filter(|field| field.initial.is_none()) {
            let is_set = set_here
                .iter()
                .any(|(on, name)| matches!(on, Target::This) && *name == &field.name);
            refuse_if(!is_set, kind, &action.name, Problem::FieldLeftUnset(field.name.clone()))?;
        }
    }
    Ok(())
}

/// A target is the move's own record or a child type of its entity group, and says which record type
/// is written.
fn check_target<'a>(app: &'a App, action: &Action, on: &Target, site: &Site<'_>) -> Result<&'a Record, LoaderRefusal> {
    let kind = Kind::Action;
    let written = match on {
        Target::This => &action.record,
        Target::Child { record, id } => {
            refuse_if(
                !app.same_group(&action.record, record),
                kind,
                &action.name,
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
    fields: &SortedMap<Name, Expr>,
) -> Result<(), LoaderRefusal> {
    let kind = Kind::Action;
    let Some(record) = app.record(spawned) else {
        return refuse(kind, &action.name, Problem::Undeclared(spawned.clone()));
    };
    refuse_if(
        record.parent.is_none(),
        kind,
        &action.name,
        Problem::SpawnsNonChild(spawned.clone()),
    )?;
    refuse_if(
        !app.same_group(&action.record, spawned),
        kind,
        &action.name,
        Problem::OutsideItsActor(spawned.clone()),
    )?;
    for (name, value) in fields {
        let Some(field) = record.field(name) else {
            return refuse(kind, &action.name, Problem::Undeclared(name.clone()));
        };
        check_field_value(app, action, field, value)?;
    }
    for field in record.fields.iter().filter(|field| field.initial.is_none()) {
        refuse_if(
            !fields.contains_key(&field.name),
            kind,
            &action.name,
            Problem::FieldLeftUnset(field.name.clone()),
        )?;
    }
    Ok(())
}

/// A server-derived field takes its value only from the verified principal, the commit's time, the
/// spec or stored bytes, so nothing a caller could choose may reach it: no key a caller gives, and no
/// field a caller's key could have reached (S-IR-06).
fn check_field_value(app: &App, action: &Action, field: &Field, value: &Expr) -> Result<(), LoaderRefusal> {
    if !field.server_derived {
        return Ok(());
    }
    let mut pending = alloc::vec![value];
    while let Some(current) = pending.pop() {
        let mut from_caller = false;
        if let Expr::Input(key) = current {
            let declared = action.input.key(key);
            from_caller = declared.is_some_and(|found| matches!(found.source, InputSource::Caller));
        }
        if let Expr::Field {
            record, field: read, ..
        } = current
        {
            let derived = app.record(record).and_then(|found| found.field(read));
            from_caller = !derived.is_some_and(|read_field| read_field.server_derived);
        }
        if from_caller {
            return refuse(
                Kind::Action,
                &action.name,
                Problem::ServerFieldFromCaller(field.name.clone()),
            );
        }
        pending.extend(current.parts());
    }
    Ok(())
}

fn check_follow_on(app: &App, action: &Action, follow_on: &FollowOn, site: &Site<'_>) -> Result<(), LoaderRefusal> {
    let kind = Kind::Action;
    match follow_on {
        FollowOn::Intent {
            action: target,
            on,
            input,
        } => {
            let on = target_record(action, on);
            action_in_actor(app, kind, &action.name, (&action.record, on), target)?;
            refuse_if(
                !app.same_group(&action.record, on),
                kind,
                &action.name,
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
            // An answer to the sender runs an action of the sender's own type, whichever record sent this move its message,
            // however the receiver is read: the sender itself, or a branch or an option that may hold it.
            if reads_the_sender(to) {
                let other = sender_types(app, action).find(|sender| *sender != record);
                refuse_if(
                    other.is_some(),
                    kind,
                    &action.name,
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
                is_on_a_status(app, timer),
                kind,
                &action.name,
                Problem::ArmsATimerOnAStatus(timer.clone()),
            )?;
            refuse_if(
                !app.same_group(&action.record, &declared.record),
                kind,
                &action.name,
                Problem::OutsideItsActor(timer.clone()),
            )?;
            check_action_input(app, action, (&declared.record, &declared.fires), input)?;
        }
        FollowOn::CancelTimer { timer } => {
            must_declare(app.timer(timer).is_some(), kind, &action.name, timer)?;
            refuse_if(
                is_on_a_status(app, timer),
                kind,
                &action.name,
                Problem::ArmsATimerOnAStatus(timer.clone()),
            )?;
        }
        FollowOn::OutsideCall { destination, paths, .. } => {
            check_destination_named(app, Kind::Action, &action.name, destination)?;
            check_paths(app, action, paths)?;
        }
        FollowOn::ModuleCall { module, paths, .. } => {
            let declared = app.module_contracts.iter().any(|contract| contract.name == *module);
            must_declare(declared, kind, &action.name, module)?;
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
            refuse_if(
                made.parent.is_some(),
                kind,
                &action.name,
                Problem::MakesNoRootRecord(record.clone()),
            )?;
            // A make's id is one the kernel mints, or the maker's own as it is (decisions 174 and 191 (p)).
            if let Some(id) = id {
                refuse_if(
                    !is_the_own_id(id),
                    kind,
                    &action.name,
                    Problem::MadeIdNotOwnOrMinted(record.clone()),
                )?;
                refuse_if(
                    *record == action.record,
                    kind,
                    &action.name,
                    Problem::MakesItselfUnderItsOwnId(record.clone()),
                )?;
            }
            let first = action_of(app, kind, &action.name, record, target)?;
            refuse_if(
                !matches!(first.sources, Sources::Absent),
                kind,
                &action.name,
                Problem::MakesByNoInitialAction(target.clone()),
            )?;
            check_action_input(app, action, (record, target), input)?;
            check_paths(app, action, paths)?;
        }
        // A condition is the action's to check, with the follow-on it is for, and what it reads is checked below.
        FollowOn::WhenLeft { .. } | FollowOn::WhenHolds { .. } => {}
    }
    // A move reads its own id only in a make's id (S-IR-02, S-WORK-05, decision 164 (s)) and, as it is, in a module
    // call's input (S-MODULE-04, decision 193 (a)), and never in a message's input, whose receiver reads its sender
    // from the kernel (decision 191 (j)).
    let (made_under, module_input) = match follow_on {
        FollowOn::Make { id, .. } => (id.as_ref(), None),
        FollowOn::ModuleCall { input, .. } => (None, Some(input)),
        FollowOn::Message { .. }
        | FollowOn::Intent { .. }
        | FollowOn::ToOtherApp(_)
        | FollowOn::ArmTimer { .. }
        | FollowOn::CancelTimer { .. }
        | FollowOn::OutsideCall { .. }
        | FollowOn::Grant(_)
        | FollowOn::WhenLeft { .. }
        | FollowOn::WhenHolds { .. } => (None, None),
    };
    let own = Site { own_id: true, ..*site };
    for expr in follow_on_exprs(follow_on) {
        if made_under.is_some_and(|id| core::ptr::eq(id, expr)) {
            own.check(expr)?;
        } else if module_input.is_some_and(|input| core::ptr::eq(input, expr)) {
            check_module_input(site, &own, expr)?;
        } else {
            site.check(expr)?;
        }
    }
    Ok(())
}

/// Is this the move's own id, as the move reads it, and nothing more: no text of it, and no expression around it?
const fn is_the_own_id(expr: &Expr) -> bool {
    matches!(expr, Expr::OwnId)
}

/// A module call's input reads the move's own id only as it is: the whole input, or one whole field of the record it
/// is. Anywhere else in it, inside an operator included, the own id is refused as it is everywhere but a make's id.
/// Each field is walked at the depth and in the scope the record's own walk gives it, so no bound loosens. Any other
/// input, whatever its case, is checked whole where the own id is refused.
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

/// A follow-on gives exactly the keys a caller would, so it may leave out an optional one: its target's
/// schema is as closed for it.
fn check_action_input(
    app: &App,
    action: &Action,
    (record, target): (&Name, &Name),
    input: &SortedMap<Name, Expr>,
) -> Result<(), LoaderRefusal> {
    let kind = Kind::Action;
    let Some(declared) = app.action(record, target) else {
        return refuse(kind, &action.name, Problem::Undeclared(target.clone()));
    };
    for key in input.keys() {
        let Some(found) = declared.input.key(key) else {
            return refuse(kind, &action.name, Problem::Undeclared(key.clone()));
        };
        refuse_if(
            matches!(found.source, InputSource::Server(_)),
            kind,
            &action.name,
            Problem::FollowOnGivesServerKey(key.clone()),
        )?;
    }
    for key in &declared.input.keys {
        refuse_if(
            matches!(key.source, InputSource::Caller)
                && !input.contains_key(&key.name)
                && key.ty.left_out_value().is_none(),
            kind,
            &action.name,
            Problem::FollowOnLeavesKeyOut(key.name.clone()),
        )?;
    }
    Ok(())
}

/// Each path's move moves the record the sender's move moved, so it is an action of the sender's own record type.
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
    match app.door(name) {
        None => refuse(kind, within, Problem::Undeclared(name.clone())),
        Some(Door::Destination(_)) => Ok(()),
        Some(Door::Route(_) | Door::KeyHandle(_) | Door::Mark(_)) => {
            refuse(kind, within, Problem::WrongKindOfDoor(name.clone()))
        }
    }
}

// ---- Rule ----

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
            RuleForm::SingleRecord { record, .. } => {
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
            !rule.leads_to_outline.is_empty() && !matches!(rule.form, RuleForm::Liveness { .. }),
            kind,
            &rule.name,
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

/// A rule counts records only through the closed aggregate forms (S-IR-04, S-VERIFY-03). Inside a form, a
/// condition's own reads are held to the same.
fn check_counts(expr: &Expr, rule: &Name) -> Result<(), LoaderRefusal> {
    let mut pending = alloc::vec![expr];
    while let Some(current) = pending.pop() {
        refuse_if(
            counts_records(current) && aggregate_form(current).is_none(),
            Kind::Rule,
            rule,
            Problem::CountOutsideTheAggregateForms,
        )?;
        pending.extend(current.parts());
    }
    Ok(())
}

// ---- Timer ----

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
    // A timer on a status is on one of a root record type's own statuses before anything is asked of what it fires.
    if let TimerWhen::WhileIn { status, .. } = &timer.when {
        status_timer_is_placed(app, timer, status)?;
    }
    // A fire moves the record its arming moved, so what it fires is an action of the timer's own record type.
    let fires = action_in_actor(app, kind, &timer.name, (&timer.record, &timer.record), &timer.fires)?;
    match &timer.when {
        TimerWhen::Wait { after } => Site {
            this: Some(&timer.record),
            tables: Tables::GroupOf(&timer.record),
            context: true,
            ..Site::new(app, kind, &timer.name)
        }
        .check(after),
        TimerWhen::Cron { .. } => Ok(()),
        TimerWhen::WhileIn { status, after } => {
            check_status_timer(app, timer, fires, status)?;
            Site {
                this: Some(&timer.record),
                tables: Tables::GroupOf(&timer.record),
                context: true,
                ..Site::new(app, kind, &timer.name)
            }
            .check(after)
        }
    }
}

/// A timer on a status is on a root record type, and on one of that type's own statuses (S-WORK-01).
fn status_timer_is_placed(app: &App, timer: &Timer, status: &Name) -> Result<(), LoaderRefusal> {
    let kind = Kind::Timer;
    let Some(record) = app.record(&timer.record) else {
        return refuse(kind, &timer.name, Problem::Undeclared(timer.record.clone()));
    };
    refuse_if(
        record.parent.is_some(),
        kind,
        &timer.name,
        Problem::StatusTimerOnAChild(timer.record.clone()),
    )?;
    let declared = record.statuses().is_some_and(|statuses| statuses.contains_key(status));
    must_declare(declared, kind, &timer.name, status)
}

/// A timer on a status is one of a root record type's own statuses, and fires a move of that type that may start there
/// and is given nothing, since the step that arms it has nothing to give (S-WORK-01).
fn check_status_timer(app: &App, timer: &Timer, fires: &Action, status: &Name) -> Result<(), LoaderRefusal> {
    let kind = Kind::Timer;
    status_timer_is_placed(app, timer, status)?;
    refuse_if(
        fires.record != timer.record,
        kind,
        &timer.name,
        Problem::ActionOfAnotherRecord(fires.name.clone()),
    )?;
    let starts_there = match &fires.sources {
        Sources::Statuses(from) | Sources::Opening(from) => from.contains(status),
        Sources::Absent => false,
    };
    refuse_if(
        !starts_there,
        kind,
        &timer.name,
        Problem::FiresFromAnotherStatus(fires.name.clone()),
    )?;
    for key in &fires.input.keys {
        refuse_if(
            matches!(key.source, InputSource::Caller) && key.ty.left_out_value().is_none(),
            kind,
            &timer.name,
            Problem::FollowOnLeavesKeyOut(key.name.clone()),
        )?;
    }
    Ok(())
}

/// Whether this timer is declared on a status, so that only the step arms and cancels it.
fn is_on_a_status(app: &App, timer: &Name) -> bool {
    app.timer(timer)
        .is_some_and(|declared| matches!(declared.when, TimerWhen::WhileIn { .. }))
}

// ---- Message to another app ----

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

/// A send is checked against its import's pinned contract, at the sender's admission (S-WORK-06).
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
            !message.input.contains_key(&key.name) && key.ty.left_out_value().is_none(),
            kind,
            &action.name,
            Problem::FollowOnLeavesKeyOut(key.name.clone()),
        )?;
    }
    Ok(())
}

// ---- Door ----

fn check_doors(app: &App, ceilings: &Ceilings) -> Result<(), LoaderRefusal> {
    no_repeats(Kind::Door, app.doors.iter().filter_map(Door::name))?;
    no_repeats(Kind::Door, app.doors.iter().filter_map(reply_mark_of))?;
    check_route_paths(app)?;
    for door in &app.doors {
        match door {
            Door::Route(route) => check_route(app, route)?,
            Door::KeyHandle(handle) => check_key_handle(app, handle)?,
            Door::Destination(destination) => check_destination(destination, ceilings)?,
            Door::Mark(mark) => check_door_mark(app, mark)?,
        }
    }
    check_personal_flows(app)
}

/// A personal value goes out only through a door whose destination is declared to carry it (S-LOG-08, S-DOOR-07).
fn check_personal_flows(app: &App) -> Result<(), LoaderRefusal> {
    let declared = |named: &Name| {
        app.doors.iter().any(|door| {
            matches!(door, Door::Destination(destination)
                if destination.name == *named && destination.may_carry_personal_data)
        })
    };
    for flow in sheet_reads::personal_flows(app) {
        if !declared(flow.destination) {
            let problem = Problem::PersonalValueByAnUndeclaredDoor {
                action: flow.action.clone(),
                field: flow.field.clone(),
            };
            return refuse(Kind::Door, flow.destination, problem);
        }
    }
    Ok(())
}

/// Whether a route's path, read as a path is, falls under a prefix reserved for the platform (S-AUTH-03).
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

/// What a short-lived reply's mark names, if this door is one.
fn reply_mark_of(door: &Door) -> Option<&Name> {
    match door {
        Door::Mark(DoorMark::ShortLivedReply { of, .. }) => Some(of),
        Door::Mark(DoorMark::KeepsTextForm { .. }) | Door::Route(_) | Door::KeyHandle(_) | Door::Destination(_) => None,
    }
}

/// A mark names something declared: a text form, a number field; a short-lived reply, a destination or a
/// module, whose key has something that destroys it, as a short-lived field's has.
fn check_door_mark(app: &App, mark: &DoorMark) -> Result<(), LoaderRefusal> {
    let kind = Kind::Door;
    match mark {
        DoorMark::KeepsTextForm { record, field } => {
            let Some(declared) = app.record(record) else {
                return refuse(kind, record, Problem::Undeclared(record.clone()));
            };
            let Some(declared) = declared.field(field) else {
                return refuse(kind, record, Problem::Undeclared(field.clone()));
            };
            refuse_if(
                !matches!(declared.ty, Type::Int | Type::Time | Type::Milliseconds),
                kind,
                record,
                Problem::TextFormOnNoNumber(field.clone()),
            )
        }
        DoorMark::ShortLivedReply { of, mark } => {
            let is_destination = matches!(app.door(of), Some(Door::Destination(_)));
            let is_module = app.module_contracts.iter().any(|contract| contract.name == *of);
            must_declare(is_destination || is_module, kind, of, of)?;
            if let Some(action) = &mark.destroyed_by {
                // A door's mark names the move by its name alone, so a name two record types declare names no one move,
                // and it fails closed (decision 191 (o); DST findings 197).
                let named = app.actions.iter().filter(|one| one.name == *action).count();
                must_declare(named > 0, kind, of, action)?;
                refuse_if(named > 1, kind, of, Problem::Repeated(action.clone()))?;
            }
            refuse_if(
                mark.destroyed_by.is_none() && mark.expires_after.is_none(),
                kind,
                of,
                Problem::NothingDestroysItsKey(of.clone()),
            )
        }
    }
}

/// One path, one route. Two spellings of one path are one path, since a slash more or less names nothing else.
fn check_route_paths(app: &App) -> Result<(), LoaderRefusal> {
    let mut seen: BTreeMap<Vec<&str>, &Name> = BTreeMap::new();
    for door in &app.doors {
        if let Door::Route(route) = door {
            let path = route.path.split('/').filter(|segment| !segment.is_empty()).collect();
            if let Some(first) = seen.insert(path, &route.name) {
                return refuse(Kind::Door, &route.name, Problem::TwoRoutesOnOnePath(first.clone()));
            }
        }
    }
    Ok(())
}

fn check_route(app: &App, route: &Route) -> Result<(), LoaderRefusal> {
    let kind = Kind::Door;
    refuse_if(
        claims_reserved_prefix(&route.path),
        kind,
        &route.name,
        Problem::ClaimsReservedRoute(route.name.clone()),
    )?;
    must_declare(app.record(&route.record).is_some(), kind, &route.name, &route.record)?;
    must_declare(
        app.action(&route.record, &route.action).is_some(),
        kind,
        &route.name,
        &route.action,
    )?;
    refuse_if(
        !is_plain_path(&route.path),
        kind,
        &route.name,
        Problem::RoutePathNotPlain,
    )?;
    match app.door(&route.verifier.key) {
        None => refuse(kind, &route.name, Problem::Undeclared(route.verifier.key.clone())),
        Some(Door::KeyHandle(_)) => Ok(()),
        Some(Door::Route(_) | Door::Destination(_) | Door::Mark(_)) => {
            refuse(kind, &route.name, Problem::WrongKindOfDoor(route.verifier.key.clone()))
        }
    }
}

/// The destination a key goes to is one this bundle declares (S-DOOR-10).
fn check_key_handle(app: &App, handle: &KeyHandle) -> Result<(), LoaderRefusal> {
    let Some(destination) = handle.place.destination() else {
        return Ok(());
    };
    match app.door(destination) {
        None => refuse(Kind::Door, &handle.name, Problem::Undeclared(destination.clone())),
        Some(Door::Destination(_)) => Ok(()),
        Some(Door::Route(_) | Door::KeyHandle(_) | Door::Mark(_)) => {
            refuse(Kind::Door, &handle.name, Problem::WrongKindOfDoor(destination.clone()))
        }
    }
}

fn check_destination(destination: &Destination, ceilings: &Ceilings) -> Result<(), LoaderRefusal> {
    let kind = Kind::Door;
    let name = &destination.name;
    refuse_if(destination.deadline == Milliseconds(0), kind, name, Problem::NoDeadline)?;
    refuse_if(
        destination.deadline > ceilings.destination_deadline,
        kind,
        name,
        Problem::DeadlineOverCeiling,
    )?;
    refuse_if(
        destination.keeps_keys_for.is_some() && !destination.honours_keys,
        kind,
        name,
        Problem::KeepsKeysItDoesNotHonour,
    )?;
    let query_is_plain = destination
        .status_query
        .as_ref()
        .is_none_or(|query| is_plain_path(&query.path));
    refuse_if(!query_is_plain, kind, name, Problem::PathPrefixNotFixed)?;
    match &destination.reach {
        Reach::ConnectionService { .. } => Ok(()),
        Reach::Endpoint(endpoint) => check_endpoint(name, endpoint),
    }
}

/// A path that starts at the root and says nothing but a path.
fn is_plain_path(path: &str) -> bool {
    path.starts_with('/')
        && !path.contains(['?', '#', '\\'])
        && !path.split('/').any(|segment| segment == "." || segment == "..")
}

fn check_endpoint(name: &Name, endpoint: &Endpoint) -> Result<(), LoaderRefusal> {
    let kind = Kind::Door;
    let host_is_fixed = !endpoint.host.is_empty()
        && endpoint
            .host
            .chars()
            .all(|part| part.is_ascii_alphanumeric() || part == '.' || part == '-');
    refuse_if(!host_is_fixed, kind, name, Problem::HostNotFixed)?;
    refuse_if(
        !is_plain_path(&endpoint.path_prefix),
        kind,
        name,
        Problem::PathPrefixNotFixed,
    )
}

// ---- Module contract ----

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
    match &contract.form {
        ModuleForm::Pure => {}
        ModuleForm::Calling { destinations } => {
            for name in destinations {
                check_destination_named(app, kind, &contract.name, name)?;
                let is_streamed = matches!(
                    app.door(name),
                    Some(Door::Destination(Destination {
                        reach: Reach::Endpoint(Endpoint { streamed: Some(_), .. }),
                        ..
                    }))
                );
                refuse_if(
                    is_streamed,
                    kind,
                    &contract.name,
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

// ---- Converter ----

fn check_converters(app: &App) -> Result<(), LoaderRefusal> {
    let mut seen = BTreeSet::new();
    for converter in &app.converters {
        check_converter(app, converter)?;
        refuse_if(
            !seen.insert((&converter.record, &converter.from_version)),
            Kind::Converter,
            &converter.record,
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
            timed && *field == record.status,
            kind,
            &converter.record,
            Problem::ConvertsATimedStatus(field.clone()),
        )?;
        site.check(value)?;
    }
    Ok(())
}

// ---- Policy ----

fn check_policy(app: &App) -> Result<(), LoaderRefusal> {
    let kind = Kind::Policy;
    no_repeats(kind, app.policy.groups.iter())?;
    no_repeats(kind, app.policy.roles.iter())?;
    for statement in &app.policy.statements {
        check_statement(app, statement)?;
    }
    Ok(())
}

/// A statement that names anything the bundle does not declare is refused (S-POLICY-02).
fn check_statement(app: &App, statement: &Statement) -> Result<(), LoaderRefusal> {
    let kind = Kind::Policy;
    if let What::ReadsOfApp(part) = &statement.what {
        refuse_if(
            statement.condition.is_some(),
            kind,
            &part.name(),
            Problem::ConditionOnAppPart,
        )?;
    }
    if let What::ChangesOfApp(change) = &statement.what {
        refuse_if(
            statement.condition.is_some(),
            kind,
            &change.name(),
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
    }
    Ok(())
}

/// What a condition's being true does to the moves it is about.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Leaning {
    LetsThrough,
    Stops,
    /// Its being true can do either, or something a condition reads in another way.
    Either,
}

impl Leaning {
    /// What the same condition does when it is what is denied.
    const fn denied(self) -> Self {
        match self {
            Self::LetsThrough => Self::Stops,
            Self::Stops => Self::LetsThrough,
            Self::Either => Self::Either,
        }
    }
}

/// A caller whose kind is unknown reads false for every kind, so a read of a kind may stand only where its being
/// true lets more through. Then such a caller gets no further than one of any kind (S-AUTH-08).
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
                leaning != Leaning::LetsThrough,
                kind,
                within,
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

/// Everything a statement or a rule about the policy names is declared. Gives what it is about: a record type,
/// or a part of the app.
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

/// A statement's condition reads the record and the move, and the input of each action it covers, so a key it
/// reads must be declared on every one of them (S-POLICY-02, S-AUTH-04).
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

// ---- Principal and cause ----

/// The names only the kernel writes or knows, so that nothing an app declares can read as the kernel's own: what
/// a kernel commit's action says, the type its outside changes go under and that type's two fields, each record's
/// two times, the two variants of the library's optional type, and the library's erased value. `checks/49-kernel-generic`
/// holds this list as `NO_APP_DECLARES`.
const NO_APP_DECLARES: [&str; 9] = [
    KERNEL_COMMIT_ACTION,
    OUTSIDE_CHANGE_RECORD,
    OUTSIDE_CHANGE_FIELD,
    OUTSIDE_BLOB_FIELD,
    STAMP_NAMES[0],
    STAMP_NAMES[1],
    "None",
    "Some",
    ERASED_VALUE,
];

/// Every name inside a type: a record's fields and a sum's variants, but for the library's optional type, whose
/// two variants are the library's and no app's, and the erased value of a personal type's.
fn names_in_type(ty: &Type) -> Vec<&Name> {
    let mut names = Vec::new();
    for part in ty.with_every_part() {
        match part {
            Type::Record(fields) => names.extend(fields.keys()),
            Type::Sum(variants) if part.left_out_value().is_none() => {
                let erased_is_the_librarys = is_personal(part);
                let declared = variants
                    .keys()
                    .filter(|name| !(erased_is_the_librarys && name.as_str() == ERASED_VALUE));
                names.extend(declared);
            }
            Type::Sum(_)
            | Type::Bool
            | Type::Int
            | Type::Text
            | Type::Time
            | Type::Milliseconds
            | Type::Blob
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

/// The shape of the library's `Personal[a]`: a value that holds something, or the erased value, which holds nothing.
fn is_personal(ty: &Type) -> bool {
    let variants = match ty {
        Type::Sum(variants) => variants,
        Type::Bool
        | Type::Int
        | Type::Text
        | Type::Time
        | Type::Milliseconds
        | Type::Blob
        | Type::Record(_)
        | Type::List(_)
        | Type::Set(_)
        | Type::Map(..)
        | Type::Id(_)
        | Type::ForeignId(_)
        | Type::User
        | Type::Principal => return false,
    };
    let mut others = variants.iter().filter(|(name, _)| name.as_str() != ERASED_VALUE);
    let holds_something = others.next().is_some_and(|(_, payload)| payload.is_some());
    ty.includes_erased_value() && holds_something && others.next().is_none()
}

/// Every name this app declares, with the kind that declares it, and none it only refers to.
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
    found.extend(app.doors.iter().filter_map(Door::name).map(|name| (Kind::Door, name)));
    found.extend(
        app.module_contracts
            .iter()
            .map(|contract| (Kind::ModuleContract, &contract.name)),
    );
    let policy = app.policy.groups.iter().chain(&app.policy.roles);
    found.extend(policy.map(|name| (Kind::Policy, name)));
    found
}

/// No app declares a name only the kernel writes or knows (C-05).
fn check_no_kernel_name(app: &App) -> Result<(), LoaderRefusal> {
    for (kind, name) in declared_names(app) {
        refuse_if(
            NO_APP_DECLARES.contains(&name.as_str()),
            kind,
            name,
            Problem::DeclaresKernelName(name.clone()),
        )?;
        refuse_if(
            PLATFORM_HOOKS
                .iter()
                .chain(PLATFORM_TYPES.iter())
                .any(|word| name.as_str().eq_ignore_ascii_case(word)),
            kind,
            name,
            Problem::NamesPlatform(name.clone()),
        )?;
    }
    Ok(())
}

/// Only the kernel builds a principal, a user, stored bytes' hash and size or an id in another app, so
/// no literal, initial value or spec-given key in a bundle may hold one (S-IR-04, S-IR-06).
fn check_no_kernel_value_in_spec(app: &App) -> Result<(), LoaderRefusal> {
    let kind = Kind::PrincipalAndCause;
    let problem = || Problem::SpecWritesKernelValue;
    for record in &app.records {
        for field in &record.fields {
            let holds_one = field
                .initial
                .as_ref()
                .is_some_and(|initial| initial.holds_kernel_value());
            refuse_if(holds_one, kind, &record.name, problem())?;
        }
    }
    for action in &app.actions {
        for key in &action.input.keys {
            let holds_one =
                matches!(&key.source, InputSource::Server(ServerSource::Spec(value)) if value.holds_kernel_value());
            refuse_if(holds_one, kind, &action.name, problem())?;
        }
    }
    for (within, expr) in every_expression(app) {
        let mut pending = alloc::vec![expr];
        while let Some(current) = pending.pop() {
            if let Expr::Literal(value) = current {
                refuse_if(value.holds_kernel_value(), kind, within, problem())?;
            }
            pending.extend(current.parts());
        }
    }
    Ok(())
}
