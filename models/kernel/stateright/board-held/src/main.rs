//! One node's pointer: what it adopts from the control actor, the row its handlers read on its board, the drain, what an
//! older life of the node may still write, and what a deploy's answer waits for (S-VERIFY-02, S-EVOLVE-03, S-EVOLVE-10,
//! S-CLUSTER-02, and S-CLUSTER-01's one-node form).

mod model;
mod props;

fn main() {
    small::run::<model::Board>();
}
