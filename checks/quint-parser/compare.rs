//! `checks/49-quint-parser` (S-IR-01): our parser reads what Quint's own parser reads.
//!
//! Every `.qnt` file in the corpus, the hand-written `cases.txt`, mutants of both, the corpus's cut into
//! declarations, and random programs from the grammar, written to be readable more than one way, go through
//! both parsers: `temper_quint_parser::parse` here and Quint's phase 1 in `quint_tree.js`. They must agree to
//! accept or refuse, and on an accept they must build the same tree. Quint's tree is desugared, so this prints
//! ours in its shape, ids aside; nothing here is used by anything but this check.
//!
//! On a mutant or a random program one difference is allowed, and counted: ours may refuse for nesting past
//! its limit, which Quint has none of. A file of the corpus or a case does not get that.
//!
//! No input may panic the parser or run it out of a 2 MiB stack: the same inputs, more mutants, arbitrary
//! bytes and very deep nesting all run on a thread that size. The inputs that would cost the square of their
//! length if a walk over the file or a search of what was read happened for each piece must read in time, and
//! those whose every reading dies at the end must be refused for reading again too much, so that it is that
//! limit that stops them. A panic, a disagreement, such a slow read or another refusal of those exits 1.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};
use std::{env, fs, panic, thread};

use temper_quint_parser::*;

/// The stack `temper_ir::limits::RECURSION` is sized for.
const SMALL_STACK: usize = 2 * 1024 * 1024;
/// This program's own walks follow an `if` chain however long it is.
const BIG_STACK: usize = 1024 * 1024 * 1024;
/// Each of `slow_inputs` is about this long or, where it says so, shorter. Reading any of them takes well under
/// this limit in a debug build, and minutes if the cost of a piece grows with what stands before it.
const SLOW_BYTES: usize = 1024 * 1024;
const SLOW_LIMIT: Duration = Duration::from_secs(20);

// ---- Quint's shape ----

