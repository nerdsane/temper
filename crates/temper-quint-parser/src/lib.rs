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
