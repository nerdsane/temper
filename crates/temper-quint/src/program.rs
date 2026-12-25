use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use temper_ir::limits::DepthLeft;
use temper_quint_parser::{
    ArmPattern, ArmPayload, Binder, Declaration, DeclarationKind, Definition, Expr, ExprKind, Import, Module,
    OperatorDefinition, Pattern, QualifiedName, Selection, Signature, Spec, SumVariant, Type, TypeHead,
};

use crate::forms::{
    annotated, move_value, moves_of, parent_of, record_of, resolve_input, status_timers_of, takes_a_view,
};
use crate::refusal::{Reason, Refusal};

#[derive(Clone, Copy)]
pub struct Source<'a> {
    pub text: &'a str,
    pub spec: &'a Spec<'a>,
    pub is_library: bool,
}

#[derive(Clone, Copy)]
pub enum TypeDeclared<'a> {
    Alias {
        head: &'a TypeHead<'a>,
        aliased: &'a Type<'a>,
    },
    Bare {
        head: &'a TypeHead<'a>,
        target: &'a temper_quint_parser::Name<'a>,
    },
    Sum {
        head: &'a TypeHead<'a>,
        variants: &'a [SumVariant<'a>],
    },
    Abstract,
    /// Synthesized `Do` sum type of a record module's declared moves.
    MoveSum,
    /// Synthesized `View` record type of a record module's entity-group view.
    RecordView,
}

#[derive(Clone, Copy)]
pub struct Constructor<'a> {
    pub type_name: &'a str,
    pub variant: &'a SumVariant<'a>,
}

/// In-memory record declarations synthesized directly from authored forms (`Do`, `View`, `<table>_rows`).
pub struct SynthesizedRecord<'a> {
    pub id_type: String,
    pub status_field: &'a str,
    pub moves: Vec<(String, &'a Type<'a>)>,
    pub has_children: bool,
    pub view: Option<Vec<(usize, &'a str)>>,
}

pub struct Indexed<'a> {
    pub name: &'a str,
    pub text: &'a str,
    pub module: &'a Module<'a>,
    pub is_library: bool,
    pub definitions: BTreeMap<&'a str, &'a OperatorDefinition<'a>>,
    pub variables: BTreeMap<&'a str, &'a Type<'a>>,
    pub constants: BTreeMap<&'a str, &'a Type<'a>>,
    pub types: BTreeMap<&'a str, TypeDeclared<'a>>,
    pub constructors: BTreeMap<&'a str, Constructor<'a>>,
    pub qualifiers: BTreeMap<&'a str, usize>,
    pub everything_of: Vec<usize>,
    pub members: BTreeMap<&'a str, usize>,
    pub table_var: Option<String>,
    pub synthesized: Option<SynthesizedRecord<'a>>,
}

#[derive(Clone, Copy)]
pub enum Found<'a> {
    Definition {
        module: usize,
        definition: &'a OperatorDefinition<'a>,
    },
    Variable {
        module: usize,
        annotation: &'a Type<'a>,
    },
    Table {
        module: usize,
    },
    Constant {
        module: usize,
        annotation: &'a Type<'a>,
    },
    Constructor {
        module: usize,
        constructor: Constructor<'a>,
    },
    MoveConstructor {
        module: usize,
        payload: Option<&'a Type<'a>>,
    },
}

pub struct Program<'a> {
    pub modules: Vec<Indexed<'a>>,
}

fn name_of<'a>(name: &QualifiedName<'a>) -> &'a str {
    name.last().text
}

fn binder_name<'a>(binder: &Binder<'a>) -> Option<&'a str> {
    match binder {
        Binder::Hole(_) => None,
        Binder::Named(name) => Some(name_of(name)),
    }
}

impl<'a> Program<'a> {
    pub fn index(sources: &[Source<'a>], builtin: &dyn Fn(&str) -> bool) -> Result<Self, Refusal> {
        let mut modules: Vec<Indexed<'a>> = Vec::new();
        for source in sources {
            for module in &source.spec.modules {
                let keeps_names = name_of(&module.name) == crate::BUILTIN_MODULE;
                let indexed = if keeps_names {
                    index_module(source, module, &modules, &|_| false)?
                } else {
                    index_module(source, module, &modules, builtin)?
                };
                let name = indexed.name;
                if modules.iter().any(|earlier| earlier.name == name) {
                    return Err(Refusal::at(source.text, module.span, Reason::RepeatedName, name));
                }
                modules.push(indexed);
            }
        }
        Ok(Self { modules })
    }

    pub fn module(&self, index: usize) -> Option<&Indexed<'a>> {
        self.modules.get(index)
    }

