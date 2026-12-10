//! A cluster the release before ran, upgraded in place, serves the apps it served (S-EVOLVE-04: kernel, IR and verifier
//! releases are versioned and rollback-safe). First W-ir17-upgrade-red (Sesh and Rita, hub chat, 22 Nov 2026), on IR 17;
//! since IR 21 (t-v2-door-middleware, decision 224), on IR 20, as the release before is always the one this holds.
//!
//! `ir20/ir20.freeze` is what a run of seed 0 left at 8bbb3e189, a scratch build over 43f872781, the last build at
//! IR 20, made by that build's own storm setup with the seed's faults held (`Run::start_set_up_before_the_faults`), the
//! suite's apps and two more, the guarded counter and `ir20/hooked.qnt` (a counter with a signed route, whose header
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
//! - (v) before any node boots, each bundle the freeze's verdicts store at IR 20 reads, through the kernel's one reader
//!   of what it serves (`temper_kernel::served::table_of_stored`), as exactly the app today's loader makes of that
//!   app's frozen text (`as_said_at_21`). IR 21 replaced built-in inbound route verifiers (`VerifierKind`) with
//!   verifying WASM middleware (`ModuleForm::Verifying`), so an IR 20 route decodes fail-closed with no middleware,
//!   no params and no keys (Option A, a Forum post). Nothing else of an app is read differently from one
//!   release to the next, which this holds on every frozen bundle;
//! - (iv) an update of the first tenant's counter over its IR 20 version goes through admission's parse step and its
//!   check of the version it replaces, to the rules' step, which stops with no solver named (`gate::verdict_on`), and
//!   so does the same update over that version's files hashed at a version two back, as a pointer still names a version
//!   admitted two bumps back once temper-stores wrote its app again (t-v2-ir-bump-keeps-stores-readable); over those
//!   files hashed at a version no release has written yet, or over files that are not that version, it is refused as over
//!   no version it names;
//! - (vi) before any node boots, temper-stores writes each verdict the freeze journaled again with its app at this
//!   release's IR version and no other line changed, and it is still the verdict a node serves its bundle under, which
//!   reads as the app it read as before; a second run writes nothing; and a verdict whose app is stored at a version two
//!   back is one temper-stores says a node does not read, and leaves as it was (t-v2-ir-bump-keeps-stores-readable);
//! - (iii) under the seed's faults, each of the four deliveries is answered what IR 20 answered, its status and its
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
use temper_ir::encoding::{IR_VERSION, IrVersion, StoredUnread, bytes_under};
use temper_ir::hash::sha256;
use temper_ir::kinds::App;
use temper_ir::kinds::integration::{Integration, Verifier};
use temper_ir::kinds::principal::CallerKind;
use temper_ir::limits::DESTINATION_DEADLINE_CEILING;
use temper_ir::sorted::SortedMap;
use temper_ir::verdict_record::{THIS_RELEASE, VerdictRecord};
use temper_kernel::admitted::{serving_verdict, verdicts_among};
use temper_kernel::served::table_of_stored;
use temper_sim::Failure;
use temper_stores::{Why, restored_text, unread};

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

/// What the cluster at IR 20 left (the module's head says how it was made).
const FREEZE: &str = include_str!("ir20/ir20.freeze");
/// The hooked app's text as 8bbb3e189's admission was given it.
const HOOKED: &str = include_str!("ir20/hooked.qnt");
/// Stand-in verifying module source used only while parsing IR 20 RouteDoor specs into IR 21 (removed immediately after).
const LEGACY_STUB: &str = "pub fn call(input: Input) -> (answer: Option<Answer>) { Some(Answer::Refused) }";
const LEGACY_STUB_HASH: &str = "dce098755b4b09bddbe78cf2b0dd467fba42a3af436bf20a756c09042e9befb6";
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
/// the freeze added, each with the files it was made of at the freeze's build (`ir20/`, as 8bbb3e189 held them). A
/// bundle is judged against its own text, so a later change to a suite app's text leaves what the freeze stored as it was.
const INSTALLED: &[Installed] = &[
    (0, "counter", &[("counter.qnt", include_str!("ir20/counter.qnt"))]),
    (1, "relay", &[("relay.qnt", include_str!("ir20/relay.qnt"))]),
    (
        2,
        "pager",
        &[
            ("pager.qnt", include_str!("ir20/pager.qnt")),
            ("pager.rs", include_str!("ir20/pager.rs")),
        ],
    ),
    (3, "waits", &[("waits.qnt", include_str!("ir20/waits.qnt"))]),
    (
        4,
        "keyed",
        &[
            ("keyed.qnt", include_str!("ir20/keyed.qnt")),
            ("keyed.rs", include_str!("ir20/keyed.rs")),
            ("bearer.rs", include_str!("ir20/bearer.rs")),
        ],
    ),
    (5, "teller", &[("teller.qnt", include_str!("ir20/teller.qnt"))]),
    (6, "guarded", &[("guarded.qnt", include_str!("ir20/guarded.qnt"))]),
    (7, "hooked", &[("hooked.qnt", HOOKED)]),
];
/// The hooked app's place.
const HOOKED_AT: usize = 7;

