#!/usr/bin/env python3
"""Plants for kernel_on_host_proof.rs and kernel_on_host_restore.rs. Each is a small change to one rule, or
one fact of the host, that must break the proof. A plant whose copy still verifies is a hole in the proof.
A run with no result line is no result, never a pass.

usage: kernel_on_host_plants.py [--workers N] [plant name ...]
Runs each plant through run.sh on a copy in a temporary folder, and prints one line per plant:
name | verified and errors | the functions that broke. Exits 1 unless every plant broke the proof.
"""
import os
import re
import shutil
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor

HERE = os.path.dirname(os.path.abspath(__file__))
PROOF = os.path.join(HERE, "kernel_on_host_proof.rs")
RESTORE = os.path.join(HERE, "kernel_on_host_restore.rs")

# name, what it models, [(exact text, its replacement), ...]. Each text must occur exactly once.
PLANTS = [
    # The machine: commit time and dedup.
    ("commit_time_follows_the_clock", "a commit takes `now` as it is", [
        ("    if now >= s.last_at { now } else { s.last_at }\n", "    now\n"),
        ("    &&& r.at >= s.last_at // commit time never goes back\n", ""),
    ]),
    ("no_dedup_at_all", "G-DEDUP: a key in the window commits again", [
        ("    unexpired(c, s, key, time)\n}\n\n/// `valid`'s use of it.", "    false\n}\n\n/// `valid`'s use of it."),
    ]),
    ("no_dedup_of_messages", "G-MDEDUP: a redelivered message is decided again", [
        ("    unexpired(c, s, key, time)\n}\n\n/// `valid`'s use of it.", "    !(key is Decision) && unexpired(c, s, key, time)\n}\n\n/// `valid`'s use of it."),
    ]),
    ("repeat_ignores_the_fingerprint", "G-FP: a repeat with another move gets the first receipt", [
        ("    first == Some(fingerprint)\n", "    true\n"),
    ]),
    ("control_position_goes_back", "G-CP: a move runs under an older control position", [
        ("    &&& r.control_position >= s.control_position // G-CP\n", ""),
    ]),
    ("decision_ignores_sender_control_position", "G-CP at Receive", [
        ("    &&& m.id.actor.app == a.app ==> r.control_position >= m.control_position\n", ""),
    ]),
    # Timers.
    ("fire_needs_no_live_timer", "G-LIVE: a repeated delivery fires again", [
        ("            s.live.contains_key(timer) // G-LIVE\n", "            true\n"),
    ]),
    ("fire_before_it_is_due", "G-DUE", [
        ("            && (outcome is GaveUp || r.at >= s.live[timer].due), // G-DUE\n", "            ,\n"),
    ]),
    # Messages.
    ("copy_past_the_bound_is_decided", "G-STALE, at the receiver and the resend bound", [
        ("        Some(bound) => at < m.at + bound,\n", "        Some(bound) => true,\n"),
    ]),
    ("unknown_without_waiting", "EndUnknown does not wait out the bound and the skew", [
        ("        Some(bound) => at >= m.at + bound + 2 * c.skew,\n", "        Some(bound) => true,\n"),
    ]),
    ("two_outcomes_for_a_message", "an outcome needs no pending message", [
        ("            s.out.contains_key(message.id) && s.out[message.id].message == message && s.out[message.id].ended is None\n",
         "            s.out.contains_key(message.id) && s.out[message.id].message == message\n"),
    ]),
    ("outcome_flipped", "the sender journals the opposite of the receiver's decision", [
        ("result: if applied { MessageResult::Applied } else { MessageResult::Refused } })",
         "result: if applied { MessageResult::Refused } else { MessageResult::Applied } })"),
    ]),
    ("refusal_replied_as_applied", "the receiver says applied for a refusal", [
        ("Some(Item::Reply { message: m, applied: false, position: h.position })", "Some(Item::Reply { message: m, applied: true, position: h.position })"),
    ]),
    ("decision_of_another_actors_message", "a move reads what is addressed to another scope", [
        ("    if m.to != h.actor || !g_copy_is_fresh(c, m, h.time) {\n", "    if !g_copy_is_fresh(c, m, h.time) {\n"),
        ("    &&& m.to == a\n    &&& m.id.actor.tenant == a.tenant\n", "    &&& m.id.actor.tenant == a.tenant\n"),
    ]),
    # Ids.
    ("ids_without_position", "R-13: an id without the log position", [
        ("    WorkId { actor: a, position }\n}\n\n/// The timer a commit sets", "    WorkId { actor: a, position: 0 }\n}\n\n/// The timer a commit sets"),
    ]),
    ("ids_without_actor", "R-13: an id without the actor, F7 and F8 of the old proof", [
        ("    WorkId { actor: a, position }\n}\n\n/// The timer a commit sets", "    WorkId { actor: Scope { tenant: 0, app: 0, actor: 0 }, position }\n}\n\n/// The timer a commit sets"),
    ]),
    # Claims.
    ("claim_without_its_slot", "G-CLAIM: a grant for one slot is taken for a move on another, F10 of the old proof", [
        ("claim.holder == holder && claim.slot == slot\n", "claim.holder == holder\n"),
    ]),
    ("claim_without_its_attempt", "R-21: every attempt has one number, so attempts share an id", [
        ("let claim = ClaimId { actor: h.actor, key, holder, slot, attempt: s.attempts + 1 };", "let claim = ClaimId { actor: h.actor, key, holder, slot, attempt: 1 };"),
        ("claim.attempt == s.attempts + 1 // each asked claim takes the next attempt number, read from the history\n", "true\n"),
    ]),
    ("abandon_a_carried_claim", "G-ABANDON", [
        ("claim.actor == a && !s.abandoned.contains(claim) && !s.carried.contains(claim), // G-ABANDON", "claim.actor == a,"),
    ]),
    ("carry_an_abandoned_claim", "G-CLAIM: a move commits under a claim already ruled out", [
        ("&& s.asking.contains_key(claim) && !s.abandoned.contains(claim) && !s.carried.contains(claim),", "&& s.asking.contains_key(claim) && !s.carried.contains(claim),"),
    ]),
    ("release_on_any_check", "G-RELEASE: a holder releases without the claimer's Abandon", [
        ("stage_record(c, h, s, if bound { Op::Bind { claim } } else { Op::Release { claim } }),", "stage_record(c, h, s, Op::Release { claim }),"),
    ]),
    ("grant_a_held_slot", "the holder actor grants a slot already held", [
        ("    } else if !s.holds.contains_key(slot) {\n", "    } else if true {\n"),
        ("claim.holder == a && claim.actor.tenant == a.tenant && !s.holds.contains_key(claim.slot),", "claim.holder == a && claim.actor.tenant == a.tenant,"),
    ]),
    ("client_forges_a_give_back", "a client sends a GiveUp message itself", [
        ("to.tenant == a.tenant && !(body is GiveUp),", "to.tenant == a.tenant,"),
    ]),
    ("give_back_a_use", "a grant use is given back", [
        (" && !(c.holds_uses)(claim.holder),\n", ",\n"),
    ]),
    ("give_back_anothers_claim", "an actor gives back a claim it does not hold", [
        ("ClientMove::GiveUp { claim, what } => claim.actor == a && claim.holder.tenant == a.tenant", "ClientMove::GiveUp { claim, what } => claim.holder.tenant == a.tenant"),
    ]),
    ("taken_names_itself_while_claimed", "S-2(d): taken(a) while a's own claim is unsettled", [
        ("    } else if !s.holds[slot].bound && s.holds[slot].claim.actor == claim.actor {\n        Decision::Effects { commit: None, leaving: None }\n    } else {\n        reply(Item::ClaimAnswer { claim, result: ClaimResult::Taken",
         "    } else {\n        reply(Item::ClaimAnswer { claim, result: ClaimResult::Taken"),
    ]),
    # Outside calls.
    ("two_calls_in_flight", "G-ONE", [
        ("            && g_one_call_per_record(s, call) && g_query_ended(c, s.calls[call]),\n", "            && g_query_ended(c, s.calls[call]),\n"),
    ]),
    ("resend_without_the_query", "G-QUERY", [
        ("    e.tries == 0 || e.last != Some(CallResult::Unknown) || !(c.has_status_query)(e.dest) || e.queried == e.tries\n", "    true\n"),
    ]),
    ("begin_a_final_call", "an attempt begins after the call has its outcome, E-5", [
        ("s.calls.contains_key(call) && s.calls[call].state is Idle && attempt == s.calls[call].tries + 1 && attempt <= c.call_tries\n",
         "s.calls.contains_key(call) && attempt == s.calls[call].tries + 1 && attempt <= c.call_tries\n"),
    ]),
    ("attempts_past_call_tries", "the bound on attempts is not kept", [
        ("s.calls[call].state is Idle && attempt == s.calls[call].tries + 1 && attempt <= c.call_tries\n", "s.calls[call].state is Idle && attempt == s.calls[call].tries + 1\n"),
        ("    } else if e.tries == c.call_tries {\n        stage_record(c, h, s, Op::Unsettled { call })\n    } else {\n        stage(c, h, s, Key::Begin", "    } else {\n        stage(c, h, s, Key::Begin"),
    ]),
    ("request_with_a_fresh_key", "G-KEY: an attempt carries a key that is not the call's", [
        ("Some(Item::CallRequest { dest: e.dest, call, attempt })", "Some(Item::CallRequest { dest: e.dest, call: work_id(h.actor, h.position), attempt })"),
    ]),
    ("request_sent_again_from_the_gate", "the recheck keeps a request after letting it out, so an attempt is sent twice, E-4", [
        ("work: actor.work.insert(generation, Work { waiting: work.waiting.remove(sent), ..work }) }),", "work: actor.work }),"),
    ]),
    # A move's scope.
    ("scope_handle_from_the_request", "S-TENANT-01: the input chooses the scope a move reads and writes", [
        ("pub open spec fn mint_scope_handle(a: Scope, input: Input) -> Scope {\n    a\n}",
         "pub open spec fn mint_scope_handle(a: Scope, input: Input) -> Scope {\n    match input { Input::Request { mv: ClientMove::Send { to, .. }, .. } => to, _ => a }\n}"),
    ]),
    ("message_out_of_the_tenant", "G-19: a message to another tenant", [
        ("ClientMove::Send { to, body, rejection_path } => to.tenant == a.tenant && !(body is GiveUp),", "ClientMove::Send { to, body, rejection_path } => !(body is GiveUp),"),
    ]),
    # The host's facts.
    ("host_reads_stale_state", "one handler at a time: a handler misses its holder's writes that are not durable", [
        ("    fold(c, a, work.history)\n}\n\n/// What a handler decides", "    fold(c, a, work.history.take(work.durable as int))\n}\n\n/// What a handler decides"),
    ]),
    ("host_sends_without_the_write", "all-or-nothing: the item goes on and the commit is lost", [
        ("        Some(r) => work.history.push(r),\n        None => work.history,\n    };\n    let waiting", "        Some(r) => work.history,\n        None => work.history,\n    };\n    let waiting"),
    ]),
    ("host_replies_before_durable", "an item leaves before what it rests on is durable", [
        ("    sent.after <= work.durable\n", "    true\n"),
    ]),
    ("host_lets_a_read_only_reply_out_at_once", "an item that wrote nothing does not wait for the history it read (F-H2)", [
        ("Some(item) => work.waiting.insert(Sent { from: a, after: history.len(), item }),", "Some(item) => work.waiting.insert(Sent { from: a, after: if commit is Some { history.len() } else { 0 }, item }),"),
    ]),
    ("host_lets_a_replaced_holder_reply", "the fence at the reply is gone", [
        ("pub open spec fn g_holder_still_owns(actor: ActorOnHost, generation: nat) -> bool {\n    generation == actor.owner\n}",
         "pub open spec fn g_holder_still_owns(actor: ActorOnHost, generation: nat) -> bool {\n    true\n}"),
    ]),
    ("host_lets_a_replaced_holder_reply_past_generation_3", "C-11's variant: a fence bug that shows only past a small bound, which a check bounded below it misses", [
        ("pub open spec fn g_holder_still_owns(actor: ActorOnHost, generation: nat) -> bool {\n    generation == actor.owner\n}",
         "pub open spec fn g_holder_still_owns(actor: ActorOnHost, generation: nat) -> bool {\n    generation == actor.owner || generation >= 3\n}"),
    ]),
    ("host_restore_loses_an_answered_write", "every answered write is in every later restore: not so", [
        ("    &&& owner.durable <= keep\n", ""),
    ]),
    ("host_restores_a_replaced_holder", "a restore reads a replaced holder's history that lacks the owner's durable part", [
        ("    &&& read.history.take(owner.durable as int) == owner.history.take(owner.durable as int)\n", ""),
    ]),
    ("host_restore_has_a_hole", "a restore skips a commit", [
        ("    read.history.take(keep as int)\n", "    read.history.subrange(1, keep as int)\n"),
    ]),
    ("host_clock_without_skew", "`now` is not within SKEW of true time", [
        ("    &&& c.clocks_within_skew ==> s.true_time - c.skew <= moment.now <= s.true_time + c.skew\n", ""),
    ]),
    # Snapshots and compaction, 4.7 and S-LOG-10.
    ("host_compacts_without_the_copy", "S-LOG-10: compact before the copy holds it", [
        ("    to <= work.snapshot_at && to <= work.copy.len()\n", "    to <= work.snapshot_at\n"),
    ]),
    ("host_compacts_without_a_snapshot", "S-LOG-10: compact behind no durable snapshot", [
        ("    to <= work.snapshot_at && to <= work.copy.len()\n", "    to <= work.copy.len()\n"),
    ]),
    ("host_snapshot_loses_the_dedup_index", "a snapshot leaves out the index, so a load misses what is in it", [
        ("s2 == with_files(s, a, generation, Work { snapshot: load(c, a, work, at), snapshot_at: at, ..work })", "s2 == with_files(s, a, generation, Work { snapshot: ActorState { seen: Map::empty(), ..load(c, a, work, at) }, snapshot_at: at, ..work })"),
    ]),
    ("host_snapshot_names_the_wrong_position", "a snapshot is stored under a position other than its state's", [
        ("s2 == with_files(s, a, generation, Work { snapshot: load(c, a, work, at), snapshot_at: at, ..work })", "s2 == with_files(s, a, generation, Work { snapshot: load(c, a, work, work.snapshot_at), snapshot_at: at, ..work })"),
    ]),
    ("host_load_ignores_the_log_after_the_snapshot", "a load gives the snapshot alone", [
        ("    fold_on(c, a, work.snapshot, work.snapshot_at, work.history.subrange(work.snapshot_at as int, to as int))\n", "    work.snapshot\n"),
    ]),
    ("host_restore_reads_another_areas_snapshot", "F-L3: a restore reads the owner's snapshot, not that of the area it takes", [
        ("snapshot: load(c, a, read, keep), // its first snapshot", "snapshot: load(c, a, owner, keep), // its first snapshot"),
    ]),
    ("host_restore_cuts_below_its_snapshot", "4.7: a restore keeps less than the area's own snapshot covers", [
        ("    read.snapshot_at <= keep && read.copy.len() <= keep\n", "    read.copy.len() <= keep\n"),
    ]),
    ("host_restore_cuts_below_its_copy", "4.7: a restore keeps less than the area's own copy holds", [
        ("    read.snapshot_at <= keep && read.copy.len() <= keep\n", "    read.snapshot_at <= keep\n"),
    ]),
    ("host_copy_is_no_prefix", "Ship: what the copy gets is not a prefix of the log", [
        ("s2 == with_files(s, a, generation, Work { copy: work.history.take(to as int), ..work })", "s2 == with_files(s, a, generation, Work { copy: work.history.skip(1), ..work })"),
    ]),
]

