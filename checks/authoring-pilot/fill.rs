//! What an author's tool does before it proposes a bundle: writes the spec's marked part with the real generator. It stands
//! where `temper-bundle` will, which isn't on main. Exit 1 is the generator refusing the file, in the words admission
//! would use, and exit 2 means this could not run.

use std::process::ExitCode;

use temper_check::gate::PARSE;
use temper_check::loader::{BundleFile, generate_marked_part, load};
use temper_check::loader_checks::Ceilings;
use temper_ir::kinds::action::FollowOn;
use temper_ir::limits::DESTINATION_DEADLINE_CEILING;

/// What the one loader read of the file, as far as it took it: how many moves it holds, how many of them call a module
/// and how many rules it holds.
fn what_it_read(whole: &str) -> String {
    let files = [BundleFile {
        path: "spec.qnt".to_string(),
        text: whole.to_string(),
    }];
    let ceilings = Ceilings {
        destination_deadline: DESTINATION_DEADLINE_CEILING.value(),
    };
    match load(&files, &ceilings) {
        Ok(admitted) => {
            let calls_a_module = |follow_on: &FollowOn| matches!(follow_on, FollowOn::ModuleCall { .. });
            let with_modules = admitted.ir.actions.iter().filter(|action| action.follow_ons.iter().any(calls_a_module));
            format!(
                "moves={} moves_with_modules={} rules={}\n",
                admitted.ir.actions.len(),
                with_modules.count(),
                admitted.ir.rules.len()
            )
        }
        Err(_) => String::new(),
    }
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
    match generate_marked_part(&text) {
        Ok(whole) => match std::fs::write(written, &whole).and_then(|()| std::fs::write(read, what_it_read(&whole))) {
            Ok(()) => ExitCode::SUCCESS,
            Err(why) => {
                eprintln!("{written}, {read}: {why}");
                ExitCode::from(2)
            }
        },
        Err(refusal) => {
            println!("admission: refused: {PARSE}: Spec({refusal:?})");
            ExitCode::FAILURE
        }
    }
}
