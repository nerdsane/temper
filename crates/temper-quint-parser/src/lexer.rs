//! From text to tokens, by the same rules as the pinned Quint's lexer.
//!
//! Longest match wins, and the rule named first wins a tie. Doc comments stay as tokens, so one in a
//! place the grammar has none for is refused. A `//` or `/*` comment that never ends is no comment, as
//! in Quint: its `/` reads as an operator, and the grammar refuses what follows. Reading stays in
//! proportion to the file however many such openers it holds: see `Ends`.

use alloc::vec::Vec;

use crate::error::{ParseError, ParseErrorKind};
/*@ use crate::syntax::location_at; @*/
/*@ use vstd::string::*; @*/

/*@ verus! { @*/

#[derive(Clone, Copy, Debug, PartialEq, Eq /*@ , Structural @*/)]
pub enum TokenKind {
    Module,
    Const,
    Var,
    Assume,
    Val,
    Pure,
    Type,
    Def,
    Action,
    Run,
    Temporal,
    Nondet,
    IntType,
    StrType,
    BoolType,
    All,
    Any,
    If,
    Else,
    And,
    Or,
    Iff,
    Implies,
    LeadsTo,
    Match,
    SetWord,
    ListWord,
    Import,
    Export,
    From,
    As,
    LeftBrace,
    RightBrace,
    LeftBracket,
    RightBracket,
    LeftParen,
    RightParen,
    Colon,
    DoubleColon,
    Comma,
    Semicolon,
    Pipe,
    Dot,
    Spread,
    Arrow,
    FatArrow,
    Caret,
    Prime,
    Hole,
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Greater,
    Less,
    GreaterOrEqual,
    LessOrEqual,
    NotEqual,
    DoubleEqual,
    Equal,
    Text,
    Boolean,
    Integer,
    LowerName,
    UpperName,
    Hashbang,
    DocComment,
    /// The end of the file. Every token list ends with one.
    End,
}

/// Which bracket closes an opening one, and what stands in between.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Group {
    /// The token that closes it. A file whose brackets don't balance is refused while it is read, so
    /// where this is `None` nothing asks it to decide anything.
    pub close: Option<usize>,
    /// The commas directly inside it, those in brackets further in not counted.
    pub commas: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub start: usize,
    pub end: usize,
    /// For an opening bracket, what `group` found.
    pub group: Group,
}

/*@ } @*/

/*@ verus! { @*/

/// Which ends of a comment a search has already found gone from the rest of the file. Each search starts
/// further on than the last, so after one fails no later one can succeed, and without this a file of
/// openers that never close costs the square of its length.
pub(crate) struct Ends {
    no_newline: bool,
    no_block_end: bool,
}

/*@
/// A file's tokens end with the one that says it has ended.
pub(crate) open spec fn ends_with_its_end(tokens: Seq<Token>) -> bool {
    tokens.len() > 0 && tokens.last().kind == TokenKind::End
}
@*/

/*@
/// These bytes are the text's.
spec fn spells(word: Seq<u8>, text: &str) -> bool {
    word == text.spec_bytes()
}

/// A word's kind: a keyword's own, or a name by its first letter. `_` alone is a hole, and `_x` is a lower-case name.
spec fn word_kind(word: Seq<u8>) -> TokenKind {
    if spells(word, "module") {
        TokenKind::Module
    } else if spells(word, "const") {
        TokenKind::Const
    } else if spells(word, "var") {
        TokenKind::Var
    } else if spells(word, "assume") {
        TokenKind::Assume
    } else if spells(word, "val") {
        TokenKind::Val
    } else if spells(word, "pure") {
        TokenKind::Pure
    } else if spells(word, "type") {
        TokenKind::Type
    } else if spells(word, "def") {
        TokenKind::Def
    } else if spells(word, "action") {
        TokenKind::Action
    } else if spells(word, "run") {
        TokenKind::Run
    } else if spells(word, "temporal") {
        TokenKind::Temporal
    } else if spells(word, "nondet") {
        TokenKind::Nondet
    } else if spells(word, "int") {
        TokenKind::IntType
    } else if spells(word, "str") {
        TokenKind::StrType
    } else if spells(word, "bool") {
        TokenKind::BoolType
    } else if spells(word, "all") {
        TokenKind::All
    } else if spells(word, "any") {
        TokenKind::Any
    } else if spells(word, "if") {
        TokenKind::If
    } else if spells(word, "else") {
        TokenKind::Else
    } else if spells(word, "and") {
        TokenKind::And
    } else if spells(word, "or") {
        TokenKind::Or
    } else if spells(word, "iff") {
        TokenKind::Iff
    } else if spells(word, "implies") {
        TokenKind::Implies
    } else if spells(word, "leadsTo") {
        TokenKind::LeadsTo
    } else if spells(word, "match") {
        TokenKind::Match
    } else if spells(word, "Set") {
        TokenKind::SetWord
    } else if spells(word, "List") {
        TokenKind::ListWord
    } else if spells(word, "import") {
        TokenKind::Import
    } else if spells(word, "export") {
        TokenKind::Export
    } else if spells(word, "from") {
        TokenKind::From
    } else if spells(word, "as") {
        TokenKind::As
    } else if spells(word, "true") || spells(word, "false") {
        TokenKind::Boolean
    } else if spells(word, "_") {
        TokenKind::Hole
    } else if word.len() > 0 && b'A' <= word[0] <= b'Z' {
        TokenKind::UpperName
    } else {
        TokenKind::LowerName
    }
}

/// How each punctuation is spelled.
spec fn spelling(kind: TokenKind) -> Seq<u8> {
    match kind {
        TokenKind::Spread => "...".spec_bytes(),
        TokenKind::DoubleColon => "::".spec_bytes(),
        TokenKind::Arrow => "->".spec_bytes(),
        TokenKind::FatArrow => "=>".spec_bytes(),
        TokenKind::GreaterOrEqual => ">=".spec_bytes(),
        TokenKind::LessOrEqual => "<=".spec_bytes(),
        TokenKind::NotEqual => "!=".spec_bytes(),
        TokenKind::DoubleEqual => "==".spec_bytes(),
        TokenKind::LeftBrace => "{".spec_bytes(),
        TokenKind::RightBrace => "}".spec_bytes(),
        TokenKind::LeftBracket => "[".spec_bytes(),
        TokenKind::RightBracket => "]".spec_bytes(),
        TokenKind::LeftParen => "(".spec_bytes(),
        TokenKind::RightParen => ")".spec_bytes(),
        TokenKind::Colon => ":".spec_bytes(),
        TokenKind::Comma => ",".spec_bytes(),
        TokenKind::Semicolon => ";".spec_bytes(),
        TokenKind::Pipe => "|".spec_bytes(),
        TokenKind::Dot => ".".spec_bytes(),
        TokenKind::Caret => "^".spec_bytes(),
        TokenKind::Prime => "'".spec_bytes(),
        TokenKind::Plus => "+".spec_bytes(),
        TokenKind::Minus => "-".spec_bytes(),
        TokenKind::Star => "*".spec_bytes(),
        TokenKind::Slash => "/".spec_bytes(),
        TokenKind::Percent => "%".spec_bytes(),
        TokenKind::Greater => ">".spec_bytes(),
        TokenKind::Less => "<".spec_bytes(),
        TokenKind::Equal => "=".spec_bytes(),
        _ => Seq::empty(),
    }
}

/// These bytes are spelled from this place on.
spec fn spelled_at(bytes: Seq<u8>, at: int, spelling: Seq<u8>) -> bool {
    0 <= at && at + spelling.len() <= bytes.len() && bytes.subrange(at, at + spelling.len()) == spelling
}

/// The punctuation spelled at this place. A spelling comes before each of its prefixes, so the longest wins.
spec fn punctuation(bytes: Seq<u8>, at: int) -> Option<TokenKind> {
    if spelled_at(bytes, at, spelling(TokenKind::Spread)) {
        Some(TokenKind::Spread)
    } else if spelled_at(bytes, at, spelling(TokenKind::DoubleColon)) {
        Some(TokenKind::DoubleColon)
    } else if spelled_at(bytes, at, spelling(TokenKind::Arrow)) {
        Some(TokenKind::Arrow)
    } else if spelled_at(bytes, at, spelling(TokenKind::FatArrow)) {
        Some(TokenKind::FatArrow)
    } else if spelled_at(bytes, at, spelling(TokenKind::GreaterOrEqual)) {
        Some(TokenKind::GreaterOrEqual)
    } else if spelled_at(bytes, at, spelling(TokenKind::LessOrEqual)) {
        Some(TokenKind::LessOrEqual)
    } else if spelled_at(bytes, at, spelling(TokenKind::NotEqual)) {
        Some(TokenKind::NotEqual)
    } else if spelled_at(bytes, at, spelling(TokenKind::DoubleEqual)) {
        Some(TokenKind::DoubleEqual)
    } else if spelled_at(bytes, at, spelling(TokenKind::LeftBrace)) {
        Some(TokenKind::LeftBrace)
    } else if spelled_at(bytes, at, spelling(TokenKind::RightBrace)) {
        Some(TokenKind::RightBrace)
    } else if spelled_at(bytes, at, spelling(TokenKind::LeftBracket)) {
        Some(TokenKind::LeftBracket)
    } else if spelled_at(bytes, at, spelling(TokenKind::RightBracket)) {
        Some(TokenKind::RightBracket)
    } else if spelled_at(bytes, at, spelling(TokenKind::LeftParen)) {
        Some(TokenKind::LeftParen)
    } else if spelled_at(bytes, at, spelling(TokenKind::RightParen)) {
        Some(TokenKind::RightParen)
    } else if spelled_at(bytes, at, spelling(TokenKind::Colon)) {
        Some(TokenKind::Colon)
    } else if spelled_at(bytes, at, spelling(TokenKind::Comma)) {
        Some(TokenKind::Comma)
    } else if spelled_at(bytes, at, spelling(TokenKind::Semicolon)) {
        Some(TokenKind::Semicolon)
    } else if spelled_at(bytes, at, spelling(TokenKind::Pipe)) {
        Some(TokenKind::Pipe)
    } else if spelled_at(bytes, at, spelling(TokenKind::Dot)) {
        Some(TokenKind::Dot)
    } else if spelled_at(bytes, at, spelling(TokenKind::Caret)) {
        Some(TokenKind::Caret)
    } else if spelled_at(bytes, at, spelling(TokenKind::Prime)) {
        Some(TokenKind::Prime)
    } else if spelled_at(bytes, at, spelling(TokenKind::Plus)) {
        Some(TokenKind::Plus)
    } else if spelled_at(bytes, at, spelling(TokenKind::Minus)) {
        Some(TokenKind::Minus)
    } else if spelled_at(bytes, at, spelling(TokenKind::Star)) {
        Some(TokenKind::Star)
    } else if spelled_at(bytes, at, spelling(TokenKind::Slash)) {
        Some(TokenKind::Slash)
    } else if spelled_at(bytes, at, spelling(TokenKind::Percent)) {
        Some(TokenKind::Percent)
    } else if spelled_at(bytes, at, spelling(TokenKind::Greater)) {
        Some(TokenKind::Greater)
    } else if spelled_at(bytes, at, spelling(TokenKind::Less)) {
        Some(TokenKind::Less)
    } else if spelled_at(bytes, at, spelling(TokenKind::Equal)) {
        Some(TokenKind::Equal)
    } else {
        None
    }
}
@*/

