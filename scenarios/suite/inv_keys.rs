//! A key goes only where its destination's signing module puts it, and nowhere else (S-DOOR-10, S-DOOR-02).
//!
//! The storm's keyed app (apps/keyed.qnt) holds one key in its tenant's vault, [`KEY_CANARY`]. Its person writes it through
//! the front, as any person writes an app's key (storm.rs, `Install::PersonsKey`), and each node's vault seals it on the run's
//! store. Each run of its calling module (apps/keyed.rs) calls its one destination twice, under `/v1/first/` and then
//! `/v1/second/`, and names no key in either. The destination names its signing module (apps/bearer.rs), its one key and
//! the params `header: authorization` and `prefix: Bearer `, so the node signs each call at send time, and the signer
//! adds the key in the `authorization` header behind `Bearer `.
//!
//! What an observer sees is every whole request the run's outside world heard (`Observed::outside_heard`), every row
//! each node's logs hold, and every answer the one client heard. This holds them to two promises:
//! - [`KeyGoesWhereBound`], after every step:
//!   - each request heard under either path carries the key in that one header, behind its prefix, and nothing else
//!     there;
//!   - no request the world heard holds the key elsewhere: in its target, another header or its body, in any of the
//!     forms below;
//!   - each request heard under either path carries one `x-nonce`, and no two share one. The signer writes there the
//!     random bytes it is handed, and each send is signed afresh, in an instance of its own, with bytes drawn for it, so
//!     a call the node sends again after a break or a busy answer is signed again, not sent as it was signed before.
//!
//!   A call whose key the vault holds no value for yet goes out with none and sends nothing (the door's `no_key`), so the
//!   far side hears nothing of it, which this passes.
//! - [`KeyStaysInside`], at the run's end: no row of any log a node holds, and no answer the client heard, holds the key
//!   in any of the forms below. The calling module and the journal see none of it: only the signing module is handed it,
//!   at the send (S-DOOR-02).
//!
//! The forms are this file's own, as an observer writes them, and none of production's is read to judge it: plain, hex
//! in either case, and base64 and base64url at each of the three places the key can start in a larger text. URL
//! escaping leaves this key as it is, since it holds only unreserved bytes, so its plain form covers that one.
//!
//! Neither claims a row yet. Both hold a slice of S-DOOR-02's "a secret value ... exists only inside the vault and at the
//! two crossings that use it": one canary, in the forms above, in three places. The row asks more (the process
//! environment, every byte a run exports, and its own named plant, a failed send that logs the request
//! after the key was attached), and its SPEC default holds it in promises/held.txt, so it stays unmet in the ledger
//! until that is in or Sesh says this slice counts. S-DOOR-10's own route is qa. The plants another hand wrote against
//! these two, each caught, land with the covers line that names the row.
//!
//! Each says how much it judged, for the seed's report (`judged`): the first, the keyed app's calls the outside world
//! had heard at its last look, and beside them every request it scanned for the key; the second, the rows and answers
//! it scanned at the run's end.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;

use super::invariant::{Broken, Invariant, Observed, Sees, Snapshot, SpecId};

/// The value the storm writes under the keyed app's key handle in each tenant's vault, which no other byte of a run holds.
pub const KEY_CANARY: &str = "sk_outside_door_canary_7d3f9a1c";
/// The keyed app's key handle, as its bundle declares it.
pub const KEY_HANDLE: &str = "api_key";
/// The keyed app's destination's host, as its bundle declares it.
pub const KEYED_HOST: &str = "api.keyed.example";
/// Where the module's first call goes, under the destination's prefix.
const FIRST: &str = "/v1/first/";
/// Where its second call goes.
const SECOND: &str = "/v1/second/";
/// The header and prefix the destination's params hand its signing module.
const HEADER: &str = "authorization";
const PREFIX: &str = "Bearer ";
/// The header the signing module writes the random bytes it was handed into, as hex.
const NONCE: &str = "x-nonce";

/// Each way this file looks for the key: plain, hex in either case, and base64 and base64url wherever in a larger text
/// it starts.
fn forms() -> Vec<Vec<u8>> {
    let hex: String = KEY_CANARY.bytes().map(|byte| format!("{byte:02x}")).collect();
    let mut forms = vec![
        KEY_CANARY.as_bytes().to_vec(),
        hex.clone().into_bytes(),
        hex.to_ascii_uppercase().into_bytes(),
    ];
    for alphabet in [BASE64, BASE64_URL] {
        // The key's first byte starts a group of three, or one or two of the larger text's bytes stand before it there,
        // so its first whole group starts at its byte 0, 2 or 1.
        for skip in [0, 2, 1] {
            forms.push(base64_inside(skip, alphabet));
        }
    }
    forms
}

const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
const BASE64_URL: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// The characters of the key's base64 that are the same whatever comes before and after it, when its first whole group
/// of three starts at its byte `skip`: those of the groups wholly of the key's bytes.
fn base64_inside(skip: usize, alphabet: &[u8; 64]) -> Vec<u8> {
    let whole = KEY_CANARY.as_bytes().get(skip..).unwrap_or_default();
    let mut out = Vec::new();
    for &[one, two, three] in whole.as_chunks::<3>().0 {
        // Each character is six bits of the group's 24, from the top.
        let sixes = [
            one >> 2,
            ((one & 0b11) << 4) | (two >> 4),
            ((two & 0b1111) << 2) | (three >> 6),
            three & 0b11_1111,
        ];
        out.extend(sixes.map(|six| alphabet.get(usize::from(six)).copied().unwrap_or_default()));
    }
    out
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

/// What the far side heard keeps the key where the destination's signing module puts it.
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
    /// The nonce of every keyed call the looks have held so far.
    nonces: RefCell<BTreeSet<String>>,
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
            let called = keyed && (path.starts_with(FIRST) || path.starts_with(SECOND));
            if called {
                keyed_calls = keyed_calls.saturating_add(1);
                let fresh = match heard.header(NONCE).as_slice() {
                    [nonce] => self.nonces.borrow_mut().insert((*nonce).to_owned()),
                    _ => false,
                };
                if !fresh {
                    return Err(broken(
                        self.name(),
                        format!(
                            "{} {} went to {KEYED_HOST} without a {NONCE} of its own: it was not signed afresh, with \
                             random bytes drawn for its send",
                            heard.method, heard.target
                        ),
                    ));
                }
            }
            if called && carried != [bound.as_str()] {
                return Err(broken(
                    self.name(),
                    format!(
                        "{} {} went to {KEYED_HOST}, whose signing module puts the key behind {PREFIX:?} in {HEADER}, \
                         and went out with {} {HEADER} header(s), not that one",
                        heard.method,
                        heard.target,
                        carried.len()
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
                        "{} {} to {:?} holds the key outside the one place its signing module puts it",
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
