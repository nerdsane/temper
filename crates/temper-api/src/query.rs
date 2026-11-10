//! A request's query options: the bounded OData subset (S-READ-03) and nothing else. Reading them is in two parts. What
//! a request's own text says is read here with no table, so anything that is no option of the subset, or no form of one,
//! is refused before anything is asked. What it says of an app is held to that app's IR once the app is known. Each
//! refusal names what it refused, and none of them is a clamp, a skip or a guess.
//!
//! The grammar of `$filter` is S-READ-04's: eq, ne, gt, ge, lt, le, and, or and brackets, over a declared index and a
//! literal, under a stated limit on its comparisons.

use temper_ir::kinds::App;
use temper_ir::kinds::record::{Field, Record, STAMP_NAMES};
use temper_ir::limits::{
    Amount, Count, DepthLeft, EXPAND_ITEMS, EXPAND_LEVELS, FILTER_TERMS, HISTORY_PAGE, Levels, Limit, PAGE_ROWS,
    RECURSION,
};
use temper_ir::values::{Name, Type};

use crate::ApiAnswer;
use crate::refusal::{Status, refused_naming, refused_past};
use crate::route::decoded;

/// What a record's row holds besides its declared fields, which is indexed with no declaration, as its status is
/// (S-READ-04).
const ROW_ID: &str = "id";

/// The subset's system options.
pub const SELECT: &str = "$select";
const FILTER: &str = "$filter";
const ORDER: &str = "$orderby";
pub const TOP: &str = "$top";
pub const COUNT: &str = "$count";
pub const EXPAND: &str = "$expand";
const CURSOR: &str = "$skiptoken";
/// The one option of a range of commits: the position it starts at.
const FROM: &str = "from";
/// The one option of a proposal: run the gate, journal nothing, move no pointer (S-VERIFY-01).
pub const CHECK_ONLY: &str = "check_only";

const WORD_TRUE: &str = "true";
const WORD_FALSE: &str = "false";

fn unknown_option(name: &str) -> ApiAnswer {
    refused_naming(Status::Malformed, "unknown_query_option", name)
}

/// What is no form of this option.
fn bad_value(name: &str) -> ApiAnswer {
    refused_naming(Status::Malformed, "bad_query_value", name)
}

/// A cursor no list issued.
fn invalid_cursor() -> ApiAnswer {
    refused_naming(Status::Malformed, "invalid_cursor", CURSOR)
}

/// This option went past this limit, which its code says.
fn past_limit<A: Amount>(code: &str, name: &str, limit: Limit<A>) -> ApiAnswer {
    refused_past(Status::Malformed, code, Some(name), limit)
}

/// A request's options, each once, as its text says them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Options {
    given: Vec<(String, String)>,
}

impl Options {
    /// The options in this query, which is what followed the `?`.
    pub fn read(query: Option<&str>) -> Result<Self, ApiAnswer> {
        let mut given: Vec<(String, String)> = Vec::new();
        for part in query.unwrap_or_default().split('&').filter(|part| !part.is_empty()) {
            let (name, value) = part.split_once('=').unwrap_or((part, ""));
            let (Some(name), Some(value)) = (decoded(name), decoded(value)) else {
                return Err(refused_naming(Status::Malformed, "bad_query_value", part));
            };
            if given.iter().any(|(held, _)| *held == name) {
                return Err(refused_naming(Status::Malformed, "repeated_query_option", &name));
            }
            given.push((name, value));
        }
        Ok(Self { given })
    }

    /// Where a range starts, its one option, which is its first if it says none.
    pub fn position_from(&self) -> Result<u64, ApiAnswer> {
        self.only(&[FROM])?;
        match self.value(FROM) {
            Some(text) => text.parse().map_err(|_| bad_value(FROM)),
            None => Ok(0),
        }
    }

    /// That it holds no option at all, the first being what is refused.
    pub fn none(&self) -> Result<(), ApiAnswer> {
        self.only(&[])
    }

