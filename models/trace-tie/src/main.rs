//! `trace-tie walk`: seeded walks of the log model, holding the trace check's copy of the protocol to
//! it both ways. `trace-tie replay <file>`: a log of protocol steps, judged by that copy.
//! `README.md` says what each reaches, and what it does not.
#[path = "../../kernel/stateright/log/src/model.rs"]
mod model;
#[path = "../../kernel/stateright/log/src/props.rs"]
mod props;
#[path = "../../../crates/temper-sim/src/protocol.rs"]
mod protocol;
#[path = "../../../crates/temper-sim/src/protocol_log.rs"]
mod protocol_log;

use model::{Body, LogModel, Node, Role, Size, State, Step};
use protocol::{Down, EpochRecord, Heard, Hold, Holder, Illegal, Load, LetGo, Protocol, ProtocolStep, ReadId, Says};
use stateright::Model;
use std::collections::BTreeMap;
use std::process::ExitCode;

const ACTOR: &str = "the-actor";
/// Long enough to reach takeovers on takeovers, and short enough that there are many.
const WALKS: u64 = 600;
const LONGEST_WALK: usize = 90;
const WORDS: Says = Says { error: false, digest: 1 };

/// What the protocol steps name that the model does not, along one walk.
#[derive(Clone, Default)]
struct Names {
    boots: BTreeMap<Node, u64>,
    /// Who was granted each epoch, under the boot it then had.
    granted: BTreeMap<u8, Holder>,
    next_number: u64,
    /// The ticket each node's write in flight waits under.
    tickets: BTreeMap<Node, u64>,
    /// The last commit in each epoch's area.
    commits: BTreeMap<u8, u64>,
    /// The commit each file of each epoch's area holds.
    built: BTreeMap<(u8, u64), u64>,
}
impl Names {
    fn holder(&self, n: Node) -> Holder {
        Holder {
            node: u64::from(n) + 1,
            boot: self.boots.get(&n).copied().unwrap_or(1),
        }
    }
    fn hold(&self, n: Node, epoch: u8) -> Hold {
        Hold {
            holder: self.holder(n),
            actor: ACTOR.to_owned(),
            epoch: u64::from(epoch),
        }
    }
    fn number(&mut self) -> u64 {
        self.next_number += 1;
        self.next_number
    }
    fn read(&mut self, n: Node, found: Option<EpochRecord>) -> (ReadId, ProtocolStep) {
        let read = ReadId {
            reader: self.holder(n),
            sequence: self.number(),
        };
        let step = ProtocolStep::ReadEpochRecord {
            read,
            actor: ACTOR.to_owned(),
            found,
        };
        (read, step)
    }
}

/// `store.epoch[a]` and `store.owner[a]`, as the walk has named them.
fn record(s: &State, names: &Names) -> Option<EpochRecord> {
    (s.store.epoch > 0).then(|| EpochRecord {
        owner: s.store.owner.and_then(|_| names.granted.get(&s.store.epoch).copied()),
        epoch: u64::from(s.store.epoch),
    })
}

/// `restore(a)`, as the load a holder reports.
fn load_of(s: &State) -> Load {
    let area = s.store.areas.iter().enumerate().rev().find(|(_, area)| area.snap.is_some());
    area.map_or(Load::New, |(epoch, area)| Load::Restored {
        from: epoch as u64,
        through: area.len() as u64,
    })
}

/// A reply that goes through the gate there and then: a repeat's first receipt, or a read.
fn reply_through_the_gate(n: Node, s: &State, names: &mut Names) -> Vec<ProtocolStep> {
    let x = &s.nodes[n as usize];
    let hold = names.hold(n, x.epoch);
    let ticket = names.number();
    let commit = names.commits.get(&x.epoch).copied().unwrap_or(0);
    let (read, reads) = names.read(n, record(s, names));
    vec![
        ProtocolStep::Request {
            hold: hold.clone(),
            message: ticket,
            rows: None,
        },
        ProtocolStep::Stage {
            hold: hold.clone(),
            ticket,
            message: Some(ticket),
            commit,
            database: None,
            sends: vec![],
        },
        ProtocolStep::Bind {
            hold: hold.clone(),
            ticket,
            file: u64::from(x.next_spot),
        },
        reads,
        ProtocolStep::Recheck {
            hold,
            read,
            tickets: vec![ticket],
        },
    ]
}