enum J {
    S(String),
    B(bool),
    A(Vec<J>),
    O(Vec<(&'static str, J)>),
}
use J::{A, B, O, S};

fn string(text: &str) -> J {
    S(text.to_string())
}

impl J {
    fn print(&self, out: &mut String) {
        match self {
            S(text) => print_string(text, out),
            B(value) => out.push_str(if *value { "true" } else { "false" }),
            A(items) => {
                out.push('[');
                for (index, item) in items.iter().enumerate() {
                    if index > 0 {
                        out.push(',');
                    }
                    item.print(out);
                }
                out.push(']');
            }
            O(fields) => {
                let mut sorted: Vec<&(&str, J)> = fields.iter().collect();
                sorted.sort_by_key(|(key, _)| *key);
                out.push('{');
                for (index, (key, value)) in sorted.iter().enumerate() {
                    if index > 0 {
                        out.push(',');
                    }
                    print_string(key, out);
                    out.push(':');
                    value.print(out);
                }
                out.push('}');
            }
        }
    }
}

/// As `JSON.stringify` writes a string.
fn print_string(text: &str, out: &mut String) {
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

fn qualified(name: &QualifiedName) -> String {
    let parts: Vec<&str> = name.parts().map(|part| part.text).collect();
    parts.join("::")
}

fn binder_text(binder: &Binder) -> String {
    match binder {
        Binder::Hole(_) => "_".to_string(),
        Binder::Named(name) => qualified(name),
    }
}

fn str_lit(text: &str) -> J {
    O(vec![("kind", string("str")), ("value", string(text))])
}

fn int_lit(value: usize) -> J {
    O(vec![("kind", string("int")), ("value", S(value.to_string()))])
}

fn name_expr(name: &str) -> J {
    O(vec![("kind", string("name")), ("name", string(name))])
}

fn app(opcode: &str, mut args: Vec<J>) -> J {
    if opcode == "q::debug" {
        if args.len() == 1 {
            args.insert(0, str_lit(""));
        } else if args.len() == 2
            && let Some(O(fields)) = args.first()
            && fields
                .iter()
                .any(|(key, value)| *key == "kind" && matches!(value, S(kind) if kind == "str"))
        {
            args[0] = str_lit("");
        }
    }
    O(vec![
        ("kind", string("app")),
        ("opcode", string(opcode)),
        ("args", A(args)),
    ])
}

fn param(name: &str) -> J {
    O(vec![("name", string(name))])
}

fn lambda(params: Vec<J>, qualifier: &str, body: J) -> J {
    O(vec![
        ("kind", string("lambda")),
        ("params", A(params)),
        ("qualifier", string(qualifier)),
        ("expr", body),
    ])
}

fn let_in(definition: J, body: J) -> J {
    O(vec![("kind", string("let")), ("opdef", definition), ("expr", body)])
}

fn plain_def(name: &str, qualifier: &str, body: J) -> J {
    O(vec![
        ("kind", string("def")),
        ("name", string(name)),
        ("qualifier", string(qualifier)),
        ("expr", body),
    ])
}

fn decimal(literal: &IntegerLiteral) -> String {
    let base = match literal.radix {
        Radix::Decimal => 10,
        Radix::Hexadecimal => 16,
    };
    let mut digits: Vec<u32> = vec![0];
    for c in literal.digits() {
        let mut carry = c.to_digit(base).expect("the lexer read a digit");
        for digit in digits.iter_mut() {
            let value = *digit * base + carry;
            *digit = value % 10;
            carry = value / 10;
        }
        while carry > 0 {
            digits.push(carry % 10);
            carry /= 10;
        }
    }
    digits
        .iter()
        .rev()
        .filter_map(|digit| char::from_digit(*digit, 10))
        .collect()
}

fn exprs(items: &[Expr]) -> Vec<J> {
    items.iter().map(expr).collect()
}

fn binary_opcode(operator: BinaryOperator) -> &'static str {
    match operator {
        BinaryOperator::Power => "ipow",
        BinaryOperator::Multiply => "imul",
        BinaryOperator::Divide => "idiv",
        BinaryOperator::Remainder => "imod",
        BinaryOperator::Add => "iadd",
        BinaryOperator::Subtract => "isub",
        BinaryOperator::Greater => "igt",
        BinaryOperator::Less => "ilt",
        BinaryOperator::GreaterOrEqual => "igte",
        BinaryOperator::LessOrEqual => "ilte",
        BinaryOperator::NotEqual => "neq",
        BinaryOperator::Equal => "eq",
        BinaryOperator::And => "and",
        BinaryOperator::Or => "or",
        BinaryOperator::Iff => "iff",
        BinaryOperator::LeadsTo => "leadsTo",
        BinaryOperator::Implies => "implies",
        BinaryOperator::Pair => "Tup",
    }
}

fn expr(expression: &Expr) -> J {
    match &expression.kind {
        ExprKind::Name(name) => name_expr(&qualified(name)),
        ExprKind::Integer(literal) => O(vec![("kind", string("int")), ("value", S(decimal(literal)))]),
        ExprKind::Boolean(value) => O(vec![("kind", string("bool")), ("value", B(*value))]),
        ExprKind::Text(literal) => str_lit(literal.text),
        ExprKind::Call { operator, arguments } => app(&qualified(operator), exprs(arguments)),
        ExprKind::MethodCall {
            receiver,
            operator,
            arguments,
        } => {
            let mut all = vec![expr(receiver)];
            all.extend(exprs(arguments));
            app(&qualified(operator), all)
        }
        ExprKind::Field { record, field } => app("field", vec![expr(record), str_lit(&qualified(field))]),
        ExprKind::TupleItem { tuple, item } => app("item", vec![expr(tuple), int_lit(*item as usize)]),
        ExprKind::Index { list, index } => app("nth", vec![expr(list), expr(index)]),
        ExprKind::Negate(operand) => app("iuminus", vec![expr(operand)]),
        ExprKind::Assign { variable, value } => app("assign", vec![name_expr(&qualified(variable)), expr(value)]),
        ExprKind::Binary { operator, left, right } => app(binary_opcode(*operator), vec![expr(left), expr(right)]),
        ExprKind::AndBlock(items) => app("and", exprs(items)),
        ExprKind::OrBlock(items) => app("or", exprs(items)),
        ExprKind::All(items) => app("actionAll", exprs(items)),
        ExprKind::Any(items) => app("actionAny", exprs(items)),
        ExprKind::Match { scrutinee, arms } => {
            let mut args = vec![expr(scrutinee)];
            for arm in arms {
                let (label, parameter) = match &arm.pattern {
                    ArmPattern::Wildcard(_) => ("_", "_"),
                    ArmPattern::Variant { label, payload } => match payload {
                        ArmPayload::Named(name) => (label.text, name.text),
                        ArmPayload::None | ArmPayload::Hole(_) => (label.text, "_"),
                    },
                };
                args.push(str_lit(label));
                args.push(lambda(vec![param(parameter)], "def", expr(&arm.body)));
            }
            app("matchVariant", args)
        }
        ExprKind::Unit => app("Tup", Vec::new()),
        ExprKind::Tuple(items) => app("Tup", exprs(items)),
        ExprKind::Record { spread, fields } => match spread {
            None => {
                let mut args = Vec::new();
                for field in fields {
                    args.push(str_lit(field.label.text));
                    args.push(expr(&field.value));
                }
                app("Rec", args)
            }
            Some(record) => {
                let mut built = expr(record);
                for field in fields {
                    built = app("with", vec![built, str_lit(field.label.text), expr(&field.value)]);
                }
                built
            }
        },
        ExprKind::List(items) => app("List", exprs(items)),
        ExprKind::If { branches, otherwise } => {
            let mut built = expr(otherwise);
            for branch in branches.iter().rev() {
                built = app("ite", vec![expr(&branch.condition), expr(&branch.then), built]);
            }
            built
        }
        ExprKind::Let { definitions, body } => {
            let mut built = expr(body);
            for definition in definitions.iter().rev() {
                built = match definition {
                    Definition::Operator(operator) => let_in(operator_definition(operator), built),
                    Definition::Destructuring(taken_apart) => {
                        let qualifier = destructuring_qualifier(taken_apart);
                        let mut inner = built;
                        for field in destructured_fields(&taken_apart.pattern, qualifier) {
                            inner = let_in(field, inner);
                        }
                        let_in(plain_def(DESTRUCT_TEMP, qualifier, expr(&taken_apart.value)), inner)
                    }
                };
            }
            built
        }
        ExprKind::Lambda { parameters, body } => {
            let params = parameters.iter().map(|binder| param(&binder_text(binder))).collect();
            lambda(params, "def", expr(body))
        }
        ExprKind::TupleLambda { parameters, body } => {
            let mut built = expr(body);
            for (index, binder) in parameters.iter().enumerate() {
                let item = app("item", vec![name_expr(TUPLED_PARAM), int_lit(index + 1)]);
                built = let_in(plain_def(&binder_text(binder), "pureval", item), built);
            }
            lambda(vec![param(TUPLED_PARAM)], "def", built)
        }
    }
}

const DESTRUCT_TEMP: &str = "quintDestructTemp";
const TUPLED_PARAM: &str = "quintTupledLambdaParam";

fn destructuring_qualifier(taken_apart: &Destructuring) -> &'static str {
    if taken_apart.pure { "pureval" } else { "val" }
}

/// One definition per name the pattern takes, holes left out.
fn destructured_fields(pattern: &Pattern, qualifier: &str) -> Vec<J> {
    match pattern {
        Pattern::Tuple(binders) => binders
            .iter()
            .enumerate()
            .filter(|(_, binder)| !matches!(binder, Binder::Hole(_)))
            .map(|(index, binder)| {
                let item = app("item", vec![name_expr(DESTRUCT_TEMP), int_lit(index + 1)]);
                plain_def(&binder_text(binder), qualifier, item)
            })
            .collect(),
        Pattern::Record(names) => names
            .iter()
            .map(|name| {
                let field = app("field", vec![name_expr(DESTRUCT_TEMP), str_lit(name.text)]);
                plain_def(name.text, qualifier, field)
            })
            .collect(),
    }
}

fn qualifier_text(qualifier: Qualifier) -> &'static str {
    match qualifier {
        Qualifier::Val => "val",
        Qualifier::Def => "def",
        Qualifier::PureVal => "pureval",
        Qualifier::PureDef => "puredef",
        Qualifier::Action => "action",
        Qualifier::Run => "run",
        Qualifier::Temporal => "temporal",
        Qualifier::Nondet => "nondet",
    }
}