    /// That it holds no option but these, the first other being what is refused.
    pub fn only(&self, names: &[&str]) -> Result<(), ApiAnswer> {
        match self.given.iter().find(|(name, _)| !names.contains(&name.as_str())) {
            Some((name, _)) => Err(unknown_option(name)),
            None => Ok(()),
        }
    }

    /// The one option a proposal takes: a yes or a no, which is no if it is not there, and any other option is refused.
    pub fn yes_or_no_alone(&self, name: &str) -> Result<bool, ApiAnswer> {
        if let Some((other, _)) = self.given.iter().find(|(held, _)| held != name) {
            return Err(unknown_option(other));
        }
        match self.given.first().map(|(_, value)| value.as_str()) {
            None | Some(WORD_FALSE) => Ok(false),
            Some(WORD_TRUE) => Ok(true),
            Some(_) => Err(refused_naming(Status::Malformed, "bad_query_value", name)),
        }
    }

    fn value(&self, name: &str) -> Option<&str> {
        self.given
            .iter()
            .find(|(held, _)| held == name)
            .map(|(_, value)| value.as_str())
    }
}

/// What a page of a record's history asks (S-READ-05): `$top` moves, or as many as a page holds, after where the last
/// page left off, which `$skiptoken` says with what that page gave. Nothing else is an option of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PageAsked {
    pub after: Option<u64>,
    pub most: u64,
}

impl PageAsked {
    pub fn of(options: &Options) -> Result<Self, ApiAnswer> {
        options.only(&[TOP, CURSOR])?;
        let after = match options.value(CURSOR) {
            Some(text) => Some(text.parse().map_err(|_| invalid_cursor())?),
            None => None,
        };
        let most = match options.value(TOP) {
            Some(text) => text.parse().map_err(|_| bad_value(TOP))?,
            None => HISTORY_PAGE.value().0,
        };
        if most == 0 {
            return Err(bad_value(TOP));
        }
        if HISTORY_PAGE.within(Count(most)).is_err() {
            return Err(past_limit("top_past_its_limit", TOP, HISTORY_PAGE));
        }
        Ok(Self { after, most })
    }
}

/// A literal a comparison holds, which says only what kind of value it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Literal {
    Text,
    Number,
    Yes,
}

/// One `field op literal`.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Comparison {
    field: String,
    literal: Literal,
}

/// What one `$expand` asks of its record's row, and what it asks below that.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Expansion {
    name: String,
    below: Vec<Expansion>,
}

/// What a list asks, as its text says it, which no app's IR has been held to yet.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ListAsk {
    select: Vec<String>,
    compared: Vec<Comparison>,
    ordered: Vec<String>,
    expanded: Vec<Expansion>,
}

/// What a list may ask.
pub const LIST_OPTIONS: &[&str] = &[SELECT, FILTER, ORDER, TOP, COUNT, EXPAND, CURSOR];

impl ListAsk {
    /// These options as a list reads them.
    pub fn of(options: &Options) -> Result<Self, ApiAnswer> {
        options.only(LIST_OPTIONS)?;
        // No list has issued a cursor, so no cursor is one it issued.
        if options.value(CURSOR).is_some() {
            return Err(invalid_cursor());
        }
        if let Some(top) = options.value(TOP) {
            let rows = top.parse::<u64>().map_err(|_| bad_value(TOP))?;
            if PAGE_ROWS.within(Count(rows)).is_err() {
                return Err(past_limit("top_past_its_limit", TOP, PAGE_ROWS));
            }
        }
        if !matches!(options.value(COUNT), None | Some(WORD_TRUE | WORD_FALSE)) {
            return Err(bad_value(COUNT));
        }
        let list = |name: &str| {
            let parts = options.value(name).map(|value| value.split(',').map(str::trim));
            parts.into_iter().flatten().map(str::to_owned).collect::<Vec<String>>()
        };
        let select = list(SELECT);
        if select.iter().any(String::is_empty) {
            return Err(bad_value(SELECT));
        }
        let mut ordered = Vec::new();
        for item in list(ORDER) {
            let mut words = item.split_whitespace();
            let (field, way) = (words.next(), words.next());
            let way_is_one = matches!(way, None | Some("asc" | "desc"));
            match field {
                Some(field) if way_is_one && words.next().is_none() => ordered.push(field.to_owned()),
                Some(_) | None => return Err(bad_value(ORDER)),
            }
        }
        let compared = match options.value(FILTER) {
            Some(text) => comparisons_of(text)?,
            None => Vec::new(),
        };
        let expanded = match options.value(EXPAND) {
            Some(text) => expansions_of(text)?,
            None => Vec::new(),
        };
        Ok(Self {
            select,
            compared,
            ordered,
            expanded,
        })
    }

