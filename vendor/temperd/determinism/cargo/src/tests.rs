use super::*;
use clap::{error::ErrorKind, Parser as _};
use core::iter;
use std::ffi::OsStr;
use std::path::Path;

#[test]
fn loader_variables_match_platforms() {
    let tc = toolchain::Toolchain {
        lib_dir: "toolchain libraries".into(),
        driver: "driver".into(),
    };
    let command = cargo_with_driver("check", &[], &tc);
    let key = if cfg!(windows) {
        "PATH"
    } else if cfg!(target_os = "macos") {
        "DYLD_FALLBACK_LIBRARY_PATH"
    } else {
        "LD_LIBRARY_PATH"
    };
    let setting = command
        .get_envs()
        .find(|&(name, _)| name == key)
        .unwrap()
        .1
        .unwrap();
    let paths: Vec<_> = env::split_paths(setting).collect();
    assert_eq!(paths.first().unwrap(), Path::new("toolchain libraries"));
    let existing: Vec<_> = env::var_os(key)
        .map(|value| env::split_paths(&value).collect())
        .unwrap_or_default();
    assert_eq!(
        paths.iter().skip(1).collect::<Vec<_>>(),
        existing.iter().collect::<Vec<_>>()
    );
}

#[test]
fn failure_note_identifies_pin_without_claiming_a_cause() {
    let tc = toolchain::Toolchain {
        lib_dir: "lib".into(),
        driver: "driver".into(),
    };
    let note = tc.failure_note();
    assert!(note.contains(PINNED_TOOLCHAIN));
    assert!(note.contains("If the diagnostics"));
}

#[test]
fn mode_flags_preserve_cargo_flag_precedence() {
    for mode in ["check", "fix"] {
        let flag = format!("--cfg=temper_determinism_{mode}");
        let mut encoded_command = Command::new("cargo");
        encoded_command.add_mode_flag(
            mode,
            Some("--cfg\x1ffeature=\"with spaces\"".into()),
            Some("ignored".into()),
        );
        assert_eq!(
            encoded_command.get_envs().collect::<Vec<_>>(),
            vec![(
                OsStr::new("CARGO_ENCODED_RUSTFLAGS"),
                Some(OsStr::new(&format!(
                    "--cfg\x1ffeature=\"with spaces\"\x1f{flag}"
                ))),
            )]
        );
        let mut plain_command = Command::new("cargo");
        plain_command.add_mode_flag(mode, None, Some("-C opt-level=1 --cfg=user_flag".into()));
        assert_eq!(
            plain_command.get_envs().next().unwrap().1.unwrap(),
            OsStr::new(&format!("-C opt-level=1 --cfg=user_flag {flag}"))
        );
        let mut empty_encoded_command = Command::new("cargo");
        empty_encoded_command.add_mode_flag(mode, Some("".into()), Some("ignored".into()));
        assert_eq!(
            empty_encoded_command.get_envs().next().unwrap().1.unwrap(),
            OsStr::new(&flag)
        );
        let mut config_command = Command::new("cargo");
        config_command.add_mode_flag(mode, None, None);
        assert_eq!(
            config_command.get_args().collect::<Vec<_>>(),
            vec![
                OsStr::new("--config"),
                OsStr::new(&format!("build.rustflags=[\"{flag}\"]")),
            ]
        );
    }
}

#[test]
fn check_preserves_cargo_arguments() {
    for args in [
        vec!["check", "--all-features", "-p", "example"],
        vec!["check", "--", "--all-features", "-p", "example"],
    ] {
        let cli = Cli::try_parse_from(iter::once("cargo-determinism").chain(args)).unwrap();
        let Subcommand::Check { cargo_args } = cli.command else {
            panic!("expected check");
        };
        assert_eq!(cargo_args, ["--all-features", "-p", "example"]);
    }
}

#[test]
fn fix_preserves_cargo_arguments() {
    let cli = Cli::try_parse_from([
        "cargo-determinism",
        "fix",
        "--allow-dirty",
        "--manifest-path",
        "my project/Cargo.toml",
    ])
    .unwrap();
    let Subcommand::Fix { cargo_args } = cli.command else {
        panic!("expected fix");
    };
    assert_eq!(
        cargo_args,
        ["--allow-dirty", "--manifest-path", "my project/Cargo.toml"]
    );
}

#[test]
fn check_denies_findings_while_fix_can_apply_suggestions() {
    let tc = toolchain::Toolchain {
        lib_dir: "/toolchain/lib".into(),
        driver: "/toolchain/bin/determinism-linter-driver".into(),
    };
    for (subcommand, expected) in [("check", None), ("fix", Some("1"))] {
        let cmd = cargo_with_driver(subcommand, &[], &tc);
        let setting = cmd
            .get_envs()
            .find(|&(key, _)| key == "DETERMINISM_FIX")
            .unwrap();
        assert_eq!(setting.1, expected.map(OsStr::new));
        let incremental = cmd.get_envs().find(|&(key, _)| key == "CARGO_INCREMENTAL");
        if subcommand == "fix" {
            assert_eq!(incremental.unwrap().1, Some(OsStr::new("0")));
        } else {
            assert!(incremental.is_none());
        }
    }
}

#[test]
fn setup_validates_options() {
    let cli = Cli::try_parse_from(["cargo-determinism", "setup", "--path=some directory"]).unwrap();
    assert!(
        matches!(cli.command, Subcommand::Setup { path: Some(path), version: None } if path == Path::new("some directory"))
    );
    for args in [
        vec!["setup", "--path"],
        vec!["setup", "--version"],
        vec!["setup", "--unknown"],
        vec!["setup", "--version", "0.1", "--path", "."],
    ] {
        assert!(Cli::try_parse_from(iter::once("cargo-determinism").chain(args)).is_err());
    }
}

#[test]
fn help_is_available_for_each_command() {
    for command in ["setup", "check", "fix"] {
        let error = Cli::try_parse_from(["cargo-determinism", command, "--help"])
            .err()
            .unwrap();
        assert_eq!(error.kind(), ErrorKind::DisplayHelp);
    }
}
