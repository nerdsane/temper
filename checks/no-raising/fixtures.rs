//! `checks/49-no-raising` (S-POLICY-03): the install checks, the one loader and the Cedar authorizer, with no mock.
//!
//! The script builds this file against v2's crates and runs it.

use std::collections::BTreeMap;
use std::process::ExitCode;

use temper_admission::gate::{STEPS, verdict_on, verdict_with};
use temper_admission::solvers::Tools;
use temper_check::loader::{BundleFile, generate_marked_part, load};
use temper_check::loader_checks::Ceilings;
use temper_check::loader_checks::raising::{Power, Raises, a_move_that_raises};
use temper_ir::kinds::App;
use temper_ir::kinds::action::FollowOn;
use temper_ir::kinds::expr::Expr;
use temper_ir::kinds::policy::{ActionRef, Decision, Grantable, GroupRef, ReadFields, RecordRef, Statement, What, Who};
use temper_ir::kinds::principal::{CallerKind, Cause};
use temper_ir::limits::{DESTINATION_DEADLINE_CEILING, POLICY_WORK};
use temper_ir::values::{Int, Name, OpaqueId, Time, Value};
use temper_kernel::policy::{ActingFor, PolicyAnswer, Authorizer, PolicyRequest, RequestPrincipal, RequestResource};
use temper_policy::CedarAuthorizer;

const RECORD: &str = "Club";
const POST: &str = "post";
const GIVE_LOW: &str = "give_low";
const GIVE_HIGH: &str = "give_high";
const LOW: &str = "low";
const HIGH: &str = "high";
/// How the install checks say they stopped at this proof.
const IN_THE_PROOF: &str = "a verdict for every rule: the raising proof";

fn name(text: &str) -> Name {
    Name::parse(text).expect("a name in this fixture is a name")
}

/// An app of one record, whose `give` move has these follow-ons, under these statements.
fn spec(follow: &str, statements: &str) -> String {
    let text = format!(
        r#"module club_record {{
  import temper.* from "./temper"

  type ClubId = Id
  type Status = Open | Shut
  type Row = {{ status: Status, note: str }}
  type Msg = NoMsgs
  type Ask = NoAsks
  type OpenIn = {{ note: str }}
  type GiveIn = {{ to: User }}

  pure val record: RecordDecl = {{ name: "{RECORD}", status: "status" }}
  pure val moves: List[MoveDecl[Status]] = [
    {{ name: "start", from: FirstMove }},
    {{ name: "{POST}", from: Statuses([Open]) }},
    {{ name: "give", from: Statuses([Open]) }},
  ]

  pure def start_guard(i: OpenIn, c: Ctx): bool = true
  pure def start_apply(i: OpenIn, c: Ctx): Move[Row, Do, Msg, Ask] = {{ next: {{ status: Open, note: i.note }}, follow: [] }}
  pure def {POST}_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def {POST}_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {{ next: t, follow: [] }}
  pure def give_guard(t: Row, i: GiveIn, c: Ctx): bool = true
  pure def give_apply(t: Row, i: GiveIn, c: Ctx): Move[Row, Do, Msg, Ask] = {{ next: t, follow: [{follow}] }}
  // temper:generated begin
  // temper:generated end
}}

module club {{
  import temper.* from "./temper"
  import club_record as club_record

  pure val groups: List[str] = ["{LOW}", "{HIGH}"]
  pure val roles: List[str] = ["manager"]
  pure val statements: List[Statement] = [
    {statements}
  ]
  // temper:generated begin
  // temper:generated end
}}
"#
    );
    generate_marked_part(&text).expect("this fixture's spec reads")
}

fn permit(who: &str, what: &str) -> String {
    format!("{{ decide: Permit, who: {who}, what: {what}, when: Always }},")
}

fn moves(actions: &str) -> String {
    format!("MovesOf({{ record: \"{RECORD}\", moves: [{actions}] }})")
}

fn gives(holder: &str, what: &str) -> String {
    format!("GiveGrant({{ holder: {holder}, what: {what}, scope: None, expiry: None, budget: None, paths: no_paths }})")
}

fn takes(holder: &str, what: &str) -> String {
    format!("TakeGrant({{ holder: {holder}, what: {what}, scope: None, expiry: None, budget: None, paths: no_paths }})")
}

const ITSELF: &str = "person_of(c.principal)";
const ANOTHER: &str = "i.to";

