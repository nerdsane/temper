//! Whose turn an outside effect waits for: one in flight per record, each record's in log order, and a child record's own slot, across one
//! actor's records (S-WORK-07, with F3 of `calls`). The held copy beside `../effect-slots`, with the second plant round's ES-1 to ES-4.

mod model;
mod props;

fn main() {
    small::run::<model::EffectSlots>();
}
