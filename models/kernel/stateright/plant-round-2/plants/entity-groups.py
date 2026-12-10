"""entity-groups: S-COMMIT-04's default, one actor for one id whoever reads it, and a conflict naming its holder."""

M = "src/model.rs"
DUP_CHECK = """                if s.logs.get(&actor).is_some_and(|log| log.iter().any(|held| held.record == record)) {
                    return None;
                }
"""
REGISTRY_INSERT = "                next.registry.insert(value, actor.clone());"

PLANTS = [
    Plant("control", "check --size=default", [], "no plant: the model as it stands"),
    Plant("control-small", "check --size=small", [], "no plant, at small"),
    Plant("control-long", "check --size=long", [], "no plant, at long (five turns)"),
    Plant("control-bounds-lifted", "check --size=default --set TURNS=6 --set VALUES=3", [],
          "lift a bound: no plant, six turns and three values"),
    Plant("spawn-onto-an-existing-id", "check --size=default", [(M, DUP_CHECK, "")],
          "rule taken out: a spawn onto an id its group already holds goes ahead (S-COMMIT-04: 'a create or spawn onto an existing id ... is refused as a typed conflict', L2-113)"),
    Plant("unique-value-checked-in-its-own-actor", "check --size=default",
          [(M, "if let Some(by) = s.registry.get(&value) {", "if let Some(by) = s.registry.get(&value).filter(|by| **by == actor) {")],
          "guard weakened: a unique value is checked only against the claiming group's own actor (S-COMMIT-04's planted variant: 'check a declared unique key in the creating record's own actor')"),
    Plant("child-committed-before-its-claim", "check --size=default",
          [(M, """                // The value goes through its registry first, and a conflict names who holds it to one who may read it.
                if let Some(by) = s.registry.get(&value) {""", """                next.logs.entry(actor.clone()).or_default().push(Held { record: record.clone(), moves: 0, value: Some(value) });
                if let Some(by) = s.registry.get(&value) {"""),
           (M, "                next.logs.entry(actor).or_default().push(Held { record, moves: 0, value: Some(value) });", "")],
          "reorder: the child commits and then its value's claim is answered, so a conflict leaves the child made (S-COMMIT-04: 'commits only while holding that claim', a conflict 'leaves every record untouched')"),
    Plant("conflict-names-the-groups-root", "check --size=default",
          [(M, "return log.iter().find(|held| held.value == Some(value)).map(|held| held.record.clone());",
            "return log.first().map(|held| held.record.clone());")],
          "guard weakened: a conflict names the first record of the claiming actor, not the one holding the value (S-COMMIT-04: 'names the record holding that id or key')"),
    Plant("registry-names-the-childs-own-actor", "check --size=default",
          [(M, REGISTRY_INSERT, '                next.registry.insert(value, format!("Child-{id}"));')],
          "a reader out of step: the registry records a claim as by the child's own actor, not its group's (S-COMMIT-04: the claim's id is 'a digest of the claiming actor')"),
    Plant("registry-names-the-actor-by-its-raw-id", "check --size=default",
          [(M, REGISTRY_INSERT, """                next.registry.insert(value, format!("Parent-{}", parent.replace('.', "")));""")],
          "a reader out of step: the registry names the claiming actor from the raw id with its dot dropped, not as the actor name encoder does (S-LOG-01, S-IR-05)"),
    Plant("actor name encoder-reads-a-roots-id-from-the-right-too", "check --size=default",
          [(M, "            Set::Parent => self.name_of(id),", "            Set::Parent => self.name_of(&self.root_of(id)),")],
          "guard weakened: the actor name encoder splits a root's own id at a dot as if it named a child (S-COMMIT-04's default: 'a root's id may hold dots')"),
    Plant("send-reads-the-id-from-the-left", "check --size=default",
          [(M, """        if self.has("a_send_goes_to_the_groups_actor") {
            self.actor name encoder(record)""", """        if self.has("a_send_goes_to_the_groups_actor") {
            match record.0 {
                Set::Parent => self.actor name encoder(record),
                Set::Child => self.name_of(record.1.split_once('.').map_or(record.1.as_str(), |(root, _)| root)),
            }""")],
          "a reader out of step: a send reads a child's root from the left while the actor name encoder reads from the right (S-WORK-05, S-COMMIT-04)"),
    Plant("own-part-with-a-dot-under-a-plain-root", "check --size=default",
          [(M, """if part.contains('.') && self.has("an_own_part_holds_no_dot") {""",
            """if part.contains('.') && parent.contains('.') && self.has("an_own_part_holds_no_dot") {""")],
          "guard weakened: an own part may hold a dot when its root's id holds none (S-COMMIT-04's default: 'an own part may not')"),
    Plant("a-message-is-dropped", "check --size=default",
          [(M, """                let actor = self.sent_to(&record);
                if !Self::moved(&mut next, &actor, &record) {
                    next.missed = true;
                }
                next.turns = s.turns;""", """                let _ = self.sent_to(&record);
                next.turns = s.turns;""")],
          "message dropped: a message lands nowhere (S-WORK-05)"),
    Plant("get-or-create-on-a-request", "check --size=default",
          [(M, """                if !Self::moved(&mut next, &actor, &record) {
                    next.missed = true;
                }
            }
            Step::Send""", """                if !Self::moved(&mut next, &actor, &record) {
                    next.logs.entry(actor).or_default().push(Held { record, moves: 1, value: None });
                }
            }
            Step::Send""")],
          "rule taken out: a request on a record its actor does not hold creates it (S-COMMIT-04's planted defect, get-or-create, L2-066)"),
]

PLANTS += [
    Plant("unique-value-checked-in-its-own-actor-under-a-dotted-root", "check --size=default",
          [(M, "if let Some(by) = s.registry.get(&value) {",
            "if let Some(by) = s.registry.get(&value).filter(|by| **by == actor || !parent.contains('.')) {")],
          "the same weakened guard, only for a group whose root's id holds a dot, so other conflicts still happen and are named"),
    Plant("child-committed-before-its-claim-larger", "check --size=default --set TURNS=6 --set VALUES=3",
          PLANTS[[p.name for p in PLANTS].index("child-committed-before-its-claim")].edits,
          "the same reorder, at six turns and three values"),
]