/*@
spec fn is_space(byte: u8) -> bool {
    byte == b' ' || byte == b'\t' || byte == b'\r' || byte == b'\n'
}

spec fn is_digit(byte: u8) -> bool {
    b'0' <= byte <= b'9'
}

spec fn is_hex_digit(byte: u8) -> bool {
    is_digit(byte) || b'a' <= byte <= b'f' || b'A' <= byte <= b'F'
}

spec fn is_letter(byte: u8) -> bool {
    b'a' <= byte <= b'z' || b'A' <= byte <= b'Z'
}

spec fn is_word_part(byte: u8) -> bool {
    is_letter(byte) || is_digit(byte) || byte == b'_'
}

spec fn digit_of(byte: u8, hexadecimal: bool) -> bool {
    if hexadecimal { is_hex_digit(byte) } else { is_digit(byte) }
}

/// Where digits starting here end, each past the first perhaps after one `_`.
spec fn digits_end(bytes: Seq<u8>, at: int, hexadecimal: bool, any_yet: bool) -> int
    decreases bytes.len() - at,
{
    if 0 <= at < bytes.len() && digit_of(bytes[at], hexadecimal) {
        digits_end(bytes, at + 1, hexadecimal, true)
    } else if 0 <= at && at + 1 < bytes.len() && any_yet && bytes[at] == b'_' && digit_of(bytes[at + 1], hexadecimal) {
        digits_end(bytes, at + 2, hexadecimal, true)
    } else {
        at
    }
}

/// Where an integer starting here ends: `0` stands alone, as `007` is three tokens, and a hexadecimal one needs a
/// digit after its `0x`.
spec fn integer_end(bytes: Seq<u8>, at: int) -> int {
    if at + 1 < bytes.len() && bytes[at] == b'0' && bytes[at + 1] == b'x' && digits_end(bytes, at + 2, true, false) > at + 2 {
        digits_end(bytes, at + 2, true, false)
    } else if bytes[at] == b'0' {
        at + 1
    } else {
        digits_end(bytes, at, false, false)
    }
}

/// A word starting here ends there: as far as it can go.
spec fn word_ends_at(bytes: Seq<u8>, at: int, end: int) -> bool {
    &&& at < end <= bytes.len()
    &&& forall|one: int| at <= one < end ==> is_word_part(bytes[one])
    &&& end == bytes.len() || !is_word_part(bytes[end])
}

/// This is the first place at or after this one that holds this byte.
spec fn first_of(bytes: Seq<u8>, from: int, byte: u8, place: int) -> bool {
    &&& from <= place < bytes.len()
    &&& bytes[place] == byte
    &&& forall|one: int| from <= one < place ==> bytes[one] != byte
}

spec fn none_of(bytes: Seq<u8>, from: int, byte: u8) -> bool {
    forall|one: int| from <= one < bytes.len() ==> bytes[one] != byte
}

spec fn block_ends_at(bytes: Seq<u8>, place: int) -> bool {
    0 <= place && place + 1 < bytes.len() && bytes[place] == b'*' && bytes[place + 1] == b'/'
}

/// A block comment first ends here, at or after this place.
spec fn first_block_end(bytes: Seq<u8>, from: int, place: int) -> bool {
    &&& from <= place
    &&& block_ends_at(bytes, place)
    &&& forall|one: int| from <= one < place ==> !block_ends_at(bytes, one)
}

spec fn no_block_end(bytes: Seq<u8>, from: int) -> bool {
    forall|one: int| from <= one ==> !block_ends_at(bytes, one)
}

spec fn opens_with(bytes: Seq<u8>, at: int, first: u8, second: u8) -> bool {
    at + 1 < bytes.len() && bytes[at] == first && bytes[at + 1] == second
}

/// What the letters at this place say: the token that starts here and how far it goes, nothing for what is skipped,
/// or why no token starts here. Longest match wins, and the rule named first wins a tie.
spec fn letters_say(bytes: Seq<u8>, at: int, said: Result<(Option<TokenKind>, usize), ParseErrorKind>) -> bool {
    let first = bytes[at];
    if is_space(first) {
        said == Ok::<(Option<TokenKind>, usize), ParseErrorKind>((None, 1usize))
    } else if is_digit(first) {
        said matches Ok(read) && read.0 == Some(TokenKind::Integer) && read.1 == integer_end(bytes, at) - at
    } else if is_letter(first) || first == b'_' {
        said matches Ok(read) && word_ends_at(bytes, at, at + read.1)
            && read.0 == Some(word_kind(bytes.subrange(at, at + read.1)))
    } else if first == b'"' {
        match said {
            Ok(read) => read.0 == Some(TokenKind::Text) && first_of(bytes, at + 1, b'"', at + read.1 - 1),
            Err(why) => why == ParseErrorKind::UnterminatedString && none_of(bytes, at + 1, b'"'),
        }
    } else if opens_with(bytes, at, b'#', b'!') {
        match said {
            Ok(read) => read.0 == Some(TokenKind::Hashbang) && first_of(bytes, at, b'\n', at + read.1 - 1),
            Err(why) => why == ParseErrorKind::UnknownCharacter && none_of(bytes, at, b'\n'),
        }
    } else if opens_with(bytes, at, b'/', b'/') && !none_of(bytes, at, b'\n') {
        said matches Ok(read) && first_of(bytes, at, b'\n', at + read.1 - 1) && read.0 == (
            if at + 2 < bytes.len() && bytes[at + 2] == b'/' { Some(TokenKind::DocComment) } else { None::<TokenKind> }
        )
    } else if opens_with(bytes, at, b'/', b'*') && !no_block_end(bytes, at + 2) {
        said matches Ok(read) && read.0 is None && first_block_end(bytes, at + 2, at + read.1 - 2)
    } else {
        said == match punctuation(bytes, at) {
            Some(kind) => Ok::<(Option<TokenKind>, usize), ParseErrorKind>((Some(kind), spelling(kind).len() as usize)),
            None => Err(ParseErrorKind::UnknownCharacter),
        }
    }
}

/// From here to there the letters say only what is skipped.
spec fn skips(bytes: Seq<u8>, from: int, to: int) -> bool
    decreases to - from,
{
    from == to || exists|mid: int| from <= mid < to && skips(bytes, from, mid)
        && #[trigger] letters_say(bytes, mid, Ok::<(Option<TokenKind>, usize), ParseErrorKind>((None::<TokenKind>, (to - mid) as usize)))
}

/// What the letters at its start say is this token.
spec fn is_read<'a>(bytes: Seq<u8>, token: Token) -> bool {
    &&& token.start < token.end
    &&& letters_say(bytes, token.start as int, Ok::<(Option<TokenKind>, usize), ParseErrorKind>((Some(token.kind), (token.end - token.start) as usize)))
}

/// These tokens are what the letters say up to here, and between them nothing but what is skipped.
spec fn reads_up_to(bytes: Seq<u8>, tokens: Seq<Token>, at: int) -> bool {
    &&& forall|one: int| 0 <= one < tokens.len() ==> is_read(bytes, #[trigger] tokens[one])
    &&& tokens.len() == 0 ==> skips(bytes, 0, at)
    &&& tokens.len() > 0 ==> skips(bytes, 0, tokens[0].start as int)
    &&& forall|one: int| 0 <= one < tokens.len() - 1 ==> skips(bytes, #[trigger] tokens[one].end as int, tokens[one + 1].start as int)
    &&& tokens.len() > 0 ==> skips(bytes, tokens.last().end as int, at)
}

/// A whole file's tokens: what the letters say from its first byte to its last, and the one that says it has ended.
pub(crate) closed spec fn file_reads_as(bytes: Seq<u8>, tokens: Seq<Token>) -> bool {
    &&& tokens.len() > 0
    &&& reads_up_to(bytes, tokens.drop_last(), bytes.len() as int)
    &&& tokens.last().kind == TokenKind::End
    &&& tokens.last().start == bytes.len()
    &&& tokens.last().end == bytes.len()
}

/// These keep what the letters said: only what the brackets found changes.
spec fn same_letters(tokens: Seq<Token>, other: Seq<Token>) -> bool {
    &&& tokens.len() == other.len()
    &&& forall|one: int| 0 <= one < tokens.len() ==> {
        &&& #[trigger] tokens[one].kind == other[one].kind
        &&& tokens[one].start == other[one].start
        &&& tokens[one].end == other[one].end
    }
}

/// The search for what ends a line or a comment already knows what is gone from here on.
spec fn ends_hold(ends: Ends, bytes: Seq<u8>, at: int) -> bool {
    &&& ends.no_newline ==> none_of(bytes, at, b'\n')
    &&& ends.no_block_end ==> no_block_end(bytes, at + 2)
}

/// Digits end no earlier than they start.
proof fn lemma_digits_go_on(bytes: Seq<u8>, at: int, hexadecimal: bool, any_yet: bool)
    ensures
        digits_end(bytes, at, hexadecimal, any_yet) >= at,
    decreases bytes.len() - at,
{
    if 0 <= at < bytes.len() && digit_of(bytes[at], hexadecimal) {
        lemma_digits_go_on(bytes, at + 1, hexadecimal, true);
    } else if 0 <= at && at + 1 < bytes.len() && any_yet && bytes[at] == b'_' && digit_of(bytes[at + 1], hexadecimal) {
        lemma_digits_go_on(bytes, at + 2, hexadecimal, true);
    }
}

proof fn ends_go_on(ends: Ends, bytes: Seq<u8>, at: int, later: int)
    requires
        ends_hold(ends, bytes, at),
        at <= later,
    ensures
        ends_hold(ends, bytes, later),
{
}
@*/

