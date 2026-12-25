#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RouteBody {
    Nothing,
    Json,
    Bytes,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KernelRoute {
    pub method: &'static str,
    pub path: &'static str,
    pub operation: &'static str,
    pub principal: &'static str,
    pub takes_key: bool,
    pub body: RouteBody,
    pub options: &'static [&'static str],
    pub headers: &'static [&'static str],
    pub outcomes: &'static [&'static str],
}

impl KernelRoute {
    pub fn path_parameters(&self) -> impl Iterator<Item = &'static str> {
        let path: &'static str = self.path;
        path.split('/')
            .filter_map(|segment| segment.strip_prefix('{').and_then(|rest| rest.strip_suffix('}')))
    }
}

use crate::described::ASKED_MS_HEADER;
pub use crate::described::{VAULT_EXPECTED_HEADER, VAULT_USER_HEADER};
use crate::query::{AUDIENCE, CHECK_ONLY, ISSUER};
use crate::source::{CLAIMED_BUNDLE_HEADER, CLAIMED_HASH_DIFFERS, MALFORMED_SOURCE, SOURCE_HEADER};

const GET: &str = "GET";
const POST: &str = "POST";
const DELETE: &str = "DELETE";

/// What most routes share: a read of nothing, with no options, headers or outcomes of its own.
const BASE: KernelRoute = KernelRoute {
    method: GET,
    path: "",
    operation: "",
    principal: "",
    takes_key: false,
    body: RouteBody::Nothing,
    options: &[],
    headers: &[],
    outcomes: &[],
};

/// The platform's change of one part of a pair's binding, whole: its agent kinds (S-AUTH-08) or its keys (S-AUTH-02).
const CHANGE_BINDING: KernelRoute = KernelRoute {
    method: POST,
    principal: "the platform",
    takes_key: true,
    body: RouteBody::Json,
    outcomes: &[
        "position",
        "key_conflict",
        "not_allowed",
        "no_such",
        "gone",
        "unavailable",
    ],
    ..BASE
};

/// What a write of a vault key answers, a person's or the platform's.
const VAULT_WRITE_OUTCOMES: &[&str] = &[
    "version",
    "stale_version",
    "key_conflict",
    "not_allowed",
    "no_such",
    "gone",
    "unavailable",
];

const GRANT_OUTCOMES: &[&str] = &[
    "position",
    "bad_grant",
    "no_change",
    "erased",
    "no_such_grant",
    "key_conflict",
    "no_key",
    "not_allowed",
    "no_such",
    "gone",
    "unavailable",
];

/// One of the app's descriptions, which anyone of its tenant reads: its metadata, its OpenAPI document or its client.
const fn described(path: &'static str, operation: &'static str) -> KernelRoute {
    KernelRoute {
        path,
        operation,
        principal: "anyone of the app's tenant",
        outcomes: &["no_bundle", "description_not_held", "no_such", "gone", "unavailable"],
        ..BASE
    }
}

/// A grant given or taken: by a caller who may change the app whom the policy of the version the app serves permits,
/// or by the platform.
const fn granting(path: &'static str, operation: &'static str, by_the_platform: bool) -> KernelRoute {
    KernelRoute {
        method: POST,
        path,
        operation,
        principal: if by_the_platform {
            "the platform, which the library's built-in statements permit"
        } else {
            "a person, or an agent for one under a binding that manages apps, whom the policy of the version the app serves permits"
        },
        takes_key: true,
        body: RouteBody::Json,
        outcomes: GRANT_OUTCOMES,
        ..BASE
    }
}

/// The platform's hold of an app, or its release (S-EVOLVE-15): while it is held its records are read and moved as
/// ever, and its timers wait.
const fn holding(path: &'static str, operation: &'static str) -> KernelRoute {
    KernelRoute {
        method: POST,
        path,
        operation,
        principal: "the platform, which the library's built-in statements permit",
        takes_key: true,
        body: RouteBody::Json,
        outcomes: &[
            "position",
            "key_conflict",
            "no_key",
            "not_allowed",
            "no_such",
            "gone",
            "unavailable",
        ],
        ..BASE
    }
}

/// One of the kernel's own descriptions, which any verified caller reads: its routes, OpenAPI document or client.
const fn the_kernels(path: &'static str, operation: &'static str, outcomes: &'static [&'static str]) -> KernelRoute {
    KernelRoute {
        path,
        operation,
        principal: "any verified caller",
        outcomes,
        ..BASE
    }
}

