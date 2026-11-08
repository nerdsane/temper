//! v2's own typechecker for Quint: each definition's type and what state it reads and updates, as Quint
//! reads them (S-IR-02).
//!
//! `checks/49-quint-skin` holds this to the pinned Quint on every Quint file in the tree and in the corpus:
//! a definition v2 accepts must be one Quint accepts, with the same type and the same state read. Under the
//! shipped library the library's own types are types of their own (`Nominal`), which only refuses more.

use alloc::boxed::Box;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

use temper_ir::errors::LimitReached;
use temper_ir::limits::{Below, DepthLeft, RECURSION};
use temper_quint_parser::{
    ArmPattern, ArmPayload, BinaryOperator, Binder, Definition, Expr, ExprKind, MatchArm, OperatorDefinition, Pattern,
    QualifiedName, Qualifier, Signature, Span, Type, TypeHead, TypeKind,
};

use crate::builtins::is_builtin_form;
use crate::program::{At, Constructor, Found, Program, TypeDeclared, is_bound, parameter_names, walk};
use crate::refusal::{Reason, Refusal};
use crate::types::{Nominal, Row, Tail, Ty, Unifier, generalize, instantiate, show};

/// What a definition is known to be.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Known {
    pub ty: Ty,
    pub reads: BTreeSet<String>,
    pub updates: BTreeSet<String>,
    /// For each parameter, whether what its argument reads reaches what this definition reads, as Quint has it.
    /// `require(c, sentence)` reads what `c` reads, and a `leads_to` reads nothing.
    pub flows: Vec<bool>,
}

/// One definition's verdict.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    Typed(Known),
    Refused(Refusal),
    /// A definition it reads was refused, so it can't be known. This stands where it read that.
    Blocked(Refusal),
}

/// Every definition of every module, in the order they were read.
pub struct Typed<'a> {
    pub definitions: Vec<(usize, &'a str, Verdict)>,
    /// What each library type is to Quint's tools.
    pub plain: BTreeMap<Nominal, Ty>,
}

impl Typed<'_> {
    /// The first refusal in the file, by where it stands, of the modules this says.
    pub fn first_refusal(&self, of: impl Fn(usize) -> bool) -> Option<Refusal> {
        let mut first: Option<Refusal> = None;
        let mut blocked: Option<Refusal> = None;
        for (module, _, verdict) in &self.definitions {
            if !of(*module) {
                continue;
            }
            let (Verdict::Refused(refusal) | Verdict::Blocked(refusal)) = verdict else {
                continue;
            };
            let slot = if matches!(verdict, Verdict::Refused(_)) {
                &mut first
            } else {
                &mut blocked
            };
            let is_earlier = slot.as_ref().is_none_or(|known| {
                (refusal.location.line, refusal.location.column) < (known.location.line, known.location.column)
            });
            if is_earlier {
                *slot = Some(refusal.clone());
            }
        }
        // What is only blocked is blocked by what was refused, unless that is outside these modules.
        first.or(blocked)
    }

    /// One definition's type, in the form Quint's side prints, if it was typed.
    pub fn shown(&self, verdict: &Verdict) -> Option<String> {
        match verdict {
            Verdict::Typed(known) => show(&known.ty, &self.plain, DepthLeft::of(RECURSION)).ok(),
            Verdict::Refused(_) | Verdict::Blocked(_) => None,
        }
    }
}

/// Is this a name Quint keeps, in this program's builtin module or as a form of any arity?
pub fn builtin_names(program: &Program<'_>, builtins: usize) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    if let Some(module) = program.module(builtins) {
        names.extend(module.definitions.keys().map(|name| name.to_string()));
    }
    names
}

/// Reads every definition in `program`, which holds the builtins as its module `builtins`.
pub fn typecheck<'a>(program: &Program<'a>, builtins: usize, nominal: bool) -> Typed<'a> {
    let mut checker = Checker {
        program,
        builtins,
        nominal,
        unifier: Unifier::default(),
        known: BTreeMap::new(),
        aliases: BTreeMap::new(),
        expanding: Vec::new(),
        effects: Effects::default(),
    };
    let order = reading_order(program);
    let mut definitions = Vec::new();
    match order {
        Ok(order) => {
            for (module, name, definition) in order {
                let verdict = checker.check_definition(module, definition);
                checker.known.insert((module, name), verdict.clone());
                definitions.push((module, name, verdict));
            }
        }
        Err(cyclic) => {
            let (module, name, refusal) = *cyclic;
            definitions.push((module, name, Verdict::Refused(refusal)));
        }
    }
    let plain = checker.plain_types();
    Typed { definitions, plain }
}

/// A parameter's binding: at the top level, reading it reads what its argument will.
fn parameter_binding(name: &str, ty: Ty, at: usize, top_level: bool) -> Bound<'_> {
    let mut effects = Effects::default();
    if top_level {
        effects.reads.insert(parameter_mark(at));
    }
    Bound { name, ty, effects }
}

/// Does a definition's body name this, past any binder that hides it?
fn body_names<'a>(definition: &'a OperatorDefinition<'a>, name: &str) -> bool {
    let Some(body) = &definition.body else {
        return true;
    };
    let mut found = false;
    let mut visit = |at: At<'_, 'a>| -> Result<(), Refusal> {
        if let Some(named) = named_in(at.expr)
            && !is_bound(at.binders, named)
            && named.as_plain().is_some_and(|plain| plain.text == name)
        {
            found = true;
        }
        Ok(())
    };
    let walked = walk(body, &mut Vec::new(), DepthLeft::of(RECURSION), &mut visit);
    found || walked.is_err()
}

/// The name an expression reads, if it reads one by name.
fn named_in<'e, 'a>(expr: &'e Expr<'a>) -> Option<&'e QualifiedName<'a>> {
    if let ExprKind::Name(name) = &expr.kind {
        return Some(name);
    }
    if let ExprKind::Call { operator, .. } | ExprKind::MethodCall { operator, .. } = &expr.kind {
        return Some(operator);
    }
    None
}

