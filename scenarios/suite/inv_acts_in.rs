//! A caller acts only in the tenant its credential's issuer is bound in (S-AUTH-02): "A credential counts only when its
//! signature verifies against an issuer bound to one tenant (an issuer and audience pair is bound in at most one
//! tenant ...), or against the platform issuer ..., and the request then acts only in that tenant, or only as the
//! platform, and is refused if a header, path, body or field names another". Written from S-AUTH-02's words, and from
//! S-TENANT-07's "nothing one tenant does ... changes another tenant's records, decisions, answers" for a request.
//!
//! It reads what each caller sent at a node's front and was shown (`Sees::tried`), what each try's shell asked
//! (`Heard::front_try`), and the issuer bindings as the platform logs hold them, on every node that serves one: the
//! cluster's log's claim of each pair, which names the tenant and its log, and the issuer the cluster recorded at its
//! first start; and each tenant's log's bindings. What the cluster's log answered a shell of a pair (`ResolveIssuer`)
//! counts too. A platform log is read, while the run goes on, after each transition that a commit or a restore changed
//! it in (decision 208: `Seen::shown`, `unread::Changed`), and at the run's end on every node that serves one. A pair
//! is a tenant's if a claim of it names that tenant; else the platform's if its issuer is the one the cluster recorded;
//! else not known yet, and what turns on it waits for a later look:
//!
//! - (a) A try whose credential's pair is a tenant's asks nothing of another tenant's platform log or actors: every ask
//!   its shell makes is of the cluster's log, or of that tenant's, judged at the first look after it is sent.
//! - (a') A try reads its own credential's pair's binding (`ReadBinding`) only in the log of the tenant whose claim
//!   names it: never in another's, and never for a pair no tenant claims, the platform's own among them.
//! - (b) A try whose credential's pair is a tenant's, and whose request names another tenant (an `X-Tenant-Id` header
//!   that is not that tenant's id, or a path under `/tenants/<another>`), is not done (no 200), and its shell asks no
//!   actor of any app, of the asks finished and those still going on when the try ends.
//! - (c) A pair is bound in at most one tenant: no two tenants' logs hold a binding of it, and no two of the platform's
//!   binding requests, for two tenants, that name it are both done (200).
//!
//! What it doesn't judge, and why:
//! - a try with no credential: an anonymous caller acts in the tenant that owns the route, and the storm calls no
//!   declared route yet;
//! - a credential whose pair is not known by the run's end (counted, not judged), and a credential that is not one (it is
//!   refused, and that is the door's to say);
//! - the platform's own tries, but for (a'), since they act in whichever tenant their route names;
//! - a body or a field that names another tenant: (b) reads a request's `X-Tenant-Id` header and its path only;
//! - a refusal as such: (b) holds a try that names another tenant to "not done" (no 200) and no ask of an app's actor,
//!   since under faults an answer may be a 503 that tells its caller nothing;
//! - that a binding claims its pair in the cluster's log before it commits, and commits only while it holds that claim:
//!   (c) holds what the logs hold after, and two tenants binding one pair at once is not drawn yet;
//! - that no module receives a caller's raw credential;
//! - a binding's two marks: that without "signs people in" a credential verified against it yields only an agent, and
//!   that only with "manages apps" may an agent verified against it act for a person in the moves that make, change and
//!   delete an app. It reads no binding's marks, and every storm binding signs people in.
//!
//! A platform log a look can't read, and every platform log of a node whose disk a fault changed where it lay, is read
//! again at every later look, and one that never read again by the run's end breaks this. It reads the issuer and
//! audience a credential presents from its claims, as the caller wrote them (scenarios/suite/caller.rs); whether its
//! signature verifies is the door's.
//!
//! plantwriter-2's plant of S-AUTH-02's own defect, the request's tenant taken from its `X-Tenant-Id` header instead of
//! the verified issuer's binding (held on work/suite-plants-2-auth), broke it first on storm seed 6 at 61de4d1e2, and on
//! none of seeds 0, 1, 2, 6, 16, 35, 54 and 56 at e60b278ae, where seed 6's one try naming another tenant was answered
//! 503 under the seed's faults: (b) waits on tries naming another tenant, which the storm sends on few seeds. It names
//! S-AUTH-02 in `covers()` on v2-dst-claims's plant (plants/S-AUTH-02/a-node-answers-whose-from-the-first-claim-it-kept),
//! a node's kept answer to "whose is this pair" taken from the first claim it kept, not the one for the pair asked, so a
//! tenant's caller has its binding read in another tenant's log: (a') broke first on each of the tenants storm's clean
//! seeds 0 to 3 at f53e94bf, on a sign-in's `POST /apps` (`temper-v2 plant`, 21 November). What that plant shows is
//! (a) and (a'); (b) and (c) are judged and have no plant behind them yet.
//! check = "tenants_and_sign_in_hold_through_a_storm"
//! invariant = "a_caller_acts_in_its_issuers_tenant"
//! covers = ["S-AUTH-02"] owner = "suite-tenant-auth"
//! route = "dst"
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use temper_ir::values::Value;
use temper_kernel::commit::CommitRecord;
use temper_kernel::platform::{CLUSTER_LOG, PlatformAction, PlatformReply, PlatformRequest, field};
use temper_kernel::scope::{RunningScope, mint_running};
use temper_sim::Event;

