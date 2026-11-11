//! The kernel's own API, as one list by route, each with its principal and its typed outcomes (S-READ-03). Between
//! releases it changes only by adding. An app's own routes are not here: they are generated from its IR ([`described`]).
//!
//! [`described`]: crate::described

/// What a route's request holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RouteBody {
    Nothing,
    Json,
    Bytes,
}

/// One of the kernel's own routes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KernelRoute {
    pub method: &'static str,
    pub path: &'static str,
    pub operation: &'static str,
    /// Who may call it, in words a reader follows.
    pub principal: &'static str,
    pub takes_key: bool,
    pub body: RouteBody,
    pub options: &'static [&'static str],
    /// What else it takes from a caller, as headers.
    pub headers: &'static [&'static str],
    /// The typed outcomes it answers with, beside what any route's credential may be refused for.
    pub outcomes: &'static [&'static str],
}

impl KernelRoute {
    /// The names in its path, each in braces.
    pub fn path_parameters(&self) -> impl Iterator<Item = &'static str> {
        let path: &'static str = self.path;
        path.split('/')
            .filter_map(|segment| segment.strip_prefix('{').and_then(|rest| rest.strip_suffix('}')))
    }
}

use crate::described::ASKED_MS_HEADER;
pub use crate::described::{VAULT_EXPECTED_HEADER, VAULT_USER_HEADER};
use crate::query::CHECK_ONLY;

const GET: &str = "GET";
const POST: &str = "POST";

/// What a change of a grant can come to.
const GRANT_OUTCOMES: &[&str] = &[
    "position",
    "not_an_owner",
    "bad_grant",
    "last_owner",
    "erased",
    "no_such_grant",
    "key_conflict",
    "no_key",
    "not_allowed",
    "no_such",
    "gone",
    "unavailable",
];

