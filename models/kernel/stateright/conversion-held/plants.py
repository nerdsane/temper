#!/usr/bin/env -S python3 -I
"""The second plant round's plants on ../conversion (../plant-round-2/plants/conversion.py), each aimed at this model, run by the
round's own harness (../plant-round-2/plants.py): each plant is the same exact edit to a scratch copy of models/kernel/stateright, so
no model's folder changes, and each property that fails is searched again for its shortest run. RESULTS.md says what each found. On a
workspace, never on the laptop:

    python3 -I models/kernel/stateright/conversion-held/plants.py [plant name ...]
    python3 -I models/kernel/stateright/conversion-held/plants.py --list

PLANT_HARNESS names another copy of the harness.

A plant's text is the round's, and occurs once in this model too: what this model added sits beside the lines they edit. The round's
`+probe` rows and `probe-holds` are not here: each probe is a property of this model now, under the name RESULTS.md gives, so the plain
plant reads it, and `probe-declared-states` is the plain control. A plant that only worked because a check was missing here is also
run with this model's check weakened, as `<plant>-unguarded`; the plants after the round's are this model's own, aimed at what it added.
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
CHECKED = "a_version_is_checked_against_the_old"

DROPS_TIMER_ACTION = [(M, "shipped: Conversion::To(Status::Paid), timer_action: Conversion::To(Status::Paid) },",
                       "shipped: Conversion::To(Status::Paid), timer_action: Conversion::Unmapped },")]
# This model's admission, which the round's model didn't have at a deploy, weakened to read only the statuses, not the timer's action.
ADMISSION_MISSES_THE_TIMER = [(M, "old.states.iter().all(|status| lands(Self::one_step(new, *status))) && lands(new.timer_action)",
                               "old.states.iter().all(|status| lands(Self::one_step(new, *status)))")]
FIRE_EARLY = [(M, """                if quarantined && self.has("quarantine_holds_timers") {
                    return None;
                }
                if behind && !quarantined {""", """                if quarantined && self.has("quarantine_holds_timers") {
                    return None;
                }
                if false && behind && !quarantined {""")]
INTENT_EARLY = [(M, """                    return Some(next);
                }
                if behind && !quarantined {""", """                    return Some(next);
                }
                if false && behind && !quarantined {""")]
INTENT_WAITS = [(M, """                if quarantined && self.has("quarantine_refuses_intents") {
                    next.intent_pending = false;
                    next.log.push(Row::IntentRefused);
                    return Some(next);
                }""", """                if quarantined && self.has("quarantine_refuses_intents") {
                    return None;
                }""")]
WRONG_CONVERTER = [(M, """                let (reached, status) = if self.has("each_converter_in_turn") {
                    Self::converted(s, target)?""", """                let (reached, status) = if self.has("each_converter_in_turn") {
                    match Self::one_step(&s.deployed[served as usize], s.status) {
                        Conversion::To(status) => (target, status),
                        Conversion::Quarantine => (target, Status::Quarantined),
                        Conversion::Unmapped => return None,
                    }""")]

PLANTS = [
    Plant("control", "check --size=default", [], "no plant (the round's probe-holds and probe-declared-states: every probe is a property here)"),
    Plant("control-stranding", "check --size=stranding", [], "no plant, at the size that offers a stranding version"),
    Plant("control-bounds-lifted", "check --size=default --set MOVES=4", [], "lift a bound: four moves"),
    Plant("version-drops-the-timers-action", "check --size=default", DROPS_TIMER_ACTION,
          "guard weakened: version 1 drops the timer's action (S-EVOLVE-02: 'a pending timer or intent names an action the new version lacks'). Here admission reads the timer's action at the deploy, so this is a version admission refuses"),
    Plant("version-drops-the-timers-action-unguarded", "check --size=default", DROPS_TIMER_ACTION + ADMISSION_MISSES_THE_TIMER,
          "the same, with this model's admission weakened to read only the statuses, so admission lets it through, as the round's plant did on ../conversion"),
    Plant("version-drops-the-timers-action-without-admission", f"check --size=default --without={CHECKED}", DROPS_TIMER_ACTION,
          "the same, with the admission rule out altogether"),
    Plant("a-fire-on-a-record-not-yet-converted", "check --size=default", FIRE_EARLY,
          "reorder: a timer fires before its record's conversion, so the served version handles an old version's state (S-EVOLVE-10: 'handled by the served version as its converter maps it')"),
    Plant("an-intent-applied-before-its-records-conversion", "check --size=default", INTENT_EARLY,
          "reorder: an intent is applied before its record's conversion (S-EVOLVE-10)"),
    Plant("an-intent-to-a-quarantined-record-waits", "check --size=default", INTENT_WAITS,
          "guard weakened: an intent to a quarantined record waits for its release instead of being refused (S-EVOLVE-15: 'refuses every intent or message addressed to it ... with a typed reason naming Quarantine')"),
    Plant("a-held-outcome-is-not-journaled", "check --size=default",
          [(M, """                if quarantined {
                    next.log.push(Row::OutcomeHeld);
                }""", """                if quarantined {
                    let _ = Row::OutcomeHeld;
                }""")],
          "message dropped: an outcome for a quarantined record is taken and not journaled (S-EVOLVE-15: 'journaled and held')"),
    Plant("a-conversion-applies-the-served-versions-converter", "check --size=default", WRONG_CONVERTER,
          "guard weakened: a conversion logged one version at a time applies the served version's converter, not the next version's (S-EVOLVE-10: 'through each later version's converter in turn')"),
    Plant("a-conversions-row-is-lost", "check --size=default",
          [(M, "                next.log.push(Row::Converted { from_version: s.written_under, to_version: reached, to: status });\n", "")],
          "message dropped: a conversion changes the record and journals nothing (S-EVOLVE-10, 'its own journaled move')"),
    Plant("a-release-keeps-the-records-old-version", "check --size=default",
          [(M, """                next.status = to;
                next.written_under = served;
                next.log.push(Row::Released { to, version: served });""", """                next.status = to;
                next.log.push(Row::Released { to, version: s.written_under });""")],
          "guard weakened: a release journals the record under the version it was quarantined under, not the served one (S-EVOLVE-15: 'only into a valid state of the served bundle')"),
    # This model's own, aimed at what it added for CV-4: the declared states.
    Plant("a-move-writes-a-state-its-version-lacks", "check --size=default",
          [(M, "if from != Status::Quarantined && !(Self::holds(version, from) && Self::holds(version, to)) {",
            "if false && from != Status::Quarantined && !(Self::holds(version, from) && Self::holds(version, to)) {")],
          "guard out: a move's table isn't drawn from its version's declared states, as in ../conversion, so version 1 ships and version 2 pays (S-EVOLVE-02, S-IR-01)"),
    Plant("a-converter-lands-where-its-version-declares-nothing", "check --size=default",
          [(M, "            Conversion::To(status) => Self::holds(new, status),", "            Conversion::To(_) => true,"),
           (M, "paid: Conversion::To(Status::Paid), shipped: Conversion::To(Status::Paid), timer_action: Conversion::To(Status::Paid) },",
            "paid: Conversion::To(Status::Paid), shipped: Conversion::To(Status::Shipped), timer_action: Conversion::To(Status::Paid) },")],
          "guard weakened: admission takes any converter target, and version 1's converter keeps Shipped, which version 1 doesn't declare (S-EVOLVE-02: 'after conversion its state is not declared')"),
]

if __name__ == "__main__":
    harness.STATERIGHT = HERE.parent
    harness.load = lambda model: sys.modules[__name__]
    sys.argv[1:1] = [HERE.name]
    harness.main()
