"""policy-first: decision 99 on S-POLICY-06 (policy decides first), S-COMMIT-03's repeat, S-READ-03's pin, S-COMMIT-04's ask then commit,
S-AUTH-05's statements and S-AUTH-11's engine error."""

M = "src/model.rs"
P = "src/props.rs"
ANCHOR = '        Property::sometimes("a_stranger_is_refused_where_the_record_is_there",'

# Probe: what each commit's step needs held at the position it filled, not only its permit: a key commits once, and a first move
# commits only on nothing (here, only as the log's first row, since no step removes a record).
PROBE_STEP_AT_ITS_POSITION = [(P, ANCHOR, """        Property::always("probe_each_key_commits_once", |_: &PolicyFirst, s: &State| {
            s.log.iter().enumerate().all(|(i, row)| !s.log[..i].iter().any(|one| one.key == row.key))
        }),
        Property::always("probe_a_first_move_commits_only_on_nothing", |_: &PolicyFirst, s: &State| {
            s.log.iter().skip(1).all(|row| row.act != Act::Open)
        }),
""" + ANCHOR)]

COMMIT_REDECIDES_ONLY_THE_POLICY = [(M, """                let goes_on = if self.has("a_permit_is_decided_again_at_its_commit") {
                    matches!(self.authorizer(s, &r), Answer::Committed { .. })""", """                let goes_on = if self.has("a_permit_is_decided_again_at_its_commit") {
                    self.policy_permits(s, &r) == Ok(true)""")]
ASK_ANY_ACTION = [(M, "            if r.act == Act::Open && s.asked.len() < self.size.max_asked as usize && !s.asked.contains(&r) {",
                   "            if s.asked.len() < self.size.max_asked as usize && !s.asked.contains(&r) {")]

PLANTS = [
    Plant("control", "check --size=default --threads=4", [], "no plant"),
    Plant("control-two-moves", "check --size=two-moves --threads=4", [], "no plant, at the model's smallest size"),
    Plant("control-long", "check --size=long --threads=4", [], "lift a bound: no plant, four commits and two asks at once (a size no check pins)"),
    Plant("control-asks-of-every-action", "check --size=default --threads=4", ASK_ANY_ACTION,
          "lift a bound, no defect: a task may ask first for any action, not only a first move (S-COMMIT-04)"),
    Plant("probe-holds", "check --size=default --threads=4", PROBE_STEP_AT_ITS_POSITION, "no plant: the proposed properties hold"),
    Plant("repeat-matches-key-and-caller-only", "check --size=default --threads=4",
          [(M, "        let same = |row: &Row| row.caller == r.caller && row.act == r.act && row.input == r.input;",
            "        let same = |row: &Row| row.caller == r.caller;")],
          "guard weakened: a repeat is matched on its key and caller, not its action and params (S-COMMIT-03, 'a different action, params or principal is a typed conflict')"),
    Plant("repeat-matches-without-the-caller", "check --size=default --threads=4",
          [(M, "        let same = |row: &Row| row.caller == r.caller && row.act == r.act && row.input == r.input;",
            "        let same = |row: &Row| row.act == r.act && row.input == r.input;")],
          "guard weakened: a repeat is matched on key, action and params, not its principal, so another caller gets the first receipt (S-COMMIT-03)"),
    Plant("receipt-body-by-the-grant-at-the-commit", "check --size=default --threads=4",
          [(M, "            body: !self.has(\"a_receipt_shows_what_may_be_read_now\") || self.authorized_reads(s, r.caller),",
            "            body: !self.has(\"a_receipt_shows_what_may_be_read_now\") || self.authorized_reads(s, r.caller) || s.log[i].permitted_then,")],
          "guard weakened: a receipt's body follows what the caller could read when it first committed, not now (S-COMMIT-03, D43)"),
    Plant("an-engine-error-is-a-refusal", "check --size=default --threads=4",
          [(M, """        if first {
            match self.policy_permits(s, r) {
                Err(()) => return Answer::EngineError,""", """        if first {
            match self.policy_permits(s, r) {
                Err(()) => return refused,""")],
          "guard weakened: a statement that ran out is heard as a refusal (S-AUTH-11: an engine error, never a permit and never a refusal)"),
    Plant("pin-checked-before-the-policy", "check --size=default --threads=4",
          [(M, """        let first = self.has("policy_decides_before_the_step");
        if first {""", """        if let Some(pinned) = r.if_match {
            if moved_past(at, pinned) {
                return Answer::IfMatch { at };
            }
        }
        let first = self.has("policy_decides_before_the_step");
        if first {""")],
          "reorder: the pin is checked before the policy decides, after the repeat (decision 99, S-READ-03)"),
    Plant("pin-stale-at-its-own-position", "check --size=default --threads=4",
          [(M, "    at.checked_sub(1).is_some_and(|last| last > pinned)", "    at.checked_sub(1).is_some_and(|last| last >= pinned)")],
          "bound off by one: a pin of the record's last position counts as stale (S-READ-03, 'moved past that position')"),
    Plant("a-refused-read-names-its-position", "check --size=default --threads=4",
          [(M, "            return ReadAnswer::Refused { at: None };", "            return ReadAnswer::Refused { at: if s.record.is_some() { Some(at) } else { None } };")],
          "guard weakened: a refused read on a record that is there says how far its log has come (decision 99)"),
    Plant("a-read-of-nothing-reads-no-person-as-its-owner", "check --size=default --threads=4",
          [(M, "        caller == Caller::Member && s.member_holds || s.record.is_some_and(|record| record.owner == caller)\n    }\n\n    pub fn authorized_read",
            "        caller == Caller::Member && s.member_holds || s.record.map_or(caller == Caller::NoPerson, |record| record.owner == caller)\n    }\n\n    pub fn authorized_read")],
          "guard weakened: a read of a record that is not there reads its owner as no person, so an app or anonymous caller may read nothing (S-AUTH-05)"),
    Plant("commit-redecides-only-the-policy", "check --size=default --threads=4", COMMIT_REDECIDES_ONLY_THE_POLICY,
          "reorder: a task's commit decides its permit again at its position but not its step: a first move after another made the record, a key another commit took (S-COMMIT-04, 'each attempt decided again at its position')"),
    Plant("commit-redecides-only-the-policy+probe", "check --size=default --threads=4", COMMIT_REDECIDES_ONLY_THE_POLICY + PROBE_STEP_AT_ITS_POSITION,
          "the plant with the proposed properties"),
    Plant("commit-redecides-only-the-policy-asks-of-every-action", "check --size=default --threads=4", COMMIT_REDECIDES_ONLY_THE_POLICY + ASK_ANY_ACTION,
          "the same, with a task's ask for any action"),
    Plant("a-refused-commit-of-an-ask-is-journaled", "check --size=default --threads=4",
          [(M, """                if goes_on {
                    let mut next = self.commit(&left, &r, crate::props::policy_says(s, &r) == Some(true));
                    next.asked = left.asked;
                    Some(next)
                } else {
                    Some(left)
                }""", """                if goes_on {
                    let mut next = self.commit(&left, &r, crate::props::policy_says(s, &r) == Some(true));
                    next.asked = left.asked;
                    Some(next)
                } else {
                    let mut next = left;
                    next.log.push(Row { key: r.key.unwrap_or(0), caller: r.caller, act: r.act, input: r.input, permitted_then: false });
                    Some(next)
                }""")],
          "rule taken out another way: a task's commit that is refused at its position appends a row of its own (section 0, S-COMMIT-02)"),
]
