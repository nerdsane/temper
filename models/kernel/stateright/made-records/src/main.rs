//! Records made by messages, and made only if missing, across types that share an id (decision 146, S-COMMIT-04,
//! S-WORK-05).

mod model;
mod props;

fn main() {
    small::run::<model::MadeRecords>();
}
