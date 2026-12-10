//! `checks/49-bundle-hash`, first half (S-EVOLVE-08): every power lives inside the admitted bundle.
//!
//! A route, a key handle, a destination, a policy, a statement, a module contract and an app's IR come from one place:
//! the skin's lowering at admission, and the IR crate's decoder after it. The one other statements are the library's
//! built-ins, which sit under every app's own (S-POLICY-09) and take no input. So the compiler's dump of every target
//! of each kernel crate, after name resolution and macro expansion, must show none of them built anywhere else, and no
//! kernel code may add to what an app's IR holds: a route as an ordinary record, a label or a setting would be one of
//! those. Reading them, as every integration does, is what they are for.
//!
//! Each of them must be seen built at least once, so one that is renamed can't go on being built unread. What this
//! can't see: a second type that plays a route and is none. Whatever that serves is outside the IR's
//! `integrations`, which is what S-DOOR-11's serving reads, and SPEC's plant for this entry is a route made of the IR's
//! own kinds. The script builds this file alone, as a program.
//!
//! The compiler's tree names a type only where the code names it, so `Self { .. }`, `Self::Route(r)` and a call to a
//! function of the type's own look like nothing there, and `route.path = ...` has no type at all. So this also reads
//! the MIR of every body, where each of those is a value of its type: only the same places build a power, or hold
//! a mutable way to one, a list of one or a field of one. A power is read, or copied by what `derive` wrote.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Command, ExitCode, Stdio};

#[allow(dead_code)]
#[path = "../../tools/temper-v2/src/structure/reading.rs"]
mod reading;

use reading::json::Json;
use reading::{Crate, Result, Workspace, finish, scans, workspace};

/// The kinds that hold a power, as they sit in the IR.
const POWERS: [&str; 8] = [
    "kinds::integration::Route",
    "kinds::integration::KeyHandle",
    "kinds::integration::Destination",
    "kinds::integration::Integration::",
    "kinds::policy::Policy",
    "kinds::policy::Statement",
    "kinds::module::ModuleContract",
    "kinds::App",
];
/// What may build them: the crate, and the module of it.
const MAY_BUILD: [(&str, &str); 2] = [("temper-ir", "encoding"), ("temper-quint", "lower_app")];
/// The library's built-in statements, which sit under every app's own (S-POLICY-09, decision 191 (l)), are built by
/// this one function and its closures alone, and they build statements and no other power. The function takes no
/// parameter and gives only a list of statements, so no caller hands it an input or takes back a way to make one.
/// What this can't see: a generic parameter, a static, the environment or another call's result read inside it.
const THE_LIBRARYS: (&str, &str) = ("temper-policy", "statements::built_in_statements");
/// What the library's built-ins give, as the MIR writes the return type, after `std::vec::` or `alloc::vec::`.
const THE_LIBRARYS_GIVE: &str = "Vec<temper_ir::kinds::policy::Statement>";
/// An app's lists that hold a power.
const HELD_LISTS: [&str; 4] = ["integrations", "statements", "module_contracts", "policy"];
/// What adds to a list or replaces it.
const WRITES: [&str; 5] = ["push", "extend", "insert", "append", "retain"];
/// The prefix of a power's variants in the MIR, where a pattern is never written out, so naming one is building it.
const VARIANTS: &str = "kinds::integration::Integration::";
/// What `derive` may write that builds a power, each a copy of one or the type's empty value. A derive's impl stands at
/// the word in the attribute, and no other impl stands at a word.
const DERIVES: [&str; 2] = ["Clone", "Default"];
/// The whole app. A `&mut` of it reaches every power it holds, and a field of it that holds none reaches none.
const WHOLE_APP: &str = "kinds::App";
/// What holds a power and gives only shared references to it, however mutably it is walked.
const READS_ONLY: [&str; 1] = ["slice::Iter<"];

fn main() -> ExitCode {
    let built = std::env::args().nth(1).unwrap_or_default();
    finish("powers-inside", check(Path::new(&built)))
}

