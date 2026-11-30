"""Plant round 4 on upload-held, run by ../plant-round-4/plants.py.

These are round 4's plants. Each was described by an agent that saw only this model's property list and SPEC rows, never its
code; those descriptions (round4-plants/upload-held.md) are the source RESULTS-round-4.md cites. The edits below are a second
agent's, who kept to the descriptions: each makes the model do the wrong thing its description says and nothing else. A
description the model as it stands can't express is in NOT_EXPRESSIBLE, with what the model lacks.
"""

SIZES = ["--size=default", "--size=two-records", "--size=three-uploads", "--size=pause", "--size=pause-and-a-window"]
# The sizes whose sweep asks each old object's actor (the sweep as built); the pauses ask no one.
ASKS = ["--size=default", "--size=two-records", "--size=three-uploads"]

M = "src/model.rs"

SWEEP_RETAIN = "                next.unnamed.retain(|one| (waits && s.now < one.uploaded + window) || self.keeps(s, one));"

PLANTS = [
    Plant("control", "check", [], "no plant", SIZES),
    Plant(
        "the-actor-answers-by-what-its-record-names-now",
        "check",
        [(M, '|| (answers && self.has("the_sweep_keeps_what_a_committed_move_names") && Upload::waits_on(s, one)))',
          """|| (answers
                    && self.has("the_sweep_keeps_what_a_committed_move_names")
                    // The actor answers from what its record names now: the hash its latest commit put in the field.
                    && s.log.iter().rev().find(|commit| commit.record == one.record).is_some_and(|commit| commit.hash == one.hash)))""")],
        "S-READ-08 (the sweep asks whether a committed move names the object): the actor answers by its record's current "
        "value, so a committed upload replaced by a second before its move to its name is swept",
        ASKS,
    ),
    # Only the sweep as built asks actors, and only with two records are objects after a failed actor's another actor's.
    # The model counts a sweep only when it takes something, so a sweep that stops before taking anything spends no window.
    Plant(
        "the-sweep-stops-at-the-first-actor-that-does-not-answer",
        "check",
        [(M, SWEEP_RETAIN, """                // In listing order: at the first old object whose actor doesn't answer, it keeps that object and stops.
                let mut stopped = false;
                next.unnamed.retain(|one| {
                    let young = waits && s.now < one.uploaded + window;
                    if !stopped && !young && s.failed[one.record as usize] {
                        stopped = true;
                    }
                    stopped || young || self.keeps(s, one)
                });""")],
        "S-TENANT-05 (a failure never delays serving another actor), S-READ-08: the sweep stops at the first old object whose "
        "actor doesn't answer, keeping every object listed after it, other actors' included, until a later sweep",
        ["--size=two-records"],
    ),
    Plant(
        "the-sweep-takes-an-object-one-tick-before-its-window-ends",
        "check",
        [(M, SWEEP_RETAIN,
          "                next.unnamed.retain(|one| (waits && s.now < one.uploaded + window - 1) || self.keeps(s, one));")],
        "S-READ-08 (removed once the dedup window has passed): the sweep counts an object past its window one tick early, at "
        "uploaded + window - 1",
        SIZES,
    ),
]

NOT_EXPRESSIBLE = [
    ("a-failed-actors-typed-status-counts-as-not-named",
     "A failed actor here doesn't answer at all: there is no typed failure reply apart from silence, so the line the defect "
     "draws between the two can't be drawn. Written anyway, it would be the races run without "
     "the_sweep_keeps_what_an_unanswering_actor_holds."),
    ("the-actor-matches-an-old-object-by-its-hash",
     "An unnamed object has no upload identity apart from its hash, time and actor, and the actor's answer already reads by "
     "(actor, hash) (waits_on); the move to the name takes every unnamed copy of that hash on its actor, so no copy of "
     "identical bytes stays unnamed for good."),
    ("the-move-to-name-wake-up-is-armed-after-the-naming-commit",
     "No wake-up state and no crash or takeover of the holder: a commit's move to its name is enabled from the log itself, "
     "whenever its actor runs."),
    ("a-retry-with-other-bytes-under-one-key-gets-the-first-receipt",
     "A move under a used key ends with no commit whether it is a repeat or a conflict, and the model keeps no answer to the "
     "caller, so a first receipt in place of a conflict changes nothing it holds."),
]
