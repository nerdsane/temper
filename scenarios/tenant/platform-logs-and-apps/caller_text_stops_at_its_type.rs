//! covers = ["S-LOG-11", "S-TENANT-09"]
//! route = "dst"
//!
//! What a caller supplies to a platform log goes through its type before a commit holds it (S-DOOR-09, C-03): an
//! issuer is an https URL with a host and no credentials, query or fragment, and an audience, a readable name, a
//! node's certificate, a sealed subject and a key's parts each have their own. Text past its type is refused with no
//! row and nothing of it in any log, on any route of the script and under the seed's faults, among facts that do
//! commit. Those read back as they were sent, whichever way a later move changes them, and whichever holder reads.
use super::load::LOOK_STEPS;
use super::script::{
    Caller, Script, Stop, TenantMade, get, input, keys, name, number, person, text, the_platform, user,
};
use crate::Ending;
use crate::workload::{ending, folded, run_seed};
use std::collections::{BTreeMap, BTreeSet};
use temper_ir::sorted::SortedMap;
use temper_kernel::commit::CommitRecord;
use temper_kernel::log::LOG_PREFIX;
use temper_kernel::platform::{
    CLUSTER_LOG, Name, PlatformAction, PlatformMachine, PlatformRefusal, PlatformReply, PlatformRequest, Value,
    app_value, field, tenant_value,
};
use temper_sim::{Event, NodeView, Options, Request, Scenario, Schedule, World};

/// What each bad text holds, as a key someone pasted would, so what reached a log can be found.
const MARK: &str = "sk-live-mark";
const NO_ISSUERS: [&str; 8] = [
    MARK,
    "http://acme.example/sk-live-mark",
    "https://user:sk-live-mark@acme.example/site",
    "https://acme.example/site?token=sk-live-mark",
    "https://acme.example/site#sk-live-mark",
    "https:///sk-live-mark",
    "https://acme.example/sk-live-mark\n",
    "https://acme example/sk-live-mark",
];
/// No audience, readable name or certificate holds a control character.
const NOT_TEXT_OF_ONE_LINE: &str = "sk-live-mark\n";
/// A good issuer, audience and certificate, for the one bad part of an ask.
const GOOD_ISSUER: &str = "https://acme.example/kept";
const GOOD_AUDIENCE: &str = "records";
const GOOD_CERTIFICATE: &str = "cert-of-a-node";
/// A sealed subject's text, in the lower-case hex the door seals it to.
const SEALED: &str = "00ff10ab";

/// More than an id's rule lets any of these texts be.
fn too_long() -> String {
    format!("{MARK}{}", "x".repeat(1_100))
}

/// A key set of one key with something beside its parts, or a key id that is no text of one line.
fn keys_with(extra: Option<(&str, &str)>, kid: Option<&str>) -> Value {
    let Value::List(set) = keys(1) else {
        panic!("keys are a list");
    };
    let Some(Value::Record(key)) = set.first() else {
        panic!("a key is a record");
    };
    let mut parts: Vec<_> = key.clone().into_entries().into_iter().collect();
    if let Some((word, value)) = extra {
        parts.push((name(word), text(value)));
    }
    if let Some(kid) = kid {
        parts.retain(|(word, _)| word.as_str() != "kid");
        parts.push((name("kid"), text(kid)));
    }
    Value::List(vec![Value::Record(SortedMap::from(
        parts.into_iter().collect::<BTreeMap<_, _>>(),
    ))])
}

/// An ask that must be refused for what its input holds, with nothing of it in the reason or in any commit.
fn past_its_type(
    script: &mut Script,
    log: &str,
    who: &Caller,
    action: PlatformAction,
    asked: Vec<(String, Value)>,
) -> Result<(), Stop> {
    let reason = script.refused(log, who, action, asked.clone())?;
    let PlatformRefusal::BadInput { why } = &reason else {
        return Err(format!("{} of {asked:?} was refused as {reason:?}", action.word()).into());
    };
    if why.contains(MARK) {
        return Err(format!("a refusal holds what it refused: {why}").into());
    }
    for commit in script.commits(log)? {
        if format!("{commit:?}").contains(MARK) {
            return Err(format!("{log} holds a caller's text: {commit:?}").into());
        }
    }
    Ok(())
}

