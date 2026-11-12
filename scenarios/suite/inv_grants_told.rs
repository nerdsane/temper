//! What an app's control actor tells of each grant it is asked to give or take holds to what it told of that grant
//! before. That is S-COMMIT-02's closed typed outcome, which never claims more than the kernel knows, read on the grants
//! routes' outcomes (temper-api's `GRANT_OUTCOMES`): a grant given is held until it is taken; a give of one its holder
//! already holds changes nothing and is refused as no change (S-POLICY-03, Sesh's reading, decision 157); a take of one
//! held goes through, and a take of one not held is refused as no such grant; and a role the app's bundle does not
//! declare is refused as no grant it can give, and its take as no such grant. An ask told nothing of, which may have
//! run, leaves a grant held after a give and not held after a take, and unknown otherwise, until the next answer; one
//! told it never ran changes nothing. A commit under a key the actor committed before is that move's repeat, its first
//! receipt (S-COMMIT-03), and no second give or take.
//!
//! It names no SPEC promise in `covers` until a plant registered against it is caught within the seeds the background
//! checks run (run/unit-notes/new-dst-design.md): its covers line, S-COMMIT-02 by route dst with owner B, lands with
//! that plant, the plant writer's.
//!
//! It reads only the asks the one client heard of an app's control actor, the platform's gives and takes among them
//! (the storm's grant step, `Run::a_grant`), each once, in the order their ends were heard: what the client heard is
//! only ever added to (`HeardLog`), and one grant's asks are made one after another. Which refusal is "no change" is
//! production's own mapping of a refusal to its answer (`temper_api::refusal::of_control`, code `no_change`), so the
//! kernel's no-change refusal (DST-FINDINGS 204's fix) counts here when it lands, and before then no refusal does. No
//! grant changes a decision of the storm's apps until the ledger's roles join; this holds the grants themselves.
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;

use temper_ir::kinds::policy::Grantable;
use temper_kernel::control::{ControlRefusal, ControlReply, ControlRequest, GrantAsked};
use temper_kernel::outcome::CallEnded;
use temper_sim::Event;

use super::invariant::{Broken, Heard, Invariant, Observed, Sees, Snapshot, SpecId};

#[derive(Debug, Default)]
pub struct GrantsHeldAsTold {
    kept: Mutex<Kept>,
}

/// What the looks so far carry: how many finished asks they read, what each grant is as told, and each key a give or
/// take committed under, by its control actor.
#[derive(Debug, Default)]
struct Kept {
    looked: usize,
    held: BTreeMap<(String, String), Held>,
    committed: BTreeSet<(String, String)>,
}

/// What the control actor has told of a grant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Held {
    /// Given, and not taken since.
    Yes,
    /// Never given, or taken since.
    No,
    /// Told nothing of the last give or take, which may have run.
    Unknown,
}

/// How one ask of a give or take ended, as its client heard it.
enum Told {
    Committed,
    Refused(ControlRefusal),
    /// It never ran.
    NeverRan,
    /// Nothing that says whether it ran.
    Nothing,
    /// Another reply than a commit or a refusal.
    Other(String),
}

impl Invariant for GrantsHeldAsTold {
    fn name(&self) -> &'static str {
        "grants_held_as_told"
    }
    fn covers(&self) -> &'static [SpecId] {
        &[]
    }
    fn check(&self, seen: &Observed<'_>) -> Result<(), Broken> {
        self.judge(seen)
    }
    fn at_the_end(&self, seen: &Snapshot) -> Result<(), Broken> {
        self.judge(seen)
    }
}

