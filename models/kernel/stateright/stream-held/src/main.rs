//! A read that outlasts one decision: the app's stream, a wait, a page of history and a call's previews (S-READ-05, S-READ-06, S-WORK-04,
//! S-DOOR-13).

mod model;
mod props;

fn main() {
    small::run::<model::Stream>();
}
