//@ compile-flags: --crate-type=lib --force-warn=structure --cap-lints=allow -Astructure -Aunexpected_cfgs
//@ rustc-env: DETERMINISM_STRUCTURE=1
//@ rustc-env: CARGO_PKG_NAME=temper-kernel
//
// A gate's run: a finding is an error however the command line tries to lower it.
pub fn world() -> std::io::Result<Vec<u8>> {
    std::fs::read("x")
    //~^ ERROR: reaches `std::fs::read`
}

#[cfg(windows)]
//~^ ERROR: unexpected `cfg` condition name: `windows`
pub fn elsewhere() {}
