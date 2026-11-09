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
use crate::lexer::{Token, TokenKind, read_tokens};
use crate::syntax::{
    AnnotatedParameter, ArmPattern, ArmPayload, BinaryOperator, Binder, Declaration, DeclarationKind, Definition,
    Destructuring, DocLine, Export, Expr, ExprKind, IfBranch, Import, Instance, IntegerLiteral, MatchArm, Module, Name,
    OperatorDefinition, Override, Pattern, QualifiedName, Qualifier, Radix, RecordField, Row, RowField, Selection,
    Signature, Span, Spec, StringLiteral, SumVariant, Type, TypeHead, TypeKind,
};

/// Reads one Quint file into its tree, or refuses it at its first error.
pub fn parse(text: &str) -> Result<Spec<'_>, ParseError> {
    let tokens = read_tokens(text)?;
    let mut parser = Parser {
        text,
        tokens,
        position: 0,
        reads: 0,
        decisions: Vec::new(),
        taken: BTreeMap::new(),
        faults: Vec::new(),
        furthest: None,
        type_variables: Vec::new(),
    };
    let refused = match parser.spec() {
        Ok(spec) => match parser.faults.first() {
            Some(fault) => *fault,
            None => return Ok(spec),
        },
        Err(dead) => parser.reported(dead),
    };
    Err(ParseError::at(text, refused.offset, refused.kind))
}

/// Why a reading can't stand, or stands refused, at a byte of the file. Its line and column take a walk over
/// the file, so only the refusal the file gets has them, once at the end.
#[derive(Clone, Copy)]
struct Refusal {
    offset: usize,
    kind: ParseErrorKind,
}

impl Refusal {
    /// Is it the file's refusal whatever other readings there are?
    fn is_final(&self) -> bool {
        matches!(
            self.kind,
            ParseErrorKind::TooDeep(_) | ParseErrorKind::TooMuchReadingAgain(_)
        )
    }
}

/// How tightly an operator holds its operands, loosest first. An operator goes on only if it holds at
/// least as tightly as what its expression was asked for.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Binding {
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

/// Each infix token: its operator, how tightly it holds, and what its right side is asked for. Each of
/// these is left-associative but `^`.
const INFIX: [(TokenKind, BinaryOperator, Binding, Binding); 18] = [
    (TokenKind::Caret, BinaryOperator::Power, Binding::Power, Binding::Power),
    (
        TokenKind::Star,
        BinaryOperator::Multiply,
        Binding::Product,
        Binding::Negation,
    ),
    (
        TokenKind::Slash,
        BinaryOperator::Divide,
        Binding::Product,
        Binding::Negation,
    ),
    (
        TokenKind::Percent,
        BinaryOperator::Remainder,
        Binding::Product,
        Binding::Negation,
    ),
    (TokenKind::Plus, BinaryOperator::Add, Binding::Sum, Binding::Product),
    (
        TokenKind::Minus,
        BinaryOperator::Subtract,
        Binding::Sum,
        Binding::Product,
    ),
    (
        TokenKind::Greater,
        BinaryOperator::Greater,
        Binding::Comparison,
        Binding::Sum,
    ),
    (TokenKind::Less, BinaryOperator::Less, Binding::Comparison, Binding::Sum),
    (
        TokenKind::GreaterOrEqual,
        BinaryOperator::GreaterOrEqual,
        Binding::Comparison,
        Binding::Sum,
    ),
    (
        TokenKind::LessOrEqual,
        BinaryOperator::LessOrEqual,
        Binding::Comparison,
        Binding::Sum,
    ),
    (
        TokenKind::NotEqual,
        BinaryOperator::NotEqual,
        Binding::Comparison,
        Binding::Sum,
    ),
    (
        TokenKind::DoubleEqual,
        BinaryOperator::Equal,
        Binding::Comparison,
        Binding::Sum,
    ),
    (TokenKind::And, BinaryOperator::And, Binding::And, Binding::Comparison),
    (TokenKind::Or, BinaryOperator::Or, Binding::Or, Binding::And),
    (TokenKind::Iff, BinaryOperator::Iff, Binding::Iff, Binding::Or),
    (
        TokenKind::LeadsTo,
        BinaryOperator::LeadsTo,
        Binding::LeadsTo,
        Binding::Iff,
    ),
    (
        TokenKind::Implies,
        BinaryOperator::Implies,
        Binding::Implies,
        Binding::LeadsTo,
    ),
    (TokenKind::Arrow, BinaryOperator::Pair, Binding::Pair, Binding::Implies),
];

