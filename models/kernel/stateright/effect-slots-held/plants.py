#!/usr/bin/env -S python3 -I
"""The second plant round's plants on ../effect-slots (../plant-round-2/plants/effect-slots.py), each aimed at this model, run by
the round's own harness (../plant-round-2/plants.py): each plant is the same exact edit to a scratch copy of
models/kernel/stateright, so no model's folder changes, and each property that fails is searched again for its shortest run.
RESULTS.md says what each found. On a workspace, never on the laptop:

    python3 -I models/kernel/stateright/effect-slots-held/plants.py [plant name ...]
    python3 -I models/kernel/stateright/effect-slots-held/plants.py --list

PLANT_HARNESS names another copy of the harness.

A plant's text is the round's where this model's text is the same. Where this model changed the text a plant edits (the journal
keeps an unknown apart from an end, each with the lives that began and ended it, and three guards are rules now), the plant makes
the same change to the new text, and its `aims` says so. The round's `+probe` rows and `probes-hold` are not here: each probe is
a property of this model now, under the name RESULTS.md gives, so the plain plant reads it, and `control-bounds-lifted` is the
round's `probes-hold` size with them in.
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
INTENT = "        let from_its_intent = s.effects[effect as usize] == Standing::Waiting;\n"
CRASH = """                next.crashes += 1;
                next.life += 1;"""


def begins(extra):
    """The round's edits of Begin's guard, said on this model's `from_its_intent`."""
    return (M, INTENT, f"        let from_its_intent = s.effects[effect as usize] == Standing::Waiting || ({extra});\n")


def crash_turns(waiting_of, into):
    return (M, CRASH, CRASH + f"""
                for (i, one) in next.effects.iter_mut().enumerate() {{
                    if *one == Standing::Waiting && {waiting_of} {{
                        let _ = i;
                        *one = {into};
                    }}
                }}""")


# The lost intent ends as heard by the life it was lost under, so only ES-1's property, not ES-4's, can read it.
LOST = "Standing::Ended { began: s.life, by: s.life }"
DROP_INTENT = crash_turns("true", LOST)
DROP_CHILD_INTENT = crash_turns("self.size.effects[i] == Record::Child", LOST)
FORGET_INTENT = crash_turns("true", "Standing::NotAsked")
BEGIN_UNASKED = begins("s.effects[effect as usize] == Standing::NotAsked")
BEGIN_AGAIN = begins("s.effects[effect as usize].over() && s.started.iter().filter(|x| **x == effect).count() < 2")
CHILD_BEGINS_UNASKED = begins("s.effects[effect as usize] == Standing::NotAsked && self.record_of(effect) == Record::Child")
CHILD_BEGINS_AGAIN = begins("s.effects[effect as usize].over() && self.record_of(effect) == Record::Child && s.started.iter().filter(|x| **x == effect).count() < 2")
OWN_UNKNOWN = (M, '(life == s.life && self.has("only_a_later_holder_journals_unknown")) || ', "")
LATER_HEARS = (M, 'began != s.life && self.has("only_the_life_that_began_it_hears_its_end")', "false")

PLANTS = [
    Plant("control", "check --size=default", [], "no plant"),
    Plant("control-crash", "check --size=crash", [], "no plant"),
    Plant("control-four", "check --size=four", [], "no plant"),
    Plant("control-bounds-lifted", "check --size=four --set CRASHES=2", [], "lift a bound: two crashes, four effects (the round's probes-hold size)"),
    Plant("a-crash-drops-the-waiting-intents", "check --size=crash", [DROP_INTENT],
          "message dropped: a crash loses the durable intents waiting their turn, which end with nothing performed (S-WORK-07 'a second effect waiting as a durable intent'; delivery at least once). The round's edit, ending them as this model's Ended"),
    Plant("a-crash-drops-the-childs-waiting-intent", "check --size=crash", [DROP_CHILD_INTENT],
          "message dropped: a crash loses the child's durable intent only, a record with one effect. As the round's, on this model's Ended"),
    Plant("a-crash-forgets-the-waiting-intents", "check --size=crash", [FORGET_INTENT],
          "not the round's: a crash loses the waiting intents back to not asked, so the journal says nothing was asked though the log did (S-WORK-07 'a durable intent')"),
    Plant("begin-before-its-commit", "check --size=default", [BEGIN_UNASKED],
          "reorder: an effect may begin before the commit that asks it (S-WORK-07 'performed only after its move's commit is confirmed'). The round's edit, on this model's from_its_intent"),
    Plant("the-child-begins-before-its-commit", "check --size=default", [CHILD_BEGINS_UNASKED],
          "reorder: the child's one effect may begin before the commit that asks it. As the round's, on from_its_intent"),
    Plant("an-ended-effect-begins-again", "check --size=default", [BEGIN_AGAIN],
          "guard weakened: an effect whose outcome is journaled, heard or unknown, begins once more, bounded to one more start (S-WORK-07 'replay folds it and never performs the call again'). As the round's, on from_its_intent"),
    Plant("the-childs-ended-effect-begins-again", "check --size=default", [CHILD_BEGINS_AGAIN],
          "guard weakened: the child's one effect, its outcome journaled, begins once more. As the round's, on from_its_intent"),
    Plant("the-holder-that-began-it-journals-it-unknown", "check --size=crash", [OWN_UNKNOWN],
          "guard weakened: the life that began an attempt may journal it unknown while it still runs, so its slot frees under it (S-WORK-07 'a new holder that finds a start with no end'). The round's guard, `life == s.life`, is this model's rule only_a_later_holder_journals_unknown"),
    Plant("a-later-life-hears-the-end", "check --size=crash", [LATER_HEARS],
          "guard weakened: a later holder hears an attempt's end that the life before it sent (S-WORK-07 'only the node that journaled a start sends that attempt'). The round's guard, `InFlight(s.life)`, is this model's rule only_the_life_that_began_it_hears_its_end"),
    Plant("order-by-effect-number-not-the-log", "check --size=four",
          [(M, "s.asked.iter().take_while(|one| **one != effect).all(|earlier| {", "(0..effect).collect::<Vec<u8>>().iter().all(|earlier| {")],
          "reorder: a record's effects go in the order of their numbers, not the order the log asked them (S-WORK-07 'in log order')"),
    Plant("slot-shared-only-while-a-parent-waits", "check --size=four",
          [(M, "let slot_free = !self.has(\"one_in_flight_per_record\") || !(0..s.effects.len() as u8).any(|other| other != effect && shares(other) && flying(other));",
            "let slot_free = !self.has(\"one_in_flight_per_record\") || !(0..s.effects.len() as u8).any(|other| other != effect && shares(other) && flying(other) && self.record_of(other) == Record::Parent);")],
          "guard weakened: the slot is checked only against a parent's attempt, so a child's second effect may fly beside its first"),
]

if __name__ == "__main__":
    harness.STATERIGHT = HERE.parent
    harness.load = lambda model: sys.modules[__name__]
    sys.argv[1:1] = [HERE.name]
    harness.main()
