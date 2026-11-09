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
//! can't panic, and what it takes is the grammar the marks below state. Those are claims about this code and that
//! grammar. No proof can say that cvc5 and Z3 read the grammar's language as this reader does, since neither is
//! modelled. That stays differential testing, over a language kept small enough to test.

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use temper_ir::limits::{DepthLeft, Levels, Limit, RECURSION};
use temper_step::terms::{
    ConstructorDeclaration, FieldDeclaration, Op, Quantifier, SortId, TRUE, TermError, TermId, Terms,
};

use super::Why;
use super::hash::{Hash, sha256};

/*@ use temper_step::terms::op_named; @*/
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
/// `whitespace_is_rusts` says it is that. A question holds only its space, tab and line's end.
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

/// Whether this cut gives what `str::get` gives, which rustc's library is trusted for. Verus holds no statement of
/// `str::get`, so nothing here can call it. No promise that what the reader takes is the grammar's rests on this:
/// the reader compares each piece with the bytes it asked for. Only that it takes all the grammar does.
pub closed spec fn cuts_right<C: ?Sized>(cut: &C) -> bool {
    arbitrary()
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

/// How a text is cut into words, which Verus has no statement for. Whatever it gives, the reader takes a piece only
/// if it holds the bytes it asked for.
pub trait Cut {
    /// The piece of a text between these bytes, if they are on a character's edges.
    fn cut<'t>(&self, text: &'t str, from: usize, to: usize) -> Option<&'t str> /*@ named piece @*/
    /*@
        ensures
            cuts_right(self) && from <= to <= text.spec_bytes().len()
                && is_char_boundary(text.spec_bytes(), from as int) && is_char_boundary(text.spec_bytes(), to as int)
                ==> (piece matches Some(found) && found.spec_bytes() == text.spec_bytes().subrange(from as int, to as int)),
    @*/;
}

/// The piece of a text between these bytes, which the reader holds to those bytes whatever the cut says.
fn piece<'t, C: Cut>(cut: &C, text: &'t str, bytes: &[u8], from: usize, to: usize) -> Result<&'t str, Why> /*@ named found @*/
/*@
    requires
        bytes@ == text.spec_bytes(),
        from <= to <= bytes@.len(),
    ensures
        match found {
            Ok(held) => holds_bytes(held, bytes@, from as int, to as int),
            Err(_) => !cuts_right(cut) || !is_char_boundary(bytes@, from as int) || !is_char_boundary(bytes@, to as int),
        },
@*/ {
    let Some(held) = cut.cut(text, from, to) else {
        return Err(Why::Malformed);
    };
    let Some(wanted) = bytes.get(from..to) else {
        return Err(Why::Malformed);
    };
    /*@ proof { assert(wanted@ =~= bytes@.subrange(from as int, to as int)); } @*/
    if held.as_bytes() == wanted {
        /*@ proof { assert(held.spec_bytes() =~= wanted@); } @*/
        Ok(held)
    } else {
        Err(Why::Malformed)
    }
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
        if past_whitespace(bytes, at).is_some() || matches!(bytes.get(at), Some(b'(' | b')' | b';' | b'"')) {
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
fn read_one<'t, C: Cut>(
    cut: &C,
    text: &'t str,
    bytes: &[u8],
    at: usize,
    depth: DepthLeft,
) -> Result<(Sexp<'t>, usize), Why> /*@ named read @*/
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
            Err(_) => !cuts_right(cut) || one_at(bytes@, at as int, depth.levels()) is None,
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
            let (item, after) = read_one(cut, text, bytes, start, below.child())?;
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
        let quoted = piece(cut, text, bytes, from, end)?;
        return Ok((Sexp::Quoted(quoted), end.saturating_add(1)));
    }
    if matches!(first, Some(b')')) {
        return Err(Why::Malformed);
    }
    let end = end_of_word(bytes, at);
    /*@ proof { edge_at_the_end_of_a_word(bytes@, at as int); word_end_goes_on(bytes@, at + 1); settled_means_no_blank(bytes@, at as int); } @*/
    let word = piece(cut, text, bytes, at, end)?;
    Ok((Sexp::Word(word), end))
}

