//! `checks/49-module-build` (S-MODULE-03), through the production build step, the pinned rustc and the node's engine.
//! Exit 1 is a broken rule, and exit 2 means this could not run.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::{Command, ExitCode};

#[path = "common.rs"]
mod common;
#[path = "../module-host/compiled.rs"]
mod compiled;

use common::{Found, PassesAll, app_files, name, pure_contract};
use compiled::{Compiler, Read};
use temper_admission::modules::{BUILT_IN_MODULES, build_file, built_module_path, trusted_lines};
use temper_admission::opaque_core::{CoreHome, asked_in};
use temper_admission::opaque_std::{Home, every_one};
use temper_check::checker::basis::TRUSTED_BASE;
use temper_check::gate::{MODULES, ModuleStepFailed, ModuleSteps, ModuleTools, PARSE, bundle_of_files, verdict_on, verdict_with_modules};
use temper_check::loader::{BundleFile, LoadRefusal, load};
use temper_check::loader_checks::Ceilings;
use temper_ir::hash::sha256;
use temper_ir::kinds::module::{ModuleContract, ModuleForm};
use temper_ir::limits::{Count, DESTINATION_DEADLINE_CEILING};
use temper_ir::values::{Int, Name, Type, Value};
use temper_kernel::module_call::{DeclaredInputs, FailedCall, Given};
use temper_wasm::ModuleHost;

/// What a module's interface can hold, all of it through one call.
const EVERY_SHAPE: &str = r#"
pub fn call(input: Input) -> (answer: Option<Answer>) {
    let Input { note, numbers, phase } = input;
    let mut message: Vec<u8> = Vec::new();
    message.push(104);
    message.push(105);
    let seen = debug_message(message.as_slice());
    let (state, total) = match phase {
        Input_phase::Closed(held) => (Answer_state::Ended(held), 7),
        Input_phase::Open => (Answer_state::Going, 0),
    };
    Some(Answer { items: numbers, label: note, seen, state, total })
}
"#;

fn record(fields: Vec<(&str, Type)>) -> Type {
    let held: BTreeMap<Name, Type> = fields.into_iter().map(|(field, ty)| (name(field), ty)).collect();
    Type::Record(held.into())
}

fn sum(cases: Vec<(&str, Option<Type>)>) -> Type {
    let held: BTreeMap<Name, Option<Type>> = cases.into_iter().map(|(case, ty)| (name(case), ty)).collect();
    Type::Sum(held.into())
}

fn every_shape(source: &str) -> ModuleContract {
    let input = record(vec![
        ("note", Type::Text),
        ("numbers", Type::List(Box::new(Type::Int))),
        ("phase", sum(vec![("Closed", Some(Type::Int)), ("Open", None)])),
    ]);
    let answer = record(vec![
        ("items", Type::List(Box::new(Type::Int))),
        ("label", Type::Text),
        ("seen", Type::Bool),
        ("state", sum(vec![("Ended", Some(Type::Int)), ("Going", None)])),
        ("total", Type::Int),
    ]);
    pure_contract("every_shape", source, input, answer)
}

fn int(number: i128) -> Value {
    Value::Int(Int::from_i128(number))
}

fn built_bytes(store: &str, found: &Found, contract: &ModuleContract) -> Result<Vec<u8>, String> {
    let path = built_module_path(&format!("{}/stores/{store}", found.built), contract);
    fs::read(&path).map_err(|why| format!("{path}: {why}"))
}

/// A build from its own source runs through the production host, with what it answers being what its source says.
fn runs_as_it_says(found: &Found, compiler: &Compiler, broken: &mut Vec<String>) -> Result<(), String> {
    let contract = every_shape(EVERY_SHAPE);
    found.builder("first").prove_and_build(&contract, EVERY_SHAPE)?;
    let first = built_bytes("first", found, &contract)?;
    // A clean store, by another path: the same source and toolchain come to the same bytes.
    found.builder("somewhere/else/second").prove_and_build(&contract, EVERY_SHAPE)?;
    let second = built_bytes("somewhere/else/second", found, &contract)?;
    if first != second {
        broken.push(format!(
            "one source built twice gave {} and {}, so a rebuild can't show what was shipped",
            sha256(&first).hex(),
            sha256(&second).hex()
        ));
    }
    let changed = format!("{EVERY_SHAPE}// and a line more\nfn more() -> (made: i64) {{ 2 }}\n");
    let other = every_shape(&changed);
    found.builder("third").prove_and_build(&other, &changed)?;
    if built_bytes("third", found, &other)? == first {
        broken.push("another source built to the same bytes, so what was built isn't its source".to_string());
    }

    let host = ModuleHost::new().map_err(|why| format!("{why:?}"))?;
    let ceilings = Ceilings {
        destination_deadline: DESTINATION_DEADLINE_CEILING.value(),
    };
    let source = "pub fn call(input: Input) -> Option<Answer> { None }\n";
    let app = load(&app_files("true", "", "", "", source), &ceilings)
        .map_err(|why| format!("the fixture app did not load: {why:?}"))?
        .ir;
    // What admission's reading of a module says of one built from Rust, whatever it calls: its one import is allowed.
    let read = compiler.read(&ModuleForm::Pure, &first);
    if read != Read::Taken {
        broken.push(format!("a module built from Rust reads as {read:?}"));
    }
    let compiled = compiler.compile(&first);
    let module = host
        .load(&app, &contract, &compiled.named, &compiled.bytes)
        .map_err(|why| format!("a module built from Rust did not load: {why:?}"))?;
    let given: BTreeMap<Name, Given<'_>> = [
        (name("note"), Given::Built(Value::Text("written down".into()))),
        (name("numbers"), Given::Built(Value::List(vec![int(4), int(5), int(6)]))),
        (
            name("phase"),
            Given::Built(Value::Sum {
                variant: name("Closed"),
                payload: Some(Box::new(int(9))),
            }),
        ),
    ]
    .into();
    let inputs = DeclaredInputs::gather(&contract, &given).map_err(|why| format!("{why:?}"))?;
    let report = module.call(&inputs);
    let Ok(Some(Value::Record(answer))) = &report.ended else {
        broken.push(format!("a module built from Rust answered {:?}", report.ended));
        return Ok(());
    };
    let held = |field: &str| answer.iter().find(|(named, _)| named.as_str() == field).map(|(_, value)| value.clone());
    let as_expected = [
        ("label", Value::Text("written down".into())),
        ("items", Value::List(vec![int(4), int(5), int(6)])),
        ("seen", Value::Bool(true)),
        ("total", int(7)),
        (
            "state",
            Value::Sum {
                variant: name("Ended"),
                payload: Some(Box::new(int(9))),
            },
        ),
    ];
    for (field, expected) in as_expected {
        if held(field).as_ref() != Some(&expected) {
            broken.push(format!("a built module's {field} came to {:?}, not {expected:?}", held(field)));
        }
    }
    if report.debug.messages() != [b"hi".to_vec()] {
        broken.push(format!("its one debug message came to {:?}", report.debug.messages()));
    }
    Ok(())
}

/// A module of f64's floor, ceil, abs and sqrt, which are Rust's standard library's (Sesh, decision 191 (o): "On
/// modules, yes, so let's do it").
const FLOATS: &str = r#"
pub fn call(input: Input) -> Option<Answer> {
    if input < -1000000 || input > 1000000 {
        return None;
    }
    let x = input as f64 / 4.0;
    let whole = x.floor() * 1000.0 + x.ceil();
    let root = x.abs().sqrt();
    Some((whole * 1000.0 + root * 1000.0) as i64)
}
"#;

/// What [`FLOATS`] gives here, by the same Rust.
fn floats_here(input: i64) -> Option<i64> {
    if !(-1000000..=1000000).contains(&input) {
        return None;
    }
    let x = input as f64 / 4.0;
    let whole = x.floor() * 1000.0 + x.ceil();
    let root = x.abs().sqrt();
    Some((whole * 1000.0 + root * 1000.0) as i64)
}

/// A module of plain integer work in a loop of a fixed count, the kind a simulation's inner loop does.
const LOOPS: &str = r#"
pub fn call(input: Input) -> Option<Answer> {
    let mut state: u64 = input as u64;
    let mut mixed: u64 = 0;
    let mut i: u64 = 0;
    while i < 4096
        invariant i <= 4096,
        decreases 4096 - i,
    {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        mixed = mixed ^ (state >> 33);
        i = i + 1;
    }
    Some((mixed >> 1) as i64)
}
"#;

/// What [`LOOPS`] gives here, by the same Rust.
fn loops_here(input: i64) -> i64 {
    let mut state = input as u64;
    let mut mixed = 0u64;
    for _ in 0..4096 {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        mixed ^= state >> 33;
    }
    (mixed >> 1) as i64
}

/// The instructions one call of [`LOOPS`] spends on the node's engine as admission builds it, at opt-level 3. Built at
/// opt-level s, as admission did until 25 November 2026, it spent 73796, and built with overflow checks off, as it did
/// until 7 December 2026, 36920. The fuel a module spends is what its call's ceiling counts, so this number is which
/// modules fit. It pins the instructions, not the level: a level that builds this loop to the same code passes too.
const LOOPS_FUEL: u64 = 36954;

