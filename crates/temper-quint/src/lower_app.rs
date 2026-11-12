//! From a spec's declarations to the IR's kinds: every form the library lists, read as literal syntax with
//! nothing evaluated (S-IR-02, S-IR-04). A form this does not read does not exist, and what no form reads
//! is refused, so nothing is accepted and then ignored.

use alloc::boxed::Box;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

use temper_ir::kinds::action::{
    Action, Effect, FollowOn, GrantChange, ModulePaths, OutcomePaths, Require, Sources, Target,
};
use temper_ir::kinds::converter::Converter;
use temper_ir::kinds::door::{
    Destination, Door, DoorMark, Endpoint, KeyHandle, KeyPlace, Reach, Route, Scheme, StatusQuery, StreamDecoder,
    Verifier, VerifierKind,
};
use temper_ir::kinds::expr::{BinaryOp, BindOp, MatchArm as IrArm, UnaryOp};
use temper_ir::kinds::message::{AppMessage, Import, PinnedContract, PublishedInput, PublishedKey};
use temper_ir::kinds::module::{Constraint, ModuleContract, ModuleForm};
use temper_ir::kinds::policy::{
    ActionRef, AppChange, AppPart, Decision, Grantable, GroupRef, Policy, ReadFields, RecordRef, RoleRef, Statement,
    What, Who,
};
use temper_ir::kinds::principal::CallerKind;
use temper_ir::kinds::record::{AlternateId, Field, Record, ShortLived, Superstate, ThirdParty};
use temper_ir::kinds::rule::{HelperFact, ProofStep, Rule, RuleForm};
use temper_ir::kinds::timer::{Timer, TimerWhen};
use temper_ir::kinds::{App, BundleLimit, Sentence};
use temper_ir::limits::{Bytes, Count, DepthLeft, Milliseconds, RECURSION};
use temper_ir::schema::{InputKey, InputSchema, InputSource, ServerSource};
use temper_ir::sorted::SortedMap;
use temper_ir::values::{Int, Name, OpaqueId, Time, Value};
use temper_quint_parser::{
    BinaryOperator, Expr, ExprKind, OperatorDefinition, QualifiedName, Qualifier, Span, Type, TypeKind,
};

use crate::forms::{annotated, constructor_of, field_of, list_items, moves_of, record_of, text_of, texts_of, value_of};
use crate::generate::{marked_part, move_value};
use crate::lower::{AGENT_KINDS, Env, Held, Lowered, Lowering, Shape};
use crate::program::{Found, Indexed, Program, TypeDeclared, parameter_names};
use crate::refusal::{Reason, Refusal};
use crate::shape::in_marked_part;

/// The IR's expression and type: this crate reads the file's, and writes these.
type Ir = temper_ir::kinds::expr::Expr;
type IrType = temper_ir::values::Type;

/// A move value: the action it names, its keys, and the module that declares it, if this file does.
type MoveValue = (Name, BTreeMap<Name, Ir>, Option<usize>);

/// A template's text is in the file: this keeps its prefix and hash for the sheet (S-IR-01).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TemplateUse {
    pub prefix: Name,
    pub hash: Vec<u8>,
}

/// What the skin reads out of one spec file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpecRead {
    pub app: App,
    /// The module sources the spec names, each by hash.
    pub module_hashes: Vec<Vec<u8>>,
    /// The hash of each bundle this one follows, which the authoring tool writes.
    pub parents: Vec<Vec<u8>>,
    pub templates: Vec<TemplateUse>,
}

/// The names the forms of a record module take, each read by the form it is, and read in no other module.
pub const RECORD_FORMS: [&str; 7] = [
    "record",
    "moves",
    "marks",
    "initial",
    "timers",
    "status_timers",
    "wire_names",
];
/// The names the forms of an app module take, read in no other module.
pub const APP_FORMS: [&str; 12] = [
    "parents",
    "imports",
    "doors",
    "modules",
    "short_lived_replies",
    "converters",
    "groups",
    "roles",
    AGENT_KINDS,
    "statements",
    "limits",
    "templates",
];
/// The one form both kinds of module read: an app module's declared types and rules have wire names too.
const WIRE_NAMES: &str = "wire_names";

/// Reads a whole spec's declarations.
pub fn lower_spec(program: &Program<'_>) -> Result<SpecRead, Refusal> {
    let mut reading = Reading {
        lowering: Lowering::new(program),
        moves: BTreeMap::new(),
        quint_moves: BTreeMap::new(),
        imported_moves: BTreeMap::new(),
        armed: Vec::new(),
        statuses: BTreeMap::new(),
    };
    reading.index_records()?;
    reading.read()
}

struct Reading<'p, 'a> {
    lowering: Lowering<'p, 'a>,
    /// Each move value's constructor: each module that declares an action of it, and that action's wire name. A move is
    /// named by its record type and its name, so two modules may each declare one (S-IR-05).
    moves: BTreeMap<String, Vec<(usize, Name)>>,
    /// Each action's Quint name: each module that declares it, and its wire name there.
    quint_moves: BTreeMap<&'a str, Vec<(usize, Name)>>,
    /// Each published action's constructor, and its wire name.
    imported_moves: BTreeMap<String, Name>,
    /// Each timer a follow-on arms, with the move it names, where it does.
    armed: Vec<(Name, Name, usize, Span)>,
    /// Each record type's status field and its statuses, which a follow-on on the status a move leaves reads.
    statuses: BTreeMap<Name, (Name, BTreeSet<Name>)>,
}

/// What the follow-ons read here happen on: the statuses the move may leave its record in for them to, out of all of
/// its statuses, and the one expression the move leaves its status by, which a condition must read it as (S-WORK-01).
#[derive(Clone)]
struct LeftIn {
    left: Option<Ir>,
    all: BTreeSet<Name>,
    under: BTreeSet<Name>,
}

/// A call on a child's table: which operator, on what table, at what key, with what row.
fn table_call<'a>(expr: &'a Expr<'a>) -> Option<(&'a str, &'a Expr<'a>, &'a Expr<'a>, &'a Expr<'a>)> {
    if let ExprKind::MethodCall {
        receiver,
        operator,
        arguments,
    } = &expr.kind
        && let [key, row] = arguments.as_slice()
    {
        return Some((operator.last().text, receiver, key, row));
    }
    if let ExprKind::Call { operator, arguments } = &expr.kind
        && let [table, key, row] = arguments.as_slice()
    {
        return Some((operator.last().text, table, key, row));
    }
    None
}

fn is_authored(module: &Indexed<'_>) -> bool {
    !module.is_library
}

/// Whether a module call's input reads the move's own id only as it is: the whole input, or one whole field of the
/// record it is.
fn own_id_only_as_it_is(input: &Ir) -> bool {
    if matches!(input, Ir::OwnId) {
        return true;
    }
    if let Ir::MakeRecord(fields) = input {
        return fields
            .values()
            .all(|value| matches!(value, Ir::OwnId) || !reads_own_id(value));
    }
    !reads_own_id(input)
}

/// Whether the move's own id is anywhere in this expression.
fn reads_own_id(expr: &Ir) -> bool {
    let mut left = vec![expr];
    while let Some(next) = left.pop() {
        if matches!(next, Ir::OwnId) {
            return true;
        }
        left.extend(next.parts());
    }
    false
}

impl<'p, 'a> Reading<'p, 'a> {
    fn program(&self) -> &'p Program<'a> {
        self.lowering.program
    }

