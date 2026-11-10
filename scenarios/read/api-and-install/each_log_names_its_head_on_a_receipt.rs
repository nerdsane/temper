//! covers = ["S-LOG-07"]
//! route = "dst"
//!
//! A platform log's commits and a control actor's are chained as any actor's, and what a caller hears of one names the head
//! of that log at the position it says, so an owner's tool keeps them as it keeps a move's: a new tenant on the cluster's
//! log, a binding and a new app on the tenant's, a deploy, a proposal's read and a change of a grant on the app's control
//! actor. A repeat names the head of its first, and a refusal names none. Every head anyone heard holds against the log's
//! own rows, walked by the function an owner's tool runs, also of what was answered under the seed's faults.
use super::world::{Holds, Stop, Work, World, at, goes, parcels_bundle, ran, refused, shown, text_at};
use crate::Ending;
use crate::read_first_path::{Claims, Issuer, Marks, bind_body};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use temper_api::ApiAnswer;
use temper_ir::json::Json;
use temper_kernel::chain::{Verdict, verify};
use temper_kernel::control::CONTROL_ACTOR;
use temper_kernel::platform::CLUSTER_LOG;

/// How many of each kind of move the part under faults asks for.
const UNDER_FAULTS: u64 = 10;

/// The position an answer says, read as a number.
fn position_in(answer: &ApiAnswer) -> Option<u64> {
    let json = super::world::json_of(answer)?;
    let Json::Number(position) = at(&json, "position")? else {
        return None;
    };
    position.to_decimal().parse().ok()
}

fn bytes_of(hex: &str) -> Option<Vec<u8>> {
    let digits: Vec<char> = hex.chars().collect();
    digits
        .chunks(2)
        .map(|pair| {
            let text: String = pair.iter().collect();
            u8::from_str_radix(&text, 16).ok()
        })
        .collect()
}

/// Each log's positions and the heads its answers named there, by the log's actor.
type HeadsOf = BTreeMap<String, Vec<(u64, Vec<u8>)>>;

/// What each log's answers named, as a tool keeps it.
#[derive(Clone, Default)]
struct Kept(Rc<RefCell<HeadsOf>>);

impl Kept {
    /// What this answer names of this actor's log. It names a position and a head, or it is no receipt.
    fn receipt(&self, actor: &str, answer: &ApiAnswer, what: &str) -> Result<(), String> {
        let head = text_at(answer, "chain_head").and_then(|hex| bytes_of(&hex));
        let (Some(position), Some(head)) = (position_in(answer), head.filter(|head| !head.is_empty())) else {
            return Err(format!(
                "{what} should name the head of its log at its position, and got {}",
                shown(answer)
            ));
        };
        let mut kept = self.0.borrow_mut();
        kept.entry(actor.to_owned()).or_default().push((position, head));
        Ok(())
    }

    /// What goes under faults: a receipt that names its head, or an outage that names nothing.
    fn keeps(&self, actor: String, what: &'static str) -> Holds {
        let kept = self.clone();
        Box::new(move |answer| {
            if text_at(answer, "code").as_deref() == Some("unavailable") {
                return Ok(());
            }
            kept.receipt(&actor, answer, what)
        })
    }

    fn count(&self) -> usize {
        self.0.borrow().values().map(Vec::len).sum()
    }

    /// A copy of each log holds every head anyone was told of it. Another may be a former holder's, and shorter. A holder
    /// that dies as the seed likes takes its copy with it until something asks that log again, so a log no node holds a
    /// copy of is asked again through its own route, and that answer is kept too.
    fn holds_on_the_logs(&self, world: &mut World, again: &Again) -> Result<(), Stop> {
        let actors: Vec<String> = self.0.borrow().keys().cloned().collect();
        for actor in actors {
            let mut copies = world.copies_of_log(&actor)?;
            for tries in 0..ASKED_AGAIN {
                if !copies.is_empty() {
                    break;
                }
                let request = again.request(world, &actor, tries)?;
                let answer = world.http(&request)?;
                if text_at(&answer, "code").is_none() {
                    self.receipt(&actor, &answer, "an answer of a log asked again")?;
                }
                copies = world.copies_of_log(&actor)?;
            }
            let heads = self.0.borrow().get(&actor).cloned().unwrap_or_default();
            let verdicts: Vec<Verdict> = copies.iter().map(|links| verify(links, &heads)).collect();
            if !verdicts.contains(&Verdict::Holds) {
                return Err(format!("no copy of {actor}'s log holds the heads its answers named: {verdicts:?}").into());
            }
        }
        Ok(())
    }
}

/// How many times a log no node holds a copy of is asked again before that counts against it.
const ASKED_AGAIN: u64 = 3;

/// What asks each log something through its own route: a new tenant asks the cluster's, a new app the tenant's, and a
/// grant the app's control actor.
struct Again {
    platform: String,
    person: String,
    log: String,
    control: String,
    grants: String,
}

