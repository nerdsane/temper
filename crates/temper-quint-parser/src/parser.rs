//! From tokens to the typed syntax tree, reading what the pinned Quint's own parser reads (S-IR-01).
//!
//! It accepts and refuses as Quint's parser does on its first phase, text to tree, which includes the few
//! refusals Quint makes while it builds its tree: `Map[a, b]`, a lower-case type name, an unbound type
//! variable, a repeated record field and a second spread. What names resolve to, what a type means and
//! which of these forms S-IR-02 refuses are for the skin to say, from the tree.
//!
//! One thing takes care. A definition in front of an expression owes a body, and that body can open with
//! a token that could also go on with the definition: in `val x = a [b] c` the `[b]` indexes `a`, but in
//! `val x = a [b]` with nothing after it, `[b]` is the body. Quint looks as far ahead as it needs to, so
//! this parser reads on as if the token went on, keeps each such place as a `candidate` while a body is
//! owed, and when a body turns out to be missing it marks the latest place as an `exit` and reads that one
//! definition again. Each mark goes in once and only the definition holding it is read again, so the
//! work stays in proportion to the file and no input can make it grow past that.
//!
//! Two corners of that are not as Quint reads them, since Quint's prediction weighs readings this does
//! not try, and `checks/49-quint-parser` holds no case of either, nor a file or case with a definition in
//! front of an expression that has no `=`.
//!
//! The first needs only one such definition, whose type ends in `T [b]`, in a file that parses either way
//! at that bracket. Quint takes the bracket as the opening of the body, and this takes it as the type's. So
//! `val x = val y: T [a, b] [c]` is `y: T` with body `[a, b][c]` in Quint and `y: T[a, b]` with body `[c]`
//! here. `val x = def f(a: int): T [b] [c]`, `val x = val y: T -> U [a] [b]`, `val x = val y: T [a] - c` and
//! `val x = val y: T [b] val z = val w: T [b] c`, at its first `[b]`, all part the same way.
//!
//! The second needs a definition in front of an expression and a second one after it that can also be read
//! as owing a body. In `val x = val y = a (b) val z = val w = a (b) and c`, Quint also weighs `and` as a
//! name, and refuses the file for that, where this accepts it.

use alloc::boxed::Box;
use alloc::collections::BTreeSet;
use alloc::vec;
use alloc::vec::Vec;

use temper_ir::errors::LimitReached;
use temper_ir::limits::{Below, DepthLeft, RECURSION};

use crate::error::{ParseError, ParseErrorKind, Wanted};
use crate::lexer::{Group, Letters, OfTheFile, Token, TokenKind, read_tokens};
/*@ use crate::lexer::ends_with_its_end; @*/
use crate::syntax::{
    AnnotatedParameter, ArmPattern, ArmPayload, BinaryOperator, Binder, Declaration, DeclarationKind, Definition,
    Destructuring, DocLine, Export, Expr, ExprKind, IfBranch, Import, Instance, IntegerLiteral, MatchArm, Module, Name,
    OperatorDefinition, Override, Pattern, QualifiedName, Qualifier, Radix, RecordField, Row, RowField, Selection,
    Signature, Span, Spec, StringLiteral, SumVariant, Type, TypeHead, TypeKind,
};

/// Reads one Quint file into its tree, or refuses it at its first error.
pub fn parse(text: &str) -> Result<Spec<'_>, ParseError> {
    parse_with(&OfTheFile, text, DepthLeft::whole(RECURSION))
}

/*@ data { @*/

/// How tightly an operator holds its operands, loosest first. An operator goes on only if it holds at
/// least as tightly as what its expression was asked for.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Binding {
    Any,
    Pair,
    Implies,
    LeadsTo,
    Iff,
    Or,
    And,
    Comparison,
    Sum,
    Product,
    Negation,
    Power,
}

/// The same for the two infix types, both right-associative: `->` holds tighter than `=>`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum TypeBinding {
    Any,
    Operator,
    Function,
}

/*@ } @*/

/*@ verus! { @*/

