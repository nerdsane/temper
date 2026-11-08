//! Capture the compiler sysroot for the driver built by this package.

use core::error::Error;
use std::{env, io, process::Command};

fn main() -> Result<(), Box<dyn Error>> {
    // Capture the sysroot of the toolchain that builds the driver. The driver
    // must pass --sysroot to the compiler it drives; without this it cannot
    // find libstd at all.
    let rustc = env::var("RUSTC").unwrap_or_else(|_| "rustc".into());
    let out = match Command::new(&rustc).args(["--print", "sysroot"]).output() {
        Ok(completed) => completed,
        Err(failure) => return Err(failure.into()),
    };
    if !out.status.success() {
        return Err(io::Error::other("rustc --print sysroot failed").into());
    }
    let sysroot = (match String::from_utf8(out.stdout) {
        Ok(completed) => completed,
        Err(failure) => return Err(failure.into()),
    })
    .trim()
    .to_owned();
    println!("cargo:rustc-env=DETERMINISM_SYSROOT={sysroot}");

    println!("cargo:rerun-if-changed=build.rs");
    Ok(())
}