use super::invariant::{Broken, FrontTry, Heard, Invariant, LogUnread, Observed, Seen, Sees, Snapshot, SpecId};
use super::unread::Changed;

#[derive(Debug, Default)]
pub struct ActsInItsTenant {
    kept: RefCell<ActsSoFar>,
    /// Which platform logs a look reads (decision 208): while the run goes on, each a commit or a restore of the
    /// transition changed, and at the run's end each every node has a place for.
    changed: Changed,
}

/// What a look carries to the next.
#[derive(Debug, Default)]
struct ActsSoFar {
    /// Whose each pair is, as the cluster's log answered, by issuer and audience.
    whose: BTreeMap<(String, String), Whose>,
    /// Each pair's claim as the cluster's log holds it, by issuer and audience: the claiming tenant's log.
    claims: BTreeMap<(String, String), String>,
    /// The issuer the cluster recorded at its first start, as its log holds it.
    platform_issuer: Option<String>,
    /// Each pair bound in a tenant's log, with each tenant, by its id's bits, whose log holds a binding of it.
    bindings: BTreeMap<(String, String), BTreeSet<u128>>,
    /// Each node's platform log, as a look last read it: its rows, each as the node holds it.
    platform_logs: BTreeMap<(u64, String), ActsRows>,
    /// Each node's platform log a look could not read since, with why.
    platform_unread: BTreeMap<(u64, String), String>,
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
    asks_waiting: Vec<AskWaiting>,
    asks_read: usize,
    /// Each try ended whose credential's pair no answer has resolved yet, by its place in `Sees::tried`.
    unresolved: BTreeSet<usize>,
    /// Each binding the platform was told was done, by its pair, with the tenant it named.
    bound: BTreeMap<(String, String), u128>,
    counts: ActsCounts,
}

/// One node's platform log as a look last read it: its rows, each as the node holds it.
type ActsRows = Vec<(Vec<u8>, Vec<u8>)>;

/// An ask sent, by its id, the try that asked it, its actor and its body, waiting for its try's pair to be known.
type AskWaiting = (u64, u64, String, Vec<u8>);

/// Whose a pair is, as the cluster's log answered.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Whose {
    /// A tenant's, by its platform log's name.
    TenantsLog(String),
    /// The platform issuer's.
    Platform,
}

/// How much it judged, for the seed's report.
#[derive(Clone, Copy, Debug, Default)]
struct ActsCounts {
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
        &["S-AUTH-02"]
    }
    fn saw(&self, new: &Seen<'_>, now: &Observed<'_>) -> Result<(), Broken> {
        self.look(Some(new), now)
    }
    fn check(&self, _seen: &Observed<'_>) -> Result<(), Broken> {
        Ok(())
    }
    fn at_the_end(&self, seen: &Snapshot) -> Result<(), Broken> {
        self.look(None, seen)?;
        let kept = self.kept.try_borrow().map_err(|_| self.broken(in_use()))?;
        match kept.platform_unread.iter().next() {
            Some(((node, log), why)) => Err(self.broken(format!(
                "{log} on node {node}: its log never read again before the run's end, so its bindings were never read: \
                 {why}"
            ))),
            None => Ok(()),
        }
    }
    fn judged(&self) -> Vec<(&'static str, u64)> {
        let Ok(kept) = self.kept.try_borrow() else {
            return vec![];
        };
        let counts = kept.counts;
        vec![
            ("asks of a tenant's caller's tries", counts.asks),
            ("tries naming another tenant", counts.naming_another),
            ("bindings done", counts.bindings),
        ]
    }
    fn counted(&self) -> Option<String> {
        let Ok(kept) = self.kept.try_borrow() else {
            return Some(format!("{}: {}", self.name(), in_use()));
        };
        let ActsCounts {
            tenants,
            platform,
            anonymous,
            ..
        } = kept.counts;
        Some(format!(
            "{tenants} try(ies) of a tenant's caller ended, of which only those naming another tenant are judged at \
             their end; {platform} try(ies) of the platform's and {anonymous} with no credential it doesn't judge; {} \
             try(ies) and {} ask(s) whose credential's pair no answer resolved",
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

    /// One look: the platform logs a commit or a restore of this transition changed (`new`, decision 208), or at the
    /// run's end each every node serves, and each kept from an earlier look; the client's asks finished since the last,
    /// the tries begun since, each ask sent since (a), then each try ended since the last, and each set aside whose
    /// credential's pair an answer has now resolved.
    fn look(&self, new: Option<&Seen<'_>>, seen: &dyn Sees) -> Result<(), Broken> {
        let mut kept = self.kept.try_borrow_mut().map_err(|_| self.broken(in_use()))?;
        let to_read = self.changed.to_read(new, seen).map_err(|what| self.broken(what))?;
        kept.read_platform_logs(seen, to_read, (new.is_some(), &self.changed))
            .map_err(|what| self.broken(what))?;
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
                kept.judge((at, one), seen.asking()).map_err(|what| self.broken(what))?;
            }
        }
        Ok(())
    }
}

