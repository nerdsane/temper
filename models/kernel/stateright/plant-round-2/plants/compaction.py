"""compaction: S-LOG-10's order (snapshot, columnar copy, window, wake-up) and S-COMMIT-03's shared window."""

M = "src/model.rs"
CAN_COMPACT = """            && (!self.has("compact_behind_a_durable_snapshot") || to < s.snapshot_to)
            && (!self.has("compact_behind_the_columnar_copy") || to < s.columnar_to)
            && (!self.has("an_entry_stays_for_its_window") || s.now >= s.truth[to as usize].at + self.size.window)"""

PLANTS = [
    Plant("control", "check --size=default", [], "no plant: the model as it stands, at the size the plants use"),
    Plant("control-three-moves", "check --size=three-moves", [], "no plant, at three moves"),
    Plant("control-bounds-lifted", "check --size=three-moves --set MAX_TIME=5 --set CRASHES=2 --set WINDOW=3", [],
          "lift a bound: no plant, longer time, two crashes, a wider window"),
    Plant("compact-behind-the-copy-on-its-way", "check --size=default",
          [(M, '|| to < s.columnar_to)', '|| to < s.columnar_to.max(s.columnar_writing.unwrap_or(0)))')],
          "guard weakened: compaction counts a columnar copy still being written as held (SPEC's planted defect for S-LOG-10)"),
    Plant("compact-behind-the-snapshot-on-its-way", "check --size=default",
          [(M, '|| to < s.snapshot_to)', '|| to < s.snapshot_to.max(s.snapshot_writing.unwrap_or(0)))')],
          "guard weakened: compaction counts a snapshot still being written as durable (S-LOG-10)"),
    Plant("snapshot-index-misses-its-newest-key", "check --size=default",
          [(M, "next.snapshot_keys = (0..to).map(", "next.snapshot_keys = (0..to.saturating_sub(1)).map(")],
          "a snapshot's dedup index drops the newest key it covers (S-COMMIT-03, S-LOG-10)"),
    Plant("history-window-one-tick-short", "check --size=default",
          [(M, "|| s.now >= s.truth[to as usize].at + self.size.window)", "|| s.now + 1 >= s.truth[to as usize].at + self.size.window)")],
          "bound: compaction takes an entry one tick before its window ends (S-LOG-10's window, S-READ-05)"),
    Plant("dedup-keeps-keys-past-the-window", "check --size=default",
          [(M, "found.filter(|position| s.now < s.truth[*position as usize].at + window)", "found.filter(|_| window > 0)")],
          "bound lifted: dedup answers a repeat from its first receipt past the window (S-COMMIT-03: past the window a repeat is new)"),
    Plant("wake-up-cleared-when-nothing-to-take", "check --size=default",
          [(M, """                let to = self.can_compact_to(s);
                if to == s.compacted_to {
                    return None;
                }
                next.compacted_to = to;
                next.wake_at = self.wake_for(&next, to);
            }
            // A load""", """                let to = self.can_compact_to(s);
                if to == s.compacted_to {
                    next.wake_at = None;
                    return Some(next);
                }
                next.compacted_to = to;
                next.wake_at = self.wake_for(&next, to);
            }
            // A load""")],
          "the author's early draft: a wake-up that finds nothing it can take yet clears itself (S-LOG-10, S-WORK-01)"),
    Plant("crash-loses-the-wake-up", "check --size=default",
          [(M, "                next.snapshot_writing = None;\n                next.columnar_writing = None;\n",
            "                next.snapshot_writing = None;\n                next.columnar_writing = None;\n                next.wake_at = None;\n")],
          "message dropped: a crash loses the wake-up, as if it lived in memory (S-LOG-10, S-WORK-01)"),
    Plant("wake-up-set-behind-the-newest-entry", "check --size=three-moves",
          [(M, """                if s.wake_at.is_none() {
                    next.wake_at = self.wake_for(&next, s.compacted_to);
                }""", """                next.wake_at = self.wake_for(&next, s.truth.len() as u8);""")],
          "reorder: each commit moves the wake-up to its own entry's window, not the oldest entry's (S-LOG-10's 'when its oldest entry passes the window')"),
    Plant("next-wake-up-set-from-before-the-compaction", "check --size=three-moves",
          [(M, """                next.compacted_to = to;
                next.wake_at = self.wake_for(&next, to);
            }
            // A load""", """                next.wake_at = self.wake_for(&next, s.compacted_to + 1);
                next.compacted_to = to;
            }
            // A load""")],
          "reorder: a wake-up sets the next one from the entry after the first it took, not the oldest left (S-LOG-10)"),
    Plant("a-load-never-compacts", "check --size=default",
          [(M, """            Step::CompactOnALoad => {
                let to = self.can_compact_to(s);
                if to == s.compacted_to {""", """            Step::CompactOnALoad => {
                let to = self.can_compact_to(s);
                if true || to == s.compacted_to {""")],
          "step taken out: a load does not compact, only a wake-up does (S-LOG-10: 'compaction runs when an actor next loads, or by a wake-up')"),
    Plant("a-wake-up-never-fires-a-load-does", "check --size=default",
          [(M, """                let at = s.wake_at?;
                if s.now < at {""", """                let at = s.wake_at?;
                if true || s.now < at {""")],
          "step taken out: no wake-up ever fires; only loads compact (S-LOG-10, B-07: an actor due for compaction is not idle)"),
]

PLANTS += [
    Plant("next-wake-up-skips-the-oldest-left", "check --size=three-moves",
          [(M, """                next.compacted_to = to;
                next.wake_at = self.wake_for(&next, to);
            }
            // A load""", """                next.compacted_to = to;
                next.wake_at = self.wake_for(&next, to + 1);
            }
            // A load""")],
          "reorder: after a wake-up the next is set for the entry after the oldest left, so it comes late (S-LOG-10)"),
    Plant("columnar-copy-counts-at-its-start", "check --size=default",
          [(M, """                next.columnar_writing = Some(s.truth.len() as u8);
            }""", """                next.columnar_writing = Some(s.truth.len() as u8);
                next.columnar_to = s.truth.len() as u8;
            }""")],
          "guard weakened: the columnar copy counts as held once its write begins, before it is sealed, and a crash leaves that (S-LOG-10: 'the columnar copy holds it')"),
]
