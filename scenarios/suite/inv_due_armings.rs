//! Each arming due by the end of the quiet phase's pass with nothing asking has ended by then: a fire or a give-up names
//! it, or a cancel or a new arming of its timer replaced it (S-WORK-03: a timer is delivered at least once while it is
//! set, even on an actor that is not loaded, with nothing else happening). The quiet phase's other waits ask every actor
//! the storm asked of for a write, and a write loads its actor, which fires what is due on it then; so a node that fires
//! only loaded actors' timers passes them. This judge's pass comes first, before any ask (quiet.rs `nothing_asking`).
//!
//! It keeps, through the whole run, every arming a look saw in any node's log of any actor, by its actor, its timer and
//! the position of the commit that armed it, with its due time; and every end of one it saw, with the run's wall time at
//! the first look that saw it. Nothing is dropped when no node holds an actor any more: an actor no node holds with a
//! due arming, which only the scanner's wake can fire, is the case it is for. At the run's end, after the quiet phase,
//! each kept arming due by the pass's `due_by_ms` whose commit the bucket holds at the run's end (`armed_in_the_bucket`:
//! a commit its node never confirmed and then lost was no arming) must have an end first seen by the pass's `ended_ms`
//! (`invariant::NothingAsked`), or it breaks this by its actor, timer and position. A run with no such pass (a written
//! schedule's) judges nothing here.
//!
//! What an end is, as quiet.rs's `armings_due` reads one: a fire or a give-up names the arming it spends by its timer
//! (`fired`) and the position that armed it (`caused_by`), refused or not; an applied commit's new arming of a timer ends
//! the arming of it before, and its cancel ends it. A refused commit arms and cancels nothing. A due time that does not
//! read as milliseconds is due at once.
//!
//! Each node's log of each actor a commit or a restore of a transition changed is read after it (decision 208:
//! `Seen::shown`), and every log every node serves at the run's end; a log a look can't read is deferred, never skipped
//! (scenarios/suite/unread.rs), and one still unread at the run's end breaks this. Known gap: an arming that compaction
//! takes from a log before any look reads it is never seen, nor its end.
//!
//! What it covers, on another hand's plant it catches: S-WORK-03, a due timer is delivered even on an actor no node has
//! loaded, with nothing else happening. Its plant, v2-dst-claims' plants/S-WORK-03/a-wake-of-an-unloaded-actor-is-dropped
//! (the timer scanner's wake of an unloaded actor is dropped, with no load and no waiting entry), broke this on clean
//! seeds 4 and 5 of 0, 3, 4 and 5 of the follow-ons storm (v2-dst-claims' box run batch18, 21 November): "...-Wait-r0's
//! arming of lapsing at position 0, due at 832506, had not ended by 4346077".
//! check = "follow_ons_hold_through_a_storm"
//! invariant = "due_armings_end_with_nothing_asking"
//! covers = ["S-WORK-03"] owner = "v2-dst-suite"
//! route = "dst"
//!
//! Not yet covered: S-WORK-03's give-up, "recorded where the machine can read it and commit its outcome". Its plant,
//! a-spent-timer-records-no-give-up (the gave-up row is not written), passed those four seeds: a spent timer whose
//! give-up is lost would never end, and this would break on it if it were due by the pass, so it seems those seeds
//! reach no timer that runs out of its tries (read from this judge, not yet shown by a run).
use std::cell::RefCell;
use std::collections::BTreeMap;

use super::invariant::{Broken, Invariant, Observed, Seen, Sees, Snapshot, SpecId};
use super::unread::Unread;
use temper_ir::values::{Name, OpaqueId, Time, Value};
use temper_kernel::commit::CommitRecord;
use temper_step::Planned;

/// One arming: its actor, its timer, and the position of the commit that armed it.
type Arming = (String, Name, u64);
/// What one log shows of armings: each one it arms, by its timer, the position that armed it and its due time; and each
/// one it ends, by its timer and the position that armed it.
struct Armings {
    arms: Vec<(Name, u64, u64)>,
    ends: Vec<(Name, u64)>,
}

