//! A node says each take-up of its app's index and each pass that index makes (S-READ-04), so whoever runs the node can
//! count them: a run that installs the waits through the front with the seed's faults held
//! (`Run::start_set_up_before_the_faults`, decision 207), ends the faults (`Sim::quiet`), and then starts every node
//! again and again as checkpoints.rs drives it, each start followed by a list, a read of every wait and the index's
//! passes.
//!
//! What it holds the run to, as the nodes told it, each a typed view (S-OBSERVE-01, S-DOOR-09) whose one line is what
//! serve's log shows: one for each epoch the index was taken up under on its holder, one for each start at least, and
//! one for each round of its passes, naming how many actors it listed, how many the index was behind on, how many it
//! took up for their rows, and how many of its feeds got through. On staging a node sat at 100% CPU with no requests while its index's feeds failed, and nothing in its log
//! could say whether its passes were taking the same actors up again and again (DST-FINDINGS 258).
//!
//! check = "a_node_says_its_index_passes"
//! covers = ["S-READ-04"]
//! route = "dst"

use std::collections::{BTreeMap, BTreeSet};

use super::checkpoints::{STARTS, STARTS_AGAIN, installed, started_again};
use super::failure_of;
use crate::Ending;
use crate::suite::storm::Run;
use temper_kernel::commit::index::INDEX_ACTOR;
use temper_sim::Failure;

/// What a take-up of the index is, as the line of its view begins; the rest of its words say what was under way.
const TAKEN_UP: &str = "index: taken up under a new epoch, its passes begin again";
/// What a round of the index's passes is.
const ROUND: &str = "index: a round of its passes";

pub fn a_node_says_its_index_passes(seed: u64) -> Ending {
    let mut run = match Run::start_set_up_before_the_faults(seed, vec![]) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let judged = said(&mut run, seed);
    run.ended(judged.err())
}

/// One round of a pass as its node told it: listed, behind, taken up, feeds through, feeds made.
type Round = (u64, u64, u64, u64, u64);

fn said(run: &mut Run, seed: u64) -> Result<(), Failure> {
    let waits = installed(run)?;
    run.sim.quiet(&mut run.judge)?;
    started_again(run, &waits, &format!("pw-{seed}"), STARTS_AGAIN)?;
    let index = waits.place.actor(INDEX_ACTOR);
    let mut parts = index.split('-');
    let (tenant, app) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    let lines: Vec<&str> = run.sim.node_said().iter().map(|(_, line)| line.as_str()).collect();
    let of_the_index = |what: &str| -> Vec<BTreeMap<&str, &str>> {
        lines
            .iter()
            .filter_map(|line| told(line, what))
            .filter(|fields| fields.get("tenant") == Some(&tenant) && fields.get("app") == Some(&app))
            .collect()
    };
    let epochs: BTreeSet<u64> = of_the_index(TAKEN_UP)
        .iter()
        .filter_map(|fields| fields.get("epoch")?.parse().ok())
        .collect();
    let rounds: Vec<Option<Round>> = of_the_index(ROUND).iter().map(round_of).collect();
    let unread = rounds.iter().filter(|round| round.is_none()).count();
    let wrong = rounds
        .iter()
        .flatten()
        .filter(|(listed, behind, taken, through, made)| behind > listed || taken > behind || through > made)
        .count();
    if epochs.len() < STARTS || rounds.is_empty() || unread > 0 || wrong > 0 {
        return Err(failure_of(
            run,
            format!(
                "after {STARTS} starts the nodes told {} views in all: the index {index} taken up under {} epochs \
                 ({epochs:?}), against {STARTS} starts, and {} rounds of its passes, {unread} unreadable and {wrong} \
                 whose counts do not hold together",
                lines.len(),
                epochs.len(),
                rounds.len()
            ),
        ));
    }
    Ok(())
}

/// The fields of a view's line that is this, by label: `<what>[, more words] tenant=<t> app=<a> label=value ...`.
fn told<'a>(line: &'a str, what: &str) -> Option<BTreeMap<&'a str, &'a str>> {
    let rest = line.strip_prefix(what)?;
    let fields = rest.get(rest.find(" tenant=")?..)?;
    Some(
        fields
            .split_whitespace()
            .filter_map(|field| field.split_once('='))
            .collect(),
    )
}

/// A round's counts, if its view holds every one.
fn round_of(fields: &BTreeMap<&str, &str>) -> Option<Round> {
    let number = |label: &str| fields.get(label)?.parse::<u64>().ok();
    Some((
        number("listed")?,
        number("behind")?,
        number("taken_up")?,
        number("through")?,
        number("feeds")?,
    ))
}
