//! `checks/49-quint-skin` (S-IR-02): the skin's own parser and typechecker against the pinned Quint, and each
//! thing the skin must refuse.
//!
//! - The library's list of closed operators is exactly what the skin lowers.
//! - The whole-form fixture is accepted, and a spec whose marked part was edited is refused: a character
//!   changed, one assignment dropped, a marker gone, or the part gone.
//! - Every file under `refused/` is refused for the reason its first line names, at the line marked `// here`, at
//!   the column that mark says and naming the name it says, or none if it says none.
//! - Every file under `ill-typed/`, one per closed operator and declaration form, is refused by Quint and by v2,
//!   and for one marked `type`, by v2's typechecker, which is what a typechecker that lets one through must trip.
//!   An operator or a form of the skin's or the library's with no file of its own fails this. Each ordering and
//!   arithmetic operator also has one with two ids on it, and each ordering one with two texts: two of a kind unify,
//!   so a typechecker that only asks both sides to agree takes those and no mismatched pair.
//! - Across every Quint file it is given: a file v2's typechecker takes whole and Quint refuses fails this, and
//!   so does a definition v2 types and Quint types differently, or says reads or updates different state.
//!
//! The script builds this against v2's crates. Exit 1 is a broken promise and exit 2 a run that could not
//! tell, such as a missing corpus or a Quint that did not answer.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::thread;

use temper_quint::closed::{FORMS, OPERATORS};
use temper_quint::forms::{list_items, text_of, value_of};
use temper_quint::library::TEXT as LIBRARY;
use temper_quint::lower_app::{APP_FORMS, RECORD_FORMS};
use temper_quint::program::{Program, TypeDeclared};
use temper_quint::typecheck::{Verdict, typecheck};
use temper_quint::{BUILTIN_MODULE, Reason, Reading, Source, builtin_names, builtin_tree, builtins, read_spec, write_generated};
use temper_quint_parser::{Spec, parse};

/// What the library's first line says of its version, which the IR's encoding version also versions (S-IR-03).
const LIBRARY_VERSION: &str = "the Temper library for Quint, version ";

/// The ill-typed file of each form a declaration may take, by the name the skin reads it under.
const FILE_OF_EACH_FORM: [(&str, &str); 19] = [
    ("record", "form_record"),
    ("moves", "form_moves"),
    ("marks", "form_marks_unknown"),
    ("initial", "form_initial"),
    ("timers", "form_timer_when"),
    ("status_timers", "form_status_timer"),
    ("wire_names", "form_wire_names"),
    ("parents", "form_parents"),
    ("imports", "form_imports"),
    ("integrations", "form_integration_route"),
    ("modules", "form_module"),
    ("short_lived_replies", "form_short_lived_reply"),
    ("converters", "form_converter"),
    ("groups", "form_groups"),
    ("roles", "form_roles"),
    ("agent_kinds", "form_agent_kinds"),
    ("statements", "form_statement_decide"),
    ("limits", "form_limit_chain"),
    ("templates", "form_template"),
];
/// The library's types each of whose constructors is a declaration form of its own, and its file by the constructor.
const FILE_OF_EACH_CONSTRUCTOR: [(&str, &str, &str); 8] = [
    ("IntegrationDecl", "Route", "form_integration_route"),
    ("IntegrationDecl", "Secret", "form_integration_key"),
    ("IntegrationDecl", "Destination", "form_integration_destination"),
    ("LimitDecl", "ModuleFuelLimit", "form_limit_fuel"),
    ("LimitDecl", "ModuleMemoryLimit", "form_limit_memory"),
    ("LimitDecl", "ModuleCallsLimit", "form_limit_calls"),
    ("LimitDecl", "ChainBoundLimit", "form_limit_chain"),
    ("LimitDecl", "BlobSizeLimit", "form_limit_blob"),
];
/// The operators that hold only for numbers, with the kinds of file that show so by two of a kind.
const TWO_OF_A_KIND: [(&str, &[&str]); 9] = [
    ("ilt", &["ids", "texts"]),
    ("igt", &["ids", "texts"]),
    ("ilte", &["ids", "texts"]),
    ("igte", &["ids", "texts"]),
    ("iadd", &["ids"]),
    ("isub", &["ids"]),
    ("imul", &["ids"]),
    ("idiv", &["ids"]),
    ("imod", &["ids"]),
];
/// The same for types whose constructors' files are named after them.
const FILES_NAMED_BY_CONSTRUCTOR: [(&str, &str); 2] = [("Mark", "form_mark_"), ("Follow", "form_follow_")];

