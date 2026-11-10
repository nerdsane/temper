//! `checks/49-calling-module-build` (S-MODULE-02, S-MODULE-08, S-MODULE-11), through the real build step, the pinned Verus
//! and rustc, the program that compiles and the real engine. Exit 1 is a broken rule, and exit 2 means this could not run.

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
use temper_ir::hash::sha256;
use temper_ir::kinds::module::{ModuleContract, ModuleForm};
use temper_ir::limits::{Count, DESTINATION_DEADLINE_CEILING};
use temper_ir::values::{Int, Name, Type, Value};
use temper_kernel::module_call::{
    DeclaredInputs, DoorAsking, DoorMethod, DoorReply, DoorRequest, Given, ModuleDoor, RunStopped,
};
use temper_wasm::{LoadedModule, ModuleHost};

/// A calling module of two calls at most: a POST with one header, and then, if its input names a path for it, a GET there,
/// each to the one destination its contract declares. It answers what its last reply says, each arm of the reply's type
/// its own answer, so Verus proves it for any reply.
const PAGES: &str = r#"
pub fn call(input: Input) -> (answer: Option<Answer>) {
    let Input { body, header, path, then, then_body, value } = input;
    let mut headers: Vec<(String, String)> = Vec::new();
    headers.push((header, value));
    let first = door_call(DoorRequest { destination: DoorDestination::keeper, method: DoorMethod::Post, path, headers, body });
    let reply = match then {
        Input_then::Again(again) => {
            let none: Vec<(String, String)> = Vec::new();
            door_call(DoorRequest { destination: DoorDestination::keeper, method: DoorMethod::Get, path: again, headers: none, body: then_body })
        }
        Input_then::Once => first,
    };
    Some(match reply {
        DoorReply::Answered(heard) => {
            let DoorAnswer { status, body } = heard;
            Answer::Answered(Answer_Answered { body, status })
        }
        DoorReply::Failed(status) => Answer::Failed(status),
        DoorReply::Refused => Answer::Refused,
        DoorReply::Unknown => Answer::Unknown,
    })
}
"#;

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
        source_hash: sha256(PAGES.as_bytes()).0.to_vec(),
        form: ModuleForm::Calling {
            destinations: vec![name(KEEPER)],
        },
        input,
        answer,
        constraints: Vec::new(),
    }
}

/// A door that hands each call the next of these replies, and keeps each request it was given.
struct StandIn {
    replies: Vec<Result<DoorReply, RunStopped>>,
    heard: std::sync::Arc<std::sync::Mutex<Vec<(u32, DoorRequest)>>>,
}

impl ModuleDoor for StandIn {
    fn call(&mut self, place: u32, request: DoorRequest, _: Count) -> DoorAsking<'_> {
        if let Ok(mut heard) = self.heard.lock() {
            heard.push((place, request));
        }
        let reply = if self.replies.is_empty() {
            Err(RunStopped)
        } else {
            self.replies.remove(0)
        };
        Box::pin(async move { reply })
    }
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

/// One run of the built module with these replies, and what reached the door.
fn run_with(
    module: &LoadedModule,
    contract: &ModuleContract,
    then: Option<&str>,
    replies: Vec<Result<DoorReply, RunStopped>>,
) -> Result<(Result<Option<Value>, String>, Vec<(u32, DoorRequest)>), String> {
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
    let given: BTreeMap<Name, Given<'_>> = [
        (name("body"), Given::Built(text("hello"))),
        (name("header"), Given::Built(text("x-one"))),
        (name("path"), Given::Built(text("ask"))),
        (name("then"), Given::Built(then)),
        (name("then_body"), Given::Built(text(""))),
        (name("value"), Given::Built(text("1"))),
    ]
    .into();
    let inputs = DeclaredInputs::gather(contract, &given).map_err(|why| format!("{why:?}"))?;
    let heard = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let door = Box::new(StandIn {
        replies,
        heard: heard.clone(),
    });
    let ran = finished(module.run_calling(&inputs, door));
    let heard = heard.lock().map(|heard| heard.clone()).unwrap_or_default();
    let ended = match ran {
        Ok(report) => report.ended.map_err(|failed| format!("failed {failed:?}")),
        Err(RunStopped) => Err("stopped".to_string()),
    };
    Ok((ended, heard))
}

