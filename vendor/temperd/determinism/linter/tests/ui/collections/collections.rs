//@ compile-flags: --crate-type=lib
//@no-rustfix: review-only diagnostics intentionally remain after fixes.

use std::collections::{HashMap, HashSet};

#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn takes_map(_m: HashMap<u8, u8>) {}
//~^ ERROR: use of nondeterministic `std::collections::HashMap`

#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn takes_set(_s: HashSet<u8>) {}
//~^ ERROR: use of nondeterministic `std::collections::HashSet`

// A binding is flagged too: the type is what carries the nondeterminism.
#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn local_map() {
    let _m: HashMap<u8, u8> = HashMap::new();
    //~^ ERROR: use of nondeterministic `std::collections::HashMap`
    //~| ERROR: use of nondeterministic `std::collections::HashMap`
}