    /// What it selects, which is none if it selects all.
    pub fn select(&self) -> &[String] {
        &self.select
    }

    /// Does it expand anything?
    pub fn expands(&self) -> bool {
        !self.expanded.is_empty()
    }

    /// Does it ask nothing of a record's type?
    pub fn is_plain(&self) -> bool {
        *self == Self::default()
    }

    /// This ask held to the record it lists. It reads the IR's typed lists, and refuses what they do not declare.
    pub fn held_to(&self, app: &App, record: &Record) -> Result<(), ApiAnswer> {
        for name in &self.select {
            if !is_row_field(record, name) {
                return Err(refused_naming(Status::Malformed, "unknown_property", name));
            }
        }
        for name in &self.ordered {
            indexed(record, name)?;
        }
        for comparison in &self.compared {
            indexed(record, &comparison.field)?;
            if !literal_fits(record, comparison) {
                return Err(bad_value(FILTER));
            }
        }
        expansions_held_to(&self.expanded, app, record, DepthLeft::of(RECURSION))
    }
}

/// Is this a name a row holds: a declared field, its id or one of its two times?
fn is_row_field(record: &Record, name: &str) -> bool {
    name == ROW_ID || STAMP_NAMES.contains(&name) || field_named(record, name).is_some()
}

fn field_named<'a>(record: &'a Record, name: &str) -> Option<&'a Field> {
    let name = Name::parse(name).ok()?;
    record.field(&name)
}

/// That a filter or an order may go by this field: its id, its status, its two times, or a field it declares indexed.
fn indexed(record: &Record, name: &str) -> Result<(), ApiAnswer> {
    if name == ROW_ID || STAMP_NAMES.contains(&name) {
        return Ok(());
    }
    let Some(field) = field_named(record, name) else {
        return Err(refused_naming(Status::Malformed, "unknown_property", name));
    };
    if field.index || field.name == record.status {
        return Ok(());
    }
    Err(refused_naming(Status::Malformed, "undeclared_index", name))
}

/// Does this literal have the form this field's values have?
fn literal_fits(record: &Record, comparison: &Comparison) -> bool {
    let name = comparison.field.as_str();
    if name == ROW_ID {
        return comparison.literal == Literal::Text;
    }
    if STAMP_NAMES.contains(&name) {
        return comparison.literal == Literal::Number;
    }
    let Some(field) = field_named(record, name) else {
        return false;
    };
    match &field.ty {
        Type::Bool => comparison.literal == Literal::Yes,
        Type::Int | Type::Time | Type::Milliseconds => comparison.literal == Literal::Number,
        Type::Text | Type::Sum(_) | Type::Id(_) | Type::ForeignId(_) | Type::User => {
            comparison.literal == Literal::Text
        }
        Type::Blob | Type::Record(_) | Type::List(_) | Type::Set(_) | Type::Map(..) | Type::Principal => false,
    }
}

/// Reads a `$filter`, whose comparisons are all a request's own text can be held to here.
fn comparisons_of(text: &str) -> Result<Vec<Comparison>, ApiAnswer> {
    let mut reader = FilterReader {
        words: filter_words(text).ok_or_else(|| bad_value(FILTER))?,
        at: 0,
        found: Vec::new(),
    };
    reader
        .either(DepthLeft::of(RECURSION))
        .ok_or_else(|| bad_value(FILTER))?;
    if reader.words.get(reader.at).is_some() {
        return Err(bad_value(FILTER));
    }
    let terms = u64::try_from(reader.found.len()).unwrap_or(u64::MAX);
    if FILTER_TERMS.within(Count(terms)).is_err() {
        return Err(past_limit("filter_past_its_bounds", FILTER, FILTER_TERMS));
    }
    Ok(reader.found)
}

