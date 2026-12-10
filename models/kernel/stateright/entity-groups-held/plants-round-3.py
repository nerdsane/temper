"""Plant round 3 on entity-groups-held: plants by an agent that wrote none of this model, run by ../plant-round-3/plants.py.

Each plant is an exact edit of this model's source on a scratch copy, run at each size the README lists. RESULTS-round-3.md
says what each found. Written before this model's own plants.py was read. A plant named `size-...` or `fix-...` is no
defect: it changes the size, or adds what a finding asks for, to show what the model would read then.
"""

SIZES = ["--size=default", "--size=small", "--size=long"]
M = "src/model.rs"

# OPEN_GUARD, SPAWN_EXISTING_GUARD and LAND re-anchored (models-round4) onto the text EG3-3 and EG3-5 wrote; each plant on them
# makes the same wrong change it did. The size plants and the send plant that anchor on PARTS and SEND_ANY no longer apply:
# the model's size now has the part y and its steps the send to any id, so `a-claim-its-own-actor-holds-is-granted-again` and
# `a-message-to-an-absent-id-makes-it` alone are those plants now.
OPEN_GUARD = """                if Self::exists(s, &record) {
                    // EG3-3: a create onto an existing id is a step, refused as a typed conflict, and writes nothing.
                    next.refused_a_held_id = true;
                    return Some(next);
                }
                let actor = self.actor name encoder(&record);
                next.opened.push(record.1.clone());"""

SPAWN_PARENT_GUARD = """                if !Self::exists(s, &parent_record) {
                    return None;
                }"""

SPAWN_EXISTING_GUARD = """                if s.logs.get(&actor).is_some_and(|log| log.iter().any(|held| held.record == record)) {
                    // EG3-3: a spawn onto an existing id is a step, refused as a typed conflict, and writes nothing.
                    next.refused_a_held_id = true;
                    return Some(next);
                }"""

SPAWN_COMMIT = "                next.logs.entry(actor).or_default().push(Held { record, moves: 0, value: Some(value) });"

REQUEST_REFUSED = """                    } else {
                        next.refused_not_found = true;
                    }"""

MOVED = """        let held = log.iter_mut().find(|held| held.record == *record);"""

CLAIM = """                next.registry.insert(value, actor.clone());
                next.made.push((parent, part, id));"""

SENT_TO = """        if self.has("a_send_goes_to_the_groups_actor") {
            self.actor name encoder(record)"""

LAND = """                if !Self::moved(&mut next, &actor, &record) {
                    // EG3-5: a message to an id nobody made is refused as not found where it lands, as a request is.
                    if Self::exists(s, &record) {
                        next.missed = true;
                    } else {
                        next.message_refused_not_found = true;
                    }
                }
                next.turns = s.turns;"""

LAND_NOT_FOUND = """                if !Self::moved(&mut next, &actor, &record) {
                    if Self::exists(s, &record) {
                        next.missed = true;
                    } else {
                        next.refused_not_found = true;
                    }
                }
                next.turns = s.turns;"""

LAND_CREATES = """                if !Self::moved(&mut next, &actor, &record) {
                    if Self::exists(s, &record) {
                        next.missed = true;
                    } else {
                        // Planted: a message to an id nobody made makes the record, as get-or-create on the message path would.
                        next.logs.entry(actor).or_default().push(Held { record, moves: 1, value: None });
                    }
                }
                next.turns = s.turns;"""

SEND_ANY = """        for record in self.every_id() {
            if !Self::exists(s, &record) {
                steps.push(Step::Request(record));
            }
        }"""

SEND_ANY_NEW = """        for record in self.every_id() {
            if !Self::exists(s, &record) {
                steps.push(Step::Send(record.clone()));
                steps.push(Step::Request(record));
            }
        }"""

PARTS = """            parts: &["x", "b.x"],"""
PARTS_TWO = """            parts: &["x", "y", "b.x"],"""

OWN_CLAIM = "                if let Some(by) = s.registry.get(&value) {"
OWN_CLAIM_NEW = "                if let Some(by) = s.registry.get(&value).filter(|by| **by != actor) {"

