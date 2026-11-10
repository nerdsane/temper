//! The module host: it runs a compiled component (S-MODULE-05) inside its limits (S-MODULE-09), from what
//! [`DeclaredInputs`] holds and nothing else (S-MODULE-04), and only a component whose imports it can name
//! (S-MODULE-01). It holds no compiler, so what it runs is what admission compiled with `tools/module-compile`, loaded by
//! `temper-module-load` only if it is what a verdict named.
//!
//! Each call is a new store and a new instance, dropped when the call ends, so nothing survives from one call to the
//! next. Values cross only as the component's typed interface: `call: func(input: I) -> option<A>`, with `I` and `A`
//! what [`values`] makes of the contract's types. This crate decides nothing about what an answer means: the spec does
//! (S-MODULE-06), and a failed call is only a [`FailedCall`] for its caller to journal.

#![forbid(unsafe_code)]

pub mod imports;
pub mod values;

use std::collections::BTreeMap;

use temper_ir::hash::Hash;
use temper_ir::kinds::App;
use temper_ir::kinds::module::ModuleContract;
use temper_ir::limits::{
    Bytes, Count, DepthLeft, MODULE_CALL_DEADLINE, MODULE_CALL_MEMORY_CEILING, MODULE_CALL_TABLE_CEILING,
    MODULE_DEADLINE_TICK, MODULE_DEBUG_BYTES_PER_CALL, MODULE_DEBUG_MESSAGE_BYTES, MODULE_DEBUG_MESSAGES_PER_CALL,
    Milliseconds, RECURSION,
};
use temper_ir::values::{Name, Type, Value};
pub use temper_kernel::module_call::FailedCall;
use temper_kernel::module_call::{CallLimits, DeclaredInputs, ModuleEnded};
use temper_kernel::scope::{AppScope, Scoped};
use temper_module_load::{NotLoaded, load_what_was_named};
use wasmtime::component::{InstancePre, Linker, Val, WasmList};
use wasmtime::{Config, Engine, ModuleVersionStrategy, ResourceLimiter, Store, StoreContextMut, Trap};

use crate::imports::{DEBUG_MESSAGE, ImportRefused};

/// What a component exports for the kernel to call.
pub const THE_CALL: &str = "call";

/// What an artefact is compiled for, written into each one and compared when a node loads it, so a node refuses what any
/// other engine made. It says the engine's version, which `=36.0.20` in this crate's manifest and in
/// `tools/module-compile`'s pins, and `checks/49-one-unsafe-call` holds these three and both locks to the same one. The
/// number moves whenever what the two engines share or what only the compiler reads changes, so old artefacts stop loading.
pub const ENGINE_PIN: &str = "temper-v2 engine 1 on wasmtime 36.0.20";
/// The one machine a module is compiled for. Naming it turns off guessing at the processor of the machine that compiles, so
/// one module compiles to one artefact wherever it does (S-MODULE-03), and no node's processor can be short of what it needs.
const ENGINE_TARGET: &str = "x86_64-unknown-linux-gnu";

/// Why a host could not be made, a component not read, or not linked. Each is a refusal of the module, never a call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LoadRefused {
    /// The engine would not take these settings.
    Engine(String),
    /// These bytes are not what the verdict named by hash, so nothing read them.
    NotWhatWasNamed,
    /// They are, and this engine refused them: another engine made them, or they are no module it can read.
    WrongEngine(String),
    /// It imports what no module may (S-MODULE-01).
    Import(ImportRefused),
    /// Its imports passed, and this host has no function for one of them, as for a calling module's door.
    NotLinked(String),
}

/// A module's debug messages from one call, which go only to telemetry (S-OBSERVE-01). Nothing here reaches the
/// answer, and nothing that writes an actor's log can read this crate.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DebugMessages {
    kept: Vec<Vec<u8>>,
    kept_bytes: u64,
    refused: u64,
}

impl DebugMessages {
    /// May a message of this many bytes be kept? This is asked before any byte is copied, and a refusal is counted.
    fn admits(&mut self, length: usize) -> bool {
        let length = u64::try_from(length).unwrap_or(u64::MAX);
        let count = u64::try_from(self.kept.len()).unwrap_or(u64::MAX);
        let fits = MODULE_DEBUG_MESSAGE_BYTES.within(Bytes(length)).is_ok()
            && MODULE_DEBUG_BYTES_PER_CALL
                .within(Bytes(self.kept_bytes.saturating_add(length)))
                .is_ok()
            && MODULE_DEBUG_MESSAGES_PER_CALL
                .within(Count(count.saturating_add(1)))
                .is_ok();
        if !fits {
            self.refused = self.refused.saturating_add(1);
        }
        fits
    }

