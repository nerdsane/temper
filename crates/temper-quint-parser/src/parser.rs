//! From tokens to the typed syntax tree, reading what the pinned Quint's own parser reads (S-IR-01).
//!
//! It accepts and refuses as Quint's parser does on its first phase, text to tree, which includes the few
//! refusals Quint makes while it builds its tree: `Map[a, b]`, a lower-case type name, an unbound type
//! variable, a repeated record field and a second spread. What names resolve to, what a type means and
//! which of these forms S-IR-02 refuses are for the skin to say, from the tree.
//!
//! One thing takes care: Quint's grammar lets a file be read more than one way. A definition in front of an
//! expression owes a body, and that body can open with a token that could also go on with what stands before
//! it. In `val x = a [b] c` the `[b]` indexes `a`, but in `val x = a [b]` with nothing after it, `[b]` is the
//! body. Quint's parser looks as far ahead as it needs to, past the end of the declaration if it has to, and
//! weighs each reading by its grammar alone. Of the readings that get to the end of the file it takes the one
//! its grammar lists first. Only then does it complain of what it has read, which can be a form its grammar
//! holds only to complain of it: `a = b`, a reserved word used as a name, `T(a)`. So `val x = val y: T[a] = 1`
//! is refused for its `=`, since `T` then the body `[a] = 1` comes before `T[a]` and needs nothing after it.
//!
//! This parser gets to that reading by trying them in that order. A token with more than one reading is a
//! decision, which `reading` answers, and a definition's type, its expression and the module it is in say what
//! their decisions are by asking there. A reading that can't go on is a dead end, and `read_again` then takes
//! the next reading of the latest decision that has one left, and reads again from the definition or the
//! declaration holding it. What Quint complains of after reading is a `fault`, which doesn't stop a reading and
//! refuses the file only if that reading turns out to be the file's. Once brackets close, what they hold keeps
//! its reading, since no other reading of it could change what comes after them.
//!
//! So the first reading costs one pass over the file, and all that come after it share
//! `QUINT_TOKENS_READ_AGAIN`, past which the file is refused for that, whatever Quint makes of it (S-TENANT-06).
//! A file people write needs a small part of it. Nesting has a limit too, `RECURSION`, which brackets and each
//! link of a chain such as `a + a + a` spend, and past it the file is refused whatever Quint makes of it (C-03).
//! Those two limits are the two places this parser can part from Quint, and only by refusing.
//! `checks/49-quint-parser` holds both parsers to the same accept or refuse and the same tree.

use alloc::boxed::Box;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::vec;
use alloc::vec::Vec;

use temper_ir::errors::LimitReached;
use temper_ir::limits::{Below, Count, DepthLeft, QUINT_TOKENS_READ_AGAIN, RECURSION};

use crate::error::{ParseError, ParseErrorKind, Wanted};
use crate::lexer::{Group, OfTheFile, Token, TokenKind, in_range, read_tokens};
/*@ use crate::lexer::{brackets_close, ends_with_its_end, file_reads_as, letters_refuse}; @*/
/*@ use crate::syntax::location_at; @*/
use crate::syntax::{
    AnnotatedParameter, ArmPattern, ArmPayload, BinaryOperator, Binder, Declaration, DeclarationKind, Definition,
    Destructuring, DocLine, Export, Expr, ExprKind, IfBranch, Import, Instance, IntegerLiteral, MatchArm, Module, Name,
    OperatorDefinition, Override, Pattern, QualifiedName, Qualifier, Radix, RecordField, Row, RowField, Selection,
    Signature, Span, Spec, StringLiteral, SumVariant, Type, TypeHead, TypeKind,
};

/// Reads one Quint file into its tree, or refuses it at its first error.
pub fn parse(text: &str) -> Result<Spec<'_>, ParseError> {
    parse_with(&OfTheFile, text, text.as_bytes(), DepthLeft::whole(RECURSION))
}

/*@ verus! { @*/

/// Why a reading can't stand, or stands refused, at a token of the file. Where that token starts, and its line and
/// column, take a walk over the file, so only the refusal the file gets has them, once at the end. Tokens start in
/// the order they come, so which comes first in the file is which comes first here.
#[derive(Clone, Copy)]
struct Refusal {
    token: usize,
    kind: ParseErrorKind,
}

impl Refusal {
    /// Is it the file's refusal whatever other readings there are?
    fn is_final(&self) -> bool /*@ named stands @*/
    /*@ ensures stands == ends_every_reading(self.kind), @*/ {
        matches!(
            self.kind,
            ParseErrorKind::TooDeep(_) | ParseErrorKind::TooMuchReadingAgain(_)
        )
    }
}

/*@
/// A refusal of this kind is the file's whatever other readings there are: nesting past its limit, or reading again
/// past its limit.
spec fn ends_every_reading(kind: ParseErrorKind) -> bool {
    kind is TooDeep || kind is TooMuchReadingAgain
}

/// The furthest of these tokens into the file, or -1 if there are none.
spec fn furthest_of(tokens: Seq<usize>) -> int
    decreases tokens.len(),
{
    if tokens.len() == 0 {
        -1
    } else if tokens.last() as int > furthest_of(tokens.drop_last()) {
        tokens.last() as int
    } else {
        furthest_of(tokens.drop_last())
    }
}

/// One more token, and the furthest is the further of it and those before.
proof fn furthest_with(tokens: Seq<usize>, token: usize)
    ensures
        furthest_of(tokens.push(token)) == (if token as int > furthest_of(tokens) {
            token as int
        } else {
            furthest_of(tokens)
        }),
        furthest_of(Seq::<usize>::empty()) == -1,
{
    assert(tokens.push(token).drop_last() =~= tokens);
    assert(tokens.push(token).last() == token);
}
@*/

/*@ } @*/

/*@ data { @*/

/// How tightly an operator holds its operands, loosest first. An operator goes on only if it holds at
/// least as tightly as what its expression was asked for.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Binding {
    Any,
    Pair,
    Implies,
    LeadsTo,
    Iff,
    Or,
    And,
    SingleEqual,
    Comparison,
    Sum,
    Product,
    Negation,
    Power,
}

/// The same for the two infix types, both right-associative: `->` holds tighter than `=>`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum TypeBinding {
    Any,
    Operator,
    Function,
}

/*@ } @*/

/*@ verus! { @*/

