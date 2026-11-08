// A sample that decides in hash order on purpose.
pub fn first() -> Option<u8> {
    std::collections::HashMap::<u8, ()>::new().into_keys().next()
}
