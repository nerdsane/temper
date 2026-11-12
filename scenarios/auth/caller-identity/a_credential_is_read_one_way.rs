//! covers = ["S-AUTH-02", "S-AUTH-08"]
//! route = "dst"
//!
//! A credential says one thing, and only what its key signed counts. The real key's own signature over a header that
//! names another algorithm, or no algorithm, or no key, or a key that is not the one that signed, verifies nothing, and
//! a set of two keys verifies each under its own id. What can be read two ways is no credential: a claim that comes
//! twice, text after its object, a fourth part, a signature in base64 that is not the one way to write it, another
//! scheme, one too long, no time or no subject, whichever way it is left out. A credential is good until its time and
//! not at it.
//!
//! A tenant that goes away while a credential is on its way is an unknown issuer's, never an outage. The platform's
//! issuer is that only for what no tenant claimed, and no other issuer reads as it. A kind is the one its binding lists
//! and not the start of it.
//!
//! A request acts only where its credential does. A tenant's credential under another tenant's route is refused, and so
//! is the platform's, which acts in no tenant, under any tenant's route or naming one anywhere. A caller with no
//! credential has no tenant but its route's, whatever else it names. A move is held to what it arrives with, not to
//! what its caller arrived with first. Ids tell apart what they say they do: two issuers' subjects of one name, one
//! subject in two tenants, two programs of one issuer, and an id erased before it wrote anything and what comes after
//! it. A subject goes in sealed, each under its own person's key. The door holds a permit only for what a statement
//! permits: a forbid, a read, another action or another kind holds none. And a move says how far verifying read each
//! platform log, at the furthest it read one that moved on meanwhile.
use std::collections::BTreeMap;

use p256::ecdsa::signature::Signer;
use p256::ecdsa::{Signature, SigningKey};
use temper_ir::kinds::policy::{ActionRef, Decision, GroupRef, Policy, ReadFields, RecordRef, Statement, What, Who};
use temper_ir::kinds::principal::CallerKind;
use temper_ir::limits::PRESENTED_BYTES;
use temper_ir::values::Value;
use temper_kernel::caller::{ActsIn, Arrival, CallerDoor, CallerRefusal, Verification, VerifiedCaller, Verifying};
use temper_kernel::platform::{
    CLUSTER_LOG, IssuerAudience, PlatformAction, PlatformMachine, PlatformRefusal, PlatformReply, PlatformRequest,
    field,
};
use temper_kernel::seal::Nonce;
use temper_sim::Schedule;

use super::world::{
    Claims, Issuer, Marks, Stop, Tenant, World, asked_move_of, door_of, ended, in_a_world, name, pair_input, pair_of,
    presenting, text, the_platform, user, with_faults, with_header,
};
use crate::Ending;

const AUDIENCE: &str = "records";
const DEE: &str = "subject-dee-77";
/// As long as `DEE`.
const EVE: &str = "subject-eve-88";
const SITE: &str = "https://raw.example/site";
const GOOD_FOR_S: u64 = 3_600;

fn base64url(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let bits = chunk.iter().fold(0_u32, |total, byte| (total << 8) | u32::from(*byte)) << (8 * (3 - chunk.len()));
        for at in 0..=chunk.len() {
            let index = (bits >> (18 - 6 * at)) & 63;
            out.push(char::from(LETTERS[usize::try_from(index).unwrap_or(0)]));
        }
    }
    out
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// An issuer outside v2 that signs what it is told, holding two keys, each under its own id.
struct TwoKeys {
    first: SigningKey,
    second: SigningKey,
}

const FIRST: &str = "k1";
const SECOND: &str = "k2";

/// A binding of a key that says it is on another curve, whatever its numbers are, is refused for its input.
fn another_curve_is_refused(world: &mut World<PlatformMachine>, tenant: &Tenant, key: &SigningKey) -> Result<(), Stop> {
    let pair = IssuerAudience {
        issuer: "https://raw.example/another-curve".to_owned(),
        audience: AUDIENCE.to_owned(),
    };
    let claim = world.claim(tenant, &pair)?;
    let Value::Record(mut parts) = key_value(FIRST, key) else {
        return Err("a key is a record".into());
    };
    parts.insert(name("crv"), text("P-384"));
    let mut asked = pair_input(&pair);
    asked.push((field::KEYS.to_owned(), Value::List(vec![Value::Record(parts)])));
    asked.push((
        field::CLAIM_POSITION.to_owned(),
        Value::Int(temper_ir::values::Int::from_i128(i128::from(claim))),
    ));
    let asked = PlatformRequest {
        key: world.key(),
        action: PlatformAction::BindIssuer,
        input: asked,
        principal: the_platform(),
        verified_under: None,
    };
    match world.answer(&tenant.log, &asked)? {
        PlatformReply::Refused {
            reason: PlatformRefusal::BadInput { .. },
            ..
        } => Ok(()),
        other => Err(format!("a key of another curve must be refused for its input, and got {other:?}").into()),
    }
}