/// A module's work spends the instructions admission's build of it spends, answering what the same Rust gives here: the
/// pinned rustc and engine make the count one number, which moves only when how admission builds a module or how the
/// engine counts does.
fn spends_what_its_build_spends(found: &Found, compiler: &Compiler, broken: &mut Vec<String>) -> Result<(), String> {
    let contract = pure_contract("loops", LOOPS, Type::Int, Type::Int);
    if let Err(why) = found.builder("loops").prove_and_build(&contract, LOOPS) {
        broken.push(format!("a module of a fixed loop was refused: {why}"));
        return Ok(());
    }
    let bytes = built_bytes("loops", found, &contract)?;
    let host = ModuleHost::new().map_err(|why| format!("{why:?}"))?;
    let ceilings = Ceilings {
        destination_deadline: DESTINATION_DEADLINE_CEILING.value(),
    };
    let source = "pub fn call(input: Input) -> Option<Answer> { None }\n";
    let app = load(&app_files("true", "", "", "", source), &ceilings)
        .map_err(|why| format!("the fixture app did not load: {why:?}"))?
        .ir;
    let compiled = compiler.compile(&bytes);
    let module = host
        .load(&app, &contract, &compiled.named, &compiled.bytes)
        .map_err(|why| format!("a module of a fixed loop did not load: {why:?}"))?;
    let given: BTreeMap<Name, Given<'_>> = [(name("loops"), Given::Built(int(7)))].into();
    let inputs = DeclaredInputs::gather(&contract, &given).map_err(|why| format!("{why:?}"))?;
    let report = module.call(&inputs);
    let expected = Some(int(i128::from(loops_here(7))));
    if !matches!(&report.ended, Ok(answer) if *answer == expected) {
        broken.push(format!("a module of a fixed loop came to {:?}, and {expected:?} here", report.ended));
    }
    let Count(spent) = report.instructions;
    if spent != LOOPS_FUEL {
        broken.push(format!(
            "a call of a module of a fixed loop spent {spent} instructions, and admission's build of it at opt-level 3 \
             spends {LOOPS_FUEL}: admission built it another way, or the engine counts otherwise"
        ));
    }
    Ok(())
}

/// A module that calls f64's floor, ceil and sqrt proves and builds, reads as taking nothing but its one import, and
/// answers on the node's engine what the same Rust gives here, bit for bit: floor, ceil, abs and sqrt are each one
/// exact WebAssembly instruction.
fn floats_are_their_own(found: &Found, compiler: &Compiler, broken: &mut Vec<String>) -> Result<(), String> {
    let contract = pure_contract("floats", FLOATS, Type::Int, Type::Int);
    if let Err(why) = found.builder("floats").prove_and_build(&contract, FLOATS) {
        broken.push(format!("a module of f64's floor, ceil and sqrt was refused: {why}"));
        return Ok(());
    }
    let bytes = built_bytes("floats", found, &contract)?;
    let read = compiler.read(&ModuleForm::Pure, &bytes);
    if read != Read::Taken {
        broken.push(format!("a module of f64's floor, ceil and sqrt reads as {read:?}"));
    }
    let host = ModuleHost::new().map_err(|why| format!("{why:?}"))?;
    let ceilings = Ceilings {
        destination_deadline: DESTINATION_DEADLINE_CEILING.value(),
    };
    let source = "pub fn call(input: Input) -> Option<Answer> { None }\n";
    let app = load(&app_files("true", "", "", "", source), &ceilings)
        .map_err(|why| format!("the fixture app did not load: {why:?}"))?
        .ir;
    let compiled = compiler.compile(&bytes);
    let module = host
        .load(&app, &contract, &compiled.named, &compiled.bytes)
        .map_err(|why| format!("a module of f64's floor, ceil and sqrt did not load: {why:?}"))?;
    for input in [-1000001, -1000000, -7, -1, 0, 1, 9, 17, 1000000, 1000001] {
        let given: BTreeMap<Name, Given<'_>> = [(name("floats"), Given::Built(int(i128::from(input))))].into();
        let inputs = DeclaredInputs::gather(&contract, &given).map_err(|why| format!("{why:?}"))?;
        let expected = floats_here(input).map(|answer| int(i128::from(answer)));
        let ended = module.call(&inputs).ended;
        if !matches!(&ended, Ok(answer) if *answer == expected) {
            broken.push(format!("f64's floor, ceil and sqrt of {input} came to {ended:?} in a module, and {expected:?} here"));
        }
    }
    // What it trusts is named, and nothing else: each of the four as opaque (decision 175).
    let named = called_in(&trusted_lines(&contract, FLOATS), "floats");
    if named != ["f64::abs", "f64::floor", "f64::ceil", "f64::sqrt"] {
        broken.push(format!("a module of f64's abs, floor, ceil and sqrt is said to trust {named:?}"));
    }
    // Through the install checks themselves, a module that reads its text as an f64 and calls the four is admitted,
    // and its verdict names each of the five after the kernel's trusted base.
    let scorer = "use core::str::FromStr;\npub fn call(input: Input) -> Option<Answer> {\n    match f64::from_str(input.says.as_str()) {\n        Ok(read) => Some((read.floor() + read.ceil() + read.abs().sqrt()) as i64),\n        Err(_) => None,\n    }\n}\n";
    let mut builder = found.builder("floats-gate");
    let mut reviewer = PassesAll;
    let steps = ModuleSteps {
        tools: &mut builder,
        reviewer: Some(&mut reviewer),
        stored: &[],
    };
    let verdict = verdict_with_modules(&bundle_of_files(&app_files("true", "", "", "", scorer)), Vec::new(), steps);
    let kernels: Vec<String> = TRUSTED_BASE.iter().map(ToString::to_string).collect();
    let named = called_in(&verdict.basis.trusted_base, "scorer");
    // In opaque_std's order: core's, then the standard library's.
    let expected = ["f64::abs", "<f64 as FromStr>::from_str", "f64::floor", "f64::ceil", "f64::sqrt"];
    if !verdict.is_admitting()
        || verdict.basis.trusted_base.get(..kernels.len()) != Some(kernels.as_slice())
        || named != expected
        || verdict.basis.trusted_base.len() != kernels.len() + expected.len()
    {
        broken.push(format!(
            "a module of f64's from_str, abs, floor, ceil and sqrt should be admitted, its verdict naming those five after the kernel's trusted base, and it was {:?} naming {named:?} in {:?}",
            verdict.refused_at, verdict.basis.trusted_base
        ));
    }
    Ok(())
}

/// A module that calls f64's and f32's `clamp`, its bounds crossed when its input is past 1000, its low bound NaN when its
/// input is -1000, and f32's bounds alone crossed when it is 7.
const CLAMPS: &str = r#"pub fn call(input: Input) -> Option<Answer> {
    if input < -1000000 || input > 1000000 {
        return None;
    }
    let x = input as f64 / 4.0;
    let (low, high) = if input > 1000 { (1.0, -1.0) } else { (-1.0, 1.0) };
    let nothing = x - x;
    let low = if input == -1000 { nothing / nothing } else { low };
    let wide = x.clamp(low, high);
    let (small_low, small_high) = if input == 7 { (1.0f32, -1.0f32) } else { (low as f32, high as f32) };
    let narrow = (x as f32).clamp(small_low, small_high);
    Some(((wide + narrow as f64) * 1000.0) as i64)
}
"#;

/// A module may call `clamp` as it calls any of f64's and f32's own functions (Sesh, decision 192 (e)): it proves and
/// builds, its trusted lines name `f64::clamp` and `f32::clamp`, and on the node's engine it answers what the same Rust
/// gives here while its bounds are in order, and where they are crossed or one is NaN, where `clamp` stops, its call ends
/// failed as any trap does (S-MODULE-08, S-MODULE-09), with nothing answered. It reads as taking its one import alone, and
/// its verdict line for each says it may stop.
fn clamp_stops_its_call(found: &Found, compiler: &Compiler, broken: &mut Vec<String>) -> Result<(), String> {
    let contract = pure_contract("clamps", CLAMPS, Type::Int, Type::Int);
    if let Err(why) = found.builder("clamps").prove_and_build(&contract, CLAMPS) {
        broken.push(format!("a module of f64's and f32's clamp was refused: {why}"));
        return Ok(());
    }
    let named = called_in(&trusted_lines(&contract, CLAMPS), "clamps");
    if named != ["f64::clamp", "f32::clamp"] {
        broken.push(format!("a module of f64's and f32's clamp is said to trust {named:?}"));
    }
    let stops = trusted_lines(&contract, CLAMPS).iter().all(|line| line.contains("it stops"));
    if !stops {
        broken.push("a module of f64's and f32's clamp has a trusted line that doesn't say clamp may stop".to_string());
    }
    let bytes = built_bytes("clamps", found, &contract)?;
    let read = compiler.read(&ModuleForm::Pure, &bytes);
    if read != Read::Taken {
        broken.push(format!("a module of f64's and f32's clamp reads as {read:?}"));
    }
    let host = ModuleHost::new().map_err(|why| format!("{why:?}"))?;
    let ceilings = Ceilings {
        destination_deadline: DESTINATION_DEADLINE_CEILING.value(),
    };
    let source = "pub fn call(input: Input) -> Option<Answer> { None }\n";
    let app = load(&app_files("true", "", "", "", source), &ceilings)
        .map_err(|why| format!("the fixture app did not load: {why:?}"))?
        .ir;
    let compiled = compiler.compile(&bytes);
    let module = host
        .load(&app, &contract, &compiled.named, &compiled.bytes)
        .map_err(|why| format!("a module of f64's and f32's clamp did not load: {why:?}"))?;
    for input in [-1000001, -1000, -9, -3, 0, 3, 7, 9, 1000, 1001, 4000, 1000001] {
        let given: BTreeMap<Name, Given<'_>> = [(name("clamps"), Given::Built(int(i128::from(input))))].into();
        let inputs = DeclaredInputs::gather(&contract, &given).map_err(|why| format!("{why:?}"))?;
        let ended = module.call(&inputs).ended;
        let expected = if !(-1000000..=1000000).contains(&input) {
            Ok(None)
        } else if input > 1000 || input == -1000 || input == 7 {
            Err(FailedCall::Trapped)
        } else {
            let x = input as f64 / 4.0;
            let wide = x.clamp(-1.0, 1.0);
            let narrow = (x as f32).clamp(-1.0, 1.0);
            Ok(Some(int(i128::from(((wide + f64::from(narrow)) * 1000.0) as i64))))
        };
        if ended != expected {
            broken.push(format!("f64's and f32's clamp of {input} came to {ended:?} in a module, and should be {expected:?}"));
        }
    }
    Ok(())
}

