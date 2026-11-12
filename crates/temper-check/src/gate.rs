//! The install gate's steps, in order (S-VERIFY-01), and the bundle's hash. Until a step's unit lands, the gate
//! admits nothing it can't check. The evolution check compares a version with the one its `parent` file names, as the
//! files of that version beside it hold it, and a first version with nothing; it reads no host state (S-VERIFY-07), so
//! what needs a count of stored records is refused whether or not any are stored. A step that only adds refusals joins
//! when it lands. Each step that lands takes its place here, and the verdict's basis names every step not run.

//!
//! What a gate decides of a bundle with no tool is here, in the core, and what takes tools is `temper-admission`'s,
//! which hands this its rule step: so a run that names no solver reads as admission does, with nothing linked of it.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::fmt;

use temper_ir::encoding::value_to_ir_bytes;
use temper_ir::errors::LimitReached;
use temper_ir::hash::{Hash, hex_of, sha256};
use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Effect, FollowOn, Sources, Target};
use temper_ir::kinds::expr::Expr;
use temper_ir::kinds::module::ModuleContract;
use temper_ir::kinds::policy::{Decision, ReadFields, Statement, What, Who};
use temper_ir::kinds::record::{Field, Record};
use temper_ir::kinds::timer::TimerWhen;
use temper_ir::limits::{DESTINATION_DEADLINE_CEILING, DepthLeft, RECURSION};
use temper_ir::values::{Name, Value};
use temper_ir::verdict_record::{
    Basis, COMPARED_WITH, ModuleReviews, PinnedTool, ReviewAnswer, ReviewRefusal, RuleVerdict, StoredReview,
    THIS_RELEASE, VerdictKey, VerdictRecord,
};

use crate::checker::basis::{NOT_YET_PROVEN, TRUSTED_BASE};
use crate::evolution::{NOT_CHECKED, compare};
use crate::loader::{Admitted, BundleFile, LoadRefusal, is_the_parent, load, of_the_replaced};
pub use crate::loader::{PARENT, REPLACED};
use crate::loader_checks::Ceilings;
use crate::loader_checks::raising::a_move_that_raises;
use crate::sheet::{OffPathFindings, SheetFacts, policy_sheet};

pub const PARSE: &str = "parse and type-check into canonical IR";
pub const RULE_VERDICTS: &str = "a verdict for every rule";
pub const STORED_RECORDS: &str = temper_ir::verdict_record::STORED_RECORDS;
pub const MODULES: &str = "the modules the spec names, each proved and built from its own source";
pub const REVIEW: &str = "module review";
pub const VACUITY: &str = "the vacuity and seed checks";

/// Every step, as S-VERIFY-01 lists them.
pub const STEPS: &[&str] = &[PARSE, RULE_VERDICTS, STORED_RECORDS, MODULES, REVIEW, VACUITY];

/// The refusal while no solver was found to ask, which counts as the step failing.
const NO_SOLVER: &str = "a verdict for every rule: no solver was named to run, so this step can't run";
/// Why a run that names no prover or toolchain can't judge a module, which counts as the step failing.
const NO_MODULE_TOOLS: &str = "no prover or toolchain was named to run, so this step can't run";
/// A bundle whose spec is not text is refused by what reads it, whatever that comes to.
const NOT_TEXT: &str = "parse and type-check into canonical IR: the spec is not UTF-8";
/// What a bundle's bytes are called when they are one spec alone.
const THE_SPEC: &str = "spec.qnt";
/// Why a bundle with modules is refused with no reviewer configured.
const NO_REVIEWER: &str = "no reviewer is configured, and a bundle with modules needs a pass on each";
/// Why a bundle the loader took is refused all the same: nothing could serve it.
const NO_STORED_FORM: &str = "its IR has no canonical bytes for a node to serve";
/// What the evolution check compared for a first version, whose proposal names no parent: no move commits while the
/// pointer names no bundle, and a deploy commits only from the parent its proposal named. So no record, timer or intent
/// of the app is stored, nothing is compared and no log position is read (S-EVOLVE-02, S-VERIFY-07).
pub const FIRST_VERSION_COMPARED: &str = "the evolution check against stored records: a first version, its proposal's parent none: compared with no earlier version, since a move commits only under a deployed pointer, so no record, timer or intent is stored; read at no log position";

/// A bundle that says it holds several files and doesn't.
const NOT_A_BUNDLE: &str =
    "parse and type-check into canonical IR: these bytes open as a bundle of files and are not one";

/// A bundle's content hash, in hex: of the bundle alone, as its author proposes it, and none of the evidence of the
/// version it replaces that admission may be given beside it.
pub fn bundle_hash(bundle: &[u8]) -> String {
    temper_ir::hash::bundle_hash(&split(bundle).bundle)
}

/// What admission is given, apart: the bundle, as its author proposes it and its hash names it, and the version it
/// replaces, as the evidence beside it holds that version's bytes.
struct Split {
    bundle: Vec<u8>,
    replaced: Option<Vec<u8>>,
}

/// These bytes apart: the bundle is these bytes with each file under [`REPLACED`] taken out where it stands, so it is
/// byte for byte what its author proposes with those files left out, whatever their order. Bytes that hold no such file
/// are a bundle alone, as they came.
fn split(input: &[u8]) -> Split {
    let alone = || Split {
        bundle: input.to_vec(),
        replaced: None,
    };
    let Ok(text) = core::str::from_utf8(input) else {
        return alone();
    };
    let (mut rest, mut bundle, mut replaced) = (text, String::new(), Vec::new());
    while !rest.is_empty() {
        let Some((file, after)) = one_file(rest) else {
            return alone();
        };
        let entry = rest.get(..rest.len().saturating_sub(after.len())).unwrap_or_default();
        match of_the_replaced(&file.path) {
            Some(path) => replaced.push(BundleFile {
                path: path.to_string(),
                text: file.text,
            }),
            None => bundle.push_str(entry),
        }
        rest = after;
    }
    if replaced.is_empty() {
        return alone();
    }
    Split {
        bundle: bundle.into_bytes(),
        replaced: Some(bundle_of_files(&replaced)),
    }
}

/// A bundle's bytes, from its spec and the module sources it names. One file alone is its own bytes. Several are each
/// in the order of their paths, after a line with its length and its path, so one set of files has one hash and nothing
/// an author wrote can read as the start of another file.
pub fn bundle_of_files(files: &[BundleFile]) -> Vec<u8> {
    if let [one] = files {
        return one.text.as_bytes().to_vec();
    }
    let mut sorted: Vec<&BundleFile> = files.iter().collect();
    sorted.sort_by(|one, other| one.path.cmp(&other.path));
    let mut bytes = Vec::new();
    for file in sorted {
        bytes.extend_from_slice(format!("{} {}\n", file.text.len(), file.path).as_bytes());
        bytes.extend_from_slice(file.text.as_bytes());
        bytes.push(b'\n');
    }
    bytes
}

