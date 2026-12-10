//! The apps a storm loads, each through production's one loader as an author's file is: the counter
//! checks/admission-binary runs through admission (a keyed write on one record, `bump`, among its moves, and a rule),
//! the suite's own relay (relay.qnt: a message to the record its input names), its pager (pager.qnt: a move that asks
//! a calling module's run, pager.rs, of two egress calls), and the waits of checks/49-status-timers (a timer declared on
//! a status, which the step arms and cancels, decision 191 (p) item 4), and the teller (teller.qnt: moves that each ask
//! one plain outside effect, S-WORK-07, S-DOOR-12). Each of a storm's tenants installs one of each
//! through the front, under the verdict the production admission program journals on it, which is held beside it
//! (`counter.verdict`, `relay.verdict`, `pager.verdict`, `waits.verdict`), with what admission compiled of each module
//! it names (`pager.artefact`, hex as admission writes it), and which checks/85-suite-verdicts-are-admissions holds to
//! what admission journals now, as production reads it, so no solver and no compiler runs in a storm. A node reads a bundle it was not started with,
//! and its modules, from what admission journaled for that app, as temper-serve's program reads its store. The ledger
//! (ledger.qnt), whose policy turns on a role and a state, loads the same way, for inv_policy's table and for the
//! tenants and sign-in storm, which installs one in each tenant and gives and takes its clerk role. A written schedule may install one more the same way, a guarded counter (guarded.qnt: a
//! counter whose stop takes a role, so its policy reads a grant, its verdict `guarded.verdict`), which the storm's own
//! mix never asks of.
use std::cell::RefCell;

use temper_api::FindsBundles;
use temper_check::gate::{bundle_hash, bundle_of_files};
use temper_check::loader::{BundleFile, PARENT, generate_marked_part, load};
use temper_check::loader_checks::Ceilings;
use temper_ir::encoding::value_to_ir_bytes;
use temper_ir::kinds::App;
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::limits::{DESTINATION_DEADLINE_CEILING, DepthLeft, RECURSION};
use temper_ir::values::{Int, Name, OpaqueId, Value};
use temper_ir::verdict_record::{THIS_RELEASE, VerdictRecord};
use temper_kernel::admitted::{serving_verdict, verdicts_among};
use temper_kernel::claims::actor_name;
use temper_kernel::commit::MoveRequest;
use temper_kernel::control::CONTROL_ACTOR;
use temper_kernel::scope::{AppScope, ScopeHandle};
use temper_sim::{BesideABundle, Request};