/// A module that reads a JSON `\u` escape's code point as a char, by core's `char::from_u32`: none for a surrogate or past
/// the last code point, and the char's own number otherwise.
const ESCAPES: &str = r#"pub fn call(input: Input) -> Option<Answer> {
    if input < 0 || input > 1114113 {
        return None;
    }
    match char::from_u32(input as u32) {
        Some(read) => Some(read as u32 as i64),
        None => Some(-1),
    }
}
"#;

/// What [`ESCAPES`] gives here, by the same Rust.
fn escapes_here(input: i64) -> Option<i64> {
    if !(0..=1114113).contains(&input) {
        return None;
    }
    match char::from_u32(input as u32) {
        Some(read) => Some(i64::from(u32::from(read))),
        None => Some(-1),
    }
}

/// A module may call any function of Rust's core and alloc its source can call, each as opaque (Sesh, decision 197 (a):
/// "what if some new set of app wanna do something ... it won't be able to do it"), with no list of which: one that calls
/// `char::from_u32` proves and builds, its trusted lines name it, it reads as taking its one import alone, and on
/// the node's engine it answers what the same Rust gives here.
fn core_and_alloc_are_opaque(found: &Found, compiler: &Compiler, broken: &mut Vec<String>) -> Result<(), String> {
    let contract = pure_contract("escapes", ESCAPES, Type::Int, Type::Int);
    let mut builder = found.builder("escapes");
    if let Err(why) = builder.prove_and_build(&contract, ESCAPES) {
        broken.push(format!("a module of char::from_u32 was refused: {why}"));
        return Ok(());
    }
    // What Verus was given for it is named, and nothing else; the source alone names no float, so 175's lines are none.
    let named = called_in(&builder.trusted_calls(&contract, ESCAPES), "escapes");
    if !trusted_lines(&contract, ESCAPES).is_empty() || named != ["char::from_u32"] {
        broken.push(format!("a module of char::from_u32 is said to trust {named:?}"));
    }
    let bytes = built_bytes("escapes", found, &contract)?;
    let read = compiler.read(&ModuleForm::Pure, &bytes);
    if read != Read::Taken {
        broken.push(format!("a module of char::from_u32 reads as {read:?}"));
    }
    let host = ModuleHost::new().map_err(|why| format!("{why:?}"))?;
    let ceilings = Ceilings {
        destination_deadline: DESTINATION_DEADLINE_CEILING.value(),
    };
    let source = "pub fn call(input: Input) -> Option<Answer> { None }\n";
    let app = load(&app_files("true", "", "", "", source), &ceilings)
        .map_err(|why| format!("the fixture app did not load: {why:?}"))?
        .ir;
    let compiled = compiler.compile(&bytes);
    let module = host
        .load(&app, &contract, &compiled.named, &compiled.bytes)
        .map_err(|why| format!("a module of char::from_u32 did not load: {why:?}"))?;
    for input in [-1, 0, 65, 127, 55295, 55296, 57343, 57344, 1114111, 1114112, 1114113, 1114114] {
        let given: BTreeMap<Name, Given<'_>> = [(name("escapes"), Given::Built(int(i128::from(input))))].into();
        let inputs = DeclaredInputs::gather(&contract, &given).map_err(|why| format!("{why:?}"))?;
        let expected = escapes_here(input).map(|answer| int(i128::from(answer)));
        let ended = module.call(&inputs).ended;
        if !matches!(&ended, Ok(answer) if *answer == expected) {
            broken.push(format!("char::from_u32 of {input} came to {ended:?} in a module, and {expected:?} here"));
        }
    }
    Ok(())
}

/// A module that reads one UTF-16 unit as a string by alloc's `String::from_utf16`: none past a unit, 0 for a lone
/// surrogate, which is no string, and 1 otherwise.
const UNITS: &str = r#"pub fn call(input: Input) -> Option<Answer> {
    if input < 0 || input > 65535 {
        return None;
    }
    let mut units: Vec<u16> = Vec::new();
    units.push(input as u16);
    match String::from_utf16(units.as_slice()) {
        Ok(_) => Some(1),
        Err(_) => Some(0),
    }
}
"#;

/// A function of alloc's, which returns a type of alloc's Verus reads nothing inside, is given as core's are: the module
/// proves and builds, its trusted lines name `String::from_utf16` and the type it returns, each of alloc's, and on the
/// node's engine it answers what the same Rust gives here.
fn of_alloc_too(found: &Found, compiler: &Compiler, broken: &mut Vec<String>) -> Result<(), String> {
    let contract = pure_contract("units", UNITS, Type::Int, Type::Int);
    let mut builder = found.builder("units");
    if let Err(why) = builder.prove_and_build(&contract, UNITS) {
        broken.push(format!("a module of String::from_utf16 was refused: {why}"));
        return Ok(());
    }
    let lines = builder.trusted_calls(&contract, UNITS);
    let named = called_in(&lines, "units");
    let alloc_says = lines.iter().all(|line| line.contains("alloc's own") || line.contains("core's own"));
    let typed = lines.iter().any(|line| line.starts_with("module units uses the type std::string::FromUtf16Error,"));
    if !named.iter().any(|one| one == "std::string::String::from_utf16") || !alloc_says || !typed {
        broken.push(format!("a module of String::from_utf16 is said to trust {lines:?}"));
    }
    let host = ModuleHost::new().map_err(|why| format!("{why:?}"))?;
    let ceilings = Ceilings {
        destination_deadline: DESTINATION_DEADLINE_CEILING.value(),
    };
    let source = "pub fn call(input: Input) -> Option<Answer> { None }\n";
    let app = load(&app_files("true", "", "", "", source), &ceilings)
        .map_err(|why| format!("the fixture app did not load: {why:?}"))?
        .ir;
    let compiled = compiler.compile(&built_bytes("units", found, &contract)?);
    let module = host
        .load(&app, &contract, &compiled.named, &compiled.bytes)
        .map_err(|why| format!("a module of String::from_utf16 did not load: {why:?}"))?;
    for input in [-1, 0, 65, 55295, 55296, 56320, 57343, 57344, 65535, 65536] {
        let given: BTreeMap<Name, Given<'_>> = [(name("units"), Given::Built(int(i128::from(input))))].into();
        let inputs = DeclaredInputs::gather(&contract, &given).map_err(|why| format!("{why:?}"))?;
        let expected = u16::try_from(input).ok().map(|unit| int(i128::from(i64::from(String::from_utf16(&[unit]).is_ok()))));
        let ended = module.call(&inputs).ended;
        if !matches!(&ended, Ok(answer) if *answer == expected) {
            broken.push(format!("String::from_utf16 of {input} came to {ended:?} in a module, and {expected:?} here"));
        }
    }
    Ok(())
}

/// A module that asks of a name what its end is, by core's `str::strip_suffix` and `str::ends_with`: 1 for one ending
/// in `.json`, 2 for one ending in `er` but not `.json`, 3 for neither, and none past the three names.
const ENDINGS: &str = r#"pub fn call(input: Input) -> Option<Answer> {
    let text: &str = if input == 0 { "temper.json" } else if input == 1 { "temper" } else if input == 2 { "x" } else { return None; };
    match text.strip_suffix(".json") {
        Some(_) => Some(1),
        None => if text.ends_with("er") { Some(2) } else { Some(3) },
    }
}
"#;