    fn keep(&mut self, message: Vec<u8>) {
        let length = u64::try_from(message.len()).unwrap_or(u64::MAX);
        self.kept_bytes = self.kept_bytes.saturating_add(length);
        self.kept.push(message);
    }

    /// What was kept, in the order it came.
    pub fn messages(&self) -> &[Vec<u8>] {
        &self.kept
    }

    /// How many messages went past a cap and were refused.
    pub const fn refused(&self) -> u64 {
        self.refused
    }
}

/// How one call ended, what it costs and what it said.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CallReport {
    /// Its answer, which may be none, or how it failed.
    pub ended: Result<Option<Value>, FailedCall>,
    /// What it ran, in the engine's deterministic units, which its app's budget is charged (S-WORK-09).
    pub instructions: Count,
    pub debug: DebugMessages,
}

/// What one call may hold, summed over every memory and table of its component, so several small ones can't add up to
/// more than its limit. Reaching it ends the call, where the engine's own limits only have `memory.grow` answer -1.
struct Held {
    memory_allowed: Bytes,
    memory: Bytes,
    table_elements: Count,
    over: bool,
}

/// What one growth comes to, in whatever its amount counts.
fn after_growing(held: u64, current: usize, desired: usize) -> u64 {
    let grown = desired.saturating_sub(current);
    held.saturating_add(u64::try_from(grown).unwrap_or(u64::MAX))
}

/// An error that ends the call, for a limit it reached.
fn past_its_limit(over: &mut bool) -> wasmtime::Result<bool> {
    *over = true;
    Err(wasmtime::Error::msg("this call's limit"))
}

impl ResourceLimiter for Held {
    fn memory_growing(&mut self, current: usize, desired: usize, _: Option<usize>) -> wasmtime::Result<bool> {
        let after = Bytes(after_growing(self.memory.0, current, desired));
        if after > self.memory_allowed {
            return past_its_limit(&mut self.over);
        }
        self.memory = after;
        Ok(true)
    }

    fn table_growing(&mut self, current: usize, desired: usize, _: Option<usize>) -> wasmtime::Result<bool> {
        let after = Count(after_growing(self.table_elements.0, current, desired));
        if MODULE_CALL_TABLE_CEILING.within(after).is_err() {
            return past_its_limit(&mut self.over);
        }
        self.table_elements = after;
        Ok(true)
    }
}

/// All one call's store holds, gone when the call ends.
struct CallState {
    held: Held,
    debug: DebugMessages,
}

/// The kernel's debug-message function, a module's one import: it takes a message and says whether it was kept. A
/// message past a cap is refused here, by the result, and the call goes on (S-TENANT-04).
fn debug_message(mut call: StoreContextMut<'_, CallState>, (message,): (WasmList<u8>,)) -> wasmtime::Result<(bool,)> {
    if !call.data_mut().debug.admits(message.len()) {
        return Ok((false,));
    }
    let bytes = message.as_le_slice(&call).to_vec();
    call.data_mut().debug.keep(bytes);
    Ok((true,))
}

/// Tells the host's calls that time has passed. A real-time stop for a node's `main` to drive from its clock, every
/// `MODULE_DEADLINE_TICK`, since this crate reads no clock. A simulated node has none and stops by instructions alone.
#[derive(Clone)]
pub struct DeadlineClock {
    engine: Engine,
}

impl DeadlineClock {
    pub fn tick(&self) {
        self.engine.increment_epoch();
    }
}

/// What the engine that compiles a module at admission and the engine that runs it on a node must agree on: its units are
/// deterministic, since it charges instructions, and it takes no SIMD, relaxed or not, which on this target would need
/// processor features the compiler is told of only by an `unsafe` setting. So the same call on the same module runs the same
/// on any node. The compiler's engine adds what only a compiler reads, NaN canonicalisation among it.
pub fn engine_settings() -> Result<Config, LoadRefused> {
    let refused = |error: wasmtime::Error| LoadRefused::Engine(error.to_string());
    let mut settings = Config::new();
    settings
        .consume_fuel(true)
        .epoch_interruption(true)
        .wasm_relaxed_simd(false)
        .wasm_simd(false)
        .module_version(ModuleVersionStrategy::Custom(ENGINE_PIN.to_owned()))
        .map_err(refused)?
        .target(ENGINE_TARGET)
        .map_err(refused)?;
    Ok(settings)
}

