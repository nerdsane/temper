//! A stand-in for what admission will write of a bundle with modules, for `checks/44-serve-modules`. The install checks
//! refuse every such bundle until they have a module step, so this writes a verdict by hand, says so in its basis, and
//! is no actual run of admission. It stands in for that record alone, not what the node does with it. It compiles each
//! module with the production program, holds what that printed, and writes each file where the node reads it.
//!
//! ```text
//! stand_in <directory to write in> <the program that compiles> <directory of the modules' text>
//! ```
//!
//! It prints the bundle's hash, and leaves the bundle's text in `<directory>/bundle`. Exit 2 means it could not get as far.

use std::process::{Command, ExitCode};
use std::{env, fs};

use temper_ir::encoding::value_to_ir_bytes;
use temper_ir::hash::bundle_hash;
use temper_ir::kinds::action::{Action, Effect, FollowOn, ModulePaths, Sources, Target};
use temper_ir::kinds::expr::Expr;
use temper_ir::kinds::module::{ModuleContract, ModuleForm};
use temper_ir::kinds::policy::{
    ActionRef, AppChange, Decision, Policy, ReadFields, RecordRef, RoleRef, Statement, What, Who,
};
use temper_ir::kinds::principal::CallerKind;
use temper_ir::kinds::record::{Field, Record};
use temper_ir::kinds::{App, BundleLimit};
use temper_ir::limits::{Count, DepthLeft, RECURSION};
use temper_ir::schema::{InputKey, InputSchema, InputSource};
use temper_ir::values::{Int, Name, Type, Value};
use temper_ir::verdict_record::{Basis, THIS_RELEASE, VerdictKey, VerdictRecord};

/// What it says of itself, in the two lists a record may not leave empty.
const A_STAND_IN: &str = "a stand-in: checks/44-serve-modules wrote this verdict, since the gate has no module step yet";
const THE_BUNDLE: &str = "a stand-in for a bundle: its verdict holds its IR\n";
const MODULES: [&str; 3] = ["doubles", "traps", "loops"];
const SOME_INSTRUCTIONS: u64 = 50_000;

fn name(text: &str) -> Name {
    Name::parse(text).expect("a name here is a name")
}

fn field(called: &str, ty: Type, initial: Option<Value>) -> Field {
    Field {
        name: name(called),
        ty,
        index: false,
        server_derived: false,
        personal_to: None,
        initial,
        elements_owned_by: None,
        third_party: None,
        short_lived: None,
        sentence: None,
    }
}

fn set(called: &str, value: Expr) -> Effect {
    Effect::Set {
        on: Target::This,
        field: name(called),
        value,
    }
}

fn status(variant: &str) -> Expr {
    Expr::Variant {
        name: name(variant),
        payload: None,
    }
}

fn taking(key: Option<&str>) -> InputSchema {
    let each = key.into_iter().map(|key| InputKey {
        name: name(key),
        ty: Type::Int,
        source: InputSource::Caller,
    });
    InputSchema { keys: each.collect() }
}

fn action(called: &str, sources: Sources, input: InputSchema, effects: Vec<Effect>, follow_ons: Vec<FollowOn>) -> Action {
    Action {
        name: name(called),
        record: name("Order"),
        sources,
        input,
        guard: vec![],
        effects,
        follow_ons,
        published: false,
        sentence: None,
    }
}