pub const KERNEL_ROUTES: &[KernelRoute] = &[
    KernelRoute {
        method: POST,
        path: "/tenants",
        operation: "make_tenant",
        principal: "the platform",
        takes_key: true,
        body: RouteBody::Json,
        outcomes: &["tenant", "key_conflict", "not_allowed", "unavailable"],
        ..BASE
    },
    KernelRoute {
        method: POST,
        path: "/tenants/{tenant}/issuers",
        operation: "bind_issuer",
        principal: "the platform",
        takes_key: true,
        body: RouteBody::Json,
        outcomes: &[
            "position",
            "key_conflict",
            "not_allowed",
            "pair_claimed",
            "already_recorded",
            "no_such",
            "gone",
            "unavailable",
        ],
        ..BASE
    },
    KernelRoute {
        path: "/tenants/{tenant}/issuers/agent-kinds",
        operation: "set_agent_kinds",
        ..CHANGE_BINDING
    },
    KernelRoute {
        path: "/tenants/{tenant}/issuers/keys",
        operation: "rotate_keys",
        ..CHANGE_BINDING
    },
    KernelRoute {
        path: "/tenants/{tenant}/issuers/cap",
        operation: "set_cap",
        ..CHANGE_BINDING
    },
    KernelRoute {
        path: "/tenants/{tenant}/issuers/binding",
        operation: "read_binding",
        principal: "the platform",
        options: &[ISSUER, AUDIENCE],
        outcomes: &["binding", "not_allowed", "no_such", "gone", "unavailable"],
        ..BASE
    },
    KernelRoute {
        method: POST,
        path: "/apps",
        operation: "make_app",
        principal: "a person, or an agent for one under a binding that manages apps",
        takes_key: true,
        body: RouteBody::Json,
        outcomes: &["app", "key_conflict", "not_allowed", "name_taken", "unavailable"],
        ..BASE
    },
    KernelRoute {
        method: POST,
        path: "/apps/{app}/bundles",
        operation: "propose_bundle",
        principal: "a person, or an agent for one managing apps, the policy permits; the maker for the first bundle",
        takes_key: true,
        body: RouteBody::Bytes,
        options: &[CHECK_ONLY],
        headers: &[ASKED_MS_HEADER, CLAIMED_BUNDLE_HEADER, SOURCE_HEADER],
        outcomes: &[
            "bundle",
            "admission_running",
            "refused_by_admission",
            "admission_unknown",
            "admission_unreadable",
            "new_version_not_checked_yet",
            "not_admitted",
            "not_compiled",
            "not_a_bundle",
            CLAIMED_HASH_DIFFERS,
            MALFORMED_SOURCE,
            "conflict",
            "not_allowed",
            "no_such",
            "gone",
            "unavailable",
        ],
    },
    KernelRoute {
        path: "/apps/{app}/bundles/{proposal}",
        operation: "read_proposal",
        principal: "whom the policy of the version the app serves lets read its proposals",
        outcomes: &[
            "admission",
            "no_such_proposal",
            "not_allowed",
            "no_such",
            "gone",
            "unavailable",
        ],
        ..BASE
    },
    described("/apps/{app}/$metadata", "read_metadata"),
    KernelRoute {
        method: POST,
        path: "/apps/{app}/vault/{handle}",
        operation: "write_vault_key",
        principal: "a person, under a binding that signs people in",
        takes_key: true,
        body: RouteBody::Bytes,
        headers: &[VAULT_EXPECTED_HEADER, VAULT_USER_HEADER],
        outcomes: VAULT_WRITE_OUTCOMES,
        ..BASE
    },
    KernelRoute {
        method: DELETE,
        path: "/apps/{app}/vault/{handle}",
        operation: "delete_vault_key",
        principal: "a person, under a binding that signs people in",
        takes_key: true,
        body: RouteBody::Nothing,
        headers: &[VAULT_EXPECTED_HEADER, VAULT_USER_HEADER],
        outcomes: VAULT_WRITE_OUTCOMES,
        ..BASE
    },
    KernelRoute {
        method: POST,
        path: "/tenants/{tenant}/apps/{app}/vault/{handle}",
        operation: "platform_write_vault_key",
        principal: "the platform",
        takes_key: true,
        body: RouteBody::Bytes,
        headers: &[VAULT_EXPECTED_HEADER, VAULT_USER_HEADER],
        outcomes: VAULT_WRITE_OUTCOMES,
        ..BASE
    },
    KernelRoute {
        method: DELETE,
        path: "/tenants/{tenant}/apps/{app}/vault/{handle}",
        operation: "platform_delete_vault_key",
        principal: "the platform",
        takes_key: true,
        body: RouteBody::Nothing,
        headers: &[VAULT_EXPECTED_HEADER, VAULT_USER_HEADER],
        outcomes: VAULT_WRITE_OUTCOMES,
        ..BASE
    },
    described("/apps/{app}/openapi.json", "read_openapi"),
    described("/apps/{app}/client.py", "read_client"),
    KernelRoute {
        path: "/apps/{app}/$sheet",
        operation: "read_sheet",
        principal: "anyone of the app's tenant reads what it publishes; its approver reads all of it",
        outcomes: &[
            "lines",
            "no_bundle",
            "description_not_held",
            "no_such",
            "gone",
            "unavailable",
        ],
        ..BASE
    },
    KernelRoute {
        method: POST,
        path: "/api/authorize",
        operation: "authorize",
        principal: "any caller of the app's tenant, who asks only about itself",
        body: RouteBody::Json,
        outcomes: &[
            "answers",
            "too_many_asks",
            "no_bundle",
            "no_such",
            "gone",
            "unavailable",
        ],
        ..BASE
    },
    KernelRoute {
        method: POST,
        path: "/apps/{app}/simulations",
        operation: "simulate",
        principal: "any caller of the app's tenant, for its own moves and its agents', and another person's only when the \
                    policy lets it read the app's grants and every record the run reads",
        body: RouteBody::Json,
        outcomes: &[
            "forecast",
            "malformed_body",
            "bad_request",
            "not_your_move",
            "too_much",
            "busy",
            "no_bundle",
            "no_such",
            "gone",
            "unavailable",
        ],
        ..BASE
    },
    KernelRoute {
        path: "/named/{owner}/{readable}",
        operation: "redirect_named",
        principal: "any caller of the tenant",
        outcomes: &["redirect", "no_such", "gone", "unavailable"],
        ..BASE
    },
    granting("/apps/{app}/grants", "give_grant", false),
    granting("/apps/{app}/grants/take", "take_grant", false),
    granting("/tenants/{tenant}/apps/{app}/grants", "platform_give_grant", true),
    granting("/tenants/{tenant}/apps/{app}/grants/take", "platform_take_grant", true),
    holding("/tenants/{tenant}/apps/{app}/hold", "platform_hold_app"),
    holding("/tenants/{tenant}/apps/{app}/serve", "platform_serve_app"),
    KernelRoute {
        method: DELETE,
        path: "/tenants/{tenant}/apps/{app}",
        operation: "platform_delete_app",
        principal: "the platform, which the library's built-in statements permit",
        takes_key: true,
        body: RouteBody::Nothing,
        outcomes: &[
            "position",
            "key_conflict",
            "not_allowed",
            "no_such",
            "gone",
            "unavailable",
        ],
        ..BASE
    },
    KernelRoute {
        method: POST,
        path: "/apps/{app}/decisions",
        operation: "ask_decision",
        principal: "any caller of the app's tenant, for itself",
        takes_key: true,
        body: RouteBody::Json,
        outcomes: &[
            "decision",
            "key_conflict",
            "not_allowed",
            "no_such",
            "gone",
            "unavailable",
        ],
        ..BASE
    },
    KernelRoute {
        path: "/status",
        operation: "read_status",
        principal: "the platform",
        options: &["after"],
        outcomes: &["status", "not_allowed", "unavailable"],
        ..BASE
    },
    KernelRoute {
        path: "/status/{app}",
        operation: "read_app_status",
        principal: "the platform",
        options: &["after"],
        outcomes: &["status", "not_allowed", "no_such", "gone", "unavailable"],
        ..BASE
    },
    KernelRoute {
        path: "/apps/{app}/status",
        operation: "read_own_app_status",
        principal: "a caller of the app's tenant whom its policy lets read AppStatus",
        options: &["after"],
        outcomes: &["status", "not_allowed", "no_such", "gone", "unavailable"],
        ..BASE
    },
    the_kernels("/api/routes", "read_routes", &["routes"]),
    the_kernels("/api/openapi.json", "read_kernel_openapi", &["document"]),
    the_kernels("/api/client.py", "read_kernel_client", &["client"]),
];