fn infix(kind: TokenKind) -> Option<(BinaryOperator, Binding, Binding)> {
    INFIX
        .iter()
        .find(|(token, ..)| *token == kind)
        .map(|(_, operator, holds, right)| (*operator, *holds, *right))
}

/// The token after this one. A token's index can't reach `usize::MAX`: it indexes a list in memory.
fn after(index: usize) -> usize {
    index.saturating_add(1)
}

/// The same for the two infix types, both right-associative: `->` holds tighter than `=>`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum TypeBinding {
    Any,
    Operator,
    Function,
}

/// The definition kinds of one word.
const QUALIFIERS: [(TokenKind, Qualifier); 6] = [
    (TokenKind::Val, Qualifier::Val),
    (TokenKind::Def, Qualifier::Def),
    (TokenKind::Action, Qualifier::Action),
    (TokenKind::Run, Qualifier::Run),
    (TokenKind::Temporal, Qualifier::Temporal),
    (TokenKind::Nondet, Qualifier::Nondet),
];

/// What `t._1` means by its name: `_1` to `_99`, with no leading zero.
fn tuple_item(name: &str) -> Option<u32> {
    let digit = |byte: u8| char::from(byte).to_digit(10);
    match name.as_bytes() {
        [b'_', ones @ b'1'..=b'9'] => digit(*ones),
        [b'_', tens @ b'1'..=b'9', ones @ b'0'..=b'9'] => digit(*tens)?.checked_mul(10)?.checked_add(digit(*ones)?),
        _ => None,
    }
}