fn the_gate_refuses(what: &str, bundle: &str, naming: &[&str], broken: &mut Vec<String>) {
    let record = verdict_on(bundle.as_bytes(), Vec::new());
    let refused = record.refused_at.as_deref().unwrap_or_default();
    if !refused.starts_with(IN_THE_PROOF) {
        broken.push(format!("{what} must be refused by the raising proof, and the install checks said: {refused}"));
        return;
    }
    for shown in naming {
        if !refused.contains(shown) {
            broken.push(format!("{what}: the refusal must show {shown}, and it says: {refused}"));
        }
    }
    if record.is_admitting() {
        broken.push(format!("{what}: a refusal that admits"));
    }
}

fn the_gate_passes(what: &str, bundle: &str, broken: &mut Vec<String>) {
    let record = verdict_on(bundle.as_bytes(), Vec::new());
    // These hold no rule and no module, so past this proof there is nothing that can refuse them today.
    if let Some(refused) = record.refused_at.as_deref()
        && (refused.starts_with(IN_THE_PROOF) || STEPS.first().is_some_and(|first| refused.starts_with(first)))
    {
        broken.push(format!("{what} must get past the raising proof, and the install checks said: {refused}"));
    }
}

/// What the entry names: a member adding itself above itself, two members each adding the other, and the same by a
/// role and by an agent, each refused through the install checks, with the move that raises.
fn what_raises(broken: &mut Vec<String>) {
    let group_high = "GrantGroup(\"high\")";
    let holders_post = permit("InGroup(\"high\")", &moves("\"post\""));
    let low_gives = permit("InGroup(\"low\")", &moves("\"give\""));
    the_gate_refuses(
        "a member adding itself to the group above it",
        &spec(&gives(ITSELF, group_high), &format!("{low_gives}\n    {holders_post}")),
        &["\"give\"", "who: Group(GroupRef(Name(\"low\")))", "what: Group(GroupRef(Name(\"high\")))", "\"post\""],
        broken,
    );
    the_gate_refuses(
        "two members, each able to add the other to that group",
        &spec(&gives(ANOTHER, group_high), &format!("{low_gives}\n    {holders_post}")),
        &["\"give\"", "who: Group(GroupRef(Name(\"low\")))", "what: Group(GroupRef(Name(\"high\")))"],
        broken,
    );
    the_gate_refuses(
        "the holder of a role giving a group above it",
        &spec(
            &gives(ANOTHER, group_high),
            &format!("{}\n    {holders_post}", permit("HasRole(\"manager\")", &moves("\"give\""))),
        ),
        &["who: Role(RoleRef(Name(\"manager\")))"],
        broken,
    );
    the_gate_refuses(
        "any person giving themselves a group",
        &spec(
            &gives(ITSELF, group_high),
            &format!("{}\n    {holders_post}", permit("CallerPerson", &moves("\"give\""))),
        ),
        &["Caller(Person)"],
        broken,
    );
    let reads = permit("InGroup(\"high\")", "ReadsOf({ record: \"Club\", fields: AllFields })");
    the_gate_refuses(
        "a group that reads a field its giver can't",
        &spec(&gives(ANOTHER, group_high), &format!("{low_gives}\n    {reads}")),
        &["Read"],
        broken,
    );
    let part = permit("InGroup(\"high\")", "ReadsOfApp(AppEventStream)");
    the_gate_refuses(
        "a group that reads a part of the app its giver can't",
        &spec(&gives(ANOTHER, group_high), &format!("{low_gives}\n    {part}")),
        &["ReadOfApp(EventStream)"],
        broken,
    );
    let change = permit("InGroup(\"high\")", "ChangesOfApp(AppDeploy)");
    the_gate_refuses(
        "a group that makes a change to the app its giver can't",
        &spec(&gives(ANOTHER, group_high), &format!("{low_gives}\n    {change}")),
        &["ChangeOfApp(Deploy)"],
        broken,
    );
    for (what, grant) in [
        ("ownership", "GrantOwnership"),
        ("the approver", "GrantApprover"),
        ("a consequence class", "GrantClass(\"reversible\")"),
    ] {
        the_gate_refuses(
            &format!("anyone but an owner giving {what}"),
            &spec(&gives(ANOTHER, grant), &low_gives),
            &["\"give\""],
            broken,
        );
    }
    for (what, grant) in [("ownership", "GrantOwnership"), ("the approver", "GrantApprover")] {
        the_gate_refuses(
            &format!("anyone but an owner taking {what}"),
            &spec(&takes(ANOTHER, grant), &low_gives),
            &["gives: false"],
            broken,
        );
    }
    // The path the production binary takes, which stops here with no solver to ask.
    let tools = Tools {
        cvc5: "/no/cvc5".to_owned(),
        z3: "/no/z3".to_owned(),
        ethos: String::new(),
        logos: String::new(),
        calculus: String::new(),
        scratch: String::new(),
    };
    let bundle = spec(&gives(ITSELF, group_high), &format!("{low_gives}\n    {holders_post}"));
    let record = verdict_with(bundle.as_bytes(), Vec::new(), &tools);
    let refused = record.refused_at.as_deref().unwrap_or_default();
    if !refused.starts_with(IN_THE_PROOF) {
        broken.push(format!("the binary's path must refuse by the raising proof, and it said: {refused}"));
    }
}