/// The counter's text, as its author's file has it, its marked part left for the generator.
const COUNTER: &str = include_str!("../../../checks/admission-binary/app.qnt");
/// What the production admission program journals on the counter's bundle.
const COUNTER_VERDICT: &str = include_str!("counter.verdict");
/// The relay's text.
const RELAY: &str = include_str!("relay.qnt");
/// What the production admission program journals on the relay's bundle.
const RELAY_VERDICT: &str = include_str!("relay.verdict");
/// The pager's text.
const PAGER: &str = include_str!("pager.qnt");
/// The pager's calling module, as its author wrote it.
const PAGER_SOURCE: &str = include_str!("pager.rs");
/// What the production admission program journals on the pager's bundle.
const PAGER_VERDICT: &str = include_str!("pager.verdict");
/// What admission compiled of the pager's module, as it writes it beside that verdict.
const PAGER_ARTEFACT: &str = include_str!("pager.artefact");
/// The keyed app's text: a calling module that calls its one destination twice naming no key, and the signing module
/// that destination names, which signs each call at send time with the destination's one key (S-DOOR-10).
const KEYED: &str = include_str!("keyed.qnt");
/// The keyed app's calling module's source.
const KEYED_SOURCE: &str = include_str!("keyed.rs");
/// The keyed app's signing module's source.
const BEARER_SOURCE: &str = include_str!("bearer.rs");
/// What admission journals on the keyed app.
const KEYED_VERDICT: &str = include_str!("keyed.verdict");
/// What admission compiles of the keyed app's calling module.
const KEYED_ARTEFACT: &str = include_str!("keyed.artefact");
/// What admission compiles of the keyed app's signing module.
const BEARER_ARTEFACT: &str = include_str!("bearer.artefact");
/// The teller's text: moves that each ask one plain outside effect of one of five destinations, each declaring what a
/// destination may of its target (S-WORK-07, S-DOOR-12).
const TELLER: &str = include_str!("teller.qnt");
/// What the production admission program journals on the teller's bundle.
const TELLER_VERDICT: &str = include_str!("teller.verdict");
/// The ledger's text.
const LEDGER: &str = include_str!("ledger.qnt");
/// What the production admission program journals on the ledger's bundle.
const LEDGER_VERDICT: &str = include_str!("ledger.verdict");
/// The guarded counter's text.
const GUARDED: &str = include_str!("guarded.qnt");
/// What the production admission program journals on the guarded counter's bundle.
const GUARDED_VERDICT: &str = include_str!("guarded.verdict");
/// The waits' text: the authored part of checks/status-timers/waits.qnt, its marked part left for the generator as
/// relay.qnt's is, which checks/49-status-timers holds byte for byte to that file's.
const WAITS: &str = include_str!("waits.qnt");
/// What the production admission program journals on the waits' bundle.
const WAITS_VERDICT: &str = include_str!("waits.verdict");
/// Waits that hold notes, child records in each wait's own actor (scenarios/lists' in_parts.rs), loaded under the waits'
/// verdict as an edited waits app is ([`pens`]).
const PENS: &str = include_str!("pens.qnt");
/// The first version of a person's own app (scenarios/lists/evolved_module.rs): the counter, whose people may also
/// propose and deploy.
const HELD_FIRST: &str = include_str!("held-first.qnt");
/// What the production admission program journals on the first version's bundle.
const HELD_FIRST_VERDICT: &str = include_str!("held-first.verdict");
/// A tower and its four bells, each arming the same timer on itself (scenarios/simulate, S-WORK-01).
const BELFRY: &str = include_str!("belfry.qnt");
/// What the production admission program journals on the belfry's bundle.
const BELFRY_VERDICT: &str = include_str!("belfry.verdict");
/// The cards a V1 app's records come in as through its import action (scenarios/migrate, S-EVOLVE-05).
const CARRIED: &str = include_str!("carried.qnt");
/// What the production admission program journals on the cards' bundle.
const CARRIED_VERDICT: &str = include_str!("carried.verdict");
/// What the production admission program journals on the pager as the second version of a person's own app whose
/// first is held-first.qnt, given that one's files (scenarios/lists/evolved_module.rs).
const PAGER_OVER_HELD_VERDICT: &str = include_str!("pager-over-held.verdict");
/// The filer's text, whose docs and notes are filed by an upload (scenarios/files/upload.rs), and what admission journals
/// on it.
const FILER: &str = include_str!("filer.qnt");
const FILER_VERDICT: &str = include_str!("filer.verdict");

/// An app a storm can install, as the one loader made it, with what admission journals on it.
pub struct Loaded {
    pub app: App,
    /// The hash of the bundle it is served under, as production hashes a bundle's bytes.
    pub hash: String,
    /// The bundle's bytes as its author proposes them: its text, its marked part written.
    pub written: String,
    /// The file admission journals on this bundle: its name, as the record's key names it, and its text.
    pub journaled: (String, String),
    /// What admission compiled of each module the record names, beside it: the file's name (`<hash>.artefact`, by the
    /// record's `module` line) and its text.
    pub artefacts: Vec<(String, String)>,
}

/// The counter, through the one generator and the one loader.
pub fn counter() -> Result<Loaded, String> {
    loaded(("counter.qnt", COUNTER), &[], (COUNTER_VERDICT, &[]))
}