fn claim_of(issuer: &str, audience: &str, tenant: &Value) -> Vec<(String, Value)> {
    input([
        (field::ISSUER, text(issuer)),
        (field::AUDIENCE, text(audience)),
        (field::TENANT, tenant.clone()),
    ])
}

fn bind_of(issuer: &str, audience: &str, set: Value) -> Vec<(String, Value)> {
    input([
        (field::ISSUER, text(issuer)),
        (field::AUDIENCE, text(audience)),
        (field::KEYS, set),
        (field::CLAIM_POSITION, number(0)),
    ])
}

fn refused_on_the_cluster_log(script: &mut Script, tenant: &Value) -> Result<(), Stop> {
    let platform = the_platform();
    for bad in NO_ISSUERS {
        past_its_type(
            script,
            CLUSTER_LOG,
            &platform,
            PlatformAction::RecordPlatformIssuer,
            input([(field::ISSUER, text(bad)), (field::KEYS, keys(1))]),
        )?;
        past_its_type(
            script,
            CLUSTER_LOG,
            &platform,
            PlatformAction::ClaimPair,
            claim_of(bad, GOOD_AUDIENCE, tenant),
        )?;
    }
    past_its_type(
        script,
        CLUSTER_LOG,
        &platform,
        PlatformAction::RecordPlatformIssuer,
        input([
            (field::ISSUER, text(GOOD_ISSUER)),
            (field::KEYS, keys_with(Some(("note", MARK)), None)),
        ]),
    )?;
    for bad in [NOT_TEXT_OF_ONE_LINE.to_owned(), too_long()] {
        past_its_type(
            script,
            CLUSTER_LOG,
            &platform,
            PlatformAction::ClaimPair,
            claim_of(GOOD_ISSUER, &bad, tenant),
        )?;
        past_its_type(
            script,
            CLUSTER_LOG,
            &platform,
            PlatformAction::JoinNode,
            input([(field::NODE, text("node-9")), (field::CERTIFICATE, text(&bad))]),
        )?;
    }
    Ok(())
}

fn refused_on_a_tenants_log(script: &mut Script, log: &str, ann: &Caller, app: &Value) -> Result<(), Stop> {
    let platform = the_platform();
    for bad in NO_ISSUERS {
        past_its_type(
            script,
            log,
            &platform,
            PlatformAction::BindIssuer,
            bind_of(bad, GOOD_AUDIENCE, keys(1)),
        )?;
        past_its_type(
            script,
            log,
            &platform,
            PlatformAction::RecordIdentity,
            input([(field::USER, user("carol")), (field::ISSUER, text(bad))]),
        )?;
    }
    for set in [
        keys_with(Some(("note", MARK)), None),
        keys_with(None, Some(NOT_TEXT_OF_ONE_LINE)),
    ] {
        past_its_type(
            script,
            log,
            &platform,
            PlatformAction::BindIssuer,
            bind_of(GOOD_ISSUER, GOOD_AUDIENCE, set),
        )?;
    }
    past_its_type(
        script,
        log,
        &platform,
        PlatformAction::RecordIdentity,
        input([
            (field::USER, user("carol")),
            (field::ISSUER, text(GOOD_ISSUER)),
            (field::SEALED_SUBJECT, text(MARK)),
        ]),
    )?;
    for bad in [NOT_TEXT_OF_ONE_LINE.to_owned(), too_long()] {
        past_its_type(
            script,
            log,
            &platform,
            PlatformAction::BindIssuer,
            bind_of(GOOD_ISSUER, &bad, keys(1)),
        )?;
        past_its_type(
            script,
            log,
            ann,
            PlatformAction::CreateApp,
            input([(field::READABLE_NAME, text(&bad))]),
        )?;
        past_its_type(
            script,
            log,
            ann,
            PlatformAction::RenameApp,
            input([(field::APP, app.clone()), (field::READABLE_NAME, text(&bad))]),
        )?;
    }
    Ok(())
}

/// What a fact holds must be what it was sent, field by field, whichever holder reads it.
fn reads_as(fact: &BTreeMap<Name, Value>, wanted: &[(&str, Value)]) -> Result<(), Stop> {
    for (word, value) in wanted {
        if get(fact, word)? != value {
            return Err(format!("{word} was sent as {value:?}, and it reads {fact:?}").into());
        }
    }
    Ok(())
}

/// The input a move takes, from what it must read back as.
fn as_input(fields: &[(&str, Value)]) -> Vec<(String, Value)> {
    fields
        .iter()
        .map(|(word, value)| ((*word).to_owned(), value.clone()))
        .collect()
}