/// Reads all the S-expressions in a text, however it cuts them, each with the levels this limit gives.
pub fn read_sexps_by<'t, C: Cut>(cut: &C, top: Limit<Levels>, text: &'t str) -> Result<Vec<Sexp<'t>>, Why> /*@ named read @*/
/*@
    ensures
        match read {
            Ok(found) => all_at(text.spec_bytes(), 0, top.levels()) == Some(shapes(found@, found@.len() as int)),
            Err(_) => !cuts_right(cut) || all_at(text.spec_bytes(), 0, top.levels()) is None,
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
        let (one, after) = read_one(cut, text, bytes, start, DepthLeft::of(top))?;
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

/// What the reader runs on: a piece of the text, by `str::get`.
struct BySlicing;

impl Cut for BySlicing {
    fn cut<'t>(&self, text: &'t str, from: usize, to: usize) -> Option<&'t str> {
        text.get(from..to)
    }
}

/// Reads all the S-expressions in a text.
pub fn read_sexps(text: &str) -> Result<Vec<Sexp<'_>>, Why> {
    read_sexps_by(&BySlicing, RECURSION, text)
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
pub open spec fn reserved_word(word: &str) -> bool {
    has_prefix(word@, "@"@)
        || has_prefix(word@, "."@)
        || word@ == "true"@
        || word@ == "false"@
        || word@ == "forall"@
        || word@ == "exists"@
        || word@ == "var"@
        || word@ == "is"@
        || word@ == "purify"@
        || word@ == "witness"@
        || word@ == "list"@
        || word@ == "_"@
        || word@ == "!"@
        || word@ == "as"@
        || word@ == "let"@
        || word@ == "match"@
        || word@ == "par"@
        || word@ == "lambda"@
        || word@ == "BINARY"@
        || word@ == "DECIMAL"@
        || word@ == "HEXADECIMAL"@
        || word@ == "NUMERAL"@
        || word@ == "STRING"@
        || op_named(word@) is Some
        || number_in_range(word.spec_bytes(), i128::MIN as int, i128::MAX as int) is Some
        || number_word(word.spec_bytes())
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
pub open spec fn refused_sort_name(name: &str) -> bool {
    builtin_sort(name@) || reserved_word(name)
}

/// What a constructor or a selector can't be named.
pub open spec fn refused_datatype_name(name: &str) -> bool {
    solvers_function(name@) || reserved_word(name)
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
proof fn shapes_hold_each(items: Seq<Sexp>, upto: int)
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
fn starts_with(word: &str, start: &str) -> bool /*@ named starts @*/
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
        reserved == reserved_word(word),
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
fn is_number_of_any_size(word: &str) -> bool /*@ named number @*/
/*@
    ensures
        number == number_word(word.spec_bytes()),
@*/ {
    let bytes = word.as_bytes();
    let from = past_a_minus(bytes);
    from < bytes.len() && only_digits_from(bytes, from)
}

/// A word's number as `str::parse` reads an `i128`: a sign at most and then digits, if their value fits.
fn number_of_this_word(word: &str) -> Option<i128> /*@ named number @*/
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
        refused is Err <==> reserved_word(name),
@*/ {
    if is_reserved(name) {
        return Err(Why::ReservedName);
    }
    Ok(())
}

fn refuse_reserved_sort(name: &str) -> Result<(), Why> /*@ named refused @*/
/*@
    ensures
        refused is Err <==> refused_sort_name(name),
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
        refused is Err <==> refused_datatype_name(name),
@*/ {
    if is_solvers_function(name) {
        return Err(Why::ReservedName);
    }
    refuse_reserved(name)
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
    if !is_plain_text(text) {
        return Err(Why::Unsupported);
    }
    let commands = read_sexps(text)?;
    for command in &commands {
        refuse_words_a_solver_reads_otherwise(command, DepthLeft::of(RECURSION))?;
    }
    let mut sorts_said = BTreeSet::new();
    let mut functions_said = BTreeSet::new();
    let mut facts = Vec::new();
    let mut canonical = String::new();
    for command in &commands {
        write_sexp(command, &mut canonical, DepthLeft::of(RECURSION))?;
        canonical.push('\n');
        let items = command.list().ok_or(Why::Malformed)?;
        match items {
            [Sexp::Word("declare-sort"), Sexp::Word(name), Sexp::Word("0")] => {
                refuse_reserved_sort(name)?;
                said_once(&mut sorts_said, name)?;
                terms.declare_sort(name)?;
            }
            [Sexp::Word("declare-const"), Sexp::Word(name), sort] => {
                refuse_reserved(name)?;
                said_once(&mut functions_said, name)?;
                let result = read_sort(terms, sort, DepthLeft::of(RECURSION))?;
                terms.declare_function(name, Vec::new(), result)?;
            }
            [Sexp::Word("declare-fun"), Sexp::Word(name), Sexp::List(params), result] => {
                refuse_reserved(name)?;
                said_once(&mut functions_said, name)?;
                let mut sorts = Vec::new();
                for param in params {
                    sorts.push(read_sort(terms, param, DepthLeft::of(RECURSION))?);
                }
                let result = read_sort(terms, result, DepthLeft::of(RECURSION))?;
                terms.declare_function(name, sorts, result)?;
            }
            [
                Sexp::Word("declare-datatype"),
                Sexp::Word(name),
                Sexp::List(constructors),
            ] => {
                refuse_reserved_sort(name)?;
                said_once(&mut sorts_said, name)?;
                declare_datatype(terms, name, constructors)?;
            }
            [Sexp::Word("assert"), fact] => {
                let lets = BTreeMap::new();
                let mut reader = TermReader {
                    terms,
                    lets: &lets,
                    in_question: true,
                };
                let fact = reader.read(fact, &mut Vec::new(), DepthLeft::of(RECURSION))?;
                if reader.terms.sort_of(fact)? != temper_step::terms::BOOL {
                    return Err(Why::Term(temper_step::terms::TermError::IllSorted));
                }
                facts.push(fact);
            }
            _ => return Err(Why::Unsupported),
        }
    }
    Ok(Question {
        facts,
        obligation: sha256(canonical.as_bytes()),
    })
}

