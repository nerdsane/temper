//! covers = ["C-09"]
//! route = "dst"
//!
//! Every fault kind on the list lands during a recovery, during an install and during a rolling
//! upgrade, and the roll still finishes.
//!
//! What this covers of C-09, and what it does not: it holds the scheduler to keeping faults on through
//! these windows, and shows what happens in them is real as far as it goes. An install is one write
//! through `Scenario::begin_install`, sent, run by a handler and answered. A roll drains each node
//! through the runtime's real shutdown, one at a time. But a roll restarts the one program there is, on
//! one version, and an install installs nothing. Faults during a real install and between two versions
//! of the program stay open until the install and upgrade units land.
use super::fault_list::look;
use crate::Ending;
use temper_sim::{FaultKind, Options, Window};

const SEEDS: u64 = 16;
/// Few, so that the one actor every install writes to often comes up for a restore after it.
const ACTORS_EACH: usize = 1;
/// A lasting fault has to stay on for this long inside a window to count as staying on through it, so
/// that one transition with a partition on is not taken for that.
const LASTS_MS: u64 = 3_000;
const LASTING: [(Window, FaultKind); 6] = [
    (Window::Recovery, FaultKind::Partition),
    (Window::Recovery, FaultKind::DiskFull),
    (Window::Install, FaultKind::Partition),
    (Window::Install, FaultKind::DiskFull),
    (Window::RollingUpgrade, FaultKind::Partition),
    (Window::RollingUpgrade, FaultKind::DiskFull),
];

pub fn run(seed: u64) -> Ending {
    let options = Options {
        rates: vec![
            (FaultKind::RollingUpgrade, 40),
            (FaultKind::MessageLost, 300),
            (FaultKind::Takeover, 100),
        ],
        steps: 3_000,
        scan_every: 20,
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
            .filter(|kind| !matches!(kind, FaultKind::RollingUpgrade | FaultKind::DiskCorrupted))
    };
    let unreached = |window: Window| -> Vec<FaultKind> { kinds().filter(|kind| !seen.landed(*kind, window)).collect() };
    let checked = if held.installs_begun == 0 {
        Err("no install began".to_owned())
    } else if !seen.installs.iter().any(|install| install.ran) {
        Err("no install's request reached a handler".to_owned())
    } else if !seen.installs.iter().any(|install| install.answered == Some(true)) {
        Err("no install was answered".to_owned())
    } else if seen.install_writes_checked == 0 {
        Err("no restore looked for an install's answered write".to_owned())
    } else if held.rolls_finished == 0 {
        Err("no roll finished".to_owned())
    } else if seen.most_upgraded < 2 {
        Err(format!("no roll brought back more than {} nodes", seen.most_upgraded))
    } else if !seen
        .rolls
        .iter()
        .any(|roll| roll.finished_ms.is_some() && roll.moved() >= 2)
    {
        Err("no finished roll drained two nodes and saw them back".to_owned())
    } else if !seen
        .rolls
        .iter()
        .flat_map(|roll| &roll.turns)
        .any(|turn| turn.handed_off > 0)
    {
        Err("no node a roll drained handed an actor off".to_owned())
    } else if !seen
        .rolls
        .iter()
        .flat_map(|roll| &roll.turns)
        .any(|turn| turn.left_holding == Some(0))
    {
        Err("no node a roll drained left holding nothing".to_owned())
    } else if let Some((window, kind)) = LASTING
        .into_iter()
        .find(|(window, kind)| seen.longest_during(*window, *kind) < LASTS_MS)
    {
        Err(format!("{kind:?} never stayed on for {LASTS_MS} ms during {window:?}"))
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