fn facts_read_back(script: &mut Script, tenant: &TenantMade, ann: &Caller) -> Result<(), Stop> {
    let platform = the_platform();
    let log = tenant.log.as_str();
    // A binding, with an app's id as a caller may write it, which it holds in the one form an app's id has.
    let (own, _) = script.app(tenant, ann, "café 日本語")?;
    let app = app_value(own);
    let shouted = text(&own.as_value_text().to_uppercase());
    let claimed = script.applied(
        CLUSTER_LOG,
        &platform,
        PlatformAction::ClaimPair,
        claim_of(GOOD_ISSUER, GOOD_AUDIENCE, &tenant_value(tenant.id)),
    )?;
    let kinds = Value::List(vec![text("reviewer")]);
    let mut bind = bind_of(GOOD_ISSUER, GOOD_AUDIENCE, keys(1));
    bind.pop();
    bind.extend(input([
        (field::CLAIM_POSITION, number(claimed.position)),
        (field::MANAGES_APPS, Value::Bool(true)),
        (field::AGENT_KINDS, kinds.clone()),
        (field::APP, shouted.clone()),
    ]));
    script.applied(log, &platform, PlatformAction::BindIssuer, bind)?;
    let pair = input([
        (field::ISSUER, text(GOOD_ISSUER)),
        (field::AUDIENCE, text(GOOD_AUDIENCE)),
    ]);
    let bound = [
        (field::ISSUER, text(GOOD_ISSUER)),
        (field::AUDIENCE, text(GOOD_AUDIENCE)),
        (field::SIGNS_PEOPLE_IN, Value::Bool(false)),
        (field::MANAGES_APPS, Value::Bool(true)),
        (field::AGENT_KINDS, kinds),
        (field::APP, app.clone()),
    ];
    let fact = script.found(log, &platform, PlatformAction::ReadBinding, pair.clone())?;
    reads_as(&fact, &bound)?;
    reads_as(&fact, &[(field::KEYS, keys(1))])?;

    // A rotation changes the keys and nothing else.
    let mut rotate = pair.clone();
    rotate.extend(input([(field::KEYS, keys(2))]));
    script.applied(log, &platform, PlatformAction::RotateKeys, rotate)?;
    let fact = script.found(log, &platform, PlatformAction::ReadBinding, pair.clone())?;
    reads_as(&fact, &bound)?;
    reads_as(&fact, &[(field::KEYS, keys(2))])?;

    // An app's name is any text of one line, and an edge of who imports it is the one form of an id too.
    let read_app = input([(field::APP, app.clone())]);
    let fact = script.found(log, &platform, PlatformAction::ReadApp, read_app.clone())?;
    reads_as(&fact, &[(field::READABLE_NAME, text("café 日本語"))])?;
    script.applied(
        log,
        ann,
        PlatformAction::RenameApp,
        input([
            (field::APP, app.clone()),
            (field::READABLE_NAME, text("../a'b / $name")),
        ]),
    )?;
    script.applied(
        log,
        &platform,
        PlatformAction::RecordImport,
        input([(field::APP, app.clone()), (field::IMPORTER, shouted)]),
    )?;
    let named = [
        (field::READABLE_NAME, text("../a'b / $name")),
        (field::IMPORTED_BY, Value::List(vec![app.clone()])),
    ];
    let fact = script.found(log, &platform, PlatformAction::ReadApp, read_app.clone())?;
    reads_as(&fact, &named)?;

    // A person's record, which a revocation adds to and takes nothing from.
    let who = input([(field::USER, user("dora"))]);
    let held = [
        (field::USER, user("dora")),
        (field::ISSUER, text(GOOD_ISSUER)),
        (field::SEALED_SUBJECT, text(SEALED)),
        (field::FIRST_ID, user("dora-first")),
        (field::GENERATION, number(2)),
    ];
    script.applied(log, &platform, PlatformAction::RecordIdentity, as_input(&held))?;
    let fact = script.found(log, &platform, PlatformAction::ReadIdentity, who.clone())?;
    reads_as(&fact, &held)?;
    script.applied(log, &platform, PlatformAction::RevokeIdentity, who.clone())?;
    let fact = script.found(log, &platform, PlatformAction::ReadIdentity, who.clone())?;
    reads_as(&fact, &held)?;
    reads_as(&fact, &[(field::REVOKED, Value::Bool(true))])?;

    // A node's record, in the cluster's log.
    let joined = [
        (field::NODE, text("node-9")),
        (field::CERTIFICATE, text(GOOD_CERTIFICATE)),
    ];
    script.applied(CLUSTER_LOG, &platform, PlatformAction::JoinNode, as_input(&joined))?;

    // All of it as it was, from whichever holder comes back.
    script.every_node_dies()?;
    let node = input([(field::NODE, text("node-9"))]);
    let fact = script.found(CLUSTER_LOG, &platform, PlatformAction::ReadNode, node)?;
    reads_as(&fact, &joined)?;
    let fact = script.found(log, &platform, PlatformAction::ReadBinding, pair)?;
    reads_as(&fact, &bound)?;
    reads_as(&fact, &[(field::KEYS, keys(2))])?;
    let fact = script.found(log, &platform, PlatformAction::ReadApp, read_app)?;
    reads_as(&fact, &named)?;
    let fact = script.found(log, &platform, PlatformAction::ReadIdentity, who)?;
    reads_as(&fact, &held)
}

