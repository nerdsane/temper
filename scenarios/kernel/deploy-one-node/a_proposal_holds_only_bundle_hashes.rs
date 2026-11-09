//! covers = ["S-VERIFY-02", "S-EVOLVE-03"]
//! route = "dst"
//!
//! What a caller sends a control actor goes through its type before a commit holds it (S-DOOR-09, C-03): a proposal's
//! bundle and parent are bundle hashes, or the parent is nothing, and anything else is refused with no row. An
//! admission's end says why it refused in the kernel's own words, so a verdict's text is no part of a commit. Each
//! is held under the seed's faults, among proposals that do commit, and what those commit reads back as it was sent.
use super::deploying::{
    APP, FIRST, NoMore, Rule, Run, SECOND, THIRD, a_person, control_body, control_of, on_one_node, scripted,
    scripted_with, verdict,
};
use crate::Ending;
use temper_kernel::commit::CommitRecord;
use temper_kernel::control::{AdmissionOutcome, ControlReply, ControlRequest, pointer_moves};
use temper_sim::{Event, Failure, Request, Schedule};

/// What each bad text holds, as a key someone pasted would, so what reached a commit can be found.
const MARK: &str = "sk-live-mark";
/// Texts no bundle's hash is, each holding the mark or standing for what would.
const NO_HASHES: [&str; 6] = [
    MARK,
    "sk-live-mark-as-long-as-a-hash-is-0000000000000000000000000000000",
    "sk-live-mark\n",
    "E38146216231136647CBF1DA85DF830A3D89A8AF4165054FF5B6E82E0826404F",
    "e38146216231136647cbf1da85df830a3d89a8af4165054ff5b6e82e0826404",
    "e38146216231136647cbf1da85df830a3d89a8af4165054ff5b6e82e0826404f0",
];
const STEPS_UNDER_FAULTS: usize = 3_000;
/// One request in this many is a proposal of what no hash is.
const BAD_ODDS: usize = 2;
const ASKS: u64 = 200;

fn holds_a_caller_text(log: &[CommitRecord]) -> Option<&CommitRecord> {
    log.iter().find(|commit| format!("{commit:?}").contains(MARK))
}

/// This text can't be a proposal's bundle or its parent: it is refused and leaves no row.
fn no_proposal_of<R: Rule>(run: &mut Run<R>, bad: &str) -> Result<(), Failure> {
    let rows = run.log(&control_of(APP)).map_or(0, |log| log.len());
    for (bundle, parent) in [(bad, FIRST), (SECOND, bad)] {
        let request = ControlRequest::Propose {
            bundle: bundle.to_owned(),
            parent: parent.to_owned(),
            principal: a_person(),
            key: run.key(),
        };
        let reply = run.control(APP, &request)?;
        if !matches!(reply, ControlReply::Refused { .. }) {
            return run.fail(format!("a proposal of {bundle:?} on {parent:?} answered {reply:?}"));
        }
        let now = run.log(&control_of(APP)).map_or(0, |log| log.len());
        if now != rows {
            return run.fail(format!("a refused proposal of {bundle:?} on {parent:?} wrote a row"));
        }
    }
    Ok(())
}

/// A verdict with this text in it ends an admission refused, and only the kernel's words go in the commit.
fn verdict_text_stays_out(run: &mut Run<NoMore>, text: String) -> Result<(), Failure> {
    let proposal = run.propose(APP, SECOND, FIRST)?;
    let ended = run.end_admission(APP, proposal, text)?;
    let AdmissionOutcome::Refused { why } = &ended else {
        return run.fail(format!("a verdict that does not admit ended {ended:?}"));
    };
    if why.contains(MARK) {
        return run.fail(format!("a verdict's text came back as why it refused: {why}"));
    }
    if run.admission_of(APP, proposal)? != ended {
        return run.fail("an admission's end read back as something else");
    }
    let log = run.log(&control_of(APP))?;
    if let Some(commit) = holds_a_caller_text(&log) {
        return run.fail(format!("a commit holds a verdict's text: {commit:?}"));
    }
    Ok(())
}