fn drawn_key(seed: u64, called: &str) -> SigningKey {
    let mut draws = Schedule::stream(seed, called);
    loop {
        let mut bytes = [0; 32];
        for byte in &mut bytes {
            *byte = u8::try_from(draws.choose(256)).unwrap_or(0);
        }
        if let Ok(key) = SigningKey::from_slice(&bytes) {
            return key;
        }
    }
}

fn key_value(kid: &str, key: &SigningKey) -> Value {
    let point = key.verifying_key().to_sec1_point(false);
    let (x, y) = point.as_bytes()[1..].split_at(32);
    Value::Record(
        BTreeMap::from([
            (name("kid"), text(kid)),
            (name("crv"), text("P-256")),
            (name("x"), text(&hex(x))),
            (name("y"), text(&hex(y))),
        ])
        .into(),
    )
}

fn signed(key: &SigningKey, header: &str, payload: &str) -> String {
    let signing_input = format!("{}.{}", base64url(header.as_bytes()), base64url(payload.as_bytes()));
    let signature: Signature = key.sign(signing_input.as_bytes());
    format!("{signing_input}.{}", base64url(signature.to_bytes().as_slice()))
}

fn header_of(kid: &str) -> String {
    format!(r#"{{"alg":"ES256","kid":"{kid}"}}"#)
}

fn claims_of(subject: &str, exp: u64) -> String {
    format!(r#"{{"iss":"{SITE}","aud":"{AUDIENCE}","sub":"{subject}","exp":{exp}}}"#)
}

impl TwoKeys {
    fn bind(&self, world: &mut World<PlatformMachine>, tenant: &Tenant) -> Result<(), Stop> {
        let pair = IssuerAudience {
            issuer: SITE.to_owned(),
            audience: AUDIENCE.to_owned(),
        };
        let claim = world.claim(tenant, &pair)?;
        let mut asked = pair_input(&pair);
        let keys = vec![key_value(FIRST, &self.first), key_value(SECOND, &self.second)];
        asked.push((field::KEYS.to_owned(), Value::List(keys)));
        asked.push((
            field::CLAIM_POSITION.to_owned(),
            Value::Int(temper_ir::values::Int::from_i128(i128::from(claim))),
        ));
        asked.push((field::SIGNS_PEOPLE_IN.to_owned(), Value::Bool(true)));
        world.platform(&tenant.log, PlatformAction::BindIssuer, asked)?;
        Ok(())
    }
}

/// What the door says of this at this time, moving its asks as a shell does.
fn verified_at(
    world: &mut World<PlatformMachine>,
    door: &CallerDoor,
    arrival: &Arrival,
    now: u64,
) -> Result<Verification, Stop> {
    let mut at = door.begin(arrival, now);
    for _ in 0..16 {
        match at {
            Verifying::Done(verification) => return Ok(verification),
            Verifying::Ask(asked) => {
                let reply = world.ask_now(&asked.log, &asked.body)?;
                at = door.heard(asked, reply.as_deref());
            }
        }
    }
    Err("the door was still asking".into())
}

/// A key's real signature over what it may not be believed for, and what no reader can take one way.
fn what_is_refused(keys: &TwoKeys, exp: u64) -> Vec<(&'static str, String, CallerRefusal)> {
    use CallerRefusal::{BadSignature, Malformed};
    let good = claims_of(DEE, exp);
    let by_first = |header: &str, payload: &str| signed(&keys.first, header, payload);
    let good_credential = by_first(&header_of(FIRST), &good);
    let mut pieces = good_credential.splitn(3, '.');
    let (head, body, signature) = (
        pieces.next().unwrap_or_default(),
        pieces.next().unwrap_or_default(),
        pieces.next().unwrap_or_default(),
    );
    // The bits past a signature's last byte, which the one way of writing it leaves clear. Its bytes stay as they were.
    let mut letters = signature.chars().collect::<Vec<char>>();
    if let Some(last) = letters.last_mut() {
        *last = match *last {
            'A' => 'B',
            'Q' => 'R',
            'g' => 'h',
            other => char::from_u32(u32::from(other) + 1).unwrap_or(other),
        };
    }
    let unwritten_bits: String = letters.into_iter().collect();
    vec![
        (
            "the second key's signature under the first's id",
            signed(&keys.second, &header_of(FIRST), &good),
            BadSignature,
        ),
        (
            "the first key's signature under the second's id",
            by_first(&header_of(SECOND), &good),
            BadSignature,
        ),
        (
            "a key no binding holds",
            by_first(&header_of("k9"), &good),
            BadSignature,
        ),
        ("no key named", by_first(r#"{"alg":"ES256"}"#, &good), BadSignature),
        (
            "no algorithm named",
            by_first(&format!(r#"{{"kid":"{FIRST}"}}"#), &good),
            BadSignature,
        ),
        (
            "no algorithm at all",
            by_first(&format!(r#"{{"alg":"none","kid":"{FIRST}"}}"#), &good),
            BadSignature,
        ),
        (
            "another algorithm",
            by_first(&format!(r#"{{"alg":"HS256","kid":"{FIRST}"}}"#), &good),
            BadSignature,
        ),
        (
            "its algorithm in lower case",
            by_first(&format!(r#"{{"alg":"es256","kid":"{FIRST}"}}"#), &good),
            BadSignature,
        ),
        (
            "a claim that comes twice",
            by_first(
                &header_of(FIRST),
                &format!(r#"{{"iss":"{SITE}","aud":"{AUDIENCE}","sub":"{DEE}","sub":"another","exp":{exp}}}"#),
            ),
            Malformed,
        ),
        (
            "text after its object",
            by_first(&header_of(FIRST), &format!("{good} trailing")),
            Malformed,
        ),
        (
            "no time",
            by_first(
                &header_of(FIRST),
                &format!(r#"{{"iss":"{SITE}","aud":"{AUDIENCE}","sub":"{DEE}"}}"#),
            ),
            Malformed,
        ),
        (
            "a time in words",
            by_first(
                &header_of(FIRST),
                &format!(r#"{{"iss":"{SITE}","aud":"{AUDIENCE}","sub":"{DEE}","exp":"{exp}"}}"#),
            ),
            Malformed,
        ),
        (
            "a blank subject",
            by_first(&header_of(FIRST), &claims_of("  ", exp)),
            Malformed,
        ),
        (
            "a blank audience",
            by_first(
                &header_of(FIRST),
                &format!(r#"{{"iss":"{SITE}","aud":" ","sub":"{DEE}","exp":{exp}}}"#),
            ),
            Malformed,
        ),
        (
            "a blank issuer",
            by_first(
                &header_of(FIRST),
                &format!(r#"{{"iss":" ","aud":"{AUDIENCE}","sub":"{DEE}","exp":{exp}}}"#),
            ),
            Malformed,
        ),
        ("a fourth part", format!("{good_credential}.{signature}"), Malformed),
        (
            "a signature written another way",
            format!("{head}.{body}.{unwritten_bits}"),
            Malformed,
        ),
    ]
}

fn refused_as(
    world: &mut World<PlatformMachine>,
    door: &CallerDoor,
    arrival: &Arrival,
    said: &str,
    reason: CallerRefusal,
) -> Result<(), Stop> {
    let at = world.now_ms();
    match verified_at(world, door, arrival, at)? {
        Verification::Refused(heard) if heard == reason => Ok(()),
        other => Err(format!("{said} must be refused as {reason:?}, and got {other:?}").into()),
    }
}

/// Whether the door holds a permit for a kind of statement. A request's move is built only for a permit.
fn door_holds_a_permit(door: &CallerDoor, caller: &VerifiedCaller, served: &Policy) -> bool {
    let asked = asked_move_of("Case", "Filed", "a-case", "a-key", vec![]);
    door.move_from(caller, &Arrival::default(), asked, served).is_ok()
}

fn moves_of(action: &str) -> What {
    What::Moves {
        record: RecordRef(name("Case")),
        actions: vec![ActionRef(name(action))],
    }
}

fn policy_of(decision: Decision, who: Who, what: What) -> Policy {
    Policy {
        groups: vec![],
        roles: vec![],
        statements: vec![Statement {
            decision,
            who,
            what,
            condition: None,
        }],
    }
}

/// The door holds a permit for what a statement permits and for nothing that stands near it.
fn permits_are_read_as_they_say(
    door: &CallerDoor,
    person: &VerifiedCaller,
    agent: &VerifiedCaller,
    platform: &VerifiedCaller,
) -> Result<(), Stop> {
    let group = || Who::Group(GroupRef(name("clerks")));
    let reads = What::Reads {
        record: RecordRef(name("Case")),
        fields: ReadFields::All,
    };
    let of_kind = Who::AgentOfKind(name("reviewer"));
    let cases: Vec<(&str, &VerifiedCaller, Policy, bool)> = vec![
        (
            "a person, permitted",
            person,
            policy_of(Decision::Permit, Who::Caller(CallerKind::Person), moves_of("Filed")),
            true,
        ),
        (
            "a person, forbidden",
            person,
            policy_of(Decision::Forbid, Who::Caller(CallerKind::Person), moves_of("Filed")),
            false,
        ),
        (
            "a person, on another action",
            person,
            policy_of(Decision::Permit, Who::Caller(CallerKind::Person), moves_of("Other")),
            false,
        ),
        (
            "a person, under a read",
            person,
            policy_of(Decision::Permit, Who::Caller(CallerKind::Person), reads),
            false,
        ),
        (
            "a person, under a statement of agents",
            person,
            policy_of(
                Decision::Permit,
                Who::Caller(CallerKind::AgentForPerson),
                moves_of("Filed"),
            ),
            false,
        ),
        (
            "a person, who may be in a group",
            person,
            policy_of(Decision::Permit, group(), moves_of("Filed")),
            true,
        ),
        (
            "an agent of no kind, under a kind",
            agent,
            policy_of(Decision::Permit, of_kind, moves_of("Filed")),
            false,
        ),
        (
            "an agent, under an import",
            agent,
            policy_of(Decision::Permit, Who::ImportedApp(name("friend")), moves_of("Filed")),
            false,
        ),
        (
            "the platform, who holds no grant",
            platform,
            policy_of(Decision::Permit, group(), moves_of("Filed")),
            false,
        ),
        (
            "the platform, under its own kind",
            platform,
            policy_of(Decision::Permit, Who::Caller(CallerKind::Platform), moves_of("Filed")),
            true,
        ),
    ];
    for (said, caller, served, must) in &cases {
        if door_holds_a_permit(door, caller, served) != *must {
            return Err(format!("the door's permit for {said} must be {must}").into());
        }
    }
    Ok(())
}

/// The subject of a caller's identity record as the door would send it, under this nonce: nonce, ciphertext and tag.
fn sealed_subject(door: &CallerDoor, caller: &VerifiedCaller) -> Result<Vec<u8>, Stop> {
    let nonce = Nonce([7; 12]);
    let Some(ask) = door.identity_ask(caller, 1, &nonce) else {
        return Err("a person's caller asks for no identity".into());
    };
    let asked = PlatformRequest::from_bytes(&ask.body)?;
    let held = asked.input.iter().find(|(key, _)| key == field::SEALED_SUBJECT);
    let Some((_, Value::Text(sealed))) = held else {
        return Err("an identity holds no sealed subject".into());
    };
    let bytes = (0..sealed.len() / 2).map(|at| u8::from_str_radix(sealed.get(at * 2..at * 2 + 2)?, 16).ok());
    bytes
        .collect::<Option<Vec<u8>>>()
        .ok_or_else(|| Stop::Said(format!("a sealed subject is not hex: {sealed}")))
}

/// A subject goes in sealed, each under its own person's key: the same nonce under two keys shares no key stream.
fn sealed_under_their_own_keys(door: &CallerDoor, one: &VerifiedCaller, other: &VerifiedCaller) -> Result<(), Stop> {
    let stream = |sealed: &[u8], subject: &str| -> Vec<u8> {
        let ciphertext = sealed.iter().skip(12);
        ciphertext
            .zip(subject.bytes())
            .map(|(byte, plain)| byte ^ plain)
            .collect()
    };
    let (sealed_one, sealed_other) = (sealed_subject(door, one)?, sealed_subject(door, other)?);
    for (sealed, subject) in [(&sealed_one, DEE), (&sealed_other, EVE)] {
        if sealed.windows(subject.len()).any(|bytes| bytes == subject.as_bytes()) {
            return Err(format!("{subject} goes into its identity in the clear").into());
        }
    }
    if stream(&sealed_one, DEE) == stream(&sealed_other, EVE) {
        return Err("two people's subjects are sealed under one key".into());
    }
    Ok(())
}

/// The count of erasures held under a first id.
fn erasures_under(world: &mut World<PlatformMachine>, tenant: &Tenant, first: &VerifiedCaller) -> Result<Value, Stop> {
    let asked = PlatformRequest {
        key: world.key(),
        action: PlatformAction::ReadStanding,
        input: vec![(field::USER.to_owned(), user(first.principal.id()))],
        principal: the_platform(),
        verified_under: None,
    };
    match world.answer(&tenant.log, &asked)? {
        PlatformReply::Found { fact, .. } => match fact.get(&name(field::ERASURES)) {
            Some(count) => Ok(count.clone()),
            None => Err("a standing holds no count".into()),
        },
        other => Err(format!("a standing answered {other:?}").into()),
    }
}

/// Each erasure counts under the first id, so no one is given an erased id again, and an erased id can't be revoked. An
/// id erased before it wrote anything is passed too.
fn erased_ids_stay_erased(
    world: &mut World<PlatformMachine>,
    door: &CallerDoor,
    seed: u64,
    tenant: &Tenant,
) -> Result<(), Stop> {
    let site = Issuer::drawn(seed, "https://ids.example/erasing", 1);
    world.bind(tenant, &site, AUDIENCE, Marks::PEOPLE)?;
    let now = world.now_ms();
    let erase = |caller: &VerifiedCaller| vec![(field::USER.to_owned(), user(caller.principal.id()))];

    let arrival = presenting(&site.signed(&Claims::of(AUDIENCE, "subject-zoe-99", now)));
    let first = world.verified(door, &arrival, "zoe")?;
    world.first_write(door, &first)?;
    world.platform(&tenant.log, PlatformAction::EraseUser, erase(&first))?;
    let second = world.verified(door, &arrival, "zoe once erased")?;
    differ("zoe and zoe once erased", &first, &second)?;
    world.first_write(door, &second)?;
    world.platform(&tenant.log, PlatformAction::EraseUser, erase(&second))?;
    let two = Value::Int(temper_ir::values::Int::from_i128(2));
    let count = erasures_under(world, tenant, &first)?;
    if count != two {
        return Err(format!("zoe was erased twice, and her first id holds a count of {count:?}").into());
    }
    let third = world.verified(door, &arrival, "zoe erased twice")?;
    differ("zoe once erased and zoe erased twice", &second, &third)?;
    differ("zoe and zoe erased twice", &first, &third)?;
    let revoke = PlatformRequest {
        key: world.key(),
        action: PlatformAction::RevokeIdentity,
        input: erase(&second),
        principal: the_platform(),
        verified_under: None,
    };
    let revoked = world.answer(&tenant.log, &revoke)?;
    if !matches!(
        revoked,
        PlatformReply::Refused {
            reason: PlatformRefusal::Gone,
            ..
        }
    ) {
        return Err(format!("an erased id was revoked, and answered {revoked:?}").into());
    }

    let arrival = presenting(&site.signed(&Claims::of(AUDIENCE, "subject-yan-99", now)));
    let first = world.verified(door, &arrival, "yan")?;
    world.first_write(door, &first)?;
    world.platform(&tenant.log, PlatformAction::EraseUser, erase(&first))?;
    let second = world.verified(door, &arrival, "yan once erased")?;
    world.platform(&tenant.log, PlatformAction::EraseUser, erase(&second))?;
    let third = world.verified(door, &arrival, "yan erased again, having written nothing")?;
    differ("yan once erased and yan erased again", &second, &third)?;
    differ("yan and yan erased again", &first, &third)
}

/// A tenant that goes away, while a credential is on its way through the door and after, leaves an unknown issuer.
fn a_gone_tenant_is_an_unknown_issuer(
    world: &mut World<PlatformMachine>,
    door: &CallerDoor,
    seed: u64,
) -> Result<(), Stop> {
    let doomed = world.tenant()?;
    let site = Issuer::drawn(seed, "https://gone.example/site", 1);
    world.bind(&doomed, &site, AUDIENCE, Marks::PEOPLE)?;
    let now = world.now_ms();
    let arrival = presenting(&site.signed(&Claims::of(AUDIENCE, DEE, now)));
    let mut at = door.begin(&arrival, now);
    let mut asks = 0_u32;
    let ended = loop {
        match at {
            Verifying::Done(verification) => break verification,
            Verifying::Ask(asked) => {
                let reply = world.ask_now(&asked.log, &asked.body)?;
                at = door.heard(asked, reply.as_deref());
                asks += 1;
                if asks == 2 {
                    world.platform(&doomed.log, PlatformAction::DeleteTenant, vec![])?;
                }
            }
        }
    };
    if ended != Verification::Refused(CallerRefusal::UnknownIssuer) {
        return Err(format!("a tenant went while its credential was read, and that came to {ended:?}").into());
    }
    refused_as(
        world,
        door,
        &arrival,
        "a credential of a tenant that is gone",
        CallerRefusal::UnknownIssuer,
    )
}

/// The platform's issuer is that only for what no tenant claimed, and no other issuer reads as it.
fn the_platforms_issuer_is_its_alone(
    world: &mut World<PlatformMachine>,
    door: &CallerDoor,
    seed: u64,
    (tenant, operator): (&Tenant, &Issuer),
) -> Result<(), Stop> {
    let now = world.now_ms();
    world.bind(tenant, operator, "a-tenants-audience", Marks::PEOPLE)?;
    let claimed = presenting(&operator.signed(&Claims::of("a-tenants-audience", DEE, now)));
    let found = world.verified(door, &claimed, "the platform's issuer under a tenant's pair")?;
    if found.acts_in != ActsIn::Tenant(tenant.id) || found.principal.kind() != CallerKind::Person {
        return Err(format!("a pair a tenant claimed verified as {found:?}").into());
    }
    let stranger = Issuer::drawn(seed, "https://stranger.example/issuer", 1);
    let unknown = presenting(&stranger.signed(&Claims::of("platform", DEE, now)));
    refused_as(
        world,
        door,
        &unknown,
        "an issuer no one named",
        CallerRefusal::UnknownIssuer,
    )
}

/// A kind is the one its binding lists, and not the start of it or what it starts.
fn a_kind_is_all_of_its_name(
    world: &mut World<PlatformMachine>,
    door: &CallerDoor,
    seed: u64,
    tenant: &Tenant,
) -> Result<(), Stop> {
    let site = Issuer::drawn(seed, "https://kinds.example/site", 1);
    let claim = world.claim(tenant, &pair_of(&site, AUDIENCE))?;
    let mut asked = world.bind_input(&site, AUDIENCE, Marks::PEOPLE, claim);
    asked.push((field::AGENT_KINDS.to_owned(), Value::List(vec![text("reviewer")])));
    world.platform(&tenant.log, PlatformAction::BindIssuer, asked)?;
    let now = world.now_ms();
    let claiming = |kind: &str| {
        let claims = Claims::of(AUDIENCE, DEE, now)
            .by_program("a-program")
            .saying("agent_kind", kind);
        presenting(&site.signed(&claims))
    };
    let listed = world.verified(door, &claiming("reviewer"), "a listed kind")?;
    if listed.agent_kind != Some(name("reviewer")) {
        return Err(format!("a listed kind verified as {:?}", listed.agent_kind).into());
    }
    for kind in ["rev", "r", "reviewer2", "viewer"] {
        let found = world.verified(door, &claiming(kind), kind)?;
        if found.agent_kind.is_some() {
            return Err(format!("{kind:?}, on no list, verified as {:?}", found.agent_kind).into());
        }
    }
    Ok(())
}

fn differ(said: &str, one: &VerifiedCaller, other: &VerifiedCaller) -> Result<(), Stop> {
    if one.principal.id() == other.principal.id() {
        return Err(format!("{said} share one id: {:?}", one.principal.id()).into());
    }
    Ok(())
}

/// Ids tell apart what they say they do, and a move holds where verifying read.
fn ids_and_positions(
    world: &mut World<PlatformMachine>,
    door: &CallerDoor,
    seed: u64,
    (tenant, other): (&Tenant, &Tenant),
) -> Result<(VerifiedCaller, VerifiedCaller), Stop> {
    let site = Issuer::drawn(seed, "https://ids.example/site", 1);
    let also = Issuer::drawn(seed, "https://ids.example/also", 1);
    world.bind(tenant, &site, AUDIENCE, Marks::PEOPLE)?;
    world.bind(tenant, &also, AUDIENCE, Marks::PEOPLE)?;
    world.bind(other, &site, "elsewhere", Marks::PEOPLE)?;
    let now = world.now_ms();
    let dee = |issuer: &Issuer, audience: &str| issuer.signed(&Claims::of(audience, DEE, now));
    let person = world.verified(door, &presenting(&dee(&site, AUDIENCE)), "dee")?;
    let of_another = world.verified(door, &presenting(&dee(&also, AUDIENCE)), "dee of another issuer")?;
    differ("one subject of two issuers", &person, &of_another)?;
    let in_another = world.verified(door, &presenting(&dee(&site, "elsewhere")), "dee in another tenant")?;
    differ("one subject in two tenants", &person, &in_another)?;
    let another = site.signed(&Claims::of(AUDIENCE, EVE, now));
    let eve = world.verified(door, &presenting(&another), "eve")?;
    differ("two subjects of one issuer", &person, &eve)?;
    sealed_under_their_own_keys(door, &person, &eve)?;
    erased_ids_stay_erased(world, door, seed, tenant)?;
    let program = |issuer: &Issuer, called: &str| issuer.signed(&Claims::of(AUDIENCE, DEE, now).by_program(called));
    let agent = world.verified(door, &presenting(&program(&site, "one")), "one program")?;
    let second_program = world.verified(door, &presenting(&program(&site, "two")), "another program")?;
    differ("two programs of one issuer", &agent, &second_program)?;
    let same_program = world.verified(
        door,
        &presenting(&program(&also, "one")),
        "one program of another issuer",
    )?;
    differ("one program of two issuers", &agent, &same_program)?;
    differ("a person and an agent", &person, &agent)?;
    // A move carries how far verifying read each log it read.
    let logs: Vec<&str> = person.read.iter().map(|one| one.log.as_str()).collect();
    if !logs.contains(&CLUSTER_LOG) || !logs.contains(&tenant.log.as_str()) {
        return Err(format!("verifying a tenant's person read only {logs:?}").into());
    }
    let asked = asked_move_of("Case", "Filed", "a-case", "a-key", vec![]);
    let served = policy_of(Decision::Permit, Who::Caller(CallerKind::Person), moves_of("Filed"));
    let request = door
        .move_from(&person, &Arrival::default(), asked, &served)
        .map_err(|why| format!("dee's move was stopped by {why:?}"))?;
    if request.platform_positions != person.read {
        return Err(format!(
            "dee's move holds {:?}, and verifying read {:?}",
            request.platform_positions, person.read
        )
        .into());
    }
    // A log that moves on while verifying reads it is held at the furthest it was read.
    let arrival = presenting(&dee(&site, AUDIENCE));
    let mut at = door.begin(&arrival, now);
    let mut asks = 0_u32;
    let found = loop {
        match at {
            Verifying::Done(Verification::Verified(caller)) => break caller,
            Verifying::Done(other) => return Err(format!("dee, while a log moved on, got {other:?}").into()),
            Verifying::Ask(asked) => {
                let reply = world.ask_now(&asked.log, &asked.body)?;
                at = door.heard(asked, reply.as_deref());
                asks += 1;
                if asks == 2 {
                    let later = Issuer::drawn(seed, "https://ids.example/later", 1);
                    world.bind(tenant, &later, AUDIENCE, Marks::PEOPLE)?;
                }
            }
        }
    };
    let furthest = world.log_of(&tenant.log)?.iter().map(|one| one.position).max();
    let held = found
        .read
        .iter()
        .find(|one| one.log == tenant.log)
        .map(|one| one.position);
    if held != furthest {
        return Err(format!(
            "verifying read {} as far as {furthest:?}, and says {held:?}",
            tenant.log
        )
        .into());
    }
    Ok((person, agent))
}

fn script(world: &mut World<PlatformMachine>, door: &CallerDoor, seed: u64) -> Result<(), Stop> {
    let tenant = world.tenant()?;
    let other = world.tenant()?;
    let keys = TwoKeys {
        first: drawn_key(seed, "first key"),
        second: drawn_key(seed, "second key"),
    };
    keys.bind(world, &tenant)?;
    another_curve_is_refused(world, &tenant, &keys.first)?;
    let now = world.now_ms();
    let exp = now / 1_000 + GOOD_FOR_S;
    let good = |key: &SigningKey, kid: &str| presenting(&signed(key, &header_of(kid), &claims_of(DEE, exp)));

    // Each key verifies under its own id, as one person.
    let by_first = world.verified(door, &good(&keys.first, FIRST), "the first key's")?;
    let by_second = world.verified(door, &good(&keys.second, SECOND), "the second key's")?;
    if by_first.principal != by_second.principal {
        return Err("two keys of one binding made two people".into());
    }

    for (said, credential, reason) in what_is_refused(&keys, exp) {
        refused_as(world, door, &presenting(&credential), said, reason)?;
    }
    let plain = signed(&keys.first, &header_of(FIRST), &claims_of(DEE, exp));
    let as_basic = Arrival {
        headers: vec![("Authorization".to_owned(), format!("Basic {plain}"))],
        ..Arrival::default()
    };
    refused_as(world, door, &as_basic, "another scheme", CallerRefusal::Malformed)?;
    let long_claims = format!(
        r#"{{"iss":"{SITE}","aud":"{AUDIENCE}","sub":"{DEE}","exp":{exp},"pad":"{}"}}"#,
        "x".repeat(usize::try_from(PRESENTED_BYTES.value().0).unwrap_or(usize::MAX))
    );
    let too_long = presenting(&signed(&keys.first, &header_of(FIRST), &long_claims));
    refused_as(world, door, &too_long, "one too long", CallerRefusal::Malformed)?;

    // Good until its time, and not at it.
    let edge = exp.saturating_mul(1_000);
    match verified_at(world, door, &good(&keys.first, FIRST), edge.saturating_sub(1))? {
        Verification::Verified(_) => {}
        other => return Err(format!("a credential a moment before its time got {other:?}").into()),
    }
    for at in [edge, edge.saturating_add(1)] {
        match verified_at(world, door, &good(&keys.first, FIRST), at)? {
            Verification::Refused(CallerRefusal::Expired) => {}
            other => return Err(format!("a credential at {at}, its time being {edge}, got {other:?}").into()),
        }
    }

    // Acting only where it acts: a tenant's credential, the platform's, and no credential.
    let under_route = |arrival: Arrival, owner: &Tenant| Arrival {
        route_owner: Some(owner.id),
        ..arrival
    };
    let naming = |arrival: Arrival, named: &Tenant| Arrival {
        named_tenants: vec![named.id],
        ..arrival
    };
    world.verified(
        door,
        &under_route(good(&keys.first, FIRST), &tenant),
        "under its own tenant's route",
    )?;
    let reason = CallerRefusal::NamesAnotherTenant;
    refused_as(
        world,
        door,
        &under_route(good(&keys.first, FIRST), &other),
        "a tenant's credential under another's route",
        reason,
    )?;
    let operator = Issuer::drawn(seed, "https://operator.example/", 1);
    world.platform_issuer(&operator)?;
    let platform_arrival = presenting(&operator.signed(&Claims::of("platform", "operator", now)));
    let platform = world.verified(door, &platform_arrival, "the operator")?;
    if platform.acts_in != ActsIn::Platform {
        return Err(format!("the operator acts in {:?}", platform.acts_in).into());
    }
    refused_as(
        world,
        door,
        &under_route(platform_arrival.clone(), &tenant),
        "the platform under a tenant's route",
        reason,
    )?;
    refused_as(
        world,
        door,
        &naming(platform_arrival.clone(), &tenant),
        "the platform naming a tenant",
        reason,
    )?;
    refused_as(
        world,
        door,
        &with_header(platform_arrival.clone(), "X-Tenant-Id", &tenant.id.as_value_text()),
        "the platform with a tenant's header",
        reason,
    )?;
    refused_as(
        world,
        door,
        &naming(Arrival::default(), &tenant),
        "no credential, naming a tenant",
        CallerRefusal::NoDeclaredRoute,
    )?;

    // A move is held to what it arrives with.
    let asked = asked_move_of("Case", "Filed", "a-case", "a-move", vec![]);
    let served = policy_of(Decision::Permit, Who::Caller(CallerKind::Person), moves_of("Filed"));
    if door.move_from(&by_first, &naming(Arrival::default(), &other), asked, &served) != Err(reason) {
        return Err("a move naming another tenant was let through".into());
    }

    a_gone_tenant_is_an_unknown_issuer(world, door, seed)?;
    the_platforms_issuer_is_its_alone(world, door, seed, (&tenant, &operator))?;
    a_kind_is_all_of_its_name(world, door, seed, &tenant)?;
    let (person, agent) = ids_and_positions(world, door, seed, (&tenant, &other))?;
    permits_are_read_as_they_say(door, &person, &agent, &platform)?;
    world.under_faults_with(&tenant, &by_first)?;
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let door = door_of(seed);
    let mut traces = vec![];
    let went = in_a_world::<PlatformMachine, _>(seed, with_faults(), &mut traces, |world| script(world, &door, seed));
    ended(&traces, went)
}
