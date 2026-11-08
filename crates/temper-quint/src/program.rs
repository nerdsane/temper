//! One spec's modules and what each declares: the index every later stage reads a name through.
//!
//! A module sees its own names, what it imports and Quint's builtins, as Quint's name resolution has it.
//! A name is looked up here and nowhere else, and text is never split to read one (S-IR-05).

use alloc::collections::BTreeMap;
use alloc::vec::Vec;

use temper_ir::limits::DepthLeft;
use temper_quint_parser::{
    ArmPattern, ArmPayload, Binder, Declaration, DeclarationKind, Definition, Expr, ExprKind, Import, Module,
    OperatorDefinition, Pattern, QualifiedName, Selection, Signature, Spec, SumVariant, Type, TypeHead,
};

use crate::refusal::{Reason, Refusal};

/// A file and its tree.
#[derive(Clone, Copy)]
pub struct Source<'a> {
    pub text: &'a str,
    pub spec: &'a Spec<'a>,
    /// Is this the library the file imports? A skin's refusals are for the authored file alone.
    pub is_library: bool,
}

/// What a `type` declares.
#[derive(Clone, Copy)]
pub enum TypeDeclared<'a> {
    Alias {
        head: &'a TypeHead<'a>,
        aliased: &'a Type<'a>,
    },
    /// `type T = B`, an alias of the name `B`.
    Bare {
        head: &'a TypeHead<'a>,
        target: &'a temper_quint_parser::Name<'a>,
    },
    Sum {
        head: &'a TypeHead<'a>,
        variants: &'a [SumVariant<'a>],
    },
    Abstract,
}

/// One constructor of a sum type.
#[derive(Clone, Copy)]
pub struct Constructor<'a> {
    pub type_name: &'a str,
    pub variant: &'a SumVariant<'a>,
}

/// One module and what it declares, by name.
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
    /// `import m as a`, or `import m` as `m`: the module behind each qualifier.
    pub qualifiers: BTreeMap<&'a str, usize>,
    /// `import m.*`.
    pub everything_of: Vec<usize>,
    /// `import m.x`.
    pub members: BTreeMap<&'a str, usize>,
}

/// What a name in a module is.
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
    Constant {
        module: usize,
        annotation: &'a Type<'a>,
    },
    Constructor {
        module: usize,
        constructor: Constructor<'a>,
    },
}

/// Every module of a spec, the library's first and each after what it imports.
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
    /// Indexes each file's modules in order. Quint keeps its builtins' names, and a module its own names
    /// once each.
    pub fn index(sources: &[Source<'a>], builtin: &dyn Fn(&str) -> bool) -> Result<Self, Refusal> {
        let mut modules: Vec<Indexed<'a>> = Vec::new();
        for source in sources {
            for module in &source.spec.modules {
                // The builtins' own module is what keeps these names.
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

    /// What this name means in this module, if it means anything but a binder or a builtin.
    pub fn find_value(&self, from: usize, name: &QualifiedName<'a>) -> Option<Found<'a>> {
        let module = self.module(from)?;
        match name.as_plain() {
            Some(plain) => self.find_plain_value(from, plain.text),
            None => {
                let behind = *module.qualifiers.get(name.first.text)?;
                self.own_value(behind, name_of(name))
            }
        }
    }

    fn find_plain_value(&self, from: usize, name: &str) -> Option<Found<'a>> {
        if let Some(found) = self.own_value(from, name) {
            return Some(found);
        }
        let module = self.module(from)?;
        if let Some(behind) = module.members.get(name) {
            return self.own_value(*behind, name);
        }
        module
            .everything_of
            .iter()
            .find_map(|behind| self.own_value(*behind, name))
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
        module.constructors.get(name).map(|constructor| Found::Constructor {
            module: index,
            constructor: *constructor,
        })
    }

    /// The type this name means in this module, and the module that declares it.
    pub fn find_type(&self, from: usize, name: &QualifiedName<'a>) -> Option<(usize, TypeDeclared<'a>)> {
        let module = self.module(from)?;
        match name.as_plain() {
            Some(plain) => self.find_plain_type(from, plain.text),
            None => {
                let behind = *module.qualifiers.get(name.first.text)?;
                self.own_type(behind, name_of(name))
            }
        }
    }

    /// The type this plain name means in this module.
    pub fn find_plain_type(&self, from: usize, name: &str) -> Option<(usize, TypeDeclared<'a>)> {
        if let Some(found) = self.own_type(from, name) {
            return Some(found);
        }
        let module = self.module(from)?;
        if let Some(behind) = module.members.get(name) {
            return self.own_type(*behind, name);
        }
        module
            .everything_of
            .iter()
            .find_map(|behind| self.own_type(*behind, name))
    }

    fn own_type(&self, index: usize, name: &str) -> Option<(usize, TypeDeclared<'a>)> {
        let declared = self.module(index)?.types.get(name)?;
        Some((index, *declared))
    }

    /// The modules a module's plain names can reach, itself first: for a generated name's module.
    pub fn is_from_library(&self, index: usize) -> bool {
        self.module(index).is_some_and(|module| module.is_library)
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
    let taken = |into: &Indexed<'a>, name: &str| {
        into.definitions.contains_key(name)
            || into.variables.contains_key(name)
            || into.constants.contains_key(name)
            || into.constructors.contains_key(name)
    };
    let value_name = |into: &Indexed<'a>, name: &str| -> Result<(), Refusal> {
        if builtin(name) {
            return Err(Refusal::at(text, span, Reason::RedefinesBuiltin, name));
        }
        if taken(into, name) {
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
                // The library's constructors are in every module that imports it, and the IR reads what its
                // optional type's two mean (S-IR-06), so an app's own of that name would be keyed on (C-05).
                let the_librarys =
                    |module: &Indexed<'a>| module.is_library && module.constructors.contains_key(variant.label.text);
                if !source.is_library && earlier.iter().any(the_librarys) {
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

/// No parameter takes a builtin's name.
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

/// Each parameter's name, or none for a hole.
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
        // A loader's sources hold the library and this file, and nothing resolves a path to anything else.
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

// ---- walking an expression ----

/// What a visitor is told of a place in an expression: the node, and the binders around it.
pub struct At<'s, 'a> {
    pub expr: &'a Expr<'a>,
    pub binders: &'s [&'a str],
}

/// Is this name one of the binders around it?
pub fn is_bound(binders: &[&str], name: &QualifiedName<'_>) -> bool {
    name.as_plain().is_some_and(|plain| binders.contains(&plain.text))
}

/// Visits an expression and everything inside it, outermost first, with the binders each place sits under.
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

/// The names a destructuring takes.
pub fn pattern_names<'a>(pattern: &Pattern<'a>) -> Vec<&'a str> {
    match pattern {
        Pattern::Tuple(binders) => binders.iter().filter_map(binder_name).collect(),
        Pattern::Record(names) => names.iter().map(|name| name.text).collect(),
    }
}
