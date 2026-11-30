"""Plant round 4 on permitted-follow-ons-held, run by ../plant-round-4/plants.py.

These are round 4's plants. Each was described by an agent that saw only this model's property list and SPEC rows, never its
code; those descriptions (round4-plants/permitted-follow-ons-held.md) are the source RESULTS-round-4.md cites. The edits are a
second agent's, who kept to the descriptions. None of the seven can be expressed in this model as it stands, so PLANTS holds
only the control, and NOT_EXPRESSIBLE says what the model lacks for each.
"""

SIZES = ["--size=default", "--size=revocation", "--size=comes-back"]

PLANTS = [
    Plant("control", "check", [], "no plant", SIZES),
]

NOT_EXPRESSIBLE = [
    ("a-recovered-timer-fires-as-the-platform",
     "No restart or failover between arming and firing, and no platform identity: a follow-on acts as Owner or Member, who "
     "armed it."),
    ("a-later-move-overwrites-the-timers-armer",
     "No move on the record in its armed status but the fire: Arm needs Idle, and grant changes are not moves on the record."),
    ("a-refused-fire-takes-another-follow-ons-path",
     "One follow-on and one declared path a bundle; no status has two follow-ons."),
    ("a-fire-is-decided-under-the-bundle-that-armed-it",
     "One bundle a run, and no deploy between arming and firing (the README: the policy doesn't change between them)."),
    ("a-fire-reads-a-grant-not-yet-committed",
     "A grant given back is one step (GiveBack), with no commit apart from its decision and no failure between them."),
    ("admission-explores-one-move-deep",
     "Admission is a check of a bundle's arm and pass statements, not a search of states, and every bundle's timer state is "
     "one move (Arm) from Idle; nothing is two moves deep."),
    ("a-fire-that-committed-fires-again-after-a-crash",
     "No crash, and the fire is one step that moves the record out of Armed; there is no timer to clear apart from it."),
]