/// What the typechecker's own reasons are, as against a reason any stage may give.
fn is_a_type_refusal(reason: &Reason) -> bool {
    matches!(
        reason,
        Reason::TypeMismatch { .. }
            | Reason::OrderingOrArithmeticOnAnId
            | Reason::LabelsDiffer
            | Reason::InfiniteType
            | Reason::WrongArgumentCount
            | Reason::AnnotationTooGeneral
            | Reason::UnknownName
            | Reason::UnknownType
            | Reason::Cyclic
            | Reason::ModeMismatch
            | Reason::FormNotTyped
    )
}

struct Run {
    broken: Vec<String>,
    built: PathBuf,
    quint_package: String,
    script: String,
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [fixtures, built, quint_package, script, rest @ ..] = args.as_slice() else {
        eprintln!("quint-skin: needs the fixtures, a directory to build in, Quint's package and its script");
        return ExitCode::from(2);
    };
    let corpus = rest.first().map(PathBuf::from);
    let run = Run {
        broken: Vec::new(),
        built: PathBuf::from(built),
        quint_package: quint_package.clone(),
        script: script.clone(),
    };
    match judge(run, Path::new(fixtures), corpus.as_deref()) {
        Ok(broken) if broken.is_empty() => ExitCode::SUCCESS,
        Ok(broken) => {
            for line in &broken {
                println!("quint-skin: {line}");
            }
            ExitCode::FAILURE
        }
        Err(why) => {
            eprintln!("quint-skin: {why}");
            ExitCode::from(2)
        }
    }
}

fn judge(mut run: Run, fixtures: &Path, corpus: Option<&Path>) -> Result<Vec<String>, String> {
    closed_list_is_the_librarys(&mut run, fixtures)?;
    let tree = run.built.join("tree");
    fs::create_dir_all(&tree).map_err(|e| e.to_string())?;
    fs::write(tree.join("temper.qnt"), LIBRARY).map_err(|e| e.to_string())?;
    let shop = fs::read_to_string(fixtures.join("shop/shop.qnt")).map_err(|e| format!("shop.qnt: {e}"))?;
    fs::write(tree.join("shop.qnt"), &shop).map_err(|e| e.to_string())?;

    whole_form_loads(&mut run, &shop);
    let mut quint_files = vec![tree.join("temper.qnt"), tree.join("shop.qnt")];
    quint_files.extend(edited_parts(&mut run, &shop, &tree)?);
    let refused = named_refusals(&mut run, fixtures, &tree)?;
    quint_files.extend(refused);
    let ill_typed = ill_typed_files(fixtures, &tree)?;
    quint_files.extend(ill_typed.iter().map(|file| file.written.clone()));

    let mut compared_files = tree_quint_files()?;
    compared_files.extend(fixture_apps(&mut run, fixtures, &tree)?);
    if let Some(corpus) = corpus {
        if !corpus.is_dir() {
            return Err(format!("the corpus is missing at {}", corpus.display()));
        }
        let mut in_corpus = Vec::new();
        qnt_files(corpus, &mut in_corpus)?;
        if in_corpus.is_empty() {
            return Err(format!("no .qnt file under {}", corpus.display()));
        }
        compared_files.extend(in_corpus);
    }
    quint_files.extend(compared_files.iter().cloned());

    let quint = ask_quint(&run, &quint_files)?;
    ill_typed_are_refused(&mut run, &ill_typed, &quint);
    partial_assignment_is_quints_to_miss(&mut run, &tree, &quint);
    let mut totals = Totals::default();
    for file in [tree.join("temper.qnt"), tree.join("shop.qnt")].iter().chain(&compared_files) {
        compare_file(&mut run, file, &quint, &mut totals)?;
    }
    println!(
        "quint-skin: {} files, {} definitions compared with Quint; v2 refused {} files whole and {} definitions Quint takes",
        totals.files, totals.compared, totals.refused_files, totals.refused_definitions
    );
    if totals.compared == 0 {
        run.broken.push("no definition was compared with Quint".to_string());
    }
    Ok(run.broken)
}

