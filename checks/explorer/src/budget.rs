//! What a search costs, as B-04 counts it: bytes per explored state, read from the real heap, and
//! executed instructions per generated state, beside Stateright's on the same protocol.

use std::alloc::{GlobalAlloc, Layout, System};
use std::fs::File;
use std::io::Read;
use std::os::fd::{FromRawFd, RawFd};
use std::sync::atomic::{AtomicUsize, Ordering};

use stateright::{Checker, Model, Property};
use temper_check::explorer::report::Ending;
use temper_check::explorer::search::{Shortcut, search};
use temper_step::explore::{Instance, RecordSlots};

use crate::compare::{Log, no_limits};
use crate::fixtures::registry::{
    ASK, ASKING, Asker, DENY, GRANT, HOLDING, IDLE, Move, NO_REPLY, RELEASE, Registry, State,
};
use crate::reference;

/// Counts what is on the heap, so that no report can understate it.
pub struct CountingAllocator;

static ON_THE_HEAP: AtomicUsize = AtomicUsize::new(0);
static HIGHEST: AtomicUsize = AtomicUsize::new(0);

fn note_more(bytes: usize) {
    let now = ON_THE_HEAP.fetch_add(bytes, Ordering::Relaxed) + bytes;
    HIGHEST.fetch_max(now, Ordering::Relaxed);
}

// SAFETY: every call goes straight to the system allocator with the arguments it was given.
unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        note_more(layout.size());
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        ON_THE_HEAP.fetch_sub(layout.size(), Ordering::Relaxed);
        unsafe { System.dealloc(pointer, layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        note_more(layout.size());
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        if new_size >= layout.size() {
            note_more(new_size - layout.size());
        } else {
            ON_THE_HEAP.fetch_sub(layout.size() - new_size, Ordering::Relaxed);
        }
        unsafe { System.realloc(pointer, layout, new_size) }
    }
}

/// What `work` adds to the heap at its highest, with what it returns still held.
pub fn heap_during<T>(work: impl FnOnce() -> T) -> (T, u64) {
    let before = ON_THE_HEAP.load(Ordering::Relaxed);
    HIGHEST.store(before, Ordering::Relaxed);
    let result = work();
    let highest = HIGHEST.load(Ordering::Relaxed);
    (result, highest.saturating_sub(before) as u64)
}

/// The protocol both are counted on: the registry with more records than a rule asks for, so that
/// start-up is lost in the search.
const RECORDS_FOR_THE_COUNT: usize = 8;

fn count_instance() -> Instance<i64> {
    Instance {
        records: vec![RecordSlots {
            record_type: 0,
            first_slot: 0,
            count: RECORDS_FOR_THE_COUNT,
        }],
        inputs: Vec::new(),
    }
}

/// The cap v1 ran under, which a report must never stop at without saying so (S-VERIFY-04).
const V1_CAP: u64 = 4096;

/// A silent cap shows only on a search past it, and this is the one that goes past v1's. So it runs on
/// every machine, counter or none: the search ends by itself on the states Stateright reaches.
pub fn no_search_stops_at_a_silent_cap(log: &mut Log) {
    let instance = count_instance();
    let report = search(&Registry, &instance, None, Shortcut::None, &no_limits()).report;
    let (_, their_states) = reference::run_only(Registry, &instance);
    log.check(
        report.ending == Ending::Exhausted && report.states == their_states as u64 && report.states > V1_CAP,
        format!(
            "the registry with {RECORDS_FOR_THE_COUNT} records, past v1's cap of {V1_CAP}: the explorer ends with {} \
             states, {:?}, and Stateright reaches {their_states}",
            report.states, report.ending
        ),
    );
}

/// What `perf_event_open` takes, in the size kernels have known since Linux 4.8.
#[repr(C)]
#[derive(Default)]
struct PerfEventAttr {
    kind: u32,
    size: u32,
    config: u64,
    sample_period: u64,
    sample_type: u64,
    read_format: u64,
    flags: u64,
    wakeup_events: u32,
    bp_type: u32,
    config1: u64,
    config2: u64,
    branch_sample_type: u64,
    sample_regs_user: u64,
    sample_stack_user: u32,
    clockid: i32,
    sample_regs_intr: u64,
    aux_watermark: u32,
    sample_max_stack: u16,
    reserved: u16,
}

const PERF_EVENT_OPEN: i64 = 298;
const HARDWARE: u32 = 0;
const INSTRUCTIONS: u64 = 1;
/// Follow threads this one starts, and leave out the kernel and the hypervisor.
const INHERIT_USER_ONLY: u64 = (1 << 1) | (1 << 5) | (1 << 6);

unsafe extern "C" {
    fn syscall(number: i64, ...) -> i64;
}

/// What the kernel answers when this machine has no such counter, as on a VM: `ENOENT`, `ENODEV` and
/// `EOPNOTSUPP`. Being refused the counter, by `perf_event_paranoid` say, is another matter.
const NO_SUCH_COUNTER: [i32; 3] = [2, 19, 95];

/// Whether this machine can count instructions at all.
pub fn has_instruction_counter() -> Result<bool, String> {
    match instruction_counter() {
        Ok(_) => Ok(true),
        Err(e) if e.raw_os_error().is_some_and(|code| NO_SUCH_COUNTER.contains(&code)) => Ok(false),
        Err(e) => Err(format!("perf_event_open: {e}")),
    }
}

