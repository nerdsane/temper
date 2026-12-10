//! Verifying middleware DST scenarios (S-DOOR-05, S-DOOR-10, S-EVOLVE-08):
//!
//! - `a_stripe_delivery_verifies_and_moves`: real Stripe `Stripe-Signature: t=<sec>,v1=<hex>[,v1=...]`
//!   verification in Verus-proved WASM (`stripe_verify.rs`), including multi-`v1` rotation, a 5 MiB allocation
//!   inside an 8 MiB `ModuleMemoryLimit` proving a fresh instance per delivery, and `HOOK_FRESHNESS` enforcement on
//!   `VerifiedAt`.
//! - `a_svix_delivery_verifies_across_key_rotation`: real Tensorlake Svix / Standard Webhooks (`whsec_` base64
//!   secret, `<svix-id>.<svix-timestamp>.<body>`, space-separated `v1,<base64>`) across partial-key rotation
//!   (primary only -> both keys -> secondary verifies), 0-opened-keys fail-closed (`svix_unkeyed`), and freshness.
//! - `a_verifying_middleware_keeps_secrets_and_fails_closed`: sealed-boundary non-disclosure (`debug_message` leak
//!   attempt carries no secret byte to any caller response or record), WASM trap fail-closed, fuel-exhaustion
//!   fail-closed, 0-key verifying route (`keys: []`), and policy sheet diff on verifying module hash / keys.
//!
//! check = "a_stripe_delivery_verifies_and_moves"
//! covers = ["S-DOOR-05", "S-DOOR-10"]
//! route = "dst"
//!
//! check = "a_svix_delivery_verifies_across_key_rotation"
//! covers = ["S-DOOR-05", "S-DOOR-10"]
//! route = "dst"
//!
//! check = "a_verifying_middleware_keeps_secrets_and_fails_closed"
//! covers = ["S-DOOR-05", "S-DOOR-10", "S-EVOLVE-08"]
//! route = "dst"

use ring::hmac;
use temper_api::kernel_routes::VAULT_EXPECTED_HEADER;
use temper_api::{ApiAnswer, ApiRequest};
use temper_check::sheet::{OffPathFindings, SheetFacts, policy_sheet};
use temper_ir::hash::hex_of;
use temper_ir::kinds::integration::Integration;
use temper_ir::limits::HOOK_FRESHNESS;
use temper_ir::verdict_record::VerdictRecord;
use temper_sim::Failure;

use crate::Ending;
use crate::client::To;
use crate::lists::{Waits, failure_of, value_after};
use crate::suite::apps::{self, Loaded};
use crate::suite::caller::Claims;
use crate::suite::front;
use crate::suite::storm::{AUDIENCE, Run, person_of};

const TRIES: usize = 8;
const STALE_BY_S: u64 = 600;
const STALE_S: u64 = HOOK_FRESHNESS.value().0.div_ceil(1000).saturating_add(STALE_BY_S);

const STRIPE_SECRET: &str = "whsec_stripe_signing_secret_for_dst";
const SVIX_PRIMARY_RAW: &[u8] = b"primary-svix-key-32-bytes-000001";
const SVIX_SECONDARY_RAW: &[u8] = b"second-svix-key-32-bytes-0000002";
const PROBE_SECRET: &str = "TOP-SECRET-CANARY-99421";

pub fn a_stripe_delivery_verifies_and_moves(seed: u64) -> Ending {
    with_webhooks(seed, run_stripe)
}

pub fn a_svix_delivery_verifies_across_key_rotation(seed: u64) -> Ending {
    with_webhooks(seed, run_svix)
}

pub fn a_verifying_middleware_keeps_secrets_and_fails_closed(seed: u64) -> Ending {
    with_webhooks(seed, run_sealed_probes)
}

fn with_webhooks(seed: u64, body: fn(&mut Run, &Waits, &Loaded, u64) -> Result<(), Failure>) -> Ending {
    let loaded = match apps::webhooks() {
        Ok(loaded) => loaded,
        Err(why) => return Ending::failed(String::new(), why),
    };
    let installed = match apps::webhooks() {
        Ok(loaded) => loaded,
        Err(why) => return Ending::failed(String::new(), why),
    };
    let mut run = match Run::start_set_up_before_the_faults(seed, vec![("webhooks", installed)]) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let judged = webhooks_app(&run)
        .ok_or_else(|| failure_of(&run, "nothing tested: setup installed no webhooks app".to_owned()))
        .and_then(|app| body(&mut run, &app, &loaded, seed));
    run.ended(judged.err())
}

