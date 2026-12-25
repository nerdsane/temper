use temper_ir::kinds::App;
use temper_ir::kinds::record::{Field, Record, STAMP_NAMES};
use temper_ir::limits::{
    Amount, Count, DepthLeft, EXPAND_ITEMS, EXPAND_LEVELS, FILTER_TERMS, HISTORY_PAGE, Levels, Limit, PAGE_ROWS,
    RECURSION,
};
use temper_ir::values::{Name, Type};
use temper_kernel::commit::index::{Compared, Filter, Literal as Given, Searched};

use crate::ApiAnswer;
use crate::refusal::{Status, refused_naming, refused_past};
use crate::route::decoded;

const ROW_ID: &str = "id";
/// What a search names for every indexed text field of the record it reads, `contains(*, 'text')`, which a list names
/// field by field once it is read against that record, so the index never reads it.
const EVERY_TEXT_FIELD: &str = "*";

pub const SELECT: &str = "$select";
const FILTER: &str = "$filter";
const ORDER: &str = "$orderby";
pub const TOP: &str = "$top";
pub const COUNT: &str = "$count";
pub const EXPAND: &str = "$expand";
pub(crate) const CURSOR: &str = "$skiptoken";
const FROM: &str = "from";
/// The record type a page of changes is of.
pub const SET: &str = "set";
/// The index's position a page of changes starts after.
pub const AFTER: &str = "after";
pub const CHECK_ONLY: &str = "check_only";
/// The pair a binding's read names (S-AUTH-02).
pub const ISSUER: &str = "issuer";
pub const AUDIENCE: &str = "audience";
/// Short-lived per-upload CORS origin grant minted by `POST /$value` (S-DOOR-06, S-READ-08).
pub const ORIGIN_GRANT: &str = "origin_grant";

const WORD_TRUE: &str = "true";
const WORD_FALSE: &str = "false";

fn unknown_option(name: &str) -> ApiAnswer {
    refused_naming(Status::Malformed, "unknown_query_option", name)
}

fn bad_value(name: &str) -> ApiAnswer {
    refused_naming(Status::Malformed, "bad_query_value", name)
}

fn invalid_cursor() -> ApiAnswer {
    refused_naming(Status::Malformed, "invalid_cursor", CURSOR)
}