    pub fn module_named(&self, name: &str) -> Option<usize> {
        self.modules.iter().position(|module| module.name == name)
    }

    pub fn find_value(&self, from: usize, name: &QualifiedName<'a>) -> Option<Found<'a>> {
        self.find_by(from, name, |index, name| self.own_value(index, name))
    }

    /// What this name, as written in this module, is by `own`, which says what one module itself declares under a name:
    /// a qualified name in the module its qualifier names, a plain one as [`Self::find_plain_by`] finds it.
    fn find_by<T>(&self, from: usize, name: &QualifiedName<'a>, own: impl Fn(usize, &str) -> Option<T>) -> Option<T> {
        let module = self.module(from)?;
        match name.as_plain() {
            Some(plain) => self.find_plain_by(from, plain.text, own),
            None => {
                let behind = *module.qualifiers.get(name.first.text)?;
                own(behind, name_of(name))
            }
        }
    }

    /// What this plain name is in this module by `own`: its own declaration, then the one a member import names, then
    /// the first of the modules it imports everything of.
    fn find_plain_by<T>(&self, from: usize, name: &str, own: impl Fn(usize, &str) -> Option<T>) -> Option<T> {
        if let Some(found) = own(from, name) {
            return Some(found);
        }
        let module = self.module(from)?;
        if let Some(behind) = module.members.get(name) {
            return own(*behind, name);
        }
        module.everything_of.iter().find_map(|behind| own(*behind, name))
    }

    fn own_value(&self, index: usize, name: &str) -> Option<Found<'a>> {
        let module = self.module(index)?;
        if let Some(definition) = module.definitions.get(name) {
            return Some(Found::Definition {
                module: index,
                definition,
            });
        }
        if let Some(annotation) = module.variables.get(name) {
            return Some(Found::Variable {
                module: index,
                annotation,
            });
        }
        if let Some(annotation) = module.constants.get(name) {
            return Some(Found::Constant {
                module: index,
                annotation,
            });
        }
        if let Some(constructor) = module.constructors.get(name) {
            return Some(Found::Constructor {
                module: index,
                constructor: *constructor,
            });
        }
        if module.table_var.as_deref() == Some(name) {
            return Some(Found::Table { module: index });
        }
        let synth = module.synthesized.as_ref()?;
        if synth.moves.is_empty() && name == "NoMoveDeclared" {
            return Some(Found::MoveConstructor {
                module: index,
                payload: None,
            });
        }
        synth
            .moves
            .iter()
            .find(|(label, _)| label == name)
            .map(|(_, payload)| Found::MoveConstructor {
                module: index,
                payload: Some(payload),
            })
    }

    pub fn find_type(&self, from: usize, name: &QualifiedName<'a>) -> Option<(usize, TypeDeclared<'a>)> {
        self.find_by(from, name, |index, name| self.own_type(index, name))
    }

    pub fn find_plain_type(&self, from: usize, name: &str) -> Option<(usize, TypeDeclared<'a>)> {
        self.find_plain_by(from, name, |index, name| self.own_type(index, name))
    }

    pub fn own_type(&self, index: usize, name: &str) -> Option<(usize, TypeDeclared<'a>)> {
        let module = self.module(index)?;
        if let Some(declared) = module.types.get(name) {
            return Some((index, *declared));
        }
        let synth = module.synthesized.as_ref()?;
        match name {
            "Do" => Some((index, TypeDeclared::MoveSum)),
            "View" if synth.view.is_some() => Some((index, TypeDeclared::RecordView)),
            _ => None,
        }
    }

    pub fn is_from_library(&self, index: usize) -> bool {
        self.module(index).is_some_and(|module| module.is_library)
    }

    /// Registers each authored record module's `<table>_rows` table variable name so shape checks
    /// enforce table-read rules before full record synthesis.
    pub fn index_tables(&mut self) {
        for module in &mut self.modules {
            if !module.is_library && record_of(module).is_some() {
                module.table_var = Some(format!("{}_rows", module.name));
            }
        }
    }

