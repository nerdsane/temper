//! From a typechecked spec's expressions to the IR's one closed expression form (S-IR-04).
//!
//! Helpers, the library's included, are inlined under the work budget, so no definition of Quint's reaches
//! the IR. Only the library's primitives and the closed operators have a meaning of their own here. Each
//! lowered value carries what is known of it beside it, since a skin writes the IR's kinds and reads none.

use alloc::boxed::Box;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use core::cell::Cell;

use temper_ir::errors::LimitReached;
use temper_ir::kinds::expr::{BinaryOp, BindOp, CalendarPart, Context, ManyOp, MatchArm as IrArm, UnaryOp};
use temper_ir::kinds::principal::{CallerKind, cause_named};
use temper_ir::kinds::record::Stamp;
use temper_ir::limits::{Count, DepthLeft, LOWERED_NODES};
use temper_ir::values::{Int, Name, Value};
use temper_quint_parser::{
    ArmPattern, ArmPayload, BinaryOperator, Binder, Definition, Expr, ExprKind, MatchArm, OperatorDefinition,
    QualifiedName, Span,
};

use crate::forms::{texts_of, value_of};
use crate::program::{Found, Program, TypeDeclared, parameter_names};
use crate::refusal::{Reason, Refusal};

/// What the app's module calls the agent kinds it may name.
pub const AGENT_KINDS: &str = "agent_kinds";

/// The IR's expression: this crate reads the file's expressions, and writes these.
type Ir = temper_ir::kinds::expr::Expr;

/// What is known of a lowered value, read by no one but the lowering.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shape {
    Plain,
    /// A record value of this declared type.
    Record(Name),
    /// All the records of this declared type, by id.
    Table(Name),
    /// A set or list of these.
    Items(Box<Shape>),
    Integer(i128),
    Text(String),
}

/// One lowered value, with how many nodes it holds, which is what copying it costs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lowered {
    pub expr: Ir,
    pub shape: Shape,
    pub nodes: u64,
}

/// A lambda or a helper, with what its body sees.
#[derive(Clone, Debug)]
pub struct Closure<'a> {
    parameters: Vec<Option<&'a str>>,
    body: &'a Expr<'a>,
    module: usize,
    env: Env<'a>,
}

/// What a name in an expression stands for.
#[derive(Clone, Debug)]
pub enum Held<'a> {
    Value(Lowered),
    /// The move's input: its keys are read, and it is never a value.
    Input,
    /// The move's context.
    Context,
    /// A parent's view of its entity group.
    View {
        record: Name,
        module: usize,
    },
    /// The move's own id, which is only a child's parent.
    OwnId,
    Function(Closure<'a>),
}

pub type Env<'a> = Vec<(&'a str, Held<'a>)>;

/// One module's wire names, by Quint name.
pub type Wires = BTreeMap<String, Name>;

/// What lowering knows of the whole file.
pub struct Lowering<'p, 'a> {
    pub program: &'p Program<'a>,
    /// Per module, its wire table.
    pub wires: BTreeMap<usize, Wires>,
    /// The wire names something asked for, by module: one nothing asked for names nothing.
    pub wires_read: Cell<BTreeSet<(usize, String)>>,
    /// Per record module, its record's wire name.
    pub records: BTreeMap<usize, Name>,
    /// Per module and table variable, the record whose table it is.
    pub tables: BTreeMap<String, Name>,
    /// Per record, the fields its `Row` declares, by their wire names. A stored row also holds the kernel's two times.
    pub row_fields: BTreeMap<Name, Vec<Name>>,
    /// How many nodes this file has spent.
    spent: u64,
    fresh: u64,
    /// How many times a table has been read, for telling a single-record rule from a cross-record one.
    pub tables_read: u64,
    /// The definitions some form or expression read.
    pub used: BTreeSet<(usize, &'a str)>,
    /// Whether what is lowered now is a make's id (S-IR-02, S-WORK-05, decision 164 (s)) or a module call's input,
    /// which may hold it only as it is, the places a move reads its own id. Every other place refuses it, `OwnIdRead`,
    /// a message's input included (decision 191 (j)).
    pub own_id_readable: bool,
}

impl<'p, 'a> Lowering<'p, 'a> {
    pub fn new(program: &'p Program<'a>) -> Self {
        Self {
            program,
            wires: BTreeMap::new(),
            wires_read: Cell::new(BTreeSet::new()),
            records: BTreeMap::new(),
            tables: BTreeMap::new(),
            row_fields: BTreeMap::new(),
            spent: 0,
            fresh: 0,
            tables_read: 0,
            used: BTreeSet::new(),
            own_id_readable: false,
        }
    }

    pub fn text_of(&self, module: usize) -> &'a str {
        self.program.module(module).map_or("", |found| found.text)
    }

    pub fn refuse<T>(&self, module: usize, span: Span, reason: impl Into<Reason>) -> Result<T, Refusal> {
        Err(Refusal::plain(self.text_of(module), span, reason.into()))
    }

    pub fn refuse_named<T>(&self, module: usize, span: Span, reason: Reason, named: &str) -> Result<T, Refusal> {
        Err(Refusal::at(self.text_of(module), span, reason, named))
    }

    pub fn limit_at(&self, module: usize, span: Span, reached: LimitReached) -> Refusal {
        Refusal::plain(self.text_of(module), span, Reason::Limit(reached))
    }

    /// A declared name, by the wire name its module gives it.
    pub fn wire(&self, module: usize, quint: &str, span: Span) -> Result<Name, Refusal> {
        if let Some(wire) = self.wires.get(&module).and_then(|wires| wires.get(quint)) {
            let mut read = self.wires_read.take();
            read.insert((module, quint.to_string()));
            self.wires_read.set(read);
            return Ok(wire.clone());
        }
        match Name::parse(quint) {
            Ok(name) => Ok(name),
            Err(_) => self.refuse_named(module, span, Reason::NotAName, quint),
        }
    }

    /// Text a form gives as a declared name.
    pub fn name_of(&self, module: usize, text: &str, span: Span) -> Result<Name, Refusal> {
        match Name::parse(text) {
            Ok(name) => Ok(name),
            Err(_) => self.refuse_named(module, span, Reason::NotAName, text),
        }
    }

    /// Spends what a value's nodes cost against the file's budget, so a helper that copies its argument
    /// stops with a typed limit and not by taking the admission's memory (S-TENANT-06).
    fn charge(&mut self, module: usize, span: Span, nodes: u64) -> Result<(), Refusal> {
        self.spent = self.spent.saturating_add(nodes);
        match LOWERED_NODES.within(Count(self.spent)) {
            Ok(_) => Ok(()),
            Err(reached) => self.refuse(module, span, reached),
        }
    }

    /// A node over these parts.
    fn node(
        &mut self,
        module: usize,
        span: Span,
        expr: Ir,
        shape: Shape,
        parts: &[&Lowered],
    ) -> Result<Lowered, Refusal> {
        let nodes = parts
            .iter()
            .fold(1_u64, |so_far, part| so_far.saturating_add(part.nodes));
        self.charge(module, span, nodes)?;
        Ok(Lowered { expr, shape, nodes })
    }

    fn fresh_binder(&mut self, module: usize, hint: &str, span: Span) -> Result<Name, Refusal> {
        self.fresh = self.fresh.saturating_add(1);
        let mut text = String::from(hint);
        text.push_str("_b");
        text.push_str(&self.fresh.to_string());
        self.name_of(module, &text, span)
    }

    /// One value out of what an expression holds, if it is a value.
    pub fn value(&mut self, module: usize, span: Span, held: Held<'a>) -> Result<Lowered, Refusal> {
        match held {
            Held::Value(lowered) => Ok(lowered),
            Held::Input => self.refuse(module, span, Reason::WholeInputRead),
            Held::Context => self.refuse(module, span, Reason::WholeContextRead),
            Held::View { .. } => self.refuse(module, span, Reason::NextNotAView),
            Held::OwnId => self.refuse(module, span, Reason::OwnIdRead),
            Held::Function(_) => self.refuse(module, span, Reason::FunctionNotLiteral),
        }
    }