fn operator_definition(definition: &OperatorDefinition) -> J {
    let qualifier = qualifier_text(definition.qualifier);
    let body = match &definition.body {
        Some(body) => expr(body),
        None => O(vec![("kind", string("bool")), ("value", B(true))]),
    };
    let (params, annotation): (Vec<J>, Option<J>) = match &definition.signature {
        Signature::Plain { parameters, annotation } => (
            parameters.iter().map(|binder| param(&binder_text(binder))).collect(),
            annotation.as_ref().map(type_of),
        ),
        Signature::Annotated { parameters, result } => {
            let params = parameters
                .iter()
                .map(|parameter| {
                    O(vec![
                        ("name", S(binder_text(&parameter.binder))),
                        ("typeAnnotation", type_of(&parameter.annotation)),
                    ])
                })
                .collect();
            let args = parameters
                .iter()
                .map(|parameter| type_of(&parameter.annotation))
                .collect();
            (params, Some(oper(args, type_of(result))))
        }
    };
    let body = if params.is_empty() {
        body
    } else {
        lambda(params, qualifier, body)
    };
    let mut fields = vec![
        ("kind", string("def")),
        ("name", S(qualified(&definition.name))),
        ("qualifier", string(qualifier)),
        ("expr", body),
    ];
    if let Some(annotation) = annotation {
        fields.push(("typeAnnotation", annotation));
    }
    O(fields)
}

fn oper(args: Vec<J>, res: J) -> J {
    O(vec![("kind", string("oper")), ("args", A(args)), ("res", res)])
}

fn kind_only(kind: &str) -> J {
    O(vec![("kind", string(kind))])
}

fn type_const(name: &str) -> J {
    O(vec![("kind", string("const")), ("name", string(name))])
}

fn field(name: &str, field_type: J) -> J {
    O(vec![("fieldName", string(name)), ("fieldType", field_type)])
}

fn row(fields: Vec<J>, other: J) -> J {
    O(vec![("kind", string("row")), ("fields", A(fields)), ("other", other)])
}

fn type_of(written: &Type) -> J {
    match &written.kind {
        TypeKind::Int => kind_only("int"),
        TypeKind::Str => kind_only("str"),
        TypeKind::Bool => kind_only("bool"),
        TypeKind::Variable(name) => O(vec![("kind", string("var")), ("name", string(name.text))]),
        TypeKind::Named(name) => type_const(&qualified(name)),
        TypeKind::Set(element) => O(vec![("kind", string("set")), ("elem", type_of(element))]),
        TypeKind::List(element) => O(vec![("kind", string("list")), ("elem", type_of(element))]),
        TypeKind::Function { argument, result } => O(vec![
            ("kind", string("fun")),
            ("arg", type_of(argument)),
            ("res", type_of(result)),
        ]),
        TypeKind::Operator { arguments, result } => oper(arguments.iter().map(type_of).collect(), type_of(result)),
        TypeKind::Unit => O(vec![("kind", string("tup")), ("fields", kind_only("empty"))]),
        TypeKind::Tuple(items) => {
            let fields = items
                .iter()
                .enumerate()
                .map(|(index, item)| field(&index.to_string(), type_of(item)))
                .collect();
            O(vec![
                ("kind", string("tup")),
                ("fields", row(fields, kind_only("empty"))),
            ])
        }
        TypeKind::Record(written_row) => {
            let fields: Vec<J> = written_row
                .fields
                .iter()
                .map(|row_field| field(row_field.label.text, type_of(&row_field.field_type)))
                .collect();
            let other = match &written_row.rest {
                Some(name) => O(vec![("kind", string("var")), ("name", string(name.text))]),
                None => kind_only("empty"),
            };
            // `{}` holds no row at all, where `{ | r }` holds one with no fields.
            let empty = fields.is_empty() && written_row.rest.is_none();
            let fields = if empty { kind_only("empty") } else { row(fields, other) };
            O(vec![("kind", string("rec")), ("fields", fields)])
        }
        TypeKind::Application { constructor, arguments } => O(vec![
            ("kind", string("app")),
            ("ctor", type_const(&qualified(constructor))),
            ("args", A(arguments.iter().map(type_of).collect())),
        ]),
    }
}

fn typedef(head: &TypeHead, aliased: J) -> J {
    let mut fields = vec![
        ("kind", string("typedef")),
        ("name", S(qualified(&head.name))),
        ("type", aliased),
    ];
    if !head.parameters.is_empty() {
        fields.push((
            "params",
            A(head.parameters.iter().map(|name| string(name.text)).collect()),
        ));
    }
    O(fields)
}

fn sum_declarations(head: &TypeHead, variants: &[SumVariant], out: &mut Vec<J>) {
    let row_fields = variants
        .iter()
        .map(|variant| {
            let payload = match &variant.payload {
                Some(payload) => type_of(payload),
                None => O(vec![
                    ("kind", string("tup")),
                    ("fields", row(Vec::new(), kind_only("empty"))),
                ]),
            };
            field(variant.label.text, payload)
        })
        .collect();
    out.push(typedef(
        head,
        O(vec![
            ("kind", string("sum")),
            ("fields", row(row_fields, kind_only("empty"))),
        ]),
    ));
    let name = qualified(&head.name);
    let result = || {
        if head.parameters.is_empty() {
            type_const(&name)
        } else {
            let args = head
                .parameters
                .iter()
                .map(|parameter| O(vec![("kind", string("var")), ("name", string(parameter.text))]))
                .collect();
            O(vec![
                ("kind", string("app")),
                ("ctor", type_const(&name)),
                ("args", A(args)),
            ])
        }
    };
    for variant in variants {
        let label = variant.label.text;
        let (qualifier, annotation, body) = match &variant.payload {
            None => (
                "val",
                result(),
                app("variant", vec![str_lit(label), app("Tup", Vec::new())]),
            ),
            Some(payload) => {
                let parameter = format!("__{label}Param");
                let wrapped = app("variant", vec![str_lit(label), name_expr(&parameter)]);
                (
                    "def",
                    oper(vec![type_of(payload)], result()),
                    lambda(vec![param(&parameter)], "def", wrapped),
                )
            }
        };
        out.push(O(vec![
            ("kind", string("def")),
            ("name", string(label)),
            ("qualifier", string(qualifier)),
            ("typeAnnotation", annotation),
            ("expr", body),
        ]));
    }
}