/// A definition, by its module and name.
type DefinitionAt<'a> = (usize, &'a str, &'a OperatorDefinition<'a>);

/// Each definition after what it reads. A definition that reaches itself is refused, as Quint refuses it.
fn reading_order<'a>(program: &Program<'a>) -> Result<Vec<DefinitionAt<'a>>, Box<(usize, &'a str, Refusal)>> {
    let mut order = Vec::new();
    let mut state: BTreeMap<(usize, &'a str), bool> = BTreeMap::new();
    for (index, module) in program.modules.iter().enumerate() {
        for (name, definition) in &module.definitions {
            if state.contains_key(&(index, *name)) {
                continue;
            }
            // A stack of definitions in progress, each with what it still has to read.
            let mut stack = vec![(index, *name, *definition, reads_of(program, index, definition))];
            state.insert((index, *name), false);
            while let Some(top) = stack.last_mut() {
                let (at, at_name, at_definition) = (top.0, top.1, top.2);
                match top.3.pop() {
                    Some(reads) => match reads {
                        Ok((module_read, name_read, definition_read)) => match state.get(&(module_read, name_read)) {
                            Some(true) => {}
                            Some(false) => {
                                let text = program.module(at).map_or("", |found| found.text);
                                let refusal = Refusal::at(text, at_definition.span, Reason::Cyclic, at_name);
                                return Err(Box::new((at, at_name, refusal)));
                            }
                            None => {
                                state.insert((module_read, name_read), false);
                                let their_reads = reads_of(program, module_read, definition_read);
                                stack.push((module_read, name_read, definition_read, their_reads));
                            }
                        },
                        Err(refusal) => return Err(Box::new((at, at_name, refusal))),
                    },
                    None => {
                        state.insert((at, at_name), true);
                        order.push((at, at_name, at_definition));
                        stack.pop();
                    }
                }
            }
        }
    }
    Ok(order)
}

/// The top-level definitions a definition names.
fn reads_of<'a>(
    program: &Program<'a>,
    module: usize,
    definition: &'a OperatorDefinition<'a>,
) -> Vec<Result<DefinitionAt<'a>, Refusal>> {
    let mut found = Vec::new();
    let Some(body) = &definition.body else {
        return found;
    };
    let mut binders: Vec<&'a str> = parameter_names(definition).into_iter().flatten().collect();
    let mut visit = |at: At<'_, 'a>| -> Result<(), Refusal> {
        if let Some(name) = named_in(at.expr)
            && !is_bound(at.binders, name)
            && let Some(Found::Definition {
                module: behind,
                definition: read,
            }) = program.find_value(module, name)
        {
            found.push(Ok((behind, name.last().text, read)));
        }
        Ok(())
    };
    let walked = walk(body, &mut binders, DepthLeft::of(RECURSION), &mut visit);
    if let Err(refusal) = walked {
        let located = Refusal {
            location: refusal.location,
            reason: refusal.reason,
            naming: refusal.naming,
        };
        found.push(Err(located));
    }
    found
}

/// What an expression reads and updates, a parameter's mark among its reads for what its argument will.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Effects {
    reads: BTreeSet<String>,
    updates: BTreeSet<String>,
}

impl Effects {
    fn add(&mut self, more: Effects) {
        self.reads.extend(more.reads);
        self.updates.extend(more.updates);
    }
}

/// The mark of a parameter among a definition's reads. No name in a file can be this.
fn parameter_mark(at: usize) -> String {
    let mut mark = String::from("#");
    mark.push_str(&at.to_string());
    mark
}

/// A name in scope: its type, and what reading it reads.
#[derive(Clone)]
struct Bound<'a> {
    name: &'a str,
    ty: Ty,
    effects: Effects,
}

impl<'a> Bound<'a> {
    fn plain(name: &'a str, ty: Ty) -> Self {
        Self {
            name,
            ty,
            effects: Effects::default(),
        }
    }
}

/// A module's name for what an expression's binders hold, innermost last.
type Env<'a> = Vec<Bound<'a>>;