PLANTS = [
    Plant("control", "check", [], "no plant: every property holds and every witness is reached at some size", SIZES),
    Plant(
        "a-create-onto-an-existing-root-opens-it-afresh",
        "check",
        [(M, OPEN_GUARD, """                let actor = self.actor name encoder(&record);
                if Self::exists(s, &record) {
                    // Planted: a create onto an existing root opens it again from its blank record, as a get-or-create would.
                    let log = next.logs.entry(actor).or_default();
                    log.retain(|held| held.record != record);
                    log.insert(0, Held { record, moves: 0, value: None });
                    return Some(next);
                }
                next.opened.push(record.1.clone());""")],
        "S-COMMIT-04: a create onto an existing id is refused as a typed conflict and leaves every record untouched; here it "
        "starts the root again, its moves lost (L2-066's get-or-create on a create)",
        SIZES,
    ),
    Plant(
        "a-spawn-onto-an-existing-child-makes-it-again",
        "check",
        [(M, SPAWN_EXISTING_GUARD, "                // Planted: a spawn onto an existing child's id is not refused."),
         (M, SPAWN_COMMIT, """                {
                    let log = next.logs.entry(actor).or_default();
                    log.retain(|held| held.record != record);
                    log.push(Held { record, moves: 0, value: Some(value) });
                }""")],
        "S-COMMIT-04: a spawn onto an existing id is refused as a typed conflict and leaves every record untouched; here it "
        "claims its value and replaces the child, so the old value stays claimed by no record (L2-113's unchecked spawn)",
        SIZES,
    ),
    Plant(
        "a-spawn-by-a-parent-nobody-made",
        "check",
        [(M, SPAWN_PARENT_GUARD, "                // Planted: the parent's move runs whether or not the parent exists.")],
        "S-COMMIT-04: any action on an absent id is refused as not found; here an absent root's move makes a child in the "
        "actor its id names, so a group holds a child and no parent",
        SIZES,
    ),
    Plant(
        "a-refused-request-moves-the-groups-root",
        "check",
        [(M, REQUEST_REFUSED, """                    } else {
                        next.refused_not_found = true;
                        // Planted: a request on an absent child falls through to its group's root, which takes the move.
                        let root = (Set::Parent, self.root_of(&record.1));
                        Self::moved(&mut next, &actor, &root);
                    }""")],
        "S-COMMIT-04: an action on an absent id is refused as not found, and S-COMMIT-02's refusal writes nothing; here the "
        "caller hears not found and the group's root has moved",
        SIZES,
    ),
    Plant(
        "a-move-lands-on-the-first-record-of-its-actor",
        "check",
        [(M, MOVED, """        // Planted: the actor takes a move on the first record it holds, not on the record named.
        let held = log.iter_mut().next();""")],
        "S-LOG-01: a move writes the records it names in its own actor; here a group's actor applies every move to its root, "
        "a child's included, and a move on an absent child of a live group lands on the root",
        SIZES,
    ),
    Plant(
        "a-claim-released-once-its-move-commits",
        "check",
        [(M, CLAIM, """                // Planted: the claim is released as soon as the move that holds it commits.
                next.made.push((parent, part, id));""")],
        "S-COMMIT-04: a value stays held while a record gives it, released only after a move gives it up; here the "
        "registry forgets it at the commit, so a second record takes it",
        SIZES,
    ),
    Plant(
        "a-send-to-a-root-skips-its-digest",
        "check",
        [(M, SENT_TO, """        if self.has("a_send_goes_to_the_groups_actor") {
            // Planted: a send names a root's actor from its id as it stands, without the actor name encoder's digest for an id with a dot.
            match record {
                (Set::Parent, id) => format!("Parent-{id}"),
                _ => self.actor name encoder(record),
            }""")],
        "S-WORK-05, S-LOG-01, S-IR-05: a send reads the id as the actor name encoder does; here a second spelling of a root's actor name "
        "in the send path, right for an id with no dot and wrong for one with a dot",
        SIZES,
    ),
    Plant(
        "a-claim-its-own-actor-holds-is-granted-again",
        "check",
        [(M, OWN_CLAIM, OWN_CLAIM_NEW)],
        "S-COMMIT-04: a claim's id holds its slot, so a grant for one slot is never taken for a move on another; here a value "
        "its own group's actor already claimed is taken as this move's, so two children of one group give one value",
        SIZES,
    ),
    Plant(
        "size-two-parts-with-the-own-claim-plant",
        "check",
        [(M, OWN_CLAIM, OWN_CLAIM_NEW), (M, PARTS, PARTS_TWO)],
        "the plant before, at a size where a parent may make two children (a third part, y)",
        ["--size=default"],
    ),
    Plant(
        "size-two-parts",
        "check",
        [(M, PARTS, PARTS_TWO)],
        "no defect: the size with a third part alone, so the plant before is read against a size that holds",
        ["--size=default", "--size=small"],
    ),
    Plant(
        "a-get-or-create-on-a-group",
        "check",
        [(M, REQUEST_REFUSED, """                    } else if record.0 == Set::Child && next.logs.contains_key(&actor) {
                        // Planted: get-or-create on a group: a request on an absent child whose group's actor exists makes it.
                        next.logs.get_mut(&actor).unwrap().push(Held { record, moves: 1, value: None });
                    } else {
                        next.refused_not_found = true;
                    }""")],
        "S-COMMIT-04's planted defect (L2-066), on a group: a request on an absent child of a live group makes the child",
        SIZES,
    ),
    Plant(
        "a-conflict-names-the-first-record-of-the-claiming-actor",
        "check",
        [(M, "            return log.iter().find(|held| held.value == Some(value)).map(|held| held.record.clone());",
          "            return log.first().map(|held| held.record.clone());")],
        "S-COMMIT-04: a conflict names the record holding the value; here the claiming actor answers with its group's root",
        SIZES,
    ),
    Plant(
        "a-message-to-an-absent-id-makes-it",
        "check",
        [(M, LAND, LAND_CREATES)],
        "S-COMMIT-04's planted defect on the message path: a message to an id nobody made makes the record",
        SIZES,
    ),
    Plant(
        "a-message-to-an-absent-id-makes-it-with-the-send",
        "check",
        [(M, LAND, LAND_CREATES), (M, SEND_ANY, SEND_ANY_NEW)],
        "the plant before, with a record's move able to send to any id the size has words for",
        SIZES,
    ),
    Plant(
        "fix-a-message-to-an-absent-id-is-refused",
        "check",
        [(M, LAND, LAND_NOT_FOUND), (M, SEND_ANY, SEND_ANY_NEW)],
        "no defect: the send to any id, and its landing on an absent one refused as not found, as the finding would add them",
        SIZES,
    ),
]

