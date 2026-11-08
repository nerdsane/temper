//! `checks/49-bundle-hash`, second half (S-EVOLVE-08): the real loader and the IR crate's one decoder.
//!
//! The hash moves with everything its bytes hold, the bytes start with the encoding's version and decode to what
//! was hashed, bytes that are not canonical are refused, and a route is only ever what the bundle declares: a
//! record type a spec calls `Route` is a record, and makes none. The script builds this against the real crates.

use std::fs;
use std::path::Path;
use std::process::ExitCode;

use temper_check::loader::{Admitted, BundleFile, load};
use temper_check::loader_checks::Ceilings;
use temper_ir::bundle::BundleContent;
use temper_ir::encoding::{IR_VERSION, from_ir_bytes, to_ir_bytes};
use temper_ir::kinds::App;
use temper_ir::limits::Milliseconds;
use temper_ir::values::{Int, Name, Value};

const CEILINGS: Ceilings = Ceilings {
    destination_deadline: Milliseconds(30_000),
};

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
    let (Ok(spec), Ok(score), Ok(charge)) = (read("shop.qnt"), read("score.rs"), read("charge.rs")) else {
        eprintln!("bundle-hash: the whole-form fixture is not there");
        return ExitCode::from(2);
    };
    let loaded = |text: &str, one: &str, two: &str| -> Result<Admitted, String> {
        load(&[file("shop.qnt", text), file("score.rs", one), file("charge.rs", two)], &CEILINGS)
            .map_err(|refusal| format!("{refusal:?}"))
    };
    let Ok(base) = loaded(&spec, &score, &charge) else {
        println!("bundle-hash: the whole-form bundle is refused");
        return ExitCode::FAILURE;
    };
    let mut broken = Vec::new();

    // The same bytes, the same hash.
    match loaded(&spec, &score, &charge) {
        Ok(again) if again.hash == base.hash => {}
        Ok(_) => broken.push("two loads of one bundle give two hashes".to_string()),
        Err(why) => broken.push(format!("a second load is refused: {why}")),
    }

    // The hash moves with what its bytes hold, each on its own. The comment edit leaves the IR as it was.
    let comment = spec.replacen("// One app", "// An app", 1);
    match loaded(&comment, &score, &charge) {
        Ok(edited) => {
            if edited.content.ir != base.content.ir {
                broken.push("a comment changed the lowered IR".to_string());
            }
            if edited.hash == base.hash {
                broken.push("the hash does not bind the spec's source text: a comment edit keeps it".to_string());
            }
        }
        Err(why) => broken.push(format!("a comment edit is refused: {why}")),
    }
    let moved = |what: &str, mut changed: BundleContent, broken: &mut Vec<String>| {
        changed.parents.insert(vec![1]);
        let mut parents_only = base.content.clone();
        parents_only.parents.insert(vec![1]);
        let (Ok(one), Ok(two), Ok(three)) = (base.content.hash(), parents_only.hash(), changed.hash()) else {
            broken.push(format!("{what}: a bundle has no hash"));
            return;
        };
        if one == two {
            broken.push("the hash does not bind a bundle's parents".to_string());
        }
        if two == three {
            broken.push(format!("the hash does not bind {what}"));
        }
    };
    let mut source = base.content.clone();
    source.module_sources.insert(vec![9, 9]);
    moved("a module source's hash", source, &mut broken);
    let mut ir = base.content.clone();
    if let Some(action) = ir.ir.actions.first_mut() {
        action.published = !action.published;
    }
    moved("the lowered IR", ir, &mut broken);
    let mut text = base.content.clone();
    text.spec_source.push(' ');
    moved("the spec's source text", text, &mut broken);

    // The bytes.
    match base.content.to_bytes() {
        Err(reached) => broken.push(format!("the bundle has no bytes: {reached:?}")),
        Ok(bytes) => bytes_hold(bytes.as_slice(), &base.content, &mut broken),
    }
    let app_bytes = to_ir_bytes(&base.content.ir);
    match from_ir_bytes::<App>(app_bytes.as_slice()) {
        Ok(decoded) if decoded == base.content.ir => {}
        Ok(_) => broken.push("the IR decodes to another IR".to_string()),
        Err(why) => broken.push(format!("the IR does not decode: {why:?}")),
    }
    for value in [
        Value::Int(Int::from_i128(-5)),
        Value::Set(std::collections::BTreeSet::from([Value::Bool(false), Value::Bool(true)])),
        Value::Map(std::collections::BTreeMap::from([(Value::Text("k".to_string()), Value::Bool(true))])),
    ] {
        let bytes = to_ir_bytes(&value);
        match from_ir_bytes::<Value>(bytes.as_slice()) {
            Ok(decoded) if decoded == value => {}
            other => broken.push(format!("{value:?} comes back as {other:?}")),
        }
    }
    // A set's items out of order is no value's one form.
    let (one, two) = (Value::Bool(false), Value::Bool(true));
    let mut unsorted = to_ir_bytes(&Value::Set(std::collections::BTreeSet::from([one, two])))
        .as_slice()
        .to_vec();
    let items = unsorted.len().saturating_sub(4);
    if let Some(tail) = unsorted.get_mut(items..) {
        tail.swap(1, 3);
    }
    if from_ir_bytes::<Value>(&unsorted).is_ok() {
        broken.push("a set whose items are out of order decodes".to_string());
    }

    // A record called a route makes no route, and a route only comes from the spec's `doors`.
    let Ok(route_name) = Name::parse("paid_hook") else {
        println!("bundle-hash: a fixture's name is no name");
        return ExitCode::from(2);
    };
    if base.content.ir.door(&route_name).is_none() {
        broken.push("the route the spec declares is not in the IR".to_string());
    }
    let no_doors = spec.replacen("pure val doors: List[DoorDecl] = [", "pure val doors_not_read: List[DoorDecl] = [", 1);
    let refused_or_gone = loaded(&no_doors, &score, &charge);
    if let Ok(admitted) = &refused_or_gone
        && admitted.content.ir.door(&route_name).is_some()
    {
        broken.push("a route exists with no `doors` declaring it".to_string());
    }
    if refused_or_gone.is_ok() {
        broken.push("a list of doors no form reads is accepted and ignored".to_string());
    }
    let a_record_called_route = "module route_record {\n  import temper.* from \"./temper\"\n\n  type RouteId = Id\n  type Status = | Live\n  type Row = { status: Status, path: str, verifier: str, move: str }\n  type Msg = NoMsgs\n  type Ask = NoAsks\n  pure val record: RecordDecl = { name: \"Route\", status: \"status\" }\n  pure val moves: List[MoveDecl[Status]] = []\n}\n\nmodule routes_as_records {\n  import temper.* from \"./temper\"\n  import route_record as route_record\n}\n";
    match temper_check::loader::generate_marked_part(a_record_called_route)
        .map_err(|refusal| format!("{refusal:?}"))
        .and_then(|text| load(&[file("spec.qnt", &text)], &CEILINGS).map_err(|refusal| format!("{refusal:?}")))
    {
        Ok(admitted) if admitted.content.ir.doors.is_empty() => {}
        Ok(_) => broken.push("a record called Route made a door".to_string()),
        Err(why) => broken.push(format!("a record called Route is refused: {why}")),
    }

    if broken.is_empty() {
        println!("bundle-hash: fixtures ok");
        return ExitCode::SUCCESS;
    }
    for line in &broken {
        println!("bundle-hash: {line}");
    }
    ExitCode::FAILURE
}

fn bytes_hold(bytes: &[u8], content: &BundleContent, broken: &mut Vec<String>) {
    let version = IR_VERSION.0.to_be_bytes();
    if bytes.get(..version.len()) != Some(version.as_slice()) {
        broken.push("the bytes do not start with the encoding's version".to_string());
    }
    match BundleContent::decode(bytes) {
        Ok(decoded) if decoded == *content => {}
        Ok(_) => broken.push("the bytes decode to another bundle".to_string()),
        Err(why) => broken.push(format!("the bytes do not decode: {why:?}")),
    }
    let mut trailing = bytes.to_vec();
    trailing.push(0);
    if BundleContent::decode(&trailing).is_ok() {
        broken.push("bytes past the value decode".to_string());
    }
    let mut other_version = bytes.to_vec();
    if let Some(last) = other_version.get_mut(version.len().saturating_sub(1)) {
        *last = last.wrapping_add(1);
    }
    if BundleContent::decode(&other_version).is_ok() {
        broken.push("another encoding version decodes".to_string());
    }
    if BundleContent::decode(&bytes[..bytes.len() / 2]).is_ok() {
        broken.push("half of the bytes decode".to_string());
    }
}
