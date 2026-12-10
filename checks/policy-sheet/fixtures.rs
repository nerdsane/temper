//! `checks/49-policy-sheet` (S-POLICY-08): the sheet, read back from the loader, destination, install checks and journal.
//!
//! What this can't see: the route that serves the sheet, which waits on `crates/temper-api`, and the checks off the
//! admission path, of which neither runs yet. Their findings are held only to how the sheet shows them.
//!
//! The script builds this file alone, as a program. Exit 1 is a broken promise and exit 2 that this could not run.

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::Path;
use std::process::ExitCode;

use temper_admission::gate::{verdict_on, verdict_with};
use temper_admission::rules::explore_rules;
use temper_admission::solvers::Tools;
use temper_admission::store::record_text;
use temper_check::explorer::Budget;
use temper_check::gate::{Judged, bundle_of_files, verdict_record_of};
use temper_check::loader::{Admitted, BundleFile, LoadRefusal, generate_marked_part, load};
use temper_check::loader_checks::{Ceilings, Problem};
use temper_check::sheet::{
    FromState, MoveCell, OffPathFindings, PolicySheet, ReadOf, SheetFacts, ToState, Transition, policy_sheet,
};
use temper_ir::kinds::action::{FollowOn, Sources};
use temper_ir::kinds::integration::Integration;
use temper_ir::kinds::expr::{BinaryOp, BindOp, Expr};
use temper_ir::kinds::policy::{ActionRef, Decision, GroupRef, Grantable, RoleRef, Who};
use temper_ir::kinds::principal::{CallerKind, Cause, Principal};
use temper_ir::kinds::App;
use temper_ir::limits::{DESTINATION_DEADLINE_CEILING, POLICY_WORK};
use temper_ir::values::{Int, Name, OpaqueId, Time, Type, Value};
use temper_ir::verdict_record::{Basis, PinnedTool, RuleOutcome, RuleVerdict, THIS_RELEASE, VerdictKey, VerdictRecord};
use temper_kernel::policy::{
    ActingFor, Authority, HeldGrant, PolicyAnswer, Authorizer, PolicyRequest, ReadAnswer, ReadRequest,
    RequestPrincipal, RequestResource,
};
use temper_policy::CedarAuthorizer;
use temper_step::interpret::actions_it_sends_to;
use temper_step::interpret::printed_form::printed;

const CONTACTS: &str = "checks/policy-sheet/contacts";
const COUNTER: &str = "checks/admission-binary/app.qnt";
const ALL_PROVEN: &str = "checks/explorer/gate_apps/all_proven.qnt";
const LAMPS: &str = "checks/explorer/gate_apps/lamps.qnt";
/// An app with no rule whose moves send.
const SENDER: &str = "checks/quint-skin/forms/sender.qnt";
/// An app with no rule and no send whose lines are children of its orders.
const CHILD_OF: &str = "checks/policy-sheet/child-of.qnt";
/// Every sample bundle: what uses every form the library lists, and what stays small.
const SAMPLES: [&str; 9] = [
    CONTACTS,
    COUNTER,
    ALL_PROVEN,
    LAMPS,
    "checks/explorer/gate_apps/every_operator.qnt",
    "checks/kernel-generic/registry/registry.qnt",
    "checks/quint-skin/shop",
    "checks/quint-skin/forms/forms.qnt",
    "checks/quint-skin/apps/statechart.qnt",
];

fn ceilings() -> Ceilings {
    Ceilings {
        destination_deadline: DESTINATION_DEADLINE_CEILING.value(),
    }
}

fn name(text: &str) -> Name {
    Name::parse(text).expect("a name in this fixture is a name")
}

fn id(text: &str) -> OpaqueId {
    OpaqueId::new(text.to_owned())
}

/// A spec's text, with its marked part written by the one generator, as an author's tool does.
fn spec_of(path: &str) -> Result<String, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    generate_marked_part(&text).map_err(|refusal| format!("{path}: {refusal:?}"))
}

/// A bundle's files: a file that is a spec alone, or a directory holding one and its modules' sources.
fn bundle_at(path: &str) -> Result<Vec<BundleFile>, String> {
    let at = Path::new(path);
    if !at.is_dir() {
        return Ok(vec![BundleFile {
            path: path.to_owned(),
            text: spec_of(path)?,
        }]);
    }
    let mut names = Vec::new();
    for entry in fs::read_dir(at).map_err(|e| format!("{path}: {e}"))? {
        names.push(entry.map_err(|e| format!("{path}: {e}"))?.path());
    }
    names.sort();
    let mut files = Vec::new();
    for found in names {
        let shown = found.display().to_string();
        if found.extension().is_some_and(|extension| extension == "qnt") {
            files.push(BundleFile {
                text: spec_of(&shown)?,
                path: shown,
            });
        } else if found.extension().is_some_and(|extension| extension == "rs") {
            files.push(BundleFile {
                text: fs::read_to_string(&found).map_err(|e| format!("{shown}: {e}"))?,
                path: shown,
            });
        }
    }
    Ok(files)
}

fn loaded(path: &str) -> Result<Admitted, String> {
    let files = bundle_at(path)?;
    load(&files, &ceilings()).map_err(|refusal| format!("{path}: {refusal:?}"))
}

/// A record of a verdict on an app, naming this outcome for each of its rules.
fn record_giving(app: &App, outcome: RuleOutcome) -> VerdictRecord {
    VerdictRecord {
        key: VerdictKey {
            bundle: "bundle-of-this-fixture".to_owned(),
            versions: THIS_RELEASE,
        },
        refused_at: None,
        rules: app
            .rules
            .iter()
            .map(|rule| RuleVerdict {
                rule: rule.name.as_str().to_owned(),
                outcome,
            })
            .collect(),
        log_positions: Vec::new(),
        compared_with: None,
        basis: Basis::default(),
        sheet: Vec::new(),
        published: Vec::new(),
        stored: None,
        review: temper_ir::verdict_record::ModuleReviews::default(),
        modules: Vec::new(),
    }
}