/// Is this byte from one to the other? Counted from the first, a byte before it comes out past any that are.
pub(crate) fn in_range(byte: u8, from: u8, to: u8) -> bool /*@ named holds @*/
/*@
    requires
        from <= to,
    ensures
        holds == (from <= byte <= to),
@*/
{
    byte.wrapping_sub(from) <= to.wrapping_sub(from)
}

fn byte_is_digit(byte: u8) -> bool /*@ named holds @*/
/*@ ensures holds == is_digit(byte), @*/
{
    in_range(byte, b'0', b'9')
}

fn byte_is_letter(byte: u8) -> bool /*@ named holds @*/
/*@ ensures holds == is_letter(byte), @*/
{
    in_range(byte, b'a', b'z') || in_range(byte, b'A', b'Z')
}

fn byte_is_word_part(byte: u8) -> bool /*@ named holds @*/
/*@ ensures holds == is_word_part(byte), @*/
{
    byte_is_letter(byte) || byte_is_digit(byte) || byte == b'_'
}

fn byte_is_digit_of(byte: u8, hexadecimal: bool) -> bool /*@ named holds @*/
/*@ ensures holds == digit_of(byte, hexadecimal), @*/
{
    if hexadecimal {
        byte_is_digit(byte) || in_range(byte, b'a', b'f') || in_range(byte, b'A', b'F')
    } else {
        byte_is_digit(byte)
    }
}

/// The place after this one of the file.
fn one_past(bytes: &[u8], at: usize) -> usize /*@ named next @*/
/*@
    requires
        at < bytes@.len(),
    ensures
        next == at + 1,
@*/
{
    if at < bytes.len() { at.wrapping_add(1) } else { at }
}

/// Is what is at this place a byte, and this one?
fn holds(bytes: &[u8], at: usize, byte: u8) -> bool /*@ named found @*/
/*@ ensures found == (at < bytes@.len() && bytes@[at as int] == byte), @*/
{
    bytes.get(at).copied() == Some(byte)
}

/// Where digits starting here end, each past the first perhaps after one `_`.
fn digits_with_separators(bytes: &[u8], from: usize, hexadecimal: bool) -> usize /*@ named end @*/
/*@
    requires
        from <= bytes@.len(),
    ensures
        end == digits_end(bytes@, from as int, hexadecimal, false),
        from <= end <= bytes@.len(),
@*/
{
    let mut at = from;
    let mut any_yet = false;
    while at < bytes.len()
    /*@
        invariant
            from <= at <= bytes@.len(),
            digits_end(bytes@, at as int, hexadecimal, any_yet) == digits_end(bytes@, from as int, hexadecimal, false),
        decreases bytes@.len() - at,
    @*/
    {
        let next = at.wrapping_add(1);
        let byte = match bytes.get(at) {
            Some(byte) => *byte,
            None => return at,
        };
        if byte_is_digit_of(byte, hexadecimal) {
            at = next;
            any_yet = true;
        } else {
            let after = bytes.get(next).copied();
            let digit_after = match after {
                Some(after) => byte_is_digit_of(after, hexadecimal),
                None => false,
            };
            if !any_yet || byte != b'_' || !digit_after {
                return at;
            }
            at = next.wrapping_add(1);
        }
    }
    at
}

/// Where an integer starting at a digit ends.
fn integer_end_of(bytes: &[u8], at: usize) -> usize /*@ named end @*/
/*@
    requires
        at < bytes@.len(),
        is_digit(bytes@[at as int]),
    ensures
        end == integer_end(bytes@, at as int),
        at < end <= bytes@.len(),
@*/
{
    let next = one_past(bytes, at);
    if holds(bytes, at, b'0') && holds(bytes, next, b'x') {
        let after_mark = one_past(bytes, next);
        let end = digits_with_separators(bytes, after_mark, true);
        if end > after_mark {
            return end;
        }
    }
    if holds(bytes, at, b'0') {
        return next;
    }
    /*@
    proof {
        lemma_digits_go_on(bytes@, at + 1, false, true);
        assert(digits_end(bytes@, at as int, false, false) == digits_end(bytes@, at + 1, false, true));
    }
    @*/
    digits_with_separators(bytes, at, false)
}