fn check(built: &Path) -> Result<Vec<String>> {
    let ws = workspace()?;
    let out = Command::new("cargo")
        .args(["metadata", "--no-deps", "--format-version", "1"])
        .current_dir(&ws.root)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("cargo metadata: {e}"))?;
    let metadata = Json::parse(&String::from_utf8_lossy(&out.stdout)).map_err(|e| format!("cargo metadata: {e}"))?;
    let mut broken = Vec::new();
    let mut functions = 0;
    let kernel: Vec<&Crate> = ws.crates.iter().filter(|member| member.is_kernel()).collect();
    if kernel.is_empty() {
        return Err("no kernel crate is in the workspace, so there is nothing to read".to_string());
    }
    let mut seen_built: BTreeSet<&str> = BTreeSet::new();
    let mut in_the_mir = InTheMir::default();
    for krate in &kernel {
        functions += read_dump(&ws, &metadata, krate, built, &mut |line, in_pattern, is_struct_expr, owner, span| {
            let Some(path) = into_the_ir(line) else { return };
            let power = POWERS.iter().find(|power| {
                if power.ends_with("::") {
                    path.starts_with(*power)
                } else {
                    path == **power || path.strip_prefix(**power).is_some_and(|rest| rest.starts_with("::{constructor"))
                }
            });
            let Some(power) = power else {
                return;
            };
            // Naming a type is no building. A struct's expression and a variant's constructor outside a pattern are.
            let builds = !in_pattern && (is_struct_expr || path.contains("{constructor"));
            if !builds {
                return;
            }
            seen_built.insert(*power);
            let allowed = MAY_BUILD
                .iter()
                .any(|(name, module)| krate.name == *name && owner.starts_with(module))
                || is_the_librarys(krate, owner, power)
                || (krate.name == "temper-ir" && is_the_types_own(owner, path));
            if !allowed {
                let finding = format!("{span}: {} builds {path}: it comes only from an admitted bundle", krate.name);
                if !broken.contains(&finding) {
                    broken.push(finding);
                }
            }
        })?;
        for target in targets_of(&metadata, krate)? {
            read_mir(&ws, krate, &target, built, &mut in_the_mir, &mut broken)?;
        }
        for (file, scan) in scans(&ws.root, &krate.dir) {
            let allowed = file.ends_with("temper-quint/src/lower_app.rs") || file.contains("temper-ir/src/encoding");
            if allowed {
                continue;
            }
            let tokens = &scan.tokens;
            for at in 0..tokens.len().saturating_sub(3) {
                if tokens[at] != "." || !HELD_LISTS.contains(&tokens[at + 1].as_str()) {
                    continue;
                }
                let replaces = tokens[at + 2] == "=" && tokens[at + 3] != "=";
                let adds = tokens[at + 2] == "." && WRITES.contains(&tokens[at + 3].as_str());
                if replaces || adds {
                    broken.push(format!("{file}: writes an app's {}: it comes only from an admitted bundle", tokens[at + 1]));
                }
            }
        }
    }
    if functions == 0 {
        return Err("the compiler's dumps hold no function, so this read nothing".to_string());
    }
    // The skin's lowering and the decoder do build them, so a dump that shows none has lost its way.
    if seen_built.is_empty() {
        return Err("the dumps show no power built at all, so this read nothing".to_string());
    }
    // And one that shows none of one kind has lost that kind: a type renamed is a power this no longer reads.
    for power in POWERS.iter().filter(|power| !seen_built.contains(*power)) {
        broken.push(format!("no kernel crate builds {power}, so what holds that power now goes unread"));
    }
    // The MIR too: the lowering builds each and fills a list of each, so a dump that shows none has lost its way.
    if in_the_mir.bodies == 0 {
        return Err("the MIR holds no body, so this read nothing".to_string());
    }
    for power in POWERS.iter().filter(|power| !in_the_mir.built.contains(*power)) {
        broken.push(format!("no kernel crate's MIR builds {power}, so what holds that power now goes unread"));
    }
    if !in_the_mir.saw_a_mutable_way {
        return Err("the MIR shows the lowering no mutable list of a power, so this read nothing".to_string());
    }
    Ok(broken)
}

/// What the MIR of every kernel crate showed, for telling a read that found nothing from one that lost its way.
#[derive(Default)]
struct InTheMir {
    bodies: usize,
    built: BTreeSet<&'static str>,
    saw_a_mutable_way: bool,
}

/// One body of the MIR, as far as it has been read.
struct Body {
    owner: String,
    /// Each local with its type, the parameters first.
    locals: BTreeMap<String, String>,
}

