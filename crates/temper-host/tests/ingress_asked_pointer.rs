//! A pointer a node's authorizer asked an app's control actor for is adopted by the node's next turn at its pointers, so the
//! authorizer asks for it once in a node's life, not on each read of an actor with no files (PR #544 Wave 1B, Audit 3 H5:
//! the authorizer fetched the durable pointer and threw it away).
//!
//! This drives the node's real turns (`PointerTurns`, through `FactsOf`) over a node that holds no actor, with the row the
//! authorizer puts on the board (`asked_at_ingress`). It holds three things:
//! 1. A reply naming a position the node has not adopted moves the pointer row to it, without the turn asking the control
//!    actor, and the authorizer's row comes off the board.
//! 2. A reply naming a position at or before the adopted one moves nothing.
//! 3. A reply naming no pointer moves nothing.
use std::collections::BTreeMap;

use temper_host::pointers::{FactsOf, NodeWork, PointerTurns, asked_at_ingress};
use temper_kernel::control::{ControlRefusal, ControlReply};
use temperd_execution::core::View;
use temperd_execution::facts::NodeReads;
use temperd_ownership::Process;
use temperd_ownership::store::{Operation, Response};

/// A node that holds no actor, and an empty store.
pub struct Node;

impl NodeReads for Node {
    fn now_ms(&self) -> u64 {
        1_000
    }
    fn view_of(&self, _actor: &str) -> Option<View> {
        None
    }
    fn views(&self) -> Option<BTreeMap<String, View>> {
        Some(BTreeMap::new())
    }
    fn of_store(&self, operation: Operation) -> Option<Response> {
        match operation {
            Operation::Get { .. } => Some(Response::Missing),
            Operation::List { .. } => Some(Response::Listed {
                keys: Vec::new(),
                next: None,
            }),
            Operation::Put { .. } | Operation::Delete { .. } => Some(Response::Failed(String::from("read only"))),
        }
    }
    fn life(&self) -> Option<Process> {
        Some(Process { node: 1, boot: 2 })
    }
}

/// What one turn did: the pointer rows it put, by app, and whether it asked anyone or took the authorizer's row off.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Turned {
    pub pointers_put: Vec<(String, Vec<u8>)>,
    pub asked: bool,
    pub ingress_row_removed: bool,
}

/// One turn on this board, its work done, the board changed as the node would change it.
pub fn turn(turns: &mut PointerTurns, board: &mut BTreeMap<Vec<u8>, Vec<u8>>) -> Result<Turned, String> {
    let rows: Vec<(Vec<u8>, Vec<u8>)> = board.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
    turns
        .begin(&rows, &FactsOf(&Node))
        .map_err(|error| format!("{error:?}"))?;
    let mut turned = Turned::default();
    while let Some(work) = turns.next_work() {
        match work {
            NodeWork::Ask { .. } => {
                turned.asked = true;
                turns.heard(None);
            }
            NodeWork::Put { key, value } => {
                if let Some(app) = key.strip_prefix(b"pointer:".as_slice()) {
                    turned
                        .pointers_put
                        .push((String::from_utf8_lossy(app).into_owned(), value.clone()));
                }
                board.insert(key, value);
            }
            NodeWork::Remove { key } => {
                turned.ingress_row_removed |= key.starts_with(b"ingress-asked:");
                board.remove(&key);
            }
        }
    }
    Ok(turned)
}

fn pointer_at(position: u64) -> Result<Vec<u8>, String> {
    ControlReply::Pointer {
        bundle: String::from("bundle"),
        position,
    }
    .to_bytes()
    .map_err(|error| format!("{error:?}"))
}

/// The three things this file holds, in order, each as what was seen against what it should be.
pub fn ingress_asked_pointer_is_adopted() -> Result<(), String> {
    let mut turns = PointerTurns::default();
    let mut board = BTreeMap::new();
    let at_3 = pointer_at(3)?;
    let (key, value) = asked_at_ingress("a-", &at_3);
    board.insert(key, value);
    let first = turn(&mut turns, &mut board)?;
    let adopted = Turned {
        pointers_put: vec![(String::from("a-"), at_3.clone())],
        asked: false,
        ingress_row_removed: true,
    };
    if first != adopted {
        return Err(format!(
            "1: an authorizer's reply at 3 on a node with none: {first:?}, not {adopted:?}"
        ));
    }
    if board.keys().any(|key| key.starts_with(b"ingress-asked:")) {
        return Err(String::from("1: the authorizer's row stayed on the board"));
    }
    let (key, value) = asked_at_ingress("a-", &pointer_at(2)?);
    board.insert(key, value);
    let older = turn(&mut turns, &mut board)?;
    if !older.pointers_put.is_empty() || board.get(b"pointer:a-".as_slice()) != Some(&at_3) {
        return Err(format!(
            "2: an authorizer's reply at 2 after 3 was adopted moved the pointer: {older:?}"
        ));
    }
    let refused = ControlReply::Refused {
        reason: ControlRefusal::Caller,
    }
    .to_bytes()
    .map_err(|error| format!("{error:?}"))?;
    let (key, value) = asked_at_ingress("b-", &refused);
    board.insert(key, value);
    let none = turn(&mut turns, &mut board)?;
    if !none.pointers_put.is_empty() {
        return Err(format!(
            "3: an authorizer's reply naming no pointer moved one: {none:?}"
        ));
    }
    Ok(())
}

#[test]
fn a_pointer_ingress_asked_for_is_adopted() -> Result<(), String> {
    ingress_asked_pointer_is_adopted()
}
