//! What an app's owner does first, as the caller of a real node does: it asks the app's control actor, through a node's
//! door, to record it as the app's first owner, and then to give each grant (S-POLICY-09). A node decides under what
//! that log holds only once it has heard it (S-POLICY-04), so until then what it is asked fails, and its caller asks
//! again, with time passing between.
//!
//! One ask is the whole of what is asked while it is out. A door's listing takes the seed's steps, faults and all
//! (S-CLUSTER-02), and a request the scenario drew among them would land before the script had made what it reads, and
//! be judged as if it had: a read of a record not opened yet hears it absent, and one before its caller's grant was
//! given is refused.
//!
//! Nothing here decides anything: the control actor says whether a grant was given, and the node's own following of
//! that log says when it decides under it. A scenario that serves its app this way runs the machine a node ships, over
//! a bundle it holds, and never hands that machine a door or an authority of its own.
use temper_ir::kinds::principal::Principal;
use temper_kernel::MakesMachine;
use temper_kernel::control::{ControlReply, ControlRequest, GrantAsked};
use temper_sim::{Event, Failure, NodeView, Request, Scenario, Schedule, Sim, World};

/// What an app's control actor is called, under the app's prefix, as a scenario of the run's own app names it.
pub const CONTROL: &str = "control";
/// Past the longest wait a node takes before it asks its app's control actor again what its log holds of its grants.
pub const PAST_A_GRANTS_ASK_MS: u64 = 25_000;
/// How many times one ask goes before it counts as never answered.
const TRIES: usize = 8;

/// A scenario, hearing everything it hears, and also the answer to one ask, while it asks nothing of its own.
struct Hearing<'a, S> {
    scenario: &'a mut S,
    body: Vec<u8>,
    reply: Option<Vec<u8>>,
}

impl<S: Scenario> Scenario for Hearing<'_, S> {
    fn next_request(&mut self, _: &mut Schedule) -> Option<Request> {
        None
    }
    fn heard(&mut self, event: &Event, world: &World<'_>) -> Result<(), String> {
        if let Event::Answered { body, reply, .. } = event
            && *body == self.body
        {
            self.reply = Some(reply.clone());
        }
        self.scenario.heard(event, world)
    }
    fn in_node(&mut self, node: &NodeView<'_>) -> Result<(), String> {
        self.scenario.in_node(node)
    }
    fn across_nodes(&mut self, world: &World<'_>) -> Result<(), String> {
        self.scenario.across_nodes(world)
    }
    fn done(&self, world: &World<'_>) -> bool {
        self.scenario.done(world)
    }
    fn begin_install(&mut self, rng: &mut Schedule) -> Option<Request> {
        self.scenario.begin_install(rng)
    }
    fn installing(&self, world: &World<'_>) -> bool {
        self.scenario.installing(world)
    }
}

/// Asks this of this actor through the first node up's door, under whatever the seed draws while that door lists, and
/// asks it again with time passing until it is answered, while the cluster's supervisor brings back what is down and
/// replaces what has stopped. `None` if it never is.
pub fn until_answered<M: MakesMachine, S: Scenario>(
    sim: &mut Sim<M>,
    scenario: &mut S,
    actor: &str,
    body: &[u8],
) -> Result<Option<Vec<u8>>, Failure> {
    let mut hearing = Hearing {
        scenario,
        body: body.to_vec(),
        reply: None,
    };
    for _ in 0..TRIES {
        let up: Vec<u64> = sim.world().nodes().iter().map(NodeView::id).collect();
        let from = up.first().copied().unwrap_or(1);
        sim.call(from, actor, body, &mut hearing)?;
        sim.drive(&mut hearing, |_| true, |_| false)?;
        if hearing.reply.is_some() {
            return Ok(hearing.reply);
        }
        sim.pass(PAST_A_GRANTS_ASK_MS, &up, &mut hearing)?;
        if hearing.reply.is_some() {
            return Ok(hearing.reply);
        }
        // A caller who waits is waiting on a cluster whose supervisor goes on, and a node that stopped is replaced.
        sim.supervise_now(&mut hearing)?;
    }
    Ok(None)
}

/// As [`until_answered`], for a move or a read on a record that a node may not decide yet: one answered is the end of it,
/// and one never answered is where the script fails, since what it goes on to ask stands on this.
pub fn asked_until_answered<M: MakesMachine, S: Scenario>(
    sim: &mut Sim<M>,
    scenario: &mut S,
    actor: &str,
    body: &[u8],
) -> Result<(), Failure> {
    if until_answered(sim, scenario, actor, body)?.is_some() {
        return Ok(());
    }
    Err(Failure {
        seed: sim.seed(),
        transition: sim.world().transition(),
        message: format!(
            "{actor} was asked {TRIES} times through a door, with time passing between, and never answered"
        ),
        trace: sim.trace_hash(),
    })
}

/// The app's owner is recorded as its first owner and gives each of these grants, on the log of the control actor named
/// `control`. A refusal, or an ask never answered, is what this says went wrong.
pub fn owner_gives<M: MakesMachine, S: Scenario>(
    sim: &mut Sim<M>,
    scenario: &mut S,
    (control, owner): (&str, &Principal),
    grants: Vec<GrantAsked>,
) -> Result<Result<(), String>, Failure> {
    let formed = |asked: &ControlRequest| asked.to_bytes().map_err(|why| format!("no form: {why:?}"));
    let first = ControlRequest::first_owner(0, owner.id().clone()).map_err(|why| format!("{why:?}"));
    let mut asks = vec![("the first owner".to_owned(), first)];
    for (count, grant) in grants.into_iter().enumerate() {
        let what = format!("{:?} to {}", grant.gives, grant.holder.as_str());
        let give = ControlRequest::Give {
            grant,
            principal: owner.clone(),
            key: format!("give-{count}"),
        };
        asks.push((what, Ok(give)));
    }
    for (what, asked) in asks {
        let body = match asked.and_then(|asked| formed(&asked)) {
            Ok(body) => body,
            Err(why) => return Ok(Err(why)),
        };
        let Some(reply) = until_answered(sim, scenario, control, &body)? else {
            return Ok(Err(format!("{what} was never answered by {control}")));
        };
        match ControlReply::from_bytes(&reply) {
            Ok(ControlReply::Committed { .. }) => {}
            other => return Ok(Err(format!("{what}: {control} said {other:?}"))),
        }
    }
    Ok(Ok(()))
}
