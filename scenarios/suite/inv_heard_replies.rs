//! Every done answer (2xx) a node's ingress tells is made from a reply that ingress heard for that request (S-READ-02: each
//! row of a list is as the app's index actor holds it; S-COMMIT-02: no failure is answered from an empty default). A
//! request whose ask never ran, failed or may have run heard nothing of its actor, so its ingress can't say it was done:
//! a list told `200` with no rows then says that nothing matches, which no actor said. A list read from an index that
//! is behind may hold fewer rows, and no answer alone tells the two apart, so this reads what the ingress heard
//! (focus-temper-v2, a Forum post, for t-v2-door-2xx-from-a-heard-reply).
//!
//! check = "a_storm_holds_every_invariant"
//! invariant = "a_done_answer_is_of_a_heard_reply"
//! covers = ["S-READ-02"] owner = "v2-door-ack"
//! route = "dst"
//!
//! It reads each try at a node's front, with the answer its caller was shown (`FrontTry`), and the asks its shell made
//! for that try (`Heard::front_try`), each with the end that shell took: a shell makes one ask at a time, so a try that
//! is answered has no ask still going on, and its asks' ends come in the order it made them. Each try answered is judged
//! once, at the first look that sees its answer:
//! - Its route says which of its asks its done answer is made from (`Of::made_from`, where each route is named, so a new
//!   route is placed or does not compile). The last of those asks was answered with a reply. An earlier one's is not
//!   enough: a request that asks again answers from what it heard last, and a list asked of no index, or whose ask of it
//!   was not answered, had replies to its earlier asks of its tenant's log and its app's control actor all the same.
//! - A list, or a page of changes, tells exactly the rows that reply holds, each by its actor, id and position, in the
//!   reply's order: none, only if that reply holds none. An index that is behind may hold fewer rows, and the ingress tells
//!   those it heard.
//! - A request to authorize is made from its app's pointer and from the last ask of each of its moves: that one was
//!   answered with a reply that answers each move it asked. An ask with no such reply is no tie, and no break either
//!   where its actor was asked each of its moves again after it and answered them. It says a move is allowed or refused
//!   for no more moves than those replies decided. One a subject of its own refuses is refused before any actor is
//!   asked, which names its place (`refusal.move`), so it is not counted.
//! - A delivery to an inbound route told `ignored` is made from its key's version, and asked no record: the ingress says
//!   so only before it asks one, so a delivery whose move was asked is never told that no move takes it.
//! - A route that tells no done answer (an app's readable name, which sends its caller elsewhere, and what is not served
//!   yet), and a path that names no route, tells none.
//!
//! Three things are a done answer's own, and not its tie:
//! - What a release says of itself (the kernel's routes, its description and its client) is of no actor, the same for
//!   every caller, so no reply is asked of it. It is counted apart.
//! - A node keeps what its tenants' logs said of a pair, a person or an app for its window (`NodeClaims`, decision 200),
//!   and such an ask goes to no actor, so it is in no ask here. Each done answer but the release's own names an ask no
//!   node keeps. A binding read back for the platform may be told from what its node kept, since its ask of the tenant's
//!   log is the same as the ingress's own: it is then tied only to whose tenant its pair is, asked of the cluster's log,
//!   and not to what it says of the binding. Where that ask went to the log, it is the last, and is judged.
//! - An app made is told from its maker's record, whatever its caller's identity record, asked last, came to; and the
//!   platform's status names each tenant whose apps it could not read (`unread_tenants`), so it is made from the
//!   cluster's log's reply, or, where it asks one app's control actor what is adopted, that actor's.
//!
//! What it doesn't judge: what a done answer other than these says of its reply (that a read's or a move's answer names
//! its reply's position), whether a reply was right (inv_reads, inv_durable, inv_commit and inv_policy judge those), and
//! any answer that isn't done. It says how much it judged, for the seed's report (`judged`).
use std::cell::RefCell;
use std::collections::BTreeMap;