# What the findings ask for, added after this model's own plants.py was read, to show each would read its plant and holds with
# none. FIX_READ adds three properties (and the ghosts two of them read); FIX_STEPS makes a create or spawn onto an id some record
# holds a step that is refused, writing nothing, rather than no step at all.
P = "src/props.rs"
FIX_READ = [
    (M, """    pub refused_not_found: bool,
}""", """    pub refused_not_found: bool,
    /// Ghost (round 3): a request or a landing changed a record other than the one it named.
    pub moved_another: bool,
    /// Ghost (round 3): a create or spawn onto an id some record holds changed a log.
    pub touched_an_existing_id: bool,
}"""),
    (M, """            refused_not_found: false,
        }]""", """            refused_not_found: false,
            moved_another: false,
            touched_an_existing_id: false,
        }]"""),
    (M, "        if let Step::Spawn { value, .. } = step {", """        // Round 3: a move changes only the record it names, and a create or spawn onto an id some record holds changes no log.
        let named = match &step {
            Step::Request(record) => Some(record.clone()),
            Step::Land(at) => s.messages.get(*at).cloned(),
            _ => None,
        };
        if let Some(named) = named {
            let others = |st: &State| -> Vec<Held> {
                st.logs.values().flatten().filter(|held| held.record != named).cloned().collect()
            };
            next.moved_another |= others(s) != others(&next);
        }
        let onto_existing = match &step {
            Step::Open(root) => Self::exists(s, &(Set::Parent, root.clone())),
            Step::Spawn { parent, part, .. } => {
                Self::exists(s, &(Set::Parent, parent.clone()))
                    && self.child_id(parent, part).is_some_and(|id| Self::exists(s, &(Set::Child, id)))
            }
            _ => false,
        };
        next.touched_an_existing_id |= onto_existing && next.logs != s.logs;
        if let Step::Spawn { value, .. } = step {"""),
    (P, """    vec![
        Property::always("what_the_step_made_is_reached_by_its_id", what_the_step_made_is_reached_by_its_id),""", """    vec![
        Property::always("a_child_is_made_only_by_a_parent_that_exists", |_: &EntityGroups, s: &State| {
            s.made.iter().all(|(parent, _, _)| s.opened.contains(parent))
        }),
        Property::always("a_move_changes_only_the_record_it_names", |_: &EntityGroups, s: &State| !s.moved_another),
        Property::always("a_create_onto_a_held_id_leaves_every_record_untouched", |_: &EntityGroups, s: &State| {
            !s.touched_an_existing_id
        }),
        Property::always("what_the_step_made_is_reached_by_its_id", what_the_step_made_is_reached_by_its_id),"""),
]
FIX_STEPS = [
    (M, OPEN_GUARD, """                if Self::exists(s, &record) {
                    // Round 3: a create onto an existing id is a step, refused as a typed conflict, and writes nothing.
                    return Some(next);
                }
                let actor = self.actor name encoder(&record);
                next.opened.push(record.1.clone());"""),
    (M, SPAWN_EXISTING_GUARD, """                if s.logs.get(&actor).is_some_and(|log| log.iter().any(|held| held.record == record)) {
                    // Round 3: a spawn onto an existing id is a step, refused as a typed conflict, and writes nothing.
                    return Some(next);
                }"""),
]
_plant = {p.name: p for p in PLANTS}
PLANTS += [
    Plant("fix-readings", "check", FIX_READ + FIX_STEPS,
          "no defect: the three readings the findings ask for, and a create or spawn onto a held id as a refused step", SIZES),
]
for _name in ["a-spawn-by-a-parent-nobody-made", "a-refused-request-moves-the-groups-root",
              "a-move-lands-on-the-first-record-of-its-actor"]:
    PLANTS.append(Plant(f"fix-readings-with-{_name}", "check", FIX_READ + FIX_STEPS + _plant[_name].edits,
                        f"the readings, with {_name}", SIZES))
# These two plants replace the very guards FIX_STEPS rewrites, so they go with the readings alone: each already takes the step.
for _name in ["a-create-onto-an-existing-root-opens-it-afresh", "a-spawn-onto-an-existing-child-makes-it-again"]:
    PLANTS.append(Plant(f"fix-readings-with-{_name}", "check", FIX_READ + _plant[_name].edits,
                        f"the readings, with {_name}", SIZES))