    /// Whether a make's `id` is the library's `minted_id` of the move's context, which leaves that id to the kernel to
    /// mint at the sender's commit (decisions 174 and 191 (p)). Anything else is lowered as the id the sender gives.
    pub fn says_minted_id(
        &mut self,
        module: usize,
        expr: &'a Expr<'a>,
        env: &Env<'a>,
        depth: DepthLeft,
    ) -> Result<bool, Refusal> {
        let below = depth
            .deeper()
            .map_err(|reached| self.limit_at(module, expr.span, reached))?;
        let (operator, arguments): (&QualifiedName<'a>, Vec<&'a Expr<'a>>) =
            if let ExprKind::Call { operator, arguments } = &expr.kind {
                (operator, arguments.iter().collect())
            } else if let ExprKind::MethodCall {
                receiver,
                operator,
                arguments,
            } = &expr.kind
            {
                let mut all: Vec<&'a Expr<'a>> = vec![&**receiver];
                all.extend(arguments.iter());
                (operator, all)
            } else {
                return Ok(false);
            };
        let named = operator.last().text;
        if named != "minted_id"
            || operator
                .as_plain()
                .is_some_and(|plain| env.iter().any(|(bound, _)| *bound == plain.text))
        {
            return Ok(false);
        }
        let Some(Found::Definition { module: behind, .. }) = self.program.find_value(module, operator) else {
            return Ok(false);
        };
        if !self.program.is_from_library(behind) {
            return Ok(false);
        }
        self.used.insert((behind, named));
        let [of] = arguments.as_slice() else {
            return self.refuse_named(module, expr.span, Reason::WrongArgumentCount, named);
        };
        let of = self.lower(module, of, env, below.child())?;
        if !matches!(of, Held::Context) {
            return self.refuse_named(module, expr.span, Reason::WholeContextRead, named);
        }
        Ok(true)
    }

    /// Lowers an expression to a value.
    pub fn lower_value(
        &mut self,
        module: usize,
        expr: &'a Expr<'a>,
        env: &Env<'a>,
        depth: DepthLeft,
    ) -> Result<Lowered, Refusal> {
        let below = depth
            .deeper()
            .map_err(|reached| self.limit_at(module, expr.span, reached))?;
        let held = self.lower(module, expr, env, below.child())?;
        self.value(module, expr.span, held)
    }

    /// Lowers an expression to whatever it stands for.
    pub fn lower(
        &mut self,
        module: usize,
        expr: &'a Expr<'a>,
        env: &Env<'a>,
        depth: DepthLeft,
    ) -> Result<Held<'a>, Refusal> {
        let span = expr.span;
        let below = depth.deeper().map_err(|reached| self.limit_at(module, span, reached))?;
        self.charge(module, span, 1)?;
        let plain = |lowered: Lowered| Ok(Held::Value(lowered));
        match &expr.kind {
            ExprKind::Name(name) => self.lower_name(module, name, env, span, below.child()),
            ExprKind::Integer(literal) => {
                let digits: String = literal.digits().collect();
                let value = match literal.radix {
                    temper_quint_parser::Radix::Decimal => digits.parse::<i128>(),
                    temper_quint_parser::Radix::Hexadecimal => i128::from_str_radix(&digits, 16),
                };
                let Ok(value) = value else {
                    return self.refuse(module, span, Reason::IntegerTooLarge);
                };
                let made = Ir::Literal(Value::Int(Int::from_i128(value)));
                plain(self.node(module, span, made, Shape::Integer(value), &[])?)
            }
            ExprKind::Boolean(value) => {
                plain(self.node(module, span, Ir::Literal(Value::Bool(*value)), Shape::Plain, &[])?)
            }
            ExprKind::Text(text) => {
                let made = Ir::Literal(Value::Text(text.text.to_string().into()));
                plain(self.node(module, span, made, Shape::Text(text.text.to_string()), &[])?)
            }
            ExprKind::Call { operator, arguments } => {
                let arguments: Vec<&'a Expr<'a>> = arguments.iter().collect();
                self.lower_call(module, operator, &arguments, span, env, below.child())
            }
            ExprKind::MethodCall {
                receiver,
                operator,
                arguments,
            } => {
                let mut all: Vec<&'a Expr<'a>> = vec![&**receiver];
                all.extend(arguments.iter());
                self.lower_call(module, operator, &all, span, env, below.child())
            }
            ExprKind::Field { record, field } => {
                let of = self.lower(module, record, env, below.child())?;
                self.lower_field(module, of, field.last().text, span)
            }
            ExprKind::Index { list, index } => {
                let (list, index) = (
                    self.lower_value(module, list, env, below.child())?,
                    self.lower_value(module, index, env, below.child())?,
                );
                plain(self.binary_node(module, span, BinaryOp::At, &list, &index, item_of(&list.shape))?)
            }
            ExprKind::Negate(inner) => {
                let inner = self.lower_value(module, inner, env, below.child())?;
                plain(self.unary_node(module, span, UnaryOp::Negate, &inner, Shape::Plain)?)
            }
            ExprKind::Binary { operator, left, right } => {
                let (left, right) = (
                    self.lower_value(module, left, env, below.child())?,
                    self.lower_value(module, right, env, below.child())?,
                );
                plain(self.lower_binary(module, *operator, &left, &right, span)?)
            }
            ExprKind::AndBlock(items) => {
                plain(self.lower_many(module, ManyOp::And, items, span, env, below.child())?)
            }
            ExprKind::OrBlock(items) => plain(self.lower_many(module, ManyOp::Or, items, span, env, below.child())?),
            ExprKind::Match { scrutinee, arms } => {
                plain(self.lower_match(module, scrutinee, arms, span, env, below.child())?)
            }
            ExprKind::Record { spread, fields } => {
                let mut values = Vec::new();
                for field in fields {
                    let value = self.lower_value(module, &field.value, env, below.child())?;
                    values.push((field.label.text, value));
                }
                plain(self.lower_record(module, spread.as_deref(), values, span, env, below.child())?)
            }
            ExprKind::List(items) => plain(self.lower_list(module, items, span, env, below.child())?),
            ExprKind::If { branches, otherwise } => {
                let mut result = self.lower_value(module, otherwise, env, below.child())?;
                for branch in branches.iter().rev() {
                    let condition = self.lower_value(module, &branch.condition, env, below.child())?;
                    let then = self.lower_value(module, &branch.then, env, below.child())?;
                    let shape = then.shape.clone();
                    let made = Ir::If {
                        condition: Box::new(condition.expr.clone()),
                        then: Box::new(then.expr.clone()),
                        otherwise: Box::new(result.expr.clone()),
                    };
                    result = self.node(module, span, made, shape, &[&condition, &then, &result])?;
                }
                plain(result)
            }
            ExprKind::Let { definitions, body } => {
                let mut inner = env.clone();
                for definition in definitions {
                    self.bind_let(module, definition, &mut inner, span, below.child())?;
                }
                self.lower(module, body, &inner, below.child())
            }
            ExprKind::Lambda { parameters, body } => Ok(Held::Function(Closure {
                parameters: parameters.iter().map(binder_name).collect(),
                body,
                module,
                env: env.clone(),
            })),
            ExprKind::Assign { .. }
            | ExprKind::All(_)
            | ExprKind::Any(_)
            | ExprKind::Unit
            | ExprKind::Tuple(_)
            | ExprKind::TupleItem { .. }
            | ExprKind::TupleLambda { .. } => self.refuse(module, span, Reason::OperatorNotClosed),
        }
    }

