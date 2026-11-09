//! covers = ["S-LOG-11"]
//! route = "dst"
//!
//! A platform log's second delivery is the same request again: the same key, the same caller and the same move. The
//! same key asking another move is another request, so it does what it asks or is refused for itself, and hears
//! nothing of what the first move said: not its position, not what it made. So a rename under a create's key does not
//! read as the create having happened, and an app's id is never handed to whoever asks under its key.
use super::script::{Caller, NODES, Watch, bind_input, claim_input, input, person, text, the_platform};
use crate::Ending;
use std::collections::BTreeMap;
use temper_kernel::platform::{
    CLUSTER_LOG, IssuerAudience, PlatformAction, PlatformMachine, PlatformReply, PlatformRequest, Value, app_in,
    app_value, field, tenant_in,
};
use temper_sim::{Event, Failure, Options, Scenario, Sim, World};

/// Past the longest lease a seed can draw.
const LEASE_PASSED_MS: u64 = 25_000;

#[derive(Debug, Default)]
struct Heard {
    told: BTreeMap<Vec<u8>, Vec<u8>>,
    watch: Watch,
}
impl Scenario for Heard {
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        if let Event::Answered { body, reply, .. } = event {
            self.told.insert(body.clone(), reply.clone());
        }
        self.watch.heard(event)
    }
}

struct Run {
    sim: Sim<PlatformMachine>,
    heard: Heard,
    seed: u64,
    next_key: u64,
}

impl Run {
    fn fail<T>(&self, message: impl Into<String>) -> Result<T, Failure> {
        Err(Failure {
            seed: self.seed,
            transition: self.sim.world().transition(),
            message: message.into(),
            trace: self.sim.trace_hash(),
        })
    }

    fn deliver(&mut self, log: &str, request: &PlatformRequest) -> Result<PlatformReply, Failure> {
        let Ok(body) = request.to_bytes() else {
            return self.fail("a request has no form");
        };
        self.heard.told.remove(&body);
        self.sim.send(1, log, &body, &mut self.heard)?;
        self.sim.drive(&mut self.heard, |_| true, |_| false)?;
        if !self.heard.told.contains_key(&body) {
            self.sim.pass(LEASE_PASSED_MS, &NODES, &mut self.heard)?;
        }
        let Some(reply) = self.heard.told.remove(&body) else {
            return self.fail(format!("{} on {log} was never answered", request.action.word()));
        };
        match PlatformReply::from_bytes(&reply) {
            Ok(reply) => Ok(reply),
            Err(why) => self.fail(format!("an answer does not read: {why:?}")),
        }
    }

    fn request(&mut self, who: &Caller, action: PlatformAction, keys: Vec<(String, Value)>) -> PlatformRequest {
        self.next_key += 1;
        PlatformRequest {
            key: self.next_key,
            action,
            input: keys,
            principal: who.principal.clone(),
            verified_under: who.verified_under.clone(),
        }
    }

    fn committed(
        &mut self,
        log: &str,
        request: &PlatformRequest,
    ) -> Result<(u64, BTreeMap<temper_kernel::platform::Name, Value>), Failure> {
        match self.deliver(log, request)? {
            PlatformReply::Applied { position, made, .. } => Ok((position, made)),
            other => self.fail(format!(
                "{} on {log} should have committed: {other:?}",
                request.action.word()
            )),
        }
    }
}

fn script(run: &mut Run) -> Result<(), Failure> {
    let platform = the_platform();
    let create = run.request(&platform, PlatformAction::CreateTenant, vec![]);
    let (_, made) = run.committed(CLUSTER_LOG, &create)?;
    let of = |word: &str| temper_kernel::platform::Name::parse(word).expect("a word here is a name");
    let tenant = made.get(&of(field::TENANT)).and_then(tenant_in);
    let (Some(tenant), Some(Value::Text(log))) = (tenant, made.get(&of(field::LOG)).cloned()) else {
        return run.fail(format!("a tenant's create made {made:?}"));
    };
    let pair = IssuerAudience {
        issuer: "https://acme.example/people".to_owned(),
        audience: "records".to_owned(),
    };
    let claim = run.request(&platform, PlatformAction::ClaimPair, claim_input(&pair, tenant));
    let (claimed_at, _) = run.committed(CLUSTER_LOG, &claim)?;
    let bind = run.request(
        &platform,
        PlatformAction::BindIssuer,
        bind_input(&pair, 1, true, false, claimed_at),
    );
    run.committed(&log, &bind)?;

    let ann = person("ann", &pair);
    let create_app = run.request(
        &ann,
        PlatformAction::CreateApp,
        input([(field::READABLE_NAME, text("first"))]),
    );
    let (app_at, made) = run.committed(&log, &create_app)?;
    let Some(app) = made.get(&of(field::APP)).and_then(app_in) else {
        return run.fail(format!("an app's create made {made:?}"));
    };
    // The same key, by the same caller, asking another move of the same app.
    let rename = PlatformRequest {
        action: PlatformAction::RenameApp,
        input: input([(field::APP, app_value(app)), (field::READABLE_NAME, text("second"))]),
        ..create_app.clone()
    };
    let told = run.deliver(&log, &rename)?;
    if matches!(&told, PlatformReply::Applied { position, .. } if *position == app_at) {
        return run.fail(format!(
            "a rename under a create's key was told the create's receipt: {told:?}"
        ));
    }
    // And a move with nothing to find, under the same key, is refused for itself.
    let delete_nothing = PlatformRequest {
        action: PlatformAction::DeleteApp,
        input: input([(field::APP, app_value(temper_kernel::platform::AppId::new(7)))]),
        ..create_app.clone()
    };
    let told = run.deliver(&log, &delete_nothing)?;
    if !matches!(&told, PlatformReply::Refused { .. }) {
        return run.fail(format!("a delete of no app under a create's key answered {told:?}"));
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let options = Options {
        faults: vec![],
        ..Options::default()
    };
    let mut heard = Heard::default();
    let sim = match Sim::<PlatformMachine>::start(seed, options, &mut heard) {
        Ok(sim) => sim,
        Err(failure) => return Ending::failed(failure.trace, failure.message),
    };
    let mut run = Run {
        sim,
        heard,
        seed,
        next_key: 0,
    };
    match script(&mut run) {
        Ok(()) => Ending::passed(run.sim.trace_hash()),
        Err(failure) => Ending::failed(
            failure.trace,
            format!("transition {}: {}", failure.transition, failure.message),
        ),
    }
}