/// The files a bundle's bytes hold, or `None` if they begin as [`bundle_of_files`] writes several and don't go on so.
/// Bytes whose first line is no file's heading are one spec alone, since no spec's first line is a length and a path.
fn files_of_bundle(text: &str) -> Option<Vec<BundleFile>> {
    let one_spec = || {
        alloc::vec![BundleFile {
            path: THE_SPEC.to_string(),
            text: text.to_string(),
        }]
    };
    let mut rest = text;
    let mut files = Vec::new();
    while !rest.is_empty() {
        match one_file(rest) {
            Some((file, after)) => {
                files.push(file);
                rest = after;
            }
            None if files.is_empty() => return Some(one_spec()),
            None => return None,
        }
    }
    Some(if files.is_empty() { one_spec() } else { files })
}

/// The file at the start of a bundle of several, and what follows it.
fn one_file(text: &str) -> Option<(BundleFile, &str)> {
    let (heading, after) = text.split_once('\n')?;
    let (length, path) = heading.split_once(' ')?;
    let body = after.get(..length.parse().ok()?)?;
    let rest = after.get(body.len()..)?.strip_prefix('\n')?;
    let file = BundleFile {
        path: path.to_string(),
        text: body.to_string(),
    };
    Some((file, rest))
}

/// What a bundle's bytes held: what the one loader took, the sources beside it for the module steps, and the hash its
/// `parent` file names, if it names a version it replaces.
type Loaded = (Admitted, Vec<BundleFile>, Option<String>);

/// These bytes through the one loader, which turns a skin into IR and runs only here and in the gate. The sources come
/// back beside what it took, for the module steps to be given, and the version it replaces, which no loader reads.
fn load_bundle(bundle: &str) -> Result<Loaded, NotLoaded> {
    let mut files = files_of_bundle(bundle).ok_or(NotLoaded::NotABundle)?;
    let named = match files.iter().position(|file| is_the_parent(&file.path)) {
        None => None,
        Some(at) => {
            let hash = files.remove(at).text;
            Hash::of_hex(&hash)
                .filter(|named| named.hex() == hash)
                .ok_or(NotLoaded::NoParentHash)?;
            Some(hash)
        }
    };
    let ceilings = Ceilings {
        destination_deadline: DESTINATION_DEADLINE_CEILING.value(),
    };
    let admitted = load(&files, &ceilings).map_err(NotLoaded::Refused)?;
    Ok((admitted, files, named))
}

/// Why the one loader took no bundle from these bytes.
enum NotLoaded {
    /// They hold several files, and don't go on as a bundle of them does.
    NotABundle,
    /// Their `parent` file names no bundle's hash.
    NoParentHash,
    /// The loader refused what they hold.
    Refused(LoadRefusal),
}

/// Why a bundle's `parent` file is refused.
const NO_PARENT_HASH: &str =
    "parse and type-check into canonical IR: its parent file names no bundle's hash, in lower-case hex";

/// The version a bundle replaces, by the hash its `parent` file names and the evidence of it admission was given: its IR,
/// as the one loader makes it of the bytes that version was proposed as, and its hash's own bytes. None for a first
/// version, and why the comparison can't run otherwise, which refuses the bundle.
fn the_version_replaced(named: Option<&str>, replaced: Option<&[u8]>) -> Result<Option<(App, Vec<u8>)>, String> {
    let (named, replaced) = match (named, replaced) {
        (None, None) => return Ok(None),
        (None, Some(_)) => {
            return Err(format!(
                "these bytes hold the files of a version they replace under {REPLACED}, and the bundle names no version it replaces in a {PARENT} file"
            ));
        }
        (Some(named), None) => {
            return Err(format!(
                "this version names {named} as the version it replaces, and admission was given none of that version's files to compare it with: give them under {REPLACED}, as that version was proposed"
            ));
        }
        (Some(named), Some(replaced)) => (named, replaced),
    };
    let given = temper_ir::hash::bundle_hash(replaced);
    if given != named {
        return Err(format!(
            "the files given under {REPLACED} as the version it replaces hash to {given}, and this version names {named}: give that version's files as it was proposed"
        ));
    }
    let loaded = core::str::from_utf8(replaced).ok().map(load_bundle);
    let Some(Ok((admitted, ..))) = loaded else {
        return Err(format!(
            "the version it replaces, {named}, does not load through the one loader"
        ));
    };
    let hash = Hash::of_hex(named).map(|hash| hash.0.to_vec()).unwrap_or_default();
    Ok(Some((admitted.ir, hash)))
}

/// What the steps made of these bytes.
pub struct Judged {
    pub refused_at: Option<String>,
    pub rules: Vec<RuleVerdict>,
    pub bounds: Vec<String>,
    pub steps_not_run: Vec<String>,
    /// What the loader took, if it took these bytes, which its policy sheet is rendered from.
    pub admitted: Option<Admitted>,
    /// What the review step made of the bundle's modules.
    pub review: ModuleReviews,
    /// What a node may run of each module, `<name> <hash of what admission compiled>`, once every module passed.
    pub modules: Vec<String>,
    /// What those modules trust and do not prove, a line for each function of f64's and f32's each one calls as opaque,
    /// once every module passed: what the verdict's trusted base names beside the kernel's (Sesh, decision 175).
    pub trusted: Vec<String>,
    /// The version the evolution check compared these bytes with, by its hash in hex, if it compared them with one.
    pub compared_with: Option<String>,
}

impl Judged {
    /// Refused for this, at this step, which is the first of the steps not run.
    pub fn stopped_at(step: &str, why: String) -> Self {
        Judged {
            refused_at: Some(why),
            rules: Vec::new(),
            bounds: Vec::new(),
            steps_not_run: STEPS
                .iter()
                .skip_while(|listed| **listed != step)
                .map(ToString::to_string)
                .collect(),
            admitted: None,
            review: ModuleReviews::default(),
            modules: Vec::new(),
            trusted: Vec::new(),
            compared_with: None,
        }
    }

    /// Past every step that can refuse it today: a first version with no rule and no module has nothing the rules'
    /// verdicts, the modules' proofs or their review could say, and its evolution check compared it with no earlier
    /// version. What has not run is named: the vacuity and seed checks, which only add refusals.
    fn admitted_with_nothing_to_ask() -> Self {
        Judged {
            refused_at: None,
            rules: Vec::new(),
            bounds: Vec::new(),
            steps_not_run: [VACUITY].map(ToString::to_string).to_vec(),
            admitted: None,
            review: ModuleReviews::default(),
            modules: Vec::new(),
            trusted: Vec::new(),
            compared_with: None,
        }
    }

    /// Past the rules' step with every rule admitted; the evolution check after it says what it compared. What has not
    /// run is named: the vacuity and seed checks, which Sesh lets a first version with rules and no modules be admitted
    /// without while they have not landed (decision 115).
    pub fn past_the_rules(rules: Vec<RuleVerdict>, bounds: Vec<String>) -> Self {
        Judged {
            refused_at: None,
            rules,
            bounds,
            steps_not_run: [VACUITY].map(ToString::to_string).to_vec(),
            admitted: None,
            review: ModuleReviews::default(),
            modules: Vec::new(),
            trusted: Vec::new(),
            compared_with: None,
        }
    }
}

