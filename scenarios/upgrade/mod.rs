//! A cluster the release before ran, upgraded in place, serves the apps it served (S-EVOLVE-04: kernel, IR and verifier
//! releases are versioned and rollback-safe). First W-ir17-upgrade-red (Sesh and Rita, hub chat, 22 Nov 2026), on IR 17;
//! since IR 19 (t-v2-door-middleware), on IR 18, as the release before is always the one this holds.
//!
//! `ir18/ir18.freeze` is what a run of seed 0 left at 5fabdff4af, a scratch build over ed230fd699, the last build at
//! IR 18, made by that build's own storm setup with the seed's faults held (`Run::start_set_up_before_the_faults`), the
//! suite's apps and two more, the guarded counter and `ir18/hooked.qnt` (a counter with a signed route, whose header
//! still says it was written for the freeze), installed in three tenants; a fresh record of the first tenant's counter
//! started; and the suite's quiet phase. Its lines are every object the bucket held then (`object`), every file that
//! build's admission journaled (`journal`), what that build answered four deliveries to the hooked app's route
//! (`answer`: the two URLs a hooks door could give its path, each unsigned and signed), the run's places (`place`, which
//! this reads nothing of) and what its setup made (`made`). Nothing here writes it. The texts beside it are each app's
//! as that build held them.
//!
//! The run of any seed starts on that cluster (`Run::start_upgraded`): the bucket holds those objects before any node
//! boots, admission's store those files, and the nodes, issuers, root key and store are seed 0's; the run's own seed
//! draws its faults and its steps. Nothing is installed again. Then:
//! - (v) before any node boots, each bundle the freeze's verdicts store at IR 18 reads, through the kernel's one reader
//!   of what it serves (`temper_kernel::served::table_of_stored`), as exactly the app today's loader makes of that
//!   app's frozen text, said in IR 19's words (`as_said_at_19`). At IR 18 a key handle held its place; at IR 19 a key
//!   handle is its name, a route's verifier names the header it reads, and a destination's keys go only to the signing
//!   module it names. So a key read from IR 18 keeps its name, a route reads the header its key's place named, and a
//!   destination reads as naming no middleware, no params and no keys. Nothing else of an app is read differently from
//!   one release to the next, which this holds on every frozen bundle;
//! - (iv) an update of the first tenant's counter over its IR 18 version goes through admission's parse step and its
//!   check of the version it replaces, to the rules' step, which stops with no solver named (`gate::verdict_on`); the
//!   same update over that version's files hashed at a version two back, or over files that are not that version, is
//!   refused as over no version it names;
//! - (iii) under the seed's faults, each of the four deliveries is answered what IR 18 answered, its status and its
//!   body, asked again a lease later while it is told 503, at most `ASKS` times; one the faults kept from any answer
//!   in those asks is asked again after the quiet phase, and must be answered so there;
//! - (i) every tenant's counter is asked to start a record, under the seed's faults, whatever they make of it;
//! - (ii) under the seed's faults, the platform's read of each upgraded app's status names no actor and no app failed
//!   for a reason no fault explains: a fault can keep a start from its store (`store-cannot-write`,
//!   `recovery-failed`), and nothing else a start fails for is a fault's;
//! - then the suite's one quiet phase (quiet.rs), which holds each tenant's counter to deciding a write, and every
//!   actor the run asked to deciding its writes, and the invariants' last look. By its end no record of the hooked app
//!   is stored: the deliveries moved nothing.
//!
//! check = "a_cluster_upgraded_from_the_release_before_serves_its_apps"
//! covers = ["S-EVOLVE-04"]
//! route = "dst"

use temper_api::{ApiAnswer, ApiRequest};
use temper_check::gate::verdict_on;
use temper_check::loader::{BundleFile, PARENT, REPLACED, generate_marked_part, load};
use temper_check::loader_checks::Ceilings;
use temper_ir::bundle::bundle_of_files;
use temper_ir::encoding::{IR_VERSION, IrVersion, bytes_under};
use temper_ir::hash::sha256;
use temper_ir::kinds::App;
use temper_ir::kinds::principal::CallerKind;
use temper_ir::limits::DESTINATION_DEADLINE_CEILING;
use temper_ir::verdict_record::VerdictRecord;
use temper_kernel::served::table_of_stored;
use temper_sim::Failure;

