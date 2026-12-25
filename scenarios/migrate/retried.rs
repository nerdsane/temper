//! A retry of a move that names a person by subject gets its first receipt (S-COMMIT-03: "a repeat that matches all
//! three returns the first receipt ... so a retry that crosses a deploy ... is answered, not refused"; S-AUTH-01's
//! default: the kernel turns a subject "into the id at the ingress and never stores the subject"). The importer of
//! migrate/people.rs brings a card in naming its last mover by subject, its reply is lost, and it sends the same
//! request again under the same key, as a client told nothing does. What the ingress turned the subject into on the first
//! try may not be what it turns it into on the retry, so a repeat is matched by the request as it was asked: each
//! person named by subject stands as a keyed digest of issuer, subject and that person's erasure count, which no reader
//! can turn back into the subject (finding 7, Forum posts).
//!
//! The cards are migrate/people.rs's, which their people may also propose and deploy versions of, set up before the
//! seed's faults; then, with the faults on, the owner, as the importer, brings in three cards, each naming a person nobody has named before by subject, and loses each reply:
//! - (i) card-r1 is sent again while no ingress can read its bundle (its admission's records taken out of the store), and
//!   again once they are back;
//! - (iii) card-r3's person E signs in, the platform erases E (the platform log's `erase_user`, which no route reaches
//!   yet, sent to it as the ingress sends a platform ask), and, once a grant's window has passed, card-r3 is sent again;
//! - (ii) card-r2 is sent again after a version of the cards is deployed whose import takes no `last_by` (it records the
//!   importer instead), so the retry's `{"subject": ...}` is nothing the ingress turns.
//!
//! It holds the run to:
//! - (i) while no ingress can read the bundle, the retry is answered 503, as one that asks again later, never sent on with
//!   its subject as text (which the log would compare as another write: 409 `key_conflict`, or a 400); once the ingress
//!   can read it, the retry is answered as a repeat of its first receipt (`replayed`);
//! - (ii) across the deploy, the retry is answered as a repeat of its first receipt;
//! - (iii) E is told a new id after the erasure, and the retry naming E is refused 409 `key_conflict`: the erased person
//!   is another person now, and nothing answers a request naming them with the first receipt of the old one, which
//!   would link the two (S-AUTH-01's default: "No reader can link the two");
//! - no log row of any actor on any node, and no object in the store, holds a named person's subject, nor its sha256,
//!   as bytes or as hex: the subject was turned into a keyed digest at the ingress and never stored.
//!
//! Every one that does not hold is named in the run's one failure.
//!
//! check = "a_retry_naming_a_person_by_subject_gets_its_first_receipt"
//! covers = ["S-COMMIT-03"]
//! route = "dst"

use super::people::{Person, import_body, peopled_and, shown};
use crate::Ending;
use crate::suite::apps::{self, Loaded, Place};
use crate::suite::front;
use crate::suite::invariant::REPEATS_JUDGED;
use crate::suite::storm::{self, Run};
use temper_api::ApiAnswer;
use temper_ir::hash::{hex_of, sha256};
use temper_ir::limits::GRANTS_ASK_AGAIN;
use temper_ir::values::{OpaqueId, Value};
use temper_ir::verdict_record::VerdictRecord;
use temper_kernel::caller::platform_asks;
use temper_kernel::platform::{PlatformAction, field};
use temper_sim::{Failure, WIDEST_SKEW_MS};

/// How many times the platform's erasure is sent, a seed's steps apart, before E is told a new id.
const ERASE_TRIES: usize = 20;
const STEPS_BETWEEN_LOOKS: usize = 200;
/// The erasure's key: one request, however often it is sent.
const ERASE_KEY: u64 = 0x7265_7472_6965_6465;