/// What the last step, the vacuity and seed checks (S-VERIFY-10), made of an app the steps before it passed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LastStep {
    /// Why it refuses the bundle, if it does.
    pub refused: Option<String>,
    /// What it ran and found, for the verdict's basis, each a line with no line's end in it.
    pub bounds: Vec<String>,
    /// Every part of it ran, the seeds included. Until then the basis names the step as not run.
    pub whole: bool,
}

impl LastStep {
    /// Nothing of it ran, as when no tool it needs was named.
    pub fn not_run() -> Self {
        Self::default()
    }
}

/// These steps, but the one named.
fn all_but(steps: Vec<String>, gone: &str) -> Vec<String> {
    steps.into_iter().filter(|step| step != gone).collect()
}

/// A bundle past every step before the last, with what the last made of it.
fn after_the_last(mut judged: Judged, last: LastStep) -> Judged {
    judged.bounds.extend(last.bounds);
    if last.refused.is_some() || last.whole {
        judged.steps_not_run = all_but(judged.steps_not_run, VACUITY);
    }
    if let Some(why) = last.refused {
        judged.refused_at = Some(format!("{VACUITY}: {why}"));
    }
    judged
}

/// What comes after the first step, with what gives a bundle's rules their verdicts, what judges its modules and what
/// runs the last step. A bundle a step refused goes no further, so no module is built or sent to a reviewer for a bundle
/// its rules refused, and the last step sees only what passed every step before it.
fn judge_loaded(
    (app, parent): (&App, Option<&Parent<'_>>),
    sources: &[BundleFile],
    rule_step: impl FnOnce(&App) -> Judged,
    (steps, last_step): (ModuleSteps<'_>, impl FnOnce(&App) -> LastStep),
) -> Judged {
    if let Some(raises) = a_move_that_raises(app) {
        return Judged::stopped_at(RULE_VERDICTS, format!("{RULE_VERDICTS}: the raising proof: {raises:?}"));
    }
    let judged = if app.rules.is_empty() {
        Judged::admitted_with_nothing_to_ask()
    } else {
        rule_step(app)
    };
    if judged.refused_at.is_some() {
        return judged;
    }
    let judged = match parent {
        None => {
            let mut judged = judged;
            judged.bounds.push(FIRST_VERSION_COMPARED.to_string());
            judged
        }
        Some(parent) => over_the_parent(app, parent, judged),
    };
    if judged.refused_at.is_some() {
        return judged;
    }
    let judged = if app.module_contracts.is_empty() {
        judged
    } else {
        let Judged {
            rules,
            bounds,
            compared_with,
            ..
        } = judged;
        let module_step = judge_modules(app, sources, steps);
        Judged {
            rules,
            bounds,
            compared_with,
            ..module_step
        }
    };
    if judged.refused_at.is_some() {
        return judged;
    }
    after_the_last(judged, last_step(app))
}

/// The version a proposal replaces, as its deploy left it: its IR and its hash, which a converter names.
pub struct Parent<'a> {
    pub app: &'a App,
    pub hash: &'a [u8],
}

/// Why a version whose records strand is refused, though S-EVOLVE-02 sends such records to Quarantine: no pass after
/// a deploy sends them there yet, and a record left in a state its version does not hold is the silent strand this
/// step is for (L2-167).
const STRANDS_REFUSED: &str = "no pass after a deploy sends a stranded record to Quarantine yet, so a version whose stored records would strand is refused";

/// Why a version whose rules differ from its parent's is refused: whether a new rule holds of every state the old
/// version allows takes the prover over both versions, which has not landed, and a step that can't run fails.
const RULES_CHANGED: &str = "a rule that is new or changed in this version would have to hold of every state the old version allows, which takes the prover over both versions, and that has not landed";

/// The evolution check of this version against the one it replaces (S-EVOLVE-02): what it compared, or why it refuses,
/// each line naming the record type, which part of the strand definition it fails and what would fix it (S-EVOLVE-13).
pub fn compared_with(app: &App, parent: &Parent<'_>) -> Result<Vec<String>, String> {
    let compared = compare(parent.app, app, parent.hash);
    let mut said: Vec<String> = compared.refused.iter().map(|refused| refused.says()).collect();
    if !compared.strands.is_empty() {
        said.push(STRANDS_REFUSED.to_string());
        said.extend(compared.strands.iter().map(|strand| strand.says()));
    }
    if app.rules != parent.app.rules {
        said.push(RULES_CHANGED.to_string());
    }
    if !said.is_empty() {
        return Err(format!("{STORED_RECORDS}: {}", said.join("; ")));
    }
    let parent_hash = hex_of(parent.hash);
    Ok(alloc::vec![format!(
        "{COMPARED_WITH}{parent_hash}: every status, field, timer and action its records, timers and intents can hold is this version's, no type changes its group or gains a unique key, and its rules are the old version's, which every stored state already met; not checked: {NOT_CHECKED}"
    )])
}

/// Why a version is refused over one that declares converters: the kernel converts a record only by the served
/// version's converter from the version that last wrote it, so a record the old version's converters had not yet taken
/// would reach this one unconverted. It lifts when converters chain across versions.
const OVER_CONVERTERS: &str = "the version this replaces declares converters, and the kernel converts a record only by the served version's converter from the version that last wrote it, so a record those converters had not yet taken would reach this version unconverted: converters chained across versions have not landed, so no version goes over one that declares a converter";

/// Why a version that declares a converter is refused (DST-FINDINGS 196): the loader writes a converter's `from_version`
/// as the hash's own bytes and the kernel compares it with the hash's text, so no converter a spec declares runs, and
/// the records it would take strand. It lifts when the two take one form.
const CONVERTERS_DO_NOT_RUN: &str = "this version declares a converter, and no converter a spec declares runs yet: the loader writes its from_version as the hash's bytes and the kernel compares it with the hash's text (DST-FINDINGS 196), so the records it would take strand: leave it out until the two agree";

/// Why a version that is not additive is refused: it waits for the app's approver (S-EVOLVE-06), and no move gives an
/// approver's answer on a change yet (S-POLICY-06). It lifts with that move.
const NOT_ADDITIVE: &str = "a change that is not additive waits for the app's approver (S-EVOLVE-06), and no move gives an approver's answer on a change yet (S-POLICY-06), so only an additive version goes over a deployed one: keep what the old version has and add beside it";

/// What an admitted version over its parent was compared for, the strand definition's clauses each (S-EVOLVE-02). The two
/// that `compared_with` names as not checked hold here by what the step required: this version keeps every action and
/// timer of the old one as it was, and its rules, and adds no move off a status the old one left final, so every state
/// the old version reaches, as every stored record is (each move was checked), this one reaches from its initial moves
/// too, where the rule step admitted those rules, and a state that could move under the old version still can.
const KEPT_AND_REACHED: &str = "every status, field, timer and action its records, timers and intents can hold is this version's, and no type changes its group or gains a unique key; this version keeps each type's fields, with their marks and initial values, its status field and its unique keys, every action and timer of that one as it was, and its rules, its policy only widens, and no move of its own leaves a status that one left final, so every state that one reaches, as each stored record is, this one reaches, where the rule step admitted those rules, and a stored record that could move under that one still can; not checked: whether a stored record that could not move under that one, though its status has an outgoing move, ever can, which is that version's own and needs the prover over it; no stored record was counted or read, so none is listed; read at no log position";

/// Why a version is refused for a new move off a status the old version left final: a stored record in that status
/// now has an outgoing move, and whether it can ever meet that move's guard takes the prover over both versions, which
/// has not landed, so it would be a state that can never move although it has an outgoing action (S-EVOLVE-02).
const OFF_A_FINAL_STATUS: &str = "the old version left it final, so a stored record there now has an outgoing move, and whether it can ever take it needs the prover over both versions, which has not landed: start the move from a status the old version already leaves, or from one this version adds";

/// The statuses a move of this action leaves, none for an initial one.
fn statuses_it_leaves(action: &Action) -> &[Name] {
    match &action.sources {
        Sources::Absent => &[],
        Sources::Statuses(statuses) | Sources::Opening(statuses) => statuses,
    }
}

/// The new moves of this version that leave a status of a type the old version left final, in words.
fn moves_off_a_final_status(old: &App, new: &App) -> Vec<String> {
    let from = statuses_it_leaves;
    let mut said = Vec::new();
    for now in new
        .actions
        .iter()
        .filter(|action| old.action(&action.record, &action.name).is_none())
    {
        let Some(record) = old.record(&now.record) else {
            continue;
        };
        let declared = record.statuses();
        let on_the_type = || old.actions.iter().filter(|was| was.record == now.record);
        for status in from(now) {
            let the_old_ones = declared.is_some_and(|declared| declared.get(status).is_some());
            if the_old_ones && !on_the_type().any(|was| from(was).contains(status)) {
                said.push(format!(
                    "the move {} leaves {} in {}: {OFF_A_FINAL_STATUS}",
                    now.name.as_str(),
                    now.record.as_str(),
                    status.as_str()
                ));
            }
        }
    }
    said
}

/// Why a version over a deployed one that adds more than one group is refused (S-EVOLVE-07): until Sesh answers whether
/// a later version may carry several when one task needs them, it stays as SPEC writes it. Items are linked only by a
/// reference one certainly makes to another, so a link missed refuses more, never less.
const ONE_CONCERN: &str = "a proposal carries one concern, and these groups of what this version adds are linked by no reference among them (S-EVOLVE-07): propose each as a version of its own";

/// One thing a version adds over the one it replaces, as S-EVOLVE-07 groups them. A type's fields and statuses go with
/// the type when the type is new.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Added {
    Record(Name),
    Field(Name, Name),
    Status(Name, Name),
    Action(Name, Name),
    Timer(Name),
    Statement(usize),
    Role(Name),
    Group(Name),
}