use crate::client::To;
use crate::suite::apps::{self, Place};
use crate::suite::caller::Claims;
use crate::suite::front;
use crate::suite::quiet;
use crate::suite::storm::{MadeBefore, Run, Upgraded};
use crate::{Ending, Entry};

pub const SCENARIOS: &[Entry] = &[Entry {
    name: "a_cluster_upgraded_from_the_release_before_serves_its_apps",
    run: a_cluster_upgraded_from_the_release_before_serves_its_apps,
}];

/// What the cluster at IR 18 left (the module's head says how it was made).
const FREEZE: &str = include_str!("ir18/ir18.freeze");
/// The hooked app's text as 5fabdff4af's admission was given it.
const HOOKED: &str = include_str!("ir18/hooked.qnt");
/// The seed whose run left the freeze, which names its cluster.
const FROZEN_SEED: u64 = 0;
/// How many times a request here is asked, a lease apart, while it is told 503.
const ASKS: usize = 8;
/// The body each delivery to the hooked app's route carries.
const DELIVERED: &str = r#"{"amount":1}"#;
/// The signature the signed deliveries carry: hmac-sha256 of `DELIVERED` under a key no key handle here holds.
const SIGNATURE: &str = "sha256=c7bb1edd59cc312ade73d00dd7c1284c262af28121e76bc24dfcc8a70c5eaaab";
/// What a start fails for when a fault kept it from its store, and only then (`StartFailure::of_store`).
const FAULT_REASONS: &[&str] = &["store-cannot-write", "recovery-failed"];

/// An app the freeze's setup installed: its place in each tenant, its name, and each file it was made of, by name.
type Installed = (usize, &'static str, &'static [(&'static str, &'static str)]);

/// The apps the freeze's setup installed, by their places in each tenant: the storm's six (`APP_NAMES`), then the two
/// the freeze added, each with the files it was made of at the freeze's build (`ir18/`, as 5fabdff4af held them). A
/// bundle is judged against its own text, so a later change to a suite app's text leaves what the freeze stored as it was.
const INSTALLED: &[Installed] = &[
    (0, "counter", &[("counter.qnt", include_str!("ir18/counter.qnt"))]),
    (1, "relay", &[("relay.qnt", include_str!("ir18/relay.qnt"))]),
    (
        2,
        "pager",
        &[
            ("pager.qnt", include_str!("ir18/pager.qnt")),
            ("pager.rs", include_str!("ir18/pager.rs")),
        ],
    ),
    (3, "waits", &[("waits.qnt", include_str!("ir18/waits.qnt"))]),
    (
        4,
        "keyed",
        &[
            ("keyed.qnt", include_str!("ir18/keyed.qnt")),
            ("keyed.rs", include_str!("ir18/keyed.rs")),
        ],
    ),
    (5, "teller", &[("teller.qnt", include_str!("ir18/teller.qnt"))]),
    (6, "guarded", &[("guarded.qnt", include_str!("ir18/guarded.qnt"))]),
    (7, "hooked", &[("hooked.qnt", HOOKED)]),
];
/// The hooked app's place.
const HOOKED_AT: usize = 7;

/// What the freeze holds, read.
struct Frozen {
    upgraded: Upgraded,
    answers: Vec<Delivery>,
}

/// A delivery's URL, whether it was signed, and what IR 18 answered it: its status and its body.
type Delivery = (String, bool, u16, Vec<u8>);

fn a_cluster_upgraded_from_the_release_before_serves_its_apps(seed: u64) -> Ending {
    let frozen = match read_the_freeze(FREEZE) {
        Ok(frozen) => frozen,
        Err(why) => return Ending::failed(String::new(), format!("the freeze does not read: {why}")),
    };
    // Read before any node boots, and told once the run is up, so a failure here names the run's trace as any other.
    let read = each_bundle_reads_as_its_text(&frozen.upgraded)
        .map_err(|why| format!("(v) {why}"))
        .and_then(|()| an_update_over_its_ir18_version(&frozen.upgraded).map_err(|why| format!("(iv) {why}")));
    let answers = frozen.answers;
    if answers.is_empty() {
        return Ending::failed(String::new(), "nothing tested: the freeze holds no delivery".to_owned());
    }
    let hooked = match hooked_place(&frozen.upgraded) {
        Ok(place) => place,
        Err(why) => return Ending::failed(String::new(), why),
    };
    let mut run = match Run::start_upgraded(seed, frozen.upgraded) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    if let Err(why) = read {
        let failure = failed(&run, why);
        return run.ended(Some(failure));
    }
    let failure = each_delivery_answered_as_at_ir18(&mut run, answers)
        .and_then(|unanswered| {
            each_counter_starts_a_record(&mut run)?;
            no_app_failed(&mut run)?;
            quiet::settle(&mut run)?;
            let still = each_delivery_answered_as_at_ir18(&mut run, unanswered)?;
            match still.first() {
                Some((url, ..)) => Err(failed(
                    &run,
                    format!("the delivery to {url} was told no answer after the quiet"),
                )),
                None => nothing_moved_by_a_delivery(&run, hooked),
            }
        })
        .err();
    run.ended(failure)
}

