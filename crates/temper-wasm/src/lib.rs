//! The module host: it runs a compiled component (S-MODULE-05) inside its limits (S-MODULE-09), from what
//! [`DeclaredInputs`] holds and nothing else (S-MODULE-04), and only a component whose imports it can name
//! (S-MODULE-01). It holds no compiler, so what it runs is what admission compiled with `tools/module-compile`, loaded by
//! `temper-module-load` only if it is what a verdict named.
//!
//! Each call is a new store and a new instance, dropped when the call ends, so nothing survives from one call to the
//! next. Values cross only as the component's typed interface: `call: func(input: I) -> option<A>`, with `I` and `A`
//! what [`values`] makes of the contract's types. This crate decides nothing about what an answer means: the spec does
//! (S-MODULE-06), and a failed call is only a [`FailedCall`] for its caller to journal.
//!
//! A calling module's run (S-MODULE-11) is one instance too, on an engine of its own that can wait: its one egress function,
//! in [`egress`]'s form, hands each request to the [`ModuleEgress`] its runner gave it, and the instance waits, kept while that
//! call is in flight (S-MODULE-09), for the reply the run's journal holds. A run its runner is told not to go on is dropped
//! where it waits.

#![forbid(unsafe_code)]

pub mod egress;
pub mod imports;
pub mod values;

use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};

use temper_ir::hash::Hash;
use temper_ir::kinds::App;
use temper_ir::kinds::module::ModuleContract;
use temper_ir::kinds::module::ModuleForm;
use temper_ir::limits::{
    Bytes, Count, DepthLeft, MODULE_CALL_DEADLINE, MODULE_CALL_MEMORY_CEILING, MODULE_CALL_TABLE_CEILING,
    MODULE_DEADLINE_TICK, MODULE_DEBUG_BYTES_PER_CALL, MODULE_DEBUG_MESSAGE_BYTES, MODULE_DEBUG_MESSAGES_PER_CALL,
    Milliseconds, RECURSION,
};
use temper_ir::values::{Name, Type, Value};
pub use temper_kernel::module_call::FailedCall;
use temper_kernel::module_call::{CallLimits, DeclaredInputs, EgressReply, EgressRequest, ModuleEnded, RunStopped};
use temper_kernel::scope::{AppScope, InputError, RunningScope, Scoped, ScopedMap};
use temper_module_load::{NotLoaded, load_what_was_named};
use wasmtime::component::{InstancePre, Linker, Val, WasmList};
use wasmtime::{Config, Engine, ResourceLimiter, Store, StoreContextMut, Trap};

use crate::imports::{DEBUG_MESSAGE, EGRESS_CALL, ImportRefused};

/// What a component exports for the kernel to call.
pub const THE_CALL: &str = "call";

/// An egress call under way, which owns all it says, and comes to what the module is handed or to the run's stop.
pub type EgressAsked = Pin<Box<dyn Future<Output = Result<EgressReply, RunStopped>> + Send>>;

/// What a calling module's run calls the egress adapter through, given each call's place, its request and the instructions the run
/// has run so far, charged if the kernel ends the run there: the node-local runner that asks its actor through the seam to
/// journal each call's start, takes the rechecked reply as its go-ahead, sends it through the single egress adapter, and journals
/// its end, or hands back a reply the journal already holds (S-MODULE-11). A pure module never calls it.
pub type ModuleEgress = Box<dyn FnMut(u32, EgressRequest, Count) -> EgressAsked + Send>;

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
    /// Its imports passed, and this host has no function for one of them, as for a calling module's egress.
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
    /// A calling module's run's way to the egress adapter, which a pure module's call has none of.
    egress: Option<RunsEgress>,
}