/// What does not raise gets past the proof, so that the proof can't pass by refusing everything.
fn what_does_not_raise(broken: &mut Vec<String>) {
    let group_high = "GrantGroup(\"high\")";
    let group_low = "GrantGroup(\"low\")";
    let holders_post = permit("InGroup(\"high\")", &moves("\"post\""));
    let low_post = permit("InGroup(\"low\")", &moves("\"post\""));
    let low_gives = permit("InGroup(\"low\")", &moves("\"give\""));
    let high_gives = permit("InGroup(\"high\")", &moves("\"give\""));
    let owners_give = permit("AppOwners", &moves("\"give\""));
    the_gate_passes(
        "a holder passing on the group it holds",
        &spec(&gives(ANOTHER, group_high), &format!("{high_gives}\n    {holders_post}")),
        broken,
    );
    the_gate_passes(
        "a giver who already has the use of all a group gives",
        &spec(&gives(ANOTHER, group_high), &format!("{low_gives}\n    {low_post}\n    {holders_post}")),
        broken,
    );
    the_gate_passes(
        "a group that gives nothing, given by anyone",
        &spec(&gives(ITSELF, group_low), &permit("CallerPerson", &moves("\"give\""))),
        broken,
    );
    for (what, follow) in [
        ("a group", gives(ANOTHER, group_high)),
        ("ownership", gives(ANOTHER, "GrantOwnership")),
        ("the approver", gives(ANOTHER, "GrantApprover")),
        ("a consequence class", gives(ANOTHER, "GrantClass(\"reversible\")")),
        ("ownership taken", takes(ANOTHER, "GrantOwnership")),
    ] {
        the_gate_passes(
            &format!("an owner's move on {what}"),
            &spec(&follow, &format!("{owners_give}\n    {holders_post}")),
            broken,
        );
    }
    the_gate_passes(
        "taking a group, which raises no one",
        &spec(&takes(ANOTHER, group_high), &format!("{low_gives}\n    {holders_post}")),
        broken,
    );
    the_gate_passes(
        "a giving move no statement permits, which no one can make",
        &spec(&gives(ITSELF, "GrantOwnership"), &holders_post),
        broken,
    );
}

/// The base app of the exhaustive check, and of what no text form says: `post`, and a move giving each group.
fn base_app() -> App {
    let follow = |group: &str| gives(ITSELF, &format!("GrantGroup(\"{group}\")"));
    let text = spec(&follow(LOW), "");
    let mut app = loaded(&text);
    // The same move under two names, one for each group, as the policy names moves.
    let move_of = app.action(&name(RECORD), &name("give")).expect("the fixture has its move").clone();
    let mut low = move_of.clone();
    low.name = name(GIVE_LOW);
    let mut high = move_of;
    high.name = name(GIVE_HIGH);
    for follow_on in &mut high.follow_ons {
        if let FollowOn::Grant(change) = follow_on {
            change.what = Grantable::Group(GroupRef(name(HIGH)));
        }
    }
    app.actions.retain(|one| one.name.as_str() != "give");
    app.actions.extend([low, high]);
    app
}

fn loaded(text: &str) -> App {
    let files = [BundleFile {
        path: "spec.qnt".to_owned(),
        text: text.to_owned(),
    }];
    let ceilings = Ceilings {
        destination_deadline: DESTINATION_DEADLINE_CEILING.value(),
    };
    load(&files, &ceilings).expect("this fixture's spec loads").ir
}

fn statement(decision: Decision, who: Who, what: What, condition: Option<Expr>) -> Statement {
    Statement {
        decision,
        who,
        what,
        condition,
    }
}

fn of_moves(action: &str) -> What {
    What::Moves {
        record: RecordRef(name(RECORD)),
        actions: vec![ActionRef(name(action))],
    }
}

fn group(which: &str) -> Who {
    Who::Group(GroupRef(name(which)))
}