/// The one engine and the one linker. What a module may import is the same for every app.
pub struct ModuleHost {
    engine: Engine,
    linker: Linker<CallState>,
}

impl ModuleHost {
    /// An engine that runs what admission compiled, and has no compiler to compile anything else (`no-serve`).
    pub fn new() -> Result<Self, LoadRefused> {
        let refused = |error: wasmtime::Error| LoadRefused::Engine(error.to_string());
        let engine = Engine::new(&engine_settings()?).map_err(refused)?;
        let mut linker = Linker::new(&engine);
        linker.root().func_wrap(DEBUG_MESSAGE, debug_message).map_err(refused)?;
        Ok(Self { engine, linker })
    }

    /// What a node's `main` ticks.
    pub fn deadline_clock(&self) -> DeadlineClock {
        DeadlineClock {
            engine: self.engine.clone(),
        }
    }

    /// A module ready to call, under what its app's bundle gives it and never past the ceilings, from what admission
    /// compiled, if that is exactly what `named` names, this engine can run it, and its contract's form may import what it
    /// does. A verdict's hash goes in `named`, so a node runs nothing no verdict named.
    pub fn load(
        &self,
        app: &App,
        contract: &ModuleContract,
        named: &Hash,
        artefact: &[u8],
    ) -> Result<LoadedModule, LoadRefused> {
        let read = load_what_was_named(&self.engine, named, artefact).map_err(|not_loaded| match not_loaded {
            NotLoaded::NotWhatWasNamed => LoadRefused::NotWhatWasNamed,
            NotLoaded::EngineRefused(why) => LoadRefused::WrongEngine(why),
        })?;
        imports::allowed(&self.engine, &contract.form, &read).map_err(LoadRefused::Import)?;
        let pre = self
            .linker
            .instantiate_pre(&read)
            .map_err(|error| LoadRefused::NotLinked(error.to_string()))?;
        Ok(LoadedModule {
            engine: self.engine.clone(),
            pre,
            limits: CallLimits::for_module(app, &contract.name),
            answer: contract.answer.clone(),
        })
    }
}

/// A compiled module and what it runs under. It holds no instance: a call makes its own.
pub struct LoadedModule {
    engine: Engine,
    pre: InstancePre<CallState>,
    limits: CallLimits,
    answer: Type,
}

impl LoadedModule {
    /// One call, in a new store and a new instance, both dropped when it ends.
    pub fn call(&self, inputs: &DeclaredInputs) -> CallReport {
        let Count(instructions) = self.limits.instructions;
        let state = CallState {
            held: Held {
                memory_allowed: self.limits.memory,
                memory: Bytes(0),
                table_elements: Count(0),
                over: false,
            },
            debug: DebugMessages::default(),
        };
        let mut store = Store::new(&self.engine, state);
        store.limiter(|state| &mut state.held);
        store.epoch_deadline_trap();
        store.set_epoch_deadline(deadline_in_ticks());
        store.set_hostcall_fuel(most_an_answer_holds());
        let ran = store
            .set_fuel(instructions)
            .map_err(|_| FailedCall::CouldNotCall)
            .and_then(|()| self.run(&mut store, inputs));
        let left = store.get_fuel().unwrap_or(0);
        let CallState { debug, .. } = store.into_data();
        CallReport {
            ended: ran,
            instructions: Count(instructions.saturating_sub(left)),
            debug,
        }
    }

    fn run(&self, store: &mut Store<CallState>, inputs: &DeclaredInputs) -> Result<Option<Value>, FailedCall> {
        let instance = self
            .pre
            .instantiate(&mut *store)
            .map_err(|error| failure(store, &error))?;
        let call = instance
            .get_func(&mut *store, THE_CALL)
            .ok_or(FailedCall::CouldNotCall)?;
        let input = values::to_val(inputs.value(), DepthLeft::of(RECURSION)).map_err(|_| FailedCall::CouldNotCall)?;
        let mut answer = [Val::Bool(false)];
        let before = store.get_fuel().map_err(|_| FailedCall::CouldNotCall)?;
        call.call(&mut *store, &[input], &mut answer).map_err(|error| {
            match (failure(store, &error), store.get_fuel().map(|left| left < before)) {
                // The engine refused what the module returned, once it had run.
                (FailedCall::CouldNotCall, Ok(true)) => FailedCall::AnswerDidNotDecode,
                (failed, _) => failed,
            }
        })?;
        let [answer] = &answer;
        values::answer_of(answer, &self.answer).map_err(|_| FailedCall::AnswerDidNotDecode)
    }
}

