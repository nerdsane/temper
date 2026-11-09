//! What the Quint skin refuses by its form, each with a reason naming it and its line and column (S-IR-02).
//!
//! This reads the authored part of a spec file: everything but the part v2's generator wrote, which the
//! loader compares byte for byte. Every form of the accepted subset is one this lets through and the
//! lowering reads, so any other construct is refused here or there at its first use.

use alloc::vec::Vec;

use temper_ir::limits::{DepthLeft, RECURSION};
use temper_quint_parser::{
    BinaryOperator, Binder, Declaration, DeclarationKind, Definition, ExprKind, OperatorDefinition, Pattern,
    QualifiedName, Qualifier, Selection, Signature, Span,
};

use crate::closed::{WRAPPER_ONLY, is_closed};
use crate::forms::{moves_of, record_of, value_of};
use crate::generate::Marked;
use crate::program::{At, Found, Indexed, Program, is_bound, parameter_names, walk};
use crate::refusal::{Reason, Refusal};

/// Where a library's own types' constructors stand: a spec reads these through operators and builds none.
const OPAQUE_TYPES: [&str; 6] = ["Id", "ForeignId", "User", "Principal", "Cause", "Blob"];
/// The library's generated-part path: the one spelling an import of it may have.
const LIBRARY_PATH: &str = "./temper";
const LIBRARY_MODULE: &str = "temper";

/// Is this declaration inside the module's marked part?
pub fn in_marked_part(declaration: &Declaration<'_>, marked: Option<Marked>) -> bool {
    marked.is_some_and(|marked| marked.start <= declaration.span.start && declaration.span.end <= marked.end)
}

/// Refuses the first form of this module's authored part the accepted subset does not have.
pub fn check_module(program: &Program<'_>, index: usize, marked: Option<Marked>) -> Result<(), Refusal> {
    let Some(module) = program.module(index) else {
        return Ok(());
    };
    let mut imports_library = false;
    for declaration in &module.module.declarations {
        if in_marked_part(declaration, marked) {
            continue;
        }
        if let Some(marked) = marked
            && declaration.span.start < marked.end
            && marked.start < declaration.span.end
        {
            return Err(Refusal::plain(module.text, declaration.span, Reason::MarkerMisplaced));
        }
        imports_library |= check_declaration(program, index, module, declaration)?;
    }
    if !imports_library {
        return Err(Refusal::at(
            module.text,
            module.module.span,
            Reason::MissingDeclaration,
            LIBRARY_MODULE,
        ));
    }
    the_generators_forms_are_literal(module)
}

/// The generator writes a marked part from a module's `record` and `moves`, so what it can't read of them is refused
/// here, as what it is, and not as the part it could not write.
fn the_generators_forms_are_literal(module: &Indexed<'_>) -> Result<(), Refusal> {
    let not_literal = |form: &str, span: Span| Err(Refusal::at(module.text, span, Reason::NotLiteral, form));
    if let Some(record) = value_of(module, "record")
        && record_of(module).is_none()
    {
        return not_literal("record", record.span);
    }
    if let Some(moves) = value_of(module, "moves")
        && record_of(module).is_some()
        && moves_of(module).is_none()
    {
        return not_literal("moves", moves.span);
    }
    Ok(())
}

/// Refuses a form, and says whether this was the import of the library.
fn check_declaration(
    program: &Program<'_>,
    index: usize,
    module: &Indexed<'_>,
    declaration: &Declaration<'_>,
) -> Result<bool, Refusal> {
    let text = module.text;
    let span = declaration.span;
    let refuse = |reason: Reason| Err(Refusal::plain(text, span, reason));
    match &declaration.kind {
        DeclarationKind::Constant { .. } => refuse(Reason::Constant),
        DeclarationKind::Variable { .. } => refuse(Reason::AuthoredVariable),
        DeclarationKind::Assumption { .. } => refuse(Reason::Assumption),
        DeclarationKind::AbstractType { .. } => refuse(Reason::UninterpretedType),
        DeclarationKind::Export(_) => refuse(Reason::Export),
        DeclarationKind::Instance(_) => refuse(Reason::InstanceOfAModule),
        DeclarationKind::TypeAlias { .. } | DeclarationKind::BareTypeName { .. } | DeclarationKind::SumType { .. } => {
            Ok(false)
        }
        DeclarationKind::Definition(Definition::Destructuring(_)) => refuse(Reason::Destructuring),
        DeclarationKind::Definition(Definition::Operator(definition)) => {
            check_definition(program, index, module, definition)?;
            Ok(false)
        }
        DeclarationKind::Import(import) => {
            let imported = import.module.last().text;
            if let Some(source) = &import.source
                && source.text != LIBRARY_PATH
            {
                return refuse(Reason::ImportFromOutsideTheBundle);
            }
            if imported == LIBRARY_MODULE {
                return match (&import.selection, &import.source) {
                    (Selection::Everything, Some(_)) => Ok(true),
                    (Selection::Everything | Selection::Module { .. } | Selection::Member(_), _) => {
                        refuse(Reason::ImportForm)
                    }
                };
            }
            if import.source.is_some() {
                return refuse(Reason::ImportFromOutsideTheBundle);
            }
            match &import.selection {
                Selection::Module { alias: Some(alias) } if alias.last().text == imported => Ok(false),
                Selection::Module { .. } | Selection::Member(_) | Selection::Everything => refuse(Reason::ImportForm),
            }
        }
    }
}