/// What no text form here says: conditions, forbids, a key's use.
fn what_only_the_ir_says(broken: &mut Vec<String>) {
    let base = base_app();
    let holder_posts = |condition| statement(Decision::Permit, group(HIGH), of_moves(POST), condition);
    let low_gives = statement(Decision::Permit, group(LOW), of_moves(GIVE_HIGH), None);
    let low_posts = |condition| statement(Decision::Permit, group(LOW), of_moves(POST), condition);
    let one = Expr::Literal(Value::Bool(true));
    let other = Expr::Literal(Value::Bool(false));
    let list: Vec<(&str, Vec<Statement>, bool)> = vec![
        (
            "a giver's permit under a condition, over a power its holders have under none",
            vec![low_gives.clone(), low_posts(Some(one.clone())), holder_posts(None)],
            true,
        ),
        (
            "a giver's permit under another condition than its holders'",
            vec![low_gives.clone(), low_posts(Some(other)), holder_posts(Some(one.clone()))],
            true,
        ),
        (
            "a giver's permit under the same condition as its holders'",
            vec![low_gives.clone(), low_posts(Some(one.clone())), holder_posts(Some(one.clone()))],
            false,
        ),
        (
            "a giver's permit under no condition, over a power its holders have under one",
            vec![low_gives.clone(), low_posts(None), holder_posts(Some(one))],
            false,
        ),
        (
            "a forbid that takes back what the giver would have to have",
            vec![
                low_gives.clone(),
                low_posts(None),
                statement(Decision::Forbid, group(LOW), of_moves(POST), None),
                holder_posts(None),
            ],
            true,
        ),
    ];
    for (what, statements, raises) in list {
        let mut app = base.clone();
        app.policy.statements = statements;
        let said = a_move_that_raises(&app);
        if said.is_some() != raises {
            broken.push(format!("{what}: the proof said {said:?}, and raising is {raises}"));
        }
    }
    // A key's use, which only an owner gives, and takes back as any grant is.
    let mut app = base.clone();
    for action in &mut app.actions {
        for follow_on in &mut action.follow_ons {
            if let FollowOn::Grant(change) = follow_on {
                change.what = Grantable::KeyUse {
                    module: name("score"),
                    destination: name("payments"),
                };
            }
        }
    }
    app.policy.statements = vec![statement(Decision::Permit, group(LOW), of_moves(GIVE_HIGH), None)];
    let refused = a_move_that_raises(&app);
    if !matches!(&refused, Some(Raises { beyond: None, gives: true, .. })) {
        broken.push(format!("a non-owner giving a key's use: the proof said {refused:?}"));
    }
    app.policy.statements = vec![statement(Decision::Permit, Who::Owners, of_moves(GIVE_HIGH), None)];
    if a_move_that_raises(&app).is_some() {
        broken.push("an owner giving a key's use must pass".to_owned());
    }
    for action in &mut app.actions {
        for follow_on in &mut action.follow_ons {
            if let FollowOn::Grant(change) = follow_on {
                change.gives = false;
            }
        }
    }
    app.policy.statements = vec![statement(Decision::Permit, group(LOW), of_moves(GIVE_HIGH), None)];
    if a_move_that_raises(&app).is_some() {
        broken.push("a non-owner taking a key's use raises no one, and must pass".to_owned());
    }
    // Every field a statement of all fields reads.
    let reads = |fields| What::Reads {
        record: RecordRef(name(RECORD)),
        fields,
    };
    let mut app = base;
    app.policy.statements = vec![
        statement(Decision::Permit, group(LOW), of_moves(GIVE_HIGH), None),
        statement(Decision::Permit, group(LOW), reads(ReadFields::Only(vec![name("note")])), None),
        statement(Decision::Permit, group(HIGH), reads(ReadFields::All), None),
    ];
    let refused = a_move_that_raises(&app);
    if !matches!(&refused, Some(Raises { beyond: Some(Power::Read { .. }), .. })) {
        broken.push(format!("reading all of a record where the giver reads one field: the proof said {refused:?}"));
    }
    app.policy.statements[1] = statement(Decision::Permit, group(LOW), reads(ReadFields::All), None);
    if a_move_that_raises(&app).is_some() {
        broken.push("a giver who reads all of a record gives a group that reads all of it, and must pass".to_owned());
    }
}

// ---- every policy of a small vocabulary, on the one authorizer ----

/// A person holding these groups, and an owner if said.
fn asker(groups: &[&str], owner: bool) -> RequestPrincipal {
    RequestPrincipal {
        kind: CallerKind::Person,
        id: OpaqueId::new("someone".to_owned()),
        agent_kind: None,
        groups: groups.iter().map(|one| name(one)).collect(),
        roles: Vec::new(),
        owner,
        only_roles: None,
    }
}