impl Added {
    /// The item in words, a statement by what it is about, since where it stands in the list moves with the policy's
    /// built-in statements.
    fn says(&self, new: &App) -> String {
        match self {
            Self::Record(record) => format!("the type {}", record.as_str()),
            Self::Field(record, field) => format!("{}'s field {}", record.as_str(), field.as_str()),
            Self::Status(record, status) => format!("{}'s status {}", record.as_str(), status.as_str()),
            Self::Action(_, action) => format!("the action {}", action.as_str()),
            Self::Timer(timer) => format!("the timer {}", timer.as_str()),
            Self::Statement(at) => new
                .policy
                .statements
                .get(*at)
                .map_or_else(|| String::from("a policy statement"), statement_said),
            Self::Role(role) => format!("the role {}", role.as_str()),
            Self::Group(group) => format!("the group {}", group.as_str()),
        }
    }
}

/// A statement in words: whether it permits or forbids, whom, and what it is about.
fn statement_said(statement: &Statement) -> String {
    let decides = match statement.decision {
        Decision::Permit => "the permit",
        Decision::Forbid => "the forbid",
    };
    let whom = match &statement.who {
        Who::Caller(kind) => format!("{kind:?} callers").to_lowercase(),
        Who::AgentOfKind(kind) => format!("agents of kind {}", kind.as_str()),
        Who::Group(group) => format!("the group {}", group.0.as_str()),
        Who::Role(role) => format!("the role {}", role.0.as_str()),
        Who::ImportedApp(alias) => format!("the app {}", alias.as_str()),
        Who::Owners => String::from("the app's owners"),
    };
    match &statement.what {
        What::Moves { record, actions } => {
            let moves: Vec<&str> = actions.iter().map(|action| action.0.as_str()).collect();
            format!(
                "{decides} for {whom} on {}'s {}",
                record.0.as_str(),
                moves.join(" and ")
            )
        }
        What::Reads { record, .. } => format!("{decides} for {whom} to read {}", record.0.as_str()),
        What::ReadsOfApp(_) | What::ChangesOfApp(_) => format!("{decides} for {whom} on the app"),
    }
}

/// What this version adds over the old one.
fn added(old: &App, new: &App) -> Vec<Added> {
    let mut added = Vec::new();
    for now in &new.records {
        let Some(was) = old.record(&now.name) else {
            added.push(Added::Record(now.name.clone()));
            continue;
        };
        for field in now.fields.iter().filter(|field| was.field(&field.name).is_none()) {
            added.push(Added::Field(now.name.clone(), field.name.clone()));
        }
        let had = was.statuses();
        for (status, _) in now.statuses().into_iter().flat_map(|statuses| statuses.iter()) {
            if !had.is_some_and(|had| had.get(status).is_some()) {
                added.push(Added::Status(now.name.clone(), status.clone()));
            }
        }
    }
    let new_actions = new
        .actions
        .iter()
        .filter(|action| old.action(&action.record, &action.name).is_none());
    added.extend(new_actions.map(|action| Added::Action(action.record.clone(), action.name.clone())));
    let new_timers = new.timers.iter().filter(|timer| old.timer(&timer.name).is_none());
    added.extend(new_timers.map(|timer| Added::Timer(timer.name.clone())));
    for (at, statement) in new.policy.statements.iter().enumerate() {
        if !old.policy.statements.contains(statement) {
            added.push(Added::Statement(at));
        }
    }
    let roles = new.policy.roles.iter().filter(|role| !old.policy.roles.contains(role));
    added.extend(roles.map(|role| Added::Role(role.clone())));
    let groups = new
        .policy
        .groups
        .iter()
        .filter(|group| !old.policy.groups.contains(group));
    added.extend(groups.map(|group| Added::Group(group.clone())));
    added
}

