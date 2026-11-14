//! What a search costs, as B-04 counts it: bytes per explored state, read from the process's heap, and
//! executed instructions per generated state, beside Stateright's on the same protocol.

use std::alloc::{GlobalAlloc, Layout, System};
use std::fs::File;
use std::io::Read;
use std::os::fd::{FromRawFd, RawFd};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use stateright::{Checker, Model, Property};
use temper_check::explorer::report::{BudgetKind, Ending, RefusedSend, Report};
use temper_check::explorer::search::{Searched, Shortcut, search};
use temper_ir::limits::BYTES_PER_EXPLORED_STATE;
use temper_step::explore::{
    AppFacts, ExploreStep, FollowOn, Instance, PendingRow, RecordSlots, Renaming, RuleAt, RuleFacts, RuleKind, Taken,
};

use crate::compare::{Log, no_limits};
use crate::fixtures::registry::{
    ASK, ASKING, Asker, DENY, GRANT, HOLDING, IDLE, Move, NO_REPLY, RELEASE, Registry, State,
};
use crate::reference;

/// Counts what is on the heap, so that no report can understate it.
pub struct CountingAllocator;

static ON_THE_HEAP: AtomicUsize = AtomicUsize::new(0);
static HIGHEST: AtomicUsize = AtomicUsize::new(0);
/// A run that times a search by the clock turns the counting off, as what admission runs has none.
pub static NOT_COUNTING: AtomicBool = AtomicBool::new(false);

