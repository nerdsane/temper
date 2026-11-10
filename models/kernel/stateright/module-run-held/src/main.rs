//! A calling module's run and its journal: what `calls` leaves out of S-MODULE-11, with S-MODULE-06's late outcome, S-MODULE-09's most
//! calls, S-POLICY-04's claim per call, S-WORK-17's cancel and S-EVOLVE-10's removed destination.

mod model;
mod props;

fn main() {
    small::run::<model::ModuleRun>();
}
