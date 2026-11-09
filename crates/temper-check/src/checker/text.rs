//! The language's text: S-expressions, a question's commands and terms. Nothing here is trusted to
//! mean more than what the checker builds from it, and every term it reads goes through the sorted
//! constructors of `temper_step::terms`.
//!
//! A question is a list of declarations and facts in a subset of SMT-LIB, so a solver can read it as
//! it stands: `declare-sort`, `declare-const`, `declare-fun`, `declare-datatype` and `assert`. Anything
//! else is refused as unsupported, a definition included, since a fact must state the whole of what it
//! says.
//!
//! A proof is judged against what the reader here reads, and a stored proof asks no solver. So a question
//! has to mean to this reader what it means to cvc5 and Z3, and text they could read otherwise is refused:
//! a quoted name, a character past printable ASCII, a constructor or selector named as a solver's own function,
//! and what they refuse. `both/signatures.txt` under `proofs/lean/checker` holds the shapes, and what each solver
//! says of them.
//!
//! `checks/49-core-proofs` proves this file with Verus, as it stands: the reader ends, stays in its bounds and
//! can't panic, what it takes is the grammar the marks below state, and each term it makes and each thing it declares
//! is what that text says, as Lean's `Term` and `Signature` have it. A text in that grammar it refuses only for what
//! the arena can't hold, which `arena_refusal` and `blames_command` say. Those are claims about this code and that
//! grammar. No proof can say that cvc5 and Z3 read the grammar's language as this reader does, since neither is
//! modelled. That stays differential testing, over a language kept small enough to test.

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use temper_ir::limits::{Below, DepthLeft, Levels, Limit, RECURSION};
use temper_step::terms::{
    BOOL, ConstructorDeclaration, FieldDeclaration, INT, Node, Op, Quantifier, SortId, TermError, TermId, Terms,
};

use super::Why;
use super::hash::{Hash, sha256};

/*@ use alloc::boxed::Box; @*/
/*@ use temper_step::terms::{Head, NameId, Signature, Tm, Ty, V, declarations_are_lawful, is_said_before, keys_are_lawful, name_said, op_named, says_each_name_once, sort_of, vars_of}; @*/
/*@ use super::steps::names_are_ordered; @*/
/*@ use vstd::std_specs::iter::*; @*/
/*@ use vstd::string::*; @*/
/*@ use vstd::utf8::*; @*/

/*@ data { @*/