/// The cards, through the one generator and the one loader.
pub fn carried() -> Result<Loaded, String> {
    loaded(("carried.qnt", CARRIED), &[], (CARRIED_VERDICT, &[]))
}

/// The relay, through the one generator and the one loader.
pub fn relay() -> Result<Loaded, String> {
    loaded(("relay.qnt", RELAY), &[], (RELAY_VERDICT, &[]))
}

/// The belfry, through the one generator and the one loader.
pub fn belfry() -> Result<Loaded, String> {
    loaded(("belfry.qnt", BELFRY), &[], (BELFRY_VERDICT, &[]))
}

/// The waits, through the one generator and the one loader.
pub fn waits() -> Result<Loaded, String> {
    loaded(("waits.qnt", WAITS), &[], (WAITS_VERDICT, &[]))
}

/// The waits that hold notes, through the one generator and the one loader, under the waits' verdict ([`edited`]).
pub fn pens() -> Result<Loaded, String> {
    edited(("waits.qnt", PENS, &waits()?), |text| Some(text.to_owned()))
}

/// The filer, through the one generator and the one loader.
pub fn filer() -> Result<Loaded, String> {
    loaded(("filer.qnt", FILER), &[], (FILER_VERDICT, &[]))
}

/// The album: the filer, its doc's fields read only by a holder of the role `member` it declares, as a Seed picture is
/// read by its app's members (scenarios/files/unpermitted.rs). Its moves are the filer's, so the filer's policy rows hold.
pub fn album() -> Result<Loaded, String> {
    const STATEMENTS: &str = "pure val statements: List[Statement] = [";
    const READS: &str =
        r#"{ decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Doc", fields: AllFields }), when: Always },"#;
    const MEMBERS_READ: &str = r#"{ decide: Permit, who: HasRole("member"), what: ReadsOf({ record: "Doc", fields: AllFields }), when: Always },"#;
    const ROLES: &str = r#"pure val roles: List[str] = ["member"]
  "#;
    edited(("filer.qnt", FILER, &filer()?), |text| {
        (text.contains(STATEMENTS) && text.contains(READS)).then(|| {
            text.replacen(STATEMENTS, &format!("{ROLES}{STATEMENTS}"), 1)
                .replacen(READS, MEMBERS_READ, 1)
        })
    })
}

/// The waits app with its text edited by `edit`, as [`edited`] makes it.
pub fn waits_edited(edit: impl Fn(&str) -> Option<String>) -> Result<Loaded, String> {
    edited(("waits.qnt", WAITS, &waits()?), edit)
}

/// An app of one file, its text edited by `edit`, with the record admission journals on it: the base's own record on
/// this bundle, storing what the one loader makes of the edited text, so a node serves it as it serves the base. For a
/// scenario whose app needs a statement the base lacks, such as one that lets its person read its proposals.
pub fn edited(
    (path, text, base): (&str, &str, &Loaded),
    edit: impl Fn(&str) -> Option<String>,
) -> Result<Loaded, String> {
    let text = edit(text).ok_or_else(|| format!("{path}'s text has no line the edit looks for"))?;
    let written =
        generate_marked_part(&text).map_err(|why| format!("the generator refused the edited {path}: {why:?}"))?;
    let files = vec![BundleFile {
        path: path.to_owned(),
        text: written,
    }];
    let ceilings = Ceilings {
        destination_deadline: DESTINATION_DEADLINE_CEILING.value(),
    };
    let admitted =
        load(&files, &ceilings).map_err(|why| format!("the one loader refused the edited {path}: {why:?}"))?;
    let bundle =
        String::from_utf8(bundle_of_files(&files)).map_err(|_| format!("the edited {path}'s bundle is no text"))?;
    let hash = bundle_hash(bundle.as_bytes());
    let mut record = VerdictRecord::read(&base.journaled.1).ok_or_else(|| format!("{path}'s verdict is no record"))?;
    let depth = || DepthLeft::of(RECURSION);
    let ir = value_to_ir_bytes(&admitted.ir, depth(), depth())
        .map_err(|why| format!("the edited {path}'s IR has no bytes: {why:?}"))?;
    record.key.bundle = hash.clone();
    record.stored = Some(ir.as_slice().to_vec());
    let journaled = record
        .text()
        .map_err(|why| format!("the edited {path}'s record has no text: {why:?}"))?;
    Ok(Loaded {
        app: admitted.ir,
        hash,
        written: bundle,
        journaled: (record.key.file_name(), journaled),
        artefacts: vec![],
    })
}