/// The whole apps another check runs through the step, each with its marked part written. Each must load.
fn fixture_apps(run: &mut Run, fixtures: &Path, tree: &Path) -> Result<Vec<PathBuf>, String> {
    let mut written = Vec::new();
    for path in sorted_files(&fixtures.join("apps"))?.into_iter().chain(sorted_files(&fixtures.join("forms"))?) {
        let shown = path.file_name().unwrap_or_default().to_string_lossy().to_string();
        let text = fs::read_to_string(&path).map_err(|e| format!("{shown}: {e}"))?;
        let generated = with_generated(&text);
        if let Err(refusal) = read_spec(&generated, Reading::Fresh) {
            run.broken.push(format!("{shown} is refused: {refusal:?}"));
        }
        let copy = tree.join(format!("app_{shown}"));
        fs::write(&copy, generated).map_err(|e| e.to_string())?;
        written.push(copy);
    }
    if written.is_empty() {
        return Err("checks/quint-skin/apps holds no fixture".to_string());
    }
    Ok(written)
}

fn closed_list_is_the_librarys(run: &mut Run, fixtures: &Path) -> Result<(), String> {
    let first_line = LIBRARY.lines().next().unwrap_or_default();
    let said = first_line.split_once(LIBRARY_VERSION).map(|(_, rest)| rest);
    let version = said.and_then(|rest| rest.split_whitespace().next()).and_then(|word| word.parse::<u64>().ok());
    if version != Some(temper_ir::encoding::IR_VERSION.0) {
        run.broken.push(format!("the library's first line says it is {version:?}, and the IR's encoding version versions it"));
    }
    let Ok(spec) = parse(LIBRARY) else {
        run.broken.push("the library does not parse".to_string());
        return Ok(());
    };
    let Ok(builtin) = builtin_tree() else {
        run.broken.push("the builtins do not parse".to_string());
        return Ok(());
    };
    let names = builtin_names(&builtin);
    let is_builtin = |name: &str| names.contains(name) || builtins::is_builtin_form(name);
    let sources = [
        Source { text: builtins::SIGNATURES, spec: &builtin, is_library: true },
        Source { text: LIBRARY, spec: &spec, is_library: true },
    ];
    let Ok(program) = Program::index(&sources, &is_builtin) else {
        run.broken.push("the library does not index".to_string());
        return Ok(());
    };
    let module = program.module_named("temper").and_then(|index| program.module(index));
    let constructors = |of: &str| -> Vec<String> {
        match module.and_then(|module| module.types.get(of)) {
            Some(TypeDeclared::Sum { variants, .. }) => variants.iter().map(|variant| variant.label.text.to_string()).collect(),
            _ => Vec::new(),
        }
    };
    let listed: BTreeSet<&str> = module
        .and_then(|module| value_of(module, "temper_closed_operators"))
        .and_then(list_items)
        .map(|items| items.iter().filter_map(text_of).collect())
        .unwrap_or_default();
    let lowered: BTreeSet<&str> = OPERATORS.iter().chain(FORMS.iter()).copied().collect();
    if listed.is_empty() {
        run.broken.push("the library lists no closed operator".to_string());
    }
    for name in listed.difference(&lowered) {
        run.broken.push(format!("the library lists {name}, which the skin does not lower"));
    }
    for name in lowered.difference(&listed) {
        run.broken.push(format!("the skin lowers {name}, which the library does not list"));
    }
    let mut wanted = Vec::new();
    wanted.extend(lowered.iter().map(|name| (operator_file(name), format!("the closed operator {name}"))));
    for (name, kinds) in TWO_OF_A_KIND {
        wanted.extend(kinds.iter().map(|kind| (format!("op_{name}_two_{kind}"), format!("{name} on two {kind}"))));
    }
    for form in RECORD_FORMS.iter().chain(APP_FORMS.iter()) {
        match FILE_OF_EACH_FORM.iter().find(|(named, _)| named == form) {
            Some((_, file)) => wanted.push((file.to_string(), format!("the form {form}"))),
            None => run.broken.push(format!("the form {form} has no ill-typed file this names")),
        }
    }
    for (of, prefix) in FILES_NAMED_BY_CONSTRUCTOR {
        let held = constructors(of);
        if held.is_empty() {
            run.broken.push(format!("the library declares no constructor of {of}"));
        }
        wanted.extend(held.iter().map(|one| (format!("{prefix}{one}"), format!("the form {one} of {of}"))));
    }
    for (of, _, _) in FILE_OF_EACH_CONSTRUCTOR {
        for one in constructors(of) {
            match FILE_OF_EACH_CONSTRUCTOR.iter().find(|(type_of, named, _)| *type_of == of && *named == one) {
                Some((_, _, file)) => wanted.push((file.to_string(), format!("the form {one} of {of}"))),
                None => run.broken.push(format!("the form {one} of {of} has no ill-typed file this names")),
            }
        }
    }
    let files = sorted_files(&fixtures.join("ill-typed"))?;
    let stems: BTreeSet<String> = files.iter().filter_map(|path| Some(path.file_stem()?.to_string_lossy().to_string())).collect();
    for (file, what) in wanted {
        if !stems.contains(&file) {
            run.broken.push(format!("{what} has no ill-typed file: ill-typed/{file}.qnt"));
        }
    }
    Ok(())
}

