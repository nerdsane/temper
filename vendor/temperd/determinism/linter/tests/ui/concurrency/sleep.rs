//@ compile-flags: --crate-type=lib

use std::thread::sleep as pause;
use std::time::Duration;

mod reexport {
    pub use std::thread::sleep;
}

#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn direct() {
    std::thread::sleep(Duration::from_secs(1));
    //~^ ERROR: call to nondeterministic `std::thread::sleep`
}

#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn alias() {
    pause(Duration::from_secs(1));
    //~^ ERROR: call to nondeterministic `std::thread::sleep`
}

#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn reexported() {
    reexport::sleep(Duration::from_secs(1));
    //~^ ERROR: call to nondeterministic `std::thread::sleep`
}
