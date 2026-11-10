"""Plant round 3 on upload-held: plants by an agent that wrote none of this model, run by ../plant-round-3/plants.py.

Each plant is an exact edit of this model's source on a scratch copy, run at each size the README lists: the built sweep's
default, two-records and three-uploads, Sesh's pause, and the pause with a window. The pause size fails with no plant in, by
design (the README's P-1), so there a plant counts only by a property the control doesn't already fail. RESULTS-round-3.md
says what each found. Written before this model's own plants.py was read.
"""

SIZES = ["--size=default", "--size=two-records", "--size=three-uploads", "--size=pause", "--size=pause-and-a-window"]

KEEPS = '|| (answers && self.has("the_sweep_keeps_what_a_committed_move_names") && Upload::waits_on(s, one)))'
STORE = "next.unnamed.push(Unnamed { hash, uploaded: s.now, record });"

PLANTS = [
    Plant("control", "check", [], "no plant: every property holds at the built sweep's sizes, and P-1's two fail at pause", SIZES),
    Plant(
        "the-sweep-asks-the-log-by-hash-not-the-objects-actor",
        "check",
        [("src/model.rs", KEEPS, KEEPS.replace("Upload::waits_on(s, one)", "s.log.iter().any(|commit| commit.hash == one.hash)"))],
        "wrong rule: the sweep keeps an unnamed object while any commit in the app names its hash, not while its own actor's "
        "committed move waits, so another actor's never-committed upload of the same bytes stays for good (S-READ-08: bytes no "
        "committed move names are removed once the window has passed; an unnamed object is its actor's)",
        SIZES,
    ),
    Plant(
        "a-held-actor-answers-that-nothing-waits",
        "check",
        [("src/model.rs", KEEPS, KEEPS.replace("&& Upload::waits_on(s, one)", "&& !s.held && Upload::waits_on(s, one)"))],
        "wrong rule: under a hold an actor answers the sweep's ask from the pending work it would run now, which is none, so its "
        "committed bytes are swept (S-READ-08 as built: keep what a committed move waits to name; S-EVOLVE-15's default: outside "
        "work waits under a hold)",
        SIZES,
    ),
    Plant(
        "the-actor-answers-from-its-latest-commit-only",
        "check",
        [(
            "src/model.rs",
            KEEPS,
            KEEPS.replace(
                "Upload::waits_on(s, one)",
                "s.log.iter().rev().find(|commit| commit.record == one.record).is_some_and(|commit| commit.hash == one.hash)",
            ),
        )],
        "wrong rule: the actor answers from its record's current blob, its latest commit, so the bytes an earlier committed move "
        "named and hasn't moved yet are swept (S-READ-08: bytes count once a committed move names them; as built, keep what a "
        "committed move waits to name)",
        SIZES,
    ),
    Plant(
        "bytes-stored-under-the-first-actors-prefix",
        "check",
        [("src/model.rs", STORE, STORE.replace("uploaded: s.now, record }", "uploaded: s.now, record: 0 }"))],
        "wrong rule: every upload's bytes go under one actor's unnamed prefix, not under the actor its route runs on, so another "
        "actor's commit names bytes it doesn't hold (S-READ-08: a record names bytes it holds, L2-012's route; S-COMMIT-04: the "
        "actor the id names)",
        SIZES,
    ),
    Plant(
        "a-sweep-records-its-cutoff-as-its-time",
        "check",
        [("src/model.rs", "next.last_sweep = Some(s.now);", "next.last_sweep = Some(s.now.saturating_sub(self.size.window));")],
        "wrong rule: the sweep stores the cutoff it listed up to (now less a window) as when it ran, so the once-a-window guard lets "
        "it run again a tick later (S-READ-08: a sweep at most once per window, counted in B-07)",
        SIZES,
    ),
    Plant(
        "the-sweep-takes-only-what-is-a-tick-past-the-window",
        "check",
        [(
            "src/model.rs",
            "next.unnamed.retain(|one| (waits && s.now < one.uploaded + window) || self.keeps(s, one));",
            "next.unnamed.retain(|one| (waits && s.now <= one.uploaded + window) || self.keeps(s, one));",
        )],
        "wrong bound, the safe way: the sweep takes an object a tick after its window, not at its end (S-READ-08: removed once the "
        "dedup window has passed). A probe of how strict unnamed_bytes_do_not_stay_for_good is at the size's last tick",
        SIZES,
    ),
    Plant(
        "a-commit-goes-through-while-the-app-is-held",
        "check",
        [("src/model.rs", "if !Upload::runs(s, s.on_its_way[i].record) {", "if s.failed[s.on_its_way[i].record as usize] {")],
        "dropped guard: the naming move commits while the app is held (S-EVOLVE-15's default: moves are refused under a hold). A "
        "probe of what this model reads of the hold",
        SIZES,
    ),
    Plant(
        "a-recovery-loses-the-actors-moves-to-names",
        "check",
        [
            ("src/model.rs", "    pub resumed_at: Option<u8>,\n", "    pub resumed_at: Option<u8>,\n    pub forgotten: Vec<Commit>,\n"),
            ("src/model.rs", "            resumed_at: None,\n", "            resumed_at: None,\n            forgotten: vec![],\n"),
            (
                "src/model.rs",
                "next.failed[record as usize] = false;",
                "next.failed[record as usize] = false;\n                next.forgotten.extend(s.log.iter().filter(|commit| commit.record == record).cloned());",
            ),
            (
                "src/model.rs",
                "        for commit in &s.log {\n            steps.push(Step::MoveToItsName",
                "        for commit in s.log.iter().filter(|commit| !s.forgotten.contains(commit)) {\n            steps.push(Step::MoveToItsName",
            ),
        ],
        "missing step: an actor that recovers doesn't arm again the moves to names its commits before the failure left pending, "
        "so their bytes stay unnamed (S-READ-08: moved to their name as pending work behind a wake-up; S-WORK-01; S-TENANT-05)",
        SIZES,
    ),
]

