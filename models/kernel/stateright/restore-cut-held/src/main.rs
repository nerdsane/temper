//! A restore across an app's actors: what the copies hold, how far each actor moves back, and what never comes back (S-LOG-12, S-LOG-08).

mod model;
mod props;

fn main() {
    small::run::<model::RestoreCut>();
}
