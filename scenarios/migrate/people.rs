//! A V1 app's people come into V2 with its records (S-EVOLVE-05: the importer maps "each v1 subject to a v2 principal
//! through a table the import's caller supplies"; S-AUTH-01's default: "an input, filter or key typed as a principal may
//! be given as the subject, and the kernel turns it into the id at the ingress and never stores the subject, so such a
//! field reads back as the id"). The importer outside the kernel knows each person who moved a V1 record only by the
//! subject the app's issuer knows them by, and sends it in the import move's `User` input as `{"subject": "<s>"}`. Who
//! may act on V2 is a grant: the platform gives each member their role and takes it from each removed member, as
//! a platform over the kernel does.
//!
//! The cards (scenarios/suite/apps/carried.qnt) are edited here to keep who last moved each card in V1 (`last_by`, a
//! `User` the import move takes) and who finished it in V2 (`finished_by`, which the kernel's own `acting_for` sets), with
//! a role, `member`, that alone may finish one. The app is set up through the front before the seed's faults, as
//! imports.rs's is; then, with the faults on, through production's fronts:
//! - the platform gives `member` to A, to B and to a guest G (`guest:<id>`, a subject of the same issuer, as a
//!   guest pass names a visitor), and takes it back from B: B is a removed member;
//! - the owner, as the importer, brings in four open cards, last moved in V1 by A, B, G and the owner, each named by
//!   subject. None of A, B or G has ever made a request of V2: their ids come from no identity record;
//! - the owner asks two imports the ingress must refuse: one naming a person under another tenant's issuer, and one under an
//!   issuer no tenant binds;
//! - once a grant's window has passed (`GRANTS_ASK_AGAIN`, and twice the widest skew), A and G each finish their card,
//!   and B asks to finish theirs;
//! - each of A, B, G and the owner asks the front who they are (`POST /api/authorize`, its `caller`), as a person
//!   signing in for the first time does;
//! - the owner asks the front about a card naming A by subject before bringing it in (`POST /api/authorize`), and
//!   simulates bringing in cards (`POST /apps/{app}/simulations`): one naming A by subject, one whose optional
//!   `first_by` does, one naming A in a literal, one drawing A's id, one drawing A or D (never named before) by subject
//!   under two seeds whose draws take each, three moves whose second names A and third names A under another issuer,
//!   and two drawing from 63 and from 65 people nobody has named; brings in a card whose optional `first_by` names A by subject, as an option's one
//!   form is its value's (S-IR-06); and asks imports the ingress must refuse: an optional `first_by` and a required
//!   `last_by` each naming A in the form `{"Some": {"subject": ...}}`, which no input takes, an issuer that is no text,
//!   and a subject beside a field that is neither subject nor issuer;
//! - A probes, in one request, signing three cards (a move whose guard holds only for the person it names), naming
//!   A, B and the owner by subject, then signs one naming A and one naming B; C, never seen before, probes a sign naming
//!   C as their first request; the owner probes two imports, one naming A and one naming A under another issuer, two
//!   naming one person nobody has named before, and 32 imports naming 32 people nobody has named before, and 32 naming 33. (A hook, the one caller
//!   that is no one's person and reaches a move, is refused `subject_needs_a_person`; the cards declare no route.)
//!
//! It holds the run to:
//! - each of the four imports is done, and the two naming another issuer are refused with a reason, their cards absent;
//! - A's and G's finishes are done, and B's is refused (`not_allowed`): a member acts as on V1, a removed one can't;
//! - each card's `last_by` reads back as the id its person was later told they go by, and as the id the kernel itself
//!   recorded as who finished it: the subject was turned into the id that person gets when they first sign in, and no
//!   subject's text is stored. G's card names G, not the owner who imported it;
//! - the probe of a move naming a person by subject answers what the move does: allowed (S-READ-03); a simulation turns
//!   each subject as the move route does (S-READ-10): each card it brings in is applied and its records read A's id
//!   where A was named, in the input, the option, the literal and the later move, its outcome showing the input as the
//!   caller gave it, and the two seeds' runs read A's id and D's; the move under another issuer is that move's own
//!   refusal, 400 `subject_of_another_issuer`; 63 people and the card's actor are answered, and 65 people are refused
//!   `too_much`, naming the people counted, with no new standing read; the optional `first_by` names A; the two `{"Some": ...}` forms are refused by the
//!   schema as a wrong type naming their key (bad_input); and each other refusal is answered 400 with its own code:
//!   `subject_of_another_issuer` or `subject_not_named`;
//! - each subject is turned to its own person: A's probe is allowed for A's sign alone, A's own sign is done and reads
//!   back A's id while the sign naming B is refused by its guard (422 `guard`, its sentence), and C's first request is
//!   allowed; the import of another issuer is refused in its own answer, `subject_of_another_issuer` at move 1, while
//!   the other is answered allowed; the person named in two moves has their standing asked once for each try, and no
//!   node keeps the answer after the request; and the probe whose moves and subjects come to 64, as many asks as a
//!   probe makes, is answered, and the one that comes to 65 is refused `too_many_asks`, naming the people counted, with
//!   no new person's standing read, before any ask
//!   (S-READ-03, review a Forum post's ruling 3). Every one that does not hold is named in the run's one failure.
//!
//! check = "a_v1_apps_people_come_in_by_subject"
//! covers = ["S-EVOLVE-05"]
//! route = "dst"