fn sheet_of(admitted: &Admitted, record: &VerdictRecord, off_path: &OffPathFindings) -> PolicySheet {
    policy_sheet(&SheetFacts {
        app: &admitted.ir,
        templates: &admitted.templates,
        record,
        off_path,
    })
}

struct Findings(Vec<String>);

impl Findings {
    fn check(&mut self, holds: bool, what: impl Into<String>) {
        if !holds {
            self.0.push(what.into());
        }
    }
}

fn has_line(lines: &[String], line: &str) -> bool {
    lines.iter().any(|one| one == line)
}

/// Is there a table row with these cells, in this order, all of it?
fn has_row(lines: &[String], cells: &[&str]) -> bool {
    has_line(lines, &format!("| {} |", cells.join(" | ")))
}

fn transition(from: FromState, action: &str, to: ToState) -> Transition {
    Transition {
        from,
        action: name(action),
        to,
    }
}

fn status(which: &str) -> FromState {
    FromState::Status(name(which))
}

fn to(which: &str) -> ToState {
    ToState::Status(name(which))
}

/// The fixture app's sheet, section by section, in the order the entry lists them.
fn the_sections_say_what_the_app_declares(found: &mut Findings) -> Result<(), String> {
    let admitted = loaded(CONTACTS)?;
    let record = record_giving(&admitted.ir, RuleOutcome::Proven);
    let sheet = sheet_of(&admitted, &record, &OffPathFindings::default());
    let lines = sheet.lines();

    // Its state diagram, with the superstates the spec names.
    let diagram = sheet
        .diagrams
        .iter()
        .find(|diagram| diagram.record == name("Contact"))
        .ok_or("the sheet has no diagram of Contact")?;
    for edge in [
        transition(FromState::Absent, "add", to("Draft")),
        transition(status("Draft"), "activate", to("Active")),
        transition(status("Active"), "pause", to("Paused")),
        // A move that can go two ways shows both.
        transition(status("Paused"), "resume", to("Active")),
        transition(status("Paused"), "resume", to("Paused")),
        // A move that computes its status says so, names each status an arm of it names, and no status it can't
        // vouch for.
        transition(status("Paused"), "restore", to("Active")),
        transition(status("Paused"), "restore", ToState::Computed),
        transition(status("Active"), "retire", to("Retired")),
        // A move that writes no status stays where it is.
        transition(status("Active"), "push", to("Active")),
    ] {
        found.check(diagram.transitions.contains(&edge), format!("no edge {edge:?} in {:?}", diagram.transitions));
    }
    for line in [
        "    [*] --> Draft: add",
        "    Draft --> Active: activate",
        "    Paused --> Active: restore",
        "    Paused --> computed_by_the_move: restore",
        "    Retired --> [*]",
    ] {
        found.check(has_line(&lines, line), format!("the diagram has no line {line:?}"));
    }
    found.check(
        has_line(&lines, "Superstate Open: Draft, Active, Paused."),
        "the sheet names no superstate Open as its set of statuses",
    );
    found.check(
        has_row(&lines, &["Retired", "yes", "Nothing more happens to it."]),
        "the final status has no row saying what it says",
    );
    found.check(has_row(&lines, &["Active", "no", ""]), "a status no action ends has no row");

    // Every import with its pinned contract, and every action the app publishes.
    found.check(
        has_row(&lines, &["billing", "app-billing", "invoice (amount: int, who: ErasedValue \\| PersonalValue(text) (personal))"]),
        format!("the import billing does not show its pinned contract: {:?}", sheet.imports),
    );
    found.check(
        has_row(&lines, &["partner", "app-partner", "an alias only, with no message inputs"]),
        "an import with no inputs does not say it gives only an alias",
    );
    found.check(
        has_row(&lines, &["add", "Contact", "email: text (personal)", ""]),
        format!("the published action add does not show its shape: {:?}", sheet.published),
    );
    let published: Vec<&str> = sheet.published.iter().map(|action| action.action.as_str()).collect();
    found.check(published == ["add"], format!("only add is published, and the sheet says {published:?}"));
    found.check(
        sheet.published_lines().iter().all(|line| lines.contains(line)),
        "what anyone with the id may read is not what the sheet says",
    );

    // A table of action by principal by from-state.
    for cells in [
        ["add", "any person, guests included", "absent", "permit"],
        ["activate", "group staff", "Draft", "permit"],
        ["retire", "role manager", "Draft", "permit"],
        ["retire", "role manager", "Paused", "permit"],
        ["retire", "role temp", "Active", "forbid"],
        ["share", "the app's owners", "Active", "permit"],
        ["pause", "this app itself, for work with no person behind it", "Active", "permit"],
        ["pause", "the app imported as partner", "Active", "permit"],
        ["tidy", "no one: no statement names it", "Active", "forbid"],
    ] {
        found.check(has_row(&lines, &cells), format!("the table of moves has no row {cells:?}"));
    }
    let under_a_condition = sheet.moves.iter().find(|cell| {
        cell.action == name("retire") && cell.who == Some(Who::Caller(CallerKind::AgentForPerson))
    });
    let says_the_owner = under_a_condition
        .and_then(|cell| cell.when.as_ref())
        .is_some_and(|when| when == "(the person of the caller == owner of this)");
    found.check(says_the_owner, format!("a permit under a condition does not say it: {under_a_condition:?}"));

    // A table of who may read which records and fields.
    for cells in [
        ["Contact", "status", "no", "group staff", "permit"],
        ["Contact", "status", "no", "any person, guests included", "permit"],
        ["Contact", "email", "yes", "group staff", "permit"],
        ["Contact", "score", "no", "role temp", "forbid"],
        ["Contact", "phone", "yes", "no one: no statement names it", "forbid"],
        ["the app", "grants", "no", "the app's owners", "permit"],
    ] {
        found.check(has_row(&lines, &cells), format!("the table of reads has no row {cells:?}"));
    }

    // Each guard and each rule in its one sentence, each rule with its verdict.
    for cells in [
        ["add", "", "A contact has an email."],
        ["add", "", "A person adds a contact, in person or through an agent."],
        ["retire", "The owner ends a contact.", "A contact with a score below zero stays."],
        ["activate", "", "no guard"],
    ] {
        found.check(has_row(&lines, &cells), format!("the guards have no row {cells:?}"));
    }
    found.check(
        has_row(&lines, &["score_not_below_zero", "A score is never below zero.", "each Contact", "proven"]),
        "a rule's row does not hold its sentence and its verdict",
    );
    found.check(
        has_row(&lines, &[
            "nobody_unknown_shares",
            "Nobody unknown shares a contact.",
            "about the policy: anyone with no credential forbid moves share of Contact",
            "proven",
        ]),
        "a rule about the policy has no row of its own",
    );

    // Every module's contract with what it proves and what it leaves unchecked.
    let scorer = sheet.modules.iter().find(|module| module.name == "scorer");
    let holds_in = |list: &[String], word: &str| list.iter().any(|one| one.contains(word));
    found.check(
        scorer.is_some_and(|module| {
            module.form == "pure"
                && holds_in(&module.proves, "given any { score: int }, it answers only a int")
                && holds_in(&module.proves, "< 100")
                && holds_in(&module.checked_at_the_boundary, ">= 0")
                && !holds_in(&module.proves, ">= 0")
                && holds_in(&module.leaves_unchecked, "anything else of what it computes")
        }),
        format!("a pure module's contract does not say what it proves: {scorer:?}"),
    );
    let mailer = sheet.modules.iter().find(|module| module.name == "mailer");
    found.check(
        mailer.is_some_and(|module| {
            module.form == "calling, through crm" && holds_in(&module.leaves_unchecked, "enforced at run time and not proved")
        }),
        format!("a calling module's contract does not say what it leaves: {mailer:?}"),
    );

    // Every destination, with whether it may repeat and whether it may carry personal data.
    found.check(
        has_row(&lines, &[
            "crm",
            "https://crm.example.com:443/v1/",
            "may repeat",
            "yes",
            "with the same key",
            "5000",
        ]),
        format!("the destination crm is not shown as declared: {:?}", sheet.destinations),
    );
    found.check(
        has_row(&lines, &[
            "ledger",
            "https://ledger.example.com:443/v1/",
            "does not repeat",
            "no",
            "with the same key, after asking /v1/status, while its target keeps keys, 86400000 ms",
            "2000",
        ]),
        format!("the destination ledger is not shown as declared: {:?}", sheet.destinations),
    );

    // Every flow of a personal value into a destination.
    found.check(
        has_row(&lines, &["push", "email of Contact", "crm", "", "yes"]),
        format!("the flow straight to a destination is not shown: {:?}", sheet.flows),
    );
    found.check(
        has_row(&lines, &["mail", "email of Contact", "crm", "mailer", "yes"]),
        format!("the flow through a calling module is not shown: {:?}", sheet.flows),
    );
    found.check(sheet.flows.len() == 2, format!("a read of no personal field shows as a flow: {:?}", sheet.flows));

    // Every secret handle, inbound route and power the app holds as the app principal.
    found.check(
        has_row(
            &lines,
            &[
                "crm_key",
                "route crm_hook through crm_verify (source bb5e4855d944f40195a5eb2bdcc80a961049c9b8d9a2d06cb6990acf1445e31e)",
            ],
        ),
        format!("the secret handle has no row: {:?}", sheet.secrets),
    );
    found.check(
        has_row(
            &lines,
            &[
                "crm_hook",
                "/hooks/crm",
                "verified by crm_verify (source bb5e4855d944f40195a5eb2bdcc80a961049c9b8d9a2d06cb6990acf1445e31e) with digest = \"sha256\", header = \"x-crm-key\", prefix = \"sha256=\"",
                "crm_key",
                "pause of Contact",
            ],
        ),
        format!("the inbound route has no row: {:?}", sheet.routes),
    );
    found.check(
        has_row(&lines, &["moves pause of Contact", "permit"]),
        format!("a power the app holds by a statement has no row: {:?}", sheet.powers),
    );
    found.check(
        has_row(&lines, &["the move share gives group staff", "permit"]),
        format!("a grant one of its moves asks for has no row: {:?}", sheet.powers),
    );
    found.check(sheet.powers.len() == 2, format!("the app holds powers no statement gives it: {:?}", sheet.powers));

    // What checks run off the admission path found, and that one that has not run says so.
    for line in ["Guided search (S-VERIFY-04): has not run.", "Surviving mutants (S-VERIFY-10): has not run."] {
        found.check(has_line(&lines, line), format!("the sheet does not say {line:?}"));
    }
    let off_path = OffPathFindings {
        guided_search: Some(vec!["a replayable seed, 7".to_owned()]),
        surviving_mutants: Some(Vec::new()),
    };
    let lines = sheet_of(&admitted, &record, &off_path).lines();
    for line in ["- a replayable seed, 7", "Surviving mutants (S-VERIFY-10): found nothing."] {
        found.check(has_line(&lines, line), format!("the sheet does not say {line:?}"));
    }
    Ok(())
}