/// A function of core's whose pattern is bounded for every lifetime, `for<'a> P::Searcher<'a>: ReverseSearcher<'a>`, as
/// `str::strip_suffix`'s and `str::ends_with`'s are, is given as any other is: the module proves and builds, its trusted
/// lines name both, and on the node's engine it answers what the same Rust gives here (an Arni Ops module's
/// `ends_with` was refused E0261 when its stand-in lost the `for<'a>`).
fn bounded_for_every_lifetime(found: &Found, compiler: &Compiler, broken: &mut Vec<String>) -> Result<(), String> {
    let contract = pure_contract("endings", ENDINGS, Type::Int, Type::Int);
    let mut builder = found.builder("endings");
    if let Err(why) = builder.prove_and_build(&contract, ENDINGS) {
        broken.push(format!("a module of str::strip_suffix and str::ends_with was refused: {why}"));
        return Ok(());
    }
    let named = called_in(&builder.trusted_calls(&contract, ENDINGS), "endings");
    if !named.iter().any(|one| one.ends_with("strip_suffix")) || !named.iter().any(|one| one.ends_with("ends_with")) {
        broken.push(format!("a module of str::strip_suffix and str::ends_with is said to trust {named:?}"));
    }
    let host = ModuleHost::new().map_err(|why| format!("{why:?}"))?;
    let ceilings = Ceilings {
        destination_deadline: DESTINATION_DEADLINE_CEILING.value(),
    };
    let source = "pub fn call(input: Input) -> Option<Answer> { None }\n";
    let app = load(&app_files("true", "", "", "", source), &ceilings)
        .map_err(|why| format!("the fixture app did not load: {why:?}"))?
        .ir;
    let compiled = compiler.compile(&built_bytes("endings", found, &contract)?);
    let module = host
        .load(&app, &contract, &compiled.named, &compiled.bytes)
        .map_err(|why| format!("a module of str::strip_suffix did not load: {why:?}"))?;
    for input in [-1, 0, 1, 2, 3] {
        let given: BTreeMap<Name, Given<'_>> = [(name("endings"), Given::Built(int(i128::from(input))))].into();
        let inputs = DeclaredInputs::gather(&contract, &given).map_err(|why| format!("{why:?}"))?;
        let text = ["temper.json", "temper", "x"].get(usize::try_from(input).unwrap_or(usize::MAX));
        let expected = text.map(|text| {
            let answer = if text.strip_suffix(".json").is_some() { 1 } else if text.ends_with("er") { 2 } else { 3 };
            int(answer)
        });
        let ended = module.call(&inputs).ended;
        if !matches!(&ended, Ok(answer) if *answer == expected) {
            broken.push(format!("the endings module of {input} came to {ended:?}, and {expected:?} here"));
        }
    }
    Ok(())
}

/// What is given no stand-in, through the pinned Verus: a trait's inherited method, here the count an iterator of
/// `char::decode_utf16` takes from Iterator, which the pinned Verus takes no stand-in for, is refused, naming it and
/// saying to call the type's own method.
fn what_is_not_given(found: &Found, broken: &mut Vec<String>) {
    let inherits = "pub fn call(input: Input) -> Option<Answer> {\n    let units: Vec<u16> = Vec::new();\n    let read = char::decode_utf16(units).count();\n    Some(read as i64)\n}\n";
    let contract = pure_contract("inherits", inherits, Type::Int, Type::Int);
    match found.builder("inherits").prove_and_build(&contract, inherits) {
        Err(why) if why.to_string().contains("is a trait's inherited method the pinned Verus can't take a stand-in for (decision 197 (a)): call the type's own method") => {}
        other => broken.push(format!(
            "a module that calls a trait's inherited method should be refused, naming it, and it came to {other:?}"
        )),
    }
}

/// What admission takes of what Verus says, on texts of its form: the stand-in Verus declares for a function of core's,
/// as source names it, and for a type of alloc's, made opaque under a name of its own; and none for one that promises
/// something, one of core::arch, a trait's inherited method, one of the standard library's own, or one Verus declares no
/// stand-in for.
fn stand_ins_as_verus_declares(broken: &mut Vec<String>) {
    let said = "error: `core::char::methods::impl&%0::from_u32` is not supported (note: ...)\n  --> module/proof.rs:14:11\n   |\n   = help: the following declaration may resolve this error:\n           pub assume_specification [std::char::methods::<impl char>::from_u32] (_0: u32) -> std::option::Option<char>;\n\nerror: `alloc::string::FromUtf16Error` is not supported (note: ...)\n  = help: the following declaration may resolve this error:\n          #[verifier::external_type_specification]\n          pub struct ExFromUtf16Error(alloc::string::FromUtf16Error);\nerror: aborting due to 2 previous errors\n";
    let taken = asked_in(said).map(|asked| {
        asked.iter().map(|one| (one.declaration().to_string(), one.path.clone(), one.home, one.is_type)).collect::<Vec<_>>()
    });
    let wanted = vec![
        (
            "pub assume_specification [<char>::from_u32] (_0: u32) -> std::option::Option<char>;".to_string(),
            "char::from_u32".to_string(),
            CoreHome::Core,
            false,
        ),
        (
            "#[verifier::external_type_specification]\n#[verifier::external_body]\npub struct TemperOpaque_std_string_FromUtf16Error(std::string::FromUtf16Error);".to_string(),
            "std::string::FromUtf16Error".to_string(),
            CoreHome::Alloc,
            true,
        ),
    ];
    if taken.as_ref() != Ok(&wanted) {
        broken.push(format!("what Verus declares for from_u32 and FromUtf16Error came to {taken:?}"));
    }
    // A type Verus names at each place it is used, with no stand-in declared, is one stand-in, made opaque by its path.
    let a_type = "error: `alloc::string::FromUtf16Error` is not supported (note: you may be able to add a Verus specification to this type with the `external_type_specification` attribute) (note: ...)\n --> module/proof.rs:3:7\n\n";
    let twice = asked_in(&a_type.repeat(2)).map(|asked| asked.iter().map(|one| one.declaration().to_string()).collect::<Vec<_>>());
    if twice.as_ref().map(Vec::as_slice) != Ok(&[wanted[1].0.clone()][..]) {
        broken.push(format!("a type Verus names twice and declares nothing for came to {twice:?}"));
    }
    let refused = [
        ("one that promises", "error: `core::char::methods::impl&%0::from_u32` is not supported\n   = help: the following declaration may resolve this error:\n           pub assume_specification [std::char::methods::<impl char>::from_u32] (_0: u32) -> (r: std::option::Option<char>)\n           ensures r.is_none();\n", "is not one that promises nothing"),
        ("a body", "error: `core::char::methods::impl&%0::from_u32` is not supported\n   = help: the following declaration may resolve this error:\n           pub assume_specification [std::char::methods::<impl char>::from_u32] (_0: u32) -> std::option::Option<char> { None };\n", "is not one that promises nothing"),
        ("core::arch's, as Verus names it", "error: `core::core_arch::wasm32::memory::memory_grow` is not supported\n", "is core::arch's"),
        ("core::arch's, as source names it", "error: `core::arch::wasm32::memory_grow` is not supported\n", "is core::arch's"),
        ("an inherited method", "error: `core::char::decode::impl&%0%default%count` is not supported (note: ...)\n", "count, which a type of core::char::decode inherits from its trait"),
        ("the standard library's own", "error: `std::time::Instant::now` is not supported\n", "is neither core's nor alloc's"),
        ("one with none declared", "error: `core::str::impl&%0::trim` is not supported\nerror: aborting due to 1 previous error\n", "declares no stand-in"),
    ];
    for (what, said, why) in refused {
        match asked_in(said) {
            Err(ModuleStepFailed::Refused { said, .. }) if said.contains(why) => {}
            other => broken.push(format!("{what} should be given no stand-in, saying {why:?}, and came to {other:?}")),
        }
    }
}

/// What these trusted-base lines say a module calls, by its name.
fn called_in(lines: &[String], module: &str) -> Vec<String> {
    let prefix = format!("module {module} calls ");
    let called = lines.iter().filter_map(|line| line.strip_prefix(&prefix));
    called.filter_map(|rest| rest.split_once(',').map(|(called, _)| called.to_string())).collect()
}

