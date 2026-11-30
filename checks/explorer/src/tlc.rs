//! TLC, run directly on a module in `tla/` with the same instance's constants. It reads the app
//! independently of everything else here. A run that does not finish is an error and not a pass.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// TLC sizes its tables from the heap it may have, a quarter of the machine by default, and touches
/// them all at the start. These searches are tiny, and the machine is shared.
const JAVA_OPTIONS: &str = "-Xmx256m -XX:ParallelGCThreads=1 -XX:TieredStopAtLevel=1";

/// Where TLC finds the modules, and where it may write.
pub struct Tlc {
    pub modules: PathBuf,
    pub scratch: PathBuf,
}

/// All that one run found.
pub struct SafetyRun {
    /// Each state, as `variable=value` lines in order, with no white space.
    pub states: BTreeSet<String>,
    /// The first bad run for each invariant, state by state, in the same form.
    pub violations: BTreeMap<String, Vec<String>>,
    pub depth: u64,
}

/// One state in one form: the lines sorted, with no white space in them.
pub fn state_text(mut lines: Vec<String>) -> String {
    for line in &mut lines {
        line.retain(|c| !c.is_whitespace());
    }
    lines.sort();
    lines.join("\n")
}

impl Tlc {
    /// A folder of its own for one run, with the module in it.
    fn prepare(&self, module: &str, name: &str, config: &str) -> Result<PathBuf, String> {
        let dir = self.scratch.join(format!("{module}-{name}"));
        fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let file = format!("{module}.tla");
        fs::copy(self.modules.join(&file), dir.join(&file)).map_err(|e| format!("{file}: {e}"))?;
        fs::write(dir.join("run.cfg"), config).map_err(|e| format!("run.cfg: {e}"))?;
        Ok(dir)
    }

    fn run(&self, dir: &Path, module: &str, flags: &[&str]) -> Result<(Option<i32>, String), String> {
        let out = Command::new("tlc")
            .current_dir(dir)
            .env("JAVA_TOOL_OPTIONS", JAVA_OPTIONS)
            .args(["-workers", "1", "-deadlock", "-metadir", "meta", "-config", "run.cfg"])
            .args(flags)
            .arg(format!("{module}.tla"))
            .stdin(Stdio::null())
            .output()
            .map_err(|e| format!("tlc can't run: {e}"))?;
        Ok((out.status.code(), String::from_utf8_lossy(&out.stdout).to_string()))
    }

    /// The whole state set, and the first bad run for each invariant.
    pub fn safety(
        &self,
        module: &str,
        name: &str,
        constants: &[String],
        invariants: &[&str],
    ) -> Result<SafetyRun, String> {
        let mut config = String::from("INIT Init\nNEXT Next\n");
        for constant in constants {
            config.push_str(&format!("CONSTANT {constant}\n"));
        }
        for invariant in invariants {
            config.push_str(&format!("INVARIANT {invariant}\n"));
        }
        let dir = self.prepare(module, name, &config)?;
        let (code, output) = self.run(&dir, module, &["-continue", "-dump", "states"])?;
        if !matches!(code, Some(0 | 12)) || !output.contains(" 0 states left on queue") {
            return Err(format!("TLC did not finish {module}, exit {code:?}:\n{output}"));
        }
        let dump = fs::read_to_string(dir.join("states.dump")).map_err(|e| format!("states.dump: {e}"))?;
        let depth = output.lines().find_map(|line| {
            let rest = line.strip_prefix("The depth of the complete state graph search is ")?;
            rest.trim_end_matches('.').parse().ok()
        });
        Ok(SafetyRun {
            states: read_states(&dump).into_iter().collect(),
            violations: read_violations(&output),
            depth: depth.ok_or_else(|| format!("TLC printed no depth for {module}:\n{output}"))?,
        })
    }

    /// Whether a temporal property of the module's `Spec` fails, under the fairness `Spec` states.
    pub fn property_fails(&self, module: &str, constants: &[String], property: &str) -> Result<bool, String> {
        let mut config = String::from("SPECIFICATION Spec\n");
        for constant in constants {
            config.push_str(&format!("CONSTANT {constant}\n"));
        }
        config.push_str(&format!("PROPERTY {property}\n"));
        let dir = self.prepare(module, property, &config)?;
        match self.run(&dir, module, &[])? {
            (Some(0), output) if output.contains("No error has been found") => Ok(false),
            (Some(13), _) => Ok(true),
            (code, output) => Err(format!(
                "TLC did not finish {module} {property}, exit {code:?}:\n{output}"
            )),
        }
    }
}

/// Reads states out of TLC's output, each starting at a `State n:` line. A line that belongs to no state
/// ends what came before it.
fn read_states(text: &str) -> Vec<String> {
    let mut states = Vec::new();
    let mut lines: Option<Vec<String>> = None;
    for line in text.lines() {
        if line.starts_with("State ") {
            states.extend(lines.take().map(state_text));
            lines = Some(Vec::new());
        } else if let Some(open) = &mut lines {
            if let Some(variable) = line.strip_prefix("/\\ ") {
                open.push(variable.to_string());
            } else if line.starts_with(' ') {
                if let Some(last) = open.last_mut() {
                    last.push_str(line);
                }
            } else {
                states.extend(lines.take().map(state_text));
            }
        }
    }
    states.extend(lines.map(state_text));
    states
}

/// Each invariant's first bad run, from a run with `-continue`, which prints them all as it finds them.
fn read_violations(output: &str) -> BTreeMap<String, Vec<String>> {
    let mut violations = BTreeMap::new();
    let mut lines = output.lines().peekable();
    while let Some(line) = lines.next() {
        let Some(rest) = line.strip_prefix("Error: Invariant ") else {
            continue;
        };
        let name = rest.split(' ').next().unwrap_or_default().to_string();
        let mut block = String::new();
        while let Some(next) = lines.next_if(|next| !next.starts_with("Error: Invariant ")) {
            if next.starts_with("Error: The behavior") {
                continue;
            }
            if !(next.starts_with("State ") || next.starts_with("/\\ ") || next.starts_with(' ') || next.is_empty()) {
                break;
            }
            block.push_str(next);
            block.push('\n');
        }
        violations.entry(name).or_insert_with(|| read_states(&block));
    }
    violations
}