fn answered(status: u64, body: &str) -> Value {
    let fields: BTreeMap<Name, Value> = [
        (name("body"), text(body)),
        (name("status"), Value::Milliseconds(Int::from_i128(i128::from(status)))),
    ]
    .into();
    Value::Sum {
        variant: name("Answered"),
        payload: Some(Box::new(Value::Record(fields.into()))),
    }
}

fn request(method: DoorMethod, path: &str, headers: &[(&str, &str)], body: &str) -> DoorRequest {
    DoorRequest {
        destination: name(KEEPER),
        method,
        path: path.to_owned(),
        headers: headers.iter().map(|(header, value)| ((*header).to_owned(), (*value).to_owned())).collect(),
        body: body.to_owned(),
    }
}

fn run(found: &Found, compiler: &Compiler, broken: &mut Vec<String>) -> Result<(), String> {
    let contract = contract();
    let wit = interface_file(&contract).map_err(|why| format!("no interface: {why}"))?;
    if !wit.contains("import door-call: func(request: %door-request) -> %door-reply;") {
        broken.push(format!("a calling module's interface imports no door: {wit}"));
    }
    found.builder("calling").prove_and_build(&contract, PAGES).map_err(|why| format!("it did not build: {why}"))?;
    let path = built_module_path(&format!("{}/stores/calling", found.built), &contract);
    let built = fs::read(&path).map_err(|why| format!("{path}: {why}"))?;
    let read = compiler.read(&contract.form, &built);
    if read != Read::Taken {
        broken.push(format!("a calling module built from Rust reads as {read:?}"));
    }
    let as_pure = compiler.read(&ModuleForm::Pure, &built);
    if as_pure != Read::Refused("door-call".to_owned()) {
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

    let first = request(DoorMethod::Post, "ask", &[("x-one", "1")], "hello");
    let again = request(DoorMethod::Get, "again", &[], "");
    let ok = |body: &str| {
        Ok(DoorReply::Answered {
            status: 200,
            body: body.to_owned(),
        })
    };
    let (ended, heard) = run_with(&module, &contract, Some("again"), vec![ok("first"), ok("second")])?;
    let wanted = vec![(0, first.clone()), (1, again.clone())];
    if heard != wanted {
        broken.push(format!("a run of two calls asked the door {heard:?}, and its source asks {wanted:?}"));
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
        (DoorReply::Failed { status: 503 }, Value::Sum {
            variant: name("Failed"),
            payload: Some(Box::new(Value::Milliseconds(Int::from_i128(503)))),
        }),
        (DoorReply::Refused, Value::Sum {
            variant: name("Refused"),
            payload: None,
        }),
        (DoorReply::Unknown, Value::Sum {
            variant: name("Unknown"),
            payload: None,
        }),
        (
            DoorReply::Answered {
                status: 201,
                body: "made".to_owned(),
            },
            answered(201, "made"),
        ),
    ] {
        let (ended, heard) = run_with(&module, &contract, None, vec![Ok(reply.clone())])?;
        if heard != vec![(0, first.clone())] || ended != Ok(Some(wanted.clone())) {
            broken.push(format!("a run handed {reply:?} asked {heard:?} and answered {ended:?}, not {wanted:?}"));
        }
    }
    let (stopped, heard) = run_with(&module, &contract, Some("again"), vec![ok("first"), Err(RunStopped)])?;
    if stopped != Err("stopped".to_string()) || heard.len() != 2 {
        broken.push(format!("a run whose door said not to go on came to {stopped:?} after {heard:?}"));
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
        println!("49-calling-module-build: a calling module builds from its proved source, loads, and calls the door as it says");
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}
