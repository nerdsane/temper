//! `checks/49-missed-note-heard` (S-CLUSTER-07): what a node does with the note of a commit that missed something, by the
//! host's own reading of a commit's notes, which temper-serve calls with its log's `say`, and where its status says it.
//!
//! - Each note led by `told::MISSED_NOTE` adds to the actor's count and becomes its latest miss, in order.
//! - A new miss says one line of the node's log, naming the actor, the kind and the position: the actor's first, or one
//!   at another dedup entry than its latest. A repeat at the latest's dedup entry says none (focus a Forum post),
//!   within one commit's notes and across two.
//! - A move's note, and a miss's form with no note's byte before it, add nothing and say nothing.
//! - A node's report of the actor with what it heard is read by `reading_of` as the app's `missed_actors`, and temper-api
//!   writes it in the status's JSON, read here through the platform's own `GET /status`: its credential signed by an
//!   issuer the cluster's log names as the platform's, and the logs' answers given as the logs give them.
//!
//! The script builds this file as a program. Exit 1 is a broken promise, and exit 2 means this could not run.

use std::collections::BTreeMap;
use std::process::ExitCode;

use p256::ecdsa::signature::Signer;
use p256::ecdsa::{Signature, SigningKey};
use temper_api::{Api, ApiAnswer, ApiRequest, NodeAsk, Turn};
use temper_host::told::{MISSED_NOTE, MOVE_NOTE, hear_misses, noted};
use temper_ir::scope::{AppId, TenantId};
use temper_ir::values::{Name, Value};
use temper_kernel::platform::{
    CLUSTER_LOG, PlatformAction, PlatformReply, PlatformRequest, app_value, field, tenant_value,
};
use temper_kernel::seal::{KeyMaterial, Nonce};
use temper_kernel::start::{Holding, ReadAnswer, StartStatus};
use temper_kernel::status::{ActorReport, Durability, KernelCommit, Missed, MissesHeard, NodeReport, reading_of};

const TENANT: u128 = 1;
const APP: u128 = 2;
/// The actor's name under its app, and the app's prefix of its actors' names.
const UNDER: &str = "Item/one";
const ACTORS: &str = "t00000000000000000000000000000001-a00000000000000000000000000000002-";
/// The tenant's log, as the cluster's log lists it.
const TENANT_LOG: &str = "t00000000000000000000000000000001-platform";
const ISSUER: &str = "https://platform.example";
const KID: &str = "k1";
const NOW_MS: u64 = 1_000_000;

fn skipped(position: u64, head_at: u64) -> Missed {
    Missed::CheckpointSkipped { position, head_at }
}

fn base64url(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let bits = chunk.iter().fold(0_u32, |total, byte| (total << 8) | u32::from(*byte)) << (8 * (3 - chunk.len()));
        for at in 0..=chunk.len() {
            out.push(char::from(LETTERS[((bits >> (18 - 6 * at)) & 63) as usize]));
        }
    }
    out
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn text(word: &str) -> Value {
    Value::Text(word.into())
}

fn fields(fields: &[(&str, Value)]) -> Result<BTreeMap<Name, Value>, String> {
    let mut parts = BTreeMap::new();
    for (word, value) in fields {
        parts.insert(Name::parse(word).map_err(|why| format!("{why:?}"))?, value.clone());
    }
    Ok(parts)
}

fn record(parts: &[(&str, Value)]) -> Result<Value, String> {
    Ok(Value::Record(fields(parts)?.into()))
}

/// A log's answer that found this fact.
fn found(parts: &[(&str, Value)]) -> Result<Vec<u8>, String> {
    let fact = fields(parts)?;
    PlatformReply::Found { read: vec![], fact }
        .to_bytes()
        .map_err(|why| format!("{why:?}"))
}

