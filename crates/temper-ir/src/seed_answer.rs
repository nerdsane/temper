//! The seed set of the install checks' last step (S-VERIFY-10), and what the seed program answers of a bundle, which
//! admission reads back. It is here, in the IR crate, so that the seed program, which runs the simulator, links no
//! loader: admission hands it the app the one loader made, as the IR's canonical bytes (`SeedInput`), and nothing of a
//! skin crosses (`checks/49-one-loader`). Its answer comes back the same way, through the IR's one encoder, so no word of
//! it is read as text: what it prints for a person to read is [`SeedAnswer::lines`], and nothing reads that back.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use crate::encoding::{Canonical, from_ir_bytes, value_to_ir_bytes};
use crate::errors::SeedStepError;
use crate::hash::{Hash, bytes_of_hex, hex_of};
use crate::kinds::App;
use crate::limits::{DepthLeft, RECURSION, SEEDS_AT_ADMISSION, SEEDS_PAST_THE_SET};
use crate::values::{Name, Text};

/// The fixed seeds every bundle runs on, each on the kernel's own simulator with its faults on: from one, as many as
/// `SEEDS_AT_ADMISSION` says.
pub fn seed_set() -> Vec<u64> {
    (1..=SEEDS_AT_ADMISSION.value().0).collect()
}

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
    /// The module calls its nodes ran, by the module host's own count.
    pub module_calls: u64,
    /// The takeovers of a live holder it reached, so a seed that reached none says so.
    pub takeovers: u64,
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
            let (seed, trace, commits) = (run.seed, &run.trace, run.commits);
            let (calls, takeovers) = (run.module_calls, run.takeovers);
            let ran = format!("trace {trace} commits {commits} module calls {calls} takeovers {takeovers}");
            lines.push(match &run.failed {
                None => format!("seed {seed} passed {ran}"),
                Some((at, why)) => format!("seed {seed} failed {ran} transition {at}: {}", one_line(why)),
            });
        }
        for (kind, times) in &self.landed {
            lines.push(format!("landed {kind} {times}"));
        }
        lines.push("seeds end".to_string());
        lines
    }

    /// The answer as the seed program hands it back, one line: the IR's canonical form of each of its parts in turn, in
    /// hex. `None` if a part has no canonical form.
    pub fn encoded(&self) -> Option<String> {
        let depth = || DepthLeft::of(RECURSION);
        let mut out = Vec::new();
        let seeds: Vec<u64> = self.runs.iter().map(|run| run.seed).collect();
        let commits: Vec<u64> = self.runs.iter().map(|run| run.commits).collect();
        let calls: Vec<u64> = self.runs.iter().map(|run| run.module_calls).collect();
        let takeovers: Vec<u64> = self.runs.iter().map(|run| run.takeovers).collect();
        let traces: Vec<Text> = self.runs.iter().map(|run| Text::from(run.trace.as_str())).collect();
        let (failed_at, failed_why): (Vec<Option<u64>>, Vec<Option<Text>>) = self
            .runs
            .iter()
            .map(|run| {
                run.failed
                    .as_ref()
                    .map(|(at, why)| (*at, Text::from(why.as_str())))
                    .unzip()
            })
            .unzip();
        let kinds: Vec<Text> = self.landed.iter().map(|(kind, _)| Text::from(kind.as_str())).collect();
        let times: Vec<u64> = self.landed.iter().map(|(_, times)| *times).collect();
        Text::from(self.bundle.as_str()).encode(&mut out, depth()).ok()?;
        seeds.encode(&mut out, depth()).ok()?;
        traces.encode(&mut out, depth()).ok()?;
        commits.encode(&mut out, depth()).ok()?;
        calls.encode(&mut out, depth()).ok()?;
        takeovers.encode(&mut out, depth()).ok()?;
        failed_at.encode(&mut out, depth()).ok()?;
        failed_why.encode(&mut out, depth()).ok()?;
        kinds.encode(&mut out, depth()).ok()?;
        times.encode(&mut out, depth()).ok()?;
        Some(hex_of(&out))
    }

    /// What the seed program handed back, read through the IR's one decoder. Anything left over, a part that does not
    /// read, or lists of runs or faults that do not pair up, is no answer.
    pub fn decoded(line: &str) -> Result<Self, SeedStepError> {
        let bytes = bytes_of_hex(line.trim()).ok_or(SeedStepError::AnswerNotHex)?;
        let said = SeedStepError::AnswerPart;
        let depth = || DepthLeft::of(RECURSION);
        let (bundle, at) = Text::decode(&bytes, 0, depth()).map_err(said)?;
        let (seeds, at) = Vec::<u64>::decode(&bytes, at, depth()).map_err(said)?;
        let (traces, at) = Vec::<Text>::decode(&bytes, at, depth()).map_err(said)?;
        let (commits, at) = Vec::<u64>::decode(&bytes, at, depth()).map_err(said)?;
        let (calls, at) = Vec::<u64>::decode(&bytes, at, depth()).map_err(said)?;
        let (takeovers, at) = Vec::<u64>::decode(&bytes, at, depth()).map_err(said)?;
        let (failed_at, at) = Vec::<Option<u64>>::decode(&bytes, at, depth()).map_err(said)?;
        let (failed_why, at) = Vec::<Option<Text>>::decode(&bytes, at, depth()).map_err(said)?;
        let (kinds, at) = Vec::<Text>::decode(&bytes, at, depth()).map_err(said)?;
        let (times, at) = Vec::<u64>::decode(&bytes, at, depth()).map_err(said)?;
        if at != bytes.len() {
            return Err(SeedStepError::AnswerPastItsEnd);
        }
        let runs = seeds.len();
        let paired = [traces.len(), commits.len(), calls.len(), takeovers.len()];
        let paired = paired.into_iter().chain([failed_at.len(), failed_why.len()]);
        if paired.into_iter().any(|count| count != runs) || kinds.len() != times.len() {
            return Err(SeedStepError::AnswerUnpaired);
        }
        let mut answer = SeedAnswer {
            bundle: bundle.as_str().to_string(),
            ..SeedAnswer::default()
        };
        let each = seeds
            .into_iter()
            .zip(traces)
            .zip(commits.into_iter().zip(calls).zip(takeovers))
            .zip(failed_at.into_iter().zip(failed_why));
        for (((seed, trace), ((commits, module_calls), takeovers)), failed) in each {
            let failed = match failed {
                (Some(at), Some(why)) => Some((at, why.as_str().to_string())),
                (None, None) => None,
                (Some(_), None) | (None, Some(_)) => return Err(SeedStepError::FailedInPart { seed }),
            };
            answer.runs.push(SeedRun {
                seed,
                trace: trace.as_str().to_string(),
                commits,
                module_calls,
                takeovers,
                failed,
            });
        }
        let landed = kinds.into_iter().zip(times);
        answer.landed = landed.map(|(kind, times)| (kind.as_str().to_string(), times)).collect();
        Ok(answer)
    }

    /// This answer with another run's after it: that run's seeds in turn, and its landings added to each kind's.
    pub fn add(&mut self, more: SeedAnswer) {
        self.runs.extend(more.runs);
        for (kind, times) in more.landed {
            match self.landed.iter_mut().find(|(known, _)| *known == kind) {
                Some((_, sum)) => *sum = sum.saturating_add(times),
                None => self.landed.push((kind, times)),
            }
        }
    }

    /// Why this answer refuses the bundle with this hash, or `None` if it admits it, when admission asked for seeds
    /// 1 to `ran`: the set's, and any past it (decision 202). It must be of this bundle and of exactly those seeds, in
    /// turn, with each passing, and its runs must have reached each kind of fault listed, and for an app that makes an
    /// outside call, an outside call failing too; and for an app with modules, a module call run, asked before the
    /// faults.
    pub fn refusal(&self, bundle: &str, ran: u64, calls_out: bool, has_modules: bool) -> Option<SeedStepError> {
        if self.bundle != bundle {
            return Some(SeedStepError::OtherBundle {
                answered: self.bundle.clone(),
            });
        }
        let seeds: Vec<u64> = self.runs.iter().map(|run| run.seed).collect();
        let (asked, least): (Vec<u64>, u64) = ((1..=ran).collect(), SEEDS_AT_ADMISSION.value().0);
        if seeds != asked || ran < least || ran > least.saturating_add(SEEDS_PAST_THE_SET.value().0) {
            return Some(SeedStepError::OtherSeeds { ran: seeds, asked });
        }
        if let Some(run) = self.runs.iter().find(|run| run.failed.is_some()) {
            let (transition, why) = run.failed.clone().unwrap_or_default();
            return Some(SeedStepError::SeedFailed {
                seed: run.seed,
                transition,
                trace: run.trace.clone(),
                why,
            });
        }
        // A module app whose seeds ran none of its modules, as one whose modules no node loaded, is refused for that
        // first, before any fault it then never reached.
        if has_modules && self.runs.iter().all(|run| run.module_calls == 0) {
            return Some(SeedStepError::NoModuleCall);
        }
        let calling_out = FAULTS_TO_REACH_CALLING_OUT.iter().filter(|_| calls_out);
        let reached = |kind: &str| self.landed.iter().any(|(name, times)| name == kind && *times > 0);
        let missed: Vec<(&'static str, &'static str)> = FAULTS_TO_REACH
            .iter()
            .chain(calling_out)
            .filter(|&&(_, kind)| !reached(kind))
            .map(|&(fault, kind)| (kind, fault))
            .collect();
        (!missed.is_empty()).then_some(SeedStepError::FaultNotReached { missed, ran })
    }
}

