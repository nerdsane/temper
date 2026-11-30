//! Moves that retry, cancel or fail pending work, racing what they name (S-WORK-17), with S-WORK-09's journaled outcome.

mod model;
mod props;

fn main() {
    small::run::<model::PendingWork>();
}
