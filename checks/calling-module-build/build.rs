//! `checks/49-calling-module-build` (S-MODULE-02, S-MODULE-08, S-MODULE-11), through the build step, the pinned Verus and
//! rustc, the program that compiles and the node's engine. Exit 1 is a broken rule, and exit 2 means this could not run.

use std::collections::BTreeMap;
use std::fs;
use std::future::Future;
use std::path::Path;
use std::pin::pin;
use std::process::ExitCode;
use std::task::{Context, Poll, Waker};

#[path = "../module-build/common.rs"]
mod common;
#[path = "../module-host/compiled.rs"]
mod compiled;

use common::{Found, app_files, name};
use compiled::{Compiler, Read};
use temper_admission::modules::{built_module_path, interface_file};
use temper_check::gate::ModuleTools;
use temper_check::loader::load;
use temper_check::loader_checks::Ceilings;
use temper_ir::hash::{bytes_of_hex, sha256};
use temper_ir::kinds::module::{ModuleContract, ModuleForm};
use temper_ir::limits::DESTINATION_DEADLINE_CEILING;
use temper_ir::values::{Int, Name, Type, Value};
use temper_kernel::module_call::{DeclaredInputs, EgressHeard, EgressMethod, EgressReply, EgressRequest, Given, RunStopped};
use temper_wasm::{LoadedModule, ModuleEgress, ModuleHost};

/// A calling module of two calls at most: a POST with one header, and then, if its input names a path for it, a GET there,
/// each to the one destination its contract declares, its bodies bytes. It answers what its last reply says, each arm of the reply's type
/// its own answer, so Verus proves it for any reply.
const PAGES: &str = r#"
pub fn call(input: Input) -> (answer: Option<Answer>) {
    let Input { body, header, path, then, then_body, value } = input;
    let mut headers: Vec<(String, String)> = Vec::new();
    headers.push((header, value));
    let first = egress_call(EgressRequest { destination: EgressDestination::keeper, method: EgressMethod::Post, path, headers, body });
    let reply = match then {
        Input_then::Again(again) => {
            let none: Vec<(String, String)> = Vec::new();
            egress_call(EgressRequest { destination: EgressDestination::keeper, method: EgressMethod::Get, path: again, headers: none, body: then_body })
        }
        Input_then::Once => first,
    };
    Some(match reply {
        EgressReply::Answered(heard) => {
            let EgressAnswer { status, headers: _, body } = heard;
            Answer::Answered(Answer_Answered { body, status })
        }
        EgressReply::Failed(status) => Answer::Failed(status),
        EgressReply::Refused => Answer::Refused,
        EgressReply::Unknown => Answer::Unknown,
        EgressReply::TooLarge(too) => {
            let EgressTooLarge { status, bytes } = too;
            Answer::TooLarge(Answer_TooLarge { bytes, status })
        }
    })
}
"#;

/// The same module as it was written before the egress adapter's reply had its too-large case: four arms.
const FOUR_CASE_PAGES: &str = r#"
pub fn call(input: Input) -> (answer: Option<Answer>) {
    let Input { body, header, path, then, then_body, value } = input;
    let mut headers: Vec<(String, String)> = Vec::new();
    headers.push((header, value));
    let first = egress_call(EgressRequest { destination: EgressDestination::keeper, method: EgressMethod::Post, path, headers, body, keys: Vec::new() });
    let reply = match then {
        Input_then::Again(again) => {
            let none: Vec<(String, String)> = Vec::new();
            egress_call(EgressRequest { destination: EgressDestination::keeper, method: EgressMethod::Get, path: again, headers: none, body: then_body, keys: Vec::new() })
        }
        Input_then::Once => first,
    };
    Some(match reply {
        EgressReply::Answered(heard) => {
            let EgressAnswer { status, body } = heard;
            Answer::Answered(Answer_Answered { body, status })
        }
        EgressReply::Failed(status) => Answer::Failed(status),
        EgressReply::Refused => Answer::Refused,
        EgressReply::Unknown => Answer::Unknown,
    })
}
"#;

/// FOUR_CASE_PAGES as admission built it before the case was there (at 1e30929f18), the component in hex: a module
/// admitted then, which a node must still load and run, handing it a reply too large as `Failed`.
const FOUR_CASE_COMPONENT: &str = include_str!("four_case_pages.component");

