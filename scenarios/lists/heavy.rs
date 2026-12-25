//! An index checkpoints by the bytes its log holds as well as by its entries, so its database stays bounded by what it
//! holds when the records that move most are the biggest (S-READ-09): a run that installs the jots, the waits app with
//! an indexed text field `note` on its wait and a move `jot` that rewrites it on a settled wait, through the front with
//! the seed's faults held (`Run::start_set_up_before_the_faults`, decision 207), ends the faults (`Sim::quiet`), opens
//! and settles a few small waits of its own, and then rewrites one wait's note `JOTS` times, each time with about
//! `NOTE_BYTES` of text that differs from the last, letting `FEED_SETTLE_MS` pass after each jot so its feed reaches
//! the index. Before the first jot it starts every node again and lists the jots once, so a node takes up the app's
//! index, as checkpoints.rs does; it lists them once more after the last, with the run's clock past the index's
//! passes, so a feed lost on the way is repaired before the log is judged.
//!
//! What it holds the run to, as the index's log stands in the bucket, which is what its next take-up restores and what
//! the runtime's cap on an actor's database counts: the rows of the commits after its latest checkpoint, all but the
//! last commit's, hold fewer bytes than `INDEX_CHECKPOINT_AFTER` times the checkpoint's own row. A rule that counts only
//! entries toward the next checkpoint lets one big record's copies pile up past it, since each copy is one entry
//! whatever its size; the log is taken out only behind the latest checkpoint, so it grows by the whole record on every
//! move. On the node of 27 November (a production node) an index at the 256 MiB cap held a 13.4 MB checkpoint and 240 MB of 1,201
//! commits after it, mostly copies of one record type of 120 to 300 KiB each, and every feed to it failed "database or
//! disk is full" (DST-FINDINGS 255).
//!
//! check = "an_index_checkpoints_by_bytes_too"
//! covers = ["S-READ-09"]
//! route = "dst"

use temper_ir::values::Value;

use super::checkpoints::AFTER;
use super::starting::{listed, past_its_passes, restarted};
use super::{WAIT_SET, Waits, failure_of, moved};
use crate::Ending;
use crate::client::To;
use crate::suite::apps::{self, Loaded};
use crate::suite::caller::Claims;
use crate::suite::front;
use crate::suite::storm::{AUDIENCE, Run, person_of};
use temper_kernel::commit::CommitRecord;
use temper_kernel::commit::index::{INDEX_ACTOR, entries_of};
use temper_kernel::log::LOG_PREFIX;
use temper_sim::Failure;

/// How many small waits the run opens and settles beside the heavy one, so the index holds more than one record.
const SMALL: usize = 4;
/// How many times the heavy wait's note is rewritten: enough that its inline copies, each about `INLINE_NOTE_BYTES`,
/// hold many times what a checkpoint of the small waits holds while staying well below the entries checkpoint rule.
const JOTS: usize = 32;
/// About how many bytes of text each jot writes into the note for record-actor scenarios (`record_logs.rs`,
/// `checkpointed_reads.rs`).
pub(super) const NOTE_BYTES: usize = 16_384;
/// About how many bytes of text each index-byte-checkpoint jot writes: just under `INDEX_INLINE_VALUE_BYTES` (4 KiB)
/// so the note stays inline in the index and exercises the byte checkpoint rule rather than TOAST stripping.
const INLINE_NOTE_BYTES: usize = 3_500;
/// How long on the run's clock the scenario lets pass after each jot, so its feed reaches the index.
const FEED_SETTLE_MS: u64 = 5_000;
/// How many times a move is asked under its key, a stretch of the run apart, before the scenario says it never ended.
pub(super) const ASKS: usize = 8;
/// How many steps of the run go by between two asks of one move.
pub(super) const BETWEEN_ASKS: usize = 60;

/// A commit of the index's log as the judge reads it: its position, its row's bytes, the entries it writes, and the
/// checkpoint it names.
type Weighed = (u64, usize, Vec<(String, String)>, Option<u64>);

