//! What no scenario or other check reaches, under `checks/49-paths-nothing-else-runs`, each held to what it
//! must do. The script builds this against the real crates.
use std::fs;
use std::process::ExitCode;

use temper_admission::gate::verdict_on;
use temper_admission::store::{JournalFailure, journal};
use temper_host::scope::{app_bucket_prefix, tenant_bucket_prefix};
use temper_ir::encoding::Canonical;
use temper_kernel::scope::{RunningScope, mint_running};

/// The name the runtime holds an actor under, as `checks/48-scope` holds it to be.
fn runtime_name(tenant: u128, app: u128, actor: &str) -> String {
    format!("t{tenant:032x}-a{app:032x}-{actor}")
}

/// Where the runtime keeps an actor's files, as `temper_host::scope` says it does.
fn in_the_bucket(name: &str) -> String {
    format!("actors/{name}")
}

fn main() -> ExitCode {
    let Some(built) = std::env::args().nth(1) else {
        eprintln!("paths: needs a directory to write in");
        return ExitCode::from(2);
    };
    let mut broken = false;
    let mut expect = |what: &str, holds: bool, said: String| {
        if !holds {
            println!("paths-nothing-else-runs: {what}: {said}");
            broken = true;
        }
    };

    // A store that can't be written is the store's failure, and no verdict is taken for journaled.
    let not_a_directory = format!("{built}/a-file");
    if fs::write(&not_a_directory, "").is_err() {
        eprintln!("paths: can't write in {built}");
        return ExitCode::from(2);
    }
    let said = journal(&not_a_directory, &verdict_on(b"module fixture { }\n", Vec::new()));
    expect(
        "a verdict store that can't be written",
        matches!(said, Err(JournalFailure::Io(_))),
        format!("{said:?}"),
    );

    // A byte's one form is itself, and it reads back as what it was and says where it ends.
    let mut out = vec![1];
    7u8.encode(&mut out);
    expect("a byte's form", out == [1, 7], format!("{out:?}"));
    let read = u8::decode(&out, 1);
    expect("a byte read back", read == Ok((7, 2)), format!("{read:?}"));

    // What a tenant and an app keep in the bucket holds their actors' files and no neighbour's.
    let actor = runtime_name(1, 2, "one");
    let Ok(RunningScope::Actor(handle)) = mint_running(&actor) else {
        eprintln!("paths: {actor} is no actor's name");
        return ExitCode::from(2);
    };
    let (app, tenant) = (handle.app(), handle.app().tenant());
    let (app_prefix, tenant_prefix) = (app_bucket_prefix(&app), tenant_bucket_prefix(&tenant));
    for (what, prefix) in [("its app's", &app_prefix), ("its tenant's", &tenant_prefix)] {
        expect(
            &format!("an actor's files under {what} prefix"),
            in_the_bucket(&actor).starts_with(prefix),
            format!("{actor} and {prefix}"),
        );
    }
    expect(
        "an app's prefix under its tenant's",
        app_prefix.starts_with(&tenant_prefix),
        format!("{app_prefix} and {tenant_prefix}"),
    );
    for (what, neighbour, prefix) in [
        ("another app of the tenant", runtime_name(1, 3, "one"), &app_prefix),
        ("another tenant", runtime_name(2, 2, "one"), &tenant_prefix),
    ] {
        expect(
            &format!("{what}'s files under this prefix"),
            !in_the_bucket(&neighbour).starts_with(prefix),
            format!("{neighbour} and {prefix}"),
        );
    }

    if broken { ExitCode::FAILURE } else { ExitCode::SUCCESS }
}
