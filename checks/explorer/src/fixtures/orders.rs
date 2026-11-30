//! An order is paid, which queues its shipping as an intent. The shipping is a later move of its own, so
//! a state where an order is paid and not yet shipped must be explored (S-WORK-12).

use super::{Known, Reader, Twin, boolean, sequence, text};
use temper_step::explore::{
    AppFacts, ExploreStep, FollowOn, InputFacts, Instance, PendingRow, Renaming, RuleAt, RuleFacts, RuleKind, Taken,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Order {
    pub status: u8,
    pub ship_queued: bool,
}

pub const NEW: u8 = 0;
pub const CANCELLED: u8 = 1;
pub const PAID: u8 = 2;
pub const SHIPPED: u8 = 3;
/// No action leads here, so `refund` is never enabled.
pub const RETURNED: u8 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Move {
    Pay(usize),
    Cancel(usize),
    Refund(usize),
    Ship(usize),
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Orders;

impl ExploreStep for Orders {
    type State = Vec<Order>;
    type Move = Move;
    type Value = i64;

    fn facts(&self) -> AppFacts<i64> {
        let names = |list: &[&str]| list.iter().map(|name| name.to_string()).collect();
        let rule = |name: &str| RuleFacts {
            name: name.to_string(),
            kind: RuleKind::Safety,
            mentions: vec![0],
            compares: vec![],
            at_least: 0,
        };
        AppFacts {
            record_types: names(&["Order"]),
            messages: Vec::new(),
            action_inputs: Vec::new(),
            actions: names(&["pay", "cancel", "refund", "ship"]),
            branches: names(&[
                "pay",
                "pay_refused",
                "cancel",
                "cancel_refused",
                "refund",
                "refund_refused",
                "ship",
                "ship_not_paid",
            ]),
            inputs: Vec::<InputFacts<i64>>::new(),
            rules: vec![rule("no_order_sits_paid"), rule("queued_only_when_paid")],
        }
    }

    fn start(&self, instance: &Instance<i64>) -> Vec<Vec<Order>> {
        let order = Order {
            status: NEW,
            ship_queued: false,
        };
        vec![vec![order; instance.slot_count()]]
    }

    fn app_moves(&self, instance: &Instance<i64>, _: &Vec<Order>, moves: &mut Vec<Move>) {
        for slot in instance.slots_of(0) {
            moves.extend([Move::Pay(slot), Move::Cancel(slot), Move::Refund(slot)]);
        }
    }

    fn pending(&self, _: &Instance<Self::Value>, state: &Vec<Order>, rows: &mut Vec<PendingRow<Move>>) {
        for (slot, order) in state.iter().enumerate().filter(|(_, order)| order.ship_queued) {
            let _ = order;
            let actor = slot as u64;
            rows.push(PendingRow {
                follow_on: FollowOn::Queued { from: actor, to: actor },
                position: 0,
                held: false,
                journal_only: None,
                delivers: Move::Ship(slot),
            });
        }
    }

    fn step(&self, state: &Vec<Order>, one_move: &Move, taken: &mut Taken) -> Option<Vec<Order>> {
        let mut next = state.clone();
        match *one_move {
            Move::Pay(slot) => {
                let order = next.get_mut(slot)?;
                if order.status != NEW {
                    taken.mark(1);
                    return None;
                }
                taken.mark(0);
                order.status = PAID;
                order.ship_queued = true;
            }
            Move::Cancel(slot) => {
                let order = next.get_mut(slot)?;
                if order.status != NEW {
                    taken.mark(3);
                    return None;
                }
                taken.mark(2);
                order.status = CANCELLED;
            }
            Move::Refund(slot) => {
                let order = next.get_mut(slot)?;
                if order.status != RETURNED {
                    taken.mark(5);
                    return None;
                }
                taken.mark(4);
                order.status = CANCELLED;
            }
            Move::Ship(slot) => {
                let order = next.get_mut(slot)?;
                order.ship_queued = false;
                if order.status == PAID {
                    taken.mark(6);
                    order.status = SHIPPED;
                } else {
                    taken.mark(7);
                }
            }
        }
        Some(next)
    }

    fn action_of(&self, one_move: &Move) -> usize {
        match one_move {
            Move::Pay(_) => 0,
            Move::Cancel(_) => 1,
            Move::Refund(_) => 2,
            Move::Ship(_) => 3,
        }
    }

    fn rule_at(&self, rule: usize, state: &Vec<Order>) -> RuleAt {
        let holds = match rule {
            0 => state.iter().all(|order| order.status != PAID),
            _ => state.iter().all(|order| !order.ship_queued || order.status == PAID),
        };
        if holds { RuleAt::Holds } else { RuleAt::Broken }
    }

    fn encode(&self, state: &Vec<Order>, renaming: &Renaming, bytes: &mut Vec<u8>) {
        for slot in 0..state.len() {
            if let Some(order) = state.get(renaming.from(slot)) {
                bytes.extend([order.status, u8::from(order.ship_queued)]);
            }
        }
    }

    fn decode(&self, bytes: &[u8]) -> Option<Vec<Order>> {
        let mut reader = Reader(bytes);
        let mut state = Vec::new();
        while !reader.is_done() {
            state.push(Order {
                status: reader.byte()?,
                ship_queued: reader.flag()?,
            });
        }
        Some(state)
    }

    fn rename_move(&self, one_move: &Move, renaming: &Renaming) -> Move {
        match *one_move {
            Move::Pay(slot) => Move::Pay(renaming.to(slot)),
            Move::Cancel(slot) => Move::Cancel(renaming.to(slot)),
            Move::Refund(slot) => Move::Refund(renaming.to(slot)),
            Move::Ship(slot) => Move::Ship(renaming.to(slot)),
        }
    }
}

impl Twin for Orders {
    const MODULE: &'static str = "orders";

    fn constants(&self, instance: &Instance<i64>) -> Vec<String> {
        vec![format!("RecordCount = {}", instance.slot_count())]
    }

    fn tla_state(&self, state: &Vec<Order>) -> Vec<String> {
        let status = |order: &Order| match order.status {
            NEW => "new",
            CANCELLED => "cancelled",
            PAID => "paid",
            SHIPPED => "shipped",
            _ => "returned",
        };
        vec![
            format!("status={}", sequence(state.iter().map(|order| text(status(order))))),
            format!(
                "ship_queued={}",
                sequence(state.iter().map(|order| boolean(order.ship_queued)))
            ),
        ]
    }

    fn known(&self) -> Vec<(&'static str, Known)> {
        vec![
            ("no_order_sits_paid", Known::FalseAt(1)),
            ("queued_only_when_paid", Known::Holds),
        ]
    }
}