/// The ill-typed file of a closed operator. A capitalised operator builds a literal, as `Set(1, 2)` does, and its file
/// says so, so that it never differs only in case from the method of the same word, as `set` from `Set`: a
/// case-insensitive disk holds such a pair as one file (checks/87-no-case-only-paths).
fn operator_file(name: &str) -> String {
    if name.starts_with(|first: char| first.is_uppercase()) { format!("op_{name}_literal") } else { format!("op_{name}") }
}

fn whole_form_loads(run: &mut Run, shop: &str) {
    if let Err(refusal) = read_spec(shop, Reading::Fresh) {
        run.broken.push(format!("the whole-form fixture is refused: {refusal:?}"));
    }
    match write_generated(shop) {
        Ok(written) if written == shop => {}
        Ok(_) => run.broken.push("the generator writes the fixture differently from how it stands".to_string()),
        Err(refusal) => run.broken.push(format!("the generator refuses the whole-form fixture: {refusal:?}")),
    }
}

/// A spec whose marked part was edited by hand, each way. Returns the file Quint is asked about.
fn edited_parts(run: &mut Run, shop: &str, tree: &Path) -> Result<Vec<PathBuf>, String> {
    let begin = "  // temper:generated begin\n";
    let end = "  // temper:generated end\n";
    let assignment = "item_record_out' =";
    let Some(start) = shop.find(begin) else {
        return Err("the fixture has no marked part".to_string());
    };
    let Some(close) = shop.find(end) else {
        return Err("the fixture's marked part has no end".to_string());
    };
    if !shop.contains(assignment) {
        return Err("the fixture's marked part has no assignment to drop".to_string());
    }
    // Dropped from every action of its table, Quint's typechecker has nothing to compare it with.
    let dropped: String = shop.split_inclusive('\n').filter(|line| !line.contains(assignment)).collect();
    let edits = [
        ("a character changed", shop.replacen("Set(Held)", "Set(Returned)", 1), "GeneratedPartDiffers"),
        ("one assignment dropped", dropped.clone(), "GeneratedPartDiffers"),
        ("the begin marker gone", shop.replacen(begin, "", 1), "MarkerMisplaced"),
        ("the end marker gone", shop.replacen(end, "", 1), "MarkerMisplaced"),
        (
            "the part gone",
            format!("{}{}", &shop[..start], &shop[close + end.len()..]),
            "GeneratedPartMissing",
        ),
    ];
    for (what, edited, reason) in &edits {
        match read_spec(edited, Reading::Fresh) {
            Ok(_) => run.broken.push(format!("a spec with {what} in its marked part is accepted")),
            Err(refusal) if !format!("{:?}", refusal.reason).starts_with(reason) => run.broken.push(format!(
                "a spec with {what} in its marked part is refused as {:?}, not {reason}",
                refusal.reason
            )),
            Err(_) => {}
        }
    }
    let partial = tree.join("partial_assignment.qnt");
    fs::write(&partial, &dropped).map_err(|e| e.to_string())?;
    Ok(vec![partial])
}

fn partial_assignment_is_quints_to_miss(run: &mut Run, tree: &Path, quint: &Quint) {
    match quint.files.get(&tree.join("partial_assignment.qnt")) {
        Some(file) if file.accepted => {}
        Some(file) => run.broken.push(format!(
            "Quint refuses the dropped assignment, so this does not show what the loader adds: {}",
            file.first_error
        )),
        None => run.broken.push("Quint said nothing of the dropped assignment".to_string()),
    }
}