impl ActsSoFar {
    /// Whose this pair is: a tenant's if a claim of it in the cluster's log names that tenant, or an answer of that log
    /// a shell heard did; else the platform's if its issuer is the one the cluster recorded; else not known yet.
    fn whose_is(&self, issuer: &str, audience: &str) -> Option<Whose> {
        let pair = (issuer.to_owned(), audience.to_owned());
        if let Some(log) = self.claims.get(&pair) {
            return Some(Whose::TenantsLog(log.clone()));
        }
        if let Some(whose) = self.whose.get(&pair) {
            return Some(whose.clone());
        }
        (self.platform_issuer.as_deref() == Some(issuer)).then_some(Whose::Platform)
    }

    /// Each node's platform logs, the cluster's and each tenant's, among these (`changed`, `Changed::to_read`), as the
    /// node serves them now: the rows past those read before, each read for what it holds of issuers and bindings, (c)
    /// held for each binding read. One that does not read is kept and read again at a later look, and one its node
    /// shows none of while the run goes on is read again at a later look while its node has a place for it (`Changed`).
    fn read_platform_logs(
        &mut self,
        seen: &dyn Sees,
        changed: BTreeSet<(u64, String)>,
        (going_on, shown): (bool, &Changed),
    ) -> Result<(), String> {
        let mut to_read: BTreeSet<(u64, String)> = self.platform_unread.keys().cloned().collect();
        for (node, actor) in changed {
            if actor == CLUSTER_LOG || matches!(mint_running(&actor), Ok(RunningScope::PlatformLog(_))) {
                to_read.insert((node, actor));
            }
        }
        for (node, log) in to_read {
            let rows = match seen.log_rows(node, &log) {
                Ok(Some(rows)) => rows,
                // An unread log stays unread, unless its node unloaded its copy because its storage of it failed
                // (unread.rs).
                Ok(None) => {
                    if seen.let_go_damaged(node, &log) {
                        self.platform_unread.remove(&(node, log.clone()));
                    }
                    if going_on {
                        shown.read(seen, (node, &log), false)?;
                    }
                    continue;
                }
                Err(LogUnread::Poisoned(why)) => return Err(why),
                Err(LogUnread::Failed(why)) => {
                    self.platform_unread.insert((node, log), why);
                    continue;
                }
            };
            self.platform_unread.remove(&(node, log.clone()));
            shown.read(seen, (node, &log), true)?;
            let mut kept = self.platform_logs.remove(&(node, log.clone())).unwrap_or_default();
            let same = kept
                .iter()
                .zip(rows.iter())
                .take_while(|(one, other)| one == other)
                .count();
            kept.truncate(same);
            for row in rows.iter().skip(same) {
                let commit = CommitRecord::from_row(&row.1)
                    .map_err(|why| format!("{log} on node {node}: a row of its log does not read: {why:?}"))?;
                self.held_in(&log, &commit)?;
                kept.push(row.clone());
            }
            self.platform_logs.insert((node, log), kept);
        }
        Ok(())
    }

