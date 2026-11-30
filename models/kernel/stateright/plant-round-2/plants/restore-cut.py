"""restore-cut: S-LOG-12's restore from copies at a stated interval, each actor moved back as far as needed and no further."""

M = "src/model.rs"
P = "src/props.rs"
ANCHOR = '        Property::always("no_restored_move_rests_on_what_was_not_restored", no_restored_move_rests_on_what_was_not_restored),'

# The probe: what a loss costs, read from the logs, not from the copies' own record. Every commit made at a tick before a copy
# was taken came before that copy, so the copy must reach it.
LOSS_PROBE = [(P, ANCHOR,
               '        Property::always("probe_a_copy_reaches_every_move_before_it_was_taken", |_: &RestoreCut, s: &State| {\n'
               '            (0..s.copies.len()).all(|actor| {\n'
               '                let before = s.logs[actor].iter().filter(|commit| commit.at < s.copies[actor].taken_at).count();\n'
               '                before <= s.copies[actor].log_to as usize\n'
               '            })\n'
               '        }),\n' + ANCHOR)]

COPY = """                copy.log_to = length;
                copy.snapshot_to = length.min(copy.snapshot_to + 1).max(copy.snapshot_to);
                copy.taken_at = s.now;"""

COPY_DROPS_NEWEST = [(M, COPY, """                copy.log_to = length.saturating_sub(1).max(copy.log_to);
                copy.snapshot_to = copy.log_to.min(copy.snapshot_to + 1).max(copy.snapshot_to);
                copy.taken_at = s.now;""")]

COPY_RECORDED_NOT_STORED = [(M, COPY, """                if actor + 1 < self.size.actors {
                    copy.log_to = length;
                    copy.snapshot_to = length.min(copy.snapshot_to + 1).max(copy.snapshot_to);
                }
                copy.taken_at = s.now;""")]

PLANTS = [
    Plant("control", "check --size=default", [], "no plant"),
    Plant("control-erasure", "check --size=erasure", [], "no plant"),
    Plant("control-small", "check --size=small", [], "no plant"),
    Plant("control-bounds-lifted-time", "check --size=default --set MAX_TIME=3 --threads=4", [], "lift a bound: a third tick"),
    Plant("control-bounds-lifted-erasure", "check --size=erasure --set COMMITS=4 --set INTERVAL=2 --set MAX_TIME=3", [],
          "lift a bound: four commits, a wider interval, three ticks"),
    Plant("probe-holds", "check --size=default", LOSS_PROBE, "no plant: the proposed property holds on the model as it stands"),
    Plant("probe-holds-erasure", "check --size=erasure --set INTERVAL=2 --set MAX_TIME=3", LOSS_PROBE, "the same, wider"),
    Plant("restore-moves-back-in-one-pass", "check --size=default",
          [(M, "            if !moved {\n                break;\n            }", "            let _ = moved;\n            break;")],
          "bound: the move-back takes one pass over the actors, not as many as it needs (S-LOG-12, 'moved back as far as needed')"),
    Plant("restore-keeps-the-move-that-rests-on-nothing", "check --size=default",
          [(M, "                        if rests.at_position >= cut[rests.on_actor as usize] {\n                            cut[actor] = position as u8;",
            "                        if rests.at_position >= cut[rests.on_actor as usize] && position as u8 + 1 < cut[actor] {\n                            cut[actor] = position as u8 + 1;")],
          "off by one: a move-back stops one past the move that rests on what wasn't restored (S-LOG-12)"),
    Plant("restore-keeps-a-move-resting-on-the-cut-itself", "check --size=default",
          [(M, "                        if rests.at_position >= cut[rests.on_actor as usize] {",
            "                        if rests.at_position > cut[rests.on_actor as usize] {")],
          "guard weakened: a move resting on the position just past the other actor's cut is kept (S-LOG-12)"),
    Plant("restore-moves-back-to-the-last-offender-first", "check --size=default",
          [(M, "                            cut[actor] = position as u8;\n                            moved = true;\n                            break;",
            "                            cut[actor] = position as u8;\n                            moved = true;")],
          "reorder: within an actor the move-back lands on its last offending move first, then goes on"),
    Plant("copy-drops-its-newest-entry", "check --size=default", COPY_DROPS_NEWEST,
          "message dropped: a copy leaves out the newest entry of the log it copies (S-LOG-12, 'loses at most the moves since the last copy')"),
    Plant("copy-drops-its-newest-entry+probe", "check --size=default", COPY_DROPS_NEWEST + LOSS_PROBE, "the same, with the probe"),
    Plant("copy-recorded-but-not-stored", "check --size=default", COPY_RECORDED_NOT_STORED,
          "message dropped: the last actor's copy is recorded as taken, and nothing new of its log is stored (S-LOG-12)"),
    Plant("copy-recorded-but-not-stored+probe", "check --size=default", COPY_RECORDED_NOT_STORED + LOSS_PROBE, "the same, with the probe"),
    Plant("schedule-watches-one-actors-copy", "check --size=default",
          [(M, "let overdue = s.copies.iter().any(|copy| s.now + 1 - copy.taken_at > self.size.interval);",
            "let overdue = s.copies.iter().take(1).any(|copy| s.now + 1 - copy.taken_at > self.size.interval);")],
          "guard weakened: the copy schedule watches only the first actor's copy (SPEC's variant: copy less often than the interval)"),
    Plant("schedule-one-tick-late", "check --size=default",
          [(M, "let overdue = s.copies.iter().any(|copy| s.now + 1 - copy.taken_at > self.size.interval);",
            "let overdue = s.copies.iter().any(|copy| s.now - copy.taken_at > self.size.interval);")],
          "bound off by one: a copy may be one tick past the interval (S-LOG-12)"),
    Plant("restore-reads-the-snapshot-on-one-actor", "check --size=default",
          [(M, "        s.copies.iter().map(|copy| if self.has(\"the_copy_holds_the_log_past_its_snapshot\") { copy.log_to } else { copy.snapshot_to }).collect()",
            "        s.copies.iter().enumerate().map(|(actor, copy)| if self.has(\"the_copy_holds_the_log_past_its_snapshot\") && actor > 0 { copy.log_to } else { copy.snapshot_to }).collect()")],
          "SPEC's planted defect on one actor: the first actor's copy is read to its snapshot, not its log (v1's stale restore)"),
]
