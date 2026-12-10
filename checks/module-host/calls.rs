//! `checks/49-module-host` (S-MODULE-04, S-MODULE-05, S-MODULE-09): what one module call is, through the node's engine
//! on actual components, and what it starts from through the one read authorizer.
//!
//! The script builds this file against v2's crates and runs it. Exit 1 is a broken promise, and exit 2 means this
//! fixture could not get as far as asking.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, exit};
use std::sync::{Arc, OnceLock};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use temper_ir::kinds::BundleLimit;
use temper_ir::kinds::module::ModuleContract;
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::limits::{
    Bytes, Count, DepthLeft, MODULE_CALL_INSTRUCTIONS_CEILING, MODULE_CALL_MEMORY_CEILING, MODULE_DEADLINE_TICK,
    MODULE_DEBUG_BYTES_PER_CALL, MODULE_DEBUG_MESSAGE_BYTES, MODULE_DEBUG_MESSAGES_PER_CALL, Milliseconds, RECURSION,
};
use temper_ir::values::{Blob, Int, Name, Time, Type, Value};
use temper_kernel::MachineError;
use temper_kernel::module_call::{DeclaredInputs, Given};
use temper_wasm::values::{DidNotCross, from_val, label_of, to_val};
use temper_wasm::{CallReport, FailedCall, LoadedModule, ModuleHost};

#[path = "compiled.rs"]
mod compiled;
#[path = "world.rs"]
mod world;

use compiled::Compiler;
use world::{A_NOTE, A_RECORD, NOTE, THE_MODULE, WHO, World, app, contract, id, name, the_platform};

/// The program that compiles, since a node's engine has no compiler.
static COMPILER: OnceLock<Compiler> = OnceLock::new();

/// How long this whole check may take before it says that something ran past every limit, which is how a limit that went
/// missing shows: this takes seconds with them all in place.
const STUCK_AFTER: Duration = Duration::from_secs(300);
/// How many calls `the_deadline_stops_a_call` makes before it says the deadline did not stop one.
const DEADLINE_TRIES: u32 = 5;
/// What a sound module's call runs, which every limit below leaves room for.
const SMALL_FUEL: u64 = 10_000;
const ONE_PAGE: u64 = 65_536;
/// What a call answers when its counter, global and sentinel are all as they started: 42 * 1000 + 1 * 10 + 1.
const FRESH: i64 = 42_011;

/// `call: func(input: s64) -> option<s64>`, whose one body writes the answer at `some`, in a module with these pages
/// and whatever `more` declares.
fn answering(pages: u32, more: &str, body: &str) -> String {
    r#"(component
        (core module $m
            (memory (export "memory") PAGES)
            MORE
            (func (export "call") (param $input i64) (result i32)
                (i32.store8 (i32.const 0) (i32.const 1))
                (i64.store (i32.const 8) BODY)
                (i32.const 0)))
        (core instance $i (instantiate $m))
        (func (export "call") (param "input" s64) (result (option s64))
            (canon lift (core func $i "call") (memory (core memory $i "memory")))))"#
        .replace("PAGES", &pages.to_string())
        .replace("MORE", more)
        .replace("BODY", body)
}

/// A module sound for any input, which doubles it.
fn sound() -> String {
    answering(1, "", "(i64.mul (local.get $input) (i64.const 2))")
}

/// Keeps a count in static memory and in a global, with a sentinel beside them in its initial data.
fn counter_with_a_sentinel() -> String {
    answering(
        1,
        r#"(global $count (mut i64) (i64.const 0))
           (data (i32.const 64) "\2a")
           (func $bump
               (i64.store (i32.const 72) (i64.add (i64.load (i32.const 72)) (i64.const 1)))
               (global.set $count (i64.add (global.get $count) (i64.const 1))))"#,
        r#"(block (result i64)
               (call $bump)
               (i64.add
                   (i64.add
                       (i64.mul (i64.load8_u (i32.const 64)) (i64.const 1000))
                       (i64.mul (i64.load (i32.const 72)) (i64.const 10)))
                   (global.get $count)))"#,
    )
}

/// Answers its memory's size in pages after growing it by one, so memory that survived shows.
fn grows_a_page() -> String {
    answering(
        1,
        "",
        "(block (result i64) (drop (memory.grow (i32.const 1))) (i64.extend_i32_u (memory.size)))",
    )
}

/// Traps on a negative input, and answers otherwise, so a trap's leftovers would show in the next call.
fn traps_below_zero() -> String {
    answering(
        1,
        r#"(global $calls (mut i64) (i64.const 0))"#,
        r#"(block (result i64)
               (global.set $calls (i64.add (global.get $calls) (i64.const 1)))
               (if (i64.lt_s (local.get $input) (i64.const 0)) (then unreachable))
               (global.get $calls))"#,
    )
}

/// Allocates without end, and writes to what it gets.
fn allocates_for_ever() -> String {
    answering(
        1,
        "",
        r#"(block (result i64)
               (loop $more
                   (drop (memory.grow (i32.const 16)))
                   (i32.store (i32.sub (i32.mul (memory.size) (i32.const 65536)) (i32.const 4)) (i32.const 1))
                   (br $more))
               (i64.const 0))"#,
    )
}

