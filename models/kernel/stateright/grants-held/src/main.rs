//! An app's grants and changes, in its control actor's log: who may make which change, what an approval is bound to, and what a
//! node may decide under (S-POLICY-03, S-POLICY-04, S-POLICY-05, S-POLICY-09, S-POLICY-10, S-POLICY-11). It began as the deleted
//! `../grants` with what the second plant round found that model doesn't read, and since decision 191 (l) has no owners.

mod model;
mod props;

fn main() {
    small::run::<model::Grants>();
}