/// A write's run, up to its file being built.
fn write_built(n: Node, s: &State, names: &mut Names) -> Vec<ProtocolStep> {
    let x = &s.nodes[n as usize];
    let hold = names.hold(n, x.epoch);
    let ticket = names.number();
    let commit = names.commits.get(&x.epoch).copied().unwrap_or(0) + 1;
    names.commits.insert(x.epoch, commit);
    names.tickets.insert(n, ticket);
    let file = u64::from(x.next_spot) + 1;
    names.built.insert((x.epoch, file), commit);
    vec![
        ProtocolStep::Request {
            hold: hold.clone(),
            message: ticket,
            rows: None,
        },
        ProtocolStep::Stage {
            hold: hold.clone(),
            ticket,
            message: Some(ticket),
            commit,
            database: None,
            sends: vec![],
        },
        ProtocolStep::StageFile {
            hold: hold.clone(),
            file,
            snapshot: false,
            commit,
        },
        ProtocolStep::Bind { hold, ticket, file },
    ]
}

/// The protocol steps a step the model took stands for.
fn allowed(step: Step, s: &State, t: &State, names: &mut Names) -> Vec<ProtocolStep> {
    match step {
        Step::Acquire(n) => {
            let epoch = t.store.epoch;
            let hold = names.hold(n, epoch);
            names.granted.insert(epoch, hold.holder);
            vec![
                ProtocolStep::EpochWritten {
                    actor: ACTOR.to_owned(),
                    record: EpochRecord {
                        owner: Some(hold.holder),
                        epoch: hold.epoch,
                    },
                },
                ProtocolStep::Acquire { hold },
            ]
        }
        Step::Recover(n) => {
            let x = &s.nodes[n as usize];
            let hold = names.hold(n, x.epoch);
            names.commits.insert(x.epoch, 1);
            names.built.insert((x.epoch, 1), 1);
            vec![
                ProtocolStep::Recover {
                    hold: hold.clone(),
                    load: load_of(s),
                },
                ProtocolStep::StageFile {
                    hold,
                    file: 1,
                    snapshot: true,
                    commit: 1,
                },
            ]
        }
        Step::Recheck(n) => {
            let x = &s.nodes[n as usize];
            let hold = names.hold(n, x.epoch);
            let (read, reads) = names.read(n, record(s, names));
            match x.in_flight.as_ref().map(|part| &part.body) {
                // The program counts the node as loaded once it has restored, so here it only reads.
                Some(Body::Snap(_)) => vec![reads],
                _ => {
                    let ticket = names.tickets.remove(&n).unwrap_or_default();
                    vec![
                        reads,
                        ProtocolStep::Recheck {
                            hold: hold.clone(),
                            read,
                            tickets: vec![ticket],
                        },
                        ProtocolStep::Answer {
                            node: hold.holder.node,
                            message: ticket,
                            says: WORDS,
                        },
                        ProtocolStep::CallerHears {
                            node: hold.holder.node,
                            says: WORDS,
                            from: Heard::Here,
                        },
                    ]
                }
            }
        }
        Step::Sync(n) => {
            let (_, reads) = names.read(n, record(s, names));
            names.tickets.remove(&n);
            vec![
                reads,
                ProtocolStep::Unload {
                    node: names.holder(n).node,
                    actor: ACTOR.to_owned(),
                    how: LetGo::Lost,
                },
            ]
        }
        Step::Request(n, _) if t.nodes[n as usize].in_flight.is_some() => write_built(n, s, names),
        Step::Request(n, _) | Step::Read(n) => {
            let x = &s.nodes[n as usize];
            let mut steps = reply_through_the_gate(n, s, names);
            let ticket = names.next_number - 1;
            steps.push(ProtocolStep::Answer {
                node: names.holder(n).node,
                message: ticket,
                says: WORDS,
            });
            steps.push(ProtocolStep::CallerHears {
                node: names.holder(n).node,
                says: WORDS,
                from: Heard::Here,
            });
            debug_assert_eq!(x.epoch, s.store.epoch);
            steps
        }
        Step::StoreReceive(epoch, spot) => stored(epoch, spot, names).into_iter().collect(),
        Step::Crash(n) => {
            let node = names.holder(n).node;
            *names.boots.entry(n).or_insert(1) += 1;
            names.tickets.remove(&n);
            vec![ProtocolStep::Crash { node, how: Down::Died }]
        }
        Step::Resend(_) | Step::Drop(..) | Step::Restart(_) | Step::Unload(_) | Step::Load(_) => vec![],
    }
}

fn stored(epoch: u8, spot: u8, names: &Names) -> Option<ProtocolStep> {
    let holder = *names.granted.get(&epoch)?;
    let file = u64::from(spot) + 1;
    Some(ProtocolStep::StoreReceive {
        hold: Hold {
            holder,
            actor: ACTOR.to_owned(),
            epoch: u64::from(epoch),
        },
        file,
        snapshot: spot == 0,
        commit: names.built.get(&(epoch, file)).copied(),
    })
}

