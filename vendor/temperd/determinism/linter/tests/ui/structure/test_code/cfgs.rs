//@ compile-flags: --crate-type=lib -Dstructure
//@ rustc-env: CARGO_PKG_NAME=temper-sim
//
// `test` is refused however it is asked after, true or false, and in macro output.

#[cfg(test)]
//~^ ERROR: unexpected `cfg` condition name: `test`
mod only_under_test {}

#[cfg(not(test))]
//~^ ERROR: unexpected `cfg` condition name: `test`
pub fn only_outside_test() {}

#[cfg_attr(test, derive(Debug))]
//~^ ERROR: unexpected `cfg` condition name: `test`
pub struct Derived;

pub fn in_an_expression() -> bool {
    cfg!(test)
    //~^ ERROR: unexpected `cfg` condition name: `test`
}

macro_rules! wrote_by_a_macro {
    () => {
        #[cfg(test)]
        //~^ ERROR: unexpected `cfg` condition name: `test`
        mod generated {}
    };
}
wrote_by_a_macro!();

#[cfg(doctest)]
//~^ ERROR: unexpected `cfg` condition name: `doctest`
pub struct OnlyForDoctests;
