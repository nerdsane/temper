//! covers = ["S-TENANT-01"]
//! route = "dst"
//!
//! The door to a scope is the name the runtime holds an actor under. An app's machine asked to run under a name no
//! handle wrote serves nothing: its activation stops, so its caller hears it never ran, its log stays empty and no
//! move of it commits, however often it is asked and from whichever node. The one machine that runs in no scope is
//! the platform's, by saying so.
use super::books::{Books, Eyes, Script, move_of};
use super::orders::{LogRule, LogView};
use crate::Ending;
use temper_kernel::log::LOG_PREFIX;
use temper_kernel::platform::CLUSTER_LOG;
use temper_sim::{Event, Failure, Options, Sim};

const TRIES: u64 = 3;

#[derive(Debug, Default)]
struct WhatItSaid {
    answered: u64,
    refused: u64,
}

impl LogRule for WhatItSaid {
    fn view(&mut self, _: &LogView) -> Result<(), String> {
        Ok(())
    }
    fn heard(&mut self, event: &Event) {
        match event {
            Event::Answered { actor, .. } if actor == CLUSTER_LOG => self.answered += 1,
            Event::NotAnswered { actor, .. } if actor == CLUSTER_LOG => self.refused += 1,
            _ => {}
        }
    }
}

fn script(run: &mut Script<Books, WhatItSaid>) -> Result<(), Failure> {
    for at in 0..TRIES {
        let asked = move_of("Open", CLUSTER_LOG, &format!("try-{at}"), vec![]);
        let body = asked.to_bytes().expect("a request of this app has a form");
        run.sim.send(1 + at % 3, CLUSTER_LOG, &body, &mut run.eyes)?;
        run.settle()?;
        run.pass(1_000)?;
    }
    if run.eyes.rule.answered != 0 {
        return run.fail(format!(
            "an app's machine under a name no handle wrote answered {} moves",
            run.eyes.rule.answered
        ));
    }
    if run.eyes.rule.refused == 0 {
        return run.fail("nobody was told anything of an actor in no scope: nothing tested");
    }
    let world = run.sim.world();
    for node in world.nodes() {
        if let Ok(Some(rows)) = node.rows(CLUSTER_LOG, LOG_PREFIX)
            && !rows.is_empty()
        {
            return run.fail(format!(
                "node {} holds {} rows of an actor in no scope",
                node.id(),
                rows.len()
            ));
        }
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let options = Options {
        faults: vec![],
        ..Options::default()
    };
    let mut eyes = Eyes::with(WhatItSaid::default());
    let sim = match Sim::<Books>::start(seed, options, &mut eyes) {
        Ok(sim) => sim,
        Err(failure) => return Ending::failed(failure.trace, failure.message),
    };
    let mut run = Script { sim, eyes, seed };
    match script(&mut run) {
        Ok(()) => Ending::passed(run.sim.trace_hash()),
        Err(failure) => Ending::failed(
            failure.trace,
            format!("transition {}: {}", failure.transition, failure.message),
        ),
    }
}
