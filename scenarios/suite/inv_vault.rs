//! Each app made has its data key in the cluster's key table on the operator's store, off every node, and that key opens
//! there under the cluster's root key: an observer's reading of S-DOOR-03's "sealed ... under an encryption key from the
//! cluster's key table (S-LOG-04), which a cluster root key from configuration ... wraps, and recoverable with the
//! backup", for the key a made app's values are sealed under. It is what a simulated node's own vault does when a person
//! makes an app: the platform log's move journals the key (`KeyMade`), and the node's shell carries it out on its vault
//! before the move is answered (`temper_api::shell::carried_out`), so a node that keeps no vault, or carries out nothing,
//! leaves a made app with no key, and nothing it would seal opens anywhere.
//!
//! An observer sees two things here: each app the platform's log answered made, as the shell heard that answer (a
//! `CreateApp` that the log `Applied`, read by the kernel's own decoders), and what the store holds, as someone with
//! access to the store reads it, with the cluster's name and root key the operator configured each node with, as a
//! restore of the store reads it. Production's own key table names each key's object and opens it (`KeyTable::object_of`,
//! `KeyTable::open`); nothing here names or opens one itself.
//!
//! It judges only at the run's end, after the quiet phase: a key is the store's once its make has been carried out, and
//! the shell does that before it answers, so while a fault keeps an app's make from its answer the key may be missing,
//! and the install path sends that make again under its key until it goes through. Once every request of the install path
//! has gone through, every app made has had its key carried out. The storm deletes no app, so no key is destroyed; a storm
//! that does will read the log's `KeyDestroyed` here. A vault value's own seal comes with the platform's write of an
//! app's key and a person's own per-user key, which the storm's install path writes; its rule is the next to come here.
//!
//! check = "a_storm_holds_every_invariant"
//! invariant = "made_keys_in_the_table"
//! covers = ["S-DOOR-03"] owner = "sim-vault"
//! route = "dst"
//!
//! What it passes: a key on the store that no node then reads back right, which the keyed outside call judges (S-DOOR-10,
//! outside-door's), and an app's key made under the right name and root but never used to seal anything.

use std::collections::BTreeMap;

use temper_ir::values::Value;
use temper_kernel::control::CONTROL_ACTOR;
use temper_kernel::keys::{KeyId, KeyTable, RootKey};
use temper_kernel::outcome::CallEnded;
use temper_kernel::platform::{PlatformAction, PlatformReply, PlatformRequest, field};
use temper_kernel::scope::{RunningScope, mint_running};
use temper_kernel::seal::KeyMaterial;

use super::invariant::{Broken, Heard, Invariant, Observed, Sees, Snapshot, SpecId};

pub struct MadeKeysInTheTable;

/// An app the platform's log answered made, as the shell heard it: the log, the position of the commit that made it, and
/// the runtime name of the app's control actor, under the scope its answer named.
struct Made {
    log: String,
    position: u64,
    control: String,
}

/// Each app the platform's log answered made, in the asks the one client heard end.
fn made(heard: &[Heard]) -> Vec<Made> {
    let mut made = vec![];
    for ask in heard {
        let is_a_make =
            PlatformRequest::from_bytes(&ask.body).is_ok_and(|asked| asked.action == PlatformAction::CreateApp);
        if !is_a_make {
            continue;
        }
        let Some((_, CallEnded::Replied(reply))) = ask.ended.as_ref().and_then(temper_sim::Event::call_ended) else {
            continue;
        };
        let Ok(PlatformReply::Applied {
            position, made: fields, ..
        }) = PlatformReply::from_bytes(reply)
        else {
            continue;
        };
        let actors = fields.iter().find_map(|(name, value)| match value {
            Value::Text(text) if name.as_str() == field::ACTORS => Some(text.as_str().to_owned()),
            _ => None,
        });
        if let Some(actors) = actors {
            made.push(Made {
                log: ask.actor.clone(),
                position,
                control: format!("{actors}{CONTROL_ACTOR}"),
            });
        }
    }
    made
}

impl MadeKeysInTheTable {
    fn broken(what: String) -> Broken {
        Broken {
            invariant: "made_keys_in_the_table",
            what,
        }
    }
}

impl Invariant for MadeKeysInTheTable {
    fn name(&self) -> &'static str {
        "made_keys_in_the_table"
    }
    fn covers(&self) -> &'static [SpecId] {
        &["S-DOOR-03"]
    }
    /// Nothing while the run goes on: an app's key is the store's only once its make has been answered.
    fn check(&self, _seen: &Observed<'_>) -> Result<(), Broken> {
        Ok(())
    }
    fn at_the_end(&self, seen: &Snapshot) -> Result<(), Broken> {
        // A run whose nodes were told of no vault keeps no key table.
        let Some((cluster, root)) = seen.vault_configured() else {
            return Ok(());
        };
        let table = KeyTable::new(&cluster, RootKey::from_configuration(KeyMaterial::from_bytes(root)))
            .map_err(|_| Self::broken(format!("the run's cluster name {cluster:?} is no one segment")))?;
        let stored: BTreeMap<String, Vec<u8>> = seen.store_objects();
        for app in made(seen.heard()) {
            let Ok(RunningScope::Actor(control)) = mint_running(&app.control) else {
                return Err(Self::broken(format!(
                    "{} answered an app made at {} whose actors are under no app's scope: {}",
                    app.log, app.position, app.control
                )));
            };
            let key = KeyId::of_app(&control.app());
            let object = format!("/{}", table.object_of(&key));
            let Some((_, bytes)) = stored.iter().find(|(target, _)| target.ends_with(&object)) else {
                return Err(Self::broken(format!(
                    "the app {} made at {} of {} has no data key on the store: nothing holds {object}, so nothing \
                     sealed under it opens anywhere",
                    app.control, app.position, app.log
                )));
            };
            if table.open(&key, bytes).is_err() {
                return Err(Self::broken(format!(
                    "the data key of the app {} made at {} of {} is on the store at {object} but does not open under \
                     the cluster's root key",
                    app.control, app.position, app.log
                )));
            }
        }
        Ok(())
    }
}