fn script(run: &mut Run<NoMore>) -> Result<(), Failure> {
    run.pointer_names(APP, FIRST)?;
    for bad in NO_HASHES {
        no_proposal_of(run, bad)?;
    }
    verdict_text_stays_out(run, verdict(SECOND, false).replace("a rule is false", MARK))?;
    verdict_text_stays_out(
        run,
        verdict(SECOND, false).replace("refused-at rules", &format!("refused-at {MARK}")),
    )?;
    verdict_text_stays_out(run, verdict(MARK, true))?;
    verdict_text_stays_out(run, MARK.to_owned())?;

    // What is proposed and deployed reads back as it was sent, and a repeat of its key finds it.
    let key = run.key();
    let request = ControlRequest::Propose {
        bundle: SECOND.to_owned(),
        parent: FIRST.to_owned(),
        principal: a_person(),
        key,
    };
    let reply = run.control(APP, &request)?;
    let ControlReply::Proposed { position } = reply else {
        return run.fail(format!("a proposal of a bundle's hash answered {reply:?}"));
    };
    if run.control(APP, &request)? != reply {
        return run.fail("a repeat of a proposal's key answered something else");
    }
    run.end_admission(APP, position, verdict(SECOND, true))?;
    let deployed = run.deploy(APP, position)?;
    run.pointer_names(APP, SECOND)?;
    let moves = pointer_moves(&run.log(&control_of(APP))?);
    let read_back = moves
        .iter()
        .any(|one| one.position == deployed && one.bundle == SECOND && one.parent == FIRST);
    if !read_back {
        return run.fail(format!("a deploy of {SECOND} on {FIRST} reads back as {moves:?}"));
    }
    Ok(())
}

/// A seed's proposals under its faults, half of them of what no hash is, which it holds no answer may journal.
#[derive(Debug, Default)]
struct Load {
    asks: u64,
    refused: u64,
}

impl Rule for Load {
    fn heard(&mut self, event: &Event) -> Result<(), String> {
        let Event::Answered { body, reply, .. } = event else {
            return Ok(());
        };
        let (Ok(ControlRequest::Propose { bundle, parent, .. }), Ok(reply)) =
            (ControlRequest::from_bytes(body), ControlReply::from_bytes(reply))
        else {
            return Ok(());
        };
        let bad = NO_HASHES.contains(&bundle.as_str()) || NO_HASHES.contains(&parent.as_str());
        match reply {
            ControlReply::Proposed { .. } if bad => {
                Err(format!("a proposal of {bundle:?} on {parent:?} was journaled"))
            }
            ControlReply::Refused { .. } if bad => {
                self.refused += 1;
                Ok(())
            }
            ControlReply::Proposed { .. } | ControlReply::Refused { .. } => Ok(()),
            other => Err(format!("a proposal answered {other:?}")),
        }
    }

    fn next(&mut self, rng: &mut Schedule) -> Option<Request> {
        if self.asks >= ASKS {
            return None;
        }
        self.asks += 1;
        let key = format!("deploy-{}", self.asks);
        let (bundle, parent) = if rng.choose(BAD_ODDS) == 0 {
            (NO_HASHES[rng.choose(NO_HASHES.len())], FIRST)
        } else {
            ([SECOND, THIRD][rng.choose(2)], FIRST)
        };
        Some(Request {
            actor: control_of(APP),
            body: control_body(&ControlRequest::Propose {
                bundle: bundle.to_owned(),
                parent: parent.to_owned(),
                principal: a_person(),
                key,
            }),
        })
    }
}

fn under_faults(run: &mut Run<Load>) -> Result<(), Failure> {
    run.sim.run(&mut run.checks)?;
    run.sim.quiet(&mut run.checks)?;
    run.settle()?;
    run.pointer_names(APP, FIRST)?;
    let log = run.log(&control_of(APP))?;
    if let Some(commit) = holds_a_caller_text(&log) {
        return run.fail(format!("a commit holds a caller's text: {commit:?}"));
    }
    if run.checks.rule.refused == 0 {
        return run.fail("under this seed's faults no proposal of what no hash is was answered, so nothing is tested");
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let scripted_ending = scripted(seed, NoMore, script);
    if scripted_ending.failed.is_some() {
        return scripted_ending;
    }
    let faults = scripted_with(seed, on_one_node(STEPS_UNDER_FAULTS), Load::default(), under_faults);
    Ending {
        trace: crate::workload::folded(&[scripted_ending.trace, faults.trace]),
        failed: faults.failed,
    }
}