/// For each float, a module that calls every function of the standard library's a source may of it, and adds what each
/// gives into its answer, so none is built away: Verus reads every stand-in admission gives, rustc builds each from the
/// toolchain's own code with nothing imported for it, and the module runs on the node's engine.
fn every_float_function_builds(found: &Found, compiler: &Compiler, broken: &mut Vec<String>) -> Result<(), String> {
    let host = ModuleHost::new().map_err(|why| format!("{why:?}"))?;
    let ceilings = Ceilings {
        destination_deadline: DESTINATION_DEADLINE_CEILING.value(),
    };
    let app = load(&app_files("true", "", "", "", "pub fn call(input: Input) -> Option<Answer> { None }\n"), &ceilings)
        .map_err(|why| format!("the fixture app did not load: {why:?}"))?
        .ir;
    for float in ["f64", "f32"] {
        let module_name = format!("every_{float}");
        let mut source = format!(
            "pub fn call(input: Input) -> Option<Answer> {{\n    let x = input as {float} / 1000.0{float};\n    let y = 0.5{float};\n    let mut total = 0.0{float};\n"
        );
        let mut called = Vec::new();
        for one in every_one().iter().filter(|one| one.home == Home::Std) {
            let Some(function) = one.path.strip_prefix(&format!("{float}::")) else {
                continue;
            };
            let call = match function {
                "powi" => "x.powi(2)".to_string(),
                "mul_add" => "x.mul_add(y, y)".to_string(),
                "sin_cos" => "x.sin_cos().0".to_string(),
                "powf" | "log" | "hypot" | "atan2" | "div_euclid" | "rem_euclid" => format!("x.{function}(y)"),
                _ => format!("x.{function}()"),
            };
            source.push_str(&format!("    total = total + {call};\n"));
            called.push(one.path.clone());
        }
        source.push_str(&format!("    Some((total * 1000.0{float}) as i64)\n}}\n"));
        let contract = pure_contract(&module_name, &source, Type::Int, Type::Int);
        if let Err(why) = found.builder(&module_name).prove_and_build(&contract, &source) {
            broken.push(format!("a module that calls each of the standard library's {float} functions was refused: {why}"));
            continue;
        }
        let mut named = called_in(&trusted_lines(&contract, &source), &module_name);
        named.sort();
        called.sort();
        if named != called {
            broken.push(format!("a module that calls {called:?} is said to trust {named:?}"));
        }
        let bytes = built_bytes(&module_name, found, &contract)?;
        let read = compiler.read(&ModuleForm::Pure, &bytes);
        if read != Read::Taken {
            broken.push(format!("a module of every {float} function of the standard library's reads as {read:?}"));
        }
        let compiled = compiler.compile(&bytes);
        let module = host
            .load(&app, &contract, &compiled.named, &compiled.bytes)
            .map_err(|why| format!("a module of every {float} function did not load: {why:?}"))?;
        let given: BTreeMap<Name, Given<'_>> = [(name(&module_name), Given::Built(int(375)))].into();
        let inputs = DeclaredInputs::gather(&contract, &given).map_err(|why| format!("{why:?}"))?;
        let first = module.call(&inputs).ended;
        if !matches!(first, Ok(Some(Value::Int(_)))) {
            broken.push(format!("a module of every {float} function answered {first:?}"));
        }
        if module.call(&inputs).ended != first {
            broken.push(format!("a module of every {float} function answered one input two ways"));
        }
    }
    Ok(())
}

/// What reads the host, one source each: the wall clock, the monotonic clock, a file and a map, which the standard library
/// keys from where it allocates.
const WALL_CLOCK: &str = "pub fn call(input: Input) -> Option<Answer> {\n    let at = std::time::SystemTime::now();\n    let _ = at.duration_since(std::time::UNIX_EPOCH);\n    Some(input)\n}\n";
const MONOTONIC_CLOCK: &str = "pub fn call(input: Input) -> Option<Answer> {\n    let at = std::time::Instant::now();\n    let _ = at.elapsed();\n    Some(input)\n}\n";
const A_FILE: &str = "pub fn call(input: Input) -> Option<Answer> {\n    match std::fs::read(\"x\") {\n        Ok(_) => Some(1),\n        Err(_) => Some(0),\n    }\n}\n";
const A_MAP: &str = "pub fn call(input: Input) -> Option<Answer> {\n    let mut seen = std::collections::HashMap::new();\n    for key in 0..16i64 {\n        seen.insert(key, input);\n    }\n    let mut order = 0i64;\n    for (key, _) in seen.iter() {\n        order = order.wrapping_mul(16).wrapping_add(*key);\n    }\n    Some(order)\n}\n";

/// A module built past Verus, by a driver that says it proved all, as a module whose source Verus refuses never is.
fn built_past_verus(found: &Found, compiler: &Compiler, called: &str, source: &str) -> Result<(ModuleContract, Vec<u8>, Read), String> {
    let contract = pure_contract(called, source, Type::Int, Type::Int);
    let mut builder = found.builder("past-verus");
    builder.tools.rust_verify = format!("{}/says-proved/rust_verify", found.built);
    builder.prove_and_build(&contract, source).map_err(|why| format!("{called} built past Verus: {why}"))?;
    let bytes = fs::read(built_module_path(&builder.store, &contract)).map_err(|why| format!("{called}: {why}"))?;
    let read = compiler.read(&ModuleForm::Pure, &bytes);
    Ok((contract, bytes, read))
}

/// What keeps a module from the host is that nothing outside it is given (Sesh, decision 191 (o)). A source that reads the
/// clock is refused by Verus, as no stand-in gives one. Built past Verus, a module still reaches nothing: each reads as
/// taking its one import alone, and on the node's engine reading either clock stops the call where it is read, a file
/// answers that it is unsupported, and a map's order is one on every call and every load.
fn the_host_gives_nothing(found: &Found, compiler: &Compiler, broken: &mut Vec<String>) -> Result<(), String> {
    for (what, source) in [("the wall clock", WALL_CLOCK), ("the monotonic clock", MONOTONIC_CLOCK)] {
        let contract = pure_contract("clock", source, Type::Int, Type::Int);
        if found.builder("refused-clock").prove_and_build(&contract, source).is_ok() {
            broken.push(format!("a module that reads {what} was proved and built"));
        }
    }
    let host = ModuleHost::new().map_err(|why| format!("{why:?}"))?;
    let ceilings = Ceilings {
        destination_deadline: DESTINATION_DEADLINE_CEILING.value(),
    };
    let app = load(&app_files("true", "", "", "", "pub fn call(input: Input) -> Option<Answer> { None }\n"), &ceilings)
        .map_err(|why| format!("the fixture app did not load: {why:?}"))?
        .ir;
    let ask = |called: &str, contract: &ModuleContract, bytes: &[u8]| -> Result<[Result<Option<Value>, FailedCall>; 3], String> {
        let compiled = compiler.compile(bytes);
        let first = host
            .load(&app, contract, &compiled.named, &compiled.bytes)
            .map_err(|why| format!("{called} did not load: {why:?}"))?;
        let again = host
            .load(&app, contract, &compiled.named, &compiled.bytes)
            .map_err(|why| format!("{called} did not load again: {why:?}"))?;
        let given: BTreeMap<Name, Given<'_>> = [(name(called), Given::Built(int(7)))].into();
        let inputs = DeclaredInputs::gather(contract, &given).map_err(|why| format!("{why:?}"))?;
        Ok([first.call(&inputs).ended, first.call(&inputs).ended, again.call(&inputs).ended])
    };
    let cases = [
        ("wall_clock", "the wall clock", WALL_CLOCK, None),
        ("monotonic_clock", "the monotonic clock", MONOTONIC_CLOCK, None),
        ("a_file", "a file", A_FILE, Some(int(0))),
        ("a_map", "a map's order", A_MAP, Some(int(0))),
    ];
    for (called, what, source, answer) in cases {
        let (contract, bytes, read) = built_past_verus(found, compiler, called, source)?;
        if read != Read::Taken {
            broken.push(format!("a module that reads {what}, built past Verus, reads as {read:?}: it takes from the host"));
            continue;
        }
        let ended = ask(called, &contract, &bytes)?;
        match answer {
            None if ended.iter().any(|one| *one != Err(FailedCall::Trapped)) => {
                broken.push(format!("a module that reads {what} should stop where it reads it, and it ended {ended:?}"));
            }
            Some(_) if called == "a_map" => {
                let one = &ended[0];
                if !matches!(one, Ok(Some(Value::Int(_)))) || ended.iter().any(|other| other != one) {
                    broken.push(format!("a map's order should be one answer on every call and every load, and it was {ended:?}"));
                }
            }
            Some(expected) if ended.iter().any(|one| *one != Ok(Some(expected.clone()))) => {
                broken.push(format!("a module that reads {what} should hear it is unsupported, and it ended {ended:?}"));
            }
            _ => {}
        }
    }
    Ok(())
}

