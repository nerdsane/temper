//! covers = ["S-DOOR-02"]
//! route = "dst"
//!
//! A canary goes into a vault key, and the key goes out through the door, on every way a call can end: answered,
//! answered with a failure, broken after the request was read, with nothing reachable, with no such name, refused
//! before it left, redirected along its destination and redirected away from it, each several times and under the
//! seed's faults. On every path the far side the key is bound to hears it in its one declared place, no other far
//! side hears it, and nothing else holds it: not the outcome, not an error, not a next move, not a commit or a row on
//! any node, not the bucket, not the store, not a line of the run's log, in plain text, hex, base64 or URL escaping.
//! That is v1's failure event that serialized raw params (L2-148), send-failure warnings that logged what they sent
//! (L2-L19), spans that exported them (L2-L18) and templates that filled a value into a request (L2-127). A call that
//! names no key carries no credential, whatever an earlier call carried, as v1's operator bearer did (L2-L13). A call
//! to a destination the key is not bound to is refused before anything leaves.
//!
//! A module's trap, which the entry names, is not here: no scenario can run a module yet. A trap holds only what a
//! module holds, a handle, and `docs/NOT-WIRED.md` says what is left.
use super::world::{
    API_ADDRESS, Canary, EVIL_ADDRESS, EVIL_HOST, Going, KEY_HANDLE, KEY_HEADER, KEY_PREFIX, OTHER_ADDRESS, Run, get,
    holds, name, person, run_with, said_of,
};
use crate::Ending;
use temper_egress::door::Outcome;
use temper_ir::kinds::action::OutcomePaths;
use temper_sim::outside::{Answer, Turn};

/// How many times a call is made on each path, so a fault of the seed's lands on some and not others.
const GOES: usize = 3;

/// A path through the door, and what the far side does to it.
const PATHS: [&str; 8] = [
    "fine",
    "fails",
    "breaks",
    "gone",
    "moved",
    "moved-away",
    "moved-to-evil",
    "../leaves-its-prefix",
];

fn set_up_the_far_side(run: &Run) {
    let outside = &run.outside;
    outside.answer(API_ADDRESS, "/v1/fine", Answer::plain(200, "fine"));
    outside.answer(API_ADDRESS, "/v1/fails", Answer::plain(500, "it did not go well"));
    outside.turns(API_ADDRESS, "/v1/breaks", vec![Turn::Break]);
    outside.answer(API_ADDRESS, "/v1/moved", Answer::redirect(302, "/v1/fine"));
    outside.answer(
        API_ADDRESS,
        "/v1/moved-away",
        Answer::redirect(302, "http://other.declared.example/v1/fine"),
    );
    outside.answer(
        API_ADDRESS,
        "/v1/moved-to-evil",
        Answer::redirect(307, &format!("http://{EVIL_HOST}/v1/fine")),
    );
}

fn holds_the_key(heard: &temper_sim::outside::Heard, key: &Canary) -> bool {
    heard.header(KEY_HEADER) == [format!("{KEY_PREFIX}{}", key.as_text()).as_str()]
}

fn scenario(run: &mut Run) -> Going<()> {
    let tenant = run.tenant("acme")?;
    let app = run.app(&tenant, "records")?;
    let ann = person("ann", &tenant.people);
    let key = Canary::drawn(&mut run.rng, "door");
    run.never_lets_out(&key);
    let written = run.write_key(&ann, &app, (None, KEY_HANDLE), 0, &key)?;
    let secret = run.opens_as(&written, KEY_HANDLE, &key)?;
    set_up_the_far_side(run);

    let api = name("api");
    let mut answered = 0;
    for path in PATHS {
        for go in 0..GOES {
            // The last go on one path finds its far side out of reach.
            let cut_off = path == "gone" && go > 0;
            run.outside.set_reachable(API_ADDRESS, !cut_off);
            let Some(outcome) = run.with_key(&get(&api, path, &[]), &secret)? else {
                continue;
            };
            run.outside.set_reachable(API_ADDRESS, true);
            let paths = OutcomePaths {
                refused: Some(name("call_refused")),
                ..OutcomePaths::default()
            };
            if let Outcome::Refused(refused) = &outcome {
                let next = refused.next_move(&paths);
                holds(format!("{next:?}").len() < 200, || "a refusal's next move says too much".to_owned())?;
            }
            if path == "fine" && matches!(&outcome, Outcome::Answered(reply) if reply.status == 200) {
                answered += 1;
            }
            if path == "../leaves-its-prefix" {
                holds(matches!(outcome, Outcome::Refused(_)), || {
                    format!("a call that leaves its prefix was {}", said_of(&outcome))
                })?;
            }
        }
    }
    holds(answered > 0, || "no keyed call was answered in any go: nothing tested".to_owned())?;
    let heard = run.outside.heard();
    let reached_it = heard.iter().filter(|one| one.reached.ip() == API_ADDRESS);
    holds(reached_it.clone().any(|one| holds_the_key(one, &key)), || {
        "the destination the key is bound to never heard it".to_owned()
    })?;
    holds(reached_it.clone().all(|one| holds_the_key(one, &key)), || {
        "a keyed call reached its destination without its key in its place".to_owned()
    })?;
    for far_side in [OTHER_ADDRESS, EVIL_ADDRESS] {
        holds(!heard.iter().any(|one| one.reached.ip() == far_side), || {
            format!("{far_side} heard a call a redirect sent it, and its destination does not reach there")
        })?;
    }

    // A destination the key is not bound to hears nothing, on no hop.
    let before = run.outside.heard().len();
    let other = name("other");
    if let Some(outcome) = run.with_key(&get(&other, "fine", &[]), &secret)? {
        holds(matches!(outcome, Outcome::Refused(_)), || {
            format!("a key used on a destination it is not bound to was {}", said_of(&outcome))
        })?;
        let heard = run.outside.heard();
        holds(heard.len() == before, || {
            "a call refused for its key's binding was heard".to_owned()
        })?;
    }

    // A call with no key carries no credential, after all those that had one.
    let (outcome, heard) = run.without_key(&get(&api, "fine", &[]))?;
    holds(matches!(&outcome, Outcome::Answered(reply) if reply.status == 200), || {
        format!("a call with no key was {}", said_of(&outcome))
    })?;
    for one in &heard {
        for credential in [KEY_HEADER, "authorization", "proxy-authorization", "cookie"] {
            holds(one.header(credential).is_empty(), || {
                format!("a call with no key carried {credential}: {:?}", one.header(credential))
            })?;
        }
    }
    run.look_at_everything()
}

pub fn run(seed: u64) -> Ending {
    run_with(seed, scenario)
}