fn note_more(bytes: usize) {
    if NOT_COUNTING.load(Ordering::Relaxed) {
        return;
    }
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
        if !NOT_COUNTING.load(Ordering::Relaxed) {
            ON_THE_HEAP.fetch_sub(layout.size(), Ordering::Relaxed);
        }
        unsafe { System.dealloc(pointer, layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        note_more(layout.size());
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        if new_size >= layout.size() {
            note_more(new_size - layout.size());
        } else if !NOT_COUNTING.load(Ordering::Relaxed) {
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

/// A line of states, and then `fan` more after the last of them, all one level. A state from `refused_from`
/// on has `rows` journal-only sends its receiver refuses. A refused send leaves the state as it was, so it is
/// only ever a state seen again, and all it adds is the run the report keeps.
struct Refusals {
    line: u32,
    fan: u32,
    refused_from: u32,
    rows: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RefusalMove {
    Next(u32),
    Deliver(u32),
}

impl ExploreStep for Refusals {
    type State = u32;
    type Move = RefusalMove;
    type Value = i64;

    fn facts(&self) -> AppFacts<i64> {
        AppFacts {
            record_types: Vec::new(),
            messages: Vec::new(),
            actions: vec!["next".to_string(), "deliver".to_string()],
            action_inputs: Vec::new(),
            branches: Vec::new(),
            inputs: Vec::new(),
            rules: vec![RuleFacts {
                name: "holds".to_string(),
                kind: RuleKind::Safety,
                mentions: Vec::new(),
                compares: Vec::new(),
                at_least: 0,
            }],
        }
    }

    fn start(&self, _: &Instance<i64>) -> Vec<u32> {
        vec![0]
    }

    fn app_moves(&self, _: &Instance<i64>, state: &u32, moves: &mut Vec<RefusalMove>) {
        let last = self.line - 1;
        if *state < last {
            moves.push(RefusalMove::Next(state + 1));
        } else if *state == last {
            moves.extend((self.line..self.line + self.fan).map(RefusalMove::Next));
        }
    }

    fn pending(&self, _: &Instance<Self::Value>, state: &u32, rows: &mut Vec<PendingRow<RefusalMove>>) {
        if *state >= self.refused_from {
            rows.extend((0..self.rows).map(|row| PendingRow {
                follow_on: FollowOn::Timer,
                position: 0,
                held: false,
                journal_only: Some("a seat may be past taking this".to_string()),
                delivers: RefusalMove::Deliver(row),
            }));
        }
    }

    fn step(&self, state: &u32, one_move: &RefusalMove, taken: &mut Taken) -> Option<u32> {
        match one_move {
            RefusalMove::Next(next) => Some(*next),
            RefusalMove::Deliver(_) => {
                taken.refuse_send();
                Some(*state)
            }
        }
    }

    fn action_of(&self, one_move: &RefusalMove) -> usize {
        usize::from(matches!(one_move, RefusalMove::Deliver(_)))
    }

    fn rule_at(&self, _: usize, _: &u32) -> RuleAt {
        RuleAt::Holds
    }

    fn encode(&self, state: &u32, _: &Renaming, bytes: &mut Vec<u8>) {
        bytes.extend(state.to_le_bytes());
    }

    fn decode(&self, bytes: &[u8]) -> Option<u32> {
        Some(u32::from_le_bytes(bytes.try_into().ok()?))
    }

    fn rename_move(&self, one_move: &RefusalMove, _: &Renaming) -> RefusalMove {
        *one_move
    }
}

/// What the report's refused sends hold, each with its sentence, its start state and its moves.
fn held_by_the_runs(report: &Report<RefusalMove>) -> u64 {
    let held = report.refused_sends.iter().map(|send| {
        let sentence = send.journal_only.as_ref().map_or(0, String::len);
        let moves = send.run.moves.len() * size_of::<RefusalMove>();
        size_of::<RefusedSend<RefusalMove>>() + sentence + send.run.start.len() + moves
    });
    held.sum::<usize>() as u64
}

/// A refused send is a state seen again, which stores no state, but the report keeps its run. So the budget
/// has to count that, and by then the run has to exist in the count: the runs are built once the levels are
/// over, after the last time the budget is read.
pub fn a_refused_send_spends_what_it_keeps(log: &mut Log) {
    let instance = Instance {
        records: Vec::new(),
        inputs: Vec::new(),
    };
    let run = |fixture: Refusals| heap_during(|| search(&fixture, &instance, Some(0), Shortcut::None, &no_limits()));
    let on_a_line = |line: u32, rows: u32| Refusals {
        line,
        fan: 0,
        refused_from: 0,
        rows,
    };
    let (plain, _) = run(on_a_line(200, 0));
    let (refused, heap) = run(on_a_line(200, 4));
    let (plain, refused) = (plain.report, refused.report);
    let held = held_by_the_runs(&refused);
    log.check(
        plain.ending == Ending::Exhausted
            && refused.ending == Ending::Exhausted
            && plain.states == refused.states
            && refused.stored_bytes >= plain.stored_bytes + held
            && refused.stored_bytes <= heap,
        format!(
            "the same {} states with {} refused sends: the budget's count goes from {} to {}, at least the {held} their \
             runs hold, and no more than the heap's {heap}",
            refused.states,
            refused.refused_sends.len(),
            plain.stored_bytes,
            refused.stored_bytes
        ),
    );
    let limit = BYTES_PER_EXPLORED_STATE.value().0;
    let one_wide_level = Refusals {
        line: 500,
        fan: 200,
        refused_from: 500,
        rows: 100,
    };
    for (what, fixture) in [("a long line", on_a_line(2_000, 4)), ("one wide level", one_wide_level)] {
        let (searched, heap) = run(fixture);
        let stored = u64::from(searched.store.len()).max(1);
        log.check(
            searched.report.out_of_budget() == Some(BudgetKind::BytesPerState)
                && heap / stored < HEAP_OVER_THE_COUNT * limit,
            format!(
                "{what}, its sends refused: {}, with {stored} states stored and {} refused sends kept: {} bytes of heap \
                 per state stored, and {} by the budget, whose limit is {limit}",
                searched.report.ending_line(),
                searched.report.refused_sends.len(),
                heap / stored,
                searched.report.stored_bytes / stored
            ),
        );
    }
}

/// The budget counts what a list holds, and the heap has what the list reserved besides.
const HEAP_OVER_THE_COUNT: u64 = 2;

/// Which state the large start is. A line never gets this far.
const LARGE_START: u32 = u32::MAX;

/// A small start state with a line of small states after it, and, unless `large` is 0, a start state of `large`
/// bytes that leads nowhere. Each state of the line has `line_rows` journal-only sends its receiver refuses, and
/// the large start has `large_rows`. A state is which it is, and how many bytes of padding it has.
struct TwoStarts {
    line: u32,
    line_rows: u32,
    large: usize,
    large_rows: u32,
}

impl ExploreStep for TwoStarts {
    type State = (u32, usize);
    type Move = RefusalMove;
    type Value = i64;

    fn facts(&self) -> AppFacts<i64> {
        Refusals {
            line: 1,
            fan: 0,
            refused_from: 0,
            rows: 0,
        }
        .facts()
    }

    fn start(&self, _: &Instance<i64>) -> Vec<(u32, usize)> {
        let large = (self.large > 0).then_some((LARGE_START, self.large));
        std::iter::once((0, 0)).chain(large).collect()
    }

    fn app_moves(&self, _: &Instance<i64>, state: &(u32, usize), moves: &mut Vec<RefusalMove>) {
        if state.0 != LARGE_START && state.0 + 1 < self.line {
            moves.push(RefusalMove::Next(state.0 + 1));
        }
    }

    fn pending(&self, _: &Instance<Self::Value>, state: &(u32, usize), rows: &mut Vec<PendingRow<RefusalMove>>) {
        let count = if state.0 == LARGE_START {
            self.large_rows
        } else {
            self.line_rows
        };
        rows.extend((0..count).map(|row| PendingRow {
            follow_on: FollowOn::Timer,
            position: 0,
            held: false,
            journal_only: Some("a seat may be past taking this".to_string()),
            delivers: RefusalMove::Deliver(row),
        }));
    }

    fn step(&self, state: &(u32, usize), one_move: &RefusalMove, taken: &mut Taken) -> Option<(u32, usize)> {
        match one_move {
            RefusalMove::Next(next) => Some((*next, 0)),
            RefusalMove::Deliver(_) => {
                taken.refuse_send();
                Some(*state)
            }
        }
    }

    fn action_of(&self, one_move: &RefusalMove) -> usize {
        usize::from(matches!(one_move, RefusalMove::Deliver(_)))
    }

    fn rule_at(&self, _: usize, _: &(u32, usize)) -> RuleAt {
        RuleAt::Holds
    }

    fn encode(&self, state: &(u32, usize), _: &Renaming, bytes: &mut Vec<u8>) {
        bytes.extend(state.0.to_le_bytes());
        bytes.resize(bytes.len() + state.1, 0);
    }

    fn decode(&self, bytes: &[u8]) -> Option<(u32, usize)> {
        let (which, padding) = bytes.split_first_chunk::<4>()?;
        Some((u32::from_le_bytes(*which), padding.len()))
    }

    fn rename_move(&self, one_move: &RefusalMove, _: &Renaming) -> RefusalMove {
        *one_move
    }
}

/// A run holds the start state it begins from and no other, so that is the start a refused send spends. A start
/// state no run holds adds nothing to what the refused sends count, so being large can't stop a search. One the
/// runs do hold counts for each of them, and stops a search with no room for them.
pub fn a_refused_send_spends_only_the_start_it_keeps(log: &mut Log) {
    let instance = Instance {
        records: Vec::new(),
        inputs: Vec::new(),
    };
    let run = |fixture: TwoStarts| heap_during(|| search(&fixture, &instance, Some(0), Shortcut::None, &no_limits()));
    let sends_count = |searched: &Searched<RefusalMove>| searched.report.stored_bytes - searched.store.stored_bytes();
    let a_line_beside = |large: usize| TwoStarts {
        line: 1_000,
        line_rows: 1,
        large,
        large_rows: 0,
    };
    let (alone, _) = run(a_line_beside(0));
    let (beside, heap) = run(a_line_beside(20_000));
    log.check(
        alone.report.ending == Ending::Exhausted
            && beside.report.ending == Ending::Exhausted
            && beside.report.states == alone.report.states + 1
            && beside.report.refused_sends.len() == alone.report.refused_sends.len()
            && sends_count(&beside) == sends_count(&alone)
            && beside.report.stored_bytes <= heap,
        format!(
            "a line with one refused send a state, beside a start of 20,000 bytes no run holds: {}, with its refused sends \
             counting {} bytes, and {} and {} alone; {} by the budget, and no more than the heap's {heap}",
            beside.report.ending_line(),
            sends_count(&beside),
            alone.report.ending_line(),
            sends_count(&alone),
            beside.report.stored_bytes,
        ),
    );
    let (both, heap) = run(TwoStarts {
        line: 200,
        line_rows: 1,
        large: 3_000,
        large_rows: 2,
    });
    let held = held_by_the_runs(&both.report);
    log.check(
        both.report.ending == Ending::Exhausted
            && both.report.refused_sends.len() == 202
            && sends_count(&both) >= held
            && both.report.stored_bytes <= heap,
        format!(
            "runs from both starts, {} of them: {}, with its refused sends counting {}, at least the {held} their runs \
             hold, and {} by the budget, no more than the heap's {heap}",
            both.report.refused_sends.len(),
            both.report.ending_line(),
            sends_count(&both),
            both.report.stored_bytes,
        ),
    );
    let (no_room, _) = run(TwoStarts {
        line: 1,
        line_rows: 0,
        large: 20_000,
        large_rows: 2,
    });
    log.check(
        no_room.report.out_of_budget() == Some(BudgetKind::BytesPerState),
        format!(
            "two runs that each hold a start of 20,000 bytes, in a search of two states: {}, with {} kept",
            no_room.report.ending_line(),
            no_room.report.refused_sends.len(),
        ),
    );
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
pub fn instruction_counter() -> std::io::Result<File> {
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
pub fn instructions_during<T>(work: impl FnOnce() -> T) -> Result<(T, u64), String> {
    let mut counter = instruction_counter().map_err(|e| format!("perf_event_open: {e}"))?;
    let result = work();
    let mut count = [0; 8];
    counter
        .read_exact(&mut count)
        .map_err(|e| format!("reading the instruction count: {e}"))?;
    Ok((result, u64::from_ne_bytes(count)))
}

/// B-04's measure, in the checks: the explorer must beat Stateright on the same protocol, and both must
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
        "shown, and it judges nothing: Stateright on the registry written by hand for it, with no step function: {} \
         instructions per generated state, {written_states} states",
        per_generated(written, written_generated as u64),
    );
    Ok(())
}

/// One side of that measure and nothing else, as a process of its own, for a tool outside it to count: it prints how
/// many states each side generated and reached.
pub fn one_side_of_the_count(side: &str) -> Result<(), String> {
    let instance = count_instance();
    let (generated, states) = match side {
        "ours" => {
            let report = search(&Registry, &instance, None, Shortcut::None, &no_limits()).report;
            (report.generated, report.states)
        }
        "stateright" => {
            let (generated, states) = reference::run_only(Registry, &instance);
            (generated as u64, states as u64)
        }
        // What a process costs that does neither, as the counter here sees all of a process.
        "neither" => (0, 0),
        other => return Err(format!("no side of the count called {other}")),
    };
    println!("{generated} {states}");
    Ok(())
}

/// Is there a valgrind to count with, where there is no hardware counter?
pub fn has_valgrind() -> bool {
    Command::new("valgrind")
        .arg("--version")
        .output()
        .is_ok_and(|ran| ran.status.success())
}

/// What one side executes under valgrind, read as it reads a program: its count is of instructions it decodes, one by
/// one, so that it needs no hardware, and with no cache to model it takes seconds.
fn counted_by_valgrind(side: &str, scratch: &str) -> Result<(u64, u64, u64), String> {
    let program = std::env::current_exe().map_err(|e| format!("this program: {e}"))?;
    let said = format!("{scratch}/valgrind-{side}.log");
    let ran = Command::new("valgrind")
        .args(["--tool=cachegrind", "--cache-sim=no", "--cachegrind-out-file=/dev/null"])
        .arg(format!("--log-file={said}"))
        .arg(&program)
        .args(["one-side-of-the-count", side])
        .output()
        .map_err(|e| format!("valgrind: {e}"))?;
    if !ran.status.success() {
        return Err(format!("valgrind on {side}: {}", String::from_utf8_lossy(&ran.stderr)));
    }
    let printed = String::from_utf8_lossy(&ran.stdout).into_owned();
    let mut numbers = printed.split_whitespace().map(str::parse::<u64>);
    let (Some(Ok(generated)), Some(Ok(states))) = (numbers.next(), numbers.next()) else {
        return Err(format!("{side} printed {printed}"));
    };
    let log = std::fs::read_to_string(&said).map_err(|e| format!("{said}: {e}"))?;
    let refs = log.lines().find_map(|line| {
        line.split_once("I refs:")
            .map(|(_, count)| count.trim().replace(',', ""))
    });
    let instructions = refs
        .and_then(|count| count.parse().ok())
        .ok_or_else(|| format!("{said} says no count"))?;
    Ok((instructions, generated, states))
}

/// The same measure where only valgrind can count: each side in its own process, past what a process costs that does
/// neither. It reads the registry's 4,203 and 5,486 where the laptop's counter reads 4,213 and 5,462, and the same on every
/// run, as `docs/VERIFICATION-BAR.md` says.
pub fn compare_by_valgrind(scratch: &str, log: &mut Log) -> Result<(), String> {
    let (nothing, ..) = counted_by_valgrind("neither", scratch)?;
    let (ours, our_generated, our_states) = counted_by_valgrind("ours", scratch)?;
    let (theirs, their_generated, their_states) = counted_by_valgrind("stateright", scratch)?;
    let per_generated = |instructions: u64, generated: u64| instructions.saturating_sub(nothing) / generated.max(1);
    let (our_rate, their_rate) = (
        per_generated(ours, our_generated),
        per_generated(theirs, their_generated),
    );
    log.check(
        our_states == their_states,
        format!(
            "the registry with {RECORDS_FOR_THE_COUNT} records: the explorer and Stateright reach {our_states} and {their_states} states"
        ),
    );
    log.check(
        our_rate < their_rate,
        format!(
            "by valgrind, the explorer's {our_rate} instructions per generated state, on {our_generated}, beat Stateright's {their_rate}, on {their_generated}"
        ),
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
