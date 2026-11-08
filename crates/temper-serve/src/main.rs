//! `temper-serve --store <directory> --bundle <hash>`: so far, what serve does with a bundle before it would
//! load it (C-15). Its exit code says whether it would serve it, and its last line says how it stands.

use temper_io::{ExitCode, arguments, say};
use temper_ir::verdict_record::THIS_RELEASE;
use temper_serve::{Load, Standing, decide_load, read_verdicts};

fn main() -> ExitCode {
    let args = arguments();
    let [first, store, second, bundle] = args.as_slice() else {
        say("serve: usage: temper-serve --store <directory> --bundle <hash>");
        return ExitCode::FAILURE;
    };
    if first != "--store" || second != "--bundle" {
        say("serve: usage: temper-serve --store <directory> --bundle <hash>");
        return ExitCode::FAILURE;
    }
    let records = match read_verdicts(store, bundle) {
        Ok(records) => records,
        Err(failure) => {
            say(&format!(
                "serve: can't read the store: {} ({})",
                failure.doing, failure.kind
            ));
            return ExitCode::FAILURE;
        }
    };
    match decide_load(bundle, &THIS_RELEASE, &records) {
        Load::Serve { under, standing } => {
            let standing = match standing {
                Standing::OwnVersion => "own version".to_string(),
                Standing::PreviousWhileReadmitting => "previous verdict, re-admission running".to_string(),
                Standing::PreviousAfterRejection { rejected_rules } => {
                    format!("previous verdict, moves refused on: {}", rejected_rules.join(" "))
                }
            };
            say(&format!("serve: {bundle} under {}: {standing}", under.file_name()));
            ExitCode::SUCCESS
        }
        Load::Refused => {
            say(&format!("serve: refused {bundle}: it holds no admitting verdict"));
            ExitCode::FAILURE
        }
    }
}