/// The freeze's lines, read.
fn read_the_freeze(text: &str) -> Result<Frozen, String> {
    let (mut objects, mut journaled, mut made, mut answers) = (vec![], vec![], vec![], vec![]);
    for (at, line) in text.lines().enumerate() {
        let words: Vec<&str> = line.split(' ').collect();
        let read = match words.as_slice() {
            ["object", key, value] => hex_text(key).zip(hex(value)).map(|one| objects.push(one)),
            ["journal", _, place, bundle, name, file] => hex_text(place)
                .zip(hex_text(name))
                .zip(hex_text(file))
                .map(|((place, name), file)| journaled.push((place, (*bundle).to_owned(), name, file))),
            ["answer", url, how, status, body] => status
                .parse()
                .ok()
                .zip(hex(body))
                .map(|(status, body)| answers.push(((*url).to_owned(), *how == "signed", status, body))),
            ["place", ..] => Some(()),
            ["made", ..] => made_of(line).map(|one| made.push(one)),
            _ => None,
        };
        if read.is_none() {
            return Err(format!("its line {} is no line it holds", at + 1));
        }
    }
    let upgraded = Upgraded {
        identity: FROZEN_SEED,
        objects,
        journaled,
        made,
    };
    Ok(Frozen { upgraded, answers })
}

/// A `made` line: the tenant's id, its apps by their places, as `[(0, "<id>"), …]`, and its person, as `Some("<id>")` or
/// `None`.
fn made_of(line: &str) -> Option<MadeBefore> {
    let (tenant, rest) = line.strip_prefix("made ")?.split_once(' ')?;
    let (listed, person) = rest.strip_prefix('[')?.split_once("] ")?;
    let mut apps = vec![];
    for one in listed.split("), (") {
        let (at, id) = one.trim_start_matches('(').trim_end_matches(')').split_once(", ")?;
        apps.push((at.parse().ok()?, id.strip_prefix('"')?.strip_suffix('"')?.to_owned()));
    }
    let person = match person {
        "None" => None,
        some => Some(some.strip_prefix("Some(\"")?.strip_suffix("\")")?.to_owned()),
    };
    Some((tenant.to_owned(), apps, person))
}

fn hex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(text.get(at..at + 2)?, 16).ok())
        .collect()
}

fn hex_text(text: &str) -> Option<String> {
    String::from_utf8(hex(text)?).ok()
}

/// Each app the freeze's setup made, by its place in its tenant and its tenant's place among those made.
fn places(upgraded: &Upgraded) -> Result<Vec<(usize, Place)>, String> {
    let id = |text: &str| u128::from_str_radix(text, 16).map_err(|_| format!("a made id is no hex: {text}"));
    let mut places = vec![];
    for (tenant, apps, _) in &upgraded.made {
        for (at, app) in apps {
            places.push((
                *at,
                Place {
                    tenant: id(tenant)?,
                    app: id(app)?,
                },
            ));
        }
    }
    Ok(places)
}

fn hooked_place(upgraded: &Upgraded) -> Result<Place, String> {
    places(upgraded)?
        .into_iter()
        .find(|(at, _)| *at == HOOKED_AT)
        .map(|(_, place)| place)
        .ok_or_else(|| "the freeze made no hooked app".to_owned())
}