/// Where this power's path stands in this text, standing as a whole path and not as the tail of a longer one.
fn power_in<'t>(text: &'t str, power: &str) -> Vec<&'t str> {
    let mut found = Vec::new();
    for (at, _) in text.match_indices(power) {
        let before = &text[..at];
        let after = &text[at + power.len()..];
        let is_word = |c: char| c.is_alphanumeric() || c == '_';
        let starts = before.strip_suffix("temper_ir::").unwrap_or(before);
        let ends_clean = !after.chars().next().is_some_and(is_word);
        let starts_clean = !starts.chars().next_back().is_some_and(|c| is_word(c) || c == ':');
        if starts_clean && ends_clean {
            found.push(before);
        }
    }
    found
}

/// Is this power's path in this type, somewhere a `&mut` of the type could change it?
fn held_mutably(text: &str, power: &str) -> bool {
    power_in(text, power).into_iter().any(|before| {
        let behind_a_shared_ref = before.rfind('&').is_some_and(|at| !before[at..].starts_with("&mut "));
        !behind_a_shared_ref && !READS_ONLY.iter().any(|wrapper| before.contains(wrapper))
    })
}

/// The power a type gives a mutable way to: the `&mut`s in it, and what stands behind each.
fn mutable_way(ty: &str) -> Option<&'static str> {
    let powers = POWERS.iter().map(|power| power.trim_end_matches("::"));
    for (at, _) in ty.match_indices("&mut ") {
        let behind = &ty[at + "&mut ".len()..];
        if let Some(found) = powers.clone().find(|power| held_mutably(behind, power)) {
            return POWERS.iter().find(|power| power.trim_end_matches("::") == found).copied();
        }
    }
    None
}

/// Does a place, read from its local and every field on its way, stand in a power? The whole app counts only by the
/// field it goes to, since one of its other fields holds no power.
fn place_of_a_power(place: &str, locals: &BTreeMap<String, String>) -> Option<&'static str> {
    let root: String = place
        .char_indices()
        .find(|(_, c)| *c == '_')
        .map(|(at, _)| place[at..].chars().enumerate().take_while(|(n, c)| *n == 0 || c.is_ascii_digit()).map(|(_, c)| c).collect())
        .unwrap_or_default();
    let of_root = locals.get(&root).map(String::as_str).unwrap_or_default();
    POWERS.iter().copied().find(|power| {
        let path = power.trim_end_matches("::");
        held_mutably(place, path) || (*power != WHOLE_APP && held_mutably(of_root, path))
    })
}

/// A derive's own impl, or the function the compiler makes of a variant, each of which holds no way to make a new one.
fn is_the_compilers_own(ws: &Workspace, owner: &str) -> bool {
    if let Some(variant) = owner.rsplit("::").next()
        && owner.ends_with(&format!("{VARIANTS}{variant}"))
    {
        return true;
    }
    let Some((_, after)) = owner.split_once("<impl at ") else {
        return false;
    };
    let Some((place, _)) = after.split_once('>') else {
        return false;
    };
    // `crates/x/src/y.rs:20:10: 20:15`
    let Some((start, end)) = place.split_once(": ") else {
        return false;
    };
    let mut parts = start.rsplitn(3, ':');
    let (Some(from), Some(line), Some(file)) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    let Some((_, to)) = end.split_once(':') else {
        return false;
    };
    let (Ok(from), Ok(to), Ok(line)) = (from.parse::<usize>(), to.parse::<usize>(), line.parse::<usize>()) else {
        return false;
    };
    let Ok(source) = std::fs::read_to_string(ws.root.join(file)) else {
        return false;
    };
    let word = source.lines().nth(line.saturating_sub(1)).and_then(|text| text.get(from.saturating_sub(1)..to.saturating_sub(1)));
    word.is_some_and(|word| DERIVES.contains(&word))
}

/// The power this statement builds: `Route { .. }`, or a variant of an integration by name, whether called or passed.
fn builds_a_power(line: &str) -> Option<&'static str> {
    if let Some((_, right)) = line.split_once(" = ") {
        let right = right.strip_prefix("temper_ir::").unwrap_or(right);
        for power in POWERS.iter().filter(|power| !power.ends_with("::")) {
            if let Some(after) = right.strip_prefix(*power)
                && (after.starts_with(" {") || after.starts_with('('))
            {
                return Some(*power);
            }
        }
    }
    let named = line.match_indices(VARIANTS).any(|(at, _)| {
        line[at + VARIANTS.len()..].chars().next().is_some_and(char::is_uppercase)
    });
    if named { POWERS.iter().find(|power| power.ends_with("::")).copied() } else { None }
}