fn check_definition(
    program: &Program<'_>,
    index: usize,
    module: &Indexed<'_>,
    definition: &OperatorDefinition<'_>,
) -> Result<(), Refusal> {
    let text = module.text;
    let name = definition.name.last().text;
    let refuse = |reason: Reason| Err(Refusal::at(text, definition.span, reason, name));
    match name {
        "init" => return refuse(Reason::AuthoredInit),
        "step" => return refuse(Reason::AuthoredStep),
        _ => {}
    }
    match definition.qualifier {
        Qualifier::Action | Qualifier::Run => return refuse(Reason::ActionOutsideTheTemplate),
        Qualifier::Temporal => return refuse(Reason::TemporalOperator),
        Qualifier::Nondet => return refuse(Reason::NondetOutsideTheWrapper),
        Qualifier::Def => return refuse(Reason::NotPure),
        Qualifier::Val => check_rule_form(program, index, definition)?,
        Qualifier::PureVal | Qualifier::PureDef => {}
    }
    match &definition.signature {
        Signature::Annotated { parameters, .. } => {
            let every_named = parameters
                .iter()
                .all(|parameter| matches!(parameter.binder, Binder::Named(_)));
            if !every_named {
                return refuse(Reason::NotFullyTyped);
            }
        }
        Signature::Plain { parameters, annotation } => {
            if !parameters.is_empty() || annotation.is_none() {
                return refuse(Reason::NotFullyTyped);
            }
        }
    }
    let Some(body) = &definition.body else {
        return refuse(Reason::DefinitionWithNoBody);
    };
    let mut binders: Vec<&str> = parameter_names(definition).into_iter().flatten().collect();
    let reads_tables = matches!(definition.qualifier, Qualifier::Val);
    let mut visit = |at: At<'_, '_>| check_node(program, index, module, at, reads_tables);
    walk(body, &mut binders, DepthLeft::of(RECURSION), &mut visit)
        .map_err(|refusal| located(text, definition.span, refusal))
}

/// A walk that ran out of depth knows no place: this is the definition it was in.
fn located(text: &str, span: Span, refusal: Refusal) -> Refusal {
    if refusal.location.line == 0 {
        Refusal::plain(text, span, refusal.reason)
    } else {
        refusal
    }
}

/// A top-level `val` is a rule: this library's forms over the generated tables, and nothing else.
fn check_rule_form(program: &Program<'_>, index: usize, definition: &OperatorDefinition<'_>) -> Result<(), Refusal> {
    let text = program.module(index).map_or("", |module| module.text);
    let is_rule = definition.body.as_ref().is_some_and(|body| {
        matches!(&body.kind, ExprKind::Call { operator, .. }
            if matches!(operator.last().text, "rule" | "rule_proved" | "leads_to" | "leads_to_by" | "policy_rule"))
    });
    if is_rule {
        Ok(())
    } else {
        Err(Refusal::at(
            text,
            definition.span,
            Reason::NotARule,
            definition.name.last().text,
        ))
    }
}

fn check_node(
    program: &Program<'_>,
    index: usize,
    module: &Indexed<'_>,
    at: At<'_, '_>,
    reads_tables: bool,
) -> Result<(), Refusal> {
    let text = module.text;
    let span = at.expr.span;
    let refuse = |reason: Reason| Err(Refusal::plain(text, span, reason));
    match &at.expr.kind {
        ExprKind::Any(_) => refuse(Reason::AnyInsideAnAction),
        ExprKind::All(_) => refuse(Reason::AllOutsideTheWrapper),
        ExprKind::Assign { .. } => refuse(Reason::AuthoredAssignment),
        ExprKind::Tuple(_) | ExprKind::TupleItem { .. } | ExprKind::TupleLambda { .. } | ExprKind::Unit => {
            refuse(Reason::Tuple)
        }
        ExprKind::Binary {
            operator: BinaryOperator::Power,
            ..
        } => refuse(Reason::Power),
        ExprKind::Binary {
            operator: BinaryOperator::LeadsTo,
            ..
        } => refuse(Reason::TemporalOperator),
        ExprKind::Let { definitions, .. } => check_let(text, span, definitions),
        ExprKind::Name(name) => check_name(program, index, module, name, at.binders, span, reads_tables),
        ExprKind::Call { operator, .. } | ExprKind::MethodCall { operator, .. } => {
            check_name(program, index, module, operator, at.binders, span, reads_tables)
        }
        ExprKind::Integer(_)
        | ExprKind::Boolean(_)
        | ExprKind::Text(_)
        | ExprKind::Field { .. }
        | ExprKind::Index { .. }
        | ExprKind::Negate(_)
        | ExprKind::Binary { .. }
        | ExprKind::AndBlock(_)
        | ExprKind::OrBlock(_)
        | ExprKind::Match { .. }
        | ExprKind::Record { .. }
        | ExprKind::List(_)
        | ExprKind::If { .. }
        | ExprKind::Lambda { .. } => Ok(()),
    }
}

