//! A calling module's run, started by a move and ending in a move: `../module-run-held` with the asking move's commit, which a
//! crash may lose before it is confirmed (S-MODULE-11), and the spec's handler taking the run's done move or its failed move
//! (S-MODULE-06, S-MODULE-09). An app's agent run is one such run (decision 166).

mod model;
mod props;

fn main() {
    small::run::<model::ModuleRun>();
}
