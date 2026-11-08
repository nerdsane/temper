//@ compile-flags: --crate-type=lib -Dstructure
//@ rustc-env: CARGO_PKG_NAME=temper-kernel
//
// However it is called, and whatever macro it is in.

pub fn methods(option: Option<u8>, result: Result<u8, u8>) {
    let _ = option.unwrap();
    //~^ ERROR: reaches `core::option::Option::unwrap`
    let _ = option.expect("x");
    //~^ ERROR: reaches `core::option::Option::expect`
    let _ = result.unwrap();
    //~^ ERROR: reaches `core::result::Result::unwrap`
    let _ = result.expect("x");
    //~^ ERROR: reaches `core::result::Result::expect`
    let _ = result.unwrap_err();
    //~^ ERROR: reaches `core::result::Result::unwrap_err`
    let _ = result.expect_err("x");
    //~^ ERROR: reaches `core::result::Result::expect_err`
}

pub fn by_their_paths(option: Option<u8>) {
    let _ = Option::unwrap(option);
    //~^ ERROR: reaches `core::option::Option::unwrap`
    let _ = Some(option).map(Option::unwrap);
    //~^ ERROR: reaches `core::option::Option::unwrap`
}

pub fn the_macros(x: u8) {
    if x == 0 {
        panic!("x");
        //~^ ERROR: reaches `core::panicking::panic_fmt`
    }
    if x == 1 {
        panic!();
        //~^ ERROR: reaches `core::panicking::panic`
    }
    if x == 2 {
        todo!();
        //~^ ERROR: reaches `core::panicking::panic`
    }
    if x == 3 {
        unimplemented!();
        //~^ ERROR: reaches `core::panicking::panic`
    }
    if x == 4 {
        unreachable!("x");
        //~^ ERROR: reaches `core::panicking::panic_fmt`
    }
    assert!(x == 5);
    //~^ ERROR: reaches `core::panicking::panic`
    assert_eq!(x, 5);
    //~^ ERROR: reaches `core::panicking::assert_failed`
    //~| ERROR: reaches `core::panicking::AssertKind::Eq`
}

macro_rules! hidden {
    ($value:expr) => {
        $value.unwrap()
    };
}
macro_rules! hidden_panic {
    () => {
        panic!("x")
    };
}
macro_rules! deeper {
    () => {
        hidden_panic!()
    };
}

pub fn inside_macros(option: Option<u8>) -> u8 {
    if option.is_none() {
        deeper!();
        //~^ ERROR: reaches `core::panicking::panic_fmt`
    }
    hidden!(option)
    //~^ ERROR: reaches `core::option::Option::unwrap`
}

pub fn the_rest() {
    std::panic::panic_any(1);
    //~^ ERROR: reaches `std::panic::panic_any`, and a kernel crate
    //~| ERROR: reaches `std::panic::panic_any`, and only the seeded scheduler
}
