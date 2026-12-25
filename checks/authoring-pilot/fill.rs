//! Checks an authored spec through the one loader and writes it out with what the loader read. Exit 1 is the loader
//! refusing the spec, in the words admission would use, and exit 2 means this could not run.

use std::process::ExitCode;

use temper_check::gate::PARSE;
use temper_check::loader::{BundleFile, LoadRefusal, load};
use temper_check::loader_checks::Ceilings;
use temper_ir::kinds::App;
use temper_ir::kinds::action::FollowOn;
use temper_ir::limits::DESTINATION_DEADLINE_CEILING;

/// What the one loader read of the file, as far as it took it: how many moves it holds, how many of them call a module
/// and how many rules it holds.
fn summary(ir: &App) -> String {
    let calls_a_module = |follow_on: &FollowOn| matches!(follow_on, FollowOn::ModuleCall { .. });
    let with_modules = ir.actions.iter().filter(|action| action.follow_ons.iter().any(calls_a_module));
    format!(
        "moves={} moves_with_modules={} rules={}\n",
        ir.actions.len(),
        with_modules.count(),
        ir.rules.len()
    )
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [authored, written, read] = args.as_slice() else {
        eprintln!("usage: fill <authored spec> <where its whole form goes> <where what the loader read goes>");
        return ExitCode::from(2);
    };
    // A reply that isn't text reaches the generator as what it holds, so that it is refused and not lost.
    let text = match std::fs::read(authored) {
        Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
        Err(why) => {
            eprintln!("{authored}: {why}");
            return ExitCode::from(2);
        }
    };
    let files = [BundleFile {
        path: "spec.qnt".to_string(),
        text: text.clone(),
    }];
    let ceilings = Ceilings {
        destination_deadline: DESTINATION_DEADLINE_CEILING.value(),
    };
    match load(&files, &ceilings) {
        Err(LoadRefusal::Spec(refusal)) => {
            println!("admission: refused: {PARSE}: Spec({refusal:?})");
            ExitCode::FAILURE
        }
        other => {
            let told = match other {
                Ok(admitted) => summary(&admitted.ir),
                Err(_) => String::new(),
            };
            match std::fs::write(written, &text).and_then(|()| std::fs::write(read, told)) {
                Ok(()) => ExitCode::SUCCESS,
                Err(why) => {
                    eprintln!("{written}, {read}: {why}");
                    ExitCode::from(2)
                }
            }
        }
    }
}