/// What the cluster's log and the tenant's log answer the status's asks with: the platform's issuer and its key, the one
/// tenant, and its one app.
fn answer(asking_actor: &str, body: &[u8], signing: &SigningKey) -> Result<Vec<u8>, String> {
    let asked = PlatformRequest::from_bytes(body).map_err(|why| format!("an ask of {asking_actor}: {why:?}"))?;
    match (asking_actor, asked.action) {
        (CLUSTER_LOG, PlatformAction::ResolveIssuer) => {
            let point = signing.verifying_key().to_sec1_point(false);
            let (x, y) = point.as_bytes()[1..].split_at(32);
            let key = record(&[
                ("kid", text(KID)),
                ("crv", text("P-256")),
                ("x", text(&hex(x))),
                ("y", text(&hex(y))),
            ])?;
            found(&[(field::KEYS, Value::List(vec![key]))])
        }
        (CLUSTER_LOG, PlatformAction::ReadTenants) => {
            let tenant = record(&[
                (field::TENANT, tenant_value(TenantId::new(TENANT))),
                (field::LOG, text(TENANT_LOG)),
            ])?;
            found(&[(field::TENANTS, Value::List(vec![tenant]))])
        }
        (TENANT_LOG, PlatformAction::ReadApps) => {
            let app = record(&[
                (field::APP, app_value(AppId::new(APP))),
                (field::READABLE_NAME, text("items")),
                (field::ACTORS, text(ACTORS)),
            ])?;
            found(&[(field::APPS, Value::List(vec![app]))])
        }
        (actor, action) => Err(format!(
            "the status asked {actor} {action:?}, which this check gives no answer"
        )),
    }
}