fn selection_fields(selection: &Selection, fields: &mut Vec<(&'static str, J)>) {
    match selection {
        Selection::Module { alias } => {
            if let Some(alias) = alias {
                fields.push(("qualifiedName", S(qualified(alias))));
            }
        }
        Selection::Member(member) => fields.push(("defName", S(qualified(member)))),
        Selection::Everything => fields.push(("defName", string("*"))),
    }
}

fn declaration(written: &DeclarationKind, out: &mut Vec<J>) {
    match written {
        DeclarationKind::Constant { name, annotation } => out.push(O(vec![
            ("kind", string("const")),
            ("name", S(qualified(name))),
            ("typeAnnotation", type_of(annotation)),
        ])),
        DeclarationKind::Variable { name, annotation } => out.push(O(vec![
            ("kind", string("var")),
            ("name", S(qualified(name))),
            ("typeAnnotation", type_of(annotation)),
        ])),
        DeclarationKind::Assumption { name, condition } => out.push(O(vec![
            ("kind", string("assume")),
            ("name", S(binder_text(name))),
            ("assumption", expr(condition)),
        ])),
        DeclarationKind::Definition(Definition::Operator(operator)) => out.push(operator_definition(operator)),
        DeclarationKind::Definition(Definition::Destructuring(taken_apart)) => {
            let qualifier = destructuring_qualifier(taken_apart);
            out.push(plain_def(DESTRUCT_TEMP, qualifier, expr(&taken_apart.value)));
            out.extend(destructured_fields(&taken_apart.pattern, qualifier));
        }
        DeclarationKind::AbstractType { name } => {
            out.push(O(vec![("kind", string("typedef")), ("name", S(qualified(name)))]));
        }
        DeclarationKind::TypeAlias { head, aliased } => out.push(typedef(head, type_of(aliased))),
        DeclarationKind::BareTypeName { head, target } => out.push(O(vec![
            ("kind", string("typedef")),
            ("name", S(qualified(&head.name))),
            ("type", type_const(target.text)),
        ])),
        DeclarationKind::SumType { head, variants } => sum_declarations(head, variants, out),
        DeclarationKind::Import(import) => {
            let mut fields = vec![("kind", string("import")), ("protoName", S(qualified(&import.module)))];
            selection_fields(&import.selection, &mut fields);
            if let Some(source) = &import.source {
                fields.push(("fromSource", string(source.text)));
            }
            out.push(O(fields));
        }
        DeclarationKind::Export(export) => {
            let mut fields = vec![("kind", string("export")), ("protoName", S(qualified(&export.module)))];
            selection_fields(&export.selection, &mut fields);
            out.push(O(fields));
        }
        DeclarationKind::Instance(instance) => {
            let overrides = instance
                .overrides
                .iter()
                .map(|replaced| {
                    A(vec![
                        O(vec![("name", S(qualified(&replaced.name)))]),
                        expr(&replaced.value),
                    ])
                })
                .collect();
            let mut fields = vec![
                ("kind", string("instance")),
                ("protoName", S(qualified(&instance.module))),
                ("overrides", A(overrides)),
                ("identityOverride", B(instance.alias.is_none())),
            ];
            if let Some(alias) = &instance.alias {
                fields.push(("qualifiedName", S(qualified(alias))));
            }
            if let Some(source) = &instance.source {
                fields.push(("fromSource", string(source.text)));
            }
            out.push(O(fields));
        }
    }
}

/// Each line less its first four UTF-16 units and its newline, with newlines between: Quint's `getDocText`.
fn doc_text(docs: &[DocLine]) -> String {
    let lines: Vec<String> = docs
        .iter()
        .map(|line| {
            let units: Vec<u16> = line.text.encode_utf16().collect();
            String::from_utf16_lossy(units.get(4..).unwrap_or_default())
        })
        .collect();
    lines.join("\n")
}

fn tree_in_quints_shape(spec: &Spec) -> String {
    let mut modules = Vec::new();
    for module in &spec.modules {
        let mut declarations = Vec::new();
        for written in &module.declarations {
            declaration(&written.kind, &mut declarations);
            let doc = doc_text(&written.docs);
            if !doc.is_empty()
                && let Some(O(fields)) = declarations.last_mut()
            {
                fields.push(("doc", S(doc)));
            }
        }
        let mut fields = vec![("name", S(qualified(&module.name))), ("declarations", A(declarations))];
        let doc = doc_text(&module.docs);
        if !doc.is_empty() {
            fields.push(("doc", S(doc)));
        }
        modules.push(O(fields));
    }
    let mut out = String::new();
    A(modules).print(&mut out);
    out
}

// ---- running the parser ----

enum Verdict {
    /// The tree in Quint's shape.
    Accept(String),
    Refuse,
    /// Refused only for nesting past its limit.
    TooDeep,
    Panicked,
}

/// One parse, and dropping its tree, on a small stack. A stack overflow takes this program down.
fn parse_small<T: Send>(text: &str, read: impl FnOnce(&Result<Spec, ParseError>) -> T + Send) -> Option<T> {
    thread::scope(|scope| {
        let thread = thread::Builder::new()
            .stack_size(SMALL_STACK)
            .spawn_scoped(scope, move || {
                let parsed = parse(text);
                let read = read(&parsed);
                drop(parsed);
                read
            })
            .expect("a thread");
        thread.join().ok()
    })
}

fn verdict(text: &str) -> Verdict {
    let refused = parse_small(text, |parsed| match parsed {
        Ok(_) => None,
        Err(error) => Some(matches!(error.kind, ParseErrorKind::TooDeep(_))),
    });
    match refused {
        None => Verdict::Panicked,
        Some(Some(true)) => Verdict::TooDeep,
        Some(Some(false)) => Verdict::Refuse,
        // The walk here is not what the small stack is for.
        Some(None) => match parse(text) {
            Ok(spec) => Verdict::Accept(tree_in_quints_shape(&spec)),
            Err(_) => Verdict::Panicked,
        },
    }
}

// ---- inputs ----

fn qnt_files(dir: &Path, found: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries = fs::read_dir(dir).map_err(|error| format!("{}: {error}", dir.display()))?;
    for entry in entries {
        let path = entry.map_err(|error| format!("{}: {error}", dir.display()))?.path();
        if path.is_dir() {
            qnt_files(&path, found)?;
        } else if path.extension().is_some_and(|extension| extension == "qnt") {
            found.push(path);
        }
    }
    Ok(())
}

struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, count: usize) -> usize {
        (self.next() % count.max(1) as u64) as usize
    }

    fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }

    fn pick<'a>(&mut self, from: &[&'a str]) -> &'a str {
        from[self.below(from.len())]
    }
}

