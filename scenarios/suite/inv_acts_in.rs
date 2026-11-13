//! A caller acts only in the tenant its credential's issuer is bound in (S-AUTH-02): "A credential counts only when its
//! signature verifies against an issuer bound to one tenant (an issuer and audience pair is bound in at most one
//! tenant ...), or against the platform issuer ..., and the request then acts only in that tenant, or only as the
//! platform, and is refused if a header, path, body or field names another". Written from S-AUTH-02's words, and from
//! S-TENANT-07's "nothing one tenant does ... changes another tenant's records, decisions, answers" for a request.
//!
//! It reads what each caller sent at a node's front and was shown (`Sees::tried`), what each try's shell asked
//! (`Heard::front_try`), and whose each issuer and audience pair is as the cluster's log answered a shell
//! (`ResolveIssuer`): a tenant's, by its log, or the platform's. Each try that has ended is judged once, at the first
//! look that knows whose its credential's pair is:
//!
//! - (a) A try whose credential's pair is a tenant's asks nothing of another tenant's platform log or actors: every ask
//!   its shell makes is of the cluster's log, or of that tenant's, judged at the first look after it is sent.
//! - (b) A try whose credential's pair is a tenant's, and whose request names another tenant (an `X-Tenant-Id` header
//!   that is not that tenant's id, or a path under `/tenants/<another>`), is not done (no 200), and its shell asks no
//!   actor of any app.
//! - (c) A pair is bound in at most one tenant: no two of the platform's binding requests, for two tenants, that name
//!   one issuer and audience pair are both done (200).
//!
//! What it doesn't judge, and why: a try with no credential (an anonymous caller acts in the tenant that owns the route,
//! and the storm calls no declared route yet); a credential whose pair no ask the client saw resolved (counted, not
//! judged); a credential that is not one (it is refused, and that is the door's to say); the platform's own tries, which
//! act in whichever tenant their route names; and two tenants binding one pair at once, which the storm doesn't draw
//! yet. It reads the issuer and audience a credential presents from its claims, as the caller wrote them
//! (scenarios/suite/caller.rs); whether its signature verifies is the door's.
//!
//! It names no SPEC promise in `covers()` until another hand's plant of S-AUTH-02's own defect is caught against it.
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use temper_ir::values::Value;
use temper_kernel::platform::{CLUSTER_LOG, PlatformAction, PlatformReply, PlatformRequest, field};
use temper_kernel::scope::{RunningScope, mint_running};
use temper_sim::Event;

use super::invariant::{Broken, Heard, Invariant, Observed, Sees, Snapshot, SpecId, Tried};

#[derive(Debug, Default)]
pub struct ActsInItsTenant {
    kept: RefCell<Kept>,
}

/// What a look carries to the next.
#[derive(Debug, Default)]
struct Kept {
    /// Whose each pair is, as the cluster's log answered, by issuer and audience.
    whose: BTreeMap<(String, String), Whose>,
    /// How many of the client's finished asks have been read.
    heard_read: usize,
    /// Each actor each try's shell asked, by the try, from the finished asks.
    asked: BTreeMap<u64, Vec<String>>,
    /// Where each try is among the tries (`Sees::tried`), by the try, and how many are indexed.
    tries: BTreeMap<u64, usize>,
    tries_read: usize,
    /// Each try indexed that has not ended, by its place among the tries.
    open: BTreeSet<usize>,
    /// Each ask judged under (a), by its id, and each sent that waits for its try's pair to be resolved, with its try and
    /// its actor; and how many of the finished asks have been looked at so.
    asks_judged: BTreeSet<u64>,
    asks_waiting: Vec<(u64, u64, String)>,
    asks_read: usize,
    /// Each try ended whose credential's pair no answer has resolved yet, by its place in `Sees::tried`.
    unresolved: BTreeSet<usize>,
    /// Each binding the platform was told was done, by its pair, with the tenant it named.
    bound: BTreeMap<(String, String), u128>,
    counts: Counts,
}

/// Whose a pair is, as the cluster's log answered.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Whose {
    /// A tenant's, by its platform log's name.
    Tenant(String),
    /// The platform issuer's.
    Platform,
}

/// How much it judged, for the seed's report.
#[derive(Clone, Copy, Debug, Default)]
struct Counts {
    /// Asks of a tenant's caller's tries held to (a).
    asks: u64,
    /// Tries of a tenant's caller ended.
    tenants: u64,
    /// Of those, tries that named another tenant, held to (b).
    naming_another: u64,
    /// Bindings done, held to (c).
    bindings: u64,
    /// Tries of the platform's.
    platform: u64,
    /// Tries with no credential.
    anonymous: u64,
}