impl Again {
    fn request(&self, world: &mut World, actor: &str, tries: u64) -> Result<temper_api::ApiRequest, Stop> {
        if actor == CLUSTER_LOG {
            return Ok(world.post("/tenants", Some(&self.platform), "{}"));
        }
        if actor == self.log {
            let body = format!(r#"{{"readable_name":"parcels again {tries}"}}"#);
            return Ok(world.post("/apps", Some(&self.person), &body));
        }
        if actor == self.control {
            let body = format!(r#"{{"holder":"someone-again-{tries}","approver":true}}"#);
            return Ok(world.post(&self.grants, Some(&self.person), &body));
        }
        Err(format!("nothing here asks {actor} again").into())
    }
}

fn script(world: &mut World, seed: u64) -> Result<(), Stop> {
    let kept = Kept::default();
    let (answer, platform) = world.a_tenant()?;
    goes(&answer, "a tenant")?;
    kept.receipt(CLUSTER_LOG, &answer, "a new tenant's answer")?;
    let tenant = text_at(&answer, "tenant").ok_or("a new tenant's answer names none")?;
    let log = text_at(&answer, "log").ok_or("a new tenant's answer names no log")?;

    let site = Issuer::drawn(seed, "https://c.example/site", 1);
    let body = bind_body(&site, "records", Marks::PEOPLE);
    let request = world.post(&format!("/tenants/{tenant}/issuers"), Some(&platform), &body);
    let answer = world.http(&request)?;
    goes(&answer, "a binding")?;
    kept.receipt(&log, &answer, "a binding's answer")?;

    let now = world.now_ms();
    let dee = site.signed(&Claims::of("records", "subject-dee", now));
    let stranger = site.signed(&Claims::of("records", "subject-eve", now));
    let request = world.post("/apps", Some(&dee), r#"{"readable_name":"parcels"}"#);
    let answer = world.http(&request)?;
    goes(&answer, "an app")?;
    kept.receipt(&log, &answer, "a new app's answer")?;
    let app = text_at(&answer, "app").ok_or("a new app's answer names none")?;
    let again = world.http(&request)?;
    goes(&again, "the same app again")?;
    if position_in(&again) != position_in(&answer) || text_at(&again, "chain_head") != text_at(&answer, "chain_head") {
        return Err(format!(
            "a repeat should name the head of its first: {} and then {}",
            shown(&answer),
            shown(&again)
        )
        .into());
    }

    let control = format!("t{tenant:0>32}-a{app:0>32}-{CONTROL_ACTOR}");
    let bundles = format!("/apps/{app}/bundles");
    let request = world.post(&bundles, Some(&dee), &parcels_bundle());
    let deployed = world.http(&request)?;
    goes(&deployed, "a deploy")?;
    kept.receipt(&control, &deployed, "a deploy's answer")?;

    // A proposal goes in, its end and then the deploy after it.
    let deploy_at = position_in(&deployed).ok_or("a deploy's answer names no position")?;
    let proposal = deploy_at
        .checked_sub(2)
        .ok_or("a deploy comes after its proposal's end")?;
    let answer = world.http(&world.get(&format!("{bundles}/{proposal}"), Some(&dee)))?;
    goes(&answer, "a read of a proposal")?;
    kept.receipt(&control, &answer, "a read of a proposal")?;

    let grants = format!("/apps/{app}/grants");
    let body = r#"{"holder":"someone","approver":true}"#;
    let request = world.post(&grants, Some(&dee), body);
    let answer = world.http(&request)?;
    goes(&answer, "a grant")?;
    kept.receipt(&control, &answer, "a grant's answer")?;

    let request = world.post(&grants, Some(&stranger), r#"{"holder":"another","approver":true}"#);
    let answer = world.http(&request)?;
    refused(&answer, "not_an_owner", "a stranger's grant")?;
    if text_at(&answer, "chain_head").is_some() {
        return Err(format!("a refusal commits nothing and names no head: {}", shown(&answer)).into());
    }
    let again = Again {
        platform,
        person: dee.clone(),
        log: log.clone(),
        control: control.clone(),
        grants: grants.clone(),
    };
    kept.holds_on_the_logs(world, &again)?;

    let before = kept.count();
    let mut work = Vec::new();
    for made in 0..UNDER_FAULTS {
        let body = format!(r#"{{"readable_name":"parcels {made}"}}"#);
        work.push(Work {
            request: world.post("/apps", Some(&dee), &body),
            holds: kept.keeps(log.clone(), "a new app's answer under faults"),
        });
        let body = format!(r#"{{"holder":"someone-{made}","approver":true}}"#);
        work.push(Work {
            request: world.post(&grants, Some(&dee), &body),
            holds: kept.keeps(control.clone(), "a grant's answer under faults"),
        });
    }
    world.under_faults(work)?;
    if kept.count() == before {
        return Err("nothing was answered under the seed's faults, so they said nothing of a head".into());
    }
    kept.holds_on_the_logs(world, &again)
}

pub fn run(seed: u64) -> Ending {
    ran(seed, |world| script(world, seed))
}