/// What the freeze holds, read.
struct Frozen {
    upgraded: Upgraded,
    answers: Vec<Delivery>,
}

/// A delivery's URL, whether it was signed, and what IR 19 answered it: its status and its body.
type Delivery = (String, bool, u16, Vec<u8>);

fn a_cluster_upgraded_from_the_release_before_serves_its_apps(seed: u64) -> Ending {
    let frozen = match read_the_freeze(FREEZE) {
        Ok(frozen) => frozen,
        Err(why) => return Ending::failed(String::new(), format!("the freeze does not read: {why}")),
    };
    // Read before any node boots, and told once the run is up, so a failure here names the run's trace as any other.
    let read = each_bundle_reads_as_its_text(&frozen.upgraded)
        .map_err(|why| format!("(v) {why}"))
        .and_then(|()| an_update_over_its_ir20_version(&frozen.upgraded).map_err(|why| format!("(iv) {why}")))
        .and_then(|()| each_verdict_restored(&frozen.upgraded).map_err(|why| format!("(vi) {why}")));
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
    let failure = each_delivery_answered_as_at_ir20(&mut run, answers)
        .and_then(|unanswered| {
            each_counter_starts_a_record(&mut run)?;
            no_app_failed(&mut run)?;
            quiet::settle(&mut run)?;
            let still = each_delivery_answered_as_at_ir20(&mut run, unanswered)?;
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

/// The app today's loader makes of these files, the first its spec as IR 20's skin wrote it, said in IR 21's words
/// (`as_said_at_21`). For IR 20 specs that declare `RouteDoor`s, each route's decoded verifier is fail-closed
/// (`middleware: None, params: empty, keys: empty`), matching `temper_ir::encoding::before`.
fn loaded_from(files: &[(&str, &str)]) -> Result<App, String> {
    let ((path, spec), sources) = files.split_first().ok_or_else(|| "an app of no files".to_owned())?;
    let (rewritten, had_routes) = as_said_at_21(spec);
    let written = generate_marked_part(&rewritten).map_err(|why| format!("the generator refused {path}: {why:?}"))?;
    let mut bundle = vec![BundleFile {
        path: (*path).to_owned(),
        text: written,
    }];
    bundle.extend(sources.iter().map(|(source, text)| BundleFile {
        path: (*source).to_owned(),
        text: (*text).to_owned(),
    }));
    if had_routes {
        bundle.push(BundleFile {
            path: "legacy_v.rs".to_owned(),
            text: LEGACY_STUB.to_owned(),
        });
    }
    let ceilings = Ceilings {
        destination_deadline: DESTINATION_DEADLINE_CEILING.value(),
    };
    let mut app = load(&bundle, &ceilings)
        .map_err(|why| format!("the one loader refused {path}: {why:?}"))?
        .ir;
    if had_routes {
        app.module_contracts.retain(|c| c.name.as_str() != "legacy_v");
        for integration in &mut app.integrations {
            if let Integration::Route(route) = integration {
                route.verifier = Verifier {
                    middleware: None,
                    params: SortedMap::new(),
                    keys: Vec::new(),
                };
            }
        }
    }
    Ok(app)
}

/// Rewrites IR 20 `RouteDoor` fields (`verifier`, `key`, `header`) to IR 21's stand-in `legacy_v` verifying module
/// so today's loader can parse every other field of the frozen IR 20 spec verbatim.
fn as_said_at_21(spec: &str) -> (String, bool) {
    if !spec.contains("RouteDoor(") {
        return (spec.to_owned(), false);
    }
    let mut said = String::new();
    for line in spec.lines() {
        let trimmed = line.trim_start();
        let indent = &line[..line.len().saturating_sub(trimmed.len())];
        if trimmed.starts_with("verifier: ") {
            said.push_str(&format!("{indent}middleware: \"legacy_v\", params: [], keys: [],\n"));
            continue;
        }
        if trimmed.starts_with("key: ") || trimmed.starts_with("header: ") {
            continue;
        }
        said.push_str(line);
        said.push('\n');
    }
    let decl = format!(
        "  pure val modules: List[ModuleDecl] = [{{ name: \"legacy_v\", source_hash: \"{LEGACY_STUB_HASH}\", \
         form: VerifyingModule, input: \"\", answer: \"\", constraints: [] }}]\n"
    );
    if let Some(pos) = said.rfind('}') {
        said.insert_str(pos, &decl);
    }
    (said, true)
}

/// The verdict admission at IR 19 journaled on each app the freeze's setup made: its place, its bundle and the record.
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
            .ok_or_else(|| format!("the {name}'s IR 19 verdict on {} stores no IR", record.key.bundle))?;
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

/// (iv): the first tenant's counter's next version, over the version IR 20 admitted, as its author proposes it: its
/// text, a `parent` file naming that version's hash, and that version's files under `parent/`. It goes through to the
/// rules' step, and so does the same proposal naming those files' hash under a version two back, which a pointer names
/// after two bumps. One naming their hash under a version no release has written yet is refused as not over the version
/// it names, and so is one whose files under `parent/` are not the version it names.
fn an_update_over_its_ir20_version(upgraded: &Upgraded) -> Result<(), String> {
    let Some((_, first)) = frozen_verdicts(upgraded)?.into_iter().find(|(at, _)| *at == 0) else {
        return Err("nothing tested: the freeze made no counter".to_owned());
    };
    let counter = apps::counter()?;
    let parent = first.key.bundle.clone();
    let over = |parent: &str, replaced: &str| over_this(&counter.written, parent, replaced);
    let replaced = bundle_of_files(&[BundleFile {
        path: "counter.qnt".to_owned(),
        text: counter.written.clone(),
    }]);
    let hashed_at = |version: u64| sha256(bytes_under(IrVersion(version), &replaced).as_slice()).hex();
    let two_back = IR_VERSION.0 - 2;
    let at_two_back = (format!("its IR 20 version named at IR {two_back}"), hashed_at(two_back));
    for (what, parent) in [("its IR 20 version".to_owned(), parent.clone()), at_two_back] {
        match over(&parent, &counter.written)? {
            Some(why) if why.contains("no solver was named") => {}
            other => {
                return Err(format!(
                    "the counter's next version over {what}, {parent}, stopped at {other:?}, not at the rules' step \
                     with no solver named"
                ));
            }
        }
    }
    let unwritten = IR_VERSION.0 + 1;
    let at_unwritten = hashed_at(unwritten);
    let other_files = format!("// Not the version it names.\n{}", counter.written);
    for (what, parent, replaced) in [
        (
            format!("named at IR {unwritten}, which no release has written"),
            at_unwritten.as_str(),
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

/// (vi): temper-stores over each verdict the freeze journaled, as a put runs it on a node before a release that moves
/// the IR version on.
fn each_verdict_restored(upgraded: &Upgraded) -> Result<(), String> {
    let mut written = 0;
    let verdicts = upgraded
        .journaled
        .iter()
        .filter(|(.., name, _)| name.ends_with(".verdict"));
    for (_, bundle, name, text) in verdicts {
        let was = VerdictRecord::read(text).ok_or_else(|| format!("{bundle}'s {name} is no record"))?;
        let Some(stored) = &was.stored else {
            continue;
        };
        let at = version_of(stored);
        let before = table_of_stored(stored).map_err(|why| format!("{bundle}'s {name} does not read: {why:?}"))?;
        let restored = match restored_text(text) {
            Ok(Some(restored)) => restored,
            other => {
                return Err(format!(
                    "{bundle}'s {name}, stored at IR {at}, was not written again: {other:?}"
                ));
            }
        };
        let changed = text.lines().zip(restored.lines()).filter(|(was, now)| was != now);
        let changed: Vec<(&str, &str)> = changed.collect();
        let one_line = changed.len() == 1 && changed.iter().all(|(was, _)| was.starts_with("stored "));
        if text.lines().count() != restored.lines().count() || !one_line {
            return Err(format!(
                "{bundle}'s {name}, written again, changed in more than its stored app's line"
            ));
        }
        let files = [(name.clone(), restored.clone())];
        let served = serving_verdict(bundle, &THIS_RELEASE, verdicts_among(bundle, &files))
            .and_then(|record| record.stored)
            .ok_or_else(|| format!("{bundle}'s {name}, written again, is no verdict a node serves the bundle under"))?;
        let now = table_of_stored(&served)
            .map_err(|why| format!("{bundle}'s {name}, written again, does not read: {why:?}"))?;
        if version_of(&served) != IR_VERSION.0.to_string() || now.app() != before.app() {
            return Err(format!(
                "{bundle}'s {name}, written again from IR {at}, stores at IR {} an app {} the one it stored",
                version_of(&served),
                if now.app() == before.app() {
                    "that is"
                } else {
                    "other than"
                }
            ));
        }
        if !matches!(restored_text(&restored), Ok(None)) {
            return Err(format!("a second run over {bundle}'s {name} writes it again"));
        }
        let two_back = IR_VERSION.0 - 2;
        let mut aged = was.clone();
        aged.stored = Some([&two_back.to_be_bytes()[..], stored.get(8..).unwrap_or_default()].concat());
        let aged = aged
            .text()
            .map_err(|why| format!("{bundle}'s {name} has no text: {why:?}"))?;
        let named = matches!(unread(&aged), Some(Why::Unread(StoredUnread::Version(version))) if version == two_back);
        if !named || !matches!(restored_text(&aged), Err(Why::Unread(StoredUnread::Version(_)))) {
            return Err(format!(
                "{bundle}'s {name}, stored at IR {two_back}, is not one temper-stores says a node does not read and leaves"
            ));
        }
        written += 1;
    }
    if written == 0 {
        return Err("nothing tested: the freeze journaled no verdict that stores an app".to_owned());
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

/// (iii): each delivery the freeze holds is answered what IR 20 answered it, or, while the faults keep every node from
/// answering it, handed back to be asked again once they stop.
fn each_delivery_answered_as_at_ir20(run: &mut Run, answers: Vec<Delivery>) -> Result<Vec<Delivery>, Failure> {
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
                        "the {how} delivery to {url} was answered {:?} where IR 19 answered {status} {}",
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
