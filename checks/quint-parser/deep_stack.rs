//! The deep inputs, each parsed and its tree dropped on a thread of the 2 MiB stack `RECURSION` is sized for, by the
//! parser as `checks/49-quint-parser` builds it here: at opt-level 0, where its frames are largest (DST-FINDINGS 107).
//! A stack overflow takes this program down, after it has said which input it was on.

use std::thread;

mod deep;

/// The stack `temper_ir::limits::RECURSION` is sized for.
const SMALL_STACK: usize = 2 * 1024 * 1024;

fn main() {
    let inputs = deep::deep_inputs();
    for (index, text) in inputs.iter().enumerate() {
        let shown: String = text.chars().take(80).collect();
        eprintln!("on deep input {index}: {shown}");
        let text = text.clone();
        let parsed = thread::Builder::new()
            .stack_size(SMALL_STACK)
            .spawn(move || drop(temper_quint_parser::parse(&text)))
            .expect("a thread")
            .join();
        if parsed.is_err() {
            eprintln!("deep input {index} panicked the parser: {shown}");
            std::process::exit(1);
        }
    }
    println!(
        "{} deep inputs at opt-level 0, none ran the parser out of a 2 MiB stack",
        inputs.len()
    );
}