/// What the parser asks of Rust's strings, its orders and its limits, which a proof can't read. Nothing here
/// promises anything, so no proof rests on it: this file ends and keeps to its depth whatever these answer.
pub(crate) trait Spelling<'text> {
    /// These bytes of the file.
    fn slice(&self, text: &'text str, start: usize, end: usize) -> &'text str;
    fn without_newline(&self, line: &'text str) -> &'text str;
    /// The text between a string's quotes.
    fn inside_quotes(&self, quoted: &'text str) -> &'text str;
    /// A hexadecimal integer's digits, if this is one.
    fn hexadecimal_digits(&self, written: &'text str) -> Option<&'text str>;
    /// Whatever comes at or after this token is decided afresh.
    fn forget_taken_from(&self, taken: &mut BTreeMap<usize, usize>, from: usize);
    /// The token of the first type variable these parameters don't declare, if one is.
    fn first_unbound(&self, parameters: &[Name<'text>], variables: &[(Name<'text>, usize)]) -> Option<usize>;
    /// Whether so many tokens read, of a file of so many, is past the limit on reading again.
    fn past_reading_again(&self, reads: u64, tokens: usize) -> Option<LimitReached>;
    /// How many times a dead end may be read again.
    fn readings_allowed(&self) -> u64;
}

/*@
/// How tightly each binding holds, loosest first, as they are listed.
spec fn tightness(binding: Binding) -> int {
    match binding {
        Binding::Any => 0,
        Binding::Pair => 1,
        Binding::Implies => 2,
        Binding::LeadsTo => 3,
        Binding::Iff => 4,
        Binding::Or => 5,
        Binding::And => 6,
        Binding::SingleEqual => 7,
        Binding::Comparison => 8,
        Binding::Sum => 9,
        Binding::Product => 10,
        Binding::Negation => 11,
        Binding::Power => 12,
    }
}

spec fn type_tightness(binding: TypeBinding) -> int {
    match binding {
        TypeBinding::Any => 0,
        TypeBinding::Operator => 1,
        TypeBinding::Function => 2,
    }
}

/// Each infix token: the operator it is, how tightly it holds, and what its right side is asked for.
spec fn infix_table(kind: TokenKind) -> Option<(BinaryOperator, Binding, Binding)> {
    if kind == TokenKind::Caret { Some((BinaryOperator::Power, Binding::Power, Binding::Power)) }
    else if kind == TokenKind::Star { Some((BinaryOperator::Multiply, Binding::Product, Binding::Negation)) }
    else if kind == TokenKind::Slash { Some((BinaryOperator::Divide, Binding::Product, Binding::Negation)) }
    else if kind == TokenKind::Percent { Some((BinaryOperator::Remainder, Binding::Product, Binding::Negation)) }
    else if kind == TokenKind::Plus { Some((BinaryOperator::Add, Binding::Sum, Binding::Product)) }
    else if kind == TokenKind::Minus { Some((BinaryOperator::Subtract, Binding::Sum, Binding::Product)) }
    else if kind == TokenKind::Greater { Some((BinaryOperator::Greater, Binding::Comparison, Binding::Sum)) }
    else if kind == TokenKind::Less { Some((BinaryOperator::Less, Binding::Comparison, Binding::Sum)) }
    else if kind == TokenKind::GreaterOrEqual { Some((BinaryOperator::GreaterOrEqual, Binding::Comparison, Binding::Sum)) }
    else if kind == TokenKind::LessOrEqual { Some((BinaryOperator::LessOrEqual, Binding::Comparison, Binding::Sum)) }
    else if kind == TokenKind::NotEqual { Some((BinaryOperator::NotEqual, Binding::Comparison, Binding::Sum)) }
    else if kind == TokenKind::DoubleEqual { Some((BinaryOperator::Equal, Binding::Comparison, Binding::Sum)) }
    else if kind == TokenKind::And { Some((BinaryOperator::And, Binding::And, Binding::Comparison)) }
    else if kind == TokenKind::Or { Some((BinaryOperator::Or, Binding::Or, Binding::And)) }
    else if kind == TokenKind::Iff { Some((BinaryOperator::Iff, Binding::Iff, Binding::Or)) }
    else if kind == TokenKind::LeadsTo { Some((BinaryOperator::LeadsTo, Binding::LeadsTo, Binding::Iff)) }
    else if kind == TokenKind::Implies { Some((BinaryOperator::Implies, Binding::Implies, Binding::LeadsTo)) }
    else if kind == TokenKind::Arrow { Some((BinaryOperator::Pair, Binding::Pair, Binding::Implies)) }
    else { None }
}
@*/

/// Where a binding stands in the list, loosest first.
fn rank_of(binding: Binding) -> u8 /*@ named rank @*/
/*@ ensures rank == tightness(binding), @*/
{
    match binding {
        Binding::Any => 0,
        Binding::Pair => 1,
        Binding::Implies => 2,
        Binding::LeadsTo => 3,
        Binding::Iff => 4,
        Binding::Or => 5,
        Binding::And => 6,
        Binding::SingleEqual => 7,
        Binding::Comparison => 8,
        Binding::Sum => 9,
        Binding::Product => 10,
        Binding::Negation => 11,
        Binding::Power => 12,
    }
}

/// Does what holds so tightly hold less tightly than its expression was asked for, so that it can't go on?
fn holds_less(holds: Binding, floor: Binding) -> bool /*@ named less @*/
/*@ ensures less == (tightness(holds) < tightness(floor)), @*/
{
    rank_of(holds) < rank_of(floor)
}

fn type_rank_of(binding: TypeBinding) -> u8 /*@ named rank @*/
/*@ ensures rank == type_tightness(binding), @*/
{
    match binding {
        TypeBinding::Any => 0,
        TypeBinding::Operator => 1,
        TypeBinding::Function => 2,
    }
}

/// The same for the two infix types.
fn type_holds_less(holds: TypeBinding, floor: TypeBinding) -> bool /*@ named less @*/
/*@ ensures less == (type_tightness(holds) < type_tightness(floor)), @*/
{
    type_rank_of(holds) < type_rank_of(floor)
}

/// Each infix token: its operator, how tightly it holds, and what its right side is asked for. Each asks for what
/// holds tighter than itself, so it groups to the left, but `^`, which asks for its own and groups to the right.
fn infix(kind: TokenKind) -> Option<(BinaryOperator, Binding, Binding)> /*@ named found @*/
/*@
    ensures
        found == infix_table(kind),
        found matches Some(read) ==> if kind == TokenKind::Caret {
            read.2 == read.1
        } else {
            tightness(read.2) > tightness(read.1)
        },
@*/
{
    if kind == TokenKind::Caret {
        return Some((BinaryOperator::Power, Binding::Power, Binding::Power));
    }
    if kind == TokenKind::Star {
        return Some((BinaryOperator::Multiply, Binding::Product, Binding::Negation));
    }
    if kind == TokenKind::Slash {
        return Some((BinaryOperator::Divide, Binding::Product, Binding::Negation));
    }
    if kind == TokenKind::Percent {
        return Some((BinaryOperator::Remainder, Binding::Product, Binding::Negation));
    }
    if kind == TokenKind::Plus {
        return Some((BinaryOperator::Add, Binding::Sum, Binding::Product));
    }
    if kind == TokenKind::Minus {
        return Some((BinaryOperator::Subtract, Binding::Sum, Binding::Product));
    }
    if kind == TokenKind::Greater {
        return Some((BinaryOperator::Greater, Binding::Comparison, Binding::Sum));
    }
    if kind == TokenKind::Less {
        return Some((BinaryOperator::Less, Binding::Comparison, Binding::Sum));
    }
    if kind == TokenKind::GreaterOrEqual {
        return Some((BinaryOperator::GreaterOrEqual, Binding::Comparison, Binding::Sum));
    }
    if kind == TokenKind::LessOrEqual {
        return Some((BinaryOperator::LessOrEqual, Binding::Comparison, Binding::Sum));
    }
    if kind == TokenKind::NotEqual {
        return Some((BinaryOperator::NotEqual, Binding::Comparison, Binding::Sum));
    }
    if kind == TokenKind::DoubleEqual {
        return Some((BinaryOperator::Equal, Binding::Comparison, Binding::Sum));
    }
    if kind == TokenKind::And {
        return Some((BinaryOperator::And, Binding::And, Binding::Comparison));
    }
    if kind == TokenKind::Or {
        return Some((BinaryOperator::Or, Binding::Or, Binding::And));
    }
    if kind == TokenKind::Iff {
        return Some((BinaryOperator::Iff, Binding::Iff, Binding::Or));
    }
    if kind == TokenKind::LeadsTo {
        return Some((BinaryOperator::LeadsTo, Binding::LeadsTo, Binding::Iff));
    }
    if kind == TokenKind::Implies {
        return Some((BinaryOperator::Implies, Binding::Implies, Binding::LeadsTo));
    }
    if kind == TokenKind::Arrow {
        return Some((BinaryOperator::Pair, Binding::Pair, Binding::Implies));
    }
    None
}

/*@
/// What `t._n` names by its name: `_1` to `_99`, with no leading zero, and no item for any other name.
spec fn tuple_number(word: Seq<u8>) -> Option<u32> {
    if word.len() == 2 && word[0] == b'_' && b'1' <= word[1] <= b'9' {
        Some((word[1] - b'0') as u32)
    } else if word.len() == 3 && word[0] == b'_' && b'1' <= word[1] <= b'9' && b'0' <= word[2] <= b'9' {
        Some(((word[1] - b'0') * 10 + (word[2] - b'0')) as u32)
    } else {
        None
    }
}

/// These bytes of the file, if they are in it.
spec fn word_at(bytes: Seq<u8>, start: int, end: int) -> Option<Seq<u8>> {
    if 0 <= start <= end <= bytes.len() { Some(bytes.subrange(start, end)) } else { None }
}
@*/

/*@
// ---- the grammar ----
//
// What Quint's grammar reads the tokens as, form by form, as relations on the file's tokens: a form read from one token
// to another, and the tree it is read as. Each holds a tree by where its parts are in the file, their spans, and not by
// their text, which is the file's at that span (`Spelling::slice`).

/// The kind of the token at this index: past the last one, that token's.
spec fn kind_in(tokens: Seq<Token>, at: int) -> TokenKind {
    if 0 <= at < tokens.len() { tokens[at].kind } else { TokenKind::End }
}

/// Where a token is in the file.
spec fn span_of(token: Token) -> Span {
    Span { start: token.start, end: token.end }
}

/// A word Quint reads as a name: `LOW_ID`, `CAP_ID`, and `Set`, `List`, `from` and `as` (`keywordAsID`).
spec fn name_kind(kind: TokenKind) -> bool {
    kind == TokenKind::LowerName || kind == TokenKind::UpperName || kind == TokenKind::SetWord
        || kind == TokenKind::ListWord || kind == TokenKind::From || kind == TokenKind::As
}

/// A reserved word, which Quint's grammar reads where a name goes and complains of (`reserved`).
spec fn reserved_kind(kind: TokenKind) -> bool {
    kind == TokenKind::And || kind == TokenKind::Or || kind == TokenKind::Iff || kind == TokenKind::Implies
        || kind == TokenKind::LeadsTo || kind == TokenKind::Match || kind == TokenKind::Import
        || kind == TokenKind::Export
}

/// `identifier : LOW_ID | CAP_ID | keywordAsID | reserved`: the token at this index reads as this name.
spec fn identifier_reads(tokens: Seq<Token>, at: int, name: Name) -> bool {
    &&& 0 <= at < tokens.len()
    &&& name_kind(tokens[at].kind) || reserved_kind(tokens[at].kind)
    &&& name.span == span_of(tokens[at])
}

/// One part after a qualified name's first, read from `start`: a `::` and the identifier after it.
spec fn later_part_reads(tokens: Seq<Token>, start: int, rest: Seq<Name>, part: int) -> bool {
    &&& kind_in(tokens, start + 2 * part + 1) == TokenKind::DoubleColon
    &&& identifier_reads(tokens, start + 2 * part + 2, rest[part])
}

/// `qualId : identifier ('::' identifier)*`: from `start`, the first part and then each of the rest, two tokens on
/// past a `::`.
spec fn parts_read(tokens: Seq<Token>, start: int, first: Name, rest: Seq<Name>) -> bool {
    &&& identifier_reads(tokens, start, first)
    &&& forall|part: int| 0 <= part < rest.len() ==> #[trigger] later_part_reads(tokens, start, rest, part)
}

/// The tokens from `start` read as this qualified name.
spec fn qualified_name_reads(tokens: Seq<Token>, start: int, name: QualifiedName) -> bool {
    parts_read(tokens, start, name.first, name.rest@)
}

/// The token just past a qualified name read from `start`.
spec fn qualified_end(start: int, name: QualifiedName) -> int {
    start + 2 * name.rest@.len() + 1
}

/// Two names are the same parts of the file, part by part.
spec fn same_qualified_name(one: QualifiedName, other: QualifiedName) -> bool {
    &&& one.rest@.len() == other.rest@.len()
    &&& one.first.span == other.first.span
    &&& forall|part: int| 0 <= part < one.rest@.len() ==> (#[trigger] one.rest@[part]).span == other.rest@[part].span
}

/// A qualified name reads one way. Its `('::' identifier)*` goes on at each `::`, so a reading stops only where no `::`
/// comes next, and of two such readings from one token neither can stop short of the other: at the token past the
/// shorter, the longer has a `::`.
proof fn one_qualified_name(tokens: Seq<Token>, start: int, one: QualifiedName, other: QualifiedName)
    requires
        qualified_name_reads(tokens, start, one),
        qualified_name_reads(tokens, start, other),
        kind_in(tokens, qualified_end(start, one)) != TokenKind::DoubleColon,
        kind_in(tokens, qualified_end(start, other)) != TokenKind::DoubleColon,
    ensures
        same_qualified_name(one, other),
        qualified_end(start, one) == qualified_end(start, other),
{
    if one.rest@.len() < other.rest@.len() {
        assert(later_part_reads(tokens, start, other.rest@, one.rest@.len() as int));
    }
    if other.rest@.len() < one.rest@.len() {
        assert(later_part_reads(tokens, start, one.rest@, other.rest@.len() as int));
    }
    assert forall|part: int| 0 <= part < one.rest@.len() implies (#[trigger] one.rest@[part]).span == other.rest@[part].span by {
        assert(later_part_reads(tokens, start, one.rest@, part));
        assert(later_part_reads(tokens, start, other.rest@, part));
    }
}

/// The tokens from `start` read as this qualified name, which stops where the grammar does, and no other reading that
/// stops there is other parts of the file.
spec fn the_qualified_name(tokens: Seq<Token>, start: int, name: QualifiedName) -> bool {
    &&& qualified_name_reads(tokens, start, name)
    &&& kind_in(tokens, qualified_end(start, name)) != TokenKind::DoubleColon
    &&& forall|other: QualifiedName| #[trigger] qualified_name_reads(tokens, start, other)
        && kind_in(tokens, qualified_end(start, other)) != TokenKind::DoubleColon ==> same_qualified_name(name, other)
}
@*/

/// What `t._n` names by the name at these bytes of the file: `_1` to `_99`, with no leading zero. Bytes outside the
/// file are no name, and name no item.
fn tuple_item(bytes: &[u8], start: usize, end: usize) -> Option<u32> /*@ named item @*/
/*@
    ensures
        item == match word_at(bytes@, start as int, end as int) {
            Some(word) => tuple_number(word),
            None => None,
        },
@*/
{
    if start > end || end > bytes.len() {
        return None;
    }
    let length = end.wrapping_sub(start);
    if length != 2 && length != 3 {
        return None;
    }
    /*@ proof { let word = bytes@.subrange(start as int, end as int); assert(word[0] == bytes@[start as int]); assert(word[1] == bytes@[start + 1]); if length == 3 { assert(word[2] == bytes@[start + 2]); } } @*/
    let mark = bytes[start];
    let first = bytes[start.wrapping_add(1)];
    if mark != b'_' || !in_range(first, b'1', b'9') {
        return None;
    }
    let first = u32::from(first.wrapping_sub(b'0'));
    if length == 2 {
        return Some(first);
    }
    let ones = bytes[start.wrapping_add(2)];
    if !in_range(ones, b'0', b'9') {
        return None;
    }
    Some(first.wrapping_mul(10).wrapping_add(u32::from(ones.wrapping_sub(b'0'))))
}

/// Does the name at these bytes of the file start with a lower-case letter? Bytes outside the file are no name, and
/// start with none.
fn starts_lower_case(bytes: &[u8], start: usize, end: usize) -> bool /*@ named lower @*/
/*@
    ensures
        lower == match word_at(bytes@, start as int, end as int) {
            Some(word) => word.len() > 0 && b'a' <= word[0] <= b'z',
            None => false,
        },
@*/
{
    if start >= end || end > bytes.len() {
        /*@ proof { if start == end && end <= bytes@.len() { assert(bytes@.subrange(start as int, end as int).len() == 0); } } @*/
        return false;
    }
    /*@ proof { assert(bytes@.subrange(start as int, end as int)[0] == bytes@[start as int]); } @*/
    in_range(bytes[start], b'a', b'z')
}

/// The token after this one. A token's index can't reach `usize::MAX`: it indexes a list in memory.
fn after(index: usize) -> usize /*@ named next @*/
/*@ ensures next == (if index < usize::MAX { index + 1 } else { index as int }), @*/
{
    index.saturating_add(1)
}

/// The definition kind of one word.
fn qualifier_of(kind: TokenKind) -> Option<Qualifier> /*@ named found @*/
/*@ ensures found is Some ==> kind != TokenKind::End, @*/
{
    if kind == TokenKind::Val {
        return Some(Qualifier::Val);
    }
    if kind == TokenKind::Def {
        return Some(Qualifier::Def);
    }
    if kind == TokenKind::Action {
        return Some(Qualifier::Action);
    }
    if kind == TokenKind::Run {
        return Some(Qualifier::Run);
    }
    if kind == TokenKind::Temporal {
        return Some(Qualifier::Temporal);
    }
    if kind == TokenKind::Nondet {
        return Some(Qualifier::Nondet);
    }
    None
}

fn is_name(kind: TokenKind) -> bool /*@ named is_one @*/
/*@ ensures is_one ==> kind != TokenKind::End, is_one == name_kind(kind), @*/
{
    matches!(
        kind,
        TokenKind::LowerName
            | TokenKind::UpperName
            | TokenKind::SetWord
            | TokenKind::ListWord
            | TokenKind::From
            | TokenKind::As
    )
}

fn is_reserved(kind: TokenKind) -> bool /*@ named is_one @*/
/*@ ensures is_one ==> kind != TokenKind::End, is_one == reserved_kind(kind), @*/
{
    matches!(
        kind,
        TokenKind::And
            | TokenKind::Or
            | TokenKind::Iff
            | TokenKind::Implies
            | TokenKind::LeadsTo
            | TokenKind::Match
            | TokenKind::Import
            | TokenKind::Export
    )
}

fn starts_definition(kind: TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::Val
            | TokenKind::Def
            | TokenKind::Pure
            | TokenKind::Action
            | TokenKind::Run
            | TokenKind::Temporal
            | TokenKind::Nondet
    )
}

/// What can stand right after a whole declaration, or a variant with no payload.
fn ends_declaration(kind: TokenKind) -> bool {
    starts_definition(kind)
        || matches!(
            kind,
            TokenKind::RightBrace
                | TokenKind::Const
                | TokenKind::Var
                | TokenKind::Assume
                | TokenKind::Type
                | TokenKind::Import
                | TokenKind::Export
                | TokenKind::DocComment
        )
}

/// Where an expression stands, which says what can end it once no body is owed.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    /// Inside brackets, or in another place one token ends, whichever other readings there are.
    Brackets,
    /// Between `match` and its `{`.
    Scrutinee,
    /// In a declaration, which the next declaration can end.
    Module,
}

/// What has to come after an expression.
#[derive(Clone, Copy)]
struct Follow {
    /// A definition in front of this expression owes a body, and nothing has to come between the end of
    /// this expression and that body.
    owes_body: bool,
    place: Place,
}

impl Follow {
    const BRACKETS: Self = Self {
        owes_body: false,
        place: Place::Brackets,
    };
    const SCRUTINEE: Self = Self {
        owes_body: false,
        place: Place::Scrutinee,
    };
    const MODULE: Self = Self {
        owes_body: false,
        place: Place::Module,
    };