/// The too-large arm of PAGES, as it is written there.
const TOO_LARGE_ARM: &str = "        EgressReply::TooLarge(too) => {\n            let EgressTooLarge { status, bytes } = too;\n            Answer::TooLarge(Answer_TooLarge { bytes, status })\n        }\n";

/// What admission's refusal of a source with no too-large arm says first.
const TOO_LARGE_NOT_HANDLED: &str = "egress-reply case too-large not handled";

const KEEPER: &str = "keeper";

fn record(fields: Vec<(&str, Type)>) -> Type {
    let held: BTreeMap<Name, Type> = fields.into_iter().map(|(field, ty)| (name(field), ty)).collect();
    Type::Record(held.into())
}

fn sum(cases: Vec<(&str, Option<Type>)>) -> Type {
    let held: BTreeMap<Name, Option<Type>> = cases.into_iter().map(|(case, ty)| (name(case), ty)).collect();
    Type::Sum(held.into())
}

fn contract() -> ModuleContract {
    let mut contract = four_case_contract();
    contract.source_hash = sha256(PAGES.as_bytes()).0.to_vec();
    contract.input = record(vec![
        ("body", Type::Bytes),
        ("header", Type::Text),
        ("path", Type::Text),
        ("then", sum(vec![("Again", Some(Type::Text)), ("Once", None)])),
        ("then_body", Type::Bytes),
        ("value", Type::Text),
    ]);
    contract.answer = sum(vec![
        (
            "Answered",
            Some(record(vec![("body", Type::Bytes), ("status", Type::Milliseconds)])),
        ),
        ("Failed", Some(Type::Milliseconds)),
        ("Refused", None),
        ("Unknown", None),
        (
            "TooLarge",
            Some(record(vec![("bytes", Type::Milliseconds), ("status", Type::Milliseconds)])),
        ),
    ]);
    contract
}

fn four_case_contract() -> ModuleContract {
    let input = record(vec![
        ("body", Type::Text),
        ("header", Type::Text),
        ("path", Type::Text),
        ("then", sum(vec![("Again", Some(Type::Text)), ("Once", None)])),
        ("then_body", Type::Text),
        ("value", Type::Text),
    ]);
    let answer = sum(vec![
        (
            "Answered",
            Some(record(vec![("body", Type::Text), ("status", Type::Milliseconds)])),
        ),
        ("Failed", Some(Type::Milliseconds)),
        ("Refused", None),
        ("Unknown", None),
    ]);
    ModuleContract {
        name: name("pages"),
        source_hash: sha256(FOUR_CASE_PAGES.as_bytes()).0.to_vec(),
        form: ModuleForm::Calling {
            destinations: vec![name(KEEPER)],
        },
        input,
        answer,
        constraints: Vec::new(),
    }
}

/// An egress adapter that hands each call the next of these replies, and keeps each request it was given.
fn stand_in(
    mut replies: Vec<Result<EgressReply, RunStopped>>,
    heard: std::sync::Arc<std::sync::Mutex<Vec<(u32, EgressRequest)>>>,
) -> ModuleEgress {
    Box::new(move |place, request, _| {
        if let Ok(mut heard) = heard.lock() {
            heard.push((place, request));
        }
        let reply = if replies.is_empty() {
            Err(RunStopped)
        } else {
            replies.remove(0)
        };
        Box::pin(async move { reply })
    })
}

/// What a future comes to, polled here, which every stand-in's call is ready at once for.
fn finished<T>(future: impl Future<Output = T>) -> T {
    let mut future = pin!(future);
    let mut turn = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(done) = future.as_mut().poll(&mut turn) {
            return done;
        }
    }
}

fn text(said: &str) -> Value {
    Value::Text(said.into())
}