use temper_api::shell::AskEnded;
use temper_api::{ApiAnswer, Route, json, route_of};
use temper_ir::json::Json;
use temper_kernel::asked::{AskedAnswer, AskedMove};
use temper_kernel::commit::index::{ListReply, ListedRow, is_index_actor};
use temper_kernel::control::ControlRequest;
use temper_kernel::outcome::{CallEnded, FailureCode, ReadOutcome, ReadRequest, read_outcome};
use temper_kernel::platform::{PlatformAction, PlatformRequest};
use temper_kernel::scope::{RunningScope, mint_running};

use super::front::{ask_ended, said};
use super::invariant::{Broken, FrontTry, Heard, Invariant, Observed, Sees, Snapshot, SpecId};

#[derive(Debug, Default)]
pub struct ADoneAnswerIsOfAHeardReply {
    kept: RefCell<Kept>,
}

/// What the looks have read so far.
#[derive(Debug, Default)]
struct Kept {
    /// How many of the tries it has begun to read, and those of them that had not ended at its last look.
    tried: usize,
    open: Vec<usize>,
    /// How many of the client's finished asks it has read, and where among them each open try's are, by the try.
    heard: usize,
    asks: BTreeMap<u64, Vec<usize>>,
    judged: Judged,
}

/// How many done answers it has judged.
#[derive(Debug, Default)]
struct Judged {
    tied: u64,
    lists: u64,
    authorized: u64,
    releases: u64,
}

/// What a route's done answer is made from: the last of the try's asks it names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Of {
    /// What the release says of itself, of no actor.
    TheRelease,
    /// An app's index, whose reply's rows it tells.
    AnIndex,
    /// A record's actor: a read, a page of its history, its commits, or a move of it.
    ARecord,
    /// An app's control actor.
    AControlActor,
    /// An app's control actor, and, for the moves it says are allowed or refused, their actors.
    TheMovesAsked,
    /// A platform log.
    ALog,
    /// A platform log, for a delivery told ignored, which asks no record.
    ADeliveryIgnored,
    /// An app's control actor, or the actor whose snapshot a simulation asked last.
    TheAppSimulated,
    /// The cluster's log of its tenants, or the control actor asked what is adopted.
    TheStatus,
    /// No done answer is told on this route.
    Nothing,
}

impl Of {
    /// What this answer is made from, on the route its request named.
    fn made_from(route: Option<&Route>, answer: &ApiAnswer) -> Self {
        let Some(route) = route else {
            return Self::Nothing;
        };
        match route {
            Route::KernelRoutes | Route::KernelOpenApi | Route::KernelClient => Self::TheRelease,
            Route::List { .. } | Route::Events { .. } => Self::AnIndex,
            Route::Read { .. }
            | Route::FileOf { .. }
            | Route::History { .. }
            | Route::Commits { .. }
            | Route::Move { .. }
            | Route::Create { .. }
            | Route::Upload { .. }
            | Route::UploadGrant { .. } => Self::ARecord,
            // A delivery no move of its route takes is told so once its key's version is read, with no move asked.
            Route::Hook { .. } if said(answer, "outcome").as_deref() == Some("ignored") => Self::ADeliveryIgnored,
            Route::Hook { .. } => Self::ARecord,
            Route::MakeApp
            | Route::ProposeBundle { .. }
            | Route::ProposalOf { .. }
            | Route::AskDecision { .. }
            | Route::ChangeGrant { .. }
            | Route::HoldApp { .. }
            | Route::Described { .. } => Self::AControlActor,
            Route::Authorize => Self::TheMovesAsked,
            Route::MakeTenant
            | Route::BindIssuer { .. }
            | Route::ChangeBinding { .. }
            | Route::ReadBinding { .. }
            | Route::WriteVaultKey { .. }
            | Route::DeleteApp { .. } => Self::ALog,
            Route::Simulate { .. } => Self::TheAppSimulated,
            Route::Status { .. } | Route::AppStatus { .. } => Self::TheStatus,
            Route::Named { .. } | Route::NotServedYet { .. } | Route::UploadPreflight { .. } => Self::Nothing,
        }
    }

