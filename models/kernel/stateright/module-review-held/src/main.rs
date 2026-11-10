//! The install gate's review step: a bundle with modules admitted only with a pass on each from the configured reviewer, a
//! rejection final, no reviewer a typed refusal, and each answer stored so replay and re-admission ask nothing again
//! (S-VERIFY-08, with S-VERIFY-01's start and end). `../module-review` with a reviewer that goes for good, a new verifier that
//! refuses, and a start ended unknown only once its holder changed (R-1 to R-3 of the second plant round).

mod model;
mod props;

fn main() {
    small::run::<model::ModuleReview>();
}