/// Only an instruction limit can stop this: it touches no memory at all.
fn loops_for_ever() -> String {
    answering(1, "", "(block (result i64) (loop $more (br $more)) (i64.const 0))")
}

/// Fills the whole of a 64 MiB memory, for ever.
fn fills_memory_for_ever() -> String {
    answering(
        1024,
        "",
        r#"(block (result i64)
               (loop $more
                   (memory.fill (i32.const 0) (i32.const 0) (i32.const 67108864))
                   (br $more))
               (i64.const 0))"#,
    )
}

/// Grows a table without end.
fn grows_a_table_for_ever() -> String {
    answering(
        1,
        "(table $grown 1 funcref)",
        r#"(block (result i64)
               (loop $more
                   (drop (table.grow $grown (ref.null func) (i32.const 1024)))
                   (br $more))
               (i64.const 0))"#,
    )
}

/// Two core instances with a page each, under a limit of one page in all.
const TWO_SMALL_MEMORIES: &str = r#"(component
    (core module $a (memory (export "memory") 1))
    (core module $b
        (memory (export "memory") 1)
        (func (export "call") (param i64) (result i32) (i32.const 0)))
    (core instance $first (instantiate $a))
    (core instance $second (instantiate $b))
    (func (export "call") (param "input" s64) (result (option s64))
        (canon lift (core func $second "call") (memory (core memory $second "memory")))))"#;

/// Says no answer.
const ANSWERS_NOTHING: &str = r#"(component
    (core module $m
        (memory (export "memory") 1)
        (func (export "call") (param i64) (result i32) (i32.const 0)))
    (core instance $i (instantiate $m))
    (func (export "call") (param "input" s64) (result (option s64))
        (canon lift (core func $i "call") (memory (core memory $i "memory")))))"#;

/// Answers a plain `s64`, with no `option` around it.
const ANSWERS_WITH_NO_OPTION: &str = r#"(component
    (core module $m (func (export "call") (param i64) (result i64) (i64.const 7)))
    (core instance $i (instantiate $m))
    (func (export "call") (param "input" s64) (result s64)
        (canon lift (core func $i "call"))))"#;

/// Answers text that is not UTF-8.
const ANSWERS_BAD_TEXT: &str = r#"(component
    (core module $m
        (memory (export "memory") 1)
        (data (i32.const 64) "\ff\fe")
        (func (export "call") (param i64) (result i32)
            (i32.store8 (i32.const 0) (i32.const 1))
            (i32.store (i32.const 4) (i32.const 64))
            (i32.store (i32.const 8) (i32.const 2))
            (i32.const 0)))
    (core instance $i (instantiate $m))
    (func (export "call") (param "input" s64) (result (option string))
        (canon lift (core func $i "call") (memory (core memory $i "memory")))))"#;

/// Answers a list that runs past the end of its memory.
const ANSWERS_A_LIST_OUT_OF_BOUNDS: &str = r#"(component
    (core module $m
        (memory (export "memory") 1)
        (func (export "call") (param i64) (result i32)
            (i32.store8 (i32.const 0) (i32.const 1))
            (i32.store (i32.const 4) (i32.const 1048576))
            (i32.store (i32.const 8) (i32.const 1))
            (i32.const 0)))
    (core instance $i (instantiate $m))
    (func (export "call") (param "input" s64) (result (option (list bool)))
        (canon lift (core func $i "call") (memory (core memory $i "memory")))))"#;

/// Answers an `option` that is neither of its two cases.
const ANSWERS_NO_CASE_OF_ITS_OPTION: &str = r#"(component
    (core module $m
        (memory (export "memory") 1)
        (func (export "call") (param i64) (result i32)
            (i32.store8 (i32.const 0) (i32.const 7))
            (i32.const 0)))
    (core instance $i (instantiate $m))
    (func (export "call") (param "input" s64) (result (option s64))
        (canon lift (core func $i "call") (memory (core memory $i "memory")))))"#;

/// `call: func(input: s64) -> option<list<bool>>`, which answers a list as long as its input, in a memory at the ceiling.
fn answers_a_list_as_long_as_asked() -> String {
    let Bytes(ceiling) = MODULE_CALL_MEMORY_CEILING.value();
    r#"(component
        (core module $m
            (memory (export "memory") PAGES)
            (func (export "call") (param $input i64) (result i32)
                (i32.store8 (i32.const 0) (i32.const 1))
                (i32.store (i32.const 4) (i32.const 64))
                (i32.store (i32.const 8) (i32.wrap_i64 (local.get $input)))
                (i32.const 0)))
        (core instance $i (instantiate $m))
        (func (export "call") (param "input" s64) (result (option (list bool)))
            (canon lift (core func $i "call") (memory (core memory $i "memory")))))"#
        .replace("PAGES", &(ceiling / ONE_PAGE).to_string())
}

/// Exports nothing a kernel can call.
const NO_CALL: &str = "(component)";