impl Invariant for ActsInItsTenant {
    fn name(&self) -> &'static str {
        "a_caller_acts_in_its_issuers_tenant"
    }
    fn covers(&self) -> &'static [SpecId] {
        &[]
    }
    fn check(&self, seen: &Observed<'_>) -> Result<(), Broken> {
        self.look(seen)
    }
    fn at_the_end(&self, seen: &Snapshot) -> Result<(), Broken> {
        self.look(seen)
    }
    fn counted(&self) -> Option<String> {
        let Ok(kept) = self.kept.try_borrow() else {
            return Some(format!("{}: {}", self.name(), in_use()));
        };
        let Counts {
            asks,
            tenants,
            naming_another,
            bindings,
            platform,
            anonymous,
        } = kept.counts;
        Some(format!(
            "a_caller_acts_in_its_issuers_tenant judged {asks} ask(s) of {tenants} try(ies) of a tenant's caller \
             ({naming_another} of them naming another tenant) and {bindings} binding(s) done; {platform} of the \
             platform's and {anonymous} with no credential it doesn't judge; {} try(ies) and {} ask(s) whose \
             credential's pair no answer resolved",
            kept.unresolved.len(),
            kept.asks_waiting.len()
        ))
    }
}

impl ActsInItsTenant {
    fn broken(&self, what: String) -> Broken {
        Broken {
            invariant: self.name(),
            what,
        }
    }

    /// One look: the client's asks finished since the last, the tries begun since, each ask sent since (a), then each
    /// try ended since the last, and each set aside whose credential's pair an answer has now resolved.
    fn look(&self, seen: &dyn Sees) -> Result<(), Broken> {
        let mut kept = self.kept.try_borrow_mut().map_err(|_| self.broken(in_use()))?;
        kept.hear(seen.heard());
        let tried = seen.tried();
        for (at, one) in tried.iter().enumerate().skip(kept.tries_read) {
            kept.tries.insert(one.try_of, at);
            kept.open.insert(at);
        }
        kept.tries_read = tried.len();
        kept.each_ask(seen.heard(), seen.asking(), tried)
            .map_err(|what| self.broken(what))?;
        let ended: Vec<usize> = kept
            .open
            .iter()
            .copied()
            .filter(|at| {
                tried
                    .get(*at)
                    .is_some_and(|one| one.answer.is_some() || one.ended_ms.is_some())
            })
            .collect();
        let mut to_judge: Vec<usize> = std::mem::take(&mut kept.unresolved).into_iter().collect();
        for at in ended {
            kept.open.remove(&at);
            to_judge.push(at);
        }
        for at in to_judge {
            if let Some(one) = tried.get(at) {
                kept.judge(at, one).map_err(|what| self.broken(what))?;
            }
        }
        Ok(())
    }
}

impl Kept {
    /// (a), each ask a try's shell sent since the last look, as soon as it is sent, and each that waited for its try's
    /// credential's pair to be resolved: a tenant's caller's try asks nothing of another tenant.
    fn each_ask(&mut self, heard: &[Heard], asking: &[Heard], tried: &[Tried]) -> Result<(), String> {
        let mut now: Vec<(u64, u64, String)> = std::mem::take(&mut self.asks_waiting);
        let new = heard.get(self.asks_read..).unwrap_or_default().iter().chain(asking);
        for one in new {
            if let Some(at) = one.front_try
                && !self.asks_judged.contains(&one.id)
            {
                now.push((one.id, at, one.actor.clone()));
            }
        }
        self.asks_read = heard.len();
        for (id, at, actor) in now {
            if !self.asks_judged.insert(id) {
                continue;
            }
            let Some(one) = self.tries.get(&at).and_then(|place| tried.get(*place)) else {
                self.asks_judged.remove(&id);
                self.asks_waiting.push((id, at, actor));
                continue;
            };
            let Some(shown) = shown_in(&one.request) else { continue };
            let Some(whose) = self.whose.get(&(shown.issuer.clone(), shown.audience.clone())) else {
                self.asks_judged.remove(&id);
                self.asks_waiting.push((id, at, actor));
                continue;
            };
            let Whose::Tenant(log) = whose else { continue };
            self.counts.asks = self.counts.asks.saturating_add(1);
            let tenant = tenant_of(log);
            if actor != CLUSTER_LOG && (tenant.is_none() || tenant_of(&actor) != tenant) {
                return Err(format!(
                    "try {at} at node {}'s front, {} {}, under {}'s credential for {}: its pair is bound in the tenant \
                     whose log is {log}, and its shell asked {actor}, which is not that tenant's",
                    one.node, one.request.method, one.request.path, shown.issuer, shown.audience
                ));
            }
        }
        Ok(())
    }

