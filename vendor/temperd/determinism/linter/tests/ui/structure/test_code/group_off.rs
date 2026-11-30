//@ check-pass
//
// Off unless the group is asked for.

#[test]
fn nobody_asked() {}

#[cfg(test)]
mod nor_here {}
