//! The text of what is true and false, as `sorted_terms` writes a question: not this, all of these, one of these,
//! one of two, and whether two things are equal. Each writes the operation in the fewest words a solver reads the
//! same way, so a question that doesn't change keeps its hash.
//!
//! `checks/49-core-proofs` proves each function here gives exactly the text its mark states (`not_of`, `all_are`,
//! `any_is`, `implies_of`, `chosen_truth`). What that text means is `text_means.rs`'s, which says of each that it means
//! what its operation means, as the reader of `checker/text.rs` reads it.

use alloc::string::{String, ToString};
use alloc::vec::Vec;

use crate::checker::text::{is_number_of_any_size, number_of_this_word, starts_with};
/*@ use crate::checker::text::{has_prefix, number_in_range, number_word}; @*/
/*@ use vstd::std_specs::iter::*; @*/
/*@ use vstd::string::*; @*/
/*@ use vstd::utf8::*; @*/

/*@ verus! { @*/

/*@
/// Whether this opens with these letters and closes a list.
pub open spec fn is_inside(one: Seq<char>, opening: Seq<char>) -> bool {
    one.len() > opening.len() && has_prefix(one, opening) && one.last() == ')'
}

/// What is between those letters and its end.
pub open spec fn what_is_inside(one: Seq<char>, opening: Seq<char>) -> Seq<char> {
    one.subrange(opening.len() as int, one.len() - 1)
}

/// Whether this is one term under one `not`, as far as its letters say.
pub open spec fn under_not(one: Seq<char>) -> bool {
    is_inside(one, "(not "@)
}

/// What a `not` holds, if `under_not` says it holds one.
pub open spec fn what_is_under_not(one: Seq<char>) -> Seq<char> {
    what_is_inside(one, "(not "@)
}

/// Not this.
pub open spec fn not_of(one: Seq<char>) -> Seq<char> {
    if one == "true"@ {
        "false"@
    } else if one == "false"@ {
        "true"@
    } else if under_not(one) {
        what_is_under_not(one)
    } else {
        "(not "@ + one + ")"@
    }
}

/// Of the first `upto` of these, what isn't the identity and wasn't said before.
pub open spec fn kept_of(items: Seq<Seq<char>>, identity: Seq<char>, upto: int) -> Seq<Seq<char>>
    decreases upto,
{
    if upto <= 0 {
        Seq::empty()
    } else {
        let before = kept_of(items, identity, upto - 1);
        let item = items[upto - 1];
        if item == identity || before.contains(item) {
            before
        } else {
            before.push(item)
        }
    }
}

/// These, with a space between each.
pub open spec fn spaced(items: Seq<Seq<char>>) -> Seq<char>
    decreases items.len(),
{
    if items.len() == 0 {
        Seq::empty()
    } else if items.len() == 1 {
        items[0]
    } else {
        spaced(items.drop_last()) + seq![' '] + items.last()
    }
}

/// A list of truth values under one operator, with its identity left out, and what settles it standing for the whole.
pub open spec fn one_operator(items: Seq<Seq<char>>, word: Seq<char>, identity: Seq<char>, settles: Seq<char>) -> Seq<char> {
    if items.contains(settles) {
        settles
    } else {
        let kept = kept_of(items, identity, items.len() as int);
        if kept.len() == 0 {
            identity
        } else if kept.len() == 1 {
            kept[0]
        } else {
            seq!['('] + word + seq![' '] + spaced(kept) + seq![')']
        }
    }
}

/// All of these.
pub open spec fn all_are(items: Seq<Seq<char>>) -> Seq<char> {
    one_operator(items, "and"@, "true"@, "false"@)
}

/// One of these.
pub open spec fn any_is(items: Seq<Seq<char>>) -> Seq<char> {
    one_operator(items, "or"@, "false"@, "true"@)
}

/// If the first, the second.
pub open spec fn implies_of(when: Seq<char>, then: Seq<char>) -> Seq<char> {
    any_is(seq![not_of(when), then])
}

/// `(ite c a b)` for truth values, in the fewest words.
pub open spec fn chosen_truth(condition: Seq<char>, then: Seq<char>, otherwise: Seq<char>) -> Seq<char> {
    if condition == "true"@ || then == otherwise {
        then
    } else if condition == "false"@ {
        otherwise
    } else if then == "true"@ {
        any_is(seq![condition, otherwise])
    } else if then == "false"@ {
        all_are(seq![not_of(condition), otherwise])
    } else if otherwise == "true"@ {
        implies_of(condition, then)
    } else if otherwise == "false"@ {
        all_are(seq![condition, then])
    } else {
        ite_of(condition, then, otherwise)
    }
}

/// Each of these as text.
pub open spec fn texts_of(items: Seq<&str>) -> Seq<Seq<char>> {
    items.map_values(|item: &str| item@)
}
@*/

