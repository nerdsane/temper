//! A record's liveness rule (`each_leads_to`) as questions over a chain of stages the kernel's own status timers carry a
//! record along, for a rule whose `leads_to` does not hold at once wherever `when` does.
//!
//! The stages are `when`, the rule's outline, then `leads_to`, each read of the one record, and a record is at the
//! highest stage that holds of it. Each question must be unsatisfiable:
//! - **No step back.** Under every case of every move, of each record of the type that was there before and is at a
//!   stage short of `leads_to`: a move on the record itself leaves it at a higher stage, or at the same one in the same
//!   status; any other write keeps its status and leaves it at that stage or higher. A record of the type that a move
//!   writes without its being there before, and not as the move's own new record, is at no stage short of `leads_to`.
//! - **A timer of its status.** A timer that waits while its record is in one status, alone among the type's timers on
//!   that status, is armed exactly where a move on the record enters the status and cancelled exactly where one leaves
//!   it (`status_plans`), and a move that keeps the record in the status leaves its arming be. Its fire is let through
//!   whenever the record is in the status: every condition of its move holds, and the authorizer permits it to any caller
//!   with no capped credential that some permit of a move could name by its kind, as the caller who armed it is, under a
//!   timer's cause. It always leaves the status. Once let through it commits: it writes only fields of its own record no
//!   unique key holds, asks for nothing after its commit, takes no input and reads only what never stops a step, the
//!   terms said each of its conditions, the type's status timers each wait a constant time, and every rule the step
//!   checks of the app is proven (`chained_proofs`). So
//!   while a record is in the status the timer is armed, and only a fire that leaves spends the arming.
//! - **Each fire moves it on.** At each stage short of `leads_to`, the record is in the status of such a timer whose
//!   fire takes it to a higher stage.
//!
//! So a record at a stage short of `leads_to` stays in one status with its timer armed until a move takes it higher,
//! and if no other move does, the timer comes due and its fire does, by the kernel's fact that a due timer fires or its
//! give-up is journaled (`DueTimerFiresOrGiveUpIsJournaled`). With finitely many stages, `leads_to` holds. What this
//! leaves to that fact and to the authorizer, and so to the receipt: a give-up, which spends the arming and moves nothing; a
//! held app, whose timers wait; a timer added by an evolution, which arms no record already in its status; and the
//! authorizer's and the step's limits on one request's values and work, past which a fire is refused. A rule whose progress
//! hangs on anything else (a caller acting, a status two timers wait in, a fire that can be refused or stay) asks a
//! question that can be satisfied, and stays unproven.

use alloc::string::String;
use alloc::vec::Vec;

use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Effect, Target};
use temper_ir::kinds::expr::{BinaryOp, Context, Expr, ManyOp, UnaryOp};
use temper_ir::kinds::policy::{ActionRef, Decision, RecordRef, What};
use temper_ir::kinds::principal::Cause;
use temper_ir::kinds::rule::{Rule, RuleForm};
use temper_ir::kinds::timer::TimerWhen;
use temper_ir::limits::{Below, DepthLeft, RECURSION};
use temper_ir::values::{Name, Value};
use temper_step::interpret::Tables;
use temper_step::value_side::{Step, ValueSide};

use super::super::policy::{Asker, CAUSES, questions_of_policy};
use super::super::sorted_terms::{OnSortedTerms, Term, rows_before};
use super::super::truth_text::{all_of, any_of, as_texts, not_text};
use super::{Asking, NoQuestion, OneMove, Reading, RuleObligation, Texts, breaking, kind_of, moves_of, question};

/// What each record liveness rule asks of the chain of stages its record's status timers carry it along: the questions
/// of the facts that would break it, then the authorizer's question of each timer's fire.
pub fn progress_obligations_of(app: &App, asking: Asking) -> Vec<RuleObligation> {
    let depth = DepthLeft::whole(RECURSION);
    let mut side = OnSortedTerms::new(app);
    let before = rows_before(app);
    let (moves, could_not_run) = moves_of(app, &mut side, &before, &depth);
    let mut reading = Reading { app, side };
    let mut all = Vec::new();
    for rule in &app.rules {
        if !matches!(rule.form, RuleForm::RecordLiveness { .. }) {
            continue;
        }
        let questions = if could_not_run.is_empty() {
            chain_questions(&mut reading, rule, &moves, &before, &depth, asking)
        } else {
            Err(NoQuestion::StepCouldNotRun)
        };
        all.push(RuleObligation {
            rule: rule.name.clone(),
            kind: kind_of(rule),
            questions,
        });
    }
    all
}

