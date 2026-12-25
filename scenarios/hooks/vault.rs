//! An app's API description names the vault handle each of its secrets reads, and the integration it reads it for, so a
//! caller of the app's tenant that holds no grant in it learns which keys the app takes, by name, and nothing of them
//! (S-READ-03: the description is generated from the admitted IR). Control and the site read it so as non-approvers:
//! key sharing finds the handles a key may go to there, and a switch to v2 lists the handles to carry from it.
//!
//! The run installs the suite's apps through the front by the storm's own setup with the seed's faults held, which then
//! begin (`Run::start_set_up_before_the_faults`, decision 207). A person of the first tenant who made none of its apps
//! reads `openapi.json` of four: the keyed app, whose destination `api` hands `api_key` to its signing module; the
//! waits app, whose four inbound routes each verify with a key of their own; the shared app, the waits app the setup
//! installs beside them with a fifth route, `nudged`, declared after `poked`, verifying with `poked`'s key and served
//! at a path unlike its name, with a capital, an empty segment and a trailing slash, `/Nudge//by-hand/`, and a key no
//! integration reads, `spare_key`; and the mixed app, the keyed app the setup installs beside them with a route, `bell`,
//! declared before `api` and served at `/ring`, that verifies with the key `api` is handed, so one handle is read by a
//! route and a destination. Each description must hold a top-level `x-temper-vault`: one entry per key handle and integration
//! that reads it, `{"handle", "route", "path"}` for an inbound route's verifier key, with the route's name and its
//! declared path exactly as the app declares it, never one made from its name nor one normalised, `{"handle",
//! "destination"}` for an outgoing destination's, each integration that reads a handle its own entry whatever kind the others
//! are, and a handle no integration reads as `{"handle"}` alone, with no other field (never a value, nor whether one is set),
//! sorted by handle and then by the integration's name, whatever order the app declares its integrations in (focus-temper-v2, a
//! Forum post, and its ruling of adapter's design, a Forum post: control carries a V1 hook's secret only
//! to a route's handle, matched by the route's path, and refuses one a destination also reads, so a route must never
//! read as a destination, its path must be the one it is served at, and no destination that shares its handle may go
//! unlisted; and the Opus review of cff1e27072, a Forum post, points 1 and 2).
//!
//! Each app's description is read under the faults, `TRIES` times, every answer that ends it judged, and the run
//! notes how many were, so a seed where none was is seen; once the faults have ended (`Sim::quiet`, the liveness tail)
//! each is read again and must be answered and hold the same.
//!
//! check = "an_apps_description_names_its_vault_handles"
//! covers = ["S-READ-03"]
//! route = "dst"

use temper_api::ApiAnswer;
use temper_api::json::parse;
use temper_ir::json::Json;
use temper_sim::Failure;

use crate::Ending;
use crate::client::To;
use crate::lists::failure_of;
use crate::suite::apps::{self, Loaded, Place};
use crate::suite::caller::Claims;
use crate::suite::front;
use crate::suite::storm::{AUDIENCE, Made, Run, person_of};

/// The extension of an app's `openapi.json` that names its secrets.
const FIELD: &str = "x-temper-vault";
/// How many times each description is read under the faults.
const TRIES: usize = 3;
/// The keyed app's secrets, as keyed.qnt declares them: its destination `api` hands `api_key` to `bearer`.
const KEYED: &[(&str, Reader<&str>)] = &[("api_key", Reader::Destination("api"))];
/// The waits app's secrets, as waits.qnt declares them: each inbound route verifies with its own key.
const WAITS: &[(&str, Reader<&str>)] = &[
    ("signing_key", Reader::Route("opened", "/opened")),
    ("stamping_key", Reader::Route("stamped", "/stamped")),
    ("token_key", Reader::Route("poked", "/poked")),
    ("unwritten_key", Reader::Route("unkeyed", "/unkeyed")),
];
/// The shared app's secrets: the waits app's, with `token_key` read by `nudged` too, which sorts before `poked`
/// though it is declared after it, and `spare_key`, which no integration reads.
const SHARED: &[(&str, Reader<&str>)] = &[
    ("signing_key", Reader::Route("opened", "/opened")),
    ("spare_key", Reader::Unread),
    ("stamping_key", Reader::Route("stamped", "/stamped")),
    ("token_key", Reader::Route("nudged", "/Nudge//by-hand/")),
    ("token_key", Reader::Route("poked", "/poked")),
    ("unwritten_key", Reader::Route("unkeyed", "/unkeyed")),
];

/// The mixed app's secrets: the keyed app's, with `api_key` read by the route `bell` too, which sorts after `api`
/// though it is declared before it.
const MIXED: &[(&str, Reader<&str>)] = &[
    ("api_key", Reader::Destination("api")),
    ("api_key", Reader::Route("bell", "/ring")),
];

/// What reads a key handle, as an entry of `x-temper-vault` names it.
#[derive(Debug, PartialEq, Eq)]
enum Reader<S> {
    /// An inbound route whose verifier checks with it: the route's name and its declared path.
    Route(S, S),
    /// An outgoing destination whose signing module is handed it.
    Destination(S),
    /// No integration: the handle is named alone.
    Unread,
}