fn declare_datatype(terms: &mut Terms, name: &str, constructors: &[Sexp<'_>]) -> Result<(), Why> {
    let datatype = terms.datatype_sort(name)?;
    let mut declared = Vec::new();
    for constructor in constructors {
        let Some([Sexp::Word(constructor_name), fields @ ..]) = constructor.list() else {
            return Err(Why::Malformed);
        };
        refuse_datatype_name(constructor_name)?;
        let mut read_fields = Vec::new();
        for field in fields {
            let Some([Sexp::Word(selector), sort]) = field.list() else {
                return Err(Why::Malformed);
            };
            refuse_datatype_name(selector)?;
            read_fields.push(FieldDeclaration {
                selector: selector.to_string(),
                sort: read_sort(terms, sort, DepthLeft::of(RECURSION))?,
            });
        }
        declared.push(ConstructorDeclaration {
            name: constructor_name.to_string(),
            fields: read_fields,
        });
    }
    terms.declare_datatype(datatype, &declared)?;
    Ok(())
}

/// Reads a sort. A sort this language does not have is refused here, so no term can have it.
pub fn read_sort(terms: &mut Terms, sexp: &Sexp<'_>, depth: DepthLeft) -> Result<SortId, Why> {
    match sexp {
        Sexp::Word("Bool") => Ok(temper_step::terms::BOOL),
        Sexp::Word("Int") => Ok(temper_step::terms::INT),
        Sexp::Word(name) => terms.named_sort(name).map_err(|_| Why::Unsupported),
        Sexp::List(items) => {
            let below = depth.deeper()?;
            match items.as_slice() {
                [Sexp::Word("Array"), index, element] => {
                    let index = read_sort(terms, index, below.child())?;
                    let element = read_sort(terms, element, below.child())?;
                    Ok(terms.array_sort(index, element)?)
                }
                _ => Err(Why::Unsupported),
            }
        }
        Sexp::Quoted(_) => Err(Why::Malformed),
    }
}

/// Reads terms, for a question or for a proof.
pub struct TermReader<'a> {
    pub terms: &'a mut Terms,
    /// The names a proof's `let` commands gave. A question has none.
    pub lets: &'a BTreeMap<String, TermId>,
    /// A question can write no free variable, no solver's skolem and no shared name.
    pub in_question: bool,
}

