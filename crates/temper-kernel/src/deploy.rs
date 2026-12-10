//! What the deploy move refuses of a bundle on this cluster (S-DOOR-07): a destination whose host is one of
//! the cluster's configured API names, since reading or changing another app is a message to it (S-WORK-06).
//! Admission reads no host state (S-VERIFY-07), so this is the deploy move's to say and not admission's, and
//! the names come from the operator's configuration. The integration refuses such a connection on every hop too.

use temper_ir::kinds::integration::{Destination, Integration, Reach};
use temper_ir::values::Name;

/// The first destination among these whose host is one of `api_names`. A deploy that finds one is refused,
/// naming it. A connection service's destination names no host, so it can't name this API.
pub fn destination_naming_own_api<'a>(integrations: &'a [Integration], api_names: &[&str]) -> Option<&'a Name> {
    integrations.iter().find_map(|integration| match integration {
        Integration::Destination(Destination {
            name,
            reach: Reach::Endpoint(endpoint),
            ..
        }) if api_names.iter().any(|api| api.eq_ignore_ascii_case(&endpoint.host)) => Some(name),
        Integration::Route(_) | Integration::KeyHandle(_) | Integration::Destination(_) | Integration::Mark(_) => None,
    })
}
