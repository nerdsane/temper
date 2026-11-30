"""telemetry: S-OBSERVE-03's export from the log (one event per commit, once confirmed, one id, no commit of its own, never a delay)."""

M = "src/model.rs"
P = "src/props.rs"

EXPORT_DELIVERED = """                next.received.push(id);
                next.received.sort();
                next.delivered += 1;"""

# Probe: a commit is never held back by anything of telemetry (read through the step, as an_outage_leaves_an_actor_free_to_unload is).
PROBE_COMMIT_FREE = [(P, """        Property::sometimes("an_event_comes_twice_under_one_id\"""", """        Property::always("probe_telemetry_never_holds_a_commit", |m: &Telemetry, s: &State| {
            use stateright::Model;
            !s.loaded || s.committed >= m.size.commits || m.next_state(s, Step::Commit).is_some()
        }),
        Property::sometimes("an_event_comes_twice_under_one_id\"""")]

# Probe: every commit in the log is a move's: a ghost counts the moves, so a commit exporting made shows whatever its branch sets.
PROBE_ONLY_MOVES_COMMIT = [
    (M, "    pub event_of_an_unconfirmed_commit: bool,\n}", "    pub event_of_an_unconfirmed_commit: bool,\n    pub moves: u8,\n}"),
    (M, "            event_of_an_unconfirmed_commit: false,\n        }]", "            event_of_an_unconfirmed_commit: false,\n            moves: 0,\n        }]"),
    (M, "                next.committed += 1;\n                // What this life", "                next.committed += 1;\n                next.moves += 1;\n                // What this life"),
    (P, """        Property::sometimes("an_event_comes_twice_under_one_id\"""", """        Property::always("probe_every_commit_is_a_moves", |_: &Telemetry, s: &State| s.committed == s.moves),
        Property::sometimes("an_event_comes_twice_under_one_id\""""),
]

COMMIT_WAITS = [(M, """                if !s.loaded || s.committed >= self.size.commits {
                    return None;
                }""", """                if !s.loaded || s.committed >= self.size.commits || !s.collector_up {
                    return None;
                }""")]
COMMIT_WAITS_BACKLOG = [(M, """                if !s.loaded || s.committed >= self.size.commits {
                    return None;
                }""", """                if !s.loaded || s.committed >= self.size.commits || (!s.collector_up && s.delivered < s.confirmed) {
                    return None;
                }""")]
EXPORT_COMMITS = [(M, EXPORT_DELIVERED, EXPORT_DELIVERED + """
                if s.committed < self.size.commits {
                    next.committed += 1;
                    next.stored = next.delivered;
                }""")]

PLANTS = [
    Plant("control", "check --size=default", [], "no plant"),
    Plant("control-two-restarts", "check --size=two-restarts", [], "no plant, at the model's second size, which no check pins"),
    Plant("control-bounds-lifted", "check --size=two-restarts --set COMMITS=4 --set OUTAGES=2 --set UNLOADS=2", [],
          "lift a bound: four commits, two outages, two unloads, two restarts"),
    Plant("probe-holds", "check --size=default", PROBE_COMMIT_FREE + PROBE_ONLY_MOVES_COMMIT,
          "no plant: the two proposed properties, to show they hold on the model as it stands"),
    Plant("commit-waits-for-the-collector", "check --size=default", COMMIT_WAITS,
          "guard added: a move cannot commit while the collector is down (S-OBSERVE-03: telemetry 'never delays, fails or changes a move')"),
    Plant("commit-waits-for-the-collector+probe", "check --size=default", COMMIT_WAITS + PROBE_COMMIT_FREE, "the plant with the proposed property"),
    Plant("commit-waits-for-the-backlog", "check --size=default", COMMIT_WAITS_BACKLOG,
          "guard added: a move waits while the collector is down and confirmed events are undelivered (backpressure; S-OBSERVE-03)"),
    Plant("commit-waits-for-the-backlog+probe", "check --size=default", COMMIT_WAITS_BACKLOG + PROBE_COMMIT_FREE, "the plant with the proposed property"),
    Plant("export-writes-its-position-as-a-commit", "check --size=default", EXPORT_COMMITS,
          "rule taken out another way: export stores its position by a commit of its own in the actor's log (S-OBSERVE-03: 'exporting adds no commit of its own')"),
    Plant("export-writes-its-position-as-a-commit+probe", "check --size=default", EXPORT_COMMITS + PROBE_ONLY_MOVES_COMMIT, "the plant with the proposed property"),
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
]