fn webhooks_app(run: &Run) -> Option<Waits> {
    let place = run.more.first().copied().flatten()?;
    let hex = |id: &str| u128::from_str_radix(id, 16).ok();
    let made = run.made.iter().find(|made| hex(&made.tenant) == Some(place.tenant))?;
    let app = made.apps.iter().find(|(_, id)| hex(id) == Some(place.app))?;
    Some(Waits {
        place,
        app: app.1.clone(),
        made: made.clone(),
    })
}

fn wall_s(run: &Run) -> u64 {
    run.sim.world().wall_ms() / 1000
}

fn stale_shift(run: &Run) -> i64 {
    let stale_s = i64::try_from(STALE_S).unwrap_or(i64::MAX);
    if wall_s(run) >= STALE_S { -stale_s } else { stale_s }
}

fn hmac_sha256_bytes(key: &[u8], msg: &[u8]) -> Vec<u8> {
    let k = hmac::Key::new(hmac::HMAC_SHA256, key);
    hmac::sign(&k, msg).as_ref().to_vec()
}

fn b64_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    let mut i = 0;
    while i + 3 <= bytes.len() {
        let b0 = bytes[i];
        let b1 = bytes[i + 1];
        let b2 = bytes[i + 2];
        out.push(TABLE[(b0 >> 2) as usize] as char);
        out.push(TABLE[(((b0 & 0x03) << 4) | (b1 >> 4)) as usize] as char);
        out.push(TABLE[(((b1 & 0x0f) << 2) | (b2 >> 6)) as usize] as char);
        out.push(TABLE[(b2 & 0x3f) as usize] as char);
        i += 3;
    }
    let rem = bytes.len() - i;
    if rem == 1 {
        let b0 = bytes[i];
        out.push(TABLE[(b0 >> 2) as usize] as char);
        out.push(TABLE[((b0 & 0x03) << 4) as usize] as char);
        out.push('=');
        out.push('=');
    } else if rem == 2 {
        let b0 = bytes[i];
        let b1 = bytes[i + 1];
        out.push(TABLE[(b0 >> 2) as usize] as char);
        out.push(TABLE[(((b0 & 0x03) << 4) | (b1 >> 4)) as usize] as char);
        out.push(TABLE[((b1 & 0x0f) << 2) as usize] as char);
        out.push('=');
    }
    out
}

fn write_key(run: &mut Run, app: &Waits, handle: &str, value: &str) -> Result<bool, Failure> {
    for at in 0..TRIES {
        if at > 0 {
            let (every, lease_ms) = (run.swarm.nodes.clone(), run.sim.lease_ms());
            run.sim.pass(lease_ms, &every, &mut run.judge)?;
        }
        let platform = run.platform.clone();
        let path = format!("/tenants/{}/apps/{}/vault/{handle}", app.made.tenant, app.app);
        let key_id = format!("write-{handle}");
        let val = value.to_owned();
        let req = move |now_ms: u64| {
            let credential = platform.signed(&Claims::of("platform", "operator", now_ms));
            let mut request = front::post(&path, &key_id, Some(&credential), &val);
            request.headers.push((VAULT_EXPECTED_HEADER.to_owned(), "0".to_owned()));
            request
        };
        if run
            .at_a_front(To::Any, None, Box::new(req))?
            .as_ref()
            .is_some_and(front::done)
        {
            return Ok(true);
        }
    }
    Ok(false)
}

fn deliver(
    run: &mut Run,
    app: &Waits,
    route: &str,
    headers: Box<dyn Fn(u64) -> Vec<(String, String)>>,
    body: String,
) -> Result<Option<ApiAnswer>, Failure> {
    let path = format!("/tenants/{}/apps/{}/hooks/{route}", app.made.tenant, app.app);
    let req = move |now_ms: u64| ApiRequest {
        method: "POST".to_owned(),
        path: path.clone(),
        headers: headers(now_ms),
        body: body.as_bytes().to_vec(),
    };
    run.at_a_front(To::Any, None, Box::new(req))
}