fn past_limit<A: Amount>(code: &str, name: &str, limit: Limit<A>) -> ApiAnswer {
    refused_past(Status::Malformed, code, Some(name), limit)
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Options {
    given: Vec<(String, String)>,
}

impl Options {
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

    pub fn position_from(&self) -> Result<u64, ApiAnswer> {
        self.only(&[FROM])?;
        match self.value(FROM) {
            Some(text) => text.parse().map_err(|_| bad_value(FROM)),
            None => Ok(0),
        }
    }

    /// The pair a binding's read names, by `issuer` and `audience`, each given once, and nothing else.
    pub fn pair(&self) -> Result<(String, String), ApiAnswer> {
        self.only(&[ISSUER, AUDIENCE])?;
        let one = |name: &str| self.value(name).map(str::to_owned).ok_or_else(|| bad_value(name));
        Ok((one(ISSUER)?, one(AUDIENCE)?))
    }

    pub fn none(&self) -> Result<(), ApiAnswer> {
        self.only(&[])
    }

    pub fn only(&self, names: &[&str]) -> Result<(), ApiAnswer> {
        match self.given.iter().find(|(name, _)| !names.contains(&name.as_str())) {
            Some((name, _)) => Err(unknown_option(name)),
            None => Ok(()),
        }
    }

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

    pub fn value(&self, name: &str) -> Option<&str> {
        self.given
            .iter()
            .find(|(held, _)| held == name)
            .map(|(_, value)| value.as_str())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PageAsked {
    pub after: Option<u64>,
    pub most: u64,
}

impl PageAsked {
    pub fn of(options: &Options) -> Result<Self, ApiAnswer> {
        options.only(&[TOP, CURSOR])?;
        let after = options
            .value(CURSOR)
            .map(|text| text.parse().map_err(|_| invalid_cursor()))
            .transpose()?;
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Literal {
    Text,
    Number,
    Yes,
    Null,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Comparison {
    field: String,
    literal: Literal,
    /// A text search, which only a text field takes.
    searches: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Expansion {
    name: String,
    below: Vec<Expansion>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ListAsk {
    select: Vec<String>,
    compared: Vec<Comparison>,
    ordered: Vec<String>,
    expanded: Vec<Expansion>,
    /// What its app's index reads of it.
    index: Box<IndexParts>,
}

/// What a list's index reads of it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct IndexParts {
    /// The filter as the index reads it, its literals kept (S-READ-04).
    filter: Option<Filter>,
    /// Each field to order by, and whether downward.
    order: Vec<(String, bool)>,
    top: Option<u64>,
    count: bool,
    /// Where the page asked for starts: the cursor a page before it named, as bytes.
    after: Option<Vec<u8>>,
    /// The options as given but the cursor, each written back as a query's part, for the next page's link.
    query: Vec<(String, String)>,
}

/// What a list asks of its app's index, held to the IR already.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IndexAsk {
    pub filter: Option<Filter>,
    pub order: Vec<(String, bool)>,
    pub top: u64,
    pub count: bool,
    pub after: Option<Vec<u8>>,
    /// The link to the page after a cursor, as `?<query>&$skiptoken=` before it.
    pub next_before: String,
}

/// The bytes a cursor names, written as lower-case hex, two digits a byte.
fn cursor_bytes(text: &str) -> Option<Vec<u8>> {
    let (pairs, odd) = text.as_bytes().as_chunks::<{ size_of::<u16>() }>();
    let lower_hex = |letter: u8| letter.is_ascii_digit() || (b'a'..=b'f').contains(&letter);
    if pairs.is_empty() || !odd.is_empty() || !text.bytes().all(lower_hex) {
        return None;
    }
    pairs
        .iter()
        .map(|pair| u8::from_str_radix(core::str::from_utf8(pair).ok()?, 16).ok())
        .collect()
}

/// A query's part, written as a URL takes it: what is not a letter, a digit or `-._~$` goes as `%XX`.
fn encoded(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~' | b'$' | b'\'') {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

pub const LIST_OPTIONS: &[&str] = &[SELECT, FILTER, ORDER, TOP, COUNT, EXPAND, CURSOR];

impl ListAsk {
    pub fn of(options: &Options) -> Result<Self, ApiAnswer> {
        options.only(LIST_OPTIONS)?;
        let after = options
            .value(CURSOR)
            .map(|text| cursor_bytes(text).ok_or_else(invalid_cursor))
            .transpose()?;
        let mut top = None;
        if let Some(text) = options.value(TOP) {
            let rows = text.parse::<u64>().map_err(|_| bad_value(TOP))?;
            if rows == 0 {
                return Err(bad_value(TOP));
            }
            if PAGE_ROWS.within(Count(rows)).is_err() {
                return Err(past_limit("top_past_its_limit", TOP, PAGE_ROWS));
            }
            top = Some(rows);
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
        let mut order = Vec::new();
        for item in list(ORDER) {
            let mut words = item.split_whitespace();
            let (field, way) = (words.next(), words.next());
            let way_is_one = matches!(way, None | Some("asc" | "desc"));
            match field {
                Some(field) if way_is_one && words.next().is_none() => {
                    ordered.push(field.to_owned());
                    order.push((field.to_owned(), way == Some("desc")));
                }
                Some(_) | None => return Err(bad_value(ORDER)),
            }
        }
        let (compared, filter) = match options.value(FILTER) {
            Some(text) => {
                let (compared, filter) = comparisons_of(text)?;
                (compared, Some(filter))
            }
            None => (Vec::new(), None),
        };
        let expanded = match options.value(EXPAND) {
            Some(text) => expansions_of(text)?,
            None => Vec::new(),
        };
        let query = options
            .given
            .iter()
            .filter(|(name, _)| name != CURSOR)
            .cloned()
            .collect();
        Ok(Self {
            select,
            compared,
            ordered,
            expanded,
            index: Box::new(IndexParts {
                filter,
                order,
                top,
                count: options.value(COUNT) == Some(WORD_TRUE),
                after,
                query,
            }),
        })
    }

    /// What this list asks of its app's index, its searches of every text field (`*`) naming each indexed text field
    /// of this record type, or none when it has such a search and no record type to name them from.
    #[must_use]
    pub fn of_the_index(&self, record: Option<&Record>) -> Option<IndexAsk> {
        let parts = &self.index;
        let filter = match &parts.filter {
            Some(filter) => Some(each_text_field_named(filter, record)?),
            None => None,
        };
        let mut next_before = String::from("?");
        for (name, value) in &parts.query {
            next_before.push_str(&encoded(name));
            next_before.push('=');
            next_before.push_str(&encoded(value));
            next_before.push('&');
        }
        next_before.push_str(CURSOR);
        next_before.push('=');
        Some(IndexAsk {
            filter,
            order: parts.order.clone(),
            top: parts.top.unwrap_or(PAGE_ROWS.value().0),
            count: parts.count,
            after: parts.after.clone(),
            next_before,
        })
    }

    /// A page of changes asks a record type, a filter, how many rows and the position it starts after; a list's
    /// other options it refuses as unknown.
    pub fn of_changes(options: &Options) -> Result<(Name, Self, Option<u64>), ApiAnswer> {
        options.only(&[SET, FILTER, TOP, AFTER])?;
        let set = options
            .value(SET)
            .ok_or_else(|| refused_naming(Status::Malformed, "missing_query_option", SET))?;
        let set = Name::parse(set).map_err(|_| bad_value(SET))?;
        let after = options
            .value(AFTER)
            .map(|text| text.parse::<u64>().map_err(|_| bad_value(AFTER)))
            .transpose()?;
        let kept: Vec<(String, String)> = options
            .given
            .iter()
            .filter(|(name, _)| name == FILTER || name == TOP)
            .cloned()
            .collect();
        let ask = Self::of(&Options { given: kept })?;
        Ok((set, ask, after))
    }

    pub fn select(&self) -> &[String] {
        &self.select
    }

    pub fn expands(&self) -> bool {
        !self.expanded.is_empty()
    }

    pub fn is_plain(&self) -> bool {
        self.select.is_empty() && self.compared.is_empty() && self.ordered.is_empty() && self.expanded.is_empty()
    }

    pub fn held_to(&self, app: &App, record: &Record) -> Result<(), ApiAnswer> {
        for name in &self.select {
            if !is_row_field(record, name) {
                return Err(refused_naming(Status::Malformed, "unknown_property", name));
            }
        }
        for name in &self.ordered {
            indexed(record, name, ORDER)?;
        }
        for comparison in &self.compared {
            if comparison.searches && comparison.field == EVERY_TEXT_FIELD {
                if text_fields(record).next().is_none() {
                    return Err(refused_naming(Status::Malformed, "not_a_text_field", EVERY_TEXT_FIELD));
                }
                continue;
            }
            if comparison.searches {
                if !is_row_field(record, &comparison.field) {
                    return Err(refused_naming(Status::Malformed, "unknown_property", &comparison.field));
                }
                let searchable =
                    field_named(record, &comparison.field).is_some_and(|field| field.ty.is_text_searchable());
                if !searchable {
                    return Err(refused_naming(Status::Malformed, "not_a_text_field", &comparison.field));
                }
                continue;
            }
            indexed(record, &comparison.field, FILTER)?;
            if !literal_fits(record, comparison) {
                return Err(bad_value(FILTER));
            }
        }
        expansions_held_to(&self.expanded, app, record, DepthLeft::of(RECURSION))
    }
}

/// Each searchable text field of this record type (`Text` or `Opt[Text]`), by name: what a search of every text
/// field (`*`) reads (never `id`, `status`, or stamps).
fn text_fields(record: &Record) -> impl Iterator<Item = String> + '_ {
    record
        .fields
        .iter()
        .filter(|field| field.ty.is_text_searchable())
        .map(|field| field.name.as_str().to_owned())
}

/// This filter with each search of every text field naming this record type's indexed text fields instead, or none
/// when it holds such a search and there is no record type to name them from.
fn each_text_field_named(filter: &Filter, record: Option<&Record>) -> Option<Filter> {
    let each = |all: &[Filter]| {
        all.iter()
            .map(|one| each_text_field_named(one, record))
            .collect::<Option<_>>()
    };
    Some(match filter {
        Filter::Every(all) => Filter::Every(each(all)?),
        Filter::Either(all) => Filter::Either(each(all)?),
        Filter::Not(one) => Filter::Not(alloc_box(each_text_field_named(one, record)?)),
        Filter::Search { fields, text, how } if fields.iter().any(|field| field == EVERY_TEXT_FIELD) => {
            Filter::Search {
                fields: text_fields(record?).collect(),
                text: text.clone(),
                how: *how,
            }
        }
        Filter::Search { .. } | Filter::Compare { .. } | Filter::Within { .. } => filter.clone(),
    })
}

fn is_row_field(record: &Record, name: &str) -> bool {
    name == ROW_ID || STAMP_NAMES.contains(&name) || field_named(record, name).is_some()
}

fn field_named<'a>(record: &'a Record, name: &str) -> Option<&'a Field> {
    let name = Name::parse(name).ok()?;
    record.field(&name)
}

fn indexed(record: &Record, name: &str, option: &str) -> Result<(), ApiAnswer> {
    if name == ROW_ID || STAMP_NAMES.contains(&name) {
        return Ok(());
    }
    let Some(field) = field_named(record, name) else {
        return Err(refused_naming(Status::Malformed, "unknown_property", name));
    };
    if field.ty.is_indexable_scalar() {
        return Ok(());
    }
    Err(bad_value(option))
}

fn literal_fits(record: &Record, comparison: &Comparison) -> bool {
    if comparison.literal == Literal::Null {
        return true;
    }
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
    let ty = field.ty.optional_inner().unwrap_or(&field.ty);
    match ty {
        Type::Bool => comparison.literal == Literal::Yes,
        Type::Int | Type::Time | Type::Milliseconds => comparison.literal == Literal::Number,
        Type::Text | Type::Id(_) | Type::ForeignId(_) | Type::User => comparison.literal == Literal::Text,
        Type::Sum(_) if ty.is_unit_sum() => comparison.literal == Literal::Text,
        Type::Sum(_)
        | Type::Blob
        | Type::Bytes
        | Type::Record(_)
        | Type::List(_)
        | Type::Set(_)
        | Type::Map(..)
        | Type::Principal => false,
    }
}

fn comparisons_of(text: &str) -> Result<(Vec<Comparison>, Filter), ApiAnswer> {
    let mut reader = FilterReader {
        words: filter_words(text).ok_or_else(|| bad_value(FILTER))?,
        at: 0,
        found: Vec::new(),
        terms: 0,
    };
    let filter = reader
        .either(DepthLeft::of(RECURSION))
        .ok_or_else(|| bad_value(FILTER))?;
    if reader.words.get(reader.at).is_some() {
        return Err(bad_value(FILTER));
    }
    let terms = u64::try_from(reader.terms).unwrap_or(u64::MAX);
    if FILTER_TERMS.within(Count(terms)).is_err() {
        return Err(past_limit("filter_past_its_bounds", FILTER, FILTER_TERMS));
    }
    Ok((reader.found, filter))
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum FilterWord {
    Plain(String),
    Quoted(String),
    Open,
    Close,
    Comma,
}

fn filter_words(text: &str) -> Option<Vec<FilterWord>> {
    let mut words = Vec::new();
    let mut letters = text.chars().peekable();
    while let Some(letter) = letters.next() {
        match letter {
            ' ' | '\t' => {}
            '(' => words.push(FilterWord::Open),
            ')' => words.push(FilterWord::Close),
            ',' => words.push(FilterWord::Comma),
            '\'' => {
                let mut quoted = String::new();
                loop {
                    let letter = letters.next()?;
                    if letter == '\'' {
                        if letters.peek() != Some(&'\'') {
                            break;
                        }
                        letters.next();
                    }
                    quoted.push(letter);
                }
                words.push(FilterWord::Quoted(quoted));
            }
            first => {
                let mut word = String::from(first);
                while let Some(next) = letters.peek().copied() {
                    if matches!(next, ' ' | '\t' | '(' | ')' | '\'' | ',') {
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
    /// Each field the filter compares or searches, as the record it reads must hold it.
    found: Vec<Comparison>,
    /// How many comparisons it holds, against `FILTER_TERMS`: one for each literal it compares a field with, and one
    /// for each search, however many fields the search reads.
    terms: usize,
}

impl FilterReader {
    fn advance(&mut self) {
        self.at = self.at.saturating_add(1);
    }

    fn past_keyword(&mut self, keyword: &str) -> bool {
        let found = matches!(self.words.get(self.at), Some(FilterWord::Plain(word)) if word == keyword);
        if found {
            self.advance();
        }
        found
    }

    fn either(&mut self, depth: DepthLeft) -> Option<Filter> {
        let below = depth.deeper().ok()?;
        let mut any = vec![self.all_terms(below.child())?];
        while self.past_keyword("or") {
            any.push(self.all_terms(below.child())?);
        }
        Some(if any.len() == 1 {
            any.pop()?
        } else {
            Filter::Either(any)
        })
    }

    fn all_terms(&mut self, depth: DepthLeft) -> Option<Filter> {
        let below = depth.deeper().ok()?;
        let mut every = vec![self.term(below.child())?];
        while self.past_keyword("and") {
            every.push(self.term(below.child())?);
        }
        Some(if every.len() == 1 {
            every.pop()?
        } else {
            Filter::Every(every)
        })
    }

    fn next_is(&self, word: &FilterWord) -> bool {
        self.words.get(self.at) == Some(word)
    }

    /// One literal, as a filter writes it: a quoted text, `true` or `false`, a whole number, or `null`.
    fn literal(&mut self) -> Option<(Literal, Given)> {
        let read = match self.words.get(self.at)? {
            FilterWord::Quoted(text) => (Literal::Text, Given::Text(text.clone())),
            FilterWord::Plain(word) if word == WORD_TRUE => (Literal::Yes, Given::Yes(true)),
            FilterWord::Plain(word) if word == WORD_FALSE => (Literal::Yes, Given::Yes(false)),
            FilterWord::Plain(word) if word == "null" => (Literal::Null, Given::Null),
            FilterWord::Plain(word) => (Literal::Number, Given::Number(word.parse::<i128>().ok()?)),
            FilterWord::Open | FilterWord::Close | FilterWord::Comma => return None,
        };
        self.advance();
        Some(read)
    }

    /// The fields a search reads: one field, `*` for every indexed text field, or a list of fields in parentheses,
    /// never empty and naming no field twice.
    fn searched_fields(&mut self) -> Option<Vec<String>> {
        if let Some(FilterWord::Plain(field)) = self.words.get(self.at).cloned() {
            self.advance();
            return Some(vec![field]);
        }
        self.next_is(&FilterWord::Open).then_some(())?;
        self.advance();
        let mut fields: Vec<String> = Vec::new();
        let mut seen = std::collections::BTreeSet::new();
        loop {
            let Some(FilterWord::Plain(field)) = self.words.get(self.at).cloned() else {
                return None;
            };
            self.advance();
            if field == EVERY_TEXT_FIELD || !seen.insert(field.clone()) {
                return None;
            }
            fields.push(field);
            if self.next_is(&FilterWord::Comma) {
                self.advance();
                continue;
            }
            self.next_is(&FilterWord::Close).then_some(())?;
            self.advance();
            return Some(fields);
        }
    }

    fn term(&mut self, depth: DepthLeft) -> Option<Filter> {
        let below = depth.deeper().ok()?;
        if self.next_is(&FilterWord::Open) {
            self.advance();
            let inside = self.either(below.child())?;
            let closes = self.next_is(&FilterWord::Close);
            self.advance();
            return closes.then_some(inside);
        }
        if self.past_keyword("not") {
            return Some(Filter::Not(alloc_box(self.term(below.child())?)));
        }
        let Some(FilterWord::Plain(word)) = self.words.get(self.at).cloned() else {
            return None;
        };
        self.advance();
        // `contains(field, 'text')`: a text field holds this text, and `startswith(field, 'text')` begins with it, each
        // ignoring case. In place of the field, `(a, b)` searches each of these fields and `*` each indexed text field,
        // any one of which may hold it.
        let how = match word.as_str() {
            "contains" => Some(Searched::Contains),
            "startswith" => Some(Searched::StartsWith),
            _ => None,
        };
        if let Some(how) = how {
            (self.next_is(&FilterWord::Open)).then_some(())?;
            self.advance();
            let fields = self.searched_fields()?;
            self.next_is(&FilterWord::Comma).then_some(())?;
            self.advance();
            let Some(FilterWord::Quoted(text)) = self.words.get(self.at).cloned() else {
                return None;
            };
            self.advance();
            self.next_is(&FilterWord::Close).then_some(())?;
            self.advance();
            self.found.extend(fields.iter().map(|field| Comparison {
                field: field.clone(),
                literal: Literal::Text,
                searches: true,
            }));
            self.terms = self.terms.saturating_add(1);
            return Some(Filter::Search { fields, text, how });
        }
        let field = word;
        let Some(FilterWord::Plain(operator)) = self.words.get(self.at).cloned() else {
            return None;
        };
        self.advance();
        // `field in ('a', 'b')`: the field is one of these.
        if operator == "in" {
            self.next_is(&FilterWord::Open).then_some(())?;
            self.advance();
            let mut among = Vec::new();
            loop {
                let (literal, given) = self.literal()?;
                self.found.push(Comparison {
                    field: field.clone(),
                    literal,
                    searches: false,
                });
                self.terms = self.terms.saturating_add(1);
                among.push(given);
                if self.next_is(&FilterWord::Comma) {
                    self.advance();
                    continue;
                }
                self.next_is(&FilterWord::Close).then_some(())?;
                self.advance();
                return Some(Filter::Within { field, among });
            }
        }
        let compared = match operator.as_str() {
            "eq" => Compared::Eq,
            "ne" => Compared::Ne,
            "gt" => Compared::Gt,
            "ge" => Compared::Ge,
            "lt" => Compared::Lt,
            "le" => Compared::Le,
            _ => return None,
        };
        let (literal, given) = self.literal()?;
        let ordering_of_null = literal == Literal::Null && !matches!(compared, Compared::Eq | Compared::Ne);
        if ordering_of_null {
            return None;
        }
        self.found.push(Comparison {
            field: field.clone(),
            literal,
            searches: false,
        });
        self.terms = self.terms.saturating_add(1);
        Some(Filter::Compare {
            field,
            compared,
            literal: given,
        })
    }
}

fn alloc_box(filter: Filter) -> Box<Filter> {
    Box::new(filter)
}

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
        | Type::Bytes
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