/// Where a word starting here ends.
fn word_end_of(bytes: &[u8], at: usize) -> usize /*@ named end @*/
/*@
    requires
        at < bytes@.len(),
        is_word_part(bytes@[at as int]),
    ensures
        word_ends_at(bytes@, at as int, end as int),
@*/
{
    let mut end = one_past(bytes, at);
    while end < bytes.len()
    /*@
        invariant
            at < end <= bytes@.len(),
            forall|one: int| at <= one < end ==> is_word_part(bytes@[one]),
        decreases bytes@.len() - end,
    @*/
    {
        let Some(byte) = bytes.get(end) else {
            return end;
        };
        if !byte_is_word_part(*byte) {
            return end;
        }
        end = end.wrapping_add(1);
    }
    end
}

/// The first place at or after this one that holds this byte.
fn first_place_of(bytes: &[u8], from: usize, byte: u8) -> Option<usize> /*@ named found @*/
/*@
    requires
        from <= bytes@.len(),
    ensures
        match found {
            Some(place) => first_of(bytes@, from as int, byte, place as int),
            None => none_of(bytes@, from as int, byte),
        },
@*/
{
    let mut place = from;
    while place < bytes.len()
    /*@
        invariant
            from <= place <= bytes@.len(),
            forall|one: int| from <= one < place ==> bytes@[one] != byte,
        decreases bytes@.len() - place,
    @*/
    {
        if holds(bytes, place, byte) {
            return Some(place);
        }
        place = place.wrapping_add(1);
    }
    None
}

/// Where a line that starts here first ends, unless that is already known to be gone.
fn first_newline(bytes: &[u8], at: usize, ends: &mut Ends) -> Option<usize> /*@ named found @*/
/*@
    requires
        at <= bytes@.len(),
        ends_hold(*old(ends), bytes@, at as int),
    ensures
        ends_hold(*final(ends), bytes@, at as int),
        match found {
            Some(place) => first_of(bytes@, at as int, b'\n', place as int),
            None => none_of(bytes@, at as int, b'\n'),
        },
@*/
{
    if ends.no_newline {
        return None;
    }
    let found = first_place_of(bytes, at, b'\n');
    ends.no_newline = found.is_none();
    found
}

/// Where a block comment whose insides start here first ends, unless that is already known to be gone.
fn first_end_of_block(bytes: &[u8], from: usize, ends: &mut Ends) -> Option<usize> /*@ named found @*/
/*@
    requires
        2 <= from <= bytes@.len(),
        ends_hold(*old(ends), bytes@, from - 2),
    ensures
        ends_hold(*final(ends), bytes@, from - 2),
        match found {
            Some(place) => first_block_end(bytes@, from as int, place as int),
            None => no_block_end(bytes@, from as int),
        },
@*/
{
    if ends.no_block_end {
        return None;
    }
    let mut place = from;
    while place < bytes.len()
    /*@
        invariant
            2 <= from <= place <= bytes@.len(),
            ends_hold(*ends, bytes@, from - 2),
            !ends.no_block_end,
            forall|one: int| from <= one < place ==> !block_ends_at(bytes@, one),
        decreases bytes@.len() - place,
    @*/
    {
        if holds(bytes, place, b'*') && holds(bytes, place.wrapping_add(1), b'/') {
            return Some(place);
        }
        place = place.wrapping_add(1);
    }
    ends.no_block_end = true;
    /*@ proof { assert(no_block_end(bytes@, from as int)); } @*/
    None
}

/// Whether these bytes are spelled from this place on.
fn spells_at(bytes: &[u8], at: usize, spelling: &[u8]) -> bool /*@ named spelled @*/
/*@
    requires
        at <= bytes@.len(),
    ensures
        spelled == spelled_at(bytes@, at as int, spelling@),
@*/
{
    if spelling.len() > bytes.len().wrapping_sub(at) {
        return false;
    }
    let mut one = 0_usize;
    while one < spelling.len()
    /*@
        invariant
            bytes@.len() <= usize::MAX,
            at + spelling@.len() <= bytes@.len(),
            one <= spelling@.len(),
            forall|before: int| 0 <= before < one ==> bytes@[at + before] == spelling@[before],
        decreases spelling@.len() - one,
    @*/
    {
        let byte = match bytes.get(at.wrapping_add(one)) {
            Some(byte) => *byte,
            None => return false,
        };
        let spelled = match spelling.get(one) {
            Some(spelled) => *spelled,
            None => return false,
        };
        if byte != spelled {
            /*@ proof { assert(bytes@.subrange(at as int, at + spelling@.len())[one as int] != spelling@[one as int]); } @*/
            return false;
        }
        one = one.wrapping_add(1);
    }
    /*@ proof { assert(bytes@.subrange(at as int, at + spelling@.len()) =~= spelling@); } @*/
    true
}

/// Whether the word from here to there is spelled so.
fn word_is(bytes: &[u8], start: usize, end: usize, spelling: &[u8]) -> bool /*@ named spelled @*/
/*@
    requires
        start <= end <= bytes@.len(),
    ensures
        spelled == (bytes@.subrange(start as int, end as int) == spelling@),
@*/
{
    /*@
    proof {
        assert(spelled_at(bytes@, start as int, spelling@) && end - start == spelling@.len()
            ==> bytes@.subrange(start as int, end as int) == spelling@);
        assert(bytes@.subrange(start as int, end as int) == spelling@
            ==> bytes@.subrange(start as int, end as int).len() == spelling@.len());
    }
    @*/
    end.wrapping_sub(start) == spelling.len() && spells_at(bytes, start, spelling)
}

/// The kind of the word from here to there.
fn word_kind_of(bytes: &[u8], start: usize, end: usize) -> TokenKind /*@ named kind @*/
/*@
    requires
        start < end <= bytes@.len(),
    ensures
        kind == word_kind(bytes@.subrange(start as int, end as int)),
@*/
{
    if word_is(bytes, start, end, "module".as_bytes()) {
        return TokenKind::Module;
    }
    if word_is(bytes, start, end, "const".as_bytes()) {
        return TokenKind::Const;
    }
    if word_is(bytes, start, end, "var".as_bytes()) {
        return TokenKind::Var;
    }
    if word_is(bytes, start, end, "assume".as_bytes()) {
        return TokenKind::Assume;
    }
    if word_is(bytes, start, end, "val".as_bytes()) {
        return TokenKind::Val;
    }
    if word_is(bytes, start, end, "pure".as_bytes()) {
        return TokenKind::Pure;
    }
    if word_is(bytes, start, end, "type".as_bytes()) {
        return TokenKind::Type;
    }
    if word_is(bytes, start, end, "def".as_bytes()) {
        return TokenKind::Def;
    }
    if word_is(bytes, start, end, "action".as_bytes()) {
        return TokenKind::Action;
    }
    if word_is(bytes, start, end, "run".as_bytes()) {
        return TokenKind::Run;
    }
    if word_is(bytes, start, end, "temporal".as_bytes()) {
        return TokenKind::Temporal;
    }
    if word_is(bytes, start, end, "nondet".as_bytes()) {
        return TokenKind::Nondet;
    }
    if word_is(bytes, start, end, "int".as_bytes()) {
        return TokenKind::IntType;
    }
    if word_is(bytes, start, end, "str".as_bytes()) {
        return TokenKind::StrType;
    }
    if word_is(bytes, start, end, "bool".as_bytes()) {
        return TokenKind::BoolType;
    }
    if word_is(bytes, start, end, "all".as_bytes()) {
        return TokenKind::All;
    }
    if word_is(bytes, start, end, "any".as_bytes()) {
        return TokenKind::Any;
    }
    if word_is(bytes, start, end, "if".as_bytes()) {
        return TokenKind::If;
    }
    if word_is(bytes, start, end, "else".as_bytes()) {
        return TokenKind::Else;
    }
    if word_is(bytes, start, end, "and".as_bytes()) {
        return TokenKind::And;
    }
    if word_is(bytes, start, end, "or".as_bytes()) {
        return TokenKind::Or;
    }
    if word_is(bytes, start, end, "iff".as_bytes()) {
        return TokenKind::Iff;
    }
    if word_is(bytes, start, end, "implies".as_bytes()) {
        return TokenKind::Implies;
    }
    if word_is(bytes, start, end, "leadsTo".as_bytes()) {
        return TokenKind::LeadsTo;
    }
    if word_is(bytes, start, end, "match".as_bytes()) {
        return TokenKind::Match;
    }
    if word_is(bytes, start, end, "Set".as_bytes()) {
        return TokenKind::SetWord;
    }
    if word_is(bytes, start, end, "List".as_bytes()) {
        return TokenKind::ListWord;
    }
    if word_is(bytes, start, end, "import".as_bytes()) {
        return TokenKind::Import;
    }
    if word_is(bytes, start, end, "export".as_bytes()) {
        return TokenKind::Export;
    }
    if word_is(bytes, start, end, "from".as_bytes()) {
        return TokenKind::From;
    }
    if word_is(bytes, start, end, "as".as_bytes()) {
        return TokenKind::As;
    }
    if word_is(bytes, start, end, "true".as_bytes()) || word_is(bytes, start, end, "false".as_bytes()) {
        return TokenKind::Boolean;
    }
    if word_is(bytes, start, end, "_".as_bytes()) {
        return TokenKind::Hole;
    }
    let upper = match bytes.get(start) {
        Some(first) => in_range(*first, b'A', b'Z'),
        None => false,
    };
    if upper {
        TokenKind::UpperName
    } else {
        TokenKind::LowerName
    }
}

