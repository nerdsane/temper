//@ compile-flags: --crate-type=lib
//@ review-fix

pub fn set() -> ::std::collections::HashSet<u8> {
    //~^ ERROR: use of nondeterministic `std::collections::HashSet`
    ::std::collections::HashSet::new()
    //~^ ERROR: use of nondeterministic `std::collections::HashSet`
}

pub fn capacity() -> ::std::collections::HashSet<u8> {
    //~^ ERROR: use of nondeterministic `std::collections::HashSet`
    ::std::collections::HashSet::with_capacity(4)
    //~^ ERROR: use of nondeterministic `std::collections::HashSet`
}

pub fn hasher() -> ::std::hash::DefaultHasher {
    //~^ ERROR: use of nondeterministic `std::hash::DefaultHasher`
    ::std::hash::DefaultHasher::new()
    //~^ ERROR: use of nondeterministic `std::hash::DefaultHasher`
}
