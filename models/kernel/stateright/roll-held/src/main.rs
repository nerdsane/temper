//! A kernel release rolling across nodes: joining, moving actors off before a stop, what each node can read and speak, and when a new entry
//! kind may be written (S-CLUSTER-01, S-EVOLVE-04).
//! The held copy beside `../roll`, with the second plant round's RO-1 and RO-2.

mod model;
mod props;

fn main() {
    small::run::<model::Roll>();
}