fn sorted_files(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut found: Vec<PathBuf> = fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.extension().is_some_and(|kind| kind == "qnt"))
        .collect();
    found.sort();
    Ok(found)
}

fn with_generated(text: &str) -> String {
    write_generated(text).unwrap_or_else(|_| text.to_string())
}

/// Each file under `refused/`, and where a generated copy of it stands for Quint.
fn named_refusals(run: &mut Run, fixtures: &Path, tree: &Path) -> Result<Vec<PathBuf>, String> {
    let dir = fixtures.join("refused");
    let files = sorted_files(&dir)?;
    if files.is_empty() {
        return Err(format!("{} holds no fixture", dir.display()));
    }
    let mut written = Vec::new();
    for path in files {
        let shown = path.file_name().unwrap_or_default().to_string_lossy().to_string();
        let text = fs::read_to_string(&path).map_err(|e| format!("{shown}: {e}"))?;
        let Some(reason) = text.lines().next().and_then(|line| line.strip_prefix("// refused: ")) else {
            return Err(format!("{shown} does not say what it is refused for"));
        };
        // A file refused for what it lacks is refused at its first line, so its first line is the one to mark.
        let reason = reason.split(" // here").next().unwrap_or(reason);
        let generated = write_generated(&text);
        // The generated part stands before later modules, so the line is the line of what is read.
        let here = marked_place(generated.as_ref().unwrap_or(&text));
        let outcome = generated.as_ref().map_or_else(|refusal| Err(refusal.clone()), |ready| read_spec(ready, Reading::Fresh).map(|_| ()));
        match outcome {
            Ok(()) => run.broken.push(format!("{shown} is accepted, and must be refused as {reason}")),
            Err(refusal) => {
                let said = format!("{:?}", refusal.reason);
                let at = (refusal.location.line, refusal.location.column, refusal.naming.as_ref().map(|name| name.as_str()));
                if !said.starts_with(reason) {
                    run.broken.push(format!("{shown} is refused as {said}, not {reason}"));
                } else if at.0 == 0 || at.1 == 0 {
                    run.broken.push(format!("{shown} is refused with no line and column"));
                } else {
                    match &here {
                        Some((line, column, naming)) if (*line, *column, naming.as_deref()) == at => {}
                        Some((line, column, naming)) => run.broken.push(format!(
                            "{shown} is refused at line {} column {} naming {:?}, and the file marks line {line} column {column} naming {naming:?}",
                            at.0, at.1, at.2
                        )),
                        None => run.broken.push(format!(
                            "{shown} marks no place, and is refused at line {} column {} naming {:?}",
                            at.0, at.1, at.2
                        )),
                    }
                }
            }
        }
        let copy = tree.join(format!("refused_{shown}"));
        fs::write(&copy, generated.unwrap_or(text)).map_err(|e| e.to_string())?;
        written.push(copy);
    }
    Ok(written)
}

/// The place a file marks as what it is refused at: `// here <column>` or `// here <column> naming <name>`, on the
/// line of the refusal. A file whose mark says no column marks no place.
fn marked_place(text: &str) -> Option<(usize, usize, Option<String>)> {
    let (at, mark) = text.lines().enumerate().find_map(|(at, line)| Some((at, line.split_once("// here ")?.1)))?;
    let mut words = mark.split_whitespace();
    let column = words.next()?.parse().ok()?;
    let naming = match (words.next(), words.next()) {
        (None, None) => None,
        (Some("naming"), Some(name)) => Some(name.to_string()),
        _ => return None,
    };
    Some((at + 1, column, naming))
}

struct IllTyped {
    shown: String,
    by_the_typechecker: bool,
    written: PathBuf,
    text: String,
}

fn ill_typed_files(fixtures: &Path, tree: &Path) -> Result<Vec<IllTyped>, String> {
    let dir = fixtures.join("ill-typed");
    let mut found = Vec::new();
    for path in sorted_files(&dir)? {
        let shown = path.file_name().unwrap_or_default().to_string_lossy().to_string();
        let text = fs::read_to_string(&path).map_err(|e| format!("{shown}: {e}"))?;
        let by_the_typechecker = match text.lines().next() {
            Some("// ill-typed: type") => true,
            Some("// ill-typed: any") => false,
            _ => return Err(format!("{shown} does not say what kind of ill-typed it is")),
        };
        let generated = with_generated(&text);
        let written = tree.join(format!("ill_typed_{shown}"));
        fs::write(&written, &generated).map_err(|e| e.to_string())?;
        found.push(IllTyped { shown, by_the_typechecker, written, text: generated });
    }
    if found.is_empty() {
        return Err(format!("{} holds no fixture", dir.display()));
    }
    Ok(found)
}

