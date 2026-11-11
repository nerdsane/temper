"""effect-slots: S-WORK-07's slot per record, log order, and a start with no end journaled unknown by a later holder."""

M = "src/model.rs"
P = "src/props.rs"

PROBE_AT = '        Property::always("at_rest_every_effect_has_ended", at_rest_every_effect_has_ended),\n'


def probe(name, body):
    return (P, PROBE_AT, PROBE_AT + f'        Property::always("{name}", |_: &EffectSlots, s: &State| {body}),\n')


# Each a property the model lacks, offered as a proposal.
BEGAN = probe("probe_every_ended_effect_began", "(0..s.effects.len() as u8).all(|e| s.effects[e as usize] != Standing::Ended || s.started.contains(&e))")
ASKED = probe("probe_nothing_begins_before_it_is_asked", "s.started.iter().all(|e| s.asked.contains(e))")
ONCE = probe("probe_each_effect_begins_at_most_once", "(0..s.effects.len() as u8).all(|e| s.started.iter().filter(|x| **x == e).count() <= 1)")
# A ghost for who journaled an unknown, and a property that only a later life does.
GHOST_FIELD = (M, "    pub life: u8,\n    pub crashes: u8,\n}", "    pub life: u8,\n    pub crashes: u8,\n    pub unknown_by_its_own_life: bool,\n}")
GHOST_INIT = (M, "started: vec![], life: 0, crashes: 0 }", "started: vec![], life: 0, crashes: 0, unknown_by_its_own_life: false }")
GHOST_SET = (M, """                if life == s.life || !self.has("a_start_with_no_end_ends_unknown") {
                    return None;
                }
                next.effects[effect as usize] = Standing::Ended;""", """                if !self.has("a_start_with_no_end_ends_unknown") {
                    return None;
                }
                next.unknown_by_its_own_life |= life == s.life;
                next.effects[effect as usize] = Standing::Ended;""")
GHOST_PROBE = probe("probe_only_a_later_holder_journals_unknown", "!s.unknown_by_its_own_life")
GHOST_KEEP = (M, """                if life == s.life || !self.has("a_start_with_no_end_ends_unknown") {
                    return None;
                }
                next.effects[effect as usize] = Standing::Ended;""", """                if life == s.life || !self.has("a_start_with_no_end_ends_unknown") {
                    return None;
                }
                next.unknown_by_its_own_life |= life == s.life;
                next.effects[effect as usize] = Standing::Ended;""")

DROP_INTENT = (M, """                next.crashes += 1;
                next.life += 1;""", """                next.crashes += 1;
                next.life += 1;
                for one in next.effects.iter_mut() {
                    if *one == Standing::Waiting {
                        *one = Standing::Ended;
                    }
                }""")
BEGIN_UNASKED = (M, """        if s.effects[effect as usize] != Standing::Waiting {
            return false;
        }""", """        if !matches!(s.effects[effect as usize], Standing::Waiting | Standing::NotAsked) {
            return false;
        }""")
BEGIN_AGAIN = (M, """        if s.effects[effect as usize] != Standing::Waiting {
            return false;
        }""", """        let again = s.effects[effect as usize] == Standing::Ended && s.started.iter().filter(|x| **x == effect).count() < 2;
        if s.effects[effect as usize] != Standing::Waiting && !again {
            return false;
        }""")