/// The app today's loader makes of these files, the first its spec as IR 18's skin wrote it, said in IR 19's words.
fn loaded_from(files: &[(&str, &str)]) -> Result<App, String> {
    let ((path, spec), sources) = files.split_first().ok_or_else(|| "an app of no files".to_owned())?;
    let text = as_said_at_19(spec)?;
    let written = generate_marked_part(&text).map_err(|why| format!("the generator refused {path}: {why:?}"))?;
    let mut bundle = vec![BundleFile {
        path: (*path).to_owned(),
        text: written,
    }];
    bundle.extend(sources.iter().map(|(source, text)| BundleFile {
        path: (*source).to_owned(),
        text: (*text).to_owned(),
    }));
    let ceilings = Ceilings {
        destination_deadline: DESTINATION_DEADLINE_CEILING.value(),
    };
    let admitted = load(&bundle, &ceilings).map_err(|why| format!("the one loader refused {path}: {why:?}"))?;
    Ok(admitted.ir)
}

/// A spec written in IR 18's Quint skin, said in IR 19's, as `temper_ir::encoding::before` reads what IR 18 stored: a
/// key handle `KeyDoor({ name: N, place: P })` is `KeyDoor({ name: N })`, a route whose key's place was
/// `InHeader(H)` reads `header: H` after its `key: N,`, and a destination's `reach:` line is followed by no middleware,
/// no params and no keys. Each frozen text writes a key handle on one line and a route's key on a line of its own.
fn as_said_at_19(spec: &str) -> Result<String, String> {
    let mut headers: Vec<(String, String)> = vec![];
    let mut said = String::new();
    for line in spec.lines() {
        let trimmed = line.trim_start();
        let indent = line.get(..line.len() - trimmed.len()).unwrap_or_default();
        if let Some(rest) = trimmed.strip_prefix("KeyDoor({ name: \"") {
            let (name, place) = rest
                .split_once("\", place: ")
                .ok_or_else(|| format!("a key handle IR 18's skin did not write: {trimmed}"))?;
            if let Some(header) = place.strip_prefix("InHeader(\"").and_then(|rest| rest.split_once('"')) {
                headers.push((name.to_owned(), header.0.to_owned()));
            }
            said.push_str(&format!("{indent}KeyDoor({{ name: \"{name}\" }}),\n"));
            continue;
        }
        said.push_str(line);
        said.push('\n');
        if let Some(key) = trimmed
            .strip_prefix("key: \"")
            .and_then(|rest| rest.strip_suffix("\","))
        {
            let (_, header) = headers
                .iter()
                .find(|(name, _)| name == key)
                .ok_or_else(|| format!("a route's key {key} has no header before it"))?;
            said.push_str(&format!("{indent}header: \"{header}\",\n"));
        }
        if trimmed.starts_with("reach: ") {
            said.push_str(&format!("{indent}middleware: None, params: [], keys: [],\n"));
        }
    }
    Ok(said)
}

/// The verdict admission at IR 18 journaled on each app the freeze's setup made: its place, its bundle and the record.
fn frozen_verdicts(upgraded: &Upgraded) -> Result<Vec<(usize, VerdictRecord)>, String> {
    let mut verdicts = vec![];
    for (at, place) in places(upgraded)? {
        let named = format!("t{:032x}-a{:032x}-", place.tenant, place.app);
        let Some((_, bundle, _, text)) = upgraded
            .journaled
            .iter()
            .find(|(journaled, _, name, _)| *journaled == named && name.ends_with(".verdict"))
        else {
            return Err(format!("no verdict was journaled for {named}"));
        };
        let record = VerdictRecord::read(text).ok_or_else(|| format!("{named}'s verdict on {bundle} is no record"))?;
        verdicts.push((at, record));
    }
    Ok(verdicts)
}

/// (v): each bundle a frozen verdict stores reads, through the kernel's one reader of what it serves, as the app
/// today's loader makes of its text.
fn each_bundle_reads_as_its_text(upgraded: &Upgraded) -> Result<(), String> {
    let mut read = 0;
    for (at, record) in frozen_verdicts(upgraded)? {
        let Some((_, name, files)) = INSTALLED.iter().find(|(place, ..)| *place == at) else {
            return Err(format!(
                "the freeze made an app at place {at}, which this does not know"
            ));
        };
        let stored = record
            .stored
            .as_ref()
            .ok_or_else(|| format!("the {name}'s IR 18 verdict on {} stores no IR", record.key.bundle))?;
        let table = table_of_stored(stored).map_err(|why| {
            format!(
                "the {name}'s bundle {}, stored at IR {}, does not read: {why:?}",
                record.key.bundle,
                version_of(stored)
            )
        })?;
        let today = loaded_from(files)?;
        if *table.app() != today {
            return Err(format!(
                "the {name}'s bundle {}, stored at IR {}, reads as an app other than today's loader makes of its text",
                record.key.bundle,
                version_of(stored)
            ));
        }
        read += 1;
    }
    if read == 0 {
        return Err("nothing tested: the freeze holds no verdict".to_owned());
    }
    Ok(())
}

