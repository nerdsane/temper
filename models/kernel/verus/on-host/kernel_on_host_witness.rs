// Witness runs for kernel_on_host_proof.rs: concrete runs from the initial state, checked step by step,
// so the proof is not about steps that never happen. Each run ends with theorem_every_run applied to it.
// Together they take every step of the host and every input of the machine:
//   run_compaction            CacheSnapshot, Ship, Compact, a load through the snapshot, a repeat answered
//                             from the index below the compacted prefix, TakeOver after a compaction, a replaced holder's own files.
//   run_a_late_write_is_restored  TakeOver reading a replaced holder, a late write restored with its client never
//                             answered, a repeat that finds it, and a holder older than the owner listing.
//   run_log_fence_and_timers  Request (a commit, a first receipt, a different fingerprint, a refusal),
//                             commit time held while the clock steps back, MakeDurable, Release, TakeOver,
//                             a replaced holder's handler, a retry that commits again on the new history,
//                             a key that commits again after its window, DueTimer (too early, applied,
//                             repeated, refused by the app, cancelled), TimerGaveUp, Cancel.
//   run_messages              Deliver, Receive (Apply, Reject, a repeat from the index, a copy past the
//                             bound), ReceiveReply (applied, refused, a second reply), EndUnknown (too early,
//                             then journaled), a timer set by a message, a send out of the tenant.
//   run_claims                Ask, GrantClaim (Claim, Taken of another actor and of its own binding, a repeat
//                             after a release), GotClaim (Granted, Taken, Released, a grant read after the
//                             abandon), AskCheck, AnswerCheck (bound, Abandon), SettleClaim (Bind, Release),
//                             GiveUp, a use spent, and a use that cannot be given back.
//   run_calls                 Call, Begin, a request sent once, Perform (three ways), EndCall (answer, unknown,
//                             transient), G-QUERY, Query, QueryTimeout, AnswerStatus, GotStatus (done, not
//                             done), Unsettled, a final call that begins no more, G-ONE.

#[path = "kernel_on_host_proof.rs"]
pub mod kernel_on_host_proof;

use vstd::prelude::*;
use kernel_on_host_proof::*;

