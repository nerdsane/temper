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
/*@ use crate::lexer::{brackets_close, ends_with_its_end, file_reads_as, joined, kinds_of, letters_refuse, no_bracket, nothing_bracketed, pairs, well_bracketed, wrapped}; @*/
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
/// It counts the steps down the list to the loosest, so that no rank is a number of its own.
fn rank_of(binding: Binding) -> u8 /*@ named rank @*/
/*@ ensures rank == tightness(binding), @*/
{
    let mut rank = 0_u8;
    let mut at = binding;
    loop
    /*@ invariant rank as int + tightness(at) == tightness(binding), decreases tightness(at), @*/
    {
        at = match at {
            Binding::Any => return rank,
            Binding::Pair => Binding::Any,
            Binding::Implies => Binding::Pair,
            Binding::LeadsTo => Binding::Implies,
            Binding::Iff => Binding::LeadsTo,
            Binding::Or => Binding::Iff,
            Binding::And => Binding::Or,
            Binding::SingleEqual => Binding::And,
            Binding::Comparison => Binding::SingleEqual,
            Binding::Sum => Binding::Comparison,
            Binding::Product => Binding::Sum,
            Binding::Negation => Binding::Product,
            Binding::Power => Binding::Negation,
        };
        rank = rank.wrapping_add(1);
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
    let mut rank = 0_u8;
    let mut at = binding;
    loop
    /*@ invariant rank as int + type_tightness(at) == type_tightness(binding), decreases type_tightness(at), @*/
    {
        at = match at {
            TypeBinding::Any => return rank,
            TypeBinding::Operator => TypeBinding::Any,
            TypeBinding::Function => TypeBinding::Operator,
        };
        rank = rank.wrapping_add(1);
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

// ---- types, where no body is owed ----
//
// Quint's `type` rule lists its readings in this order: `(...) => T`, `Set[T]`, `List[T]`, `()`, a tuple, a record,
// `int`, `str`, `bool`, a type variable, a qualified name, `(T)`, `T[...]`, and `T(...)`, which it reads and complains
// of; then `->` and `=>` go on from a type as far as their precedence lets them. Where a reading listed earlier reads
// the same tokens a later one never stands, which these say by what may come after the later one: a parenthesis that
// is not the operator's only where no `=>` comes after its `)`, and a type variable or a qualified name alone only
// where no `(` or `[` comes after it, as where no body is owed nothing that comes after a type opens with either.

/// The bytes from the token at `start` to the one before `end`.
spec fn span_over(tokens: Seq<Token>, start: int, end: int) -> Span {
    Span { start: tokens[start].start, end: tokens[end - 1].end }
}

/// How tightly `->` and `=>` hold.
spec fn type_link(kind: TokenKind) -> Option<TypeBinding> {
    if kind == TokenKind::Arrow {
        Some(TypeBinding::Function)
    } else if kind == TokenKind::FatArrow {
        Some(TypeBinding::Operator)
    } else {
        None
    }
}

/// A type asked for `floor` goes on at this token: `type '->' type` where `{precpred(16)}` lets it, and
/// `type '=>' type` where `{precpred(15)}` does.
spec fn type_goes_on_at(tokens: Seq<Token>, floor: TypeBinding, at: int) -> bool {
    match type_link(kind_in(tokens, at)) {
        Some(holds) => type_tightness(holds) >= type_tightness(floor),
        None => false,
    }
}

/// `type`, asked for `floor`, read from `start` to `end`, and stopping where the grammar does.
spec fn type_reads(tokens: Seq<Token>, floor: TypeBinding, start: int, end: int, read: Type) -> bool
    decreases end - start, 4nat,
{
    type_chain_reads(tokens, floor, start, end, read) && !type_goes_on_at(tokens, floor, end)
}

/// A type and the links after it as far as `end`: a reading of the first, or a link of what comes before it to the
/// type after it, by `->` or `=>`, where the floor lets that go on.
spec fn type_chain_reads(tokens: Seq<Token>, floor: TypeBinding, start: int, end: int, read: Type) -> bool
    decreases end - start, 3nat,
{
    ||| primary_type_reads(tokens, start, end, read)
    ||| 0 <= start < end <= tokens.len() && read.span == span_over(tokens, start, end) && match read.kind {
        TypeKind::Function { argument, result } => exists|link: int| start < link < end
            && #[trigger] kind_in(tokens, link) == TokenKind::Arrow
            && type_tightness(TypeBinding::Function) >= type_tightness(floor)
            && type_chain_reads(tokens, floor, start, link, *argument)
            && type_reads(tokens, TypeBinding::Function, link + 1, end, *result),
        TypeKind::Operator { arguments, result } => arguments@.len() == 1 && exists|link: int| start < link < end
            && #[trigger] kind_in(tokens, link) == TokenKind::FatArrow
            && type_tightness(TypeBinding::Operator) >= type_tightness(floor)
            && type_chain_reads(tokens, floor, start, link, arguments@[0])
            && type_reads(tokens, TypeBinding::Operator, link + 1, end, *result),
        _ => false,
    }
}

/// One of the readings before any link.
spec fn primary_type_reads(tokens: Seq<Token>, start: int, end: int, read: Type) -> bool
    decreases end - start, 2nat,
{
    &&& 0 <= start < end <= tokens.len()
    &&& read.span == span_over(tokens, start, end)
    &&& primary_type_kind_reads(tokens, start, end, read.kind)
}

spec fn primary_type_kind_reads(tokens: Seq<Token>, start: int, end: int, kind: TypeKind) -> bool
    decreases end - start, 1nat,
{
    let first = kind_in(tokens, start);
    if !(0 <= start < end) {
        false
    } else {
        ||| first == TokenKind::IntType && end == start + 1 && kind is Int
        ||| first == TokenKind::StrType && end == start + 1 && kind is Str
        ||| first == TokenKind::BoolType && end == start + 1 && kind is Bool
        ||| first == TokenKind::LeftParen && parenthesized_type_reads(tokens, start, end, kind)
        ||| first == TokenKind::LeftBrace && record_type_reads(tokens, start, end, kind)
        ||| (name_kind(first) || reserved_kind(first)) && named_type_reads(tokens, start, end, kind)
    }
}

/// What a `(` at `start` opens: `'(' (type (',' type)*)? ','? ')' '=>' type`, or else, where no `=>` comes after
/// its `)`, `()`, a tuple `'(' type ',' type (',' type)* ','? ')'` or one type in parentheses, which is that type.
spec fn parenthesized_type_reads(tokens: Seq<Token>, start: int, end: int, kind: TypeKind) -> bool
    decreases end - start, 0nat,
{
    if !(0 <= start && start + 1 < end) {
        false
    } else {
        ||| match kind {
            TypeKind::Operator { arguments, result } => exists|close: int| start < close && close + 1 < end
                && #[trigger] kind_in(tokens, close) == TokenKind::RightParen
                && kind_in(tokens, close + 1) == TokenKind::FatArrow
                && operator_arguments_read(tokens, start, close, arguments@)
                && type_reads(tokens, TypeBinding::Any, close + 2, end, *result),
            _ => false,
        }
        ||| kind_in(tokens, end - 1) == TokenKind::RightParen && kind_in(tokens, end) != TokenKind::FatArrow && {
            ||| kind is Unit && end == start + 2
            ||| kind matches TypeKind::Tuple(items) && items@.len() >= 2 && types_listed(tokens, start, end - 1, items@, true)
            ||| type_reads(tokens, TypeBinding::Any, start + 1, end - 1, Type { kind, span: span_over(tokens, start + 1, end - 1) })
        }
    }
}

/// An operator type's arguments between its parentheses: `(type (',' type)*)? ','?`.
spec fn operator_arguments_read(tokens: Seq<Token>, open: int, close: int, arguments: Seq<Type>) -> bool
    decreases close - open, 7nat,
{
    ||| arguments.len() == 0 && (close == open + 1 || close == open + 2 && kind_in(tokens, open + 1) == TokenKind::Comma)
    ||| arguments.len() > 0 && types_listed(tokens, open, close, arguments, true)
}

/// Between the bracket at `open` and the one at `close`, types with commas between them, and if `trailing` says so
/// perhaps a comma after the last: `type (',' type)*`, then `','?`.
spec fn types_listed(tokens: Seq<Token>, open: int, close: int, items: Seq<Type>, trailing: bool) -> bool
    decreases close - open, 6nat,
{
    ||| open < close && types_between(tokens, open + 1, close, items)
    ||| trailing && open + 1 < close && kind_in(tokens, close - 1) == TokenKind::Comma
        && types_between(tokens, open + 1, close - 1, items)
}

/// Types with commas between them from `start` to `end`.
spec fn types_between(tokens: Seq<Token>, start: int, end: int, items: Seq<Type>) -> bool
    decreases end - start, 5nat,
{
    if items.len() == 0 || !(start < end) {
        false
    } else if items.len() == 1 {
        type_reads(tokens, TypeBinding::Any, start, end, items[0])
    } else {
        exists|comma: int| start < comma < end && #[trigger] kind_in(tokens, comma) == TokenKind::Comma
            && types_between(tokens, start, comma, items.drop_last())
            && type_reads(tokens, TypeBinding::Any, comma + 1, end, items.last())
    }
}

/// `'{' row? '}'` from the `{` at `start`.
spec fn record_type_reads(tokens: Seq<Token>, start: int, end: int, kind: TypeKind) -> bool
    decreases end - start, 0nat,
{
    0 <= start && start + 1 < end && kind_in(tokens, end - 1) == TokenKind::RightBrace && match kind {
        TypeKind::Record(row) => row_reads(tokens, start, end - 1, row.fields@, row.rest),
        _ => false,
    }
}

/// Between the braces at `open` and `close`: nothing, `'|' identifier`, or fields with commas between them and then
/// a comma, `'|' identifier` or nothing.
spec fn row_reads(tokens: Seq<Token>, open: int, close: int, fields: Seq<RowField>, rest: Option<Name>) -> bool
    decreases close - open, 2nat,
{
    if !(open < close) {
        false
    } else {
        ||| fields.len() == 0 && rest is None && close == open + 1
        ||| fields.len() == 0 && close == open + 3 && kind_in(tokens, open + 1) == TokenKind::Pipe
            && (rest matches Some(variable) && identifier_reads(tokens, open + 2, variable))
        ||| fields.len() > 0 && rest is None && fields_between(tokens, open + 1, close, fields)
        ||| fields.len() > 0 && rest is None && open + 1 < close && kind_in(tokens, close - 1) == TokenKind::Comma
            && fields_between(tokens, open + 1, close - 1, fields)
        ||| fields.len() > 0 && open + 3 < close && kind_in(tokens, close - 2) == TokenKind::Pipe
            && fields_between(tokens, open + 1, close - 2, fields)
            && (rest matches Some(variable) && identifier_reads(tokens, close - 1, variable))
    }
}

/// Fields with commas between them from `start` to `end`.
spec fn fields_between(tokens: Seq<Token>, start: int, end: int, fields: Seq<RowField>) -> bool
    decreases end - start, 1nat,
{
    if fields.len() == 0 || !(start < end) {
        false
    } else if fields.len() == 1 {
        field_reads(tokens, start, end, fields[0])
    } else {
        exists|comma: int| start < comma < end && #[trigger] kind_in(tokens, comma) == TokenKind::Comma
            && fields_between(tokens, start, comma, fields.drop_last())
            && field_reads(tokens, comma + 1, end, fields.last())
    }
}

/// `rowLabel ':' type`, whose label is `simpleId`: a qualified name, complained of if it is qualified, whose first
/// part is the label.
spec fn field_reads(tokens: Seq<Token>, start: int, end: int, field: RowField) -> bool
    decreases end - start, 0nat,
{
    exists|label: QualifiedName| #[trigger] the_qualified_name(tokens, start, label) && field.label == label.first
        && start < qualified_end(start, label) < end
        && kind_in(tokens, qualified_end(start, label)) == TokenKind::Colon
        && type_reads(tokens, TypeBinding::Any, qualified_end(start, label) + 1, end, field.field_type)
}

/// What comes after a name that a type variable or a qualified name alone can't have after it.
spec fn goes_on_from_type_name(kind: TokenKind) -> bool {
    kind == TokenKind::DoubleColon || kind == TokenKind::LeftParen || kind == TokenKind::LeftBracket
}

/// A type that starts with a name: a type variable `LOW_ID`; a qualified name alone, which is not one; `Set[T]` or
/// `List[T]`; `T[...]`, but for those; or `T(...)`, read and complained of as the qualified name alone.
spec fn named_type_reads(tokens: Seq<Token>, start: int, end: int, kind: TypeKind) -> bool
    decreases end - start, 0nat,
{
    if !(0 <= start < end) {
        false
    } else {
        match kind {
            TypeKind::Variable(variable) => end == start + 1 && kind_in(tokens, start) == TokenKind::LowerName
                && identifier_reads(tokens, start, variable) && !goes_on_from_type_name(kind_in(tokens, end)),
            TypeKind::Named(name) => the_qualified_name(tokens, start, name) && {
                ||| end == qualified_end(start, name) && !goes_on_from_type_name(kind_in(tokens, end))
                    && !(kind_in(tokens, start) == TokenKind::LowerName && name.rest@.len() == 0)
                ||| kind_in(tokens, qualified_end(start, name)) == TokenKind::LeftParen
                    && kind_in(tokens, end - 1) == TokenKind::RightParen && start < qualified_end(start, name) < end - 1
                    && exists|arguments: Seq<Type>| 0 < #[trigger] arguments.len()
                        && types_listed(tokens, qualified_end(start, name), end - 1, arguments, false)
            },
            TypeKind::Set(element) => kind_in(tokens, start) == TokenKind::SetWord
                && kind_in(tokens, start + 1) == TokenKind::LeftBracket && kind_in(tokens, end - 1) == TokenKind::RightBracket
                && start + 2 < end - 1 && type_reads(tokens, TypeBinding::Any, start + 2, end - 1, *element),
            TypeKind::List(element) => kind_in(tokens, start) == TokenKind::ListWord
                && kind_in(tokens, start + 1) == TokenKind::LeftBracket && kind_in(tokens, end - 1) == TokenKind::RightBracket
                && start + 2 < end - 1 && type_reads(tokens, TypeBinding::Any, start + 2, end - 1, *element),
            TypeKind::Application { constructor, arguments } => the_qualified_name(tokens, start, constructor)
                && kind_in(tokens, qualified_end(start, constructor)) == TokenKind::LeftBracket
                && kind_in(tokens, end - 1) == TokenKind::RightBracket
                && qualified_end(start, constructor) < end - 1
                && types_listed(tokens, qualified_end(start, constructor), end - 1, arguments@, false)
                && !(arguments@.len() == 1 && constructor.rest@.len() == 0
                    && (kind_in(tokens, start) == TokenKind::SetWord || kind_in(tokens, start) == TokenKind::ListWord)),
            _ => false,
        }
    }
}

/// What the parser promises of a type it reads where no body is owed: the grammar's reading, which is well bracketed.
spec fn type_read(tokens: Seq<Token>, floor: TypeBinding, start: int, end: int, read: Type) -> bool {
    type_reads(tokens, floor, start, end, read) && well_bracketed(kinds_of(tokens), start, end)
}

// ---- one reading ----

/// Two types are the same tree but for the text of their names, which is the file's at each name's span: the same
/// forms, at the same spans.
spec fn same_type(one: Type, other: Type) -> bool
    decreases one,
{
    &&& one.span == other.span
    &&& match (one.kind, other.kind) {
        (TypeKind::Int, TypeKind::Int) => true,
        (TypeKind::Str, TypeKind::Str) => true,
        (TypeKind::Bool, TypeKind::Bool) => true,
        (TypeKind::Unit, TypeKind::Unit) => true,
        (TypeKind::Variable(a), TypeKind::Variable(b)) => a.span == b.span,
        (TypeKind::Named(a), TypeKind::Named(b)) => same_qualified_name(a, b),
        (TypeKind::Set(a), TypeKind::Set(b)) => same_type(*a, *b),
        (TypeKind::List(a), TypeKind::List(b)) => same_type(*a, *b),
        (TypeKind::Function { argument: a, result: r }, TypeKind::Function { argument: b, result: q }) =>
            same_type(*a, *b) && same_type(*r, *q),
        (TypeKind::Operator { arguments: a, result: r }, TypeKind::Operator { arguments: b, result: q }) =>
            a@.len() == b@.len() && (forall|item: int| 0 <= item < a@.len() ==> same_type(#[trigger] a@[item], b@[item]))
                && same_type(*r, *q),
        (TypeKind::Tuple(a), TypeKind::Tuple(b)) =>
            a@.len() == b@.len() && forall|item: int| 0 <= item < a@.len() ==> same_type(#[trigger] a@[item], b@[item]),
        (TypeKind::Record(a), TypeKind::Record(b)) => {
            &&& a.fields@.len() == b.fields@.len()
            &&& forall|field: int| 0 <= field < a.fields@.len() ==> (#[trigger] a.fields@[field]).label.span
                == b.fields@[field].label.span && same_type(a.fields@[field].field_type, b.fields@[field].field_type)
            &&& match (a.rest, b.rest) {
                (Some(x), Some(y)) => x.span == y.span,
                (None, None) => true,
                _ => false,
            }
        },
        (TypeKind::Application { constructor: c, arguments: a }, TypeKind::Application { constructor: d, arguments: b }) =>
            same_qualified_name(c, d) && a@.len() == b@.len()
                && forall|item: int| 0 <= item < a@.len() ==> same_type(#[trigger] a@[item], b@[item]),
        _ => false,
    }
}

/// A token a type can start with.
spec fn starts_a_type(kind: TokenKind) -> bool {
    kind == TokenKind::IntType || kind == TokenKind::StrType || kind == TokenKind::BoolType || kind == TokenKind::LeftParen
        || kind == TokenKind::LeftBrace || name_kind(kind) || reserved_kind(kind)
}

/// A chain of types starts with a reading before any link, and if it goes on, its first link comes right after
/// that reading, where the floor lets it go on.
proof fn chain_starts_with_a_primary(tokens: Seq<Token>, floor: TypeBinding, start: int, end: int, read: Type)
    requires
        type_chain_reads(tokens, floor, start, end, read),
    ensures
        exists|first_end: int, first: Type| #[trigger] primary_type_reads(tokens, start, first_end, first)
            && (first_end == end && first == read || first_end < end && type_goes_on_at(tokens, floor, first_end)),
        starts_a_type(kind_in(tokens, start)),
    decreases end - start,
{
    if primary_type_reads(tokens, start, end, read) {
        assert(primary_type_kind_reads(tokens, start, end, read.kind));
    } else {
        let argument = match read.kind {
            TypeKind::Function { argument, result: _ } => *argument,
            TypeKind::Operator { arguments, result: _ } => arguments@[0],
            _ => read,
        };
        let link = choose|link: int| start < link < end && #[trigger] kind_in(tokens, link) == match read.kind {
            TypeKind::Function { argument: _, result: _ } => TokenKind::Arrow,
            _ => TokenKind::FatArrow,
        } && type_chain_reads(tokens, floor, start, link, argument)
            && type_reads(tokens, match read.kind {
                TypeKind::Function { argument: _, result: _ } => TypeBinding::Function,
                _ => TypeBinding::Operator,
            }, link + 1, end, match read.kind {
                TypeKind::Function { argument: _, result } => *result,
                TypeKind::Operator { arguments: _, result } => *result,
                _ => read,
            });
        chain_starts_with_a_primary(tokens, floor, start, link, argument);
        let (first_end, first) = choose|first_end: int, first: Type| #[trigger] primary_type_reads(tokens, start, first_end, first)
            && (first_end == link && first == argument || first_end < link && type_goes_on_at(tokens, floor, first_end));
        if first_end == link {
            assert(type_goes_on_at(tokens, floor, link));
        }
        assert(primary_type_reads(tokens, start, first_end, first));
    }
}

/// What a link joins on to: a function's argument, or an operator's only one.
spec fn left_of(read: Type) -> Type {
    match read.kind {
        TypeKind::Function { argument, result: _ } => *argument,
        TypeKind::Operator { arguments, result: _ } => arguments@[0],
        _ => read,
    }
}

/// What a link holds after it: the result.
spec fn right_of(read: Type) -> Type {
    match read.kind {
        TypeKind::Function { argument: _, result } => *result,
        TypeKind::Operator { arguments: _, result } => *result,
        _ => read,
    }
}

/// How tightly the link a type is read by holds: `->` for a function, `=>` for an operator.
spec fn link_binding(read: Type) -> TypeBinding {
    match read.kind {
        TypeKind::Function { argument: _, result: _ } => TypeBinding::Function,
        _ => TypeBinding::Operator,
    }
}

/// A chain read to `end` whose last link is at `link`: a chain before it, and after it the type the link holds.
spec fn linked_at(tokens: Seq<Token>, floor: TypeBinding, start: int, link: int, end: int, read: Type) -> bool {
    &&& 0 <= start < link < end <= tokens.len()
    &&& read.span == span_over(tokens, start, end)
    &&& match read.kind {
        TypeKind::Function { argument, result } => kind_in(tokens, link) == TokenKind::Arrow
            && type_tightness(TypeBinding::Function) >= type_tightness(floor)
            && type_chain_reads(tokens, floor, start, link, *argument)
            && type_reads(tokens, TypeBinding::Function, link + 1, end, *result),
        TypeKind::Operator { arguments, result } => arguments@.len() == 1 && kind_in(tokens, link) == TokenKind::FatArrow
            && type_tightness(TypeBinding::Operator) >= type_tightness(floor)
            && type_chain_reads(tokens, floor, start, link, arguments@[0])
            && type_reads(tokens, TypeBinding::Operator, link + 1, end, *result),
        _ => false,
    }
}

/// `node`, read from `start` to `at`, is on the left spine of the chain `read` read to `end`: it is that chain, or is
/// on the spine of what the chain's last link joins on to.
spec fn on_spine(tokens: Seq<Token>, floor: TypeBinding, start: int, at: int, node: Type, end: int, read: Type) -> bool
    decreases end - at,
{
    if at == end {
        node == read
    } else {
        at < end && exists|link: int| at <= link < end && #[trigger] linked_at(tokens, floor, start, link, end, read)
            && on_spine(tokens, floor, start, at, node, link, left_of(read))
    }
}

/// A chain linked at `link`: its parts, and that the floor lets a chain go on there.
proof fn link_parts(tokens: Seq<Token>, floor: TypeBinding, start: int, link: int, end: int, read: Type)
    requires
        linked_at(tokens, floor, start, link, end, read),
    ensures
        type_chain_reads(tokens, floor, start, link, left_of(read)),
        type_reads(tokens, link_binding(read), link + 1, end, right_of(read)),
        type_link(kind_in(tokens, link)) == Some(link_binding(read)),
        type_goes_on_at(tokens, floor, link),
{
}

/// A chain that is no reading before any link has a last link.
proof fn chain_linked(tokens: Seq<Token>, floor: TypeBinding, start: int, end: int, read: Type) -> (link: int)
    requires
        type_chain_reads(tokens, floor, start, end, read),
        !primary_type_reads(tokens, start, end, read),
    ensures
        linked_at(tokens, floor, start, link, end, read),
{
    match read.kind {
        TypeKind::Function { argument, result } => choose|link: int| start < link < end
            && #[trigger] kind_in(tokens, link) == TokenKind::Arrow
            && type_tightness(TypeBinding::Function) >= type_tightness(floor)
            && type_chain_reads(tokens, floor, start, link, *argument)
            && type_reads(tokens, TypeBinding::Function, link + 1, end, *result),
        TypeKind::Operator { arguments, result } => choose|link: int| start < link < end
            && #[trigger] kind_in(tokens, link) == TokenKind::FatArrow
            && type_tightness(TypeBinding::Operator) >= type_tightness(floor)
            && type_chain_reads(tokens, floor, start, link, arguments@[0])
            && type_reads(tokens, TypeBinding::Operator, link + 1, end, *result),
        _ => 0,
    }
}

/// A chain's reading before any link is on its spine, at the bottom.
proof fn spine_bottom(tokens: Seq<Token>, floor: TypeBinding, start: int, end: int, read: Type) -> (bottom: (int, Type))
    requires
        type_chain_reads(tokens, floor, start, end, read),
    ensures
        start < bottom.0 <= end,
        primary_type_reads(tokens, start, bottom.0, bottom.1),
        on_spine(tokens, floor, start, bottom.0, bottom.1, end, read),
    decreases end - start,
{
    if primary_type_reads(tokens, start, end, read) {
        assert(on_spine(tokens, floor, start, end, read, end, read));
        (end, read)
    } else {
        let link = chain_linked(tokens, floor, start, end, read);
        link_parts(tokens, floor, start, link, end, read);
        let (at, bottom) = spine_bottom(tokens, floor, start, link, left_of(read));
        assert(on_spine(tokens, floor, start, at, bottom, end, read));
        (at, bottom)
    }
}

/// Above a node on a chain's spine short of its end, the next node up links it on, right after it.
proof fn spine_step<'t>(tokens: Seq<Token>, floor: TypeBinding, start: int, at: int, node: Type<'t>, end: int, read: Type<'t>) -> (next: (int, Type<'t>))
    requires
        on_spine(tokens, floor, start, at, node, end, read),
        at < end,
    ensures
        at < next.0 <= end,
        on_spine(tokens, floor, start, next.0, next.1, end, read),
        linked_at(tokens, floor, start, at, next.0, next.1),
        left_of(next.1) == node,
    decreases end - at,
{
    let link = choose|link: int| at <= link < end && #[trigger] linked_at(tokens, floor, start, link, end, read)
        && on_spine(tokens, floor, start, at, node, link, left_of(read));
    assert(on_spine(tokens, floor, start, end, read, end, read));
    if link == at {
        assert(on_spine(tokens, floor, start, at, node, at, left_of(read)));
        (end, read)
    } else {
        let (next_end, next) = spine_step(tokens, floor, start, at, node, link, left_of(read));
        assert(on_spine(tokens, floor, start, next_end, next, end, read));
        (next_end, next)
    }
}

/// Two chains linked at one token, to one end, by alike parts, are alike.
proof fn links_alike(tokens: Seq<Token>, floor: TypeBinding, start: int, link: int, end: int, one: Type, other: Type)
    requires
        linked_at(tokens, floor, start, link, end, one),
        linked_at(tokens, floor, start, link, end, other),
        same_type(left_of(one), left_of(other)),
        same_type(right_of(one), right_of(other)),
    ensures
        same_type(one, other),
{
    match (one.kind, other.kind) {
        (TypeKind::Operator { arguments: a, result: _ }, TypeKind::Operator { arguments: b, result: _ }) => {
            assert forall|item: int| 0 <= item < a@.len() implies same_type(#[trigger] a@[item], b@[item]) by {
                assert(item == 0);
            }
        },
        _ => {},
    }
}

/// A type reads one way: two readings asked for one floor from one token stop at one token, and are the same tree
/// but for the text of their names, which is the file's at each name's span.
proof fn one_type(tokens: Seq<Token>, floor: TypeBinding, start: int, end1: int, one: Type, end2: int, other: Type)
    requires
        type_reads(tokens, floor, start, end1, one),
        type_reads(tokens, floor, start, end2, other),
    ensures
        end1 == end2,
        same_type(one, other),
    decreases tokens.len() - start, 10int, 0int,
{
    type_takes_a_token(tokens, floor, start, end1, one);
    if end1 <= end2 {
        let node = chain_prefix(tokens, floor, start, end1, one, end2, other);
        assert(on_spine(tokens, floor, start, end1, node, end2, other));
    } else {
        chain_prefix(tokens, floor, start, end2, other, end1, one);
    }
}

/// Two chains asked for one floor from one token: the one that ends first is alike to a node on the other's spine,
/// and if it ends short of the other, the floor lets a link go on where it ends.
proof fn chain_prefix<'t>(tokens: Seq<Token>, floor: TypeBinding, start: int, end1: int, one: Type<'t>, end2: int, other: Type<'t>) -> (node: Type<'t>)
    requires
        type_chain_reads(tokens, floor, start, end1, one),
        type_chain_reads(tokens, floor, start, end2, other),
        end1 <= end2,
    ensures
        on_spine(tokens, floor, start, end1, node, end2, other),
        same_type(one, node),
        end1 < end2 ==> type_goes_on_at(tokens, floor, end1),
    decreases tokens.len() - start, 9int, end1 - start,
{
    if primary_type_reads(tokens, start, end1, one) {
        let (at, bottom) = spine_bottom(tokens, floor, start, end2, other);
        primary_alike(tokens, start, end1, one, at, bottom);
        if end1 < end2 {
            let (next_end, next) = spine_step(tokens, floor, start, end1, bottom, end2, other);
            link_parts(tokens, floor, start, end1, next_end, next);
        }
        bottom
    } else {
        let link = chain_linked(tokens, floor, start, end1, one);
        link_parts(tokens, floor, start, link, end1, one);
        let below = chain_prefix(tokens, floor, start, link, left_of(one), end2, other);
        let (next_end, next) = spine_step(tokens, floor, start, link, below, end2, other);
        link_parts(tokens, floor, start, link, next_end, next);
        type_takes_a_token(tokens, link_binding(one), link + 1, end1, right_of(one));
        one_type(tokens, link_binding(one), link + 1, end1, right_of(one), next_end, right_of(next));
        links_alike(tokens, floor, start, link, end1, one, next);
        if end1 < end2 {
            let (after_end, after) = spine_step(tokens, floor, start, end1, next, end2, other);
            link_parts(tokens, floor, start, end1, after_end, after);
        }
        next
    }
}

/// A reading before any link reads one way.
proof fn primary_alike(tokens: Seq<Token>, start: int, end1: int, one: Type, end2: int, other: Type)
    requires
        primary_type_reads(tokens, start, end1, one),
        primary_type_reads(tokens, start, end2, other),
    ensures
        end1 == end2,
        same_type(one, other),
    decreases tokens.len() - start, 8int, 0int,
{
    let first = kind_in(tokens, start);
    assert(primary_type_kind_reads(tokens, start, end1, one.kind));
    assert(primary_type_kind_reads(tokens, start, end2, other.kind));
    if first == TokenKind::LeftParen {
        assert(parenthesized_type_reads(tokens, start, end1, one.kind));
        assert(parenthesized_type_reads(tokens, start, end2, other.kind));
        paren_alike(tokens, start, end1, one, end2, other);
    } else if first == TokenKind::LeftBrace {
        assert(record_type_reads(tokens, start, end1, one.kind));
        assert(record_type_reads(tokens, start, end2, other.kind));
        record_alike(tokens, start, end1, one, end2, other);
    } else if name_kind(first) || reserved_kind(first) {
        assert(named_type_reads(tokens, start, end1, one.kind));
        assert(named_type_reads(tokens, start, end2, other.kind));
        named_alike(tokens, start, end1, one, end2, other);
    }
}

// ---- lists ----

/// A bracket that ends a list of types: no comma, and no type starts with it.
spec fn closes_a_list(kind: TokenKind) -> bool {
    kind == TokenKind::RightParen || kind == TokenKind::RightBracket
}

/// The first of some types with commas between them, as many as `count`, read from where they start, and where
/// more come after them, a comma and then a type.
proof fn between_take(tokens: Seq<Token>, start: int, end: int, items: Seq<Type>, count: int) -> (stop: int)
    requires
        types_between(tokens, start, end, items),
        1 <= count <= items.len(),
    ensures
        types_between(tokens, start, stop, items.take(count)),
        count == items.len() ==> stop == end,
        count < items.len() ==> start < stop < end && kind_in(tokens, stop) == TokenKind::Comma
            && starts_a_type(kind_in(tokens, stop + 1)),
    decreases items.len(),
{
    if count == items.len() {
        assert(items.take(count) =~= items);
        end
    } else {
        let comma = choose|comma: int| start < comma < end && #[trigger] kind_in(tokens, comma) == TokenKind::Comma
            && types_between(tokens, start, comma, items.drop_last())
            && type_reads(tokens, TypeBinding::Any, comma + 1, end, items.last());
        if count == items.len() - 1 {
            assert(items.take(count) =~= items.drop_last());
            assert(type_chain_reads(tokens, TypeBinding::Any, comma + 1, end, items.last()));
            chain_starts_with_a_primary(tokens, TypeBinding::Any, comma + 1, end, items.last());
            comma
        } else {
            let stop = between_take(tokens, start, comma, items.drop_last(), count);
            assert(items.drop_last().take(count) =~= items.take(count));
            stop
        }
    }
}

/// Types listed after a bracket start right after it, with a type.
proof fn listed_first(tokens: Seq<Token>, open: int, close: int, items: Seq<Type>)
    requires
        types_listed(tokens, open, close, items, true),
    ensures
        items.len() >= 1,
        starts_a_type(kind_in(tokens, open + 1)),
{
    let end = if types_between(tokens, open + 1, close, items) { close } else { close - 1 };
    assert(types_between(tokens, open + 1, end, items));
    let stop = between_take(tokens, open + 1, end, items, 1);
    assert(items.take(1)[0] == items[0]);
    assert(type_reads(tokens, TypeBinding::Any, open + 1, stop, items.take(1)[0]));
    assert(type_chain_reads(tokens, TypeBinding::Any, open + 1, stop, items.take(1)[0]));
    chain_starts_with_a_primary(tokens, TypeBinding::Any, open + 1, stop, items.take(1)[0]);
}

/// One type between brackets is a list of one.
proof fn one_listed(tokens: Seq<Token>, open: int, close: int, item: Type) -> (items: Seq<Type>)
    requires
        0 <= open,
        type_reads(tokens, TypeBinding::Any, open + 1, close, item),
    ensures
        types_listed(tokens, open, close, items, true),
        items.len() == 1,
        items[0] == item,
{
    type_takes_a_token(tokens, TypeBinding::Any, open + 1, close, item);
    let items = seq![item];
    assert(items[0] == item);
    assert(types_between(tokens, open + 1, close, items));
    items
}

/// Types with commas between them, as many on each side, from one token: they end at one token and are alike, item
/// by item.
proof fn between_same(tokens: Seq<Token>, start: int, end1: int, items1: Seq<Type>, end2: int, items2: Seq<Type>)
    requires
        types_between(tokens, start, end1, items1),
        types_between(tokens, start, end2, items2),
        items1.len() == items2.len(),
    ensures
        end1 == end2,
        forall|item: int| 0 <= item < items1.len() ==> same_type(#[trigger] items1[item], items2[item]),
    decreases tokens.len() - start + 1, 4int, items1.len() as int,
{
    if items1.len() == 1 {
        assert(type_reads(tokens, TypeBinding::Any, start, end1, items1[0]));
        assert(type_reads(tokens, TypeBinding::Any, start, end2, items2[0]));
        type_takes_a_token(tokens, TypeBinding::Any, start, end1, items1[0]);
        one_type(tokens, TypeBinding::Any, start, end1, items1[0], end2, items2[0]);
    } else {
        let comma1 = choose|comma: int| start < comma < end1 && #[trigger] kind_in(tokens, comma) == TokenKind::Comma
            && types_between(tokens, start, comma, items1.drop_last())
            && type_reads(tokens, TypeBinding::Any, comma + 1, end1, items1.last());
        let comma2 = choose|comma: int| start < comma < end2 && #[trigger] kind_in(tokens, comma) == TokenKind::Comma
            && types_between(tokens, start, comma, items2.drop_last())
            && type_reads(tokens, TypeBinding::Any, comma + 1, end2, items2.last());
        between_same(tokens, start, comma1, items1.drop_last(), comma2, items2.drop_last());
        type_takes_a_token(tokens, TypeBinding::Any, comma1 + 1, end1, items1.last());
        one_type(tokens, TypeBinding::Any, comma1 + 1, end1, items1.last(), end2, items2.last());
        assert forall|item: int| 0 <= item < items1.len() implies same_type(#[trigger] items1[item], items2[item]) by {
            if item < items1.len() - 1 {
                assert(items1.drop_last()[item] == items1[item]);
                assert(items2.drop_last()[item] == items2[item]);
            }
        }
    }
}

/// Types listed from one bracket, each list closed by a bracket that ends a list: they close at one bracket and are
/// alike, item by item.
proof fn list_alike(tokens: Seq<Token>, open: int, close1: int, items1: Seq<Type>, close2: int, items2: Seq<Type>)
    requires
        types_listed(tokens, open, close1, items1, true),
        types_listed(tokens, open, close2, items2, true),
        closes_a_list(kind_in(tokens, close1)),
        closes_a_list(kind_in(tokens, close2)),
    ensures
        close1 == close2,
        items1.len() == items2.len(),
        forall|item: int| 0 <= item < items1.len() ==> same_type(#[trigger] items1[item], items2[item]),
    decreases tokens.len() - open, 5int, 0int,
{
    let end1 = if types_between(tokens, open + 1, close1, items1) { close1 } else { close1 - 1 };
    let end2 = if types_between(tokens, open + 1, close2, items2) { close2 } else { close2 - 1 };
    assert(types_between(tokens, open + 1, end1, items1));
    assert(types_between(tokens, open + 1, end2, items2));
    if items1.len() <= items2.len() {
        let stop = between_take(tokens, open + 1, end2, items2, items1.len() as int);
        between_same(tokens, open + 1, end1, items1, stop, items2.take(items1.len() as int));
        if items1.len() == items2.len() {
            assert(items2.take(items1.len() as int) =~= items2);
        }
    } else {
        let stop = between_take(tokens, open + 1, end1, items1, items2.len() as int);
        between_same(tokens, open + 1, end2, items2, stop, items1.take(items2.len() as int));
    }
}

// ---- parentheses ----

/// `'(' arguments ')' '=>' type` from the `(` at `start`, its `)` at `close`.
spec fn operator_closes_at(tokens: Seq<Token>, start: int, close: int, end: int, kind: TypeKind) -> bool {
    match kind {
        TypeKind::Operator { arguments, result } => start < close && close + 1 < end
            && kind_in(tokens, close) == TokenKind::RightParen && kind_in(tokens, close + 1) == TokenKind::FatArrow
            && operator_arguments_read(tokens, start, close, arguments@)
            && type_reads(tokens, TypeBinding::Any, close + 2, end, *result),
        _ => false,
    }
}

/// What a `(` at `start` opens where it is no operator's: `()`, a tuple, or one type in parentheses, up to the `)`
/// before `end`, with no `=>` after it.
spec fn parenthesized_alone(tokens: Seq<Token>, start: int, end: int, kind: TypeKind) -> bool {
    kind_in(tokens, end - 1) == TokenKind::RightParen && kind_in(tokens, end) != TokenKind::FatArrow && {
        ||| kind is Unit && end == start + 2
        ||| kind matches TypeKind::Tuple(items) && items@.len() >= 2 && types_listed(tokens, start, end - 1, items@, true)
        ||| type_reads(tokens, TypeBinding::Any, start + 1, end - 1, Type { kind, span: span_over(tokens, start + 1, end - 1) })
    }
}

/// Where an operator's `)` is, if a `(` at `start` reads as an operator's, and else that it reads as no operator's.
proof fn operator_close(tokens: Seq<Token>, start: int, end: int, kind: TypeKind) -> (close: int)
    requires
        parenthesized_type_reads(tokens, start, end, kind),
    ensures
        0 <= start,
        start + 1 < end,
        operator_closes_at(tokens, start, close, end, kind) || parenthesized_alone(tokens, start, end, kind),
{
    match kind {
        TypeKind::Operator { arguments, result } => if exists|close: int| start < close && close + 1 < end
            && #[trigger] kind_in(tokens, close) == TokenKind::RightParen
            && kind_in(tokens, close + 1) == TokenKind::FatArrow
            && operator_arguments_read(tokens, start, close, arguments@)
            && type_reads(tokens, TypeBinding::Any, close + 2, end, *result) {
            choose|close: int| start < close && close + 1 < end
                && #[trigger] kind_in(tokens, close) == TokenKind::RightParen
                && kind_in(tokens, close + 1) == TokenKind::FatArrow
                && operator_arguments_read(tokens, start, close, arguments@)
                && type_reads(tokens, TypeBinding::Any, close + 2, end, *result)
        } else {
            0
        },
        _ => 0,
    }
}

/// The types a `(` holds where it is a tuple or one type in parentheses, listed up to its `)`.
proof fn parenthesized_items(tokens: Seq<Token>, start: int, end: int, kind: TypeKind) -> (items: Seq<Type>)
    requires
        0 <= start,
        parenthesized_alone(tokens, start, end, kind),
        !(kind is Unit && end == start + 2),
    ensures
        types_listed(tokens, start, end - 1, items, true),
        kind matches TypeKind::Tuple(listed) && listed@ == items && items.len() >= 2
            || items.len() == 1 && items[0] == (Type { kind, span: span_over(tokens, start + 1, end - 1) }),
{
    let listed = match kind {
        TypeKind::Tuple(listed) => listed@,
        _ => seq![],
    };
    if kind is Tuple && listed.len() >= 2 && types_listed(tokens, start, end - 1, listed, true) {
        listed
    } else {
        one_listed(tokens, start, end - 1, Type { kind, span: span_over(tokens, start + 1, end - 1) })
    }
}

/// A `(` read as an operator's is read as no other parenthesis: that one's `)` would be the operator's, with the `=>`
/// after it.
proof fn operator_alone(tokens: Seq<Token>, start: int, close: int, end1: int, kind1: TypeKind, end2: int, kind2: TypeKind)
    requires
        0 <= start,
        operator_closes_at(tokens, start, close, end1, kind1),
        parenthesized_alone(tokens, start, end2, kind2),
    ensures
        false,
    decreases tokens.len() - start, 6int, 0int,
{
    let arguments = match kind1 {
        TypeKind::Operator { arguments, result: _ } => arguments@,
        _ => seq![],
    };
    assert(operator_arguments_read(tokens, start, close, arguments));
    if arguments.len() > 0 {
        listed_first(tokens, start, close, arguments);
    }
    if !(kind2 is Unit && end2 == start + 2) {
        let items = parenthesized_items(tokens, start, end2, kind2);
        listed_first(tokens, start, end2 - 1, items);
        if arguments.len() > 0 {
            list_alike(tokens, start, close, arguments, end2 - 1, items);
        }
    }
}

/// Two operators' readings of one `(` are alike.
proof fn operators_alike(tokens: Seq<Token>, start: int, close1: int, end1: int, one: Type, close2: int, end2: int, other: Type)
    requires
        0 <= start,
        one.span == span_over(tokens, start, end1),
        other.span == span_over(tokens, start, end2),
        operator_closes_at(tokens, start, close1, end1, one.kind),
        operator_closes_at(tokens, start, close2, end2, other.kind),
    ensures
        end1 == end2,
        same_type(one, other),
    decreases tokens.len() - start, 6int, 0int,
{
    match (one.kind, other.kind) {
        (TypeKind::Operator { arguments: a, result: r }, TypeKind::Operator { arguments: b, result: q }) => {
            assert(operator_arguments_read(tokens, start, close1, a@));
            assert(operator_arguments_read(tokens, start, close2, b@));
            if a@.len() > 0 {
                listed_first(tokens, start, close1, a@);
            }
            if b@.len() > 0 {
                listed_first(tokens, start, close2, b@);
            }
            if a@.len() > 0 && b@.len() > 0 {
                list_alike(tokens, start, close1, a@, close2, b@);
            }
            assert(close1 == close2);
            type_takes_a_token(tokens, TypeBinding::Any, close1 + 2, end1, *r);
            one_type(tokens, TypeBinding::Any, close1 + 2, end1, *r, end2, *q);
        },
        _ => {},
    }
}

/// Two readings of one `(` as no operator's are alike.
proof fn parens_alone_alike(tokens: Seq<Token>, start: int, end1: int, one: Type, end2: int, other: Type)
    requires
        0 <= start,
        one.span == span_over(tokens, start, end1),
        other.span == span_over(tokens, start, end2),
        parenthesized_alone(tokens, start, end1, one.kind),
        parenthesized_alone(tokens, start, end2, other.kind),
    ensures
        end1 == end2,
        same_type(one, other),
    decreases tokens.len() - start, 6int, 0int,
{
    let unit1 = one.kind is Unit && end1 == start + 2;
    let unit2 = other.kind is Unit && end2 == start + 2;
    if !unit1 && !unit2 {
        let items1 = parenthesized_items(tokens, start, end1, one.kind);
        let items2 = parenthesized_items(tokens, start, end2, other.kind);
        list_alike(tokens, start, end1 - 1, items1, end2 - 1, items2);
        if items1.len() == 1 {
            assert(same_type(items1[0], items2[0]));
        }
    } else if !unit1 {
        let items1 = parenthesized_items(tokens, start, end1, one.kind);
        listed_first(tokens, start, end1 - 1, items1);
    } else if !unit2 {
        let items2 = parenthesized_items(tokens, start, end2, other.kind);
        listed_first(tokens, start, end2 - 1, items2);
    }
}

/// What a `(` opens reads one way.
proof fn paren_alike(tokens: Seq<Token>, start: int, end1: int, one: Type, end2: int, other: Type)
    requires
        one.span == span_over(tokens, start, end1),
        other.span == span_over(tokens, start, end2),
        parenthesized_type_reads(tokens, start, end1, one.kind),
        parenthesized_type_reads(tokens, start, end2, other.kind),
    ensures
        end1 == end2,
        same_type(one, other),
    decreases tokens.len() - start, 7int, 0int,
{
    let close1 = operator_close(tokens, start, end1, one.kind);
    let close2 = operator_close(tokens, start, end2, other.kind);
    let operator1 = operator_closes_at(tokens, start, close1, end1, one.kind);
    let operator2 = operator_closes_at(tokens, start, close2, end2, other.kind);
    if operator1 && operator2 {
        operators_alike(tokens, start, close1, end1, one, close2, end2, other);
    } else if operator1 {
        operator_alone(tokens, start, close1, end1, one.kind, end2, other.kind);
    } else if operator2 {
        operator_alone(tokens, start, close2, end2, other.kind, end1, one.kind);
    } else {
        parens_alone_alike(tokens, start, end1, one, end2, other);
    }
}

// ---- records ----

/// How a row with fields ends after them, at `after`: at its `}`, with a comma, or with `'|' identifier`.
spec fn row_ends(tokens: Seq<Token>, after: int, close: int, rest: Option<Name>) -> bool {
    ||| rest is None && close == after
    ||| rest is None && close == after + 1 && kind_in(tokens, after) == TokenKind::Comma
    ||| close == after + 2 && kind_in(tokens, after) == TokenKind::Pipe
        && (rest matches Some(variable) && identifier_reads(tokens, after + 1, variable))
}

/// Where a row's fields end.
proof fn fields_end(tokens: Seq<Token>, open: int, close: int, fields: Seq<RowField>, rest: Option<Name>) -> (after: int)
    requires
        row_reads(tokens, open, close, fields, rest),
        fields.len() > 0,
    ensures
        fields_between(tokens, open + 1, after, fields),
        row_ends(tokens, after, close, rest),
{
    if rest is None && fields_between(tokens, open + 1, close, fields) {
        close
    } else if rest is None && open + 1 < close && kind_in(tokens, close - 1) == TokenKind::Comma
        && fields_between(tokens, open + 1, close - 1, fields) {
        close - 1
    } else {
        close - 2
    }
}

/// A field starts with its label, a name.
proof fn field_starts(tokens: Seq<Token>, start: int, end: int, field: RowField)
    requires
        field_reads(tokens, start, end, field),
    ensures
        name_kind(kind_in(tokens, start)) || reserved_kind(kind_in(tokens, start)),
        start < end,
{
    let label = choose|label: QualifiedName| #[trigger] the_qualified_name(tokens, start, label) && field.label == label.first
        && start < qualified_end(start, label) < end
        && kind_in(tokens, qualified_end(start, label)) == TokenKind::Colon
        && type_reads(tokens, TypeBinding::Any, qualified_end(start, label) + 1, end, field.field_type);
    assert(identifier_reads(tokens, start, label.first));
}

/// The first of some fields with commas between them, as many as `count`, read from where they start, and where
/// more come after them, a comma and then a name.
proof fn fields_take(tokens: Seq<Token>, start: int, end: int, fields: Seq<RowField>, count: int) -> (stop: int)
    requires
        fields_between(tokens, start, end, fields),
        1 <= count <= fields.len(),
    ensures
        fields_between(tokens, start, stop, fields.take(count)),
        count == fields.len() ==> stop == end,
        count < fields.len() ==> start < stop < end && kind_in(tokens, stop) == TokenKind::Comma
            && (name_kind(kind_in(tokens, stop + 1)) || reserved_kind(kind_in(tokens, stop + 1))),
    decreases fields.len(),
{
    if count == fields.len() {
        assert(fields.take(count) =~= fields);
        end
    } else {
        let comma = choose|comma: int| start < comma < end && #[trigger] kind_in(tokens, comma) == TokenKind::Comma
            && fields_between(tokens, start, comma, fields.drop_last())
            && field_reads(tokens, comma + 1, end, fields.last());
        if count == fields.len() - 1 {
            assert(fields.take(count) =~= fields.drop_last());
            field_starts(tokens, comma + 1, end, fields.last());
            comma
        } else {
            let stop = fields_take(tokens, start, comma, fields.drop_last(), count);
            assert(fields.drop_last().take(count) =~= fields.take(count));
            stop
        }
    }
}

/// Fields start with a name.
proof fn fields_first(tokens: Seq<Token>, start: int, end: int, fields: Seq<RowField>)
    requires
        fields_between(tokens, start, end, fields),
    ensures
        name_kind(kind_in(tokens, start)) || reserved_kind(kind_in(tokens, start)),
{
    let stop = fields_take(tokens, start, end, fields, 1);
    assert(fields.take(1)[0] == fields[0]);
    assert(field_reads(tokens, start, stop, fields.take(1)[0]));
    field_starts(tokens, start, stop, fields.take(1)[0]);
}

/// A field reads one way.
proof fn field_alike(tokens: Seq<Token>, start: int, end1: int, one: RowField, end2: int, other: RowField)
    requires
        field_reads(tokens, start, end1, one),
        field_reads(tokens, start, end2, other),
    ensures
        end1 == end2,
        one.label.span == other.label.span,
        same_type(one.field_type, other.field_type),
    decreases tokens.len() - start, 3int, 0int,
{
    let label1 = choose|label: QualifiedName| #[trigger] the_qualified_name(tokens, start, label) && one.label == label.first
        && start < qualified_end(start, label) < end1
        && kind_in(tokens, qualified_end(start, label)) == TokenKind::Colon
        && type_reads(tokens, TypeBinding::Any, qualified_end(start, label) + 1, end1, one.field_type);
    let label2 = choose|label: QualifiedName| #[trigger] the_qualified_name(tokens, start, label) && other.label == label.first
        && start < qualified_end(start, label) < end2
        && kind_in(tokens, qualified_end(start, label)) == TokenKind::Colon
        && type_reads(tokens, TypeBinding::Any, qualified_end(start, label) + 1, end2, other.field_type);
    names_alike(tokens, start, label1, label2);
    type_takes_a_token(tokens, TypeBinding::Any, qualified_end(start, label1) + 1, end1, one.field_type);
    one_type(tokens, TypeBinding::Any, qualified_end(start, label1) + 1, end1, one.field_type, end2, other.field_type);
}

/// Fields with commas between them, as many on each side, from one token: they end at one token and are alike,
/// field by field.
proof fn fields_same(tokens: Seq<Token>, start: int, end1: int, fields1: Seq<RowField>, end2: int, fields2: Seq<RowField>)
    requires
        fields_between(tokens, start, end1, fields1),
        fields_between(tokens, start, end2, fields2),
        fields1.len() == fields2.len(),
    ensures
        end1 == end2,
        forall|field: int| 0 <= field < fields1.len() ==> (#[trigger] fields1[field]).label.span == fields2[field].label.span
            && same_type(fields1[field].field_type, fields2[field].field_type),
    decreases tokens.len() - start + 1, 4int, fields1.len() as int,
{
    if fields1.len() == 1 {
        assert(field_reads(tokens, start, end1, fields1[0]));
        assert(field_reads(tokens, start, end2, fields2[0]));
        field_starts(tokens, start, end1, fields1[0]);
        field_alike(tokens, start, end1, fields1[0], end2, fields2[0]);
    } else {
        let comma1 = choose|comma: int| start < comma < end1 && #[trigger] kind_in(tokens, comma) == TokenKind::Comma
            && fields_between(tokens, start, comma, fields1.drop_last())
            && field_reads(tokens, comma + 1, end1, fields1.last());
        let comma2 = choose|comma: int| start < comma < end2 && #[trigger] kind_in(tokens, comma) == TokenKind::Comma
            && fields_between(tokens, start, comma, fields2.drop_last())
            && field_reads(tokens, comma + 1, end2, fields2.last());
        fields_same(tokens, start, comma1, fields1.drop_last(), comma2, fields2.drop_last());
        field_starts(tokens, comma1 + 1, end1, fields1.last());
        field_alike(tokens, comma1 + 1, end1, fields1.last(), end2, fields2.last());
        assert forall|field: int| 0 <= field < fields1.len() implies (#[trigger] fields1[field]).label.span
            == fields2[field].label.span && same_type(fields1[field].field_type, fields2[field].field_type) by {
            if field < fields1.len() - 1 {
                assert(fields1.drop_last()[field] == fields1[field]);
                assert(fields2.drop_last()[field] == fields2[field]);
            }
        }
    }
}

/// A row between braces from one `{`, each closed by a `}`, reads one way.
proof fn row_alike(
    tokens: Seq<Token>,
    open: int,
    close1: int,
    fields1: Seq<RowField>,
    rest1: Option<Name>,
    close2: int,
    fields2: Seq<RowField>,
    rest2: Option<Name>,
)
    requires
        row_reads(tokens, open, close1, fields1, rest1),
        row_reads(tokens, open, close2, fields2, rest2),
        kind_in(tokens, close1) == TokenKind::RightBrace,
        kind_in(tokens, close2) == TokenKind::RightBrace,
    ensures
        close1 == close2,
        fields1.len() == fields2.len(),
        forall|field: int| 0 <= field < fields1.len() ==> (#[trigger] fields1[field]).label.span == fields2[field].label.span
            && same_type(fields1[field].field_type, fields2[field].field_type),
        match (rest1, rest2) {
            (Some(x), Some(y)) => x.span == y.span,
            (None, None) => true,
            _ => false,
        },
    decreases tokens.len() - open, 5int, 0int,
{
    if fields1.len() > 0 && fields2.len() > 0 {
        let after1 = fields_end(tokens, open, close1, fields1, rest1);
        let after2 = fields_end(tokens, open, close2, fields2, rest2);
        if fields1.len() <= fields2.len() {
            let stop = fields_take(tokens, open + 1, after2, fields2, fields1.len() as int);
            fields_same(tokens, open + 1, after1, fields1, stop, fields2.take(fields1.len() as int));
            if fields1.len() == fields2.len() {
                assert(fields2.take(fields1.len() as int) =~= fields2);
            }
        } else {
            let stop = fields_take(tokens, open + 1, after1, fields1, fields2.len() as int);
            fields_same(tokens, open + 1, after2, fields2, stop, fields1.take(fields2.len() as int));
        }
    } else if fields1.len() > 0 {
        let after1 = fields_end(tokens, open, close1, fields1, rest1);
        fields_first(tokens, open + 1, after1, fields1);
    } else if fields2.len() > 0 {
        let after2 = fields_end(tokens, open, close2, fields2, rest2);
        fields_first(tokens, open + 1, after2, fields2);
    }
}

/// What a `{` opens reads one way.
proof fn record_alike(tokens: Seq<Token>, start: int, end1: int, one: Type, end2: int, other: Type)
    requires
        one.span == span_over(tokens, start, end1),
        other.span == span_over(tokens, start, end2),
        record_type_reads(tokens, start, end1, one.kind),
        record_type_reads(tokens, start, end2, other.kind),
    ensures
        end1 == end2,
        same_type(one, other),
    decreases tokens.len() - start, 7int, 0int,
{
    match (one.kind, other.kind) {
        (TypeKind::Record(a), TypeKind::Record(b)) => {
            row_alike(tokens, start, end1 - 1, a.fields@, a.rest, end2 - 1, b.fields@, b.rest);
        },
        _ => {},
    }
}

// ---- names ----

/// The name a type read from a name starts with, where it is one: a named type's, or an application's.
spec fn name_in(kind: TypeKind) -> Option<QualifiedName> {
    match kind {
        TypeKind::Named(name) => Some(name),
        TypeKind::Application { constructor, arguments: _ } => Some(constructor),
        _ => None,
    }
}

/// Where the name a type read from a name starts with ends.
spec fn name_end(start: int, kind: TypeKind) -> int {
    match name_in(kind) {
        Some(name) => qualified_end(start, name),
        None => start + 1,
    }
}

/// Two names read from one token, each as far as the grammar reads it, are the same parts of the file.
proof fn names_alike(tokens: Seq<Token>, start: int, one: QualifiedName, other: QualifiedName)
    requires
        the_qualified_name(tokens, start, one),
        the_qualified_name(tokens, start, other),
    ensures
        same_qualified_name(one, other),
        qualified_end(start, one) == qualified_end(start, other),
{
    assert(qualified_name_reads(tokens, start, other));
}

/// A name with no `::` after its first part is that part alone.
proof fn name_alone(tokens: Seq<Token>, start: int, name: QualifiedName)
    requires
        qualified_name_reads(tokens, start, name),
        kind_in(tokens, start + 1) != TokenKind::DoubleColon,
    ensures
        name.rest@.len() == 0,
{
    if name.rest@.len() > 0 {
        assert(later_part_reads(tokens, start, name.rest@, 0));
    }
}

/// Types read from one name: the names they start with end at one token, and where both have a qualified name, those
/// are the same parts of the file.
proof fn name_ends_alike(tokens: Seq<Token>, start: int, end1: int, kind1: TypeKind, end2: int, kind2: TypeKind)
    requires
        named_type_reads(tokens, start, end1, kind1),
        named_type_reads(tokens, start, end2, kind2),
    ensures
        name_end(start, kind1) == name_end(start, kind2),
        match (name_in(kind1), name_in(kind2)) {
            (Some(one), Some(other)) => same_qualified_name(one, other),
            _ => true,
        },
{
    match (name_in(kind1), name_in(kind2)) {
        (Some(one), Some(other)) => names_alike(tokens, start, one, other),
        (Some(one), None) => name_alone(tokens, start, one),
        (None, Some(other)) => name_alone(tokens, start, other),
        (None, None) => {},
    }
}

/// Types read from one name with a `(` after it: each is the name alone, wrongly applied, and they end at one `)`.
proof fn named_wrongly_applied_alike(tokens: Seq<Token>, start: int, end1: int, one: Type, end2: int, other: Type)
    requires
        one.span == span_over(tokens, start, end1),
        other.span == span_over(tokens, start, end2),
        named_type_reads(tokens, start, end1, one.kind),
        named_type_reads(tokens, start, end2, other.kind),
        name_end(start, one.kind) == name_end(start, other.kind),
        kind_in(tokens, name_end(start, one.kind)) == TokenKind::LeftParen,
        match (name_in(one.kind), name_in(other.kind)) {
            (Some(a), Some(b)) => same_qualified_name(a, b),
            _ => true,
        },
    ensures
        end1 == end2,
        same_type(one, other),
    decreases tokens.len() - start, 6int, 0int,
{
    match (one.kind, other.kind) {
        (TypeKind::Named(a), TypeKind::Named(b)) => {
            let args1 = choose|arguments: Seq<Type>| 0 < #[trigger] arguments.len()
                && types_listed(tokens, qualified_end(start, a), end1 - 1, arguments, false);
            let args2 = choose|arguments: Seq<Type>| 0 < #[trigger] arguments.len()
                && types_listed(tokens, qualified_end(start, b), end2 - 1, arguments, false);
            assert(types_listed(tokens, qualified_end(start, a), end1 - 1, args1, true));
            assert(types_listed(tokens, qualified_end(start, a), end2 - 1, args2, true));
            list_alike(tokens, qualified_end(start, a), end1 - 1, args1, end2 - 1, args2);
        },
        _ => {},
    }
}

/// Types read from one name with a `[` after it: `Set[T]`, `List[T]`, or `T[...]` for the rest, alike.
proof fn named_applied_alike(tokens: Seq<Token>, start: int, end1: int, one: Type, end2: int, other: Type)
    requires
        one.span == span_over(tokens, start, end1),
        other.span == span_over(tokens, start, end2),
        named_type_reads(tokens, start, end1, one.kind),
        named_type_reads(tokens, start, end2, other.kind),
        name_end(start, one.kind) == name_end(start, other.kind),
        kind_in(tokens, name_end(start, one.kind)) == TokenKind::LeftBracket,
        match (name_in(one.kind), name_in(other.kind)) {
            (Some(a), Some(b)) => same_qualified_name(a, b),
            _ => true,
        },
    ensures
        end1 == end2,
        same_type(one, other),
    decreases tokens.len() - start, 6int, 0int,
{
    let open = name_end(start, one.kind);
    match (one.kind, other.kind) {
        (TypeKind::Set(a), TypeKind::Set(b)) => {
            type_takes_a_token(tokens, TypeBinding::Any, start + 2, end1 - 1, *a);
            one_type(tokens, TypeBinding::Any, start + 2, end1 - 1, *a, end2 - 1, *b);
        },
        (TypeKind::List(a), TypeKind::List(b)) => {
            type_takes_a_token(tokens, TypeBinding::Any, start + 2, end1 - 1, *a);
            one_type(tokens, TypeBinding::Any, start + 2, end1 - 1, *a, end2 - 1, *b);
        },
        (TypeKind::Application { constructor: _, arguments: a }, TypeKind::Application { constructor: _, arguments: b }) => {
            assert(types_listed(tokens, open, end1 - 1, a@, true));
            assert(types_listed(tokens, open, end2 - 1, b@, true));
            list_alike(tokens, open, end1 - 1, a@, end2 - 1, b@);
        },
        (TypeKind::Set(a), TypeKind::Application { constructor: _, arguments: b }) => {
            let items = one_listed(tokens, start + 1, end1 - 1, *a);
            assert(types_listed(tokens, open, end2 - 1, b@, true));
            list_alike(tokens, start + 1, end1 - 1, items, end2 - 1, b@);
        },
        (TypeKind::List(a), TypeKind::Application { constructor: _, arguments: b }) => {
            let items = one_listed(tokens, start + 1, end1 - 1, *a);
            assert(types_listed(tokens, open, end2 - 1, b@, true));
            list_alike(tokens, start + 1, end1 - 1, items, end2 - 1, b@);
        },
        (TypeKind::Application { constructor: _, arguments: a }, TypeKind::Set(b)) => {
            let items = one_listed(tokens, start + 1, end2 - 1, *b);
            assert(types_listed(tokens, open, end1 - 1, a@, true));
            list_alike(tokens, start + 1, end1 - 1, a@, end2 - 1, items);
        },
        (TypeKind::Application { constructor: _, arguments: a }, TypeKind::List(b)) => {
            let items = one_listed(tokens, start + 1, end2 - 1, *b);
            assert(types_listed(tokens, open, end1 - 1, a@, true));
            list_alike(tokens, start + 1, end1 - 1, a@, end2 - 1, items);
        },
        _ => {},
    }
}

/// A type read from a name reads one way.
proof fn named_alike(tokens: Seq<Token>, start: int, end1: int, one: Type, end2: int, other: Type)
    requires
        one.span == span_over(tokens, start, end1),
        other.span == span_over(tokens, start, end2),
        named_type_reads(tokens, start, end1, one.kind),
        named_type_reads(tokens, start, end2, other.kind),
    ensures
        end1 == end2,
        same_type(one, other),
    decreases tokens.len() - start, 7int, 0int,
{
    name_ends_alike(tokens, start, end1, one.kind, end2, other.kind);
    let after = name_end(start, one.kind);
    if kind_in(tokens, after) == TokenKind::LeftParen {
        named_wrongly_applied_alike(tokens, start, end1, one, end2, other);
    } else if kind_in(tokens, after) == TokenKind::LeftBracket {
        named_applied_alike(tokens, start, end1, one, end2, other);
    } else {
        match (name_in(one.kind), name_in(other.kind)) {
            (Some(_), Some(_)) => {},
            (Some(a), None) => name_alone(tokens, start, a),
            (None, Some(b)) => name_alone(tokens, start, b),
            (None, None) => {},
        }
    }
}

/// No reading of a type asked for `floor` from `start` ends elsewhere than `end` or is another tree than `read`, but
/// for the text of its names.
spec fn no_other_type(tokens: Seq<Token>, floor: TypeBinding, start: int, end: int, read: Type) -> bool {
    forall|other_end: int, other: Type| #[trigger] type_reads(tokens, floor, start, other_end, other)
        ==> other_end == end && same_type(read, other)
}

/// So a type read is the only reading.
proof fn read_one_way(tokens: Seq<Token>, floor: TypeBinding, start: int, end: int, read: Type)
    requires
        type_reads(tokens, floor, start, end, read),
    ensures
        no_other_type(tokens, floor, start, end, read),
{
    assert forall|other_end: int, other: Type| #[trigger] type_reads(tokens, floor, start, other_end, other)
        implies other_end == end && same_type(read, other) by {
        one_type(tokens, floor, start, end, read, other_end, other);
    }
}

// ---- declarations' heads ----

/// The first token at or after `at` that is no doc comment: where a declaration starts, past its doc lines
/// (`documentedDeclaration : DOCCOMMENT* declaration`).
spec fn past_doc_lines(tokens: Seq<Token>, at: int) -> int
    decreases tokens.len() - at,
{
    if 0 <= at < tokens.len() && tokens[at].kind == TokenKind::DocComment {
        past_doc_lines(tokens, at + 1)
    } else {
        at
    }
}

/// `qualId ':' type` from `start` to `end`, where no body is owed: the name as far as the grammar reads it, a `:`,
/// and a type.
spec fn typed_name_reads(tokens: Seq<Token>, start: int, end: int, name: QualifiedName, annotation: Type) -> bool {
    &&& qualified_name_reads(tokens, start, name)
    &&& kind_in(tokens, qualified_end(start, name)) == TokenKind::Colon
    &&& type_reads(tokens, TypeBinding::Any, qualified_end(start, name) + 1, end, annotation)
}

/// `qualId ':' type` from `start`, read one way: no other reading of it ends elsewhere, or has another name or another
/// type but for their text.
spec fn one_typed_name(tokens: Seq<Token>, start: int, end: int, name: QualifiedName, annotation: Type) -> bool {
    &&& typed_name_reads(tokens, start, end, name, annotation)
    &&& forall|other_end: int, other_name: QualifiedName, other: Type|
        #[trigger] typed_name_reads(tokens, start, other_end, other_name, other) ==> other_end == end
            && same_qualified_name(name, other_name) && same_type(annotation, other)
}

/// What a declaration from `start` that opens with `const` or `var` reads as: `'const' qualId ':' type` or
/// `'var' qualId ':' type`, one way. Of the other declarations this says nothing yet.
spec fn declaration_head_read(tokens: Seq<Token>, start: int, end: int, kind: DeclarationKind) -> bool {
    kind_in(tokens, start) == TokenKind::Const || kind_in(tokens, start) == TokenKind::Var ==> match kind {
        DeclarationKind::Constant { name, annotation } => kind_in(tokens, start) == TokenKind::Const
            && one_typed_name(tokens, start + 1, end, name, annotation),
        DeclarationKind::Variable { name, annotation } => kind_in(tokens, start) == TokenKind::Var
            && one_typed_name(tokens, start + 1, end, name, annotation),
        _ => false,
    }
}

/// A name the grammar reads as far as it goes, a `:` and a type that reads one way are `qualId ':' type`, one way.
proof fn typed_name_once(tokens: Seq<Token>, start: int, end: int, name: QualifiedName, annotation: Type)
    requires
        the_qualified_name(tokens, start, name),
        kind_in(tokens, qualified_end(start, name)) == TokenKind::Colon,
        type_read(tokens, TypeBinding::Any, qualified_end(start, name) + 1, end, annotation),
        no_other_type(tokens, TypeBinding::Any, qualified_end(start, name) + 1, end, annotation),
    ensures
        one_typed_name(tokens, start, end, name, annotation),
{
    assert forall|other_end: int, other_name: QualifiedName, other: Type|
        #[trigger] typed_name_reads(tokens, start, other_end, other_name, other) implies other_end == end
            && same_qualified_name(name, other_name) && same_type(annotation, other) by {
        assert(qualified_name_reads(tokens, start, other_name));
        assert(type_reads(tokens, TypeBinding::Any, qualified_end(start, name) + 1, other_end, other));
    }
}

// ---- type definitions ----
//
// Quint's `typeDef` reads `'type' qualId`, an abstract type; `'type' typeDefHead '=' type`, an alias; or `'type'
// typeDefHead '=' sumTypeDefinition`, a sum. Where the same tokens read as more than one of them, the parser takes the
// sum: a `|` after the `=`, or a name with a `|` or a `(` after it. A name alone with what may stand after a whole
// declaration after it reads as a sum of one variant or an alias of that name, and the tree says which name it is
// without choosing. Anything else after the `=` is an alias. These say that by what comes after the `=`.

/// Past a name's first part, where its `:: name` pairs from `at` end: each `::` with a name or a reserved word after it.
spec fn name_pairs_end(tokens: Seq<Token>, at: int) -> int
    decreases tokens.len() - at,
{
    if kind_in(tokens, at) == TokenKind::DoubleColon && (name_kind(kind_in(tokens, at + 1))
        || reserved_kind(kind_in(tokens, at + 1))) {
        name_pairs_end(tokens, at + 2)
    } else {
        at
    }
}

/// Where a binder that starts at `at` ends, if one starts there: a `_`, or a name or a reserved word and its `:: name`
/// pairs as far as they go.
spec fn binder_ends_at(tokens: Seq<Token>, at: int) -> Option<int> {
    if kind_in(tokens, at) == TokenKind::Hole {
        Some(at + 1)
    } else if name_kind(kind_in(tokens, at)) || reserved_kind(kind_in(tokens, at)) {
        Some(name_pairs_end(tokens, at + 1))
    } else {
        None
    }
}

/// A name read as far as the grammar reads it ends where its `:: name` pairs do, from each of its parts on.
proof fn pairs_reach(tokens: Seq<Token>, start: int, name: QualifiedName, part: int)
    requires
        qualified_name_reads(tokens, start, name),
        kind_in(tokens, qualified_end(start, name)) != TokenKind::DoubleColon,
        0 <= part <= name.rest@.len(),
    ensures
        name_pairs_end(tokens, start + 2 * part + 1) == qualified_end(start, name),
    decreases name.rest@.len() - part,
{
    if part < name.rest@.len() {
        assert(later_part_reads(tokens, start, name.rest@, part));
        pairs_reach(tokens, start, name, part + 1);
    }
}

/// A word a definition opens with.
spec fn definition_word(kind: TokenKind) -> bool {
    kind == TokenKind::Val || kind == TokenKind::Def || kind == TokenKind::Pure || kind == TokenKind::Action
        || kind == TokenKind::Run || kind == TokenKind::Temporal || kind == TokenKind::Nondet
}

/// What may stand right after a whole declaration: the `}` that closes the module, or what another declaration opens
/// with.
spec fn ends_a_declaration(kind: TokenKind) -> bool {
    definition_word(kind) || kind == TokenKind::RightBrace || kind == TokenKind::Const || kind == TokenKind::Var
        || kind == TokenKind::Assume || kind == TokenKind::Type || kind == TokenKind::Import || kind == TokenKind::Export
        || kind == TokenKind::DocComment
}

/// `LOW_ID`: the token at `start`, a lower-case name, read as this name.
spec fn type_parameter_reads(tokens: Seq<Token>, start: int, end: int, name: Name) -> bool {
    &&& end == start + 1
    &&& kind_in(tokens, start) == TokenKind::LowerName
    &&& name.span == span_of(tokens[start])
}

/// The parameter at this place between a head's brackets, from the `[` at `open`: a lower-case name, and a comma after
/// it if another parameter comes next.
spec fn parameter_at(tokens: Seq<Token>, open: int, parameters: Seq<Name>, item: int) -> bool {
    &&& kind_in(tokens, open + 2 * item + 1) == TokenKind::LowerName
    &&& parameters[item].span == span_of(tokens[open + 2 * item + 1])
    &&& item + 1 < parameters.len() ==> kind_in(tokens, open + 2 * item + 2) == TokenKind::Comma
}

/// `'[' LOW_ID (',' LOW_ID)* ']'` from the `[` at `open`: lower-case names with commas between them, and a `]` right
/// after the last.
spec fn parameters_read(tokens: Seq<Token>, open: int, parameters: Seq<Name>) -> bool {
    &&& parameters.len() > 0
    &&& kind_in(tokens, open) == TokenKind::LeftBracket
    &&& kind_in(tokens, open + 2 * parameters.len()) == TokenKind::RightBracket
    &&& forall|item: int| 0 <= item < parameters.len() ==> #[trigger] parameter_at(tokens, open, parameters, item)
}

/// `typeDefHead : qualId ('[' LOW_ID (',' LOW_ID)* ']')?` from `start`: the name as far as the grammar reads it, and
/// the parameters between brackets right after it, if it has any.
spec fn type_head_reads(tokens: Seq<Token>, start: int, head: TypeHead) -> bool {
    &&& the_qualified_name(tokens, start, head.name)
    &&& head.parameters@.len() > 0 ==> parameters_read(tokens, qualified_end(start, head.name), head.parameters@)
}

/// The token just past a head read from `start`.
spec fn head_end(start: int, head: TypeHead) -> int {
    if head.parameters@.len() == 0 {
        qualified_end(start, head.name)
    } else {
        qualified_end(start, head.name) + 2 * head.parameters@.len() + 1
    }
}

/// After a variant's label, which ends at `label_end`: `('(' type ')')?`, taken where a `(` comes next.
spec fn payload_reads(tokens: Seq<Token>, label_end: int, end: int, payload: Option<Type>) -> bool {
    match payload {
        None => end == label_end && kind_in(tokens, end) != TokenKind::LeftParen,
        Some(payload) => kind_in(tokens, label_end) == TokenKind::LeftParen && kind_in(tokens, end - 1)
            == TokenKind::RightParen && type_reads(tokens, TypeBinding::Any, label_end + 1, end - 1, payload),
    }
}

/// `typeSumVariant : simpleId ('(' type ')')?` from `start` to `end`: a qualified name, complained of if it is
/// qualified, whose first part is the label, and the payload after it.
spec fn variant_reads(tokens: Seq<Token>, start: int, end: int, variant: SumVariant) -> bool {
    exists|label: QualifiedName| #[trigger] the_qualified_name(tokens, start, label) && variant.label == label.first
        && payload_reads(tokens, qualified_end(start, label), end, variant.payload)
}

/// Variants with a `|` between each and the next, from `start` to `end`.
spec fn variants_between(tokens: Seq<Token>, start: int, end: int, variants: Seq<SumVariant>) -> bool
    decreases variants.len(),
{
    if variants.len() == 0 || !(start < end) {
        false
    } else if variants.len() == 1 {
        variant_reads(tokens, start, end, variants[0])
    } else {
        exists|bar: int| start < bar < end && #[trigger] kind_in(tokens, bar) == TokenKind::Pipe
            && variants_between(tokens, start, bar, variants.drop_last())
            && variant_reads(tokens, bar + 1, end, variants.last())
    }
}

/// `sumTypeDefinition : '|'? typeSumVariant ('|' typeSumVariant)*` from `start` to `end`, as far as a `|` goes on:
/// with a `|` first, or without it where the first label has a `|` or a `(` after it, so that there are two variants
/// or more, or a payload.
spec fn sum_reads(tokens: Seq<Token>, start: int, end: int, variants: Seq<SumVariant>) -> bool {
    &&& kind_in(tokens, end) != TokenKind::Pipe
    &&& {
        ||| kind_in(tokens, start) == TokenKind::Pipe && variants_between(tokens, start + 1, end, variants)
        ||| variants_between(tokens, start, end, variants) && (variants.len() > 1 || variants[0].payload is Some)
    }
}

/// What the tokens from `at`, right after a type definition's `=`, start with when they read as a sum or a bare name:
/// a `|`, or a name as far as the grammar reads it with a `|`, a `(` or what may stand after a whole declaration after it.
spec fn sum_or_bare_at(tokens: Seq<Token>, at: int) -> bool {
    ||| kind_in(tokens, at) == TokenKind::Pipe
    ||| exists|name: QualifiedName| #[trigger] the_qualified_name(tokens, at, name) && {
        let after = kind_in(tokens, qualified_end(at, name));
        after == TokenKind::Pipe || after == TokenKind::LeftParen || ends_a_declaration(after)
    }
}

/// The head a type definition other than an abstract one has.
spec fn type_head_of(kind: DeclarationKind) -> Option<TypeHead> {
    match kind {
        DeclarationKind::TypeAlias { head, .. } => Some(head),
        DeclarationKind::BareTypeName { head, .. } => Some(head),
        DeclarationKind::SumType { head, .. } => Some(head),
        _ => None,
    }
}

/// What a type definition with a head reads as from `at`, right after its `=`, to `end`: an alias, where no sum or bare
/// name can stand; a bare name, with what may stand after a whole declaration after it; or a sum.
spec fn type_body_reads(tokens: Seq<Token>, at: int, end: int, kind: DeclarationKind) -> bool {
    match kind {
        DeclarationKind::TypeAlias { aliased, .. } => !sum_or_bare_at(tokens, at)
            && type_reads(tokens, TypeBinding::Any, at, end, aliased),
        DeclarationKind::BareTypeName { target, .. } => exists|name: QualifiedName| #[trigger] the_qualified_name(tokens, at, name)
            && target == name.first && end == qualified_end(at, name) && ends_a_declaration(kind_in(tokens, end)),
        DeclarationKind::SumType { variants, .. } => sum_reads(tokens, at, end, variants@),
        _ => false,
    }
}

/// `typeDef` from the `type` at `start` to `end`: `'type' qualId`, where neither `=` nor `[` comes after the name, or
/// `'type' typeDefHead '='` and then an alias, a bare name or a sum.
spec fn type_definition_reads(tokens: Seq<Token>, start: int, end: int, kind: DeclarationKind) -> bool {
    &&& kind_in(tokens, start) == TokenKind::Type
    &&& match kind {
        DeclarationKind::AbstractType { name } => the_qualified_name(tokens, start + 1, name)
            && end == qualified_end(start + 1, name) && kind_in(tokens, end) != TokenKind::Equal
            && kind_in(tokens, end) != TokenKind::LeftBracket,
        _ => match type_head_of(kind) {
            Some(head) => type_head_reads(tokens, start + 1, head)
                && kind_in(tokens, head_end(start + 1, head)) == TokenKind::Equal
                && type_body_reads(tokens, head_end(start + 1, head) + 1, end, kind),
            None => false,
        },
    }
}

/// Two heads are the same parts of the file: the name, and each parameter.
spec fn same_type_head(one: TypeHead, other: TypeHead) -> bool {
    &&& same_qualified_name(one.name, other.name)
    &&& one.parameters@.len() == other.parameters@.len()
    &&& forall|item: int| 0 <= item < one.parameters@.len() ==> (#[trigger] one.parameters@[item]).span
        == other.parameters@[item].span
}

/// Two variants are the same label, and the same payload or none.
spec fn same_variant(one: SumVariant, other: SumVariant) -> bool {
    &&& one.label.span == other.label.span
    &&& match (one.payload, other.payload) {
        (Some(a), Some(b)) => same_type(a, b),
        (None, None) => true,
        _ => false,
    }
}

/// What two type definitions with heads say after their `=` is the same tree but for the text of its names.
spec fn same_type_body(one: DeclarationKind, other: DeclarationKind) -> bool {
    match (one, other) {
        (DeclarationKind::TypeAlias { aliased: a, .. }, DeclarationKind::TypeAlias { aliased: b, .. }) => same_type(a, b),
        (DeclarationKind::BareTypeName { target: a, .. }, DeclarationKind::BareTypeName { target: b, .. }) => a.span == b.span,
        (DeclarationKind::SumType { variants: a, .. }, DeclarationKind::SumType { variants: b, .. }) =>
            a@.len() == b@.len() && forall|variant: int| 0 <= variant < a@.len() ==> same_variant(#[trigger] a@[variant], b@[variant]),
        _ => false,
    }
}

/// Two type definitions are the same tree but for the text of their names: the same forms, at the same spans.
spec fn same_type_definition(one: DeclarationKind, other: DeclarationKind) -> bool {
    match (one, other) {
        (DeclarationKind::AbstractType { name: a }, DeclarationKind::AbstractType { name: b }) => same_qualified_name(a, b),
        _ => match (type_head_of(one), type_head_of(other)) {
            (Some(a), Some(b)) => same_type_head(a, b) && same_type_body(one, other),
            _ => false,
        },
    }
}

/// A type definition from `start`, read one way: no other reading of it ends elsewhere, or is another tree but for the
/// text of its names.
spec fn one_type_definition(tokens: Seq<Token>, start: int, end: int, kind: DeclarationKind) -> bool {
    &&& type_definition_reads(tokens, start, end, kind)
    &&& forall|other_end: int, other: DeclarationKind| #[trigger] type_definition_reads(tokens, start, other_end, other)
        ==> other_end == end && same_type_definition(kind, other)
}

/// What a declaration from `start` that opens with `type` reads as: `typeDef`, one way. Of the other declarations this
/// says nothing.
spec fn type_declaration_read(tokens: Seq<Token>, start: int, end: int, kind: DeclarationKind) -> bool {
    kind_in(tokens, start) == TokenKind::Type ==> one_type_definition(tokens, start, end, kind)
}

/// Lower-case names read as `items_until` reads them after the `[` at `open`, with commas between them, are one token
/// each with a comma between each and the next, up to `close`.
proof fn parameters_from_items(reads: spec_fn(Seq<Token>, int, int, Name) -> bool, tokens: Seq<Token>, open: int, close: int, items: Seq<Name>)
    requires
        forall|from: int, to: int, one: Name| #[trigger] reads(tokens, from, to, one) ==> type_parameter_reads(tokens, from, to, one),
        comma_list(reads, tokens, open + 1, close, items),
    ensures
        items.len() > 0,
        close == open + 2 * items.len(),
        forall|item: int| 0 <= item < items.len() ==> #[trigger] parameter_at(tokens, open, items, item),
    decreases items.len(),
{
    if items.len() == 1 {
        assert(reads(tokens, open + 1, close, items[0]));
        assert forall|item: int| 0 <= item < items.len() implies #[trigger] parameter_at(tokens, open, items, item) by {
            assert(item == 0);
        }
    } else {
        let comma = choose|comma: int| #[trigger] kind_in(tokens, comma) == TokenKind::Comma
            && comma_list(reads, tokens, open + 1, comma, items.drop_last()) && reads(tokens, comma + 1, close, items.last());
        assert(reads(tokens, comma + 1, close, items.last()));
        parameters_from_items(reads, tokens, open, comma, items.drop_last());
        assert forall|item: int| 0 <= item < items.len() implies #[trigger] parameter_at(tokens, open, items, item) by {
            if item < items.len() - 1 {
                assert(parameter_at(tokens, open, items.drop_last(), item));
                assert(items.drop_last()[item] == items[item]);
            }
        }
    }
}

/// Parameters between brackets from one `[` are as many, at the same tokens: where the shorter list's `]` stands, the
/// longer has a comma.
proof fn parameters_alike(tokens: Seq<Token>, open: int, one: Seq<Name>, other: Seq<Name>)
    requires
        parameters_read(tokens, open, one),
        parameters_read(tokens, open, other),
    ensures
        one.len() == other.len(),
        forall|item: int| 0 <= item < one.len() ==> (#[trigger] one[item]).span == other[item].span,
{
    if one.len() < other.len() {
        assert(parameter_at(tokens, open, other, one.len() - 1));
    }
    if other.len() < one.len() {
        assert(parameter_at(tokens, open, one, other.len() - 1));
    }
    assert forall|item: int| 0 <= item < one.len() implies (#[trigger] one[item]).span == other[item].span by {
        assert(parameter_at(tokens, open, one, item));
        assert(parameter_at(tokens, open, other, item));
    }
}

/// Two heads from one token, each with a `=` right after it, are the same parts of the file and end at one token.
proof fn head_alike(tokens: Seq<Token>, start: int, one: TypeHead, other: TypeHead)
    requires
        type_head_reads(tokens, start, one),
        type_head_reads(tokens, start, other),
        kind_in(tokens, head_end(start, one)) == TokenKind::Equal,
        kind_in(tokens, head_end(start, other)) == TokenKind::Equal,
    ensures
        head_end(start, one) == head_end(start, other),
        same_type_head(one, other),
{
    names_alike(tokens, start, one.name, other.name);
    if one.parameters@.len() > 0 && other.parameters@.len() > 0 {
        parameters_alike(tokens, qualified_end(start, one.name), one.parameters@, other.parameters@);
    }
}

/// A variant starts with its label, a name.
proof fn variant_starts(tokens: Seq<Token>, start: int, end: int, variant: SumVariant)
    requires
        variant_reads(tokens, start, end, variant),
    ensures
        name_kind(kind_in(tokens, start)) || reserved_kind(kind_in(tokens, start)),
        start < end,
{
    let label = choose|label: QualifiedName| #[trigger] the_qualified_name(tokens, start, label) && variant.label == label.first
        && payload_reads(tokens, qualified_end(start, label), end, variant.payload);
    assert(identifier_reads(tokens, start, label.first));
    if let Some(payload) = variant.payload {
        type_takes_a_token(tokens, TypeBinding::Any, qualified_end(start, label) + 1, end - 1, payload);
    }
}

/// The first of some variants with a `|` between each and the next, as many as `count`, read from where they start, and
/// where more come after them, a `|`.
proof fn variants_take(tokens: Seq<Token>, start: int, end: int, variants: Seq<SumVariant>, count: int) -> (stop: int)
    requires
        variants_between(tokens, start, end, variants),
        1 <= count <= variants.len(),
    ensures
        variants_between(tokens, start, stop, variants.take(count)),
        count == variants.len() ==> stop == end,
        count < variants.len() ==> start < stop < end && kind_in(tokens, stop) == TokenKind::Pipe,
    decreases variants.len(),
{
    if count == variants.len() {
        assert(variants.take(count) =~= variants);
        end
    } else {
        let bar = choose|bar: int| start < bar < end && #[trigger] kind_in(tokens, bar) == TokenKind::Pipe
            && variants_between(tokens, start, bar, variants.drop_last())
            && variant_reads(tokens, bar + 1, end, variants.last());
        if count == variants.len() - 1 {
            assert(variants.take(count) =~= variants.drop_last());
            bar
        } else {
            let stop = variants_take(tokens, start, bar, variants.drop_last(), count);
            assert(variants.drop_last().take(count) =~= variants.take(count));
            stop
        }
    }
}

/// Variants start with a name.
proof fn variants_first(tokens: Seq<Token>, start: int, end: int, variants: Seq<SumVariant>)
    requires
        variants_between(tokens, start, end, variants),
    ensures
        name_kind(kind_in(tokens, start)) || reserved_kind(kind_in(tokens, start)),
{
    let stop = variants_take(tokens, start, end, variants, 1);
    assert(variants.take(1)[0] == variants[0]);
    assert(variant_reads(tokens, start, stop, variants.take(1)[0]));
    variant_starts(tokens, start, stop, variants.take(1)[0]);
}

/// A variant reads one way.
proof fn variant_alike(tokens: Seq<Token>, start: int, end1: int, one: SumVariant, end2: int, other: SumVariant)
    requires
        variant_reads(tokens, start, end1, one),
        variant_reads(tokens, start, end2, other),
    ensures
        end1 == end2,
        same_variant(one, other),
{
    let label1 = choose|label: QualifiedName| #[trigger] the_qualified_name(tokens, start, label) && one.label == label.first
        && payload_reads(tokens, qualified_end(start, label), end1, one.payload);
    let label2 = choose|label: QualifiedName| #[trigger] the_qualified_name(tokens, start, label) && other.label == label.first
        && payload_reads(tokens, qualified_end(start, label), end2, other.payload);
    names_alike(tokens, start, label1, label2);
    if let (Some(a), Some(b)) = (one.payload, other.payload) {
        let after = qualified_end(start, label1) + 1;
        one_type(tokens, TypeBinding::Any, after, end1 - 1, a, end2 - 1, b);
    }
}

/// Variants with a `|` between each and the next, as many on each side, from one token: they end at one token and are
/// alike, variant by variant.
proof fn variants_same(tokens: Seq<Token>, start: int, end1: int, variants1: Seq<SumVariant>, end2: int, variants2: Seq<SumVariant>)
    requires
        variants_between(tokens, start, end1, variants1),
        variants_between(tokens, start, end2, variants2),
        variants1.len() == variants2.len(),
    ensures
        end1 == end2,
        forall|variant: int| 0 <= variant < variants1.len() ==> same_variant(#[trigger] variants1[variant], variants2[variant]),
    decreases variants1.len(),
{
    if variants1.len() == 1 {
        variant_alike(tokens, start, end1, variants1[0], end2, variants2[0]);
    } else {
        let bar1 = choose|bar: int| start < bar < end1 && #[trigger] kind_in(tokens, bar) == TokenKind::Pipe
            && variants_between(tokens, start, bar, variants1.drop_last())
            && variant_reads(tokens, bar + 1, end1, variants1.last());
        let bar2 = choose|bar: int| start < bar < end2 && #[trigger] kind_in(tokens, bar) == TokenKind::Pipe
            && variants_between(tokens, start, bar, variants2.drop_last())
            && variant_reads(tokens, bar + 1, end2, variants2.last());
        variants_same(tokens, start, bar1, variants1.drop_last(), bar2, variants2.drop_last());
        variant_alike(tokens, bar1 + 1, end1, variants1.last(), end2, variants2.last());
        assert forall|variant: int| 0 <= variant < variants1.len() implies same_variant(#[trigger] variants1[variant],
            variants2[variant]) by {
            if variant < variants1.len() - 1 {
                assert(variants1.drop_last()[variant] == variants1[variant]);
                assert(variants2.drop_last()[variant] == variants2[variant]);
            }
        }
    }
}

/// Variants from one token, each list going on as far as a `|` does, are as many and alike: where the shorter stops, the
/// longer goes on with a `|`.
proof fn variants_alike(tokens: Seq<Token>, start: int, end1: int, variants1: Seq<SumVariant>, end2: int, variants2: Seq<SumVariant>)
    requires
        variants_between(tokens, start, end1, variants1),
        variants_between(tokens, start, end2, variants2),
        kind_in(tokens, end1) != TokenKind::Pipe,
        kind_in(tokens, end2) != TokenKind::Pipe,
    ensures
        end1 == end2,
        variants1.len() == variants2.len(),
        forall|variant: int| 0 <= variant < variants1.len() ==> same_variant(#[trigger] variants1[variant], variants2[variant]),
{
    if variants1.len() < variants2.len() {
        let stop = variants_take(tokens, start, end2, variants2, variants1.len() as int);
        variants_same(tokens, start, end1, variants1, stop, variants2.take(variants1.len() as int));
    } else if variants2.len() < variants1.len() {
        let stop = variants_take(tokens, start, end1, variants1, variants2.len() as int);
        variants_same(tokens, start, end2, variants2, stop, variants1.take(variants2.len() as int));
    } else {
        variants_same(tokens, start, end1, variants1, end2, variants2);
    }
}

/// A sum with no `|` first, two variants or more or a payload, has a `|` or a `(` right after its first label.
proof fn sum_first_name(tokens: Seq<Token>, start: int, end: int, variants: Seq<SumVariant>)
    requires
        variants_between(tokens, start, end, variants),
        variants.len() > 1 || variants[0].payload is Some,
    ensures
        exists|name: QualifiedName| #[trigger] the_qualified_name(tokens, start, name) && {
            let after = kind_in(tokens, qualified_end(start, name));
            after == TokenKind::Pipe || after == TokenKind::LeftParen
        },
{
    let stop = variants_take(tokens, start, end, variants, 1);
    let first = variants.take(1)[0];
    assert(first == variants[0]);
    assert(variant_reads(tokens, start, stop, first));
    let label = choose|label: QualifiedName| #[trigger] the_qualified_name(tokens, start, label) && first.label == label.first
        && payload_reads(tokens, qualified_end(start, label), stop, first.payload);
    assert(the_qualified_name(tokens, start, label));
}

/// What two readings of a type definition say after one `=` ends at one token and is the same tree but for the text of
/// its names.
proof fn type_body_alike(tokens: Seq<Token>, at: int, end1: int, one: DeclarationKind, end2: int, other: DeclarationKind)
    requires
        type_body_reads(tokens, at, end1, one),
        type_body_reads(tokens, at, end2, other),
    ensures
        end1 == end2,
        same_type_body(one, other),
{
    sum_or_bare_seen(tokens, at, end1, one);
    sum_or_bare_seen(tokens, at, end2, other);
    match (one, other) {
        (DeclarationKind::TypeAlias { aliased: a, .. }, DeclarationKind::TypeAlias { aliased: b, .. }) => {
            one_type(tokens, TypeBinding::Any, at, end1, a, end2, b);
        },
        (DeclarationKind::BareTypeName { target: a, .. }, DeclarationKind::BareTypeName { target: b, .. }) => {
            let name1 = choose|name: QualifiedName| #[trigger] the_qualified_name(tokens, at, name)
                && a == name.first && end1 == qualified_end(at, name) && ends_a_declaration(kind_in(tokens, end1));
            let name2 = choose|name: QualifiedName| #[trigger] the_qualified_name(tokens, at, name)
                && b == name.first && end2 == qualified_end(at, name) && ends_a_declaration(kind_in(tokens, end2));
            names_alike(tokens, at, name1, name2);
        },
        (DeclarationKind::BareTypeName { target: a, .. }, DeclarationKind::SumType { variants: b, .. }) => {
            bare_not_sum(tokens, at, end1, one, end2, b@);
        },
        (DeclarationKind::SumType { variants: a, .. }, DeclarationKind::BareTypeName { target: b, .. }) => {
            bare_not_sum(tokens, at, end2, other, end1, a@);
        },
        (DeclarationKind::SumType { variants: a, .. }, DeclarationKind::SumType { variants: b, .. }) => {
            sums_alike(tokens, at, end1, a@, end2, b@);
        },
        _ => {},
    }
}

/// A bare name or a sum after a type definition's `=` starts as one does: an alias stands only where neither can.
proof fn sum_or_bare_seen(tokens: Seq<Token>, at: int, end: int, kind: DeclarationKind)
    requires
        type_body_reads(tokens, at, end, kind),
    ensures
        kind is BareTypeName || kind is SumType ==> sum_or_bare_at(tokens, at),
{
    match kind {
        DeclarationKind::BareTypeName { target, .. } => {
            let name = choose|name: QualifiedName| #[trigger] the_qualified_name(tokens, at, name)
                && target == name.first && end == qualified_end(at, name) && ends_a_declaration(kind_in(tokens, end));
            assert(the_qualified_name(tokens, at, name));
        },
        DeclarationKind::SumType { variants, .. } => {
            if kind_in(tokens, at) != TokenKind::Pipe {
                sum_first_name(tokens, at, end, variants@);
            }
        },
        _ => {},
    }
}

/// A bare name is no sum: a sum starts with a `|`, which no name is, or has a `|` or a `(` after its first label, which
/// can't stand after a whole declaration.
proof fn bare_not_sum(tokens: Seq<Token>, at: int, end1: int, bare: DeclarationKind, end2: int, variants: Seq<SumVariant>)
    requires
        bare is BareTypeName,
        type_body_reads(tokens, at, end1, bare),
        sum_reads(tokens, at, end2, variants),
    ensures
        false,
{
    if let DeclarationKind::BareTypeName { target, .. } = bare {
        let name1 = choose|name: QualifiedName| #[trigger] the_qualified_name(tokens, at, name)
            && target == name.first && end1 == qualified_end(at, name) && ends_a_declaration(kind_in(tokens, end1));
        assert(identifier_reads(tokens, at, name1.first));
        if kind_in(tokens, at) != TokenKind::Pipe {
            sum_first_name(tokens, at, end2, variants);
            let name2 = choose|name: QualifiedName| #[trigger] the_qualified_name(tokens, at, name) && {
                let after = kind_in(tokens, qualified_end(at, name));
                after == TokenKind::Pipe || after == TokenKind::LeftParen
            };
            names_alike(tokens, at, name1, name2);
        }
    }
}

/// Two sums from one token are as many variants, alike: both start with a `|`, or neither, as a variant starts with a
/// name.
proof fn sums_alike(tokens: Seq<Token>, at: int, end1: int, variants1: Seq<SumVariant>, end2: int, variants2: Seq<SumVariant>)
    requires
        sum_reads(tokens, at, end1, variants1),
        sum_reads(tokens, at, end2, variants2),
    ensures
        end1 == end2,
        variants1.len() == variants2.len(),
        forall|variant: int| 0 <= variant < variants1.len() ==> same_variant(#[trigger] variants1[variant], variants2[variant]),
{
    if kind_in(tokens, at) == TokenKind::Pipe {
        if variants_between(tokens, at, end1, variants1) {
            variants_first(tokens, at, end1, variants1);
        }
        if variants_between(tokens, at, end2, variants2) {
            variants_first(tokens, at, end2, variants2);
        }
        variants_alike(tokens, at + 1, end1, variants1, end2, variants2);
    } else {
        variants_alike(tokens, at, end1, variants1, end2, variants2);
    }
}

/// An abstract type has neither `=` nor `[` after its name, and a head has one of them, so neither reads as the other.
proof fn headed_not_abstract(tokens: Seq<Token>, start: int, end1: int, one: DeclarationKind, end2: int, other: DeclarationKind)
    requires
        type_definition_reads(tokens, start, end1, one),
        type_definition_reads(tokens, start, end2, other),
        type_head_of(one) is Some,
        type_head_of(other) is None,
    ensures
        false,
{
    if let (Some(head), DeclarationKind::AbstractType { name }) = (type_head_of(one), other) {
        names_alike(tokens, start + 1, head.name, name);
    }
}

/// A type definition reads one way: two readings from one `type` end at one token and are the same tree but for the
/// text of their names.
proof fn type_definition_alike(tokens: Seq<Token>, start: int, end1: int, one: DeclarationKind, end2: int, other: DeclarationKind)
    requires
        type_definition_reads(tokens, start, end1, one),
        type_definition_reads(tokens, start, end2, other),
    ensures
        end1 == end2,
        same_type_definition(one, other),
{
    match (type_head_of(one), type_head_of(other)) {
        (Some(a), Some(b)) => {
            head_alike(tokens, start + 1, a, b);
            type_body_alike(tokens, head_end(start + 1, a) + 1, end1, one, end2, other);
        },
        (Some(_), None) => headed_not_abstract(tokens, start, end1, one, end2, other),
        (None, Some(_)) => headed_not_abstract(tokens, start, end2, other, end1, one),
        (None, None) => {
            if let (DeclarationKind::AbstractType { name: a }, DeclarationKind::AbstractType { name: b }) = (one, other) {
                names_alike(tokens, start + 1, a, b);
            }
        },
    }
}

/// So a type definition read is the only reading.
proof fn type_definition_once(tokens: Seq<Token>, start: int, end: int, kind: DeclarationKind)
    requires
        type_definition_reads(tokens, start, end, kind),
    ensures
        one_type_definition(tokens, start, end, kind),
{
    assert forall|other_end: int, other: DeclarationKind| #[trigger] type_definition_reads(tokens, start, other_end, other)
        implies other_end == end && same_type_definition(kind, other) by {
        type_definition_alike(tokens, start, end, kind, other_end, other);
    }
}

/// One more variant after those before it, past a `|` if there were any.
proof fn variants_grow(
    tokens: Seq<Token>,
    first: int,
    at: int,
    end: int,
    name: QualifiedName,
    before: Seq<SumVariant>,
    variants: Seq<SumVariant>,
)
    requires
        the_qualified_name(tokens, at, name),
        name.first == variants.last().label,
        payload_reads(tokens, qualified_end(at, name), end, variants.last().payload),
        variants.len() == before.len() + 1,
        variants.drop_last() == before,
        before.len() == 0 && at == first || before.len() > 0 && kind_in(tokens, at - 1) == TokenKind::Pipe
            && variants_between(tokens, first, at - 1, before),
    ensures
        variants_between(tokens, first, end, variants),
        at < end,
{
    assert(variant_reads(tokens, at, end, variants.last()));
    variant_starts(tokens, at, end, variants.last());
    if before.len() == 0 {
        assert(variants[0] == variants.last());
    } else {
        assert(kind_in(tokens, at - 1) == TokenKind::Pipe);
    }
}

/// Without a `|` first, the parser reads a sum where the first name has a `|` or a `(` after it: then the sum has two
/// variants or more, or a payload, since a variant with none has no `(` after it and the sum goes on at a `|`.
proof fn sum_goes_on(tokens: Seq<Token>, start: int, end: int, variants: Seq<SumVariant>)
    requires
        variants_between(tokens, start, end, variants),
        kind_in(tokens, end) != TokenKind::Pipe,
        kind_in(tokens, name_pairs_end(tokens, start + 1)) == TokenKind::Pipe
            || kind_in(tokens, name_pairs_end(tokens, start + 1)) == TokenKind::LeftParen,
    ensures
        variants.len() > 1 || variants[0].payload is Some,
{
    if variants.len() == 1 {
        assert(variant_reads(tokens, start, end, variants[0]));
        let label = choose|label: QualifiedName| #[trigger] the_qualified_name(tokens, start, label)
            && variants[0].label == label.first && payload_reads(tokens, qualified_end(start, label), end, variants[0].payload);
        pairs_reach(tokens, start, label, 0);
    }
}

/// Where the parser finds no `|` after the `=`, and no name there with a `|`, a `(` or what may stand after a whole
/// declaration after its `:: name` pairs, no sum or bare name stands there.
proof fn alias_stands(tokens: Seq<Token>, at: int)
    requires
        kind_in(tokens, at) != TokenKind::Pipe,
        name_kind(kind_in(tokens, at)) || reserved_kind(kind_in(tokens, at)) ==> {
            let after = kind_in(tokens, name_pairs_end(tokens, at + 1));
            after != TokenKind::Pipe && after != TokenKind::LeftParen && !ends_a_declaration(after)
        },
    ensures
        !sum_or_bare_at(tokens, at),
{
    assert forall|name: QualifiedName| #[trigger] the_qualified_name(tokens, at, name) implies {
        let after = kind_in(tokens, qualified_end(at, name));
        !(after == TokenKind::Pipe || after == TokenKind::LeftParen || ends_a_declaration(after))
    } by {
        assert(identifier_reads(tokens, at, name.first));
        pairs_reach(tokens, at, name, 0);
    }
}

/// A name the parser reads after the `=` as far as the grammar reads it, with what may stand after a whole declaration
/// after its `:: name` pairs, is a bare name.
proof fn bare_name_read(tokens: Seq<Token>, at: int, end: int, name: QualifiedName)
    requires
        the_qualified_name(tokens, at, name),
        end == qualified_end(at, name),
        ends_a_declaration(kind_in(tokens, name_pairs_end(tokens, at + 1))),
    ensures
        ends_a_declaration(kind_in(tokens, end)),
{
    pairs_reach(tokens, at, name, 0);
}

// ---- expressions, where no body is owed ----
//
// Quint's `expr` rule, for the forms the parser reads by the tokens alone and that open no body: a literal, a name, a
// call, `-`, parentheses, the unit, a tuple and a list, and from them the links that go on as far as their precedence
// lets them: an operator between two expressions, the infix ones as `infix_table` has them and `=`, which Quint reads
// and complains of, and after an expression `.name`, `.name(...)` and `[e]`. The chain grows to the left, the last
// link outermost. Where a form listed later reads the same tokens as an earlier one, these say by what comes after it
// which one the parser takes: a name with a `(` after it is a call, one with `=>` or `'` after it is no name alone, a
// parenthesis with `=>` after its `)` is a lambda's, and a `[` goes on from an expression only where it holds one.

/// A token none of these forms holds: what opens a lambda, a record, braces or a block, an assignment's `'`, `if`,
/// `all`, `any`, `match`, and a word a definition opens with.
spec fn opens_another_form(kind: TokenKind) -> bool {
    kind == TokenKind::FatArrow || kind == TokenKind::LeftBrace || kind == TokenKind::Prime || kind == TokenKind::If
        || kind == TokenKind::All || kind == TokenKind::Any || kind == TokenKind::Match || definition_word(kind)
}

/// The tokens from `start` to `end`, `end` included, hold none of those.
spec fn plain_stretch(tokens: Seq<Token>, start: int, end: int) -> bool {
    forall|at: int| start <= at <= end ==> #[trigger] plain_at(tokens, at)
}

/// The token at `at` opens none of those forms: a term of its own, so that a stretch's forall fires only where a proof
/// names a token this way, and not at each token the proof mentions.
spec fn plain_at(tokens: Seq<Token>, at: int) -> bool {
    !opens_another_form(kind_in(tokens, at))
}

/// The operator a token reads as between two expressions, how tightly it holds and what its right side is asked for:
/// an infix one, or `=`, read as `==` and complained of.
spec fn binary_at(kind: TokenKind) -> Option<(BinaryOperator, Binding, Binding)> {
    if kind == TokenKind::Equal {
        Some((BinaryOperator::Equal, Binding::SingleEqual, Binding::Comparison))
    } else {
        infix_table(kind)
    }
}

/// A `[` at `at` that indexes what comes before it: no comma stands right inside it, and it is no `[]`.
spec fn indexes_at(tokens: Seq<Token>, at: int) -> bool {
    &&& kind_in(tokens, at) == TokenKind::LeftBracket
    &&& tokens[at].group.commas == 0
    &&& kind_in(tokens, at + 1) != TokenKind::RightBracket
}

/// An expression asked for `floor` goes on at this token: at a `.`, at a `[` that indexes, or at an operator between
/// two expressions where its precedence lets it.
spec fn expr_goes_on_at(tokens: Seq<Token>, floor: Binding, at: int) -> bool {
    ||| kind_in(tokens, at) == TokenKind::Dot
    ||| indexes_at(tokens, at)
    ||| binary_at(kind_in(tokens, at)) is Some && tightness(binary_at(kind_in(tokens, at))->Some_0.1) >= tightness(floor)
}

/// A word that names an operator after a dot or before its arguments by itself: `and`, `or`, `iff`, `implies`,
/// `leadsTo`.
spec fn operator_word(kind: TokenKind) -> bool {
    kind == TokenKind::And || kind == TokenKind::Or || kind == TokenKind::Iff || kind == TokenKind::Implies
        || kind == TokenKind::LeadsTo
}

/// What a dot is followed by, from `at`: an operator word, which is a name alone, or a qualified name as far as the
/// grammar reads it.
spec fn after_dot_reads(tokens: Seq<Token>, at: int, name: QualifiedName) -> bool {
    if operator_word(kind_in(tokens, at)) {
        &&& 0 <= at < tokens.len()
        &&& name.rest@.len() == 0
        &&& name.first.span == span_of(tokens[at])
    } else {
        the_qualified_name(tokens, at, name)
    }
}

/// `expr`, asked for `floor`, read from `start` to `end`, and stopping where the grammar does.
spec fn expr_reads(tokens: Seq<Token>, floor: Binding, start: int, end: int, read: Expr) -> bool
    decreases end - start, 5nat,
{
    expr_chain_reads(tokens, floor, start, end, read) && !expr_goes_on_at(tokens, floor, end)
}

/// An expression and the links after it as far as `end`: a reading before any link, or a link of what comes before it
/// on to what comes after it.
spec fn expr_chain_reads(tokens: Seq<Token>, floor: Binding, start: int, end: int, read: Expr) -> bool
    decreases end - start, 4nat,
{
    ||| primary_expr_reads(tokens, start, end, read)
    ||| 0 <= start < end <= tokens.len() && read.span == span_over(tokens, start, end) && match read.kind {
        ExprKind::Binary { operator, left, right } => exists|link: int| start < link < end
            && #[trigger] binary_at(kind_in(tokens, link)) is Some
            && binary_at(kind_in(tokens, link))->Some_0.0 == operator
            && tightness(binary_at(kind_in(tokens, link))->Some_0.1) >= tightness(floor)
            && expr_chain_reads(tokens, floor, start, link, *left)
            && expr_reads(tokens, binary_at(kind_in(tokens, link))->Some_0.2, link + 1, end, *right),
        ExprKind::Field { record, field } => exists|dot: int| start < dot < end
            && #[trigger] kind_in(tokens, dot) == TokenKind::Dot
            && expr_chain_reads(tokens, floor, start, dot, *record)
            && after_dot_reads(tokens, dot + 1, field) && end == qualified_end(dot + 1, field)
            && kind_in(tokens, end) != TokenKind::LeftParen,
        ExprKind::TupleItem { tuple, item: _ } => start < end - 2 && kind_in(tokens, end - 2) == TokenKind::Dot
            && expr_chain_reads(tokens, floor, start, end - 2, *tuple)
            && (exists|name: QualifiedName| #[trigger] after_dot_reads(tokens, end - 1, name) && name.rest@.len() == 0)
            && kind_in(tokens, end) != TokenKind::LeftParen,
        ExprKind::MethodCall { receiver, operator, arguments } => exists|dot: int| start < dot < end
            && #[trigger] kind_in(tokens, dot) == TokenKind::Dot
            && expr_chain_reads(tokens, floor, start, dot, *receiver)
            && after_dot_reads(tokens, dot + 1, operator)
            && kind_in(tokens, qualified_end(dot + 1, operator)) == TokenKind::LeftParen
            && kind_in(tokens, end - 1) == TokenKind::RightParen && qualified_end(dot + 1, operator) < end - 1
            && (arguments@.len() == 0 && end == qualified_end(dot + 1, operator) + 2
                || arguments@.len() > 0 && exprs_listed(tokens, qualified_end(dot + 1, operator), end - 1, arguments@, false)),
        ExprKind::Index { list, index } => exists|open: int| start < open && open + 1 < end - 1
            && #[trigger] indexes_at(tokens, open)
            && expr_chain_reads(tokens, floor, start, open, *list)
            && kind_in(tokens, end - 1) == TokenKind::RightBracket
            && expr_reads(tokens, Binding::Any, open + 1, end - 1, *index),
        _ => false,
    }
}

/// One of the readings before any link.
spec fn primary_expr_reads(tokens: Seq<Token>, start: int, end: int, read: Expr) -> bool
    decreases end - start, 3nat,
{
    &&& 0 <= start < end <= tokens.len()
    &&& read.span == span_over(tokens, start, end)
    &&& primary_expr_kind_reads(tokens, start, end, read.kind)
}

spec fn primary_expr_kind_reads(tokens: Seq<Token>, start: int, end: int, kind: ExprKind) -> bool
    decreases end - start, 2nat,
{
    let first = kind_in(tokens, start);
    if !(0 <= start < end) {
        false
    } else {
        ||| first == TokenKind::Integer && end == start + 1 && kind is Integer
        ||| first == TokenKind::Boolean && end == start + 1 && kind is Boolean
        ||| first == TokenKind::Text && end == start + 1 && kind is Text
        ||| first == TokenKind::Minus && (kind matches ExprKind::Negate(operand)
            && expr_reads(tokens, Binding::Negation, start + 1, end, *operand))
        ||| first == TokenKind::LeftParen && parenthesized_expr_reads(tokens, start, end, kind)
            && opens_no_lambda(tokens, start)
        ||| first == TokenKind::LeftParen && lambda_in_parens_reads(tokens, start, end, kind)
        ||| first == TokenKind::LeftBracket && list_expr_reads(tokens, start, end, kind)
        ||| (name_kind(first) || reserved_kind(first)) && named_expr_reads(tokens, start, end, kind)
            && !block_word_at(tokens, start) && (first == TokenKind::Match ==> match_calls_at(tokens, start))
        ||| first == TokenKind::Match && !match_calls_at(tokens, start) && match_reads(tokens, start, end, kind)
        ||| block_word_at(tokens, start) && block_reads(tokens, start, end, kind)
        ||| first == TokenKind::If && if_reads(tokens, start, end, kind)
        ||| first == TokenKind::LeftBrace && braced_reads(tokens, start, end, kind)
        ||| first == TokenKind::Hole && hole_lambda_reads(tokens, start, end, kind)
        ||| definition_word(first) && let_reads(tokens, start, end, kind)
    }
}

/// What a `(` at `start` opens where no `=>` comes after its `)`: `()`, a tuple `'(' expr ',' expr (',' expr)* ','?
/// ')'`, or one expression in parentheses, which is that expression.
/// Where a `=>` does come after it, `paren_before_arrow` reads the same forms.
spec fn parenthesized_expr_reads(tokens: Seq<Token>, start: int, end: int, kind: ExprKind) -> bool
    decreases end - start, 1nat,
{
    paren_before_arrow(tokens, start, end, kind) || 0 <= start && start + 1 < end && kind_in(tokens, end - 1) == TokenKind::RightParen
        && kind_in(tokens, end) != TokenKind::FatArrow && {
        ||| kind is Unit && end == start + 2
        ||| kind matches ExprKind::Tuple(items) && items@.len() >= 2 && exprs_listed(tokens, start, end - 1, items@, true)
        ||| expr_reads(tokens, Binding::Any, start + 1, end - 1, Expr { kind, span: span_over(tokens, start + 1, end - 1) })
    }
}

/// `'[' (expr (',' expr)*)? ','? ']'` from the `[` at `start`.
spec fn list_expr_reads(tokens: Seq<Token>, start: int, end: int, kind: ExprKind) -> bool
    decreases end - start, 1nat,
{
    0 <= start && start + 1 < end && kind_in(tokens, end - 1) == TokenKind::RightBracket && match kind {
        ExprKind::List(items) => expressions_in(tokens, start, end - 1, items@),
        _ => false,
    }
}

/// What starts with a name: a call `normalCallName '(' argList? ')'`, where a `(` comes after the name, or else the
/// name, where no `=>` or `'` comes after it either.
spec fn named_expr_reads(tokens: Seq<Token>, start: int, end: int, kind: ExprKind) -> bool
    decreases end - start, 1nat,
{
    match kind {
        ExprKind::Name(name) => the_qualified_name(tokens, start, name) && end == qualified_end(start, name)
            && kind_in(tokens, end) != TokenKind::LeftParen && kind_in(tokens, end) != TokenKind::FatArrow
            && kind_in(tokens, end) != TokenKind::Prime,
        ExprKind::Call { operator, arguments } => the_qualified_name(tokens, start, operator)
            && kind_in(tokens, qualified_end(start, operator)) == TokenKind::LeftParen
            && kind_in(tokens, end - 1) == TokenKind::RightParen && qualified_end(start, operator) < end - 1
            && expressions_in(tokens, qualified_end(start, operator), end - 1, arguments@),
        ExprKind::Lambda { parameters, body } => parameters@.len() == 1 && (parameters@[0] matches Binder::Named(name)
            && the_qualified_name(tokens, start, name) && kind_in(tokens, qualified_end(start, name)) == TokenKind::FatArrow
            && qualified_end(start, name) + 1 < end
            && expr_reads(tokens, Binding::Any, qualified_end(start, name) + 1, end, *body)),
        ExprKind::Assign { variable, value } => the_qualified_name(tokens, start, variable)
            && kind_in(tokens, qualified_end(start, variable)) == TokenKind::Prime
            && kind_in(tokens, qualified_end(start, variable) + 1) == TokenKind::Equal
            && qualified_end(start, variable) + 2 < end
            && expr_reads(tokens, Binding::Comparison, qualified_end(start, variable) + 2, end, *value),
        _ => false,
    }
}

/// Between the bracket at `open` and the one at `close`: nothing, a comma alone, or expressions with commas between
/// them and perhaps one after the last.
spec fn expressions_in(tokens: Seq<Token>, open: int, close: int, items: Seq<Expr>) -> bool
    decreases close - open, 8nat,
{
    ||| items.len() == 0 && (close == open + 1 || close == open + 2 && kind_in(tokens, open + 1) == TokenKind::Comma)
    ||| items.len() > 0 && exprs_listed(tokens, open, close, items, true)
}

/// Between the bracket at `open` and the one at `close`, expressions with commas between them, and if `trailing` says so
/// perhaps a comma after the last.
spec fn exprs_listed(tokens: Seq<Token>, open: int, close: int, items: Seq<Expr>, trailing: bool) -> bool
    decreases close - open, 7nat,
{
    ||| open < close && exprs_between(tokens, open + 1, close, items)
    ||| trailing && open + 1 < close && kind_in(tokens, close - 1) == TokenKind::Comma
        && exprs_between(tokens, open + 1, close - 1, items)
}

/// Expressions with commas between them from `start` to `end`.
spec fn exprs_between(tokens: Seq<Token>, start: int, end: int, items: Seq<Expr>) -> bool
    decreases end - start, 6nat,
{
    if items.len() == 0 || !(start < end) {
        false
    } else if items.len() == 1 {
        expr_reads(tokens, Binding::Any, start, end, items[0])
    } else {
        exists|comma: int| start < comma < end && #[trigger] kind_in(tokens, comma) == TokenKind::Comma
            && exprs_between(tokens, start, comma, items.drop_last())
            && expr_reads(tokens, Binding::Any, comma + 1, end, items.last())
    }
}

/// Two expressions are the same tree but for the text of their names and literals, which is the file's at each span:
/// the same forms, at the same spans. Whether a name after a dot is a field or a tuple item, its text says.
spec fn same_expr(one: Expr, other: Expr) -> bool
    decreases one,
{
    &&& one.span == other.span
    &&& match (one.kind, other.kind) {
        (ExprKind::Name(a), ExprKind::Name(b)) => same_qualified_name(a, b),
        (ExprKind::Integer(_), ExprKind::Integer(_)) => true,
        (ExprKind::Boolean(_), ExprKind::Boolean(_)) => true,
        (ExprKind::Text(_), ExprKind::Text(_)) => true,
        (ExprKind::Unit, ExprKind::Unit) => true,
        (ExprKind::Negate(a), ExprKind::Negate(b)) => same_expr(*a, *b),
        (ExprKind::Call { operator: a, arguments: x }, ExprKind::Call { operator: b, arguments: y }) =>
            same_qualified_name(a, b) && x@.len() == y@.len()
                && forall|item: int| 0 <= item < x@.len() ==> same_expr(#[trigger] x@[item], y@[item]),
        (ExprKind::Tuple(x), ExprKind::Tuple(y)) =>
            x@.len() == y@.len() && forall|item: int| 0 <= item < x@.len() ==> same_expr(#[trigger] x@[item], y@[item]),
        (ExprKind::List(x), ExprKind::List(y)) =>
            x@.len() == y@.len() && forall|item: int| 0 <= item < x@.len() ==> same_expr(#[trigger] x@[item], y@[item]),
        (ExprKind::Binary { operator: o, left: l, right: r }, ExprKind::Binary { operator: p, left: m, right: q }) =>
            o == p && same_expr(*l, *m) && same_expr(*r, *q),
        (ExprKind::Field { record: r, field: a }, ExprKind::Field { record: q, field: b }) =>
            same_expr(*r, *q) && same_qualified_name(a, b),
        (ExprKind::Field { record: r, field: a }, ExprKind::TupleItem { tuple: q, item: _ }) =>
            same_expr(*r, *q) && a.rest@.len() == 0,
        (ExprKind::TupleItem { tuple: r, item: _ }, ExprKind::Field { record: q, field: b }) =>
            same_expr(*r, *q) && b.rest@.len() == 0,
        (ExprKind::TupleItem { tuple: r, item: _ }, ExprKind::TupleItem { tuple: q, item: _ }) => same_expr(*r, *q),
        (ExprKind::MethodCall { receiver: r, operator: a, arguments: x },
            ExprKind::MethodCall { receiver: q, operator: b, arguments: y }) =>
            same_expr(*r, *q) && same_qualified_name(a, b) && x@.len() == y@.len()
                && forall|item: int| 0 <= item < x@.len() ==> same_expr(#[trigger] x@[item], y@[item]),
        (ExprKind::Index { list: r, index: i }, ExprKind::Index { list: q, index: j }) =>
            same_expr(*r, *q) && same_expr(*i, *j),
        (ExprKind::Lambda { parameters: x, body: a }, ExprKind::Lambda { parameters: y, body: b }) =>
            same_binders(x@, y@) && same_expr(*a, *b),
        (ExprKind::TupleLambda { parameters: x, body: a }, ExprKind::TupleLambda { parameters: y, body: b }) =>
            same_binders(x@, y@) && same_expr(*a, *b),
        (ExprKind::Assign { variable: a, value: x }, ExprKind::Assign { variable: b, value: y }) =>
            same_qualified_name(a, b) && same_expr(*x, *y),
        (ExprKind::AndBlock(x), ExprKind::AndBlock(y)) =>
            x@.len() == y@.len() && forall|item: int| 0 <= item < x@.len() ==> same_expr(#[trigger] x@[item], y@[item]),
        (ExprKind::OrBlock(x), ExprKind::OrBlock(y)) =>
            x@.len() == y@.len() && forall|item: int| 0 <= item < x@.len() ==> same_expr(#[trigger] x@[item], y@[item]),
        (ExprKind::All(x), ExprKind::All(y)) =>
            x@.len() == y@.len() && forall|item: int| 0 <= item < x@.len() ==> same_expr(#[trigger] x@[item], y@[item]),
        (ExprKind::Any(x), ExprKind::Any(y)) =>
            x@.len() == y@.len() && forall|item: int| 0 <= item < x@.len() ==> same_expr(#[trigger] x@[item], y@[item]),
        (ExprKind::If { branches: x, otherwise: a }, ExprKind::If { branches: y, otherwise: b }) =>
            x@.len() == y@.len() && same_expr(*a, *b) && forall|item: int| 0 <= item < x@.len()
                ==> same_expr((#[trigger] x@[item]).condition, y@[item].condition) && same_expr(x@[item].then, y@[item].then),
        (ExprKind::Record { spread: s, fields: x }, ExprKind::Record { spread: t, fields: y }) =>
            (s is None && t is None || s is Some && t is Some && same_expr(*s->Some_0, *t->Some_0))
                && x@.len() == y@.len() && forall|item: int| 0 <= item < x@.len()
                ==> (#[trigger] x@[item]).label.span == y@[item].label.span && same_expr(x@[item].value, y@[item].value),
        (ExprKind::Match { scrutinee: a, arms: x }, ExprKind::Match { scrutinee: b, arms: y }) =>
            same_expr(*a, *b) && x@.len() == y@.len() && forall|item: int| 0 <= item < x@.len()
                ==> same_arm_pattern((#[trigger] x@[item]).pattern, y@[item].pattern) && same_expr(x@[item].body, y@[item].body),
        (ExprKind::Let { definitions: x, body: a }, ExprKind::Let { definitions: y, body: b }) =>
            same_expr(*a, *b) && x@.len() == y@.len() && forall|item: int| 0 <= item < x@.len()
                ==> match (#[trigger] x@[item], y@[item]) {
                    (Definition::Operator(p), Definition::Operator(q)) => p.qualifier == q.qualifier
                        && same_qualified_name(p.name, q.name) && same_signature(p.signature, q.signature) && p.span == q.span
                        && match (p.body, q.body) {
                            (Some(u), Some(v)) => same_expr(u, v),
                            (None, None) => true,
                            _ => false,
                        },
                    (Definition::Destructuring(p), Definition::Destructuring(q)) => p.pure == q.pure
                        && same_pattern(p.pattern, q.pattern) && same_expr(p.value, q.value) && p.span == q.span,
                    _ => false,
                },
        _ => false,
    }
}

// ---- one reading of an expression ----

/// A token an expression can start with.
spec fn starts_an_expr(kind: TokenKind) -> bool {
    kind == TokenKind::Integer || kind == TokenKind::Boolean || kind == TokenKind::Text || kind == TokenKind::Minus
        || kind == TokenKind::LeftParen || kind == TokenKind::LeftBracket || name_kind(kind) || reserved_kind(kind)
        || kind == TokenKind::LeftBrace || kind == TokenKind::If || kind == TokenKind::All || kind == TokenKind::Any
        || kind == TokenKind::Hole || definition_word(kind)
}

/// What a link joins on to: what comes before its operator, its dot or its `[`.
spec fn expr_left_of(read: Expr) -> Expr {
    match read.kind {
        ExprKind::Binary { operator: _, left, right: _ } => *left,
        ExprKind::Field { record, field: _ } => *record,
        ExprKind::TupleItem { tuple, item: _ } => *tuple,
        ExprKind::MethodCall { receiver, operator: _, arguments: _ } => *receiver,
        ExprKind::Index { list, index: _ } => *list,
        _ => read,
    }
}

/// A chain read to `end` whose last link is at `link`: a chain before it, and the link's own part after it.
spec fn expr_linked_at(tokens: Seq<Token>, floor: Binding, start: int, link: int, end: int, read: Expr) -> bool {
    &&& 0 <= start < link < end <= tokens.len()
    &&& read.span == span_over(tokens, start, end)
    &&& match read.kind {
        ExprKind::Binary { operator, left, right } => binary_at(kind_in(tokens, link)) is Some
            && binary_at(kind_in(tokens, link))->Some_0.0 == operator
            && tightness(binary_at(kind_in(tokens, link))->Some_0.1) >= tightness(floor)
            && expr_chain_reads(tokens, floor, start, link, *left)
            && expr_reads(tokens, binary_at(kind_in(tokens, link))->Some_0.2, link + 1, end, *right),
        ExprKind::Field { record, field } => kind_in(tokens, link) == TokenKind::Dot
            && expr_chain_reads(tokens, floor, start, link, *record)
            && after_dot_reads(tokens, link + 1, field) && end == qualified_end(link + 1, field)
            && kind_in(tokens, end) != TokenKind::LeftParen,
        ExprKind::TupleItem { tuple, item: _ } => link == end - 2 && kind_in(tokens, link) == TokenKind::Dot
            && expr_chain_reads(tokens, floor, start, link, *tuple)
            && (exists|name: QualifiedName| #[trigger] after_dot_reads(tokens, end - 1, name) && name.rest@.len() == 0)
            && kind_in(tokens, end) != TokenKind::LeftParen,
        ExprKind::MethodCall { receiver, operator, arguments } => kind_in(tokens, link) == TokenKind::Dot
            && expr_chain_reads(tokens, floor, start, link, *receiver)
            && after_dot_reads(tokens, link + 1, operator)
            && kind_in(tokens, qualified_end(link + 1, operator)) == TokenKind::LeftParen
            && kind_in(tokens, end - 1) == TokenKind::RightParen && qualified_end(link + 1, operator) < end - 1
            && (arguments@.len() == 0 && end == qualified_end(link + 1, operator) + 2
                || arguments@.len() > 0 && exprs_listed(tokens, qualified_end(link + 1, operator), end - 1, arguments@, false)),
        ExprKind::Index { list, index } => link + 1 < end - 1 && indexes_at(tokens, link)
            && expr_chain_reads(tokens, floor, start, link, *list)
            && kind_in(tokens, end - 1) == TokenKind::RightBracket
            && expr_reads(tokens, Binding::Any, link + 1, end - 1, *index),
        _ => false,
    }
}

/// `node`, read from `start` to `at`, is on the left spine of the chain `read` read to `end`: it is that chain, or is
/// on the spine of what the chain's last link joins on to.
spec fn on_expr_spine(tokens: Seq<Token>, floor: Binding, start: int, at: int, node: Expr, end: int, read: Expr) -> bool
    decreases end - at,
{
    if at == end {
        node == read
    } else {
        at < end && exists|link: int| at <= link < end && #[trigger] expr_linked_at(tokens, floor, start, link, end, read)
            && on_expr_spine(tokens, floor, start, at, node, link, expr_left_of(read))
    }
}

/// A chain linked at `link`: what it joins on to, and that the chain goes on there.
proof fn expr_link_parts(tokens: Seq<Token>, floor: Binding, start: int, link: int, end: int, read: Expr)
    requires
        expr_linked_at(tokens, floor, start, link, end, read),
    ensures
        expr_chain_reads(tokens, floor, start, link, expr_left_of(read)),
        expr_goes_on_at(tokens, floor, link),
{
}

/// A chain that is no reading before any link has a last link.
proof fn expr_chain_linked(tokens: Seq<Token>, floor: Binding, start: int, end: int, read: Expr) -> (link: int)
    requires
        expr_chain_reads(tokens, floor, start, end, read),
        !primary_expr_reads(tokens, start, end, read),
    ensures
        expr_linked_at(tokens, floor, start, link, end, read),
{
    hide(let_reads);
    match read.kind {
        ExprKind::Binary { operator, left, right } => choose|link: int| start < link < end
            && #[trigger] binary_at(kind_in(tokens, link)) is Some
            && binary_at(kind_in(tokens, link))->Some_0.0 == operator
            && tightness(binary_at(kind_in(tokens, link))->Some_0.1) >= tightness(floor)
            && expr_chain_reads(tokens, floor, start, link, *left)
            && expr_reads(tokens, binary_at(kind_in(tokens, link))->Some_0.2, link + 1, end, *right),
        ExprKind::Field { record, field } => choose|dot: int| start < dot < end
            && #[trigger] kind_in(tokens, dot) == TokenKind::Dot
            && expr_chain_reads(tokens, floor, start, dot, *record)
            && after_dot_reads(tokens, dot + 1, field) && end == qualified_end(dot + 1, field)
            && kind_in(tokens, end) != TokenKind::LeftParen,
        ExprKind::TupleItem { tuple, item: _ } => end - 2,
        ExprKind::MethodCall { receiver, operator, arguments } => choose|dot: int| start < dot < end
            && #[trigger] kind_in(tokens, dot) == TokenKind::Dot
            && expr_chain_reads(tokens, floor, start, dot, *receiver)
            && after_dot_reads(tokens, dot + 1, operator)
            && kind_in(tokens, qualified_end(dot + 1, operator)) == TokenKind::LeftParen
            && kind_in(tokens, end - 1) == TokenKind::RightParen && qualified_end(dot + 1, operator) < end - 1
            && (arguments@.len() == 0 && end == qualified_end(dot + 1, operator) + 2
                || arguments@.len() > 0 && exprs_listed(tokens, qualified_end(dot + 1, operator), end - 1, arguments@, false)),
        ExprKind::Index { list, index } => choose|open: int| start < open && open + 1 < end - 1
            && #[trigger] indexes_at(tokens, open)
            && expr_chain_reads(tokens, floor, start, open, *list)
            && kind_in(tokens, end - 1) == TokenKind::RightBracket
            && expr_reads(tokens, Binding::Any, open + 1, end - 1, *index),
        _ => 0,
    }
}

/// A chain's reading before any link is on its spine, at the bottom.
proof fn expr_spine_bottom(tokens: Seq<Token>, floor: Binding, start: int, end: int, read: Expr) -> (bottom: (int, Expr))
    requires
        expr_chain_reads(tokens, floor, start, end, read),
    ensures
        start < bottom.0 <= end,
        primary_expr_reads(tokens, start, bottom.0, bottom.1),
        on_expr_spine(tokens, floor, start, bottom.0, bottom.1, end, read),
    decreases end - start,
{
    if primary_expr_reads(tokens, start, end, read) {
        assert(on_expr_spine(tokens, floor, start, end, read, end, read));
        (end, read)
    } else {
        let link = expr_chain_linked(tokens, floor, start, end, read);
        expr_link_parts(tokens, floor, start, link, end, read);
        let (at, bottom) = expr_spine_bottom(tokens, floor, start, link, expr_left_of(read));
        assert(on_expr_spine(tokens, floor, start, at, bottom, end, read));
        (at, bottom)
    }
}

/// Above a node on a chain's spine short of its end, the next node up links it on, right after it.
proof fn expr_spine_step<'t>(tokens: Seq<Token>, floor: Binding, start: int, at: int, node: Expr<'t>, end: int, read: Expr<'t>) -> (next: (int, Expr<'t>))
    requires
        on_expr_spine(tokens, floor, start, at, node, end, read),
        at < end,
    ensures
        at < next.0 <= end,
        on_expr_spine(tokens, floor, start, next.0, next.1, end, read),
        expr_linked_at(tokens, floor, start, at, next.0, next.1),
        expr_left_of(next.1) == node,
    decreases end - at,
{
    let link = choose|link: int| at <= link < end && #[trigger] expr_linked_at(tokens, floor, start, link, end, read)
        && on_expr_spine(tokens, floor, start, at, node, link, expr_left_of(read));
    assert(on_expr_spine(tokens, floor, start, end, read, end, read));
    if link == at {
        assert(on_expr_spine(tokens, floor, start, at, node, at, expr_left_of(read)));
        (end, read)
    } else {
        let (next_end, next) = expr_spine_step(tokens, floor, start, at, node, link, expr_left_of(read));
        assert(on_expr_spine(tokens, floor, start, next_end, next, end, read));
        (next_end, next)
    }
}

/// A chain of expressions is at least one token, and starts with a token an expression can start with.
proof fn expr_chain_starts(tokens: Seq<Token>, floor: Binding, start: int, end: int, read: Expr)
    requires
        expr_chain_reads(tokens, floor, start, end, read),
    ensures
        0 <= start < end <= tokens.len(),
        read.span == span_over(tokens, start, end),
        starts_an_expr(kind_in(tokens, start)),
{
    let (at, bottom) = expr_spine_bottom(tokens, floor, start, end, read);
    assert(primary_expr_kind_reads(tokens, start, at, bottom.kind));
    if !primary_expr_reads(tokens, start, end, read) {
        let link = expr_chain_linked(tokens, floor, start, end, read);
    }
}

/// An expression read is at least one token, and starts as one does.
proof fn expr_takes_a_token(tokens: Seq<Token>, floor: Binding, start: int, end: int, read: Expr)
    requires
        expr_reads(tokens, floor, start, end, read),
    ensures
        0 <= start < end <= tokens.len(),
        read.span == span_over(tokens, start, end),
        starts_an_expr(kind_in(tokens, start)),
{
    expr_chain_starts(tokens, floor, start, end, read);
}

/// What follows a dot reads one way.
proof fn after_dot_alike(tokens: Seq<Token>, at: int, one: QualifiedName, other: QualifiedName)
    requires
        after_dot_reads(tokens, at, one),
        after_dot_reads(tokens, at, other),
    ensures
        same_qualified_name(one, other),
        qualified_end(at, one) == qualified_end(at, other),
{
    if !operator_word(kind_in(tokens, at)) {
        names_alike(tokens, at, one, other);
    }
}

/// The first of some expressions with commas between them, as many as `count`, read from where they start, and where
/// more come after them, a comma and then an expression.
proof fn exprs_take(tokens: Seq<Token>, start: int, end: int, items: Seq<Expr>, count: int) -> (stop: int)
    requires
        exprs_between(tokens, start, end, items),
        1 <= count <= items.len(),
    ensures
        exprs_between(tokens, start, stop, items.take(count)),
        count == items.len() ==> stop == end,
        count < items.len() ==> start < stop < end && kind_in(tokens, stop) == TokenKind::Comma
            && starts_an_expr(kind_in(tokens, stop + 1)),
    decreases items.len(),
{
    if count == items.len() {
        assert(items.take(count) =~= items);
        end
    } else {
        let comma = choose|comma: int| start < comma < end && #[trigger] kind_in(tokens, comma) == TokenKind::Comma
            && exprs_between(tokens, start, comma, items.drop_last())
            && expr_reads(tokens, Binding::Any, comma + 1, end, items.last());
        if count == items.len() - 1 {
            assert(items.take(count) =~= items.drop_last());
            expr_takes_a_token(tokens, Binding::Any, comma + 1, end, items.last());
            comma
        } else {
            let stop = exprs_take(tokens, start, comma, items.drop_last(), count);
            assert(items.drop_last().take(count) =~= items.take(count));
            stop
        }
    }
}

/// Expressions listed after a bracket start right after it, with an expression.
proof fn exprs_listed_first(tokens: Seq<Token>, open: int, close: int, items: Seq<Expr>)
    requires
        exprs_listed(tokens, open, close, items, true),
    ensures
        items.len() >= 1,
        starts_an_expr(kind_in(tokens, open + 1)),
{
    let end = if exprs_between(tokens, open + 1, close, items) { close } else { close - 1 };
    assert(exprs_between(tokens, open + 1, end, items));
    let stop = exprs_take(tokens, open + 1, end, items, 1);
    assert(items.take(1)[0] == items[0]);
    assert(expr_reads(tokens, Binding::Any, open + 1, stop, items.take(1)[0]));
    expr_takes_a_token(tokens, Binding::Any, open + 1, stop, items.take(1)[0]);
}

/// One expression between brackets is a list of one.
proof fn one_expr_listed(tokens: Seq<Token>, open: int, close: int, item: Expr) -> (items: Seq<Expr>)
    requires
        0 <= open,
        expr_reads(tokens, Binding::Any, open + 1, close, item),
    ensures
        exprs_listed(tokens, open, close, items, true),
        items.len() == 1,
        items[0] == item,
{
    expr_takes_a_token(tokens, Binding::Any, open + 1, close, item);
    let items = seq![item];
    assert(items[0] == item);
    assert(exprs_between(tokens, open + 1, close, items));
    items
}

/// The expressions a `(` holds where it is a tuple or one expression in parentheses, listed up to its `)`.
proof fn parenthesized_exprs(tokens: Seq<Token>, start: int, end: int, kind: ExprKind) -> (items: Seq<Expr>)
    requires
        parenthesized_expr_reads(tokens, start, end, kind),
        !(kind is Unit && end == start + 2),
    ensures
        exprs_listed(tokens, start, end - 1, items, true),
        kind matches ExprKind::Tuple(listed) && listed@ == items && items.len() >= 2
            || items.len() == 1 && items[0] == (Expr { kind, span: span_over(tokens, start + 1, end - 1) }),
{
    let listed = match kind {
        ExprKind::Tuple(listed) => listed@,
        _ => seq![],
    };
    if kind is Tuple && listed.len() >= 2 && exprs_listed(tokens, start, end - 1, listed, true) {
        listed
    } else {
        one_expr_listed(tokens, start, end - 1, Expr { kind, span: span_over(tokens, start + 1, end - 1) })
    }
}

/// An expression reads one way: two readings asked for one floor from one token stop at one token, and are the same
/// tree but for the text of their names and literals.
proof fn one_expr(tokens: Seq<Token>, floor: Binding, start: int, end1: int, one: Expr, end2: int, other: Expr)
    requires
        expr_reads(tokens, floor, start, end1, one),
        expr_reads(tokens, floor, start, end2, other),
    ensures
        end1 == end2,
        same_expr(one, other),
    decreases tokens.len() - start, 10int, 0int,
{
    expr_takes_a_token(tokens, floor, start, end1, one);
    if end1 <= end2 {
        let node = expr_chain_prefix(tokens, floor, start, end1, one, end2, other);
        assert(on_expr_spine(tokens, floor, start, end1, node, end2, other));
    } else {
        expr_chain_prefix(tokens, floor, start, end2, other, end1, one);
    }
}

/// Two chains asked for one floor from one token: the one that ends first is alike to a node on the other's spine, and
/// if it ends short of the other, the chain goes on where it ends.
proof fn expr_chain_prefix<'t>(tokens: Seq<Token>, floor: Binding, start: int, end1: int, one: Expr<'t>, end2: int, other: Expr<'t>) -> (node: Expr<'t>)
    requires
        expr_chain_reads(tokens, floor, start, end1, one),
        expr_chain_reads(tokens, floor, start, end2, other),
        end1 <= end2,
    ensures
        on_expr_spine(tokens, floor, start, end1, node, end2, other),
        same_expr(one, node),
        end1 < end2 ==> expr_goes_on_at(tokens, floor, end1),
    decreases tokens.len() - start, 9int, end1 - start,
{
    if primary_expr_reads(tokens, start, end1, one) {
        let (at, bottom) = expr_spine_bottom(tokens, floor, start, end2, other);
        primary_expr_alike(tokens, start, end1, one, at, bottom);
        if end1 < end2 {
            let (next_end, next) = expr_spine_step(tokens, floor, start, end1, bottom, end2, other);
            expr_link_parts(tokens, floor, start, end1, next_end, next);
        }
        bottom
    } else {
        let link = expr_chain_linked(tokens, floor, start, end1, one);
        expr_link_parts(tokens, floor, start, link, end1, one);
        let below = expr_chain_prefix(tokens, floor, start, link, expr_left_of(one), end2, other);
        let (next_end, next) = expr_spine_step(tokens, floor, start, link, below, end2, other);
        expr_link_parts(tokens, floor, start, link, next_end, next);
        expr_link_alike(tokens, floor, start, link, end1, one, next_end, next);
        if end1 < end2 {
            let (after_end, after) = expr_spine_step(tokens, floor, start, end1, next, end2, other);
            expr_link_parts(tokens, floor, start, end1, after_end, after);
        }
        next
    }
}

/// Two chains linked at one token, on to alike parts, end at one token and are alike: the token says which link it is,
/// and what comes after it reads one way.
proof fn expr_link_alike(tokens: Seq<Token>, floor: Binding, start: int, link: int, end1: int, one: Expr, end2: int, other: Expr)
    requires
        expr_linked_at(tokens, floor, start, link, end1, one),
        expr_linked_at(tokens, floor, start, link, end2, other),
        same_expr(expr_left_of(one), expr_left_of(other)),
    ensures
        end1 == end2,
        same_expr(one, other),
    decreases tokens.len() - start, 8int, 0int,
{
    hide(let_reads);
    match (one.kind, other.kind) {
        (ExprKind::Binary { operator: _, left: _, right: r }, ExprKind::Binary { operator: _, left: _, right: q }) => {
            let right_floor = binary_at(kind_in(tokens, link))->Some_0.2;
            one_expr(tokens, right_floor, link + 1, end1, *r, end2, *q);
        },
        (ExprKind::Field { record: _, field: a }, ExprKind::Field { record: _, field: b }) => {
            after_dot_alike(tokens, link + 1, a, b);
        },
        (ExprKind::Field { record: _, field: a }, ExprKind::TupleItem { tuple: _, item: _ }) => {
            let name = choose|name: QualifiedName| #[trigger] after_dot_reads(tokens, end2 - 1, name) && name.rest@.len() == 0;
            after_dot_alike(tokens, link + 1, a, name);
        },
        (ExprKind::TupleItem { tuple: _, item: _ }, ExprKind::Field { record: _, field: b }) => {
            let name = choose|name: QualifiedName| #[trigger] after_dot_reads(tokens, end1 - 1, name) && name.rest@.len() == 0;
            after_dot_alike(tokens, link + 1, b, name);
        },
        (ExprKind::Field { record: _, field: a }, ExprKind::MethodCall { receiver: _, operator: b, arguments: _ }) => {
            after_dot_alike(tokens, link + 1, a, b);
        },
        (ExprKind::MethodCall { receiver: _, operator: a, arguments: _ }, ExprKind::Field { record: _, field: b }) => {
            after_dot_alike(tokens, link + 1, a, b);
        },
        (ExprKind::TupleItem { tuple: _, item: _ }, ExprKind::MethodCall { receiver: _, operator: b, arguments: _ }) => {
            let name = choose|name: QualifiedName| #[trigger] after_dot_reads(tokens, end1 - 1, name) && name.rest@.len() == 0;
            after_dot_alike(tokens, link + 1, name, b);
        },
        (ExprKind::MethodCall { receiver: _, operator: a, arguments: _ }, ExprKind::TupleItem { tuple: _, item: _ }) => {
            let name = choose|name: QualifiedName| #[trigger] after_dot_reads(tokens, end2 - 1, name) && name.rest@.len() == 0;
            after_dot_alike(tokens, link + 1, name, a);
        },
        (ExprKind::MethodCall { receiver: _, operator: a, arguments: x }, ExprKind::MethodCall { receiver: _, operator: b, arguments: y }) => {
            after_dot_alike(tokens, link + 1, a, b);
            let open = qualified_end(link + 1, a);
            method_arguments_alike(tokens, open, end1 - 1, x@, end2 - 1, y@);
        },
        (ExprKind::Index { list: _, index: i }, ExprKind::Index { list: _, index: j }) => {
            one_expr(tokens, Binding::Any, link + 1, end1 - 1, *i, end2 - 1, *j);
        },
        _ => {},
    }
}

/// A method's arguments, from one `(`, each list closed by a `)`, read one way: `()`, or expressions with commas between
/// them.
proof fn method_arguments_alike(tokens: Seq<Token>, open: int, close1: int, items1: Seq<Expr>, close2: int, items2: Seq<Expr>)
    requires
        kind_in(tokens, close1) == TokenKind::RightParen,
        kind_in(tokens, close2) == TokenKind::RightParen,
        items1.len() == 0 && close1 == open + 1 || items1.len() > 0 && exprs_listed(tokens, open, close1, items1, false),
        items2.len() == 0 && close2 == open + 1 || items2.len() > 0 && exprs_listed(tokens, open, close2, items2, false),
    ensures
        close1 == close2,
        items1.len() == items2.len(),
        forall|item: int| 0 <= item < items1.len() ==> same_expr(#[trigger] items1[item], items2[item]),
    decreases tokens.len() - open, 6int, 0int,
{
    if items1.len() > 0 {
        assert(exprs_listed(tokens, open, close1, items1, true));
        exprs_listed_first(tokens, open, close1, items1);
    }
    if items2.len() > 0 {
        assert(exprs_listed(tokens, open, close2, items2, true));
        exprs_listed_first(tokens, open, close2, items2);
    }
    if items1.len() > 0 && items2.len() > 0 {
        exprs_list_alike(tokens, open, close1, items1, close2, items2);
    }
}

/// Expressions between brackets from one bracket, each closed by a bracket that ends a list, read one way: nothing, a
/// comma alone, or expressions with commas between them.
proof fn expressions_in_alike(tokens: Seq<Token>, open: int, close1: int, items1: Seq<Expr>, close2: int, items2: Seq<Expr>)
    requires
        expressions_in(tokens, open, close1, items1),
        expressions_in(tokens, open, close2, items2),
        closes_a_list(kind_in(tokens, close1)),
        closes_a_list(kind_in(tokens, close2)),
    ensures
        close1 == close2,
        items1.len() == items2.len(),
        forall|item: int| 0 <= item < items1.len() ==> same_expr(#[trigger] items1[item], items2[item]),
    decreases tokens.len() - open, 6int, 0int,
{
    if items1.len() > 0 {
        exprs_listed_first(tokens, open, close1, items1);
    }
    if items2.len() > 0 {
        exprs_listed_first(tokens, open, close2, items2);
    }
    if items1.len() > 0 && items2.len() > 0 {
        exprs_list_alike(tokens, open, close1, items1, close2, items2);
    }
}

/// Expressions with commas between them, as many on each side, from one token: they end at one token and are alike,
/// item by item.
proof fn exprs_same(tokens: Seq<Token>, start: int, end1: int, items1: Seq<Expr>, end2: int, items2: Seq<Expr>)
    requires
        exprs_between(tokens, start, end1, items1),
        exprs_between(tokens, start, end2, items2),
        items1.len() == items2.len(),
    ensures
        end1 == end2,
        forall|item: int| 0 <= item < items1.len() ==> same_expr(#[trigger] items1[item], items2[item]),
    decreases tokens.len() - start + 1, 4int, items1.len() as int,
{
    if items1.len() == 1 {
        assert(expr_reads(tokens, Binding::Any, start, end1, items1[0]));
        assert(expr_reads(tokens, Binding::Any, start, end2, items2[0]));
        expr_takes_a_token(tokens, Binding::Any, start, end1, items1[0]);
        one_expr(tokens, Binding::Any, start, end1, items1[0], end2, items2[0]);
    } else {
        let comma1 = choose|comma: int| start < comma < end1 && #[trigger] kind_in(tokens, comma) == TokenKind::Comma
            && exprs_between(tokens, start, comma, items1.drop_last())
            && expr_reads(tokens, Binding::Any, comma + 1, end1, items1.last());
        let comma2 = choose|comma: int| start < comma < end2 && #[trigger] kind_in(tokens, comma) == TokenKind::Comma
            && exprs_between(tokens, start, comma, items2.drop_last())
            && expr_reads(tokens, Binding::Any, comma + 1, end2, items2.last());
        exprs_same(tokens, start, comma1, items1.drop_last(), comma2, items2.drop_last());
        expr_takes_a_token(tokens, Binding::Any, comma1 + 1, end1, items1.last());
        one_expr(tokens, Binding::Any, comma1 + 1, end1, items1.last(), end2, items2.last());
        assert forall|item: int| 0 <= item < items1.len() implies same_expr(#[trigger] items1[item], items2[item]) by {
            if item < items1.len() - 1 {
                assert(items1.drop_last()[item] == items1[item]);
                assert(items2.drop_last()[item] == items2[item]);
            }
        }
    }
}

/// Expressions listed from one bracket, each list closed by a bracket that ends a list: they close at one bracket and
/// are alike, item by item.
proof fn exprs_list_alike(tokens: Seq<Token>, open: int, close1: int, items1: Seq<Expr>, close2: int, items2: Seq<Expr>)
    requires
        exprs_listed(tokens, open, close1, items1, true),
        exprs_listed(tokens, open, close2, items2, true),
        closes_a_list(kind_in(tokens, close1)),
        closes_a_list(kind_in(tokens, close2)),
    ensures
        close1 == close2,
        items1.len() == items2.len(),
        forall|item: int| 0 <= item < items1.len() ==> same_expr(#[trigger] items1[item], items2[item]),
    decreases tokens.len() - open, 5int, 0int,
{
    hide(let_reads);
    let end1 = if exprs_between(tokens, open + 1, close1, items1) { close1 } else { close1 - 1 };
    let end2 = if exprs_between(tokens, open + 1, close2, items2) { close2 } else { close2 - 1 };
    assert(exprs_between(tokens, open + 1, end1, items1));
    assert(exprs_between(tokens, open + 1, end2, items2));
    if items1.len() <= items2.len() {
        let stop = exprs_take(tokens, open + 1, end2, items2, items1.len() as int);
        exprs_same(tokens, open + 1, end1, items1, stop, items2.take(items1.len() as int));
        if items1.len() == items2.len() {
            assert(items2.take(items1.len() as int) =~= items2);
        }
    } else {
        let stop = exprs_take(tokens, open + 1, end1, items1, items2.len() as int);
        exprs_same(tokens, open + 1, end2, items2, stop, items1.take(items2.len() as int));
    }
}

/// A reading before any link reads one way.
proof fn primary_expr_alike(tokens: Seq<Token>, start: int, end1: int, one: Expr, end2: int, other: Expr)
    requires
        primary_expr_reads(tokens, start, end1, one),
        primary_expr_reads(tokens, start, end2, other),
    ensures
        end1 == end2,
        same_expr(one, other),
    decreases tokens.len() - start, 8int, 0int,
{
    let first = kind_in(tokens, start);
    assert(primary_expr_kind_reads(tokens, start, end1, one.kind));
    assert(primary_expr_kind_reads(tokens, start, end2, other.kind));
    if first == TokenKind::Minus {
        match (one.kind, other.kind) {
            (ExprKind::Negate(a), ExprKind::Negate(b)) => {
                one_expr(tokens, Binding::Negation, start + 1, end1, *a, end2, *b);
            },
            _ => {},
        }
    } else if first == TokenKind::LeftParen && (lambda_in_parens_reads(tokens, start, end1, one.kind)
        || lambda_in_parens_reads(tokens, start, end2, other.kind)) {
        parens_or_lambdas_alike(tokens, start, end1, one, end2, other);
    } else if first == TokenKind::LeftParen {
        assert(parenthesized_expr_reads(tokens, start, end1, one.kind));
        assert(parenthesized_expr_reads(tokens, start, end2, other.kind));
        paren_expr_alike(tokens, start, end1, one, end2, other);
    } else if first == TokenKind::LeftBracket {
        match (one.kind, other.kind) {
            (ExprKind::List(x), ExprKind::List(y)) => {
                expressions_in_alike(tokens, start, end1 - 1, x@, end2 - 1, y@);
            },
            _ => {},
        }
    } else if block_word_at(tokens, start) {
        assert(block_reads(tokens, start, end1, one.kind));
        assert(block_reads(tokens, start, end2, other.kind));
        block_alike(tokens, start, end1, one, end2, other);
    } else if first == TokenKind::Match && !match_calls_at(tokens, start) {
        assert(match_reads(tokens, start, end1, one.kind));
        assert(match_reads(tokens, start, end2, other.kind));
        match_alike(tokens, start, end1, one, end2, other);
    } else if name_kind(first) || reserved_kind(first) {
        assert(named_expr_reads(tokens, start, end1, one.kind));
        assert(named_expr_reads(tokens, start, end2, other.kind));
        named_expr_alike(tokens, start, end1, one, end2, other);
    } else if first == TokenKind::If {
        assert(if_reads(tokens, start, end1, one.kind));
        assert(if_reads(tokens, start, end2, other.kind));
        if_alike(tokens, start, end1, one, end2, other);
    } else if first == TokenKind::LeftBrace {
        assert(braced_reads(tokens, start, end1, one.kind));
        assert(braced_reads(tokens, start, end2, other.kind));
        braced_alike(tokens, start, end1, one, end2, other);
    } else if definition_word(first) {
        assert(let_reads(tokens, start, end1, one.kind));
        assert(let_reads(tokens, start, end2, other.kind));
        let_alike(tokens, start, end1, one, end2, other);
    } else if first == TokenKind::Hole {
        assert(hole_lambda_reads(tokens, start, end1, one.kind));
        assert(hole_lambda_reads(tokens, start, end2, other.kind));
        match (one.kind, other.kind) {
            (ExprKind::Lambda { parameters: _, body: a }, ExprKind::Lambda { parameters: _, body: b }) => {
                one_expr(tokens, Binding::Any, start + 2, end1, *a, end2, *b);
            },
            _ => {},
        }
    }
}

/// What a `(` opens reads one way.
proof fn paren_expr_alike(tokens: Seq<Token>, start: int, end1: int, one: Expr, end2: int, other: Expr)
    requires
        one.span == span_over(tokens, start, end1),
        other.span == span_over(tokens, start, end2),
        parenthesized_expr_reads(tokens, start, end1, one.kind),
        parenthesized_expr_reads(tokens, start, end2, other.kind),
    ensures
        end1 == end2,
        same_expr(one, other),
    decreases tokens.len() - start, 7int, 0int,
{
    hide(let_reads);
    let unit1 = one.kind is Unit && end1 == start + 2;
    let unit2 = other.kind is Unit && end2 == start + 2;
    if !unit1 && !unit2 {
        let items1 = parenthesized_exprs(tokens, start, end1, one.kind);
        let items2 = parenthesized_exprs(tokens, start, end2, other.kind);
        exprs_list_alike(tokens, start, end1 - 1, items1, end2 - 1, items2);
        if items1.len() == 1 {
            assert(same_expr(items1[0], items2[0]));
        }
    } else if !unit1 {
        let items1 = parenthesized_exprs(tokens, start, end1, one.kind);
        exprs_listed_first(tokens, start, end1 - 1, items1);
    } else if !unit2 {
        let items2 = parenthesized_exprs(tokens, start, end2, other.kind);
        exprs_listed_first(tokens, start, end2 - 1, items2);
    }
}

/// What starts with a name reads one way: a call where a `(` comes after the name, and else the name.
proof fn named_expr_alike(tokens: Seq<Token>, start: int, end1: int, one: Expr, end2: int, other: Expr)
    requires
        one.span == span_over(tokens, start, end1),
        other.span == span_over(tokens, start, end2),
        named_expr_reads(tokens, start, end1, one.kind),
        named_expr_reads(tokens, start, end2, other.kind),
    ensures
        end1 == end2,
        same_expr(one, other),
    decreases tokens.len() - start, 7int, 0int,
{
    match (one.kind, other.kind) {
        (ExprKind::Name(a), ExprKind::Name(b)) => names_alike(tokens, start, a, b),
        (ExprKind::Name(a), ExprKind::Call { operator: b, arguments: _ }) => names_alike(tokens, start, a, b),
        (ExprKind::Call { operator: a, arguments: _ }, ExprKind::Name(b)) => names_alike(tokens, start, a, b),
        (ExprKind::Call { operator: a, arguments: x }, ExprKind::Call { operator: b, arguments: y }) => {
            names_alike(tokens, start, a, b);
            expressions_in_alike(tokens, qualified_end(start, a), end1 - 1, x@, end2 - 1, y@);
        },
        (ExprKind::Lambda { parameters: _, body: _ }, _) => named_forms_alike(tokens, start, end1, one, end2, other),
        (_, ExprKind::Lambda { parameters: _, body: _ }) => named_forms_alike(tokens, start, end1, one, end2, other),
        (ExprKind::Assign { variable: _, value: _ }, _) => named_forms_alike(tokens, start, end1, one, end2, other),
        (_, ExprKind::Assign { variable: _, value: _ }) => named_forms_alike(tokens, start, end1, one, end2, other),
        _ => {},
    }
}

/// Whatever reads an item, where nothing is promised of it.
spec fn any_reading<T>() -> spec_fn(Seq<Token>, int, int, T) -> bool {
    |tokens: Seq<Token>, start: int, end: int, read: T| true
}

/// Items with commas between them from `start` to `end`, each read as `reads` says: `item (',' item)*`.
spec fn comma_list<T>(reads: spec_fn(Seq<Token>, int, int, T) -> bool, tokens: Seq<Token>, start: int, end: int, items: Seq<T>) -> bool
    decreases items.len(),
{
    if items.len() == 0 {
        false
    } else if items.len() == 1 {
        reads(tokens, start, end, items[0])
    } else {
        exists|comma: int| #[trigger] kind_in(tokens, comma) == TokenKind::Comma
            && comma_list(reads, tokens, start, comma, items.drop_last()) && reads(tokens, comma + 1, end, items.last())
    }
}

/// What `items_until` reads up to the bracket at `close`: items with commas between them, and with `trailing` perhaps
/// a comma after the last.
spec fn listed_up_to<T>(reads: spec_fn(Seq<Token>, int, int, T) -> bool, tokens: Seq<Token>, start: int, close: int, items: Seq<T>, trailing: bool) -> bool {
    ||| comma_list(reads, tokens, start, close, items)
    ||| trailing && kind_in(tokens, close - 1) == TokenKind::Comma && comma_list(reads, tokens, start, close - 1, items)
}

/// A type read is at least one token.
proof fn type_takes_a_token(tokens: Seq<Token>, floor: TypeBinding, start: int, end: int, read: Type)
    requires
        type_reads(tokens, floor, start, end, read),
    ensures
        0 <= start < end <= tokens.len(),
        read.span == span_over(tokens, start, end),
{
    assert(type_chain_reads(tokens, floor, start, end, read));
    if primary_type_reads(tokens, start, end, read) {
    }
}

/// Types read as `items_until` reads them are types with commas between them, well bracketed.
proof fn types_from_items(reads: spec_fn(Seq<Token>, int, int, Type) -> bool, tokens: Seq<Token>, start: int, end: int, items: Seq<Type>)
    requires
        forall|from: int, to: int, one: Type| #[trigger] reads(tokens, from, to, one) ==> type_read(tokens, TypeBinding::Any, from, to, one),
        comma_list(reads, tokens, start, end, items),
        end <= tokens.len(),
    ensures
        types_between(tokens, start, end, items),
        well_bracketed(kinds_of(tokens), start, end),
    decreases items.len(),
{
    if items.len() == 1 {
        assert(reads(tokens, start, end, items[0]));
        type_takes_a_token(tokens, TypeBinding::Any, start, end, items[0]);
    } else {
        let comma = choose|comma: int| #[trigger] kind_in(tokens, comma) == TokenKind::Comma
            && comma_list(reads, tokens, start, comma, items.drop_last()) && reads(tokens, comma + 1, end, items.last());
        assert(reads(tokens, comma + 1, end, items.last()));
        type_takes_a_token(tokens, TypeBinding::Any, comma + 1, end, items.last());
        types_from_items(reads, tokens, start, comma, items.drop_last());
        assert(start < comma);
        let kinds = kinds_of(tokens);
        assert(kinds[comma] == TokenKind::Comma);
        no_bracket(kinds, comma);
        joined(kinds, start, comma, comma + 1);
        joined(kinds, start, comma + 1, end);
        assert(kind_in(tokens, comma) == TokenKind::Comma);
    }
}

/// One type, a comma, and types after it, are types with commas between them.
proof fn types_after_first(tokens: Seq<Token>, start: int, comma: int, end: int, first: Type, rest: Seq<Type>)
    requires
        type_reads(tokens, TypeBinding::Any, start, comma, first),
        kind_in(tokens, comma) == TokenKind::Comma,
        types_between(tokens, comma + 1, end, rest),
    ensures
        types_between(tokens, start, end, seq![first] + rest),
    decreases rest.len(),
{
    type_takes_a_token(tokens, TypeBinding::Any, start, comma, first);
    let all = seq![first] + rest;
    if rest.len() == 1 {
        type_takes_a_token(tokens, TypeBinding::Any, comma + 1, end, rest[0]);
        assert(all.drop_last() =~= seq![first]);
        assert(all.last() == rest[0]);
        assert(types_between(tokens, start, comma, all.drop_last()));
    } else {
        let later = choose|later: int| comma + 1 < later < end && #[trigger] kind_in(tokens, later) == TokenKind::Comma
            && types_between(tokens, comma + 1, later, rest.drop_last())
            && type_reads(tokens, TypeBinding::Any, later + 1, end, rest.last());
        types_after_first(tokens, start, comma, later, first, rest.drop_last());
        assert(all.drop_last() =~= seq![first] + rest.drop_last());
        assert(all.last() == rest.last());
        assert(kind_in(tokens, later) == TokenKind::Comma);
    }
}

/// A qualified name's tokens are no brackets, and end in the file.
proof fn qualified_name_well_bracketed(tokens: Seq<Token>, start: int, name: QualifiedName)
    requires
        qualified_name_reads(tokens, start, name),
    ensures
        well_bracketed(kinds_of(tokens), start, qualified_end(start, name)),
        qualified_end(start, name) <= tokens.len(),
{
    parts_well_bracketed(tokens, start, name.first, name.rest@, name.rest@.len() as int);
}

proof fn parts_well_bracketed(tokens: Seq<Token>, start: int, first: Name, rest: Seq<Name>, count: int)
    requires
        parts_read(tokens, start, first, rest),
        0 <= count <= rest.len(),
    ensures
        well_bracketed(kinds_of(tokens), start, start + 2 * count + 1),
        start + 2 * count + 1 <= tokens.len(),
    decreases count,
{
    let kinds = kinds_of(tokens);
    if count == 0 {
        assert(identifier_reads(tokens, start, first));
        assert(kinds[start] == tokens[start].kind);
        no_bracket(kinds, start);
    } else {
        parts_well_bracketed(tokens, start, first, rest, count - 1);
        assert(later_part_reads(tokens, start, rest, count - 1));
        let colon = start + 2 * (count - 1) + 1;
        assert(identifier_reads(tokens, colon + 1, rest[count - 1]));
        assert(kinds[colon] == tokens[colon].kind);
        assert(kinds[colon + 1] == tokens[colon + 1].kind);
        no_bracket(kinds, colon);
        no_bracket(kinds, colon + 1);
        joined(kinds, start, colon, colon + 1);
        joined(kinds, start, colon + 1, colon + 2);
    }
}

/// Where a `(` is not read as an operator's arguments: no `=>` comes after the bracket that closes it.
spec fn no_fat_arrow_after_close(tokens: Seq<Token>, open: int) -> bool {
    match tokens[open].group.close {
        Some(close) => kind_in(tokens, close as int + 1) != TokenKind::FatArrow,
        None => true,
    }
}

/// So no `=>` comes after a `)` that closes it past a well-bracketed stretch.
proof fn no_fat_arrow_after(tokens: Seq<Token>, open: int, close: int)
    requires
        brackets_close(tokens),
        no_fat_arrow_after_close(tokens, open),
        0 <= open < close < tokens.len(),
        tokens.len() <= usize::MAX,
        kind_in(tokens, open) == TokenKind::LeftParen,
        kind_in(tokens, close) == TokenKind::RightParen,
        well_bracketed(kinds_of(tokens), open + 1, close),
    ensures
        kind_in(tokens, close + 1) != TokenKind::FatArrow,
{
    assert(well_bracketed(kinds_of(tokens), open + 1, close));
    assert(tokens[open].group.close == Some(close as usize));
}

/// `int`, `str` or `bool`.
proof fn one_token_type(tokens: Seq<Token>, from: int, kind: TypeKind)
    requires
        0 <= from < tokens.len(),
        kind_in(tokens, from) == TokenKind::IntType && kind is Int || kind_in(tokens, from) == TokenKind::StrType && kind is Str
            || kind_in(tokens, from) == TokenKind::BoolType && kind is Bool,
    ensures
        primary_type_kind_reads(tokens, from, from + 1, kind),
        well_bracketed(kinds_of(tokens), from, from + 1),
{
    assert(kinds_of(tokens)[from] == tokens[from].kind);
    no_bracket(kinds_of(tokens), from);
}

/// `'(' (type (',' type)*)? ','? ')'` as an operator type's arguments.
proof fn operator_arguments_close(tokens: Seq<Token>, from: int, close: int, arguments: Seq<Type>)
    requires
        0 <= from,
        close < tokens.len(),
        arguments.len() == 0 && close == from + 1 && kind_in(tokens, from + 1) == TokenKind::RightParen
            || arguments.len() == 0 && close == from + 2 && kind_in(tokens, from + 1) == TokenKind::Comma
            || arguments.len() > 0 && types_listed(tokens, from, close, arguments, true)
                && well_bracketed(kinds_of(tokens), from + 1, close),
    ensures
        operator_arguments_read(tokens, from, close, arguments),
        well_bracketed(kinds_of(tokens), from + 1, close),
{
    let kinds = kinds_of(tokens);
    if arguments.len() == 0 {
        if close == from + 1 {
            nothing_bracketed(kinds, from + 1);
        } else {
            assert(kinds[from + 1] == TokenKind::Comma);
            no_bracket(kinds, from + 1);
        }
    }
}

/// `'(' arguments ')' '=>' type`.
proof fn operator_type(tokens: Seq<Token>, from: int, close: int, end: int, kind: TypeKind)
    requires
        0 <= from < close,
        kind_in(tokens, from) == TokenKind::LeftParen,
        kind_in(tokens, close) == TokenKind::RightParen,
        kind_in(tokens, close + 1) == TokenKind::FatArrow,
        well_bracketed(kinds_of(tokens), from + 1, close),
        kind matches TypeKind::Operator { arguments, result } && operator_arguments_read(tokens, from, close, arguments@)
            && type_read(tokens, TypeBinding::Any, close + 2, end, *result),
    ensures
        primary_type_kind_reads(tokens, from, end, kind),
        well_bracketed(kinds_of(tokens), from, end),
        end <= tokens.len(),
{
    let kinds = kinds_of(tokens);
    match kind {
        TypeKind::Operator { arguments: _, result } => {
            type_takes_a_token(tokens, TypeBinding::Any, close + 2, end, *result);
        },
        _ => {},
    }
    assert(kind_in(tokens, close) == TokenKind::RightParen);
    assert(parenthesized_type_reads(tokens, from, end, kind));
    assert(kinds[from] == TokenKind::LeftParen);
    assert(kinds[close] == TokenKind::RightParen);
    assert(kinds[close + 1] == TokenKind::FatArrow);
    wrapped(kinds, from, close);
    no_bracket(kinds, close + 1);
    joined(kinds, from, close + 1, close + 2);
    joined(kinds, from, close + 2, end);
}

/// `()`, where no `=>` comes after it.
proof fn unit_type(tokens: Seq<Token>, from: int)
    requires
        0 <= from,
        from + 1 < tokens.len(),
        kind_in(tokens, from) == TokenKind::LeftParen,
        kind_in(tokens, from + 1) == TokenKind::RightParen,
        brackets_close(tokens),
        no_fat_arrow_after_close(tokens, from),
        tokens.len() <= usize::MAX,
    ensures
        primary_type_kind_reads(tokens, from, from + 2, TypeKind::Unit),
        well_bracketed(kinds_of(tokens), from, from + 2),
{
    let kinds = kinds_of(tokens);
    nothing_bracketed(kinds, from + 1);
    no_fat_arrow_after(tokens, from, from + 1);
    assert(parenthesized_type_reads(tokens, from, from + 2, TypeKind::Unit));
    assert(kinds[from] == TokenKind::LeftParen);
    assert(kinds[from + 1] == TokenKind::RightParen);
    wrapped(kinds, from, from + 1);
}

/// `'(' type ')'`, where no `=>` comes after it, which is that type.
proof fn type_in_parentheses(tokens: Seq<Token>, from: int, middle: int, first: Type)
    requires
        0 <= from,
        kind_in(tokens, from) == TokenKind::LeftParen,
        type_read(tokens, TypeBinding::Any, from + 1, middle, first),
        kind_in(tokens, middle) == TokenKind::RightParen,
        brackets_close(tokens),
        no_fat_arrow_after_close(tokens, from),
        tokens.len() <= usize::MAX,
    ensures
        primary_type_kind_reads(tokens, from, middle + 1, first.kind),
        well_bracketed(kinds_of(tokens), from, middle + 1),
        middle + 1 <= tokens.len(),
{
    let kinds = kinds_of(tokens);
    type_takes_a_token(tokens, TypeBinding::Any, from + 1, middle, first);
    no_fat_arrow_after(tokens, from, middle);
    assert(Type { kind: first.kind, span: span_over(tokens, from + 1, middle) } == first);
    assert(parenthesized_type_reads(tokens, from, middle + 1, first.kind));
    assert(kinds[from] == TokenKind::LeftParen);
    assert(kinds[middle] == TokenKind::RightParen);
    wrapped(kinds, from, middle);
}

/// `'(' type ',' type (',' type)* ','? ')'`, where no `=>` comes after it.
proof fn tuple_type(tokens: Seq<Token>, from: int, middle: int, close: int, first: Type, later: Seq<Type>, kind: TypeKind)
    requires
        0 <= from,
        kind_in(tokens, from) == TokenKind::LeftParen,
        type_read(tokens, TypeBinding::Any, from + 1, middle, first),
        kind_in(tokens, middle) == TokenKind::Comma,
        types_listed(tokens, middle, close, later, true),
        well_bracketed(kinds_of(tokens), middle + 1, close),
        kind_in(tokens, close) == TokenKind::RightParen,
        brackets_close(tokens),
        no_fat_arrow_after_close(tokens, from),
        tokens.len() <= usize::MAX,
        kind matches TypeKind::Tuple(items) && items@ == seq![first] + later,
    ensures
        primary_type_kind_reads(tokens, from, close + 1, kind),
        well_bracketed(kinds_of(tokens), from, close + 1),
        close + 1 <= tokens.len(),
{
    let kinds = kinds_of(tokens);
    let items = match kind {
        TypeKind::Tuple(items) => items@,
        _ => seq![],
    };
    type_takes_a_token(tokens, TypeBinding::Any, from + 1, middle, first);
    assert(kinds[middle] == TokenKind::Comma);
    no_bracket(kinds, middle);
    joined(kinds, from + 1, middle, middle + 1);
    joined(kinds, from + 1, middle + 1, close);
    if types_between(tokens, middle + 1, close, later) {
        types_after_first(tokens, from + 1, middle, close, first, later);
    } else {
        types_after_first(tokens, from + 1, middle, close - 1, first, later);
    }
    assert(types_listed(tokens, from, close, items, true));
    no_fat_arrow_after(tokens, from, close);
    assert(parenthesized_type_reads(tokens, from, close + 1, kind));
    assert(kinds[from] == TokenKind::LeftParen);
    assert(kinds[close] == TokenKind::RightParen);
    wrapped(kinds, from, close);
}

/// `rowLabel ':' type`.
proof fn field_read(tokens: Seq<Token>, at: int, colon: int, end: int, name: QualifiedName, field: RowField)
    requires
        the_qualified_name(tokens, at, name),
        name.first == field.label,
        colon == qualified_end(at, name),
        kind_in(tokens, colon) == TokenKind::Colon,
        type_read(tokens, TypeBinding::Any, colon + 1, end, field.field_type),
    ensures
        field_reads(tokens, at, end, field),
        well_bracketed(kinds_of(tokens), at, end),
        at < end <= tokens.len(),
{
    let kinds = kinds_of(tokens);
    qualified_name_well_bracketed(tokens, at, name);
    type_takes_a_token(tokens, TypeBinding::Any, colon + 1, end, field.field_type);
    assert(the_qualified_name(tokens, at, name));
    assert(kinds[colon] == TokenKind::Colon);
    no_bracket(kinds, colon);
    joined(kinds, at, colon, colon + 1);
    joined(kinds, at, colon + 1, end);
}

/// One more field after those before it, past a comma if there were any.
proof fn fields_grow(tokens: Seq<Token>, from: int, at: int, end: int, before: Seq<RowField>, fields: Seq<RowField>)
    requires
        0 <= from,
        fields.len() == before.len() + 1,
        fields.drop_last() == before,
        field_reads(tokens, at, end, fields.last()),
        well_bracketed(kinds_of(tokens), at, end),
        before.len() == 0 && at == from + 1 || before.len() > 0 && kind_in(tokens, at - 1) == TokenKind::Comma
            && fields_between(tokens, from + 1, at - 1, before) && well_bracketed(kinds_of(tokens), from + 1, at - 1),
        at < end <= tokens.len(),
    ensures
        fields_between(tokens, from + 1, end, fields),
        well_bracketed(kinds_of(tokens), from + 1, end),
{
    let kinds = kinds_of(tokens);
    if before.len() == 0 {
        assert(fields[0] == fields.last());
    } else {
        assert(kinds[at - 1] == TokenKind::Comma);
        no_bracket(kinds, at - 1);
        joined(kinds, from + 1, at - 1, at);
        joined(kinds, from + 1, at, end);
        assert(kind_in(tokens, at - 1) == TokenKind::Comma);
    }
}

/// A row with fields, ending in nothing, a comma, or `'|' identifier`, up to the `}` at `close`.
proof fn row_with_fields(tokens: Seq<Token>, from: int, after: int, close: int, fields: Seq<RowField>, rest: Option<Name>)
    requires
        0 <= from,
        fields.len() > 0,
        fields_between(tokens, from + 1, after, fields),
        well_bracketed(kinds_of(tokens), from + 1, after),
        kind_in(tokens, close) == TokenKind::RightBrace,
        rest is None && close == after
            || rest is None && close == after + 1 && kind_in(tokens, after) == TokenKind::Comma
            || close == after + 2 && kind_in(tokens, after) == TokenKind::Pipe
                && (rest matches Some(variable) && identifier_reads(tokens, after + 1, variable)),
    ensures
        row_reads(tokens, from, close, fields, rest),
        well_bracketed(kinds_of(tokens), from + 1, close),
{
    let kinds = kinds_of(tokens);
    if close == after + 1 {
        assert(kinds[after] == TokenKind::Comma);
        no_bracket(kinds, after);
        joined(kinds, from + 1, after, after + 1);
    } else if close == after + 2 {
        assert(kinds[after] == TokenKind::Pipe);
        assert(kinds[after + 1] == tokens[after + 1].kind);
        no_bracket(kinds, after);
        no_bracket(kinds, after + 1);
        joined(kinds, from + 1, after, after + 1);
        joined(kinds, from + 1, after + 1, after + 2);
    }
}

/// `{}` or `{ | r }`.
proof fn row_without_fields(tokens: Seq<Token>, from: int, close: int, fields: Seq<RowField>, rest: Option<Name>)
    requires
        0 <= from,
        fields.len() == 0,
        kind_in(tokens, close) == TokenKind::RightBrace,
        rest is None && close == from + 1
            || close == from + 3 && kind_in(tokens, from + 1) == TokenKind::Pipe
                && (rest matches Some(variable) && identifier_reads(tokens, from + 2, variable)),
    ensures
        row_reads(tokens, from, close, fields, rest),
        well_bracketed(kinds_of(tokens), from + 1, close),
{
    let kinds = kinds_of(tokens);
    if close == from + 1 {
        nothing_bracketed(kinds, from + 1);
    } else {
        assert(kinds[from + 1] == TokenKind::Pipe);
        assert(kinds[from + 2] == tokens[from + 2].kind);
        no_bracket(kinds, from + 1);
        no_bracket(kinds, from + 2);
        joined(kinds, from + 1, from + 2, from + 3);
    }
}

/// `'{' row? '}'`.
proof fn record_type(tokens: Seq<Token>, from: int, close: int, kind: TypeKind)
    requires
        0 <= from < close,
        kind_in(tokens, from) == TokenKind::LeftBrace,
        kind_in(tokens, close) == TokenKind::RightBrace,
        kind matches TypeKind::Record(row) && row_reads(tokens, from, close, row.fields@, row.rest),
        well_bracketed(kinds_of(tokens), from + 1, close),
    ensures
        primary_type_kind_reads(tokens, from, close + 1, kind),
        well_bracketed(kinds_of(tokens), from, close + 1),
        close + 1 <= tokens.len(),
{
    let kinds = kinds_of(tokens);
    assert(record_type_reads(tokens, from, close + 1, kind));
    assert(kinds[from] == TokenKind::LeftBrace);
    assert(kinds[close] == TokenKind::RightBrace);
    wrapped(kinds, from, close);
}

/// A type variable, or a qualified name alone, where nothing that would go on from it comes next.
proof fn named_alone(tokens: Seq<Token>, from: int, name: QualifiedName, kind: TypeKind)
    requires
        the_qualified_name(tokens, from, name),
        !goes_on_from_type_name(kind_in(tokens, qualified_end(from, name))),
        kind == if kind_in(tokens, from) == TokenKind::LowerName && name.rest@.len() == 0 {
            TypeKind::Variable(name.first)
        } else {
            TypeKind::Named(name)
        },
    ensures
        primary_type_kind_reads(tokens, from, qualified_end(from, name), kind),
        well_bracketed(kinds_of(tokens), from, qualified_end(from, name)),
        qualified_end(from, name) <= tokens.len(),
{
    qualified_name_well_bracketed(tokens, from, name);
    assert(identifier_reads(tokens, from, name.first));
    assert(named_type_reads(tokens, from, qualified_end(from, name), kind));
}

/// `T(...)`, read and complained of as `T` alone.
proof fn wrongly_applied(tokens: Seq<Token>, from: int, name: QualifiedName, close: int, arguments: Seq<Type>)
    requires
        the_qualified_name(tokens, from, name),
        kind_in(tokens, qualified_end(from, name)) == TokenKind::LeftParen,
        types_listed(tokens, qualified_end(from, name), close, arguments, false),
        arguments.len() > 0,
        well_bracketed(kinds_of(tokens), qualified_end(from, name) + 1, close),
        kind_in(tokens, close) == TokenKind::RightParen,
    ensures
        primary_type_kind_reads(tokens, from, close + 1, TypeKind::Named(name)),
        well_bracketed(kinds_of(tokens), from, close + 1),
        close + 1 <= tokens.len(),
{
    let kinds = kinds_of(tokens);
    let open = qualified_end(from, name);
    qualified_name_well_bracketed(tokens, from, name);
    assert(identifier_reads(tokens, from, name.first));
    assert(types_listed(tokens, open, close, arguments, false));
    assert(0 < arguments.len());
    assert(named_type_reads(tokens, from, close + 1, TypeKind::Named(name)));
    assert(kinds[open] == TokenKind::LeftParen);
    assert(kinds[close] == TokenKind::RightParen);
    wrapped(kinds, open, close);
    joined(kinds, from, open, close + 1);
}

/// `Set[T]`, `List[T]`, or `T[...]` for the rest.
proof fn applied(tokens: Seq<Token>, from: int, name: QualifiedName, close: int, arguments: Seq<Type>, kind: TypeKind)
    requires
        the_qualified_name(tokens, from, name),
        kind_in(tokens, qualified_end(from, name)) == TokenKind::LeftBracket,
        types_listed(tokens, qualified_end(from, name), close, arguments, false),
        well_bracketed(kinds_of(tokens), qualified_end(from, name) + 1, close),
        kind_in(tokens, close) == TokenKind::RightBracket,
        arguments.len() == 1 && name.rest@.len() == 0 && kind_in(tokens, from) == TokenKind::SetWord
            && kind == TypeKind::Set(Box::new(arguments[0]))
            || arguments.len() == 1 && name.rest@.len() == 0 && kind_in(tokens, from) == TokenKind::ListWord
                && kind == TypeKind::List(Box::new(arguments[0]))
            || !(arguments.len() == 1 && name.rest@.len() == 0 && (kind_in(tokens, from) == TokenKind::SetWord
                || kind_in(tokens, from) == TokenKind::ListWord))
                && (kind matches TypeKind::Application { constructor, arguments: listed } && constructor == name
                    && listed@ == arguments),
    ensures
        primary_type_kind_reads(tokens, from, close + 1, kind),
        well_bracketed(kinds_of(tokens), from, close + 1),
        close + 1 <= tokens.len(),
{
    let kinds = kinds_of(tokens);
    let open = qualified_end(from, name);
    qualified_name_well_bracketed(tokens, from, name);
    assert(identifier_reads(tokens, from, name.first));
    if arguments.len() == 1 && name.rest@.len() == 0 && (kind_in(tokens, from) == TokenKind::SetWord
        || kind_in(tokens, from) == TokenKind::ListWord) {
        assert(types_between(tokens, open + 1, close, arguments));
        assert(type_reads(tokens, TypeBinding::Any, from + 2, close, arguments[0]));
    }
    assert(named_type_reads(tokens, from, close + 1, kind));
    assert(kinds[open] == TokenKind::LeftBracket);
    assert(kinds[close] == TokenKind::RightBracket);
    wrapped(kinds, open, close);
    joined(kinds, from, open, close + 1);
}

/// A reading before any link starts a chain.
proof fn primary_starts_chain(tokens: Seq<Token>, floor: TypeBinding, from: int, end: int, read: Type)
    requires
        0 <= from < end <= tokens.len(),
        read.span == span_over(tokens, from, end),
        primary_type_kind_reads(tokens, from, end, read.kind),
    ensures
        type_chain_reads(tokens, floor, from, end, read),
{
    assert(primary_type_reads(tokens, from, end, read));
}

/// A chain goes on by a link to the type after it.
proof fn linked(tokens: Seq<Token>, floor: TypeBinding, from: int, link: int, end: int, before: Type, right: Type, holds: TypeBinding, read: Type)
    requires
        type_chain_reads(tokens, floor, from, link, before),
        well_bracketed(kinds_of(tokens), from, link),
        from < link,
        holds == TypeBinding::Function && kind_in(tokens, link) == TokenKind::Arrow
            || holds == TypeBinding::Operator && kind_in(tokens, link) == TokenKind::FatArrow,
        type_tightness(holds) >= type_tightness(floor),
        type_read(tokens, holds, link + 1, end, right),
        read.span == span_over(tokens, from, end),
        match read.kind {
            TypeKind::Function { argument, result } => holds == TypeBinding::Function && *argument == before && *result == right,
            TypeKind::Operator { arguments, result } => holds == TypeBinding::Operator && arguments@.len() == 1
                && arguments@[0] == before && *result == right,
            _ => false,
        },
    ensures
        type_chain_reads(tokens, floor, from, end, read),
        well_bracketed(kinds_of(tokens), from, end),
        end <= tokens.len(),
{
    let kinds = kinds_of(tokens);
    type_takes_a_token(tokens, holds, link + 1, end, right);
    assert(kind_in(tokens, link) == TokenKind::Arrow || kind_in(tokens, link) == TokenKind::FatArrow);
    assert(type_chain_reads(tokens, floor, from, end, read));
    assert(kinds[link] == tokens[link].kind);
    no_bracket(kinds, link);
    joined(kinds, from, link, link + 1);
    joined(kinds, from, link + 1, end);
}

/// The same between brackets, with perhaps a comma after the last.
proof fn types_listed_from_items(reads: spec_fn(Seq<Token>, int, int, Type) -> bool, tokens: Seq<Token>, open: int, close: int, items: Seq<Type>, trailing: bool)
    requires
        forall|from: int, to: int, one: Type| #[trigger] reads(tokens, from, to, one) ==> type_read(tokens, TypeBinding::Any, from, to, one),
        listed_up_to(reads, tokens, open + 1, close, items, trailing),
        0 <= open,
        close < tokens.len(),
    ensures
        types_listed(tokens, open, close, items, trailing),
        well_bracketed(kinds_of(tokens), open + 1, close),
        items.len() > 0,
{
    let kinds = kinds_of(tokens);
    if comma_list(reads, tokens, open + 1, close, items) {
        types_from_items(reads, tokens, open + 1, close, items);
    } else {
        types_from_items(reads, tokens, open + 1, close - 1, items);
        assert(kinds[close - 1] == TokenKind::Comma);
        no_bracket(kinds, close - 1);
        joined(kinds, open + 1, close - 1, close);
    }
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
    // A name of two or three bytes: its mark, its first digit, and perhaps a second.
    let first_at = start.wrapping_add(1);
    if end == start || end == first_at {
        return None;
    }
    let ones_at = first_at.wrapping_add(1);
    if end != ones_at && end != ones_at.wrapping_add(1) {
        return None;
    }
    /*@ proof { let word = bytes@.subrange(start as int, end as int); assert(word[0] == bytes@[start as int]); assert(word[1] == bytes@[start + 1]); if end != ones_at { assert(word[2] == bytes@[start + 2]); } } @*/
    let mark = bytes[start];
    let first = bytes[first_at];
    if mark != b'_' || !in_range(first, b'1', b'9') {
        return None;
    }
    let first = u32::from(first.wrapping_sub(b'0'));
    if end == ones_at {
        return Some(first);
    }
    let ones = bytes[ones_at];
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
/*@ ensures found is Some ==> kind != TokenKind::End, found == qualifier_word(kind), @*/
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

fn starts_definition(kind: TokenKind) -> bool /*@ named starts @*/
/*@ ensures starts == definition_word(kind), @*/
{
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
fn ends_declaration(kind: TokenKind) -> bool /*@ named ends @*/
/*@ ensures ends == ends_a_declaration(kind), @*/
{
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
#[derive(Clone, Copy, PartialEq, /*@ Structural, @*/ Eq)]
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

    fn next_kind(&self) -> TokenKind /*@ named kind @*/
/*@ requires self.well(), ensures kind == self.kind_of(self.position + 1), @*/ {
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
            final(self).taken@ == old(self).taken@,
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
            final(self).taken@ == old(self).taken@,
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
            token is Ok ==> old(self).here() == kind,
            token is Ok && kind != TokenKind::End ==> final(self).position == old(self).position + 1,
            token matches Ok(found) ==> (old(self).position < old(self).tokens@.len()
                ==> found == old(self).tokens@[old(self).position as int]),
            final(self).taken@ == old(self).taken@,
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
    /*@ requires old(self).well(), ensures keeps_on(*old(self), *final(self)), final(self).position == old(self).position,
    final(self).taken@ == old(self).taken@, @*/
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
    fn accept_empty(&mut self, close: TokenKind) -> bool /*@ named closed @*/
/*@
        requires
            old(self).well(),
        ensures
            keeps_on(*old(self), *final(self)),
            close != TokenKind::End && close != TokenKind::Comma && closed ==> {
                ||| old(self).here() == close && final(self).position == old(self).position + 1
                ||| old(self).here() == TokenKind::Comma && old(self).kind_of(old(self).position + 1) == close
                    && final(self).position == old(self).position + 2
            },
            close != TokenKind::End && close != TokenKind::Comma && !closed ==> final(self).position == old(self).position,
            final(self).taken@ == old(self).taken@,
    @*/ {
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
    fn span_from(&self, start: usize) -> Span /*@ named span @*/
/*@
        requires
            self.well(),
        ensures
            span.start == start,
            0 < self.position <= self.tokens@.len() ==> span.end == self.tokens@[self.position - 1].end,
    @*/ {
        let end = match self.position.checked_sub(1) {
            Some(last) => self.token_at(last).end,
            None => start,
        };
        Span { start, end }
    }

    // ---- readings ----

    /// Which of a token's readings to take, the first until a dead end says otherwise. An expression asks
    /// again each time it hands the token to the one around it.
    fn reading(&mut self, at: usize, last: usize) -> usize /*@ named chosen @*/
/*@
        requires
            old(self).well(),
        ensures
            keeps_on(*old(self), *final(self)),
            final(self).position == old(self).position,
            final(self).taken@ == old(self).taken@,
            chosen == (if old(self).taken@.dom().contains(at) { old(self).taken@[at] } else { 0 }),
    @*/ {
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
    fn goes_on(&mut self, at: usize, owes_body: bool) -> bool /*@ named goes @*/
/*@ requires old(self).well(), ensures keeps_on(*old(self), *final(self)), !owes_body ==> goes, final(self).position == old(self).position,
        final(self).taken@ == old(self).taken@, !old(self).taken@.dom().contains(at) ==> goes,
        goes == goes_on_under(old(self).taken@, owes_body, at as int), @*/ {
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
        /*@ Ghost(reads): Ghost<spec_fn(Seq<Token>, int, int, T) -> bool>, @*/
        /*@ Ghost(first): Ghost<spec_fn(Seq<Token>, Map<usize, usize>, Map<usize, usize>, u64, u64, int, int, Result<T, Refusal>) -> bool>, @*/
    ) -> Result<Vec<T>, Refusal> /*@ named read @*/
/*@
        requires
            old(self).well(),
            forall|parser: &mut Self| (*parser).well() ==> item.requires((parser,)),
            forall|parser: &mut Self, out: Result<T, Refusal>|
                item.ensures((parser,), out) ==> keeps_on(*parser, *final(parser)),
            forall|parser: &mut Self, out: Result<T, Refusal>| item.ensures((parser,), out) ==> (out matches Ok(one)
                ==> reads((*parser).tokens@, (*parser).position as int, (*final(parser)).position as int, one)),
            forall|parser: &mut Self, out: Result<T, Refusal>| item.ensures((parser,), out) ==> first((*parser).tokens@,
                (*parser).taken@, (*final(parser)).taken@, (*parser).readings_left, (*final(parser)).readings_left,
                (*parser).position as int, (*final(parser)).position as int, out),
        ensures
            keeps_on(*old(self), *final(self)),
            close != TokenKind::End && close != TokenKind::Comma ==> (read matches Ok(items) ==> {
                &&& final(self).position > 0
                &&& kind_in(old(self).tokens@, final(self).position - 1) == close
                &&& listed_up_to(reads, old(self).tokens@, old(self).position as int, final(self).position - 1, items@, trailing)
            }),
            first_keeps(first) ==> keeps_taken(*old(self), *final(self)),
            first_same(first) ==> final(self).taken@ == old(self).taken@,
            first_unspent(first) ==> (read is Ok ==> keeps_unspent(*old(self), *final(self))),
            first_unspent(first) ==> (close != TokenKind::End && close != TokenKind::Comma ==> (read matches Ok(items)
                ==> (final(self).readings_left == old(self).readings_left ==> listed_up_to(first_reads_unspent(first,
                old(self).taken@), old(self).tokens@, old(self).position as int, final(self).position - 1, items@, trailing)))),
            first_keeps(first) ==> (close != TokenKind::End && close != TokenKind::Comma ==> (read matches Ok(items)
                ==> (once_stretch(old(self).tokens@, old(self).position as int, final(self).position as int)
                ==> listed_up_to(first_reads(first, old(self).taken@), old(self).tokens@, old(self).position as int,
                    final(self).position - 1, items@, trailing)))),
    @*/ {
        let mut items = Vec::new();
        loop
        /*@
            invariant
                keeps_on(*old(self), *self),
                forall|parser: &mut Self| (*parser).well() ==> item.requires((parser,)),
                forall|parser: &mut Self, out: Result<T, Refusal>|
                    item.ensures((parser,), out) ==> keeps_on(*parser, *final(parser)),
                forall|parser: &mut Self, out: Result<T, Refusal>| item.ensures((parser,), out) ==> (out matches Ok(one)
                    ==> reads((*parser).tokens@, (*parser).position as int, (*final(parser)).position as int, one)),
                items@.len() == 0 ==> self.position == old(self).position,
                close != TokenKind::End && close != TokenKind::Comma && items@.len() > 0 ==> {
                    &&& self.position > 0
                    &&& kind_in(old(self).tokens@, self.position - 1) == TokenKind::Comma
                    &&& comma_list(reads, old(self).tokens@, old(self).position as int, self.position - 1, items@)
                },
                forall|parser: &mut Self, out: Result<T, Refusal>| item.ensures((parser,), out) ==> first((*parser).tokens@,
                    (*parser).taken@, (*final(parser)).taken@, (*parser).readings_left, (*final(parser)).readings_left,
                    (*parser).position as int, (*final(parser)).position as int, out),
                first_keeps(first) ==> (once_stretch(old(self).tokens@, old(self).position as int, self.position as int)
                    ==> self.taken@ == old(self).taken@),
                first_same(first) ==> self.taken@ == old(self).taken@,
                first_unspent(first) ==> keeps_unspent(*old(self), *self),
                first_unspent(first) ==> (close != TokenKind::End && close != TokenKind::Comma && items@.len() > 0
                    ==> (self.readings_left == old(self).readings_left ==> comma_list(first_reads_unspent(first,
                    old(self).taken@), old(self).tokens@, old(self).position as int, self.position - 1, items@))),
                first_keeps(first) ==> (close != TokenKind::End && close != TokenKind::Comma && items@.len() > 0
                    ==> (once_stretch(old(self).tokens@, old(self).position as int, self.position - 1)
                    ==> comma_list(first_reads(first, old(self).taken@), old(self).tokens@, old(self).position as int,
                        self.position - 1, items@))),
            decreases
                self.left(),
        @*/
        {
            /*@ let ghost before = items@; @*/
            /*@ let ghost at = self.position as int; @*/
            /*@ let ghost taken_before = self.taken@; @*/
            /*@ let ghost left_before = self.readings_left; @*/
            /*@ proof { once_split(old(self).tokens@, old(self).position as int, at); } @*/
            items.push(item(self)?);
            /*@
            proof {
                let (tokens, start) = (old(self).tokens@, old(self).position as int);
                if close != TokenKind::End && close != TokenKind::Comma {
                    assert(reads(tokens, at, self.position as int, items@.last()));
                    if before.len() > 0 {
                        assert(items@.drop_last() =~= before);
                        assert(kind_in(tokens, at - 1) == TokenKind::Comma);
                        assert(comma_list(reads, tokens, start, at - 1, items@.drop_last()));
                    } else {
                        assert(items@[0] == items@.last());
                    }
                    assert(comma_list(reads, tokens, start, self.position as int, items@));
                }
                if once_stretch(tokens, start, self.position as int) {
                    once_within(tokens, start, self.position as int, start, at);
                    once_within(tokens, start, self.position as int, at, self.position as int);
                    if before.len() > 0 {
                        once_within(tokens, start, self.position as int, start, at - 1);
                    }
                }
                if before.len() > 0 {
                    assert(items@.drop_last() =~= before);
                    comma_lists_grow(tokens, start, at - 1, self.position as int, items@);
                } else {
                    assert(items@[0] == items@.last());
                }
                if first_same(first) {
                    assert(first(tokens, taken_before, self.taken@, left_before, self.readings_left, at, self.position as int,
                        Ok(items@.last())));
                    assert(self.taken@ == old(self).taken@);
                }
                if first_unspent(first) {
                    assert(first(tokens, taken_before, self.taken@, left_before, self.readings_left, at, self.position as int,
                        Ok(items@.last())));
                    if self.readings_left == old(self).readings_left {
                        assert(taken_before == old(self).taken@);
                        assert(self.taken@ == old(self).taken@);
                        assert(left_before == self.readings_left);
                        assert(first_reads_unspent(first, old(self).taken@)(tokens, at, self.position as int, items@.last()));
                    }
                }
                if first_keeps(first) && once_stretch(tokens, start, self.position as int) {
                    assert(first(tokens, taken_before, self.taken@, left_before, self.readings_left, at, self.position as int,
                        Ok(items@.last())));
                    assert(taken_before == old(self).taken@);
                    assert(self.taken@ == old(self).taken@);
                    assert(first_reads(first, old(self).taken@)(tokens, at, self.position as int, items@.last()));
                }
            }
            @*/
            /*@ let ghost item_end = self.position as int; @*/
            if self.accept(close) {
                /*@
                proof {
                    let (tokens, start) = (old(self).tokens@, old(self).position as int);
                    if once_stretch(tokens, start, self.position as int) {
                        once_within(tokens, start, self.position as int, start, item_end);
                    }
                }
                @*/
                return Ok(items);
            }
            self.require(TokenKind::Comma)?;
            /*@
            proof {
                let (tokens, start) = (old(self).tokens@, old(self).position as int);
                if once_stretch(tokens, start, self.position as int) {
                    once_within(tokens, start, self.position as int, start, item_end);
                }
            }
            @*/
            if trailing && self.accept(close) {
                /*@
                proof {
                    let (tokens, start) = (old(self).tokens@, old(self).position as int);
                    if once_stretch(tokens, start, self.position as int) {
                        once_within(tokens, start, self.position as int, start, item_end);
                    }
                }
                @*/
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
            final(self).taken@ == old(self).taken@,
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
            final(self).taken@ == old(self).taken@,
    @*/ {
        let first = self.identifier()?;
        let mut rest = Vec::new();
        loop
        /*@
            invariant
                keeps_on(*old(self), *self),
                parts_read(old(self).tokens@, old(self).position as int, first, rest@),
                self.position == old(self).position + 2 * rest@.len() + 1,
                self.taken@ == old(self).taken@,
            ensures
                keeps_on(*old(self), *self),
                parts_read(old(self).tokens@, old(self).position as int, first, rest@),
                self.position == old(self).position + 2 * rest@.len() + 1,
                self.here() != TokenKind::DoubleColon,
                self.taken@ == old(self).taken@,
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
    fn plain_name(&mut self) -> Result<Name<'text>, Refusal> /*@ named read @*/
    /*@
        requires
            old(self).well(),
        ensures
            keeps_on(*old(self), *final(self)),
            read matches Ok(label) ==> exists|name: QualifiedName| #[trigger] the_qualified_name(old(self).tokens@, old(self).position as int, name)
                && name.first == label && final(self).position == qualified_end(old(self).position as int, name),
            final(self).taken@ == old(self).taken@,
    @*/ {
        let first = self.position;
        let name = self.qualified_name()?;
        if name.as_plain().is_none() {
            self.fault(first, ParseErrorKind::QualifiedWherePlain);
        }
        /*@ proof { assert(the_qualified_name(old(self).tokens@, old(self).position as int, name)); } @*/
        Ok(name.first)
    }

    /// A name, or `and`, `or`, `iff`, `implies` or `leadsTo` taken as one: what a definition or a call can
    /// name, and what can follow a dot.
    fn operator_name(&mut self) -> Result<QualifiedName<'text>, Refusal> /*@ named read @*/
/*@ requires old(self).well(), ensures keeps_on(*old(self), *final(self)),
        read matches Ok(name) ==> after_dot_reads(old(self).tokens@, old(self).position as int, name)
            && final(self).position == qualified_end(old(self).position as int, name),
        final(self).taken@ == old(self).taken@, @*/ {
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

    fn binder(&mut self) -> Result<Binder<'text>, Refusal> /*@ named read @*/
/*@ requires old(self).well(), ensures keeps_on(*old(self), *final(self)),
        read matches Ok(binder) ==> binder_reads(old(self).tokens@, old(self).position as int, final(self).position as int, binder),
        final(self).taken@ == old(self).taken@, @*/ {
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
            end matches Some(end) ==> binder_ends_at(self.tokens@, at as int) == Some(end as int),
            end is None ==> binder_ends_at(self.tokens@, at as int) is None,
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
                name_pairs_end(self.tokens@, end as int) == name_pairs_end(self.tokens@, at + 1),
            decreases
                self.tokens@.len() - end,
        @*/
        {
            end = after(after(end));
        }
        Some(end)
    }

    /// Are these tokens, up to the parenthesis closing `open`, only binders with commas between them?
    fn holds_only_binders(&self, open: usize) -> bool /*@ named holds @*/
/*@ requires self.well(), ensures holds == binders_fill(self.tokens@, open as int), @*/ {
        let close = self.token_at(open).group.close;
        let mut at = after(open);
        loop
        /*@
            invariant
                self.well(),
                at > open || open as int >= self.tokens@.len(),
                (open as int) < self.tokens@.len() ==> close == self.tokens@[open as int].group.close,
                binders_fill(self.tokens@, open as int) == (close matches Some(c)
                    && binders_close_at(self.tokens@, at as int, c as int)),
            decreases
                self.tokens@.len() + 1 - at,
        @*/
        {
            /*@ proof { binder_bracketed(self.tokens@, at as int); } @*/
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
/*@ requires old(self).well(), ensures keeps_on(*old(self), *final(self)),
        final(self).position == past_doc_lines(old(self).tokens@, old(self).position as int), @*/ {
        let mut docs = Vec::new();
        while self.kind() == TokenKind::DocComment
        /*@
            invariant
                keeps_on(*old(self), *self),
                past_doc_lines(self.tokens@, self.position as int) == past_doc_lines(old(self).tokens@, old(self).position as int),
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
            declared matches Ok(declaration) ==> declaration_head_read(old(self).tokens@,
                past_doc_lines(old(self).tokens@, old(self).position as int), final(self).position as int, declaration.kind),
            declared matches Ok(declaration) ==> type_declaration_read(old(self).tokens@,
                past_doc_lines(old(self).tokens@, old(self).position as int), final(self).position as int, declaration.kind),
    @*/ {
        self.type_variables.clear();
        let docs = self.doc_lines();
        /*@ let ghost first = self.position as int; @*/
        let start = self.token().start;
        let depth = self.top.child();
        let here = self.kind();
        let kind = if matches!(here, TokenKind::Const | TokenKind::Var) {
            let is_constant = here == TokenKind::Const;
            self.advance();
            let name = self.qualified_name()?;
            self.require(TokenKind::Colon)?;
            let annotation = self.type_expression(TypeBinding::Any, false, depth)?;
            /*@ proof { typed_name_once(self.tokens@, first + 1, self.position as int, name, annotation); } @*/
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
                /*@ Ghost(any_reading()), @*/
                /*@ Ghost(any_firsts()), @*/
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
    /*@ requires old(self).well(), ensures keeps_on(*old(self), *final(self)), final(self).position == old(self).position, @*/
    {
        let last = name.last();
        if starts_lower_case(self.text.as_bytes(), last.span.start, last.span.end) {
            self.fault(last_token, ParseErrorKind::LowerCaseTypeName);
        }
    }

    fn refuse_unbound_type_variables(&mut self, head: &TypeHead<'text>)
    /*@ requires old(self).well(), ensures keeps_on(*old(self), *final(self)), final(self).position == old(self).position, @*/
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
            defined matches Ok(kind) ==> one_type_definition(old(self).tokens@, old(self).position as int,
                final(self).position as int, kind),
     @*/ {
        /*@ let ghost tokens = self.tokens@; @*/
        /*@ let ghost start = self.position as int; @*/
        self.require(TokenKind::Type)?;
        let name = self.qualified_name()?;
        let name_last = self.position.saturating_sub(1);
        if !matches!(self.kind(), TokenKind::Equal | TokenKind::LeftBracket) {
            self.refuse_lower_case_type_name(&name, name_last);
            /*@ proof { type_definition_once(tokens, start, self.position as int, DeclarationKind::AbstractType { name }); } @*/
            return Ok(DeclarationKind::AbstractType { name });
        }
        /*@ let ghost open = self.position as int; @*/
        /*@ let ghost lower_names = |tokens: Seq<Token>, from: int, to: int, one: Name<'text>| type_parameter_reads(tokens, from, to, one); @*/
        let mut parameters = Vec::new();
        if self.accept(TokenKind::LeftBracket) {
            parameters = self.items_until(
                TokenKind::RightBracket,
                false,
                |parser: &mut Self| -> Result<Name<'text>, Refusal> /*@ named out @*/
                /*@
                    requires
                        old(parser).well(),
                    ensures
                        keeps_on(*old(parser), *final(parser)),
                        out matches Ok(one) ==> type_parameter_reads(old(parser).tokens@, old(parser).position as int,
                            final(parser).position as int, one),
                @*/
                {
                    let token = parser.require(TokenKind::LowerName)?;
                    Ok(parser.name_of(token))
                },
                /*@ Ghost(lower_names), @*/
                /*@ Ghost(any_firsts()), @*/
            )?;
            /*@
            proof {
                parameters_from_items(lower_names, tokens, open, self.position - 1, parameters@);
                assert(parameters_read(tokens, open, parameters@));
            }
            @*/
        }
        self.require(TokenKind::Equal)?;
        let head = TypeHead { name, parameters };
        /*@ let ghost at = self.position as int; @*/
        /*@
        proof {
            assert(type_head_reads(tokens, start + 1, head));
            assert(kind_in(tokens, head_end(start + 1, head)) == TokenKind::Equal);
            assert(at == head_end(start + 1, head) + 1);
        }
        @*/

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
        /*@
        proof {
            if name_kind(kind_in(tokens, at)) || reserved_kind(kind_in(tokens, at)) {
                assert(name_end is Some && name_end->Some_0 == name_pairs_end(tokens, at + 1));
                assert(after_name == kind_in(tokens, name_pairs_end(tokens, at + 1)));
            } else {
                assert(name_end is None);
            }
        }
        @*/
        if leading_pipe || reads_as_variant {
            self.accept(TokenKind::Pipe);
            /*@ let ghost first = self.position as int; @*/
            let mut variants = Vec::new();
            loop
            /*@
                invariant_except_break
                    variants@.len() == 0 ==> self.position == first,
                    variants@.len() > 0 ==> {
                        &&& kind_in(tokens, self.position - 1) == TokenKind::Pipe
                        &&& variants_between(tokens, first, self.position - 1, variants@)
                    },
                invariant
                    keeps_on(*old(self), *self),
                    moved_past(*old(self), *self),
                    tokens == self.tokens@,
                ensures
                    keeps_on(*old(self), *self),
                    moved_past(*old(self), *self),
                    tokens == self.tokens@,
                    variants_between(tokens, first, self.position as int, variants@),
                    kind_in(tokens, self.position as int) != TokenKind::Pipe,
                decreases
                    self.left(),
            @*/
            {
                /*@ let ghost from = self.position as int; @*/
                /*@ let ghost before = variants@; @*/
                let label = self.plain_name()?;
                /*@ let ghost label_end = self.position as int; @*/
                let mut payload = None;
                if self.accept(TokenKind::LeftParen) {
                    payload = Some(self.type_expression(TypeBinding::Any, false, self.top.child())?);
                    self.require(TokenKind::RightParen)?;
                }
                /*@ proof { assert(payload_reads(tokens, label_end, self.position as int, payload)); } @*/
                variants.push(SumVariant { label, payload });
                /*@
                proof {
                    let name = choose|name: QualifiedName| #[trigger] the_qualified_name(tokens, from, name)
                        && name.first == label && label_end == qualified_end(from, name);
                    assert(variants@.drop_last() =~= before);
                    variants_grow(tokens, first, from, self.position as int, name, before, variants@);
                }
                @*/
                if !self.accept(TokenKind::Pipe) {
                    break;
                }
            }
            /*@
            proof {
                if !leading_pipe {
                    sum_goes_on(tokens, at, self.position as int, variants@);
                }
                assert(sum_reads(tokens, at, self.position as int, variants@));
            }
            @*/
            self.refuse_unbound_type_variables(&head);
            /*@ proof { type_definition_once(tokens, start, self.position as int, DeclarationKind::SumType { head, variants }); } @*/
            return Ok(DeclarationKind::SumType { head, variants });
        }
        if name_end.is_some() && ends_declaration(after_name) {
            let target = self.plain_name()?;
            /*@
            proof {
                let name = choose|name: QualifiedName| #[trigger] the_qualified_name(tokens, at, name)
                    && name.first == target && self.position == qualified_end(at, name);
                bare_name_read(tokens, at, self.position as int, name);
                type_definition_once(tokens, start, self.position as int, DeclarationKind::BareTypeName { head, target });
            }
            @*/
            return Ok(DeclarationKind::BareTypeName { head, target });
        }
        /*@ proof { alias_stands(tokens, at); } @*/
        let aliased = self.type_expression(TypeBinding::Any, false, self.top.child())?;
        self.refuse_lower_case_type_name(&head.name, name_last);
        self.refuse_unbound_type_variables(&head);
        /*@ proof { type_definition_once(tokens, start, self.position as int, DeclarationKind::TypeAlias { head, aliased }); } @*/
        Ok(DeclarationKind::TypeAlias { head, aliased })
    }

    // ---- types ----

    /// One type. A chain of `->` and `=>` spends a level per link, so the tree stays shallow. `tail` says
    /// the type ends the signature of a definition that owes a body, so the body could open right after it.
    fn type_expression(&mut self, floor: TypeBinding, tail: bool, depth: DepthLeft) -> Result<Type<'text>, Refusal> /*@ named read @*/
/*@
        requires
            old(self).well(),
        ensures
            keeps_on(*old(self), *final(self)),
            final(self).taken@ == old(self).taken@,
            !tail ==> (read matches Ok(one) ==> type_read(old(self).tokens@, floor, old(self).position as int, final(self).position as int, one)),
            !tail ==> (read matches Ok(one) ==> no_other_type(old(self).tokens@, floor, old(self).position as int, final(self).position as int, one)),
            tail ==> (read matches Ok(one) ==> (nothing_taken(old(self).taken@, old(self).position as int,
                final(self).position as int) ==> owed_type_read(old(self).tokens@, floor, old(self).position as int,
                final(self).position as int, one))),
            tail ==> (read matches Ok(one) ==> owed_type_read_under(old(self).tokens@, old(self).taken@, floor,
                old(self).position as int, final(self).position as int, one)),
        decreases
            depth.levels(), 0nat,
    @*/ {
        /*@ hide(once_stretch); @*/
        /*@ hide(keeps_taken); @*/
        /*@ hide(first_keeps); @*/
        /*@ let ghost levels = depth.levels(); @*/
        /*@ let ghost tokens = self.tokens@; @*/
        /*@ let ghost from = self.position as int; @*/
        /*@ let ghost taken0 = self.taken@; @*/
        /*@ let ghost types = |tokens: Seq<Token>, start: int, end: int, one: Type<'text>| type_read(tokens, TypeBinding::Any, start, end, one); @*/
        /*@ let ghost t = types; @*/
        /*@ let ghost n = same_firsts::<Type<'text>>(); @*/
        /*@ proof { same_firsts_keep::<Type<'text>>(); } @*/
        /*@ proof { assert(brackets_close(tokens)); assert(tokens.len() <= usize::MAX); } @*/
        let below = match depth.deeper() {
            Ok(below) => below,
            Err(reached) => return Err(self.too_deep(reached)),
        };
        let start = self.token().start;
        let first_token = self.position;
        let token = self.token();
        let kind = if token.kind == TokenKind::IntType {
            self.advance();
            /*@ proof { one_token_type(tokens, from, TypeKind::Int); if tail { under_like_unowed(tokens, taken0, from, from + 1, TypeKind::Int); } } @*/
            TypeKind::Int
        } else if token.kind == TokenKind::StrType {
            self.advance();
            /*@ proof { one_token_type(tokens, from, TypeKind::Str); if tail { under_like_unowed(tokens, taken0, from, from + 1, TypeKind::Str); } } @*/
            TypeKind::Str
        } else if token.kind == TokenKind::BoolType {
            self.advance();
            /*@ proof { one_token_type(tokens, from, TypeKind::Bool); if tail { under_like_unowed(tokens, taken0, from, from + 1, TypeKind::Bool); } } @*/
            TypeKind::Bool
        } else if token.kind == TokenKind::LeftParen {
            let names_operator = match token.group.close {
                Some(close) => self.kind_at(after(close)) == TokenKind::FatArrow,
                None => false,
            };
            /*@ proof { if !names_operator { assert(no_fat_arrow_after_close(tokens, from)); } } @*/
            self.advance();
            let any_type = |parser: &mut Self| -> Result<Type<'text>, Refusal> /*@ named out @*/
            /*@
                requires
                    old(parser).well(),
                ensures
                    keeps_on(*old(parser), *final(parser)),
                    final(parser).taken@ == old(parser).taken@,
                    out matches Ok(one) ==> type_read(old(parser).tokens@, TypeBinding::Any, old(parser).position as int,
                        final(parser).position as int, one),
            @*/
            {
                parser.type_expression(TypeBinding::Any, false, below.child())
            };
            if names_operator {
                let mut arguments = Vec::new();
                if !self.accept_empty(TokenKind::RightParen) {
                    arguments =
                        self.items_until(TokenKind::RightParen, true, any_type /*@ ,Ghost(t),Ghost(n)@*/)?;
                    /*@ proof { types_listed_from_items(types, tokens, from, self.position - 1, arguments@, true); } @*/
                }
                /*@ let ghost close = self.position - 1; @*/
                /*@
                proof {
                    assert(kind_in(tokens, close) == TokenKind::RightParen);
                    operator_arguments_close(tokens, from, close, arguments@);
                }
                @*/
                self.require(TokenKind::FatArrow)?;
                let result = Box::new(self.type_expression(TypeBinding::Any, tail, below.child())?);
                /*@
                proof {
                    if !tail {
                        assert(kind_in(tokens, close + 1) == TokenKind::FatArrow);
                        operator_type(tokens, from, close, self.position as int, TypeKind::Operator { arguments, result });
                    }
                    if tail {
                        assert(kind_in(tokens, close + 1) == TokenKind::FatArrow);
                        under_operator_type(tokens, taken0, from, close, self.position as int,
                            TypeKind::Operator { arguments, result });
                    }
                }
                @*/
                TypeKind::Operator { arguments, result }
            } else if self.accept(TokenKind::RightParen) {
                /*@ proof { assert(kind_in(tokens, from + 1) == TokenKind::RightParen); unit_type(tokens, from); if tail { owed_unit(tokens, from); under_alone(tokens, taken0, from, from + 2, TypeKind::Unit); } } @*/
                TypeKind::Unit
            } else {
                let first = self.type_expression(TypeBinding::Any, false, below.child())?;
                /*@ let ghost middle = self.position as int; @*/
                if self.accept(TokenKind::RightParen) {
                    /*@ proof { assert(kind_in(tokens, middle) == TokenKind::RightParen); type_in_parentheses(tokens, from, middle, first); if tail { owed_in_parentheses(tokens, from, middle, first); under_alone(tokens, taken0, from, middle + 1, first.kind); } } @*/
                    first.kind
                } else {
                    self.require(TokenKind::Comma)?;
                    /*@ proof { assert(kind_in(tokens, middle) == TokenKind::Comma); } @*/
                    let mut items =
                        self.items_until(TokenKind::RightParen, true, any_type /*@ ,Ghost(t),Ghost(n)@*/)?;
                    /*@ let ghost close = self.position - 1; @*/
                    /*@ let ghost later = items@; @*/
                    /*@ proof { types_listed_from_items(types, tokens, middle, close, later, true); } @*/
                    items.insert(0, first);
                    /*@
                    proof {
                        assert(items@ =~= seq![first] + later);
                        tuple_type(tokens, from, middle, close, first, later, TypeKind::Tuple(items));
                        if tail {
                            owed_tuple(tokens, from, middle, close, first, later, TypeKind::Tuple(items));
                            under_alone(tokens, taken0, from, close + 1, TypeKind::Tuple(items));
                        }
                    }
                    @*/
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
                /*@
                proof {
                    assert(kind_in(tokens, from + 1) == TokenKind::Pipe);
                    assert(kind_in(tokens, from + 3) == TokenKind::RightBrace);
                    row_without_fields(tokens, from, from + 3, fields@, rest);
                }
                @*/
            } else if !self.accept(TokenKind::RightBrace) {
                loop
                /*@
                    invariant_except_break
                        rest is None,
                        fields@.len() == 0 ==> self.position == from + 1,
                        fields@.len() > 0 ==> {
                            &&& kind_in(tokens, self.position - 1) == TokenKind::Comma
                            &&& fields_between(tokens, from + 1, self.position - 1, fields@)
                            &&& well_bracketed(kinds_of(tokens), from + 1, self.position - 1)
                        },
                    invariant
                        keeps_on(*old(self), *self),
                        below.levels() + 1 == levels,
                        levels == depth.levels(),
                        tokens == self.tokens@,
                        0 <= from,
                        self.taken@ == old(self).taken@,
                    ensures
                        keeps_on(*old(self), *self),
                        tokens == self.tokens@,
                        self.taken@ == old(self).taken@,
                        self.position > from + 1,
                        kind_in(tokens, self.position - 1) == TokenKind::RightBrace,
                        row_reads(tokens, from, self.position - 1, fields@, rest),
                        well_bracketed(kinds_of(tokens), from + 1, self.position - 1),
                    decreases
                        self.left(),
                @*/
                {
                    /*@ let ghost at = self.position as int; @*/
                    /*@ let ghost before = fields@; @*/
                    let label = self.plain_name()?;
                    /*@ let ghost colon = self.position as int; @*/
                    self.require(TokenKind::Colon)?;
                    /*@ proof { assert(kind_in(tokens, colon) == TokenKind::Colon); } @*/
                    let field_type = self.type_expression(TypeBinding::Any, false, below.child())?;
                    /*@ let ghost after_field = self.position as int; @*/
                    fields.push(RowField { label, field_type });
                    /*@
                    proof {
                        let name = choose|name: QualifiedName| #[trigger] the_qualified_name(tokens, at, name)
                            && name.first == label && colon == qualified_end(at, name);
                        field_read(tokens, at, colon, after_field, name, fields@.last());
                        assert(fields@.drop_last() =~= before);
                        assert(fields@.len() == before.len() + 1);
                        assert(field_reads(tokens, at, after_field, fields@.last()));
                        assert(at < after_field <= tokens.len());
                        if before.len() == 0 {
                            assert(at == from + 1);
                        } else {
                            assert(kind_in(tokens, at - 1) == TokenKind::Comma);
                            assert(fields_between(tokens, from + 1, at - 1, before));
                            assert(well_bracketed(kinds_of(tokens), from + 1, at - 1));
                        }
                        fields_grow(tokens, from, at, after_field, before, fields@);
                    }
                    @*/
                    if self.accept(TokenKind::Pipe) {
                        rest = Some(self.row_variable()?);
                        self.require(TokenKind::RightBrace)?;
                        /*@
                        proof {
                            assert(kind_in(tokens, after_field) == TokenKind::Pipe);
                            assert(kind_in(tokens, after_field + 2) == TokenKind::RightBrace);
                            row_with_fields(tokens, from, after_field, after_field + 2, fields@, rest);
                        }
                        @*/
                        break;
                    }
                    if self.accept(TokenKind::RightBrace) {
                        /*@
                        proof {
                            assert(kind_in(tokens, after_field) == TokenKind::RightBrace);
                            row_with_fields(tokens, from, after_field, after_field, fields@, rest);
                        }
                        @*/
                        break;
                    }
                    self.require(TokenKind::Comma)?;
                    /*@ proof { assert(kind_in(tokens, after_field) == TokenKind::Comma); } @*/
                    if self.accept(TokenKind::RightBrace) {
                        /*@
                        proof {
                            assert(kind_in(tokens, after_field + 1) == TokenKind::RightBrace);
                            row_with_fields(tokens, from, after_field, after_field + 1, fields@, rest);
                        }
                        @*/
                        break;
                    }
                }
            }
            /*@
            proof {
                if fields@.len() == 0 && rest is None {
                    assert(kind_in(tokens, from + 1) == TokenKind::RightBrace);
                    row_without_fields(tokens, from, from + 1, fields@, rest);
                }
                record_type(tokens, from, self.position - 1, TypeKind::Record(Row { fields, rest }));
                if tail {
                    under_like_unowed(tokens, taken0, from, self.position as int, TypeKind::Record(Row { fields, rest }));
                }
            }
            @*/
            TypeKind::Record(Row { fields, rest })
        } else if is_name(token.kind) || is_reserved(token.kind) {
            let name = self.qualified_name()?;
            let open = self.position;
            let any_type = |parser: &mut Self| -> Result<Type<'text>, Refusal> /*@ named out @*/
            /*@
                requires
                    old(parser).well(),
                ensures
                    keeps_on(*old(parser), *final(parser)),
                    final(parser).taken@ == old(parser).taken@,
                    out matches Ok(one) ==> type_read(old(parser).tokens@, TypeBinding::Any, old(parser).position as int,
                        final(parser).position as int, one),
            @*/
            {
                parser.type_expression(TypeBinding::Any, false, below.child())
            };
            if self.kind() == TokenKind::LeftParen && self.takes_arguments(open, false, tail) {
                self.fault(self.position, ParseErrorKind::ParenthesesOnTypeApplication);
                self.advance();
                let _arguments =
                    self.items_until(TokenKind::RightParen, false, any_type /*@ ,Ghost(t),Ghost(n)@*/)?;
                /*@
                proof {
                    if !tail {
                        let close = self.position - 1;
                        assert(kind_in(tokens, open as int) == TokenKind::LeftParen);
                        types_listed_from_items(types, tokens, open as int, close, _arguments@, false);
                        wrongly_applied(tokens, from, name, close, _arguments@);
                    }
                    if tail {
                        let close = self.position - 1;
                        assert(kind_in(tokens, open as int) == TokenKind::LeftParen);
                        types_listed_from_items(types, tokens, open as int, close, _arguments@, false);
                        under_wrongly_applied(tokens, taken0, from, name, close, _arguments@);
                    }
                }
                @*/
                TypeKind::Named(name)
            } else if self.kind() == TokenKind::LeftBracket {
                let is_collection =
                    matches!(token.kind, TokenKind::SetWord | TokenKind::ListWord) && name.as_plain().is_some();
                let holds_one = is_collection && self.token().group.commas == 0;
                if self.takes_arguments(open, holds_one, tail) {
                    self.advance();
                    let mut arguments = self.items_until(
                        TokenKind::RightBracket,
                        false,
                        any_type,
                        /*@ Ghost(types), @*/
                        /*@ Ghost(same_firsts()), @*/
                    )?;
                    /*@ let ghost close = self.position - 1; @*/
                    /*@ let ghost read_arguments = arguments@; @*/
                    /*@
                    proof {
                        assert(kind_in(tokens, open as int) == TokenKind::LeftBracket);
                        types_listed_from_items(types, tokens, open as int, close, read_arguments, false);
                    }
                    @*/
                    let is_map = match name.as_plain() {
                        Some(plain) => plain.text == "Map",
                        None => false,
                    };
                    // `Map[a, b]`: two arguments, which is one past one.
                    if is_map && arguments.len().checked_sub(1) == Some(1) {
                        self.fault(first_token, ParseErrorKind::MapTypeApplication);
                    }
                    let element = if is_collection && arguments.len() == 1 {
                        arguments.pop()
                    } else {
                        None
                    };
                    /*@
                    proof {
                        if !tail {
                            match element {
                                Some(ref one) => {
                                    assert(read_arguments[0] == *one);
                                    if token.kind == TokenKind::SetWord {
                                        applied(tokens, from, name, close, read_arguments, TypeKind::Set(Box::new(*one)));
                                    } else {
                                        applied(tokens, from, name, close, read_arguments, TypeKind::List(Box::new(*one)));
                                    }
                                },
                                None => {
                                    applied(tokens, from, name, close, read_arguments,
                                        TypeKind::Application { constructor: name, arguments });
                                },
                            }
                        }
                        if tail {
                            assert(holds_one == holds_one_at(tokens, from, open as int));
                            match element {
                                Some(ref one) => {
                                    assert(read_arguments[0] == *one);
                                    if token.kind == TokenKind::SetWord {
                                        under_applied(tokens, taken0, from, name, close, read_arguments, TypeKind::Set(Box::new(*one)));
                                    } else {
                                        under_applied(tokens, taken0, from, name, close, read_arguments, TypeKind::List(Box::new(*one)));
                                    }
                                },
                                None => {
                                    under_applied(tokens, taken0, from, name, close, read_arguments,
                                        TypeKind::Application { constructor: name, arguments });
                                },
                            }
                        }
                    }
                    @*/
                    match element {
                        Some(element) if token.kind == TokenKind::SetWord => TypeKind::Set(Box::new(element)),
                        Some(element) => TypeKind::List(Box::new(element)),
                        None => TypeKind::Application {
                            constructor: name,
                            arguments,
                        },
                    }
                } else {
                    /*@
                    proof {
                        if tail {
                            assert(holds_one == holds_one_at(tokens, from, open as int));
                            under_named_alone(tokens, taken0, from, name, if token.kind == TokenKind::LowerName && name.rest@.len() == 0 {
                                TypeKind::Variable(name.first)
                            } else {
                                TypeKind::Named(name)
                            });
                        }
                    }
                    @*/
                    self.name_as_type(token.kind, name, first_token)
                }
            } else {
                /*@
                proof {
                    if !tail {
                        named_alone(tokens, from, name, if token.kind == TokenKind::LowerName && name.rest@.len() == 0 {
                            TypeKind::Variable(name.first)
                        } else {
                            TypeKind::Named(name)
                        });
                    }
                    if tail {
                        under_named_alone(tokens, taken0, from, name, if token.kind == TokenKind::LowerName && name.rest@.len() == 0 {
                            TypeKind::Variable(name.first)
                        } else {
                            TypeKind::Named(name)
                        });
                    }
                }
                @*/
                self.name_as_type(token.kind, name, first_token)
            }
        } else {
            return Err(self.unexpected(Wanted::Type));
        };
        let mut left = Type {
            kind,
            span: self.span_from(start),
        };
        /*@ proof { if !tail { primary_starts_chain(tokens, floor, from, self.position as int, left); } } @*/
        /*@
        proof {
            if tail {
                under_primary_starts_chain(tokens, taken0, floor, from, self.position as int, left);
            }
        }
        @*/
        let mut spine = below;
        loop
        /*@
            invariant
                keeps_on(*old(self), *self),
                spine.levels() < levels,
                levels == depth.levels(),
                tokens == self.tokens@,
                self.position > from,
                start == tokens[from].start,
                !tail ==> type_chain_reads(tokens, floor, from, self.position as int, left),
                !tail ==> well_bracketed(kinds_of(tokens), from, self.position as int),
                self.taken@ == old(self).taken@,
                taken0 == old(self).taken@,
                tail ==> owed_chain_reads_under(tokens, taken0, floor, from, self.position as int, left)
                    && well_bracketed(kinds_of(tokens), from, self.position as int),
            ensures
                keeps_on(*old(self), *self),
                tokens == self.tokens@,
                self.taken@ == old(self).taken@,
                !tail ==> type_chain_reads(tokens, floor, from, self.position as int, left),
                !tail ==> well_bracketed(kinds_of(tokens), from, self.position as int),
                !type_goes_on_at(tokens, floor, self.position as int),
                tail ==> owed_chain_reads_under(tokens, taken0, floor, from, self.position as int, left)
                    && well_bracketed(kinds_of(tokens), from, self.position as int),
            decreases
                spine.levels(),
        @*/
        {
            /*@ let ghost link = self.position as int; @*/
            /*@ let ghost before = left; @*/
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
            /*@ let ghost end = self.position as int; @*/
            /*@ proof { if !tail { type_takes_a_token(tokens, holds, link + 1, end, *right); } } @*/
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
            /*@
            proof {
                if !tail {
                    assert(kind_in(tokens, link) == if is_function { TokenKind::Arrow } else { TokenKind::FatArrow });
                    linked(tokens, floor, from, link, end, before, *right, holds, left);
                }
                if tail {
                    assert(kind_in(tokens, link) == if is_function { TokenKind::Arrow } else { TokenKind::FatArrow });
                    under_linked(tokens, taken0, floor, from, link, end, before, *right, holds, left);
                }
            }
            @*/
            spine = match spine.child().deeper() {
                Ok(below) => below,
                Err(reached) => return Err(self.too_deep(reached)),
            };
        }
        /*@ proof { if !tail { read_one_way(tokens, floor, from, self.position as int, left); } } @*/
        /*@
        proof {
            if tail && nothing_taken(taken0, from, self.position as int) {
                under_owed_type_read(tokens, taken0, floor, from, self.position as int, left);
            }
        }
        @*/
        Ok(left)
    }

    /// Do the brackets after a type's name hold its arguments? Where a body is owed they could open it instead.
    /// Quint's grammar lists `Set[a]` and `List[a]` before the name alone, and the name alone before `T[a]`, so
    /// `val x = val y: T [a] [b]` has the body `[a][b]`.
    fn takes_arguments(&mut self, open: usize, arguments_first: bool, tail: bool) -> bool /*@ named takes @*/
/*@
        requires
            old(self).well(),
        ensures
            keeps_on(*old(self), *final(self)),
            !tail ==> takes,
            final(self).position == old(self).position,
            final(self).taken@ == old(self).taken@,
            tail && !old(self).taken@.dom().contains(open) ==> takes == arguments_first,
            tail ==> takes == ((reading_at(old(self).taken@, open as int) == 0) == arguments_first),
    @*/ {
        !tail || (self.reading(open, 1) == 0) == arguments_first
    }

    /// A name read as a type, whose first part is this token.
    fn name_as_type(&mut self, written: TokenKind, name: QualifiedName<'text>, token: usize) -> TypeKind<'text> /*@ named kind @*/
/*@
        requires
            old(self).well(),
        ensures
            keeps_on(*old(self), *final(self)),
            final(self).position == old(self).position,
            written == TokenKind::LowerName && name.rest@.len() == 0 ==> kind == TypeKind::Variable(name.first),
            !(written == TokenKind::LowerName && name.rest@.len() == 0) ==> kind == TypeKind::Named(name),
            final(self).taken@ == old(self).taken@,
    @*/ {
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

    fn row_variable(&mut self) -> Result<Name<'text>, Refusal> /*@ named read @*/
/*@
        requires
            old(self).well(),
        ensures
            keeps_on(*old(self), *final(self)),
            read matches Ok(variable) ==> identifier_reads(old(self).tokens@, old(self).position as int, variable)
                && final(self).position == old(self).position + 1,
            final(self).taken@ == old(self).taken@,
    @*/ {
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
            defined is Ok ==> keeps_unspent(*old(self), *final(self)),
            !follow.owes_body ==> (defined matches Ok(definition) ==> (first_stretch(old(self).tokens@, old(self).taken@,
                qualifier_end(old(self).tokens@, old(self).position as int), final(self).position as int)
                ==> definition_reads(old(self).tokens@, old(self).position as int, final(self).position as int,
                    definition, false))),
            follow.owes_body ==> (defined matches Ok(definition) ==> (unread_stretch(old(self).tokens@, old(self).taken@,
                old(self).position as int, final(self).position as int) ==> final(self).readings_left == old(self).readings_left
                ==> definition_reads(old(self).tokens@, old(self).position as int, final(self).position as int,
                    definition, true))),
            follow.owes_body ==> (defined matches Ok(definition) ==> (final(self).readings_left == old(self).readings_left
                ==> definition_under(old(self).tokens@, old(self).taken@, old(self).position as int,
                    final(self).position as int, definition))),
        decreases
            depth.levels(), 0nat,
    @*/ {
        /*@ hide(no_other_expr); @*/
        let below = match depth.deeper() {
            Ok(below) => below,
            Err(reached) => return Err(self.too_deep(reached)),
        };
        /*@ let ghost tokens = self.tokens@; @*/
        /*@ let ghost from = self.position as int; @*/
        /*@ let ghost taken0 = self.taken@; @*/
        let start = self.token().start;
        let qualifier = self.qualifier()?;
        /*@ let ghost after = self.position as int; @*/
        let can_destructure = matches!(qualifier, Qualifier::Val | Qualifier::PureVal);
        if can_destructure && matches!(self.kind(), TokenKind::LeftParen | TokenKind::LeftBrace) {
            let pattern = self.pattern()?;
            /*@ let ghost equal = self.position as int; @*/
            self.require(TokenKind::Equal)?;
            let value = self.expression(Binding::Any, follow, below.child())?;
            /*@ let ghost value_ends = self.position as int; @*/
            self.accept(TokenKind::Semicolon);
            /*@
            proof {
                assert(from < tokens.len());
                assert(start == tokens[from].start);
                if !follow.owes_body
                    && first_stretch(tokens, taken0, after, self.position as int) {
                    first_within(tokens, taken0, after, self.position as int, equal + 1, value_ends);
                    unread_within(tokens, taken0, from, self.position as int, equal + 1, value_ends);
                    expr_takes_a_token(tokens, Binding::Any, equal + 1, value_ends, value);
                    assert(then_semicolon(tokens, value_ends, self.position as int));
                    assert(value_then_end(tokens, equal + 1, self.position as int, value));
                    assert(pattern_reads(tokens, after, equal, pattern));
                    destructuring_read(tokens, from, equal, self.position as int, Definition::Destructuring(Destructuring {
                        pure: qualifier == Qualifier::PureVal,
                        pattern,
                        value,
                        span: span_over(tokens, from, self.position as int),
                    }), follow.owes_body);
                }
                if follow.owes_body && unread_stretch(tokens, taken0, from, self.position as int)
                    && self.readings_left == old(self).readings_left {
                    unread_within(tokens, taken0, from, self.position as int, equal + 1, value_ends);
                    expr_takes_a_token(tokens, Binding::Any, equal + 1, value_ends, value);
                    assert(then_semicolon(tokens, value_ends, self.position as int));
                    assert(value_then_end(tokens, equal + 1, self.position as int, value));
                    assert(pattern_reads(tokens, after, equal, pattern));
                    destructuring_read(tokens, from, equal, self.position as int, Definition::Destructuring(Destructuring {
                        pure: qualifier == Qualifier::PureVal,
                        pattern,
                        value,
                        span: span_over(tokens, from, self.position as int),
                    }), follow.owes_body);
                }
                if follow.owes_body && self.readings_left == old(self).readings_left {
                    under_takes_a_token(tokens, taken0, true, Binding::Any, equal + 1, value_ends, value);
                    assert(then_semicolon(tokens, value_ends, self.position as int));
                    assert(value_then_end_under(tokens, taken0, equal + 1, self.position as int, value));
                    assert(pattern_reads(tokens, after, equal, pattern));
                    under_destructuring_read(tokens, taken0, from, equal, self.position as int,
                        Definition::Destructuring(Destructuring {
                            pure: qualifier == Qualifier::PureVal,
                            pattern,
                            value,
                            span: span_over(tokens, from, self.position as int),
                        }));
                }
            }
            @*/
            return Ok(Definition::Destructuring(Destructuring {
                pure: qualifier == Qualifier::PureVal,
                pattern,
                value,
                span: self.span_from(start),
            }));
        }
        let name = self.operator_name()?;
        /*@ let ghost signs = self.position as int; @*/
        let signature = self.signature(follow.owes_body, &below)?;
        /*@ let ghost signed = self.position as int; @*/
        let mut body = None;
        if self.accept(TokenKind::Equal) {
            body = Some(self.expression(Binding::Any, follow, below.child())?);
        }
        /*@ let ghost value_ends = self.position as int; @*/
        self.accept(TokenKind::Semicolon);
        /*@
        proof {
            assert(from < tokens.len());
            assert(start == tokens[from].start);
            if !follow.owes_body
                && first_stretch(tokens, taken0, after, self.position as int) {
                if kind_in(tokens, signed) == TokenKind::Equal {
                    first_within(tokens, taken0, after, self.position as int, signed + 1, value_ends);
                    unread_within(tokens, taken0, from, self.position as int, signed + 1, value_ends);
                    assert(then_semicolon(tokens, value_ends, self.position as int));
                    match body {
                        Some(ref value) => expr_takes_a_token(tokens, Binding::Any, signed + 1, value_ends, *value),
                        None => {},
                    }
                }
                if follow.owes_body {
                    unread_within(tokens, taken0, from, self.position as int, signs, signed);
                }
                assert(signature_reads(tokens, signs, signed, signature, follow.owes_body));
                if !operator_word(kind_in(tokens, after)) {
                    qualified_name_well_bracketed(tokens, after, name);
                }
                signature_in_file(tokens, signs, signed, signature, follow.owes_body);
                operator_read(tokens, from, signed, self.position as int, Definition::Operator(OperatorDefinition {
                    qualifier,
                    name,
                    signature,
                    body,
                    span: span_over(tokens, from, self.position as int),
                }), follow.owes_body);
            }
            if follow.owes_body && unread_stretch(tokens, taken0, from, self.position as int)
                && self.readings_left == old(self).readings_left {
                if kind_in(tokens, signed) == TokenKind::Equal {
                    unread_within(tokens, taken0, from, self.position as int, signed + 1, value_ends);
                    assert(then_semicolon(tokens, value_ends, self.position as int));
                    match body {
                        Some(ref value) => expr_takes_a_token(tokens, Binding::Any, signed + 1, value_ends, *value),
                        None => {},
                    }
                }
                unread_within(tokens, taken0, from, self.position as int, signs, signed);
                assert(signature_reads(tokens, signs, signed, signature, true));
                if !operator_word(kind_in(tokens, after)) {
                    qualified_name_well_bracketed(tokens, after, name);
                }
                signature_in_file(tokens, signs, signed, signature, true);
                operator_read(tokens, from, signed, self.position as int, Definition::Operator(OperatorDefinition {
                    qualifier,
                    name,
                    signature,
                    body,
                    span: span_over(tokens, from, self.position as int),
                }), true);
            }
            if follow.owes_body && self.readings_left == old(self).readings_left {
                if kind_in(tokens, signed) == TokenKind::Equal {
                    assert(then_semicolon(tokens, value_ends, self.position as int));
                    match body {
                        Some(ref value) => under_takes_a_token(tokens, taken0, true, Binding::Any, signed + 1, value_ends,
                            *value),
                        None => {},
                    }
                }
                assert(signature_under(tokens, taken0, signs, signed, signature));
                if !operator_word(kind_in(tokens, after)) {
                    qualified_name_well_bracketed(tokens, after, name);
                }
                under_signature_in_file(tokens, taken0, signs, signed, signature);
                under_operator_read(tokens, taken0, from, signed, self.position as int,
                    Definition::Operator(OperatorDefinition {
                        qualifier,
                        name,
                        signature,
                        body,
                        span: span_over(tokens, from, self.position as int),
                    }));
            }
        }
        @*/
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
            final(self).taken@ == old(self).taken@,
            qualifier matches Ok(read) ==> qualifier_reads(old(self).tokens@, old(self).position as int,
                final(self).position as int, read),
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

    fn pattern(&mut self) -> Result<Pattern<'text>, Refusal> /*@ named read @*/
/*@ requires old(self).well(), ensures keeps_on(*old(self), *final(self)), final(self).taken@ == old(self).taken@,
        read matches Ok(pattern) ==> pattern_reads(old(self).tokens@, old(self).position as int, final(self).position as int,
            pattern), @*/ {
        if self.accept(TokenKind::LeftBrace) {
            /*@ proof { same_firsts_keep::<Name<'text>>(); } @*/
            let names = self.items_until(
                TokenKind::RightBrace,
                false,
                |parser: &mut Self| -> Result<Name<'text>, Refusal> /*@ named out @*/
                /*@ requires old(parser).well(), ensures keeps_on(*old(parser), *final(parser)),
                    final(parser).taken@ == old(parser).taken@,
                    out matches Ok(label) ==> pattern_name_items()(old(parser).tokens@, old(parser).position as int,
                        final(parser).position as int, label), @*/
                {
                    parser.plain_name()
                },
                /*@ Ghost(pattern_name_items()), @*/
                /*@ Ghost(same_firsts()), @*/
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
    fn binders_until_close(&mut self, trailing: bool) -> Result<Vec<Binder<'text>>, Refusal> /*@ named read @*/
/*@ requires old(self).well(), ensures keeps_on(*old(self), *final(self)),
        read matches Ok(binders) ==> final(self).position > 0
            && kind_in(old(self).tokens@, final(self).position - 1) == TokenKind::RightParen
            && listed_up_to(binder_items(), old(self).tokens@, old(self).position as int, final(self).position - 1, binders@, trailing),
        keeps_taken(*old(self), *final(self)),
        final(self).taken@ == old(self).taken@, @*/ {
        /*@ proof { same_firsts_keep::<Binder<'text>>(); } @*/
        self.items_until(
            TokenKind::RightParen,
            trailing,
            |parser: &mut Self| -> Result<Binder<'text>, Refusal> /*@ named out @*/
            /*@ requires old(parser).well(), ensures keeps_on(*old(parser), *final(parser)),
                out matches Ok(binder) ==> binder_reads(old(parser).tokens@, old(parser).position as int, final(parser).position as int, binder),
                final(parser).taken@ == old(parser).taken@, @*/
            {
                parser.binder()
            },
            /*@ Ghost(binder_items()), @*/
            /*@ Ghost(same_firsts()), @*/
        )
    }

    fn parameter_shape(&self, open: usize) -> ParameterShape /*@ named shape @*/
/*@ requires self.well(), ensures (open as int) < self.tokens@.len() ==> shape == parameter_shape_at(self.tokens@, open as int),
    @*/ {
        if self.kind_at(after(open)) == TokenKind::RightParen {
            return ParameterShape::Plain;
        }
        let close = self.token_at(open).group.close;
        let mut at = after(open);
        loop
        /*@
            invariant
                self.well(),
                (open as int) < self.tokens@.len() ==> close == self.tokens@[open as int].group.close
                    && parameter_shape_at(self.tokens@, open as int) == shape_from(self.tokens@, at as int, close)
                    && at > open,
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
    fn signature(&mut self, owes_body: bool, below: &Below) -> Result<Signature<'text>, Refusal> /*@ named read @*/
/*@ 
        requires
            old(self).well(),
        ensures
            keeps_on(*old(self), *final(self)),
            final(self).taken@ == old(self).taken@,
            read matches Ok(signature) ==> (owes_body ==> nothing_taken(old(self).taken@, old(self).position as int,
                final(self).position as int)) ==> signature_reads(old(self).tokens@, old(self).position as int,
                final(self).position as int, signature, owes_body),
            owes_body ==> (read matches Ok(signature) ==> signature_under(old(self).tokens@, old(self).taken@,
                old(self).position as int, final(self).position as int, signature)),
        decreases
            below.levels(), 2nat,
     @*/ {
        let open = self.position;
        /*@ let ghost tokens = self.tokens@; @*/
        /*@ let ghost taken0 = self.taken@; @*/
        let mut parameters = Vec::new();
        if self.kind() == TokenKind::LeftParen {
            let shape = self.parameter_shape(open);
            /*@
            proof {
                assert(kind_in(tokens, open as int) == TokenKind::LeftParen);
                assert((open as int) < tokens.len());
                assert(shape == parameter_shape_at(tokens, open as int));
            }
            @*/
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
        /*@ let ghost after_parameters = self.position as int; @*/
        let mut annotation = None;
        if self.accept(TokenKind::Colon) {
            annotation = Some(self.type_expression(TypeBinding::Any, owes_body, below.child())?);
        }
        /*@
        proof {
            if !owes_body || nothing_taken(taken0, open as int, self.position as int) {
                if owes_body {
                    assert(!taken0.dom().contains(open));
                    if kind_in(tokens, after_parameters) == TokenKind::Colon {
                        nothing_taken_within(taken0, open as int, self.position as int, after_parameters + 1,
                            self.position as int);
                    }
                }
                assert(plain_parameters_read(tokens, open as int, after_parameters, parameters@));
                assert(annotation_read(tokens, after_parameters, self.position as int, annotation, owes_body));
                plain_signature_read(tokens, open as int, after_parameters, self.position as int,
                    Signature::Plain { parameters, annotation }, owes_body);
            }
            if owes_body {
                assert(plain_parameters_under(tokens, taken0, open as int, after_parameters, parameters@));
                assert(annotation_under(tokens, taken0, after_parameters, self.position as int, annotation));
                under_plain_signature_read(tokens, taken0, open as int, after_parameters, self.position as int,
                    Signature::Plain { parameters, annotation });
            }
        }
        @*/
        Ok(Signature::Plain { parameters, annotation })
    }

    fn annotated_signature(&mut self, owes_body: bool, below: &Below) -> Result<Signature<'text>, Refusal> /*@ named read @*/
/*@ 
        requires
            old(self).well(),
        ensures
            keeps_on(*old(self), *final(self)),
            final(self).taken@ == old(self).taken@,
            read matches Ok(signature) ==> (owes_body ==> nothing_taken(old(self).taken@, old(self).position as int,
                final(self).position as int)) ==> annotated_signature_reads(old(self).tokens@, old(self).position as int,
                final(self).position as int, signature, owes_body),
            owes_body ==> (read matches Ok(signature) ==> annotated_signature_under(old(self).tokens@, old(self).taken@,
                old(self).position as int, final(self).position as int, signature)),
        decreases
            below.levels(), 1nat,
     @*/ {
        /*@ let ghost tokens = self.tokens@; @*/
        /*@ let ghost open = self.position as int; @*/
        /*@ let ghost taken0 = self.taken@; @*/
        self.require(TokenKind::LeftParen)?;
        /*@ proof { same_firsts_keep::<AnnotatedParameter<'text>>(); } @*/
        let parameters = self.items_until(
            TokenKind::RightParen,
            true,
            |parser: &mut Self| -> Result<AnnotatedParameter<'text>, Refusal> /*@ named out @*/
            /*@ requires old(parser).well(), ensures keeps_on(*old(parser), *final(parser)),
                final(parser).taken@ == old(parser).taken@,
                out matches Ok(parameter) ==> annotated_parameter_items()(old(parser).tokens@, old(parser).position as int,
                    final(parser).position as int, parameter), @*/
            {
                /*@ let ghost at = parser.position as int; @*/
                let binder = parser.binder()?;
                /*@ let ghost colon = parser.position as int; @*/
                parser.require(TokenKind::Colon)?;
                let annotation = parser.type_expression(TypeBinding::Any, false, below.child())?;
                /*@
                proof {
                    annotated_parameter_read(parser.tokens@, at, colon, parser.position as int,
                        AnnotatedParameter { binder, annotation });
                }
                @*/
                Ok(AnnotatedParameter { binder, annotation })
            },
            /*@ Ghost(annotated_parameter_items()), @*/
            /*@ Ghost(same_firsts()), @*/
        )?;
        /*@ let ghost close = self.position - 1; @*/
        self.require(TokenKind::Colon)?;
        let result = self.type_expression(TypeBinding::Any, owes_body, below.child())?;
        /*@
        proof {
            if owes_body && nothing_taken(taken0, open, self.position as int) {
                nothing_taken_within(taken0, open, self.position as int, close + 2, self.position as int);
            }
            assert(kind_in(tokens, close) == TokenKind::RightParen);
            if !owes_body || nothing_taken(taken0, open, self.position as int) {
                annotated_signature_read(tokens, open, close, self.position as int,
                    Signature::Annotated { parameters, result }, owes_body);
            }
            if owes_body {
                under_annotated_signature_read(tokens, taken0, open, close, self.position as int,
                    Signature::Annotated { parameters, result });
            }
        }
        @*/
        Ok(Signature::Annotated { parameters, result })
    }

    // ---- expressions ----

    /// Definitions and then the body they owe, however many: `val a = 1 val b = 2 a + b`. See the top of
    /// this file for what happens at a dead end.
    fn definitions_then_body(&mut self, follow: Follow, depth: DepthLeft) -> Result<ExprKind<'text>, Refusal> /*@ named read @*/
/*@
        requires
            old(self).well(),
        ensures
            keeps_on(*old(self), *final(self)),
            read is Ok ==> keeps_unspent(*old(self), *final(self)),
            read matches Ok(kind) ==> (unread_stretch(old(self).tokens@, old(self).taken@, old(self).position as int,
                final(self).position as int) ==> final(self).readings_left == old(self).readings_left
                ==> let_reads(old(self).tokens@, old(self).position as int, final(self).position as int, kind)
                && final(self).position <= old(self).tokens@.len()),
            read matches Ok(kind) ==> (final(self).readings_left == old(self).readings_left ==> let_under(
                old(self).tokens@, old(self).taken@, follow.owes_body, old(self).position as int,
                final(self).position as int, kind) && final(self).position <= old(self).tokens@.len()),
        decreases
            depth.levels(), 0nat,
    @*/ {
        /*@ hide(no_other_expr); @*/
        /*@ let ghost levels = depth.levels(); @*/
        /*@ let ghost tokens = self.tokens@; @*/
        /*@ let ghost taken0 = self.taken@; @*/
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
                keeps_unspent(*old(self), *self),
                tokens == self.tokens@,
                taken0 == old(self).taken@,
                owing.owes_body,
                self.readings_left == old(self).readings_left ==> (unread_stretch(tokens, taken0, entered_at as int,
                    self.position as int) ==> definitions_listed(tokens, entered_at as int, self.position as int, definitions@)),
                self.readings_left == old(self).readings_left ==> definitions_under(tokens, taken0, entered_at as int,
                    self.position as int, definitions@),
                below.levels() + 1 == levels,
                levels == depth.levels(),
            decreases
                self.readings_left, self.left(),
        @*/
        {
            starts.push(self.start());
            /*@ let ghost at_definition = self.position as int; @*/
            /*@ let ghost listed = definitions@; @*/
            /*@ let ghost taken_here = self.taken@; @*/
            /*@ let ghost left_here = self.readings_left; @*/
            let dead = match self.definition(owing, below.child()) {
                Ok(definition) => {
                    /*@ let ghost the_definition = definition; @*/
                    definitions.push(definition);
                    /*@
                    proof {
                        assert(definitions@.last() == the_definition);
                        if self.readings_left == old(self).readings_left
                            && unread_stretch(tokens, taken0, entered_at as int, self.position as int) {
                            unread_within(tokens, taken0, entered_at as int, self.position as int, entered_at as int,
                                at_definition);
                            unread_within(tokens, taken0, entered_at as int, self.position as int, at_definition,
                                self.position as int);
                            assert(left_here == old(self).readings_left);
                            assert(taken_here == taken0);
                            assert(unread_stretch(tokens, taken_here, at_definition, self.position as int));
                            assert(owing.owes_body);
                            assert(self.readings_left == left_here);
                            assert(definition_reads(tokens, at_definition, self.position as int, the_definition, true));
                            assert(definitions@.drop_last() =~= listed);
                            assert(definitions_listed(tokens, entered_at as int, at_definition, definitions@.drop_last()));
                            definition_starts(tokens, at_definition, self.position as int, definitions@.last(), true);
                            assert(definition_word(kind_in(tokens, at_definition)));
                        }
                        if self.readings_left == old(self).readings_left {
                            assert(left_here == old(self).readings_left);
                            assert(taken_here == taken0);
                            assert(definition_under(tokens, taken0, at_definition, self.position as int, the_definition));
                            assert(definitions@.drop_last() =~= listed);
                            assert(definitions_under(tokens, taken0, entered_at as int, at_definition, definitions@.drop_last()));
                            under_definition_starts(tokens, taken0, at_definition, self.position as int, definitions@.last());
                            assert(definition_word(kind_in(tokens, at_definition)));
                        }
                    }
                    @*/
                    if starts_definition(self.kind()) {
                        continue;
                    }
                    /*@ let ghost mid = self.position as int; @*/
                    match self.expression(Binding::Any, follow, below.child()) {
                        Ok(_) if !follow.owes_body && !follow.ended_by(self.kind()) => {
                            self.unexpected(Wanted::EndOfExpression)
                        }
                        Ok(body) => {
                            if !follow.owes_body && follow.place == Place::Brackets {
                                self.decisions.truncate(since);
                            }
                            /*@
                            proof {
                                if self.readings_left == old(self).readings_left
                                    && unread_stretch(tokens, taken0, entered_at as int, self.position as int) {
                                    unread_within(tokens, taken0, entered_at as int, self.position as int, entered_at as int,
                                        mid);
                                    unread_within(tokens, taken0, entered_at as int, self.position as int, mid,
                                        self.position as int);
                                    expr_takes_a_token(tokens, Binding::Any, mid, self.position as int, body);
                                    assert(definitions_listed(tokens, entered_at as int, mid, definitions@));
                                    assert(!definition_word(kind_in(tokens, mid)));
                                }
                                if self.readings_left == old(self).readings_left {
                                    under_takes_a_token(tokens, taken0, follow.owes_body, Binding::Any, mid,
                                        self.position as int, body);
                                    assert(definitions_under(tokens, taken0, entered_at as int, mid, definitions@));
                                    assert(!definition_word(kind_in(tokens, mid)));
                                }
                            }
                            @*/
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
    fn opens_record(&self, open: usize) -> bool /*@ named opens @*/
/*@ requires self.well(), ensures opens == record_opens(self.tokens@, open as int), @*/ {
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
    fn expression(&mut self, floor: Binding, follow: Follow, depth: DepthLeft) -> Result<Expr<'text>, Refusal> /*@ named read @*/
/*@
        requires
            old(self).well(),
        ensures
            keeps_on(*old(self), *final(self)),
            !follow.owes_body ==> (read matches Ok(one) ==> (plain_stretch(old(self).tokens@, old(self).position as int,
                final(self).position as int) ==> expr_reads(old(self).tokens@, floor, old(self).position as int,
                final(self).position as int, one))),
            !follow.owes_body ==> (read matches Ok(one) ==> (plain_stretch(old(self).tokens@, old(self).position as int,
                final(self).position as int) ==> no_other_expr(old(self).tokens@, floor, old(self).position as int,
                final(self).position as int, one))),
            !follow.owes_body ==> (read matches Ok(one) ==> (decided_stretch(old(self).tokens@, old(self).position as int,
                final(self).position as int) ==> expr_reads(old(self).tokens@, floor, old(self).position as int,
                final(self).position as int, one))),
            !follow.owes_body ==> (read matches Ok(one) ==> (decided_stretch(old(self).tokens@, old(self).position as int,
                final(self).position as int) ==> no_other_expr(old(self).tokens@, floor, old(self).position as int,
                final(self).position as int, one))),
            !follow.owes_body ==> (read matches Ok(one) ==> (match_first_stretch(old(self).tokens@, old(self).taken@,
                old(self).position as int, final(self).position as int) ==> expr_reads(old(self).tokens@, floor,
                old(self).position as int, final(self).position as int, one))),
            !follow.owes_body ==> (read matches Ok(one) ==> (match_first_stretch(old(self).tokens@, old(self).taken@,
                old(self).position as int, final(self).position as int) ==> no_other_expr(old(self).tokens@, floor,
                old(self).position as int, final(self).position as int, one))),
            keeps_taken(*old(self), *final(self)),
            read is Ok ==> keeps_unspent(*old(self), *final(self)),
            !follow.owes_body ==> (read matches Ok(one) ==> (first_stretch(old(self).tokens@, old(self).taken@,
                old(self).position as int, final(self).position as int) ==> expr_reads(old(self).tokens@, floor,
                old(self).position as int, final(self).position as int, one))),
            (read matches Ok(one) ==> (unread_stretch(old(self).tokens@, old(self).taken@,
                old(self).position as int, final(self).position as int)
                ==> final(self).readings_left == old(self).readings_left ==> expr_reads(old(self).tokens@, floor,
                old(self).position as int, final(self).position as int, one))),
            !follow.owes_body ==> (read matches Ok(one) ==> (first_stretch(old(self).tokens@, old(self).taken@,
                old(self).position as int, final(self).position as int) ==> no_other_expr(old(self).tokens@, floor,
                old(self).position as int, final(self).position as int, one))),
            (read matches Ok(one) ==> (unread_stretch(old(self).tokens@, old(self).taken@,
                old(self).position as int, final(self).position as int)
                ==> final(self).readings_left == old(self).readings_left ==> no_other_expr(old(self).tokens@, floor,
                old(self).position as int, final(self).position as int, one))),
            read matches Ok(one) ==> (final(self).readings_left == old(self).readings_left ==> expr_reads_under(
                old(self).tokens@, old(self).taken@, follow.owes_body, floor, old(self).position as int,
                final(self).position as int, one)),
        decreases
            depth.levels(), 0nat,
    @*/ {
        /*@ hide(let_reads); @*/
        /*@ let ghost levels = depth.levels(); @*/
        /*@ let ghost tokens = self.tokens@; @*/
        /*@ let ghost from = self.position as int; @*/
        /*@ let ghost taken0 = self.taken@; @*/
        /*@ proof { plain_is_decided(tokens); decided_is_first(tokens, taken0); match_first_is_first(tokens, taken0); } @*/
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
        /*@
        proof {
            if !follow.owes_body && first_stretch(tokens, taken0, from, self.position as int) {
                primary_spanned(tokens, floor, from, self.position as int, left);
            }
            if unread_stretch(tokens, taken0, from, self.position as int) && self.readings_left == old(self).readings_left {
                primary_spanned(tokens, floor, from, self.position as int, left);
            }
            if self.readings_left == old(self).readings_left {
                under_primary_spanned(tokens, taken0, follow.owes_body, floor, from, self.position as int, left);
            }
        }
        @*/
        let mut spine = below;
        loop
        /*@
            invariant
                keeps_on(*old(self), *self),
                spine.levels() < levels,
                levels == depth.levels(),
                tokens == self.tokens@,
                from == old(self).position as int,
                from < tokens.len() ==> start == tokens[from].start,
                taken0 == old(self).taken@,
                once_stretch(tokens, from, self.position as int) ==> self.taken@ == taken0,
                self.readings_left == old(self).readings_left ==> self.taken@ == old(self).taken@,
                !follow.owes_body ==> (first_stretch(tokens, taken0, from, self.position as int)
                    ==> expr_chain_reads(tokens, floor, from, self.position as int, left)),
                unread_stretch(tokens, taken0, from, self.position as int)
                    ==> self.readings_left == old(self).readings_left
                    ==> expr_chain_reads(tokens, floor, from, self.position as int, left),
                self.readings_left == old(self).readings_left
                    ==> expr_chain_under(tokens, taken0, follow.owes_body, floor, from, self.position as int, left),
            ensures
                keeps_on(*old(self), *self),
                tokens == self.tokens@,
                once_stretch(tokens, from, self.position as int) ==> self.taken@ == taken0,
                self.readings_left == old(self).readings_left ==> self.taken@ == old(self).taken@,
                !follow.owes_body ==> (first_stretch(tokens, taken0, from, self.position as int)
                    ==> expr_chain_reads(tokens, floor, from, self.position as int, left)),
                !follow.owes_body ==> !expr_goes_on_at(tokens, floor, self.position as int),
                follow.owes_body ==> (unread_stretch(tokens, taken0, from, self.position as int) ==> self.taken@ == taken0
                    ==> !expr_goes_on_at(tokens, floor, self.position as int)),
                unread_stretch(tokens, taken0, from, self.position as int)
                    ==> self.readings_left == old(self).readings_left
                    ==> expr_chain_reads(tokens, floor, from, self.position as int, left),
                self.readings_left == old(self).readings_left
                    ==> expr_chain_under(tokens, taken0, follow.owes_body, floor, from, self.position as int, left),
                self.readings_left == old(self).readings_left
                    ==> !expr_goes_on_under(tokens, taken0, follow.owes_body, floor, self.position as int),
            decreases
                spine.levels(),
        @*/
        {
            /*@ let ghost link = self.position as int; @*/
            /*@ let ghost before = left; @*/
            let at = self.position;
            let here = self.kind();
            /*@ proof { assert(kind_in(tokens, link) == here); } @*/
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
                    /*@
                    proof {
                        if once_stretch(tokens, from, self.position as int) {
                            once_within(tokens, from, self.position as int, from, link);
                            once_within(tokens, from, self.position as int, open + 1, self.position as int);
                        }
                        if !follow.owes_body && first_stretch(tokens, taken0, from, self.position as int) {
                            first_within(tokens, taken0, from, self.position as int, from, link);
                            if arguments@.len() > 0 {
                                first_within(tokens, taken0, from, self.position as int, open + 1, self.position as int);
                                first_within(tokens, taken0, from, self.position as int, open + 1, self.position - 1);
                                expr_firsts_read(taken0);
                                exprs_listed_from_first(first_reads(expr_firsts(), taken0), tokens, taken0, open as int,
                                    self.position - 1, arguments@, false);
                            }
                            method_linked(tokens, floor, from, link, self.position as int, before, name,
                                ExprKind::MethodCall { receiver: Box::new(left), operator: name, arguments });
                        }
                        if unread_stretch(tokens, taken0, from, self.position as int) && self.readings_left == old(self).readings_left {
                            unread_within(tokens, taken0, from, self.position as int, from, link);
                            if arguments@.len() > 0 {
                                unread_within(tokens, taken0, from, self.position as int, open + 1, self.position as int);
                                unread_within(tokens, taken0, from, self.position as int, open + 1, self.position - 1);
                                expr_firsts_read_unspent(taken0);
                                exprs_listed_from_open(first_reads_unspent(expr_firsts(), taken0), tokens, taken0, open as int,
                                    self.position - 1, arguments@, false);
                            }
                            method_linked(tokens, floor, from, link, self.position as int, before, name,
                                ExprKind::MethodCall { receiver: Box::new(left), operator: name, arguments });
                        }
                        if self.readings_left == old(self).readings_left {
                            if arguments@.len() > 0 {
                                expr_firsts_read_unspent(taken0);
                                exprs_listed_from_under(first_reads_unspent(expr_firsts(), taken0), tokens, taken0,
                                    open as int, self.position - 1, arguments@, false);
                            }
                            under_method_linked(tokens, taken0, follow.owes_body, floor, from, link, self.position as int,
                                before, name, ExprKind::MethodCall { receiver: Box::new(left), operator: name, arguments });
                        }
                    }
                    @*/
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
                    /*@
                    proof {
                        if once_stretch(tokens, from, self.position as int) {
                            once_within(tokens, from, self.position as int, from, link);
                        }
                        if !follow.owes_body && first_stretch(tokens, taken0, from, self.position as int) {
                            first_within(tokens, taken0, from, self.position as int, from, link);
                            if item is Some {
                                field_linked(tokens, floor, from, link, before, name,
                                    ExprKind::TupleItem { tuple: Box::new(left), item: item->Some_0 });
                            } else {
                                field_linked(tokens, floor, from, link, before, name,
                                    ExprKind::Field { record: Box::new(left), field: name });
                            }
                        }
                        if unread_stretch(tokens, taken0, from, self.position as int) && self.readings_left == old(self).readings_left {
                            unread_within(tokens, taken0, from, self.position as int, from, link);
                            if item is Some {
                                field_linked(tokens, floor, from, link, before, name,
                                    ExprKind::TupleItem { tuple: Box::new(left), item: item->Some_0 });
                            } else {
                                field_linked(tokens, floor, from, link, before, name,
                                    ExprKind::Field { record: Box::new(left), field: name });
                            }
                        }
                        if self.readings_left == old(self).readings_left {
                            if item is Some {
                                under_field_linked(tokens, taken0, follow.owes_body, floor, from, link, before, name,
                                    ExprKind::TupleItem { tuple: Box::new(left), item: item->Some_0 });
                            } else {
                                under_field_linked(tokens, taken0, follow.owes_body, floor, from, link, before, name,
                                    ExprKind::Field { record: Box::new(left), field: name });
                            }
                        }
                    }
                    @*/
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
                /*@
                proof {
                    if once_stretch(tokens, from, self.position as int) {
                        once_within(tokens, from, self.position as int, from, link);
                        once_within(tokens, from, self.position as int, link + 1, self.position - 1);
                    }
                    if !follow.owes_body && first_stretch(tokens, taken0, from, self.position as int) {
                        first_within(tokens, taken0, from, self.position as int, from, link);
                        first_within(tokens, taken0, from, self.position as int, link + 1, self.position - 1);
                        assert(indexes_at(tokens, link));
                        index_linked(tokens, floor, from, link, self.position as int, before, index,
                            ExprKind::Index { list: Box::new(left), index: Box::new(index) });
                    }
                    if unread_stretch(tokens, taken0, from, self.position as int) && self.readings_left == old(self).readings_left {
                        unread_within(tokens, taken0, from, self.position as int, from, link);
                        unread_within(tokens, taken0, from, self.position as int, link + 1, self.position - 1);
                        assert(indexes_at(tokens, link));
                        index_linked(tokens, floor, from, link, self.position as int, before, index,
                            ExprKind::Index { list: Box::new(left), index: Box::new(index) });
                    }
                    if self.readings_left == old(self).readings_left {
                        assert(indexes_at(tokens, link));
                        under_index_linked(tokens, taken0, follow.owes_body, floor, from, link, self.position as int,
                            before, index, ExprKind::Index { list: Box::new(left), index: Box::new(index) });
                    }
                }
                @*/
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
                /*@
                proof {
                    if once_stretch(tokens, from, self.position as int) {
                        once_within(tokens, from, self.position as int, from, link);
                        once_within(tokens, from, self.position as int, link + 1, self.position as int);
                    }
                    if !follow.owes_body && first_stretch(tokens, taken0, from, self.position as int) {
                        first_within(tokens, taken0, from, self.position as int, from, link);
                        first_within(tokens, taken0, from, self.position as int, link + 1, self.position as int);
                        binary_linked(tokens, floor, from, link, self.position as int, before, right,
                            ExprKind::Binary { operator: BinaryOperator::Equal, left: Box::new(left), right: Box::new(right) });
                    }
                    if unread_stretch(tokens, taken0, from, self.position as int) && self.readings_left == old(self).readings_left {
                        unread_within(tokens, taken0, from, self.position as int, from, link);
                        unread_within(tokens, taken0, from, self.position as int, link + 1, self.position as int);
                        binary_linked(tokens, floor, from, link, self.position as int, before, right,
                            ExprKind::Binary { operator: BinaryOperator::Equal, left: Box::new(left), right: Box::new(right) });
                    }
                    if self.readings_left == old(self).readings_left {
                        under_binary_linked(tokens, taken0, follow.owes_body, floor, from, link, self.position as int,
                            before, right, ExprKind::Binary {
                                operator: BinaryOperator::Equal, left: Box::new(left), right: Box::new(right) });
                    }
                }
                @*/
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
                /*@
                proof {
                    if once_stretch(tokens, from, self.position as int) {
                        once_within(tokens, from, self.position as int, from, link);
                        once_within(tokens, from, self.position as int, link + 1, self.position as int);
                    }
                    if !follow.owes_body && first_stretch(tokens, taken0, from, self.position as int) {
                        first_within(tokens, taken0, from, self.position as int, from, link);
                        first_within(tokens, taken0, from, self.position as int, link + 1, self.position as int);
                        binary_linked(tokens, floor, from, link, self.position as int, before, right,
                            ExprKind::Binary { operator, left: Box::new(left), right: Box::new(right) });
                    }
                    if unread_stretch(tokens, taken0, from, self.position as int) && self.readings_left == old(self).readings_left {
                        unread_within(tokens, taken0, from, self.position as int, from, link);
                        unread_within(tokens, taken0, from, self.position as int, link + 1, self.position as int);
                        binary_linked(tokens, floor, from, link, self.position as int, before, right,
                            ExprKind::Binary { operator, left: Box::new(left), right: Box::new(right) });
                    }
                    if self.readings_left == old(self).readings_left {
                        under_binary_linked(tokens, taken0, follow.owes_body, floor, from, link, self.position as int,
                            before, right, ExprKind::Binary { operator, left: Box::new(left), right: Box::new(right) });
                    }
                }
                @*/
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
            /*@
            proof {
                if !follow.owes_body && first_stretch(tokens, taken0, from, self.position as int) {
                    chain_spanned(tokens, floor, from, self.position as int, left);
                }
                if unread_stretch(tokens, taken0, from, self.position as int) && self.readings_left == old(self).readings_left {
                    chain_spanned(tokens, floor, from, self.position as int, left);
                }
                if self.readings_left == old(self).readings_left {
                    under_chain_spanned(tokens, taken0, follow.owes_body, floor, from, self.position as int, left);
                }
            }
            @*/
            spine = match spine.child().deeper() {
                Ok(below) => below,
                Err(reached) => return Err(self.too_deep(reached)),
            };
        }
        /*@
        proof {
            decided_is_first(tokens, taken0);
            match_first_is_first(tokens, taken0);
            if !follow.owes_body && first_stretch(tokens, taken0, from, self.position as int) {
                assert(expr_reads(tokens, floor, from, self.position as int, left));
                expr_one_way(tokens, floor, from, self.position as int, left);
            }
            if unread_stretch(tokens, taken0, from, self.position as int) && self.readings_left == old(self).readings_left {
                assert(expr_reads(tokens, floor, from, self.position as int, left));
                expr_one_way(tokens, floor, from, self.position as int, left);
            }
        }
        @*/
        Ok(left)
    }

    /// A method call's arguments, up to the parenthesis that closes them, which is taken too.
    fn method_arguments(&mut self, depth: DepthLeft) -> Result<Vec<Expr<'text>>, Refusal> /*@ named read @*/
/*@
        requires
            old(self).well(),
        ensures
            keeps_on(*old(self), *final(self)),
            read matches Ok(items) ==> final(self).position > 0
                && kind_in(old(self).tokens@, final(self).position - 1) == TokenKind::RightParen
                && listed_up_to(expr_items(), old(self).tokens@, old(self).position as int, final(self).position - 1, items@, false),
            keeps_taken(*old(self), *final(self)),
            read is Ok ==> keeps_unspent(*old(self), *final(self)),
            read matches Ok(items) ==> (once_stretch(old(self).tokens@, old(self).position as int, final(self).position as int)
                ==> listed_up_to(first_reads(expr_firsts(), old(self).taken@), old(self).tokens@, old(self).position as int,
                    final(self).position - 1, items@, false)),
            read matches Ok(items) ==> (final(self).readings_left == old(self).readings_left
                ==> listed_up_to(first_reads_unspent(expr_firsts(), old(self).taken@), old(self).tokens@,
                    old(self).position as int, final(self).position - 1, items@, false)),
        decreases
            depth.levels(), 0nat,
    @*/ {
        let below = match depth.deeper() {
            Ok(below) => below,
            Err(reached) => return Err(self.too_deep(reached)),
        };
        /*@ proof { expr_firsts_keep(); expr_firsts_read(self.taken@); } @*/
        self.items_until(
            TokenKind::RightParen,
            false,
            |parser: &mut Self| -> Result<Expr<'text>, Refusal> /*@ named out @*/
            /*@ requires old(parser).well(), ensures keeps_on(*old(parser), *final(parser)),
                out matches Ok(one) ==> expr_item(old(parser).tokens@, old(parser).position as int, final(parser).position as int, one),
            keeps_taken(*old(parser), *final(parser)),
            out is Ok ==> keeps_unspent(*old(parser), *final(parser)),
            out matches Ok(one) ==> expr_first_item(old(parser).tokens@, old(parser).taken@, old(parser).position as int,
                final(parser).position as int, one),
            out matches Ok(one) ==> (final(parser).readings_left == old(parser).readings_left ==> expr_open_item(
                old(parser).tokens@, old(parser).taken@, old(parser).position as int, final(parser).position as int, one)), @*/
            {
                parser.expression(Binding::Any, Follow::BRACKETS, below.child())
            },
            /*@ Ghost(expr_items()), @*/
            /*@ Ghost(expr_firsts()), @*/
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
    fn lambda_body(&mut self, follow: Follow, depth: DepthLeft) -> Result<Box<Expr<'text>>, Refusal> /*@ named read @*/
/*@
        requires
            old(self).well(),
        ensures
            keeps_on(*old(self), *final(self)),
            read is Ok ==> kind_in(old(self).tokens@, old(self).position as int) == TokenKind::FatArrow
                && final(self).position > old(self).position,
            !follow.owes_body ==> (read matches Ok(body) ==> (decided_stretch(old(self).tokens@, old(self).position as int,
                final(self).position as int) ==> expr_reads(old(self).tokens@, Binding::Any, old(self).position + 1,
                final(self).position as int, *body))),
            keeps_taken(*old(self), *final(self)),
            read is Ok ==> keeps_unspent(*old(self), *final(self)),
            !follow.owes_body ==> (read matches Ok(body) ==> (first_stretch(old(self).tokens@, old(self).taken@,
                old(self).position as int, final(self).position as int) ==> expr_reads(old(self).tokens@, Binding::Any,
                old(self).position + 1, final(self).position as int, *body))),
            (read matches Ok(body) ==> (unread_stretch(old(self).tokens@, old(self).taken@,
                old(self).position as int, final(self).position as int)
                ==> final(self).readings_left == old(self).readings_left ==> expr_reads(old(self).tokens@, Binding::Any,
                old(self).position + 1, final(self).position as int, *body))),
            read matches Ok(body) ==> (final(self).readings_left == old(self).readings_left ==> expr_reads_under(
                old(self).tokens@, old(self).taken@, follow.owes_body, Binding::Any, old(self).position + 1,
                final(self).position as int, *body)),
        decreases
            depth.levels(), 0nat,
    @*/ {
        /*@ hide(no_other_expr); @*/
        /*@ let ghost tokens = self.tokens@; @*/
        /*@ let ghost from = self.position as int; @*/
        /*@ let ghost taken0 = self.taken@; @*/
        let below = match depth.deeper() {
            Ok(below) => below,
            Err(reached) => return Err(self.too_deep(reached)),
        };
        self.require(TokenKind::FatArrow)?;
        /*@ proof { decided_from(tokens, from, from + 1); first_from(tokens, taken0, from, from + 1); unread_from(tokens, taken0, from, from + 1); once_from(tokens, from, from + 1); } @*/
        Ok(Box::new(self.expression(Binding::Any, follow, below.child())?))
    }

    /// The expression that starts here, before any operator goes on from it. Each form that holds more expressions
    /// is read by a function of its own, so that reading one nested in another holds on the stack only the frames of
    /// the forms it is in: one function holding every form's locals made a level of `f(f(...))` cost more stack than
    /// `RECURSION` is sized for.
    fn primary(&mut self, follow: Follow, depth: DepthLeft) -> Result<ExprKind<'text>, Refusal> /*@ named read @*/
/*@
        requires
            old(self).well(),
        ensures
            keeps_on(*old(self), *final(self)),
            !follow.owes_body ==> (read matches Ok(kind) ==> (plain_stretch(old(self).tokens@, old(self).position as int,
                final(self).position as int) ==> primary_expr_kind_reads(old(self).tokens@, old(self).position as int,
                final(self).position as int, kind) && final(self).position <= old(self).tokens@.len())),
            !follow.owes_body ==> (read matches Ok(kind) ==> (decided_stretch(old(self).tokens@, old(self).position as int,
                final(self).position as int) ==> primary_expr_kind_reads(old(self).tokens@, old(self).position as int,
                final(self).position as int, kind) && final(self).position <= old(self).tokens@.len())),
            !follow.owes_body ==> (read matches Ok(kind) ==> (match_first_stretch(old(self).tokens@, old(self).taken@,
                old(self).position as int, final(self).position as int) ==> primary_expr_kind_reads(old(self).tokens@,
                old(self).position as int, final(self).position as int, kind) && final(self).position <= old(self).tokens@.len())),
            keeps_taken(*old(self), *final(self)),
            read is Ok ==> keeps_unspent(*old(self), *final(self)),
            !follow.owes_body ==> (read matches Ok(kind) ==> (first_stretch(old(self).tokens@, old(self).taken@,
                old(self).position as int, final(self).position as int) ==> primary_expr_kind_reads(old(self).tokens@,
                old(self).position as int, final(self).position as int, kind) && final(self).position <= old(self).tokens@.len())),
            (read matches Ok(kind) ==> (unread_stretch(old(self).tokens@, old(self).taken@,
                old(self).position as int, final(self).position as int)
                ==> final(self).readings_left == old(self).readings_left ==> primary_expr_kind_reads(old(self).tokens@,
                old(self).position as int, final(self).position as int, kind) && final(self).position <= old(self).tokens@.len())),
            read matches Ok(kind) ==> (final(self).readings_left == old(self).readings_left ==> primary_kind_under(
                old(self).tokens@, old(self).taken@, follow.owes_body, old(self).position as int,
                final(self).position as int, kind) && final(self).position <= old(self).tokens@.len()),
        decreases
            depth.levels(), 0nat,
    @*/ {
        /*@ hide(no_other_expr); @*/
        /*@ hide(primary_expr_kind_reads); @*/
        /*@ hide(primary_kind_under); @*/
        /*@ let ghost tokens = self.tokens@; @*/
        /*@ let ghost from = self.position as int; @*/
        /*@ let ghost taken0 = self.taken@; @*/
        /*@ proof { plain_is_decided(tokens); decided_is_first(tokens, taken0); match_first_is_first(tokens, taken0); } @*/
        let below = match depth.deeper() {
            Ok(below) => below,
            Err(reached) => return Err(self.too_deep(reached)),
        };
        let token = self.token();
        let here = token.kind;
        let next = self.next_kind();
        /*@ proof { assert(here == kind_in(tokens, from)); assert(next == kind_in(tokens, from + 1)); } @*/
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
            /*@
            proof {
                if !follow.owes_body {
                    assert(call_first == match_calls_at(tokens, from));
                }
                if follow.owes_body && match_reads_alike_at(tokens, from) {
                    assert(call_first == match_calls_at(tokens, from));
                }
                assert(call_first == match_call_first(tokens, follow.owes_body, from));
            }
            @*/
            let readings_before: usize = if call_first { 1 } else { 0 };
            let taken = self.reading(self.position, readings_before.saturating_add(1));
            reads_match = taken == readings_before;
            may_call = call_first && taken == 0;
            /*@ proof { first_at_match(tokens, taken0, self.position); } @*/
            /*@
            proof {
                assert(reads_match == reads_match_under(tokens, taken0, follow.owes_body, from));
                assert(may_call == may_call_under(tokens, taken0, follow.owes_body, from));
            }
            @*/
        }
        if here == TokenKind::Integer {
            /*@ proof { primary_literal(tokens, taken0, follow.owes_body, from); } @*/
            self.advance();
            Ok(ExprKind::Integer(self.integer(token)))
        } else if here == TokenKind::Boolean {
            /*@ proof { primary_literal(tokens, taken0, follow.owes_body, from); } @*/
            self.advance();
            Ok(ExprKind::Boolean(self.text_of(token) == "true"))
        } else if here == TokenKind::Text {
            /*@ proof { primary_literal(tokens, taken0, follow.owes_body, from); } @*/
            self.advance();
            Ok(ExprKind::Text(self.string_literal(token)))
        } else if here == TokenKind::Minus {
            /*@ proof { primary_negate(tokens, taken0, follow.owes_body, from); } @*/
            self.advance();
            let operand = self.expression(Binding::Negation, follow, below.child())?;
            /*@
            proof {
                if once_stretch(tokens, from, self.position as int) {
                    once_within(tokens, from, self.position as int, from + 1, self.position as int);
                }
                if !follow.owes_body && first_stretch(tokens, taken0, from, self.position as int) {
                    first_within(tokens, taken0, from, self.position as int, from + 1, self.position as int);
                    expr_takes_a_token(tokens, Binding::Negation, from + 1, self.position as int, operand);
                }
                if unread_stretch(tokens, taken0, from, self.position as int) && self.readings_left == old(self).readings_left {
                    unread_within(tokens, taken0, from, self.position as int, from + 1, self.position as int);
                    expr_takes_a_token(tokens, Binding::Negation, from + 1, self.position as int, operand);
                }
                if self.readings_left == old(self).readings_left {
                    under_takes_a_token(tokens, taken0, follow.owes_body, Binding::Negation, from + 1, self.position as int,
                        operand);
                }
            }
            @*/
            Ok(ExprKind::Negate(Box::new(operand)))
        } else if matches!(here, TokenKind::All | TokenKind::Any) {
            /*@ proof { not_plain_past(tokens, from, from); first_from(tokens, taken0, from, from + 2); unread_from(tokens, taken0, from, from + 2); once_from(tokens, from, from + 2); } @*/
            self.advance();
            self.require(TokenKind::LeftBrace)?;
            /*@ proof { primary_block(tokens, taken0, follow.owes_body, from); } @*/
            self.block(here, below)
        } else if matches!(here, TokenKind::And | TokenKind::Or)
            && next == TokenKind::LeftBrace
            && self.goes_on(after(self.position), follow.owes_body)
        {
            /*@ proof { not_plain_past(tokens, from, from + 1); first_from(tokens, taken0, from, from + 2); unread_from(tokens, taken0, from, from + 2); once_from(tokens, from, from + 2); } @*/
            /*@ proof { primary_block(tokens, taken0, follow.owes_body, from); } @*/
            self.advance();
            self.advance();
            self.block(here, below)
        } else if here == TokenKind::If {
            /*@ proof { not_plain_past(tokens, from, from); primary_if(tokens, taken0, follow.owes_body, from); } @*/
            self.if_chain(follow, below)
        } else if reads_match {
            /*@ proof { not_plain_past(tokens, from, from); not_decided_past(tokens, from, from); first_from(tokens, taken0, from, from + 1); unread_from(tokens, taken0, from, from + 1); } @*/
            /*@ proof { primary_match(tokens, taken0, follow.owes_body, from); } @*/
            self.match_expression(below)
        } else if here == TokenKind::LeftParen {
            /*@ proof { primary_paren(tokens, taken0, follow.owes_body, from); } @*/
            self.parenthesized(follow, below)
        } else if here == TokenKind::LeftBrace {
            /*@ proof { not_plain_past(tokens, from, from); primary_braced(tokens, taken0, follow.owes_body, from); } @*/
            self.braced(below)
        } else if here == TokenKind::LeftBracket {
            /*@ proof { primary_list(tokens, taken0, follow.owes_body, from); } @*/
            self.list(below)
        } else if here == TokenKind::Hole && next == TokenKind::FatArrow {
            /*@ proof { primary_hole(tokens, taken0, follow.owes_body, from); } @*/
            let parameter = self.binder()?;
            /*@ let ghost arrow = self.position as int; @*/
            let body = self.lambda_body(follow, below.child())?;
            /*@
            proof {
                not_plain_past(tokens, from, arrow);
                let end = self.position as int;
                if once_stretch(tokens, from, end) {
                    once_within(tokens, from, end, arrow, end);
                }
                if !follow.owes_body && first_stretch(tokens, taken0, from, end) {
                    first_within(tokens, taken0, from, end, arrow, end);
                    expr_takes_a_token(tokens, Binding::Any, arrow + 1, end, *body);
                    assert(arrow == from + 1);
                }
                if unread_stretch(tokens, taken0, from, end) && self.readings_left == old(self).readings_left {
                    unread_within(tokens, taken0, from, end, arrow, end);
                    expr_takes_a_token(tokens, Binding::Any, arrow + 1, end, *body);
                    assert(arrow == from + 1);
                }
                if self.readings_left == old(self).readings_left {
                    under_takes_a_token(tokens, taken0, follow.owes_body, Binding::Any, arrow + 1, end, *body);
                    assert(arrow == from + 1);
                }
            }
            @*/
            Ok(ExprKind::Lambda {
                parameters: vec![parameter],
                body,
            })
        } else if starts_definition(here) {
            /*@ proof { not_plain_past(tokens, from, from); not_decided_past(tokens, from, from); not_once_past(tokens, taken0, from, from); } @*/
            /*@ proof { primary_let(tokens, taken0, follow.owes_body, from); } @*/
            self.definitions_then_body(follow, below.child())
        } else if is_name(here) || is_reserved(here) {
            /*@ proof { if here == TokenKind::Match { not_plain_past(tokens, from, from); not_decided_past(tokens, from, from); } first_from(tokens, taken0, from, from + 1); unread_from(tokens, taken0, from, from + 1); } @*/
            /*@ proof { primary_name(tokens, taken0, follow.owes_body, from); } @*/
            self.named(follow, below, may_call)
        } else {
            Err(self.unexpected(Wanted::Expression))
        }
    }

    /// The items of `all`, `any`, `and` or `or` after its `{`, up to the `}` that closes them, which is taken too.
    fn block(&mut self, word: TokenKind, below: Below) -> Result<ExprKind<'text>, Refusal> /*@ named read @*/
/*@
        requires
            old(self).well(),
        ensures
            keeps_on(*old(self), *final(self)),
            read matches Ok(kind) ==> (decided_stretch(old(self).tokens@, old(self).position as int, final(self).position as int)
                ==> (block_word(word) ==> block_after_brace(old(self).tokens@, word, old(self).position - 1,
                    final(self).position as int, kind) && final(self).position <= old(self).tokens@.len())),
            keeps_taken(*old(self), *final(self)),
            read is Ok ==> keeps_unspent(*old(self), *final(self)),
            read matches Ok(kind) ==> (first_stretch(old(self).tokens@, old(self).taken@, old(self).position as int,
                final(self).position as int) ==> (block_word(word) ==> block_after_brace(old(self).tokens@, word,
                old(self).position - 1, final(self).position as int, kind) && final(self).position <= old(self).tokens@.len())),
            read matches Ok(kind) ==> (unread_stretch(old(self).tokens@, old(self).taken@, old(self).position as int,
                final(self).position as int)
                ==> final(self).readings_left == old(self).readings_left ==> (block_word(word) ==> block_after_brace(old(self).tokens@, word,
                old(self).position - 1, final(self).position as int, kind) && final(self).position <= old(self).tokens@.len())),
            read matches Ok(kind) ==> (final(self).readings_left == old(self).readings_left ==> (block_word(word)
                ==> block_after_brace_under(old(self).tokens@, old(self).taken@, word, old(self).position - 1,
                final(self).position as int, kind) && final(self).position <= old(self).tokens@.len())),
        decreases
            below.levels(), 1nat,
    @*/ {
        /*@ hide(no_other_expr); @*/
        /*@ let ghost tokens = self.tokens@; @*/
        /*@ let ghost from = self.position as int; @*/
        /*@ let ghost taken0 = self.taken@; @*/
        let any_expression = |parser: &mut Self| -> Result<Expr<'text>, Refusal> /*@ named out @*/
        /*@ requires old(parser).well(), ensures keeps_on(*old(parser), *final(parser)),
            out matches Ok(one) ==> expr_item(old(parser).tokens@, old(parser).position as int, final(parser).position as int, one),
            keeps_taken(*old(parser), *final(parser)),
            out is Ok ==> keeps_unspent(*old(parser), *final(parser)),
            out matches Ok(one) ==> expr_first_item(old(parser).tokens@, old(parser).taken@, old(parser).position as int,
                final(parser).position as int, one),
            out matches Ok(one) ==> (final(parser).readings_left == old(parser).readings_left ==> expr_open_item(
                old(parser).tokens@, old(parser).taken@, old(parser).position as int, final(parser).position as int, one)), @*/
        {
            parser.expression(Binding::Any, Follow::BRACKETS, below.child())
        };
        /*@ proof { expr_firsts_keep(); } @*/
        let items = self.items_until(
            TokenKind::RightBrace,
            true,
            any_expression,
            /*@ Ghost(expr_items()), @*/
            /*@ Ghost(expr_firsts()), @*/
        )?;
        /*@
        proof {
            if decided_stretch(tokens, from, self.position as int) {
                decided_within(tokens, from, self.position as int, from, self.position - 1);
                exprs_listed_from_decided(expr_items(), tokens, from - 1, self.position - 1, items@, true);
            }
            if first_stretch(tokens, taken0, from, self.position as int) {
                first_within(tokens, taken0, from, self.position as int, from, self.position - 1);
                expr_firsts_read(taken0);
                exprs_listed_from_first(first_reads(expr_firsts(), taken0), tokens, taken0, from - 1, self.position - 1,
                    items@, true);
            }
            if unread_stretch(tokens, taken0, from, self.position as int) && self.readings_left == old(self).readings_left {
                unread_within(tokens, taken0, from, self.position as int, from, self.position - 1);
                expr_firsts_read_unspent(taken0);
                exprs_listed_from_open(first_reads_unspent(expr_firsts(), taken0), tokens, taken0, from - 1, self.position - 1,
                    items@, true);
            }
            if self.readings_left == old(self).readings_left {
                expr_firsts_read_unspent(taken0);
                exprs_listed_from_under(first_reads_unspent(expr_firsts(), taken0), tokens, taken0, from - 1,
                    self.position - 1, items@, true);
            }
        }
        @*/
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
    fn if_chain(&mut self, follow: Follow, below: Below) -> Result<ExprKind<'text>, Refusal> /*@ named read @*/
/*@
        requires
            old(self).well(),
        ensures
            keeps_on(*old(self), *final(self)),
            !follow.owes_body ==> (read matches Ok(kind) ==> (decided_stretch(old(self).tokens@, old(self).position as int,
                final(self).position as int) ==> if_reads(old(self).tokens@, old(self).position as int,
                final(self).position as int, kind) && final(self).position <= old(self).tokens@.len())),
            keeps_taken(*old(self), *final(self)),
            read is Ok ==> keeps_unspent(*old(self), *final(self)),
            !follow.owes_body ==> (read matches Ok(kind) ==> (first_stretch(old(self).tokens@, old(self).taken@,
                old(self).position as int, final(self).position as int) ==> if_reads(old(self).tokens@,
                old(self).position as int, final(self).position as int, kind) && final(self).position <= old(self).tokens@.len())),
            (read matches Ok(kind) ==> (unread_stretch(old(self).tokens@, old(self).taken@,
                old(self).position as int, final(self).position as int)
                ==> final(self).readings_left == old(self).readings_left ==> if_reads(old(self).tokens@,
                old(self).position as int, final(self).position as int, kind) && final(self).position <= old(self).tokens@.len())),
            read matches Ok(kind) ==> (final(self).readings_left == old(self).readings_left ==> if_under(old(self).tokens@,
                old(self).taken@, follow.owes_body, old(self).position as int, final(self).position as int, kind)
                && final(self).position <= old(self).tokens@.len()),
        decreases
            below.levels(), 1nat,
    @*/ {
        /*@ hide(no_other_expr); @*/
        /*@ hide(let_reads); @*/
        /*@ let ghost levels = below.levels(); @*/
        /*@ let ghost tokens = self.tokens@; @*/
        /*@ let ghost from = self.position as int; @*/
        /*@ let ghost taken0 = self.taken@; @*/
        /*@ proof { decided_is_first(tokens, taken0); } @*/
        let mut branches = Vec::new();
        loop
        /*@
            invariant
                keeps_on(*old(self), *self),
                levels == below.levels(),
                tokens == self.tokens@,
                from == old(self).position as int,
                branches@.len() == 0 ==> self.position as int == from,
                taken0 == old(self).taken@,
                once_stretch(tokens, from, self.position - 1) ==> self.taken@ == taken0,
                self.readings_left == old(self).readings_left ==> self.taken@ == old(self).taken@,
                branches@.len() > 0 ==> from < self.position && (first_stretch(tokens, taken0, from, self.position - 1)
                    ==> if_branches_between(tokens, from, self.position as int, branches@)),
                branches@.len() > 0 ==> (unread_stretch(tokens, taken0, from, self.position - 1)
                    ==> self.readings_left == old(self).readings_left
                    ==> if_branches_between(tokens, from, self.position as int, branches@)),
                branches@.len() > 0 ==> (self.readings_left == old(self).readings_left
                    ==> if_branches_under(tokens, taken0, from, self.position as int, branches@)),
            ensures
                keeps_on(*old(self), *self),
                tokens == self.tokens@,
                from < self.position,
                branches@.len() > 0,
                once_stretch(tokens, from, self.position - 1) ==> self.taken@ == taken0,
                self.readings_left == old(self).readings_left ==> self.taken@ == old(self).taken@,
                first_stretch(tokens, taken0, from, self.position - 1)
                    ==> if_branches_between(tokens, from, self.position as int, branches@),
                unread_stretch(tokens, taken0, from, self.position - 1)
                    ==> self.readings_left == old(self).readings_left
                    ==> if_branches_between(tokens, from, self.position as int, branches@),
                self.readings_left == old(self).readings_left
                    ==> if_branches_under(tokens, taken0, from, self.position as int, branches@),
                kind_in(tokens, self.position as int) != TokenKind::If,
            decreases
                self.left(),
        @*/
        {
            /*@ let ghost at = self.position as int; @*/
            /*@ let ghost before = branches@; @*/
            self.require(TokenKind::If)?;
            self.require(TokenKind::LeftParen)?;
            let condition = self.expression(Binding::Any, Follow::BRACKETS, below.child())?;
            /*@ let ghost close = self.position as int; @*/
            self.require(TokenKind::RightParen)?;
            let then = self.expression(Binding::Any, Follow::BRACKETS, below.child())?;
            /*@ let ghost else_at = self.position as int; @*/
            self.require(TokenKind::Else)?;
            /*@ let ghost branch = IfBranch { condition, then }; @*/
            branches.push(IfBranch { condition, then });
            /*@
            proof {
                let end = self.position as int;
                assert(branches@ == before.push(branch));
                if once_stretch(tokens, from, end - 1) {
                    once_within(tokens, from, end - 1, from, at - 1);
                    once_within(tokens, from, end - 1, at + 2, close);
                    once_within(tokens, from, end - 1, close + 1, else_at);
                }
                if first_stretch(tokens, taken0, from, end - 1) {
                    first_within(tokens, taken0, from, end - 1, at + 2, close);
                    first_within(tokens, taken0, from, end - 1, close + 1, else_at);
                    expr_takes_a_token(tokens, Binding::Any, at + 2, close, branch.condition);
                    expr_takes_a_token(tokens, Binding::Any, close + 1, else_at, branch.then);
                    assert(condition_closes_at(tokens, close));
                    assert(if_branch_reads(tokens, at, end, branch));
                    if before.len() > 0 {
                        first_within(tokens, taken0, from, end - 1, from, at - 1);
                        assert(branches@.drop_last() =~= before);
                        assert(branches@.last() == branch);
                        assert(branch_at(tokens, at));
                    } else {
                        assert(branches@[0] == branch);
                    }
                }
                if unread_stretch(tokens, taken0, from, end - 1) && self.readings_left == old(self).readings_left {
                    unread_within(tokens, taken0, from, end - 1, at + 2, close);
                    unread_within(tokens, taken0, from, end - 1, close + 1, else_at);
                    expr_takes_a_token(tokens, Binding::Any, at + 2, close, branch.condition);
                    expr_takes_a_token(tokens, Binding::Any, close + 1, else_at, branch.then);
                    assert(condition_closes_at(tokens, close));
                    assert(if_branch_reads(tokens, at, end, branch));
                    if before.len() > 0 {
                        unread_within(tokens, taken0, from, end - 1, from, at - 1);
                        assert(branches@.drop_last() =~= before);
                        assert(branches@.last() == branch);
                        assert(branch_at(tokens, at));
                    } else {
                        assert(branches@[0] == branch);
                    }
                }
                if self.readings_left == old(self).readings_left {
                    under_takes_a_token(tokens, taken0, false, Binding::Any, at + 2, close, branch.condition);
                    under_takes_a_token(tokens, taken0, false, Binding::Any, close + 1, else_at, branch.then);
                    assert(condition_closes_at(tokens, close));
                    assert(if_branch_under(tokens, taken0, at, end, branch));
                    if before.len() > 0 {
                        assert(branches@.drop_last() =~= before);
                        assert(branches@.last() == branch);
                        assert(branch_at(tokens, at));
                    } else {
                        assert(branches@[0] == branch);
                    }
                }
            }
            @*/
            if self.kind() != TokenKind::If {
                break;
            }
        }
        /*@ let ghost after = self.position as int; @*/
        let otherwise = Box::new(self.expression(Binding::Any, follow, below.child())?);
        /*@
        proof {
            let end = self.position as int;
            decided_is_first(tokens, taken0);
            if once_stretch(tokens, from, end) {
                once_within(tokens, from, end, from, after - 1);
                once_within(tokens, from, end, after, end);
            }
            if !follow.owes_body && first_stretch(tokens, taken0, from, end) {
                first_within(tokens, taken0, from, end, after, end);
                first_within(tokens, taken0, from, end, from, after - 1);
                expr_takes_a_token(tokens, Binding::Any, after, end, *otherwise);
                assert(branches_end_at(tokens, after));
                assert(if_branches_between(tokens, from, after, branches@));
            }
            if unread_stretch(tokens, taken0, from, end) && self.readings_left == old(self).readings_left {
                unread_within(tokens, taken0, from, end, after, end);
                unread_within(tokens, taken0, from, end, from, after - 1);
                expr_takes_a_token(tokens, Binding::Any, after, end, *otherwise);
                assert(branches_end_at(tokens, after));
                assert(if_branches_between(tokens, from, after, branches@));
            }
            if self.readings_left == old(self).readings_left {
                under_takes_a_token(tokens, taken0, follow.owes_body, Binding::Any, after, end, *otherwise);
                assert(branches_end_at(tokens, after));
                assert(if_branches_under(tokens, taken0, from, after, branches@));
            }
        }
        @*/
        Ok(ExprKind::If { branches, otherwise })
    }

    /// `match a { | p => b }`, from its `match`.
    fn match_expression(&mut self, below: Below) -> Result<ExprKind<'text>, Refusal> /*@ named read @*/
/*@
        requires
            old(self).well(),
        ensures
            keeps_on(*old(self), *final(self)),
            read matches Ok(kind) ==> (decided_stretch(old(self).tokens@, old(self).position + 1, final(self).position as int)
                ==> (old(self).here() == TokenKind::Match ==> match_reads(old(self).tokens@, old(self).position as int,
                final(self).position as int, kind) && final(self).position <= old(self).tokens@.len())),
            keeps_taken(*old(self), *final(self)),
            read is Ok ==> keeps_unspent(*old(self), *final(self)),
            read matches Ok(kind) ==> (first_stretch(old(self).tokens@, old(self).taken@, old(self).position + 1,
                final(self).position as int) ==> (old(self).here() == TokenKind::Match ==> match_reads(old(self).tokens@,
                old(self).position as int, final(self).position as int, kind) && final(self).position <= old(self).tokens@.len())),
            read matches Ok(kind) ==> (unread_stretch(old(self).tokens@, old(self).taken@, old(self).position as int,
                final(self).position as int)
                ==> final(self).readings_left == old(self).readings_left ==> (old(self).here() == TokenKind::Match ==> match_reads(old(self).tokens@,
                old(self).position as int, final(self).position as int, kind) && final(self).position <= old(self).tokens@.len())),
            read matches Ok(kind) ==> (final(self).readings_left == old(self).readings_left ==> (old(self).here()
                == TokenKind::Match ==> match_under(old(self).tokens@, old(self).taken@, old(self).position as int,
                final(self).position as int, kind) && final(self).position <= old(self).tokens@.len())),
        decreases
            below.levels(), 1nat,
    @*/ {
        /*@ hide(no_other_expr); @*/
        /*@ hide(let_reads); @*/
        /*@ let ghost levels = below.levels(); @*/
        /*@ let ghost tokens = self.tokens@; @*/
        /*@ let ghost from = self.position as int; @*/
        /*@ let ghost taken0 = self.taken@; @*/
        self.advance();
        let scrutinee = Box::new(self.expression(Binding::Any, Follow::SCRUTINEE, below.child())?);
        /*@ let ghost left_scrutinee = self.readings_left; @*/
        /*@ let ghost brace = self.position as int; @*/
        self.require(TokenKind::LeftBrace)?;
        self.accept(TokenKind::Pipe);
        /*@ let ghost first_arm = self.position as int; @*/
        /*@
        proof {
            if once_stretch(tokens, from + 1, first_arm) {
                once_within(tokens, from + 1, first_arm, from + 1, brace);
            }
        }
        @*/
        let mut arms = Vec::new();
        loop
        /*@
            invariant_except_break
                arms@.len() == 0 ==> self.position as int == first_arm,
                arms@.len() > 0 ==> first_arm < self.position && kind_in(tokens, self.position - 1) == TokenKind::Pipe
                    && (decided_stretch(tokens, from + 1, self.position - 1)
                        ==> arms_between(tokens, first_arm, self.position - 1, arms@))
                    && (first_stretch(tokens, taken0, from + 1, self.position - 1)
                        ==> arms_between(tokens, first_arm, self.position - 1, arms@))
                    && (unread_stretch(tokens, taken0, from + 1, self.position - 1)
                        ==> self.readings_left == old(self).readings_left
                        ==> arms_between(tokens, first_arm, self.position - 1, arms@)),
                arms@.len() > 0 ==> (self.readings_left == old(self).readings_left
                    ==> arms_under(tokens, taken0, first_arm, self.position - 1, arms@)),
            invariant
                keeps_on(*old(self), *self),
                levels == below.levels(),
                tokens == self.tokens@,
                from == old(self).position as int,
                from + 1 < first_arm <= self.position,
                taken0 == old(self).taken@,
                self.readings_left <= left_scrutinee,
                once_stretch(tokens, from + 1, self.position as int) ==> self.taken@ == taken0,
                self.readings_left == old(self).readings_left ==> self.taken@ == old(self).taken@,
            ensures
                keeps_on(*old(self), *self),
                tokens == self.tokens@,
                arms@.len() > 0,
                first_arm < self.position,
                decided_stretch(tokens, from + 1, self.position as int)
                    ==> arms_between(tokens, first_arm, self.position as int, arms@),
                once_stretch(tokens, from + 1, self.position as int) ==> self.taken@ == taken0,
                self.readings_left == old(self).readings_left ==> self.taken@ == old(self).taken@,
                first_stretch(tokens, taken0, from + 1, self.position as int)
                    ==> arms_between(tokens, first_arm, self.position as int, arms@),
                unread_stretch(tokens, taken0, from + 1, self.position as int)
                    ==> self.readings_left == old(self).readings_left
                    ==> arms_between(tokens, first_arm, self.position as int, arms@),
                self.readings_left == old(self).readings_left
                    ==> arms_under(tokens, taken0, first_arm, self.position as int, arms@),
            decreases
                self.left(),
        @*/
        {
            /*@ let ghost at = self.position as int; @*/
            /*@ let ghost before = arms@; @*/
            let pattern = self.arm_pattern()?;
            /*@ let ghost arrow = self.position as int; @*/
            self.require(TokenKind::FatArrow)?;
            let body = self.expression(Binding::Any, Follow::BRACKETS, below.child())?;
            /*@ let ghost arm = MatchArm { pattern, body }; @*/
            arms.push(MatchArm { pattern, body });
            /*@
            proof {
                let end = self.position as int;
                assert(arms@ == before.push(arm));
                decided_is_first(tokens, taken0);
                if once_stretch(tokens, from + 1, end) {
                    once_within(tokens, from + 1, end, from + 1, at);
                    once_within(tokens, from + 1, end, arrow + 1, end);
                }
                if first_stretch(tokens, taken0, from + 1, end) {
                    first_within(tokens, taken0, from + 1, end, arrow + 1, end);
                    expr_takes_a_token(tokens, Binding::Any, arrow + 1, end, arm.body);
                    assert(arm_reads(tokens, at, end, arm));
                    if before.len() > 0 {
                        first_within(tokens, taken0, from + 1, end, from + 1, at - 1);
                        assert(arms@.drop_last() =~= before);
                        assert(arms@.last() == arm);
                        assert(arm_pipe_at(tokens, at - 1));
                    } else {
                        assert(arms@[0] == arm);
                    }
                    assert(arms_between(tokens, first_arm, end, arms@));
                }
                unread_within(tokens, taken0, from, end, from + 1, end);
                if unread_stretch(tokens, taken0, from + 1, end) && self.readings_left == old(self).readings_left {
                    unread_within(tokens, taken0, from + 1, end, arrow + 1, end);
                    expr_takes_a_token(tokens, Binding::Any, arrow + 1, end, arm.body);
                    assert(arm_reads(tokens, at, end, arm));
                    if before.len() > 0 {
                        unread_within(tokens, taken0, from + 1, end, from + 1, at - 1);
                        assert(arms@.drop_last() =~= before);
                        assert(arms@.last() == arm);
                        assert(arm_pipe_at(tokens, at - 1));
                    } else {
                        assert(arms@[0] == arm);
                    }
                    assert(arms_between(tokens, first_arm, end, arms@));
                }
                if self.readings_left == old(self).readings_left {
                    under_takes_a_token(tokens, taken0, false, Binding::Any, arrow + 1, end, arm.body);
                    assert(arm_under(tokens, taken0, at, end, arm));
                    if before.len() > 0 {
                        assert(arms@.drop_last() =~= before);
                        assert(arms@.last() == arm);
                        assert(arm_pipe_at(tokens, at - 1));
                    } else {
                        assert(arms@[0] == arm);
                    }
                    assert(arms_under(tokens, taken0, first_arm, end, arms@));
                }
            }
            @*/
            /*@ let ghost arm_end = self.position as int; @*/
            if !self.accept(TokenKind::Pipe) {
                break;
            }
            /*@
            proof {
                if once_stretch(tokens, from + 1, self.position as int) {
                    once_within(tokens, from + 1, self.position as int, from + 1, arm_end);
                }
            }
            @*/
        }
        /*@ let ghost close = self.position as int; @*/
        self.require(TokenKind::RightBrace)?;
        /*@
        proof {
            let end = self.position as int;
            if once_stretch(tokens, from, end) {
                once_within(tokens, from, end, from + 1, close);
            }
            decided_is_first(tokens, taken0);
            if first_stretch(tokens, taken0, from + 1, end) && kind_in(tokens, from) == TokenKind::Match {
                first_within(tokens, taken0, from + 1, end, from + 1, brace);
                first_within(tokens, taken0, from + 1, end, from + 1, close);
                expr_takes_a_token(tokens, Binding::Any, from + 1, brace, *scrutinee);
                assert(scrutinee_ends_at(tokens, brace));
                assert(arms_from(tokens, brace) == first_arm);
                match_read(tokens, from, brace, end, ExprKind::Match { scrutinee, arms });
            }
            unread_within(tokens, taken0, from, end, from + 1, end);
            if unread_stretch(tokens, taken0, from + 1, end) && self.readings_left == old(self).readings_left && kind_in(tokens, from) == TokenKind::Match {
                unread_within(tokens, taken0, from + 1, end, from + 1, brace);
                unread_within(tokens, taken0, from + 1, end, from + 1, close);
                expr_takes_a_token(tokens, Binding::Any, from + 1, brace, *scrutinee);
                assert(scrutinee_ends_at(tokens, brace));
                assert(arms_from(tokens, brace) == first_arm);
                match_read(tokens, from, brace, end, ExprKind::Match { scrutinee, arms });
            }
            if self.readings_left == old(self).readings_left && kind_in(tokens, from) == TokenKind::Match {
                under_takes_a_token(tokens, taken0, false, Binding::Any, from + 1, brace, *scrutinee);
                assert(scrutinee_ends_at(tokens, brace));
                assert(arms_from(tokens, brace) == first_arm);
                under_match_read(tokens, taken0, from, brace, end, ExprKind::Match { scrutinee, arms });
            }
        }
        @*/
        Ok(ExprKind::Match { scrutinee, arms })
    }

    /// What a `(` opens here: a lambda's parameters, the unit, an expression in parentheses or a tuple.
    fn parenthesized(&mut self, follow: Follow, below: Below) -> Result<ExprKind<'text>, Refusal> /*@ named read @*/
/*@
        requires
            old(self).well(),
        ensures
            keeps_on(*old(self), *final(self)),
            read matches Ok(kind) ==> (plain_stretch(old(self).tokens@, old(self).position as int, final(self).position as int)
                ==> parenthesized_expr_reads(old(self).tokens@, old(self).position as int, final(self).position as int, kind)
                    && final(self).position <= old(self).tokens@.len()),
            !follow.owes_body ==> (read matches Ok(kind) ==> (decided_stretch(old(self).tokens@, old(self).position as int,
                final(self).position as int) ==> (old(self).here() == TokenKind::LeftParen ==> paren_kind_reads(
                old(self).tokens@, old(self).position as int, final(self).position as int, kind)
                && final(self).position <= old(self).tokens@.len()))),
            keeps_taken(*old(self), *final(self)),
            read is Ok ==> keeps_unspent(*old(self), *final(self)),
            !follow.owes_body ==> (read matches Ok(kind) ==> (first_stretch(old(self).tokens@, old(self).taken@,
                old(self).position as int, final(self).position as int) ==> (old(self).here() == TokenKind::LeftParen
                ==> paren_kind_reads(old(self).tokens@, old(self).position as int, final(self).position as int, kind)
                && final(self).position <= old(self).tokens@.len()))),
            (read matches Ok(kind) ==> (unread_stretch(old(self).tokens@, old(self).taken@,
                old(self).position as int, final(self).position as int)
                ==> final(self).readings_left == old(self).readings_left ==> (old(self).here() == TokenKind::LeftParen
                ==> paren_kind_reads(old(self).tokens@, old(self).position as int, final(self).position as int, kind)
                && final(self).position <= old(self).tokens@.len()))),
            read matches Ok(kind) ==> (final(self).readings_left == old(self).readings_left ==> (old(self).here()
                == TokenKind::LeftParen ==> paren_kind_under(old(self).tokens@, old(self).taken@, follow.owes_body,
                old(self).position as int, final(self).position as int, kind)
                && final(self).position <= old(self).tokens@.len())),
        decreases
            below.levels(), 1nat,
    @*/ {
        /*@ hide(no_other_expr); @*/
        /*@ hide(let_reads); @*/
        /*@ let ghost tokens = self.tokens@; @*/
        /*@ let ghost from = self.position as int; @*/
        /*@ let ghost taken0 = self.taken@; @*/
        /*@ proof { plain_is_decided(tokens); decided_is_first(tokens, taken0); } @*/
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
                /*@ let ghost arrow = self.position as int; @*/
                let body = self.lambda_body(follow, below.child())?;
                /*@
                proof {
                    not_plain_past(tokens, from, arrow);
                    let end = self.position as int;
                    if once_stretch(tokens, from, end) {
                        once_within(tokens, from, end, from + 1, arrow);
                        once_within(tokens, from, end, arrow, end);
                    }
                    if !follow.owes_body && first_stretch(tokens, taken0, from, end) {
                        first_within(tokens, taken0, from, end, arrow, end);
                        let first = items_uncons(binder_items(), tokens, from + 1, arrow - 1, parameters@);
                        assert(binder_reads(tokens, from + 1, first, parameters@[0]));
                        binder_ends(tokens, from + 1, first, parameters@[0]);
                        expr_takes_a_token(tokens, Binding::Any, arrow + 1, end, *body);
                        assert(kind_in(tokens, arrow - 1) == TokenKind::RightParen);
                        lambda_read(tokens, from, arrow - 1, end, ExprKind::Lambda { parameters, body });
                    }
                    if unread_stretch(tokens, taken0, from, end) && self.readings_left == old(self).readings_left {
                        unread_within(tokens, taken0, from, end, arrow, end);
                        let first = items_uncons(binder_items(), tokens, from + 1, arrow - 1, parameters@);
                        assert(binder_reads(tokens, from + 1, first, parameters@[0]));
                        binder_ends(tokens, from + 1, first, parameters@[0]);
                        expr_takes_a_token(tokens, Binding::Any, arrow + 1, end, *body);
                        assert(kind_in(tokens, arrow - 1) == TokenKind::RightParen);
                        lambda_read(tokens, from, arrow - 1, end, ExprKind::Lambda { parameters, body });
                    }
                    if self.readings_left == old(self).readings_left {
                        let first = items_uncons(binder_items(), tokens, from + 1, arrow - 1, parameters@);
                        assert(binder_reads(tokens, from + 1, first, parameters@[0]));
                        binder_ends(tokens, from + 1, first, parameters@[0]);
                        under_takes_a_token(tokens, taken0, follow.owes_body, Binding::Any, arrow + 1, end, *body);
                        assert(kind_in(tokens, arrow - 1) == TokenKind::RightParen);
                        under_lambda_read(tokens, taken0, follow.owes_body, from, arrow - 1, end,
                            ExprKind::Lambda { parameters, body });
                    }
                }
                @*/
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
                /*@ let ghost inner_close = self.position - 1; @*/
                self.require(TokenKind::RightParen)?;
                /*@ let ghost arrow = self.position as int; @*/
                let body = self.lambda_body(follow, below.child())?;
                /*@
                proof {
                    not_plain_past(tokens, from, arrow);
                    let end = self.position as int;
                    if once_stretch(tokens, from, end) {
                        once_within(tokens, from, end, from + 2, inner_close + 1);
                        once_within(tokens, from, end, arrow, end);
                    }
                    if !follow.owes_body && first_stretch(tokens, taken0, from, end) {
                        first_within(tokens, taken0, from, end, arrow, end);
                        let first = items_uncons(binder_items(), tokens, from + 2, inner_close, parameters@);
                        assert(binder_reads(tokens, from + 2, first, parameters@[0]));
                        binder_ends(tokens, from + 2, first, parameters@[0]);
                        expr_takes_a_token(tokens, Binding::Any, arrow + 1, end, *body);
                        assert(kind_in(tokens, inner_close) == TokenKind::RightParen);
                        tuple_lambda_read(tokens, from, inner_close, end, ExprKind::TupleLambda { parameters, body });
                    }
                    if unread_stretch(tokens, taken0, from, end) && self.readings_left == old(self).readings_left {
                        unread_within(tokens, taken0, from, end, arrow, end);
                        let first = items_uncons(binder_items(), tokens, from + 2, inner_close, parameters@);
                        assert(binder_reads(tokens, from + 2, first, parameters@[0]));
                        binder_ends(tokens, from + 2, first, parameters@[0]);
                        expr_takes_a_token(tokens, Binding::Any, arrow + 1, end, *body);
                        assert(kind_in(tokens, inner_close) == TokenKind::RightParen);
                        tuple_lambda_read(tokens, from, inner_close, end, ExprKind::TupleLambda { parameters, body });
                    }
                    if self.readings_left == old(self).readings_left {
                        let first = items_uncons(binder_items(), tokens, from + 2, inner_close, parameters@);
                        assert(binder_reads(tokens, from + 2, first, parameters@[0]));
                        binder_ends(tokens, from + 2, first, parameters@[0]);
                        under_takes_a_token(tokens, taken0, follow.owes_body, Binding::Any, arrow + 1, end, *body);
                        assert(kind_in(tokens, inner_close) == TokenKind::RightParen);
                        under_tuple_lambda_read(tokens, taken0, follow.owes_body, from, inner_close, end,
                            ExprKind::TupleLambda { parameters, body });
                    }
                }
                @*/
                return Ok(ExprKind::TupleLambda { parameters, body });
            }
        }
        /*@
        proof {
            if kind_in(tokens, from) == TokenKind::LeftParen {
                no_lambda_at(tokens, from);
            }
        }
        @*/
        let any_expression = |parser: &mut Self| -> Result<Expr<'text>, Refusal> /*@ named out @*/
        /*@ requires old(parser).well(), ensures keeps_on(*old(parser), *final(parser)),
            out matches Ok(one) ==> expr_item(old(parser).tokens@, old(parser).position as int, final(parser).position as int, one),
            keeps_taken(*old(parser), *final(parser)),
            out is Ok ==> keeps_unspent(*old(parser), *final(parser)),
            out matches Ok(one) ==> expr_first_item(old(parser).tokens@, old(parser).taken@, old(parser).position as int,
                final(parser).position as int, one),
            out matches Ok(one) ==> (final(parser).readings_left == old(parser).readings_left ==> expr_open_item(
                old(parser).tokens@, old(parser).taken@, old(parser).position as int, final(parser).position as int, one)), @*/
        {
            parser.expression(Binding::Any, Follow::BRACKETS, below.child())
        };
        self.advance();
        /*@ let ghost inner = self.position as int; @*/
        if self.accept(TokenKind::RightParen) {
            return Ok(ExprKind::Unit);
        }
        let first = self.expression(Binding::Any, Follow::BRACKETS, below.child())?;
        /*@ let ghost middle = self.position as int; @*/
        if self.accept(TokenKind::RightParen) {
            /*@
            proof {
                if once_stretch(tokens, from, middle + 1) {
                    once_within(tokens, from, middle + 1, inner, middle);
                }
                if first_stretch(tokens, taken0, from, middle + 1) {
                    first_within(tokens, taken0, from, middle + 1, inner, middle);
                    expr_takes_a_token(tokens, Binding::Any, inner, middle, first);
                    paren_one_read(tokens, from, middle, first);
                }
                if unread_stretch(tokens, taken0, from, middle + 1) && self.readings_left == old(self).readings_left {
                    unread_within(tokens, taken0, from, middle + 1, inner, middle);
                    expr_takes_a_token(tokens, Binding::Any, inner, middle, first);
                    paren_one_read(tokens, from, middle, first);
                }
                if self.readings_left == old(self).readings_left {
                    under_takes_a_token(tokens, taken0, false, Binding::Any, inner, middle, first);
                    under_paren_one_read(tokens, taken0, from, middle, first);
                }
            }
            @*/
            return Ok(first.kind);
        }
        self.require(TokenKind::Comma)?;
        /*@ proof { expr_firsts_keep(); } @*/
        let mut items = self.items_until(
            TokenKind::RightParen,
            true,
            any_expression,
            /*@ Ghost(expr_items()), @*/
            /*@ Ghost(expr_firsts()), @*/
        )?;
        /*@ let ghost close = self.position - 1; @*/
        /*@ let ghost later = items@; @*/
        items.insert(0, first);
        /*@
        proof {
            if once_stretch(tokens, from, close + 1) {
                once_within(tokens, from, close + 1, inner, middle);
                once_within(tokens, from, close + 1, middle + 1, close + 1);
            }
            if first_stretch(tokens, taken0, from, close + 1) {
                first_within(tokens, taken0, from, close + 1, inner, middle);
                expr_takes_a_token(tokens, Binding::Any, inner, middle, first);
                first_within(tokens, taken0, from, close + 1, middle + 1, close);
                expr_firsts_read(taken0);
                exprs_listed_from_first(first_reads(expr_firsts(), taken0), tokens, taken0, middle, close, later, true);
                assert(items@ =~= seq![first] + later);
                tuple_read(tokens, from, middle, close, first, later, ExprKind::Tuple(items));
            }
            if unread_stretch(tokens, taken0, from, close + 1) && self.readings_left == old(self).readings_left {
                unread_within(tokens, taken0, from, close + 1, inner, middle);
                expr_takes_a_token(tokens, Binding::Any, inner, middle, first);
                unread_within(tokens, taken0, from, close + 1, middle + 1, close);
                expr_firsts_read_unspent(taken0);
                exprs_listed_from_open(first_reads_unspent(expr_firsts(), taken0), tokens, taken0, middle, close, later, true);
                assert(items@ =~= seq![first] + later);
                tuple_read(tokens, from, middle, close, first, later, ExprKind::Tuple(items));
            }
            if self.readings_left == old(self).readings_left {
                under_takes_a_token(tokens, taken0, false, Binding::Any, inner, middle, first);
                expr_firsts_read_unspent(taken0);
                exprs_listed_from_under(first_reads_unspent(expr_firsts(), taken0), tokens, taken0, middle, close, later,
                    true);
                assert(items@ =~= seq![first] + later);
                under_tuple_read(tokens, taken0, from, middle, close, first, later, ExprKind::Tuple(items));
            }
        }
        @*/
        Ok(ExprKind::Tuple(items))
    }

    /// What a `{` opens here: a record, or an expression in braces.
    fn braced(&mut self, below: Below) -> Result<ExprKind<'text>, Refusal> /*@ named read @*/
/*@
        requires
            old(self).well(),
        ensures
            keeps_on(*old(self), *final(self)),
            read matches Ok(kind) ==> (decided_stretch(old(self).tokens@, old(self).position as int, final(self).position as int)
                ==> braced_reads(old(self).tokens@, old(self).position as int, final(self).position as int, kind)
                    && final(self).position <= old(self).tokens@.len()),
            keeps_taken(*old(self), *final(self)),
            read is Ok ==> keeps_unspent(*old(self), *final(self)),
            read matches Ok(kind) ==> (first_stretch(old(self).tokens@, old(self).taken@, old(self).position as int,
                final(self).position as int) ==> braced_reads(old(self).tokens@, old(self).position as int,
                final(self).position as int, kind) && final(self).position <= old(self).tokens@.len()),
            read matches Ok(kind) ==> (unread_stretch(old(self).tokens@, old(self).taken@, old(self).position as int,
                final(self).position as int)
                ==> final(self).readings_left == old(self).readings_left ==> braced_reads(old(self).tokens@, old(self).position as int,
                final(self).position as int, kind) && final(self).position <= old(self).tokens@.len()),
            read matches Ok(kind) ==> (final(self).readings_left == old(self).readings_left ==> braced_under(
                old(self).tokens@, old(self).taken@, old(self).position as int, final(self).position as int, kind)
                && final(self).position <= old(self).tokens@.len()),
        decreases
            below.levels(), 1nat,
    @*/ {
        /*@ hide(no_other_expr); @*/
        /*@ hide(let_reads); @*/
        /*@ let ghost levels = below.levels(); @*/
        /*@ let ghost tokens = self.tokens@; @*/
        /*@ let ghost from = self.position as int; @*/
        /*@ let ghost taken0 = self.taken@; @*/
        /*@ proof { decided_is_first(tokens, taken0); } @*/
        let is_record = self.opens_record(self.position);
        self.advance();
        /*@ let ghost inside = self.position as int; @*/
        if !is_record {
            let inner = self.expression(Binding::Any, Follow::BRACKETS, below.child())?;
            /*@ let ghost close = self.position as int; @*/
            self.require(TokenKind::RightBrace)?;
            /*@
            proof {
                if once_stretch(tokens, from, close + 1) {
                    once_within(tokens, from, close + 1, inside, close);
                }
                if first_stretch(tokens, taken0, from, close + 1) {
                    first_within(tokens, taken0, from, close + 1, inside, close);
                    expr_takes_a_token(tokens, Binding::Any, inside, close, inner);
                    assert(inside == from + 1);
                    assert(Expr { kind: inner.kind, span: span_over(tokens, from + 1, close) } == inner);
                    assert(!record_opens(tokens, from));
                    assert(braced_reads(tokens, from, close + 1, inner.kind));
                }
                if unread_stretch(tokens, taken0, from, close + 1) && self.readings_left == old(self).readings_left {
                    unread_within(tokens, taken0, from, close + 1, inside, close);
                    expr_takes_a_token(tokens, Binding::Any, inside, close, inner);
                    assert(inside == from + 1);
                    assert(Expr { kind: inner.kind, span: span_over(tokens, from + 1, close) } == inner);
                    assert(!record_opens(tokens, from));
                    assert(braced_reads(tokens, from, close + 1, inner.kind));
                }
                if self.readings_left == old(self).readings_left {
                    under_takes_a_token(tokens, taken0, false, Binding::Any, inside, close, inner);
                    assert(inside == from + 1);
                    assert(Expr { kind: inner.kind, span: span_over(tokens, from + 1, close) } == inner);
                    assert(!record_opens(tokens, from));
                    assert(braced_under(tokens, taken0, from, close + 1, inner.kind));
                }
            }
            @*/
            return Ok(inner.kind);
        }
        let mut spread = None;
        let mut fields = Vec::new();
        let mut seen: BTreeSet<&'text str> = BTreeSet::new();
        /*@ let ghost mut labels: Seq<Option<Name<'text>>> = Seq::empty(); @*/
        /*@ let ghost mut values: Seq<Expr<'text>> = Seq::empty(); @*/
        loop
        /*@
            invariant_except_break
                labels.len() == 0 ==> self.position as int == inside,
                labels.len() > 0 ==> inside < self.position && kind_in(tokens, self.position - 1) == TokenKind::Comma
                    && (decided_stretch(tokens, inside, self.position - 1)
                        ==> record_items_between(tokens, inside, self.position - 1, labels, values))
                    && (first_stretch(tokens, taken0, inside, self.position - 1)
                        ==> record_items_between(tokens, inside, self.position - 1, labels, values))
                    && (unread_stretch(tokens, taken0, inside, self.position - 1)
                        ==> self.readings_left == old(self).readings_left
                        ==> record_items_between(tokens, inside, self.position - 1, labels, values)),
                labels.len() > 0 ==> (self.readings_left == old(self).readings_left
                    ==> record_items_between_under(tokens, taken0, inside, self.position - 1, labels, values)),
            invariant
                keeps_on(*old(self), *self),
                levels == below.levels(),
                tokens == self.tokens@,
                from == old(self).position as int,
                from < tokens.len() ==> inside == from + 1,
                labels.len() == values.len(),
                spread == spread_of(labels, values),
                fields@ == fields_of(labels, values),
                taken0 == old(self).taken@,
                inside <= self.position,
                once_stretch(tokens, inside, self.position as int) ==> self.taken@ == taken0,
                self.readings_left == old(self).readings_left ==> self.taken@ == old(self).taken@,
            ensures
                keeps_on(*old(self), *self),
                tokens == self.tokens@,
                labels.len() > 0,
                labels.len() == values.len(),
                spread == spread_of(labels, values),
                fields@ == fields_of(labels, values),
                inside < self.position,
                kind_in(tokens, self.position - 1) == TokenKind::RightBrace,
                decided_stretch(tokens, inside, self.position - 1)
                    ==> record_items_listed(tokens, inside - 1, self.position - 1, labels, values),
                first_stretch(tokens, taken0, inside, self.position - 1)
                    ==> record_items_listed(tokens, inside - 1, self.position - 1, labels, values),
                unread_stretch(tokens, taken0, inside, self.position - 1)
                    ==> self.readings_left == old(self).readings_left
                    ==> record_items_listed(tokens, inside - 1, self.position - 1, labels, values),
                self.readings_left == old(self).readings_left
                    ==> record_items_listed_under(tokens, taken0, inside - 1, self.position - 1, labels, values),
                once_stretch(tokens, inside, self.position as int) ==> self.taken@ == taken0,
                self.readings_left == old(self).readings_left ==> self.taken@ == old(self).taken@,
            decreases
                self.left(),
        @*/
        {
            let at = self.position;
            /*@ let ghost comma = at - 1; @*/
            if self.accept(TokenKind::Spread) {
                let value = self.expression(Binding::Any, Follow::BRACKETS, below.child())?;
                if spread.is_some() {
                    self.fault(at, ParseErrorKind::SecondSpread);
                }
                /*@
                proof {
                    let end = self.position as int;
                    record_tree_grows(labels, values, None, value);
                    decided_is_first(tokens, taken0);
                    if once_stretch(tokens, inside, end) {
                        once_within(tokens, inside, end, inside, at as int);
                        once_within(tokens, inside, end, at + 1, end);
                    }
                    if first_stretch(tokens, taken0, inside, end) {
                        first_within(tokens, taken0, inside, end, at + 1, end);
                        expr_takes_a_token(tokens, Binding::Any, at + 1, end, value);
                        assert(record_item_reads(tokens, at as int, end, None, value));
                        if labels.len() > 0 {
                            first_within(tokens, taken0, inside, end, inside, comma);
                        }
                        record_items_grow(tokens, inside, comma, end, labels, values, None, value);
                    }
                    unread_within(tokens, taken0, from, end, inside, end);
                    if unread_stretch(tokens, taken0, inside, end) && self.readings_left == old(self).readings_left {
                        unread_within(tokens, taken0, inside, end, at + 1, end);
                        expr_takes_a_token(tokens, Binding::Any, at + 1, end, value);
                        assert(record_item_reads(tokens, at as int, end, None, value));
                        if labels.len() > 0 {
                            unread_within(tokens, taken0, inside, end, inside, comma);
                        }
                        record_items_grow(tokens, inside, comma, end, labels, values, None, value);
                    }
                    if self.readings_left == old(self).readings_left {
                        under_takes_a_token(tokens, taken0, false, Binding::Any, at + 1, end, value);
                        assert(record_item_under(tokens, taken0, at as int, end, None, value));
                        under_record_items_grow(tokens, taken0, inside, comma, end, labels, values, None, value);
                    }
                    labels = labels.push(None);
                    values = values.push(value);
                }
                @*/
                spread = Some(Box::new(value));
            } else {
                let label = self.plain_name()?;
                /*@ let ghost colon = self.position as int; @*/
                self.require(TokenKind::Colon)?;
                let value = self.expression(Binding::Any, Follow::BRACKETS, below.child())?;
                if !seen.insert(label.text) {
                    self.fault(at, ParseErrorKind::RepeatedField);
                }
                /*@
                proof {
                    let end = self.position as int;
                    record_tree_grows(labels, values, Some(label), value);
                    decided_is_first(tokens, taken0);
                    if once_stretch(tokens, inside, end) {
                        once_within(tokens, inside, end, inside, at as int);
                        once_within(tokens, inside, end, colon + 1, end);
                    }
                    if first_stretch(tokens, taken0, inside, end) {
                        let name = choose|name: QualifiedName| #[trigger] the_qualified_name(tokens, at as int, name)
                            && name.first == label && colon == qualified_end(at as int, name);
                        pairs_reach(tokens, at as int, name, 0);
                        assert(identifier_reads(tokens, at as int, name.first));
                        first_within(tokens, taken0, inside, end, colon + 1, end);
                        expr_takes_a_token(tokens, Binding::Any, colon + 1, end, value);
                        assert(record_item_reads(tokens, at as int, end, Some(label), value));
                        if labels.len() > 0 {
                            first_within(tokens, taken0, inside, end, inside, comma);
                        }
                        record_items_grow(tokens, inside, comma, end, labels, values, Some(label), value);
                    }
                    unread_within(tokens, taken0, from, end, inside, end);
                    if unread_stretch(tokens, taken0, inside, end) && self.readings_left == old(self).readings_left {
                        let name = choose|name: QualifiedName| #[trigger] the_qualified_name(tokens, at as int, name)
                            && name.first == label && colon == qualified_end(at as int, name);
                        pairs_reach(tokens, at as int, name, 0);
                        assert(identifier_reads(tokens, at as int, name.first));
                        unread_within(tokens, taken0, inside, end, colon + 1, end);
                        expr_takes_a_token(tokens, Binding::Any, colon + 1, end, value);
                        assert(record_item_reads(tokens, at as int, end, Some(label), value));
                        if labels.len() > 0 {
                            unread_within(tokens, taken0, inside, end, inside, comma);
                        }
                        record_items_grow(tokens, inside, comma, end, labels, values, Some(label), value);
                    }
                    if self.readings_left == old(self).readings_left {
                        let name = choose|name: QualifiedName| #[trigger] the_qualified_name(tokens, at as int, name)
                            && name.first == label && colon == qualified_end(at as int, name);
                        pairs_reach(tokens, at as int, name, 0);
                        assert(identifier_reads(tokens, at as int, name.first));
                        under_takes_a_token(tokens, taken0, false, Binding::Any, colon + 1, end, value);
                        assert(record_item_under(tokens, taken0, at as int, end, Some(label), value));
                        under_record_items_grow(tokens, taken0, inside, comma, end, labels, values, Some(label), value);
                    }
                    labels = labels.push(Some(label));
                    values = values.push(value);
                }
                @*/
                fields.push(RecordField { label, value });
            }
            /*@ let ghost item_end = self.position as int; @*/
            if self.accept(TokenKind::RightBrace) {
                /*@
                proof {
                    assert(self.position - 1 == item_end);
                    if once_stretch(tokens, inside, self.position as int) {
                        once_within(tokens, inside, self.position as int, inside, item_end);
                    }
                }
                @*/
                break;
            }
            self.require(TokenKind::Comma)?;
            /*@
            proof {
                decided_is_first(tokens, taken0);
                if once_stretch(tokens, inside, self.position as int) {
                    once_within(tokens, inside, self.position as int, inside, item_end);
                }
            }
            @*/
            if self.accept(TokenKind::RightBrace) {
                /*@
                proof {
                    assert(kind_in(tokens, item_end) == TokenKind::Comma);
                    decided_is_first(tokens, taken0);
                    if once_stretch(tokens, inside, self.position as int) {
                        once_within(tokens, inside, self.position as int, inside, item_end);
                    }
                    if first_stretch(tokens, taken0, inside, self.position - 1) {
                        first_within(tokens, taken0, inside, self.position - 1, inside, item_end);
                    }
                    unread_within(tokens, taken0, from, self.position - 1, inside, self.position - 1);
                    if unread_stretch(tokens, taken0, inside, self.position - 1) && self.readings_left == old(self).readings_left {
                        unread_within(tokens, taken0, inside, self.position - 1, inside, item_end);
                    }
                }
                @*/
                break;
            }
        }
        /*@
        proof {
            let end = self.position as int;
            decided_is_first(tokens, taken0);
            if once_stretch(tokens, from, end) {
                once_within(tokens, from, end, inside, end);
            }
            if first_stretch(tokens, taken0, from, end) {
                first_within(tokens, taken0, from, end, inside, end - 1);
                assert(record_items_listed(tokens, from, end - 1, labels, values));
                assert(record_built(labels, values, spread, fields@));
                assert(record_opens(tokens, from));
                assert(from + 1 < end - 1);
                record_read(tokens, from, end, labels, values, ExprKind::Record { spread, fields });
            }
            if unread_stretch(tokens, taken0, from, end) && self.readings_left == old(self).readings_left {
                unread_within(tokens, taken0, from, end, inside, end - 1);
                assert(record_items_listed(tokens, from, end - 1, labels, values));
                assert(record_built(labels, values, spread, fields@));
                assert(record_opens(tokens, from));
                assert(from + 1 < end - 1);
                record_read(tokens, from, end, labels, values, ExprKind::Record { spread, fields });
            }
            if self.readings_left == old(self).readings_left {
                assert(record_items_listed_under(tokens, taken0, from, end - 1, labels, values));
                assert(record_built(labels, values, spread, fields@));
                assert(record_opens(tokens, from));
                assert(from + 1 < end - 1);
                under_record_read(tokens, taken0, from, end, labels, values, ExprKind::Record { spread, fields });
            }
        }
        @*/
        Ok(ExprKind::Record { spread, fields })
    }

    /// A list, from its `[`.
    fn list(&mut self, below: Below) -> Result<ExprKind<'text>, Refusal> /*@ named read @*/
/*@
        requires
            old(self).well(),
        ensures
            keeps_on(*old(self), *final(self)),
            read matches Ok(kind) ==> (plain_stretch(old(self).tokens@, old(self).position as int, final(self).position as int)
                ==> list_expr_reads(old(self).tokens@, old(self).position as int, final(self).position as int, kind)
                    && final(self).position <= old(self).tokens@.len()),
            read matches Ok(kind) ==> (decided_stretch(old(self).tokens@, old(self).position as int, final(self).position as int)
                ==> list_expr_reads(old(self).tokens@, old(self).position as int, final(self).position as int, kind)
                    && final(self).position <= old(self).tokens@.len()),
            keeps_taken(*old(self), *final(self)),
            read is Ok ==> keeps_unspent(*old(self), *final(self)),
            read matches Ok(kind) ==> (first_stretch(old(self).tokens@, old(self).taken@, old(self).position as int,
                final(self).position as int) ==> list_expr_reads(old(self).tokens@, old(self).position as int,
                final(self).position as int, kind) && final(self).position <= old(self).tokens@.len()),
            read matches Ok(kind) ==> (unread_stretch(old(self).tokens@, old(self).taken@, old(self).position as int,
                final(self).position as int)
                ==> final(self).readings_left == old(self).readings_left ==> list_expr_reads(old(self).tokens@, old(self).position as int,
                final(self).position as int, kind) && final(self).position <= old(self).tokens@.len()),
            read matches Ok(kind) ==> (final(self).readings_left == old(self).readings_left ==> list_under(
                old(self).tokens@, old(self).taken@, old(self).position as int, final(self).position as int, kind)
                && final(self).position <= old(self).tokens@.len()),
        decreases
            below.levels(), 1nat,
    @*/ {
        /*@ hide(no_other_expr); @*/
        /*@ let ghost tokens = self.tokens@; @*/
        /*@ let ghost from = self.position as int; @*/
        /*@ let ghost taken0 = self.taken@; @*/
        /*@ proof { plain_is_decided(tokens); } @*/
        let any_expression = |parser: &mut Self| -> Result<Expr<'text>, Refusal> /*@ named out @*/
        /*@ requires old(parser).well(), ensures keeps_on(*old(parser), *final(parser)),
            out matches Ok(one) ==> expr_item(old(parser).tokens@, old(parser).position as int, final(parser).position as int, one),
            keeps_taken(*old(parser), *final(parser)),
            out is Ok ==> keeps_unspent(*old(parser), *final(parser)),
            out matches Ok(one) ==> expr_first_item(old(parser).tokens@, old(parser).taken@, old(parser).position as int,
                final(parser).position as int, one),
            out matches Ok(one) ==> (final(parser).readings_left == old(parser).readings_left ==> expr_open_item(
                old(parser).tokens@, old(parser).taken@, old(parser).position as int, final(parser).position as int, one)), @*/
        {
            parser.expression(Binding::Any, Follow::BRACKETS, below.child())
        };
        self.advance();
        /*@
        proof {
            list_items_decided(expr_items(), tokens, from, self.position as int);
            expr_firsts_read(taken0);
            list_items_first(first_reads(expr_firsts(), taken0), tokens, taken0, from, self.position as int);
            expr_firsts_read_unspent(taken0);
            list_items_open(first_reads_unspent(expr_firsts(), taken0), tokens, taken0, from, self.position as int);
            list_items_under(first_reads_unspent(expr_firsts(), taken0), tokens, taken0, from, self.position as int);
            expr_firsts_keep();
            first_from(tokens, taken0, from, self.position as int); unread_from(tokens, taken0, from, self.position as int);
            once_from(tokens, from, self.position as int);
        }
        @*/
        if self.accept_empty(TokenKind::RightBracket) {
            return Ok(ExprKind::List(Vec::new()));
        }
        match self.items_until(
            TokenKind::RightBracket,
            true,
            any_expression,
            /*@ Ghost(expr_items()), @*/
            /*@ Ghost(expr_firsts()), @*/
        ) {
            Ok(items) => Ok(ExprKind::List(items)),
            Err(why) => Err(why),
        }
    }

    /// What a name starts here: a call, a lambda, an assignment, or the name.
    fn named(&mut self, follow: Follow, below: Below, may_call: bool) -> Result<ExprKind<'text>, Refusal> /*@ named read @*/
/*@
        requires
            old(self).well(),
        ensures
            keeps_on(*old(self), *final(self)),
            !follow.owes_body ==> (may_call ==> (read matches Ok(kind) ==> (plain_stretch(old(self).tokens@,
                old(self).position as int, final(self).position as int) ==> named_expr_reads(old(self).tokens@,
                old(self).position as int, final(self).position as int, kind) && final(self).position <= old(self).tokens@.len()))),
            !follow.owes_body ==> (may_call ==> (read matches Ok(kind) ==> (decided_stretch(old(self).tokens@,
                old(self).position as int, final(self).position as int) ==> named_expr_reads(old(self).tokens@,
                old(self).position as int, final(self).position as int, kind) && final(self).position <= old(self).tokens@.len()))),
            !follow.owes_body ==> (may_call ==> (read matches Ok(kind) ==> (decided_stretch(old(self).tokens@,
                old(self).position + 1, final(self).position as int) ==> named_expr_reads(old(self).tokens@,
                old(self).position as int, final(self).position as int, kind) && final(self).position <= old(self).tokens@.len()))),
            keeps_taken(*old(self), *final(self)),
            read is Ok ==> keeps_unspent(*old(self), *final(self)),
            !follow.owes_body ==> (may_call ==> (read matches Ok(kind) ==> (first_stretch(old(self).tokens@, old(self).taken@,
                old(self).position + 1, final(self).position as int) ==> named_expr_reads(old(self).tokens@,
                old(self).position as int, final(self).position as int, kind) && final(self).position <= old(self).tokens@.len()))),
            (may_call ==> (read matches Ok(kind) ==> (unread_stretch(old(self).tokens@, old(self).taken@,
                old(self).position as int, final(self).position as int)
                ==> final(self).readings_left == old(self).readings_left ==> named_expr_reads(old(self).tokens@,
                old(self).position as int, final(self).position as int, kind) && final(self).position <= old(self).tokens@.len()))),
            read matches Ok(kind) ==> (final(self).readings_left == old(self).readings_left ==> ((may_call
                || !operator_word(kind_in(old(self).tokens@, old(self).position as int))) ==> named_under(old(self).tokens@,
                old(self).taken@, follow.owes_body, old(self).position as int, final(self).position as int, kind, may_call)
                && final(self).position <= old(self).tokens@.len())),
        decreases
            below.levels(), 1nat,
    @*/ {
        /*@ hide(no_other_expr); @*/
        /*@ let ghost tokens = self.tokens@; @*/
        /*@ let ghost from = self.position as int; @*/
        /*@ let ghost taken0 = self.taken@; @*/
        /*@ proof { plain_is_decided(tokens); decided_from(tokens, from, from + 1); decided_is_first(tokens, taken0); } @*/
        let any_expression = |parser: &mut Self| -> Result<Expr<'text>, Refusal> /*@ named out @*/
        /*@ requires old(parser).well(), ensures keeps_on(*old(parser), *final(parser)),
            out matches Ok(one) ==> expr_item(old(parser).tokens@, old(parser).position as int, final(parser).position as int, one),
            keeps_taken(*old(parser), *final(parser)),
            out is Ok ==> keeps_unspent(*old(parser), *final(parser)),
            out matches Ok(one) ==> expr_first_item(old(parser).tokens@, old(parser).taken@, old(parser).position as int,
                final(parser).position as int, one),
            out matches Ok(one) ==> (final(parser).readings_left == old(parser).readings_left ==> expr_open_item(
                old(parser).tokens@, old(parser).taken@, old(parser).position as int, final(parser).position as int, one)), @*/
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
            /*@ proof { word_alone(tokens, from, operator); once_from(tokens, from, from + 1); } @*/
            return self.call_expression(operator, any_expression);
        }
        let name = self.qualified_name()?;
        let next = self.kind();
        if next == TokenKind::FatArrow {
            /*@ proof { not_plain_past(tokens, from, self.position as int); } @*/
            /*@ let ghost arrow = self.position as int; @*/
            let body = self.lambda_body(follow, below.child())?;
            /*@
            proof {
                let end = self.position as int;
                if once_stretch(tokens, from, end) {
                    once_within(tokens, from, end, arrow, end);
                }
                if !follow.owes_body && first_stretch(tokens, taken0, from + 1, end) {
                    first_within(tokens, taken0, from + 1, end, arrow, end);
                    unread_within(tokens, taken0, from, end, arrow, end);
                    expr_takes_a_token(tokens, Binding::Any, arrow + 1, end, *body);
                }
                if unread_stretch(tokens, taken0, from, end) && self.readings_left == old(self).readings_left {
                    unread_within(tokens, taken0, from + 1, end, arrow, end);
                    unread_within(tokens, taken0, from, end, arrow, end);
                    expr_takes_a_token(tokens, Binding::Any, arrow + 1, end, *body);
                }
                if self.readings_left == old(self).readings_left {
                    under_takes_a_token(tokens, taken0, follow.owes_body, Binding::Any, arrow + 1, end, *body);
                }
            }
            @*/
            Ok(ExprKind::Lambda {
                parameters: vec![Binder::Named(name)],
                body,
            })
        } else if next == TokenKind::Prime {
            /*@ proof { not_plain_past(tokens, from, self.position as int); } @*/
            /*@ let ghost prime = self.position as int; @*/
            self.advance();
            self.require(TokenKind::Equal)?;
            let value = Box::new(self.expression(Binding::Comparison, follow, below.child())?);
            /*@
            proof {
                let end = self.position as int;
                if once_stretch(tokens, from, end) {
                    once_within(tokens, from, end, prime + 2, end);
                }
                if !follow.owes_body && first_stretch(tokens, taken0, from + 1, end) {
                    first_within(tokens, taken0, from + 1, end, prime + 2, end);
                    unread_within(tokens, taken0, from, end, prime + 2, end);
                    expr_takes_a_token(tokens, Binding::Comparison, prime + 2, end, *value);
                }
                if unread_stretch(tokens, taken0, from, end) && self.readings_left == old(self).readings_left {
                    unread_within(tokens, taken0, from + 1, end, prime + 2, end);
                    unread_within(tokens, taken0, from, end, prime + 2, end);
                    expr_takes_a_token(tokens, Binding::Comparison, prime + 2, end, *value);
                }
                if self.readings_left == old(self).readings_left {
                    under_takes_a_token(tokens, taken0, follow.owes_body, Binding::Comparison, prime + 2, end, *value);
                }
            }
            @*/
            Ok(ExprKind::Assign { variable: name, value })
        } else if may_call && next == TokenKind::LeftParen && self.goes_on(self.position, follow.owes_body) {
            /*@ proof { first_from(tokens, taken0, from + 1, self.position as int); unread_from(tokens, taken0, from, self.position as int); once_from(tokens, from, self.position as int); } @*/
            self.call_expression(name, any_expression)
        } else {
            /*@ proof { qualified_name_well_bracketed(tokens, from, name); } @*/
            Ok(ExprKind::Name(name))
        }
    }

    /// `(a, b)` after an operator's name.
    fn call_expression<I: FnMut(&mut Self) -> Result<Expr<'text>, Refusal>>(
        &mut self,
        operator: QualifiedName<'text>,
        item: I,
    ) -> Result<ExprKind<'text>, Refusal> /*@ named read @*/
/*@
        requires
            old(self).well(),
            forall|parser: &mut Self| (*parser).well() ==> item.requires((parser,)),
            forall|parser: &mut Self, out: Result<Expr<'text>, Refusal>|
                item.ensures((parser,), out) ==> keeps_on(*parser, *final(parser)),
            forall|parser: &mut Self, out: Result<Expr<'text>, Refusal>| item.ensures((parser,), out) ==> (out matches Ok(one)
                ==> expr_item((*parser).tokens@, (*parser).position as int, (*final(parser)).position as int, one)),
            forall|parser: &mut Self, out: Result<Expr<'text>, Refusal>| item.ensures((parser,), out)
                ==> expr_firsts()((*parser).tokens@, (*parser).taken@, (*final(parser)).taken@, (*parser).readings_left,
                    (*final(parser)).readings_left, (*parser).position as int, (*final(parser)).position as int, out),
        ensures
            keeps_on(*old(self), *final(self)),
            read matches Ok(kind) ==> (kind matches ExprKind::Call { operator: called, arguments } && called == operator
                && kind_in(old(self).tokens@, old(self).position as int) == TokenKind::LeftParen
                && kind_in(old(self).tokens@, final(self).position - 1) == TokenKind::RightParen
                && (plain_stretch(old(self).tokens@, old(self).position as int, final(self).position as int)
                    ==> old(self).position + 1 < final(self).position
                        && expressions_in(old(self).tokens@, old(self).position as int, final(self).position - 1, arguments@))),
            read matches Ok(kind) ==> (kind matches ExprKind::Call { operator: called, arguments }
                && (decided_stretch(old(self).tokens@, old(self).position as int, final(self).position as int)
                    ==> old(self).position + 1 < final(self).position
                        && expressions_in(old(self).tokens@, old(self).position as int, final(self).position - 1, arguments@))),
            keeps_taken(*old(self), *final(self)),
            read is Ok ==> keeps_unspent(*old(self), *final(self)),
            read matches Ok(kind) ==> (kind matches ExprKind::Call { operator: called, arguments }
                && (first_stretch(old(self).tokens@, old(self).taken@, old(self).position as int, final(self).position as int)
                    ==> old(self).position + 1 < final(self).position
                        && expressions_in(old(self).tokens@, old(self).position as int, final(self).position - 1, arguments@))),
            read matches Ok(kind) ==> (kind matches ExprKind::Call { operator: called, arguments }
                && (unread_stretch(old(self).tokens@, old(self).taken@, old(self).position as int, final(self).position as int)
                ==> final(self).readings_left == old(self).readings_left
                    ==> old(self).position + 1 < final(self).position
                        && expressions_in(old(self).tokens@, old(self).position as int, final(self).position - 1, arguments@))),
            read matches Ok(kind) ==> (kind matches ExprKind::Call { operator: called, arguments }
                && (final(self).readings_left == old(self).readings_left
                    ==> old(self).position + 1 < final(self).position
                        && expressions_in_under(old(self).tokens@, old(self).taken@, old(self).position as int,
                            final(self).position - 1, arguments@))),
    @*/ {
        /*@ hide(no_other_expr); @*/
        /*@ let ghost tokens = self.tokens@; @*/
        /*@ let ghost open = self.position as int; @*/
        /*@ let ghost taken0 = self.taken@; @*/
        /*@ let ghost e = expr_items(); @*/
        /*@ let ghost f = expr_firsts(); @*/
        /*@ proof { plain_is_decided(tokens); first_from(tokens, taken0, open, open + 1); once_from(tokens, open, open + 1); expr_firsts_keep(); } @*/
        self.require(TokenKind::LeftParen)?;
        let arguments = if self.accept_empty(TokenKind::RightParen) {
            Vec::new()
        } else {
            self.items_until(TokenKind::RightParen, true, item /*@ ,Ghost(e),Ghost(f)@*/)?
        };
        /*@
        proof {
            if arguments@.len() > 0 && decided_stretch(tokens, open, self.position as int) {
                decided_within(tokens, open, self.position as int, open + 1, self.position - 1);
                exprs_listed_from_decided(expr_items(), tokens, open, self.position - 1, arguments@, true);
            }
            if arguments@.len() > 0 && first_stretch(tokens, taken0, open, self.position as int) {
                first_within(tokens, taken0, open, self.position as int, open + 1, self.position - 1);
                expr_firsts_read(taken0);
                exprs_listed_from_first(first_reads(expr_firsts(), taken0), tokens, taken0, open, self.position - 1,
                    arguments@, true);
            }
            if arguments@.len() > 0 && unread_stretch(tokens, taken0, open, self.position as int) && self.readings_left == old(self).readings_left {
                unread_within(tokens, taken0, open, self.position as int, open + 1, self.position - 1);
                expr_firsts_read_unspent(taken0);
                exprs_listed_from_open(first_reads_unspent(expr_firsts(), taken0), tokens, taken0, open, self.position - 1,
                    arguments@, true);
            }
            if arguments@.len() > 0 && self.readings_left == old(self).readings_left {
                expr_firsts_read_unspent(taken0);
                exprs_listed_from_under(first_reads_unspent(expr_firsts(), taken0), tokens, taken0, open, self.position - 1,
                    arguments@, true);
            }
        }
        @*/
        Ok(ExprKind::Call { operator, arguments })
    }

    fn arm_pattern(&mut self) -> Result<ArmPattern<'text>, Refusal> /*@ named read @*/
/*@ requires old(self).well(), ensures keeps_on(*old(self), *final(self)),
        final(self).taken@ == old(self).taken@,
        read matches Ok(pattern) ==> arm_pattern_reads(old(self).tokens@, old(self).position as int, pattern)
            && final(self).position == arm_pattern_end(old(self).tokens@, old(self).position as int, pattern)
            && final(self).position > old(self).position, @*/ {
        /*@ let ghost tokens = self.tokens@; @*/
        /*@ let ghost from = self.position as int; @*/
        let token = self.token();
        if self.accept(TokenKind::Hole) {
            return Ok(ArmPattern::Wildcard(Span {
                start: token.start,
                end: token.end,
            }));
        }
        let label = self.plain_name()?;
        /*@ let ghost open = self.position as int; @*/
        /*@
        proof {
            let name = choose|name: QualifiedName| #[trigger] the_qualified_name(tokens, from, name)
                && name.first == label && open == qualified_end(from, name);
            pairs_reach(tokens, from, name, 0);
            assert(identifier_reads(tokens, from, name.first));
        }
        @*/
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
            /*@ let ghost close = self.position as int; @*/
            self.require(TokenKind::RightParen)?;
            /*@
            proof {
                match payload {
                    ArmPayload::Named(inner) => {
                        let name = choose|name: QualifiedName| #[trigger] the_qualified_name(tokens, open + 1, name)
                            && name.first == inner && close == qualified_end(open + 1, name);
                        pairs_reach(tokens, open + 1, name, 0);
                        assert(identifier_reads(tokens, open + 1, name.first));
                    },
                    _ => {},
                }
            }
            @*/
        }
        Ok(ArmPattern::Variant { label, payload })
    }
}

/*@
// ---- what the parser reads an expression as, where no body is owed ----
//
// Where no body is owed, the parser decides each of these forms by the tokens alone. What it reads in a stretch with no
// token of another form in it, from its first token to the one it stops at, is the reading the relations above say,
// and so the only one.

/// No reading of an expression asked for `floor` from `start` ends elsewhere than `end` or is another tree than `read`,
/// but for the text of its names and literals.
spec fn no_other_expr(tokens: Seq<Token>, floor: Binding, start: int, end: int, read: Expr) -> bool {
    forall|other_end: int, other: Expr| #[trigger] expr_reads(tokens, floor, start, other_end, other)
        ==> other_end == end && same_expr(read, other)
}

/// So an expression read is the only reading.
proof fn expr_one_way(tokens: Seq<Token>, floor: Binding, start: int, end: int, read: Expr)
    requires
        expr_reads(tokens, floor, start, end, read),
    ensures
        no_other_expr(tokens, floor, start, end, read),
{
    assert forall|other_end: int, other: Expr| #[trigger] expr_reads(tokens, floor, start, other_end, other)
        implies other_end == end && same_expr(read, other) by {
        one_expr(tokens, floor, start, end, read, other_end, other);
    }
}

/// What the parser reads as one item between brackets: it ends no earlier than it starts, and where its tokens and the
/// one after them are plain, it is an expression asked for anything.
/// So it is where they are decided, as `decided_stretch` says.
spec fn expr_item(tokens: Seq<Token>, start: int, end: int, read: Expr) -> bool {
    start <= end && (plain_stretch(tokens, start, end) ==> expr_reads(tokens, Binding::Any, start, end, read))
        && (decided_stretch(tokens, start, end) ==> expr_reads(tokens, Binding::Any, start, end, read))
}

/// That reading, as `items_until` is given it.
spec fn expr_items<'t>() -> spec_fn(Seq<Token>, int, int, Expr<'t>) -> bool {
    |tokens: Seq<Token>, start: int, end: int, read: Expr<'t>| expr_item(tokens, start, end, read)
}

/// A chain read to `end`, as a tree of this kind spanning its tokens.
spec fn chain_to(tokens: Seq<Token>, floor: Binding, start: int, end: int, kind: ExprKind) -> bool {
    expr_chain_reads(tokens, floor, start, end, Expr { kind, span: span_over(tokens, start, end) })
}

/// Within a plain stretch, every stretch is plain.
proof fn plain_within(tokens: Seq<Token>, start: int, end: int, from: int, to: int)
    requires
        plain_stretch(tokens, start, end),
        start <= from,
        to <= end,
    ensures
        plain_stretch(tokens, from, to),
{
    assert forall|at: int| from <= at <= to implies #[trigger] plain_at(tokens, at) by {
        assert(start <= at <= end);
    }
}

/// A stretch plain from `start` is plain from any token after it.
proof fn plain_from(tokens: Seq<Token>, start: int, from: int)
    requires
        start <= from,
    ensures
        forall|end: int| #[trigger] plain_stretch(tokens, start, end) ==> plain_stretch(tokens, from, end),
{
    assert forall|end: int| #[trigger] plain_stretch(tokens, start, end) implies plain_stretch(tokens, from, end) by {
        plain_within(tokens, start, end, from, end);
    }
}

/// A stretch that holds a token of another form is not plain, however far past it it goes.
proof fn not_plain_past(tokens: Seq<Token>, start: int, at: int)
    requires
        start <= at,
        opens_another_form(kind_in(tokens, at)),
    ensures
        forall|end: int| at <= end ==> !(#[trigger] plain_stretch(tokens, start, end)),
{
    assert forall|end: int| at <= end implies !(#[trigger] plain_stretch(tokens, start, end)) by {
        if plain_stretch(tokens, start, end) {
            assert(!plain_at(tokens, at));
        }
    }
}

/// Items read as `expr_item` with commas between them end no earlier than they start.
proof fn items_in_order(reads: spec_fn(Seq<Token>, int, int, Expr) -> bool, tokens: Seq<Token>, start: int, end: int, items: Seq<Expr>)
    requires
        forall|from: int, to: int, one: Expr| #[trigger] reads(tokens, from, to, one) ==> expr_item(tokens, from, to, one),
        comma_list(reads, tokens, start, end, items),
    ensures
        start <= end,
    decreases items.len(),
{
    if items.len() == 1 {
        assert(reads(tokens, start, end, items[0]));
    } else {
        let comma = choose|comma: int| #[trigger] kind_in(tokens, comma) == TokenKind::Comma
            && comma_list(reads, tokens, start, comma, items.drop_last()) && reads(tokens, comma + 1, end, items.last());
        assert(reads(tokens, comma + 1, end, items.last()));
        items_in_order(reads, tokens, start, comma, items.drop_last());
    }
}

/// Items read as `expr_item` with commas between them, over a plain stretch, are expressions with commas between them.
proof fn exprs_from_items(reads: spec_fn(Seq<Token>, int, int, Expr) -> bool, tokens: Seq<Token>, start: int, end: int, items: Seq<Expr>)
    requires
        forall|from: int, to: int, one: Expr| #[trigger] reads(tokens, from, to, one) ==> expr_item(tokens, from, to, one),
        comma_list(reads, tokens, start, end, items),
        plain_stretch(tokens, start, end),
    ensures
        exprs_between(tokens, start, end, items),
    decreases items.len(),
{
    if items.len() == 1 {
        assert(reads(tokens, start, end, items[0]));
        expr_takes_a_token(tokens, Binding::Any, start, end, items[0]);
    } else {
        let comma = choose|comma: int| #[trigger] kind_in(tokens, comma) == TokenKind::Comma
            && comma_list(reads, tokens, start, comma, items.drop_last()) && reads(tokens, comma + 1, end, items.last());
        assert(reads(tokens, comma + 1, end, items.last()));
        items_in_order(reads, tokens, start, comma, items.drop_last());
        plain_within(tokens, start, end, comma + 1, end);
        expr_takes_a_token(tokens, Binding::Any, comma + 1, end, items.last());
        plain_within(tokens, start, end, start, comma);
        exprs_from_items(reads, tokens, start, comma, items.drop_last());
        assert(kind_in(tokens, comma) == TokenKind::Comma);
    }
}

/// The same between brackets, with perhaps a comma after the last.
proof fn exprs_listed_from_items(reads: spec_fn(Seq<Token>, int, int, Expr) -> bool, tokens: Seq<Token>, open: int, close: int, items: Seq<Expr>, trailing: bool)
    requires
        forall|from: int, to: int, one: Expr| #[trigger] reads(tokens, from, to, one) ==> expr_item(tokens, from, to, one),
        listed_up_to(reads, tokens, open + 1, close, items, trailing),
        plain_stretch(tokens, open + 1, close),
    ensures
        exprs_listed(tokens, open, close, items, trailing),
        items.len() > 0,
{
    if comma_list(reads, tokens, open + 1, close, items) {
        exprs_from_items(reads, tokens, open + 1, close, items);
    } else {
        plain_within(tokens, open + 1, close, open + 1, close - 1);
        exprs_from_items(reads, tokens, open + 1, close - 1, items);
    }
}

/// Items `items_until` reads as `expr_item` from `inner`, the token after the `[` at `open`, up to a `]` at `close`, over a
/// plain stretch from the `[` to the token after the `]`, are a list's: wherever they close.
proof fn list_items(reads: spec_fn(Seq<Token>, int, int, Expr) -> bool, tokens: Seq<Token>, open: int, inner: int)
    requires
        forall|from: int, to: int, one: Expr| #[trigger] reads(tokens, from, to, one) ==> expr_item(tokens, from, to, one),
        0 <= open <= inner,
        open < tokens.len() ==> inner == open + 1,
    ensures
        forall|close: int, end: int, items: Seq<Expr>| #[trigger] listed_up_to(reads, tokens, inner, close, items, true)
            && #[trigger] plain_stretch(tokens, open, end) && end == close + 1 && kind_in(tokens, close) == TokenKind::RightBracket
            ==> open < close && expressions_in(tokens, open, close, items),
{
    assert forall|close: int, end: int, items: Seq<Expr>| #[trigger] listed_up_to(reads, tokens, inner, close, items, true)
        && #[trigger] plain_stretch(tokens, open, end) && end == close + 1 && kind_in(tokens, close) == TokenKind::RightBracket
        implies open < close && expressions_in(tokens, open, close, items) by {
        if comma_list(reads, tokens, inner, close, items) {
            items_in_order(reads, tokens, inner, close, items);
        } else {
            items_in_order(reads, tokens, inner, close - 1, items);
        }
        assert(inner == open + 1);
        plain_within(tokens, open, end, open + 1, close);
        exprs_listed_from_items(reads, tokens, open, close, items, true);
    }
}

/// One expression, a comma, and expressions after it, are expressions with commas between them.
proof fn exprs_after_first<'t>(tokens: Seq<Token>, start: int, comma: int, end: int, first: Expr<'t>, rest: Seq<Expr<'t>>)
    requires
        expr_reads(tokens, Binding::Any, start, comma, first),
        kind_in(tokens, comma) == TokenKind::Comma,
        exprs_between(tokens, comma + 1, end, rest),
    ensures
        exprs_between(tokens, start, end, seq![first] + rest),
    decreases rest.len(),
{
    expr_takes_a_token(tokens, Binding::Any, start, comma, first);
    let all = seq![first] + rest;
    if rest.len() == 1 {
        expr_takes_a_token(tokens, Binding::Any, comma + 1, end, rest[0]);
        assert(all.drop_last() =~= seq![first]);
        assert(all.last() == rest[0]);
        assert(exprs_between(tokens, start, comma, all.drop_last()));
    } else {
        let later = choose|later: int| comma + 1 < later < end && #[trigger] kind_in(tokens, later) == TokenKind::Comma
            && exprs_between(tokens, comma + 1, later, rest.drop_last())
            && expr_reads(tokens, Binding::Any, later + 1, end, rest.last());
        exprs_after_first(tokens, start, comma, later, first, rest.drop_last());
        assert(all.drop_last() =~= seq![first] + rest.drop_last());
        assert(all.last() == rest.last());
        assert(kind_in(tokens, later) == TokenKind::Comma);
    }
}

/// A word alone, with no `::` after it, is the qualified name the grammar reads there.
proof fn word_alone(tokens: Seq<Token>, at: int, name: QualifiedName)
    requires
        0 <= at < tokens.len(),
        name_kind(tokens[at].kind) || reserved_kind(tokens[at].kind),
        name.rest@.len() == 0,
        name.first.span == span_of(tokens[at]),
        kind_in(tokens, at + 1) != TokenKind::DoubleColon,
    ensures
        the_qualified_name(tokens, at, name),
{
    assert(qualified_name_reads(tokens, at, name));
    assert forall|other: QualifiedName| #[trigger] qualified_name_reads(tokens, at, other)
        && kind_in(tokens, qualified_end(at, other)) != TokenKind::DoubleColon implies same_qualified_name(name, other) by {
        one_qualified_name(tokens, at, name, other);
    }
}

/// `'(' expr ')'`, where no `=>` comes after it, which is that expression.
proof fn paren_one(tokens: Seq<Token>, from: int, middle: int, first: Expr)
    requires
        0 <= from,
        expr_reads(tokens, Binding::Any, from + 1, middle, first),
        kind_in(tokens, middle) == TokenKind::RightParen,
        kind_in(tokens, middle + 1) != TokenKind::FatArrow,
    ensures
        parenthesized_expr_reads(tokens, from, middle + 1, first.kind),
        middle + 1 <= tokens.len(),
{
    expr_takes_a_token(tokens, Binding::Any, from + 1, middle, first);
    assert(Expr { kind: first.kind, span: span_over(tokens, from + 1, middle) } == first);
}

/// `'(' expr ',' expr (',' expr)* ','? ')'`, where no `=>` comes after it.
proof fn tuple_expr<'t>(tokens: Seq<Token>, from: int, middle: int, close: int, first: Expr<'t>, later: Seq<Expr<'t>>, kind: ExprKind<'t>)
    requires
        0 <= from,
        expr_reads(tokens, Binding::Any, from + 1, middle, first),
        kind_in(tokens, middle) == TokenKind::Comma,
        exprs_listed(tokens, middle, close, later, true),
        kind_in(tokens, close) == TokenKind::RightParen,
        kind_in(tokens, close + 1) != TokenKind::FatArrow,
        kind matches ExprKind::Tuple(items) && items@ == seq![first] + later,
    ensures
        parenthesized_expr_reads(tokens, from, close + 1, kind),
        close + 1 <= tokens.len(),
{
    let items = match kind {
        ExprKind::Tuple(items) => items@,
        _ => seq![],
    };
    expr_takes_a_token(tokens, Binding::Any, from + 1, middle, first);
    if exprs_between(tokens, middle + 1, close, later) {
        exprs_after_first(tokens, from + 1, middle, close, first, later);
    } else {
        exprs_after_first(tokens, from + 1, middle, close - 1, first, later);
    }
    assert(exprs_listed(tokens, from, close, items, true));
}

/// What a reading before any link reads, spanning its tokens, starts a chain.
proof fn primary_spanned(tokens: Seq<Token>, floor: Binding, from: int, end: int, read: Expr)
    requires
        primary_expr_kind_reads(tokens, from, end, read.kind),
        end <= tokens.len(),
        from < tokens.len() ==> read.span.start == tokens[from].start,
        0 < end <= tokens.len() ==> read.span.end == tokens[end - 1].end,
    ensures
        expr_chain_reads(tokens, floor, from, end, read),
{
    assert(read.span == span_over(tokens, from, end));
    assert(primary_expr_reads(tokens, from, end, read));
}

/// A chain read as a tree of some kind, spanning its tokens, is read as the expression of that kind with that span.
proof fn chain_spanned(tokens: Seq<Token>, floor: Binding, from: int, end: int, read: Expr)
    requires
        chain_to(tokens, floor, from, end, read.kind),
        from < tokens.len() ==> read.span.start == tokens[from].start,
        0 < end <= tokens.len() ==> read.span.end == tokens[end - 1].end,
    ensures
        expr_chain_reads(tokens, floor, from, end, read),
{
    let spanned = Expr { kind: read.kind, span: span_over(tokens, from, end) };
    expr_chain_starts(tokens, floor, from, end, spanned);
    assert(read.span == spanned.span);
    assert(read == spanned);
}

/// A chain goes on by an operator between two expressions to the expression after it.
proof fn binary_linked<'t>(tokens: Seq<Token>, floor: Binding, from: int, link: int, end: int, before: Expr<'t>, right: Expr<'t>, kind: ExprKind<'t>)
    requires
        expr_chain_reads(tokens, floor, from, link, before),
        binary_at(kind_in(tokens, link)) is Some,
        tightness(binary_at(kind_in(tokens, link))->Some_0.1) >= tightness(floor),
        expr_reads(tokens, binary_at(kind_in(tokens, link))->Some_0.2, link + 1, end, right),
        kind matches ExprKind::Binary { operator, left, right: after } && operator == binary_at(kind_in(tokens, link))->Some_0.0
            && *left == before && *after == right,
    ensures
        chain_to(tokens, floor, from, end, kind),
{
    expr_chain_starts(tokens, floor, from, link, before);
    expr_takes_a_token(tokens, binary_at(kind_in(tokens, link))->Some_0.2, link + 1, end, right);
    assert(binary_at(kind_in(tokens, link)) is Some);
}

/// A chain goes on by `.name` where no `(` comes after the name: a field, or where the text says `_n`, a tuple's item.
proof fn field_linked<'t>(tokens: Seq<Token>, floor: Binding, from: int, dot: int, before: Expr<'t>, name: QualifiedName<'t>, kind: ExprKind<'t>)
    requires
        expr_chain_reads(tokens, floor, from, dot, before),
        kind_in(tokens, dot) == TokenKind::Dot,
        after_dot_reads(tokens, dot + 1, name),
        kind_in(tokens, qualified_end(dot + 1, name)) != TokenKind::LeftParen,
        kind == (ExprKind::Field { record: Box::new(before), field: name })
            || name.rest@.len() == 0 && (kind matches ExprKind::TupleItem { tuple, item: _ } && *tuple == before),
    ensures
        chain_to(tokens, floor, from, qualified_end(dot + 1, name), kind),
{
    let end = qualified_end(dot + 1, name);
    expr_chain_starts(tokens, floor, from, dot, before);
    if !operator_word(kind_in(tokens, dot + 1)) {
        qualified_name_well_bracketed(tokens, dot + 1, name);
    }
    assert(kind_in(tokens, dot) == TokenKind::Dot);
    if kind is TupleItem {
        assert(end - 2 == dot);
        assert(after_dot_reads(tokens, end - 1, name));
    }
    assert(expr_chain_reads(tokens, floor, from, end, Expr { kind, span: span_over(tokens, from, end) }));
}

/// A chain goes on by `.name(...)`: a call of that operator on what comes before the dot.
proof fn method_linked<'t>(tokens: Seq<Token>, floor: Binding, from: int, dot: int, end: int, before: Expr<'t>, name: QualifiedName<'t>, kind: ExprKind<'t>)
    requires
        expr_chain_reads(tokens, floor, from, dot, before),
        kind_in(tokens, dot) == TokenKind::Dot,
        after_dot_reads(tokens, dot + 1, name),
        kind_in(tokens, qualified_end(dot + 1, name)) == TokenKind::LeftParen,
        kind_in(tokens, end - 1) == TokenKind::RightParen,
        kind matches ExprKind::MethodCall { receiver, operator, arguments } && *receiver == before && operator == name
            && (arguments@.len() == 0 && end == qualified_end(dot + 1, name) + 2
                || arguments@.len() > 0 && exprs_listed(tokens, qualified_end(dot + 1, name), end - 1, arguments@, false)),
    ensures
        chain_to(tokens, floor, from, end, kind),
{
    hide(let_reads);
    let open = qualified_end(dot + 1, name);
    expr_chain_starts(tokens, floor, from, dot, before);
    match kind {
        ExprKind::MethodCall { receiver: _, operator: _, arguments } => {
            if arguments@.len() > 0 {
                assert(open < end - 1);
            }
        },
        _ => {},
    }
    assert(kind_in(tokens, dot) == TokenKind::Dot);
}

/// A chain goes on by `[e]` at a `[` that indexes.
proof fn index_linked<'t>(tokens: Seq<Token>, floor: Binding, from: int, open: int, end: int, before: Expr<'t>, index: Expr<'t>, kind: ExprKind<'t>)
    requires
        expr_chain_reads(tokens, floor, from, open, before),
        indexes_at(tokens, open),
        expr_reads(tokens, Binding::Any, open + 1, end - 1, index),
        kind_in(tokens, end - 1) == TokenKind::RightBracket,
        kind matches ExprKind::Index { list, index: at } && *list == before && *at == index,
    ensures
        chain_to(tokens, floor, from, end, kind),
{
    expr_chain_starts(tokens, floor, from, open, before);
    expr_takes_a_token(tokens, Binding::Any, open + 1, end - 1, index);
    assert(indexes_at(tokens, open));
}
@*/

/*@
// ---- expressions where no body is owed: blocks, if, braces, records, lambdas and assignments ----
//
// Past the forms above, the parser decides these by the tokens alone too where no body is owed: a block of `and`, `or`,
// `all` or `any`, `'{' expr (',' expr)* ','? '}'`; `if (a) b else c`, its else-ifs flattened; what a `{` opens, a record
// where a `...` or a name and a `:` come after it, and else one expression in braces; a lambda, `_ => e`, `x => e`,
// `(a, b) => e`, and `((a, b)) => e` where the inner `(` holds a comma; and an assignment `x' = e`. A `(` that binders
// alone fill, with a `=>` after its `)`, opens a lambda; any other is read as a parenthesis even where a `=>` comes
// after it, and the expression stops there. Only where `match` or a word a definition opens with stands does the
// parser read again, so a stretch with neither is decided: there what it reads is the reading these say, and the only
// one.

/// A token where the parser may read again: `match`, and a word a definition opens with.
spec fn reads_again_at(kind: TokenKind) -> bool {
    kind == TokenKind::Match || definition_word(kind)
}

/// The tokens from `start` to `end`, `end` included, hold neither, so the parser decides by the tokens alone.
spec fn decided_stretch(tokens: Seq<Token>, start: int, end: int) -> bool {
    forall|at: int| start <= at <= end ==> #[trigger] decided_at(tokens, at)
}

/// The parser does not read again at `at`: a term of its own, as `plain_at` is.
spec fn decided_at(tokens: Seq<Token>, at: int) -> bool {
    !reads_again_at(kind_in(tokens, at))
}

/// A word a block opens with: `and`, `or`, `all` or `any`.
spec fn block_word(kind: TokenKind) -> bool {
    kind == TokenKind::And || kind == TokenKind::Or || kind == TokenKind::All || kind == TokenKind::Any
}

/// A word that opens a block here: `all` or `any`, or `and` or `or` with a `{` right after it.
spec fn block_word_at(tokens: Seq<Token>, start: int) -> bool {
    ||| kind_in(tokens, start) == TokenKind::All
    ||| kind_in(tokens, start) == TokenKind::Any
    ||| (kind_in(tokens, start) == TokenKind::And || kind_in(tokens, start) == TokenKind::Or)
        && kind_in(tokens, start + 1) == TokenKind::LeftBrace
}

/// What a block of `word` holds after its `{` at `open`: `expr (',' expr)* ','?`, and the `}` at `end - 1`.
spec fn block_after_brace(tokens: Seq<Token>, word: TokenKind, open: int, end: int, kind: ExprKind) -> bool
    decreases end - open, 0nat,
{
    open + 1 < end && kind_in(tokens, end - 1) == TokenKind::RightBrace && match kind {
        ExprKind::AndBlock(items) => word == TokenKind::And && exprs_listed(tokens, open, end - 1, items@, true),
        ExprKind::OrBlock(items) => word == TokenKind::Or && exprs_listed(tokens, open, end - 1, items@, true),
        ExprKind::All(items) => word == TokenKind::All && exprs_listed(tokens, open, end - 1, items@, true),
        ExprKind::Any(items) => word == TokenKind::Any && exprs_listed(tokens, open, end - 1, items@, true),
        _ => false,
    }
}

/// `'and' '{' expr (',' expr)* ','? '}'`, and the same for `or`, `all` and `any`, from the word at `start`.
spec fn block_reads(tokens: Seq<Token>, start: int, end: int, kind: ExprKind) -> bool
    decreases end - start, 1nat,
{
    0 <= start && start + 1 < end && kind_in(tokens, start + 1) == TokenKind::LeftBrace
        && block_after_brace(tokens, kind_in(tokens, start), start + 1, end, kind)
}

// Each `exists` below triggers on one of these, which nothing else names, and not on `kind_in`: a choice made from it
// would otherwise match every token its own body names next, and the prover would read on token after token.

/// The `)` after an `if`'s condition is at `at`.
spec fn condition_closes_at(tokens: Seq<Token>, at: int) -> bool {
    kind_in(tokens, at) == TokenKind::RightParen
}

/// The next of an `if`'s branches starts at `at`.
spec fn branch_at(tokens: Seq<Token>, at: int) -> bool {
    kind_in(tokens, at) == TokenKind::If
}

/// What comes after an `if`'s last `else` starts at `at`, with no `if`.
spec fn branches_end_at(tokens: Seq<Token>, at: int) -> bool {
    kind_in(tokens, at) != TokenKind::If
}

/// A comma between a record's elements is at `at`.
spec fn element_comma_at(tokens: Seq<Token>, at: int) -> bool {
    kind_in(tokens, at) == TokenKind::Comma
}

/// `'if' '(' expr ')' expr 'else'` from `start` to `end`, the token after the `else`, each part asked for anything.
spec fn if_branch_reads(tokens: Seq<Token>, start: int, end: int, branch: IfBranch) -> bool
    decreases end - start, 0nat,
{
    kind_in(tokens, start) == TokenKind::If && kind_in(tokens, start + 1) == TokenKind::LeftParen
        && kind_in(tokens, end - 1) == TokenKind::Else
        && exists|close: int| start + 2 < close < end - 1 && #[trigger] condition_closes_at(tokens, close)
            && expr_reads(tokens, Binding::Any, start + 2, close, branch.condition)
            && expr_reads(tokens, Binding::Any, close + 1, end - 1, branch.then)
}

/// Branches one after another from `start` to `end`, the token after the last `else`.
spec fn if_branches_between(tokens: Seq<Token>, start: int, end: int, branches: Seq<IfBranch>) -> bool
    decreases end - start, 1nat,
{
    if branches.len() == 0 || !(start < end) {
        false
    } else if branches.len() == 1 {
        if_branch_reads(tokens, start, end, branches[0])
    } else {
        exists|next: int| start < next < end && #[trigger] branch_at(tokens, next)
            && if_branches_between(tokens, start, next, branches.drop_last())
            && if_branch_reads(tokens, next, end, branches.last())
    }
}

/// `if (a) b else if (c) d else e`, the else-ifs flattened: branches up to an `else` with no `if` after it, and what is
/// read after that `else`, asked for anything.
spec fn if_reads(tokens: Seq<Token>, start: int, end: int, kind: ExprKind) -> bool
    decreases end - start, 1nat,
{
    match kind {
        ExprKind::If { branches, otherwise } => exists|after: int| start < after < end
            && #[trigger] branches_end_at(tokens, after)
            && if_branches_between(tokens, start, after, branches@)
            && expr_reads(tokens, Binding::Any, after, end, *otherwise),
        _ => false,
    }
}

/// What a `{` at `open` opens is a record: a `...` after it, or a binder that is no `_` with a `:` after it.
spec fn record_opens(tokens: Seq<Token>, open: int) -> bool {
    ||| kind_in(tokens, open + 1) == TokenKind::Spread
    ||| kind_in(tokens, open + 1) != TokenKind::Hole && (binder_ends_at(tokens, open + 1) matches Some(end)
        && kind_in(tokens, end) == TokenKind::Colon)
}

/// One element of a record from `start` to `end`: `'...' expr`, which has no label, or `name ':' expr`, the name read
/// as a qualified one as far as its `::`s go, whose first part is the label; the value asked for anything.
spec fn record_item_reads(tokens: Seq<Token>, start: int, end: int, label: Option<Name>, value: Expr) -> bool
    decreases end - start, 0nat,
{
    start < end && match label {
        None => kind_in(tokens, start) == TokenKind::Spread && expr_reads(tokens, Binding::Any, start + 1, end, value),
        Some(label) => identifier_reads(tokens, start, label) && start < name_pairs_end(tokens, start + 1)
            && name_pairs_end(tokens, start + 1) < end
            && kind_in(tokens, name_pairs_end(tokens, start + 1)) == TokenKind::Colon
            && expr_reads(tokens, Binding::Any, name_pairs_end(tokens, start + 1) + 1, end, value),
    }
}

/// Elements of a record with commas between them from `start` to `end`, each with its label or none, and its value.
spec fn record_items_between(tokens: Seq<Token>, start: int, end: int, labels: Seq<Option<Name>>, values: Seq<Expr>) -> bool
    decreases end - start, 1nat,
{
    if labels.len() == 0 || labels.len() != values.len() || !(start < end) {
        false
    } else if labels.len() == 1 {
        record_item_reads(tokens, start, end, labels[0], values[0])
    } else {
        exists|comma: int| start < comma < end && #[trigger] element_comma_at(tokens, comma)
            && record_items_between(tokens, start, comma, labels.drop_last(), values.drop_last())
            && record_item_reads(tokens, comma + 1, end, labels.last(), values.last())
    }
}

/// Between the `{` at `open` and the `}` at `close`: elements with commas between them, and perhaps one after the last.
spec fn record_items_listed(tokens: Seq<Token>, open: int, close: int, labels: Seq<Option<Name>>, values: Seq<Expr>) -> bool
    decreases close - open, 2nat,
{
    ||| open < close && record_items_between(tokens, open + 1, close, labels, values)
    ||| open + 1 < close && kind_in(tokens, close - 1) == TokenKind::Comma
        && record_items_between(tokens, open + 1, close - 1, labels, values)
}

/// A record's spread: the value of its last `...`, if it has one.
spec fn spread_of<'t>(labels: Seq<Option<Name<'t>>>, values: Seq<Expr<'t>>) -> Option<Box<Expr<'t>>>
    decreases labels.len(),
{
    if labels.len() == 0 || values.len() == 0 {
        None
    } else if labels.last() is None {
        Some(Box::new(values.last()))
    } else {
        spread_of(labels.drop_last(), values.drop_last())
    }
}

/// A record's fields: its labelled elements, in order.
spec fn fields_of<'t>(labels: Seq<Option<Name<'t>>>, values: Seq<Expr<'t>>) -> Seq<RecordField<'t>>
    decreases labels.len(),
{
    if labels.len() == 0 || values.len() == 0 {
        Seq::empty()
    } else {
        match labels.last() {
            Some(label) => fields_of(labels.drop_last(), values.drop_last()).push(RecordField { label, value: values.last() }),
            None => fields_of(labels.drop_last(), values.drop_last()),
        }
    }
}

/// The tree of a record's elements: the value of its last `...`, and its labelled elements in order.
spec fn record_built(labels: Seq<Option<Name>>, values: Seq<Expr>, spread: Option<Box<Expr>>, fields: Seq<RecordField>) -> bool {
    spread == spread_of(labels, values) && fields == fields_of(labels, values)
}

/// A record from the `{` at `start`, its elements up to the `}` at `end - 1`. The tree keeps the value of the last
/// `...` and the labelled elements in order.
spec fn record_reads(tokens: Seq<Token>, start: int, end: int, kind: ExprKind) -> bool
    decreases end - start, 0nat,
{
    0 <= start && start + 1 < end - 1 && kind_in(tokens, end - 1) == TokenKind::RightBrace && match kind {
        ExprKind::Record { spread, fields } => exists|labels: Seq<Option<Name>>, values: Seq<Expr>|
            #[trigger] record_built(labels, values, spread, fields@)
            && record_items_listed(tokens, start, end - 1, labels, values),
        _ => false,
    }
}

/// A record read from its elements and the tree they make.
proof fn record_read<'t>(tokens: Seq<Token>, start: int, end: int, labels: Seq<Option<Name<'t>>>, values: Seq<Expr<'t>>,
    kind: ExprKind<'t>)
    requires
        0 <= start,
        start + 1 < end - 1,
        kind_in(tokens, end - 1) == TokenKind::RightBrace,
        record_items_listed(tokens, start, end - 1, labels, values),
        kind matches ExprKind::Record { spread, fields } && record_built(labels, values, spread, fields@),
    ensures
        record_reads(tokens, start, end, kind),
{
}

/// What a `{` at `start` opens: a record where one opens, and else one expression in braces, which is that expression.
spec fn braced_reads(tokens: Seq<Token>, start: int, end: int, kind: ExprKind) -> bool
    decreases end - start, 1nat,
{
    ||| record_opens(tokens, start) && record_reads(tokens, start, end, kind)
    ||| !record_opens(tokens, start) && 0 <= start && start + 1 < end && kind_in(tokens, end - 1) == TokenKind::RightBrace
        && expr_reads(tokens, Binding::Any, start + 1, end - 1, Expr { kind, span: span_over(tokens, start + 1, end - 1) })
}

/// A binder from `at` to `end`: `_`, or a name read as a qualified one as far as its `::`s go.
spec fn binder_reads(tokens: Seq<Token>, at: int, end: int, binder: Binder) -> bool {
    match binder {
        Binder::Hole(span) => 0 <= at < tokens.len() && tokens[at].kind == TokenKind::Hole && span == span_of(tokens[at])
            && end == at + 1,
        Binder::Named(name) => the_qualified_name(tokens, at, name) && end == qualified_end(at, name),
    }
}

/// That reading, as `items_until` is given it.
spec fn binder_items<'t>() -> spec_fn(Seq<Token>, int, int, Binder<'t>) -> bool {
    |tokens: Seq<Token>, start: int, end: int, binder: Binder<'t>| binder_reads(tokens, start, end, binder)
}

/// Two binders are the same parts of the file.
spec fn same_binder(one: Binder, other: Binder) -> bool {
    match (one, other) {
        (Binder::Hole(a), Binder::Hole(b)) => a == b,
        (Binder::Named(a), Binder::Named(b)) => same_qualified_name(a, b),
        _ => false,
    }
}

/// As many binders on each side, alike one by one.
spec fn same_binders(one: Seq<Binder>, other: Seq<Binder>) -> bool {
    one.len() == other.len() && forall|item: int| 0 <= item < one.len() ==> same_binder(#[trigger] one[item], other[item])
}

/// Two patterns a `val` takes apart are the same but for the text of their names.
spec fn same_pattern(one: Pattern, other: Pattern) -> bool {
    match (one, other) {
        (Pattern::Tuple(x), Pattern::Tuple(y)) => same_binders(x@, y@),
        (Pattern::Record(x), Pattern::Record(y)) => x@.len() == y@.len()
            && forall|item: int| 0 <= item < x@.len() ==> (#[trigger] x@[item]).span == y@[item].span,
        _ => false,
    }
}

/// Two signatures are the same but for the text of their names.
spec fn same_signature(one: Signature, other: Signature) -> bool {
    match (one, other) {
        (Signature::Plain { parameters: x, annotation: a }, Signature::Plain { parameters: y, annotation: b }) =>
            same_binders(x@, y@) && match (a, b) {
                (Some(s), Some(t)) => same_type(s, t),
                (None, None) => true,
                _ => false,
            },
        (Signature::Annotated { parameters: x, result: s }, Signature::Annotated { parameters: y, result: t }) =>
            x@.len() == y@.len() && same_type(s, t) && forall|item: int| 0 <= item < x@.len()
                ==> same_binder((#[trigger] x@[item]).binder, y@[item].binder)
                && same_type(x@[item].annotation, y@[item].annotation),
        _ => false,
    }
}

/// Binders with commas between them from `at`, the last ending at `close`: `binder (',' binder)*`.
spec fn binders_close_at(tokens: Seq<Token>, at: int, close: int) -> bool
    decreases close - at,
{
    match binder_ends_at(tokens, at) {
        Some(end) => at < end <= close && (end == close
            || kind_in(tokens, end) == TokenKind::Comma && binders_close_at(tokens, end + 1, close)),
        None => false,
    }
}

/// A lambda's parameters stand in the `(` at `open`: binders fill it up to a `)` with a `=>` after it.
spec fn lambda_opens_at(tokens: Seq<Token>, open: int) -> bool {
    exists|close: int| kind_in(tokens, close) == TokenKind::RightParen && #[trigger] binders_close_at(tokens, open + 1, close)
        && kind_in(tokens, close + 1) == TokenKind::FatArrow
}

/// A tuple lambda's parameters stand in the `(` at `open`: a `(` right after it, holding a comma, that binders fill up
/// to a `)`, then the `)` of the first and a `=>`.
spec fn tuple_lambda_opens_at(tokens: Seq<Token>, open: int) -> bool {
    kind_in(tokens, open + 1) == TokenKind::LeftParen && tokens[open + 1].group.commas > 0
        && exists|close: int| kind_in(tokens, close) == TokenKind::RightParen && #[trigger] binders_close_at(tokens, open + 2, close)
            && kind_in(tokens, close + 1) == TokenKind::RightParen && kind_in(tokens, close + 2) == TokenKind::FatArrow
}

/// No lambda opens at the `(` at `open`.
spec fn opens_no_lambda(tokens: Seq<Token>, open: int) -> bool {
    !lambda_opens_at(tokens, open) && !tuple_lambda_opens_at(tokens, open)
}

/// What a `(` at `start` opens where a `=>` comes after its `)`: the forms `parenthesized_expr_reads` reads where none
/// does, and the expression stops at the `=>`.
spec fn paren_before_arrow(tokens: Seq<Token>, start: int, end: int, kind: ExprKind) -> bool
    decreases end - start, 0nat,
{
    0 <= start && start + 1 < end && kind_in(tokens, end - 1) == TokenKind::RightParen
        && kind_in(tokens, end) == TokenKind::FatArrow && {
        ||| kind is Unit && end == start + 2
        ||| kind matches ExprKind::Tuple(items) && items@.len() >= 2 && exprs_listed(tokens, start, end - 1, items@, true)
        ||| expr_reads(tokens, Binding::Any, start + 1, end - 1, Expr { kind, span: span_over(tokens, start + 1, end - 1) })
    }
}

/// `'(' binder (',' binder)* ')' '=>' expr` from the `(` at `start`, and `'(' '(' binder (',' binder)+ ')' ')' '=>'
/// expr`, whose inner `(` holds a comma; each body asked for anything.
spec fn lambda_in_parens_reads(tokens: Seq<Token>, start: int, end: int, kind: ExprKind) -> bool
    decreases end - start, 1nat,
{
    0 <= start && match kind {
        ExprKind::Lambda { parameters, body } => exists|close: int| start < close
            && kind_in(tokens, close) == TokenKind::RightParen
            && #[trigger] comma_list(binder_items(), tokens, start + 1, close, parameters@)
            && kind_in(tokens, close + 1) == TokenKind::FatArrow && close + 2 < end
            && expr_reads(tokens, Binding::Any, close + 2, end, *body),
        ExprKind::TupleLambda { parameters, body } => kind_in(tokens, start + 1) == TokenKind::LeftParen
            && tokens[start + 1].group.commas > 0 && exists|close: int| start + 1 < close
            && kind_in(tokens, close) == TokenKind::RightParen
            && #[trigger] comma_list(binder_items(), tokens, start + 2, close, parameters@)
            && kind_in(tokens, close + 1) == TokenKind::RightParen && kind_in(tokens, close + 2) == TokenKind::FatArrow
            && close + 3 < end && expr_reads(tokens, Binding::Any, close + 3, end, *body),
        _ => false,
    }
}

/// A lambda read from its parameters, the `)` closing them and its body.
proof fn lambda_read<'t>(tokens: Seq<Token>, start: int, close: int, end: int, kind: ExprKind<'t>)
    requires
        0 <= start < close,
        kind_in(tokens, close) == TokenKind::RightParen,
        kind_in(tokens, close + 1) == TokenKind::FatArrow,
        close + 2 < end,
        kind matches ExprKind::Lambda { parameters, body } && comma_list(binder_items(), tokens, start + 1, close, parameters@)
            && expr_reads(tokens, Binding::Any, close + 2, end, *body),
    ensures
        lambda_in_parens_reads(tokens, start, end, kind),
{
}

/// A tuple lambda read from its parameters, the two `)` after them and its body.
proof fn tuple_lambda_read<'t>(tokens: Seq<Token>, start: int, close: int, end: int, kind: ExprKind<'t>)
    requires
        0 <= start,
        start + 1 < close,
        kind_in(tokens, start + 1) == TokenKind::LeftParen,
        tokens[start + 1].group.commas > 0,
        kind_in(tokens, close) == TokenKind::RightParen,
        kind_in(tokens, close + 1) == TokenKind::RightParen,
        kind_in(tokens, close + 2) == TokenKind::FatArrow,
        close + 3 < end,
        kind matches ExprKind::TupleLambda { parameters, body } && comma_list(binder_items(), tokens, start + 2, close,
            parameters@) && expr_reads(tokens, Binding::Any, close + 3, end, *body),
    ensures
        lambda_in_parens_reads(tokens, start, end, kind),
{
}

/// `_ => expr` from the `_` at `start`, the body asked for anything.
spec fn hole_lambda_reads(tokens: Seq<Token>, start: int, end: int, kind: ExprKind) -> bool
    decreases end - start, 1nat,
{
    0 <= start < tokens.len() && start + 2 < end && kind_in(tokens, start) == TokenKind::Hole
        && kind_in(tokens, start + 1) == TokenKind::FatArrow && match kind {
        ExprKind::Lambda { parameters, body } => parameters@.len() == 1
            && parameters@[0] == Binder::Hole(span_of(tokens[start]))
            && expr_reads(tokens, Binding::Any, start + 2, end, *body),
        _ => false,
    }
}

// ---- one reading of these ----

/// The name a form that starts with one starts with.
spec fn named_head(kind: ExprKind) -> QualifiedName {
    match kind {
        ExprKind::Name(name) => name,
        ExprKind::Call { operator, arguments: _ } => operator,
        ExprKind::Lambda { parameters, body: _ } => parameters@[0]->Named_0,
        ExprKind::Assign { variable, value: _ } => variable,
        _ => arbitrary(),
    }
}

/// What starts with a name reads one way where a lambda or an assignment is among the readings: the token after the
/// name says which form it is.
proof fn named_forms_alike(tokens: Seq<Token>, start: int, end1: int, one: Expr, end2: int, other: Expr)
    requires
        one.span == span_over(tokens, start, end1),
        other.span == span_over(tokens, start, end2),
        named_expr_reads(tokens, start, end1, one.kind),
        named_expr_reads(tokens, start, end2, other.kind),
        one.kind is Lambda || one.kind is Assign || other.kind is Lambda || other.kind is Assign,
    ensures
        end1 == end2,
        same_expr(one, other),
    decreases tokens.len() - start, 6int, 0int,
{
    let a = named_head(one.kind);
    let b = named_head(other.kind);
    assert(the_qualified_name(tokens, start, a));
    assert(the_qualified_name(tokens, start, b));
    names_alike(tokens, start, a, b);
    match (one.kind, other.kind) {
        (ExprKind::Lambda { parameters: x, body: p }, ExprKind::Lambda { parameters: y, body: q }) => {
            assert(expr_reads(tokens, Binding::Any, qualified_end(start, a) + 1, end1, *p));
            assert(expr_reads(tokens, Binding::Any, qualified_end(start, a) + 1, end2, *q));
            one_expr(tokens, Binding::Any, qualified_end(start, a) + 1, end1, *p, end2, *q);
            assert(same_binder(x@[0], y@[0]));
            assert(same_binders(x@, y@));
        },
        (ExprKind::Assign { variable: _, value: p }, ExprKind::Assign { variable: _, value: q }) => {
            one_expr(tokens, Binding::Comparison, qualified_end(start, a) + 2, end1, *p, end2, *q);
        },
        (ExprKind::Lambda { parameters: _, body: _ }, _) => {
            assert(kind_in(tokens, qualified_end(start, a)) == TokenKind::FatArrow);
        },
        (_, ExprKind::Lambda { parameters: _, body: _ }) => {
            assert(kind_in(tokens, qualified_end(start, b)) == TokenKind::FatArrow);
        },
        (ExprKind::Assign { variable: _, value: _ }, _) => {
            assert(kind_in(tokens, qualified_end(start, a)) == TokenKind::Prime);
        },
        (_, ExprKind::Assign { variable: _, value: _ }) => {
            assert(kind_in(tokens, qualified_end(start, b)) == TokenKind::Prime);
        },
        _ => {},
    }
}

/// Expressions listed from one `{`, each list closed by a `}`: they close at one `}` and are alike, item by item.
proof fn exprs_brace_alike(tokens: Seq<Token>, open: int, close1: int, items1: Seq<Expr>, close2: int, items2: Seq<Expr>)
    requires
        exprs_listed(tokens, open, close1, items1, true),
        exprs_listed(tokens, open, close2, items2, true),
        kind_in(tokens, close1) == TokenKind::RightBrace,
        kind_in(tokens, close2) == TokenKind::RightBrace,
    ensures
        close1 == close2,
        items1.len() == items2.len(),
        forall|item: int| 0 <= item < items1.len() ==> same_expr(#[trigger] items1[item], items2[item]),
    decreases tokens.len() - open, 5int, 0int,
{
    hide(let_reads);
    let end1 = if exprs_between(tokens, open + 1, close1, items1) { close1 } else { close1 - 1 };
    let end2 = if exprs_between(tokens, open + 1, close2, items2) { close2 } else { close2 - 1 };
    assert(exprs_between(tokens, open + 1, end1, items1));
    assert(exprs_between(tokens, open + 1, end2, items2));
    if items1.len() <= items2.len() {
        let stop = exprs_take(tokens, open + 1, end2, items2, items1.len() as int);
        exprs_same(tokens, open + 1, end1, items1, stop, items2.take(items1.len() as int));
        if items1.len() == items2.len() {
            assert(items2.take(items1.len() as int) =~= items2);
        }
    } else {
        let stop = exprs_take(tokens, open + 1, end1, items1, items2.len() as int);
        exprs_same(tokens, open + 1, end2, items2, stop, items1.take(items2.len() as int));
    }
}

/// A block reads one way: its word, and its items between the braces.
proof fn block_alike(tokens: Seq<Token>, start: int, end1: int, one: Expr, end2: int, other: Expr)
    requires
        one.span == span_over(tokens, start, end1),
        other.span == span_over(tokens, start, end2),
        block_reads(tokens, start, end1, one.kind),
        block_reads(tokens, start, end2, other.kind),
    ensures
        end1 == end2,
        same_expr(one, other),
    decreases tokens.len() - start, 7int, 0int,
{
    assert(block_after_brace(tokens, kind_in(tokens, start), start + 1, end1, one.kind));
    assert(block_after_brace(tokens, kind_in(tokens, start), start + 1, end2, other.kind));
    match (one.kind, other.kind) {
        (ExprKind::AndBlock(x), ExprKind::AndBlock(y)) => exprs_brace_alike(tokens, start + 1, end1 - 1, x@, end2 - 1, y@),
        (ExprKind::OrBlock(x), ExprKind::OrBlock(y)) => exprs_brace_alike(tokens, start + 1, end1 - 1, x@, end2 - 1, y@),
        (ExprKind::All(x), ExprKind::All(y)) => exprs_brace_alike(tokens, start + 1, end1 - 1, x@, end2 - 1, y@),
        (ExprKind::Any(x), ExprKind::Any(y)) => exprs_brace_alike(tokens, start + 1, end1 - 1, x@, end2 - 1, y@),
        _ => {},
    }
}

/// Two branches are alike: their conditions, and what each gives.
spec fn same_branch(one: IfBranch, other: IfBranch) -> bool {
    same_expr(one.condition, other.condition) && same_expr(one.then, other.then)
}

/// An `if` branch reads one way.
proof fn branch_alike(tokens: Seq<Token>, start: int, end1: int, one: IfBranch, end2: int, other: IfBranch)
    requires
        if_branch_reads(tokens, start, end1, one),
        if_branch_reads(tokens, start, end2, other),
    ensures
        end1 == end2,
        same_branch(one, other),
    decreases tokens.len() - start, 5int, 0int,
{
    let close1 = choose|close: int| start + 2 < close < end1 - 1 && #[trigger] condition_closes_at(tokens, close)
        && expr_reads(tokens, Binding::Any, start + 2, close, one.condition)
        && expr_reads(tokens, Binding::Any, close + 1, end1 - 1, one.then);
    let close2 = choose|close: int| start + 2 < close < end2 - 1 && #[trigger] condition_closes_at(tokens, close)
        && expr_reads(tokens, Binding::Any, start + 2, close, other.condition)
        && expr_reads(tokens, Binding::Any, close + 1, end2 - 1, other.then);
    one_expr(tokens, Binding::Any, start + 2, close1, one.condition, close2, other.condition);
    one_expr(tokens, Binding::Any, close1 + 1, end1 - 1, one.then, end2 - 1, other.then);
}

/// The first of some branches, as many as `count`, and where more come after them, an `if`.
proof fn branches_take(tokens: Seq<Token>, start: int, end: int, branches: Seq<IfBranch>, count: int) -> (stop: int)
    requires
        if_branches_between(tokens, start, end, branches),
        1 <= count <= branches.len(),
    ensures
        if_branches_between(tokens, start, stop, branches.take(count)),
        count == branches.len() ==> stop == end,
        count < branches.len() ==> start < stop < end && kind_in(tokens, stop) == TokenKind::If,
    decreases branches.len(),
{
    if count == branches.len() {
        assert(branches.take(count) =~= branches);
        end
    } else {
        let next = choose|next: int| start < next < end && #[trigger] branch_at(tokens, next)
            && if_branches_between(tokens, start, next, branches.drop_last())
            && if_branch_reads(tokens, next, end, branches.last());
        if count == branches.len() - 1 {
            assert(branches.take(count) =~= branches.drop_last());
            next
        } else {
            let stop = branches_take(tokens, start, next, branches.drop_last(), count);
            assert(branches.drop_last().take(count) =~= branches.take(count));
            stop
        }
    }
}

/// As many branches on each side, from one token: they end at one token and are alike, branch by branch.
proof fn branches_same(tokens: Seq<Token>, start: int, end1: int, branches1: Seq<IfBranch>, end2: int, branches2: Seq<IfBranch>)
    requires
        if_branches_between(tokens, start, end1, branches1),
        if_branches_between(tokens, start, end2, branches2),
        branches1.len() == branches2.len(),
    ensures
        end1 == end2,
        forall|item: int| 0 <= item < branches1.len() ==> #[trigger] same_branch(branches1[item], branches2[item]),
    decreases tokens.len() - start, 6int, branches1.len() as int,
{
    hide(let_reads);
    if branches1.len() == 1 {
        branch_alike(tokens, start, end1, branches1[0], end2, branches2[0]);
    } else {
        let next1 = choose|next: int| start < next < end1 && #[trigger] branch_at(tokens, next)
            && if_branches_between(tokens, start, next, branches1.drop_last())
            && if_branch_reads(tokens, next, end1, branches1.last());
        let next2 = choose|next: int| start < next < end2 && #[trigger] branch_at(tokens, next)
            && if_branches_between(tokens, start, next, branches2.drop_last())
            && if_branch_reads(tokens, next, end2, branches2.last());
        branches_same(tokens, start, next1, branches1.drop_last(), next2, branches2.drop_last());
        branch_alike(tokens, next1, end1, branches1.last(), end2, branches2.last());
        assert forall|item: int| 0 <= item < branches1.len() implies #[trigger] same_branch(branches1[item], branches2[item]) by {
            if item < branches1.len() - 1 {
                assert(branches1.drop_last()[item] == branches1[item]);
                assert(branches2.drop_last()[item] == branches2[item]);
                assert(same_branch(branches1.drop_last()[item], branches2.drop_last()[item]));
            }
        }
    }
}

/// An `if` reads one way: as many branches, alike, then what comes after the last `else`.
proof fn if_alike(tokens: Seq<Token>, start: int, end1: int, one: Expr, end2: int, other: Expr)
    requires
        one.span == span_over(tokens, start, end1),
        other.span == span_over(tokens, start, end2),
        if_reads(tokens, start, end1, one.kind),
        if_reads(tokens, start, end2, other.kind),
    ensures
        end1 == end2,
        same_expr(one, other),
    decreases tokens.len() - start, 7int, 0int,
{
    hide(let_reads);
    match (one.kind, other.kind) {
        (ExprKind::If { branches: x, otherwise: a }, ExprKind::If { branches: y, otherwise: b }) => {
            let after1 = choose|after: int| start < after < end1
                && #[trigger] branches_end_at(tokens, after)
                && if_branches_between(tokens, start, after, x@)
                && expr_reads(tokens, Binding::Any, after, end1, *a);
            let after2 = choose|after: int| start < after < end2
                && #[trigger] branches_end_at(tokens, after)
                && if_branches_between(tokens, start, after, y@)
                && expr_reads(tokens, Binding::Any, after, end2, *b);
            if x@.len() <= y@.len() {
                let stop = branches_take(tokens, start, after2, y@, x@.len() as int);
                branches_same(tokens, start, after1, x@, stop, y@.take(x@.len() as int));
                if x@.len() == y@.len() {
                    assert(y@.take(x@.len() as int) =~= y@);
                }
            } else {
                let stop = branches_take(tokens, start, after1, x@, y@.len() as int);
                branches_same(tokens, start, after2, y@, stop, x@.take(y@.len() as int));
            }
            one_expr(tokens, Binding::Any, after1, end1, *a, end2, *b);
            assert forall|item: int| 0 <= item < x@.len() implies same_expr((#[trigger] x@[item]).condition,
                y@[item].condition) && same_expr(x@[item].then, y@[item].then) by {
                if x@.len() == y@.len() {
                    assert(y@.take(x@.len() as int)[item] == y@[item]);
                    assert(same_branch(x@[item], y@.take(x@.len() as int)[item]));
                }
            }
        },
        _ => {},
    }
}

/// Two labels are the same parts of the file: none, or names at one token.
spec fn same_label(one: Option<Name>, other: Option<Name>) -> bool {
    one is None && other is None || one is Some && other is Some && one->Some_0.span == other->Some_0.span
}

/// A record's element starts with a `...` or a name, and takes a token.
proof fn record_item_starts(tokens: Seq<Token>, start: int, end: int, label: Option<Name>, value: Expr)
    requires
        record_item_reads(tokens, start, end, label, value),
    ensures
        start < end <= tokens.len(),
        kind_in(tokens, start) == TokenKind::Spread || name_kind(kind_in(tokens, start)) || reserved_kind(kind_in(tokens, start)),
{
    match label {
        None => expr_takes_a_token(tokens, Binding::Any, start + 1, end, value),
        Some(_) => expr_takes_a_token(tokens, Binding::Any, name_pairs_end(tokens, start + 1) + 1, end, value),
    }
}

/// A record's element reads one way.
proof fn record_item_alike(tokens: Seq<Token>, start: int, end1: int, one: Option<Name>, x: Expr, end2: int, other: Option<Name>, y: Expr)
    requires
        record_item_reads(tokens, start, end1, one, x),
        record_item_reads(tokens, start, end2, other, y),
    ensures
        end1 == end2,
        same_label(one, other),
        same_expr(x, y),
    decreases tokens.len() - start, 3int, 0int,
{
    match (one, other) {
        (None, None) => one_expr(tokens, Binding::Any, start + 1, end1, x, end2, y),
        (Some(a), Some(b)) => one_expr(tokens, Binding::Any, name_pairs_end(tokens, start + 1) + 1, end1, x, end2, y),
        _ => {},
    }
}

/// The first of some elements of a record, as many as `count`, and where more come after them, a comma and then a
/// `...` or a name.
proof fn record_items_take<'t>(tokens: Seq<Token>, start: int, end: int, labels: Seq<Option<Name<'t>>>, values: Seq<Expr<'t>>, count: int) -> (stop: int)
    requires
        record_items_between(tokens, start, end, labels, values),
        1 <= count <= labels.len(),
    ensures
        record_items_between(tokens, start, stop, labels.take(count), values.take(count)),
        count == labels.len() ==> stop == end,
        count < labels.len() ==> start < stop < end && kind_in(tokens, stop) == TokenKind::Comma
            && (kind_in(tokens, stop + 1) == TokenKind::Spread || name_kind(kind_in(tokens, stop + 1))
                || reserved_kind(kind_in(tokens, stop + 1))),
    decreases labels.len(),
{
    if count == labels.len() {
        assert(labels.take(count) =~= labels);
        assert(values.take(count) =~= values);
        end
    } else {
        let comma = choose|comma: int| start < comma < end && #[trigger] element_comma_at(tokens, comma)
            && record_items_between(tokens, start, comma, labels.drop_last(), values.drop_last())
            && record_item_reads(tokens, comma + 1, end, labels.last(), values.last());
        if count == labels.len() - 1 {
            assert(labels.take(count) =~= labels.drop_last());
            assert(values.take(count) =~= values.drop_last());
            record_item_starts(tokens, comma + 1, end, labels.last(), values.last());
            comma
        } else {
            let stop = record_items_take(tokens, start, comma, labels.drop_last(), values.drop_last(), count);
            assert(labels.drop_last().take(count) =~= labels.take(count));
            assert(values.drop_last().take(count) =~= values.take(count));
            stop
        }
    }
}

/// As many elements on each side, from one token: they end at one token and are alike, element by element.
proof fn record_items_same<'t>(tokens: Seq<Token>, start: int, end1: int, labels1: Seq<Option<Name<'t>>>, values1: Seq<Expr<'t>>,
    end2: int, labels2: Seq<Option<Name<'t>>>, values2: Seq<Expr<'t>>)
    requires
        record_items_between(tokens, start, end1, labels1, values1),
        record_items_between(tokens, start, end2, labels2, values2),
        labels1.len() == labels2.len(),
    ensures
        end1 == end2,
        forall|item: int| 0 <= item < labels1.len() ==> same_label(#[trigger] labels1[item], labels2[item])
            && same_expr(values1[item], values2[item]),
    decreases tokens.len() - start + 1, 4int, labels1.len() as int,
{
    hide(let_reads);
    hide(expr_reads);
    hide(same_expr);
    if labels1.len() == 1 {
        record_item_starts(tokens, start, end1, labels1[0], values1[0]);
        record_item_alike(tokens, start, end1, labels1[0], values1[0], end2, labels2[0], values2[0]);
    } else {
        let comma1 = choose|comma: int| start < comma < end1 && #[trigger] element_comma_at(tokens, comma)
            && record_items_between(tokens, start, comma, labels1.drop_last(), values1.drop_last())
            && record_item_reads(tokens, comma + 1, end1, labels1.last(), values1.last());
        let comma2 = choose|comma: int| start < comma < end2 && #[trigger] element_comma_at(tokens, comma)
            && record_items_between(tokens, start, comma, labels2.drop_last(), values2.drop_last())
            && record_item_reads(tokens, comma + 1, end2, labels2.last(), values2.last());
        record_items_same(tokens, start, comma1, labels1.drop_last(), values1.drop_last(), comma2, labels2.drop_last(),
            values2.drop_last());
        record_item_alike(tokens, comma1 + 1, end1, labels1.last(), values1.last(), end2, labels2.last(), values2.last());
        assert forall|item: int| 0 <= item < labels1.len() implies same_label(#[trigger] labels1[item], labels2[item])
            && same_expr(values1[item], values2[item]) by {
            if item < labels1.len() - 1 {
                assert(labels1.drop_last()[item] == labels1[item]);
                assert(labels2.drop_last()[item] == labels2[item]);
                assert(values1.drop_last()[item] == values1[item]);
                assert(values2.drop_last()[item] == values2[item]);
            }
        }
    }
}

/// A record's elements listed from one `{`, each list closed by a `}`: they close at one `}` and are alike.
proof fn record_listed_alike<'t>(tokens: Seq<Token>, open: int, close1: int, labels1: Seq<Option<Name<'t>>>, values1: Seq<Expr<'t>>,
    close2: int, labels2: Seq<Option<Name<'t>>>, values2: Seq<Expr<'t>>)
    requires
        record_items_listed(tokens, open, close1, labels1, values1),
        record_items_listed(tokens, open, close2, labels2, values2),
        kind_in(tokens, close1) == TokenKind::RightBrace,
        kind_in(tokens, close2) == TokenKind::RightBrace,
    ensures
        close1 == close2,
        labels1.len() == labels2.len(),
        labels1.len() == values1.len(),
        labels2.len() == values2.len(),
        forall|item: int| 0 <= item < labels1.len() ==> same_label(#[trigger] labels1[item], labels2[item])
            && same_expr(values1[item], values2[item]),
    decreases tokens.len() - open, 5int, 0int,
{
    hide(let_reads);
    hide(record_items_listed);
    hide(record_items_between);
    hide(expr_reads);
    hide(same_expr);
    let end1 = record_listed_end(tokens, open, close1, labels1, values1);
    let end2 = record_listed_end(tokens, open, close2, labels2, values2);
    record_counts_alike(tokens, open + 1, end1, close1, labels1, values1, end2, close2, labels2, values2);
    record_items_same(tokens, open + 1, end1, labels1, values1, end2, labels2, values2);
}

/// Where a record's elements listed after the `{` at `open` up to the `}` at `close` end: at the `}`, or at a comma just
/// before it.
proof fn record_listed_end<'t>(tokens: Seq<Token>, open: int, close: int, labels: Seq<Option<Name<'t>>>, values: Seq<Expr<'t>>)
    -> (end: int)
    requires
        record_items_listed(tokens, open, close, labels, values),
    ensures
        record_items_between(tokens, open + 1, end, labels, values),
        end == close || end + 1 == close && kind_in(tokens, end) == TokenKind::Comma,
        labels.len() == values.len(),
{
    if record_items_between(tokens, open + 1, close, labels, values) { close } else { close - 1 }
}

/// Two records' elements from one token, each ending at or one comma before a `}`, are as many: where one had fewer,
/// a comma and another element would come after them, where its own `}` is.
proof fn record_counts_alike<'t>(tokens: Seq<Token>, start: int, end1: int, close1: int, labels1: Seq<Option<Name<'t>>>,
    values1: Seq<Expr<'t>>, end2: int, close2: int, labels2: Seq<Option<Name<'t>>>, values2: Seq<Expr<'t>>)
    requires
        record_items_between(tokens, start, end1, labels1, values1),
        record_items_between(tokens, start, end2, labels2, values2),
        kind_in(tokens, close1) == TokenKind::RightBrace,
        kind_in(tokens, close2) == TokenKind::RightBrace,
        end1 == close1 || end1 + 1 == close1,
        end2 == close2 || end2 + 1 == close2,
    ensures
        labels1.len() == labels2.len(),
    decreases tokens.len() - start + 1, 4int, labels1.len() + labels2.len() + 1,
{
    hide(let_reads);
    hide(expr_reads);
    hide(same_expr);
    if labels1.len() < labels2.len() {
        let stop = record_items_take(tokens, start, end2, labels2, values2, labels1.len() as int);
        record_items_same(tokens, start, end1, labels1, values1, stop, labels2.take(labels1.len() as int),
            values2.take(labels1.len() as int));
        assert(end1 == stop && kind_in(tokens, stop) == TokenKind::Comma);
        assert(false);
    } else if labels2.len() < labels1.len() {
        let stop = record_items_take(tokens, start, end1, labels1, values1, labels2.len() as int);
        record_items_same(tokens, start, end2, labels2, values2, stop, labels1.take(labels2.len() as int),
            values1.take(labels2.len() as int));
        assert(end2 == stop && kind_in(tokens, stop) == TokenKind::Comma);
        assert(false);
    }
}

/// Alike elements make alike records: the same spread or none, and as many fields, alike one by one.
proof fn tree_alike<'t>(labels1: Seq<Option<Name<'t>>>, values1: Seq<Expr<'t>>, labels2: Seq<Option<Name<'t>>>, values2: Seq<Expr<'t>>)
    requires
        labels1.len() == values1.len(),
        labels2.len() == values2.len(),
        labels1.len() == labels2.len(),
        forall|item: int| 0 <= item < labels1.len() ==> same_label(#[trigger] labels1[item], labels2[item])
            && same_expr(values1[item], values2[item]),
    ensures
        spread_of(labels1, values1) is None && spread_of(labels2, values2) is None
            || spread_of(labels1, values1) is Some && spread_of(labels2, values2) is Some
                && same_expr(*spread_of(labels1, values1)->Some_0, *spread_of(labels2, values2)->Some_0),
        fields_of(labels1, values1).len() == fields_of(labels2, values2).len(),
        forall|item: int| 0 <= item < fields_of(labels1, values1).len()
            ==> (#[trigger] fields_of(labels1, values1)[item]).label.span == fields_of(labels2, values2)[item].label.span
                && same_expr(fields_of(labels1, values1)[item].value, fields_of(labels2, values2)[item].value),
    decreases labels1.len(),
{
    if labels1.len() > 0 {
        let last = labels1.len() - 1;
        assert(same_label(labels1[last], labels2[last]) && same_expr(values1[last], values2[last]));
        assert forall|item: int| 0 <= item < labels1.drop_last().len() implies same_label(#[trigger] labels1.drop_last()[item],
            labels2.drop_last()[item]) && same_expr(values1.drop_last()[item], values2.drop_last()[item]) by {
            assert(labels1.drop_last()[item] == labels1[item]);
            assert(labels2.drop_last()[item] == labels2[item]);
            assert(values1.drop_last()[item] == values1[item]);
            assert(values2.drop_last()[item] == values2[item]);
            assert(same_label(labels1[item], labels2[item]) && same_expr(values1[item], values2[item]));
        }
        tree_alike(labels1.drop_last(), values1.drop_last(), labels2.drop_last(), values2.drop_last());
        if labels1.last() is Some {
            let before1 = fields_of(labels1.drop_last(), values1.drop_last());
            let before2 = fields_of(labels2.drop_last(), values2.drop_last());
            assert forall|item: int| 0 <= item < fields_of(labels1, values1).len()
                implies (#[trigger] fields_of(labels1, values1)[item]).label.span == fields_of(labels2, values2)[item].label.span
                    && same_expr(fields_of(labels1, values1)[item].value, fields_of(labels2, values2)[item].value) by {
                if item < before1.len() {
                    assert(fields_of(labels1, values1)[item] == before1[item]);
                    assert(fields_of(labels2, values2)[item] == before2[item]);
                }
            }
        }
    }
}

/// What a `{` opens reads one way: a record where one opens, and else the expression in braces.
proof fn braced_alike(tokens: Seq<Token>, start: int, end1: int, one: Expr, end2: int, other: Expr)
    requires
        one.span == span_over(tokens, start, end1),
        other.span == span_over(tokens, start, end2),
        braced_reads(tokens, start, end1, one.kind),
        braced_reads(tokens, start, end2, other.kind),
    ensures
        end1 == end2,
        same_expr(one, other),
    decreases tokens.len() - start, 7int, 0int,
{
    hide(let_reads);
    hide(record_items_between);
    hide(record_item_reads);
    if record_opens(tokens, start) {
        assert(record_reads(tokens, start, end1, one.kind));
        assert(record_reads(tokens, start, end2, other.kind));
        match (one.kind, other.kind) {
            (ExprKind::Record { spread: s, fields: x }, ExprKind::Record { spread: t, fields: y }) => {
                let (labels1, values1) = choose|labels: Seq<Option<Name>>, values: Seq<Expr>|
                    #[trigger] record_built(labels, values, s, x@)
                    && record_items_listed(tokens, start, end1 - 1, labels, values);
                let (labels2, values2) = choose|labels: Seq<Option<Name>>, values: Seq<Expr>|
                    #[trigger] record_built(labels, values, t, y@)
                    && record_items_listed(tokens, start, end2 - 1, labels, values);
                record_listed_alike(tokens, start, end1 - 1, labels1, values1, end2 - 1, labels2, values2);
                tree_alike(labels1, values1, labels2, values2);
            },
            _ => {},
        }
    } else {
        let inner1 = Expr { kind: one.kind, span: span_over(tokens, start + 1, end1 - 1) };
        let inner2 = Expr { kind: other.kind, span: span_over(tokens, start + 1, end2 - 1) };
        one_expr(tokens, Binding::Any, start + 1, end1 - 1, inner1, end2 - 1, inner2);
        assert(same_expr(inner1, inner2));
    }
}

/// A binder read ends where `binder_ends_at` says, past its first token.
proof fn binder_ends(tokens: Seq<Token>, at: int, end: int, binder: Binder)
    requires
        binder_reads(tokens, at, end, binder),
    ensures
        binder_ends_at(tokens, at) == Some(end),
        at < end <= tokens.len(),
{
    match binder {
        Binder::Hole(_) => {},
        Binder::Named(name) => {
            pairs_reach(tokens, at, name, 0);
            qualified_name_well_bracketed(tokens, at, name);
            assert(identifier_reads(tokens, at, name.first));
        },
    }
}

/// The first of some items with commas between them, from where they start, and the rest after its comma. What reads
/// them is left as it is, so that a choice of the comma matches no token the items' readings name.
proof fn items_uncons<T>(reads: spec_fn(Seq<Token>, int, int, T) -> bool, tokens: Seq<Token>, at: int, close: int, items: Seq<T>) -> (end: int)
    requires
        comma_list(reads, tokens, at, close, items),
    ensures
        items.len() >= 1,
        reads(tokens, at, end, items[0]),
        items.len() == 1 ==> end == close,
        items.len() > 1 ==> kind_in(tokens, end) == TokenKind::Comma
            && comma_list(reads, tokens, end + 1, close, items.drop_first()),
    decreases items.len(),
{
    if items.len() == 1 {
        close
    } else {
        let comma = choose|comma: int| #[trigger] kind_in(tokens, comma) == TokenKind::Comma
            && comma_list(reads, tokens, at, comma, items.drop_last()) && reads(tokens, comma + 1, close, items.last());
        let end = items_uncons(reads, tokens, at, comma, items.drop_last());
        assert(items.drop_last()[0] == items[0]);
        if items.len() == 2 {
            assert(items.drop_first().len() == 1);
            assert(items.drop_first()[0] == items.last());
        } else {
            assert(items.drop_last().drop_first() =~= items.drop_first().drop_last());
            assert(items.drop_first().last() == items.last());
            assert(comma_list(reads, tokens, end + 1, comma, items.drop_first().drop_last()));
        }
        end
    }
}

/// Binders with commas between them up to `close` are as `binders_close_at` says.
proof fn binders_closed<'t>(tokens: Seq<Token>, at: int, close: int, binders: Seq<Binder<'t>>)
    requires
        comma_list(binder_items(), tokens, at, close, binders),
    ensures
        binders_close_at(tokens, at, close),
    decreases binders.len(),
{
    let end = items_uncons(binder_items(), tokens, at, close, binders);
    assert(binder_reads(tokens, at, end, binders[0]));
    binder_ends(tokens, at, end, binders[0]);
    if binders.len() > 1 {
        binders_closed(tokens, end + 1, close, binders.drop_first());
    }
}

/// A binder reads one way.
proof fn binder_alike(tokens: Seq<Token>, at: int, end1: int, one: Binder, end2: int, other: Binder)
    requires
        binder_reads(tokens, at, end1, one),
        binder_reads(tokens, at, end2, other),
    ensures
        end1 == end2,
        same_binder(one, other),
{
    match (one, other) {
        (Binder::Named(a), Binder::Named(b)) => names_alike(tokens, at, a, b),
        (Binder::Named(a), Binder::Hole(_)) => {
            assert(identifier_reads(tokens, at, a.first));
        },
        (Binder::Hole(_), Binder::Named(b)) => {
            assert(identifier_reads(tokens, at, b.first));
        },
        _ => {},
    }
}

/// Binders with commas between them from one token, each list closed by no comma, read one way.
proof fn binders_alike<'t>(tokens: Seq<Token>, at: int, close1: int, one: Seq<Binder<'t>>, close2: int, other: Seq<Binder<'t>>)
    requires
        comma_list(binder_items(), tokens, at, close1, one),
        comma_list(binder_items(), tokens, at, close2, other),
        kind_in(tokens, close1) != TokenKind::Comma,
        kind_in(tokens, close2) != TokenKind::Comma,
    ensures
        close1 == close2,
        same_binders(one, other),
    decreases one.len(),
{
    let end1 = items_uncons(binder_items(), tokens, at, close1, one);
    let end2 = items_uncons(binder_items(), tokens, at, close2, other);
    assert(binder_reads(tokens, at, end1, one[0]));
    assert(binder_reads(tokens, at, end2, other[0]));
    binder_alike(tokens, at, end1, one[0], end2, other[0]);
    if one.len() > 1 && other.len() > 1 {
        binders_alike(tokens, end1 + 1, close1, one.drop_first(), close2, other.drop_first());
        assert forall|item: int| 0 <= item < one.len() implies same_binder(#[trigger] one[item], other[item]) by {
            if item > 0 {
                assert(one.drop_first()[item - 1] == one[item]);
                assert(other.drop_first()[item - 1] == other[item]);
            }
        }
    } else {
        assert forall|item: int| 0 <= item < one.len() implies same_binder(#[trigger] one[item], other[item]) by {
        }
    }
}

/// A lambda read from a `(`: a lambda opens there, and its first token after the `(` starts a binder, or for a tuple
/// lambda is a `(`.
proof fn lambda_opens_seen(tokens: Seq<Token>, start: int, end: int, kind: ExprKind)
    requires
        lambda_in_parens_reads(tokens, start, end, kind),
    ensures
        !opens_no_lambda(tokens, start),
        kind is Lambda ==> binder_ends_at(tokens, start + 1) is Some,
        kind is TupleLambda ==> kind_in(tokens, start + 1) == TokenKind::LeftParen,
{
    match kind {
        ExprKind::Lambda { parameters, body } => {
            let close = choose|close: int| start < close
                && kind_in(tokens, close) == TokenKind::RightParen
                && #[trigger] comma_list(binder_items(), tokens, start + 1, close, parameters@)
                && kind_in(tokens, close + 1) == TokenKind::FatArrow && close + 2 < end
                && expr_reads(tokens, Binding::Any, close + 2, end, *body);
            binders_closed(tokens, start + 1, close, parameters@);
            assert(lambda_opens_at(tokens, start));
            let first = items_uncons(binder_items(), tokens, start + 1, close, parameters@);
            assert(binder_reads(tokens, start + 1, first, parameters@[0]));
            binder_ends(tokens, start + 1, first, parameters@[0]);
        },
        ExprKind::TupleLambda { parameters, body } => {
            let close = choose|close: int| start + 1 < close
                && kind_in(tokens, close) == TokenKind::RightParen
                && #[trigger] comma_list(binder_items(), tokens, start + 2, close, parameters@)
                && kind_in(tokens, close + 1) == TokenKind::RightParen && kind_in(tokens, close + 2) == TokenKind::FatArrow
                && close + 3 < end && expr_reads(tokens, Binding::Any, close + 3, end, *body);
            binders_closed(tokens, start + 2, close, parameters@);
            assert(tuple_lambda_opens_at(tokens, start));
        },
        _ => {},
    }
}

/// Lambdas read from one `(` read one way.
proof fn lambdas_alike(tokens: Seq<Token>, start: int, end1: int, one: Expr, end2: int, other: Expr)
    requires
        one.span == span_over(tokens, start, end1),
        other.span == span_over(tokens, start, end2),
        lambda_in_parens_reads(tokens, start, end1, one.kind),
        lambda_in_parens_reads(tokens, start, end2, other.kind),
    ensures
        end1 == end2,
        same_expr(one, other),
    decreases tokens.len() - start, 6int, 0int,
{
    lambda_opens_seen(tokens, start, end1, one.kind);
    lambda_opens_seen(tokens, start, end2, other.kind);
    match (one.kind, other.kind) {
        (ExprKind::Lambda { parameters: x, body: a }, ExprKind::Lambda { parameters: y, body: b }) => {
            let close1 = choose|close: int| start < close
                && kind_in(tokens, close) == TokenKind::RightParen
                && #[trigger] comma_list(binder_items(), tokens, start + 1, close, x@)
                && kind_in(tokens, close + 1) == TokenKind::FatArrow && close + 2 < end1
                && expr_reads(tokens, Binding::Any, close + 2, end1, *a);
            let close2 = choose|close: int| start < close
                && kind_in(tokens, close) == TokenKind::RightParen
                && #[trigger] comma_list(binder_items(), tokens, start + 1, close, y@)
                && kind_in(tokens, close + 1) == TokenKind::FatArrow && close + 2 < end2
                && expr_reads(tokens, Binding::Any, close + 2, end2, *b);
            binders_alike(tokens, start + 1, close1, x@, close2, y@);
            one_expr(tokens, Binding::Any, close1 + 2, end1, *a, end2, *b);
        },
        (ExprKind::TupleLambda { parameters: x, body: a }, ExprKind::TupleLambda { parameters: y, body: b }) => {
            let close1 = choose|close: int| start + 1 < close
                && kind_in(tokens, close) == TokenKind::RightParen
                && #[trigger] comma_list(binder_items(), tokens, start + 2, close, x@)
                && kind_in(tokens, close + 1) == TokenKind::RightParen && kind_in(tokens, close + 2) == TokenKind::FatArrow
                && close + 3 < end1 && expr_reads(tokens, Binding::Any, close + 3, end1, *a);
            let close2 = choose|close: int| start + 1 < close
                && kind_in(tokens, close) == TokenKind::RightParen
                && #[trigger] comma_list(binder_items(), tokens, start + 2, close, y@)
                && kind_in(tokens, close + 1) == TokenKind::RightParen && kind_in(tokens, close + 2) == TokenKind::FatArrow
                && close + 3 < end2 && expr_reads(tokens, Binding::Any, close + 3, end2, *b);
            binders_alike(tokens, start + 2, close1, x@, close2, y@);
            one_expr(tokens, Binding::Any, close1 + 3, end1, *a, end2, *b);
        },
        _ => {},
    }
}

/// What a `(` opens reads one way where a lambda is among the readings: no parenthesis reads there, and the lambdas
/// read one way.
proof fn parens_or_lambdas_alike(tokens: Seq<Token>, start: int, end1: int, one: Expr, end2: int, other: Expr)
    requires
        one.span == span_over(tokens, start, end1),
        other.span == span_over(tokens, start, end2),
        parenthesized_expr_reads(tokens, start, end1, one.kind) && opens_no_lambda(tokens, start)
            || lambda_in_parens_reads(tokens, start, end1, one.kind),
        parenthesized_expr_reads(tokens, start, end2, other.kind) && opens_no_lambda(tokens, start)
            || lambda_in_parens_reads(tokens, start, end2, other.kind),
        lambda_in_parens_reads(tokens, start, end1, one.kind) || lambda_in_parens_reads(tokens, start, end2, other.kind),
    ensures
        end1 == end2,
        same_expr(one, other),
    decreases tokens.len() - start, 7int, 0int,
{
    if lambda_in_parens_reads(tokens, start, end1, one.kind) {
        lambda_opens_seen(tokens, start, end1, one.kind);
    }
    if lambda_in_parens_reads(tokens, start, end2, other.kind) {
        lambda_opens_seen(tokens, start, end2, other.kind);
    }
    if lambda_in_parens_reads(tokens, start, end1, one.kind) && lambda_in_parens_reads(tokens, start, end2, other.kind) {
        lambdas_alike(tokens, start, end1, one, end2, other);
    }
}
@*/

/*@
// ---- what the parser reads these as, where no body is owed ----

/// Every plain stretch is decided.
proof fn plain_is_decided(tokens: Seq<Token>)
    ensures
        forall|start: int, end: int| #[trigger] plain_stretch(tokens, start, end) ==> decided_stretch(tokens, start, end),
{
    assert forall|start: int, end: int| #[trigger] plain_stretch(tokens, start, end) implies decided_stretch(tokens, start, end) by {
        assert forall|at: int| start <= at <= end implies #[trigger] decided_at(tokens, at) by {
            assert(plain_at(tokens, at));
        }
    }
}

/// Within a decided stretch, every stretch is decided.
proof fn decided_within(tokens: Seq<Token>, start: int, end: int, from: int, to: int)
    requires
        decided_stretch(tokens, start, end),
        start <= from,
        to <= end,
    ensures
        decided_stretch(tokens, from, to),
{
    assert forall|at: int| from <= at <= to implies #[trigger] decided_at(tokens, at) by {
        assert(start <= at <= end);
    }
}

/// A stretch decided from `start` is decided from any token after it.
proof fn decided_from(tokens: Seq<Token>, start: int, from: int)
    requires
        start <= from,
    ensures
        forall|end: int| #[trigger] decided_stretch(tokens, start, end) ==> decided_stretch(tokens, from, end),
{
    assert forall|end: int| #[trigger] decided_stretch(tokens, start, end) implies decided_stretch(tokens, from, end) by {
        decided_within(tokens, start, end, from, end);
    }
}

/// A stretch that holds a token where the parser may read again is not decided, however far past it it goes.
proof fn not_decided_past(tokens: Seq<Token>, start: int, at: int)
    requires
        start <= at,
        reads_again_at(kind_in(tokens, at)),
    ensures
        forall|end: int| at <= end ==> !(#[trigger] decided_stretch(tokens, start, end)),
{
    assert forall|end: int| at <= end implies !(#[trigger] decided_stretch(tokens, start, end)) by {
        if decided_stretch(tokens, start, end) {
            assert(!decided_at(tokens, at));
        }
    }
}

/// Items read as `expr_item` with commas between them, over a decided stretch, are expressions with commas between them.
proof fn exprs_from_decided(reads: spec_fn(Seq<Token>, int, int, Expr) -> bool, tokens: Seq<Token>, start: int, end: int, items: Seq<Expr>)
    requires
        forall|from: int, to: int, one: Expr| #[trigger] reads(tokens, from, to, one) ==> expr_item(tokens, from, to, one),
        comma_list(reads, tokens, start, end, items),
        decided_stretch(tokens, start, end),
    ensures
        exprs_between(tokens, start, end, items),
    decreases items.len(),
{
    if items.len() == 1 {
        assert(reads(tokens, start, end, items[0]));
        expr_takes_a_token(tokens, Binding::Any, start, end, items[0]);
    } else {
        let comma = choose|comma: int| #[trigger] kind_in(tokens, comma) == TokenKind::Comma
            && comma_list(reads, tokens, start, comma, items.drop_last()) && reads(tokens, comma + 1, end, items.last());
        assert(reads(tokens, comma + 1, end, items.last()));
        items_in_order(reads, tokens, start, comma, items.drop_last());
        decided_within(tokens, start, end, comma + 1, end);
        expr_takes_a_token(tokens, Binding::Any, comma + 1, end, items.last());
        decided_within(tokens, start, end, start, comma);
        exprs_from_decided(reads, tokens, start, comma, items.drop_last());
        assert(kind_in(tokens, comma) == TokenKind::Comma);
    }
}

/// The same between brackets, with perhaps a comma after the last.
proof fn exprs_listed_from_decided(reads: spec_fn(Seq<Token>, int, int, Expr) -> bool, tokens: Seq<Token>, open: int, close: int, items: Seq<Expr>, trailing: bool)
    requires
        forall|from: int, to: int, one: Expr| #[trigger] reads(tokens, from, to, one) ==> expr_item(tokens, from, to, one),
        listed_up_to(reads, tokens, open + 1, close, items, trailing),
        decided_stretch(tokens, open + 1, close),
    ensures
        exprs_listed(tokens, open, close, items, trailing),
        items.len() > 0,
{
    if comma_list(reads, tokens, open + 1, close, items) {
        exprs_from_decided(reads, tokens, open + 1, close, items);
    } else {
        decided_within(tokens, open + 1, close, open + 1, close - 1);
        exprs_from_decided(reads, tokens, open + 1, close - 1, items);
    }
}

/// Items `items_until` reads as `expr_item` from `inner`, the token after the `[` at `open`, up to a `]` at `close`, over a
/// decided stretch from the `[` to the token after the `]`, are a list's: wherever they close.
proof fn list_items_decided(reads: spec_fn(Seq<Token>, int, int, Expr) -> bool, tokens: Seq<Token>, open: int, inner: int)
    requires
        forall|from: int, to: int, one: Expr| #[trigger] reads(tokens, from, to, one) ==> expr_item(tokens, from, to, one),
        0 <= open <= inner,
        open < tokens.len() ==> inner == open + 1,
    ensures
        forall|close: int, end: int, items: Seq<Expr>| #[trigger] listed_up_to(reads, tokens, inner, close, items, true)
            && #[trigger] decided_stretch(tokens, open, end) && end == close + 1 && kind_in(tokens, close) == TokenKind::RightBracket
            ==> open < close && expressions_in(tokens, open, close, items),
{
    assert forall|close: int, end: int, items: Seq<Expr>| #[trigger] listed_up_to(reads, tokens, inner, close, items, true)
        && #[trigger] decided_stretch(tokens, open, end) && end == close + 1 && kind_in(tokens, close) == TokenKind::RightBracket
        implies open < close && expressions_in(tokens, open, close, items) by {
        if comma_list(reads, tokens, inner, close, items) {
            items_in_order(reads, tokens, inner, close, items);
        } else {
            items_in_order(reads, tokens, inner, close - 1, items);
        }
        assert(inner == open + 1);
        decided_within(tokens, open, end, open + 1, close);
        exprs_listed_from_decided(reads, tokens, open, close, items, true);
    }
}

/// A name's `:: name` pairs from `at` hold no bracket, and end no earlier than `at` and no later than the file.
proof fn name_pairs_bracketed(tokens: Seq<Token>, at: int)
    requires
        0 <= at <= tokens.len(),
    ensures
        at <= name_pairs_end(tokens, at) <= tokens.len(),
        well_bracketed(kinds_of(tokens), at, name_pairs_end(tokens, at)),
    decreases tokens.len() - at,
{
    let kinds = kinds_of(tokens);
    if kind_in(tokens, at) == TokenKind::DoubleColon && (name_kind(kind_in(tokens, at + 1))
        || reserved_kind(kind_in(tokens, at + 1))) {
        assert(kinds[at] == tokens[at].kind);
        assert(kinds[at + 1] == tokens[at + 1].kind);
        no_bracket(kinds, at);
        no_bracket(kinds, at + 1);
        joined(kinds, at, at + 1, at + 2);
        name_pairs_bracketed(tokens, at + 2);
        joined(kinds, at, at + 2, name_pairs_end(tokens, at + 2));
    } else {
        nothing_bracketed(kinds, at);
    }
}

/// A binder that starts at `at` ends past it, holding no bracket.
proof fn binder_bracketed(tokens: Seq<Token>, at: int)
    requires
        0 <= at,
    ensures
        binder_ends_at(tokens, at) matches Some(end) ==> at < end <= tokens.len()
            && well_bracketed(kinds_of(tokens), at, end),
{
    let kinds = kinds_of(tokens);
    if kind_in(tokens, at) == TokenKind::Hole {
        assert(kinds[at] == tokens[at].kind);
        no_bracket(kinds, at);
    } else if name_kind(kind_in(tokens, at)) || reserved_kind(kind_in(tokens, at)) {
        assert(kinds[at] == tokens[at].kind);
        no_bracket(kinds, at);
        name_pairs_bracketed(tokens, at + 1);
        joined(kinds, at, at + 1, name_pairs_end(tokens, at + 1));
    }
}

/// Binders with commas between them hold no bracket.
proof fn binders_bracketed(tokens: Seq<Token>, at: int, close: int)
    requires
        0 <= at,
        binders_close_at(tokens, at, close),
    ensures
        well_bracketed(kinds_of(tokens), at, close),
        close <= tokens.len(),
    decreases close - at,
{
    let kinds = kinds_of(tokens);
    binder_bracketed(tokens, at);
    let end = binder_ends_at(tokens, at)->Some_0;
    if end < close {
        binders_bracketed(tokens, end + 1, close);
        assert(kinds[end] == tokens[end].kind);
        no_bracket(kinds, end);
        joined(kinds, at, end, end + 1);
        joined(kinds, at, end + 1, close);
    }
}

/// Binders alone fill the `(` at `open` up to the token that closes it.
spec fn binders_fill(tokens: Seq<Token>, open: int) -> bool {
    0 <= open < tokens.len() && (tokens[open].group.close matches Some(close)
        && binders_close_at(tokens, open + 1, close as int))
}

/// A `=>` comes after the token that closes the bracket at `open`.
spec fn arrow_after_close(tokens: Seq<Token>, open: int) -> bool {
    0 <= open < tokens.len() && (tokens[open].group.close matches Some(close)
        && kind_in(tokens, close + 1) == TokenKind::FatArrow)
}

/// A `(` with a comma in it comes right after the `(` at `open`, binders alone fill it, and the token after the one that
/// closes it closes the first.
spec fn tuple_binders_fill(tokens: Seq<Token>, open: int) -> bool {
    &&& 0 <= open
    &&& kind_in(tokens, open + 1) == TokenKind::LeftParen
    &&& tokens[open + 1].group.commas > 0
    &&& tokens[open + 1].group.close matches Some(inner) && tokens[open].group.close matches Some(outer)
        && outer as int == inner as int + 1
    &&& binders_fill(tokens, open + 1)
}

/// Where the parser reads what a `(` opens as no lambda's, by what closes it and what fills it, none opens there: a `)`
/// past binders alone closes the `(` before them.
proof fn no_lambda_at(tokens: Seq<Token>, open: int)
    requires
        brackets_close(tokens),
        tokens.len() <= usize::MAX,
        0 <= open,
        kind_in(tokens, open) == TokenKind::LeftParen,
        !(arrow_after_close(tokens, open) && (binders_fill(tokens, open) || tuple_binders_fill(tokens, open))),
    ensures
        opens_no_lambda(tokens, open),
{
    let kinds = kinds_of(tokens);
    if lambda_opens_at(tokens, open) {
        let close = choose|close: int| kind_in(tokens, close) == TokenKind::RightParen
            && #[trigger] binders_close_at(tokens, open + 1, close) && kind_in(tokens, close + 1) == TokenKind::FatArrow;
        binders_bracketed(tokens, open + 1, close);
        assert(well_bracketed(kinds, open + 1, close));
        assert(pairs(tokens[open].kind, tokens[close].kind));
        assert(tokens[open].group.close == Some(close as usize));
        assert(arrow_after_close(tokens, open));
        assert(binders_fill(tokens, open));
    }
    if tuple_lambda_opens_at(tokens, open) {
        let close = choose|close: int| kind_in(tokens, close) == TokenKind::RightParen
            && #[trigger] binders_close_at(tokens, open + 2, close)
            && kind_in(tokens, close + 1) == TokenKind::RightParen && kind_in(tokens, close + 2) == TokenKind::FatArrow;
        binders_bracketed(tokens, open + 2, close);
        assert(well_bracketed(kinds, open + 2, close));
        assert(pairs(tokens[open + 1].kind, tokens[close].kind));
        assert(tokens[open + 1].group.close == Some(close as usize));
        nothing_bracketed(kinds, close + 1);
        assert(kinds[open + 1] == tokens[open + 1].kind);
        assert(kinds[close] == tokens[close].kind);
        assert(pairs(kinds[open + 1], kinds[close]));
        assert(well_bracketed(kinds, open + 1, close + 1));
        assert(pairs(tokens[open].kind, tokens[close + 1].kind));
        assert(tokens[open].group.close == Some((close + 1) as usize));
        assert(arrow_after_close(tokens, open));
        assert(binders_fill(tokens, open + 1));
        assert(tuple_binders_fill(tokens, open));
    }
}

/// What the parser reads a `(` as, where no body is owed: a parenthesis where no lambda opens, or a lambda.
spec fn paren_kind_reads(tokens: Seq<Token>, start: int, end: int, kind: ExprKind) -> bool {
    ||| parenthesized_expr_reads(tokens, start, end, kind) && opens_no_lambda(tokens, start)
    ||| lambda_in_parens_reads(tokens, start, end, kind)
}

/// `'(' expr ')'`, whatever comes after it, which is that expression.
proof fn paren_one_read(tokens: Seq<Token>, from: int, middle: int, first: Expr)
    requires
        0 <= from,
        expr_reads(tokens, Binding::Any, from + 1, middle, first),
        kind_in(tokens, middle) == TokenKind::RightParen,
    ensures
        parenthesized_expr_reads(tokens, from, middle + 1, first.kind),
        middle + 1 <= tokens.len(),
{
    expr_takes_a_token(tokens, Binding::Any, from + 1, middle, first);
    assert(Expr { kind: first.kind, span: span_over(tokens, from + 1, middle) } == first);
}

/// `'(' expr ',' expr (',' expr)* ','? ')'`, whatever comes after it.
proof fn tuple_read<'t>(tokens: Seq<Token>, from: int, middle: int, close: int, first: Expr<'t>, later: Seq<Expr<'t>>, kind: ExprKind<'t>)
    requires
        0 <= from,
        expr_reads(tokens, Binding::Any, from + 1, middle, first),
        kind_in(tokens, middle) == TokenKind::Comma,
        exprs_listed(tokens, middle, close, later, true),
        kind_in(tokens, close) == TokenKind::RightParen,
        kind matches ExprKind::Tuple(items) && items@ == seq![first] + later,
    ensures
        parenthesized_expr_reads(tokens, from, close + 1, kind),
        close + 1 <= tokens.len(),
{
    let items = match kind {
        ExprKind::Tuple(items) => items@,
        _ => seq![],
    };
    expr_takes_a_token(tokens, Binding::Any, from + 1, middle, first);
    if exprs_between(tokens, middle + 1, close, later) {
        exprs_after_first(tokens, from + 1, middle, close, first, later);
    } else {
        exprs_after_first(tokens, from + 1, middle, close - 1, first, later);
    }
    assert(exprs_listed(tokens, from, close, items, true));
}

/// A record's elements so far, and one more after a comma, are its elements so far.
proof fn record_items_grow<'t>(tokens: Seq<Token>, start: int, comma: int, end: int, labels: Seq<Option<Name<'t>>>,
    values: Seq<Expr<'t>>, label: Option<Name<'t>>, value: Expr<'t>)
    requires
        labels.len() == 0 ==> comma + 1 == start,
        labels.len() > 0 ==> start < comma && kind_in(tokens, comma) == TokenKind::Comma
            && record_items_between(tokens, start, comma, labels, values),
        labels.len() == values.len(),
        record_item_reads(tokens, comma + 1, end, label, value),
    ensures
        record_items_between(tokens, start, end, labels.push(label), values.push(value)),
        start < end,
{
    let grown = labels.push(label);
    let worth = values.push(value);
    assert(grown.drop_last() =~= labels);
    assert(worth.drop_last() =~= values);
    assert(grown.last() == label);
    assert(worth.last() == value);
    if labels.len() == 0 {
        assert(grown[0] == label);
        assert(worth[0] == value);
    } else {
        assert(element_comma_at(tokens, comma));
    }
}

/// One more element: the record's spread and fields as `spread_of` and `fields_of` say.
proof fn record_tree_grows<'t>(labels: Seq<Option<Name<'t>>>, values: Seq<Expr<'t>>, label: Option<Name<'t>>, value: Expr<'t>)
    requires
        labels.len() == values.len(),
    ensures
        label is None ==> spread_of(labels.push(label), values.push(value)) == Some(Box::new(value))
            && fields_of(labels.push(label), values.push(value)) == fields_of(labels, values),
        label is Some ==> spread_of(labels.push(label), values.push(value)) == spread_of(labels, values)
            && fields_of(labels.push(label), values.push(value))
                == fields_of(labels, values).push(RecordField { label: label->Some_0, value }),
{
    assert(labels.push(label).drop_last() =~= labels);
    assert(values.push(value).drop_last() =~= values);
}
@*/

/*@
// ---- match, where no body is owed and the parser takes its first readings ----
//
// At `match` Quint's grammar lists three readings: a call `match(...)`, the match, and `match` as a name, which it
// refuses. Where no body is owed the parser takes the call first only where a `(` comes next and no `{` comes after the
// bracket that closes it, since before a `{` only a body owed could let the call stand, and else the match first. It
// takes a later reading only where a dead end has sent it back to read again, which it keeps in the readings it has
// taken. Only a definition owes a body, and only where one is read does the parser go back, so where no word a definition
// opens with stands it reads once, and where it has taken no later reading at any `match` there either, what it reads is
// the first reading, which these say: `'match' expr '{' '|'? arm ('|' arm)* '}'`, each arm `pattern '=>' expr`, a pattern
// `_`, a label, `Label(_)` or `Label(x)`.

/// The parser reads the `match` at `start` as the call `match(...)` first: a `(` comes next, and no `{` comes after the
/// bracket that closes it.
spec fn match_calls_at(tokens: Seq<Token>, start: int) -> bool {
    kind_in(tokens, start + 1) == TokenKind::LeftParen && match tokens[start + 1].group.close {
        Some(close) => kind_in(tokens, close as int + 1) != TokenKind::LeftBrace,
        None => true,
    }
}

/// The `{` after a match's scrutinee is at `at`.
spec fn scrutinee_ends_at(tokens: Seq<Token>, at: int) -> bool {
    kind_in(tokens, at) == TokenKind::LeftBrace
}

/// The `|` before one of a match's arms past its first is at `at`.
spec fn arm_pipe_at(tokens: Seq<Token>, at: int) -> bool {
    kind_in(tokens, at) == TokenKind::Pipe
}

/// Where a match's first arm starts after the `{` at `brace`: past a `|`, if one comes.
spec fn arms_from(tokens: Seq<Token>, brace: int) -> int {
    if kind_in(tokens, brace + 1) == TokenKind::Pipe {
        brace + 2
    } else {
        brace + 1
    }
}

/// Where an arm's pattern read from `start` ends: at the `=>` after it.
spec fn arm_pattern_end(tokens: Seq<Token>, start: int, pattern: ArmPattern) -> int {
    match pattern {
        ArmPattern::Wildcard(_) => start + 1,
        ArmPattern::Variant { label: _, payload } => match payload {
            ArmPayload::None => name_pairs_end(tokens, start + 1),
            ArmPayload::Hole(_) => name_pairs_end(tokens, start + 1) + 3,
            ArmPayload::Named(_) => name_pairs_end(tokens, name_pairs_end(tokens, start + 1) + 2) + 1,
        },
    }
}

/// `'_'`, or `matchSumVariant` from `start`: a label, read as a qualified name as far as its `::`s go, whose first part it
/// is, and where a `(` comes after it, `'(' ('_' | name) ')'`, the name read the same way.
spec fn arm_pattern_reads(tokens: Seq<Token>, start: int, pattern: ArmPattern) -> bool {
    match pattern {
        ArmPattern::Wildcard(span) => 0 <= start < tokens.len() && tokens[start].kind == TokenKind::Hole
            && span == span_of(tokens[start]),
        ArmPattern::Variant { label, payload } => {
            let open = name_pairs_end(tokens, start + 1);
            identifier_reads(tokens, start, label) && start < open && match payload {
                ArmPayload::None => kind_in(tokens, open) != TokenKind::LeftParen,
                ArmPayload::Hole(span) => kind_in(tokens, open) == TokenKind::LeftParen && 0 <= open + 1 < tokens.len()
                    && tokens[open + 1].kind == TokenKind::Hole && span == span_of(tokens[open + 1])
                    && kind_in(tokens, open + 2) == TokenKind::RightParen,
                ArmPayload::Named(name) => kind_in(tokens, open) == TokenKind::LeftParen
                    && identifier_reads(tokens, open + 1, name)
                    && kind_in(tokens, name_pairs_end(tokens, open + 2)) == TokenKind::RightParen,
            }
        },
    }
}

/// `matchSumCase` from `start` to `end`: a pattern, `=>`, and an expression asked for anything.
spec fn arm_reads(tokens: Seq<Token>, start: int, end: int, arm: MatchArm) -> bool
    decreases end - start, 0nat,
{
    arm_pattern_reads(tokens, start, arm.pattern) && start < arm_pattern_end(tokens, start, arm.pattern)
        && arm_pattern_end(tokens, start, arm.pattern) + 1 < end
        && kind_in(tokens, arm_pattern_end(tokens, start, arm.pattern)) == TokenKind::FatArrow
        && expr_reads(tokens, Binding::Any, arm_pattern_end(tokens, start, arm.pattern) + 1, end, arm.body)
}

/// Arms one after another from `start` to `end`, with a `|` between each two.
spec fn arms_between(tokens: Seq<Token>, start: int, end: int, arms: Seq<MatchArm>) -> bool
    decreases end - start, 1nat,
{
    if arms.len() == 0 || !(start < end) {
        false
    } else if arms.len() == 1 {
        arm_reads(tokens, start, end, arms[0])
    } else {
        exists|pipe: int| start < pipe < end && #[trigger] arm_pipe_at(tokens, pipe)
            && arms_between(tokens, start, pipe, arms.drop_last())
            && arm_reads(tokens, pipe + 1, end, arms.last())
    }
}

/// `'match' expr '{' '|'? arm ('|' arm)* '}'` from the `match` at `start`: the scrutinee asked for anything up to a `{`,
/// and the arms up to the `}` at `end - 1`.
spec fn match_reads(tokens: Seq<Token>, start: int, end: int, kind: ExprKind) -> bool
    decreases end - start, 1nat,
{
    match kind {
        ExprKind::Match { scrutinee, arms } => exists|brace: int| start + 1 < brace && brace + 1 < end - 1
            && #[trigger] scrutinee_ends_at(tokens, brace)
            && expr_reads(tokens, Binding::Any, start + 1, brace, *scrutinee)
            && kind_in(tokens, end - 1) == TokenKind::RightBrace
            && arms_between(tokens, arms_from(tokens, brace), end - 1, arms@),
        _ => false,
    }
}

/// A match read, as a tree of this kind.
proof fn match_read<'t>(tokens: Seq<Token>, start: int, brace: int, end: int, kind: ExprKind<'t>)
    requires
        kind matches ExprKind::Match { scrutinee, arms } && start + 1 < brace && brace + 1 < end - 1
            && scrutinee_ends_at(tokens, brace)
            && expr_reads(tokens, Binding::Any, start + 1, brace, *scrutinee)
            && kind_in(tokens, end - 1) == TokenKind::RightBrace
            && arms_between(tokens, arms_from(tokens, brace), end - 1, arms@),
    ensures
        match_reads(tokens, start, end, kind),
{
}

// ---- one reading of a match ----

/// Two patterns are the same parts of the file.
spec fn same_arm_pattern(one: ArmPattern, other: ArmPattern) -> bool {
    match (one, other) {
        (ArmPattern::Wildcard(a), ArmPattern::Wildcard(b)) => a == b,
        (ArmPattern::Variant { label: a, payload: x }, ArmPattern::Variant { label: b, payload: y }) => a.span == b.span
            && match (x, y) {
                (ArmPayload::None, ArmPayload::None) => true,
                (ArmPayload::Hole(s), ArmPayload::Hole(t)) => s == t,
                (ArmPayload::Named(m), ArmPayload::Named(n)) => m.span == n.span,
                _ => false,
            },
        _ => false,
    }
}

/// Two arms are alike: their patterns, and what each gives.
spec fn same_arm(one: MatchArm, other: MatchArm) -> bool {
    same_arm_pattern(one.pattern, other.pattern) && same_expr(one.body, other.body)
}

/// A pattern reads one way: the token it starts at says whether it is `_`, and the one after its label whether a `(`
/// and which payload come.
proof fn arm_pattern_alike(tokens: Seq<Token>, start: int, one: ArmPattern, other: ArmPattern)
    requires
        arm_pattern_reads(tokens, start, one),
        arm_pattern_reads(tokens, start, other),
    ensures
        arm_pattern_end(tokens, start, one) == arm_pattern_end(tokens, start, other),
        same_arm_pattern(one, other),
{
    match (one, other) {
        (ArmPattern::Variant { label: a, payload: x }, ArmPattern::Variant { label: b, payload: y }) => {
            let open = name_pairs_end(tokens, start + 1);
            match (x, y) {
                (ArmPayload::Hole(_), ArmPayload::Named(n)) => {
                    assert(identifier_reads(tokens, open + 1, n));
                },
                (ArmPayload::Named(m), ArmPayload::Hole(_)) => {
                    assert(identifier_reads(tokens, open + 1, m));
                },
                _ => {},
            }
        },
        (ArmPattern::Wildcard(_), ArmPattern::Variant { label: b, payload: _ }) => {
            assert(identifier_reads(tokens, start, b));
        },
        (ArmPattern::Variant { label: a, payload: _ }, ArmPattern::Wildcard(_)) => {
            assert(identifier_reads(tokens, start, a));
        },
        _ => {},
    }
}

/// An arm reads one way.
proof fn arm_alike(tokens: Seq<Token>, start: int, end1: int, one: MatchArm, end2: int, other: MatchArm)
    requires
        arm_reads(tokens, start, end1, one),
        arm_reads(tokens, start, end2, other),
    ensures
        end1 == end2,
        same_arm(one, other),
    decreases tokens.len() - start, 5int, 0int,
{
    arm_pattern_alike(tokens, start, one.pattern, other.pattern);
    let arrow = arm_pattern_end(tokens, start, one.pattern);
    one_expr(tokens, Binding::Any, arrow + 1, end1, one.body, end2, other.body);
}

/// The first of some arms, as many as `count`, and where more come after them, a `|`.
proof fn arms_take(tokens: Seq<Token>, start: int, end: int, arms: Seq<MatchArm>, count: int) -> (stop: int)
    requires
        arms_between(tokens, start, end, arms),
        1 <= count <= arms.len(),
    ensures
        arms_between(tokens, start, stop, arms.take(count)),
        count == arms.len() ==> stop == end,
        count < arms.len() ==> start < stop < end && kind_in(tokens, stop) == TokenKind::Pipe,
    decreases arms.len(),
{
    if count == arms.len() {
        assert(arms.take(count) =~= arms);
        end
    } else {
        let pipe = choose|pipe: int| start < pipe < end && #[trigger] arm_pipe_at(tokens, pipe)
            && arms_between(tokens, start, pipe, arms.drop_last())
            && arm_reads(tokens, pipe + 1, end, arms.last());
        if count == arms.len() - 1 {
            assert(arms.take(count) =~= arms.drop_last());
            pipe
        } else {
            let stop = arms_take(tokens, start, pipe, arms.drop_last(), count);
            assert(arms.drop_last().take(count) =~= arms.take(count));
            stop
        }
    }
}

/// As many arms on each side, from one token: they end at one token and are alike, arm by arm.
proof fn arms_same(tokens: Seq<Token>, start: int, end1: int, arms1: Seq<MatchArm>, end2: int, arms2: Seq<MatchArm>)
    requires
        arms_between(tokens, start, end1, arms1),
        arms_between(tokens, start, end2, arms2),
        arms1.len() == arms2.len(),
    ensures
        end1 == end2,
        forall|item: int| 0 <= item < arms1.len() ==> #[trigger] same_arm(arms1[item], arms2[item]),
    decreases tokens.len() - start, 6int, arms1.len() as int,
{
    hide(let_reads);
    if arms1.len() == 1 {
        arm_alike(tokens, start, end1, arms1[0], end2, arms2[0]);
    } else {
        let pipe1 = choose|pipe: int| start < pipe < end1 && #[trigger] arm_pipe_at(tokens, pipe)
            && arms_between(tokens, start, pipe, arms1.drop_last())
            && arm_reads(tokens, pipe + 1, end1, arms1.last());
        let pipe2 = choose|pipe: int| start < pipe < end2 && #[trigger] arm_pipe_at(tokens, pipe)
            && arms_between(tokens, start, pipe, arms2.drop_last())
            && arm_reads(tokens, pipe + 1, end2, arms2.last());
        arms_same(tokens, start, pipe1, arms1.drop_last(), pipe2, arms2.drop_last());
        arm_alike(tokens, pipe1 + 1, end1, arms1.last(), end2, arms2.last());
        assert forall|item: int| 0 <= item < arms1.len() implies #[trigger] same_arm(arms1[item], arms2[item]) by {
            if item < arms1.len() - 1 {
                assert(arms1.drop_last()[item] == arms1[item]);
                assert(arms2.drop_last()[item] == arms2[item]);
                assert(same_arm(arms1.drop_last()[item], arms2.drop_last()[item]));
            }
        }
    }
}

/// A match reads one way: its scrutinee does, so its `{` is one token, and then as many arms, alike, up to one `}`.
proof fn match_alike(tokens: Seq<Token>, start: int, end1: int, one: Expr, end2: int, other: Expr)
    requires
        one.span == span_over(tokens, start, end1),
        other.span == span_over(tokens, start, end2),
        match_reads(tokens, start, end1, one.kind),
        match_reads(tokens, start, end2, other.kind),
    ensures
        end1 == end2,
        same_expr(one, other),
    decreases tokens.len() - start, 7int, 0int,
{
    match (one.kind, other.kind) {
        (ExprKind::Match { scrutinee: a, arms: x }, ExprKind::Match { scrutinee: b, arms: y }) => {
            let brace1 = choose|brace: int| start + 1 < brace && brace + 1 < end1 - 1
                && #[trigger] scrutinee_ends_at(tokens, brace)
                && expr_reads(tokens, Binding::Any, start + 1, brace, *a)
                && kind_in(tokens, end1 - 1) == TokenKind::RightBrace
                && arms_between(tokens, arms_from(tokens, brace), end1 - 1, x@);
            let brace2 = choose|brace: int| start + 1 < brace && brace + 1 < end2 - 1
                && #[trigger] scrutinee_ends_at(tokens, brace)
                && expr_reads(tokens, Binding::Any, start + 1, brace, *b)
                && kind_in(tokens, end2 - 1) == TokenKind::RightBrace
                && arms_between(tokens, arms_from(tokens, brace), end2 - 1, y@);
            one_expr(tokens, Binding::Any, start + 1, brace1, *a, brace2, *b);
            let first = arms_from(tokens, brace1);
            if x@.len() <= y@.len() {
                let stop = arms_take(tokens, first, end2 - 1, y@, x@.len() as int);
                arms_same(tokens, first, end1 - 1, x@, stop, y@.take(x@.len() as int));
                if x@.len() == y@.len() {
                    assert(y@.take(x@.len() as int) =~= y@);
                }
            } else {
                let stop = arms_take(tokens, first, end1 - 1, x@, y@.len() as int);
                arms_same(tokens, first, end2 - 1, y@, stop, x@.take(y@.len() as int));
            }
            assert forall|item: int| 0 <= item < x@.len() implies same_arm_pattern((#[trigger] x@[item]).pattern,
                y@[item].pattern) && same_expr(x@[item].body, y@[item].body) by {
                if x@.len() == y@.len() {
                    assert(y@.take(x@.len() as int)[item] == y@[item]);
                    assert(same_arm(x@[item], y@.take(x@.len() as int)[item]));
                }
            }
        },
        _ => {},
    }
}

// ---- where the parser reads a match first ----

/// From `start` to `end`, `end` included, the parser reads a match first: `match` stands at `start`, the parser has
/// taken no reading of it past the first, and after it no other `match` and no word a definition opens with stands, so
/// there it decides by the tokens alone.
spec fn match_first_stretch(tokens: Seq<Token>, taken: Map<usize, usize>, start: int, end: int) -> bool {
    &&& 0 <= start
    &&& kind_in(tokens, start) == TokenKind::Match
    &&& !taken.dom().contains(start as usize)
    &&& decided_stretch(tokens, start + 1, end)
}

/// Where the parser decides by the tokens alone or reads a match first.
spec fn settled_stretch(tokens: Seq<Token>, taken: Map<usize, usize>, start: int, end: int) -> bool {
    decided_stretch(tokens, start, end) || match_first_stretch(tokens, taken, start, end)
}

/// Every decided stretch is settled, and so is every one that reads a match first.
proof fn settled_from_either(tokens: Seq<Token>, taken: Map<usize, usize>)
    ensures
        forall|start: int, end: int| #[trigger] decided_stretch(tokens, start, end)
            ==> settled_stretch(tokens, taken, start, end),
        forall|start: int, end: int| #[trigger] match_first_stretch(tokens, taken, start, end)
            ==> settled_stretch(tokens, taken, start, end),
{
}

/// A settled stretch is settled up to any token in it, and decided from any token after its first.
proof fn settled_within(tokens: Seq<Token>, taken: Map<usize, usize>, start: int, end: int, from: int, to: int)
    requires
        settled_stretch(tokens, taken, start, end),
        start <= from,
        to <= end,
    ensures
        from == start ==> settled_stretch(tokens, taken, from, to),
        start < from ==> decided_stretch(tokens, from, to),
{
    if decided_stretch(tokens, start, end) {
        decided_within(tokens, start, end, from, to);
    } else {
        if start < from {
            decided_within(tokens, start + 1, end, from, to);
        } else if start + 1 <= to {
            decided_within(tokens, start + 1, end, start + 1, to);
        } else {
            assert forall|at: int| start + 1 <= at <= to implies #[trigger] decided_at(tokens, at) by {}
        }
    }
}

/// A stretch settled from `start` is decided from any token after it.
proof fn settled_from(tokens: Seq<Token>, taken: Map<usize, usize>, start: int, from: int)
    requires
        start < from,
    ensures
        forall|end: int| #[trigger] settled_stretch(tokens, taken, start, end) ==> decided_stretch(tokens, from, end),
{
    assert forall|end: int| #[trigger] settled_stretch(tokens, taken, start, end) implies decided_stretch(tokens, from, end) by {
        if from <= end {
            settled_within(tokens, taken, start, end, from, end);
        } else {
            assert forall|at: int| from <= at <= end implies #[trigger] decided_at(tokens, at) by {}
        }
    }
}

/// Where the parser reads a match first from `start`, it has taken no later reading of that `match`.
proof fn match_first_untaken(tokens: Seq<Token>, taken: Map<usize, usize>, start: usize)
    ensures
        forall|end: int| #[trigger] match_first_stretch(tokens, taken, start as int, end) ==> !taken.dom().contains(start),
{
}

// ---- where the parser reads once and takes its first readings ----

/// From `start` to `end`, `end` included, no word a definition opens with stands, so the parser reads nothing again
/// there.
spec fn once_stretch(tokens: Seq<Token>, start: int, end: int) -> bool {
    forall|at: int| start <= at <= end ==> #[trigger] reads_once_at(tokens, at)
}

/// No word a definition opens with stands at `at`: a term of its own, so that a stretch's forall fires only where a
/// proof names a token this way, and not at each token the proof mentions.
spec fn reads_once_at(tokens: Seq<Token>, at: int) -> bool {
    !definition_word(kind_in(tokens, at))
}

/// At no `match` from `start` to `end` have these readings taken one past its first.
spec fn first_readings(tokens: Seq<Token>, taken: Map<usize, usize>, start: int, end: int) -> bool {
    forall|at: usize| start <= at as int <= end && kind_in(tokens, at as int) == TokenKind::Match
        ==> !(#[trigger] taken.dom().contains(at))
}

/// Both: from `start` to `end` the parser reads the first reading of each token, under these readings taken.
spec fn first_stretch(tokens: Seq<Token>, taken: Map<usize, usize>, start: int, end: int) -> bool {
    once_stretch(tokens, start, end) && first_readings(tokens, taken, start, end)
}

/// What a step keeps of the readings taken: all of them, wherever it read once.
spec fn keeps_taken<'text, S>(before: Parser<'text, S>, after: Parser<'text, S>) -> bool {
    once_stretch(before.tokens@, before.position as int, after.position as int) ==> after.taken@ == before.taken@
}

/// What a step that reads well keeps of the readings taken: all of them, where it spent no reading again.
spec fn keeps_unspent<'text, S>(before: Parser<'text, S>, after: Parser<'text, S>) -> bool {
    after.readings_left == before.readings_left ==> after.taken@ == before.taken@
}

/// What the parser reads as one item between brackets, under the readings taken where it starts: `expr_item`, and where
/// it reads first readings from its first token to the one after it, an expression asked for anything.
spec fn expr_first_item(tokens: Seq<Token>, taken: Map<usize, usize>, start: int, end: int, read: Expr) -> bool {
    expr_item(tokens, start, end, read)
        && (first_stretch(tokens, taken, start, end) ==> expr_reads(tokens, Binding::Any, start, end, read))
}

/// Every decided stretch is one where the parser reads first readings, whatever readings it has taken.
proof fn decided_is_first(tokens: Seq<Token>, taken: Map<usize, usize>)
    ensures
        forall|start: int, end: int| #[trigger] decided_stretch(tokens, start, end)
            ==> first_stretch(tokens, taken, start, end),
{
    assert forall|start: int, end: int| #[trigger] decided_stretch(tokens, start, end)
        implies first_stretch(tokens, taken, start, end) by {
        assert forall|at: int| start <= at <= end implies #[trigger] reads_once_at(tokens, at) by {
            assert(decided_at(tokens, at));
        }
        assert forall|at: usize| start <= at as int <= end && kind_in(tokens, at as int) == TokenKind::Match
            implies !(#[trigger] taken.dom().contains(at)) by {
            assert(decided_at(tokens, at as int));
        }
    }
}

/// Within a stretch where the parser reads once, every stretch is one.
proof fn once_within(tokens: Seq<Token>, start: int, end: int, from: int, to: int)
    requires
        once_stretch(tokens, start, end),
        start <= from,
        to <= end,
    ensures
        once_stretch(tokens, from, to),
{
    assert forall|at: int| from <= at <= to implies #[trigger] reads_once_at(tokens, at) by {
        assert(start <= at <= end);
    }
}

/// Within a stretch where the parser reads first readings, every stretch is one.
proof fn first_within(tokens: Seq<Token>, taken: Map<usize, usize>, start: int, end: int, from: int, to: int)
    requires
        first_stretch(tokens, taken, start, end),
        start <= from,
        to <= end,
    ensures
        first_stretch(tokens, taken, from, to),
{
    once_within(tokens, start, end, from, to);
    assert forall|at: usize| from <= at as int <= to && kind_in(tokens, at as int) == TokenKind::Match
        implies !(#[trigger] taken.dom().contains(at)) by {
        assert(start <= at as int <= end);
    }
}

/// A stretch from `start` where the parser reads first readings is one from any token after it.
proof fn first_from(tokens: Seq<Token>, taken: Map<usize, usize>, start: int, from: int)
    requires
        start <= from,
    ensures
        forall|end: int| #[trigger] first_stretch(tokens, taken, start, end) ==> first_stretch(tokens, taken, from, end),
        forall|end: int| #[trigger] first_stretch(tokens, taken, start, end) ==> once_stretch(tokens, from, end),
{
    assert forall|end: int| #[trigger] first_stretch(tokens, taken, start, end)
        implies first_stretch(tokens, taken, from, end) && once_stretch(tokens, from, end) by {
        first_within(tokens, taken, start, end, from, end);
    }
}

/// A stretch that holds a word a definition opens with is no stretch where the parser reads once, however far past it it
/// goes.
proof fn not_once_past(tokens: Seq<Token>, taken: Map<usize, usize>, start: int, at: int)
    requires
        start <= at,
        definition_word(kind_in(tokens, at)),
    ensures
        forall|end: int| at <= end ==> !(#[trigger] once_stretch(tokens, start, end)),
        forall|end: int| at <= end ==> !(#[trigger] first_stretch(tokens, taken, start, end)),
{
    assert forall|end: int| at <= end implies !(#[trigger] once_stretch(tokens, start, end)) by {
        if once_stretch(tokens, start, end) {
            assert(!reads_once_at(tokens, at));
        }
    }
}

/// A stretch from `start` where the parser reads once is one from any token after it.
proof fn once_from(tokens: Seq<Token>, start: int, from: int)
    requires
        start <= from,
    ensures
        forall|end: int| #[trigger] once_stretch(tokens, start, end) ==> once_stretch(tokens, from, end),
{
    assert forall|end: int| #[trigger] once_stretch(tokens, start, end) implies once_stretch(tokens, from, end) by {
        once_within(tokens, start, end, from, end);
    }
}

/// Where the parser reads first readings from a `match` at `start`, it has taken no later reading of that `match`.
proof fn first_at_match(tokens: Seq<Token>, taken: Map<usize, usize>, start: usize)
    requires
        kind_in(tokens, start as int) == TokenKind::Match,
    ensures
        forall|end: int| start as int <= end && #[trigger] first_stretch(tokens, taken, start as int, end)
            ==> !taken.dom().contains(start),
{
    assert forall|end: int| start as int <= end && #[trigger] first_stretch(tokens, taken, start as int, end)
        implies !taken.dom().contains(start) by {
        assert(first_readings(tokens, taken, start as int, end));
    }
}

/// Items read under the readings taken where they start, with commas between them, over a stretch where the parser reads
/// first readings, are expressions with commas between them.
proof fn exprs_from_first(reads: spec_fn(Seq<Token>, int, int, Expr) -> bool, tokens: Seq<Token>, taken: Map<usize, usize>,
    start: int, end: int, items: Seq<Expr>)
    requires
        forall|from: int, to: int, one: Expr| #[trigger] reads(tokens, from, to, one)
            ==> expr_first_item(tokens, taken, from, to, one),
        comma_list(reads, tokens, start, end, items),
        first_stretch(tokens, taken, start, end),
    ensures
        exprs_between(tokens, start, end, items),
    decreases items.len(),
{
    assert forall|from: int, to: int, one: Expr| #[trigger] reads(tokens, from, to, one)
        implies expr_item(tokens, from, to, one) by {
        assert(expr_first_item(tokens, taken, from, to, one));
    }
    if items.len() == 1 {
        assert(reads(tokens, start, end, items[0]));
        expr_takes_a_token(tokens, Binding::Any, start, end, items[0]);
    } else {
        let comma = choose|comma: int| #[trigger] kind_in(tokens, comma) == TokenKind::Comma
            && comma_list(reads, tokens, start, comma, items.drop_last()) && reads(tokens, comma + 1, end, items.last());
        assert(reads(tokens, comma + 1, end, items.last()));
        items_in_order(reads, tokens, start, comma, items.drop_last());
        first_within(tokens, taken, start, end, comma + 1, end);
        expr_takes_a_token(tokens, Binding::Any, comma + 1, end, items.last());
        first_within(tokens, taken, start, end, start, comma);
        exprs_from_first(reads, tokens, taken, start, comma, items.drop_last());
        assert(kind_in(tokens, comma) == TokenKind::Comma);
    }
}

/// The same between brackets, with perhaps a comma after the last.
proof fn exprs_listed_from_first(reads: spec_fn(Seq<Token>, int, int, Expr) -> bool, tokens: Seq<Token>,
    taken: Map<usize, usize>, open: int, close: int, items: Seq<Expr>, trailing: bool)
    requires
        forall|from: int, to: int, one: Expr| #[trigger] reads(tokens, from, to, one)
            ==> expr_first_item(tokens, taken, from, to, one),
        listed_up_to(reads, tokens, open + 1, close, items, trailing),
        first_stretch(tokens, taken, open + 1, close),
    ensures
        exprs_listed(tokens, open, close, items, trailing),
        items.len() > 0,
{
    if comma_list(reads, tokens, open + 1, close, items) {
        exprs_from_first(reads, tokens, taken, open + 1, close, items);
    } else {
        first_within(tokens, taken, open + 1, close, open + 1, close - 1);
        exprs_from_first(reads, tokens, taken, open + 1, close - 1, items);
    }
}

/// Items `items_until` reads under the readings taken from `inner`, the token after the `[` at `open`, up to a `]` at
/// `close`, over a stretch where the parser reads first readings from the `[` to the token after the `]`, are a list's:
/// wherever they close.
proof fn list_items_first(reads: spec_fn(Seq<Token>, int, int, Expr) -> bool, tokens: Seq<Token>, taken: Map<usize, usize>,
    open: int, inner: int)
    requires
        forall|from: int, to: int, one: Expr| #[trigger] reads(tokens, from, to, one)
            ==> expr_first_item(tokens, taken, from, to, one),
        0 <= open <= inner,
        open < tokens.len() ==> inner == open + 1,
    ensures
        forall|close: int, end: int, items: Seq<Expr>| #[trigger] listed_up_to(reads, tokens, inner, close, items, true)
            && #[trigger] first_stretch(tokens, taken, open, end) && end == close + 1
            && kind_in(tokens, close) == TokenKind::RightBracket
            ==> open < close && expressions_in(tokens, open, close, items),
{
    assert forall|from: int, to: int, one: Expr| #[trigger] reads(tokens, from, to, one)
        implies expr_item(tokens, from, to, one) by {
        assert(expr_first_item(tokens, taken, from, to, one));
    }
    assert forall|close: int, end: int, items: Seq<Expr>| #[trigger] listed_up_to(reads, tokens, inner, close, items, true)
        && #[trigger] first_stretch(tokens, taken, open, end) && end == close + 1
        && kind_in(tokens, close) == TokenKind::RightBracket
        implies open < close && expressions_in(tokens, open, close, items) by {
        if comma_list(reads, tokens, inner, close, items) {
            items_in_order(reads, tokens, inner, close, items);
        } else {
            items_in_order(reads, tokens, inner, close - 1, items);
        }
        assert(inner == open + 1);
        first_within(tokens, taken, open, end, open + 1, close);
        exprs_listed_from_first(reads, tokens, taken, open, close, items, true);
    }
}

/// What the parser reads as one item between brackets where it spends no reading again, under the readings taken where
/// it starts: `expr_item`, and where it has taken nothing from its first token to the one after it, an expression
/// asked for anything.
spec fn expr_open_item(tokens: Seq<Token>, taken: Map<usize, usize>, start: int, end: int, read: Expr) -> bool {
    expr_item(tokens, start, end, read)
        && (unread_stretch(tokens, taken, start, end) ==> expr_reads(tokens, Binding::Any, start, end, read))
        && expr_reads_under(tokens, taken, false, Binding::Any, start, end, read)
}

/// The items an item reading reads where the call spends no reading again, under the readings taken where their list
/// starts.
spec fn first_reads_unspent<T>(first: spec_fn(Seq<Token>, Map<usize, usize>, Map<usize, usize>, u64, u64, int, int, Result<T, Refusal>) -> bool,
    taken: Map<usize, usize>) -> spec_fn(Seq<Token>, int, int, T) -> bool {
    |tokens: Seq<Token>, start: int, end: int, read: T| exists|left: u64|
        #[trigger] first(tokens, taken, taken, left, left, start, end, Ok(read))
}

/// What `expr_firsts` reads of the items of a list where nothing is spent is `expr_open_item` under the readings taken
/// where it starts.
proof fn expr_firsts_read_unspent<'t>(taken: Map<usize, usize>)
    ensures
        forall|tokens: Seq<Token>, from: int, to: int, one: Expr<'t>|
            #[trigger] first_reads_unspent(expr_firsts::<'t>(), taken)(tokens, from, to, one)
            ==> expr_open_item(tokens, taken, from, to, one),
{
}

/// Items read under the readings taken where they start, with commas between them, over a stretch where it has taken
/// nothing and spends nothing, are expressions with commas between them.
proof fn exprs_from_open(reads: spec_fn(Seq<Token>, int, int, Expr) -> bool, tokens: Seq<Token>, taken: Map<usize, usize>,
    start: int, end: int, items: Seq<Expr>)
    requires
        forall|from: int, to: int, one: Expr| #[trigger] reads(tokens, from, to, one)
            ==> expr_open_item(tokens, taken, from, to, one),
        comma_list(reads, tokens, start, end, items),
        unread_stretch(tokens, taken, start, end),
    ensures
        exprs_between(tokens, start, end, items),
    decreases items.len(),
{
    assert forall|from: int, to: int, one: Expr| #[trigger] reads(tokens, from, to, one)
        implies expr_item(tokens, from, to, one) by {
        assert(expr_open_item(tokens, taken, from, to, one));
    }
    if items.len() == 1 {
        assert(reads(tokens, start, end, items[0]));
        expr_takes_a_token(tokens, Binding::Any, start, end, items[0]);
    } else {
        let comma = choose|comma: int| #[trigger] kind_in(tokens, comma) == TokenKind::Comma
            && comma_list(reads, tokens, start, comma, items.drop_last()) && reads(tokens, comma + 1, end, items.last());
        assert(reads(tokens, comma + 1, end, items.last()));
        items_in_order(reads, tokens, start, comma, items.drop_last());
        unread_within(tokens, taken, start, end, comma + 1, end);
        expr_takes_a_token(tokens, Binding::Any, comma + 1, end, items.last());
        unread_within(tokens, taken, start, end, start, comma);
        exprs_from_open(reads, tokens, taken, start, comma, items.drop_last());
        assert(kind_in(tokens, comma) == TokenKind::Comma);
    }
}

/// The same between brackets, with perhaps a comma after the last.
proof fn exprs_listed_from_open(reads: spec_fn(Seq<Token>, int, int, Expr) -> bool, tokens: Seq<Token>,
    taken: Map<usize, usize>, open: int, close: int, items: Seq<Expr>, trailing: bool)
    requires
        forall|from: int, to: int, one: Expr| #[trigger] reads(tokens, from, to, one)
            ==> expr_open_item(tokens, taken, from, to, one),
        listed_up_to(reads, tokens, open + 1, close, items, trailing),
        unread_stretch(tokens, taken, open + 1, close),
    ensures
        exprs_listed(tokens, open, close, items, trailing),
        items.len() > 0,
{
    if comma_list(reads, tokens, open + 1, close, items) {
        exprs_from_open(reads, tokens, taken, open + 1, close, items);
    } else {
        unread_within(tokens, taken, open + 1, close, open + 1, close - 1);
        exprs_from_open(reads, tokens, taken, open + 1, close - 1, items);
    }
}

/// Items `items_until` reads under the readings taken from `inner`, the token after the `[` at `open`, up to a `]` at
/// `close`, over a stretch where it has taken nothing from the `[` to the token after the `]`, are a list's:
/// wherever they close.
proof fn list_items_open(reads: spec_fn(Seq<Token>, int, int, Expr) -> bool, tokens: Seq<Token>, taken: Map<usize, usize>,
    open: int, inner: int)
    requires
        forall|from: int, to: int, one: Expr| #[trigger] reads(tokens, from, to, one)
            ==> expr_open_item(tokens, taken, from, to, one),
        0 <= open <= inner,
        open < tokens.len() ==> inner == open + 1,
    ensures
        forall|close: int, end: int, items: Seq<Expr>| #[trigger] listed_up_to(reads, tokens, inner, close, items, true)
            && #[trigger] unread_stretch(tokens, taken, open, end) && end == close + 1
            && kind_in(tokens, close) == TokenKind::RightBracket
            ==> open < close && expressions_in(tokens, open, close, items),
{
    assert forall|from: int, to: int, one: Expr| #[trigger] reads(tokens, from, to, one)
        implies expr_item(tokens, from, to, one) by {
        assert(expr_open_item(tokens, taken, from, to, one));
    }
    assert forall|close: int, end: int, items: Seq<Expr>| #[trigger] listed_up_to(reads, tokens, inner, close, items, true)
        && #[trigger] unread_stretch(tokens, taken, open, end) && end == close + 1
        && kind_in(tokens, close) == TokenKind::RightBracket
        implies open < close && expressions_in(tokens, open, close, items) by {
        if comma_list(reads, tokens, inner, close, items) {
            items_in_order(reads, tokens, inner, close, items);
        } else {
            items_in_order(reads, tokens, inner, close - 1, items);
        }
        assert(inner == open + 1);
        unread_within(tokens, taken, open, end, open + 1, close);
        exprs_listed_from_open(reads, tokens, taken, open, close, items, true);
    }
}

/// One more item after a comma: a list of items with commas between them grows by it, however they are read.
proof fn comma_lists_grow<T>(tokens: Seq<Token>, start: int, comma: int, end: int, items: Seq<T>)
    requires
        items.len() >= 2,
    ensures
        forall|reads: spec_fn(Seq<Token>, int, int, T) -> bool| #[trigger] comma_list(reads, tokens, start, end, items)
            <== comma_list(reads, tokens, start, comma, items.drop_last()) && kind_in(tokens, comma) == TokenKind::Comma
            && reads(tokens, comma + 1, end, items.last()),
{
    assert forall|reads: spec_fn(Seq<Token>, int, int, T) -> bool| comma_list(reads, tokens, start, comma, items.drop_last())
        && kind_in(tokens, comma) == TokenKind::Comma && reads(tokens, comma + 1, end, items.last())
        implies #[trigger] comma_list(reads, tokens, start, end, items) by {
    }
}

/// A reading of an item call, from the readings taken before it and after it, that keeps them wherever the item read
/// once.
spec fn first_keeps<T>(first: spec_fn(Seq<Token>, Map<usize, usize>, Map<usize, usize>, u64, u64, int, int, Result<T, Refusal>) -> bool)
    -> bool {
    forall|tokens: Seq<Token>, before: Map<usize, usize>, after: Map<usize, usize>, left: u64, left_after: u64, start: int,
        end: int, out: Result<T, Refusal>| #[trigger] first(tokens, before, after, left, left_after, start, end, out)
        ==> (once_stretch(tokens, start, end) ==> after == before)
}

/// A reading of an item call that leaves the readings taken as they were, whatever it reads.
spec fn first_same<T>(first: spec_fn(Seq<Token>, Map<usize, usize>, Map<usize, usize>, u64, u64, int, int, Result<T, Refusal>) -> bool)
    -> bool {
    forall|tokens: Seq<Token>, before: Map<usize, usize>, after: Map<usize, usize>, left: u64, left_after: u64, start: int,
        end: int, out: Result<T, Refusal>| #[trigger] first(tokens, before, after, left, left_after, start, end, out)
        ==> after == before
}

/// A reading of an item call that keeps the readings taken wherever the call reads well and spends no reading again.
spec fn first_unspent<T>(first: spec_fn(Seq<Token>, Map<usize, usize>, Map<usize, usize>, u64, u64, int, int, Result<T, Refusal>) -> bool) -> bool {
    forall|tokens: Seq<Token>, before: Map<usize, usize>, after: Map<usize, usize>, left: u64, left_after: u64, start: int,
        end: int, out: Result<T, Refusal>| #[trigger] first(tokens, before, after, left, left_after, start, end, out)
        ==> (out is Ok && left_after == left ==> after == before)
}

/// The items such a reading reads, under the readings taken where their list starts.
spec fn first_reads<T>(first: spec_fn(Seq<Token>, Map<usize, usize>, Map<usize, usize>, u64, u64, int, int, Result<T, Refusal>) -> bool,
    taken: Map<usize, usize>) -> spec_fn(Seq<Token>, int, int, T) -> bool {
    |tokens: Seq<Token>, start: int, end: int, read: T| exists|left: u64, left_after: u64|
        #[trigger] first(tokens, taken, taken, left, left_after, start, end, Ok(read))
}

/// Whatever an item call does, where nothing is promised of it.
spec fn any_firsts<T>() -> spec_fn(Seq<Token>, Map<usize, usize>, Map<usize, usize>, u64, u64, int, int, Result<T, Refusal>) -> bool {
    |tokens: Seq<Token>, before: Map<usize, usize>, after: Map<usize, usize>, left: u64, left_after: u64, start: int, end: int,
        out: Result<T, Refusal>| true
}

/// An item call that leaves the readings taken as they were.
spec fn same_firsts<T>() -> spec_fn(Seq<Token>, Map<usize, usize>, Map<usize, usize>, u64, u64, int, int, Result<T, Refusal>) -> bool {
    |tokens: Seq<Token>, before: Map<usize, usize>, after: Map<usize, usize>, left: u64, left_after: u64, start: int, end: int,
        out: Result<T, Refusal>| after == before
}

/// An expression read as an item: it keeps the readings taken wherever it read once, and what it reads is
/// `expr_first_item` under the readings taken before it.
spec fn expr_firsts<'t>() -> spec_fn(Seq<Token>, Map<usize, usize>, Map<usize, usize>, u64, u64, int, int, Result<Expr<'t>, Refusal>)
    -> bool {
    |tokens: Seq<Token>, before: Map<usize, usize>, after: Map<usize, usize>, left: u64, left_after: u64, start: int,
        end: int, out: Result<Expr<'t>, Refusal>| (once_stretch(tokens, start, end) ==> after == before)
        && (out matches Ok(one) ==> expr_first_item(tokens, before, start, end, one))
        && (out is Ok && left_after == left ==> after == before)
        && (out matches Ok(one) ==> (left_after == left ==> expr_open_item(tokens, before, start, end, one)))
}

/// An item call that leaves the readings taken as they were does, and keeps them wherever it read once.
proof fn same_firsts_keep<T>()
    ensures
        first_same(same_firsts::<T>()),
        first_keeps(same_firsts::<T>()),
        first_unspent(same_firsts::<T>()),
{
}

/// So does an expression read as an item.
proof fn expr_firsts_keep<'t>()
    ensures
        first_keeps(expr_firsts::<'t>()),
        first_unspent(expr_firsts::<'t>()),
{
}

/// What `expr_firsts` reads of the items of a list is `expr_first_item` under the readings taken where it starts.
proof fn expr_firsts_read<'t>(taken: Map<usize, usize>)
    ensures
        forall|tokens: Seq<Token>, from: int, to: int, one: Expr<'t>|
            #[trigger] first_reads(expr_firsts::<'t>(), taken)(tokens, from, to, one)
            ==> expr_first_item(tokens, taken, from, to, one),
{
}

/// A stretch where the parser reads a match first is one where it reads first readings.
proof fn match_first_is_first(tokens: Seq<Token>, taken: Map<usize, usize>)
    ensures
        forall|start: int, end: int| #[trigger] match_first_stretch(tokens, taken, start, end)
            ==> first_stretch(tokens, taken, start, end),
{
    assert forall|start: int, end: int| #[trigger] match_first_stretch(tokens, taken, start, end)
        implies first_stretch(tokens, taken, start, end) by {
        assert forall|at: int| start <= at <= end implies #[trigger] reads_once_at(tokens, at) by {
            if at > start {
                assert(decided_at(tokens, at));
            }
        }
        assert forall|at: usize| start <= at as int <= end && kind_in(tokens, at as int) == TokenKind::Match
            implies !(#[trigger] taken.dom().contains(at)) by {
            if at as int > start {
                assert(decided_at(tokens, at as int));
            }
        }
    }
}

/// A stretch from `start` where the parser reads once, through `at`, is one up to `at` and one from `at`.
proof fn once_split(tokens: Seq<Token>, start: int, at: int)
    ensures
        forall|end: int| #[trigger] once_stretch(tokens, start, end) && start <= at <= end
            ==> once_stretch(tokens, start, at) && once_stretch(tokens, at, end),
{
    assert forall|end: int| #[trigger] once_stretch(tokens, start, end) && start <= at <= end
        implies once_stretch(tokens, start, at) && once_stretch(tokens, at, end) by {
        once_within(tokens, start, end, start, at);
        once_within(tokens, start, end, at, end);
    }
}

@*/

/*@

// ---- types where a body is owed, at the first reading ----

// Where a definition owes a body, the type that ends its signature can have the body right after it, so a `(` or a `[`
// after a name in it may open that body. Quint's grammar lists `Set[T]` and `List[T]` before the name alone and the name
// alone before the rest, so at the first reading a name takes `[...]` only as `Set` or `List` do with one type between
// them, and the type stops before any other `(` or `[` after a name. The right side of `->`, `=>` and an operator
// type's result owe the body too; inside brackets no body is owed, so there types read as above.

/// From `start` to `end`, `end` included, the parser has taken no reading past the first at any token.
spec fn nothing_taken(taken: Map<usize, usize>, start: int, end: int) -> bool {
    forall|at: usize| start <= at as int <= end ==> !(#[trigger] taken.dom().contains(at))
}

/// A stretch where nothing is taken has nothing taken in any stretch inside it.
proof fn nothing_taken_within(taken: Map<usize, usize>, start: int, end: int, from: int, to: int)
    requires
        nothing_taken(taken, start, end),
        start <= from,
        to <= end,
    ensures
        nothing_taken(taken, from, to),
{
}

/// A name read from `start`, with the bracket at `open` after it, that takes it as `Set` or `List` take one type.
spec fn takes_one_at(tokens: Seq<Token>, start: int, open: int, name: QualifiedName) -> bool {
    &&& kind_in(tokens, start) == TokenKind::SetWord || kind_in(tokens, start) == TokenKind::ListWord
    &&& name.rest@.len() == 0
    &&& 0 <= open < tokens.len()
    &&& tokens[open].group.commas == 0
}

/// `type` where a body is owed, asked for `floor`, read from `start` to `end` at the first reading, and stopping
/// where the grammar does.
spec fn owed_type_reads(tokens: Seq<Token>, floor: TypeBinding, start: int, end: int, read: Type) -> bool
    decreases end - start, 4nat,
{
    owed_type_chain_reads(tokens, floor, start, end, read) && !type_goes_on_at(tokens, floor, end)
}

/// Such a type and the links after it as far as `end`, the type after each link owing the body too.
spec fn owed_type_chain_reads(tokens: Seq<Token>, floor: TypeBinding, start: int, end: int, read: Type) -> bool
    decreases end - start, 3nat,
{
    ||| owed_primary_type_reads(tokens, start, end, read)
    ||| 0 <= start < end <= tokens.len() && read.span == span_over(tokens, start, end) && match read.kind {
        TypeKind::Function { argument, result } => exists|link: int| start < link < end
            && #[trigger] kind_in(tokens, link) == TokenKind::Arrow
            && type_tightness(TypeBinding::Function) >= type_tightness(floor)
            && owed_type_chain_reads(tokens, floor, start, link, *argument)
            && owed_type_reads(tokens, TypeBinding::Function, link + 1, end, *result),
        TypeKind::Operator { arguments, result } => arguments@.len() == 1 && exists|link: int| start < link < end
            && #[trigger] kind_in(tokens, link) == TokenKind::FatArrow
            && type_tightness(TypeBinding::Operator) >= type_tightness(floor)
            && owed_type_chain_reads(tokens, floor, start, link, arguments@[0])
            && owed_type_reads(tokens, TypeBinding::Operator, link + 1, end, *result),
        _ => false,
    }
}

/// One of the readings before any link, where a body is owed.
spec fn owed_primary_type_reads(tokens: Seq<Token>, start: int, end: int, read: Type) -> bool
    decreases end - start, 2nat,
{
    &&& 0 <= start < end <= tokens.len()
    &&& read.span == span_over(tokens, start, end)
    &&& owed_primary_type_kind_reads(tokens, start, end, read.kind)
}

/// `int`, `str`, `bool` and a record read as where no body is owed; a `(` and a name as below.
spec fn owed_primary_type_kind_reads(tokens: Seq<Token>, start: int, end: int, kind: TypeKind) -> bool
    decreases end - start, 1nat,
{
    let first = kind_in(tokens, start);
    if !(0 <= start < end) {
        false
    } else {
        ||| (first == TokenKind::IntType || first == TokenKind::StrType || first == TokenKind::BoolType
            || first == TokenKind::LeftBrace) && primary_type_kind_reads(tokens, start, end, kind)
        ||| first == TokenKind::LeftParen && owed_parenthesized_type_reads(tokens, start, end, kind)
        ||| (name_kind(first) || reserved_kind(first)) && owed_named_type_reads(tokens, start, end, kind)
    }
}

/// What a `(` at `start` opens where a body is owed: an operator type, whose result owes the body too, or `()`, a
/// tuple or one type in parentheses, as where none is.
spec fn owed_parenthesized_type_reads(tokens: Seq<Token>, start: int, end: int, kind: TypeKind) -> bool
    decreases end - start, 0nat,
{
    if !(0 <= start && start + 1 < end) {
        false
    } else {
        ||| match kind {
            TypeKind::Operator { arguments, result } => exists|close: int| start < close && close + 1 < end
                && #[trigger] kind_in(tokens, close) == TokenKind::RightParen
                && kind_in(tokens, close + 1) == TokenKind::FatArrow
                && operator_arguments_read(tokens, start, close, arguments@)
                && owed_type_reads(tokens, TypeBinding::Any, close + 2, end, *result),
            _ => false,
        }
        ||| parenthesized_alone(tokens, start, end, kind)
    }
}

/// A type that starts with a name, where a body is owed: a type variable or a qualified name alone, whatever comes after
/// it but for a `[` that `Set` or `List` takes; or `Set` or `List` with one type between their brackets, which reads as
/// where no body is owed.
spec fn owed_named_type_reads(tokens: Seq<Token>, start: int, end: int, kind: TypeKind) -> bool
    decreases end - start, 0nat,
{
    if !(0 <= start < end) {
        false
    } else {
        ||| match kind {
            TypeKind::Variable(variable) => end == start + 1 && kind_in(tokens, start) == TokenKind::LowerName
                && identifier_reads(tokens, start, variable) && kind_in(tokens, end) != TokenKind::DoubleColon,
            TypeKind::Named(name) => the_qualified_name(tokens, start, name) && end == qualified_end(start, name)
                && !(kind_in(tokens, start) == TokenKind::LowerName && name.rest@.len() == 0)
                && !(kind_in(tokens, end) == TokenKind::LeftBracket && takes_one_at(tokens, start, end, name)),
            _ => false,
        }
        ||| (kind_in(tokens, start) == TokenKind::SetWord || kind_in(tokens, start) == TokenKind::ListWord)
            && kind_in(tokens, start + 1) == TokenKind::LeftBracket && start + 1 < tokens.len()
            && tokens[start + 1].group.commas == 0 && named_type_reads(tokens, start, end, kind)
    }
}

/// What the parser promises of a type it reads where a body is owed, at the first reading: that reading, well bracketed.
spec fn owed_type_read(tokens: Seq<Token>, floor: TypeBinding, start: int, end: int, read: Type) -> bool {
    owed_type_reads(tokens, floor, start, end, read) && well_bracketed(kinds_of(tokens), start, end)
}

/// A type read where a body is owed is at least one token.
proof fn owed_type_takes_a_token(tokens: Seq<Token>, floor: TypeBinding, start: int, end: int, read: Type)
    requires
        owed_type_reads(tokens, floor, start, end, read),
    ensures
        0 <= start < end <= tokens.len(),
        read.span == span_over(tokens, start, end),
{
    assert(owed_type_chain_reads(tokens, floor, start, end, read));
    if owed_primary_type_reads(tokens, start, end, read) {
    }
}

/// `int`, `str`, `bool` or a record reads the same where a body is owed.
proof fn owed_like_unowed(tokens: Seq<Token>, from: int, end: int, kind: TypeKind)
    requires
        0 <= from < end,
        kind_in(tokens, from) == TokenKind::IntType || kind_in(tokens, from) == TokenKind::StrType
            || kind_in(tokens, from) == TokenKind::BoolType || kind_in(tokens, from) == TokenKind::LeftBrace,
        primary_type_kind_reads(tokens, from, end, kind),
    ensures
        owed_primary_type_kind_reads(tokens, from, end, kind),
{
}

/// `()`, where no `=>` comes after it, where a body is owed.
proof fn owed_unit(tokens: Seq<Token>, from: int)
    requires
        0 <= from,
        from + 1 < tokens.len(),
        kind_in(tokens, from) == TokenKind::LeftParen,
        kind_in(tokens, from + 1) == TokenKind::RightParen,
        brackets_close(tokens),
        no_fat_arrow_after_close(tokens, from),
        tokens.len() <= usize::MAX,
    ensures
        owed_primary_type_kind_reads(tokens, from, from + 2, TypeKind::Unit),
        parenthesized_alone(tokens, from, from + 2, TypeKind::Unit),
{
    nothing_bracketed(kinds_of(tokens), from + 1);
    no_fat_arrow_after(tokens, from, from + 1);
    assert(parenthesized_alone(tokens, from, from + 2, TypeKind::Unit));
    assert(owed_parenthesized_type_reads(tokens, from, from + 2, TypeKind::Unit));
}

/// `'(' type ')'`, where no `=>` comes after it, where a body is owed.
proof fn owed_in_parentheses(tokens: Seq<Token>, from: int, middle: int, first: Type)
    requires
        0 <= from,
        kind_in(tokens, from) == TokenKind::LeftParen,
        type_read(tokens, TypeBinding::Any, from + 1, middle, first),
        kind_in(tokens, middle) == TokenKind::RightParen,
        brackets_close(tokens),
        no_fat_arrow_after_close(tokens, from),
        tokens.len() <= usize::MAX,
    ensures
        owed_primary_type_kind_reads(tokens, from, middle + 1, first.kind),
        parenthesized_alone(tokens, from, middle + 1, first.kind),
{
    type_takes_a_token(tokens, TypeBinding::Any, from + 1, middle, first);
    no_fat_arrow_after(tokens, from, middle);
    assert(Type { kind: first.kind, span: span_over(tokens, from + 1, middle) } == first);
    assert(parenthesized_alone(tokens, from, middle + 1, first.kind));
    assert(owed_parenthesized_type_reads(tokens, from, middle + 1, first.kind));
}

/// `'(' type ',' type (',' type)* ','? ')'`, where no `=>` comes after it, where a body is owed.
proof fn owed_tuple(tokens: Seq<Token>, from: int, middle: int, close: int, first: Type, later: Seq<Type>, kind: TypeKind)
    requires
        0 <= from,
        kind_in(tokens, from) == TokenKind::LeftParen,
        type_read(tokens, TypeBinding::Any, from + 1, middle, first),
        kind_in(tokens, middle) == TokenKind::Comma,
        types_listed(tokens, middle, close, later, true),
        well_bracketed(kinds_of(tokens), middle + 1, close),
        kind_in(tokens, close) == TokenKind::RightParen,
        brackets_close(tokens),
        no_fat_arrow_after_close(tokens, from),
        tokens.len() <= usize::MAX,
        kind matches TypeKind::Tuple(items) && items@ == seq![first] + later,
    ensures
        owed_primary_type_kind_reads(tokens, from, close + 1, kind),
        parenthesized_alone(tokens, from, close + 1, kind),
{
    let kinds = kinds_of(tokens);
    let items = match kind {
        TypeKind::Tuple(items) => items@,
        _ => seq![],
    };
    type_takes_a_token(tokens, TypeBinding::Any, from + 1, middle, first);
    assert(kinds[middle] == TokenKind::Comma);
    no_bracket(kinds, middle);
    joined(kinds, from + 1, middle, middle + 1);
    joined(kinds, from + 1, middle + 1, close);
    if types_between(tokens, middle + 1, close, later) {
        types_after_first(tokens, from + 1, middle, close, first, later);
    } else {
        types_after_first(tokens, from + 1, middle, close - 1, first, later);
    }
    assert(types_listed(tokens, from, close, items, true));
    no_fat_arrow_after(tokens, from, close);
    assert(parenthesized_alone(tokens, from, close + 1, kind));
    assert(owed_parenthesized_type_reads(tokens, from, close + 1, kind));
}

/// `'(' arguments ')' '=>' type`, the type after `=>` owing the body.
proof fn owed_operator_type(tokens: Seq<Token>, from: int, close: int, end: int, kind: TypeKind)
    requires
        0 <= from < close,
        kind_in(tokens, from) == TokenKind::LeftParen,
        kind_in(tokens, close) == TokenKind::RightParen,
        kind_in(tokens, close + 1) == TokenKind::FatArrow,
        well_bracketed(kinds_of(tokens), from + 1, close),
        kind matches TypeKind::Operator { arguments, result } && operator_arguments_read(tokens, from, close, arguments@)
            && owed_type_read(tokens, TypeBinding::Any, close + 2, end, *result),
    ensures
        owed_primary_type_kind_reads(tokens, from, end, kind),
        well_bracketed(kinds_of(tokens), from, end),
        end <= tokens.len(),
{
    let kinds = kinds_of(tokens);
    match kind {
        TypeKind::Operator { arguments: _, result } => {
            owed_type_takes_a_token(tokens, TypeBinding::Any, close + 2, end, *result);
        },
        _ => {},
    }
    assert(kind_in(tokens, close) == TokenKind::RightParen);
    assert(owed_parenthesized_type_reads(tokens, from, end, kind));
    assert(kinds[from] == TokenKind::LeftParen);
    assert(kinds[close] == TokenKind::RightParen);
    assert(kinds[close + 1] == TokenKind::FatArrow);
    wrapped(kinds, from, close);
    no_bracket(kinds, close + 1);
    joined(kinds, from, close + 1, close + 2);
    joined(kinds, from, close + 2, end);
}

/// A type variable, or a qualified name alone, but where `Set` or `List` takes the `[` after it.
proof fn owed_named_alone(tokens: Seq<Token>, from: int, name: QualifiedName, kind: TypeKind)
    requires
        the_qualified_name(tokens, from, name),
        !(kind_in(tokens, qualified_end(from, name)) == TokenKind::LeftBracket
            && takes_one_at(tokens, from, qualified_end(from, name), name)),
        kind == if kind_in(tokens, from) == TokenKind::LowerName && name.rest@.len() == 0 {
            TypeKind::Variable(name.first)
        } else {
            TypeKind::Named(name)
        },
    ensures
        owed_primary_type_kind_reads(tokens, from, qualified_end(from, name), kind),
        well_bracketed(kinds_of(tokens), from, qualified_end(from, name)),
        qualified_end(from, name) <= tokens.len(),
{
    qualified_name_well_bracketed(tokens, from, name);
    assert(identifier_reads(tokens, from, name.first));
    assert(owed_named_type_reads(tokens, from, qualified_end(from, name), kind));
}

/// `Set[T]` or `List[T]` with one type between the brackets, or what `Set` or `List` takes with no comma right inside
/// them, as where no body is owed.
proof fn owed_applied(tokens: Seq<Token>, from: int, name: QualifiedName, close: int, arguments: Seq<Type>, kind: TypeKind)
    requires
        the_qualified_name(tokens, from, name),
        kind_in(tokens, qualified_end(from, name)) == TokenKind::LeftBracket,
        takes_one_at(tokens, from, qualified_end(from, name), name),
        types_listed(tokens, qualified_end(from, name), close, arguments, false),
        well_bracketed(kinds_of(tokens), qualified_end(from, name) + 1, close),
        kind_in(tokens, close) == TokenKind::RightBracket,
        arguments.len() == 1 && name.rest@.len() == 0 && kind_in(tokens, from) == TokenKind::SetWord
            && kind == TypeKind::Set(Box::new(arguments[0]))
            || arguments.len() == 1 && name.rest@.len() == 0 && kind_in(tokens, from) == TokenKind::ListWord
                && kind == TypeKind::List(Box::new(arguments[0]))
            || !(arguments.len() == 1 && name.rest@.len() == 0 && (kind_in(tokens, from) == TokenKind::SetWord
                || kind_in(tokens, from) == TokenKind::ListWord))
                && (kind matches TypeKind::Application { constructor, arguments: listed } && constructor == name
                    && listed@ == arguments),
    ensures
        owed_primary_type_kind_reads(tokens, from, close + 1, kind),
        well_bracketed(kinds_of(tokens), from, close + 1),
        close + 1 <= tokens.len(),
{
    applied(tokens, from, name, close, arguments, kind);
    assert(qualified_end(from, name) == from + 1);
    assert(named_type_reads(tokens, from, close + 1, kind));
    assert(owed_named_type_reads(tokens, from, close + 1, kind));
}

/// A reading before any link starts a chain, where a body is owed.
proof fn owed_primary_starts_chain(tokens: Seq<Token>, floor: TypeBinding, from: int, end: int, read: Type)
    requires
        0 <= from < end <= tokens.len(),
        read.span == span_over(tokens, from, end),
        owed_primary_type_kind_reads(tokens, from, end, read.kind),
    ensures
        owed_type_chain_reads(tokens, floor, from, end, read),
{
    assert(owed_primary_type_reads(tokens, from, end, read));
}

/// A chain goes on by a link to the type after it, where a body is owed.
proof fn owed_linked(tokens: Seq<Token>, floor: TypeBinding, from: int, link: int, end: int, before: Type, right: Type, holds: TypeBinding, read: Type)
    requires
        owed_type_chain_reads(tokens, floor, from, link, before),
        well_bracketed(kinds_of(tokens), from, link),
        from < link,
        holds == TypeBinding::Function && kind_in(tokens, link) == TokenKind::Arrow
            || holds == TypeBinding::Operator && kind_in(tokens, link) == TokenKind::FatArrow,
        type_tightness(holds) >= type_tightness(floor),
        owed_type_read(tokens, holds, link + 1, end, right),
        read.span == span_over(tokens, from, end),
        match read.kind {
            TypeKind::Function { argument, result } => holds == TypeBinding::Function && *argument == before && *result == right,
            TypeKind::Operator { arguments, result } => holds == TypeBinding::Operator && arguments@.len() == 1
                && arguments@[0] == before && *result == right,
            _ => false,
        },
    ensures
        owed_type_chain_reads(tokens, floor, from, end, read),
        well_bracketed(kinds_of(tokens), from, end),
        end <= tokens.len(),
{
    let kinds = kinds_of(tokens);
    owed_type_takes_a_token(tokens, holds, link + 1, end, right);
    assert(kind_in(tokens, link) == TokenKind::Arrow || kind_in(tokens, link) == TokenKind::FatArrow);
    assert(owed_type_chain_reads(tokens, floor, from, end, read));
    assert(kinds[link] == tokens[link].kind);
    no_bracket(kinds, link);
    joined(kinds, from, link, link + 1);
    joined(kinds, from, link + 1, end);
}

@*/

/*@

// ---- a definition's head, where a body is owed, at the first reading ----

/// The qualifier one word names.
spec fn qualifier_word(kind: TokenKind) -> Option<Qualifier> {
    if kind == TokenKind::Val {
        Some(Qualifier::Val)
    } else if kind == TokenKind::Def {
        Some(Qualifier::Def)
    } else if kind == TokenKind::Action {
        Some(Qualifier::Action)
    } else if kind == TokenKind::Run {
        Some(Qualifier::Run)
    } else if kind == TokenKind::Temporal {
        Some(Qualifier::Temporal)
    } else if kind == TokenKind::Nondet {
        Some(Qualifier::Nondet)
    } else {
        None
    }
}

/// `qualifier` from `start` to `end`: `pure val`, `pure def`, or one word that names one.
spec fn qualifier_reads(tokens: Seq<Token>, start: int, end: int, qualifier: Qualifier) -> bool {
    if kind_in(tokens, start) == TokenKind::Pure {
        end == start + 2 && (kind_in(tokens, start + 1) == TokenKind::Val && qualifier == Qualifier::PureVal
            || kind_in(tokens, start + 1) == TokenKind::Def && qualifier == Qualifier::PureDef)
    } else {
        end == start + 1 && qualifier_word(kind_in(tokens, start)) == Some(qualifier)
    }
}

/// A record pattern's names, each read as `plain_name` reads it: a qualified name, complained of if it is qualified,
/// whose first part is the name.
spec fn pattern_name_items<'t>() -> spec_fn(Seq<Token>, int, int, Name<'t>) -> bool {
    |tokens: Seq<Token>, start: int, end: int, label: Name<'t>| exists|name: QualifiedName<'t>|
        #[trigger] the_qualified_name(tokens, start, name) && name.first == label && end == qualified_end(start, name)
}

/// A pattern a `val` takes apart, from `start` to `end`: `'(' binder (',' binder)+ ')'` or `'{' name (',' name)* '}'`.
spec fn pattern_reads(tokens: Seq<Token>, start: int, end: int, pattern: Pattern) -> bool {
    match pattern {
        Pattern::Record(names) => kind_in(tokens, start) == TokenKind::LeftBrace && start + 1 < end
            && kind_in(tokens, end - 1) == TokenKind::RightBrace
            && listed_up_to(pattern_name_items(), tokens, start + 1, end - 1, names@, false),
        Pattern::Tuple(binders) => kind_in(tokens, start) == TokenKind::LeftParen && start + 1 < end
            && kind_in(tokens, end - 1) == TokenKind::RightParen && binders@.len() != 1
            && listed_up_to(binder_items(), tokens, start + 1, end - 1, binders@, false),
    }
}

/// An annotated parameter `binder ':' type`, the type read as where no body is owed.
spec fn annotated_parameter_items<'t>() -> spec_fn(Seq<Token>, int, int, AnnotatedParameter<'t>) -> bool {
    |tokens: Seq<Token>, start: int, end: int, parameter: AnnotatedParameter<'t>| exists|colon: int|
        #[trigger] binder_reads(tokens, start, colon, parameter.binder) && kind_in(tokens, colon) == TokenKind::Colon
        && type_read(tokens, TypeBinding::Any, colon + 1, end, parameter.annotation)
}

/// What `parameter_shape` finds of the binders from `at` in the `(` that `close` closes: annotated parameters where a
/// `:` comes after one, plain ones where `close` comes after one or after a comma after one, and neither where anything
/// else does or no binder starts.
spec fn shape_from(tokens: Seq<Token>, at: int, close: Option<usize>) -> ParameterShape
    decreases tokens.len() + 1 - at,
{
    match binder_ends_at(tokens, at) {
        None => ParameterShape::Neither,
        Some(end) => if kind_in(tokens, end) == TokenKind::Colon {
            ParameterShape::Annotated
        } else if kind_in(tokens, end) == TokenKind::RightParen && (close matches Some(c) && c as int == end) {
            ParameterShape::Plain
        } else if kind_in(tokens, end) != TokenKind::Comma {
            ParameterShape::Neither
        } else if close matches Some(c) && c as int == end + 1 {
            ParameterShape::Plain
        } else if at < end + 1 <= tokens.len() {
            shape_from(tokens, end + 1, close)
        } else {
            ParameterShape::Neither
        }
    }
}

/// What `parameter_shape` says of the `(` at `open` after a definition's name: plain where `()` stands, else what it
/// finds of the binders in it.
spec fn parameter_shape_at(tokens: Seq<Token>, open: int) -> ParameterShape {
    if kind_in(tokens, open + 1) == TokenKind::RightParen {
        ParameterShape::Plain
    } else {
        shape_from(tokens, open + 1, if 0 <= open < tokens.len() { tokens[open].group.close } else { None })
    }
}

/// `'(' annotated parameters ')' ':' type` from `start` to `end`, the parameters with commas between them and perhaps
/// one after the last, the result owing the body where `owed` says so.
spec fn annotated_signature_reads(tokens: Seq<Token>, start: int, end: int, signature: Signature, owed: bool) -> bool {
    kind_in(tokens, start) == TokenKind::LeftParen && match signature {
        Signature::Annotated { parameters, result } => exists|close: int| start < close
            && #[trigger] kind_in(tokens, close) == TokenKind::RightParen
            && listed_up_to(annotated_parameter_items(), tokens, start + 1, close, parameters@, true)
            && kind_in(tokens, close + 1) == TokenKind::Colon
            && (owed ==> owed_type_read(tokens, TypeBinding::Any, close + 2, end, result))
            && (!owed ==> type_read(tokens, TypeBinding::Any, close + 2, end, result)),
        _ => false,
    }
}

/// An annotated signature's parts from the `(` at `start`, its `)` at `close`, to `end`: so the signature reads. The
/// signature is a parameter, so that the reading's choice of its `)` can name its fields.
proof fn annotated_signature_read(tokens: Seq<Token>, start: int, close: int, end: int, signature: Signature, owed: bool)
    requires
        kind_in(tokens, start) == TokenKind::LeftParen,
        signature matches Signature::Annotated { parameters, result } && start < close
            && kind_in(tokens, close) == TokenKind::RightParen
            && listed_up_to(annotated_parameter_items(), tokens, start + 1, close, parameters@, true)
            && kind_in(tokens, close + 1) == TokenKind::Colon
            && (owed ==> owed_type_read(tokens, TypeBinding::Any, close + 2, end, result))
            && (!owed ==> type_read(tokens, TypeBinding::Any, close + 2, end, result)),
    ensures
        annotated_signature_reads(tokens, start, end, signature, owed),
{
}

/// Plain parameters from `start` up to `after`, where no body is owed or at the first reading where one is: in
/// parentheses where `parameter_shape` finds them plain, `()` or binders with commas between them and perhaps one after
/// the last, else none.
spec fn plain_parameters_read(tokens: Seq<Token>, start: int, after: int, parameters: Seq<Binder>) -> bool {
    if kind_in(tokens, start) == TokenKind::LeftParen && parameter_shape_at(tokens, start) == ParameterShape::Plain {
        ||| kind_in(tokens, start + 1) == TokenKind::RightParen && parameters.len() == 0 && after == start + 2
        ||| kind_in(tokens, start + 1) != TokenKind::RightParen && start + 1 < after
            && kind_in(tokens, after - 1) == TokenKind::RightParen
            && listed_up_to(binder_items(), tokens, start + 1, after - 1, parameters, true)
    } else {
        parameters.len() == 0 && after == start
    }
}

/// `':' type` from `at` to `end`, the type owing the body where `owed` says so, or no annotation where no `:` stands at
/// `at`.
spec fn annotation_read(tokens: Seq<Token>, at: int, end: int, annotation: Option<Type>, owed: bool) -> bool {
    if kind_in(tokens, at) == TokenKind::Colon {
        annotation matches Some(read) && (owed ==> owed_type_read(tokens, TypeBinding::Any, at + 1, end, read))
            && (!owed ==> type_read(tokens, TypeBinding::Any, at + 1, end, read))
    } else {
        annotation is None && end == at
    }
}

/// The parameters and annotation after a definition's name from `start` to `end`, where a body is owed at the first
/// reading if `owed` says so: annotated parameters where `parameter_shape` finds them, else plain ones or none, and then
/// perhaps an annotation.
spec fn signature_reads(tokens: Seq<Token>, start: int, end: int, signature: Signature, owed: bool) -> bool {
    if kind_in(tokens, start) == TokenKind::LeftParen && parameter_shape_at(tokens, start) == ParameterShape::Annotated {
        annotated_signature_reads(tokens, start, end, signature, owed)
    } else {
        signature matches Signature::Plain { parameters, annotation } && exists|after: int|
            #[trigger] plain_parameters_read(tokens, start, after, parameters@)
            && annotation_read(tokens, after, end, annotation, owed)
    }
}

// ---- a definition ----

/// The token after a definition's qualifier from `start`.
spec fn qualifier_end(tokens: Seq<Token>, start: int) -> int {
    if kind_in(tokens, start) == TokenKind::Pure {
        start + 2
    } else {
        start + 1
    }
}

/// A `;` may stand at `at`, and what reads up to `at` ends at `end`, past it if it does.
spec fn then_semicolon(tokens: Seq<Token>, at: int, end: int) -> bool {
    if kind_in(tokens, at) == TokenKind::Semicolon {
        end == at + 1
    } else {
        end == at
    }
}

/// The expression a definition gives, from `start`, asked for anything, and perhaps a `;` after it, up to `end`.
spec fn value_then_end(tokens: Seq<Token>, start: int, end: int, value: Expr) -> bool
    decreases end - start, 6nat,
{
    exists|value_ends: int| #[trigger] then_semicolon(tokens, value_ends, end) && start <= value_ends
        && expr_reads(tokens, Binding::Any, start, value_ends, value)
}

/// A definition from `start` to `end`, where a body is owed at the first reading if `owed` says so: a `val` or a
/// `pure val` with a `(` or a `{` after it takes a pattern apart, `pattern '=' expr`; any other is `qualifier name
/// signature ('=' expr)?`; either perhaps with a `;` after it.
spec fn definition_reads(tokens: Seq<Token>, start: int, end: int, definition: Definition, owed: bool) -> bool
    decreases end - start, 0nat,
{
    &&& 0 <= start < end
    &&& match definition {
        Definition::Destructuring(apart) => apart.span == span_over(tokens, start, end)
            && qualifier_reads(tokens, start, qualifier_end(tokens, start),
                if apart.pure { Qualifier::PureVal } else { Qualifier::Val })
            && (kind_in(tokens, qualifier_end(tokens, start)) == TokenKind::LeftParen
                || kind_in(tokens, qualifier_end(tokens, start)) == TokenKind::LeftBrace)
            && exists|equal: int| #[trigger] pattern_reads(tokens, qualifier_end(tokens, start), equal, apart.pattern)
                && qualifier_end(tokens, start) < equal && equal < end && kind_in(tokens, equal) == TokenKind::Equal
                && value_then_end(tokens, equal + 1, end, apart.value),
        Definition::Operator(operator) => operator.span == span_over(tokens, start, end)
            && qualifier_reads(tokens, start, qualifier_end(tokens, start), operator.qualifier)
            && !((operator.qualifier == Qualifier::Val || operator.qualifier == Qualifier::PureVal)
                && (kind_in(tokens, qualifier_end(tokens, start)) == TokenKind::LeftParen
                    || kind_in(tokens, qualifier_end(tokens, start)) == TokenKind::LeftBrace))
            && after_dot_reads(tokens, qualifier_end(tokens, start), operator.name)
            && exists|signed: int| #[trigger] signature_reads(tokens, qualified_end(qualifier_end(tokens, start),
                operator.name), signed, operator.signature, owed)
                && qualified_end(qualifier_end(tokens, start), operator.name) <= signed
                && match operator.body {
                    Some(value) => kind_in(tokens, signed) == TokenKind::Equal && signed < end
                        && value_then_end(tokens, signed + 1, end, value),
                    None => kind_in(tokens, signed) != TokenKind::Equal && then_semicolon(tokens, signed, end),
                },
    }
}

/// Definitions one after another from `start` to `end`, each read where a body is owed at the first reading.
spec fn definitions_listed(tokens: Seq<Token>, start: int, end: int, definitions: Seq<Definition>) -> bool
    decreases end - start, 1nat,
{
    if definitions.len() == 0 {
        end == start
    } else {
        exists|at: int| start <= at < end && definition_word(#[trigger] kind_in(tokens, at))
            && definitions_listed(tokens, start, at, definitions.drop_last())
            && definition_reads(tokens, at, end, definitions.last(), true)
    }
}

/// Definitions and then the body they owe, from `start` to `end`: `definition+ expr`, the definitions read where a body
/// is owed, at the first reading, the body asked for anything where no word a definition opens with stands.
spec fn let_reads(tokens: Seq<Token>, start: int, end: int, kind: ExprKind) -> bool
    decreases end - start, 1nat,
{
    match kind {
        ExprKind::Let { definitions, body } => definitions@.len() > 0 && exists|mid: int| start < mid < end
            && !definition_word(#[trigger] kind_in(tokens, mid)) && definitions_listed(tokens, start, mid, definitions@)
            && expr_reads(tokens, Binding::Any, mid, end, *body),
        _ => false,
    }
}

@*/

/*@

// ---- where a body is owed, at the first reading ----

// Where a definition owes a body, the parser asks at each place a body could open whether what stands goes on instead,
// and its first reading goes on, as where none is owed. At `match` with a `(` next its first reading is the call, which
// where none is owed it is only where no `{` comes after the bracket that closes it. So where it has taken no reading
// past the first at any token, and at each `match` with a `(` next no `{` comes after the bracket that closes it, an
// expression where a body is owed reads as one where none is.

/// From `start` to `end`, `end` included, the parser has taken no reading past the first at any token, and at each
/// `match` with a `(` next no `{` comes after the bracket that closes it.
spec fn unread_stretch(tokens: Seq<Token>, taken: Map<usize, usize>, start: int, end: int) -> bool {
    &&& nothing_taken(taken, start, end)
    &&& forall|at: int| start <= at <= end ==> #[trigger] match_reads_alike_at(tokens, at)
}

/// At `at`, a `match` reads the same whether or not a body is owed: no `match` with a `(` next stands there, or no `{`
/// comes after the bracket that closes that `(`.
spec fn match_reads_alike_at(tokens: Seq<Token>, at: int) -> bool {
    kind_in(tokens, at) == TokenKind::Match && kind_in(tokens, at + 1) == TokenKind::LeftParen ==> match_calls_at(tokens, at)
}

/// Such a stretch is one in any stretch inside it.
proof fn unread_within(tokens: Seq<Token>, taken: Map<usize, usize>, start: int, end: int, from: int, to: int)
    requires
        start <= from,
        to <= end,
    ensures
        unread_stretch(tokens, taken, start, end) ==> unread_stretch(tokens, taken, from, to),
{
}

/// So from any token after its first.
proof fn unread_from(tokens: Seq<Token>, taken: Map<usize, usize>, start: int, from: int)
    requires
        start <= from,
    ensures
        forall|end: int| #[trigger] unread_stretch(tokens, taken, start, end) ==> unread_stretch(tokens, taken, from, end),
{
    assert forall|end: int| #[trigger] unread_stretch(tokens, taken, start, end) implies unread_stretch(tokens, taken, from, end) by {
        unread_within(tokens, taken, start, end, from, end);
    }
}

@*/

/*@

// ---- one reading of a type where a body is owed ----

/// A chain read to `end` whose last link is at `link`: a chain before it, and after it the type the link holds.
spec fn owed_linked_at(tokens: Seq<Token>, floor: TypeBinding, start: int, link: int, end: int, read: Type) -> bool {
    &&& 0 <= start < link < end <= tokens.len()
    &&& read.span == span_over(tokens, start, end)
    &&& match read.kind {
        TypeKind::Function { argument, result } => kind_in(tokens, link) == TokenKind::Arrow
            && type_tightness(TypeBinding::Function) >= type_tightness(floor)
            && owed_type_chain_reads(tokens, floor, start, link, *argument)
            && owed_type_reads(tokens, TypeBinding::Function, link + 1, end, *result),
        TypeKind::Operator { arguments, result } => arguments@.len() == 1 && kind_in(tokens, link) == TokenKind::FatArrow
            && type_tightness(TypeBinding::Operator) >= type_tightness(floor)
            && owed_type_chain_reads(tokens, floor, start, link, arguments@[0])
            && owed_type_reads(tokens, TypeBinding::Operator, link + 1, end, *result),
        _ => false,
    }
}

/// `node`, read from `start` to `at`, is on the left spine of the chain `read` read to `end`: it is that chain, or is
/// on the spine of what the chain's last link joins on to.
spec fn owed_on_spine(tokens: Seq<Token>, floor: TypeBinding, start: int, at: int, node: Type, end: int, read: Type) -> bool
    decreases end - at,
{
    if at == end {
        node == read
    } else {
        at < end && exists|link: int| at <= link < end && #[trigger] owed_linked_at(tokens, floor, start, link, end, read)
            && owed_on_spine(tokens, floor, start, at, node, link, left_of(read))
    }
}

/// A chain linked at `link`: its parts, and that the floor lets a chain go on there.
proof fn owed_link_parts(tokens: Seq<Token>, floor: TypeBinding, start: int, link: int, end: int, read: Type)
    requires
        owed_linked_at(tokens, floor, start, link, end, read),
    ensures
        owed_type_chain_reads(tokens, floor, start, link, left_of(read)),
        owed_type_reads(tokens, link_binding(read), link + 1, end, right_of(read)),
        type_link(kind_in(tokens, link)) == Some(link_binding(read)),
        type_goes_on_at(tokens, floor, link),
{
}

/// A chain that is no reading before any link has a last link.
proof fn owed_chain_linked(tokens: Seq<Token>, floor: TypeBinding, start: int, end: int, read: Type) -> (link: int)
    requires
        owed_type_chain_reads(tokens, floor, start, end, read),
        !owed_primary_type_reads(tokens, start, end, read),
    ensures
        owed_linked_at(tokens, floor, start, link, end, read),
{
    match read.kind {
        TypeKind::Function { argument, result } => choose|link: int| start < link < end
            && #[trigger] kind_in(tokens, link) == TokenKind::Arrow
            && type_tightness(TypeBinding::Function) >= type_tightness(floor)
            && owed_type_chain_reads(tokens, floor, start, link, *argument)
            && owed_type_reads(tokens, TypeBinding::Function, link + 1, end, *result),
        TypeKind::Operator { arguments, result } => choose|link: int| start < link < end
            && #[trigger] kind_in(tokens, link) == TokenKind::FatArrow
            && type_tightness(TypeBinding::Operator) >= type_tightness(floor)
            && owed_type_chain_reads(tokens, floor, start, link, arguments@[0])
            && owed_type_reads(tokens, TypeBinding::Operator, link + 1, end, *result),
        _ => 0,
    }
}

/// A chain's reading before any link is on its spine, at the bottom.
proof fn owed_spine_bottom(tokens: Seq<Token>, floor: TypeBinding, start: int, end: int, read: Type) -> (bottom: (int, Type))
    requires
        owed_type_chain_reads(tokens, floor, start, end, read),
    ensures
        start < bottom.0 <= end,
        owed_primary_type_reads(tokens, start, bottom.0, bottom.1),
        owed_on_spine(tokens, floor, start, bottom.0, bottom.1, end, read),
    decreases end - start,
{
    if owed_primary_type_reads(tokens, start, end, read) {
        assert(owed_on_spine(tokens, floor, start, end, read, end, read));
        (end, read)
    } else {
        let link = owed_chain_linked(tokens, floor, start, end, read);
        owed_link_parts(tokens, floor, start, link, end, read);
        let (at, bottom) = owed_spine_bottom(tokens, floor, start, link, left_of(read));
        assert(owed_on_spine(tokens, floor, start, at, bottom, end, read));
        (at, bottom)
    }
}

/// Above a node on a chain's spine short of its end, the next node up links it on, right after it.
proof fn owed_spine_step<'t>(tokens: Seq<Token>, floor: TypeBinding, start: int, at: int, node: Type<'t>, end: int, read: Type<'t>) -> (next: (int, Type<'t>))
    requires
        owed_on_spine(tokens, floor, start, at, node, end, read),
        at < end,
    ensures
        at < next.0 <= end,
        owed_on_spine(tokens, floor, start, next.0, next.1, end, read),
        owed_linked_at(tokens, floor, start, at, next.0, next.1),
        left_of(next.1) == node,
    decreases end - at,
{
    let link = choose|link: int| at <= link < end && #[trigger] owed_linked_at(tokens, floor, start, link, end, read)
        && owed_on_spine(tokens, floor, start, at, node, link, left_of(read));
    assert(owed_on_spine(tokens, floor, start, end, read, end, read));
    if link == at {
        assert(owed_on_spine(tokens, floor, start, at, node, at, left_of(read)));
        (end, read)
    } else {
        let (next_end, next) = owed_spine_step(tokens, floor, start, at, node, link, left_of(read));
        assert(owed_on_spine(tokens, floor, start, next_end, next, end, read));
        (next_end, next)
    }
}

/// Two chains linked at one token, to one end, by alike parts, are alike.
proof fn owed_links_alike(tokens: Seq<Token>, floor: TypeBinding, start: int, link: int, end: int, one: Type, other: Type)
    requires
        owed_linked_at(tokens, floor, start, link, end, one),
        owed_linked_at(tokens, floor, start, link, end, other),
        same_type(left_of(one), left_of(other)),
        same_type(right_of(one), right_of(other)),
    ensures
        same_type(one, other),
{
    match (one.kind, other.kind) {
        (TypeKind::Operator { arguments: a, result: _ }, TypeKind::Operator { arguments: b, result: _ }) => {
            assert forall|item: int| 0 <= item < a@.len() implies same_type(#[trigger] a@[item], b@[item]) by {
                assert(item == 0);
            }
        },
        _ => {},
    }
}

/// A type where a body is owed reads one way at the first reading: two readings asked for one floor from one token
/// stop at one token, and are the same tree but for the text of their names.
proof fn one_owed_type(tokens: Seq<Token>, floor: TypeBinding, start: int, end1: int, one: Type, end2: int, other: Type)
    requires
        owed_type_reads(tokens, floor, start, end1, one),
        owed_type_reads(tokens, floor, start, end2, other),
    ensures
        end1 == end2,
        same_type(one, other),
    decreases tokens.len() - start, 10int, 0int,
{
    owed_type_takes_a_token(tokens, floor, start, end1, one);
    if end1 <= end2 {
        let node = owed_chain_prefix(tokens, floor, start, end1, one, end2, other);
        assert(owed_on_spine(tokens, floor, start, end1, node, end2, other));
    } else {
        owed_chain_prefix(tokens, floor, start, end2, other, end1, one);
    }
}

/// Two chains asked for one floor from one token: the one that ends first is alike to a node on the other's spine,
/// and if it ends short of the other, the floor lets a link go on where it ends.
proof fn owed_chain_prefix<'t>(tokens: Seq<Token>, floor: TypeBinding, start: int, end1: int, one: Type<'t>, end2: int, other: Type<'t>) -> (node: Type<'t>)
    requires
        owed_type_chain_reads(tokens, floor, start, end1, one),
        owed_type_chain_reads(tokens, floor, start, end2, other),
        end1 <= end2,
    ensures
        owed_on_spine(tokens, floor, start, end1, node, end2, other),
        same_type(one, node),
        end1 < end2 ==> type_goes_on_at(tokens, floor, end1),
    decreases tokens.len() - start, 9int, end1 - start,
{
    if owed_primary_type_reads(tokens, start, end1, one) {
        let (at, bottom) = owed_spine_bottom(tokens, floor, start, end2, other);
        owed_primary_alike(tokens, start, end1, one, at, bottom);
        if end1 < end2 {
            let (next_end, next) = owed_spine_step(tokens, floor, start, end1, bottom, end2, other);
            owed_link_parts(tokens, floor, start, end1, next_end, next);
        }
        bottom
    } else {
        let link = owed_chain_linked(tokens, floor, start, end1, one);
        owed_link_parts(tokens, floor, start, link, end1, one);
        let below = owed_chain_prefix(tokens, floor, start, link, left_of(one), end2, other);
        let (next_end, next) = owed_spine_step(tokens, floor, start, link, below, end2, other);
        owed_link_parts(tokens, floor, start, link, next_end, next);
        owed_type_takes_a_token(tokens, link_binding(one), link + 1, end1, right_of(one));
        one_owed_type(tokens, link_binding(one), link + 1, end1, right_of(one), next_end, right_of(next));
        owed_links_alike(tokens, floor, start, link, end1, one, next);
        if end1 < end2 {
            let (after_end, after) = owed_spine_step(tokens, floor, start, end1, next, end2, other);
            owed_link_parts(tokens, floor, start, end1, after_end, after);
        }
        next
    }
}

/// A reading before any link reads one way where a body is owed.
proof fn owed_primary_alike(tokens: Seq<Token>, start: int, end1: int, one: Type, end2: int, other: Type)
    requires
        owed_primary_type_reads(tokens, start, end1, one),
        owed_primary_type_reads(tokens, start, end2, other),
    ensures
        end1 == end2,
        same_type(one, other),
    decreases tokens.len() - start, 8int, 0int,
{
    let first = kind_in(tokens, start);
    assert(owed_primary_type_kind_reads(tokens, start, end1, one.kind));
    assert(owed_primary_type_kind_reads(tokens, start, end2, other.kind));
    if first == TokenKind::IntType || first == TokenKind::StrType || first == TokenKind::BoolType
        || first == TokenKind::LeftBrace {
        assert(primary_type_reads(tokens, start, end1, one));
        assert(primary_type_reads(tokens, start, end2, other));
        primary_alike(tokens, start, end1, one, end2, other);
    } else if first == TokenKind::LeftParen {
        assert(owed_parenthesized_type_reads(tokens, start, end1, one.kind));
        assert(owed_parenthesized_type_reads(tokens, start, end2, other.kind));
        owed_paren_alike(tokens, start, end1, one, end2, other);
    } else if name_kind(first) || reserved_kind(first) {
        assert(owed_named_type_reads(tokens, start, end1, one.kind));
        assert(owed_named_type_reads(tokens, start, end2, other.kind));
        owed_named_alike(tokens, start, end1, one, end2, other);
    }
}

/// `'(' arguments ')' '=>' type` from the `(` at `start`, its `)` at `close`, the type after `=>` owing the body.
spec fn owed_operator_closes_at(tokens: Seq<Token>, start: int, close: int, end: int, kind: TypeKind) -> bool {
    match kind {
        TypeKind::Operator { arguments, result } => start < close && close + 1 < end
            && kind_in(tokens, close) == TokenKind::RightParen && kind_in(tokens, close + 1) == TokenKind::FatArrow
            && operator_arguments_read(tokens, start, close, arguments@)
            && owed_type_reads(tokens, TypeBinding::Any, close + 2, end, *result),
        _ => false,
    }
}

/// Where an operator's `)` is, where a body is owed, if a `(` at `start` reads as an operator's, and else that it
/// reads as no operator's.
proof fn owed_operator_close(tokens: Seq<Token>, start: int, end: int, kind: TypeKind) -> (close: int)
    requires
        owed_parenthesized_type_reads(tokens, start, end, kind),
    ensures
        0 <= start,
        start + 1 < end,
        owed_operator_closes_at(tokens, start, close, end, kind) || parenthesized_alone(tokens, start, end, kind),
{
    match kind {
        TypeKind::Operator { arguments, result } => if exists|close: int| start < close && close + 1 < end
            && #[trigger] kind_in(tokens, close) == TokenKind::RightParen
            && kind_in(tokens, close + 1) == TokenKind::FatArrow
            && operator_arguments_read(tokens, start, close, arguments@)
            && owed_type_reads(tokens, TypeBinding::Any, close + 2, end, *result) {
            choose|close: int| start < close && close + 1 < end
                && #[trigger] kind_in(tokens, close) == TokenKind::RightParen
                && kind_in(tokens, close + 1) == TokenKind::FatArrow
                && operator_arguments_read(tokens, start, close, arguments@)
                && owed_type_reads(tokens, TypeBinding::Any, close + 2, end, *result)
        } else {
            0
        },
        _ => 0,
    }
}

/// A `(` read as an operator's where a body is owed is read as no other parenthesis.
proof fn owed_operator_alone(tokens: Seq<Token>, start: int, close: int, end1: int, kind1: TypeKind, end2: int, kind2: TypeKind)
    requires
        0 <= start,
        owed_operator_closes_at(tokens, start, close, end1, kind1),
        parenthesized_alone(tokens, start, end2, kind2),
    ensures
        false,
{
    let arguments = match kind1 {
        TypeKind::Operator { arguments, result: _ } => arguments@,
        _ => seq![],
    };
    assert(operator_arguments_read(tokens, start, close, arguments));
    if arguments.len() > 0 {
        listed_first(tokens, start, close, arguments);
    }
    if !(kind2 is Unit && end2 == start + 2) {
        let items = parenthesized_items(tokens, start, end2, kind2);
        listed_first(tokens, start, end2 - 1, items);
        if arguments.len() > 0 {
            list_alike(tokens, start, close, arguments, end2 - 1, items);
        }
    }
}

/// Two operator types from one `(`, where a body is owed, read one way.
proof fn owed_operators_alike(tokens: Seq<Token>, start: int, close1: int, end1: int, one: Type, close2: int, end2: int, other: Type)
    requires
        0 <= start,
        one.span == span_over(tokens, start, end1),
        other.span == span_over(tokens, start, end2),
        owed_operator_closes_at(tokens, start, close1, end1, one.kind),
        owed_operator_closes_at(tokens, start, close2, end2, other.kind),
    ensures
        end1 == end2,
        same_type(one, other),
    decreases tokens.len() - start, 6int, 0int,
{
    match (one.kind, other.kind) {
        (TypeKind::Operator { arguments: a, result: r }, TypeKind::Operator { arguments: b, result: q }) => {
            assert(operator_arguments_read(tokens, start, close1, a@));
            assert(operator_arguments_read(tokens, start, close2, b@));
            if a@.len() > 0 {
                listed_first(tokens, start, close1, a@);
            }
            if b@.len() > 0 {
                listed_first(tokens, start, close2, b@);
            }
            if a@.len() > 0 && b@.len() > 0 {
                list_alike(tokens, start, close1, a@, close2, b@);
            }
            assert(close1 == close2);
            owed_type_takes_a_token(tokens, TypeBinding::Any, close1 + 2, end1, *r);
            one_owed_type(tokens, TypeBinding::Any, close1 + 2, end1, *r, end2, *q);
        },
        _ => {},
    }
}

/// What a `(` opens reads one way where a body is owed.
proof fn owed_paren_alike(tokens: Seq<Token>, start: int, end1: int, one: Type, end2: int, other: Type)
    requires
        one.span == span_over(tokens, start, end1),
        other.span == span_over(tokens, start, end2),
        owed_parenthesized_type_reads(tokens, start, end1, one.kind),
        owed_parenthesized_type_reads(tokens, start, end2, other.kind),
    ensures
        end1 == end2,
        same_type(one, other),
    decreases tokens.len() - start, 7int, 0int,
{
    let close1 = owed_operator_close(tokens, start, end1, one.kind);
    let close2 = owed_operator_close(tokens, start, end2, other.kind);
    let operator1 = owed_operator_closes_at(tokens, start, close1, end1, one.kind);
    let operator2 = owed_operator_closes_at(tokens, start, close2, end2, other.kind);
    if operator1 && operator2 {
        owed_operators_alike(tokens, start, close1, end1, one, close2, end2, other);
    } else if operator1 {
        owed_operator_alone(tokens, start, close1, end1, one.kind, end2, other.kind);
    } else if operator2 {
        owed_operator_alone(tokens, start, close2, end2, other.kind, end1, one.kind);
    } else {
        parens_alone_alike(tokens, start, end1, one, end2, other);
    }
}

/// A name read where a body is owed reads one way: alone, or as `Set` or `List` take one type.
proof fn owed_named_alike(tokens: Seq<Token>, start: int, end1: int, one: Type, end2: int, other: Type)
    requires
        one.span == span_over(tokens, start, end1),
        other.span == span_over(tokens, start, end2),
        owed_named_type_reads(tokens, start, end1, one.kind),
        owed_named_type_reads(tokens, start, end2, other.kind),
    ensures
        end1 == end2,
        same_type(one, other),
    decreases tokens.len() - start, 7int, 0int,
{
    let takes1 = (kind_in(tokens, start) == TokenKind::SetWord || kind_in(tokens, start) == TokenKind::ListWord)
        && kind_in(tokens, start + 1) == TokenKind::LeftBracket && start + 1 < tokens.len()
        && tokens[start + 1].group.commas == 0 && named_type_reads(tokens, start, end1, one.kind);
    let takes2 = (kind_in(tokens, start) == TokenKind::SetWord || kind_in(tokens, start) == TokenKind::ListWord)
        && kind_in(tokens, start + 1) == TokenKind::LeftBracket && start + 1 < tokens.len()
        && tokens[start + 1].group.commas == 0 && named_type_reads(tokens, start, end2, other.kind);
    if takes1 && takes2 {
        named_alike(tokens, start, end1, one, end2, other);
    } else if takes1 || takes2 {
        let alone = if takes1 { other.kind } else { one.kind };
        match alone {
            TypeKind::Named(name) => {
                assert(the_qualified_name(tokens, start, name));
                assert(qualified_name_reads(tokens, start, name));
                if name.rest@.len() > 0 {
                    assert(later_part_reads(tokens, start, name.rest@, 0));
                }
                assert(qualified_end(start, name) == start + 1);
            },
            _ => {},
        }
    } else {
        match (one.kind, other.kind) {
            (TypeKind::Named(a), TypeKind::Named(b)) => {
                assert(the_qualified_name(tokens, start, a));
                assert(qualified_name_reads(tokens, start, b));
                assert(same_qualified_name(a, b));
            },
            (TypeKind::Variable(a), TypeKind::Named(b)) => {
                assert(qualified_name_reads(tokens, start, b));
                assert(later_part_reads(tokens, start, b.rest@, 0));
            },
            (TypeKind::Named(a), TypeKind::Variable(b)) => {
                assert(qualified_name_reads(tokens, start, a));
                assert(later_part_reads(tokens, start, a.rest@, 0));
            },
            _ => {},
        }
    }
}

@*/

/*@

// ---- one reading of definitions before a body ----

/// Two definitions are the same but for the text of their names: as a let's definitions are compared.
spec fn same_definition(one: Definition, other: Definition) -> bool {
    match (one, other) {
        (Definition::Operator(p), Definition::Operator(q)) => p.qualifier == q.qualifier
            && same_qualified_name(p.name, q.name) && same_signature(p.signature, q.signature) && p.span == q.span
            && match (p.body, q.body) {
                (Some(u), Some(v)) => same_expr(u, v),
                (None, None) => true,
                _ => false,
            },
        (Definition::Destructuring(p), Definition::Destructuring(q)) => p.pure == q.pure
            && same_pattern(p.pattern, q.pattern) && same_expr(p.value, q.value) && p.span == q.span,
        _ => false,
    }
}

/// Two names are the same but for their text.
spec fn same_name_spans<'t>() -> spec_fn(Name<'t>, Name<'t>) -> bool {
    |one: Name<'t>, other: Name<'t>| one.span == other.span
}

/// Two binders are the same but for their text.
spec fn same_binder_reading<'t>() -> spec_fn(Binder<'t>, Binder<'t>) -> bool {
    |one: Binder<'t>, other: Binder<'t>| same_binder(one, other)
}

/// Two annotated parameters are the same but for the text of their names.
spec fn same_parameter<'t>() -> spec_fn(AnnotatedParameter<'t>, AnnotatedParameter<'t>) -> bool {
    |one: AnnotatedParameter<'t>, other: AnnotatedParameter<'t>| same_binder(one.binder, other.binder)
        && same_type(one.annotation, other.annotation)
}

/// A reading of items that reads each one way and starts none at the token `closing` is.
spec fn reads_one_way<T>(reads: spec_fn(Seq<Token>, int, int, T) -> bool, alike: spec_fn(T, T) -> bool, tokens: Seq<Token>,
    closing: TokenKind) -> bool {
    &&& forall|at: int, end1: int, one: T, end2: int, other: T| #[trigger] reads(tokens, at, end1, one)
        && #[trigger] reads(tokens, at, end2, other) ==> end1 == end2 && alike(one, other)
    &&& forall|at: int, end: int, one: T| #[trigger] reads(tokens, at, end, one) ==> kind_in(tokens, at) != closing
        && kind_in(tokens, at) != TokenKind::Comma && at < end
}

/// Items with commas between them from one token, by a reading that reads each one way, each list ending at a token
/// `closing` stands at, or a comma and then such a token, read one way.
proof fn closed_lists_alike<T>(reads: spec_fn(Seq<Token>, int, int, T) -> bool, alike: spec_fn(T, T) -> bool,
    tokens: Seq<Token>, closing: TokenKind, at: int, end1: int, one: Seq<T>, end2: int, other: Seq<T>)
    requires
        reads_one_way(reads, alike, tokens, closing),
        comma_list(reads, tokens, at, end1, one),
        comma_list(reads, tokens, at, end2, other),
        kind_in(tokens, end1) == closing || kind_in(tokens, end1) == TokenKind::Comma && kind_in(tokens, end1 + 1) == closing,
        kind_in(tokens, end2) == closing || kind_in(tokens, end2) == TokenKind::Comma && kind_in(tokens, end2 + 1) == closing,
        closing != TokenKind::Comma,
    ensures
        end1 == end2,
        one.len() == other.len(),
        forall|item: int| 0 <= item < one.len() ==> alike(#[trigger] one[item], other[item]),
    decreases one.len(),
{
    let first1 = items_uncons(reads, tokens, at, end1, one);
    let first2 = items_uncons(reads, tokens, at, end2, other);
    assert(reads(tokens, at, first1, one[0]));
    assert(reads(tokens, at, first2, other[0]));
    assert(first1 == first2 && alike(one[0], other[0]));
    if one.len() > 1 && other.len() > 1 {
        closed_lists_alike(reads, alike, tokens, closing, first1 + 1, end1, one.drop_first(), end2, other.drop_first());
        assert forall|item: int| 0 <= item < one.len() implies alike(#[trigger] one[item], other[item]) by {
            if item > 0 {
                assert(one.drop_first()[item - 1] == one[item]);
                assert(other.drop_first()[item - 1] == other[item]);
            }
        }
    } else if one.len() > 1 {
        let next = items_uncons(reads, tokens, first1 + 1, end1, one.drop_first());
        assert(reads(tokens, first1 + 1, next, one.drop_first()[0]));
    } else if other.len() > 1 {
        let next = items_uncons(reads, tokens, first2 + 1, end2, other.drop_first());
        assert(reads(tokens, first2 + 1, next, other.drop_first()[0]));
    } else {
        assert forall|item: int| 0 <= item < one.len() implies alike(#[trigger] one[item], other[item]) by {
            assert(item == 0);
        }
    }
}

/// The same up to the bracket each list is read up to, a comma before it if `trailing` lets one stand.
proof fn listed_alike<T>(reads: spec_fn(Seq<Token>, int, int, T) -> bool, alike: spec_fn(T, T) -> bool,
    tokens: Seq<Token>, closing: TokenKind, at: int, close1: int, one: Seq<T>, close2: int, other: Seq<T>, trailing: bool)
    requires
        reads_one_way(reads, alike, tokens, closing),
        listed_up_to(reads, tokens, at, close1, one, trailing),
        listed_up_to(reads, tokens, at, close2, other, trailing),
        kind_in(tokens, close1) == closing,
        kind_in(tokens, close2) == closing,
        closing != TokenKind::Comma,
    ensures
        close1 == close2,
        one.len() == other.len(),
        forall|item: int| 0 <= item < one.len() ==> alike(#[trigger] one[item], other[item]),
{
    let end1 = if comma_list(reads, tokens, at, close1, one) { close1 } else { close1 - 1 };
    let end2 = if comma_list(reads, tokens, at, close2, other) { close2 } else { close2 - 1 };
    closed_lists_alike(reads, alike, tokens, closing, at, end1, one, end2, other);
}

/// Binders read one way, none starting with a `)`, a `}` or a comma.
proof fn binders_one_way<'t>(tokens: Seq<Token>, closing: TokenKind)
    requires
        closing == TokenKind::RightParen || closing == TokenKind::RightBrace,
    ensures
        reads_one_way(binder_items::<'t>(), same_binder_reading::<'t>(), tokens, closing),
{
    assert forall|at: int, end1: int, one: Binder<'t>, end2: int, other: Binder<'t>|
        #[trigger] binder_items::<'t>()(tokens, at, end1, one) && #[trigger] binder_items::<'t>()(tokens, at, end2, other)
        implies end1 == end2 && same_binder_reading::<'t>()(one, other) by {
        binder_alike(tokens, at, end1, one, end2, other);
    }
    assert forall|at: int, end: int, one: Binder<'t>| #[trigger] binder_items::<'t>()(tokens, at, end, one)
        implies kind_in(tokens, at) != closing && kind_in(tokens, at) != TokenKind::Comma && at < end by {
        binder_ends(tokens, at, end, one);
        match one {
            Binder::Named(name) => {
                assert(identifier_reads(tokens, at, name.first));
            },
            _ => {},
        }
    }
}

/// A record pattern's names read one way.
proof fn pattern_names_one_way<'t>(tokens: Seq<Token>)
    ensures
        reads_one_way(pattern_name_items::<'t>(), same_name_spans::<'t>(), tokens, TokenKind::RightBrace),
{
    assert forall|at: int, end1: int, one: Name<'t>, end2: int, other: Name<'t>|
        #[trigger] pattern_name_items::<'t>()(tokens, at, end1, one) && #[trigger] pattern_name_items::<'t>()(tokens, at, end2, other)
        implies end1 == end2 && same_name_spans::<'t>()(one, other) by {
        let a = choose|name: QualifiedName<'t>| #[trigger] the_qualified_name(tokens, at, name) && name.first == one
            && end1 == qualified_end(at, name);
        let b = choose|name: QualifiedName<'t>| #[trigger] the_qualified_name(tokens, at, name) && name.first == other
            && end2 == qualified_end(at, name);
        names_alike(tokens, at, a, b);
    }
    assert forall|at: int, end: int, one: Name<'t>| #[trigger] pattern_name_items::<'t>()(tokens, at, end, one)
        implies kind_in(tokens, at) != TokenKind::RightBrace && kind_in(tokens, at) != TokenKind::Comma && at < end by {
        let a = choose|name: QualifiedName<'t>| #[trigger] the_qualified_name(tokens, at, name) && name.first == one
            && end == qualified_end(at, name);
        assert(identifier_reads(tokens, at, a.first));
    }
}

/// Annotated parameters read one way, none starting with a `)` or a comma.
proof fn parameters_one_way<'t>(tokens: Seq<Token>)
    ensures
        reads_one_way(annotated_parameter_items::<'t>(), same_parameter::<'t>(), tokens, TokenKind::RightParen),
{
    assert forall|at: int, end1: int, one: AnnotatedParameter<'t>, end2: int, other: AnnotatedParameter<'t>|
        #[trigger] annotated_parameter_items::<'t>()(tokens, at, end1, one)
        && #[trigger] annotated_parameter_items::<'t>()(tokens, at, end2, other)
        implies end1 == end2 && same_parameter::<'t>()(one, other) by {
        let colon1 = choose|colon: int| #[trigger] binder_reads(tokens, at, colon, one.binder)
            && kind_in(tokens, colon) == TokenKind::Colon && type_read(tokens, TypeBinding::Any, colon + 1, end1, one.annotation);
        let colon2 = choose|colon: int| #[trigger] binder_reads(tokens, at, colon, other.binder)
            && kind_in(tokens, colon) == TokenKind::Colon && type_read(tokens, TypeBinding::Any, colon + 1, end2, other.annotation);
        binder_alike(tokens, at, colon1, one.binder, colon2, other.binder);
        one_type(tokens, TypeBinding::Any, colon1 + 1, end1, one.annotation, end2, other.annotation);
    }
    assert forall|at: int, end: int, one: AnnotatedParameter<'t>| #[trigger] annotated_parameter_items::<'t>()(tokens, at, end, one)
        implies kind_in(tokens, at) != TokenKind::RightParen && kind_in(tokens, at) != TokenKind::Comma && at < end by {
        let colon = choose|colon: int| #[trigger] binder_reads(tokens, at, colon, one.binder)
            && kind_in(tokens, colon) == TokenKind::Colon && type_read(tokens, TypeBinding::Any, colon + 1, end, one.annotation);
        binder_ends(tokens, at, colon, one.binder);
        type_takes_a_token(tokens, TypeBinding::Any, colon + 1, end, one.annotation);
        match one.binder {
            Binder::Named(name) => {
                assert(identifier_reads(tokens, at, name.first));
            },
            _ => {},
        }
    }
}

/// A pattern a `val` takes apart reads one way.
proof fn pattern_alike(tokens: Seq<Token>, start: int, end1: int, one: Pattern, end2: int, other: Pattern)
    requires
        pattern_reads(tokens, start, end1, one),
        pattern_reads(tokens, start, end2, other),
    ensures
        end1 == end2,
        same_pattern(one, other),
{
    match (one, other) {
        (Pattern::Tuple(x), Pattern::Tuple(y)) => {
            binders_one_way(tokens, TokenKind::RightParen);
            listed_alike(binder_items(), same_binder_reading(), tokens, TokenKind::RightParen, start + 1, end1 - 1, x@,
                end2 - 1, y@, false);
            assert forall|item: int| 0 <= item < x@.len() implies same_binder(#[trigger] x@[item], y@[item]) by {
                assert(same_binder_reading()(x@[item], y@[item]));
            }
        },
        (Pattern::Record(x), Pattern::Record(y)) => {
            pattern_names_one_way(tokens);
            listed_alike(pattern_name_items(), same_name_spans(), tokens, TokenKind::RightBrace, start + 1, end1 - 1, x@,
                end2 - 1, y@, false);
            assert forall|item: int| 0 <= item < x@.len() implies (#[trigger] x@[item]).span == y@[item].span by {
                assert(same_name_spans()(x@[item], y@[item]));
            }
        },
        _ => {},
    }
}

/// A definition's signature, where a body is owed, at the first reading, reads one way.
proof fn signature_alike(tokens: Seq<Token>, start: int, end1: int, one: Signature, end2: int, other: Signature)
    requires
        signature_reads(tokens, start, end1, one, true),
        signature_reads(tokens, start, end2, other, true),
    ensures
        end1 == end2,
        same_signature(one, other),
{
    if kind_in(tokens, start) == TokenKind::LeftParen && parameter_shape_at(tokens, start) == ParameterShape::Annotated {
        match (one, other) {
            (Signature::Annotated { parameters: x, result: s }, Signature::Annotated { parameters: y, result: t }) => {
                let close1 = choose|close: int| start < close && #[trigger] kind_in(tokens, close) == TokenKind::RightParen
                    && listed_up_to(annotated_parameter_items(), tokens, start + 1, close, x@, true)
                    && kind_in(tokens, close + 1) == TokenKind::Colon
                    && owed_type_read(tokens, TypeBinding::Any, close + 2, end1, s);
                let close2 = choose|close: int| start < close && #[trigger] kind_in(tokens, close) == TokenKind::RightParen
                    && listed_up_to(annotated_parameter_items(), tokens, start + 1, close, y@, true)
                    && kind_in(tokens, close + 1) == TokenKind::Colon
                    && owed_type_read(tokens, TypeBinding::Any, close + 2, end2, t);
                parameters_one_way(tokens);
                listed_alike(annotated_parameter_items(), same_parameter(), tokens, TokenKind::RightParen, start + 1, close1,
                    x@, close2, y@, true);
                one_owed_type(tokens, TypeBinding::Any, close1 + 2, end1, s, end2, t);
                assert forall|item: int| 0 <= item < x@.len() implies same_binder((#[trigger] x@[item]).binder, y@[item].binder)
                    && same_type(x@[item].annotation, y@[item].annotation) by {
                    assert(same_parameter()(x@[item], y@[item]));
                }
            },
            _ => {},
        }
    } else {
        match (one, other) {
            (Signature::Plain { parameters: x, annotation: a }, Signature::Plain { parameters: y, annotation: b }) => {
                let after1 = choose|after: int| #[trigger] plain_parameters_read(tokens, start, after, x@)
                    && annotation_read(tokens, after, end1, a, true);
                let after2 = choose|after: int| #[trigger] plain_parameters_read(tokens, start, after, y@)
                    && annotation_read(tokens, after, end2, b, true);
                if kind_in(tokens, start) == TokenKind::LeftParen && parameter_shape_at(tokens, start) == ParameterShape::Plain
                    && kind_in(tokens, start + 1) != TokenKind::RightParen {
                    binders_one_way(tokens, TokenKind::RightParen);
                    listed_alike(binder_items(), same_binder_reading(), tokens, TokenKind::RightParen, start + 1, after1 - 1,
                        x@, after2 - 1, y@, true);
                    assert forall|item: int| 0 <= item < x@.len() implies same_binder(#[trigger] x@[item], y@[item]) by {
                        assert(same_binder_reading()(x@[item], y@[item]));
                    }
                }
                assert(after1 == after2);
                match (a, b) {
                    (Some(s), Some(t)) => {
                        one_owed_type(tokens, TypeBinding::Any, after1 + 1, end1, s, end2, t);
                    },
                    _ => {},
                }
            },
            _ => {},
        }
    }
}

/// A binder, a `:` and a type, as `annotated_parameter_items` reads them: so the parameter reads. The parameter is a
/// parameter here, so that the reading's choice of its `:` can name its fields.
proof fn annotated_parameter_read<'t>(tokens: Seq<Token>, start: int, colon: int, end: int, parameter: AnnotatedParameter<'t>)
    requires
        binder_reads(tokens, start, colon, parameter.binder),
        kind_in(tokens, colon) == TokenKind::Colon,
        type_read(tokens, TypeBinding::Any, colon + 1, end, parameter.annotation),
    ensures
        annotated_parameter_items::<'t>()(tokens, start, end, parameter),
{
}

/// Plain parameters and perhaps an annotation, as `signature_reads` reads them: so the signature reads. The signature is
/// a parameter, so that the reading's choice of where the parameters end can name its fields.
proof fn plain_signature_read(tokens: Seq<Token>, start: int, after: int, end: int, signature: Signature, owed: bool)
    requires
        !(kind_in(tokens, start) == TokenKind::LeftParen && parameter_shape_at(tokens, start) == ParameterShape::Annotated),
        signature matches Signature::Plain { parameters, annotation } && plain_parameters_read(tokens, start, after, parameters@)
            && annotation_read(tokens, after, end, annotation, owed),
    ensures
        signature_reads(tokens, start, end, signature, owed),
{
}

/// A pattern taken apart, as `definition_reads` reads it: so the definition reads.
proof fn destructuring_read(tokens: Seq<Token>, start: int, equal: int, end: int, definition: Definition, owed: bool)
    requires
        0 <= start < end,
        definition matches Definition::Destructuring(apart) && apart.span == span_over(tokens, start, end)
            && qualifier_reads(tokens, start, qualifier_end(tokens, start),
                if apart.pure { Qualifier::PureVal } else { Qualifier::Val })
            && (kind_in(tokens, qualifier_end(tokens, start)) == TokenKind::LeftParen
                || kind_in(tokens, qualifier_end(tokens, start)) == TokenKind::LeftBrace)
            && pattern_reads(tokens, qualifier_end(tokens, start), equal, apart.pattern)
            && qualifier_end(tokens, start) < equal && equal < end && kind_in(tokens, equal) == TokenKind::Equal
            && value_then_end(tokens, equal + 1, end, apart.value),
    ensures
        definition_reads(tokens, start, end, definition, owed),
{
}

/// An operator's definition, as `definition_reads` reads it: so the definition reads.
proof fn operator_read(tokens: Seq<Token>, start: int, signed: int, end: int, definition: Definition, owed: bool)
    requires
        0 <= start < end,
        definition matches Definition::Operator(operator) && operator.span == span_over(tokens, start, end)
            && qualifier_reads(tokens, start, qualifier_end(tokens, start), operator.qualifier)
            && !((operator.qualifier == Qualifier::Val || operator.qualifier == Qualifier::PureVal)
                && (kind_in(tokens, qualifier_end(tokens, start)) == TokenKind::LeftParen
                    || kind_in(tokens, qualifier_end(tokens, start)) == TokenKind::LeftBrace))
            && after_dot_reads(tokens, qualifier_end(tokens, start), operator.name)
            && signature_reads(tokens, qualified_end(qualifier_end(tokens, start), operator.name), signed,
                operator.signature, owed)
            && qualified_end(qualifier_end(tokens, start), operator.name) <= signed
            && match operator.body {
                Some(value) => kind_in(tokens, signed) == TokenKind::Equal && signed < end
                    && value_then_end(tokens, signed + 1, end, value),
                None => kind_in(tokens, signed) != TokenKind::Equal && then_semicolon(tokens, signed, end),
            },
    ensures
        definition_reads(tokens, start, end, definition, owed),
{
}

/// A signature read ends in the file.
proof fn signature_in_file(tokens: Seq<Token>, start: int, end: int, signature: Signature, owed: bool)
    requires
        signature_reads(tokens, start, end, signature, owed),
        start <= tokens.len(),
    ensures
        end <= tokens.len(),
{
    if kind_in(tokens, start) == TokenKind::LeftParen && parameter_shape_at(tokens, start) == ParameterShape::Annotated {
        match signature {
            Signature::Annotated { parameters, result } => {
                let close = choose|close: int| start < close && #[trigger] kind_in(tokens, close) == TokenKind::RightParen
                    && listed_up_to(annotated_parameter_items(), tokens, start + 1, close, parameters@, true)
                    && kind_in(tokens, close + 1) == TokenKind::Colon
                    && (owed ==> owed_type_read(tokens, TypeBinding::Any, close + 2, end, result))
                    && (!owed ==> type_read(tokens, TypeBinding::Any, close + 2, end, result));
                if owed {
                    owed_type_takes_a_token(tokens, TypeBinding::Any, close + 2, end, result);
                } else {
                    type_takes_a_token(tokens, TypeBinding::Any, close + 2, end, result);
                }
            },
            _ => {},
        }
    } else {
        match signature {
            Signature::Plain { parameters, annotation } => {
                let after = choose|after: int| #[trigger] plain_parameters_read(tokens, start, after, parameters@)
                    && annotation_read(tokens, after, end, annotation, owed);
                match annotation {
                    Some(read) => {
                        if owed {
                            owed_type_takes_a_token(tokens, TypeBinding::Any, after + 1, end, read);
                        } else {
                            type_takes_a_token(tokens, TypeBinding::Any, after + 1, end, read);
                        }
                    },
                    None => {},
                }
            },
            _ => {},
        }
    }
}

/// A definition starts with a word a definition opens with.
proof fn definition_starts(tokens: Seq<Token>, start: int, end: int, definition: Definition, owed: bool)
    requires
        definition_reads(tokens, start, end, definition, owed),
    ensures
        definition_word(kind_in(tokens, start)),
        0 <= start < end,
{
}

/// A definition where a body is owed reads one way at the first reading.
proof fn definition_alike(tokens: Seq<Token>, start: int, end1: int, one: Definition, end2: int, other: Definition)
    requires
        definition_reads(tokens, start, end1, one, true),
        definition_reads(tokens, start, end2, other, true),
    ensures
        end1 == end2,
        same_definition(one, other),
    decreases tokens.len() - start, 5int, 0int,
{
    let after = qualifier_end(tokens, start);
    match (one, other) {
        (Definition::Destructuring(p), Definition::Destructuring(q)) => {
            let equal1 = choose|equal: int| #[trigger] pattern_reads(tokens, after, equal, p.pattern)
                && after < equal && kind_in(tokens, equal) == TokenKind::Equal && value_then_end(tokens, equal + 1, end1, p.value);
            let equal2 = choose|equal: int| #[trigger] pattern_reads(tokens, after, equal, q.pattern)
                && after < equal && kind_in(tokens, equal) == TokenKind::Equal && value_then_end(tokens, equal + 1, end2, q.value);
            pattern_alike(tokens, after, equal1, p.pattern, equal2, q.pattern);
            let stop1 = choose|value_ends: int| #[trigger] then_semicolon(tokens, value_ends, end1)
                && expr_reads(tokens, Binding::Any, equal1 + 1, value_ends, p.value);
            let stop2 = choose|value_ends: int| #[trigger] then_semicolon(tokens, value_ends, end2)
                && expr_reads(tokens, Binding::Any, equal1 + 1, value_ends, q.value);
            one_expr(tokens, Binding::Any, equal1 + 1, stop1, p.value, stop2, q.value);
        },
        (Definition::Operator(p), Definition::Operator(q)) => {
            assert(after_dot_reads(tokens, after, p.name));
            assert(after_dot_reads(tokens, after, q.name));
            after_dot_alike(tokens, after, p.name, q.name);
            let named = qualified_end(after, p.name);
            let signed1 = choose|signed: int| #[trigger] signature_reads(tokens, named, signed, p.signature, true)
                && named <= signed && match p.body {
                    Some(value) => kind_in(tokens, signed) == TokenKind::Equal && value_then_end(tokens, signed + 1, end1, value),
                    None => kind_in(tokens, signed) != TokenKind::Equal && then_semicolon(tokens, signed, end1),
                };
            let signed2 = choose|signed: int| #[trigger] signature_reads(tokens, named, signed, q.signature, true)
                && named <= signed && match q.body {
                    Some(value) => kind_in(tokens, signed) == TokenKind::Equal && value_then_end(tokens, signed + 1, end2, value),
                    None => kind_in(tokens, signed) != TokenKind::Equal && then_semicolon(tokens, signed, end2),
                };
            signature_alike(tokens, named, signed1, p.signature, signed2, q.signature);
            match (p.body, q.body) {
                (Some(u), Some(v)) => {
                    let stop1 = choose|value_ends: int| #[trigger] then_semicolon(tokens, value_ends, end1)
                        && expr_reads(tokens, Binding::Any, signed1 + 1, value_ends, u);
                    let stop2 = choose|value_ends: int| #[trigger] then_semicolon(tokens, value_ends, end2)
                        && expr_reads(tokens, Binding::Any, signed1 + 1, value_ends, v);
                    one_expr(tokens, Binding::Any, signed1 + 1, stop1, u, stop2, v);
                },
                _ => {},
            }
        },
        _ => {},
    }
}

/// Definitions listed from `start`: the first `count` of them, up to where the one after them starts, and that one.
proof fn definitions_split(tokens: Seq<Token>, start: int, end: int, definitions: Seq<Definition>, count: int) -> (at: (int, int))
    requires
        definitions_listed(tokens, start, end, definitions),
        0 <= count < definitions.len(),
    ensures
        definitions_listed(tokens, start, at.0, definitions.take(count)),
        definition_reads(tokens, at.0, at.1, definitions[count], true),
    decreases definitions.len(),
{
    let at = choose|at: int| start <= at < end && definition_word(#[trigger] kind_in(tokens, at))
        && definitions_listed(tokens, start, at, definitions.drop_last())
        && definition_reads(tokens, at, end, definitions.last(), true);
    if count == definitions.len() - 1 {
        assert(definitions.drop_last() =~= definitions.take(count));
        (at, end)
    } else {
        let split = definitions_split(tokens, start, at, definitions.drop_last(), count);
        assert(definitions.drop_last().take(count) =~= definitions.take(count));
        assert(definitions.drop_last()[count] == definitions[count]);
        split
    }
}

/// Definitions listed from one token, as many on each side, read one way.
proof fn definitions_prefix_alike(tokens: Seq<Token>, start: int, end1: int, one: Seq<Definition>, end2: int, other: Seq<Definition>)
    requires
        definitions_listed(tokens, start, end1, one),
        definitions_listed(tokens, start, end2, other),
        one.len() == other.len(),
    ensures
        end1 == end2,
        forall|item: int| 0 <= item < one.len() ==> same_definition(#[trigger] one[item], other[item]),
    decreases tokens.len() - start, 5int, one.len(),
{
    if one.len() > 0 {
        let at1 = choose|at: int| start <= at < end1 && definition_word(#[trigger] kind_in(tokens, at))
            && definitions_listed(tokens, start, at, one.drop_last()) && definition_reads(tokens, at, end1, one.last(), true);
        let at2 = choose|at: int| start <= at < end2 && definition_word(#[trigger] kind_in(tokens, at))
            && definitions_listed(tokens, start, at, other.drop_last()) && definition_reads(tokens, at, end2, other.last(), true);
        definitions_prefix_alike(tokens, start, at1, one.drop_last(), at2, other.drop_last());
        definition_alike(tokens, at1, end1, one.last(), end2, other.last());
        assert forall|item: int| 0 <= item < one.len() implies same_definition(#[trigger] one[item], other[item]) by {
            if item < one.len() - 1 {
                assert(one.drop_last()[item] == one[item]);
                assert(other.drop_last()[item] == other[item]);
            }
        }
    }
}

/// A let reads one way.
proof fn let_alike(tokens: Seq<Token>, start: int, end1: int, one: Expr, end2: int, other: Expr)
    requires
        one.span == span_over(tokens, start, end1),
        other.span == span_over(tokens, start, end2),
        let_reads(tokens, start, end1, one.kind),
        let_reads(tokens, start, end2, other.kind),
    ensures
        end1 == end2,
        same_expr(one, other),
    decreases tokens.len() - start, 7int, 0int,
{
    match (one.kind, other.kind) {
        (ExprKind::Let { definitions: x, body: a }, ExprKind::Let { definitions: y, body: b }) => {
            let mid1 = choose|mid: int| start < mid < end1 && !definition_word(#[trigger] kind_in(tokens, mid))
                && definitions_listed(tokens, start, mid, x@) && expr_reads(tokens, Binding::Any, mid, end1, *a);
            let mid2 = choose|mid: int| start < mid < end2 && !definition_word(#[trigger] kind_in(tokens, mid))
                && definitions_listed(tokens, start, mid, y@) && expr_reads(tokens, Binding::Any, mid, end2, *b);
            if x@.len() < y@.len() {
                let split = definitions_split(tokens, start, mid2, y@, x@.len() as int);
                definitions_prefix_alike(tokens, start, mid1, x@, split.0, y@.take(x@.len() as int));
                definition_starts(tokens, split.0, split.1, y@[x@.len() as int], true);
            } else if y@.len() < x@.len() {
                let split = definitions_split(tokens, start, mid1, x@, y@.len() as int);
                definitions_prefix_alike(tokens, start, mid2, y@, split.0, x@.take(y@.len() as int));
                definition_starts(tokens, split.0, split.1, x@[y@.len() as int], true);
            } else {
                definitions_prefix_alike(tokens, start, mid1, x@, mid2, y@);
                one_expr(tokens, Binding::Any, mid1, end1, *a, end2, *b);
                assert forall|item: int| 0 <= item < x@.len() implies match (#[trigger] x@[item], y@[item]) {
                    (Definition::Operator(p), Definition::Operator(q)) => p.qualifier == q.qualifier
                        && same_qualified_name(p.name, q.name) && same_signature(p.signature, q.signature) && p.span == q.span
                        && match (p.body, q.body) {
                            (Some(u), Some(v)) => same_expr(u, v),
                            (None, None) => true,
                            _ => false,
                        },
                    (Definition::Destructuring(p), Definition::Destructuring(q)) => p.pure == q.pure
                        && same_pattern(p.pattern, q.pattern) && same_expr(p.value, q.value) && p.span == q.span,
                    _ => false,
                } by {
                    assert(same_definition(x@[item], y@[item]));
                }
            }
        },
        _ => {},
    }
}

@*/

/*@

// ---- types where a body is owed, under the readings taken ----

// After a dead end the parser reads again with later readings taken. At a `(` or a `[` after a name in a type that ends
// a signature owing a body, the reading taken there says which: at a `(` the first reading leaves the name alone and a
// later one takes the arguments; at a `[` the first takes them only as `Set` or `List` take one type, and a later one the
// other way round. So a type where a body is owed reads under the readings taken as below, and with none taken as
// `owed_type_reads` says.

/// The reading taken at token `at`: the first, 0, where none is.
spec fn reading_at(taken: Map<usize, usize>, at: int) -> int {
    if 0 <= at && taken.dom().contains(at as usize) {
        taken[at as usize] as int
    } else {
        0
    }
}

/// The token at `at` is of this kind: a term for a reading's choice of a link or a bracket to trigger on, so that the
/// tokens around it do not.
spec fn link_at(tokens: Seq<Token>, at: int, kind: TokenKind) -> bool {
    kind_in(tokens, at) == kind
}

/// `Set` or `List`, plain, from `start`, with the `[` at `open` holding no comma right inside: one type between its
/// brackets.
spec fn holds_one_at(tokens: Seq<Token>, start: int, open: int) -> bool {
    &&& kind_in(tokens, start) == TokenKind::SetWord || kind_in(tokens, start) == TokenKind::ListWord
    &&& open == start + 1
    &&& 0 <= open < tokens.len()
    &&& tokens[open].group.commas == 0
}

/// A name read from `start` stays alone where it ends, at `end`, under the readings taken: no `(` after it that a later
/// reading takes, and no `[` that its reading there takes.
spec fn stays_alone(tokens: Seq<Token>, taken: Map<usize, usize>, start: int, end: int) -> bool {
    &&& !(kind_in(tokens, end) == TokenKind::LeftParen && reading_at(taken, end) != 0)
    &&& !(kind_in(tokens, end) == TokenKind::LeftBracket && (reading_at(taken, end) == 0) == holds_one_at(tokens, start, end))
}

/// `type` where a body is owed, under the readings taken, asked for `floor`, read from `start` to `end`, stopping where
/// the grammar does.
spec fn owed_type_reads_under(tokens: Seq<Token>, taken: Map<usize, usize>, floor: TypeBinding, start: int, end: int,
    read: Type) -> bool
    decreases end - start, 4nat,
{
    owed_chain_reads_under(tokens, taken, floor, start, end, read) && !type_goes_on_at(tokens, floor, end)
}

/// Such a type and the links after it as far as `end`.
spec fn owed_chain_reads_under(tokens: Seq<Token>, taken: Map<usize, usize>, floor: TypeBinding, start: int, end: int,
    read: Type) -> bool
    decreases end - start, 3nat,
{
    ||| owed_primary_reads_under(tokens, taken, start, end, read)
    ||| 0 <= start < end <= tokens.len() && read.span == span_over(tokens, start, end) && match read.kind {
        TypeKind::Function { argument, result } => exists|link: int| start < link < end
            && #[trigger] link_at(tokens, link, TokenKind::Arrow)
            && type_tightness(TypeBinding::Function) >= type_tightness(floor)
            && owed_chain_reads_under(tokens, taken, floor, start, link, *argument)
            && owed_type_reads_under(tokens, taken, TypeBinding::Function, link + 1, end, *result),
        TypeKind::Operator { arguments, result } => arguments@.len() == 1 && exists|link: int| start < link < end
            && #[trigger] link_at(tokens, link, TokenKind::FatArrow)
            && type_tightness(TypeBinding::Operator) >= type_tightness(floor)
            && owed_chain_reads_under(tokens, taken, floor, start, link, arguments@[0])
            && owed_type_reads_under(tokens, taken, TypeBinding::Operator, link + 1, end, *result),
        _ => false,
    }
}

/// One of the readings before any link, where a body is owed, under the readings taken.
spec fn owed_primary_reads_under(tokens: Seq<Token>, taken: Map<usize, usize>, start: int, end: int, read: Type) -> bool
    decreases end - start, 2nat,
{
    &&& 0 <= start < end <= tokens.len()
    &&& read.span == span_over(tokens, start, end)
    &&& owed_primary_kind_reads_under(tokens, taken, start, end, read.kind)
}

/// `int`, `str`, `bool` and a record read as where no body is owed; a `(` and a name as below.
spec fn owed_primary_kind_reads_under(tokens: Seq<Token>, taken: Map<usize, usize>, start: int, end: int, kind: TypeKind)
    -> bool
    decreases end - start, 1nat,
{
    let first = kind_in(tokens, start);
    if !(0 <= start < end) {
        false
    } else {
        ||| (first == TokenKind::IntType || first == TokenKind::StrType || first == TokenKind::BoolType
            || first == TokenKind::LeftBrace) && primary_type_kind_reads(tokens, start, end, kind)
        ||| first == TokenKind::LeftParen && owed_parenthesized_reads_under(tokens, taken, start, end, kind)
        ||| (name_kind(first) || reserved_kind(first)) && owed_named_reads_under(tokens, taken, start, end, kind)
    }
}

/// What a `(` at `start` opens where a body is owed: an operator type, whose result owes the body too, or `()`, a tuple
/// or one type in parentheses, as where none is.
spec fn owed_parenthesized_reads_under(tokens: Seq<Token>, taken: Map<usize, usize>, start: int, end: int, kind: TypeKind)
    -> bool
    decreases end - start, 0nat,
{
    if !(0 <= start && start + 1 < end) {
        false
    } else {
        ||| match kind {
            TypeKind::Operator { arguments, result } => exists|close: int| start < close && close + 1 < end
                && #[trigger] link_at(tokens, close, TokenKind::RightParen)
                && kind_in(tokens, close + 1) == TokenKind::FatArrow
                && operator_arguments_read(tokens, start, close, arguments@)
                && owed_type_reads_under(tokens, taken, TypeBinding::Any, close + 2, end, *result),
            _ => false,
        }
        ||| parenthesized_alone(tokens, start, end, kind)
    }
}

/// A type that starts with a name, where a body is owed, under the readings taken: a type variable or a qualified name
/// alone where it stays alone; the name with `(...)` after it, read and complained of as the name, where a later
/// reading takes the `(`; or what `[...]` makes of it where its reading there takes the `[`, as where no body is owed.
spec fn owed_named_reads_under(tokens: Seq<Token>, taken: Map<usize, usize>, start: int, end: int, kind: TypeKind) -> bool
    decreases end - start, 0nat,
{
    if !(0 <= start < end) {
        false
    } else {
        ||| match kind {
            TypeKind::Variable(variable) => end == start + 1 && kind_in(tokens, start) == TokenKind::LowerName
                && identifier_reads(tokens, start, variable) && kind_in(tokens, end) != TokenKind::DoubleColon
                && stays_alone(tokens, taken, start, end),
            TypeKind::Named(name) => the_qualified_name(tokens, start, name) && end == qualified_end(start, name)
                && !(kind_in(tokens, start) == TokenKind::LowerName && name.rest@.len() == 0)
                && stays_alone(tokens, taken, start, end),
            _ => false,
        }
        ||| match kind {
            TypeKind::Named(name) => kind_in(tokens, qualified_end(start, name)) == TokenKind::LeftParen
                && reading_at(taken, qualified_end(start, name)) != 0 && named_type_reads(tokens, start, end, kind),
            _ => false,
        }
        ||| match kind {
            TypeKind::Set(_) | TypeKind::List(_) => kind_in(tokens, start + 1) == TokenKind::LeftBracket
                && (reading_at(taken, start + 1) == 0) == holds_one_at(tokens, start, start + 1)
                && named_type_reads(tokens, start, end, kind),
            TypeKind::Application { constructor, arguments: _ } =>
                kind_in(tokens, qualified_end(start, constructor)) == TokenKind::LeftBracket
                && (reading_at(taken, qualified_end(start, constructor)) == 0)
                    == holds_one_at(tokens, start, qualified_end(start, constructor))
                && named_type_reads(tokens, start, end, kind),
            _ => false,
        }
    }
}

/// What the parser promises of a type it reads where a body is owed, under the readings taken: that reading, well
/// bracketed.
spec fn owed_type_read_under(tokens: Seq<Token>, taken: Map<usize, usize>, floor: TypeBinding, start: int, end: int,
    read: Type) -> bool {
    owed_type_reads_under(tokens, taken, floor, start, end, read) && well_bracketed(kinds_of(tokens), start, end)
}

/// Such a type is at least one token.
proof fn owed_under_takes_a_token(tokens: Seq<Token>, taken: Map<usize, usize>, floor: TypeBinding, start: int, end: int,
    read: Type)
    requires
        owed_type_reads_under(tokens, taken, floor, start, end, read),
    ensures
        0 <= start < end <= tokens.len(),
        read.span == span_over(tokens, start, end),
{
    assert(owed_chain_reads_under(tokens, taken, floor, start, end, read));
    if owed_primary_reads_under(tokens, taken, start, end, read) {
    }
}

/// `int`, `str`, `bool` or a record reads the same under the readings taken.
proof fn under_like_unowed(tokens: Seq<Token>, taken: Map<usize, usize>, from: int, end: int, kind: TypeKind)
    requires
        0 <= from < end,
        kind_in(tokens, from) == TokenKind::IntType || kind_in(tokens, from) == TokenKind::StrType
            || kind_in(tokens, from) == TokenKind::BoolType || kind_in(tokens, from) == TokenKind::LeftBrace,
        primary_type_kind_reads(tokens, from, end, kind),
    ensures
        owed_primary_kind_reads_under(tokens, taken, from, end, kind),
{
}

/// `()`, a tuple or a type in parentheses reads the same under the readings taken as where none is owed.
proof fn under_alone(tokens: Seq<Token>, taken: Map<usize, usize>, from: int, end: int, kind: TypeKind)
    requires
        0 <= from,
        from + 1 < end,
        kind_in(tokens, from) == TokenKind::LeftParen,
        parenthesized_alone(tokens, from, end, kind),
    ensures
        owed_primary_kind_reads_under(tokens, taken, from, end, kind),
{
    assert(owed_parenthesized_reads_under(tokens, taken, from, end, kind));
}

/// `'(' arguments ')' '=>' type`, the type after `=>` owing the body, under the readings taken.
proof fn under_operator_type(tokens: Seq<Token>, taken: Map<usize, usize>, from: int, close: int, end: int, kind: TypeKind)
    requires
        0 <= from < close,
        kind_in(tokens, from) == TokenKind::LeftParen,
        kind_in(tokens, close) == TokenKind::RightParen,
        kind_in(tokens, close + 1) == TokenKind::FatArrow,
        well_bracketed(kinds_of(tokens), from + 1, close),
        kind matches TypeKind::Operator { arguments, result } && operator_arguments_read(tokens, from, close, arguments@)
            && owed_type_read_under(tokens, taken, TypeBinding::Any, close + 2, end, *result),
    ensures
        owed_primary_kind_reads_under(tokens, taken, from, end, kind),
        well_bracketed(kinds_of(tokens), from, end),
        end <= tokens.len(),
{
    let kinds = kinds_of(tokens);
    match kind {
        TypeKind::Operator { arguments: _, result } => {
            owed_under_takes_a_token(tokens, taken, TypeBinding::Any, close + 2, end, *result);
        },
        _ => {},
    }
    assert(link_at(tokens, close, TokenKind::RightParen));
    assert(owed_parenthesized_reads_under(tokens, taken, from, end, kind));
    assert(kinds[from] == TokenKind::LeftParen);
    assert(kinds[close] == TokenKind::RightParen);
    assert(kinds[close + 1] == TokenKind::FatArrow);
    wrapped(kinds, from, close);
    no_bracket(kinds, close + 1);
    joined(kinds, from, close + 1, close + 2);
    joined(kinds, from, close + 2, end);
}

/// A type variable, or a qualified name alone, where it stays alone under the readings taken.
proof fn under_named_alone(tokens: Seq<Token>, taken: Map<usize, usize>, from: int, name: QualifiedName, kind: TypeKind)
    requires
        the_qualified_name(tokens, from, name),
        stays_alone(tokens, taken, from, qualified_end(from, name)),
        kind == if kind_in(tokens, from) == TokenKind::LowerName && name.rest@.len() == 0 {
            TypeKind::Variable(name.first)
        } else {
            TypeKind::Named(name)
        },
    ensures
        owed_primary_kind_reads_under(tokens, taken, from, qualified_end(from, name), kind),
        well_bracketed(kinds_of(tokens), from, qualified_end(from, name)),
        qualified_end(from, name) <= tokens.len(),
{
    qualified_name_well_bracketed(tokens, from, name);
    assert(identifier_reads(tokens, from, name.first));
    assert(owed_named_reads_under(tokens, taken, from, qualified_end(from, name), kind));
}

/// `T(...)`, read and complained of as `T`, where a later reading takes the `(`.
proof fn under_wrongly_applied(tokens: Seq<Token>, taken: Map<usize, usize>, from: int, name: QualifiedName, close: int,
    arguments: Seq<Type>)
    requires
        the_qualified_name(tokens, from, name),
        kind_in(tokens, qualified_end(from, name)) == TokenKind::LeftParen,
        reading_at(taken, qualified_end(from, name)) != 0,
        types_listed(tokens, qualified_end(from, name), close, arguments, false),
        arguments.len() > 0,
        well_bracketed(kinds_of(tokens), qualified_end(from, name) + 1, close),
        kind_in(tokens, close) == TokenKind::RightParen,
    ensures
        owed_primary_kind_reads_under(tokens, taken, from, close + 1, TypeKind::Named(name)),
        well_bracketed(kinds_of(tokens), from, close + 1),
        close + 1 <= tokens.len(),
{
    wrongly_applied(tokens, from, name, close, arguments);
    assert(named_type_reads(tokens, from, close + 1, TypeKind::Named(name)));
    assert(owed_named_reads_under(tokens, taken, from, close + 1, TypeKind::Named(name)));
}

/// `Set[T]`, `List[T]`, or `T[...]` for the rest, where the reading at the `[` takes it.
proof fn under_applied(tokens: Seq<Token>, taken: Map<usize, usize>, from: int, name: QualifiedName, close: int,
    arguments: Seq<Type>, kind: TypeKind)
    requires
        the_qualified_name(tokens, from, name),
        kind_in(tokens, qualified_end(from, name)) == TokenKind::LeftBracket,
        (reading_at(taken, qualified_end(from, name)) == 0) == holds_one_at(tokens, from, qualified_end(from, name)),
        types_listed(tokens, qualified_end(from, name), close, arguments, false),
        well_bracketed(kinds_of(tokens), qualified_end(from, name) + 1, close),
        kind_in(tokens, close) == TokenKind::RightBracket,
        arguments.len() == 1 && name.rest@.len() == 0 && kind_in(tokens, from) == TokenKind::SetWord
            && kind == TypeKind::Set(Box::new(arguments[0]))
            || arguments.len() == 1 && name.rest@.len() == 0 && kind_in(tokens, from) == TokenKind::ListWord
                && kind == TypeKind::List(Box::new(arguments[0]))
            || !(arguments.len() == 1 && name.rest@.len() == 0 && (kind_in(tokens, from) == TokenKind::SetWord
                || kind_in(tokens, from) == TokenKind::ListWord))
                && (kind matches TypeKind::Application { constructor, arguments: listed } && constructor == name
                    && listed@ == arguments),
    ensures
        owed_primary_kind_reads_under(tokens, taken, from, close + 1, kind),
        well_bracketed(kinds_of(tokens), from, close + 1),
        close + 1 <= tokens.len(),
{
    applied(tokens, from, name, close, arguments, kind);
    assert(named_type_reads(tokens, from, close + 1, kind));
    if kind is Set || kind is List {
        assert(qualified_end(from, name) == from + 1);
    }
    assert(owed_named_reads_under(tokens, taken, from, close + 1, kind));
}

/// A reading before any link starts a chain, under the readings taken.
proof fn under_primary_starts_chain(tokens: Seq<Token>, taken: Map<usize, usize>, floor: TypeBinding, from: int, end: int,
    read: Type)
    requires
        0 <= from < end <= tokens.len(),
        read.span == span_over(tokens, from, end),
        owed_primary_kind_reads_under(tokens, taken, from, end, read.kind),
    ensures
        owed_chain_reads_under(tokens, taken, floor, from, end, read),
{
    assert(owed_primary_reads_under(tokens, taken, from, end, read));
}

/// A chain goes on by a link to the type after it, under the readings taken.
proof fn under_linked(tokens: Seq<Token>, taken: Map<usize, usize>, floor: TypeBinding, from: int, link: int, end: int,
    before: Type, right: Type, holds: TypeBinding, read: Type)
    requires
        owed_chain_reads_under(tokens, taken, floor, from, link, before),
        well_bracketed(kinds_of(tokens), from, link),
        from < link,
        holds == TypeBinding::Function && kind_in(tokens, link) == TokenKind::Arrow
            || holds == TypeBinding::Operator && kind_in(tokens, link) == TokenKind::FatArrow,
        type_tightness(holds) >= type_tightness(floor),
        owed_type_read_under(tokens, taken, holds, link + 1, end, right),
        read.span == span_over(tokens, from, end),
        match read.kind {
            TypeKind::Function { argument, result } => holds == TypeBinding::Function && *argument == before && *result == right,
            TypeKind::Operator { arguments, result } => holds == TypeBinding::Operator && arguments@.len() == 1
                && arguments@[0] == before && *result == right,
            _ => false,
        },
    ensures
        owed_chain_reads_under(tokens, taken, floor, from, end, read),
        well_bracketed(kinds_of(tokens), from, end),
        end <= tokens.len(),
{
    let kinds = kinds_of(tokens);
    owed_under_takes_a_token(tokens, taken, holds, link + 1, end, right);
    assert(link_at(tokens, link, TokenKind::Arrow) || link_at(tokens, link, TokenKind::FatArrow));
    assert(owed_chain_reads_under(tokens, taken, floor, from, end, read));
    assert(kinds[link] == tokens[link].kind);
    no_bracket(kinds, link);
    joined(kinds, from, link, link + 1);
    joined(kinds, from, link + 1, end);
}

@*/

/*@

/// Where the readings taken hold nothing from `start` to `end`, a type read under them where a body is owed is the one
/// read at the first reading.
proof fn under_owed_type(tokens: Seq<Token>, taken: Map<usize, usize>, floor: TypeBinding, start: int, end: int, read: Type)
    requires
        owed_type_reads_under(tokens, taken, floor, start, end, read),
        nothing_taken(taken, start, end),
        end <= usize::MAX,
    ensures
        owed_type_reads(tokens, floor, start, end, read),
    decreases end - start, 2nat,
{
    under_owed_chain(tokens, taken, floor, start, end, read);
}

/// So is such a chain.
proof fn under_owed_chain(tokens: Seq<Token>, taken: Map<usize, usize>, floor: TypeBinding, start: int, end: int,
    read: Type)
    requires
        owed_chain_reads_under(tokens, taken, floor, start, end, read),
        nothing_taken(taken, start, end),
        end <= usize::MAX,
    ensures
        owed_type_chain_reads(tokens, floor, start, end, read),
    decreases end - start, 1nat,
{
    if owed_primary_reads_under(tokens, taken, start, end, read) {
        under_owed_primary(tokens, taken, start, end, read);
    } else {
        match read.kind {
            TypeKind::Function { argument, result } => {
                let link = choose|link: int| start < link < end
                    && #[trigger] link_at(tokens, link, TokenKind::Arrow)
                    && type_tightness(TypeBinding::Function) >= type_tightness(floor)
                    && owed_chain_reads_under(tokens, taken, floor, start, link, *argument)
                    && owed_type_reads_under(tokens, taken, TypeBinding::Function, link + 1, end, *result);
                nothing_taken_within(taken, start, end, start, link);
                nothing_taken_within(taken, start, end, link + 1, end);
                under_owed_chain(tokens, taken, floor, start, link, *argument);
                under_owed_type(tokens, taken, TypeBinding::Function, link + 1, end, *result);
                assert(kind_in(tokens, link) == TokenKind::Arrow);
            },
            TypeKind::Operator { arguments, result } => {
                let link = choose|link: int| start < link < end
                    && #[trigger] link_at(tokens, link, TokenKind::FatArrow)
                    && type_tightness(TypeBinding::Operator) >= type_tightness(floor)
                    && owed_chain_reads_under(tokens, taken, floor, start, link, arguments@[0])
                    && owed_type_reads_under(tokens, taken, TypeBinding::Operator, link + 1, end, *result);
                nothing_taken_within(taken, start, end, start, link);
                nothing_taken_within(taken, start, end, link + 1, end);
                under_owed_chain(tokens, taken, floor, start, link, arguments@[0]);
                under_owed_type(tokens, taken, TypeBinding::Operator, link + 1, end, *result);
                assert(kind_in(tokens, link) == TokenKind::FatArrow);
            },
            _ => {},
        }
    }
}

/// So is such a reading before any link.
proof fn under_owed_primary(tokens: Seq<Token>, taken: Map<usize, usize>, start: int, end: int, read: Type)
    requires
        owed_primary_reads_under(tokens, taken, start, end, read),
        nothing_taken(taken, start, end),
        end <= usize::MAX,
    ensures
        owed_primary_type_reads(tokens, start, end, read),
    decreases end - start, 0nat,
{
    let first = kind_in(tokens, start);
    let kind = read.kind;
    if first == TokenKind::LeftParen && owed_parenthesized_reads_under(tokens, taken, start, end, kind) {
        if !parenthesized_alone(tokens, start, end, kind) {
            match kind {
                TypeKind::Operator { arguments, result } => {
                    let close = choose|close: int| start < close && close + 1 < end
                        && #[trigger] link_at(tokens, close, TokenKind::RightParen)
                        && kind_in(tokens, close + 1) == TokenKind::FatArrow
                        && operator_arguments_read(tokens, start, close, arguments@)
                        && owed_type_reads_under(tokens, taken, TypeBinding::Any, close + 2, end, *result);
                    nothing_taken_within(taken, start, end, close + 2, end);
                    under_owed_type(tokens, taken, TypeBinding::Any, close + 2, end, *result);
                    assert(kind_in(tokens, close) == TokenKind::RightParen);
                },
                _ => {},
            }
        }
        assert(owed_parenthesized_type_reads(tokens, start, end, kind));
    } else if (name_kind(first) || reserved_kind(first)) && owed_named_reads_under(tokens, taken, start, end, kind) {
        under_owed_named(tokens, taken, start, end, kind);
    }
}

/// So is what a name opens.
proof fn under_owed_named(tokens: Seq<Token>, taken: Map<usize, usize>, start: int, end: int, kind: TypeKind)
    requires
        owed_named_reads_under(tokens, taken, start, end, kind),
        nothing_taken(taken, start, end),
        end <= usize::MAX,
    ensures
        owed_named_type_reads(tokens, start, end, kind),
{
    if start + 1 <= end {
        assert(!taken.dom().contains((start + 1) as usize));
        assert(reading_at(taken, start + 1) == 0);
    }
    match kind {
        TypeKind::Named(name) => {
            let open = qualified_end(start, name);
            if start <= open <= end {
                assert(!taken.dom().contains(open as usize));
                assert(reading_at(taken, open) == 0);
            }
            if name.rest@.len() == 0 {
                assert(open == start + 1);
            }
        },
        TypeKind::Application { constructor, arguments: _ } => {
            let open = qualified_end(start, constructor);
            if start <= open <= end {
                assert(!taken.dom().contains(open as usize));
                assert(reading_at(taken, open) == 0);
            }
        },
        _ => {},
    }
}

/// The same for what the parser promises of such a type.
proof fn under_owed_type_read(tokens: Seq<Token>, taken: Map<usize, usize>, floor: TypeBinding, start: int, end: int,
    read: Type)
    requires
        owed_type_read_under(tokens, taken, floor, start, end, read),
        nothing_taken(taken, start, end),
        end <= usize::MAX,
    ensures
        owed_type_read(tokens, floor, start, end, read),
{
    under_owed_type(tokens, taken, floor, start, end, read);
}

@*/

/*@

// ---- the readings again, part (1): an expression under the readings taken ----
//
// At each token where the parser decides between readings, the readings taken say which one it takes, the first where
// they hold none. Where a body is owed, at each place one could open, what stands goes on at its first reading and stops
// at any other. At `match`, the call is first where a `(` comes next and a body is owed or no `{` comes after the bracket
// that closes it, then the match, then the name. At an owed type's `(` or `[`, as `owed_type_reads_under` says. These
// read an expression that way, `owes` saying whether a body is owed after it, and say nothing of a dead end: where the
// parser reads again, the readings taken change, and what they hold after that is part (2)'s.

/// Where a body is owed, what stands goes on at `at` only where the readings taken hold its first reading there.
spec fn goes_on_under(taken: Map<usize, usize>, owes: bool, at: int) -> bool {
    !owes || reading_at(taken, at) == 0
}

/// An operator a body could also open with: `-`, `and`, `or`, `iff`, `implies` and `leadsTo`.
spec fn opens_a_body_too(kind: TokenKind) -> bool {
    kind == TokenKind::Minus || kind == TokenKind::And || kind == TokenKind::Or || kind == TokenKind::Iff
        || kind == TokenKind::Implies || kind == TokenKind::LeadsTo
}

/// An expression asked for `floor` goes on at this token under the readings taken: at a `.`, at a `[` that indexes where
/// it goes on, or at an operator between two expressions where its precedence lets it, and it goes on if a body could
/// open there too.
spec fn expr_goes_on_under(tokens: Seq<Token>, taken: Map<usize, usize>, owes: bool, floor: Binding, at: int) -> bool {
    ||| kind_in(tokens, at) == TokenKind::Dot
    ||| indexes_at(tokens, at) && goes_on_under(taken, owes, at)
    ||| binary_at(kind_in(tokens, at)) is Some && tightness(binary_at(kind_in(tokens, at))->Some_0.1) >= tightness(floor)
        && (opens_a_body_too(kind_in(tokens, at)) ==> goes_on_under(taken, owes, at))
}

/// `expr`, asked for `floor`, read from `start` to `end` under the readings taken, and stopping where it does.
spec fn expr_reads_under(tokens: Seq<Token>, taken: Map<usize, usize>, owes: bool, floor: Binding, start: int, end: int,
    read: Expr) -> bool
    decreases end - start, 5nat,
{
    expr_chain_under(tokens, taken, owes, floor, start, end, read) && !expr_goes_on_under(tokens, taken, owes, floor, end)
}

/// An expression and the links after it as far as `end`, under the readings taken.
spec fn expr_chain_under(tokens: Seq<Token>, taken: Map<usize, usize>, owes: bool, floor: Binding, start: int, end: int,
    read: Expr) -> bool
    decreases end - start, 4nat,
{
    ||| primary_expr_under(tokens, taken, owes, start, end, read)
    ||| 0 <= start < end <= tokens.len() && read.span == span_over(tokens, start, end) && match read.kind {
        ExprKind::Binary { operator, left, right } => exists|link: int| start < link < end
            && #[trigger] binary_at(kind_in(tokens, link)) is Some
            && binary_at(kind_in(tokens, link))->Some_0.0 == operator
            && tightness(binary_at(kind_in(tokens, link))->Some_0.1) >= tightness(floor)
            && (opens_a_body_too(kind_in(tokens, link)) ==> goes_on_under(taken, owes, link))
            && expr_chain_under(tokens, taken, owes, floor, start, link, *left)
            && expr_reads_under(tokens, taken, owes, binary_at(kind_in(tokens, link))->Some_0.2, link + 1, end, *right),
        ExprKind::Field { record, field } => exists|dot: int| start < dot < end
            && #[trigger] link_at(tokens, dot, TokenKind::Dot)
            && expr_chain_under(tokens, taken, owes, floor, start, dot, *record)
            && after_dot_reads(tokens, dot + 1, field) && end == qualified_end(dot + 1, field)
            && !(kind_in(tokens, end) == TokenKind::LeftParen && goes_on_under(taken, owes, end)),
        ExprKind::TupleItem { tuple, item: _ } => start < end - 2 && kind_in(tokens, end - 2) == TokenKind::Dot
            && expr_chain_under(tokens, taken, owes, floor, start, end - 2, *tuple)
            && (exists|name: QualifiedName| #[trigger] after_dot_reads(tokens, end - 1, name) && name.rest@.len() == 0)
            && !(kind_in(tokens, end) == TokenKind::LeftParen && goes_on_under(taken, owes, end)),
        ExprKind::MethodCall { receiver, operator, arguments } => exists|dot: int| start < dot < end
            && #[trigger] link_at(tokens, dot, TokenKind::Dot)
            && expr_chain_under(tokens, taken, owes, floor, start, dot, *receiver)
            && after_dot_reads(tokens, dot + 1, operator)
            && kind_in(tokens, qualified_end(dot + 1, operator)) == TokenKind::LeftParen
            && goes_on_under(taken, owes, qualified_end(dot + 1, operator))
            && kind_in(tokens, end - 1) == TokenKind::RightParen && qualified_end(dot + 1, operator) < end - 1
            && (arguments@.len() == 0 && end == qualified_end(dot + 1, operator) + 2
                || arguments@.len() > 0 && exprs_listed_under(tokens, taken, qualified_end(dot + 1, operator), end - 1,
                    arguments@, false)),
        ExprKind::Index { list, index } => exists|open: int| start < open && open + 1 < end - 1
            && #[trigger] indexes_at(tokens, open) && goes_on_under(taken, owes, open)
            && expr_chain_under(tokens, taken, owes, floor, start, open, *list)
            && kind_in(tokens, end - 1) == TokenKind::RightBracket
            && expr_reads_under(tokens, taken, false, Binding::Any, open + 1, end - 1, *index),
        _ => false,
    }
}

/// One of the readings before any link, under the readings taken.
spec fn primary_expr_under(tokens: Seq<Token>, taken: Map<usize, usize>, owes: bool, start: int, end: int, read: Expr)
    -> bool
    decreases end - start, 3nat,
{
    &&& 0 <= start < end <= tokens.len()
    &&& read.span == span_over(tokens, start, end)
    &&& primary_kind_under(tokens, taken, owes, start, end, read.kind)
}

/// At a `match` at `start`, the parser takes the call first: a `(` comes next, and a body is owed or no `{` comes after
/// the bracket that closes it.
spec fn match_call_first(tokens: Seq<Token>, owes: bool, start: int) -> bool {
    kind_in(tokens, start + 1) == TokenKind::LeftParen && (owes || match_calls_at(tokens, start))
}

/// At a `match` at `start`, the readings taken hold the match: its second reading where the call is first, else its
/// first.
spec fn reads_match_under(tokens: Seq<Token>, taken: Map<usize, usize>, owes: bool, start: int) -> bool {
    reading_at(taken, start) == if match_call_first(tokens, owes, start) { 1int } else { 0int }
}

/// A name at `start` may be called under the readings taken: any but a `match`, which may where the call is first and
/// the readings taken hold it.
spec fn may_call_under(tokens: Seq<Token>, taken: Map<usize, usize>, owes: bool, start: int) -> bool {
    kind_in(tokens, start) == TokenKind::Match ==> match_call_first(tokens, owes, start) && reading_at(taken, start) == 0
}

/// A word that opens a block here under the readings taken: `all` or `any`, or `and` or `or` with a `{` right after it
/// where what stands goes on there.
spec fn block_word_under(tokens: Seq<Token>, taken: Map<usize, usize>, owes: bool, start: int) -> bool {
    ||| kind_in(tokens, start) == TokenKind::All
    ||| kind_in(tokens, start) == TokenKind::Any
    ||| (kind_in(tokens, start) == TokenKind::And || kind_in(tokens, start) == TokenKind::Or)
        && kind_in(tokens, start + 1) == TokenKind::LeftBrace && goes_on_under(taken, owes, start + 1)
}

spec fn primary_kind_under(tokens: Seq<Token>, taken: Map<usize, usize>, owes: bool, start: int, end: int, kind: ExprKind)
    -> bool
    decreases end - start, 2nat,
{
    let first = kind_in(tokens, start);
    if !(0 <= start < end) {
        false
    } else {
        ||| first == TokenKind::Integer && end == start + 1 && kind is Integer
        ||| first == TokenKind::Boolean && end == start + 1 && kind is Boolean
        ||| first == TokenKind::Text && end == start + 1 && kind is Text
        ||| first == TokenKind::Minus && (kind matches ExprKind::Negate(operand)
            && expr_reads_under(tokens, taken, owes, Binding::Negation, start + 1, end, *operand))
        ||| first == TokenKind::LeftParen && parenthesized_under(tokens, taken, start, end, kind)
            && opens_no_lambda(tokens, start)
        ||| first == TokenKind::LeftParen && lambda_in_parens_under(tokens, taken, owes, start, end, kind)
        ||| first == TokenKind::LeftBracket && list_under(tokens, taken, start, end, kind)
        ||| (name_kind(first) || reserved_kind(first)) && !block_word_under(tokens, taken, owes, start)
            && !(first == TokenKind::Match && reads_match_under(tokens, taken, owes, start))
            && named_under(tokens, taken, owes, start, end, kind, may_call_under(tokens, taken, owes, start))
        ||| first == TokenKind::Match && reads_match_under(tokens, taken, owes, start)
            && match_under(tokens, taken, start, end, kind)
        ||| block_word_under(tokens, taken, owes, start) && block_under(tokens, taken, start, end, kind)
        ||| first == TokenKind::If && if_under(tokens, taken, owes, start, end, kind)
        ||| first == TokenKind::LeftBrace && braced_under(tokens, taken, start, end, kind)
        ||| first == TokenKind::Hole && hole_lambda_under(tokens, taken, owes, start, end, kind)
        ||| definition_word(first) && let_under(tokens, taken, owes, start, end, kind)
    }
}

/// What a `(` at `start` opens under the readings taken where no `=>` comes after its `)`: `()`, a tuple, or one
/// expression in parentheses; or where one does, the same forms.
spec fn parenthesized_under(tokens: Seq<Token>, taken: Map<usize, usize>, start: int, end: int, kind: ExprKind) -> bool
    decreases end - start, 1nat,
{
    0 <= start && start + 1 < end && kind_in(tokens, end - 1) == TokenKind::RightParen && {
        ||| kind is Unit && end == start + 2
        ||| kind matches ExprKind::Tuple(items) && items@.len() >= 2 && exprs_listed_under(tokens, taken, start, end - 1,
            items@, true)
        ||| expr_reads_under(tokens, taken, false, Binding::Any, start + 1, end - 1,
            Expr { kind, span: span_over(tokens, start + 1, end - 1) })
    }
}

/// `'[' (expr (',' expr)*)? ','? ']'` from the `[` at `start`, under the readings taken.
spec fn list_under(tokens: Seq<Token>, taken: Map<usize, usize>, start: int, end: int, kind: ExprKind) -> bool
    decreases end - start, 1nat,
{
    0 <= start && start + 1 < end && kind_in(tokens, end - 1) == TokenKind::RightBracket && match kind {
        ExprKind::List(items) => expressions_in_under(tokens, taken, start, end - 1, items@),
        _ => false,
    }
}

/// What starts with a name under the readings taken: `x => e`, `x' = e`, a call where the name may be called, a `(`
/// comes after it and what stands goes on there, or else the name.
spec fn named_under(tokens: Seq<Token>, taken: Map<usize, usize>, owes: bool, start: int, end: int, kind: ExprKind,
    may_call: bool) -> bool
    decreases end - start, 1nat,
{
    match kind {
        ExprKind::Name(name) => the_qualified_name(tokens, start, name) && end == qualified_end(start, name)
            && kind_in(tokens, end) != TokenKind::FatArrow && kind_in(tokens, end) != TokenKind::Prime
            && !(may_call && kind_in(tokens, end) == TokenKind::LeftParen && goes_on_under(taken, owes, end)),
        ExprKind::Call { operator, arguments } => may_call && the_qualified_name(tokens, start, operator)
            && kind_in(tokens, qualified_end(start, operator)) == TokenKind::LeftParen
            && goes_on_under(taken, owes, qualified_end(start, operator))
            && kind_in(tokens, end - 1) == TokenKind::RightParen && qualified_end(start, operator) < end - 1
            && expressions_in_under(tokens, taken, qualified_end(start, operator), end - 1, arguments@),
        ExprKind::Lambda { parameters, body } => parameters@.len() == 1 && (parameters@[0] matches Binder::Named(name)
            && the_qualified_name(tokens, start, name) && kind_in(tokens, qualified_end(start, name)) == TokenKind::FatArrow
            && qualified_end(start, name) + 1 < end
            && expr_reads_under(tokens, taken, owes, Binding::Any, qualified_end(start, name) + 1, end, *body)),
        ExprKind::Assign { variable, value } => the_qualified_name(tokens, start, variable)
            && kind_in(tokens, qualified_end(start, variable)) == TokenKind::Prime
            && kind_in(tokens, qualified_end(start, variable) + 1) == TokenKind::Equal
            && qualified_end(start, variable) + 2 < end
            && expr_reads_under(tokens, taken, owes, Binding::Comparison, qualified_end(start, variable) + 2, end, *value),
        _ => false,
    }
}

/// Between the brackets at `open` and `close`, under the readings taken: nothing, a comma alone, or expressions with
/// commas between them and perhaps one after the last.
spec fn expressions_in_under(tokens: Seq<Token>, taken: Map<usize, usize>, open: int, close: int, items: Seq<Expr>) -> bool
    decreases close - open, 8nat,
{
    ||| items.len() == 0 && (close == open + 1 || close == open + 2 && kind_in(tokens, open + 1) == TokenKind::Comma)
    ||| items.len() > 0 && exprs_listed_under(tokens, taken, open, close, items, true)
}

/// Between the brackets at `open` and `close`, expressions with commas between them under the readings taken, and if
/// `trailing` says so perhaps a comma after the last.
spec fn exprs_listed_under(tokens: Seq<Token>, taken: Map<usize, usize>, open: int, close: int, items: Seq<Expr>,
    trailing: bool) -> bool
    decreases close - open, 7nat,
{
    ||| open < close && exprs_between_under(tokens, taken, open + 1, close, items)
    ||| trailing && open + 1 < close && kind_in(tokens, close - 1) == TokenKind::Comma
        && exprs_between_under(tokens, taken, open + 1, close - 1, items)
}

/// Expressions with commas between them from `start` to `end`, under the readings taken.
spec fn exprs_between_under(tokens: Seq<Token>, taken: Map<usize, usize>, start: int, end: int, items: Seq<Expr>) -> bool
    decreases end - start, 6nat,
{
    if items.len() == 0 || !(start < end) {
        false
    } else if items.len() == 1 {
        expr_reads_under(tokens, taken, false, Binding::Any, start, end, items[0])
    } else {
        exists|comma: int| start < comma < end && #[trigger] element_comma_at(tokens, comma)
            && exprs_between_under(tokens, taken, start, comma, items.drop_last())
            && expr_reads_under(tokens, taken, false, Binding::Any, comma + 1, end, items.last())
    }
}

/// A block's items after its `{` at `open`, under the readings taken.
spec fn block_after_brace_under(tokens: Seq<Token>, taken: Map<usize, usize>, word: TokenKind, open: int, end: int,
    kind: ExprKind) -> bool
    decreases end - open, 0nat,
{
    open + 1 < end && kind_in(tokens, end - 1) == TokenKind::RightBrace && match kind {
        ExprKind::AndBlock(items) => word == TokenKind::And && exprs_listed_under(tokens, taken, open, end - 1, items@, true),
        ExprKind::OrBlock(items) => word == TokenKind::Or && exprs_listed_under(tokens, taken, open, end - 1, items@, true),
        ExprKind::All(items) => word == TokenKind::All && exprs_listed_under(tokens, taken, open, end - 1, items@, true),
        ExprKind::Any(items) => word == TokenKind::Any && exprs_listed_under(tokens, taken, open, end - 1, items@, true),
        _ => false,
    }
}

/// A block from its word at `start`, under the readings taken.
spec fn block_under(tokens: Seq<Token>, taken: Map<usize, usize>, start: int, end: int, kind: ExprKind) -> bool
    decreases end - start, 1nat,
{
    0 <= start && start + 1 < end && kind_in(tokens, start + 1) == TokenKind::LeftBrace
        && block_after_brace_under(tokens, taken, kind_in(tokens, start), start + 1, end, kind)
}

/// `if (a) b else`, under the readings taken.
spec fn if_branch_under(tokens: Seq<Token>, taken: Map<usize, usize>, start: int, end: int, branch: IfBranch) -> bool
    decreases end - start, 0nat,
{
    kind_in(tokens, start) == TokenKind::If && kind_in(tokens, start + 1) == TokenKind::LeftParen
        && kind_in(tokens, end - 1) == TokenKind::Else
        && exists|close: int| start + 2 < close < end - 1 && #[trigger] condition_closes_at(tokens, close)
            && expr_reads_under(tokens, taken, false, Binding::Any, start + 2, close, branch.condition)
            && expr_reads_under(tokens, taken, false, Binding::Any, close + 1, end - 1, branch.then)
}

/// Branches one after another from `start` to `end`, under the readings taken.
spec fn if_branches_under(tokens: Seq<Token>, taken: Map<usize, usize>, start: int, end: int, branches: Seq<IfBranch>)
    -> bool
    decreases end - start, 1nat,
{
    if branches.len() == 0 || !(start < end) {
        false
    } else if branches.len() == 1 {
        if_branch_under(tokens, taken, start, end, branches[0])
    } else {
        exists|next: int| start < next < end && #[trigger] branch_at(tokens, next)
            && if_branches_under(tokens, taken, start, next, branches.drop_last())
            && if_branch_under(tokens, taken, next, end, branches.last())
    }
}

/// `if (a) b else if (c) d else e` under the readings taken, the last `else` owing what the whole does.
spec fn if_under(tokens: Seq<Token>, taken: Map<usize, usize>, owes: bool, start: int, end: int, kind: ExprKind) -> bool
    decreases end - start, 1nat,
{
    match kind {
        ExprKind::If { branches, otherwise } => exists|after: int| start < after < end
            && #[trigger] branches_end_at(tokens, after)
            && if_branches_under(tokens, taken, start, after, branches@)
            && expr_reads_under(tokens, taken, owes, Binding::Any, after, end, *otherwise),
        _ => false,
    }
}

/// A record's item from `start` to `end`, under the readings taken.
spec fn record_item_under(tokens: Seq<Token>, taken: Map<usize, usize>, start: int, end: int, label: Option<Name>,
    value: Expr) -> bool
    decreases end - start, 0nat,
{
    start < end && match label {
        None => kind_in(tokens, start) == TokenKind::Spread
            && expr_reads_under(tokens, taken, false, Binding::Any, start + 1, end, value),
        Some(label) => identifier_reads(tokens, start, label) && start < name_pairs_end(tokens, start + 1)
            && name_pairs_end(tokens, start + 1) < end
            && kind_in(tokens, name_pairs_end(tokens, start + 1)) == TokenKind::Colon
            && expr_reads_under(tokens, taken, false, Binding::Any, name_pairs_end(tokens, start + 1) + 1, end, value),
    }
}

/// A record's items with commas between them from `start` to `end`, under the readings taken.
spec fn record_items_between_under(tokens: Seq<Token>, taken: Map<usize, usize>, start: int, end: int,
    labels: Seq<Option<Name>>, values: Seq<Expr>) -> bool
    decreases end - start, 1nat,
{
    if labels.len() == 0 || labels.len() != values.len() || !(start < end) {
        false
    } else if labels.len() == 1 {
        record_item_under(tokens, taken, start, end, labels[0], values[0])
    } else {
        exists|comma: int| start < comma < end && #[trigger] element_comma_at(tokens, comma)
            && record_items_between_under(tokens, taken, start, comma, labels.drop_last(), values.drop_last())
            && record_item_under(tokens, taken, comma + 1, end, labels.last(), values.last())
    }
}

/// A record's items between its braces, perhaps with a comma after the last, under the readings taken.
spec fn record_items_listed_under(tokens: Seq<Token>, taken: Map<usize, usize>, open: int, close: int,
    labels: Seq<Option<Name>>, values: Seq<Expr>) -> bool
    decreases close - open, 2nat,
{
    ||| open < close && record_items_between_under(tokens, taken, open + 1, close, labels, values)
    ||| open + 1 < close && kind_in(tokens, close - 1) == TokenKind::Comma
        && record_items_between_under(tokens, taken, open + 1, close - 1, labels, values)
}

/// A record from its `{` at `start`, under the readings taken.
spec fn record_under(tokens: Seq<Token>, taken: Map<usize, usize>, start: int, end: int, kind: ExprKind) -> bool
    decreases end - start, 0nat,
{
    0 <= start && start + 1 < end - 1 && kind_in(tokens, end - 1) == TokenKind::RightBrace && match kind {
        ExprKind::Record { spread, fields } => exists|labels: Seq<Option<Name>>, values: Seq<Expr>|
            #[trigger] record_built(labels, values, spread, fields@)
            && record_items_listed_under(tokens, taken, start, end - 1, labels, values),
        _ => false,
    }
}

/// What a `{` opens under the readings taken: a record where one opens, else one expression in braces.
spec fn braced_under(tokens: Seq<Token>, taken: Map<usize, usize>, start: int, end: int, kind: ExprKind) -> bool
    decreases end - start, 1nat,
{
    ||| record_opens(tokens, start) && record_under(tokens, taken, start, end, kind)
    ||| !record_opens(tokens, start) && 0 <= start && start + 1 < end && kind_in(tokens, end - 1) == TokenKind::RightBrace
        && expr_reads_under(tokens, taken, false, Binding::Any, start + 1, end - 1,
            Expr { kind, span: span_over(tokens, start + 1, end - 1) })
}

/// A lambda from its `(` at `start` under the readings taken, its body owing what the lambda does.
spec fn lambda_in_parens_under(tokens: Seq<Token>, taken: Map<usize, usize>, owes: bool, start: int, end: int,
    kind: ExprKind) -> bool
    decreases end - start, 1nat,
{
    0 <= start && match kind {
        ExprKind::Lambda { parameters, body } => exists|close: int| start < close
            && kind_in(tokens, close) == TokenKind::RightParen
            && #[trigger] comma_list(binder_items(), tokens, start + 1, close, parameters@)
            && kind_in(tokens, close + 1) == TokenKind::FatArrow && close + 2 < end
            && expr_reads_under(tokens, taken, owes, Binding::Any, close + 2, end, *body),
        ExprKind::TupleLambda { parameters, body } => kind_in(tokens, start + 1) == TokenKind::LeftParen
            && tokens[start + 1].group.commas > 0 && exists|close: int| start + 1 < close
            && kind_in(tokens, close) == TokenKind::RightParen
            && #[trigger] comma_list(binder_items(), tokens, start + 2, close, parameters@)
            && kind_in(tokens, close + 1) == TokenKind::RightParen && kind_in(tokens, close + 2) == TokenKind::FatArrow
            && close + 3 < end && expr_reads_under(tokens, taken, owes, Binding::Any, close + 3, end, *body),
        _ => false,
    }
}

/// `_ => e` under the readings taken, its body owing what the lambda does.
spec fn hole_lambda_under(tokens: Seq<Token>, taken: Map<usize, usize>, owes: bool, start: int, end: int, kind: ExprKind)
    -> bool
    decreases end - start, 1nat,
{
    0 <= start < tokens.len() && start + 2 < end && kind_in(tokens, start) == TokenKind::Hole
        && kind_in(tokens, start + 1) == TokenKind::FatArrow && match kind {
        ExprKind::Lambda { parameters, body } => parameters@.len() == 1
            && parameters@[0] == Binder::Hole(span_of(tokens[start]))
            && expr_reads_under(tokens, taken, owes, Binding::Any, start + 2, end, *body),
        _ => false,
    }
}

/// An arm from its pattern at `start`, under the readings taken.
spec fn arm_under(tokens: Seq<Token>, taken: Map<usize, usize>, start: int, end: int, arm: MatchArm) -> bool
    decreases end - start, 0nat,
{
    arm_pattern_reads(tokens, start, arm.pattern) && start < arm_pattern_end(tokens, start, arm.pattern)
        && arm_pattern_end(tokens, start, arm.pattern) + 1 < end
        && kind_in(tokens, arm_pattern_end(tokens, start, arm.pattern)) == TokenKind::FatArrow
        && expr_reads_under(tokens, taken, false, Binding::Any, arm_pattern_end(tokens, start, arm.pattern) + 1, end,
            arm.body)
}

/// Arms with `|` between them from `start` to `end`, under the readings taken.
spec fn arms_under(tokens: Seq<Token>, taken: Map<usize, usize>, start: int, end: int, arms: Seq<MatchArm>) -> bool
    decreases end - start, 1nat,
{
    if arms.len() == 0 || !(start < end) {
        false
    } else if arms.len() == 1 {
        arm_under(tokens, taken, start, end, arms[0])
    } else {
        exists|pipe: int| start < pipe < end && #[trigger] arm_pipe_at(tokens, pipe)
            && arms_under(tokens, taken, start, pipe, arms.drop_last())
            && arm_under(tokens, taken, pipe + 1, end, arms.last())
    }
}

/// `'match' expr '{' '|'? arm ('|' arm)* '}'` from `start`, under the readings taken.
spec fn match_under(tokens: Seq<Token>, taken: Map<usize, usize>, start: int, end: int, kind: ExprKind) -> bool
    decreases end - start, 1nat,
{
    match kind {
        ExprKind::Match { scrutinee, arms } => exists|brace: int| start + 1 < brace && brace + 1 < end - 1
            && #[trigger] scrutinee_ends_at(tokens, brace)
            && expr_reads_under(tokens, taken, false, Binding::Any, start + 1, brace, *scrutinee)
            && kind_in(tokens, end - 1) == TokenKind::RightBrace
            && arms_under(tokens, taken, arms_from(tokens, brace), end - 1, arms@),
        _ => false,
    }
}

/// The expression a definition before a body gives, from `start`, owing the body, and perhaps a `;` after it, up to
/// `end`, under the readings taken.
spec fn value_then_end_under(tokens: Seq<Token>, taken: Map<usize, usize>, start: int, end: int, value: Expr) -> bool
    decreases end - start, 6nat,
{
    exists|value_ends: int| #[trigger] then_semicolon(tokens, value_ends, end) && start <= value_ends
        && expr_reads_under(tokens, taken, true, Binding::Any, start, value_ends, value)
}

/// Plain parameters from `start` up to `after` where a body is owed, under the readings taken: in parentheses where
/// `parameter_shape` finds them plain and the readings taken hold the first reading at the `(`, else none.
spec fn plain_parameters_under(tokens: Seq<Token>, taken: Map<usize, usize>, start: int, after: int,
    parameters: Seq<Binder>) -> bool {
    if kind_in(tokens, start) == TokenKind::LeftParen && parameter_shape_at(tokens, start) == ParameterShape::Plain
        && reading_at(taken, start) == 0 {
        ||| kind_in(tokens, start + 1) == TokenKind::RightParen && parameters.len() == 0 && after == start + 2
        ||| kind_in(tokens, start + 1) != TokenKind::RightParen && start + 1 < after
            && kind_in(tokens, after - 1) == TokenKind::RightParen
            && listed_up_to(binder_items(), tokens, start + 1, after - 1, parameters, true)
    } else {
        parameters.len() == 0 && after == start
    }
}

/// `':' type` from `at` to `end` owing the body, under the readings taken, or no annotation where no `:` stands at `at`.
spec fn annotation_under(tokens: Seq<Token>, taken: Map<usize, usize>, at: int, end: int, annotation: Option<Type>) -> bool {
    if kind_in(tokens, at) == TokenKind::Colon {
        annotation matches Some(read) && owed_type_read_under(tokens, taken, TypeBinding::Any, at + 1, end, read)
    } else {
        annotation is None && end == at
    }
}

/// `'(' annotated parameters ')' ':' type` from `start` to `end`, the result owing the body, under the readings taken.
spec fn annotated_signature_under(tokens: Seq<Token>, taken: Map<usize, usize>, start: int, end: int,
    signature: Signature) -> bool {
    kind_in(tokens, start) == TokenKind::LeftParen && match signature {
        Signature::Annotated { parameters, result } => exists|close: int| start < close
            && #[trigger] kind_in(tokens, close) == TokenKind::RightParen
            && listed_up_to(annotated_parameter_items(), tokens, start + 1, close, parameters@, true)
            && kind_in(tokens, close + 1) == TokenKind::Colon
            && owed_type_read_under(tokens, taken, TypeBinding::Any, close + 2, end, result),
        _ => false,
    }
}

/// The parameters and annotation after a definition's name from `start` to `end`, where a body is owed, under the
/// readings taken.
spec fn signature_under(tokens: Seq<Token>, taken: Map<usize, usize>, start: int, end: int, signature: Signature) -> bool {
    if kind_in(tokens, start) == TokenKind::LeftParen && parameter_shape_at(tokens, start) == ParameterShape::Annotated {
        annotated_signature_under(tokens, taken, start, end, signature)
    } else {
        signature matches Signature::Plain { parameters, annotation } && exists|after: int|
            #[trigger] plain_parameters_under(tokens, taken, start, after, parameters@)
            && annotation_under(tokens, taken, after, end, annotation)
    }
}

/// A definition before a body from `start` to `end`, under the readings taken.
spec fn definition_under(tokens: Seq<Token>, taken: Map<usize, usize>, start: int, end: int, definition: Definition) -> bool
    decreases end - start, 0nat,
{
    &&& 0 <= start < end
    &&& match definition {
        Definition::Destructuring(apart) => apart.span == span_over(tokens, start, end)
            && qualifier_reads(tokens, start, qualifier_end(tokens, start),
                if apart.pure { Qualifier::PureVal } else { Qualifier::Val })
            && (kind_in(tokens, qualifier_end(tokens, start)) == TokenKind::LeftParen
                || kind_in(tokens, qualifier_end(tokens, start)) == TokenKind::LeftBrace)
            && exists|equal: int| #[trigger] pattern_reads(tokens, qualifier_end(tokens, start), equal, apart.pattern)
                && qualifier_end(tokens, start) < equal && equal < end && kind_in(tokens, equal) == TokenKind::Equal
                && value_then_end_under(tokens, taken, equal + 1, end, apart.value),
        Definition::Operator(operator) => operator.span == span_over(tokens, start, end)
            && qualifier_reads(tokens, start, qualifier_end(tokens, start), operator.qualifier)
            && !((operator.qualifier == Qualifier::Val || operator.qualifier == Qualifier::PureVal)
                && (kind_in(tokens, qualifier_end(tokens, start)) == TokenKind::LeftParen
                    || kind_in(tokens, qualifier_end(tokens, start)) == TokenKind::LeftBrace))
            && after_dot_reads(tokens, qualifier_end(tokens, start), operator.name)
            && exists|signed: int| #[trigger] signature_under(tokens, taken, qualified_end(qualifier_end(tokens, start),
                operator.name), signed, operator.signature)
                && qualified_end(qualifier_end(tokens, start), operator.name) <= signed
                && match operator.body {
                    Some(value) => kind_in(tokens, signed) == TokenKind::Equal && signed < end
                        && value_then_end_under(tokens, taken, signed + 1, end, value),
                    None => kind_in(tokens, signed) != TokenKind::Equal && then_semicolon(tokens, signed, end),
                },
    }
}

/// Definitions one after another from `start` to `end`, each owing a body, under the readings taken.
spec fn definitions_under(tokens: Seq<Token>, taken: Map<usize, usize>, start: int, end: int,
    definitions: Seq<Definition>) -> bool
    decreases end - start, 1nat,
{
    if definitions.len() == 0 {
        end == start
    } else {
        exists|at: int| start <= at < end && definition_word(#[trigger] kind_in(tokens, at))
            && definitions_under(tokens, taken, start, at, definitions.drop_last())
            && definition_under(tokens, taken, at, end, definitions.last())
    }
}

/// Definitions and then the body they owe, from `start` to `end`, under the readings taken, the body owing what the
/// whole does.
spec fn let_under(tokens: Seq<Token>, taken: Map<usize, usize>, owes: bool, start: int, end: int, kind: ExprKind) -> bool
    decreases end - start, 1nat,
{
    match kind {
        ExprKind::Let { definitions, body } => definitions@.len() > 0 && exists|mid: int| start < mid < end
            && !definition_word(#[trigger] kind_in(tokens, mid)) && definitions_under(tokens, taken, start, mid, definitions@)
            && expr_reads_under(tokens, taken, owes, Binding::Any, mid, end, *body),
        _ => false,
    }
}

@*/

/*@

/// Such a chain is at least one token, and its tree spans its tokens.
proof fn under_chain_spans(tokens: Seq<Token>, taken: Map<usize, usize>, owes: bool, floor: Binding, start: int, end: int,
    read: Expr)
    requires
        expr_chain_under(tokens, taken, owes, floor, start, end, read),
    ensures
        0 <= start < end <= tokens.len(),
        read.span == span_over(tokens, start, end),
{
    if primary_expr_under(tokens, taken, owes, start, end, read) {
    }
}

/// So is such an expression.
proof fn under_takes_a_token(tokens: Seq<Token>, taken: Map<usize, usize>, owes: bool, floor: Binding, start: int,
    end: int, read: Expr)
    requires
        expr_reads_under(tokens, taken, owes, floor, start, end, read),
    ensures
        0 <= start < end <= tokens.len(),
        read.span == span_over(tokens, start, end),
{
    under_chain_spans(tokens, taken, owes, floor, start, end, read);
}

/// A chain read to `end` under the readings taken, as a tree of this kind spanning its tokens.
spec fn chain_under_to(tokens: Seq<Token>, taken: Map<usize, usize>, owes: bool, floor: Binding, start: int, end: int,
    kind: ExprKind) -> bool {
    expr_chain_under(tokens, taken, owes, floor, start, end, Expr { kind, span: span_over(tokens, start, end) })
}

/// A reading before any link, its tree spanning its tokens, is a chain.
proof fn under_primary_spanned(tokens: Seq<Token>, taken: Map<usize, usize>, owes: bool, floor: Binding, from: int,
    end: int, read: Expr)
    requires
        primary_kind_under(tokens, taken, owes, from, end, read.kind),
        end <= tokens.len(),
        from < tokens.len() ==> read.span.start == tokens[from].start,
        0 < end <= tokens.len() ==> read.span.end == tokens[end - 1].end,
    ensures
        expr_chain_under(tokens, taken, owes, floor, from, end, read),
{
    assert(read.span == span_over(tokens, from, end));
    assert(primary_expr_under(tokens, taken, owes, from, end, read));
}

/// A chain of this kind whose tree spans its tokens.
proof fn under_chain_spanned(tokens: Seq<Token>, taken: Map<usize, usize>, owes: bool, floor: Binding, from: int,
    end: int, read: Expr)
    requires
        chain_under_to(tokens, taken, owes, floor, from, end, read.kind),
        from < tokens.len() ==> read.span.start == tokens[from].start,
        0 < end <= tokens.len() ==> read.span.end == tokens[end - 1].end,
    ensures
        expr_chain_under(tokens, taken, owes, floor, from, end, read),
{
    let spanned = Expr { kind: read.kind, span: span_over(tokens, from, end) };
    under_chain_spans(tokens, taken, owes, floor, from, end, spanned);
    assert(read.span == spanned.span);
    assert(read == spanned);
}

/// An operator link under the readings taken.
proof fn under_binary_linked<'t>(tokens: Seq<Token>, taken: Map<usize, usize>, owes: bool, floor: Binding, from: int,
    link: int, end: int, before: Expr<'t>, right: Expr<'t>, kind: ExprKind<'t>)
    requires
        expr_chain_under(tokens, taken, owes, floor, from, link, before),
        binary_at(kind_in(tokens, link)) is Some,
        tightness(binary_at(kind_in(tokens, link))->Some_0.1) >= tightness(floor),
        opens_a_body_too(kind_in(tokens, link)) ==> goes_on_under(taken, owes, link),
        expr_reads_under(tokens, taken, owes, binary_at(kind_in(tokens, link))->Some_0.2, link + 1, end, right),
        kind matches ExprKind::Binary { operator, left, right: after } && operator == binary_at(kind_in(tokens, link))->Some_0.0
            && *left == before && *after == right,
    ensures
        chain_under_to(tokens, taken, owes, floor, from, end, kind),
{
    under_chain_spans(tokens, taken, owes, floor, from, link, before);
    under_takes_a_token(tokens, taken, owes, binary_at(kind_in(tokens, link))->Some_0.2, link + 1, end, right);
    assert(binary_at(kind_in(tokens, link)) is Some);
}

/// A field or a tuple's item under the readings taken.
proof fn under_field_linked<'t>(tokens: Seq<Token>, taken: Map<usize, usize>, owes: bool, floor: Binding, from: int,
    dot: int, before: Expr<'t>, name: QualifiedName<'t>, kind: ExprKind<'t>)
    requires
        expr_chain_under(tokens, taken, owes, floor, from, dot, before),
        kind_in(tokens, dot) == TokenKind::Dot,
        after_dot_reads(tokens, dot + 1, name),
        !(kind_in(tokens, qualified_end(dot + 1, name)) == TokenKind::LeftParen
            && goes_on_under(taken, owes, qualified_end(dot + 1, name))),
        kind == (ExprKind::Field { record: Box::new(before), field: name })
            || name.rest@.len() == 0 && (kind matches ExprKind::TupleItem { tuple, item: _ } && *tuple == before),
    ensures
        chain_under_to(tokens, taken, owes, floor, from, qualified_end(dot + 1, name), kind),
{
    let end = qualified_end(dot + 1, name);
    under_chain_spans(tokens, taken, owes, floor, from, dot, before);
    if !operator_word(kind_in(tokens, dot + 1)) {
        qualified_name_well_bracketed(tokens, dot + 1, name);
    }
    assert(link_at(tokens, dot, TokenKind::Dot));
    if kind is TupleItem {
        assert(end - 2 == dot);
        assert(after_dot_reads(tokens, end - 1, name));
    }
    assert(expr_chain_under(tokens, taken, owes, floor, from, end, Expr { kind, span: span_over(tokens, from, end) }));
}

/// A method call under the readings taken.
proof fn under_method_linked<'t>(tokens: Seq<Token>, taken: Map<usize, usize>, owes: bool, floor: Binding, from: int,
    dot: int, end: int, before: Expr<'t>, name: QualifiedName<'t>, kind: ExprKind<'t>)
    requires
        expr_chain_under(tokens, taken, owes, floor, from, dot, before),
        kind_in(tokens, dot) == TokenKind::Dot,
        after_dot_reads(tokens, dot + 1, name),
        kind_in(tokens, qualified_end(dot + 1, name)) == TokenKind::LeftParen,
        goes_on_under(taken, owes, qualified_end(dot + 1, name)),
        kind_in(tokens, end - 1) == TokenKind::RightParen,
        kind matches ExprKind::MethodCall { receiver, operator, arguments } && *receiver == before && operator == name
            && (arguments@.len() == 0 && end == qualified_end(dot + 1, name) + 2
                || arguments@.len() > 0 && exprs_listed_under(tokens, taken, qualified_end(dot + 1, name), end - 1,
                    arguments@, false)),
    ensures
        chain_under_to(tokens, taken, owes, floor, from, end, kind),
{
    let open = qualified_end(dot + 1, name);
    under_chain_spans(tokens, taken, owes, floor, from, dot, before);
    if !operator_word(kind_in(tokens, dot + 1)) {
        qualified_name_well_bracketed(tokens, dot + 1, name);
    }
    match kind {
        ExprKind::MethodCall { receiver: _, operator: _, arguments } => {
            if arguments@.len() > 0 {
                assert(open < end - 1);
            }
        },
        _ => {},
    }
    assert(link_at(tokens, dot, TokenKind::Dot));
}

/// An index under the readings taken.
proof fn under_index_linked<'t>(tokens: Seq<Token>, taken: Map<usize, usize>, owes: bool, floor: Binding, from: int,
    open: int, end: int, before: Expr<'t>, index: Expr<'t>, kind: ExprKind<'t>)
    requires
        expr_chain_under(tokens, taken, owes, floor, from, open, before),
        indexes_at(tokens, open),
        goes_on_under(taken, owes, open),
        expr_reads_under(tokens, taken, false, Binding::Any, open + 1, end - 1, index),
        kind_in(tokens, end - 1) == TokenKind::RightBracket,
        kind matches ExprKind::Index { list, index: at } && *list == before && *at == index,
    ensures
        chain_under_to(tokens, taken, owes, floor, from, end, kind),
{
    under_chain_spans(tokens, taken, owes, floor, from, open, before);
    under_takes_a_token(tokens, taken, false, Binding::Any, open + 1, end - 1, index);
    assert(indexes_at(tokens, open));
}

/// Items an item reading reads, each under the readings taken where it starts, are expressions with commas between them
/// under those readings.
proof fn exprs_from_under(reads: spec_fn(Seq<Token>, int, int, Expr) -> bool, tokens: Seq<Token>,
    taken: Map<usize, usize>, start: int, end: int, items: Seq<Expr>)
    requires
        forall|from: int, to: int, one: Expr| #[trigger] reads(tokens, from, to, one)
            ==> expr_open_item(tokens, taken, from, to, one),
        comma_list(reads, tokens, start, end, items),
    ensures
        exprs_between_under(tokens, taken, start, end, items),
    decreases items.len(),
{
    if items.len() == 1 {
        assert(reads(tokens, start, end, items[0]));
        under_takes_a_token(tokens, taken, false, Binding::Any, start, end, items[0]);
    } else {
        let comma = choose|comma: int| #[trigger] kind_in(tokens, comma) == TokenKind::Comma
            && comma_list(reads, tokens, start, comma, items.drop_last()) && reads(tokens, comma + 1, end, items.last());
        assert(reads(tokens, comma + 1, end, items.last()));
        under_takes_a_token(tokens, taken, false, Binding::Any, comma + 1, end, items.last());
        exprs_from_under(reads, tokens, taken, start, comma, items.drop_last());
        exprs_under_in_order(tokens, taken, start, comma, items.drop_last());
        assert(element_comma_at(tokens, comma));
    }
}

/// Expressions with commas between them under the readings taken end after they start.
proof fn exprs_under_in_order(tokens: Seq<Token>, taken: Map<usize, usize>, start: int, end: int, items: Seq<Expr>)
    requires
        exprs_between_under(tokens, taken, start, end, items),
    ensures
        start < end,
{
}

/// So between brackets, perhaps with a comma after the last.
proof fn exprs_listed_from_under(reads: spec_fn(Seq<Token>, int, int, Expr) -> bool, tokens: Seq<Token>,
    taken: Map<usize, usize>, open: int, close: int, items: Seq<Expr>, trailing: bool)
    requires
        forall|from: int, to: int, one: Expr| #[trigger] reads(tokens, from, to, one)
            ==> expr_open_item(tokens, taken, from, to, one),
        listed_up_to(reads, tokens, open + 1, close, items, trailing),
    ensures
        exprs_listed_under(tokens, taken, open, close, items, trailing),
        items.len() > 0,
{
    if comma_list(reads, tokens, open + 1, close, items) {
        exprs_from_under(reads, tokens, taken, open + 1, close, items);
        exprs_under_in_order(tokens, taken, open + 1, close, items);
    } else {
        exprs_from_under(reads, tokens, taken, open + 1, close - 1, items);
        exprs_under_in_order(tokens, taken, open + 1, close - 1, items);
    }
}

@*/

/*@

/// What the parser reads a `(` as under the readings taken: a parenthesis where no lambda opens, or a lambda.
spec fn paren_kind_under(tokens: Seq<Token>, taken: Map<usize, usize>, owes: bool, start: int, end: int, kind: ExprKind)
    -> bool {
    ||| parenthesized_under(tokens, taken, start, end, kind) && opens_no_lambda(tokens, start)
    ||| lambda_in_parens_under(tokens, taken, owes, start, end, kind)
}

/// `(x, y) => e` under the readings taken.
proof fn under_lambda_read<'t>(tokens: Seq<Token>, taken: Map<usize, usize>, owes: bool, start: int, close: int, end: int,
    kind: ExprKind<'t>)
    requires
        0 <= start < close,
        kind_in(tokens, close) == TokenKind::RightParen,
        kind_in(tokens, close + 1) == TokenKind::FatArrow,
        close + 2 < end,
        kind matches ExprKind::Lambda { parameters, body } && comma_list(binder_items(), tokens, start + 1, close, parameters@)
            && expr_reads_under(tokens, taken, owes, Binding::Any, close + 2, end, *body),
    ensures
        lambda_in_parens_under(tokens, taken, owes, start, end, kind),
{
}

/// `((x, y)) => e` under the readings taken.
proof fn under_tuple_lambda_read<'t>(tokens: Seq<Token>, taken: Map<usize, usize>, owes: bool, start: int, close: int,
    end: int, kind: ExprKind<'t>)
    requires
        0 <= start,
        start + 1 < close,
        kind_in(tokens, start + 1) == TokenKind::LeftParen,
        tokens[start + 1].group.commas > 0,
        kind_in(tokens, close) == TokenKind::RightParen,
        kind_in(tokens, close + 1) == TokenKind::RightParen,
        kind_in(tokens, close + 2) == TokenKind::FatArrow,
        close + 3 < end,
        kind matches ExprKind::TupleLambda { parameters, body } && comma_list(binder_items(), tokens, start + 2, close,
            parameters@) && expr_reads_under(tokens, taken, owes, Binding::Any, close + 3, end, *body),
    ensures
        lambda_in_parens_under(tokens, taken, owes, start, end, kind),
{
}

/// `'(' expr ')'` under the readings taken, which is that expression.
proof fn under_paren_one_read(tokens: Seq<Token>, taken: Map<usize, usize>, from: int, middle: int, first: Expr)
    requires
        0 <= from,
        expr_reads_under(tokens, taken, false, Binding::Any, from + 1, middle, first),
        kind_in(tokens, middle) == TokenKind::RightParen,
    ensures
        parenthesized_under(tokens, taken, from, middle + 1, first.kind),
        middle + 1 <= tokens.len(),
{
    under_takes_a_token(tokens, taken, false, Binding::Any, from + 1, middle, first);
    assert(Expr { kind: first.kind, span: span_over(tokens, from + 1, middle) } == first);
}

/// An expression, a comma and more expressions with commas between them, under the readings taken.
proof fn under_after_first<'t>(tokens: Seq<Token>, taken: Map<usize, usize>, start: int, comma: int, end: int,
    first: Expr<'t>, rest: Seq<Expr<'t>>)
    requires
        expr_reads_under(tokens, taken, false, Binding::Any, start, comma, first),
        kind_in(tokens, comma) == TokenKind::Comma,
        exprs_between_under(tokens, taken, comma + 1, end, rest),
    ensures
        exprs_between_under(tokens, taken, start, end, seq![first] + rest),
    decreases rest.len(),
{
    under_takes_a_token(tokens, taken, false, Binding::Any, start, comma, first);
    assert(element_comma_at(tokens, comma));
    let all = seq![first] + rest;
    if rest.len() == 1 {
        under_takes_a_token(tokens, taken, false, Binding::Any, comma + 1, end, rest[0]);
        assert(all.drop_last() =~= seq![first]);
        assert(all.last() == rest[0]);
        assert(exprs_between_under(tokens, taken, start, comma, all.drop_last()));
    } else {
        let later = choose|later: int| comma + 1 < later < end && #[trigger] element_comma_at(tokens, later)
            && exprs_between_under(tokens, taken, comma + 1, later, rest.drop_last())
            && expr_reads_under(tokens, taken, false, Binding::Any, later + 1, end, rest.last());
        under_after_first(tokens, taken, start, comma, later, first, rest.drop_last());
        assert(all.drop_last() =~= seq![first] + rest.drop_last());
        assert(all.last() == rest.last());
        assert(element_comma_at(tokens, later));
    }
}

/// `'(' expr ',' expr (',' expr)* ','? ')'` under the readings taken.
proof fn under_tuple_read<'t>(tokens: Seq<Token>, taken: Map<usize, usize>, from: int, middle: int, close: int,
    first: Expr<'t>, later: Seq<Expr<'t>>, kind: ExprKind<'t>)
    requires
        0 <= from,
        expr_reads_under(tokens, taken, false, Binding::Any, from + 1, middle, first),
        kind_in(tokens, middle) == TokenKind::Comma,
        exprs_listed_under(tokens, taken, middle, close, later, true),
        kind_in(tokens, close) == TokenKind::RightParen,
        kind matches ExprKind::Tuple(items) && items@ == seq![first] + later,
    ensures
        parenthesized_under(tokens, taken, from, close + 1, kind),
        close + 1 <= tokens.len(),
{
    let items = match kind {
        ExprKind::Tuple(items) => items@,
        _ => seq![],
    };
    under_takes_a_token(tokens, taken, false, Binding::Any, from + 1, middle, first);
    if exprs_between_under(tokens, taken, middle + 1, close, later) {
        under_after_first(tokens, taken, from + 1, middle, close, first, later);
        exprs_under_in_order(tokens, taken, middle + 1, close, later);
    } else {
        under_after_first(tokens, taken, from + 1, middle, close - 1, first, later);
        exprs_under_in_order(tokens, taken, middle + 1, close - 1, later);
    }
    assert(exprs_listed_under(tokens, taken, from, close, items, true));
}

/// `'match' expr '{' '|'? arm ('|' arm)* '}'` under the readings taken.
proof fn under_match_read<'t>(tokens: Seq<Token>, taken: Map<usize, usize>, start: int, brace: int, end: int,
    kind: ExprKind<'t>)
    requires
        kind matches ExprKind::Match { scrutinee, arms } && start + 1 < brace && brace + 1 < end - 1
            && scrutinee_ends_at(tokens, brace)
            && expr_reads_under(tokens, taken, false, Binding::Any, start + 1, brace, *scrutinee)
            && kind_in(tokens, end - 1) == TokenKind::RightBrace
            && arms_under(tokens, taken, arms_from(tokens, brace), end - 1, arms@),
    ensures
        match_under(tokens, taken, start, end, kind),
{
}

/// A record from its items under the readings taken.
proof fn under_record_read<'t>(tokens: Seq<Token>, taken: Map<usize, usize>, start: int, end: int,
    labels: Seq<Option<Name<'t>>>, values: Seq<Expr<'t>>, kind: ExprKind<'t>)
    requires
        0 <= start,
        start + 1 < end - 1,
        kind_in(tokens, end - 1) == TokenKind::RightBrace,
        record_items_listed_under(tokens, taken, start, end - 1, labels, values),
        kind matches ExprKind::Record { spread, fields } && record_built(labels, values, spread, fields@),
    ensures
        record_under(tokens, taken, start, end, kind),
{
}

/// A record's items so far, and one more after a comma, under the readings taken.
proof fn under_record_items_grow<'t>(tokens: Seq<Token>, taken: Map<usize, usize>, start: int, comma: int, end: int,
    labels: Seq<Option<Name<'t>>>, values: Seq<Expr<'t>>, label: Option<Name<'t>>, value: Expr<'t>)
    requires
        labels.len() == 0 ==> comma + 1 == start,
        labels.len() > 0 ==> start < comma && kind_in(tokens, comma) == TokenKind::Comma
            && record_items_between_under(tokens, taken, start, comma, labels, values),
        labels.len() == values.len(),
        record_item_under(tokens, taken, comma + 1, end, label, value),
    ensures
        record_items_between_under(tokens, taken, start, end, labels.push(label), values.push(value)),
        start < end,
{
    let grown = labels.push(label);
    let worth = values.push(value);
    assert(grown.drop_last() =~= labels);
    assert(worth.drop_last() =~= values);
    assert(grown.last() == label);
    assert(worth.last() == value);
    if labels.len() == 0 {
        assert(grown[0] == label);
        assert(worth[0] == value);
    } else {
        assert(element_comma_at(tokens, comma));
    }
}

@*/

/*@

/// A definition under the readings taken opens with a word a definition opens with.
proof fn under_definition_starts(tokens: Seq<Token>, taken: Map<usize, usize>, start: int, end: int,
    definition: Definition)
    requires
        definition_under(tokens, taken, start, end, definition),
    ensures
        definition_word(kind_in(tokens, start)),
        0 <= start < end,
{
}

/// Plain parameters and an annotation under the readings taken: so the signature reads.
proof fn under_plain_signature_read(tokens: Seq<Token>, taken: Map<usize, usize>, start: int, after: int, end: int,
    signature: Signature)
    requires
        !(kind_in(tokens, start) == TokenKind::LeftParen && parameter_shape_at(tokens, start) == ParameterShape::Annotated),
        signature matches Signature::Plain { parameters, annotation }
            && plain_parameters_under(tokens, taken, start, after, parameters@)
            && annotation_under(tokens, taken, after, end, annotation),
    ensures
        signature_under(tokens, taken, start, end, signature),
{
}

/// An annotated signature's parts under the readings taken: so the signature reads.
proof fn under_annotated_signature_read(tokens: Seq<Token>, taken: Map<usize, usize>, start: int, close: int, end: int,
    signature: Signature)
    requires
        kind_in(tokens, start) == TokenKind::LeftParen,
        signature matches Signature::Annotated { parameters, result } && start < close
            && kind_in(tokens, close) == TokenKind::RightParen
            && listed_up_to(annotated_parameter_items(), tokens, start + 1, close, parameters@, true)
            && kind_in(tokens, close + 1) == TokenKind::Colon
            && owed_type_read_under(tokens, taken, TypeBinding::Any, close + 2, end, result),
    ensures
        annotated_signature_under(tokens, taken, start, end, signature),
{
}

/// A signature read under the readings taken ends in the file.
proof fn under_signature_in_file(tokens: Seq<Token>, taken: Map<usize, usize>, start: int, end: int,
    signature: Signature)
    requires
        signature_under(tokens, taken, start, end, signature),
        start <= tokens.len(),
    ensures
        end <= tokens.len(),
{
    if kind_in(tokens, start) == TokenKind::LeftParen && parameter_shape_at(tokens, start) == ParameterShape::Annotated {
        match signature {
            Signature::Annotated { parameters, result } => {
                let close = choose|close: int| start < close && #[trigger] kind_in(tokens, close) == TokenKind::RightParen
                    && listed_up_to(annotated_parameter_items(), tokens, start + 1, close, parameters@, true)
                    && kind_in(tokens, close + 1) == TokenKind::Colon
                    && owed_type_read_under(tokens, taken, TypeBinding::Any, close + 2, end, result);
                owed_under_takes_a_token(tokens, taken, TypeBinding::Any, close + 2, end, result);
            },
            _ => {},
        }
    } else {
        match signature {
            Signature::Plain { parameters, annotation } => {
                let after = choose|after: int| #[trigger] plain_parameters_under(tokens, taken, start, after, parameters@)
                    && annotation_under(tokens, taken, after, end, annotation);
                match annotation {
                    Some(read) => {
                        owed_under_takes_a_token(tokens, taken, TypeBinding::Any, after + 1, end, read);
                    },
                    None => {},
                }
            },
            _ => {},
        }
    }
}

/// A pattern taken apart under the readings taken: so the definition reads.
proof fn under_destructuring_read(tokens: Seq<Token>, taken: Map<usize, usize>, start: int, equal: int, end: int,
    definition: Definition)
    requires
        0 <= start < end,
        definition matches Definition::Destructuring(apart) && apart.span == span_over(tokens, start, end)
            && qualifier_reads(tokens, start, qualifier_end(tokens, start),
                if apart.pure { Qualifier::PureVal } else { Qualifier::Val })
            && (kind_in(tokens, qualifier_end(tokens, start)) == TokenKind::LeftParen
                || kind_in(tokens, qualifier_end(tokens, start)) == TokenKind::LeftBrace)
            && pattern_reads(tokens, qualifier_end(tokens, start), equal, apart.pattern)
            && qualifier_end(tokens, start) < equal && equal < end && kind_in(tokens, equal) == TokenKind::Equal
            && value_then_end_under(tokens, taken, equal + 1, end, apart.value),
    ensures
        definition_under(tokens, taken, start, end, definition),
{
}

/// An operator's definition under the readings taken: so the definition reads.
proof fn under_operator_read(tokens: Seq<Token>, taken: Map<usize, usize>, start: int, signed: int, end: int,
    definition: Definition)
    requires
        0 <= start < end,
        definition matches Definition::Operator(operator) && operator.span == span_over(tokens, start, end)
            && qualifier_reads(tokens, start, qualifier_end(tokens, start), operator.qualifier)
            && !((operator.qualifier == Qualifier::Val || operator.qualifier == Qualifier::PureVal)
                && (kind_in(tokens, qualifier_end(tokens, start)) == TokenKind::LeftParen
                    || kind_in(tokens, qualifier_end(tokens, start)) == TokenKind::LeftBrace))
            && after_dot_reads(tokens, qualifier_end(tokens, start), operator.name)
            && signature_under(tokens, taken, qualified_end(qualifier_end(tokens, start), operator.name), signed,
                operator.signature)
            && qualified_end(qualifier_end(tokens, start), operator.name) <= signed
            && match operator.body {
                Some(value) => kind_in(tokens, signed) == TokenKind::Equal && signed < end
                    && value_then_end_under(tokens, taken, signed + 1, end, value),
                None => kind_in(tokens, signed) != TokenKind::Equal && then_semicolon(tokens, signed, end),
            },
    ensures
        definition_under(tokens, taken, start, end, definition),
{
}

/// A list's items from its `[` under the readings taken, each an item an item reading reads.
proof fn list_items_under(reads: spec_fn(Seq<Token>, int, int, Expr) -> bool, tokens: Seq<Token>,
    taken: Map<usize, usize>, open: int, inner: int)
    requires
        forall|from: int, to: int, one: Expr| #[trigger] reads(tokens, from, to, one)
            ==> expr_open_item(tokens, taken, from, to, one),
        0 <= open <= inner,
        open < tokens.len() ==> inner == open + 1,
    ensures
        forall|close: int, items: Seq<Expr>| #[trigger] listed_up_to(reads, tokens, inner, close, items, true)
            && kind_in(tokens, close) == TokenKind::RightBracket
            ==> open < close && expressions_in_under(tokens, taken, open, close, items),
{
    assert forall|from: int, to: int, one: Expr| #[trigger] reads(tokens, from, to, one)
        implies expr_item(tokens, from, to, one) by {
        assert(expr_open_item(tokens, taken, from, to, one));
    }
    assert forall|close: int, items: Seq<Expr>| #[trigger] listed_up_to(reads, tokens, inner, close, items, true)
        && kind_in(tokens, close) == TokenKind::RightBracket
        implies open < close && expressions_in_under(tokens, taken, open, close, items) by {
        if comma_list(reads, tokens, inner, close, items) {
            items_in_order(reads, tokens, inner, close, items);
        } else {
            items_in_order(reads, tokens, inner, close - 1, items);
        }
        assert(inner == open + 1);
        exprs_listed_from_under(reads, tokens, taken, open, close, items, true);
    }
}

@*/

/*@

// ---- with nothing taken, an expression under the readings taken is the first reading ----
//
// Where the readings taken hold nothing from an expression's first token to the one after it, and at each `match` with a
// `(` next no `{` comes after the bracket that closes it, every decision there takes its first reading: what stands goes
// on, and a `match` reads as where no body is owed. So the reading under the map is the one `expr_reads` says.

/// At a token of such a stretch, the readings taken hold the first reading, and a `match` reads alike.
proof fn unread_at(tokens: Seq<Token>, taken: Map<usize, usize>, start: int, end: int, at: int)
    requires
        unread_stretch(tokens, taken, start, end),
        0 <= start <= at <= end,
        end <= usize::MAX,
    ensures
        reading_at(taken, at) == 0,
        match_reads_alike_at(tokens, at),
{
    assert(!taken.dom().contains(at as usize));
}

/// `expr` under the readings taken, over such a stretch, is `expr`.
proof fn unread_expr(tokens: Seq<Token>, taken: Map<usize, usize>, owes: bool, floor: Binding, start: int, end: int,
    read: Expr)
    requires
        expr_reads_under(tokens, taken, owes, floor, start, end, read),
        unread_stretch(tokens, taken, start, end),
        0 <= start,
        end <= usize::MAX,
    ensures
        expr_reads(tokens, floor, start, end, read),
    decreases end - start, 5nat,
{
    under_takes_a_token(tokens, taken, owes, floor, start, end, read);
    unread_at(tokens, taken, start, end, end);
    unread_chain(tokens, taken, owes, floor, start, end, read);
}

/// So is a chain.
proof fn unread_chain(tokens: Seq<Token>, taken: Map<usize, usize>, owes: bool, floor: Binding, start: int, end: int,
    read: Expr)
    requires
        expr_chain_under(tokens, taken, owes, floor, start, end, read),
        unread_stretch(tokens, taken, start, end),
        0 <= start,
        end <= usize::MAX,
    ensures
        expr_chain_reads(tokens, floor, start, end, read),
    decreases end - start, 4nat,
{
    under_chain_spans(tokens, taken, owes, floor, start, end, read);
    if primary_expr_under(tokens, taken, owes, start, end, read) {
        unread_primary_kind(tokens, taken, owes, start, end, read.kind);
        assert(primary_expr_reads(tokens, start, end, read));
    } else if read.kind is Binary {
        unread_binary(tokens, taken, owes, floor, start, end, read);
    } else if read.kind is Field || read.kind is TupleItem {
        unread_field(tokens, taken, owes, floor, start, end, read);
    } else if read.kind is MethodCall {
        unread_method(tokens, taken, owes, floor, start, end, read);
    } else if read.kind is Index {
        unread_index(tokens, taken, owes, floor, start, end, read);
    }
}

/// So is an operator link.
proof fn unread_binary(tokens: Seq<Token>, taken: Map<usize, usize>, owes: bool, floor: Binding, start: int, end: int,
    read: Expr)
    requires
        expr_chain_under(tokens, taken, owes, floor, start, end, read),
        !primary_expr_under(tokens, taken, owes, start, end, read),
        read.kind is Binary,
        unread_stretch(tokens, taken, start, end),
        0 <= start,
        end <= usize::MAX,
    ensures
        expr_chain_reads(tokens, floor, start, end, read),
    decreases end - start, 3nat,
{
    match read.kind {
        ExprKind::Binary { operator, left, right } => {
            let link = choose|link: int| start < link < end
                && #[trigger] binary_at(kind_in(tokens, link)) is Some
                && binary_at(kind_in(tokens, link))->Some_0.0 == operator
                && tightness(binary_at(kind_in(tokens, link))->Some_0.1) >= tightness(floor)
                && (opens_a_body_too(kind_in(tokens, link)) ==> goes_on_under(taken, owes, link))
                && expr_chain_under(tokens, taken, owes, floor, start, link, *left)
                && expr_reads_under(tokens, taken, owes, binary_at(kind_in(tokens, link))->Some_0.2, link + 1, end,
                    *right);
            unread_within(tokens, taken, start, end, start, link);
            unread_within(tokens, taken, start, end, link + 1, end);
            unread_chain(tokens, taken, owes, floor, start, link, *left);
            unread_expr(tokens, taken, owes, binary_at(kind_in(tokens, link))->Some_0.2, link + 1, end, *right);
            binary_linked(tokens, floor, start, link, end, *left, *right, read.kind);
            assert(read == Expr { kind: read.kind, span: span_over(tokens, start, end) });
        },
        _ => {},
    }
}

/// So is a field or a tuple's item.
proof fn unread_field(tokens: Seq<Token>, taken: Map<usize, usize>, owes: bool, floor: Binding, start: int, end: int,
    read: Expr)
    requires
        expr_chain_under(tokens, taken, owes, floor, start, end, read),
        !primary_expr_under(tokens, taken, owes, start, end, read),
        read.kind is Field || read.kind is TupleItem,
        unread_stretch(tokens, taken, start, end),
        0 <= start,
        end <= usize::MAX,
    ensures
        expr_chain_reads(tokens, floor, start, end, read),
    decreases end - start, 3nat,
{
    unread_at(tokens, taken, start, end, end);
    match read.kind {
        ExprKind::Field { record, field } => {
            let dot = choose|dot: int| start < dot < end && #[trigger] link_at(tokens, dot, TokenKind::Dot)
                && expr_chain_under(tokens, taken, owes, floor, start, dot, *record)
                && after_dot_reads(tokens, dot + 1, field) && end == qualified_end(dot + 1, field)
                && !(kind_in(tokens, end) == TokenKind::LeftParen && goes_on_under(taken, owes, end));
            unread_within(tokens, taken, start, end, start, dot);
            unread_chain(tokens, taken, owes, floor, start, dot, *record);
            field_linked(tokens, floor, start, dot, *record, field, read.kind);
            assert(read == Expr { kind: read.kind, span: span_over(tokens, start, end) });
        },
        ExprKind::TupleItem { tuple, item: _ } => {
            unread_within(tokens, taken, start, end, start, end - 2);
            unread_chain(tokens, taken, owes, floor, start, end - 2, *tuple);
            let name = choose|name: QualifiedName| #[trigger] after_dot_reads(tokens, end - 1, name) && name.rest@.len() == 0;
            field_linked(tokens, floor, start, end - 2, *tuple, name, read.kind);
            assert(read == Expr { kind: read.kind, span: span_over(tokens, start, end) });
        },
        _ => {},
    }
}

/// So is a method call.
proof fn unread_method(tokens: Seq<Token>, taken: Map<usize, usize>, owes: bool, floor: Binding, start: int, end: int,
    read: Expr)
    requires
        expr_chain_under(tokens, taken, owes, floor, start, end, read),
        !primary_expr_under(tokens, taken, owes, start, end, read),
        read.kind is MethodCall,
        unread_stretch(tokens, taken, start, end),
        0 <= start,
        end <= usize::MAX,
    ensures
        expr_chain_reads(tokens, floor, start, end, read),
    decreases end - start, 3nat,
{
    match read.kind {
        ExprKind::MethodCall { receiver, operator, arguments } => {
            let dot = choose|dot: int| start < dot < end && #[trigger] link_at(tokens, dot, TokenKind::Dot)
                && expr_chain_under(tokens, taken, owes, floor, start, dot, *receiver)
                && after_dot_reads(tokens, dot + 1, operator)
                && kind_in(tokens, qualified_end(dot + 1, operator)) == TokenKind::LeftParen
                && goes_on_under(taken, owes, qualified_end(dot + 1, operator))
                && kind_in(tokens, end - 1) == TokenKind::RightParen && qualified_end(dot + 1, operator) < end - 1
                && (arguments@.len() == 0 && end == qualified_end(dot + 1, operator) + 2
                    || arguments@.len() > 0 && exprs_listed_under(tokens, taken, qualified_end(dot + 1, operator),
                        end - 1, arguments@, false));
            unread_within(tokens, taken, start, end, start, dot);
            unread_chain(tokens, taken, owes, floor, start, dot, *receiver);
            if arguments@.len() > 0 {
                unread_within(tokens, taken, start, end, qualified_end(dot + 1, operator), end - 1);
                unread_listed(tokens, taken, qualified_end(dot + 1, operator), end - 1, arguments@, false);
            }
            method_linked(tokens, floor, start, dot, end, *receiver, operator, read.kind);
            assert(read == Expr { kind: read.kind, span: span_over(tokens, start, end) });
        },
        _ => {},
    }
}

/// So is an index.
proof fn unread_index(tokens: Seq<Token>, taken: Map<usize, usize>, owes: bool, floor: Binding, start: int, end: int,
    read: Expr)
    requires
        expr_chain_under(tokens, taken, owes, floor, start, end, read),
        !primary_expr_under(tokens, taken, owes, start, end, read),
        read.kind is Index,
        unread_stretch(tokens, taken, start, end),
        0 <= start,
        end <= usize::MAX,
    ensures
        expr_chain_reads(tokens, floor, start, end, read),
    decreases end - start, 3nat,
{
    match read.kind {
        ExprKind::Index { list, index } => {
            let open = choose|open: int| start < open && open + 1 < end - 1
                && #[trigger] indexes_at(tokens, open) && goes_on_under(taken, owes, open)
                && expr_chain_under(tokens, taken, owes, floor, start, open, *list)
                && kind_in(tokens, end - 1) == TokenKind::RightBracket
                && expr_reads_under(tokens, taken, false, Binding::Any, open + 1, end - 1, *index);
            unread_within(tokens, taken, start, end, start, open);
            unread_within(tokens, taken, start, end, open + 1, end - 1);
            unread_chain(tokens, taken, owes, floor, start, open, *list);
            unread_expr(tokens, taken, false, Binding::Any, open + 1, end - 1, *index);
            index_linked(tokens, floor, start, open, end, *list, *index, read.kind);
            assert(read == Expr { kind: read.kind, span: span_over(tokens, start, end) });
        },
        _ => {},
    }
}

/// So is a reading before any link.
proof fn unread_primary_kind(tokens: Seq<Token>, taken: Map<usize, usize>, owes: bool, start: int, end: int,
    kind: ExprKind)
    requires
        primary_kind_under(tokens, taken, owes, start, end, kind),
        unread_stretch(tokens, taken, start, end),
        0 <= start,
        end <= usize::MAX,
    ensures
        primary_expr_kind_reads(tokens, start, end, kind),
    decreases end - start, 2nat,
{
    let first = kind_in(tokens, start);
    unread_at(tokens, taken, start, end, start);
    if start + 1 <= end {
        unread_at(tokens, taken, start, end, start + 1);
    }
    assert(block_word_under(tokens, taken, owes, start) == block_word_at(tokens, start));
    if first == TokenKind::Match {
        assert(match_call_first(tokens, owes, start) == match_calls_at(tokens, start));
    }
    if first == TokenKind::Minus && (kind matches ExprKind::Negate(operand)
        && expr_reads_under(tokens, taken, owes, Binding::Negation, start + 1, end, *operand)) {
        match kind {
            ExprKind::Negate(operand) => {
                unread_within(tokens, taken, start, end, start + 1, end);
                unread_expr(tokens, taken, owes, Binding::Negation, start + 1, end, *operand);
            },
            _ => {},
        }
    } else if first == TokenKind::LeftParen && parenthesized_under(tokens, taken, start, end, kind)
        && opens_no_lambda(tokens, start) {
        unread_parenthesized(tokens, taken, start, end, kind);
    } else if first == TokenKind::LeftParen && lambda_in_parens_under(tokens, taken, owes, start, end, kind) {
        unread_lambda(tokens, taken, owes, start, end, kind);
    } else if first == TokenKind::LeftBracket && list_under(tokens, taken, start, end, kind) {
        match kind {
            ExprKind::List(items) => {
                unread_within(tokens, taken, start, end, start, end - 1);
                unread_in(tokens, taken, start, end - 1, items@);
            },
            _ => {},
        }
    } else if (name_kind(first) || reserved_kind(first)) && !block_word_under(tokens, taken, owes, start)
        && !(first == TokenKind::Match && reads_match_under(tokens, taken, owes, start))
        && named_under(tokens, taken, owes, start, end, kind, may_call_under(tokens, taken, owes, start)) {
        unread_named(tokens, taken, owes, start, end, kind);
    } else if first == TokenKind::Match && reads_match_under(tokens, taken, owes, start)
        && match_under(tokens, taken, start, end, kind) {
        unread_match(tokens, taken, start, end, kind);
    } else if block_word_under(tokens, taken, owes, start) && block_under(tokens, taken, start, end, kind) {
        unread_within(tokens, taken, start, end, start + 1, end);
        unread_block(tokens, taken, kind_in(tokens, start), start + 1, end, kind);
    } else if first == TokenKind::If && if_under(tokens, taken, owes, start, end, kind) {
        unread_if(tokens, taken, owes, start, end, kind);
    } else if first == TokenKind::LeftBrace && braced_under(tokens, taken, start, end, kind) {
        unread_braced(tokens, taken, start, end, kind);
    } else if first == TokenKind::Hole && hole_lambda_under(tokens, taken, owes, start, end, kind) {
        match kind {
            ExprKind::Lambda { parameters: _, body } => {
                unread_within(tokens, taken, start, end, start + 2, end);
                unread_expr(tokens, taken, owes, Binding::Any, start + 2, end, *body);
            },
            _ => {},
        }
    } else if definition_word(first) && let_under(tokens, taken, owes, start, end, kind) {
        unread_let(tokens, taken, owes, start, end, kind);
    }
}

/// So is what a `(` opens where no lambda does.
proof fn unread_parenthesized(tokens: Seq<Token>, taken: Map<usize, usize>, start: int, end: int, kind: ExprKind)
    requires
        parenthesized_under(tokens, taken, start, end, kind),
        unread_stretch(tokens, taken, start, end),
        0 <= start,
        end <= usize::MAX,
    ensures
        parenthesized_expr_reads(tokens, start, end, kind),
    decreases end - start, 1nat,
{
    if kind matches ExprKind::Tuple(items) && items@.len() >= 2
        && exprs_listed_under(tokens, taken, start, end - 1, items@, true) {
        match kind {
            ExprKind::Tuple(items) => {
                unread_within(tokens, taken, start, end, start, end - 1);
                unread_listed(tokens, taken, start, end - 1, items@, true);
            },
            _ => {},
        }
    } else if !(kind is Unit && end == start + 2) {
        unread_within(tokens, taken, start, end, start + 1, end - 1);
        unread_expr(tokens, taken, false, Binding::Any, start + 1, end - 1,
            Expr { kind, span: span_over(tokens, start + 1, end - 1) });
    }
    if kind_in(tokens, end) == TokenKind::FatArrow {
        assert(paren_before_arrow(tokens, start, end, kind));
    }
}

/// So is a lambda in parentheses.
proof fn unread_lambda(tokens: Seq<Token>, taken: Map<usize, usize>, owes: bool, start: int, end: int, kind: ExprKind)
    requires
        lambda_in_parens_under(tokens, taken, owes, start, end, kind),
        unread_stretch(tokens, taken, start, end),
        0 <= start,
        end <= usize::MAX,
    ensures
        lambda_in_parens_reads(tokens, start, end, kind),
    decreases end - start, 1nat,
{
    match kind {
        ExprKind::Lambda { parameters, body } => {
            let close = choose|close: int| start < close
                && kind_in(tokens, close) == TokenKind::RightParen
                && #[trigger] comma_list(binder_items(), tokens, start + 1, close, parameters@)
                && kind_in(tokens, close + 1) == TokenKind::FatArrow && close + 2 < end
                && expr_reads_under(tokens, taken, owes, Binding::Any, close + 2, end, *body);
            unread_within(tokens, taken, start, end, close + 2, end);
            unread_expr(tokens, taken, owes, Binding::Any, close + 2, end, *body);
            lambda_read(tokens, start, close, end, kind);
        },
        ExprKind::TupleLambda { parameters, body } => {
            let close = choose|close: int| start + 1 < close
                && kind_in(tokens, close) == TokenKind::RightParen
                && #[trigger] comma_list(binder_items(), tokens, start + 2, close, parameters@)
                && kind_in(tokens, close + 1) == TokenKind::RightParen && kind_in(tokens, close + 2) == TokenKind::FatArrow
                && close + 3 < end && expr_reads_under(tokens, taken, owes, Binding::Any, close + 3, end, *body);
            unread_within(tokens, taken, start, end, close + 3, end);
            unread_expr(tokens, taken, owes, Binding::Any, close + 3, end, *body);
            tuple_lambda_read(tokens, start, close, end, kind);
        },
        _ => {},
    }
}

/// So is what starts with a name, where the name may be called if it is a `match`, as a match reads where it calls.
proof fn unread_named(tokens: Seq<Token>, taken: Map<usize, usize>, owes: bool, start: int, end: int, kind: ExprKind)
    requires
        named_under(tokens, taken, owes, start, end, kind, may_call_under(tokens, taken, owes, start)),
        !(kind_in(tokens, start) == TokenKind::Match && reads_match_under(tokens, taken, owes, start)),
        unread_stretch(tokens, taken, start, end),
        0 <= start < end,
        end <= usize::MAX,
    ensures
        named_expr_reads(tokens, start, end, kind),
        kind_in(tokens, start) == TokenKind::Match ==> match_calls_at(tokens, start),
    decreases end - start, 1nat,
{
    unread_at(tokens, taken, start, end, start);
    unread_at(tokens, taken, start, end, end);
    if kind_in(tokens, start) == TokenKind::Match {
        assert(match_call_first(tokens, owes, start) == match_calls_at(tokens, start));
    }
    match kind {
        ExprKind::Call { operator, arguments } => {
            unread_within(tokens, taken, start, end, qualified_end(start, operator), end - 1);
            unread_in(tokens, taken, qualified_end(start, operator), end - 1, arguments@);
        },
        ExprKind::Lambda { parameters, body } => {
            match parameters@[0] {
                Binder::Named(name) => {
                    unread_within(tokens, taken, start, end, qualified_end(start, name) + 1, end);
                    unread_expr(tokens, taken, owes, Binding::Any, qualified_end(start, name) + 1, end, *body);
                },
                _ => {},
            }
        },
        ExprKind::Assign { variable, value } => {
            unread_within(tokens, taken, start, end, qualified_end(start, variable) + 2, end);
            unread_expr(tokens, taken, owes, Binding::Comparison, qualified_end(start, variable) + 2, end, *value);
        },
        _ => {},
    }
}

/// So are expressions between brackets.
proof fn unread_in(tokens: Seq<Token>, taken: Map<usize, usize>, open: int, close: int, items: Seq<Expr>)
    requires
        expressions_in_under(tokens, taken, open, close, items),
        unread_stretch(tokens, taken, open, close),
        0 <= open,
        close <= usize::MAX,
    ensures
        expressions_in(tokens, open, close, items),
    decreases close - open, 8nat,
{
    if items.len() > 0 {
        unread_listed(tokens, taken, open, close, items, true);
    }
}

/// So are expressions with commas between them between brackets.
proof fn unread_listed(tokens: Seq<Token>, taken: Map<usize, usize>, open: int, close: int, items: Seq<Expr>,
    trailing: bool)
    requires
        exprs_listed_under(tokens, taken, open, close, items, trailing),
        unread_stretch(tokens, taken, open, close),
        0 <= open,
        close <= usize::MAX,
    ensures
        exprs_listed(tokens, open, close, items, trailing),
    decreases close - open, 7nat,
{
    if open < close && exprs_between_under(tokens, taken, open + 1, close, items) {
        unread_within(tokens, taken, open, close, open + 1, close);
        unread_between(tokens, taken, open + 1, close, items);
    } else {
        unread_within(tokens, taken, open, close, open + 1, close - 1);
        unread_between(tokens, taken, open + 1, close - 1, items);
    }
}

/// So are expressions with commas between them.
proof fn unread_between(tokens: Seq<Token>, taken: Map<usize, usize>, start: int, end: int, items: Seq<Expr>)
    requires
        exprs_between_under(tokens, taken, start, end, items),
        unread_stretch(tokens, taken, start, end),
        0 <= start,
        end <= usize::MAX,
    ensures
        exprs_between(tokens, start, end, items),
    decreases end - start, 6nat,
{
    if items.len() == 1 {
        unread_expr(tokens, taken, false, Binding::Any, start, end, items[0]);
    } else {
        let comma = choose|comma: int| start < comma < end && #[trigger] element_comma_at(tokens, comma)
            && exprs_between_under(tokens, taken, start, comma, items.drop_last())
            && expr_reads_under(tokens, taken, false, Binding::Any, comma + 1, end, items.last());
        unread_within(tokens, taken, start, end, start, comma);
        unread_within(tokens, taken, start, end, comma + 1, end);
        unread_between(tokens, taken, start, comma, items.drop_last());
        unread_expr(tokens, taken, false, Binding::Any, comma + 1, end, items.last());
        assert(kind_in(tokens, comma) == TokenKind::Comma);
    }
}

/// So is a block's body after its `{`.
proof fn unread_block(tokens: Seq<Token>, taken: Map<usize, usize>, word: TokenKind, open: int, end: int, kind: ExprKind)
    requires
        block_after_brace_under(tokens, taken, word, open, end, kind),
        unread_stretch(tokens, taken, open, end),
        0 <= open,
        end <= usize::MAX,
    ensures
        block_after_brace(tokens, word, open, end, kind),
    decreases end - open, 0nat,
{
    unread_within(tokens, taken, open, end, open, end - 1);
    match kind {
        ExprKind::AndBlock(items) => unread_listed(tokens, taken, open, end - 1, items@, true),
        ExprKind::OrBlock(items) => unread_listed(tokens, taken, open, end - 1, items@, true),
        ExprKind::All(items) => unread_listed(tokens, taken, open, end - 1, items@, true),
        ExprKind::Any(items) => unread_listed(tokens, taken, open, end - 1, items@, true),
        _ => {},
    }
}

/// So is a branch `if (a) b else`.
proof fn unread_branch(tokens: Seq<Token>, taken: Map<usize, usize>, start: int, end: int, branch: IfBranch)
    requires
        if_branch_under(tokens, taken, start, end, branch),
        unread_stretch(tokens, taken, start, end),
        0 <= start,
        end <= usize::MAX,
    ensures
        if_branch_reads(tokens, start, end, branch),
    decreases end - start, 0nat,
{
    let close = choose|close: int| start + 2 < close < end - 1 && #[trigger] condition_closes_at(tokens, close)
        && expr_reads_under(tokens, taken, false, Binding::Any, start + 2, close, branch.condition)
        && expr_reads_under(tokens, taken, false, Binding::Any, close + 1, end - 1, branch.then);
    unread_within(tokens, taken, start, end, start + 2, close);
    unread_within(tokens, taken, start, end, close + 1, end - 1);
    unread_expr(tokens, taken, false, Binding::Any, start + 2, close, branch.condition);
    unread_expr(tokens, taken, false, Binding::Any, close + 1, end - 1, branch.then);
    assert(condition_closes_at(tokens, close));
}

/// So are branches one after another.
proof fn unread_branches(tokens: Seq<Token>, taken: Map<usize, usize>, start: int, end: int, branches: Seq<IfBranch>)
    requires
        if_branches_under(tokens, taken, start, end, branches),
        unread_stretch(tokens, taken, start, end),
        0 <= start,
        end <= usize::MAX,
    ensures
        if_branches_between(tokens, start, end, branches),
    decreases end - start, 1nat,
{
    if branches.len() == 1 {
        unread_branch(tokens, taken, start, end, branches[0]);
    } else {
        let next = choose|next: int| start < next < end && #[trigger] branch_at(tokens, next)
            && if_branches_under(tokens, taken, start, next, branches.drop_last())
            && if_branch_under(tokens, taken, next, end, branches.last());
        unread_within(tokens, taken, start, end, start, next);
        unread_within(tokens, taken, start, end, next, end);
        unread_branches(tokens, taken, start, next, branches.drop_last());
        unread_branch(tokens, taken, next, end, branches.last());
        assert(branch_at(tokens, next));
    }
}

/// So is `if`.
proof fn unread_if(tokens: Seq<Token>, taken: Map<usize, usize>, owes: bool, start: int, end: int, kind: ExprKind)
    requires
        if_under(tokens, taken, owes, start, end, kind),
        unread_stretch(tokens, taken, start, end),
        0 <= start,
        end <= usize::MAX,
    ensures
        if_reads(tokens, start, end, kind),
    decreases end - start, 1nat,
{
    match kind {
        ExprKind::If { branches, otherwise } => {
            let after = choose|after: int| start < after < end && #[trigger] branches_end_at(tokens, after)
                && if_branches_under(tokens, taken, start, after, branches@)
                && expr_reads_under(tokens, taken, owes, Binding::Any, after, end, *otherwise);
            unread_within(tokens, taken, start, end, start, after);
            unread_within(tokens, taken, start, end, after, end);
            unread_branches(tokens, taken, start, after, branches@);
            unread_expr(tokens, taken, owes, Binding::Any, after, end, *otherwise);
            assert(branches_end_at(tokens, after));
        },
        _ => {},
    }
}

/// So is a record's item.
proof fn unread_record_item(tokens: Seq<Token>, taken: Map<usize, usize>, start: int, end: int, label: Option<Name>,
    value: Expr)
    requires
        record_item_under(tokens, taken, start, end, label, value),
        unread_stretch(tokens, taken, start, end),
        0 <= start,
        end <= usize::MAX,
    ensures
        record_item_reads(tokens, start, end, label, value),
    decreases end - start, 0nat,
{
    match label {
        None => {
            unread_within(tokens, taken, start, end, start + 1, end);
            unread_expr(tokens, taken, false, Binding::Any, start + 1, end, value);
        },
        Some(_) => {
            unread_within(tokens, taken, start, end, name_pairs_end(tokens, start + 1) + 1, end);
            unread_expr(tokens, taken, false, Binding::Any, name_pairs_end(tokens, start + 1) + 1, end, value);
        },
    }
}

/// So are a record's items with commas between them.
proof fn unread_record_items(tokens: Seq<Token>, taken: Map<usize, usize>, start: int, end: int,
    labels: Seq<Option<Name>>, values: Seq<Expr>)
    requires
        record_items_between_under(tokens, taken, start, end, labels, values),
        unread_stretch(tokens, taken, start, end),
        0 <= start,
        end <= usize::MAX,
    ensures
        record_items_between(tokens, start, end, labels, values),
    decreases end - start, 1nat,
{
    if labels.len() == 1 {
        unread_record_item(tokens, taken, start, end, labels[0], values[0]);
    } else {
        let comma = choose|comma: int| start < comma < end && #[trigger] element_comma_at(tokens, comma)
            && record_items_between_under(tokens, taken, start, comma, labels.drop_last(), values.drop_last())
            && record_item_under(tokens, taken, comma + 1, end, labels.last(), values.last());
        unread_within(tokens, taken, start, end, start, comma);
        unread_within(tokens, taken, start, end, comma + 1, end);
        unread_record_items(tokens, taken, start, comma, labels.drop_last(), values.drop_last());
        unread_record_item(tokens, taken, comma + 1, end, labels.last(), values.last());
        assert(element_comma_at(tokens, comma));
    }
}

/// So is what a `{` opens.
proof fn unread_braced(tokens: Seq<Token>, taken: Map<usize, usize>, start: int, end: int, kind: ExprKind)
    requires
        braced_under(tokens, taken, start, end, kind),
        unread_stretch(tokens, taken, start, end),
        0 <= start,
        end <= usize::MAX,
    ensures
        braced_reads(tokens, start, end, kind),
    decreases end - start, 1nat,
{
    if record_opens(tokens, start) && record_under(tokens, taken, start, end, kind) {
        match kind {
            ExprKind::Record { spread, fields } => {
                let (labels, values) = choose|labels: Seq<Option<Name>>, values: Seq<Expr>|
                    #[trigger] record_built(labels, values, spread, fields@)
                    && record_items_listed_under(tokens, taken, start, end - 1, labels, values);
                if start < end - 1 && record_items_between_under(tokens, taken, start + 1, end - 1, labels, values) {
                    unread_within(tokens, taken, start, end, start + 1, end - 1);
                    unread_record_items(tokens, taken, start + 1, end - 1, labels, values);
                } else {
                    unread_within(tokens, taken, start, end, start + 1, end - 2);
                    unread_record_items(tokens, taken, start + 1, end - 2, labels, values);
                }
                assert(record_items_listed(tokens, start, end - 1, labels, values));
                record_read(tokens, start, end, labels, values, kind);
            },
            _ => {},
        }
    } else {
        unread_within(tokens, taken, start, end, start + 1, end - 1);
        unread_expr(tokens, taken, false, Binding::Any, start + 1, end - 1,
            Expr { kind, span: span_over(tokens, start + 1, end - 1) });
    }
}

/// So is an arm.
proof fn unread_arm(tokens: Seq<Token>, taken: Map<usize, usize>, start: int, end: int, arm: MatchArm)
    requires
        arm_under(tokens, taken, start, end, arm),
        unread_stretch(tokens, taken, start, end),
        0 <= start,
        end <= usize::MAX,
    ensures
        arm_reads(tokens, start, end, arm),
    decreases end - start, 0nat,
{
    unread_within(tokens, taken, start, end, arm_pattern_end(tokens, start, arm.pattern) + 1, end);
    unread_expr(tokens, taken, false, Binding::Any, arm_pattern_end(tokens, start, arm.pattern) + 1, end, arm.body);
}

/// So are arms with `|` between them.
proof fn unread_arms(tokens: Seq<Token>, taken: Map<usize, usize>, start: int, end: int, arms: Seq<MatchArm>)
    requires
        arms_under(tokens, taken, start, end, arms),
        unread_stretch(tokens, taken, start, end),
        0 <= start,
        end <= usize::MAX,
    ensures
        arms_between(tokens, start, end, arms),
    decreases end - start, 1nat,
{
    if arms.len() == 1 {
        unread_arm(tokens, taken, start, end, arms[0]);
    } else {
        let pipe = choose|pipe: int| start < pipe < end && #[trigger] arm_pipe_at(tokens, pipe)
            && arms_under(tokens, taken, start, pipe, arms.drop_last())
            && arm_under(tokens, taken, pipe + 1, end, arms.last());
        unread_within(tokens, taken, start, end, start, pipe);
        unread_within(tokens, taken, start, end, pipe + 1, end);
        unread_arms(tokens, taken, start, pipe, arms.drop_last());
        unread_arm(tokens, taken, pipe + 1, end, arms.last());
        assert(arm_pipe_at(tokens, pipe));
    }
}

/// So is a match.
proof fn unread_match(tokens: Seq<Token>, taken: Map<usize, usize>, start: int, end: int, kind: ExprKind)
    requires
        match_under(tokens, taken, start, end, kind),
        unread_stretch(tokens, taken, start, end),
        0 <= start,
        end <= usize::MAX,
    ensures
        match_reads(tokens, start, end, kind),
    decreases end - start, 1nat,
{
    match kind {
        ExprKind::Match { scrutinee, arms } => {
            let brace = choose|brace: int| start + 1 < brace && brace + 1 < end - 1
                && #[trigger] scrutinee_ends_at(tokens, brace)
                && expr_reads_under(tokens, taken, false, Binding::Any, start + 1, brace, *scrutinee)
                && kind_in(tokens, end - 1) == TokenKind::RightBrace
                && arms_under(tokens, taken, arms_from(tokens, brace), end - 1, arms@);
            unread_within(tokens, taken, start, end, start + 1, brace);
            unread_within(tokens, taken, start, end, arms_from(tokens, brace), end - 1);
            unread_expr(tokens, taken, false, Binding::Any, start + 1, brace, *scrutinee);
            unread_arms(tokens, taken, arms_from(tokens, brace), end - 1, arms@);
            match_read(tokens, start, brace, end, kind);
        },
        _ => {},
    }
}

/// So is a definition's value and the `;` after it.
proof fn unread_value(tokens: Seq<Token>, taken: Map<usize, usize>, start: int, end: int, value: Expr)
    requires
        value_then_end_under(tokens, taken, start, end, value),
        unread_stretch(tokens, taken, start, end),
        0 <= start,
        end <= usize::MAX,
    ensures
        value_then_end(tokens, start, end, value),
    decreases end - start, 6nat,
{
    let value_ends = choose|value_ends: int| #[trigger] then_semicolon(tokens, value_ends, end) && start <= value_ends
        && expr_reads_under(tokens, taken, true, Binding::Any, start, value_ends, value);
    unread_within(tokens, taken, start, end, start, value_ends);
    unread_expr(tokens, taken, true, Binding::Any, start, value_ends, value);
    assert(then_semicolon(tokens, value_ends, end));
}

/// So is a signature where a body is owed.
proof fn unread_signature(tokens: Seq<Token>, taken: Map<usize, usize>, start: int, end: int, signature: Signature)
    requires
        signature_under(tokens, taken, start, end, signature),
        nothing_taken(taken, start, end),
        0 <= start,
        end <= usize::MAX,
    ensures
        signature_reads(tokens, start, end, signature, true),
{
    if kind_in(tokens, start) == TokenKind::LeftParen && parameter_shape_at(tokens, start) == ParameterShape::Annotated {
        match signature {
            Signature::Annotated { parameters, result } => {
                let close = choose|close: int| start < close && #[trigger] kind_in(tokens, close) == TokenKind::RightParen
                    && listed_up_to(annotated_parameter_items(), tokens, start + 1, close, parameters@, true)
                    && kind_in(tokens, close + 1) == TokenKind::Colon
                    && owed_type_read_under(tokens, taken, TypeBinding::Any, close + 2, end, result);
                nothing_taken_within(taken, start, end, close + 2, end);
                under_owed_type_read(tokens, taken, TypeBinding::Any, close + 2, end, result);
                annotated_signature_read(tokens, start, close, end, signature, true);
            },
            _ => {},
        }
    } else {
        match signature {
            Signature::Plain { parameters, annotation } => {
                let after = choose|after: int| #[trigger] plain_parameters_under(tokens, taken, start, after, parameters@)
                    && annotation_under(tokens, taken, after, end, annotation);
                assert(!taken.dom().contains(start as usize));
                assert(plain_parameters_read(tokens, start, after, parameters@));
                match annotation {
                    Some(read) => {
                        if kind_in(tokens, after) == TokenKind::Colon {
                            owed_under_takes_a_token(tokens, taken, TypeBinding::Any, after + 1, end, read);
                            nothing_taken_within(taken, start, end, after + 1, end);
                            under_owed_type_read(tokens, taken, TypeBinding::Any, after + 1, end, read);
                        }
                    },
                    None => {},
                }
                assert(annotation_read(tokens, after, end, annotation, true));
                plain_signature_read(tokens, start, after, end, signature, true);
            },
            _ => {},
        }
    }
}

/// So is a definition before a body.
proof fn unread_definition(tokens: Seq<Token>, taken: Map<usize, usize>, start: int, end: int, definition: Definition)
    requires
        definition_under(tokens, taken, start, end, definition),
        unread_stretch(tokens, taken, start, end),
        0 <= start,
        end <= usize::MAX,
    ensures
        definition_reads(tokens, start, end, definition, true),
    decreases end - start, 0nat,
{
    match definition {
        Definition::Destructuring(apart) => {
            let equal = choose|equal: int| #[trigger] pattern_reads(tokens, qualifier_end(tokens, start), equal, apart.pattern)
                && qualifier_end(tokens, start) < equal && equal < end && kind_in(tokens, equal) == TokenKind::Equal
                && value_then_end_under(tokens, taken, equal + 1, end, apart.value);
            unread_within(tokens, taken, start, end, equal + 1, end);
            unread_value(tokens, taken, equal + 1, end, apart.value);
            destructuring_read(tokens, start, equal, end, definition, true);
        },
        Definition::Operator(operator) => {
            let signs = qualified_end(qualifier_end(tokens, start), operator.name);
            let signed = choose|signed: int| #[trigger] signature_under(tokens, taken, signs, signed, operator.signature)
                && signs <= signed
                && match operator.body {
                    Some(value) => kind_in(tokens, signed) == TokenKind::Equal && signed < end
                        && value_then_end_under(tokens, taken, signed + 1, end, value),
                    None => kind_in(tokens, signed) != TokenKind::Equal && then_semicolon(tokens, signed, end),
                };
            assert(signs >= start) by {
                if !operator_word(kind_in(tokens, qualifier_end(tokens, start))) {
                    qualified_name_well_bracketed(tokens, qualifier_end(tokens, start), operator.name);
                }
            }
            unread_within(tokens, taken, start, end, signs, signed);
            unread_signature(tokens, taken, signs, signed, operator.signature);
            match operator.body {
                Some(value) => {
                    unread_within(tokens, taken, start, end, signed + 1, end);
                    unread_value(tokens, taken, signed + 1, end, value);
                },
                None => {},
            }
            operator_read(tokens, start, signed, end, definition, true);
        },
    }
}

/// So are definitions one after another.
proof fn unread_definitions(tokens: Seq<Token>, taken: Map<usize, usize>, start: int, end: int,
    definitions: Seq<Definition>)
    requires
        definitions_under(tokens, taken, start, end, definitions),
        unread_stretch(tokens, taken, start, end),
        0 <= start,
        end <= usize::MAX,
    ensures
        definitions_listed(tokens, start, end, definitions),
    decreases end - start, 1nat,
{
    if definitions.len() > 0 {
        let at = choose|at: int| start <= at < end && definition_word(#[trigger] kind_in(tokens, at))
            && definitions_under(tokens, taken, start, at, definitions.drop_last())
            && definition_under(tokens, taken, at, end, definitions.last());
        unread_within(tokens, taken, start, end, start, at);
        unread_within(tokens, taken, start, end, at, end);
        unread_definitions(tokens, taken, start, at, definitions.drop_last());
        unread_definition(tokens, taken, at, end, definitions.last());
        assert(definition_word(kind_in(tokens, at)));
    }
}

/// So is a let.
proof fn unread_let(tokens: Seq<Token>, taken: Map<usize, usize>, owes: bool, start: int, end: int, kind: ExprKind)
    requires
        let_under(tokens, taken, owes, start, end, kind),
        unread_stretch(tokens, taken, start, end),
        0 <= start,
        end <= usize::MAX,
    ensures
        let_reads(tokens, start, end, kind),
    decreases end - start, 1nat,
{
    match kind {
        ExprKind::Let { definitions, body } => {
            let mid = choose|mid: int| start < mid < end && !definition_word(#[trigger] kind_in(tokens, mid))
                && definitions_under(tokens, taken, start, mid, definitions@)
                && expr_reads_under(tokens, taken, owes, Binding::Any, mid, end, *body);
            unread_within(tokens, taken, start, end, start, mid);
            unread_within(tokens, taken, start, end, mid, end);
            unread_definitions(tokens, taken, start, mid, definitions@);
            unread_expr(tokens, taken, owes, Binding::Any, mid, end, *body);
            assert(!definition_word(kind_in(tokens, mid)));
        },
        _ => {},
    }
}

@*/

/*@

// ---- what primary reads, form by form ----
//
// `primary` reads each form by a call of its own and ends with that call, so its claims must follow from what each call
// says. Each lemma below says, for one form, that what the call says of the tokens from where the form starts is a
// reading before any link, both at the first reading and under the readings taken. `primary` hides the two relations
// and calls the lemma of the form it reads, so its own query only matches these against its claims.

/// An integer, a boolean or a text.
proof fn primary_literal(tokens: Seq<Token>, taken: Map<usize, usize>, owes: bool, from: int)
    requires
        0 <= from,
    ensures
        forall|end: int, kind: ExprKind| end == from + 1 && (kind_in(tokens, from) == TokenKind::Integer && kind is Integer
            || kind_in(tokens, from) == TokenKind::Boolean && kind is Boolean
            || kind_in(tokens, from) == TokenKind::Text && kind is Text)
            ==> #[trigger] primary_expr_kind_reads(tokens, from, end, kind),
        forall|end: int, kind: ExprKind| end == from + 1 && (kind_in(tokens, from) == TokenKind::Integer && kind is Integer
            || kind_in(tokens, from) == TokenKind::Boolean && kind is Boolean
            || kind_in(tokens, from) == TokenKind::Text && kind is Text)
            ==> #[trigger] primary_kind_under(tokens, taken, owes, from, end, kind),
{
}

/// `-e`.
proof fn primary_negate(tokens: Seq<Token>, taken: Map<usize, usize>, owes: bool, from: int)
    requires
        0 <= from,
        kind_in(tokens, from) == TokenKind::Minus,
    ensures
        forall|end: int, kind: ExprKind| (kind matches ExprKind::Negate(operand)
            && expr_reads(tokens, Binding::Negation, from + 1, end, *operand))
            ==> #[trigger] primary_expr_kind_reads(tokens, from, end, kind),
        forall|end: int, kind: ExprKind| (kind matches ExprKind::Negate(operand)
            && expr_reads_under(tokens, taken, owes, Binding::Negation, from + 1, end, *operand))
            ==> #[trigger] primary_kind_under(tokens, taken, owes, from, end, kind),
{
    assert forall|end: int, kind: ExprKind| (kind matches ExprKind::Negate(operand)
        && expr_reads(tokens, Binding::Negation, from + 1, end, *operand))
        implies #[trigger] primary_expr_kind_reads(tokens, from, end, kind) by {
        match kind {
            ExprKind::Negate(operand) => expr_takes_a_token(tokens, Binding::Negation, from + 1, end, *operand),
            _ => {},
        }
    }
    assert forall|end: int, kind: ExprKind| (kind matches ExprKind::Negate(operand)
        && expr_reads_under(tokens, taken, owes, Binding::Negation, from + 1, end, *operand))
        implies #[trigger] primary_kind_under(tokens, taken, owes, from, end, kind) by {
        match kind {
            ExprKind::Negate(operand) => under_takes_a_token(tokens, taken, owes, Binding::Negation, from + 1, end,
                *operand),
            _ => {},
        }
    }
}

/// A block from its word.
proof fn primary_block(tokens: Seq<Token>, taken: Map<usize, usize>, owes: bool, from: int)
    requires
        0 <= from,
        kind_in(tokens, from + 1) == TokenKind::LeftBrace,
        block_word_at(tokens, from),
        block_word_under(tokens, taken, owes, from),
    ensures
        forall|end: int, kind: ExprKind| block_after_brace(tokens, kind_in(tokens, from), from + 1, end, kind)
            ==> #[trigger] primary_expr_kind_reads(tokens, from, end, kind),
        forall|end: int, kind: ExprKind| block_after_brace_under(tokens, taken, kind_in(tokens, from), from + 1, end, kind)
            ==> #[trigger] primary_kind_under(tokens, taken, owes, from, end, kind),
{
    assert forall|end: int, kind: ExprKind| block_after_brace(tokens, kind_in(tokens, from), from + 1, end, kind)
        implies #[trigger] primary_expr_kind_reads(tokens, from, end, kind) by {
        assert(block_reads(tokens, from, end, kind));
    }
    assert forall|end: int, kind: ExprKind| block_after_brace_under(tokens, taken, kind_in(tokens, from), from + 1, end, kind)
        implies #[trigger] primary_kind_under(tokens, taken, owes, from, end, kind) by {
        assert(block_under(tokens, taken, from, end, kind));
    }
}

/// `if`.
proof fn primary_if(tokens: Seq<Token>, taken: Map<usize, usize>, owes: bool, from: int)
    requires
        0 <= from,
        kind_in(tokens, from) == TokenKind::If,
    ensures
        forall|end: int, kind: ExprKind| if_reads(tokens, from, end, kind)
            ==> #[trigger] primary_expr_kind_reads(tokens, from, end, kind),
        forall|end: int, kind: ExprKind| if_under(tokens, taken, owes, from, end, kind)
            ==> #[trigger] primary_kind_under(tokens, taken, owes, from, end, kind),
{
}

/// A match.
proof fn primary_match(tokens: Seq<Token>, taken: Map<usize, usize>, owes: bool, from: int)
    requires
        0 <= from,
        kind_in(tokens, from) == TokenKind::Match,
    ensures
        forall|end: int, kind: ExprKind| match_reads(tokens, from, end, kind) && !match_calls_at(tokens, from)
            ==> #[trigger] primary_expr_kind_reads(tokens, from, end, kind),
        forall|end: int, kind: ExprKind| match_under(tokens, taken, from, end, kind)
            && reads_match_under(tokens, taken, owes, from)
            ==> #[trigger] primary_kind_under(tokens, taken, owes, from, end, kind),
{
}

/// What a `(` opens.
proof fn primary_paren(tokens: Seq<Token>, taken: Map<usize, usize>, owes: bool, from: int)
    requires
        0 <= from,
        kind_in(tokens, from) == TokenKind::LeftParen,
    ensures
        forall|end: int, kind: ExprKind| paren_kind_reads(tokens, from, end, kind)
            ==> #[trigger] primary_expr_kind_reads(tokens, from, end, kind),
        forall|end: int, kind: ExprKind| paren_kind_under(tokens, taken, owes, from, end, kind)
            ==> #[trigger] primary_kind_under(tokens, taken, owes, from, end, kind),
{
}

/// What a `{` opens.
proof fn primary_braced(tokens: Seq<Token>, taken: Map<usize, usize>, owes: bool, from: int)
    requires
        0 <= from,
        kind_in(tokens, from) == TokenKind::LeftBrace,
    ensures
        forall|end: int, kind: ExprKind| braced_reads(tokens, from, end, kind)
            ==> #[trigger] primary_expr_kind_reads(tokens, from, end, kind),
        forall|end: int, kind: ExprKind| braced_under(tokens, taken, from, end, kind)
            ==> #[trigger] primary_kind_under(tokens, taken, owes, from, end, kind),
{
}

/// A list.
proof fn primary_list(tokens: Seq<Token>, taken: Map<usize, usize>, owes: bool, from: int)
    requires
        0 <= from,
        kind_in(tokens, from) == TokenKind::LeftBracket,
    ensures
        forall|end: int, kind: ExprKind| list_expr_reads(tokens, from, end, kind)
            ==> #[trigger] primary_expr_kind_reads(tokens, from, end, kind),
        forall|end: int, kind: ExprKind| list_under(tokens, taken, from, end, kind)
            ==> #[trigger] primary_kind_under(tokens, taken, owes, from, end, kind),
{
}

/// `_ => e`.
proof fn primary_hole(tokens: Seq<Token>, taken: Map<usize, usize>, owes: bool, from: int)
    requires
        0 <= from < tokens.len(),
        kind_in(tokens, from) == TokenKind::Hole,
        kind_in(tokens, from + 1) == TokenKind::FatArrow,
    ensures
        forall|end: int, kind: ExprKind| (kind matches ExprKind::Lambda { parameters, body } && parameters@.len() == 1
            && parameters@[0] == Binder::Hole(span_of(tokens[from]))
            && expr_reads(tokens, Binding::Any, from + 2, end, *body))
            ==> #[trigger] primary_expr_kind_reads(tokens, from, end, kind),
        forall|end: int, kind: ExprKind| (kind matches ExprKind::Lambda { parameters, body } && parameters@.len() == 1
            && parameters@[0] == Binder::Hole(span_of(tokens[from]))
            && expr_reads_under(tokens, taken, owes, Binding::Any, from + 2, end, *body))
            ==> #[trigger] primary_kind_under(tokens, taken, owes, from, end, kind),
{
    assert forall|end: int, kind: ExprKind| (kind matches ExprKind::Lambda { parameters, body } && parameters@.len() == 1
        && parameters@[0] == Binder::Hole(span_of(tokens[from]))
        && expr_reads(tokens, Binding::Any, from + 2, end, *body))
        implies #[trigger] primary_expr_kind_reads(tokens, from, end, kind) by {
        match kind {
            ExprKind::Lambda { parameters: _, body } => expr_takes_a_token(tokens, Binding::Any, from + 2, end, *body),
            _ => {},
        }
        assert(hole_lambda_reads(tokens, from, end, kind));
    }
    assert forall|end: int, kind: ExprKind| (kind matches ExprKind::Lambda { parameters, body } && parameters@.len() == 1
        && parameters@[0] == Binder::Hole(span_of(tokens[from]))
        && expr_reads_under(tokens, taken, owes, Binding::Any, from + 2, end, *body))
        implies #[trigger] primary_kind_under(tokens, taken, owes, from, end, kind) by {
        match kind {
            ExprKind::Lambda { parameters: _, body } => under_takes_a_token(tokens, taken, owes, Binding::Any, from + 2,
                end, *body),
            _ => {},
        }
        assert(hole_lambda_under(tokens, taken, owes, from, end, kind));
    }
}

/// Definitions and the body they owe.
proof fn primary_let(tokens: Seq<Token>, taken: Map<usize, usize>, owes: bool, from: int)
    requires
        0 <= from,
        definition_word(kind_in(tokens, from)),
    ensures
        forall|end: int, kind: ExprKind| let_reads(tokens, from, end, kind)
            ==> #[trigger] primary_expr_kind_reads(tokens, from, end, kind),
        forall|end: int, kind: ExprKind| let_under(tokens, taken, owes, from, end, kind)
            ==> #[trigger] primary_kind_under(tokens, taken, owes, from, end, kind),
{
}

/// What starts with a name.
proof fn primary_name(tokens: Seq<Token>, taken: Map<usize, usize>, owes: bool, from: int)
    requires
        0 <= from,
        name_kind(kind_in(tokens, from)) || reserved_kind(kind_in(tokens, from)),
    ensures
        forall|end: int, kind: ExprKind| named_expr_reads(tokens, from, end, kind) && !block_word_at(tokens, from)
            && (kind_in(tokens, from) == TokenKind::Match ==> match_calls_at(tokens, from))
            ==> #[trigger] primary_expr_kind_reads(tokens, from, end, kind),
        forall|end: int, kind: ExprKind| named_under(tokens, taken, owes, from, end, kind,
            may_call_under(tokens, taken, owes, from)) && !block_word_under(tokens, taken, owes, from)
            && !(kind_in(tokens, from) == TokenKind::Match && reads_match_under(tokens, taken, owes, from))
            ==> #[trigger] primary_kind_under(tokens, taken, owes, from, end, kind),
{
    assert forall|end: int, kind: ExprKind| named_expr_reads(tokens, from, end, kind) && !block_word_at(tokens, from)
        && (kind_in(tokens, from) == TokenKind::Match ==> match_calls_at(tokens, from))
        implies #[trigger] primary_expr_kind_reads(tokens, from, end, kind) by {
        named_takes_a_token(tokens, from, end, kind);
    }
    assert forall|end: int, kind: ExprKind| named_under(tokens, taken, owes, from, end, kind,
        may_call_under(tokens, taken, owes, from)) && !block_word_under(tokens, taken, owes, from)
        && !(kind_in(tokens, from) == TokenKind::Match && reads_match_under(tokens, taken, owes, from))
        implies #[trigger] primary_kind_under(tokens, taken, owes, from, end, kind) by {
        named_under_takes_a_token(tokens, taken, owes, from, end, kind, may_call_under(tokens, taken, owes, from));
    }
}

/// What starts with a name ends after it starts.
proof fn named_takes_a_token(tokens: Seq<Token>, from: int, end: int, kind: ExprKind)
    requires
        named_expr_reads(tokens, from, end, kind),
    ensures
        from < end,
{
    match kind {
        ExprKind::Name(name) => qualified_after(from, name),
        ExprKind::Call { operator, arguments: _ } => qualified_after(from, operator),
        ExprKind::Lambda { parameters, body: _ } => match parameters@[0] {
            Binder::Named(name) => qualified_after(from, name),
            _ => {},
        },
        ExprKind::Assign { variable, value: _ } => qualified_after(from, variable),
        _ => {},
    }
}

/// So under the readings taken.
proof fn named_under_takes_a_token(tokens: Seq<Token>, taken: Map<usize, usize>, owes: bool, from: int, end: int,
    kind: ExprKind, may_call: bool)
    requires
        named_under(tokens, taken, owes, from, end, kind, may_call),
    ensures
        from < end,
{
    match kind {
        ExprKind::Name(name) => qualified_after(from, name),
        ExprKind::Call { operator, arguments: _ } => qualified_after(from, operator),
        ExprKind::Lambda { parameters, body: _ } => match parameters@[0] {
            Binder::Named(name) => qualified_after(from, name),
            _ => {},
        },
        ExprKind::Assign { variable, value: _ } => qualified_after(from, variable),
        _ => {},
    }
}

/// A qualified name ends after it starts.
proof fn qualified_after(at: int, name: QualifiedName)
    ensures
        at < qualified_end(at, name),
{
}

@*/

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