/// The pager and its module's source, one bundle, through the one generator and the one loader.
pub fn pager() -> Result<Loaded, String> {
    loaded(
        ("pager.qnt", PAGER),
        &[("pager.rs", PAGER_SOURCE)],
        (PAGER_VERDICT, &[("pager", PAGER_ARTEFACT)]),
    )
}

/// The keyed app and its two modules' sources, one bundle, through the one generator and the one loader.
pub fn keyed() -> Result<Loaded, String> {
    loaded(
        ("keyed.qnt", KEYED),
        &[("keyed.rs", KEYED_SOURCE), ("bearer.rs", BEARER_SOURCE)],
        (KEYED_VERDICT, &[("keyed", KEYED_ARTEFACT), ("bearer", BEARER_ARTEFACT)]),
    )
}

/// The teller, through the one generator and the one loader.
pub fn teller() -> Result<Loaded, String> {
    loaded(("teller.qnt", TELLER), &[], (TELLER_VERDICT, &[]))
}

/// The ledger, through the one generator and the one loader.
pub fn ledger() -> Result<Loaded, String> {
    loaded(("ledger.qnt", LEDGER), &[], (LEDGER_VERDICT, &[]))
}

/// The guarded counter, through the one generator and the one loader.
pub fn guarded() -> Result<Loaded, String> {
    loaded(("guarded.qnt", GUARDED), &[], (GUARDED_VERDICT, &[]))
}

/// The owned kinds counter: the guarded counter, its agent kind declared and its start permitted to a `fixer` too, and
/// its role `owner` declared, which may give its grants. app_scope's a_pass_acts_only_in_its_app installs it, and the
/// policy judge holds its moves to it (inv_policy.rs, `OWNED`), so it is here, where the suite may reach it.
pub fn owned_kinds_counter() -> Result<Loaded, String> {
    const ROLES: &str = r#"pure val roles: List[str] = ["stopper"]"#;
    const OWNED_ROLES: &str = r#"pure val roles: List[str] = ["stopper", "owner"]"#;
    const STOPPER: &str = r#"{ decide: Permit, who: HasRole("stopper"), what: MovesOf({ record: "Counter", moves: ["stop"] }), when: Always },"#;
    const KINDS: &str = r#"
  pure val agent_kinds: List[str] = ["fixer"]"#;
    const FIXER_STARTS: &str = r#"
    { decide: Permit, who: CallerAgentOfKind("fixer"), what: MovesOf({ record: "Counter", moves: ["start"] }), when: Always },
    { decide: Permit, who: HasRole("owner"), what: ChangesOfApp(AppGiveGrant), when: Always },"#;
    edited(("guarded.qnt", GUARDED, &guarded()?), |text| {
        (text.contains(ROLES) && text.contains(STOPPER)).then(|| {
            text.replacen(ROLES, &format!("{OWNED_ROLES}{KINDS}"), 1).replacen(
                STOPPER,
                &format!("{STOPPER}{FIXER_STARTS}"),
                1,
            )
        })
    })
}

/// The first version of a person's own app, held-first.qnt's counter whose people may also propose and deploy, through
/// the one generator and the one loader, which the evolved module's scenario deploys its second over.
pub fn held_first() -> Result<Loaded, String> {
    loaded(("held-first.qnt", HELD_FIRST), &[], (HELD_FIRST_VERDICT, &[]))
}

