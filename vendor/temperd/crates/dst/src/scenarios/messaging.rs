//! Messaging's storms: messages cross a simulated network under every fault, and a recovery phase
//! in which every send must end.
use super::execution::{
    EXEC_ACTORS, EXEC_MAX_CALLS, ExecClient, POISON_ACTORS, admitting, block_steps,
    disk_error_steps, exec_tuning_for, executor_steps, holds_what_it_acknowledged, revive_steps,
    settle_after_storm,
};
use super::*;
use crate::messaging::MessagingTuning;
use std::collections::{BTreeMap, BTreeSet};

/// The limits a seed's storm runs under for Messaging.
#[must_use]
pub fn messaging_tuning_for(seed: u64) -> MessagingTuning {
    let mut rng = Schedule::stream(seed, "net-limits");
    let pick = |rng: &mut Schedule, options: &[u64]| options[rng.choose(options.len())];
    let limit = |v: u64| usize::try_from(v).unwrap_or(usize::MAX);
    MessagingTuning {
        // The smallest catches a test actor's bigger programs, which reach 117 bytes, and no others.
        max_message_bytes: limit(pick(&mut rng, &[60, 4_194_304, 4_194_304])),
        peer_waiting_limit: limit(pick(&mut rng, &[1, 4, 10_000, 10_000])),
        arrival_limit: limit(pick(&mut rng, &[1, 4, 10_000, 10_000])),
        handler_budget_ms: pick(&mut rng, &[300, 2_000, 20_000]),
        // Short ones show what a slow bucket or a slow peer does, and they end most lookups early.
        open_ms: pick(&mut rng, &[200, 5_000, 5_000, 5_000]),
        read_ms: pick(&mut rng, &[200, 2_000, 2_000, 2_000]),
        lease_copy_ms: pick(&mut rng, &[0, 1_000]),
        ..MessagingTuning::default()
    }
}

/// Actors for a crowded storm, more of them than the nodes have room for.
const CROWD_ACTORS: [&str; 6] = [
    "crowd/1", "crowd/2", "crowd/3", "crowd/4", "crowd/5", "crowd/6",
];

/// What a storm's client remembers of its sends, so it can send again as a client would.
struct MessagingClient {
    exec: ExecClient,
    crowded: bool,
    programs: BTreeMap<u64, (u64, String, Vec<Op>)>,
    retried: BTreeSet<u64>,
}
impl MessagingClient {
    /// One new message from any node that can take one, as a caller, a handler's message or a
    /// client using the helper.
    fn send(&mut self, c: &Cluster, rng: &mut Schedule) -> Vec<Step> {
        if self.exec.next_id > EXEC_MAX_CALLS {
            return vec![];
        }
        // Mostly from nodes that are working, and now and then from one on its way down.
        let any_will_do = rng.choose(16) == 0;
        let nodes: Vec<u64> = NODES
            .into_iter()
            .filter(|n| c.booted(*n) && !c.paused(*n) && (any_will_do || admitting(c, *n)))
            .collect();
        if nodes.is_empty() {
            return vec![];
        }
        let mut actors: Vec<&str> = EXEC_ACTORS.to_vec();
        if self.exec.poison {
            actors.extend(POISON_ACTORS.iter().map(|(name, _)| *name));
        }
        if self.crowded {
            actors.extend(CROWD_ACTORS);
        }
        let node = nodes[rng.choose(nodes.len())];
        let actor = actors[rng.choose(actors.len())].to_owned();
        let id = self.exec.take_id();
        let (program, limit_ms) = self.exec.program(&actor, rng);
        let (has_caller, retry_ms) = match rng.choose(10) {
            0..=4 => (true, None),
            5..=7 => (true, Some([300, 2_000, 20_000][rng.choose(3)])),
            _ => (false, None),
        };
        let wait_ms = (has_caller && rng.choose(4) == 0).then(|| 100 + rng.choose(3_000) as u64);
        self.programs
            .insert(id, (node, actor.clone(), program.clone()));
        vec![Step::Send {
            node,
            actor,
            id,
            program,
            limit_ms,
            wait_ms,
            has_caller,
            retry_ms,
            live: false,
        }]
    }
    /// Clients told that a message never ran send it again at once, which is the burst a client
    /// with no delay makes. A message of its own would reuse an ID, so that part does not repeat.
    fn retries(&mut self, c: &mut Cluster, burst: usize) -> Vec<Step> {
        if self.exec.next_id > EXEC_MAX_CALLS {
            return vec![];
        }
        let told: Vec<u64> = c
            .sends
            .sent
            .iter()
            .filter(|(id, s)| {
                s.has_caller
                    && !self.retried.contains(id)
                    && matches!(
                        s.result,
                        Some(Err(temperd_messaging::SendError::NeverRan(_)))
                    )
            })
            .map(|(id, _)| *id)
            .take(burst)
            .collect();
        let mut steps = vec![];
        for old in told {
            self.retried.insert(old);
            let Some((node, actor, program)) = self.programs.get(&old).cloned() else {
                continue;
            };
            if !admitting(c, node) {
                continue;
            }
            let id = self.exec.take_id();
            let program: Vec<Op> = program
                .into_iter()
                .filter(|op| !matches!(op, Op::Send { .. } | Op::Hang))
                .collect();
            self.programs
                .insert(id, (node, actor.clone(), program.clone()));
            c.sends.measures.client_retries += 1;
            steps.push(Step::Send {
                node,
                actor,
                id,
                program,
                limit_ms: None,
                wait_ms: None,
                has_caller: true,
                retry_ms: None,
                live: false,
            });
        }
        steps
    }
}