/// The added items this one certainly names: what a move of an action leaves, sets or starts, what a timer is on and
/// fires, and what a statement is about or of.
fn named_by(item: &Added, new: &App) -> Vec<Added> {
    let mut named = Vec::new();
    match item {
        Added::Action(record, name) => {
            let Some(action) = new.action(record, name) else {
                return named;
            };
            let record = &action.record;
            named.push(Added::Record(record.clone()));
            for status in statuses_it_leaves(action) {
                named.push(Added::Status(record.clone(), status.clone()));
            }
            let status_field = new.record(record).map(|of| &of.status);
            for effect in &action.effects {
                if let Effect::Set {
                    on: Target::This,
                    field,
                    value,
                } = effect
                {
                    named.push(Added::Field(record.clone(), field.clone()));
                    if Some(field) == status_field {
                        let entered = variants_in(value).into_iter();
                        named.extend(entered.map(|status| Added::Status(record.clone(), status)));
                    }
                }
            }
            for follow_on in &action.follow_ons {
                match follow_on {
                    // A later move on its own record; one on a child, or a message, names a type this can't read
                    // for certain here, so it links nothing.
                    FollowOn::Intent {
                        action: next,
                        on: Target::This,
                        ..
                    } => named.push(Added::Action(record.clone(), next.clone())),
                    FollowOn::Make {
                        record: made,
                        action: first,
                        ..
                    } => {
                        named.push(Added::Record(made.clone()));
                        named.push(Added::Action(made.clone(), first.clone()));
                    }
                    FollowOn::Intent { .. } | FollowOn::Message { .. } => {}
                    FollowOn::ArmTimer { timer, .. } | FollowOn::CancelTimer { timer } => {
                        named.push(Added::Timer(timer.clone()));
                    }
                    FollowOn::ToOtherApp(_)
                    | FollowOn::OutsideCall { .. }
                    | FollowOn::ModuleCall { .. }
                    | FollowOn::Grant(_)
                    | FollowOn::WhenLeft { .. }
                    | FollowOn::WhenHolds { .. } => {}
                }
            }
        }
        Added::Timer(name) => {
            if let Some(timer) = new.timer(name) {
                named.push(Added::Record(timer.record.clone()));
                named.push(Added::Action(timer.record.clone(), timer.fires.clone()));
                if let TimerWhen::WhileIn { status, .. } = &timer.when {
                    named.push(Added::Status(timer.record.clone(), status.clone()));
                }
            }
        }
        Added::Statement(at) => {
            let Some(statement) = new.policy.statements.get(*at) else {
                return named;
            };
            match &statement.what {
                What::Moves { record, actions } => {
                    named.push(Added::Record(record.0.clone()));
                    let moves = actions
                        .iter()
                        .map(|action| Added::Action(record.0.clone(), action.0.clone()));
                    named.extend(moves);
                }
                What::Reads { record, fields } => {
                    named.push(Added::Record(record.0.clone()));
                    if let ReadFields::Only(fields) = fields {
                        named.extend(fields.iter().map(|field| Added::Field(record.0.clone(), field.clone())));
                    }
                }
                What::ReadsOfApp(_) | What::ChangesOfApp(_) => {}
            }
            match &statement.who {
                Who::Role(role) => named.push(Added::Role(role.0.clone())),
                Who::Group(group) => named.push(Added::Group(group.0.clone())),
                Who::Caller(_) | Who::AgentOfKind(_) | Who::ImportedApp(_) | Who::Owners => {}
            }
        }
        Added::Record(_) | Added::Field(..) | Added::Status(..) | Added::Role(_) | Added::Group(_) => {}
    }
    named
}

/// The names of the sum values this expression writes, at any depth.
fn variants_in(expr: &Expr) -> Vec<Name> {
    let mut found = Vec::new();
    let mut open = alloc::vec![expr];
    while let Some(one) = open.pop() {
        if let Expr::Variant { name, .. } = one {
            found.push(name.clone());
        }
        if let Expr::Literal(Value::Sum { variant, .. }) = one {
            found.push(variant.clone());
        }
        open.extend(one.parts());
    }
    found
}

/// What this version adds, in groups linked by the references among the added items (S-EVOLVE-07), each in words.
fn concerns(old: &App, new: &App) -> Vec<Vec<String>> {
    let items = added(old, new);
    let mut group: Vec<usize> = (0..items.len()).collect();
    let top = |group: &[usize], mut at: usize| {
        while let Some(&up) = group.get(at) {
            if up == at {
                break;
            }
            at = up;
        }
        at
    };
    for (at, item) in items.iter().enumerate() {
        for named in named_by(item, new) {
            let Some(other) = items.iter().position(|one| *one == named) else {
                continue;
            };
            let (one, two) = (top(&group, at), top(&group, other));
            if let Some(slot) = group.get_mut(one) {
                *slot = two;
            }
        }
    }
    let mut tops: Vec<usize> = Vec::new();
    let mut groups: Vec<Vec<String>> = Vec::new();
    for (at, item) in items.iter().enumerate() {
        let its = top(&group, at);
        match tops.iter().position(|one| *one == its) {
            Some(found) => {
                if let Some(words) = groups.get_mut(found) {
                    words.push(item.says(new));
                }
            }
            None => {
                tops.push(its);
                groups.push(alloc::vec![item.says(new)]);
            }
        }
    }
    groups
}

/// The evolution step for a version over this parent: the comparison (S-EVOLVE-02), and what this gate refuses beside it
/// until what it needs lands, a version over converters, a version with one, and one that is not additive. A refusal
/// names the version compared with, as its basis does when it passes, so neither is read as a verdict over another.
fn over_the_parent(app: &App, parent: &Parent<'_>, judged: Judged) -> Judged {
    let Judged { rules, mut bounds, .. } = judged;
    let compared = compared_with(app, parent);
    let mut said = Vec::new();
    if let Err(why) = &compared {
        let opening = format!("{STORED_RECORDS}: ");
        said.push(why.strip_prefix(&opening).unwrap_or(why).to_string());
    }
    if !parent.app.converters.is_empty() {
        said.push(OVER_CONVERTERS.to_string());
    }
    for converter in &app.converters {
        said.push(format!("{}: {CONVERTERS_DO_NOT_RUN}", converter.record.as_str()));
    }
    said.extend(moves_off_a_final_status(parent.app, app));
    let concerns = concerns(parent.app, app);
    if concerns.len() > 1 {
        let groups: Vec<String> = concerns.iter().map(|group| format!("[{}]", group.join(", "))).collect();
        said.push(format!("split it: {}; {ONE_CONCERN}", groups.join(" ")));
    }
    let taken = not_additive(parent.app, app);
    if !taken.is_empty() {
        said.push(format!(
            "this version is not additive: {}: {NOT_ADDITIVE}",
            taken.join(", ")
        ));
    }
    match compared {
        Ok(_) if said.is_empty() => {
            bounds.push(format!("{COMPARED_WITH}{}: {KEPT_AND_REACHED}", hex_of(parent.hash)));
            Judged {
                rules,
                bounds,
                compared_with: Some(hex_of(parent.hash)),
                ..Judged::admitted_with_nothing_to_ask()
            }
        }
        Ok(_) | Err(_) => Judged {
            refused_at: Some(format!("{COMPARED_WITH}{}: {}", hex_of(parent.hash), said.join("; "))),
            rules,
            bounds,
            compared_with: Some(hex_of(parent.hash)),
            steps_not_run: [MODULES, REVIEW, VACUITY].map(ToString::to_string).to_vec(),
            ..Judged::admitted_with_nothing_to_ask()
        },
    }
}