/// A person's own app's two versions, each through the one generator and the one loader: the first, held-first.qnt's
/// counter, with no destination and no module, and the second, the pager with its destination and its calling module pager.rs, whose
/// bundle names the first as the version it replaces, with what admission compiled of the module (S-EVOLVE-10). It is
/// the evolve that adds a destination and a module to a running app, which scenarios/lists/evolved_module.rs alone deploys: a
/// test fixture, loaded through the one loader like every other, that loosens no check.
pub fn evolved_pager_versions() -> Result<(Loaded, Loaded), String> {
    let first = held_first()?;
    let second = loaded_over(
        Some(&first.hash),
        ("pager.qnt", PAGER),
        &[("pager.rs", PAGER_SOURCE)],
        (PAGER_OVER_HELD_VERDICT, &[("pager", PAGER_ARTEFACT)]),
    )?;
    Ok((first, second))
}

/// An app's text and its modules' sources, one bundle as its author proposes it, through the one generator and the one
/// loader, with the verdict admission journals on it and what admission compiled of each module that verdict names. A
/// verdict on another bundle, one that does not admit it, one whose IR is not the one loader's on its text (which the
/// storm's invariants judge by), or one naming a module with no compiled artefact held beside it is refused here, so a
/// fixture changed without admission run again on it stops the storm before it starts.
fn loaded(spec: (&str, &str), sources: &[(&str, &str)], held: (&str, &[(&str, &str)])) -> Result<Loaded, String> {
    loaded_over(None, spec, sources, held)
}

/// As [`loaded`], for a version whose bundle names the version it replaces, if `parent`, in its `parent` file: the one
/// loader reads the app's own files, and the bundle's hash is over that file too, as production hashes what is proposed.
fn loaded_over(
    parent: Option<&str>,
    (path, text): (&str, &str),
    sources: &[(&str, &str)],
    (verdict, compiled): (&str, &[(&str, &str)]),
) -> Result<Loaded, String> {
    let written = generate_marked_part(text).map_err(|why| format!("the generator refused {path}: {why:?}"))?;
    let mut files = vec![BundleFile {
        path: path.to_owned(),
        text: written,
    }];
    files.extend(sources.iter().map(|(source, text)| BundleFile {
        path: (*source).to_owned(),
        text: (*text).to_owned(),
    }));
    let ceilings = Ceilings {
        destination_deadline: DESTINATION_DEADLINE_CEILING.value(),
    };
    let admitted = load(&files, &ceilings).map_err(|why| format!("the one loader refused {path}: {why:?}"))?;
    files.extend(parent.map(|hash| BundleFile {
        path: PARENT.to_owned(),
        text: hash.to_owned(),
    }));
    let bundle = String::from_utf8(bundle_of_files(&files)).map_err(|_| format!("{path}'s bundle is no text"))?;
    let hash = bundle_hash(bundle.as_bytes());
    let Some(record) = VerdictRecord::read(verdict) else {
        return Err(format!("the verdict held beside {path} is no record"));
    };
    if record.key.bundle != hash || !record.is_admitting() {
        return Err(format!(
            "the verdict held beside {path} is on bundle {} where the fixture is {hash}, or admits nothing: run \
             checks/85-suite-verdicts-are-admissions, which says what admission journals on it now",
            record.key.bundle
        ));
    }
    let depth = || DepthLeft::of(RECURSION);
    let ir = value_to_ir_bytes(&admitted.ir, depth(), depth())
        .map_err(|why| format!("{path}'s IR has no bytes: {why:?}"))?;
    if record.stored.as_deref() != Some(ir.as_slice()) {
        return Err(format!(
            "the verdict held beside {path} stores other IR than the one loader makes of its text, which the storm's \
             invariants judge by"
        ));
    }
    let mut artefacts = Vec::new();
    for line in &record.modules {
        let named = line.split_once(' ');
        let held = named.and_then(|(module, _)| compiled.iter().find(|(one, _)| *one == module));
        let (Some((_, hash)), Some((_, text))) = (named, held) else {
            return Err(format!(
                "the verdict held beside {path} names a module, {line:?}, with no compiled artefact held beside it: run \
                 checks/85-suite-verdicts-are-admissions, which says what admission writes of it now"
            ));
        };
        artefacts.push((format!("{hash}.artefact"), (*text).to_owned()));
    }
    Ok(Loaded {
        app: admitted.ir,
        hash,
        written: bundle,
        journaled: (record.key.file_name(), verdict.to_owned()),
        artefacts,
    })
}