    /// Synthesizes `Do`, `View`, and `<table>_rows` metadata directly in memory for every authored
    /// record module, validating move names, move input annotations, status timers, and opening `initial`.
    pub fn synthesize_records(&mut self, builtin: &dyn Fn(&str) -> bool) -> Result<(), Refusal> {
        let mut built: Vec<(usize, SynthesizedRecord<'a>)> = Vec::new();
        for (index, module) in self.modules.iter().enumerate() {
            if module.is_library {
                continue;
            }
            let Some((wire_name, status_field)) = record_of(module) else {
                continue;
            };
            let Some(moves) = moves_of(module) else {
                return Err(Refusal::at(
                    module.text,
                    module.module.span,
                    Reason::NotLiteral,
                    "moves",
                ));
            };
            let Some(timers) = status_timers_of(module) else {
                return Err(Refusal::at(
                    module.text,
                    module.module.span,
                    Reason::NotLiteral,
                    "status_timers",
                ));
            };
            let has_children = !children_of(self, wire_name).is_empty();
            let viewed_indices = viewed(self, index, module, wire_name);
            let mut viewed_records: Vec<(usize, &'a str)> = Vec::with_capacity(viewed_indices.len());
            for other_idx in viewed_indices {
                let Some(other) = self.module(other_idx) else {
                    continue;
                };
                let Some((other_wire, _)) = record_of(other) else {
                    return Err(Refusal::at(
                        other.text,
                        other.module.span,
                        Reason::MissingDeclaration,
                        "record",
                    ));
                };
                viewed_records.push((other_idx, other_wire));
            }
            let id_type = format!("{wire_name}Id");
            let rows_var = format!("{}_rows", module.name);
            if builtin(&rows_var) {
                return Err(Refusal::at(
                    module.text,
                    module.module.span,
                    Reason::RedefinesBuiltin,
                    &rows_var,
                ));
            }
            if is_value_taken(module, &rows_var) {
                return Err(Refusal::at(
                    module.text,
                    module.module.span,
                    Reason::RepeatedName,
                    &rows_var,
                ));
            }
            if module.types.contains_key("Do") {
                return Err(Refusal::at(module.text, module.module.span, Reason::RepeatedName, "Do"));
            }
            let is_library_ctor = |name: &str| {
                self.modules
                    .iter()
                    .any(|m| m.is_library && m.constructors.contains_key(name))
            };
            let mut takes_view = has_children;
            let mut synth_moves: Vec<(String, &'a Type<'a>)> = Vec::with_capacity(moves.len());
            for one in &moves {
                if !one.name.chars().next().is_some_and(char::is_lowercase) {
                    return Err(Refusal::at(module.text, one.span, Reason::MoveNotLowerCase, one.name));
                }
                let apply = format!("{}_apply", one.name);
                let Some(definition) = module.definitions.get(apply.as_str()) else {
                    return Err(Refusal::at(
                        module.text,
                        module.module.span,
                        Reason::MissingDeclaration,
                        &apply,
                    ));
                };
                let Some((parameters, _)) = annotated(definition) else {
                    return Err(Refusal::at(module.text, definition.span, Reason::NotFullyTyped, &apply));
                };
                let Some(input_ty) = parameters.iter().rev().nth(1).copied() else {
                    return Err(Refusal::at(module.text, definition.span, Reason::ApplyNotAMove, &apply));
                };
                resolve_input(self, index, input_ty)?;
                takes_view |= takes_a_view(definition);
                if one.opening && !module.definitions.contains_key("initial") {
                    return Err(Refusal::at(
                        module.text,
                        module.module.span,
                        Reason::MissingDeclaration,
                        "initial",
                    ));
                }
                let label = move_value(one.name);
                if builtin(&label) {
                    return Err(Refusal::at(module.text, one.span, Reason::RedefinesBuiltin, &label));
                }
                if is_value_taken(module, &label)
                    || is_library_ctor(&label)
                    || synth_moves.iter().any(|(existing, _)| existing == &label)
                {
                    return Err(Refusal::at(module.text, one.span, Reason::RepeatedName, &label));
                }
                synth_moves.push((label, input_ty));
            }
            if moves.is_empty() && (is_value_taken(module, "NoMoveDeclared") || is_library_ctor("NoMoveDeclared")) {
                return Err(Refusal::at(
                    module.text,
                    module.module.span,
                    Reason::RepeatedName,
                    "NoMoveDeclared",
                ));
            }
            for timer in &timers {
                let apply = format!("{}_apply", timer.fires);
                if let Some(ty) = module
                    .definitions
                    .get(apply.as_str())
                    .and_then(|definition| annotated(definition))
                    .and_then(|(parameters, _)| parameters.iter().rev().nth(1).copied())
                {
                    resolve_input(self, index, ty)?;
                }
            }
            if takes_view && module.types.contains_key("View") {
                return Err(Refusal::at(
                    module.text,
                    module.module.span,
                    Reason::RepeatedName,
                    "View",
                ));
            }
            let view = takes_view.then_some(viewed_records);
            built.push((
                index,
                SynthesizedRecord {
                    id_type,
                    status_field,
                    moves: synth_moves,
                    has_children,
                    view,
                },
            ));
        }
        for (index, synth) in built {
            if let Some(module) = self.modules.get_mut(index) {
                module.synthesized = Some(synth);
            }
        }
        Ok(())
    }
}

fn index_module<'a>(
    source: &Source<'a>,
    module: &'a Module<'a>,
    earlier: &[Indexed<'a>],
    builtin: &dyn Fn(&str) -> bool,
) -> Result<Indexed<'a>, Refusal> {
    let mut indexed = Indexed {
        name: name_of(&module.name),
        text: source.text,
        module,
        is_library: source.is_library,
        definitions: BTreeMap::new(),
        variables: BTreeMap::new(),
        constants: BTreeMap::new(),
        types: BTreeMap::new(),
        constructors: BTreeMap::new(),
        qualifiers: BTreeMap::new(),
        everything_of: Vec::new(),
        members: BTreeMap::new(),
        table_var: None,
        synthesized: None,
    };
    for declaration in &module.declarations {
        index_declaration(source, declaration, earlier, &mut indexed, builtin)?;
    }
    Ok(indexed)
}

fn index_declaration<'a>(
    source: &Source<'a>,
    declaration: &'a Declaration<'a>,
    earlier: &[Indexed<'a>],
    into: &mut Indexed<'a>,
    builtin: &dyn Fn(&str) -> bool,
) -> Result<(), Refusal> {
    let text = source.text;
    let span = declaration.span;
    let value_name = |into: &Indexed<'a>, name: &str| -> Result<(), Refusal> {
        if builtin(name) {
            return Err(Refusal::at(text, span, Reason::RedefinesBuiltin, name));
        }
        if is_value_taken(into, name) {
            return Err(Refusal::at(text, span, Reason::RepeatedName, name));
        }
        Ok(())
    };
    match &declaration.kind {
        DeclarationKind::Constant { name, annotation } => {
            value_name(into, name_of(name))?;
            into.constants.insert(name_of(name), annotation);
        }
        DeclarationKind::Variable { name, annotation } => {
            value_name(into, name_of(name))?;
            into.variables.insert(name_of(name), annotation);
        }
        DeclarationKind::Assumption { .. } => {}
        DeclarationKind::Definition(Definition::Operator(definition)) => {
            value_name(into, name_of(&definition.name))?;
            check_parameters(text, definition, builtin)?;
            into.definitions.insert(name_of(&definition.name), definition);
        }
        DeclarationKind::Definition(Definition::Destructuring(_)) => {
            return Err(Refusal::plain(text, span, Reason::Destructuring));
        }
        DeclarationKind::AbstractType { name } => {
            into.types.insert(name_of(name), TypeDeclared::Abstract);
        }
        DeclarationKind::TypeAlias { head, aliased } => {
            declare_type(
                text,
                span,
                into,
                name_of(&head.name),
                TypeDeclared::Alias { head, aliased },
            )?;
        }
        DeclarationKind::BareTypeName { head, target } => {
            declare_type(
                text,
                span,
                into,
                name_of(&head.name),
                TypeDeclared::Bare { head, target },
            )?;
        }
        DeclarationKind::SumType { head, variants } => {
            let type_name = name_of(&head.name);
            declare_type(text, span, into, type_name, TypeDeclared::Sum { head, variants })?;
            for variant in variants {
                value_name(into, variant.label.text)?;
                let the_librarys =
                    |module: &Indexed<'a>| module.is_library && module.constructors.contains_key(variant.label.text);
                // These integration constructors were available to user sums in deployed specs.
                if !source.is_library
                    && !matches!(variant.label.text, "Route" | "Secret" | "Destination")
                    && earlier.iter().any(the_librarys)
                {
                    return Err(Refusal::at(text, span, Reason::RepeatedName, variant.label.text));
                }
                into.constructors
                    .insert(variant.label.text, Constructor { type_name, variant });
            }
        }
        DeclarationKind::Import(import) => index_import(text, span, import, earlier, into)?,
        DeclarationKind::Export(_) => return Err(Refusal::plain(text, span, Reason::Export)),
        DeclarationKind::Instance(_) => return Err(Refusal::plain(text, span, Reason::InstanceOfAModule)),
    }
    Ok(())
}