/// What this version takes away or changes of the old one, beyond what the comparison judges, in words: a field, an
/// action, a timer, a policy statement, group or role, a module, an import, a destination or a limit. A new policy
/// statement may permit, which widens and is additive (S-EVOLVE-06, S-POLICY-07), and may not forbid.
fn not_additive(old: &App, new: &App) -> Vec<String> {
    let mut taken = Vec::new();
    for was in &old.records {
        let Some(now) = new.record(&was.name) else {
            continue;
        };
        for field in &was.fields {
            if !kept(field, (was, now)) {
                let (record, field) = (was.name.as_str(), field.name.as_str());
                taken.push(format!(
                    "{record}'s field {field} changes or is removed: its type, marks and initial value stay as they were"
                ));
            }
        }
        if was.status != now.status {
            taken.push(format!("{}'s status is another field", was.name.as_str()));
        }
        for key in &was.alternate_ids {
            if !now.alternate_ids.contains(key) {
                let (record, key) = (was.name.as_str(), key.name.as_str());
                taken.push(format!("{record}'s unique key {key} changes or is removed"));
            }
        }
        if was.superstates != now.superstates {
            taken.push(format!("{}'s superstates change", was.name.as_str()));
        }
    }
    for was in &old.actions {
        match new.action(&was.record, &was.name) {
            None => taken.push(format!("the action {} is removed", was.name.as_str())),
            Some(now) if !same_action(was, now) => taken.push(format!("the action {} changes", was.name.as_str())),
            Some(_) => {}
        }
    }
    for was in &old.timers {
        if new.timer(&was.name) != Some(was) {
            taken.push(format!("the timer {} changes or is removed", was.name.as_str()));
        }
    }
    // A timer on a status is armed by the move that enters it, so a stored record already there would have none.
    for now in new.timers.iter().filter(|timer| old.timer(&timer.name).is_none()) {
        if let TimerWhen::WhileIn { status, .. } = &now.when {
            let held = old.record(&now.record).and_then(Record::statuses);
            if held.is_some_and(|held| held.get(status).is_some()) {
                let (timer, record, status) = (now.name.as_str(), now.record.as_str(), status.as_str());
                taken.push(format!(
                    "the new timer {timer} runs while {record} is in {status}, which a stored record may be in already, and nothing arms it for one"
                ));
            }
        }
    }
    let (was, now) = (&old.policy, &new.policy);
    if was
        .statements
        .iter()
        .any(|statement| !now.statements.contains(statement))
    {
        taken.push("a policy statement of the old version is removed or changed".to_string());
    }
    if now
        .statements
        .iter()
        .any(|statement| statement.decision == Decision::Forbid && !was.statements.contains(statement))
    {
        taken.push("a new policy statement forbids".to_string());
    }
    let gone = |names: &[Name], kept: &[Name]| names.iter().any(|name| !kept.contains(name));
    if gone(&was.groups, &now.groups) || gone(&was.roles, &now.roles) {
        taken.push("a group or a role of the old version is removed".to_string());
    }
    if old.module_contracts != new.module_contracts {
        taken.push("its modules change".to_string());
    }
    for now in new
        .actions
        .iter()
        .filter(|action| old.action(&action.record, &action.name).is_none())
    {
        let reaches_out = |follow_on: &FollowOn| {
            matches!(
                follow_on,
                FollowOn::OutsideCall { .. } | FollowOn::ToOtherApp(_) | FollowOn::ModuleCall { .. }
            )
        };
        if now.follow_ons.iter().any(reaches_out) {
            let name = now.name.as_str();
            taken.push(format!(
                "the new action {name} calls out, messages another app or calls a module"
            ));
        }
    }
    if old.imports != new.imports {
        taken.push("its imports change".to_string());
    }
    if old.doors != new.doors {
        taken.push("its outside destinations change".to_string());
    }
    if old.limits != new.limits {
        taken.push("its limits change".to_string());
    }
    taken
}

/// Is this field of the old type kept whole in the new one? Its status field may gain statuses, as an additive version
/// may, and keeps every one it had with its payload; anything else of a field stays exactly as it was.
fn kept(field: &Field, (was, now): (&Record, &Record)) -> bool {
    let Some(kept) = now.field(&field.name) else {
        return false;
    };
    if field.name != was.status {
        return field == kept;
    }
    let had = was.statuses().into_iter().flat_map(|statuses| statuses.iter());
    let has = now.statuses();
    let statuses_kept = had
        .into_iter()
        .all(|(status, payload)| has.and_then(|has| has.get(status)) == Some(payload));
    let rest = Field {
        ty: kept.ty.clone(),
        ..field.clone()
    };
    statuses_kept && has.is_some() && rest == *kept
}

/// The same action in both versions, but for its one sentence, which no rule reads.
fn same_action(was: &Action, now: &Action) -> bool {
    let Action {
        name,
        record,
        sources,
        input,
        guard,
        effects,
        follow_ons,
        published,
        sentence: _,
    } = was;
    *name == now.name
        && *record == now.record
        && *sources == now.sources
        && *input == now.input
        && *guard == now.guard
        && *effects == now.effects
        && *follow_ons == now.follow_ons
        && *published == now.published
}

/// The source a contract names, which the loader held the bundle to.
fn source_named<'a>(contract: &ModuleContract, files: &'a [BundleFile]) -> Option<&'a str> {
    let named = files
        .iter()
        .find(|file| sha256(file.text.as_bytes()).0.as_slice() == contract.source_hash.as_slice());
    named.map(|file| file.text.as_str())
}

/// What a reviewer is given of one module comes to this hash: its contract and its source, so a change to either is a
/// new question, and an answer on the old one counts for nothing.
fn review_input_hash(contract: &ModuleContract, source: &str) -> Option<String> {
    let depth = || DepthLeft::of(RECURSION);
    let contract_bytes = value_to_ir_bytes(contract, depth(), depth()).ok()?;
    let mut input = contract_bytes.as_slice().to_vec();
    input.extend_from_slice(source.as_bytes());
    Some(sha256(&input).hex())
}

/// A reviewer's text as a verdict's one line holds it.
fn on_one_line(text: &str) -> String {
    text.replace(['\n', '\r'], " ")
}