    /// With nothing more owed, does this token end the place?
    fn ended_by(self, kind: TokenKind) -> bool {
        match self.place {
            Place::Brackets => matches!(
                kind,
                TokenKind::RightParen
                    | TokenKind::RightBracket
                    | TokenKind::RightBrace
                    | TokenKind::Comma
                    | TokenKind::Else
                    | TokenKind::Pipe
            ),
            Place::Scrutinee => kind == TokenKind::LeftBrace,
            Place::Module => kind == TokenKind::Semicolon || ends_declaration(kind),
        }
    }
}

/// A token with more than one reading, and the number of its last, counting from 0.
#[derive(Clone, Copy)]
struct Decision {
    at: usize,
    last: usize,
}

/// Where a definition or a declaration starts, so that it can be read again from there.
#[derive(Clone, Copy)]
struct Start {
    position: usize,
    faults: usize,
}

/// The reading of a parenthesis after a definition's name.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ParameterShape {
    /// `(a, b)` or `()`.
    Plain,
    /// `(a: int, b: str)`
    Annotated,
    /// Not parameters at all, so the definition ends at its name.
    Neither,
}

struct Parser<'text, S> {
    spelling: &'text S,
    text: &'text str,
    tokens: Vec<Token>,
    position: usize,
    /// How many tokens have been read, over every reading.
    reads: u64,
    /// The decisions of the reading so far, in order, but those inside brackets that have closed.
    decisions: Vec<Decision>,
    /// Which reading to take of a token, where that is not its first.
    taken: BTreeMap<usize, usize>,
    /// What the reading so far is refused for, if it turns out to be the file's.
    faults: Vec<Refusal>,
    /// The dead end furthest into the file, which is the one to tell the author of.
    furthest: Option<Refusal>,
    /*@
    /// The token of every dead end a reading has come to and read again from, in the order they came.
    dead_ends: Ghost<Seq<usize>>,
    @*/
    /// The type variables the current declaration's types have named, each with its token.
    type_variables: Vec<(Name<'text>, usize)>,
    /// All the levels nesting may spend from the top of a declaration.
    top: Below,
    /// How many more times a dead end may be read again: as many as tokens `QUINT_TOKENS_READ_AGAIN` lets it read
    /// again. That this runs out is what makes every reading end.
    readings_left: u64,
}

/*@
impl<'text, S> Parser<'text, S> {
    /// The tokens end with the one that says the file has ended, and each opening bracket knows the one that closes it.
    spec fn well(self) -> bool {
        &&& ends_with_its_end(self.tokens@)
        &&& self.tokens@.len() <= usize::MAX
        &&& self.furthest_is_kept()
        &&& brackets_close(self.tokens@)
    }

    /// The furthest dead end kept is the furthest of those come to.
    spec fn furthest_is_kept(self) -> bool {
        match self.furthest {
            Some(furthest) => furthest.token == furthest_of(self.dead_ends@),
            None => self.dead_ends@.len() == 0,
        }
    }

    /// The kind of the token at this index: past the last one, that token's.
    spec fn kind_of(self, index: int) -> TokenKind {
        if 0 <= index < self.tokens@.len() {
            self.tokens@[index].kind
        } else {
            TokenKind::End
        }
    }

    spec fn here(self) -> TokenKind {
        self.kind_of(self.position as int)
    }

    /// How many tokens are left to read.
    spec fn left(self) -> nat {
        if self.position < self.tokens@.len() {
            (self.tokens@.len() - self.position) as nat
        } else {
            0
        }
    }
}

/// What every step keeps: it reads the same tokens, and a dead end read again only ever spends.
spec fn reads_the_same<'text, S>(before: Parser<'text, S>, after: Parser<'text, S>) -> bool {
    &&& after.well()
    &&& after.tokens@ == before.tokens@
    &&& after.readings_left <= before.readings_left
}

/// What it keeps all but when a dead end sends it back: it never goes back past where it was.
spec fn keeps_on<'text, S>(before: Parser<'text, S>, after: Parser<'text, S>) -> bool {
    &&& reads_the_same(before, after)
    &&& after.position >= before.position
}

/// It took a token that was there.
spec fn moved_past<'text, S>(before: Parser<'text, S>, after: Parser<'text, S>) -> bool {
    &&& before.position < before.tokens@.len()
    &&& after.position > before.position
}

/// Each of these starts at or after this position.
spec fn all_start_from(starts: Seq<Start>, position: usize) -> bool {
    forall|at: int| 0 <= at < starts.len() ==> starts[at].position >= position
}
@*/

/*@
/// A file whose tokens its grammar refuses is refused at one of them: the refusal's line and column are where that token
/// starts.
spec fn grammar_refuses(bytes: Seq<u8>, refused: ParseError) -> bool {
    exists|tokens: Seq<Token>, at: int| {
        &&& file_reads_as(bytes, tokens)
        &&& 0 <= at < tokens.len()
        &&& #[trigger] location_at(bytes, tokens[at].start as int) == refused.location
    }
}
@*/

/// Reads the file with this text, whose bytes these are.
fn parse_with<'text, S: Spelling<'text>>(
    spelling: &'text S,
    text: &'text str,
    bytes: &[u8],
    top: Below,
) -> Result<Spec<'text>, ParseError> /*@ named parsed @*/
/*@
    ensures
        parsed matches Err(refused) ==> letters_refuse(bytes@, refused) || grammar_refuses(bytes@, refused),
@*/
{
    let tokens = read_tokens(bytes)?;
    /*@ let ghost read = tokens@; @*/
    let mut parser = Parser {
        spelling,
        text,
        tokens,
        position: 0,
        reads: 0,
        decisions: Vec::new(),
        taken: BTreeMap::new(),
        faults: Vec::new(),
        furthest: None,
        /*@ dead_ends: Ghost(Seq::empty()), @*/
        type_variables: Vec::new(),
        top,
        readings_left: spelling.readings_allowed(),
    };
    let refused = match parser.spec() {
        Ok(spec) => match parser.faults.first() {
            Some(fault) => *fault,
            None => return Ok(spec),
        },
        Err(dead) => parser.reported(dead),
    };
    let start = parser.start_of(refused.token);
    let refusal = ParseError::at(bytes, start, refused.kind);
    /*@
    proof {
        assert(parser.tokens@ == read);
        let at = choose|at: int| 0 <= at < read.len() && start == read[at].start;
        assert(location_at(bytes@, read[at].start as int) == refusal.location);
    }
    @*/
    Err(refusal)
}

impl<'text, S: Spelling<'text>> Parser<'text, S> {
    // ---- reading tokens ----

    fn token_at(&self, index: usize) -> Token /*@ named token @*/
    /*@
        requires
            self.well(),
        ensures
            token.kind == self.kind_of(index as int),
            index < self.tokens@.len() ==> token == self.tokens@[index as int],
    @*/ {
        match self.tokens.get(index) {
            Some(token) => *token,
            None => {
                let end = self.text.len();
                Token {
                    kind: TokenKind::End,
                    start: end,
                    end,
                    group: Group { close: None, commas: 0 },
                }
            }
        }
    }

    fn kind_at(&self, index: usize) -> TokenKind /*@ named kind @*/
    /*@ requires self.well(), ensures kind == self.kind_of(index as int), @*/ {
        self.token_at(index).kind
    }

    fn token(&self) -> Token /*@ named token @*/
    /*@
        requires
            self.well(),
        ensures
            token.kind == self.here(),
            self.position < self.tokens@.len() ==> token == self.tokens@[self.position as int],
    @*/ {
        self.token_at(self.position)
    }

    fn kind(&self) -> TokenKind /*@ named kind @*/
    /*@ requires self.well(), ensures kind == self.here(), @*/ {
        self.token().kind
    }

    fn next_kind(&self) -> TokenKind
/*@ requires self.well(), @*/ {
        self.kind_at(after(self.position))
    }

    fn advance(&mut self)
    /*@
        requires
            old(self).well(),
        ensures
            keeps_on(*old(self), *final(self)),
            old(self).position < old(self).tokens@.len() ==> moved_past(*old(self), *final(self)),
            old(self).position < old(self).tokens@.len() ==> final(self).position == old(self).position + 1,
    @*/
    {
        self.position = after(self.position);
        self.reads = self.reads.saturating_add(1);
    }

    fn accept(&mut self, kind: TokenKind) -> bool /*@ named found @*/
    /*@ 
        requires
            old(self).well(),
        ensures
            keeps_on(*old(self), *final(self)),
            found == (old(self).here() == kind),
            found && kind != TokenKind::End ==> moved_past(*old(self), *final(self)),
            found && kind != TokenKind::End ==> final(self).position == old(self).position + 1,
            !found ==> final(self).position == old(self).position,
     @*/ {
        let found = self.kind() == kind;
        if found {
            self.advance();
        }
        found
    }

    fn require(&mut self, kind: TokenKind) -> Result<Token, Refusal> /*@ named token @*/
    /*@ 
        requires
            old(self).well(),
        ensures
            keeps_on(*old(self), *final(self)),
            token is Ok && kind != TokenKind::End ==> moved_past(*old(self), *final(self)),
     @*/ {
        let token = self.token();
        if token.kind != kind {
            return Err(self.unexpected(Wanted::Token(kind)));
        }
        self.advance();
        Ok(token)
    }

    /// A refusal at this token, or at the end of the file for one past it, which starts where the end does.
    fn fail_at(&self, token: usize, kind: ParseErrorKind) -> Refusal {
        let last = self.tokens.len().saturating_sub(1);
        Refusal {
            token: if token < last { token } else { last },
            kind,
        }
    }

    fn fail(&self, kind: ParseErrorKind) -> Refusal {
        self.fail_at(self.position, kind)
    }

    /// What Quint complains of once it has read a form, at this token. The reading goes on.
    fn fault(&mut self, token: usize, kind: ParseErrorKind)
    /*@ requires old(self).well(), ensures keeps_on(*old(self), *final(self)), final(self).position == old(self).position, @*/
    {
        self.faults.push(self.fail_at(token, kind));
    }

    /// Where this token starts.
    fn start_of(&self, index: usize) -> usize /*@ named start @*/
    /*@
        requires
            self.well(),
        ensures
            exists|at: int| 0 <= at < self.tokens@.len() && start == #[trigger] self.tokens@[at].start,
    @*/ {
        match self.tokens.get(index) {
            Some(token) => {
                /*@ proof { assert(self.tokens@[index as int].start == token.start); } @*/
                token.start
            }
            None => match self.tokens.last() {
                Some(last) => {
                    /*@ proof { assert(self.tokens@[self.tokens@.len() - 1].start == last.start); } @*/
                    last.start
                }
                None => self.text.len(),
            },
        }
    }

    fn unexpected(&self, wanted: Wanted) -> Refusal
/*@ requires self.well(), @*/ {
        self.fail(ParseErrorKind::Unexpected {
            found: self.kind(),
            wanted,
        })
    }

    /// Quint's grammar lets a call, a list and an operator type's arguments hold only a comma: `f(,)`.
    /// Does this close the brackets, with or without that comma?
    fn accept_empty(&mut self, close: TokenKind) -> bool
/*@ requires old(self).well(), ensures keeps_on(*old(self), *final(self)), @*/ {
        if self.kind() == TokenKind::Comma && self.next_kind() == close {
            self.advance();
        }
        self.accept(close)
    }

    fn too_deep(&self, reached: LimitReached) -> Refusal
/*@ requires self.well(), @*/ {
        self.fail(ParseErrorKind::TooDeep(reached))
    }

    fn text_of(&self, token: Token) -> &'text str {
        self.spelling.slice(self.text, token.start, token.end)
    }

    /// From this offset to the end of the last token read.
    fn span_from(&self, start: usize) -> Span
/*@ requires self.well(), @*/ {
        let end = match self.position.checked_sub(1) {
            Some(last) => self.token_at(last).end,
            None => start,
        };
        Span { start, end }
    }

    // ---- readings ----

    /// Which of a token's readings to take, the first until a dead end says otherwise. An expression asks
    /// again each time it hands the token to the one around it.
    fn reading(&mut self, at: usize, last: usize) -> usize
/*@ requires old(self).well(), ensures keeps_on(*old(self), *final(self)), @*/ {
        let asked_here = match self.decisions.last() {
            Some(decision) => decision.at == at,
            None => false,
        };
        if !asked_here {
            self.decisions.push(Decision { at, last });
        }
        self.taken.get(&at).copied().unwrap_or(0)
    }

    /// Does what stands here go on with this token, which a body owed here could also open with? Quint's
    /// grammar lists going on first.
    fn goes_on(&mut self, at: usize, owes_body: bool) -> bool
/*@ requires old(self).well(), ensures keeps_on(*old(self), *final(self)), @*/ {
        !owes_body || self.reading(at, 1) == 0
    }

    /// The refusal to tell of this dead end: where the readings got furthest, or a fault of the last one if
    /// that comes first, as the author reads the file.
    fn reported(&self, dead: Refusal) -> Refusal /*@ named told @*/
    /*@
        requires
            self.well(),
        ensures
            ends_every_reading(dead.kind) ==> told == dead,
            !ends_every_reading(dead.kind) ==> told.token == ({
                let furthest = if furthest_of(self.dead_ends@) > dead.token as int {
                    furthest_of(self.dead_ends@)
                } else {
                    dead.token as int
                };
                if self.faults@.len() > 0 && (self.faults@[0].token as int) < furthest {
                    self.faults@[0].token as int
                } else {
                    furthest
                }
            }),
    @*/ {
        if dead.is_final() {
            return dead;
        }
        let dead = match self.furthest {
            Some(furthest) if furthest.token > dead.token => furthest,
            _ => dead,
        };
        match self.faults.first() {
            Some(fault) if fault.token < dead.token => *fault,
            _ => dead,
        }
    }

    /// Takes the next reading of the latest decision since `since` that has one left, and says at which token. A
    /// decision with none left is forgotten, so this ends.
    fn next_reading(&mut self, since: usize) -> Option<usize>
