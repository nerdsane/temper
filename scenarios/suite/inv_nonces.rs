//! A nonce seals under one key once: an observer's reading of S-DOOR-03's "sealed ... under an encryption key from the
//! cluster's key table (S-LOG-04), which a cluster root key from configuration ... wraps", and of the seal's own terms
//! (`temper_kernel::seal::Nonce`: "a nonce used twice under a key gives both values away"). Each sealing the vault and
//! the key table make is ChaCha20-Poly1305's, under a nonce the shell draws (section 0), so two values sealed under one
//! key and one nonce can be read from each other, and a tag under that key can be made for any bytes.
//!
//! What an observer sees: every whole request the run's outside world heard (`Observed::outside_heard`), the operator's
//! object store's among them, and the cluster's name each node's key table is under (`Sees::vault_configured`). Each PUT
//! the store was sent holds one sealing, its nonce first (`RootKey::wrap_key`, `temper_egress::secret::vault::send_sealed`),
//! and its object's name says which key it is under:
//! - an object under `<cluster>/keys/` (`KeyTable::object_of`) is a data key, sealed under the cluster's root key;
//! - an object at `vault/<the key's text>/<version>` (`temper_egress::vault::object_named`) is a value, sealed under the
//!   data key of the app its key's text names first (`VaultKey::text`: `<app's prefix>/app/<name>` or
//!   `<app's prefix>/user/<user>/<name>`; `KeyTable::object_of_sealing`).
//!
//! After every step, two sealings the store was sent under one key that hold one nonce and are not the same bytes break
//! this. The same bytes sent again (a request the client sent twice, or a duplicated one) are one sealing. It reads every
//! PUT the store heard, so a sealing a later one wrote over counts too: whoever read the store between them holds both.
//!
//! What it passes: one nonce under two keys, which gives nothing away, and a data key two apps were given alike: it
//! names a value's key by the app it is of, not by its bytes, so the values of two such apps are under two keys here.
//! Those two keys' own sealings under the root key, made by the same draws, hold one nonce, and that breaks this.
//!
//! check = "a_life_begun_where_its_last_life_began"
//! invariant = "a_nonce_seals_under_a_key_once"
//! covers = ["S-DOOR-03"] owner = "boot-draws"
//! route = "dst"
//!
//! The schedule's declaration above names S-DOOR-03 with no plant of its own now, so the ledger counts it for nothing:
//! the life-draws plant is filed against the commits storm below, and the schedule keeps its judge and its own red and
//! green on finding 233. The commits storm runs it too, as every storm runs every invariant, and there it meets the
//! life-draws plant on 18 of the 61 seeds that pass without it
//! (plants/S-DOOR-03/a-nodes-vault-draws-alike-in-every-life.patch, at 26069ecda:
//! run/logs/storms/waits-final-26069ecda-64.log in the records), where the schedule above passes clean on few seeds.
//! check = "commits_and_logs_hold_through_a_storm"
//! invariant = "a_nonce_seals_under_a_key_once"
//! covers = ["S-DOOR-03"] owner = "boot-draws"
//! route = "dst"
//!
//! It says how many sealings it read, for the seed's report (`judged`).

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;

use temper_kernel::seal::NonceBytes;

use super::invariant::{Broken, Invariant, Observed, Sees, SpecId};

/// The key the root key seals every data key under, as this file names it.
const ROOT: &str = "the cluster's root key";

/// By a key and a nonce: the target the first sealing the store was sent under them went to, and its bytes.
type FirstSealings = BTreeMap<(String, NonceBytes), (String, Vec<u8>)>;

/// Each nonce the store has been sent under one key, and what the first sealing that held it was.
#[derive(Debug, Default)]
pub struct ANonceSealsUnderAKeyOnce {
    /// By the key and the nonce: the target the first sealing that held them went to, and its bytes.
    sealed: RefCell<FirstSealings>,
    /// How many of what the outside world heard the looks have read: what it heard only grows, so a look reads the
    /// requests past these.
    held: Cell<usize>,
    /// For the seed's report: the sealings read under the root key, and under an app's data key.
    judged: Cell<(u64, u64)>,
}

/// The key a PUT to this target seals under, as its object's name says, or none for an object that holds no sealing.
fn sealed_under(target: &str, cluster: &str) -> Option<String> {
    let path = target.split('?').next().unwrap_or(target);
    if path.contains(&format!("/{cluster}/keys/")) {
        return Some(ROOT.to_owned());
    }
    let parts: Vec<&str> = path.rsplit('/').collect();
    let (version, prefix) = match parts.as_slice() {
        [version, _, "app", prefix, "vault", ..] | [version, _, _, "user", prefix, "vault", ..] => (version, prefix),
        _ => return None,
    };
    version.parse::<u64>().ok()?;
    Some(format!("the data key of {prefix}/app"))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

impl Invariant for ANonceSealsUnderAKeyOnce {
    fn name(&self) -> &'static str {
        "a_nonce_seals_under_a_key_once"
    }
    fn covers(&self) -> &'static [SpecId] {
        &["S-DOOR-03"]
    }
    fn check(&self, seen: &Observed<'_>) -> Result<(), Broken> {
        // A run whose nodes were told of no vault seals nothing on a store.
        let Some((cluster, _)) = seen.vault_configured() else {
            return Ok(());
        };
        let all = seen.outside_heard();
        let mut sealed = self.sealed.borrow_mut();
        let (mut under_root, mut under_data) = self.judged.get();
        for heard in all.get(self.held.get()..).unwrap_or_default() {
            if heard.method != "PUT" {
                continue;
            }
            let Some(key) = sealed_under(&heard.target, &cluster) else {
                continue;
            };
            let Some((nonce, _)) = heard.body.split_first_chunk::<{ size_of::<NonceBytes>() }>() else {
                continue;
            };
            if key == ROOT {
                under_root = under_root.saturating_add(1);
            } else {
                under_data = under_data.saturating_add(1);
            }
            match sealed.get(&(key.clone(), *nonce)) {
                Some((first, bytes)) if *bytes != heard.body => {
                    return Err(Broken {
                        invariant: self.name(),
                        what: format!(
                            "the store was sent two sealings under {key} that hold one nonce, {}: {first} and then {}, \
                             whose bytes differ, so each value can be read from the other",
                            hex(nonce),
                            heard.target
                        ),
                    });
                }
                Some(_) => {}
                None => {
                    sealed.insert((key, *nonce), (heard.target.clone(), heard.body.clone()));
                }
            }
        }
        self.held.set(all.len());
        self.judged.set((under_root, under_data));
        Ok(())
    }
    fn judged(&self) -> Vec<(&'static str, u64)> {
        let (under_root, under_data) = self.judged.get();
        vec![
            ("sealings the store was sent under the cluster's root key", under_root),
            ("sealings the store was sent under an app's data key", under_data),
        ]
    }
}