/// The modules' step and then their review (S-MODULE-08, S-MODULE-03, S-VERIFY-08). The review runs only past the
/// deterministic step, so a pass never admits what that refused. Every module with no answer stored is asked, so what a
/// proposer hears is all a reviewer has to say at once. A stored rejection already refuses, so nothing more is asked.
fn judge_modules(app: &App, sources: &[BundleFile], steps: ModuleSteps<'_>) -> Judged {
    let ModuleSteps {
        tools,
        mut reviewer,
        stored,
    } = steps;
    let mut asks = Vec::new();
    let mut compiled = Vec::new();
    let mut trusted = Vec::new();
    for contract in &app.module_contracts {
        let name = contract.name.as_str();
        let Some(source) = source_named(contract, sources) else {
            return Judged::stopped_at(MODULES, format!("{MODULES}: {name}: the bundle holds no source of it"));
        };
        let Some(input_hash) = review_input_hash(contract, source) else {
            return Judged::stopped_at(
                MODULES,
                format!("{MODULES}: {name}: its contract has no bytes to review"),
            );
        };
        if let Err(why) = tools.prove_and_build(contract, source) {
            return Judged::stopped_at(MODULES, format!("{MODULES}: {name}: {}", on_one_line(&why.to_string())));
        }
        match tools.compile_for_a_node(contract) {
            Ok(hash) => {
                compiled.push(format!("{name} {hash}"));
                trusted.extend(tools.trusted_calls(contract, source));
            }
            Err(why) => {
                return Judged::stopped_at(MODULES, format!("{MODULES}: {name}: {}", on_one_line(&why.to_string())));
            }
        }
        let answer = stored
            .iter()
            .find(|one| one.module == name && one.input_hash == input_hash);
        asks.push((contract, source, input_hash, answer));
    }
    let a_stored_rejection = asks.iter().any(|(.., answer)| {
        matches!(
            answer,
            Some(StoredReview {
                answer: ReviewAnswer::Reject { .. },
                ..
            })
        )
    });
    let mut review = ModuleReviews::default();
    for (contract, source, input_hash, answer) in &asks {
        let name = contract.name.as_str();
        if let Some(answer) = answer {
            review.answers.push((*answer).clone());
            continue;
        }
        if a_stored_rejection {
            continue;
        }
        let Some(reviewer) = reviewer.as_mut() else {
            review.refused = Some(ReviewRefusal::NoReviewerConfigured);
            continue;
        };
        let ask = ReviewAsk {
            contract,
            source,
            input_hash,
        };
        match reviewer.review(&ask) {
            Some(answer) => review.answers.push(StoredReview {
                module: name.to_string(),
                input_hash: input_hash.clone(),
                reviewer: reviewer.version(),
                answer,
            }),
            None if review.refused.is_none() => {
                review.refused = Some(ReviewRefusal::ReviewerNotReachable {
                    module: name.to_string(),
                });
            }
            None => {}
        }
    }
    let reasons = rejections_said(&review);
    if let Some((module, _)) = reasons.first() {
        review.refused = Some(ReviewRefusal::Rejected { module: module.clone() });
    }
    let said: Vec<String> = reasons
        .iter()
        .map(|(module, says)| format!("{module}: {says}"))
        .collect();
    let refused_at = match &review.refused {
        None => None,
        Some(ReviewRefusal::Rejected { .. }) => Some(format!("{REVIEW}: the reviewer rejected {}", said.join("; "))),
        Some(ReviewRefusal::NoReviewerConfigured) => Some(format!("{REVIEW}: {NO_REVIEWER}")),
        Some(ReviewRefusal::ReviewerNotReachable { module }) => {
            Some(format!("{REVIEW}: the reviewer gave no answer on {module}"))
        }
    };
    let steps_not_run = match refused_at {
        Some(_) => [REVIEW, VACUITY].map(ToString::to_string).to_vec(),
        None => [VACUITY].map(ToString::to_string).to_vec(),
    };
    // A node runs only what passed every step, so a refused bundle names nothing to run, and nothing it would trust.
    let (modules, trusted) = if refused_at.is_none() {
        (compiled, trusted)
    } else {
        (Vec::new(), Vec::new())
    };
    Judged {
        refused_at,
        rules: Vec::new(),
        bounds: Vec::new(),
        steps_not_run,
        admitted: None,
        review,
        modules,
        trusted,
        compared_with: None,
    }
}

/// Each module a stored or fresh answer rejects, with what that answer said.
fn rejections_said(review: &ModuleReviews) -> Vec<(String, String)> {
    let rejected = review.answers.iter().filter_map(|one| match &one.answer {
        ReviewAnswer::Pass => None,
        ReviewAnswer::Reject { reasons } => Some((one.module.clone(), on_one_line(&reasons.join(", ")))),
    });
    rejected.collect()
}

/// What stands in for the module steps in a run that names no prover or toolchain: each module fails, a step that can't
/// run counting as failed.
struct NoModuleTools;

impl ModuleTools for NoModuleTools {
    fn prove_and_build(&mut self, _: &ModuleContract, _: &str) -> Result<(), ModuleStepFailed> {
        Err(ModuleStepFailed::NoTools)
    }
}

/// What the gate makes of these bytes, given its rule step, what judges its modules and its last step: a bundle, with the
/// files of the version it replaces beside it if it names one.
pub fn judge_with_modules(
    bundle: &[u8],
    rule_step: impl FnOnce(&App) -> Judged,
    steps: ModuleSteps<'_>,
    last_step: impl FnOnce(&App) -> LastStep,
) -> Judged {
    let Split { bundle, replaced } = split(bundle);
    let Ok(text) = core::str::from_utf8(&bundle) else {
        return Judged::stopped_at(PARSE, NOT_TEXT.to_string());
    };
    match load_bundle(text) {
        Err(NotLoaded::NotABundle) => Judged::stopped_at(PARSE, NOT_A_BUNDLE.to_string()),
        Err(NotLoaded::NoParentHash) => Judged::stopped_at(PARSE, NO_PARENT_HASH.to_string()),
        Err(NotLoaded::Refused(refusal)) => {
            let instead = refusal
                .instead()
                .map(|instead| format!(": instead, {instead}"))
                .unwrap_or_default();
            Judged::stopped_at(PARSE, format!("{PARSE}: {refusal:?}{instead}"))
        }
        Ok((admitted, sources, named)) => {
            // The comparison can't run without the version it replaces, so nothing past the first step runs either.
            let replaced = match the_version_replaced(named.as_deref(), replaced.as_deref()) {
                Ok(replaced) => replaced,
                Err(why) => return Judged::stopped_at(RULE_VERDICTS, format!("{STORED_RECORDS}: {why}")),
            };
            let parent = replaced.as_ref().map(|(app, hash)| Parent { app, hash });
            let judged = judge_loaded((&admitted.ir, parent.as_ref()), &sources, rule_step, (steps, last_step));
            Judged {
                admitted: Some(admitted),
                ..judged
            }
        }
    }
}

/// What the gate makes of these bytes, given its rule step and its last step, in a run that has nothing to judge a module
/// with.
pub fn judge(
    bundle: &[u8],
    rule_step: impl FnOnce(&App) -> Judged,
    last_step: impl FnOnce(&App) -> LastStep,
) -> Judged {
    let steps = ModuleSteps {
        tools: &mut NoModuleTools,
        reviewer: None,
        stored: &[],
    };
    judge_with_modules(bundle, rule_step, steps, last_step)
}

/// The verdict on a bundle from nothing but its bytes, with no solver and no module tool named: past its first step a
/// rule or a module stops this, a step that can't run counting as failed.
pub fn verdict_on(bundle: &[u8], pinned_tools: Vec<PinnedTool>) -> VerdictRecord {
    let judged = judge(
        bundle,
        |_| Judged::stopped_at(RULE_VERDICTS, NO_SOLVER.to_string()),
        |_| LastStep::not_run(),
    );
    verdict_record_of(bundle, judged, pinned_tools)
}