/// A flow into a destination not declared to carry personal data shows as that, and a table's cells stay cells of one line.
fn what_an_author_writes_stays_where_it_goes(found: &mut Findings) -> Result<(), String> {
    let mut admitted = loaded(CONTACTS)?;
    for integration in &mut admitted.ir.integrations {
        if let Integration::Destination(destination) = integration {
            destination.may_carry_personal_data = false;
        }
    }
    // A request that holds a whole record reads every personal field of it.
    let note = admitted.ir.actions.iter_mut().find(|action| action.name == name("note"));
    let follow_on = note.and_then(|action| action.follow_ons.first_mut());
    let Some(FollowOn::OutsideCall { request, .. }) = follow_on else {
        return Err("the fixture's move note calls no destination".to_owned());
    };
    *request = Expr::This;
    let rule = admitted.ir.rules.first_mut().ok_or("the fixture has no rule")?;
    rule.sentence.0 = "one | two\nthree\rfour".to_owned().into();
    let said = rule.name.as_str().to_owned();
    let record = record_giving(&admitted.ir, RuleOutcome::RejectedNotYetProven);
    let sheet = sheet_of(&admitted, &record, &OffPathFindings::default());
    let lines = sheet.lines();
    found.check(
        has_row(&lines, &["push", "email of Contact", "crm", "", "no"]),
        format!("a flow to a destination not declared for it does not say so: {:?}", sheet.flows),
    );
    for field in ["email", "phone"] {
        found.check(
            has_row(&lines, &["note", &format!("{field} of Contact"), "ledger", "", "no"]),
            format!("a whole record in a request does not show its {field} as a flow: {:?}", sheet.flows),
        );
    }
    found.check(
        lines.iter().any(|line| {
            line.starts_with(&format!("| {said} | one \\| two three four |")) && line.contains("rejected-not-yet-proven")
        }),
        "a sentence's bar and line ends did not stay in its cell",
    );
    found.check(
        lines.iter().all(|line| !line.chars().any(char::is_control)),
        "a line of the sheet holds a control character",
    );
    let journaled = VerdictRecord {
        sheet: lines,
        published: sheet.published_lines(),
        stored: None,
        modules: Vec::new(),
        ..record.clone()
    };
    let text = record_text(&journaled).map_err(|failure| format!("{failure:?}"))?;
    found.check(
        text.contains("sheet ")
            && text.ends_with("end\n")
            && !text.lines().any(|line| !line.contains(' ') && line != "end" && line != "temper-verdict"),
        "the journal does not hold the sheet one line a value",
    );
    Ok(())
}