fn is_name(kind: TokenKind) -> bool {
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

fn is_reserved(kind: TokenKind) -> bool {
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

struct Parser<'text> {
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
    /// The type variables the current declaration's types have named.
    type_variables: Vec<Name<'text>>,
}

impl<'text> Parser<'text> {
    // ---- reading tokens ----

    fn token_at(&self, index: usize) -> Token {
        let last = self.tokens.last().copied();
        let end = self.text.len();
        self.tokens.get(index).copied().or(last).unwrap_or(Token {
            kind: TokenKind::End,
            start: end,
            end,
            group: Default::default(),
        })
    }

    fn kind_at(&self, index: usize) -> TokenKind {
        self.token_at(index).kind
    }

    fn token(&self) -> Token {
        self.token_at(self.position)
    }

    fn kind(&self) -> TokenKind {
        self.token().kind
    }

    fn next_kind(&self) -> TokenKind {
        self.kind_at(after(self.position))
    }

    fn advance(&mut self) {
        self.position = after(self.position);
        self.reads = self.reads.saturating_add(1);
    }

    fn accept(&mut self, kind: TokenKind) -> bool {
        let found = self.kind() == kind;
        if found {
            self.advance();
        }
        found
    }

    fn require(&mut self, kind: TokenKind) -> Result<Token, Refusal> {
        let token = self.token();
        if token.kind != kind {
            return Err(self.unexpected(Wanted::Token(kind)));
        }
        self.advance();
        Ok(token)
    }

    fn fail_at(&self, offset: usize, kind: ParseErrorKind) -> Refusal {
        Refusal { offset, kind }
    }

    fn fail(&self, kind: ParseErrorKind) -> Refusal {
        self.fail_at(self.token().start, kind)
    }

    /// What Quint complains of once it has read a form. The reading goes on.
    fn fault(&mut self, offset: usize, kind: ParseErrorKind) {
        self.faults.push(self.fail_at(offset, kind));
    }

    fn unexpected(&self, wanted: Wanted) -> Refusal {
        self.fail(ParseErrorKind::Unexpected {
            found: self.kind(),
            wanted,
        })
    }

    /// Quint's grammar lets a call, a list and an operator type's arguments hold only a comma: `f(,)`.
    /// Does this close the brackets, with or without that comma?
    fn accept_empty(&mut self, close: TokenKind) -> bool {
        if self.kind() == TokenKind::Comma && self.next_kind() == close {
            self.advance();
        }
        self.accept(close)
    }

    fn too_deep(&self, reached: LimitReached) -> Refusal {
        self.fail(ParseErrorKind::TooDeep(reached))
    }

    fn text_of(&self, token: Token) -> &'text str {
        self.text.get(token.start..token.end).unwrap_or_default()
    }

    /// From this offset to the end of the last token read.
    fn span_from(&self, start: usize) -> Span {
        let end = self
            .position
            .checked_sub(1)
            .map_or(start, |last| self.token_at(last).end);
        Span { start, end }
    }

    // ---- readings ----

    /// Which of a token's readings to take, the first until a dead end says otherwise. An expression asks
    /// again each time it hands the token to the one around it.
    fn reading(&mut self, at: usize, last: usize) -> usize {
        if self.decisions.last().is_none_or(|decision| decision.at != at) {
            self.decisions.push(Decision { at, last });
        }
        self.taken.get(&at).copied().unwrap_or(0)
    }

    /// Does what stands here go on with this token, which a body owed here could also open with? Quint's
    /// grammar lists going on first.
    fn goes_on(&mut self, at: usize, owes_body: bool) -> bool {
        !owes_body || self.reading(at, 1) == 0
    }

    /// The refusal to tell of this dead end: where the readings got furthest, or a fault of the last one if
    /// that comes first, as the author reads the file.
    fn reported(&self, dead: Refusal) -> Refusal {
        if dead.is_final() {
            return dead;
        }
        let furthest = self.furthest.filter(|furthest| furthest.offset > dead.offset);
        let dead = furthest.unwrap_or(dead);
        let fault = self.faults.first().copied();
        fault.filter(|fault| fault.offset < dead.offset).unwrap_or(dead)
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
    ) -> Result<(), Refusal> {
        if dead.is_final() {
            return Err(dead);
        }
        if self.furthest.is_none_or(|furthest| furthest.offset < dead.offset) {
            self.furthest = Some(dead);
        }
        let at = loop {
            let Some(decision) = self.decisions.get(since..).and_then(<[Decision]>::last).copied() else {
                return Err(dead);
            };
            let next = self.taken.get(&decision.at).copied().unwrap_or(0).saturating_add(1);
            if next <= decision.last {
                self.taken.insert(decision.at, next);
                break decision.at;
            }
            self.taken.remove(&decision.at);
            self.decisions.pop();
        };
        // Whatever comes after this token is decided afresh.
        self.taken.split_off(&after(at));
        let read = u64::try_from(self.tokens.len()).unwrap_or(u64::MAX);
        if let Err(reached) = QUINT_TOKENS_READ_AGAIN.within(Count(self.reads.saturating_sub(read))) {
            let offset = self.reported(dead).offset;
            return Err(self.fail_at(offset, ParseErrorKind::TooMuchReadingAgain(reached)));
        }
        let holding = starts.iter().rposition(|start| start.position <= at).unwrap_or(0);
        let Some(start) = starts.get(holding).copied() else {
            return Err(dead);
        };
        starts.truncate(holding);
        items.truncate(holding);
        self.position = start.position;
        self.faults.truncate(start.faults);
        // Those from here on are met again as it reads.
        while self.decisions.last().is_some_and(|last| last.at >= start.position) {
            self.decisions.pop();
        }
        Ok(())
    }

    fn start(&self) -> Start {
        Start {
            position: self.position,
            faults: self.faults.len(),
        }
    }

    /// Items with commas between them up to `close`, which is taken too. There is at least one, and a
    /// comma after the last only if `trailing` says so.
    fn items_until<T>(
        &mut self,
        close: TokenKind,
        trailing: bool,
        mut item: impl FnMut(&mut Self) -> Result<T, Refusal>,
    ) -> Result<Vec<T>, Refusal> {
        let mut items = Vec::new();
        loop {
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

    fn identifier(&mut self) -> Result<Name<'text>, Refusal> {
        let token = self.token();
        if is_reserved(token.kind) {
            self.fault(token.start, ParseErrorKind::ReservedName(token.kind));
        } else if !is_name(token.kind) {
            return Err(self.unexpected(Wanted::Name));
        }
        self.advance();
        Ok(self.name_of(token))
    }

    fn qualified_name(&mut self) -> Result<QualifiedName<'text>, Refusal> {
        let first = self.identifier()?;
        let mut rest = Vec::new();
        while self.accept(TokenKind::DoubleColon) {
            rest.push(self.identifier()?);
        }
        Ok(QualifiedName { first, rest })
    }

    /// A name that can't take a qualifier: a field, a variant label.
    fn plain_name(&mut self) -> Result<Name<'text>, Refusal> {
        let name = self.qualified_name()?;
        if name.as_plain().is_none() {
            self.fault(name.first.span.start, ParseErrorKind::QualifiedWherePlain);
        }
        Ok(name.first)
    }

    /// A name, or `and`, `or`, `iff`, `implies` or `leadsTo` taken as one: what a definition or a call can
    /// name, and what can follow a dot.
    fn operator_name(&mut self) -> Result<QualifiedName<'text>, Refusal> {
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

    fn binder(&mut self) -> Result<Binder<'text>, Refusal> {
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
        self.qualified_name().map(Binder::Named)
    }

    /// Where a binder starting at this token would end, if it is one. A reserved word counts, so that a
    /// file using one as a name is refused for that.
    fn binder_end(&self, at: usize) -> Option<usize> {
        let kind = self.kind_at(at);
        if kind == TokenKind::Hole {
            return Some(after(at));
        }
        let is_word = |kind: TokenKind| is_name(kind) || is_reserved(kind);
        if !is_word(kind) {
            return None;
        }
        let mut end = after(at);
        while self.kind_at(end) == TokenKind::DoubleColon && is_word(self.kind_at(after(end))) {
            end = after(after(end));
        }
        Some(end)
    }

    /// Are these tokens, up to the parenthesis closing `open`, only binders with commas between them?
    fn holds_only_binders(&self, open: usize) -> bool {
        let close = self.token_at(open).group.close;
        let mut at = after(open);
        loop {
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

    fn spec(&mut self) -> Result<Spec<'text>, Refusal> {
        let first = self.token();
        let mut hashbang = None;
        if self.accept(TokenKind::Hashbang) {
            hashbang = Some(Span {
                start: first.start,
                end: first.end,
            });
        }
        let mut modules = Vec::new();
        loop {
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

    fn doc_lines(&mut self) -> Vec<DocLine<'text>> {
        let mut docs = Vec::new();
        while self.kind() == TokenKind::DocComment {
            let token = self.token();
            let line = self.text_of(token);
            docs.push(DocLine {
                text: line.strip_suffix('\n').unwrap_or(line),
                span: Span {
                    start: token.start,
                    end: token.end,
                },
            });
            self.advance();
        }
        docs
    }

    fn module(&mut self) -> Result<Module<'text>, Refusal> {
        let docs = self.doc_lines();
        let start = self.token().start;
        if self.kind() != TokenKind::Module {
            return Err(self.unexpected(Wanted::Module));
        }
        self.advance();
        let name = self.qualified_name()?;
        self.require(TokenKind::LeftBrace)?;
        let mut declarations = Vec::new();
        let mut starts = Vec::new();
        let since = self.decisions.len();
        while !self.accept(TokenKind::RightBrace) {
            starts.push(self.start());
            match self.declaration() {
                Ok(declaration) => declarations.push(declaration),
                Err(dead) => self.read_again(dead, since, &mut starts, &mut declarations)?,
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

    fn declaration(&mut self) -> Result<Declaration<'text>, Refusal> {
        self.type_variables.clear();
        let docs = self.doc_lines();
        let start = self.token().start;
        let depth = DepthLeft::of(RECURSION);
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

    fn source(&mut self) -> Result<Option<StringLiteral<'text>>, Refusal> {
        if !self.accept(TokenKind::From) {
            return Ok(None);
        }
        let token = self.require(TokenKind::Text)?;
        Ok(Some(self.string_literal(token)))
    }

    /// `.x`, `.*` or `as n`, if any.
    fn selection(&mut self) -> Result<Selection<'text>, Refusal> {
        if self.accept(TokenKind::Dot) {
            if self.accept(TokenKind::Star) {
                return Ok(Selection::Everything);
            }
            if !is_name(self.kind()) && !is_reserved(self.kind()) {
                return Err(self.unexpected(Wanted::NameOrStar));
            }
            return self.qualified_name().map(Selection::Member);
        }
        let mut alias = None;
        if self.accept(TokenKind::As) {
            alias = Some(self.qualified_name()?);
        }
        Ok(Selection::Module { alias })
    }

    fn import(&mut self) -> Result<DeclarationKind<'text>, Refusal> {
        self.require(TokenKind::Import)?;
        let module = self.qualified_name()?;
        if self.accept(TokenKind::LeftParen) {
            let depth = DepthLeft::of(RECURSION);
            let below = depth.deeper().map_err(|reached| self.too_deep(reached))?;
            let overrides = self.items_until(TokenKind::RightParen, true, |parser| {
                let name = parser.qualified_name()?;
                parser.require(TokenKind::Equal)?;
                let value = parser.expression(Binding::Any, Follow::BRACKETS, below.child())?;
                Ok(Override { name, value })
            })?;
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

    fn export(&mut self) -> Result<DeclarationKind<'text>, Refusal> {
        self.require(TokenKind::Export)?;
        let module = self.qualified_name()?;
        let selection = self.selection()?;
        Ok(DeclarationKind::Export(Export { module, selection }))
    }

    // ---- type definitions ----

    /// The rules Quint holds a type definition to while it builds its tree.
    fn refuse_lower_case_type_name(&mut self, name: &QualifiedName<'text>) {
        let last = name.last();
        if last.text.starts_with(|c: char| c.is_ascii_lowercase()) {
            self.fault(last.span.start, ParseErrorKind::LowerCaseTypeName);
        }
    }

    fn refuse_unbound_type_variables(&mut self, head: &TypeHead<'text>) {
        let declared: BTreeSet<&str> = head.parameters.iter().map(|name| name.text).collect();
        let unbound = self.type_variables.iter().find(|name| !declared.contains(name.text));
        if let Some(offset) = unbound.map(|name| name.span.start) {
            self.fault(offset, ParseErrorKind::UnboundTypeVariable);
        }
    }

    fn type_definition(&mut self) -> Result<DeclarationKind<'text>, Refusal> {
        self.require(TokenKind::Type)?;
        let name = self.qualified_name()?;
        if !matches!(self.kind(), TokenKind::Equal | TokenKind::LeftBracket) {
            self.refuse_lower_case_type_name(&name);
            return Ok(DeclarationKind::AbstractType { name });
        }
        let mut parameters = Vec::new();
        if self.accept(TokenKind::LeftBracket) {
            parameters = self.items_until(TokenKind::RightBracket, false, |parser| {
                let token = parser.require(TokenKind::LowerName)?;
                Ok(parser.name_of(token))
            })?;
        }
        self.require(TokenKind::Equal)?;
        let head = TypeHead { name, parameters };

        // Quint tries the sum before the alias, so a name reads as a variant if a variant can stand here.
        let leading_pipe = self.kind() == TokenKind::Pipe;
        let name_end = self
            .binder_end(self.position)
            .filter(|_| self.kind() != TokenKind::Hole);
        let after_name = name_end.map_or(TokenKind::End, |end| self.kind_at(end));
        let reads_as_variant = matches!(after_name, TokenKind::Pipe | TokenKind::LeftParen);
        if leading_pipe || reads_as_variant {
            self.accept(TokenKind::Pipe);
            let mut variants = Vec::new();
            loop {
                let label = self.plain_name()?;
                let mut payload = None;
                if self.accept(TokenKind::LeftParen) {
                    payload = Some(self.type_expression(TypeBinding::Any, false, DepthLeft::of(RECURSION))?);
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
        let aliased = self.type_expression(TypeBinding::Any, false, DepthLeft::of(RECURSION))?;
        self.refuse_lower_case_type_name(&head.name);
        self.refuse_unbound_type_variables(&head);
        Ok(DeclarationKind::TypeAlias { head, aliased })
    }

    // ---- types ----

    /// One type. A chain of `->` and `=>` spends a level per link, so the tree stays shallow. `tail` says
    /// the type ends the signature of a definition that owes a body, so the body could open right after it.
    fn type_expression(&mut self, floor: TypeBinding, tail: bool, depth: DepthLeft) -> Result<Type<'text>, Refusal> {
        let below = depth.deeper().map_err(|reached| self.too_deep(reached))?;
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
            let close = token.group.close.map(after);
            let names_operator = close.is_some_and(|after| self.kind_at(after) == TokenKind::FatArrow);
            self.advance();
            let any_type = |parser: &mut Self| parser.type_expression(TypeBinding::Any, false, below.child());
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
                loop {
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
            let any_type = |parser: &mut Self| parser.type_expression(TypeBinding::Any, false, below.child());
            if self.kind() == TokenKind::LeftParen && self.takes_arguments(open, false, tail) {
                self.fault(self.token().start, ParseErrorKind::ParenthesesOnTypeApplication);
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
                    let is_map = name.as_plain().is_some_and(|plain| plain.text == "Map");
                    if is_map && matches!(arguments.as_slice(), [_, _]) {
                        self.fault(start, ParseErrorKind::MapTypeApplication);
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
                    self.name_as_type(token.kind, name)
                }
            } else {
                self.name_as_type(token.kind, name)
            }
        } else {
            return Err(self.unexpected(Wanted::Type));
        };
        let mut left = Type {
            kind,
            span: self.span_from(start),
        };
        let mut spine = below;
        loop {
            let is_function = self.kind() == TokenKind::Arrow;
            if !is_function && self.kind() != TokenKind::FatArrow {
                break;
            }
            let holds = if is_function {
                TypeBinding::Function
            } else {
                TypeBinding::Operator
            };
            if holds < floor {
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
            spine = spine.child().deeper().map_err(|reached| self.too_deep(reached))?;
        }
        Ok(left)
    }

    /// Do the brackets after a type's name hold its arguments? Where a body is owed they could open it instead.
    /// Quint's grammar lists `Set[a]` and `List[a]` before the name alone, and the name alone before `T[a]`, so
    /// `val x = val y: T [a] [b]` has the body `[a][b]`.
    fn takes_arguments(&mut self, open: usize, arguments_first: bool, tail: bool) -> bool {
        !tail || (self.reading(open, 1) == 0) == arguments_first
    }

    fn name_as_type(&mut self, written: TokenKind, name: QualifiedName<'text>) -> TypeKind<'text> {
        match name.as_plain().filter(|_| written == TokenKind::LowerName) {
            Some(variable) => {
                self.type_variables.push(*variable);
                TypeKind::Variable(*variable)
            }
            None => TypeKind::Named(name),
        }
    }

    fn row_variable(&mut self) -> Result<Name<'text>, Refusal> {
        let variable = self.identifier()?;
        self.type_variables.push(variable);
        Ok(variable)
    }

    // ---- definitions ----

    /// One definition. At the top of a module it owes nothing after it. In front of an expression it owes
    /// a body, so its own expression could end wherever that body could start.
    fn definition(&mut self, follow: Follow, depth: DepthLeft) -> Result<Definition<'text>, Refusal> {
        let below = depth.deeper().map_err(|reached| self.too_deep(reached))?;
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

    fn qualifier(&mut self) -> Result<Qualifier, Refusal> {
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
        let found = QUALIFIERS.iter().find(|(token, _)| *token == self.kind());
        let Some((_, qualifier)) = found else {
            return Err(self.unexpected(Wanted::Qualifier));
        };
        self.advance();
        Ok(*qualifier)
    }

    fn pattern(&mut self) -> Result<Pattern<'text>, Refusal> {
        if self.accept(TokenKind::LeftBrace) {
            let names = self.items_until(TokenKind::RightBrace, false, Self::plain_name)?;
            return Ok(Pattern::Record(names));
        }
        self.require(TokenKind::LeftParen)?;
        let binders = self.items_until(TokenKind::RightParen, false, Self::binder)?;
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

    fn parameter_shape(&self, open: usize) -> ParameterShape {
        if self.kind_at(after(open)) == TokenKind::RightParen {
            return ParameterShape::Plain;
        }
        let close = self.token_at(open).group.close;
        let mut at = after(open);
        loop {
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
    fn signature(&mut self, owes_body: bool, below: &Below) -> Result<Signature<'text>, Refusal> {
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
                    parameters = self.items_until(TokenKind::RightParen, true, Self::binder)?;
                }
            }
        }
        let mut annotation = None;
        if self.accept(TokenKind::Colon) {
            annotation = Some(self.type_expression(TypeBinding::Any, owes_body, below.child())?);
        }
        Ok(Signature::Plain { parameters, annotation })
    }

    fn annotated_signature(&mut self, owes_body: bool, below: &Below) -> Result<Signature<'text>, Refusal> {
        self.require(TokenKind::LeftParen)?;
        let parameters = self.items_until(TokenKind::RightParen, true, |parser| {
            let binder = parser.binder()?;
            parser.require(TokenKind::Colon)?;
            let annotation = parser.type_expression(TypeBinding::Any, false, below.child())?;
            Ok(AnnotatedParameter { binder, annotation })
        })?;
        self.require(TokenKind::Colon)?;
        let result = self.type_expression(TypeBinding::Any, owes_body, below.child())?;
        Ok(Signature::Annotated { parameters, result })
    }

    // ---- expressions ----

    /// Definitions and then the body they owe, however many: `val a = 1 val b = 2 a + b`. See the top of
    /// this file for what happens at a dead end.
    fn definitions_then_body(&mut self, follow: Follow, depth: DepthLeft) -> Result<ExprKind<'text>, Refusal> {
        let below = depth.deeper().map_err(|reached| self.too_deep(reached))?;
        let since = self.decisions.len();
        let owing = Follow {
            owes_body: true,
            ..follow
        };
        let mut definitions = Vec::new();
        let mut starts = Vec::new();
        loop {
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
            self.read_again(dead, since, &mut starts, &mut definitions)?;
        }
    }

    /// Does `{` at this token open a record?
    fn opens_record(&self, open: usize) -> bool {
        let first = after(open);
        if self.kind_at(first) == TokenKind::Spread {
            return true;
        }
        self.kind_at(first) != TokenKind::Hole
            && self
                .binder_end(first)
                .is_some_and(|end| self.kind_at(end) == TokenKind::Colon)
    }

    /// One expression, and the operators that go on from it as far as `floor` lets them. A chain such as
    /// `a.b.c` spends a level per link, so the tree stays shallow.
    fn expression(&mut self, floor: Binding, follow: Follow, depth: DepthLeft) -> Result<Expr<'text>, Refusal> {
        let below = depth.deeper().map_err(|reached| self.too_deep(reached))?;
        let start = self.token().start;
        let kind = self.primary(follow, below.child())?;
        let mut left = Expr {
            kind,
            span: self.span_from(start),
        };
        let mut spine = below;
        loop {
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
                        arguments = self.items_until(TokenKind::RightParen, false, |parser| {
                            parser.expression(Binding::Any, Follow::BRACKETS, spine.child())
                        })?;
                    }
                    ExprKind::MethodCall {
                        receiver: Box::new(left),
                        operator: name,
                        arguments,
                    }
                } else {
                    match name.as_plain().and_then(|plain| tuple_item(plain.text)) {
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
                if Binding::SingleEqual < floor {
                    break;
                }
                self.fault(self.token().start, ParseErrorKind::SingleEqualInExpression);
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
                if holds < floor {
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
            spine = spine.child().deeper().map_err(|reached| self.too_deep(reached))?;
        }
        Ok(left)
    }

    fn string_literal(&self, token: Token) -> StringLiteral<'text> {
        let quoted = self.text_of(token);
        let inside = quoted.strip_prefix('"').and_then(|rest| rest.strip_suffix('"'));
        StringLiteral {
            text: inside.unwrap_or_default(),
            span: Span {
                start: token.start,
                end: token.end,
            },
        }
    }

    fn integer(&self, token: Token) -> IntegerLiteral<'text> {
        let written = self.text_of(token);
        match written.strip_prefix("0x") {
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
    fn lambda_body(&mut self, follow: Follow, depth: DepthLeft) -> Result<Box<Expr<'text>>, Refusal> {
        let below = depth.deeper().map_err(|reached| self.too_deep(reached))?;
        self.require(TokenKind::FatArrow)?;
        Ok(Box::new(self.expression(Binding::Any, follow, below.child())?))
    }

    /// The expression that starts here, before any operator goes on from it.
    fn primary(&mut self, follow: Follow, depth: DepthLeft) -> Result<ExprKind<'text>, Refusal> {
        let below = depth.deeper().map_err(|reached| self.too_deep(reached))?;
        let token = self.token();
        let any_expression = |parser: &mut Self| parser.expression(Binding::Any, Follow::BRACKETS, below.child());
        let here = token.kind;
        let next = self.next_kind();
        // Quint's grammar lists `match(a)` first, then the match, then `match` as a name, and refuses the first
        // and the last for using the word. Before a `{` only a body could make the first stand.
        let mut reads_match = false;
        let mut may_call = true;
        if here == TokenKind::Match {
            let after_call = self.token_at(after(self.position)).group.close.map(after);
            let call_first = next == TokenKind::LeftParen
                && (follow.owes_body || after_call.is_none_or(|at| self.kind_at(at) != TokenKind::LeftBrace));
            let taken = self.reading(self.position, usize::from(call_first).saturating_add(1));
            reads_match = taken == usize::from(call_first);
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
            let items = self.items_until(TokenKind::RightBrace, true, any_expression)?;
            Ok(if token.kind == TokenKind::All {
                ExprKind::All(items)
            } else {
                ExprKind::Any(items)
            })
        } else if matches!(here, TokenKind::And | TokenKind::Or)
            && next == TokenKind::LeftBrace
            && self.goes_on(after(self.position), follow.owes_body)
        {
            self.advance();
            self.advance();
            let items = self.items_until(TokenKind::RightBrace, true, any_expression)?;
            Ok(if token.kind == TokenKind::And {
                ExprKind::AndBlock(items)
            } else {
                ExprKind::OrBlock(items)
            })
        } else if here == TokenKind::If {
            let mut branches = Vec::new();
            loop {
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
        } else if reads_match {
            self.advance();
            let scrutinee = Box::new(self.expression(Binding::Any, Follow::SCRUTINEE, below.child())?);
            self.require(TokenKind::LeftBrace)?;
            self.accept(TokenKind::Pipe);
            let mut arms = Vec::new();
            loop {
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
        } else if here == TokenKind::LeftParen {
            let group = token.group;
            let after_close = group.close.map_or(TokenKind::End, |close| self.kind_at(after(close)));
            if after_close == TokenKind::FatArrow {
                let open = self.position;
                if self.holds_only_binders(open) {
                    self.advance();
                    let parameters = self.items_until(TokenKind::RightParen, false, Self::binder)?;
                    let body = self.lambda_body(follow, below.child())?;
                    return Ok(ExprKind::Lambda { parameters, body });
                }
                let inner = self.token_at(after(open)).group;
                let inner_is_all = inner
                    .close
                    .is_some_and(|close| after(close) == group.close.unwrap_or(0));
                if self.kind_at(after(open)) == TokenKind::LeftParen
                    && inner_is_all
                    && inner.commas > 0
                    && self.holds_only_binders(after(open))
                {
                    self.advance();
                    self.advance();
                    let parameters = self.items_until(TokenKind::RightParen, false, Self::binder)?;
                    self.require(TokenKind::RightParen)?;
                    let body = self.lambda_body(follow, below.child())?;
                    return Ok(ExprKind::TupleLambda { parameters, body });
                }
            }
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
        } else if here == TokenKind::LeftBrace {
            let is_record = self.opens_record(self.position);
            self.advance();
            if !is_record {
                let inner = self.expression(Binding::Any, Follow::BRACKETS, below.child())?;
                self.require(TokenKind::RightBrace)?;
                return Ok(inner.kind);
            }
            let mut spread = None;
            let mut fields = Vec::new();
            let mut seen = BTreeSet::new();
            loop {
                let at = self.token().start;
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
        } else if here == TokenKind::LeftBracket {
            self.advance();
            if self.accept_empty(TokenKind::RightBracket) {
                return Ok(ExprKind::List(Vec::new()));
            }
            self.items_until(TokenKind::RightBracket, true, any_expression)
                .map(ExprKind::List)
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
            // `and(a)` is a call to the operator. Read as a name, as `and` is before a body, it is refused.
            let is_operator = matches!(
                here,
                TokenKind::And | TokenKind::Or | TokenKind::Iff | TokenKind::Implies | TokenKind::LeadsTo
            );
            if is_operator && next == TokenKind::LeftParen && self.goes_on(after(self.position), follow.owes_body) {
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
        } else {
            Err(self.unexpected(Wanted::Expression))
        }
    }

    /// `(a, b)` after an operator's name.
    fn call_expression(
        &mut self,
        operator: QualifiedName<'text>,
        item: impl FnMut(&mut Self) -> Result<Expr<'text>, Refusal>,
    ) -> Result<ExprKind<'text>, Refusal> {
        self.require(TokenKind::LeftParen)?;
        let arguments = if self.accept_empty(TokenKind::RightParen) {
            Vec::new()
        } else {
            self.items_until(TokenKind::RightParen, true, item)?
        };
        Ok(ExprKind::Call { operator, arguments })
    }

    fn arm_pattern(&mut self) -> Result<ArmPattern<'text>, Refusal> {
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