fn ill_typed_are_refused(run: &mut Run, files: &[IllTyped], quint: &Quint) {
    for file in files {
        match quint.files.get(&file.written) {
            Some(answer) if answer.accepted => {
                run.broken.push(format!("{}: Quint accepts it, so it is no ill-typed file", file.shown));
            }
            Some(_) => {}
            None => run.broken.push(format!("{}: Quint said nothing of it", file.shown)),
        }
        match read_spec(&file.text, Reading::Fresh) {
            Ok(_) => run.broken.push(format!("{}: Quint refuses it and v2 accepts it", file.shown)),
            Err(refusal) if file.by_the_typechecker && !is_a_type_refusal(&refusal.reason) => {
                run.broken.push(format!(
                    "{}: v2 refuses it as {:?}, and its typechecker should have",
                    file.shown, refusal.reason
                ));
            }
            // A file whose part could not be written says nothing of the form it was written to show.
            Err(refusal) if matches!(refusal.reason, Reason::GeneratedPartMissing) => {
                run.broken.push(format!("{}: v2 refuses it only for its missing generated part", file.shown));
            }
            Err(_) => {}
        }
    }
}

// ---- asking Quint ----

#[derive(Default)]
struct QuintFile {
    accepted: bool,
    first_error: String,
    /// By module and name: the type, the state read and the state updated.
    definitions: BTreeMap<(String, String), (String, String, String)>,
}

#[derive(Default)]
struct Quint {
    files: BTreeMap<PathBuf, QuintFile>,
}

/// Where Quint's answers on these files stay, under the hash of all it reads: the script, the pinned package, these files
/// and every Quint file in the tree, any of which they may import. So only a change to one runs Quint again, as what
/// passed stays for the proofs. The files this writes for Quint are named apart from where they are written, which differs
/// from run to run. A file from outside both, as the private corpus is, may import anything, so that keeps nothing.
fn kept_answers(run: &Run, files: &[PathBuf]) -> Option<(PathBuf, String, String)> {
    let root = std::env::current_dir().ok()?.display().to_string();
    let built = run.built.display().to_string();
    if !files.iter().all(|file| file.starts_with(&root) || file.starts_with(&built)) {
        return None;
    }
    let git = |args: &[&str]| -> Option<String> {
        let out = Command::new("git").args(args).output().ok()?;
        out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
    };
    let state = git(&["rev-parse", "--path-format=absolute", "--git-common-dir"])?;
    let mut read: Vec<String> = vec![run.script.clone(), format!("{}/package.json", run.quint_package)];
    read.extend(files.iter().map(|file| file.display().to_string()));
    read.extend(git(&["ls-files", "--", "*.qnt"])?.lines().map(str::to_string));
    let hashes = Command::new("sha256sum").args(&read).output().ok()?;
    if !hashes.status.success() {
        return None;
    }
    let hashes = String::from_utf8_lossy(&hashes.stdout).replace(&built, "BUILT").replace(&root, "ROOT");
    let hashed = Command::new("sh")
        .args(["-c", "printf %s \"$0\" | sha256sum", &hashes])
        .output()
        .ok()?;
    let name = String::from_utf8_lossy(&hashed.stdout).split(' ').next()?.to_string();
    let dir = Path::new(&state).join("temper-v2/quint-said");
    fs::create_dir_all(&dir).ok()?;
    Some((dir.join(name), root, built))
}