/// One file admission journaled: under the store it went to, the app's place in it and the bundle it is on, its own name
/// and its text, as temper-admission's `store::journal` leaves it at `<store>/<app's place>/<bundle>/<name>`.
struct Journal {
    at: String,
    place: String,
    bundle: String,
    name: String,
    text: String,
}

thread_local! {
    /// What admission has journaled in the stores of the runs on this thread, as an operator's runs of it leave them. A
    /// storm's store is its own, under a name of its own, and it holds only what that storm's operator admitted.
    static JOURNALED: RefCell<Vec<Journal>> = const { RefCell::new(Vec::new()) };
}

/// A store under this name that holds nothing yet.
pub fn a_new_store(at: &str) {
    JOURNALED.with_borrow_mut(|journaled| journaled.retain(|file| file.at != at));
}

/// What an operator's run of admission on this bundle for this app leaves in the store at `at`, before the app's people
/// propose it: the record it journals and each module's compiled artefact beside it, in that app's place (its control
/// actor's name less `control`), as the API names an app's store.
pub fn admit(at: &str, place: &str, loaded: &Loaded) {
    let files = std::iter::once(&loaded.journaled).chain(&loaded.artefacts);
    JOURNALED.with_borrow_mut(|journaled| {
        for (name, text) in files {
            let held = journaled
                .iter()
                .any(|file| file.at == at && file.place == place && file.bundle == loaded.hash && file.name == *name);
            if !held {
                journaled.push(Journal {
                    at: at.to_owned(),
                    place: place.to_owned(),
                    bundle: loaded.hash.clone(),
                    name: name.clone(),
                    text: text.clone(),
                });
            }
        }
    });
}

/// A file an earlier release's run of admission journaled in this app's place on this bundle, held in the store at `at`
/// as it held it, for a cluster upgraded in place.
pub fn journal_as(at: &str, place: &str, bundle: &str, (name, text): (&str, &str)) {
    JOURNALED.with_borrow_mut(|journaled| {
        journaled.push(Journal {
            at: at.to_owned(),
            place: place.to_owned(),
            bundle: bundle.to_owned(),
            name: name.to_owned(),
            text: text.to_owned(),
        });
    });
}

/// Every file admission journaled on this bundle in this app's place in the store at `at`, each its name and its text.
#[must_use]
pub fn journaled(at: &str, place: &str, bundle: &str) -> Vec<(String, String)> {
    JOURNALED.with_borrow(|journaled| {
        let here = journaled
            .iter()
            .filter(|file| file.at == at && file.place == place && file.bundle == bundle);
        here.map(|file| (file.name.clone(), file.text.clone())).collect()
    })
}

/// What a node's program finds in admission's store at `at` for a bundle of an app it was not started with, as
/// temper-serve's `stored_in` finds it: the IR the verdict that lets it load the bundle holds, among the records
/// admission journaled on it in that app's place, or nothing.
pub fn stored(at: &str, app: &ScopeHandle<AppScope>, bundle: &str) -> Option<Vec<u8>> {
    let records = verdicts_among(bundle, &journaled(at, &app.app_key_prefix(), bundle));
    serving_verdict(bundle, &THIS_RELEASE, records)?.stored
}

