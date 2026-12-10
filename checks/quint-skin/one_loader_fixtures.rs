//! `checks/49-one-loader`, second half (S-IR-01): the one loader on fixture bundles.
//!
//! The whole-form fixture is `shop/`. Each break is what a bundle must not be, and is refused for its own
//! reason, so a loader that takes one more file shows up here. Admission's verdict is read too, since nothing else
//! holds admission to the one loader: what only the loader's module rules or its check of the IR refuse must stop
//! at the loader's step there, and a bundle it takes must get past it. The script builds this against v2's crates.

use std::fs;
use std::path::Path;
use std::process::ExitCode;

use temper_admission::gate::{STEPS, verdict_on};
use temper_check::loader::{Admitted, BundleFile, LoadRefusal, generate_marked_part, load};
use temper_check::loader_checks::{Ceilings, LoaderRefusal, Problem};
use temper_ir::limits::Milliseconds;
use temper_quint::{Reason, Refusal};

#[path = "served_from_the_verdict.rs"]
mod served_from_the_verdict;

const CEILINGS: Ceilings = Ceilings {
    destination_deadline: Milliseconds(30_000),
};
/// A small app, which names no module, with its marked part still to write.
const A_SMALL_APP: &str = "module lamp_record {
  import temper.* from \"./temper\"

  type LampId = Id
  type Status = | Lit
  type Row = { status: Status }
  type Msg = NoMsgs
  type Ask = NoAsks
  pure val record: RecordDecl = { name: \"Lamp\", status: \"status\" }
  pure val moves: List[MoveDecl[Status]] = [{ name: \"flip\", from: Statuses([Lit]) }]
  pure def flip_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def flip_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: t, follow: [] }
  val lamps_stay_lamps: bool = rule(true, \"A lamp stays a lamp.\")
}

module lamps {
  import temper.* from \"./temper\"
  import lamp_record as lamp_record
}
";

fn file(path: &str, text: &str) -> BundleFile {
    BundleFile {
        path: path.to_string(),
        text: text.to_string(),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let Some(fixtures) = args.get(1) else {
        eprintln!("one-loader: needs the fixtures");
        return ExitCode::from(2);
    };
    let dir = Path::new(fixtures).join("shop");
    let read = |name: &str| fs::read_to_string(dir.join(name));
    let (Ok(spec), Ok(score), Ok(charge), Ok(paid_verify)) =
        (read("shop.qnt"), read("score.rs"), read("charge.rs"), read("paid_verify.rs"))
    else {
        eprintln!("one-loader: the whole-form fixture is not there");
        return ExitCode::from(2);
    };
    let mut broken = Vec::new();
    let bundle = vec![
        file("shop.qnt", &spec),
        file("score.rs", &score),
        file("charge.rs", &charge),
        file("paid_verify.rs", &paid_verify),
    ];
    let with = |extra: BundleFile| {
        let mut files = bundle.clone();
        files.push(extra);
        files
    };
    let spec_is = |text: String| {
        vec![
            file("shop.qnt", &text),
            file("score.rs", &score),
            file("charge.rs", &charge),
            file("paid_verify.rs", &paid_verify),
        ]
    };

    match load(&bundle, &CEILINGS) {
        Ok(admitted) => whole_bundle(&admitted, &spec, &mut broken),
        Err(refusal) => broken.push(format!("the whole-form bundle is refused: {refusal:?}")),
    }

    // A second file the runtime could read and the prover does not.
    let is_not_of_a_bundle = |path: &str, what: &str, broken: &mut Vec<String>| match load(&with(file(path, "x")), &CEILINGS) {
        Err(LoadRefusal::NotOfABundle { path: named }) if named == path => {}
        other => broken.push(format!("a bundle with {what} beside the spec: {}", said(&other))),
    };
    is_not_of_a_bundle("cross-invariants.toml", "a second rules file", &mut broken);
    is_not_of_a_bundle("rules.txt", "a rules file", &mut broken);
    is_not_of_a_bundle("model.csdl.xml", "CSDL", &mut broken);
    is_not_of_a_bundle("order.ioa.toml", "TOML", &mut broken);
    is_not_of_a_bundle("policy.cedar", "Cedar", &mut broken);
    match load(&with(file("second.qnt", &spec)), &CEILINGS) {
        Err(LoadRefusal::SecondSpec { path }) if path == "second.qnt" => {}
        other => broken.push(format!("a bundle with a second spec: {}", said(&other))),
    }
    // The library that ships is no part of a bundle, and any other file called so is a second spec.
    match load(&with(file("temper.qnt", temper_quint::library::TEXT)), &CEILINGS) {
        Ok(_) => {}
        other => broken.push(format!("the library beside a spec is no second spec: {}", said(&other))),
    }
    match load(&with(file("temper.qnt", "module temper { }")), &CEILINGS) {
        Err(LoadRefusal::SecondSpec { .. }) => {}
        other => broken.push(format!("a library that is not the one that ships: {}", said(&other))),
    }
    match load(&[file("score.rs", &score)], &CEILINGS) {
        Err(LoadRefusal::NoSpec) => {}
        other => broken.push(format!("a bundle with no spec: {}", said(&other))),
    }
    // Exactly the modules it names.
    match load(&[file("shop.qnt", &spec), file("score.rs", &score)], &CEILINGS) {
        Err(LoadRefusal::ModuleMissing { .. }) => {}
        other => broken.push(format!("a bundle missing a module it names: {}", said(&other))),
    }
    match load(&with(file("other.rs", "pub fn other() {}\n")), &CEILINGS) {
        Err(LoadRefusal::ModuleNotNamed { path }) if path == "other.rs" => {}
        other => broken.push(format!("a bundle with a module it does not name: {}", said(&other))),
    }

    // A template from outside, and code from outside.
    let import_line = "  import temper.* from \"./temper\"\n";
    for (what, line) in [
        ("a template from outside the bundle", "  import member.* from \"../templates/member\"\n"),
        ("a template by a path beside the spec", "  import member.* from \"./member\"\n"),
    ] {
        let edited = spec.replacen(import_line, &format!("{import_line}{line}"), 1);
        match load(&spec_is(edited), &CEILINGS) {
            Err(LoadRefusal::Spec(Refusal { reason: Reason::ImportFromOutsideTheBundle, .. })) => {}
            other => broken.push(format!("{what}: {}", said(&other))),
        }
    }

    // A template pasted with no prefix, whose names take the app's own. The tool owns the prefix, and the
    // loader refuses the duplicate wherever it falls: in one module, or as a module or a record of the file.
    let row = spec.replacen("  type ChangeIn = {", "  type Row = { pasted: int }\n  type ChangeIn = {", 1);
    match load(&spec_is(row), &CEILINGS) {
        Err(LoadRefusal::Spec(Refusal { reason: Reason::RepeatedName, .. })) => {}
        other => broken.push(format!("a pasted type that takes the app's own name: {}", said(&other))),
    }
    let module = spec.replacen("module customer_record {", "module item_record { }\n\nmodule customer_record {", 1);
    match load(&spec_is(module), &CEILINGS) {
        Err(LoadRefusal::Spec(Refusal { reason: Reason::RepeatedName, .. })) => {}
        other => broken.push(format!("a pasted module that takes the app's own name: {}", said(&other))),
    }
    // Customer's table and its id go under the Item it now says it is, and its marked part is written as the tool
    // would, so nothing is left for the loader to refuse but the repeat.
    let record = spec
        .replace("CustomerId", "ItemId")
        .replacen("{ name: \"Customer\", status: \"status\" }", "{ name: \"Item\", status: \"status\" }", 1);
    match generate_marked_part(&record).map(|written| load(&spec_is(written), &CEILINGS)) {
        Ok(Err(LoadRefusal::Checks(LoaderRefusal { problem: Problem::Repeated(name), .. }))) if name.as_str() == "Item" => {}
        Ok(other) => broken.push(format!("a pasted record that takes the app's own name: {}", said(&other))),
        Err(refusal) => broken.push(format!("a pasted record has no marked part to write: {refusal:?}")),
    }

    // A field under the name of the kernel's index source metadata, which collides with FED_FROM on copies.
    let kernel_name = spec.replace("nick", "kernel_commit");
    match load(&spec_is(kernel_name), &CEILINGS) {
        Err(LoadRefusal::Checks(LoaderRefusal { problem: Problem::FieldTakesKernelName(name), .. })) if name.as_str() == "kernel_commit" => {}
        other => broken.push(format!("an app declaring a field named kernel_commit: {}", said(&other))),
    }

    // A caller whose kind is unknown reads false for every kind, so a condition that reads one must not get such a
    // caller past what stops one of that kind (S-AUTH-08).
    let helper_read = "pure def helper_of_the_owner(t: Row, c: Ctx): bool = agent_kind_is(c, \"helper\") and person_of(c.principal) == t.owner";
    let plain_forbid = "{ decide: Forbid, who: CallerAnonymous, what: MovesOf({ record: \"Order\", moves: [\"close\"] }), when: Always }";
    let forbid_on_read = "{ decide: Forbid, who: CallerAgent, what: MovesOf({ record: \"Order\", moves: [\"close\"] }), when: WhenHolds(\"helper_of_the_owner\") }";
    let open_guard = "require(is_person(c) or is_agent(c), \"A person opens an order, in person or through an agent.\")";
    let reads_open = [
        ("a permit whose condition denies a read", spec.replacen(helper_read, "pure def helper_of_the_owner(t: Row, c: Ctx): bool = not(agent_kind_is(c, \"helper\"))", 1)),
        ("a permit whose condition compares a read", spec.replacen(helper_read, "pure def helper_of_the_owner(t: Row, c: Ctx): bool = agent_kind_is(c, \"helper\") == agent_kind_is(c, \"service\")", 1)),
        ("a permit whose condition branches on a read", spec.replacen(helper_read, "pure def helper_of_the_owner(t: Row, c: Ctx): bool = if (agent_kind_is(c, \"helper\")) false else true", 1)),
        ("a permit whose condition implies from a read", spec.replacen(helper_read, "pure def helper_of_the_owner(t: Row, c: Ctx): bool = agent_kind_is(c, \"helper\") implies person_of(c.principal) == t.owner", 1)),
        ("a forbid whose condition reads a kind as it is", spec.replacen(plain_forbid, forbid_on_read, 1)),
        ("a guard that denies a read", spec.replacen(open_guard, "require(not(agent_kind_is(c, \"service\")), \"Not a service.\")", 1)),
    ];
    for (what, text) in reads_open {
        if text == spec {
            broken.push(format!("{what}: the whole-form fixture has changed, so this can't be written"));
        }
        match load(&spec_is(text), &CEILINGS) {
            Err(LoadRefusal::Checks(LoaderRefusal { problem: Problem::AgentKindReadStops(_), .. })) => {}
            other => broken.push(format!("{what}: {}", said(&other))),
        }
    }
    let forbid_outside_the_cap = spec.replacen(helper_read, "pure def helper_of_the_owner(t: Row, c: Ctx): bool = not(agent_kind_is(c, \"helper\") or agent_kind_is(c, \"service\"))", 1);
    let forbid_outside_the_cap = forbid_outside_the_cap.replacen(
        "{ decide: Permit, who: CallerAgent, what: MovesOf({ record: \"Order\", moves: [\"close\"] }), when: WhenHolds(\"helper_of_the_owner\") }",
        forbid_on_read,
        1,
    );
    if let Err(refusal) = load(&spec_is(forbid_outside_the_cap), &CEILINGS) {
        broken.push(format!("a forbid of whoever a kind's read leaves out is refused: {refusal:?}"));
    }

    // Membership lives in records: a spec has no way to write a person.
    let member = spec.replacen(
        "pure val groups: List[str] = [\"staff\"]",
        "pure val groups: List[str] = [\"staff\"]\n  pure val owner: User = UserOf(\"sesh\")",
        1,
    );
    match load(&spec_is(member), &CEILINGS) {
        Err(LoadRefusal::Spec(Refusal { reason: Reason::OpaqueConstructor, .. })) => {}
        other => broken.push(format!("a person written in a spec: {}", said(&other))),
    }

    admission_reads_through_the_loader(&spec, &mut broken);
    broken.extend(served_from_the_verdict::served_is_what_the_loader_made(&CEILINGS));

    if broken.is_empty() {
        println!("one-loader: fixtures ok");
        return ExitCode::SUCCESS;
    }
    for line in &broken {
        println!("one-loader: {line}");
    }
    ExitCode::FAILURE
}

/// Admission's own verdict on a spec: where it stops, and what it says it did not run.
fn admission_reads_through_the_loader(shop: &str, broken: &mut Vec<String>) {
    let (Some(first), Some(second)) = (STEPS.first(), STEPS.get(1)) else {
        broken.push("admission lists no step for the loader and none after it".to_string());
        return;
    };
    let stops_at_the_loader = |what: &str, spec: &str, why: &str, broken: &mut Vec<String>| {
        let verdict = verdict_on(spec.as_bytes(), Vec::new());
        let refused_at = verdict.refused_at.unwrap_or_default();
        if !refused_at.starts_with(first) || !refused_at.contains(why) {
            broken.push(format!("admission on {what}, which the one loader refuses as {why}, stops at: {refused_at}"));
        }
        if verdict.basis.steps_not_run != STEPS {
            broken.push(format!("admission on {what} names as not run: {:?}", verdict.basis.steps_not_run));
        }
    };
    let Ok(small) = generate_marked_part(A_SMALL_APP) else {
        broken.push("the small app has no marked part to write".to_string());
        return;
    };
    let past_the_loader = verdict_on(small.as_bytes(), Vec::new()).refused_at.unwrap_or_default();
    if !past_the_loader.starts_with(second) {
        broken.push(format!("admission stops at this before its second step on a bundle the one loader takes: {past_the_loader}"));
    }
    // Only `check_app` refuses this: the skin takes the name, and the file is a whole bundle.
    let kernel_name = small.replacen(
        "type Row = { status: Status }",
        "type Row = { status: Status, kernel_commit: int }",
        1,
    );
    match generate_marked_part(&kernel_name) {
        Ok(kernel_name) => stops_at_the_loader("an app declaring a field named kernel_commit", &kernel_name, "FieldTakesKernelName", broken),
        Err(refusal) => broken.push(format!("the app declaring a field named kernel_commit has no marked part to write: {refusal:?}")),
    }
    // Quint takes `all { }` in a guard, and the skin keeps it for the wrapper: the refusal says what to write instead.
    let joined = small.replacen(
        "pure def flip_guard(t: Row, i: NoInput, c: Ctx): bool = true",
        "pure def flip_guard(t: Row, i: NoInput, c: Ctx): bool = all { true, true }",
        1,
    );
    if joined == small {
        broken.push("the small app has no guard to join with all { }".to_string());
    }
    stops_at_the_loader("a guard joined with all { }", &joined, "AllOutsideTheWrapper", broken);
    stops_at_the_loader("a guard joined with all { }", &joined, "instead, join a guard's or a helper's conditions with `and { }`", broken);
    // Only the loader's module rule refuses this: the spec names sources and these bytes hold none.
    stops_at_the_loader("a spec that names modules with no source of them", shop, "ModuleMissing", broken);
}

fn said(outcome: &Result<Admitted, LoadRefusal>) -> String {
    match outcome {
        Ok(_) => "it loads".to_string(),
        Err(refusal) => format!("refused as {refusal:?}"),
    }
}

/// What the one loader made of the whole form: one IR with every kind in it, from this spec's text.
fn whole_bundle(admitted: &Admitted, spec: &str, broken: &mut Vec<String>) {
    let ir = &admitted.ir;
    let empty_kinds = [
        ("records", ir.records.is_empty()),
        ("actions", ir.actions.is_empty()),
        ("rules", ir.rules.is_empty()),
        ("timers", ir.timers.is_empty()),
        ("imports", ir.imports.is_empty()),
        ("integrations", ir.integrations.is_empty()),
        ("module contracts", ir.module_contracts.is_empty()),
        ("converters", ir.converters.is_empty()),
        ("policy statements", ir.policy.statements.is_empty()),
        ("limits", ir.limits.is_empty()),
        ("template provenance", admitted.templates.is_empty()),
    ];
    for (what, is_empty) in empty_kinds {
        if is_empty {
            broken.push(format!("the whole-form bundle lowered to no {what}"));
        }
    }
    if admitted.spec_source != spec {
        broken.push("the bundle does not hold the spec's text as it was admitted".to_string());
    }
    if admitted.module_sources.len() != ir.module_contracts.len() {
        broken.push("the bundle does not hold each module source's hash".to_string());
    }
    if admitted.parents.is_empty() {
        broken.push("the bundle does not hold the parents its spec names".to_string());
    }
    if !ir.rules.iter().any(|rule| !rule.proof_steps.is_empty() && !rule.helper_facts.is_empty()) {
        broken.push("an agent's helper facts and proof steps are not in the IR".to_string());
    }
    if !ir.rules.iter().any(|rule| !rule.leads_to_outline.is_empty()) {
        broken.push("a liveness outline is not in the IR".to_string());
    }
}