/// A status timer that can carry a record along: where its status is among the type's, and its fire's move on a record
/// that is there.
struct Driver<'m, 'a> {
    at: usize,
    fire: &'m OneMove<'a, Term>,
}

/// What a record says of each stage and of being in each status.
struct Said {
    stages: Vec<String>,
    statuses: Vec<String>,
}

/// One rule's record type and what is read of it.
struct Chain<'r> {
    record: &'r Name,
    status: &'r Name,
    statuses: Vec<Name>,
    stages: Vec<Expr>,
}

fn chain_questions<'a>(
    reading: &mut Reading<'a, OnSortedTerms<'a>>,
    rule: &Rule,
    moves: &[OneMove<'a, Term>],
    before: &Tables<Term>,
    depth: &Below,
    asking: Asking,
) -> Result<Vec<String>, NoQuestion> {
    let RuleForm::RecordLiveness { record, when, leads_to } = &rule.form else {
        return Err(NoQuestion::LivenessHasNoOutlineLowering);
    };
    let app = reading.app;
    let declared = app.record(record).ok_or(NoQuestion::ReadsWhatHasNoForm)?;
    let statuses: Vec<Name> = declared
        .statuses()
        .map(|statuses| statuses.keys().cloned().collect())
        .unwrap_or_default();
    if statuses.is_empty() {
        return Err(NoQuestion::LivenessHasNoOutlineLowering);
    }
    let mut stages = alloc::vec![when.clone()];
    stages.extend(rule.leads_to_outline.iter().cloned());
    stages.push(leads_to.clone());
    let chain = Chain {
        record,
        status: &declared.status,
        statuses,
        stages,
    };
    let drivers = drivers_of(app, &reading.side, &chain, moves);
    if drivers.is_empty() {
        return Err(NoQuestion::LivenessHasNoOutlineLowering);
    }
    let mut broken = never_back(reading, &chain, moves, before, depth)?;
    broken.extend(carried_on(reading, &chain, &drivers, before, depth)?);
    let mut asked = match asking {
        Asking::OnePerRule => alloc::vec![question(&reading.side, &any_of(&as_texts(&broken)))],
        Asking::OnePerMove => broken.iter().map(|fact| question(&reading.side, fact)).collect(),
    };
    for driver in &drivers {
        let fire = What::Moves {
            record: RecordRef(record.clone()),
            actions: alloc::vec![ActionRef(driver.fire.action.name.clone())],
        };
        let arming = Asker::Arming;
        asked.extend(questions_of_policy(
            app,
            &arming,
            &fire,
            Decision::Permit,
            Some(Cause::TimerFire),
            asking,
        )?);
    }
    Ok(asked)
}

/// The timers that wait while a record of the type is in a status no other of its timers waits in, each with its fire's
/// move on a record that is there.
fn drivers_of<'m, 'a>(
    app: &App,
    side: &OnSortedTerms<'_>,
    chain: &Chain<'_>,
    moves: &'m [OneMove<'a, Term>],
) -> Vec<Driver<'m, 'a>> {
    let mut drivers = Vec::new();
    let waits_in = |status: &Name| {
        app.timers
            .iter()
            .filter(|timer| timer.record.same(chain.record))
            .filter(|timer| matches!(&timer.when, TimerWhen::WhileIn { status: theirs, .. } if theirs.same(status)))
            .count()
    };
    for timer in app.timers.iter().filter(|timer| timer.record.same(chain.record)) {
        let TimerWhen::WhileIn { status, .. } = &timer.when else {
            continue;
        };
        let at = chain.statuses.iter().position(|one| one.same(status));
        let fire = moves.iter().find(|one| {
            one.action.record.same(chain.record) && one.action.name.same(&timer.fires) && one.own == Some(true)
        });
        // Its conditions are asked to hold, so a condition the terms left out of them would make that question too
        // weak: such a fire drives nothing.
        let fire = fire.filter(|fire| {
            commits_once_let_through(app, chain, fire.action) && !side.dropped_a_condition(fire.action, fire.own)
        });
        if let (1, Some(at), Some(fire)) = (waits_in(status), at, fire) {
            drivers.push(Driver { at, fire });
        }
    }
    drivers
}