/// What a calling module's run calls the egress adapter through, and how far it has got.
struct RunsEgress {
    /// The runner's egress.
    egress: ModuleEgress,
    /// The destinations its contract declares, by which its requests name one.
    destinations: Vec<Name>,
    /// The form of reply it was built against, which says how a reply too large to hand over reaches it.
    reply_form: egress::ReplyForm,
    /// The place of its next egress call.
    place: u32,
    /// The instructions it started with, from which what it has run so far is told.
    instructions: u64,
    /// Its runner was told it is not to go on.
    stopped: bool,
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

/// What the egress adapter's function comes to for the engine: its reply written, or the error that ends the run where it waits.
type EgressCallEnded = Result<(), wasmtime::Error>;

/// The egress adapter's one call function, a calling module's other import (S-MODULE-01): it hands the request to the run's egress and
/// waits for the reply, which is what the run's journal holds of that call. A run told not to go on ends here, and so does
/// a request its form can't say, which the form checked at load leaves none of. The deadline counts again from each reply,
/// since it stops what a module computes and not the time a destination takes.
fn egress_call<'a>(
    mut call: StoreContextMut<'a, CallState>,
    parameters: &'a [Val],
    results: &'a mut [Val],
) -> Box<dyn Future<Output = EgressCallEnded> + Send + 'a> {
    Box::new(async move {
        let left = call.get_fuel().unwrap_or(0);
        let Some(runs) = call.data_mut().egress.as_mut() else {
            return Err(wasmtime::Error::msg("a pure module has no egress"));
        };
        let request = match parameters {
            [request] => egress::request_of(request, &runs.destinations),
            _ => None,
        };
        let (Some(request), [reply]) = (request, results) else {
            runs.stopped = true;
            return Err(wasmtime::Error::msg("an egress call the run can't make"));
        };
        let place = runs.place;
        runs.place = place.saturating_add(1);
        let spent = Count(runs.instructions.saturating_sub(left));
        let asked = (runs.egress)(place, request, spent);
        match asked.await {
            Ok(heard) => *reply = egress::reply_to_val(&heard, runs.reply_form),
            Err(RunStopped) => {
                if let Some(runs) = call.data_mut().egress.as_mut() {
                    runs.stopped = true;
                }
                return Err(wasmtime::Error::msg("the run is not to go on"));
            }
        }
        call.set_epoch_deadline(deadline_in_ticks());
        Ok(())
    })
}

/// Tells the host's calls that time has passed. An elapsed-time stop for a node's outside work to drive from its node's
/// clock, every `MODULE_DEADLINE_TICK` (`temper_host::outside`), since this crate reads no clock: a served node's is the
/// host's, a simulated node's the run's.
#[derive(Clone)]
pub struct DeadlineClock {
    engine: Engine,
    calling: Engine,
}

impl DeadlineClock {
    pub fn tick(&self) {
        self.engine.increment_epoch();
        self.calling.increment_epoch();
    }
}

/// The settings both engines share, as the one crate the compiler links says them.
pub fn engine_settings() -> Result<Config, LoadRefused> {
    temper_module_engine::engine_settings().map_err(|refused| LoadRefused::Engine(refused.0))
}

/// The engines and their linkers, one for pure modules and one for calling modules. What a module may import is the same
/// for every app.
pub struct ModuleHost {
    engine: Engine,
    linker: Linker<CallState>,
    /// The engine a calling module's run waits on its egress calls under, which shares every setting a compiled module
    /// depends on with the other, and the linker that holds its egress.
    calling: Engine,
    calling_linker: Linker<CallState>,
}

impl ModuleHost {
    /// Engines that run what admission compiled, and have no compiler to compile anything else (`no-serve`).
    pub fn new() -> Result<Self, LoadRefused> {
        let refused = |error: wasmtime::Error| LoadRefused::Engine(error.to_string());
        let engine = Engine::new(&engine_settings()?).map_err(refused)?;
        let mut waits = engine_settings()?;
        waits.async_support(true);
        let calling = Engine::new(&waits).map_err(refused)?;
        Self::over(engine, calling)
    }

    /// Engines that tick by this clock, so a module loaded by this host stops at the same deadlines as one its first host
    /// loaded: for an app a node finds as it runs (DST findings 184).
    pub fn ticking_by(clock: &DeadlineClock) -> Result<Self, LoadRefused> {
        Self::over(clock.engine.clone(), clock.calling.clone())
    }