/// One module's artefact, as a verdict names it: the module, the hash of what admission compiled, and those bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NamedArtefact {
    pub module: Name,
    /// A hash's bytes, as a scenario or a verdict spells them.
    pub named: [u8; size_of::<Hash>()],
    pub bytes: Vec<u8>,
}

/// Why a node holds none of an app's modules: what it was given for this one is no use.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppModulesRefused {
    pub module: Name,
    pub why: LoadRefused,
}

/// Every module of one app a node runs, each loaded from what a verdict named, reached only through that app's handle. A
/// module the app's contracts declare with no artefact, or with one that does not load, leaves the app with none (C-15).
pub struct AppModules {
    /// The app's contracts as its bundle declares them, copied whole and never changed here (S-EVOLVE-08).
    contracts: Vec<ModuleContract>,
    loaded: BTreeMap<Name, LoadedModule>,
}

impl Scoped for AppModules {
    type Scope = AppScope;
}

impl AppModules {
    pub fn load(host: &ModuleHost, app: &App, artefacts: &[NamedArtefact]) -> Result<Self, AppModulesRefused> {
        let mut loaded = BTreeMap::new();
        for contract in &app.module_contracts {
            let refused = |why| AppModulesRefused {
                module: contract.name.clone(),
                why,
            };
            let artefact = artefacts.iter().find(|one| one.module == contract.name);
            let artefact = artefact.ok_or_else(|| refused(LoadRefused::NotWhatWasNamed))?;
            let module = host
                .load(app, contract, &Hash(artefact.named), &artefact.bytes)
                .map_err(refused)?;
            loaded.insert(contract.name.clone(), module);
        }
        Ok(Self {
            contracts: app.module_contracts.clone(),
            loaded,
        })
    }

    /// Whether this app declares no module.
    pub fn is_empty(&self) -> bool {
        self.loaded.is_empty()
    }

    /// One call of this module on what its asking commit stored, and what it ran. Its inputs are gathered here, so a call
    /// that can't start from them is refused by name and nothing runs (S-MODULE-04).
    pub fn run(&self, module: &Name, stored: &Value) -> (ModuleEnded, Count) {
        let contract = self.contracts.iter().find(|contract| contract.name == *module);
        let (Some(contract), Some(loaded)) = (contract, self.loaded.get(module)) else {
            return (ModuleEnded::Failed(FailedCall::CouldNotCall), Count(0));
        };
        let inputs = match DeclaredInputs::of_stored(contract, stored) {
            Ok(inputs) => inputs,
            Err(refused) => return (ModuleEnded::Refused(refused), Count(0)),
        };
        let report = loaded.call(&inputs);
        let ended = match report.ended {
            Ok(answer) => ModuleEnded::Answered(answer),
            Err(failed) => ModuleEnded::Failed(failed),
        };
        (ended, report.instructions)
    }
}

/// Which limit a failed call reached, or that it trapped.
fn failure(store: &Store<CallState>, error: &wasmtime::Error) -> FailedCall {
    if store.data().held.over {
        return FailedCall::OverMemory;
    }
    match error.downcast_ref::<Trap>() {
        Some(trap) if *trap == Trap::OutOfFuel => FailedCall::OutOfInstructions,
        Some(trap) if *trap == Trap::Interrupt => FailedCall::PastDeadline,
        Some(_) => FailedCall::Trapped,
        None => FailedCall::CouldNotCall,
    }
}

/// What an answer may bring into the host, whatever its bundle gives the module: the memory ceiling, in the engine's own
/// count of what it allocates here. That is 32 bytes a value, so a list of bools costs far more here than in the module,
/// and left to the engine's default one call could hold gigabytes of a node's memory for a few instructions.
fn most_an_answer_holds() -> usize {
    let Bytes(ceiling) = MODULE_CALL_MEMORY_CEILING.value();
    usize::try_from(ceiling).unwrap_or(usize::MAX)
}

/// The deadline as the ticks a node's `main` counts.
fn deadline_in_ticks() -> u64 {
    let (Milliseconds(deadline), Milliseconds(tick)) = (MODULE_CALL_DEADLINE.value(), MODULE_DEADLINE_TICK.value());
    deadline.checked_div(tick).unwrap_or(0)
}
