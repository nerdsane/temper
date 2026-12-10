//! `checks/49-bundle-hash`, second half (S-EVOLVE-08): the one loader, admission and a node's load decision.
//!
//! The hash moves with everything a spec's text holds, each verdict names the hash it was reached on, and a node
//! serves no other bundle under it. A route is only ever what the bundle declares: a record type a spec calls
//! `Route` is a record, and makes none. What a node serves under a verdict is what that verdict holds, read through
//! the IR's one decoder as what the loader made (`served_from_the_verdict.rs`). The script builds this against the
//! workspace's crates.

use std::fs;
use std::path::Path;
use std::process::ExitCode;

use temper_admission::gate::{bundle_hash, verdict_on};
use temper_check::loader::{Admitted, BundleFile, LoadRefusal, generate_marked_part, load};
use temper_check::loader_checks::Ceilings;
use temper_ir::encoding::IR_VERSION;
use temper_ir::kinds::integration::Integration;
use temper_ir::limits::Milliseconds;
use temper_ir::verdict_record::{Basis, THIS_RELEASE, VerdictKey, VerdictRecord};
use temper_kernel::admitted::{Load, decide_load};
use temper_quint::{Reason, Refusal};

#[path = "served_from_the_verdict.rs"]
mod served_from_the_verdict;

const CEILINGS: Ceilings = Ceilings {
    destination_deadline: Milliseconds(30_000),
};
/// What a spec that calls a record `Route` looks like, with its marked part still to write.
const A_RECORD_CALLED_ROUTE: &str = "module route_record {
  import temper.* from \"./temper\"

  type RouteId = Id
  type Status = | Live
  type Row = { status: Status, path: str, verifier: str, move: str }
  type Msg = NoMsgs
  type Ask = NoAsks
  pure val record: RecordDecl = { name: \"Route\", status: \"status\" }
  pure val moves: List[MoveDecl[Status]] = []
}

