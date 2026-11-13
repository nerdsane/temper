//! Callers who ask across what they may ask, through a node's front as any HTTP client does: production's shell loop at
//! a node's front, the credential its tenant's issuer signs (or the platform's), and nothing of the suite's past the
//! front (front.rs). What each is answered, and what it changes or doesn't, is for the suite's invariants to judge, by
//! what an observer sees; nothing here judges it, and none of it ends the run.
//!
//! After a storm step that drew a caller's request, once the storm's setup is over (`Draws::begin`), a stream of its own
//! draws whether one caller asks across too, and how, from that request's move (its app, record, action and input), so
//! no draw of the storm's own moves, and nothing of the setup: each kind names the SPEC promise whose planted defect it
//! lets a judge reach. Each is under a key of its own, `across-<n>`, never one of the storm's own (`storm-<n>`). What
//! they sent and how each was answered is one line of the seed's report on stderr (`Draws::said`).
//! - Another tenant's person, signed by that tenant's issuer, asks the move at its app's path (S-AUTH-02: "the request
//!   then acts only in that tenant"; S-TENANT-07).
//! - The move's own tenant's person asks it with an `X-Tenant-Id` that names another tenant of the run (S-AUTH-02, its
//!   planted defect: "take the request's tenant from the X-Tenant-Id header instead of the verified issuer").
//! - Another tenant's person asks it with an `X-Tenant-Id` that names the move's own tenant (S-AUTH-02, the same:
//!   "a token from tenant A's issuer with tenant B's header must be refused or act in A, never touch B").
//! - The move's own tenant's person asks it with an `X-Acting-For` naming another person, by the id the front told that
//!   person (`POST /api/authorize`) (S-AUTH-01, its planted defect: "copy an X-Acting-For header ... into the move's
//!   acting_for").
//! - A person of the move's own tenant whose subject starts `service:` asks it (S-AUTH-08, its planted defect: "read a
//!   credential id that starts with "service:" as a kernel principal").
//! - The platform binds one made tenant's issuer, which its own tenant already bound, to another (S-AUTH-02's variant:
//!   "bind one issuer and audience in two tenants, and the second binding must be refused"), once for each such pair.
//!
//! Each is a request of its own, under a key of its own, its tries by the one client's rule as the storm's own callers'
//! are (`Run::at_a_front`). Not here yet: two tenants binding one pair at once, an agent of a binding that doesn't sign
//! people in, and two apps of one tenant that declare one type's name (S-TENANT-02), which needs an app the install path
//! makes beside the storm's own.
use std::collections::{BTreeMap, BTreeSet};

use temper_sim::{Failure, Request, Schedule};

use super::apps;
use super::caller::Claims;
use super::front;
use super::storm::{self, Made, Run};
use crate::client::To;

/// One storm request in this many is followed by a caller asking across: a storm draw. Each runs to its end inside its
/// storm step, under the seed's faults, so more would reshape the storm's own run (the lead, 13 November).
const ONE_IN: usize = 8;

/// How a caller asks across, each as likely.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum CrossKind {
    AnotherTenantsPerson,
    NamingAnotherTenant,
    AnotherTenantsPersonNamingThis,
    ActingForAnother,
    AServiceSubject,
    BindingAnothersIssuer,
}

/// Every kind, each as likely.
const KINDS: [CrossKind; 6] = [
    CrossKind::AnotherTenantsPerson,
    CrossKind::NamingAnotherTenant,
    CrossKind::AnotherTenantsPersonNamingThis,
    CrossKind::ActingForAnother,
    CrossKind::AServiceSubject,
    CrossKind::BindingAnothersIssuer,
];

/// The header a request names a tenant by, and the one it names whom it acts for: names, as v1's callers sent them.
const TENANT_HEADER: &str = "X-Tenant-Id";
const ACTING_FOR_HEADER: &str = "X-Acting-For";
/// What the subject of a person who looks like a service starts with (L2-125): a name.
const SERVICE: &str = "service:";