/// How many letters this text holds, which is never all a `usize` can count in a text as short as an opening.
fn letters_of(text: &str) -> usize /*@ named count @*/
/*@
    requires
        text@.len() < usize::MAX,
    ensures
        count == text@.len(),
@*/ {
    let mut count: usize = 0;
    for _letter in /*@ it: @*/ text.chars()
    /*@
        invariant
            it.seq() == text@,
            text@.len() < usize::MAX,
            count == it.index@,
    @*/
    {
        count = count.saturating_add(1);
    }
    count
}

/// What is between these letters and this text's end, if it opens with them and closes a list.
fn inside(one: &str, opening: &str, letters: usize) -> Option<String> /*@ named under @*/
/*@
    requires
        letters == opening@.len(),
    ensures
        match under {
            Some(text) => is_inside(one@, opening@) && text@ == what_is_inside(one@, opening@),
            None => !is_inside(one@, opening@),
        },
@*/ {
    if !starts_with(one, opening) {
        return None;
    }
    let mut passed: usize = 0;
    let mut rest = String::new();
    /*@ let ghost from = letters as int; @*/
    for letter in /*@ it: @*/ one.chars()
    /*@
        invariant
            it.seq() == one@,
            one@.len() >= from,
            from == letters as int,
            passed <= letters,
            passed < letters ==> passed == it.index@,
            passed == letters ==> it.index@ >= from,
            it.index@ <= from ==> rest@.len() == 0,
            it.index@ <= from ==> passed == it.index@,
            it.index@ >= from ==> rest@ == one@.subrange(from, it.index@ as int),
    @*/
    {
        /*@ let ghost here = it.index@ as int; @*/
        if passed < letters {
            passed = passed.saturating_add(1);
            /*@ proof { assert(one@.subrange(from, from) =~= Seq::<char>::empty()); } @*/
        } else {
            rest.push(letter);
            /*@ proof { assert(rest@ =~= one@.subrange(from, here + 1)); } @*/
        }
    }
    /*@ let ghost whole = rest@; @*/
    /*@ proof { assert(whole == one@.subrange(from, one@.len() as int)); } @*/
    match rest.pop() {
        Some(')') => {
            /*@
            proof {
                assert(whole.last() == one@.last());
                assert(rest@ =~= what_is_inside(one@, opening@));
            }
            @*/
            Some(rest)
        }
        _ => {
            /*@
            proof {
                if whole.len() > 0 {
                    assert(whole.last() == one@.last());
                }
            }
            @*/
            None
        }
    }
}

/// Not this.
pub fn not_text(one: &str) -> String /*@ named text @*/
/*@
    ensures
        text@ == not_of(one@),
@*/ {
    if one == "true" {
        return "false".to_string();
    }
    if one == "false" {
        return "true".to_string();
    }
    // What is under one `not` is one term, since `one` is.
    /*@ proof { reveal_strlit("(not "); } @*/
    if let Some(under) = inside(one, "(not ", letters_of("(not ")) {
        return under;
    }
    let mut text = "(not ".to_string();
    text.push_str(one);
    text.push(')');
    /*@ proof { assert(text@ =~= "(not "@ + one@ + ")"@) by { reveal_strlit(")"); reveal_strlit("(not "); } } @*/
    text
}

/// Whether one of these is this text.
fn holds_text(kept: &[&str], item: &str) -> bool /*@ named holds @*/
/*@
    ensures
        holds == texts_of(kept@).contains(item@),
@*/ {
    let mut at: usize = 0;
    while at < kept.len()
    /*@
        invariant
            at <= kept@.len(),
            forall|place: int| 0 <= place < at ==> kept@[place]@ != item@,
        decreases kept@.len() - at,
    @*/
    {
        let said_it = match kept.get(at) {
            Some(said) => *said == item,
            None => false,
        };
        if said_it {
            /*@ proof { assert(texts_of(kept@)[at as int] == item@); } @*/
            return true;
        }
        at = at.saturating_add(1);
    }
    /*@
    proof {
        if texts_of(kept@).contains(item@) {
            let place = choose|place: int| 0 <= place < texts_of(kept@).len() && texts_of(kept@)[place] == item@;
            assert(kept@[place]@ == item@);
        }
    }
    @*/
    false
}