/// Runs the script over the files, a few at a time, since it takes a while for each.
fn ask_quint(run: &Run, files: &[PathBuf]) -> Result<Quint, String> {
    let kept = kept_answers(run, files);
    if let Some((path, root, built)) = &kept
        && let Ok(said) = fs::read_to_string(path)
    {
        let mut quint = Quint::default();
        read_answers(&said.replace("\u{1}BUILT\u{1}", built).replace("\u{1}ROOT\u{1}", root), &mut quint)?;
        return Ok(quint);
    }
    let jobs: usize = thread::available_parallelism().map_or(1, |count| count.get()).clamp(1, 8);
    let chunk = files.len().div_ceil(jobs).max(1);
    let mut workers = Vec::new();
    for (at, part) in files.chunks(chunk).enumerate() {
        let list = run.built.join(format!("quint-list-{at}"));
        let output = run.built.join(format!("quint-out-{at}"));
        let text: Vec<String> = part.iter().map(|path| path.display().to_string()).collect();
        fs::write(&list, text.join("\n")).map_err(|e| e.to_string())?;
        let (package, script) = (run.quint_package.clone(), run.script.clone());
        workers.push(thread::spawn(move || {
            let status = Command::new("node").arg(&script).arg(&package).arg(&list).arg(&output).status();
            (status, output)
        }));
    }
    let mut quint = Quint::default();
    let mut all_said = String::new();
    for worker in workers {
        let (status, output) = worker.join().map_err(|_| "a worker stopped".to_string())?;
        let status = status.map_err(|e| format!("node: {e}"))?;
        if !status.success() {
            return Err("Quint's script did not finish".to_string());
        }
        let said = fs::read_to_string(&output).map_err(|e| e.to_string())?;
        read_answers(&said, &mut quint)?;
        all_said.push_str(&said);
    }
    if let Some((path, root, built)) = &kept {
        let moved = path.with_extension(format!("new-{}", std::process::id()));
        let said = all_said.replace(built, "\u{1}BUILT\u{1}").replace(root, "\u{1}ROOT\u{1}");
        if fs::write(&moved, said).is_ok() {
            fs::rename(&moved, path).ok();
        }
    }
    Ok(quint)
}

fn read_answers(said: &str, quint: &mut Quint) -> Result<(), String> {
    let mut current: Option<PathBuf> = None;
    for line in said.lines() {
        let parts: Vec<&str> = line.split('\t').collect();
        match parts.as_slice() {
            ["F", file, verdict, _, first_error] => {
                let path = PathBuf::from(file);
                quint.files.insert(
                    path.clone(),
                    QuintFile {
                        accepted: *verdict == "accepted",
                        first_error: first_error.to_string(),
                        definitions: BTreeMap::new(),
                    },
                );
                current = Some(path);
            }
            ["D", module, name, ty, reads, updates] => {
                let Some(file) = current.as_ref().and_then(|path| quint.files.get_mut(path)) else {
                    return Err(format!("Quint's answer has a definition before any file: {line}"));
                };
                file.definitions.insert(
                    (module.to_string(), name.to_string()),
                    (ty.to_string(), reads.to_string(), updates.to_string()),
                );
            }
            _ => return Err(format!("Quint's answer has a line of no known form: {line}")),
        }
    }
    Ok(())
}

// ---- every Quint file ----

fn tree_quint_files() -> Result<Vec<PathBuf>, String> {
    let listed = Command::new("git")
        .args(["ls-files", "*.qnt"])
        .output()
        .map_err(|e| format!("git ls-files: {e}"))?;
    if !listed.status.success() {
        return Err("git ls-files failed".to_string());
    }
    let root = std::env::current_dir().map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&listed.stdout);
    let files: Vec<PathBuf> = text
        .lines()
        // These are judged above, each with its marked part written.
        .filter(|path| !path.starts_with("checks/quint-skin/"))
        .map(|path| root.join(path))
        .collect();
    if files.len() < 50 {
        return Err(format!("only {} Quint files in the tree, and it holds 50", files.len()));
    }
    Ok(files)
}

fn qnt_files(dir: &Path, into: &mut Vec<PathBuf>) -> Result<(), String> {
    for entry in fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))? {
        let path = entry.map_err(|e| e.to_string())?.path();
        if path.is_dir() {
            qnt_files(&path, into)?;
        } else if path.extension().is_some_and(|kind| kind == "qnt") {
            into.push(path);
        }
    }
    into.sort();
    Ok(())
}

#[derive(Default)]
struct Totals {
    files: usize,
    compared: usize,
    refused_files: usize,
    refused_definitions: usize,
}

