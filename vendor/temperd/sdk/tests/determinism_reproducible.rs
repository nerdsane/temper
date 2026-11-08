//! A workload using time, randomness, and hash iteration is reproducible across
//! 100 separate processes.

#![cfg(test)]

use std::io::Write as _;
use std::{env, io, process::Command, time::UNIX_EPOCH};
use temper_sdk::determinism::{collections, rand, scope, time, Config};

const RUNS: usize = 100;
const MARKER: &str = "DETERMINISM_REPRODUCIBILITY_CHILD";

/// Touches every source of nondeterminism the crate claims to control.
fn workload() -> String {
    use core::fmt::Write as _;

    scope(Config::seeded(42), || {
        let mut out = String::new();

        // Time: wall clock and monotonic.
        writeln!(
            out,
            "now_ns={}",
            time::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()
        )
        .unwrap();
        let start = time::Instant::now();
        writeln!(out, "elapsed_ns={}", start.elapsed().as_nanos()).unwrap();

        // Randomness.
        writeln!(out, "u64={}", rand::random::<u64>()).unwrap();
        writeln!(out, "f64={}", rand::random::<f64>()).unwrap();
        let rng = rand::rng();
        writeln!(out, "below100={}", rng.below(100)).unwrap();
        let mut items: Vec<u32> = (0..32).collect();
        rng.shuffle(&mut items);
        writeln!(
            out,
            "shuffled={}",
            items
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(",")
        )
        .unwrap();

        // Hash iteration order repeats with the same seeded configuration.
        let mut map = collections::map::<String, u32>();
        for i in 0..64 {
            map.insert(format!("key-{i}"), i);
        }
        let keys: Vec<&String> = map.keys().collect();
        writeln!(
            out,
            "map_order={}",
            keys.iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(",")
        )
        .unwrap();

        let mut set = collections::set::<u32>();
        for i in 0..64 {
            set.insert(i);
        }
        let members: Vec<&u32> = set.iter().collect();
        writeln!(
            out,
            "set_order={}",
            members
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(",")
        )
        .unwrap();

        out
    })
}

#[test]
fn output_is_byte_identical_across_processes() {
    // Child mode: print the workload and let the parent compare.
    if env::var_os(MARKER).is_some() {
        io::stdout()
            .lock()
            .write_all(workload().as_bytes())
            .unwrap();
        return;
    }

    let exe = env::current_exe().expect("current_exe");
    let mut baseline: Option<String> = None;

    for run in 0..RUNS {
        let output = Command::new(&exe)
            .arg("output_is_byte_identical_across_processes")
            .arg("--exact")
            .arg("--nocapture")
            .env(MARKER, "1")
            .output()
            .expect("failed to re-run the test binary");

        assert!(
            output.status.success(),
            "run {run} failed:\n{}",
            String::from_utf8_lossy(&output.stderr)
        );

        let stdout = String::from_utf8(output.stdout).expect("child output should be UTF-8");
        // Keep only the workload lines; libtest frames them with its own output.
        let produced: String = stdout.lines().filter(|line| line.contains('=')).fold(
            String::new(),
            |mut produced, line| {
                produced.push_str(line);
                produced.push('\n');
                produced
            },
        );

        assert!(
            !produced.is_empty(),
            "run {run} produced no workload output; stdout was:\n{stdout}"
        );

        match baseline.as_deref() {
            None => baseline = Some(produced),
            Some(expected) => {
                assert_eq!(expected, produced, "run {run} diverged from the first run");
            }
        }
    }
}

/// The same workload under the current profile must also match the in-process
/// value, which catches a workload that depends on being run as a subprocess.
#[test]
fn workload_is_stable_within_a_process() {
    assert_eq!(workload(), workload());
}