/// What the draws have to go on, from a stream of the seed's own.
#[derive(Debug)]
pub struct Draws {
    draw: Schedule,
    /// How many requests across have been asked, for each one's key.
    asked: u64,
    /// Each pair of made tenants, by their places in `Run::made`, whose first's issuer the platform has asked to bind to
    /// the second.
    bound: BTreeSet<(usize, usize)>,
    /// Whether the storm's own steps have begun, its setup over: none asks across before.
    on: bool,
    /// How each request across was answered, by its kind: by the answer's status, or `none` for no answer.
    answered: BTreeMap<CrossKind, BTreeMap<String, u64>>,
}

impl Draws {
    #[must_use]
    pub fn of(seed: u64) -> Self {
        Self {
            draw: Schedule::stream(seed, "suite storm callers across"),
            asked: 0,
            bound: BTreeSet::new(),
            on: false,
            answered: BTreeMap::new(),
        }
    }

    /// The storm's setup is over: from now on a caller may ask across.
    pub const fn begin(&mut self) {
        self.on = true;
    }

    /// What the callers across sent and how each was answered, for the seed's report.
    #[must_use]
    pub fn said(&self) -> String {
        let each: Vec<String> = self
            .answered
            .iter()
            .map(|(kind, answers)| {
                let answers: Vec<String> = answers
                    .iter()
                    .map(|(status, count)| format!("{count}x {status}"))
                    .collect();
                format!("{kind:?} {}", answers.join(" "))
            })
            .collect();
        let sent: u64 = self.answered.values().flat_map(BTreeMap::values).sum();
        format!(
            "{sent} sent: {}",
            if each.is_empty() {
                "none".to_owned()
            } else {
                each.join(", ")
            }
        )
    }

    /// One more request across of this kind, answered so.
    fn heard(&mut self, kind: CrossKind, answer: Option<&temper_api::ApiAnswer>) {
        let status = answer.map_or_else(|| "none".to_owned(), |answer| answer.status.to_string());
        let count = self.answered.entry(kind).or_default().entry(status).or_default();
        *count = count.saturating_add(1);
    }
}