/// The file's imports, those first, as a program sees them. Text and trees live as long as the run.
fn sources_of(path: &Path, seen: &mut BTreeSet<PathBuf>, out: &mut Vec<(&'static str, &'static Spec<'static>, PathBuf)>) -> Result<(), String> {
    if !seen.insert(path.to_path_buf()) {
        return Ok(());
    }
    let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let text: &'static str = Box::leak(text.into_boxed_str());
    let spec: &'static Spec<'static> = match parse(text) {
        Ok(spec) => Box::leak(Box::new(spec)),
        Err(_) => return Err("parse".to_string()),
    };
    for module in &spec.modules {
        for declaration in &module.declarations {
            if let temper_quint_parser::DeclarationKind::Import(import) = &declaration.kind
                && let Some(source) = &import.source
            {
                let mut imported = path.parent().unwrap_or(Path::new(".")).join(source.text);
                imported.as_mut_os_string().push(".qnt");
                sources_of(&imported, seen, out)?;
            }
        }
    }
    out.push((text, spec, path.to_path_buf()));
    Ok(())
}

fn compare_file(run: &mut Run, path: &Path, quint: &Quint, totals: &mut Totals) -> Result<(), String> {
    let Some(answer) = quint.files.get(path) else {
        return Err(format!("Quint said nothing of {}", path.display()));
    };
    totals.files += 1;
    let shown = path.display().to_string();
    let mut sources = Vec::new();
    if sources_of(path, &mut BTreeSet::new(), &mut sources).is_err() {
        // v2's parser refuses it, which `checks/49-quint-parser` holds to Quint's.
        totals.refused_files += 1;
        return Ok(());
    }
    let builtin = builtin_tree().map_err(|refusal| format!("the builtins: {refusal:?}"))?;
    let names = builtin_names(&builtin);
    let is_builtin = |name: &str| names.contains(name) || builtins::is_builtin_form(name);
    let mut all = vec![Source { text: builtins::SIGNATURES, spec: &builtin, is_library: true }];
    let last = sources.len().saturating_sub(1);
    for (at, (text, spec, _)) in sources.iter().enumerate() {
        all.push(Source { text, spec, is_library: at != last });
    }
    // Under the library that ships, its own types are types of their own. Any other library is Quint's reading.
    let nominal = sources.iter().any(|(text, _, _)| *text == LIBRARY) && sources.len() > 1;
    let program = match Program::index(&all, &is_builtin) {
        Ok(program) => program,
        Err(refusal) => {
            totals.refused_files += 1;
            if answer.accepted && std::env::var_os("QUINT_SKIN_SAY").is_some() {
                println!("quint-skin: note: v2 refuses {shown} whole: {refusal:?}");
            }
            return Ok(());
        }
    };
    let builtins_at = program.module_named(BUILTIN_MODULE).unwrap_or_default();
    let typed = typecheck(&program, builtins_at, nominal);
    let of_this_file = |module: usize| program.module(module).is_some_and(|found| !found.is_library);
    let mut every_definition_typed = true;
    let mut compared_here = 0;
    for (module, name, verdict) in &typed.definitions {
        if !of_this_file(*module) {
            continue;
        }
        let module_name = program.module(*module).map_or("", |found| found.name);
        let Verdict::Typed(known) = verdict else {
            every_definition_typed = false;
            totals.refused_definitions += usize::from(answer.accepted);
            if answer.accepted && std::env::var_os("QUINT_SKIN_SAY").is_some() {
                println!("quint-skin: note: {shown}: {module_name}::{name}: {verdict:?}");
            }
            continue;
        };
        if !answer.accepted {
            continue;
        }
        let Some((ty, reads, updates)) = answer.definitions.get(&(module_name.to_string(), name.to_string())) else {
            run.broken.push(format!("{shown}: {module_name}::{name}: v2 types it and Quint has no such definition"));
            continue;
        };
        compared_here += 1;
        let mine = typed.shown(verdict).unwrap_or_default();
        if mine != *ty {
            run.broken.push(format!("{shown}: {module_name}::{name}: v2 says {mine}, Quint says {ty}"));
        }
        let joined = |set: &BTreeSet<String>| set.iter().cloned().collect::<Vec<_>>().join(",");
        if joined(&known.reads) != *reads {
            run.broken.push(format!(
                "{shown}: {module_name}::{name}: v2 reads [{}], Quint reads [{reads}]",
                joined(&known.reads)
            ));
        }
        if joined(&known.updates) != *updates {
            run.broken.push(format!(
                "{shown}: {module_name}::{name}: v2 updates [{}], Quint updates [{updates}]",
                joined(&known.updates)
            ));
        }
    }
    totals.compared += compared_here;
    if !answer.accepted && every_definition_typed {
        run.broken.push(format!("{shown}: v2 takes it whole and Quint refuses it: {}", answer.first_error));
    }
    Ok(())
}