/// Where the fronts' API finds the description of an app installed through them, as temper-serve's `AdmissionStores`
/// does: the IR of the verdict that lets a node load the bundle, in the store at this name. Without it the API held no
/// app's description, so it served only what the kernel decides alone: no upload route, no metadata.
pub struct FoundIn(pub String);

impl FindsBundles for FoundIn {
    fn verdicts(&self, actors: &str, bundle: &str) -> Vec<VerdictRecord> {
        verdicts_among(bundle, &journaled(&self.0, actors, bundle))
    }

    fn beside(&self, actors: &str, bundle: &str, file: &str) -> Option<Vec<u8>> {
        let held = journaled(&self.0, actors, bundle);
        held.into_iter()
            .find_map(|(name, text)| (name == file).then(|| text.into_bytes()))
    }
}

/// The IR any store on this thread holds for this bundle of this app. A bundle is named by its bytes' hash, so every
/// store holding a verdict that serves it holds the same bytes, whichever run's store it is.
pub fn stored_anywhere(app: &ScopeHandle<AppScope>, bundle: &str) -> Option<Vec<u8>> {
    let stores: std::collections::BTreeSet<String> =
        JOURNALED.with_borrow(|journaled| journaled.iter().map(|file| file.at.clone()).collect());
    stores.iter().find_map(|at| stored(at, app, bundle))
}

/// The `module` lines of the verdict that lets a node load this bundle of this app from the store at `at`, as
/// temper-serve's program reads them there, or nothing.
pub fn modules_named(at: &str, app: &ScopeHandle<AppScope>, bundle: &str) -> Option<Vec<String>> {
    let records = verdicts_among(bundle, &journaled(at, &app.app_key_prefix(), bundle));
    Some(serving_verdict(bundle, &THIS_RELEASE, records)?.modules)
}

/// The bytes of a file admission wrote beside the verdicts on a bundle of this app in the store at `at`, by its name
/// there, as temper-serve's program reads one, or nothing.
pub fn beside(at: &str, app: &ScopeHandle<AppScope>, beside: &BesideABundle) -> Option<Vec<u8>> {
    let files = journaled(at, &app.app_key_prefix(), &beside.bundle);
    files
        .into_iter()
        .find(|(name, _)| *name == beside.file)
        .map(|(_, text)| text.into_bytes())
}

/// An app's place: the tenant and the app it is, as a node's runtime names scope its actors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    pub tenant: u128,
    pub app: u128,
}

impl Place {
    /// The runtime name of this app's actor of this name, as a host scopes it.
    #[must_use]
    pub fn actor(self, name: &str) -> String {
        format!("t{:032x}-a{:032x}-{name}", self.tenant, self.app)
    }

    /// The runtime name of this app's control actor.
    #[must_use]
    pub fn control(self) -> String {
        self.actor(CONTROL_ACTOR)
    }

    /// The runtime name of the actor of this record of this type, as the actor names it (S-COMMIT-04).
    #[must_use]
    pub fn record(self, set: &str, id: &str) -> String {
        Name::parse(set).map_or_else(|_| self.actor(id), |set| self.actor(&actor_name(&set, id)))
    }
}

/// Who a caller is, as the authenticator verified it: a person of this tenant, or now and then another kind of caller, which an
/// app's policy may refuse.
#[must_use]
pub fn caller(tenant: u128, kind: CallerKind) -> Principal {
    caller_as(tenant, kind, 0)
}

/// The same, as one of the tenant's people by number: person 0 is its apps' maker. The number goes in the caller's id,
/// so a request carries whose it is to a node's front (`person_in`), which signs it in as that person. An agent acts
/// for that person, whose id is not its own (S-AUTH-08: it holds that person's grants and none by its own id).
#[must_use]
pub fn caller_as(tenant: u128, kind: CallerKind, person: usize) -> Principal {
    let id = OpaqueId::new(format!("{}-{person}-of-t{tenant}", kind_word(kind)));
    let acts_for = match kind {
        CallerKind::Person => Some(id.clone()),
        CallerKind::AgentForPerson => Some(OpaqueId::new(format!(
            "{}-{person}-of-t{tenant}",
            kind_word(CallerKind::Person)
        ))),
        CallerKind::App | CallerKind::Anonymous | CallerKind::Platform | CallerKind::Hook => None,
    };
    Principal::verified(kind, id, acts_for)
}

