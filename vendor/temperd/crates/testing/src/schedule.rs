//! What a written schedule holds back, so a run stops at the moment the schedule wants.
use crate::Sim;
use temperd::frame;
use temperd_dst::{Cluster, IoId, Step};
use temperd_messaging::wire::envelope::Kind;
use temperd_ownership::store::Operation;

/// The frame name of the message a network frame carries.
#[must_use]
pub fn frame_tag(c: &Cluster<Sim>, id: u64) -> Option<String> {
    let f = c.net.frames.get(&id)?;
    let Some(Kind::Body(body)) = &f.envelope.kind else {
        return None;
    };
    let (_, framed) = body.split_first_chunk::<8>()?;
    Some(frame::decode(framed).ok()?.0.to_owned())
}

/// This step carries a message of this name to its node.
#[must_use]
pub fn carries(c: &Cluster<Sim>, step: &Step, tag: &str) -> bool {
    matches!(step, Step::NetCarry(id) if frame_tag(c, *id).as_deref() == Some(tag))
}

/// This step brings an answer back to this node.
#[must_use]
pub fn answers(c: &Cluster<Sim>, step: &Step, node: u64) -> bool {
    matches!(step, Step::NetAnswer(stream)
        if c.net.answers.get(stream).is_some_and(|a| a.to.node == node))
}

fn request_of(step: &Step) -> Option<IoId> {
    match step {
        Step::Apply(id) | Step::Deliver(id) => Some(*id),
        _ => None,
    }
}

/// This step carries an upload of this node's, or its answer.
#[must_use]
pub fn uploads(c: &Cluster<Sim>, step: &Step, node: u64) -> bool {
    request_of(step).is_some_and(|id| {
        matches!(id, IoId::Storage(_))
            && id.process().node == node
            && c.operations()
                .any(|(i, op, _)| i == id && matches!(op, Operation::Put { .. }))
    })
}

/// This step carries the ownership check of this node's that a reply waits for, or its answer.
#[must_use]
pub fn checks_ownership(c: &Cluster<Sim>, step: &Step, node: u64) -> bool {
    request_of(step).is_some_and(|id| {
        matches!(id, IoId::Core(_))
            && id.process().node == node
            && c.operations().any(|(i, op, _)| {
                i == id && matches!(op, Operation::Get { key } if key.ends_with("owner.json"))
            })
    })
}