    fn text_of(&self, module: usize) -> &'a str {
        self.lowering.text_of(module)
    }

    fn not_literal<T>(&self, module: usize, span: Span, named: &str) -> Result<T, Refusal> {
        self.lowering.refuse_named(module, span, Reason::NotLiteral, named)
    }

    fn literal_text(&self, module: usize, expr: &'a Expr<'a>, label: &str) -> Result<&'a str, Refusal> {
        match field_of(expr, label).and_then(text_of) {
            Some(text) => Ok(text),
            None => self.not_literal(module, expr.span, label),
        }
    }

    fn literal_name(&self, module: usize, expr: &'a Expr<'a>, label: &str) -> Result<Name, Refusal> {
        let text = self.literal_text(module, expr, label)?;
        self.lowering.name_of(module, text, expr.span)
    }

    fn literal_field(&self, module: usize, expr: &'a Expr<'a>, label: &str) -> Result<&'a Expr<'a>, Refusal> {
        match field_of(expr, label) {
            Some(found) => Ok(found),
            None => self.not_literal(module, expr.span, label),
        }
    }

    fn literal_bool(&self, module: usize, expr: &'a Expr<'a>, label: &str) -> Result<bool, Refusal> {
        match field_of(expr, label).map(|found| &found.kind) {
            Some(ExprKind::Boolean(value)) => Ok(*value),
            _ => self.not_literal(module, expr.span, label),
        }
    }

    fn literal_int(&self, module: usize, expr: &'a Expr<'a>) -> Result<i128, Refusal> {
        let (negative, inner) = if let ExprKind::Negate(inner) = &expr.kind {
            (true, &**inner)
        } else {
            (false, expr)
        };
        let ExprKind::Integer(literal) = &inner.kind else {
            return self.not_literal(module, expr.span, "integer");
        };
        let digits: String = literal.digits().collect();
        let value = match literal.radix {
            temper_quint_parser::Radix::Decimal => digits.parse::<i128>(),
            temper_quint_parser::Radix::Hexadecimal => i128::from_str_radix(&digits, 16),
        };
        match value {
            Ok(value) if negative => Ok(value.saturating_neg()),
            Ok(value) => Ok(value),
            Err(_) => self.lowering.refuse(module, expr.span, Reason::IntegerTooLarge),
        }
    }

    /// A literal count: never below zero, and held in 64 bits.
    fn literal_count(&self, module: usize, expr: &'a Expr<'a>) -> Result<u64, Refusal> {
        let value = self.literal_int(module, expr)?;
        match u64::try_from(value) {
            Ok(count) => Ok(count),
            Err(_) => self.lowering.refuse(module, expr.span, Reason::ValueOutOfRange),
        }
    }

    /// `seconds(5)` and the like, as a count of milliseconds. Nothing is evaluated but the unit.
    fn literal_millis(&self, module: usize, expr: &'a Expr<'a>) -> Result<u64, Refusal> {
        let ExprKind::Call { operator, arguments } = &expr.kind else {
            return self.lowering.refuse(module, expr.span, Reason::DurationNotLiteral);
        };
        let [count] = arguments.as_slice() else {
            return self.lowering.refuse(module, expr.span, Reason::DurationNotLiteral);
        };
        let count = self.literal_count(module, count).ok();
        let total = match operator.last().text {
            "milliseconds" => count,
            "seconds" => count.and_then(|count| count.checked_mul(1000)),
            "minutes" => count.and_then(|count| count.checked_mul(60_000)),
            "hours" => count.and_then(|count| count.checked_mul(3_600_000)),
            "whole_days" => count.and_then(|count| count.checked_mul(86_400_000)),
            _ => None,
        };
        match total {
            Some(total) => Ok(total),
            None => self.lowering.refuse(module, expr.span, Reason::DurationNotLiteral),
        }
    }

    /// `None` or `Some(this)` of a literal form.
    fn literal_option(&self, module: usize, expr: &'a Expr<'a>, label: &str) -> Result<Option<&'a Expr<'a>>, Refusal> {
        let held = self.literal_field(module, expr, label)?;
        match constructor_of(held) {
            Some(("None", None)) => Ok(None),
            Some(("Some", Some(inner))) => Ok(Some(inner)),
            _ => self.not_literal(module, held.span, label),
        }
    }

    fn literal_names(&self, module: usize, expr: &'a Expr<'a>) -> Result<Vec<Name>, Refusal> {
        let Some(texts) = texts_of(expr) else {
            return self.not_literal(module, expr.span, "names");
        };
        texts
            .into_iter()
            .map(|text| self.lowering.name_of(module, text, expr.span))
            .collect()
    }

    // ---- the file's names ----

    /// Each record module's wire names, tables and moves, which every later form reads.
    fn index_records(&mut self) -> Result<(), Refusal> {
        for (index, module) in self.program().modules.iter().enumerate() {
            if !is_authored(module) {
                continue;
            }
            let mut wires = BTreeMap::new();
            if let Some(table) = value_of(module, "wire_names") {
                let Some(items) = list_items(table) else {
                    return self.not_literal(index, table.span, "wire_names");
                };
                for item in items {
                    let quint = self.literal_text(index, item, "quint")?;
                    let wire = self.literal_name(index, item, "wire")?;
                    if wires.insert(quint.to_string(), wire).is_some() {
                        return self
                            .lowering
                            .refuse_named(index, item.span, Reason::RepeatedName, quint);
                    }
                }
            }
            self.lowering.wires.insert(index, wires);
            let Some((wire_name, _)) = record_of(module) else {
                continue;
            };
            let record = self.lowering.name_of(index, wire_name, module.module.span)?;
            let mut table = String::from(module.name);
            table.push_str("_rows");
            self.lowering.tables.insert(table, record.clone());
            if let Some(TypeDeclared::Alias { aliased, .. }) = module.types.get("Row").copied()
                && let TypeKind::Record(row) = &aliased.kind
            {
                let mut fields = Vec::new();
                for field in &row.fields {
                    fields.push(self.lowering.wire(index, field.label.text, field.label.span)?);
                }
                self.lowering.row_fields.insert(record.clone(), fields);
            }
            self.lowering.records.insert(index, record);
            let Some(moves) = moves_of(module) else {
                return self.not_literal(index, module.module.span, "moves");
            };
            for one in moves {
                let wire = self.lowering.wire(index, one.name, one.span)?;
                self.moves
                    .entry(move_value(one.name))
                    .or_default()
                    .push((index, wire.clone()));
                self.quint_moves.entry(one.name).or_default().push((index, wire));
            }
        }
        Ok(())
    }

    // ---- the whole file ----

    fn read(mut self) -> Result<SpecRead, Refusal> {
        let last = self.program().modules.len().saturating_sub(1);
        let Some(app_module) = self.program().module(last) else {
            return Err(Refusal::plain("", Span { start: 0, end: 0 }, Reason::ModuleOrder));
        };
        if record_of(app_module).is_some() {
            return self.lowering.refuse(last, app_module.module.span, Reason::ModuleOrder);
        }
        for (index, module) in self.program().modules.iter().enumerate() {
            if is_authored(module) && index != last && record_of(module).is_none() {
                return self.lowering.refuse(index, module.module.span, Reason::ModuleOrder);
            }
        }
        let imports = self.read_imports(last)?;
        let mut records = Vec::new();
        let mut actions = Vec::new();
        let mut rules = Vec::new();
        let mut timers = Vec::new();
        let record_modules: Vec<usize> = self.lowering.records.keys().copied().collect();
        let mut text_forms = Vec::new();
        for index in record_modules {
            let record = self.read_record(index)?;
            let statuses = record
                .statuses()
                .map(|all| all.keys().cloned().collect())
                .unwrap_or_default();
            self.statuses
                .insert(record.name.clone(), (record.status.clone(), statuses));
            text_forms.extend(self.read_text_forms(index, &record.name)?);
            records.push(record);
            actions.extend(self.read_actions(index)?);
            timers.extend(self.read_timers(index)?);
            timers.extend(self.read_status_timers(index)?);
        }
        self.refuse_arming_as_another_move(&timers)?;
        let authored: Vec<usize> = self
            .program()
            .modules
            .iter()
            .enumerate()
            .filter(|(_, module)| is_authored(module))
            .map(|(index, _)| index)
            .collect();
        for index in authored.iter().copied() {
            rules.extend(self.read_rules(index)?);
        }
        let mut doors = self.read_doors(last)?;
        let (module_contracts, module_hashes) = self.read_modules(last)?;
        let replies = self.read_short_lived_replies(last, &doors, &module_contracts)?;
        doors.extend(text_forms);
        doors.extend(replies);
        let converters = self.read_converters(last)?;
        let policy = self.read_policy(last)?;
        let limits = self.read_limits(last)?;
        let templates = self.read_templates(last)?;
        let parents = self.read_parents(last)?;
        for index in authored {
            self.refuse_unused(index)?;
            self.refuse_unread_wires(index)?;
        }
        Ok(SpecRead {
            app: App {
                records,
                actions,
                rules,
                timers,
                imports,
                doors,
                module_contracts,
                converters,
                policy,
                limits,
            },
            module_hashes,
            parents,
            templates,
        })
    }

    /// A timer fires the move it declares, so an arming that names another says what never happens. One that names no
    /// timer is the loader's to refuse, by the name it holds.
    fn refuse_arming_as_another_move(&self, timers: &[Timer]) -> Result<(), Refusal> {
        for (timer, action, module, span) in &self.armed {
            if timers
                .iter()
                .any(|declared| declared.name == *timer && declared.fires != *action)
            {
                return self
                    .lowering
                    .refuse_named(*module, *span, Reason::MoveValueNotLiteral, action.as_str());
            }
        }
        Ok(())
    }

    /// What nothing read has no meaning anything enforces, so it is refused (S-IR-02). A form counts as read only
    /// in the kind of module that reads it: a `statements` in a record module is a policy nothing holds.
    fn refuse_unused(&mut self, index: usize) -> Result<(), Refusal> {
        let Some(module) = self.program().module(index) else {
            return Ok(());
        };
        let marked = marked_part(module.text, module.module.span)?;
        for declaration in &module.module.declarations {
            if in_marked_part(declaration, marked) {
                continue;
            }
            if let temper_quint_parser::DeclarationKind::Definition(temper_quint_parser::Definition::Operator(
                definition,
            )) = &declaration.kind
            {
                let name = definition.name.last().text;
                let forms: &[&str] = if self.lowering.records.contains_key(&index) {
                    &RECORD_FORMS
                } else {
                    &APP_FORMS
                };
                let is_form = forms.contains(&name) || name == WIRE_NAMES;
                if !is_form
                    && !matches!(definition.qualifier, Qualifier::Val)
                    && !self.lowering.used.contains(&(index, name))
                {
                    return self
                        .lowering
                        .refuse_named(index, definition.span, Reason::UnusedDeclaration, name);
                }
            }
        }
        Ok(())
    }

    /// A wire name for a Quint name nothing in this module declared names nothing, so it too is refused.
    fn refuse_unread_wires(&self, index: usize) -> Result<(), Refusal> {
        let Some(table) = self
            .program()
            .module(index)
            .and_then(|module| value_of(module, WIRE_NAMES))
        else {
            return Ok(());
        };
        let read = self.lowering.wires_read.take();
        for item in list_items(table).unwrap_or_default() {
            let quint = self.literal_text(index, item, "quint")?;
            if !read.contains(&(index, quint.to_string())) {
                return self
                    .lowering
                    .refuse_named(index, item.span, Reason::UnusedDeclaration, quint);
            }
        }
        self.lowering.wires_read.set(read);
        Ok(())
    }

    // ---- types ----

    fn ir_type(
        &self,
        module: usize,
        ty: &'a Type<'a>,
        held: &BTreeMap<&'a str, IrType>,
        depth: DepthLeft,
    ) -> Result<IrType, Refusal> {
        let below = depth
            .deeper()
            .map_err(|reached| self.lowering.limit_at(module, ty.span, reached))?;
        Ok(match &ty.kind {
            TypeKind::Int => IrType::Int,
            TypeKind::Str => IrType::Text,
            TypeKind::Bool => IrType::Bool,
            TypeKind::Variable(name) => match held.get(name.text) {
                Some(known) => known.clone(),
                None => {
                    return self
                        .lowering
                        .refuse_named(module, ty.span, Reason::TypeNotInTheIr, name.text);
                }
            },
            TypeKind::Named(name) => self.named_ir_type(module, name, &[], ty.span, below.child())?,
            TypeKind::Set(item) => IrType::Set(Box::new(self.ir_type(module, item, held, below.child())?)),
            TypeKind::List(item) => IrType::List(Box::new(self.ir_type(module, item, held, below.child())?)),
            TypeKind::Function { argument, result } => IrType::Map(
                Box::new(self.ir_type(module, argument, held, below.child())?),
                Box::new(self.ir_type(module, result, held, below.child())?),
            ),
            TypeKind::Record(row) if row.rest.is_none() => {
                let mut fields = BTreeMap::new();
                for field in &row.fields {
                    let name = self.lowering.wire(module, field.label.text, field.label.span)?;
                    fields.insert(name, self.ir_type(module, &field.field_type, held, below.child())?);
                }
                IrType::Record(fields.into())
            }
            TypeKind::Application { constructor, arguments } => {
                let mut given = Vec::new();
                for argument in arguments {
                    given.push(self.ir_type(module, argument, held, below.child())?);
                }
                self.named_ir_type(module, constructor, &given, ty.span, below.child())?
            }
            TypeKind::Record(_) | TypeKind::Operator { .. } | TypeKind::Unit | TypeKind::Tuple(_) => {
                return self.lowering.refuse(module, ty.span, Reason::TypeNotInTheIr);
            }
        })
    }

    fn named_ir_type(
        &self,
        module: usize,
        name: &QualifiedName<'a>,
        arguments: &[IrType],
        span: Span,
        depth: DepthLeft,
    ) -> Result<IrType, Refusal> {
        let below = depth
            .deeper()
            .map_err(|reached| self.lowering.limit_at(module, span, reached))?;
        let Some((behind, declared)) = self.program().find_type(module, name) else {
            return self
                .lowering
                .refuse_named(module, span, Reason::UnknownType, name.last().text);
        };
        self.declared_ir_type(
            (module, span),
            behind,
            name.last().text,
            declared,
            arguments,
            below.child(),
        )
    }

    /// A declared type in the IR's terms. A refusal stands at `span`, in `at`, where the type is named.
    fn declared_ir_type(
        &self,
        place: (usize, Span),
        behind: usize,
        named: &'a str,
        declared: TypeDeclared<'a>,
        arguments: &[IrType],
        depth: DepthLeft,
    ) -> Result<IrType, Refusal> {
        let (at, span) = place;
        let below = depth
            .deeper()
            .map_err(|reached| self.lowering.limit_at(at, span, reached))?;
        if self.program().is_from_library(behind) {
            match named {
                "Time" => return Ok(IrType::Time),
                "Millis" => return Ok(IrType::Milliseconds),
                "Blob" => return Ok(IrType::Blob),
                "User" => return Ok(IrType::User),
                "Principal" => return Ok(IrType::Principal),
                "Id" | "ForeignId" => return self.lowering.refuse(at, span, Reason::BareId),
                "Cause" => return self.lowering.refuse(at, span, Reason::TypeNotInTheIr),
                _ => {}
            }
        }
        match declared {
            TypeDeclared::Abstract => self.lowering.refuse_named(at, span, Reason::TypeNotInTheIr, named),
            TypeDeclared::Alias { head, aliased } => {
                let held: BTreeMap<&'a str, IrType> = head
                    .parameters
                    .iter()
                    .map(|parameter| parameter.text)
                    .zip(arguments.iter().cloned())
                    .collect();
                self.ir_type(behind, aliased, &held, below.child())
            }
            TypeDeclared::Bare { target, .. } => {
                let Some((target_module, target_declared)) = self.program().find_plain_type(behind, target.text) else {
                    return self.lowering.refuse_named(at, span, Reason::UnknownType, target.text);
                };
                if self.program().is_from_library(target_module) {
                    if target.text == "Id"
                        && let Some(record) = named.strip_suffix("Id")
                    {
                        return Ok(IrType::Id(self.lowering.name_of(at, record, span)?));
                    }
                    if target.text == "ForeignId"
                        && let Some(alias) = named.strip_prefix("Foreign_")
                    {
                        return Ok(IrType::ForeignId(self.lowering.name_of(at, alias, span)?));
                    }
                }
                self.declared_ir_type(
                    place,
                    target_module,
                    target.text,
                    target_declared,
                    arguments,
                    below.child(),
                )
            }
            TypeDeclared::Sum { head, variants } => {
                let held: BTreeMap<&'a str, IrType> = head
                    .parameters
                    .iter()
                    .map(|parameter| parameter.text)
                    .zip(arguments.iter().cloned())
                    .collect();
                let mut made = BTreeMap::new();
                for variant in variants {
                    let payload = match &variant.payload {
                        Some(payload) => Some(self.ir_type(behind, payload, &held, below.child())?),
                        None => None,
                    };
                    made.insert(
                        self.lowering.wire(behind, variant.label.text, variant.label.span)?,
                        payload,
                    );
                }
                Ok(IrType::Sum(made.into()))
            }
        }
    }

    // ---- records ----

    fn read_record(&mut self, index: usize) -> Result<Record, Refusal> {
        let Some(module) = self.program().module(index) else {
            return Err(Refusal::plain("", Span { start: 0, end: 0 }, Reason::ModuleOrder));
        };
        let span = module.module.span;
        let Some((wire_name, status)) = record_of(module) else {
            return self.lowering.refuse_named(index, span, Reason::NotLiteral, "record");
        };
        let name = self.lowering.name_of(index, wire_name, span)?;
        let Some(TypeDeclared::Alias { aliased, .. }) = module.types.get("Row").copied() else {
            return self
                .lowering
                .refuse_named(index, span, Reason::MissingDeclaration, "Row");
        };
        let TypeKind::Record(row) = &aliased.kind else {
            return self
                .lowering
                .refuse_named(index, aliased.span, Reason::TypeNotInTheIr, "Row");
        };
        let mut fields = Vec::new();
        for field in &row.fields {
            fields.push(Field {
                name: self.lowering.wire(index, field.label.text, field.label.span)?,
                ty: self.ir_type(index, &field.field_type, &BTreeMap::new(), DepthLeft::of(RECURSION))?,
                index: false,
                server_derived: false,
                personal_to: None,
                initial: None,
                elements_owned_by: None,
                third_party: None,
                short_lived: None,
                sentence: None,
            });
        }
        let mut record = Record {
            name,
            fields,
            status: self.lowering.wire(index, status, span)?,
            status_sentences: BTreeMap::new().into(),
            superstates: Vec::new(),
            alternate_ids: Vec::new(),
            parent: None,
        };
        self.read_initial(index, module, &mut record)?;
        if let Some(marks) = value_of(module, "marks") {
            let Some(items) = list_items(marks) else {
                return self.not_literal(index, marks.span, "marks");
            };
            for mark in items {
                self.read_mark(index, mark, &mut record)?;
            }
        }
        Ok(record)
    }

    fn read_initial(&self, index: usize, module: &Indexed<'a>, record: &mut Record) -> Result<(), Refusal> {
        let Some(initial) = value_of(module, "initial") else {
            return Ok(());
        };
        let ExprKind::Record { spread: None, fields } = &initial.kind else {
            return self.not_literal(index, initial.span, "initial");
        };
        for field in fields {
            let name = self.lowering.wire(index, field.label.text, field.label.span)?;
            let Some(declared) = record.fields.iter_mut().find(|declared| declared.name == name) else {
                return self.lowering.refuse_named(
                    index,
                    field.label.span,
                    Reason::MissingDeclaration,
                    field.label.text,
                );
            };
            declared.initial = Some(self.literal_value(index, &field.value, &declared.ty, DepthLeft::of(RECURSION))?);
        }
        Ok(())
    }

    /// A value the spec writes, of the type its place declares.
    fn literal_value(
        &self,
        module: usize,
        expr: &'a Expr<'a>,
        ty: &IrType,
        depth: DepthLeft,
    ) -> Result<Value, Refusal> {
        let below = depth
            .deeper()
            .map_err(|reached| self.lowering.limit_at(module, expr.span, reached))?;
        let int_of = |value: i128| Int::from_i128(value);
        Ok(match (&expr.kind, ty) {
            (ExprKind::Boolean(value), IrType::Bool) => Value::Bool(*value),
            (ExprKind::Text(text), IrType::Text) => Value::Text(text.text.to_string().into()),
            (ExprKind::Integer(_) | ExprKind::Negate(_), IrType::Int) => {
                Value::Int(int_of(self.literal_int(module, expr)?))
            }
            (ExprKind::Integer(_), IrType::Time) => Value::Time(Time(int_of(self.literal_int(module, expr)?))),
            (ExprKind::Call { .. }, IrType::Milliseconds) => {
                Value::Milliseconds(int_of(i128::from(self.literal_millis(module, expr)?)))
            }
            (ExprKind::List(items), IrType::List(item)) => {
                let mut made = Vec::new();
                for each in items {
                    made.push(self.literal_value(module, each, item, below.child())?);
                }
                Value::List(made)
            }
            (ExprKind::Call { operator, arguments }, IrType::Set(item)) if operator.last().text == "Set" => {
                let mut made = BTreeSet::new();
                for each in arguments {
                    made.insert(self.literal_value(module, each, item, below.child())?);
                }
                Value::Set(made.into())
            }
            (ExprKind::Call { operator, arguments }, IrType::Map(..))
                if operator.last().text == "Map" && arguments.is_empty() =>
            {
                Value::Map(BTreeMap::new().into())
            }
            (ExprKind::Record { spread: None, fields }, IrType::Record(declared)) => {
                let mut made = BTreeMap::new();
                for field in fields {
                    let name = self.lowering.wire(module, field.label.text, field.label.span)?;
                    let Some(field_type) = declared.get(&name) else {
                        return self.not_literal(module, field.label.span, field.label.text);
                    };
                    made.insert(
                        name,
                        self.literal_value(module, &field.value, field_type, below.child())?,
                    );
                }
                Value::Record(made.into())
            }
            (_, IrType::Sum(variants)) => {
                let Some((label, payload)) = constructor_of(expr) else {
                    return self.not_literal(module, expr.span, "a value of a sum");
                };
                let variant = self.lowering.wire(module, label, expr.span)?;
                let held = match (variants.get(&variant), payload) {
                    (Some(None), None) => None,
                    (Some(Some(payload_type)), Some(payload)) => Some(Box::new(self.literal_value(
                        module,
                        payload,
                        payload_type,
                        below.child(),
                    )?)),
                    (Some(_) | None, _) => return self.not_literal(module, expr.span, label),
                };
                Value::Sum { variant, payload: held }
            }
            _ => return self.not_literal(module, expr.span, "a value"),
        })
    }

    fn read_mark(&self, index: usize, mark: &'a Expr<'a>, record: &mut Record) -> Result<(), Refusal> {
        let Some((form, payload)) = constructor_of(mark) else {
            return self.not_literal(index, mark.span, "a mark");
        };
        let Some(payload) = payload else {
            return self.not_literal(index, mark.span, form);
        };
        let span = mark.span;
        match form {
            "Indexed" | "ServerDerived" => {
                let Some(field) = text_of(payload) else {
                    return self.not_literal(index, span, form);
                };
                let declared = self.marked_field(index, record, field, span)?;
                if form == "Indexed" {
                    declared.index = true;
                } else {
                    declared.server_derived = true;
                }
            }
            "PersonalTo" => {
                let owner = self.field_wire(index, payload, "owner")?;
                let field = self.literal_text(index, payload, "field")?;
                self.marked_field(index, record, field, span)?.personal_to = Some(owner);
            }
            "ElementsOwnedBy" => {
                let owners = self.field_wire(index, payload, "owners")?;
                let field = self.literal_text(index, payload, "field")?;
                self.marked_field(index, record, field, span)?.elements_owned_by = Some(owners);
            }
            "ThirdParty" => {
                let third_party = ThirdParty {
                    owner: self.optional_field_wire(index, payload, "owner")?,
                    destroyed_by: self.optional_move(index, payload, "destroyed_by")?,
                };
                let field = self.literal_text(index, payload, "field")?;
                self.marked_field(index, record, field, span)?.third_party = Some(third_party);
            }
            "ShortLived" => {
                let expires_after = match self.literal_option(index, payload, "expires_after")? {
                    Some(inner) => Some(Milliseconds(self.literal_millis(index, inner)?)),
                    None => None,
                };
                let short_lived = ShortLived {
                    destroyed_by: self.optional_move(index, payload, "destroyed_by")?,
                    expires_after,
                };
                let field = self.literal_text(index, payload, "field")?;
                self.marked_field(index, record, field, span)?.short_lived = Some(short_lived);
            }
            "KeepsTextForm" => {
                let Some(field) = text_of(payload) else {
                    return self.not_literal(index, span, form);
                };
                // It lands among the doors, by `read_text_forms`: here its field must be declared.
                self.marked_field(index, record, field, span)?;
            }
            "FieldSays" => {
                let says = Sentence((self.literal_text(index, payload, "says")?.to_string()).into());
                let field = self.literal_text(index, payload, "field")?;
                self.marked_field(index, record, field, span)?.sentence = Some(says);
            }
            "StatusSays" => {
                let says = Sentence((self.literal_text(index, payload, "says")?.to_string()).into());
                let status = self.field_wire(index, payload, "status")?;
                record.status_sentences.insert(status, says);
            }
            "Superstate" => record.superstates.push(Superstate {
                name: self.literal_name(index, payload, "name")?,
                statuses: self.literal_wires(index, payload, "statuses")?,
            }),
            "AlternateId" => record.alternate_ids.push(AlternateId {
                name: self.literal_name(index, payload, "name")?,
                fields: self.literal_wires(index, payload, "fields")?,
            }),
            "ChildOf" => {
                let Some(parent) = text_of(payload) else {
                    return self.not_literal(index, span, form);
                };
                record.parent = Some(self.lowering.name_of(index, parent, span)?);
            }
            // These are about moves: `read_actions` takes them.
            "MoveSays" | "Published" | "KeyFromPrincipal" | "KeyActingFor" | "KeyCommitTime" | "KeyStoredBytes"
            | "KeyFromSpec" => {}
            _ => return self.not_literal(index, span, form),
        }
        Ok(())
    }

    /// A literal list of a module's own names, each by its wire name.
    fn literal_wires(&self, index: usize, payload: &'a Expr<'a>, label: &str) -> Result<Vec<Name>, Refusal> {
        let names = self.literal_field(index, payload, label)?;
        let Some(texts) = texts_of(names) else {
            return self.not_literal(index, names.span, label);
        };
        texts
            .into_iter()
            .map(|text| self.lowering.wire(index, text, names.span))
            .collect()
    }

    fn field_wire(&self, index: usize, payload: &'a Expr<'a>, label: &str) -> Result<Name, Refusal> {
        let text = self.literal_text(index, payload, label)?;
        self.lowering.wire(index, text, payload.span)
    }

    fn optional_field_wire(&self, index: usize, payload: &'a Expr<'a>, label: &str) -> Result<Option<Name>, Refusal> {
        match self.literal_option(index, payload, label)? {
            None => Ok(None),
            Some(inner) => match text_of(inner) {
                Some(text) => self.lowering.wire(index, text, inner.span).map(Some),
                None => self.not_literal(index, inner.span, label),
            },
        }
    }

    /// A move a mark names, if it names one: in a record module, one of its own; in the app module, the one record module's
    /// that declares it.
    fn optional_move(&self, index: usize, payload: &'a Expr<'a>, label: &str) -> Result<Option<Name>, Refusal> {
        match self.literal_option(index, payload, label)? {
            None => Ok(None),
            Some(inner) => match text_of(inner) {
                Some(text) if self.lowering.records.contains_key(&index) => {
                    self.move_named(index, text, inner.span).map(Some)
                }
                Some(text) => Ok(Some(self.move_of_any_module(index, text, inner.span)?.1)),
                None => self.not_literal(index, inner.span, label),
            },
        }
    }

    /// An action of this module, by its Quint name in a form of this module: a path, a timer's `fires`, a mark's move.
    fn move_named(&self, index: usize, text: &str, span: Span) -> Result<Name, Refusal> {
        self.move_of_module(index, index, text, span)
    }

    /// An action of the record module `of`, by its Quint name in a form of the module `index`. One that module doesn't
    /// declare keeps its name, for the loader to refuse as it names it.
    fn move_of_module(&self, index: usize, of: usize, text: &str, span: Span) -> Result<Name, Refusal> {
        let declared = self.quint_moves.get(text).into_iter().flatten();
        match declared.into_iter().find(|(module, _)| *module == of) {
            Some((_, wire)) => Ok(wire.clone()),
            None => self.lowering.name_of(index, text, span),
        }
    }

    /// An action of whichever record module declares it, by its Quint name in a form of the app module: that module's
    /// record type and the action's wire name. Two modules declaring it is a name that names no one move, refused.
    fn move_of_any_module(&self, index: usize, text: &str, span: Span) -> Result<(Option<Name>, Name), Refusal> {
        match self.quint_moves.get(text).map(Vec::as_slice) {
            Some([(module, wire)]) => Ok((self.lowering.records.get(module).cloned(), wire.clone())),
            Some([_, _, ..]) => self.lowering.refuse_named(index, span, Reason::AmbiguousMove, text),
            _ => Ok((None, self.lowering.name_of(index, text, span)?)),
        }
    }

    fn marked_field<'r>(
        &self,
        index: usize,
        record: &'r mut Record,
        field: &str,
        span: Span,
    ) -> Result<&'r mut Field, Refusal> {
        let name = self.lowering.wire(index, field, span)?;
        match record.fields.iter_mut().find(|declared| declared.name == name) {
            Some(found) => Ok(found),
            None => self
                .lowering
                .refuse_named(index, span, Reason::MissingDeclaration, field),
        }
    }

    // ---- actions ----

    fn read_actions(&mut self, index: usize) -> Result<Vec<Action>, Refusal> {
        let Some(module) = self.program().module(index) else {
            return Ok(Vec::new());
        };
        let Some(record) = self.lowering.records.get(&index).cloned() else {
            return Ok(Vec::new());
        };
        let Some(moves) = moves_of(module) else {
            return self.not_literal(index, module.module.span, "moves");
        };
        let mut actions = Vec::new();
        for one in &moves {
            actions.push(self.read_action(index, module, &record, one)?);
        }
        self.refuse_marks_of_no_move(index, module, &actions)?;
        Ok(actions)
    }

    /// A mark about a move reads as nothing if it names no move of this module, or no key of that move's input.
    /// `read_action` takes each mark by the names it holds, so nothing else would see one that names neither.
    fn refuse_marks_of_no_move(&self, index: usize, module: &Indexed<'a>, actions: &[Action]) -> Result<(), Refusal> {
        for mark in value_of(module, "marks").and_then(list_items).unwrap_or_default() {
            let Some((form, Some(payload))) = constructor_of(mark) else {
                continue;
            };
            let named = match form {
                "Published" => text_of(payload),
                "MoveSays" | "KeyFromPrincipal" | "KeyActingFor" | "KeyCommitTime" | "KeyStoredBytes"
                | "KeyFromSpec" => field_of(payload, "move").and_then(text_of),
                _ => continue,
            };
            let Some(named) = named else {
                return self.not_literal(index, mark.span, form);
            };
            let wire = self.lowering.wire(index, named, mark.span)?;
            let Some(action) = actions.iter().find(|action| action.name == wire) else {
                return self
                    .lowering
                    .refuse_named(index, mark.span, Reason::MissingDeclaration, named);
            };
            if let Some(key) = field_of(payload, "key").and_then(text_of) {
                let wire = self.lowering.wire(index, key, mark.span)?;
                if !action.input.keys.iter().any(|declared| declared.name == wire) {
                    return self
                        .lowering
                        .refuse_named(index, mark.span, Reason::MissingDeclaration, key);
                }
            }
        }
        Ok(())
    }

    fn part_of_move(
        &mut self,
        index: usize,
        module: &Indexed<'a>,
        one: &crate::forms::MoveForm<'a>,
        suffix: &str,
    ) -> Result<&'a OperatorDefinition<'a>, Refusal> {
        let mut named = String::from(one.name);
        named.push_str(suffix);
        match module.definitions.get_key_value(named.as_str()) {
            Some((name, definition)) => {
                self.lowering.used.insert((index, *name));
                Ok(*definition)
            }
            None => self
                .lowering
                .refuse_named(index, one.span, Reason::MissingDeclaration, &named),
        }
    }

    /// What a move's guard and apply hold in their parameters.
    fn env_of_move(
        &mut self,
        index: usize,
        record: &Name,
        one: &crate::forms::MoveForm<'a>,
        definition: &'a OperatorDefinition<'a>,
    ) -> Result<Env<'a>, Refusal> {
        let names = parameter_names(definition);
        let (view, input, context) = match (names.as_slice(), one.from.is_some()) {
            ([Some(view), Some(input), Some(context)], true) => (Some(*view), *input, *context),
            ([Some(input), Some(context)], false) => (None, *input, *context),
            _ => {
                return self
                    .lowering
                    .refuse_named(index, definition.span, Reason::ApplyNotAMove, one.name);
            }
        };
        let mut env: Env<'a> = Vec::new();
        if let Some(view) = view {
            let held = if self.has_children(record) {
                Held::View {
                    record: record.clone(),
                    module: index,
                }
            } else {
                Held::Value(Lowered {
                    expr: Ir::This,
                    shape: Shape::Record(record.clone()),
                    nodes: 1,
                })
            };
            env.push((view, held));
        }
        env.push((input, Held::Input));
        env.push((context, Held::Context));
        Ok(env)
    }

    fn has_children(&self, record: &Name) -> bool {
        self.program()
            .modules
            .iter()
            .filter(|module| is_authored(module))
            .any(|module| crate::forms::parent_of(module) == Some(record.as_str()))
    }

    fn read_action(
        &mut self,
        index: usize,
        module: &Indexed<'a>,
        record: &Name,
        one: &crate::forms::MoveForm<'a>,
    ) -> Result<Action, Refusal> {
        let name = self.lowering.wire(index, one.name, one.span)?;
        let sources = match &one.from {
            None => Sources::Absent,
            Some(statuses) => {
                let mut from = Vec::new();
                for status in *statuses {
                    let Some((label, None)) = constructor_of(status) else {
                        return self.not_literal(index, status.span, "a status");
                    };
                    from.push(self.lowering.wire(index, label, status.span)?);
                }
                if one.opening {
                    Sources::Opening(from)
                } else {
                    Sources::Statuses(from)
                }
            }
        };
        let guard_definition = self.part_of_move(index, module, one, "_guard")?;
        let apply_definition = self.part_of_move(index, module, one, "_apply")?;
        let input = self.read_input(index, module, one, apply_definition)?;
        let guard_env = self.env_of_move(index, record, one, guard_definition)?;
        let mut guard = Vec::new();
        let Some(guard_body) = &guard_definition.body else {
            return self
                .lowering
                .refuse_named(index, guard_definition.span, Reason::DefinitionWithNoBody, one.name);
        };
        self.guard_chain(index, guard_body, &guard_env, DepthLeft::of(RECURSION), &mut guard)?;

        let apply_env = self.env_of_move(index, record, one, apply_definition)?;
        let Some(apply_body) = &apply_definition.body else {
            return self
                .lowering
                .refuse_named(index, apply_definition.span, Reason::DefinitionWithNoBody, one.name);
        };
        let (effects, follow_ons) = self.read_apply(
            index,
            record,
            one.from.is_none(),
            apply_body,
            &apply_env,
            DepthLeft::of(RECURSION),
        )?;
        let (mut published, mut sentence) = (false, None);
        if let Some(items) = value_of(module, "marks").and_then(list_items) {
            for mark in items {
                match constructor_of(mark) {
                    Some(("Published", Some(payload))) if text_of(payload) == Some(one.name) => published = true,
                    Some(("MoveSays", Some(payload)))
                        if field_of(payload, "move").and_then(text_of) == Some(one.name) =>
                    {
                        sentence = Some(Sentence(
                            (self.literal_text(index, payload, "says")?.to_string()).into(),
                        ));
                    }
                    Some(_) | None => {}
                }
            }
        }
        Ok(Action {
            name,
            record: record.clone(),
            sources,
            input,
            guard,
            effects,
            follow_ons,
            published,
            sentence,
        })
    }

    /// An action's closed input: the keys of the record type its apply names, or none for `NoInput`.
    fn read_input(
        &mut self,
        index: usize,
        module: &Indexed<'a>,
        one: &crate::forms::MoveForm<'a>,
        apply: &'a OperatorDefinition<'a>,
    ) -> Result<InputSchema, Refusal> {
        let Some((parameters, _)) = annotated(apply) else {
            return self
                .lowering
                .refuse_named(index, apply.span, Reason::NotFullyTyped, one.name);
        };
        let Some(ty) = parameters.iter().rev().nth(1).copied() else {
            return self
                .lowering
                .refuse_named(index, apply.span, Reason::ApplyNotAMove, one.name);
        };
        let lowered = self.ir_type_of_input(index, ty)?;
        let mut keys = Vec::new();
        let IrType::Record(fields) = lowered else {
            return Ok(InputSchema { keys });
        };
        for (name, key_type) in by_name(fields) {
            let source = self.source_of_key(index, module, one.name, name.as_str())?;
            keys.push(InputKey {
                name,
                ty: key_type,
                source,
            });
        }
        Ok(InputSchema { keys })
    }

    /// `NoInput` is no record at all, and any other input is a record of keys.
    fn ir_type_of_input(&self, index: usize, ty: &'a Type<'a>) -> Result<IrType, Refusal> {
        if let TypeKind::Named(name) = &ty.kind
            && name.last().text == "NoInput"
        {
            return Ok(IrType::Bool);
        }
        let lowered = self.ir_type(index, ty, &BTreeMap::new(), DepthLeft::of(RECURSION))?;
        if matches!(lowered, IrType::Record(_)) {
            Ok(lowered)
        } else {
            self.lowering.refuse(index, ty.span, Reason::TypeNotInTheIr)
        }
    }

    /// Where a key's value comes from: a mark says if the kernel gives it (S-IR-06).
    fn source_of_key(
        &self,
        index: usize,
        module: &Indexed<'a>,
        move_name: &str,
        key: &str,
    ) -> Result<InputSource, Refusal> {
        let Some(items) = value_of(module, "marks").and_then(list_items) else {
            return Ok(InputSource::Caller);
        };
        for mark in items {
            let Some((form, Some(payload))) = constructor_of(mark) else {
                continue;
            };
            // A mark names a key by its Quint name, as it does a field, and `key` is its wire name.
            let is_this_key = field_of(payload, "move").and_then(text_of) == Some(move_name)
                && field_of(payload, "key").and_then(text_of).is_some_and(|marked| {
                    self.lowering
                        .wire(index, marked, mark.span)
                        .is_ok_and(|wire| wire.as_str() == key)
                });
            if !is_this_key {
                continue;
            }
            let source = match form {
                "KeyFromPrincipal" => ServerSource::Principal,
                "KeyActingFor" => ServerSource::ActingFor,
                "KeyCommitTime" => ServerSource::CommitTime,
                "KeyStoredBytes" => ServerSource::StoredBytes,
                "KeyFromSpec" => ServerSource::Spec(self.spec_value(index, payload)?),
                _ => continue,
            };
            return Ok(InputSource::Server(source));
        }
        Ok(InputSource::Caller)
    }

    fn spec_value(&self, index: usize, payload: &'a Expr<'a>) -> Result<Value, Refusal> {
        let held = self.literal_field(index, payload, "value")?;
        let Some((form, Some(inner))) = constructor_of(held) else {
            return self.not_literal(index, held.span, "value");
        };
        match (form, &inner.kind) {
            ("SpecInt", _) => Ok(Value::Int(Int::from_i128(self.literal_int(index, inner)?))),
            ("SpecText", ExprKind::Text(text)) => Ok(Value::Text(text.text.to_string().into())),
            ("SpecBool", ExprKind::Boolean(value)) => Ok(Value::Bool(*value)),
            _ => self.not_literal(index, held.span, form),
        }
    }

    /// A guard: a chain of `require`, through `and` and through helpers that are chains themselves.
    fn guard_chain(
        &mut self,
        module: usize,
        expr: &'a Expr<'a>,
        env: &Env<'a>,
        depth: DepthLeft,
        out: &mut Vec<Require>,
    ) -> Result<(), Refusal> {
        let below = depth
            .deeper()
            .map_err(|reached| self.lowering.limit_at(module, expr.span, reached))?;
        if matches!(expr.kind, ExprKind::Boolean(true)) {
            return Ok(());
        }
        if let ExprKind::AndBlock(items) = &expr.kind {
            for item in items {
                self.guard_chain(module, item, env, below.child(), out)?;
            }
            return Ok(());
        }
        if let ExprKind::Binary {
            operator: BinaryOperator::And,
            left,
            right,
        } = &expr.kind
        {
            self.guard_chain(module, left, env, below.child(), out)?;
            return self.guard_chain(module, right, env, below.child(), out);
        }
        if let ExprKind::Let { definitions, body } = &expr.kind {
            let mut inner = env.clone();
            for definition in definitions {
                self.bind_let(module, definition, &mut inner, below.child())?;
            }
            return self.guard_chain(module, body, &inner, below.child(), out);
        }
        let ExprKind::Call { operator, arguments } = &expr.kind else {
            return self.lowering.refuse(module, expr.span, Reason::GuardNotAChain);
        };
        let named = operator.last().text;
        if named == "and" && operator.as_plain().is_some() {
            for item in arguments {
                self.guard_chain(module, item, env, below.child(), out)?;
            }
            return Ok(());
        }
        let Some(Found::Definition {
            module: behind,
            definition,
        }) = self.program().find_value(module, operator)
        else {
            return self.lowering.refuse(module, expr.span, Reason::GuardNotAChain);
        };
        if named == "require" && self.program().is_from_library(behind) {
            let [condition, sentence] = arguments.as_slice() else {
                return self.lowering.refuse(module, expr.span, Reason::GuardNotAChain);
            };
            let Some(sentence) = text_of(sentence) else {
                return self.lowering.refuse(module, sentence.span, Reason::SentenceNotLiteral);
            };
            let condition = self.lowering.lower_value(module, condition, env, below.child())?;
            out.push(Require {
                condition: condition.expr,
                sentence: Sentence(sentence.to_string().into()),
            });
            return Ok(());
        }
        self.lowering.used.insert((behind, named));
        let Some(body) = &definition.body else {
            return self.lowering.refuse(module, expr.span, Reason::GuardNotAChain);
        };
        let parameters = parameter_names(definition);
        if parameters.len() != arguments.len() {
            return self.lowering.refuse(module, expr.span, Reason::WrongArgumentCount);
        }
        let mut inner: Env<'a> = Vec::new();
        for (parameter, argument) in parameters.iter().zip(arguments) {
            let held = self.lowering.lower(module, argument, env, below.child())?;
            if let Some(name) = parameter {
                inner.push((name, held));
            }
        }
        self.guard_chain(behind, body, &inner, below.child(), out)
    }

    fn bind_let(
        &mut self,
        module: usize,
        definition: &'a temper_quint_parser::Definition<'a>,
        env: &mut Env<'a>,
        depth: DepthLeft,
    ) -> Result<(), Refusal> {
        let below = depth
            .deeper()
            .map_err(|reached| self.lowering.limit_at(module, Span { start: 0, end: 0 }, reached))?;
        let temper_quint_parser::Definition::Operator(inner) = definition else {
            return Err(Refusal::plain(
                self.text_of(module),
                Span { start: 0, end: 0 },
                Reason::Destructuring,
            ));
        };
        let Some(body) = &inner.body else {
            return self.lowering.refuse(module, inner.span, Reason::DefinitionWithNoBody);
        };
        if !parameter_names(inner).is_empty() {
            return self.lowering.refuse(module, inner.span, Reason::NextNotAView);
        }
        let held = self.lowering.lower(module, body, env, below.child())?;
        env.push((inner.name.last().text, held));
        Ok(())
    }

    /// An apply: `{ next: ..., follow: [...] }`, through definitions in front of it and helpers.
    fn read_apply(
        &mut self,
        module: usize,
        record: &Name,
        first_move: bool,
        expr: &'a Expr<'a>,
        env: &Env<'a>,
        depth: DepthLeft,
    ) -> Result<(Vec<Effect>, Vec<FollowOn>), Refusal> {
        let below = depth
            .deeper()
            .map_err(|reached| self.lowering.limit_at(module, expr.span, reached))?;
        if let ExprKind::Record { spread: None, .. } = &expr.kind {
            let (Some(next), Some(follow)) = (field_of(expr, "next"), field_of(expr, "follow")) else {
                return self.lowering.refuse(module, expr.span, Reason::ApplyNotAMove);
            };
            let (effects, set) = self.read_next(module, record, first_move, next, env, below.child())?;
            let when = self.left_by(record, first_move, set);
            let mut follow_ons = Vec::new();
            self.read_follows(module, follow, env, below.child(), &mut follow_ons, &when)?;
            return Ok((effects, follow_ons));
        }
        if let ExprKind::Let { definitions, body } = &expr.kind {
            let mut inner = env.clone();
            for definition in definitions {
                self.bind_let(module, definition, &mut inner, below.child())?;
            }
            return self.read_apply(module, record, first_move, body, &inner, below.child());
        }
        let ExprKind::Call { operator, arguments } = &expr.kind else {
            return self.lowering.refuse(module, expr.span, Reason::ApplyNotAMove);
        };
        let Some(Found::Definition {
            module: behind,
            definition,
        }) = self.program().find_value(module, operator)
        else {
            return self.lowering.refuse(module, expr.span, Reason::ApplyNotAMove);
        };
        self.lowering.used.insert((behind, operator.last().text));
        let (Some(body), parameters) = (&definition.body, parameter_names(definition)) else {
            return self.lowering.refuse(module, expr.span, Reason::ApplyNotAMove);
        };
        let mut inner: Env<'a> = Vec::new();
        for (parameter, argument) in parameters.iter().zip(arguments) {
            let held = self.lowering.lower(module, argument, env, below.child())?;
            if let Some(name) = parameter {
                inner.push((name, held));
            }
        }
        self.read_apply(behind, record, first_move, body, &inner, below.child())
    }

    /// What a move's `next` changes, each effect reading the records as they were before the move.
    fn read_next(
        &mut self,
        module: usize,
        record: &Name,
        first_move: bool,
        next: &'a Expr<'a>,
        env: &Env<'a>,
        depth: DepthLeft,
    ) -> Result<(Vec<Effect>, Option<Ir>), Refusal> {
        let below = depth
            .deeper()
            .map_err(|reached| self.lowering.limit_at(module, next.span, reached))?;
        let mut effects = Vec::new();
        let status = self.statuses.get(record).map(|(field, _)| field.clone());
        let mut left = None;
        let is_view = !first_move && self.has_children(record);
        if !is_view {
            let identity = (!first_move).then_some(Ir::This);
            let changed = self.next_fields(module, record, identity.as_ref(), next, env, below.child())?;
            for (field, value) in changed {
                if status.as_ref() == Some(&field) {
                    left = Some(value.expr.clone());
                }
                effects.push(Effect::Set {
                    on: Target::This,
                    field,
                    value: value.expr,
                });
            }
            return Ok((effects, left));
        }
        let ExprKind::Record { spread, fields } = &next.kind else {
            return self.lowering.refuse(module, next.span, Reason::NextNotAView);
        };
        if let Some(spread) = spread {
            let held = self.lowering.lower(module, spread, env, below.child())?;
            if !matches!(held, Held::View { .. }) {
                return self.lowering.refuse(module, spread.span, Reason::NextNotAView);
            }
        }
        for field in fields {
            match field.label.text {
                "self" => {
                    let identity = Ir::This;
                    let changed =
                        self.next_fields(module, record, Some(&identity), &field.value, env, below.child())?;
                    for (name, value) in changed {
                        if status.as_ref() == Some(&name) {
                            left = Some(value.expr.clone());
                        }
                        effects.push(Effect::Set {
                            on: Target::This,
                            field: name,
                            value: value.expr,
                        });
                    }
                }
                "id" => {}
                label => {
                    let child = self.lowering.child_of_view(module, label, field.label.span)?;
                    self.child_effects(module, &child, &field.value, env, below.child(), &mut effects)?;
                }
            }
        }
        Ok((effects, left))
    }

    /// A child type's table after the move: what it was, with a new child by `put` and a changed one by `set`.
    fn child_effects(
        &mut self,
        module: usize,
        child: &Name,
        expr: &'a Expr<'a>,
        env: &Env<'a>,
        depth: DepthLeft,
        effects: &mut Vec<Effect>,
    ) -> Result<(), Refusal> {
        let below = depth
            .deeper()
            .map_err(|reached| self.lowering.limit_at(module, expr.span, reached))?;
        let called = table_call(expr);
        let Some((operator, table, key, row)) = called else {
            let held = self.lowering.lower_value(module, expr, env, below.child())?;
            if held.expr == Ir::Table(child.clone()) {
                return Ok(());
            }
            return self.lowering.refuse(module, expr.span, Reason::NextNotAView);
        };
        self.child_effects(module, child, table, env, below.child(), effects)?;
        let key = self.lowering.lower_value(module, key, env, below.child())?;
        match operator {
            "put" => {
                let fields = self.next_fields(module, child, None, row, env, below.child())?;
                effects.push(Effect::Spawn {
                    record: child.clone(),
                    id: key.expr,
                    fields: fields.into_iter().map(|(name, value)| (name, value.expr)).collect(),
                });
                Ok(())
            }
            "set" => {
                let identity = Ir::Binary(
                    BinaryOp::Get,
                    Box::new(Ir::Table(child.clone())),
                    Box::new(key.expr.clone()),
                );
                let changed = self.next_fields(module, child, Some(&identity), row, env, below.child())?;
                for (field, value) in changed {
                    effects.push(Effect::Set {
                        on: Target::Child {
                            record: child.clone(),
                            id: key.expr.clone(),
                        },
                        field,
                        value: value.expr,
                    });
                }
                Ok(())
            }
            _ => self.lowering.refuse(module, expr.span, Reason::NextNotAView),
        }
    }

    /// The fields a next record gives that differ from `identity`, the record as it stands, if it stands.
    fn next_fields(
        &mut self,
        module: usize,
        record: &Name,
        identity: Option<&Ir>,
        expr: &'a Expr<'a>,
        env: &Env<'a>,
        depth: DepthLeft,
    ) -> Result<BTreeMap<Name, Lowered>, Refusal> {
        let below = depth
            .deeper()
            .map_err(|reached| self.lowering.limit_at(module, expr.span, reached))?;
        let field_of_identity = |field: &Name| {
            identity.map(|of| Ir::Field {
                of: Box::new(of.clone()),
                record: record.clone(),
                field: field.clone(),
            })
        };
        if let ExprKind::Record { spread, fields } = &expr.kind {
            let mut changed = match spread {
                Some(spread) => self.next_fields(module, record, identity, spread, env, below.child())?,
                None => BTreeMap::new(),
            };
            for field in fields {
                let name = self
                    .lowering
                    .field_wire(record, field.label.text, module, field.label.span)?;
                let value = self.lowering.lower_value(module, &field.value, env, below.child())?;
                if field_of_identity(&name).as_ref() == Some(&value.expr) {
                    changed.remove(&name);
                } else {
                    changed.insert(name, value);
                }
            }
            return Ok(changed);
        }
        if let ExprKind::If { branches, otherwise } = &expr.kind {
            let mut result = self.next_fields(module, record, identity, otherwise, env, below.child())?;
            for branch in branches.iter().rev() {
                let condition = self
                    .lowering
                    .lower_value(module, &branch.condition, env, below.child())?;
                let then = self.next_fields(module, record, identity, &branch.then, env, below.child())?;
                result = self.merge_branches(module, expr.span, &condition, then, result, &field_of_identity)?;
            }
            return Ok(result);
        }
        if let ExprKind::Let { definitions, body } = &expr.kind {
            let mut inner = env.clone();
            for definition in definitions {
                self.bind_let(module, definition, &mut inner, below.child())?;
            }
            return self.next_fields(module, record, identity, body, &inner, below.child());
        }
        let held = self.lowering.lower_value(module, expr, env, below.child())?;
        if identity == Some(&held.expr) {
            Ok(BTreeMap::new())
        } else {
            self.lowering.refuse(module, expr.span, Reason::NextNotAView)
        }
    }

    /// One `if` over two next records: each field either branch changes takes its value by the condition, and
    /// a branch that leaves it keeps what it is.
    fn merge_branches(
        &mut self,
        module: usize,
        span: Span,
        condition: &Lowered,
        then: BTreeMap<Name, Lowered>,
        otherwise: BTreeMap<Name, Lowered>,
        unchanged: &impl Fn(&Name) -> Option<Ir>,
    ) -> Result<BTreeMap<Name, Lowered>, Refusal> {
        let mut names: BTreeSet<Name> = then.keys().cloned().collect();
        names.extend(otherwise.keys().cloned());
        let mut merged = BTreeMap::new();
        for name in names {
            let side = |map: &BTreeMap<Name, Lowered>| -> Option<Ir> {
                map.get(&name)
                    .map(|value| value.expr.clone())
                    .or_else(|| unchanged(&name))
            };
            let (Some(when_then), Some(when_not)) = (side(&then), side(&otherwise)) else {
                return self.lowering.refuse(module, span, Reason::NextNotAView);
            };
            let nodes = condition
                .nodes
                .saturating_add(then.get(&name).map_or(1, |value| value.nodes))
                .saturating_add(otherwise.get(&name).map_or(1, |value| value.nodes));
            merged.insert(
                name,
                Lowered {
                    expr: Ir::If {
                        condition: Box::new(condition.expr.clone()),
                        then: Box::new(when_then),
                        otherwise: Box::new(when_not),
                    },
                    shape: Shape::Plain,
                    nodes,
                },
            );
        }
        Ok(merged)
    }

    // ---- follow-ons ----

    /// What a move's follow-ons happen on, before any condition: every status, and the status its effects leave, which
    /// is the one they set it to, or the record's own status when they leave it as it is.
    fn left_by(&self, record: &Name, first_move: bool, set: Option<Ir>) -> LeftIn {
        let Some((field, all)) = self.statuses.get(record).cloned() else {
            return LeftIn {
                left: None,
                all: BTreeSet::new(),
                under: BTreeSet::new(),
            };
        };
        let unchanged = (!first_move).then(|| Ir::Field {
            of: Box::new(Ir::This),
            record: record.clone(),
            field,
        });
        LeftIn {
            left: set.or(unchanged),
            under: all.clone(),
            all,
        }
    }

    /// The statuses a condition on the status a move leaves holds for, read as it is written: that status compared with
    /// one of the record's statuses by `==` or `!=`, joined by `and`, `or` and `not`. The status is read as the move
    /// leaves it, `left`. Anything else reads more than that status, and is none.
    fn statuses_where(
        &mut self,
        module: usize,
        condition: &'a Expr<'a>,
        env: &Env<'a>,
        depth: DepthLeft,
        (left, all): (&Ir, &BTreeSet<Name>),
    ) -> Result<Option<BTreeSet<Name>>, Refusal> {
        let below = depth
            .deeper()
            .map_err(|reached| self.lowering.limit_at(module, condition.span, reached))?;
        let compared = |op: &BinaryOperator| matches!(op, BinaryOperator::Equal | BinaryOperator::NotEqual);
        if let ExprKind::Binary {
            operator,
            left: one,
            right: two,
        } = &condition.kind
            && compared(operator)
        {
            let mut named = self.status_named(module, (one.as_ref(), two.as_ref()), env, below.child(), (left, all))?;
            if named.is_none() {
                named = self.status_named(module, (two.as_ref(), one.as_ref()), env, below.child(), (left, all))?;
            }
            let Some(named) = named else {
                return Ok(None);
            };
            let is = BTreeSet::from([named]);
            return Ok(Some(if *operator == BinaryOperator::Equal {
                is
            } else {
                all.difference(&is).cloned().collect()
            }));
        }
        let joined = |op: &BinaryOperator| matches!(op, BinaryOperator::And | BinaryOperator::Or);
        if let ExprKind::Binary {
            operator,
            left: one,
            right: two,
        } = &condition.kind
            && joined(operator)
        {
            let both = *operator == BinaryOperator::And;
            return self.statuses_joined(
                module,
                ([one.as_ref(), two.as_ref()], condition.span),
                both,
                env,
                below.child(),
                (left, all),
            );
        }
        if let ExprKind::AndBlock(items) = &condition.kind {
            return self.statuses_joined(module, (items, condition.span), true, env, below.child(), (left, all));
        }
        if let ExprKind::OrBlock(items) = &condition.kind {
            return self.statuses_joined(module, (items, condition.span), false, env, below.child(), (left, all));
        }
        if let ExprKind::Call { operator, arguments } = &condition.kind
            && operator.as_plain().is_some()
            && let [inner] = arguments.as_slice()
            && operator.last().text == "not"
        {
            let holds = self.statuses_where(module, inner, env, below.child(), (left, all))?;
            return Ok(holds.map(|holds| all.difference(&holds).cloned().collect()));
        }
        Ok(None)
    }

    /// The statuses a run of conditions holds for, all of them or any.
    fn statuses_joined(
        &mut self,
        module: usize,
        (items, span): (impl IntoIterator<Item = &'a Expr<'a>>, Span),
        both: bool,
        env: &Env<'a>,
        depth: DepthLeft,
        (left, all): (&Ir, &BTreeSet<Name>),
    ) -> Result<Option<BTreeSet<Name>>, Refusal> {
        let below = depth
            .deeper()
            .map_err(|reached| self.lowering.limit_at(module, span, reached))?;
        let mut so_far = if both { all.clone() } else { BTreeSet::new() };
        for item in items {
            let Some(holds) = self.statuses_where(module, item, env, below.child(), (left, all))? else {
                return Ok(None);
            };
            so_far = if both {
                so_far.intersection(&holds).cloned().collect()
            } else {
                so_far.union(&holds).cloned().collect()
            };
        }
        Ok(Some(so_far))
    }

    /// The status `status` names, if `read` is the status the move leaves, as `left` is, and `status` one of the
    /// record's statuses, each compared whole as the lowering writes it.
    fn status_named(
        &mut self,
        module: usize,
        (read, status): (&'a Expr<'a>, &'a Expr<'a>),
        env: &Env<'a>,
        depth: DepthLeft,
        (left, all): (&Ir, &BTreeSet<Name>),
    ) -> Result<Option<Name>, Refusal> {
        let below = depth
            .deeper()
            .map_err(|reached| self.lowering.limit_at(module, read.span, reached))?;
        let read = self.lowering.lower_value(module, read, env, below.child())?;
        if read.expr != *left {
            return Ok(None);
        }
        let status = self.lowering.lower_value(module, status, env, below.child())?;
        let is = |name: &&Name| {
            status.expr
                == Ir::Variant {
                    name: (*name).clone(),
                    payload: None,
                }
        };
        Ok(all.iter().find(is).cloned())
    }

    /// The follow-ons a move's `follow` gives, each under the statuses a condition on the status the move leaves holds
    /// for, if it is under one: a `WhenLeft` with those statuses goes right before it, one under every status goes alone,
    /// and one under none can't happen, so it goes nowhere (S-WORK-01, S-IR-04). A message if any goes right after the
    /// `WhenHolds` its form gives it, and one follow-on stands under one condition at most, so a message if any under a
    /// condition on the status left is refused.
    fn read_follows(
        &mut self,
        module: usize,
        expr: &'a Expr<'a>,
        env: &Env<'a>,
        depth: DepthLeft,
        out: &mut Vec<FollowOn>,
        when: &LeftIn,
    ) -> Result<(), Refusal> {
        let below = depth
            .deeper()
            .map_err(|reached| self.lowering.limit_at(module, expr.span, reached))?;
        if let Some(items) = list_items(expr) {
            for item in items {
                let (holds, follow_on) = self.read_follow(module, item, env, below.child())?;
                if when.under != when.all {
                    if holds.is_some() {
                        return self.lowering.refuse_named(
                            module,
                            item.span,
                            Reason::FollowOnNotLiteral,
                            "SendToRecordIfAny",
                        );
                    }
                    if when.under.is_empty() {
                        continue;
                    }
                    out.push(FollowOn::WhenLeft {
                        statuses: when.under.iter().cloned().collect(),
                    });
                }
                out.extend(holds);
                out.push(follow_on);
            }
            return Ok(());
        }
        if let ExprKind::If { branches, otherwise } = &expr.kind {
            let Some(left) = when.left.clone() else {
                return self.lowering.refuse(module, expr.span, Reason::FollowOnNotLiteral);
            };
            let mut remaining = when.under.clone();
            for branch in branches {
                // A condition that reads anything but the status the move leaves leaves the follow-ons no list.
                let Some(holds) =
                    self.statuses_where(module, &branch.condition, env, below.child(), (&left, &when.all))?
                else {
                    return self.lowering.refuse(module, expr.span, Reason::FollowOnNotLiteral);
                };
                let here = LeftIn {
                    under: remaining.intersection(&holds).cloned().collect(),
                    ..when.clone()
                };
                self.read_follows(module, &branch.then, env, below.child(), out, &here)?;
                remaining = remaining.difference(&holds).cloned().collect();
            }
            let rest = LeftIn {
                under: remaining,
                ..when.clone()
            };
            return self.read_follows(module, otherwise, env, below.child(), out, &rest);
        }
        if let ExprKind::MethodCall {
            receiver,
            operator,
            arguments,
        } = &expr.kind
            && operator.last().text == "concat"
        {
            self.read_follows(module, receiver, env, below.child(), out, when)?;
            for argument in arguments {
                self.read_follows(module, argument, env, below.child(), out, when)?;
            }
            return Ok(());
        }
        if let ExprKind::Let { definitions, body } = &expr.kind {
            let mut inner = env.clone();
            for definition in definitions {
                self.bind_let(module, definition, &mut inner, below.child())?;
            }
            return self.read_follows(module, body, &inner, below.child(), out, when);
        }
        self.lowering.refuse(module, expr.span, Reason::FollowOnNotLiteral)
    }

    /// One follow-on of a `follow` list, with the `WhenHolds` it goes right after if its form gives it one: a message
    /// if any goes under one on what its `to` holds, read on the records before the move, and goes, while that holds an
    /// id, to the record the id names, which a match on that same value with its one arm reads (S-WORK-01, S-IR-04).
    fn read_follow(
        &mut self,
        module: usize,
        expr: &'a Expr<'a>,
        env: &Env<'a>,
        depth: DepthLeft,
    ) -> Result<(Option<FollowOn>, FollowOn), Refusal> {
        let below = depth
            .deeper()
            .map_err(|reached| self.lowering.limit_at(module, expr.span, reached))?;
        let Some((form, payload)) = constructor_of(expr) else {
            return self.lowering.refuse(module, expr.span, Reason::FollowOnNotLiteral);
        };
        let Some(payload) = payload else {
            return self
                .lowering
                .refuse_named(module, expr.span, Reason::FollowOnNotLiteral, form);
        };
        let value_of_field = |reading: &mut Self, label: &str| -> Result<Lowered, Refusal> {
            let held = reading.literal_field(module, payload, label)?;
            reading.lowering.lower_value(module, held, env, below.child())
        };
        let mut holds = None;
        let follow_on = match form {
            "Intent" => {
                let (action, input, _) = self.read_move_value((module, Some(module)), payload, env, below.child())?;
                FollowOn::Intent {
                    action,
                    on: Target::This,
                    input: input.into(),
                }
            }
            "IntentOnChild" => {
                let id = self.lower_child_key(
                    module,
                    self.literal_field(module, payload, "child")?,
                    env,
                    below.child(),
                )?;
                let (action, input, owner) = self.read_move_value(
                    (module, None),
                    self.literal_field(module, payload, "msg")?,
                    env,
                    below.child(),
                )?;
                let Some(record) = owner.and_then(|owner| self.lowering.records.get(&owner).cloned()) else {
                    return self.lowering.refuse(module, expr.span, Reason::MoveValueNotLiteral);
                };
                FollowOn::Intent {
                    action,
                    on: Target::Child { record, id: id.expr },
                    input: input.into(),
                }
            }
            "SendToRecord" => {
                let to = value_of_field(self, "to")?;
                let (action, input, owner) = self.read_move_value(
                    (module, None),
                    self.literal_field(module, payload, "msg")?,
                    env,
                    below.child(),
                )?;
                let record = self.receiver_of(module, owner, expr.span)?;
                let paths = self.read_paths(module, self.literal_field(module, payload, "paths")?)?;
                FollowOn::Message {
                    record,
                    action,
                    to: to.expr,
                    input: input.into(),
                    paths,
                }
            }
            "SendToRecordIfAny" => {
                let to = value_of_field(self, "to")?;
                let (action, input, owner) = self.read_move_value(
                    (module, None),
                    self.literal_field(module, payload, "msg")?,
                    env,
                    below.child(),
                )?;
                let record = self.receiver_of(module, owner, expr.span)?;
                let paths = self.read_paths(module, self.literal_field(module, payload, "paths")?)?;
                let some = self.lowering.name_of(module, "Some", expr.span)?;
                let id = self.lowering.name_of(module, "id", expr.span)?;
                holds = Some(FollowOn::WhenHolds {
                    of: to.expr.clone(),
                    variant: some.clone(),
                });
                FollowOn::Message {
                    record,
                    action,
                    to: Ir::Match {
                        on: Box::new(to.expr),
                        arms: vec![IrArm {
                            variant: some,
                            bound: Some(id.clone()),
                            body: Ir::Bound(id),
                        }],
                    },
                    input: input.into(),
                    paths,
                }
            }
            "SendToApp" => {
                let alias = self.literal_name(module, payload, "alias")?;
                let (action, input, _) = self.read_move_value(
                    (module, None),
                    self.literal_field(module, payload, "msg")?,
                    env,
                    below.child(),
                )?;
                let foreign_id = match self.literal_option(module, payload, "foreign_id")? {
                    Some(inner) => Some(self.lowering.lower_value(module, inner, env, below.child())?.expr),
                    None => None,
                };
                let paths = self.read_paths(module, self.literal_field(module, payload, "paths")?)?;
                FollowOn::ToOtherApp(AppMessage {
                    alias,
                    action,
                    foreign_id,
                    input: input.into(),
                    paths,
                })
            }
            "ArmTimer" => {
                let timer = self.literal_name(module, payload, "timer")?;
                let (action, input, _) = self.read_move_value(
                    (module, Some(module)),
                    self.literal_field(module, payload, "input")?,
                    env,
                    below.child(),
                )?;
                self.armed.push((timer.clone(), action, module, expr.span));
                FollowOn::ArmTimer {
                    timer,
                    input: input.into(),
                }
            }
            "CancelTimer" => {
                let Some(timer) = text_of(payload) else {
                    return self.not_literal(module, payload.span, form);
                };
                FollowOn::CancelTimer {
                    timer: self.lowering.name_of(module, timer, payload.span)?,
                }
            }
            "CallOutside" => FollowOn::OutsideCall {
                destination: self.literal_name(module, payload, "destination")?,
                request: value_of_field(self, "request")?.expr,
                paths: self.read_paths(module, self.literal_field(module, payload, "paths")?)?,
            },
            "RunModule" => {
                let named = self.literal_name(module, payload, "mod")?;
                // A module's input may hand it the move's own id as it is: the whole input, or one whole field of what
                // it asks, typed, as a make's id takes it (S-IR-02, S-MODULE-04, decision 193 (a)). Read anywhere
                // else in it, the own id is refused where it stands, `OwnIdRead`, by the input lowered again with it
                // unreadable, which refuses it first.
                let read = self.reading_own_id(|reading| value_of_field(reading, "input"));
                let input = if let Ok(input) = &read
                    && own_id_only_as_it_is(&input.expr)
                {
                    input.expr.clone()
                } else {
                    match (value_of_field(self, "input"), read) {
                        (Err(refused), _) | (Ok(_), Err(refused)) => return Err(refused),
                        (Ok(_), Ok(_)) => {
                            let span = self.literal_field(module, payload, "input")?.span;
                            return self.lowering.refuse_named(module, span, Reason::OwnIdRead, "own_id");
                        }
                    }
                };
                FollowOn::ModuleCall {
                    module: named,
                    input,
                    paths: self.read_module_paths(module, self.literal_field(module, payload, "paths")?)?,
                }
            }
            "Make" | "MakeIfMissing" => {
                let record = self.literal_name(module, payload, "record")?;
                // A make's id is typed: one the kernel mints, of which nothing is lowered, or the maker's own id as it is,
                // and no other id, text or value (decisions 174 and 191 (p)).
                let given = self.literal_field(module, payload, "id")?;
                let id = if self.lowering.says_minted_id(module, given, env, below.child())? {
                    None
                } else {
                    let own = self.reading_own_id(|reading| value_of_field(reading, "id"))?;
                    if !matches!(own.expr, Ir::OwnId) {
                        return self.lowering.refuse(module, given.span, Reason::MadeIdNotOwnOrMinted);
                    }
                    Some(own.expr)
                };
                // A make's move value names the made record's module's move (S-IR-05, decision 191 (o)).
                let made = self.record_module(&record);
                let (action, input, _) = self.read_move_value(
                    (module, made),
                    self.literal_field(module, payload, "msg")?,
                    env,
                    below.child(),
                )?;
                let paths = self.read_paths(module, self.literal_field(module, payload, "paths")?)?;
                FollowOn::Make {
                    record,
                    id,
                    action,
                    input: input.into(),
                    paths,
                    if_missing: form == "MakeIfMissing",
                }
            }
            "GiveGrant" | "TakeGrant" => FollowOn::Grant(Box::new(self.read_grant(
                module,
                form == "GiveGrant",
                payload,
                env,
                below.child(),
            )?)),
            _ => {
                return self
                    .lowering
                    .refuse_named(module, expr.span, Reason::FollowOnNotLiteral, form);
            }
        };
        Ok((holds, follow_on))
    }

    /// Lowers what `read` reads where a move may read its own id, by `own_id`: a make's id, and a module call's input,
    /// which holds it only as it is, and no other place, a message's input included, since a receiver reads its sender
    /// from the kernel (S-IR-02, S-WORK-05, decisions 164 (s), 191 (j)).
    fn reading_own_id<T>(&mut self, read: impl FnOnce(&mut Self) -> Result<T, Refusal>) -> Result<T, Refusal> {
        let before = self.lowering.own_id_readable;
        self.lowering.own_id_readable = true;
        let read = read(self);
        self.lowering.own_id_readable = before;
        read
    }

    fn lower_child_key(
        &mut self,
        module: usize,
        expr: &'a Expr<'a>,
        env: &Env<'a>,
        depth: DepthLeft,
    ) -> Result<Lowered, Refusal> {
        let below = depth
            .deeper()
            .map_err(|reached| self.lowering.limit_at(module, expr.span, reached))?;
        self.lowering.lower_value(module, expr, env, below.child())
    }

    fn read_grant(
        &mut self,
        module: usize,
        gives: bool,
        payload: &'a Expr<'a>,
        env: &Env<'a>,
        depth: DepthLeft,
    ) -> Result<GrantChange, Refusal> {
        let below = depth
            .deeper()
            .map_err(|reached| self.lowering.limit_at(module, payload.span, reached))?;
        let holder = self.literal_field(module, payload, "holder")?;
        let holder = self.lowering.lower_value(module, holder, env, below.child())?.expr;
        let what = self.read_grantable(module, self.literal_field(module, payload, "what")?)?;
        let optional = |reading: &mut Self, label: &str| -> Result<Option<Ir>, Refusal> {
            match reading.literal_option(module, payload, label)? {
                Some(inner) => Ok(Some(
                    reading.lowering.lower_value(module, inner, env, below.child())?.expr,
                )),
                None => Ok(None),
            }
        };
        let scope = optional(self, "scope")?;
        let expiry = optional(self, "expiry")?;
        let budget = optional(self, "budget")?;
        let paths = self.read_paths(module, self.literal_field(module, payload, "paths")?)?;
        Ok(GrantChange {
            gives,
            holder,
            what,
            scope,
            expiry,
            budget,
            paths,
        })
    }

    fn read_grantable(&self, module: usize, expr: &'a Expr<'a>) -> Result<Grantable, Refusal> {
        let Some((form, payload)) = constructor_of(expr) else {
            return self.not_literal(module, expr.span, "what");
        };
        let named = |reading: &Self| -> Result<Name, Refusal> {
            match payload.and_then(text_of) {
                Some(text) => reading.lowering.name_of(module, text, expr.span),
                None => reading.not_literal(module, expr.span, form),
            }
        };
        Ok(match form {
            "GrantGroup" => Grantable::Group(GroupRef(named(self)?)),
            "GrantRole" => Grantable::Role(RoleRef(named(self)?)),
            "GrantClass" => Grantable::ConsequenceClass(named(self)?),
            "GrantKeyUse" => {
                let Some(payload) = payload else {
                    return self.not_literal(module, expr.span, form);
                };
                Grantable::KeyUse {
                    module: self.literal_name(module, payload, "mod")?,
                    destination: self.literal_name(module, payload, "destination")?,
                }
            }
            "GrantOwnership" => Grantable::Ownership,
            "GrantApprover" => Grantable::Approver,
            _ => return self.not_literal(module, expr.span, form),
        })
    }

    /// A move value, read off its constructor.
    /// A move value, as the action it names and its input. `first` is the record module whose moves it names first: the
    /// module's own for an intent or an arming, the record type a make names for a make. Otherwise it names the one
    /// module that declares a move of that value, or else a published move of an import; two modules declaring one is a
    /// value that names no one move, refused (S-IR-05).
    fn read_move_value(
        &mut self,
        (module, first): (usize, Option<usize>),
        expr: &'a Expr<'a>,
        env: &Env<'a>,
        depth: DepthLeft,
    ) -> Result<MoveValue, Refusal> {
        let below = depth
            .deeper()
            .map_err(|reached| self.lowering.limit_at(module, expr.span, reached))?;
        let Some((label, payload)) = constructor_of(expr) else {
            return self.lowering.refuse(module, expr.span, Reason::MoveValueNotLiteral);
        };
        let declared = self.moves.get(label).map(Vec::as_slice).unwrap_or_default();
        let preferred = declared.iter().find(|(owner, _)| Some(*owner) == first);
        let (action, owner) = match (preferred, declared) {
            (Some((owner, wire)), _) | (None, [(owner, wire)]) => (wire.clone(), Some(*owner)),
            (None, [_, _, ..]) => {
                return self
                    .lowering
                    .refuse_named(module, expr.span, Reason::AmbiguousMove, label);
            }
            (None, []) => match self.imported_moves.get(label) {
                Some(wire) => (wire.clone(), None),
                None => {
                    return self
                        .lowering
                        .refuse_named(module, expr.span, Reason::MoveValueNotLiteral, label);
                }
            },
        };
        let mut input = BTreeMap::new();
        match payload.map(|payload| (&payload.kind, payload)) {
            None => {}
            Some((ExprKind::Name(name), _)) if name.last().text == "Nothing" => {}
            Some((ExprKind::Record { spread: None, fields }, _)) => {
                for field in fields {
                    let key = self
                        .lowering
                        .wire(owner.unwrap_or(module), field.label.text, field.label.span)?;
                    let value = self.lowering.lower_value(module, &field.value, env, below.child())?;
                    input.insert(key, value.expr);
                }
            }
            Some(_) => {
                return self
                    .lowering
                    .refuse_named(module, expr.span, Reason::MoveValueNotLiteral, label);
            }
        }
        Ok((action, input, owner))
    }

    /// The record type a message's move value names a move of, which is the record the message moves.
    fn receiver_of(&self, module: usize, owner: Option<usize>, span: Span) -> Result<Name, Refusal> {
        match owner.and_then(|owner| self.lowering.records.get(&owner)) {
            Some(record) => Ok(record.clone()),
            None => self.lowering.refuse(module, span, Reason::MoveValueNotLiteral),
        }
    }

    fn read_paths(&mut self, module: usize, expr: &'a Expr<'a>) -> Result<OutcomePaths, Refusal> {
        let mut paths = OutcomePaths::default();
        // A `pure val` of paths, by its name, is as literal as what it holds.
        let mut expr = expr;
        if let ExprKind::Name(name) = &expr.kind {
            if name.last().text == "no_paths" {
                return Ok(paths);
            }
            let Some(Found::Definition {
                module: behind,
                definition,
            }) = self.program().find_value(module, name)
            else {
                return self.not_literal(module, expr.span, "paths");
            };
            let Some(body) = &definition.body else {
                return self.not_literal(module, expr.span, "paths");
            };
            self.lowering.used.insert((behind, name.last().text));
            expr = body;
        }
        let ExprKind::Record { spread, fields } = &expr.kind else {
            return self.not_literal(module, expr.span, "paths");
        };
        if let Some(spread) = spread
            && !matches!(&spread.kind, ExprKind::Name(name) if name.last().text == "no_paths")
        {
            return self.not_literal(module, expr.span, "paths");
        }
        for field in fields {
            let chosen = match constructor_of(&field.value) {
                Some(("None", None)) => None,
                Some(("Some", Some(inner))) => match text_of(inner) {
                    Some(text) => Some(self.move_named(module, text, inner.span)?),
                    None => return self.not_literal(module, inner.span, "paths"),
                },
                _ => return self.not_literal(module, field.value.span, "paths"),
            };
            match field.label.text {
                "applied" => paths.applied = chosen,
                "failed" => paths.failed = chosen,
                "unknown" => paths.unknown = chosen,
                "refused" => paths.refused = chosen,
                other => return self.not_literal(module, field.value.span, other),
            }
        }
        Ok(paths)
    }

    /// A module call's paths: for each outcome a literal list of its candidate moves, in their order (S-MODULE-06), or
    /// a `pure val` that holds one.
    fn read_module_paths(&mut self, module: usize, expr: &'a Expr<'a>) -> Result<ModulePaths, Refusal> {
        let mut paths = ModulePaths::default();
        let mut expr = expr;
        if let ExprKind::Name(name) = &expr.kind {
            if name.last().text == "no_module_paths" {
                return Ok(paths);
            }
            let Some(Found::Definition {
                module: behind,
                definition,
            }) = self.program().find_value(module, name)
            else {
                return self.not_literal(module, expr.span, "paths");
            };
            let Some(body) = &definition.body else {
                return self.not_literal(module, expr.span, "paths");
            };
            self.lowering.used.insert((behind, name.last().text));
            expr = body;
        }
        let ExprKind::Record { spread, fields } = &expr.kind else {
            return self.not_literal(module, expr.span, "paths");
        };
        if let Some(spread) = spread
            && !matches!(&spread.kind, ExprKind::Name(name) if name.last().text == "no_module_paths")
        {
            return self.not_literal(module, expr.span, "paths");
        }
        for field in fields {
            let ExprKind::List(items) = &field.value.kind else {
                return self.not_literal(module, field.value.span, "paths");
            };
            let mut candidates = Vec::with_capacity(items.len());
            for item in items {
                match text_of(item) {
                    Some(text) => candidates.push(self.move_named(module, text, item.span)?),
                    None => return self.not_literal(module, item.span, "paths"),
                }
            }
            match field.label.text {
                "applied" => paths.applied = candidates,
                "failed" => paths.failed = candidates,
                "unknown" => paths.unknown = candidates,
                "refused" => paths.refused = candidates,
                other => return self.not_literal(module, field.value.span, other),
            }
        }
        Ok(paths)
    }

    // ---- rules ----

    fn read_rules(&mut self, index: usize) -> Result<Vec<Rule>, Refusal> {
        let Some(module) = self.program().module(index) else {
            return Ok(Vec::new());
        };
        let marked = marked_part(module.text, module.module.span)?;
        let mut rules = Vec::new();
        for declaration in &module.module.declarations {
            if in_marked_part(declaration, marked) {
                continue;
            }
            let temper_quint_parser::DeclarationKind::Definition(temper_quint_parser::Definition::Operator(definition)) =
                &declaration.kind
            else {
                continue;
            };
            let Some(body) = &definition.body else {
                continue;
            };
            let ExprKind::Call { operator, arguments } = &body.kind else {
                continue;
            };
            let form = operator.last().text;
            match definition.qualifier {
                Qualifier::Val => rules.push(self.read_rule(index, definition, form, arguments)?),
                Qualifier::PureDef if form == "step_rule" => {
                    rules.push(self.read_step_rule(index, definition, arguments)?);
                }
                Qualifier::Def
                | Qualifier::PureVal
                | Qualifier::PureDef
                | Qualifier::Action
                | Qualifier::Run
                | Qualifier::Temporal
                | Qualifier::Nondet => {}
            }
        }
        Ok(rules)
    }

    fn read_rule(
        &mut self,
        index: usize,
        definition: &'a OperatorDefinition<'a>,
        form: &'a str,
        arguments: &'a [Expr<'a>],
    ) -> Result<Rule, Refusal> {
        let span = definition.span;
        let name = self.lowering.wire(index, definition.name.last().text, span)?;
        let env: Env<'a> = Vec::new();
        let below = DepthLeft::of(RECURSION)
            .deeper()
            .map_err(|reached| self.lowering.limit_at(index, span, reached))?;
        let sentence_of = |reading: &Self, expr: &'a Expr<'a>| -> Result<Sentence, Refusal> {
            match text_of(expr) {
                Some(text) => Ok(Sentence(text.to_string().into())),
                None => reading.lowering.refuse(index, expr.span, Reason::SentenceNotLiteral),
            }
        };
        match (form, arguments) {
            ("rule", [condition, sentence]) => Ok(Rule {
                name,
                sentence: sentence_of(self, sentence)?,
                form: self.read_condition(index, condition, below.child())?,
                helper_facts: Vec::new(),
                proof_steps: Vec::new(),
                leads_to_outline: Vec::new(),
            }),
            ("rule_proved", [condition, sentence, notes]) => {
                let (helper_facts, proof_steps) = self.read_notes(index, notes, below.child())?;
                Ok(Rule {
                    name,
                    sentence: sentence_of(self, sentence)?,
                    form: self.read_condition(index, condition, below.child())?,
                    helper_facts,
                    proof_steps,
                    leads_to_outline: Vec::new(),
                })
            }
            ("leads_to", [when, later, sentence]) => Ok(Rule {
                name,
                sentence: sentence_of(self, sentence)?,
                form: RuleForm::Liveness {
                    when: self.lowering.lower_value(index, when, &env, below.child())?.expr,
                    leads_to: self.lowering.lower_value(index, later, &env, below.child())?.expr,
                },
                helper_facts: Vec::new(),
                proof_steps: Vec::new(),
                leads_to_outline: Vec::new(),
            }),
            ("leads_to_by", [when, later, outline, sentence]) => {
                let Some(outline) = list_items(outline) else {
                    return self.not_literal(index, outline.span, form);
                };
                let mut leads_to_outline = Vec::new();
                for point in outline {
                    leads_to_outline.push(self.lowering.lower_value(index, point, &env, below.child())?.expr);
                }
                Ok(Rule {
                    name,
                    sentence: sentence_of(self, sentence)?,
                    form: RuleForm::Liveness {
                        when: self.lowering.lower_value(index, when, &env, below.child())?.expr,
                        leads_to: self.lowering.lower_value(index, later, &env, below.child())?.expr,
                    },
                    helper_facts: Vec::new(),
                    proof_steps: Vec::new(),
                    leads_to_outline,
                })
            }
            ("policy_rule", [who, what, decide, sentence]) => {
                let decides = match constructor_of(decide) {
                    Some(("Permit", None)) => Decision::Permit,
                    Some(("Forbid", None)) => Decision::Forbid,
                    _ => return self.not_literal(index, decide.span, "decide"),
                };
                let (what, _) = self.read_what(index, what)?;
                Ok(Rule {
                    name,
                    sentence: sentence_of(self, sentence)?,
                    form: RuleForm::Policy {
                        who: self.read_who(index, who)?,
                        what,
                        decides,
                    },
                    helper_facts: Vec::new(),
                    proof_steps: Vec::new(),
                    leads_to_outline: Vec::new(),
                })
            }
            _ => self.lowering.refuse_named(index, span, Reason::NotARule, form),
        }
    }

    /// `every(table, r => ...)` reading only `r` is a single-record rule. Any other condition is cross-record.
    fn read_condition(&mut self, index: usize, condition: &'a Expr<'a>, depth: DepthLeft) -> Result<RuleForm, Refusal> {
        let below = depth
            .deeper()
            .map_err(|reached| self.lowering.limit_at(index, condition.span, reached))?;
        let env: Env<'a> = Vec::new();
        if let ExprKind::Call { operator, arguments } = &condition.kind
            && operator.last().text == "every"
            && let [table, function] = arguments.as_slice()
            && let Held::Value(Lowered {
                shape: Shape::Table(record),
                ..
            }) = self.lowering.lower(index, table, &env, below.child())?
        {
            let before = self.lowering.tables_read;
            let this = Held::Value(Lowered {
                expr: Ir::This,
                shape: Shape::Record(record.clone()),
                nodes: 1,
            });
            let function = self.lowering.lower(index, function, &env, below.child())?;
            let Held::Function(function) = function else {
                return self.lowering.refuse(index, condition.span, Reason::FunctionNotLiteral);
            };
            let holds = self
                .lowering
                .apply(&function, vec![this], condition.span, below.child())?;
            let holds = self.lowering.value(index, condition.span, holds)?;
            if self.lowering.tables_read == before {
                return Ok(RuleForm::SingleRecord {
                    record,
                    holds: holds.expr,
                });
            }
        }
        let holds = self.lowering.lower_value(index, condition, &env, below.child())?;
        Ok(RuleForm::CrossRecord { holds: holds.expr })
    }

    fn read_notes(
        &mut self,
        index: usize,
        notes: &'a Expr<'a>,
        depth: DepthLeft,
    ) -> Result<(Vec<HelperFact>, Vec<ProofStep>), Refusal> {
        let below = depth
            .deeper()
            .map_err(|reached| self.lowering.limit_at(index, notes.span, reached))?;
        let Some(items) = list_items(notes) else {
            return self.not_literal(index, notes.span, "notes");
        };
        let env: Env<'a> = Vec::new();
        let (mut facts, mut steps) = (Vec::new(), Vec::new());
        for item in items {
            let Some((form, Some(payload))) = constructor_of(item) else {
                return self.not_literal(index, item.span, "notes");
            };
            match form {
                "HelperFact" => {
                    let holds = self.literal_field(index, payload, "holds")?;
                    facts.push(HelperFact {
                        name: self.literal_name(index, payload, "name")?,
                        holds: self.lowering.lower_value(index, holds, &env, below.child())?.expr,
                    });
                }
                "ProofStep" => {
                    let claim = self.literal_field(index, payload, "claim")?;
                    let cites = self.literal_field(index, payload, "cites")?;
                    steps.push(ProofStep {
                        claim: self.lowering.lower_value(index, claim, &env, below.child())?.expr,
                        cites: self.literal_names(index, cites)?,
                    });
                }
                _ => return self.not_literal(index, item.span, form),
            }
        }
        Ok((facts, steps))
    }

    /// A step rule: a pure value of one record before and after one move, of every record both tables hold.
    fn read_step_rule(
        &mut self,
        index: usize,
        definition: &'a OperatorDefinition<'a>,
        arguments: &'a [Expr<'a>],
    ) -> Result<Rule, Refusal> {
        let span = definition.span;
        let name = self.lowering.wire(index, definition.name.last().text, span)?;
        let Some(record) = self.lowering.records.get(&index).cloned() else {
            return self.lowering.refuse(index, span, Reason::NotARule);
        };
        let [condition, sentence] = arguments else {
            return self.lowering.refuse(index, span, Reason::NotARule);
        };
        let Some(sentence) = text_of(sentence) else {
            return self.lowering.refuse(index, sentence.span, Reason::SentenceNotLiteral);
        };
        let parameters = parameter_names(definition);
        let [Some(before), Some(after)] = parameters.as_slice() else {
            return self.lowering.refuse(index, span, Reason::NotARule);
        };
        let key = self.lowering.name_of(index, "step_key", span)?;
        let row_of = |table: Ir| Ir::Binary(BinaryOp::Get, Box::new(table), Box::new(Ir::Bound(key.clone())));
        let held_of = |expr: Ir| {
            Held::Value(Lowered {
                expr,
                shape: Shape::Record(record.clone()),
                nodes: 1,
            })
        };
        let env: Env<'a> = vec![
            (*before, held_of(row_of(Ir::Table(record.clone())))),
            (*after, held_of(row_of(Ir::NextTable(record.clone())))),
        ];
        let holds = self
            .lowering
            .lower_value(index, condition, &env, DepthLeft::of(RECURSION))?;
        let is_still_there = Ir::Binary(
            BinaryOp::Contains,
            Box::new(Ir::Unary(UnaryOp::Keys, Box::new(Ir::NextTable(record.clone())))),
            Box::new(Ir::Bound(key.clone())),
        );
        let every_record = Ir::Bind {
            op: BindOp::ForAll,
            over: Box::new(Ir::Unary(UnaryOp::Keys, Box::new(Ir::Table(record.clone())))),
            bound: key.clone(),
            body: Box::new(Ir::Binary(
                BinaryOp::Implies,
                Box::new(is_still_there),
                Box::new(holds.expr),
            )),
        };
        self.lowering.used.insert((index, definition.name.last().text));
        Ok(Rule {
            name,
            sentence: Sentence(sentence.to_string().into()),
            form: RuleForm::Step {
                record,
                holds: every_record,
            },
            helper_facts: Vec::new(),
            proof_steps: Vec::new(),
            leads_to_outline: Vec::new(),
        })
    }

    // ---- timers ----

    fn read_timers(&mut self, index: usize) -> Result<Vec<Timer>, Refusal> {
        let Some(module) = self.program().module(index) else {
            return Ok(Vec::new());
        };
        let Some(record) = self.lowering.records.get(&index).cloned() else {
            return Ok(Vec::new());
        };
        let Some(timers) = value_of(module, "timers") else {
            return Ok(Vec::new());
        };
        let Some(items) = list_items(timers) else {
            return self.not_literal(index, timers.span, "timers");
        };
        let mut made = Vec::new();
        for item in items {
            let name_text = self.literal_text(index, item, "name")?;
            let name = self.lowering.name_of(index, name_text, item.span)?;
            let fires = self.literal_text(index, item, "fires")?;
            let fires = self.move_named(index, fires, item.span)?;
            let when = self.literal_field(index, item, "when")?;
            let Some((form, payload)) = constructor_of(when) else {
                return self.not_literal(index, when.span, "when");
            };
            let when = match (form, payload) {
                ("WaitFor", Some(duration)) => {
                    let total = i128::from(self.literal_millis(index, duration)?);
                    TimerWhen::Wait {
                        after: Ir::Literal(Value::Milliseconds(Int::from_i128(total))),
                    }
                }
                ("WaitFromRecord", None) => {
                    let after = self.read_timer_wait(index, module, &record, name_text, item.span)?;
                    TimerWhen::Wait { after }
                }
                ("CronAt", Some(cron)) => TimerWhen::Cron {
                    schedule: (self.literal_text(index, cron, "schedule")?.to_string()).into(),
                    zone: (self.literal_text(index, cron, "zone")?.to_string()).into(),
                },
                _ => return self.not_literal(index, when.span, form),
            };
            made.push(Timer {
                name,
                record: record.clone(),
                when,
                fires,
            });
        }
        Ok(made)
    }

    /// The timers a record module declares on its statuses: each the one timer kind, armed and cancelled by the step as
    /// its record enters and leaves the status it names (S-WORK-01).
    fn read_status_timers(&mut self, index: usize) -> Result<Vec<Timer>, Refusal> {
        let Some(module) = self.program().module(index) else {
            return Ok(Vec::new());
        };
        let Some(record) = self.lowering.records.get(&index).cloned() else {
            return Ok(Vec::new());
        };
        let Some(timers) = value_of(module, "status_timers") else {
            return Ok(Vec::new());
        };
        let Some(items) = list_items(timers) else {
            return self.not_literal(index, timers.span, "status_timers");
        };
        let mut made = Vec::new();
        for item in items {
            let name_text = self.literal_text(index, item, "name")?;
            let name = self.lowering.name_of(index, name_text, item.span)?;
            let fires = self.literal_text(index, item, "fires")?;
            let fires = self.move_named(index, fires, item.span)?;
            let while_in = self.literal_field(index, item, "while_in")?;
            let Some((label, None)) = constructor_of(while_in) else {
                return self.not_literal(index, while_in.span, "a status");
            };
            let status = self.lowering.wire(index, label, while_in.span)?;
            let after = self.literal_field(index, item, "after")?;
            let total = i128::from(self.literal_millis(index, after)?);
            made.push(Timer {
                name,
                record: record.clone(),
                when: TimerWhen::WhileIn {
                    status,
                    after: Ir::Literal(Value::Milliseconds(Int::from_i128(total))),
                },
                fires,
            });
        }
        Ok(made)
    }

    fn read_timer_wait(
        &mut self,
        index: usize,
        module: &Indexed<'a>,
        record: &Name,
        timer: &str,
        span: Span,
    ) -> Result<Ir, Refusal> {
        let mut wait = String::from(timer);
        wait.push_str("_wait");
        let Some((name, definition)) = module.definitions.get_key_value(wait.as_str()) else {
            return self
                .lowering
                .refuse_named(index, span, Reason::MissingDeclaration, &wait);
        };
        self.lowering.used.insert((index, *name));
        let this = Held::Value(Lowered {
            expr: Ir::This,
            shape: Shape::Record(record.clone()),
            nodes: 1,
        });
        self.body_with(index, definition, vec![this])
    }

    /// A pure def of a form, with these held in its parameters.
    fn body_with(
        &mut self,
        index: usize,
        definition: &'a OperatorDefinition<'a>,
        held: Vec<Held<'a>>,
    ) -> Result<Ir, Refusal> {
        let Some(body) = &definition.body else {
            return self
                .lowering
                .refuse(index, definition.span, Reason::DefinitionWithNoBody);
        };
        let parameters = parameter_names(definition);
        if parameters.len() != held.len() {
            return self.lowering.refuse(index, definition.span, Reason::WrongArgumentCount);
        }
        let mut env: Env<'a> = Vec::new();
        for (parameter, value) in parameters.iter().zip(held) {
            if let Some(name) = parameter {
                env.push((name, value));
            }
        }
        Ok(self
            .lowering
            .lower_value(index, body, &env, DepthLeft::of(RECURSION))?
            .expr)
    }

    // ---- the app's declarations ----

    fn read_imports(&mut self, index: usize) -> Result<Vec<Import>, Refusal> {
        let Some(module) = self.program().module(index) else {
            return Ok(Vec::new());
        };
        let Some(imports) = value_of(module, "imports") else {
            return Ok(Vec::new());
        };
        let Some(items) = list_items(imports) else {
            return self.not_literal(index, imports.span, "imports");
        };
        let mut made = Vec::new();
        for item in items {
            let published = self.literal_field(index, item, "published")?;
            let Some(published) = list_items(published) else {
                return self.not_literal(index, published.span, "published");
            };
            let mut inputs = Vec::new();
            for input in published {
                let action_text = self.literal_text(index, input, "move")?;
                let action = self.lowering.name_of(index, action_text, input.span)?;
                self.imported_moves.insert(move_value(action_text), action.clone());
                let personal = self.literal_field(index, input, "personal")?;
                let personal = self.literal_names(index, personal)?;
                let shape = self.literal_text(index, input, "shape")?;
                let lowered = self.named_alias(index, module, shape, input.span)?;
                let IrType::Record(fields) = lowered else {
                    return self
                        .lowering
                        .refuse_named(index, input.span, Reason::TypeNotInTheIr, shape);
                };
                let keys = by_name(fields)
                    .into_iter()
                    .map(|(name, ty)| PublishedKey {
                        personal: personal.contains(&name),
                        name,
                        ty,
                    })
                    .collect();
                inputs.push(PublishedInput { action, keys });
            }
            let app = self.literal_text(index, item, "app")?;
            let Ok(app_id) = OpaqueId::parse(app) else {
                return self.lowering.refuse_named(index, item.span, Reason::NotAName, app);
            };
            made.push(Import {
                alias: self.literal_name(index, item, "alias")?,
                app_id,
                contract: PinnedContract { inputs },
            });
        }
        Ok(made)
    }

    /// A type a form names by text, in the app module.
    fn named_alias(&self, index: usize, module: &Indexed<'a>, shape: &str, span: Span) -> Result<IrType, Refusal> {
        let Some((name, declared)) = module.types.get_key_value(shape) else {
            return self.lowering.refuse_named(index, span, Reason::UnknownType, shape);
        };
        self.declared_ir_type((index, span), index, name, *declared, &[], DepthLeft::of(RECURSION))
    }

    fn read_doors(&mut self, index: usize) -> Result<Vec<Door>, Refusal> {
        let Some(module) = self.program().module(index) else {
            return Ok(Vec::new());
        };
        let Some(doors) = value_of(module, "doors") else {
            return Ok(Vec::new());
        };
        let Some(items) = list_items(doors) else {
            return self.not_literal(index, doors.span, "doors");
        };
        let mut made = Vec::new();
        for item in items {
            let Some((form, Some(payload))) = constructor_of(item) else {
                return self.not_literal(index, item.span, "doors");
            };
            made.push(match form {
                "RouteDoor" => {
                    let (record, action) =
                        self.move_of_any_module(index, self.literal_text(index, payload, "move")?, payload.span)?;
                    let Some(record) = record else {
                        let named = self.literal_text(index, payload, "move")?;
                        return self
                            .lowering
                            .refuse_named(index, payload.span, Reason::MissingDeclaration, named);
                    };
                    Door::Route(Route {
                        name: self.literal_name(index, payload, "name")?,
                        path: (self.literal_text(index, payload, "path")?.to_string()).into(),
                        verifier: Verifier {
                            kind: self.read_verifier_kind(index, payload)?,
                            key: self.literal_name(index, payload, "key")?,
                        },
                        record,
                        action,
                    })
                }
                "KeyDoor" => Door::KeyHandle(KeyHandle {
                    name: self.literal_name(index, payload, "name")?,
                    place: self.read_key_place(index, payload)?,
                }),
                "DestinationDoor" => Door::Destination(self.read_destination(index, payload)?),
                _ => return self.not_literal(index, item.span, form),
            });
        }
        Ok(made)
    }

    /// The verifier a route says, which is one the kernel ships.
    fn read_verifier_kind(&self, index: usize, payload: &'a Expr<'a>) -> Result<VerifierKind, Refusal> {
        let word = self.literal_text(index, payload, "verifier")?;
        match VerifierKind::SHIPPED.into_iter().find(|kind| kind.word() == word) {
            Some(kind) => Ok(kind),
            None => {
                let said = self.literal_field(index, payload, "verifier")?;
                self.lowering
                    .refuse_named(index, said.span, Reason::VerifierNotShipped, word)
            }
        }
    }

    /// Which of this record type's fields keep a text form, each a mark among the app's doors.
    fn read_text_forms(&self, index: usize, record: &Name) -> Result<Vec<Door>, Refusal> {
        let marks = self
            .program()
            .module(index)
            .and_then(|module| value_of(module, "marks"));
        let mut made = Vec::new();
        for mark in marks.and_then(list_items).unwrap_or_default() {
            if let Some(("KeepsTextForm", Some(payload))) = constructor_of(mark)
                && let Some(field) = text_of(payload)
            {
                made.push(Door::Mark(DoorMark::KeepsTextForm {
                    record: record.clone(),
                    field: self.lowering.wire(index, field, mark.span)?,
                }));
            }
        }
        Ok(made)
    }

    /// Which destinations' replies and which modules' answers are short-lived, each by its name.
    fn read_short_lived_replies(
        &self,
        index: usize,
        doors: &[Door],
        contracts: &[ModuleContract],
    ) -> Result<Vec<Door>, Refusal> {
        let Some(module) = self.program().module(index) else {
            return Ok(Vec::new());
        };
        let Some(replies) = value_of(module, "short_lived_replies") else {
            return Ok(Vec::new());
        };
        let Some(items) = list_items(replies) else {
            return self.not_literal(index, replies.span, "short_lived_replies");
        };
        let mut made = Vec::new();
        for item in items {
            let expires_after = match self.literal_option(index, item, "expires_after")? {
                Some(inner) => Some(Milliseconds(self.literal_millis(index, inner)?)),
                None => None,
            };
            let mark = ShortLived {
                destroyed_by: self.optional_move(index, item, "destroyed_by")?,
                expires_after,
            };
            let of = self.literal_name(index, item, "of")?;
            let is_destination = doors
                .iter()
                .any(|door| matches!(door, Door::Destination(destination) if destination.name == of));
            if !is_destination && !contracts.iter().any(|contract| contract.name == of) {
                return self
                    .lowering
                    .refuse_named(index, item.span, Reason::MissingDeclaration, of.as_str());
            }
            made.push(Door::Mark(DoorMark::ShortLivedReply { of, mark }));
        }
        Ok(made)
    }

    fn read_key_place(&self, index: usize, payload: &'a Expr<'a>) -> Result<KeyPlace, Refusal> {
        let place = self.literal_field(index, payload, "place")?;
        match constructor_of(place) {
            Some(("InHeader", Some(inner))) => match text_of(inner) {
                Some(text) => Ok(KeyPlace::Header(text.to_string().into())),
                None => self.not_literal(index, inner.span, "place"),
            },
            Some(("InQuery", Some(inner))) => match text_of(inner) {
                Some(text) => Ok(KeyPlace::QueryParameter(text.to_string().into())),
                None => self.not_literal(index, inner.span, "place"),
            },
            Some(("HeaderOf", Some(inner))) => Ok(KeyPlace::HeaderOf {
                destination: self.literal_name(index, inner, "destination")?,
                header: self.literal_text(index, inner, "header")?.to_string().into(),
                prefix: self.literal_text(index, inner, "prefix")?.to_string().into(),
            }),
            Some(("BasicPasswordOf", Some(inner))) => Ok(KeyPlace::BasicPasswordOf {
                destination: self.literal_name(index, inner, "destination")?,
                user: self.literal_text(index, inner, "user")?.to_string().into(),
            }),
            Some(("JsonFieldOf", Some(inner))) => Ok(KeyPlace::JsonFieldOf {
                destination: self.literal_name(index, inner, "destination")?,
                field: self.literal_text(index, inner, "field")?.to_string().into(),
            }),
            Some(("FormFieldOf", Some(inner))) => Ok(KeyPlace::FormFieldOf {
                destination: self.literal_name(index, inner, "destination")?,
                field: self.literal_text(index, inner, "field")?.to_string().into(),
            }),
            _ => self.not_literal(index, place.span, "place"),
        }
    }

    fn read_destination(&self, index: usize, payload: &'a Expr<'a>) -> Result<Destination, Refusal> {
        let keeps_keys_for = match self.literal_option(index, payload, "keeps_keys_for")? {
            Some(inner) => Some(Milliseconds(self.literal_millis(index, inner)?)),
            None => None,
        };
        let status_query = match self.literal_option(index, payload, "status_query")? {
            Some(inner) => match text_of(inner) {
                Some(path) => Some(StatusQuery {
                    path: path.to_string().into(),
                }),
                None => return self.not_literal(index, inner.span, "status_query"),
            },
            None => None,
        };
        Ok(Destination {
            name: self.literal_name(index, payload, "name")?,
            deadline: Milliseconds(self.literal_millis(index, self.literal_field(index, payload, "deadline")?)?),
            honours_keys: self.literal_bool(index, payload, "honours_keys")?,
            may_carry_personal_data: self.literal_bool(index, payload, "may_carry_personal_data")?,
            keeps_keys_for,
            status_query,
            at_most_once: self.literal_bool(index, payload, "at_most_once")?,
            reach: self.read_reach(index, self.literal_field(index, payload, "reach")?)?,
        })
    }

    fn read_reach(&self, index: usize, reach: &'a Expr<'a>) -> Result<Reach, Refusal> {
        let Some((form, Some(payload))) = constructor_of(reach) else {
            return self.not_literal(index, reach.span, "reach");
        };
        match form {
            "ReachService" => Ok(Reach::ConnectionService {
                service: self.literal_name(index, payload, "service")?,
                tool: self.literal_name(index, payload, "tool")?,
            }),
            "ReachEndpoint" => {
                let scheme = match constructor_of(self.literal_field(index, payload, "scheme")?) {
                    Some(("PlainHttp", None)) => Scheme::Http,
                    Some(("SecureHttp", None)) => Scheme::Https,
                    _ => return self.not_literal(index, payload.span, "scheme"),
                };
                let port = self.literal_count(index, self.literal_field(index, payload, "port")?)?;
                let Ok(port) = u16::try_from(port) else {
                    return self.lowering.refuse(index, payload.span, Reason::ValueOutOfRange);
                };
                let streamed = match self.literal_option(index, payload, "streamed")? {
                    Some(inner) => match constructor_of(inner) {
                        Some(("DeltasInServerSentEvents", None)) => Some(StreamDecoder::TextDeltasInServerSentEvents),
                        Some(("DeltasInNewlineJson", None)) => Some(StreamDecoder::TextDeltasInNewlineDelimitedJson),
                        _ => return self.not_literal(index, inner.span, "streamed"),
                    },
                    None => None,
                };
                Ok(Reach::Endpoint(Endpoint {
                    scheme,
                    host: (self.literal_text(index, payload, "host")?.to_string()).into(),
                    port,
                    path_prefix: (self.literal_text(index, payload, "path_prefix")?.to_string()).into(),
                    streamed,
                }))
            }
            _ => self.not_literal(index, reach.span, form),
        }
    }

    fn read_modules(&mut self, index: usize) -> Result<(Vec<ModuleContract>, Vec<Vec<u8>>), Refusal> {
        let Some(module) = self.program().module(index) else {
            return Ok((Vec::new(), Vec::new()));
        };
        let Some(modules) = value_of(module, "modules") else {
            return Ok((Vec::new(), Vec::new()));
        };
        let Some(items) = list_items(modules) else {
            return self.not_literal(index, modules.span, "modules");
        };
        let (mut made, mut hashes) = (Vec::new(), Vec::new());
        for item in items {
            let source_hash = self.literal_hash(index, item, "source_hash")?;
            hashes.push(source_hash.clone());
            let form = self.literal_field(index, item, "form")?;
            let form = match constructor_of(form) {
                Some(("PureModule", None)) => ModuleForm::Pure,
                Some(("CallingModule", Some(destinations))) => ModuleForm::Calling {
                    destinations: self.literal_names(index, destinations)?,
                },
                _ => return self.not_literal(index, form.span, "form"),
            };
            let input = self.literal_text(index, item, "input")?;
            let answer = self.literal_text(index, item, "answer")?;
            let constraints = self.literal_field(index, item, "constraints")?;
            let Some(constraints) = list_items(constraints) else {
                return self.not_literal(index, constraints.span, "constraints");
            };
            let mut kept = Vec::new();
            for constraint in constraints {
                kept.push(self.read_constraint(index, module, constraint)?);
            }
            made.push(ModuleContract {
                name: self.literal_name(index, item, "name")?,
                source_hash,
                form,
                input: self.named_alias(index, module, input, item.span)?,
                answer: self.named_alias(index, module, answer, item.span)?,
                constraints: kept,
            });
        }
        Ok((made, hashes))
    }

    fn read_constraint(
        &mut self,
        index: usize,
        module: &Indexed<'a>,
        expr: &'a Expr<'a>,
    ) -> Result<Constraint, Refusal> {
        let holds = self.literal_text(index, expr, "holds")?;
        let Some((name, definition)) = module.definitions.get_key_value(holds) else {
            return self
                .lowering
                .refuse_named(index, expr.span, Reason::MissingDeclaration, holds);
        };
        self.lowering.used.insert((index, *name));
        let parameters = parameter_names(definition);
        let [Some(answer)] = parameters.as_slice() else {
            return self
                .lowering
                .refuse_named(index, expr.span, Reason::WrongArgumentCount, holds);
        };
        let bound = self.lowering.name_of(index, answer, expr.span)?;
        let held = Held::Value(Lowered {
            expr: Ir::Bound(bound.clone()),
            shape: Shape::Plain,
            nodes: 1,
        });
        Ok(Constraint {
            answer: bound,
            holds: self.body_with(index, definition, vec![held])?,
            must_never_fail: self.literal_bool(index, expr, "must_never_fail")?,
        })
    }

    /// Lower-case hex of a whole number of bytes.
    fn literal_hash(&self, index: usize, expr: &'a Expr<'a>, label: &str) -> Result<Vec<u8>, Refusal> {
        let text = self.literal_text(index, expr, label)?;
        self.hash_from_hex(index, text, expr.span)
    }

    fn hash_from_hex(&self, index: usize, text: &str, span: Span) -> Result<Vec<u8>, Refusal> {
        let refused = || Refusal::plain(self.text_of(index), span, Reason::NotAHash);
        let mut made = Vec::new();
        let mut digits = text.chars();
        while let Some(high) = digits.next() {
            let Some(low) = digits.next() else {
                return Err(refused());
            };
            let is_digit = |digit: char| digit.is_ascii_digit() || ('a'..='f').contains(&digit);
            if !is_digit(high) || !is_digit(low) {
                return Err(refused());
            }
            let pair: String = [high, low].iter().collect();
            made.push(u8::from_str_radix(&pair, 16).map_err(|_| refused())?);
        }
        if made.is_empty() {
            return Err(refused());
        }
        Ok(made)
    }

    fn read_converters(&mut self, index: usize) -> Result<Vec<Converter>, Refusal> {
        let Some(module) = self.program().module(index) else {
            return Ok(Vec::new());
        };
        let Some(converters) = value_of(module, "converters") else {
            return Ok(Vec::new());
        };
        let Some(items) = list_items(converters) else {
            return self.not_literal(index, converters.span, "converters");
        };
        let mut made = Vec::new();
        for item in items {
            let record = self.literal_name(index, item, "record")?;
            let by = self.literal_text(index, item, "by")?;
            let Some(owner) = self.record_module(&record) else {
                return self
                    .lowering
                    .refuse_named(index, item.span, Reason::MissingDeclaration, record.as_str());
            };
            let Some(owning) = self.program().module(owner) else {
                continue;
            };
            let Some((name, definition)) = owning.definitions.get_key_value(by) else {
                return self
                    .lowering
                    .refuse_named(index, item.span, Reason::MissingDeclaration, by);
            };
            self.lowering.used.insert((owner, *name));
            let parameters = parameter_names(definition);
            let [Some(old)] = parameters.as_slice() else {
                return self
                    .lowering
                    .refuse_named(index, item.span, Reason::WrongArgumentCount, by);
            };
            let Some(body) = &definition.body else {
                return self
                    .lowering
                    .refuse_named(index, item.span, Reason::DefinitionWithNoBody, by);
            };
            let ExprKind::Record { spread: None, fields } = &body.kind else {
                return self.lowering.refuse_named(index, item.span, Reason::NotLiteral, by);
            };
            let env: Env<'a> = vec![(
                *old,
                Held::Value(Lowered {
                    expr: Ir::This,
                    shape: Shape::Record(record.clone()),
                    nodes: 1,
                }),
            )];
            let mut lowered = BTreeMap::new();
            for field in fields {
                let wire = self.lowering.wire(owner, field.label.text, field.label.span)?;
                let value = self
                    .lowering
                    .lower_value(owner, &field.value, &env, DepthLeft::of(RECURSION))?;
                lowered.insert(wire, value.expr);
            }
            made.push(Converter {
                record,
                from_version: self.literal_hash(index, item, "from_version")?,
                fields: lowered.into(),
            });
        }
        Ok(made)
    }

    fn record_module(&self, record: &Name) -> Option<usize> {
        self.lowering
            .records
            .iter()
            .find(|(_, name)| *name == record)
            .map(|(index, _)| *index)
    }

    fn read_policy(&mut self, index: usize) -> Result<Policy, Refusal> {
        let Some(module) = self.program().module(index) else {
            return Ok(Policy::default());
        };
        let names = |reading: &Self, form: &str| -> Result<Vec<Name>, Refusal> {
            match value_of(module, form) {
                Some(list) => reading.literal_names(index, list),
                None => Ok(Vec::new()),
            }
        };
        let groups = names(self, "groups")?;
        let roles = names(self, "roles")?;
        let mut statements = Vec::new();
        if let Some(list) = value_of(module, "statements") {
            let Some(items) = list_items(list) else {
                return self.not_literal(index, list.span, "statements");
            };
            for item in items {
                statements.push(self.read_statement(index, item)?);
            }
        }
        Ok(Policy {
            groups,
            roles,
            statements,
        })
    }

    fn read_statement(&mut self, index: usize, item: &'a Expr<'a>) -> Result<Statement, Refusal> {
        let decide = self.literal_field(index, item, "decide")?;
        let decision = match constructor_of(decide) {
            Some(("Permit", None)) => Decision::Permit,
            Some(("Forbid", None)) => Decision::Forbid,
            _ => return self.not_literal(index, decide.span, "decide"),
        };
        let who = self.read_who(index, self.literal_field(index, item, "who")?)?;
        let (what, record) = self.read_what(index, self.literal_field(index, item, "what")?)?;
        let when = self.literal_field(index, item, "when")?;
        let condition = match constructor_of(when) {
            Some(("Always", None)) => None,
            Some(("WhenHolds", Some(named))) => {
                let (Some(named), Some(record)) = (text_of(named), &record) else {
                    return self.not_literal(index, when.span, "when");
                };
                Some(self.read_policy_condition(index, record, named, when.span)?)
            }
            _ => return self.not_literal(index, when.span, "when"),
        };
        Ok(Statement {
            decision,
            who,
            what,
            condition,
        })
    }

    fn read_policy_condition(&mut self, index: usize, record: &Name, named: &str, span: Span) -> Result<Ir, Refusal> {
        let Some(owner) = self.record_module(record) else {
            return self
                .lowering
                .refuse_named(index, span, Reason::MissingDeclaration, record.as_str());
        };
        let Some(module) = self.program().module(owner) else {
            return self
                .lowering
                .refuse_named(index, span, Reason::MissingDeclaration, record.as_str());
        };
        let Some((name, definition)) = module.definitions.get_key_value(named) else {
            return self
                .lowering
                .refuse_named(index, span, Reason::MissingDeclaration, named);
        };
        self.lowering.used.insert((owner, *name));
        let this = Held::Value(Lowered {
            expr: Ir::This,
            shape: Shape::Record(record.clone()),
            nodes: 1,
        });
        self.body_with(owner, definition, vec![this, Held::Context])
    }

    fn read_who(&self, index: usize, who: &'a Expr<'a>) -> Result<Who, Refusal> {
        let Some((form, payload)) = constructor_of(who) else {
            return self.not_literal(index, who.span, "who");
        };
        let named = || -> Result<Name, Refusal> {
            match payload.and_then(text_of) {
                Some(text) => self.lowering.name_of(index, text, who.span),
                None => self.not_literal(index, who.span, form),
            }
        };
        Ok(match form {
            "CallerPerson" => Who::Caller(CallerKind::Person),
            "CallerAgent" => Who::Caller(CallerKind::AgentForPerson),
            "CallerAgentOfKind" => {
                let Some(kind) = payload.and_then(text_of) else {
                    return self.not_literal(index, who.span, form);
                };
                Who::AgentOfKind(self.lowering.agent_kind_named(index, kind, who.span)?)
            }
            "CallerApp" => Who::Caller(CallerKind::App),
            "CallerPlatform" => Who::Caller(CallerKind::Platform),
            "CallerAnonymous" => Who::Caller(CallerKind::Anonymous),
            "InGroup" => Who::Group(GroupRef(named()?)),
            "HasRole" => Who::Role(RoleRef(named()?)),
            "ImportedApp" => Who::ImportedApp(named()?),
            "AppOwners" => Who::Owners,
            _ => return self.not_literal(index, who.span, form),
        })
    }

    /// What a statement is about, and the record whose module holds its condition, if it is about a record.
    fn read_what(&self, index: usize, what: &'a Expr<'a>) -> Result<(What, Option<Name>), Refusal> {
        let Some((form, Some(payload))) = constructor_of(what) else {
            return self.not_literal(index, what.span, "what");
        };
        if form == "ReadsOfApp" {
            return Ok((What::ReadsOfApp(self.read_app_part(index, payload)?), None));
        }
        if form == "ChangesOfApp" {
            return Ok((What::ChangesOfApp(self.read_app_change(index, payload)?), None));
        }
        let record = self.literal_name(index, payload, "record")?;
        let owner = self.record_module(&record).unwrap_or(index);
        match form {
            "MovesOf" => {
                let moves = self.literal_field(index, payload, "moves")?;
                let Some(texts) = texts_of(moves) else {
                    return self.not_literal(index, moves.span, form);
                };
                let mut actions = Vec::new();
                for text in texts {
                    actions.push(ActionRef(self.move_of_module(index, owner, text, moves.span)?));
                }
                Ok((
                    What::Moves {
                        record: RecordRef(record.clone()),
                        actions,
                    },
                    Some(record),
                ))
            }
            "ReadsOf" => {
                let reads = self.literal_field(index, payload, "fields")?;
                let fields = match constructor_of(reads) {
                    Some(("AllFields", None)) => ReadFields::All,
                    Some(("OnlyFields", Some(names))) => {
                        let Some(texts) = texts_of(names) else {
                            return self.not_literal(index, names.span, form);
                        };
                        let mut only = Vec::new();
                        for text in texts {
                            only.push(self.lowering.wire(owner, text, names.span)?);
                        }
                        ReadFields::Only(only)
                    }
                    _ => return self.not_literal(index, reads.span, form),
                };
                Ok((
                    What::Reads {
                        record: RecordRef(record.clone()),
                        fields,
                    },
                    Some(record),
                ))
            }
            _ => self.not_literal(index, what.span, form),
        }
    }

    fn read_app_part(&self, index: usize, part: &'a Expr<'a>) -> Result<AppPart, Refusal> {
        match constructor_of(part) {
            Some(("AppGrants", None)) => Ok(AppPart::Grants),
            Some(("AppEventStream", None)) => Ok(AppPart::EventStream),
            Some(("AppPendingWork", None)) => Ok(AppPart::PendingWork),
            Some(("AppVaultKeys", None)) => Ok(AppPart::VaultKeys),
            Some(("AppStatus", None)) => Ok(AppPart::Status),
            Some(("AppCommits", None)) => Ok(AppPart::Commits),
            _ => self.not_literal(index, part.span, "ReadsOfApp"),
        }
    }

    fn read_app_change(&self, index: usize, change: &'a Expr<'a>) -> Result<AppChange, Refusal> {
        match constructor_of(change) {
            Some(("AppPropose", None)) => Ok(AppChange::Propose),
            Some(("AppDeploy", None)) => Ok(AppChange::Deploy),
            Some(("AppGiveGrant", None)) => Ok(AppChange::GiveGrant),
            Some(("AppTakeGrant", None)) => Ok(AppChange::TakeGrant),
            Some(("AppReadProposals", None)) => Ok(AppChange::ReadProposals),
            Some(("AppSetApprover", None)) => Ok(AppChange::SetApprover),
            Some(("AppSetEnvelope", None)) => Ok(AppChange::SetEnvelope),
            Some(("AppSetStandingPolicy", None)) => Ok(AppChange::SetStandingPolicy),
            Some(("AppHold", None)) => Ok(AppChange::Hold),
            Some(("AppRename", None)) => Ok(AppChange::Rename),
            Some(("AppDelete", None)) => Ok(AppChange::Delete),
            Some(("AppWriteVaultKey", None)) => Ok(AppChange::WriteVaultKey),
            _ => self.not_literal(index, change.span, "ChangesOfApp"),
        }
    }

    fn read_limits(&self, index: usize) -> Result<Vec<BundleLimit>, Refusal> {
        let Some(module) = self.program().module(index) else {
            return Ok(Vec::new());
        };
        let Some(limits) = value_of(module, "limits") else {
            return Ok(Vec::new());
        };
        let Some(items) = list_items(limits) else {
            return self.not_literal(index, limits.span, "limits");
        };
        let mut made = Vec::new();
        for item in items {
            let Some((form, Some(payload))) = constructor_of(item) else {
                return self.not_literal(index, item.span, "limits");
            };
            let count = |label: &str| -> Result<u64, Refusal> {
                self.literal_count(index, self.literal_field(index, payload, label)?)
            };
            made.push(match form {
                "ModuleFuelLimit" => BundleLimit::ModuleFuel {
                    module: self.literal_name(index, payload, "mod")?,
                    fuel: Count(count("fuel")?),
                },
                "ModuleMemoryLimit" => BundleLimit::ModuleMemory {
                    module: self.literal_name(index, payload, "mod")?,
                    memory: Bytes(count("bytes")?),
                },
                "ModuleCallsLimit" => BundleLimit::ModuleCalls {
                    module: self.literal_name(index, payload, "mod")?,
                    calls: Count(count("calls")?),
                },
                "ChainBoundLimit" => BundleLimit::ChainBound {
                    follow_ons: Count(self.literal_count(index, payload)?),
                },
                "BlobSizeLimit" => BundleLimit::BlobSize {
                    record: self.literal_name(index, payload, "record")?,
                    field: self.literal_name(index, payload, "field")?,
                    size: Bytes(count("bytes")?),
                },
                _ => return self.not_literal(index, item.span, form),
            });
        }
        Ok(made)
    }

    fn read_parents(&self, index: usize) -> Result<Vec<Vec<u8>>, Refusal> {
        let Some(module) = self.program().module(index) else {
            return Ok(Vec::new());
        };
        let Some(parents) = value_of(module, "parents") else {
            return Ok(Vec::new());
        };
        let Some(items) = texts_of(parents) else {
            return self.not_literal(index, parents.span, "parents");
        };
        items
            .into_iter()
            .map(|text| self.hash_from_hex(index, text, parents.span))
            .collect()
    }

    fn read_templates(&self, index: usize) -> Result<Vec<TemplateUse>, Refusal> {
        let Some(module) = self.program().module(index) else {
            return Ok(Vec::new());
        };
        let Some(templates) = value_of(module, "templates") else {
            return Ok(Vec::new());
        };
        let Some(items) = list_items(templates) else {
            return self.not_literal(index, templates.span, "templates");
        };
        let mut made = Vec::new();
        for item in items {
            made.push(TemplateUse {
                prefix: self.literal_name(index, item, "prefix")?,
                hash: self.literal_hash(index, item, "hash")?,
            });
        }
        Ok(made)
    }
}

/// A record type's fields in the order of their names, where a list holds them: a sorted map keeps the order of
/// their forms, which is no order a spec says anything about.
fn by_name(fields: SortedMap<Name, IrType>) -> Vec<(Name, IrType)> {
    let mut entries = fields.into_entries();
    entries.sort_by(|one, two| one.0.cmp(&two.0));
    entries
}