use crate::Ending;
use crate::client::To;
use crate::suite::caller::{Claims, Issuer};
use crate::suite::front;
use crate::suite::storm::{self, Run};
use std::collections::{BTreeMap, BTreeSet};
use temper_api::ApiAnswer;
use temper_ir::limits::GRANTS_ASK_AGAIN;
use temper_kernel::platform::{PlatformAction, PlatformRequest};
use temper_sim::{Failure, WIDEST_SKEW_MS};

use super::answered;

/// The cards' text, which this scenario edits to keep people.
const CARRIED: &str = include_str!("../suite/apps/carried.qnt");
/// The role that alone may finish a card.
const ROLE: &str = "member";
/// Who the platform's requests are signed as, as the storm's grant step signs them.
const PLATFORM_AUDIENCE: &str = "platform";
const OPERATOR: &str = "operator";
/// A card's carried times, long before any commit of the run.
const FIRST_AT: u64 = 1_000;
const LAST_AT: u64 = 5_000;
/// How many of the seed's steps go by between looks at the run's clock.
const STEPS_BETWEEN_LOOKS: usize = 200;

/// The cards, edited: each keeps who last moved it in V1 and who finished it here, and only a member finishes one.
pub(super) fn peopled() -> Result<crate::suite::apps::Loaded, String> {
    peopled_and(&[])
}

/// The cards as [`peopled`] edits them, then edited by `more`, as a later version of them is.
pub(super) fn peopled_and(more: &[(&str, &str)]) -> Result<crate::suite::apps::Loaded, String> {
    let base = crate::suite::apps::carried()?;
    let edits: [(&str, &str); 9] = [
        (
            "  type Msg = NoMsgs",
            "  type Msg = NoMsgs\n  type SignIn = { by: User }",
        ),
        (
            "    { name: \"late\", from: Statuses([Open]) },",
            "    { name: \"late\", from: Statuses([Open]) },\n    { name: \"sign\", from: Statuses([Open, Late]) },",
        ),
        (
            "  pure def late_guard(",
            "  pure def sign_guard(t: Row, i: SignIn, c: Ctx): bool = require(i.by == acting_for(c), \"Only the person it names signs a card.\")\n  pure def sign_apply(t: Row, i: SignIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, last_by: i.by }, follow: [] }\n  pure def late_guard(",
        ),
        (
            "type Row = { status: CardStatus, note: str, lates: int }",
            "type Row = { status: CardStatus, note: str, lates: int, last_by: User, first_by: Opt[User], finished_by: Opt[User] }",
        ),
        (
            "type BringInIn = { into: str, note: str, first_at: Time, last_at: Time, entered_at: Time }",
            "type BringInIn = { into: str, note: str, first_at: Time, last_at: Time, entered_at: Time, last_by: User, first_by: Opt[User] }",
        ),
        (
            "next: { status: if (i.into == \"done\") Done else Open, note: i.note, lates: 0 },",
            "next: { status: if (i.into == \"done\") Done else Open, note: i.note, lates: 0, last_by: i.last_by, first_by: i.first_by, finished_by: None },",
        ),
        (
            "{ next: { ...t, status: Done }, follow: [] }",
            "{ next: { ...t, status: Done, finished_by: Some(acting_for(c)) }, follow: [] }",
        ),
        (
            "what: MovesOf({ record: \"Card\", moves: [\"bring_in\", \"finish\", \"late\"] }),",
            "what: MovesOf({ record: \"Card\", moves: [\"bring_in\", \"late\", \"sign\"] }),",
        ),
        (
            "  pure val statements: List[Statement] = [",
            "  pure val roles: List[str] = [\"member\"]\n  pure val statements: List[Statement] = [\n    { decide: Permit, who: HasRole(\"member\"), what: MovesOf({ record: \"Card\", moves: [\"finish\"] }), when: Always },",
        ),
    ];
    crate::suite::apps::edited(("carried.qnt", CARRIED, &base), |text| {
        let mut edited = text.to_owned();
        for &(from, to) in edits.iter().chain(more) {
            if !edited.contains(from) {
                return None;
            }
            edited = edited.replacen(from, to, 1);
        }
        Some(edited)
    })
}

pub fn a_v1_apps_people_come_in_by_subject(seed: u64) -> Ending {
    let cards = match peopled() {
        Ok(cards) => cards,
        Err(why) => return Ending::failed(String::new(), why),
    };
    let mut run = match Run::start_set_up_before_the_faults(seed, vec![("peopled", cards)]) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let failure = people_by_subject(&mut run, seed).err();
    run.ended(failure)
}

fn failed(run: &Run, seed: u64, message: String) -> Failure {
    Failure {
        seed,
        transition: run.sim.world().transition(),
        message,
        trace: run.sim.trace_hash(),
    }
}

pub(super) fn shown(answer: Option<&ApiAnswer>) -> String {
    answer.map_or_else(
        || "nothing".to_owned(),
        |answer| format!("{} {}", answer.status, String::from_utf8_lossy(&answer.body)),
    )
}

/// One of the tenant's people, by the subject its issuer knows them by.
pub(super) struct Person {
    pub(super) issuer: Issuer,
    pub(super) subject: String,
}