/// The most milliseconds a status timer of the type may wait, so the due time it gives a commit's time, which a clock
/// keeps below 2^63 milliseconds, fits the seam's 64 bits, and arming it never refuses the move that enters its status
/// (`timer_changes`).
const LONGEST_WAIT: i128 = 0x7fff_ffff_ffff_ffff;

/// Does a move of this action, once its conditions hold and the authorizer lets it through, commit? The step and the commit
/// refuse a move for more than its conditions, and only what the solver's terms say of a fire is asked: so a fire that
/// drives a chain writes only fields of its own record that no unique key of the type holds (no claim, child or make),
/// asks for nothing after its commit, takes no input (a fire carries none, and a key the server fills, such as stored
/// bytes, is missing from it), and reads only what never stops a step (no other table, which the authorizer must also let it
/// read, and no division, list item, map entry, time or text the terms leave unsaid); and each status timer of its
/// type waits a constant count of milliseconds, so arming the one whose status it enters gives a time.
fn commits_once_let_through(app: &App, chain: &Chain<'_>, action: &Action) -> bool {
    let keyed = |field: &Name| {
        app.record(chain.record).is_some_and(|record| {
            record
                .alternate_ids
                .iter()
                .any(|key| key.fields.iter().any(|one| one.same(field)))
        })
    };
    let writes_own_fields = action.effects.iter().all(|effect| match effect {
        Effect::Set {
            on: Target::This,
            field,
            value,
        } => !keyed(field) && never_stops(value),
        Effect::Set {
            on: Target::Child { .. },
            ..
        }
        | Effect::Spawn { .. } => false,
    });
    let waits_are_constant =
        app.timers
            .iter()
            .filter(|timer| timer.record.same(chain.record))
            .all(|timer| match &timer.when {
                TimerWhen::WhileIn { after, .. } => matches!(
                    after,
                    Expr::Literal(Value::Milliseconds(wait)) if wait.small().is_some_and(|wait| wait <= LONGEST_WAIT)
                ),
                TimerWhen::Wait { .. } | TimerWhen::Cron { .. } => true,
            });
    writes_own_fields
        && waits_are_constant
        && action.follow_ons.is_empty()
        && action.input.keys.is_empty()
        && action.guard.iter().all(|require| never_stops(&require.condition))
}

/// Does evaluating this expression never stop a step, as the loader types it? Each of its parts is a form the step
/// evaluates whole on values of its type, or one the solver's terms make a condition of where it can stop (a count's
/// subtraction).
fn never_stops(expr: &Expr) -> bool {
    let mut pending = alloc::vec![expr];
    while let Some(one) = pending.pop() {
        let whole = matches!(
            one,
            Expr::Literal(_)
                | Expr::This
                | Expr::OwnId
                | Expr::Context(Context::Now | Context::Principal)
                | Expr::CausedBy(_)
                | Expr::CallerIs(_)
                | Expr::AgentKindIs(_)
                | Expr::Field { .. }
                | Expr::If { .. }
                | Expr::MakeRecord(_)
                | Expr::With { .. }
                | Expr::Variant { .. }
                | Expr::Many(ManyOp::And | ManyOp::Or, _)
                | Expr::Unary(UnaryOp::Not | UnaryOp::Negate, _)
                | Expr::Binary(
                    BinaryOp::Implies
                        | BinaryOp::Iff
                        | BinaryOp::Equal
                        | BinaryOp::NotEqual
                        | BinaryOp::Add
                        | BinaryOp::Subtract
                        | BinaryOp::Multiply
                        | BinaryOp::Less
                        | BinaryOp::LessOrEqual
                        | BinaryOp::Greater
                        | BinaryOp::GreaterOrEqual,
                    _,
                    _
                )
        );
        if !whole {
            return false;
        }
        pending.extend(one.parts());
    }
    true
}

