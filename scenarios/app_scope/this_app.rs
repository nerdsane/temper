//! A permit for the app itself lets in that app alone (S-AUTH-07, S-POLICY-02). Work with no person behind it, such as
//! an app's own timers, acts as the app, and a policy permits that work by `CallerApp`. Another app is named only
//! through its import's alias (`ImportedApp`), so a permit meant for the app's own work must not let any other app in,
//! of its tenant or another.
//!
//! No path of the kernel makes an app's principal yet (S-WORK-06's delivery to another app and S-AUTH-07's work with no
//! person behind it are not built), so the run asks the authorizer itself, as a host makes it for the app's scope
//! (`CedarAuthorizers`), the way inv_authz does. The card that builds either path adds the case end to end.
//!
//! The counter here permits its `bump` to `CallerApp`. Its authorizer, made for the seed's app in the seed's tenant, is asked of
//! a `bump` by an app's principal three times:
//! - by the app itself, its principal id its own (`AppId::as_value_text`): permitted, which shows the permit is there;
//! - by another app of the same tenant: refused;
//! - by an app of another tenant: refused.
//!
//! check = "an_app_permits_only_itself_as_the_app"
//! covers = ["S-AUTH-07", "S-POLICY-02"]
//! route = "dst"

use std::collections::BTreeMap;

use temper_ir::kinds::policy::ActionRef;
use temper_ir::kinds::principal::{CallerKind, Cause};
use temper_ir::scope::AppId;
use temper_ir::values::{Int, Name, OpaqueId, Time};
use temper_kernel::control::CONTROL_ACTOR;
use temper_kernel::policy::{
    ActingFor, Authorizer, AuthorizerFactory, PolicyAnswer, PolicyRequest, RequestPrincipal, RequestResource,
};
use temper_kernel::scope::{AppScope, RunningScope, ScopeHandle, mint_running};
use temper_policy::CedarAuthorizers;

use crate::Ending;
use crate::suite::apps;

/// The record type and the move the app permits to itself.
const COUNTER: &str = "Counter";
const BUMP: &str = "bump";

pub fn an_app_permits_only_itself_as_the_app(seed: u64) -> Ending {
    // A seed's line carries the hash of what the authorizer answered, which `temper-v2 plant` reads as one word.
    match asked(seed) {
        Ok(trace) => Ending::passed(crate::trace_of(&trace)),
        Err((trace, why)) => Ending::failed(crate::trace_of(&trace), why),
    }
}

fn asked(seed: u64) -> Result<String, (String, String)> {
    let failed = |why: String| (String::new(), why);
    let loaded = apps::counter_bumped_by_the_app().map_err(failed)?;
    // The seed picks the tenant and the app, so each seed's authorizer is made for another scope.
    let tenant = 0x7e_0000_u128.wrapping_add(u128::from(seed));
    let app = AppId::new(0xa9_0000_u128.wrapping_add(u128::from(seed)));
    let scope = scope_of(tenant, app).map_err(failed)?;
    let authorizer = CedarAuthorizers.authorizer_for(&loaded.app, &scope);
    let asks = [
        ("the app itself", app.as_value_text(), PolicyAnswer::Permit),
        (
            "another app of its tenant",
            AppId::new(app.bits().wrapping_add(1)).as_value_text(),
            PolicyAnswer::Refuse,
        ),
        (
            "an app of another tenant",
            other_tenants_app(tenant.wrapping_add(1), seed)?.as_value_text(),
            PolicyAnswer::Refuse,
        ),
    ];
    // Every ask is made, so a failure names each app the authorizer answered wrongly, of this tenant and of another.
    let mut trace = String::new();
    let mut wrong = Vec::new();
    for (who, id, wanted) in asks {
        let answer = authorizer.decide(&bump_by_the_app(&id).map_err(failed)?);
        trace.push_str(&format!("{who} ({id}): {answer:?}\n"));
        if answer != wanted {
            wrong.push(format!(
                "a bump by {who}, principal Platform::App::\"{id}\", was answered {answer:?} where {wanted:?} \
                 was wanted"
            ));
        }
    }
    if wrong.is_empty() {
        return Ok(trace);
    }
    Err((
        trace,
        format!(
            "{}; by the authorizer of app {} of tenant {tenant:x}, whose policy permits bump to CallerApp",
            wrong.join("; "),
            app.as_value_text()
        ),
    ))
}

/// An app of another tenant: its id is its own tenant's to give, so here it is one the seed's app does not hold.
fn other_tenants_app(tenant: u128, seed: u64) -> Result<AppId, (String, String)> {
    let app = AppId::new(0xb7_0000_u128.wrapping_add(u128::from(seed)));
    scope_of(tenant, app).map(|_| app).map_err(|why| (String::new(), why))
}

/// The scope a host makes the app's authorizer for, as a node mints it from its control actor's name.
fn scope_of(tenant: u128, app: AppId) -> Result<ScopeHandle<AppScope>, String> {
    match mint_running(&format!("t{tenant:032x}-a{:032x}-{CONTROL_ACTOR}", app.bits())) {
        Ok(RunningScope::Actor(actor)) => Ok(actor.app()),
        Ok(_) => Err("the control actor's name minted no actor's scope".to_owned()),
        Err(why) => Err(format!("the control actor's name minted no scope: {why:?}")),
    }
}

/// A `bump` of one counter by an app's principal of this id, with no person behind it.
fn bump_by_the_app(id: &str) -> Result<PolicyRequest, String> {
    let name = |text: &str| Name::parse(text).map_err(|why| format!("{text} is no name: {why:?}"));
    Ok(PolicyRequest {
        principal: RequestPrincipal {
            kind: CallerKind::App,
            id: OpaqueId::new(id.to_owned()),
            agent_kind: None,
            groups: vec![],
            roles: vec![],
            owner: false,
            only_roles: None,
        },
        acting_for: ActingFor::NoPerson,
        cause: Cause::TimerFire,
        now: Time(Int::from_i128(0)),
        set: name(COUNTER)?,
        action: ActionRef(name(BUMP)?),
        resource: RequestResource {
            record: name(COUNTER)?,
            id: OpaqueId::new("c-1".to_owned()),
            fields: BTreeMap::new(),
        },
        input: BTreeMap::new(),
    })
}