/*@ ensures final(self).tokens@ == old(self).tokens@, final(self).position == old(self).position, final(self).readings_left == old(self).readings_left, final(self).furthest == old(self).furthest, final(self).dead_ends == old(self).dead_ends, @*/
    {
        loop
        /*@
            invariant
                self.tokens@ == old(self).tokens@,
                self.position == old(self).position,
                self.readings_left == old(self).readings_left,
                self.furthest == old(self).furthest,
                self.dead_ends == old(self).dead_ends,
            decreases
                self.decisions@.len(),
        @*/
        {
            if self.decisions.len() <= since {
                return None;
            }
            let decision = *self.decisions.last()?;
            let next = self.taken.get(&decision.at).copied().unwrap_or(0).saturating_add(1);
            if next <= decision.last {
                self.taken.insert(decision.at, next);
                return Some(decision.at);
            }
            self.taken.remove(&decision.at);
            self.decisions.pop();
        }
    }

    /// Forgets the decisions from here on, which are met again as it reads.
    fn forget_decisions_from(&mut self, position: usize)
    /*@ ensures final(self).tokens@ == old(self).tokens@, final(self).position == old(self).position, final(self).readings_left == old(self).readings_left, final(self).furthest == old(self).furthest, final(self).dead_ends == old(self).dead_ends, @*/
    {
        loop
        /*@
            invariant
                self.tokens@ == old(self).tokens@,
                self.position == old(self).position,
                self.readings_left == old(self).readings_left,
                self.furthest == old(self).furthest,
                self.dead_ends == old(self).dead_ends,
            decreases
                self.decisions@.len(),
        @*/
        {
            let from_here = match self.decisions.last() {
                Some(last) => last.at >= position,
                None => false,
            };
            if !from_here {
                return;
            }
            self.decisions.pop();
        }
    }

    /// After a dead end: takes the next reading of the latest decision since `since` that has one left, and
    /// sets this parser and these items back to the one holding it, to read on from there. With no such
    /// decision the dead end stands, for what is around these items to answer.
    fn read_again<T>(
        &mut self,
        dead: Refusal,
        since: usize,
        starts: &mut Vec<Start>,
        items: &mut Vec<T>,
    ) -> Result<(), Refusal> /*@ named set_back @*/
    /*@
        requires
            old(self).well(),
        ensures
            reads_the_same(*old(self), *final(self)),
            set_back is Err ==> final(self).position == old(self).position,
            set_back is Ok ==> final(self).readings_left < old(self).readings_left,
            set_back is Ok ==> exists|at: int| 0 <= at < old(starts)@.len()
                && final(self).position == #[trigger] old(starts)@[at].position,
            final(starts)@.len() <= old(starts)@.len(),
            forall|at: int| 0 <= at < final(starts)@.len() ==> #[trigger] final(starts)@[at] == old(starts)@[at],
    @*/ {
        if dead.is_final() {
            return Err(dead);
        }
        let further = match self.furthest {
            Some(furthest) => furthest.token < dead.token,
            None => true,
        };
        if further {
            self.furthest = Some(dead);
        }
        /*@ let ghost before = self.dead_ends@; @*/
        /*@ self.dead_ends = Ghost(self.dead_ends@.push(dead.token)); @*/
        /*@
        proof {
            furthest_with(before, dead.token);
            assert(self.dead_ends@ == before.push(dead.token));
            assert(self.furthest_is_kept());
        }
        @*/
        let Some(at) = self.next_reading(since) else {
            return Err(dead);
        };
        // Whatever comes after this token is decided afresh.
        self.spelling.forget_taken_from(&mut self.taken, after(at));
        if let Some(reached) = self.spelling.past_reading_again(self.reads, self.tokens.len()) {
            let token = self.reported(dead).token;
            return Err(self.fail_at(token, ParseErrorKind::TooMuchReadingAgain(reached)));
        }
        let Some(readings_left) = self.readings_left.checked_sub(1) else {
            return Err(dead);
        };
        let mut holding = 0_usize;
        for place in 0..starts.len() {
            let reaches_it = match starts.get(place) {
                Some(start) => start.position <= at,
                None => false,
            };
            if reaches_it {
                holding = place;
            }
        }
        let Some(start) = starts.get(holding).copied() else {
            return Err(dead);
        };
        starts.truncate(holding);
        items.truncate(holding);
        self.readings_left = readings_left;
        self.position = start.position;
        self.faults.truncate(start.faults);
        self.forget_decisions_from(start.position);
        Ok(())
    }

    fn start(&self) -> Start /*@ named start @*/
    /*@ ensures start.position == self.position, @*/ {
        Start {
            position: self.position,
            faults: self.faults.len(),
        }
    }

    /// Items with commas between them up to `close`, which is taken too. There is at least one, and a
    /// comma after the last only if `trailing` says so.
    fn items_until<T, I: FnMut(&mut Self) -> Result<T, Refusal>>(
        &mut self,
        close: TokenKind,
        trailing: bool,
        mut item: I,
    ) -> Result<Vec<T>, Refusal>
/*@
        requires
            old(self).well(),
            forall|parser: &mut Self| (*parser).well() ==> item.requires((parser,)),
            forall|parser: &mut Self, out: Result<T, Refusal>|
                item.ensures((parser,), out) ==> keeps_on(*parser, *final(parser)),
        ensures
            keeps_on(*old(self), *final(self)),
    @*/ {
        let mut items = Vec::new();
        loop
        /*@
            invariant
                keeps_on(*old(self), *self),
                forall|parser: &mut Self| (*parser).well() ==> item.requires((parser,)),
                forall|parser: &mut Self, out: Result<T, Refusal>|
                    item.ensures((parser,), out) ==> keeps_on(*parser, *final(parser)),
            decreases
                self.left(),
        @*/
        {
            items.push(item(self)?);
            if self.accept(close) {
                return Ok(items);
            }
            self.require(TokenKind::Comma)?;
            if trailing && self.accept(close) {
                return Ok(items);
            }
        }
    }

    // ---- names ----

    fn name_of(&self, token: Token) -> Name<'text> /*@ named name @*/
    /*@ ensures name.span == span_of(token), @*/ {
        Name {
            text: self.text_of(token),
            span: Span {
                start: token.start,
                end: token.end,
            },
        }
    }

    /// `identifier`: one name, or a reserved word read as one and complained of.
    fn identifier(&mut self) -> Result<Name<'text>, Refusal> /*@ named read @*/
    /*@
        requires
            old(self).well(),
        ensures
            keeps_on(*old(self), *final(self)),
            read matches Ok(name) ==> identifier_reads(old(self).tokens@, old(self).position as int, name)
                && final(self).position == old(self).position + 1,
    @*/ {
        let token = self.token();
        if is_reserved(token.kind) {
            self.fault(self.position, ParseErrorKind::ReservedName(token.kind));
        } else if !is_name(token.kind) {
            return Err(self.unexpected(Wanted::Name));
        }
        self.advance();
        Ok(self.name_of(token))
    }

    /// `qualId`: a name with any `::` qualifiers, as far as they go.
    fn qualified_name(&mut self) -> Result<QualifiedName<'text>, Refusal> /*@ named read @*/
    /*@
        requires
            old(self).well(),
        ensures
            keeps_on(*old(self), *final(self)),
            read matches Ok(name) ==> the_qualified_name(old(self).tokens@, old(self).position as int, name)
                && final(self).position == qualified_end(old(self).position as int, name)
                && final(self).here() != TokenKind::DoubleColon,
    @*/ {
        let first = self.identifier()?;
        let mut rest = Vec::new();
        loop
        /*@
            invariant
                keeps_on(*old(self), *self),
                parts_read(old(self).tokens@, old(self).position as int, first, rest@),
                self.position == old(self).position + 2 * rest@.len() + 1,
            ensures
                keeps_on(*old(self), *self),
                parts_read(old(self).tokens@, old(self).position as int, first, rest@),
                self.position == old(self).position + 2 * rest@.len() + 1,
                self.here() != TokenKind::DoubleColon,
            decreases
                self.left(),
        @*/
        {
            /*@ let ghost colon = self.position as int; @*/
            if !self.accept(TokenKind::DoubleColon) {
                break;
            }
            /*@ let ghost before = rest@; @*/
            /*@ assert(kind_in(old(self).tokens@, colon) == TokenKind::DoubleColon); @*/
            rest.push(self.identifier()?);
            /*@
            proof {
                let start = old(self).position as int;
                assert(colon == start + 2 * before.len() + 1);
                assert forall|part: int| 0 <= part < rest@.len() implies #[trigger] later_part_reads(old(self).tokens@, start, rest@, part) by {
                    if part < before.len() {
                        assert(rest@[part] == before[part]);
                        assert(later_part_reads(old(self).tokens@, start, before, part));
                    }
                }
            }
            @*/
        }
        let name = QualifiedName { first, rest };
        /*@
        proof {
            let (tokens, start) = (old(self).tokens@, old(self).position as int);
            assert(kind_in(tokens, qualified_end(start, name)) != TokenKind::DoubleColon);
            assert forall|other: QualifiedName| #[trigger] qualified_name_reads(tokens, start, other)
                && kind_in(tokens, qualified_end(start, other)) != TokenKind::DoubleColon implies same_qualified_name(name, other) by {
                one_qualified_name(tokens, start, name, other);
            }
        }
        @*/
        Ok(name)
    }

    /// A name that can't take a qualifier: a field, a variant label.
    fn plain_name(&mut self) -> Result<Name<'text>, Refusal>
/*@ requires old(self).well(), ensures keeps_on(*old(self), *final(self)), @*/ {
        let first = self.position;
        let name = self.qualified_name()?;
        if name.as_plain().is_none() {
            self.fault(first, ParseErrorKind::QualifiedWherePlain);
        }
        Ok(name.first)
    }

    /// A name, or `and`, `or`, `iff`, `implies` or `leadsTo` taken as one: what a definition or a call can
    /// name, and what can follow a dot.
    fn operator_name(&mut self) -> Result<QualifiedName<'text>, Refusal>
/*@ requires old(self).well(), ensures keeps_on(*old(self), *final(self)), @*/ {
        let token = self.token();
        let is_operator = matches!(
            token.kind,
            TokenKind::And | TokenKind::Or | TokenKind::Iff | TokenKind::Implies | TokenKind::LeadsTo
        );
        if !is_operator {
            return self.qualified_name();
        }
        self.advance();
        Ok(QualifiedName {
            first: self.name_of(token),
            rest: Vec::new(),
        })
    }

    fn binder(&mut self) -> Result<Binder<'text>, Refusal>
/*@ requires old(self).well(), ensures keeps_on(*old(self), *final(self)), @*/ {
        let token = self.token();
        if token.kind == TokenKind::Hole {
            self.advance();
            return Ok(Binder::Hole(Span {
                start: token.start,
                end: token.end,
            }));
        }
        if !is_name(token.kind) && !is_reserved(token.kind) {
            return Err(self.unexpected(Wanted::Binder));
        }
        match self.qualified_name() {
            Ok(name) => Ok(Binder::Named(name)),
            Err(why) => Err(why),
        }
    }

    /// Where a binder starting at this token would end, if it is one. A reserved word counts, so that a
    /// file using one as a name is refused for that.
    fn binder_end(&self, at: usize) -> Option<usize> /*@ named end @*/
    /*@
        requires
            self.well(),
        ensures
            end matches Some(end) ==> end >= at,
    @*/ {
        let kind = self.kind_at(at);
        if kind == TokenKind::Hole {
            return Some(after(at));
        }
        if !is_name(kind) && !is_reserved(kind) {
            return None;
        }
        let mut end = after(at);
        while self.kind_at(end) == TokenKind::DoubleColon && {
            let next = self.kind_at(after(end));
            is_name(next) || is_reserved(next)
        }
        /*@
            invariant
                self.well(),
                end >= at,
                end <= self.tokens@.len(),
            decreases
                self.tokens@.len() - end,
        @*/
        {
            end = after(after(end));
        }
        Some(end)
    }

    /// Are these tokens, up to the parenthesis closing `open`, only binders with commas between them?
    fn holds_only_binders(&self, open: usize) -> bool
/*@ requires self.well(), @*/ {
        let close = self.token_at(open).group.close;
        let mut at = after(open);
        loop
        /*@
            invariant
                self.well(),
            decreases
                self.tokens@.len() + 1 - at,
        @*/
        {
            let Some(end) = self.binder_end(at) else {
                return false;
            };
            if Some(end) == close {
                return true;
            }
            if self.kind_at(end) != TokenKind::Comma {
                return false;
            }
            at = after(end);
        }
    }

    // ---- a file ----

    fn spec(&mut self) -> Result<Spec<'text>, Refusal>
