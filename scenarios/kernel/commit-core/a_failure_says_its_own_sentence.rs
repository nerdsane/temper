//! covers = ["S-COMMIT-02"]
//! route = "dst"
//!
//! A failure's answer holds its code and that code's fixed sentence, which says what failed and nothing of how. Each
//! code has its own, so a caller told the store could not answer was told what the kernel knows, and not that the
//! runtime could not.
use super::books::{Books, Script, name, script_then_faults};
use super::orders::{LogRule, LogView};
use crate::Ending;
use temper_ir::values::OpaqueId;
use temper_kernel::outcome::{FailureCode, ReadRequest};
use temper_sim::{Event, Failure, Options};

const ACCOUNT: &str = "says";
/// Each code, and the one thing its sentence must name.
const CODES: [(FailureCode, &str); 4] = [
    (FailureCode::Store, "store"),
    (FailureCode::Runtime, "runtime"),
    (FailureCode::PolicyEngine, "policy engine"),
    (FailureCode::Module, "module"),
];

#[derive(Debug, Default)]
struct NoRule;
impl LogRule for NoRule {
    fn view(&mut self, _: &LogView) -> Result<(), String> {
        Ok(())
    }
    fn heard(&mut self, _: &Event) {}
}

fn script(run: &mut Script<Books, NoRule>) -> Result<(), Failure> {
    for (code, names) in CODES {
        let sentence = code.sentence();
        if !sentence.contains(names) {
            return run.fail(format!("{code:?} says {sentence:?}, which names no {names}"));
        }
        for (other, _) in CODES {
            if other != code && other.sentence() == sentence {
                return run.fail(format!("{code:?} and {other:?} say one sentence: {sentence:?}"));
            }
        }
    }
    // A read of a real log, so the sentence is said of something: what a caller hears names its code.
    let read = ReadRequest {
        record: name("Account"),
        id: OpaqueId::new(ACCOUNT.to_owned()),
        principal: super::books::the_agent(),
    };
    let body = read.to_bytes().expect("a read of this app has a form");
    run.ask(1, ACCOUNT, &body)?;
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let options = Options {
        faults: vec![],
        ..Options::default()
    };
    script_then_faults::<Books, _>(seed, options, NoRule, script)
}
