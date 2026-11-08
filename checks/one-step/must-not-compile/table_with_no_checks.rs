//! A transition table with its rule checks left out: `step` takes only the kind that has them.
use temper_ir::kinds::App;
use temper_step::TransitionTable;

pub fn without_checks(app: App) -> TransitionTable {
    TransitionTable {
        app,
        checks: Vec::new(),
    }
}