    /// The linkers over these two engines: what a module may import, the same for every app.
    fn over(engine: Engine, calling: Engine) -> Result<Self, LoadRefused> {
        let refused = |error: wasmtime::Error| LoadRefused::Engine(error.to_string());
        let mut linker = Linker::new(&engine);
        linker.root().func_wrap(DEBUG_MESSAGE, debug_message).map_err(refused)?;
        let mut calling_linker = Linker::new(&calling);
        calling_linker
            .root()
            .func_wrap(DEBUG_MESSAGE, debug_message)
            .map_err(refused)?;
        calling_linker
            .root()
            .func_new_async(EGRESS_CALL, egress_call)
            .map_err(refused)?;
        Ok(Self {
            engine,
            linker,
            calling,
            calling_linker,
        })
    }

    /// What a node's `main` ticks.
    pub fn deadline_clock(&self) -> DeadlineClock {
        DeadlineClock {
            engine: self.engine.clone(),
            calling: self.calling.clone(),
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
        let (engine, linker, destinations) = match &contract.form {
            ModuleForm::Pure | ModuleForm::Signing | ModuleForm::Verifying => (&self.engine, &self.linker, None),
            ModuleForm::Calling { destinations } => (&self.calling, &self.calling_linker, Some(destinations.clone())),
        };
        let read = load_what_was_named(engine, named, artefact).map_err(|not_loaded| match not_loaded {
            NotLoaded::NotWhatWasNamed => LoadRefused::NotWhatWasNamed,
            NotLoaded::EngineRefused(why) => LoadRefused::WrongEngine(why),
        })?;
        imports::allowed(engine, &contract.form, &read).map_err(LoadRefused::Import)?;
        let reply_form = match egress::egress_import(engine, &contract.form, &read) {
            egress::EgressImport::Of(form) => form,
            // It makes no egress call, so no reply is handed to it in any form.
            egress::EgressImport::None => egress::ReplyForm::WithTooLarge,
            egress::EgressImport::NotOfTheForm => {
                return Err(LoadRefused::NotLinked(format!(
                    "{EGRESS_CALL} does not match the declared destinations and reply type"
                )));
            }
        };
        let pre = linker
            .instantiate_pre(&read)
            .map_err(|error| LoadRefused::NotLinked(error.to_string()))?;
        Ok(LoadedModule {
            engine: engine.clone(),
            pre,
            limits: CallLimits::for_module(app, &contract.name),
            answer: contract.answer.clone(),
            destinations,
            reply_form,
        })
    }
}

/// A compiled module and what it runs under. It holds no instance: a call makes its own.
#[derive(Clone)]
pub struct LoadedModule {
    engine: Engine,
    pre: InstancePre<CallState>,
    limits: CallLimits,
    answer: Type,
    /// A calling module's destinations, which a pure module has none of.
    destinations: Option<Vec<Name>>,
    /// The form of the egress adapter's reply it was built against.
    reply_form: egress::ReplyForm,
}

impl LoadedModule {
    /// A store for one call or one run, under this module's limits, with the run's egress if it has one.
    fn store(&self, egress: Option<RunsEgress>) -> Store<CallState> {
        let state = CallState {
            held: Held {
                memory_allowed: self.limits.memory,
                memory: Bytes(0),
                table_elements: Count(0),
                over: false,
            },
            debug: DebugMessages::default(),
            egress,
        };
        let mut store = Store::new(&self.engine, state);
        store.limiter(|state| &mut state.held);
        store.epoch_deadline_trap();
        store.set_epoch_deadline(deadline_in_ticks());
        store.set_hostcall_fuel(most_an_answer_holds());
        store
    }

