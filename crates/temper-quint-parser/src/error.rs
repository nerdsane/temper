use core::fmt;

use temper_ir::errors::LimitReached;

use crate::lexer::TokenKind;
use crate::syntax::Location;
/*@ use crate::syntax::location_at; @*/

/*@ verus! { @*/

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParseError {
    pub location: Location,
    pub kind: ParseErrorKind,
}

impl ParseError {
    pub(crate) fn at(bytes: &[u8], offset: usize, kind: ParseErrorKind) -> Self /*@ named refusal @*/
    /*@ ensures refusal.location == location_at(bytes@, offset as int), refusal.kind == kind, @*/ {
        Self {
            location: Location::at(bytes, offset),
            kind,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wanted {
    Token(TokenKind),
    Module,
    Declaration,
    Name,
    Binder,
    NameOrStar,
    Expression,
    Type,
    EndOfExpression,
    Qualifier,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParseErrorKind {
    UnknownCharacter,
    UnterminatedString,
    Unexpected { found: TokenKind, wanted: Wanted },
    ReservedName(TokenKind),
    QualifiedWherePlain,
    SingleEqualInExpression,
    ParenthesesOnTypeApplication,
    LowerCaseTypeName,
    MapTypeApplication,
    UnboundTypeVariable,
    SecondSpread,
    RepeatedField,
    TooDeep(LimitReached),
    TooMuchReadingAgain(LimitReached),
}

/*@ } @*/

impl fmt::Display for Wanted {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let wanted = match self {
            Self::Token(kind) => return write!(formatter, "{kind:?}"),
            Self::Module => "module",
            Self::Declaration => "a declaration or a closing brace",
            Self::Name => "a name",
            Self::Binder => "a name or a hole",
            Self::NameOrStar => "a name or a star",
            Self::Expression => "an expression",
            Self::Type => "a type",
            Self::EndOfExpression => "the end of the expression",
            Self::Qualifier => "a definition's kind",
        };
        formatter.write_str(wanted)
    }
}

impl fmt::Display for ParseErrorKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownCharacter => formatter.write_str("a character that starts no token"),
            Self::UnterminatedString => formatter.write_str("a string that never ends"),
            Self::Unexpected { found, wanted } => write!(formatter, "found {found:?}, wanted {wanted}"),
            Self::ReservedName(kind) => write!(formatter, "the reserved word {kind:?} used as a name"),
            Self::QualifiedWherePlain => formatter.write_str("a qualified name where only a plain name can stand"),
            Self::SingleEqualInExpression => formatter.write_str("= in an expression: write =="),
            Self::ParenthesesOnTypeApplication => formatter.write_str("parentheses on a type: write T[a]"),
            Self::LowerCaseTypeName => formatter.write_str("a type's name must start with a capital"),
            Self::MapTypeApplication => formatter.write_str("Map[a, b] as a type: write a -> b"),
            Self::UnboundTypeVariable => formatter.write_str("a type variable its definition does not declare"),
            Self::SecondSpread => formatter.write_str("a second spread in one record"),
            Self::RepeatedField => formatter.write_str("a second field of one name in one record"),
            Self::TooDeep(reached) => write!(
                formatter,
                "nesting past the limit on {}: {} levels",
                reached.resource, reached.limit
            ),
            Self::TooMuchReadingAgain(reached) => write!(
                formatter,
                "too many ways to read this file: past the limit on {}: {}",
                reached.resource, reached.limit
            ),
        }
    }
}

impl fmt::Display for ParseError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "line {}, column {}: {}",
            self.location.line, self.location.column, self.kind
        )
    }
}