const TOKENS: &[&str] = &[
    "module", "const", "var", "assume", "val", "pure", "type", "def", "action", "run", "temporal", "nondet", "int",
    "str", "bool", "all", "any", "if", "else", "and", "or", "iff", "implies", "leadsTo", "match", "Set", "List", "Map",
    "import", "export", "from", "as", "true", "false", "_", "{", "}", "[", "]", "(", ")", ":", "::", ",", ";", "|",
    ".", "...", "->", "=>", "^", "'", "+", "-", "*", "/", "%", ">", "<", ">=", "<=", "!=", "==", "=", "x", "y", "T",
    "A", "_1", "0", "1", "1_0", "0x1f", "\"s\"", "/// d\n", "// c\n", "/* c */", "#", "@", "\u{e9}", "\"",
];

/// Cuts text into words, spaces and single punctuation, which is close enough to mutate.
fn pieces(text: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut at = 0;
    while let Some(first) = text[at..].chars().next() {
        let rest = &text[at..];
        let length = if first.is_alphanumeric() || first == '_' {
            rest.find(|c: char| !c.is_alphanumeric() && c != '_')
                .unwrap_or(rest.len())
        } else if first.is_whitespace() {
            rest.find(|c: char| !c.is_whitespace()).unwrap_or(rest.len())
        } else if first == '"' {
            rest[1..].find('"').map_or(rest.len(), |inside| inside + 2)
        } else {
            first.len_utf8()
        };
        found.push(&rest[..length]);
        at += length;
    }
    found
}

fn mutant(source: &str, random: &mut Random) -> String {
    let mut parts: Vec<&str> = pieces(source);
    for _ in 0..=random.below(2) {
        let at = random.below(parts.len());
        match random.below(4) {
            0 if !parts.is_empty() => {
                parts.remove(at);
            }
            1 => parts.insert(at, TOKENS[random.below(TOKENS.len())]),
            2 if !parts.is_empty() => parts[at] = TOKENS[random.below(TOKENS.len())],
            _ if at + 1 < parts.len() => parts.swap(at, at + 1),
            _ => {}
        }
    }
    parts.concat()
}

// ---- random programs ----

/// A name, now and then a word that only reads as a name for Quint to refuse it.
fn name(random: &mut Random) -> &'static str {
    if random.chance(4) {
        return random.pick(&["and", "or", "iff", "implies", "leadsTo", "match", "import", "export"]);
    }
    random.pick(&["a", "b", "c", "T", "U", "from", "as", "Set", "List", "_x", "m::T"])
}

fn random_type(random: &mut Random, depth: usize) -> String {
    let leaf = |random: &mut Random| random.pick(&["int", "str", "bool", "T", "U", "a", "m::T", "Set"]).to_string();
    if depth == 0 {
        return leaf(random);
    }
    let below = |random: &mut Random| random_type(random, depth - 1);
    match random.below(18) {
        0 => format!("Set[{}]", below(random)),
        1 => format!("List[{}]", below(random)),
        2 | 3 => format!("T[{}]", below(random)),
        4 => format!("T[{}, {}]", below(random), below(random)),
        5 => format!("Set[{}, {}]", below(random), below(random)),
        6 => format!("({}, {})", below(random), below(random)),
        7 => "()".to_string(),
        8 => format!("{{ a: {} }}", below(random)),
        9 => format!("{{ a: {} | r }}", below(random)),
        10 => format!("{} -> {}", below(random), below(random)),
        11 => format!("({}) => {}", below(random), below(random)),
        12 => format!("{} => {}", below(random), below(random)),
        13 if random.chance(20) => format!("T({})", below(random)),
        14 if random.chance(20) => format!("Map[{}, {}]", below(random), below(random)),
        _ => leaf(random),
    }
}

/// A definition, as often as not with no `=` or a type that could end before a bracket.
fn random_definition(random: &mut Random, depth: usize) -> String {
    let qualifier = random.pick(&[
        "val", "val", "val", "val", "def", "pure val", "pure def", "action", "run", "temporal", "nondet",
    ]);
    let value = random_expression(random, depth);
    let end = if random.chance(10) { " ;" } else { "" };
    if qualifier.ends_with("val") && random.chance(10) {
        let pattern = random.pick(&["(a, b)", "(_, b)", "{ a, b }", "{ a }"]);
        return format!("{qualifier} {pattern} = {value}{end}");
    }
    let named = name(random);
    let annotated = random_type(random, depth.min(2));
    let result = random_type(random, depth.min(2));
    let signature = match random.below(10) {
        0 => "(a)".to_string(),
        1 => "(a, b)".to_string(),
        2 => "()".to_string(),
        3 => format!("(a: {annotated}): {result}"),
        4..=6 => format!(": {annotated}"),
        _ => String::new(),
    };
    if random.chance(12) {
        return format!("{qualifier} {named}{signature}{end}");
    }
    format!("{qualifier} {named}{signature} = {value}{end}")
}