# Written before the author's plants.py was read, and dropped once it was: each is the same edit in effect as one of the author's
# (named beside it), so it isn't run here. The harness reads PLANTS only. They ran once, in this round's first run, before the
# author's file was read: a-second-upload-of-the-same-bytes-keeps-the-first-time is second-upload-keeps-the-first-upload-time,
# a-read-serves-bytes-whose-move-is-still-on-its-way is read-serves-bytes-of-a-move-on-its-way, a-key-is-read-across-the-app
# is key-scoped-to-the-app.
DUPLICATES = [
    Plant(
        "a-second-upload-of-the-same-bytes-keeps-the-first-time",
        "check",
        [(
            "src/model.rs",
            STORE,
            "if !s.unnamed.iter().any(|one| one.hash == hash && one.record == record) {\n                    " + STORE + "\n                }",
        )],
        "wrong rule: storing bytes the actor already holds unnamed is put-if-absent, so the object keeps its first upload time and "
        "the sweep takes it under a move still inside its deadline (S-READ-08: bytes go first under an unnamed prefix with their "
        "upload time; the sweep waits out the window)",
        SIZES,
    ),
    Plant(
        "a-read-serves-bytes-whose-move-is-still-on-its-way",
        "check",
        [(
            "src/model.rs",
            'let gave = self.read_finds(s, hash) && (named || !self.has("served_only_when_a_commit_names_them"));',
            'let gave = self.read_finds(s, hash) && (named || s.on_its_way.iter().any(|one| one.hash == hash) || !self.has("served_only_when_a_commit_names_them"));',
        )],
        "dropped guard, narrowed: a read by hash serves bytes whose naming move is still on its way, as well as committed ones "
        "(S-READ-08: bytes count for nothing until a committed move names them, and are never readable before)",
        SIZES,
    ),
    Plant(
        "a-key-is-read-across-the-app",
        "check",
        [(
            "src/model.rs",
            "let earlier = s.log.iter().find(|commit| commit.key == one.key && commit.record == one.record);",
            "let earlier = s.log.iter().find(|commit| commit.key == one.key);",
        )],
        "wrong scope: the kernel dedups a key across the app, so another actor's write under a key already used elsewhere is taken "
        "as a repeat (S-COMMIT-03: a key is scoped to its actor, reused on another actor it is a different write)",
        SIZES,
    ),
]