#[derive(Debug, Default)]
pub struct DueArmingsEndWithNothingAsking {
    unread: Unread,
    /// Each arming a look saw, with its due time on its holder's clock.
    armed: RefCell<BTreeMap<Arming, u64>>,
    /// Each arming a look saw end, with the run's wall time at the first look that saw it end.
    ended: RefCell<BTreeMap<Arming, u64>>,
    /// How many armings due by the pass's end were held to it, at the run's end.
    judged: RefCell<u64>,
}

impl Invariant for DueArmingsEndWithNothingAsking {
    fn name(&self) -> &'static str {
        "due_armings_end_with_nothing_asking"
    }
    fn covers(&self) -> &'static [SpecId] {
        &["S-WORK-03"]
    }
    fn saw(&self, new: &Seen<'_>, now: &Observed<'_>) -> Result<(), Broken> {
        self.look(Some(new), now)
    }
    fn check(&self, _seen: &Observed<'_>) -> Result<(), Broken> {
        Ok(())
    }
    fn at_the_end(&self, seen: &Snapshot) -> Result<(), Broken> {
        self.look(None, seen)?;
        self.unread.none_left().map_err(|what| self.broken(what))?;
        let Some(asked) = seen.nothing_asked() else {
            return Ok(());
        };
        let (Ok(armed), Ok(ended), Ok(mut judged)) = (
            self.armed.try_borrow(),
            self.ended.try_borrow(),
            self.judged.try_borrow_mut(),
        ) else {
            return Err(self.broken("this check's state is already in use by another look".to_owned()));
        };
        for (arming, due) in armed.iter().filter(|(_, due)| **due <= asked.due_by_ms) {
            let end = ended.get(arming).copied();
            if end.is_some_and(|at| at <= asked.ended_ms) {
                *judged = judged.saturating_add(1);
                continue;
            }
            let in_the_bucket = armed_in_the_bucket(seen, arming, *due);
            if in_the_bucket == Ok(false) {
                continue;
            }
            *judged = judged.saturating_add(1);
            let (actor, timer, position) = arming;
            let held = seen.nodes().into_iter().any(|node| seen.held(node).contains(actor));
            let end = end.map_or_else(|| "it never ended".to_owned(), |at| format!("it ended first at {at}"));
            let bucket = in_the_bucket.map_or_else(
                |why| format!("its commit could not be read from the bucket ({why})"),
                |_| "the bucket holds the commit that armed it".to_owned(),
            );
            return Err(self.broken(format!(
                "{actor}'s arming of {} at position {position}, due at {due}, had not ended by {}, the end of the quiet \
                 phase's pass with nothing asking, which held each arming due by {}: {end}; {bucket}; at the run's end \
                 {} node holds {actor}",
                timer.as_str(),
                asked.ended_ms,
                asked.due_by_ms,
                if held { "a" } else { "no" },
            )));
        }
        Ok(())
    }
    fn judged(&self) -> Vec<(&'static str, u64)> {
        let Ok(judged) = self.judged.try_borrow() else {
            return vec![];
        };
        vec![("due armings held to ending with nothing asking", *judged)]
    }
}

impl DueArmingsEndWithNothingAsking {
    /// One look: each log a commit or a restore of this transition changed (`new`, decision 208), or at the run's end
    /// each log every node serves, and each kept unread from an earlier look; each arming and each end in it kept.
    fn look(&self, new: Option<&Seen<'_>>, seen: &dyn Sees) -> Result<(), Broken> {
        let read = match new {
            Some(new) => self.unread.look_at(new, seen, |_| None),
            None => self.unread.look(seen, |_| None),
        }
        .map_err(|what| self.broken(what))?;
        let now = seen.wall_ms();
        let (Ok(mut armed), Ok(mut ended)) = (self.armed.try_borrow_mut(), self.ended.try_borrow_mut()) else {
            return Err(self.broken("this check's state is already in use by another look".to_owned()));
        };
        for (node, actor, rows) in read {
            let (log, failed) = seen.commits_of(node, &actor, &rows);
            if let Some((at, why)) = failed {
                return Err(self.broken(format!("{actor} on node {node}: row {at} does not decode: {why:?}")));
            }
            let Armings { arms, ends } = armings_of(&log);
            for (timer, position, due) in arms {
                armed.entry((actor.clone(), timer, position)).or_insert(due);
            }
            for (timer, position) in ends {
                ended.entry((actor.clone(), timer, position)).or_insert(now);
            }
        }
        Ok(())
    }