    /// What one commit of a platform log holds of issuers and bindings: the cluster's claims and its first start's
    /// issuer, and a tenant's bindings, each binding held to (c).
    fn held_in(&mut self, log: &str, commit: &CommitRecord) -> Result<(), String> {
        for written in &commit.written {
            let text = |word: &str| match written.fields.iter().find(|(name, _)| name.as_str() == word) {
                Some((_, Value::Text(text))) => Some(text.as_str().to_owned()),
                _ => None,
            };
            match written.record.as_str() {
                "claim" if log == CLUSTER_LOG => {
                    if let (Some(issuer), Some(audience), Some(claimed)) =
                        (text(field::ISSUER), text(field::AUDIENCE), text(field::LOG))
                    {
                        self.claims.entry((issuer, audience)).or_insert(claimed);
                    }
                }
                "platform_issuer" if log == CLUSTER_LOG => {
                    if let Some(issuer) = text(field::ISSUER) {
                        self.platform_issuer.get_or_insert(issuer);
                    }
                }
                "binding" if log != CLUSTER_LOG => {
                    let (Some(issuer), Some(audience), Some(tenant)) =
                        (text(field::ISSUER), text(field::AUDIENCE), tenant_of(log))
                    else {
                        continue;
                    };
                    let tenants = self.bindings.entry((issuer.clone(), audience.clone())).or_default();
                    tenants.insert(tenant);
                    if tenants.len() > 1 {
                        return Err(format!(
                            "{log}: its commit at {} binds {issuer} for {audience}, which the logs of tenants \
                             {tenants:x?} each hold a binding of",
                            commit.position
                        ));
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// (a), each ask a try's shell sent since the last look, as soon as it is sent, and each that waited for its try's
    /// credential's pair to be resolved: a tenant's caller's try asks nothing of another tenant.
    fn each_ask(&mut self, heard: &[Heard], asking: &[Heard], tried: &[FrontTry]) -> Result<(), String> {
        let mut now: Vec<AskWaiting> = std::mem::take(&mut self.asks_waiting);
        let new = heard.get(self.asks_read..).unwrap_or_default().iter().chain(asking);
        for one in new {
            if let Some(at) = one.front_try
                && !self.asks_judged.contains(&one.id)
            {
                now.push((one.id, at, one.actor.clone(), one.body.clone()));
            }
        }
        self.asks_read = heard.len();
        for (id, at, actor, body) in now {
            if !self.asks_judged.insert(id) {
                continue;
            }
            let Some(one) = self.tries.get(&at).and_then(|place| tried.get(*place)) else {
                self.asks_judged.remove(&id);
                self.asks_waiting.push((id, at, actor, body));
                continue;
            };
            let Some(shown) = shown_in(&one.request) else { continue };
            let Some(whose) = self.whose_is(&shown.issuer, &shown.audience) else {
                self.asks_judged.remove(&id);
                self.asks_waiting.push((id, at, actor, body));
                continue;
            };
            // (a'): its own pair's binding is read only where the claim of it names.
            if let Some(read_in) = binding_read((&actor, &body), (&shown.issuer, &shown.audience)) {
                let claimed = match &whose {
                    Whose::TenantsLog(log) => Some(log.as_str()),
                    Whose::Platform => None,
                };
                if claimed != Some(read_in.as_str()) {
                    return Err(format!(
                        "try {at} at node {}'s front, {} {}, under {}'s credential for {}: its shell read its pair's \
                         binding in {read_in}, where {}",
                        one.node,
                        one.request.method,
                        one.request.path,
                        shown.issuer,
                        shown.audience,
                        claimed.map_or_else(
                            || "no tenant claims that pair".to_owned(),
                            |log| format!("the claim of it names {log}")
                        )
                    ));
                }
            }
            let Whose::TenantsLog(log) = whose else { continue };
            self.counts.asks = self.counts.asks.saturating_add(1);
            let tenant = tenant_of(&log);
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
    fn judge(&mut self, (at, one): (usize, &FrontTry), asking: &[Heard]) -> Result<(), String> {
        let Some(shown) = shown_in(&one.request) else {
            self.counts.anonymous = self.counts.anonymous.saturating_add(1);
            return Ok(());
        };
        let Some(whose) = self.whose_is(&shown.issuer, &shown.audience) else {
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
            Whose::TenantsLog(log) => log,
        };
        self.counts.tenants = self.counts.tenants.saturating_add(1);
        let tenant = tenant_of(&log);
        let mut asked = self.asked.get(&one.try_of).cloned().unwrap_or_default();
        asked.extend(
            asking
                .iter()
                .filter(|heard| heard.front_try == Some(one.try_of))
                .map(|heard| heard.actor.clone()),
        );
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
    fn binding(&mut self, one: &FrontTry) -> Result<(), String> {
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

/// The log this ask, of this actor with this body, reads this pair's binding in, if it is a read of that binding
/// (`ReadBinding`).
fn binding_read((actor, body): (&str, &[u8]), (issuer, audience): (&str, &str)) -> Option<String> {
    let asked = PlatformRequest::from_bytes(body).ok()?;
    if asked.action != PlatformAction::ReadBinding {
        return None;
    }
    let text = |word: &str| {
        asked.input.iter().find_map(|(name, value)| match value {
            Value::Text(text) if name == word => Some(text.as_str().to_owned()),
            _ => None,
        })
    };
    (text(field::ISSUER).as_deref() == Some(issuer) && text(field::AUDIENCE).as_deref() == Some(audience))
        .then(|| actor.to_owned())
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
        Value::Text(log) => Some((pair, Whose::TenantsLog(log.as_str().to_owned()))),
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
