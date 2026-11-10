#!/usr/bin/env -S python3 -I
"""The second plant round's plants on ../telemetry (../plant-round-2/plants/telemetry.py), each aimed at this model, run by the
round's own harness (../plant-round-2/plants.py): each plant is the same exact edit to a scratch copy of
models/kernel/stateright, so no model's folder changes, and each property that fails is searched again for its shortest run.
RESULTS.md says what each found. On a workspace, never on the laptop:

    python3 -I models/kernel/stateright/telemetry-held/plants.py [plant name ...]
    python3 -I models/kernel/stateright/telemetry-held/plants.py --list

PLANT_HARNESS names another copy of the harness; by default it is main's.

Every plant's text is the round's, and each occurs once in this model too: what this model added sits beside the lines they edit.
The round's `+probe` rows and `probe-holds` are not here: each probe is a property of this model now, under the name RESULTS.md
gives, so the plain plant reads it. One plant is new, for T-3, and says so.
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

EXPORT_DELIVERED = """                next.received.push(id);
                next.received.sort();
                next.delivered += 1;"""
COMMIT_GUARD = """                if !s.loaded || s.committed >= self.size.commits {
                    return None;
                }"""

PLANTS = [
    Plant("control", "check --size=default", [], "no plant"),
    Plant("control-two-restarts", "check --size=two-restarts", [], "no plant, at the model's second size"),
    Plant("control-bounds-lifted", "check --size=two-restarts --set COMMITS=4 --set OUTAGES=2 --set UNLOADS=2", [],
          "lift a bound: four commits, two outages, two unloads, two restarts"),
    Plant("commit-waits-for-the-collector", "check --size=default",
          [(M, COMMIT_GUARD, COMMIT_GUARD.replace("self.size.commits {", "self.size.commits || !s.collector_up {"))],
          "guard added: a move cannot commit while the collector is down (S-OBSERVE-03: telemetry 'never delays, fails or changes a move')"),
    Plant("commit-waits-for-the-backlog", "check --size=default",
          [(M, COMMIT_GUARD, COMMIT_GUARD.replace("self.size.commits {", "self.size.commits || (!s.collector_up && s.delivered < s.confirmed) {"))],
          "guard added: a move waits while the collector is down and confirmed events are undelivered (backpressure; S-OBSERVE-03)"),
    Plant("export-writes-its-position-as-a-commit", "check --size=default",
          [(M, EXPORT_DELIVERED, EXPORT_DELIVERED + """
                if s.committed < self.size.commits {
                    next.committed += 1;
                    next.stored = next.delivered;
                }""")],
          "rule taken out another way: export stores its position by a commit of its own in the actor's log (S-OBSERVE-03: 'exporting adds no commit of its own')"),
    Plant("stored-position-counts-the-commits-own-event", "check --size=default",
          [(M, "                next.stored = s.delivered;", "                next.stored = s.delivered.max(s.committed);")],
          "reorder: the position stored with a commit counts events up to that commit as delivered, before they are exported (S-OBSERVE-03: 'from the last position delivered')"),
    Plant("stored-position-is-what-is-confirmed", "check --size=default",
          [(M, "                next.stored = s.delivered;", "                next.stored = s.confirmed;")],
          "guard weakened: a commit stores the position confirmed, not delivered (S-OBSERVE-03, 'a collector outage loses none')"),
    Plant("a-send-into-an-outage-counts-as-delivered", "check --size=default",
          [(M, """                if !s.loaded || !s.collector_up {
                    return None;
                }
                let up_to""", """                if !s.loaded {
                    return None;
                }
                if !s.collector_up && s.delivered < s.confirmed {
                    next.delivered += 1;
                    return Some(next);
                }
                if !s.collector_up {
                    return None;
                }
                let up_to""")],
          "message dropped: an event sent while the collector is down is lost, and the node counts it delivered (S-OBSERVE-03, 'loses none')"),
    Plant("export-skips-an-event", "check --size=default",
          [(M, EXPORT_DELIVERED, """                next.received.push(id);
                next.received.sort();
                next.delivered = (s.delivered + 2).min(up_to);""")],
          "message dropped: an export of two events at once loses the second (S-OBSERVE-03, 'exactly one wide event')"),
    Plant("a-later-lifes-ids-count-from-its-start", "check --size=two-restarts",
          [(M, "let id = if self.has(\"an_events_id_comes_from_its_record\") { event } else { event + 10 * s.restarts };",
            "let id = if self.has(\"an_events_id_comes_from_its_record\") { event.saturating_sub(s.restarts) } else { event + 10 * s.restarts };")],
          "guard weakened: an event's id is shifted by the node's life, so a re-sent copy names an older record (S-OBSERVE-03: 'an id derived from its record so a re-sent copy is the same event')"),
    Plant("load-starts-from-the-tail", "check --size=default",
          [(M, """                if s.loaded {
                    return None;
                }
                next.loaded = true;""", """                if s.loaded {
                    return None;
                }
                next.loaded = true;
                next.delivered = s.confirmed;""")],
          "reorder: a load goes on from the newest confirmed commit, not the position delivered (S-OBSERVE-03: undelivered events 'go out the next time it loads')"),
    Plant("load-reads-the-stored-position", "check --size=default",
          [(M, """                if s.loaded {
                    return None;
                }
                next.loaded = true;""", """                if s.loaded {
                    return None;
                }
                next.loaded = true;
                next.delivered = s.stored;""")],
          "not a defect: a load forgets memory and reads the stored position, as a real unload does (the model keeps memory across an unload)"),
    Plant("restart-goes-on-from-the-collectors-count", "check --size=two-restarts",
          [(M, "next.delivered = if self.has(\"a_later_life_goes_on_from_what_is_stored\") { s.stored } else { s.confirmed };",
            "next.delivered = if self.has(\"a_later_life_goes_on_from_what_is_stored\") { s.stored.max(s.received.len() as u8).min(s.confirmed) } else { s.confirmed };")],
          "guard weakened: a later life goes on from how many events the collector has had, copies counted, not the position stored (S-OBSERVE-03)"),
    # New here, for T-3: ids one to one, each below the commit count, but two records' ids swapped.
    Plant("two-records-ids-swapped", "check --size=default",
          [(M, "let id = if self.has(\"an_events_id_comes_from_its_record\") { event } else { event + 10 * s.restarts };",
            "let id = if self.has(\"an_events_id_comes_from_its_record\") { if event < 2 && s.committed >= 2 { 1 - event } else { event } } else { event + 10 * s.restarts };")],
          "new (T-3): ids map one to one and stay below the commit count, but records 0 and 1 carry each other's (S-OBSERVE-03: 'an id derived from its record')"),
]

if __name__ == "__main__":
    harness.STATERIGHT = HERE.parent
    harness.load = lambda model: sys.modules[__name__]
    sys.argv[1:1] = [HERE.name]
    harness.main()