/// The IR version stored bytes say they are written at: their first eight bytes, as the encoding writes a count.
fn version_of(stored: &[u8]) -> String {
    stored
        .get(..8)
        .and_then(|first| first.try_into().ok())
        .map_or_else(|| "none".to_owned(), |first| u64::from_be_bytes(first).to_string())
}

/// (iv): the first tenant's counter's next version, over the version IR 18 admitted, as its author proposes it: its
/// text, a `parent` file naming that version's hash, and that version's files under `parent/`. It goes through to the
/// rules' step. The same proposal naming those files' hash under a version two back, which no release now reads, is
/// refused as not over the version it names, and so is one whose files under `parent/` are not the version it names.
fn an_update_over_its_ir18_version(upgraded: &Upgraded) -> Result<(), String> {
    let Some((_, first)) = frozen_verdicts(upgraded)?.into_iter().find(|(at, _)| *at == 0) else {
        return Err("nothing tested: the freeze made no counter".to_owned());
    };
    let counter = apps::counter()?;
    let parent = first.key.bundle.clone();
    let over = |parent: &str, replaced: &str| over_this(&counter.written, parent, replaced);
    match over(&parent, &counter.written)? {
        Some(why) if why.contains("no solver was named") => {}
        other => {
            return Err(format!(
                "the counter's next version over its IR 18 version {parent} stopped at {other:?}, not at the rules' \
                 step with no solver named"
            ));
        }
    }
    let replaced = bundle_of_files(&[BundleFile {
        path: "counter.qnt".to_owned(),
        text: counter.written.clone(),
    }]);
    let two_back = IrVersion(IR_VERSION.0 - 2);
    let at_two_back = sha256(bytes_under(two_back, &replaced).as_slice()).hex();
    let other_files = format!("// Not the version it names.\n{}", counter.written);
    for (what, parent, replaced) in [
        (
            format!("named at IR {}", two_back.0),
            at_two_back.as_str(),
            counter.written.as_str(),
        ),
        (
            "given files that are not it".to_owned(),
            parent.as_str(),
            other_files.as_str(),
        ),
    ] {
        match over(parent, replaced)? {
            Some(why) if why.contains("hash to") => {}
            other => {
                return Err(format!(
                    "the counter's next version over a version {what} stopped at {other:?}, not refused as over no \
                     version it names"
                ));
            }
        }
    }
    Ok(())
}

/// Where admission, with no solver named, stops a next version of this text over the version `parent` names, given
/// `replaced` as that version's text.
fn over_this(text: &str, parent: &str, replaced: &str) -> Result<Option<String>, String> {
    let next = generate_marked_part(&format!("// Its next version.\n{text}"))
        .map_err(|why| format!("the generator refused the counter's next version: {why:?}"))?;
    let files = [
        BundleFile {
            path: "counter.qnt".to_owned(),
            text: next,
        },
        BundleFile {
            path: PARENT.to_owned(),
            text: parent.to_owned(),
        },
        BundleFile {
            path: format!("{REPLACED}counter.qnt"),
            text: replaced.to_owned(),
        },
    ];
    Ok(verdict_on(&bundle_of_files(&files), vec![]).refused_at)
}

/// (iii): each delivery the freeze holds is answered what IR 18 answered it, or, while the faults keep every node from
/// answering it, handed back to be asked again once they stop.
fn each_delivery_answered_as_at_ir18(run: &mut Run, answers: Vec<Delivery>) -> Result<Vec<Delivery>, Failure> {
    let mut unanswered = vec![];
    for delivery in answers {
        let (url, signed, status, body) = &delivery;
        let mut headers = vec![("content-type".to_owned(), "application/json".to_owned())];
        if *signed {
            headers.push(("x-signature".to_owned(), SIGNATURE.to_owned()));
        }
        let request = ApiRequest {
            method: "POST".to_owned(),
            path: url.clone(),
            headers,
            body: DELIVERED.as_bytes().to_vec(),
        };
        let said = until_told(run, &|_| request.clone())?;
        let how = if *signed { "signed" } else { "unsigned" };
        match said {
            Some(said) if said.status == *status && said.body == *body => {}
            None => unanswered.push(delivery),
            Some(said) if front::unavailable(&said) => unanswered.push(delivery),
            said => {
                return Err(failed(
                    run,
                    format!(
                        "the {how} delivery to {url} was answered {:?} where IR 18 answered {status} {}",
                        said.map(|said| (said.status, String::from_utf8_lossy(&said.body).into_owned())),
                        String::from_utf8_lossy(body)
                    ),
                ));
            }
        }
    }
    Ok(unanswered)
}