    /// One definition inside an expression: a value now, or a function for when it is called.
    fn bind_let(
        &mut self,
        module: usize,
        definition: &'a Definition<'a>,
        env: &mut Env<'a>,
        span: Span,
        depth: DepthLeft,
    ) -> Result<(), Refusal> {
        let below = depth.deeper().map_err(|reached| self.limit_at(module, span, reached))?;
        let Definition::Operator(inner) = definition else {
            return self.refuse(module, span, Reason::Destructuring);
        };
        let Some(body) = &inner.body else {
            return self.refuse(module, inner.span, Reason::DefinitionWithNoBody);
        };
        let parameters = parameter_names(inner);
        let held = if parameters.is_empty() {
            self.lower(module, body, env, below.child())?
        } else {
            Held::Function(Closure {
                parameters,
                body,
                module,
                env: env.clone(),
            })
        };
        env.push((inner.name.last().text, held));
        Ok(())
    }

    fn lower_name(
        &mut self,
        module: usize,
        name: &QualifiedName<'a>,
        env: &Env<'a>,
        span: Span,
        depth: DepthLeft,
    ) -> Result<Held<'a>, Refusal> {
        let below = depth.deeper().map_err(|reached| self.limit_at(module, span, reached))?;
        if let Some(plain) = name.as_plain()
            && let Some((_, held)) = env.iter().rev().find(|(bound, _)| *bound == plain.text)
        {
            return Ok(held.clone());
        }
        let named = name.last().text;
        match self.program.find_value(module, name) {
            Some(Found::Constructor {
                module: behind,
                constructor,
            }) => {
                if constructor.variant.payload.is_some() {
                    return self.refuse_named(module, span, Reason::FunctionNotLiteral, named);
                }
                let variant = self.wire(behind, named, span)?;
                let made = Ir::Variant {
                    name: variant,
                    payload: None,
                };
                Ok(Held::Value(self.node(module, span, made, Shape::Plain, &[])?))
            }
            Some(Found::Variable { .. }) => {
                let Some(record) = self.tables.get(named).cloned() else {
                    return self.refuse_named(module, span, Reason::ReadsATable, named);
                };
                self.tables_read = self.tables_read.saturating_add(1);
                let made = Ir::Table(record.clone());
                Ok(Held::Value(self.node(module, span, made, Shape::Table(record), &[])?))
            }
            Some(Found::Definition {
                module: behind,
                definition,
            }) => {
                self.used.insert((behind, named));
                let parameters = parameter_names(definition);
                if parameters.is_empty() {
                    let Some(body) = &definition.body else {
                        return self.refuse_named(module, span, Reason::DefinitionWithNoBody, named);
                    };
                    return self.lower(behind, body, &Vec::new(), below.child());
                }
                let Some(body) = &definition.body else {
                    return self.refuse_named(module, span, Reason::DefinitionWithNoBody, named);
                };
                Ok(Held::Function(Closure {
                    parameters,
                    body,
                    module: behind,
                    env: Vec::new(),
                }))
            }
            Some(Found::Constant { .. }) | None => self.refuse_named(module, span, Reason::OperatorNotClosed, named),
        }
    }

    /// One field of what an expression holds.
    pub fn lower_field(
        &mut self,
        module: usize,
        of: Held<'a>,
        label: &'a str,
        span: Span,
    ) -> Result<Held<'a>, Refusal> {
        match of {
            Held::Input => {
                let key = self.wire(module, label, span)?;
                Ok(Held::Value(self.node(
                    module,
                    span,
                    Ir::Input(key),
                    Shape::Plain,
                    &[],
                )?))
            }
            Held::Context => {
                let made = match label {
                    "now" => Ir::Context(Context::Now),
                    "principal" => Ir::Context(Context::Principal),
                    _ => return self.refuse_named(module, span, Reason::WholeContextRead, label),
                };
                Ok(Held::Value(self.node(module, span, made, Shape::Plain, &[])?))
            }
            Held::View { record, module: owner } => match label {
                "id" => Ok(Held::OwnId),
                "self" => {
                    let made = self.node(module, span, Ir::This, Shape::Record(record), &[])?;
                    Ok(Held::Value(made))
                }
                _ => {
                    let child = self.child_of_view(owner, label, span)?;
                    self.tables_read = self.tables_read.saturating_add(1);
                    let made = self.node(module, span, Ir::Table(child.clone()), Shape::Table(child), &[])?;
                    Ok(Held::Value(made))
                }
            },
            Held::Value(lowered) => {
                let Shape::Record(record) = &lowered.shape else {
                    return self.refuse_named(module, span, Reason::FieldOfNoRecord, label);
                };
                let record = record.clone();
                let field = self.field_wire(&record, label, module, span)?;
                let made = Ir::Field {
                    of: Box::new(lowered.expr.clone()),
                    record,
                    field,
                };
                Ok(Held::Value(self.node(module, span, made, Shape::Plain, &[&lowered])?))
            }
            Held::OwnId | Held::Function(_) => self.refuse_named(module, span, Reason::FieldOfNoRecord, label),
        }
    }

    /// The child type a view's `<child module>_rows` field names.
    pub fn child_of_view(&self, _owner: usize, label: &str, span: Span) -> Result<Name, Refusal> {
        match self.tables.get(label) {
            Some(child) => Ok(child.clone()),
            None => self.refuse_named(_owner, span, Reason::NextNotAView, label),
        }
    }

    /// A field's wire name, by the wire table of its record's module.
    pub fn field_wire(&self, record: &Name, label: &str, module: usize, span: Span) -> Result<Name, Refusal> {
        let owner = self
            .records
            .iter()
            .find(|(_, name)| *name == record)
            .map_or(module, |(owner, _)| *owner);
        self.wire(owner, label, span)
    }

    fn unary_node(
        &mut self,
        module: usize,
        span: Span,
        op: UnaryOp,
        of: &Lowered,
        shape: Shape,
    ) -> Result<Lowered, Refusal> {
        self.node(module, span, Ir::Unary(op, Box::new(of.expr.clone())), shape, &[of])
    }

    fn binary_node(
        &mut self,
        module: usize,
        span: Span,
        op: BinaryOp,
        one: &Lowered,
        two: &Lowered,
        shape: Shape,
    ) -> Result<Lowered, Refusal> {
        let made = Ir::Binary(op, Box::new(one.expr.clone()), Box::new(two.expr.clone()));
        self.node(module, span, made, shape, &[one, two])
    }

    fn lower_binary(
        &mut self,
        module: usize,
        operator: BinaryOperator,
        left: &Lowered,
        right: &Lowered,
        span: Span,
    ) -> Result<Lowered, Refusal> {
        let op = match operator {
            BinaryOperator::Multiply => BinaryOp::Multiply,
            BinaryOperator::Divide => BinaryOp::Divide,
            BinaryOperator::Remainder => BinaryOp::Remainder,
            BinaryOperator::Add => BinaryOp::Add,
            BinaryOperator::Subtract => BinaryOp::Subtract,
            BinaryOperator::Greater => BinaryOp::Greater,
            BinaryOperator::Less => BinaryOp::Less,
            BinaryOperator::GreaterOrEqual => BinaryOp::GreaterOrEqual,
            BinaryOperator::LessOrEqual => BinaryOp::LessOrEqual,
            BinaryOperator::NotEqual => return self.equality(module, span, BinaryOp::NotEqual, left, right),
            BinaryOperator::Equal => return self.equality(module, span, BinaryOp::Equal, left, right),
            BinaryOperator::Iff => BinaryOp::Iff,
            BinaryOperator::Implies => BinaryOp::Implies,
            BinaryOperator::And => return self.many_node(module, span, ManyOp::And, &[left, right], Shape::Plain),
            BinaryOperator::Or => return self.many_node(module, span, ManyOp::Or, &[left, right], Shape::Plain),
            BinaryOperator::Power | BinaryOperator::LeadsTo | BinaryOperator::Pair => {
                return self.refuse(module, span, Reason::OperatorNotClosed);
            }
        };
        self.binary_node(module, span, op, left, right, Shape::Plain)
    }

    /// Whether two values are equal, or differ. A row is equal to a row in the fields its type declares, as Quint reads
    /// it: to Quint a row holds no more, and a stored row also holds the times the kernel keeps on it. Anything of
    /// another shape is compared whole.
    fn equality(
        &mut self,
        module: usize,
        span: Span,
        op: BinaryOp,
        one: &Lowered,
        two: &Lowered,
    ) -> Result<Lowered, Refusal> {
        let record = match (&one.shape, &two.shape) {
            (Shape::Record(record), _) | (_, Shape::Record(record)) => record.clone(),
            _ => return self.binary_node(module, span, op, one, two, Shape::Plain),
        };
        let Some(fields) = self.row_fields.get(&record).cloned() else {
            return self.binary_node(module, span, op, one, two, Shape::Plain);
        };
        let mut each = Vec::new();
        for field in fields {
            let read = |of: &Lowered| {
                Box::new(Ir::Field {
                    of: Box::new(of.expr.clone()),
                    record: record.clone(),
                    field: field.clone(),
                })
            };
            let same = Ir::Binary(BinaryOp::Equal, read(one), read(two));
            each.push(self.node(module, span, same, Shape::Plain, &[one, two])?);
        }
        let parts: Vec<&Lowered> = each.iter().collect();
        let all = self.many_node(module, span, ManyOp::And, &parts, Shape::Plain)?;
        if op == BinaryOp::NotEqual {
            return self.unary_node(module, span, UnaryOp::Not, &all, Shape::Plain);
        }
        Ok(all)
    }

    fn many_node(
        &mut self,
        module: usize,
        span: Span,
        op: ManyOp,
        items: &[&Lowered],
        shape: Shape,
    ) -> Result<Lowered, Refusal> {
        let made = Ir::Many(op, items.iter().map(|item| item.expr.clone()).collect());
        self.node(module, span, made, shape, items)
    }

    fn lower_many(
        &mut self,
        module: usize,
        op: ManyOp,
        items: &'a [Expr<'a>],
        span: Span,
        env: &Env<'a>,
        depth: DepthLeft,
    ) -> Result<Lowered, Refusal> {
        let below = depth.deeper().map_err(|reached| self.limit_at(module, span, reached))?;
        let mut lowered = Vec::new();
        for item in items {
            lowered.push(self.lower_value(module, item, env, below.child())?);
        }
        let parts: Vec<&Lowered> = lowered.iter().collect();
        self.many_node(module, span, op, &parts, Shape::Plain)
    }

    fn lower_list(
        &mut self,
        module: usize,
        items: &'a [Expr<'a>],
        span: Span,
        env: &Env<'a>,
        depth: DepthLeft,
    ) -> Result<Lowered, Refusal> {
        let below = depth.deeper().map_err(|reached| self.limit_at(module, span, reached))?;
        let mut lowered = Vec::new();
        for item in items {
            lowered.push(self.lower_value(module, item, env, below.child())?);
        }
        let shape = lowered.first().map_or(Shape::Plain, |first| first.shape.clone());
        let parts: Vec<&Lowered> = lowered.iter().collect();
        self.many_node(module, span, ManyOp::MakeList, &parts, Shape::Items(Box::new(shape)))
    }

    /// A record value, or one with some fields replaced.
    fn lower_record(
        &mut self,
        module: usize,
        spread: Option<&'a Expr<'a>>,
        values: Vec<(&'a str, Lowered)>,
        span: Span,
        env: &Env<'a>,
        depth: DepthLeft,
    ) -> Result<Lowered, Refusal> {
        let below = depth.deeper().map_err(|reached| self.limit_at(module, span, reached))?;
        match spread {
            None => {
                let mut fields = BTreeMap::new();
                let mut nodes = 1_u64;
                for (label, value) in values {
                    nodes = nodes.saturating_add(value.nodes);
                    fields.insert(self.name_of(module, label, span)?, value.expr);
                }
                self.charge(module, span, nodes)?;
                Ok(Lowered {
                    expr: Ir::MakeRecord(fields.into()),
                    shape: Shape::Plain,
                    nodes,
                })
            }
            Some(spread) => {
                let mut result = self.lower_value(module, spread, env, below.child())?;
                for (label, value) in values {
                    let field = match &result.shape {
                        Shape::Record(record) => self.field_wire(record, label, module, span)?,
                        Shape::Plain | Shape::Table(_) | Shape::Items(_) | Shape::Integer(_) | Shape::Text(_) => {
                            self.name_of(module, label, span)?
                        }
                    };
                    let shape = result.shape.clone();
                    let made = Ir::With {
                        of: Box::new(result.expr.clone()),
                        field,
                        value: Box::new(value.expr.clone()),
                    };
                    result = self.node(module, span, made, shape, &[&result, &value])?;
                }
                Ok(result)
            }
        }
    }

    fn lower_match(
        &mut self,
        module: usize,
        scrutinee: &'a Expr<'a>,
        arms: &'a [MatchArm<'a>],
        span: Span,
        env: &Env<'a>,
        depth: DepthLeft,
    ) -> Result<Lowered, Refusal> {
        let below = depth.deeper().map_err(|reached| self.limit_at(module, span, reached))?;
        let on = self.lower_value(module, scrutinee, env, below.child())?;
        let mut made = Vec::new();
        let mut lowered_arms: Vec<Lowered> = Vec::new();
        let mut named: Vec<&'a str> = Vec::new();
        let mut owner: Option<(usize, &'a [temper_quint_parser::SumVariant<'a>])> = None;
        for arm in arms {
            match &arm.pattern {
                ArmPattern::Wildcard(_) => {}
                ArmPattern::Variant { label, payload } => {
                    let Some(Found::Constructor {
                        module: behind,
                        constructor,
                    }) = self.program.find_value(module, &plain_name(*label))
                    else {
                        return self.refuse_named(module, label.span, Reason::UnknownName, label.text);
                    };
                    if owner.is_none()
                        && let Some(TypeDeclared::Sum { variants, .. }) = self
                            .program
                            .module(behind)
                            .and_then(|found| found.types.get(constructor.type_name).copied())
                    {
                        owner = Some((behind, variants));
                    }
                    named.push(label.text);
                    let mut inner = env.clone();
                    let bound = match payload {
                        ArmPayload::Named(name) => {
                            let binder = self.fresh_binder(module, name.text, name.span)?;
                            let holds = self.node(module, name.span, Ir::Bound(binder.clone()), Shape::Plain, &[])?;
                            inner.push((name.text, Held::Value(holds)));
                            Some(binder)
                        }
                        ArmPayload::Hole(_) | ArmPayload::None => None,
                    };
                    let body = self.lower_value(module, &arm.body, &inner, below.child())?;
                    made.push(IrArm {
                        variant: self.wire(behind, label.text, label.span)?,
                        bound,
                        body: body.expr.clone(),
                    });
                    lowered_arms.push(body);
                }
            }
        }
        // A wildcard stands for every variant no arm names: the IR's match lists each.
        if let Some(arm) = arms.iter().find(|arm| matches!(arm.pattern, ArmPattern::Wildcard(_))) {
            let body = self.lower_value(module, &arm.body, env, below.child())?;
            let Some((behind, variants)) = owner else {
                return Ok(body);
            };
            for variant in variants.iter().filter(|variant| !named.contains(&variant.label.text)) {
                // The IR's arm with no binder ignores a payload, which is what a wildcard does.
                made.push(IrArm {
                    variant: self.wire(behind, variant.label.text, variant.label.span)?,
                    bound: None,
                    body: body.expr.clone(),
                });
                lowered_arms.push(body.clone());
            }
        }
        let shape = lowered_arms.first().map_or(Shape::Plain, |first| first.shape.clone());
        let mut parts: Vec<&Lowered> = lowered_arms.iter().collect();
        parts.push(&on);
        let expr = Ir::Match {
            on: Box::new(on.expr.clone()),
            arms: made,
        };
        self.node(module, span, expr, shape, &parts)
    }

    /// A function's body, with these held in its parameters.
    pub fn apply(
        &mut self,
        function: &Closure<'a>,
        arguments: Vec<Held<'a>>,
        span: Span,
        depth: DepthLeft,
    ) -> Result<Held<'a>, Refusal> {
        if function.parameters.len() != arguments.len() {
            return self.refuse(function.module, span, Reason::WrongArgumentCount);
        }
        let below = depth
            .deeper()
            .map_err(|reached| self.limit_at(function.module, span, reached))?;
        let mut inner = function.env.clone();
        for (parameter, argument) in function.parameters.iter().zip(arguments) {
            if let Some(name) = parameter {
                inner.push((name, argument));
            }
        }
        self.lower(function.module, function.body, &inner, below.child())
    }

    /// What a function gives for values held in fresh binders: for a bind or a fold, whose body the IR keeps
    /// as one expression.
    fn bind_function(
        &mut self,
        module: usize,
        function: &Closure<'a>,
        shapes: &[Shape],
        span: Span,
        depth: DepthLeft,
    ) -> Result<(Vec<Name>, Lowered), Refusal> {
        let below = depth.deeper().map_err(|reached| self.limit_at(module, span, reached))?;
        let mut binders = Vec::new();
        let mut arguments = Vec::new();
        for (parameter, shape) in function.parameters.iter().zip(shapes) {
            let binder = self.fresh_binder(module, parameter.unwrap_or("hole"), span)?;
            let holds = self.node(module, span, Ir::Bound(binder.clone()), shape.clone(), &[])?;
            arguments.push(Held::Value(holds));
            binders.push(binder);
        }
        let body = self.apply(function, arguments, span, below.child())?;
        let body = self.value(module, span, body)?;
        Ok((binders, body))
    }

    fn function_of(
        &mut self,
        module: usize,
        argument: &'a Expr<'a>,
        env: &Env<'a>,
        depth: DepthLeft,
    ) -> Result<Closure<'a>, Refusal> {
        let below = depth
            .deeper()
            .map_err(|reached| self.limit_at(module, argument.span, reached))?;
        match self.lower(module, argument, env, below.child())? {
            Held::Function(function) => Ok(function),
            Held::Value(_) | Held::Input | Held::Context | Held::View { .. } | Held::OwnId => {
                self.refuse(module, argument.span, Reason::FunctionNotLiteral)
            }
        }
    }

    fn lower_call(
        &mut self,
        module: usize,
        operator: &QualifiedName<'a>,
        arguments: &[&'a Expr<'a>],
        span: Span,
        env: &Env<'a>,
        depth: DepthLeft,
    ) -> Result<Held<'a>, Refusal> {
        let below = depth.deeper().map_err(|reached| self.limit_at(module, span, reached))?;
        let named = operator.last().text;
        if let Some(plain) = operator.as_plain()
            && let Some((_, held)) = env.iter().rev().find(|(bound, _)| *bound == plain.text)
        {
            let Held::Function(function) = held.clone() else {
                return self.refuse_named(module, span, Reason::FunctionNotLiteral, named);
            };
            let given = self.lower_arguments(module, arguments, env, below.child())?;
            return self.apply(&function, given, span, below.child());
        }
        match self.program.find_value(module, operator) {
            Some(Found::Constructor { module: behind, .. }) => {
                let [payload] = arguments else {
                    return self.refuse_named(module, span, Reason::WrongArgumentCount, named);
                };
                let payload = self.lower_value(module, payload, env, below.child())?;
                let variant = self.wire(behind, named, span)?;
                let made = Ir::Variant {
                    name: variant,
                    payload: Some(Box::new(payload.expr.clone())),
                };
                Ok(Held::Value(self.node(module, span, made, Shape::Plain, &[&payload])?))
            }
            Some(Found::Definition {
                module: behind,
                definition,
            }) => {
                self.used.insert((behind, named));
                if self.program.is_from_library(behind)
                    && let Some(primitive) = self.lower_primitive(module, named, arguments, span, env, below.child())?
                {
                    return Ok(primitive);
                }
                let function = self.closure_of(module, behind, definition, named, span)?;
                let given = self.lower_arguments(module, arguments, env, below.child())?;
                self.apply(&function, given, span, below.child())
            }
            Some(Found::Variable { .. } | Found::Constant { .. }) => {
                self.refuse_named(module, span, Reason::FunctionNotLiteral, named)
            }
            None => self
                .lower_builtin(module, named, arguments, span, env, below.child())
                .map(Held::Value),
        }
    }

    fn closure_of(
        &self,
        module: usize,
        behind: usize,
        definition: &'a OperatorDefinition<'a>,
        named: &str,
        span: Span,
    ) -> Result<Closure<'a>, Refusal> {
        let Some(body) = &definition.body else {
            return self.refuse_named(module, span, Reason::DefinitionWithNoBody, named);
        };
        Ok(Closure {
            parameters: parameter_names(definition),
            body,
            module: behind,
            env: Vec::new(),
        })
    }

    fn lower_arguments(
        &mut self,
        module: usize,
        arguments: &[&'a Expr<'a>],
        env: &Env<'a>,
        depth: DepthLeft,
    ) -> Result<Vec<Held<'a>>, Refusal> {
        let below = depth
            .deeper()
            .map_err(|reached| self.limit_at(module, Span { start: 0, end: 0 }, reached))?;
        let mut given = Vec::new();
        for argument in arguments {
            given.push(self.lower(module, argument, env, below.child())?);
        }
        Ok(given)
    }

    fn lower_values(
        &mut self,
        module: usize,
        arguments: &[&'a Expr<'a>],
        env: &Env<'a>,
        depth: DepthLeft,
    ) -> Result<Vec<Lowered>, Refusal> {
        let below = depth
            .deeper()
            .map_err(|reached| self.limit_at(module, Span { start: 0, end: 0 }, reached))?;
        let mut given = Vec::new();
        for argument in arguments {
            given.push(self.lower_value(module, argument, env, below.child())?);
        }
        Ok(given)
    }

    /// The operators of Quint's that the library lists as closed.
    fn lower_builtin(
        &mut self,
        module: usize,
        named: &'a str,
        arguments: &[&'a Expr<'a>],
        span: Span,
        env: &Env<'a>,
        depth: DepthLeft,
    ) -> Result<Lowered, Refusal> {
        let below = depth.deeper().map_err(|reached| self.limit_at(module, span, reached))?;
        match named {
            "filter" | "select" | "map" | "forall" | "exists" => {
                let [over, function] = arguments else {
                    return self.refuse_named(module, span, Reason::WrongArgumentCount, named);
                };
                let over = self.lower_value(module, over, env, below.child())?;
                let function = self.function_of(module, function, env, below.child())?;
                self.lower_bind(module, named, &over, &function, span, below.child())
            }
            "fold" | "foldl" => {
                let [over, start, function] = arguments else {
                    return self.refuse_named(module, span, Reason::WrongArgumentCount, named);
                };
                let over = self.lower_value(module, over, env, below.child())?;
                let start = self.lower_value(module, start, env, below.child())?;
                let function = self.function_of(module, function, env, below.child())?;
                let shapes = [start.shape.clone(), item_of(&over.shape)];
                let (binders, body) = self.bind_function(module, &function, &shapes, span, below.child())?;
                let [total, bound] = binders.as_slice() else {
                    return self.refuse_named(module, span, Reason::WrongArgumentCount, named);
                };
                let shape = start.shape.clone();
                let made = Ir::Fold {
                    over: Box::new(over.expr.clone()),
                    start: Box::new(start.expr.clone()),
                    total: total.clone(),
                    bound: bound.clone(),
                    body: Box::new(body.expr.clone()),
                };
                self.node(module, span, made, shape, &[&over, &start, &body])
            }
            "mapBy" => {
                let [over, function] = arguments else {
                    return self.refuse_named(module, span, Reason::WrongArgumentCount, named);
                };
                let over = self.lower_value(module, over, env, below.child())?;
                let function = self.function_of(module, function, env, below.child())?;
                let (binders, body) =
                    self.bind_function(module, &function, &[item_of(&over.shape)], span, below.child())?;
                let [bound] = binders.as_slice() else {
                    return self.refuse_named(module, span, Reason::WrongArgumentCount, named);
                };
                let total = self.fresh_binder(module, "so_far", span)?;
                let made = Ir::Fold {
                    over: Box::new(over.expr.clone()),
                    start: Box::new(Ir::MakeMap(Vec::new())),
                    total: total.clone(),
                    bound: bound.clone(),
                    body: Box::new(Ir::Put {
                        map: Box::new(Ir::Bound(total)),
                        key: Box::new(Ir::Bound(bound.clone())),
                        value: Box::new(body.expr.clone()),
                    }),
                };
                self.node(module, span, made, Shape::Plain, &[&over, &body])
            }
            "setBy" => {
                let [map, key, function] = arguments else {
                    return self.refuse_named(module, span, Reason::WrongArgumentCount, named);
                };
                let map = self.lower_value(module, map, env, below.child())?;
                let key = self.lower_value(module, key, env, below.child())?;
                let function = self.function_of(module, function, env, below.child())?;
                let held = self.binary_node(module, span, BinaryOp::Get, &map, &key, Shape::Plain)?;
                let value = self.apply(&function, vec![Held::Value(held)], span, below.child())?;
                let value = self.value(module, span, value)?;
                self.put_node(module, span, &map, &key, &value)
            }
            "field" | "with" => self.lower_record_form(module, named, arguments, span, env, below.child()),
            "Map" => self.lower_map(module, arguments, span, env, below.child()),
            _ => {
                let given = self.lower_values(module, arguments, env, below.child())?;
                let parts: Vec<&Lowered> = given.iter().collect();
                self.lower_plain_builtin(module, named, &parts, span)
            }
        }
    }

    fn put_node(
        &mut self,
        module: usize,
        span: Span,
        map: &Lowered,
        key: &Lowered,
        value: &Lowered,
    ) -> Result<Lowered, Refusal> {
        let made = Ir::Put {
            map: Box::new(map.expr.clone()),
            key: Box::new(key.expr.clone()),
            value: Box::new(value.expr.clone()),
        };
        self.node(module, span, made, map.shape.clone(), &[map, key, value])
    }

    fn lower_record_form(
        &mut self,
        module: usize,
        named: &'a str,
        arguments: &[&'a Expr<'a>],
        span: Span,
        env: &Env<'a>,
        depth: DepthLeft,
    ) -> Result<Lowered, Refusal> {
        let below = depth.deeper().map_err(|reached| self.limit_at(module, span, reached))?;
        let Some(ExprKind::Text(label)) = arguments.get(1).map(|argument| &argument.kind) else {
            return self.refuse_named(module, span, Reason::NotLiteral, named);
        };
        let Some(of) = arguments.first() else {
            return self.refuse_named(module, span, Reason::WrongArgumentCount, named);
        };
        if named == "field" {
            let of = self.lower(module, of, env, below.child())?;
            let held = self.lower_field(module, of, label.text, span)?;
            return self.value(module, span, held);
        }
        let [_, _, value] = arguments else {
            return self.refuse_named(module, span, Reason::WrongArgumentCount, named);
        };
        let value = self.lower_value(module, value, env, below.child())?;
        self.lower_record(module, Some(of), vec![(label.text, value)], span, env, below.child())
    }

    fn lower_bind(
        &mut self,
        module: usize,
        named: &'a str,
        over: &Lowered,
        function: &Closure<'a>,
        span: Span,
        depth: DepthLeft,
    ) -> Result<Lowered, Refusal> {
        let below = depth.deeper().map_err(|reached| self.limit_at(module, span, reached))?;
        let (binders, body) = self.bind_function(module, function, &[item_of(&over.shape)], span, below.child())?;
        let [bound] = binders.as_slice() else {
            return self.refuse_named(module, span, Reason::WrongArgumentCount, named);
        };
        let (op, shape) = match named {
            "forall" => (BindOp::ForAll, Shape::Plain),
            "exists" => (BindOp::Exists, Shape::Plain),
            "map" => (BindOp::Transform, Shape::Items(Box::new(body.shape.clone()))),
            _ => (BindOp::Filter, over.shape.clone()),
        };
        let made = Ir::Bind {
            op,
            over: Box::new(over.expr.clone()),
            bound: bound.clone(),
            body: Box::new(body.expr.clone()),
        };
        self.node(module, span, made, shape, &[over, &body])
    }

    fn lower_plain_builtin(
        &mut self,
        module: usize,
        named: &str,
        given: &[&Lowered],
        span: Span,
    ) -> Result<Lowered, Refusal> {
        match (named, given) {
            ("Set", _) => {
                let shape = given.first().map_or(Shape::Plain, |first| first.shape.clone());
                self.many_node(module, span, ManyOp::MakeSet, given, Shape::Items(Box::new(shape)))
            }
            ("List", _) => {
                let shape = given.first().map_or(Shape::Plain, |first| first.shape.clone());
                self.many_node(module, span, ManyOp::MakeList, given, Shape::Items(Box::new(shape)))
            }
            ("and", _) => self.many_node(module, span, ManyOp::And, given, Shape::Plain),
            ("or", _) => self.many_node(module, span, ManyOp::Or, given, Shape::Plain),
            ("not", [one]) => self.unary_node(module, span, UnaryOp::Not, one, Shape::Plain),
            ("iuminus", [one]) => self.unary_node(module, span, UnaryOp::Negate, one, Shape::Plain),
            ("size", [one]) => self.unary_node(module, span, UnaryOp::Size, one, Shape::Plain),
            ("length", [one]) => self.unary_node(module, span, UnaryOp::Length, one, Shape::Plain),
            ("head", [one]) => self.unary_node(module, span, UnaryOp::Head, one, item_of(&one.shape)),
            ("tail", [one]) => self.unary_node(module, span, UnaryOp::Tail, one, one.shape.clone()),
            ("keys", [one]) => self.unary_node(module, span, UnaryOp::Keys, one, Shape::Plain),
            ("in", [item, set]) => self.binary_node(module, span, BinaryOp::Contains, set, item, Shape::Plain),
            ("get", [map, key]) => {
                let shape = match &map.shape {
                    Shape::Table(record) => Shape::Record(record.clone()),
                    Shape::Plain | Shape::Record(_) | Shape::Items(_) | Shape::Integer(_) | Shape::Text(_) => {
                        Shape::Plain
                    }
                };
                self.binary_node(module, span, BinaryOp::Get, map, key, shape)
            }
            ("nth", [list, position]) => {
                self.binary_node(module, span, BinaryOp::At, list, position, item_of(&list.shape))
            }
            ("put" | "set", [map, key, value]) => self.put_node(module, span, map, key, value),
            (_, [one, two]) => {
                let op = match named {
                    "eq" => return self.equality(module, span, BinaryOp::Equal, one, two),
                    "neq" => return self.equality(module, span, BinaryOp::NotEqual, one, two),
                    "iff" => BinaryOp::Iff,
                    "implies" => BinaryOp::Implies,
                    "iadd" => BinaryOp::Add,
                    "isub" => BinaryOp::Subtract,
                    "imul" => BinaryOp::Multiply,
                    "idiv" => BinaryOp::Divide,
                    "imod" => BinaryOp::Remainder,
                    "ilt" => BinaryOp::Less,
                    "ilte" => BinaryOp::LessOrEqual,
                    "igt" => BinaryOp::Greater,
                    "igte" => BinaryOp::GreaterOrEqual,
                    "contains" => BinaryOp::Contains,
                    "union" => BinaryOp::Union,
                    "intersect" => BinaryOp::Intersection,
                    "exclude" => BinaryOp::Difference,
                    "subseteq" => BinaryOp::IsSubset,
                    "append" => BinaryOp::Append,
                    "concat" => BinaryOp::Concat,
                    _ => return self.refuse_named(module, span, Reason::OperatorNotClosed, named),
                };
                let shape = if matches!(named, "append" | "concat" | "union") {
                    one.shape.clone()
                } else {
                    Shape::Plain
                };
                self.binary_node(module, span, op, one, two, shape)
            }
            (_, _) => self.refuse_named(module, span, Reason::OperatorNotClosed, named),
        }
    }

    /// `Map(k -> v, ...)`: the IR's map, whose entries the parser keeps as pairs.
    fn lower_map(
        &mut self,
        module: usize,
        arguments: &[&'a Expr<'a>],
        span: Span,
        env: &Env<'a>,
        depth: DepthLeft,
    ) -> Result<Lowered, Refusal> {
        let below = depth.deeper().map_err(|reached| self.limit_at(module, span, reached))?;
        let mut entries = Vec::new();
        let mut nodes = 1_u64;
        for argument in arguments {
            let ExprKind::Binary {
                operator: BinaryOperator::Pair,
                left,
                right,
            } = &argument.kind
            else {
                return self.refuse(module, argument.span, Reason::NotLiteral);
            };
            let key = self.lower_value(module, left, env, below.child())?;
            let value = self.lower_value(module, right, env, below.child())?;
            nodes = nodes.saturating_add(key.nodes).saturating_add(value.nodes);
            entries.push((key.expr, value.expr));
        }
        self.charge(module, span, nodes)?;
        Ok(Lowered {
            expr: Ir::MakeMap(entries),
            shape: Shape::Plain,
            nodes,
        })
    }

    /// An agent kind a spec names, which its app's `agent_kinds` must declare (S-POLICY-02).
    pub fn agent_kind_named(&self, module: usize, kind: &str, span: Span) -> Result<Name, Refusal> {
        let named = self.name_of(module, kind, span)?;
        let declared = self.program.modules.last().and_then(|app| value_of(app, AGENT_KINDS));
        if declared.and_then(texts_of).is_some_and(|kinds| kinds.contains(&kind)) {
            return Ok(named);
        }
        self.refuse_named(module, span, Reason::MissingDeclaration, kind)
    }

    /// The library's primitives: what the kernel computes, or says of the move, and Quint only stands in for.
    /// Anything else in the library is a helper with a body, inlined like an author's.
    fn lower_primitive(
        &mut self,
        module: usize,
        named: &'a str,
        arguments: &[&'a Expr<'a>],
        span: Span,
        env: &Env<'a>,
        depth: DepthLeft,
    ) -> Result<Option<Held<'a>>, Refusal> {
        let below = depth.deeper().map_err(|reached| self.limit_at(module, span, reached))?;
        let context_form = match named {
            "is_person" => Some(Ir::CallerIs(CallerKind::Person)),
            "is_agent" => Some(Ir::CallerIs(CallerKind::AgentForPerson)),
            "is_app" => Some(Ir::CallerIs(CallerKind::App)),
            "is_platform" => Some(Ir::CallerIs(CallerKind::Platform)),
            "is_anonymous" => Some(Ir::CallerIs(CallerKind::Anonymous)),
            "acting_for" => Some(Ir::Context(Context::ActingFor)),
            _ => cause_named(named).map(Ir::CausedBy),
        };
        if let Some(made) = context_form {
            let [of] = arguments else {
                return self.refuse_named(module, span, Reason::WrongArgumentCount, named);
            };
            let of = self.lower(module, of, env, below.child())?;
            if !matches!(of, Held::Context) {
                return self.refuse_named(module, span, Reason::WholeContextRead, named);
            }
            return Ok(Some(Held::Value(self.node(module, span, made, Shape::Plain, &[])?)));
        }
        if named == "own_id" {
            let [of] = arguments else {
                return self.refuse_named(module, span, Reason::WrongArgumentCount, named);
            };
            let of = self.lower(module, of, env, below.child())?;
            if !matches!(of, Held::Context) {
                return self.refuse_named(module, span, Reason::WholeContextRead, named);
            }
            if !self.own_id_readable {
                return self.refuse_named(module, span, Reason::OwnIdRead, named);
            }
            // The move's own record's id, typed as an id of its own type, as the kernel hands it. A make's id is text
            // until it is typed, so a make takes its text by `format`.
            return Ok(Some(Held::Value(self.node(
                module,
                span,
                Ir::OwnId,
                Shape::Plain,
                &[],
            )?)));
        }
        if named == "sender" {
            let [of] = arguments else {
                return self.refuse_named(module, span, Reason::WrongArgumentCount, named);
            };
            let of = self.lower(module, of, env, below.child())?;
            if !matches!(of, Held::Context) {
                return self.refuse_named(module, span, Reason::WholeContextRead, named);
            }
            // The record whose message the move takes, as an id the move can answer to, which the kernel hands it. The
            // loader says where a move may read it: only where a message caused the move (decision 191 (j)).
            return Ok(Some(Held::Value(self.node(
                module,
                span,
                Ir::Sender,
                Shape::Plain,
                &[],
            )?)));
        }
        if named == "agent_kind_is" {
            let [of, kind] = arguments else {
                return self.refuse_named(module, span, Reason::WrongArgumentCount, named);
            };
            let of = self.lower(module, of, env, below.child())?;
            if !matches!(of, Held::Context) {
                return self.refuse_named(module, span, Reason::WholeContextRead, named);
            }
            let Some(kind) = crate::forms::text_of(kind) else {
                return self.refuse_named(module, span, Reason::NotLiteral, named);
            };
            let kind = self.agent_kind_named(module, kind, span)?;
            let made = Ir::AgentKindIs(kind);
            return Ok(Some(Held::Value(self.node(module, span, made, Shape::Plain, &[])?)));
        }
        if matches!(named, "milliseconds" | "seconds" | "minutes" | "hours" | "whole_days") {
            return self
                .lower_duration(module, named, arguments, span, env, below.child())
                .map(Some);
        }
        match named {
            "after" | "between" => {
                let given = self.lower_values(module, arguments, env, below.child())?;
                let [one, two] = given.as_slice() else {
                    return self.refuse_named(module, span, Reason::WrongArgumentCount, named);
                };
                let op = if named == "after" {
                    BinaryOp::TimePlus
                } else {
                    BinaryOp::TimeBetween
                };
                Ok(Some(Held::Value(self.binary_node(
                    module,
                    span,
                    op,
                    one,
                    two,
                    Shape::Plain,
                )?)))
            }
            "person_of" => {
                let given = self.lower_values(module, arguments, env, below.child())?;
                let [one] = given.as_slice() else {
                    return self.refuse_named(module, span, Reason::WrongArgumentCount, named);
                };
                Ok(Some(Held::Value(self.unary_node(
                    module,
                    span,
                    UnaryOp::PersonOf,
                    one,
                    Shape::Plain,
                )?)))
            }
            "created_at" | "updated_at" => {
                let given = self.lower_values(module, arguments, env, below.child())?;
                let [one] = given.as_slice() else {
                    return self.refuse_named(module, span, Reason::WrongArgumentCount, named);
                };
                let which = if named == "created_at" {
                    Stamp::Created
                } else {
                    Stamp::Updated
                };
                let made = Ir::Stamp {
                    of: Box::new(one.expr.clone()),
                    which,
                };
                Ok(Some(Held::Value(self.node(
                    module,
                    span,
                    made,
                    Shape::Plain,
                    &[one],
                )?)))
            }
            "child_id" => self
                .lower_child_id(module, arguments, span, env, below.child())
                .map(Some),
            "cron_next" => {
                let [timer, after] = arguments else {
                    return self.refuse_named(module, span, Reason::WrongArgumentCount, named);
                };
                let Some(timer) = crate::forms::text_of(timer) else {
                    return self.refuse_named(module, span, Reason::NotLiteral, named);
                };
                let timer = self.name_of(module, timer, span)?;
                let after = self.lower_value(module, after, env, below.child())?;
                let made = Ir::CronNext {
                    timer,
                    after: Box::new(after.expr.clone()),
                };
                Ok(Some(Held::Value(self.node(
                    module,
                    span,
                    made,
                    Shape::Plain,
                    &[&after],
                )?)))
            }
            "format" => self.lower_format(module, arguments, span, env, below.child()).map(Some),
            "digest" => {
                let given = self.lower_values(module, arguments, env, below.child())?;
                let [text] = given.as_slice() else {
                    return self.refuse_named(module, span, Reason::WrongArgumentCount, named);
                };
                let made = Ir::Digest(Box::new(text.expr.clone()));
                Ok(Some(Held::Value(self.node(
                    module,
                    span,
                    made,
                    Shape::Plain,
                    &[text],
                )?)))
            }
            "utc_year" | "utc_month" | "utc_day" | "utc_hour" | "utc_minute" | "utc_second" | "utc_weekday" => {
                let given = self.lower_values(module, arguments, env, below.child())?;
                let [time] = given.as_slice() else {
                    return self.refuse_named(module, span, Reason::WrongArgumentCount, named);
                };
                let part = match named {
                    "utc_year" => CalendarPart::Year,
                    "utc_month" => CalendarPart::Month,
                    "utc_day" => CalendarPart::Day,
                    "utc_hour" => CalendarPart::Hour,
                    "utc_minute" => CalendarPart::Minute,
                    "utc_second" => CalendarPart::Second,
                    _ => CalendarPart::Weekday,
                };
                let made = Ir::Calendar {
                    part,
                    of: Box::new(time.expr.clone()),
                };
                Ok(Some(Held::Value(self.node(
                    module,
                    span,
                    made,
                    Shape::Plain,
                    &[time],
                )?)))
            }
            "as_text" | "require" | "rule" | "rule_proved" | "step_rule" | "leads_to" | "leads_to_by" => {
                self.refuse_named(module, span, Reason::NotLiteral, named)
            }
            // A make reads it as its whole `id`, before anything lowers that id, so here it stands for no value.
            "minted_id" => self.refuse_named(module, span, Reason::MintedIdOutsideAMake, named),
            _ => Ok(None),
        }
    }

    fn lower_duration(
        &mut self,
        module: usize,
        named: &str,
        arguments: &[&'a Expr<'a>],
        span: Span,
        env: &Env<'a>,
        depth: DepthLeft,
    ) -> Result<Held<'a>, Refusal> {
        let below = depth.deeper().map_err(|reached| self.limit_at(module, span, reached))?;
        let [count] = arguments else {
            return self.refuse_named(module, span, Reason::WrongArgumentCount, named);
        };
        let count = self.lower_value(module, count, env, below.child())?;
        let Shape::Integer(count) = count.shape else {
            return self.refuse_named(module, span, Reason::DurationNotLiteral, named);
        };
        let total = match named {
            "seconds" => count.checked_mul(1000),
            "minutes" => count.checked_mul(60_000),
            "hours" => count.checked_mul(3_600_000),
            "whole_days" => count.checked_mul(86_400_000),
            _ => Some(count),
        };
        let Some(total) = total else {
            return self.refuse(module, span, Reason::IntegerTooLarge);
        };
        let made = Ir::Literal(Value::Milliseconds(Int::from_i128(total)));
        Ok(Held::Value(self.node(module, span, made, Shape::Plain, &[])?))
    }

    fn lower_child_id(
        &mut self,
        module: usize,
        arguments: &[&'a Expr<'a>],
        span: Span,
        env: &Env<'a>,
        depth: DepthLeft,
    ) -> Result<Held<'a>, Refusal> {
        let below = depth.deeper().map_err(|reached| self.limit_at(module, span, reached))?;
        let [parent, part] = arguments else {
            return self.refuse_named(module, span, Reason::WrongArgumentCount, "child_id");
        };
        let parent = self.lower(module, parent, env, below.child())?;
        // A child's parent, said as the move's own record, is that record's id.
        let parent = if matches!(parent, Held::OwnId) {
            self.node(module, span, Ir::This, Shape::Plain, &[])?
        } else {
            self.value(module, span, parent)?
        };
        let part = self.lower_value(module, part, env, below.child())?;
        Ok(Held::Value(self.binary_node(
            module,
            span,
            BinaryOp::ChildId,
            &parent,
            &part,
            Shape::Plain,
        )?))
    }

    fn lower_format(
        &mut self,
        module: usize,
        arguments: &[&'a Expr<'a>],
        span: Span,
        env: &Env<'a>,
        depth: DepthLeft,
    ) -> Result<Held<'a>, Refusal> {
        let below = depth.deeper().map_err(|reached| self.limit_at(module, span, reached))?;
        let [template, values] = arguments else {
            return self.refuse_named(module, span, Reason::WrongArgumentCount, "format");
        };
        let Some(template) = crate::forms::text_of(template) else {
            return self.refuse_named(module, span, Reason::NotLiteral, "format");
        };
        let Some(values) = crate::forms::list_items(values) else {
            return self.refuse_named(module, span, Reason::NotLiteral, "format");
        };
        let mut lowered = Vec::new();
        for value in values {
            // `as_text` only says to Quint that a value stands in text.
            lowered.push(self.lower_value(module, as_text_of(value), env, below.child())?);
        }
        let parts: Vec<&Lowered> = lowered.iter().collect();
        let made = Ir::Format {
            template: template.to_string().into(),
            values: lowered.iter().map(|value| value.expr.clone()).collect(),
        };
        Ok(Held::Value(self.node(
            module,
            span,
            made,
            Shape::Text(String::new()),
            &parts,
        )?))
    }
}

/// What `as_text` holds, or the value itself.
fn as_text_of<'a>(value: &'a Expr<'a>) -> &'a Expr<'a> {
    if let ExprKind::Call { operator, arguments } = &value.kind
        && operator.last().text == "as_text"
        && let [inner] = arguments.as_slice()
    {
        return inner;
    }
    if let ExprKind::MethodCall { receiver, operator, .. } = &value.kind
        && operator.last().text == "as_text"
    {
        return receiver;
    }
    value
}

/// What the items of something are like.
fn item_of(shape: &Shape) -> Shape {
    match shape {
        Shape::Items(item) => (**item).clone(),
        Shape::Plain | Shape::Record(_) | Shape::Table(_) | Shape::Integer(_) | Shape::Text(_) => Shape::Plain,
    }
}

fn binder_name<'a>(binder: &Binder<'a>) -> Option<&'a str> {
    match binder {
        Binder::Hole(_) => None,
        Binder::Named(name) => Some(name.last().text),
    }
}

fn plain_name<'a>(name: temper_quint_parser::Name<'a>) -> QualifiedName<'a> {
    QualifiedName {
        first: name,
        rest: Vec::new(),
    }
}