/// One run of the built module with these replies, and what reached the egress adapter.
fn run_with(
    module: &LoadedModule,
    contract: &ModuleContract,
    then: Option<&str>,
    replies: Vec<Result<EgressReply, RunStopped>>,
) -> Result<(Result<Option<Value>, String>, Vec<(u32, EgressRequest)>), String> {
    let then = match then {
        Some(path) => Value::Sum {
            variant: name("Again"),
            payload: Some(Box::new(text(path))),
        },
        None => Value::Sum {
            variant: name("Once"),
            payload: None,
        },
    };
    // A module built since bodies were bytes takes its bodies as bytes, and one admitted before as text.
    let bytes_in = matches!(&contract.input, Type::Record(fields) if fields.get(&name("body")) == Some(&Type::Bytes));
    let body_of = |said: &str| if bytes_in { Value::Bytes(said.as_bytes().to_vec()) } else { text(said) };
    let given: BTreeMap<Name, Given<'_>> = [
        (name("body"), Given::Built(body_of("hello"))),
        (name("header"), Given::Built(text("x-one"))),
        (name("path"), Given::Built(text("ask"))),
        (name("then"), Given::Built(then)),
        (name("then_body"), Given::Built(body_of(""))),
        (name("value"), Given::Built(text("1"))),
    ]
    .into();
    let inputs = DeclaredInputs::gather(contract, &given).map_err(|why| format!("{why:?}"))?;
    let heard = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let egress = stand_in(replies, heard.clone());
    let ran = finished(module.run_calling(&inputs, egress));
    let heard = heard.lock().map(|heard| heard.clone()).unwrap_or_default();
    let ended = match ran {
        Ok(report) => report.ended.map_err(|failed| format!("failed {failed:?}")),
        Err(RunStopped) => Err("stopped".to_string()),
    };
    Ok((ended, heard))
}

/// What a module built since bodies were bytes answers of a reply.
fn answered(status: u64, body: &str) -> Value {
    answered_with(status, Value::Bytes(body.as_bytes().to_vec()))
}

/// What a module admitted before bodies were bytes answers of a reply.
fn answered_as_text(status: u64, body: &str) -> Value {
    answered_with(status, text(body))
}

fn answered_with(status: u64, body: Value) -> Value {
    let fields: BTreeMap<Name, Value> = [
        (name("body"), body),
        (name("status"), Value::Milliseconds(Int::from_i128(i128::from(status)))),
    ]
    .into();
    Value::Sum {
        variant: name("Answered"),
        payload: Some(Box::new(Value::Record(fields.into()))),
    }
}

fn request(method: EgressMethod, path: &str, headers: &[(&str, &str)], body: &str) -> EgressRequest {
    EgressRequest {
        destination: name(KEEPER),
        method,
        path: path.to_owned(),
        headers: headers.iter().map(|(header, value)| ((*header).to_owned(), (*value).to_owned())).collect(),
        body: body.as_bytes().to_vec(),
        old_form_keys: Vec::new(),
    }
}