/// `call: func(input: record { note: string }) -> option<s64>`, which answers the note's length, with a bump allocator
/// for the note to land in, in the one page it declares.
const THE_NOTES_LENGTH: &str = r#"(component
    (core module $m
        (memory (export "memory") 1)
        (global $next (mut i32) (i32.const 1024))
        (func (export "realloc") (param i32 i32 i32 i32) (result i32)
            (global.get $next)
            (global.set $next (i32.add (global.get $next) (local.get 3))))
        (func (export "call") (param $note i32) (param $length i32) (result i32)
            (i32.store8 (i32.const 0) (i32.const 1))
            (i64.store (i32.const 8) (i64.extend_i32_u (local.get $length)))
            (i32.const 0)))
    (core instance $i (instantiate $m))
    (type $just_a_note (record (field "note" string)))
    (export $input "just-a-note" (type $just_a_note))
    (func (export "call") (param "input" $input) (result (option s64))
        (canon lift (core func $i "call") (memory (core memory $i "memory")) (realloc (core func $i "realloc")))))"#;

/// `call: func(input: s64) -> option<string>`, which answers a text out of its data.
const ANSWERS_A_TEXT: &str = r#"(component
    (core module $m
        (memory (export "memory") 1)
        (data (i32.const 64) "ok")
        (func (export "call") (param i64) (result i32)
            (i32.store8 (i32.const 0) (i32.const 1))
            (i32.store (i32.const 4) (i32.const 64))
            (i32.store (i32.const 8) (i32.const 2))
            (i32.const 0)))
    (core instance $i (instantiate $m))
    (func (export "call") (param "input" s64) (result (option string))
        (canon lift (core func $i "call") (memory (core memory $i "memory")))))"#;

/// `call: func(input: record { FIRST: string, SECOND: string }) -> option<s64>`, which answers the first's length times
/// 1000 and the second's, so two inputs in each other's place show.
const TWO_LENGTHS: &str = r#"(component
    (core module $m
        (memory (export "memory") 1)
        (global $next (mut i32) (i32.const 1024))
        (func (export "realloc") (param i32 i32 i32 i32) (result i32)
            (global.get $next)
            (global.set $next (i32.add (global.get $next) (local.get 3))))
        (func (export "call") (param i32) (param $first i32) (param i32) (param $second i32) (result i32)
            (i32.store8 (i32.const 0) (i32.const 1))
            (i64.store
                (i32.const 8)
                (i64.add
                    (i64.mul (i64.extend_i32_u (local.get $first)) (i64.const 1000))
                    (i64.extend_i32_u (local.get $second))))
            (i32.const 0)))
    (core instance $i (instantiate $m))
    (type $two (record (field "FIRST" string) (field "SECOND" string)))
    (export $input "two-inputs" (type $two))
    (func (export "call") (param "input" $input) (result (option s64))
        (canon lift (core func $i "call") (memory (core memory $i "memory")) (realloc (core func $i "realloc")))))"#;

/// Sends `input >> 32` debug messages of `input & 0xffffffff` bytes, and answers how many were kept.
const SENDS_DEBUG_MESSAGES: &str = r#"(component
    (import "debug-message" (func $debug (param "message" (list u8)) (result bool)))
    (core module $memory_of (memory (export "memory") 1))
    (core instance $held (instantiate $memory_of))
    (alias core export $held "memory" (core memory $memory))
    (core func $lowered (canon lower (func $debug) (memory $memory)))
    (core module $m
        (import "host" "memory" (memory 1))
        (import "host" "debug" (func $debug (param i32 i32) (result i32)))
        (func (export "call") (param $input i64) (result i32)
            (local $left i64)
            (local $kept i64)
            (local.set $left (i64.shr_u (local.get $input) (i64.const 32)))
            (block $done
                (loop $next
                    (br_if $done (i64.eqz (local.get $left)))
                    (local.set $kept
                        (i64.add
                            (local.get $kept)
                            (i64.extend_i32_u
                                (call $debug
                                    (i32.const 1024)
                                    (i32.wrap_i64 (i64.and (local.get $input) (i64.const 4294967295)))))))
                    (local.set $left (i64.sub (local.get $left) (i64.const 1)))
                    (br $next)))
            (i32.store8 (i32.const 0) (i32.const 1))
            (i64.store (i32.const 8) (local.get $kept))
            (i32.const 0)))
    (core instance $i
        (instantiate $m
            (with "host" (instance (export "memory" (memory $memory)) (export "debug" (func $lowered))))))
    (func (export "call") (param "input" s64) (result (option s64))
        (canon lift (core func $i "call") (memory $memory))))"#;

fn int(number: i64) -> Value {
    Value::Int(Int::from_i128(i128::from(number)))
}

fn int_contract(answer: Type) -> ModuleContract {
    let mut made = contract(Type::Int);
    made.answer = answer;
    made
}

fn fuel(amount: u64) -> BundleLimit {
    BundleLimit::ModuleFuel {
        module: name(THE_MODULE),
        fuel: Count(amount),
    }
}

fn memory(amount: u64) -> BundleLimit {
    BundleLimit::ModuleMemory {
        module: name(THE_MODULE),
        memory: Bytes(amount),
    }
}