/// A request at the fronts, asked again a lease later while it is told 503 or nothing, at most `ASKS` times: its last
/// answer.
fn until_told(run: &mut Run, request: &dyn Fn(u64) -> ApiRequest) -> Result<Option<ApiAnswer>, Failure> {
    let mut said = None;
    for at in 0..ASKS {
        if at > 0 {
            let (every, lease_ms) = (run.swarm.nodes.clone(), run.sim.lease_ms());
            run.sim.pass(lease_ms, &every, &mut run.judge)?;
        }
        let now = request(0);
        said = run.at_a_front(To::Any, None, Box::new(move |_| now.clone()))?;
        if said.as_ref().is_some_and(|answer| !front::unavailable(answer)) {
            break;
        }
    }
    Ok(said)
}

/// (i): every tenant's counter is asked to start a record of its own, whatever the faults make of it.
fn each_counter_starts_a_record(run: &mut Run) -> Result<(), Failure> {
    let counters: Vec<Place> = run.places.iter().filter_map(|tenant| tenant.counter).collect();
    if counters.is_empty() {
        return Err(failed(run, "nothing tested: no tenant has a counter".to_owned()));
    }
    for (at, place) in counters.into_iter().enumerate() {
        let id = format!("after-the-upgrade-{at}");
        let start = apps::a_move(
            place,
            ("Counter", &id),
            ("start", vec![("from_count".to_owned(), apps::int(0))]),
            apps::caller(place.tenant, CallerKind::Person),
            &format!("{id}-start"),
        )
        .map_err(|why| failed(run, why))?;
        run.wrote(&start.actor, (place, "Counter", &id));
        run.ask(To::Any, &start)?;
    }
    Ok(())
}

/// (ii): the platform's read of each upgraded app's status names no actor and no app failed for a reason no fault
/// explains.
fn no_app_failed(run: &mut Run) -> Result<(), Failure> {
    let ids: Vec<String> = run
        .made
        .iter()
        .flat_map(|made| made.apps.iter().map(|(_, id)| id.clone()))
        .collect();
    for id in ids {
        let (platform, path) = (run.platform.clone(), format!("/status/{id}"));
        let signed = move |now_ms: u64| {
            let credential = platform.signed(&Claims::of("platform", "operator", now_ms));
            front::request("GET", &path, "", Some(&credential), "")
        };
        let Some(read) = until_told(run, &signed)? else {
            continue;
        };
        if !front::done(&read) {
            continue;
        }
        let body = String::from_utf8_lossy(&read.body).into_owned();
        let failed_for = reasons(&body);
        if let Some(why) = failed_for.iter().find(|why| !FAULT_REASONS.contains(&why.as_str())) {
            return Err(failed(
                run,
                format!("app {id}'s status names a failure no fault explains, {why}: {body}"),
            ));
        }
    }
    Ok(())
}

/// Every `reason` a status's JSON names: an app's state's and each failed actor's.
fn reasons(body: &str) -> Vec<String> {
    body.split(r#""reason":""#)
        .skip(1)
        .filter_map(|rest| rest.split_once('"').map(|(why, _)| why.to_owned()))
        .collect()
}

/// By the run's end the bucket holds no record of the hooked app: no delivery moved one.
fn nothing_moved_by_a_delivery(run: &Run, hooked: Place) -> Result<(), Failure> {
    let records = format!("actors/{}", hooked.actor("Counter-"));
    match run
        .sim
        .stored_objects()
        .into_iter()
        .find(|(key, _)| key.starts_with(&records))
    {
        Some((key, _)) => Err(failed(
            run,
            format!("the hooked app holds a record no one but a delivery asked for: {key}"),
        )),
        None => Ok(()),
    }
}

fn failed(run: &Run, message: String) -> Failure {
    let world = run.sim.world();
    Failure {
        seed: run.swarm.seed,
        transition: world.transition(),
        message,
        trace: run.sim.trace_hash(),
    }
}