    /// Whether this ask is one of those an answer of this is made from.
    fn names(self, ask: &Heard) -> bool {
        let log = PlatformRequest::from_bytes(&ask.body).ok();
        let control = ControlRequest::from_bytes(&ask.body).ok();
        match self {
            Self::TheRelease | Self::Nothing => false,
            Self::AnIndex => is_index_actor(mint_running(&ask.actor).ok().as_ref()),
            Self::ARecord => log.is_none() && control.is_none(),
            Self::AControlActor | Self::TheMovesAsked => control.is_some(),
            Self::ALog | Self::ADeliveryIgnored => log.is_some(),
            Self::TheAppSimulated => log.is_none(),
            Self::TheStatus => {
                log.is_some_and(|asked| asked.action == PlatformAction::ReadTenants)
                    || matches!(control, Some(ControlRequest::Adopted))
            }
        }
    }
}

/// The reply this ask was answered with, as its shell was told it.
fn reply_of(ask: &Heard) -> Option<Vec<u8>> {
    match ask_ended(ask.ended.as_ref()) {
        AskEnded::Replied(reply) => Some(reply),
        AskEnded::HandlerFailed | AskEnded::NeverRan | AskEnded::MayHaveRun => None,
    }
}

/// What this JSON object holds under this key.
fn part<'a>(of: &'a Json, key: &str) -> Option<&'a Json> {
    let Json::Object(fields) = of else {
        return None;
    };
    fields.iter().find(|(name, _)| name == key).map(|(_, value)| value)
}

/// The items of the list this answer's JSON holds under this key.
fn items(answer: &ApiAnswer, key: &str) -> Option<Vec<Json>> {
    match part(&json::parse(&answer.body)?, key) {
        Some(Json::Array(items)) => Some(items.clone()),
        _ => None,
    }
}

/// One listed row: its actor, its id, and the position of that actor's log it reflects.
type Listed = (String, String, String);

/// The rows this list's answer tells.
fn rows_told(answer: &ApiAnswer) -> Option<Vec<Listed>> {
    let row = |row: &Json| match (part(row, "actor")?, part(row, "id")?, part(row, "position")?) {
        (Json::Text(actor), Json::Text(id), Json::Number(position)) => {
            Some((actor.clone(), id.clone(), position.to_decimal()))
        }
        _ => None,
    };
    items(answer, "rows")?.iter().map(row).collect()
}

/// The rows an index's reply holds: none if it holds no page.
fn page_rows(reply: &[u8]) -> Option<Vec<ListedRow>> {
    let Ok(ListReply::Page { rows, .. }) = ListReply::from_bytes(reply) else {
        return None;
    };
    Some(rows)
}

/// Checks whether a list or changes answer's `told` rows match `index_rows` — identically when no row has out-of-line
/// omitted fields, or with each hydrated/dropped omitted row verified against the real `ReadOutcome` heard from its
/// owning record actor after the index reply (S-READ-02, S-READ-04).
fn hydrated_rows_match(told: &[Listed], index_rows: &[ListedRow], after_index: &[&Heard]) -> bool {
    let mut hydrated: BTreeMap<(String, String), ReadOutcome> = BTreeMap::new();
    for ask in after_index {
        let Ok(req) = ReadRequest::from_bytes(&ask.body) else {
            continue;
        };
        let Ok(RunningScope::Actor(handle)) = mint_running(&ask.actor) else {
            continue;
        };
        let Some(reply) = reply_of(ask) else {
            continue;
        };
        let bare = handle.scope().actor().as_str().to_owned();
        let outcome = read_outcome(&ask.actor, CallEnded::Replied(&reply));
        hydrated.insert((bare, req.id.as_str().to_owned()), outcome);
    }
    let mut cursor = 0_usize;
    for row in index_rows {
        let key = (row.actor.clone(), row.id.clone());
        let heard_read = (!row.omitted.is_empty()).then(|| hydrated.get(&key)).flatten();
        match heard_read {
            None => {
                let expected = (row.actor.clone(), row.id.clone(), row.position.to_string());
                if told.get(cursor) != Some(&expected) {
                    return false;
                }
                cursor = cursor.saturating_add(1);
            }
            Some(ReadOutcome::Found { reflects, .. }) => {
                let Some(pos) = reflects.position else {
                    return false;
                };
                let expected = (row.actor.clone(), row.id.clone(), pos.to_string());
                if told.get(cursor) == Some(&expected) {
                    cursor = cursor.saturating_add(1);
                }
            }
            Some(
                ReadOutcome::Absent { .. }
                | ReadOutcome::Failed {
                    code: FailureCode::ReadRefused,
                    ..
                },
            ) => {}
            Some(ReadOutcome::Failed { .. }) => return false,
        }
    }
    cursor == told.len()
}