/// The record of what the gate made of a bundle, with the policy sheet of one the loader took (S-POLICY-08), which shows
/// every verdict and what it rests on. No check off the admission path has run on a bundle still here. It reads no
/// clock, variable or machine.
pub fn verdict_record_of(bundle: &[u8], judged: Judged, pinned_tools: Vec<PinnedTool>) -> VerdictRecord {
    let list = |lines: &[&str]| lines.iter().map(ToString::to_string).collect();
    // The kernel's trusted base, and what this bundle's modules call of f64's and f32's, as opaque.
    let mut trusted_base: Vec<String> = list(&TRUSTED_BASE);
    trusted_base.extend(judged.trusted);
    let mut record = VerdictRecord {
        key: VerdictKey {
            bundle: bundle_hash(bundle),
            versions: THIS_RELEASE,
        },
        refused_at: judged.refused_at,
        rules: judged.rules,
        log_positions: Vec::new(),
        compared_with: judged.compared_with,
        basis: Basis {
            pinned_tools,
            trusted_base,
            not_yet_proven: list(&NOT_YET_PROVEN),
            kernel_facts: Vec::new(),
            bounds: judged.bounds,
            steps_not_run: judged.steps_not_run,
        },
        sheet: Vec::new(),
        published: Vec::new(),
        stored: None,
        review: judged.review,
        modules: judged.modules,
    };
    if let Some(admitted) = &judged.admitted {
        let sheet = policy_sheet(&SheetFacts {
            app: &admitted.ir,
            templates: &admitted.templates,
            record: &record,
            off_path: &OffPathFindings::default(),
        });
        record.sheet = sheet.lines();
        record.published = sheet.published_lines();
        if record.is_admitting() {
            let depth = || DepthLeft::of(RECURSION);
            match value_to_ir_bytes(&admitted.ir, depth(), depth()) {
                Ok(stored) => record.stored = Some(stored.as_slice().to_vec()),
                Err(why) => record.refused_at = Some(format!("{PARSE}: {NO_STORED_FORM}: {why:?}")),
            }
        }
    }
    record
}

/// What the review contract asks of a reviewer about one module (S-VERIFY-08).
#[derive(Clone, Copy, Debug)]
pub struct ReviewAsk<'a> {
    pub contract: &'a ModuleContract,
    /// The module's Rust source, as the bundle holds it.
    pub source: &'a str,
    /// The hash of what this ask gives the reviewer, in hex.
    pub input_hash: &'a str,
}

/// The one review seam (D22): a configured reviewer endpoint speaking one review contract, with Jev as the shipped one.
/// It sits at the I/O boundary, since a reviewer is a service outside admission.
pub trait Reviewer {
    /// The reviewer's version: for Jev, its model and question-set versions.
    fn version(&self) -> String;
    /// What it answers of this module, or `None` if no answer came.
    fn review(&mut self, ask: &ReviewAsk<'_>) -> Option<ReviewAnswer>;
}

/// Why a module's own steps did not take it (S-MODULE-08, S-MODULE-03): each says what its author can act on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ModuleStepFailed {
    /// Its source holds what only generated text may, or is not closed in its own place.
    Source(&'static str),
    /// Its source names this, a way to have Verus trust what it did not prove or to reach past its one import.
    Names(&'static str),
    /// What its contract declares has no form the step generates, in words naming which part.
    NoForm(String),
    /// Past the depth the step reads a contract or a constraint to.
    Limit(LimitReached),
    /// A tool the step runs could not run: which, what it was doing, and how it failed.
    CouldNotRun {
        tool: &'static str,
        doing: &'static str,
        kind: String,
    },
    /// A tool ran and did not do what it was run for, with what it said, where it ran taken out.
    Refused {
        tool: &'static str,
        would_not: &'static str,
        said: String,
    },
    /// This run names no prover or toolchain, so the step can't run.
    NoTools,
    /// Nothing here compiles a module for a node.
    NoCompiler,
}

impl fmt::Display for ModuleStepFailed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Source(why) => f.write_str(why),
            Self::Names(escape) => write!(f, "it names {escape}, a way to have Verus trust what it did not prove"),
            Self::NoForm(why) => f.write_str(why),
            Self::Limit(reached) => write!(
                f,
                "its contract or a constraint goes past the limit of {} on {}",
                reached.limit, reached.resource
            ),
            Self::CouldNotRun { tool, doing, kind } => write!(f, "{tool} could not run: {doing} ({kind})"),
            Self::Refused { tool, would_not, said } => write!(f, "{tool} did not {would_not}: {said}"),
            Self::NoTools => f.write_str(NO_MODULE_TOOLS),
            Self::NoCompiler => f.write_str("nothing compiles a module for a node here"),
        }
    }
}

/// A check or a tool that reports in words takes the step's own.
impl From<ModuleStepFailed> for String {
    fn from(failed: ModuleStepFailed) -> Self {
        failed.to_string()
    }
}

impl From<LimitReached> for ModuleStepFailed {
    fn from(reached: LimitReached) -> Self {
        Self::Limit(reached)
    }
}

/// What proves and builds a module, Verus and the one pinned toolchain, which run as processes outside this crate
/// (S-MODULE-03, S-MODULE-08).
pub trait ModuleTools {
    /// Proves this source against this contract and builds it, or says why that failed.
    fn prove_and_build(&mut self, contract: &ModuleContract, source: &str) -> Result<(), ModuleStepFailed>;
    /// What a node runs of the module last built for this contract, compiled for its engine by the pinned compiler, by
    /// the hash a verdict names it under, in hex (S-MODULE-03, C-15).
    fn compile_for_a_node(&mut self, _: &ModuleContract) -> Result<String, ModuleStepFailed> {
        Err(ModuleStepFailed::NoCompiler)
    }
    /// What a verdict names as trusted for this module, its source proved and built: a line for each function of f64's
    /// and f32's the source calls as opaque, with why it is trusted (Sesh, decision 175). None, for tools that give a
    /// module nothing of either.
    fn trusted_calls(&self, _: &ModuleContract, _: &str) -> Vec<String> {
        Vec::new()
    }
}

/// What a bundle's modules are judged with.
pub struct ModuleSteps<'a> {
    pub tools: &'a mut dyn ModuleTools,
    /// The configured reviewer, if one is.
    pub reviewer: Option<&'a mut dyn Reviewer>,
    /// The answers an earlier verdict on this bundle holds, which are read here and never asked again.
    pub stored: &'a [StoredReview],
}

/// The verdict on a bundle whose modules are judged by these steps, the review step among them (S-VERIFY-08), with no
/// solver named.
pub fn verdict_with_modules(bundle: &[u8], pinned_tools: Vec<PinnedTool>, steps: ModuleSteps<'_>) -> VerdictRecord {
    let judged = judge_with_modules(
        bundle,
        |_| Judged::stopped_at(RULE_VERDICTS, NO_SOLVER.to_string()),
        steps,
        |_| LastStep::not_run(),
    );
    verdict_record_of(bundle, judged, pinned_tools)
}
