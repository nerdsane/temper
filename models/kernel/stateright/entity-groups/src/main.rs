//! What a record's id comes to across an entity group (S-COMMIT-04, S-LOG-01): the step, the door and a send all name one
//! actor for one id, and a conflict names the record that holds a value.

mod model;
mod props;

fn main() {
    small::run::<model::EntityGroups>();
}