fn scripted(script: &mut Script) -> Result<(), Stop> {
    let tenant = script.tenant("acme")?;
    let ann = person("ann", &tenant.people);
    let (app, _) = script.app(&tenant, &ann, "own")?;
    refused_on_the_cluster_log(script, &tenant_value(tenant.id))?;
    refused_on_a_tenants_log(script, &tenant.log, &ann, &app_value(app))?;
    facts_read_back(script, &tenant, &ann)
}

/// How many requests one seed sends under its faults, and how many seeds a run may take to show what it looks for.
const ASKS: u64 = 60;
const MOST_SEEDS: u64 = 16;

/// What was asked, which says what its answer must be.
#[derive(Clone, Debug)]
enum Sent {
    /// What holds text past its type, which no answer may commit.
    PastItsType,
    MakeTenant,
    Join {
        node: String,
        certificate: String,
    },
    Read {
        certificate: String,
    },
}

/// A seed's asks under its faults: facts that commit and read back, among asks no answer may commit, and on every
/// node, as each run ends, no log holding anything of them.
#[derive(Debug, Default)]
struct Load {
    asks: u64,
    tenant_log: Option<String>,
    sent: BTreeMap<u64, Sent>,
    joined: Vec<(String, String)>,
    unread: BTreeSet<String>,
    refused: u64,
    read_back: u64,
}

impl Load {
    fn asked(&mut self, log: &str, action: PlatformAction, asked: Vec<(String, Value)>, sent: Sent) -> Option<Request> {
        self.sent.insert(self.asks, sent);
        let the_platform = the_platform();
        let request = PlatformRequest {
            key: self.asks,
            action,
            input: asked,
            principal: the_platform.principal,
            verified_under: None,
        };
        Some(Request {
            actor: log.to_owned(),
            body: request.to_bytes().ok()?,
        })
    }
}

