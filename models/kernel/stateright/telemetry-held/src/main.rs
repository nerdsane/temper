//! One wide event per commit, read from the log, and what a collector outage, a restart and an unload do to it (S-OBSERVE-03).

mod model;
mod props;

fn main() {
    small::run::<model::Telemetry>();
}