/*@ requires old(self).well(), ensures keeps_on(*old(self), *final(self)), @*/ {
        let first = self.token();
        let mut hashbang = None;
        if self.accept(TokenKind::Hashbang) {
            hashbang = Some(Span {
                start: first.start,
                end: first.end,
            });
        }
        let mut modules = Vec::new();
        loop
        /*@
            invariant
                keeps_on(*old(self), *self),
            ensures
                keeps_on(*old(self), *self),
            decreases
                self.left(),
        @*/
        {
            modules.push(self.module()?);
            if !matches!(self.kind(), TokenKind::Module | TokenKind::DocComment) {
                break;
            }
        }
        if self.kind() != TokenKind::End {
            return Err(self.unexpected(Wanted::Module));
        }
        Ok(Spec { hashbang, modules })
    }

    fn doc_lines(&mut self) -> Vec<DocLine<'text>>
/*@ requires old(self).well(), ensures keeps_on(*old(self), *final(self)), @*/ {
        let mut docs = Vec::new();
        while self.kind() == TokenKind::DocComment
        /*@
            invariant
                keeps_on(*old(self), *self),
            decreases
                self.left(),
        @*/
        {
            let token = self.token();
            let line = self.text_of(token);
            docs.push(DocLine {
                text: self.spelling.without_newline(line),
                span: Span {
                    start: token.start,
                    end: token.end,
                },
            });
            self.advance();
        }
        docs
    }

    fn module(&mut self) -> Result<Module<'text>, Refusal> /*@ named module @*/
    /*@
        requires
            old(self).well(),
        ensures
            keeps_on(*old(self), *final(self)),
            module is Ok ==> moved_past(*old(self), *final(self)),
    @*/ {
        let docs = self.doc_lines();
        let start = self.token().start;
        if self.kind() != TokenKind::Module {
            return Err(self.unexpected(Wanted::Module));
        }
        self.advance();
        let name = self.qualified_name()?;
        self.require(TokenKind::LeftBrace)?;
        let mut declarations = Vec::new();
        let mut starts: Vec<Start> = Vec::new();
        let since = self.decisions.len();
        /*@ let ghost entered_at = self.position; @*/
        loop
        /*@
            invariant
                reads_the_same(*old(self), *self),
                moved_past(*old(self), *self),
                self.position >= entered_at,
                entered_at > old(self).position,
                all_start_from(starts@, entered_at),
            ensures
                reads_the_same(*old(self), *self),
                moved_past(*old(self), *self),
            decreases
                self.readings_left, self.left(),
        @*/
        {
            if self.accept(TokenKind::RightBrace) {
                break;
            }
            starts.push(self.start());
            match self.declaration() {
                Ok(declaration) => declarations.push(declaration),
                Err(dead) => {
                    /*@ let ghost held = starts@; @*/
                    self.read_again(dead, since, &mut starts, &mut declarations)?;
                    /*@
                    proof {
                        let at = choose|at: int| 0 <= at < held.len() && self.position == #[trigger] held[at].position;
                        assert(held[at].position >= entered_at);
                        assert forall|at: int| 0 <= at < starts@.len() implies starts@[at].position >= entered_at by {
                            assert(starts@[at] == held[at]);
                        }
                    }
                    @*/
                }
            }
        }
        self.decisions.truncate(since);
        self.taken.clear();
        Ok(Module {
            docs,
            name,
            declarations,
            span: self.span_from(start),
        })
    }

    fn declaration(&mut self) -> Result<Declaration<'text>, Refusal> /*@ named declared @*/
    /*@
        requires
            old(self).well(),
        ensures
            keeps_on(*old(self), *final(self)),
            declared is Ok ==> moved_past(*old(self), *final(self)),
    @*/ {
        self.type_variables.clear();
        let docs = self.doc_lines();
        let start = self.token().start;
        let depth = self.top.child();
        let here = self.kind();
        let kind = if matches!(here, TokenKind::Const | TokenKind::Var) {
            let is_constant = here == TokenKind::Const;
            self.advance();
            let name = self.qualified_name()?;
            self.require(TokenKind::Colon)?;
            let annotation = self.type_expression(TypeBinding::Any, false, depth)?;
            if is_constant {
                DeclarationKind::Constant { name, annotation }
            } else {
                DeclarationKind::Variable { name, annotation }
            }
        } else if here == TokenKind::Assume {
            self.advance();
            let name = self.binder()?;
            self.require(TokenKind::Equal)?;
            let condition = self.expression(Binding::Any, Follow::MODULE, depth)?;
            DeclarationKind::Assumption { name, condition }
        } else if here == TokenKind::Type {
            self.type_definition()?
        } else if here == TokenKind::Import {
            self.import()?
        } else if here == TokenKind::Export {
            self.export()?
        } else if starts_definition(here) {
            DeclarationKind::Definition(self.definition(Follow::MODULE, depth)?)
        } else {
            return Err(self.unexpected(Wanted::Declaration));
        };
        Ok(Declaration {
            docs,
            kind,
            span: self.span_from(start),
        })
    }

    // ---- imports and exports ----

    fn source(&mut self) -> Result<Option<StringLiteral<'text>>, Refusal>
/*@ requires old(self).well(), ensures keeps_on(*old(self), *final(self)), @*/ {
        if !self.accept(TokenKind::From) {
            return Ok(None);
        }
        let token = self.require(TokenKind::Text)?;
        Ok(Some(self.string_literal(token)))
    }

    /// `.x`, `.*` or `as n`, if any.
    fn selection(&mut self) -> Result<Selection<'text>, Refusal>