/// The punctuation spelled at this place, and how long its spelling is.
fn punctuation_of(bytes: &[u8], at: usize) -> Option<(TokenKind, usize)> /*@ named found @*/
/*@
    requires
        at <= bytes@.len(),
    ensures
        found == match punctuation(bytes@, at as int) {
            Some(kind) => Some((kind, spelling(kind).len() as usize)),
            None => None,
        },
@*/
{
    let spelled = "...".as_bytes();
    if spells_at(bytes, at, spelled) {
        return Some((TokenKind::Spread, spelled.len()));
    }
    let spelled = "::".as_bytes();
    if spells_at(bytes, at, spelled) {
        return Some((TokenKind::DoubleColon, spelled.len()));
    }
    let spelled = "->".as_bytes();
    if spells_at(bytes, at, spelled) {
        return Some((TokenKind::Arrow, spelled.len()));
    }
    let spelled = "=>".as_bytes();
    if spells_at(bytes, at, spelled) {
        return Some((TokenKind::FatArrow, spelled.len()));
    }
    let spelled = ">=".as_bytes();
    if spells_at(bytes, at, spelled) {
        return Some((TokenKind::GreaterOrEqual, spelled.len()));
    }
    let spelled = "<=".as_bytes();
    if spells_at(bytes, at, spelled) {
        return Some((TokenKind::LessOrEqual, spelled.len()));
    }
    let spelled = "!=".as_bytes();
    if spells_at(bytes, at, spelled) {
        return Some((TokenKind::NotEqual, spelled.len()));
    }
    let spelled = "==".as_bytes();
    if spells_at(bytes, at, spelled) {
        return Some((TokenKind::DoubleEqual, spelled.len()));
    }
    let spelled = "{".as_bytes();
    if spells_at(bytes, at, spelled) {
        return Some((TokenKind::LeftBrace, spelled.len()));
    }
    let spelled = "}".as_bytes();
    if spells_at(bytes, at, spelled) {
        return Some((TokenKind::RightBrace, spelled.len()));
    }
    let spelled = "[".as_bytes();
    if spells_at(bytes, at, spelled) {
        return Some((TokenKind::LeftBracket, spelled.len()));
    }
    let spelled = "]".as_bytes();
    if spells_at(bytes, at, spelled) {
        return Some((TokenKind::RightBracket, spelled.len()));
    }
    let spelled = "(".as_bytes();
    if spells_at(bytes, at, spelled) {
        return Some((TokenKind::LeftParen, spelled.len()));
    }
    let spelled = ")".as_bytes();
    if spells_at(bytes, at, spelled) {
        return Some((TokenKind::RightParen, spelled.len()));
    }
    let spelled = ":".as_bytes();
    if spells_at(bytes, at, spelled) {
        return Some((TokenKind::Colon, spelled.len()));
    }
    let spelled = ",".as_bytes();
    if spells_at(bytes, at, spelled) {
        return Some((TokenKind::Comma, spelled.len()));
    }
    let spelled = ";".as_bytes();
    if spells_at(bytes, at, spelled) {
        return Some((TokenKind::Semicolon, spelled.len()));
    }
    let spelled = "|".as_bytes();
    if spells_at(bytes, at, spelled) {
        return Some((TokenKind::Pipe, spelled.len()));
    }
    let spelled = ".".as_bytes();
    if spells_at(bytes, at, spelled) {
        return Some((TokenKind::Dot, spelled.len()));
    }
    let spelled = "^".as_bytes();
    if spells_at(bytes, at, spelled) {
        return Some((TokenKind::Caret, spelled.len()));
    }
    let spelled = "'".as_bytes();
    if spells_at(bytes, at, spelled) {
        return Some((TokenKind::Prime, spelled.len()));
    }
    let spelled = "+".as_bytes();
    if spells_at(bytes, at, spelled) {
        return Some((TokenKind::Plus, spelled.len()));
    }
    let spelled = "-".as_bytes();
    if spells_at(bytes, at, spelled) {
        return Some((TokenKind::Minus, spelled.len()));
    }
    let spelled = "*".as_bytes();
    if spells_at(bytes, at, spelled) {
        return Some((TokenKind::Star, spelled.len()));
    }
    let spelled = "/".as_bytes();
    if spells_at(bytes, at, spelled) {
        return Some((TokenKind::Slash, spelled.len()));
    }
    let spelled = "%".as_bytes();
    if spells_at(bytes, at, spelled) {
        return Some((TokenKind::Percent, spelled.len()));
    }
    let spelled = ">".as_bytes();
    if spells_at(bytes, at, spelled) {
        return Some((TokenKind::Greater, spelled.len()));
    }
    let spelled = "<".as_bytes();
    if spells_at(bytes, at, spelled) {
        return Some((TokenKind::Less, spelled.len()));
    }
    let spelled = "=".as_bytes();
    if spells_at(bytes, at, spelled) {
        return Some((TokenKind::Equal, spelled.len()));
    }
    None
}

/// The next token's kind and length, with no kind for what is skipped.
fn next_token(bytes: &[u8], at: usize, ends: &mut Ends) -> Result<(Option<TokenKind>, usize), ParseErrorKind> /*@ named said @*/
/*@
    requires
        at < bytes@.len(),
        ends_hold(*old(ends), bytes@, at as int),
    ensures
        ends_hold(*final(ends), bytes@, at as int),
        letters_say(bytes@, at as int, said),
@*/
{
    let first = match bytes.get(at) {
        Some(byte) => *byte,
        None => return Err(ParseErrorKind::UnknownCharacter),
    };
    let next = one_past(bytes, at);
    if first == b' ' || first == b'\t' || first == b'\r' || first == b'\n' {
        return Ok((None, 1));
    }
    if byte_is_digit(first) {
        return Ok((Some(TokenKind::Integer), integer_end_of(bytes, at).wrapping_sub(at)));
    }
    if byte_is_letter(first) || first == b'_' {
        let end = word_end_of(bytes, at);
        return Ok((Some(word_kind_of(bytes, at, end)), end.wrapping_sub(at)));
    }
    if first == b'"' {
        return match first_place_of(bytes, next, b'"') {
            Some(close) => {
                let length = one_past(bytes, close).wrapping_sub(at);
                /*@ proof { assert(at + length - 1 == close); } @*/
                Ok((Some(TokenKind::Text), length))
            }
            None => Err(ParseErrorKind::UnterminatedString),
        };
    }
    if first == b'#' && holds(bytes, next, b'!') {
        return match first_newline(bytes, at, ends) {
            Some(newline) => {
                let length = one_past(bytes, newline).wrapping_sub(at);
                /*@ proof { assert(at + length - 1 == newline); } @*/
                Ok((Some(TokenKind::Hashbang), length))
            }
            None => Err(ParseErrorKind::UnknownCharacter),
        };
    }
    let line_end = if first == b'/' && holds(bytes, next, b'/') {
        first_newline(bytes, at, ends)
    } else {
        None
    };
    if let Some(newline) = line_end {
        let kind = if holds(bytes, one_past(bytes, next), b'/') {
            Some(TokenKind::DocComment)
        } else {
            None
        };
        let length = one_past(bytes, newline).wrapping_sub(at);
        /*@ proof { assert(at + length - 1 == newline); assert(!none_of(bytes@, at as int, b'\n')); } @*/
        return Ok((kind, length));
    }
    /*@ proof { assert(first == b'/' && next < bytes@.len() && bytes@[next as int] == b'*' ==> at + 2 <= bytes@.len()); } @*/
    let block_end = if first == b'/' && holds(bytes, next, b'*') {
        first_end_of_block(bytes, one_past(bytes, next), ends)
    } else {
        None
    };
    if let Some(end) = block_end {
        let length = one_past(bytes, one_past(bytes, end)).wrapping_sub(at);
        /*@
        proof {
            assert(at + length - 2 == end);
            assert(!no_block_end(bytes@, at + 2));
        }
        @*/
        return Ok((None, length));
    }
    match punctuation_of(bytes, at) {
        Some((kind, length)) => Ok((Some(kind), length)),
        None => Err(ParseErrorKind::UnknownCharacter),
    }
}