module routes_as_records {
  import temper.* from \"./temper\"
  import route_record as route_record
}
";
/// The app module's lines that hold a route where no form looks.
const A_LIST_OF_INTEGRATIONS_NO_FORM_READS: &str = "  import route_record as route_record
  pure val integrations_not_read: List[IntegrationDecl] = [
    Route({ name: \"in\", path: \"/in\", middleware: \"v\", params: [], keys: [\"k\"], event_id: None, moves: [{ when: [], move: \"go\", id: FromBody(\"/id\"), inputs: [] }] }),
  ]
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
        eprintln!("bundle-hash: needs the fixtures");
        return ExitCode::from(2);
    };
    let dir = Path::new(fixtures).join("shop");
    let read = |name: &str| fs::read_to_string(dir.join(name));
    let (Ok(spec), Ok(score), Ok(charge), Ok(paid_verify)) =
        (read("shop.qnt"), read("score.rs"), read("charge.rs"), read("paid_verify.rs"))
    else {
        eprintln!("bundle-hash: the whole-form fixture is not there");
        return ExitCode::from(2);
    };
    let loaded = |text: &str| -> Result<Admitted, String> {
        load(
            &[
                file("shop.qnt", text),
                file("score.rs", &score),
                file("charge.rs", &charge),
                file("paid_verify.rs", &paid_verify),
            ],
            &CEILINGS,
        )
        .map_err(|refusal| format!("{refusal:?}"))
    };
    let Ok(base) = loaded(&spec) else {
        println!("bundle-hash: the whole-form bundle is refused");
        return ExitCode::FAILURE;
    };
    let mut broken = Vec::new();
    // Deployed specs must still produce the same canonical IR, including declaration order.
    let legacy = spec.replace("pure val integrations: List[IntegrationDecl]", "pure val doors: List[DoorDecl]")
        .replace("Route({", "RouteDoor({")
        .replace("Destination({", "DestinationDoor({")
        .replace("Secret({", "KeyDoor({");
    let encode = |app: &Admitted| {
        use temper_ir::limits::{DepthLeft, RECURSION};
        temper_ir::encoding::value_to_ir_bytes(&app.ir, DepthLeft::of(RECURSION), DepthLeft::of(RECURSION))
    };
    match loaded(&legacy) {
        Ok(old) if old.ir == base.ir && encode(&old).is_ok_and(|bytes| encode(&base) == Ok(bytes)) => {}
        other => broken.push(format!("legacy integrations changed the IR: {:?}", other.err())),
    }
    let rule = legacy.replacen("val totals_and_customers:", "val integrations:", 1);
    match loaded(&rule) {
        Ok(app) if app.ir.rules.iter().any(|rule| rule.name.as_str() == "integrations")
            && app.ir.integrations == base.ir.integrations => {}
        other => broken.push(format!("a rule named integrations was lost: {:?}", other.err())),
    }
    let variants = A_RECORD_CALLED_ROUTE.replace("type Status = | Live", "type Status = Route | Destination | Secret");
    match generate_marked_part(&variants) {
        Ok(text) if load(&[file("variants.qnt", &text)], &CEILINGS).is_ok() => {}
        _ => broken.push("integration constructors shadowed user status names".to_string()),
    }
    let hash_of = |text: &str| bundle_hash(text.as_bytes());

    if hash_of(&spec) != hash_of(&spec) {
        broken.push("two readings of one bundle give two hashes".to_string());
    }

    // A comment leaves the IR as it was, so what tells the two apart is the spec's own text.
    let comment = spec.replacen("// One app", "// An app", 1);
    match loaded(&comment) {
        Ok(edited) if edited.ir != base.ir => broken.push("a comment changed the lowered IR".to_string()),
        Ok(_) if hash_of(&comment) == hash_of(&spec) => {
            broken.push("the hash does not bind the spec's source text: a comment edit keeps it".to_string());
        }
        Ok(_) => {}
        Err(why) => broken.push(format!("a comment edit is refused: {why}")),
    }

    // A module's hash and a parent's are each named in the text, and each moves the hash on its own.
    let module = base.module_sources.iter().next().map(|hash| lower_hex(hash));
    let parent = base.parents.iter().next().map(|hash| lower_hex(hash));
    let (Some(module), Some(parent)) = (module, parent) else {
        println!("bundle-hash: the whole-form bundle names no module or no parent");
        return ExitCode::FAILURE;
    };
    for (what, named) in [("a module source's hash", module), ("a parent's hash", parent)] {
        if !spec.contains(&named) {
            println!("bundle-hash: the spec does not hold {what} as hex");
            return ExitCode::FAILURE;
        }
        let other = named.replacen(&named[..1], if named.starts_with('0') { "1" } else { "0" }, 1);
        if hash_of(&spec.replacen(&named, &other, 1)) == hash_of(&spec) {
            broken.push(format!("the hash does not bind {what}"));
        }
    }

    // A replaced version's files under `parent/` hash as that version was proposed, in the order given, so a version
    // proposed out of path order can be replaced (27 Nov 2026: Arni Ops V2's 18b44d65, its `parent` file first).
    let proposed = "6 parent\nabcdef\n5 a.qnt\nhello\n";
    let over = "5 b.qnt\nworld\n6 parent/parent\nabcdef\n5 parent/a.qnt\nhello\n";
    let given = temper_ir::bundle::split(over.as_bytes()).replaced.unwrap_or_default();
    if temper_ir::hash::bundle_hash(&given) != temper_ir::hash::bundle_hash(proposed.as_bytes()) {
        broken.push("a replaced version's files out of path order do not hash as that version was proposed".to_string());
    }
    // A version of one file may be posted as its text alone or framed as a bundle of that one file, the loader taking
    // either; given under `parent/` it is that one file either way, so it must hash as it was proposed in each form.
    for (form, proposed, path) in [
        ("as its text alone", "hello", "spec.qnt"),
        ("framed as spec.qnt", "5 spec.qnt\nhello\n", "spec.qnt"),
        ("framed as another .qnt", "5 a.qnt\nhello\n", "a.qnt"),
    ] {
        let over = format!("5 b.qnt\nworld\n5 parent/{path}\nhello\n");
        let given = temper_ir::bundle::split(over.as_bytes()).replaced.unwrap_or_default();
        if temper_ir::hash::bundle_hash(&given) != temper_ir::hash::bundle_hash(proposed.as_bytes()) {
            broken.push(format!("a replaced version of one file proposed {form} does not hash as it was proposed"));
        }
    }
    // A length written in another form than the one form's is no bundle of files, so it is hashed as it was posted.
    for posted in ["+5 a.qnt\nhello\n1 b.rs\nx\n", "05 a.qnt\nhello\n1 b.rs\nx\n"] {
        if temper_ir::bundle::split(posted.as_bytes()).bundle != posted.as_bytes() {
            broken.push(format!("a bundle whose length is written {:?} is framed again into other bytes", &posted[..2]));
        }
    }

    // The encoding's version is in what is hashed: the IR crate's bytes start with it, and this hash is over them.
    let hashed = temper_ir::encoding::to_ir_bytes(&spec.as_bytes().to_vec());
    if hashed.as_slice().get(..8) != Some(IR_VERSION.0.to_be_bytes().as_slice()) {
        broken.push("the bytes a bundle's hash is over do not start with the encoding's version".to_string());
    }
    if temper_ir::hash::sha256(hashed.as_slice()).hex() != hash_of(&spec) {
        broken.push("the hash is not over those bytes".to_string());
    }

    verdicts_name_the_hash(&spec, &comment, &mut broken);

    // A route comes from the spec's `integrations` and from nothing else.
    if !base.ir.integrations.iter().any(|integration| matches!(integration, Integration::Route(_))) {
        broken.push("the route the spec declares is not in the IR".to_string());
    }
    // In a spec nothing else names an integration in, so all there is to refuse is that no form reads the list.
    let not_read = A_RECORD_CALLED_ROUTE.replacen("  import route_record as route_record\n", A_LIST_OF_INTEGRATIONS_NO_FORM_READS, 1);
    match generate_marked_part(&not_read).map(|text| load(&[file("spec.qnt", &text)], &CEILINGS)) {
        Ok(Err(LoadRefusal::Spec(Refusal { reason: Reason::UnusedDeclaration, .. }))) => {}
        Ok(Ok(admitted)) if admitted.ir.integrations.iter().any(|integration| matches!(integration, Integration::Route(_))) => {
            broken.push("a route exists with no `integrations` declaring it".to_string());
        }
        Ok(Ok(_)) => broken.push("a list of integrations no form reads is accepted and ignored".to_string()),
        Ok(Err(refusal)) => broken.push(format!("a list of integrations no form reads is refused for something else: {refusal:?}")),
        Err(refusal) => broken.push(format!("a list of integrations no form reads has no marked part to write: {refusal:?}")),
    }
    let record_called_route = generate_marked_part(A_RECORD_CALLED_ROUTE)
        .map_err(|refusal| format!("{refusal:?}"))
        .and_then(|text| load(&[file("spec.qnt", &text)], &CEILINGS).map_err(|refusal| format!("{refusal:?}")));
    match record_called_route {
        Ok(admitted) if admitted.ir.integrations.is_empty() => {}
        Ok(_) => broken.push("a record called Route made an integration".to_string()),
        Err(why) => broken.push(format!("a record called Route is refused: {why}")),
    }

    broken.extend(served_from_the_verdict::served_is_what_the_loader_made(&CEILINGS));

    println!("bundle-hash: not yet: the lowered IR's bytes in the hash, which waits on a route that proposes a bundle's canonical bytes, since a route can't lower a spec and the control actor holds a verdict to the hash its proposal named");
    println!("bundle-hash: not yet: an approval and a deploy naming the hash and applying to no other, which wait on S-POLICY-05's approvals and S-EVOLVE-03's deploy move");
    if broken.is_empty() {
        println!("bundle-hash: fixtures ok");
        return ExitCode::SUCCESS;
    }
    for line in &broken {
        println!("bundle-hash: {line}");
    }
    ExitCode::FAILURE
}

