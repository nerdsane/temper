//! A key goes where its bundle binds it, and nowhere else (S-DOOR-10, S-DOOR-02, decision 173).
//!
//! The storm's keyed app (apps/keyed.qnt) holds one key in its tenant's vault, [`KEY_CANARY`]. Its person writes it through
//! the front, as any person writes an app's key (storm.rs, `Install::PersonsKey`), and each node's vault seals it on the run's
//! store. Each run of its calling module (apps/keyed.rs) calls its one destination twice:
//! - under `/v1/with-key/`, naming the key handle the bundle binds to that destination, in the `authorization` header
//!   behind `Bearer `;
//! - under `/v1/bare/`, naming none.
//!
//! What an observer sees is every whole request the run's outside world heard (`Observed::outside_heard`), every row
//! each node's logs hold, and every answer the one client heard. This holds them to two promises:
//! - [`KeyGoesWhereBound`], after every step:
//!   - each request heard under `/v1/with-key/` carries the key in that one header, behind its prefix, nothing else;
//!   - each request heard under `/v1/bare/` carries no `authorization` header;
//!   - no request the world heard holds the key elsewhere: in its target, another header or its body, plain or in hex.
//!
//!   A call whose key the vault holds no value for yet goes out with none and sends nothing (the door's `no_key`), so the
//!   far side hears nothing of it, which this passes.
//! - [`KeyStaysInside`], at the run's end: no row of any log a node holds, and no answer the client heard, holds the key,
//!   plain or in hex. The module and the journal see only its handle (S-DOOR-02).
//!
//! The forms are this file's own, as an observer writes them, and none of production's is read to judge it. Base64 is
//! not scanned yet: no path here writes the key in it, and a plant that does belongs to S-DOOR-02's own scan.
//!
//! Neither claims a row yet. Both hold a slice of S-DOOR-02's "a secret value ... exists only inside the vault and at the
//! two crossings that use it": one canary, plain and hex, in three places. The row asks more (base64 and URL escaping,
//! the process environment, every byte a run exports, and its own named plant, a failed send that logs the request
//! after the key was attached), and its SPEC default holds it in promises/held.txt, so it stays unmet in the ledger
//! until that is in or Sesh says this slice counts. S-DOOR-10's own route is qa. The plants another hand wrote against
//! these two, each caught, land with the covers line that names the row.
//!
//! Each says how much it judged, for the seed's report (`judged`): the first, the keyed app's calls the outside world
//! had heard at its last look, and beside them every request it scanned for the key; the second, the rows and answers
//! it scanned at the run's end.

use std::cell::Cell;

use super::invariant::{Broken, Invariant, Observed, Sees, Snapshot, SpecId};

/// The value the storm writes under the keyed app's key handle in each tenant's vault, which no other byte of a run holds.
pub const KEY_CANARY: &str = "sk_outside_door_canary_7d3f9a1c";
/// The keyed app's key handle, as its bundle declares it.
pub const KEY_HANDLE: &str = "api_key";
/// The keyed app's destination's host, as its bundle declares it.
pub const KEYED_HOST: &str = "api.keyed.example";
/// Where the keyed call goes, under the destination's prefix.
const WITH_KEY: &str = "/v1/with-key/";
/// Where the bare call goes.
const BARE: &str = "/v1/bare/";
/// The header and prefix the bundle binds the key to.
const HEADER: &str = "authorization";
const PREFIX: &str = "Bearer ";

/// Each way this file looks for the key: plain, and hex in either case.
fn forms() -> Vec<Vec<u8>> {
    let hex: String = KEY_CANARY.bytes().map(|byte| format!("{byte:02x}")).collect();
    vec![
        KEY_CANARY.as_bytes().to_vec(),
        hex.clone().into_bytes(),
        hex.to_ascii_uppercase().into_bytes(),
    ]
}

/// Whether these bytes hold the key in any of its forms.
fn holds_key(bytes: &[u8], forms: &[Vec<u8>]) -> bool {
    forms
        .iter()
        .any(|form| bytes.windows(form.len()).any(|window| window == form.as_slice()))
}

/// A request's path, without its query.
fn path_of(target: &str) -> &str {
    target.split('?').next().unwrap_or(target)
}

fn broken(invariant: &'static str, what: String) -> Broken {
    Broken { invariant, what }
}

/// What the far side heard keeps the key where its bundle binds it.
#[derive(Debug, Default)]
pub struct KeyGoesWhereBound {
    /// The keyed app's calls, under either path, the outside world had heard at the last look.
    keyed: Cell<u64>,
    /// Every request the outside world had heard at the last look.
    scanned: Cell<u64>,
    /// How many of what the outside world heard the looks have held to this so far: what it heard only grows, and each
    /// request is held to it alone, so a look holds the requests past these, and those before passed at an earlier look.
    /// Each run has one judge, whose looks read one list, so no look reads fewer than these.
    held: Cell<usize>,
}

