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
use temper_ir::limits::{Below, Count, DepthLeft, LOWERED_NODES};
use temper_ir::values::{Int, Name, Value};
use temper_quint_parser::{
    ArmPattern, ArmPayload, BinaryOperator, Binder, Definition, Expr, ExprKind, MatchArm, OperatorDefinition,
    QualifiedName, Span,
};

use crate::forms::{texts_of, value_of};
use crate::program::{Found, Program, TypeDeclared, parameter_names};
use crate::refusal::{Reason, Refusal};

pub const AGENT_KINDS: &str = "agent_kinds";

type Ir = temper_ir::kinds::expr::Expr;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shape {
    Plain,
    Record(Name),
    Table(Name),
    Items(Box<Shape>),
    Integer(i128),
    Text(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lowered {
    pub expr: Ir,
    pub shape: Shape,
    pub nodes: u64,
}

#[derive(Clone, Debug)]
pub struct Closure<'a> {
    parameters: Vec<Option<&'a str>>,
    body: &'a Expr<'a>,
    module: usize,
    env: Env<'a>,
}

#[derive(Clone, Debug)]
pub enum Held<'a> {
    Value(Lowered),
    Input,
    Context,
    View { record: Name, module: usize },
    OwnId,
    Function(Closure<'a>),
}

pub type Env<'a> = Vec<(&'a str, Held<'a>)>;

pub type Wires = BTreeMap<String, Name>;

pub struct Lowering<'p, 'a> {
    pub program: &'p Program<'a>,
    pub wires: BTreeMap<usize, Wires>,
    pub wires_read: Cell<BTreeSet<(usize, String)>>,
    pub records: BTreeMap<usize, Name>,
    pub tables: BTreeMap<String, Name>,
    pub row_fields: BTreeMap<Name, Vec<Name>>,
    spent: u64,
    fresh: u64,
    pub tables_read: u64,
    pub used: BTreeSet<(usize, &'a str)>,
    pub own_id_readable: bool,
    /// Whether the moves being read are a child's, which may name their parent by `parent_of(v.id)` (decision 204 (c)).
    pub moves_a_child: bool,
    /// Whether the definitions being read are rules, which may climb from a child's id to its parent's by `parent_of`
    /// as the key of a lookup, which the loader's checks hold them to.
    pub reading_rules: bool,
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
            moves_a_child: false,
            reading_rules: false,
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

    /// The level a caller's `depth.deeper()` went down to, or the refusal at `span` for passing the limit there. Each
    /// recursive function spends its own depth, so it calls `deeper` itself and hands only what that gave.
    pub fn below(&self, module: usize, span: Span, deeper: Result<Below, LimitReached>) -> Result<Below, Refusal> {
        deeper.map_err(|reached| self.limit_at(module, span, reached))
    }

    /// This function once for each item its body lists as written, with that item as its body, as this lowering reads
    /// a list: `[..]`, or a call of `List` that reaches the library's, so no binding around the function, none of its
    /// parameters and no definition of the program names it. Nothing if its body is no such list.
    pub fn each_listed(&self, function: &Closure<'a>) -> Option<Vec<Closure<'a>>> {
        let items = crate::forms::list_items(function.body)?;
        if let ExprKind::Call { operator, .. } = &function.body.kind
            && (function.env.iter().any(|(bound, _)| *bound == operator.last().text)
                || function.parameters.contains(&Some(operator.last().text))
                || self.program.find_value(function.module, operator).is_some())
        {
            return None;
        }
        let each = |body| Closure {
            body,
            ..function.clone()
        };
        Some(items.iter().map(each).collect())
    }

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

    pub fn name_of(&self, module: usize, text: &str, span: Span) -> Result<Name, Refusal> {
        match Name::parse(text) {
            Ok(name) => Ok(name),
            Err(_) => self.refuse_named(module, span, Reason::NotAName, text),
        }
    }

    fn charge(&mut self, module: usize, span: Span, nodes: u64) -> Result<(), Refusal> {
        self.spent = self.spent.saturating_add(nodes);
        match LOWERED_NODES.within(Count(self.spent)) {
            Ok(_) => Ok(()),
            Err(reached) => self.refuse(module, span, reached),
        }
    }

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

    pub fn says_minted_id(
        &mut self,
        module: usize,
        expr: &'a Expr<'a>,
        env: &Env<'a>,
        depth: DepthLeft,
    ) -> Result<bool, Refusal> {
        let below = self.below(module, expr.span, depth.deeper())?;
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

    pub fn lower_value(
        &mut self,
        module: usize,
        expr: &'a Expr<'a>,
        env: &Env<'a>,
        depth: DepthLeft,
    ) -> Result<Lowered, Refusal> {
        let below = self.below(module, expr.span, depth.deeper())?;
        let held = self.lower(module, expr, env, below.child())?;
        self.value(module, expr.span, held)
    }

    pub fn lower(
        &mut self,
        module: usize,
        expr: &'a Expr<'a>,
        env: &Env<'a>,
        depth: DepthLeft,
    ) -> Result<Held<'a>, Refusal> {
        let span = expr.span;
        let below = self.below(module, span, depth.deeper())?;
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
                let items = self.lower_items(module, items, span, env, below.child())?;
                plain(self.many_node(
                    module,
                    span,
                    ManyOp::And,
                    &items.iter().collect::<Vec<_>>(),
                    Shape::Plain,
                )?)
            }
            ExprKind::OrBlock(items) => {
                let items = self.lower_items(module, items, span, env, below.child())?;
                plain(self.many_node(
                    module,
                    span,
                    ManyOp::Or,
                    &items.iter().collect::<Vec<_>>(),
                    Shape::Plain,
                )?)
            }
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
            ExprKind::List(items) => {
                let items = self.lower_items(module, items, span, env, below.child())?;
                let shape = Shape::Items(Box::new(shared(items.iter())));
                plain(self.many_node(module, span, ManyOp::MakeList, &items.iter().collect::<Vec<_>>(), shape)?)
            }
            ExprKind::If { branches, otherwise } => {
                let mut result = self.lower_value(module, otherwise, env, below.child())?;
                for branch in branches.iter().rev() {
                    let condition = self.lower_value(module, &branch.condition, env, below.child())?;
                    let then = self.lower_value(module, &branch.then, env, below.child())?;
                    let shape = joined(&then.shape, &result.shape);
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

    fn bind_let(
        &mut self,
        module: usize,
        definition: &'a Definition<'a>,
        env: &mut Env<'a>,
        span: Span,
        depth: DepthLeft,
    ) -> Result<(), Refusal> {
        let below = self.below(module, span, depth.deeper())?;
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
        let below = self.below(module, span, depth.deeper())?;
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
            Some(Found::MoveConstructor {
                module: behind,
                payload,
            }) => {
                if payload.is_some() {
                    return self.refuse_named(module, span, Reason::FunctionNotLiteral, named);
                }
                let variant = self.wire(behind, named, span)?;
                let made = Ir::Variant {
                    name: variant,
                    payload: None,
                };
                Ok(Held::Value(self.node(module, span, made, Shape::Plain, &[])?))
            }
            Some(Found::Variable { .. } | Found::Table { .. }) => {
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

    pub fn child_of_view(&self, _owner: usize, label: &str, span: Span) -> Result<Name, Refusal> {
        match self.tables.get(label) {
            Some(child) => Ok(child.clone()),
            None => self.refuse_named(_owner, span, Reason::NextNotAView, label),
        }
    }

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

    /// A block's items, each lowered one level down. Each caller makes its own node of them and says its shape, since
    /// a skin writes the IR's kinds and reads none of them.
    fn lower_items(
        &mut self,
        module: usize,
        items: &'a [Expr<'a>],
        span: Span,
        env: &Env<'a>,
        depth: DepthLeft,
    ) -> Result<Vec<Lowered>, Refusal> {
        let below = self.below(module, span, depth.deeper())?;
        items
            .iter()
            .map(|item| self.lower_value(module, item, env, below.child()))
            .collect()
    }

    fn lower_record(
        &mut self,
        module: usize,
        spread: Option<&'a Expr<'a>>,
        values: Vec<(&'a str, Lowered)>,
        span: Span,
        env: &Env<'a>,
        depth: DepthLeft,
    ) -> Result<Lowered, Refusal> {
        let below = self.below(module, span, depth.deeper())?;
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
        let below = self.below(module, span, depth.deeper())?;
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
        if let Some(arm) = arms.iter().find(|arm| matches!(arm.pattern, ArmPattern::Wildcard(_))) {
            let body = self.lower_value(module, &arm.body, env, below.child())?;
            let Some((behind, variants)) = owner else {
                return Ok(body);
            };
            for variant in variants.iter().filter(|variant| !named.contains(&variant.label.text)) {
                made.push(IrArm {
                    variant: self.wire(behind, variant.label.text, variant.label.span)?,
                    bound: None,
                    body: body.expr.clone(),
                });
                lowered_arms.push(body.clone());
            }
        }
        let shape = shared(lowered_arms.iter());
        let mut parts: Vec<&Lowered> = lowered_arms.iter().collect();
        parts.push(&on);
        let expr = Ir::Match {
            on: Box::new(on.expr.clone()),
            arms: made,
        };
        self.node(module, span, expr, shape, &parts)
    }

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
        let below = self.below(function.module, span, depth.deeper())?;
        let mut inner = function.env.clone();
        for (parameter, argument) in function.parameters.iter().zip(arguments) {
            if let Some(name) = parameter {
                inner.push((name, argument));
            }
        }
        self.lower(function.module, function.body, &inner, below.child())
    }

    fn bind_function(
        &mut self,
        module: usize,
        function: &Closure<'a>,
        shapes: &[Shape],
        span: Span,
        depth: DepthLeft,
    ) -> Result<(Vec<Name>, Lowered), Refusal> {
        let below = self.below(module, span, depth.deeper())?;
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
        let below = self.below(module, argument.span, depth.deeper())?;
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
        let below = self.below(module, span, depth.deeper())?;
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
            Some(Found::Constructor { module: behind, .. } | Found::MoveConstructor { module: behind, .. }) => {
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
            Some(Found::Variable { .. } | Found::Table { .. } | Found::Constant { .. }) => {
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
        self.lower_each(module, arguments, env, depth, Self::lower)
    }

    fn lower_values(
        &mut self,
        module: usize,
        arguments: &[&'a Expr<'a>],
        env: &Env<'a>,
        depth: DepthLeft,
    ) -> Result<Vec<Lowered>, Refusal> {
        self.lower_each(module, arguments, env, depth, Self::lower_value)
    }

    fn lower_each<T>(
        &mut self,
        module: usize,
        arguments: &[&'a Expr<'a>],
        env: &Env<'a>,
        depth: DepthLeft,
        lower: fn(&mut Self, usize, &'a Expr<'a>, &Env<'a>, DepthLeft) -> Result<T, Refusal>,
    ) -> Result<Vec<T>, Refusal> {
        let below = self.below(module, Span { start: 0, end: 0 }, depth.deeper())?;
        arguments
            .iter()
            .map(|argument| lower(self, module, argument, env, below.child()))
            .collect()
    }

    fn lower_builtin(
        &mut self,
        module: usize,
        named: &'a str,
        arguments: &[&'a Expr<'a>],
        span: Span,
        env: &Env<'a>,
        depth: DepthLeft,
    ) -> Result<Lowered, Refusal> {
        let below = self.below(module, span, depth.deeper())?;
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
                // The total is the start only before the first item, so it is no literal.
                let shapes = [unliteral(&start.shape), item_of(&over.shape)];
                let (binders, body) = self.bind_function(module, &function, &shapes, span, below.child())?;
                let [total, bound] = binders.as_slice() else {
                    return self.refuse_named(module, span, Reason::WrongArgumentCount, named);
                };
                let shape = unliteral(&start.shape);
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
        let below = self.below(module, span, depth.deeper())?;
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
        let below = self.below(module, span, depth.deeper())?;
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
                let shape = shared(given.iter().copied());
                self.many_node(module, span, ManyOp::MakeSet, given, Shape::Items(Box::new(shape)))
            }
            ("List", _) => {
                let shape = shared(given.iter().copied());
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
                let shape = if named == "append" {
                    joined(&one.shape, &Shape::Items(Box::new(two.shape.clone())))
                } else if matches!(named, "concat" | "union") {
                    joined(&one.shape, &two.shape)
                } else {
                    Shape::Plain
                };
                self.binary_node(module, span, op, one, two, shape)
            }
            (_, _) => self.refuse_named(module, span, Reason::OperatorNotClosed, named),
        }
    }

    fn lower_map(
        &mut self,
        module: usize,
        arguments: &[&'a Expr<'a>],
        span: Span,
        env: &Env<'a>,
        depth: DepthLeft,
    ) -> Result<Lowered, Refusal> {
        let below = self.below(module, span, depth.deeper())?;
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

    pub fn agent_kind_named(&self, module: usize, kind: &str, span: Span) -> Result<Name, Refusal> {
        let named = self.name_of(module, kind, span)?;
        let declared = self.program.modules.last().and_then(|app| value_of(app, AGENT_KINDS));
        if declared.and_then(texts_of).is_some_and(|kinds| kinds.contains(&kind)) {
            return Ok(named);
        }
        self.refuse_named(module, span, Reason::MissingDeclaration, kind)
    }

    fn lower_primitive(
        &mut self,
        module: usize,
        named: &'a str,
        arguments: &[&'a Expr<'a>],
        span: Span,
        env: &Env<'a>,
        depth: DepthLeft,
    ) -> Result<Option<Held<'a>>, Refusal> {
        let below = self.below(module, span, depth.deeper())?;
        let context_form = match named {
            "is_person" => Some(Ir::CallerIs(CallerKind::Person)),
            "is_agent" => Some(Ir::CallerIs(CallerKind::AgentForPerson)),
            "is_app" => Some(Ir::CallerIs(CallerKind::App)),
            "is_platform" => Some(Ir::CallerIs(CallerKind::Platform)),
            "is_anonymous" => Some(Ir::CallerIs(CallerKind::Anonymous)),
            "acting_for" => Some(Ir::Context(Context::ActingFor)),
            "own_id" => Some(Ir::OwnId),
            "sender" => Some(Ir::Sender),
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
            if named == "own_id" && !self.own_id_readable {
                return self.refuse_named(module, span, Reason::OwnIdRead, named);
            }
            return Ok(Some(Held::Value(self.node(module, span, made, Shape::Plain, &[])?)));
        }
        // The parent's id, as the kernel reads it: the one loader's checks take it only as the key of a lookup of the
        // parent's table or as an intent's target, so no field, answer or comparison reads it (decision 204 (c)). A
        // child's move names its own parent; a rule names the parent of a child's id it holds.
        if named == "parent_of" {
            let [of] = arguments else {
                return self.refuse_named(module, span, Reason::WrongArgumentCount, named);
            };
            return match self.lower(module, of, env, below.child())? {
                Held::OwnId if self.moves_a_child => {
                    let made = Ir::Unary(UnaryOp::ParentOf, Box::new(Ir::OwnId));
                    Ok(Some(Held::Value(self.node(module, span, made, Shape::Plain, &[])?)))
                }
                Held::Value(child) if self.reading_rules => {
                    let made = Ir::Unary(UnaryOp::ParentOf, Box::new(child.expr.clone()));
                    Ok(Some(Held::Value(self.node(
                        module,
                        span,
                        made,
                        Shape::Plain,
                        &[&child],
                    )?)))
                }
                Held::Value(_) | Held::Input | Held::Context | Held::View { .. } | Held::OwnId | Held::Function(_) => {
                    self.refuse_named(module, span, Reason::ParentOfOutsideAChild, named)
                }
            };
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
            "as_text" | "require" | "rule" | "rule_proved" | "step_rule" | "leads_to" | "leads_to_by"
            | "each_leads_to" | "each_leads_to_by" => self.refuse_named(module, span, Reason::NotLiteral, named),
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
        let below = self.below(module, span, depth.deeper())?;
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
        let below = self.below(module, span, depth.deeper())?;
        let [parent, part] = arguments else {
            return self.refuse_named(module, span, Reason::WrongArgumentCount, "child_id");
        };
        let parent = self.lower(module, parent, env, below.child())?;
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
        let below = self.below(module, span, depth.deeper())?;
        let [template, values] = arguments else {
            return self.refuse_named(module, span, Reason::WrongArgumentCount, "format");
        };
        let Some(template) = crate::forms::text_of(template) else {
            return self.refuse_named(module, span, Reason::NotLiteral, "format");
        };
        let Some(values) = crate::forms::list_items(values) else {
            return self.refuse_named(module, span, Reason::NotLiteral, "format");
        };
        let lowered = values
            .iter()
            .map(|value| self.lower_value(module, as_text_of(value), env, below.child()))
            .collect::<Result<Vec<_>, _>>()?;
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

/// What a value that is either of two values is known to be: a literal only when both are that literal, so a value
/// chosen at run time is never read as the literal one of its choices holds.
fn joined(one: &Shape, two: &Shape) -> Shape {
    if one == two { one.clone() } else { unliteral(one) }
}

/// What the items of a list or set, or the arms of a match, are all known to be.
fn shared<'l>(mut values: impl Iterator<Item = &'l Lowered>) -> Shape {
    let Some(first) = values.next() else {
        return Shape::Plain;
    };
    values.fold(first.shape.clone(), |known, value| joined(&known, &value.shape))
}

/// A shape with its literals forgotten: what is known of a value whose literal is not.
fn unliteral(shape: &Shape) -> Shape {
    match shape {
        Shape::Integer(_) | Shape::Text(_) => Shape::Plain,
        Shape::Items(item) => Shape::Items(Box::new(unliteral(item))),
        Shape::Plain | Shape::Record(_) | Shape::Table(_) => shape.clone(),
    }
}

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