impl Person {
    fn signer(&self) -> Box<dyn Fn(u64) -> String> {
        let (issuer, subject) = (self.issuer.clone(), self.subject.clone());
        Box::new(move |now_ms| issuer.signed(&Claims::of(storm::AUDIENCE, &subject, now_ms)))
    }

    /// A post at a front, sent again under its key after a 503 (`answered`).
    pub(super) fn post(
        &self,
        run: &mut Run,
        (path, key): (&str, &str),
        body: &str,
    ) -> Result<Option<ApiAnswer>, Failure> {
        let (path, key, body) = (path.to_owned(), key.to_owned(), body.to_owned());
        answered(run, |run| {
            let (path, key, body, signer) = (path.clone(), key.clone(), body.clone(), self.signer());
            run.at_a_front(
                To::Any,
                None,
                Box::new(move |now_ms| front::post(&path, &key, Some(&signer(now_ms)), &body)),
            )
        })
    }

    fn get(&self, run: &mut Run, path: &str) -> Result<Option<ApiAnswer>, Failure> {
        let path = path.to_owned();
        answered(run, |run| {
            let (path, signer) = (path.clone(), self.signer());
            run.at_a_front(
                To::Any,
                None,
                Box::new(move |now_ms| front::get(&path, Some(&signer(now_ms)))),
            )
        })
    }