/// One rule the sheet could leave out, by going through every declaration of a bundle the loader took.
fn nothing_declared_is_left_out(path: &str, found: &mut Findings) -> Result<(), String> {
    let admitted = loaded(path)?;
    let app = &admitted.ir;
    let record = record_giving(app, RuleOutcome::RuntimeEnforced);
    let sheet = sheet_of(&admitted, &record, &OffPathFindings::default());
    let lines = sheet.lines();
    let mut check = |holds: bool, what: String| found.check(holds, format!("{path}: {what}"));
    for line in &lines {
        check(!line.chars().any(char::is_control), format!("a line holds a control character: {line:?}"));
    }
    for one in &app.records {
        check(
            lines.iter().any(|line| line.starts_with(&format!("## State diagram of {},", one.name.as_str()))),
            format!("{} has no state diagram", one.name.as_str()),
        );
        let finals = app.final_statuses(one);
        for status in one.statuses().into_iter().flat_map(|statuses| statuses.keys()) {
            let is_final = if finals.contains(&status) { "yes" } else { "no" };
            check(
                lines.iter().any(|line| line.starts_with(&format!("| {} | {is_final} |", status.as_str()))),
                format!("{} has no row for its status {}", one.name.as_str(), status.as_str()),
            );
        }
        for superstate in &one.superstates {
            check(
                lines.iter().any(|line| line.starts_with(&format!("Superstate {}:", superstate.name.as_str()))),
                format!("no superstate {}", superstate.name.as_str()),
            );
        }
    }
    for action in &app.actions {
        let from: Vec<String> = match &action.sources {
            Sources::Absent | Sources::Imported => vec!["absent".to_owned()],
            Sources::Statuses(list) => list.iter().map(|one| one.as_str().to_owned()).collect(),
            Sources::Opening(list) => {
                let mut all = vec!["absent".to_owned()];
                all.extend(list.iter().map(|one| one.as_str().to_owned()));
                all
            }
        };
        for start in from {
            let is_it = |cell: &&MoveCell| {
                let shown = match &cell.from {
                    FromState::Absent => "absent",
                    FromState::Status(status) => status.as_str(),
                };
                cell.action == action.name && shown == start
            };
            check(
                sheet.moves.iter().any(|cell| is_it(&cell)),
                format!("the action {} has no cell from {start}", action.name.as_str()),
            );
        }
        for link in &action.guard {
            check(
                lines.iter().any(|line| {
                    line.starts_with(&format!("| {} |", action.name.as_str()))
                        && line.contains(&link.sentence.0.replace('|', "\\|"))
                }),
                format!("the guard {:?} of {} is left out", link.sentence.0, action.name.as_str()),
            );
        }
    }
    for rule in &app.rules {
        check(
            lines.iter().any(|line| {
                line.starts_with(&format!("| {} | {}", rule.name.as_str(), rule.sentence.0.replace('|', "\\|")))
                    && line.ends_with("| runtime-enforced |")
            }),
            format!("the rule {} is left out, or its verdict is", rule.name.as_str()),
        );
    }
    for contract in &app.module_contracts {
        check(
            sheet.modules.iter().any(|module| module.name == contract.name.as_str()),
            format!("the contract of {} is left out", contract.name.as_str()),
        );
    }
    for import in &app.imports {
        check(
            sheet.imports.iter().any(|shown| shown.alias == import.alias),
            format!("the import {} is left out", import.alias.as_str()),
        );
    }
    for integration in &app.integrations {
        match integration {
            Integration::Destination(destination) => {
                let shown = sheet.destinations.iter().find(|shown| shown.name == destination.name.as_str());
                check(
                    shown.is_some_and(|shown| {
                        shown.may_repeat == !destination.honours_keys
                            && shown.may_carry_personal_data == destination.may_carry_personal_data
                    }),
                    format!("the destination {} does not show its marks", destination.name.as_str()),
                );
            }
            Integration::KeyHandle(handle) => check(
                sheet.secrets.iter().any(|shown| shown.handle == handle.name.as_str()),
                format!("the secret handle {} is left out", handle.name.as_str()),
            ),
            Integration::Route(route) => check(
                sheet.routes.iter().any(|shown| shown.name == route.name),
                format!("the route {} is left out", route.name.as_str()),
            ),
            Integration::Mark(_) => {}
        }
    }
    Ok(())
}

