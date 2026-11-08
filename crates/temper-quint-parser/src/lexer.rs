//! From text to tokens, by the same rules as the pinned Quint's lexer.
//!
//! Longest match wins, and the rule named first wins a tie. Doc comments stay as tokens, so one in a
//! place the grammar has none for is refused. A `//` or `/*` comment that never ends is no comment, as
//! in Quint: its `/` reads as an operator, and the grammar refuses what follows. Reading stays in
//! proportion to the file however many such openers it holds: see `Ends`.

use alloc::vec::Vec;

use crate::error::{ParseError, ParseErrorKind};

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
    /// Is the last thing inside it a comma?
    pub trailing_comma: bool,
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

/// Longer spellings before their prefixes.
const PUNCTUATION: &[(&str, TokenKind)] = &[
    ("...", TokenKind::Spread),
    ("::", TokenKind::DoubleColon),
    ("->", TokenKind::Arrow),
    ("=>", TokenKind::FatArrow),
    (">=", TokenKind::GreaterOrEqual),
    ("<=", TokenKind::LessOrEqual),
    ("!=", TokenKind::NotEqual),
    ("==", TokenKind::DoubleEqual),
    ("{", TokenKind::LeftBrace),
    ("}", TokenKind::RightBrace),
    ("[", TokenKind::LeftBracket),
    ("]", TokenKind::RightBracket),
    ("(", TokenKind::LeftParen),
    (")", TokenKind::RightParen),
    (":", TokenKind::Colon),
    (",", TokenKind::Comma),
    (";", TokenKind::Semicolon),
    ("|", TokenKind::Pipe),
    (".", TokenKind::Dot),
    ("^", TokenKind::Caret),
    ("'", TokenKind::Prime),
    ("+", TokenKind::Plus),
    ("-", TokenKind::Minus),
    ("*", TokenKind::Star),
    ("/", TokenKind::Slash),
    ("%", TokenKind::Percent),
    (">", TokenKind::Greater),
    ("<", TokenKind::Less),
    ("=", TokenKind::Equal),
];

/// A word's kind: a keyword's own, or a name by its first letter. `_` alone is a hole, and `_x` is a
/// lower-case name.
fn word_kind(word: &str) -> TokenKind {
    match word {
        "module" => TokenKind::Module,
        "const" => TokenKind::Const,
        "var" => TokenKind::Var,
        "assume" => TokenKind::Assume,
        "val" => TokenKind::Val,
        "pure" => TokenKind::Pure,
        "type" => TokenKind::Type,
        "def" => TokenKind::Def,
        "action" => TokenKind::Action,
        "run" => TokenKind::Run,
        "temporal" => TokenKind::Temporal,
        "nondet" => TokenKind::Nondet,
        "int" => TokenKind::IntType,
        "str" => TokenKind::StrType,
        "bool" => TokenKind::BoolType,
        "all" => TokenKind::All,
        "any" => TokenKind::Any,
        "if" => TokenKind::If,
        "else" => TokenKind::Else,
        "and" => TokenKind::And,
        "or" => TokenKind::Or,
        "iff" => TokenKind::Iff,
        "implies" => TokenKind::Implies,
        "leadsTo" => TokenKind::LeadsTo,
        "match" => TokenKind::Match,
        "Set" => TokenKind::SetWord,
        "List" => TokenKind::ListWord,
        "import" => TokenKind::Import,
        "export" => TokenKind::Export,
        "from" => TokenKind::From,
        "as" => TokenKind::As,
        "true" | "false" => TokenKind::Boolean,
        "_" => TokenKind::Hole,
        _ if word.starts_with(|c: char| c.is_ascii_uppercase()) => TokenKind::UpperName,
        _ => TokenKind::LowerName,
    }
}

/// How many bytes `rest` opens with that are digits, each past the first perhaps after one `_`.
fn digits_with_separators(rest: &str, is_digit: fn(char) -> bool) -> usize {
    let mut length = 0_usize;
    let mut chars = rest.chars();
    while let Some(next) = chars.next() {
        if is_digit(next) {
            length = length.saturating_add(next.len_utf8());
        } else if next == '_' && length > 0 && chars.next().is_some_and(is_digit) {
            length = length.saturating_add("_0".len());
        } else {
            break;
        }
    }
    length
}

