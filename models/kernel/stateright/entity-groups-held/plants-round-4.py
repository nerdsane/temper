"""Plant round 4 on entity-groups-held, run by ../plant-round-4/plants.py.

These are round 4's plants. Each was described by an agent that saw only this model's property list and SPEC rows, never its
code; those descriptions (round4-plants/entity-groups-held.md) are the source RESULTS-round-4.md cites. The edits below are a
second agent's, who kept to the descriptions: each makes the model do the wrong thing its description says and nothing else.
A description the model as it stands can't express is in NOT_EXPRESSIBLE, with what the model lacks.
"""

SIZES = ["--size=default", "--size=small", "--size=long"]

M = "src/model.rs"

PLANTS = [
    Plant("control", "check", [], "no plant", SIZES),
    Plant(
        "a-childs-own-part-may-hold-a-dot",
        "check",
        [(M, """        if part.contains('.') && self.has("an_own_part_holds_no_dot") {
            return None;
        }
""", """        // An own part is taken as given, a dot in it included.
""")],
        "S-COMMIT-04's default (an own part may not hold a dot), S-IR-05: a child's making accepts an own part with a dot, so "
        "its whole id, parsed from the right, names another root",
        SIZES,
    ),
]

NOT_EXPRESSIBLE = [
    ("a-copy-of-a-make-is-decided-again",
     "No make messages, receiver dedup index, lost answers or redelivered copies (lost copies are left to `messages`), and "
     "no sender journal."),
    ("there-already-takes-the-senders-rejection-path",
     "No make if missing, and no sender with declared paths."),
    ("a-make-names-its-actor-by-id-alone",
     "No id names records of two types at any size (roots a, a.b, ab; children root.part with parts x, y, b.x), so a make "
     "can't meet another type's record under its id."),
    ("a-conflict-names-a-holder-the-caller-may-not-read",
     "No read permission: every caller may read every holder (the README leaves out who may read what)."),
    ("an-idless-create-draws-a-fresh-id-each-attempt",
     "No create without an id: Open takes the caller's root id, and there is no idempotency key, retry or lost answer."),
    ("a-claim-is-released-at-its-deadline-while-its-move-can-commit",
     "No claim protocol: the registry takes a value in the spawn's one step, with no deadline, release, abandon record or "
     "late commit (claims are left to `claims`)."),
]
