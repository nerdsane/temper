"""Plant round 3 on permitted-follow-ons-held: plants by an agent that wrote none of this model, run by ../plant-round-3/plants.py.

Each plant is an exact edit of this model's source on a scratch copy, run at each size the README lists (and four grant
changes where a plant is not caught). RESULTS-round-3.md says what each found. Written before this model's own plants.py and
../plant-round-2/plants/permitted-follow-ons.py were read (its RESULTS.md, which names the round's plants, was read first).
A plant named `reading-...` adds a property this model doesn't have, alone or beside a plant, to show what it would catch.
"""

SIZES = ["--size=default", "--size=revocation", "--size=comes-back"]
WIDER = SIZES + ["--size=revocation --set REVOCATIONS=4"]

M = "src/model.rs"
P = "src/props.rs"

EGRESS = "s.bundle.pass.lets(who) && (who != Who::Member || s.member_holds_its_role) && as_the_owner_holds"

LAST_PROPERTY = """        Property::always("an_armed_record_is_moved_by_its_fire", an_armed_record_is_moved_by_its_fire),
"""

# S-AUTH-06: what admission proved of a follow-on, "permitted, for the identity it will act as", is what the authorizer at fire meets:
# a fire whose armer holds, at that moment, a grant the follow-on's statement lets, passes. Read through the model's own step.
A_FIRE_ITS_ARMER_MAY_MAKE_PASSES = (P, LAST_PROPERTY, LAST_PROPERTY + """        Property::always("a_fire_its_armer_may_make_passes", |m: &M, s: &State| match s.status {
            Status::Armed(who) if PermittedFollowOns::met_at_fire(s, who) => {
                m.next_state(s, Step::Fire).is_some_and(|after| after.status == Status::Passed)
            }
            _ => true,
        }),
""")

READS_THE_MEMBERS_GRANT = (M, EGRESS, "s.bundle.pass.lets(who) && s.member_holds_its_role && as_the_owner_holds")
KEEPS_A_REFUSAL = (M, EGRESS, EGRESS + " && !s.given_back")

PLANTS = [
    Plant("control", "check", [], "no plant: every property holds, and which witnesses each size reaches", WIDER),

    Plant(
        "fire-acts-as-the-owner",
        "check",
        [(M, "if self.policy_permits(s, who) {", "if self.policy_permits(s, Who::Owner) {")],
        "S-AUTH-07 (a follow-on runs with the principal stored when its commit was made; its planted defect re-arms a timer with "
        "the platform's identity), S-AUTH-06: at fire the authorizer is asked for the owner, not for the stored armer",
        SIZES,
    ),
    Plant(
        "authorizer-reads-the-members-grant-for-every-armer",
        "check",
        [READS_THE_MEMBERS_GRANT],
        "S-AUTH-06, S-AUTH-04 (the authorizer reads the move's principal): at fire the authorizer reads the member's grant whoever armed it, "
        "so an owner's fire is refused once the member's role is taken, though the owner holds what the follow-on needs",
        WIDER,
    ),
    Plant(
        "authorizer-keeps-a-refusal-after-a-grant-is-given-back",
        "check",
        [KEEPS_A_REFUSAL],
        "S-AUTH-06, S-POLICY-04 (a change applies to every move decided after it is answered): the authorizer at fire refuses a grant "
        "that was taken back and given back while the timer waited, as a cached denial would",
        WIDER,
    ),
    Plant(
        "arm-passes-no-authorizer",
        "check",
        [(M, "if s.status != Status::Idle || !s.bundle.arm.lets(who) {", "if s.status != Status::Idle {")],
        "S-AUTH-04 (every state change passes the one authorizer), S-AUTH-06 (after any move by any principal the policy lets arm it): "
        "the arming move is not checked against the arming statement",
        SIZES,
    ),
    Plant(
        "obligation-asks-any-armer",
        "check",
        [(M, "let permitted = armers.iter().all(|armer| bundle.pass.lets(*armer));",
          "let permitted = armers.iter().any(|armer| bundle.pass.lets(*armer));")],
        "S-AUTH-06 (permitted for the identity it will act as, after any move by any principal the policy lets arm it): the "
        "obligation holds if the follow-on is permitted for some armer, not each, so L2-045's bundle is admitted",
        SIZES,
    ),
    Plant(
        "a-statement-for-everyone-needs-no-path",
        "check",
        [(M, "let safe_when_refused = bundle.refused_path || !self.has(\"undecided_is_refused\");",
          "let safe_when_refused = bundle.refused_path || bundle.pass == Allows::Both || !self.has(\"undecided_is_refused\");")],
        "S-AUTH-06 (one refused at fire takes its declared path, so a permitted move never leaves its record stuck): admission "
        "excuses a follow-on whose statement lets everyone from a path, though a grant taken back still refuses it at fire",
        SIZES,
    ),

    Plant("reading-a-fire-its-armer-may-make-passes", "check", [A_FIRE_ITS_ARMER_MAY_MAKE_PASSES],
          "the property proposed for the two authorizer plants above that aren't caught, with no plant: it should hold", WIDER),
    Plant("reading-a-fire-its-armer-may-make-passes-with-the-members-grant", "check",
          [A_FIRE_ITS_ARMER_MAY_MAKE_PASSES, READS_THE_MEMBERS_GRANT],
          "the proposed property beside authorizer-reads-the-members-grant-for-every-armer", WIDER),
    Plant("reading-a-fire-its-armer-may-make-passes-with-a-kept-refusal", "check",
          [A_FIRE_ITS_ARMER_MAY_MAKE_PASSES, KEEPS_A_REFUSAL],
          "the proposed property beside authorizer-keeps-a-refusal-after-a-grant-is-given-back", WIDER),
    Plant("reading-a-fire-its-armer-may-make-passes-acting-as-the-owner", "check",
          [A_FIRE_ITS_ARMER_MAY_MAKE_PASSES, (M, "if self.policy_permits(s, who) {", "if self.policy_permits(s, Who::Owner) {")],
          "the proposed property beside fire-acts-as-the-owner, at default, where nothing else catches it", SIZES),
]