/// The protocol steps that would stand for a step the model refuses, where the copy must refuse too,
/// and which of the model's rules this is. `None` where the two do not share the rule.
fn forbidden(step: Step, s: &State, names: &mut Names) -> Option<(&'static str, Vec<ProtocolStep>)> {
    match step {
        // G-POS: only the area's next spot. Past it, the file is built first, so only the position is
        // wrong. The model has one write in flight, so it can only say this of a part it never sends.
        Step::StoreReceive(epoch, spot) if s.store.areas.get(epoch as usize)?.len() != spot as usize => {
            let holder = *names.granted.get(&epoch)?;
            let hold = Hold {
                holder,
                actor: ACTOR.to_owned(),
                epoch: u64::from(epoch),
            };
            let area = s.store.areas.get(epoch as usize)?.len();
            let built = names.built.keys().filter(|(of, _)| *of == epoch).count() as u64;
            let mut steps = vec![];
            for file in built + 1..=u64::from(spot) + 1 {
                let commit = names.commits.get(&epoch).copied().unwrap_or(0) + file;
                names.built.insert((epoch, file), commit);
                steps.push(ProtocolStep::StageFile {
                    hold: hold.clone(),
                    file,
                    snapshot: file == 1,
                    commit,
                });
            }
            steps.extend(stored(epoch, spot, names));
            let rule = if (spot as usize) < area {
                "StoreReceive, a spot already filled"
            } else {
                "StoreReceive, past the next spot"
            };
            Some((rule, steps))
        }
        // G-RECHECK: the write is stored, and the epoch is still this node's.
        Step::Recheck(n) => {
            let x = &s.nodes[n as usize];
            let part = x.in_flight.as_ref()?;
            let Body::Write(_) = part.body else { return None };
            let ticket = *names.tickets.get(&n)?;
            let hold = names.hold(n, x.epoch);
            let (read, reads) = names.read(n, record(s, names));
            let rule = if x.epoch != s.store.epoch {
                "Recheck, the epoch moved on"
            } else {
                "Recheck, not stored"
            };
            let recheck = ProtocolStep::Recheck {
                hold,
                read,
                tickets: vec![ticket],
            };
            Some((rule, vec![reads, recheck]))
        }
        // G-RECHECK, for a reply a read or a repeat gives from a holder that has been replaced.
        Step::Read(n) | Step::Request(n, _) if model::serving(&s.nodes[n as usize]) && s.nodes[n as usize].epoch != s.store.epoch => {
            let replaced = matches!(step, Step::Read(_))
                || s.nodes[n as usize].view.iter().any(|c| matches!(step, Step::Request(_, k) if k == c.key));
            replaced.then(|| ("a reply from a replaced holder", reply_through_the_gate(n, s, names)))
        }
        // Serving: a follower runs nothing.
        Step::Request(n, _) if s.nodes[n as usize].role == Role::Follower => {
            let hold = names.hold(n, s.store.epoch);
            let request = ProtocolStep::Request {
                hold,
                message: names.number(),
                rows: None,
            };
            Some(("Request on a follower", vec![request]))
        }
        // SC-1: a follower loads nothing, under an epoch that is not its own.
        Step::Recover(n) if s.nodes[n as usize].role == Role::Follower => {
            let hold = names.hold(n, s.store.epoch);
            (names.granted.get(&s.store.epoch) != Some(&hold.holder)).then(|| {
                let load = ProtocolStep::Recover {
                    hold,
                    load: load_of(s),
                };
                ("Recover on a follower", vec![load])
            })
        }
        _ => None,
    }
}

/// A step the model has in its vocabulary at this state, beyond the ones `actions` lists: a store step
/// for every position, so that the model's own refusal is asked about.
fn every_step(model: &LogModel, s: &State) -> Vec<Step> {
    let mut steps = vec![];
    model.actions(s, &mut steps);
    for (epoch, area) in s.store.areas.iter().enumerate() {
        for spot in 0..=area.len() + 2 {
            if let (Ok(epoch), Ok(spot)) = (u8::try_from(epoch), u8::try_from(spot)) {
                steps.push(Step::StoreReceive(epoch, spot));
            }
        }
    }
    steps
}

/// A step must also read back from its line as itself, since a log is what QA's runs will leave.
fn takes(protocol: &mut Protocol, steps: &[ProtocolStep]) -> Result<(), (usize, Illegal)> {
    for (at, step) in steps.iter().enumerate() {
        let line = protocol_log::line_of(step);
        assert_eq!(protocol_log::step_of(&line).as_ref(), Ok(step), "{line}");
        protocol.take_step(step).map_err(|illegal| (at, illegal))?;
    }
    Ok(())
}