/// An expression, leaning on the forms that a definition in front of them makes ambiguous.
fn random_expression(random: &mut Random, depth: usize) -> String {
    if depth == 0 {
        let written = name(random);
        let leaves = [written, written, "1", "true", "\"s\"", "(a)", "[a]", "-a"];
        return random.pick(&leaves).to_string();
    }
    let below = |random: &mut Random| random_expression(random, depth - 1);
    match random.below(40) {
        0..=7 => format!("{} {}", random_definition(random, depth - 1), below(random)),
        8 => format!("{} [{}]", below(random), below(random)),
        9 => format!("{} ({})", name(random), below(random)),
        10 => format!("{} ({}, {})", name(random), below(random), below(random)),
        11 => format!("{}.f ({})", below(random), below(random)),
        12 => format!("{}.f", below(random)),
        13 => format!("{} - {}", below(random), below(random)),
        14 => format!("-{}", below(random)),
        15 => {
            let operator = random.pick(&["and", "or", "iff", "implies", "leadsTo"]);
            format!("{} {operator} {}", below(random), below(random))
        }
        16 => {
            let operator = random.pick(&["and", "or"]);
            format!("{} {operator} {{ {} }}", below(random), below(random))
        }
        17 => {
            let operator = random.pick(&["and", "or", "iff", "implies", "leadsTo"]);
            format!("{} {operator} ({})", below(random), below(random))
        }
        18 => {
            let operator = random.pick(&["+", "*", "^", "==", "<", "->"]);
            format!("{} {operator} {}", below(random), below(random))
        }
        19 => format!("({})", below(random)),
        20 => format!("({}, {})", below(random), below(random)),
        21 => format!("[{}]", below(random)),
        22 => format!("[{}, {}]", below(random), below(random)),
        23 => random.pick(&["()", "[]", "[,]", "f()", "f(,)", "a.f()"]).to_string(),
        24 => format!("f({},)", below(random)),
        25 => format!("{{ {} }}", below(random)),
        26 => format!("{{ a: {} }}", below(random)),
        27 => format!("{{ ...{}, a: {} }}", below(random), below(random)),
        28 => {
            let block = random.pick(&["and", "or", "all", "any"]);
            format!("{block} {{ {}, {} }}", below(random), below(random))
        }
        29 => {
            let block = random.pick(&["and", "or", "all", "any"]);
            format!("{block} {{ {} }}", below(random))
        }
        30 => format!("and({}, {})", below(random), below(random)),
        31 => format!("if ({}) {} else {}", below(random), below(random), below(random)),
        32 => format!("match {} {{ | A => {} | B(x) => {} }}", below(random), below(random), below(random)),
        33 => format!("match ({}) {{ A => {} }}", below(random), below(random)),
        34 => format!("x => {}", below(random)),
        35 => format!("(x, y) => {}", below(random)),
        36 => format!("((x, y)) => {}", below(random)),
        37 => format!("a' = {}", below(random)),
        38 if random.chance(20) => format!("{} = {}", below(random), below(random)),
        _ => below(random),
    }
}

fn program(random: &mut Random) -> String {
    let mut written = "module m {".to_string();
    for _ in 0..=random.below(3) {
        written.push(' ');
        written.push_str(&match random.below(12) {
            0 => format!("const a: {}", random_type(random, 2)),
            1 => format!("var a: {}", random_type(random, 2)),
            2 => format!("assume _ = {}", random_expression(random, 3)),
            3 => format!("type T = {}", random_type(random, 2)),
            4 => "import A.*".to_string(),
            5 => "export A".to_string(),
            _ => random_definition(random, 3),
        });
    }
    written.push_str(" }");
    written
}

/// The declarations of the files that parsed, short enough to mutate many times, each as a module.
fn declaration_sources(texts: &[(String, String)]) -> Vec<String> {
    let mut sources = Vec::new();
    for (_, text) in texts {
        let Ok(spec) = parse(text) else { continue };
        for module in &spec.modules {
            for written in &module.declarations {
                if written.span.end - written.span.start < 1500 {
                    sources.push(format!(
                        "module m {{\n{}\n}}\n",
                        &text[written.span.start..written.span.end]
                    ));
                }
            }
        }
    }
    sources
}

/// Nesting far past the limit, in each form that can nest, and long chains of each that can repeat.
fn deep_inputs() -> Vec<String> {
    let in_expr = |body: String| format!("module m {{ val x = {body} }}");
    let in_type = |body: String| format!("module m {{ val x: {body} = 1 }}");
    let expression_forms: &[(&str, &str)] = &[
        ("(", ")"),
        ("[", "]"),
        ("{ ", " }"),
        ("{ a: ", " }"),
        ("{ ...", " }"),
        ("f(", ")"),
        ("a.f(", ")"),
        ("a[", "]"),
        ("-", ""),
        ("x => ", ""),
        ("(x, y) => ", ""),
        ("((x, y)) => ", ""),
        ("_ => ", ""),
        ("if (", ") 1 else 2"),
        ("if (a) ", " else 2"),
        ("if (a) 1 else ", ""),
        ("val a = 1 ", ""),
        ("val a = ", " 1"),
        ("def f(p: int): int = ", " 1"),
        ("and { ", " }"),
        ("or { ", " }"),
        ("all { ", " }"),
        ("any { ", " }"),
        ("and(", ")"),
        ("match ", " { | _ => 1 }"),
        ("match a { | _ => ", " }"),
        ("x' = ", ""),
        ("a + ", ""),
        ("a ^ ", ""),
        ("a -> ", ""),
        ("a and ", ""),
        ("a implies ", ""),
    ];
    let type_forms: &[(&str, &str)] = &[
        ("(", ")"),
        ("Set[", "]"),
        ("List[", "]"),
        ("T[", "]"),
        ("(int, ", ")"),
        ("{ a: ", " }"),
        ("int -> ", ""),
        ("int => ", ""),
        ("(int) => ", ""),
    ];
    let chains: &[&str] = &[".a", "._1", ".f()", "[0]", " + a", " and a", " -> a", " ^ a", " or a"];
    let mut inputs = Vec::new();
    for size in [64, 65, 127, 128, 129, 1000, 100_000] {
        for (open, close) in expression_forms {
            inputs.push(in_expr(format!("{}1{}", open.repeat(size), close.repeat(size))));
            inputs.push(in_expr(open.repeat(size)));
        }
        for (open, close) in type_forms {
            inputs.push(in_type(format!("{}int{}", open.repeat(size), close.repeat(size))));
            inputs.push(in_type(open.repeat(size)));
        }
        for chain in chains {
            inputs.push(in_expr(format!("a{}", chain.repeat(size))));
        }
        // Every way a definition can owe a body, over and over: this is where the parser reads again.
        inputs.push(format!("module m {{ val x = {} 1 }}", "val y = a [0] ".repeat(size)));
        inputs.push(format!("module m {{ val x = {} }}", "val y = a (b) ".repeat(size)));
        inputs.push(format!("module m {{ val x = {} }}", "val y = a - b ".repeat(size)));
        inputs.push(format!("module m {{ {} }}", "type T = int ".repeat(size)));
        inputs.push("module m { val x = 1 } ".repeat(size));
    }
    inputs
}

/// A list long enough to be about `SLOW_BYTES` of `piece`.
fn repeated(piece: &str) -> String {
    piece.repeat(SLOW_BYTES / piece.len())
}

/// What has to stop a slow input, beside its coming to an end in time.
#[derive(Clone, Copy, PartialEq)]
enum Stopped {
    ByAnything,
    /// Refused for `TooMuchReadingAgain`. With no such limit these take the square of their length.
    ByReadingAgainLimit,
}