/*@
/// No token that moves on through the file starts at this place: the letters there say why, or name a token that
/// doesn't move on, which is refused as a character that starts no token. No spelling is empty, so the second is none
/// of the file's, but what a spelling's literal holds is no part of this proof.
spec fn no_token_starts(bytes: Seq<u8>, at: int, why: ParseErrorKind) -> bool {
    ||| letters_say(bytes, at, Err::<(Option<TokenKind>, usize), ParseErrorKind>(why))
    ||| why == ParseErrorKind::UnknownCharacter && exists|read: (Option<TokenKind>, usize)| {
        &&& #[trigger] letters_say(bytes, at, Ok::<(Option<TokenKind>, usize), ParseErrorKind>(read))
        &&& (read.1 == 0 || at + read.1 > bytes.len())
    }
}

/// A file the letters refuse is refused at the first place no token starts: what comes before it reads as tokens, and
/// the refusal's line and column are that place's.
pub(crate) closed spec fn letters_refuse(bytes: Seq<u8>, refused: ParseError) -> bool {
    exists|at: int| {
        &&& 0 <= at < bytes.len()
        &&& exists|tokens: Seq<Token>| #[trigger] reads_up_to(bytes, tokens, at)
        &&& #[trigger] no_token_starts(bytes, at, refused.kind)
        &&& refused.location == location_at(bytes, at)
    }
}

/// Up to a place the letters say why no token starts, the file reads as tokens: a refusal there of that kind, at that
/// place's line and column, is the letters' refusal of the file.
proof fn refused_for_its_letters(bytes: Seq<u8>, tokens: Seq<Token>, at: int, why: ParseErrorKind)
    requires
        0 <= at < bytes.len(),
        reads_up_to(bytes, tokens, at),
        letters_say(bytes, at, Err::<(Option<TokenKind>, usize), ParseErrorKind>(why)),
    ensures
        forall|refused: ParseError| refused.kind == why && refused.location == location_at(bytes, at)
            ==> #[trigger] letters_refuse(bytes, refused),
{
    assert(no_token_starts(bytes, at, why));
}

/// The same where the letters name a token that doesn't move on, refused as a character that starts no token.
proof fn refused_for_no_length(bytes: Seq<u8>, tokens: Seq<Token>, at: int, read: (Option<TokenKind>, usize))
    requires
        0 <= at < bytes.len(),
        reads_up_to(bytes, tokens, at),
        letters_say(bytes, at, Ok::<(Option<TokenKind>, usize), ParseErrorKind>(read)),
        read.1 == 0 || at + read.1 > bytes.len(),
    ensures
        forall|refused: ParseError| refused.kind == ParseErrorKind::UnknownCharacter && refused.location == location_at(bytes, at)
            ==> #[trigger] letters_refuse(bytes, refused),
{
    assert(no_token_starts(bytes, at, ParseErrorKind::UnknownCharacter));
}
@*/

/// Reads the whole file, or refuses it at its first character that starts no token. Each token moves on through
/// the file, so this ends.
pub(crate) fn read_tokens(bytes: &[u8]) -> Result<Vec<Token>, ParseError> /*@ named read @*/
/*@
    ensures
        read matches Ok(tokens) ==> ends_with_its_end(tokens@) && tokens@.len() <= usize::MAX,
        read matches Ok(tokens) ==> file_reads_as(bytes@, tokens@),
        read matches Ok(tokens) ==> brackets_close(tokens@),
        read matches Err(refused) ==> letters_refuse(bytes@, refused),
@*/
{
    let mut tokens: Vec<Token> = Vec::new();
    let mut at = 0_usize;
    let mut ends = Ends {
        no_newline: false,
        no_block_end: false,
    };
    while at < bytes.len()
    /*@
        invariant
            at <= bytes@.len(),
            ends_hold(ends, bytes@, at as int),
            reads_up_to(bytes@, tokens@, at as int),
        decreases bytes@.len() - at,
    @*/
    {
        let (kind, length) = match next_token(bytes, at, &mut ends) {
            Ok(found) => found,
            Err(kind) => {
                let refused = ParseError::at(bytes, at, kind);
                /*@ proof { refused_for_its_letters(bytes@, tokens@, at as int, kind); } @*/
                return Err(refused);
            }
        };
        if length == 0 || length > bytes.len().wrapping_sub(at) {
            /*@ proof { refused_for_no_length(bytes@, tokens@, at as int, (kind, length)); } @*/
            return Err(ParseError::at(bytes, at, ParseErrorKind::UnknownCharacter));
        }
        /*@ let ghost before = tokens@; @*/
        let end = at.wrapping_add(length);
        if let Some(kind) = kind {
            tokens.push(Token {
                kind,
                start: at,
                end,
                group: Group { close: None, commas: 0 },
            });
        }
        /*@
        proof {
            assert(letters_say(bytes@, at as int, Ok::<(Option<TokenKind>, usize), ParseErrorKind>((kind, length))));
            assert((end - at) as usize == length);
            ends_go_on(ends, bytes@, at as int, end as int);
            if kind is None {
                assert(tokens@ == before);
                let from = if before.len() == 0 { 0int } else { before.last().end as int };
                assert(skips(bytes@, from, at as int));
                assert(skips(bytes@, from, end as int));
            } else {
                let token = tokens@.last();
                assert(token.start == at);
                assert(token.end == end);
                assert(is_read(bytes@, token));
                assert(skips(bytes@, end as int, end as int));
                assert forall|one: int| 0 <= one < tokens@.len() implies is_read(bytes@, #[trigger] tokens@[one]) by {
                    if one < before.len() {
                        assert(tokens@[one] == before[one]);
                    }
                }
                assert forall|one: int| 0 <= one < tokens@.len() - 1
                    implies skips(bytes@, #[trigger] tokens@[one].end as int, tokens@[one + 1].start as int) by {
                    assert(tokens@[one] == before[one]);
                    if one + 1 < before.len() {
                        assert(tokens@[one + 1] == before[one + 1]);
                    }
                }
                if before.len() > 0 {
                    assert(tokens@[0] == before[0]);
                }
            }
        }
        @*/
        at = end;
    }
    /*@ let ghost before = tokens@; @*/
    tokens.push(Token {
        kind: TokenKind::End,
        start: bytes.len(),
        end: bytes.len(),
        group: Group { close: None, commas: 0 },
    });
    /*@ proof { assert(tokens@.last().kind == TokenKind::End); assert(tokens@.drop_last() =~= before); } @*/
    /*@ let ghost read_so_far = tokens@; @*/
    match_brackets(tokens.as_mut_slice());
    /*@
    proof {
        let (now, then) = (tokens@, read_so_far);
        assert(now.drop_last().len() == then.drop_last().len());
        reads_stay(bytes@, then.drop_last(), now.drop_last(), bytes@.len() as int);
        assert(now.last() == now[now.len() - 1]);
        assert(then.last() == then[then.len() - 1]);
    }
    @*/
    Ok(tokens)
}