pub fn an_index_checkpoints_by_bytes_too(seed: u64) -> Ending {
    let started = jots()
        .map_err(|why| Ending::failed(String::new(), why))
        .and_then(|jots| Run::start_set_up_before_the_faults(seed, vec![("jots", jots)]));
    let mut run = match started {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let judged = checkpointed_by_bytes(&mut run, seed);
    run.ended(judged.err())
}

fn checkpointed_by_bytes(run: &mut Run, seed: u64) -> Result<(), Failure> {
    let jots = installed_jots(run)?;
    run.sim.quiet(&mut run.judge)?;
    run.drain()?;
    for at in 0..SMALL {
        let id = format!("hs-{seed}-{at}");
        moved(run, &jots, (&id, "open"), &format!("{id}-open"))?;
        moved(run, &jots, (&id, "settle"), &format!("{id}-settle"))?;
    }
    let heavy = format!("hj-{seed}");
    moved(run, &jots, (&heavy, "open"), &format!("{heavy}-open"))?;
    moved(run, &jots, (&heavy, "settle"), &format!("{heavy}-settle"))?;
    // Every node started again, as checkpoints.rs starts them, and a list that takes the jots' index up, so the feeds of
    // the moves after it reach a held index.
    restarted(run)?;
    listed(run, &jots, 1, 0)?;
    let nodes: Vec<u64> = run.sim.world().nodes().iter().map(temper_sim::NodeView::id).collect();
    for at in 0..JOTS {
        let note = inline_note_of(at);
        jotted(run, &jots, &heavy, (&note, &format!("{heavy}-jot-{at}")))?;
        run.sim.pass(FEED_SETTLE_MS, &nodes, &mut run.judge)?;
    }
    // Past a pass of the index and a period of them, so a feed lost on the way is repaired before the log is judged.
    listed(run, &jots, 1, 0)?;
    past_its_passes(run, 0)?;
    let index = jots.place.actor(INDEX_ACTOR);
    let log = stored_rows(run, &index)?;
    let read: Vec<Weighed> = log
        .iter()
        .map(|(commit, bytes)| {
            let (entries, named) = entries_of(commit);
            (commit.position, *bytes, entries, named)
        })
        .collect();
    let Some((last, _, _, Some(checkpoint))) = read.last().cloned() else {
        return Err(failure_of(
            run,
            format!(
                "nothing tested: the index's log ({} commits) names no checkpoint",
                log.len()
            ),
        ));
    };
    let Some(size) = read
        .iter()
        .find(|(position, ..)| *position == checkpoint)
        .map(|(_, bytes, ..)| *bytes)
    else {
        return Err(failure_of(
            run,
            format!(
                "nothing tested: the index's log names its checkpoint at {checkpoint}, and holds no row there ({} \
                 commits)",
                log.len()
            ),
        ));
    };
    let copy = (WAIT_SET.to_owned(), heavy.clone());
    if !read
        .iter()
        .any(|(position, _, entries, _)| *position >= checkpoint && entries.contains(&copy))
    {
        return Err(failure_of(
            run,
            format!(
                "nothing tested: no commit of the index's log from its checkpoint at {checkpoint} on copies {heavy}"
            ),
        ));
    }
    if last < u64::try_from(JOTS).unwrap_or(u64::MAX) {
        return Err(failure_of(
            run,
            format!("nothing tested: the index's log ends at {last}, short of the {JOTS} jots its feeds brought"),
        ));
    }
    let after: Vec<usize> = read
        .iter()
        .filter(|(position, ..)| *position > checkpoint)
        .map(|(_, bytes, ..)| *bytes)
        .collect();
    let all_but_the_last = after.len().saturating_sub(1);
    let since: usize = after.iter().take(all_but_the_last).sum();
    let most = size.saturating_mul(usize::try_from(AFTER).unwrap_or(usize::MAX));
    if since >= most {
        return Err(failure_of(
            run,
            format!(
                "after {JOTS} jots of about {NOTE_BYTES} bytes the {} commits after the index's checkpoint at \
                 {checkpoint}, all but the last, hold {since} bytes in the bucket, and the checkpoint's row {size}: \
                 the log grew past the {most} the next checkpoint is due at by bytes, {AFTER} times the checkpoint's \
                 ({} commits in its log, the last at {last})",
                after.len(),
                log.len()
            ),
        ));
    }
    Ok(())
}

/// The jots: the waits with an indexed text field `note`, empty when a wait opens, and a move `jot` from Settled to
/// Settled that its person may make, which writes the note it is given, so no timer moves the wait it rewrites.
pub(super) fn jots() -> Result<Loaded, String> {
    const ROW: &str = "type Row = { status: WaitStatus, pokes: int, lapses: int }";
    const ASKED: &str = "type Ask = NoAsks";
    const OPEN: &str = r#"{ name: "open", from: FirstMove },"#;
    const TIMERS: &str = "pure val status_timers";
    const OPENED: &str = "next: { status: Waiting, pokes: 0, lapses: 0 },";
    const POKE: &str = "pure def poke_guard";
    const MOVES: &str = r#"moves: ["open", "poke", "settle", "reopen", "close", "lapse"] }"#;
    apps::waits_edited(|text| {
        if ![ROW, ASKED, OPEN, TIMERS, OPENED, POKE, MOVES]
            .iter()
            .all(|line| text.contains(line))
        {
            return None;
        }
        let jot = format!(
            "pure def jot_guard(t: Row, i: JotIn, c: Ctx): bool = true\n  pure def jot_apply(t: Row, i: JotIn, c: Ctx): \
             Move[Row, Do, Msg, Ask] = {{ next: {{ ...t, note: i.note }}, follow: [] }}\n  {POKE}"
        );
        Some(
            text.replacen(
                ROW,
                "type Row = { status: WaitStatus, pokes: int, lapses: int, note: str }",
                1,
            )
            .replacen(ASKED, &format!("{ASKED}\n  type JotIn = {{ note: str }}"), 1)
            .replacen(
                OPEN,
                &format!("{OPEN}\n    {{ name: \"jot\", from: Statuses([Settled]) }},"),
                1,
            )
            .replacen(
                TIMERS,
                &format!("pure val marks: List[Mark] = [Indexed(\"note\")]\n  {TIMERS}"),
                1,
            )
            .replacen(
                OPENED,
                r#"next: { status: Waiting, pokes: 0, lapses: 0, note: "" },"#,
                1,
            )
            .replacen(POKE, &jot, 1)
            .replacen(
                MOVES,
                r#"moves: ["open", "jot", "poke", "settle", "reopen", "close", "lapse"] }"#,
                1,
            ),
        )
    })
}

/// The jots of the first tenant that has them, as the API named them, or the failure that nothing is tested without
/// them.
pub(super) fn installed_jots(run: &Run) -> Result<Waits, Failure> {
    let found = run.more.first().copied().flatten().and_then(|place| {
        let hex = |id: &str| u128::from_str_radix(id, 16).ok();
        let made = run.made.iter().find(|made| hex(&made.tenant) == Some(place.tenant))?;
        let app = made.apps.iter().find(|(_, id)| hex(id) == Some(place.app))?;
        Some(Waits {
            place,
            app: app.1.clone(),
            made: made.clone(),
        })
    });
    found.ok_or_else(|| {
        failure_of(
            run,
            "nothing tested: the setup installed no jots through the front".to_owned(),
        )
    })
}

/// The note the jot of this number writes: about `NOTE_BYTES` of text, each jot's its own.
pub(super) fn note_of(at: usize) -> String {
    let word = format!("jot{at:04} ");
    word.repeat(NOTE_BYTES.checked_div(word.len()).unwrap_or(1))
}

/// An inline note for `an_index_checkpoints_by_bytes_too`: about `INLINE_NOTE_BYTES` of text, staying under
/// `INDEX_INLINE_VALUE_BYTES` so index copies carry the full note and exercise byte-based checkpointing.
fn inline_note_of(at: usize) -> String {
    let word = format!("jot{at:04} ");
    word.repeat(INLINE_NOTE_BYTES.checked_div(word.len()).unwrap_or(1))
}

/// A POST of this move of one wait at the fronts by the tenant's first person, with this JSON body, under this key,
/// signed at each try, asked again under its key a stretch of the run later while no try was told an end, at most
/// `ASKS` times: the first end it was told, or none.
pub(super) fn posted(
    run: &mut Run,
    jots: &Waits,
    (id, action): (&str, &str),
    (body, key): (&str, &str),
) -> Result<Option<temper_api::ApiAnswer>, Failure> {
    let route = apps::move_path(&jots.app, WAIT_SET, id, action);
    let actor = jots.place.record(WAIT_SET, id);
    for at in 0..ASKS {
        if at > 0 {
            run.steps(BETWEEN_ASKS)?;
        }
        let (issuer, subject) = (jots.made.issuer.clone(), person_of(0, &jots.made.tenant));
        let (route, key, body) = (route.clone(), key.to_owned(), body.to_owned());
        let request = Box::new(move |now_ms: u64| {
            let credential = issuer.signed(&Claims::of(AUDIENCE, &subject, now_ms));
            front::post(&route, &key, Some(&credential), &body)
        });
        let answer = run.at_a_front(To::Any, Some(&actor), request)?;
        if let Some(answer) = answer.filter(|answer| !front::unavailable(answer)) {
            return Ok(Some(answer));
        }
    }
    Ok(None)
}

/// One jot of this wait, writing this note under this key, asked until it is done: the position its receipt names.
pub(super) fn jotted(run: &mut Run, jots: &Waits, id: &str, (note, key): (&str, &str)) -> Result<u64, Failure> {
    let input: Vec<(String, Value)> = vec![("note".to_owned(), apps::text(note))];
    let body = apps::json_of(&input).unwrap_or_default();
    let answer = posted(run, jots, (id, "jot"), (&body, key))?;
    match answer {
        Some(answer) if front::done(&answer) => front::number(&answer, "position").ok_or_else(|| {
            failure_of(
                run,
                format!("the jot {key} of {id} was done with no position: {}", text_of(&answer)),
            )
        }),
        Some(answer) => Err(failure_of(
            run,
            format!(
                "nothing tested: the jot {key} of {id} was answered {}, once the faults had ended: {}",
                answer.status,
                text_of(&answer)
            ),
        )),
        None => Err(failure_of(
            run,
            format!("nothing tested: the jot {key} of {id} was told no end in {ASKS} asks, once the faults had ended"),
        )),
    }
}

/// An answer's body as text.
pub(super) fn text_of(answer: &temper_api::ApiAnswer) -> String {
    String::from_utf8_lossy(&answer.body).into_owned()
}

/// An actor's log as its files in the bucket hold it, each commit read as the kernel reads it, beside the bytes its row
/// takes, its key and its value: what a node that takes the actor up next restores, and what the runtime's cap on an
/// actor's database counts.
pub(super) fn stored_rows(run: &Run, actor: &str) -> Result<Vec<(CommitRecord, usize)>, Failure> {
    let rows = run
        .sim
        .world()
        .rebuilt_rows(actor)
        .map_err(|why| failure_of(run, format!("{actor}'s files did not rebuild: {why}")))?
        .unwrap_or_default();
    let mut log = Vec::new();
    for (key, row) in &rows {
        if !key.starts_with(LOG_PREFIX) {
            continue;
        }
        let commit = CommitRecord::from_row(row)
            .map_err(|why| failure_of(run, format!("a row of {actor}'s log reads as {why:?}")))?;
        log.push((commit, key.len().saturating_add(row.len())));
    }
    Ok(log)
}