/// Every fault on, with messages crossing a simulated network between the seed's nodes.
pub fn messaging_storm(c: &mut Cluster, seed: u64, steps: usize) -> Result<(), String> {
    messaging_storm_part(c, seed, steps)?;
    messaging_recover(c, seed)
}
/// The fault phase alone.
pub fn messaging_storm_part(c: &mut Cluster, seed: u64, steps: usize) -> Result<(), String> {
    let swarm = Swarm::messaging(seed);
    let mut class = Schedule::stream(seed, "class");
    let mut rng = Schedule::stream(seed, "pick");
    let mut work = Schedule::stream(seed, "work");
    let mut fault = Schedule::stream(seed, "fault");
    c.step(Step::Configure(Tuning {
        timing: swarm.timing,
        disk_seed: Some(stream_seed(seed, "disk")),
        draw_seed: Some(stream_seed(seed, "draws")),
        peers_look_dead: seed.is_multiple_of(3),
        ..tuning_for(seed)
    }))?;
    // Room for one actor on each node, kept loaded, with a lease that still shows the room it had
    // when it was last written. A sender can be turned away by every node it tries.
    let crowded = seed % 8 == 3;
    let engine = if crowded {
        ExecTuning {
            loaded_limit: 1,
            idle_ms: 300_000,
            ..exec_tuning_for(seed)
        }
    } else {
        exec_tuning_for(seed)
    };
    c.step(Step::UseEngine(engine))?;
    c.step(Step::UseRouter(Some(messaging_tuning_for(seed))))?;
    for &node in &swarm.nodes {
        c.step(Step::Boot(node))?;
    }
    c.drain(&mut rng)?;
    let mut client = MessagingClient {
        exec: ExecClient {
            next_id: 1,
            poison: seed.is_multiple_of(4),
        },
        crowded,
        programs: BTreeMap::new(),
        retried: BTreeSet::new(),
    };
    for _ in 0..steps {
        let options = match swarm.kind(&mut class) {
            MessagingKind::Executor => executor_steps(c),
            MessagingKind::Io => c.io_steps(),
            MessagingKind::Net => c.net_steps(),
            MessagingKind::NetFault => c.net_fault_steps(),
            MessagingKind::Loss => c.loss_steps(),
            MessagingKind::Damage => damage_steps(c),
            MessagingKind::Hiding => hiding_steps(c, &mut work),
            MessagingKind::Send => client.send(c, &mut work),
            // A burst, all at once.
            MessagingKind::RetryBurst => {
                for step in client.retries(c, 8) {
                    c.step(step)?;
                }
                vec![]
            }
            MessagingKind::Timer => timer_steps(c),
            MessagingKind::Advance => vec![Step::Advance(50 + fault.choose(300) as u64)],
            MessagingKind::LeaseJump => vec![Step::Advance(swarm.timing.lease_ms + 1)],
            MessagingKind::Node => node_steps(c, &swarm, &mut fault),
            MessagingKind::Revive => revive_steps(c, &swarm),
            MessagingKind::Skew => skew_steps(c, &swarm, &mut fault),
            MessagingKind::Block => block_steps(c),
            MessagingKind::DiskError => disk_error_steps(c),
            MessagingKind::Shutdown => NODES
                .into_iter()
                .filter(|n| c.booted(*n) && !c.paused(*n))
                .map(Step::Shutdown)
                .collect(),
        };
        if options.is_empty() {
            continue;
        }
        c.step(options[rng.choose(options.len())].clone())?;
    }
    Ok(())
}
/// The faults stop, every send must end, and a fresh node must hold what was acknowledged.
pub fn messaging_recover(c: &mut Cluster, seed: u64) -> Result<(), String> {
    let mut rng = Schedule::stream(seed, "recover");
    settle_after_storm(c, &mut rng)?;
    c.coverage.insert("every send ended after recovery");
    holds_what_it_acknowledged(c, &mut rng)
}
