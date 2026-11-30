//! A record's internals, reached past the semantics crate.
pub fn tables(records: &temper_step::ActorRecords) -> usize {
    records.tables.len()
}