/// A module as its bundle's limits give it.
fn load(host: &ModuleHost, module: &ModuleContract, text: &str, limits: Vec<BundleLimit>) -> Result<LoadedModule, MachineError> {
    let mut with_limits = app();
    with_limits.limits = limits;
    let compiler = COMPILER.get().ok_or_else(|| MachineError("no compiler to ask".to_owned()))?;
    let artefact = compiler.compile(text.as_bytes());
    host.load(&with_limits, module, &artefact.named, &artefact.bytes)
        .map_err(|refused| MachineError(format!("a fixture module did not load: {refused:?}")))
}

fn call_with(module: &LoadedModule, contract: &ModuleContract, input: i64) -> Result<CallReport, MachineError> {
    let given = [(name(THE_MODULE), Given::Built(int(input)))].into();
    let inputs = DeclaredInputs::gather(contract, &given)
        .map_err(|refused| MachineError(format!("a fixture's input was refused: {refused:?}")))?;
    Ok(module.call(&inputs))
}

/// Every call of the same loaded module starts as the first did.
fn each_call_is_fresh(host: &ModuleHost, broken: &mut Vec<String>) -> Result<(), MachineError> {
    let ints = int_contract(Type::Int);
    let counter = load(host, &ints, &counter_with_a_sentinel(), vec![])?;
    let grower = load(host, &ints, &grows_a_page(), vec![])?;
    for call in 1..=3 {
        let heard = call_with(&counter, &ints, 0)?.ended;
        if heard != Ok(Some(int(FRESH))) {
            broken.push(format!("call {call} of a counter with a sentinel: wanted {FRESH}, and heard {heard:?}"));
        }
        let heard = call_with(&grower, &ints, 0)?.ended;
        if heard != Ok(Some(int(2))) {
            broken.push(format!("call {call} of a module that grows its memory: wanted 2 pages, and heard {heard:?}"));
        }
    }
    let trapper = load(host, &ints, &traps_below_zero(), vec![])?;
    let first = call_with(&trapper, &ints, -1)?.ended;
    if first != Err(FailedCall::Trapped) {
        broken.push(format!("a trap should end as a trapped call, and heard {first:?}"));
    }
    let after = call_with(&trapper, &ints, 1)?.ended;
    if after != Ok(Some(int(1))) {
        broken.push(format!("the call after a trap should find nothing of it, and heard {after:?}"));
    }
    Ok(())
}

/// A module that declares one small field answers under a small memory limit, with 4 MiB more in the record it reads.
fn only_what_it_declares_reaches_it(host: &ModuleHost, broken: &mut Vec<String>) -> Result<(), MachineError> {
    let mut world = World::with_an_order()?;
    let read = world.read(A_RECORD, the_platform())?;
    let mut one_note = contract(Type::Record([(name(NOTE), Type::Text)].into()));
    one_note.answer = Type::Int;
    let module = load(host, &one_note, THE_NOTES_LENGTH, vec![memory(ONE_PAGE)])?;
    let given = [(
        name(NOTE),
        Given::Read {
            outcome: &read,
            field: name(NOTE),
        },
    )]
    .into();
    let inputs = DeclaredInputs::gather(&one_note, &given)
        .map_err(|refused| MachineError(format!("the note was refused: {refused:?}")))?;
    let length = i64::try_from(A_NOTE.len()).map_err(|_| MachineError("a short note".to_owned()))?;
    let heard = module.call(&inputs).ended;
    if heard != Ok(Some(int(length))) {
        broken.push(format!("a module that declares one small field, in one page: wanted {length}, and heard {heard:?}"));
    }
    Ok(())
}

/// A contract with several inputs is called as well as one with one: wasmtime lowers a record's fields by position, so
/// its interface declares them as the IR's record holds them, and each reaches the module in its own place.
fn each_input_reaches_its_own_place(host: &ModuleHost, broken: &mut Vec<String>) -> Result<(), MachineError> {
    let fields = [(name(NOTE), Type::Text), (name(WHO), Type::Text)];
    let record: temper_ir::sorted::SortedMap<Name, Type> = fields.into();
    let mut two = contract(Type::Record(record.clone()));
    two.answer = Type::Int;
    let labels: Vec<String> = record.keys().map(label_of).collect();
    let [first, second] = labels.as_slice() else {
        return Err(MachineError(format!("two fields should have two labels: {labels:?}")));
    };
    let module = load(host, &two, &TWO_LENGTHS.replace("FIRST", first).replace("SECOND", second), vec![])?;
    let text_of = |input: &Name| if *input == name(NOTE) { "12345" } else { "123" };
    let keys: Vec<Name> = record.keys().cloned().collect();
    let given = keys.iter().map(|input| (input.clone(), Given::Built(Value::Text(text_of(input).into())))).collect();
    let inputs = DeclaredInputs::gather(&two, &given)
        .map_err(|refused| MachineError(format!("two inputs were refused: {refused:?}")))?;
    let [one, other] = keys.as_slice() else {
        return Err(MachineError(format!("two fields should have two keys: {keys:?}")));
    };
    let wanted = i64::try_from(text_of(one).len() * 1000 + text_of(other).len())
        .map_err(|_| MachineError("two short texts".to_owned()))?;
    let heard = module.call(&inputs).ended;
    if heard != Ok(Some(int(wanted))) {
        broken.push(format!("two inputs, each in its place: wanted {wanted}, and heard {heard:?}"));
    }
    Ok(())
}