/// A list of truth values under one operator, with its identity left out, and what settles it standing for the whole.
fn under_one_operator(items: &[&str], word: &str, identity: &str, settles: &str) -> String /*@ named text @*/
/*@
    ensures
        text@ == one_operator(texts_of(items@), word@, identity@, settles@),
@*/ {
    /*@ let ghost said = texts_of(items@); @*/
    let mut kept: Vec<&str> = Vec::new();
    let mut at: usize = 0;
    while at < items.len()
    /*@
        invariant
            at <= items@.len(),
            said == texts_of(items@),
            said.len() == items@.len(),
            forall|place: int| 0 <= place < at ==> said[place] != settles@,
            texts_of(kept@) == kept_of(said, identity@, at as int),
        decreases items@.len() - at,
    @*/
    {
        let Some(item) = items.get(at) else {
            return String::new();
        };
        /*@ proof { assert(said[at as int] == (*item)@); } @*/
        if *item == settles {
            /*@ proof { assert(said.contains(settles@)) by { assert(said[at as int] == settles@); } } @*/
            return settles.to_string();
        }
        /*@ let ghost before = kept@; @*/
        if *item != identity && !holds_text(kept.as_slice(), item) {
            kept.push(*item);
            /*@ proof { assert(texts_of(kept@) =~= texts_of(before).push((*item)@)); } @*/
        }
        at = at.saturating_add(1);
    }
    /*@
    proof {
        assert(at == items@.len());
        assert(!said.contains(settles@));
        assert(said.len() as int == at as int);
    }
    @*/
    let count = kept.len();
    if count == 0 {
        return identity.to_string();
    }
    if count == 1 {
        /*@ proof { assert(texts_of(kept@)[0] == kept@[0]@); } @*/
        return match kept.first() {
            Some(one) => (*one).to_string(),
            None => identity.to_string(),
        };
    }
    let mut text = String::new();
    text.push('(');
    text.push_str(word);
    let mut place: usize = 0;
    /*@ let ghost opened = text@; @*/
    while place < kept.len()
    /*@
        invariant
            place <= kept@.len(),
            text@ == opened + (if place == 0 { Seq::<char>::empty() } else { seq![' '] + spaced(texts_of(kept@.take(place as int))) }),
        decreases kept@.len() - place,
    @*/
    {
        let Some(item) = kept.get(place) else {
            return String::new();
        };
        text.push(' ');
        text.push_str(item);
        /*@
        proof {
            let done = kept@.take(place as int + 1);
            assert(done.drop_last() =~= kept@.take(place as int));
            assert(texts_of(done).drop_last() =~= texts_of(kept@.take(place as int)));
            assert(texts_of(done).last() == (*item)@);
            if place == 0 {
                assert(texts_of(done).len() == 1);
                assert(spaced(texts_of(done)) == (*item)@);
                assert(text@ =~= opened + (seq![' '] + spaced(texts_of(done))));
            } else {
                assert(spaced(texts_of(done)) == spaced(texts_of(kept@.take(place as int))) + seq![' '] + (*item)@);
                assert(text@ =~= opened + (seq![' '] + spaced(texts_of(done))));
            }
        }
        @*/
        place = place.saturating_add(1);
    }
    text.push(')');
    /*@
    proof {
        assert(place == kept@.len());
        assert(kept@.take(kept@.len() as int) =~= kept@);
        assert(text@ =~= seq!['('] + word@ + seq![' '] + spaced(texts_of(kept@)) + seq![')']);
    }
    @*/
    text
}

/// All of these.
pub fn all_of(items: &[&str]) -> String /*@ named text @*/
/*@
    ensures
        text@ == all_are(texts_of(items@)),
@*/ {
    under_one_operator(items, "and", "true", "false")
}

/// One of these.
pub fn any_of(items: &[&str]) -> String /*@ named text @*/
/*@
    ensures
        text@ == any_is(texts_of(items@)),
@*/ {
    under_one_operator(items, "or", "false", "true")
}

