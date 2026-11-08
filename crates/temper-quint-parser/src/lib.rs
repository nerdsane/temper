//! Our own parser for Quint: `parse` takes a file's text to a typed syntax tree, or refuses it at its
//! first error, and no input can make it panic or run past its depth limit (S-IR-01).
//!
//! The tree holds every form Quint's grammar has, so what S-IR-02 refuses is refused from the tree, by
//! name, line and column. Lowering to the IR is `temper-quint`'s. A loader calls this only in admission
//! and the gate; serve never parses a skin. `checks/49-quint-parser` holds it to Quint's own parser.
#![no_std]

extern crate alloc;
/*@ use vstd::prelude::*; @*/

mod error;
mod lexer;
mod parser;
mod syntax;

pub use error::{ParseError, ParseErrorKind, Wanted};
pub use lexer::TokenKind;
pub use parser::parse;
pub use syntax::*;
