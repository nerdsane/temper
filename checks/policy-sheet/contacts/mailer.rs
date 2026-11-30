//! A calling module of the fixture bundle: the loader reads this file's hash and nothing else of it.
pub fn mailer(email: String) -> bool {
    !email.is_empty()
}