/// If the first, the second.
pub fn implies_text(when: &str, then: &str) -> String /*@ named text @*/
/*@
    ensures
        text@ == implies_of(when@, then@),
@*/ {
    let not_when = not_text(when);
    let items = [not_when.as_str(), then];
    /*@ proof { assert(texts_of(items@) =~= seq![not_of(when@), then@]); } @*/
    any_of(items.as_slice())
}

/// `(ite c a b)` for truth values, in the fewest words.
pub fn choose_truth(condition: &str, then: &str, otherwise: &str) -> String /*@ named text @*/
/*@
    ensures
        text@ == chosen_truth(condition@, then@, otherwise@),
@*/ {
    if condition == "true" || then == otherwise {
        return then.to_string();
    }
    if condition == "false" {
        return otherwise.to_string();
    }
    if then == "true" {
        let items = [condition, otherwise];
        /*@ proof { assert(texts_of(items@) =~= seq![condition@, otherwise@]); } @*/
        return any_of(items.as_slice());
    }
    if then == "false" {
        let not_condition = not_text(condition);
        let items = [not_condition.as_str(), otherwise];
        /*@ proof { assert(texts_of(items@) =~= seq![not_of(condition@), otherwise@]); } @*/
        return all_of(items.as_slice());
    }
    if otherwise == "true" {
        return implies_text(condition, then);
    }
    if otherwise == "false" {
        let items = [condition, then];
        /*@ proof { assert(texts_of(items@) =~= seq![condition@, then@]); } @*/
        return all_of(items.as_slice());
    }
    ite_text(condition, then, otherwise)
}

/*@
/// A digit's character.
pub open spec fn digit_char(digit: nat) -> char {
    if digit == 0 {
        '0'
    } else if digit == 1 {
        '1'
    } else if digit == 2 {
        '2'
    } else if digit == 3 {
        '3'
    } else if digit == 4 {
        '4'
    } else if digit == 5 {
        '5'
    } else if digit == 6 {
        '6'
    } else if digit == 7 {
        '7'
    } else if digit == 8 {
        '8'
    } else {
        '9'
    }
}

/// A number not below zero in decimal digits.
pub open spec fn decimal_of(number: nat) -> Seq<char>
    decreases number,
{
    if number < 10 {
        seq![digit_char(number)]
    } else {
        decimal_of(number / 10).push(digit_char(number % 10))
    }
}

/// A number as the text of a literal.
pub open spec fn number_written(number: int) -> Seq<char> {
    if number < 0 {
        "(- "@ + decimal_of((-number) as nat) + ")"@
    } else {
        decimal_of(number as nat)
    }
}

/// The number a word says, if it is one and the checker's arithmetic holds it.
pub open spec fn number_in_word(text: Seq<char>) -> Option<int> {
    let b = encode_utf8(text);
    if number_word(b) {
        number_in_range(b, i128::MIN as int, i128::MAX as int)
    } else {
        None
    }
}

/// The number this text is, if it is a literal.
pub open spec fn number_said(text: Seq<char>) -> Option<int> {
    if is_inside(text, "(- "@) {
        match number_in_word(what_is_inside(text, "(- "@)) {
            Some(value) => if value == i128::MIN as int { None } else { Some(-value) },
            None => None,
        }
    } else {
        number_in_word(text)
    }
}

/// Is this text one literal of a sum with no payload or a text's, each of which differs from any other of its sort?
pub open spec fn is_distinct_literal(text: Seq<char>) -> bool {
    !text.contains(' ') && (has_prefix(text, "c_"@) || has_prefix(text, "t_"@))
}

/// Are these two equal, in the fewest words? `truth_valued` says they are truth values.
pub open spec fn equal_of(one: Seq<char>, two: Seq<char>, truth_valued: bool) -> Seq<char> {
    if one == two {
        "true"@
    } else if number_said(one) is Some && number_said(two) is Some {
        if number_said(one) == number_said(two) { "true"@ } else { "false"@ }
    } else if is_distinct_literal(one) && is_distinct_literal(two) {
        "false"@
    } else if truth_valued && one == "true"@ {
        two
    } else if truth_valued && two == "true"@ {
        one
    } else {
        "(= "@ + one + " "@ + two + ")"@
    }
}

/// A call of this word on two texts.
pub open spec fn two_call(word: Seq<char>, one: Seq<char>, two: Seq<char>) -> Seq<char> {
    seq!['('] + word + seq![' '] + one + seq![' '] + two + seq![')']
}

/// An operation on two numbers, worked out when both are literals and the answer fits.
pub open spec fn worked_out(word: Seq<char>, a: int, b: int) -> Option<int> {
    let answer = if word == "+"@ {
        a + b
    } else if word == "-"@ {
        a - b
    } else {
        a * b
    };
    if (word == "+"@ || word == "-"@ || word == "*"@) && i128::MIN <= answer <= i128::MAX {
        Some(answer)
    } else {
        None
    }
}

/// An operation on two numbers, as text.
pub open spec fn arithmetic_of(word: Seq<char>, one: Seq<char>, two: Seq<char>) -> Seq<char> {
    match (number_said(one), number_said(two)) {
        (Some(a), Some(b)) => match worked_out(word, a, b) {
            Some(answer) => number_written(answer),
            None => two_call(word, one, two),
        },
        _ => two_call(word, one, two),
    }
}

/// A comparison of two numbers, settled when both are literals.
pub open spec fn comparison_of(less: bool, one: Seq<char>, two: Seq<char>) -> Seq<char> {
    match (number_said(one), number_said(two)) {
        (Some(a), Some(b)) => if (if less { a < b } else { a <= b }) { "true"@ } else { "false"@ },
        _ => two_call(if less { "<"@ } else { "<="@ }, one, two),
    }
}

/// That a count is not below zero.
pub open spec fn at_least_none_of(count: Seq<char>) -> Seq<char> {
    match number_said(count) {
        Some(number) => if number < 0 { "false"@ } else { "true"@ },
        None => two_call(">="@, count, "0"@),
    }
}

/// How far apart two moments are.
pub open spec fn between_of(one: Seq<char>, two: Seq<char>) -> Seq<char> {
    "(ite "@ + two_call("<"@, one, two) + " "@ + two_call("-"@, two, one) + " "@ + two_call("-"@, one, two) + ")"@
}
@*/