fn lower_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// A verdict names the hash of what it judged, and a node serves no other bundle under it.
fn verdicts_name_the_hash(spec: &str, other_spec: &str, broken: &mut Vec<String>) {
    let (one, other) = (bundle_hash(spec.as_bytes()), bundle_hash(other_spec.as_bytes()));
    let judged = verdict_on(spec.as_bytes(), Vec::new());
    if judged.key.bundle != one {
        broken.push(format!("a verdict names {}, and the bundle's hash is {one}", judged.key.bundle));
    }
    // What a passing verdict comes to, since none admission writes passes until every step has landed.
    let admitting = VerdictRecord {
        key: VerdictKey {
            bundle: one.clone(),
            versions: THIS_RELEASE,
        },
        refused_at: None,
        rules: Vec::new(),
        log_positions: Vec::new(),
        compared_with: None,
        basis: Basis::default(),
        sheet: Vec::new(),
        published: Vec::new(),
        stored: None,
        review: temper_ir::verdict_record::ModuleReviews::default(),
        modules: Vec::new(),
    };
    let records = [admitting];
    if !matches!(decide_load(&one, &THIS_RELEASE, &records), Load::Serve { .. }) {
        broken.push("a node does not serve the bundle a verdict names".to_string());
    }
    if !matches!(decide_load(&other, &THIS_RELEASE, &records), Load::Refused) {
        broken.push("a node serves another bundle under this bundle's verdict".to_string());
    }
}