#[derive(Default)]
struct Asked {
    allowed: BTreeMap<String, u64>,
    refused: BTreeMap<&'static str, u64>,
}

/// xorshift, so a walk is the same on every run.
fn next(state: &mut u64) -> u64 {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    *state
}

fn step_name(step: Step) -> String {
    format!("{step:?}").split('(').next().unwrap_or_default().to_owned()
}

fn walk(seed: u64, model: &LogModel, asked: &mut Asked) -> Result<(), String> {
    let mut random = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    let init = model.init_states();
    let mut s = init.into_iter().next().ok_or("the model has no first state")?;
    let (mut names, mut protocol) = (Names::default(), Protocol::default());
    let mut taken: Vec<Step> = vec![];
    for _ in 0..LONGEST_WALK {
        let mut can = vec![];
        for step in every_step(model, &s) {
            let mut try_names = names.clone();
            let mut try_protocol = protocol.clone();
            if let Some(t) = model.next_state(&s, step) {
                let steps = allowed(step, &s, &t, &mut try_names);
                if let Err((at, illegal)) = takes(&mut try_protocol, &steps) {
                    return Err(format!(
                        "seed {seed}: the model allows {step:?} after {taken:?}, and the copy refuses {:?}: {illegal}",
                        steps[at]
                    ));
                }
                *asked.allowed.entry(step_name(step)).or_default() += 1;
                can.push((step, t, try_names, try_protocol));
            } else if let Some((rule, steps)) = forbidden(step, &s, &mut try_names) {
                let (last, before) = steps.split_last().ok_or("a forbidden step with no steps")?;
                if let Err((at, illegal)) = takes(&mut try_protocol, before) {
                    return Err(format!(
                        "seed {seed}: on the way to asking about {step:?} after {taken:?}, the copy refuses {:?}: {illegal}",
                        before[at]
                    ));
                }
                if try_protocol.take_step(last).is_ok() {
                    return Err(format!(
                        "seed {seed}: the model forbids {step:?} after {taken:?} ({rule}), and the copy allows {last:?}"
                    ));
                }
                *asked.refused.entry(rule).or_default() += 1;
            }
        }
        if can.is_empty() {
            return Ok(());
        }
        let at = usize::try_from(next(&mut random) % can.len() as u64).map_err(|e| e.to_string())?;
        let (step, t, chosen_names, chosen_protocol) = can.swap_remove(at);
        taken.push(step);
        s = t;
        names = chosen_names;
        protocol = chosen_protocol;
    }
    Ok(())
}

/// Every step and every refusal must have been asked about, or this ties nothing.
fn walk_all() -> Result<String, String> {
    let model = LogModel {
        size: Size {
            name: "trace-tie".to_owned(),
            nodes: 3,
            keys: 2,
            max_crashes: 2,
            max_steals: 2,
            max_drops: 1,
            max_reads: 2,
            max_unloads: 0,
        },
    };
    let mut asked = Asked::default();
    for seed in 1..=WALKS {
        walk(seed, &model, &mut asked)?;
    }
    let needed = [
        "Acquire",
        "Recover",
        "Recheck",
        "Sync",
        "Request",
        "Read",
        "StoreReceive",
        "Crash",
    ];
    let unasked: Vec<&&str> = needed.iter().filter(|name| !asked.allowed.contains_key(**name)).collect();
    if !unasked.is_empty() {
        return Err(format!("no walk took {unasked:?}"));
    }
    let rules = [
        "StoreReceive, a spot already filled",
        "StoreReceive, past the next spot",
        "Recheck, the epoch moved on",
        "Recheck, not stored",
        "a reply from a replaced holder",
        "Request on a follower",
        "Recover on a follower",
    ];
    let unrefused: Vec<&&str> = rules.iter().filter(|rule| !asked.refused.contains_key(**rule)).collect();
    if !unrefused.is_empty() {
        return Err(format!("no walk asked about {unrefused:?}"));
    }
    Ok(format!(
        "the copy agrees with the log model over {WALKS} walks: allowed {:?}, refused {:?}",
        asked.allowed, asked.refused
    ))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let result = match args.as_slice() {
        ["walk"] => walk_all(),
        ["replay", file] => match std::fs::read_to_string(file) {
            Ok(log) => protocol_log::replay(&log)
                .map(|counts| format!("{file}: judged {counts:?}"))
                .map_err(|refused| format!("{file}: {refused:?}")),
            Err(error) => Err(format!("{file}: {error}")),
        },
        _ => Err("trace-tie walk | trace-tie replay <file>".to_owned()),
    };
    match result {
        Ok(said) => {
            println!("{said}");
            ExitCode::SUCCESS
        }
        Err(said) => {
            println!("{said}");
            ExitCode::FAILURE
        }
    }
}