/// What can't be taken from elsewhere: a binary in a bundle, a crate past the allowlist, or a build of what did not prove.
fn nothing_else_builds(found: &Found, broken: &mut Vec<String>) {
    let mut builder = found.builder("refused");
    for (what, source) in [
        ("a crate outside the vendored allowlist", "use serde_json::Value;\npub fn call(input: Input) -> (answer: Option<Answer>) { None }\n"),
        ("the standard library's I/O, which no stand-in gives", "pub fn call(input: Input) -> (answer: Option<Answer>) { let _ = std::fs::read(\"x\"); None }\n"),
        ("a crate brought in by name", "extern crate serde_json;\npub fn call(input: Input) -> (answer: Option<Answer>) { None }\n"),
    ] {
        let contract = pure_contract("reaches", source, Type::Int, Type::Int);
        if builder.prove_and_build(&contract, source).is_ok() {
            broken.push(format!("a module built with {what}"));
        }
        if built_bytes("refused", found, &contract).is_ok() {
            broken.push(format!("a module with {what} left a binary behind"));
        }
    }

    // What Verus refused is never built, so no binary is ever of a source no proof covers.
    let forbidden = "pub fn call(input: Input) -> (answer: Option<Answer>)\n    ensures answer matches Some(a) ==> a < 0,\n{\n    Some(1)\n}\n";
    let mut contract = pure_contract("unproved", forbidden, Type::Int, Type::Int);
    contract.constraints.push(temper_ir::kinds::module::Constraint {
        answer: name("score"),
        holds: temper_ir::kinds::expr::Expr::Binary(
            temper_ir::kinds::expr::BinaryOp::Less,
            Box::new(temper_ir::kinds::expr::Expr::Bound(name("score"))),
            Box::new(temper_ir::kinds::expr::Expr::Literal(int(0))),
        ),
        must_never_fail: true,
    });
    if builder.prove_and_build(&contract, forbidden).is_ok() || built_bytes("refused", found, &contract).is_ok() {
        broken.push("a source Verus did not prove left a binary".to_string());
    }

    // The source that was given is the one built.
    let contract = every_shape(EVERY_SHAPE);
    match build_file(&contract, EVERY_SHAPE) {
        Ok(text) if text.contains(EVERY_SHAPE) => {}
        other => broken.push(format!("what rustc reads does not hold the bundle's source: {other:?}")),
    }

    // A bundle holds source: a compiled module in one is refused, and so is one under a source's name.
    let spec = app_files("true", "", "", "", "pub fn call(input: Input) -> Option<Answer> { None }\n");
    let mut with_binary = spec.clone();
    with_binary.push(BundleFile {
        path: "scorer.wasm".to_string(),
        text: "\0asm".to_string(),
    });
    let ceilings = Ceilings {
        destination_deadline: DESTINATION_DEADLINE_CEILING.value(),
    };
    if !matches!(load(&with_binary, &ceilings), Err(LoadRefusal::NotOfABundle { .. })) {
        broken.push("the loader took a compiled module out of a bundle".to_string());
    }
    let refused = verdict_on(&bundle_of_files(&with_binary), Vec::new());
    if !refused.refused_at.as_deref().is_some_and(|why| why.starts_with(PARSE)) {
        broken.push(format!("the install checks took a compiled module out of a bundle: {:?}", refused.refused_at));
    }
    let raw = b"temper-bundle\nscorer.rs 8\n\0asm\xff\xff\xff\xff\n".to_vec();
    if verdict_on(&raw, Vec::new()).is_admitting() {
        broken.push("the install checks took bytes that aren't text as a module's source".to_string());
    }
}

/// Every built-in rebuilt from source in a clean store must come to what ships.
fn built_ins_are_their_source(found: &Found, broken: &mut Vec<String>) -> Result<(), String> {
    for one in BUILT_IN_MODULES {
        let contract = (one.contract)();
        let store = format!("built-in-{}", contract.name.as_str());
        found.builder(&store).prove_and_build(&contract, one.source)?;
        let rebuilt = sha256(&built_bytes(&store, found, &contract)?).hex();
        if rebuilt != one.shipped {
            broken.push(format!(
                "the built-in {} rebuilt from source is {rebuilt}, and what ships is {}",
                contract.name.as_str(),
                one.shipped
            ));
        }
    }
    Ok(())
}

/// The repository holds no compiled module, and what serves links no compiler or builder of one.
fn none_in_the_tree(broken: &mut Vec<String>) -> Result<(), String> {
    let listed = Command::new("git").args(["ls-files", "-z"]).output().map_err(|why| format!("git: {why}"))?;
    if !listed.status.success() {
        return Err("git ls-files did not run".to_string());
    }
    let files = String::from_utf8_lossy(&listed.stdout).into_owned();
    let mut read = 0;
    for file in files.split('\0').filter(|file| !file.is_empty()) {
        let Ok(bytes) = fs::read(file) else {
            continue;
        };
        read += 1;
        if file.ends_with(".wasm") || bytes.starts_with(b"\0asm") {
            broken.push(format!("{file} is a compiled module in the repository"));
        }
    }
    if read == 0 {
        return Err("git listed no file, so this read nothing".to_string());
    }
    let graph = Command::new("cargo")
        .args(["tree", "--locked", "-p", "temper-serve", "-e", "normal", "--prefix", "none"])
        .output()
        .map_err(|why| format!("cargo tree: {why}"))?;
    if !graph.status.success() {
        return Err(format!("cargo tree: {}", String::from_utf8_lossy(&graph.stderr)));
    }
    let said = String::from_utf8_lossy(&graph.stdout);
    if !said.contains("temper-serve") {
        return Err("cargo tree of the serving crate held nothing, so this read nothing".to_string());
    }
    for builder in ["temper-admission", "temper-check", "verus_builtin"] {
        if said.lines().any(|line| line.starts_with(builder)) {
            broken.push(format!("what serves links {builder}, so a module could be built on the request path"));
        }
    }
    Ok(())
}

/// The kits a module may name, each from the repository's `kits/`, which admission holds no copy of: a bundle brings
/// the kits its modules name, each at `kits/<the sha256 of its bytes>`.
const JSON_KIT: &str = include_str!("../../kits/json-calendar-v1.rs");
const MIDDLEWARE_KIT: &str = include_str!("../../kits/middleware-v1.rs");

/// What admission says of a module whose kit the bundle holds no file of, at that kit's hash, by those bytes.
const NO_KIT: &str = "is not in the bundle at kits/";

/// A kit as a bundle carries it, at `kits/<the sha256 of its bytes>`.
fn kit_file(kit: &str) -> BundleFile {
    BundleFile {
        path: format!("kits/{}", sha256(kit.as_bytes()).hex()),
        text: kit.to_string(),
    }
}

/// The line a module's source starts with to name a kit.
fn pin_line(kit: &str) -> String {
    format!("// temper-guest-kit-sha256: {}\n", sha256(kit.as_bytes()).hex())
}

/// A module that starts from admission's JSON and calendar guest kit, named on its first line by the sha256 of the kit's
/// text: what is in the bundle is this, and what Verus proves and rustc builds is the kit and then the body. It answers
/// the integer at `"n"` of the JSON object its text holds.
const ON_THE_KIT: &str = r#"// temper-guest-kit-sha256: d5d61a830a13fa633bd98b9929adfde68f3dd4143d2587a96d4c327637c62202
pub fn call(input: Input) -> Option<Answer> {
    let mut key: Vec<u8> = Vec::new();
    key.push(110);
    match parse(&input.says) {
        Some(read) => as_i64(field(&read, key.as_slice())),
        None => None,
    }
}
"#;