/// How many moves this answer to a request to authorize says are allowed or refused by their actors.
fn moves_told(answer: &ApiAnswer) -> Option<usize> {
    let decided = |one: &&Json| {
        part(one, "allowed").is_some() && part(one, "refusal").is_none_or(|refusal| part(refusal, "move").is_none())
    };
    Some(items(answer, "answers")?.iter().filter(decided).count())
}

/// How many of the moves this ask asked its actor about its reply decides, or `None` if it asked about some and no reply
/// answers each of them.
fn moves_decided(ask: &Heard) -> Option<usize> {
    let Ok(asked) = AskedMove::from_bytes(&ask.body) else {
        return Some(0);
    };
    let answers = AskedAnswer::all_from_bytes(&reply_of(ask)?).ok()?;
    let decided = |answer: &&AskedAnswer| matches!(answer, AskedAnswer::Allowed { .. } | AskedAnswer::Refused { .. });
    (answers.len() == asked.requests.len()).then(|| answers.iter().filter(decided).count())
}

/// Whether this ask's actor was asked each of its moves again in these asks after it, and answered them.
fn answered_again(ask: &Heard, after: &[&Heard]) -> bool {
    let moves_of = |ask: &Heard| AskedMove::from_bytes(&ask.body).map_or_else(|_| vec![], |asked| asked.requests);
    let answered: Vec<_> = after
        .iter()
        .filter(|again| again.actor == ask.actor && moves_decided(again).is_some())
        .flat_map(|again| moves_of(again))
        .collect();
    moves_of(ask).iter().all(|one| answered.contains(one))
}

/// Whether this done answer is made from a reply among its try's asks, in the order it made them, counted in `judged`;
/// or else why not.
fn tied(one: &FrontTry, answer: &ApiAnswer, asks: &[&Heard], judged: &mut Judged) -> Result<(), String> {
    let route = route_of(&one.request.method, &one.request.path);
    let of = Of::made_from(route.as_ref(), answer);
    if of == Of::TheRelease {
        judged.releases = judged.releases.saturating_add(1);
        return Ok(());
    }
    if of == Of::Nothing {
        return Err("its route tells no done answer".to_owned());
    }
    let Some((ask_pos, ask)) = asks.iter().enumerate().rfind(|(_, ask)| of.names(ask)) else {
        return Err(format!(
            "its answer is made from {of:?}'s reply, and none of its {} asks asked for one",
            asks.len()
        ));
    };
    let Some(reply) = reply_of(ask) else {
        return Err(format!(
            "its answer is made from {of:?}'s reply, and its last ask for one, of {}, was answered with none: {:?}",
            ask.actor, ask.ended
        ));
    };
    if of == Of::ADeliveryIgnored
        && let Some(asked) = asks.iter().find(|ask| Of::ARecord.names(ask))
    {
        return Err(format!(
            "it says no move takes the delivery, and the delivery asked {} for one, which ended {:?}",
            asked.actor, asked.ended
        ));
    }
    if of == Of::AnIndex {
        let (told, index_rows) = (rows_told(answer), page_rows(&reply));
        let after_index = asks.get(ask_pos.saturating_add(1)..).unwrap_or_default();
        let ok = match (&told, &index_rows) {
            (Some(told), Some(rows)) if rows.iter().any(|row| !row.omitted.is_empty()) => {
                hydrated_rows_match(told, rows, after_index)
            }
            (Some(told), Some(rows)) => {
                let heard: Vec<Listed> = rows
                    .iter()
                    .map(|row| (row.actor.clone(), row.id.clone(), row.position.to_string()))
                    .collect();
                *told == heard
            }
            (None, _) | (_, None) => false,
        };
        if !ok {
            let heard: Option<Vec<Listed>> = index_rows.map(|rows| {
                rows.into_iter()
                    .map(|row| (row.actor, row.id, row.position.to_string()))
                    .collect()
            });
            return Err(format!(
                "it tells the rows {told:?}, and the reply of {} it was made from holds {heard:?}",
                ask.actor
            ));
        }
        judged.lists = judged.lists.saturating_add(1);
    }
    if of == Of::TheMovesAsked {
        let mut decided = 0_usize;
        for (at, ask) in asks.iter().enumerate() {
            match moves_decided(ask) {
                Some(of_this) => decided = decided.saturating_add(of_this),
                None if answered_again(ask, asks.get(at.saturating_add(1)..).unwrap_or_default()) => {}
                None => {
                    return Err(format!(
                        "it asked {} about its moves, and no reply answers each of them: {:?}",
                        ask.actor, ask.ended
                    ));
                }
            }
        }
        match moves_told(answer) {
            Some(told) if told <= decided => judged.authorized = judged.authorized.saturating_add(1),
            told => {
                return Err(format!(
                    "it says {told:?} moves are allowed or refused, and the replies it heard decide {decided}"
                ));
            }
        }
    }
    judged.tied = judged.tied.saturating_add(1);
    Ok(())
}

