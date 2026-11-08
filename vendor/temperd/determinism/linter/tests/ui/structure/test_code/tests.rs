//@ compile-flags: -Dstructure
//@ rustc-env: CARGO_PKG_NAME=temper-v2
//
// Each way of writing a test ends at the same place. The expansion of `#[test]`
// holds a `cfg(test)` of its own, so each is refused twice.

#[test]
//~^ ERROR: a test function
//~| ERROR: unexpected `cfg` condition name: `test`
fn plain() {}

#[tokio::test]
//~^ ERROR: a test function
//~| ERROR: unexpected `cfg` condition name: `test`
async fn async_runtime() {}

#[core::prelude::v1::test]
//~^ ERROR: a test function
//~| ERROR: unexpected `cfg` condition name: `test`
fn by_its_full_path() {}

use core::prelude::v1::test as renamed;
#[renamed]
//~^ ERROR: a test function
//~| ERROR: unexpected `cfg` condition name: `test`
fn renamed_on_import() {}

#[cfg_attr(all(), test)]
//~^ ERROR: a test function
//~| ERROR: unexpected `cfg` condition name: `test`
fn under_cfg_attr() {}

macro_rules! wrote_by_a_macro {
    ($name:ident) => {
        #[test]
        fn $name() {}
    };
}
wrote_by_a_macro!(generated);
//~^ ERROR: a test function
//~| ERROR: unexpected `cfg` condition name: `test`