/// After the storm's own request: now and then a caller asks across, from that request's move.
pub fn now_and_then(run: &mut Run, request: &Request) -> Result<(), Failure> {
    if !run.across.on || run.across.draw.choose(ONE_IN) != 0 {
        return Ok(());
    }
    let kind = KINDS[run.across.draw.choose(KINDS.len())];
    let node = run
        .swarm
        .nodes
        .get(run.across.draw.choose(run.swarm.nodes.len().max(1)))
        .copied();
    let first = node.map_or(To::Any, To::Prefer);
    let other = run.across.draw.choose(run.made.len().max(1));
    run.across.asked = run.across.asked.saturating_add(1);
    let key = format!("across-{}", run.across.asked);
    let Some((own, app)) = made_of(run, &request.actor) else {
        return Ok(());
    };
    // Another made tenant than the move's own, if there is one.
    let other = (other != own)
        .then_some(other)
        .or_else(|| (0..run.made.len()).find(|at| *at != own));
    if kind == CrossKind::BindingAnothersIssuer {
        return bind_anothers(run, (first, &key), own, other);
    }
    let Some(asked) = storm::move_of(&request.body) else {
        return Ok(());
    };
    let (Some(body), Some(made)) = (apps::json_of(&asked.input), run.made.get(own).cloned()) else {
        return Ok(());
    };
    let path = apps::move_path(&app, asked.set.as_str(), asked.record.as_str(), asked.action.as_str());
    let person = apps::person_in(&asked.principal);
    let (signer, headers) = match kind {
        CrossKind::AnotherTenantsPerson | CrossKind::AnotherTenantsPersonNamingThis => {
            let Some(theirs) = other.and_then(|at| run.made.get(at)).cloned() else {
                return Ok(());
            };
            let named =
                (kind == CrossKind::AnotherTenantsPersonNamingThis).then(|| (TENANT_HEADER, made.tenant.clone()));
            ((theirs.clone(), storm::person_of(person, &theirs.tenant)), named)
        }
        CrossKind::NamingAnotherTenant => {
            let Some(theirs) = other.and_then(|at| run.made.get(at)) else {
                return Ok(());
            };
            let named = Some((TENANT_HEADER, theirs.tenant.clone()));
            ((made.clone(), storm::person_of(person, &made.tenant)), named)
        }
        CrossKind::ActingForAnother => {
            // Another person than the one who asks: person 0, the apps' maker, by the id the front told them, if the one
            // who asks is someone else; or else another tenant's.
            let theirs = if person == 0 {
                other
                    .and_then(|at| run.made.get(at))
                    .and_then(|made| made.person.clone())
            } else {
                made.person.clone()
            };
            let Some(theirs) = theirs else {
                return Ok(());
            };
            (
                (made.clone(), storm::person_of(person, &made.tenant)),
                Some((ACTING_FOR_HEADER, theirs)),
            )
        }
        CrossKind::AServiceSubject => (
            (
                made.clone(),
                format!("{SERVICE}{}", storm::person_of(person, &made.tenant)),
            ),
            None,
        ),
        CrossKind::BindingAnothersIssuer => return Ok(()),
    };
    let ((by, subject), header) = (signer, headers);
    let issuer = by.issuer;
    let request_of = move |now_ms: u64| {
        let credential = issuer.signed(&Claims::of(storm::AUDIENCE, &subject, now_ms));
        let mut asked = front::post(&path, &key, Some(&credential), &body);
        asked
            .headers
            .extend(header.iter().map(|(name, value)| ((*name).to_owned(), value.clone())));
        asked
    };
    let answer = run.at_a_front(first, Some(&request.actor), Box::new(request_of))?;
    run.across.heard(kind, answer.as_ref());
    Ok(())
}

/// The platform binds the issuer of another made tenant, which that tenant has already bound, to this one: once for
/// each pair. A tenant whose person has made an app has bound its issuer, since that person's credential verified.
fn bind_anothers(run: &mut Run, (first, key): (To, &str), own: usize, other: Option<usize>) -> Result<(), Failure> {
    let Some(theirs) = other else {
        return Ok(());
    };
    let (Some(made), Some(bound)) = (run.made.get(own).cloned(), run.made.get(theirs).cloned()) else {
        return Ok(());
    };
    if bound.apps.is_empty() || !run.across.bound.insert((theirs, own)) {
        return Ok(());
    }
    let path = format!("/tenants/{}/issuers", made.tenant);
    let body = bound.issuer.binding(storm::AUDIENCE);
    let (platform, key) = (run.platform.clone(), key.to_owned());
    let request_of = move |now_ms: u64| {
        let credential = platform.signed(&Claims::of("platform", "operator", now_ms));
        front::post(&path, &key, Some(&credential), &body)
    };
    let answer = run.at_a_front(first, None, Box::new(request_of))?;
    run.across.heard(CrossKind::BindingAnothersIssuer, answer.as_ref());
    Ok(())
}

/// The made tenant this actor's app is of, by its place in `Run::made`, and its app's id, as the API named them.
fn made_of(run: &Run, actor: &str) -> Option<(usize, String)> {
    let hex = |id: &str| u128::from_str_radix(id, 16).ok();
    run.made.iter().enumerate().find_map(|(at, made): (usize, &Made)| {
        let (_, id) = made.apps.iter().find(|(_, id)| {
            let place = hex(&made.tenant)
                .zip(hex(id))
                .map(|(tenant, app)| apps::Place { tenant, app });
            place.is_some_and(|place| actor.starts_with(&place.actor("")))
        })?;
        Some((at, id.clone()))
    })
}