/// What the parser asks of Rust's strings and orders, which a proof can't read. Nothing here promises anything,
/// so no proof rests on it: this file ends and keeps to its depth whatever these answer.
pub(crate) trait Spelling<'text>: Letters {
    /// These bytes of the file.
    fn slice(&self, text: &'text str, start: usize, end: usize) -> &'text str;
    fn without_newline(&self, line: &'text str) -> &'text str;
    fn starts_lower_case(&self, name: &str) -> bool;
    /// The text between a string's quotes.
    fn inside_quotes(&self, quoted: &'text str) -> &'text str;
    /// A hexadecimal integer's digits, if this is one.
    fn hexadecimal_digits(&self, written: &'text str) -> Option<&'text str>;
    /// What `t._1` means by its name: `_1` to `_99`, with no leading zero.
    fn tuple_item(&self, name: &str) -> Option<u32>;
    fn holds_less(&self, holds: Binding, floor: Binding) -> bool;
    fn type_holds_less(&self, holds: TypeBinding, floor: TypeBinding) -> bool;
    /// Leaves only the candidates before this one.
    fn keep_before(&self, candidates: &mut Vec<usize>, restart: usize);
    fn holds_two(&self, arguments: &[Type<'text>]) -> bool;
}

/// Each infix token: its operator, how tightly it holds, and what its right side is asked for. Each of
/// these is left-associative but `^`.
fn infix(kind: TokenKind) -> Option<(BinaryOperator, Binding, Binding)> {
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
/*@ ensures is_one ==> kind != TokenKind::End, @*/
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
/*@ ensures is_one ==> kind != TokenKind::End, @*/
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
    /// Where a definition's expression could have ended, in order, while it owes a body.
    candidates: Vec<usize>,
    /// The candidates that a missing body showed did end it.
    exits: BTreeSet<usize>,
    /// The type variables the current declaration's types have named.
    type_variables: Vec<Name<'text>>,
    /// All the levels nesting may spend from the top of a declaration.
    top: Below,
    /// How many more times a definition may be read again. Each mark in `exits` goes in once, and there are no
    /// more marks than tokens, so this never runs out.
    readings_left: usize,
}

/*@
impl<'text, S> Parser<'text, S> {
    /// The tokens end with the one that says the file has ended.
    spec fn well(self) -> bool {
        &&& ends_with_its_end(self.tokens@)
        &&& self.tokens@.len() <= usize::MAX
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

/// What every step of the parser keeps: it reads the same tokens, it never goes back past where it was, and a
/// definition's reading again only ever spends.
spec fn goes_on<'text, S>(before: Parser<'text, S>, after: Parser<'text, S>) -> bool {
    &&& after.well()
    &&& after.tokens@ == before.tokens@
    &&& after.position >= before.position
    &&& after.readings_left <= before.readings_left
}

/// It took a token that was there.
spec fn moved_past<'text, S>(before: Parser<'text, S>, after: Parser<'text, S>) -> bool {
    &&& before.position < before.tokens@.len()
    &&& after.position > before.position
}
@*/

fn parse_with<'text, S: Spelling<'text>>(
    spelling: &'text S,
    text: &'text str,
    top: Below,
) -> Result<Spec<'text>, ParseError> {
    let tokens = read_tokens(spelling, text)?;
    let readings_left = tokens.len();
    let parser = Parser {
        spelling,
        text,
        tokens,
        position: 0,
        candidates: Vec::new(),
        exits: BTreeSet::new(),
        type_variables: Vec::new(),
        top,
        readings_left,
    };
    parser.spec()
}

impl<'text, S: Spelling<'text>> Parser<'text, S> {
    // ---- reading tokens ----

    fn token_at(&self, index: usize) -> Token /*@ named token @*/
    /*@
        requires
            self.well(),
        ensures
            token.kind == self.kind_of(index as int),
    @*/ {
        match self.tokens.get(index) {
            Some(token) => *token,
            None => {
                let end = self.text.len();
                Token {
                    kind: TokenKind::End,
                    start: end,
                    end,
                    group: Group {
                        close: None,
                        commas: 0,
                        trailing_comma: false,
                    },
                }
            }
        }
    }

    fn kind_at(&self, index: usize) -> TokenKind /*@ named kind @*/
    /*@
        requires
            self.well(),
        ensures
            kind == self.kind_of(index as int),
    @*/ {
        self.token_at(index).kind
    }

    fn token(&self) -> Token /*@ named token @*/
    /*@
        requires
            self.well(),
        ensures
            token.kind == self.here(),
    @*/ {
        self.token_at(self.position)
    }

    fn kind(&self) -> TokenKind /*@ named kind @*/
    /*@
        requires
            self.well(),
        ensures
            kind == self.here(),
    @*/ {
        self.token().kind
    }

    fn next_kind(&self) -> TokenKind /*@ requires self.well(), @*/ {
        self.kind_at(after(self.position))
    }

    fn advance(&mut self)
    /*@
        requires
            old(self).well(),
        ensures
            goes_on(*old(self), *final(self)),
            old(self).position < old(self).tokens@.len() ==> moved_past(*old(self), *final(self)),
            old(self).position < old(self).tokens@.len() ==> final(self).position == old(self).position + 1,
            final(self).readings_left == old(self).readings_left,
    @*/
    {
        self.position = after(self.position);
    }

    fn accept(&mut self, kind: TokenKind) -> bool /*@ named found @*/
    /*@
        requires
            old(self).well(),
        ensures
            goes_on(*old(self), *final(self)),
            found == (old(self).here() == kind),
            found && kind != TokenKind::End ==> moved_past(*old(self), *final(self)),
            !found ==> final(self).position == old(self).position,
    @*/ {
        let found = self.kind() == kind;
        if found {
            self.advance();
        }
        found
    }

    fn require(&mut self, kind: TokenKind) -> Result<Token, ParseError> /*@ named token @*/
    /*@
        requires
            old(self).well(),
        ensures
            goes_on(*old(self), *final(self)),
            token is Ok && kind != TokenKind::End ==> moved_past(*old(self), *final(self)),
    @*/ {
        let token = self.token();
        if token.kind != kind {
            return Err(self.unexpected(Wanted::Token(kind)));
        }
        self.advance();
        Ok(token)
    }

    fn fail_at(&self, offset: usize, kind: ParseErrorKind) -> ParseError {
        self.spelling.refusal(self.text, offset, kind)
    }

    fn fail(&self, kind: ParseErrorKind) -> ParseError /*@ requires self.well(), @*/ {
        self.fail_at(self.token().start, kind)
    }

    fn unexpected(&self, wanted: Wanted) -> ParseError /*@ requires self.well(), @*/ {
        self.fail(ParseErrorKind::Unexpected {
            found: self.kind(),
            wanted,
        })
    }

    /// Quint's grammar lets a call, a list and an operator type's arguments hold only a comma: `f(,)`.
    /// Does this close the brackets, with or without that comma?
    fn accept_empty(&mut self, close: TokenKind) -> bool
/*@ requires old(self).well(), ensures goes_on(*old(self), *final(self)), @*/ {
        if self.kind() == TokenKind::Comma && self.next_kind() == close {
            self.advance();
        }
        self.accept(close)
    }

    fn too_deep(&self, reached: LimitReached) -> ParseError /*@ requires self.well(), @*/ {
        self.fail(ParseErrorKind::TooDeep(reached))
    }

    fn text_of(&self, token: Token) -> &'text str {
        self.spelling.slice(self.text, token.start, token.end)
    }

    /// From this offset to the end of the last token read.
    fn span_from(&self, start: usize) -> Span /*@ requires self.well(), @*/ {
        let end = match self.position.checked_sub(1) {
            Some(last) => self.token_at(last).end,
            None => start,
        };
        Span { start, end }
    }

    /// Items with commas between them up to `close`, which is taken too. There is at least one, and a
    /// comma after the last only if `trailing` says so.
    fn items_until<T, I: FnMut(&mut Self) -> Result<T, ParseError>>(
        &mut self,
        close: TokenKind,
        trailing: bool,
        mut item: I,
    ) -> Result<Vec<T>, ParseError> /*@ named items @*/
    /*@
        requires
            old(self).well(),
            forall|parser: &mut Self| (*parser).well() ==> item.requires((parser,)),
            forall|parser: &mut Self, out: Result<T, ParseError>|
                item.ensures((parser,), out) ==> goes_on(*parser, *final(parser)),
        ensures
            goes_on(*old(self), *final(self)),
    @*/ {
        let mut items = Vec::new();
        loop
        /*@
            invariant
                goes_on(*old(self), *self),
                forall|parser: &mut Self| (*parser).well() ==> item.requires((parser,)),
                forall|parser: &mut Self, out: Result<T, ParseError>|
                    item.ensures((parser,), out) ==> goes_on(*parser, *final(parser)),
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

    fn name_of(&self, token: Token) -> Name<'text> {
        Name {
            text: self.text_of(token),
            span: Span {
                start: token.start,
                end: token.end,
            },
        }
    }

    fn identifier(&mut self) -> Result<Name<'text>, ParseError>
/*@ requires old(self).well(), ensures goes_on(*old(self), *final(self)), @*/ {
        let token = self.token();
        if is_reserved(token.kind) {
            return Err(self.fail(ParseErrorKind::ReservedName(token.kind)));
        }
        if !is_name(token.kind) {
            return Err(self.unexpected(Wanted::Name));
        }
        self.advance();
        Ok(self.name_of(token))
    }

    fn qualified_name(&mut self) -> Result<QualifiedName<'text>, ParseError>
/*@ requires old(self).well(), ensures goes_on(*old(self), *final(self)), @*/ {
        let first = self.identifier()?;
        let mut rest = Vec::new();
        loop
        /*@
            invariant
                goes_on(*old(self), *self),
            ensures
                goes_on(*old(self), *self),
            decreases
                self.left(),
        @*/
        {
            if !self.accept(TokenKind::DoubleColon) {
                break;
            }
            rest.push(self.identifier()?);
        }
        Ok(QualifiedName { first, rest })
    }

    /// A name that can't take a qualifier: a field, a variant label.
    fn plain_name(&mut self) -> Result<Name<'text>, ParseError>
/*@ requires old(self).well(), ensures goes_on(*old(self), *final(self)), @*/ {
        let name = self.qualified_name()?;
        match name.as_plain() {
            Some(plain) => Ok(*plain),
            None => Err(self.fail_at(name.first.span.start, ParseErrorKind::QualifiedWherePlain)),
        }
    }

    /// A name, or `and`, `or`, `iff`, `implies` or `leadsTo` taken as one: what a definition or a call can
    /// name, and what can follow a dot.
    fn operator_name(&mut self) -> Result<QualifiedName<'text>, ParseError>
/*@ requires old(self).well(), ensures goes_on(*old(self), *final(self)), @*/ {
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

    fn binder(&mut self) -> Result<Binder<'text>, ParseError>
/*@ requires old(self).well(), ensures goes_on(*old(self), *final(self)), @*/ {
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
    fn holds_only_binders(&self, open: usize) -> bool /*@ requires self.well(), @*/ {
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

    fn spec(mut self) -> Result<Spec<'text>, ParseError>
/*@ requires self.well(), @*/ {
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
                self.well(),
            ensures
                self.well(),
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
/*@ requires old(self).well(), ensures goes_on(*old(self), *final(self)), @*/ {
        let mut docs = Vec::new();
        while self.kind() == TokenKind::DocComment
        /*@
            invariant
                goes_on(*old(self), *self),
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

    fn module(&mut self) -> Result<Module<'text>, ParseError> /*@ named module @*/
    /*@
        requires
            old(self).well(),
        ensures
            goes_on(*old(self), *final(self)),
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
        loop
        /*@
            invariant
                goes_on(*old(self), *self),
                moved_past(*old(self), *self),
            ensures
                goes_on(*old(self), *self),
                moved_past(*old(self), *self),
            decreases
                self.left(),
        @*/
        {
            if self.accept(TokenKind::RightBrace) {
                break;
            }
            declarations.push(self.declaration()?);
        }
        Ok(Module {
            docs,
            name,
            declarations,
            span: self.span_from(start),
        })
    }

    fn declaration(&mut self) -> Result<Declaration<'text>, ParseError> /*@ named declared @*/
    /*@
        requires
            old(self).well(),
        ensures
            goes_on(*old(self), *final(self)),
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
            let condition = self.expression(Binding::Any, false, depth)?;
            DeclarationKind::Assumption { name, condition }
        } else if here == TokenKind::Type {
            self.type_definition()?
        } else if here == TokenKind::Import {
            self.import()?
        } else if here == TokenKind::Export {
            self.export()?
        } else if starts_definition(here) {
            DeclarationKind::Definition(self.definition(false, depth)?)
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

    fn source(&mut self) -> Result<Option<StringLiteral<'text>>, ParseError>
/*@ requires old(self).well(), ensures goes_on(*old(self), *final(self)), @*/ {
        if !self.accept(TokenKind::From) {
            return Ok(None);
        }
        let token = self.require(TokenKind::Text)?;
        Ok(Some(self.string_literal(token)))
    }

    /// `.x`, `.*` or `as n`, if any.
    fn selection(&mut self) -> Result<Selection<'text>, ParseError>
/*@ requires old(self).well(), ensures goes_on(*old(self), *final(self)), @*/ {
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

    fn import(&mut self) -> Result<DeclarationKind<'text>, ParseError> /*@ named imported @*/
    /*@
        requires
            old(self).well(),
        ensures
            goes_on(*old(self), *final(self)),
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
                |parser: &mut Self| -> Result<Override<'text>, ParseError> /*@ named out @*/
                /*@ requires old(parser).well(), ensures goes_on(*old(parser), *final(parser)), @*/
                {
                    let name = parser.qualified_name()?;
                    parser.require(TokenKind::Equal)?;
                    let value = parser.expression(Binding::Any, false, below.child())?;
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

    fn export(&mut self) -> Result<DeclarationKind<'text>, ParseError> /*@ named exported @*/
    /*@
        requires
            old(self).well(),
        ensures
            goes_on(*old(self), *final(self)),
            exported is Ok ==> moved_past(*old(self), *final(self)),
    @*/ {
        self.require(TokenKind::Export)?;
        let module = self.qualified_name()?;
        let selection = self.selection()?;
        Ok(DeclarationKind::Export(Export { module, selection }))
    }

    // ---- type definitions ----

    /// The rules Quint holds a type definition to while it builds its tree.
    fn refuse_lower_case_type_name(&self, name: &QualifiedName<'text>) -> Result<(), ParseError> {
        let last = name.last();
        if self.spelling.starts_lower_case(last.text) {
            return Err(self.fail_at(last.span.start, ParseErrorKind::LowerCaseTypeName));
        }
        Ok(())
    }

    fn refuse_unbound_type_variables(&self, head: &TypeHead<'text>) -> Result<(), ParseError> {
        for variable in self.type_variables.iter() {
            let mut is_declared = false;
            for name in head.parameters.iter() {
                if name.text == variable.text {
                    is_declared = true;
                }
            }
            if !is_declared {
                return Err(self.fail_at(variable.span.start, ParseErrorKind::UnboundTypeVariable));
            }
        }
        Ok(())
    }

    fn type_definition(&mut self) -> Result<DeclarationKind<'text>, ParseError> /*@ named defined @*/
    /*@
        requires
            old(self).well(),
        ensures
            goes_on(*old(self), *final(self)),
            defined is Ok ==> moved_past(*old(self), *final(self)),
    @*/ {
        self.require(TokenKind::Type)?;
        let name = self.qualified_name()?;
        if !matches!(self.kind(), TokenKind::Equal | TokenKind::LeftBracket) {
            self.refuse_lower_case_type_name(&name)?;
            return Ok(DeclarationKind::AbstractType { name });
        }
        let mut parameters = Vec::new();
        if self.accept(TokenKind::LeftBracket) {
            parameters = self.items_until(
                TokenKind::RightBracket,
                false,
                |parser: &mut Self| -> Result<Name<'text>, ParseError> /*@ named out @*/
                /*@ requires old(parser).well(), ensures goes_on(*old(parser), *final(parser)), @*/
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
                    goes_on(*old(self), *self),
                    moved_past(*old(self), *self),
                ensures
                    goes_on(*old(self), *self),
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
            self.refuse_unbound_type_variables(&head)?;
            return Ok(DeclarationKind::SumType { head, variants });
        }
        if name_end.is_some() && ends_declaration(after_name) {
            let target = self.plain_name()?;
            return Ok(DeclarationKind::BareTypeName { head, target });
        }
        let aliased = self.type_expression(TypeBinding::Any, false, self.top.child())?;
        self.refuse_lower_case_type_name(&head.name)?;
        self.refuse_unbound_type_variables(&head)?;
        Ok(DeclarationKind::TypeAlias { head, aliased })
    }

    // ---- types ----

    /// One type. A chain of `->` and `=>` spends a level per link, so the tree stays shallow. `tail` says
    /// the type ends a definition with no `=` that owes a body, so the body could open right after it.
    fn type_expression(&mut self, floor: TypeBinding, tail: bool, depth: DepthLeft) -> Result<Type<'text>, ParseError>
/*@
        requires
            old(self).well(),
        ensures
            goes_on(*old(self), *final(self)),
        decreases
            depth.levels(), 0nat,
    @*/ {
        /*@ let ghost levels = depth.levels(); @*/
        let below = match depth.deeper() {
            Ok(below) => below,
            Err(reached) => return Err(self.too_deep(reached)),
        };
        let start = self.token().start;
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
            let any_type = |parser: &mut Self| -> Result<Type<'text>, ParseError> /*@ named out @*/
            /*@ requires old(parser).well(), ensures goes_on(*old(parser), *final(parser)), @*/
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
                        goes_on(*old(self), *self),
                        below.levels() + 1 == levels,
                        levels == depth.levels(),
                    ensures
                        goes_on(*old(self), *self),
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
            if self.kind() == TokenKind::LeftParen && !tail {
                return Err(self.fail(ParseErrorKind::ParenthesesOnTypeApplication));
            }
            let open = self.position;
            let arguments = if self.kind() == TokenKind::LeftBracket {
                self.type_arguments(open, tail, below.child())
            } else {
                Ok(None)
            };
            match arguments? {
                Some(mut arguments) => {
                    let is_map = match name.as_plain() {
                        Some(plain) => plain.text == "Map",
                        None => false,
                    };
                    if is_map && self.spelling.holds_two(arguments.as_slice()) {
                        return Err(self.fail_at(start, ParseErrorKind::MapTypeApplication));
                    }
                    let holds_one = matches!(token.kind, TokenKind::SetWord | TokenKind::ListWord)
                        && name.as_plain().is_some()
                        && arguments.len() == 1;
                    let element = if holds_one { arguments.pop() } else { None };
                    match element {
                        Some(element) => {
                            if token.kind == TokenKind::SetWord {
                                TypeKind::Set(Box::new(element))
                            } else {
                                TypeKind::List(Box::new(element))
                            }
                        }
                        None => TypeKind::Application {
                            constructor: name,
                            arguments,
                        },
                    }
                }
                None => {
                    let variable = if token.kind == TokenKind::LowerName {
                        name.as_plain().copied()
                    } else {
                        None
                    };
                    match variable {
                        Some(variable) => {
                            self.type_variables.push(variable);
                            TypeKind::Variable(variable)
                        }
                        None => TypeKind::Named(name),
                    }
                }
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
                goes_on(*old(self), *self),
                spine.levels() < levels,
                levels == depth.levels(),
            ensures
                goes_on(*old(self), *self),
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
            if self.spelling.type_holds_less(holds, floor) {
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

    /// `[a, b]` after a type's name, taken, or `None` if a body owed after the type opens here instead.
    /// While one is owed, what can't be read as types is that body, and a missing body shows it later.
    fn type_arguments(
        &mut self,
        open: usize,
        tail: bool,
        depth: DepthLeft,
    ) -> Result<Option<Vec<Type<'text>>>, ParseError>
/*@
        requires
            old(self).well(),
            open == old(self).position,
        ensures
            goes_on(*old(self), *final(self)),
        decreases
            depth.levels(), 0nat,
    @*/ {
        let below = match depth.deeper() {
            Ok(below) => below,
            Err(reached) => return Err(self.too_deep(reached)),
        };
        if tail && self.exits.contains(&open) {
            return Ok(None);
        }
        let variables_before = self.type_variables.len();
        self.advance();
        let arguments = self.items_until(
            TokenKind::RightBracket,
            false,
            |parser: &mut Self| -> Result<Type<'text>, ParseError> /*@ named out @*/
            /*@ requires old(parser).well(), ensures goes_on(*old(parser), *final(parser)), @*/
            {
                parser.type_expression(TypeBinding::Any, false, below.child())
            },
        );
        match arguments {
            Ok(arguments) => {
                if tail {
                    self.candidates.push(open);
                }
                Ok(Some(arguments))
            }
            Err(error) => {
                if tail {
                    self.position = open;
                    self.type_variables.truncate(variables_before);
                    Ok(None)
                } else {
                    Err(error)
                }
            }
        }
    }

    fn row_variable(&mut self) -> Result<Name<'text>, ParseError>
/*@ requires old(self).well(), ensures goes_on(*old(self), *final(self)), @*/ {
        let variable = self.identifier()?;
        self.type_variables.push(variable);
        Ok(variable)
    }

    // ---- definitions ----

    /// One definition. At the top of a module it owes nothing after it. In front of an expression it owes
    /// a body, so its own expression could end wherever that body could start.
    fn definition(&mut self, owes_body: bool, depth: DepthLeft) -> Result<Definition<'text>, ParseError> /*@ named defined @*/
    /*@
        requires
            old(self).well(),
        ensures
            goes_on(*old(self), *final(self)),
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
            let value = self.expression(Binding::Any, owes_body, below.child())?;
            self.accept(TokenKind::Semicolon);
            return Ok(Definition::Destructuring(Destructuring {
                pure: qualifier == Qualifier::PureVal,
                pattern,
                value,
                span: self.span_from(start),
            }));
        }
        let name = self.operator_name()?;
        let signature = self.signature(owes_body, &below)?;
        let mut body = None;
        if self.accept(TokenKind::Equal) {
            body = Some(self.expression(Binding::Any, owes_body, below.child())?);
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

    fn qualifier(&mut self) -> Result<Qualifier, ParseError> /*@ named qualifier @*/
    /*@
        requires
            old(self).well(),
        ensures
            goes_on(*old(self), *final(self)),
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

    fn pattern(&mut self) -> Result<Pattern<'text>, ParseError>
/*@ requires old(self).well(), ensures goes_on(*old(self), *final(self)), @*/ {
        if self.accept(TokenKind::LeftBrace) {
            let names = self.items_until(
                TokenKind::RightBrace,
                false,
                |parser: &mut Self| -> Result<Name<'text>, ParseError> /*@ named out @*/
                /*@ requires old(parser).well(), ensures goes_on(*old(parser), *final(parser)), @*/
                {
                    parser.plain_name()
                },
            )?;
            return Ok(Pattern::Record(names));
        }
        self.require(TokenKind::LeftParen)?;
        let binders = self.binders_until_close()?;
        if binders.len() == 1 {
            return Err(self.fail_at(
                self.token_at(self.position.saturating_sub(1)).start,
                ParseErrorKind::Unexpected {
                    found: TokenKind::RightParen,
                    wanted: Wanted::Token(TokenKind::Comma),
                },
            ));
        }
        Ok(Pattern::Tuple(binders))
    }

    /// Binders with commas between them, up to a parenthesis, which is taken too.
    fn binders_until_close(&mut self) -> Result<Vec<Binder<'text>>, ParseError>
/*@ requires old(self).well(), ensures goes_on(*old(self), *final(self)), @*/ {
        self.items_until(
            TokenKind::RightParen,
            false,
            |parser: &mut Self| -> Result<Binder<'text>, ParseError> /*@ named out @*/
            /*@ requires old(parser).well(), ensures goes_on(*old(parser), *final(parser)), @*/
            {
                parser.binder()
            },
        )
    }

    fn parameter_shape(&self, open: usize) -> ParameterShape /*@ requires self.well(), @*/ {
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
    /// at all: in `val x (y)` it can be the body of `x`, a definition with no `=`. Quint counts that reading
    /// even before an `=`, where it ends in a refusal for writing `(y) = 1`, so this does too.
    fn signature(&mut self, owes_body: bool, below: &Below) -> Result<Signature<'text>, ParseError>
/*@
        requires
            old(self).well(),
        ensures
            goes_on(*old(self), *final(self)),
        decreases
            below.levels(), 2nat,
    @*/ {
        let open = self.position;
        let mut parameters = Vec::new();
        if self.kind() == TokenKind::LeftParen {
            let shape = self.parameter_shape(open);
            let group = self.token().group;
            let after_close = match group.close {
                Some(close) => self.kind_at(after(close)),
                None => TokenKind::End,
            };
            let reads_as_expression = group.commas != 1 || !group.trailing_comma;
            let could_be_body =
                shape == ParameterShape::Plain && owes_body && after_close != TokenKind::Colon && reads_as_expression;
            if shape == ParameterShape::Annotated {
                return self.annotated_signature(owes_body, below);
            }
            let is_exit = could_be_body && self.exits.contains(&open);
            if shape == ParameterShape::Plain && !is_exit {
                if could_be_body {
                    self.candidates.push(open);
                }
                self.advance();
                if !self.accept(TokenKind::RightParen) {
                    parameters = self.items_until(
                        TokenKind::RightParen,
                        true,
                        |parser: &mut Self| -> Result<Binder<'text>, ParseError> /*@ named out @*/
                        /*@ requires old(parser).well(), ensures goes_on(*old(parser), *final(parser)), @*/
                        {
                            parser.binder()
                        },
                    )?;
                }
            }
        }
        let mut annotation = None;
        if self.accept(TokenKind::Colon) {
            annotation = Some(self.type_expression(TypeBinding::Any, owes_body, below.child())?);
        }
        Ok(Signature::Plain { parameters, annotation })
    }

    fn annotated_signature(&mut self, owes_body: bool, below: &Below) -> Result<Signature<'text>, ParseError>
/*@
        requires
            old(self).well(),
        ensures
            goes_on(*old(self), *final(self)),
        decreases
            below.levels(), 1nat,
    @*/ {
        self.require(TokenKind::LeftParen)?;
        let parameters = self.items_until(
            TokenKind::RightParen,
            true,
            |parser: &mut Self| -> Result<AnnotatedParameter<'text>, ParseError> /*@ named out @*/
            /*@ requires old(parser).well(), ensures goes_on(*old(parser), *final(parser)), @*/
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

    /// Can the token here start a body? Quint reads `{ |` and `{}` as no expression at all.
    fn at_expression(&self) -> bool /*@ requires self.well(), @*/ {
        let kind = self.kind();
        let next = self.next_kind();
        if matches!(kind, TokenKind::LeftBrace) {
            return !matches!(next, TokenKind::Pipe | TokenKind::RightBrace);
        }
        if matches!(kind, TokenKind::And | TokenKind::Or) {
            return matches!(next, TokenKind::LeftBrace | TokenKind::LeftParen);
        }
        if matches!(kind, TokenKind::Iff | TokenKind::Implies | TokenKind::LeadsTo) {
            return next == TokenKind::LeftParen;
        }
        if matches!(kind, TokenKind::All | TokenKind::Any) {
            return next == TokenKind::LeftBrace;
        }
        if kind == TokenKind::Hole {
            return next == TokenKind::FatArrow;
        }
        is_name(kind)
            || matches!(
                kind,
                TokenKind::Integer
                    | TokenKind::Boolean
                    | TokenKind::Text
                    | TokenKind::Minus
                    | TokenKind::LeftParen
                    | TokenKind::LeftBracket
                    | TokenKind::If
                    | TokenKind::Match
            )
    }

    /// Definitions and then the body they owe, however many: `val a = 1 val b = 2 a + b`. See the top of
    /// this file for what happens when a body is missing.
    fn definitions_then_body(&mut self, tail: bool, depth: DepthLeft) -> Result<ExprKind<'text>, ParseError>
/*@
        requires
            old(self).well(),
        ensures
            goes_on(*old(self), *final(self)),
        decreases
            depth.levels(), 0nat,
    @*/ {
        /*@ let ghost levels = depth.levels(); @*/
        let below = match depth.deeper() {
            Ok(below) => below,
            Err(reached) => return Err(self.too_deep(reached)),
        };
        let entered_at = self.position;
        let candidates_before = self.candidates.len();
        let mut definitions = Vec::new();
        let mut starts: Vec<usize> = Vec::new();
        loop
        /*@
            invariant
                goes_on(*old(self), *self),
                entered_at == old(self).position,
                below.levels() + 1 == levels,
                levels == depth.levels(),
                forall|at: int| 0 <= at < starts@.len() ==> starts@[at] >= entered_at,
            ensures
                goes_on(*old(self), *self),
            decreases
                self.readings_left, self.left(),
        @*/
        {
            starts.push(self.position);
            definitions.push(self.definition(true, below.child())?);
            if starts_definition(self.kind()) {
                continue;
            }
            if self.at_expression() {
                break;
            }
            let latest = match self.candidates.len().checked_sub(1) {
                Some(last) if last >= candidates_before => self.candidates.get(last).copied(),
                _ => None,
            };
            let Some(candidate) = latest else {
                return Err(self.unexpected(Wanted::Expression));
            };
            let Some(readings_left) = self.readings_left.checked_sub(1) else {
                return Err(self.unexpected(Wanted::Expression));
            };
            self.readings_left = readings_left;
            self.exits.insert(candidate);
            let mut holding = 0_usize;
            for place in 0..starts.len() {
                let reaches_it = match starts.get(place) {
                    Some(start) => *start <= candidate,
                    None => false,
                };
                if reaches_it {
                    holding = place;
                }
            }
            let restart = match starts.get(holding) {
                Some(start) => *start,
                None => entered_at,
            };
            starts.truncate(holding);
            definitions.truncate(holding);
            self.spelling.keep_before(&mut self.candidates, restart);
            self.position = restart;
        }
        let body = Box::new(self.expression(Binding::Any, tail, below.child())?);
        if !tail {
            self.candidates.truncate(candidates_before);
        }
        Ok(ExprKind::Let { definitions, body })
    }

    /// Does `open`, a parenthesis after a name, hold a call's arguments? Not if `=>` follows it, or if
    /// a missing body has shown it to be that body. While a body is owed it could be that body, unless
    /// it is `(,)` or `(a,)`, which only a call can hold.
    fn call_fits(&mut self, open: usize, tail: bool) -> bool
/*@ requires old(self).well(), ensures goes_on(*old(self), *final(self)), @*/ {
        let group = self.token_at(open).group;
        let Some(close) = group.close else {
            return true;
        };
        if self.kind_at(after(close)) == TokenKind::FatArrow {
            return false;
        }
        if tail {
            if self.exits.contains(&open) {
                return false;
            }
            if group.commas != 1 || !group.trailing_comma {
                self.candidates.push(open);
            }
        }
        true
    }

    /// Does `{` at this token open a record?
    fn opens_record(&self, open: usize) -> bool /*@ requires self.well(), @*/ {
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

    /// May this infix operator take what follows it? The operators that can also start an expression
    /// are the ones to ask about: `a - b`, `a and { b }` and `a and (b)` read as a body while one is owed.
    fn infix_goes_on(&mut self, at: usize, kind: TokenKind, tail: bool) -> bool
/*@ requires old(self).well(), ensures goes_on(*old(self), *final(self)), @*/ {
        let next = after(at);
        let opened = self.token_at(next).group;
        let could_be_body = match (kind, self.kind_at(next)) {
            (TokenKind::Minus, _) => true,
            (TokenKind::And | TokenKind::Or, TokenKind::LeftBrace) => {
                if self.opens_record(next) {
                    false
                } else if opened.commas > 0 {
                    return false;
                } else {
                    self.kind_at(after(next)) != TokenKind::RightBrace
                }
            }
            (
                TokenKind::And | TokenKind::Or | TokenKind::Iff | TokenKind::Implies | TokenKind::LeadsTo,
                TokenKind::LeftParen,
            ) => {
                if opened.commas == 1 && opened.trailing_comma {
                    return false;
                }
                let lambda_follows = match opened.close {
                    Some(close) => self.kind_at(after(close)) == TokenKind::FatArrow,
                    None => false,
                };
                !lambda_follows
            }
            _ => false,
        };
        if tail && could_be_body {
            self.candidates.push(at);
        }
        true
    }

    /// One expression, and the operators that go on from it as far as `floor` lets them. `tail` says a
    /// definition in front of this expression owes a body, and nothing has to come between the end of
    /// this expression and that body. A chain such as `a.b.c` spends a level per link, so the tree stays
    /// shallow.
    fn expression(&mut self, floor: Binding, tail: bool, depth: DepthLeft) -> Result<Expr<'text>, ParseError>
/*@
        requires
            old(self).well(),
        ensures
            goes_on(*old(self), *final(self)),
        decreases
            depth.levels(), 0nat,
    @*/ {
        /*@ let ghost levels = depth.levels(); @*/
        let below = match depth.deeper() {
            Ok(below) => below,
            Err(reached) => return Err(self.too_deep(reached)),
        };
        let start = self.token().start;
        let kind = self.primary(tail, below.child())?;
        let mut left = Expr {
            kind,
            span: self.span_from(start),
        };
        let mut spine = below;
        loop
        /*@
            invariant
                goes_on(*old(self), *self),
                spine.levels() < levels,
                levels == depth.levels(),
            ensures
                goes_on(*old(self), *self),
            decreases
                spine.levels(),
        @*/
        {
            let at = self.position;
            if tail && self.exits.contains(&at) {
                break;
            }
            let here = self.kind();
            let kind = if here == TokenKind::Dot {
                self.advance();
                let name = self.operator_name()?;
                let open = self.position;
                let has_arguments = self.kind() == TokenKind::LeftParen
                    && !self.token().group.trailing_comma
                    && self.call_fits(open, tail);
                if has_arguments {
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
                        Some(plain) => self.spelling.tuple_item(plain.text),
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
                if group.commas > 0 || is_empty {
                    break;
                }
                if tail {
                    self.candidates.push(at);
                }
                self.advance();
                let index = self.expression(Binding::Any, false, spine.child())?;
                self.require(TokenKind::RightBracket)?;
                ExprKind::Index {
                    list: Box::new(left),
                    index: Box::new(index),
                }
            } else if here == TokenKind::Equal {
                return Err(self.fail(ParseErrorKind::SingleEqualInExpression));
            } else {
                let Some((operator, holds, right_floor)) = infix(here) else {
                    break;
                };
                if self.spelling.holds_less(holds, floor) || !self.infix_goes_on(at, here, tail) {
                    break;
                }
                self.advance();
                let right = self.expression(right_floor, tail, spine.child())?;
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
    fn method_arguments(&mut self, depth: DepthLeft) -> Result<Vec<Expr<'text>>, ParseError>
/*@
        requires
            old(self).well(),
        ensures
            goes_on(*old(self), *final(self)),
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
            |parser: &mut Self| -> Result<Expr<'text>, ParseError> /*@ named out @*/
            /*@ requires old(parser).well(), ensures goes_on(*old(parser), *final(parser)), @*/
            {
                parser.expression(Binding::Any, false, below.child())
            },
        )
    }

    fn string_literal(&self, token: Token) -> StringLiteral<'text> {
        StringLiteral {
            text: self.spelling.inside_quotes(self.text_of(token)),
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
    fn lambda_body(&mut self, tail: bool, depth: DepthLeft) -> Result<Box<Expr<'text>>, ParseError>
/*@
        requires
            old(self).well(),
        ensures
            goes_on(*old(self), *final(self)),
        decreases
            depth.levels(), 0nat,
    @*/ {
        let below = match depth.deeper() {
            Ok(below) => below,
            Err(reached) => return Err(self.too_deep(reached)),
        };
        self.require(TokenKind::FatArrow)?;
        Ok(Box::new(self.expression(Binding::Any, tail, below.child())?))
    }

    /// The expression that starts here, before any operator goes on from it.
    fn primary(&mut self, tail: bool, depth: DepthLeft) -> Result<ExprKind<'text>, ParseError>
/*@
        requires
            old(self).well(),
        ensures
            goes_on(*old(self), *final(self)),
        decreases
            depth.levels(), 0nat,
    @*/ {
        /*@ let ghost levels = depth.levels(); @*/
        let below = match depth.deeper() {
            Ok(below) => below,
            Err(reached) => return Err(self.too_deep(reached)),
        };
        let token = self.token();
        let any_expression = |parser: &mut Self| -> Result<Expr<'text>, ParseError> /*@ named out @*/
        /*@ requires old(parser).well(), ensures goes_on(*old(parser), *final(parser)), @*/
        {
            parser.expression(Binding::Any, false, below.child())
        };
        let here = token.kind;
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
            let operand = self.expression(Binding::Negation, tail, below.child())?;
            Ok(ExprKind::Negate(Box::new(operand)))
        } else if matches!(here, TokenKind::All | TokenKind::Any) {
            self.advance();
            self.require(TokenKind::LeftBrace)?;
            let items = self.items_until(TokenKind::RightBrace, true, any_expression)?;
            Ok(if token.kind == TokenKind::All {
                ExprKind::All(items)
            } else {
                ExprKind::Any(items)
            })
        } else if matches!(here, TokenKind::And | TokenKind::Or) && self.next_kind() == TokenKind::LeftBrace {
            self.advance();
            self.advance();
            let items = self.items_until(TokenKind::RightBrace, true, any_expression)?;
            Ok(if token.kind == TokenKind::And {
                ExprKind::AndBlock(items)
            } else {
                ExprKind::OrBlock(items)
            })
        } else if matches!(
            here,
            TokenKind::And | TokenKind::Or | TokenKind::Iff | TokenKind::Implies | TokenKind::LeadsTo
        ) {
            if self.next_kind() != TokenKind::LeftParen {
                self.advance();
                return Err(self.unexpected(Wanted::OperatorForm));
            }
            let operator = self.operator_name()?;
            self.call(operator, any_expression)
        } else if here == TokenKind::If {
            let mut branches = Vec::new();
            loop
            /*@
                invariant
                    goes_on(*old(self), *self),
                    below.levels() + 1 == levels,
                    levels == depth.levels(),
                ensures
                    goes_on(*old(self), *self),
                decreases
                    self.left(),
            @*/
            {
                self.require(TokenKind::If)?;
                self.require(TokenKind::LeftParen)?;
                let condition = self.expression(Binding::Any, false, below.child())?;
                self.require(TokenKind::RightParen)?;
                let then = self.expression(Binding::Any, false, below.child())?;
                self.require(TokenKind::Else)?;
                branches.push(IfBranch { condition, then });
                if self.kind() != TokenKind::If {
                    break;
                }
            }
            let otherwise = Box::new(self.expression(Binding::Any, tail, below.child())?);
            Ok(ExprKind::If { branches, otherwise })
        } else if here == TokenKind::Match {
            self.advance();
            let scrutinee = Box::new(self.expression(Binding::Any, false, below.child())?);
            self.require(TokenKind::LeftBrace)?;
            self.accept(TokenKind::Pipe);
            let mut arms = Vec::new();
            loop
            /*@
                invariant
                    goes_on(*old(self), *self),
                    below.levels() + 1 == levels,
                    levels == depth.levels(),
                ensures
                    goes_on(*old(self), *self),
                decreases
                    self.left(),
            @*/
            {
                let pattern = self.arm_pattern()?;
                self.require(TokenKind::FatArrow)?;
                let body = self.expression(Binding::Any, false, below.child())?;
                arms.push(MatchArm { pattern, body });
                if !self.accept(TokenKind::Pipe) {
                    break;
                }
            }
            self.require(TokenKind::RightBrace)?;
            Ok(ExprKind::Match { scrutinee, arms })
        } else if here == TokenKind::LeftParen {
            let group = token.group;
            let after_close = match group.close {
                Some(close) => self.kind_at(after(close)),
                None => TokenKind::End,
            };
            if after_close == TokenKind::FatArrow {
                let open = self.position;
                if self.holds_only_binders(open) {
                    self.advance();
                    let parameters = self.binders_until_close()?;
                    let body = self.lambda_body(tail, below.child())?;
                    return Ok(ExprKind::Lambda { parameters, body });
                }
                let inner = self.token_at(after(open)).group;
                let closes_at = group.close.unwrap_or(0);
                let inner_is_all = match inner.close {
                    Some(close) => after(close) == closes_at,
                    None => false,
                };
                if self.kind_at(after(open)) == TokenKind::LeftParen
                    && inner_is_all
                    && inner.commas > 0
                    && self.holds_only_binders(after(open))
                {
                    self.advance();
                    self.advance();
                    let parameters = self.binders_until_close()?;
                    self.require(TokenKind::RightParen)?;
                    let body = self.lambda_body(tail, below.child())?;
                    return Ok(ExprKind::TupleLambda { parameters, body });
                }
            }
            self.advance();
            if self.accept(TokenKind::RightParen) {
                return Ok(ExprKind::Unit);
            }
            let first = self.expression(Binding::Any, false, below.child())?;
            if self.accept(TokenKind::RightParen) {
                return Ok(first.kind);
            }
            self.require(TokenKind::Comma)?;
            let mut items = self.items_until(TokenKind::RightParen, true, any_expression)?;
            items.insert(0, first);
            Ok(ExprKind::Tuple(items))
        } else if here == TokenKind::LeftBrace {
            let is_record = self.opens_record(self.position);
            self.advance();
            if !is_record {
                let inner = self.expression(Binding::Any, false, below.child())?;
                self.require(TokenKind::RightBrace)?;
                return Ok(inner.kind);
            }
            let mut spread = None;
            let mut fields = Vec::new();
            let mut seen: BTreeSet<&'text str> = BTreeSet::new();
            loop
            /*@
                invariant
                    goes_on(*old(self), *self),
                    below.levels() + 1 == levels,
                    levels == depth.levels(),
                ensures
                    goes_on(*old(self), *self),
                decreases
                    self.left(),
            @*/
            {
                let at = self.token().start;
                if self.accept(TokenKind::Spread) {
                    let value = self.expression(Binding::Any, false, below.child())?;
                    if spread.is_some() {
                        return Err(self.fail_at(at, ParseErrorKind::SecondSpread));
                    }
                    spread = Some(Box::new(value));
                } else {
                    let label = self.plain_name()?;
                    self.require(TokenKind::Colon)?;
                    let value = self.expression(Binding::Any, false, below.child())?;
                    if !seen.insert(label.text) {
                        return Err(self.fail_at(at, ParseErrorKind::RepeatedField));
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
        } else if here == TokenKind::LeftBracket {
            self.advance();
            if self.accept_empty(TokenKind::RightBracket) {
                return Ok(ExprKind::List(Vec::new()));
            }
            match self.items_until(TokenKind::RightBracket, true, any_expression) {
                Ok(items) => Ok(ExprKind::List(items)),
                Err(why) => Err(why),
            }
        } else if here == TokenKind::Hole && self.next_kind() == TokenKind::FatArrow {
            let parameter = self.binder()?;
            let body = self.lambda_body(tail, below.child())?;
            Ok(ExprKind::Lambda {
                parameters: vec![parameter],
                body,
            })
        } else if starts_definition(here) {
            self.definitions_then_body(tail, below.child())
        } else if is_name(here) || is_reserved(here) {
            let name = self.qualified_name()?;
            let next = self.kind();
            if next == TokenKind::FatArrow {
                let body = self.lambda_body(tail, below.child())?;
                Ok(ExprKind::Lambda {
                    parameters: vec![Binder::Named(name)],
                    body,
                })
            } else if next == TokenKind::Prime {
                self.advance();
                self.require(TokenKind::Equal)?;
                let value = Box::new(self.expression(Binding::Comparison, tail, below.child())?);
                Ok(ExprKind::Assign { variable: name, value })
            } else if next == TokenKind::LeftParen && self.call_fits(self.position, tail) {
                self.call(name, any_expression)
            } else {
                Ok(ExprKind::Name(name))
            }
        } else {
            Err(self.unexpected(Wanted::Expression))
        }
    }

    /// `(a, b)` after an operator's name.
    fn call<I: FnMut(&mut Self) -> Result<Expr<'text>, ParseError>>(
        &mut self,
        operator: QualifiedName<'text>,
        item: I,
    ) -> Result<ExprKind<'text>, ParseError>
/*@
        requires
            old(self).well(),
            forall|parser: &mut Self| (*parser).well() ==> item.requires((parser,)),
            forall|parser: &mut Self, out: Result<Expr<'text>, ParseError>|
                item.ensures((parser,), out) ==> goes_on(*parser, *final(parser)),
        ensures
            goes_on(*old(self), *final(self)),
    @*/ {
        self.require(TokenKind::LeftParen)?;
        let arguments = if self.accept_empty(TokenKind::RightParen) {
            Vec::new()
        } else {
            self.items_until(TokenKind::RightParen, true, item)?
        };
        Ok(ExprKind::Call { operator, arguments })
    }

    fn arm_pattern(&mut self) -> Result<ArmPattern<'text>, ParseError>
/*@ requires old(self).well(), ensures goes_on(*old(self), *final(self)), @*/ {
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

    fn starts_lower_case(&self, name: &str) -> bool {
        name.starts_with(|c: char| c.is_ascii_lowercase())
    }

    fn inside_quotes(&self, quoted: &'text str) -> &'text str {
        let inside = quoted.strip_prefix('"').and_then(|rest| rest.strip_suffix('"'));
        inside.unwrap_or_default()
    }

    fn hexadecimal_digits(&self, written: &'text str) -> Option<&'text str> {
        written.strip_prefix("0x")
    }

    fn tuple_item(&self, name: &str) -> Option<u32> {
        let digit = |byte: u8| char::from(byte).to_digit(10);
        match name.as_bytes() {
            [b'_', ones @ b'1'..=b'9'] => digit(*ones),
            [b'_', tens @ b'1'..=b'9', ones @ b'0'..=b'9'] => digit(*tens)?.checked_mul(10)?.checked_add(digit(*ones)?),
            _ => None,
        }
    }

    fn holds_less(&self, holds: Binding, floor: Binding) -> bool {
        holds < floor
    }

    fn type_holds_less(&self, holds: TypeBinding, floor: TypeBinding) -> bool {
        holds < floor
    }

    fn keep_before(&self, candidates: &mut Vec<usize>, restart: usize) {
        candidates.retain(|earlier| *earlier < restart);
    }

    fn holds_two(&self, arguments: &[Type<'text>]) -> bool {
        matches!(arguments, [_, _])
    }
}