fn check_let(text: &str, span: Span, definitions: &[Definition<'_>]) -> Result<(), Refusal> {
    for definition in definitions {
        match definition {
            Definition::Operator(inner) => match inner.qualifier {
                Qualifier::Nondet => return Err(Refusal::plain(text, span, Reason::NondetOutsideTheWrapper)),
                Qualifier::Action | Qualifier::Run => {
                    return Err(Refusal::plain(text, span, Reason::ActionOutsideTheTemplate));
                }
                Qualifier::Temporal => return Err(Refusal::plain(text, span, Reason::TemporalOperator)),
                Qualifier::Val | Qualifier::Def | Qualifier::PureVal | Qualifier::PureDef => {}
            },
            Definition::Destructuring(taken_apart) => {
                let reason = match &taken_apart.pattern {
                    Pattern::Tuple(_) => Reason::Tuple,
                    Pattern::Record(_) => Reason::Destructuring,
                };
                return Err(Refusal::plain(text, span, reason));
            }
        }
    }
    Ok(())
}

fn check_name(
    program: &Program<'_>,
    index: usize,
    module: &Indexed<'_>,
    name: &QualifiedName<'_>,
    binders: &[&str],
    span: Span,
    reads_tables: bool,
) -> Result<(), Refusal> {
    if is_bound(binders, name) {
        return Ok(());
    }
    let text = module.text;
    let named = name.last().text;
    let refuse = |reason: Reason| Err(Refusal::at(text, span, reason, named));
    match program.find_value(index, name) {
        Some(Found::Variable { .. }) => {
            if reads_tables && named.ends_with("_rows") {
                Ok(())
            } else {
                refuse(Reason::ReadsATable)
            }
        }
        Some(Found::Constant { .. }) => refuse(Reason::Constant),
        Some(Found::Constructor {
            module: behind,
            constructor,
        }) => {
            if program.is_from_library(behind) && OPAQUE_TYPES.contains(&constructor.type_name) {
                refuse(Reason::OpaqueConstructor)
            } else {
                Ok(())
            }
        }
        Some(Found::Definition {
            module: behind,
            definition,
        }) => {
            if program.is_from_library(behind) {
                if WRAPPER_ONLY.contains(&named) || named.starts_with("wrapper_") {
                    return refuse(Reason::OperatorNotClosed);
                }
                return Ok(());
            }
            let is_template = matches!(definition.qualifier, Qualifier::Action);
            if is_template || is_a_move_part(program, behind, named) {
                return refuse(Reason::TransitionInsideOneStep);
            }
            Ok(())
        }
        None => check_builtin(program, name, text, span),
    }
}

/// Is this definition one action's guard or apply?
fn is_a_move_part(program: &Program<'_>, behind: usize, named: &str) -> bool {
    let Some(module) = program.module(behind) else {
        return false;
    };
    if record_of(module).is_none() {
        return false;
    }
    let names = crate::forms::moves_of(module).unwrap_or_default();
    names.iter().any(|one| {
        let is_guard = named.strip_suffix("_guard") == Some(one.name);
        is_guard || named.strip_suffix("_apply") == Some(one.name)
    })
}

/// A name no module declares is a builtin or unknown. Past the closed operators, each builtin a spec may
/// reach for has its own reason. An unknown name is the typechecker's to refuse.
fn check_builtin(program: &Program<'_>, name: &QualifiedName<'_>, text: &str, span: Span) -> Result<(), Refusal> {
    let Some(plain) = name.as_plain() else {
        return Ok(());
    };
    let named = plain.text;
    let refuse = |reason: Reason| Err(Refusal::at(text, span, reason, named));
    match named {
        "oneOf" => refuse(Reason::OneOfOutsideTheWrapper),
        "always" | "eventually" | "next" | "orKeep" | "mustChange" | "enabled" | "leadsTo" => {
            refuse(Reason::TemporalOperator)
        }
        "weakFair" | "strongFair" => refuse(Reason::RawFairness),
        "Tup" | "item" | "tuples" => refuse(Reason::Tuple),
        "actionAll" => refuse(Reason::AllOutsideTheWrapper),
        "actionAny" => refuse(Reason::AnyInsideAnAction),
        "assign" => refuse(Reason::AuthoredAssignment),
        _ if is_closed(named) => Ok(()),
        _ if is_a_quint_builtin(program, named) => refuse(Reason::OperatorNotClosed),
        _ => Ok(()),
    }
}

fn is_a_quint_builtin(program: &Program<'_>, named: &str) -> bool {
    crate::builtins::is_builtin_form(named)
        || program
            .modules
            .iter()
            .any(|module| module.name == crate::BUILTIN_MODULE && module.definitions.contains_key(named))
}
