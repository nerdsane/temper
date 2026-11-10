//! The seed set of the install gate's last step (S-VERIFY-10), and what the seed program answers of a bundle, which
//! admission reads back. It is here, in the IR crate, so that the seed program, which runs the simulator, links no
//! loader: admission hands it the app the one loader made, as the IR's canonical bytes (`SeedInput`), and nothing of a
//! skin crosses (`checks/49-one-loader`).

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use crate::encoding::{from_ir_bytes, value_to_ir_bytes};
use crate::kinds::App;
use crate::limits::{DepthLeft, RECURSION};

/// The fixed seeds every bundle runs on, each on the kernel's own simulator with its faults on.
pub const SEED_SET: [u64; 8] = [1, 2, 3, 4, 5, 6, 7, 8];

/// The faults the seed set must reach, as SPEC lists them, each by the simulator's kind: an actor's log holder crashing,
/// another node taking over, and messages between actors arriving late and twice. A seed set that reached none of one is
/// a run with that fault off, and says nothing of it, so the step fails.
pub const FAULTS_TO_REACH: [(&str, &str); 4] = [
    ("a log holder crashing", "CrashRestart"),
    ("another node taking over", "Takeover"),
    ("a message arriving late", "MessageDelayed"),
    ("a message arriving twice", "MessageDuplicated"),
];

/// The fault the seed set must also reach when the app makes an outside call, as the seed program counts it: a step of
/// such a call failing by the outside world's seed, so that the call fails, times out or comes back unknown.
pub const FAULTS_TO_REACH_CALLING_OUT: [(&str, &str); 1] = [(
    "an outside call failing, timing out or coming back unknown",
    "OutsideStepFailed",
)];

/// The faults SPEC lists that no seed's run draws yet, which every verdict's basis names as not run, so it claims no
/// more than the seeds checked.
pub const FAULTS_NOT_RUN: [&str; 1] =
    ["nodes adopting a deploy at different moments: no seed's workload deploys a second version yet"];

/// How one seed ran.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SeedRun {
    pub seed: u64,
    pub trace: String,
    pub commits: u64,
    /// Where it failed and on what, if it did.
    pub failed: Option<(u64, String)>,
}

/// What the seed program answers of one bundle.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SeedAnswer {
    /// The bundle's hash, as the seed program read it.
    pub bundle: String,
    pub runs: Vec<SeedRun>,
    /// How many times each kind of fault landed over every run, by the simulator's name.
    pub landed: Vec<(String, u64)>,
}

/// A line with no line's end in it.
fn one_line(text: &str) -> String {
    text.replace(['\n', '\r'], " ")
}

impl SeedAnswer {
    /// The answer as the seed program prints it, one line each, the last saying it is whole.
    pub fn lines(&self) -> Vec<String> {
        let mut lines = Vec::from([format!("seeds bundle {}", self.bundle)]);
        for run in &self.runs {
            let SeedRun {
                seed,
                trace,
                commits,
                failed,
            } = run;
            lines.push(match failed {
                None => format!("seed {seed} passed trace {trace} commits {commits}"),
                Some((transition, why)) => format!(
                    "seed {seed} failed trace {trace} commits {commits} transition {transition}: {}",
                    one_line(why)
                ),
            });
        }
        for (kind, times) in &self.landed {
            lines.push(format!("landed {kind} {times}"));
        }
        lines.push("seeds end".to_string());
        lines
    }

