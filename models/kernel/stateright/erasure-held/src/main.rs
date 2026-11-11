//! Destroying a key across nodes: erasing a user and deleting an app, what an answer waits for, and what a restore must do first (S-LOG-08,
//! S-TENANT-09).

mod model;
mod props;

fn main() {
    small::run::<model::Erasure>();
}
