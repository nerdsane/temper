use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::fmt;

pub use temper_ir::bundle::bundle_of_files;
use temper_ir::encoding::{IR_VERSION, IrVersion, value_to_ir_bytes};
use temper_ir::errors::{LimitReached, SeedStepError};
use temper_ir::hash::{Hash, hex_of, sha256};
use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Sources};
use temper_ir::kinds::module::ModuleContract;
use temper_ir::kinds::policy::{Decision, ReadFields, Statement, What, Who};
use temper_ir::kinds::record::{Field, Record};
use temper_ir::kinds::timer::TimerWhen;
use temper_ir::limits::{DepthLeft, RECURSION};
use temper_ir::values::Name;
use temper_ir::verdict_record::{
    Basis, COMPARED_WITH, ModuleReviews, PinnedTool, ReviewAnswer, ReviewRefusal, RuleVerdict, StoredReview,
    THIS_RELEASE, VerdictKey, VerdictRecord,
};

use temper_step::interpret::{
    FollowOnAdds, actions_it_sends_to, fields_it_sets_on_itself, reaches_out_of_its_app, variants_it_names,
    what_a_follow_on_adds,
};

use crate::checker::basis::{NOT_YET_PROVEN, TRUSTED_BASE};
use crate::evolution::{NOT_CHECKED, compare};
use crate::loader::{
    Admitted, BundleFile, BundleLoadError, LoadRefusal, load_bundle_text, load_verified_source, with_kits,
};
pub use crate::loader::{PARENT, REPLACED, files_of_bundle};
use crate::loader_checks::raising::a_move_that_raises;
use crate::sheet::{OffPathFindings, SheetFacts, policy_sheet};

pub const PARSE: &str = "parse and type-check into canonical IR";
pub const RULE_VERDICTS: &str = "a verdict for every rule";
pub const STORED_RECORDS: &str = temper_ir::verdict_record::STORED_RECORDS;
pub const MODULES: &str = "the modules the spec names, each proved and built from its own source";
pub const REVIEW: &str = "module review";
pub const VACUITY: &str = "the vacuity and seed checks";
const SENDS_NOT_SEARCHED: &str = "a verdict for every rule: the search over sends, of what each record sends and each child \
     with its parent, which runs beside each rule's search: no explorer was named to run it";

pub const STEPS: &[&str] = &[PARSE, RULE_VERDICTS, STORED_RECORDS, MODULES, REVIEW, VACUITY];

const NO_SOLVER: &str = "a verdict for every rule: no solver was named to run, so this step can't run";
const NO_MODULE_TOOLS: &str = "no prover or toolchain was named to run, so this step can't run";
const NOT_TEXT: &str = "parse and type-check into canonical IR: the spec is not UTF-8";
const NO_REVIEWER: &str = "no reviewer is configured, and a bundle with modules needs a pass on each";
const NO_STORED_FORM: &str = "its IR has no canonical bytes for a node to serve";
pub const FIRST_VERSION_COMPARED: &str = "the evolution check against stored records: a first version, its proposal's parent none: compared with no earlier version, since a move commits only under a deployed pointer, so no record, timer or intent is stored; read at no log position";

const NOT_A_BUNDLE: &str =
    "parse and type-check into canonical IR: these bytes open as a bundle of files and are not one";

pub fn bundle_hash(bundle: &[u8]) -> String {
    temper_ir::hash::bundle_hash(bundle)
}

type Loaded = (Admitted, Vec<BundleFile>, Option<String>);

fn load_bundle(bundle: &str) -> Result<Loaded, NotLoaded> {
    load_bundle_text(bundle).map_err(|why| match why {
        BundleLoadError::NotText => NotLoaded::NotText,
        BundleLoadError::NotABundle => NotLoaded::NotABundle,
        BundleLoadError::NoParentHash => NotLoaded::NoParentHash,
        BundleLoadError::Refused(refusal) => NotLoaded::Refused(refusal),
    })
}

/// A bundle as it was given, read as admission reads it: split from the files of the version it replaces, given under
/// `parent/`, which come back beside it, then loaded without its `parent` file.
fn read_given(given: &[u8]) -> Result<(Loaded, Option<Vec<u8>>), NotLoaded> {
    let temper_ir::bundle::Split { bundle, replaced } = temper_ir::bundle::split(given);
    let text = core::str::from_utf8(&bundle).map_err(|_| NotLoaded::NotText)?;
    Ok((load_bundle(text)?, replaced))
}