    /// One call, in a new store and a new instance, both dropped when it ends.
    pub fn call(&self, inputs: &DeclaredInputs) -> CallReport {
        let Count(instructions) = self.limits.instructions;
        let mut store = self.store(None);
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

    /// One run of a calling module, in a new store and a new instance, both dropped when it ends, kept while each of its
    /// egress calls is in flight. Its limits count from its first line, a replay's included (S-MODULE-09). A run its egress
    /// was told not to go on comes to no report: what it came to is what its journal says.
    pub async fn run_calling(&self, inputs: &DeclaredInputs, egress: ModuleEgress) -> Result<CallReport, RunStopped> {
        let Count(instructions) = self.limits.instructions;
        let runs = RunsEgress {
            egress,
            destinations: self.destinations.clone().unwrap_or_default(),
            reply_form: self.reply_form,
            place: 0,
            instructions,
            stopped: false,
        };
        let mut store = self.store(Some(runs));
        let ran = match store.set_fuel(instructions) {
            Ok(()) => self.run_waiting(&mut store, inputs).await,
            Err(_) => Err(FailedCall::CouldNotCall),
        };
        let left = store.get_fuel().unwrap_or(0);
        let CallState { debug, egress, .. } = store.into_data();
        if egress.is_none_or(|runs| runs.stopped) {
            return Err(RunStopped);
        }
        Ok(CallReport {
            ended: ran,
            instructions: Count(instructions.saturating_sub(left)),
            debug,
        })
    }

    async fn run_waiting(
        &self,
        store: &mut Store<CallState>,
        inputs: &DeclaredInputs,
    ) -> Result<Option<Value>, FailedCall> {
        let instance = self
            .pre
            .instantiate_async(&mut *store)
            .await
            .map_err(|error| failure(store, &error))?;
        let call = instance
            .get_func(&mut *store, THE_CALL)
            .ok_or(FailedCall::CouldNotCall)?;
        let input = values::to_val(inputs.value(), DepthLeft::of(RECURSION)).map_err(|_| FailedCall::CouldNotCall)?;
        let mut answer = [Val::Bool(false)];
        let before = store.get_fuel().map_err(|_| FailedCall::CouldNotCall)?;
        let called = call.call_async(&mut *store, &[input], &mut answer).await;
        called.map_err(
            |error| match (failure(store, &error), store.get_fuel().map(|left| left < before)) {
                (FailedCall::CouldNotCall, Ok(true)) => FailedCall::AnswerDidNotDecode,
                (failed, _) => failed,
            },
        )?;
        let [answer] = &answer;
        values::answer_of(answer, &self.answer).map_err(|_| FailedCall::AnswerDidNotDecode)
    }

    /// Whether this is a calling module's.
    pub const fn is_calling(&self) -> bool {
        self.destinations.is_some()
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
/// Its default is an app's that declares no module.
#[derive(Default)]
pub struct AppModules {
    /// The app's contracts as its bundle declares them, copied whole and never changed here (S-EVOLVE-08).
    contracts: Vec<ModuleContract>,
    loaded: BTreeMap<Name, LoadedModule>,
    /// The calls run of these modules here, each an instance its inputs started.
    calls: AtomicU64,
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
            calls: AtomicU64::new(0),
        })
    }

    /// How many calls of these modules have run here, each an instance its inputs started.
    pub fn calls(&self) -> u64 {
        self.calls.load(Ordering::Relaxed)
    }

    /// The app's module contracts, as its bundle declares them.
    pub fn contracts(&self) -> &[ModuleContract] {
        &self.contracts
    }

    /// Whether this app declares no module.
    pub fn is_empty(&self) -> bool {
        self.loaded.is_empty()
    }

    /// The signing module of this name, if the app declares one and it loaded.
    pub fn signer(&self, module: &Name) -> Option<Signer> {
        let contract = self
            .contracts
            .iter()
            .find(|contract| contract.name == *module && contract.form == ModuleForm::Signing)?;
        Some(Signer {
            contract: contract.clone(),
            loaded: self.loaded.get(module)?.clone(),
        })
    }

    /// The verifying module of this name, if the app declares one and it loaded.
    pub fn verifier(&self, module: &Name) -> Option<Verifier> {
        let contract = self
            .contracts
            .iter()
            .find(|contract| contract.name == *module && contract.form == ModuleForm::Verifying)?;
        Some(Verifier {
            contract: contract.clone(),
            loaded: self.loaded.get(module)?.clone(),
        })
    }