# The host's files (kernel_on_host_restore.rs). Each is one of S-LOG-06's variants or a rule of 4.7 and 4.9.
RESTORE_PLANTS = [
    ("restore_takes_the_newest_claim", "a restore takes the newest holder that listed, whether or not its first snapshot is stored", [
        ("pub open spec fn restore(h: Host) -> Seq<Entry> {\n    h.areas[h.newest].list + writes_of(h.newest, h.areas[h.newest].stored)\n}",
         "pub open spec fn restore(h: Host) -> Seq<Entry> {\n    h.areas[h.top].list + writes_of(h.top, h.areas[h.top].stored)\n}"),
    ]),
    ("restore_reads_a_fixed_area", "a listing reads every epoch's files from the first, so what a replaced holder stored behind a snapshot comes back", [
        ("..empty_area(restore(h)) }), top: max_of(h.top, g), ..h }",
         "..empty_area(h.areas[0].list + writes_of(0, h.areas[0].stored)) }), top: max_of(h.top, g), ..h }"),
    ]),
    ("restore_has_a_hole", "a restore carries on past a missing file", [
        ("    h.areas[h.newest].list + writes_of(h.newest, h.areas[h.newest].stored)\n",
         "    h.areas[h.newest].list + writes_of(h.newest, h.areas[h.newest].stored).skip(1)\n"),
    ]),
    ("check_skips_the_epoch_record", "G-RECHECK: a replaced holder's reply passes", [
        ("    &&& g == h.epoch\n", ""),
    ]),
    ("check_before_the_write_is_stored", "G-ACK: a reply leaves before what it rests on is stored", [
        ("    &&& reads <= h.areas[g].list.len() + h.areas[g].stored\n", "    &&& reads <= h.areas[g].list.len() + h.areas[g].written\n"),
    ]),
    ("check_before_the_first_snapshot", "a new holder replies before its first snapshot is stored", [
        ("    &&& h.areas[g].snapshot_stored\n    &&& reads <=", "    &&& reads <="),
    ]),
    ("delete_before_the_snapshot_is_stored", "G-SNAPCOVER: an earlier area is deleted once a new holder has listed, before its first snapshot is stored", [
        ("    h.areas.contains_key(g) && g < h.newest\n", "    h.areas.contains_key(g) && g < h.top\n"),
    ]),
    ("compact_without_the_copy", "S-LOG-10: compact before the copy holds it", [
        ("    h.areas.contains_key(g) && j <= h.areas[g].cached && j <= h.areas[g].copied\n", "    h.areas.contains_key(g) && j <= h.areas[g].cached\n"),
    ]),
    ("compact_without_a_snapshot", "S-LOG-10: compact behind no durable snapshot", [
        ("    h.areas.contains_key(g) && j <= h.areas[g].cached && j <= h.areas[g].copied\n", "    h.areas.contains_key(g) && j <= h.areas[g].copied\n"),
    ]),
    ("list_with_no_claim", "G-BUMP: a holder lists with no conditional write on the epoch record", [
        ("    g <= h.epoch && !h.areas.contains_key(g)\n", "    !h.areas.contains_key(g)\n"),
    ]),
    ("snapshot_of_another_area", "a replaced holder's cached snapshot is read by its successor: a landing moves the newest area to any holder that lists", [
        ("newest: max_of(h.newest, g), ..h }", "newest: g, ..h }"),
    ]),
]