fn the_app() -> App {
    let statuses = ["Asked", "Answered", "Failed"];
    let any = || Sources::Statuses(statuses.iter().map(|one| name(one)).collect());
    let paths = || ModulePaths {
        applied: vec![name("took_answer")],
        failed: vec![name("call_failed")],
        unknown: vec![],
        refused: vec![],
    };
    let mut actions = vec![
        action(
            "took_answer",
            any(),
            taking(Some("answer")),
            vec![set("status", status("Answered")), set("answer", Expr::Input(name("answer")))],
            vec![],
        ),
        action("call_failed", any(), taking(None), vec![set("status", status("Failed"))], vec![]),
    ];
    for module in MODULES {
        actions.push(action(
            &format!("ask_{module}"),
            Sources::Absent,
            taking(Some("amount")),
            vec![set("status", status("Asked")), set("amount", Expr::Input(name("amount")))],
            vec![FollowOn::ModuleCall {
                module: name(module),
                input: Expr::Input(name("amount")),
                paths: paths(),
            }],
        ));
    }
    let person = |what: What| Statement {
        decision: Decision::Permit,
        who: Who::Caller(CallerKind::Person),
        what,
        condition: None,
    };
    let owner = |change: AppChange| Statement {
        decision: Decision::Permit,
        who: Who::Role(RoleRef(name("owner"))),
        what: What::ChangesOfApp(change),
        condition: None,
    };
    let zero = || Some(Value::Int(Int::from_i128(0)));
    App {
        records: vec![Record {
            name: name("Order"),
            fields: vec![
                field("status", Type::Sum(statuses.iter().map(|one| (name(one), None)).collect()), None),
                field("amount", Type::Int, zero()),
                field("answer", Type::Int, zero()),
            ],
            status: name("status"),
            status_sentences: Default::default(),
            superstates: vec![],
            alternate_ids: vec![],
            parent: None,
        }],
        policy: Policy {
            groups: vec![],
            roles: vec![name("owner")],
            statements: vec![
                owner(AppChange::Propose),
                owner(AppChange::Deploy),
                owner(AppChange::GiveGrant),
                owner(AppChange::TakeGrant),
                person(What::Moves {
                    record: RecordRef(name("Order")),
                    actions: actions.iter().map(|one| ActionRef(one.name.clone())).collect(),
                }),
                person(What::Reads {
                    record: RecordRef(name("Order")),
                    fields: ReadFields::All,
                }),
            ],
        },
        actions,
        rules: vec![],
        timers: vec![],
        imports: vec![],
        doors: vec![],
        module_contracts: MODULES
            .iter()
            .map(|module| ModuleContract {
                name: name(module),
                source_hash: vec![],
                form: ModuleForm::Pure,
                input: Type::Int,
                answer: Type::Int,
                constraints: vec![],
            })
            .collect(),
        converters: vec![],
        limits: vec![BundleLimit::ModuleFuel {
            module: name("loops"),
            fuel: Count(SOME_INSTRUCTIONS),
        }],
    }
}

fn run(out: &str, program: &str, modules: &str) -> Result<String, String> {
    let hash = bundle_hash(THE_BUNDLE.as_bytes());
    let place = format!("{out}/{hash}");
    fs::create_dir_all(&place).map_err(|why| format!("{place}: {why}"))?;
    fs::write(format!("{out}/bundle"), THE_BUNDLE).map_err(|why| format!("{out}/bundle: {why}"))?;
    let mut named = Vec::new();
    for module in MODULES {
        let scratch = format!("{out}/{module}.cwasm");
        let ran = Command::new(program)
            .args(["compile", &format!("{modules}/{module}.wat"), &scratch])
            .output()
            .map_err(|why| format!("{program}: {why}"))?;
        let printed = String::from_utf8_lossy(&ran.stdout).trim().to_owned();
        if !ran.status.success() {
            return Err(format!("{module} did not compile: {printed}"));
        }
        let bytes = fs::read(&scratch).map_err(|why| format!("{scratch}: {why}"))?;
        let as_text: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
        fs::write(format!("{place}/{printed}.artefact"), as_text).map_err(|why| format!("{place}: {why}"))?;
        named.push(format!("{module} {printed}"));
    }
    let depth = || DepthLeft::of(RECURSION);
    let stored = value_to_ir_bytes(&the_app(), depth(), depth()).map_err(|why| format!("no stored form: {why:?}"))?;
    let record = VerdictRecord {
        key: VerdictKey {
            bundle: hash.clone(),
            versions: THIS_RELEASE,
        },
        refused_at: None,
        rules: vec![],
        log_positions: vec![],
        compared_with: None,
        holds: Vec::new(),
        basis: Basis {
            trusted_base: vec![A_STAND_IN.to_owned()],
            not_yet_proven: vec![A_STAND_IN.to_owned()],
            ..Basis::default()
        },
        sheet: vec![],
        published: vec![],
        stored: Some(stored.as_slice().to_vec()),
        modules: named,
        review: temper_ir::verdict_record::ModuleReviews::default(),
    };
    let text = record.text().map_err(|why| format!("no text: {why:?}"))?;
    let file = format!("{place}/{}", record.key.file_name());
    fs::write(&file, text).map_err(|why| format!("{file}: {why}"))?;
    Ok(hash)
}

fn main() -> ExitCode {
    let arguments: Vec<String> = env::args().collect();
    let [_, out, program, modules] = arguments.as_slice() else {
        eprintln!("usage: stand_in <directory to write in> <the program that compiles> <directory of the modules' text>");
        return ExitCode::from(2);
    };
    match run(out, program, modules) {
        Ok(hash) => {
            println!("{hash}");
            ExitCode::SUCCESS
        }
        Err(why) => {
            eprintln!("stand_in: {why}");
            ExitCode::from(2)
        }
    }
}
