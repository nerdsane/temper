//! How a record, a timer and an intent cross a deploy: converters, Quarantine, and what stays strandless (S-EVOLVE-02, S-EVOLVE-03,
//! S-EVOLVE-10, S-EVOLVE-15, S-COMMIT-05).

mod model;
mod props;

fn main() {
    small::run::<model::ConversionModel>();
}