/*@
/// A word on one text.
pub open spec fn one_call(word: Seq<char>, one: Seq<char>) -> Seq<char> {
    seq!['('] + word + seq![' '] + one + seq![')']
}

/// A word on these texts: alone, if there are none.
pub open spec fn call_of(word: Seq<char>, args: Seq<Seq<char>>) -> Seq<char> {
    if args.len() == 0 {
        word
    } else {
        seq!['('] + word + seq![' '] + spaced(args) + seq![')']
    }
}

/// Whether a value was made by this constructor.
pub open spec fn tester_of(constructor: Seq<char>, of: Seq<char>) -> Seq<char> {
    "((_ is "@ + constructor + ") "@ + of + ")"@
}

/// That this holds of every value of this sort, or of some value of it.
pub open spec fn bound_of(every: bool, name: Seq<char>, sort: Seq<char>, body: Seq<char>) -> Seq<char> {
    seq!['('] + (if every { "forall"@ } else { "exists"@ }) + " (("@ + name + " "@ + sort + ")) "@ + body + ")"@
}

/// One of two values, by a condition.
pub open spec fn ite_of(condition: Seq<char>, then: Seq<char>, otherwise: Seq<char>) -> Seq<char> {
    "(ite "@ + condition + " "@ + then + " "@ + otherwise + ")"@
}
@*/

/// The number this word says, if it is one and the checker's arithmetic holds it.
fn number_in_word_of(text: &str) -> Option<i128> /*@ named number @*/
/*@
    ensures
        match number {
            Some(value) => number_in_word(text@) == Some(value as int),
            None => number_in_word(text@) is None,
        },
@*/ {
    if !is_number_of_any_size(text) {
        return None;
    }
    number_of_this_word(text)
}

/// The number this text is, if it is a literal.
pub fn literal_number(text: &str) -> Option<i128> /*@ named number @*/
/*@
    ensures
        match number {
            Some(value) => number_said(text@) == Some(value as int),
            None => number_said(text@) is None,
        },
@*/ {
    /*@ proof { reveal_strlit("(- "); } @*/
    if let Some(negative) = inside(text, "(- ", letters_of("(- ")) {
        let value = number_in_word_of(negative.as_str())?;
        return 0i128.checked_sub(value);
    }
    number_in_word_of(text)
}