/// What no gathering looked at can't reach a call. Run by the compiler, against v2's crates.
fn inputs_are_only_gathered(target: &str, built: &str, broken: &mut Vec<String>) -> Result<(), MachineError> {
    let by_hand = "use temper_ir::values::Value;\nuse temper_kernel::module_call::DeclaredInputs;\n\
                   pub fn by_hand() -> DeclaredInputs { DeclaredInputs { value: Value::Bool(true) } }\n";
    let gathered = "use temper_kernel::module_call::DeclaredInputs;\n\
                    pub fn read(inputs: &DeclaredInputs) -> bool { inputs.value() == inputs.value() }\n";
    for (what, source, compiles) in [("by hand", by_hand, false), ("as gathered", gathered, true)] {
        let file = format!("{built}/inputs_{compiles}.rs");
        std::fs::write(&file, source).map_err(|e| MachineError(e.to_string()))?;
        let output = Command::new("rustc")
            .args(["--edition", "2024", "--crate-type", "lib", "--emit", "metadata", "--out-dir", built])
            .arg("-L")
            .arg(format!("dependency={}", deps_of(target)))
            .arg("--extern")
            .arg(format!("temper_ir={target}/libtemper_ir.rlib"))
            .arg("--extern")
            .arg(format!("temper_kernel={target}/libtemper_kernel.rlib"))
            .arg(&file)
            .output()
            .map_err(|e| MachineError(e.to_string()))?;
        let said = String::from_utf8_lossy(&output.stderr);
        if output.status.success() != compiles {
            broken.push(format!("a call's inputs {what}: wanted it to compile: {compiles}, and rustc said {said}"));
        }
        if !compiles && !said.contains("E0451") {
            return Err(MachineError(format!("this did not fail for the private field: {said}")));
        }
    }
    Ok(())
}

/// A failed call, then a sound one on the same host: the failure is contained.
fn fails_then_a_sound_call(
    host: &ModuleHost,
    (what, text, limits): (&str, &str, Vec<BundleLimit>),
    wanted: FailedCall,
    broken: &mut Vec<String>,
) -> Result<(), MachineError> {
    let ints = int_contract(Type::Int);
    let module = load(host, &ints, text, limits)?;
    let report = call_with(&module, &ints, 1)?;
    if report.ended != Err(wanted) {
        broken.push(format!("{what}: wanted {wanted:?}, and heard {:?}", report.ended));
    }
    let sound_one = load(host, &ints, &sound(), vec![])?;
    let heard = call_with(&sound_one, &ints, 21)?.ended;
    if heard != Ok(Some(int(42))) {
        broken.push(format!("a sound call after {what}: {heard:?}"));
    }
    Ok(())
}