/// A local's name and type, from a line of a body: `let mut _3: T;`.
fn local_of(line: &str) -> Option<(&str, &str)> {
    let rest = line.strip_prefix("let ")?;
    let rest = rest.strip_prefix("mut ").unwrap_or(rest);
    let (name, ty) = rest.split_once(": ")?;
    Some((name, ty.strip_suffix(';').unwrap_or(ty)))
}

/// A body's first line. For a function, its path and its parameters as `_1: T`; a constant or a static has no
/// parameters, and what follows its path is its type.
fn opens_a_body(line: &str) -> Option<(&str, Vec<(String, String)>)> {
    if !line.ends_with('{') || line.starts_with("alloc") {
        return None;
    }
    if let Some(rest) = line.strip_prefix("fn ") {
        let (owner, rest) = rest.split_once('(')?;
        let params = rest.rsplit_once(") -> ").map_or(rest, |(params, _)| params);
        let mut held = Vec::new();
        for param in params.split(", _") {
            let param = param.strip_prefix('_').unwrap_or(param);
            if let Some((number, ty)) = param.split_once(": ")
                && number.chars().all(|c| c.is_ascii_digit())
            {
                held.push((format!("_{number}"), ty.to_string()));
            }
        }
        return Some((owner, held));
    }
    let rest = ["const ", "static mut ", "static "].iter().find_map(|word| line.strip_prefix(*word)).or_else(|| {
        line.strip_prefix("promoted[").and_then(|rest| rest.split_once("] in ")).map(|(_, rest)| rest)
    })?;
    // A path holds `: ` only inside an impl's place.
    let at = match rest.find("<impl at ") {
        Some(start) => rest[start..].find('>').map_or(0, |end| start + end),
        None => 0,
    };
    let split = rest[at..].find(": ")? + at;
    Some((&rest[..split], Vec::new()))
}

/// One target's MIR, read body by body. A pipe nobody reads while the dump comes out would stop it, so it is read as
/// it comes, and it is far too much to hold.
fn read_mir(
    ws: &Workspace,
    krate: &Crate,
    target: &[String],
    built: &Path,
    seen: &mut InTheMir,
    broken: &mut Vec<String>,
) -> Result<()> {
    let said = built.join("mir-said");
    let mut command = Command::new("cargo");
    command
        .args(["rustc", "-q", "--locked", "--profile", "check", "-p", &krate.name])
        .args(target)
        .current_dir(&ws.root)
        .env("RUSTC_BOOTSTRAP", "1")
        .env("CARGO_TARGET_DIR", built.join("dump"))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::from(File::create(&said).map_err(|e| format!("{}: {e}", said.display()))?));
    // No optimization, so a store nothing reads later is still there, and every path whole, so it says what it names.
    command.args(["--", "-Zunpretty=mir", "-Zmir-opt-level=0", "-Ztrim-diagnostic-paths=no"]);
    let mut child = command.spawn().map_err(|e| format!("cargo rustc: {e}"))?;
    let stdout = child.stdout.take().ok_or("cargo rustc gave no output")?;
    let mut body: Option<Body> = None;
    for line in BufReader::new(stdout).lines() {
        let line = line.map_err(|e| format!("reading {}'s MIR: {e}", krate.name))?;
        if let Some((owner, params)) = opens_a_body(&line) {
            seen.bodies += 1;
            if krate.name == THE_LIBRARYS.0 && owner == THE_LIBRARYS.1 {
                let gives = line.rsplit_once(") -> ").map(|(_, ty)| ty.trim_end_matches(" {")).unwrap_or_default();
                let gives = ["std::vec::", "alloc::vec::"].iter().find_map(|path| gives.strip_prefix(*path));
                if !params.is_empty() || gives != Some(THE_LIBRARYS_GIVE) {
                    let what = format!("the library's built-in statements take an input or give more: {line}");
                    finding(krate, owner, what, broken);
                }
            }
            for (_, ty) in &params {
                read_local(krate, owner, ty, seen, broken);
            }
            body = Some(Body { owner: owner.to_string(), locals: params.into_iter().collect() });
            continue;
        }
        if line == "}" {
            body = None;
            continue;
        }
        let Some(open) = &mut body else {
            continue;
        };
        let trimmed = line.trim_start();
        if let Some((name, ty)) = local_of(trimmed) {
            read_local(krate, &open.owner, ty, seen, broken);
            open.locals.insert(name.to_string(), ty.to_string());
            continue;
        }
        read_statement(ws, krate, trimmed, open, seen, broken);
    }
    let status = child.wait().map_err(|e| format!("cargo rustc: {e}"))?;
    if !status.success() {
        let stderr = std::fs::read_to_string(&said).unwrap_or_default();
        return Err(format!("{} did not compile for its MIR: {stderr}", krate.name));
    }
    Ok(())
}