/*@
/// What the brackets find leaves what was read.
proof fn reads_stay(bytes: Seq<u8>, tokens: Seq<Token>, other: Seq<Token>, at: int)
    requires
        reads_up_to(bytes, tokens, at),
        same_letters(tokens, other),
    ensures
        reads_up_to(bytes, other, at),
{
    assert forall|one: int| 0 <= one < other.len() implies is_read(bytes, #[trigger] other[one]) by {
        assert(tokens[one].kind == other[one].kind);
        assert(is_read(bytes, tokens[one]));
    }
    assert forall|one: int| 0 <= one < other.len() - 1
        implies skips(bytes, #[trigger] other[one].end as int, other[one + 1].start as int) by {
        assert(tokens[one].kind == other[one].kind);
        assert(tokens[one + 1].kind == other[one + 1].kind);
        assert(skips(bytes, tokens[one].end as int, tokens[one + 1].start as int));
    }
    if other.len() > 0 {
        assert(tokens[0].kind == other[0].kind);
        assert(tokens.last().kind == tokens[tokens.len() - 1].kind);
        assert(other[other.len() - 1].kind == tokens[tokens.len() - 1].kind);
    }
}
@*/

/*@
// ---- which bracket closes which ----

/// An opening bracket.
pub(crate) open spec fn is_opening(kind: TokenKind) -> bool {
    kind == TokenKind::LeftBrace || kind == TokenKind::LeftBracket || kind == TokenKind::LeftParen
}

/// A closing bracket.
pub(crate) open spec fn is_closing(kind: TokenKind) -> bool {
    kind == TokenKind::RightBrace || kind == TokenKind::RightBracket || kind == TokenKind::RightParen
}

/// This bracket closes that one.
pub(crate) open spec fn pairs(open: TokenKind, close: TokenKind) -> bool {
    ||| open == TokenKind::LeftBrace && close == TokenKind::RightBrace
    ||| open == TokenKind::LeftBracket && close == TokenKind::RightBracket
    ||| open == TokenKind::LeftParen && close == TokenKind::RightParen
}

/// The kind of each token.
pub(crate) open spec fn kinds_of(tokens: Seq<Token>) -> Seq<TokenKind> {
    Seq::new(tokens.len(), |at: int| tokens[at].kind)
}

/// From one token to another the brackets close as they open: each opening one by the first that pairs with it after
/// what is between them closes, and none closes one that opens before or after.
pub(crate) open spec fn well_bracketed(kinds: Seq<TokenKind>, from: int, to: int) -> bool
    decreases to - from,
{
    if !(0 <= from <= to <= kinds.len()) {
        false
    } else if from == to {
        true
    } else if is_opening(kinds[from]) {
        exists|close: int| from < close < to && #[trigger] pairs(kinds[from], kinds[close])
            && well_bracketed(kinds, from + 1, close) && well_bracketed(kinds, close + 1, to)
    } else {
        !is_closing(kinds[from]) && well_bracketed(kinds, from + 1, to)
    }
}

/// Each opening bracket's close is the bracket that closes it, wherever what is between them is well bracketed.
pub(crate) open spec fn brackets_close(tokens: Seq<Token>) -> bool {
    forall|inside: int, close: int| 0 < inside <= close < tokens.len() && is_opening(tokens[inside - 1].kind)
        && pairs(tokens[inside - 1].kind, tokens[close].kind) && #[trigger] well_bracketed(kinds_of(tokens), inside, close)
        ==> tokens[inside - 1].group.close == Some(close as usize)
}

/// Nothing is well bracketed.
pub(crate) proof fn nothing_bracketed(kinds: Seq<TokenKind>, at: int)
    requires
        0 <= at <= kinds.len(),
    ensures
        well_bracketed(kinds, at, at),
{
}

/// A token that is no bracket is well bracketed on its own.
pub(crate) proof fn no_bracket(kinds: Seq<TokenKind>, at: int)
    requires
        0 <= at < kinds.len(),
        !is_opening(kinds[at]),
        !is_closing(kinds[at]),
    ensures
        well_bracketed(kinds, at, at + 1),
{
    assert(well_bracketed(kinds, at + 1, at + 1));
}

/// Two well-bracketed stretches, one after the other, are one.
pub(crate) proof fn joined(kinds: Seq<TokenKind>, from: int, middle: int, to: int)
    requires
        well_bracketed(kinds, from, middle),
        well_bracketed(kinds, middle, to),
    ensures
        well_bracketed(kinds, from, to),
    decreases middle - from,
{
    if from < middle {
        if is_opening(kinds[from]) {
            let close = choose|close: int| from < close < middle && #[trigger] pairs(kinds[from], kinds[close])
                && well_bracketed(kinds, from + 1, close) && well_bracketed(kinds, close + 1, middle);
            joined(kinds, close + 1, middle, to);
            assert(pairs(kinds[from], kinds[close]));
        } else {
            joined(kinds, from + 1, middle, to);
        }
    }
}

/// A well-bracketed stretch between an opening bracket and one that pairs with it is well bracketed with them.
pub(crate) proof fn wrapped(kinds: Seq<TokenKind>, open: int, close: int)
    requires
        0 <= open < close < kinds.len(),
        is_opening(kinds[open]),
        pairs(kinds[open], kinds[close]),
        well_bracketed(kinds, open + 1, close),
    ensures
        well_bracketed(kinds, open, close + 1),
{
    assert(well_bracketed(kinds, close + 1, close + 1));
    assert(pairs(kinds[open], kinds[close]));
}

/// The opening brackets not yet closed after the first `count` tokens, innermost last, as `match_brackets` keeps
/// them: a closing bracket takes off the innermost, whether or not it pairs with it.
spec fn open_after(kinds: Seq<TokenKind>, count: int) -> Seq<usize>
    decreases count,
{
    if count <= 0 {
        Seq::empty()
    } else {
        let before = open_after(kinds, count - 1);
        if is_opening(kinds[count - 1]) {
            before.push((count - 1) as usize)
        } else if is_closing(kinds[count - 1]) && before.len() > 0 {
            before.drop_last()
        } else {
            before
        }
    }
}

/// An opening bracket's close after the first `count` tokens: the bracket that took it off, if that pairs with it,
/// and until then what it was.
spec fn close_after(tokens: Seq<Token>, count: int, opener: int) -> Option<usize>
    decreases count,
{
    if count <= 0 {
        tokens[opener].group.close
    } else {
        let before = open_after(kinds_of(tokens), count - 1);
        let kind = tokens[count - 1].kind;
        if is_closing(kind) && before.len() > 0 && before.last() == opener && pairs(tokens[opener].kind, kind) {
            Some((count - 1) as usize)
        } else {
            close_after(tokens, count - 1, opener)
        }
    }
}

/// What is still open after some tokens opened among them.
proof fn open_ones_came_before(kinds: Seq<TokenKind>, count: int)
    requires
        0 <= count,
    ensures
        forall|at: int| 0 <= at < open_after(kinds, count).len() ==> (#[trigger] open_after(kinds, count)[at]) < count,
    decreases count,
{
    if count > 0 {
        open_ones_came_before(kinds, count - 1);
        let before = open_after(kinds, count - 1);
        if is_opening(kinds[count - 1]) {
            assert forall|at: int| 0 <= at < open_after(kinds, count).len() implies (#[trigger] open_after(kinds, count)[at]) < count by {
                if at < before.len() {
                    assert(open_after(kinds, count)[at] == before[at]);
                }
            }
        } else if is_closing(kinds[count - 1]) && before.len() > 0 {
            assert forall|at: int| 0 <= at < open_after(kinds, count).len() implies (#[trigger] open_after(kinds, count)[at]) < count by {
                assert(open_after(kinds, count)[at] == before[at]);
            }
        }
    }
}

/// An opening bracket from before `since` that is still open later was open at `since` too: what opens after it is
/// further on, and what closes only takes off.
proof fn open_ones_stay_from(kinds: Seq<TokenKind>, since: int, count: int, opener: usize)
    requires
        0 <= since <= count <= usize::MAX,
        (opener as int) < since,
        open_after(kinds, count).contains(opener),
    ensures
        open_after(kinds, since).contains(opener),
    decreases count - since,
{
    if count > since {
        let before = open_after(kinds, count - 1);
        let now = open_after(kinds, count);
        let at = choose|at: int| 0 <= at < now.len() && now[at] == opener;
        if is_opening(kinds[count - 1]) {
            if at < before.len() {
                assert(before[at] == opener);
            } else {
                assert(now[at] == (count - 1) as usize);
            }
        } else if is_closing(kinds[count - 1]) && before.len() > 0 {
            assert(before[at] == opener);
        } else {
            assert(before[at] == opener);
        }
        assert(before.contains(opener));
        open_ones_stay_from(kinds, since, count - 1, opener);
    }
}

/// A well-bracketed stretch leaves open what was open before it.
proof fn stretch_keeps_open(kinds: Seq<TokenKind>, from: int, to: int)
    requires
        well_bracketed(kinds, from, to),
    ensures
        open_after(kinds, to) == open_after(kinds, from),
    decreases to - from,
{
    if from < to {
        if is_opening(kinds[from]) {
            let close = choose|close: int| from < close < to && #[trigger] pairs(kinds[from], kinds[close])
                && well_bracketed(kinds, from + 1, close) && well_bracketed(kinds, close + 1, to);
            stretch_keeps_open(kinds, from + 1, close);
            assert(open_after(kinds, from + 1) == open_after(kinds, from).push(from as usize));
            assert(is_closing(kinds[close]));
            assert(open_after(kinds, close + 1) == open_after(kinds, close).drop_last());
            assert(open_after(kinds, from).push(from as usize).drop_last() =~= open_after(kinds, from));
            stretch_keeps_open(kinds, close + 1, to);
        } else {
            stretch_keeps_open(kinds, from + 1, to);
        }
    }
}

/// Past the bracket that pairs with an opening one, with what is between them well bracketed, the opening one's close
/// is that bracket, and no later bracket takes it off again.
proof fn closed_where_it_pairs(tokens: Seq<Token>, opener: int, close: int, count: int)
    requires
        0 <= opener < close < count <= tokens.len(),
        tokens.len() <= usize::MAX,
        is_opening(tokens[opener].kind),
        pairs(tokens[opener].kind, tokens[close].kind),
        well_bracketed(kinds_of(tokens), opener + 1, close),
    ensures
        close_after(tokens, count, opener) == Some(close as usize),
    decreases count,
{
    let kinds = kinds_of(tokens);
    if count == close + 1 {
        stretch_keeps_open(kinds, opener + 1, close);
        assert(kinds[opener] == tokens[opener].kind);
        assert(open_after(kinds, opener + 1) == open_after(kinds, opener).push(opener as usize));
        assert(open_after(kinds, close).last() == opener);
        assert(kinds[close] == tokens[close].kind);
    } else {
        closed_where_it_pairs(tokens, opener, close, count - 1);
        let before = open_after(kinds, count - 1);
        if before.len() > 0 && before.last() == opener {
            assert(before[before.len() - 1] == opener as usize);
            assert(before.contains(opener as usize));
            open_ones_stay_from(kinds, close + 1, count - 1, opener as usize);
            stretch_keeps_open(kinds, opener + 1, close);
            assert(open_after(kinds, opener + 1) == open_after(kinds, opener).push(opener as usize));
            assert(kinds[close] == tokens[close].kind);
            assert(open_after(kinds, close + 1) =~= open_after(kinds, opener));
            open_ones_came_before(kinds, opener);
            let at = choose|at: int| 0 <= at < open_after(kinds, opener).len() && open_after(kinds, opener)[at] == opener as usize;
            assert(false);
        }
    }
}
@*/

