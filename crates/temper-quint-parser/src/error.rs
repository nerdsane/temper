//! Why a file is refused: one typed reason at one place, holding no text from the file (C-03).

use temper_ir::errors::LimitReached;

use crate::lexer::TokenKind;
use crate::syntax::Location;

/*@ verus! { @*/

/// A refusal at its first error.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParseError {
    pub location: Location,
    pub kind: ParseErrorKind,
}

/*@ } @*/

impl ParseError {
    /// A refusal at this byte of the file.
    pub(crate) fn at(text: &str, offset: usize, kind: ParseErrorKind) -> Self {
        Self {
            location: Location::of(text, offset),
            kind,
        }
    }
}

/*@ verus! { @*/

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