/// A digit's character.
fn digit_character(digit: u128) -> char /*@ named letter @*/
/*@
    requires
        digit < 10,
    ensures
        letter == digit_char(digit as nat),
@*/ {
    match digit {
        0 => '0',
        1 => '1',
        2 => '2',
        3 => '3',
        4 => '4',
        5 => '5',
        6 => '6',
        7 => '7',
        8 => '8',
        _ => '9',
    }
}

/// Writes a number not below zero in decimal digits: the digits past the first gathered from the last, then all of them in
/// order, with no call to itself.
fn push_decimal(number: u128, out: &mut String)
/*@
    ensures
        final(out)@ == old(out)@ + decimal_of(number as nat),
@*/
{
    let mut rest = number;
    let mut after: Vec<char> = Vec::new();
    while rest / 10 > 0
    /*@
        invariant
            decimal_of(number as nat) == decimal_of(rest as nat) + after@,
        decreases rest,
    @*/
    {
        /*@ let ghost (was, held) = (rest, after@); @*/
        let digit = digit_character(rest % 10);
        after.insert(0, digit);
        rest /= 10;
        /*@
        proof {
            assert(was >= 10);
            assert((rest as nat) == (was as nat) / 10);
            assert(((was % 10) as nat) == (was as nat) % 10);
            assert(decimal_of(was as nat) == decimal_of(rest as nat).push(digit));
            assert(after@ =~= seq![digit] + held);
            assert(decimal_of(rest as nat) + after@ =~= decimal_of(rest as nat).push(digit) + held);
        }
        @*/
    }
    /*@ proof { assert(rest < 10); } @*/
    let first = digit_character(rest);
    /*@ proof { assert(decimal_of(rest as nat) =~= seq![first]); } @*/
    out.push(first);
    let mut at: usize = 0;
    while at < after.len()
    /*@
        invariant
            at <= after@.len(),
            decimal_of(number as nat) == seq![first] + after@,
            out@ == old(out)@ + seq![first] + after@.take(at as int),
        decreases after@.len() - at,
    @*/
    {
        if let Some(digit) = after.get(at) {
            /*@ let ghost before = out@; @*/
            out.push(*digit);
            /*@ proof { assert(after@.take(at + 1) =~= after@.take(at as int).push(*digit)); } @*/
        }
        at = at.saturating_add(1);
    }
    /*@ proof { assert(after@.take(after@.len() as int) =~= after@); } @*/
}

/// A number as the text of a literal.
pub fn number_text(number: i128) -> String /*@ named text @*/
/*@
    ensures
        text@ == number_written(number as int),
@*/ {
    let mut text = String::new();
    if number < 0 {
        // Its magnitude, which is one past what `i128` holds for the least of them.
        let Some(below) = number.checked_add(1) else {
            return text;
        };
        let Some(held) = 0i128.checked_sub(below) else {
            return text;
        };
        let Ok(held) = u128::try_from(held) else {
            return text;
        };
        let Some(magnitude) = held.checked_add(1) else {
            return text;
        };
        /*@ proof { assert(magnitude as int == -(number as int)); } @*/
        text.push_str("(- ");
        push_decimal(magnitude, &mut text);
        text.push(')');
        /*@
        proof {
            reveal_strlit("(- ");
            reveal_strlit(")");
            assert(text@ =~= number_written(number as int));
        }
        @*/
    } else {
        let Ok(magnitude) = u128::try_from(number) else {
            return text;
        };
        /*@ proof { assert(magnitude as int == number as int); } @*/
        push_decimal(magnitude, &mut text);
        /*@ proof { assert(text@ =~= number_written(number as int)); } @*/
    }
    text
}

/// Whether this text holds a space.
fn holds_a_space(text: &str) -> bool /*@ named holds @*/
/*@
    ensures
        holds == text@.contains(' '),
@*/ {
    for letter in /*@ it: @*/ text.chars()
    /*@
        invariant
            it.seq() == text@,
            forall|place: int| 0 <= place < it.index@ ==> text@[place] != ' ',
    @*/
    {
        if letter == ' ' {
            /*@ proof { assert(text@[it.index@ as int] == ' '); } @*/
            return true;
        }
    }
    false
}

/// Is this text one literal of a sum with no payload or a text's, each of which differs from any other of its sort?
fn is_a_distinct_literal(text: &str) -> bool /*@ named literal @*/
/*@
    ensures
        literal == is_distinct_literal(text@),
@*/ {
    !holds_a_space(text) && (starts_with(text, "c_") || starts_with(text, "t_"))
}