fn declare_type<'a>(
    text: &str,
    span: temper_quint_parser::Span,
    into: &mut Indexed<'a>,
    name: &'a str,
    declared: TypeDeclared<'a>,
) -> Result<(), Refusal> {
    if into.types.insert(name, declared).is_some() {
        return Err(Refusal::at(text, span, Reason::RepeatedName, name));
    }
    Ok(())
}

fn check_parameters(
    text: &str,
    definition: &OperatorDefinition<'_>,
    builtin: &dyn Fn(&str) -> bool,
) -> Result<(), Refusal> {
    for name in parameter_names(definition).into_iter().flatten() {
        if builtin(name) {
            return Err(Refusal::at(text, definition.span, Reason::RedefinesBuiltin, name));
        }
    }
    Ok(())
}

pub fn parameter_names<'a>(definition: &OperatorDefinition<'a>) -> Vec<Option<&'a str>> {
    match &definition.signature {
        Signature::Plain { parameters, .. } => parameters.iter().map(binder_name).collect(),
        Signature::Annotated { parameters, .. } => parameters
            .iter()
            .map(|parameter| binder_name(&parameter.binder))
            .collect(),
    }
}

fn index_import<'a>(
    text: &str,
    span: temper_quint_parser::Span,
    import: &'a Import<'a>,
    earlier: &[Indexed<'a>],
    into: &mut Indexed<'a>,
) -> Result<(), Refusal> {
    let module_name = name_of(&import.module);
    let Some(behind) = earlier.iter().position(|module| module.name == module_name) else {
        let reason = if import.source.is_some() {
            Reason::ImportFromOutsideTheBundle
        } else {
            Reason::UnknownModule
        };
        return Err(Refusal::at(text, span, reason, module_name));
    };
    match &import.selection {
        Selection::Module { alias } => {
            let qualifier = alias.as_ref().map_or(module_name, name_of);
            into.qualifiers.insert(qualifier, behind);
        }
        Selection::Member(member) => {
            into.members.insert(name_of(member), behind);
        }
        Selection::Everything => into.everything_of.push(behind),
    }
    Ok(())
}

