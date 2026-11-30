//@ compile-flags: --crate-type=lib -Dstructure --cfg=from_the_command_line
//@ rustc-env: CARGO_PKG_NAME=temper-kernel
//
// No `cfg` but what is listed, set or not, asked after in any way.

#[cfg(unix)]
//~^ ERROR: unexpected `cfg` condition name: `unix`
pub fn only_on_unix() {}

#[cfg(target_os = "linux")]
//~^ ERROR: unexpected `cfg` condition name: `target_os`
pub fn only_on_linux() {}

#[cfg(feature = "a_switch")]
//~^ ERROR: unexpected `cfg` condition name: `feature`
pub fn behind_a_feature() {}

#[cfg(from_the_command_line)]
//~^ ERROR: unexpected `cfg` condition name: `from_the_command_line`
pub fn behind_a_flag() {}

#[cfg_attr(debug_assertions, derive(Debug))]
//~^ ERROR: unexpected `cfg` condition name: `debug_assertions`
pub struct Derived;

pub fn in_an_expression() -> bool {
    cfg!(panic = "abort")
    //~^ ERROR: unexpected `cfg` condition name: `panic`
}

macro_rules! written_by_a_macro {
    () => {
        #[cfg(windows)]
        //~^ ERROR: unexpected `cfg` condition name: `windows`
        pub fn generated() {}
    };
}
written_by_a_macro!();

// `any` looks at every name, one that holds or not.
#[cfg(any(unix, windows))]
//~^ ERROR: unexpected `cfg` condition name: `unix`
//~| ERROR: unexpected `cfg` condition name: `windows`
pub fn either() {}
