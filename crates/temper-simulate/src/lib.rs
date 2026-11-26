//! What a simulation decides (S-READ-10, docs/design/sim-anywhere.md): from a request's bytes, which the route builds
//! from what the node read itself (the bundle, the grants and each actor the run reaches, whole, at its position) and
//! the caller's moves, the answer's bytes. The node's shell runs it in a process of its own (`temper-sim-app simulate`),
//! and the simulator's front runs it on its one thread.
//!
//! Unit 4's green fills this in from temper-sim-app's run of the node's own decisions. Until then it runs nothing.

/// The answer to one simulation request.
#[must_use]
pub fn answer(_request: &[u8]) -> Vec<u8> {
    b"{\"code\":\"not_run\"}".to_vec()
}
