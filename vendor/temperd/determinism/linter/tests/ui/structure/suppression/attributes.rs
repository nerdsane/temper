//@ compile-flags: --crate-type=lib -Dstructure
//@ rustc-env: CARGO_PKG_NAME=temper-kernel
//
// Each of these lowers a lint, however it got here.
#![allow(dead_code)]
//~^ ERROR: lowers a lint

#[allow(unused_mut)]
//~^ ERROR: lowers a lint
fn plain() {}

#[expect(unused_mut)]
//~^ ERROR: lowers a lint
//~| ERROR: this lint expectation is unfulfilled
fn expected() {}

#[warn(unused_mut)]
//~^ ERROR: lowers a lint
fn warned() {}

#[cfg_attr(all(), allow(unused_mut))]
//~^ ERROR: lowers a lint
fn under_cfg_attr() {}

macro_rules! written_by_a_macro {
    () => {
        #[allow(unused_mut)]
        fn generated() {}
    };
}
written_by_a_macro!();
//~^ ERROR: lowers a lint

macro_rules! built_from_input {
    ($lowering:ident) => {
        #[$lowering(unused_mut)]
        fn from_input() {}
    };
}
built_from_input!(allow);
//~^ ERROR: lowers a lint

fn on_a_statement() {
    #[allow(unused_mut)]
    //~^ ERROR: lowers a lint
    let x = 1;
    drop(x);
}

#[automatically_derived]
//~^ ERROR: lowers a lint
impl Clone for Handwritten {
    fn clone(&self) -> Self {
        Self
    }
}
struct Handwritten;