/// What admission hands the seed program: the bundle's hash, then the app the one loader made, as the IR's canonical
/// bytes in hex, a line each, then a line `<name> <hash> <hex>` for each module admission compiled of it.
pub struct SeedInput;

/// One module of the app as admission compiled it for a node: its name, the hash its verdict names, and the bytes held
/// under that hash, which the engine that loads them checks against it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SeedModule {
    pub module: Name,
    pub named: Hash,
    pub bytes: Vec<u8>,
}

impl SeedInput {
    /// The input for this app of this bundle, or `None` if the app has no canonical bytes.
    pub fn of(bundle: &str, app: &App) -> Option<String> {
        let depth = || DepthLeft::of(RECURSION);
        let bytes = value_to_ir_bytes(app, depth(), depth()).ok()?;
        Some(format!("{bundle}\n{}\n", hex_of(bytes.as_slice())))
    }

    /// The line one module of the app adds after it.
    pub fn module(one: &SeedModule) -> String {
        let (module, named) = (one.module.as_str(), one.named.hex());
        format!("{module} {named} {}\n", hex_of(&one.bytes))
    }

    /// The bundle's hash, its app and its modules, read back, or why they do not read.
    pub fn read(text: &str) -> Result<(String, App, Vec<SeedModule>), SeedStepError> {
        let mut lines = text.lines();
        let bundle = lines
            .next()
            .filter(|hash| !hash.is_empty())
            .ok_or(SeedStepError::InputNoHash)?;
        let hex = lines.next().ok_or(SeedStepError::InputNoApp)?;
        let modules: Option<Vec<SeedModule>> = lines.map(module_of).collect();
        let modules = modules.ok_or(SeedStepError::InputPastTheApp)?;
        let bytes = bytes_of_hex(hex).ok_or(SeedStepError::InputAppNotHex)?;
        let app = from_ir_bytes::<App>(&bytes, DepthLeft::of(RECURSION)).map_err(SeedStepError::InputApp)?;
        Ok((bundle.to_string(), app, modules))
    }
}

/// A module line of the seed program's input, or nothing if the line is not one. Every line past the app is one, so
/// what each holds is told by where it stands in the line, and no word of it is read.
fn module_of(line: &str) -> Option<SeedModule> {
    let (module, rest) = line.split_once(' ')?;
    let (named, hex) = rest.split_once(' ')?;
    Some(SeedModule {
        module: Name::parse(module).ok()?,
        named: Hash::of_hex(named)?,
        bytes: bytes_of_hex(hex)?,
    })
}