/// A call of this word on two texts.
pub fn two_call_text(word: &str, one: &str, two: &str) -> String /*@ named text @*/
/*@
    ensures
        text@ == two_call(word@, one@, two@),
@*/ {
    let mut text = String::new();
    text.push('(');
    text.push_str(word);
    text.push(' ');
    text.push_str(one);
    text.push(' ');
    text.push_str(two);
    text.push(')');
    /*@ proof { assert(text@ =~= two_call(word@, one@, two@)); } @*/
    text
}

/// Are these two equal, in the fewest words? `truth_valued` says they are truth values.
pub fn equal_words(one: &str, two: &str, truth_valued: bool) -> String /*@ named text @*/
/*@
    ensures
        text@ == equal_of(one@, two@, truth_valued),
@*/ {
    if one == two {
        return "true".to_string();
    }
    if let (Some(first), Some(second)) = (literal_number(one), literal_number(two)) {
        return if first == second {
            "true".to_string()
        } else {
            "false".to_string()
        };
    }
    if is_a_distinct_literal(one) && is_a_distinct_literal(two) {
        return "false".to_string();
    }
    if truth_valued {
        if one == "true" {
            return two.to_string();
        }
        if two == "true" {
            return one.to_string();
        }
    }
    let text = two_call_text("=", one, two);
    /*@
    proof {
        reveal_strlit("=");
        reveal_strlit("(= ");
        reveal_strlit(" ");
        reveal_strlit(")");
        assert(text@ =~= "(= "@ + one@ + " "@ + two@ + ")"@);
    }
    @*/
    text
}

/// The answer of an operation on two numbers, if there is one that fits.
fn worked_out_of(word: &str, a: i128, b: i128) -> Option<i128> /*@ named answer @*/
/*@
    ensures
        match answer {
            Some(value) => worked_out(word@, a as int, b as int) == Some(value as int),
            None => worked_out(word@, a as int, b as int) is None,
        },
@*/ {
    if word == "+" {
        a.checked_add(b)
    } else if word == "-" {
        a.checked_sub(b)
    } else if word == "*" {
        a.checked_mul(b)
    } else {
        None
    }
}

/// An operation on two numbers, as text.
pub fn arithmetic_text(word: &str, one: &str, two: &str) -> String /*@ named text @*/
/*@
    ensures
        text@ == arithmetic_of(word@, one@, two@),
@*/ {
    let answer = match (literal_number(one), literal_number(two)) {
        (Some(a), Some(b)) => worked_out_of(word, a, b),
        _ => None,
    };
    match answer {
        Some(answer) => number_text(answer),
        None => two_call_text(word, one, two),
    }
}

/// A comparison of two numbers, as text.
pub fn comparison_text(less: bool, one: &str, two: &str) -> String /*@ named text @*/
/*@
    ensures
        text@ == comparison_of(less, one@, two@),
@*/ {
    if let (Some(a), Some(b)) = (literal_number(one), literal_number(two)) {
        let holds = if less { a < b } else { a <= b };
        return if holds { "true".to_string() } else { "false".to_string() };
    }
    two_call_text(if less { "<" } else { "<=" }, one, two)
}

/// That a count is not below zero.
pub fn at_least_none_text(count: &str) -> String /*@ named text @*/
/*@
    ensures
        text@ == at_least_none_of(count@),
@*/ {
    match literal_number(count) {
        Some(number) => {
            if number < 0 {
                "false".to_string()
            } else {
                "true".to_string()
            }
        }
        None => two_call_text(">=", count, "0"),
    }
}

/// A word on one text.
pub fn one_call_text(word: &str, one: &str) -> String /*@ named text @*/
/*@
    ensures
        text@ == one_call(word@, one@),
@*/ {
    let mut text = String::new();
    text.push('(');
    text.push_str(word);
    text.push(' ');
    text.push_str(one);
    text.push(')');
    /*@ proof { assert(text@ =~= one_call(word@, one@)); } @*/
    text
}