/// Each way a call can fail gets its own small module, and a bundle's own numbers as written stop at the ceilings.
fn failures_are_contained(host: &ModuleHost, broken: &mut Vec<String>) -> Result<(), MachineError> {
    let as_written = || vec![memory(4 * 1024 * 1024 * 1024), fuel(u64::MAX)];
    let cases: Vec<(&str, String, Vec<BundleLimit>, FailedCall)> = vec![
        ("a module that allocates without end, under a bundle's 4 GiB", allocates_for_ever(), as_written(), FailedCall::OverMemory),
        ("a loop, under a bundle's u64::MAX", loops_for_ever(), as_written(), FailedCall::OutOfInstructions),
        ("a loop, under a bundle's own low limit", loops_for_ever(), vec![fuel(SMALL_FUEL)], FailedCall::OutOfInstructions),
        ("initial memory over its limit", answering(2, "", "(i64.const 0)"), vec![memory(ONE_PAGE)], FailedCall::OverMemory),
        ("several small memories over one limit", TWO_SMALL_MEMORIES.to_owned(), vec![memory(ONE_PAGE)], FailedCall::OverMemory),
        ("a table grown without end", grows_a_table_for_ever(), vec![], FailedCall::OverMemory),
        ("a trap after start", answering(1, "", "(block (result i64) unreachable)"), vec![], FailedCall::Trapped),
        ("an answer with no option", ANSWERS_WITH_NO_OPTION.to_owned(), vec![], FailedCall::AnswerDidNotDecode),
        ("an answer of bad text", ANSWERS_BAD_TEXT.to_owned(), vec![], FailedCall::AnswerDidNotDecode),
        ("an answer out of bounds", ANSWERS_A_LIST_OUT_OF_BOUNDS.to_owned(), vec![], FailedCall::AnswerDidNotDecode),
        ("an answer of no case", ANSWERS_NO_CASE_OF_ITS_OPTION.to_owned(), vec![], FailedCall::AnswerDidNotDecode),
        ("no call to make", NO_CALL.to_owned(), vec![], FailedCall::CouldNotCall),
    ];
    for (what, text, limits, wanted) in cases {
        fails_then_a_sound_call(host, (what, &text, limits), wanted, broken)?;
    }

    // A module that asks for one page past the ceiling, and would answer if it got it, under a bundle's 4 GiB.
    let Bytes(ceiling) = MODULE_CALL_MEMORY_CEILING.value();
    let past_the_ceiling = answering(
        1,
        "",
        &format!("(block (result i64) (drop (memory.grow (i32.const {}))) (i64.const 1))", ceiling / ONE_PAGE),
    );
    let what = ("a page past the ceiling, under a bundle's 4 GiB", past_the_ceiling.as_str(), as_written());
    fails_then_a_sound_call(host, what, FailedCall::OverMemory, broken)?;

    let ints = int_contract(Type::Int);
    let looped = load(host, &ints, &loops_for_ever(), vec![fuel(u64::MAX)])?;
    let Count(most) = MODULE_CALL_INSTRUCTIONS_CEILING.value();
    let report = call_with(&looped, &ints, 1)?;
    if report.instructions != Count(most) {
        broken.push(format!("a loop under a bundle's u64::MAX ran {:?}, where the ceiling is {most}", report.instructions));
    }

    // An answer of another type than the contract's never comes back as one.
    let wants_text = int_contract(Type::Text);
    let module = load(host, &wants_text, &sound(), vec![])?;
    let heard = call_with(&module, &wants_text, 1)?.ended;
    if heard != Err(FailedCall::AnswerDidNotDecode) {
        broken.push(format!("an integer where the contract says text: {heard:?}"));
    }
    let answers_text = load(host, &wants_text, ANSWERS_A_TEXT, vec![])?;
    let heard = call_with(&answers_text, &wants_text, 1)?.ended;
    if heard != Ok(Some(Value::Text("ok".into()))) {
        broken.push(format!("a text where the contract says text: {heard:?}"));
    }
    let nothing = load(host, &ints, ANSWERS_NOTHING, vec![])?;
    let heard = call_with(&nothing, &ints, 1)?.ended;
    if heard != Ok(None) {
        broken.push(format!("a module that gives no answer: {heard:?}"));
    }

    // A long list of small values costs the host far more than it held in the module, and it is stopped by the same
    // ceiling, though a few instructions made it and the module is inside its memory limit.
    let wants_a_list = int_contract(Type::List(Box::new(Type::Bool)));
    let lister = load(host, &wants_a_list, &answers_a_list_as_long_as_asked(), vec![])?;
    let heard = call_with(&lister, &wants_a_list, 1024)?.ended;
    if heard != Ok(Some(Value::List(vec![Value::Bool(false); 1024]))) {
        broken.push(format!("a short list: {heard:?}"));
    }
    let Bytes(ceiling) = MODULE_CALL_MEMORY_CEILING.value();
    let too_long = i64::try_from(ceiling / 16).unwrap_or(i64::MAX);
    let heard = call_with(&lister, &wants_a_list, too_long)?.ended;
    if heard != Err(FailedCall::AnswerDidNotDecode) {
        let what = heard.map(|answer| answer.map(|_| "an answer"));
        broken.push(format!("a list of {too_long} bools from one module's memory: {what:?}"));
    }
    Ok(())
}

/// A clock that ticks until told to stop, every `tick` or as fast as it can.
fn while_time_passes(
    host: &ModuleHost,
    tick: Option<Duration>,
    call: impl FnOnce() -> Result<CallReport, MachineError>,
) -> Result<CallReport, MachineError> {
    let done = Arc::new(AtomicBool::new(false));
    let clock = host.deadline_clock();
    let ticking = done.clone();
    let ticker = thread::spawn(move || {
        while !ticking.load(Ordering::Relaxed) {
            match tick {
                Some(wait) => thread::sleep(wait),
                None => thread::yield_now(),
            }
            clock.tick();
        }
    });
    let report = call();
    done.store(true, Ordering::Relaxed);
    ticker.join().map_err(|_| MachineError("the ticker stopped".to_owned()))?;
    report
}

/// A loop of `memory.fill` over the whole memory, ticked as a node's `main` ticks it, ends as a failed call. Which stop
/// ends it is the engine's: this one charges a fill per byte, and one that charged it as one instruction would leave it
/// to the deadline.
fn a_fill_of_the_whole_memory_ends(host: &ModuleHost, broken: &mut Vec<String>) -> Result<(), MachineError> {
    let ints = int_contract(Type::Int);
    let module = load(host, &ints, &fills_memory_for_ever(), vec![])?;
    let Milliseconds(tick) = MODULE_DEADLINE_TICK.value();
    let report = while_time_passes(host, Some(Duration::from_millis(tick)), || call_with(&module, &ints, 1))?;
    if !matches!(report.ended, Err(FailedCall::OutOfInstructions | FailedCall::PastDeadline)) {
        broken.push(format!("a loop of memory.fill: {:?}", report.ended));
    }
    Ok(())
}

/// The wall-clock deadline stops a call its instructions have not. Here time passes as fast as the clock can be ticked,
/// so a call that has run a fraction of its instructions has seen its whole deadline go by. On a machine so busy the
/// clock's thread did not run during a whole call, the next try tells.
fn the_deadline_stops_a_call(host: &ModuleHost, broken: &mut Vec<String>) -> Result<(), MachineError> {
    let ints = int_contract(Type::Int);
    let module = load(host, &ints, &loops_for_ever(), vec![])?;
    let Count(most) = MODULE_CALL_INSTRUCTIONS_CEILING.value();
    let mut heard = Vec::new();
    for _ in 0..DEADLINE_TRIES {
        let report = while_time_passes(host, None, || call_with(&module, &ints, 1))?;
        if report.ended == Err(FailedCall::PastDeadline) && report.instructions < Count(most) {
            return Ok(());
        }
        heard.push(report.ended);
    }
    broken.push(format!("a call whose deadline went by was not stopped by it: {heard:?}"));
    Ok(())
}