    /// What the seed program printed, read back. Anything else in it, or no last line, is no answer.
    pub fn read(text: &str) -> Result<Self, String> {
        let mut answer = SeedAnswer::default();
        let mut ended = false;
        for line in text.lines() {
            if ended {
                return Err(format!("a line past its end: {line}"));
            }
            let words: Vec<&str> = line.split(' ').collect();
            let number = |word: &str| word.parse::<u64>().map_err(|_| format!("not a number: {line}"));
            match words.as_slice() {
                ["seeds", "bundle", hash] if answer.bundle.is_empty() => answer.bundle = (*hash).to_string(),
                ["seed", seed, "passed", "trace", trace, "commits", commits] => answer.runs.push(SeedRun {
                    seed: number(seed)?,
                    trace: (*trace).to_string(),
                    commits: number(commits)?,
                    failed: None,
                }),
                [
                    "seed",
                    seed,
                    "failed",
                    "trace",
                    trace,
                    "commits",
                    commits,
                    "transition",
                    at,
                    ..,
                ] => {
                    let at = at.strip_suffix(':').ok_or_else(|| format!("no reason: {line}"))?;
                    let head = format!("seed {seed} failed trace {trace} commits {commits} transition {at}: ");
                    let why = line
                        .strip_prefix(&head)
                        .ok_or_else(|| format!("not one failure: {line}"))?;
                    answer.runs.push(SeedRun {
                        seed: number(seed)?,
                        trace: (*trace).to_string(),
                        commits: number(commits)?,
                        failed: Some((number(at)?, why.to_string())),
                    });
                }
                ["landed", kind, times] => answer.landed.push(((*kind).to_string(), number(times)?)),
                ["seeds", "end"] => ended = true,
                _ => return Err(format!("not a line of an answer: {line}")),
            }
        }
        if !ended {
            return Err("it has no last line, so it was cut short".to_string());
        }
        Ok(answer)
    }

    /// Why this answer refuses the bundle with this hash, or `None` if it admits it: it must be of this bundle and of
    /// every seed of the set, in order, with each passing, and its runs must have reached each kind of fault listed, and
    /// for an app that makes an outside call, an outside call failing too.
    pub fn refusal(&self, bundle: &str, calls_out: bool) -> Option<String> {
        if self.bundle != bundle {
            return Some(format!(
                "the seed program answered of bundle {}, not this one",
                self.bundle
            ));
        }
        let seeds: Vec<u64> = self.runs.iter().map(|run| run.seed).collect();
        if seeds != SEED_SET {
            return Some(format!(
                "the seed program ran seeds {seeds:?}, not the set {SEED_SET:?}"
            ));
        }
        if let Some(run) = self.runs.iter().find(|run| run.failed.is_some()) {
            let (transition, why) = run.failed.clone().unwrap_or_default();
            return Some(format!(
                "seed {} failed at transition {transition}, trace {}: {why}; replay it with temper-seeds --seed {}",
                run.seed, run.trace, run.seed
            ));
        }
        let calling_out = FAULTS_TO_REACH_CALLING_OUT.iter().filter(|_| calls_out);
        for (fault, kind) in FAULTS_TO_REACH.iter().chain(calling_out) {
            let reached = self
                .landed
                .iter()
                .any(|(name, times)| name.as_str() == *kind && *times > 0);
            if !reached {
                return Some(format!(
                    "the seed set's runs reached no {kind}, {fault}, so they say nothing of that fault"
                ));
            }
        }
        None
    }
}

/// What admission hands the seed program: the bundle's hash, then the app the one loader made, as the IR's canonical
/// bytes in hex, a line each.
pub struct SeedInput;

impl SeedInput {
    /// The input for this app of this bundle, or `None` if the app has no canonical bytes.
    pub fn of(bundle: &str, app: &App) -> Option<String> {
        let depth = || DepthLeft::of(RECURSION);
        let bytes = value_to_ir_bytes(app, depth(), depth()).ok()?;
        let hex: String = bytes.as_slice().iter().map(|byte| format!("{byte:02x}")).collect();
        Some(format!("{bundle}\n{hex}\n"))
    }

    /// The bundle's hash and its app, read back, or why they do not read.
    pub fn read(text: &str) -> Result<(String, App), String> {
        let mut lines = text.lines();
        let bundle = lines.next().filter(|hash| !hash.is_empty()).ok_or("no bundle hash")?;
        let hex = lines.next().ok_or("no app")?;
        if lines.next().is_some() {
            return Err("more than a hash and an app".to_string());
        }
        let digit = |byte: u8| char::from(byte).to_digit(16);
        let pairs = hex.as_bytes().chunks(2);
        let bytes: Option<Vec<u8>> = pairs
            .map(|pair| match pair {
                [high, low] => u8::try_from(digit(*high)?.checked_mul(16)?.checked_add(digit(*low)?)?).ok(),
                _ => None,
            })
            .collect();
        let bytes = bytes.ok_or("the app is not hex")?;
        let app = from_ir_bytes::<App>(&bytes, DepthLeft::of(RECURSION)).map_err(|why| format!("{why:?}"))?;
        Ok((bundle.to_string(), app))
    }
}
