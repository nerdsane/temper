use alloc::boxed::Box;
use alloc::vec::Vec;
use core::iter;

/*@ verus! { @*/

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

/*@ } @*/

impl Span {
    pub fn location(&self, text: &str) -> Location {
        Location::of(text, self.start)
    }
}

/*@ verus! { @*/

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Location {
    pub line: usize,
    pub column: usize,
}

/*@ } @*/

impl Location {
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Name<'text> {
    pub text: &'text str,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QualifiedName<'text> {
    pub first: Name<'text>,
    pub rest: Vec<Name<'text>>,
}

/*@ } @*/

/*@ verus! { @*/

impl<'text> QualifiedName<'text> {
    pub fn last(&self) -> &Name<'text> {
        match self.rest.last() {
            Some(last) => last,
            None => &self.first,
        }
    }

    pub fn as_plain(&self) -> Option<&Name<'text>> /*@ named plain @*/
    /*@ ensures plain == (if self.rest@.len() == 0 { Some(&self.first) } else { None }), @*/ {
        if self.rest.is_empty() { Some(&self.first) } else { None }
    }
}

/*@ } @*/

impl<'text> QualifiedName<'text> {
    pub fn parts(&self) -> impl Iterator<Item = &Name<'text>> {
        iter::once(&self.first).chain(self.rest.iter())
    }
}

/*@ data { @*/

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Binder<'text> {
    Hole(Span),
    Named(QualifiedName<'text>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StringLiteral<'text> {
    pub text: &'text str,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DocLine<'text> {
    pub text: &'text str,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Spec<'text> {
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
    Constant {
        name: QualifiedName<'text>,
        annotation: Type<'text>,
    },
    Variable {
        name: QualifiedName<'text>,
        annotation: Type<'text>,
    },
    Assumption {
        name: Binder<'text>,
        condition: Expr<'text>,
    },
    Definition(Definition<'text>),
    AbstractType {
        name: QualifiedName<'text>,
    },
    TypeAlias {
        head: TypeHead<'text>,
        aliased: Type<'text>,
    },
    BareTypeName {
        head: TypeHead<'text>,
        target: Name<'text>,
    },
    SumType {
        head: TypeHead<'text>,
        variants: Vec<SumVariant<'text>>,
    },
    Import(Import<'text>),
    Export(Export<'text>),
    Instance(Instance<'text>),
}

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
    pub body: Option<Expr<'text>>,
    pub span: Span,
}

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

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Signature<'text> {
    Plain {
        parameters: Vec<Binder<'text>>,
        annotation: Option<Type<'text>>,
    },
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Selection<'text> {
    Module { alias: Option<QualifiedName<'text>> },
    Member(QualifiedName<'text>),
    Everything,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Import<'text> {
    pub module: QualifiedName<'text>,
    pub selection: Selection<'text>,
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
    pub alias: Option<QualifiedName<'text>>,
    pub source: Option<StringLiteral<'text>>,
}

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
    Variable(Name<'text>),
    Named(QualifiedName<'text>),
    Set(Box<Type<'text>>),
    List(Box<Type<'text>>),
    Function {
        argument: Box<Type<'text>>,
        result: Box<Type<'text>>,
    },
    Operator {
        arguments: Vec<Type<'text>>,
        result: Box<Type<'text>>,
    },
    Unit,
    Tuple(Vec<Type<'text>>),
    Record(Row<'text>),
    Application {
        constructor: QualifiedName<'text>,
        arguments: Vec<Type<'text>>,
    },
}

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
    Call {
        operator: QualifiedName<'text>,
        arguments: Vec<Expr<'text>>,
    },
    MethodCall {
        receiver: Box<Expr<'text>>,
        operator: QualifiedName<'text>,
        arguments: Vec<Expr<'text>>,
    },
    Field {
        record: Box<Expr<'text>>,
        field: QualifiedName<'text>,
    },
    TupleItem {
        tuple: Box<Expr<'text>>,
        item: u32,
    },
    Index {
        list: Box<Expr<'text>>,
        index: Box<Expr<'text>>,
    },
    Negate(Box<Expr<'text>>),
    Assign {
        variable: QualifiedName<'text>,
        value: Box<Expr<'text>>,
    },
    Binary {
        operator: BinaryOperator,
        left: Box<Expr<'text>>,
        right: Box<Expr<'text>>,
    },
    AndBlock(Vec<Expr<'text>>),
    OrBlock(Vec<Expr<'text>>),
    All(Vec<Expr<'text>>),
    Any(Vec<Expr<'text>>),
    Match {
        scrutinee: Box<Expr<'text>>,
        arms: Vec<MatchArm<'text>>,
    },
    Unit,
    Tuple(Vec<Expr<'text>>),
    Record {
        spread: Option<Box<Expr<'text>>>,
        fields: Vec<RecordField<'text>>,
    },
    List(Vec<Expr<'text>>),
    If {
        branches: Vec<IfBranch<'text>>,
        otherwise: Box<Expr<'text>>,
    },
    Let {
        definitions: Vec<Definition<'text>>,
        body: Box<Expr<'text>>,
    },
    Lambda {
        parameters: Vec<Binder<'text>>,
        body: Box<Expr<'text>>,
    },
    TupleLambda {
        parameters: Vec<Binder<'text>>,
        body: Box<Expr<'text>>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IntegerLiteral<'text> {
    pub radix: Radix,
    pub written: &'text str,
}

/*@ } @*/

impl IntegerLiteral<'_> {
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinaryOperator {
    Power,
    Multiply,
    Divide,
    Remainder,
    Add,
    Subtract,
    Greater,
    Less,
    GreaterOrEqual,
    LessOrEqual,
    NotEqual,
    Equal,
    And,
    Or,
    Iff,
    LeadsTo,
    Implies,
    Pair,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MatchArm<'text> {
    pub pattern: ArmPattern<'text>,
    pub body: Expr<'text>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ArmPattern<'text> {
    Wildcard(Span),
    Variant {
        label: Name<'text>,
        payload: ArmPayload<'text>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArmPayload<'text> {
    None,
    Hole(Span),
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
