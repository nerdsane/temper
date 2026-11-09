//! covers = ["S-COMMIT-03"]
//! route = "dst"
//!
//! A caller's key and trace context go through their types before a commit holds them (S-DOOR-09, C-03). A key is one
//! line within its bound, and past that it is refused like a missing one, and writes nothing. A trace context is a W3C
//! traceparent, and anything else is ignored, as W3C says a receiver does, so its write commits and holds none of it.
//! Under the seed's faults, no commit of a request ever holds either in any other form, and what does commit reads
//! back as it was sent.
use super::accounts::{LogView, Rule, Script, Writes, body_of, money, plain, request_of, script_then_faults};
use crate::Ending;
use temper_kernel::commit::{CommitKey, MoveReply, MoveRequest, RefusedFor};
use temper_sim::{Failure, Request, Schedule};

const ACCOUNT: &str = "typed";
/// What each bad text holds, as a key someone pasted would, so what reached a commit can be found.
const MARK: &str = "sk-live-mark";
const NO_KEYS: [&str; 4] = ["sk-live-mark\n", "sk-live\tmark", "sk-live-mark\r\nnext: line", "   "];
const NO_TRACES: [&str; 8] = [
    "sk-live-mark",
    "00-sk-live-mark",
    "00-0af7651916cd43dd8448eb211c80319c-b7ad6b7169203331",
    "00-00000000000000000000000000000000-b7ad6b7169203331-01",
    "00-0af7651916cd43dd8448eb211c80319c-0000000000000000-01",
    "00-0AF7651916CD43DD8448EB211C80319C-b7ad6b7169203331-01",
    "01-0af7651916cd43dd8448eb211c80319c-b7ad6b7169203331-01",
    "00-0af7651916cd43dd8448eb211c80319c-b7ad6b7169203331-01-sk-live-mark",
];
const A_TRACE: &str = "00-0af7651916cd43dd8448eb211c80319c-b7ad6b7169203331-01";
/// Keys the site sends: a caller's own, of any alphabet, so long as it is one line.
const KEYS: [&str; 2] = ["run:42", "run:42/step 3?é=1 #"];

fn traced(key: &str, trace: &str) -> MoveRequest {
    MoveRequest {
        trace_context: trace.as_bytes().to_vec(),
        ..money("Deposit", ACCOUNT, key, 1)
    }
}

/// What a commit holds of who asked, as its types read it: `Ok` or what is wrong with it.
fn holds_only_its_types(view: &LogView) -> Result<(), String> {
    for commit in &view.commits {
        if format!("{commit:?}").contains(MARK) {
            return Err(format!("{}: it holds a caller's text: {commit:?}", view.at(commit)));
        }
        if let CommitKey::Caller(key) = &commit.key
            && (key.chars().any(char::is_control) || key.trim().is_empty())
        {
            return Err(format!("{}: it commits under the key {key:?}", view.at(commit)));
        }
        if !commit.trace_context.is_empty() && commit.trace_context != A_TRACE.as_bytes() {
            return Err(format!(
                "{}: it holds the trace context {:?}",
                view.at(commit),
                String::from_utf8_lossy(&commit.trace_context)
            ));
        }
    }
    Ok(())
}

#[derive(Debug, Default)]
struct Asks {
    writes: Writes,
}
impl Rule for Asks {
    fn view(&mut self, view: &LogView) -> Result<(), String> {
        holds_only_its_types(view)
    }
    fn next(&mut self, rng: &mut Schedule) -> Option<Request> {
        Some(self.writes.next(rng, |rng, made| {
            let request = match rng.choose(3) {
                0 => money("Deposit", ACCOUNT, NO_KEYS[rng.choose(NO_KEYS.len())], 1),
                1 => traced(&format!("run:{made}"), NO_TRACES[rng.choose(NO_TRACES.len())]),
                _ => traced(&format!("run:{made}"), A_TRACE),
            };
            request_of(&request)
        }))
    }
}

/// This request is refused for its key, and leaves its log as it was.
fn stops(run: &mut Script<'_, Asks>, what: &str, request: &MoveRequest, rows: usize) -> Result<(), Failure> {
    let reply = run.ask(1, ACCOUNT, &body_of(request))?;
    let refused = matches!(
        reply,
        MoveReply::Refused {
            reason: RefusedFor::NoKey,
        }
    );
    run.require(refused, || format!("{what} answered {reply:?}"))?;
    let log = run.log(ACCOUNT)?;
    run.require(log.commits.len() == rows, || {
        format!("{what} left {} commits, and there were {rows}", log.commits.len())
    })
}

fn script(run: &mut Script<'_, Asks>) -> Result<(), Failure> {
    let open = body_of(&plain("Open", ACCOUNT, "open"));
    run.expect("a first move", (1, ACCOUNT), &open, &MoveReply::Applied { position: 0 })?;
    for key in NO_KEYS {
        stops(run, &format!("the key {key:?}"), &money("Deposit", ACCOUNT, key, 5), 1)?;
    }
    for (trace, position) in NO_TRACES.into_iter().zip(1..) {
        let key = format!("untraced:{position}");
        let applied = MoveReply::Applied { position };
        run.expect(trace, (1, ACCOUNT), &body_of(&traced(&key, trace)), &applied)?;
        let log = run.log(ACCOUNT)?;
        let dropped = log
            .commit_at(position)
            .is_some_and(|commit| commit.trace_context.is_empty());
        run.require(dropped, || {
            format!("{trace:?} reads back as {:?}", log.commit_at(position))
        })?;
    }
    let after = u64::try_from(NO_TRACES.len()).expect("a short list");
    for (key, position) in KEYS.into_iter().zip(after + 1..) {
        let applied = MoveReply::Applied { position };
        run.expect(key, (1, ACCOUNT), &body_of(&traced(key, A_TRACE)), &applied)?;
        let log = run.log(ACCOUNT)?;
        let read_back = log.commit_at(position).is_some_and(|commit| {
            commit.key == CommitKey::Caller(key.to_owned()) && commit.trace_context == A_TRACE.as_bytes()
        });
        run.require(read_back, || {
            format!("{key} with {A_TRACE} reads back as {:?}", log.commit_at(position))
        })?;
    }
    let log = run.log(ACCOUNT)?;
    holds_only_its_types(&log).map_err(|said| run.failed(said))
}

pub fn run(seed: u64) -> Ending {
    script_then_faults(seed, Asks::default(), script)
}