impl Reader<&str> {
    fn owned(&self) -> Reader<String> {
        match *self {
            Reader::Route(name, path) => Reader::Route(name.to_owned(), path.to_owned()),
            Reader::Destination(name) => Reader::Destination(name.to_owned()),
            Reader::Unread => Reader::Unread,
        }
    }
}

pub fn an_apps_description_names_its_vault_handles(seed: u64) -> Ending {
    let started = shared()
        .and_then(|shared| mixed().map(|mixed| (shared, mixed)))
        .map_err(|why| Ending::failed(String::new(), why))
        .and_then(|(shared, mixed)| {
            Run::start_set_up_before_the_faults(seed, vec![("shared", shared), ("mixed", mixed)])
        });
    let mut run = match started {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let failure = read_all(&mut run, seed).err();
    run.ended(failure)
}

/// The waits app with a secret no integration reads, `spare_key`, and a fifth route, `nudged`, after `poked` and reading its key,
/// at a path unlike its name, with a capital, an empty segment and a trailing slash, which the loader takes as written.
fn shared() -> Result<Loaded, String> {
    const INTEGRATIONS: &str = "pure val integrations: List[IntegrationDecl] = [";
    const UNKEYED: &str = "    Route({\n      name: \"unkeyed\",";
    const NUDGED: &str = "    Route({\n      name: \"nudged\",\n      path: \"/Nudge//by-hand/\",\n      \
                          middleware: \"token_verify\",\n      params: [{ name: \"header\", value: \"x-nudge-token\" }],\n      keys: [\"token_key\"],\n      \
                          event_id: Some(FromBody(\"/event\")),\n      \
                          moves: [{ when: [], move: \"poke\", id: FromBody(\"/id\"), inputs: [] }],\n    }),\n";
    apps::waits_edited(|text| {
        if !text.contains(INTEGRATIONS) || !text.contains(UNKEYED) {
            return None;
        }
        Some(
            text.replacen(
                INTEGRATIONS,
                &format!("{INTEGRATIONS}\n    Secret({{ name: \"spare_key\" }}),"),
                1,
            )
            .replacen(UNKEYED, &format!("{NUDGED}{UNKEYED}"), 1),
        )
    })
}

/// The keyed app with a route, `bell`, before its destination `api`, at `/ring`, verifying with `api`'s key, `api_key`.
fn mixed() -> Result<Loaded, String> {
    const INTEGRATIONS: &str = "pure val integrations: List[IntegrationDecl] = [";
    const MODULES: &str = "pure val modules: List[ModuleDecl] = [";
    const BELL: &str = "\n    Route({\n      name: \"bell\",\n      path: \"/ring\",\n      \
                        middleware: \"token_verify\",\n      params: [{ name: \"header\", value: \"x-bell-token\" }],\n      keys: [\"api_key\"],\n      \
                        event_id: Some(FromBody(\"/event\")),\n      \
                        moves: [{ when: [], move: \"call_failed\", id: FromBody(\"/id\"), inputs: [] }],\n    }),";
    const VERIFIER: &str = "\n    {\n      name: \"token_verify\", source_hash: \"7b28bf5a60e2c3fc749e6ec78bc444682bedadaaf8592b075952015faccd9f05\", form: VerifyingModule, input: \"\", answer: \"\", constraints: [],\n    },";
    apps::keyed_edited(|text| {
        (text.contains(INTEGRATIONS) && text.contains(MODULES)).then(|| {
            text.replacen(INTEGRATIONS, &format!("{INTEGRATIONS}{BELL}"), 1)
                .replacen(MODULES, &format!("{MODULES}{VERIFIER}"), 1)
        })
    })
}

/// One app whose description is read: what it is, its id as the API named it, and the secrets it must name.
struct Described {
    what: &'static str,
    app: String,
    integrations: &'static [(&'static str, Reader<&'static str>)],
}

/// The first tenant's app at this place, as the API named it.
fn app_at(made: &Made, place: Option<Place>) -> Option<String> {
    let place = place?;
    let hex = |id: &str| u128::from_str_radix(id, 16).ok();
    (hex(&made.tenant) == Some(place.tenant))
        .then(|| made.apps.iter().find(|(_, id)| hex(id) == Some(place.app)))
        .flatten()
        .map(|(_, id)| id.clone())
}

fn read_all(run: &mut Run, seed: u64) -> Result<(), Failure> {
    let Some(made) = run.made.first().cloned() else {
        return Err(failure_of(run, "nothing tested: the run made no tenant".to_owned()));
    };
    let tenant = run.places.first().copied();
    let keyed = app_at(&made, tenant.and_then(|tenant| tenant.keyed));
    let waits = app_at(&made, tenant.and_then(|tenant| tenant.waits));
    let shared = app_at(&made, run.more.first().copied().flatten());
    let mixed = app_at(&made, run.more.get(1).copied().flatten());
    let (Some(keyed), Some(waits), Some(shared), Some(mixed)) = (keyed, waits, shared, mixed) else {
        return Err(failure_of(
            run,
            "nothing tested: the setup installed no keyed, waits, shared or mixed app in the first tenant".to_owned(),
        ));
    };
    let described = [
        Described {
            what: "the keyed app",
            app: keyed,
            integrations: KEYED,
        },
        Described {
            what: "the waits app",
            app: waits,
            integrations: WAITS,
        },
        Described {
            what: "the shared app",
            app: shared,
            integrations: SHARED,
        },
        Described {
            what: "the mixed app",
            app: mixed,
            integrations: MIXED,
        },
    ];
    for one in &described {
        let mut judged_under_faults = 0_usize;
        for _ in 0..TRIES {
            let answer = read(run, &made, &one.app)?;
            match answer.as_ref() {
                None => {}
                Some(answer) if front::unavailable(answer) => {}
                Some(answer) => {
                    judged(run, one, answer, "under the faults")?;
                    judged_under_faults = judged_under_faults.saturating_add(1);
                }
            }
        }
        // How many of its reads under the faults were answered and judged, so a seed where none was is seen.
        eprintln!(
            "note: seed {seed}: {}'s description judged on {judged_under_faults} of {TRIES} reads under the faults",
            one.what
        );
    }
    run.sim.quiet(&mut run.judge)?;
    run.drain()?;
    for one in &described {
        let answer = read(run, &made, &one.app)?;
        let Some(answer) = answer else {
            return Err(failure_of(
                run,
                format!("{}'s description was not answered once the faults ended", one.what),
            ));
        };
        judged(run, one, &answer, "once the faults ended")?;
    }
    Ok(())
}

/// A GET of the app's `openapi.json` by a person of its tenant who made none of its apps, signed at each try, until it
/// is over: its last answer, or none.
fn read(run: &mut Run, made: &Made, app: &str) -> Result<Option<ApiAnswer>, Failure> {
    let path = format!("/apps/{app}/openapi.json");
    let issuer = made.issuer.clone();
    let subject = person_of(1, &made.tenant);
    let request = Box::new(move |now_ms: u64| {
        let credential = issuer.signed(&Claims::of(AUDIENCE, &subject, now_ms));
        front::get(&path, Some(&credential))
    });
    run.at_a_front(To::Any, None, request)
}

/// The description answered 200, and its `x-temper-vault` is exactly the app's secrets, sorted by handle and then
/// by the integration's name, each entry its handle and the route's name and path, or the destination's name, or its handle
/// alone where no integration reads it, and nothing more.
fn judged(run: &Run, one: &Described, answer: &ApiAnswer, when: &str) -> Result<(), Failure> {
    let body = String::from_utf8_lossy(&answer.body).into_owned();
    let wrong = |why: String| {
        failure_of(
            run,
            format!(
                "{}'s description, read {when}, {why}: {} {body}",
                one.what, answer.status
            ),
        )
    };
    if !front::done(answer) {
        return Err(wrong("was not answered 200".to_owned()));
    }
    let Some(Json::Object(fields)) = parse(&answer.body) else {
        return Err(wrong("is no JSON object".to_owned()));
    };
    let Some((_, Json::Array(entries))) = fields.iter().find(|(name, _)| name == FIELD) else {
        return Err(wrong(format!("holds no top-level {FIELD} list")));
    };
    let mut seen = Vec::new();
    for entry in entries {
        let Json::Object(parts) = entry else {
            return Err(wrong(format!("holds an entry of {FIELD} that is no object")));
        };
        let text = |key: &str| {
            parts.iter().find_map(|(name, value)| match value {
                Json::Text(text) if name == key => Some(text.clone()),
                _ => None,
            })
        };
        let Some(handle) = text("handle") else {
            return Err(wrong(format!("holds an entry of {FIELD} with no handle")));
        };
        let reader = match (text("route"), text("path"), text("destination")) {
            (Some(name), Some(path), None) => Reader::Route(name, path),
            (None, None, Some(name)) => Reader::Destination(name),
            (None, None, None) => Reader::Unread,
            (route, path, destination) => {
                return Err(wrong(format!(
                    "holds an entry of {FIELD} for {handle} with route {route:?}, path {path:?} and destination \
                     {destination:?}, which is no route, no destination and no handle alone"
                )));
            }
        };
        let named = match reader {
            Reader::Route(..) => 3,
            Reader::Destination(_) => 2,
            Reader::Unread => 1,
        };
        if parts.len() != named {
            return Err(wrong(format!(
                "holds an entry of {FIELD} for {handle} with more than its handle and the integration that reads it"
            )));
        }
        seen.push((handle, reader));
    }
    let want: Vec<(String, Reader<String>)> = one
        .integrations
        .iter()
        .map(|(handle, reader)| ((*handle).to_owned(), reader.owned()))
        .collect();
    if seen != want {
        return Err(wrong(format!("names {seen:?} in {FIELD}, not {want:?}")));
    }
    Ok(())
}