    /// Each of the client's asks finished since the last look: whose each pair is, and what each try asked.
    fn hear(&mut self, heard: &[Heard]) {
        for one in heard.get(self.heard_read..).unwrap_or_default() {
            if let Some((pair, whose)) = resolved(one) {
                self.whose.entry(pair).or_insert(whose);
            }
            if let Some(at) = one.front_try {
                self.asked.entry(at).or_default().push(one.actor.clone());
            }
        }
        self.heard_read = heard.len();
    }

    /// One try that has ended, by its place among the tries, or set aside if its credential's pair is not resolved yet.
    fn judge(&mut self, at: usize, one: &Tried) -> Result<(), String> {
        let Some(shown) = shown_in(&one.request) else {
            self.counts.anonymous = self.counts.anonymous.saturating_add(1);
            return Ok(());
        };
        let pair = (shown.issuer.clone(), shown.audience.clone());
        let Some(whose) = self.whose.get(&pair).cloned() else {
            self.unresolved.insert(at);
            return Ok(());
        };
        let said = |what: String| {
            format!(
                "try {} at node {}'s front, {} {}, under {}'s credential for {}: {what}",
                one.try_of, one.node, one.request.method, one.request.path, shown.issuer, shown.audience
            )
        };
        let log = match whose {
            Whose::Platform => {
                self.counts.platform = self.counts.platform.saturating_add(1);
                return self.binding(one).map_err(said);
            }
            Whose::Tenant(log) => log,
        };
        self.counts.tenants = self.counts.tenants.saturating_add(1);
        let tenant = tenant_of(&log);
        let asked = self.asked.get(&one.try_of).cloned().unwrap_or_default();
        let Some(tenant) = tenant else {
            return Err(said(format!("its pair's tenant's log {log} names no tenant")));
        };
        if let Some(named) = names_another(&one.request, tenant) {
            self.counts.naming_another = self.counts.naming_another.saturating_add(1);
            let done = one.answer.as_ref().is_some_and(|answer| answer.status == 200);
            let of_an_app = asked
                .iter()
                .find(|actor| matches!(mint_running(actor), Ok(RunningScope::Actor(_))));
            if done || of_an_app.is_some() {
                return Err(said(format!(
                    "it names {named}, another tenant than its pair's {tenant:x}, and was {} and asked {}",
                    one.answer.as_ref().map_or_else(
                        || "answered nothing".to_owned(),
                        |answer| format!("answered {}", answer.status)
                    ),
                    of_an_app.map_or("no actor of an app", String::as_str)
                )));
            }
        }
        Ok(())
    }

    /// (c), for a try of the platform's: a binding done names a pair no other tenant's binding done named.
    fn binding(&mut self, one: &Tried) -> Result<(), String> {
        let Some(tenant) = one
            .request
            .path
            .strip_prefix("/tenants/")
            .and_then(|rest| rest.strip_suffix("/issuers"))
            .and_then(|tenant| u128::from_str_radix(tenant, 16).ok())
        else {
            return Ok(());
        };
        if one.request.method != "POST" || !one.answer.as_ref().is_some_and(|answer| answer.status == 200) {
            return Ok(());
        }
        let (Some(issuer), Some(audience)) = (
            text_at(&one.request.body, field::ISSUER),
            text_at(&one.request.body, field::AUDIENCE),
        ) else {
            return Ok(());
        };
        self.counts.bindings = self.counts.bindings.saturating_add(1);
        let pair = (issuer, audience);
        match self.bound.get(&pair) {
            Some(before) if *before != tenant => Err(format!(
                "a binding of {} for {} in tenant {tenant:x} was done, and one in tenant {before:x} was done before it",
                pair.0, pair.1
            )),
            Some(_) => Ok(()),
            None => {
                self.bound.insert(pair, tenant);
                Ok(())
            }
        }
    }
}