verus! {

pub open spec fn actor_a() -> Scope { Scope { tenant: 1, app: 1, actor: 1 } }
pub open spec fn actor_b() -> Scope { Scope { tenant: 1, app: 1, actor: 2 } }
pub open spec fn registry() -> Scope { Scope { tenant: 1, app: 1, actor: 3 } }
pub open spec fn control() -> Scope { Scope { tenant: 1, app: 1, actor: 4 } }

/// S2's constants (2.1): WINDOW 6, MSG_BOUND 3, SKEW 1, CALL_TRIES 2. App: move 99, message 99 and touch 99
/// are refused. Destination 1 has a status query. Destination 2 is at most once.
pub open spec fn wc() -> Consts {
    Consts {
        scopes: set![actor_a(), actor_b(), registry(), control()],
        window: Some(6),
        message_bound: Some(3),
        skew: 1,
        clocks_within_skew: true,
        call_tries: 2,
        app_start: 0,
        app_step: |app: AppState, position: nat, r: Commit| app,
        app_allows: |app: AppState, mv: ClientMove, control_position: nat| mv != ClientMove::Plain(99),
        app_allows_message: |app: AppState, body: MessageBody, control_position: nat| body != MessageBody::AppMove(99),
        app_allows_touch: |app: AppState, target: nat, control_position: nat| target != 99,
        holds_uses: |h: Scope| h == control(),
        has_status_query: |dest: nat| dest == 1,
        at_most_once: |dest: nat| dest == 2,
    }
}

pub open spec fn empty_history() -> Seq<Commit> {
    Seq::empty()
}

pub open spec fn start() -> State {
    State {
        actors: Map::empty().insert(actor_a(), start_actor(wc())).insert(actor_b(), start_actor(wc())).insert(registry(), start_actor(wc())).insert(control(), start_actor(wc())),
        wire: Set::empty(),
        egress: Set::empty(),
        performed: Set::empty(),
        attempts_sent: Seq::empty(),
        true_time: 0,
    }
}

pub open spec fn moment(now: int, control_position: nat, true_time: int) -> Moment {
    Moment { now, control_position, true_time }
}

pub open spec fn with_work(s: State, a: Scope, generation: nat, work: Work) -> State {
    State { actors: s.actors.insert(a, ActorOnHost { owner: s.actors[a].owner, work: s.actors[a].work.insert(generation, work) }), ..s }
}

pub open spec fn client_commit(key: nat, mv: ClientMove, who: nat, carries: Option<ClaimId>, at: int, put_at: int, cause: Cause) -> Commit {
    Commit { key: Key::Client(key), fingerprint: Some(Fingerprint { mv, who }), op: Op::Client(mv), carries, at, control_position: 0, put_at, cause }
}

pub open spec fn kernel_commit(op: Op, at: int, put_at: int, cause: Cause) -> Commit {
    Commit { key: kernel_key(op)->0, fingerprint: None, op, carries: None, at, control_position: 0, put_at, cause }
}

pub proof fn lemma_start()
    ensures
        init(wc(), start()),
        is_run(wc(), seq![start()]),
        window_is_safe_for_messages(wc()),
{
    let c = wc();
    let s = start();
    assert(c.scopes =~= s.actors.dom());
    assert(seq![start()][0] == start());
}

pub proof fn lemma_empty_history(c: Consts, a: Scope)
    ensures
        fold(c, a, empty_history()) == start_state(c),
        history_of(start(), actor_a()) == empty_history(),
        history_of(start(), actor_b()) == empty_history(),
        history_of(start(), registry()) == empty_history(),
        history_of(start(), control()) == empty_history(),
{
    assert(start_actor(wc()).work[0nat].history =~= empty_history());
}

pub proof fn lemma_extend(c: Consts, run: Seq<State>, s: State, step: Step, s2: State) -> (longer: Seq<State>)
    requires
        is_run(c, run),
        run.last() == s,
        next_step(c, s, s2, step),
    ensures
        is_run(c, longer),
        longer.last() == s2,
{
    let longer = run.push(s2);
    assert(longer[0] == run[0]);
    assert forall|i: int| 0 <= i < longer.len() - 1 implies next(c, #[trigger] longer[i], longer[i + 1]) by {
        if i < run.len() - 1 {
            assert(longer[i] == run[i]);
            assert(longer[i + 1] == run[i + 1]);
            assert(next(c, run[i], run[i + 1]));
        } else {
            assert(longer[i] == s);
            assert(longer[i + 1] == s2);
            assert(next_step(c, longer[i], longer[i + 1], step));
        }
    }
    assert(longer.last() == s2);
    longer
}

/// A load through the holder's snapshot is the fold of its history: every state of a run has the invariant.
pub proof fn lemma_load_in_a_run(c: Consts, run: Seq<State>, s: State, a: Scope, generation: nat)
    requires
        is_run(c, run),
        run.last() == s,
        c.scopes.contains(a),
        s.actors[a].work.contains_key(generation),
    ensures
        load(c, a, s.actors[a].work[generation], s.actors[a].work[generation].history.len()) == fold(c, a, s.actors[a].work[generation].history),
{
    lemma_every_state_keeps_inv(c, run, run.len() - 1);
    assert(actor_ok(c, s, a));
    assert(work_ok(c, s, a, s.actors[a].work[generation]));
    lemma_load_gives_the_fold(c, a, s.actors[a].work[generation]);
}

/// The current holder of `a` runs `input`, and it commits `r`.
pub proof fn commit_step(c: Consts, run: Seq<State>, s: State, a: Scope, input: Input, m: Moment, history: Seq<Commit>, st: ActorState, position: nat, r: Commit, leaving: Option<Item>) -> (longer: Seq<State>)
    requires
        is_run(c, run),
        run.last() == s,
        c.scopes.contains(a),
        s.actors[a].work.contains_key(s.actors[a].owner),
        history_of(s, a) == history,
        fold(c, a, history) == st,
        history.len() == position,
        input_has_arrived(s, input),
        g_now(c, s, m),
        decide(c, a, st, position, input, m) == (Decision::Effects { commit: Some(r), leaving }),
    ensures
        is_run(c, longer),
        longer.last() == with_work(s, a, s.actors[a].owner, work_after_transaction(a, current(s, a), Some(r), leaving)),
        fold(c, a, history.push(r)) == fold_commit(c, a, st, position, r),
{
    assert(history.push(r).drop_last() =~= history);
    let step = Step::RunHandler { a, generation: s.actors[a].owner, input, moment: m };
    let s2 = with_work(s, a, s.actors[a].owner, work_after_transaction(a, current(s, a), Some(r), leaving));
    assert(next_step(c, s, s2, step));
    lemma_extend(c, run, s, step, s2)
}

/// The current holder of `a` runs `input`, writes nothing, and sends at most one item.
pub proof fn reply_step(c: Consts, run: Seq<State>, s: State, a: Scope, input: Input, m: Moment, history: Seq<Commit>, st: ActorState, position: nat, leaving: Option<Item>) -> (longer: Seq<State>)
    requires
        is_run(c, run),
        run.last() == s,
        c.scopes.contains(a),
        s.actors[a].work.contains_key(s.actors[a].owner),
        history_of(s, a) == history,
        fold(c, a, history) == st,
        history.len() == position,
        input_has_arrived(s, input),
        g_now(c, s, m),
        decide(c, a, st, position, input, m) == (Decision::Effects { commit: None, leaving }),
    ensures
        is_run(c, longer),
        longer.last() == with_work(s, a, s.actors[a].owner, work_after_transaction(a, current(s, a), None, leaving)),
{
    let step = Step::RunHandler { a, generation: s.actors[a].owner, input, moment: m };
    let s2 = with_work(s, a, s.actors[a].owner, work_after_transaction(a, current(s, a), None, leaving));
    assert(next_step(c, s, s2, step));
    lemma_extend(c, run, s, step, s2)
}

/// The machine refuses, and nothing takes effect.
pub proof fn refused_step(c: Consts, run: Seq<State>, s: State, a: Scope, input: Input, m: Moment, history: Seq<Commit>, st: ActorState, position: nat) -> (longer: Seq<State>)
    requires
        is_run(c, run),
        run.last() == s,
        c.scopes.contains(a),
        s.actors[a].work.contains_key(s.actors[a].owner),
        history_of(s, a) == history,
        fold(c, a, history) == st,
        history.len() == position,
        input_has_arrived(s, input),
        g_now(c, s, m),
        decide(c, a, st, position, input, m) == Decision::Refused,
    ensures
        is_run(c, longer),
        longer.last() == s,
{
    let step = Step::RunHandler { a, generation: s.actors[a].owner, input, moment: m };
    assert(next_step(c, s, s, step));
    lemma_extend(c, run, s, step, s)
}

/// A replaced holder runs a handler on its own work. It writes there and goes no further.
pub proof fn replaced_step(c: Consts, run: Seq<State>, s: State, a: Scope, generation: nat, input: Input, m: Moment, history: Seq<Commit>, st: ActorState, position: nat, r: Commit, leaving: Option<Item>) -> (longer: Seq<State>)
    requires
        is_run(c, run),
        run.last() == s,
        c.scopes.contains(a),
        s.actors[a].work.contains_key(generation),
        generation != s.actors[a].owner,
        s.actors[a].work[generation].history == history,
        fold(c, a, history) == st,
        history.len() == position,
        input_has_arrived(s, input),
        g_now(c, s, m),
        decide(c, a, st, position, input, m) == (Decision::Effects { commit: Some(r), leaving }),
    ensures
        is_run(c, longer),
        longer.last() == with_work(s, a, generation, work_after_transaction(a, s.actors[a].work[generation], Some(r), leaving)),
        fold(c, a, history.push(r)) == fold_commit(c, a, st, position, r),
{
    assert(history.push(r).drop_last() =~= history);
    let step = Step::RunHandler { a, generation, input, moment: m };
    let s2 = with_work(s, a, generation, work_after_transaction(a, s.actors[a].work[generation], Some(r), leaving));
    assert(next_step(c, s, s2, step));
    lemma_extend(c, run, s, step, s2)
}

pub proof fn tick_step(c: Consts, run: Seq<State>, s: State) -> (longer: Seq<State>)
    requires
        is_run(c, run),
        run.last() == s,
    ensures
        is_run(c, longer),
        longer.last() == (State { true_time: s.true_time + 1, ..s }),
{
    lemma_extend(c, run, s, Step::Tick, State { true_time: s.true_time + 1, ..s })
}

pub proof fn durable_step(c: Consts, run: Seq<State>, s: State, a: Scope, durable: nat) -> (longer: Seq<State>)
    requires
        is_run(c, run),
        run.last() == s,
        c.scopes.contains(a),
        s.actors[a].work.contains_key(s.actors[a].owner),
        current(s, a).durable <= durable <= current(s, a).history.len(),
    ensures
        is_run(c, longer),
        longer.last() == with_work(s, a, s.actors[a].owner, Work { durable, ..current(s, a) }),
{
    let s2 = with_work(s, a, s.actors[a].owner, Work { durable, ..current(s, a) });
    let step = Step::MakeDurable { a, generation: s.actors[a].owner, durable };
    assert(next_step(c, s, s2, step));
    lemma_extend(c, run, s, step, s2)
}

pub open spec fn after_release(s: State, a: Scope, sent: Sent) -> State {
    State {
        actors: s.actors.insert(a, ActorOnHost { owner: s.actors[a].owner, work: s.actors[a].work.insert(s.actors[a].owner, Work { waiting: current(s, a).waiting.remove(sent), ..current(s, a) }) }),
        wire: s.wire.insert(sent),
        attempts_sent: if sent.item is CallRequest { s.attempts_sent.push(sent) } else { s.attempts_sent },
        ..s
    }
}

pub proof fn release_step(c: Consts, run: Seq<State>, s: State, a: Scope, sent: Sent) -> (longer: Seq<State>)
    requires
        is_run(c, run),
        run.last() == s,
        c.scopes.contains(a),
        s.actors[a].work.contains_key(s.actors[a].owner),
        current(s, a).waiting.contains(sent),
        sent.after <= current(s, a).durable,
    ensures
        is_run(c, longer),
        longer.last() == after_release(s, a, sent),
{
    let s2 = after_release(s, a, sent);
    let step = Step::Release { a, generation: s.actors[a].owner, sent };
    assert(next_step(c, s, s2, step));
    lemma_extend(c, run, s, step, s2)
}

pub open spec fn after_take_over(c: Consts, s: State, a: Scope, keep: nat, new_generation: nat) -> State {
    after_a_listing(c, s, a, s.actors[a].owner, keep, new_generation)
}

pub proof fn take_over_step(c: Consts, run: Seq<State>, s: State, a: Scope, keep: nat, new_generation: nat, restored: Seq<Commit>) -> (longer: Seq<State>)
    requires
        is_run(c, run),
        run.last() == s,
        c.scopes.contains(a),
        s.actors[a].work.contains_key(s.actors[a].owner),
        !s.actors[a].work.contains_key(new_generation),
        new_generation > s.actors[a].owner,
        current(s, a).durable <= keep <= current(s, a).history.len(),
        current(s, a).snapshot_at <= keep,
        current(s, a).copy.len() <= keep,
        current(s, a).history.take(keep as int) =~= restored,
    ensures
        is_run(c, longer),
        longer.last() == after_take_over(c, s, a, keep, new_generation),
{
    let s2 = after_take_over(c, s, a, keep, new_generation);
    let step = Step::TakeOver { a, from: s.actors[a].owner, keep, new_generation };
    assert(next_step(c, s, s2, step));
    lemma_extend(c, run, s, step, s2)
}

pub open spec fn after_a_listing(c: Consts, s: State, a: Scope, from: nat, keep: nat, new_generation: nat) -> State {
    let read = s.actors[a].work[from];
    State {
        actors: s.actors.insert(a, ActorOnHost {
            owner: if new_generation > s.actors[a].owner { new_generation } else { s.actors[a].owner },
            work: s.actors[a].work.insert(new_generation, Work {
                history: read.history.take(keep as int),
                durable: current(s, a).durable,
                waiting: Set::empty(),
                snapshot: load(c, a, read, keep),
                snapshot_at: keep,
                copy: read.copy,
                base: read.base,
            }),
        }),
        ..s
    }
}

/// A new holder lists what a restore reads, from a holder that may have been replaced.
pub proof fn listing_step(c: Consts, run: Seq<State>, s: State, a: Scope, from: nat, keep: nat, new_generation: nat) -> (longer: Seq<State>)
    requires
        is_run(c, run),
        run.last() == s,
        c.scopes.contains(a),
        s.actors[a].work.contains_key(from),
        s.actors[a].work.contains_key(s.actors[a].owner),
        !s.actors[a].work.contains_key(new_generation),
        current(s, a).durable <= keep <= s.actors[a].work[from].history.len(),
        s.actors[a].work[from].history.take(current(s, a).durable as int) == current(s, a).history.take(current(s, a).durable as int),
        s.actors[a].work[from].snapshot_at <= keep,
        s.actors[a].work[from].copy.len() <= keep,
    ensures
        is_run(c, longer),
        longer.last() == after_a_listing(c, s, a, from, keep, new_generation),
{
    let s2 = after_a_listing(c, s, a, from, keep, new_generation);
    let step = Step::TakeOver { a, from, keep, new_generation };
    assert(next_step(c, s, s2, step));
    lemma_extend(c, run, s, step, s2)
}

/// Perform of 4.6.
pub open spec fn after_perform(s: State, request: Sent, performs: bool, answer: Option<CallResult>) -> State {
    State {
        performed: if performs { s.performed.insert((request.item->CallRequest_dest, request.item->CallRequest_call)) } else { s.performed },
        egress: match answer {
            Some(result) => s.egress.insert(EgressAnswer::Call { request, result }),
            None => s.egress,
        },
        ..s
    }
}

pub proof fn perform_step(c: Consts, run: Seq<State>, s: State, request: Sent, performs: bool, answer: Option<CallResult>) -> (longer: Seq<State>)
    requires
        is_run(c, run),
        run.last() == s,
        s.wire.contains(request),
        request.item is CallRequest,
        (performs && (answer == Some(CallResult::Answer) || answer is None)) || (!performs && answer == Some(CallResult::Transient)),
    ensures
        is_run(c, longer),
        longer.last() == after_perform(s, request, performs, answer),
{
    let s2 = after_perform(s, request, performs, answer);
    let step = Step::DestinationPerforms { request, performs, answer };
    assert(next_step(c, s, s2, step));
    lemma_extend(c, run, s, step, s2)
}

/// AnswerStatus of 4.6.
pub proof fn status_step(c: Consts, run: Seq<State>, s: State, request: Sent, done: bool) -> (longer: Seq<State>)
    requires
        is_run(c, run),
        run.last() == s,
        s.wire.contains(request),
        request.item is StatusRequest,
        done ==> s.performed.contains((request.item->StatusRequest_dest, request.item->StatusRequest_call)),
    ensures
        is_run(c, longer),
        longer.last() == (State { egress: s.egress.insert(EgressAnswer::Status { request, done }), ..s }),
{
    let s2 = State { egress: s.egress.insert(EgressAnswer::Status { request, done }), ..s };
    let step = Step::DestinationAnswersStatus { request, done };
    assert(next_step(c, s, s2, step));
    lemma_extend(c, run, s, step, s2)
}

pub proof fn lemma_at_all_properties(c: Consts, run: Seq<State>, s: State)
    requires
        is_run(c, run),
        run.last() == s,
    ensures
        all_properties(c, s),
{
    theorem_every_run(c, run, run.len() - 1);
}

pub proof fn cache_step(c: Consts, run: Seq<State>, s: State, a: Scope, generation: nat, at: nat) -> (longer: Seq<State>)
    requires
        is_run(c, run),
        run.last() == s,
        c.scopes.contains(a),
        s.actors[a].work.contains_key(generation),
        s.actors[a].work[generation].snapshot_at <= at <= s.actors[a].work[generation].history.len(),
    ensures
        is_run(c, longer),
        longer.last() == with_files(s, a, generation, Work { snapshot: load(c, a, s.actors[a].work[generation], at), snapshot_at: at, ..s.actors[a].work[generation] }),
{
    let s2 = with_files(s, a, generation, Work { snapshot: load(c, a, s.actors[a].work[generation], at), snapshot_at: at, ..s.actors[a].work[generation] });
    let step = Step::CacheSnapshot { a, generation, at };
    assert(next_step(c, s, s2, step));
    lemma_extend(c, run, s, step, s2)
}

pub proof fn ship_step(c: Consts, run: Seq<State>, s: State, a: Scope, generation: nat, to: nat) -> (longer: Seq<State>)
    requires
        is_run(c, run),
        run.last() == s,
        c.scopes.contains(a),
        s.actors[a].work.contains_key(generation),
        s.actors[a].work[generation].copy.len() <= to <= s.actors[a].work[generation].history.len(),
    ensures
        is_run(c, longer),
        longer.last() == with_files(s, a, generation, Work { copy: s.actors[a].work[generation].history.take(to as int), ..s.actors[a].work[generation] }),
{
    let s2 = with_files(s, a, generation, Work { copy: s.actors[a].work[generation].history.take(to as int), ..s.actors[a].work[generation] });
    let step = Step::Ship { a, generation, to };
    assert(next_step(c, s, s2, step));
    lemma_extend(c, run, s, step, s2)
}

pub proof fn compact_step(c: Consts, run: Seq<State>, s: State, a: Scope, generation: nat, to: nat) -> (longer: Seq<State>)
    requires
        is_run(c, run),
        run.last() == s,
        c.scopes.contains(a),
        s.actors[a].work.contains_key(generation),
        g_snapcover(s.actors[a].work[generation], to),
        to > s.actors[a].work[generation].base,
    ensures
        is_run(c, longer),
        longer.last() == with_files(s, a, generation, Work { base: to, ..s.actors[a].work[generation] }),
{
    let s2 = with_files(s, a, generation, Work { base: to, ..s.actors[a].work[generation] });
    let step = Step::Compact { a, generation, to };
    assert(next_step(c, s, s2, step));
    lemma_extend(c, run, s, step, s2)
}

/// S-LOG-10. Two commits, both durable. Holder 0 caches a snapshot at 1, ships both and compacts to 1. A load through the snapshot gives
/// the state a handler decides on, and a repeat of the first key, whose record is below the compacted prefix, finds its first receipt in the index. A
/// new holder takes over from those files, and goes on writing above them. Its restore read the snapshot of the area it took.
pub proof fn run_compaction() {
    let c = wc();
    let a = actor_a();
    lemma_start();
    lemma_empty_history(c, a);
    let s0 = start();
    let run0 = seq![s0];
    assert(run0.last() == s0);
    let (mv1, mv2, mv3) = (ClientMove::Plain(1), ClientMove::Plain(2), ClientMove::Plain(3));
    let input1 = Input::Request { key: 1, mv: mv1, who: 1 };
    let r1 = client_commit(1, mv1, 1, None, 0, 0, Cause::Nothing);
    let receipt1 = Item::Answer(Answer::Receipt { key: 1, fingerprint: Fingerprint { mv: mv1, who: 1 }, position: 0 });
    let run1 = commit_step(c, run0, s0, a, input1, moment(0, 0, 0), empty_history(), start_state(c), 0, r1, Some(receipt1));
    let s1 = run1.last();
    let history1 = empty_history().push(r1);
    let st1 = fold_commit(c, a, start_state(c), 0, r1);

    let r2 = client_commit(2, mv2, 1, None, 0, 0, Cause::Nothing);
    let receipt2 = Item::Answer(Answer::Receipt { key: 2, fingerprint: Fingerprint { mv: mv2, who: 1 }, position: 1 });
    let run2 = commit_step(c, run1, s1, a, Input::Request { key: 2, mv: mv2, who: 1 }, moment(0, 0, 0), history1, st1, 1, r2, Some(receipt2));
    let s2 = run2.last();
    let history2 = history1.push(r2);
    let st2 = fold_commit(c, a, st1, 1, r2);
    let run3 = durable_step(c, run2, s2, a, 2);
    let s3 = run3.last();

    let run4 = cache_step(c, run3, s3, a, 0, 1);
    let s4 = run4.last();
    let run5 = ship_step(c, run4, s4, a, 0, 2);
    let s5 = run5.last();
    let run6 = compact_step(c, run5, s5, a, 0, 1);
    let s6 = run6.last();
    assert(current(s6, a).base == 1 && current(s6, a).snapshot_at == 1 && current(s6, a).copy.len() == 2);

    // The record of key 1 is below what is compacted, and its receipt comes from the snapshot's index: a load through the snapshot gives st2.
    lemma_load_in_a_run(c, run6, s6, a, 0);
    assert(load(c, a, current(s6, a), 2) == st2);
    let run7 = reply_step(c, run6, s6, a, input1, moment(0, 0, 0), history2, st2, 2, Some(receipt1));
    let s7 = run7.last();
    let sent1 = Sent { from: a, after: 2, item: receipt1 };
    let run8 = release_step(c, run7, s7, a, sent1);
    let s8 = run8.last();
    assert(s8.wire.contains(sent1));

    // A takeover reads holder 0's snapshot and its log after that, up to all that landed, with the copy and what is compacted.
    assert(history2.take(2) =~= history2);
    let run9 = take_over_step(c, run8, s8, a, 2, 1, history2);
    let s9 = run9.last();
    assert(s9.actors[a].owner == 1);
    assert(current(s9, a).base == 1 && current(s9, a).snapshot_at == 2 && current(s9, a).copy.len() == 2);
    assert(history_of(s9, a) == history2);

    // The new holder writes above the compacted prefix. Holder 0's own files stay in its own area.
    let r3 = client_commit(3, mv3, 1, None, 0, 0, Cause::Nothing);
    let receipt3 = Item::Answer(Answer::Receipt { key: 3, fingerprint: Fingerprint { mv: mv3, who: 1 }, position: 2 });
    let run10 = commit_step(c, run9, s9, a, Input::Request { key: 3, mv: mv3, who: 1 }, moment(0, 0, 0), history2, st2, 2, r3, Some(receipt3));
    let s10 = run10.last();
    assert(s10.actors[a].work[0nat].snapshot_at == 1);
    lemma_at_all_properties(c, run10, s10);
    // Both holders' work has every record readable, the one below the compacted prefix from the copy.
    assert(c.scopes.contains(a) && s10.actors[a].work.contains_key(1nat));
    assert(every_move_stays_readable(c, a, s10.actors[a].work[1nat]));
    assert(history_at(s10.actors[a].work[1nat], 0) == s10.actors[a].work[1nat].history[0]);
}

/// Section 0's restore window. Holder 0's first write has not landed when holder 3 lists, so holder 3's restore is empty.
/// Holder 0 goes on: its second write lands while the epoch has moved. Holder 3 fails before its first snapshot, and holder 5's
/// restore reads holder 0, so both writes are visible though no client was answered. A retry finds its first commit there. Holder 4,
/// which claimed earlier and lists late, reads holder 0 too and does not become the owner.
pub proof fn run_a_late_write_is_restored() {
    let c = wc();
    lemma_start();
    lemma_empty_history(c, actor_a());
    let s0 = start();
    let run0 = seq![s0];
    assert(run0.last() == s0);
    let input1 = Input::Request { key: 1, mv: ClientMove::Plain(1), who: 1 };
    let r1 = client_commit(1, ClientMove::Plain(1), 1, None, 0, 0, Cause::Nothing);
    let item1 = Item::Answer(Answer::Receipt { key: 1, fingerprint: Fingerprint { mv: ClientMove::Plain(1), who: 1 }, position: 0 });
    let run1 = commit_step(c, run0, s0, actor_a(), input1, moment(0, 0, 0), empty_history(), start_state(c), 0, r1, Some(item1));
    let s1 = run1.last();
    let history1 = empty_history().push(r1);
    let st1 = fold_commit(c, actor_a(), start_state(c), 0, r1);

    // Holder 3 lists nothing: nothing of holder 0's has landed.
    assert(history1.take(0) =~= empty_history().take(0));
    let run2 = listing_step(c, run1, s1, actor_a(), 0, 0, 3);
    let s2 = run2.last();
    assert(s2.actors[actor_a()].owner == 3);
    assert(s2.actors[actor_a()].work[0].history == history1);

    // Holder 0 is replaced and writes again. Its reply stays at the recheck.
    let input2 = Input::Request { key: 2, mv: ClientMove::Plain(2), who: 1 };
    let r2 = client_commit(2, ClientMove::Plain(2), 1, None, 0, 0, Cause::Nothing);
    let item2 = Item::Answer(Answer::Receipt { key: 2, fingerprint: Fingerprint { mv: ClientMove::Plain(2), who: 1 }, position: 1 });
    let run3 = replaced_step(c, run2, s2, actor_a(), 0, input2, moment(0, 0, 0), history1, st1, 1, r2, Some(item2));
    let s3 = run3.last();
    let history2 = history1.push(r2);
    let st2 = fold_commit(c, actor_a(), st1, 1, r2);
    assert(s3.actors[actor_a()].work[0].history == history2);
    assert(forall|x: State| !#[trigger] release(c, s3, x, actor_a(), 0, Sent { from: actor_a(), after: 2, item: item2 }));

    // Holder 3 failed before its first snapshot. Holder 5 lists holder 0's files, the late write included.
    assert(history2.take(2) =~= history2);
    assert(history_of(s3, actor_a()).take(0) =~= history2.take(0));
    let run4 = listing_step(c, run3, s3, actor_a(), 0, 2, 5);
    let s4 = run4.last();
    assert(s4.actors[actor_a()].owner == 5);
    assert(history_of(s4, actor_a()) == history2);

    // A retry of the first key finds its commit, never answered until now, and gets its first receipt.
    let repeat = Item::Answer(Answer::Receipt { key: 1, fingerprint: Fingerprint { mv: ClientMove::Plain(1), who: 1 }, position: 0 });
    let sent = Sent { from: actor_a(), after: 2, item: repeat };
    let run5 = reply_step(c, run4, s4, actor_a(), input1, moment(0, 0, 0), history2, st2, 2, Some(repeat));
    let s5 = run5.last();
    let run6 = durable_step(c, run5, s5, actor_a(), 2);
    let s6 = run6.last();
    let run7 = release_step(c, run6, s6, actor_a(), sent);
    let s7 = run7.last();
    assert(s7.wire.contains(sent));

    // Holder 4 claimed before holder 5 and lists late. It holds what is durable, and the owner stays holder 5.
    assert(history_of(s7, actor_a()) == history2);
    assert(s7.actors[actor_a()].work[0].history == history2);
    let run8 = listing_step(c, run7, s7, actor_a(), 0, 2, 4);
    let s8 = run8.last();
    assert(s8.actors[actor_a()].owner == 5);
    assert(history_of(s8, actor_a()) == history2);
    lemma_at_all_properties(c, run8, s8);
}

/// The log, the reply fence and timers, on one actor.
pub proof fn run_log_fence_and_timers() {
    let c = wc();
    lemma_start();
    lemma_empty_history(c, actor_a());
    let s0 = start();
    let run0 = seq![s0];
    assert(run0.last() == s0);
    let run1 = tick_step(c, run0, s0);
    let s1 = run1.last();
    let run2 = tick_step(c, run1, s1);
    let s2 = run2.last();
    let run3 = tick_step(c, run2, s2);
    let s3 = run3.last();

    // The clock reads 4, and the first commit takes time 4.
    let r1 = client_commit(1, ClientMove::Arm { due: 5, target: 1 }, 1, None, 4, 3, Cause::Nothing);
    let item1 = Item::Answer(Answer::Receipt { key: 1, fingerprint: Fingerprint { mv: ClientMove::Arm { due: 5, target: 1 }, who: 1 }, position: 0 });
    let sent1 = Sent { from: actor_a(), after: 1, item: item1 };
    let run4 = commit_step(c, run3, s3, actor_a(), Input::Request { key: 1, mv: ClientMove::Arm { due: 5, target: 1 }, who: 1 }, moment(4, 0, 3), empty_history(), start_state(c), 0, r1, Some(item1));
    let s4 = run4.last();
    let history1 = empty_history().push(r1);
    let st1 = fold_commit(c, actor_a(), start_state(c), 0, r1);

    // The clock steps back to 2. The commit time stays 4: it never goes back.
    let r2 = client_commit(2, ClientMove::Plain(1), 1, None, 4, 3, Cause::Nothing);
    let item2 = Item::Answer(Answer::Receipt { key: 2, fingerprint: Fingerprint { mv: ClientMove::Plain(1), who: 1 }, position: 1 });
    let sent2 = Sent { from: actor_a(), after: 2, item: item2 };
    let run5 = commit_step(c, run4, s4, actor_a(), Input::Request { key: 2, mv: ClientMove::Plain(1), who: 1 }, moment(2, 0, 3), history1, st1, 1, r2, Some(item2));
    let s5 = run5.last();
    let history2 = history1.push(r2);
    let st2 = fold_commit(c, actor_a(), st1, 1, r2);
    assert(history2[1].at == 4);

    // Only the first commit is durable, so only its receipt can leave.
    let run6 = durable_step(c, run5, s5, actor_a(), 1);
    let s6 = run6.last();
    assert(current(s6, actor_a()).waiting.contains(sent2) && !(sent2.after <= current(s6, actor_a()).durable));
    let run7 = release_step(c, run6, s6, actor_a(), sent1);
    let s7 = run7.last();

    // A takeover keeps what is durable. The unanswered commit is lost, and its receipt never leaves.
    assert(history2.take(1) =~= history1);
    let run8 = take_over_step(c, run7, s7, actor_a(), 1, 1, history1);
    let s8 = run8.last();
    assert(s8.actors[actor_a()].work[0].waiting.contains(sent2));
    assert forall|x: State| !#[trigger] release(c, s8, x, actor_a(), 0, sent2) by {}
    assert(!justified(c, actor_a(), history_of(s8, actor_a()), sent2.item)); // it would not be true of the new history

    // The replaced holder goes on writing, on its own work. Nothing of it is visible.
    let r3 = client_commit(3, ClientMove::Plain(2), 1, None, 4, 3, Cause::Nothing);
    let item3 = Item::Answer(Answer::Receipt { key: 3, fingerprint: Fingerprint { mv: ClientMove::Plain(2), who: 1 }, position: 2 });
    let sent3 = Sent { from: actor_a(), after: 3, item: item3 };
    let run9 = replaced_step(c, run8, s8, actor_a(), 0, Input::Request { key: 3, mv: ClientMove::Plain(2), who: 1 }, moment(3, 0, 3), history2, st2, 2, r3, Some(item3));
    let s9 = run9.last();
    assert(history_of(s9, actor_a()) == history_of(s8, actor_a()));
    let run10 = tick_step(c, run9, s9);
    let s10 = run10.last();

    // The client's retry commits again, at the same position of the new history.
    let r4 = client_commit(2, ClientMove::Plain(1), 1, None, 4, 4, Cause::Nothing);
    let item4 = Item::Answer(Answer::Receipt { key: 2, fingerprint: Fingerprint { mv: ClientMove::Plain(1), who: 1 }, position: 1 });
    let sent4 = Sent { from: actor_a(), after: 2, item: item4 };
    let run11 = commit_step(c, run10, s10, actor_a(), Input::Request { key: 2, mv: ClientMove::Plain(1), who: 1 }, moment(4, 0, 4), history1, st1, 1, r4, Some(item4));
    let s11 = run11.last();
    let history3 = history1.push(r4);
    let st3 = fold_commit(c, actor_a(), st1, 1, r4);

    // A repeat of the first key gets its first receipt. The same key with another move is a conflict. Move 99 is refused.
    let item5 = Item::Answer(Answer::Receipt { key: 1, fingerprint: Fingerprint { mv: ClientMove::Arm { due: 5, target: 1 }, who: 1 }, position: 0 });
    let sent5 = Sent { from: actor_a(), after: 2, item: item5 };
    let run12 = reply_step(c, run11, s11, actor_a(), Input::Request { key: 1, mv: ClientMove::Arm { due: 5, target: 1 }, who: 1 }, moment(4, 0, 4), history3, st3, 2, Some(item5));
    let s12 = run12.last();
    let run13 = durable_step(c, run12, s12, actor_a(), 2);
    let s13 = run13.last();
    let run14 = release_step(c, run13, s13, actor_a(), sent5);
    let s14 = run14.last();
    let item6 = Item::Answer(Answer::Different { key: 1, fingerprint: Fingerprint { mv: ClientMove::Plain(1), who: 1 }, position: 0 });
    let sent6 = Sent { from: actor_a(), after: 2, item: item6 };
    let run15 = reply_step(c, run14, s14, actor_a(), Input::Request { key: 1, mv: ClientMove::Plain(1), who: 1 }, moment(4, 0, 4), history3, st3, 2, Some(item6));
    let s15 = run15.last();
    let run16 = release_step(c, run15, s15, actor_a(), sent6);
    let s16 = run16.last();
    let item7 = Item::Answer(Answer::Refused { key: 4, fingerprint: Fingerprint { mv: ClientMove::Plain(99), who: 1 }, time: 4, control_position: 0 });
    let sent7 = Sent { from: actor_a(), after: 2, item: item7 };
    let run17 = reply_step(c, run16, s16, actor_a(), Input::Request { key: 4, mv: ClientMove::Plain(99), who: 1 }, moment(4, 0, 4), history3, st3, 2, Some(item7));
    let s17 = run17.last();
    let run18 = release_step(c, run17, s17, actor_a(), sent7);
    let s18 = run18.last();

    // A delivery before the due time does nothing.
    let run19 = refused_step(c, run18, s18, actor_a(), Input::DueTimer { timer: WorkId { actor: actor_a(), position: 0 } }, moment(4, 0, 4), history3, st3, 2);
    let s19 = run19.last();
    let run20 = tick_step(c, run19, s19);
    let s20 = run20.last();

    // At the due time the timer fires. A repeated delivery does nothing: a fire applies once.
    let r5 = kernel_commit(Op::Fire { timer: WorkId { actor: actor_a(), position: 0 }, outcome: FireOutcome::Applied }, 5, 5, Cause::Nothing);
    let run21 = commit_step(c, run20, s20, actor_a(), Input::DueTimer { timer: WorkId { actor: actor_a(), position: 0 } }, moment(5, 0, 5), history3, st3, 2, r5, None);
    let s21 = run21.last();
    let history4 = history3.push(r5);
    let st4 = fold_commit(c, actor_a(), st3, 2, r5);
    let run22 = refused_step(c, run21, s21, actor_a(), Input::DueTimer { timer: WorkId { actor: actor_a(), position: 0 } }, moment(5, 0, 5), history4, st4, 3);
    let s22 = run22.last();

    // A give-up is recorded, and consumes the timer.
    let r6 = client_commit(5, ClientMove::Arm { due: 100, target: 1 }, 1, None, 5, 5, Cause::Nothing);
    let item8 = Item::Answer(Answer::Receipt { key: 5, fingerprint: Fingerprint { mv: ClientMove::Arm { due: 100, target: 1 }, who: 1 }, position: 3 });
    let sent8 = Sent { from: actor_a(), after: 4, item: item8 };
    let run23 = commit_step(c, run22, s22, actor_a(), Input::Request { key: 5, mv: ClientMove::Arm { due: 100, target: 1 }, who: 1 }, moment(5, 0, 5), history4, st4, 3, r6, Some(item8));
    let s23 = run23.last();
    let history5 = history4.push(r6);
    let st5 = fold_commit(c, actor_a(), st4, 3, r6);
    let r7 = kernel_commit(Op::Fire { timer: WorkId { actor: actor_a(), position: 3 }, outcome: FireOutcome::GaveUp }, 5, 5, Cause::Nothing);
    let run24 = commit_step(c, run23, s23, actor_a(), Input::TimerGaveUp { timer: WorkId { actor: actor_a(), position: 3 } }, moment(5, 0, 5), history5, st5, 4, r7, None);
    let s24 = run24.last();
    let history6 = history5.push(r7);
    let st6 = fold_commit(c, actor_a(), st5, 4, r7);
    let run25 = refused_step(c, run24, s24, actor_a(), Input::DueTimer { timer: WorkId { actor: actor_a(), position: 3 } }, moment(5, 0, 5), history6, st6, 5);
    let s25 = run25.last();

    // A cancelled timer does not fire.
    let r8 = client_commit(6, ClientMove::Arm { due: 100, target: 1 }, 1, None, 5, 5, Cause::Nothing);
    let item9 = Item::Answer(Answer::Receipt { key: 6, fingerprint: Fingerprint { mv: ClientMove::Arm { due: 100, target: 1 }, who: 1 }, position: 5 });
    let sent9 = Sent { from: actor_a(), after: 6, item: item9 };
    let run26 = commit_step(c, run25, s25, actor_a(), Input::Request { key: 6, mv: ClientMove::Arm { due: 100, target: 1 }, who: 1 }, moment(5, 0, 5), history6, st6, 5, r8, Some(item9));
    let s26 = run26.last();
    let history7 = history6.push(r8);
    let st7 = fold_commit(c, actor_a(), st6, 5, r8);
    let r9 = client_commit(7, ClientMove::Cancel { timer: WorkId { actor: actor_a(), position: 5 } }, 1, None, 5, 5, Cause::Nothing);
    let item10 = Item::Answer(Answer::Receipt { key: 7, fingerprint: Fingerprint { mv: ClientMove::Cancel { timer: WorkId { actor: actor_a(), position: 5 } }, who: 1 }, position: 6 });
    let sent10 = Sent { from: actor_a(), after: 7, item: item10 };
    let run27 = commit_step(c, run26, s26, actor_a(), Input::Request { key: 7, mv: ClientMove::Cancel { timer: WorkId { actor: actor_a(), position: 5 } }, who: 1 }, moment(5, 0, 5), history7, st7, 6, r9, Some(item10));
    let s27 = run27.last();
    let history8 = history7.push(r9);
    let st8 = fold_commit(c, actor_a(), st7, 6, r9);
    let run28 = refused_step(c, run27, s27, actor_a(), Input::DueTimer { timer: WorkId { actor: actor_a(), position: 5 } }, moment(5, 0, 5), history8, st8, 7);
    let s28 = run28.last();

    // A fire the app's rule refuses still commits, and consumes the timer.
    let r10 = client_commit(8, ClientMove::Arm { due: 5, target: 99 }, 1, None, 5, 5, Cause::Nothing);
    let item11 = Item::Answer(Answer::Receipt { key: 8, fingerprint: Fingerprint { mv: ClientMove::Arm { due: 5, target: 99 }, who: 1 }, position: 7 });
    let sent11 = Sent { from: actor_a(), after: 8, item: item11 };
    let run29 = commit_step(c, run28, s28, actor_a(), Input::Request { key: 8, mv: ClientMove::Arm { due: 5, target: 99 }, who: 1 }, moment(5, 0, 5), history8, st8, 7, r10, Some(item11));
    let s29 = run29.last();
    let history9 = history8.push(r10);
    let st9 = fold_commit(c, actor_a(), st8, 7, r10);
    let r11 = kernel_commit(Op::Fire { timer: WorkId { actor: actor_a(), position: 7 }, outcome: FireOutcome::Refused }, 5, 5, Cause::Nothing);
    let run30 = commit_step(c, run29, s29, actor_a(), Input::DueTimer { timer: WorkId { actor: actor_a(), position: 7 } }, moment(5, 0, 5), history9, st9, 8, r11, None);
    let s30 = run30.last();
    let history10 = history9.push(r11);
    let st10 = fold_commit(c, actor_a(), st9, 8, r11);
    let run31 = tick_step(c, run30, s30);
    let s31 = run31.last();
    let run32 = tick_step(c, run31, s31);
    let s32 = run32.last();
    let run33 = tick_step(c, run32, s32);
    let s33 = run33.last();
    let run34 = tick_step(c, run33, s33);
    let s34 = run34.last();
    let run35 = tick_step(c, run34, s34);
    let s35 = run35.last();

    // Past its window, a key commits again. The stored times are the window apart.
    let r12 = client_commit(2, ClientMove::Plain(1), 1, None, 10, 10, Cause::Nothing);
    let item12 = Item::Answer(Answer::Receipt { key: 2, fingerprint: Fingerprint { mv: ClientMove::Plain(1), who: 1 }, position: 9 });
    let sent12 = Sent { from: actor_a(), after: 10, item: item12 };
    let run36 = commit_step(c, run35, s35, actor_a(), Input::Request { key: 2, mv: ClientMove::Plain(1), who: 1 }, moment(10, 0, 10), history10, st10, 9, r12, Some(item12));
    let s36 = run36.last();
    let history11 = history10.push(r12);
    let st11 = fold_commit(c, actor_a(), st10, 9, r12);
    assert(history11[1].key == history11[9].key && history11[9].at >= history11[1].at + 6);
    lemma_at_all_properties(c, run36, s36);
}

/// Messages between two actors: a decision once, its true outcome, redelivery, and the bound.
pub proof fn run_messages() {
    let c = wc();
    lemma_start();
    lemma_empty_history(c, actor_a());
    lemma_empty_history(c, actor_b());
    let s0 = start();
    let run0 = seq![s0];
    assert(run0.last() == s0);

    // Two messages to one receiver.
    let r1 = client_commit(1, ClientMove::Send { to: actor_b(), body: MessageBody::AppMove(1), rejection_path: false }, 1, None, 0, 0, Cause::Nothing);
    let item1 = Item::Answer(Answer::Receipt { key: 1, fingerprint: Fingerprint { mv: ClientMove::Send { to: actor_b(), body: MessageBody::AppMove(1), rejection_path: false }, who: 1 }, position: 0 });
    let sent1 = Sent { from: actor_a(), after: 1, item: item1 };
    let run1 = commit_step(c, run0, s0, actor_a(), Input::Request { key: 1, mv: ClientMove::Send { to: actor_b(), body: MessageBody::AppMove(1), rejection_path: false }, who: 1 }, moment(0, 0, 0), empty_history(), start_state(c), 0, r1, Some(item1));
    let s1 = run1.last();
    let history1 = empty_history().push(r1);
    let st1 = fold_commit(c, actor_a(), start_state(c), 0, r1);
    let r2 = client_commit(2, ClientMove::Send { to: actor_b(), body: MessageBody::AppMove(99), rejection_path: true }, 1, None, 0, 0, Cause::Nothing);
    let item2 = Item::Answer(Answer::Receipt { key: 2, fingerprint: Fingerprint { mv: ClientMove::Send { to: actor_b(), body: MessageBody::AppMove(99), rejection_path: true }, who: 1 }, position: 1 });
    let sent2 = Sent { from: actor_a(), after: 2, item: item2 };
    let run2 = commit_step(c, run1, s1, actor_a(), Input::Request { key: 2, mv: ClientMove::Send { to: actor_b(), body: MessageBody::AppMove(99), rejection_path: true }, who: 1 }, moment(0, 0, 0), history1, st1, 1, r2, Some(item2));
    let s2 = run2.last();
    let history2 = history1.push(r2);
    let st2 = fold_commit(c, actor_a(), st1, 1, r2);
    let run3 = durable_step(c, run2, s2, actor_a(), 2);
    let s3 = run3.last();
    let item3 = Item::Message(Message { id: WorkId { actor: actor_a(), position: 0 }, to: actor_b(), body: MessageBody::AppMove(1), rejection_path: false, control_position: 0, at: 0 });
    let sent3 = Sent { from: actor_a(), after: 2, item: item3 };
    let run4 = reply_step(c, run3, s3, actor_a(), Input::Deliver { id: WorkId { actor: actor_a(), position: 0 } }, moment(0, 0, 0), history2, st2, 2, Some(item3));
    let s4 = run4.last();
    let run5 = release_step(c, run4, s4, actor_a(), sent3);
    let s5 = run5.last();

    // The receiver applies it once. A second copy gets the same answer, read from the index, with no commit.
    let r3 = kernel_commit(Op::Apply(Message { id: WorkId { actor: actor_a(), position: 0 }, to: actor_b(), body: MessageBody::AppMove(1), rejection_path: false, control_position: 0, at: 0 }), 0, 0, Cause::Wire(sent3));
    let item4 = Item::Reply { message: Message { id: WorkId { actor: actor_a(), position: 0 }, to: actor_b(), body: MessageBody::AppMove(1), rejection_path: false, control_position: 0, at: 0 }, applied: true, position: 0 };
    let sent4 = Sent { from: actor_b(), after: 1, item: item4 };
    let run6 = commit_step(c, run5, s5, actor_b(), Input::Arrived(sent3), moment(0, 0, 0), empty_history(), start_state(c), 0, r3, Some(item4));
    let s6 = run6.last();
    let history3 = empty_history().push(r3);
    let st3 = fold_commit(c, actor_b(), start_state(c), 0, r3);
    let run7 = durable_step(c, run6, s6, actor_b(), 1);
    let s7 = run7.last();
    let run8 = release_step(c, run7, s7, actor_b(), sent4);
    let s8 = run8.last();
    let item5 = Item::Reply { message: Message { id: WorkId { actor: actor_a(), position: 0 }, to: actor_b(), body: MessageBody::AppMove(1), rejection_path: false, control_position: 0, at: 0 }, applied: true, position: 0 };
    let sent5 = Sent { from: actor_b(), after: 1, item: item5 };
    let run9 = reply_step(c, run8, s8, actor_b(), Input::Arrived(sent3), moment(0, 0, 0), history3, st3, 1, Some(item5));
    let s9 = run9.last();
    let run10 = release_step(c, run9, s9, actor_b(), sent5);
    let s10 = run10.last();
    assert(history_of(s10, actor_b()).len() == 1);

    // The sender journals the outcome once. A second reply does nothing.
    let r4 = kernel_commit(Op::Outcome { message: Message { id: WorkId { actor: actor_a(), position: 0 }, to: actor_b(), body: MessageBody::AppMove(1), rejection_path: false, control_position: 0, at: 0 }, result: MessageResult::Applied }, 0, 0, Cause::Wire(sent4));
    let run11 = commit_step(c, run10, s10, actor_a(), Input::Arrived(sent4), moment(0, 0, 0), history2, st2, 2, r4, None);
    let s11 = run11.last();
    let history4 = history2.push(r4);
    let st4 = fold_commit(c, actor_a(), st2, 2, r4);
    let run12 = refused_step(c, run11, s11, actor_a(), Input::Arrived(sent4), moment(0, 0, 0), history4, st4, 3);
    let s12 = run12.last();

    // The second message goes out now. The receiver's rule refuses it, and the refusal commits too.
    let run13 = durable_step(c, run12, s12, actor_a(), 3);
    let s13 = run13.last();
    let item6 = Item::Message(Message { id: WorkId { actor: actor_a(), position: 1 }, to: actor_b(), body: MessageBody::AppMove(99), rejection_path: true, control_position: 0, at: 0 });
    let sent6 = Sent { from: actor_a(), after: 3, item: item6 };
    let run14 = reply_step(c, run13, s13, actor_a(), Input::Deliver { id: WorkId { actor: actor_a(), position: 1 } }, moment(0, 0, 0), history4, st4, 3, Some(item6));
    let s14 = run14.last();
    let run15 = release_step(c, run14, s14, actor_a(), sent6);
    let s15 = run15.last();
    let r5 = kernel_commit(Op::Reject(Message { id: WorkId { actor: actor_a(), position: 1 }, to: actor_b(), body: MessageBody::AppMove(99), rejection_path: true, control_position: 0, at: 0 }), 0, 0, Cause::Wire(sent6));
    let item7 = Item::Reply { message: Message { id: WorkId { actor: actor_a(), position: 1 }, to: actor_b(), body: MessageBody::AppMove(99), rejection_path: true, control_position: 0, at: 0 }, applied: false, position: 1 };
    let sent7 = Sent { from: actor_b(), after: 2, item: item7 };
    let run16 = commit_step(c, run15, s15, actor_b(), Input::Arrived(sent6), moment(0, 0, 0), history3, st3, 1, r5, Some(item7));
    let s16 = run16.last();
    let history5 = history3.push(r5);
    let st5 = fold_commit(c, actor_b(), st3, 1, r5);
    let run17 = durable_step(c, run16, s16, actor_b(), 2);
    let s17 = run17.last();
    let run18 = release_step(c, run17, s17, actor_b(), sent7);
    let s18 = run18.last();
    let r6 = kernel_commit(Op::Outcome { message: Message { id: WorkId { actor: actor_a(), position: 1 }, to: actor_b(), body: MessageBody::AppMove(99), rejection_path: true, control_position: 0, at: 0 }, result: MessageResult::Refused }, 0, 0, Cause::Wire(sent7));
    let run19 = commit_step(c, run18, s18, actor_a(), Input::Arrived(sent7), moment(0, 0, 0), history4, st4, 3, r6, None);
    let s19 = run19.last();
    let history6 = history4.push(r6);
    let st6 = fold_commit(c, actor_a(), st4, 3, r6);

    // A message can set a timer at its receiver.
    let r7 = client_commit(3, ClientMove::Send { to: actor_b(), body: MessageBody::Arm { due: 0, target: 1 }, rejection_path: false }, 1, None, 0, 0, Cause::Nothing);
    let item8 = Item::Answer(Answer::Receipt { key: 3, fingerprint: Fingerprint { mv: ClientMove::Send { to: actor_b(), body: MessageBody::Arm { due: 0, target: 1 }, rejection_path: false }, who: 1 }, position: 4 });
    let sent8 = Sent { from: actor_a(), after: 5, item: item8 };
    let run20 = commit_step(c, run19, s19, actor_a(), Input::Request { key: 3, mv: ClientMove::Send { to: actor_b(), body: MessageBody::Arm { due: 0, target: 1 }, rejection_path: false }, who: 1 }, moment(0, 0, 0), history6, st6, 4, r7, Some(item8));
    let s20 = run20.last();
    let history7 = history6.push(r7);
    let st7 = fold_commit(c, actor_a(), st6, 4, r7);
    let run21 = durable_step(c, run20, s20, actor_a(), 5);
    let s21 = run21.last();
    let item9 = Item::Message(Message { id: WorkId { actor: actor_a(), position: 4 }, to: actor_b(), body: MessageBody::Arm { due: 0, target: 1 }, rejection_path: false, control_position: 0, at: 0 });
    let sent9 = Sent { from: actor_a(), after: 5, item: item9 };
    let run22 = reply_step(c, run21, s21, actor_a(), Input::Deliver { id: WorkId { actor: actor_a(), position: 4 } }, moment(0, 0, 0), history7, st7, 5, Some(item9));
    let s22 = run22.last();
    let run23 = release_step(c, run22, s22, actor_a(), sent9);
    let s23 = run23.last();
    let r8 = kernel_commit(Op::Apply(Message { id: WorkId { actor: actor_a(), position: 4 }, to: actor_b(), body: MessageBody::Arm { due: 0, target: 1 }, rejection_path: false, control_position: 0, at: 0 }), 0, 0, Cause::Wire(sent9));
    let item10 = Item::Reply { message: Message { id: WorkId { actor: actor_a(), position: 4 }, to: actor_b(), body: MessageBody::Arm { due: 0, target: 1 }, rejection_path: false, control_position: 0, at: 0 }, applied: true, position: 2 };
    let sent10 = Sent { from: actor_b(), after: 3, item: item10 };
    let run24 = commit_step(c, run23, s23, actor_b(), Input::Arrived(sent9), moment(0, 0, 0), history5, st5, 2, r8, Some(item10));
    let s24 = run24.last();
    let history8 = history5.push(r8);
    let st8 = fold_commit(c, actor_b(), st5, 2, r8);
    let run25 = durable_step(c, run24, s24, actor_b(), 3);
    let s25 = run25.last();
    let run26 = release_step(c, run25, s25, actor_b(), sent10);
    let s26 = run26.last();
    let r9 = kernel_commit(Op::Outcome { message: Message { id: WorkId { actor: actor_a(), position: 4 }, to: actor_b(), body: MessageBody::Arm { due: 0, target: 1 }, rejection_path: false, control_position: 0, at: 0 }, result: MessageResult::Applied }, 0, 0, Cause::Wire(sent10));
    let run27 = commit_step(c, run26, s26, actor_a(), Input::Arrived(sent10), moment(0, 0, 0), history7, st7, 5, r9, None);
    let s27 = run27.last();
    let history9 = history7.push(r9);
    let st9 = fold_commit(c, actor_a(), st7, 5, r9);
    let r10 = kernel_commit(Op::Fire { timer: WorkId { actor: actor_b(), position: 2 }, outcome: FireOutcome::Applied }, 0, 0, Cause::Nothing);
    let run28 = commit_step(c, run27, s27, actor_b(), Input::DueTimer { timer: WorkId { actor: actor_b(), position: 2 } }, moment(0, 0, 0), history8, st8, 3, r10, None);
    let s28 = run28.last();
    let history10 = history8.push(r10);
    let st10 = fold_commit(c, actor_b(), st8, 3, r10);

    // A copy past the bound is dropped, and only after the bound and twice the skew does the sender journal unknown.
    let r11 = client_commit(4, ClientMove::Send { to: actor_b(), body: MessageBody::AppMove(2), rejection_path: false }, 1, None, 0, 0, Cause::Nothing);
    let item11 = Item::Answer(Answer::Receipt { key: 4, fingerprint: Fingerprint { mv: ClientMove::Send { to: actor_b(), body: MessageBody::AppMove(2), rejection_path: false }, who: 1 }, position: 6 });
    let sent11 = Sent { from: actor_a(), after: 7, item: item11 };
    let run29 = commit_step(c, run28, s28, actor_a(), Input::Request { key: 4, mv: ClientMove::Send { to: actor_b(), body: MessageBody::AppMove(2), rejection_path: false }, who: 1 }, moment(0, 0, 0), history9, st9, 6, r11, Some(item11));
    let s29 = run29.last();
    let history11 = history9.push(r11);
    let st11 = fold_commit(c, actor_a(), st9, 6, r11);
    let run30 = durable_step(c, run29, s29, actor_a(), 7);
    let s30 = run30.last();
    let item12 = Item::Message(Message { id: WorkId { actor: actor_a(), position: 6 }, to: actor_b(), body: MessageBody::AppMove(2), rejection_path: false, control_position: 0, at: 0 });
    let sent12 = Sent { from: actor_a(), after: 7, item: item12 };
    let run31 = reply_step(c, run30, s30, actor_a(), Input::Deliver { id: WorkId { actor: actor_a(), position: 6 } }, moment(0, 0, 0), history11, st11, 7, Some(item12));
    let s31 = run31.last();
    let run32 = release_step(c, run31, s31, actor_a(), sent12);
    let s32 = run32.last();
    let run33 = tick_step(c, run32, s32);
    let s33 = run33.last();
    let run34 = tick_step(c, run33, s33);
    let s34 = run34.last();
    let run35 = tick_step(c, run34, s34);
    let s35 = run35.last();
    let run36 = refused_step(c, run35, s35, actor_b(), Input::Arrived(sent12), moment(3, 0, 3), history10, st10, 4);
    let s36 = run36.last();
    let run37 = refused_step(c, run36, s36, actor_a(), Input::EndUnknown { id: WorkId { actor: actor_a(), position: 6 } }, moment(3, 0, 3), history11, st11, 7);
    let s37 = run37.last();
    let run38 = tick_step(c, run37, s37);
    let s38 = run38.last();
    let run39 = tick_step(c, run38, s38);
    let s39 = run39.last();
    let r12 = kernel_commit(Op::Outcome { message: Message { id: WorkId { actor: actor_a(), position: 6 }, to: actor_b(), body: MessageBody::AppMove(2), rejection_path: false, control_position: 0, at: 0 }, result: MessageResult::Unknown }, 5, 5, Cause::Nothing);
    let run40 = commit_step(c, run39, s39, actor_a(), Input::EndUnknown { id: WorkId { actor: actor_a(), position: 6 } }, moment(5, 0, 5), history11, st11, 7, r12, None);
    let s40 = run40.last();
    let history12 = history11.push(r12);
    let st12 = fold_commit(c, actor_a(), st11, 7, r12);

    // A message to another tenant is refused.
    let item13 = Item::Answer(Answer::Refused { key: 5, fingerprint: Fingerprint { mv: ClientMove::Send { to: Scope { tenant: 2, app: 1, actor: 1 }, body: MessageBody::AppMove(1), rejection_path: false }, who: 1 }, time: 5, control_position: 0 });
    let sent13 = Sent { from: actor_a(), after: 8, item: item13 };
    let run41 = reply_step(c, run40, s40, actor_a(), Input::Request { key: 5, mv: ClientMove::Send { to: Scope { tenant: 2, app: 1, actor: 1 }, body: MessageBody::AppMove(1), rejection_path: false }, who: 1 }, moment(5, 0, 5), history12, st12, 8, Some(item13));
    let s41 = run41.last();
    lemma_at_all_properties(c, run41, s41);
}

/// Claims: the id names the slot and the attempt. A slot has one holder until its claim is released or given back.
pub proof fn run_claims() {
    let c = wc();
    lemma_start();
    lemma_empty_history(c, actor_a());
    lemma_empty_history(c, actor_b());
    lemma_empty_history(c, registry());
    lemma_empty_history(c, control());
    let s0 = start();
    let run0 = seq![s0];
    assert(run0.last() == s0);

    // Actor a asks for slot 7, is granted it, and commits the move carrying the claim.
    let r1 = kernel_commit(Op::Ask { claim: ClaimId { actor: actor_a(), key: 1, holder: registry(), slot: 7, attempt: 1 }, fingerprint: Fingerprint { mv: ClientMove::Take { holder: registry(), slot: 7, what: 1 }, who: 1 } }, 0, 0, Cause::Nothing);
    let item1 = Item::ClaimRequest(ClaimId { actor: actor_a(), key: 1, holder: registry(), slot: 7, attempt: 1 });
    let sent1 = Sent { from: actor_a(), after: 1, item: item1 };
    let run1 = commit_step(c, run0, s0, actor_a(), Input::Request { key: 1, mv: ClientMove::Take { holder: registry(), slot: 7, what: 1 }, who: 1 }, moment(0, 0, 0), empty_history(), start_state(c), 0, r1, Some(item1));
    let s1 = run1.last();
    let history1 = empty_history().push(r1);
    let st1 = fold_commit(c, actor_a(), start_state(c), 0, r1);
    let run2 = durable_step(c, run1, s1, actor_a(), 1);
    let s2 = run2.last();
    let run3 = release_step(c, run2, s2, actor_a(), sent1);
    let s3 = run3.last();
    let r2 = kernel_commit(Op::Claim { claim: ClaimId { actor: actor_a(), key: 1, holder: registry(), slot: 7, attempt: 1 } }, 0, 0, Cause::Wire(sent1));
    let item2 = Item::ClaimAnswer { claim: ClaimId { actor: actor_a(), key: 1, holder: registry(), slot: 7, attempt: 1 }, result: ClaimResult::Granted { position: 0 } };
    let sent2 = Sent { from: registry(), after: 1, item: item2 };
    let run4 = commit_step(c, run3, s3, registry(), Input::Arrived(sent1), moment(0, 0, 0), empty_history(), start_state(c), 0, r2, Some(item2));
    let s4 = run4.last();
    let history2 = empty_history().push(r2);
    let st2 = fold_commit(c, registry(), start_state(c), 0, r2);
    let run5 = durable_step(c, run4, s4, registry(), 1);
    let s5 = run5.last();
    let run6 = release_step(c, run5, s5, registry(), sent2);
    let s6 = run6.last();
    let r3 = client_commit(1, ClientMove::Take { holder: registry(), slot: 7, what: 1 }, 1, Some(ClaimId { actor: actor_a(), key: 1, holder: registry(), slot: 7, attempt: 1 }), 0, 0, Cause::Wire(sent2));
    let item3 = Item::Answer(Answer::Receipt { key: 1, fingerprint: Fingerprint { mv: ClientMove::Take { holder: registry(), slot: 7, what: 1 }, who: 1 }, position: 1 });
    let sent3 = Sent { from: actor_a(), after: 2, item: item3 };
    let run7 = commit_step(c, run6, s6, actor_a(), Input::Arrived(sent2), moment(0, 0, 0), history1, st1, 1, r3, Some(item3));
    let s7 = run7.last();
    let history3 = history1.push(r3);
    let st3 = fold_commit(c, actor_a(), st1, 1, r3);
    let run8 = durable_step(c, run7, s7, actor_a(), 2);
    let s8 = run8.last();
    let run9 = release_step(c, run8, s8, actor_a(), sent3);
    let s9 = run9.last();

    // Actor b asks for the same slot and is told it is taken. Its client gets a conflict, read from the answer to its own attempt.
    let r4 = kernel_commit(Op::Ask { claim: ClaimId { actor: actor_b(), key: 1, holder: registry(), slot: 7, attempt: 1 }, fingerprint: Fingerprint { mv: ClientMove::Take { holder: registry(), slot: 7, what: 2 }, who: 1 } }, 0, 0, Cause::Nothing);
    let item4 = Item::ClaimRequest(ClaimId { actor: actor_b(), key: 1, holder: registry(), slot: 7, attempt: 1 });
    let sent4 = Sent { from: actor_b(), after: 1, item: item4 };
    let run10 = commit_step(c, run9, s9, actor_b(), Input::Request { key: 1, mv: ClientMove::Take { holder: registry(), slot: 7, what: 2 }, who: 1 }, moment(0, 0, 0), empty_history(), start_state(c), 0, r4, Some(item4));
    let s10 = run10.last();
    let history4 = empty_history().push(r4);
    let st4 = fold_commit(c, actor_b(), start_state(c), 0, r4);
    let run11 = durable_step(c, run10, s10, actor_b(), 1);
    let s11 = run11.last();
    let run12 = release_step(c, run11, s11, actor_b(), sent4);
    let s12 = run12.last();
    let item5 = Item::ClaimAnswer { claim: ClaimId { actor: actor_b(), key: 1, holder: registry(), slot: 7, attempt: 1 }, result: ClaimResult::Taken { other: actor_a() } };
    let sent5 = Sent { from: registry(), after: 1, item: item5 };
    let run13 = reply_step(c, run12, s12, registry(), Input::Arrived(sent4), moment(0, 0, 0), history2, st2, 1, Some(item5));
    let s13 = run13.last();
    let run14 = release_step(c, run13, s13, registry(), sent5);
    let s14 = run14.last();
    let item6 = Item::Answer(Answer::HeldBy { claim: ClaimId { actor: actor_b(), key: 1, holder: registry(), slot: 7, attempt: 1 }, fingerprint: Fingerprint { mv: ClientMove::Take { holder: registry(), slot: 7, what: 2 }, who: 1 }, other: actor_a(), time: 0, taken_from: registry(), taken_after: 1 });
    let sent6 = Sent { from: actor_b(), after: 1, item: item6 };
    let run15 = reply_step(c, run14, s14, actor_b(), Input::Arrived(sent5), moment(0, 0, 0), history4, st4, 1, Some(item6));
    let s15 = run15.last();
    let run16 = release_step(c, run15, s15, actor_b(), sent6);
    let s16 = run16.last();

    // The holder asks; the record carries the claim, so it is bound.
    let item7 = Item::Check(ClaimId { actor: actor_a(), key: 1, holder: registry(), slot: 7, attempt: 1 });
    let sent7 = Sent { from: registry(), after: 1, item: item7 };
    let run17 = reply_step(c, run16, s16, registry(), Input::AskCheck { slot: 7 }, moment(0, 0, 0), history2, st2, 1, Some(item7));
    let s17 = run17.last();
    let run18 = release_step(c, run17, s17, registry(), sent7);
    let s18 = run18.last();
    let item8 = Item::CheckAnswer { claim: ClaimId { actor: actor_a(), key: 1, holder: registry(), slot: 7, attempt: 1 }, bound: true };
    let sent8 = Sent { from: actor_a(), after: 2, item: item8 };
    let run19 = reply_step(c, run18, s18, actor_a(), Input::Arrived(sent7), moment(0, 0, 0), history3, st3, 2, Some(item8));
    let s19 = run19.last();
    let run20 = release_step(c, run19, s19, actor_a(), sent8);
    let s20 = run20.last();
    let r5 = kernel_commit(Op::Bind { claim: ClaimId { actor: actor_a(), key: 1, holder: registry(), slot: 7, attempt: 1 } }, 0, 0, Cause::Wire(sent8));
    let run21 = commit_step(c, run20, s20, registry(), Input::Arrived(sent8), moment(0, 0, 0), history2, st2, 1, r5, None);
    let s21 = run21.last();
    let history5 = history2.push(r5);
    let st5 = fold_commit(c, registry(), st2, 1, r5);

    // A second claim by the actor that holds the slot's binding is told so.
    let r6 = kernel_commit(Op::Ask { claim: ClaimId { actor: actor_a(), key: 5, holder: registry(), slot: 7, attempt: 2 }, fingerprint: Fingerprint { mv: ClientMove::Take { holder: registry(), slot: 7, what: 3 }, who: 1 } }, 0, 0, Cause::Nothing);
    let item9 = Item::ClaimRequest(ClaimId { actor: actor_a(), key: 5, holder: registry(), slot: 7, attempt: 2 });
    let sent9 = Sent { from: actor_a(), after: 3, item: item9 };
    let run22 = commit_step(c, run21, s21, actor_a(), Input::Request { key: 5, mv: ClientMove::Take { holder: registry(), slot: 7, what: 3 }, who: 1 }, moment(0, 0, 0), history3, st3, 2, r6, Some(item9));
    let s22 = run22.last();
    let history6 = history3.push(r6);
    let st6 = fold_commit(c, actor_a(), st3, 2, r6);
    let run23 = durable_step(c, run22, s22, actor_a(), 3);
    let s23 = run23.last();
    let run24 = release_step(c, run23, s23, actor_a(), sent9);
    let s24 = run24.last();
    let run25 = durable_step(c, run24, s24, registry(), 2);
    let s25 = run25.last();
    let item10 = Item::ClaimAnswer { claim: ClaimId { actor: actor_a(), key: 5, holder: registry(), slot: 7, attempt: 2 }, result: ClaimResult::Taken { other: actor_a() } };
    let sent10 = Sent { from: registry(), after: 2, item: item10 };
    let run26 = reply_step(c, run25, s25, registry(), Input::Arrived(sent9), moment(0, 0, 0), history5, st5, 2, Some(item10));
    let s26 = run26.last();
    let run27 = release_step(c, run26, s26, registry(), sent10);
    let s27 = run27.last();

    // The record closes: its GiveUp gives the value back by message.
    let r7 = client_commit(2, ClientMove::GiveUp { claim: ClaimId { actor: actor_a(), key: 1, holder: registry(), slot: 7, attempt: 1 }, what: 0 }, 1, None, 0, 0, Cause::Nothing);
    let item11 = Item::Answer(Answer::Receipt { key: 2, fingerprint: Fingerprint { mv: ClientMove::GiveUp { claim: ClaimId { actor: actor_a(), key: 1, holder: registry(), slot: 7, attempt: 1 }, what: 0 }, who: 1 }, position: 3 });
    let sent11 = Sent { from: actor_a(), after: 4, item: item11 };
    let run28 = commit_step(c, run27, s27, actor_a(), Input::Request { key: 2, mv: ClientMove::GiveUp { claim: ClaimId { actor: actor_a(), key: 1, holder: registry(), slot: 7, attempt: 1 }, what: 0 }, who: 1 }, moment(0, 0, 0), history6, st6, 3, r7, Some(item11));
    let s28 = run28.last();
    let history7 = history6.push(r7);
    let st7 = fold_commit(c, actor_a(), st6, 3, r7);
    let run29 = durable_step(c, run28, s28, actor_a(), 4);
    let s29 = run29.last();
    let item12 = Item::Message(Message { id: WorkId { actor: actor_a(), position: 3 }, to: registry(), body: MessageBody::GiveUp { claim: ClaimId { actor: actor_a(), key: 1, holder: registry(), slot: 7, attempt: 1 } }, rejection_path: false, control_position: 0, at: 0 });
    let sent12 = Sent { from: actor_a(), after: 4, item: item12 };
    let run30 = reply_step(c, run29, s29, actor_a(), Input::Deliver { id: WorkId { actor: actor_a(), position: 3 } }, moment(0, 0, 0), history7, st7, 4, Some(item12));
    let s30 = run30.last();
    let run31 = release_step(c, run30, s30, actor_a(), sent12);
    let s31 = run31.last();
    let r8 = kernel_commit(Op::Apply(Message { id: WorkId { actor: actor_a(), position: 3 }, to: registry(), body: MessageBody::GiveUp { claim: ClaimId { actor: actor_a(), key: 1, holder: registry(), slot: 7, attempt: 1 } }, rejection_path: false, control_position: 0, at: 0 }), 0, 0, Cause::Wire(sent12));
    let item13 = Item::Reply { message: Message { id: WorkId { actor: actor_a(), position: 3 }, to: registry(), body: MessageBody::GiveUp { claim: ClaimId { actor: actor_a(), key: 1, holder: registry(), slot: 7, attempt: 1 } }, rejection_path: false, control_position: 0, at: 0 }, applied: true, position: 2 };
    let sent13 = Sent { from: registry(), after: 3, item: item13 };
    let run32 = commit_step(c, run31, s31, registry(), Input::Arrived(sent12), moment(0, 0, 0), history5, st5, 2, r8, Some(item13));
    let s32 = run32.last();
    let history8 = history5.push(r8);
    let st8 = fold_commit(c, registry(), st5, 2, r8);
    let run33 = durable_step(c, run32, s32, registry(), 3);
    let s33 = run33.last();
    let run34 = release_step(c, run33, s33, registry(), sent13);
    let s34 = run34.last();
    let r9 = kernel_commit(Op::Outcome { message: Message { id: WorkId { actor: actor_a(), position: 3 }, to: registry(), body: MessageBody::GiveUp { claim: ClaimId { actor: actor_a(), key: 1, holder: registry(), slot: 7, attempt: 1 } }, rejection_path: false, control_position: 0, at: 0 }, result: MessageResult::Applied }, 0, 0, Cause::Wire(sent13));
    let run35 = commit_step(c, run34, s34, actor_a(), Input::Arrived(sent13), moment(0, 0, 0), history7, st7, 4, r9, None);
    let s35 = run35.last();
    let history9 = history7.push(r9);
    let st9 = fold_commit(c, actor_a(), st7, 4, r9);

    // Actor b tries again: a new attempt, a new claim id. It is granted, but abandoned first, and then released.
    let r10 = kernel_commit(Op::Ask { claim: ClaimId { actor: actor_b(), key: 1, holder: registry(), slot: 7, attempt: 2 }, fingerprint: Fingerprint { mv: ClientMove::Take { holder: registry(), slot: 7, what: 2 }, who: 1 } }, 0, 0, Cause::Nothing);
    let item14 = Item::ClaimRequest(ClaimId { actor: actor_b(), key: 1, holder: registry(), slot: 7, attempt: 2 });
    let sent14 = Sent { from: actor_b(), after: 2, item: item14 };
    let run36 = commit_step(c, run35, s35, actor_b(), Input::Request { key: 1, mv: ClientMove::Take { holder: registry(), slot: 7, what: 2 }, who: 1 }, moment(0, 0, 0), history4, st4, 1, r10, Some(item14));
    let s36 = run36.last();
    let history10 = history4.push(r10);
    let st10 = fold_commit(c, actor_b(), st4, 1, r10);
    let run37 = durable_step(c, run36, s36, actor_b(), 2);
    let s37 = run37.last();
    let run38 = release_step(c, run37, s37, actor_b(), sent14);
    let s38 = run38.last();
    let r11 = kernel_commit(Op::Claim { claim: ClaimId { actor: actor_b(), key: 1, holder: registry(), slot: 7, attempt: 2 } }, 0, 0, Cause::Wire(sent14));
    let item15 = Item::ClaimAnswer { claim: ClaimId { actor: actor_b(), key: 1, holder: registry(), slot: 7, attempt: 2 }, result: ClaimResult::Granted { position: 3 } };
    let sent15 = Sent { from: registry(), after: 4, item: item15 };
    let run39 = commit_step(c, run38, s38, registry(), Input::Arrived(sent14), moment(0, 0, 0), history8, st8, 3, r11, Some(item15));
    let s39 = run39.last();
    let history11 = history8.push(r11);
    let st11 = fold_commit(c, registry(), st8, 3, r11);
    let run40 = durable_step(c, run39, s39, registry(), 4);
    let s40 = run40.last();
    let run41 = release_step(c, run40, s40, registry(), sent15);
    let s41 = run41.last();
    let item16 = Item::Check(ClaimId { actor: actor_b(), key: 1, holder: registry(), slot: 7, attempt: 2 });
    let sent16 = Sent { from: registry(), after: 4, item: item16 };
    let run42 = reply_step(c, run41, s41, registry(), Input::AskCheck { slot: 7 }, moment(0, 0, 0), history11, st11, 4, Some(item16));
    let s42 = run42.last();
    let run43 = release_step(c, run42, s42, registry(), sent16);
    let s43 = run43.last();
    let r12 = kernel_commit(Op::Abandon { claim: ClaimId { actor: actor_b(), key: 1, holder: registry(), slot: 7, attempt: 2 } }, 0, 0, Cause::Wire(sent16));
    let item17 = Item::CheckAnswer { claim: ClaimId { actor: actor_b(), key: 1, holder: registry(), slot: 7, attempt: 2 }, bound: false };
    let sent17 = Sent { from: actor_b(), after: 3, item: item17 };
    let run44 = commit_step(c, run43, s43, actor_b(), Input::Arrived(sent16), moment(0, 0, 0), history10, st10, 2, r12, Some(item17));
    let s44 = run44.last();
    let history12 = history10.push(r12);
    let st12 = fold_commit(c, actor_b(), st10, 2, r12);
    let run45 = durable_step(c, run44, s44, actor_b(), 3);
    let s45 = run45.last();
    let run46 = release_step(c, run45, s45, actor_b(), sent17);
    let s46 = run46.last();
    let r13 = kernel_commit(Op::Release { claim: ClaimId { actor: actor_b(), key: 1, holder: registry(), slot: 7, attempt: 2 } }, 0, 0, Cause::Wire(sent17));
    let run47 = commit_step(c, run46, s46, registry(), Input::Arrived(sent17), moment(0, 0, 0), history11, st11, 4, r13, None);
    let s47 = run47.last();
    let history13 = history11.push(r13);
    let st13 = fold_commit(c, registry(), st11, 4, r13);

    // The grant, read after the abandon, commits nothing. A repeat of the claim request is told the claim was released.
    let run48 = refused_step(c, run47, s47, actor_b(), Input::Arrived(sent15), moment(0, 0, 0), history12, st12, 3);
    let s48 = run48.last();
    let run49 = durable_step(c, run48, s48, registry(), 5);
    let s49 = run49.last();
    let item18 = Item::ClaimAnswer { claim: ClaimId { actor: actor_b(), key: 1, holder: registry(), slot: 7, attempt: 2 }, result: ClaimResult::Released };
    let sent18 = Sent { from: registry(), after: 5, item: item18 };
    let run50 = reply_step(c, run49, s49, registry(), Input::Arrived(sent14), moment(0, 0, 0), history13, st13, 5, Some(item18));
    let s50 = run50.last();
    let run51 = release_step(c, run50, s50, registry(), sent18);
    let s51 = run51.last();
    let run52 = reply_step(c, run51, s51, actor_b(), Input::Arrived(sent18), moment(0, 0, 0), history12, st12, 3, None);
    let s52 = run52.last();

    // A grant use is spent, and cannot be given back.
    let r14 = kernel_commit(Op::Ask { claim: ClaimId { actor: actor_a(), key: 3, holder: control(), slot: 9, attempt: 3 }, fingerprint: Fingerprint { mv: ClientMove::Take { holder: control(), slot: 9, what: 4 }, who: 1 } }, 0, 0, Cause::Nothing);
    let item19 = Item::ClaimRequest(ClaimId { actor: actor_a(), key: 3, holder: control(), slot: 9, attempt: 3 });
    let sent19 = Sent { from: actor_a(), after: 6, item: item19 };
    let run53 = commit_step(c, run52, s52, actor_a(), Input::Request { key: 3, mv: ClientMove::Take { holder: control(), slot: 9, what: 4 }, who: 1 }, moment(0, 0, 0), history9, st9, 5, r14, Some(item19));
    let s53 = run53.last();
    let history14 = history9.push(r14);
    let st14 = fold_commit(c, actor_a(), st9, 5, r14);
    let run54 = durable_step(c, run53, s53, actor_a(), 6);
    let s54 = run54.last();
    let run55 = release_step(c, run54, s54, actor_a(), sent19);
    let s55 = run55.last();
    let r15 = kernel_commit(Op::Claim { claim: ClaimId { actor: actor_a(), key: 3, holder: control(), slot: 9, attempt: 3 } }, 0, 0, Cause::Wire(sent19));
    let item20 = Item::ClaimAnswer { claim: ClaimId { actor: actor_a(), key: 3, holder: control(), slot: 9, attempt: 3 }, result: ClaimResult::Granted { position: 0 } };
    let sent20 = Sent { from: control(), after: 1, item: item20 };
    let run56 = commit_step(c, run55, s55, control(), Input::Arrived(sent19), moment(0, 0, 0), empty_history(), start_state(c), 0, r15, Some(item20));
    let s56 = run56.last();
    let history15 = empty_history().push(r15);
    let st15 = fold_commit(c, control(), start_state(c), 0, r15);
    let run57 = durable_step(c, run56, s56, control(), 1);
    let s57 = run57.last();
    let run58 = release_step(c, run57, s57, control(), sent20);
    let s58 = run58.last();
    let r16 = client_commit(3, ClientMove::Take { holder: control(), slot: 9, what: 4 }, 1, Some(ClaimId { actor: actor_a(), key: 3, holder: control(), slot: 9, attempt: 3 }), 0, 0, Cause::Wire(sent20));
    let item21 = Item::Answer(Answer::Receipt { key: 3, fingerprint: Fingerprint { mv: ClientMove::Take { holder: control(), slot: 9, what: 4 }, who: 1 }, position: 6 });
    let sent21 = Sent { from: actor_a(), after: 7, item: item21 };
    let run59 = commit_step(c, run58, s58, actor_a(), Input::Arrived(sent20), moment(0, 0, 0), history14, st14, 6, r16, Some(item21));
    let s59 = run59.last();
    let history16 = history14.push(r16);
    let st16 = fold_commit(c, actor_a(), st14, 6, r16);
    let item22 = Item::Answer(Answer::Refused { key: 4, fingerprint: Fingerprint { mv: ClientMove::GiveUp { claim: ClaimId { actor: actor_a(), key: 3, holder: control(), slot: 9, attempt: 3 }, what: 0 }, who: 1 }, time: 0, control_position: 0 });
    let sent22 = Sent { from: actor_a(), after: 7, item: item22 };
    let run60 = reply_step(c, run59, s59, actor_a(), Input::Request { key: 4, mv: ClientMove::GiveUp { claim: ClaimId { actor: actor_a(), key: 3, holder: control(), slot: 9, attempt: 3 }, what: 0 }, who: 1 }, moment(0, 0, 0), history16, st16, 7, Some(item22));
    let s60 = run60.last();
    lemma_at_all_properties(c, run60, s60);
}

/// Outside calls: every attempt journaled when it starts and ends, each sent once, a status query before a resend.
pub proof fn run_calls() {
    let c = wc();
    lemma_start();
    lemma_empty_history(c, actor_a());
    let s0 = start();
    let run0 = seq![s0];
    assert(run0.last() == s0);

    // A call to a destination with a status query. The first attempt goes out once and gets no answer.
    let r1 = client_commit(1, ClientMove::Call { dest: 1, record: 1 }, 1, None, 0, 0, Cause::Nothing);
    let item1 = Item::Answer(Answer::Receipt { key: 1, fingerprint: Fingerprint { mv: ClientMove::Call { dest: 1, record: 1 }, who: 1 }, position: 0 });
    let sent1 = Sent { from: actor_a(), after: 1, item: item1 };
    let run1 = commit_step(c, run0, s0, actor_a(), Input::Request { key: 1, mv: ClientMove::Call { dest: 1, record: 1 }, who: 1 }, moment(0, 0, 0), empty_history(), start_state(c), 0, r1, Some(item1));
    let s1 = run1.last();
    let history1 = empty_history().push(r1);
    let st1 = fold_commit(c, actor_a(), start_state(c), 0, r1);
    let r2 = kernel_commit(Op::Begin { call: WorkId { actor: actor_a(), position: 0 }, attempt: 1 }, 0, 0, Cause::Nothing);
    let item2 = Item::CallRequest { dest: 1, call: WorkId { actor: actor_a(), position: 0 }, attempt: 1 };
    let sent2 = Sent { from: actor_a(), after: 2, item: item2 };
    let run2 = commit_step(c, run1, s1, actor_a(), Input::BeginCall { call: WorkId { actor: actor_a(), position: 0 } }, moment(0, 0, 0), history1, st1, 1, r2, Some(item2));
    let s2 = run2.last();
    let history2 = history1.push(r2);
    let st2 = fold_commit(c, actor_a(), st1, 1, r2);
    let run3 = durable_step(c, run2, s2, actor_a(), 2);
    let s3 = run3.last();
    let run4 = release_step(c, run3, s3, actor_a(), sent2);
    let s4 = run4.last();
    let run5 = perform_step(c, run4, s4, sent2, true, None);
    let s5 = run5.last();
    let r3 = kernel_commit(Op::End { call: WorkId { actor: actor_a(), position: 0 }, attempt: 1, result: CallResult::Unknown }, 0, 0, Cause::Nothing);
    let run6 = commit_step(c, run5, s5, actor_a(), Input::CallUnanswered { call: WorkId { actor: actor_a(), position: 0 }, attempt: 1 }, moment(0, 0, 0), history2, st2, 2, r3, None);
    let s6 = run6.last();
    let history3 = history2.push(r3);
    let st3 = fold_commit(c, actor_a(), st2, 2, r3);

    // G-QUERY: no resend until that attempt has been put to the status query.
    let run7 = refused_step(c, run6, s6, actor_a(), Input::BeginCall { call: WorkId { actor: actor_a(), position: 0 } }, moment(0, 0, 0), history3, st3, 3);
    let s7 = run7.last();
    let run8 = durable_step(c, run7, s7, actor_a(), 3);
    let s8 = run8.last();
    let item3 = Item::StatusRequest { dest: 1, call: WorkId { actor: actor_a(), position: 0 }, attempt: 1 };
    let sent3 = Sent { from: actor_a(), after: 3, item: item3 };
    let run9 = reply_step(c, run8, s8, actor_a(), Input::Query { call: WorkId { actor: actor_a(), position: 0 } }, moment(0, 0, 0), history3, st3, 3, Some(item3));
    let s9 = run9.last();
    let run10 = release_step(c, run9, s9, actor_a(), sent3);
    let s10 = run10.last();
    let r4 = kernel_commit(Op::Queried { call: WorkId { actor: actor_a(), position: 0 }, attempt: 1 }, 0, 0, Cause::Wire(sent3));
    let run11 = commit_step(c, run10, s10, actor_a(), Input::Arrived(sent3), moment(0, 0, 0), history3, st3, 3, r4, None);
    let s11 = run11.last();
    let history4 = history3.push(r4);
    let st4 = fold_commit(c, actor_a(), st3, 3, r4);

    // The query timed out, so the second attempt goes out, with the same key. It is answered, and the call is final.
    let r5 = kernel_commit(Op::Begin { call: WorkId { actor: actor_a(), position: 0 }, attempt: 2 }, 0, 0, Cause::Nothing);
    let item4 = Item::CallRequest { dest: 1, call: WorkId { actor: actor_a(), position: 0 }, attempt: 2 };
    let sent4 = Sent { from: actor_a(), after: 5, item: item4 };
    let run12 = commit_step(c, run11, s11, actor_a(), Input::BeginCall { call: WorkId { actor: actor_a(), position: 0 } }, moment(0, 0, 0), history4, st4, 4, r5, Some(item4));
    let s12 = run12.last();
    let history5 = history4.push(r5);
    let st5 = fold_commit(c, actor_a(), st4, 4, r5);
    let run13 = durable_step(c, run12, s12, actor_a(), 5);
    let s13 = run13.last();
    let run14 = release_step(c, run13, s13, actor_a(), sent4);
    let s14 = run14.last();
    let run15 = perform_step(c, run14, s14, sent4, true, Some(CallResult::Answer));
    let s15 = run15.last();
    let egress1 = EgressAnswer::Call { request: sent4, result: CallResult::Answer };
    let r6 = kernel_commit(Op::End { call: WorkId { actor: actor_a(), position: 0 }, attempt: 2, result: CallResult::Answer }, 0, 0, Cause::Egress(egress1));
    let run16 = commit_step(c, run15, s15, actor_a(), Input::EgressAnswered(egress1), moment(0, 0, 0), history5, st5, 5, r6, None);
    let s16 = run16.last();
    let history6 = history5.push(r6);
    let st6 = fold_commit(c, actor_a(), st5, 5, r6);
    let run17 = refused_step(c, run16, s16, actor_a(), Input::BeginCall { call: WorkId { actor: actor_a(), position: 0 } }, moment(0, 0, 0), history6, st6, 6);
    let s17 = run17.last();

    // A second call: the query says done, and the call settles.
    let r7 = client_commit(2, ClientMove::Call { dest: 1, record: 2 }, 1, None, 0, 0, Cause::Nothing);
    let item5 = Item::Answer(Answer::Receipt { key: 2, fingerprint: Fingerprint { mv: ClientMove::Call { dest: 1, record: 2 }, who: 1 }, position: 6 });
    let sent5 = Sent { from: actor_a(), after: 7, item: item5 };
    let run18 = commit_step(c, run17, s17, actor_a(), Input::Request { key: 2, mv: ClientMove::Call { dest: 1, record: 2 }, who: 1 }, moment(0, 0, 0), history6, st6, 6, r7, Some(item5));
    let s18 = run18.last();
    let history7 = history6.push(r7);
    let st7 = fold_commit(c, actor_a(), st6, 6, r7);
    let r8 = kernel_commit(Op::Begin { call: WorkId { actor: actor_a(), position: 6 }, attempt: 1 }, 0, 0, Cause::Nothing);
    let item6 = Item::CallRequest { dest: 1, call: WorkId { actor: actor_a(), position: 6 }, attempt: 1 };
    let sent6 = Sent { from: actor_a(), after: 8, item: item6 };
    let run19 = commit_step(c, run18, s18, actor_a(), Input::BeginCall { call: WorkId { actor: actor_a(), position: 6 } }, moment(0, 0, 0), history7, st7, 7, r8, Some(item6));
    let s19 = run19.last();
    let history8 = history7.push(r8);
    let st8 = fold_commit(c, actor_a(), st7, 7, r8);
    let run20 = durable_step(c, run19, s19, actor_a(), 8);
    let s20 = run20.last();
    let run21 = release_step(c, run20, s20, actor_a(), sent6);
    let s21 = run21.last();
    let run22 = perform_step(c, run21, s21, sent6, true, None);
    let s22 = run22.last();
    let r9 = kernel_commit(Op::End { call: WorkId { actor: actor_a(), position: 6 }, attempt: 1, result: CallResult::Unknown }, 0, 0, Cause::Nothing);
    let run23 = commit_step(c, run22, s22, actor_a(), Input::CallUnanswered { call: WorkId { actor: actor_a(), position: 6 }, attempt: 1 }, moment(0, 0, 0), history8, st8, 8, r9, None);
    let s23 = run23.last();
    let history9 = history8.push(r9);
    let st9 = fold_commit(c, actor_a(), st8, 8, r9);
    let run24 = durable_step(c, run23, s23, actor_a(), 9);
    let s24 = run24.last();
    let item7 = Item::StatusRequest { dest: 1, call: WorkId { actor: actor_a(), position: 6 }, attempt: 1 };
    let sent7 = Sent { from: actor_a(), after: 9, item: item7 };
    let run25 = reply_step(c, run24, s24, actor_a(), Input::Query { call: WorkId { actor: actor_a(), position: 6 } }, moment(0, 0, 0), history9, st9, 9, Some(item7));
    let s25 = run25.last();
    let run26 = release_step(c, run25, s25, actor_a(), sent7);
    let s26 = run26.last();
    let run27 = status_step(c, run26, s26, sent7, true);
    let s27 = run27.last();
    let egress2 = EgressAnswer::Status { request: sent7, done: true };
    let r10 = kernel_commit(Op::Settle { call: WorkId { actor: actor_a(), position: 6 } }, 0, 0, Cause::Egress(egress2));
    let run28 = commit_step(c, run27, s27, actor_a(), Input::EgressAnswered(egress2), moment(0, 0, 0), history9, st9, 9, r10, None);
    let s28 = run28.last();
    let history10 = history9.push(r10);
    let st10 = fold_commit(c, actor_a(), st9, 9, r10);

    // A third call: the last attempt ends unknown, the query says not done, and the call ends unsettled.
    let r11 = client_commit(3, ClientMove::Call { dest: 1, record: 3 }, 1, None, 0, 0, Cause::Nothing);
    let item8 = Item::Answer(Answer::Receipt { key: 3, fingerprint: Fingerprint { mv: ClientMove::Call { dest: 1, record: 3 }, who: 1 }, position: 10 });
    let sent8 = Sent { from: actor_a(), after: 11, item: item8 };
    let run29 = commit_step(c, run28, s28, actor_a(), Input::Request { key: 3, mv: ClientMove::Call { dest: 1, record: 3 }, who: 1 }, moment(0, 0, 0), history10, st10, 10, r11, Some(item8));
    let s29 = run29.last();
    let history11 = history10.push(r11);
    let st11 = fold_commit(c, actor_a(), st10, 10, r11);
    let r12 = kernel_commit(Op::Begin { call: WorkId { actor: actor_a(), position: 10 }, attempt: 1 }, 0, 0, Cause::Nothing);
    let item9 = Item::CallRequest { dest: 1, call: WorkId { actor: actor_a(), position: 10 }, attempt: 1 };
    let sent9 = Sent { from: actor_a(), after: 12, item: item9 };
    let run30 = commit_step(c, run29, s29, actor_a(), Input::BeginCall { call: WorkId { actor: actor_a(), position: 10 } }, moment(0, 0, 0), history11, st11, 11, r12, Some(item9));
    let s30 = run30.last();
    let history12 = history11.push(r12);
    let st12 = fold_commit(c, actor_a(), st11, 11, r12);
    let run31 = durable_step(c, run30, s30, actor_a(), 12);
    let s31 = run31.last();
    let run32 = release_step(c, run31, s31, actor_a(), sent9);
    let s32 = run32.last();
    let r13 = kernel_commit(Op::End { call: WorkId { actor: actor_a(), position: 10 }, attempt: 1, result: CallResult::Unknown }, 0, 0, Cause::Nothing);
    let run33 = commit_step(c, run32, s32, actor_a(), Input::CallUnanswered { call: WorkId { actor: actor_a(), position: 10 }, attempt: 1 }, moment(0, 0, 0), history12, st12, 12, r13, None);
    let s33 = run33.last();
    let history13 = history12.push(r13);
    let st13 = fold_commit(c, actor_a(), st12, 12, r13);
    let run34 = durable_step(c, run33, s33, actor_a(), 13);
    let s34 = run34.last();
    let item10 = Item::StatusRequest { dest: 1, call: WorkId { actor: actor_a(), position: 10 }, attempt: 1 };
    let sent10 = Sent { from: actor_a(), after: 13, item: item10 };
    let run35 = reply_step(c, run34, s34, actor_a(), Input::Query { call: WorkId { actor: actor_a(), position: 10 } }, moment(0, 0, 0), history13, st13, 13, Some(item10));
    let s35 = run35.last();
    let run36 = release_step(c, run35, s35, actor_a(), sent10);
    let s36 = run36.last();
    let r14 = kernel_commit(Op::Queried { call: WorkId { actor: actor_a(), position: 10 }, attempt: 1 }, 0, 0, Cause::Wire(sent10));
    let run37 = commit_step(c, run36, s36, actor_a(), Input::Arrived(sent10), moment(0, 0, 0), history13, st13, 13, r14, None);
    let s37 = run37.last();
    let history14 = history13.push(r14);
    let st14 = fold_commit(c, actor_a(), st13, 13, r14);
    let r15 = kernel_commit(Op::Begin { call: WorkId { actor: actor_a(), position: 10 }, attempt: 2 }, 0, 0, Cause::Nothing);
    let item11 = Item::CallRequest { dest: 1, call: WorkId { actor: actor_a(), position: 10 }, attempt: 2 };
    let sent11 = Sent { from: actor_a(), after: 15, item: item11 };
    let run38 = commit_step(c, run37, s37, actor_a(), Input::BeginCall { call: WorkId { actor: actor_a(), position: 10 } }, moment(0, 0, 0), history14, st14, 14, r15, Some(item11));
    let s38 = run38.last();
    let history15 = history14.push(r15);
    let st15 = fold_commit(c, actor_a(), st14, 14, r15);
    let run39 = durable_step(c, run38, s38, actor_a(), 15);
    let s39 = run39.last();
    let run40 = release_step(c, run39, s39, actor_a(), sent11);
    let s40 = run40.last();
    let r16 = kernel_commit(Op::End { call: WorkId { actor: actor_a(), position: 10 }, attempt: 2, result: CallResult::Unknown }, 0, 0, Cause::Nothing);
    let run41 = commit_step(c, run40, s40, actor_a(), Input::CallUnanswered { call: WorkId { actor: actor_a(), position: 10 }, attempt: 2 }, moment(0, 0, 0), history15, st15, 15, r16, None);
    let s41 = run41.last();
    let history16 = history15.push(r16);
    let st16 = fold_commit(c, actor_a(), st15, 15, r16);
    let run42 = durable_step(c, run41, s41, actor_a(), 16);
    let s42 = run42.last();
    let item12 = Item::StatusRequest { dest: 1, call: WorkId { actor: actor_a(), position: 10 }, attempt: 2 };
    let sent12 = Sent { from: actor_a(), after: 16, item: item12 };
    let run43 = reply_step(c, run42, s42, actor_a(), Input::Query { call: WorkId { actor: actor_a(), position: 10 } }, moment(0, 0, 0), history16, st16, 16, Some(item12));
    let s43 = run43.last();
    let run44 = release_step(c, run43, s43, actor_a(), sent12);
    let s44 = run44.last();
    let run45 = status_step(c, run44, s44, sent12, false);
    let s45 = run45.last();
    let egress3 = EgressAnswer::Status { request: sent12, done: false };
    let r17 = kernel_commit(Op::Queried { call: WorkId { actor: actor_a(), position: 10 }, attempt: 2 }, 0, 0, Cause::Egress(egress3));
    let run46 = commit_step(c, run45, s45, actor_a(), Input::EgressAnswered(egress3), moment(0, 0, 0), history16, st16, 16, r17, None);
    let s46 = run46.last();
    let history17 = history16.push(r17);
    let st17 = fold_commit(c, actor_a(), st16, 16, r17);
    let r18 = kernel_commit(Op::Unsettled { call: WorkId { actor: actor_a(), position: 10 } }, 0, 0, Cause::Nothing);
    let run47 = commit_step(c, run46, s46, actor_a(), Input::BeginCall { call: WorkId { actor: actor_a(), position: 10 } }, moment(0, 0, 0), history17, st17, 17, r18, None);
    let s47 = run47.last();
    let history18 = history17.push(r18);
    let st18 = fold_commit(c, actor_a(), st17, 17, r18);

    // An at-most-once destination: a transient answer is final, so it gets one request.
    let r19 = client_commit(4, ClientMove::Call { dest: 2, record: 4 }, 1, None, 0, 0, Cause::Nothing);
    let item13 = Item::Answer(Answer::Receipt { key: 4, fingerprint: Fingerprint { mv: ClientMove::Call { dest: 2, record: 4 }, who: 1 }, position: 18 });
    let sent13 = Sent { from: actor_a(), after: 19, item: item13 };
    let run48 = commit_step(c, run47, s47, actor_a(), Input::Request { key: 4, mv: ClientMove::Call { dest: 2, record: 4 }, who: 1 }, moment(0, 0, 0), history18, st18, 18, r19, Some(item13));
    let s48 = run48.last();
    let history19 = history18.push(r19);
    let st19 = fold_commit(c, actor_a(), st18, 18, r19);
    let r20 = kernel_commit(Op::Begin { call: WorkId { actor: actor_a(), position: 18 }, attempt: 1 }, 0, 0, Cause::Nothing);
    let item14 = Item::CallRequest { dest: 2, call: WorkId { actor: actor_a(), position: 18 }, attempt: 1 };
    let sent14 = Sent { from: actor_a(), after: 20, item: item14 };
    let run49 = commit_step(c, run48, s48, actor_a(), Input::BeginCall { call: WorkId { actor: actor_a(), position: 18 } }, moment(0, 0, 0), history19, st19, 19, r20, Some(item14));
    let s49 = run49.last();
    let history20 = history19.push(r20);
    let st20 = fold_commit(c, actor_a(), st19, 19, r20);
    let run50 = durable_step(c, run49, s49, actor_a(), 20);
    let s50 = run50.last();
    let run51 = release_step(c, run50, s50, actor_a(), sent14);
    let s51 = run51.last();
    let run52 = perform_step(c, run51, s51, sent14, false, Some(CallResult::Transient));
    let s52 = run52.last();
    let egress4 = EgressAnswer::Call { request: sent14, result: CallResult::Transient };
    let r21 = kernel_commit(Op::End { call: WorkId { actor: actor_a(), position: 18 }, attempt: 1, result: CallResult::Transient }, 0, 0, Cause::Egress(egress4));
    let run53 = commit_step(c, run52, s52, actor_a(), Input::EgressAnswered(egress4), moment(0, 0, 0), history20, st20, 20, r21, None);
    let s53 = run53.last();
    let history21 = history20.push(r21);
    let st21 = fold_commit(c, actor_a(), st20, 20, r21);
    let run54 = refused_step(c, run53, s53, actor_a(), Input::BeginCall { call: WorkId { actor: actor_a(), position: 18 } }, moment(0, 0, 0), history21, st21, 21);
    let s54 = run54.last();

    // G-ONE: a second call of a record waits while the first is in flight.
    let r22 = client_commit(5, ClientMove::Call { dest: 1, record: 5 }, 1, None, 0, 0, Cause::Nothing);
    let item15 = Item::Answer(Answer::Receipt { key: 5, fingerprint: Fingerprint { mv: ClientMove::Call { dest: 1, record: 5 }, who: 1 }, position: 21 });
    let sent15 = Sent { from: actor_a(), after: 22, item: item15 };
    let run55 = commit_step(c, run54, s54, actor_a(), Input::Request { key: 5, mv: ClientMove::Call { dest: 1, record: 5 }, who: 1 }, moment(0, 0, 0), history21, st21, 21, r22, Some(item15));
    let s55 = run55.last();
    let history22 = history21.push(r22);
    let st22 = fold_commit(c, actor_a(), st21, 21, r22);
    let r23 = kernel_commit(Op::Begin { call: WorkId { actor: actor_a(), position: 21 }, attempt: 1 }, 0, 0, Cause::Nothing);
    let item16 = Item::CallRequest { dest: 1, call: WorkId { actor: actor_a(), position: 21 }, attempt: 1 };
    let sent16 = Sent { from: actor_a(), after: 23, item: item16 };
    let run56 = commit_step(c, run55, s55, actor_a(), Input::BeginCall { call: WorkId { actor: actor_a(), position: 21 } }, moment(0, 0, 0), history22, st22, 22, r23, Some(item16));
    let s56 = run56.last();
    let history23 = history22.push(r23);
    let st23 = fold_commit(c, actor_a(), st22, 22, r23);
    let r24 = client_commit(6, ClientMove::Call { dest: 1, record: 5 }, 1, None, 0, 0, Cause::Nothing);
    let item17 = Item::Answer(Answer::Receipt { key: 6, fingerprint: Fingerprint { mv: ClientMove::Call { dest: 1, record: 5 }, who: 1 }, position: 23 });
    let sent17 = Sent { from: actor_a(), after: 24, item: item17 };
    let run57 = commit_step(c, run56, s56, actor_a(), Input::Request { key: 6, mv: ClientMove::Call { dest: 1, record: 5 }, who: 1 }, moment(0, 0, 0), history23, st23, 23, r24, Some(item17));
    let s57 = run57.last();
    let history24 = history23.push(r24);
    let st24 = fold_commit(c, actor_a(), st23, 23, r24);
    let held_back = st24;
    assert(held_back.calls.contains_key(WorkId { actor: actor_a(), position: 21 }) && in_flight(held_back.calls[WorkId { actor: actor_a(), position: 21 }]) && held_back.calls[WorkId { actor: actor_a(), position: 21 }].record == held_back.calls[WorkId { actor: actor_a(), position: 23 }].record);
    assert(!g_one_call_per_record(held_back, WorkId { actor: actor_a(), position: 23 }));
    let run58 = refused_step(c, run57, s57, actor_a(), Input::BeginCall { call: WorkId { actor: actor_a(), position: 23 } }, moment(0, 0, 0), history24, st24, 24);
    let s58 = run58.last();
    lemma_at_all_properties(c, run58, s58);
}

fn main() {
}

} // verus!