/// A decimal integer starting at a digit: `0` stands alone, as `007` is three tokens. A hexadecimal
/// one needs a digit after its `0x`.
fn integer_length(rest: &str) -> usize {
    if let Some(after_mark) = rest.strip_prefix("0x") {
        let digits = digits_with_separators(after_mark, |c| c.is_ascii_hexdigit());
        if digits > 0 {
            return digits.saturating_add("0x".len());
        }
    }
    if rest.starts_with('0') {
        return "0".len();
    }
    digits_with_separators(rest, |c| c.is_ascii_digit())
}

fn is_word_part(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/*@ verus! { @*/

/// Which ends of a comment a search has already found gone from the rest of the file. Each search starts
/// further on than the last, so after one fails no later one can succeed, and without this a file of
/// openers that never close costs the square of its length.
pub(crate) struct Ends {
    no_newline: bool,
    no_block_end: bool,
}

/// What reading a file asks of Rust's strings, which a proof can't read. Nothing here promises anything, so no
/// proof rests on it: what the proofs below say holds whatever these answer.
pub(crate) trait Letters {
    /// The next token's kind and length at this offset, with no kind for what is skipped, or nothing if the
    /// file holds no more there.
    fn next_token_at(
        &self,
        text: &str,
        at: usize,
        ends: &mut Ends,
    ) -> Option<Result<(Option<TokenKind>, usize), ParseErrorKind>>;
    /// A refusal at this byte of the file.
    fn refusal(&self, text: &str, offset: usize, kind: ParseErrorKind) -> ParseError;
}

/*@
/// A file's tokens end with the one that says it has ended.
pub(crate) open spec fn ends_with_its_end(tokens: Seq<Token>) -> bool {
    tokens.len() > 0 && tokens.last().kind == TokenKind::End
}
@*/

/// Reads the whole file, or refuses it at its first character that starts no token. Each token moves on through
/// the file, so this ends, however the letters read.
pub(crate) fn read_tokens<L: Letters>(letters: &L, text: &str) -> Result<Vec<Token>, ParseError> /*@ named read @*/
/*@ ensures read matches Ok(tokens) ==> ends_with_its_end(tokens@), @*/
{
    let mut tokens = Vec::new();
    let mut at = 0_usize;
    let mut ends = Ends {
        no_newline: false,
        no_block_end: false,
    };
    while at < text.len()
    /*@ decreases usize::MAX - at, @*/
    {
        let Some(found) = letters.next_token_at(text, at, &mut ends) else {
            break;
        };
        let (kind, length) = match found {
            Ok(found) => found,
            Err(kind) => return Err(letters.refusal(text, at, kind)),
        };
        if length == 0 || at == usize::MAX {
            return Err(letters.refusal(text, at, ParseErrorKind::UnknownCharacter));
        }
        if let Some(kind) = kind {
            tokens.push(Token {
                kind,
                start: at,
                end: at.saturating_add(length),
                group: Group {
                    close: None,
                    commas: 0,
                    trailing_comma: false,
                },
            });
        }
        at = at.saturating_add(length);
    }
    tokens.push(Token {
        kind: TokenKind::End,
        start: text.len(),
        end: text.len(),
        group: Group {
            close: None,
            commas: 0,
            trailing_comma: false,
        },
    });
    /*@ proof { assert(tokens@.last().kind == TokenKind::End); } @*/
    match_brackets(tokens.as_mut_slice());
    Ok(tokens)
}

/// Finds each opening bracket's close. A bracket of the wrong kind leaves its opener with no close, and
/// the parser refuses the file at that bracket on its own.
fn match_brackets(tokens: &mut [Token])
/*@
    requires
        ends_with_its_end(old(tokens)@),
    ensures
        ends_with_its_end(final(tokens)@),
@*/
{
    let mut open: Vec<usize> = Vec::new();
    let mut before = None;
    let length = tokens.len();
    for index in 0..length
    /*@ invariant ends_with_its_end(tokens@), tokens@.len() == length, @*/
    {
        let kind = match tokens.get(index) {
            Some(token) => token.kind,
            None => TokenKind::End,
        };
        if matches!(
            kind,
            TokenKind::LeftBrace | TokenKind::LeftBracket | TokenKind::LeftParen
        ) {
            open.push(index);
        } else if kind == TokenKind::Comma {
            let opener = match open.last() {
                Some(opener) => tokens.get_mut(*opener),
                None => None,
            };
            if let Some(group) = opener {
                group.group.commas = group.group.commas.saturating_add(1);
            }
        } else if matches!(
            kind,
            TokenKind::RightBrace | TokenKind::RightBracket | TokenKind::RightParen
        ) {
            let opener = match open.pop() {
                Some(opener) => tokens.get_mut(opener),
                None => None,
            };
            if let Some(opener) = opener {
                let closes = matches!(
                    (opener.kind, kind),
                    (TokenKind::LeftBrace, TokenKind::RightBrace)
                        | (TokenKind::LeftBracket, TokenKind::RightBracket)
                        | (TokenKind::LeftParen, TokenKind::RightParen)
                );
                if closes {
                    opener.group.close = Some(index);
                    opener.group.trailing_comma = before == Some(TokenKind::Comma);
                }
            }
        }
        before = Some(kind);
    }
}

/*@ } @*/

/// Where `end` first comes in `rest`, unless it is already known to be gone.
fn search(rest: &str, end: &str, gone: &mut bool) -> Option<usize> {
    if *gone {
        return None;
    }
    let found = rest.find(end);
    *gone = found.is_none();
    found
}

/// The next token's kind and length, with no kind for what is skipped.
fn next_token(rest: &str, ends: &mut Ends) -> Result<(Option<TokenKind>, usize), ParseErrorKind> {
    let Some(first) = rest.chars().next() else {
        return Ok((Some(TokenKind::End), 0));
    };
    if matches!(first, ' ' | '\t' | '\r' | '\n') {
        return Ok((None, first.len_utf8()));
    }
    if first.is_ascii_digit() {
        return Ok((Some(TokenKind::Integer), integer_length(rest)));
    }
    if first.is_ascii_alphabetic() || first == '_' {
        let length = rest.find(|c| !is_word_part(c)).unwrap_or(rest.len());
        let word = rest.get(..length).unwrap_or_default();
        return Ok((Some(word_kind(word)), length));
    }
    if first == '"' {
        let after_quote = rest.get(first.len_utf8()..).unwrap_or_default();
        let Some(inside) = after_quote.find('"') else {
            return Err(ParseErrorKind::UnterminatedString);
        };
        return Ok((Some(TokenKind::Text), inside.saturating_add("\"\"".len())));
    }
    if rest.starts_with("#!") {
        return match line_length(rest, ends) {
            Some(length) => Ok((Some(TokenKind::Hashbang), length)),
            None => Err(ParseErrorKind::UnknownCharacter),
        };
    }
    if rest.starts_with("//")
        && let Some(length) = line_length(rest, ends)
    {
        let kind = rest.starts_with("///").then_some(TokenKind::DocComment);
        return Ok((kind, length));
    }
    if let Some(after_opening) = rest.strip_prefix("/*")
        && let Some(inside) = search(after_opening, "*/", &mut ends.no_block_end)
    {
        return Ok((None, inside.saturating_add("/**/".len())));
    }
    let spelled = PUNCTUATION.iter().find(|(spelling, _)| rest.starts_with(spelling));
    match spelled {
        Some((spelling, kind)) => Ok((Some(*kind), spelling.len())),
        None => Err(ParseErrorKind::UnknownCharacter),
    }
}

/// The length of the first line with its newline, if it has one.
fn line_length(rest: &str, ends: &mut Ends) -> Option<usize> {
    search(rest, "\n", &mut ends.no_newline).map(|newline| newline.saturating_add(1))
}

/// Rust's strings, as `Letters` asks for them.
pub(crate) struct OfTheFile;

impl Letters for OfTheFile {
    fn next_token_at(
        &self,
        text: &str,
        at: usize,
        ends: &mut Ends,
    ) -> Option<Result<(Option<TokenKind>, usize), ParseErrorKind>> {
        let rest = text.get(at..).filter(|rest| !rest.is_empty())?;
        Some(next_token(rest, ends))
    }

    fn refusal(&self, text: &str, offset: usize, kind: ParseErrorKind) -> ParseError {
        ParseError::at(text, offset, kind)
    }
}