/// One word of a filter: a name or keyword, a literal or a bracket.
#[derive(Clone, Debug, PartialEq, Eq)]
enum FilterWord {
    Plain(String),
    Quoted,
    Open,
    Close,
}

/// A filter's words, or `None` if a quote is left open.
fn filter_words(text: &str) -> Option<Vec<FilterWord>> {
    let mut words = Vec::new();
    let mut letters = text.chars().peekable();
    while let Some(letter) = letters.next() {
        match letter {
            ' ' | '\t' => {}
            '(' => words.push(FilterWord::Open),
            ')' => words.push(FilterWord::Close),
            '\'' => {
                loop {
                    if letters.next()? == '\'' {
                        // Two quotes are one quote of the text, and one ends it.
                        if letters.peek() != Some(&'\'') {
                            break;
                        }
                        letters.next();
                    }
                }
                words.push(FilterWord::Quoted);
            }
            first => {
                let mut word = String::from(first);
                while let Some(next) = letters.peek().copied() {
                    if matches!(next, ' ' | '\t' | '(' | ')' | '\'') {
                        break;
                    }
                    word.push(next);
                    letters.next();
                }
                words.push(FilterWord::Plain(word));
            }
        }
    }
    Some(words)
}

struct FilterReader {
    words: Vec<FilterWord>,
    at: usize,
    found: Vec<Comparison>,
}

impl FilterReader {
    fn advance(&mut self) {
        self.at = self.at.saturating_add(1);
    }

    /// The next word, if it is this keyword.
    fn past_keyword(&mut self, keyword: &str) -> bool {
        let found = matches!(self.words.get(self.at), Some(FilterWord::Plain(word)) if word == keyword);
        if found {
            self.advance();
        }
        found
    }

    /// `term or term ...`, with `and` closer.
    fn either(&mut self, depth: DepthLeft) -> Option<()> {
        let below = depth.deeper().ok()?;
        self.all_terms(below.child())?;
        while self.past_keyword("or") {
            self.all_terms(below.child())?;
        }
        Some(())
    }

    fn all_terms(&mut self, depth: DepthLeft) -> Option<()> {
        let below = depth.deeper().ok()?;
        self.term(below.child())?;
        while self.past_keyword("and") {
            self.term(below.child())?;
        }
        Some(())
    }

    fn term(&mut self, depth: DepthLeft) -> Option<()> {
        let below = depth.deeper().ok()?;
        if matches!(self.words.get(self.at), Some(FilterWord::Open)) {
            self.advance();
            self.either(below.child())?;
            let closes = matches!(self.words.get(self.at), Some(FilterWord::Close));
            self.advance();
            return closes.then_some(());
        }
        let Some(FilterWord::Plain(field)) = self.words.get(self.at).cloned() else {
            return None;
        };
        self.advance();
        let Some(FilterWord::Plain(operator)) = self.words.get(self.at).cloned() else {
            return None;
        };
        self.advance();
        matches!(operator.as_str(), "eq" | "ne" | "gt" | "ge" | "lt" | "le").then_some(())?;
        let literal = match self.words.get(self.at)? {
            FilterWord::Quoted => Literal::Text,
            FilterWord::Plain(word) if word == WORD_TRUE || word == WORD_FALSE => Literal::Yes,
            FilterWord::Plain(word) if word.parse::<i128>().is_ok() => Literal::Number,
            FilterWord::Plain(_) | FilterWord::Open | FilterWord::Close => return None,
        };
        self.advance();
        self.found.push(Comparison { field, literal });
        Some(())
    }
}

/// Reads an `$expand`: `name`, `name($expand=...)`, each `,` apart, each below its level's limit.
fn expansions_of(text: &str) -> Result<Vec<Expansion>, ApiAnswer> {
    let mut letters = text.chars().peekable();
    let found = expansions_within(&mut letters, Levels(0), DepthLeft::of(RECURSION))?;
    if letters.next().is_some() {
        return Err(bad_value(EXPAND));
    }
    Ok(found)
}

