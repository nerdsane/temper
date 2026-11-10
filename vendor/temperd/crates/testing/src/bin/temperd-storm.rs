//! Run the typed storm over many seeds, or print one seed's configuration.
//!
//!     temperd-storm soak FROM TO STEPS [SCHEDULE_DIR]   seeds FROM up to TO, one JSON line for each. A failure goes on to
//!                                                       the next seed, and the exit code says one happened.
//!     temperd-storm releases FROM TO STEPS [SCHEDULE_DIR]   the same, for the storm with two releases
//!     temperd-storm swarm SEED
//!     temperd-storm probes                              every code probe a storm can take
use std::panic::catch_unwind;
use std::process::ExitCode;
use temperd_testing::storm;

const USAGE: &str =
    "usage: temperd-storm soak|releases FROM TO STEPS [SCHEDULE_DIR] | temperd-storm swarm SEED";

type Storm = fn(u64, usize) -> Result<storm::Outcome, storm::Failure>;

fn soak(storm: Storm, from: u64, to: u64, steps: usize, dir: Option<&str>) -> Result<(), String> {
    let mut failed = 0;
    for seed in from..to {
        let ran = catch_unwind(|| storm(seed, steps)).unwrap_or_else(|panic| {
            Err(temperd_testing::storm::Failure {
                error: panic
                    .downcast_ref::<String>()
                    .map_or("a panic", String::as_str)
                    .to_owned(),
                trace: vec![],
            })
        });
        match ran {
            Ok(o) => {
                let line = serde_json::json!({
                    "seed": seed,
                    "steps": o.steps,
                    "coverage": o.coverage,
                    "responses_sent": o.counts.responses_sent,
                    "responses_delivered": o.counts.responses_delivered,
                    "responses_lost": o.counts.responses_lost,
                    "sends_lost": o.counts.sends_lost,
                    "acked": o.transfers_acked,
                    "declined": o.transfers_declined,
                    "debited": o.transfers_debited,
                    "credited": o.transfers_credited,
                    "gave_up": o.transfers_gave_up,
                    "sends": o.sends,
                    "firings": o.firings,
                    "money_checks": o.money_checks,
                    "forgotten": o.requests_forgotten,
                    "resent": o.resent_by_timer,
                    "postponed": o.timers_postponed,
                });
                println!("{line}");
            }
            Err(failure) => {
                failed += 1;
                if let Some(dir) = dir {
                    let path = format!("{dir}/storm-{seed}.schedule.json");
                    let json = serde_json::to_string(&failure.trace).map_err(|e| e.to_string())?;
                    std::fs::write(&path, json).map_err(|e| e.to_string())?;
                }
                println!(
                    "{}",
                    serde_json::json!({ "seed": seed, "failed": failure.error })
                );
            }
        }
    }
    if failed == 0 {
        Ok(())
    } else {
        Err(format!("{failed} seeds failed"))
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let parse = |s: &String| s.parse::<u64>().map_err(|_| USAGE.to_owned());
    let result = match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        [which @ ("soak" | "releases"), ..] if args.len() >= 4 => (|| {
            let (from, to) = (parse(&args[1])?, parse(&args[2])?);
            let steps = usize::try_from(parse(&args[3])?).map_err(|e| e.to_string())?;
            let run: Storm = if *which == "soak" {
                storm::run
            } else {
                storm::run_releases
            };
            soak(run, from, to, steps, args.get(4).map(String::as_str))
        })(),
        ["swarm", _] => parse(&args[1]).map(|seed| println!("{:#?}", storm::swarm(seed))),
        ["probes"] => {
            let probes = temperd_dst::all_probes(true)
                .into_iter()
                .chain(temperd_dst::messaging_probes())
                .chain(temperd_dst::timer_probes())
                .chain(storm::request_probes());
            for probe in probes {
                println!("{probe}");
            }
            Ok(())
        }
        _ => Err(USAGE.to_owned()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