pub struct At<'s, 'a> {
    pub expr: &'a Expr<'a>,
    pub binders: &'s [&'a str],
}

pub fn is_bound(binders: &[&str], name: &QualifiedName<'_>) -> bool {
    name.as_plain().is_some_and(|plain| binders.contains(&plain.text))
}

pub fn walk<'a, F>(
    expr: &'a Expr<'a>,
    binders: &mut Vec<&'a str>,
    depth: DepthLeft,
    visit: &mut F,
) -> Result<(), Refusal>
where
    F: FnMut(At<'_, 'a>) -> Result<(), Refusal>,
{
    let below = depth.deeper().map_err(|reached| Refusal {
        location: temper_quint_parser::Location { line: 0, column: 0 },
        reason: Reason::Limit(reached),
        naming: None,
    })?;
    visit(At { expr, binders })?;
    let all = |items: &'a [Expr<'a>], binders: &mut Vec<&'a str>, visit: &mut F| -> Result<(), Refusal> {
        for item in items {
            walk(item, binders, below.child(), visit)?;
        }
        Ok(())
    };
    match &expr.kind {
        ExprKind::Name(_) | ExprKind::Integer(_) | ExprKind::Boolean(_) | ExprKind::Text(_) | ExprKind::Unit => Ok(()),
        ExprKind::Call { arguments, .. }
        | ExprKind::AndBlock(arguments)
        | ExprKind::OrBlock(arguments)
        | ExprKind::All(arguments)
        | ExprKind::Any(arguments)
        | ExprKind::Tuple(arguments)
        | ExprKind::List(arguments) => all(arguments, binders, visit),
        ExprKind::MethodCall {
            receiver, arguments, ..
        } => {
            walk(receiver, binders, below.child(), visit)?;
            all(arguments, binders, visit)
        }
        ExprKind::Field { record: inner, .. }
        | ExprKind::TupleItem { tuple: inner, .. }
        | ExprKind::Negate(inner)
        | ExprKind::Assign { value: inner, .. } => walk(inner, binders, below.child(), visit),
        ExprKind::Index {
            list: left,
            index: right,
        }
        | ExprKind::Binary { left, right, .. } => {
            walk(left, binders, below.child(), visit)?;
            walk(right, binders, below.child(), visit)
        }
        ExprKind::Match { scrutinee, arms } => {
            walk(scrutinee, binders, below.child(), visit)?;
            for arm in arms {
                let bound = match &arm.pattern {
                    ArmPattern::Variant {
                        payload: ArmPayload::Named(name),
                        ..
                    } => Some(name.text),
                    ArmPattern::Wildcard(_) | ArmPattern::Variant { .. } => None,
                };
                with_binders(bound.into_iter().collect(), binders, |binders| {
                    walk(&arm.body, binders, below.child(), visit)
                })?;
            }
            Ok(())
        }
        ExprKind::Record { spread, fields } => {
            if let Some(spread) = spread {
                walk(spread, binders, below.child(), visit)?;
            }
            for field in fields {
                walk(&field.value, binders, below.child(), visit)?;
            }
            Ok(())
        }
        ExprKind::If { branches, otherwise } => {
            for branch in branches {
                walk(&branch.condition, binders, below.child(), visit)?;
                walk(&branch.then, binders, below.child(), visit)?;
            }
            walk(otherwise, binders, below.child(), visit)
        }
        ExprKind::Let { definitions, body } => {
            let mut added = Vec::new();
            for definition in definitions {
                match definition {
                    Definition::Operator(inner) => {
                        let parameters: Vec<&'a str> = parameter_names(inner).into_iter().flatten().collect();
                        if let Some(value) = &inner.body {
                            with_binders(parameters, binders, |binders| {
                                walk(value, binders, below.child(), visit)
                            })?;
                        }
                        binders.push(name_of(&inner.name));
                        added.push(());
                    }
                    Definition::Destructuring(taken_apart) => {
                        walk(&taken_apart.value, binders, below.child(), visit)?;
                        for name in pattern_names(&taken_apart.pattern) {
                            binders.push(name);
                            added.push(());
                        }
                    }
                }
            }
            let done = walk(body, binders, below.child(), visit);
            for () in added {
                binders.pop();
            }
            done
        }
        ExprKind::Lambda { parameters, body } | ExprKind::TupleLambda { parameters, body } => {
            let names = parameters.iter().filter_map(binder_name).collect();
            with_binders(names, binders, |binders| walk(body, binders, below.child(), visit))
        }
    }
}

