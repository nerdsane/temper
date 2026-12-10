//! What a record's id comes to across an entity group (S-COMMIT-04, S-LOG-01): the step, the actor name encoder and a send all name one
//! actor for one id, and a conflict names the record that holds a value. With what the second plant round found the model as
//! it stood could not read (E-1 to E-3): `entity-groups` is that model.

mod model;
mod props;

fn main() {
    small::run::<model::EntityGroups>();
}