    /// The id the front tells this person they go by, as a person signing in is told (`caller`).
    pub(super) fn id(&self, run: &mut Run, app: &str, key: &str) -> Result<Option<String>, Failure> {
        let told = self.post(
            run,
            ("/api/authorize", key),
            &format!(r#"{{"app":"{app}","moves":[]}}"#),
        )?;
        Ok(told
            .as_ref()
            .filter(|told| front::done(told))
            .and_then(|told| front::said(told, "caller")))
    }
}

/// The platform gives `ROLE` to this subject, or takes it back, through any front.
fn grant(
    run: &mut Run,
    (tenant, app, issuer): (&str, &str, &str),
    (subject, take): (&str, bool),
) -> Result<Option<ApiAnswer>, Failure> {
    let body = format!(r#"{{"issuer":"{issuer}","subject":"{subject}","role":"{ROLE}"}}"#);
    let path = format!("/tenants/{tenant}/apps/{app}/grants{}", if take { "/take" } else { "" });
    let key = format!("{}-{subject}", if take { "take" } else { "give" });
    let platform = run.platform.clone();
    answered(run, |run| {
        let (path, key, body, platform) = (path.clone(), key.clone(), body.clone(), platform.clone());
        run.at_a_front(
            To::Any,
            None,
            Box::new(move |now_ms| {
                let credential = platform.signed(&Claims::of(PLATFORM_AUDIENCE, OPERATOR, now_ms));
                front::post(&path, &key, Some(&credential), &body)
            }),
        )
    })
}

/// The import of one open card, last moved in V1 by the person this JSON names.
pub(super) fn import_body(id: &str, last_by: &str) -> String {
    format!(
        r#"{{"into":"open","note":"{id}","first_at":{FIRST_AT},"last_at":{LAST_AT},"entered_at":{FIRST_AT},"last_by":{last_by}}}"#
    )
}

fn people_by_subject(run: &mut Run, seed: u64) -> Result<(), Failure> {
    let (Some(made), Some(other)) = (run.made.first().cloned(), run.made.get(1).cloned()) else {
        return Err(failed(
            run,
            seed,
            "nothing tested: the storm made fewer than two tenants".to_owned(),
        ));
    };
    // The cards are the app installed last, beside the storm's own.
    let Some((_, app)) = made.apps.iter().max_by_key(|(at, _)| *at).cloned() else {
        return Err(failed(run, seed, "the storm's tenant made no app".to_owned()));
    };
    let person = |subject: String| Person {
        issuer: made.issuer.clone(),
        subject,
    };
    let owner = person(storm::person_of(0, &made.tenant));
    let (a, b) = (
        person(format!("member-a-of-{}", made.tenant)),
        person(format!("member-b-of-{}", made.tenant)),
    );
    let g = person(format!("guest:visitor-of-{}", made.tenant));
    let place = (made.tenant.as_str(), app.as_str(), made.issuer.name.as_str());

    // The app's people as V1's lists hold them: A and G members, B removed.
    for (who, take) in [(&a, false), (&b, false), (&g, false), (&b, true)] {
        let told = grant(run, place, (&who.subject, take))?;
        if !told.as_ref().is_some_and(front::done) {
            return Err(failed(
                run,
                seed,
                format!(
                    "the platform's {} of {ROLE} for {} was answered {}",
                    if take { "take" } else { "give" },
                    who.subject,
                    shown(told.as_ref())
                ),
            ));
        }
    }
    let granted_at = run.sim.world().elapsed_ms();

    // The import, by the owner, each card's last mover named by subject.
    let cards = [("card-a", &a), ("card-b", &b), ("card-g", &g), ("card-o", &owner)];
    for (id, who) in cards {
        let path = crate::suite::apps::move_path(&app, "Card", id, "bring_in");
        let body = import_body(id, &format!(r#"{{"subject":"{}"}}"#, who.subject));
        let told = owner.post(run, (&path, &format!("v1i-{id}")), &body)?;
        if !told.as_ref().is_some_and(front::done) {
            return Err(failed(
                run,
                seed,
                format!(
                    "{id}, last moved by {} named by subject, came in as {}",
                    who.subject,
                    shown(told.as_ref())
                ),
            ));
        }
    }
    // A person named under another tenant's issuer, and under an issuer no tenant binds: refused, nothing stored.
    let elsewhere = [
        ("card-other-tenant", other.issuer.name.clone()),
        ("card-no-tenant", format!("unbound-issuer-of-{}", made.tenant)),
    ];
    for (id, issuer) in elsewhere {
        let path = crate::suite::apps::move_path(&app, "Card", id, "bring_in");
        let named = format!(r#"{{"subject":"{}","issuer":"{issuer}"}}"#, a.subject);
        let told = owner.post(run, (&path, &format!("v1i-{id}")), &import_body(id, &named))?;
        let refused = told
            .as_ref()
            .is_some_and(|told| refused_as(told, "subject_of_another_issuer"));
        if !refused {
            return Err(failed(
                run,
                seed,
                format!(
                    "{id}, naming a person under issuer {issuer}, was answered {}",
                    shown(told.as_ref())
                ),
            ));
        }
        let read = owner.get(run, &format!("/apps/{app}/tdata/Card('{id}')"))?;
        if !read.as_ref().is_some_and(|read| read.status == 404) {
            return Err(failed(
                run,
                seed,
                format!("the refused {id} left {}", shown(read.as_ref())),
            ));
        }
    }

    // Each node has heard the grants once their window has passed.
    let heard = granted_at
        .saturating_add(GRANTS_ASK_AGAIN.value().0)
        .saturating_add(WIDEST_SKEW_MS)
        .saturating_add(WIDEST_SKEW_MS);
    while run.sim.world().elapsed_ms() <= heard {
        run.steps(STEPS_BETWEEN_LOOKS)?;
    }
    for (id, who, allowed) in [("card-a", &a, true), ("card-g", &g, true), ("card-b", &b, false)] {
        let path = crate::suite::apps::move_path(&app, "Card", id, "finish");
        let told = who.post(run, (&path, &format!("finish-{id}")), "{}")?;
        let held = told.as_ref().is_some_and(|told| {
            if allowed {
                front::done(told)
            } else {
                told.status == 403 && front::said(told, "code").as_deref() == Some("not_allowed")
            }
        });
        if !held {
            return Err(failed(
                run,
                seed,
                format!(
                    "{}'s finish of {id}, a {} member, was answered {}",
                    who.subject,
                    if allowed { "current" } else { "removed" },
                    shown(told.as_ref())
                ),
            ));
        }
    }

    // Who each person is told they are, signing in for the first time, and what each card says of them.
    for (id, who) in cards {
        let said_id = who.id(run, &app, &format!("whoami-{id}"))?;
        let read = owner.get(run, &format!("/apps/{app}/tdata/Card('{id}')"))?;
        let last_by = read.as_ref().and_then(|read| front::said(read, "last_by"));
        let finished_by = read.as_ref().and_then(|read| front::said(read, "finished_by"));
        let finished = matches!(id, "card-a" | "card-g");
        let holds = said_id.is_some()
            && last_by == said_id
            && last_by.as_deref() != Some(who.subject.as_str())
            && (!finished || finished_by == said_id);
        if !holds {
            return Err(failed(
                run,
                seed,
                format!(
                    "{id} was last moved in V1 by {}, who is told they go by {said_id:?}, and reads {}",
                    who.subject,
                    shown(read.as_ref())
                ),
            ));
        }
    }
    let d = person(format!("member-d-of-{}", made.tenant));
    let mut disagreeing = by_subject_elsewhere(run, &app, (&owner, &a, &d))?;
    let c = person(format!("member-c-of-{}", made.tenant));
    disagreeing.extend(one_step_a_request(run, &app, [&owner, &a, &b, &c])?);
    if disagreeing.is_empty() {
        return Ok(());
    }
    Err(failed(run, seed, disagreeing.join("; ")))
}

/// A probe of moves as this person: a 503, as an authorize whose actor gave no reply is told (S-READ-02), `post` asks
/// again; a 200 with a move decided at no position fails the run.
fn probed(run: &mut Run, who: &Person, key: &str, body: &str) -> Result<Option<ApiAnswer>, Failure> {
    let told = who.post(run, ("/api/authorize", key), body)?;
    if let Some(answer) = told.as_ref().filter(|answer| front::undecided(answer)) {
        let message = format!(
            "a probe {key} as {} was told 200 {}, a move of it decided at no position",
            who.subject,
            String::from_utf8_lossy(&answer.body)
        );
        return Err(failed(run, run.swarm.seed, message));
    }
    Ok(told)
}

/// A probe's answer to its move on this card: allowed or not, as `authorize_answer` writes one.
fn answers(told: Option<&ApiAnswer>, id: &str, action: &str, allowed: bool) -> bool {
    told.is_some_and(|told| {
        front::done(told)
            && String::from_utf8_lossy(&told.body)
                .contains(&format!(r#""id":"{id}","action":"{action}","allowed":{allowed}"#))
    })
}

/// A request's subjects turned in one step: each to its own person, so a move whose guard holds only for the person it
/// names is allowed for that person alone, in a probe of several moves naming several people and in the move itself,
/// and for someone whose first request it is; a bad subject refuses only its own move, named by its place, and the
/// rest are answered; and the subjects a probe would ask count with its moves, refused before any is asked. What does
/// not hold, said.
fn one_step_a_request(run: &mut Run, app: &str, [owner, a, b, c]: [&Person; 4]) -> Result<Vec<String>, Failure> {
    let mut disagreeing = Vec::new();
    let sign = |id: &str, who: &Person| {
        format!(
            r#"{{"set":"Card","id":"{id}","action":"sign","input":{{"by":{{"subject":"{}"}}}}}}"#,
            who.subject
        )
    };
    let probe = |moves: &[String]| format!(r#"{{"app":"{app}","moves":[{}]}}"#, moves.join(","));
    let three = probe(&[sign("card-p", a), sign("card-b", b), sign("card-o", owner)]);
    let told = probed(run, a, "probe-signs", &three)?;
    let held = answers(told.as_ref(), "card-p", "sign", true)
        && answers(told.as_ref(), "card-b", "sign", false)
        && answers(told.as_ref(), "card-o", "sign", false);
    if !held {
        disagreeing.push(format!(
            "A's probe of signs naming A, B and the owner was answered {}, not allowed, refused, refused",
            shown(told.as_ref())
        ));
    }
    let signs = |id: &str| crate::suite::apps::move_path(app, "Card", id, "sign");
    let by = |who: &Person| format!(r#"{{"by":{{"subject":"{}"}}}}"#, who.subject);
    let own = a.post(run, (&signs("card-p"), "sign-card-p"), &by(a))?;
    let others = a.post(run, (&signs("card-b"), "sign-card-b"), &by(b))?;
    let a_id = a.id(run, app, "whoami-signs")?;
    let read = owner.get(run, &format!("/apps/{app}/tdata/Card('card-p')"))?;
    let last_by = read.as_ref().and_then(|read| front::said(read, "last_by"));
    // B's sign is refused by its guard alone, for its sentence: no other refusal, nor a 503, holds it.
    let refused = others.as_ref().is_some_and(|told| {
        told.status == 422
            && front::said(told, "code").as_deref() == Some("guard")
            && String::from_utf8_lossy(&told.body).contains("Only the person it names signs a card.")
    });
    if !own.as_ref().is_some_and(front::done) || !refused || a_id.is_none() || last_by != a_id {
        disagreeing.push(format!(
            "A's sign of card-p naming A was answered {} and reads {}, A being {a_id:?}, and of card-b naming B {}",
            shown(own.as_ref()),
            shown(read.as_ref()),
            shown(others.as_ref())
        ));
    }
    // C's first request names C.
    let first = probe(&[sign("card-o", c)]);
    let told = probed(run, c, "probe-c-first", &first)?;
    if !answers(told.as_ref(), "card-o", "sign", true) {
        disagreeing.push(format!(
            "C's first request, a probe of a sign naming C, was answered {}",
            shown(told.as_ref())
        ));
    }
    // A bad subject refuses its own move alone, named by its place.
    let bring = |id: &str, last_by: &str| {
        format!(
            r#"{{"set":"Card","id":"{id}","action":"bring_in","input":{{"into":"open","note":"{id}","first_at":{FIRST_AT},"last_at":{LAST_AT},"entered_at":{FIRST_AT},"last_by":{last_by}}}}}"#
        )
    };
    let elsewhere = format!(r#"{{"subject":"{}","issuer":"https://another.example"}}"#, a.subject);
    let here = format!(r#"{{"subject":"{}"}}"#, a.subject);
    let mixed = probe(&[bring("card-v", &here), bring("card-w", &elsewhere)]);
    let told = probed(run, owner, "probe-mixed", &mixed)?;
    let body = told
        .as_ref()
        .map(|told| String::from_utf8_lossy(&told.body).into_owned())
        .unwrap_or_default();
    let held = answers(told.as_ref(), "card-v", "bring_in", true)
        && answers(told.as_ref(), "card-w", "bring_in", false)
        && body.contains(r#""code":"subject_of_another_issuer""#)
        && body.contains(r#""move":1"#);
    if !held {
        disagreeing.push(format!(
            "a probe of a good subject then one of another issuer was answered {}, not the first allowed and the second \
             refused subject_of_another_issuer at move 1",
            shown(told.as_ref())
        ));
    }
    // A person named twice in one request is asked of the tenant's log once for each try, and what the log said is
    // kept for that request alone: no node keeps it after.
    let twice = format!(r#"{{"subject":"member-twice-of-{app}"}}"#);
    let before = standings_read(run);
    let both = probe(&[bring("card-t1", &twice), bring("card-t2", &twice)]);
    let told = probed(run, owner, "probe-twice", &both)?;
    let new: Vec<(String, Vec<u8>, Option<u64>)> = standing_asks(run)
        .into_iter()
        .filter(|(_, body, _)| !before.contains(body))
        .collect();
    let bodies: BTreeSet<&Vec<u8>> = new.iter().map(|(_, body, _)| body).collect();
    let mut per_try: BTreeMap<Option<u64>, usize> = BTreeMap::new();
    for (_, _, at) in &new {
        *per_try.entry(*at).or_default() += 1;
    }
    if !answers(told.as_ref(), "card-t2", "bring_in", true) || bodies.len() != 1 || per_try.values().any(|n| *n != 1) {
        disagreeing.push(format!(
            "a probe naming one person in two moves was answered {}, with {} people's standings asked, as many times \
             per try as {per_try:?}",
            shown(told.as_ref()).chars().take(300).collect::<String>(),
            bodies.len()
        ));
    }
    if let Some((actor, body, _)) = new.iter().find(|(actor, body, _)| run.front.keeps(actor, body)) {
        disagreeing.push(format!(
            "a node keeps the tenant log {actor}'s answer about the person a probe named ({} bytes asked) after the \
             request",
            body.len()
        ));
    }
    // The subjects a probe would ask count with its moves, before any is asked: 32 moves naming 32 people nobody has
    // named before are 64, as many as a probe asks about, and the same with one more person named are 65, refused with
    // no one's standing read.
    let named = |prefix: &str, at: usize| format!(r#"{{"subject":"member-{prefix}{at}-never-seen"}}"#);
    let at_most: Vec<String> = (0..32)
        .map(|at| bring(&format!("card-k{at}"), &named("k", at)))
        .collect();
    let told = probed(run, owner, "probe-64", &probe(&at_most))?;
    if !answers(told.as_ref(), "card-k31", "bring_in", true) {
        disagreeing.push(format!(
            "a probe of 32 moves naming 32 people, 64 asks in all, was answered {}",
            shown(told.as_ref()).chars().take(300).collect::<String>()
        ));
    }
    let mut past: Vec<String> = (0..32)
        .map(|at| bring(&format!("card-m{at}"), &named("m", at)))
        .collect();
    if let Some(last) = past.last_mut() {
        *last = last.replacen(
            r#","last_by":"#,
            &format!(r#","first_by":{},"last_by":"#, named("m", 32)),
            1,
        );
    }
    let before = standings_read(run);
    let told = owner.post(run, ("/api/authorize", "probe-65"), &probe(&past))?;
    let read = standings_read(run).difference(&before).count();
    let names_people = told
        .as_ref()
        .is_some_and(|told| String::from_utf8_lossy(&told.body).contains("by subject"));
    if !told.as_ref().is_some_and(|told| refused_as(told, "too_many_asks")) || !names_people || read > 0 {
        disagreeing.push(format!(
            "a probe of 32 moves naming 33 people, 65 asks in all, was answered {} after reading {read} new standings",
            shown(told.as_ref()).chars().take(300).collect::<String>()
        ));
    }
    Ok(disagreeing)
}

/// Every standing the run's shells have read of a tenant's log (`ReadStanding`), each by its ask: whose standing was
/// read, as the run saw it asked, whether or not its answer came.
fn standings_read(run: &Run) -> BTreeSet<Vec<u8>> {
    standing_asks(run).into_iter().map(|(_, body, _)| body).collect()
}

/// Each ask of a person's standing the run's shells have made of a tenant's log (`ReadStanding`), whether or not its
/// answer came: the log it asked, whose standing, and the try at a node's front it was made for.
fn standing_asks(run: &Run) -> Vec<(String, Vec<u8>, Option<u64>)> {
    let mut seen = BTreeSet::new();
    run.judge
        .heard
        .iter()
        .chain(&run.judge.asking)
        .filter(|heard| seen.insert(heard.id))
        .filter(|heard| {
            PlatformRequest::from_bytes(&heard.body).is_ok_and(|asked| asked.action == PlatformAction::ReadStanding)
        })
        .map(|heard| (heard.actor.clone(), heard.body.clone(), heard.front_try))
        .collect()
}

/// What a simulation's answer says of one asked move, from its place on: its input as the caller gave it, and how it
/// ended (`"applied":true` or `"refused":{...}`); none when no outcome names that move.
fn outcome_of(said: &str, at: usize) -> Option<&str> {
    let from = said.find(&format!(r#""move":{at},"input":"#))?;
    let rest = &said[from..];
    let end = ["\"applied\":true", "\"refused\":{"]
        .iter()
        .filter_map(|ended| rest.find(ended).map(|found| found + ended.len()))
        .min()?;
    rest.get(..end.saturating_add(60).min(rest.len()))
}

/// Whether each run's outcome of this asked move says it was applied, and some run's does. Only an outcome's own end
/// says how its move ended: the answer's summary counts each move's refusals by code, none among them.
fn applied_in_every_run(said: &str, at: usize) -> bool {
    let named = format!(r#""move":{at},"input":"#);
    let mut found = false;
    for (from, _) in said.match_indices(&named) {
        let rest = &said[from..];
        let refused = rest.find(r#""refused":{"#);
        let applied = rest.find(r#""applied":true"#);
        if !applied.is_some_and(|applied| refused.is_none_or(|refused| applied < refused)) {
            return false;
        }
        found = true;
    }
    found
}

/// Whether a simulation's answer shows this record's field read as this value in some run's records.
fn record_reads(said: &str, record: &str, field: &str, value: &str) -> bool {
    let named = format!(r#""record":"{record}","fields":{{"#);
    said.match_indices(&named).any(|(at, _)| {
        let fields = &said[at + named.len()..];
        let fields = &fields[..fields.find('}').unwrap_or(fields.len())];
        fields.contains(&format!(r#""{field}":"{value}""#))
    })
}

fn refused_as(told: &ApiAnswer, code: &str) -> bool {
    told.status == 400 && front::said(told, "code").as_deref() == Some(code)
}

/// The probe, the simulation, an option by subject and each refusal's code, each as the run holds it: what does not
/// hold, said.
fn by_subject_elsewhere(
    run: &mut Run,
    app: &str,
    (owner, a, d): (&Person, &Person, &Person),
) -> Result<Vec<String>, Failure> {
    let mut disagreeing = Vec::new();
    let named = format!(r#"{{"subject":"{}"}}"#, a.subject);
    let card = |id: &str, last_by: &str| {
        format!(
            r#"{{"into":"open","note":"{id}","first_at":{FIRST_AT},"last_at":{LAST_AT},"entered_at":{FIRST_AT},"last_by":{last_by}}}"#
        )
    };
    let input = |id: &str| card(id, &named);
    let probe = format!(
        r#"{{"app":"{app}","moves":[{{"set":"Card","id":"card-p","action":"bring_in","input":{}}}]}}"#,
        input("card-p")
    );
    let told = probed(run, owner, "probe-p", &probe)?;
    let allowed = told
        .as_ref()
        .is_some_and(|told| front::done(told) && String::from_utf8_lossy(&told.body).contains(r#""allowed":true"#));
    let real = owner.post(
        run,
        (
            &crate::suite::apps::move_path(app, "Card", "card-p", "bring_in"),
            "v1i-card-p",
        ),
        &input("card-p"),
    )?;
    if !allowed || !real.as_ref().is_some_and(front::done) {
        disagreeing.push(format!(
            "the probe of card-p naming A by subject was answered {}, and the move itself {}",
            shown(told.as_ref()),
            shown(real.as_ref())
        ));
    }
    // A simulation turns each subject through the move route's step: a subject in the input, in a literal, in each
    // value a draw may take, in an option and in a later move is decided as its person's id, and shown as the caller
    // gave it; one of another issuer is its own move's refusal; and the people it names count with the actors it reads.
    let a_id = a.id(run, app, "whoami-simulated")?.unwrap_or_default();
    let moved = |id: &str, last_by: &str| {
        format!(
            r#"{{"record":"Card('{id}')","action":"bring_in","input":{},"at_ms":0}}"#,
            card(id, last_by)
        )
    };
    let simulate = |run: &mut Run, key: &str, moves: &[String], more: &str| -> Result<(bool, String), Failure> {
        let body = format!(r#"{{"moves":[{}],"run_for_ms":0{more}}}"#, moves.join(","));
        let told = owner.post(run, (&format!("/apps/{app}/simulations"), key), &body)?;
        let said = told
            .as_ref()
            .map(|told| String::from_utf8_lossy(&told.body).into_owned())
            .unwrap_or_default();
        Ok((told.as_ref().is_some_and(front::done), said))
    };
    let mut simulation_failed = |what: &str, said: &str| {
        disagreeing.push(format!(
            "the simulation {what} was answered {}",
            said.chars().take(400).collect::<String>()
        ));
    };
    let (done, said) = simulate(run, "simulate-card-s", &[moved("card-s", &named)], "")?;
    let shown_as_given = outcome_of(&said, 0).is_some_and(|line| line.contains(&format!(r#""last_by":{named}"#)));
    if !done
        || !applied_in_every_run(&said, 0)
        || !record_reads(&said, "Card('card-s')", "last_by", &a_id)
        || !shown_as_given
    {
        simulation_failed(
            "of card-s naming A by subject, A's id read, its input shown as given,",
            &said,
        );
    }
    let card_q = card("card-q", &format!(r#""{a_id}""#));
    let optional = format!(
        r#"{{"record":"Card('card-q')","action":"bring_in","input":{},"first_by":{named}}},"at_ms":0}}"#,
        card_q.strip_suffix('}').unwrap_or_default()
    );
    let (done, said) = simulate(run, "simulate-card-q", &[optional], "")?;
    if !done || !applied_in_every_run(&said, 0) || !record_reads(&said, "Card('card-q')", "first_by", &a_id) {
        simulation_failed("of card-q whose optional first_by names A by subject", &said);
    }
    let literal = format!(r#"{{"literal":{named}}}"#);
    let (done, said) = simulate(run, "simulate-card-l", &[moved("card-l", &literal)], "")?;
    if !done || !applied_in_every_run(&said, 0) || !record_reads(&said, "Card('card-l')", "last_by", &a_id) {
        simulation_failed("of card-l naming A by subject in a literal", &said);
    }
    let drawn_id = format!(r#"{{"draw":{{"one_of":["{a_id}"]}}}}"#);
    let (done, said) = simulate(run, "simulate-card-d", &[moved("card-d", &drawn_id)], "")?;
    if !done || !applied_in_every_run(&said, 0) || !record_reads(&said, "Card('card-d')", "last_by", &a_id) {
        simulation_failed("of card-d drawing A's id", &said);
    }
    // Seed 0's one draw takes the second value and seed 1's the first (sha256-counter-v1), so the two runs name both
    // people: A, and D, whom nobody has named before.
    let named_d = format!(r#"{{"subject":"{}"}}"#, d.subject);
    let two = format!(r#"{{"draw":{{"one_of":[{named},{named_d}]}}}}"#);
    let (done, said) = simulate(run, "simulate-card-w", &[moved("card-w", &two)], r#","seeds":[0,1]"#)?;
    let d_id = d.id(run, app, "whoami-drawn")?.unwrap_or_default();
    let both_drawn = record_reads(&said, "Card('card-w')", "last_by", &a_id)
        && record_reads(&said, "Card('card-w')", "last_by", &d_id);
    if !done || !applied_in_every_run(&said, 0) || !both_drawn {
        simulation_failed(&format!("of card-w drawing A or D by subject, D being {d_id},"), &said);
    }
    let elsewhere = format!(r#"{{"subject":"{}","issuer":"https://another.example"}}"#, a.subject);
    let three = [
        moved("card-g0", &format!(r#""{a_id}""#)),
        moved("card-g1", &named),
        moved("card-g2", &elsewhere),
    ];
    let (done, said) = simulate(run, "simulate-card-g", &three, "")?;
    let held = done
        && applied_in_every_run(&said, 0)
        && applied_in_every_run(&said, 1)
        && record_reads(&said, "Card('card-g1')", "last_by", &a_id)
        && outcome_of(&said, 2)
            .is_some_and(|line| line.contains(r#""refused":{"status":400,"code":"subject_of_another_issuer"}"#));
    if !held {
        simulation_failed(
            "of an id, A by subject in the second move and A under another issuer in the third",
            &said,
        );
    }
    // The people a simulation names count with the actors it reads, against how many it reads: 63 people and the
    // card's actor are 64; 65 people are past it before anyone is asked.
    let many = |prefix: &str, count: usize| {
        let values: Vec<String> = (0..count)
            .map(|at| format!(r#"{{"subject":"member-{prefix}{at}-never-simulated"}}"#))
            .collect();
        format!(r#"{{"draw":{{"one_of":[{}]}}}}"#, values.join(","))
    };
    let (done, said) = simulate(run, "simulate-63", &[moved("card-63", &many("s", 63))], "")?;
    if !done || !applied_in_every_run(&said, 0) {
        simulation_failed("drawing from 63 people", &said);
    }
    let before = standings_read(run);
    let (done, said) = simulate(run, "simulate-65", &[moved("card-65", &many("t", 65))], "")?;
    let read = standings_read(run).difference(&before).count();
    if done || !said.contains(r#""code":"too_much""#) || !said.contains("by subject") || read > 0 {
        simulation_failed(
            &format!("drawing from 65 people, after reading {read} new standings,"),
            &said,
        );
    }
    let path = crate::suite::apps::move_path(app, "Card", "card-f", "bring_in");
    let card_f = input("card-f");
    let first = format!(
        r#"{},"first_by":{named}}}"#,
        card_f.strip_suffix('}').unwrap_or_default()
    );
    let told = owner.post(run, (&path, "v1i-card-f"), &first)?;
    let said_id = a.id(run, app, "whoami-card-f")?;
    let read = owner.get(run, &format!("/apps/{app}/tdata/Card('card-f')"))?;
    let first_by = read.as_ref().and_then(|read| front::said(read, "first_by"));
    if !told.as_ref().is_some_and(front::done) || said_id.is_none() || first_by != said_id {
        disagreeing.push(format!(
            "card-f, first moved by A named by subject, was answered {} and reads {}, A being {said_id:?}",
            shown(told.as_ref()),
            shown(read.as_ref())
        ));
    }
    // No input takes an option's `{"Some": v}`, a required one least of all: the schema refuses it, naming the key.
    let in_some = format!(r#"{{"Some":{named}}}"#);
    let card_u = input("card-u");
    let card_r = card("card-r", &in_some);
    let somes = [
        (
            "card-u",
            "first_by",
            format!(
                r#"{},"first_by":{in_some}}}"#,
                card_u.strip_suffix('}').unwrap_or_default()
            ),
        ),
        ("card-r", "last_by", card_r),
    ];
    for (id, key, body) in somes {
        let path = crate::suite::apps::move_path(app, "Card", id, "bring_in");
        let told = owner.post(run, (&path, &format!("v1i-{id}")), &body)?;
        let named_key = told
            .as_ref()
            .is_some_and(|told| refused_as(told, "bad_input") && String::from_utf8_lossy(&told.body).contains(key));
        if !named_key {
            disagreeing.push(format!(
                "{id}, naming A as {in_some} in {key}, was answered {}",
                shown(told.as_ref())
            ));
        }
    }
    let refusals = [
        (
            "card-n",
            format!(r#"{{"subject":"{}","issuer":5}}"#, a.subject),
            "subject_not_named",
        ),
        (
            "card-x",
            format!(r#"{{"subject":"{}","name":"A"}}"#, a.subject),
            "subject_not_named",
        ),
    ];
    for (id, last_by, code) in refusals {
        let path = crate::suite::apps::move_path(app, "Card", id, "bring_in");
        let told = owner.post(run, (&path, &format!("v1i-{id}")), &import_body(id, &last_by))?;
        if !told.as_ref().is_some_and(|told| refused_as(told, code)) {
            disagreeing.push(format!(
                "{id}, naming A as {last_by}, was answered {}",
                shown(told.as_ref())
            ));
        }
    }
    Ok(disagreeing)
}