/// Which callers the authorizer is asked about: one of each kind, and each group, role and owner a statement can name.
fn callers_of(app: &App) -> Vec<RequestPrincipal> {
    let principal = |kind, called: &str| RequestPrincipal {
        kind,
        id: id(called),
        agent_kind: None,
        groups: Vec::new(),
        roles: Vec::new(),
        owner: false,
        only_roles: None,
    };
    let mut callers = vec![
        principal(CallerKind::Person, "a-person"),
        principal(CallerKind::AgentForPerson, "an-agent"),
        principal(CallerKind::App, "an-app"),
        principal(CallerKind::Platform, "the-platform"),
        principal(CallerKind::Anonymous, "no-one"),
        RequestPrincipal {
            owner: true,
            ..principal(CallerKind::Person, "an-owner")
        },
    ];
    for group in &app.policy.groups {
        callers.push(RequestPrincipal {
            groups: vec![group.clone()],
            ..principal(CallerKind::Person, "in-a-group")
        });
    }
    for role in &app.policy.roles {
        callers.push(RequestPrincipal {
            roles: vec![role.clone()],
            ..principal(CallerKind::Person, "with-a-role")
        });
    }
    callers
}

/// Does this row of the sheet speak of this caller? An imported app is one app, and these callers are none of them.
/// No caller here is known to be of a kind of agent, and a forbid on one holds for an agent whose kind is unknown.
/// A permit to the app itself lets in no app here: this door serves no scope, so it knows no app as itself, and a
/// forbid on the app itself holds for an app it cannot tell apart from it.
fn speaks_of(who: &Who, decision: Decision, caller: &RequestPrincipal) -> bool {
    match who {
        Who::Caller(CallerKind::App) => decision == Decision::Forbid && caller.kind == CallerKind::App,
        Who::Caller(kind) => *kind == caller.kind,
        Who::AgentOfKind(_) => decision == Decision::Forbid && caller.kind == CallerKind::AgentForPerson,
        Who::ImportedApp(_) => false,
        Who::Group(GroupRef(group)) => caller.groups.contains(group),
        Who::Role(RoleRef(role)) => caller.roles.contains(role),
        Who::Owners => caller.owner,
    }
}

/// What the sheet's rows say of this caller, or nothing where a condition decides, which only the record can.
fn sheet_decides<'a>(rows: impl Iterator<Item = (Option<&'a Who>, Decision, bool)>, caller: &RequestPrincipal) -> Option<bool> {
    let mut permitted = false;
    for (who, decision, conditional) in rows {
        if !who.is_some_and(|who| speaks_of(who, decision, caller)) {
            continue;
        }
        if conditional {
            return None;
        }
        match decision {
            Decision::Permit => permitted = true,
            Decision::Forbid => return Some(false),
        }
    }
    Some(permitted)
}

/// Each cell of the tables decides what the one authorizer does: the reason anyone can read the sheet instead of the spec.
fn the_tables_match_authorization_decisions(path: &str, found: &mut Findings) -> Result<(), String> {
    let admitted = loaded(path)?;
    let app = &admitted.ir;
    let record = record_giving(app, RuleOutcome::Proven);
    let sheet = sheet_of(&admitted, &record, &OffPathFindings::default());
    let authorizer = CedarAuthorizer::new(app, POLICY_WORK.value());
    let at_noon = Time(Int::from_i128(1_000));
    for caller in callers_of(app) {
        for action in &app.actions {
            let rows = sheet.moves.iter().filter(|cell| cell.action == action.name);
            let Some(said) = sheet_decides(
                rows.map(|cell| (cell.who.as_ref(), cell.decision, cell.when.is_some())),
                &caller,
            ) else {
                continue;
            };
            let asked = PolicyRequest {
                principal: caller.clone(),
                acting_for: ActingFor::NoPerson,
                cause: Cause::Request,
                now: at_noon.clone(),
                set: action.record.clone(),
                action: ActionRef(action.name.clone()),
                resource: RequestResource {
                    record: action.record.clone(),
                    id: id("a-record"),
                    fields: BTreeMap::new(),
                },
                input: BTreeMap::new(),
            };
            let answer = authorizer.decide(&asked);
            found.check(
                answer == if said { PolicyAnswer::Permit } else { PolicyAnswer::Refuse },
                format!(
                    "{path}: the sheet says {said} of {} on {:?}, and the authorizer says {answer:?}",
                    action.name.as_str(),
                    caller
                ),
            );
        }
        for one in &app.records {
            let fields: BTreeMap<Name, Value> = one
                .fields
                .iter()
                .map(|field| (field.name.clone(), Value::Bool(true)))
                .collect();
            let mut said = Vec::new();
            let mut undecided = false;
            for field in fields.keys() {
                let of_this = sheet.reads.iter().filter(|cell| {
                    matches!(&cell.of, ReadOf::Field { record, field: read, .. } if *record == one.name && read == field)
                });
                let rows = of_this.map(|cell| (cell.who.as_ref(), cell.decision, cell.when.is_some()));
                match sheet_decides(rows, &caller) {
                    Some(true) => said.push(field.clone()),
                    Some(false) => {}
                    None => undecided = true,
                }
            }
            if undecided {
                continue;
            }
            let asked = ReadRequest {
                principal: caller.clone(),
                acting_for: ActingFor::NoPerson,
                cause: Cause::Request,
                now: at_noon.clone(),
                resource: RequestResource {
                    record: one.name.clone(),
                    id: id("a-record"),
                    fields: fields.clone(),
                },
            };
            let answer = authorizer.readable(&asked);
            found.check(
                answer == ReadAnswer::Fields(said.clone()),
                format!(
                    "{path}: the sheet lets {caller:?} read {said:?} of {}, and the authorizer says {answer:?}",
                    one.name.as_str()
                ),
            );
        }
    }
    Ok(())
}