/// A counter of the instructions this process executes from here on in user code, its threads included.
fn instruction_counter() -> std::io::Result<File> {
    let attr = PerfEventAttr {
        kind: HARDWARE,
        size: size_of::<PerfEventAttr>() as u32,
        config: INSTRUCTIONS,
        flags: INHERIT_USER_ONLY,
        ..Default::default()
    };
    let this_process: i64 = 0;
    let any_cpu: i64 = -1;
    let no_group: i64 = -1;
    let no_flags: u64 = 0;
    // SAFETY: the kernel reads the attribute, whose size it is told, during the call and keeps nothing.
    let fd = unsafe {
        syscall(
            PERF_EVENT_OPEN,
            &attr as *const PerfEventAttr,
            this_process,
            any_cpu,
            no_group,
            no_flags,
        )
    };
    if fd < 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: the kernel just gave this descriptor to this process, and nothing else holds it.
    Ok(unsafe { File::from_raw_fd(fd as RawFd) })
}

/// The instructions `work` executes in user code, its threads included.
fn instructions_during<T>(work: impl FnOnce() -> T) -> Result<(T, u64), String> {
    let mut counter = instruction_counter().map_err(|e| format!("perf_event_open: {e}"))?;
    let result = work();
    let mut count = [0; 8];
    counter
        .read_exact(&mut count)
        .map_err(|e| format!("reading the instruction count: {e}"))?;
    Ok((result, u64::from_ne_bytes(count)))
}

/// B-04's measure, on the gate: the explorer must beat Stateright on the same protocol, and both must
/// reach the same states, so neither gets there by doing less.
pub fn compare_instructions(log: &mut Log) -> Result<(), String> {
    let instance = count_instance();
    let (report, ours) =
        instructions_during(|| search(&Registry, &instance, None, Shortcut::None, &no_limits()).report)?;
    let ((their_generated, their_states), theirs) = instructions_during(|| reference::run_only(Registry, &instance))?;
    let per_generated = |instructions: u64, generated: u64| instructions / generated.max(1);
    let (our_rate, their_rate) = (
        per_generated(ours, report.generated),
        per_generated(theirs, their_generated as u64),
    );
    log.check(
        report.states == their_states as u64,
        format!(
            "the registry with {RECORDS_FOR_THE_COUNT} records: the explorer and Stateright reach {} and {their_states} states",
            report.states
        ),
    );
    log.check(
        our_rate < their_rate,
        format!(
            "the explorer's {our_rate} instructions per generated state, on {}, beat Stateright's {their_rate}, on {their_generated}",
            report.generated
        ),
    );
    let ((written_generated, written_states), written) = instructions_during(hand_written_registry)?;
    println!(
        "shown, and it gates nothing: Stateright on the registry written by hand for it, with no step function: {} \
         instructions per generated state, {written_states} states",
        per_generated(written, written_generated as u64),
    );
    Ok(())
}

/// The registry as a model written for Stateright alone. It is the number SPEC has us show beside the
/// comparison, and nothing depends on it.
struct RegistryModel;

impl Model for RegistryModel {
    type State = State;
    type Action = Move;

    fn init_states(&self) -> Vec<State> {
        let asker = Asker {
            status: IDLE,
            to_registry: Vec::new(),
            reply: NO_REPLY,
        };
        vec![State {
            askers: vec![asker; RECORDS_FOR_THE_COUNT],
            holder: None,
        }]
    }

    fn actions(&self, state: &State, actions: &mut Vec<Move>) {
        for (slot, asker) in state.askers.iter().enumerate() {
            match asker.status {
                IDLE => actions.push(Move::Ask(slot)),
                HOLDING => actions.push(Move::Drop(slot)),
                _ => {}
            }
            if !asker.to_registry.is_empty() {
                actions.push(Move::Deliver { slot, position: 0 });
            }
            if asker.reply != NO_REPLY {
                actions.push(Move::Reply(slot));
            }
        }
    }

    fn next_state(&self, state: &State, action: Move) -> Option<State> {
        let mut next = state.clone();
        match action {
            Move::Ask(slot) => {
                next.askers[slot].status = ASKING;
                next.askers[slot].to_registry.push(ASK);
            }
            Move::Drop(slot) => {
                next.askers[slot].status = IDLE;
                next.askers[slot].to_registry.push(RELEASE);
            }
            Move::Deliver { slot, position } => {
                if next.askers[slot].to_registry.remove(position) == ASK {
                    next.askers[slot].reply = if next.holder.is_none() { GRANT } else { DENY };
                    next.holder = next.holder.or(Some(slot));
                } else if next.holder == Some(slot) {
                    next.holder = None;
                }
            }
            Move::Reply(slot) => {
                let granted = next.askers[slot].reply == GRANT;
                next.askers[slot].status = if granted { HOLDING } else { IDLE };
                next.askers[slot].reply = NO_REPLY;
            }
        }
        Some(next)
    }

    // Stateright stops once it has nothing left to look for, so it is given a rule that always holds.
    fn properties(&self) -> Vec<Property<Self>> {
        vec![Property::always("every state", |_, _| true)]
    }
}

fn hand_written_registry() -> (usize, usize) {
    let checker = RegistryModel.checker().threads(1).spawn_bfs().join();
    (checker.state_count(), checker.unique_state_count())
}
