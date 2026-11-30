//! The length and fan-out of a chain of follow-ons, counted from the logs (S-WORK-16), with S-WORK-09's journaled outcome.

mod model;
mod props;

fn main() {
    small::run::<model::ChainBound>();
}