/*@ requires old(self).well(), ensures keeps_on(*old(self), *final(self)), @*/ {
        if self.accept(TokenKind::Dot) {
            if self.accept(TokenKind::Star) {
                return Ok(Selection::Everything);
            }
            if !is_name(self.kind()) && !is_reserved(self.kind()) {
                return Err(self.unexpected(Wanted::NameOrStar));
            }
            return match self.qualified_name() {
                Ok(name) => Ok(Selection::Member(name)),
                Err(why) => Err(why),
            };
        }
        let mut alias = None;
        if self.accept(TokenKind::As) {
            alias = Some(self.qualified_name()?);
        }
        Ok(Selection::Module { alias })
    }

    fn import(&mut self) -> Result<DeclarationKind<'text>, Refusal> /*@ named imported @*/
    /*@ 
        requires
            old(self).well(),
        ensures
            keeps_on(*old(self), *final(self)),
            imported is Ok ==> moved_past(*old(self), *final(self)),
     @*/ {
        self.require(TokenKind::Import)?;
        let module = self.qualified_name()?;
        if self.accept(TokenKind::LeftParen) {
            let depth = self.top.child();
            let below = match depth.deeper() {
                Ok(below) => below,
                Err(reached) => return Err(self.too_deep(reached)),
            };
            let overrides = self.items_until(
                TokenKind::RightParen,
                true,
                |parser: &mut Self| -> Result<Override<'text>, Refusal> /*@ named out @*/
                /*@ requires old(parser).well(), ensures keeps_on(*old(parser), *final(parser)), @*/
                {
                    let name = parser.qualified_name()?;
                    parser.require(TokenKind::Equal)?;
                    let value = parser.expression(Binding::Any, Follow::BRACKETS, below.child())?;
                    Ok(Override { name, value })
                },
            )?;
            let mut alias = None;
            if self.accept(TokenKind::Dot) {
                self.require(TokenKind::Star)?;
            } else {
                self.require(TokenKind::As)?;
                alias = Some(self.qualified_name()?);
            }
            let source = self.source()?;
            return Ok(DeclarationKind::Instance(Instance {
                module,
                overrides,
                alias,
                source,
            }));
        }
        let selection = self.selection()?;
        let source = self.source()?;
        Ok(DeclarationKind::Import(Import {
            module,
            selection,
            source,
        }))
    }

    fn export(&mut self) -> Result<DeclarationKind<'text>, Refusal> /*@ named exported @*/
    /*@ 
        requires
            old(self).well(),
        ensures
            keeps_on(*old(self), *final(self)),
            exported is Ok ==> moved_past(*old(self), *final(self)),
     @*/ {
        self.require(TokenKind::Export)?;
        let module = self.qualified_name()?;
        let selection = self.selection()?;
        Ok(DeclarationKind::Export(Export { module, selection }))
    }

    // ---- type definitions ----

    /// The rules Quint holds a type definition to while it builds its tree. The name's last part is this token.
    fn refuse_lower_case_type_name(&mut self, name: &QualifiedName<'text>, last_token: usize)
    /*@ requires old(self).well(), ensures keeps_on(*old(self), *final(self)), @*/
    {
        let last = name.last();
        if starts_lower_case(self.text.as_bytes(), last.span.start, last.span.end) {
            self.fault(last_token, ParseErrorKind::LowerCaseTypeName);
        }
    }

    fn refuse_unbound_type_variables(&mut self, head: &TypeHead<'text>)
    /*@ requires old(self).well(), ensures keeps_on(*old(self), *final(self)), @*/
    {
        let unbound = self
            .spelling
            .first_unbound(head.parameters.as_slice(), self.type_variables.as_slice());
        if let Some(token) = unbound {
            self.fault(token, ParseErrorKind::UnboundTypeVariable);
        }
    }

    fn type_definition(&mut self) -> Result<DeclarationKind<'text>, Refusal> /*@ named defined @*/
    /*@ 
        requires
            old(self).well(),
        ensures
            keeps_on(*old(self), *final(self)),
            defined is Ok ==> moved_past(*old(self), *final(self)),
     @*/ {
        self.require(TokenKind::Type)?;
        let name = self.qualified_name()?;
        let name_last = self.position.saturating_sub(1);
        if !matches!(self.kind(), TokenKind::Equal | TokenKind::LeftBracket) {
            self.refuse_lower_case_type_name(&name, name_last);
            return Ok(DeclarationKind::AbstractType { name });
        }
        let mut parameters = Vec::new();
        if self.accept(TokenKind::LeftBracket) {
            parameters = self.items_until(
                TokenKind::RightBracket,
                false,
                |parser: &mut Self| -> Result<Name<'text>, Refusal> /*@ named out @*/
                /*@ requires old(parser).well(), ensures keeps_on(*old(parser), *final(parser)), @*/
                {
                    let token = parser.require(TokenKind::LowerName)?;
                    Ok(parser.name_of(token))
                },
            )?;
        }
        self.require(TokenKind::Equal)?;
        let head = TypeHead { name, parameters };

        // Quint tries the sum before the alias, so a name reads as a variant if a variant can stand here.
        let leading_pipe = self.kind() == TokenKind::Pipe;
        let name_end = if self.kind() == TokenKind::Hole {
            None
        } else {
            self.binder_end(self.position)
        };
        let after_name = match name_end {
            Some(end) => self.kind_at(end),
            None => TokenKind::End,
        };
        let reads_as_variant = matches!(after_name, TokenKind::Pipe | TokenKind::LeftParen);
        if leading_pipe || reads_as_variant {
            self.accept(TokenKind::Pipe);
            let mut variants = Vec::new();
            loop
            /*@
                invariant
                    keeps_on(*old(self), *self),
                    moved_past(*old(self), *self),
                ensures
                    keeps_on(*old(self), *self),
                    moved_past(*old(self), *self),
                decreases
                    self.left(),
            @*/
            {
                let label = self.plain_name()?;
                let mut payload = None;
                if self.accept(TokenKind::LeftParen) {
                    payload = Some(self.type_expression(TypeBinding::Any, false, self.top.child())?);
                    self.require(TokenKind::RightParen)?;
                }
                variants.push(SumVariant { label, payload });
                if !self.accept(TokenKind::Pipe) {
                    break;
                }
            }
            self.refuse_unbound_type_variables(&head);
            return Ok(DeclarationKind::SumType { head, variants });
        }
        if name_end.is_some() && ends_declaration(after_name) {
            let target = self.plain_name()?;
            return Ok(DeclarationKind::BareTypeName { head, target });
        }
        let aliased = self.type_expression(TypeBinding::Any, false, self.top.child())?;
        self.refuse_lower_case_type_name(&head.name, name_last);
        self.refuse_unbound_type_variables(&head);
        Ok(DeclarationKind::TypeAlias { head, aliased })
    }

    // ---- types ----

    /// One type. A chain of `->` and `=>` spends a level per link, so the tree stays shallow. `tail` says
    /// the type ends the signature of a definition that owes a body, so the body could open right after it.
    fn type_expression(&mut self, floor: TypeBinding, tail: bool, depth: DepthLeft) -> Result<Type<'text>, Refusal>
/*@
        requires
            old(self).well(),
        ensures
            keeps_on(*old(self), *final(self)),
        decreases
            depth.levels(), 0nat,
    @*/ {
        /*@ let ghost levels = depth.levels(); @*/
        let below = match depth.deeper() {
            Ok(below) => below,
            Err(reached) => return Err(self.too_deep(reached)),
        };
        let start = self.token().start;
        let first_token = self.position;
        let token = self.token();
        let kind = if token.kind == TokenKind::IntType {
            self.advance();
            TypeKind::Int
        } else if token.kind == TokenKind::StrType {
            self.advance();
            TypeKind::Str
        } else if token.kind == TokenKind::BoolType {
            self.advance();
            TypeKind::Bool
        } else if token.kind == TokenKind::LeftParen {
            let names_operator = match token.group.close {
                Some(close) => self.kind_at(after(close)) == TokenKind::FatArrow,
                None => false,
            };
            self.advance();
            let any_type = |parser: &mut Self| -> Result<Type<'text>, Refusal> /*@ named out @*/
            /*@ requires old(parser).well(), ensures keeps_on(*old(parser), *final(parser)), @*/
            {
                parser.type_expression(TypeBinding::Any, false, below.child())
            };
            if names_operator {
                let mut arguments = Vec::new();
                if !self.accept_empty(TokenKind::RightParen) {
                    arguments = self.items_until(TokenKind::RightParen, true, any_type)?;
                }
                self.require(TokenKind::FatArrow)?;
                let result = Box::new(self.type_expression(TypeBinding::Any, tail, below.child())?);
                TypeKind::Operator { arguments, result }
            } else if self.accept(TokenKind::RightParen) {
                TypeKind::Unit
            } else {
                let first = self.type_expression(TypeBinding::Any, false, below.child())?;
                if self.accept(TokenKind::RightParen) {
                    first.kind
                } else {
                    self.require(TokenKind::Comma)?;
                    let mut items = self.items_until(TokenKind::RightParen, true, any_type)?;
                    items.insert(0, first);
                    TypeKind::Tuple(items)
                }
            }
        } else if token.kind == TokenKind::LeftBrace {
            self.advance();
            let mut fields = Vec::new();
            let mut rest = None;
            if self.accept(TokenKind::Pipe) {
                rest = Some(self.row_variable()?);
                self.require(TokenKind::RightBrace)?;
            } else if !self.accept(TokenKind::RightBrace) {
                loop
                /*@
                    invariant
                        keeps_on(*old(self), *self),
                        below.levels() + 1 == levels,
                        levels == depth.levels(),
                    ensures
                        keeps_on(*old(self), *self),
                    decreases
                        self.left(),
                @*/
                {
                    let label = self.plain_name()?;
                    self.require(TokenKind::Colon)?;
                    let field_type = self.type_expression(TypeBinding::Any, false, below.child())?;
                    fields.push(RowField { label, field_type });
                    if self.accept(TokenKind::Pipe) {
                        rest = Some(self.row_variable()?);
                        self.require(TokenKind::RightBrace)?;
                        break;
                    }
                    if self.accept(TokenKind::RightBrace) {
                        break;
                    }
                    self.require(TokenKind::Comma)?;
                    if self.accept(TokenKind::RightBrace) {
                        break;
                    }
                }
            }
            TypeKind::Record(Row { fields, rest })
        } else if is_name(token.kind) || is_reserved(token.kind) {
            let name = self.qualified_name()?;
            let open = self.position;
            let any_type = |parser: &mut Self| -> Result<Type<'text>, Refusal> /*@ named out @*/
            /*@ requires old(parser).well(), ensures keeps_on(*old(parser), *final(parser)), @*/
            {
                parser.type_expression(TypeBinding::Any, false, below.child())
            };
            if self.kind() == TokenKind::LeftParen && self.takes_arguments(open, false, tail) {
                self.fault(self.position, ParseErrorKind::ParenthesesOnTypeApplication);
                self.advance();
                self.items_until(TokenKind::RightParen, false, any_type)?;
                TypeKind::Named(name)
            } else if self.kind() == TokenKind::LeftBracket {
                let is_collection =
                    matches!(token.kind, TokenKind::SetWord | TokenKind::ListWord) && name.as_plain().is_some();
                let holds_one = is_collection && self.token().group.commas == 0;
                if self.takes_arguments(open, holds_one, tail) {
                    self.advance();
                    let mut arguments = self.items_until(TokenKind::RightBracket, false, any_type)?;
                    let is_map = match name.as_plain() {
                        Some(plain) => plain.text == "Map",
                        None => false,
                    };
                    if is_map && arguments.len() == 2 {
                        self.fault(first_token, ParseErrorKind::MapTypeApplication);
                    }
                    let element = if is_collection && arguments.len() == 1 {
                        arguments.pop()
                    } else {
                        None
                    };
                    match element {
                        Some(element) if token.kind == TokenKind::SetWord => TypeKind::Set(Box::new(element)),
                        Some(element) => TypeKind::List(Box::new(element)),
                        None => TypeKind::Application {
                            constructor: name,
                            arguments,
                        },
                    }
                } else {
                    self.name_as_type(token.kind, name, first_token)
                }
            } else {
                self.name_as_type(token.kind, name, first_token)
            }
        } else {
            return Err(self.unexpected(Wanted::Type));
        };
        let mut left = Type {
            kind,
            span: self.span_from(start),
        };
        let mut spine = below;
        loop
        /*@
            invariant
                keeps_on(*old(self), *self),
                spine.levels() < levels,
                levels == depth.levels(),
            ensures
                keeps_on(*old(self), *self),
            decreases
                spine.levels(),
        @*/
        {
            let is_function = self.kind() == TokenKind::Arrow;
            if !is_function && self.kind() != TokenKind::FatArrow {
                break;
            }
            let holds = if is_function {
                TypeBinding::Function
            } else {
                TypeBinding::Operator
            };
            if type_holds_less(holds, floor) {
                break;
            }
            self.advance();
            let right = Box::new(self.type_expression(holds, tail, spine.child())?);
            let kind = if is_function {
                TypeKind::Function {
                    argument: Box::new(left),
                    result: right,
                }
            } else {
                TypeKind::Operator {
                    arguments: vec![left],
                    result: right,
                }
            };
            left = Type {
                kind,
                span: self.span_from(start),
            };
            spine = match spine.child().deeper() {
                Ok(below) => below,
                Err(reached) => return Err(self.too_deep(reached)),
            };
        }
        Ok(left)
    }

    /// Do the brackets after a type's name hold its arguments? Where a body is owed they could open it instead.
    /// Quint's grammar lists `Set[a]` and `List[a]` before the name alone, and the name alone before `T[a]`, so
    /// `val x = val y: T [a] [b]` has the body `[a][b]`.
    fn takes_arguments(&mut self, open: usize, arguments_first: bool, tail: bool) -> bool
/*@ requires old(self).well(), ensures keeps_on(*old(self), *final(self)), @*/ {
        !tail || (self.reading(open, 1) == 0) == arguments_first
    }

    /// A name read as a type, whose first part is this token.
    fn name_as_type(&mut self, written: TokenKind, name: QualifiedName<'text>, token: usize) -> TypeKind<'text>
/*@ requires old(self).well(), ensures keeps_on(*old(self), *final(self)), @*/ {
        let variable = if written == TokenKind::LowerName {
            name.as_plain().copied()
        } else {
            None
        };
        match variable {
            Some(variable) => {
                self.type_variables.push((variable, token));
                TypeKind::Variable(variable)
            }
            None => TypeKind::Named(name),
        }
    }

    fn row_variable(&mut self) -> Result<Name<'text>, Refusal>
/*@ requires old(self).well(), ensures keeps_on(*old(self), *final(self)), @*/ {
        let token = self.position;
        let variable = self.identifier()?;
        self.type_variables.push((variable, token));
        Ok(variable)
    }

    // ---- definitions ----

    /// One definition. At the top of a module it owes nothing after it. In front of an expression it owes
    /// a body, so its own expression could end wherever that body could start.
    fn definition(&mut self, follow: Follow, depth: DepthLeft) -> Result<Definition<'text>, Refusal> /*@ named defined @*/
    /*@
        requires
            old(self).well(),
        ensures
            keeps_on(*old(self), *final(self)),
            defined is Ok ==> moved_past(*old(self), *final(self)),
        decreases
            depth.levels(), 0nat,
    @*/ {
        let below = match depth.deeper() {
            Ok(below) => below,
            Err(reached) => return Err(self.too_deep(reached)),
        };
        let start = self.token().start;
        let qualifier = self.qualifier()?;
        let can_destructure = matches!(qualifier, Qualifier::Val | Qualifier::PureVal);
        if can_destructure && matches!(self.kind(), TokenKind::LeftParen | TokenKind::LeftBrace) {
            let pattern = self.pattern()?;
            self.require(TokenKind::Equal)?;
            let value = self.expression(Binding::Any, follow, below.child())?;
            self.accept(TokenKind::Semicolon);
            return Ok(Definition::Destructuring(Destructuring {
                pure: qualifier == Qualifier::PureVal,
                pattern,
                value,
                span: self.span_from(start),
            }));
        }
        let name = self.operator_name()?;
        let signature = self.signature(follow.owes_body, &below)?;
        let mut body = None;
        if self.accept(TokenKind::Equal) {
            body = Some(self.expression(Binding::Any, follow, below.child())?);
        }
        self.accept(TokenKind::Semicolon);
        Ok(Definition::Operator(OperatorDefinition {
            qualifier,
            name,
            signature,
            body,
            span: self.span_from(start),
        }))
    }

    fn qualifier(&mut self) -> Result<Qualifier, Refusal> /*@ named qualifier @*/
    /*@
        requires
            old(self).well(),
        ensures
            keeps_on(*old(self), *final(self)),
            qualifier is Ok ==> moved_past(*old(self), *final(self)),
    @*/ {
        if self.accept(TokenKind::Pure) {
            let qualifier = if self.kind() == TokenKind::Val {
                Qualifier::PureVal
            } else if self.kind() == TokenKind::Def {
                Qualifier::PureDef
            } else {
                return Err(self.unexpected(Wanted::Qualifier));
            };
            self.advance();
            return Ok(qualifier);
        }
        let Some(qualifier) = qualifier_of(self.kind()) else {
            return Err(self.unexpected(Wanted::Qualifier));
        };
        self.advance();
        Ok(qualifier)
    }

    fn pattern(&mut self) -> Result<Pattern<'text>, Refusal>
/*@ requires old(self).well(), ensures keeps_on(*old(self), *final(self)), @*/ {
        if self.accept(TokenKind::LeftBrace) {
            let names = self.items_until(
                TokenKind::RightBrace,
                false,
                |parser: &mut Self| -> Result<Name<'text>, Refusal> /*@ named out @*/
                /*@ requires old(parser).well(), ensures keeps_on(*old(parser), *final(parser)), @*/
                {
                    parser.plain_name()
                },
            )?;
            return Ok(Pattern::Record(names));
        }
        self.require(TokenKind::LeftParen)?;
        let binders = self.binders_until_close(false)?;
        if binders.len() == 1 {
            return Err(self.fail_at(
                self.position.saturating_sub(1),
                ParseErrorKind::Unexpected {
                    found: TokenKind::RightParen,
                    wanted: Wanted::Token(TokenKind::Comma),
                },
            ));
        }
        Ok(Pattern::Tuple(binders))
    }

    /// Binders with commas between them up to a closing parenthesis, which is taken too.
    fn binders_until_close(&mut self, trailing: bool) -> Result<Vec<Binder<'text>>, Refusal>
/*@ requires old(self).well(), ensures keeps_on(*old(self), *final(self)), @*/ {
        self.items_until(
            TokenKind::RightParen,
            trailing,
            |parser: &mut Self| -> Result<Binder<'text>, Refusal> /*@ named out @*/
            /*@ requires old(parser).well(), ensures keeps_on(*old(parser), *final(parser)), @*/
            {
                parser.binder()
            },
        )
    }

    fn parameter_shape(&self, open: usize) -> ParameterShape
/*@ requires self.well(), @*/ {
        if self.kind_at(after(open)) == TokenKind::RightParen {
            return ParameterShape::Plain;
        }
        let close = self.token_at(open).group.close;
        let mut at = after(open);
        loop
        /*@
            invariant
                self.well(),
            decreases
                self.tokens@.len() + 1 - at,
        @*/
        {
            let Some(end) = self.binder_end(at) else {
                return ParameterShape::Neither;
            };
            let next = self.kind_at(end);
            if next == TokenKind::Colon {
                return ParameterShape::Annotated;
            }
            if next == TokenKind::RightParen && Some(end) == close {
                return ParameterShape::Plain;
            }
            if next != TokenKind::Comma {
                return ParameterShape::Neither;
            }
            if Some(after(end)) == close {
                return ParameterShape::Plain;
            }
            at = after(end);
        }
    }

    /// The parameters and annotation after a definition's name. A parenthesis here may be no parameters
    /// at all: in `val x (y)` it can open the body owed after `x`, a definition with no `=`. Quint counts that
    /// reading even before an `=`, where it ends in a refusal for writing `(y) = 1`, so this does too.
    fn signature(&mut self, owes_body: bool, below: &Below) -> Result<Signature<'text>, Refusal>
/*@ 
        requires
            old(self).well(),
        ensures
            keeps_on(*old(self), *final(self)),
        decreases
            below.levels(), 2nat,
     @*/ {
        let open = self.position;
        let mut parameters = Vec::new();
        if self.kind() == TokenKind::LeftParen {
            let shape = self.parameter_shape(open);
            if shape == ParameterShape::Annotated {
                return self.annotated_signature(owes_body, below);
            }
            if shape == ParameterShape::Plain && self.goes_on(open, owes_body) {
                self.advance();
                if !self.accept(TokenKind::RightParen) {
                    parameters = self.binders_until_close(true)?;
                }
            }
        }
        let mut annotation = None;
        if self.accept(TokenKind::Colon) {
            annotation = Some(self.type_expression(TypeBinding::Any, owes_body, below.child())?);
        }
        Ok(Signature::Plain { parameters, annotation })
    }

    fn annotated_signature(&mut self, owes_body: bool, below: &Below) -> Result<Signature<'text>, Refusal>
/*@ 
        requires
            old(self).well(),
        ensures
            keeps_on(*old(self), *final(self)),
        decreases
            below.levels(), 1nat,
     @*/ {
        self.require(TokenKind::LeftParen)?;
        let parameters = self.items_until(
            TokenKind::RightParen,
            true,
            |parser: &mut Self| -> Result<AnnotatedParameter<'text>, Refusal> /*@ named out @*/
            /*@ requires old(parser).well(), ensures keeps_on(*old(parser), *final(parser)), @*/
            {
                let binder = parser.binder()?;
                parser.require(TokenKind::Colon)?;
                let annotation = parser.type_expression(TypeBinding::Any, false, below.child())?;
                Ok(AnnotatedParameter { binder, annotation })
            },
        )?;
        self.require(TokenKind::Colon)?;
        let result = self.type_expression(TypeBinding::Any, owes_body, below.child())?;
        Ok(Signature::Annotated { parameters, result })
    }

    // ---- expressions ----

    /// Definitions and then the body they owe, however many: `val a = 1 val b = 2 a + b`. See the top of
    /// this file for what happens at a dead end.
    fn definitions_then_body(&mut self, follow: Follow, depth: DepthLeft) -> Result<ExprKind<'text>, Refusal>
/*@
        requires
            old(self).well(),
        ensures
            keeps_on(*old(self), *final(self)),
        decreases
            depth.levels(), 0nat,
    @*/ {
        /*@ let ghost levels = depth.levels(); @*/
        let below = match depth.deeper() {
            Ok(below) => below,
            Err(reached) => return Err(self.too_deep(reached)),
        };
        let since = self.decisions.len();
        let owing = Follow {
            owes_body: true,
            ..follow
        };
        let mut definitions = Vec::new();
        let mut starts: Vec<Start> = Vec::new();
        /*@ let ghost entered_at = self.position; @*/
        loop
        /*@
            invariant
                keeps_on(*old(self), *self),
                self.position >= entered_at,
                entered_at == old(self).position,
                all_start_from(starts@, entered_at),
                below.levels() + 1 == levels,
                levels == depth.levels(),
            decreases
                self.readings_left, self.left(),
        @*/
        {
            starts.push(self.start());
            let dead = match self.definition(owing, below.child()) {
                Ok(definition) => {
                    definitions.push(definition);
                    if starts_definition(self.kind()) {
                        continue;
                    }
                    match self.expression(Binding::Any, follow, below.child()) {
                        Ok(_) if !follow.owes_body && !follow.ended_by(self.kind()) => {
                            self.unexpected(Wanted::EndOfExpression)
                        }
                        Ok(body) => {
                            if !follow.owes_body && follow.place == Place::Brackets {
                                self.decisions.truncate(since);
                            }
                            let body = Box::new(body);
                            return Ok(ExprKind::Let { definitions, body });
                        }
                        Err(dead) => dead,
                    }
                }
                Err(dead) => dead,
            };
            /*@ let ghost held = starts@; @*/
            self.read_again(dead, since, &mut starts, &mut definitions)?;
            /*@
            proof {
                let at = choose|at: int| 0 <= at < held.len() && self.position == #[trigger] held[at].position;
                assert(held[at].position >= entered_at);
                assert forall|at: int| 0 <= at < starts@.len() implies starts@[at].position >= entered_at by {
                    assert(starts@[at] == held[at]);
                }
            }
            @*/
        }
    }

    /// Does `{` at this token open a record?
    fn opens_record(&self, open: usize) -> bool
/*@ requires self.well(), @*/ {
        let first = after(open);
        if self.kind_at(first) == TokenKind::Spread {
            return true;
        }
        if self.kind_at(first) == TokenKind::Hole {
            return false;
        }
        match self.binder_end(first) {
            Some(end) => self.kind_at(end) == TokenKind::Colon,
            None => false,
        }
    }

    /// One expression, and the operators that go on from it as far as `floor` lets them. A chain such as
    /// `a.b.c` spends a level per link, so the tree stays shallow.
    fn expression(&mut self, floor: Binding, follow: Follow, depth: DepthLeft) -> Result<Expr<'text>, Refusal>
/*@
        requires
            old(self).well(),
        ensures
            keeps_on(*old(self), *final(self)),
        decreases
            depth.levels(), 0nat,
    @*/ {
        /*@ let ghost levels = depth.levels(); @*/
        let below = match depth.deeper() {
            Ok(below) => below,
            Err(reached) => return Err(self.too_deep(reached)),
        };
        let start = self.token().start;
        let kind = self.primary(follow, below.child())?;
        let mut left = Expr {
            kind,
            span: self.span_from(start),
        };
        let mut spine = below;
        loop
        /*@
            invariant
                keeps_on(*old(self), *self),
                spine.levels() < levels,
                levels == depth.levels(),
            ensures
                keeps_on(*old(self), *self),
            decreases
                spine.levels(),
        @*/
        {
            let at = self.position;
            let here = self.kind();
            let kind = if here == TokenKind::Dot {
                self.advance();
                let name = self.operator_name()?;
                let open = self.position;
                if self.kind() == TokenKind::LeftParen && self.goes_on(open, follow.owes_body) {
                    self.advance();
                    let mut arguments = Vec::new();
                    if !self.accept(TokenKind::RightParen) {
                        arguments = self.method_arguments(spine.child())?;
                    }
                    ExprKind::MethodCall {
                        receiver: Box::new(left),
                        operator: name,
                        arguments,
                    }
                } else {
                    let item = match name.as_plain() {
                        Some(plain) => tuple_item(self.text.as_bytes(), plain.span.start, plain.span.end),
                        None => None,
                    };
                    match item {
                        Some(item) => ExprKind::TupleItem {
                            tuple: Box::new(left),
                            item,
                        },
                        None => ExprKind::Field {
                            record: Box::new(left),
                            field: name,
                        },
                    }
                }
            } else if here == TokenKind::LeftBracket {
                let group = self.token().group;
                let is_empty = self.next_kind() == TokenKind::RightBracket;
                if group.commas > 0 || is_empty || !self.goes_on(at, follow.owes_body) {
                    break;
                }
                self.advance();
                let index = self.expression(Binding::Any, Follow::BRACKETS, spine.child())?;
                self.require(TokenKind::RightBracket)?;
                ExprKind::Index {
                    list: Box::new(left),
                    index: Box::new(index),
                }
            } else if here == TokenKind::Equal {
                if holds_less(Binding::SingleEqual, floor) {
                    break;
                }
                self.fault(self.position, ParseErrorKind::SingleEqualInExpression);
                self.advance();
                let right = self.expression(Binding::Comparison, follow, spine.child())?;
                ExprKind::Binary {
                    operator: BinaryOperator::Equal,
                    left: Box::new(left),
                    right: Box::new(right),
                }
            } else {
                let Some((operator, holds, right_floor)) = infix(here) else {
                    break;
                };
                if holds_less(holds, floor) {
                    break;
                }
                // Each of these can also open a body: `-a`, `and { a }`, `iff(a, b)`, `and` read as a name.
                let opens_too = matches!(
                    here,
                    TokenKind::Minus
                        | TokenKind::And
                        | TokenKind::Or
                        | TokenKind::Iff
                        | TokenKind::Implies
                        | TokenKind::LeadsTo
                );
                if opens_too && !self.goes_on(at, follow.owes_body) {
                    break;
                }
                self.advance();
                let right = self.expression(right_floor, follow, spine.child())?;
                ExprKind::Binary {
                    operator,
                    left: Box::new(left),
                    right: Box::new(right),
                }
            };
            left = Expr {
                kind,
                span: self.span_from(start),
            };
            spine = match spine.child().deeper() {
                Ok(below) => below,
                Err(reached) => return Err(self.too_deep(reached)),
            };
        }
        Ok(left)
    }

    /// A method call's arguments, up to the parenthesis that closes them, which is taken too.
    fn method_arguments(&mut self, depth: DepthLeft) -> Result<Vec<Expr<'text>>, Refusal>
/*@
        requires
            old(self).well(),
        ensures
            keeps_on(*old(self), *final(self)),
        decreases
            depth.levels(), 0nat,
    @*/ {
        let below = match depth.deeper() {
            Ok(below) => below,
            Err(reached) => return Err(self.too_deep(reached)),
        };
        self.items_until(
            TokenKind::RightParen,
            false,
            |parser: &mut Self| -> Result<Expr<'text>, Refusal> /*@ named out @*/
            /*@ requires old(parser).well(), ensures keeps_on(*old(parser), *final(parser)), @*/
            {
                parser.expression(Binding::Any, Follow::BRACKETS, below.child())
            },
        )
    }

    fn string_literal(&self, token: Token) -> StringLiteral<'text> {
        let quoted = self.text_of(token);
        StringLiteral {
            text: self.spelling.inside_quotes(quoted),
            span: Span {
                start: token.start,
                end: token.end,
            },
        }
    }

    fn integer(&self, token: Token) -> IntegerLiteral<'text> {
        let written = self.text_of(token);
        match self.spelling.hexadecimal_digits(written) {
            Some(digits) => IntegerLiteral {
                radix: Radix::Hexadecimal,
                written: digits,
            },
            None => IntegerLiteral {
                radix: Radix::Decimal,
                written,
            },
        }
    }

    /// `x => e`, or `(x, y) => e`, whose parameters and arrow the caller has found by looking ahead.
    fn lambda_body(&mut self, follow: Follow, depth: DepthLeft) -> Result<Box<Expr<'text>>, Refusal>
/*@
        requires
            old(self).well(),
        ensures
            keeps_on(*old(self), *final(self)),
        decreases
            depth.levels(), 0nat,
    @*/ {
        let below = match depth.deeper() {
            Ok(below) => below,
            Err(reached) => return Err(self.too_deep(reached)),
        };
        self.require(TokenKind::FatArrow)?;
        Ok(Box::new(self.expression(Binding::Any, follow, below.child())?))
    }

    /// The expression that starts here, before any operator goes on from it. Each form that holds more expressions
    /// is read by a function of its own, so that reading one nested in another holds on the stack only the frames of
    /// the forms it is in: one function holding every form's locals made a level of `f(f(...))` cost more stack than
    /// `RECURSION` is sized for.
    fn primary(&mut self, follow: Follow, depth: DepthLeft) -> Result<ExprKind<'text>, Refusal>
/*@
        requires
            old(self).well(),
        ensures
            keeps_on(*old(self), *final(self)),
        decreases
            depth.levels(), 0nat,
    @*/ {
        let below = match depth.deeper() {
            Ok(below) => below,
            Err(reached) => return Err(self.too_deep(reached)),
        };
        let token = self.token();
        let here = token.kind;
        let next = self.next_kind();
        // Quint's grammar lists `match(a)` first, then the match, then `match` as a name, and refuses the first
        // and the last for using the word. Before a `{` only a body could make the first stand.
        let mut reads_match = false;
        let mut may_call = true;
        if here == TokenKind::Match {
            let no_brace_after_call = match self.token_at(after(self.position)).group.close {
                Some(close) => self.kind_at(after(close)) != TokenKind::LeftBrace,
                None => true,
            };
            let call_first = next == TokenKind::LeftParen && (follow.owes_body || no_brace_after_call);
            let readings_before: usize = if call_first { 1 } else { 0 };
            let taken = self.reading(self.position, readings_before.saturating_add(1));
            reads_match = taken == readings_before;
            may_call = call_first && taken == 0;
        }
        if here == TokenKind::Integer {
            self.advance();
            Ok(ExprKind::Integer(self.integer(token)))
        } else if here == TokenKind::Boolean {
            self.advance();
            Ok(ExprKind::Boolean(self.text_of(token) == "true"))
        } else if here == TokenKind::Text {
            self.advance();
            Ok(ExprKind::Text(self.string_literal(token)))
        } else if here == TokenKind::Minus {
            self.advance();
            let operand = self.expression(Binding::Negation, follow, below.child())?;
            Ok(ExprKind::Negate(Box::new(operand)))
        } else if matches!(here, TokenKind::All | TokenKind::Any) {
            self.advance();
            self.require(TokenKind::LeftBrace)?;
            self.block(here, below)
        } else if matches!(here, TokenKind::And | TokenKind::Or)
            && next == TokenKind::LeftBrace
            && self.goes_on(after(self.position), follow.owes_body)
        {
            self.advance();
            self.advance();
            self.block(here, below)
        } else if here == TokenKind::If {
            self.if_chain(follow, below)
        } else if reads_match {
            self.match_expression(below)
        } else if here == TokenKind::LeftParen {
            self.parenthesized(follow, below)
        } else if here == TokenKind::LeftBrace {
            self.braced(below)
        } else if here == TokenKind::LeftBracket {
            self.list(below)
        } else if here == TokenKind::Hole && next == TokenKind::FatArrow {
            let parameter = self.binder()?;
            let body = self.lambda_body(follow, below.child())?;
            Ok(ExprKind::Lambda {
                parameters: vec![parameter],
                body,
            })
        } else if starts_definition(here) {
            self.definitions_then_body(follow, below.child())
        } else if is_name(here) || is_reserved(here) {
            self.named(follow, below, may_call)
        } else {
            Err(self.unexpected(Wanted::Expression))
        }
    }

    /// The items of `all`, `any`, `and` or `or` after its `{`, up to the `}` that closes them, which is taken too.
    fn block(&mut self, word: TokenKind, below: Below) -> Result<ExprKind<'text>, Refusal>
/*@
        requires
            old(self).well(),
        ensures
            keeps_on(*old(self), *final(self)),
        decreases
            below.levels(), 1nat,
    @*/ {
        let any_expression = |parser: &mut Self| -> Result<Expr<'text>, Refusal> /*@ named out @*/
        /*@ requires old(parser).well(), ensures keeps_on(*old(parser), *final(parser)), @*/
        {
            parser.expression(Binding::Any, Follow::BRACKETS, below.child())
        };
        let items = self.items_until(TokenKind::RightBrace, true, any_expression)?;
        Ok(if word == TokenKind::All {
            ExprKind::All(items)
        } else if word == TokenKind::Any {
            ExprKind::Any(items)
        } else if word == TokenKind::And {
            ExprKind::AndBlock(items)
        } else {
            ExprKind::OrBlock(items)
        })
    }

    /// `if (a) b else if (c) d else e`, from its first `if`.
    fn if_chain(&mut self, follow: Follow, below: Below) -> Result<ExprKind<'text>, Refusal>
/*@
        requires
            old(self).well(),
        ensures
            keeps_on(*old(self), *final(self)),
        decreases
            below.levels(), 1nat,
    @*/ {
        /*@ let ghost levels = below.levels(); @*/
        let mut branches = Vec::new();
        loop
        /*@
            invariant
                keeps_on(*old(self), *self),
                levels == below.levels(),
            ensures
                keeps_on(*old(self), *self),
            decreases
                self.left(),
        @*/
        {
            self.require(TokenKind::If)?;
            self.require(TokenKind::LeftParen)?;
            let condition = self.expression(Binding::Any, Follow::BRACKETS, below.child())?;
            self.require(TokenKind::RightParen)?;
            let then = self.expression(Binding::Any, Follow::BRACKETS, below.child())?;
            self.require(TokenKind::Else)?;
            branches.push(IfBranch { condition, then });
            if self.kind() != TokenKind::If {
                break;
            }
        }
        let otherwise = Box::new(self.expression(Binding::Any, follow, below.child())?);
        Ok(ExprKind::If { branches, otherwise })
    }

    /// `match a { | p => b }`, from its `match`.
    fn match_expression(&mut self, below: Below) -> Result<ExprKind<'text>, Refusal>
/*@
        requires
            old(self).well(),
        ensures
            keeps_on(*old(self), *final(self)),
        decreases
            below.levels(), 1nat,
    @*/ {
        /*@ let ghost levels = below.levels(); @*/
        self.advance();
        let scrutinee = Box::new(self.expression(Binding::Any, Follow::SCRUTINEE, below.child())?);
        self.require(TokenKind::LeftBrace)?;
        self.accept(TokenKind::Pipe);
        let mut arms = Vec::new();
        loop
        /*@
            invariant
                keeps_on(*old(self), *self),
                levels == below.levels(),
            ensures
                keeps_on(*old(self), *self),
            decreases
                self.left(),
        @*/
        {
            let pattern = self.arm_pattern()?;
            self.require(TokenKind::FatArrow)?;
            let body = self.expression(Binding::Any, Follow::BRACKETS, below.child())?;
            arms.push(MatchArm { pattern, body });
            if !self.accept(TokenKind::Pipe) {
                break;
            }
        }
        self.require(TokenKind::RightBrace)?;
        Ok(ExprKind::Match { scrutinee, arms })
    }

    /// What a `(` opens here: a lambda's parameters, the unit, an expression in parentheses or a tuple.
    fn parenthesized(&mut self, follow: Follow, below: Below) -> Result<ExprKind<'text>, Refusal>
/*@
        requires
            old(self).well(),
        ensures
            keeps_on(*old(self), *final(self)),
        decreases
            below.levels(), 1nat,
    @*/ {
        let token = self.token();
        let group = token.group;
        let after_close = match group.close {
            Some(close) => self.kind_at(after(close)),
            None => TokenKind::End,
        };
        if after_close == TokenKind::FatArrow {
            let open = self.position;
            if self.holds_only_binders(open) {
                self.advance();
                let parameters = self.binders_until_close(false)?;
                let body = self.lambda_body(follow, below.child())?;
                return Ok(ExprKind::Lambda { parameters, body });
            }
            let inner = self.token_at(after(open)).group;
            let inner_is_all = match inner.close {
                Some(close) => after(close) == group.close.unwrap_or(0),
                None => false,
            };
            if self.kind_at(after(open)) == TokenKind::LeftParen
                && inner_is_all
                && inner.commas > 0
                && self.holds_only_binders(after(open))
            {
                self.advance();
                self.advance();
                let parameters = self.binders_until_close(false)?;
                self.require(TokenKind::RightParen)?;
                let body = self.lambda_body(follow, below.child())?;
                return Ok(ExprKind::TupleLambda { parameters, body });
            }
        }
        let any_expression = |parser: &mut Self| -> Result<Expr<'text>, Refusal> /*@ named out @*/
        /*@ requires old(parser).well(), ensures keeps_on(*old(parser), *final(parser)), @*/
        {
            parser.expression(Binding::Any, Follow::BRACKETS, below.child())
        };
        self.advance();
        if self.accept(TokenKind::RightParen) {
            return Ok(ExprKind::Unit);
        }
        let first = self.expression(Binding::Any, Follow::BRACKETS, below.child())?;
        if self.accept(TokenKind::RightParen) {
            return Ok(first.kind);
        }
        self.require(TokenKind::Comma)?;
        let mut items = self.items_until(TokenKind::RightParen, true, any_expression)?;
        items.insert(0, first);
        Ok(ExprKind::Tuple(items))
    }

    /// What a `{` opens here: a record, or an expression in braces.
    fn braced(&mut self, below: Below) -> Result<ExprKind<'text>, Refusal>
/*@
        requires
            old(self).well(),
        ensures
            keeps_on(*old(self), *final(self)),
        decreases
            below.levels(), 1nat,
    @*/ {
        /*@ let ghost levels = below.levels(); @*/
        let is_record = self.opens_record(self.position);
        self.advance();
        if !is_record {
            let inner = self.expression(Binding::Any, Follow::BRACKETS, below.child())?;
            self.require(TokenKind::RightBrace)?;
            return Ok(inner.kind);
        }
        let mut spread = None;
        let mut fields = Vec::new();
        let mut seen: BTreeSet<&'text str> = BTreeSet::new();
        loop
        /*@
            invariant
                keeps_on(*old(self), *self),
                levels == below.levels(),
            ensures
                keeps_on(*old(self), *self),
            decreases
                self.left(),
        @*/
        {
            let at = self.position;
            if self.accept(TokenKind::Spread) {
                let value = self.expression(Binding::Any, Follow::BRACKETS, below.child())?;
                if spread.is_some() {
                    self.fault(at, ParseErrorKind::SecondSpread);
                }
                spread = Some(Box::new(value));
            } else {
                let label = self.plain_name()?;
                self.require(TokenKind::Colon)?;
                let value = self.expression(Binding::Any, Follow::BRACKETS, below.child())?;
                if !seen.insert(label.text) {
                    self.fault(at, ParseErrorKind::RepeatedField);
                }
                fields.push(RecordField { label, value });
            }
            if self.accept(TokenKind::RightBrace) {
                break;
            }
            self.require(TokenKind::Comma)?;
            if self.accept(TokenKind::RightBrace) {
                break;
            }
        }
        Ok(ExprKind::Record { spread, fields })
    }

    /// A list, from its `[`.
    fn list(&mut self, below: Below) -> Result<ExprKind<'text>, Refusal>
/*@
        requires
            old(self).well(),
        ensures
            keeps_on(*old(self), *final(self)),
        decreases
            below.levels(), 1nat,
    @*/ {
        let any_expression = |parser: &mut Self| -> Result<Expr<'text>, Refusal> /*@ named out @*/
        /*@ requires old(parser).well(), ensures keeps_on(*old(parser), *final(parser)), @*/
        {
            parser.expression(Binding::Any, Follow::BRACKETS, below.child())
        };
        self.advance();
        if self.accept_empty(TokenKind::RightBracket) {
            return Ok(ExprKind::List(Vec::new()));
        }
        match self.items_until(TokenKind::RightBracket, true, any_expression) {
            Ok(items) => Ok(ExprKind::List(items)),
            Err(why) => Err(why),
        }
    }

    /// What a name starts here: a call, a lambda, an assignment, or the name.
    fn named(&mut self, follow: Follow, below: Below, may_call: bool) -> Result<ExprKind<'text>, Refusal>
/*@
        requires
            old(self).well(),
        ensures
            keeps_on(*old(self), *final(self)),
        decreases
            below.levels(), 1nat,
    @*/ {
        let any_expression = |parser: &mut Self| -> Result<Expr<'text>, Refusal> /*@ named out @*/
        /*@ requires old(parser).well(), ensures keeps_on(*old(parser), *final(parser)), @*/
        {
            parser.expression(Binding::Any, Follow::BRACKETS, below.child())
        };
        let here = self.kind();
        // `and(a)` is a call to the operator. Read as a name, as `and` is before a body, it is refused.
        let is_operator = matches!(
            here,
            TokenKind::And | TokenKind::Or | TokenKind::Iff | TokenKind::Implies | TokenKind::LeadsTo
        );
        if is_operator
            && self.next_kind() == TokenKind::LeftParen
            && self.goes_on(after(self.position), follow.owes_body)
        {
            let operator = self.operator_name()?;
            return self.call_expression(operator, any_expression);
        }
        let name = self.qualified_name()?;
        let next = self.kind();
        if next == TokenKind::FatArrow {
            let body = self.lambda_body(follow, below.child())?;
            Ok(ExprKind::Lambda {
                parameters: vec![Binder::Named(name)],
                body,
            })
        } else if next == TokenKind::Prime {
            self.advance();
            self.require(TokenKind::Equal)?;
            let value = Box::new(self.expression(Binding::Comparison, follow, below.child())?);
            Ok(ExprKind::Assign { variable: name, value })
        } else if may_call && next == TokenKind::LeftParen && self.goes_on(self.position, follow.owes_body) {
            self.call_expression(name, any_expression)
        } else {
            Ok(ExprKind::Name(name))
        }
    }

    /// `(a, b)` after an operator's name.
    fn call_expression<I: FnMut(&mut Self) -> Result<Expr<'text>, Refusal>>(
        &mut self,
        operator: QualifiedName<'text>,
        item: I,
    ) -> Result<ExprKind<'text>, Refusal>
