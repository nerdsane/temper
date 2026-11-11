//! The typed syntax tree of one Quint file (S-IR-01), and nothing past it.
//!
//! Every form Quint's grammar has is a variant here, so the skin can refuse one by what it is, with its
//! line and column (S-IR-02). A name, a literal and an operator are typed once, where the text enters
//! v2, so nothing later splits or joins strings to read one (S-IR-05). Text is borrowed from the file.
//!
//! A tree is shallow by construction: the parser spends `temper_ir::limits::RECURSION` on nesting and on
//! each link of a chain such as `a.b.c`, so a walk over it, or dropping it, can't run out of stack.

use alloc::boxed::Box;
use alloc::vec::Vec;
use core::iter;

/*@ verus! { @*/

/// A stretch of the authored file, in bytes from its start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

/*@ } @*/

impl Span {
    /// Where this starts in the authored file.
    pub fn location(&self, text: &str) -> Location {
        Location::of(text, self.start)
    }
}

/*@ verus! { @*/

/// A line and a column in the authored file, both counted from 1. A column counts characters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Location {
    pub line: usize,
    pub column: usize,
}

/*@ } @*/

impl Location {
    /// The line and column of a byte offset.
    pub fn of(text: &str, offset: usize) -> Self {
        Self::at(text.as_bytes(), offset)
    }
}

/*@ verus! { @*/

/*@
/// How many bytes from one place of the file to another are this one.
pub open spec fn count_of(bytes: Seq<u8>, from: int, to: int, byte: u8) -> nat
    decreases to - from,
{
    if to <= from {
        0
    } else {
        count_of(bytes, from, to - 1, byte) + if bytes[to - 1] == byte { 1nat } else { 0nat }
    }
}

/// A byte that starts a character: any but the `10xxxxxx` that go on with one.
pub open spec fn starts_a_character(byte: u8) -> bool {
    byte < 0x80 || byte >= 0xC0
}

/// How many characters start from one place of the file to another.
pub open spec fn characters(bytes: Seq<u8>, from: int, to: int) -> nat
    decreases to - from,
{
    if to <= from {
        0
    } else {
        characters(bytes, from, to - 1) + if starts_a_character(bytes[to - 1]) { 1nat } else { 0nat }
    }
}

/// Where the line holding this place starts: just past the last newline before it, or at the start of the file.
pub open spec fn line_start(bytes: Seq<u8>, at: int) -> int
    decreases at,
{
    if at <= 0 {
        0
    } else if bytes[at - 1] == b'\n' {
        at
    } else {
        line_start(bytes, at - 1)
    }
}

/// The place an offset names: itself, if it is in the file and no character goes on across it, and otherwise the
/// file's end.
pub open spec fn place_named(bytes: Seq<u8>, offset: int) -> int {
    if offset == 0 || offset == bytes.len() || (0 < offset < bytes.len() && starts_a_character(bytes[offset])) {
        offset
    } else {
        bytes.len() as int
    }
}

/// One more, but never past what a `usize` holds.
pub open spec fn and_one(count: nat) -> usize {
    if count < usize::MAX { (count + 1) as usize } else { usize::MAX }
}

/// The line and column of a place of the file, both counted from 1: the newlines before it, and the characters on its
/// line before it.
pub open spec fn location_at(bytes: Seq<u8>, offset: int) -> Location {
    let place = place_named(bytes, offset);
    Location {
        line: and_one(count_of(bytes, 0, place, b'\n')),
        column: and_one(characters(bytes, line_start(bytes, place), place)),
    }
}

proof fn count_is_at_most(bytes: Seq<u8>, from: int, to: int, byte: u8)
    ensures
        count_of(bytes, from, to, byte) <= if to <= from { 0 } else { to - from },
    decreases to - from,
{
    if to > from {
        count_is_at_most(bytes, from, to - 1, byte);
    }
}

proof fn characters_are_at_most(bytes: Seq<u8>, from: int, to: int)
    ensures
        characters(bytes, from, to) <= if to <= from { 0 } else { to - from },
    decreases to - from,
{
    if to > from {
        characters_are_at_most(bytes, from, to - 1);
    }
}

proof fn line_starts_before(bytes: Seq<u8>, at: int)
    ensures
        at >= 0 ==> 0 <= line_start(bytes, at) <= at,
    decreases at,
{
    if at > 0 && bytes[at - 1] != b'\n' {
        line_starts_before(bytes, at - 1);
    }
}
@*/

