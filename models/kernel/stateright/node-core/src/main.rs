//! One actor's runs on its nodes, as the node core steps them, one input at a time, under leases, takeover, timers and
//! delivery (decision 125).

mod model;
mod props;

fn main() {
    small::run::<model::NodeCore>();
}
