//! A file's bytes, the move that names them, the holder that moves them to their name, and the sweep (S-READ-08).

mod model;
mod props;

fn main() {
    small::run::<model::Upload>();
}
