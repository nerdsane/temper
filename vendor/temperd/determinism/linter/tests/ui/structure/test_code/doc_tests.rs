//@ compile-flags: --crate-type=lib -Dstructure_test_code
//@ rustc-env: CARGO_PKG_NAME=temper-sim
//
// `cargo test --doc` compiles and runs these, with no `#[test]` for anything else to see.

/// ```
//~^ ERROR: a code block in a doc comment, which `cargo test --doc` runs
/// assert!(false);
/// ```
//~^ ERROR: a code block in a doc comment, which `cargo test --doc` runs
pub fn fenced() {}

/// ~~~
//~^ ERROR: a code block in a doc comment, which `cargo test --doc` runs
/// assert!(false);
/// ~~~
//~^ ERROR: a code block in a doc comment, which `cargo test --doc` runs
pub fn fenced_with_tildes() {}

///     assert!(false);
//~^ ERROR: a code block in a doc comment, which `cargo test --doc` runs
pub fn indented() {}

/// - in a list
///
///   ```
//~^ ERROR: a code block in a doc comment, which `cargo test --doc` runs
///   assert!(false);
///   ```
//~^ ERROR: a code block in a doc comment, which `cargo test --doc` runs
pub fn in_a_list() {}

/// > ```
//~^ ERROR: a code block in a doc comment, which `cargo test --doc` runs
/// > assert!(false);
/// > ```
//~^ ERROR: a code block in a doc comment, which `cargo test --doc` runs
pub fn in_a_quote() {}

#[doc = "```\nassert!(false);\n```"]
//~^ ERROR: a code block in a doc comment, which `cargo test --doc` runs
pub fn by_an_attribute() {}

#[doc = include_str!("doc_test.md")]
//~^ ERROR: a code block in a doc comment, which `cargo test --doc` runs
pub fn from_a_file() {}

macro_rules! documented {
    () => {
        #[doc = "```"]
        pub fn from_a_macro() {}
    };
}
documented!();
//~^ ERROR: a code block in a doc comment, which `cargo test --doc` runs

pub mod inside {
    //! ```
    //~^ ERROR: a code block in a doc comment, which `cargo test --doc` runs
    //! assert!(false);
    //! ```
    //~^ ERROR: a code block in a doc comment, which `cargo test --doc` runs
}

pub struct Fields {
    /// ```
    //~^ ERROR: a code block in a doc comment, which `cargo test --doc` runs
    /// assert!(false);
    /// ```
    //~^ ERROR: a code block in a doc comment, which `cargo test --doc` runs
    pub on_a_field: u8,
}

/// Words, `code` and a list:
/// - one
///   two
pub fn only_words() {}
