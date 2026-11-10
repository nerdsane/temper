#!/usr/bin/env -S python3 -I
"""The second plant round's plants on ../refusal-counts (../plant-round-2/plants/refusal-counts.py), each aimed at this model, run
by the round's own harness (../plant-round-2/plants.py): each plant is the same exact edit to a scratch copy of
models/kernel/stateright, so no model's folder changes, and each property that fails is searched again for its shortest run.
RESULTS.md says what each found. On a workspace, never on the laptop:

    python3 -I models/kernel/stateright/refusal-counts-held/plants.py [plant name ...]
    python3 -I models/kernel/stateright/refusal-counts-held/plants.py --list

PLANT_HARNESS names another copy of the harness; by default it is main's.

Every plant's text is the round's, and each occurs once in this model too. The round's `+probe` rows and `probe-holds` are not
here: its two probes and its send-due step are this model's own now (`one_log_entry_a_period`, counted off the log rather than
at the commit; `a_crash_loses_unsent_only_the_newest_periods`; the rule `a_send_is_due_by_the_next_period`), so the plain plant
reads them. The round's reruns are kept, as its own last rows.
"""
import importlib.util
import os
import sys
from pathlib import Path

sys.dont_write_bytecode = True
HERE = Path(__file__).resolve().parent
_where = os.environ.get("PLANT_HARNESS", str(HERE.parent / "plant-round-2" / "plants.py"))
_spec = importlib.util.spec_from_file_location("plant_round_2_harness", _where)
harness = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(harness)
Plant = harness.Plant

M = "src/model.rs"

EACH_ITS_OWN = [(M, """                if !commit.is_empty() {
                    next.log.push(commit);""", """                if !commit.is_empty() {
                    for (key, count) in commit {
                        next.log.push(BTreeMap::from([(key, count)]));
                    }""")]
SEND_LATE = [(M, """                if self.has("a_period_is_sent_once_it_ends") && period >= s.now {
                    return None;
                }""", """                if self.has("a_period_is_sent_once_it_ends") && (period >= s.now || s.now < self.size.periods) {
                    return None;
                }""")]

PLANTS = [
    Plant("control", "check --size=default --threads=4", [], "no plant"),
    Plant("control-small", "check --size=small", [], "no plant, at the model's smaller size"),
    Plant("control-three-periods", "check --size=three-periods --threads=4", [], "lift a bound: no plant, three periods and four refusals (a size no check pins)"),
    Plant("control-bounds-lifted", "check --size=small --set DROPS=2 --set NODE_CRASHES=2 --threads=4", [], "lift a bound: no plant, two drops and two node crashes"),
    Plant("arrive-adds-a-resend", "check --size=small",
          [(M, "                next.reached.insert(key, taken.max(count));", "                next.reached.insert(key, taken + count);")],
          "guard weakened: what reaches the holder adds to what reached it before, so a resend counts twice (S-OBSERVE-07, 'each key once however often it is resent')"),
    Plant("arrive-overwrites", "check --size=default --threads=4",
          [(M, "                next.reached.insert(key, taken.max(count));", "                let _ = taken;\n                next.reached.insert(key, count);")],
          "guard weakened: a copy that reaches the holder overwrites one that came before, a lower one included"),
    Plant("each-key-once-against-the-last-commit", "check --size=three-periods --threads=4",
          [(M, "                    commit.retain(|key, _| !Self::in_the_log(s, *key));",
            "                    commit.retain(|key, _| !s.log.last().is_some_and(|last| last.contains_key(key)));")],
          "guard weakened: a key is checked only against the last commit, not the whole log (S-OBSERVE-07, S-COMMIT-03)"),
    Plant("node-lets-go-once-its-count-reached-the-holder", "check --size=default --threads=4",
          [(M, """            Step::Hear(node, period) => {
                if !Self::in_the_log(s, (node, period)) {""", """            Step::Hear(node, period) => {
                if !Self::in_the_log(s, (node, period)) && !s.reached.contains_key(&(node, period)) {""")],
          "reorder: a node lets go once its count reached the holder's memory, before a commit holds it (S-OBSERVE-07, 'keeps them until they are committed')"),
    Plant("a-commit-is-heard-before-it-is-durable", "check --size=default --threads=4",
          [(M, """            Step::ReplaceHolder => {
                next.reached.clear();""", """            Step::ReplaceHolder => {
                next.reached.clear();
                next.log.pop();""")],
          "reorder: the answer is heard before the commit is durable, so a replaced holder loses the last commit a node let go of (S-OBSERVE-07)"),
    Plant("a-new-holder-forgets-it-committed-this-period", "check --size=default --threads=4",
          [(M, """            Step::ReplaceHolder => {
                next.reached.clear();""", """            Step::ReplaceHolder => {
                next.reached.clear();
                next.committed_this_period = false;""")],
          "guard weakened: a replaced holder doesn't read that this period's commit is made (S-OBSERVE-07, 'once per period')"),
    Plant("key-without-its-node", "check --size=small",
          [(M, "                let sent = ((node, period), count);", "                let sent = ((0, period), count);")],
          "guard weakened: a count is keyed by period alone, not node and period (S-OBSERVE-07, 'keyed by node and period')"),
    Plant("each-refusal-its-own-commit", "check --size=default --threads=4", EACH_ITS_OWN,
          "SPEC's planted variant: what reached the holder goes in as one commit per key, many in one step (S-OBSERVE-07, 'in one commit')"),
    Plant("send-waits-for-the-last-period", "check --size=default --threads=4", SEND_LATE,
          "bound lifted: a node holds every period's counts until the last period ends, so a crash loses all it held (S-OBSERVE-07, 'at most ... its period in progress, and earlier periods only while the control actor's log could not take them')"),
    Plant("send-waits-for-the-last-period-unguarded", "check --size=default --threads=4 --without=a_send_is_due_by_the_next_period", SEND_LATE,
          "the same, with this model's send-due step taken out as well, so the clock goes on and the crash's loss itself is read"),
    # Reruns after the first pass: an added count grows with every resend, so its search has no end and only the
    # shortest-run search can answer; three periods ran out of the memory cap, so the last-commit plant runs at default too.
    Plant("arrive-adds-a-resend-shortest", "check --size=small --stop=a_count_committed_is_the_count_refused",
          [(M, "                next.reached.insert(key, taken.max(count));", "                next.reached.insert(key, taken + count);")],
          "the same plant as arrive-adds-a-resend, by the shortest-run search, since its states have no bound"),
    Plant("each-key-once-against-the-last-commit-default", "check --size=default --threads=4",
          [(M, "                    commit.retain(|key, _| !Self::in_the_log(s, *key));",
            "                    commit.retain(|key, _| !s.log.last().is_some_and(|last| last.contains_key(key)));")],
          "the same plant as each-key-once-against-the-last-commit, at default"),
    Plant("each-key-once-against-the-last-commit-shortest", "check --size=default --stop=each_key_is_committed_once",
          [(M, "                    commit.retain(|key, _| !Self::in_the_log(s, *key));",
            "                    commit.retain(|key, _| !s.log.last().is_some_and(|last| last.contains_key(key)));")],
          "the same plant, by the shortest-run search: a key taken again grows the log with no bound"),
]

if __name__ == "__main__":
    harness.STATERIGHT = HERE.parent
    harness.load = lambda model: sys.modules[__name__]
    sys.argv[1:1] = [HERE.name]
    harness.main()