fn slow_inputs() -> Vec<(&'static str, String, Stopped)> {
    let variables: Vec<String> = (0..SLOW_BYTES / 16).map(|index| format!("a{index}")).collect();
    let variables = variables.join(", ");
    vec![
        // None closes another, so each would search the rest of the file for its end.
        ("openers of comments", repeated("/* "), Stopped::ByAnything),
        ("openers of lines", repeated("//"), Stopped::ByAnything),
        ("openers of both", repeated("/* //"), Stopped::ByAnything),
        // Each `[1]` is no type, which ends a reading, and each such end could work out where it is in the file.
        (
            "types that read as bodies",
            format!("module m {{ val x = [{}] }}", repeated("val y: T [1] [2], ")),
            Stopped::ByAnything,
        ),
        // Each variable would be looked for among the parameters.
        (
            "a type's variables",
            format!("module m {{ type T[{variables}] = ({variables}) }}"),
            Stopped::ByAnything,
        ),
        // Every `-` could open the body, and each reading dies at the end. Each definition holds one `-`, since
        // one definition holding them all would be refused for nesting on the first pass.
        (
            "readings that die at the end",
            format!("module m {{ val x = {} - }}", repeated("val y = a - 1 ")),
            Stopped::ByReadingAgainLimit,
        ),
        (
            "readings that die at the end, each owing more",
            format!(
                "module m {{ val x = {} a {} - }}",
                "val y = ".repeat(12),
                repeated("val y = a - 1 ")
            ),
            Stopped::ByReadingAgainLimit,
        ),
        // Every `[b]` could open the body, and each reading dies at the `)`. With the limit raised this grows with
        // the square of its length well before `SLOW_BYTES`: over 45 s at less than a quarter of it.
        (
            "indexes that read as bodies",
            format!("module m {{ val x = {} ) }}", "val y = a [b] ".repeat(20_000)),
            Stopped::ByReadingAgainLimit,
        ),
        // Every `[b]` could open the body, and each type could end at its `[`.
        (
            "definitions that read two ways",
            format!("module m {{ val x = {} }}", repeated("val y: T [b] = a [b] ")),
            Stopped::ByAnything,
        ),
    ]
}

fn report(failures: &mut Vec<String>, name: &str, what: String) {
    failures.push(format!("{name}: {what}"));
}

/// Where two printed trees part.
fn first_difference(ours: &str, quints: &str) -> String {
    let same = ours.bytes().zip(quints.bytes()).take_while(|(a, b)| a == b).count();
    let around = |text: &str| -> String {
        let start = text.floor_char_boundary(same.saturating_sub(160));
        let end = text.ceil_char_boundary((same + 160).min(text.len()));
        text[start..end].to_string()
    };
    format!(
        "the trees differ\n  ours:  ...{}...\n  Quint: ...{}...",
        around(ours),
        around(quints)
    )
}

struct Counts {
    seed: u64,
    /// Compared with Quint: mutants of `cases.txt`.
    case_mutants: usize,
    /// Compared with Quint: mutants of the corpus's declarations.
    corpus_mutants: usize,
    /// Only for panics: mutants of both.
    panic_mutants: usize,
    /// Compared with Quint: random programs.
    programs: usize,
}