/// Is this a load that the loader's checks refused for a missing sentence?
fn refused_for_no_sentence(outcome: &Result<Admitted, LoadRefusal>) -> bool {
    matches!(outcome, Err(LoadRefusal::Checks(refusal)) if refusal.problem == Problem::NoSentence)
}

/// Admission refuses a bundle with a guard or a rule with no sentence, so no sheet can leave one out.
fn no_sentence_no_admission(found: &mut Findings) -> Result<(), String> {
    let text = spec_of(COUNTER)?;
    let guard = "\"A bump adds something.\"";
    let rule = "\"A count is never below zero.\"";
    if !text.contains(guard) || !text.contains(rule) {
        return Err(format!("{COUNTER} no longer holds what this check blanks"));
    }
    for (what, written) in [
        ("a guard's empty sentence", text.replace(guard, "\"\"")),
        ("a guard's blank sentence", text.replace(guard, "\"   \"")),
        ("a rule's empty sentence", text.replace(rule, "\"\"")),
        ("a rule's blank sentence", text.replace(rule, "\"   \"")),
    ] {
        let files = [BundleFile {
            path: "spec.qnt".to_owned(),
            text: written.clone(),
        }];
        let outcome = load(&files, &ceilings());
        found.check(refused_for_no_sentence(&outcome), format!("{what} is not refused for it: {outcome:?}"));
        let judged = verdict_on(written.as_bytes(), Vec::new());
        found.check(
            judged.refused_at.as_deref().is_some_and(|step| step.contains("NoSentence")) && !judged.is_admitting(),
            format!("the install checks do not refuse {what} for it: {:?}", judged.refused_at),
        );
        found.check(
            judged.sheet.is_empty() && judged.published.is_empty(),
            format!("{what} has a sheet, though the loader refused the bundle"),
        );
    }
    Ok(())
}

/// The install checks themselves put the sheet in their one record, which a serving node reads back.
fn the_gate_journals_the_sheet(found: &mut Findings) -> Result<(), String> {
    let spec = spec_of(COUNTER)?;
    // A record that names no tool is no whole record to whoever reads it.
    let tools = || {
        vec![PinnedTool {
            name: "cvc5".to_owned(),
            version: "1".to_owned(),
            sha256: "00".to_owned(),
        }]
    };
    let record = verdict_on(spec.as_bytes(), tools());
    found.check(
        record.sheet.first().is_some_and(|line| line.contains(&record.key.bundle)),
        format!("the install checks' record has no sheet of its bundle: {:?}", record.sheet.first()),
    );
    found.check(
        has_row(&record.sheet, &[
            "count_stays_positive",
            "A count is never below zero.",
            "each Counter",
            "no verdict: its step did not run",
        ]),
        "a rule its step never reached says it has a verdict",
    );
    found.check(
        record
            .sheet
            .iter()
            .any(|line| line.starts_with("Admission refused this bundle at: a verdict for every rule")),
        "the sheet of a refused bundle does not say so",
    );
    found.check(
        record.sheet.iter().any(|line| line == "| the evolution check against stored records |"),
        "the sheet does not name the steps not run",
    );
    found.check(record == verdict_on(spec.as_bytes(), tools()), "the same bytes gave another record");
    let text = record_text(&record).map_err(|failure| format!("{failure:?}"))?;
    let read = VerdictRecord::read(&text);
    found.check(read.as_ref() == Some(&record), "the record with its sheet did not come back as written");

    let files = bundle_at(COUNTER)?;
    let admitted = load(&files, &ceilings()).map_err(|refusal| format!("{refusal:?}"))?;
    let sheet = sheet_of(&admitted, &record, &OffPathFindings::default());
    found.check(record.sheet == sheet.lines(), "the record's lines are not what the sheet's own data renders to");
    found.check(record.published == sheet.published_lines(), "the record's published lines are not the sheet's");
    Ok(())
}

/// The sheet with each rule's actual verdict, from the solvers and small checker themselves, where they are.
fn the_sheet_shows_each_real_verdict(found: &mut Findings) -> Result<(), String> {
    let solvers = env::var("TEMPER_V2_SOLVERS").map_err(|_| "TEMPER_V2_SOLVERS names no solvers".to_owned())?;
    let tools = Tools {
        cvc5: format!("{solvers}/cvc5"),
        z3: format!("{solvers}/z3"),
        ethos: String::new(),
        logos: String::new(),
        calculus: String::new(),
        scratch: String::new(),
    };
    for (path, word) in [(ALL_PROVEN, "proven"), (LAMPS, "rejected-false")] {
        let spec = spec_of(path)?;
        let record = verdict_with(spec.as_bytes(), Vec::new(), &tools);
        found.check(
            record.rules.iter().any(|rule| rule.outcome.word() == word),
            format!("{path} has no rule {word}: {:?}", record.rules),
        );
        for rule in &record.rules {
            found.check(
                record.sheet.iter().any(|line| {
                    line.starts_with(&format!("| {} |", rule.rule)) && line.ends_with(&format!("| {} |", rule.outcome.word()))
                }),
                format!("{path}: the sheet does not show {} as {}", rule.rule, rule.outcome.word()),
            );
        }
    }
    Ok(())
}

/// The rows of the sheet's table of module contracts, each as its cells.
fn module_rows(sheet: &[String]) -> Vec<Vec<&str>> {
    let heading = "## Module contracts: what each proves and what it leaves unchecked";
    let rows = sheet.iter().skip_while(|line| *line != heading).skip(3);
    let rows = rows.take_while(|line| line.starts_with("| "));
    rows.map(|line| line.trim_matches('|').split(" | ").map(str::trim).collect()).collect()
}