    fn broken(&self, what: String) -> Broken {
        Broken {
            invariant: self.name(),
            what,
        }
    }
}

/// Whether the commit that made this arming is in its actor's history as the bucket's files rebuild it at the run's end
/// (`Snapshot::rebuilt`): the commit at its position there arms its timer for the same due time. A node can make a
/// commit and never confirm it, its caller told it may have run, and then restore the actor without it, so it leaves
/// every log (v2-kernel's trace of commits seed 1, a Forum post). Its arming never was, and nothing has to end
/// it. Only the bucket's own word drops an arming: files that rebuild to no database of the actor, a log that ends
/// before the position, or another commit at it. An actor the snapshot did not rebuild, or whose files don't read, and
/// a log that starts past the position (trimmed below a checkpoint) or skips it, can't say, and its arming is held.
fn armed_in_the_bucket(seen: &Snapshot, (actor, timer, position): &Arming, due: u64) -> Result<bool, String> {
    let Some(rows) = seen.rebuilt(actor)? else {
        return Ok(false);
    };
    let log = super::audit::log_of(actor, &rows)?;
    let Some(row) = log.get(position) else {
        let (first, last) = (log.keys().next(), log.keys().next_back());
        return match (first, last) {
            (_, None) => Ok(false),
            (_, Some(last)) if last < position => Ok(false),
            (first, last) => Err(format!(
                "{actor}'s log in the bucket holds positions {first:?} to {last:?}, without {position}"
            )),
        };
    };
    let commit = CommitRecord::from_row(row)
        .map_err(|why| format!("{actor}: the commit at {position} reads as none: {why:?}"))?;
    let Armings { arms, .. } = armings_of(std::slice::from_ref(&commit));
    Ok(arms
        .iter()
        .any(|(armed, at, when)| armed == timer && at == position && *when == due))
}

/// Each arming this log holds, by its timer, the position that armed it and its due time; and each arming it ends, by
/// its timer and the position that armed it: a fire or a give-up naming it, refused or not, or an applied commit's new
/// arming of its timer on the same record (`moved`) or cancel of it. An arming or cancel also ends the arming of its
/// timer that a commit naming no record left, a row of log schema 5, whose meaning is one per name (S-WORK-01).
// Approved: Rita via hub 26 Nov 11:20 PM ET overnight mandate. Keyed by record and timer as the kernel now keeps
// siblings' armings apart; by name alone this judge took a sibling's arming for the end of another's, and missed it lost.
fn armings_of(log: &[CommitRecord]) -> Armings {
    let (mut arms, mut ends) = (vec![], vec![]);
    let mut live: BTreeMap<(Option<(Name, OpaqueId)>, Name), u64> = BTreeMap::new();
    for commit in log {
        if let (Some(timer), Some(armed)) = (&commit.fired, commit.caused_by) {
            ends.push((timer.clone(), armed));
            live.retain(|(_, named), at| !(named == timer && *at == armed));
        }
        if commit.refused.is_some() {
            continue;
        }
        for one in &commit.follow_ons {
            match one {
                Planned::ArmTimer { timer, at, .. } => {
                    let due = match at {
                        Value::Time(Time(ms)) => ms.small().and_then(|ms| u64::try_from(ms).ok()),
                        _ => None,
                    };
                    if let Some(before) = live.insert((commit.moved.clone(), timer.clone()), commit.position) {
                        ends.push((timer.clone(), before));
                    }
                    if commit.moved.is_some()
                        && let Some(before) = live.remove(&(None, timer.clone()))
                    {
                        ends.push((timer.clone(), before));
                    }
                    arms.push((timer.clone(), commit.position, due.unwrap_or_default()));
                }
                Planned::CancelTimer { timer } => {
                    for record in [commit.moved.clone(), None] {
                        if let Some(before) = live.remove(&(record, timer.clone())) {
                            ends.push((timer.clone(), before));
                        }
                    }
                }
                _ => {}
            }
        }
    }
    Armings { arms, ends }
}