fn read_event_source(run: &mut Run, app: &Waits, record_id: &str) -> Result<Option<String>, Failure> {
    let path = format!("/apps/{}/tdata/HookEvent('{record_id}')", app.app);
    let issuer = app.made.issuer.clone();
    let subject = person_of(1, &app.made.tenant);
    let req = move |now_ms: u64| {
        let cred = issuer.signed(&Claims::of(AUDIENCE, &subject, now_ms));
        front::get(&path, Some(&cred))
    };
    let answer = run.at_a_front(To::Any, None, Box::new(req))?;
    match answer {
        Some(ans) if front::done(&ans) => {
            let body = String::from_utf8_lossy(&ans.body);
            Ok(value_after(&body, "fields")
                .and_then(|fields| value_after(&fields, "source"))
                .map(|v| v.trim_matches('"').to_owned()))
        }
        Some(ans) if ans.status == 404 && String::from_utf8_lossy(&ans.body).contains("\"no_such_record\"") => Ok(None),
        other => Err(failure_of(
            run,
            format!("read of HookEvent {record_id} answered {}", said(other.as_ref())),
        )),
    }
}

fn said(answer: Option<&ApiAnswer>) -> String {
    answer.map_or_else(
        || "no answer".to_owned(),
        |a| format!("{} {}", a.status, String::from_utf8_lossy(&a.body)),
    )
}

fn expect_mark(run: &Run, what: &str, answer: Option<&ApiAnswer>, marks: &[&str]) -> Result<(), Failure> {
    let got = answer.filter(|a| front::done(a)).and_then(|a| front::said(a, "mark"));
    if got.as_deref().is_some_and(|m| marks.contains(&m)) {
        Ok(())
    } else {
        Err(failure_of(
            run,
            format!("{what} answered {}, expected 200 with mark in {marks:?}", said(answer)),
        ))
    }
}

fn expect_401(
    run: &Run,
    what: &str,
    answer: Option<&ApiAnswer>,
    seen_401: &mut Option<Vec<u8>>,
) -> Result<(), Failure> {
    let Some(ans) = answer else {
        return Err(failure_of(run, format!("{what} got no answer after quiet")));
    };
    if ans.status != 401 {
        return Err(failure_of(
            run,
            format!("{what} answered {}, expected 401", said(Some(ans))),
        ));
    }
    match seen_401 {
        Some(prev) if prev != &ans.body => Err(failure_of(
            run,
            format!(
                "{what} returned 401 body {} differing from earlier 401 {}",
                String::from_utf8_lossy(&ans.body),
                String::from_utf8_lossy(prev)
            ),
        )),
        None => {
            *seen_401 = Some(ans.body.clone());
            Ok(())
        }
        Some(_) => Ok(()),
    }
}

fn stripe_headers(
    wall_start_s: u64,
    shift_s: i64,
    body: String,
    extra_bad_v1: bool,
) -> Box<dyn Fn(u64) -> Vec<(String, String)>> {
    Box::new(move |now_ms: u64| {
        let ts = wall_start_s
            .saturating_add(now_ms / 1000)
            .saturating_add_signed(shift_s);
        let msg = format!("{ts}.{body}");
        let sig = hex_of(&hmac_sha256_bytes(STRIPE_SECRET.as_bytes(), msg.as_bytes()));
        let header = if extra_bad_v1 {
            format!("t={ts},v1=0000000000000000000000000000000000000000000000000000000000000000,v1={sig}")
        } else {
            format!("t={ts},v1={sig}")
        };
        vec![("Stripe-Signature".to_owned(), header)]
    })
}

fn healed_quiet(run: &mut Run) -> Result<(), Failure> {
    run.sim.quiet(&mut run.judge)?;
    run.drain()
}