/// What would let a move take a record back down the chain, or out of its status's timer, or make one part way along
/// it with no timer armed.
fn never_back<'a>(
    reading: &mut Reading<'a, OnSortedTerms<'a>>,
    chain: &Chain<'_>,
    moves: &[OneMove<'a, Term>],
    before: &Tables<Term>,
    depth: &Below,
) -> Result<Vec<String>, NoQuestion> {
    let short = chain.stages.len().saturating_sub(1);
    let table_before = before.get(chain.record).ok_or(NoQuestion::ReadsWhatHasNoForm)?;
    let mut broken = Vec::new();
    for one in moves {
        reading.side.reading_of(one.action, one.own);
        let moved_id = reading.side.moved_id();
        let table_after = one.moved.next.get(chain.record).ok_or(NoQuestion::ReadsWhatHasNoForm)?;
        for (name, id) in &one.moved.written {
            if !name.same(chain.record) {
                continue;
            }
            // Its own record, which the kernel arms and cancels its status timers on.
            let own = one.action.record.same(chain.record) && one.own.is_some() && *id == moved_id;
            let had = reading.side.has_key(table_before, id);
            let there = truth(&reading.side, had)?;
            let row_after = read(reading.side.get(table_after, id))?;
            let after = said_of(reading, chain, &one.moved.next, &row_after, id, depth)?;
            if !(own && one.own == Some(false)) && !OnSortedTerms::says_never(&there) {
                let row_before = read(reading.side.get(table_before, id))?;
                let was = said_of(reading, chain, before, &row_before, id, depth)?;
                let kept: Vec<String> = was
                    .statuses
                    .iter()
                    .zip(&after.statuses)
                    .map(|(was_in, is_in)| all_of(&[was_in.as_str(), is_in.as_str()]))
                    .collect();
                let kept = any_of(&as_texts(&kept));
                for at in 0..short {
                    let same = stage(&after.stages, at)?;
                    let higher = higher(&after.stages, at);
                    let owed = if own {
                        any_of(&[higher.as_str(), all_of(&[same.as_str(), kept.as_str()]).as_str()])
                    } else {
                        all_of(&[kept.as_str(), any_of(&[same.as_str(), higher.as_str()]).as_str()])
                    };
                    let assumed = alloc::vec![there.clone(), at_stage(&was.stages, at)?];
                    broken.extend(breaking::<OnSortedTerms<'_>>(&one.conditions, &assumed, &[owed]));
                }
            }
            if !own && !OnSortedTerms::says_always(&there) {
                for at in 0..short {
                    let assumed = alloc::vec![not_text(&there)];
                    let owed = not_text(&at_stage(&after.stages, at)?);
                    broken.extend(breaking::<OnSortedTerms<'_>>(&one.conditions, &assumed, &[owed]));
                }
            }
        }
    }
    Ok(broken)
}

/// What would let a timer's fire be refused or stay in its status, or leave a record part way along the chain with no
/// fire that takes it higher.
fn carried_on<'a>(
    reading: &mut Reading<'a, OnSortedTerms<'a>>,
    chain: &Chain<'_>,
    drivers: &[Driver<'_, 'a>],
    before: &Tables<Term>,
    depth: &Below,
) -> Result<Vec<String>, NoQuestion> {
    let short = chain.stages.len().saturating_sub(1);
    let table_before = before.get(chain.record).ok_or(NoQuestion::ReadsWhatHasNoForm)?;
    let id = reading.side.moved_id();
    let own_fact = reading.side.own_record_fact(chain.record, true);
    let had = reading.side.has_key(table_before, &id);
    let there = truth(&reading.side, had)?;
    let row_before = read(reading.side.get(table_before, &id))?;
    let was = said_of(reading, chain, before, &row_before, &id, depth)?;
    // A fire's record is there, and its move runs under a timer's cause and no other.
    let mut fired = alloc::vec![there, own_fact];
    for cause in CAUSES {
        let made = reading.side.caused_by(cause);
        let said = truth(&reading.side, made)?;
        fired.push(if cause == Cause::TimerFire {
            said
        } else {
            not_text(&said)
        });
    }
    let mut broken = Vec::new();
    let mut moves_on: Vec<Vec<String>> = alloc::vec![Vec::new(); short];
    // What only names a text is assumed, never asked: a name is anything until its condition says what it is.
    let mut namings = Vec::new();
    for driver in drivers {
        let fire = driver.fire;
        reading.side.reading_of(fire.action, fire.own);
        let table_after = fire
            .moved
            .next
            .get(chain.record)
            .ok_or(NoQuestion::ReadsWhatHasNoForm)?;
        let row_after = read(reading.side.get(table_after, &id))?;
        let after = said_of(reading, chain, &fire.moved.next, &row_after, &id, depth)?;
        let was_in = was.statuses.get(driver.at).ok_or(NoQuestion::ReadsWhatHasNoForm)?;
        let is_in = after.statuses.get(driver.at).ok_or(NoQuestion::ReadsWhatHasNoForm)?;
        let (named, asked): (Vec<String>, Vec<String>) = fire
            .conditions
            .iter()
            .cloned()
            .partition(|condition| reading.side.only_names(condition));
        let mut assumed = fired.clone();
        assumed.push(was_in.clone());
        assumed.extend(named.iter().cloned());
        // Its fire is let through wherever the record is in its status, and leaves it.
        broken.extend(breaking::<OnSortedTerms<'_>>(&[], &assumed, &asked));
        broken.extend(breaking::<OnSortedTerms<'_>>(
            &fire.conditions,
            &assumed,
            &[not_text(is_in)],
        ));
        for (at, moved_on) in moves_on.iter_mut().enumerate() {
            let mut parts = alloc::vec![was_in.clone()];
            parts.extend(asked.iter().cloned());
            parts.push(higher(&after.stages, at));
            moved_on.push(all_of(&as_texts(&parts)));
        }
        namings.extend(named);
    }
    // At each stage short of `leads_to`, the record is in the status of a timer whose fire takes it higher.
    for (at, moved_on) in moves_on.iter().enumerate() {
        let mut assumed = fired.clone();
        assumed.push(at_stage(&was.stages, at)?);
        assumed.extend(namings.iter().cloned());
        broken.extend(breaking::<OnSortedTerms<'_>>(
            &[],
            &assumed,
            &[any_of(&as_texts(moved_on))],
        ));
    }
    Ok(broken)
}

