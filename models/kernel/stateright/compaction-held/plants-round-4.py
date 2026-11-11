"""Plant round 4 on compaction-held, run by ../plant-round-4/plants.py.

These are round 4's plants. Each was described by an agent that saw only this model's property list and SPEC rows, never its
code; those descriptions (round4-plants/compaction-held.md) are the source RESULTS-round-4.md cites. The edits below are a
second agent's, who kept to the descriptions: each makes the model do the wrong thing its description says and nothing else.
A description the model as it stands can't express is in NOT_EXPRESSIBLE, with what the model lacks.
"""

SIZES = ["--size=default", "--size=three-moves"]

M = "src/model.rs"

PLANTS = [
    Plant("control", "check", [], "no plant", SIZES),
    # Compaction here leaves the dedup index as it is and the window is read at the lookup, so at the boundary tick the
    # inclusive lookup finds the key and answers from its first receipt, where compaction's reading says it is past the window.
    Plant(
        "compaction-and-dedup-disagree-on-the-windows-last-tick",
        "check",
        [(M, "found.filter(|position| s.now < s.truth[*position as usize].at + window)",
          "found.filter(|position| s.now <= s.truth[*position as usize].at + window)")],
        "S-LOG-10 as decision 157 reads it, S-COMMIT-03 (one window dedup shares): compaction counts an entry past its window "
        "at now >= at + window, and the dedup lookup counts now == at + window as inside it",
        SIZES,
    ),
]

NOT_EXPRESSIBLE = [
    ("a-snapshots-dedup-index-keeps-no-fingerprint",
     "A write is its key alone, with no action, params or principal, so a same-key write is always a true repeat (Repeat), "
     "and the index keeps (key, position) with no fingerprint to drop."),
    ("a-history-page-is-cut-at-the-logs-start-not-the-windows-edge",
     "No history pages: ReadHistory reads only whether an in-window move is still in the log, with no page edge, "
     "end-of-window mark or stated reach, and no read of past-window entries."),
    ("a-second-compaction-in-a-period-rewrites-its-sealed-object",
     "The columnar copy is one prefix of the log, [0, columnar_sealed_to), written by its own steps apart from compaction, "
     "with no period and no lower bound, so a write holding only one pass's entries can't be said."),
    ("a-dedup-entry-carried-in-a-snapshot-takes-the-snapshots-time",
     "An index entry is (key, position) and takes its time from the commit at that position; neither an index entry nor a "
     "snapshot has a time of its own to set."),
    ("the-compaction-wake-up-is-set-in-a-later-transaction",
     "A commit and its wake-up are one step (Commit sets wake_at), and wake_at is durable across a crash: there is no "
     "separate arming step, and no pending arm a crash could drop."),
    ("compaction-trusts-a-snapshot-another-life-stored",
     "One holder at a time: a crash ends the snapshot in flight, no replaced holder stores a late snapshot, and every "
     "snapshot is a prefix of the one history, so there is no other life's snapshot to trust."),
]