fn run(found: &Found, compiler: &Compiler, broken: &mut Vec<String>) -> Result<(), String> {
    let contract = contract();
    let wit = interface_file(&contract).map_err(|why| format!("no interface: {why}"))?;
    if !wit.contains("import egress-call: func(request: %egress-request) -> %egress-reply;") {
        broken.push(format!("a calling module's interface imports no egress: {wit}"));
    }
    found.builder("calling").prove_and_build(&contract, PAGES).map_err(|why| format!("it did not build: {why}"))?;
    let path = built_module_path(&format!("{}/stores/calling", found.built), &contract);
    let built = fs::read(&path).map_err(|why| format!("{path}: {why}"))?;
    let read = compiler.read(&contract.form, &built);
    if read != Read::Taken {
        broken.push(format!("a calling module built from Rust reads as {read:?}"));
    }
    let as_pure = compiler.read(&ModuleForm::Pure, &built);
    if as_pure != Read::Refused("egress-call".to_owned()) {
        broken.push(format!("a calling module read as a pure one comes to {as_pure:?}"));
    }
    let compiled = compiler.compile(&built);
    let host = ModuleHost::new().map_err(|why| format!("{why:?}"))?;
    let ceilings = Ceilings {
        destination_deadline: DESTINATION_DEADLINE_CEILING.value(),
    };
    let source = "pub fn call(input: Input) -> Option<Answer> { None }\n";
    let app = load(&app_files("true", "", "", "", source), &ceilings)
        .map_err(|why| format!("the fixture app did not load: {why:?}"))?
        .ir;
    let module = host
        .load(&app, &contract, &compiled.named, &compiled.bytes)
        .map_err(|why| format!("a calling module built from Rust did not load: {why:?}"))?;

    let first = request(EgressMethod::Post, "ask", &[("x-one", "1")], "hello");
    let again = request(EgressMethod::Get, "again", &[], "");
    let ok = |body: &str| {
        Ok(EgressReply::Answered {
            status: 200,
            headers: vec![("x-said".to_owned(), "it".to_owned())],
            body: body.as_bytes().to_vec(),
        })
    };
    let (ended, heard) = run_with(&module, &contract, Some("again"), vec![ok("first"), ok("second")])?;
    let wanted = vec![(0, first.clone()), (1, again.clone())];
    if heard != wanted {
        broken.push(format!("a run of two calls asked the egress adapter {heard:?}, and its source asks {wanted:?}"));
    }
    if ended != Ok(Some(answered(200, "second"))) {
        broken.push(format!("a run of two calls answered {ended:?}, and its last reply says 200 and second"));
    }
    // Run again from its first line, handed the same replies, it asks the same: a function of its journal (S-MODULE-11).
    let (again_ended, again_heard) = run_with(&module, &contract, Some("again"), vec![ok("first"), ok("second")])?;
    if again_heard != heard || again_ended != ended {
        broken.push(format!("the same replies gave {again_heard:?} and {again_ended:?} the second time"));
    }
    for (reply, wanted) in [
        (EgressReply::Failed { status: 503 }, Value::Sum {
            variant: name("Failed"),
            payload: Some(Box::new(Value::Milliseconds(Int::from_i128(503)))),
        }),
        (EgressReply::Refused, Value::Sum {
            variant: name("Refused"),
            payload: None,
        }),
        (EgressReply::Unknown, Value::Sum {
            variant: name("Unknown"),
            payload: None,
        }),
        (
            EgressReply::Answered {
                status: 201,
                headers: Vec::new(),
                body: b"made".to_vec(),
            },
            answered(201, "made"),
        ),
        // Since bodies are bytes, any status is an answer, and a body need not be text.
        (
            EgressReply::Answered {
                status: 500,
                headers: Vec::new(),
                body: vec![0xff, 0x00],
            },
            answered_with(500, Value::Bytes(vec![0xff, 0x00])),
        ),
    ] {
        let (ended, heard) = run_with(&module, &contract, None, vec![Ok(reply.clone())])?;
        if heard != vec![(0, first.clone())] || ended != Ok(Some(wanted.clone())) {
            broken.push(format!("a run handed {reply:?} asked {heard:?} and answered {ended:?}, not {wanted:?}"));
        }
    }
    let (stopped, heard) = run_with(&module, &contract, Some("again"), vec![ok("first"), Err(RunStopped)])?;
    if stopped != Err("stopped".to_string()) || heard.len() != 2 {
        broken.push(format!("a run whose egress adapter said not to go on came to {stopped:?} after {heard:?}"));
    }
    too_large(found, compiler, (&host, &app), &module, broken)
}

fn milliseconds(value: u64) -> Value {
    Value::Milliseconds(Int::from_i128(i128::from(value)))
}

fn case(variant: &str, fields: &[(&str, Value)]) -> Value {
    let held: BTreeMap<Name, Value> = fields.iter().map(|(field, value)| (name(field), value.clone())).collect();
    Value::Sum {
        variant: name(variant),
        payload: Some(Box::new(Value::Record(held.into()))),
    }
}

