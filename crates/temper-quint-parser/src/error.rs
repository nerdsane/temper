//! Why a file is refused: one typed reason at one place, holding no text from the file (C-03).

use core::fmt;

use temper_ir::errors::LimitReached;

use crate::lexer::TokenKind;
use crate::syntax::Location;
/*@ use crate::syntax::location_at; @*/

/*@ verus! { @*/

/// A refusal at its first error.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParseError {
    pub location: Location,
    pub kind: ParseErrorKind,
}

impl ParseError {
    /// A refusal at this byte of the file with these bytes.
    pub(crate) fn at(bytes: &[u8], offset: usize, kind: ParseErrorKind) -> Self /*@ named refusal @*/
    /*@ ensures refusal.location == location_at(bytes@, offset as int), refusal.kind == kind, @*/ {
        Self {
            location: Location::at(bytes, offset),
            kind,
        }
    }
}

/// What the parser wanted where it stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wanted {
    /// This token.
    Token(TokenKind),
    /// `module`, at the top of a file.
    Module,
    /// A declaration, or the `}` that ends the module.
    Declaration,
    /// A name.
    Name,
    /// A name or `_`.
    Binder,
    /// A name or `*`.
    NameOrStar,
    /// An expression.
    Expression,
    /// A type.
    Type,
    /// What ends the expression before it, as the place it stands in has it.
    EndOfExpression,
    /// A definition's kind: `val`, `def` and the rest.
    Qualifier,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParseErrorKind {
    /// A character that starts no token.
    UnknownCharacter,
    /// A `"` with no closing `"`.
    UnterminatedString,
    /// Some token stood where the grammar has no place for it.
    Unexpected { found: TokenKind, wanted: Wanted },
    /// `and`, `or`, `iff`, `implies`, `leadsTo`, `match`, `import` or `export` used as a name.
    ReservedName(TokenKind),
    /// `a::b` where only a plain name can stand, such as a record field or a variant label.
    QualifiedWherePlain,
    /// `a = b` in an expression, where `a == b` was probably meant.
    SingleEqualInExpression,
    /// `T(a)` as a type, where `T[a]` was meant.
    ParenthesesOnTypeApplication,
    /// `type t = ...` or `type t`: a type's name starts with a capital.
    LowerCaseTypeName,
    /// `Map[a, b]` as a type, where `a -> b` was meant.
    MapTypeApplication,
    /// A type variable that the type definition's head does not declare.
    UnboundTypeVariable,
    /// A second `...` in one record.
    SecondSpread,
    /// A second field of one name in one record.
    RepeatedField,
    /// Nesting past its limit (C-04).
    TooDeep(LimitReached),
    /// A file with so many readings to try, each ending late, that trying them passed their limit (C-04).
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