fn run(
    corpus: &Path,
    quint: &Path,
    driver: &Path,
    cases: &Path,
    work: &Path,
    counts: Counts,
) -> Result<Vec<String>, String> {
    let mut failures = Vec::new();

    // A missing corpus is a failure and never a pass (C-07). The script holds it to its size.
    if !corpus.join("ports").is_dir() {
        return Err(format!("the corpus is missing at {}", corpus.display()));
    }
    let mut paths = Vec::new();
    qnt_files(corpus, &mut paths)?;
    paths.sort();
    let mut files = Vec::new();
    for path in &paths {
        let text = fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
        files.push((path.strip_prefix(corpus).unwrap_or(path).display().to_string(), text));
    }
    if !files.iter().any(|(name, _)| name.starts_with("ports/")) {
        return Err(format!("no .qnt files under {}/ports", corpus.display()));
    }

    let written_cases = fs::read_to_string(cases).map_err(|error| format!("{}: {error}", cases.display()))?;
    let case_inputs: Vec<(String, String)> = written_cases
        .split("\n// ---- case\n")
        .enumerate()
        .map(|(index, case)| (format!("case {index}"), case.to_string()))
        .collect();

    let mut random = Random(counts.seed);
    let from_corpus = declaration_sources(&files);
    let from_cases: Vec<String> = case_inputs.iter().map(|(_, case)| case.clone()).collect();

    let corpus_count = files.len();
    let exact_count = corpus_count + case_inputs.len();
    let mut inputs = files;
    inputs.extend(case_inputs);
    for (name, pool, count) in [
        ("case mutant", &from_cases, counts.case_mutants),
        ("corpus mutant", &from_corpus, counts.corpus_mutants),
    ] {
        for index in 0..count {
            let source = &pool[random.below(pool.len())];
            inputs.push((format!("{name} {index}"), mutant(source, &mut random)));
        }
    }
    for index in 0..counts.programs {
        let written = program(&mut random);
        let written = if random.chance(30) {
            mutant(&written, &mut random)
        } else {
            written
        };
        inputs.push((format!("program {index}"), written));
    }

    // Quint's verdicts.
    let in_path = work.join("inputs");
    let out_path = work.join("verdicts");
    let mut framed = Vec::new();
    for (_, text) in &inputs {
        framed.extend_from_slice(format!("{}\n", text.len()).as_bytes());
        framed.extend_from_slice(text.as_bytes());
    }
    fs::write(&in_path, framed).map_err(|error| error.to_string())?;
    let status = Command::new("node")
        .arg(driver)
        .arg(quint)
        .arg(&in_path)
        .arg(&out_path)
        .status()
        .map_err(|error| format!("node: {error}"))?;
    if !status.success() {
        return Err(format!("node stopped: {status}"));
    }
    let verdicts = fs::read_to_string(&out_path).map_err(|error| error.to_string())?;
    let verdicts: Vec<&str> = verdicts.lines().collect();
    if verdicts.len() != inputs.len() {
        return Err(format!(
            "{} inputs, {} verdicts from Quint",
            inputs.len(),
            verdicts.len()
        ));
    }

    let (mut accepted, mut refused, mut too_deep) = (0, 0, 0);
    for (index, ((name, text), quints)) in inputs.iter().zip(&verdicts).enumerate() {
        let in_corpus = index < corpus_count;
        let exact = index < exact_count;
        let quint_accepts = quints.starts_with('A');
        if quint_accepts {
            accepted += 1;
        } else {
            refused += 1;
        }
        match verdict(text) {
            Verdict::Panicked => report(&mut failures, name, format!("the parser panicked on:\n{text}")),
            Verdict::TooDeep if exact => report(&mut failures, name, "refused for nesting".to_string()),
            Verdict::TooDeep => too_deep += 1,
            Verdict::Refuse if quint_accepts => {
                let reason = parse(text).err().map_or(String::new(), |error| error.to_string());
                report(
                    &mut failures,
                    name,
                    format!("Quint accepts, ours refuses ({reason}) on:\n{text}"),
                );
            }
            Verdict::Refuse => {}
            Verdict::Accept(_) if !quint_accepts => {
                report(&mut failures, name, format!("Quint refuses, ours accepts:\n{text}"));
            }
            Verdict::Accept(ours) => {
                if quints[1..] != ours {
                    let context = if in_corpus {
                        String::new()
                    } else {
                        format!("\non:\n{text}")
                    };
                    report(
                        &mut failures,
                        name,
                        format!("{}{context}", first_difference(&ours, &quints[1..])),
                    );
                }
            }
        }
    }
    if accepted == 0 || refused == 0 {
        failures.push(format!(
            "nothing to tell apart: Quint accepted {accepted} and refused {refused}"
        ));
    }
    println!(
        "{} corpus files and {} other inputs: Quint accepted {accepted} and refused {refused}; of the others, {too_deep} past our nesting limit",
        corpus_count,
        inputs.len() - corpus_count
    );

    // No input panics, or runs out of stack.
    let mut hostile = deep_inputs();
    let deep_count = hostile.len();
    let pool: Vec<&String> = from_corpus.iter().chain(&from_cases).collect();
    for _ in 0..counts.panic_mutants {
        hostile.push(mutant(pool[random.below(pool.len())], &mut random));
    }
    let mut noise = String::new();
    for _ in 0..2000 {
        noise.clear();
        for _ in 0..random.below(200) {
            let bytes: [u8; 4] = (random.next() as u32).to_le_bytes();
            noise.push_str(&String::from_utf8_lossy(&bytes[..1 + random.below(4)]));
        }
        hostile.push(noise.clone());
        hostile.push(format!("module m {{ val x = {noise} }}"));
    }
    for text in &hostile {
        if parse_small(text, |_| ()).is_none() {
            let shown: String = text.chars().take(300).collect();
            report(&mut failures, "no panic", format!("the parser panicked on:\n{shown}"));
        }
    }
    println!(
        "{} hostile inputs, {deep_count} of them deep, none panicked or overflowed its stack",
        hostile.len()
    );

    // Parsing is bounded, and nothing in it grows with what stands before it.
    for (what, text, stopped) in slow_inputs() {
        let bytes = text.len();
        let started = Instant::now();
        let (sender, receiver) = mpsc::channel();
        thread::Builder::new()
            .stack_size(SMALL_STACK)
            .spawn(move || sender.send(parse(&text).err()))
            .expect("a thread");
        let read = receiver.recv_timeout(SLOW_LIMIT);
        println!("{bytes} bytes of {what}: {:?}", started.elapsed());
        let refusal = match read {
            Ok(refusal) => refusal,
            // What is this slow may take hours to end, and this program's exit stops it.
            Err(RecvTimeoutError::Timeout) => {
                let what = format!("{bytes} bytes of {what} took over {SLOW_LIMIT:?}");
                report(&mut failures, "slow", what);
                continue;
            }
            Err(RecvTimeoutError::Disconnected) => {
                report(&mut failures, "slow", format!("the parser panicked on {what}"));
                continue;
            }
        };
        let by_the_limit = refusal.is_some_and(|error| matches!(error.kind, ParseErrorKind::TooMuchReadingAgain(_)));
        if stopped == Stopped::ByReadingAgainLimit && !by_the_limit {
            let ended = refusal.map_or("it was accepted".to_string(), |error| error.to_string());
            report(
                &mut failures,
                "slow",
                format!("{what} has to be stopped by the limit on reading again, and instead: {ended}"),
            );
        }
    }
    Ok(failures)
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let [corpus, quint, driver, cases, work, numbers @ ..] = args.as_slice() else {
        eprintln!(
            "usage: compare <corpus> <quint package> <driver> <cases> <work dir> <seed> <case mutants> <corpus mutants> <panic mutants> <random programs>"
        );
        std::process::exit(2);
    };
    let numbers: Vec<u64> = numbers.iter().filter_map(|number| number.parse().ok()).collect();
    let &[seed, case_mutants, corpus_mutants, panic_mutants, programs] = numbers.as_slice() else {
        eprintln!("the last five arguments are numbers");
        std::process::exit(2);
    };
    let counts = Counts {
        seed: seed.max(1),
        case_mutants: case_mutants as usize,
        corpus_mutants: corpus_mutants as usize,
        panic_mutants: panic_mutants as usize,
        programs: programs as usize,
    };
    let (corpus, quint, driver, cases, work) = (
        PathBuf::from(corpus),
        PathBuf::from(quint),
        PathBuf::from(driver),
        PathBuf::from(cases),
        PathBuf::from(work),
    );
    // The panic hook would print each caught panic; the report says them once.
    panic::set_hook(Box::new(|_| {}));
    let worker = thread::Builder::new()
        .stack_size(BIG_STACK)
        .spawn(move || run(&corpus, &quint, &driver, &cases, &work, counts))
        .expect("a thread");
    match worker.join() {
        Ok(Ok(failures)) if failures.is_empty() => println!("our parser and Quint's agree"),
        Ok(Ok(failures)) => {
            println!("{} disagreements or panics; the first 20:", failures.len());
            for failure in failures.iter().take(20) {
                println!("{failure}\n");
            }
            std::process::exit(1);
        }
        Ok(Err(reason)) => {
            println!("{reason}");
            std::process::exit(1);
        }
        Err(_) => {
            println!("the check itself panicked");
            std::process::exit(1);
        }
    }
}