impl TermReader<'_> {
    /// Reads one term. `scope` holds the variables the quantifiers above it bind.
    pub fn read<'t>(
        &mut self,
        sexp: &Sexp<'t>,
        scope: &mut Vec<(&'t str, TermId)>,
        depth: DepthLeft,
    ) -> Result<TermId, Why> {
        match sexp {
            Sexp::Word(word) => self.read_word(word, scope),
            Sexp::Quoted(_) => Err(Why::Unsupported),
            Sexp::List(items) => {
                let below = depth.deeper()?;
                match items.as_slice() {
                    [Sexp::Word(word @ ("forall" | "exists")), Sexp::List(binder), body] => {
                        let quantifier = if *word == "forall" {
                            Quantifier::Forall
                        } else {
                            Quantifier::Exists
                        };
                        let outer = scope.len();
                        let mut vars = Vec::new();
                        for binding in binder {
                            let Some([Sexp::Word(name), sort]) = binding.list() else {
                                return Err(Why::Malformed);
                            };
                            // A solver reads `true` under a binder of that name as the variable, and
                            // the reader here as the constant. A question must mean one thing to both.
                            if self.in_question {
                                refuse_reserved(name)?;
                            }
                            let sort = read_sort(self.terms, sort, below.child())?;
                            let var = self.terms.var(name, sort);
                            vars.push(var);
                            scope.push((name, var));
                        }
                        let body = self.read(body, scope, below.child());
                        scope.truncate(outer);
                        Ok(self.terms.quantified(quantifier, vars, body?)?)
                    }
                    [Sexp::Word("var"), Sexp::Word(name), sort] if !self.in_question => {
                        let sort = read_sort(self.terms, sort, below.child())?;
                        Ok(self.terms.var(name, sort))
                    }
                    [Sexp::Word("purify"), of] if !self.in_question => {
                        let of = self.read(of, scope, below.child())?;
                        Ok(self.terms.purified(of)?)
                    }
                    [Sexp::Word("witness"), of, Sexp::Word(index)] if !self.in_question => {
                        let of = self.read(of, scope, below.child())?;
                        let index = index_of_this_word(index).ok_or(Why::Malformed)?;
                        Ok(self.terms.witness(of, index)?)
                    }
                    // No solver reads this way of writing a tester, so only a proof may use it.
                    [Sexp::Word("is"), Sexp::Word(constructor), of] if !self.in_question => {
                        let of = self.read(of, scope, below.child())?;
                        self.read_tester(constructor, of)
                    }
                    [Sexp::List(head), of] => match head.as_slice() {
                        [Sexp::Word("_"), Sexp::Word("is"), Sexp::Word(constructor)] => {
                            self.refuse_hidden_head(constructor, scope)?;
                            let of = self.read(of, scope, below.child())?;
                            self.read_tester(constructor, of)
                        }
                        _ => Err(Why::Unsupported),
                    },
                    [Sexp::Word(head), arguments @ ..] => {
                        // `(x)` is no term of SMT-LIB's.
                        if self.in_question && arguments.is_empty() {
                            return Err(Why::Unsupported);
                        }
                        self.refuse_hidden_head(head, scope)?;
                        let mut args = Vec::new();
                        for argument in arguments {
                            args.push(self.read(argument, scope, below.child())?);
                        }
                        self.read_call(head, args)
                    }
                    _ => Err(Why::Unsupported),
                }
            }
        }
    }

    /// A binder hides a function or constructor of its name, so in a question a solver reads `(f 1)` under a
    /// binder named `f` as applying a variable. This reader looks a call up among declarations alone.
    fn refuse_hidden_head(&self, head: &str, scope: &[(&str, TermId)]) -> Result<(), Why> {
        if self.in_question && scope.iter().any(|(name, _)| *name == head) {
            return Err(Why::Unsupported);
        }
        Ok(())
    }

    fn read_word(&mut self, word: &str, scope: &[(&str, TermId)]) -> Result<TermId, Why> {
        match word {
            "true" => return Ok(TRUE),
            "false" => return Ok(self.terms.truth(false)),
            _ => {}
        }
        if let Some(value) = read_number(word)? {
            return Ok(self.terms.int(value));
        }
        if let Some((_, var)) = scope.iter().rev().find(|(name, _)| *name == word) {
            return Ok(*var);
        }
        if let Some(shared) = self.lets.get(word) {
            return Ok(*shared);
        }
        let name = self.terms.known_name(word).ok_or(Why::Unsupported)?;
        self.terms.call(name, Vec::new()).map_err(|_| Why::Unsupported)
    }

    fn read_tester(&mut self, constructor: &str, of: TermId) -> Result<TermId, Why> {
        let constructor = self.terms.known_name(constructor).ok_or(Why::Unsupported)?;
        Ok(self.terms.is_built_by(constructor, of)?)
    }

    fn read_call(&mut self, head: &str, args: Vec<TermId>) -> Result<TermId, Why> {
        if head == "-"
            && let [arg] = args.as_slice()
        {
            return self.negate(*arg);
        }
        if let Some(op) = Op::named(head) {
            return Ok(self.terms.op(op, args)?);
        }
        if is_reserved(head) {
            return Err(Why::Unsupported);
        }
        let name = self.terms.known_name(head).ok_or(Why::Unsupported)?;
        self.terms.call(name, args).map_err(|error| {
            if error == temper_step::terms::TermError::UnknownName {
                Why::Unsupported
            } else {
                Why::Term(error)
            }
        })
    }

    /// `(- 5)` is the literal -5, as a solver prints it. Anything else stays a negation.
    fn negate(&mut self, arg: TermId) -> Result<TermId, Why> {
        if let temper_step::terms::Node::Int(value) = self.terms.node(arg)?
            && *value >= 0
        {
            let negative = value.checked_neg().ok_or(Why::Unsupported)?;
            return Ok(self.terms.int(negative));
        }
        Ok(self.terms.op(Op::Neg, alloc::vec![arg])?)
    }
}