/// One S-expression.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sexp<'a> {
    /// A word: a name, a number or an operator.
    Word(&'a str),
    /// A quoted string.
    Quoted(&'a str),
    List(Vec<Sexp<'a>>),
}

/*@ } @*/

/*@ verus! { @*/

impl<'a> Sexp<'a> {
    /// The word this is, if it is one.
    pub fn word(&self) -> Option<&'a str> /*@ named found @*/
    /*@
        ensures
            found == (match *self {
                Sexp::Word(word) => Some(word),
                Sexp::Quoted(_) | Sexp::List(_) => None::<&'a str>,
            }),
    @*/ {
        if let Sexp::Word(word) = self { Some(word) } else { None }
    }

    /// The list this is, if it is one.
    pub fn list(&self) -> Option<&[Sexp<'a>]> /*@ named found @*/
    /*@
        ensures
            match *self {
                Sexp::List(items) => found matches Some(held) && held@ == items@,
                Sexp::Word(_) | Sexp::Quoted(_) => found is None,
            },
    @*/ {
        if let Sexp::List(items) = self {
            Some(items.as_slice())
        } else {
            None
        }
    }
}

/*@
// ---- the grammar of S-expressions ----
//
//   text    ::= blank (sexp blank)*
//   blank   ::= (whitespace | comment)*
//   comment ::= ';' (any but a line's end)* (a line's end | the text's end)
//   sexp    ::= '(' blank (sexp blank)* ')'   at most as deep as the limit says
//             | '"' (any but '"')* '"'
//             | word
//   word    ::= (any but whitespace, '(', ')', ';' or '"')+
//
// It is written below over a text's bytes in UTF-8, as functions that read from a place, since a word goes on
// for as long as it can and so no two readings of one text exist. `read_sexps_by` takes exactly what `all_at`
// takes, and reads what it reads.

/// How many bytes of whitespace start here: what `char::is_whitespace` takes, Unicode's `White_Space`, in UTF-8.
/// That this table is that one is read against `vstd`'s `is_white_space`, not proved. A question holds only its space,
/// tab and line's end.
pub open spec fn whitespace_width(b: Seq<u8>, at: int) -> int {
    if 0 <= at < b.len() && (b'\x09' <= b[at] <= b'\x0D' || b[at] == b'\x20') {
        1
    } else if 0 <= at && at + 1 < b.len() && b[at] == b'\xC2' && (b[at + 1] == b'\x85' || b[at + 1] == b'\xA0') {
        2
    } else if 0 <= at && at + 2 < b.len() && (
        (b[at] == b'\xE1' && b[at + 1] == b'\x9A' && b[at + 2] == b'\x80')
        || (b[at] == b'\xE3' && b[at + 1] == b'\x80' && b[at + 2] == b'\x80')
        || (b[at] == b'\xE2' && b[at + 1] == b'\x81' && b[at + 2] == b'\x9F')
        || (b[at] == b'\xE2' && b[at + 1] == b'\x80' && (
            b'\x80' <= b[at + 2] <= b'\x8A' || b[at + 2] == b'\xA8' || b[at + 2] == b'\xA9' || b[at + 2] == b'\xAF'
        ))
    ) {
        3
    } else {
        0
    }
}

/// Where `blank` ends, from here.
pub open spec fn past_blank(b: Seq<u8>, at: int) -> int
    decreases b.len() - at, 1int,
{
    if at < 0 || at >= b.len() {
        at
    } else if whitespace_width(b, at) > 0 {
        past_blank(b, at + whitespace_width(b, at))
    } else if b[at] == b';' {
        past_comment(b, at + 1)
    } else {
        at
    }
}

/// Where `blank` ends, from inside a comment.
pub open spec fn past_comment(b: Seq<u8>, at: int) -> int
    decreases b.len() - at, 0int,
{
    if at < 0 || at >= b.len() {
        at
    } else if b[at] == b'\n' {
        past_blank(b, at + 1)
    } else {
        past_comment(b, at + 1)
    }
}

/// Whether a word stops at this byte.
pub open spec fn ends_word(b: Seq<u8>, at: int) -> bool {
    whitespace_width(b, at) > 0 || b[at] == b'(' || b[at] == b')' || b[at] == b';' || b[at] == b'"'
}

/// Where the word going on here ends.
pub open spec fn word_end(b: Seq<u8>, at: int) -> int
    decreases b.len() - at,
{
    if at < 0 || at >= b.len() || ends_word(b, at) {
        at
    } else {
        word_end(b, at + 1)
    }
}

/// Where the next `"` is, from here.
pub open spec fn quote_at(b: Seq<u8>, at: int) -> Option<int>
    decreases b.len() - at,
{
    if at < 0 || at >= b.len() {
        None
    } else if b[at] == b'"' {
        Some(at)
    } else {
        quote_at(b, at + 1)
    }
}

/// One S-expression as the grammar reads it, its text in bytes.
pub ghost enum Read {
    Word(Seq<u8>),
    Quoted(Seq<u8>),
    List(Seq<Read>),
}

/// The S-expression that starts here, and where it ends, with `left` levels of lists to go.
pub open spec fn one_at(b: Seq<u8>, at: int, left: nat) -> Option<(Read, int)>
    decreases b.len() - at, 0int,
{
    if at < 0 || at >= b.len() {
        None
    } else if b[at] == b'(' {
        if left == 0 {
            None
        } else {
            match items_at(b, at + 1, (left - 1) as nat) {
                Some((items, end)) => Some((Read::List(items), end)),
                None => None,
            }
        }
    } else if b[at] == b'"' {
        match quote_at(b, at + 1) {
            Some(end) => Some((Read::Quoted(b.subrange(at + 1, end)), end + 1)),
            None => None,
        }
    } else if b[at] == b')' {
        None
    } else {
        Some((Read::Word(b.subrange(at, word_end(b, at))), word_end(b, at)))
    }
}

/// What a list holds from here to its `)`, and where it ends. Blank space takes no bytes back and each item
/// takes at least one, which `past_blank_goes_on` and `one_at_goes_on` say: the two checks here never refuse.
pub open spec fn items_at(b: Seq<u8>, at: int, left: nat) -> Option<(Seq<Read>, int)>
    decreases b.len() - at, 1int,
{
    let start = past_blank(b, at);
    if start < at || start >= b.len() {
        None
    } else if b[start] == b')' {
        Some((Seq::empty(), start + 1))
    } else {
        match one_at(b, start, left) {
            Some((item, after)) => if after <= start || after > b.len() {
                None
            } else {
                match items_at(b, after, left) {
                    Some((items, end)) => Some((seq![item] + items, end)),
                    None => None,
                }
            },
            None => None,
        }
    }
}

/// The S-expressions of a text from here on, each with `top` levels of lists to go.
pub open spec fn all_at(b: Seq<u8>, at: int, top: nat) -> Option<Seq<Read>>
    decreases b.len() - at,
{
    let start = past_blank(b, at);
    if start < at {
        None
    } else if start >= b.len() {
        Some(Seq::empty())
    } else {
        match one_at(b, start, top) {
            Some((one, after)) => if after <= start || after > b.len() {
                None
            } else {
                match all_at(b, after, top) {
                    Some(rest) => Some(seq![one] + rest),
                    None => None,
                }
            },
            None => None,
        }
    }
}

/// What an `Sexp` is, in the grammar's terms.
pub open spec fn shape(sexp: Sexp) -> Read
    decreases sexp, 0int,
{
    match sexp {
        Sexp::Word(word) => Read::Word(word.spec_bytes()),
        Sexp::Quoted(quoted) => Read::Quoted(quoted.spec_bytes()),
        Sexp::List(items) => Read::List(shapes(items@, items@.len() as int)),
    }
}

/// What the first `upto` of these are, in the grammar's terms.
pub open spec fn shapes(items: Seq<Sexp>, upto: int) -> Seq<Read>
    decreases items, if upto <= 0 { 0nat } else { upto as nat },
{
    if upto <= 0 || upto > items.len() {
        Seq::empty()
    } else {
        shapes(items, upto - 1).push(shape(items[upto - 1]))
    }
}

/// Whether what these say is what those bytes say.
pub open spec fn holds_bytes(piece: &str, b: Seq<u8>, from: int, to: int) -> bool {
    piece.spec_bytes() == b.subrange(from, to)
}

// ---- what the code reads by ----

/// Nothing goes back, and past a text's end nothing moves.
proof fn past_blank_goes_on(b: Seq<u8>, at: int)
    requires
        0 <= at <= b.len(),
    ensures
        at <= past_blank(b, at) <= b.len(),
    decreases b.len() - at, 1int,
{
    if at < b.len() {
        if whitespace_width(b, at) > 0 {
            past_blank_goes_on(b, at + whitespace_width(b, at));
        } else if b[at] == b';' {
            past_comment_goes_on(b, at + 1);
        }
    }
}

proof fn past_comment_goes_on(b: Seq<u8>, at: int)
    requires
        0 <= at <= b.len(),
    ensures
        at <= past_comment(b, at) <= b.len(),
    decreases b.len() - at, 0int,
{
    if at < b.len() {
        if b[at] == b'\n' {
            past_blank_goes_on(b, at + 1);
        } else {
            past_comment_goes_on(b, at + 1);
        }
    }
}

proof fn word_end_goes_on(b: Seq<u8>, at: int)
    requires
        0 <= at <= b.len(),
    ensures
        at <= word_end(b, at) <= b.len(),
    decreases b.len() - at,
{
    if at < b.len() && !ends_word(b, at) {
        word_end_goes_on(b, at + 1);
    }
}

proof fn quote_at_goes_on(b: Seq<u8>, at: int)
    requires
        0 <= at <= b.len(),
    ensures
        quote_at(b, at) matches Some(end) ==> at <= end < b.len() && b[end] == b'"',
    decreases b.len() - at,
{
    if at < b.len() && b[at] != b'"' {
        quote_at_goes_on(b, at + 1);
    }
}

/// Adding an item leaves what came before it as it was.
proof fn shapes_of_a_prefix(items: Seq<Sexp>, item: Sexp, upto: int)
    requires
        0 <= upto <= items.len(),
    ensures
        shapes(items.push(item), upto) == shapes(items, upto),
    decreases upto,
{
    if upto > 0 {
        shapes_of_a_prefix(items, item, upto - 1);
        assert(items.push(item)[upto - 1] == items[upto - 1]);
    }
}

/// What the items so far and the rest of a list say, together.
pub open spec fn after_these(these: Seq<Read>, rest: Option<(Seq<Read>, int)>) -> Option<(Seq<Read>, int)> {
    match rest {
        Some((items, end)) => Some((these + items, end)),
        None => None,
    }
}
@*/

/// The piece of a text between these bytes.
fn piece(text: &str, from: usize, to: usize) -> Result<&str, Why> /*@ named found @*/
/*@
    requires
        from <= to <= text.spec_bytes().len(),
    ensures
        match found {
            Ok(held) => holds_bytes(held, text.spec_bytes(), from as int, to as int),
            Err(_) => !is_char_boundary(text.spec_bytes(), from as int) || !is_char_boundary(text.spec_bytes(), to as int),
        },
@*/ {
    /*@ let ghost bytes = text.spec_bytes(); @*/
    /*@ proof { encode_utf8_valid_utf8(text@); } @*/
    if !text.is_char_boundary(from) {
        return Err(Why::Malformed);
    }
    let (_, rest) = text.split_at(from);
    let length = to.saturating_sub(from);
    /*@ proof { an_edge_stays_an_edge(bytes, from as int, to as int); } @*/
    if !rest.is_char_boundary(length) {
        return Err(Why::Malformed);
    }
    let (held, _) = rest.split_at(length);
    /*@ proof { assert(held.spec_bytes() =~= bytes.subrange(from as int, to as int)); } @*/
    Ok(held)
}

/// Where the whitespace that starts here ends, if any does.
fn past_whitespace(bytes: &[u8], at: usize) -> Option<usize> /*@ named past @*/
/*@
    requires
        at < bytes@.len() <= usize::MAX,
    ensures
        match past {
            Some(after) => whitespace_width(bytes@, at as int) > 0 && after == at + whitespace_width(bytes@, at as int),
            None => whitespace_width(bytes@, at as int) == 0,
        },
@*/ {
    // Nearly every byte is ASCII and no space, and such a byte says all there is to say.
    if matches!(bytes.get(at), Some(b'!'..=b'\x7F')) {
        return None;
    }
    let second = at.saturating_add(1);
    let third = second.saturating_add(1);
    match (bytes.get(at), bytes.get(second), bytes.get(third)) {
        (Some(b'\x09'..=b'\x0D' | b'\x20'), _, _) => Some(second),
        (Some(b'\xC2'), Some(b'\x85' | b'\xA0'), _) => Some(third),
        (Some(b'\xE1'), Some(b'\x9A'), Some(b'\x80'))
        | (Some(b'\xE3'), Some(b'\x80'), Some(b'\x80'))
        | (Some(b'\xE2'), Some(b'\x81'), Some(b'\x9F')) => Some(third.saturating_add(1)),
        (Some(b'\xE2'), Some(b'\x80'), Some(b'\x80'..=b'\x8A' | b'\xA8' | b'\xA9' | b'\xAF')) => {
            Some(third.saturating_add(1))
        }
        _ => None,
    }
}

/// Past a comment's end, from inside it.
fn past_line(bytes: &[u8], from: usize) -> usize /*@ named past @*/
/*@
    requires
        from <= bytes@.len(),
    ensures
        from <= past <= bytes@.len(),
        past_comment(bytes@, from as int) == past_blank(bytes@, past as int),
@*/ {
    let mut at = from;
    while at < bytes.len()
    /*@
        invariant
            from <= at <= bytes@.len(),
            past_comment(bytes@, from as int) == past_comment(bytes@, at as int),
        decreases bytes@.len() - at,
    @*/
    {
        let after = at.saturating_add(1);
        if matches!(bytes.get(at), Some(b'\n')) {
            return after;
        }
        at = after;
    }
    at
}

/// Past whitespace and comments.
fn skip_blank(bytes: &[u8], from: usize) -> usize /*@ named past @*/
/*@
    requires
        from <= bytes@.len(),
    ensures
        past == past_blank(bytes@, from as int),
        from <= past <= bytes@.len(),
@*/ {
    let mut at = from;
    while at < bytes.len()
    /*@
        invariant
            from <= at <= bytes@.len(),
            past_blank(bytes@, from as int) == past_blank(bytes@, at as int),
        decreases bytes@.len() - at,
    @*/
    {
        if let Some(after) = past_whitespace(bytes, at) {
            at = after;
        } else if matches!(bytes.get(at), Some(b';')) {
            at = past_line(bytes, at.saturating_add(1));
        } else {
            return at;
        }
    }
    at
}

/// Where the word going on here ends.
fn end_of_word(bytes: &[u8], from: usize) -> usize /*@ named end @*/
/*@
    requires
        from <= bytes@.len(),
    ensures
        end == word_end(bytes@, from as int),
        from <= end <= bytes@.len(),
@*/ {
    let mut at = from;
    while at < bytes.len()
    /*@
        invariant
            from <= at <= bytes@.len(),
            word_end(bytes@, from as int) == word_end(bytes@, at as int),
        decreases bytes@.len() - at,
    @*/
    {
        // Nearly every byte of a word is ASCII that ends no word, and such a byte says all there is to say.
        if !matches!(bytes.get(at), Some(b'!' | b'#'..=b'\'' | b'*'..=b':' | b'<'..=b'\x7F'))
            && (past_whitespace(bytes, at).is_some() || matches!(bytes.get(at), Some(b'(' | b')' | b';' | b'"')))
        {
            return at;
        }
        at = at.saturating_add(1);
    }
    at
}

/// Where the next `"` is, from here.
fn next_quote(bytes: &[u8], from: usize) -> Option<usize> /*@ named quote @*/
/*@
    requires
        from <= bytes@.len(),
    ensures
        match quote {
            Some(end) => quote_at(bytes@, from as int) == Some(end as int),
            None => quote_at(bytes@, from as int) is None,
        },
@*/ {
    let mut at = from;
    while at < bytes.len()
    /*@
        invariant
            from <= at <= bytes@.len(),
            quote_at(bytes@, from as int) == quote_at(bytes@, at as int),
        decreases bytes@.len() - at,
    @*/
    {
        if matches!(bytes.get(at), Some(b'"')) {
            return Some(at);
        }
        at = at.saturating_add(1);
    }
    None
}

/*@
/// An edge of a text is an edge of what follows another of its edges.
proof fn an_edge_stays_an_edge(b: Seq<u8>, from: int, to: int)
    requires
        valid_utf8(b),
        is_char_boundary(b, from),
        0 <= from <= to <= b.len(),
    ensures
        is_char_boundary(b, to) ==> is_char_boundary(b.subrange(from, b.len() as int), to - from),
{
    valid_utf8_split(b, from);
    let rest = b.subrange(from, b.len() as int);
    assert(b[from..] =~= rest);
    is_char_boundary_start_end_of_seq(rest);
    if to < b.len() {
        is_char_boundary_iff_not_is_continuation_byte(b, to);
        is_char_boundary_iff_not_is_continuation_byte(rest, to - from);
        assert(rest[to - from] == b[to]);
    }
}

/// A text's bytes are UTF-8, and each character ends on a character's edge.
proof fn edge_past_a_character(b: Seq<u8>, at: int)
    requires
        valid_utf8(b),
        is_char_boundary(b, at),
        0 <= at < b.len(),
    ensures
        is_char_boundary(b, at + length_of_first_scalar(b.subrange(at, b.len() as int))),
    decreases b.len(),
{
    reveal_with_fuel(is_char_boundary, 2);
    if at == 0 {
        assert(b.subrange(0, b.len() as int) =~= b);
    } else {
        let width = length_of_first_scalar(b);
        assert(pop_first_scalar(b).subrange(at - width, pop_first_scalar(b).len() as int) =~= b.subrange(at, b.len() as int));
        edge_past_a_character(pop_first_scalar(b), at - width);
    }
}

proof fn edge_past_one_byte(b: Seq<u8>, at: int)
    requires
        valid_utf8(b),
        0 <= at < b.len(),
        b[at] < 0x80,
    ensures
        is_char_boundary(b, at + 1),
{
    is_char_boundary_iff_not_is_continuation_byte(b, at);
    edge_past_a_character(b, at);
    assert(b.subrange(at, b.len() as int)[0] == b[at]);
}

proof fn edge_past_whitespace(b: Seq<u8>, at: int)
    requires
        valid_utf8(b),
        is_char_boundary(b, at),
        0 <= at < b.len(),
        whitespace_width(b, at) > 0,
    ensures
        is_char_boundary(b, at + whitespace_width(b, at)),
{
    edge_past_a_character(b, at);
    assert(b.subrange(at, b.len() as int)[0] == b[at]);
}

proof fn edge_at_the_end_of_a_word(b: Seq<u8>, at: int)
    requires
        valid_utf8(b),
        0 <= at <= b.len(),
    ensures
        is_char_boundary(b, word_end(b, at)),
    decreases b.len() - at,
{
    is_char_boundary_start_end_of_seq(b);
    if at < b.len() {
        if ends_word(b, at) {
            is_char_boundary_iff_not_is_continuation_byte(b, at);
        } else {
            edge_at_the_end_of_a_word(b, at + 1);
        }
    }
}
@*/

/*@
/// What the texts so far and the rest of a text say, together.
pub open spec fn all_after_these(these: Seq<Read>, rest: Option<Seq<Read>>) -> Option<Seq<Read>> {
    match rest {
        Some(items) => Some(these + items),
        None => None,
    }
}

proof fn after_nothing(rest: Option<(Seq<Read>, int)>)
    ensures
        after_these(Seq::empty(), rest) == rest,
{
    if let Some((items, end)) = rest {
        assert(Seq::<Read>::empty() + items =~= items);
    }
}

proof fn all_after_nothing(rest: Option<Seq<Read>>)
    ensures
        all_after_these(Seq::empty(), rest) == rest,
{
    if let Some(items) = rest {
        assert(Seq::<Read>::empty() + items =~= items);
    }
}

proof fn after_one_more(these: Seq<Read>, one: Read, rest: Option<(Seq<Read>, int)>)
    ensures
        after_these(these, after_these(seq![one], rest)) == after_these(these.push(one), rest),
{
    if let Some((items, end)) = rest {
        assert(these + (seq![one] + items) =~= these.push(one) + items);
    }
}

proof fn all_after_one_more(these: Seq<Read>, one: Read, rest: Option<Seq<Read>>)
    ensures
        all_after_these(these, all_after_these(seq![one], rest)) == all_after_these(these.push(one), rest),
{
    if let Some(items) = rest {
        assert(these + (seq![one] + items) =~= these.push(one) + items);
    }
}

/// A place blank space stops at holds no blank space.
proof fn settled_means_no_blank(b: Seq<u8>, at: int)
    requires
        0 <= at < b.len(),
        past_blank(b, at) == at,
    ensures
        whitespace_width(b, at) == 0,
        b[at] != b';',
{
    if whitespace_width(b, at) > 0 {
        past_blank_goes_on(b, at + whitespace_width(b, at));
    } else if b[at] == b';' {
        past_comment_goes_on(b, at + 1);
    }
}

/// Blank space stops at what is no blank space.
proof fn past_blank_is_settled(b: Seq<u8>, at: int)
    requires
        0 <= at <= b.len(),
    ensures
        past_blank(b, past_blank(b, at)) == past_blank(b, at),
    decreases b.len() - at, 1int,
{
    if at < b.len() {
        if whitespace_width(b, at) > 0 {
            past_blank_is_settled(b, at + whitespace_width(b, at));
        } else if b[at] == b';' {
            past_comment_is_settled(b, at + 1);
        }
    }
}

proof fn past_comment_is_settled(b: Seq<u8>, at: int)
    requires
        0 <= at <= b.len(),
    ensures
        past_blank(b, past_comment(b, at)) == past_comment(b, at),
    decreases b.len() - at, 0int,
{
    if at < b.len() {
        if b[at] == b'\n' {
            past_blank_is_settled(b, at + 1);
        } else {
            past_comment_is_settled(b, at + 1);
        }
    }
}

/// Blank space ends on a character's edge, from one.
proof fn past_blank_edge(b: Seq<u8>, at: int)
    requires
        valid_utf8(b),
        0 <= at <= b.len(),
        is_char_boundary(b, at),
    ensures
        is_char_boundary(b, past_blank(b, at)),
    decreases b.len() - at, 1int,
{
    if at < b.len() {
        if whitespace_width(b, at) > 0 {
            edge_past_whitespace(b, at);
            past_blank_edge(b, at + whitespace_width(b, at));
        } else if b[at] == b';' {
            edge_past_one_byte(b, at);
            past_comment_edge(b, at + 1);
        }
    }
}

proof fn past_comment_edge(b: Seq<u8>, at: int)
    requires
        valid_utf8(b),
        0 <= at <= b.len(),
        is_char_boundary(b, at),
    ensures
        is_char_boundary(b, past_comment(b, at)),
    decreases b.len() - at, 0int,
{
    if at < b.len() {
        if b[at] == b'\n' {
            edge_past_one_byte(b, at);
            past_blank_edge(b, at + 1);
        } else {
            is_char_boundary_iff_not_is_continuation_byte(b, at);
            if at + 1 < b.len() {
                is_char_boundary_iff_not_is_continuation_byte(b, at + 1);
            }
            is_char_boundary_start_end_of_seq(b);
            past_comment_edge_anywhere(b, at + 1);
        }
    }
}

/// A comment's end is a character's edge, from anywhere in it: its line's end, or the text's.
proof fn past_comment_edge_anywhere(b: Seq<u8>, at: int)
    requires
        valid_utf8(b),
        0 <= at <= b.len(),
    ensures
        is_char_boundary(b, past_comment(b, at)),
    decreases b.len() - at,
{
    is_char_boundary_start_end_of_seq(b);
    if at < b.len() {
        if b[at] == b'\n' {
            edge_past_one_byte(b, at);
            past_blank_edge(b, at + 1);
        } else {
            past_comment_edge_anywhere(b, at + 1);
        }
    }
}
@*/

/// One S-expression, from a place that holds neither blank space nor a text's end.
fn read_one<'t>(text: &'t str, bytes: &[u8], at: usize, depth: DepthLeft) -> Result<(Sexp<'t>, usize), Why> /*@ named read @*/
/*@
    requires
        bytes@ == text.spec_bytes(),
        at < bytes@.len(),
        past_blank(bytes@, at as int) == at,
        is_char_boundary(bytes@, at as int),
    ensures
        match read {
            Ok((one, after)) => {
                &&& one_at(bytes@, at as int, depth.levels()) == Some((shape(one), after as int))
                &&& at < after <= bytes@.len()
                &&& is_char_boundary(bytes@, after as int)
            },
            Err(_) => one_at(bytes@, at as int, depth.levels()) is None,
        },
    decreases depth.levels(),
@*/ {
    /*@ proof { encode_utf8_valid_utf8(text@); } @*/
    let first = bytes.get(at);
    let after_first = at.saturating_add(1);
    /*@ proof { assert(at + 1 <= bytes.len()); } @*/
    if matches!(first, Some(b'(')) {
        /*@ let ghost left = depth.levels(); @*/
        let below = depth.deeper()?;
        let mut items = Vec::new();
        let mut rest = after_first;
        /*@
        proof {
            edge_past_one_byte(bytes@, at as int);
            assert(shapes(items@, 0) =~= Seq::<Read>::empty());
            after_nothing(items_at(bytes@, rest as int, below.levels()));
        }
        @*/
        loop
        /*@
            invariant
                bytes@ == text.spec_bytes(),
                valid_utf8(bytes@),
                at < rest <= bytes@.len(),
                is_char_boundary(bytes@, rest as int),
                bytes@[at as int] == b'(',
                left == depth.levels(),
                left > 0,
                below.levels() == left - 1,
                items_at(bytes@, at + 1, below.levels())
                    == after_these(shapes(items@, items@.len() as int), items_at(bytes@, rest as int, below.levels())),
            decreases bytes@.len() - rest,
        @*/
        {
            let start = skip_blank(bytes, rest);
            /*@ proof { past_blank_edge(bytes@, rest as int); past_blank_is_settled(bytes@, rest as int); } @*/
            if start >= bytes.len() {
                return Err(Why::Malformed);
            }
            if matches!(bytes.get(start), Some(b')')) {
                /*@ proof { edge_past_one_byte(bytes@, start as int); assert(shapes(items@, items@.len() as int) + Seq::<Read>::empty() =~= shapes(items@, items@.len() as int)); } @*/
                return Ok((Sexp::List(items), start.saturating_add(1)));
            }
            /*@ let ghost before = items@; @*/
            let (item, after) = read_one(text, bytes, start, below.child())?;
            items.push(item);
            /*@
            proof {
                shapes_of_a_prefix(before, item, before.len() as int);
                assert(items@ == before.push(item));
                assert(shapes(items@, items@.len() as int) == shapes(before, before.len() as int).push(shape(item)));
                after_one_more(shapes(before, before.len() as int), shape(item), items_at(bytes@, after as int, below.levels()));
            }
            @*/
            rest = after;
        }
    }
    if matches!(first, Some(b'"')) {
        let from = after_first;
        /*@ proof { quote_at_goes_on(bytes@, from as int); edge_past_one_byte(bytes@, at as int); } @*/
        let Some(end) = next_quote(bytes, from) else {
            return Err(Why::Malformed);
        };
        /*@ proof { edge_past_one_byte(bytes@, end as int); is_char_boundary_iff_not_is_continuation_byte(bytes@, end as int); } @*/
        let quoted = piece(text, from, end)?;
        return Ok((Sexp::Quoted(quoted), end.saturating_add(1)));
    }
    if matches!(first, Some(b')')) {
        return Err(Why::Malformed);
    }
    let end = end_of_word(bytes, at);
    /*@ proof { edge_at_the_end_of_a_word(bytes@, at as int); word_end_goes_on(bytes@, at + 1); settled_means_no_blank(bytes@, at as int); } @*/
    let word = piece(text, at, end)?;
    Ok((Sexp::Word(word), end))
}

/// Reads all the S-expressions in a text, each with the levels this limit gives.
pub fn read_sexps_by<'t>(top: Limit<Levels>, text: &'t str) -> Result<Vec<Sexp<'t>>, Why> /*@ named read @*/
/*@
    ensures
        match read {
            Ok(found) => all_at(text.spec_bytes(), 0, top.levels()) == Some(shapes(found@, found@.len() as int)),
            Err(_) => all_at(text.spec_bytes(), 0, top.levels()) is None,
        },
@*/ {
    /*@ proof { encode_utf8_valid_utf8(text@); is_char_boundary_start_end_of_seq(text.spec_bytes()); } @*/
    let bytes = text.as_bytes();
    let mut found = Vec::new();
    let mut at = 0;
    /*@ proof { assert(shapes(found@, 0) =~= Seq::<Read>::empty()); all_after_nothing(all_at(bytes@, 0, top.levels())); } @*/
    while at < bytes.len()
    /*@
        invariant
            bytes@ == text.spec_bytes(),
            valid_utf8(bytes@),
            at <= bytes@.len(),
            is_char_boundary(bytes@, at as int),
            all_at(bytes@, 0, top.levels())
                == all_after_these(shapes(found@, found@.len() as int), all_at(bytes@, at as int, top.levels())),
        decreases bytes@.len() - at,
    @*/
    {
        let start = skip_blank(bytes, at);
        /*@ proof { past_blank_edge(bytes@, at as int); past_blank_is_settled(bytes@, at as int); } @*/
        if start >= bytes.len() {
            /*@ proof { assert(shapes(found@, found@.len() as int) + Seq::<Read>::empty() =~= shapes(found@, found@.len() as int)); } @*/
            return Ok(found);
        }
        /*@ let ghost before = found@; @*/
        let (one, after) = read_one(text, bytes, start, DepthLeft::of(top))?;
        found.push(one);
        /*@
        proof {
            shapes_of_a_prefix(before, one, before.len() as int);
            assert(found@ == before.push(one));
            assert(shapes(found@, found@.len() as int) == shapes(before, before.len() as int).push(shape(one)));
            all_after_one_more(shapes(before, before.len() as int), shape(one), all_at(bytes@, after as int, top.levels()));
        }
        @*/
        at = after;
    }
    /*@ proof { assert(shapes(found@, found@.len() as int) + Seq::<Read>::empty() =~= shapes(found@, found@.len() as int)); } @*/
    Ok(found)
}

/*@ } @*/

/// Reads all the S-expressions in a text.
pub fn read_sexps(text: &str) -> Result<Vec<Sexp<'_>>, Why> {
    read_sexps_by(RECURSION, text)
}

/*@ verus! { @*/

/*@
// ---- what is written, and how deep ----

/// How many levels of lists this holds.
pub open spec fn nesting(read: Read) -> nat
    decreases read, 0int,
{
    match read {
        Read::Word(_) | Read::Quoted(_) => 0,
        Read::List(items) => most_nested(items, items.len() as int) + 1,
    }
}

/// How many levels of lists the deepest of the first `upto` of these holds.
pub open spec fn most_nested(items: Seq<Read>, upto: int) -> nat
    decreases items, if upto <= 0 { 0nat } else { upto as nat },
{
    if upto <= 0 || upto > items.len() {
        0
    } else {
        let deepest = most_nested(items, upto - 1);
        let last = nesting(items[upto - 1]);
        if deepest < last { last } else { deepest }
    }
}

/// What an S-expression reads as, written with single spaces.
pub open spec fn written(sexp: Sexp) -> Seq<char>
    decreases sexp, 0int,
{
    match sexp {
        Sexp::Word(word) => word@,
        Sexp::Quoted(quoted) => seq!['"'] + quoted@ + seq!['"'],
        Sexp::List(items) => seq!['('] + written_items(items@, items@.len() as int) + seq![')'],
    }
}

/// The first `upto` of these, written with one space between each.
pub open spec fn written_items(items: Seq<Sexp>, upto: int) -> Seq<char>
    decreases items, if upto <= 0 { 0nat } else { upto as nat },
{
    if upto <= 0 || upto > items.len() {
        Seq::empty()
    } else if upto == 1 {
        written(items[0])
    } else {
        written_items(items, upto - 1) + seq![' '] + written(items[upto - 1])
    }
}

// ---- which words a question may hold ----

/// What a question's text may hold.
pub open spec fn plain_char(c: char) -> bool {
    ' ' <= c <= '~' || c == '\n' || c == '\t'
}

pub open spec fn plain_text(text: Seq<char>) -> bool {
    forall|at: int| 0 <= at < text.len() ==> plain_char(#[trigger] text[at])
}

pub open spec fn digit(byte: u8) -> bool {
    b'0' <= byte <= b'9'
}

/// Whether all the bytes from here on are digits.
pub open spec fn digits_from(b: Seq<u8>, from: int) -> bool {
    forall|at: int| from <= at < b.len() ==> digit(#[trigger] b[at])
}

/// Where a word's digits would start, past a `-` if it has one.
pub open spec fn past_minus(b: Seq<u8>) -> int {
    if b.len() > 0 && b[0] == b'-' { 1 } else { 0 }
}

/// Whether a word is written as a number, whatever its size: digits, with a `-` before them at most.
pub open spec fn number_word(b: Seq<u8>) -> bool {
    past_minus(b) < b.len() && digits_from(b, past_minus(b))
}

/// What SMT-LIB's simple symbols are made of, with the digits.
pub open spec fn symbol_byte(byte: u8) -> bool {
    b'a' <= byte <= b'z' || b'A' <= byte <= b'Z' || digit(byte) || byte == b'~' || byte == b'!' || byte == b'@'
        || byte == b'$' || byte == b'%' || byte == b'^' || byte == b'&' || byte == b'*' || byte == b'_'
        || byte == b'-' || byte == b'+' || byte == b'=' || byte == b'<' || byte == b'>' || byte == b'.'
        || byte == b'?' || byte == b'/'
}

/// Whether SMT-LIB reads a word as what it looks like: a numeral with no leading zero, a `-` before it at most,
/// or a simple symbol.
pub open spec fn plain_word(b: Seq<u8>) -> bool {
    let from = past_minus(b);
    if from < b.len() && digit(b[from]) {
        digits_from(b, from) && (b[from] != b'0' || from + 1 == b.len())
    } else {
        forall|at: int| 0 <= at < b.len() ==> symbol_byte(#[trigger] b[at])
    }
}

/// The value of these digits.
pub open spec fn digits_value(b: Seq<u8>, from: int, to: int) -> int
    decreases to - from,
{
    if to <= from {
        0
    } else {
        digits_value(b, from, to - 1) * 10 + (b[to - 1] - b'0')
    }
}

/// What `str::parse` reads as a number of this range: a sign at most and then digits, if their value fits.
pub open spec fn number_in_range(b: Seq<u8>, least: int, most: int) -> Option<int> {
    let signed = b.len() > 0 && (b[0] == b'-' || b[0] == b'+');
    let from: int = if signed { 1 } else { 0 };
    let value = digits_value(b, from, b.len() as int);
    let value = if b.len() > 0 && b[0] == b'-' { -value } else { value };
    if from < b.len() && digits_from(b, from) && least <= value <= most {
        Some(value)
    } else {
        None
    }
}

pub open spec fn has_prefix(word: Seq<char>, start: Seq<char>) -> bool {
    start.len() <= word.len() && word.subrange(0, start.len() as int) == start
}

/// What the language's text reserves, and SMT-LIB and its solvers do.
pub open spec fn reserved_word(word: Seq<char>) -> bool {
    has_prefix(word, "@"@)
        || has_prefix(word, "."@)
        || word == "true"@
        || word == "false"@
        || word == "forall"@
        || word == "exists"@
        || word == "var"@
        || word == "is"@
        || word == "purify"@
        || word == "witness"@
        || word == "list"@
        || word == "_"@
        || word == "!"@
        || word == "as"@
        || word == "let"@
        || word == "match"@
        || word == "par"@
        || word == "lambda"@
        || word == "BINARY"@
        || word == "DECIMAL"@
        || word == "HEXADECIMAL"@
        || word == "NUMERAL"@
        || word == "STRING"@
        || op_named(word) is Some
        || number_in_range(encode_utf8(word), i128::MIN as int, i128::MAX as int) is Some
        || number_word(encode_utf8(word))
}

/// A sort's name a solver holds for itself.
pub open spec fn builtin_sort(word: Seq<char>) -> bool {
    word == "Bool"@
        || word == "Int"@
        || word == "Array"@
        || word == "Real"@
        || word == "String"@
        || word == "RegLan"@
        || word == "BitVec"@
        || word == "FloatingPoint"@
        || word == "Float16"@
        || word == "Float32"@
        || word == "Float64"@
        || word == "Float128"@
        || word == "RoundingMode"@
        || word == "Seq"@
        || word == "Set"@
        || word == "UnitTuple"@
        || word == "Relation"@
        || word == "Table"@
}

/// A family of names a solver keeps as its own functions.
pub open spec fn solvers_family(word: Seq<char>) -> bool {
    has_prefix(word, "is-"@)
        || has_prefix(word, "bv"@)
        || has_prefix(word, "bag."@)
        || has_prefix(word, "ff."@)
        || has_prefix(word, "fp."@)
        || has_prefix(word, "int."@)
        || has_prefix(word, "nullable."@)
        || has_prefix(word, "re."@)
        || has_prefix(word, "real."@)
        || has_prefix(word, "rel."@)
        || has_prefix(word, "sep."@)
        || has_prefix(word, "seq."@)
        || has_prefix(word, "set."@)
        || has_prefix(word, "str."@)
        || has_prefix(word, "table."@)
        || has_prefix(word, "tuple."@)
}

/// A name a solver keeps as its own function, whatever a question declares under it.
pub open spec fn solvers_function(word: Seq<char>) -> bool {
    solvers_family(word)
        || word == "/"@
        || word == "/_total"@
        || word == "^"@
        || word == "abs"@
        || word == "arccos"@
        || word == "arccot"@
        || word == "arccsc"@
        || word == "arcsec"@
        || word == "arcsin"@
        || word == "arctan"@
        || word == "bag"@
        || word == "concat"@
        || word == "cos"@
        || word == "cot"@
        || word == "csc"@
        || word == "div"@
        || word == "div_total"@
        || word == "eqrange"@
        || word == "exp"@
        || word == "fp"@
        || word == "is_int"@
        || word == "mod"@
        || word == "mod_total"@
        || word == "piand"@
        || word == "pto"@
        || word == "root-obj"@
        || word == "sec"@
        || word == "sep"@
        || word == "sin"@
        || word == "sqrt"@
        || word == "tan"@
        || word == "to_int"@
        || word == "to_real"@
        || word == "tuple"@
        || word == "sbv_to_int"@
        || word == "ubv_to_int"@
        || word == "wand"@
        || word == "RNA"@
        || word == "RNE"@
        || word == "RTN"@
        || word == "RTP"@
        || word == "RTZ"@
        || word == "roundNearestTiesToAway"@
        || word == "roundNearestTiesToEven"@
        || word == "roundTowardNegative"@
        || word == "roundTowardPositive"@
        || word == "roundTowardZero"@
}

/// What a sort can't be named.
pub open spec fn refused_sort_name(name: Seq<char>) -> bool {
    builtin_sort(name) || reserved_word(name)
}

/// What a constructor or a selector can't be named.
pub open spec fn refused_datatype_name(name: Seq<char>) -> bool {
    solvers_function(name) || reserved_word(name)
}

/// Whether every word in this is a plain one.
pub open spec fn words_plain(read: Read) -> bool
    decreases read, 0int,
{
    match read {
        Read::Word(word) => plain_word(word),
        Read::Quoted(_) => true,
        Read::List(items) => items_plain(items, items.len() as int),
    }
}

/// Whether every word in the first `upto` of these is a plain one.
pub open spec fn items_plain(items: Seq<Read>, upto: int) -> bool
    decreases items, if upto <= 0 { 0nat } else { upto as nat },
{
    upto <= 0 || upto > items.len() || (items_plain(items, upto - 1) && words_plain(items[upto - 1]))
}

/// A value's digits don't shrink as more of them are read.
proof fn digits_value_grows(b: Seq<u8>, from: int, at: int, to: int)
    requires
        from <= at <= to <= b.len(),
        0 <= from,
        forall|place: int| from <= place < to ==> digit(#[trigger] b[place]),
    ensures
        0 <= digits_value(b, from, at) <= digits_value(b, from, to),
    decreases to - from,
{
    if at < to {
        digits_value_grows(b, from, at, to - 1);
    } else if from < at {
        digits_value_grows(b, from, at - 1, at - 1);
    }
}

/// Digits past a number's range stay past it, whatever follows them.
proof fn number_past_its_range(b: Seq<u8>, from: int, at: int)
    requires
        from == 0 || from == 1,
        from == 1 <==> b.len() > 0 && (b[0] == b'-' || b[0] == b'+'),
        from <= at < b.len(),
        forall|place: int| from <= place <= at ==> digit(#[trigger] b[place]),
        digits_value(b, from, at + 1) > (if b.len() > 0 && b[0] == b'-' { -(i128::MIN as int) } else { i128::MAX as int }),
    ensures
        number_in_range(b, i128::MIN as int, i128::MAX as int) is None,
{
    if digits_from(b, from) {
        digits_value_grows(b, from, at + 1, b.len() as int);
    }
}

/// A list is deeper than each thing it holds.
proof fn a_list_is_deeper_than_each(list: Sexp, at: int)
    requires
        list is List,
        0 <= at < list->List_0@.len(),
    ensures
        nesting(shape(list)) >= nesting(shape(list->List_0@[at])) + 1,
{
    let items = list->List_0@;
    shapes_hold_each(items, items.len() as int);
    let held = shapes(items, items.len() as int);
    most_nested_holds_each(held, held.len() as int, at);
    assert(shape(list) == Read::List(held));
    assert(nesting(Read::List(held)) == most_nested(held, held.len() as int) + 1);
}

/// What makes a list's words not all plain is one item's.
proof fn items_plain_fails(items: Seq<Read>, upto: int, at: int)
    requires
        0 <= at < upto <= items.len(),
        !words_plain(items[at]),
    ensures
        !items_plain(items, upto),
    decreases upto,
{
    if at < upto - 1 {
        items_plain_fails(items, upto - 1, at);
    }
}

pub open spec fn number_is_negative(b: Seq<u8>) -> bool {
    b.len() > 0 && b[0] == b'-'
}

/// The first `upto` shapes are as many as that, each the shape of its item.
pub proof fn shapes_hold_each(items: Seq<Sexp>, upto: int)
    requires
        0 <= upto <= items.len(),
    ensures
        shapes(items, upto).len() == upto,
        forall|at: int| 0 <= at < upto ==> #[trigger] shapes(items, upto)[at] == shape(items[at]),
    decreases upto,
{
    if upto > 0 {
        shapes_hold_each(items, upto - 1);
    }
}

/// `items_plain` over what `shapes` gives, an item at a time.
proof fn items_plain_goes_on(items: Seq<Read>, upto: int)
    requires
        0 <= upto < items.len(),
    ensures
        items_plain(items, upto + 1) == (items_plain(items, upto) && words_plain(items[upto])),
{
}

/// One deep item makes the list deep.
proof fn most_nested_holds_each(items: Seq<Read>, upto: int, at: int)
    requires
        0 <= at < upto <= items.len(),
    ensures
        nesting(items[at]) <= most_nested(items, upto),
    decreases upto,
{
    if at < upto - 1 {
        most_nested_holds_each(items, upto - 1, at);
    }
}
@*/

/// Writes an S-expression with single spaces, so that blank space and comments change nothing.
pub fn write_sexp(sexp: &Sexp<'_>, out: &mut String, depth: DepthLeft) -> Result<(), Why> /*@ named wrote @*/
/*@
    ensures
        match wrote {
            Ok(()) => final(out)@ == old(out)@ + written(*sexp),
            Err(_) => nesting(shape(*sexp)) > depth.levels(),
        },
    decreases depth.levels(),
@*/ {
    match sexp {
        Sexp::Word(word) => out.push_str(word),
        Sexp::Quoted(quoted) => {
            out.push('"');
            out.push_str(quoted);
            out.push('"');
            /*@ proof { assert(final(out)@ =~= old(out)@ + written(*sexp)); } @*/
        }
        Sexp::List(items) => {
            /*@ let ghost left = depth.levels(); @*/
            let below = depth.deeper()?;
            out.push('(');
            /*@ let ghost opened = out@; @*/
            /*@ proof { shapes_hold_each(items@, items@.len() as int); } @*/
            let mut index: usize = 0;
            while index < items.len()
            /*@
                invariant
                    index <= items@.len(),
                    *sexp == Sexp::List(*items),
                    left == depth.levels(),
                    left > 0,
                    below.levels() == left - 1,
                    out@ == opened + written_items(items@, index as int),
                    shapes(items@, items@.len() as int).len() == items@.len(),
                    forall|at: int| 0 <= at < items@.len() ==> #[trigger] shapes(items@, items@.len() as int)[at] == shape(items@[at]),
                decreases items@.len() - index,
            @*/
            {
                if index > 0 {
                    out.push(' ');
                }
                let Some(item) = items.get(index) else {
                    return Ok(());
                };
                /*@ let ghost before = out@; @*/
                let written_one = write_sexp(item, out, below.child());
                /*@
                proof {
                    if written_one is Err {
                        a_list_is_deeper_than_each(*sexp, index as int);
                    }
                }
                @*/
                written_one?;
                /*@
                proof {
                    if index == 0 {
                        assert(out@ =~= opened + written_items(items@, 1));
                    } else {
                        assert(out@ =~= opened + written_items(items@, index + 1));
                    }
                }
                @*/
                index = index.saturating_add(1);
            }
            out.push(')');
            /*@ proof { assert(final(out)@ =~= old(out)@ + written(*sexp)); } @*/
        }
    }
    Ok(())
}

/// Whether a word starts this way.
pub(crate) fn starts_with(word: &str, start: &str) -> bool /*@ named starts @*/
/*@
    ensures
        starts == has_prefix(word@, start@),
@*/ {
    let mut rest = word.chars();
    for expected in /*@ it: @*/ start.chars()
    /*@
        invariant
            it.seq() == start@,
            IteratorSpec::obeys_prophetic_iter_laws(&rest),
            it.index@ <= word@.len(),
            IteratorSpec::remaining(&rest) == word@.subrange(it.index@ as int, word@.len() as int),
            word@.subrange(0, it.index@ as int) == start@.subrange(0, it.index@ as int),
    @*/
    {
        match rest.next() {
            Some(found) => {
                if found != expected {
                    return false;
                }
            }
            None => return false,
        }
        /*@
        proof {
            let done = it.index@ + 1;
            assert(word@.subrange(0, done as int) =~= start@.subrange(0, done as int));
            assert(IteratorSpec::remaining(&rest) =~= word@.subrange(done as int, word@.len() as int));
        }
        @*/
    }
    /*@ proof { assert(start@.subrange(0, start@.len() as int) =~= start@); } @*/
    true
}

/// What the language's text reserves, and SMT-LIB and its solvers do. A question can't declare these, so
/// a term means one thing. A solver reads `let`, `!` and `lambda` as its own forms, and `@` and `.` start
/// the names it keeps for itself.
fn is_reserved(word: &str) -> bool /*@ named reserved @*/
/*@
    ensures
        reserved == reserved_word(word@),
@*/ {
    starts_with(word, "@")
        || starts_with(word, ".")
        || word == "true"
        || word == "false"
        || word == "forall"
        || word == "exists"
        || word == "var"
        || word == "is"
        || word == "purify"
        || word == "witness"
        || word == "list"
        || word == "_"
        || word == "!"
        || word == "as"
        || word == "let"
        || word == "match"
        || word == "par"
        || word == "lambda"
        || word == "BINARY"
        || word == "DECIMAL"
        || word == "HEXADECIMAL"
        || word == "NUMERAL"
        || word == "STRING"
        || Op::named(word).is_some()
        || number_of_this_word(word).is_some()
        || is_number_of_any_size(word)
}

/// Whether a word's bytes from here on are all digits.
fn only_digits_from(bytes: &[u8], from: usize) -> bool /*@ named only @*/
/*@
    ensures
        only == digits_from(bytes@, from as int),
@*/ {
    let mut at = from;
    while at < bytes.len()
    /*@
        invariant
            from <= at,
            forall|place: int| from <= place < at && place < bytes@.len() ==> digit(#[trigger] bytes@[place]),
        decreases bytes@.len() - at,
    @*/
    {
        if !matches!(bytes.get(at), Some(b'0'..=b'9')) {
            return false;
        }
        at = at.saturating_add(1);
    }
    true
}

/// Where a word's digits would start, past a `-` if it has one.
fn past_a_minus(bytes: &[u8]) -> usize /*@ named from @*/
/*@
    ensures
        from == past_minus(bytes@),
@*/ {
    if matches!(bytes.first(), Some(b'-')) { 1 } else { 0 }
}

/// Whether a word is written as a number, whether or not the checker's arithmetic can hold it.
pub(crate) fn is_number_of_any_size(word: &str) -> bool /*@ named number @*/
/*@
    ensures
        number == number_word(word.spec_bytes()),
@*/ {
    let bytes = word.as_bytes();
    let from = past_a_minus(bytes);
    from < bytes.len() && only_digits_from(bytes, from)
}

/// A word's number as `str::parse` reads an `i128`: a sign at most and then digits, if their value fits.
pub(crate) fn number_of_this_word(word: &str) -> Option<i128> /*@ named number @*/
/*@
    ensures
        match number {
            Some(value) => number_in_range(word.spec_bytes(), i128::MIN as int, i128::MAX as int) == Some(value as int),
            None => number_in_range(word.spec_bytes(), i128::MIN as int, i128::MAX as int) is None,
        },
@*/ {
    let bytes = word.as_bytes();
    let negative = matches!(bytes.first(), Some(b'-'));
    let from: usize = if negative || matches!(bytes.first(), Some(b'+')) {
        1
    } else {
        0
    };
    if from >= bytes.len() {
        return None;
    }
    let mut value: i128 = 0;
    let mut at = from;
    while at < bytes.len()
    /*@
        invariant
            bytes@ == word.spec_bytes(),
            from <= at <= bytes@.len(),
            from < bytes@.len(),
            from == 0 || from == 1,
            from == 1 <==> bytes@.len() > 0 && (bytes@[0] == b'-' || bytes@[0] == b'+'),
            negative == (bytes@.len() > 0 && bytes@[0] == b'-'),
            forall|place: int| from <= place < at ==> digit(#[trigger] bytes@[place]),
            value as int == (if negative { -digits_value(bytes@, from as int, at as int) } else { digits_value(bytes@, from as int, at as int) }),
        decreases bytes@.len() - at,
    @*/
    {
        if !matches!(bytes.get(at), Some(b'0'..=b'9')) {
            return None;
        }
        let digit_byte = bytes.get(at)?;
        let digit_value = i128::from(digit_byte.saturating_sub(b'0'));
        let longer = value.checked_mul(10);
        let next = match longer {
            Some(longer) => {
                if negative {
                    longer.checked_sub(digit_value)
                } else {
                    longer.checked_add(digit_value)
                }
            }
            None => None,
        };
        /*@
        proof {
            let held = digits_value(bytes@, from as int, at as int);
            digits_value_grows(bytes@, from as int, at as int, at as int);
            assert(digits_value(bytes@, from as int, at + 1) == held * 10 + (bytes@[at as int] - b'0'));
            assert(digit_value as int == bytes@[at as int] - b'0');
            if next is None {
                assert(digit(bytes@[at as int]));
                number_past_its_range(bytes@, from as int, at as int);
            } else {
                assert(digit(bytes@[at as int]));
            }
        }
        @*/
        value = next?;
        at = at.saturating_add(1);
    }
    Some(value)
}

/// A word as `str::parse` reads a `usize`: no `-`, not even on a zero.
fn index_of_this_word(word: &str) -> Option<usize> /*@ named index @*/
/*@
    ensures
        match index {
            Some(value) => number_in_range(word.spec_bytes(), i128::MIN as int, i128::MAX as int) == Some(value as int)
                && !number_is_negative(word.spec_bytes()),
            None => number_is_negative(word.spec_bytes())
                || number_in_range(word.spec_bytes(), 0, usize::MAX as int) is None
                || number_in_range(word.spec_bytes(), i128::MIN as int, i128::MAX as int) is None,
        },
@*/ {
    if matches!(word.as_bytes().first(), Some(b'-')) {
        return None;
    }
    match number_of_this_word(word) {
        Some(value) => usize::try_from(value).ok(),
        None => None,
    }
}

/// A sort's name a solver holds for itself. `(declare-sort Int 0)` is no sort the text could then name.
fn is_builtin_sort(word: &str) -> bool /*@ named builtin @*/
/*@
    ensures
        builtin == builtin_sort(word@),
@*/ {
    word == "Bool"
        || word == "Int"
        || word == "Array"
        || word == "Real"
        || word == "String"
        || word == "RegLan"
        || word == "BitVec"
        || word == "FloatingPoint"
        || word == "Float16"
        || word == "Float32"
        || word == "Float64"
        || word == "Float128"
        || word == "RoundingMode"
        || word == "Seq"
        || word == "Set"
        || word == "UnitTuple"
        || word == "Relation"
        || word == "Table"
}

/// Whether a word starts as a family of names a solver keeps as its own functions.
fn is_of_a_solvers_family(word: &str) -> bool /*@ named of_a_family @*/
/*@
    ensures
        of_a_family == solvers_family(word@),
@*/ {
    starts_with(word, "is-")
        || starts_with(word, "bv")
        || starts_with(word, "bag.")
        || starts_with(word, "ff.")
        || starts_with(word, "fp.")
        || starts_with(word, "int.")
        || starts_with(word, "nullable.")
        || starts_with(word, "re.")
        || starts_with(word, "real.")
        || starts_with(word, "rel.")
        || starts_with(word, "sep.")
        || starts_with(word, "seq.")
        || starts_with(word, "set.")
        || starts_with(word, "str.")
        || starts_with(word, "table.")
        || starts_with(word, "tuple.")
}

/// A name a solver keeps as its own function, whatever a question declares under it. cvc5 reads `(abs 1)` as the
/// theory's, which is 1, under a constructor named `abs`, and Z3 reads `(is-c x)` as its tester of `c`, under a
/// selector named `is-c`. A function a question declares is any function, so a proof over one of these names holds
/// of the solver's too. A constructor is injective and a selector reads its field, so a proof over one of those
/// doesn't: both checkers would accept a proof of what each solver finds a model of. These are what cvc5 1.4.2 and
/// Z3 4.15.4 were found to read so among all their programs hold, and `is-`, as Z3 makes a tester of any constructor.
fn is_solvers_function(word: &str) -> bool /*@ named solvers @*/
/*@
    ensures
        solvers == solvers_function(word@),
@*/ {
    is_of_a_solvers_family(word)
        || word == "/"
        || word == "/_total"
        || word == "^"
        || word == "abs"
        || word == "arccos"
        || word == "arccot"
        || word == "arccsc"
        || word == "arcsec"
        || word == "arcsin"
        || word == "arctan"
        || word == "bag"
        || word == "concat"
        || word == "cos"
        || word == "cot"
        || word == "csc"
        || word == "div"
        || word == "div_total"
        || word == "eqrange"
        || word == "exp"
        || word == "fp"
        || word == "is_int"
        || word == "mod"
        || word == "mod_total"
        || word == "piand"
        || word == "pto"
        || word == "root-obj"
        || word == "sec"
        || word == "sep"
        || word == "sin"
        || word == "sqrt"
        || word == "tan"
        || word == "to_int"
        || word == "to_real"
        || word == "tuple"
        || word == "sbv_to_int"
        || word == "ubv_to_int"
        || word == "wand"
        || word == "RNA"
        || word == "RNE"
        || word == "RTN"
        || word == "RTP"
        || word == "RTZ"
        || word == "roundNearestTiesToAway"
        || word == "roundNearestTiesToEven"
        || word == "roundTowardNegative"
        || word == "roundTowardPositive"
        || word == "roundTowardZero"
}

/// Whether a question's text holds only what every reader of it takes the same way: printable ASCII, a
/// line's end and a tab. Rust's whitespace holds a no-break space and more that a solver reads as part of a
/// word, so `(assert` and `false)` around one is a fact to Rust and none to Z3. A comment is held to this
/// too: nothing that writes a question needs more, and a reader that ends a comment elsewhere can't then.
fn is_plain_text(text: &str) -> bool /*@ named plain @*/
/*@
    ensures
        plain == plain_text(text@),
@*/ {
    for c in /*@ it: @*/ text.chars()
    /*@
        invariant
            it.seq() == text@,
            forall|at: int| 0 <= at < it.index@ ==> plain_char(#[trigger] text@[at]),
    @*/
    {
        if !matches!(c, ' '..='~' | '\n' | '\t') {
            return false;
        }
    }
    true
}

/// Whether all of a word's bytes make a simple symbol.
fn only_symbol_bytes(bytes: &[u8]) -> bool /*@ named only @*/
/*@
    ensures
        only == (forall|at: int| 0 <= at < bytes@.len() ==> symbol_byte(#[trigger] bytes@[at])),
@*/ {
    let mut at: usize = 0;
    while at < bytes.len()
    /*@
        invariant
            at <= bytes@.len(),
            forall|place: int| 0 <= place < at ==> symbol_byte(#[trigger] bytes@[place]),
        decreases bytes@.len() - at,
    @*/
    {
        let is_symbol = matches!(
            bytes.get(at),
            Some(
                b'a'..=b'z'
                | b'A'..=b'Z'
                | b'0'..=b'9'
                | b'~'
                | b'!'
                | b'@'
                | b'$'
                | b'%'
                | b'^'
                | b'&'
                | b'*'
                | b'_'
                | b'-'
                | b'+'
                | b'='
                | b'<'
                | b'>'
                | b'.'
                | b'?'
                | b'/',
            )
        );
        if !is_symbol {
            return false;
        }
        at = at.saturating_add(1);
    }
    true
}

/// Whether SMT-LIB reads a word as what it looks like: a numeral, or a simple symbol. A bar starts a quoted
/// name, and `|x|` is `x`, so to read a bar as a letter is to read two names where a solver reads one, or
/// words where a solver reads a name holding them. `1x`, `1.5`, `#x0A`, `007` and `:k` are other things to a
/// solver, or nothing. A leading `-` is here as both solvers read it: `-5` is the number and `-x` a symbol.
fn is_plain_word(word: &str) -> bool /*@ named plain @*/
/*@
    ensures
        plain == plain_word(word.spec_bytes()),
@*/ {
    let bytes = word.as_bytes();
    let from = past_a_minus(bytes);
    if matches!(bytes.get(from), Some(b'0'..=b'9')) {
        return only_digits_from(bytes, from)
            && (!matches!(bytes.get(from), Some(b'0')) || from.saturating_add(1) == bytes.len());
    }
    only_symbol_bytes(bytes)
}

/// Refuses a question with any word `is_plain_word` doesn't take, wherever it stands.
fn refuse_words_a_solver_reads_otherwise(sexp: &Sexp<'_>, depth: DepthLeft) -> Result<(), Why> /*@ named plain @*/
/*@
    ensures
        match plain {
            Ok(()) => words_plain(shape(*sexp)),
            Err(_) => !words_plain(shape(*sexp)) || nesting(shape(*sexp)) > depth.levels(),
        },
    decreases depth.levels(),
@*/ {
    match sexp {
        Sexp::Word(word) => {
            if !is_plain_word(word) {
                return Err(Why::Unsupported);
            }
        }
        Sexp::Quoted(_) => {}
        Sexp::List(items) => {
            /*@ let ghost left = depth.levels(); @*/
            let below = depth.deeper()?;
            /*@ proof { shapes_hold_each(items@, items@.len() as int); } @*/
            let mut index: usize = 0;
            while index < items.len()
            /*@
                invariant
                    index <= items@.len(),
                    *sexp == Sexp::List(*items),
                    left == depth.levels(),
                    left > 0,
                    below.levels() == left - 1,
                    items_plain(shapes(items@, items@.len() as int), index as int),
                    shapes(items@, items@.len() as int).len() == items@.len(),
                    forall|at: int| 0 <= at < items@.len() ==> #[trigger] shapes(items@, items@.len() as int)[at] == shape(items@[at]),
                decreases items@.len() - index,
            @*/
            {
                let Some(item) = items.get(index) else {
                    return Ok(());
                };
                let one = refuse_words_a_solver_reads_otherwise(item, below.child());
                /*@
                proof {
                    items_plain_goes_on(shapes(items@, items@.len() as int), index as int);
                    if one is Err {
                        a_list_is_deeper_than_each(*sexp, index as int);
                        if !words_plain(shape(*item)) {
                            items_plain_fails(shapes(items@, items@.len() as int), items@.len() as int, index as int);
                        }
                    }
                }
                @*/
                one?;
                index = index.saturating_add(1);
            }
        }
    }
    Ok(())
}

/// One name said once in a question. cvc5 and Z3 refuse the same declaration said again. The arena takes it,
/// as what a question and a lemma it cites both declare is one declaration, so this is said here.
fn said_once<'t>(said: &mut BTreeSet<&'t str>, name: &'t str) -> Result<(), Why> /*@ named once @*/
/*@
    requires
        names_are_ordered(),
    ensures
        once is Ok <==> !old(said)@.contains(name),
        once matches Err(why) ==> why == Why::Term(TermError::DeclaredTwice),
        final(said)@ == old(said)@.insert(name),
@*/ {
    if said.insert(name) {
        Ok(())
    } else {
        Err(Why::Term(TermError::DeclaredTwice))
    }
}

/// A word's value as an integer literal, if it is one. A number past what the checker's arithmetic holds is
/// refused, not cut down.
fn read_number(word: &str) -> Result<Option<i128>, Why> /*@ named number @*/
/*@
    ensures
        match number {
            Ok(Some(value)) => number_word(word.spec_bytes())
                && number_in_range(word.spec_bytes(), i128::MIN as int, i128::MAX as int) == Some(value as int),
            Ok(None) => !number_word(word.spec_bytes()),
            Err(_) => number_word(word.spec_bytes())
                && number_in_range(word.spec_bytes(), i128::MIN as int, i128::MAX as int) is None,
        },
@*/ {
    if !is_number_of_any_size(word) {
        return Ok(None);
    }
    match number_of_this_word(word) {
        Some(value) => Ok(Some(value)),
        None => Err(Why::Unsupported),
    }
}

fn refuse_reserved(name: &str) -> Result<(), Why> /*@ named refused @*/
/*@
    ensures
        refused is Err <==> reserved_word(name@),
@*/ {
    if is_reserved(name) {
        return Err(Why::ReservedName);
    }
    Ok(())
}

fn refuse_reserved_sort(name: &str) -> Result<(), Why> /*@ named refused @*/
/*@
    ensures
        refused is Err <==> refused_sort_name(name@),
@*/ {
    if is_builtin_sort(name) {
        return Err(Why::ReservedName);
    }
    refuse_reserved(name)
}

/// What a constructor or a selector can't be named: what no name can be, and a solver's own function.
fn refuse_datatype_name(name: &str) -> Result<(), Why> /*@ named refused @*/
/*@
    ensures
        refused is Err <==> refused_datatype_name(name@),
@*/ {
    if is_solvers_function(name) {
        return Err(Why::ReservedName);
    }
    refuse_reserved(name)
}

/*@ } @*/

/*@ verus! { @*/

/*@
// ---- the grammar of a question ----
//
//   question    ::= command*                 in plain text, every word of it a plain one
//   command     ::= '(' 'declare-sort' sort-name '0' ')'
//                 | '(' 'declare-const' name sort ')'
//                 | '(' 'declare-fun' name '(' sort* ')' sort ')'
//                 | '(' 'declare-datatype' sort-name '(' constructor+ ')' ')'
//                 | '(' 'assert' term ')'
//   constructor ::= '(' datatype-name field* ')'
//   field       ::= '(' datatype-name sort ')'
//   sort        ::= word | '(' 'Array' sort sort ')'
//   term        ::= word
//                 | '(' ('forall' | 'exists') '(' binding* ')' term ')'
//                 | '(' '(' '_' 'is' word ')' term ')'
//                 | '(' head term+ ')'
//   binding     ::= '(' name sort ')'
//
// A sort-name is no `refused_sort_name`, a name no `reserved_word` and a datatype-name no `refused_datatype_name`. No
// sort-name is said twice in a question, and no name of a function. A head is an operator or no reserved word, and
// no binder above it holds its name. `read_question_by` takes nothing else, and of this it refuses only what the arena
// refuses: a word that names nothing, or a term of the wrong sort, by Lean's `sortOf`, or what `arena_refusal` says.

/// The text of a word the grammar read.
pub open spec fn text_of_word(read: Read) -> Seq<char> {
    match read {
        Read::Word(word) => decode_utf8(word),
        Read::Quoted(_) | Read::List(_) => Seq::empty(),
    }
}

/// Whether this is that word.
pub open spec fn says(read: Read, word: Seq<char>) -> bool {
    read is Word && text_of_word(read) == word
}

/// `sort`: a word or a map, as deep as it goes.
pub open spec fn reads_as_sort(read: Read) -> bool
    decreases read,
{
    match read {
        Read::Word(_) => true,
        Read::Quoted(_) => false,
        Read::List(items) => items.len() == 3 && says(items[0], "Array"@) && reads_as_sort(items[1]) && reads_as_sort(items[2]),
    }
}

/// Whether all of these from here on are sorts.
pub open spec fn all_read_as_sorts(items: Seq<Read>) -> bool {
    forall|at: int| 0 <= at < items.len() ==> reads_as_sort(#[trigger] items[at])
}

/// `field`.
pub open spec fn reads_as_field(read: Read) -> bool {
    &&& read is List
    &&& read->List_0.len() == 2
    &&& read->List_0[0] is Word
    &&& !refused_datatype_name(text_of_word(read->List_0[0]))
    &&& reads_as_sort(read->List_0[1])
}

/// `constructor`.
pub open spec fn reads_as_constructor(read: Read) -> bool {
    &&& read is List
    &&& read->List_0.len() > 0
    &&& read->List_0[0] is Word
    &&& !refused_datatype_name(text_of_word(read->List_0[0]))
    &&& forall|at: int| 1 <= at < read->List_0.len() ==> reads_as_field(#[trigger] read->List_0[at])
}

/// A name a datatype's constructors say, as the grammar read them: a constructor's where `field` is below 0, or a
/// selector's.
pub open spec fn name_as_read(constructors: Seq<Read>, constructor: int, field: int) -> Seq<char> {
    if field < 0 {
        text_of_word(constructors[constructor]->List_0[0])
    } else {
        text_of_word(constructors[constructor]->List_0[field + 1]->List_0[0])
    }
}

/// Whether a constructor says this name, at this place.
pub open spec fn says_at(constructors: Seq<Read>, constructor: int, field: int) -> bool {
    &&& 0 <= constructor < constructors.len()
    &&& -1 <= field < constructors[constructor]->List_0.len() - 1
}

/// Whether a datatype says each name once, its constructors and its selectors together. So no selector reads two
/// fields, which `Signature` can't say and which once let the Rust checker accept a proof of false.
pub open spec fn says_each_name_once_as_read(constructors: Seq<Read>) -> bool {
    forall|one: int, field: int, other: int, other_field: int|
        says_at(constructors, one, field) && says_at(constructors, other, other_field)
            && (one != other || field != other_field)
            ==> #[trigger] name_as_read(constructors, one, field) != #[trigger] name_as_read(constructors, other, other_field)
}

/// `declare-sort`.
pub open spec fn is_declare_sort(items: Seq<Read>) -> bool {
    &&& items.len() == 3
    &&& says(items[0], "declare-sort"@)
    &&& items[1] is Word
    &&& says(items[2], "0"@)
    &&& !refused_sort_name(text_of_word(items[1]))
}

/// `declare-const`.
pub open spec fn is_declare_const(items: Seq<Read>) -> bool {
    &&& items.len() == 3
    &&& says(items[0], "declare-const"@)
    &&& items[1] is Word
    &&& !reserved_word(text_of_word(items[1]))
    &&& reads_as_sort(items[2])
}

/// `declare-fun`.
pub open spec fn is_declare_fun(items: Seq<Read>) -> bool {
    &&& items.len() == 4
    &&& says(items[0], "declare-fun"@)
    &&& items[1] is Word
    &&& !reserved_word(text_of_word(items[1]))
    &&& items[2] is List
    &&& all_read_as_sorts(items[2]->List_0)
    &&& reads_as_sort(items[3])
}

/// `declare-datatype`.
pub open spec fn is_declare_datatype(items: Seq<Read>) -> bool {
    &&& items.len() == 3
    &&& says(items[0], "declare-datatype"@)
    &&& items[1] is Word
    &&& !refused_sort_name(text_of_word(items[1]))
    &&& items[2] is List
    &&& items[2]->List_0.len() > 0
    &&& forall|at: int| 0 <= at < items[2]->List_0.len() ==> reads_as_constructor(#[trigger] items[2]->List_0[at])
    &&& says_each_name_once_as_read(items[2]->List_0)
}

/// `assert`.
pub open spec fn is_assert(items: Seq<Read>) -> bool {
    &&& items.len() == 2
    &&& says(items[0], "assert"@)
    &&& reads_as_term(items[1], Seq::empty())
}

/// `command`.
pub open spec fn reads_as_command(read: Read) -> bool {
    &&& read is List
    &&& {
        let items = read->List_0;
        is_declare_sort(items) || is_declare_const(items) || is_declare_fun(items) || is_declare_datatype(items) || is_assert(items)
    }
}

/// What a command says is a sort's name, if it does.
pub open spec fn sort_said_by(read: Read) -> Option<Seq<char>> {
    match read {
        Read::List(items) => if is_declare_sort(items) || is_declare_datatype(items) { Some(text_of_word(items[1])) } else { None },
        _ => None,
    }
}

/// What a command says is a function's name, if it does.
pub open spec fn function_said_by(read: Read) -> Option<Seq<char>> {
    match read {
        Read::List(items) => if is_declare_const(items) || is_declare_fun(items) { Some(text_of_word(items[1])) } else { None },
        _ => None,
    }
}

/// Whether these commands say each name once, as cvc5 and Z3 ask.
pub open spec fn says_each_declaration_once(reads: Seq<Read>, upto: int) -> bool {
    &&& forall|one: int, other: int| 0 <= one < other < upto && sort_said_by(reads[one]) is Some
        ==> #[trigger] sort_said_by(reads[one]) != #[trigger] sort_said_by(reads[other])
    &&& forall|one: int, other: int| 0 <= one < other < upto && function_said_by(reads[one]) is Some
        ==> #[trigger] function_said_by(reads[one]) != #[trigger] function_said_by(reads[other])
}

/// `term`. `bound` holds the names of the binders above it.
pub open spec fn reads_as_term(read: Read, bound: Seq<Seq<char>>) -> bool
    decreases read, 0int,
{
    match read {
        Read::Word(_) => true,
        Read::Quoted(_) => false,
        Read::List(items) => {
            if items.len() == 3 && (says(items[0], "forall"@) || says(items[0], "exists"@)) && items[1] is List {
                &&& forall|at: int| 0 <= at < items[1]->List_0.len() ==> reads_as_binding(#[trigger] items[1]->List_0[at])
                &&& reads_as_term(items[2], bound + binders_of(items[1]->List_0))
            } else if items.len() == 2 && items[0] is List {
                &&& is_a_tester(items[0]->List_0)
                &&& !bound.contains(text_of_word(items[0]->List_0[2]))
                &&& reads_as_term(items[1], bound)
            } else {
                &&& items.len() >= 2
                &&& items[0] is Word
                &&& !bound.contains(text_of_word(items[0]))
                &&& (op_named(text_of_word(items[0])) is Some || !reserved_word(text_of_word(items[0])))
                &&& terms_from(items, 1, bound)
            }
        }
    }
}

/// `term*`, from this place on.
pub open spec fn terms_from(items: Seq<Read>, from: int, bound: Seq<Seq<char>>) -> bool
    decreases items, items.len() - from,
{
    from < 0 || from >= items.len() || (reads_as_term(items[from], bound) && terms_from(items, from + 1, bound))
}

/// `( _ is word )`.
pub open spec fn is_a_tester(items: Seq<Read>) -> bool {
    items.len() == 3 && says(items[0], "_"@) && says(items[1], "is"@) && items[2] is Word
}

/// `binding`.
pub open spec fn reads_as_binding(read: Read) -> bool {
    &&& read is List
    &&& read->List_0.len() == 2
    &&& read->List_0[0] is Word
    &&& !reserved_word(text_of_word(read->List_0[0]))
    &&& reads_as_sort(read->List_0[1])
}

/// The names a list of bindings binds.
pub open spec fn binders_of(bindings: Seq<Read>) -> Seq<Seq<char>> {
    bindings.map_values(|binding: Read| text_of_word(binding->List_0[0]))
}

// What a text says. `is_a_question` is its shape; these are what each part of that shape is, as Lean's `Ty` and `Term`
// have it, so that no reading of `(and a b)` as anything but `and` over what `a` and `b` say can pass. A term's names
// are the arena's, and `says_name` holds each to its text.

/// What a sort's text says it is. A word names a declared sort or a datatype, and an arena holds no name as both.
pub open spec fn says_ty(read: Read, ty: Ty) -> bool
    decreases read,
{
    match read {
        Read::Word(_) => {
            let name = text_of_word(read);
            if name == "Bool"@ {
                ty == Ty::Bool
            } else if name == "Int"@ {
                ty == Ty::Int
            } else {
                ty == Ty::Sort(name) || ty == Ty::Data(name)
            }
        },
        Read::Quoted(_) => false,
        Read::List(items) => match ty {
            Ty::Map(key, value) => {
                &&& items.len() == 3
                &&& says(items[0], "Array"@)
                &&& says_ty(items[1], *key)
                &&& says_ty(items[2], *value)
            },
            _ => false,
        },
    }
}

/// This name is one the arena holds, and it says this text.
pub open spec fn says_name(terms: &Terms, name: NameId, text: Seq<char>) -> bool {
    terms.holds_name(name) && terms.text_of(name) == text
}

/// What these binders, up to this place, bind a word to: the innermost hides those above it.
pub open spec fn bound_below(scope: Seq<(Seq<char>, Tm)>, word: Seq<char>, upto: int) -> Option<Tm>
    decreases upto,
{
    if upto <= 0 {
        None
    } else if scope[upto - 1].0 == word {
        Some(scope[upto - 1].1)
    } else {
        bound_below(scope, word, upto - 1)
    }
}

/// How a reading reads: whether it is a question's, which has none of a proof's forms, and what a proof's `let`
/// commands named.
pub ghost struct Reads {
    pub in_question: bool,
    pub lets: Map<String, Tm>,
}

/// How a question reads.
pub open spec fn as_a_question() -> Reads {
    Reads { in_question: true, lets: Map::empty() }
}

/// How a reading of these `let` names reads, over the terms of this arena.
pub open spec fn reads_with(in_question: bool, lets: Map<String, TermId>, terms: &Terms) -> Reads {
    Reads {
        in_question,
        lets: Map::new(lets.dom(), |key: String| terms.tm(lets[key])),
    }
}

/// Every `let` name is of a term of this arena.
pub open spec fn lets_are_held(lets: Map<String, TermId>, terms: &Terms) -> bool {
    forall|key: String| #[trigger] lets.contains_key(key) ==> terms.holds(lets[key])
}

/// What a `let` named this word.
pub open spec fn shared_as(lets: Map<String, Tm>, text: Seq<char>) -> Option<Tm> {
    if exists|key: String| #[trigger] lets.contains_key(key) && key@ == text {
        Some(lets[choose|key: String| #[trigger] lets.contains_key(key) && key@ == text])
    } else {
        None
    }
}

/// What a word says: `true`, `false`, a number, then what a binder binds it to, then what a `let` named it, then the
/// constant it names.
pub open spec fn word_says(word: Seq<u8>, scope: Seq<(Seq<char>, Tm)>, reads: Reads, terms: &Terms, tree: Tm) -> bool {
    let text = decode_utf8(word);
    if text == "true"@ {
        tree == Tm::Bool(true)
    } else if text == "false"@ {
        tree == Tm::Bool(false)
    } else if number_word(word) {
        &&& tree is Int
        &&& number_in_range(word, i128::MIN as int, i128::MAX as int) == Some(tree->Int_0)
    } else {
        match bound_below(scope, text, scope.len() as int) {
            Some(bound) => tree == bound,
            None => match shared_as(reads.lets, text) {
                Some(shared) => tree == shared,
                None => {
                    &&& tree == Tm::App(Head::Symbol(tree->App_0->Symbol_0), Seq::empty())
                    &&& says_name(terms, tree->App_0->Symbol_0, text)
                },
            },
        }
    }
}

/// `(- t)`: the negative of a number that isn't below zero, as a solver prints one, and a negation of all else.
pub open spec fn negation_of(term: Tm) -> Tm {
    if term is Int && term->Int_0 >= 0 {
        Tm::Int(-term->Int_0)
    } else {
        Tm::App(Head::Op(Op::Neg), seq![term])
    }
}

/// What `negation_of` was given, if this is what it gave.
pub open spec fn what_is_negated(tree: Tm) -> Tm {
    match tree {
        Tm::Int(n) => Tm::Int(-n),
        Tm::App(_, args) => args[0],
        _ => tree,
    }
}

/// What a call of this head over these arguments says: `-` over one is `negation_of` it, an operator's word is that
/// operator, and any other names a function, a constructor or a selector.
pub open spec fn says_call(head: Seq<char>, trees: Seq<Tm>, terms: &Terms, tree: Tm) -> bool {
    if head == "-"@ && trees.len() == 1 {
        tree == negation_of(trees[0])
    } else {
        match op_named(head) {
            Some(op) => tree == Tm::App(Head::Op(op), trees),
            None => {
                &&& tree == Tm::App(Head::Symbol(tree->App_0->Symbol_0), trees)
                &&& says_name(terms, tree->App_0->Symbol_0, head)
            },
        }
    }
}

/// What a call's arguments are, read back from the tree it says.
pub open spec fn arguments_of(head: Seq<char>, count: int, tree: Tm) -> Seq<Tm> {
    if head == "-"@ && count == 1 {
        seq![what_is_negated(tree)]
    } else {
        match tree {
            Tm::App(_, args) => args,
            _ => Seq::empty(),
        }
    }
}

/// `binding`: this variable has the binding's name and the sort it says.
pub open spec fn binds_it(read: Read, var: V, terms: &Terms) -> bool {
    &&& says_name(terms, var.name, text_of_word(read->List_0[0]))
    &&& terms.holds_sort(var.sort)
    &&& says_ty(read->List_0[1], terms.ty_of(var.sort))
}

/// Each of these variables is its binding's.
pub open spec fn binds_these(bindings: Seq<Read>, vars: Seq<V>, terms: &Terms) -> bool {
    &&& vars.len() == bindings.len()
    &&& forall|at: int| 0 <= at < bindings.len() ==> binds_it(#[trigger] bindings[at], vars[at], terms)
}

/// What these bindings bind each name to.
pub open spec fn bound_by(bindings: Seq<Read>, vars: Seq<V>) -> Seq<(Seq<char>, Tm)> {
    Seq::new(bindings.len(), |at: int| (text_of_word(bindings[at]->List_0[0]), Tm::Var(vars[at])))
}

/// A proof's `(var x s)`.
pub open spec fn is_a_var_form(items: Seq<Read>, reads: Reads) -> bool {
    !reads.in_question && items.len() == 3 && says(items[0], "var"@) && items[1] is Word
}

/// A proof's `(purify t)`.
pub open spec fn is_a_purify_form(items: Seq<Read>, reads: Reads) -> bool {
    !reads.in_question && items.len() == 2 && says(items[0], "purify"@)
}

/// A proof's `(witness t i)`.
pub open spec fn is_a_witness_form(items: Seq<Read>, reads: Reads) -> bool {
    !reads.in_question && items.len() == 3 && says(items[0], "witness"@) && items[2] is Word
}

/// A proof's `(is C t)`, which no solver reads.
pub open spec fn is_a_proofs_tester(items: Seq<Read>, reads: Reads) -> bool {
    !reads.in_question && items.len() == 3 && says(items[0], "is"@) && items[1] is Word
}

/// `tree` is what this term's text says, under these binders, as this reading reads.
pub open spec fn says_term(read: Read, scope: Seq<(Seq<char>, Tm)>, reads: Reads, terms: &Terms, tree: Tm) -> bool
    decreases read, 0int,
{
    match read {
        Read::Word(word) => word_says(word, scope, reads, terms, tree),
        Read::Quoted(_) => false,
        Read::List(items) => {
            if items.len() == 3 && (says(items[0], "forall"@) || says(items[0], "exists"@)) && items[1] is List {
                &&& tree is Quant
                &&& tree->Quant_0 == (if says(items[0], "forall"@) { Quantifier::Forall } else { Quantifier::Exists })
                &&& binds_these(items[1]->List_0, tree->Quant_1, terms)
                &&& says_term(items[2], scope + bound_by(items[1]->List_0, tree->Quant_1), reads, terms, *tree->Quant_2)
            } else if is_a_var_form(items, reads) {
                &&& tree is Var
                &&& says_name(terms, tree->Var_0.name, text_of_word(items[1]))
                &&& terms.holds_sort(tree->Var_0.sort)
                &&& says_ty(items[2], terms.ty_of(tree->Var_0.sort))
            } else if is_a_purify_form(items, reads) {
                &&& tree is App
                &&& tree->App_0 is Purify
                &&& tree->App_1.len() == 1
                &&& says_term(items[1], scope, reads, terms, tree->App_1[0])
            } else if is_a_witness_form(items, reads) {
                &&& tree is Witness
                &&& number_in_range(items[2]->Word_0, i128::MIN as int, i128::MAX as int) == Some(tree->Witness_1 as int)
                &&& !number_is_negative(items[2]->Word_0)
                &&& says_term(items[1], scope, reads, terms, *tree->Witness_0)
            } else if is_a_proofs_tester(items, reads) {
                &&& tree is App
                &&& tree->App_0 is Is
                &&& says_name(terms, tree->App_0->Is_0, text_of_word(items[1]))
                &&& tree->App_1.len() == 1
                &&& says_term(items[2], scope, reads, terms, tree->App_1[0])
            } else if items.len() == 2 && items[0] is List {
                &&& is_a_tester(items[0]->List_0)
                &&& tree is App
                &&& tree->App_0 is Is
                &&& says_name(terms, tree->App_0->Is_0, text_of_word(items[0]->List_0[2]))
                &&& tree->App_1.len() == 1
                &&& says_term(items[1], scope, reads, terms, tree->App_1[0])
            } else {
                &&& items.len() >= 1
                &&& items[0] is Word
                &&& {
                    let head = text_of_word(items[0]);
                    let trees = arguments_of(head, items.len() - 1, tree);
                    &&& trees.len() == items.len() - 1
                    &&& says_call(head, trees, terms, tree)
                    &&& terms_say(items, 1, scope, reads, terms, trees)
                }
            }
        },
    }
}

/// These trees are what a call's arguments say, from this place on.
pub open spec fn terms_say(items: Seq<Read>, from: int, scope: Seq<(Seq<char>, Tm)>, reads: Reads, terms: &Terms, trees: Seq<Tm>) -> bool
    decreases items, items.len() - from,
{
    from < 0 || from >= items.len() || (says_term(items[from], scope, reads, terms, trees[from - 1]) && terms_say(items, from + 1, scope, reads, terms, trees))
}

/// What a scope of binders binds each name to.
pub open spec fn scope_of<'t>(scope: Seq<(&'t str, TermId)>, terms: &Terms) -> Seq<(Seq<char>, Tm)> {
    scope.map_values(|bound: (&'t str, TermId)| (bound.0@, terms.tm(bound.1)))
}

/// Every binder of a scope is a term of this arena.
pub open spec fn holds_scope<'t>(scope: Seq<(&'t str, TermId)>, terms: &Terms) -> bool {
    forall|place: int| 0 <= place < scope.len() ==> terms.holds(#[trigger] scope[place].1)
}

/// The fact a command says, if it does.
pub open spec fn fact_said_by(read: Read) -> Option<Read> {
    match read {
        Read::List(items) => if is_assert(items) { Some(items[1]) } else { None },
        _ => None,
    }
}

/// The facts these commands say, in their order.
pub open spec fn facts_said(reads: Seq<Read>, upto: int) -> Seq<Read>
    decreases upto,
{
    if upto <= 0 {
        Seq::empty()
    } else {
        match fact_said_by(reads[upto - 1]) {
            Some(fact) => facts_said(reads, upto - 1).push(fact),
            None => facts_said(reads, upto - 1),
        }
    }
}

/// These sorts say these `Ty`s, one for each.
pub open spec fn say_tys(reads: Seq<Read>, tys: Seq<Ty>) -> bool {
    &&& tys.len() == reads.len()
    &&& forall|at: int| 0 <= at < reads.len() ==> says_ty(#[trigger] reads[at], tys[at])
}

/// `constructor`, as `Signature` holds one: its name, and its fields' sorts by position.
pub open spec fn says_constructor(read: Read, entry: (Seq<char>, Seq<Ty>)) -> bool {
    &&& entry.0 == text_of_word(read->List_0[0])
    &&& entry.1.len() == read->List_0.len() - 1
    &&& forall|at: int| 0 <= at < entry.1.len() ==> says_ty(read->List_0[at + 1]->List_0[1], #[trigger] entry.1[at])
}

/// This `Ty` is what this field's sort says.
pub open spec fn says_field_sort_of(field: Read, ty: Ty) -> bool {
    says_ty(field->List_0[1], ty)
}

/// This `Ty` is what the sort of this constructor's field, at this place, says.
pub open spec fn says_field_sort(constructor: Read, place: int, ty: Ty) -> bool {
    says_field_sort_of(constructor->List_0[place + 1], ty)
}

/// What `Signature` holds of what this command declares is what it says.
pub open spec fn holds_what_it_says(sig: Signature, read: Read) -> bool {
    match read {
        Read::List(items) => {
            let name = text_of_word(items[1]);
            if is_declare_sort(items) {
                sig.sorts.contains(name)
            } else if is_declare_const(items) {
                &&& sig.symbol_of(name) is Some
                &&& sig.symbol_of(name)->Some_0.0.len() == 0
                &&& says_ty(items[2], sig.symbol_of(name)->Some_0.1)
            } else if is_declare_fun(items) {
                &&& sig.symbol_of(name) is Some
                &&& say_tys(items[2]->List_0, sig.symbol_of(name)->Some_0.0)
                &&& says_ty(items[3], sig.symbol_of(name)->Some_0.1)
            } else if is_declare_datatype(items) {
                &&& sig.ctors_of(name).len() == items[2]->List_0.len()
                &&& forall|at: int| 0 <= at < items[2]->List_0.len() ==> says_constructor(#[trigger] items[2]->List_0[at], sig.ctors_of(name)[at])
            } else {
                true
            }
        },
        _ => true,
    }
}

/// What the grammar read, written with single spaces, as `written` writes what the reader read.
pub open spec fn read_written(read: Read) -> Seq<char>
    decreases read, 0int,
{
    match read {
        Read::Word(word) => decode_utf8(word),
        Read::Quoted(quoted) => seq!['"'] + decode_utf8(quoted) + seq!['"'],
        Read::List(items) => seq!['('] + reads_written(items, items.len() as int) + seq![')'],
    }
}

/// The first `upto` of these, written with one space between each.
pub open spec fn reads_written(items: Seq<Read>, upto: int) -> Seq<char>
    decreases items, if upto <= 0 { 0nat } else { upto as nat },
{
    if upto <= 0 || upto > items.len() {
        Seq::empty()
    } else if upto == 1 {
        read_written(items[0])
    } else {
        reads_written(items, upto - 1) + seq![' '] + read_written(items[upto - 1])
    }
}

/// A question's commands, each written and ended by a line's end: what names it, so that blank space and comments
/// change nothing, as it is made of what the grammar read and of nothing else.
pub open spec fn canonical_text(reads: Seq<Read>, upto: int) -> Seq<char>
    decreases upto,
{
    if upto <= 0 {
        Seq::empty()
    } else {
        canonical_text(reads, upto - 1) + read_written(reads[upto - 1]) + seq!['\n']
    }
}

/// The sort this command declares, if it does.
pub open spec fn sorts_declared_by(read: Read) -> Seq<Seq<char>> {
    match read {
        Read::List(items) => if is_declare_sort(items) { seq![text_of_word(items[1])] } else { Seq::empty() },
        _ => Seq::empty(),
    }
}

/// The function this command declares, if it does.
pub open spec fn functions_declared_by(read: Read) -> Seq<Seq<char>> {
    match read {
        Read::List(items) => if is_declare_const(items) || is_declare_fun(items) { seq![text_of_word(items[1])] } else { Seq::empty() },
        _ => Seq::empty(),
    }
}

/// The datatype this command declares, if it does.
pub open spec fn datatypes_declared_by(read: Read) -> Seq<Seq<char>> {
    match read {
        Read::List(items) => if is_declare_datatype(items) { seq![text_of_word(items[1])] } else { Seq::empty() },
        _ => Seq::empty(),
    }
}

/// The sorts these commands declare.
pub open spec fn sorts_declared(reads: Seq<Read>, upto: int) -> Seq<Seq<char>>
    decreases upto,
{
    if upto <= 0 { Seq::empty() } else { sorts_declared(reads, upto - 1) + sorts_declared_by(reads[upto - 1]) }
}

/// The functions these commands declare.
pub open spec fn functions_declared(reads: Seq<Read>, upto: int) -> Seq<Seq<char>>
    decreases upto,
{
    if upto <= 0 { Seq::empty() } else { functions_declared(reads, upto - 1) + functions_declared_by(reads[upto - 1]) }
}

/// The datatypes these commands declare.
pub open spec fn datatypes_declared(reads: Seq<Read>, upto: int) -> Seq<Seq<char>>
    decreases upto,
{
    if upto <= 0 { Seq::empty() } else { datatypes_declared(reads, upto - 1) + datatypes_declared_by(reads[upto - 1]) }
}

/// What `Signature` holds past another it holds because these commands declared it.
pub open spec fn holds_nothing_they_dont_say(sig: Signature, before: Signature, reads: Seq<Read>) -> bool {
    let upto = reads.len() as int;
    &&& forall|text: Seq<char>| #[trigger] sig.sorts.contains(text) ==> before.sorts.contains(text) || sorts_declared(reads, upto).contains(text)
    &&& forall|text: Seq<char>| #[trigger] sig.symbol_of(text) is Some ==> before.symbol_of(text) is Some || functions_declared(reads, upto).contains(text)
    &&& forall|text: Seq<char>| (#[trigger] sig.ctors_of(text)).len() > 0 ==> before.ctors_of(text).len() > 0 || datatypes_declared(reads, upto).contains(text)
}

// What a text the grammar takes can still be refused for. The grammar says nothing of what a word names or of a term's
// sort, so a text inside it is refused only for one of these: a limit, a map keyed by what holds a map, a name declared
// as something else, or what these name in the text.

/// Refusals with nothing in the text to blame past the grammar: a limit, a map's key, a clash with a declaration a
/// lemma's question held.
pub open spec fn arena_refusal(why: Why) -> bool {
    match why {
        Why::Limit(_) => true,
        Why::Term(TermError::Limit(_)) | Why::Term(TermError::KeyHoldsAMap) | Why::Term(TermError::DeclaredTwice) | Why::Term(TermError::BadDatatype) | Why::Term(TermError::NotInThisArena) => true,
        _ => false,
    }
}

/// No name of the arena says this text.
pub open spec fn names_nothing(terms: &Terms, text: Seq<char>) -> bool {
    forall|name: NameId| !says_name(terms, name, text)
}

/// A sort's text is to blame: a word names no sort, or a map's part does.
pub open spec fn blames_sort(read: Read, terms: &Terms) -> bool
    decreases read,
{
    match read {
        Read::Word(_) => {
            let text = text_of_word(read);
            text != "Bool"@ && text != "Int"@ && forall|sort: SortId| terms.holds_sort(sort) ==> !terms.is_named(sort, text)
        },
        Read::Quoted(_) => false,
        Read::List(items) => items.len() == 3 && (blames_sort(items[1], terms) || blames_sort(items[2], terms)),
    }
}

/// A word is to blame: past the arithmetic's numbers, or naming no constant.
pub open spec fn blames_word(word: Seq<u8>, scope: Seq<(Seq<char>, Tm)>, reads: Reads, terms: &Terms) -> bool {
    let text = decode_utf8(word);
    if text == "true"@ || text == "false"@ {
        false
    } else if number_word(word) {
        number_in_range(word, i128::MIN as int, i128::MAX as int) is None
    } else {
        &&& bound_below(scope, text, scope.len() as int) is None
        &&& shared_as(reads.lets, text) is None
        &&& {
            ||| names_nothing(terms, text)
            ||| exists|name: NameId| #[trigger] says_name(terms, name, text)
                && sort_of(terms.sig(), Tm::App(Head::Symbol(name), Seq::empty())) is None
        }
    }
}

/// A call has no sort on what its arguments say: an operator's, or a name's, or its name names nothing.
pub open spec fn blames_call(head: Seq<char>, trees: Seq<Tm>, terms: &Terms) -> bool {
    if head == "-"@ && trees.len() == 1 {
        sort_of(terms.sig(), Tm::App(Head::Op(Op::Neg), trees)) is None
    } else {
        match op_named(head) {
            Some(op) => sort_of(terms.sig(), Tm::App(Head::Op(op), trees)) is None,
            None => {
                ||| names_nothing(terms, head)
                ||| exists|name: NameId| #[trigger] says_name(terms, name, head)
                    && sort_of(terms.sig(), Tm::App(Head::Symbol(name), trees)) is None
            },
        }
    }
}

/// A term's text is to blame, under these binders: one of its parts, or what those parts say having no sort.
pub open spec fn blames_term(read: Read, scope: Seq<(Seq<char>, Tm)>, reads: Reads, terms: &Terms) -> bool
    decreases read, 0int,
{
    match read {
        Read::Word(word) => blames_word(word, scope, reads, terms),
        Read::Quoted(_) => false,
        Read::List(items) => {
            if items.len() == 3 && (says(items[0], "forall"@) || says(items[0], "exists"@)) && items[1] is List {
                let bindings = items[1]->List_0;
                let quantifier = if says(items[0], "forall"@) { Quantifier::Forall } else { Quantifier::Exists };
                ||| exists|at: int| 0 <= at < bindings.len() && blames_sort(#[trigger] bindings[at]->List_0[1], terms)
                ||| blames_under(bindings, items[2], scope, reads, terms)
                ||| exists|vars: Seq<V>, body: Tm| binds_these(bindings, vars, terms)
                    && #[trigger] says_term(items[2], scope + bound_by(bindings, vars), reads, terms, body)
                    && sort_of(terms.sig(), Tm::Quant(quantifier, vars, Box::new(body))) is None
            } else if items.len() == 2 && items[0] is List {
                let text = text_of_word(items[0]->List_0[2]);
                ||| blames_term(items[1], scope, reads, terms)
                ||| names_nothing(terms, text)
                ||| exists|name: NameId, of: Tm| #[trigger] says_name(terms, name, text)
                    && #[trigger] says_term(items[1], scope, reads, terms, of)
                    && sort_of(terms.sig(), Tm::App(Head::Is(name), seq![of])) is None
            } else {
                ||| blames_part(items, 1, scope, reads, terms)
                ||| exists|trees: Seq<Tm>| trees.len() == items.len() - 1
                    && #[trigger] terms_say(items, 1, scope, reads, terms, trees)
                    && blames_call(text_of_word(items[0]), trees, terms)
            }
        },
    }
}

/// A quantifier's body is to blame, under some variables for its bindings.
pub open spec fn blames_under(bindings: Seq<Read>, body: Read, scope: Seq<(Seq<char>, Tm)>, reads: Reads, terms: &Terms) -> bool
    decreases body, 1int,
{
    exists|vars: Seq<V>| #[trigger] binds_these(bindings, vars, terms) && blames_term(body, scope + bound_by(bindings, vars), reads, terms)
}

/// One of a call's arguments is to blame, from this place on.
pub open spec fn blames_part(items: Seq<Read>, from: int, scope: Seq<(Seq<char>, Tm)>, reads: Reads, terms: &Terms) -> bool
    decreases items, items.len() - from,
{
    0 <= from < items.len() && (blames_term(items[from], scope, reads, terms) || blames_part(items, from + 1, scope, reads, terms))
}

/// A command's text is to blame: a sort it names, a constructor's field's sort, or its fact.
pub open spec fn blames_command(read: Read, terms: &Terms) -> bool {
    match read {
        Read::List(items) => {
            if is_declare_const(items) {
                blames_sort(items[2], terms)
            } else if is_declare_fun(items) {
                ||| blames_sort(items[3], terms)
                ||| exists|at: int| 0 <= at < items[2]->List_0.len() && blames_sort(#[trigger] items[2]->List_0[at], terms)
            } else if is_declare_datatype(items) {
                exists|at: int, field: int| 0 <= at < items[2]->List_0.len() && 1 <= field < items[2]->List_0[at]->List_0.len()
                    && blames_sort(#[trigger] items[2]->List_0[at]->List_0[field]->List_0[1], terms)
            } else if is_assert(items) {
                ||| blames_term(items[1], Seq::empty(), as_a_question(), terms)
                ||| exists|tree: Tm| #[trigger] says_term(items[1], Seq::empty(), as_a_question(), terms, tree)
                    && sort_of(terms.sig(), tree) != Some(BOOL)
            } else {
                false
            }
        },
        _ => false,
    }
}

/// These are the terms this question's facts say, one for each and in their order.
pub open spec fn are_the_facts_of(facts: Seq<TermId>, reads: Seq<Read>, terms: &Terms) -> bool {
    let said = facts_said(reads, reads.len() as int);
    &&& facts.len() == said.len()
    &&& forall|at: int| 0 <= at < facts.len() ==> terms.holds(#[trigger] facts[at]) && says_term(said[at], Seq::empty(), as_a_question(), terms, terms.tm(facts[at]))
}
@*/

/*@
/// A list reads as what its items read as.
pub proof fn a_list_reads_as_its_items(sexp: Sexp)
    requires
        sexp is List,
    ensures
        shape(sexp) is List,
        shape(sexp)->List_0.len() == sexp->List_0@.len(),
        forall|at: int| 0 <= at < sexp->List_0@.len() ==> #[trigger] shape(sexp)->List_0[at] == shape(sexp->List_0@[at]),
{
    shapes_hold_each(sexp->List_0@, sexp->List_0@.len() as int);
}

/// A word reads as its own text.
pub proof fn a_word_reads_as_itself(word: &str)
    ensures
        text_of_word(Read::Word(word.spec_bytes())) == word@,
{
    encode_utf8_decode_utf8(word@);
}

/// A binding's name and sort stay what they were as an arena grows.
proof fn binds_it_stays(read: Read, var: V, before: &Terms, after: &Terms)
    requires
        binds_it(read, var, before),
        after.extends(before),
        before.reads_well(),
    ensures
        binds_it(read, var, after),
{
    after.name_stays(before, var.name);
    after.ty_stays(before, var.sort);
}

/// What a term's text says stays what it said as an arena grows.
proof fn says_term_stays(read: Read, scope: Seq<(Seq<char>, Tm)>, reads: Reads, before: &Terms, after: &Terms, tree: Tm)
    requires
        says_term(read, scope, reads, before, tree),
        after.extends(before),
        before.reads_well(),
    ensures
        says_term(read, scope, reads, after, tree),
    decreases read, 0int,
{
    match read {
        Read::Word(word) => {
            let text = decode_utf8(word);
            if text != "true"@ && text != "false"@ && !number_word(word) && bound_below(scope, text, scope.len() as int) is None
                && shared_as(reads.lets, text) is None {
                after.name_stays(before, tree->App_0->Symbol_0);
            }
        },
        Read::Quoted(_) => {},
        Read::List(items) => {
            if items.len() == 3 && (says(items[0], "forall"@) || says(items[0], "exists"@)) && items[1] is List {
                let bindings = items[1]->List_0;
                let vars = tree->Quant_1;
                assert forall|at: int| 0 <= at < bindings.len() implies binds_it(#[trigger] bindings[at], vars[at], after) by {
                    binds_it_stays(bindings[at], vars[at], before, after);
                }
                says_term_stays(items[2], scope + bound_by(bindings, vars), reads, before, after, *tree->Quant_2);
            } else if is_a_var_form(items, reads) {
                after.name_stays(before, tree->Var_0.name);
                after.ty_stays(before, tree->Var_0.sort);
            } else if is_a_purify_form(items, reads) {
                says_term_stays(items[1], scope, reads, before, after, tree->App_1[0]);
            } else if is_a_witness_form(items, reads) {
                says_term_stays(items[1], scope, reads, before, after, *tree->Witness_0);
            } else if is_a_proofs_tester(items, reads) {
                after.name_stays(before, tree->App_0->Is_0);
                says_term_stays(items[2], scope, reads, before, after, tree->App_1[0]);
            } else if items.len() == 2 && items[0] is List {
                after.name_stays(before, tree->App_0->Is_0);
                says_term_stays(items[1], scope, reads, before, after, tree->App_1[0]);
            } else {
                let head = text_of_word(items[0]);
                let trees = arguments_of(head, items.len() - 1, tree);
                terms_say_stays(items, 1, scope, reads, before, after, trees);
                if !(head == "-"@ && trees.len() == 1) && op_named(head) is None {
                    after.name_stays(before, tree->App_0->Symbol_0);
                }
            }
        },
    }
}

proof fn terms_say_stays(items: Seq<Read>, from: int, scope: Seq<(Seq<char>, Tm)>, reads: Reads, before: &Terms, after: &Terms, trees: Seq<Tm>)
    requires
        terms_say(items, from, scope, reads, before, trees),
        after.extends(before),
        before.reads_well(),
    ensures
        terms_say(items, from, scope, reads, after, trees),
    decreases items, items.len() - from,
{
    if 0 <= from < items.len() {
        says_term_stays(items[from], scope, reads, before, after, trees[from - 1]);
        terms_say_stays(items, from + 1, scope, reads, before, after, trees);
    }
}

/// How a reading reads stays what it was as an arena keeps its terms.
proof fn reads_stay(in_question: bool, lets: Map<String, TermId>, before: &Terms, after: &Terms)
    requires
        lets_are_held(lets, before),
        after.keeps_terms_of(before),
    ensures
        lets_are_held(lets, after),
        reads_with(in_question, lets, after) == reads_with(in_question, lets, before),
{
    assert forall|key: String| #[trigger] lets.contains_key(key) implies after.holds(lets[key]) by {
        assert(before.holds(lets[key]));
    }
    let now = reads_with(in_question, lets, after).lets;
    let then = reads_with(in_question, lets, before).lets;
    assert forall|key: String| #[trigger] now.contains_key(key) implies now[key] == then[key] by {
        assert(before.holds(lets[key]));
    }
    assert(now =~= then);
}

/// A question has no `let` names.
proof fn a_question_reads_so(terms: &Terms)
    ensures
        reads_with(true, Map::<String, TermId>::empty(), terms) == as_a_question(),
        lets_are_held(Map::<String, TermId>::empty(), terms),
{
    assert(reads_with(true, Map::<String, TermId>::empty(), terms).lets =~= Map::<String, Tm>::empty());
}

/// A `let` name is found by its text.
proof fn shared_is_found(in_question: bool, lets: Map<String, TermId>, key: String, terms: &Terms)
    requires
        declarations_are_lawful(),
    ensures
        lets.contains_key(key) ==> shared_as(reads_with(in_question, lets, terms).lets, key@) == Some(terms.tm(lets[key])),
        !lets.contains_key(key) ==> shared_as(reads_with(in_question, lets, terms).lets, key@) is None,
{
    let named = reads_with(in_question, lets, terms).lets;
    if lets.contains_key(key) {
        assert(named.contains_key(key) && key@ == key@);
        let chosen = choose|other: String| #[trigger] named.contains_key(other) && other@ == key@;
        assert(chosen == key);
    } else {
        if exists|other: String| #[trigger] named.contains_key(other) && other@ == key@ {
            let chosen = choose|other: String| #[trigger] named.contains_key(other) && other@ == key@;
            assert(chosen == key);
        }
    }
}

/// The words of a proof's forms are different words from a quantifier's and from each other.
proof fn forms_are_different_words()
    ensures
        "witness"@ != "forall"@,
        "witness"@ != "exists"@,
        "witness"@ != "var"@,
        "is"@ != "var"@,
        "is"@ != "witness"@,
{
    reveal_strlit("witness");
    reveal_strlit("forall");
    reveal_strlit("exists");
    reveal_strlit("var");
    reveal_strlit("is");
}

/// A scope of binders stays what it was as an arena keeps its terms.
proof fn scope_stays<'t>(scope: Seq<(&'t str, TermId)>, before: &Terms, after: &Terms)
    requires
        holds_scope(scope, before),
        after.keeps_terms_of(before),
    ensures
        holds_scope(scope, after),
        scope_of(scope, after) == scope_of(scope, before),
{
    assert forall|place: int| 0 <= place < scope.len() implies after.holds(#[trigger] scope[place].1) by {
        assert(before.holds(scope[place].1));
    }
    assert forall|place: int| 0 <= place < scope.len() implies #[trigger] scope_of(scope, after)[place] == scope_of(scope, before)[place] by {
        assert(before.holds(scope[place].1));
    }
    assert(scope_of(scope, after) =~= scope_of(scope, before));
}

/// `-` gives back what it was given.
proof fn negation_tells_what_it_negated(term: Tm)
    ensures
        what_is_negated(negation_of(term)) == term,
{
    if term is Int && term->Int_0 >= 0 {
        assert(what_is_negated(Tm::Int(-term->Int_0)) == Tm::Int(-(-term->Int_0)));
        assert(-(-term->Int_0) == term->Int_0);
    } else {
        assert(seq![term][0] == term);
    }
}

/// A call's arguments can be read back from what it says.
proof fn a_call_tells_its_arguments(head: Seq<char>, trees: Seq<Tm>, terms: &Terms, tree: Tm)
    requires
        says_call(head, trees, terms, tree),
    ensures
        arguments_of(head, trees.len() as int, tree) == trees,
{
    if head == "-"@ && trees.len() == 1 {
        negation_tells_what_it_negated(trees[0]);
        assert(arguments_of(head, trees.len() as int, tree) =~= trees);
    }
}

/// These arguments are what a call's items say, by what each one says.
proof fn terms_say_each(items: Seq<Read>, from: int, scope: Seq<(Seq<char>, Tm)>, reads: Reads, terms: &Terms, trees: Seq<Tm>)
    requires
        1 <= from,
        forall|at: int| from <= at < items.len() ==> says_term(#[trigger] items[at], scope, reads, terms, trees[at - 1]),
    ensures
        terms_say(items, from, scope, reads, terms, trees),
    decreases items.len() - from,
{
    if from < items.len() {
        terms_say_each(items, from + 1, scope, reads, terms, trees);
    }
}

/// A call's parts say what it says.
proof fn a_call_says<'t>(reads: Seq<Read>, scope: Seq<(Seq<char>, Tm)>, how: Reads, before: &Terms, after: &Terms, ids: Seq<TermId>, tree: Tm)
    requires
        reads.len() >= 1,
        reads[0] is Word,
        ids.len() == reads.len() - 1,
        forall|place: int| 0 <= place < ids.len() ==> #[trigger] says_term(reads[place + 1], scope, how, before, before.tm(ids[place])),
        says_call(text_of_word(reads[0]), before.tms(ids), after, tree),
        after.extends(before),
        before.reads_well(),
    ensures
        arguments_of(text_of_word(reads[0]), reads.len() - 1, tree) == before.tms(ids),
        terms_say(reads, 1, scope, how, after, before.tms(ids)),
{
    a_call_tells_its_arguments(text_of_word(reads[0]), before.tms(ids), after, tree);
    let trees = before.tms(ids);
    assert forall|at: int| 1 <= at < reads.len() implies says_term(#[trigger] reads[at], scope, how, after, trees[at - 1]) by {
        let place = at - 1;
        assert(says_term(reads[place + 1], scope, how, before, before.tm(ids[place])));
        assert(reads[place + 1] == reads[at]);
        says_term_stays(reads[at], scope, how, before, after, before.tm(ids[place]));
    }
    terms_say_each(reads, 1, scope, how, after, trees);
}

/// A scope after its binders binds them to their variables.
proof fn scope_of_binders<'t>(scope: Seq<(&'t str, TermId)>, above: Seq<(&'t str, TermId)>, binder: Seq<Sexp>, ids: Seq<TermId>, terms: &Terms, older: &Terms)
    requires
        scope.len() == above.len() + binder.len(),
        ids.len() == binder.len(),
        scope.subrange(0, above.len() as int) == above,
        forall|place: int| 0 <= place < binder.len() ==> binding_says(scope[above.len() + place], #[trigger] shape(binder[place])),
        forall|place: int| 0 <= place < binder.len() ==> #[trigger] scope[above.len() + place].1 == ids[place],
        forall|place: int| 0 <= place < ids.len() ==> terms.tm(#[trigger] ids[place]) is Var,
        holds_scope(above, older),
        terms.keeps_terms_of(older),
    ensures
        scope_of(scope, terms) == scope_of(above, older) + bound_by(shapes(binder, binder.len() as int), vars_of(terms.tms(ids))),
{
    shapes_hold_each(binder, binder.len() as int);
    scope_stays(above, older, terms);
    let reads = shapes(binder, binder.len() as int);
    let vars = vars_of(terms.tms(ids));
    let said = scope_of(above, older) + bound_by(reads, vars);
    assert forall|at: int| 0 <= at < scope.len() implies #[trigger] scope_of(scope, terms)[at] == said[at] by {
        if at < above.len() {
            assert(scope.subrange(0, above.len() as int)[at] == scope[at]);
            assert(scope_of(above, terms)[at] == scope_of(above, older)[at]);
            assert(scope_of(above, terms)[at] == (above[at].0@, terms.tm(above[at].1)));
        } else {
            let place = at - above.len();
            assert(binding_says(scope[above.len() + place], shape(binder[place])));
            assert(scope[above.len() + place].1 == ids[place]);
            assert(terms.tm(ids[place]) is Var);
            assert(terms.tms(ids)[place] == terms.tm(ids[place]));
            assert(vars[place] == terms.tm(ids[place])->Var_0);
            assert(reads[place] == shape(binder[place]));
        }
    }
    assert(scope_of(scope, terms) =~= said);
}

/// A function that is read, then declared, has its name and nothing else does.
proof fn a_function_is_read_then_declared(terms: &Terms, sorted: &Terms, before: &Terms, name: Seq<char>)
    requires
        terms.declares_only(sorted, Seq::empty(), seq![name], Seq::empty()),
        sorted.read_more_of(before),
        sorted.reads_well(),
    ensures
        terms.declares_only(before, Seq::empty(), seq![name], Seq::empty()),
{
    sorted.a_read_declares_nothing(before);
    terms.declares_only_through(
        sorted,
        before,
        (Seq::empty(), seq![name], Seq::empty()),
        (Seq::empty(), Seq::empty(), Seq::empty()),
        (Seq::empty(), seq![name], Seq::empty()),
    );
}

/// A datatype that closes has its name and nothing else does, from its sort and the fields read since.
proof fn a_datatype_closes_what_opened_it(terms: &Terms, read_it: &Terms, opened: &Terms, before: &Terms, name: Seq<char>)
    requires
        terms.declares_only(read_it, Seq::empty(), Seq::empty(), Seq::empty()),
        read_it.read_more_of(opened),
        read_it.reads_well(),
        opened.reads_well(),
        opened.declares_only(before, Seq::empty(), Seq::empty(), seq![name]),
    ensures
        terms.declares_only(before, Seq::empty(), Seq::empty(), seq![name]),
{
    read_it.a_read_declares_nothing(opened);
    read_it.declares_only_through(
        opened,
        before,
        (Seq::empty(), Seq::empty(), Seq::empty()),
        (Seq::empty(), Seq::empty(), seq![name]),
        (Seq::empty(), Seq::empty(), seq![name]),
    );
    terms.declares_only_through(
        read_it,
        before,
        (Seq::empty(), Seq::empty(), Seq::empty()),
        (Seq::empty(), Seq::empty(), seq![name]),
        (Seq::empty(), Seq::empty(), seq![name]),
    );
}

/// One more command keeps the sorts said, each said once.
proof fn sorts_said_go_on<'t>(commands: Seq<Sexp>, reads: Seq<Read>, at: int, before: Set<&'t str>, after: Set<&'t str>)
    requires
        0 <= at < commands.len(),
        reads.len() == commands.len(),
        forall|place: int| 0 <= place < commands.len() ==> #[trigger] reads[place] == shape(commands[place]),
        before.subset_of(after),
        forall|place: int| 0 <= place < at ==> (sort_said_by(#[trigger] shape(commands[place])) matches Some(text) ==> said_in(before, text)),
        sort_said_by(shape(commands[at])) matches Some(text) ==> !said_in(before, text) && said_in(after, text),
    ensures
        forall|place: int| 0 <= place < at + 1 ==> (sort_said_by(#[trigger] shape(commands[place])) matches Some(text) ==> said_in(after, text)),
        sort_said_by(reads[at]) is Some ==> forall|before_it: int| 0 <= before_it < at ==> #[trigger] sort_said_by(reads[before_it]) != sort_said_by(reads[at]),
{
    assert forall|place: int| 0 <= place < at + 1 implies (sort_said_by(#[trigger] shape(commands[place])) matches Some(text) ==> said_in(after, text)) by {
        if place < at {
            if let Some(text) = sort_said_by(shape(commands[place])) {
                assert(said_in(before, text));
                said_in_stays(before, after, text);
            }
        }
    }
    if sort_said_by(reads[at]) is Some {
        assert forall|place: int| 0 <= place < at implies #[trigger] sort_said_by(reads[place]) != sort_said_by(reads[at]) by {
            if sort_said_by(reads[place]) == sort_said_by(reads[at]) {
                assert(sort_said_by(shape(commands[place])) == sort_said_by(reads[at]));
                assert(said_in(before, sort_said_by(reads[at])->0));
            }
        }
    }
}

/// One more command keeps the functions said, each said once.
proof fn functions_said_go_on<'t>(commands: Seq<Sexp>, reads: Seq<Read>, at: int, before: Set<&'t str>, after: Set<&'t str>)
    requires
        0 <= at < commands.len(),
        reads.len() == commands.len(),
        forall|place: int| 0 <= place < commands.len() ==> #[trigger] reads[place] == shape(commands[place]),
        before.subset_of(after),
        forall|place: int| 0 <= place < at ==> (function_said_by(#[trigger] shape(commands[place])) matches Some(text) ==> said_in(before, text)),
        function_said_by(shape(commands[at])) matches Some(text) ==> !said_in(before, text) && said_in(after, text),
    ensures
        forall|place: int| 0 <= place < at + 1 ==> (function_said_by(#[trigger] shape(commands[place])) matches Some(text) ==> said_in(after, text)),
        function_said_by(reads[at]) is Some ==> forall|before_it: int| 0 <= before_it < at ==> #[trigger] function_said_by(reads[before_it]) != function_said_by(reads[at]),
{
    assert forall|place: int| 0 <= place < at + 1 implies (function_said_by(#[trigger] shape(commands[place])) matches Some(text) ==> said_in(after, text)) by {
        if place < at {
            if let Some(text) = function_said_by(shape(commands[place])) {
                assert(said_in(before, text));
                said_in_stays(before, after, text);
            }
        }
    }
    if function_said_by(reads[at]) is Some {
        assert forall|place: int| 0 <= place < at implies #[trigger] function_said_by(reads[place]) != function_said_by(reads[at]) by {
            if function_said_by(reads[place]) == function_said_by(reads[at]) {
                assert(function_said_by(shape(commands[place])) == function_said_by(reads[at]));
                assert(said_in(before, function_said_by(reads[at])->0));
            }
        }
    }
}

/// One more command keeps a question's facts what its text says.
proof fn a_fact_goes_on(reads: Seq<Read>, at: int, facts_before: Seq<TermId>, facts: Seq<TermId>, before: &Terms, terms: &Terms)
    requires
        0 <= at < reads.len(),
        facts_before.len() == facts_said(reads, at).len(),
        forall|place: int| 0 <= place < facts_before.len() ==> before.holds(#[trigger] facts_before[place])
            && says_term(facts_said(reads, at)[place], Seq::empty(), as_a_question(), before, before.tm(facts_before[place])),
        terms.extends(before),
        terms.keeps_terms_of(before),
        before.reads_well(),
        match fact_said_by(reads[at]) {
            Some(fact) => {
                &&& facts.len() == facts_before.len() + 1
                &&& facts.drop_last() == facts_before
                &&& terms.holds(facts.last())
                &&& says_term(fact, Seq::empty(), as_a_question(), terms, terms.tm(facts.last()))
            },
            None => facts == facts_before,
        },
    ensures
        facts.len() == facts_said(reads, at + 1).len(),
        forall|place: int| 0 <= place < facts.len() ==> terms.holds(#[trigger] facts[place])
            && says_term(facts_said(reads, at + 1)[place], Seq::empty(), as_a_question(), terms, terms.tm(facts[place])),
{
    let said = facts_said(reads, at);
    let said_now = facts_said(reads, at + 1);
    assert forall|place: int| 0 <= place < facts_before.len() implies #[trigger] said_now[place] == said[place] by {
        if let Some(fact) = fact_said_by(reads[at]) {
            assert(said_now == said.push(fact));
        }
    }
    assert(facts.len() == said_now.len());
    assert forall|place: int| 0 <= place < facts.len()
        implies terms.holds(#[trigger] facts[place]) && says_term(said_now[place], Seq::empty(), as_a_question(), terms, terms.tm(facts[place])) by {
        if place < facts_before.len() {
            if fact_said_by(reads[at]) is Some {
                assert(facts.drop_last()[place] == facts[place]);
            }
            assert(facts[place] == facts_before[place]);
            assert(before.holds(facts_before[place]));
            assert(says_term(said[place], Seq::empty(), as_a_question(), before, before.tm(facts_before[place])));
            says_term_stays(said[place], Seq::empty(), as_a_question(), before, terms, before.tm(facts_before[place]));
        } else {
            assert(said_now == said.push(fact_said_by(reads[at])->0));
            assert(place == facts.len() - 1);
        }
    }
}

/// One more command keeps what `Signature` holds of each.
proof fn what_it_says_goes_on(reads: Seq<Read>, at: int, before: &Terms, terms: &Terms)
    requires
        0 <= at < reads.len(),
        forall|place: int| 0 <= place < at ==> holds_what_it_says(before.signature(), #[trigger] reads[place]),
        holds_what_it_says(terms.signature(), reads[at]),
        terms.extends(before),
        before.ready(),
        terms.ready(),
    ensures
        forall|place: int| 0 <= place < at + 1 ==> holds_what_it_says(terms.signature(), #[trigger] reads[place]),
{
    assert forall|place: int| 0 <= place < at + 1 implies holds_what_it_says(terms.signature(), #[trigger] reads[place]) by {
        if place < at {
            holds_what_it_says_stays(reads[place], before, terms);
        }
    }
}

/// What holds of one list holds of it joined with another.
proof fn joined_holds<A>(one: Seq<A>, other: Seq<A>)
    ensures
        forall|item: A| #[trigger] one.contains(item) ==> (one + other).contains(item),
        forall|item: A| #[trigger] other.contains(item) ==> (one + other).contains(item),
{
    assert forall|item: A| #[trigger] one.contains(item) implies (one + other).contains(item) by {
        let at = choose|at: int| 0 <= at < one.len() && one[at] == item;
        assert((one + other)[at] == item);
    }
    assert forall|item: A| #[trigger] other.contains(item) implies (one + other).contains(item) by {
        let at = choose|at: int| 0 <= at < other.len() && other[at] == item;
        assert((one + other)[one.len() + at] == item);
    }
}

/// One more command keeps what an arena declared named by the commands.
proof fn what_it_declares_goes_on(reads: Seq<Read>, at: int, before: &Terms, older: &Terms, terms: &Terms)
    requires
        0 <= at < reads.len(),
        before.reads_well(),
        before.declares_only(older, sorts_declared(reads, at), functions_declared(reads, at), datatypes_declared(reads, at)),
        terms.declares_only(before, sorts_declared_by(reads[at]), functions_declared_by(reads[at]), datatypes_declared_by(reads[at])),
    ensures
        terms.declares_only(older, sorts_declared(reads, at + 1), functions_declared(reads, at + 1), datatypes_declared(reads, at + 1)),
{
    joined_holds(sorts_declared(reads, at), sorts_declared_by(reads[at]));
    joined_holds(functions_declared(reads, at), functions_declared_by(reads[at]));
    joined_holds(datatypes_declared(reads, at), datatypes_declared_by(reads[at]));
    terms.declares_only_through(
        before,
        older,
        (sorts_declared_by(reads[at]), functions_declared_by(reads[at]), datatypes_declared_by(reads[at])),
        (sorts_declared(reads, at), functions_declared(reads, at), datatypes_declared(reads, at)),
        (sorts_declared(reads, at + 1), functions_declared(reads, at + 1), datatypes_declared(reads, at + 1)),
    );
}

/// What is written of an S-expression is what is written of what the grammar read.
proof fn written_is_of_what_is_read(sexp: Sexp)
    ensures
        written(sexp) == read_written(shape(sexp)),
    decreases sexp, 0int,
{
    match sexp {
        Sexp::Word(word) => {
            encode_utf8_decode_utf8(word@);
        },
        Sexp::Quoted(quoted) => {
            encode_utf8_decode_utf8(quoted@);
        },
        Sexp::List(items) => {
            shapes_hold_each(items@, items@.len() as int);
            written_items_are_of_what_is_read(items@, items@.len() as int);
        },
    }
}

proof fn written_items_are_of_what_is_read(items: Seq<Sexp>, upto: int)
    requires
        upto <= items.len(),
    ensures
        written_items(items, upto) == reads_written(shapes(items, items.len() as int), upto),
    decreases items, if upto <= 0 { 0nat } else { upto as nat },
{
    shapes_hold_each(items, items.len() as int);
    let reads = shapes(items, items.len() as int);
    if upto == 1 {
        written_is_of_what_is_read(items[0]);
    } else if upto > 1 {
        written_items_are_of_what_is_read(items, upto - 1);
        written_is_of_what_is_read(items[upto - 1]);
    }
}

/// What `Signature` holds of a command it goes on holding as an arena grows.
proof fn holds_what_it_says_stays(read: Read, before: &Terms, after: &Terms)
    requires
        holds_what_it_says(before.signature(), read),
        after.extends(before),
        before.ready(),
        after.ready(),
    ensures
        holds_what_it_says(after.signature(), read),
{
    if let Read::List(items) = read {
        let name = text_of_word(items[1]);
        after.signature_stays(before, name);
    }
}

/// A quantifier's parts say what it says.
proof fn a_quantifier_says(
    reads: Seq<Read>,
    above: Seq<(Seq<char>, Tm)>,
    how: Reads,
    ids: Seq<TermId>,
    bound: &Terms,
    read_it: &Terms,
    terms: &Terms,
    body: TermId,
    tree: Tm,
)
    requires
        reads.len() == 3,
        says(reads[0], "forall"@) || says(reads[0], "exists"@),
        reads[1] is List,
        ids.len() == reads[1]->List_0.len(),
        forall|place: int| 0 <= place < ids.len() ==> bound.holds(#[trigger] ids[place]),
        forall|place: int| 0 <= place < ids.len() ==> #[trigger] binds_it(reads[1]->List_0[place], bound.tm(ids[place])->Var_0, bound),
        read_it.keeps_terms_of(bound),
        read_it.extends(bound),
        terms.extends(read_it),
        bound.reads_well(),
        read_it.reads_well(),
        says_term(reads[2], above + bound_by(reads[1]->List_0, vars_of(bound.tms(ids))), how, read_it, read_it.tm(body)),
        tree is Quant,
        tree->Quant_0 == (if says(reads[0], "forall"@) { Quantifier::Forall } else { Quantifier::Exists }),
        tree->Quant_1 == vars_of(read_it.tms(ids)),
        *tree->Quant_2 == read_it.tm(body),
    ensures
        says_term(Read::List(reads), above, how, terms, tree),
{
    let bindings = reads[1]->List_0;
    let vars = vars_of(bound.tms(ids));
    terms.extends_on(read_it, bound);
    assert forall|place: int| 0 <= place < vars.len() implies #[trigger] vars_of(read_it.tms(ids))[place] == vars[place] by {
        assert(bound.holds(ids[place]));
        assert(read_it.tms(ids)[place] == read_it.tm(ids[place]));
        assert(bound.tms(ids)[place] == bound.tm(ids[place]));
    }
    assert(vars_of(read_it.tms(ids)) =~= vars);
    assert forall|at: int| 0 <= at < bindings.len() implies binds_it(#[trigger] bindings[at], vars[at], terms) by {
        assert(bound.tms(ids)[at] == bound.tm(ids[at]));
        assert(binds_it(bindings[at], bound.tm(ids[at])->Var_0, bound));
        binds_it_stays(bindings[at], vars[at], bound, terms);
    }
    says_term_stays(reads[2], above + bound_by(bindings, vars), how, read_it, terms, read_it.tm(body));
}

/// `term*`, each one by one.
proof fn terms_from_each(items: Seq<Read>, from: int, bound: Seq<Seq<char>>)
    requires
        0 <= from,
        forall|at: int| from <= at < items.len() ==> reads_as_term(#[trigger] items[at], bound),
    ensures
        terms_from(items, from, bound),
    decreases items.len() - from,
{
    if from < items.len() {
        terms_from_each(items, from + 1, bound);
    }
}

/// One more command that says what it says for the first time keeps a question's names said once.
proof fn a_command_joins(reads: Seq<Read>, upto: int)
    requires
        0 <= upto < reads.len(),
        says_each_declaration_once(reads, upto),
        sort_said_by(reads[upto]) is Some ==> forall|before: int| 0 <= before < upto ==> #[trigger] sort_said_by(reads[before]) != sort_said_by(reads[upto]),
        function_said_by(reads[upto]) is Some ==> forall|before: int| 0 <= before < upto ==> #[trigger] function_said_by(reads[before]) != function_said_by(reads[upto]),
    ensures
        says_each_declaration_once(reads, upto + 1),
{
    assert forall|one: int, other: int| 0 <= one < other < upto + 1 && sort_said_by(reads[one]) is Some
        implies #[trigger] sort_said_by(reads[one]) != #[trigger] sort_said_by(reads[other]) by {
    }
    assert forall|one: int, other: int| 0 <= one < other < upto + 1 && function_said_by(reads[one]) is Some
        implies #[trigger] function_said_by(reads[one]) != #[trigger] function_said_by(reads[other]) by {
    }
}

/// Whether a set holds every `str` that says this text, which is the one, as `declarations_are_lawful` has it.
pub open spec fn said_in<'t>(said: Set<&'t str>, text: Seq<char>) -> bool {
    forall|word: &'t str| #[trigger] word@ == text ==> said.contains(word)
}

proof fn said_in_stays<'t>(before: Set<&'t str>, after: Set<&'t str>, text: Seq<char>)
    requires
        said_in(before, text),
        before.subset_of(after),
    ensures
        said_in(after, text),
{
}

proof fn said_in_a_new_one<'t>(before: Set<&'t str>, word: &'t str)
    requires
        declarations_are_lawful(),
    ensures
        said_in(before.insert(word), word@),
        !before.contains(word) ==> !said_in(before, word@),
        before.subset_of(before.insert(word)),
{
}

/// The words that start a command are different words.
proof fn heads_are_different_words()
    ensures
        "declare-sort"@ != "declare-const"@,
        "declare-sort"@ != "declare-fun"@,
        "declare-sort"@ != "declare-datatype"@,
        "declare-sort"@ != "assert"@,
        "declare-const"@ != "declare-fun"@,
        "declare-const"@ != "declare-datatype"@,
        "declare-const"@ != "assert"@,
        "declare-fun"@ != "declare-datatype"@,
        "declare-fun"@ != "assert"@,
        "declare-datatype"@ != "assert"@,
{
    reveal_strlit("declare-sort");
    reveal_strlit("declare-const");
    reveal_strlit("declare-fun");
    reveal_strlit("declare-datatype");
    reveal_strlit("assert");
}

/// What a field declared is, of what the grammar read.
pub open spec fn field_says(field: FieldDeclaration, read: Read) -> bool {
    field.selector@ == text_of_word(read->List_0[0])
}

/// What a constructor declared is, of what the grammar read.
pub open spec fn declaration_says(declared: ConstructorDeclaration, read: Read) -> bool {
    &&& declared.name@ == text_of_word(read->List_0[0])
    &&& declared.fields@.len() == read->List_0.len() - 1
    &&& forall|at: int| 0 <= at < declared.fields@.len() ==> field_says(#[trigger] declared.fields@[at], read->List_0[at + 1])
}

/// What `Terms::declare_datatype` held to its declarations holds of what the grammar read.
proof fn what_is_said_once_reads_once(declared: Seq<ConstructorDeclaration>, constructors: Seq<Sexp>)
    requires
        declared.len() == constructors.len(),
        forall|place: int| 0 <= place < declared.len() ==> declaration_says(#[trigger] declared[place], shape(constructors[place])),
        forall|place: int| 0 <= place < constructors.len() ==> reads_as_constructor(#[trigger] shape(constructors[place])),
        says_each_name_once(declared),
    ensures
        says_each_name_once_as_read(shapes(constructors, constructors.len() as int)),
{
    let reads = shapes(constructors, constructors.len() as int);
    shapes_hold_each(constructors, constructors.len() as int);
    assert forall|one: int, field: int, other: int, other_field: int|
        says_at(reads, one, field) && says_at(reads, other, other_field) && (one != other || field != other_field)
        implies #[trigger] name_as_read(reads, one, field) != #[trigger] name_as_read(reads, other, other_field) by {
        assert(declaration_says(declared[one], shape(constructors[one])));
        assert(declaration_says(declared[other], shape(constructors[other])));
        assert(is_said_before(declared, one, field, declared.len() as int, -1));
        assert(is_said_before(declared, other, other_field, declared.len() as int, -1));
        assert(name_said(declared, one, field) != name_said(declared, other, other_field));
        if field >= 0 {
            assert(field_says(declared[one].fields@[field], shape(constructors[one])->List_0[field + 1]));
        }
        if other_field >= 0 {
            assert(field_says(declared[other].fields@[other_field], shape(constructors[other])->List_0[other_field + 1]));
        }
    }
}

/// What a binder's place in a scope holds, of what the grammar read.
pub open spec fn binding_says<'t>(bound: (&'t str, TermId), read: Read) -> bool {
    bound.0@ == text_of_word(read->List_0[0])
}

/// A scope after its binders holds their names.
proof fn names_of_binders<'t>(scope: Seq<(&'t str, TermId)>, before: Seq<(&'t str, TermId)>, binder: Seq<Sexp>)
    requires
        scope.len() == before.len() + binder.len(),
        scope.subrange(0, before.len() as int) == before,
        forall|place: int| 0 <= place < binder.len() ==> binding_says(scope[before.len() + place], #[trigger] shape(binder[place])),
    ensures
        names_in_scope(scope) == names_in_scope(before) + binders_of(shapes(binder, binder.len() as int)),
{
    shapes_hold_each(binder, binder.len() as int);
    assert forall|at: int| 0 <= at < before.len() implies scope[at] == before[at] by {
        assert(scope.subrange(0, before.len() as int)[at] == scope[at]);
    }
    let reads = shapes(binder, binder.len() as int);
    assert forall|at: int| 0 <= at < names_in_scope(scope).len()
        implies #[trigger] names_in_scope(scope)[at] == (names_in_scope(before) + binders_of(reads))[at] by {
        if at >= before.len() {
            let place = at - before.len();
            assert(binding_says(scope[before.len() + place], shape(binder[place])));
            assert(binders_of(reads)[place] == text_of_word(reads[place]->List_0[0]));
        }
    }
    assert(names_in_scope(scope) =~= names_in_scope(before) + binders_of(reads));
}

/// Each of these nests no deeper than this, so all of them don't.
proof fn most_nested_within(items: Seq<Read>, upto: int, most: nat)
    requires
        upto <= items.len(),
        forall|at: int| 0 <= at < upto ==> #[trigger] nesting(items[at]) <= most,
    ensures
        most_nested(items, upto) <= most,
    decreases if upto <= 0 { 0nat } else { upto as nat },
{
    if upto > 0 {
        most_nested_within(items, upto - 1, most);
        assert(nesting(items[upto - 1]) <= most);
    }
}

/// What the grammar reads with this many levels to go nests no deeper.
proof fn one_at_nests(b: Seq<u8>, at: int, left: nat)
    ensures
        one_at(b, at, left) matches Some((read, _)) ==> nesting(read) <= left,
    decreases b.len() - at, 0int,
{
    if 0 <= at < b.len() && b[at] == b'(' && left > 0 {
        items_at_nest(b, at + 1, (left - 1) as nat);
        if let Some((items, _)) = items_at(b, at + 1, (left - 1) as nat) {
            most_nested_within(items, items.len() as int, (left - 1) as nat);
        }
    }
}

proof fn items_at_nest(b: Seq<u8>, at: int, left: nat)
    ensures
        items_at(b, at, left) matches Some((items, _)) ==> forall|k: int| 0 <= k < items.len() ==> #[trigger] nesting(items[k]) <= left,
    decreases b.len() - at, 1int,
{
    let start = past_blank(b, at);
    if !(start < at || start >= b.len()) && b[start] != b')' {
        one_at_nests(b, start, left);
        if let Some((item, after)) = one_at(b, start, left) {
            if !(after <= start || after > b.len()) {
                items_at_nest(b, after, left);
                if let Some((rest, _)) = items_at(b, after, left) {
                    let items = seq![item] + rest;
                    assert forall|k: int| 0 <= k < items.len() implies #[trigger] nesting(items[k]) <= left by {
                        if k > 0 {
                            assert(items[k] == rest[k - 1]);
                        }
                    }
                }
            }
        }
    }
}

/// So does what it reads of a whole text.
proof fn all_at_nests(b: Seq<u8>, at: int, top: nat)
    ensures
        all_at(b, at, top) matches Some(reads) ==> forall|k: int| 0 <= k < reads.len() ==> #[trigger] nesting(reads[k]) <= top,
    decreases b.len() - at,
{
    let start = past_blank(b, at);
    if !(start < at) && start < b.len() {
        one_at_nests(b, start, top);
        if let Some((one, after)) = one_at(b, start, top) {
            if !(after <= start || after > b.len()) {
                all_at_nests(b, after, top);
                if let Some(rest) = all_at(b, after, top) {
                    let reads = seq![one] + rest;
                    assert forall|k: int| 0 <= k < reads.len() implies #[trigger] nesting(reads[k]) <= top by {
                        if k > 0 {
                            assert(reads[k] == rest[k - 1]);
                        }
                    }
                }
            }
        }
    }
}

/// A text the reader takes: what a question's text is, as the grammar says it.
pub open spec fn is_a_question(text: &str, top: nat) -> bool {
    &&& plain_text(text@)
    &&& all_at(text.spec_bytes(), 0, top) is Some
    &&& {
        let reads = all_at(text.spec_bytes(), 0, top)->0;
        &&& forall|at: int| 0 <= at < reads.len() ==> #[trigger] words_plain(reads[at])
        &&& forall|at: int| 0 <= at < reads.len() ==> #[trigger] reads_as_command(reads[at])
        &&& says_each_declaration_once(reads, reads.len() as int)
    }
}

/// The names a scope of binders holds.
pub open spec fn names_in_scope<'t>(scope: Seq<(&'t str, TermId)>) -> Seq<Seq<char>> {
    scope.map_values(|bound: (&'t str, TermId)| bound.0@)
}
@*/

/*@
/// What rustc's derived orders must be for the reader's sets and maps to do as they say, as C-12's trusted base holds.
pub open spec fn reading_is_ordered() -> bool {
    keys_are_lawful() && declarations_are_lawful()
}
@*/

/// A question as it was read: its facts, and its commands written so that blank space and comments change nothing.
pub struct ReadQuestion {
    pub facts: Vec<TermId>,
    pub canonical: String,
}

/// Reads a question into an arena, with the levels this limit gives. Its facts are closed:
/// the text has no way to write a free variable.
pub fn read_question_by(top: Limit<Levels>, terms: &mut Terms, text: &str) -> Result<ReadQuestion, Why> /*@ named read @*/
/*@
    requires
        old(terms).ready(),
        reading_is_ordered(),
    ensures
        final(terms).reads_well(),
        final(terms).extends(old(terms)),
        final(terms).keeps_terms_of(old(terms)),
        read matches Ok(question) ==> {
            &&& is_a_question(text, top.levels())
            &&& final(terms).ready()
            &&& final(terms).says_only_what_lean_can()
            &&& forall|at: int| 0 <= at < question.facts@.len() ==> final(terms).is_a_formula(#[trigger] question.facts@[at])
            &&& are_the_facts_of(question.facts@, all_at(text.spec_bytes(), 0, top.levels())->0, final(terms))
            &&& question.canonical@ == canonical_text(all_at(text.spec_bytes(), 0, top.levels())->0, all_at(text.spec_bytes(), 0, top.levels())->0.len() as int)
            &&& holds_nothing_they_dont_say(final(terms).signature(), old(terms).signature(), all_at(text.spec_bytes(), 0, top.levels())->0)
            &&& forall|at: int| 0 <= at < all_at(text.spec_bytes(), 0, top.levels())->0.len()
                ==> holds_what_it_says(final(terms).signature(), #[trigger] all_at(text.spec_bytes(), 0, top.levels())->0[at])
        },
        read matches Err(why) ==> {
            ||| !is_a_question(text, top.levels())
            ||| arena_refusal(why)
            ||| exists|at: int| 0 <= at < all_at(text.spec_bytes(), 0, top.levels())->0.len()
                && blames_command(#[trigger] all_at(text.spec_bytes(), 0, top.levels())->0[at], final(terms))
        },
@*/ {
    /*@ proof { old(terms).extends_itself(); old(terms).ready_holds(); all_at_nests(text.spec_bytes(), 0, top.levels()); } @*/
    /*@ let ghost in_grammar = is_a_question(text, top.levels()); @*/
    if !is_plain_text(text) {
        return Err(Why::Unsupported);
    }
    let commands = read_sexps_by(top, text)?;
    /*@ let ghost reads = shapes(commands@, commands@.len() as int); @*/
    /*@ proof { shapes_hold_each(commands@, commands@.len() as int); } @*/
    for command in /*@ one: @*/ commands.iter()
    /*@
        invariant
            *terms == *old(terms),
            terms.extends(old(terms)),
            terms.keeps_terms_of(old(terms)),
            terms.reads_well(),
            forall|at: int| 0 <= at < one.index@ ==> #[trigger] words_plain(shape(commands@[at])),
            all_at(text.spec_bytes(), 0, top.levels()) == Some(reads),
            reads.len() == commands@.len(),
            forall|at: int| 0 <= at < commands@.len() ==> #[trigger] reads[at] == shape(commands@[at]),
            forall|k: int| 0 <= k < reads.len() ==> #[trigger] nesting(reads[k]) <= top.levels(),
            in_grammar == is_a_question(text, top.levels()),
    @*/
    {
        /*@ proof { assert(reads[one.index@ as int] == shape(*command)); } @*/
        refuse_words_a_solver_reads_otherwise(command, DepthLeft::of(top))?;
    }
    /*@ proof { terms.read_nothing_more(); terms.a_read_declares_nothing(terms); assert(reads.len() == commands@.len()); } @*/
    let mut sorts_said: BTreeSet<&str> = BTreeSet::new();
    let mut functions_said: BTreeSet<&str> = BTreeSet::new();
    let mut facts: Vec<TermId> = Vec::new();
    let mut canonical = String::new();
    for command in /*@ one: @*/ commands.iter()
    /*@
        invariant
            terms.ready(),
            terms.extends(old(terms)),
            terms.keeps_terms_of(old(terms)),
            reading_is_ordered(),
            forall|at: int| 0 <= at < facts@.len() ==> terms.is_a_formula(#[trigger] facts@[at]),
            forall|at: int| 0 <= at < one.index@ ==> #[trigger] reads_as_command(shape(commands@[at])),
            forall|at: int| 0 <= at < one.index@ ==> (sort_said_by(#[trigger] shape(commands@[at])) matches Some(text) ==> said_in(sorts_said@, text)),
            forall|at: int| 0 <= at < one.index@ ==> (function_said_by(#[trigger] shape(commands@[at])) matches Some(text) ==> said_in(functions_said@, text)),
            says_each_declaration_once(reads, one.index@ as int),
            reads.len() == commands@.len(),
            forall|at: int| 0 <= at < commands@.len() ==> #[trigger] reads[at] == shape(commands@[at]),
            facts@.len() == facts_said(reads, one.index@ as int).len(),
            forall|at: int| 0 <= at < facts@.len() ==> terms.holds(#[trigger] facts@[at]) && says_term(facts_said(reads, one.index@ as int)[at], Seq::empty(), as_a_question(), terms, terms.tm(facts@[at])),
            forall|at: int| 0 <= at < one.index@ ==> holds_what_it_says(terms.signature(), #[trigger] reads[at]),
            canonical@ == canonical_text(reads, one.index@ as int),
            old(terms).ready(),
            terms.declares_only(old(terms), sorts_declared(reads, one.index@ as int), functions_declared(reads, one.index@ as int), datatypes_declared(reads, one.index@ as int)),
            all_at(text.spec_bytes(), 0, top.levels()) == Some(reads),
            forall|k: int| 0 <= k < reads.len() ==> #[trigger] nesting(reads[k]) <= top.levels(),
            in_grammar == is_a_question(text, top.levels()),
    @*/
    {
        /*@ let ghost at = one.index@ as int; @*/
        /*@ let ghost before = *terms; @*/
        /*@ let ghost facts_before = facts@; @*/
        /*@ let ghost sorts_before = sorts_said@; @*/
        /*@ let ghost functions_before = functions_said@; @*/
        /*@ proof { terms.ready_holds(); } @*/
        /*@
        proof {
            assert forall|place: int| 0 <= place < at implies (sort_said_by(#[trigger] shape(commands@[place])) matches Some(text) ==> said_in(sorts_before, text)) by {}
            assert forall|place: int| 0 <= place < at implies (function_said_by(#[trigger] shape(commands@[place])) matches Some(text) ==> said_in(functions_before, text)) by {}
        }
        @*/
        /*@ let ghost canonical_before = canonical@; @*/
        /*@ proof { assert(reads[at] == shape(*command)); } @*/
        write_sexp(command, &mut canonical, DepthLeft::of(top))?;
        canonical.push('\n');
        /*@
        proof {
            written_is_of_what_is_read(*command);
            assert(canonical@ =~= canonical_before + read_written(reads[at]) + seq!['\n']);
            assert(canonical@ == canonical_text(reads, at + 1));
        }
        @*/
        let done = read_command(top, terms, command, &mut sorts_said, &mut functions_said, &mut facts);
        /*@
        proof {
            terms.extends_on(&before, old(terms));
            terms.keeps_on(&before, old(terms));
            if done is Err && in_grammar && !arena_refusal(done->Err_0) {
                assert(reads_as_command(reads[at]));
                assert(blames_command(reads[at], terms));
            }
            if done is Ok {
                sorts_said_go_on(commands@, reads, at, sorts_before, sorts_said@);
                functions_said_go_on(commands@, reads, at, functions_before, functions_said@);
                a_command_joins(reads, at);
                a_fact_goes_on(reads, at, facts_before, facts@, &before, terms);
                before.ready_holds();
                what_it_says_goes_on(reads, at, &before, terms);
                what_it_declares_goes_on(reads, at, &before, old(terms), terms);
            }
        }
        @*/
        done?;
    }
    /*@
    proof {
        terms.ready_holds();
        terms.says_it_as_lean_can();
        assert(all_at(text.spec_bytes(), 0, top.levels())->0 == reads);
        assert(are_the_facts_of(facts@, reads, terms));
        let upto = reads.len() as int;
        assert forall|said: Seq<char>| #[trigger] terms.signature().sorts.contains(said) implies old(terms).signature().sorts.contains(said) || sorts_declared(reads, upto).contains(said) by {
            terms.signature_holds_only(old(terms), said, sorts_declared(reads, upto), functions_declared(reads, upto), datatypes_declared(reads, upto));
        }
        assert forall|said: Seq<char>| #[trigger] terms.signature().symbol_of(said) is Some implies old(terms).signature().symbol_of(said) is Some || functions_declared(reads, upto).contains(said) by {
            terms.signature_holds_only(old(terms), said, sorts_declared(reads, upto), functions_declared(reads, upto), datatypes_declared(reads, upto));
        }
        assert forall|said: Seq<char>| (#[trigger] terms.signature().ctors_of(said)).len() > 0 implies old(terms).signature().ctors_of(said).len() > 0 || datatypes_declared(reads, upto).contains(said) by {
            terms.signature_holds_only(old(terms), said, sorts_declared(reads, upto), functions_declared(reads, upto), datatypes_declared(reads, upto));
        }
    }
    @*/
    Ok(ReadQuestion { facts, canonical })
}

/// One command of a question.
fn read_command<'t>(
    top: Limit<Levels>,
    terms: &mut Terms,
    command: &Sexp<'t>,
    sorts_said: &mut BTreeSet<&'t str>,
    functions_said: &mut BTreeSet<&'t str>,
    facts: &mut Vec<TermId>,
) -> Result<(), Why> /*@ named done @*/
/*@
    requires
        old(terms).ready(),
        reading_is_ordered(),
        forall|at: int| 0 <= at < old(facts)@.len() ==> old(terms).is_a_formula(#[trigger] old(facts)@[at]),
    ensures
        final(terms).reads_well(),
        final(terms).extends(old(terms)),
        final(terms).keeps_terms_of(old(terms)),
        done is Ok ==> {
            &&& final(terms).ready()
            &&& reads_as_command(shape(*command))
            &&& forall|at: int| 0 <= at < final(facts)@.len() ==> final(terms).is_a_formula(#[trigger] final(facts)@[at])
            &&& old(sorts_said)@.subset_of(final(sorts_said)@)
            &&& old(functions_said)@.subset_of(final(functions_said)@)
            &&& sort_said_by(shape(*command)) matches Some(text) ==> !said_in(old(sorts_said)@, text) && said_in(final(sorts_said)@, text)
            &&& function_said_by(shape(*command)) matches Some(text) ==> !said_in(old(functions_said)@, text) && said_in(final(functions_said)@, text)
            &&& match fact_said_by(shape(*command)) {
                Some(fact) => {
                    &&& final(facts)@.len() == old(facts)@.len() + 1
                    &&& final(facts)@.drop_last() == old(facts)@
                    &&& final(terms).holds(final(facts)@.last())
                    &&& says_term(fact, Seq::empty(), as_a_question(), final(terms), final(terms).tm(final(facts)@.last()))
                },
                None => final(facts)@ == old(facts)@,
            }
            &&& holds_what_it_says(final(terms).signature(), shape(*command))
            &&& final(terms).declares_only(old(terms), sorts_declared_by(shape(*command)), functions_declared_by(shape(*command)), datatypes_declared_by(shape(*command)))
        },
        done matches Err(why) ==> (reads_as_command(shape(*command)) && nesting(shape(*command)) <= top.levels()
            ==> arena_refusal(why) || blames_command(shape(*command), final(terms))),
@*/ {
    /*@ proof { old(terms).extends_itself(); old(terms).read_nothing_more(); old(terms).ready_holds(); heads_are_different_words(); } @*/
    /*@ let ghost in_grammar = reads_as_command(shape(*command)) && nesting(shape(*command)) <= top.levels(); @*/
    /*@ let ghost command_read = shape(*command); @*/
    let items = command.list().ok_or(Why::Malformed)?;
    /*@
    proof {
        a_list_reads_as_its_items(*command);
        if items@.len() >= 1 {
            assert(command_read->List_0[0] == shape(items@[0]));
        }
    }
    @*/
    let Some(Sexp::Word(head)) = items.first() else {
        return Err(Why::Unsupported);
    };
    /*@
    proof {
        a_word_reads_as_itself(*head);
        assert forall|at: int| 0 <= at < items@.len() implies #[trigger] command_read->List_0[at] == shape(items@[at]) by {}
        assert forall|at: int| 0 <= at < items@.len() implies nesting(#[trigger] shape(items@[at])) < nesting(command_read) by {
            a_list_is_deeper_than_each(*command, at);
        }
    }
    @*/
    if *head == "declare-sort" {
        let [_, Sexp::Word(name), Sexp::Word(zero)] = items else {
            return Err(Why::Unsupported);
        };
        /*@
        proof {
            a_word_reads_as_itself(*name);
            a_word_reads_as_itself(*zero);
            assert(command_read->List_0[1] == shape(items@[1]));
            assert(command_read->List_0[2] == shape(items@[2]));
        }
        @*/
        if *zero == "0" {
            refuse_reserved_sort(name)?;
            said_once(sorts_said, name)?;
            let declared = terms.declare_sort(name);
            /*@
            proof {
                terms.ready_holds();
                a_word_reads_as_itself(*head);
                a_word_reads_as_itself(*name);
                a_word_reads_as_itself(*zero);
                said_in_a_new_one(old(sorts_said)@, *name);
                terms.formulas_stay(old(terms), facts@);
                let r = shape(*command)->List_0;
                assert(r[0] == shape(items@[0]));
                assert(r[1] == shape(items@[1]));
                assert(r[2] == shape(items@[2]));
                assert(is_declare_sort(r));
                assert(sort_said_by(shape(*command)) == Some((*name)@));
                assert(!is_declare_const(r) && !is_declare_fun(r));
                assert(function_said_by(shape(*command)) is None);
                assert(fact_said_by(shape(*command)) is None);
                assert(reads_as_command(shape(*command)));
                assert(!said_in(old(sorts_said)@, (*name)@));
                assert(said_in(sorts_said@, (*name)@));
                assert(functions_said@ == old(functions_said)@);
                if declared is Ok {
                    terms.signature_says_sort(declared->Ok_0, (*name)@);
                    assert(sorts_declared_by(shape(*command)) =~= seq![(*name)@]);
                    assert(functions_declared_by(shape(*command)) =~= Seq::<Seq<char>>::empty());
                    assert(datatypes_declared_by(shape(*command)) =~= Seq::<Seq<char>>::empty());
                }
            }
            @*/
            declared?;
            /*@
            proof {
                assert(old(sorts_said)@.subset_of(sorts_said@));
                assert(old(functions_said)@.subset_of(functions_said@));
            }
            @*/
            return Ok(());
        }
        return Err(Why::Unsupported);
    }
    if *head == "declare-const" {
        let [_, Sexp::Word(name), sort] = items else {
            return Err(Why::Unsupported);
        };
        /*@
        proof {
            a_word_reads_as_itself(*name);
            assert(command_read->List_0[1] == shape(items@[1]));
            assert(command_read->List_0[2] == shape(*sort));
        }
        @*/
        refuse_reserved(name)?;
        said_once(functions_said, name)?;
        let result = read_sort(terms, sort, DepthLeft::of(top));
        /*@ proof { terms.a_read_extends(old(terms)); terms.ready_carries_on(old(terms)); terms.ready_holds(); } @*/
        let result = result?;
        /*@ let ghost sorted = *terms; @*/
        let no_params: Vec<SortId> = Vec::new();
        /*@ let ghost params_said = no_params@; @*/
        let declared = terms.declare_function(name, no_params, result);
        /*@
        proof {
            terms.extends_on(&sorted, old(terms));
            terms.keeps_on(&sorted, old(terms));
            terms.ready_holds();
            a_word_reads_as_itself(*head);
            a_word_reads_as_itself(*name);
            said_in_a_new_one(old(functions_said)@, *name);
            terms.formulas_stay(old(terms), facts@);
            let r = shape(*command)->List_0;
            assert(r[0] == shape(items@[0]));
            assert(r[1] == shape(items@[1]));
            assert(r[2] == shape(items@[2]));
            assert(is_declare_const(r));
            assert(function_said_by(shape(*command)) == Some((*name)@));
            assert(!is_declare_sort(r) && !is_declare_datatype(r));
            assert(sort_said_by(shape(*command)) is None);
            assert(fact_said_by(shape(*command)) is None);
            assert(reads_as_command(shape(*command)));
            assert(!said_in(old(functions_said)@, (*name)@));
            assert(said_in(functions_said@, (*name)@));
            assert(sorts_said@ == old(sorts_said)@);
            assert forall|at: int| 0 <= at < facts@.len() implies terms.is_a_formula(#[trigger] facts@[at]) by {}
            if declared is Ok {
                terms.ty_stays(&sorted, result);
                terms.signature_says_function(declared->Ok_0, (*name)@, params_said, result);
                assert(params_said.map_values(|param: SortId| terms.ty_of(param)).len() == 0);
                a_function_is_read_then_declared(terms, &sorted, old(terms), (*name)@);
                assert(functions_declared_by(shape(*command)) =~= seq![(*name)@]);
                assert(sorts_declared_by(shape(*command)) =~= Seq::<Seq<char>>::empty());
                assert(datatypes_declared_by(shape(*command)) =~= Seq::<Seq<char>>::empty());
            }
        }
        @*/
        declared?;
        /*@
        proof {
            assert(old(sorts_said)@.subset_of(sorts_said@));
            assert(old(functions_said)@.subset_of(functions_said@));
        }
        @*/
        return Ok(());
    }
    if *head == "declare-fun" {
        let [_, Sexp::Word(name), Sexp::List(params), result] = items else {
            return Err(Why::Unsupported);
        };
        /*@
        proof {
            a_word_reads_as_itself(*name);
            assert(command_read->List_0[1] == shape(items@[1]));
        }
        @*/
        refuse_reserved(name)?;
        said_once(functions_said, name)?;
        let mut sorts: Vec<SortId> = Vec::new();
        /*@ let ghost params_read = command_read->List_0[2]->List_0; @*/
        /*@
        proof {
            assert(command_read->List_0[2] == shape(items@[2]));
            assert(command_read->List_0[3] == shape(items@[3]));
            a_list_reads_as_its_items(items@[2]);
            a_list_is_deeper_than_each(*command, 2);
            assert forall|at: int| 0 <= at < params@.len() implies #[trigger] params_read[at] == shape(params@[at])
                && nesting(params_read[at]) < nesting(command_read) by {
                a_list_is_deeper_than_each(items@[2], at);
            }
        }
        @*/
        for param in /*@ each: @*/ params.iter()
        /*@
            invariant
                in_grammar == (reads_as_command(command_read) && nesting(command_read) <= top.levels()),
                command_read == shape(*command),
                command_read is List,
                in_grammar ==> is_declare_fun(command_read->List_0),
                params_read == command_read->List_0[2]->List_0,
                params_read.len() == params@.len(),
                forall|at: int| 0 <= at < params@.len() ==> #[trigger] params_read[at] == shape(params@[at])
                    && nesting(params_read[at]) < nesting(command_read),
                terms.ready(),
                terms.read_more_of(old(terms)),
                forall|at: int| 0 <= at < sorts@.len() ==> terms.holds_sort(#[trigger] sorts@[at]),
                reading_is_ordered(),
                forall|at: int| 0 <= at < each.index@ ==> reads_as_sort(#[trigger] shape(params@[at])),
                sorts@.len() == each.index@,
                forall|at: int| 0 <= at < each.index@ ==> says_ty(#[trigger] shape(params@[at]), terms.ty_of(sorts@[at])),
        @*/
        {
            /*@ let ghost before_param = *terms; @*/
            /*@ let ghost sorts_before = sorts@; @*/
            /*@ let ghost place_of_this = each.index@ as int; @*/
            /*@ proof { terms.ready_holds(); } @*/
            let one = read_sort(terms, param, DepthLeft::of(top));
            /*@ proof { terms.read_more_on(&before_param, old(terms)); terms.ready_carries_on(&before_param); terms.a_read_extends(&before_param); terms.sorts_are_held_on(&before_param, sorts@); terms.a_read_extends(old(terms)); terms.ready_holds(); before_param.ready_holds(); } @*/
            /*@
            proof {
                if in_grammar && one is Err && !arena_refusal(one->Err_0) {
                    assert(params_read[place_of_this] == shape(*param));
                    assert(all_read_as_sorts(params_read));
                    assert(reads_as_sort(params_read[place_of_this]));
                    assert(blames_sort(params_read[place_of_this], terms));
                }
            }
            @*/
            sorts.push(one?);
            /*@
            proof {
                assert forall|at: int| 0 <= at < place_of_this + 1 implies says_ty(#[trigger] shape(params@[at]), terms.ty_of(sorts@[at])) by {
                    if at < place_of_this {
                        assert(sorts@[at] == sorts_before[at]);
                        assert(before_param.holds_sort(sorts_before[at]));
                        terms.ty_stays(&before_param, sorts_before[at]);
                    }
                }
            }
            @*/
        }
        /*@ let ghost before_result = *terms; @*/
        /*@ proof { terms.ready_holds(); } @*/
        let result = read_sort(terms, result, DepthLeft::of(top));
        /*@ proof { terms.read_more_on(&before_result, old(terms)); terms.ready_carries_on(&before_result); terms.a_read_extends(&before_result); terms.sorts_are_held_on(&before_result, sorts@); terms.a_read_extends(old(terms)); terms.ready_holds(); before_result.ready_holds(); } @*/
        let result = result?;
        /*@ let ghost sorted = *terms; @*/
        /*@ let ghost params_said = sorts@; @*/
        /*@ let ghost result_said = items@[3]; @*/
        let declared = terms.declare_function(name, sorts, result);
        /*@
        proof {
            terms.extends_on(&sorted, old(terms));
            terms.keeps_on(&sorted, old(terms));
            terms.ready_holds();
            a_word_reads_as_itself(*head);
            a_word_reads_as_itself(*name);
            said_in_a_new_one(old(functions_said)@, *name);
            terms.formulas_stay(old(terms), facts@);
            a_list_reads_as_its_items(items@[2]);
            let r = shape(*command)->List_0;
            assert(r[0] == shape(items@[0]));
            assert(r[1] == shape(items@[1]));
            assert(r[2] == shape(items@[2]));
            assert(r[3] == shape(items@[3]));
            assert forall|at: int| 0 <= at < r[2]->List_0.len() implies reads_as_sort(#[trigger] r[2]->List_0[at]) by {
                assert(r[2]->List_0[at] == shape(params@[at]));
            }
            assert(all_read_as_sorts(r[2]->List_0));
            assert(is_declare_fun(r));
            assert(function_said_by(shape(*command)) == Some((*name)@));
            assert(!is_declare_sort(r) && !is_declare_datatype(r));
            assert(sort_said_by(shape(*command)) is None);
            assert(fact_said_by(shape(*command)) is None);
            assert(reads_as_command(shape(*command)));
            assert(!said_in(old(functions_said)@, (*name)@));
            assert(said_in(functions_said@, (*name)@));
            assert(sorts_said@ == old(sorts_said)@);
            assert forall|at: int| 0 <= at < facts@.len() implies terms.is_a_formula(#[trigger] facts@[at]) by {}
            if declared is Ok {
                terms.ty_stays(&sorted, result);
                terms.signature_says_function(declared->Ok_0, (*name)@, params_said, result);
                terms.extends_on(&sorted, &before_result);
                a_function_is_read_then_declared(terms, &sorted, old(terms), (*name)@);
                assert(functions_declared_by(shape(*command)) =~= seq![(*name)@]);
                assert(sorts_declared_by(shape(*command)) =~= Seq::<Seq<char>>::empty());
                assert(datatypes_declared_by(shape(*command)) =~= Seq::<Seq<char>>::empty());
                let tys = params_said.map_values(|param: SortId| terms.ty_of(param));
                assert forall|at: int| 0 <= at < r[2]->List_0.len() implies says_ty(#[trigger] r[2]->List_0[at], tys[at]) by {
                    assert(r[2]->List_0[at] == shape(params@[at]));
                    assert(sorted.holds_sort(params_said[at]));
                    assert(before_result.holds_sort(params_said[at])) by { }
                    terms.ty_stays(&before_result, params_said[at]);
                    assert(says_ty(shape(params@[at]), before_result.ty_of(params_said[at])));
                }
            }
        }
        @*/
        declared?;
        /*@
        proof {
            assert(old(sorts_said)@.subset_of(sorts_said@));
            assert(old(functions_said)@.subset_of(functions_said@));
        }
        @*/
        return Ok(());
    }
    if *head == "declare-datatype" {
        let [_, Sexp::Word(name), Sexp::List(constructors)] = items else {
            return Err(Why::Unsupported);
        };
        /*@
        proof {
            a_word_reads_as_itself(*name);
            assert(command_read->List_0[1] == shape(items@[1]));
        }
        @*/
        refuse_reserved_sort(name)?;
        said_once(sorts_said, name)?;
        /*@
        proof {
            assert(command_read->List_0[2] == shape(items@[2]));
            a_list_reads_as_its_items(items@[2]);
            a_list_is_deeper_than_each(*command, 2);
            assert forall|at: int| 0 <= at < constructors@.len() implies #[trigger] command_read->List_0[2]->List_0[at] == shape(constructors@[at])
                && nesting(shape(constructors@[at])) < nesting(shape(items@[2])) by {
                a_list_is_deeper_than_each(items@[2], at);
            }
            if in_grammar {
                assert(is_declare_datatype(command_read->List_0));
                assert forall|at: int| 0 <= at < constructors@.len()
                    implies reads_as_constructor(#[trigger] shape(constructors@[at])) && nesting(shape(constructors@[at])) <= top.levels() by {
                    assert(command_read->List_0[2]->List_0[at] == shape(constructors@[at]));
                }
                assert(constructors@.len() > 0);
            }
        }
        @*/
        let declared = declare_datatype(top, terms, name, constructors.as_slice());
        /*@
        proof {
            if declared is Err && in_grammar && !arena_refusal(declared->Err_0) {
                let (at, field) = choose|at: int, field: int| 0 <= at < constructors@.len() && 1 <= field < shape(constructors@[at])->List_0.len()
                    && #[trigger] blames_sort(shape(constructors@[at])->List_0[field]->List_0[1], terms);
                assert(command_read->List_0[2]->List_0[at] == shape(constructors@[at]));
                assert(blames_sort(command_read->List_0[2]->List_0[at]->List_0[field]->List_0[1], terms));
            }
            if declared is Ok {
                terms.ready_holds();
                terms.formulas_stay(old(terms), facts@);
                a_word_reads_as_itself(*name);
                let reads = shape(items@[2])->List_0;
                a_list_reads_as_its_items(items@[2]);
                assert forall|at: int| 0 <= at < reads.len() implies says_constructor(#[trigger] reads[at], terms.signature().ctors_of((*name)@)[at]) by {
                    assert(reads[at] == shape(constructors@[at]));
                }
            }
            a_word_reads_as_itself(*head);
            a_word_reads_as_itself(*name);
            said_in_a_new_one(old(sorts_said)@, *name);
            a_list_reads_as_its_items(items@[2]);
            let r = shape(*command)->List_0;
            assert(r[0] == shape(items@[0]));
            assert(r[1] == shape(items@[1]));
            assert(r[2] == shape(items@[2]));
            if declared is Ok {
                assert forall|at: int| 0 <= at < r[2]->List_0.len() implies reads_as_constructor(#[trigger] r[2]->List_0[at]) by {
                    assert(r[2]->List_0[at] == shape(constructors@[at]));
                }
                assert(r[2]->List_0 == shapes(constructors@, constructors@.len() as int));
                assert(is_declare_datatype(r));
                assert(sort_said_by(shape(*command)) == Some((*name)@));
                assert(!is_declare_const(r) && !is_declare_fun(r));
                assert(function_said_by(shape(*command)) is None);
                assert(fact_said_by(shape(*command)) is None);
                assert(reads_as_command(shape(*command)));
                assert(!said_in(old(sorts_said)@, (*name)@));
                assert(said_in(sorts_said@, (*name)@));
                assert(functions_said@ == old(functions_said)@);
                assert forall|at: int| 0 <= at < facts@.len() implies terms.is_a_formula(#[trigger] facts@[at]) by {}
                assert(datatypes_declared_by(shape(*command)) =~= seq![(*name)@]);
                assert(sorts_declared_by(shape(*command)) =~= Seq::<Seq<char>>::empty());
                assert(functions_declared_by(shape(*command)) =~= Seq::<Seq<char>>::empty());
            }
        }
        @*/
        declared?;
        /*@
        proof {
            assert(old(sorts_said)@.subset_of(sorts_said@));
            assert(old(functions_said)@.subset_of(functions_said@));
        }
        @*/
        return Ok(());
    }
    if *head == "assert" {
        let [_, fact] = items else {
            return Err(Why::Unsupported);
        };
        let lets = BTreeMap::new();
        let reading = Reading {
            lets: &lets,
            in_question: true,
        };
        let mut scope: Vec<(&'t str, TermId)> = Vec::new();
        /*@ proof { assert(scope_of(scope@, terms) =~= Seq::<(Seq<char>, Tm)>::empty()); a_question_reads_so(terms); } @*/
        /*@
        proof {
            assert(command_read->List_0[1] == shape(*fact));
            assert(names_in_scope(Seq::<(&'t str, TermId)>::empty()) =~= Seq::<Seq<char>>::empty());
            assert(scope_of(Seq::<(&'t str, TermId)>::empty(), old(terms)) =~= Seq::<(Seq<char>, Tm)>::empty());
        }
        @*/
        let read = reading.read(terms, fact, &mut scope, DepthLeft::of(top));
        /*@ proof { terms.a_read_extends(old(terms)); terms.ready_holds(); terms.formulas_stay(old(terms), facts@); } @*/
        let fact_read = read?;
        let sort = terms.sort_of(fact_read)?;
        let of_bool = sort == BOOL;
        if !of_bool {
            /*@
            proof {
                if in_grammar {
                    assert(says_term(command_read->List_0[1], Seq::empty(), as_a_question(), terms, terms.tm(fact_read)));
                    assert(sort_of(terms.sig(), terms.tm(fact_read)) != Some(BOOL));
                }
            }
            @*/
            return Err(Why::Term(TermError::IllSorted));
        }
        /*@ let ghost facts_before = facts@; @*/
        facts.push(fact_read);
        /*@
        proof {
            a_word_reads_as_itself(*head);
            assert(names_in_scope(Seq::<(&'t str, TermId)>::empty()) =~= Seq::<Seq<char>>::empty());
            assert forall|at: int| 0 <= at < facts@.len() implies terms.is_a_formula(#[trigger] facts@[at]) by {
                if at < facts_before.len() {
                    assert(facts@[at] == facts_before[at]);
                }
            }
            let r = shape(*command)->List_0;
            assert(r[0] == shape(items@[0]));
            assert(r[1] == shape(items@[1]));
            assert(is_assert(r));
            assert(!is_declare_sort(r) && !is_declare_const(r) && !is_declare_fun(r) && !is_declare_datatype(r));
            assert(reads_as_command(shape(*command)));
            assert(sort_said_by(shape(*command)) is None);
            assert(function_said_by(shape(*command)) is None);
            assert(fact_said_by(shape(*command)) == Some(shape(items@[1])));
            terms.a_read_declares_nothing(old(terms));
            assert(sorts_declared_by(shape(*command)) =~= Seq::<Seq<char>>::empty());
            assert(functions_declared_by(shape(*command)) =~= Seq::<Seq<char>>::empty());
            assert(datatypes_declared_by(shape(*command)) =~= Seq::<Seq<char>>::empty());
            assert(facts@.drop_last() =~= facts_before);
            assert(facts@.last() == fact_read);
            assert(sorts_said@ == old(sorts_said)@);
            assert(functions_said@ == old(functions_said)@);
            assert(old(sorts_said)@.subset_of(sorts_said@));
            assert(old(functions_said)@.subset_of(functions_said@));
        }
        @*/
        return Ok(());
    }
    Err(Why::Unsupported)
}

fn declare_datatype(top: Limit<Levels>, terms: &mut Terms, name: &str, constructors: &[Sexp<'_>]) -> Result<(), Why> /*@ named declared @*/
/*@
    requires
        old(terms).ready(),
        reading_is_ordered(),
    ensures
        final(terms).reads_well(),
        final(terms).extends(old(terms)),
        final(terms).keeps_terms_of(old(terms)),
        declared is Ok ==> {
            &&& final(terms).ready()
            &&& constructors@.len() > 0
            &&& forall|at: int| 0 <= at < constructors@.len() ==> reads_as_constructor(#[trigger] shape(constructors@[at]))
            &&& says_each_name_once_as_read(shapes(constructors@, constructors@.len() as int))
            &&& final(terms).declares_only(old(terms), Seq::empty(), Seq::empty(), seq![name@])
            &&& final(terms).signature().ctors_of(name@).len() == constructors@.len()
            &&& forall|at: int| 0 <= at < constructors@.len() ==> says_constructor(#[trigger] shape(constructors@[at]), final(terms).signature().ctors_of(name@)[at])
        },
        declared matches Err(why) ==> (
            constructors@.len() > 0
            && (forall|at: int| 0 <= at < constructors@.len() ==> reads_as_constructor(#[trigger] shape(constructors@[at])) && nesting(shape(constructors@[at])) <= top.levels())
            ==> arena_refusal(why)
                || exists|at: int, field: int| 0 <= at < constructors@.len() && 1 <= field < shape(constructors@[at])->List_0.len()
                    && #[trigger] blames_sort(shape(constructors@[at])->List_0[field]->List_0[1], final(terms))
        ),
@*/ {
    /*@ proof { old(terms).ready_holds(); } @*/
    /*@ let ghost in_grammar = constructors@.len() > 0
    && (forall|at: int| 0 <= at < constructors@.len() ==> reads_as_constructor(#[trigger] shape(constructors@[at])) && nesting(shape(constructors@[at])) <= top.levels()); @*/
    let made = terms.datatype_sort(name);
    /*@ proof { if made is Err { terms.ready_holds(); } else { terms.ready_but_holds(made->Ok_0); } } @*/
    let datatype = made?;
    /*@ let ghost opened = *terms; @*/
    /*@ proof { opened.read_nothing_more(); } @*/
    let mut declared: Vec<ConstructorDeclaration> = Vec::new();
    for constructor in /*@ one: @*/ constructors.iter()
    /*@
        invariant
            in_grammar == (constructors@.len() > 0
                && (forall|at: int| 0 <= at < constructors@.len() ==> reads_as_constructor(#[trigger] shape(constructors@[at])) && nesting(shape(constructors@[at])) <= top.levels())),
            terms.ready_but(datatype),
            terms.read_more_of(&opened),
            opened.extends(old(terms)),
            opened.keeps_terms_of(old(terms)),
            opened.ready_but(datatype),
            opened.is_datatype(datatype),
            opened.may_close(datatype),
            reading_is_ordered(),
            declared@.len() == one.index@,
            forall|place: int| 0 <= place < one.index@ ==> reads_as_constructor(#[trigger] shape(constructors@[place])),
            forall|place: int| 0 <= place < one.index@ ==> declaration_says(#[trigger] declared@[place], shape(constructors@[place])),
            forall|place: int, each: int| 0 <= place < declared@.len() && 0 <= each < declared@[place].fields@.len()
                ==> terms.holds_sort(#[trigger] declared@[place].fields@[each].sort),
            opened.is_named(datatype, name@),
            opened.declares_only(old(terms), Seq::empty(), Seq::empty(), seq![name@]),
            forall|place: int, each: int| 0 <= place < declared@.len() && 0 <= each < declared@[place].fields@.len()
                ==> says_field_sort(shape(constructors@[place]), each, terms.ty_of(#[trigger] declared@[place].fields@[each].sort)),
    @*/
    {
        /*@ let ghost place_of_this = one.index@ as int; @*/
        /*@ proof { terms.ends_the_same(&opened, old(terms)); terms.ready_but_holds(datatype); } @*/
        /*@ proof { assert(constructors@[place_of_this] == *constructor); } @*/
        let Some(items) = constructor.list() else {
            return Err(Why::Malformed);
        };
        /*@
        proof {
            a_list_reads_as_its_items(*constructor);
            if items@.len() >= 1 {
                assert(shape(*constructor)->List_0[0] == shape(items@[0]));
            }
        }
        @*/
        let Some(Sexp::Word(constructor_name)) = items.first() else {
            return Err(Why::Malformed);
        };
        /*@ proof { a_word_reads_as_itself(*constructor_name); } @*/
        refuse_datatype_name(constructor_name)?;
        let mut read_fields: Vec<FieldDeclaration> = Vec::new();
        let mut at: usize = 1;
        while at < items.len()
        /*@
            invariant
                in_grammar == (constructors@.len() > 0
                    && (forall|at: int| 0 <= at < constructors@.len() ==> reads_as_constructor(#[trigger] shape(constructors@[at])) && nesting(shape(constructors@[at])) <= top.levels())),
                0 <= place_of_this < constructors@.len(),
                constructors@[place_of_this] == *constructor,
                terms.ready_but(datatype),
                terms.read_more_of(&opened),
                opened.extends(old(terms)),
                opened.keeps_terms_of(old(terms)),
                opened.ready_but(datatype),
                opened.is_datatype(datatype),
                opened.may_close(datatype),
                reading_is_ordered(),
                1 <= at <= items@.len(),
                read_fields@.len() == at - 1,
                *constructor is List,
                items@ == constructor->List_0@,
                forall|each: int| 0 <= each < read_fields@.len() ==> terms.holds_sort(#[trigger] read_fields@[each].sort),
                forall|each: int| 0 <= each < read_fields@.len() ==> reads_as_field(#[trigger] shape(items@[each + 1])),
                forall|each: int| 0 <= each < read_fields@.len() ==> field_says(#[trigger] read_fields@[each], shape(items@[each + 1])),
                forall|place: int, each: int| 0 <= place < declared@.len() && 0 <= each < declared@[place].fields@.len()
                    ==> terms.holds_sort(#[trigger] declared@[place].fields@[each].sort),
                opened.is_named(datatype, name@),
                opened.declares_only(old(terms), Seq::empty(), Seq::empty(), seq![name@]),
                forall|place: int, each: int| 0 <= place < declared@.len() && 0 <= each < declared@[place].fields@.len()
                    ==> says_field_sort(shape(constructors@[place]), each, terms.ty_of(#[trigger] declared@[place].fields@[each].sort)),
                forall|each: int| 0 <= each < read_fields@.len() ==> #[trigger] says_field_sort_of(shape(items@[each + 1]), terms.ty_of(read_fields@[each].sort)),
            decreases items@.len() - at,
        @*/
        {
            /*@ proof { terms.ends_the_same(&opened, old(terms)); terms.ready_but_holds(datatype); } @*/
            let Some(field) = items.get(at) else {
                return Err(Why::Malformed);
            };
            /*@
            proof {
                a_list_reads_as_its_items(*constructor);
                assert(shape(*constructor)->List_0[at as int] == shape(*field));
                if *field is List {
                    a_list_reads_as_its_items(*field);
                }
            }
            @*/
            let Some([Sexp::Word(selector), sort]) = field.list() else {
                /*@
                proof {
                    if in_grammar {
                        assert(reads_as_constructor(shape(constructors@[place_of_this])));
                        assert(reads_as_field(shape(*field)));
                        if *field is List && field->List_0@.len() == 2 {
                            assert(shape(*field)->List_0[0] == shape(field->List_0@[0]));
                        }
                    }
                }
                @*/
                return Err(Why::Malformed);
            };
            /*@
            proof {
                a_word_reads_as_itself(*selector);
                assert(shape(*field)->List_0[0] == shape(field->List_0@[0]));
                assert(shape(*field)->List_0[1] == shape(field->List_0@[1]));
                a_list_is_deeper_than_each(*constructor, at as int);
                a_list_is_deeper_than_each(*field, 1);
                if in_grammar {
                    assert(reads_as_constructor(shape(constructors@[place_of_this])));
                    assert(nesting(shape(constructors@[place_of_this])) <= top.levels());
                    assert(reads_as_field(shape(*field)));
                }
            }
            @*/
            refuse_datatype_name(selector)?;
            /*@ let ghost before_field = *terms; @*/
            /*@ let ghost sort_said = *sort; @*/
            let sort_read = read_sort(terms, sort, DepthLeft::of(top));
            /*@
            proof {
                if in_grammar && sort_read is Err && !arena_refusal(sort_read->Err_0) {
                    assert(shape(*field)->List_0[1] == shape(sort_said));
                    assert(blames_sort(shape(constructors@[place_of_this])->List_0[at as int]->List_0[1], terms));
                }
                terms.read_more_on(&before_field, &opened);
                terms.ready_but_carries_on(&before_field, datatype);
                terms.ends_the_same(&opened, old(terms));
                terms.a_read_extends(&before_field);
                terms.fields_are_held_on(&before_field, read_fields@);
                terms.declared_are_held_on(&before_field, declared@);
                terms.ready_but_holds(datatype);
                before_field.ready_but_holds(datatype);
                assert forall|place: int, each: int| 0 <= place < declared@.len() && 0 <= each < declared@[place].fields@.len()
                    implies says_field_sort(shape(constructors@[place]), each, terms.ty_of(#[trigger] declared@[place].fields@[each].sort)) by {
                    terms.ty_stays(&before_field, declared@[place].fields@[each].sort);
                }
            }
            @*/
            let sort_read = sort_read?;
            /*@ let ghost fields_before = read_fields@; @*/
            let said = (*selector).to_string();
            read_fields.push(FieldDeclaration {
                selector: said,
                sort: sort_read,
            });
            /*@
            proof {
                a_list_reads_as_its_items(*field);
                a_word_reads_as_itself(*selector);
                assert forall|each: int| 0 <= each < read_fields@.len() implies field_says(#[trigger] read_fields@[each], shape(items@[each + 1])) by {
                    if each < fields_before.len() {
                        assert(read_fields@[each] == fields_before[each]);
                    }
                }
                assert forall|each: int| 0 <= each < read_fields@.len() implies #[trigger] says_field_sort_of(shape(items@[each + 1]), terms.ty_of(read_fields@[each].sort)) by {
                    if each < fields_before.len() {
                        assert(read_fields@[each] == fields_before[each]);
                        assert(before_field.holds_sort(fields_before[each].sort));
                        assert(says_field_sort_of(shape(items@[each + 1]), before_field.ty_of(fields_before[each].sort)));
                        terms.ty_stays(&before_field, fields_before[each].sort);
                    } else {
                        assert(shape(*field)->List_0[1] == shape(sort_said));
                    }
                }
            }
            @*/
            at = at.saturating_add(1);
        }
        /*@ let ghost declared_before = declared@; @*/
        /*@ let ghost fields_said = read_fields@; @*/
        /*@ let ghost read_fields_view = read_fields@; @*/
        let said = (*constructor_name).to_string();
        declared.push(ConstructorDeclaration {
            name: said,
            fields: read_fields,
        });
        /*@
        proof {
            let read = shape(*constructor);
            assert(at == items@.len());
            assert forall|place: int| 1 <= place < read->List_0.len() implies reads_as_field(#[trigger] read->List_0[place]) by {
                assert(read->List_0[place] == shape(items@[place]));
                assert(reads_as_field(shape(items@[(place - 1) + 1])));
            }
            assert(reads_as_constructor(read));
            assert forall|place: int| 0 <= place < fields_said.len() implies field_says(#[trigger] fields_said[place], read->List_0[place + 1]) by {
                assert(read->List_0[place + 1] == shape(items@[place + 1]));
            }
            assert(declaration_says(declared@[place_of_this], read));
            assert forall|place: int| 0 <= place < declared@.len() implies declaration_says(#[trigger] declared@[place], shape(constructors@[place])) by {
                if place < declared_before.len() {
                    assert(declared@[place] == declared_before[place]);
                }
            }
            assert forall|place: int, each: int| 0 <= place < declared@.len() && 0 <= each < declared@[place].fields@.len()
                implies says_field_sort(shape(constructors@[place]), each, terms.ty_of(#[trigger] declared@[place].fields@[each].sort)) by {
                if place < declared_before.len() {
                    assert(declared@[place] == declared_before[place]);
                } else {
                    assert(declared@[place].fields@ == fields_said);
                    assert(fields_said[each] == read_fields_view[each]);
                    assert(says_field_sort_of(shape(items@[each + 1]), terms.ty_of(fields_said[each].sort)));
                    assert(read->List_0[each + 1] == shape(items@[each + 1]));
                }
            }
        }
        @*/
    }
    /*@ proof { terms.a_read_adds_only_terms(&opened); terms.a_read_extends(&opened); terms.may_close_carries_on(&opened, datatype); terms.is_datatype_carries_on(&opened, datatype); terms.complete_for(&opened, datatype); } @*/
    /*@ let ghost before_declaring = *terms; @*/
    let done = terms.declare_datatype(datatype, declared.as_slice());
    /*@
    proof {
        terms.extends_on(&before_declaring, &opened);
        terms.extends_on(&opened, old(terms));
        terms.keeps_on(&before_declaring, &opened);
        terms.keeps_on(&opened, old(terms));
        if done is Ok {
            what_is_said_once_reads_once(declared@, constructors@);
            terms.ready_holds();
            opened.ready_but_holds(datatype);
            before_declaring.ready_but_holds(datatype);
            terms.extends_on(&before_declaring, &opened);
            terms.is_named_carries_on(&opened, datatype, name@);
            terms.is_datatype_carries_on(&opened, datatype);
            terms.signature_says_datatype(datatype, name@, declared@);
            a_datatype_closes_what_opened_it(terms, &before_declaring, &opened, old(terms), name@);
            assert forall|at: int| 0 <= at < constructors@.len() implies says_constructor(#[trigger] shape(constructors@[at]), terms.signature().ctors_of(name@)[at]) by {
                let entry = terms.signature().ctors_of(name@)[at];
                assert(terms.says_constructor_as_declared(entry, declared@[at]));
                terms.a_constructor_as_declared(entry, declared@[at]);
                assert(declaration_says(declared@[at], shape(constructors@[at])));
                assert forall|each: int| 0 <= each < entry.1.len() implies says_ty(shape(constructors@[at])->List_0[each + 1]->List_0[1], #[trigger] entry.1[each]) by {
                    assert(entry.1[each] == terms.ty_of(declared@[at].fields@[each].sort));
                    assert(before_declaring.holds_sort(declared@[at].fields@[each].sort));
                    terms.ty_stays(&before_declaring, declared@[at].fields@[each].sort);
                    assert(says_field_sort(shape(constructors@[at]), each, before_declaring.ty_of(declared@[at].fields@[each].sort)));
                }
            }
        }
    }
    @*/
    done?;
    Ok(())
}

/// Reads a sort. A sort this language does not have is refused here, so no term can have it.
pub fn read_sort(terms: &mut Terms, sexp: &Sexp<'_>, depth: DepthLeft) -> Result<SortId, Why> /*@ named sort @*/
/*@
    requires
        old(terms).well(),
        old(terms).reads_well(),
        reading_is_ordered(),
    ensures
        final(terms).well(),
        final(terms).reads_well(),
        final(terms).read_more_of(old(terms)),
        sort matches Ok(sort) ==> {
            &&& final(terms).holds_sort(sort)
            &&& reads_as_sort(shape(*sexp))
            &&& says_ty(shape(*sexp), final(terms).ty_of(sort))
        },
        sort matches Err(why) ==> (reads_as_sort(shape(*sexp)) && nesting(shape(*sexp)) <= depth.levels()
            ==> arena_refusal(why) || blames_sort(shape(*sexp), final(terms))),
    decreases depth.levels(),
@*/ {
    /*@ proof { old(terms).read_nothing_more(); old(terms).bool_and_int_are_held(); } @*/
    match sexp {
        Sexp::Word(name) => {
            /*@ proof { a_word_reads_as_itself(*name); } @*/
            if *name == "Bool" {
                return Ok(BOOL);
            }
            if *name == "Int" {
                return Ok(INT);
            }
            match terms.named_sort(name) {
                Ok(sort) => {
                    /*@ proof { terms.ty_of_what_is_named(sort, (*name)@); } @*/
                    Ok(sort)
                }
                Err(_) => Err(Why::Unsupported),
            }
        }
        Sexp::List(items) => {
            let below = depth.deeper()?;
            match items.as_slice() {
                [Sexp::Word(head), index, element] if *head == "Array" => {
                    /*@ let ghost index_read = *index; @*/
                    /*@ let ghost element_read = *element; @*/
                    /*@
                    proof {
                        a_list_reads_as_its_items(*sexp);
                        a_list_is_deeper_than_each(*sexp, 1);
                        a_list_is_deeper_than_each(*sexp, 2);
                    }
                    @*/
                    let index = read_sort(terms, index, below.child());
                    /*@
                    proof {
                        let reads = shape(*sexp)->List_0;
                        assert(reads[1] == shape(index_read));
                        assert(reads[2] == shape(element_read));
                        assert(reads.len() == 3);
                    }
                    @*/
                    let index = index?;
                    /*@ let ghost after_index = *terms; @*/
                    let element = read_sort(terms, element, below.child());
                    /*@ proof { terms.read_more_on(&after_index, old(terms)); } @*/
                    let element = element?;
                    /*@ let ghost after_element = *terms; @*/
                    /*@ proof { terms.a_read_extends(&after_index); terms.ty_stays(&after_index, index); } @*/
                    let made = terms.array_sort(index, element);
                    /*@
                    proof {
                        terms.read_more_on(&after_element, old(terms));
                        a_list_reads_as_its_items(*sexp);
                        a_word_reads_as_itself(*head);
                        if made is Ok {
                            let reads = shape(*sexp)->List_0;
                            assert(reads[0] == shape(items@[0]));
                            assert(reads[1] == shape(index_read));
                            assert(reads[2] == shape(element_read));
                            assert(says_ty(shape(*sexp), terms.ty_of(made->Ok_0)));
                        }
                    }
                    @*/
                    Ok(made?)
                }
                _ => {
                    /*@
                    proof {
                        a_list_reads_as_its_items(*sexp);
                        if items@.len() == 3 && items@[0] is Word {
                            a_word_reads_as_itself(items@[0]->Word_0);
                            assert(shape(*sexp)->List_0[0] == shape(items@[0]));
                        }
                    }
                    @*/
                    Err(Why::Unsupported)
                }
            }
        }
        Sexp::Quoted(_) => Err(Why::Malformed),
    }
}

/*@
/// Each of a call's terms from a place on is a term.
proof fn terms_from_says(items: Seq<Read>, from: int, bound: Seq<Seq<char>>, at: int)
    requires
        terms_from(items, from, bound),
        0 <= from <= at < items.len(),
    ensures
        reads_as_term(items[at], bound),
    decreases items.len() - from,
{
    if from < at {
        terms_from_says(items, from + 1, bound, at);
    }
}

/// A call's terms past its word are terms, nesting no deeper than this.
spec fn parts_fit(items: Seq<Sexp>, names: Seq<Seq<char>>, left: nat) -> bool {
    forall|place: int| 1 <= place < items.len() ==> reads_as_term(#[trigger] shape(items[place]), names) && nesting(shape(items[place])) <= left
}

/// That says this one is.
proof fn a_part_fits(items: Seq<Sexp>, names: Seq<Seq<char>>, left: nat, place: int)
    requires
        parts_fit(items, names, left),
        1 <= place < items.len(),
    ensures
        reads_as_term(shape(items[place]), names),
        nesting(shape(items[place])) <= left,
{
}

/// A part to blame is one of a call's.
proof fn a_part_is_to_blame(items: Seq<Read>, from: int, scope: Seq<(Seq<char>, Tm)>, reads: Reads, terms: &Terms, at: int)
    requires
        0 <= from <= at < items.len(),
        blames_term(items[at], scope, reads, terms),
    ensures
        blames_part(items, from, scope, reads, terms),
    decreases items.len() - from,
{
    if from < at {
        a_part_is_to_blame(items, from + 1, scope, reads, terms, at);
    }
}

/// A quantifier's body being to blame blames the quantifier.
proof fn a_body_is_to_blame(reads: Seq<Read>, above: Seq<(Seq<char>, Tm)>, how: Reads, ids: Seq<TermId>, bound: &Terms, terms: &Terms)
    requires
        reads.len() == 3,
        says(reads[0], "forall"@) || says(reads[0], "exists"@),
        reads[1] is List,
        ids.len() == reads[1]->List_0.len(),
        forall|place: int| 0 <= place < ids.len() ==> bound.holds(#[trigger] ids[place]),
        forall|place: int| 0 <= place < ids.len() ==> #[trigger] binds_it(reads[1]->List_0[place], bound.tm(ids[place])->Var_0, bound),
        terms.extends(bound),
        bound.reads_well(),
        blames_term(reads[2], above + bound_by(reads[1]->List_0, vars_of(bound.tms(ids))), how, terms),
    ensures
        blames_term(Read::List(reads), above, how, terms),
{
    let bindings = reads[1]->List_0;
    let vars = vars_of(bound.tms(ids));
    assert forall|at: int| 0 <= at < bindings.len() implies binds_it(#[trigger] bindings[at], vars[at], terms) by {
        assert(bound.tms(ids)[at] == bound.tm(ids[at]));
        assert(binds_it(bindings[at], bound.tm(ids[at])->Var_0, bound));
        binds_it_stays(bindings[at], vars[at], bound, terms);
    }
    assert(binds_these(bindings, vars, terms));
    assert(blames_under(bindings, reads[2], above, how, terms));
}

/// A quantifier with no sort on what its text says blames the quantifier.
proof fn a_quantifier_is_to_blame(
    reads: Seq<Read>,
    above: Seq<(Seq<char>, Tm)>,
    how: Reads,
    ids: Seq<TermId>,
    bound: &Terms,
    read_it: &Terms,
    terms: &Terms,
    body: TermId,
    quantifier: Quantifier,
)
    requires
        reads.len() == 3,
        says(reads[0], "forall"@) || says(reads[0], "exists"@),
        quantifier == (if says(reads[0], "forall"@) { Quantifier::Forall } else { Quantifier::Exists }),
        reads[1] is List,
        ids.len() == reads[1]->List_0.len(),
        forall|place: int| 0 <= place < ids.len() ==> bound.holds(#[trigger] ids[place]),
        forall|place: int| 0 <= place < ids.len() ==> #[trigger] binds_it(reads[1]->List_0[place], bound.tm(ids[place])->Var_0, bound),
        read_it.keeps_terms_of(bound),
        read_it.extends(bound),
        terms.extends(read_it),
        bound.reads_well(),
        read_it.reads_well(),
        says_term(reads[2], above + bound_by(reads[1]->List_0, vars_of(bound.tms(ids))), how, read_it, read_it.tm(body)),
        sort_of(terms.sig(), Tm::Quant(quantifier, vars_of(read_it.tms(ids)), Box::new(read_it.tm(body)))) is None,
    ensures
        blames_term(Read::List(reads), above, how, terms),
{
    let bindings = reads[1]->List_0;
    let vars = vars_of(bound.tms(ids));
    terms.extends_on(read_it, bound);
    assert forall|place: int| 0 <= place < vars.len() implies #[trigger] vars_of(read_it.tms(ids))[place] == vars[place] by {
        assert(bound.holds(ids[place]));
        assert(read_it.tms(ids)[place] == read_it.tm(ids[place]));
        assert(bound.tms(ids)[place] == bound.tm(ids[place]));
    }
    assert(vars_of(read_it.tms(ids)) =~= vars);
    assert forall|at: int| 0 <= at < bindings.len() implies binds_it(#[trigger] bindings[at], vars[at], terms) by {
        assert(bound.tms(ids)[at] == bound.tm(ids[at]));
        assert(binds_it(bindings[at], bound.tm(ids[at])->Var_0, bound));
        binds_it_stays(bindings[at], vars[at], bound, terms);
    }
    says_term_stays(reads[2], above + bound_by(bindings, vars), how, read_it, terms, read_it.tm(body));
    assert(binds_these(bindings, vars, terms));
    assert(says_term(reads[2], above + bound_by(bindings, vars), how, terms, read_it.tm(body)));
}

/// What each of a call's terms says is what they all say.
proof fn terms_say_from_each(items: Seq<Read>, from: int, scope: Seq<(Seq<char>, Tm)>, reads: Reads, terms: &Terms, trees: Seq<Tm>)
    requires
        1 <= from,
        trees.len() == items.len() - 1,
        forall|place: int| from <= place < items.len() ==> #[trigger] says_term(items[place], scope, reads, terms, trees[place - 1]),
    ensures
        terms_say(items, from, scope, reads, terms, trees),
    decreases items.len() - from,
{
    if from < items.len() {
        terms_say_from_each(items, from + 1, scope, reads, terms, trees);
        assert(says_term(items[from], scope, reads, terms, trees[from - 1]));
    }
}
@*/

/// How terms are read, for a question or for a proof.
struct Reading<'a> {
    /// The names a proof's `let` commands gave. A question has none.
    lets: &'a BTreeMap<String, TermId>,
    /// A question can write no free variable, no solver's skolem and no shared name.
    in_question: bool,
}

impl Reading<'_> {
    /// Reads one term. `scope` holds the variables the quantifiers above it bind.
    fn read<'t>(
        &self,
        terms: &mut Terms,
        sexp: &Sexp<'t>,
        scope: &mut Vec<(&'t str, TermId)>,
        depth: DepthLeft,
    ) -> Result<TermId, Why> /*@ named read @*/
    /*@
        requires
            old(terms).ready(),
            reading_is_ordered(),
            holds_scope(old(scope)@, old(terms)),
            lets_are_held(self.lets@, old(terms)),
        ensures
            final(terms).ready(),
            final(terms).read_more_of(old(terms)),
            read is Ok ==> final(scope)@ == old(scope)@,
            read is Ok && self.in_question ==> reads_as_term(shape(*sexp), names_in_scope(old(scope)@)),
            read matches Ok(id) ==> {
                &&& final(terms).holds(id)
                &&& says_term(shape(*sexp), scope_of(old(scope)@, old(terms)), reads_with(self.in_question, self.lets@, old(terms)), final(terms), final(terms).tm(id))
            },
            read matches Err(why) ==> (
                self.in_question && reads_as_term(shape(*sexp), names_in_scope(old(scope)@)) && nesting(shape(*sexp)) <= depth.levels()
                ==> arena_refusal(why) || blames_term(shape(*sexp), scope_of(old(scope)@, old(terms)), reads_with(self.in_question, self.lets@, old(terms)), final(terms))
            ),
        decreases depth.levels(), 1int,
    @*/ {
        /*@ proof { old(terms).read_nothing_more(); old(terms).ready_holds(); forms_are_different_words(); } @*/
        /*@ let ghost how = reads_with(self.in_question, self.lets@, old(terms)); @*/
        /*@ let ghost in_grammar = self.in_question && reads_as_term(shape(*sexp), names_in_scope(old(scope)@)) && nesting(shape(*sexp)) <= depth.levels(); @*/
        match sexp {
            Sexp::Word(word) => {
                /*@ proof { assert(reads_as_term(shape(*sexp), names_in_scope(old(scope)@))); } @*/
                self.read_word(terms, word, scope.as_slice())
            }
            Sexp::Quoted(_) => Err(Why::Unsupported),
            Sexp::List(items) => {
                let below = depth.deeper()?;
                match items.as_slice() {
                    [Sexp::Word(word), Sexp::List(binder), body] if *word == "forall" || *word == "exists" => {
                        self.read_bound(terms, /*@ Ghost(*sexp), @*/ word, binder, body, scope, below)
                    }
                    [Sexp::Word(word), Sexp::Word(name), sort] if *word == "var" && !self.in_question => {
                        let sort = read_sort(terms, sort, below.child());
                        /*@ proof { terms.ready_carries_on(old(terms)); } @*/
                        let sort = sort?;
                        /*@ let ghost sorted = *terms; @*/
                        /*@ proof { terms.ready_holds(); terms.every_sort_is_declared(sort); } @*/
                        let made = terms.var(name, sort);
                        /*@
                        proof {
                            terms.ready_carries_on(&sorted);
                            terms.read_more_on(&sorted, old(terms));
                            terms.a_read_extends(&sorted);
                            terms.ty_stays(&sorted, sort);
                            a_list_reads_as_its_items(*sexp);
                            a_word_reads_as_itself(*word);
                            a_word_reads_as_itself(*name);
                            let reads = shape(*sexp)->List_0;
                            assert(reads[0] == shape(items@[0]));
                            assert(reads[1] == shape(items@[1]));
                            assert(reads[2] == shape(items@[2]));
                            assert(is_a_var_form(reads, how));
                        }
                        @*/
                        Ok(made)
                    }
                    [Sexp::Word(word), of] if *word == "purify" && !self.in_question => {
                        /*@ let ghost of_read = *of; @*/
                        let of = self.read(terms, of, scope, below.child())?;
                        /*@ let ghost read_it = *terms; @*/
                        /*@ proof { terms.ready_holds(); } @*/
                        let made = terms.purified(of);
                        /*@
                        proof {
                            terms.kept_stays_ready(&read_it);
                            terms.read_more_on(&read_it, old(terms));
                            if made is Ok {
                                terms.a_read_extends(&read_it);
                                read_it.ready_holds();
                                a_list_reads_as_its_items(*sexp);
                                a_word_reads_as_itself(*word);
                                let reads = shape(*sexp)->List_0;
                                assert(reads[0] == shape(items@[0]));
                                assert(reads[1] == shape(of_read));
                                assert(is_a_purify_form(reads, how));
                                says_term_stays(reads[1], scope_of(old(scope)@, old(terms)), how, &read_it, terms, read_it.tm(of));
                                assert(terms.tm(made->Ok_0)->App_1[0] == read_it.tm(of));
                                assert(says_term(shape(*sexp), scope_of(old(scope)@, old(terms)), how, terms, terms.tm(made->Ok_0)));
                            }
                        }
                        @*/
                        Ok(made?)
                    }
                    [Sexp::Word(word), of, Sexp::Word(index)] if *word == "witness" && !self.in_question => {
                        /*@ let ghost of_read = *of; @*/
                        /*@ let ghost index_said = *index; @*/
                        let of = self.read(terms, of, scope, below.child())?;
                        let index = index_of_this_word(index).ok_or(Why::Malformed)?;
                        /*@ let ghost read_it = *terms; @*/
                        /*@ proof { terms.ready_holds(); } @*/
                        let made = terms.witness(of, index);
                        /*@
                        proof {
                            terms.kept_stays_ready(&read_it);
                            terms.read_more_on(&read_it, old(terms));
                            if made is Ok {
                                terms.a_read_extends(&read_it);
                                read_it.ready_holds();
                                a_list_reads_as_its_items(*sexp);
                                a_word_reads_as_itself(*word);
                                let reads = shape(*sexp)->List_0;
                                assert(reads[0] == shape(items@[0]));
                                assert(reads[1] == shape(of_read));
                                assert(reads[2] == shape(items@[2]));
                                assert(is_a_witness_form(reads, how));
                                says_term_stays(reads[1], scope_of(old(scope)@, old(terms)), how, &read_it, terms, read_it.tm(of));
                                assert(says_term(shape(*sexp), scope_of(old(scope)@, old(terms)), how, terms, terms.tm(made->Ok_0)));
                            }
                        }
                        @*/
                        Ok(made?)
                    }
                    // No solver reads this way of writing a tester, so only a proof may use it.
                    [Sexp::Word(word), Sexp::Word(constructor), of] if *word == "is" && !self.in_question => {
                        /*@ let ghost of_read = *of; @*/
                        let of = self.read(terms, of, scope, below.child())?;
                        /*@ let ghost read_it = *terms; @*/
                        let made = self.read_tester(terms, constructor, of);
                        /*@
                        proof {
                            terms.read_more_on(&read_it, old(terms));
                            if made is Ok {
                                terms.a_read_extends(&read_it);
                                read_it.ready_holds();
                                a_list_reads_as_its_items(*sexp);
                                a_word_reads_as_itself(*word);
                                a_word_reads_as_itself(*constructor);
                                let reads = shape(*sexp)->List_0;
                                assert(reads[0] == shape(items@[0]));
                                assert(reads[1] == shape(items@[1]));
                                assert(reads[2] == shape(of_read));
                                assert(is_a_proofs_tester(reads, how));
                                says_term_stays(reads[2], scope_of(old(scope)@, old(terms)), how, &read_it, terms, read_it.tm(of));
                                assert(terms.tm(made->Ok_0)->App_1[0] == read_it.tm(of));
                                assert(says_term(shape(*sexp), scope_of(old(scope)@, old(terms)), how, terms, terms.tm(made->Ok_0)));
                            }
                        }
                        @*/
                        made
                    }
                    [Sexp::List(head), of] => {
                        self.read_tested(terms, /*@ Ghost(*sexp), @*/ head, of, scope, below)
                    }
                    _ => {
                        /*@
                        proof {
                            if items@.len() == 3 && items@[0] is Word {
                                a_word_reads_as_itself(items@[0]->Word_0);
                            }
                        }
                        @*/
                        self.read_applied(terms, /*@ Ghost(*sexp), @*/ items, scope, below)
                    }
                }
            }
        }
    }

    /// `(forall (bindings) body)` or `(exists (bindings) body)`.
    fn read_bound<'t>(
        &self,
        terms: &mut Terms,
        /*@ Ghost(sexp): Ghost<Sexp<'t>>, @*/
        word: &str,
        binder: &Vec<Sexp<'t>>,
        body: &Sexp<'t>,
        scope: &mut Vec<(&'t str, TermId)>,
        below: Below,
    ) -> Result<TermId, Why> /*@ named read @*/
    /*@
        requires
            old(terms).ready(),
            reading_is_ordered(),
            holds_scope(old(scope)@, old(terms)),
            lets_are_held(self.lets@, old(terms)),
            sexp is List,
            sexp->List_0@.len() == 3,
            sexp->List_0@[0] is Word,
            sexp->List_0@[0]->Word_0 == word,
            sexp->List_0@[1] == Sexp::List(*binder),
            sexp->List_0@[2] == *body,
            word@ == "forall"@ || word@ == "exists"@,
        ensures
            final(terms).ready(),
            final(terms).read_more_of(old(terms)),
            read is Ok ==> final(scope)@ == old(scope)@,
            read is Ok && self.in_question ==> reads_as_term(shape(sexp), names_in_scope(old(scope)@)),
            read matches Ok(id) ==> {
                &&& final(terms).holds(id)
                &&& says_term(shape(sexp), scope_of(old(scope)@, old(terms)), reads_with(self.in_question, self.lets@, old(terms)), final(terms), final(terms).tm(id))
            },
            read matches Err(why) ==> (
                self.in_question && reads_as_term(shape(sexp), names_in_scope(old(scope)@)) && nesting(shape(sexp)) <= below.levels() + 1
                ==> arena_refusal(why) || blames_term(shape(sexp), scope_of(old(scope)@, old(terms)), reads_with(self.in_question, self.lets@, old(terms)), final(terms))
            ),
        decreases below.levels(), 2int,
    @*/ {
        /*@ proof { old(terms).read_nothing_more(); old(terms).ready_holds(); forms_are_different_words(); } @*/
        /*@ let ghost how = reads_with(self.in_question, self.lets@, old(terms)); @*/
        /*@ let ghost in_grammar = self.in_question && reads_as_term(shape(sexp), names_in_scope(old(scope)@)) && nesting(shape(sexp)) <= below.levels() + 1; @*/
        /*@ let ghost items = sexp->List_0; @*/
        let quantifier = if word == "forall" {
            Quantifier::Forall
        } else {
            Quantifier::Exists
        };
        let outer = scope.len();
        let mut vars: Vec<TermId> = Vec::new();
        /*@ let ghost scope_before = scope@; @*/
        /*@ let ghost all_reads = shape(sexp)->List_0; @*/
        /*@ let ghost binder_reads = shapes(binder@, binder@.len() as int); @*/
        /*@ let ghost nest_left = below.levels(); @*/
        /*@
        proof {
            a_list_reads_as_its_items(sexp);
            a_list_reads_as_its_items(items@[1]);
            a_word_reads_as_itself(word);
            shapes_hold_each(binder@, binder@.len() as int);
            assert(all_reads[0] == shape(items@[0]));
            assert(all_reads[1] == shape(items@[1]));
            assert(all_reads[2] == shape(items@[2]));
            assert(all_reads[1]->List_0 == binder_reads);
            if in_grammar {
                a_list_is_deeper_than_each(sexp, 1);
                assert forall|place: int| 0 <= place < binder@.len()
                    implies reads_as_binding(#[trigger] binder_reads[place]) && nesting(binder_reads[place]) <= nest_left by {
                    assert(binder_reads[place] == shape(binder@[place]));
                    a_list_is_deeper_than_each(items@[1], place);
                }
            }
        }
        @*/
        for binding in /*@ one: @*/ binder.iter()
        /*@
            invariant
                in_grammar == (self.in_question && reads_as_term(shape(sexp), names_in_scope(old(scope)@)) && nesting(shape(sexp)) <= below.levels() + 1),
                all_reads == shape(sexp)->List_0,
                shape(sexp) == Read::List(all_reads),
                all_reads.len() == 3,
                says(all_reads[0], "forall"@) || says(all_reads[0], "exists"@),
                all_reads[1] is List,
                all_reads[1]->List_0 == binder_reads,
                binder_reads == shapes(binder@, binder@.len() as int),
                binder_reads.len() == binder@.len(),
                forall|place: int| 0 <= place < binder@.len() ==> #[trigger] binder_reads[place] == shape(binder@[place]),
                nest_left == below.levels(),
                in_grammar ==> forall|place: int| 0 <= place < binder@.len()
                    ==> reads_as_binding(#[trigger] binder_reads[place]) && nesting(binder_reads[place]) <= nest_left,
                terms.ready(),
                terms.read_more_of(old(terms)),
                reading_is_ordered(),
                scope@.len() == scope_before.len() + one.index@,
                scope@.subrange(0, scope_before.len() as int) == scope_before,
                forall|place: int| 0 <= place < one.index@ ==> binding_says(scope@[scope_before.len() + place], #[trigger] shape(binder@[place])),
                self.in_question ==> forall|place: int| 0 <= place < one.index@ ==> reads_as_binding(#[trigger] shape(binder@[place])),
                holds_scope(scope_before, old(terms)),
                lets_are_held(self.lets@, old(terms)),
                how == reads_with(self.in_question, self.lets@, old(terms)),
                holds_scope(scope@, terms),
                vars@.len() == one.index@,
                forall|place: int| 0 <= place < one.index@ ==> #[trigger] scope@[scope_before.len() + place].1 == vars@[place],
                forall|place: int| 0 <= place < one.index@ ==> terms.holds(#[trigger] vars@[place]) && terms.tm(vars@[place]) is Var,
                forall|place: int| 0 <= place < one.index@ ==> binds_it(#[trigger] shape(binder@[place]), terms.tm(vars@[place])->Var_0, terms),
        @*/
        {
            /*@ let ghost place_of_this = one.index@ as int; @*/
            /*@ let ghost scope_so_far = scope@; @*/
            /*@
            proof {
                assert(binder_reads[place_of_this] == shape(*binding));
                if *binding is List {
                    a_list_reads_as_its_items(*binding);
                }
            }
            @*/
            let Some([Sexp::Word(name), sort]) = binding.list() else {
                /*@
                proof {
                    if in_grammar && *binding is List && binding->List_0@.len() == 2 {
                        assert(shape(*binding)->List_0[0] == shape(binding->List_0@[0]));
                    }
                }
                @*/
                return Err(Why::Malformed);
            };
            /*@
            proof {
                a_word_reads_as_itself(*name);
                a_list_reads_as_its_items(*binding);
                a_list_is_deeper_than_each(*binding, 1);
                assert(shape(*binding)->List_0[0] == shape(binding->List_0@[0]));
                assert(shape(*binding)->List_0[1] == shape(binding->List_0@[1]));
            }
            @*/
            // A solver reads `true` under a binder of that name as the variable, and
            // the reader here as the constant. A question must mean one thing to both.
            if self.in_question {
                refuse_reserved(name)?;
            }
            /*@ let ghost before = *terms; @*/
            /*@ let ghost vars_before = vars@; @*/
            /*@ let ghost sort_read = *sort; @*/
            /*@ proof { terms.ready_holds(); } @*/
            let sort = read_sort(terms, sort, below.child());
            /*@
            proof {
                terms.ready_carries_on(&before);
                terms.read_more_on(&before, old(terms));
                if in_grammar && sort is Err && !arena_refusal(sort->Err_0) {
                    assert(shape(*binding)->List_0[1] == shape(sort_read));
                    assert(blames_sort(binder_reads[place_of_this]->List_0[1], terms));
                }
            }
            @*/
            let sort = sort?;
            /*@ let ghost sorted = *terms; @*/
            /*@ proof { terms.ready_holds(); terms.every_sort_is_declared(sort); } @*/
            let var = terms.var(name, sort);
            /*@ proof { terms.ready_carries_on(&sorted); terms.read_more_on(&sorted, old(terms)); terms.a_read_extends(&sorted); terms.read_more_on(&sorted, &before); terms.a_read_extends(&before); terms.ty_stays(&sorted, sort); } @*/
            vars.push(var);
            scope.push((*name, var));
            /*@
            proof {
                a_list_reads_as_its_items(*binding);
                a_word_reads_as_itself(*name);
                assert(scope@.subrange(0, scope_before.len() as int) =~= scope_before);
                assert forall|place: int| 0 <= place < place_of_this + 1 implies binding_says(scope@[scope_before.len() + place], #[trigger] shape(binder@[place])) by {
                    if place < place_of_this {
                        assert(scope@[scope_before.len() + place] == scope_so_far[scope_before.len() + place]);
                    }
                }
                assert forall|place: int| 0 <= place < scope@.len() implies terms.holds(#[trigger] scope@[place].1) by {
                    if place < scope_so_far.len() {
                        assert(scope@[place] == scope_so_far[place]);
                        assert(before.holds(scope_so_far[place].1));
                    }
                }
                assert forall|place: int| 0 <= place < place_of_this + 1 implies #[trigger] scope@[scope_before.len() + place].1 == vars@[place] by {
                    if place < place_of_this {
                        assert(scope@[scope_before.len() + place] == scope_so_far[scope_before.len() + place]);
                        assert(vars@[place] == vars_before[place]);
                    }
                }
                assert forall|place: int| 0 <= place < place_of_this + 1 implies terms.holds(#[trigger] vars@[place]) && terms.tm(vars@[place]) is Var by {
                    if place < place_of_this {
                        assert(vars@[place] == vars_before[place]);
                        assert(before.holds(vars_before[place]));
                    }
                }
                assert forall|place: int| 0 <= place < place_of_this + 1 implies binds_it(#[trigger] shape(binder@[place]), terms.tm(vars@[place])->Var_0, terms) by {
                    if place < place_of_this {
                        assert(vars@[place] == vars_before[place]);
                        assert(before.holds(vars_before[place]));
                        assert(binds_it(shape(binder@[place]), before.tm(vars_before[place])->Var_0, &before));
                        binds_it_stays(shape(binder@[place]), before.tm(vars_before[place])->Var_0, &before, terms);
                    } else {
                        assert(shape(*binding)->List_0[1] == shape(sort_read));
                        assert(shape(*binding)->List_0[0] == shape(binding->List_0@[0]));
                    }
                }
            }
            @*/
        }
        /*@ proof { names_of_binders(scope@, scope_before, binder@); } @*/
        /*@ let ghost before_body = *terms; @*/
        /*@ let ghost scope_of_body = scope@; @*/
        /*@ let ghost var_ids = vars@; @*/
        /*@
        proof {
            terms.a_read_extends(old(terms));
            scope_of_binders(scope@, scope_before, binder@, var_ids, terms, old(terms));
            reads_stay(self.in_question, self.lets@, old(terms), terms);
        }
        @*/
        /*@ let ghost body_read = *body; @*/
        /*@
        proof {
            if in_grammar {
                a_list_is_deeper_than_each(sexp, 2);
                assert(all_reads[2] == shape(body_read));
                assert(reads_as_term(all_reads[2], names_in_scope(old(scope)@) + binders_of(binder_reads)));
            }
        }
        @*/
        let body = self.read(terms, body, scope, below.child());
        /*@ proof { terms.read_more_on(&before_body, old(terms)); terms.a_read_extends(&before_body); } @*/
        /*@
        proof {
            if in_grammar && body is Err && !arena_refusal(body->Err_0) {
                assert(all_reads[2] == shape(body_read));
                assert(blames_term(all_reads[2], scope_of(scope_before, old(terms)) + bound_by(binder_reads, vars_of(before_body.tms(var_ids))), how, terms));
                assert forall|place: int| 0 <= place < var_ids.len() implies before_body.holds(#[trigger] var_ids[place]) by {}
                before_body.ready_holds();
                a_body_is_to_blame(all_reads, scope_of(scope_before, old(terms)), how, var_ids, &before_body, terms);
            }
        }
        @*/
        scope.truncate(outer);
        /*@
        proof {
            if body is Ok {
                assert(scope@ =~= scope_before);
                a_list_reads_as_its_items(sexp);
                a_word_reads_as_itself(word);
                a_list_reads_as_its_items(items@[1]);
                if self.in_question {
                    let reads = shape(sexp)->List_0;
                    assert(reads[1] == shape(items@[1]));
                    assert(reads[2] == shape(items@[2]));
                    assert(reads_as_term(reads[2], names_in_scope(scope_of_body)));
                    assert forall|at: int| 0 <= at < reads[1]->List_0.len() implies reads_as_binding(#[trigger] reads[1]->List_0[at]) by {
                        assert(reads[1]->List_0[at] == shape(binder@[at]));
                    }
                    assert(reads[1]->List_0 == shapes(binder@, binder@.len() as int));
                    assert(reads_as_term(shape(sexp), names_in_scope(old(scope)@)));
                }
            }
        }
        @*/
        let body = body?;
        /*@ let ghost before_quantifier = *terms; @*/
        /*@ proof { terms.ready_holds(); } @*/
        let made = terms.quantified(quantifier, vars, body);
        /*@ proof { terms.kept_stays_ready(&before_quantifier); terms.read_more_on(&before_quantifier, old(terms)); } @*/
        /*@
        proof {
            if made is Ok {
                terms.a_read_extends(&before_quantifier);
                before_quantifier.a_read_extends(&before_body);
                before_body.ready_holds();
                before_quantifier.ready_holds();
                a_list_reads_as_its_items(sexp);
                a_word_reads_as_itself(word);
                a_list_reads_as_its_items(items@[1]);
                let reads = shape(sexp)->List_0;
                assert(reads[0] == shape(items@[0]));
                assert(reads[1] == shape(items@[1]));
                assert(reads[2] == shape(items@[2]));
                assert forall|place: int| 0 <= place < var_ids.len()
                    implies #[trigger] binds_it(reads[1]->List_0[place], before_body.tm(var_ids[place])->Var_0, &before_body) by {
                    assert(reads[1]->List_0[place] == shape(binder@[place]));
                }
                a_quantifier_says(reads, scope_of(scope_before, old(terms)), how, var_ids, &before_body, &before_quantifier, terms, body, terms.tm(made->Ok_0));
                assert(shape(sexp) == Read::List(reads));
            }
            if made is Err && in_grammar && !arena_refusal(Why::Term(made->Err_0)) {
                before_quantifier.a_read_extends(&before_body);
                before_body.ready_holds();
                before_quantifier.ready_holds();
                assert(*terms == before_quantifier);
                terms.extends_itself();
                assert forall|place: int| 0 <= place < var_ids.len() implies before_body.holds(#[trigger] var_ids[place]) by {}
                assert(all_reads[2] == shape(body_read));
                a_quantifier_is_to_blame(all_reads, scope_of(scope_before, old(terms)), how, var_ids, &before_body, &before_quantifier, terms, body, quantifier);
            }
        }
        @*/
        Ok(made?)
    }

    /// `((_ is constructor) of)`, or what isn't that.
    fn read_tested<'t>(
        &self,
        terms: &mut Terms,
        /*@ Ghost(sexp): Ghost<Sexp<'t>>, @*/
        head: &Vec<Sexp<'t>>,
        of: &Sexp<'t>,
        scope: &mut Vec<(&'t str, TermId)>,
        below: Below,
    ) -> Result<TermId, Why> /*@ named read @*/
    /*@
        requires
            old(terms).ready(),
            reading_is_ordered(),
            holds_scope(old(scope)@, old(terms)),
            lets_are_held(self.lets@, old(terms)),
            sexp is List,
            sexp->List_0@.len() == 2,
            sexp->List_0@[0] == Sexp::List(*head),
            sexp->List_0@[1] == *of,
        ensures
            final(terms).ready(),
            final(terms).read_more_of(old(terms)),
            read is Ok ==> final(scope)@ == old(scope)@,
            read is Ok && self.in_question ==> reads_as_term(shape(sexp), names_in_scope(old(scope)@)),
            read matches Ok(id) ==> {
                &&& final(terms).holds(id)
                &&& says_term(shape(sexp), scope_of(old(scope)@, old(terms)), reads_with(self.in_question, self.lets@, old(terms)), final(terms), final(terms).tm(id))
            },
            read matches Err(why) ==> (
                self.in_question && reads_as_term(shape(sexp), names_in_scope(old(scope)@)) && nesting(shape(sexp)) <= below.levels() + 1
                ==> arena_refusal(why) || blames_term(shape(sexp), scope_of(old(scope)@, old(terms)), reads_with(self.in_question, self.lets@, old(terms)), final(terms))
            ),
        decreases below.levels(), 2int,
    @*/ {
        /*@ proof { old(terms).read_nothing_more(); old(terms).ready_holds(); forms_are_different_words(); } @*/
        /*@ let ghost how = reads_with(self.in_question, self.lets@, old(terms)); @*/
        /*@ let ghost in_grammar = self.in_question && reads_as_term(shape(sexp), names_in_scope(old(scope)@)) && nesting(shape(sexp)) <= below.levels() + 1; @*/
        /*@ let ghost items = sexp->List_0; @*/
        match head.as_slice() {
            [Sexp::Word(under), Sexp::Word(is), Sexp::Word(constructor)] if *under == "_" && *is == "is" => {
                /*@
                proof {
                    a_list_reads_as_its_items(sexp);
                    a_list_reads_as_its_items(items@[0]);
                    a_word_reads_as_itself(*under);
                    a_word_reads_as_itself(*is);
                    a_word_reads_as_itself(*constructor);
                    a_list_is_deeper_than_each(sexp, 1);
                    let reads = shape(sexp)->List_0;
                    assert(reads[0] == shape(items@[0]));
                    assert(reads[1] == shape(items@[1]));
                    assert(reads[0]->List_0[2] == shape(head@[2]));
                }
                @*/
                self.refuse_hidden_head(constructor, scope.as_slice())?;
                /*@ let ghost of_read = *of; @*/
                let of = self.read(terms, of, scope, below.child());
                /*@
                proof {
                    if in_grammar && of is Err && !arena_refusal(of->Err_0) {
                        let reads = shape(sexp)->List_0;
                        assert(blames_term(reads[1], scope_of(old(scope)@, old(terms)), how, terms));
                    }
                }
                @*/
                let of = of?;
                /*@ let ghost read_it = *terms; @*/
                /*@ proof { assert(read_it.holds(of)); } @*/
                let made = self.read_tester(terms, constructor, of);
                /*@
                proof {
                    terms.read_more_on(&read_it, old(terms));
                    a_list_reads_as_its_items(sexp);
                    a_list_reads_as_its_items(items@[0]);
                    a_word_reads_as_itself(*under);
                    a_word_reads_as_itself(*is);
                    a_word_reads_as_itself(*constructor);
                    if made is Ok {
                        let reads = shape(sexp)->List_0;
                        assert(reads[0] == shape(items@[0]));
                        assert(reads[1] == shape(items@[1]));
                        assert(reads[0]->List_0[0] == shape(head@[0]));
                        assert(reads[0]->List_0[1] == shape(head@[1]));
                        assert(reads[0]->List_0[2] == shape(head@[2]));
                        assert(is_a_tester(reads[0]->List_0));
                        if self.in_question {
                            assert(!names_in_scope(old(scope)@).contains(text_of_word(reads[0]->List_0[2])));
                            assert(reads_as_term(reads[1], names_in_scope(old(scope)@)));
                            assert(reads_as_term(shape(sexp), names_in_scope(old(scope)@)));
                        }
                        terms.a_read_extends(&read_it);
                        read_it.ready_holds();
                        says_term_stays(reads[1], scope_of(old(scope)@, old(terms)), how, &read_it, terms, read_it.tm(of));
                        assert(terms.tm(made->Ok_0)->App_1[0] == read_it.tm(of));
                        assert(says_term(shape(sexp), scope_of(old(scope)@, old(terms)), how, terms, terms.tm(made->Ok_0)));
                    }
                    if made is Err && in_grammar && !arena_refusal(made->Err_0) {
                        let reads = shape(sexp)->List_0;
                        assert(reads[0] == shape(items@[0]));
                        assert(reads[1] == shape(items@[1]));
                        assert(*terms == read_it);
                        assert(says_term(reads[1], scope_of(old(scope)@, old(terms)), how, terms, read_it.tm(of)));
                        assert(text_of_word(reads[0]->List_0[2]) == (*constructor)@);
                        if !names_nothing(terms, (*constructor)@) {
                            let name = choose|name: NameId| #[trigger] says_name(terms, name, (*constructor)@)
                                && sort_of(terms.sig(), Tm::App(Head::Is(name), seq![read_it.tm(of)])) is None;
                            assert(says_name(terms, name, text_of_word(reads[0]->List_0[2])));
                        }
                    }
                }
                @*/
                made
            }
            _ => {
                /*@
                proof {
                    a_list_reads_as_its_items(sexp);
                    a_list_reads_as_its_items(items@[0]);
                    if in_grammar {
                        let reads = shape(sexp)->List_0;
                        assert(reads[0] == shape(items@[0]));
                        if head@.len() == 3 {
                            assert(reads[0]->List_0[0] == shape(head@[0]));
                            assert(reads[0]->List_0[1] == shape(head@[1]));
                            assert(reads[0]->List_0[2] == shape(head@[2]));
                            if head@[0] is Word {
                                a_word_reads_as_itself(head@[0]->Word_0);
                            }
                            if head@[1] is Word {
                                a_word_reads_as_itself(head@[1]->Word_0);
                            }
                        }
                    }
                }
                @*/
                Err(Why::Unsupported)
            }
        }
    }

    /// A word on what follows it.
    fn read_applied<'t>(
        &self,
        terms: &mut Terms,
        /*@ Ghost(sexp): Ghost<Sexp<'t>>, @*/
        items: &Vec<Sexp<'t>>,
        scope: &mut Vec<(&'t str, TermId)>,
        below: Below,
    ) -> Result<TermId, Why> /*@ named read @*/
    /*@
        requires
            old(terms).ready(),
            reading_is_ordered(),
            holds_scope(old(scope)@, old(terms)),
            lets_are_held(self.lets@, old(terms)),
            sexp == Sexp::List(*items),
            !(items@.len() == 3 && items@[0] is Word && (items@[0]->Word_0@ == "forall"@ || items@[0]->Word_0@ == "exists"@) && items@[1] is List),
            !(items@.len() == 2 && items@[0] is List),
        ensures
            final(terms).ready(),
            final(terms).read_more_of(old(terms)),
            read is Ok ==> final(scope)@ == old(scope)@,
            read is Ok && self.in_question ==> reads_as_term(shape(sexp), names_in_scope(old(scope)@)),
            read matches Ok(id) ==> {
                &&& final(terms).holds(id)
                &&& says_term(shape(sexp), scope_of(old(scope)@, old(terms)), reads_with(self.in_question, self.lets@, old(terms)), final(terms), final(terms).tm(id))
            },
            read matches Err(why) ==> (
                self.in_question && reads_as_term(shape(sexp), names_in_scope(old(scope)@)) && nesting(shape(sexp)) <= below.levels() + 1
                ==> arena_refusal(why) || blames_term(shape(sexp), scope_of(old(scope)@, old(terms)), reads_with(self.in_question, self.lets@, old(terms)), final(terms))
            ),
        decreases below.levels(), 2int,
    @*/ {
        /*@ proof { old(terms).read_nothing_more(); old(terms).ready_holds(); forms_are_different_words(); } @*/
        /*@ let ghost how = reads_with(self.in_question, self.lets@, old(terms)); @*/
        /*@ let ghost in_grammar = self.in_question && reads_as_term(shape(sexp), names_in_scope(old(scope)@)) && nesting(shape(sexp)) <= below.levels() + 1; @*/
        /*@ let ghost all_reads = shape(sexp)->List_0; @*/
        /*@ let ghost names = names_in_scope(old(scope)@); @*/
        /*@
        proof {
            a_list_reads_as_its_items(sexp);
            if items@.len() >= 1 {
                assert(all_reads[0] == shape(items@[0]));
                if items@[0] is Word {
                    a_word_reads_as_itself(items@[0]->Word_0);
                }
            }
            if items@.len() >= 2 {
                assert(all_reads[1] == shape(items@[1]));
            }
            assert(shape(sexp) == Read::List(all_reads));
            assert forall|place: int| 0 <= place < items@.len() implies #[trigger] all_reads[place] == shape(items@[place]) by {}
            if in_grammar {
                assert(reads_as_term(Read::List(all_reads), names));
                assert(terms_from(all_reads, 1, names));
                assert forall|place: int| 1 <= place < items@.len()
                    implies reads_as_term(#[trigger] shape(items@[place]), names) && nesting(shape(items@[place])) <= below.levels() by {
                    assert(all_reads[place] == shape(items@[place]));
                    terms_from_says(all_reads, 1, names, place);
                    a_list_is_deeper_than_each(sexp, place);
                }
            }
        }
        @*/
        let Some(Sexp::Word(head)) = items.first() else {
            return Err(Why::Unsupported);
        };
        // `(x)` is no term of SMT-LIB's.
        if self.in_question && items.get(1).is_none() {
            return Err(Why::Unsupported);
        }
        self.refuse_hidden_head(head, scope.as_slice())?;
        let mut args: Vec<TermId> = Vec::with_capacity(items.len());
        let mut at: usize = 1;
        /*@ let ghost nest_left = below.levels(); @*/
        /*@
        proof {
            if in_grammar {
                assert(parts_fit(items@, names, nest_left));
            }
        }
        @*/
        while at < items.len()
        /*@
            invariant
                in_grammar == (self.in_question && reads_as_term(shape(sexp), names_in_scope(old(scope)@)) && nesting(shape(sexp)) <= below.levels() + 1),
                all_reads == shape(sexp)->List_0,
                shape(sexp) == Read::List(all_reads),
                all_reads.len() == items@.len(),
                forall|place: int| 0 <= place < items@.len() ==> #[trigger] all_reads[place] == shape(items@[place]),
                names == names_in_scope(old(scope)@),
                nest_left == below.levels(),
                in_grammar ==> parts_fit(items@, names, nest_left),
                in_grammar ==> !(items@.len() == 3 && (says(all_reads[0], "forall"@) || says(all_reads[0], "exists"@)) && all_reads[1] is List),
                in_grammar ==> !(items@.len() == 2 && all_reads[0] is List),
                terms.ready(),
                terms.read_more_of(old(terms)),
                reading_is_ordered(),
                scope@ == old(scope)@,
                1 <= at,
                items@ == sexp->List_0@,
                sexp is List,
                self.in_question ==> forall|place: int| 1 <= place < at && place < items@.len()
                    ==> reads_as_term(#[trigger] shape(items@[place]), names_in_scope(old(scope)@)),
                holds_scope(old(scope)@, old(terms)),
                lets_are_held(self.lets@, old(terms)),
                how == reads_with(self.in_question, self.lets@, old(terms)),
                at <= items@.len(),
                args@.len() == at - 1,
                forall|place: int| 0 <= place < args@.len() ==> terms.holds(#[trigger] args@[place]),
                forall|place: int| 0 <= place < args@.len()
                    ==> #[trigger] says_term(shape(items@[place + 1]), scope_of(old(scope)@, old(terms)), how, terms, terms.tm(args@[place])),
            decreases items@.len() - at,
        @*/
        {
            if let Some(argument) = items.get(at) {
                /*@ let ghost before = *terms; @*/
                /*@ let ghost args_before = args@; @*/
                /*@ proof { terms.a_read_extends(old(terms)); scope_stays(old(scope)@, old(terms), terms); reads_stay(self.in_question, self.lets@, old(terms), terms); terms.ready_holds(); } @*/
                /*@
                proof {
                    if in_grammar {
                        assert(parts_fit(items@, names, nest_left));
                        a_part_fits(items@, names, nest_left, at as int);
                        assert(items@[at as int] == *argument);
                    }
                }
                @*/
                let one = self.read(terms, argument, scope, below.child());
                /*@ proof { terms.read_more_on(&before, old(terms)); terms.a_read_extends(&before); } @*/
                /*@
                proof {
                    if in_grammar && one is Err && !arena_refusal(one->Err_0) {
                        assert(all_reads[at as int] == shape(*argument));
                        a_part_is_to_blame(all_reads, 1, scope_of(old(scope)@, old(terms)), how, terms, at as int);
                    }
                }
                @*/
                args.push(one?);
                /*@
                proof {
                    assert forall|place: int| 0 <= place < args@.len() implies terms.holds(#[trigger] args@[place]) by {
                        if place < args_before.len() {
                            assert(args@[place] == args_before[place]);
                            assert(before.holds(args_before[place]));
                        }
                    }
                    assert forall|place: int| 0 <= place < args@.len()
                        implies #[trigger] says_term(shape(items@[place + 1]), scope_of(old(scope)@, old(terms)), how, terms, terms.tm(args@[place])) by {
                        if place < args_before.len() {
                            assert(args@[place] == args_before[place]);
                            assert(before.holds(args_before[place]));
                            assert(says_term(shape(items@[place + 1]), scope_of(old(scope)@, old(terms)), how, &before, before.tm(args_before[place])));
                            says_term_stays(shape(items@[place + 1]), scope_of(old(scope)@, old(terms)), how, &before, terms, before.tm(args_before[place]));
                        }
                    }
                }
                @*/
            }
            at = at.saturating_add(1);
        }
        /*@ let ghost arg_ids = args@; @*/
        /*@ let ghost read_them = *terms; @*/
        let made = self.read_call(terms, head, args);
        /*@
        proof {
            terms.read_more_on(&read_them, old(terms));
            a_list_reads_as_its_items(sexp);
            a_word_reads_as_itself(*head);
            if made is Err && in_grammar && !arena_refusal(made->Err_0) {
                let trees = read_them.tms(arg_ids);
                assert(read_them.all_held(arg_ids));
                assert(*terms == read_them);
                assert(all_reads[0] == shape(items@[0]));
                assert(text_of_word(all_reads[0]) == (*head)@);
                assert(!reserved_word((*head)@) || op_named((*head)@) is Some);
                assert forall|place: int| 1 <= place < all_reads.len()
                    implies #[trigger] says_term(all_reads[place], scope_of(old(scope)@, old(terms)), how, terms, trees[place - 1]) by {
                    assert(all_reads[place] == shape(items@[(place - 1) + 1]));
                    assert(trees[place - 1] == read_them.tm(arg_ids[place - 1]));
                }
                terms_say_from_each(all_reads, 1, scope_of(old(scope)@, old(terms)), how, terms, trees);
                assert(blames_call(text_of_word(all_reads[0]), trees, terms));
            }
            if made is Ok && self.in_question {
                let reads = shape(sexp)->List_0;
                assert forall|place: int| 1 <= place < reads.len() implies reads_as_term(#[trigger] reads[place], names_in_scope(old(scope)@)) by {
                    assert(reads[place] == shape(items@[place]));
                }
                terms_from_each(reads, 1, names_in_scope(old(scope)@));
                assert(reads.len() >= 2);
                assert(reads[0] == shape(items@[0]));
                assert(!names_in_scope(old(scope)@).contains(text_of_word(reads[0])));
                assert(reads_as_term(shape(sexp), names_in_scope(old(scope)@)));
            }
            if made is Ok {
                let reads = shape(sexp)->List_0;
                assert(reads[0] == shape(items@[0]));
                terms.a_read_extends(&read_them);
                read_them.ready_holds();
                assert forall|place: int| 0 <= place < arg_ids.len()
                    implies #[trigger] says_term(reads[place + 1], scope_of(old(scope)@, old(terms)), how, &read_them, read_them.tm(arg_ids[place])) by {
                    assert(reads[place + 1] == shape(items@[place + 1]));
                }
                a_call_says(reads, scope_of(old(scope)@, old(terms)), how, &read_them, terms, arg_ids, terms.tm(made->Ok_0));
                assert(says_term(shape(sexp), scope_of(old(scope)@, old(terms)), how, terms, terms.tm(made->Ok_0)));
            }
        }
        @*/
        made
    }

    /// A binder hides a function or constructor of its name, so in a question a solver reads `(f 1)` under a
    /// binder named `f` as applying a variable. This reader looks a call up among declarations alone.
    fn refuse_hidden_head(&self, head: &str, scope: &[(&str, TermId)]) -> Result<(), Why> /*@ named refused @*/
    /*@
        ensures
            refused is Err <==> (self.in_question && names_in_scope(scope@).contains(head@)),
    @*/ {
        if self.in_question {
            for bound in /*@ one: @*/ scope.iter()
            /*@
                invariant
                    self.in_question,
                    forall|place: int| 0 <= place < one.index@ ==> scope@[place].0@ != head@,
            @*/
            {
                if bound.0 == head {
                    /*@ proof { assert(names_in_scope(scope@)[one.index@ as int] == head@); } @*/
                    return Err(Why::Unsupported);
                }
            }
            /*@
            proof {
                if names_in_scope(scope@).contains(head@) {
                    let at = choose|at: int| 0 <= at < names_in_scope(scope@).len() && names_in_scope(scope@)[at] == head@;
                    assert(scope@[at].0@ == head@);
                }
            }
            @*/
        }
        Ok(())
    }

    fn read_word(&self, terms: &mut Terms, word: &str, scope: &[(&str, TermId)]) -> Result<TermId, Why> /*@ named read @*/
    /*@
        requires
            old(terms).ready(),
            reading_is_ordered(),
            holds_scope(scope@, old(terms)),
            lets_are_held(self.lets@, old(terms)),
        ensures
            final(terms).ready(),
            final(terms).read_more_of(old(terms)),
            read matches Ok(id) ==> {
                &&& final(terms).holds(id)
                &&& word_says(word.spec_bytes(), scope_of(scope@, old(terms)), reads_with(self.in_question, self.lets@, old(terms)), final(terms), final(terms).tm(id))
            },
            read matches Err(why) ==> *final(terms) == *old(terms)
                && (arena_refusal(why) || blames_word(word.spec_bytes(), scope_of(scope@, old(terms)), reads_with(self.in_question, self.lets@, old(terms)), final(terms))),
    @*/ {
        /*@ proof { old(terms).read_nothing_more(); old(terms).ready_holds(); a_word_reads_as_itself(word); } @*/
        if word == "true" {
            return Ok(terms.truth(true));
        }
        if word == "false" {
            return Ok(terms.truth(false));
        }
        if let Some(value) = read_number(word)? {
            let made = terms.int(value);
            /*@ proof { terms.kept_stays_ready(old(terms)); } @*/
            return Ok(made);
        }
        /*@ let ghost binders = scope_of(scope@, old(terms)); @*/
        let mut at = scope.len();
        while at > 0
        /*@
            invariant
                at <= scope@.len(),
                *terms == *old(terms),
                terms.ready(),
                terms.read_more_of(old(terms)),
                holds_scope(scope@, old(terms)),
                binders == scope_of(scope@, old(terms)),
                bound_below(binders, word@, binders.len() as int) == bound_below(binders, word@, at as int),
                decode_utf8(word.spec_bytes()) == word@,
                word@ != "true"@,
                word@ != "false"@,
                !number_word(word.spec_bytes()),
            decreases at,
        @*/
        {
            at = at.saturating_sub(1);
            /*@ proof { assert(binders[at as int] == (scope@[at as int].0@, old(terms).tm(scope@[at as int].1))); assert(old(terms).holds(scope@[at as int].1)); } @*/
            match scope.get(at) {
                Some(bound) if bound.0 == word => {
                    /*@
                    proof {
                        assert(bound_below(binders, word@, at as int + 1) == Some(binders[at as int].1));
                        assert(binders[at as int].1 == old(terms).tm(bound.1));
                    }
                    @*/
                    return Ok(bound.1);
                }
                _ => {}
            }
        }
        let key = word.to_string();
        /*@ proof { shared_is_found(self.in_question, self.lets@, key, old(terms)); } @*/
        if let Some(shared) = self.lets.get(&key) {
            /*@ proof { assert(old(terms).holds(self.lets@[key])); } @*/
            return Ok(*shared);
        }
        /*@
        proof {
            assert(bound_below(binders, word@, 0) is None);
        }
        @*/
        let name = terms.known_name(word).ok_or(Why::Unsupported)?;
        /*@ let ghost held = *terms; @*/
        let made = terms.call(name, Vec::new());
        /*@
        proof {
            terms.kept_stays_ready(old(terms));
            terms.a_read_extends(old(terms));
            terms.name_stays(old(terms), name);
            assert(held.tms(Seq::<TermId>::empty()) =~= Seq::<Tm>::empty());
            if made is Err {
                assert(says_name(terms, name, word@));
            }
        }
        @*/
        match made {
            Ok(called) => Ok(called),
            Err(TermError::Limit(reached)) => Err(Why::Limit(reached)),
            Err(_) => Err(Why::Unsupported),
        }
    }

    fn read_tester(&self, terms: &mut Terms, constructor: &str, of: TermId) -> Result<TermId, Why> /*@ named read @*/
    /*@
        requires
            old(terms).ready(),
            reading_is_ordered(),
            old(terms).holds(of),
        ensures
            final(terms).ready(),
            final(terms).read_more_of(old(terms)),
            read matches Err(why) ==> *final(terms) == *old(terms) && (
                arena_refusal(why)
                || names_nothing(final(terms), constructor@)
                || exists|name: NameId| #[trigger] says_name(final(terms), name, constructor@)
                    && sort_of(final(terms).sig(), Tm::App(Head::Is(name), seq![old(terms).tm(of)])) is None
            ),
            read matches Ok(id) ==> {
                &&& final(terms).holds(id)
                &&& final(terms).tm(id) is App
                &&& final(terms).tm(id)->App_0 is Is
                &&& says_name(final(terms), final(terms).tm(id)->App_0->Is_0, constructor@)
                &&& final(terms).tm(id)->App_1 == seq![old(terms).tm(of)]
            },
    @*/ {
        /*@ proof { old(terms).read_nothing_more(); old(terms).ready_holds(); } @*/
        /*@ let ghost text = constructor@; @*/
        let constructor = terms.known_name(constructor).ok_or(Why::Unsupported)?;
        let made = terms.is_built_by(constructor, of);
        /*@
        proof {
            terms.kept_stays_ready(old(terms));
            terms.a_read_extends(old(terms));
            terms.name_stays(old(terms), constructor);
            if made is Err {
                assert(says_name(terms, constructor, text));
            }
        }
        @*/
        Ok(made?)
    }

    fn read_call(&self, terms: &mut Terms, head: &str, args: Vec<TermId>) -> Result<TermId, Why> /*@ named read @*/
    /*@
        requires
            old(terms).ready(),
            reading_is_ordered(),
        ensures
            final(terms).ready(),
            final(terms).read_more_of(old(terms)),
            read is Ok ==> op_named(head@) is Some || !reserved_word(head@),
            read matches Ok(id) ==> final(terms).holds(id) && says_call(head@, old(terms).tms(args@), final(terms), final(terms).tm(id)),
            read matches Err(why) ==> old(terms).all_held(args@) ==> *final(terms) == *old(terms) && (
                arena_refusal(why)
                || (op_named(head@) is None && reserved_word(head@))
                || blames_call(head@, old(terms).tms(args@), final(terms))
            ),
    @*/ {
        /*@ proof { old(terms).read_nothing_more(); old(terms).ready_holds(); } @*/
        match args.as_slice() {
            [arg] if head == "-" => {
                /*@
                proof {
                    assert(old(terms).tms(args@)[0] == old(terms).tm(args@[0]));
                    assert(old(terms).tms(args@) =~= seq![old(terms).tm(args@[0])]);
                    if old(terms).all_held(args@) {
                        assert(old(terms).holds(args@[0]));
                    }
                }
                @*/
                return self.negate(terms, *arg);
            }
            _ => {}
        }
        if let Some(op) = Op::named(head) {
            let made = terms.op(op, args);
            /*@ proof { terms.kept_stays_ready(old(terms)); } @*/
            return Ok(made?);
        }
        if is_reserved(head) {
            return Err(Why::Unsupported);
        }
        let name = terms.known_name(head).ok_or(Why::Unsupported)?;
        /*@ let ghost arg_ids = args@; @*/
        let made = terms.call(name, args);
        /*@
        proof {
            terms.kept_stays_ready(old(terms));
            terms.a_read_extends(old(terms));
            terms.name_stays(old(terms), name);
            if made is Err {
                assert(says_name(terms, name, head@));
                if old(terms).all_held(arg_ids) && sort_of(old(terms).sig(), Tm::App(Head::Symbol(name), old(terms).tms(arg_ids))) is None {
                    assert(old(terms).tms(arg_ids) == old(terms).tms(arg_ids));
                }
            }
        }
        @*/
        match made {
            Ok(called) => Ok(called),
            Err(TermError::UnknownName) => Err(Why::Unsupported),
            Err(error) => Err(Why::Term(error)),
        }
    }

    /// `(- 5)` is the literal -5, as a solver prints it. Anything else stays a negation.
    fn negate(&self, terms: &mut Terms, arg: TermId) -> Result<TermId, Why> /*@ named read @*/
    /*@
        requires
            old(terms).ready(),
            reading_is_ordered(),
        ensures
            final(terms).ready(),
            final(terms).read_more_of(old(terms)),
            read matches Ok(id) ==> final(terms).holds(id) && final(terms).tm(id) == negation_of(old(terms).tm(arg)),
            read matches Err(why) ==> old(terms).holds(arg) ==> *final(terms) == *old(terms) && (
                arena_refusal(why)
                || sort_of(final(terms).sig(), Tm::App(Head::Op(Op::Neg), seq![old(terms).tm(arg)])) is None
            ),
    @*/ {
        /*@ proof { old(terms).read_nothing_more(); old(terms).ready_holds(); } @*/
        if let Node::Int(value) = terms.node(arg)? {
            let value = *value;
            if value >= 0 {
                let negative = 0i128.checked_sub(value).ok_or(Why::Unsupported)?;
                let made = terms.int(negative);
                /*@ proof { terms.kept_stays_ready(old(terms)); } @*/
                return Ok(made);
            }
        }
        /*@ let ghost held = *terms; @*/
        let list = alloc::vec![arg];
        /*@ proof { assert(held.tms(list@) =~= seq![held.tm(arg)]); assert(list@[0] == arg); } @*/
        let made = terms.op(Op::Neg, list);
        /*@ proof { terms.kept_stays_ready(old(terms)); } @*/
        Ok(made?)
    }
}

/// Reads one term of a proof, with what its `let`s named.
pub fn read_proof_term(
    terms: &mut Terms,
    lets: &BTreeMap<String, TermId>,
    sexp: &Sexp<'_>,
    depth: DepthLeft,
) -> Result<TermId, Why> /*@ named read @*/
/*@
    requires
        old(terms).ready(),
        reading_is_ordered(),
        lets_are_held(lets@, old(terms)),
    ensures
        final(terms).ready(),
        final(terms).read_more_of(old(terms)),
        read matches Ok(id) ==> final(terms).holds(id),
@*/ {
    let reading = Reading {
        lets,
        in_question: false,
    };
    let mut scope = Vec::new();
    reading.read(terms, sexp, &mut scope, depth)
}

/*@ } @*/

/// A question as the checker holds it: its facts, and the hash that names it (S-VERIFY-04's obligation
/// hash, here over a question's text until questions arrive from an app's rules).
pub struct Question {
    pub facts: Vec<TermId>,
    pub obligation: Hash,
}

/// Reads a question into an arena. Its facts are closed: the text has no way to write a free variable.
pub fn read_question(terms: &mut Terms, text: &str) -> Result<Question, Why> {
    let read = read_question_by(RECURSION, terms, text)?;
    Ok(Question {
        facts: read.facts,
        obligation: sha256(read.canonical.as_bytes()),
    })
}

/*@ data { @*/

/// Reads terms, for a question or for a proof.
pub struct TermReader<'a> {
    pub terms: &'a mut Terms,
    /// The names a proof's `let` commands gave. A question has none.
    pub lets: &'a BTreeMap<String, TermId>,
    /// A question can write no free variable, no solver's skolem and no shared name.
    pub in_question: bool,
}

/*@ } @*/

/*@ verus! { @*/

impl TermReader<'_> {
    /// Reads one term. `scope` holds the variables the quantifiers above it bind.
    pub fn read<'t>(
        &mut self,
        sexp: &Sexp<'t>,
        scope: &mut Vec<(&'t str, TermId)>,
        depth: DepthLeft,
    ) -> Result<TermId, Why> /*@ named read @*/
    /*@
        requires
            old(self).terms.ready(),
            reading_is_ordered(),
            holds_scope(old(scope)@, old(self).terms),
            lets_are_held(old(self).lets@, old(self).terms),
        ensures
            final(self).lets == old(self).lets,
            final(self).in_question == old(self).in_question,
            final(self).terms.ready(),
            final(self).terms.read_more_of(old(self).terms),
            read is Ok ==> final(scope)@ == old(scope)@,
            read matches Ok(id) ==> {
                &&& final(self).terms.holds(id)
                &&& says_term(shape(*sexp), scope_of(old(scope)@, old(self).terms), reads_with(old(self).in_question, old(self).lets@, old(self).terms), final(self).terms, final(self).terms.tm(id))
            },
    @*/ {
        let reading = Reading {
            lets: self.lets,
            in_question: self.in_question,
        };
        reading.read(self.terms, sexp, scope, depth)
    }
}

/*@ } @*/
