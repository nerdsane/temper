//@ compile-flags: --crate-type=lib -Dstructure_suppression
//@ rustc-env: CARGO_PKG_NAME=temper-io
//
// rustc's lint pass does not hand these to a lint, and each of them lowers one all the same.
pub fn type_parameter<#[allow(non_camel_case_types)] t>(_: t) {}
//~^ ERROR: lowers a lint, in a crate that holds every rule without exception

pub fn lifetime_parameter<#[allow(unused_lifetimes)] 'a>() {}
//~^ ERROR: lowers a lint, in a crate that holds every rule without exception

pub struct ConstParameter<#[allow(unused_variables)] const N: usize = { let unused = 1; 1 }>;
//~^ ERROR: lowers a lint, in a crate that holds every rule without exception

pub struct OnAStruct<#[allow(non_camel_case_types)] t>(t);
//~^ ERROR: lowers a lint, in a crate that holds every rule without exception

pub struct OnAnImpl<T>(T);
impl<#[allow(non_camel_case_types)] t> OnAnImpl<t> {}
//~^ ERROR: lowers a lint, in a crate that holds every rule without exception

pub type OnAnAlias<#[allow(non_camel_case_types)] t> = Vec<t>;
//~^ ERROR: lowers a lint, in a crate that holds every rule without exception

pub fn in_a_for() where for<#[allow(unused_lifetimes)] 'a> u8: Copy {}
//~^ ERROR: lowers a lint, in a crate that holds every rule without exception

pub struct Fields {
    pub x: u8,
}
pub fn on_a_pattern_field(fields: Fields) {
    let Fields { #[allow(unused_variables)] x } = fields;
    //~^ ERROR: lowers a lint, in a crate that holds every rule without exception
}

std::thread_local! {
//~^ ERROR: lowers a lint, in a crate that holds every rule without exception
    #[allow(non_upper_case_globals)]
    pub static through_the_standard_library: u8 = 0;
}

std::thread_local! {
//~^ ERROR: lowers a lint, in a crate that holds every rule without exception
    #[expect(non_upper_case_globals)]
    pub static expected_through_the_standard_library: u8 = 0;
}

std::thread_local! {
//~^ ERROR: lowers a lint, in a crate that holds every rule without exception
    #[warn(non_upper_case_globals)]
    pub static warned_through_the_standard_library: u8 = 0;
    //~^ WARN: constant `warned_through_the_standard_library` should have an upper case name
}