/// Which of its tenant's people a caller `caller_as` made is: 0, its apps' maker, for any other id.
#[must_use]
pub fn person_in(principal: &Principal) -> usize {
    let id = principal.id().as_str();
    let number = id
        .split_once('-')
        .and_then(|(_, rest)| rest.split_once("-of-"))
        .map(|(number, _)| number);
    number.and_then(|number| number.parse().ok()).unwrap_or(0)
}

/// A word for a kind of caller, in its id.
const fn kind_word(kind: CallerKind) -> &'static str {
    match kind {
        CallerKind::Person => "person",
        CallerKind::AgentForPerson => "agent",
        CallerKind::App => "app",
        CallerKind::Anonymous => "anonymous",
        CallerKind::Platform => "platform",
        CallerKind::Hook => "hook",
    }
}

/// A move of a record of this type under this id, in this app, by this caller, under its own key.
pub fn a_move(
    place: Place,
    (set, record): (&str, &str),
    (action, input): (&str, Vec<(String, Value)>),
    principal: Principal,
    key: &str,
) -> Result<Request, String> {
    let request = MoveRequest {
        set: Name::parse(set).map_err(|why| format!("no set {set}: {why:?}"))?,
        action: Name::parse(action).map_err(|why| format!("no action {action}: {why:?}"))?,
        record: OpaqueId::new(record.to_owned()),
        input,
        principal,
        key: key.to_owned(),
        trace_context: format!("trace of {key}").into_bytes(),
        platform_positions: vec![],
        stored_bytes: None,
    };
    let body = request
        .to_bytes()
        .map_err(|why| format!("a move has no form: {why:?}"))?;
    Ok(Request {
        actor: place.record(set, record),
        body,
    })
}

/// A move's route at an app's front, as the API serves it: `POST /apps/<app>/tdata/<Set>('<id>')/App.<action>`, the app
/// by the id the API named it by.
#[must_use]
pub fn move_path(app: &str, set: &str, id: &str, action: &str) -> String {
    format!("/apps/{app}/tdata/{set}('{id}')/App.{action}")
}

/// A move's input as its request's JSON body holds it, each field by its name: a whole number as a number, a text or a
/// record's id as a string, a flag as itself. `None` for a value a body cannot hold.
#[must_use]
pub fn json_of(input: &[(String, Value)]) -> Option<String> {
    let mut fields = Vec::new();
    for (name, value) in input {
        let written = match value {
            Value::Int(n) => n.to_decimal(),
            Value::Bool(flag) => flag.to_string(),
            Value::Text(text) => quoted(text.as_str()),
            Value::Id { id, .. } => quoted(id.as_str()),
            _ => return None,
        };
        fields.push(format!("{}:{written}", quoted(name)));
    }
    Some(format!("{{{}}}", fields.join(",")))
}

/// A JSON string of this text.
fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if u32::from(c) < 0x20 => out.push_str(&format!("\\u{:04x}", u32::from(c))),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A record's id, of this type, as a move's input names one: `None` if the type is no name.
#[must_use]
pub fn id(set: &str, record: &str) -> Option<Value> {
    Some(Value::Id {
        record: Name::parse(set).ok()?,
        id: OpaqueId::new(record.to_owned()),
    })
}

/// A whole number, as a move's input holds one.
#[must_use]
pub fn int(n: i128) -> Value {
    Value::Int(Int::from_i128(n))
}

/// Text, as a move's input holds it.
#[must_use]
pub fn text(text: &str) -> Value {
    Value::Text(text.to_owned().into())
}