/// What a call's debug messages are: kept up to each cap, each one past it refused through its result and counted, and
/// the call goes on and answers.
fn debug_messages_stop_at_their_caps(host: &ModuleHost, broken: &mut Vec<String>) -> Result<(), MachineError> {
    let ints = int_contract(Type::Int);
    let module = load(host, &ints, SENDS_DEBUG_MESSAGES, vec![])?;
    let as_input = |count: u64, bytes: u64| i64::try_from((count << 32) | bytes).unwrap_or(i64::MAX);
    let Bytes(one_most) = MODULE_DEBUG_MESSAGE_BYTES.value();
    let Bytes(total_most) = MODULE_DEBUG_BYTES_PER_CALL.value();
    let Count(count_most) = MODULE_DEBUG_MESSAGES_PER_CALL.value();

    let mut asks = vec![(1, 5, 1, 0, "one small message")];
    asks.push((1, one_most, 1, 0, "one message at its cap"));
    asks.push((3, one_most + 1, 0, 3, "messages over the per-message cap"));
    let whole_messages = total_most / one_most;
    asks.push((whole_messages + 4, one_most, whole_messages, 4, "messages over the per-call bytes"));
    asks.push((count_most + 7, 1, count_most, 7, "messages over the per-call count"));
    for (count, bytes, kept, refused, what) in asks {
        let report = call_with(&module, &ints, as_input(count, bytes))?;
        let kept_as_int = i64::try_from(kept).unwrap_or(i64::MAX);
        if report.ended != Ok(Some(int(kept_as_int))) {
            broken.push(format!("{what}: wanted the call to answer {kept}, and heard {:?}", report.ended));
        }
        let held = u64::try_from(report.debug.messages().len()).unwrap_or(u64::MAX);
        if held != kept || report.debug.refused() != refused {
            broken.push(format!(
                "{what}: wanted {kept} kept and {refused} refused, and held {held} and {}",
                report.debug.refused()
            ));
        }
    }
    Ok(())
}

/// The same call on the same module runs the same instructions, in the engine's deterministic units.
fn the_same_call_runs_the_same(host: &ModuleHost, broken: &mut Vec<String>) -> Result<(), MachineError> {
    let ints = int_contract(Type::Int);
    let module = load(host, &ints, &counter_with_a_sentinel(), vec![])?;
    let first = call_with(&module, &ints, 3)?;
    let second = call_with(&module, &ints, 3)?;
    if first != second {
        broken.push(format!("the same call twice: {first:?}, then {second:?}"));
    }
    if first.instructions == Count(0) {
        broken.push("a call that ran charged no instructions".to_owned());
    }
    let elsewhere = ModuleHost::new().map_err(|refused| MachineError(format!("{refused:?}")))?;
    let again = load(&elsewhere, &ints, &counter_with_a_sentinel(), vec![])?;
    let third = call_with(&again, &ints, 3)?;
    if first != third {
        broken.push(format!("the same call under another engine: {first:?}, then {third:?}"));
    }
    Ok(())
}

