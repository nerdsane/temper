//! What the text of a question means, for `checks/49-core-proofs`: nothing here compiles to anything.
//!
//! A question is text, and `checker/text.rs` says how that text reads. So what a term's text means is what the tree the
//! reader reads from it means (`denote`, as Lean's `Checker.eval` has it). Every function `truth_text.rs` and
//! `sorted_terms.rs` write text with is proved here to mean what its operation means, over any model, and to be read as
//! one term, by the reader's own grammar (`printed_reads_back`).

/*@ use crate::checker::text::{Read, digit, digits_from, digits_value, has_prefix, number_in_range, past_minus, all_at, ends_word, is_a_tester, items_at, most_nested, nesting, number_word, one_at, past_blank, past_comment, read_written, reads_written, says, symbol_byte, text_of_word, whitespace_width, word_end}; @*/
/*@ use super::truth_text::{all_are, any_is, arithmetic_of, at_least_none_of, between_of, bound_of, call_of, chosen_truth, comparison_of, decimal_of, digit_char, equal_of, implies_of, is_distinct_literal, is_inside, ite_of, kept_of, not_of, number_in_word, number_said, number_written, one_call, one_operator, spaced, tester_of, two_call, under_not, what_is_inside, what_is_under_not, worked_out}; @*/
/*@ use vstd::prelude::*; @*/
/*@ use vstd::string::*; @*/
/*@ use vstd::utf8::*; @*/

/*@ verus! { @*/

