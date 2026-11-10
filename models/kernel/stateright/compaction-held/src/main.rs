//! Compaction on one actor: the snapshot, the columnar copy, the entries it removes and the window dedup and history share (S-LOG-10),
//! with what the second plant round found the model as it stood could not read (C-1 to C-3). `../compaction` is that model.

mod model;
mod props;

fn main() {
    small::run::<model::Compaction>();
}