/// The platform's `GET /status` on a node whose one report is this, as the api answers it.
fn status(node: &NodeReport) -> Result<ApiAnswer, String> {
    let signing = SigningKey::from_slice(&[7; 32]).map_err(|why| format!("{why:?}"))?;
    let header = format!(r#"{{"alg":"ES256","kid":"{KID}"}}"#);
    let claims = format!(
        r#"{{"iss":"{ISSUER}","aud":"platform","sub":"operator","exp":{}}}"#,
        NOW_MS / 1000 + 3600
    );
    let signed = format!("{}.{}", base64url(header.as_bytes()), base64url(claims.as_bytes()));
    let signature: Signature = signing.sign(signed.as_bytes());
    let request = ApiRequest {
        method: "GET".to_owned(),
        path: "/status".to_owned(),
        headers: vec![(
            "authorization".to_owned(),
            format!("Bearer {signed}.{}", base64url(&signature.to_bytes())),
        )],
        body: vec![],
    };
    let api = Api::new(KeyMaterial::from_bytes([0; 32]));
    let mut turn = api.begin(&request, NOW_MS, &Nonce([0; 12]));
    for _ in 0..16 {
        turn = match turn {
            Turn::Done(answered) => return Ok(answered),
            Turn::Ask(asking) if matches!(asking.of_the_node(), Some(NodeAsk::Reports)) => {
                api.reported(asking, std::slice::from_ref(node), NOW_MS)
            }
            Turn::Ask(asking) => {
                let reply = answer(&asking.actor, &asking.body, &signing)?;
                api.heard(asking, Some(reply.as_slice()), NOW_MS)
            }
            Turn::Admit(_) | Turn::Store(_) | Turn::Fetch(_) => {
                return Err("the status turned to neither an ask nor an answer".to_owned());
            }
        };
    }
    Err("the status asked more than 16 times".to_owned())
}

fn main() -> ExitCode {
    let mut broken = Vec::new();
    let mut said = Vec::new();
    // One commit's notes: a move's, a miss's form with no byte, the actor's first miss and a repeat of it.
    let notes = vec![
        noted(MOVE_NOTE, &skipped(12, 1).to_bytes()),
        skipped(12, 1).to_bytes(),
        noted(MISSED_NOTE, &skipped(12, 1).to_bytes()),
        noted(MISSED_NOTE, &skipped(13, 1).to_bytes()),
    ];
    let was = MissesHeard { latest: None, count: 3 };
    let heard = hear_misses(UNDER, &notes, was, |line| said.push(line.to_owned()));
    if heard
        != (MissesHeard {
            latest: Some(skipped(13, 1)),
            count: 5,
        })
    {
        broken.push(format!("two missed notes on a count of 3 were heard as {heard:?}"));
    }
    // The next commit's: a miss at another dedup entry, a repeat of that one, then one back at the first entry.
    let notes: Vec<_> = [skipped(14, 5), skipped(15, 5), skipped(16, 1)]
        .iter()
        .map(|missed| noted(MISSED_NOTE, &missed.to_bytes()))
        .collect();
    let heard = hear_misses(UNDER, &notes, heard, |line| said.push(line.to_owned()));
    if heard
        != (MissesHeard {
            latest: Some(skipped(16, 1)),
            count: 8,
        })
    {
        broken.push(format!(
            "three more missed notes on a count of 5 were heard as {heard:?}"
        ));
    }
    let names = |line: &String, position: u64| {
        line.contains(UNDER) && line.contains("checkpoint_skipped") && line.contains(&format!("position {position}"))
    };
    for new in [12, 14, 16] {
        if !said.iter().any(|line| names(line, new)) {
            broken.push(format!(
                "the miss at {new}, new to its actor (its first, or at another dedup entry than its latest), said no \
                 line on the node's log: {said:?}"
            ));
        }
    }
    for repeat in [13, 15] {
        if said.iter().any(|line| names(line, repeat)) {
            broken.push(format!(
                "the miss at {repeat}, a repeat at its latest's dedup entry, said a line on the node's log again: {said:?}"
            ));
        }
    }
    if said.len() != 3 {
        broken.push(format!(
            "five missed notes, three of them new, said {said:?} on the node's log"
        ));
    }
    let Some(commit) = KernelCommit::parse("0123abcd") else {
        println!("missed-note: could not run: a commit in this check is no commit");
        return ExitCode::from(2);
    };
    let report = |under: &str, missed: MissesHeard| ActorReport {
        actor: format!("{ACTORS}{under}"),
        holding: Holding::Serving { epoch: 1 },
        start: StartStatus::Ready {
            read: ReadAnswer::Absent,
        },
        epoch: Some(1),
        next_due_ms: None,
        missed,
    };
    let node = NodeReport {
        node: 1,
        commit,
        durability: Durability::Durable,
        actors: vec![report(UNDER, heard), report("Item/two", MissesHeard::default())],
        apps: vec![],
    };
    let reading = reading_of(ACTORS, std::slice::from_ref(&node), None);
    if reading.missed_actors != [(UNDER.to_owned(), heard)] {
        broken.push(format!(
            "reading_of named {:?} as the actors whose commits missed something, not {UNDER} with {heard:?}",
            reading.missed_actors
        ));
    }
    match status(&node) {
        Err(why) => {
            println!("missed-note: could not run: {why}");
            return ExitCode::from(2);
        }
        Ok(answered) => {
            let body: String = String::from_utf8_lossy(&answered.body).split_whitespace().collect();
            let wanted = [
                r#""missed_actors":[{"#.to_owned(),
                format!(r#""actor":"{UNDER}""#),
                r#""kind":"checkpoint_skipped""#.to_owned(),
                r#""position":16"#.to_owned(),
                r#""head_at":1"#.to_owned(),
                r#""misses":8"#.to_owned(),
            ];
            if answered.status != 200 || wanted.iter().any(|one| !body.contains(one.as_str())) {
                broken.push(format!(
                    "the status's JSON names no missed actor {UNDER} with its latest miss and count {heard:?}: {} {body}",
                    answered.status
                ));
            }
        }
    }
    if broken.is_empty() {
        println!(
            "missed-note: each missed note is counted and kept as the latest, a new one said on the node's log and a \
             repeat not; reading_of and the status's JSON name the actor with its latest miss and count"
        );
        return ExitCode::SUCCESS;
    }
    for one in broken {
        println!("missed-note: {one}");
    }
    ExitCode::from(1)
}
