//! A kernel release rolling across nodes: joining, moving actors off before a stop, what each node can read and speak, and when a new entry
//! kind may be written (S-CLUSTER-01, S-EVOLVE-04).

mod model;
mod props;

fn main() {
    small::run::<model::Roll>();
}