# The findings of plants above (RESULTS-round-3.md), each as a change to this model run alone and with the plant it answers.
# 1. at_most_one_sweep_a_window reads swept_early, which the sweep's own step computes from the last_sweep its guard reads, so
#    a sweep that keeps that time wrong breaks the bound unseen. A ghost of when each sweep ran, kept apart, reads it.
SWEEP_GHOST = [
    (
        "src/model.rs",
        "    pub refused_for_another_actors_key: bool,\n}",
        "    pub refused_for_another_actors_key: bool,\n"
        "    /// Ghost (round 3): when the last sweep that took anything ran, kept apart from what the sweep's guard reads.\n"
        "    pub swept_at: Option<u8>,\n"
        "    /// Ghost (round 3): two sweeps ran inside one window.\n"
        "    pub two_sweeps_in_a_window: bool,\n}",
    ),
    (
        "src/model.rs",
        "            refused_for_another_actors_key: false,\n        }]",
        "            refused_for_another_actors_key: false,\n            swept_at: None,\n            two_sweeps_in_a_window: false,\n        }]",
    ),
    (
        "src/model.rs",
        "        let mut next = self.step(s, step)?;\n",
        "        let mut next = self.step(s, step)?;\n"
        "        if step == Step::Sweep {\n"
        "            next.two_sweeps_in_a_window |= s.swept_at.is_some_and(|at| s.now < at + self.size.window);\n"
        "            next.swept_at = Some(s.now);\n"
        "        }\n",
    ),
    (
        "src/props.rs",
        '        Property::sometimes("a_committed_upload_reads_before_its_move"',
        '        Property::always("no_two_sweeps_in_one_window", |_: &Upload, s: &State| !s.two_sweeps_in_a_window),\n'
        '        Property::sometimes("a_committed_upload_reads_before_its_move"',
    ),
]
CUTOFF = ("src/model.rs", "next.last_sweep = Some(s.now);", "next.last_sweep = Some(s.now.saturating_sub(self.size.window));")

# 2. unnamed_bytes_do_not_stay_for_good is read at rest, and the size's last tick is a rest time cannot pass, so bytes whose
#    window ends at that tick count as kept for good. Read with time able to go on one tick, a sweep a tick late passes and
#    one that keeps bytes for good still fails.
HORIZON = [(
    "src/props.rs",
    "s.unnamed.iter().all(|one| s.now < one.uploaded + m.size.window)",
    "s.unnamed.iter().all(|one| s.now < one.uploaded + m.size.window || (s.now == m.size.max_time && s.now == one.uploaded + m.size.window))",
)]
TICK_LATE = (
    "src/model.rs",
    "next.unnamed.retain(|one| (waits && s.now < one.uploaded + window) || self.keeps(s, one));",
    "next.unnamed.retain(|one| (waits && s.now <= one.uploaded + window) || self.keeps(s, one));",
)
BY_HASH = (
    "src/model.rs",
    KEEPS,
    KEEPS.replace("Upload::waits_on(s, one)", "s.log.iter().any(|commit| commit.hash == one.hash)"),
)

PLANTS += [
    Plant("finding-sweep-ghost-alone", "check", SWEEP_GHOST,
          "the finding's ghost and property, no plant: it must hold", SIZES),
    Plant("finding-sweep-ghost-with-the-cutoff-as-the-time", "check", SWEEP_GHOST + [CUTOFF],
          "a-sweep-records-its-cutoff-as-its-time against the ghost: it must be caught", SIZES),
    Plant("finding-horizon-with-a-tick-late-sweep", "check", HORIZON + [TICK_LATE],
          "the-sweep-takes-only-what-is-a-tick-past-the-window with the at-rest reading able to go on a tick: it must pass", SIZES),
    Plant("finding-horizon-with-the-sweep-asking-by-hash", "check", HORIZON + [BY_HASH],
          "the-sweep-asks-the-log-by-hash-not-the-objects-actor with that reading: it must still be caught", SIZES),
]
