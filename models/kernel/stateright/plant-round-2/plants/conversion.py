"""conversion: S-EVOLVE-02, 03, 10 and 15 with S-COMMIT-05: a record, its timer, an intent and an outcome across deploys, and Quarantine."""

M = "src/model.rs"
P = "src/props.rs"
ALL = "pub fn all() -> Vec<Property<M>> {\n    vec![\n"


def probe(name, body):
    """A property added in the scratch copy: what SPEC's words ask for, offered as a proposal."""
    return [(P, ALL, f"{body}\n\n{ALL}        Property::always(\"{name}\", {name}),\n")]


TIMER = probe("probe_no_pending_timer_names_an_action_its_version_lacks", """
fn probe_no_pending_timer_names_an_action_its_version_lacks(_: &M, s: &State) -> bool {
    !s.timer_pending || !matches!(s.deployed[M::served(s) as usize].timer_action, Conversion::Unmapped)
}""")

FIRE = probe("probe_each_fire_and_intent_runs_on_a_record_of_its_own_version", """
fn probe_each_fire_and_intent_runs_on_a_record_of_its_own_version(_: &M, s: &State) -> bool {
    let mut under = 0;
    for row in &s.log {
        match row {
            Row::Fired { version, .. } | Row::IntentApplied { version } => {
                if under != *version {
                    return false;
                }
            }
            Row::Move { version, .. } | Row::Released { version, .. } => under = *version,
            Row::Converted { to_version, .. } => under = *to_version,
            _ => {}
        }
    }
    true
}""")

WAITS = probe("probe_at_rest_no_intent_waits_on_a_quarantined_record", """
fn probe_at_rest_no_intent_waits_on_a_quarantined_record(m: &M, s: &State) -> bool {
    !m.at_rest(s) || !(s.status == Status::Quarantined && s.intent_pending)
}""")

CONVERTER = probe("probe_each_conversion_is_its_versions_converter", """
fn probe_each_conversion_is_its_versions_converter(_: &M, s: &State) -> bool {
    let mut at = Status::Open;
    for row in &s.log {
        match row {
            Row::Move { to, .. } | Row::Released { to, .. } => at = *to,
            Row::Converted { to_version, to, .. } => {
                let want = match M::one_step(&s.deployed[*to_version as usize], at) {
                    Conversion::To(status) => status,
                    Conversion::Quarantine => Status::Quarantined,
                    Conversion::Unmapped => return false,
                };
                if *to != want {
                    return false;
                }
                at = *to;
            }
            _ => {}
        }
    }
    true
}""")

# Version 1 "merges Shipped into Paid" and version 2 "can't hold Paid": the states each version's comment says it holds.
DECLARED = probe("probe_each_written_state_is_one_its_version_holds", """
fn probe_each_written_state_is_one_its_version_holds(_: &M, s: &State) -> bool {
    let holds = |version: u8, status: Status| !matches!((version, status), (1, Status::Shipped) | (2, Status::Paid));
    s.log.iter().all(|row| match row {
        Row::Move { to, version, .. } | Row::Released { to, version } => holds(*version, *to),
        Row::Converted { to_version, to, .. } => holds(*to_version, *to),
        _ => true,
    })
}""")

DROPS_TIMER_ACTION = [(M, "shipped: Conversion::To(Status::Paid), timer_action: Conversion::To(Status::Paid) },",
                       "shipped: Conversion::To(Status::Paid), timer_action: Conversion::Unmapped },")]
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
    Plant("control", "check --size=default", [], "no plant"),
    Plant("control-stranding", "check --size=stranding", [], "no plant, at the size that offers a stranding version"),
    Plant("control-bounds-lifted", "check --size=default --set MOVES=4", [], "lift a bound: four moves"),
    Plant("probe-holds", "check --size=default", TIMER + FIRE + WAITS + CONVERTER,
          "no plant: the four proposed properties, to show they hold on the model as it stands"),
    Plant("probe-declared-states", "check --size=default", DECLARED,
          "no plant: a property that each state written is one its version holds, by the versions' own comments"),
    Plant("version-drops-the-timers-action", "check --size=default", DROPS_TIMER_ACTION,
          "guard weakened: version 1 drops the timer's action and admission lets it through (S-EVOLVE-02: 'a pending timer or intent names an action the new version lacks')"),
    Plant("version-drops-the-timers-action+probe", "check --size=default", DROPS_TIMER_ACTION + TIMER, "the plant and the proposed property"),
    Plant("a-fire-on-a-record-not-yet-converted", "check --size=default", FIRE_EARLY,
          "reorder: a timer fires before its record's conversion, so the served version handles an old version's state (S-EVOLVE-10: 'handled by the served version as its converter maps it')"),
    Plant("a-fire-on-a-record-not-yet-converted+probe", "check --size=default", FIRE_EARLY + FIRE, "the plant and the proposed property"),
    Plant("an-intent-applied-before-its-records-conversion", "check --size=default", INTENT_EARLY,
          "reorder: an intent is applied before its record's conversion (S-EVOLVE-10)"),
    Plant("an-intent-applied-before-its-records-conversion+probe", "check --size=default", INTENT_EARLY + FIRE, "the plant and the proposed property"),
    Plant("an-intent-to-a-quarantined-record-waits", "check --size=default", INTENT_WAITS,
          "guard weakened: an intent to a quarantined record waits for its release instead of being refused (S-EVOLVE-15: 'refuses every intent or message addressed to it ... with a typed reason naming Quarantine')"),
    Plant("an-intent-to-a-quarantined-record-waits+probe", "check --size=default", INTENT_WAITS + WAITS, "the plant and the proposed property"),
    Plant("a-held-outcome-is-not-journaled", "check --size=default",
          [(M, """                if quarantined {
                    next.log.push(Row::OutcomeHeld);
                }""", """                if quarantined {
                    let _ = Row::OutcomeHeld;
                }""")],
          "message dropped: an outcome for a quarantined record is taken and not journaled (S-EVOLVE-15: 'journaled and held')"),
    Plant("a-conversion-applies-the-served-versions-converter", "check --size=default", WRONG_CONVERTER,
          "guard weakened: a conversion logged one version at a time applies the served version's converter, not the next version's (S-EVOLVE-10: 'through each later version's converter in turn')"),
    Plant("a-conversion-applies-the-served-versions-converter+probe", "check --size=default", WRONG_CONVERTER + CONVERTER, "the plant and the proposed property"),
    Plant("a-conversions-row-is-lost", "check --size=default",
          [(M, "                next.log.push(Row::Converted { from_version: s.written_under, to_version: reached, to: status });\n", "")],
          "message dropped: a conversion changes the record and journals nothing (S-EVOLVE-10, 'its own journaled move')"),
    Plant("a-release-keeps-the-records-old-version", "check --size=default",
          [(M, """                next.status = to;
                next.written_under = served;
                next.log.push(Row::Released { to, version: served });""", """                next.status = to;
                next.log.push(Row::Released { to, version: s.written_under });""")],
          "guard weakened: a release journals the record under the version it was quarantined under, not the served one (S-EVOLVE-15: 'only into a valid state of the served bundle')"),
]