impl ADoneAnswerIsOfAHeardReply {
    /// Each try begun since the last look, and each that had not ended then, with the asks finished since.
    fn look(&self, heard: &[Heard], tried: &[FrontTry]) -> Result<(), Broken> {
        let broken = |what: String| Broken {
            invariant: self.name(),
            what,
        };
        let mut kept = self
            .kept
            .try_borrow_mut()
            .map_err(|_| broken("this check's state is already in use by another look".to_owned()))?;
        let kept = &mut *kept;
        for (at, ask) in heard.iter().enumerate().skip(kept.heard) {
            if let Some(try_of) = ask.front_try {
                kept.asks.entry(try_of).or_default().push(at);
            }
        }
        kept.heard = heard.len();
        let mut open = std::mem::take(&mut kept.open);
        open.extend(kept.tried..tried.len());
        kept.tried = tried.len();
        for at in open {
            let Some(one) = tried.get(at) else { continue };
            if one.ended_ms.is_none() {
                kept.open.push(at);
                continue;
            }
            let asked = kept.asks.remove(&one.try_of).unwrap_or_default();
            let done = |answer: &&ApiAnswer| (200..300).contains(&answer.status);
            let Some(answer) = one.answer.as_ref().filter(done) else {
                continue;
            };
            let asks: Vec<&Heard> = asked.iter().filter_map(|at| heard.get(*at)).collect();
            tied(one, answer, &asks, &mut kept.judged).map_err(|why| {
                broken(format!(
                    "try {} at node {}'s front, {} {}, was told {}, which no reply its ingress heard for it says: {why}",
                    one.try_of, one.node, one.request.method, one.request.path, answer.status
                ))
            })?;
        }
        Ok(())
    }
}

impl Invariant for ADoneAnswerIsOfAHeardReply {
    fn name(&self) -> &'static str {
        "a_done_answer_is_of_a_heard_reply"
    }
    fn covers(&self) -> &'static [SpecId] {
        &["S-READ-02"]
    }
    fn check(&self, seen: &Observed<'_>) -> Result<(), Broken> {
        self.look(seen.heard(), seen.tried())
    }
    fn at_the_end(&self, seen: &Snapshot) -> Result<(), Broken> {
        self.look(seen.heard(), seen.tried())
    }
    fn counted(&self) -> Option<String> {
        let kept = self.kept.try_borrow().ok()?;
        Some(format!(
            "{} answers of the release's own, made from no reply",
            kept.judged.releases
        ))
    }
    fn judged(&self) -> Vec<(&'static str, u64)> {
        let Ok(kept) = self.kept.try_borrow() else {
            return vec![];
        };
        vec![
            ("done answers made from a reply heard", kept.judged.tied),
            ("lists telling their reply's rows", kept.judged.lists),
            (
                "requests to authorize telling their replies' decisions",
                kept.judged.authorized,
            ),
        ]
    }
}