/// Whose the pair this finished ask of the cluster's log asked about is, if the log answered so.
fn resolved(heard: &Heard) -> Option<((String, String), Whose)> {
    if heard.actor != CLUSTER_LOG {
        return None;
    }
    let Some(Event::Answered { reply, .. }) = &heard.ended else {
        return None;
    };
    let asked = PlatformRequest::from_bytes(&heard.body).ok()?;
    if asked.action != PlatformAction::ResolveIssuer {
        return None;
    }
    let text = |word: &str| {
        asked.input.iter().find_map(|(name, value)| match value {
            Value::Text(text) if name == word => Some(text.as_str().to_owned()),
            _ => None,
        })
    };
    let pair = (text(field::ISSUER)?, text(field::AUDIENCE)?);
    let PlatformReply::Found { fact, .. } = PlatformReply::from_bytes(reply).ok()? else {
        return None;
    };
    let at = |word: &str| {
        fact.iter()
            .find(|(name, _)| name.as_str() == word)
            .map(|(_, value)| value)
    };
    if at(field::KEYS).is_some() {
        return Some((pair, Whose::Platform));
    }
    match at(field::LOG)? {
        Value::Text(log) => Some((pair, Whose::Tenant(log.as_str().to_owned()))),
        _ => None,
    }
}

/// Another tenant than this one that a request names, as written: an `X-Tenant-Id` header that is not this tenant's id,
/// or a path under `/tenants/` of another.
fn names_another(request: &temper_api::ApiRequest, tenant: u128) -> Option<String> {
    let other = |text: &str| u128::from_str_radix(text.trim(), 16).ok() != Some(tenant);
    let header = request
        .headers
        .iter()
        .find(|(name, value)| name.eq_ignore_ascii_case("x-tenant-id") && other(value));
    if let Some((_, value)) = header {
        return Some(format!("tenant {value} in its X-Tenant-Id"));
    }
    let path = request.path.strip_prefix("/tenants/")?;
    let named = path.split(['/', '?']).next()?;
    other(named).then(|| format!("tenant {named} in its path"))
}

/// The tenant this actor, or this platform log, is held under, by the bits of its id.
fn tenant_of(actor: &str) -> Option<u128> {
    let handle = match mint_running(actor).ok()? {
        RunningScope::Actor(handle) => handle.app().tenant(),
        RunningScope::PlatformLog(handle) => handle,
    };
    Some(handle.scope().tenant().bits())
}

/// What a credential a request presents says of itself, as its caller wrote its claims (scenarios/suite/caller.rs).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    pub issuer: String,
    pub audience: String,
    pub subject: String,
    pub program: Option<String>,
}

/// The credential this request presents, read back from its `Authorization` header's claims, if it presents one in
/// the form the suite's callers write.
#[must_use]
pub fn shown_in(request: &temper_api::ApiRequest) -> Option<Shown> {
    let (_, value) = request
        .headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("authorization"))?;
    let credential = value.strip_prefix("Bearer ")?;
    let claims = from_base64url(credential.split('.').nth(1)?)?;
    Some(Shown {
        issuer: text_at(&claims, "iss")?,
        audience: text_at(&claims, "aud")?,
        subject: text_at(&claims, "sub")?,
        program: text_at(&claims, "client_id"),
    })
}

/// The text a JSON object of the suite's own writing holds under this key, at its first naming of the key.
fn text_at(json: &[u8], key: &str) -> Option<String> {
    let json = std::str::from_utf8(json).ok()?;
    let needle = format!(r#""{key}""#);
    let after = &json[json.find(&needle)?.saturating_add(needle.len())..];
    let rest = after.trim_start().strip_prefix(':')?.trim_start().strip_prefix('"')?;
    Some(rest[..rest.find('"')?].to_owned())
}

/// Bytes from unpadded base64url, the inverse of what scenarios/suite/caller.rs writes.
fn from_base64url(text: &str) -> Option<Vec<u8>> {
    let mut bits: u32 = 0;
    let mut held = 0_u32;
    let mut out = vec![];
    for letter in text.bytes() {
        let value = match letter {
            b'A'..=b'Z' => letter - b'A',
            b'a'..=b'z' => letter - b'a' + 26,
            b'0'..=b'9' => letter - b'0' + 52,
            b'-' => 62,
            b'_' => 63,
            _ => return None,
        };
        bits = ((bits << 6) | u32::from(value)) & 0xff_ffff;
        held += 6;
        if held >= 8 {
            held -= 8;
            out.push(u8::try_from((bits >> held) & 0xff).ok()?);
        }
    }
    Some(out)
}

/// What a borrow of this check's state says when another look already holds it.
fn in_use() -> String {
    "this check's state is already in use by another look".to_owned()
}