/// The result of admission's parse step, kept opaque so callers can run parsing concurrently with tool locking.
pub struct ParsedBundle(Result<(Loaded, Option<Vec<u8>>), NotLoaded>);

/// Parses a bundle as admission's first step does, for passing to [`judge_parsed_with_modules`].
pub fn parse_bundle(bundle: &[u8]) -> ParsedBundle {
    ParsedBundle(read_given(bundle))
}

/// The app the one loader makes of a bundle as it was given, as admission reads it, for anyone who replays what
/// admission ran on it, such as `checks/vacuity-and-seeds/seed_input.rs`; or why admission's parse step stops on it.
pub fn admitted_as_given(given: &[u8]) -> Result<Admitted, String> {
    read_given(given)
        .map(|((admitted, ..), _)| admitted)
        .map_err(|not| not.said())
}

enum NotLoaded {
    NotText,
    NotABundle,
    NoParentHash,
    Refused(LoadRefusal),
}

impl NotLoaded {
    /// What admission's parse step says it stopped on.
    fn said(&self) -> String {
        match self {
            Self::NotText => NOT_TEXT.to_string(),
            Self::NotABundle => NOT_A_BUNDLE.to_string(),
            Self::NoParentHash => NO_PARENT_HASH.to_string(),
            Self::Refused(refusal) => {
                let instead = refusal
                    .instead()
                    .map(|instead| format!(": instead, {instead}"))
                    .unwrap_or_default();
                format!("{PARSE}: {refusal:?}{instead}")
            }
        }
    }
}

const UNREAD_PARENT: &str = "the version it replaces was written under the release before and does not parse with this release's library, so nothing of it was compared; this version is admitted over it on its own";

const NO_PARENT_HASH: &str =
    "parse and type-check into canonical IR: its parent file names no bundle's hash, in lower-case hex";

/// The version a bundle replaces: its app, if this release's library parses it, and its bundle's hash.
type Replaced = (Option<App>, Vec<u8>);

fn the_version_replaced(named: Option<&str>, replaced: Option<&[u8]>) -> Result<Option<Replaced>, NotOverStored> {
    let (named, replaced) = match (named, replaced) {
        (None, None) => return Ok(None),
        (None, Some(_)) => {
            return Err(NotOverStored(format!(
                "these bytes hold the files of a version they replace under {REPLACED}, and the bundle names no version it replaces in a {PARENT} file"
            )));
        }
        (Some(named), None) => {
            return Err(NotOverStored(format!(
                "this version names {named} as the version it replaces, and admission was given none of that version's files to compare it with: give them under {REPLACED}, as that version was proposed"
            )));
        }
        (Some(named), Some(replaced)) => (named, replaced),
    };
    // The version it replaces was hashed by the release that admitted it, at that release's encoding version, which
    // its pointer still names after any number of bumps (temper-stores re-stores its app under the same hash). The
    // version is only the hash's first eight bytes (`bytes_under`), so a match at any version binds these files to that
    // hash as surely as one at this version.
    let hashed = |version: &IrVersion| temper_ir::hash::bundle_hash_under(*version, replaced);
    if !(1..=IR_VERSION.0)
        .rev()
        .any(|version| hashed(&IrVersion(version)) == named)
    {
        let given = temper_ir::hash::bundle_hash(replaced);
        return Err(NotOverStored(format!(
            "the files given under {REPLACED} as the version it replaces hash to {given}, and this version names {named}: give that version's files as it was proposed"
        )));
    }
    let hash = Hash::of_hex(named).map(|hash| hash.0.to_vec()).unwrap_or_default();
    // Its hash pins the bytes admission read, so its spec's generated part is read as admitted, not regenerated by
    // this build: a version admitted before the generator changed loads as it was (043098c3f).
    let Ok(admitted) = load_verified_source(named, replaced) else {
        // A version written under the release before (S-EVOLVE-04) is Quint against that release's library, which
        // today's loader may not parse (integration-pieces changed Destination and Secret). Rita, 27 Nov 2026 ("edit
        // freely like v1"): the new version is admitted over it, valid on its own, with nothing compared.
        if hashed(&IR_VERSION) != named {
            return Ok(Some((None, hash)));
        }
        return Err(NotOverStored(format!(
            "the version it replaces, {named}, does not load through the one loader"
        )));
    };
    Ok(Some((Some(admitted), hash)))
}