def enclosing_functions(text, lines):
    """The proof or spec functions that hold the given 1-indexed lines."""
    source = text.split("\n")
    names = set()
    for line in lines:
        for i in range(min(line, len(source)) - 1, -1, -1):
            found = re.match(r"\s*pub (?:open )?(?:proof|spec) fn (\w+)", source[i])
            if found:
                names.add(found.group(1))
                break
    return sorted(names)


def run_plant(plant, source=PROOF):
    name, _doc, changes = plant
    text = open(source).read()
    for old, new in changes:
        if text.count(old) != 1:
            return name, "BAD PLANT: its text occurs %d times: %r" % (text.count(old), old[:70]), [], False
        text = text.replace(old, new)
    file_name = os.path.basename(source)
    with tempfile.TemporaryDirectory(prefix="plant-") as folder:
        path = os.path.join(folder, file_name)
        open(path, "w").write(text)
        arguments = [os.path.join(HERE, "run.sh"), path]
        if source != PROOF:  # it imports the proof, whose own plants are above
            shutil.copy(PROOF, folder)
            arguments.append("--verify-root")
        done = subprocess.run(arguments, capture_output=True, text=True)
    output = done.stdout + done.stderr
    result = re.findall(r"^verification results:: (\d+) verified, (\d+) errors", output, re.M)
    lines = [int(n) for n in re.findall(re.escape(file_name) + r":(\d+):\d+", output)]
    if not result:
        last = [l for l in output.split("\n") if l.startswith("[run.sh]")]
        return name, "NO RESULT: " + (last[-1] if last else "no output"), [], False
    verified, errors = result[-1]
    return name, "%s verified, %s errors" % (verified, errors), enclosing_functions(text, lines), int(errors) > 0


def main():
    arguments = sys.argv[1:]
    workers = 3
    if arguments[:1] == ["--workers"]:
        workers = int(arguments[1])
        arguments = arguments[2:]
    chosen = [(p, PROOF) for p in PLANTS if not arguments or p[0] in arguments]
    chosen += [(p, RESTORE) for p in RESTORE_PLANTS if not arguments or p[0] in arguments]
    all_broke = True
    with ThreadPoolExecutor(workers) as pool:
        for name, result, functions, broke in pool.map(lambda chosen_plant: run_plant(*chosen_plant), chosen):
            all_broke = all_broke and broke
            print("%-42s | %-28s | %s | %s" % (name, result, "BROKE" if broke else "DID NOT BREAK", ", ".join(functions)), flush=True)
    sys.exit(0 if all_broke else 1)


if __name__ == "__main__":
    main()
