use super::*;
use std::ffi::OsStr;

#[test]
fn source_arguments_preserve_explicit_choices_and_pin_default() {
    for (source, expected) in [
        (
            DriverSource::Registry(None),
            vec![
                "determinism-linter",
                "--version",
                concat!("=", env!("CARGO_PKG_VERSION")),
            ],
        ),
        (
            DriverSource::Registry(Some("=0.2.0".into())),
            vec!["determinism-linter", "--version", "=0.2.0"],
        ),
        (
            DriverSource::Path("local driver".into()),
            vec!["--path", "local driver"],
        ),
    ] {
        let mut cmd = Command::new("cargo");
        source.add_source_args(&mut cmd);
        assert_eq!(
            cmd.get_args().collect::<Vec<_>>(),
            expected.into_iter().map(OsStr::new).collect::<Vec<_>>()
        );
    }
}