pub struct Judged {
    pub refused_at: Option<String>,
    pub rules: Vec<RuleVerdict>,
    pub bounds: Vec<String>,
    pub steps_not_run: Vec<String>,
    pub admitted: Option<Admitted>,
    pub review: ModuleReviews,
    pub modules: Vec<String>,
    /// Each module's line, `<name> <hash>`, with what its compiler gave under that hash, for the last step.
    pub compiled: Vec<(String, Vec<u8>)>,
    pub trusted: Vec<String>,
    pub compared_with: Option<String>,
    /// What a rule's proof assumes the kernel does, each fact once, as the record's basis names it.
    pub kernel_facts: Vec<String>,
}

impl Judged {
    /// Refused at this step, with it and every step after it not run, and the rest as past the rules for no rules.
    pub fn stopped_at(step: &str, why: String) -> Self {
        Judged {
            refused_at: Some(why),
            steps_not_run: STEPS
                .iter()
                .skip_while(|listed| **listed != step)
                .map(ToString::to_string)
                .collect(),
            ..Self::past_the_rules(Vec::new(), Vec::new())
        }
    }

    pub fn past_the_rules(rules: Vec<RuleVerdict>, bounds: Vec<String>) -> Self {
        Judged {
            refused_at: None,
            rules,
            bounds,
            steps_not_run: [VACUITY].map(ToString::to_string).to_vec(),
            admitted: None,
            review: ModuleReviews::default(),
            modules: Vec::new(),
            compiled: Vec::new(),
            trusted: Vec::new(),
            compared_with: None,
            kernel_facts: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LastStep {
    pub refused: Option<String>,
    pub bounds: Vec<String>,
    pub whole: bool,
}

/// Every step before the last ran and passed, or this would not be asked, so the last is the one step not run until it
/// runs: refused, or whole.
fn after_the_last(mut judged: Judged, last: LastStep) -> Judged {
    judged.bounds.extend(last.bounds);
    if last.refused.is_some() || last.whole {
        judged.steps_not_run.clear();
    }
    if let Some(why) = last.refused {
        judged.refused_at = Some(format!("{VACUITY}: {why}"));
    }
    judged
}

pub type VacuityAnswer = Result<Vec<String>, SeedStepError>;

/// Read-only seed runner passed from the gate into [`ModuleTools::ahead`] so module builds and seed simulation share
/// one source of truth for the bundle hash and seed program.
pub type SeedRunner<'a> = dyn Fn(&App, &[(&str, &[u8])]) -> Option<VacuityAnswer> + Sync + 'a;

/// Answers for the last step that [`ModuleTools::ahead`] already computed beside the module proofs.
#[derive(Default)]
pub struct PrecomputedLast {
    pub vacuity: Option<VacuityAnswer>,
    pub seeds: Option<VacuityAnswer>,
}

enum RuleStep<'a, F> {
    Once(F),
    Sync(&'a (dyn Fn(&App) -> Judged + Sync)),
}

fn judge_loaded<F: FnOnce(&App) -> Judged>(
    (app, parent): (&App, Option<&Parent<'_>>),
    sources: &[BundleFile],
    rule_step: RuleStep<'_, F>,
    (steps, run_seeds, last_step): (
        ModuleSteps<'_>,
        &SeedRunner<'_>,
        impl FnOnce(&App, &[(String, Vec<u8>)], PrecomputedLast) -> LastStep,
    ),
) -> Judged {
    if let Some(raises) = a_move_that_raises(app) {
        return Judged::stopped_at(RULE_VERDICTS, format!("{RULE_VERDICTS}: the raising proof: {raises:?}"));
    }
    let (prepared, judged, ran_ahead) = match rule_step {
        RuleStep::Once(run_rules) => (None, run_rules(app), false),
        RuleStep::Sync(run_rules) if !app.module_contracts.is_empty() => match prepare_modules(app, sources) {
            Ok(prepared) => {
                let ahead: Vec<(&ModuleContract, &str)> = prepared
                    .iter()
                    .map(|(contract, _, _, built)| (*contract, built.as_str()))
                    .collect();
                let judged = steps.tools.ahead_with_rules(app, &ahead, run_seeds, run_rules);
                (Some(Ok(prepared)), judged, true)
            }
            Err(failed) => (Some(Err(failed)), run_rules(app), false),
        },
        RuleStep::Sync(run_rules) => (None, run_rules(app), false),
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
    let (judged, precomputed) = if app.module_contracts.is_empty() {
        (judged, PrecomputedLast::default())
    } else {
        let Judged {
            rules,
            bounds,
            compared_with,
            kernel_facts,
            ..
        } = judged;
        let prepared = prepared.unwrap_or_else(|| prepare_modules(app, sources));
        let (module_step, precomputed) = judge_modules_prepared(app, prepared, steps, run_seeds, ran_ahead);
        (
            Judged {
                rules,
                bounds,
                compared_with,
                kernel_facts,
                ..module_step
            },
            precomputed,
        )
    };
    if judged.refused_at.is_some() {
        return judged;
    }
    let last = last_step(app, &judged.compiled, precomputed);
    after_the_last(judged, last)
}

/// Why a version does not go over the records stored under the version it replaces, in words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotOverStored(pub String);

pub struct Parent<'a> {
    pub app: &'a App,
    pub hash: &'a [u8],
}

const STRANDS_REFUSED: &str = "no pass after a deploy sends a stranded record to Quarantine yet, so a stored record that strands under this version is read as it is";

pub fn compared_with(app: &App, parent: &Parent<'_>) -> Result<Vec<String>, NotOverStored> {
    let compared = compare(parent.app, app, parent.hash);
    let mut said: Vec<String> = compared.refused.iter().map(|refused| refused.says()).collect();
    if !compared.strands.is_empty() {
        said.push(STRANDS_REFUSED.to_string());
        said.extend(compared.strands.iter().map(|strand| strand.says()));
    }
    if !said.is_empty() {
        return Err(NotOverStored(format!("{STORED_RECORDS}: {}", said.join("; "))));
    }
    let parent_hash = hex_of(parent.hash);
    Ok(alloc::vec![format!(
        "{COMPARED_WITH}{parent_hash}: every status, field, timer and action its records, timers and intents can hold is this version's, no type changes its group or gains a unique key; its rules are proved of this version on its own, and whether a new or changed rule holds of every state the old version allowed is not checked; not checked: {NOT_CHECKED}"
    )])
}

const OVER_CONVERTERS: &str = "the version this replaces declares converters, and the kernel converts a record only by the served version's converter from the version that last wrote it, so a record those converters had not yet taken reaches this version unconverted";

const ADMITTED_AS_CHANGED: &str = "admitted as it changes the version it replaces (Rita, 27 Nov 2026: agents edit apps freely, approval comes later), with what changed";

const KEPT_AND_REACHED: &str = "every status, field, timer and action its records, timers and intents can hold is this version's, and no type changes its group or gains a unique key; this version keeps each type's fields, with their marks and initial values, its status field and its unique keys, every action and timer of that one as it was, and its rules, its policy only widens, and no move of its own leaves a status that one left final, so every state that one reaches, as each stored record is, this one reaches, where the rule step admitted those rules, and a stored record that could move under that one still can; not checked: whether a stored record that could not move under that one, though its status has an outgoing move, ever can, which is that version's own and needs the prover over it; no stored record was counted or read, so none is listed; read at no log position";

const OFF_A_FINAL_STATUS: &str = "the old version left it final, so a stored record there now has an outgoing move, and whether it can ever take it needs the prover over both versions, which has not landed, so it is not checked";

fn statuses_it_leaves(action: &Action) -> &[Name] {
    match &action.sources {
        Sources::Absent | Sources::Imported => &[],
        Sources::Statuses(statuses) | Sources::Opening(statuses) => statuses,
    }
}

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
            for (field, value) in fields_it_sets_on_itself(action) {
                named.push(Added::Field(record.clone(), field.clone()));
                if Some(field) == status_field {
                    let entered = variants_it_names(value).into_iter();
                    named.extend(entered.map(|status| Added::Status(record.clone(), status)));
                }
            }
            for follow_on in &action.follow_ons {
                named.extend(
                    what_a_follow_on_adds(action, follow_on)
                        .into_iter()
                        .map(|adds| match adds {
                            FollowOnAdds::Record(made) => Added::Record(made.clone()),
                            FollowOnAdds::Action(on, next) => Added::Action(on.clone(), next.clone()),
                            FollowOnAdds::Timer(timer) => Added::Timer(timer.clone()),
                        }),
                );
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

fn over_the_parent(app: &App, parent: &Parent<'_>, judged: Judged) -> Judged {
    let Judged {
        rules,
        mut bounds,
        kernel_facts,
        ..
    } = judged;
    // Rita, 27 Nov 2026 ("edit freely like v1"): a version valid on its own goes live over the version it replaces,
    // refused for nothing it changes and held for no one. What the evolution step finds is written in the verdict.
    // That includes a change whose stored records this version can't read soundly (a field's type changed with no
    // converter, a status or type dropped, a type regrouped or given a unique key):
    // it is admitted, and those records may read wrongly or go to Quarantine until approval or migration lands.
    let mut changed = not_additive(parent.app, app);
    if let Err(NotOverStored(why)) = compared_with(app, parent) {
        let opening = format!("{STORED_RECORDS}: ");
        changed.push(why.strip_prefix(&opening).unwrap_or(&why).to_string());
    }
    if !parent.app.converters.is_empty() {
        changed.push(OVER_CONVERTERS.to_string());
    }
    changed.extend(moves_off_a_final_status(parent.app, app));
    if app.rules != parent.app.rules {
        changed.push("a rule is new or changed, and is proved of this version alone".to_string());
    }
    let concerns = concerns(parent.app, app);
    if concerns.len() > 1 {
        let groups: Vec<String> = concerns.iter().map(|group| format!("[{}]", group.join(", "))).collect();
        changed.push(format!(
            "it adds groups linked by no reference among them: {}",
            groups.join(" ")
        ));
    }
    let why = if changed.is_empty() {
        KEPT_AND_REACHED.to_string()
    } else {
        format!("{ADMITTED_AS_CHANGED}: {}", changed.join("; "))
    };
    bounds.push(format!("{COMPARED_WITH}{}: {why}", hex_of(parent.hash)));
    Judged {
        compared_with: Some(hex_of(parent.hash)),
        kernel_facts,
        ..Judged::past_the_rules(rules, bounds)
    }
}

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
        if now.follow_ons.iter().any(reaches_out_of_its_app) {
            let name = now.name.as_str();
            taken.push(format!(
                "the new action {name} calls out, messages another app or calls a module"
            ));
        }
    }
    if old.imports != new.imports {
        taken.push("its imports change".to_string());
    }
    if old.integrations != new.integrations {
        taken.push("its outside destinations change".to_string());
    }
    if old.limits != new.limits {
        taken.push("its limits change".to_string());
    }
    taken
}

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

fn source_named<'a>(contract: &ModuleContract, files: &'a [BundleFile]) -> Option<&'a str> {
    let named = files
        .iter()
        .find(|file| sha256(file.text.as_bytes()).0.as_slice() == contract.source_hash.as_slice());
    named.map(|file| file.text.as_str())
}

fn review_input_hash(contract: &ModuleContract, source: &str) -> Option<String> {
    let depth = || DepthLeft::of(RECURSION);
    let contract_bytes = value_to_ir_bytes(contract, depth(), depth()).ok()?;
    let mut input = contract_bytes.as_slice().to_vec();
    input.extend_from_slice(source.as_bytes());
    Some(sha256(&input).hex())
}

fn on_one_line(text: &str) -> String {
    text.replace(['\n', '\r'], " ")
}

type PreparedModule<'a> = (&'a ModuleContract, &'a str, String, String);

/// Pre-validates every module's source, review hash, and kits in memory before starting parallel proof/build/vacuity
/// work, so broken bundles refuse immediately without wasting tool invocations.
fn prepare_modules<'a>(app: &'a App, sources: &'a [BundleFile]) -> Result<Vec<PreparedModule<'a>>, String> {
    let mut prepared = Vec::with_capacity(app.module_contracts.len());
    for contract in &app.module_contracts {
        let name = contract.name.as_str();
        let Some(source) = source_named(contract, sources) else {
            return Err(format!("{MODULES}: {name}: the bundle holds no source of it"));
        };
        let Some(input_hash) = review_input_hash(contract, source) else {
            return Err(format!("{MODULES}: {name}: its contract has no bytes to review"));
        };
        // What is proved and built is the source with its kits pasted in; the review reads what the author wrote.
        let built = with_kits(source, sources).map_err(|why| format!("{MODULES}: {name}: {why}"))?;
        prepared.push((contract, source, input_hash, built));
    }
    Ok(prepared)
}

fn judge_modules_prepared(
    app: &App,
    prepared: Result<Vec<PreparedModule<'_>>, String>,
    steps: ModuleSteps<'_>,
    run_seeds: &SeedRunner<'_>,
    ran_ahead: bool,
) -> (Judged, PrecomputedLast) {
    let ModuleSteps {
        tools,
        mut reviewer,
        stored,
    } = steps;
    let prepared = match prepared {
        Ok(prepared) => prepared,
        Err(why) => return (Judged::stopped_at(MODULES, why), PrecomputedLast::default()),
    };
    let mut asks = Vec::new();
    let (mut compiled, mut held) = (Vec::new(), Vec::new());
    let mut trusted = Vec::new();
    if !ran_ahead {
        let ahead: Vec<(&ModuleContract, &str)> = prepared
            .iter()
            .map(|(contract, _, _, built)| (*contract, built.as_str()))
            .collect();
        tools.ahead(app, &ahead, run_seeds);
    }
    for (contract, source, input_hash, built) in prepared {
        let name = contract.name.as_str();
        if let Err(why) = tools.prove_and_build(contract, &built) {
            return (
                Judged::stopped_at(MODULES, format!("{MODULES}: {name}: {}", on_one_line(&why.to_string()))),
                PrecomputedLast::default(),
            );
        }
        match tools.compile_for_a_node(contract) {
            Ok((hash, bytes)) => {
                held.push((format!("{name} {hash}"), bytes));
                compiled.push(format!("{name} {hash}"));
                trusted.extend(tools.trusted_calls(contract, &built));
            }
            Err(why) => {
                return (
                    Judged::stopped_at(MODULES, format!("{MODULES}: {name}: {}", on_one_line(&why.to_string()))),
                    PrecomputedLast::default(),
                );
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
    let (modules, compiled, trusted) = if refused_at.is_none() {
        (compiled, held, trusted)
    } else {
        (Vec::new(), Vec::new(), Vec::new())
    };
    let precomputed = if refused_at.is_none() {
        tools.take_precomputed()
    } else {
        PrecomputedLast::default()
    };
    (
        Judged {
            refused_at,
            rules: Vec::new(),
            bounds: Vec::new(),
            steps_not_run,
            admitted: None,
            review,
            modules,
            compiled,
            trusted,
            compared_with: None,
            kernel_facts: Vec::new(),
        },
        precomputed,
    )
}

fn rejections_said(review: &ModuleReviews) -> Vec<(String, String)> {
    let rejected = review.answers.iter().filter_map(|one| match &one.answer {
        ReviewAnswer::Pass => None,
        ReviewAnswer::Reject { reasons } => Some((one.module.clone(), on_one_line(&reasons.join(", ")))),
    });
    rejected.collect()
}

struct NoModuleTools;

impl ModuleTools for NoModuleTools {
    fn prove_and_build(&mut self, _: &ModuleContract, _: &str) -> Result<(), ModuleStepFailed> {
        Err(ModuleStepFailed::NoTools)
    }
}

fn judge_parsed_inner<F: FnOnce(&App) -> Judged>(
    parsed: ParsedBundle,
    rule_step: RuleStep<'_, F>,
    steps: ModuleSteps<'_>,
    run_seeds: &SeedRunner<'_>,
    last_step: impl FnOnce(&App, &[(String, Vec<u8>)], PrecomputedLast) -> LastStep,
) -> Judged {
    match parsed.0 {
        Err(not) => Judged::stopped_at(PARSE, not.said()),
        Ok(((admitted, sources, named), replaced)) => {
            let replaced = match the_version_replaced(named.as_deref(), replaced.as_deref()) {
                Ok(replaced) => replaced,
                Err(NotOverStored(why)) => {
                    return Judged::stopped_at(RULE_VERDICTS, format!("{STORED_RECORDS}: {why}"));
                }
            };
            let parent = replaced
                .as_ref()
                .and_then(|(app, hash)| app.as_ref().map(|app| Parent { app, hash }));
            let mut judged = judge_loaded(
                (&admitted.ir, parent.as_ref()),
                &sources,
                rule_step,
                (steps, run_seeds, last_step),
            );
            if let Some((None, hash)) = &replaced
                && judged.refused_at.is_none()
            {
                judged.bounds.retain(|bound| bound != FIRST_VERSION_COMPARED);
                judged
                    .bounds
                    .push(format!("{COMPARED_WITH}{}: {UNREAD_PARENT}", hex_of(hash)));
                judged.compared_with = Some(hex_of(hash));
            }
            Judged {
                admitted: Some(admitted),
                ..judged
            }
        }
    }
}

/// The last step is told each module line the module step wrote, `<name> <hash>`, with what was compiled under it, and
/// any vacuity or seed results already computed while modules ran.
pub fn judge_with_modules(
    bundle: &[u8],
    rule_step: impl FnOnce(&App) -> Judged,
    steps: ModuleSteps<'_>,
    run_seeds: &SeedRunner<'_>,
    last_step: impl FnOnce(&App, &[(String, Vec<u8>)], PrecomputedLast) -> LastStep,
) -> Judged {
    judge_parsed_inner(
        parse_bundle(bundle),
        RuleStep::Once(rule_step),
        steps,
        run_seeds,
        last_step,
    )
}

/// Same as [`judge_with_modules`], taking an already-parsed bundle and a `Sync` rule step so module proofs, builds,
/// vacuity, and seeds can overlap with rule verification while preserving refusal precedence and deferring all store
/// writes until rules pass.
pub fn judge_parsed_with_modules(
    parsed: ParsedBundle,
    rule_step: &(dyn Fn(&App) -> Judged + Sync),
    steps: ModuleSteps<'_>,
    run_seeds: &SeedRunner<'_>,
    last_step: impl FnOnce(&App, &[(String, Vec<u8>)], PrecomputedLast) -> LastStep,
) -> Judged {
    judge_parsed_inner::<fn(&App) -> Judged>(parsed, RuleStep::Sync(rule_step), steps, run_seeds, last_step)
}

pub fn judge(
    bundle: &[u8],
    rule_step: impl FnOnce(&App) -> Judged,
    last_step: impl FnOnce(&App, &[(String, Vec<u8>)]) -> LastStep,
) -> Judged {
    let steps = ModuleSteps {
        tools: &mut NoModuleTools,
        reviewer: None,
        stored: &[],
    };
    judge_with_modules(bundle, rule_step, steps, &|_, _| None, |app, modules, _| {
        last_step(app, modules)
    })
}

/// The rules' step with no solver and no explorer named: an app with a rule stops there, and one with none goes past it.
fn without_tools(app: &App) -> Judged {
    if app.rules.is_empty() {
        return Judged::past_the_rules(Vec::new(), Vec::new());
    }
    Judged::stopped_at(RULE_VERDICTS, NO_SOLVER.to_string())
}

/// What a verdict with no explorer named says of an app with no rule whose moves send, or with a child record: the
/// rules' step searches the sends beside its rules, a child with its parent among them, and here nothing searched them.
/// With no rule, the rules' step stops before it runs only on a move that raises, and is then listed as not run whole.
fn unsearched(mut judged: Judged) -> Judged {
    let sends = |app: &App| app.actions.iter().any(|one| !actions_it_sends_to(one).is_empty());
    let child = |app: &App| app.records.iter().any(|one| one.parent.is_some());
    let unruled = |app: &App| app.rules.is_empty() && (sends(app) || child(app)) && a_move_that_raises(app).is_none();
    let unsearched = judged.admitted.as_ref().is_some_and(|admitted| unruled(&admitted.ir));
    if unsearched {
        judged.steps_not_run.insert(0, SENDS_NOT_SEARCHED.to_string());
    }
    judged
}

pub fn verdict_on(bundle: &[u8], pinned_tools: Vec<PinnedTool>) -> VerdictRecord {
    let judged = judge(bundle, without_tools, |_, _| LastStep::default());
    verdict_record_of(bundle, unsearched(judged), pinned_tools)
}

pub fn verdict_record_of(bundle: &[u8], judged: Judged, pinned_tools: Vec<PinnedTool>) -> VerdictRecord {
    let list = |lines: &[&str]| lines.iter().map(ToString::to_string).collect();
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
            kernel_facts: judged.kernel_facts,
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
        // The last refusal there is comes first, so the sheet says what the record decided.
        if record.is_admitting() {
            let depth = || DepthLeft::of(RECURSION);
            match value_to_ir_bytes(&admitted.ir, depth(), depth()) {
                Ok(stored) => record.stored = Some(stored.as_slice().to_vec()),
                Err(why) => record.refused_at = Some(format!("{PARSE}: {NO_STORED_FORM}: {why:?}")),
            }
        }
        let sheet = policy_sheet(&SheetFacts {
            app: &admitted.ir,
            templates: &admitted.templates,
            record: &record,
            off_path: &OffPathFindings::default(),
        });
        record.sheet = sheet.lines();
        record.published = sheet.published_lines();
    }
    record
}

#[derive(Clone, Copy, Debug)]
pub struct ReviewAsk<'a> {
    pub contract: &'a ModuleContract,
    pub source: &'a str,
    pub input_hash: &'a str,
}

pub trait Reviewer {
    fn version(&self) -> String;
    fn review(&mut self, ask: &ReviewAsk<'_>) -> Option<ReviewAnswer>;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ModuleStepFailed {
    Source(&'static str),
    Names(&'static str),
    NoForm(String),
    Limit(LimitReached),
    CouldNotRun {
        tool: &'static str,
        doing: &'static str,
        kind: String,
    },
    Refused {
        tool: &'static str,
        would_not: &'static str,
        said: String,
    },
    NoTools,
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

pub trait ModuleTools {
    /// Told, before the first, the app and each module this step will prove and build, with what it will be handed of
    /// each, plus the gate's read-only seed runner: tools may start on them all at once, and may run the app's vacuity
    /// and seed checks beside them, so long as each call after answers as it would have alone.
    fn ahead(&mut self, _app: &App, _modules: &[(&ModuleContract, &str)], _run_seeds: &SeedRunner<'_>) {}
    /// Like [`Self::ahead`], also running `rule_step` concurrently while deferring all store writes (`Kept`, `out`,
    /// `.artefact`) until `prove_and_build` / `compile_for_a_node` run after `rule_step` passes.
    fn ahead_with_rules(
        &mut self,
        app: &App,
        modules: &[(&ModuleContract, &str)],
        run_seeds: &SeedRunner<'_>,
        rule_step: &(dyn Fn(&App) -> Judged + Sync),
    ) -> Judged {
        let judged = rule_step(app);
        if judged.refused_at.is_none() && !modules.is_empty() {
            self.ahead(app, modules, run_seeds);
        }
        judged
    }
    /// Last-step answers if [`Self::ahead`] already ran them for this app.
    fn take_precomputed(&mut self) -> PrecomputedLast {
        PrecomputedLast::default()
    }
    fn prove_and_build(&mut self, contract: &ModuleContract, source: &str) -> Result<(), ModuleStepFailed>;
    /// What was compiled of this module for a node: the hash its verdict names it by, and the bytes under that hash.
    fn compile_for_a_node(&mut self, _: &ModuleContract) -> Result<(String, Vec<u8>), ModuleStepFailed> {
        Err(ModuleStepFailed::NoCompiler)
    }
    fn trusted_calls(&self, _: &ModuleContract, _: &str) -> Vec<String> {
        Vec::new()
    }
}

pub struct ModuleSteps<'a> {
    pub tools: &'a mut dyn ModuleTools,
    pub reviewer: Option<&'a mut dyn Reviewer>,
    pub stored: &'a [StoredReview],
}

pub fn verdict_with_modules(bundle: &[u8], pinned_tools: Vec<PinnedTool>, steps: ModuleSteps<'_>) -> VerdictRecord {
    let judged = judge_with_modules(bundle, without_tools, steps, &|_, _| None, |_, _, _| {
        LastStep::default()
    });
    verdict_record_of(bundle, unsearched(judged), pinned_tools)
}
