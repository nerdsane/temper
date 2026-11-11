//! An app's grants and owners, in its control actor's log: who may give what, what an approval is bound to, and what a node may
//! decide under (S-POLICY-03, S-POLICY-04, S-POLICY-05, S-POLICY-09, S-POLICY-10, S-POLICY-11). `../grants` with what the second
//! plant round found it doesn't read, beside it as C-11's default puts anything new.

mod model;
mod props;

fn main() {
    small::run::<model::Grants>();
}
