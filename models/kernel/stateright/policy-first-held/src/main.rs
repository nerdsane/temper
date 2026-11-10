//! What a caller hears, and in what order it is decided: Sesh's decision 99 on S-POLICY-06 with S-COMMIT-03's repeat.
//! Run `policy-first-held-model rules` for what can be taken out, `check` and `races` as the README says.

mod model;
mod props;

fn main() {
    small::run::<model::PolicyFirst>();
}
