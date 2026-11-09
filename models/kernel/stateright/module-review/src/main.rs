//! The install gate's review step: a bundle with modules admitted only with a pass on each from the configured reviewer, a
//! rejection final, no reviewer a typed refusal, and each answer stored so replay and re-admission ask nothing again
//! (S-VERIFY-08, with S-VERIFY-01's start and end).

mod model;
mod props;

fn main() {
    small::run::<model::ModuleReview>();
}