PLANTS = [
    Plant("control", "check --size=default", [], "no plant"),
    Plant("control-crash", "check --size=crash", [], "no plant"),
    Plant("control-four", "check --size=four", [], "no plant"),
    Plant("control-bounds-lifted", "check --size=four --set CRASHES=2", [], "lift a bound: two crashes, four effects"),
    Plant("probes-hold", "check --size=four --set CRASHES=2", [BEGAN, ASKED, ONCE, GHOST_FIELD, GHOST_INIT, GHOST_KEEP, GHOST_PROBE],
          "no plant, the four probe properties added: they hold"),
    Plant("a-crash-drops-the-waiting-intents", "check --size=crash", [DROP_INTENT],
          "message dropped: a crash loses the durable intents waiting their turn, which end with nothing performed (S-WORK-07 'a second effect waiting as a durable intent'; delivery at least once)"),
    Plant("a-crash-drops-the-waiting-intents+probe", "check --size=crash", [DROP_INTENT, BEGAN], "the same, with the probe"),
    Plant("begin-before-its-commit", "check --size=default", [BEGIN_UNASKED],
          "reorder: an effect may begin before the commit that asks it (S-WORK-07 'performed only after its move's commit is confirmed')"),
    Plant("begin-before-its-commit+probe", "check --size=default", [BEGIN_UNASKED, ASKED], "the same, with the probe"),
    Plant("an-ended-effect-begins-again", "check --size=default", [BEGIN_AGAIN],
          "guard weakened: an effect whose outcome is journaled begins once more (bounded to one more start, so the search ends) (S-WORK-07 'replay folds it and never performs the call again')"),
    Plant("an-ended-effect-begins-again+probe", "check --size=default", [BEGIN_AGAIN, ONCE], "the same, with the probe"),
    Plant("the-holder-that-began-it-journals-it-unknown", "check --size=crash", [GHOST_FIELD, GHOST_INIT, GHOST_SET],
          "guard weakened: the life that began an attempt may journal it unknown while it still runs, so its slot frees under it (S-WORK-07 'a new holder that finds a start with no end')"),
    Plant("the-holder-that-began-it-journals-it-unknown+probe", "check --size=crash", [GHOST_FIELD, GHOST_INIT, GHOST_SET, GHOST_PROBE], "the same, with the probe"),
    Plant("a-later-life-hears-the-end", "check --size=crash",
          [(M, "if s.effects[effect as usize] != Standing::InFlight(s.life) {", "if !matches!(s.effects[effect as usize], Standing::InFlight(_)) {")],
          "guard weakened: a later holder hears an attempt's end that the life before it sent (S-WORK-07 'only the node that journaled a start sends that attempt')"),
    Plant("order-by-effect-number-not-the-log", "check --size=four",
          [(M, "s.asked.iter().take_while(|one| **one != effect).all(|earlier| {", "(0..effect).collect::<Vec<u8>>().iter().all(|earlier| {")],
          "reorder: a record's effects go in the order of their numbers, not the order the log asked them (S-WORK-07 'in log order')"),
    Plant("slot-shared-only-while-a-parent-waits", "check --size=four",
          [(M, "let slot_free = !self.has(\"one_in_flight_per_record\") || !(0..s.effects.len() as u8).any(|other| other != effect && shares(other) && flying(other));",
            "let slot_free = !self.has(\"one_in_flight_per_record\") || !(0..s.effects.len() as u8).any(|other| other != effect && shares(other) && flying(other) && self.record_of(other) == Record::Parent);")],
          "guard weakened: the slot is checked only against a parent's attempt, so a child's second effect may fly beside its first"),
]

# The two plants above are caught only through log order, which needs a second effect on the record. The child has one.
DROP_CHILD_INTENT = (M, """                next.crashes += 1;
                next.life += 1;""", """                next.crashes += 1;
                next.life += 1;
                for (i, one) in next.effects.iter_mut().enumerate() {
                    if *one == Standing::Waiting && self.size.effects[i] == Record::Child {
                        *one = Standing::Ended;
                    }
                }""")
CHILD_BEGINS_UNASKED = (M, """        if s.effects[effect as usize] != Standing::Waiting {
            return false;
        }""", """        let early = s.effects[effect as usize] == Standing::NotAsked && self.record_of(effect) == Record::Child;
        if s.effects[effect as usize] != Standing::Waiting && !early {
            return false;
        }""")
PLANTS += [
    Plant("a-crash-drops-the-childs-waiting-intent", "check --size=crash", [DROP_CHILD_INTENT],
          "message dropped: a crash loses the child's durable intent only, a record with one effect"),
    Plant("a-crash-drops-the-childs-waiting-intent+probe", "check --size=crash", [DROP_CHILD_INTENT, BEGAN], "the same, with the probe"),
    Plant("the-child-begins-before-its-commit", "check --size=default", [CHILD_BEGINS_UNASKED],
          "reorder: the child's one effect may begin before the commit that asks it"),
    Plant("the-child-begins-before-its-commit+probe", "check --size=default", [CHILD_BEGINS_UNASKED, ASKED], "the same, with the probe"),
]

CHILD_BEGINS_AGAIN = (M, """        if s.effects[effect as usize] != Standing::Waiting {
            return false;
        }""", """        let again = s.effects[effect as usize] == Standing::Ended && self.record_of(effect) == Record::Child && s.started.iter().filter(|x| **x == effect).count() < 2;
        if s.effects[effect as usize] != Standing::Waiting && !again {
            return false;
        }""")
PLANTS += [
    Plant("the-childs-ended-effect-begins-again", "check --size=default", [CHILD_BEGINS_AGAIN],
          "guard weakened: the child's one effect, its outcome journaled, begins once more"),
    Plant("the-childs-ended-effect-begins-again+probe", "check --size=default", [CHILD_BEGINS_AGAIN, ONCE], "the same, with the probe"),
]
