//! covers = ["S-EVOLVE-03"]
//! route = "dst"
//!
//! A caller's key on a control actor goes through its type before a commit holds it (S-DOOR-09, C-03): one line within
//! its bound, as on any actor, and anything else is refused with no row, on a proposal and on a deploy, under the
//! seed's faults too. A key that does commit reads back as it was sent, and a repeat of it finds its move.
use super::deploying::{
    APP, FIRST, NoMore, Rule, Run, SECOND, a_person, control_body, control_of, on_one_node, scripted, scripted_with,
    verdict,
};
use crate::Ending;
use temper_ir::limits::IDEMPOTENCY_KEY;
use temper_kernel::commit::{CommitKey, CommitRecord};
use temper_kernel::control::{ControlReply, ControlRequest};
use temper_sim::{Event, Failure, Request, Schedule};

/// What each bad text holds, as a key someone pasted would, so what reached a commit can be found.
const MARK: &str = "sk-live-mark";
const NO_KEYS: [&str; 3] = ["sk-live-mark\n", "sk-live\tmark", "   "];
const A_KEY: &str = "run:42/step 3?é=1 #";
const STEPS_UNDER_FAULTS: usize = 3_000;
const ASKS: u64 = 200;
const BAD_ODDS: usize = 2;

fn past_its_bound() -> String {
    format!(
        "{MARK}{}",
        "x".repeat(usize::try_from(IDEMPOTENCY_KEY.value().0).expect("a key's bound is small"))
    )
}

fn propose(key: &str) -> ControlRequest {
    ControlRequest::Propose {
        bundle: SECOND.to_owned(),
        parent: FIRST.to_owned(),
        principal: a_person(),
        key: key.to_owned(),
    }
}

fn holds_a_caller_text(log: &[CommitRecord]) -> Option<&CommitRecord> {
    log.iter().find(|commit| format!("{commit:?}").contains(MARK))
}

fn refused<R: Rule>(run: &mut Run<R>, request: &ControlRequest) -> Result<(), Failure> {
    let rows = run.log(&control_of(APP)).map_or(0, |log| log.len());
    let reply = run.control(APP, request)?;
    if !matches!(reply, ControlReply::Refused { .. }) {
        return run.fail(format!("{request:?} answered {reply:?}"));
    }
    if run.log(&control_of(APP)).map_or(0, |log| log.len()) != rows {
        return run.fail(format!("{request:?} was refused and wrote a row"));
    }
    Ok(())
}

fn script(run: &mut Run<NoMore>) -> Result<(), Failure> {
    let long = past_its_bound();
    let mut bad: Vec<&str> = NO_KEYS.to_vec();
    bad.push(&long);
    for key in &bad {
        refused(run, &propose(key))?;
    }
    let reply = run.control(APP, &propose(A_KEY))?;
    let ControlReply::Proposed { position } = reply else {
        return run.fail(format!("a proposal under a key of one line answered {reply:?}"));
    };
    if run.control(APP, &propose(A_KEY))? != reply {
        return run.fail("a repeat of a proposal's key answered something else");
    }
    run.end_admission(APP, position, verdict(SECOND, true))?;
    for key in &bad {
        let deploy = ControlRequest::Deploy {
            proposal: position,
            principal: a_person(),
            key: (*key).to_owned(),
        };
        refused(run, &deploy)?;
    }
    let log = run.log(&control_of(APP))?;
    if let Some(commit) = holds_a_caller_text(&log) {
        return run.fail(format!("a commit holds a caller's text: {commit:?}"));
    }
    if !log
        .iter()
        .any(|commit| commit.key == CommitKey::Caller(A_KEY.to_owned()))
    {
        return run.fail(format!("no commit reads back under {A_KEY}: {log:?}"));
    }
    Ok(())
}

/// A seed's proposals under its faults, half of them under what no key is, which no answer may journal.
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
        let (Ok(ControlRequest::Propose { key, .. }), Ok(reply)) =
            (ControlRequest::from_bytes(body), ControlReply::from_bytes(reply))
        else {
            return Ok(());
        };
        match reply {
            ControlReply::Proposed { .. } if NO_KEYS.contains(&key.as_str()) => {
                Err(format!("a proposal under the key {key:?} was journaled"))
            }
            ControlReply::Refused { .. } if NO_KEYS.contains(&key.as_str()) => {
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
        let key = if rng.choose(BAD_ODDS) == 0 {
            NO_KEYS[rng.choose(NO_KEYS.len())].to_owned()
        } else {
            format!("run:{}", self.asks)
        };
        Some(Request {
            actor: control_of(APP),
            body: control_body(&propose(&key)),
        })
    }
}

fn under_faults(run: &mut Run<Load>) -> Result<(), Failure> {
    run.sim.run(&mut run.checks)?;
    run.sim.quiet(&mut run.checks)?;
    run.settle()?;
    // A read loads the actor, so its log is there to read, and the pointer has not moved: a proposal moves none.
    run.pointer_names(APP, FIRST)?;
    let log = run.log(&control_of(APP))?;
    if let Some(commit) = holds_a_caller_text(&log) {
        return run.fail(format!("a commit holds a caller's text: {commit:?}"));
    }
    if run.checks.rule.refused == 0 {
        return run
            .fail("under this seed's faults no proposal under what no key is was answered, so nothing is tested");
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let first = scripted(seed, NoMore, script);
    if first.failed.is_some() {
        return first;
    }
    let faults = scripted_with(seed, on_one_node(STEPS_UNDER_FAULTS), Load::default(), under_faults);
    Ending {
        trace: crate::workload::folded(&[first.trace, faults.trace]),
        failed: faults.failed,
    }
}
