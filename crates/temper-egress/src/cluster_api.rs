//! This cluster's own API names, as the egress adapter compares them with a call's host (S-DOOR-07). The client offers
//! only its way out (`checks/43-one-way-out`), so a name is checked here, by the client's one parse.

use crate::client::Target;

/// The host a name is to the one parse, if the name is a host's name or address and nothing more: the host of the
/// target `http://<name>/` parses to, when that is the whole name, in lower case and with no brackets. A name for this
/// cluster's own API is held to this, so that the egress adapter compares it with a call's host as the parse reads that, and a
/// name with a scheme, port or path in it is refused rather than never matching.
#[must_use]
pub fn host_alone(name: &str) -> Option<String> {
    let target = Target::parse(&format!("http://{name}/")).ok()?;
    let bare = name
        .strip_prefix('[')
        .and_then(|inner| inner.strip_suffix(']'))
        .unwrap_or(name);
    (target.host() == bare.to_ascii_lowercase()).then(|| target.host().to_owned())
}