/// The cards' people may propose and deploy a version of them, as the held app's may: migrate/people.rs's cards are
/// never changed, and these are.
const CHANGED_BY_ITS_PEOPLE: (&str, &str) = (
    "what: MovesOf({ record: \"Card\", moves: [\"finish\"] }), when: Always },",
    "what: MovesOf({ record: \"Card\", moves: [\"finish\"] }), when: Always },\n    { decide: Permit, who: CallerPerson, what: ChangesOfApp(AppPropose), when: Always },\n    { decide: Permit, who: CallerPerson, what: ChangesOfApp(AppDeploy), when: Always },",
);

/// The later version's edits of the cards: the import no longer takes who last moved a card, and keeps the importer.
const NO_LAST_BY: [(&str, &str); 3] = [
    CHANGED_BY_ITS_PEOPLE,
    (
        ", entered_at: Time, last_by: User, first_by: Opt[User] }",
        ", entered_at: Time, first_by: Opt[User] }",
    ),
    ("lates: 0, last_by: i.last_by,", "lates: 0, last_by: acting_for(c),"),
];

pub fn a_retry_naming_a_person_by_subject_gets_its_first_receipt(seed: u64) -> Ending {
    let cards = match peopled_and(&[CHANGED_BY_ITS_PEOPLE]) {
        Ok(cards) => cards,
        Err(why) => return Ending::failed(String::new(), why),
    };
    let first = cards.hash.clone();
    let mut run = match Run::start_set_up_before_the_faults(seed, vec![("peopled", cards)]) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let failure = retried(&mut run, seed, &first).err();
    let ending = run.ended(failure);
    // (ii)'s repeat crosses a deploy, which grants_reach_in_time judges under its first commit's bundle: a run whose
    // judge counted no such repeat tested nothing of that.
    let repeats = run
        .judge
        .judged_by("grants_reach_in_time")
        .into_iter()
        .find(|(kind, _)| *kind == REPEATS_JUDGED)
        .map_or(0, |(_, count)| count);
    if ending.failed.is_none() && repeats == 0 {
        return Ending::failed(
            ending.trace,
            "nothing tested: grants_reach_in_time judged no repeat's receipt as its first commit, under its bundle",
        );
    }
    ending
}

fn failed(run: &Run, seed: u64, message: String) -> Failure {
    Failure {
        seed,
        transition: run.sim.world().transition(),
        message,
        trace: run.sim.trace_hash(),
    }
}

fn replayed(told: Option<&ApiAnswer>) -> bool {
    told.is_some_and(|told| front::done(told) && front::said(told, "mark").as_deref() == Some("replayed"))
}

fn conflicted(told: Option<&ApiAnswer>) -> bool {
    told.is_some_and(|told| told.status == 409 && front::said(told, "code").as_deref() == Some("key_conflict"))
}

/// One card brought in naming this person by subject, under its own key: its first answer, which the importer never
/// hears, and the request to send again.
struct Brought {
    path: String,
    key: String,
    body: String,
}