struct Checker<'p, 'a> {
    program: &'p Program<'a>,
    builtins: usize,
    nominal: bool,
    unifier: Unifier,
    known: BTreeMap<(usize, &'a str), Verdict>,
    aliases: BTreeMap<(usize, &'a str), Ty>,
    expanding: Vec<(usize, &'a str)>,
    effects: Effects,
}

/// A step's typed refusal, before it knows where it stands.
type Types<T> = Result<T, Refusal>;

impl<'p, 'a> Checker<'p, 'a> {
    fn text_of(&self, module: usize) -> &'a str {
        self.program.module(module).map_or("", |found| found.text)
    }

    fn refuse<T>(&self, module: usize, span: Span, reason: impl Into<Reason>) -> Types<T> {
        Err(Refusal::plain(self.text_of(module), span, reason.into()))
    }

    fn refuse_named<T>(&self, module: usize, span: Span, reason: Reason, named: &str) -> Types<T> {
        Err(Refusal::at(self.text_of(module), span, reason, named))
    }

    fn unify(&mut self, module: usize, span: Span, one: &Ty, two: &Ty, below: &Below) -> Types<()> {
        match self.unifier.unify(one, two, below.child()) {
            Ok(()) => Ok(()),
            Err(clash) => self.refuse(module, span, Reason::from(clash)),
        }
    }

    fn limit_at(&self, module: usize, span: Span, reached: LimitReached) -> Refusal {
        Refusal::plain(self.text_of(module), span, Reason::Limit(reached))
    }

    /// A limit reached where no one expression stands: at the module.
    fn limit_in(&self, module: usize, reached: LimitReached) -> Refusal {
        let span = self
            .program
            .module(module)
            .map_or(Span { start: 0, end: 0 }, |found| found.module.span);
        self.limit_at(module, span, reached)
    }

    /// What each library type is to Quint's tools, read with no type of its own.
    fn plain_types(&mut self) -> BTreeMap<Nominal, Ty> {
        let mut plain = BTreeMap::new();
        let was_nominal = self.nominal;
        self.nominal = false;
        self.aliases.clear();
        let library = self
            .program
            .modules
            .iter()
            .enumerate()
            .filter(|(_, module)| module.is_library)
            .map(|(index, _)| index)
            .collect::<Vec<usize>>();
        for module in library {
            for (name, kind) in Nominal::ALL {
                if let Some(TypeDeclared::Alias { .. } | TypeDeclared::Bare { .. } | TypeDeclared::Sum { .. }) = self
                    .program
                    .module(module)
                    .and_then(|found| found.types.get(name).copied())
                    && let Ok(ty) =
                        self.declared_type(module, name, &[], Span { start: 0, end: 0 }, DepthLeft::of(RECURSION))
                {
                    plain.insert(kind, ty);
                }
            }
        }
        self.nominal = was_nominal;
        self.aliases.clear();
        plain
    }

    // ---- what an annotation says ----

    /// The type a declared name stands for, with these arguments for its parameters.
    fn declared_type(
        &mut self,
        module: usize,
        name: &'a str,
        arguments: &[Ty],
        span: Span,
        depth: DepthLeft,
    ) -> Types<Ty> {
        let below = depth.deeper().map_err(|reached| self.limit_at(module, span, reached))?;
        if arguments.is_empty()
            && let Some(known) = self.aliases.get(&(module, name))
        {
            return Ok(known.clone());
        }
        let Some(declared) = self
            .program
            .module(module)
            .and_then(|found| found.types.get(name).copied())
        else {
            return self.refuse_named(module, span, Reason::UnknownType, name);
        };
        if self.nominal
            && self.program.is_from_library(module)
            && let Some((_, kind)) = Nominal::ALL.iter().find(|(known, _)| *known == name)
        {
            return Ok(Ty::Nominal(*kind, None));
        }
        if self.expanding.contains(&(module, name)) {
            return self.refuse_named(module, span, Reason::Cyclic, name);
        }
        self.expanding.push((module, name));
        let made = self.expand(module, name, declared, arguments, span, below.child());
        self.expanding.pop();
        let made = made?;
        if arguments.is_empty() {
            self.aliases.insert((module, name), made.clone());
        }
        Ok(made)
    }

    fn expand(
        &mut self,
        module: usize,
        name: &'a str,
        declared: TypeDeclared<'a>,
        arguments: &[Ty],
        span: Span,
        depth: DepthLeft,
    ) -> Types<Ty> {
        let below = depth.deeper().map_err(|reached| self.limit_at(module, span, reached))?;
        match declared {
            TypeDeclared::Abstract => Ok(Ty::Constant(name.to_string())),
            TypeDeclared::Alias { head, aliased } => {
                let mut held = self.parameters_of(module, head, arguments, span)?;
                self.annotation(module, aliased, &mut held, below.child())
            }
            TypeDeclared::Bare { head, target } => {
                let held = self.parameters_of(module, head, arguments, span);
                held?;
                let Some((behind, _)) = self.program.find_plain_type(module, target.text) else {
                    return self.refuse_named(module, target.span, Reason::UnknownType, target.text);
                };
                let made = self.declared_type(behind, target.text, &[], target.span, below.child())?;
                if let Ty::Nominal(kind @ (Nominal::Id | Nominal::ForeignId), None) = made {
                    return Ok(Ty::Nominal(kind, Some(name.to_string())));
                }
                Ok(made)
            }
            TypeDeclared::Sum { head, variants } => {
                let mut held = self.parameters_of(module, head, arguments, span)?;
                let mut fields = BTreeMap::new();
                for variant in variants {
                    let payload = match &variant.payload {
                        Some(payload) => self.annotation(module, payload, &mut held, below.child())?,
                        None => Ty::Tuple(Vec::new()),
                    };
                    fields.insert(variant.label.text.to_string(), payload);
                }
                Ok(Ty::Sum(Row::closed(fields)))
            }
        }
    }

    fn parameters_of(
        &self,
        module: usize,
        head: &'a TypeHead<'a>,
        arguments: &[Ty],
        span: Span,
    ) -> Types<BTreeMap<&'a str, Ty>> {
        if head.parameters.len() != arguments.len() {
            return self.refuse(module, span, Reason::WrongArgumentCount);
        }
        Ok(head
            .parameters
            .iter()
            .map(|parameter| parameter.text)
            .zip(arguments.iter().cloned())
            .collect())
    }

    fn annotation(
        &mut self,
        module: usize,
        ty: &'a Type<'a>,
        held: &mut BTreeMap<&'a str, Ty>,
        depth: DepthLeft,
    ) -> Types<Ty> {
        let below = depth
            .deeper()
            .map_err(|reached| self.limit_at(module, ty.span, reached))?;
        Ok(match &ty.kind {
            TypeKind::Int => Ty::Int,
            TypeKind::Str => Ty::Str,
            TypeKind::Bool => Ty::Bool,
            TypeKind::Variable(name) => match held.get(name.text) {
                Some(known) => known.clone(),
                None => {
                    let named = Ty::Named(name.text.to_string());
                    held.insert(name.text, named.clone());
                    named
                }
            },
            TypeKind::Named(name) => self.named_type(module, name, &[], ty.span, below.child())?,
            TypeKind::Set(item) => Ty::Set(Box::new(self.annotation(module, item, held, below.child())?)),
            TypeKind::List(item) => Ty::List(Box::new(self.annotation(module, item, held, below.child())?)),
            TypeKind::Function { argument, result } => Ty::Map(
                Box::new(self.annotation(module, argument, held, below.child())?),
                Box::new(self.annotation(module, result, held, below.child())?),
            ),
            TypeKind::Operator { arguments, result } => {
                let mut made = Vec::new();
                for argument in arguments {
                    made.push(self.annotation(module, argument, held, below.child())?);
                }
                Ty::Oper(made, Box::new(self.annotation(module, result, held, below.child())?))
            }
            TypeKind::Unit => Ty::Tuple(Vec::new()),
            TypeKind::Tuple(items) => {
                let mut made = Vec::new();
                for item in items {
                    made.push(self.annotation(module, item, held, below.child())?);
                }
                Ty::Tuple(made)
            }
            TypeKind::Record(row) => {
                let mut fields = BTreeMap::new();
                for field in &row.fields {
                    let ty = self.annotation(module, &field.field_type, held, below.child())?;
                    fields.insert(field.label.text.to_string(), ty);
                }
                let tail = match &row.rest {
                    Some(rest) => Tail::Named(rest.text.to_string()),
                    None => Tail::Closed,
                };
                Ty::Record(Row { fields, tail })
            }
            TypeKind::Application { constructor, arguments } => {
                let mut made = Vec::new();
                for argument in arguments {
                    made.push(self.annotation(module, argument, held, below.child())?);
                }
                self.named_type(module, constructor, &made, ty.span, below.child())?
            }
        })
    }

    fn named_type(
        &mut self,
        module: usize,
        name: &QualifiedName<'a>,
        arguments: &[Ty],
        span: Span,
        depth: DepthLeft,
    ) -> Types<Ty> {
        let below = depth.deeper().map_err(|reached| self.limit_at(module, span, reached))?;
        let Some((behind, _)) = self.program.find_type(module, name) else {
            return self.refuse_named(module, span, Reason::UnknownType, name.last().text);
        };
        self.declared_type(behind, name.last().text, arguments, span, below.child())
    }

    // ---- one definition ----

    fn check_definition(&mut self, module: usize, definition: &'a OperatorDefinition<'a>) -> Verdict {
        self.effects = Effects::default();
        let span = definition.span;
        // Under the library's own types, the library's bodies stand in for the kernel's: its signatures are what
        // an app meets, and its bodies are held to Quint's reading with no type of its own.
        let checked = if self.nominal && self.program.is_from_library(module) {
            self.signature_type(module, definition, DepthLeft::of(RECURSION))
        } else {
            self.definition_type(module, definition, Vec::new(), DepthLeft::of(RECURSION))
        };
        let ty = match checked {
            Ok(ty) => ty,
            Err(refusal) if refusal.reason == Reason::DependsOnARefusedDefinition => {
                return Verdict::Blocked(refusal);
            }
            Err(refusal) => return Verdict::Refused(refusal),
        };
        let name = definition.name.last().text;
        if let Err(refusal) = self.check_mode(module, definition, span) {
            return Verdict::Refused(refusal);
        }
        let general = self
            .unifier
            .resolve(&ty, DepthLeft::of(RECURSION))
            .and_then(|resolved| generalize(&resolved, DepthLeft::of(RECURSION)));
        let effects = core::mem::take(&mut self.effects);
        let (marks, reads): (BTreeSet<String>, BTreeSet<String>) =
            effects.reads.into_iter().partition(|read| read.starts_with('#'));
        let parameters = parameter_names(definition);
        let in_body_only = self.nominal && self.program.is_from_library(module);
        let flows: Vec<bool> = parameters
            .iter()
            .enumerate()
            .map(|(at, parameter)| {
                if in_body_only {
                    parameter.is_some_and(|name| body_names(definition, name))
                } else {
                    marks.contains(&parameter_mark(at))
                }
            })
            .collect();
        match general {
            Ok(ty) => Verdict::Typed(Known {
                ty,
                reads,
                updates: effects.updates,
                flows,
            }),
            Err(reached) => Verdict::Refused(Refusal::at(self.text_of(module), span, Reason::Limit(reached), name)),
        }
    }

    /// A definition's mode says what state it may touch, and Quint refuses one that touches more.
    fn check_mode(&self, module: usize, definition: &'a OperatorDefinition<'a>, span: Span) -> Types<()> {
        let reads_state = self.effects.reads.iter().any(|read| !read.starts_with('#'));
        let bad = match definition.qualifier {
            Qualifier::PureVal | Qualifier::PureDef => reads_state || !self.effects.updates.is_empty(),
            Qualifier::Val | Qualifier::Def => !self.effects.updates.is_empty(),
            Qualifier::Action | Qualifier::Run | Qualifier::Temporal | Qualifier::Nondet => false,
        };
        if bad {
            return self.refuse_named(module, span, Reason::ModeMismatch, definition.name.last().text);
        }
        Ok(())
    }

    /// What a fully typed definition's signature says, with no look at its body.
    fn signature_type(&mut self, module: usize, definition: &'a OperatorDefinition<'a>, depth: DepthLeft) -> Types<Ty> {
        let below = depth
            .deeper()
            .map_err(|reached| self.limit_at(module, definition.span, reached))?;
        let mut held = BTreeMap::new();
        match &definition.signature {
            Signature::Annotated { parameters, result } => {
                let mut types = Vec::new();
                for parameter in parameters {
                    types.push(self.annotation(module, &parameter.annotation, &mut held, below.child())?);
                }
                let result = self.annotation(module, result, &mut held, below.child())?;
                Ok(if types.is_empty() {
                    result
                } else {
                    Ty::Oper(types, Box::new(result))
                })
            }
            Signature::Plain {
                annotation: Some(annotation),
                ..
            } => self.annotation(module, annotation, &mut held, below.child()),
            Signature::Plain { annotation: None, .. } => self.refuse_named(
                module,
                definition.span,
                Reason::NotFullyTyped,
                definition.name.last().text,
            ),
        }
    }

    /// A definition's type, top-level or inside an expression, with `env` around it. Its body must fit it.
    fn definition_type(
        &mut self,
        module: usize,
        definition: &'a OperatorDefinition<'a>,
        env: Env<'a>,
        depth: DepthLeft,
    ) -> Types<Ty> {
        let below = depth
            .deeper()
            .map_err(|reached| self.limit_at(module, definition.span, reached))?;
        let mut held = BTreeMap::new();
        let top_level = env.is_empty();
        let mut env = env;
        let (parameters, result): (Vec<Ty>, Ty) = match &definition.signature {
            Signature::Annotated { parameters, result } => {
                let mut types = Vec::new();
                for (at, parameter) in parameters.iter().enumerate() {
                    let ty = self.annotation(module, &parameter.annotation, &mut held, below.child())?;
                    if let Binder::Named(name) = &parameter.binder {
                        env.push(parameter_binding(name.last().text, ty.clone(), at, top_level));
                    }
                    types.push(ty);
                }
                (types, self.annotation(module, result, &mut held, below.child())?)
            }
            Signature::Plain { parameters, annotation } => {
                let annotated = match annotation {
                    Some(annotation) => Some(self.annotation(module, annotation, &mut held, below.child())?),
                    None => None,
                };
                let mut types = Vec::new();
                let (given, result) = match (&annotated, parameters.is_empty()) {
                    (Some(Ty::Oper(given, result)), false) => (given.clone(), (**result).clone()),
                    (Some(whole), _) => (Vec::new(), whole.clone()),
                    (None, _) => (Vec::new(), self.unifier.fresh()),
                };
                for (at, parameter) in parameters.iter().enumerate() {
                    let ty = given.get(at).cloned().unwrap_or_else(|| self.unifier.fresh());
                    if let Binder::Named(name) = parameter {
                        env.push(parameter_binding(name.last().text, ty.clone(), at, top_level));
                    }
                    types.push(ty);
                }
                (types, result)
            }
        };
        if let Some(body) = &definition.body {
            let found = self.infer(module, body, &mut env, below.child())?;
            self.unify(module, body.span, &result, &found, &below)?;
        }
        Ok(if parameters.is_empty() {
            result
        } else {
            Ty::Oper(parameters, Box::new(result))
        })
    }

    // ---- expressions ----

    fn infer(&mut self, module: usize, expr: &'a Expr<'a>, env: &mut Env<'a>, depth: DepthLeft) -> Types<Ty> {
        let span = expr.span;
        let below = depth.deeper().map_err(|reached| self.limit_at(module, span, reached))?;
        match &expr.kind {
            ExprKind::Name(name) => self.name_type(module, name, env, span, &below),
            ExprKind::Integer(_) => Ok(Ty::Int),
            ExprKind::Boolean(_) => Ok(Ty::Bool),
            ExprKind::Text(_) => Ok(Ty::Str),
            ExprKind::Call { operator, arguments } => {
                let arguments: Vec<&'a Expr<'a>> = arguments.iter().collect();
                self.infer_call(module, operator, &arguments, span, env, below.child())
            }
            ExprKind::MethodCall {
                receiver,
                operator,
                arguments,
            } => {
                let mut all: Vec<&'a Expr<'a>> = vec![&**receiver];
                all.extend(arguments.iter());
                self.infer_call(module, operator, &all, span, env, below.child())
            }
            ExprKind::Field { record, field } => {
                let of = self.infer(module, record, env, below.child())?;
                self.field_type(module, &of, field.last().text, span, &below)
            }
            ExprKind::TupleItem { tuple, item } => {
                let of = self.infer(module, tuple, env, below.child())?;
                let item = usize::try_from(*item).ok().and_then(|item| item.checked_sub(1));
                match (self.unifier.shallow(&of), item) {
                    (Ty::Tuple(items), Some(at)) => match items.get(at) {
                        Some(found) => Ok(found.clone()),
                        None => self.refuse(module, span, Reason::WrongArgumentCount),
                    },
                    (Ty::Tuple(_) | Ty::Var(_), _) | (_, None) => self.refuse(module, span, Reason::FormNotTyped),
                    (_, Some(_)) => self.refuse(module, span, Reason::Tuple),
                }
            }
            ExprKind::Index { list, index } => {
                let of = self.infer(module, list, env, below.child())?;
                let at = self.infer(module, index, env, below.child())?;
                self.unify(module, index.span, &Ty::Int, &at, &below)?;
                let item = self.unifier.fresh();
                self.unify(module, list.span, &Ty::List(Box::new(item.clone())), &of, &below)?;
                Ok(item)
            }
            ExprKind::Negate(inner) => {
                let of = self.infer(module, inner, env, below.child())?;
                self.unify(module, span, &Ty::Int, &of, &below)?;
                Ok(Ty::Int)
            }
            ExprKind::Assign { variable, value } => {
                let Some(Found::Variable {
                    module: behind,
                    annotation,
                }) = self.program.find_value(module, variable)
                else {
                    return self.refuse_named(module, span, Reason::UnknownName, variable.last().text);
                };
                self.effects.updates.insert(variable.last().text.to_string());
                let declared = self.annotation(behind, annotation, &mut BTreeMap::new(), below.child())?;
                let found = self.infer(module, value, env, below.child())?;
                self.unify(module, value.span, &declared, &found, &below)?;
                Ok(Ty::Bool)
            }
            ExprKind::Binary { operator, left, right } => {
                let (left_type, right_type) = (
                    self.infer(module, left, env, below.child())?,
                    self.infer(module, right, env, below.child())?,
                );
                self.binary(module, *operator, &left_type, &right_type, span, &below)
            }
            ExprKind::AndBlock(items) | ExprKind::OrBlock(items) | ExprKind::All(items) | ExprKind::Any(items) => {
                for item in items {
                    let found = self.infer(module, item, env, below.child())?;
                    self.unify(module, item.span, &Ty::Bool, &found, &below)?;
                }
                Ok(Ty::Bool)
            }
            ExprKind::Match { scrutinee, arms } => self.infer_match(module, scrutinee, arms, span, env, below.child()),
            ExprKind::Unit => Ok(Ty::Tuple(Vec::new())),
            ExprKind::Tuple(items) => {
                let mut made = Vec::new();
                for item in items {
                    made.push(self.infer(module, item, env, below.child())?);
                }
                Ok(Ty::Tuple(made))
            }
            ExprKind::Record { spread, fields } => match spread {
                None => {
                    let mut made = BTreeMap::new();
                    for field in fields {
                        let found = self.infer(module, &field.value, env, below.child())?;
                        made.insert(field.label.text.to_string(), found);
                    }
                    Ok(Ty::Record(Row::closed(made)))
                }
                Some(spread) => {
                    let of = self.infer(module, spread, env, below.child())?;
                    for field in fields {
                        let found = self.infer(module, &field.value, env, below.child())?;
                        let held = self.field_type(module, &of, field.label.text, field.value.span, &below)?;
                        self.unify(module, field.value.span, &held, &found, &below)?;
                    }
                    Ok(of)
                }
            },
            ExprKind::List(items) => {
                let item = self.unifier.fresh();
                for each in items {
                    let found = self.infer(module, each, env, below.child())?;
                    self.unify(module, each.span, &item, &found, &below)?;
                }
                Ok(Ty::List(Box::new(item)))
            }
            ExprKind::If { branches, otherwise } => {
                let result = self.infer(module, otherwise, env, below.child())?;
                for branch in branches {
                    let condition = self.infer(module, &branch.condition, env, below.child())?;
                    self.unify(module, branch.condition.span, &Ty::Bool, &condition, &below)?;
                    let then = self.infer(module, &branch.then, env, below.child())?;
                    self.unify(module, branch.then.span, &result, &then, &below)?;
                }
                Ok(result)
            }
            ExprKind::Let { definitions, body } => {
                let bound = env.len();
                for definition in definitions {
                    self.infer_let(module, definition, env, below.child())?;
                }
                let found = self.infer(module, body, env, below.child());
                env.truncate(bound);
                found
            }
            ExprKind::Lambda { parameters, body } => {
                let bound = env.len();
                let mut types = Vec::new();
                for parameter in parameters {
                    let ty = self.unifier.fresh();
                    if let Binder::Named(name) = parameter {
                        env.push(Bound::plain(name.last().text, ty.clone()));
                    }
                    types.push(ty);
                }
                let found = self.infer(module, body, env, below.child());
                env.truncate(bound);
                Ok(Ty::Oper(types, Box::new(found?)))
            }
            ExprKind::TupleLambda { parameters, body } => {
                let bound = env.len();
                let mut types = Vec::new();
                for parameter in parameters {
                    let ty = self.unifier.fresh();
                    if let Binder::Named(name) = parameter {
                        env.push(Bound::plain(name.last().text, ty.clone()));
                    }
                    types.push(ty);
                }
                let found = self.infer(module, body, env, below.child());
                env.truncate(bound);
                Ok(Ty::Oper(vec![Ty::Tuple(types)], Box::new(found?)))
            }
        }
    }

    fn infer_let(
        &mut self,
        module: usize,
        definition: &'a Definition<'a>,
        env: &mut Env<'a>,
        depth: DepthLeft,
    ) -> Types<()> {
        let below = depth.deeper().map_err(|reached| self.limit_in(module, reached))?;
        // What a definition in front of an expression reads is read where its name is, and not otherwise.
        let outer = core::mem::take(&mut self.effects);
        let done = self.infer_let_binding(module, definition, env, below.child());
        let effects = core::mem::replace(&mut self.effects, outer);
        let bound = done?;
        for (name, ty) in bound {
            env.push(Bound {
                name,
                ty,
                effects: effects.clone(),
            });
        }
        Ok(())
    }

    fn infer_let_binding(
        &mut self,
        module: usize,
        definition: &'a Definition<'a>,
        env: &mut Env<'a>,
        depth: DepthLeft,
    ) -> Types<Vec<(&'a str, Ty)>> {
        let below = depth.deeper().map_err(|reached| self.limit_in(module, reached))?;
        match definition {
            Definition::Operator(inner) => {
                let ty = self.definition_type(module, inner, env.clone(), below.child())?;
                Ok(vec![(inner.name.last().text, ty)])
            }
            Definition::Destructuring(taken_apart) => {
                let of = self.infer(module, &taken_apart.value, env, below.child())?;
                let mut bound = Vec::new();
                match &taken_apart.pattern {
                    Pattern::Tuple(binders) => {
                        let mut types = Vec::new();
                        for binder in binders {
                            let ty = self.unifier.fresh();
                            if let Binder::Named(name) = binder {
                                bound.push((name.last().text, ty.clone()));
                            }
                            types.push(ty);
                        }
                        self.unify(module, taken_apart.span, &Ty::Tuple(types), &of, &below)?;
                    }
                    Pattern::Record(names) => {
                        for name in names {
                            let ty = self.field_type(module, &of, name.text, name.span, &below)?;
                            bound.push((name.text, ty));
                        }
                    }
                }
                Ok(bound)
            }
        }
    }

    fn name_type(
        &mut self,
        module: usize,
        name: &QualifiedName<'a>,
        env: &Env<'a>,
        span: Span,
        below: &Below,
    ) -> Types<Ty> {
        if let Some(plain) = name.as_plain()
            && let Some(bound) = env.iter().rev().find(|bound| bound.name == plain.text)
        {
            let (ty, effects) = (bound.ty.clone(), bound.effects.clone());
            self.effects.add(effects);
            return Ok(ty);
        }
        let found = self.program.find_value(module, name).or_else(|| {
            name.as_plain().and_then(|plain| {
                self.program
                    .module(self.builtins)
                    .and_then(|builtin| builtin.definitions.get(plain.text))
                    .map(|definition| Found::Definition {
                        module: self.builtins,
                        definition,
                    })
            })
        });
        match found {
            None => self.refuse_named(module, span, Reason::UnknownName, name.last().text),
            Some(Found::Variable {
                module: behind,
                annotation,
            }) => {
                self.effects.reads.insert(name.last().text.to_string());
                self.annotation(behind, annotation, &mut BTreeMap::new(), below.child())
            }
            Some(Found::Constant {
                module: behind,
                annotation,
            }) => self.annotation(behind, annotation, &mut BTreeMap::new(), below.child()),
            Some(Found::Constructor {
                module: behind,
                constructor,
            }) => self.constructor_type(behind, constructor, span, below),
            Some(Found::Definition {
                module: behind,
                definition,
            }) => self.definition_use(module, behind, definition, name.last().text, span, below),
        }
    }

    /// A definition read elsewhere: its scheme, made fresh, and the state it reads.
    fn definition_use(
        &mut self,
        module: usize,
        behind: usize,
        definition: &'a OperatorDefinition<'a>,
        name: &'a str,
        span: Span,
        below: &Below,
    ) -> Types<Ty> {
        let scheme = if behind == self.builtins {
            self.signature_type(behind, definition, below.child())?
        } else {
            match self.known.get(&(behind, name)) {
                Some(Verdict::Typed(known)) => {
                    let reads: Vec<String> = known.reads.iter().cloned().collect();
                    let updates: Vec<String> = known.updates.iter().cloned().collect();
                    let scheme = known.ty.clone();
                    self.effects.reads.extend(reads);
                    self.effects.updates.extend(updates);
                    scheme
                }
                Some(Verdict::Refused(_) | Verdict::Blocked(_)) | None => {
                    return self.refuse_named(module, span, Reason::DependsOnARefusedDefinition, name);
                }
            }
        };
        match instantiate(&mut self.unifier, &scheme, below.child()) {
            Ok(ty) => Ok(ty),
            Err(reached) => self.refuse(module, span, reached),
        }
    }

    /// A constructor's type: the sum itself with no payload, and otherwise an operator from its payload.
    fn constructor_type(
        &mut self,
        behind: usize,
        constructor: Constructor<'a>,
        span: Span,
        below: &Below,
    ) -> Types<Ty> {
        let Some(TypeDeclared::Sum { head, .. }) = self
            .program
            .module(behind)
            .and_then(|found| found.types.get(constructor.type_name).copied())
        else {
            return self.refuse_named(behind, span, Reason::UnknownType, constructor.type_name);
        };
        let arguments: Vec<Ty> = head
            .parameters
            .iter()
            .map(|parameter| Ty::Named(parameter.text.to_string()))
            .collect();
        let sum = self.declared_type(behind, constructor.type_name, &arguments, span, below.child())?;
        let scheme = match &constructor.variant.payload {
            None => sum,
            Some(payload) => {
                let mut held: BTreeMap<&'a str, Ty> = head
                    .parameters
                    .iter()
                    .map(|parameter| (parameter.text, Ty::Named(parameter.text.to_string())))
                    .collect();
                let payload = self.annotation(behind, payload, &mut held, below.child())?;
                Ty::Oper(vec![payload], Box::new(sum))
            }
        };
        match instantiate(&mut self.unifier, &scheme, below.child()) {
            Ok(ty) => Ok(ty),
            Err(reached) => self.refuse(behind, span, reached),
        }
    }

    fn field_type(&mut self, module: usize, of: &Ty, field: &str, span: Span, below: &Below) -> Types<Ty> {
        let held = self.unifier.fresh();
        let mut fields = BTreeMap::new();
        fields.insert(field.to_string(), held.clone());
        let tail = self.unifier.fresh_tail();
        self.unify(module, span, of, &Ty::Record(Row { fields, tail }), below)?;
        Ok(held)
    }

    /// Which of a top-level definition's parameters reach what it reads, if it is one.
    fn flows_of(&self, module: usize, operator: &QualifiedName<'a>) -> Option<Vec<bool>> {
        let Some(Found::Definition { module: behind, .. }) = self.program.find_value(module, operator) else {
            return None;
        };
        match self.known.get(&(behind, operator.last().text)) {
            Some(Verdict::Typed(known)) => Some(known.flows.clone()),
            Some(Verdict::Refused(_) | Verdict::Blocked(_)) | None => None,
        }
    }

    fn infer_arguments(
        &mut self,
        module: usize,
        arguments: &[&'a Expr<'a>],
        env: &mut Env<'a>,
        depth: DepthLeft,
    ) -> Types<Vec<Ty>> {
        let below = depth.deeper().map_err(|reached| self.limit_in(module, reached))?;
        let mut types = Vec::new();
        for argument in arguments {
            types.push(self.infer(module, argument, env, below.child())?);
        }
        Ok(types)
    }

    fn infer_call(
        &mut self,
        module: usize,
        operator: &QualifiedName<'a>,
        arguments: &[&'a Expr<'a>],
        span: Span,
        env: &mut Env<'a>,
        depth: DepthLeft,
    ) -> Types<Ty> {
        let below = depth.deeper().map_err(|reached| self.limit_at(module, span, reached))?;
        let plain = operator.as_plain().map(|plain| plain.text);
        let is_local = plain.is_some_and(|plain| env.iter().any(|bound| bound.name == plain));
        if let (Some(plain), false) = (plain, is_local)
            && is_builtin_form(plain)
        {
            return self.infer_form(module, plain, arguments, span, env, below.child());
        }
        let callee = self.name_type(module, operator, env, span, &below)?;
        let flows = if is_local {
            None
        } else {
            self.flows_of(module, operator)
        };
        let mut given = Vec::new();
        for (at, argument) in arguments.iter().enumerate() {
            // What an argument reads counts only if the definition reads that parameter.
            let outer = core::mem::take(&mut self.effects);
            let found = self.infer(module, argument, env, below.child());
            let effects = core::mem::replace(&mut self.effects, outer);
            given.push(found?);
            if flows
                .as_ref()
                .is_none_or(|flows| flows.get(at).copied().unwrap_or(true))
            {
                self.effects.add(effects);
            }
        }
        let result = self.unifier.fresh();
        self.unify(
            module,
            span,
            &callee,
            &Ty::Oper(given, Box::new(result.clone())),
            &below,
        )?;
        Ok(result)
    }

    /// The forms of any arity, and those on records and tuples, which Quint's own table leaves out too.
    fn infer_form(
        &mut self,
        module: usize,
        form: &str,
        arguments: &[&'a Expr<'a>],
        span: Span,
        env: &mut Env<'a>,
        depth: DepthLeft,
    ) -> Types<Ty> {
        let below = depth.deeper().map_err(|reached| self.limit_at(module, span, reached))?;
        let given = self.infer_arguments(module, arguments, env, below.child())?;
        match form {
            "Set" | "List" => {
                let item = self.unifier.fresh();
                for ty in &given {
                    self.unify(module, span, &item, ty, &below)?;
                }
                let item = Box::new(item);
                Ok(if form == "Set" { Ty::Set(item) } else { Ty::List(item) })
            }
            "Map" => {
                let (key, value) = (self.unifier.fresh(), self.unifier.fresh());
                for ty in &given {
                    self.unify(module, span, &Ty::Tuple(vec![key.clone(), value.clone()]), ty, &below)?;
                }
                Ok(Ty::Map(Box::new(key), Box::new(value)))
            }
            "and" | "or" | "actionAll" | "actionAny" => {
                for ty in &given {
                    self.unify(module, span, &Ty::Bool, ty, &below)?;
                }
                Ok(Ty::Bool)
            }
            "iff" | "implies" => match given.as_slice() {
                [one, two] => {
                    self.unify(module, span, &Ty::Bool, one, &below)?;
                    self.unify(module, span, &Ty::Bool, two, &below)?;
                    Ok(Ty::Bool)
                }
                _ => self.refuse(module, span, Reason::WrongArgumentCount),
            },
            "ite" => match given.as_slice() {
                [condition, then, otherwise] => {
                    self.unify(module, span, &Ty::Bool, condition, &below)?;
                    self.unify(module, span, then, otherwise, &below)?;
                    Ok(then.clone())
                }
                _ => self.refuse(module, span, Reason::WrongArgumentCount),
            },
            "Tup" => Ok(Ty::Tuple(given)),
            "tuples" => {
                let mut items = Vec::new();
                for ty in &given {
                    let item = self.unifier.fresh();
                    self.unify(module, span, &Ty::Set(Box::new(item.clone())), ty, &below)?;
                    items.push(item);
                }
                Ok(Ty::Set(Box::new(Ty::Tuple(items))))
            }
            "with" | "field" => {
                let Some(ExprKind::Text(label)) = arguments.get(1).map(|argument| &argument.kind) else {
                    return self.refuse(module, span, Reason::FormNotTyped);
                };
                let label = label.text;
                let Some(of) = given.first().cloned() else {
                    return self.refuse(module, span, Reason::FormNotTyped);
                };
                let held = self.field_type(module, &of, label, span, &below)?;
                if form == "field" {
                    return Ok(held);
                }
                match given.as_slice() {
                    [_, _, value] => {
                        self.unify(module, span, &held, value, &below)?;
                        Ok(of)
                    }
                    _ => self.refuse(module, span, Reason::WrongArgumentCount),
                }
            }
            _ => self.refuse_named(module, span, Reason::FormNotTyped, form),
        }
    }

    fn binary(
        &mut self,
        module: usize,
        operator: BinaryOperator,
        left: &Ty,
        right: &Ty,
        span: Span,
        below: &Below,
    ) -> Types<Ty> {
        let both = |checker: &mut Self, ty: &Ty| -> Types<()> {
            checker.unify(module, span, ty, left, below)?;
            checker.unify(module, span, ty, right, below)
        };
        match operator {
            BinaryOperator::Power
            | BinaryOperator::Multiply
            | BinaryOperator::Divide
            | BinaryOperator::Remainder
            | BinaryOperator::Add
            | BinaryOperator::Subtract => {
                both(self, &Ty::Int)?;
                Ok(Ty::Int)
            }
            BinaryOperator::Greater
            | BinaryOperator::Less
            | BinaryOperator::GreaterOrEqual
            | BinaryOperator::LessOrEqual => {
                self.unify(module, span, left, right, below)?;
                let is_a_moment = matches!(
                    self.unifier.shallow(left),
                    Ty::Nominal(Nominal::Time | Nominal::Millis, _)
                );
                if !is_a_moment {
                    self.unify(module, span, &Ty::Int, left, below)?;
                }
                Ok(Ty::Bool)
            }
            BinaryOperator::NotEqual | BinaryOperator::Equal => {
                self.unify(module, span, left, right, below)?;
                Ok(Ty::Bool)
            }
            BinaryOperator::And
            | BinaryOperator::Or
            | BinaryOperator::Iff
            | BinaryOperator::LeadsTo
            | BinaryOperator::Implies => {
                both(self, &Ty::Bool)?;
                Ok(Ty::Bool)
            }
            BinaryOperator::Pair => Ok(Ty::Tuple(vec![left.clone(), right.clone()])),
        }
    }

    fn infer_match(
        &mut self,
        module: usize,
        scrutinee: &'a Expr<'a>,
        arms: &'a [MatchArm<'a>],
        span: Span,
        env: &mut Env<'a>,
        depth: DepthLeft,
    ) -> Types<Ty> {
        let below = depth.deeper().map_err(|reached| self.limit_at(module, span, reached))?;
        let of = self.infer(module, scrutinee, env, below.child())?;
        let result = self.unifier.fresh();
        let mut fields = BTreeMap::new();
        let mut has_wildcard = false;
        for arm in arms {
            let bound = env.len();
            match &arm.pattern {
                ArmPattern::Wildcard(_) => has_wildcard = true,
                ArmPattern::Variant { label, payload } => {
                    let held = self.unifier.fresh();
                    if let ArmPayload::Named(name) = payload {
                        env.push(Bound::plain(name.text, held.clone()));
                    }
                    if matches!(payload, ArmPayload::None) {
                        self.unify(module, label.span, &Ty::Tuple(Vec::new()), &held, &below)?;
                    }
                    if fields.insert(label.text.to_string(), held).is_some() {
                        env.truncate(bound);
                        return self.refuse_named(module, label.span, Reason::LabelsDiffer, label.text);
                    }
                }
            }
            let found = self.infer(module, &arm.body, env, below.child());
            env.truncate(bound);
            let found = found?;
            self.unify(module, arm.body.span, &result, &found, &below)?;
        }
        let tail = if has_wildcard {
            self.unifier.fresh_tail()
        } else {
            Tail::Closed
        };
        self.unify(module, span, &of, &Ty::Sum(Row { fields, tail }), &below)?;
        Ok(result)
    }
}