fn run_stripe(run: &mut Run, app: &Waits, _loaded: &Loaded, seed: u64) -> Result<(), Failure> {
    let written = write_key(run, app, "stripe_key", STRIPE_SECRET)?;
    let wall_start_s = wall_s(run).saturating_sub(run.sim.world().elapsed_ms() / 1000);
    let id1 = format!("st-{seed}-1");
    let body1 = format!(r#"{{"id":"evt-{seed}-1","record_id":"{id1}","source":"stripe"}}"#);
    let under_faults = deliver(
        run,
        app,
        "stripe",
        stripe_headers(wall_start_s, 0, body1.clone(), false),
        body1.clone(),
    )?;
    match under_faults.as_ref() {
        None => {}
        Some(a) if front::unavailable(a) => {}
        Some(a) if !written && a.status == 401 => {}
        other => expect_mark(run, "stripe delivery under faults", other, &["recorded", "replayed"])?,
    }

    healed_quiet(run)?;
    if !written && !write_key(run, app, "stripe_key", STRIPE_SECRET)? {
        return Err(failure_of(
            run,
            "stripe_key could not be written after quiet".to_owned(),
        ));
    }

    let wall_start_s = wall_s(run).saturating_sub(run.sim.world().elapsed_ms() / 1000);
    let d1 = deliver(
        run,
        app,
        "stripe",
        stripe_headers(wall_start_s, 0, body1.clone(), false),
        body1.clone(),
    )?;
    expect_mark(run, "stripe valid delivery 1", d1.as_ref(), &["recorded", "replayed"])?;
    let d1_again = deliver(
        run,
        app,
        "stripe",
        stripe_headers(wall_start_s, 0, body1.clone(), false),
        body1,
    )?;
    expect_mark(run, "stripe redelivery 1", d1_again.as_ref(), &["replayed"])?;

    // Second distinct delivery with multiple v1 signatures (proves multi-v1 rotation + fresh 5 MiB WASM instance).
    let id2 = format!("st-{seed}-2");
    let body2 = format!(r#"{{"id":"evt-{seed}-2","record_id":"{id2}","source":"stripe-multi"}}"#);
    let d2 = deliver(
        run,
        app,
        "stripe",
        stripe_headers(wall_start_s, 0, body2.clone(), true),
        body2,
    )?;
    expect_mark(run, "stripe multi-v1 delivery 2", d2.as_ref(), &["recorded"])?;

    if read_event_source(run, app, &id1)?.as_deref() != Some("stripe")
        || read_event_source(run, app, &id2)?.as_deref() != Some("stripe-multi")
    {
        return Err(failure_of(
            run,
            "verified stripe deliveries did not persist expected records".to_owned(),
        ));
    }

    let mut seen_401 = None;
    let bad_id = format!("st-{seed}-bad");
    let bad_body = format!(r#"{{"id":"evt-{seed}-bad","record_id":"{bad_id}","source":"bad"}}"#);
    // Stale valid HMAC past HOOK_FRESHNESS.
    let stale = deliver(
        run,
        app,
        "stripe",
        stripe_headers(wall_start_s, stale_shift(run), bad_body.clone(), false),
        bad_body.clone(),
    )?;
    expect_401(run, "stale stripe delivery", stale.as_ref(), &mut seen_401)?;
    // Tampered signature.
    let bad_sig = deliver(
        run,
        app,
        "stripe",
        Box::new(move |_| {
            vec![(
                "Stripe-Signature".to_owned(),
                "t=1700000000,v1=deadbeefdeadbeefdeadbeefdeadbeefdeadbeefdeadbeefdeadbeefdeadbeef".to_owned(),
            )]
        }),
        bad_body.clone(),
    )?;
    expect_401(run, "bad stripe signature", bad_sig.as_ref(), &mut seen_401)?;
    // Malformed header.
    let malformed = deliver(
        run,
        app,
        "stripe",
        Box::new(move |_| vec![("Stripe-Signature".to_owned(), "not-a-stripe-header".to_owned())]),
        bad_body,
    )?;
    expect_401(run, "malformed stripe header", malformed.as_ref(), &mut seen_401)?;

    if read_event_source(run, app, &bad_id)?.is_some() {
        return Err(failure_of(run, "rejected stripe delivery moved a record".to_owned()));
    }
    Ok(())
}

fn svix_headers(
    wall_start_s: u64,
    shift_s: i64,
    svix_id: String,
    body: String,
    raw_key: Vec<u8>,
    with_decoy: bool,
) -> Box<dyn Fn(u64) -> Vec<(String, String)>> {
    Box::new(move |now_ms: u64| {
        let ts = wall_start_s
            .saturating_add(now_ms / 1000)
            .saturating_add_signed(shift_s);
        let msg = format!("{svix_id}.{ts}.{body}");
        let sig = b64_encode(&hmac_sha256_bytes(&raw_key, msg.as_bytes()));
        let sig_hdr = if with_decoy {
            format!("v1,AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA= v1,{sig}")
        } else {
            format!("v1,{sig}")
        };
        vec![
            ("svix-id".to_owned(), svix_id.clone()),
            ("svix-timestamp".to_owned(), ts.to_string()),
            ("svix-signature".to_owned(), sig_hdr),
        ]
    })
}

fn run_svix(run: &mut Run, app: &Waits, _loaded: &Loaded, seed: u64) -> Result<(), Failure> {
    let primary_val = format!("whsec_{}", b64_encode(SVIX_PRIMARY_RAW));
    let secondary_val = format!("whsec_{}", b64_encode(SVIX_SECONDARY_RAW));
    // Write ONLY primary first (leaving secondary unwritten -> exercises Q1 partial-key present map!).
    let wrote_primary = write_key(run, app, "svix_primary", &primary_val)?;
    let wall_start_s = wall_s(run).saturating_sub(run.sim.world().elapsed_ms() / 1000);
    let id1 = format!("svx-{seed}-1");
    let body1 = format!(r#"{{"record_id":"{id1}","source":"svix-primary"}}"#);
    let under_faults = deliver(
        run,
        app,
        "svix",
        svix_headers(
            wall_start_s,
            0,
            format!("msg_{seed}_1"),
            body1.clone(),
            SVIX_PRIMARY_RAW.to_vec(),
            false,
        ),
        body1.clone(),
    )?;
    match under_faults.as_ref() {
        None => {}
        Some(a) if front::unavailable(a) => {}
        Some(a) if !wrote_primary && a.status == 401 => {}
        other => expect_mark(run, "svix delivery under faults", other, &["recorded", "replayed"])?,
    }
    healed_quiet(run)?;
    if !wrote_primary && !write_key(run, app, "svix_primary", &primary_val)? {
        return Err(failure_of(run, "svix_primary could not be written".to_owned()));
    }

    let wall_start_s = wall_s(run).saturating_sub(run.sim.world().elapsed_ms() / 1000);
    let d1 = deliver(
        run,
        app,
        "svix",
        svix_headers(
            wall_start_s,
            0,
            format!("msg_{seed}_1"),
            body1.clone(),
            SVIX_PRIMARY_RAW.to_vec(),
            false,
        ),
        body1,
    )?;
    expect_mark(
        run,
        "svix delivery with only primary key written",
        d1.as_ref(),
        &["recorded", "replayed"],
    )?;

    // Now write secondary key and deliver a webhook signed with secondary + decoy signature.
    if !write_key(run, app, "svix_secondary", &secondary_val)? {
        return Err(failure_of(run, "svix_secondary could not be written".to_owned()));
    }
    let id2 = format!("svx-{seed}-2");
    let body2 = format!(r#"{{"record_id":"{id2}","source":"svix-secondary"}}"#);
    let d2 = deliver(
        run,
        app,
        "svix",
        svix_headers(
            wall_start_s,
            0,
            format!("msg_{seed}_2"),
            body2.clone(),
            SVIX_SECONDARY_RAW.to_vec(),
            true,
        ),
        body2,
    )?;
    expect_mark(
        run,
        "svix delivery with secondary key during rotation",
        d2.as_ref(),
        &["recorded"],
    )?;

    if read_event_source(run, app, &id1)?.as_deref() != Some("svix-primary")
        || read_event_source(run, app, &id2)?.as_deref() != Some("svix-secondary")
    {
        return Err(failure_of(
            run,
            "verified svix deliveries did not persist expected records".to_owned(),
        ));
    }

    // Q1 fail-closed: route declaring 2 keys where 0 keys are written must return 401.
    let mut seen_401 = None;
    let bad_id = format!("svx-{seed}-bad");
    let bad_body = format!(r#"{{"record_id":"{bad_id}","source":"bad"}}"#);
    let unkeyed = deliver(
        run,
        app,
        "svix-unkeyed",
        svix_headers(
            wall_start_s,
            0,
            format!("msg_{seed}_unkeyed"),
            bad_body.clone(),
            SVIX_PRIMARY_RAW.to_vec(),
            false,
        ),
        bad_body.clone(),
    )?;
    expect_401(run, "svix route with 0 opened keys", unkeyed.as_ref(), &mut seen_401)?;

    // Stale svix-timestamp past HOOK_FRESHNESS.
    let stale = deliver(
        run,
        app,
        "svix",
        svix_headers(
            wall_start_s,
            stale_shift(run),
            format!("msg_{seed}_stale"),
            bad_body.clone(),
            SVIX_PRIMARY_RAW.to_vec(),
            false,
        ),
        bad_body.clone(),
    )?;
    expect_401(run, "stale svix delivery", stale.as_ref(), &mut seen_401)?;

    // Wrong key signature.
    let wrong = deliver(
        run,
        app,
        "svix",
        svix_headers(
            wall_start_s,
            0,
            format!("msg_{seed}_wrong"),
            bad_body.clone(),
            b"wrong-svix-key-bytes-00000000000".to_vec(),
            false,
        ),
        bad_body,
    )?;
    expect_401(run, "svix delivery with wrong key", wrong.as_ref(), &mut seen_401)?;

    if read_event_source(run, app, &bad_id)?.is_some() {
        return Err(failure_of(run, "rejected svix delivery moved a record".to_owned()));
    }
    Ok(())
}

fn run_sealed_probes(run: &mut Run, app: &Waits, loaded: &Loaded, seed: u64) -> Result<(), Failure> {
    let wrote = write_key(run, app, "probe_secret", PROBE_SECRET)?;
    let trap_under_faults = deliver(
        run,
        app,
        "trapping",
        Box::new(|_| vec![]),
        format!(r#"{{"id":"p-{seed}-tf","record_id":"pr-{seed}-tf","source":"trap"}}"#),
    )?;
    match trap_under_faults.as_ref() {
        None => {}
        Some(a) if front::unavailable(a) => {}
        Some(a) if a.status == 401 => {}
        other => {
            return Err(failure_of(
                run,
                format!(
                    "trapping middleware under faults answered {}, expected 401/503",
                    said(other)
                ),
            ));
        }
    }
    healed_quiet(run)?;
    if !wrote && !write_key(run, app, "probe_secret", PROBE_SECRET)? {
        return Err(failure_of(run, "probe_secret could not be written".to_owned()));
    }

    let mut seen_401 = None;
    let body_refused = format!(r#"{{"id":"p-{seed}-1","record_id":"pr-{seed}-1","source":"leak"}}"#);
    let leak_401 = deliver(run, app, "leaky", Box::new(|_| vec![]), body_refused)?;
    expect_401(run, "leaky middleware refusing", leak_401.as_ref(), &mut seen_401)?;
    if let Some(ans) = &leak_401
        && String::from_utf8_lossy(&ans.body).contains(PROBE_SECRET)
    {
        return Err(failure_of(
            run,
            "leaky middleware disclosed secret in 401 response".to_owned(),
        ));
    }

    let leak_ok_id = format!("pr-{seed}-ok");
    let body_ok = format!(r#"{{"id":"p-{seed}-ok","record_id":"{leak_ok_id}","source":"leak-ok"}}"#);
    let leak_200 = deliver(
        run,
        app,
        "leaky",
        Box::new(|_| vec![("x-allow".to_owned(), "yes".to_owned())]),
        body_ok,
    )?;
    expect_mark(run, "leaky middleware accepting", leak_200.as_ref(), &["recorded"])?;
    if let Some(ans) = &leak_200
        && String::from_utf8_lossy(&ans.body).contains(PROBE_SECRET)
    {
        return Err(failure_of(
            run,
            "leaky middleware disclosed secret in 200 response".to_owned(),
        ));
    }

    // Trap fails closed with identical 401 body.
    let trap_body = format!(r#"{{"id":"p-{seed}-trap","record_id":"pr-{seed}-trap","source":"trap"}}"#);
    let trapped = deliver(run, app, "trapping", Box::new(|_| vec![]), trap_body)?;
    expect_401(run, "trapping middleware", trapped.as_ref(), &mut seen_401)?;

    // Fuel exhaustion fails closed with identical 401 body.
    let fuel_body = format!(r#"{{"id":"p-{seed}-fuel","record_id":"pr-{seed}-fuel","source":"fuel"}}"#);
    let fueled = deliver(run, app, "looping", Box::new(|_| vec![]), fuel_body)?;
    expect_401(run, "fuel-exhausted middleware", fueled.as_ref(), &mut seen_401)?;

    // 0-key route (`keys: []`) skips vault and runs verifying middleware directly.
    let pub_id = format!("pr-{seed}-pub");
    let pub_body = format!(r#"{{"id":"p-{seed}-pub","record_id":"{pub_id}","source":"public"}}"#);
    let pub_bad = deliver(
        run,
        app,
        "public",
        Box::new(|_| vec![("x-public-tag".to_owned(), "wrong".to_owned())]),
        pub_body.clone(),
    )?;
    expect_401(run, "0-key public route refused", pub_bad.as_ref(), &mut seen_401)?;
    let pub_ok = deliver(
        run,
        app,
        "public",
        Box::new(|_| vec![("x-public-tag".to_owned(), "open-sesame".to_owned())]),
        pub_body,
    )?;
    expect_mark(run, "0-key public route accepted", pub_ok.as_ref(), &["recorded"])?;
    if read_event_source(run, app, &pub_id)?.as_deref() != Some("public") {
        return Err(failure_of(run, "0-key public route did not persist record".to_owned()));
    }

    // Policy sheet diff (S-EVOLVE-08): verifying middleware module name, source hash, and keys appear on sheet,
    // and changing the verifier module's source hash or key list changes the rendered sheet.
    let record = VerdictRecord::read(&loaded.journaled.1)
        .ok_or_else(|| failure_of(run, "webhooks verdict is unreadable".to_owned()))?;
    let off_path = OffPathFindings::default();
    let render = |app: &temper_ir::kinds::App| {
        policy_sheet(&SheetFacts {
            app,
            templates: &[],
            record: &record,
            off_path: &off_path,
        })
        .lines()
        .join("\n")
    };
    let rendered = render(&loaded.app);
    let stripe_hash = loaded
        .app
        .module_contracts
        .iter()
        .find(|m| m.name.as_str() == "stripe_verify")
        .map(|m| hex_of(&m.source_hash))
        .ok_or_else(|| failure_of(run, "webhooks missing stripe_verify contract".to_owned()))?;
    let svix_hash = loaded
        .app
        .module_contracts
        .iter()
        .find(|m| m.name.as_str() == "svix_verify")
        .map(|m| hex_of(&m.source_hash))
        .ok_or_else(|| failure_of(run, "webhooks missing svix_verify contract".to_owned()))?;
    if !rendered.contains(&format!("verified by stripe_verify (source {}", &stripe_hash[..8]))
        || !rendered.contains(&format!("verified by svix_verify (source {}", &svix_hash[..8]))
        || !rendered.contains("svix_primary")
        || !rendered.contains("svix_secondary")
    {
        return Err(failure_of(
            run,
            format!("policy sheet missing verifying middleware details: {rendered}"),
        ));
    }
    let mut mutated_hash = loaded.app.clone();
    if let Some(m) = mutated_hash
        .module_contracts
        .iter_mut()
        .find(|m| m.name.as_str() == "stripe_verify")
    {
        m.source_hash[0] ^= 0xff;
    }
    if render(&mutated_hash) == rendered {
        return Err(failure_of(
            run,
            "changing verifying middleware source_hash did not change policy sheet".to_owned(),
        ));
    }
    let mut mutated_keys = loaded.app.clone();
    if let Some(Integration::Route(r)) = mutated_keys
        .integrations
        .iter_mut()
        .find(|d| matches!(d, Integration::Route(r) if r.name.as_str() == "svix"))
    {
        r.verifier.keys.pop();
    }
    if render(&mutated_keys) == rendered {
        return Err(failure_of(
            run,
            "changing route verifier keys did not change policy sheet".to_owned(),
        ));
    }
    Ok(())
}