/// What the sheet says a module proves is what this verdict proved, and a module it holds no build of proves nothing,
/// whatever its contract claims (S-MODULE-08): no tool ran, the install checks having no solver and stopping at the rules.
fn a_module_not_built_proves_nothing(found: &mut Findings) -> Result<(), String> {
    let files = bundle_at(CONTACTS)?;
    let record = verdict_on(&bundle_of_files(&files), Vec::new());
    found.check(
        !record.is_admitting() && record.modules.is_empty(),
        format!("{CONTACTS} was admitted, or its modules built, with no solver and no prover: {:?}", record.refused_at),
    );
    let rows = module_rows(&record.sheet);
    for contract in &loaded(CONTACTS)?.ir.module_contracts {
        let named = contract.name.as_str();
        let proves = rows.iter().find(|row| row.first() == Some(&named)).and_then(|row| row.get(3));
        found.check(
            proves.is_some_and(|cell| cell.starts_with("not proved")),
            format!("module {named} was never proved, as its step never ran, and the sheet says it proves: {proves:?}"),
        );
    }
    Ok(())
}

/// The sheet is drawn from the record as it ends: a bundle refused at the last refusal there is, an IR with no canonical
/// bytes for a node to serve, has a sheet that says it was refused.
fn the_sheet_says_the_last_refusal(found: &mut Findings) -> Result<(), String> {
    let spec = spec_of(COUNTER)?;
    let mut admitted = loaded(COUNTER)?;
    // A field's type nested past what one form may hold, so the IR has no canonical bytes.
    let mut deep = Type::Int;
    for _ in 0..300 {
        deep = Type::List(Box::new(deep));
    }
    let field = admitted.ir.records.first_mut().and_then(|record| record.fields.first_mut());
    field.ok_or_else(|| format!("{COUNTER} has no record with a field"))?.ty = deep;
    let judged = Judged {
        admitted: Some(admitted),
        ..Judged::past_the_rules(Vec::new(), Vec::new())
    };
    let record = verdict_record_of(spec.as_bytes(), judged, Vec::new());
    found.check(
        record.refused_at.is_some() && record.stored.is_none(),
        format!("an IR with no canonical bytes was given a stored form: {:?}", record.refused_at),
    );
    found.check(
        !has_line(&record.sheet, "Admission admitted this bundle."),
        format!("a bundle refused at {:?} has a sheet that says admission admitted it", record.refused_at),
    );
    Ok(())
}

/// The statuses sender.qnt's move a message from its entry lands on is taken from, and statuses that refuse that
/// message once its note was restated: the entry's message names no path for a refusal, so it claims none will come
/// (S-WORK-12).
const HEARS_ANY: &str = "{ name: \"noted\", from: Statuses([Current, Restated]) }";
const HEARS_WHILE_CURRENT: &str = "{ name: \"noted\", from: Statuses([Current]) }";

/// An app with no rules still has its sends to search, a search the rules' step runs beside the rules' own, and a child
/// record with its parent is among them. Admission with its tools runs it, says what it found and to what bounds, and
/// refuses a send its receiver refuses where it claims none will come; with no tools named, the verdict names that
/// search as not run, and why. Every step not run is named (S-VERIFY-03).
fn the_search_over_sends_runs_without_rules(found: &mut Findings) -> Result<(), String> {
    let solvers = env::var("TEMPER_V2_SOLVERS").map_err(|_| "TEMPER_V2_SOLVERS names no solvers".to_owned())?;
    let tools = Tools {
        cvc5: format!("{solvers}/cvc5"),
        z3: format!("{solvers}/z3"),
        ethos: String::new(),
        logos: String::new(),
        calculus: String::new(),
        scratch: String::new(),
    };
    let app = loaded(SENDER)?.ir;
    let due = explore_rules(&app, &Budget::CALIBRATED).sends.len();
    found.check(
        app.rules.is_empty() && due > 0,
        format!("{SENDER} should have no rule and sends to search, and it has {} rules and {due} searches", app.rules.len()),
    );
    let spec = spec_of(SENDER)?;
    let not_run = |record: &VerdictRecord| record.basis.steps_not_run.iter().any(|step| step.contains("search over sends"));
    let record = verdict_with(spec.as_bytes(), Vec::new(), &tools);
    let searched: Vec<&String> = record.basis.bounds.iter().filter(|bound| bound.starts_with("the sends of")).collect();
    found.check(
        record.is_admitting() && !not_run(&record) && searched.len() == due,
        format!(
            "admission should search {SENDER}'s {due} sets of sends, say how each ended and admit it, and it says {:?}, bounds {:?}, steps not run {:?}",
            record.refused_at, record.basis.bounds, record.basis.steps_not_run
        ),
    );
    // Each says how far its search went and the bounds it searched to, as the vacuity step's line of a search does.
    found.check(
        searched.iter().all(|bound| bound.contains("; explored to depth ") && bound.contains("; bounds: ")),
        format!("each search of {SENDER}'s sends should name its depth, states and bounds, and they say {searched:?}"),
    );
    let unsearched = verdict_on(spec.as_bytes(), Vec::new());
    let why = |record: &VerdictRecord| {
        let steps = &record.basis.steps_not_run;
        steps.iter().any(|step| step.contains("search over sends") && step.ends_with("no explorer was named to run it"))
    };
    found.check(
        why(&unsearched),
        format!("with no tools named, {SENDER}'s verdict should name its search of sends as not run, and why: {:?}", unsearched.basis.steps_not_run),
    );
    let text = fs::read_to_string(SENDER).map_err(|e| format!("{SENDER}: {e}"))?;
    if !text.contains(HEARS_ANY) {
        return Err(format!("{SENDER} no longer holds the move this check changes"));
    }
    // Its marked part written again by the loader's own generator, generate_marked_part, as the moves it is written
    // from changed.
    let changed = text.replace(HEARS_ANY, HEARS_WHILE_CURRENT);
    let refusing = generate_marked_part(&changed).map_err(|refusal| format!("{SENDER}, changed: {refusal:?}"))?;
    let refused = verdict_with(refusing.as_bytes(), Vec::new(), &tools);
    let says = refused.refused_at.as_deref().unwrap_or_default();
    found.check(
        !refused.is_admitting() && says.starts_with("a verdict for every rule") && says.contains("its receiver refuses a send"),
        format!(
            "an app with no rule whose note refuses its entry's message once restated, where that message names no path for a refusal, should be refused at its search of sends, and it says {:?}",
            refused.refused_at
        ),
    );
    // A child with its parent is searched as what a record sends is, though the app sends nothing: a child comes only of
    // its parent's moves.
    let app = loaded(CHILD_OF)?.ir;
    let due = explore_rules(&app, &Budget::CALIBRATED).sends.len();
    let sends = app.actions.iter().any(|one| !actions_it_sends_to(one).is_empty());
    found.check(
        app.rules.is_empty() && !sends && app.records.iter().any(|one| one.parent.is_some()) && due > 0,
        format!(
            "{CHILD_OF} should have no rule, no send, a child record and a search of sends to run, and it has {} rules, sends {sends}, {due} searches",
            app.rules.len()
        ),
    );
    let spec = spec_of(CHILD_OF)?;
    let record = verdict_with(spec.as_bytes(), Vec::new(), &tools);
    let searched = record.basis.bounds.iter().filter(|bound| bound.starts_with("the sends of")).count();
    found.check(
        record.is_admitting() && !not_run(&record) && searched == due,
        format!(
            "admission should search {CHILD_OF}'s child with its parent and admit it, and it says {:?}, bounds {:?}",
            record.refused_at, record.basis.bounds
        ),
    );
    let unsearched = verdict_on(spec.as_bytes(), Vec::new());
    found.check(
        why(&unsearched),
        format!("with no tools named, {CHILD_OF}'s verdict should name its search of sends as not run, and why: {:?}", unsearched.basis.steps_not_run),
    );
    Ok(())
}

