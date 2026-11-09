//! A node's refused requests, counted in the app's control actor's log once per period (S-OBSERVE-07).

mod model;
mod props;

fn main() {
    small::run::<model::RefusalCounts>();
}