/*@
// ---- what this crate writes ----

/// A word this crate writes: what SMT-LIB's simple symbols are made of, with the digits.
pub open spec fn word_fits(w: Seq<u8>) -> bool {
    w.len() > 0 && forall|at: int| 0 <= at < w.len() ==> symbol_byte(#[trigger] w[at])
}

/// A term this crate writes: words and lists, with no comment and nothing quoted. A `not` holds one term.
pub open spec fn is_term(read: Read) -> bool
    decreases read, 0int,
{
    match read {
        Read::Word(w) => word_fits(w),
        Read::Quoted(_) => false,
        Read::List(items) => {
            &&& items.len() >= 1
            &&& all_terms(items, items.len() as int)
            &&& says(items[0], "not"@) ==> items.len() == 2
        },
    }
}

/// The first `upto` of these are terms.
pub open spec fn all_terms(items: Seq<Read>, upto: int) -> bool
    decreases items, if upto <= 0 { 0nat } else { upto as nat },
{
    upto <= 0 || upto > items.len() || (all_terms(items, upto - 1) && is_term(items[upto - 1]))
}

/// That says each of them is.
pub proof fn all_terms_each(items: Seq<Read>, upto: int, at: int)
    requires
        all_terms(items, upto),
        0 <= at < upto <= items.len(),
    ensures
        is_term(items[at]),
    decreases upto,
{
    if at < upto - 1 {
        all_terms_each(items, upto - 1, at);
    }
}

/// And each of them being one says that.
pub proof fn all_terms_from_each(items: Seq<Read>, upto: int)
    requires
        upto <= items.len(),
        forall|at: int| 0 <= at < upto ==> is_term(#[trigger] items[at]),
    ensures
        all_terms(items, upto),
    decreases if upto <= 0 { 0nat } else { upto as nat },
{
    if upto > 0 {
        all_terms_from_each(items, upto - 1);
    }
}

/// The bytes of what `read_written` writes.
pub open spec fn printed(read: Read) -> Seq<u8>
    decreases read, 0int,
{
    match read {
        Read::Word(w) => w,
        Read::Quoted(_) => Seq::empty(),
        Read::List(items) => seq![b'('] + printed_items(items, items.len() as int) + seq![b')'],
    }
}

/// The first `upto` of these, with one space between each.
pub open spec fn printed_items(items: Seq<Read>, upto: int) -> Seq<u8>
    decreases items, if upto <= 0 { 0nat } else { upto as nat },
{
    if upto <= 0 || upto > items.len() {
        Seq::empty()
    } else if upto == 1 {
        printed(items[0])
    } else {
        printed_items(items, upto - 1) + seq![b' '] + printed(items[upto - 1])
    }
}

/// A word's bytes are one character each.
proof fn a_word_is_valid(w: Seq<u8>)
    requires
        word_fits(w),
    ensures
        valid_utf8(w),
{
    assert(partial_valid_utf8(w, 0)) by {
        assert(w.subrange(0, 0) =~= Seq::<u8>::empty());
        reveal_with_fuel(valid_utf8, 1);
    }
    assert forall|i: int| 0 <= i < w.len() implies #[trigger] is_leading_byte_width_1(w[i]) by {
        assert(symbol_byte(w[i]));
    }
    partial_valid_utf8_extend_ascii_block(w, 0, w.len() as int);
    assert(w.subrange(0, w.len() as int) =~= w);
}

/// One character of what a list is written with, as a byte.
proof fn a_mark_is_its_byte(c: char, byte: u8)
    requires
        c as u32 == byte as u32,
        (byte as u32) < 0x80,
    ensures
        encode_utf8(seq![c]) == seq![byte],
{
    assert(is_ascii_chars(seq![c]));
    is_ascii_chars_encode_utf8(seq![c]);
    assert(encode_utf8(seq![c]) =~= seq![byte]);
}

/// What `read_written` writes is, in bytes, `printed`.
pub proof fn written_is_printed(read: Read)
    requires
        is_term(read),
    ensures
        encode_utf8(read_written(read)) == printed(read),
    decreases read, 0int,
{
    broadcast use encode_utf8_concat;

    match read {
        Read::Word(w) => {
            a_word_is_valid(w);
            decode_utf8_encode_utf8(w);
        },
        Read::Quoted(_) => {},
        Read::List(items) => {
            written_items_are_printed(items, items.len() as int);
            a_mark_is_its_byte('(', b'(');
            a_mark_is_its_byte(')', b')');
            let inner = reads_written(items, items.len() as int);
            assert(read_written(read) == seq!['('] + inner + seq![')']);
            assert(encode_utf8(seq!['('] + inner + seq![')']) == encode_utf8(seq!['('] + inner) + encode_utf8(seq![')']));
            assert(encode_utf8(seq!['('] + inner) == encode_utf8(seq!['(']) + encode_utf8(inner));
        },
    }
}

proof fn written_items_are_printed(items: Seq<Read>, upto: int)
    requires
        all_terms(items, upto),
        upto <= items.len(),
    ensures
        encode_utf8(reads_written(items, upto)) == printed_items(items, upto),
    decreases items, if upto <= 0 { 0nat } else { upto as nat },
{
    broadcast use encode_utf8_concat;

    if upto <= 0 {
        reveal_with_fuel(encode_utf8, 1);
    } else if upto == 1 {
        written_is_printed(items[0]);
    } else {
        written_items_are_printed(items, upto - 1);
        written_is_printed(items[upto - 1]);
        a_mark_is_its_byte(' ', b' ');
        let before = reads_written(items, upto - 1);
        let last = read_written(items[upto - 1]);
        assert(reads_written(items, upto) == before + seq![' '] + last);
        assert(encode_utf8(before + seq![' '] + last) == encode_utf8(before + seq![' ']) + encode_utf8(last));
        assert(encode_utf8(before + seq![' ']) == encode_utf8(before) + encode_utf8(seq![' ']));
    }
}

// ---- reading it back ----

/// These bytes at this place are this text.
pub open spec fn holds_at(b: Seq<u8>, at: int, text: Seq<u8>) -> bool {
    0 <= at && at + text.len() <= b.len() && forall|i: int| 0 <= i < text.len() ==> #[trigger] text[i] == b[at + i]
}

/// A word's first byte starts no blank and no list.
proof fn no_blank_at(b: Seq<u8>, at: int)
    requires
        0 <= at < b.len(),
        symbol_byte(b[at]) || b[at] == b'(' || b[at] == b')',
    ensures
        past_blank(b, at) == at,
        whitespace_width(b, at) == 0,
{
}

/// A word goes on for as long as its bytes do.
proof fn a_word_ends_where_it_ends(b: Seq<u8>, at: int, w: Seq<u8>, from: int)
    requires
        word_fits(w),
        holds_at(b, at, w),
        0 <= from <= w.len(),
        at + w.len() == b.len() || ends_word(b, at + w.len()),
    ensures
        word_end(b, at + from) == at + w.len(),
    decreases w.len() - from,
{
    let here = at + from;
    if from == w.len() {
    } else {
        assert(b[here] == w[from]);
        assert(symbol_byte(w[from]));
        assert(whitespace_width(b, here) == 0);
        assert(!ends_word(b, here));
        a_word_ends_where_it_ends(b, at, w, from + 1);
    }
}

/// How long the first `upto` of these are, as far as the place the next begins or the list ends.
proof fn printed_items_grow(items: Seq<Read>, upto: int)
    requires
        1 <= upto < items.len(),
    ensures
        printed_items(items, upto + 1) == printed_items(items, upto) + seq![b' '] + printed(items[upto]),
{
    assert(upto + 1 != 1);
}

/// What the items of a list read as, from the place after the item before them, with what ends them there.
proof fn items_read_back(b: Seq<u8>, base: int, items: Seq<Read>, k: int, left: nat)
    requires
        0 <= k <= items.len(),
        all_terms(items, items.len() as int),
        most_nested(items, items.len() as int) <= left,
        holds_at(b, base, printed_items(items, items.len() as int) + seq![b')']),
    ensures
        items_at(b, base + printed_items(items, k).len(), left)
            == Some((items.subrange(k, items.len() as int), base + printed_items(items, items.len() as int).len() + 1)),
    decreases items, 1int, items.len() - k,
{
    let n = items.len() as int;
    let whole = printed_items(items, n) + seq![b')'];
    let end = base + printed_items(items, n).len();
    let pos = base + printed_items(items, k).len();
    assert(whole.len() == printed_items(items, n).len() + 1);
    assert(whole[printed_items(items, n).len() as int] == b')');
    assert(b[end] == whole[printed_items(items, n).len() as int]);
    if k == n {
        no_blank_at(b, end);
        assert(items.subrange(n, n) =~= Seq::<Read>::empty());
    } else {
        items_hold_their_places(items, n, k);
        all_terms_each(items, n, k);
        a_list_nests_each(items, n, k);
        let item = items[k];
        let first_place: int = if k == 0 { 0 } else { printed_items(items, k).len() as int + 1 };
        let start = base + first_place;
        let len = printed(item).len() as int;
        assert forall|i: int| 0 <= i < len implies #[trigger] printed(item)[i] == b[start + i] by {
            assert(printed(item)[i] == printed_items(items, n)[first_place + i]);
            assert(whole[first_place + i] == printed_items(items, n)[first_place + i]);
            assert(whole[first_place + i] == b[base + first_place + i]);
        }
        assert(holds_at(b, start, printed(item)));
        // The byte after it ends a word: a space if another comes, or the list's end.
        let after = start + len;
        let after_in = first_place + len;
        if k + 1 < n {
            assert(printed_items(items, n)[after_in] == b' ');
            assert(whole[after_in] == printed_items(items, n)[after_in]);
            assert(b[after] == whole[after_in]);
            assert(ends_word(b, after)) by {
                assert(whitespace_width(b, after) > 0);
            }
        } else {
            assert(after_in == printed_items(items, n).len());
            assert(b[after] == b')');
            assert(ends_word(b, after));
        }
        read_back_at(b, start, item, left);
        assert(printed_items(items, k + 1).len() == after_in);
        // Past the space before it, if there is one.
        if k > 0 {
            assert(printed_items(items, n)[printed_items(items, k).len() as int] == b' ');
            assert(whole[printed_items(items, k).len() as int] == b' ');
            assert(b[pos] == b' ');
            assert(whitespace_width(b, pos) == 1);
            first_byte_is_no_blank(item);
            assert(b[pos + 1] == printed(item)[0]) by { assert(start == pos + 1); }
            no_blank_at(b, pos + 1);
            assert(past_blank(b, pos) == past_blank(b, pos + 1));
            assert(past_blank(b, pos) == pos + 1);
        } else {
            first_byte_is_no_blank(item);
            assert(b[pos] == printed(item)[0]) by { assert(start == pos); }
            no_blank_at(b, pos);
        }
        assert(past_blank(b, pos) == start);
        assert(b[start] == printed(item)[0]);
        assert(b[start] != b')') by { first_byte_is_no_blank(item); }
        assert(printed(item).len() > 0) by { first_byte_is_no_blank(item); }
        items_read_back(b, base, items, k + 1, left);
        assert(items.subrange(k, n) =~= seq![item] + items.subrange(k + 1, n));
    }
}

/// A term starts with a word's byte or a list's.
proof fn first_byte_is_no_blank(read: Read)
    requires
        is_term(read),
    ensures
        printed(read).len() > 0,
        symbol_byte(printed(read)[0]) || printed(read)[0] == b'(',
{
    match read {
        Read::Word(w) => {},
        Read::Quoted(_) => {},
        Read::List(items) => {
            assert(printed(read)[0] == b'(');
        },
    }
}

/// How deep each of a list's items is.
proof fn a_list_nests_each(items: Seq<Read>, upto: int, at: int)
    requires
        0 <= at < upto <= items.len(),
    ensures
        nesting(items[at]) <= most_nested(items, upto),
    decreases upto,
{
    if at < upto - 1 {
        a_list_nests_each(items, upto - 1, at);
    }
}

/// Each item stands at its own place in what the items print as.
proof fn items_hold_their_places(items: Seq<Read>, upto: int, k: int)
    requires
        0 <= k < upto <= items.len(),
        all_terms(items, items.len() as int),
    ensures
        ({
            let first_place: int = if k == 0 { 0 } else { printed_items(items, k).len() as int + 1 };
            let whole = printed_items(items, upto);
            &&& first_place + printed(items[k]).len() <= whole.len()
            &&& forall|i: int| 0 <= i < printed(items[k]).len() ==> #[trigger] printed(items[k])[i] == whole[first_place + i]
            &&& k > 0 ==> whole[printed_items(items, k).len() as int] == b' '
            &&& k + 1 < upto ==> first_place + printed(items[k]).len() < whole.len() && whole[first_place + printed(items[k]).len()] == b' '
            &&& printed_items(items, k + 1).len() == first_place + printed(items[k]).len()
        }),
    decreases upto,
{
    let first_place: int = if k == 0 { 0 } else { printed_items(items, k).len() as int + 1 };
    if k == upto - 1 {
        if k == 0 {
            assert(printed_items(items, 1) == printed(items[0]));
        } else {
            let before = printed_items(items, k);
            let item = printed(items[k]);
            assert(printed_items(items, upto) == before + seq![b' '] + item);
            assert forall|i: int| 0 <= i < item.len() implies #[trigger] item[i] == printed_items(items, upto)[first_place + i] by {
                assert((before + seq![b' '] + item)[before.len() + 1 + i] == item[i]);
            }
            assert((before + seq![b' '] + item)[before.len() as int] == b' ');
        }
    } else {
        items_hold_their_places(items, upto - 1, k);
        let before = printed_items(items, upto - 1);
        let item = printed(items[k]);
        assert(upto >= 2);
        assert(printed_items(items, upto) == before + seq![b' '] + printed(items[upto - 1]));
        assert forall|i: int| 0 <= i < item.len() implies #[trigger] item[i] == printed_items(items, upto)[first_place + i] by {
            assert(before[first_place + i] == (before + seq![b' '] + printed(items[upto - 1]))[first_place + i]);
        }
        if k > 0 {
            assert(before[printed_items(items, k).len() as int] == (before + seq![b' '] + printed(items[upto - 1]))[printed_items(items, k).len() as int]);
        }
        if k + 1 < upto - 1 {
            assert(before[first_place + item.len()] == (before + seq![b' '] + printed(items[upto - 1]))[first_place + item.len()]);
        } else {
            assert(first_place + item.len() == before.len()) by {
                assert(k + 1 == upto - 1);
            }
            assert((before + seq![b' '] + printed(items[upto - 1]))[before.len() as int] == b' ');
        }
    }
}

/// A term the reader finds at this place reads as itself, and ends where its bytes do.
pub proof fn read_back_at(b: Seq<u8>, at: int, read: Read, left: nat)
    requires
        is_term(read),
        nesting(read) <= left,
        holds_at(b, at, printed(read)),
        read is Word ==> at + printed(read).len() == b.len() || ends_word(b, at + printed(read).len()),
    ensures
        one_at(b, at, left) == Some((read, at + printed(read).len())),
    decreases read, 0int,
{
    match read {
        Read::Word(w) => {
            a_word_ends_where_it_ends(b, at, w, 0);
            assert(b[at] == w[0]);
            assert(symbol_byte(w[0]));
            assert(b.subrange(at, at + w.len()) =~= w) by {
                assert forall|i: int| 0 <= i < w.len() implies #[trigger] b.subrange(at, at + w.len())[i] == w[i] by {
                    assert(b[at + i] == w[i]);
                }
            }
        },
        Read::Quoted(_) => {},
        Read::List(items) => {
            let n = items.len() as int;
            let inner = printed_items(items, n);
            assert(printed(read) == seq![b'('] + inner + seq![b')']);
            assert(printed(read)[0] == b'(');
            assert(b[at] == printed(read)[0]);
            assert(nesting(read) == most_nested(items, n) + 1);
            assert(left >= 1);
            assert forall|i: int| 0 <= i < (inner + seq![b')']).len() implies #[trigger] (inner + seq![b')'])[i] == b[at + 1 + i] by {
                assert((inner + seq![b')'])[i] == printed(read)[i + 1]);
                assert(printed(read)[i + 1] == b[at + (i + 1)]);
            }
            assert(holds_at(b, at + 1, inner + seq![b')']));
            items_read_back(b, at + 1, items, 0, (left - 1) as nat);
            assert(printed_items(items, 0).len() == 0);
            assert(items.subrange(0, n) =~= items);
            assert(printed(read).len() == inner.len() + 2);
        },
    }
}

/// A term's own text, alone, reads as that term and nothing is left.
pub proof fn printed_reads_back(read: Read, left: nat)
    requires
        is_term(read),
        nesting(read) <= left,
    ensures
        one_at(printed(read), 0, left) == Some((read, printed(read).len() as int)),
{
    let b = printed(read);
    assert forall|i: int| 0 <= i < b.len() implies #[trigger] b[i] == b[0 + i] by {}
    read_back_at(b, 0, read, left);
}

/// Two terms that print as one text are one term.
pub proof fn printing_says_which(one: Read, other: Read)
    requires
        is_term(one),
        is_term(other),
        printed(one) == printed(other),
    ensures
        one == other,
{
    let left = if nesting(one) < nesting(other) { nesting(other) } else { nesting(one) };
    printed_reads_back(one, left);
    printed_reads_back(other, left);
}

/// Two terms written as one text are one term.
pub proof fn writing_says_which(one: Read, other: Read)
    requires
        is_term(one),
        is_term(other),
        read_written(one) == read_written(other),
    ensures
        one == other,
{
    written_is_printed(one);
    written_is_printed(other);
    printing_says_which(one, other);
}

// ---- what it means ----
//
// Lean's `Checker.eval` is what a term means, over a model, and `denote` is that, over what the reader read. A name of the
// question is the model's: a constructor's or a selector's too, whose meaning a model holds to by what it is a model of.

/// A value in a model.
pub ghost enum Val {
    Truth(bool),
    Number(int),
    /// An element of a declared sort.
    Element(Seq<char>, int),
    /// A datatype's value: its constructor, and its fields.
    Data(Seq<char>, Seq<Val>),
}

/// What a model says of what a question declares.
pub ghost struct Model {
    /// What each declared function or constant gives on these values.
    pub call: spec_fn(Seq<char>, Seq<Val>) -> Val,
    /// Whether this value is one of a sort's, by the sort's name: what a binder ranges over.
    pub has: spec_fn(Seq<char>, Val) -> bool,
}

/// Is this value true? Anything but `true` isn't, as Lean's `asBool` has it.
pub open spec fn is_true(value: Val) -> bool {
    value == Val::Truth(true)
}

/// The number this value is, or nothing, as Lean's `asInt` has it.
pub open spec fn number_in(value: Val) -> int {
    match value {
        Val::Number(number) => number,
        _ => 0,
    }
}

/// The value of a number word: digits, with a `-` before them at most.
pub open spec fn value_of_number(w: Seq<u8>) -> int {
    let from: int = if w.len() > 0 && w[0] == b'-' { 1 } else { 0 };
    let digits = crate::checker::text::digits_value(w, from, w.len() as int);
    if from == 1 { -digits } else { digits }
}

/// What these binders, up to this place, bind a word to: the innermost hides those above it.
pub open spec fn bound_to(scope: Seq<(Seq<char>, Val)>, word: Seq<char>, upto: int) -> Option<Val>
    decreases upto,
{
    if upto <= 0 {
        None
    } else if scope[upto - 1].0 == word {
        Some(scope[upto - 1].1)
    } else {
        bound_to(scope, word, upto - 1)
    }
}

/// What a word means: `true`, `false`, a number, then what a binder binds it to, then the constant it names. That is
/// `word_says`'s order, in `checker/text.rs`.
pub open spec fn word_means(m: Model, scope: Seq<(Seq<char>, Val)>, w: Seq<u8>) -> Val {
    let text = decode_utf8(w);
    if text == "true"@ {
        Val::Truth(true)
    } else if text == "false"@ {
        Val::Truth(false)
    } else if number_word(w) {
        Val::Number(value_of_number(w))
    } else {
        match bound_to(scope, text, scope.len() as int) {
            Some(value) => value,
            None => (m.call)(text, Seq::empty()),
        }
    }
}

/// Are all of these true?
pub open spec fn all_true(values: Seq<Val>) -> bool {
    forall|at: int| 0 <= at < values.len() ==> is_true(#[trigger] values[at])
}

/// Is one of these true?
pub open spec fn one_true(values: Seq<Val>) -> bool {
    exists|at: int| 0 <= at < values.len() && is_true(#[trigger] values[at])
}

/// The sum of these numbers.
pub open spec fn sum_of(values: Seq<Val>) -> int
    decreases values.len(),
{
    if values.len() == 0 { 0 } else { sum_of(values.drop_last()) + number_in(values.last()) }
}

/// The product of these numbers.
pub open spec fn product_of(values: Seq<Val>) -> int
    decreases values.len(),
{
    if values.len() == 0 { 1 } else { product_of(values.drop_last()) * number_in(values.last()) }
}

/// Do these differ, each from each?
pub open spec fn all_differ(values: Seq<Val>) -> bool {
    forall|one: int, other: int| 0 <= one < other < values.len() ==> #[trigger] values[one] != #[trigger] values[other]
}

/// What a call of this word means on these values, as Lean's `Head.meaning` has it.
pub open spec fn call_means(m: Model, head: Seq<char>, values: Seq<Val>) -> Val {
    if head == "not"@ && values.len() == 1 {
        Val::Truth(!is_true(values[0]))
    } else if head == "and"@ {
        Val::Truth(all_true(values))
    } else if head == "or"@ {
        Val::Truth(one_true(values))
    } else if head == "=>"@ && values.len() == 2 {
        Val::Truth(!is_true(values[0]) || is_true(values[1]))
    } else if head == "="@ && values.len() == 2 {
        Val::Truth(values[0] == values[1])
    } else if head == "distinct"@ {
        Val::Truth(all_differ(values))
    } else if head == "ite"@ && values.len() == 3 {
        if is_true(values[0]) { values[1] } else { values[2] }
    } else if head == "+"@ {
        Val::Number(sum_of(values))
    } else if head == "-"@ && values.len() == 2 {
        Val::Number(number_in(values[0]) - number_in(values[1]))
    } else if head == "-"@ && values.len() == 1 {
        Val::Number(-number_in(values[0]))
    } else if head == "*"@ {
        Val::Number(product_of(values))
    } else if head == "<"@ && values.len() == 2 {
        Val::Truth(number_in(values[0]) < number_in(values[1]))
    } else if head == "<="@ && values.len() == 2 {
        Val::Truth(number_in(values[0]) <= number_in(values[1]))
    } else if head == ">"@ && values.len() == 2 {
        Val::Truth(number_in(values[0]) > number_in(values[1]))
    } else if head == ">="@ && values.len() == 2 {
        Val::Truth(number_in(values[0]) >= number_in(values[1]))
    } else {
        (m.call)(head, values)
    }
}

/// These values for these bindings: one for each, and each of the sort its binding names.
pub open spec fn values_fit(m: Model, bindings: Seq<Read>, values: Seq<Val>) -> bool {
    &&& values.len() == bindings.len()
    &&& forall|at: int| 0 <= at < bindings.len() ==> (m.has)(text_of_word(#[trigger] bindings[at]->List_0[1]), values[at])
}

/// What these bindings bind each name to, given these values.
pub open spec fn bound_by(bindings: Seq<Read>, values: Seq<Val>) -> Seq<(Seq<char>, Val)> {
    Seq::new(bindings.len(), |at: int| (text_of_word(bindings[at]->List_0[0]), values[at]))
}

/// What a term's tree means, in a model, under these binders.
pub open spec fn denote(m: Model, scope: Seq<(Seq<char>, Val)>, read: Read) -> Val
    decreases read, 0int,
{
    match read {
        Read::Word(w) => word_means(m, scope, w),
        Read::Quoted(_) => Val::Truth(false),
        Read::List(items) => {
            if items.len() == 3 && says(items[0], "forall"@) && items[1] is List {
                Val::Truth(holds_of_every(m, scope, items[1]->List_0, items[2]))
            } else if items.len() == 3 && says(items[0], "exists"@) && items[1] is List {
                Val::Truth(holds_of_some(m, scope, items[1]->List_0, items[2]))
            } else if items.len() == 2 && items[0] is List {
                let head = items[0]->List_0;
                if is_a_tester(head) {
                    match denote(m, scope, items[1]) {
                        Val::Data(constructor, _) => Val::Truth(constructor == text_of_word(head[2])),
                        _ => Val::Truth(false),
                    }
                } else {
                    Val::Truth(false)
                }
            } else if items.len() >= 1 && items[0] is Word {
                call_means(m, text_of_word(items[0]), denote_list(m, scope, items, 1))
            } else {
                Val::Truth(false)
            }
        },
    }
}

/// This body holds under these bindings, whatever values fit them.
pub open spec fn holds_of_every(m: Model, scope: Seq<(Seq<char>, Val)>, bindings: Seq<Read>, body: Read) -> bool
    decreases body, 1int,
{
    forall|values: Seq<Val>| #[trigger] values_fit(m, bindings, values)
        ==> is_true(denote(m, scope + bound_by(bindings, values), body))
}

/// This body holds under these bindings, for some values that fit them.
pub open spec fn holds_of_some(m: Model, scope: Seq<(Seq<char>, Val)>, bindings: Seq<Read>, body: Read) -> bool
    decreases body, 1int,
{
    exists|values: Seq<Val>| #[trigger] values_fit(m, bindings, values)
        && is_true(denote(m, scope + bound_by(bindings, values), body))
}

/// What these mean, from this place on.
pub open spec fn denote_list(m: Model, scope: Seq<(Seq<char>, Val)>, items: Seq<Read>, from: int) -> Seq<Val>
    decreases items, items.len() - from,
{
    if from < 0 || from >= items.len() {
        Seq::empty()
    } else {
        seq![denote(m, scope, items[from])] + denote_list(m, scope, items, from + 1)
    }
}

/// How many that gives, and which each is.
pub proof fn denote_list_says(m: Model, scope: Seq<(Seq<char>, Val)>, items: Seq<Read>, from: int)
    requires
        0 <= from <= items.len(),
    ensures
        denote_list(m, scope, items, from).len() == items.len() - from,
        forall|at: int| from <= at < items.len()
            ==> #[trigger] denote_list(m, scope, items, from)[at - from] == denote(m, scope, items[at]),
    decreases items.len() - from,
{
    if from < items.len() {
        denote_list_says(m, scope, items, from + 1);
        let rest = denote_list(m, scope, items, from + 1);
        assert forall|at: int| from <= at < items.len()
            implies #[trigger] denote_list(m, scope, items, from)[at - from] == denote(m, scope, items[at]) by {
            if at > from {
                assert((seq![denote(m, scope, items[from])] + rest)[at - from] == rest[at - (from + 1)]);
            }
        }
    }
}

// ---- what a text means ----

/// Text that reads as one term this crate writes.
pub open spec fn is_term_text(text: Seq<char>) -> bool {
    exists|read: Read| is_term(read) && read_written(read) == text
}

/// The term this text reads as.
pub open spec fn tree_of(text: Seq<char>) -> Read {
    choose|read: Read| is_term(read) && read_written(read) == text
}

/// A term's text says that term.
pub proof fn a_terms_text_says_it(read: Read)
    requires
        is_term(read),
    ensures
        is_term_text(read_written(read)),
        tree_of(read_written(read)) == read,
{
    assert(is_term(read) && read_written(read) == read_written(read));
    let found = tree_of(read_written(read));
    writing_says_which(found, read);
}

/// What this text means, in a model, under these binders.
pub open spec fn means(m: Model, scope: Seq<(Seq<char>, Val)>, text: Seq<char>) -> Val {
    denote(m, scope, tree_of(text))
}

/// Is this text true, in a model, under these binders?
pub open spec fn holds(m: Model, scope: Seq<(Seq<char>, Val)>, text: Seq<char>) -> bool {
    is_true(means(m, scope, text))
}

/// A word, as a tree.
pub open spec fn word_of(text: Seq<char>) -> Read {
    Read::Word(encode_utf8(text))
}

/// A word's text is the text it was made of.
pub proof fn a_word_says_what_it_was_made_of(text: Seq<char>)
    ensures
        decode_utf8(encode_utf8(text)) == text,
        text_of_word(word_of(text)) == text,
        read_written(word_of(text)) == text,
        says(word_of(text), text),
{
    encode_utf8_decode_utf8(text);
}

// ---- a call, as text and as a tree ----

/// What a word is made of, in characters.
pub open spec fn symbol_char(c: char) -> bool {
    (c as u32) < 0x80 && symbol_byte(c as u8)
}

/// Text that makes a word.
pub open spec fn symbol_text(text: Seq<char>) -> bool {
    text.len() > 0 && forall|at: int| 0 <= at < text.len() ==> symbol_char(#[trigger] text[at])
}

/// Such text makes a word this crate writes.
pub proof fn a_symbol_text_fits(text: Seq<char>)
    requires
        symbol_text(text),
    ensures
        word_fits(encode_utf8(text)),
        is_term(word_of(text)),
{
    assert forall|at: int| 0 <= at < text.len() implies '\0' <= #[trigger] text[at] <= '\u{7f}' by {
        assert(symbol_char(text[at]));
    }
    assert(is_ascii_chars(text));
    is_ascii_chars_encode_utf8(text);
    assert forall|at: int| 0 <= at < encode_utf8(text).len() implies symbol_byte(#[trigger] encode_utf8(text)[at]) by {
        assert(text[at] as u8 == encode_utf8(text)[at]);
        assert(symbol_char(text[at]));
    }
}

/// A word's text is made of what makes a word.
pub proof fn a_words_text_is_symbols(w: Seq<u8>)
    requires
        word_fits(w),
    ensures
        symbol_text(decode_utf8(w)),
    decreases w.len(),
{
    reveal_with_fuel(decode_utf8, 1);
    a_word_is_valid(w);
    decode_utf8_encode_utf8(w);
    let text = decode_utf8(w);
    assert forall|at: int| 0 <= at < text.len() implies '\0' <= #[trigger] text[at] <= '\u{7f}' by {
        ascii_text_of_ascii_bytes(w, at);
    }
    assert(is_ascii_chars(text));
    is_ascii_chars_encode_utf8(text);
    assert forall|at: int| 0 <= at < text.len() implies symbol_char(#[trigger] text[at]) by {
        assert(text[at] as u8 == encode_utf8(text)[at]);
        assert(symbol_byte(w[at]));
        assert('\0' <= text[at] <= '\u{7f}') by { ascii_text_of_ascii_bytes(w, at); }
    }
    assert(text.len() > 0) by {
        if text.len() == 0 {
            assert(encode_utf8(text).len() == 0);
        }
    }
}

/// Each character of text decoded from a word's bytes is one of those bytes.
proof fn ascii_text_of_ascii_bytes(w: Seq<u8>, at: int)
    requires
        word_fits(w),
        0 <= at < decode_utf8(w).len(),
    ensures
        '\0' <= decode_utf8(w)[at] <= '\u{7f}',
    decreases w.len(),
{
    reveal_with_fuel(valid_utf8, 1);
    a_word_is_valid(w);
    let first = decode_first_scalar(w);
    assert(symbol_byte(w[0]));
    assert(is_leading_byte_width_1(w[0]));
    let byte = w[0];
    assert(first == byte as u32 & 0x7f);
    assert((byte as u32 & 0x7f) <= 0x7f) by (bit_vector);
    let rest = pop_first_scalar(w);
    assert(rest =~= w.subrange(1, w.len() as int));
    if at > 0 && rest.len() > 0 {
        assert forall|i: int| 0 <= i < rest.len() implies symbol_byte(#[trigger] rest[i]) by {
            assert(rest[i] == w[i + 1]);
        }
        assert(decode_utf8(w)[at] == decode_utf8(rest)[at - 1]);
        ascii_text_of_ascii_bytes(rest, at - 1);
    }
}

/// A call of this word on these terms.
pub open spec fn call_tree(head: Seq<char>, args: Seq<Read>) -> Read {
    Read::List(seq![word_of(head)] + args)
}

/// The text of each of these.
pub open spec fn written_each(reads: Seq<Read>) -> Seq<Seq<char>> {
    reads.map_values(|read: Read| read_written(read))
}

/// The tree of each of these.
pub open spec fn trees_of(texts: Seq<Seq<char>>) -> Seq<Read> {
    texts.map_values(|text: Seq<char>| tree_of(text))
}

/// Each of these reads as a term.
pub open spec fn all_term_texts(texts: Seq<Seq<char>>) -> bool {
    forall|at: int| 0 <= at < texts.len() ==> is_term_text(#[trigger] texts[at])
}

/// What the items of a call are written as, past its word.
proof fn call_items_written(head: Seq<char>, args: Seq<Read>, count: int)
    requires
        0 <= count <= args.len(),
    ensures
        count >= 1 ==> reads_written(seq![word_of(head)] + args, count + 1)
            == head + seq![' '] + spaced(written_each(args.take(count))),
        count == 0 ==> reads_written(seq![word_of(head)] + args, 1) == head,
    decreases count,
{
    let items = seq![word_of(head)] + args;
    a_word_says_what_it_was_made_of(head);
    assert(items[0] == word_of(head));
    if count == 0 {
    } else {
        call_items_written(head, args, count - 1);
        assert(items[count] == args[count - 1]);
        let these = written_each(args.take(count));
        assert(these.len() == count);
        assert(these.drop_last() =~= written_each(args.take(count - 1)));
        assert(these.last() == read_written(args[count - 1]));
        if count == 1 {
            assert(spaced(these) == these[0]);
            assert(reads_written(items, 2) == reads_written(items, 1) + seq![' '] + read_written(items[1]));
        } else {
            assert(spaced(these) == spaced(these.drop_last()) + seq![' '] + these.last());
            assert(reads_written(items, count + 1) == reads_written(items, count) + seq![' '] + read_written(items[count]));
            assert(head + seq![' '] + spaced(written_each(args.take(count - 1))) + seq![' '] + these.last()
                =~= head + seq![' '] + (spaced(written_each(args.take(count - 1))) + seq![' '] + these.last()));
        }
    }
}

/// What a call is written as.
pub proof fn a_call_is_written(head: Seq<char>, args: Seq<Read>)
    requires
        args.len() >= 1,
    ensures
        read_written(call_tree(head, args)) == seq!['('] + head + seq![' '] + spaced(written_each(args)) + seq![')'],
{
    let items = seq![word_of(head)] + args;
    call_items_written(head, args, args.len() as int);
    assert(args.take(args.len() as int) =~= args);
    assert(items.len() == args.len() + 1);
    assert(seq!['('] + (head + seq![' '] + spaced(written_each(args))) + seq![')']
        =~= seq!['('] + head + seq![' '] + spaced(written_each(args)) + seq![')']);
}

/// A call of a word on terms is a term, if a `not` holds one.
pub proof fn a_call_is_a_term(head: Seq<char>, args: Seq<Read>)
    requires
        symbol_text(head),
        args.len() >= 1,
        forall|at: int| 0 <= at < args.len() ==> is_term(#[trigger] args[at]),
        head == "not"@ ==> args.len() == 1,
    ensures
        is_term(call_tree(head, args)),
{
    a_symbol_text_fits(head);
    a_word_says_what_it_was_made_of(head);
    let items = seq![word_of(head)] + args;
    assert forall|at: int| 0 <= at < items.len() implies is_term(#[trigger] items[at]) by {
        if at > 0 {
            assert(items[at] == args[at - 1]);
        }
    }
    all_terms_from_each(items, items.len() as int);
}

/// What a call means: what its word means on what its terms mean. No quantifier is called so.
pub proof fn a_call_means(m: Model, scope: Seq<(Seq<char>, Val)>, head: Seq<char>, args: Seq<Read>)
    requires
        head != "forall"@,
        head != "exists"@,
    ensures
        denote(m, scope, call_tree(head, args)) == call_means(m, head, denote_each(m, scope, args)),
{
    a_word_says_what_it_was_made_of(head);
    let items = seq![word_of(head)] + args;
    denote_list_says(m, scope, items, 1);
    let values = denote_list(m, scope, items, 1);
    assert(values =~= denote_each(m, scope, args)) by {
        assert forall|at: int| 0 <= at < values.len() implies values[at] == denote_each(m, scope, args)[at] by {
            assert(items[at + 1] == args[at]);
            assert(values[(at + 1) - 1] == denote(m, scope, items[at + 1]));
        }
    }
}

/// What each of these means.
pub open spec fn denote_each(m: Model, scope: Seq<(Seq<char>, Val)>, reads: Seq<Read>) -> Seq<Val> {
    reads.map_values(|read: Read| denote(m, scope, read))
}

/// The text of these trees is these texts, and their trees are these trees.
proof fn trees_say_their_texts(texts: Seq<Seq<char>>)
    requires
        all_term_texts(texts),
    ensures
        written_each(trees_of(texts)) == texts,
        forall|at: int| 0 <= at < texts.len() ==> is_term(#[trigger] trees_of(texts)[at]),
{
    assert forall|at: int| 0 <= at < texts.len() implies is_term(#[trigger] trees_of(texts)[at])
        && read_written(trees_of(texts)[at]) == texts[at] by {
        assert(is_term_text(texts[at]));
    }
    assert(written_each(trees_of(texts)) =~= texts);
}

/// The text of a call of these texts is a term, and it means what the call means on what they mean.
pub proof fn a_call_of_texts_means(m: Model, scope: Seq<(Seq<char>, Val)>, head: Seq<char>, texts: Seq<Seq<char>>)
    requires
        symbol_text(head),
        texts.len() >= 1,
        all_term_texts(texts),
        head == "not"@ ==> texts.len() == 1,
        head != "forall"@,
        head != "exists"@,
    ensures
        is_term_text(call_text(head, texts)),
        tree_of(call_text(head, texts)) == call_tree(head, trees_of(texts)),
        means(m, scope, call_text(head, texts)) == call_means(m, head, means_each(m, scope, texts)),
{
    trees_say_their_texts(texts);
    let trees = trees_of(texts);
    a_call_is_a_term(head, trees);
    a_call_is_written(head, trees);
    a_terms_text_says_it(call_tree(head, trees));
    a_call_means(m, scope, head, trees);
    assert(denote_each(m, scope, trees) =~= means_each(m, scope, texts));
}

/// The text of a call.
pub open spec fn call_text(head: Seq<char>, texts: Seq<Seq<char>>) -> Seq<char> {
    seq!['('] + head + seq![' '] + spaced(texts) + seq![')']
}

/// What each of these texts means.
pub open spec fn means_each(m: Model, scope: Seq<(Seq<char>, Val)>, texts: Seq<Seq<char>>) -> Seq<Val> {
    texts.map_values(|text: Seq<char>| means(m, scope, text))
}

// ---- what each of the truth functions means ----

/// `true` and `false` are terms, and mean what they say.
pub proof fn truth_words_mean(m: Model, scope: Seq<(Seq<char>, Val)>)
    ensures
        is_term_text("true"@),
        is_term_text("false"@),
        tree_of("true"@) == word_of("true"@),
        tree_of("false"@) == word_of("false"@),
        means(m, scope, "true"@) == Val::Truth(true),
        means(m, scope, "false"@) == Val::Truth(false),
{
    reveal_strlit("true");
    reveal_strlit("false");
    assert(symbol_text("true"@));
    assert(symbol_text("false"@));
    a_symbol_text_fits("true"@);
    a_symbol_text_fits("false"@);
    a_word_says_what_it_was_made_of("true"@);
    a_word_says_what_it_was_made_of("false"@);
    a_terms_text_says_it(word_of("true"@));
    a_terms_text_says_it(word_of("false"@));
}

/// The words of the truth functions are words, and none is a quantifier.
pub proof fn operator_words_fit()
    ensures
        symbol_text("not"@), symbol_text("and"@), symbol_text("or"@), symbol_text("ite"@), symbol_text("="@),
        "not"@ != "forall"@, "not"@ != "exists"@,
        "and"@ != "forall"@, "and"@ != "exists"@, "and"@ != "not"@,
        "or"@ != "forall"@, "or"@ != "exists"@, "or"@ != "not"@, "or"@ != "and"@,
        "ite"@ != "forall"@, "ite"@ != "exists"@, "ite"@ != "not"@, "ite"@ != "and"@, "ite"@ != "or"@, "ite"@ != "=>"@, "ite"@ != "="@, "ite"@ != "distinct"@,
        "="@ != "forall"@, "="@ != "exists"@, "="@ != "not"@, "="@ != "and"@, "="@ != "or"@, "="@ != "=>"@,
{
    reveal_strlit("not");
    reveal_strlit("and");
    reveal_strlit("or");
    reveal_strlit("ite");
    reveal_strlit("=");
    reveal_strlit("=>");
    reveal_strlit("forall");
    reveal_strlit("exists");
    reveal_strlit("distinct");
    assert("not"@.len() == 3);
    assert("and"@.len() == 3);
    assert("or"@.len() == 2);
    assert("ite"@.len() == 3);
    assert("="@.len() == 1);
    assert("=>"@.len() == 2);
    assert("forall"@.len() == 6);
    assert("exists"@.len() == 6);
    assert("distinct"@.len() == 8);
    assert("not"@[0] == 'n');
    assert("and"@[0] == 'a');
    assert("or"@[0] == 'o');
    assert("ite"@[0] == 'i');
    assert(symbol_text("not"@));
    assert(symbol_text("and"@));
    assert(symbol_text("or"@));
    assert(symbol_text("ite"@));
    assert(symbol_text("="@));
}

/// A list's text starts with its first item's, and a space or the list's end follows it.
proof fn items_start_with_the_first(items: Seq<Read>, upto: int)
    requires
        1 <= upto <= items.len(),
    ensures
        read_written(items[0]).len() <= reads_written(items, upto).len(),
        reads_written(items, upto).subrange(0, read_written(items[0]).len() as int) == read_written(items[0]),
        upto > 1 ==> reads_written(items, upto).len() > read_written(items[0]).len()
            && reads_written(items, upto)[read_written(items[0]).len() as int] == ' ',
    decreases upto,
{
    let first = read_written(items[0]);
    if upto == 1 {
        assert(first.subrange(0, first.len() as int) =~= first);
    } else {
        items_start_with_the_first(items, upto - 1);
        let before = reads_written(items, upto - 1);
        let whole = before + seq![' '] + read_written(items[upto - 1]);
        assert(whole.subrange(0, first.len() as int) =~= before.subrange(0, first.len() as int));
        if upto == 2 {
            assert(before == first);
            assert(whole[first.len() as int] == ' ');
        } else {
            assert(whole[first.len() as int] == before[first.len() as int]);
        }
    }
}

/// A term's text starts with what no blank starts with, and a word's holds no space or bracket.
proof fn a_terms_text_starts(read: Read)
    requires
        is_term(read),
    ensures
        read_written(read).len() > 0,
        read is Word ==> symbol_text(read_written(read)),
        read is List ==> read_written(read)[0] == '(',
{
    match read {
        Read::Word(w) => {
            a_words_text_is_symbols(w);
        },
        Read::Quoted(_) => {},
        Read::List(items) => {
            assert(read_written(read) == seq!['('] + reads_written(items, items.len() as int) + seq![')']);
        },
    }
}

/// What makes a word is no bracket and no space.
proof fn a_symbol_is_no_mark(c: char)
    requires
        symbol_char(c),
    ensures
        c != '(',
        c != ')',
        c != ' ',
{
}

/// Text that opens as a `not` opens one: a term whose text says so is a `not` of one term.
pub proof fn under_not_is_a_not(read: Read)
    requires
        is_term(read),
        under_not(read_written(read)),
    ensures
        read is List,
        read->List_0.len() == 2,
        says(read->List_0[0], "not"@),
        is_term(read->List_0[1]),
        what_is_under_not(read_written(read)) == read_written(read->List_0[1]),
{
    reveal_strlit("(not ");
    reveal_strlit("not");
    let text = read_written(read);
    assert("(not "@.len() == 5);
    assert(text.subrange(0, 5) == "(not "@);
    assert(text[0] == text.subrange(0, 5)[0]);
    assert(text[0] == '(');
    a_terms_text_starts(read);
    if read is Word {
        assert(symbol_char(text[0]));
    }
    let items = read->List_0;
    let n = items.len() as int;
    let inner = reads_written(items, n);
    assert(text == seq!['('] + inner + seq![')']);
    all_terms_each(items, n, 0);
    a_terms_text_starts(items[0]);
    items_start_with_the_first(items, n);
    let first = read_written(items[0]);
    assert(first.subrange(0, first.len() as int) == first);
    assert forall|at: int| 0 <= at < first.len() implies first[at] == text[at + 1] by {
        assert(inner.subrange(0, first.len() as int)[at] == inner[at]);
        assert(text[at + 1] == inner[at]);
    }
    assert(text[1] == text.subrange(0, 5)[1]);
    assert(text[2] == text.subrange(0, 5)[2]);
    assert(text[3] == text.subrange(0, 5)[3]);
    assert(text[4] == text.subrange(0, 5)[4]);
    assert(text[1] == 'n');
    assert(text[2] == 'o');
    assert(text[3] == 't');
    assert(text[4] == ' ');
    if items[0] is List {
        assert(first[0] == '(');
        assert(first[0] == text[1]);
    }
    assert(symbol_text(first));
    if first.len() >= 4 {
        assert(symbol_char(first[3]));
        assert(first[3] == text[4]);
    }
    // Past the first item is a space or the list's end, and `not ` holds neither there.
    if first.len() < 3 {
        let past = first.len() as int;
        if n > 1 {
            assert(inner[past] == ' ');
            assert(text[past + 1] == inner[past]);
        } else {
            assert(inner == first);
            assert(text[past + 1] == ')');
        }
    }
    assert(first.len() == 3);
    assert(first =~= "not"@) by {
        assert(first[0] == text[1]);
        assert(first[1] == text[2]);
        assert(first[2] == text[3]);
    }
    assert(says(items[0], "not"@));
    assert(n == 2);
    all_terms_each(items, n, 1);
    assert(inner == reads_written(items, 1) + seq![' '] + read_written(items[1]));
    assert(reads_written(items, 1) == first);
    let held = read_written(items[1]);
    assert(text =~= seq!['('] + (first + seq![' '] + held) + seq![')']);
    assert(what_is_under_not(text) =~= held) by {
        assert(text.len() == held.len() + 6);
        assert forall|at: int| 0 <= at < held.len() implies what_is_under_not(text)[at] == held[at] by {
            assert(what_is_under_not(text)[at] == text[at + 5]);
        }
    }
}

/// What the text of a `not` means.
pub proof fn not_means(m: Model, scope: Seq<(Seq<char>, Val)>, one: Seq<char>)
    requires
        is_term_text(one),
    ensures
        is_term_text(not_of(one)),
        holds(m, scope, not_of(one)) == !holds(m, scope, one),
{
    truth_words_mean(m, scope);
    operator_words_fit();
    let read = tree_of(one);
    if one == "true"@ || one == "false"@ {
    } else if under_not(one) {
        under_not_is_a_not(read);
        let items = read->List_0;
        let held = items[1];
        a_terms_text_says_it(held);
        assert(not_of(one) == read_written(held));
        // A `not` means no other thing: it is one word and one term.
        denote_list_says(m, scope, items, 1);
        let values = denote_list(m, scope, items, 1);
        assert(values.len() == 1);
        assert(values[1 - 1] == denote(m, scope, items[1]));
        assert(text_of_word(items[0]) == "not"@);
        assert(denote(m, scope, read) == call_means(m, "not"@, values));
        assert(call_means(m, "not"@, values) == Val::Truth(!is_true(values[0])));
    } else {
        let texts = seq![one];
        assert(all_term_texts(texts)) by {
            assert forall|at: int| 0 <= at < texts.len() implies is_term_text(#[trigger] texts[at]) by {
                assert(texts[at] == one);
            }
        }
        a_call_of_texts_means(m, scope, "not"@, texts);
        assert(spaced(texts) == one);
        reveal_strlit("(not ");
        reveal_strlit(")");
        reveal_strlit("not");
        assert(not_of(one) =~= call_text("not"@, texts));
        let values = means_each(m, scope, texts);
        assert(values[0] == means(m, scope, one));
    }
}

/// What is kept of these holds what they hold: each is one of them, and each of them is kept or the identity.
proof fn kept_says(items: Seq<Seq<char>>, identity: Seq<char>, upto: int)
    requires
        0 <= upto <= items.len(),
    ensures
        forall|at: int| 0 <= at < kept_of(items, identity, upto).len()
            ==> items.take(upto).contains(#[trigger] kept_of(items, identity, upto)[at]),
        forall|at: int| 0 <= at < upto
            ==> #[trigger] items[at] == identity || kept_of(items, identity, upto).contains(items[at]),
    decreases upto,
{
    if upto > 0 {
        kept_says(items, identity, upto - 1);
        let before = kept_of(items, identity, upto - 1);
        let kept = kept_of(items, identity, upto);
        let item = items[upto - 1];
        assert forall|at: int| 0 <= at < kept.len() implies items.take(upto).contains(#[trigger] kept[at]) by {
            if at < before.len() {
                assert(before[at] == kept[at]);
                assert(items.take(upto - 1).contains(before[at]));
                assert(exists|place: int| 0 <= place < upto - 1 && #[trigger] items.take(upto - 1)[place] == before[at]);
                let place = choose|place: int| 0 <= place < upto - 1 && #[trigger] items.take(upto - 1)[place] == before[at];
                assert(items.take(upto)[place] == kept[at]);
            } else {
                assert(kept[at] == item);
                assert(items.take(upto)[upto - 1] == item);
            }
        }
        assert forall|at: int| 0 <= at < upto implies #[trigger] items[at] == identity || kept.contains(items[at]) by {
            if at < upto - 1 {
                if items[at] != identity {
                    assert(before.contains(items[at]));
                    let place = choose|place: int| 0 <= place < before.len() && before[place] == items[at];
                    assert(kept[place] == items[at]);
                }
            } else if item != identity && !before.contains(item) {
                assert(kept[before.len() as int] == item);
            }
        }
    }
}

/// What all these are true of, in terms of what's kept of them.
proof fn all_are_means_each(m: Model, scope: Seq<(Seq<char>, Val)>, items: Seq<Seq<char>>)
    requires
        all_term_texts(items),
    ensures
        is_term_text(all_are(items)),
        holds(m, scope, all_are(items)) == (forall|at: int| 0 <= at < items.len() ==> holds(m, scope, #[trigger] items[at])),
{
    truth_words_mean(m, scope);
    operator_words_fit();
    let all = forall|at: int| 0 <= at < items.len() ==> holds(m, scope, #[trigger] items[at]);
    if items.contains("false"@) {
        let place = choose|place: int| 0 <= place < items.len() && items[place] == "false"@;
        assert(!holds(m, scope, items[place]));
        assert(!all);
    } else {
        kept_says(items, "true"@, items.len() as int);
        let kept = kept_of(items, "true"@, items.len() as int);
        assert(items.take(items.len() as int) =~= items);
        assert forall|at: int| 0 <= at < kept.len() implies is_term_text(#[trigger] kept[at]) && (all ==> holds(m, scope, kept[at])) by {
            assert(items.contains(kept[at]));
            let place = choose|place: int| 0 <= place < items.len() && items[place] == kept[at];
            assert(is_term_text(items[place]));
            if all {
                assert(holds(m, scope, items[place]));
            }
        }
        let every_kept = forall|at: int| 0 <= at < kept.len() ==> holds(m, scope, #[trigger] kept[at]);
        assert(every_kept ==> all) by {
            if every_kept {
                assert forall|at: int| 0 <= at < items.len() implies holds(m, scope, #[trigger] items[at]) by {
                    if items[at] != "true"@ {
                        assert(kept.contains(items[at]));
                        let place = choose|place: int| 0 <= place < kept.len() && kept[place] == items[at];
                        assert(holds(m, scope, kept[place]));
                    }
                }
            }
        }
        assert(all ==> every_kept);
        if kept.len() == 0 {
        } else if kept.len() == 1 {
        } else {
            assert(all_term_texts(kept));
            a_call_of_texts_means(m, scope, "and"@, kept);
            let values = means_each(m, scope, kept);
            assert(means(m, scope, call_text("and"@, kept)) == Val::Truth(all_true(values)));
            assert(all_true(values) == every_kept) by {
                if every_kept {
                    assert forall|at: int| 0 <= at < values.len() implies is_true(#[trigger] values[at]) by {
                        assert(values[at] == means(m, scope, kept[at]));
                        assert(holds(m, scope, kept[at]));
                    }
                }
                if all_true(values) {
                    assert forall|at: int| 0 <= at < kept.len() implies holds(m, scope, #[trigger] kept[at]) by {
                        assert(values[at] == means(m, scope, kept[at]));
                        assert(is_true(values[at]));
                    }
                }
            }
        }
    }
}

/// What one of these being true comes to.
proof fn any_is_means_each(m: Model, scope: Seq<(Seq<char>, Val)>, items: Seq<Seq<char>>)
    requires
        all_term_texts(items),
    ensures
        is_term_text(any_is(items)),
        holds(m, scope, any_is(items)) == (exists|at: int| 0 <= at < items.len() && holds(m, scope, #[trigger] items[at])),
{
    truth_words_mean(m, scope);
    operator_words_fit();
    let any = exists|at: int| 0 <= at < items.len() && holds(m, scope, #[trigger] items[at]);
    if items.contains("true"@) {
        let place = choose|place: int| 0 <= place < items.len() && items[place] == "true"@;
        assert(holds(m, scope, items[place]));
        assert(any);
    } else {
        kept_says(items, "false"@, items.len() as int);
        let kept = kept_of(items, "false"@, items.len() as int);
        assert(items.take(items.len() as int) =~= items);
        assert forall|at: int| 0 <= at < kept.len() implies is_term_text(#[trigger] kept[at]) && (holds(m, scope, kept[at]) ==> any) by {
            assert(items.contains(kept[at]));
            let place = choose|place: int| 0 <= place < items.len() && items[place] == kept[at];
            assert(is_term_text(items[place]));
            if holds(m, scope, kept[at]) {
                assert(holds(m, scope, items[place]));
            }
        }
        let one_kept = exists|at: int| 0 <= at < kept.len() && holds(m, scope, #[trigger] kept[at]);
        assert(any ==> one_kept) by {
            if any {
                let at = choose|at: int| 0 <= at < items.len() && holds(m, scope, #[trigger] items[at]);
                assert(items[at] != "false"@);
                assert(kept.contains(items[at]));
                let place = choose|place: int| 0 <= place < kept.len() && kept[place] == items[at];
                assert(holds(m, scope, kept[place]));
            }
        }
        assert(one_kept ==> any);
        if kept.len() == 0 {
        } else if kept.len() == 1 {
            if one_kept {
                let at = choose|at: int| 0 <= at < kept.len() && holds(m, scope, #[trigger] kept[at]);
                assert(at == 0);
            }
            if holds(m, scope, kept[0]) {
                assert(one_kept);
            }
        } else {
            assert(all_term_texts(kept));
            a_call_of_texts_means(m, scope, "or"@, kept);
            let values = means_each(m, scope, kept);
            assert(means(m, scope, call_text("or"@, kept)) == Val::Truth(one_true(values)));
            assert(one_true(values) == one_kept) by {
                if one_kept {
                    let at = choose|at: int| 0 <= at < kept.len() && holds(m, scope, #[trigger] kept[at]);
                    assert(values[at] == means(m, scope, kept[at]));
                    assert(is_true(values[at]));
                }
                if one_true(values) {
                    let at = choose|at: int| 0 <= at < values.len() && is_true(#[trigger] values[at]);
                    assert(values[at] == means(m, scope, kept[at]));
                    assert(holds(m, scope, kept[at]));
                }
            }
        }
    }
}

/// What the text of "if the first, the second" means.
pub proof fn implies_means(m: Model, scope: Seq<(Seq<char>, Val)>, when: Seq<char>, then: Seq<char>)
    requires
        is_term_text(when),
        is_term_text(then),
    ensures
        is_term_text(implies_of(when, then)),
        holds(m, scope, implies_of(when, then)) == (!holds(m, scope, when) || holds(m, scope, then)),
{
    not_means(m, scope, when);
    let items = seq![not_of(when), then];
    assert(all_term_texts(items)) by {
        assert forall|at: int| 0 <= at < items.len() implies is_term_text(#[trigger] items[at]) by {
            if at == 1 {
                assert(items[1] == then);
            } else {
                assert(items[0] == not_of(when));
            }
        }
    }
    any_is_means_each(m, scope, items);
    assert(items[0] == not_of(when));
    assert(items[1] == then);
    if holds(m, scope, not_of(when)) {
        assert(exists|at: int| 0 <= at < items.len() && holds(m, scope, #[trigger] items[at])) by {
            assert(holds(m, scope, items[0]));
        }
    }
    if holds(m, scope, then) {
        assert(exists|at: int| 0 <= at < items.len() && holds(m, scope, #[trigger] items[at])) by {
            assert(holds(m, scope, items[1]));
        }
    }
    if exists|at: int| 0 <= at < items.len() && holds(m, scope, #[trigger] items[at]) {
        let at = choose|at: int| 0 <= at < items.len() && holds(m, scope, #[trigger] items[at]);
        assert(at == 0 || at == 1);
    }
}

/// Two of these are true.
proof fn two_are_means(m: Model, scope: Seq<(Seq<char>, Val)>, one: Seq<char>, two: Seq<char>)
    requires
        is_term_text(one),
        is_term_text(two),
    ensures
        is_term_text(all_are(seq![one, two])),
        holds(m, scope, all_are(seq![one, two])) == (holds(m, scope, one) && holds(m, scope, two)),
{
    let items = seq![one, two];
    assert(all_term_texts(items)) by {
        assert forall|at: int| 0 <= at < items.len() implies is_term_text(#[trigger] items[at]) by {
            assert(at == 0 || at == 1);
        }
    }
    all_are_means_each(m, scope, items);
    assert(items[0] == one);
    assert(items[1] == two);
}

/// One of two is true.
proof fn one_of_two_means(m: Model, scope: Seq<(Seq<char>, Val)>, one: Seq<char>, two: Seq<char>)
    requires
        is_term_text(one),
        is_term_text(two),
    ensures
        is_term_text(any_is(seq![one, two])),
        holds(m, scope, any_is(seq![one, two])) == (holds(m, scope, one) || holds(m, scope, two)),
{
    let items = seq![one, two];
    assert(all_term_texts(items)) by {
        assert forall|at: int| 0 <= at < items.len() implies is_term_text(#[trigger] items[at]) by {
            assert(at == 0 || at == 1);
        }
    }
    any_is_means_each(m, scope, items);
    assert(items[0] == one);
    assert(items[1] == two);
    if holds(m, scope, one) {
        assert(holds(m, scope, items[0]));
    }
    if holds(m, scope, two) {
        assert(holds(m, scope, items[1]));
    }
    if exists|at: int| 0 <= at < items.len() && holds(m, scope, #[trigger] items[at]) {
        let at = choose|at: int| 0 <= at < items.len() && holds(m, scope, #[trigger] items[at]);
        assert(at == 0 || at == 1);
    }
}

/// What the text of one of two truth values, by a condition, means.
pub proof fn chosen_truth_means(m: Model, scope: Seq<(Seq<char>, Val)>, condition: Seq<char>, then: Seq<char>, otherwise: Seq<char>)
    requires
        is_term_text(condition),
        is_term_text(then),
        is_term_text(otherwise),
    ensures
        is_term_text(chosen_truth(condition, then, otherwise)),
        holds(m, scope, chosen_truth(condition, then, otherwise))
            == (if holds(m, scope, condition) { holds(m, scope, then) } else { holds(m, scope, otherwise) }),
{
    truth_words_mean(m, scope);
    operator_words_fit();
    if condition == "true"@ || then == otherwise {
    } else if condition == "false"@ {
    } else if then == "true"@ {
        one_of_two_means(m, scope, condition, otherwise);
    } else if then == "false"@ {
        not_means(m, scope, condition);
        two_are_means(m, scope, not_of(condition), otherwise);
    } else if otherwise == "true"@ {
        implies_means(m, scope, condition, then);
    } else if otherwise == "false"@ {
        two_are_means(m, scope, condition, then);
    } else {
        ite_means(m, scope, condition, then, otherwise);
    }
}

/// What the text of one of two things, by a condition, means.
pub proof fn ite_means(m: Model, scope: Seq<(Seq<char>, Val)>, condition: Seq<char>, then: Seq<char>, otherwise: Seq<char>)
    requires
        is_term_text(condition),
        is_term_text(then),
        is_term_text(otherwise),
    ensures
        is_term_text(ite_of(condition, then, otherwise)),
        means(m, scope, ite_of(condition, then, otherwise))
            == (if holds(m, scope, condition) { means(m, scope, then) } else { means(m, scope, otherwise) }),
{
    operator_words_fit();
    let texts = seq![condition, then, otherwise];
    assert(all_term_texts(texts)) by {
        assert forall|at: int| 0 <= at < texts.len() implies is_term_text(#[trigger] texts[at]) by {
            assert(at == 0 || at == 1 || at == 2);
        }
    }
    a_call_of_texts_means(m, scope, "ite"@, texts);
    reveal_strlit("(ite ");
    reveal_strlit(" ");
    reveal_strlit(")");
    reveal_strlit("ite");
    assert(texts.drop_last() =~= seq![condition, then]);
    assert(seq![condition, then].drop_last() =~= seq![condition]);
    assert(spaced(seq![condition]) == condition);
    assert(spaced(seq![condition, then]) == spaced(seq![condition]) + seq![' '] + then);
    assert(spaced(texts) == spaced(seq![condition, then]) + seq![' '] + otherwise);
    assert(ite_of(condition, then, otherwise) =~= call_text("ite"@, texts));
    let values = means_each(m, scope, texts);
    assert(values.len() == 3);
    assert(values[0] == means(m, scope, condition));
    assert(values[1] == means(m, scope, then));
    assert(values[2] == means(m, scope, otherwise));
    assert(call_means(m, "ite"@, values) == (if is_true(values[0]) { values[1] } else { values[2] }));
}

/// What the text of all of these means.
pub proof fn all_means(m: Model, scope: Seq<(Seq<char>, Val)>, items: Seq<Seq<char>>)
    requires
        all_term_texts(items),
    ensures
        is_term_text(all_are(items)),
        holds(m, scope, all_are(items)) == (forall|at: int| 0 <= at < items.len() ==> holds(m, scope, #[trigger] items[at])),
{
    all_are_means_each(m, scope, items);
}

/// What the text of one of these means.
pub proof fn any_means(m: Model, scope: Seq<(Seq<char>, Val)>, items: Seq<Seq<char>>)
    requires
        all_term_texts(items),
    ensures
        is_term_text(any_is(items)),
        holds(m, scope, any_is(items)) == (exists|at: int| 0 <= at < items.len() && holds(m, scope, #[trigger] items[at])),
{
    any_is_means_each(m, scope, items);
}

// ---- numbers ----

/// The operators' words: each is a word, none is a quantifier, and no two are one.
pub proof fn number_words_fit()
    ensures
        symbol_text("+"@), symbol_text("-"@), symbol_text("*"@), symbol_text("<"@), symbol_text("<="@), symbol_text(">="@),
        "+"@ != "not"@, "+"@ != "and"@, "+"@ != "or"@, "+"@ != "=>"@, "+"@ != "="@, "+"@ != "distinct"@, "+"@ != "ite"@, "+"@ != "forall"@, "+"@ != "exists"@,
        "-"@ != "not"@, "-"@ != "and"@, "-"@ != "or"@, "-"@ != "=>"@, "-"@ != "="@, "-"@ != "distinct"@, "-"@ != "ite"@, "-"@ != "+"@, "-"@ != "forall"@, "-"@ != "exists"@,
        "*"@ != "not"@, "*"@ != "and"@, "*"@ != "or"@, "*"@ != "=>"@, "*"@ != "="@, "*"@ != "distinct"@, "*"@ != "ite"@, "*"@ != "+"@, "*"@ != "-"@, "*"@ != "forall"@, "*"@ != "exists"@,
        "<"@ != "not"@, "<"@ != "and"@, "<"@ != "or"@, "<"@ != "=>"@, "<"@ != "="@, "<"@ != "distinct"@, "<"@ != "ite"@, "<"@ != "+"@, "<"@ != "-"@, "<"@ != "*"@, "<"@ != "forall"@, "<"@ != "exists"@,
        "<="@ != "not"@, "<="@ != "and"@, "<="@ != "or"@, "<="@ != "=>"@, "<="@ != "="@, "<="@ != "distinct"@, "<="@ != "ite"@, "<="@ != "+"@, "<="@ != "-"@, "<="@ != "*"@, "<="@ != "<"@, "<="@ != "forall"@, "<="@ != "exists"@,
        ">="@ != "not"@, ">="@ != "and"@, ">="@ != "or"@, ">="@ != "=>"@, ">="@ != "="@, ">="@ != "distinct"@, ">="@ != "ite"@, ">="@ != "+"@, ">="@ != "-"@, ">="@ != "*"@, ">="@ != "<"@, ">="@ != "<="@, ">="@ != ">"@, ">="@ != "forall"@, ">="@ != "exists"@,
{
    reveal_strlit("+");
    reveal_strlit("-");
    reveal_strlit("*");
    reveal_strlit("<");
    reveal_strlit(">");
    reveal_strlit("<=");
    reveal_strlit(">=");
    reveal_strlit("not");
    reveal_strlit("and");
    reveal_strlit("or");
    reveal_strlit("=>");
    reveal_strlit("=");
    reveal_strlit("distinct");
    reveal_strlit("ite");
    reveal_strlit("forall");
    reveal_strlit("exists");
    assert("+"@[0] == '+');
    assert("-"@[0] == '-');
    assert("*"@[0] == '*');
    assert("<"@[0] == '<');
    assert(">"@[0] == '>');
    assert("="@[0] == '=');
    assert("<="@[0] == '<');
    assert(">="@[0] == '>');
    assert("=>"@[0] == '=');
    assert("or"@[0] == 'o');
    assert("<="@[1] == '=');
    assert(">="@[1] == '=');
    assert(symbol_text("+"@));
    assert(symbol_text("-"@));
    assert(symbol_text("*"@));
    assert(symbol_text("<"@));
    assert(symbol_text("<="@));
    assert(symbol_text(">="@));
}

/// A digit's character is that digit's byte.
proof fn a_digit_is_its_byte(number: nat)
    requires
        number < 10,
    ensures
        symbol_char(digit_char(number)),
        digit_char(number) as u32 == 48 + number,
        digit((digit_char(number) as u32) as u8),
{
    assert(digit_char(number) as u32 == 48 + number) by {
        if number == 0 {} else if number == 1 {} else if number == 2 {} else if number == 3 {} else if number == 4 {}
        else if number == 5 {} else if number == 6 {} else if number == 7 {} else if number == 8 {} else {}
    }
}

/// The value of digits takes only what comes before where it stops.
proof fn digits_stop_where_they_stop(b: Seq<u8>, longer: Seq<u8>, from: int, to: int)
    requires
        0 <= from <= to <= b.len(),
        to <= longer.len(),
        forall|at: int| from <= at < to ==> b[at] == longer[at],
    ensures
        digits_value(b, from, to) == digits_value(longer, from, to),
    decreases to - from,
{
    if to > from {
        digits_stop_where_they_stop(b, longer, from, to - 1);
    }
}

/// Decimal digits are a word, a number's, and their value is that number.
pub proof fn decimal_reads_back(number: nat)
    ensures
        symbol_text(decimal_of(number)),
        is_ascii_chars(decimal_of(number)),
        encode_utf8(decimal_of(number)).len() == decimal_of(number).len(),
        digits_from(encode_utf8(decimal_of(number)), 0),
        decimal_of(number).len() > 0,
        digits_value(encode_utf8(decimal_of(number)), 0, decimal_of(number).len() as int) == number,
    decreases number,
{
    broadcast use encode_utf8_concat;

    let text = decimal_of(number);
    if number < 10 {
        a_digit_is_its_byte(number);
        assert(text =~= seq![digit_char(number)]);
        let byte = (digit_char(number) as u32) as u8;
        a_mark_is_its_byte(digit_char(number), byte);
        assert(is_ascii_chars(text)) by {
            assert forall|i: int| 0 <= i < text.len() implies '\0' <= #[trigger] text[i] <= '\u{7f}' by {
                assert(text[i] == digit_char(number));
            }
        }
        assert forall|at: int| 0 <= at < text.len() implies symbol_char(#[trigger] text[at]) by {
            assert(text[at] == digit_char(number));
        }
        let b = encode_utf8(text);
        assert(b == seq![byte]);
        assert(digits_value(b, 0, 0) == 0);
        assert(digits_value(b, 0, 1) == digits_value(b, 0, 0) * 10 + (b[0] - b'0'));
    } else {
        let head = number / 10;
        let last = number % 10;
        assert(number == head * 10 + last);
        assert(0 <= last < 10);
        decimal_reads_back(head as nat);
        a_digit_is_its_byte(last as nat);
        let first = decimal_of(head as nat);
        let c = digit_char(last as nat);
        let byte = (c as u32) as u8;
        assert(text == first.push(c));
        assert(first.push(c) =~= first + seq![c]);
        a_mark_is_its_byte(c, byte);
        let b = encode_utf8(text);
        assert(b == encode_utf8(first) + seq![byte]);
        assert(is_ascii_chars(text)) by {
            assert forall|i: int| 0 <= i < text.len() implies '\0' <= #[trigger] text[i] <= '\u{7f}' by {
                if i < first.len() {
                    assert(text[i] == first[i]);
                } else {
                    assert(text[i] == c);
                }
            }
        }
        assert forall|at: int| 0 <= at < text.len() implies symbol_char(#[trigger] text[at]) by {
            if at < first.len() {
                assert(text[at] == first[at]);
            } else {
                assert(text[at] == c);
            }
        }
        let n = first.len() as int;
        assert forall|at: int| 0 <= at < b.len() implies digit(#[trigger] b[at]) by {
            if at < n {
                assert(b[at] == encode_utf8(first)[at]);
            } else {
                assert(b[at] == byte);
            }
        }
        digits_stop_where_they_stop(encode_utf8(first), b, 0, n);
        assert(digits_value(b, 0, n + 1) == digits_value(b, 0, n) * 10 + (b[n] - b'0'));
        assert(b[n] == byte);
    }
}

/// What a word that says a number is and means.
pub proof fn a_number_word_means(m: Model, scope: Seq<(Seq<char>, Val)>, text: Seq<char>)
    requires
        number_word(encode_utf8(text)),
    ensures
        symbol_text(text),
        is_term_text(text),
        tree_of(text) == word_of(text),
        means(m, scope, text) == Val::Number(value_of_number(encode_utf8(text))),
{
    let b = encode_utf8(text);
    assert forall|at: int| 0 <= at < b.len() implies symbol_byte(#[trigger] b[at]) by {
        if at >= past_minus(b) {
            assert(digit(b[at]));
        } else {
            assert(b[at] == b'-');
        }
    }
    assert(word_fits(b));
    a_words_text_is_symbols(b);
    a_word_says_what_it_was_made_of(text);
    a_symbol_text_fits(text);
    a_terms_text_says_it(word_of(text));
    // `true` and `false` are no numbers.
    reveal_strlit("true");
    reveal_strlit("false");
    assert(is_ascii_chars(text)) by {
        assert forall|i: int| 0 <= i < text.len() implies '\0' <= #[trigger] text[i] <= '\u{7f}' by {
            assert(symbol_char(text[i]));
        }
    }
    is_ascii_chars_encode_utf8(text);
    if text == "true"@ {
        assert(text[0] == 't');
        assert(b[0] == text[0] as u8);
        assert(past_minus(b) == 0);
        assert(digit(b[0]));
    }
    if text == "false"@ {
        assert(text[0] == 'f');
        assert(b[0] == text[0] as u8);
        assert(past_minus(b) == 0);
        assert(digit(b[0]));
    }
}

/// What a number word says, as the checker's arithmetic reads it, is what it means.
proof fn in_range_is_its_value(b: Seq<u8>)
    requires
        number_word(b),
    ensures
        number_in_range(b, i128::MIN as int, i128::MAX as int) is Some
            ==> number_in_range(b, i128::MIN as int, i128::MAX as int) == Some(value_of_number(b)),
{
    if b[0] == b'+' {
        assert(past_minus(b) == 0);
        assert(digit(b[0]));
    }
}

/// What the number's text this crate takes for a literal means.
pub proof fn a_literal_means(m: Model, scope: Seq<(Seq<char>, Val)>, text: Seq<char>)
    requires
        number_said(text) is Some,
    ensures
        is_term_text(text),
        means(m, scope, text) == Val::Number(number_said(text)->Some_0),
{
    reveal_strlit("(- ");
    reveal_strlit("-");
    number_words_fit();
    operator_words_fit();
    let opening = "(- "@;
    if is_inside(text, opening) {
        let inner = what_is_inside(text, opening);
        let b = encode_utf8(inner);
        assert(number_in_word(inner) is Some);
        assert(number_word(b));
        a_number_word_means(m, scope, inner);
        in_range_is_its_value(b);
        let texts = seq![inner];
        assert(all_term_texts(texts)) by {
            assert forall|at: int| 0 <= at < texts.len() implies is_term_text(#[trigger] texts[at]) by {
                assert(texts[at] == inner);
            }
        }
        a_call_of_texts_means(m, scope, "-"@, texts);
        assert(spaced(texts) == inner);
        assert(text =~= call_text("-"@, texts)) by {
            assert(text.subrange(0, 3) == opening);
            assert(text.len() == inner.len() + 4);
            assert forall|at: int| 0 <= at < text.len() implies text[at] == call_text("-"@, texts)[at] by {
                if at < 3 {
                    assert(text[at] == text.subrange(0, 3)[at]);
                } else if at < text.len() - 1 {
                    assert(text[at] == inner[at - 3]);
                }
            }
        }
        let values = means_each(m, scope, texts);
        assert(values[0] == means(m, scope, inner));
    } else {
        let b = encode_utf8(text);
        assert(number_word(b));
        a_number_word_means(m, scope, text);
        in_range_is_its_value(b);
    }
}

/// What the text of a number means.
pub proof fn a_written_number_means(m: Model, scope: Seq<(Seq<char>, Val)>, number: int)
    ensures
        is_term_text(number_written(number)),
        means(m, scope, number_written(number)) == Val::Number(number),
{
    reveal_strlit("(- ");
    reveal_strlit(")");
    reveal_strlit("-");
    number_words_fit();
    operator_words_fit();
    let held: nat = if number < 0 { (-number) as nat } else { number as nat };
    decimal_reads_back(held);
    let digits = decimal_of(held);
    let b = encode_utf8(digits);
    assert(past_minus(b) == 0) by {
        assert(digit(b[0]));
    }
    assert(number_word(b));
    a_number_word_means(m, scope, digits);
    assert(value_of_number(b) == held) by {
        assert(b[0] != b'-') by { assert(digit(b[0])); }
    }
    if number < 0 {
        let texts = seq![digits];
        assert(all_term_texts(texts)) by {
            assert forall|at: int| 0 <= at < texts.len() implies is_term_text(#[trigger] texts[at]) by {
                assert(texts[at] == digits);
            }
        }
        a_call_of_texts_means(m, scope, "-"@, texts);
        assert(spaced(texts) == digits);
        assert(number_written(number) =~= call_text("-"@, texts));
        let values = means_each(m, scope, texts);
        assert(values[0] == means(m, scope, digits));
    }
}

/// A call of a word on two texts means what the word means on what they mean.
pub proof fn a_two_call_means(m: Model, scope: Seq<(Seq<char>, Val)>, word: Seq<char>, one: Seq<char>, two: Seq<char>)
    requires
        symbol_text(word),
        word != "not"@,
        word != "forall"@,
        word != "exists"@,
        is_term_text(one),
        is_term_text(two),
    ensures
        is_term_text(two_call(word, one, two)),
        means(m, scope, two_call(word, one, two)) == call_means(m, word, seq![means(m, scope, one), means(m, scope, two)]),
{
    let texts = seq![one, two];
    assert(all_term_texts(texts)) by {
        assert forall|at: int| 0 <= at < texts.len() implies is_term_text(#[trigger] texts[at]) by {
            assert(at == 0 || at == 1);
        }
    }
    a_call_of_texts_means(m, scope, word, texts);
    assert(texts.drop_last() =~= seq![one]);
    assert(spaced(seq![one]) == one);
    assert(spaced(texts) == one + seq![' '] + two);
    assert(two_call(word, one, two) =~= call_text(word, texts));
    assert(means_each(m, scope, texts) =~= seq![means(m, scope, one), means(m, scope, two)]);
}

/// Two numbers' sum and product, as Lean's `sumOf` and `productOf` have them.
proof fn two_add_and_multiply(one: Val, two: Val)
    ensures
        sum_of(seq![one, two]) == number_in(one) + number_in(two),
        product_of(seq![one, two]) == number_in(one) * number_in(two),
{
    let both = seq![one, two];
    assert(both.drop_last() =~= seq![one]);
    assert(seq![one].drop_last() =~= Seq::<Val>::empty());
    assert(sum_of(seq![one]) == sum_of(Seq::<Val>::empty()) + number_in(one));
    assert(product_of(seq![one]) == product_of(Seq::<Val>::empty()) * number_in(one));
}

/// What an operation on two numbers means.
pub proof fn arithmetic_means(m: Model, scope: Seq<(Seq<char>, Val)>, word: Seq<char>, one: Seq<char>, two: Seq<char>)
    requires
        word == "+"@ || word == "-"@ || word == "*"@,
        is_term_text(one),
        is_term_text(two),
    ensures
        is_term_text(arithmetic_of(word, one, two)),
        means(m, scope, arithmetic_of(word, one, two)) == Val::Number(
            if word == "+"@ {
                number_in(means(m, scope, one)) + number_in(means(m, scope, two))
            } else if word == "-"@ {
                number_in(means(m, scope, one)) - number_in(means(m, scope, two))
            } else {
                number_in(means(m, scope, one)) * number_in(means(m, scope, two))
            }
        ),
{
    number_words_fit();
    operator_words_fit();
    two_add_and_multiply(means(m, scope, one), means(m, scope, two));
    if number_said(one) is Some && number_said(two) is Some {
        let (a, b) = (number_said(one)->Some_0, number_said(two)->Some_0);
        a_literal_means(m, scope, one);
        a_literal_means(m, scope, two);
        if worked_out(word, a, b) is Some {
            a_written_number_means(m, scope, worked_out(word, a, b)->Some_0);
            return;
        }
    }
    a_two_call_means(m, scope, word, one, two);
}

/// What a comparison of two numbers means.
pub proof fn comparison_means(m: Model, scope: Seq<(Seq<char>, Val)>, less: bool, one: Seq<char>, two: Seq<char>)
    requires
        is_term_text(one),
        is_term_text(two),
    ensures
        is_term_text(comparison_of(less, one, two)),
        holds(m, scope, comparison_of(less, one, two)) == (
            if less {
                number_in(means(m, scope, one)) < number_in(means(m, scope, two))
            } else {
                number_in(means(m, scope, one)) <= number_in(means(m, scope, two))
            }
        ),
{
    number_words_fit();
    operator_words_fit();
    truth_words_mean(m, scope);
    if number_said(one) is Some && number_said(two) is Some {
        a_literal_means(m, scope, one);
        a_literal_means(m, scope, two);
    } else {
        a_two_call_means(m, scope, if less { "<"@ } else { "<="@ }, one, two);
    }
}

/// What it means that a count isn't below zero.
pub proof fn at_least_none_means(m: Model, scope: Seq<(Seq<char>, Val)>, count: Seq<char>)
    requires
        is_term_text(count),
    ensures
        is_term_text(at_least_none_of(count)),
        holds(m, scope, at_least_none_of(count)) == (number_in(means(m, scope, count)) >= 0),
{
    number_words_fit();
    operator_words_fit();
    truth_words_mean(m, scope);
    if number_said(count) is Some {
        a_literal_means(m, scope, count);
    } else {
        a_written_number_means(m, scope, 0);
        reveal_with_fuel(decimal_of, 1);
        reveal_strlit("0");
        assert(number_written(0) =~= "0"@);
        a_two_call_means(m, scope, ">="@, count, "0"@);
    }
}

/// How far apart two moments are, in what its text means.
pub proof fn between_means(m: Model, scope: Seq<(Seq<char>, Val)>, one: Seq<char>, two: Seq<char>)
    requires
        is_term_text(one),
        is_term_text(two),
    ensures
        is_term_text(between_of(one, two)),
        means(m, scope, between_of(one, two)) == Val::Number(
            if number_in(means(m, scope, one)) < number_in(means(m, scope, two)) {
                number_in(means(m, scope, two)) - number_in(means(m, scope, one))
            } else {
                number_in(means(m, scope, one)) - number_in(means(m, scope, two))
            }
        ),
{
    number_words_fit();
    operator_words_fit();
    a_two_call_means(m, scope, "<"@, one, two);
    a_two_call_means(m, scope, "-"@, two, one);
    a_two_call_means(m, scope, "-"@, one, two);
    ite_means(m, scope, two_call("<"@, one, two), two_call("-"@, two, one), two_call("-"@, one, two));
}

/// What a call of `=` means.
proof fn a_call_of_equal_means(m: Model, scope: Seq<(Seq<char>, Val)>, one: Seq<char>, two: Seq<char>)
    requires
        is_term_text(one),
        is_term_text(two),
    ensures
        is_term_text("(= "@ + one + " "@ + two + ")"@),
        holds(m, scope, "(= "@ + one + " "@ + two + ")"@) == (means(m, scope, one) == means(m, scope, two)),
{
    operator_words_fit();
    reveal_strlit("(= ");
    reveal_strlit(" ");
    reveal_strlit(")");
    reveal_strlit("=");
    a_two_call_means(m, scope, "="@, one, two);
    assert("(= "@ + one + " "@ + two + ")"@ =~= two_call("="@, one, two));
}

/// What the text of "these two are equal" means. Two different literals differ in the model it is read in: a sum's values
/// do in any model, and a text's do in one that holds a literal's word to its text, as `sorted_terms` keeps them one to one.
pub proof fn equal_means(m: Model, scope: Seq<(Seq<char>, Val)>, one: Seq<char>, two: Seq<char>, truth_valued: bool)
    requires
        is_term_text(one),
        is_term_text(two),
        is_distinct_literal(one) && is_distinct_literal(two) && one != two ==> means(m, scope, one) != means(m, scope, two),
    ensures
        is_term_text(equal_of(one, two, truth_valued)),
        holds(m, scope, equal_of(one, two, truth_valued)) == (means(m, scope, one) == means(m, scope, two)),
{
    truth_words_mean(m, scope);
    if one == two {
    } else if number_said(one) is Some && number_said(two) is Some {
        a_literal_means(m, scope, one);
        a_literal_means(m, scope, two);
    } else if is_distinct_literal(one) && is_distinct_literal(two) {
    } else if truth_valued && one == "true"@ {
    } else if truth_valued && two == "true"@ {
    } else {
        a_call_of_equal_means(m, scope, one, two);
    }
}

// ---- what the app's own words mean ----

/// A word this crate names something with: a letter and an underscore first, as no operator and no binder has.
pub open spec fn is_named_word(word: Seq<char>) -> bool {
    symbol_text(word) && word.len() >= 2 && word[1] == '_'
}

/// None of the operators' words is one, and neither is `true`, `false` or a number.
proof fn a_named_word_is_no_operator(word: Seq<char>)
    requires
        is_named_word(word),
    ensures
        word != "not"@, word != "and"@, word != "or"@, word != "=>"@, word != "="@, word != "distinct"@, word != "ite"@,
        word != "+"@, word != "-"@, word != "*"@, word != "<"@, word != "<="@, word != ">"@, word != ">="@,
        word != "forall"@, word != "exists"@, word != "true"@, word != "false"@,
        !number_word(encode_utf8(word)),
{
    reveal_strlit("not");
    reveal_strlit("and");
    reveal_strlit("or");
    reveal_strlit("=>");
    reveal_strlit("=");
    reveal_strlit("distinct");
    reveal_strlit("ite");
    reveal_strlit("+");
    reveal_strlit("-");
    reveal_strlit("*");
    reveal_strlit("<");
    reveal_strlit("<=");
    reveal_strlit(">");
    reveal_strlit(">=");
    reveal_strlit("forall");
    reveal_strlit("exists");
    reveal_strlit("true");
    reveal_strlit("false");
    assert("not"@[1] == 'o');
    assert("and"@[1] == 'n');
    assert("or"@[1] == 'r');
    assert("=>"@[1] == '>');
    assert("distinct"@[1] == 'i');
    assert("ite"@[1] == 't');
    assert("<="@[1] == '=');
    assert(">="@[1] == '=');
    assert("forall"@[1] == 'o');
    assert("exists"@[1] == 'x');
    assert("true"@[1] == 'r');
    assert("false"@[1] == 'a');
    assert(is_ascii_chars(word)) by {
        assert forall|i: int| 0 <= i < word.len() implies '\0' <= #[trigger] word[i] <= '\u{7f}' by {
            assert(symbol_char(word[i]));
        }
    }
    is_ascii_chars_encode_utf8(word);
    let b = encode_utf8(word);
    assert(b[1] == word[1] as u8);
    if number_word(b) {
        assert(digit(b[1]));
    }
}

/// What a declared function means on these: what the model says it gives.
pub proof fn a_named_call_means(m: Model, scope: Seq<(Seq<char>, Val)>, word: Seq<char>, args: Seq<Seq<char>>)
    requires
        is_named_word(word),
        all_term_texts(args),
        bound_to(scope, word, scope.len() as int) is None,
    ensures
        is_term_text(call_of(word, args)),
        means(m, scope, call_of(word, args)) == (m.call)(word, means_each(m, scope, args)),
{
    a_named_word_is_no_operator(word);
    a_symbol_text_fits(word);
    a_word_says_what_it_was_made_of(word);
    if args.len() == 0 {
        a_terms_text_says_it(word_of(word));
        assert(means_each(m, scope, args) =~= Seq::<Val>::empty());
    } else {
        a_call_of_texts_means(m, scope, word, args);
    }
}

/// What a binder's name means, under it.
pub proof fn a_binders_name_means(m: Model, scope: Seq<(Seq<char>, Val)>, name: Seq<char>, value: Val)
    requires
        symbol_text(name),
        name[0] == 'v',
    ensures
        is_term_text(name),
        means(m, scope.push((name, value)), name) == value,
{
    reveal_strlit("true");
    reveal_strlit("false");
    a_symbol_text_fits(name);
    a_word_says_what_it_was_made_of(name);
    a_terms_text_says_it(word_of(name));
    assert("true"@[0] == 't');
    assert("false"@[0] == 'f');
    assert(is_ascii_chars(name)) by {
        assert forall|i: int| 0 <= i < name.len() implies '\0' <= #[trigger] name[i] <= '\u{7f}' by {
            assert(symbol_char(name[i]));
        }
    }
    is_ascii_chars_encode_utf8(name);
    let b = encode_utf8(name);
    assert(b[0] == name[0] as u8);
    assert(past_minus(b) == 0);
    if number_word(b) {
        assert(digit(b[0]));
    }
    let longer = scope.push((name, value));
    assert(longer[longer.len() - 1] == (name, value));
}

/// A word on one text is a call on one.
pub proof fn a_one_call_means(m: Model, scope: Seq<(Seq<char>, Val)>, word: Seq<char>, one: Seq<char>)
    requires
        symbol_text(word),
        word != "not"@,
        word != "forall"@,
        word != "exists"@,
        is_term_text(one),
    ensures
        is_term_text(one_call(word, one)),
        means(m, scope, one_call(word, one)) == call_means(m, word, seq![means(m, scope, one)]),
{
    let texts = seq![one];
    assert(all_term_texts(texts)) by {
        assert forall|at: int| 0 <= at < texts.len() implies is_term_text(#[trigger] texts[at]) by {
            assert(texts[at] == one);
        }
    }
    a_call_of_texts_means(m, scope, word, texts);
    assert(spaced(texts) == one);
    assert(one_call(word, one) =~= call_text(word, texts));
    assert(means_each(m, scope, texts) =~= seq![means(m, scope, one)]);
}

/// What the `-` of one number means.
pub proof fn a_negation_means(m: Model, scope: Seq<(Seq<char>, Val)>, one: Seq<char>)
    requires
        is_term_text(one),
    ensures
        is_term_text(one_call("-"@, one)),
        means(m, scope, one_call("-"@, one)) == Val::Number(-number_in(means(m, scope, one))),
{
    number_words_fit();
    operator_words_fit();
    a_one_call_means(m, scope, "-"@, one);
}

/// What a moment and a count come to.
pub proof fn a_sum_means(m: Model, scope: Seq<(Seq<char>, Val)>, one: Seq<char>, two: Seq<char>)
    requires
        is_term_text(one),
        is_term_text(two),
    ensures
        is_term_text(two_call("+"@, one, two)),
        means(m, scope, two_call("+"@, one, two)) == Val::Number(number_in(means(m, scope, one)) + number_in(means(m, scope, two))),
{
    number_words_fit();
    operator_words_fit();
    two_add_and_multiply(means(m, scope, one), means(m, scope, two));
    a_two_call_means(m, scope, "+"@, one, two);
}

/// That this value is this one is what `=` says.
pub proof fn an_equal_call_means(m: Model, scope: Seq<(Seq<char>, Val)>, one: Seq<char>, two: Seq<char>)
    requires
        is_term_text(one),
        is_term_text(two),
    ensures
        is_term_text(two_call("="@, one, two)),
        holds(m, scope, two_call("="@, one, two)) == (means(m, scope, one) == means(m, scope, two)),
{
    operator_words_fit();
    a_two_call_means(m, scope, "="@, one, two);
}

/// What a tester means.
pub proof fn a_tester_means(m: Model, scope: Seq<(Seq<char>, Val)>, constructor: Seq<char>, of: Seq<char>)
    requires
        symbol_text(constructor),
        is_term_text(of),
    ensures
        is_term_text(tester_of(constructor, of)),
        holds(m, scope, tester_of(constructor, of)) == (means(m, scope, of) matches Val::Data(made_by, _) && made_by == constructor),
{
    reveal_strlit("((_ is ");
    reveal_strlit(") ");
    reveal_strlit(")");
    reveal_strlit("_");
    reveal_strlit("is");
    reveal_strlit("not");
    let (under, is_word) = ("_"@, "is"@);
    assert(symbol_text(under));
    assert("is"@[0] == 'i');
    assert("is"@[1] == 's');
    assert(symbol_text(is_word));
    a_symbol_text_fits(under);
    a_symbol_text_fits(is_word);
    a_symbol_text_fits(constructor);
    a_word_says_what_it_was_made_of(under);
    a_word_says_what_it_was_made_of(is_word);
    a_word_says_what_it_was_made_of(constructor);
    let head_items = seq![word_of(under), word_of(is_word), word_of(constructor)];
    let head = Read::List(head_items);
    let read = tree_of(of);
    assert forall|at: int| 0 <= at < head_items.len() implies is_term(#[trigger] head_items[at]) by {
        assert(at == 0 || at == 1 || at == 2);
    }
    all_terms_from_each(head_items, 3);
    assert(under != "not"@);
    assert(is_term(head));
    let items = seq![head, read];
    assert forall|at: int| 0 <= at < items.len() implies is_term(#[trigger] items[at]) by {
        assert(at == 0 || at == 1);
    }
    all_terms_from_each(items, 2);
    let whole = Read::List(items);
    assert(!(head is Word));
    assert(is_term(whole));
    assert(reads_written(head_items, 1) == under);
    assert(reads_written(head_items, 2) == under + seq![' '] + is_word);
    assert(reads_written(head_items, 3) == under + seq![' '] + is_word + seq![' '] + constructor);
    assert(reads_written(items, 1) == read_written(head));
    assert(reads_written(items, 2) == read_written(head) + seq![' '] + of);
    assert(read_written(whole) =~= tester_of(constructor, of));
    a_terms_text_says_it(whole);
    assert(is_a_tester(head_items));
}

/// What a binding says: one name, of one sort.
proof fn a_binding_is_a_term(name: Seq<char>, sort: Seq<char>)
    requires
        symbol_text(name),
        symbol_text(sort),
    ensures
        is_term(Read::List(seq![Read::List(seq![word_of(name), word_of(sort)])])),
        read_written(Read::List(seq![Read::List(seq![word_of(name), word_of(sort)])])) =~= seq!['('] + (seq!['('] + name + seq![' '] + sort + seq![')']) + seq![')'],
{
    a_symbol_text_fits(name);
    a_symbol_text_fits(sort);
    a_word_says_what_it_was_made_of(name);
    a_word_says_what_it_was_made_of(sort);
    let pair_items = seq![word_of(name), word_of(sort)];
    assert forall|at: int| 0 <= at < pair_items.len() implies is_term(#[trigger] pair_items[at]) by {
        assert(at == 0 || at == 1);
    }
    all_terms_from_each(pair_items, 2);
    let pair = Read::List(pair_items);
    assert(is_term(pair));
    let outer = seq![pair];
    assert forall|at: int| 0 <= at < outer.len() implies is_term(#[trigger] outer[at]) by {
        assert(at == 0);
    }
    all_terms_from_each(outer, 1);
    assert(reads_written(pair_items, 1) == name);
    assert(reads_written(pair_items, 2) == name + seq![' '] + sort);
    assert(reads_written(outer, 1) == read_written(pair));
    assert(!(pair is Word));
}

/// What `(forall ((v s)) body)` and `(exists ((v s)) body)` mean: the body holds of each value of the sort, or of some.
pub proof fn a_binder_means(m: Model, scope: Seq<(Seq<char>, Val)>, every: bool, name: Seq<char>, sort: Seq<char>, body: Seq<char>)
    requires
        symbol_text(name),
        symbol_text(sort),
        is_term_text(body),
    ensures
        is_term_text(bound_of(every, name, sort, body)),
        every ==> (holds(m, scope, bound_of(every, name, sort, body))
            == (forall|value: Val| (m.has)(sort, value) ==> #[trigger] holds(m, scope.push((name, value)), body))),
        !every ==> (holds(m, scope, bound_of(every, name, sort, body))
            == (exists|value: Val| (m.has)(sort, value) && #[trigger] holds(m, scope.push((name, value)), body))),
{
    reveal_strlit("forall");
    reveal_strlit("exists");
    reveal_strlit("not");
    reveal_strlit(" ((");
    reveal_strlit(" ");
    reveal_strlit(")) ");
    reveal_strlit(")");
    let word = if every { "forall"@ } else { "exists"@ };
    assert(symbol_text(word));
    assert(word != "not"@) by {
        assert("not"@.len() == 3);
    }
    a_symbol_text_fits(word);
    a_word_says_what_it_was_made_of(word);
    a_binding_is_a_term(name, sort);
    a_word_says_what_it_was_made_of(name);
    a_word_says_what_it_was_made_of(sort);
    let pair = Read::List(seq![word_of(name), word_of(sort)]);
    let bindings = seq![pair];
    let binder = Read::List(bindings);
    let tree = tree_of(body);
    let items = seq![word_of(word), binder, tree];
    assert forall|at: int| 0 <= at < items.len() implies is_term(#[trigger] items[at]) by {
        assert(at == 0 || at == 1 || at == 2);
    }
    all_terms_from_each(items, 3);
    let whole = Read::List(items);
    assert(is_term(whole));
    assert(reads_written(items, 1) == word);
    assert(reads_written(items, 2) == word + seq![' '] + read_written(binder));
    assert(reads_written(items, 3) == word + seq![' '] + read_written(binder) + seq![' '] + body);
    assert(read_written(whole) =~= bound_of(every, name, sort, body));
    a_terms_text_says_it(whole);
    // Each value of the sort is one list of values for the one binding, and that list is all there are.
    assert(pair->List_0[0] == word_of(name));
    assert(pair->List_0[1] == word_of(sort));
    reveal_strlit("forall");
    assert("exists"@[0] == 'e');
    assert("forall"@[0] == 'f');
    assert("exists"@ != "forall"@);
    assert(items[0] == word_of(word));
    assert(says(items[0], word));
    assert(items[1] == binder);
    assert(items[2] == tree);
    assert(binder->List_0 == bindings);
    assert(items.len() == 3);
    assert(items[1] is List);
    assert(tree == items[2]);
    if every {
        let of_each = forall|value: Val| (m.has)(sort, value) ==> #[trigger] holds(m, scope.push((name, value)), body);
        assert(denote(m, scope, whole) == Val::Truth(holds_of_every(m, scope, bindings, tree)));
        if holds_of_every(m, scope, bindings, tree) {
            assert forall|value: Val| (m.has)(sort, value) implies #[trigger] holds(m, scope.push((name, value)), body) by {
                assert(values_fit(m, bindings, seq![value]));
                assert(scope + bound_by(bindings, seq![value]) =~= scope.push((name, value)));
                every_binding_says(m, scope, bindings, tree, seq![value]);
            }
        }
        if of_each {
            assert(holds_of_every(m, scope, bindings, tree)) by {
                assert forall|values: Seq<Val>| #[trigger] values_fit(m, bindings, values)
                    implies is_true(denote(m, scope + bound_by(bindings, values), tree)) by {
                    assert(values.len() == 1);
                    assert((m.has)(sort, values[0]));
                    assert(holds(m, scope.push((name, values[0])), body));
                    assert(scope + bound_by(bindings, values) =~= scope.push((name, values[0])));
                }
            }
        }
    } else {
        let of_some = exists|value: Val| (m.has)(sort, value) && #[trigger] holds(m, scope.push((name, value)), body);
        assert(denote(m, scope, whole) == Val::Truth(holds_of_some(m, scope, bindings, tree)));
        if holds_of_some(m, scope, bindings, tree) {
            let values = some_binding_says(m, scope, bindings, tree);
            assert(values.len() == 1);
            assert((m.has)(sort, values[0]));
            assert(scope + bound_by(bindings, values) =~= scope.push((name, values[0])));
            assert(holds(m, scope.push((name, values[0])), body));
        }
        if of_some {
            let value = choose|value: Val| (m.has)(sort, value) && #[trigger] holds(m, scope.push((name, value)), body);
            assert(values_fit(m, bindings, seq![value]));
            assert(scope + bound_by(bindings, seq![value]) =~= scope.push((name, value)));
            assert(is_true(denote(m, scope + bound_by(bindings, seq![value]), tree)));
            assert(holds_of_some(m, scope, bindings, tree)) by {
                assert(values_fit(m, bindings, seq![value]) && is_true(denote(m, scope + bound_by(bindings, seq![value]), tree)));
            }
        }
    }
}

/// What holding under every value says of one list of them.
proof fn every_binding_says(m: Model, scope: Seq<(Seq<char>, Val)>, bindings: Seq<Read>, body: Read, values: Seq<Val>)
    requires
        holds_of_every(m, scope, bindings, body),
        values_fit(m, bindings, values),
    ensures
        is_true(denote(m, scope + bound_by(bindings, values), body)),
{
}

/// What holding under some value says.
proof fn some_binding_says(m: Model, scope: Seq<(Seq<char>, Val)>, bindings: Seq<Read>, body: Read) -> (values: Seq<Val>)
    requires
        holds_of_some(m, scope, bindings, body),
    ensures
        values_fit(m, bindings, values),
        is_true(denote(m, scope + bound_by(bindings, values), body)),
{
    choose|values: Seq<Val>| #[trigger] values_fit(m, bindings, values)
        && is_true(denote(m, scope + bound_by(bindings, values), body))
}
@*/

/*@ } @*/