fn with_binders<'a, T>(added: Vec<&'a str>, binders: &mut Vec<&'a str>, run: impl FnOnce(&mut Vec<&'a str>) -> T) -> T {
    let count = added.len();
    binders.extend(added);
    let result = run(binders);
    binders.truncate(binders.len().saturating_sub(count));
    result
}

pub fn pattern_names<'a>(pattern: &Pattern<'a>) -> Vec<&'a str> {
    match pattern {
        Pattern::Tuple(binders) => binders.iter().filter_map(binder_name).collect(),
        Pattern::Record(names) => names.iter().map(|name| name.text).collect(),
    }
}

fn is_value_taken(module: &Indexed<'_>, name: &str) -> bool {
    module.definitions.contains_key(name)
        || module.variables.contains_key(name)
        || module.constants.contains_key(name)
        || module.constructors.contains_key(name)
}

fn children_of(program: &Program<'_>, wire_name: &str) -> Vec<usize> {
    program
        .modules
        .iter()
        .enumerate()
        .filter(|(_, module)| !module.is_library && parent_of(module) == Some(wire_name))
        .map(|(index, _)| index)
        .collect()
}

fn imports(module: &Indexed<'_>, other: usize) -> bool {
    let all = module.qualifiers.values().chain(module.members.values());
    all.chain(&module.everything_of).any(|index| *index == other)
}

fn records_named<'p>(program: &'p Program<'_>, wire: &'p str) -> impl Iterator<Item = usize> + 'p {
    program
        .modules
        .iter()
        .enumerate()
        .filter(move |(_, other)| !other.is_library && record_of(other).is_some_and(|(named, _)| named == wire))
        .map(|(index, _)| index)
}

fn viewed(program: &Program<'_>, index: usize, module: &Indexed<'_>, wire_name: &str) -> Vec<usize> {
    let mut seen = children_of(program, wire_name);
    if seen.is_empty()
        && let Some(parent) = parent_of(module)
    {
        seen = children_of(program, parent);
        seen.extend(records_named(program, parent));
    }
    seen.retain(|&other| other == index || imports(module, other));
    seen
}
