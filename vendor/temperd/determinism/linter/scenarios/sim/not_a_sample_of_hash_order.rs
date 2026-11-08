// Not in a sample folder, for all its name says.
pub fn first() -> Option<u8> {
    std::collections::HashMap::<u8, ()>::new().into_keys().next()
}
