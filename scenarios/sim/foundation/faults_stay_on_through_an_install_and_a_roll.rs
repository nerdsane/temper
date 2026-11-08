//! covers = ["C-09"]
//! route = "dst"
//!
//! Every fault kind on the list lands during a recovery, during an install and during a rolling
//! upgrade, and the roll still finishes. Today an install is one write through `Scenario::begin_install`
//! and a roll restarts the one program there is. What runs inside these windows is for the install and
//! upgrade units: this holds the scheduler to keeping faults on through them.
use super::fault_list::look;
use crate::Ending;
use temper_sim::{FaultKind, Options, Window};

const SEEDS: u64 = 16;
const ACTORS_EACH: usize = 4;

pub fn run(seed: u64) -> Ending {
    let options = Options {
        rates: vec![(FaultKind::RollingUpgrade, 20), (FaultKind::MessageLost, 300)],
        steps: 3_000,
        ..Options::default()
    };
    let seen = match look(seed, SEEDS, ACTORS_EACH, &options) {
        Ok(seen) => seen,
        Err(ending) => return ending,
    };
    let held = seen.sustained;
    let kinds = || {
        FaultKind::ALL
            .into_iter()
            .filter(|kind| *kind != FaultKind::RollingUpgrade)
    };
    let unreached = |window: Window| -> Vec<FaultKind> { kinds().filter(|kind| !seen.landed(*kind, window)).collect() };
    let checked = if held.installs_begun == 0 {
        Err("no install began".to_owned())
    } else if held.rolls_finished == 0 {
        Err("no roll finished".to_owned())
    } else if seen.upgraded.len() < 2 {
        Err(format!("a roll only ever moved nodes {:?}", seen.upgraded))
    } else if let Some((window, missing)) = [Window::Recovery, Window::Install, Window::RollingUpgrade]
        .into_iter()
        .map(|window| (window, unreached(window)))
        .find(|(_, missing)| !missing.is_empty())
    {
        Err(format!("never landed during {window:?}: {missing:?}"))
    } else {
        Ok(())
    };
    seen.ending(checked)
}