/// A bundle whose module starts from the guest kit is admitted through the install checks, and its build runs on the
/// node's engine answering what the kit and its body say; a kit no hash of admission's names is refused at the modules'
/// step.
fn a_guest_kit_builds_with_its_module(found: &Found, compiler: &Compiler, broken: &mut Vec<String>) -> Result<(), String> {
    let mut files = app_files("true", "", "", "", ON_THE_KIT);
    files.push(kit_file(JSON_KIT));
    let mut builder = found.builder("guest-kit");
    let mut reviewer = PassesAll;
    let steps = ModuleSteps {
        tools: &mut builder,
        reviewer: Some(&mut reviewer),
        stored: &[],
    };
    let verdict = verdict_with_modules(&bundle_of_files(&files), Vec::new(), steps);
    if !verdict.is_admitting() {
        broken.push(format!("a module on the guest kit should be admitted, and it says {:?}", verdict.refused_at));
        return Ok(());
    }
    let ceilings = Ceilings {
        destination_deadline: DESTINATION_DEADLINE_CEILING.value(),
    };
    let app = load(&files, &ceilings)
        .map_err(|why| format!("the guest kit's app did not load: {why:?}"))?
        .ir;
    let contract = app
        .module_contracts
        .first()
        .ok_or("the guest kit's app has no module")?
        .clone();
    let compiled = compiler.compile(&built_bytes("guest-kit", found, &contract)?);
    let host = ModuleHost::new().map_err(|why| format!("{why:?}"))?;
    let module = host
        .load(&app, &contract, &compiled.named, &compiled.bytes)
        .map_err(|why| format!("a module on the guest kit did not load: {why:?}"))?;
    let cases = [
        (r#"{"n": 7}"#, Some(7)),
        (r#" {"m": [1, {"n": 2}], "n": -42 } "#, Some(-42)),
        (r#"{"n": "7"}"#, None),
        ("[7]", None),
        (r#"{"n": 7} and more"#, None),
        (r#"{"n": 99999999999999999999}"#, None),
    ];
    for (says, expected) in cases {
        let given: BTreeMap<Name, Given<'_>> = [(name("says"), Given::Built(Value::Text(says.into())))].into();
        let inputs = DeclaredInputs::gather(&contract, &given).map_err(|why| format!("{why:?}"))?;
        let expected = expected.map(int);
        let ended = module.call(&inputs).ended;
        if !matches!(&ended, Ok(answer) if *answer == expected) {
            broken.push(format!("a module on the guest kit given {says:?} came to {ended:?}, not {expected:?}"));
        }
    }
    let mut changed = kit_file(JSON_KIT);
    changed.text = format!("?{}", &JSON_KIT[1..]);
    let mut changed_files = app_files("true", "", "", "", ON_THE_KIT);
    changed_files.push(changed);
    let cases = [
        ("a bundle that holds no file of the kit its module names", app_files("true", "", "", "", ON_THE_KIT)),
        ("a bundle whose kit file has one byte changed", changed_files),
    ];
    for (case, files) in cases {
        let mut builder = found.builder("guest-kit-missing");
        let mut reviewer = PassesAll;
        let steps = ModuleSteps {
            tools: &mut builder,
            reviewer: Some(&mut reviewer),
            stored: &[],
        };
        let verdict = verdict_with_modules(&bundle_of_files(&files), Vec::new(), steps);
        let refused_so = |why: &String| why.starts_with(MODULES) && why.contains(NO_KIT);
        if verdict.is_admitting() || !verdict.refused_at.as_ref().is_some_and(refused_so) {
            broken.push(format!(
                "{case} should be refused at the modules' step, its kit {NO_KIT}, and it says {:?}",
                verdict.refused_at
            ));
        }
    }
    Ok(())
}

/// A module on the JSON and middleware kits that answers 1 where what a kit function makes of its input is the
/// expected bytes, and 0 where it is not. Its text is fields joined by `|`: an operation's letter, then each argument
/// and last the expected bytes, each in hex. For a webhook check the expected bytes are one byte, 1 or 0.
const ON_THE_MIDDLEWARE_KIT_BODY: &str = r#"
fn fields(b: &[u8]) -> Vec<Vec<u8>> {
    let mut all: Vec<Vec<u8>> = Vec::new();
    let mut one: Vec<u8> = Vec::new();
    let n = b.len();
    let mut i: usize = 0;
    while i < n
        invariant n == b.len(), i <= n,
        decreases n - i,
    {
        if b[i] == 124 {
            all.push(one);
            one = Vec::new();
        } else {
            one.push(b[i]);
        }
        i = i + 1;
    }
    all.push(one);
    all
}

fn number(b: &Vec<u8>) -> i64 {
    match int_of(b.as_slice()) {
        Some(x) => x,
        None => 0,
    }
}

fn verdict(holds: bool) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    out.push(if holds { 1 } else { 0 });
    out
}

fn made(op: u8, a: &Vec<Vec<u8>>) -> Option<Vec<u8>> {
    let n = a.len();
    if op == 115 && n == 1 {
        Some(to_hex(sha256(a[0].as_slice()).as_slice()))
    } else if op == 104 && n == 2 {
        Some(to_hex(hmac_sha256(a[0].as_slice(), a[1].as_slice()).as_slice()))
    } else if op == 98 && n == 1 {
        Some(to_base64(a[0].as_slice()))
    } else if op == 117 && n == 1 {
        Some(to_base64url(a[0].as_slice()))
    } else if op == 120 && n == 1 {
        from_hex(a[0].as_slice())
    } else if op == 66 && n == 1 {
        Some(bearer(a[0].as_slice()))
    } else if op == 112 && n == 2 {
        Some(prefixed(a[0].as_slice(), a[1].as_slice()))
    } else if op == 65 && n == 2 {
        Some(basic(a[0].as_slice(), a[1].as_slice()))
    } else if op == 102 && n == 3 {
        match fill_json(&text_bytes(a[0].as_slice()), a[1].as_slice(), a[2].as_slice()) {
            Some(filled) => Some(copy_bytes(filled.as_bytes())),
            None => Some(copy_bytes(b"none")),
        }
    } else if op == 83 && n == 5 {
        Some(verdict(stripe_verify(a[0].as_slice(), a[1].as_slice(), a[2].as_slice(), number(&a[3]), number(&a[4]))))
    } else if op == 75 && n == 6 {
        Some(verdict(slack_verify(
            a[0].as_slice(), a[1].as_slice(), a[2].as_slice(), a[3].as_slice(), number(&a[4]), number(&a[5]),
        )))
    } else if op == 72 && n == 3 {
        let mut one: Vec<(Vec<u8>, Vec<u8>)> = Vec::new();
        match header(a[0].as_slice(), a[1].as_slice(), a[2].as_slice()) {
            Some(h) => one.push(h),
            None => return Some(copy_bytes(b"none")),
        }
        Some(lines(&one))
    } else if op == 77 && n % 3 == 0 {
        let mut names: Vec<Vec<u8>> = Vec::new();
        let mut prefixes: Vec<Vec<u8>> = Vec::new();
        let mut secrets: Vec<Vec<u8>> = Vec::new();
        let mut i: usize = 0;
        while n - i >= 3
            invariant n == a.len(), i <= n,
            decreases n - i,
        {
            names.push(copy_bytes(a[i].as_slice()));
            prefixes.push(copy_bytes(a[i + 1].as_slice()));
            secrets.push(copy_bytes(a[i + 2].as_slice()));
            i = i + 3;
        }
        match headers(&names, &prefixes, &secrets) {
            Some(all) => Some(lines(&all)),
            None => Some(copy_bytes(b"none")),
        }
    } else {
        None
    }
}

// Each header as `name: value` and a line feed.
fn lines(hs: &Vec<(Vec<u8>, Vec<u8>)>) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    let n = hs.len();
    let mut i: usize = 0;
    while i < n
        invariant n == hs.len(), i <= n,
        decreases n - i,
    {
        push_all(&mut out, hs[i].0.as_slice());
        push_all(&mut out, b": ");
        push_all(&mut out, hs[i].1.as_slice());
        out.push(10);
        i = i + 1;
    }
    out
}

pub fn call(input: Input) -> Option<Answer> {
    let parts = fields(input.says.as_bytes());
    let count = parts.len();
    if count < 2 || parts[0].len() != 1 {
        return None;
    }
    let op = parts[0][0];
    let mut args: Vec<Vec<u8>> = Vec::new();
    let mut k: usize = 1;
    while count - k > 1
        invariant count == parts.len(), 1 <= k <= count,
        decreases count - k,
    {
        match from_hex(parts[k].as_slice()) {
            Some(arg) => args.push(arg),
            None => return None,
        }
        k = k + 1;
    }
    let expected = match from_hex(parts[count - 1].as_slice()) {
        Some(e) => e,
        None => return None,
    };
    match made(op, &args) {
        Some(got) => Some(if ct_eq(got.as_slice(), expected.as_slice()) { 1 } else { 0 }),
        None => None,
    }
}
"#;

fn hex_of(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// What the module is given for one vector: the operation's letter, each argument and the expected bytes, in hex.
fn vector(op: char, args: &[&[u8]], expected: &[u8]) -> String {
    let mut fields = vec![op.to_string()];
    fields.extend(args.iter().map(|arg| hex_of(arg)));
    fields.push(hex_of(expected));
    fields.join("|")
}

const SLACK_BODY: &[u8] = b"token=xyzz0WbapA4vBCDEFasx0q6G&team_id=T1DC2JH3J&team_domain=testteamnow&channel_id=G8PSS9T3V&channel_name=foobar&user_id=U2CERLKJA&user_name=roadrunner&command=%2Fwebhook-collect&text=&response_url=https%3A%2F%2Fhooks.slack.com%2Fcommands%2FT1DC2JH3J%2F397700885554%2F96rGlfmibIGlgcZRskXaIFfN&trigger_id=398738663015.47445629121.803a0bc887a14d10d2c447fce8b6703c";
const STRIPE_BODY: &[u8] = br#"{"id":"evt_test","object":"event"}"#;
const STRIPE_V1: &str = "691252e266ce41cb94d709c84e9580d4172b117a510bbc81723f657d2cd5d215";

/// Each vector, named for the line a wrong answer prints: SHA-256's from FIPS 180-4's examples, HMAC-SHA256's from
/// RFC 4231 (case 5's is truncated there and is left out), base64's from RFC 4648 section 10, Basic's from RFC 7617,
/// Slack's from its published example, and Stripe's from its scheme (`t.body` under the endpoint secret).
fn middleware_vectors() -> Vec<(String, String)> {
    let long_key = [0xaa_u8; 131];
    let stripe = |header: String, now: &str| {
        vector('S', &[header.as_bytes(), STRIPE_BODY, b"whsec_test_secret", now.as_bytes(), b"300"], &[1])
    };
    let mut all = vec![
        ("SHA-256 of \"abc\" (FIPS 180-4)", vector('s', &[b"abc"], b"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")),
        ("SHA-256 of nothing (FIPS 180-4)", vector('s', &[b""], b"e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855")),
        ("SHA-256 of the 448-bit message (FIPS 180-4)", vector('s', &[b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"], b"248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1")),
        ("SHA-256 of the 896-bit message (FIPS 180-4)", vector('s', &[b"abcdefghbcdefghicdefghijdefghijkefghijklfghijklmghijklmnhijklmnoijklmnopjklmnopqklmnopqrlmnopqrsmnopqrstnopqrstu"], b"cf5b16a778af8380036ce59e7b0492370b249b11e8f07a51afac45037afee9d1")),
        ("HMAC-SHA256 RFC 4231 case 1", vector('h', &[&[0x0b; 20], b"Hi There"], b"b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7")),
        ("HMAC-SHA256 RFC 4231 case 2", vector('h', &[b"Jefe", b"what do ya want for nothing?"], b"5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843")),
        ("HMAC-SHA256 RFC 4231 case 3", vector('h', &[&[0xaa; 20], &[0xdd; 50]], b"773ea91e36800e46854db8ebd09181a72959098b3ef8c122d9635514ced565fe")),
        ("HMAC-SHA256 RFC 4231 case 4", vector('h', &[&(1..=25).collect::<Vec<u8>>(), &[0xcd; 50]], b"82558a389a443c0ea4cc819899f2083a85f0faa3e578f8077a2e3ff46729665b")),
        ("HMAC-SHA256 RFC 4231 case 6", vector('h', &[&long_key, b"Test Using Larger Than Block-Size Key - Hash Key First"], b"60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54")),
        ("HMAC-SHA256 RFC 4231 case 7", vector('h', &[&long_key, b"This is a test using a larger than block-size key and a larger than block-size data. The key needs to be hashed before being used by the HMAC algorithm."], b"9b09ffa71b942fcb27635fbcd5b0e944bfdc63644f0713938a7f51535c3a35e2")),
        ("base64 of \"\" (RFC 4648)", vector('b', &[b""], b"")),
        ("base64 of \"f\" (RFC 4648)", vector('b', &[b"f"], b"Zg==")),
        ("base64 of \"fo\" (RFC 4648)", vector('b', &[b"fo"], b"Zm8=")),
        ("base64 of \"foobar\" (RFC 4648)", vector('b', &[b"foobar"], b"Zm9vYmFy")),
        ("base64url of fb ff 66 6f, unpadded", vector('u', &[&[0xfb, 0xff, 0x66, 0x6f]], b"-_9mbw")),
        ("hex read back, either case", vector('x', &[b"00ff7Aa9"], &[0x00, 0xff, 0x7a, 0xa9])),
        ("Bearer header value", vector('B', &[b"sk-test"], b"Bearer sk-test")),
        ("prefixed header value", vector('p', &[b"Token ", b"abc"], b"Token abc")),
        ("Basic of Aladdin:open sesame (RFC 7617)", vector('A', &[b"Aladdin", b"open sesame"], b"Basic QWxhZGRpbjpvcGVuIHNlc2FtZQ==")),
        ("a secret filled at env.CODEX_API_KEY", vector('f', &[br#"{"cmd":"run","env":{"A":"1"}}"#, b"env.CODEX_API_KEY", b"sk-\"q\""], br#"{"cmd":"run","env":{"A":"1","CODEX_API_KEY":"sk-\"q\""}}"#)),
        ("a secret filled where no object was", vector('f', &[b"", b"env.KEY", b"v"], br#"{"env":{"KEY":"v"}}"#)),
        ("a fill into a body that is no object", vector('f', &[b"[1]", b"env.KEY", b"v"], b"none")),
        ("Slack's published example", vector('K', &[b"1531420618", b"v0=a2114d57b48eac39b9ad189dd8316235a7b4a8d21a10bd27519666489c69b503", SLACK_BODY, b"8f742231b10e8888abcd99yyyzzz85a5", b"1531420700", b"300"], &[1])),
        ("Slack's example 301 s after its timestamp, outside its window", vector('K', &[b"1531420618", b"v0=a2114d57b48eac39b9ad189dd8316235a7b4a8d21a10bd27519666489c69b503", SLACK_BODY, b"8f742231b10e8888abcd99yyyzzz85a5", b"1531420919", b"300"], &[0])),
        ("Slack's example under another secret", vector('K', &[b"1531420618", b"v0=a2114d57b48eac39b9ad189dd8316235a7b4a8d21a10bd27519666489c69b503", SLACK_BODY, b"8f742231b10e8888abcd99yyyzzz85a6", b"1531420700", b"300"], &[0])),
        ("Railway's Project-Access-Token, no prefix", vector('H', &[b"Project-Access-Token", b"", b"rw-123"], b"Project-Access-Token: rw-123\n")),
        ("Authorization with Bearer as a named header", vector('H', &[b"Authorization", b"Bearer ", b"sk-test"], b"Authorization: Bearer sk-test\n")),
        ("a header name that is no token", vector('H', &[b"DD API KEY", b"", b"k"], b"none")),
        ("a secret holding CR LF, which would start another header", vector('H', &[b"DD-API-KEY", b"", b"k\r\nX-Evil: 1"], b"none")),
        ("A vendor's two keys on one request", vector('M', &[b"DD-API-KEY", b"", b"api1", b"DD-APPLICATION-KEY", b"", b"app2"], b"DD-API-KEY: api1\nDD-APPLICATION-KEY: app2\n")),
        ("two headers where the second's secret holds a NUL", vector('M', &[b"DD-API-KEY", b"", b"api1", b"DD-APPLICATION-KEY", b"", b"a\0p"], b"none")),
    ]
    .into_iter()
    .map(|(label, says)| (label.to_string(), says))
    .collect::<Vec<_>>();
    all.push(("Stripe's signature within its window".to_string(), stripe(format!("t=1492774577,v1={STRIPE_V1}"), "1492774587")));
    all.push(("Stripe's signature as the second v1".to_string(), stripe(format!("t=1492774577,v1={},v1={STRIPE_V1}", "0".repeat(64)), "1492774587")));
    let refused = |says: String| says.rsplit_once('|').map(|(head, _)| format!("{head}|00")).unwrap_or(says);
    all.push(("Stripe's signature 301 s after its t, outside its window".to_string(), refused(stripe(format!("t=1492774577,v1={STRIPE_V1}"), "1492774878"))));
    all.push(("Stripe's signature 301 s before its t, outside its window".to_string(), refused(stripe(format!("t=1492774577,v1={STRIPE_V1}"), "1492774276"))));
    all.push(("Stripe's header with another t".to_string(), refused(stripe(format!("t=1492774578,v1={STRIPE_V1}"), "1492774587"))));
    all
}

/// A bundle whose module starts from the JSON kit and the middleware kit is admitted through the install checks, and
/// its build answers each vector as the kits' functions should: SHA-256, HMAC-SHA256, hex and base64, the header
/// values, a secret filled at a JSON path, and Stripe's and Slack's webhook signatures, each out of its window refused.
fn the_middleware_kit_answers_its_vectors(found: &Found, compiler: &Compiler, broken: &mut Vec<String>) -> Result<(), String> {
    let source = format!("{}{}{ON_THE_MIDDLEWARE_KIT_BODY}", pin_line(JSON_KIT), pin_line(MIDDLEWARE_KIT));
    let mut files = app_files("true", "", "", "", &source);
    files.extend([kit_file(JSON_KIT), kit_file(MIDDLEWARE_KIT)]);
    let mut builder = found.builder("middleware-kit");
    let mut reviewer = PassesAll;
    let steps = ModuleSteps {
        tools: &mut builder,
        reviewer: Some(&mut reviewer),
        stored: &[],
    };
    let verdict = verdict_with_modules(&bundle_of_files(&files), Vec::new(), steps);
    if !verdict.is_admitting() {
        broken.push(format!("a module on the middleware kit should be admitted, and it says {:?}", verdict.refused_at));
        return Ok(());
    }
    let ceilings = Ceilings {
        destination_deadline: DESTINATION_DEADLINE_CEILING.value(),
    };
    let app = load(&files, &ceilings)
        .map_err(|why| format!("the middleware kit's app did not load: {why:?}"))?
        .ir;
    let contract = app.module_contracts.first().ok_or("the middleware kit's app has no module")?.clone();
    let compiled = compiler.compile(&built_bytes("middleware-kit", found, &contract)?);
    let host = ModuleHost::new().map_err(|why| format!("{why:?}"))?;
    let module = host
        .load(&app, &contract, &compiled.named, &compiled.bytes)
        .map_err(|why| format!("a module on the middleware kit did not load: {why:?}"))?;
    for (label, says) in middleware_vectors() {
        let given: BTreeMap<Name, Given<'_>> = [(name("says"), Given::Built(Value::Text(says.into())))].into();
        let inputs = DeclaredInputs::gather(&contract, &given).map_err(|why| format!("{why:?}"))?;
        let ended = module.call(&inputs).ended;
        if !matches!(&ended, Ok(Some(answer)) if *answer == int(1)) {
            broken.push(format!("middleware kit: {label}: came to {ended:?}, not its vector"));
        }
    }
    Ok(())
}

fn run(found: &Found, compiler: &Compiler, broken: &mut Vec<String>) -> Result<(), String> {
    runs_as_it_says(found, compiler, broken)?;
    floats_are_their_own(found, compiler, broken)?;
    spends_what_its_build_spends(found, compiler, broken)?;
    a_guest_kit_builds_with_its_module(found, compiler, broken)?;
    the_middleware_kit_answers_its_vectors(found, compiler, broken)?;
    clamp_stops_its_call(found, compiler, broken)?;
    core_and_alloc_are_opaque(found, compiler, broken)?;
    of_alloc_too(found, compiler, broken)?;
    bounded_for_every_lifetime(found, compiler, broken)?;
    what_is_not_given(found, broken);
    stand_ins_as_verus_declares(broken);
    every_float_function_builds(found, compiler, broken)?;
    the_host_gives_nothing(found, compiler, broken)?;
    nothing_else_builds(found, broken);
    built_ins_are_their_source(found, broken)?;
    none_in_the_tree(broken)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let [_, verus, rustc, macros, built, compile] = args.as_slice() else {
        eprintln!("49-module-build: usage: build <verus> <rustc> <macros> <built> <the program that compiles>");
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
        eprintln!("49-module-build: this could not run: {why}");
        for line in &broken {
            eprintln!("49-module-build: {line}");
        }
        return if broken.is_empty() { ExitCode::from(2) } else { ExitCode::from(1) };
    }
    for line in &broken {
        eprintln!("49-module-build: {line}");
    }
    if broken.is_empty() {
        println!("49-module-build: each module builds from its proved source to one binary, and from nowhere else");
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}