/// A 2xx whose body is text past what a journal holds of one reply: the kernel hands it over as too large, by its status
/// and length, and a body that is not text as failed; a module built with the too-large case is handed that case, and
/// one admitted before the case was there is handed failed under its status, as it was when admitted. A source with no
/// arm for the case is refused, naming it.
fn too_large(
    found: &Found,
    compiler: &Compiler,
    (host, app): (&ModuleHost, &temper_ir::kinds::App),
    module: &LoadedModule,
    broken: &mut Vec<String>,
) -> Result<(), String> {
    const OVER: usize = 1_048_577;
    let heard = |body: Vec<u8>| {
        EgressHeard::Answered {
            status: 200,
            headers: Vec::new(),
            body,
        }
        .as_the_module_reads_it()
    };
    let too_big = heard(vec![b'a'; OVER]);
    let bytes = u64::try_from(OVER).map_err(|why| why.to_string())?;
    if too_big != (EgressReply::TooLarge { status: 200, bytes }) {
        broken.push(format!("a 200 of {OVER} bytes of text is handed over as {too_big:?}, not too large"));
    }
    let at_the_limit = heard(vec![b'a'; OVER - 1]);
    if !matches!(at_the_limit, EgressReply::Answered { status: 200, .. }) {
        broken.push(format!("a 200 of {} bytes of text is handed over as {at_the_limit:?}, not answered", OVER - 1));
    }
    let (ended, _) = run_with(module, &contract(), None, vec![Ok(too_big.clone())])?;
    let wanted = case("TooLarge", &[("bytes", milliseconds(bytes)), ("status", milliseconds(200))]);
    if ended != Ok(Some(wanted.clone())) {
        broken.push(format!("a module built with the too-large case, handed {too_big:?}, answered {ended:?}, not {wanted:?}"));
    }

    let four = four_case_contract();
    let component = bytes_of_hex(FOUR_CASE_COMPONENT.trim()).ok_or("four_case_pages.component is not hex")?;
    if compiler.read(&four.form, &component) != Read::Taken {
        broken.push("a module admitted before the too-large case does not read as a calling module".to_string());
    }
    let compiled = compiler.compile(&component);
    let old = host
        .load(app, &four, &compiled.named, &compiled.bytes)
        .map_err(|why| format!("a module admitted before the too-large case did not load: {why:?}"))?;
    let (ended, _) = run_with(&old, &four, None, vec![Ok(too_big.clone())])?;
    let wanted = Value::Sum {
        variant: name("Failed"),
        payload: Some(Box::new(milliseconds(200))),
    };
    if ended != Ok(Some(wanted.clone())) {
        broken.push(format!("a module admitted before the too-large case, handed {too_big:?}, answered {ended:?}, not {wanted:?}"));
    }
    let reply = |status: u16, body: &[u8]| EgressReply::Answered { status, headers: Vec::new(), body: body.to_vec() };
    let (ended, _) = run_with(&old, &four, None, vec![Ok(reply(201, b"made"))])?;
    if ended != Ok(Some(answered_as_text(201, "made"))) {
        broken.push(format!("a module admitted before the too-large case, answered 201 made, answered {ended:?}"));
    }
    // A module admitted before bodies were bytes is handed what it was then: a 2xx whose body is not text as failed under
    // its status, a 5xx but a 503 as unknown, and any other status as failed.
    for (status, body, wanted) in [
        (200, &[0xff_u8][..], Value::Sum { variant: name("Failed"), payload: Some(Box::new(milliseconds(200))) }),
        (500, &b"down"[..], Value::Sum { variant: name("Unknown"), payload: None }),
        (503, &b"busy"[..], Value::Sum { variant: name("Failed"), payload: Some(Box::new(milliseconds(503))) }),
        (404, &b"none"[..], Value::Sum { variant: name("Failed"), payload: Some(Box::new(milliseconds(404))) }),
    ] {
        let (ended, _) = run_with(&old, &four, None, vec![Ok(reply(status, body))])?;
        if ended != Ok(Some(wanted.clone())) {
            broken.push(format!("a module admitted before bodies were bytes, answered {status}, answered {ended:?}, not {wanted:?}"));
        }
    }

    // The module of today with its too-large arm taken out.
    let no_arm = PAGES.replace(TOO_LARGE_ARM, "");
    if no_arm == PAGES {
        broken.push("the module's source holds no too-large arm to take out".to_string());
    }
    match found.builder("four").prove_and_build(&contract(), &no_arm) {
        Ok(_) => broken.push("a source with no arm for the too-large case was built".to_string()),
        Err(why) if why.to_string().contains(TOO_LARGE_NOT_HANDLED) => {}
        Err(why) => broken.push(format!("a source with no arm for the too-large case is refused as {why}, not naming the case")),
    }
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let [_, verus, rustc, macros, built, compile] = args.as_slice() else {
        eprintln!("49-calling-module-build: usage: build <verus> <rustc> <macros> <built> <the program that compiles>");
        return ExitCode::from(2);
    };
    let found = Found {
        verus: verus.clone(),
        rustc: rustc.clone(),
        macros: macros.clone(),
        built: built.clone(),
        module_compile: compile.clone(),
    };
    let mut broken = Vec::new();
    let compiler = Compiler::new(compile.into(), Path::new(built));
    if let Err(why) = run(&found, &compiler, &mut broken) {
        eprintln!("49-calling-module-build: this could not run: {why}");
        for line in &broken {
            eprintln!("49-calling-module-build: {line}");
        }
        return ExitCode::from(2);
    }
    for line in &broken {
        eprintln!("49-calling-module-build: {line}");
    }
    if broken.is_empty() {
        println!("49-calling-module-build: a calling module builds from its proved source, loads, and calls the egress adapter as it says");
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}