/*@
        requires
            old(self).well(),
            forall|parser: &mut Self| (*parser).well() ==> item.requires((parser,)),
            forall|parser: &mut Self, out: Result<Expr<'text>, Refusal>|
                item.ensures((parser,), out) ==> keeps_on(*parser, *final(parser)),
        ensures
            keeps_on(*old(self), *final(self)),
    @*/ {
        self.require(TokenKind::LeftParen)?;
        let arguments = if self.accept_empty(TokenKind::RightParen) {
            Vec::new()
        } else {
            self.items_until(TokenKind::RightParen, true, item)?
        };
        Ok(ExprKind::Call { operator, arguments })
    }

    fn arm_pattern(&mut self) -> Result<ArmPattern<'text>, Refusal>
/*@ requires old(self).well(), ensures keeps_on(*old(self), *final(self)), @*/ {
        let token = self.token();
        if self.accept(TokenKind::Hole) {
            return Ok(ArmPattern::Wildcard(Span {
                start: token.start,
                end: token.end,
            }));
        }
        let label = self.plain_name()?;
        let mut payload = ArmPayload::None;
        if self.accept(TokenKind::LeftParen) {
            let inside = self.token();
            payload = if self.accept(TokenKind::Hole) {
                ArmPayload::Hole(Span {
                    start: inside.start,
                    end: inside.end,
                })
            } else {
                ArmPayload::Named(self.plain_name()?)
            };
            self.require(TokenKind::RightParen)?;
        }
        Ok(ArmPattern::Variant { label, payload })
    }
}