/// Every type of a contract, across the interface and back: what a module reads is what the kernel gave.
fn values_cross_as_their_types(broken: &mut Vec<String>) {
    let depth = || DepthLeft::of(RECURSION);
    let sum_type: BTreeMap<Name, Option<Type>> = [(name("Plain"), None), (name("Holds"), Some(Type::Int))].into();
    let list = Value::List(vec![int(1), int(2)]);
    let set = Value::Set(BTreeSet::from([int(1), int(2)]).into());
    let map = Value::Map(BTreeMap::from([(Value::Text("a".into()), int(1))]).into());
    let record = Value::Record(BTreeMap::from([(name("max_items"), int(1)), (name("maxRows"), int(2))]).into());
    let record_type = Type::Record(BTreeMap::from([(name("max_items"), Type::Int), (name("maxRows"), Type::Int)]).into());
    let pairs: Vec<(Value, Type)> = vec![
        (Value::Bool(true), Type::Bool),
        (int(-5), Type::Int),
        (Value::Time(Time(Int::from_i128(1_000))), Type::Time),
        (Value::Milliseconds(Int::from_i128(7)), Type::Milliseconds),
        (Value::Text("words".into()), Type::Text),
        (record, record_type),
        (list, Type::List(Box::new(Type::Int))),
        (set, Type::Set(Box::new(Type::Int))),
        (map, Type::Map(Box::new(Type::Text), Box::new(Type::Int))),
        (
            Value::Sum {
                variant: name("Plain"),
                payload: None,
            },
            Type::Sum(sum_type.clone().into()),
        ),
        (
            Value::Sum {
                variant: name("Holds"),
                payload: Some(Box::new(int(3))),
            },
            Type::Sum(sum_type.into()),
        ),
        (
            Value::Id {
                record: name("Order"),
                id: id("order-1"),
            },
            Type::Id(name("Order")),
        ),
        (
            Value::ForeignId {
                alias: name("Billing"),
                id: id("bill-1"),
            },
            Type::ForeignId(name("Billing")),
        ),
        (Value::User(id("ann")), Type::User),
    ];
    for (value, ty) in pairs {
        let back = to_val(&value, depth()).and_then(|crossing| from_val(&crossing, &ty, depth()));
        if back.as_ref() != Ok(&value) {
            broken.push(format!("{value:?} across the interface came back {back:?}"));
        }
    }
    if label_of(&name("max_items")) != "max-items" || label_of(&name("maxRows")) != "max-rows" {
        broken.push("a name's label is not its kebab case".to_owned());
    }

    // What only the kernel makes goes in, and no answer can make it.
    let principal = Value::Principal(Principal::verified(CallerKind::Person, id("ann"), Some(id("ann"))));
    let blob = Value::Blob(Blob {
        hash: vec![1, 2],
        size: Bytes(2),
    });
    for (value, ty) in [(principal, Type::Principal), (blob, Type::Blob)] {
        match to_val(&value, depth()) {
            Ok(crossing) => {
                if from_val(&crossing, &ty, depth()) != Err(DidNotCross::NotItsType) {
                    broken.push(format!("an answer made a {ty:?}, which only the kernel does"));
                }
            }
            Err(why) => broken.push(format!("{ty:?} would not go in: {why:?}")),
        }
    }

    // A value deeper than any value may be stops at the depth limit, on the way in and on the way out.
    let deepest = (0..=RECURSION.value().0).fold(int(1), |inside, _| Value::List(vec![inside]));
    if !matches!(to_val(&deepest, depth()), Err(DidNotCross::TooDeep(_))) {
        broken.push("a value past the depth limit crossed".to_owned());
    }

    // And on the way out: what fits comes back whole, and one level short of what it needs it stops.
    let levels = RECURSION.value().0;
    let fits = (1..levels).fold(int(1), |inside, _| Value::List(vec![inside]));
    let fits_type = (1..levels).fold(Type::Int, |inside, _| Type::List(Box::new(inside)));
    match (to_val(&fits, depth()), depth().deeper()) {
        (Ok(crossing), Ok(below)) => {
            if from_val(&crossing, &fits_type, depth()).as_ref() != Ok(&fits) {
                broken.push("a value at the depth limit did not come back".to_owned());
            }
            if !matches!(from_val(&crossing, &fits_type, below.child()), Err(DidNotCross::TooDeep(_))) {
                broken.push("an answer past the depth limit crossed".to_owned());
            }
        }
        (crossing, _) => {
            let heard = crossing.map(|_| "crossed");
            broken.push(format!("a value at the depth limit would not go in: {heard:?}"));
        }
    }

    // A number past what the interface carries does not wrap.
    let past = Value::Int(Int::from_i128(i128::from(i64::MAX) + 1));
    if !matches!(to_val(&past, depth()), Err(DidNotCross::NotItsType)) {
        broken.push("a number past s64 crossed".to_owned());
    }
}

fn run(target: &str, built: &str, broken: &mut Vec<String>) -> Result<(), MachineError> {
    let host = ModuleHost::new().map_err(|refused| MachineError(format!("{refused:?}")))?;
    each_call_is_fresh(&host, broken)?;
    only_what_it_declares_reaches_it(&host, broken)?;
    each_input_reaches_its_own_place(&host, broken)?;
    inputs_are_only_gathered(target, built, broken)?;
    failures_are_contained(&host, broken)?;
    a_fill_of_the_whole_memory_ends(&host, broken)?;
    the_deadline_stops_a_call(&host, broken)?;
    debug_messages_stop_at_their_caps(&host, broken)?;
    the_same_call_runs_the_same(&host, broken)?;
    values_cross_as_their_types(broken);
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let [_, target, built, program] = args.as_slice() else {
        eprintln!("49-module-host: usage: calls <target> <built> <the program that compiles>");
        return ExitCode::from(2);
    };
    if COMPILER.set(Compiler::new(PathBuf::from(program), Path::new(built))).is_err() {
        return ExitCode::from(2);
    }
    thread::spawn(|| {
        thread::sleep(STUCK_AFTER);
        eprintln!("49-module-host: a call ran past every limit it has");
        exit(1);
    });
    let mut broken = Vec::new();
    if let Err(stopped) = run(target, built, &mut broken) {
        eprintln!("49-module-host: this fixture could not run: {stopped:?}");
        return ExitCode::from(2);
    }
    for line in &broken {
        eprintln!("49-module-host: {line}");
    }
    if broken.is_empty() {
        println!("49-module-host: each call is fresh, holds what it declares, and ends inside its limits");
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// Where the crates this links compiled: the tree's shared build directory when the check names one, or beside them.
fn deps_of(target: &str) -> String {
    std::env::var("CARGO_BUILD_BUILD_DIR").map_or_else(|_| format!("{target}/deps"), |dir| format!("{dir}/debug/deps"))
}