impl Scenario for Load {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        if self.asks >= ASKS {
            return None;
        }
        self.asks += 1;
        let bad = NO_ISSUERS[rng.choose(NO_ISSUERS.len())];
        match (rng.choose(4), self.tenant_log.clone()) {
            (0, Some(log)) => self.asked(
                &log,
                PlatformAction::RecordIdentity,
                input([(field::USER, user("carol")), (field::ISSUER, text(bad))]),
                Sent::PastItsType,
            ),
            (0, None) => self.asked(CLUSTER_LOG, PlatformAction::CreateTenant, vec![], Sent::MakeTenant),
            (1, _) => self.asked(
                CLUSTER_LOG,
                PlatformAction::RecordPlatformIssuer,
                input([(field::ISSUER, text(bad)), (field::KEYS, keys(1))]),
                Sent::PastItsType,
            ),
            (2, _) if !self.joined.is_empty() => {
                let (node, certificate) = self.joined[rng.choose(self.joined.len())].clone();
                self.asked(
                    CLUSTER_LOG,
                    PlatformAction::ReadNode,
                    input([(field::NODE, text(&node))]),
                    Sent::Read { certificate },
                )
            }
            _ => {
                let (node, certificate) = (format!("node-{}", self.asks), format!("cert-of-{}", self.asks));
                self.asked(
                    CLUSTER_LOG,
                    PlatformAction::JoinNode,
                    input([(field::NODE, text(&node)), (field::CERTIFICATE, text(&certificate))]),
                    Sent::Join { node, certificate },
                )
            }
        }
    }

    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        let (body, reply) = match event {
            Event::Finished { actor, .. } | Event::Restored { actor, .. } => {
                self.unread.insert(actor.clone());
                return Ok(());
            }
            Event::Answered { body, reply, .. } => (body, reply),
            _ => return Ok(()),
        };
        let request = PlatformRequest::from_bytes(body).map_err(|why| format!("a request did not read: {why:?}"))?;
        let reply = PlatformReply::from_bytes(reply).map_err(|why| format!("a reply did not read: {why:?}"))?;
        match (self.sent.get(&request.key).cloned(), &reply) {
            (
                Some(Sent::PastItsType),
                PlatformReply::Refused {
                    reason: PlatformRefusal::BadInput { .. },
                    ..
                },
            ) => self.refused += 1,
            (Some(Sent::PastItsType), other) => return Err(format!("text past its type answered {other:?}")),
            (Some(Sent::MakeTenant), PlatformReply::Applied { made, .. }) => {
                if let Some(Value::Text(log)) = made.get(&name(field::LOG)) {
                    self.tenant_log = Some(log.to_string());
                }
            }
            (Some(Sent::Join { node, certificate }), PlatformReply::Applied { .. }) => {
                self.joined.push((node, certificate));
            }
            (Some(Sent::Read { certificate }), PlatformReply::Found { fact, .. }) => {
                if fact.get(&name(field::CERTIFICATE)) != Some(&text(&certificate)) {
                    return Err(format!("a node joined with {certificate}, and it reads {fact:?}"));
                }
                self.read_back += 1;
            }
            (Some(Sent::Read { certificate }), other) => {
                return Err(format!("a node that joined with {certificate} answered {other:?}"));
            }
            (Some(Sent::MakeTenant | Sent::Join { .. }), _) | (None, _) => {}
        }
        Ok(())
    }

    fn in_node(&mut self, node: &NodeView<'_>) -> Result<(), String> {
        for actor in self.unread.clone() {
            let Some(rows) = node.rows(&actor, LOG_PREFIX)? else {
                continue;
            };
            for (_, row) in rows {
                let commit = CommitRecord::from_row(&row).map_err(|why| format!("a row did not read: {why:?}"))?;
                if format!("{commit:?}").contains(MARK) {
                    return Err(format!("{actor} holds a caller's text: {commit:?}"));
                }
            }
            self.unread.remove(&actor);
        }
        Ok(())
    }
}

/// Seeds from this one under their faults, until they have shown a refusal and a read.
fn under_faults(seed: u64) -> Ending {
    let mut hashes = vec![];
    let (mut refused, mut read_back) = (0, 0);
    for one in seed..seed.saturating_add(MOST_SEEDS) {
        let options = Options {
            steps: LOOK_STEPS,
            ..Options::default()
        };
        let mut load = Load::default();
        let (mut sim, failure) = run_seed::<PlatformMachine>(one, options, &mut load);
        if failure.is_some() {
            return ending(&sim, failure, Ok(()));
        }
        if let Err(failure) = sim.quiet(&mut load) {
            return ending(&sim, Some(failure), Ok(()));
        }
        hashes.push(sim.trace_hash());
        refused += load.refused;
        read_back += load.read_back;
        if refused > 0 && read_back > 0 {
            return Ending::passed(folded(&hashes));
        }
    }
    Ending::failed(
        folded(&hashes),
        format!("over {MOST_SEEDS} seeds under faults there were {refused} refusals and {read_back} reads back"),
    )
}

pub fn run(seed: u64) -> Ending {
    let mut held = match Script::start(seed) {
        Ok(held) => held,
        Err(Stop::Sim(failure)) => return Ending::failed(failure.trace, failure.message),
        Err(Stop::Said(said)) => return Ending::failed(String::new(), said),
    };
    let first = match scripted(&mut held) {
        Ok(()) => held.sim.trace_hash(),
        Err(Stop::Said(said)) => return Ending::failed(held.sim.trace_hash(), said),
        Err(Stop::Sim(failure)) => return Ending::failed(failure.trace, failure.message),
    };
    // One simulator runs at a time.
    drop(held);
    let looked = under_faults(seed);
    Ending {
        trace: folded(&[first, looked.trace]),
        failed: looked.failed,
    }
}