    /// One call of this module on what its asking commit stored, and what it ran. Its inputs are gathered here, so a call
    /// that can't start from them is refused by name and nothing runs (S-MODULE-04). A calling module's run calls the egress adapter
    /// through `egress`, and a pure module's call never does.
    pub async fn run(
        &self,
        module: &Name,
        stored: &Value,
        egress: ModuleEgress,
    ) -> Result<(ModuleEnded, Count), RunStopped> {
        let contract = self.contracts.iter().find(|contract| contract.name == *module);
        let (Some(contract), Some(loaded)) = (contract, self.loaded.get(module)) else {
            return Ok((ModuleEnded::Failed(FailedCall::CouldNotCall), Count(0)));
        };
        if matches!(contract.form, ModuleForm::Signing | ModuleForm::Verifying) {
            return Ok((ModuleEnded::Failed(FailedCall::CouldNotCall), Count(0)));
        }
        let inputs = match DeclaredInputs::of_stored(contract, stored) {
            Ok(inputs) => inputs,
            Err(refused) => return Ok((ModuleEnded::Refused(refused), Count(0))),
        };
        self.calls.fetch_add(1, Ordering::Relaxed);
        let report = if loaded.is_calling() {
            loaded.run_calling(&inputs, egress).await?
        } else {
            loaded.call(&inputs)
        };
        let ended = match report.ended {
            Ok(answer) => ModuleEnded::Answered(answer),
            Err(failed) => ModuleEnded::Failed(failed),
        };
        Ok((ended, report.instructions))
    }
}

/// A signing module of one app, loaded from what its verdict named, ready to sign its destination's calls at send time
/// (S-DOOR-10). The egress adapter alone calls it, and hands it the keys; nothing else here can.
#[derive(Clone)]
pub struct Signer {
    contract: ModuleContract,
    loaded: LoadedModule,
}

impl Signer {
    /// Its name, as its app's bundle declares it.
    pub fn module(&self) -> &Name {
        &self.contract.name
    }

    /// The hash of its source, as its contract names it: the one its destination's keys are granted under.
    pub fn source_hash(&self) -> &[u8] {
        &self.contract.source_hash
    }

    /// The request it makes of this input, from a new store and a new instance with memory no call had before, both
    /// dropped when it ends (S-DOOR-10). However it fails, by a trap, a limit, an input it can't take or no answer, it
    /// comes to none and nothing else: what it said and what it ran go nowhere, so a failure tells no one anything of
    /// the keys it was handed.
    pub fn sign(&self, input: &Value) -> Option<Value> {
        let inputs = DeclaredInputs::of_stored(&self.contract, input).ok()?;
        self.loaded.call(&inputs).ended.ok().flatten()
    }
}

/// A verifying module of one app, loaded from what its verdict named, ready to verify deliveries to an inbound route
/// (S-DOOR-05, decision 224). The inbound check alone calls it and hands it the route's keys; nothing else here can.
#[derive(Clone)]
pub struct Verifier {
    contract: ModuleContract,
    loaded: LoadedModule,
}

impl Verifier {
    /// Its name, as its app's bundle declares it.
    pub fn module(&self) -> &Name {
        &self.contract.name
    }

    /// The hash of its source, as its contract names it.
    pub fn source_hash(&self) -> &[u8] {
        &self.contract.source_hash
    }

    /// The verification answer it makes of this input, from a new store and a new instance with memory no call had
    /// before, both dropped when it ends (S-DOOR-05, decision 224). However it fails — trap, limit, bad input or no
    /// answer — it comes to `None` and nothing else: debug messages and fuel count go nowhere, so a failure tells no
    /// one anything of the keys it was handed.
    pub fn verify(&self, input: &Value) -> Option<Value> {
        let inputs = DeclaredInputs::of_stored(&self.contract, input).ok()?;
        self.loaded.call(&inputs).ended.ok().flatten()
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

/// A call of a module of this actor's own app (S-MODULE-04): the modules of the app the actor is of, its name read by the
/// scope parser (`mint_running`, which the caller makes), so a call reaches only its own app's modules, or none, and then fails
/// as a call that could not be made. A calling module's run calls the egress adapter through `egress` (S-MODULE-11). A node's program
/// and the simulator's node each call this.
pub async fn run_in_its_app(
    held: &ScopedMap<AppModules>,
    actor: Result<RunningScope, InputError>,
    module: &Name,
    stored: &Value,
    egress: ModuleEgress,
) -> Result<(ModuleEnded, Count), RunStopped> {
    let app = match actor {
        Ok(RunningScope::Actor(running)) => Some(running.app()),
        Ok(RunningScope::PlatformLog(_)) | Err(_) => None,
    };
    match app.and_then(|app| held.get(&app)) {
        Some(modules) => modules.run(module, stored, egress).await,
        None => Ok((ModuleEnded::Failed(FailedCall::CouldNotCall), Count(0))),
    }
}