/// Every route of the kernel's own, in the order they were added.
pub const KERNEL_ROUTES: &[KernelRoute] = &[
    KernelRoute {
        method: POST,
        path: "/tenants",
        operation: "make_tenant",
        principal: "the platform",
        takes_key: true,
        body: RouteBody::Json,
        options: &[],
        headers: &[],
        outcomes: &["tenant", "key_conflict", "not_allowed", "unavailable"],
    },
    KernelRoute {
        method: POST,
        path: "/tenants/{tenant}/issuers",
        operation: "bind_issuer",
        principal: "the platform",
        takes_key: true,
        body: RouteBody::Json,
        options: &[],
        headers: &[],
        outcomes: &[
            "position",
            "key_conflict",
            "not_allowed",
            "pair_claimed",
            "no_such",
            "gone",
            "unavailable",
        ],
    },
    KernelRoute {
        method: POST,
        path: "/apps",
        operation: "make_app",
        principal: "a person, or an agent for one under a binding that manages apps",
        takes_key: true,
        body: RouteBody::Json,
        options: &[],
        headers: &[],
        outcomes: &["app", "key_conflict", "not_allowed", "name_taken", "unavailable"],
    },
    KernelRoute {
        method: POST,
        path: "/apps/{app}/bundles",
        operation: "propose_bundle",
        principal: "the app's owner, or an agent for its owner under a binding that manages apps",
        takes_key: true,
        body: RouteBody::Bytes,
        options: &[CHECK_ONLY],
        headers: &[ASKED_MS_HEADER],
        outcomes: &[
            "bundle",
            "admission_running",
            "refused_by_admission",
            "admission_unknown",
            "new_version_not_checked_yet",
            "not_admitted",
            "not_compiled",
            "not_a_bundle",
            "conflict",
            "not_allowed",
            "no_such",
            "gone",
            "unavailable",
        ],
    },
    KernelRoute {
        method: GET,
        path: "/apps/{app}/bundles/{proposal}",
        operation: "read_proposal",
        principal: "the app's owner, or an agent for its owner under a binding that manages apps",
        takes_key: false,
        body: RouteBody::Nothing,
        options: &[],
        headers: &[],
        outcomes: &[
            "admission",
            "no_such_proposal",
            "not_allowed",
            "no_such",
            "gone",
            "unavailable",
        ],
    },
    KernelRoute {
        method: GET,
        path: "/apps/{app}/$metadata",
        operation: "read_metadata",
        principal: "anyone of the app's tenant",
        takes_key: false,
        body: RouteBody::Nothing,
        options: &[],
        headers: &[],
        outcomes: &["no_bundle", "description_not_held", "no_such", "gone", "unavailable"],
    },
    KernelRoute {
        method: POST,
        path: "/apps/{app}/vault/{handle}",
        operation: "write_vault_key",
        principal: "a person, under a binding that signs people in",
        takes_key: true,
        body: RouteBody::Bytes,
        options: &[],
        headers: &[VAULT_EXPECTED_HEADER, VAULT_USER_HEADER],
        outcomes: &[
            "version",
            "stale_version",
            "key_conflict",
            "not_allowed",
            "no_such",
            "gone",
            "unavailable",
        ],
    },
    KernelRoute {
        method: GET,
        path: "/apps/{app}/openapi.json",
        operation: "read_openapi",
        principal: "anyone of the app's tenant",
        takes_key: false,
        body: RouteBody::Nothing,
        options: &[],
        headers: &[],
        outcomes: &["no_bundle", "description_not_held", "no_such", "gone", "unavailable"],
    },
    KernelRoute {
        method: GET,
        path: "/apps/{app}/client.py",
        operation: "read_client",
        principal: "anyone of the app's tenant",
        takes_key: false,
        body: RouteBody::Nothing,
        options: &[],
        headers: &[],
        outcomes: &["no_bundle", "description_not_held", "no_such", "gone", "unavailable"],
    },
    KernelRoute {
        method: GET,
        path: "/apps/{app}/$sheet",
        operation: "read_sheet",
        principal: "anyone of the app's tenant reads what it publishes; its owners and its approver read all of it",
        takes_key: false,
        body: RouteBody::Nothing,
        options: &[],
        headers: &[],
        outcomes: &[
            "lines",
            "no_bundle",
            "description_not_held",
            "no_such",
            "gone",
            "unavailable",
        ],
    },
    KernelRoute {
        method: POST,
        path: "/api/authorize",
        operation: "authorize",
        principal: "any caller of the app's tenant, who asks only about itself",
        takes_key: false,
        body: RouteBody::Json,
        options: &[],
        headers: &[],
        outcomes: &[
            "answers",
            "too_many_moves",
            "no_bundle",
            "no_such",
            "gone",
            "unavailable",
        ],
    },
    KernelRoute {
        method: GET,
        path: "/named/{owner}/{readable}",
        operation: "redirect_named",
        principal: "any caller of the tenant",
        takes_key: false,
        body: RouteBody::Nothing,
        options: &[],
        headers: &[],
        outcomes: &["redirect", "no_such", "gone", "unavailable"],
    },
    KernelRoute {
        method: POST,
        path: "/apps/{app}/grants",
        operation: "give_grant",
        principal: "a current owner of the app, in person",
        takes_key: true,
        body: RouteBody::Json,
        options: &[],
        headers: &[],
        outcomes: GRANT_OUTCOMES,
    },
    KernelRoute {
        method: POST,
        path: "/apps/{app}/grants/take",
        operation: "take_grant",
        principal: "a current owner of the app, in person",
        takes_key: true,
        body: RouteBody::Json,
        options: &[],
        headers: &[],
        outcomes: GRANT_OUTCOMES,
    },
    KernelRoute {
        method: POST,
        path: "/apps/{app}/decisions",
        operation: "ask_decision",
        principal: "any caller of the app's tenant, for itself",
        takes_key: true,
        body: RouteBody::Json,
        options: &[],
        headers: &[],
        outcomes: &[
            "decision",
            "key_conflict",
            "not_allowed",
            "no_such",
            "gone",
            "unavailable",
        ],
    },
    KernelRoute {
        method: GET,
        path: "/status",
        operation: "read_status",
        principal: "the platform",
        takes_key: false,
        body: RouteBody::Nothing,
        options: &["after"],
        headers: &[],
        outcomes: &["status", "not_allowed", "unavailable"],
    },
    KernelRoute {
        method: GET,
        path: "/status/{app}",
        operation: "read_app_status",
        principal: "the platform",
        takes_key: false,
        body: RouteBody::Nothing,
        options: &["after"],
        headers: &[],
        outcomes: &["status", "not_allowed", "no_such", "gone", "unavailable"],
    },
    KernelRoute {
        method: GET,
        path: "/api/routes",
        operation: "read_routes",
        principal: "any verified caller",
        takes_key: false,
        body: RouteBody::Nothing,
        options: &[],
        headers: &[],
        outcomes: &["routes"],
    },
    KernelRoute {
        method: GET,
        path: "/api/openapi.json",
        operation: "read_kernel_openapi",
        principal: "any verified caller",
        takes_key: false,
        body: RouteBody::Nothing,
        options: &[],
        headers: &[],
        outcomes: &["document"],
    },
    KernelRoute {
        method: GET,
        path: "/api/client.py",
        operation: "read_kernel_client",
        principal: "any verified caller",
        takes_key: false,
        body: RouteBody::Nothing,
        options: &[],
        headers: &[],
        outcomes: &["client"],
    },
];
