//! Compaction on one actor: the snapshot, the columnar copy, the entries it removes and the window dedup and history share (S-LOG-10).

mod model;
mod props;

fn main() {
    small::run::<model::Compaction>();
}