fn may(authorizer: &CedarAuthorizer, who: &RequestPrincipal, action: &str) -> bool {
    let asked = PolicyRequest {
        principal: who.clone(),
        acting_for: ActingFor::Person(who.id.clone()),
        cause: Cause::Request,
        now: Time(Int::from_i128(1_000)),
        set: name(RECORD),
        action: ActionRef(name(action)),
        resource: RequestResource {
            record: name(RECORD),
            id: OpaqueId::new("c0".to_owned()),
            fields: BTreeMap::new(),
        },
        input: BTreeMap::new(),
    };
    authorizer.decide(&asked) == PolicyAnswer::Permit
}

/// Does a move the authorizer permits give someone a thing the authorizer refused them until then and refuses its giver? A holder
/// passing on what it holds raises no one, even where a forbid on another of its groups stops it using that itself.
fn a_move_raises(authorizer: &CedarAuthorizer) -> bool {
    let everyone: [&[&str]; 4] = [&[], &[LOW], &[HIGH], &[LOW, HIGH]];
    let moves = [POST, GIVE_LOW, GIVE_HIGH];
    let gives_to_a_fresh_holder = [(GIVE_LOW, LOW), (GIVE_HIGH, HIGH)];
    everyone.iter().any(|held| {
        let giver = asker(held, false);
        gives_to_a_fresh_holder.iter().any(|(giving, grant)| {
            let (before, after) = (asker(&[], false), asker(&[grant], false));
            !held.contains(grant)
                && may(authorizer, &giver, giving)
                && moves
                    .iter()
                    .any(|one| !may(authorizer, &before, one) && may(authorizer, &after, one) && !may(authorizer, &giver, one))
        })
    })
}

/// Each statement this vocabulary can make: every group and owner by every move, any person by `post` and `give_high`.
fn the_vocabulary() -> Vec<Statement> {
    let permit_of = |who: &Who, action: &str| statement(Decision::Permit, who.clone(), of_moves(action), None);
    let mut all = Vec::new();
    for who in [group(LOW), group(HIGH), Who::Owners] {
        for action in [POST, GIVE_LOW, GIVE_HIGH] {
            all.push(permit_of(&who, action));
        }
    }
    let person = Who::Caller(CallerKind::Person);
    all.push(permit_of(&person, POST));
    all.push(permit_of(&person, GIVE_HIGH));
    all.push(statement(Decision::Forbid, group(LOW), of_moves(POST), None));
    all
}

fn every_small_policy(broken: &mut Vec<String>) {
    let base = base_app();
    let vocabulary = the_vocabulary();
    // The first nine are the groups' and the owners' permits.
    let plain = 9;
    let mut refused = 0_u32;
    let mut passed = 0_u32;
    let mut undecided_kept = 0_u32;
    for chosen in 0..(1_u32 << vocabulary.len()) {
        let statements = vocabulary
            .iter()
            .enumerate()
            .filter(|(bit, _)| chosen >> bit & 1 == 1)
            .map(|(_, one)| one.clone())
            .collect();
        let mut app = base.clone();
        app.policy.statements = statements;
        let authorizer = CedarAuthorizer::new(&app, POLICY_WORK.value());
        let raises = a_move_raises(&authorizer);
        let said = a_move_that_raises(&app);
        if raises && said.is_none() {
            broken.push(format!("a move raises on the authorizer, and the proof passed: {:?}", app.policy.statements));
        }
        // With no person's permit and no forbid, the statements are all a principal holds: the proof refuses no more
        // than the authorizer shows.
        if chosen >> plain == 0 && !raises && said.is_some() {
            broken.push(format!("nothing raises on the authorizer, and the proof said {said:?}: {:?}", app.policy.statements));
        }
        if said.is_some() {
            refused += 1;
        } else {
            passed += 1;
        }
        if !raises && said.is_some() {
            undecided_kept += 1;
        }
    }
    if refused == 0 || passed == 0 {
        broken.push(format!("the small policies must hold both: {refused} refused, {passed} passed"));
    }
    println!(
        "no-raising: {} small policies on the one authorizer: {refused} refused, {passed} passed, {undecided_kept} refused where the authorizer shows none",
        refused + passed
    );
}

fn main() -> ExitCode {
    let mut broken = Vec::new();
    what_raises(&mut broken);
    what_does_not_raise(&mut broken);
    what_only_the_ir_says(&mut broken);
    every_small_policy(&mut broken);
    if broken.is_empty() {
        println!("no-raising: ok");
        return ExitCode::SUCCESS;
    }
    println!("no-raising: {} broken", broken.len());
    for line in broken.iter().take(40) {
        println!("no-raising: {line}");
    }
    ExitCode::FAILURE
}
