//! The text of what is true and false, as `sorted_terms` writes a question: not this, all of these, one of these,
//! one of two, and whether two things are equal. Each writes the operation in the fewest words a solver reads the
//! same way, so a question that doesn't change keeps its hash.
//!
//! `checks/49-core-proofs` proves each function here gives exactly the text its mark states (`not_of`, `all_are`,
//! `any_is`, `implies_of`, `chosen_truth`). What that text means is `text_means.rs`'s, which says of each that it means
//! what its operation means, as the reader of `checker/text.rs` reads it.

use alloc::string::{String, ToString};
use alloc::vec::Vec;

use crate::checker::text::starts_with;
/*@ use crate::checker::text::has_prefix; @*/
/*@ use vstd::std_specs::iter::*; @*/
/*@ use vstd::string::*; @*/

/*@ verus! { @*/

/*@
/// Whether this is one term under one `not`, as far as its letters say.
pub open spec fn under_not(one: Seq<char>) -> bool {
    one.len() >= 6 && has_prefix(one, "(not "@) && one.last() == ')'
}

/// What a `not` holds, if `under_not` says it holds one.
pub open spec fn what_is_under_not(one: Seq<char>) -> Seq<char> {
    one.subrange(5, one.len() - 1)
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
        "(ite "@ + condition + " "@ + then + " "@ + otherwise + ")"@
    }
}

/// Each of these as text.
pub open spec fn texts_of(items: Seq<&str>) -> Seq<Seq<char>> {
    items.map_values(|item: &str| item@)
}
@*/

/// What is under one `not`, if the letters say this is one term under one.
fn under_one_not(one: &str) -> Option<String> /*@ named under @*/
/*@
    ensures
        match under {
            Some(text) => under_not(one@) && text@ == what_is_under_not(one@),
            None => !under_not(one@),
        },
@*/ {
    /*@ proof { reveal_strlit("(not "); } @*/
    if !starts_with(one, "(not ") {
        return None;
    }
    let mut passed: usize = 0;
    let mut rest = String::new();
    for letter in /*@ it: @*/ one.chars()
    /*@
        invariant
            it.seq() == one@,
            one@.len() >= 5,
            passed <= 5,
            passed < 5 ==> passed == it.index@,
            passed == 5 ==> it.index@ >= 5,
            it.index@ <= 5 ==> rest@.len() == 0,
            it.index@ <= 5 ==> passed == it.index@,
            it.index@ >= 5 ==> rest@ == one@.subrange(5, it.index@ as int),
    @*/
    {
        /*@ let ghost here = it.index@ as int; @*/
        if passed < 5 {
            passed = passed.saturating_add(1);
            /*@ proof { assert(one@.subrange(5, 5) =~= Seq::<char>::empty()); } @*/
        } else {
            rest.push(letter);
            /*@ proof { assert(rest@ =~= one@.subrange(5, here + 1)); } @*/
        }
    }
    /*@ let ghost whole = rest@; @*/
    /*@ proof { assert(whole == one@.subrange(5, one@.len() as int)); } @*/
    match rest.pop() {
        Some(')') => {
            /*@
            proof {
                assert(whole.last() == one@.last());
                assert(rest@ =~= what_is_under_not(one@));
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
    if let Some(under) = under_one_not(one) {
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
    let mut text = "(ite ".to_string();
    text.push_str(condition);
    text.push(' ');
    text.push_str(then);
    text.push(' ');
    text.push_str(otherwise);
    text.push(')');
    /*@
    proof {
        reveal_strlit(")");
        reveal_strlit(" ");
        assert(text@ =~= "(ite "@ + condition@ + " "@ + then@ + " "@ + otherwise@ + ")"@);
    }
    @*/
    text
}

/*@ } @*/

/// Each of these, as text to read.
pub fn as_texts(items: &[String]) -> Vec<&str> {
    items.iter().map(String::as_str).collect()
}