/// Finds each opening bracket's close. A bracket of the wrong kind leaves its opener with no close, and
/// the parser refuses the file at that bracket on its own.
fn match_brackets(tokens: &mut [Token])
/*@
    requires
        ends_with_its_end(old(tokens)@),
    ensures
        ends_with_its_end(final(tokens)@),
        final(tokens)@.len() <= usize::MAX,
        same_letters(old(tokens)@, final(tokens)@),
        brackets_close(final(tokens)@),
@*/
{
    let mut open: Vec<usize> = Vec::new();
    let length = tokens.len();
    /*@ let ghost kinds = kinds_of(old(tokens)@); @*/
    for index in 0..length
    /*@
        invariant
            ends_with_its_end(tokens@),
            tokens@.len() == length,
            length == old(tokens)@.len(),
            kinds == kinds_of(old(tokens)@),
            same_letters(old(tokens)@, tokens@),
            open@ == open_after(kinds, index as int),
            forall|opener: int| 0 <= opener < length
                ==> #[trigger] tokens@[opener].group.close == close_after(old(tokens)@, index as int, opener),
    @*/
    {
        /*@ let ghost was = tokens@; @*/
        /*@ let ghost open_was = open@; @*/
        /*@ proof { open_ones_came_before(kinds, index as int); } @*/
        let kind = match tokens.get(index) {
            Some(token) => token.kind,
            None => TokenKind::End,
        };
        /*@ proof { assert(kind == kinds[index as int]); assert(kind == old(tokens)@[index as int].kind); } @*/
        if matches!(
            kind,
            TokenKind::LeftBrace | TokenKind::LeftBracket | TokenKind::LeftParen
        ) {
            open.push(index);
            /*@ proof { assert(open@ == open_after(kinds, index + 1)); } @*/
        } else if kind == TokenKind::Comma {
            let opener = match open.last() {
                Some(opener) => tokens.get_mut(*opener),
                None => None,
            };
            if let Some(group) = opener {
                group.group.commas = group.group.commas.saturating_add(1);
            }
            /*@
            proof {
                assert forall|opener: int| 0 <= opener < length implies #[trigger] tokens@[opener].group.close == was[opener].group.close by {
                }
                assert(open@ == open_after(kinds, index + 1));
            }
            @*/
        } else if matches!(
            kind,
            TokenKind::RightBrace | TokenKind::RightBracket | TokenKind::RightParen
        ) {
            /*@ proof { assert(is_closing(kinds[index as int])); } @*/
            let opener = match open.pop() {
                Some(opener) => tokens.get_mut(opener),
                None => None,
            };
            /*@ proof { assert(open@ == open_after(kinds, index + 1)); } @*/
            if let Some(opener) = opener {
                let closes = matches!(
                    (opener.kind, kind),
                    (TokenKind::LeftBrace, TokenKind::RightBrace)
                        | (TokenKind::LeftBracket, TokenKind::RightBracket)
                        | (TokenKind::LeftParen, TokenKind::RightParen)
                );
                if closes {
                    opener.group.close = Some(index);
                }
            }
            /*@
            proof {
                assert forall|opener: int| 0 <= opener < length implies #[trigger] tokens@[opener].group.close == close_after(old(tokens)@, index + 1, opener) by {
                    assert(was[opener].group.close == close_after(old(tokens)@, index as int, opener));
                    assert(was[opener].kind == kinds[opener]);
                }
            }
            @*/
        }
        /*@
        proof {
            if !is_closing(kinds[index as int]) {
                assert forall|opener: int| 0 <= opener < length implies #[trigger] tokens@[opener].group.close == close_after(old(tokens)@, index + 1, opener) by {
                    assert(tokens@[opener].group.close == was[opener].group.close);
                    assert(was[opener].group.close == close_after(old(tokens)@, index as int, opener));
                }
            }
        }
        @*/
    }
    /*@
    proof {
        assert(kinds_of(tokens@) =~= kinds);
        assert forall|inside: int, close: int| 0 < inside <= close < tokens@.len() && is_opening(tokens@[inside - 1].kind)
            && pairs(tokens@[inside - 1].kind, tokens@[close].kind) && #[trigger] well_bracketed(kinds_of(tokens@), inside, close)
            implies tokens@[inside - 1].group.close == Some(close as usize) by {
            assert(tokens@[inside - 1].kind == old(tokens)@[inside - 1].kind);
            assert(tokens@[close].kind == old(tokens)@[close].kind);
            closed_where_it_pairs(old(tokens)@, inside - 1, close, length as int);
        }
    }
    @*/
}

/*@ } @*/

/// What the parser asks of Rust's strings: see `Spelling`.
pub(crate) struct OfTheFile;
