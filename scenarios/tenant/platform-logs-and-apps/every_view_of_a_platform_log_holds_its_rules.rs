//! covers = ["S-LOG-11", "S-TENANT-09"]
//! route = "dst"
//!
//! What a platform log holds is checked inside the nodes while the seed's faults are on, on every node's view of it,
//! whether or not anyone was ever told. In a view, a key is in one commit, nothing follows a tenant's delete, no key is
//! destroyed twice, an app's installing owner never changes and a retired app is not written again. In the whole run,
//! an id belongs to the one move that drew it. The rules are `Watch`'s, which every run here holds, and this is the
//! look that holds them with holders crashing and being replaced hardest, until it has seen an app renamed and deleted.
use super::load::{LOOK_STEPS, Shown, look};
use crate::Ending;
use temper_sim::{FaultKind, Options};

fn options() -> Options {
    Options {
        steps: LOOK_STEPS,
        rates: vec![(FaultKind::CrashRestart, 40), (FaultKind::Takeover, 40)],
        ..Options::default()
    }
}

fn enough(shown: &Shown) -> Result<(), String> {
    if shown.views_read == 0 {
        Err("no view of a log was read".to_owned())
    } else if shown.apps_renamed == 0 {
        Err("no app's rename was answered".to_owned())
    } else if shown.apps_deleted == 0 {
        Err("no app's delete was answered".to_owned())
    } else if shown.tenants_deleted == 0 {
        Err("no tenant's delete was answered".to_owned())
    } else if shown.restores_checked == 0 {
        Err("no restore had an answered move to look for".to_owned())
    } else {
        Ok(())
    }
}

pub fn run(seed: u64) -> Ending {
    look(seed, options, enough)
}
