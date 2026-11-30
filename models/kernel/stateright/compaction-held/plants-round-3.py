"""Plant round 3 on compaction-held: plants by an agent that wrote none of this model, run by ../plant-round-3/plants.py.

Each plant is an exact edit of this model's source on a scratch copy, run at each size the README lists. RESULTS-round-3.md
says what each found. Written before this model's own plants.py was read (its RESULTS.md, which names that file's plants,
was read for its results).
"""

SIZES = ["--size=default", "--size=three-moves"]

LOAD = """            Step::Load => {
                let to = self.can_compact_to(s);
"""

PLANTS = [
    Plant("control", "check", [], "no plant: every property holds and every witness is reached", SIZES),
    Plant(
        "a-load-takes-one-entry-at-a-time",
        "check",
        [("src/model.rs", LOAD, LOAD.replace("self.can_compact_to(s);", "self.can_compact_to(s).min(s.compacted_to + 1);"))],
        "wrong rule: a load compacts only the oldest entry it may, not all of them (S-LOG-10: compaction runs when an actor next "
        "loads; the load path written as one entry per load)",
        SIZES,
    ),
    Plant(
        "a-new-snapshot-indexes-only-what-it-adds",
        "check",
        [(
            "src/model.rs",
            "next.snapshot_keys = (0..to).map(|i| (s.truth[i as usize].key, i)).collect();",
            "next.snapshot_keys = (s.snapshot_stored_to..to).map(|i| (s.truth[i as usize].key, i)).collect();",
        )],
        "wrong rule: a snapshot's dedup index holds only the keys of the entries it adds past the last stored snapshot, so keys the "
        "old index held and the new snapshot covers are lost while still in their window (S-COMMIT-03, S-LOG-10: the snapshot keeps "
        "the index for the window)",
        SIZES,
    ),
    Plant(
        "a-crash-forgets-the-snapshots-index",
        "check",
        [("src/model.rs", "next.crashes += 1;", "next.crashes += 1;\n                next.snapshot_keys.clear();")],
        "missing durability: the dedup index is the holder's memory, not the stored snapshot's, so a crash loses it while the stored "
        "snapshot still covers the positions (S-COMMIT-03: decided from the dedup index of the actor's log; S-LOG-10)",
        SIZES,
    ),
    Plant(
        "the-index-keeps-a-keys-first-receipt",
        "check",
        [
            (
                "src/model.rs",
                "let in_tail = s.truth.iter().enumerate().skip(from).filter(|(_, entry)| entry.key == key).map(|(i, _)| i as u8).last();",
                "let in_tail = s.truth.iter().enumerate().skip(from).filter(|(_, entry)| entry.key == key).map(|(i, _)| i as u8).next();",
            ),
            (
                "src/model.rs",
                "let in_index = s.snapshot_keys.iter().filter(|(k, _)| *k == key).map(|(_, position)| *position).last();",
                "let in_index = s.snapshot_keys.iter().filter(|(k, _)| *k == key).map(|(_, position)| *position).next();",
            ),
        ],
        "wrong rule: dedup finds a key's first entry, not its latest, so a key committed again past its window is decided by its old, "
        "expired receipt and commits a third time inside the new window (S-COMMIT-03: a key that commits again after its window)",
        SIZES,
    ),
    Plant(
        "compaction-waits-a-tick-past-the-window",
        "check",
        [(
            "src/model.rs",
            "|| s.now >= s.truth[to as usize].at + self.size.window)",
            "|| s.now > s.truth[to as usize].at + self.size.window)",
        )],
        "wrong bound, the safe way: compaction takes an entry a tick after its window ends, not at its end (S-LOG-10: compaction runs "
        "at the load or the wake-up set when the oldest entry passes the window). A probe of how strict the liveness properties are",
        SIZES,
    ),
    Plant(
        "a-load-ignores-the-window",
        "check",
        [(
            "src/model.rs",
            LOAD,
            """            Step::Load => {
                let mut to = s.compacted_to;
                while (to as usize) < s.truth.len() && to < s.snapshot_to && to < s.columnar_to {
                    to += 1;
                }
""",
        )],
        "dropped guard on one path: the load's compaction checks the snapshot and the copy but not the window, the wake-up's keeps "
        "all three (S-LOG-10, decision 157's reading: no entry leaves the log before its window ends; S-READ-05)",
        SIZES,
    ),
    Plant(
        "a-snapshot-names-the-length-at-its-finish",
        "check",
        [("src/model.rs", "let to = s.snapshot_writing?;", "s.snapshot_writing?;\n                let to = s.truth.len() as u8;")],
        "wrong rule: a stored snapshot names the log's length when its write finished, not the position it folded when it began, so "
        "it claims entries committed during its write (S-LOG-10: compaction only once a durable snapshot covers the position; "
        "section 4: every snapshot names the log position it reflects)",
        SIZES,
    ),
    Plant(
        "the-copy-names-the-length-at-its-seal",
        "check",
        [("src/model.rs", "let to = s.columnar_writing?;", "s.columnar_writing?;\n                let to = s.truth.len() as u8;")],
        "wrong rule: the sealed columnar copy names the log's length at its seal, not what it copied, so it claims entries committed "
        "during its write (S-LOG-10: compaction only once the columnar copy holds the entry)",
        SIZES,
    ),
    Plant(
        "a-load-clears-the-wake-up",
        "check",
        [(
            "src/model.rs",
            "next.wake_at = self.wake_for(&next, to);\n                next.a_load_compacted = true;",
            "next.wake_at = None;\n                next.a_load_compacted = true;",
        )],
        "missing step: a load that compacts clears the wake-up and sets none for the oldest entry left, so an actor that goes idle "
        "after the load keeps entries past their window (S-LOG-10, S-WORK-01, B-07: an actor due for compaction is not idle)",
        SIZES,
    ),
    Plant(
        "a-repeat-reads-the-tail-past-the-snapshot-on-its-way",
        "check",
        [(
            "src/model.rs",
            "let from = s.snapshot_to.max(s.compacted_to) as usize;",
            "let from = s.snapshot_writing.unwrap_or(s.snapshot_to).max(s.compacted_to) as usize;",
        )],
        "wrong rule: dedup reads the log only past the snapshot being written, whose index isn't stored yet, so a repeat of a key "
        "it covers is missed (S-COMMIT-03: a repeat returns the first receipt; S-LOG-10)",
        SIZES,
    ),
    Plant(
        "a-load-compacts-behind-the-snapshot-on-its-way",
        "check",
        [(
            "src/model.rs",
            LOAD,
            """            Step::Load => {
                let covered = s.snapshot_writing.unwrap_or(s.snapshot_to);
                let mut to = s.compacted_to;
                while (to as usize) < s.truth.len() && to < covered && to < s.columnar_to && s.now >= s.truth[to as usize].at + self.size.window {
                    to += 1;
                }
""",
        )],
        "dropped guard on one path: the load counts the snapshot being written as durable, the wake-up waits for it to be stored "
        "(S-LOG-10: only once a durable snapshot covers its position)",
        SIZES,
    ),
]

