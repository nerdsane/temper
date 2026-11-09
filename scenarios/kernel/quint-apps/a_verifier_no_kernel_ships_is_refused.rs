//! covers = ["S-IR-02"]
//! route = "dst"
//!
//! A verifier is no name an app declares (C-05). The kernel ships a closed set of them, and the one loader reads the
//! word a Quint file says into that set, so the file reads as it always did and its IR holds no name for one. Any other
//! word is refused by the skin, naming that word at its line and column, so nothing is declared and then run by nothing.
//! What the loader made of a file with a route then serves under the seed's faults.
use temper_check::loader::{BundleFile, LoadRefusal, load};
use temper_check::loader_checks::Ceilings;
use temper_ir::kinds::App;
use temper_ir::kinds::door::{Door, VerifierKind};
use temper_ir::limits::DESTINATION_DEADLINE_CEILING;

use super::running::{COMMITS_IN_A_RUN, STEPS, committed_at_least, ended, under_faults};
use super::texts::SHOP;
use crate::Ending;

/// The one word a route of this file says for its verifier.
const SHIPPED: &str = "verifier: \"hmac\"";
/// Words no kernel ships, one of them what a verifier was once written as.
const NOT_SHIPPED: [&str; 3] = ["no_such_verifier", "hmac_sha256", "HMAC"];

/// The spec with this word for a route's verifier, and the modules it names, as a bundle holds them.
fn bundle_saying(word: &str) -> Vec<BundleFile> {
    let spec = BundleFile {
        path: SHOP.path.to_owned(),
        text: SHOP.text.replace(SHIPPED, &format!("verifier: \"{word}\"")),
    };
    let modules = SHOP.modules.iter().map(|(path, text)| BundleFile {
        path: (*path).to_owned(),
        text: (*text).to_owned(),
    });
    std::iter::once(spec).chain(modules).collect()
}

/// The one loader refuses this word, by the skin's own reason, naming it where the file says it.
fn refused(word: &str) -> Result<(), String> {
    let files = bundle_saying(word);
    let ceilings = Ceilings {
        destination_deadline: DESTINATION_DEADLINE_CEILING.value(),
    };
    let refusal = match load(&files, &ceilings) {
        Ok(_) => return Err(format!("a route whose verifier is {word} was admitted")),
        Err(LoadRefusal::Spec(refusal)) => refusal,
        Err(other) => {
            return Err(format!(
                "a route whose verifier is {word} was not refused by the skin: {other:?}"
            ));
        }
    };
    if format!("{:?}", refusal.reason) != "VerifierNotShipped" {
        return Err(format!(
            "a route whose verifier is {word} was refused as {:?}",
            refusal.reason
        ));
    }
    if refusal.naming.as_ref().map(|name| name.as_str()) != Some(word) {
        return Err(format!("the refusal of the verifier {word} names {:?}", refusal.naming));
    }
    let said_there = files[0].text.lines().nth(refusal.location.line.saturating_sub(1));
    if !said_there.is_some_and(|line| line.contains(word)) {
        return Err(format!(
            "the refusal of the verifier {word} points at {:?}",
            refusal.location
        ));
    }
    Ok(())
}

/// What the one loader made holds the kernel's own verifier on each route, and no name for it.
fn holds_no_name_for_it(app: &App) -> Result<(), String> {
    let routes: Vec<_> = app
        .doors
        .iter()
        .filter_map(|door| {
            if let Door::Route(route) = door {
                Some(route)
            } else {
                None
            }
        })
        .collect();
    if routes.is_empty() {
        return Err("the file declares a route, and what the loader made holds none".to_owned());
    }
    for route in routes {
        if route.verifier.kind != VerifierKind::RequestSignature {
            return Err(format!(
                "a route's verifier came through the loader as {:?}",
                route.verifier
            ));
        }
    }
    if format!("{app:?}").contains("Name(\"hmac\")") {
        return Err("what the loader made holds a name for a verifier".to_owned());
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let refusals = NOT_SHIPPED.into_iter().try_for_each(refused);
    let loaded = refusals.and_then(|()| SHOP.loaded());
    let held = loaded.and_then(|app| holds_no_name_for_it(&app));
    if let Err(why) = held {
        return Ending::failed(String::new(), why);
    }
    let (sim, run, failure) = match under_faults(seed, SHOP, STEPS) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    ended(&sim, failure, committed_at_least(&run.checks, COMMITS_IN_A_RUN))
}