/// A word on these texts: alone, if there are none.
pub fn call_text_of(word: &str, args: &[&str]) -> String /*@ named text @*/
/*@
    ensures
        text@ == call_of(word@, texts_of(args@)),
@*/ {
    if args.is_empty() {
        /*@ proof { assert(texts_of(args@).len() == 0); } @*/
        return word.to_string();
    }
    let mut text = String::new();
    text.push('(');
    text.push_str(word);
    /*@ let ghost opened = text@; @*/
    let mut place: usize = 0;
    while place < args.len()
    /*@
        invariant
            place <= args@.len(),
            args@.len() > 0,
            text@ == opened + (if place == 0 { Seq::<char>::empty() } else { seq![' '] + spaced(texts_of(args@.take(place as int))) }),
        decreases args@.len() - place,
    @*/
    {
        let Some(item) = args.get(place) else {
            return String::new();
        };
        text.push(' ');
        text.push_str(item);
        /*@
        proof {
            let done = args@.take(place as int + 1);
            assert(done.drop_last() =~= args@.take(place as int));
            assert(texts_of(done).drop_last() =~= texts_of(args@.take(place as int)));
            assert(texts_of(done).last() == (*item)@);
            if place == 0 {
                assert(texts_of(done).len() == 1);
                assert(spaced(texts_of(done)) == (*item)@);
            } else {
                assert(spaced(texts_of(done)) == spaced(texts_of(args@.take(place as int))) + seq![' '] + (*item)@);
            }
            assert(text@ =~= opened + (seq![' '] + spaced(texts_of(done))));
        }
        @*/
        place = place.saturating_add(1);
    }
    text.push(')');
    /*@
    proof {
        assert(args@.take(args@.len() as int) =~= args@);
        assert(text@ =~= call_of(word@, texts_of(args@)));
    }
    @*/
    text
}

/// Whether a value was made by this constructor.
pub fn tester_text(constructor: &str, of: &str) -> String /*@ named text @*/
/*@
    ensures
        text@ == tester_of(constructor@, of@),
@*/ {
    let mut text = "((_ is ".to_string();
    text.push_str(constructor);
    text.push_str(") ");
    text.push_str(of);
    text.push(')');
    /*@
    proof {
        reveal_strlit(") ");
        reveal_strlit(")");
        assert(text@ =~= tester_of(constructor@, of@));
    }
    @*/
    text
}

/// That this holds of every value of this sort, or of some value of it.
pub fn bound_text(every: bool, name: &str, sort: &str, body: &str) -> String /*@ named text @*/
/*@
    ensures
        text@ == bound_of(every, name@, sort@, body@),
@*/ {
    let mut text = String::new();
    text.push('(');
    text.push_str(if every { "forall" } else { "exists" });
    text.push_str(" ((");
    text.push_str(name);
    text.push(' ');
    text.push_str(sort);
    text.push_str(")) ");
    text.push_str(body);
    text.push(')');
    /*@
    proof {
        reveal_strlit(" ((");
        reveal_strlit(" ");
        reveal_strlit(")) ");
        reveal_strlit(")");
        assert(text@ =~= bound_of(every, name@, sort@, body@));
    }
    @*/
    text
}

/// One of two values, by a condition.
pub fn ite_text(condition: &str, then: &str, otherwise: &str) -> String /*@ named text @*/
/*@
    ensures
        text@ == ite_of(condition@, then@, otherwise@),
@*/ {
    let mut text = "(ite ".to_string();
    text.push_str(condition);
    text.push(' ');
    text.push_str(then);
    text.push(' ');
    text.push_str(otherwise);
    text.push(')');
    /*@
    proof {
        reveal_strlit(" ");
        reveal_strlit(")");
        assert(text@ =~= ite_of(condition@, then@, otherwise@));
    }
    @*/
    text
}

/// How far apart two moments are.
pub fn between_text(one: &str, two: &str) -> String /*@ named text @*/
/*@
    ensures
        text@ == between_of(one@, two@),
@*/ {
    let mut text = "(ite ".to_string();
    let less = two_call_text("<", one, two);
    let later = two_call_text("-", two, one);
    let earlier = two_call_text("-", one, two);
    text.push_str(less.as_str());
    text.push(' ');
    text.push_str(later.as_str());
    text.push(' ');
    text.push_str(earlier.as_str());
    text.push(')');
    /*@
    proof {
        reveal_strlit(" ");
        reveal_strlit(")");
        assert(text@ =~= between_of(one@, two@));
    }
    @*/
    text
}

/*@ } @*/

/// Each of these, as text to read.
pub fn as_texts(items: &[String]) -> Vec<&str> {
    items.iter().map(String::as_str).collect()
}