impl Invariant for KeyGoesWhereBound {
    fn name(&self) -> &'static str {
        "the_key_goes_where_bound"
    }
    fn covers(&self) -> &'static [SpecId] {
        &[]
    }
    fn check(&self, seen: &Observed<'_>) -> Result<(), Broken> {
        let all = seen.outside_heard();
        let new = all.get(self.held.get()..).unwrap_or_default();
        // With nothing heard since the last look there is nothing to scan, and the key's forms are not made.
        if new.is_empty() {
            self.held.set(all.len());
            return Ok(());
        }
        let forms = forms();
        let bound = format!("{PREFIX}{KEY_CANARY}");
        let (mut keyed_calls, mut scanned) = (self.keyed.get(), self.scanned.get());
        for heard in new {
            let path = path_of(&heard.target);
            let keyed = heard.tls_name.as_deref() == Some(KEYED_HOST);
            let carried = heard.header(HEADER);
            scanned = scanned.saturating_add(1);
            if keyed && (path.starts_with(WITH_KEY) || path.starts_with(BARE)) {
                keyed_calls = keyed_calls.saturating_add(1);
            }
            if keyed && path.starts_with(WITH_KEY) && carried != [bound.as_str()] {
                return Err(broken(
                    self.name(),
                    format!(
                        "{} {} named the key handle its bundle binds to {KEYED_HOST}, and went out with {} {HEADER} \
                         header(s), not the key behind {PREFIX:?}",
                        heard.method,
                        heard.target,
                        carried.len()
                    ),
                ));
            }
            if keyed && path.starts_with(BARE) && !carried.is_empty() {
                return Err(broken(
                    self.name(),
                    format!(
                        "{} {} named no key, and went out with an {HEADER} header",
                        heard.method, heard.target
                    ),
                ));
            }
            let elsewhere = heard
                .headers
                .iter()
                .filter(|(name, value)| !(keyed && name == HEADER && *value == bound))
                .any(|(name, value)| holds_key(name.as_bytes(), &forms) || holds_key(value.as_bytes(), &forms));
            if elsewhere || holds_key(heard.target.as_bytes(), &forms) || holds_key(&heard.body, &forms) {
                return Err(broken(
                    self.name(),
                    format!(
                        "{} {} to {:?} holds the key outside the one place its bundle binds it to",
                        heard.method, heard.target, heard.tls_name
                    ),
                ));
            }
        }
        self.keyed.set(keyed_calls);
        self.scanned.set(scanned);
        self.held.set(all.len());
        Ok(())
    }
    fn judged(&self) -> Vec<(&'static str, u64)> {
        vec![("keyed calls the outside world heard", self.keyed.get())]
    }
    fn counted(&self) -> Option<String> {
        Some(format!("{} requests scanned for the key", self.scanned.get()))
    }
}

/// Nothing a node kept or the client heard holds the key.
#[derive(Debug, Default)]
pub struct KeyStaysInside {
    /// The rows and answers scanned at the run's end.
    scanned: Cell<u64>,
}

impl Invariant for KeyStaysInside {
    fn name(&self) -> &'static str {
        "the_key_stays_inside"
    }
    fn covers(&self) -> &'static [SpecId] {
        &[]
    }
    /// Nothing while the run goes on: every row is read once, at the end.
    fn check(&self, _seen: &Observed<'_>) -> Result<(), Broken> {
        Ok(())
    }
    fn at_the_end(&self, seen: &Snapshot) -> Result<(), Broken> {
        let forms = forms();
        for node in seen.nodes() {
            for actor in seen.held(node) {
                // A log this read can't take is the other invariants' to judge, not a key's.
                let Ok(Some(rows)) = seen.log_rows(node, &actor) else {
                    continue;
                };
                let many = u64::try_from(rows.len()).unwrap_or(u64::MAX);
                self.scanned.set(self.scanned.get().saturating_add(many));
                if let Some((key, _)) = rows
                    .iter()
                    .find(|(key, row)| holds_key(key, &forms) || holds_key(row, &forms))
                {
                    return Err(broken(
                        self.name(),
                        format!(
                            "{actor} on node {node} keeps the key in its row {}",
                            String::from_utf8_lossy(key)
                        ),
                    ));
                }
            }
        }
        for heard in seen.heard() {
            let answered = heard
                .ended
                .as_ref()
                .and_then(temper_sim::Event::call_ended)
                .and_then(|(_, ended)| ended.reply().map(<[u8]>::to_vec));
            self.scanned.set(self.scanned.get().saturating_add(1));
            if holds_key(&heard.body, &forms) || answered.is_some_and(|reply| holds_key(&reply, &forms)) {
                return Err(broken(
                    self.name(),
                    format!("an ask of {} or its answer holds the key", heard.actor),
                ));
            }
        }
        Ok(())
    }
    fn judged(&self) -> Vec<(&'static str, u64)> {
        vec![("rows and answers scanned at the run's end", self.scanned.get())]
    }
}