/// What one row says of each stage, and of being in each status as the kernel reads it to arm and cancel a timer.
fn said_of<'a>(
    reading: &mut Reading<'a, OnSortedTerms<'a>>,
    chain: &Chain<'_>,
    tables: &Tables<Term>,
    row: &Term,
    id: &Term,
    depth: &Below,
) -> Result<Said, NoQuestion> {
    let mut stages = Vec::new();
    for expr in &chain.stages {
        stages.push(
            reading
                .on_row(expr, tables, row, id, depth)
                .ok_or(NoQuestion::ReadsWhatHasNoForm)?,
        );
    }
    let mut statuses = Vec::new();
    for status in &chain.statuses {
        let held = read(reading.side.field(row, chain.record, chain.status))?;
        let is_in = reading.side.is_variant(&held, status);
        statuses.push(truth(&reading.side, is_in)?);
    }
    Ok(Said { stages, statuses })
}

fn read(made: Step<Term>) -> Result<Term, NoQuestion> {
    made.map_err(|_| NoQuestion::ReadsWhatHasNoForm)
}

fn truth(side: &OnSortedTerms<'_>, made: Step<Term>) -> Result<String, NoQuestion> {
    side.truth_text(&read(made)?).ok_or(NoQuestion::ReadsWhatHasNoForm)
}

fn stage(stages: &[String], at: usize) -> Result<String, NoQuestion> {
    stages.get(at).cloned().ok_or(NoQuestion::ReadsWhatHasNoForm)
}

/// That a stage above this one holds.
fn higher(stages: &[String], at: usize) -> String {
    any_of(&as_texts(stages.get(at.saturating_add(1)..).unwrap_or_default()))
}

/// That this is the highest stage that holds.
fn at_stage(stages: &[String], at: usize) -> Result<String, NoQuestion> {
    Ok(all_of(&[
        stage(stages, at)?.as_str(),
        not_text(&higher(stages, at)).as_str(),
    ]))
}