/// What in this body may build a power and hold a mutable way to one.
fn may_build(krate: &Crate, owner: &str) -> bool {
    MAY_BUILD.iter().any(|(name, module)| krate.name == *name && owner.starts_with(module))
}

/// A statement, in the library's built-in statements by their whole path or a closure inside them.
fn is_the_librarys(krate: &Crate, owner: &str, power: &str) -> bool {
    let (name, place) = THE_LIBRARYS;
    let inside = owner == place || owner.strip_prefix(place).is_some_and(|rest| rest.starts_with("::{closure"));
    krate.name == name && inside && power == "kinds::policy::Statement"
}

fn finding(krate: &Crate, owner: &str, what: String, broken: &mut Vec<String>) {
    let finding = format!("{}: {owner}: {what}: it comes only from an admitted bundle", krate.name);
    if !broken.contains(&finding) {
        broken.push(finding);
    }
}

/// A parameter's or a local's type: is it a mutable way to a power?
fn read_local(krate: &Crate, owner: &str, ty: &str, seen: &mut InTheMir, broken: &mut Vec<String>) {
    let Some(power) = mutable_way(ty) else {
        return;
    };
    if may_build(krate, owner) {
        seen.saw_a_mutable_way = true;
    } else if !is_the_librarys(krate, owner, power) {
        finding(krate, owner, format!("holds a mutable way to {power}, as {ty}"), broken);
    }
}

fn read_statement(ws: &Workspace, krate: &Crate, line: &str, body: &Body, seen: &mut InTheMir, broken: &mut Vec<String>) {
    let may = may_build(krate, &body.owner);
    if let Some(power) = builds_a_power(line) {
        seen.built.insert(power);
        if !may && !is_the_compilers_own(ws, &body.owner) && !is_the_librarys(krate, &body.owner, power) {
            finding(krate, &body.owner, format!("builds {power}"), broken);
        }
    }
    if may {
        return;
    }
    let (left, right) = line.split_once(" = ").unwrap_or((line, ""));
    let borrowed = ["&mut ", "&two_phase mut ", "&raw mut "].iter().find_map(|word| right.strip_prefix(*word));
    for place in [left.starts_with('(').then_some(left), borrowed].into_iter().flatten() {
        if let Some(power) = place_of_a_power(place, &body.locals)
            && !is_the_librarys(krate, &body.owner, power)
        {
            finding(krate, &body.owner, format!("writes {power}, at {place}"), broken);
        }
    }
}

/// The type's own definition and what is derived on it copy what is there, and hold no way to make a new one.
fn is_the_types_own(owner: &str, path: &str) -> bool {
    let of_kinds = owner.starts_with("kinds");
    let derived = owner.ends_with("::clone") || owner.ends_with("::default");
    let declares = owner == path || path.strip_prefix(owner).is_some_and(|rest| rest.starts_with("::"));
    of_kinds && (derived || declares)
}

/// The path into the IR this line names, if it names one: `kinds::integration::Route`.
fn into_the_ir(line: &str) -> Option<&str> {
    let (_, after) = line.split_once(" ~ temper_ir[")?;
    let (_, after) = after.split_once("]::")?;
    after.split(')').next()
}

fn local_path(line: &str) -> Option<&str> {
    let (_, after) = line.split_once(" ~ ")?;
    let (_, after) = after.split_once("]::")?;
    after.split(')').next()
}

