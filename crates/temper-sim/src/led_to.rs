//! What each request at a node's front led to, counted as each thing happens: the asks of a control actor its shell
//! sent for what a node has adopted, the marks its status waits left on a board, the asks their node's pointer turns
//! sent for those marks, and the take-ups that began while one of those asks was out. A look at a board between steps
//! would miss a mark left and taken off between two looks, and these miss none. Nothing the run does reads them, and
//! its trace holds nothing of them.

use std::collections::{BTreeMap, BTreeSet};

use temper_host::pointers::wanted_by_a_wait;
use temper_kernel::MakesMachine;
use temper_kernel::control::{CONTROL_ACTOR, ControlRequest};

use crate::Sim;

/// What one request at a node's front led to, or several together.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LedTo {
    /// The asks of a control actor its shell sent for what its node has adopted (`ControlRequest::Adopted`).
    pub shell_asks: usize,
    /// The marks its status waits put on their node's board (`wanted_by_a_wait`).
    pub marks: usize,
    /// The asks of a control actor (`ControlRequest::Pointer`) its node's turns sent for those marks.
    pub node_asks: usize,
    /// The take-ups of an actor that began (`Event::RestoreBegan`) while one of those asks of it was out.
    pub take_ups: usize,
}

impl LedTo {
    /// What both led to.
    #[must_use]
    pub const fn and(self, other: Self) -> Self {
        Self {
            shell_asks: self.shell_asks.saturating_add(other.shell_asks),
            marks: self.marks.saturating_add(other.marks),
            node_asks: self.node_asks.saturating_add(other.node_asks),
            take_ups: self.take_ups.saturating_add(other.take_ups),
        }
    }
}

/// The counts of every request at the nodes' fronts, by its caller's number there, and what they are followed by. A
/// mark is its caller's until its node's turn takes it off, and that node's next pointer ask of the app is then theirs, as
/// the turn sends one ask for every mark it took off.
#[derive(Debug, Default)]
pub(crate) struct Counts {
    led_to: BTreeMap<u64, LedTo>,
    /// Whose marks are on a board, by the node, its life and the mark's key.
    on_a_board: BTreeMap<(u64, u64, Vec<u8>), BTreeSet<u64>>,
    /// Whose marks a node's turn took off and has not asked for yet, by the node, its life and the control actor.
    to_ask: BTreeMap<(u64, u64, String), BTreeSet<u64>>,
    /// Whose each ask sent is, by its call.
    asks: BTreeMap<u64, BTreeSet<u64>>,
}

impl Counts {
    fn of(&mut self, caller: u64) -> &mut LedTo {
        self.led_to.entry(caller).or_default()
    }

    /// This caller's wait put this mark on the board of this node's life.
    pub(crate) fn marked(&mut self, (node, life): (u64, u64), key: &[u8], caller: u64) {
        self.on_a_board
            .entry((node, life, key.to_vec()))
            .or_default()
            .insert(caller);
        let so_far = self.of(caller);
        so_far.marks = so_far.marks.saturating_add(1);
    }

    /// A turn of this node's life took this row off its board.
    pub(crate) fn taken_off(&mut self, (node, life): (u64, u64), key: &[u8]) {
        let Some(callers) = self.on_a_board.remove(&(node, life, key.to_vec())) else {
            return;
        };
        let app = key.strip_prefix(wanted_by_a_wait("").0.as_slice());
        if let Some(app) = app.and_then(|app| std::str::from_utf8(app).ok()) {
            let control = format!("{app}{CONTROL_ACTOR}");
            self.to_ask.entry((node, life, control)).or_default().extend(callers);
        }
    }

    /// A turn of this node's life sends this actor an ask, under this call.
    pub(crate) fn asked_by_its_node(&mut self, (node, life): (u64, u64), actor: &str, call: u64) {
        let Some(callers) = self.to_ask.remove(&(node, life, actor.to_owned())) else {
            return;
        };
        for caller in &callers {
            let so_far = self.of(*caller);
            so_far.node_asks = so_far.node_asks.saturating_add(1);
        }
        self.asks.insert(call, callers);
    }

    /// A take-up of this actor began, with these asks out, each by its call and the actor it was sent to.
    pub(crate) fn taken_up(&mut self, actor: &str, out: &BTreeMap<u64, String>) {
        self.asks.retain(|call, _| out.contains_key(call));
        let mut callers = BTreeSet::new();
        for (call, whose) in &self.asks {
            if out.get(call).is_some_and(|asked| asked == actor) {
                callers.extend(whose.iter().copied());
            }
        }
        for caller in callers {
            let so_far = self.of(caller);
            so_far.take_ups = so_far.take_ups.saturating_add(1);
        }
    }
}

impl<M: MakesMachine> Sim<M> {
    /// This caller's shell sent this actor this ask, under this call.
    pub fn asked_by_a_shell(&mut self, caller: u64, call: u64, (actor, body): (&str, &[u8])) {
        if actor.ends_with(CONTROL_ACTOR) && matches!(ControlRequest::from_bytes(body), Ok(ControlRequest::Adopted)) {
            let so_far = self.led_to.of(caller);
            so_far.shell_asks = so_far.shell_asks.saturating_add(1);
            self.led_to.asks.entry(call).or_default().insert(caller);
        }
    }

    /// What this caller's request at a node's front has led to.
    #[must_use]
    pub fn led_to(&self, caller: u64) -> LedTo {
        self.led_to.led_to.get(&caller).copied().unwrap_or_default()
    }
}