impl Location {
    /// The line and column of a byte offset of the file with these bytes.
    pub(crate) fn at(bytes: &[u8], offset: usize) -> Self /*@ named location @*/
    /*@ ensures location == location_at(bytes@, offset as int), @*/ {
        let length = bytes.len();
        let on_a_character = match bytes.get(offset) {
            Some(byte) => {
                /*@ proof { let b: u8 = *byte; assert(((b & 0x80u8) == 0u8 || (b & 0x40u8) != 0u8) == (b < 0x80u8 || b >= 0xC0u8)) by (bit_vector); } @*/
                (*byte & 0x80) == 0 || (*byte & 0x40) != 0
            }
            None => false,
        };
        let place = if offset == 0 || offset == length || on_a_character {
            offset
        } else {
            length
        };
        /*@ proof { assert(place == place_named(bytes@, offset as int)); } @*/
        let mut lines = 0_usize;
        let mut start = 0_usize;
        let mut at = 0_usize;
        while at < place
        /*@
            invariant
                at <= place <= bytes@.len(),
                lines == count_of(bytes@, 0, at as int, b'\n'),
                start == line_start(bytes@, at as int),
            decreases place - at,
        @*/
        {
            /*@ proof { count_is_at_most(bytes@, 0, at as int, b'\n'); } @*/
            if bytes.get(at).copied() == Some(b'\n') {
                lines = lines.wrapping_add(1);
                start = at.wrapping_add(1);
            }
            at = at.wrapping_add(1);
        }
        /*@ proof { line_starts_before(bytes@, place as int); } @*/
        let mut column = 0_usize;
        let mut on = start;
        while on < place
        /*@
            invariant
                start <= on <= place <= bytes@.len(),
                start == line_start(bytes@, place as int),
                column == characters(bytes@, start as int, on as int),
            decreases place - on,
        @*/
        {
            /*@ proof { characters_are_at_most(bytes@, start as int, on as int); } @*/
            let starts = match bytes.get(on) {
                Some(byte) => {
                    /*@ proof { let b: u8 = *byte; assert(((b & 0x80u8) == 0u8 || (b & 0x40u8) != 0u8) == (b < 0x80u8 || b >= 0xC0u8)) by (bit_vector); } @*/
                    (*byte & 0x80) == 0 || (*byte & 0x40) != 0
                }
                None => false,
            };
            if starts {
                column = column.wrapping_add(1);
            }
            on = on.wrapping_add(1);
        }
        /*@ proof { count_is_at_most(bytes@, 0, place as int, b'\n'); characters_are_at_most(bytes@, start as int, place as int); } @*/
        Self {
            line: lines.saturating_add(1),
            column: column.saturating_add(1),
        }
    }
}

/*@ } @*/

/*@ data { @*/

/// One name as the author wrote it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Name<'text> {
    pub text: &'text str,
    pub span: Span,
}

/// A name with any `::` qualifiers: `a::b::c` has `a` first and `b`, `c` after it. Never read as one
/// string: its parts are already apart.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QualifiedName<'text> {
    pub first: Name<'text>,
    pub rest: Vec<Name<'text>>,
}

/*@ } @*/

/*@ verus! { @*/

impl<'text> QualifiedName<'text> {
    /// The last part, which is the name itself, without its qualifiers.
    pub fn last(&self) -> &Name<'text> {
        match self.rest.last() {
            Some(last) => last,
            None => &self.first,
        }
    }

    /// The name, if it has no qualifier.
    pub fn as_plain(&self) -> Option<&Name<'text>> /*@ named plain @*/
    /*@ ensures plain == (if self.rest@.len() == 0 { Some(&self.first) } else { None }), @*/ {
        if self.rest.is_empty() { Some(&self.first) } else { None }
    }
}