# The finding of the two plants above that nothing catches (RESULTS-round-3.md): a snapshot or a copy is known here only by the
# position it names, so one that names more than it folded is a state the model already reaches by a later start. These add a
# ghost of what each write read when it began, and a property each that reads the ghost; run alone (they must hold) and with
# each plant (they must catch it).
GHOSTS = [
    (
        "src/model.rs",
        "    pub a_load_compacted: bool,\n}",
        "    pub a_load_compacted: bool,\n"
        "    /// Ghost (round 3): the log's length when the snapshot being written began, which is what it folds.\n"
        "    pub snapshot_folding: Option<u8>,\n"
        "    /// Ghost (round 3): what the stored snapshot folded.\n"
        "    pub snapshot_holds_to: u8,\n"
        "    /// Ghost (round 3): the log's length when the copy being written began, which is what it copies.\n"
        "    pub columnar_copying: Option<u8>,\n"
        "    /// Ghost (round 3): what the sealed copy holds.\n"
        "    pub columnar_holds_to: u8,\n}",
    ),
    (
        "src/model.rs",
        "            a_load_compacted: false,\n        }]",
        "            a_load_compacted: false,\n"
        "            snapshot_folding: None,\n            snapshot_holds_to: 0,\n"
        "            columnar_copying: None,\n            columnar_holds_to: 0,\n        }]",
    ),
    ("src/model.rs", "next.snapshot_writing = Some(s.truth.len() as u8);",
     "next.snapshot_writing = Some(s.truth.len() as u8);\n                next.snapshot_folding = Some(s.truth.len() as u8);"),
    ("src/model.rs", "next.snapshot_stored_to = to;",
     "next.snapshot_stored_to = to;\n                next.snapshot_holds_to = s.snapshot_folding.unwrap_or(s.snapshot_holds_to);\n"
     "                next.snapshot_folding = None;"),
    ("src/model.rs", "next.columnar_writing = Some(s.truth.len() as u8);",
     "next.columnar_writing = Some(s.truth.len() as u8);\n                next.columnar_copying = Some(s.truth.len() as u8);"),
    ("src/model.rs", "next.columnar_sealed_to = to;",
     "next.columnar_sealed_to = to;\n                next.columnar_holds_to = s.columnar_copying.unwrap_or(s.columnar_holds_to);\n"
     "                next.columnar_copying = None;"),
    ("src/model.rs", "next.crashes += 1;",
     "next.crashes += 1;\n                next.snapshot_folding = None;\n                next.columnar_copying = None;"),
    (
        "src/props.rs",
        '        Property::sometimes("an_entry_goes_behind_both"',
        '        Property::always("a_stored_snapshot_holds_what_it_names", |_: &Compaction, s: &State| {\n'
        "            s.snapshot_stored_to <= s.snapshot_holds_to\n"
        "        }),\n"
        '        Property::always("the_sealed_copy_holds_what_it_names", |_: &Compaction, s: &State| {\n'
        "            s.columnar_sealed_to <= s.columnar_holds_to\n"
        "        }),\n"
        '        Property::sometimes("an_entry_goes_behind_both"',
    ),
]

OVER_SNAPSHOT = ("src/model.rs", "let to = s.snapshot_writing?;", "s.snapshot_writing?;\n                let to = s.truth.len() as u8;")
OVER_COPY = ("src/model.rs", "let to = s.columnar_writing?;", "s.columnar_writing?;\n                let to = s.truth.len() as u8;")

PLANTS += [
    Plant("finding-ghosts-alone", "check", GHOSTS,
          "the finding's proposed ghosts and two properties, no plant: they must hold, and the state count is the control's", SIZES),
    Plant("finding-ghosts-with-a-snapshot-named-at-its-finish", "check", GHOSTS + [OVER_SNAPSHOT],
          "a-snapshot-names-the-length-at-its-finish against the finding's ghost: it must be caught", SIZES),
    Plant("finding-ghosts-with-the-copy-named-at-its-seal", "check", GHOSTS + [OVER_COPY],
          "the-copy-names-the-length-at-its-seal against the finding's ghost: it must be caught", SIZES),
]