impl Brought {
    fn first(
        run: &mut Run,
        seed: u64,
        (app, owner): (&str, &Person),
        (id, who): (&str, &Person),
    ) -> Result<Self, Failure> {
        let brought = Self {
            path: apps::move_path(app, "Card", id, "bring_in"),
            key: format!("retried-{id}"),
            body: import_body(id, &format!(r#"{{"subject":"{}"}}"#, who.subject)),
        };
        let told = brought.again(run, owner)?;
        if !told.as_ref().is_some_and(front::done) {
            return Err(failed(
                run,
                seed,
                format!(
                    "nothing tested: {id}, naming {} by subject, came in as {}",
                    who.subject,
                    shown(told.as_ref())
                ),
            ));
        }
        Ok(brought)
    }

    fn again(&self, run: &mut Run, owner: &Person) -> Result<Option<ApiAnswer>, Failure> {
        owner.post(run, (&self.path, &self.key), &self.body)
    }
}

fn retried(run: &mut Run, seed: u64, first: &str) -> Result<(), Failure> {
    let Some(made) = run.made.first().cloned() else {
        return Err(failed(run, seed, "nothing tested: the storm made no tenant".to_owned()));
    };
    let Some((_, app)) = made.apps.iter().max_by_key(|(at, _)| *at).cloned() else {
        return Err(failed(
            run,
            seed,
            "nothing tested: the storm's tenant made no app".to_owned(),
        ));
    };
    let (Ok(tenant), Ok(app_bits)) = (u128::from_str_radix(&made.tenant, 16), u128::from_str_radix(&app, 16)) else {
        return Err(failed(
            run,
            seed,
            format!("a made tenant's or app's id is no hex: {}, {app}", made.tenant),
        ));
    };
    let place = Place { tenant, app: app_bits };
    let person = |subject: String| Person {
        issuer: made.issuer.clone(),
        subject,
    };
    let owner = person(storm::person_of(0, &made.tenant));
    let (a, e) = (
        person(format!("retried-a-of-{}", made.tenant)),
        person(format!("retried-e-of-{}", made.tenant)),
    );
    let mut wrong = Vec::new();

    // (i) The retry while no ingress can read the bundle, then once one can.
    let r1 = Brought::first(run, seed, (&app, &owner), ("card-r1", &a))?;
    let store = run.front.store.clone();
    let taken = apps::withdrawn(&store, &place.actor(""), first);
    if taken.is_empty() {
        return Err(failed(
            run,
            seed,
            "nothing tested: the store held no admission record of the cards' bundle to take out".to_owned(),
        ));
    }
    let unread = r1.again(run, &owner)?;
    for (name, text) in &taken {
        apps::journal_as(&store, &place.actor(""), first, (name, text));
    }
    if !unread.as_ref().is_some_and(front::unavailable) {
        wrong.push(format!(
            "(i) card-r1's retry while no ingress could read its bundle was answered {}, not 503",
            shown(unread.as_ref())
        ));
    }
    let read = r1.again(run, &owner)?;
    if !replayed(read.as_ref()) {
        wrong.push(format!(
            "(i) card-r1's retry once the ingress could read its bundle again was answered {}, not its first receipt",
            shown(read.as_ref())
        ));
    }

    // (iii) The retry after the person it names is erased.
    let r3 = Brought::first(run, seed, (&app, &owner), ("card-r3", &e))?;
    if erased(run, seed, (&app, tenant), &e)? {
        let told = r3.again(run, &owner)?;
        if !conflicted(told.as_ref()) {
            wrong.push(format!(
                "(iii) card-r3's retry, naming {} by subject after their erasure, was answered {}, not 409 key_conflict",
                e.subject,
                shown(told.as_ref())
            ));
        }
    } else {
        wrong.push(format!(
            "(iii) {} was told no new id after the platform's erasure, sent {ERASE_TRIES} times",
            e.subject
        ));
    }

    // (ii) The retry across a deploy whose import takes no person.
    let r2 = Brought::first(run, seed, (&app, &owner), ("card-r2", &a))?;
    let later = over(first).map_err(|why| failed(run, seed, format!("nothing tested: {why}")))?;
    apps::admit(&store, &place.actor(""), &later);
    run.judge.apps.push((later.hash.clone(), later.app.clone()));
    let deployer: crate::converters::Signer = (made.issuer.clone(), storm::AUDIENCE.to_owned(), owner.subject.clone());
    let platform: crate::converters::Signer = (run.platform.clone(), "platform".to_owned(), "operator".to_owned());
    crate::converters::deploy(
        run,
        (&deployer, &platform),
        (&app, &format!("/apps/{app}/bundles"), place),
        (&later, "retried-later"),
    )?;
    let told = r2.again(run, &owner)?;
    if !replayed(told.as_ref()) {
        wrong.push(format!(
            "(ii) card-r2's retry across the deploy of a version whose import takes no last_by was answered {}, not \
             its first receipt",
            shown(told.as_ref())
        ));
    }

    wrong.extend(stored_subjects(run, &[&a.subject, &e.subject]));
    if wrong.is_empty() {
        Ok(())
    } else {
        Err(failed(run, seed, wrong.join("; ")))
    }
}

/// The cards' later version, its admission judged over the first, as a version deployed over another is.
fn over(first: &str) -> Result<Loaded, String> {
    let mut later = peopled_and(&NO_LAST_BY)?;
    let mut record = VerdictRecord::read(&later.journaled.1).ok_or("the later cards' verdict is no record")?;
    record.compared_with = Some(first.to_owned());
    let text = record
        .text()
        .map_err(|why| format!("the later cards' verdict has no text: {why:?}"))?;
    later.journaled = (record.key.file_name(), text);
    Ok(later)
}

/// The platform erases this person, as it does at the tenant's request, until the front tells them a new id; then a
/// grant's window and the widest skew pass, so no node gives out the old one.
fn erased(run: &mut Run, seed: u64, (app, tenant): (&str, u128), who: &Person) -> Result<bool, Failure> {
    let Some(old) = who.id(run, app, "retried-e-who")? else {
        return Err(failed(
            run,
            seed,
            format!("nothing tested: {} was told no id before the erasure", who.subject),
        ));
    };
    let erase = vec![(field::USER.to_owned(), Value::User(OpaqueId::new(old.clone())))];
    let Some(body) = platform_asks(ERASE_KEY, PlatformAction::EraseUser, erase) else {
        return Err(failed(run, seed, "nothing tested: the erasure has no bytes".to_owned()));
    };
    let platform_log = format!("t{tenant:032x}-platform");
    for at in 0..ERASE_TRIES {
        let Some(node) = run.swarm.nodes.get(at % run.swarm.nodes.len().max(1)).copied() else {
            return Err(failed(run, seed, "nothing tested: the run has no node".to_owned()));
        };
        run.sim.send(node, &platform_log, &body, &mut run.judge)?;
        run.steps(STEPS_BETWEEN_LOOKS)?;
        let told = who.id(run, app, &format!("retried-e-who-{at}"))?;
        if told.is_some_and(|id| id != old) {
            let heard = run
                .sim
                .world()
                .elapsed_ms()
                .saturating_add(GRANTS_ASK_AGAIN.value().0)
                .saturating_add(WIDEST_SKEW_MS)
                .saturating_add(WIDEST_SKEW_MS);
            while run.sim.world().elapsed_ms() <= heard {
                run.steps(STEPS_BETWEEN_LOOKS)?;
            }
            return Ok(true);
        }
    }
    Ok(false)
}

/// Each place a named person's subject, or its unkeyed sha256, is held in a log row or in the store.
fn stored_subjects(run: &Run, subjects: &[&str]) -> Vec<String> {
    let forms: Vec<(String, Vec<u8>)> = subjects
        .iter()
        .flat_map(|subject| {
            let hash = sha256(subject.as_bytes()).0;
            [
                (format!("{subject}'s text"), subject.as_bytes().to_vec()),
                (format!("{subject}'s sha256"), hash.to_vec()),
                (format!("{subject}'s sha256 in hex"), hex_of(&hash).into_bytes()),
            ]
        })
        .collect();
    let holds = |bytes: &[u8], form: &[u8]| bytes.windows(form.len()).any(|window| window == form);
    let mut found = Vec::new();
    run.observed(|seen| {
        for node in seen.nodes() {
            for actor in seen.held(node) {
                let Ok(Some(rows)) = seen.log_rows(node, &actor) else {
                    continue;
                };
                for (named, form) in &forms {
                    if rows.iter().any(|(key, row)| holds(key, form) || holds(row, form)) {
                        found.push(format!("{actor}'s log on node {node} holds {named}"));
                    }
                }
            }
        }
    });
    for (object, bytes) in run.sim.stored_objects() {
        for (named, form) in &forms {
            if holds(&bytes, form) {
                found.push(format!("the store's {object} holds {named}"));
            }
        }
    }
    found.sort();
    found.dedup();
    found
}