fn expansions_within(
    letters: &mut core::iter::Peekable<core::str::Chars<'_>>,
    level: Levels,
    depth: DepthLeft,
) -> Result<Vec<Expansion>, ApiAnswer> {
    let below = depth.deeper().map_err(|_| bad_value(EXPAND))?;
    let this_level = Levels(level.0.saturating_add(1));
    if EXPAND_LEVELS.within(this_level).is_err() {
        return Err(past_limit("expand_past_its_bounds", EXPAND, EXPAND_LEVELS));
    }
    let mut found = Vec::new();
    loop {
        let mut name = String::new();
        while let Some(letter) = letters.peek().copied() {
            if matches!(letter, ',' | '(' | ')') {
                break;
            }
            name.push(letter);
            letters.next();
        }
        if name.trim().is_empty() {
            return Err(bad_value(EXPAND));
        }
        let mut under = Vec::new();
        if letters.peek() == Some(&'(') {
            letters.next();
            under = options_below(letters, this_level, below.child())?;
        }
        found.push(Expansion {
            name: name.trim().to_owned(),
            below: under,
        });
        if letters.peek() != Some(&',') {
            return Ok(found);
        }
        letters.next();
    }
}

/// What is in an expansion's brackets: `$expand=` and `$top=`, which is all it can say here.
fn options_below(
    letters: &mut core::iter::Peekable<core::str::Chars<'_>>,
    level: Levels,
    depth: DepthLeft,
) -> Result<Vec<Expansion>, ApiAnswer> {
    let below = depth.deeper().map_err(|_| bad_value(EXPAND))?;
    let mut under = Vec::new();
    loop {
        let mut name = String::new();
        for letter in letters.by_ref() {
            if letter == '=' {
                break;
            }
            name.push(letter);
        }
        match name.trim() {
            EXPAND => under = expansions_within(letters, level, below.child())?,
            TOP => {
                let mut digits = String::new();
                while let Some(letter) = letters.peek().copied() {
                    if letter == ';' || letter == ')' {
                        break;
                    }
                    digits.push(letter);
                    letters.next();
                }
                let items = digits.trim().parse::<u64>().map_err(|_| bad_value(EXPAND))?;
                if EXPAND_ITEMS.within(Count(items)).is_err() {
                    return Err(past_limit("expand_past_its_bounds", EXPAND, EXPAND_ITEMS));
                }
            }
            other => return Err(unknown_option(other)),
        }
        match letters.next() {
            Some(';') => {}
            Some(')') => return Ok(under),
            Some(_) | None => return Err(bad_value(EXPAND)),
        }
    }
}

/// What an expansion may name: a child type its record owns, or a field of it that refers to another record.
fn expansion_target<'a>(app: &'a App, record: &Record, name: &str) -> Option<&'a Record> {
    let name = Name::parse(name).ok()?;
    if let Some(child) = app.record(&name)
        && child.parent.as_ref() == Some(&record.name)
    {
        return Some(child);
    }
    match &record.field(&name)?.ty {
        Type::Id(target) => app.record(target),
        Type::Bool
        | Type::Int
        | Type::Text
        | Type::Time
        | Type::Milliseconds
        | Type::Blob
        | Type::Record(_)
        | Type::List(_)
        | Type::Set(_)
        | Type::Map(..)
        | Type::Sum(_)
        | Type::ForeignId(_)
        | Type::User
        | Type::Principal => None,
    }
}

fn expansions_held_to(found: &[Expansion], app: &App, record: &Record, depth: DepthLeft) -> Result<(), ApiAnswer> {
    let below = depth.deeper().map_err(|_| bad_value(EXPAND))?;
    for expansion in found {
        let Some(target) = expansion_target(app, record, &expansion.name) else {
            return Err(refused_naming(Status::Malformed, "unknown_property", &expansion.name));
        };
        expansions_held_to(&expansion.below, app, target, below.child())?;
    }
    Ok(())
}