/// What picks each of a crate's targets for `cargo rustc`: its library and each program.
fn targets_of(metadata: &Json, krate: &Crate) -> Result<Vec<Vec<String>>> {
    let mut targets = Vec::new();
    for package in metadata.get("packages").arr() {
        if package.get("name").str() != Some(krate.name.as_str()) {
            continue;
        }
        for target in package.get("targets").arr() {
            let name = target.get("name").str().unwrap_or_default().to_string();
            let kind = target.get("kind").arr().first().and_then(|kind| kind.str()).unwrap_or_default();
            match kind {
                "bin" | "test" | "bench" | "example" => targets.push(vec![format!("--{kind}"), name]),
                "custom-build" => {}
                _ => targets.push(vec!["--lib".to_string()]),
            }
        }
    }
    if targets.is_empty() {
        return Err(format!("cargo metadata names no target of {}", krate.name));
    }
    Ok(targets)
}

/// Runs the compiler's dump of each of a crate's targets and walks it. Returns how many functions it saw.
fn read_dump(
    ws: &Workspace,
    metadata: &Json,
    krate: &Crate,
    built: &Path,
    visit: &mut dyn FnMut(&str, bool, bool, &str, &str),
) -> Result<usize> {
    let mut functions = 0;
    for target in targets_of(metadata, krate)? {
        functions += read_target(ws, krate, &target, built, visit)?;
    }
    Ok(functions)
}

/// One target's dump, walked each line with whether it sits in a pattern or in a struct's expression, and what in
/// the crate holds it.
fn read_target(
    ws: &Workspace,
    krate: &Crate,
    target: &[String],
    built: &Path,
    visit: &mut dyn FnMut(&str, bool, bool, &str, &str),
) -> Result<usize> {
    let said = built.join("dump-said");
    let mut command = Command::new("cargo");
    command
        .args(["rustc", "-q", "--locked", "--profile", "check", "-p", &krate.name])
        .args(target)
        .current_dir(&ws.root)
        .env("RUSTC_BOOTSTRAP", "1")
        .env("CARGO_TARGET_DIR", built.join("dump"))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::from(File::create(&said).map_err(|e| format!("{}: {e}", said.display()))?));
    command.args(["--", "-Zunpretty=hir-tree"]);
    let mut child = command.spawn().map_err(|e| format!("cargo rustc: {e}"))?;
    let stdout = child.stdout.take().ok_or("cargo rustc gave no output")?;
    let mut opened_patterns: Vec<usize> = Vec::new();
    // A struct's expression or pattern is `kind: Struct(`, `Resolved(`, and then its path. An item's is not.
    let mut after_struct = false;
    let mut struct_path_next = false;
    let mut owner = String::new();
    let mut span = String::new();
    let mut functions = 0;
    for line in BufReader::new(stdout).lines() {
        let line = line.map_err(|e| format!("reading {}'s dump: {e}", krate.name))?;
        let trimmed = line.trim_start();
        let indent = line.len() - trimmed.len();
        while opened_patterns.last().is_some_and(|opened| *opened >= indent) {
            opened_patterns.pop();
        }
        if trimmed.starts_with("pat: Pat {") || trimmed.starts_with("Pat {") {
            opened_patterns.push(indent);
        }
        if after_struct {
            struct_path_next = trimmed == "Resolved(";
        }
        after_struct = trimmed == "kind: Struct(";
        let is_struct_path = struct_path_next && trimmed.starts_with("DefId(");
        if is_struct_path {
            struct_path_next = false;
        }
        if let Some(place) = trimmed.strip_prefix("span: ").map(|place| place.trim_end_matches(',')) {
            span.clear();
            span.push_str(place);
        }
        if (trimmed.starts_with("hir_id: HirId(DefId(0:") || trimmed.starts_with("owner_id: DefId(0:"))
            && let Some(found) = local_path(trimmed)
        {
            owner.clear();
            owner.push_str(found);
        }
        if trimmed.starts_with("kind: Fn") {
            functions += 1;
        }
        visit(trimmed, !opened_patterns.is_empty(), is_struct_path, &owner, &span);
    }
    let status = child.wait().map_err(|e| format!("cargo rustc: {e}"))?;
    if !status.success() {
        let stderr = std::fs::read_to_string(&said).unwrap_or_default();
        return Err(format!("{} did not compile: {stderr}", krate.name));
    }
    Ok(functions)
}
