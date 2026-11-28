//! One node's adoption of its app's deploys, as `temper-serve` drives it (S-EVOLVE-03, S-CLUSTER-01 on one node): the
//! board its handlers write, the turns that read it, the ask for the pointer, the older life and the deploy's answer.

mod model;
mod props;

fn main() {
    small::run::<model::Adoption>();
}