impl GrantsHeldAsTold {
    /// Each finished ask no look has read, held to what was told of its grant before.
    fn judge(&self, seen: &dyn Sees) -> Result<(), Broken> {
        let broken = |what: String| Broken {
            invariant: self.name(),
            what,
        };
        let mut kept = self
            .kept
            .lock()
            .map_err(|_| broken("a check before this one panicked".to_owned()))?;
        let heard = seen.heard();
        let from = kept.looked;
        for one in heard.get(from..).unwrap_or_default() {
            let Ok(asked @ (ControlRequest::Give { .. } | ControlRequest::Take { .. })) =
                ControlRequest::from_bytes(&one.body)
            else {
                continue;
            };
            let (gives, grant, key) = match &asked {
                ControlRequest::Give { grant, key, .. } => (true, grant, key),
                ControlRequest::Take { grant, key, .. } => (false, grant, key),
                _ => continue,
            };
            let told = told(one);
            if matches!(told, Told::Committed) && !kept.committed.insert((one.actor.clone(), key.clone())) {
                // A repeat under its key: its first receipt, not a second give or take.
                continue;
            }
            let what = if gives { "give" } else { "take" };
            let declared = declares(seen, &one.actor, grant);
            let at = (one.actor.clone(), grant_key(grant));
            let was = kept.held.get(&at).copied().unwrap_or(Held::No);
            let wrong = |why: String| {
                broken(format!(
                    "{}: a {what} of {:?} to {} was {}, where {why}",
                    one.actor,
                    grant.gives,
                    grant.holder.as_str(),
                    told_words(&told)
                ))
            };
            let now = match (gives, declared, &told, was) {
                (_, _, Told::Other(reply), _) => {
                    return Err(wrong(format!(
                        "a give or take is answered a commit or a refusal, not {reply}"
                    )));
                }
                (_, _, Told::NeverRan, held) => held,
                // A role the bundle does not declare is never given, and so never there to take.
                (_, false, Told::Nothing, held) => held,
                (true, false, Told::Refused(ControlRefusal::BadGrant), held)
                | (false, false, Told::Refused(ControlRefusal::NoSuchGrant), held) => held,
                (_, false, ..) => {
                    return Err(wrong(
                        "the app's bundle declares no such role, so it is no grant to give or take".to_owned(),
                    ));
                }
                // Told nothing, a give may have gone through and a take may have: neither takes away what a give
                // adds, nor adds what a take takes away.
                (true, true, Told::Nothing, Held::Yes) => Held::Yes,
                (false, true, Told::Nothing, Held::No) => Held::No,
                (_, true, Told::Nothing, _) => Held::Unknown,
                (true, true, Told::Committed, Held::No | Held::Unknown) => Held::Yes,
                (true, true, Told::Committed, Held::Yes) => {
                    return Err(wrong(
                        "its holder held that grant already, as told before: a give of a grant its holder holds \
                         changes nothing and is refused as no change (S-POLICY-03, decision 157; DST-FINDINGS 204)"
                            .to_owned(),
                    ));
                }
                (true, true, Told::Refused(reason), Held::Yes | Held::Unknown) if is_no_change(reason) => Held::Yes,
                (false, true, Told::Committed, Held::Yes | Held::Unknown) => Held::No,
                (false, true, Told::Refused(ControlRefusal::NoSuchGrant), Held::No | Held::Unknown) => Held::No,
                (_, true, _, _) => return Err(wrong(format!("it had been told that grant was {was:?}"))),
            };
            kept.held.insert(at, now);
        }
        kept.looked = heard.len();
        Ok(())
    }
}

/// How this ask ended, as its client heard it.
fn told(one: &Heard) -> Told {
    match one.ended.as_ref() {
        Some(Event::Answered { reply, .. }) => match ControlReply::from_bytes(reply) {
            Ok(ControlReply::Committed { .. }) => Told::Committed,
            Ok(ControlReply::Refused { reason }) => Told::Refused(reason),
            Ok(other) => Told::Other(format!("{other:?}")),
            Err(why) => Told::Other(format!("a reply that does not read: {why:?}")),
        },
        Some(event) => match event.call_ended() {
            Some((_, CallEnded::NeverRan)) => Told::NeverRan,
            _ => Told::Nothing,
        },
        None => Told::Nothing,
    }
}

/// The words for how an ask ended.
fn told_words(told: &Told) -> String {
    match told {
        Told::Committed => "committed".to_owned(),
        Told::Refused(reason) => format!("refused, {reason:?}"),
        Told::NeverRan => "told it never ran".to_owned(),
        Told::Nothing => "told nothing".to_owned(),
        Told::Other(reply) => format!("answered {reply}"),
    }
}

/// Whether this grant is one the bundle of the control actor's app can give: a role or a group only if that bundle, as
/// the storm loaded it, declares it; any other grant always.
fn declares(seen: &dyn Sees, control: &str, grant: &GrantAsked) -> bool {
    let app = seen.app_served(control);
    match &grant.gives {
        Grantable::Role(role) => app.is_some_and(|app| app.policy.roles.iter().any(|one| *one == role.0)),
        Grantable::Group(group) => app.is_some_and(|app| app.policy.groups.iter().any(|one| *one == group.0)),
        Grantable::ConsequenceClass(_) | Grantable::KeyUse { .. } | Grantable::Ownership | Grantable::Approver => true,
    }
}

/// Which grant this is, by its holder, what it gives and how far it reaches.
fn grant_key(grant: &GrantAsked) -> String {
    format!("{} {:?} {:?}", grant.holder.as_str(), grant.gives, grant.scope)
}

/// Whether production answers this refusal as no change (`no_change`), by its own mapping of a refusal to its answer.
fn is_no_change(reason: &ControlRefusal) -> bool {
    let answer = temper_api::refusal::of_control(reason);
    std::str::from_utf8(&answer.body).is_ok_and(|body| body.contains(r#""code":"no_change""#))
}