/// A statement's condition and a module's constraint have no sentence, so they read as what they hold.
fn the_printed_form_says_what_it_holds(found: &mut Findings) {
    let read_score = Expr::Field {
        of: Box::new(Expr::Bound(name("one"))),
        record: name("Contact"),
        field: name("score"),
    };
    let every_one = Expr::Bind {
        op: BindOp::ForAll,
        over: Box::new(Expr::Table(name("Contact"))),
        bound: name("one"),
        body: Box::new(Expr::Binary(
            BinaryOp::GreaterOrEqual,
            Box::new(read_score),
            Box::new(Expr::Literal(Value::Int(Int::from_i128(-3)))),
        )),
    };
    let shown = printed(&every_one);
    found.check(shown == "for every one in every Contact: (score of one >= -3)", format!("it reads {shown:?}"));
}

/// Its owners and its approver read the whole sheet, by a grant, and anyone holding the app's id its published shapes.
fn owners_and_the_approver_read_it(found: &mut Findings) -> Result<(), String> {
    let admitted = loaded(CONTACTS)?;
    let unjudged = record_giving(&admitted.ir, RuleOutcome::Proven);
    let sheet = sheet_of(&admitted, &unjudged, &OffPathFindings::default());
    let record = VerdictRecord {
        sheet: sheet.lines(),
        published: sheet.published_lines(),
        stored: None,
        modules: Vec::new(),
        ..unjudged
    };
    found.check(
        record.published.iter().any(|line| line.starts_with("| add |")),
        "the fixture's published part holds no shape",
    );
    found.check(
        !record.published.iter().any(|line| line.contains("A contact has an email.")),
        "what anyone with the id reads holds what only the whole sheet may say",
    );
    let grant = |holder: &str, gives| HeldGrant {
        holder: id(holder),
        gives,
    };
    let authority = Authority::of(vec![
        grant("dave", Grantable::Ownership),
        grant("erin", Grantable::Approver),
        grant("frank", Grantable::Role(RoleRef(name("owner")))),
        grant("grace", Grantable::Group(GroupRef(name("staff")))),
    ]);
    let person = |called: &str| Principal::verified(CallerKind::Person, id(called), Some(id(called)));
    // An ownership grant gives nothing (decision 191 (l)): only the approver reads the whole sheet.
    for (who, whole) in [("dave", false), ("erin", true), ("frank", false), ("grace", false), ("henry", false)] {
        let read = authority.sheet_for(&person(who), None, &record);
        let wanted = if whole { &record.sheet } else { &record.published };
        found.check(read == wanted.as_slice(), format!("{who} read the wrong part of the sheet: whole should be {whole}"));
    }
    let nobody = Principal::verified(CallerKind::Anonymous, id("nobody"), None);
    found.check(
        authority.sheet_for(&nobody, None, &record) == record.published.as_slice(),
        "a caller with no credential does not read what anyone holding the id may",
    );
    Ok(())
}

fn run(found: &mut Findings) -> Result<(), String> {
    the_sections_say_what_the_app_declares(found)?;
    what_an_author_writes_stays_where_it_goes(found)?;
    for path in SAMPLES {
        nothing_declared_is_left_out(path, found)?;
        the_tables_match_authorization_decisions(path, found)?;
    }
    no_sentence_no_admission(found)?;
    the_gate_journals_the_sheet(found)?;
    the_sheet_shows_each_real_verdict(found)?;
    a_module_not_built_proves_nothing(found)?;
    the_sheet_says_the_last_refusal(found)?;
    the_search_over_sends_runs_without_rules(found)?;
    the_printed_form_says_what_it_holds(found);
    owners_and_the_approver_read_it(found)
}

fn main() -> ExitCode {
    let mut found = Findings(Vec::new());
    match run(&mut found) {
        Err(why) => {
            eprintln!("policy-sheet: could not run: {why}");
            ExitCode::from(2)
        }
        Ok(()) if found.0.is_empty() => {
            println!("policy-sheet: every sample's sheet holds what it declares and decides what the authorizer does");
            ExitCode::SUCCESS
        }
        Ok(()) => {
            for one in &found.0 {
                eprintln!("policy-sheet: {one}");
            }
            ExitCode::FAILURE
        }
    }
}