/*@ } @*/

impl<'text> QualifiedName<'text> {
    /// Each part, in order.
    pub fn parts(&self) -> impl Iterator<Item = &Name<'text>> {
        iter::once(&self.first).chain(self.rest.iter())
    }
}

/*@ data { @*/

/// What a binding position holds: a name, or `_`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Binder<'text> {
    Hole(Span),
    Named(QualifiedName<'text>),
}

/// The text between a string's quotes. Quint strings have no escapes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StringLiteral<'text> {
    pub text: &'text str,
    pub span: Span,
}

/// One `///` line, from its slashes to the end of its line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DocLine<'text> {
    pub text: &'text str,
    pub span: Span,
}

/// One file: one or more modules (S-IR-01's default puts one per record type in one file).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Spec<'text> {
    /// A `#!` first line, if any.
    pub hashbang: Option<Span>,
    pub modules: Vec<Module<'text>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Module<'text> {
    pub docs: Vec<DocLine<'text>>,
    pub name: QualifiedName<'text>,
    pub declarations: Vec<Declaration<'text>>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Declaration<'text> {
    pub docs: Vec<DocLine<'text>>,
    pub kind: DeclarationKind<'text>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DeclarationKind<'text> {
    /// `const N: int`
    Constant {
        name: QualifiedName<'text>,
        annotation: Type<'text>,
    },
    /// `var x: int`
    Variable {
        name: QualifiedName<'text>,
        annotation: Type<'text>,
    },
    /// `assume name = condition`
    Assumption {
        name: Binder<'text>,
        condition: Expr<'text>,
    },
    /// `val`, `def`, `action` and the like, or a destructuring `val`.
    Definition(Definition<'text>),
    /// `type T`
    AbstractType {
        name: QualifiedName<'text>,
    },
    /// `type T[a] = Set[a]`
    TypeAlias {
        head: TypeHead<'text>,
        aliased: Type<'text>,
    },
    /// `type T = B`. Without name resolution this reads as an alias of `B` or as a sum with the one
    /// variant `B`, and Quint reads it as the alias, leaving out any type parameters of the head.
    /// `type T = | B` is the sum.
    BareTypeName {
        head: TypeHead<'text>,
        target: Name<'text>,
    },
    /// `type T = A | B(int)`
    SumType {
        head: TypeHead<'text>,
        variants: Vec<SumVariant<'text>>,
    },
    Import(Import<'text>),
    Export(Export<'text>),
    /// `import M(x = 1).*` or `import M(x = 1) as I`
    Instance(Instance<'text>),
}

/// A definition, at the top of a module or in front of an expression.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Definition<'text> {
    Operator(OperatorDefinition<'text>),
    Destructuring(Destructuring<'text>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OperatorDefinition<'text> {
    pub qualifier: Qualifier,
    pub name: QualifiedName<'text>,
    pub signature: Signature<'text>,
    /// What follows `=`. Quint's grammar lets a definition end before it, as its builtins do.
    pub body: Option<Expr<'text>>,
    pub span: Span,
}

/// `val`, `def`, `pure val`, `pure def`, `action`, `run`, `temporal` or `nondet`.
#[derive(Clone, Copy, Debug, PartialEq, /*@ Structural, @*/ Eq)]
pub enum Qualifier {
    Val,
    Def,
    PureVal,
    PureDef,
    Action,
    Run,
    Temporal,
    Nondet,
}

/// What stands between a definition's name and its `=`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Signature<'text> {
    /// `def f(a, b): (int, str) => bool` or `val x: int`: the annotation, if any, is the type of the
    /// whole definition. `def f()` has no parameters, as `def f` has none.
    Plain {
        parameters: Vec<Binder<'text>>,
        annotation: Option<Type<'text>>,
    },
    /// `def f(a: int, b: str): bool`: each parameter has its type, and the annotation is the result's.
    Annotated {
        parameters: Vec<AnnotatedParameter<'text>>,
        result: Type<'text>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AnnotatedParameter<'text> {
    pub binder: Binder<'text>,
    pub annotation: Type<'text>,
}

/// `val (a, b) = e`, `val { a, b } = e` and the same under `pure`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Destructuring<'text> {
    pub pure: bool,
    pub pattern: Pattern<'text>,
    pub value: Expr<'text>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pattern<'text> {
    Tuple(Vec<Binder<'text>>),
    Record(Vec<Name<'text>>),
}

/// A type definition's name and parameters.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TypeHead<'text> {
    pub name: QualifiedName<'text>,
    pub parameters: Vec<Name<'text>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SumVariant<'text> {
    pub label: Name<'text>,
    pub payload: Option<Type<'text>>,
}

/// What an `import` or `export` takes from a module.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Selection<'text> {
    /// `import M` or `import M as N`
    Module { alias: Option<QualifiedName<'text>> },
    /// `import M.x`
    Member(QualifiedName<'text>),
    /// `import M.*`
    Everything,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Import<'text> {
    pub module: QualifiedName<'text>,
    pub selection: Selection<'text>,
    /// `from "./path"`
    pub source: Option<StringLiteral<'text>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Export<'text> {
    pub module: QualifiedName<'text>,
    pub selection: Selection<'text>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Instance<'text> {
    pub module: QualifiedName<'text>,
    pub overrides: Vec<Override<'text>>,
    /// `as I`, or `None` for `.*`.
    pub alias: Option<QualifiedName<'text>>,
    pub source: Option<StringLiteral<'text>>,
}

/// `x = e` in an instance's parentheses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Override<'text> {
    pub name: QualifiedName<'text>,
    pub value: Expr<'text>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Type<'text> {
    pub kind: TypeKind<'text>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TypeKind<'text> {
    Int,
    Str,
    Bool,
    /// A lower-case name with no qualifier: a type variable.
    Variable(Name<'text>),
    /// Any other name: a type constant or an alias.
    Named(QualifiedName<'text>),
    /// `Set[t]`
    Set(Box<Type<'text>>),
    /// `List[t]`
    List(Box<Type<'text>>),
    /// `a -> b`, a map.
    Function {
        argument: Box<Type<'text>>,
        result: Box<Type<'text>>,
    },
    /// `(a, b) => c`, or `a => c` with one argument.
    Operator {
        arguments: Vec<Type<'text>>,
        result: Box<Type<'text>>,
    },
    /// `()`
    Unit,
    /// `(a, b)`
    Tuple(Vec<Type<'text>>),
    /// `{ a: int | r }`
    Record(Row<'text>),
    /// `T[a, b]`
    Application {
        constructor: QualifiedName<'text>,
        arguments: Vec<Type<'text>>,
    },
}

/// A record type's fields, and the row variable after `|`, if any.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row<'text> {
    pub fields: Vec<RowField<'text>>,
    pub rest: Option<Name<'text>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RowField<'text> {
    pub label: Name<'text>,
    pub field_type: Type<'text>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Expr<'text> {
    pub kind: ExprKind<'text>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExprKind<'text> {
    Name(QualifiedName<'text>),
    Integer(IntegerLiteral<'text>),
    Boolean(bool),
    Text(StringLiteral<'text>),
    /// `f(a, b)`, `Set(a)` and `and(a, b)`.
    Call {
        operator: QualifiedName<'text>,
        arguments: Vec<Expr<'text>>,
    },
    /// `r.f(a)`, which calls `f` with `r` first.
    MethodCall {
        receiver: Box<Expr<'text>>,
        operator: QualifiedName<'text>,
        arguments: Vec<Expr<'text>>,
    },
    /// `r.f`
    Field {
        record: Box<Expr<'text>>,
        field: QualifiedName<'text>,
    },
    /// `t._1`, counted from 1, as far as `t._99`.
    TupleItem {
        tuple: Box<Expr<'text>>,
        item: u32,
    },
    /// `l[i]`
    Index {
        list: Box<Expr<'text>>,
        index: Box<Expr<'text>>,
    },
    /// `-x`
    Negate(Box<Expr<'text>>),
    /// `x' = e`
    Assign {
        variable: QualifiedName<'text>,
        value: Box<Expr<'text>>,
    },
    Binary {
        operator: BinaryOperator,
        left: Box<Expr<'text>>,
        right: Box<Expr<'text>>,
    },
    /// `and { a, b }`
    AndBlock(Vec<Expr<'text>>),
    /// `or { a, b }`
    OrBlock(Vec<Expr<'text>>),
    /// `all { a, b }`
    All(Vec<Expr<'text>>),
    /// `any { a, b }`
    Any(Vec<Expr<'text>>),
    /// `match e { | A(x) => y | _ => z }`
    Match {
        scrutinee: Box<Expr<'text>>,
        arms: Vec<MatchArm<'text>>,
    },
    /// `()`
    Unit,
    /// `(a, b)`
    Tuple(Vec<Expr<'text>>),
    /// `{ a: 1 }`, or `{ ...r, a: 1 }` with a spread. Field names are told apart: Quint refuses a repeat.
    Record {
        spread: Option<Box<Expr<'text>>>,
        fields: Vec<RecordField<'text>>,
    },
    /// `[a, b]`
    List(Vec<Expr<'text>>),
    /// `if (a) b else if (c) d else e`, one branch per `if`, however long the chain.
    If {
        branches: Vec<IfBranch<'text>>,
        otherwise: Box<Expr<'text>>,
    },
    /// Definitions in front of an expression, however many.
    Let {
        definitions: Vec<Definition<'text>>,
        body: Box<Expr<'text>>,
    },
    /// `x => e` or `(x, y) => e`
    Lambda {
        parameters: Vec<Binder<'text>>,
        body: Box<Expr<'text>>,
    },
    /// `((x, y)) => e`, one tuple taken apart.
    TupleLambda {
        parameters: Vec<Binder<'text>>,
        body: Box<Expr<'text>>,
    },
}

/// An integer as written. Quint's integers are unbounded, so its value is read past this tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IntegerLiteral<'text> {
    pub radix: Radix,
    /// The digits with any `0x` gone and any `_` kept: see `digits`.
    pub written: &'text str,
}

/*@ } @*/

impl IntegerLiteral<'_> {
    /// Its digits, most significant first.
    pub fn digits(&self) -> impl Iterator<Item = char> {
        self.written.chars().filter(|c| *c != '_')
    }
}

/*@ data { @*/

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Radix {
    Decimal,
    Hexadecimal,
}

/// Each infix operator, tightest first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinaryOperator {
    /// `^`
    Power,
    /// `*`
    Multiply,
    /// `/`
    Divide,
    /// `%`
    Remainder,
    /// `+`
    Add,
    /// `-`
    Subtract,
    /// `>`
    Greater,
    /// `<`
    Less,
    /// `>=`
    GreaterOrEqual,
    /// `<=`
    LessOrEqual,
    /// `!=`
    NotEqual,
    /// `==`
    Equal,
    /// `and`
    And,
    /// `or`
    Or,
    /// `iff`
    Iff,
    /// `leadsTo`
    LeadsTo,
    /// `implies`
    Implies,
    /// `a -> b`, a pair.
    Pair,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MatchArm<'text> {
    pub pattern: ArmPattern<'text>,
    pub body: Expr<'text>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ArmPattern<'text> {
    /// `_ => e`
    Wildcard(Span),
    /// `A => e`, `A(_) => e` or `A(x) => e`.
    Variant {
        label: Name<'text>,
        payload: ArmPayload<'text>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArmPayload<'text> {
    /// `A`
    None,
    /// `A(_)`
    Hole(Span),
    /// `A(x)`
    Named(Name<'text>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordField<'text> {
    pub label: Name<'text>,
    pub value: Expr<'text>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IfBranch<'text> {
    pub condition: Expr<'text>,
    pub then: Expr<'text>,
}

/*@ } @*/