/*@ } @*/

impl<'text> Spelling<'text> for OfTheFile {
    fn slice(&self, text: &'text str, start: usize, end: usize) -> &'text str {
        text.get(start..end).unwrap_or_default()
    }

    fn without_newline(&self, line: &'text str) -> &'text str {
        line.strip_suffix('\n').unwrap_or(line)
    }

    fn inside_quotes(&self, quoted: &'text str) -> &'text str {
        let inside = quoted.strip_prefix('"').and_then(|rest| rest.strip_suffix('"'));
        inside.unwrap_or_default()
    }

    fn hexadecimal_digits(&self, written: &'text str) -> Option<&'text str> {
        written.strip_prefix("0x")
    }

    fn forget_taken_from(&self, taken: &mut BTreeMap<usize, usize>, from: usize) {
        taken.split_off(&from);
    }

    fn first_unbound(&self, parameters: &[Name<'text>], variables: &[(Name<'text>, usize)]) -> Option<usize> {
        let declared: BTreeSet<&str> = parameters.iter().map(|name| name.text).collect();
        let (_, token) = variables.iter().find(|(name, _)| !declared.contains(name.text))?;
        Some(*token)
    }

    fn past_reading_again(&self, reads: u64, tokens: usize) -> Option<LimitReached> {
        let read = u64::try_from(tokens).unwrap_or(u64::MAX);
        QUINT_TOKENS_READ_AGAIN.within(Count(reads.saturating_sub(read))).err()
    }

    fn readings_allowed(&self) -> u64 {
        QUINT_TOKENS_READ_AGAIN.value().0
    }
}
