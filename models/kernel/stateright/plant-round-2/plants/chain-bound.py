"""chain-bound: S-WORK-16's chain and fan-out bound between outside calls, counted from the logs, with S-WORK-09's journaled refusal."""

M = "src/model.rs"
P = "src/props.rs"
FIRST_PROP = '        Property::always("no_chain_passes_the_bound_between_outside_calls", no_chain_passes_the_bound_between_outside_calls),'


def prop(name, body):
    """A candidate property, `probe_<name>`: offered, not a change to the model."""
    return (P, FIRST_PROP, f'        Property::always("probe_{name}", {body}),\n{FIRST_PROP}')


WITHIN = prop("nothing_within_the_bound_is_refused",
              "|m: &ChainBound, s: &State| (0..s.history.len()).all(|at| !s.history[at].refused || steps_since_a_call_went(s, at) > m.size.bound)")
ACCOUNTED = prop("each_follow_on_made_is_on_its_way_or_committed", """|_: &ChainBound, s: &State| {
            s.decided.iter().all(|w| s.history.iter().any(|c| c.why == *w))
                && s.made.iter().all(|(p, k)| {
                    let whys = match k {
                        Next::Message => [Why::Message(*p), Why::Message(*p)],
                        Next::TimerNow => [Why::TimerNow(*p), Why::TimerNow(*p)],
                        Next::TimerLater => [Why::TimerLater(*p), Why::TimerLater(*p)],
                        Next::Call => [Why::Sent(*p), Why::RefusedByEgress(*p)],
                    };
                    whys.iter().any(|w| s.on_their_way.contains(w) || s.decided.contains(w))
                })
        }""")
EARLY = (M, "        let refused = count > self.size.bound;", "        let refused = count >= self.size.bound;")
SILENT = (M, "                    Some(commit) => next.history.push(commit),",
          "                    Some(commit) => {\n                        if !commit.refused {\n                            next.history.push(commit);\n                        }\n                    }")
LOST = (M, "                next.on_their_way.push(s.on_their_way[i]);", "                next.on_their_way.remove(i);")

PLANTS = [
    Plant("control", "check --size=default", [], "no plant"),
    Plant("control-small", "check --size=small", [], "no plant"),
    Plant("control-long", "check --size=long --threads=4", [], "no plant, at a size the model has and no check runs"),
    Plant("control-bounds-lifted", "check --size=small --set COPIES=2 --set RESTARTS=2 --set FAN_OUT=3 --threads=4", [],
          "lift a bound: two copies, two restarts, a fan-out of three"),
    Plant("refused-a-step-early", "check --size=default", [EARLY],
          "bound off by one, tighter: a follow-on at the bound is refused (S-WORK-16: 'stay within a stated kernel bound')"),
    Plant("refused-a-step-late", "check --size=default",
          [(M, "        let refused = count > self.size.bound;", "        let refused = count > self.size.bound + 1;")],
          "bound off by one, looser: one follow-on past the bound commits (S-WORK-16)"),
    Plant("a-refusal-is-dropped-by-another-road", "check --size=default", [SILENT],
          "message dropped: a follow-on past the bound is decided and leaves nothing in the log, by a road the ghost doesn't watch (S-WORK-16: 'refused, journaled with its cause'; S-WORK-09)"),
    Plant("a-follow-on-is-lost-on-its-way", "check --size=small", [LOST],
          "message dropped: a follow-on on its way is lost, nothing decided or journaled (S-WORK-09)"),
    Plant("restart-forgets-the-dedup-index", "check --size=small",
          [(M, "            Step::Restart => next.restarts += 1,", "            Step::Restart => {\n                next.restarts += 1;\n                next.decided.clear();\n            }")],
          "a restart forgets which follow-ons were decided, so a copy commits again (S-WORK-05, S-COMMIT-03)"),
    Plant("count-from-the-receivers-own-last-commit", "check --size=default",
          [(M, "        let carried = if starts_again { 0 } else { parent.map_or(0, |p| p.count.saturating_add(1)) };",
            "        let receiver = match why {\n            Why::Message(_) => parent.map_or(0, |p| 1 - p.actor),\n            _ => parent.map_or(0, |p| p.actor),\n        };\n"
            "        let own = s.history.iter().rev().find(|c| c.actor == receiver).map_or(0, |c| c.count);\n"
            "        let carried = if starts_again { 0 } else { own.saturating_add(1) };")],
          "guard weakened: the count is read from the receiver's own log, not carried from the cause (S-WORK-16: 'carried with each follow-on ... since its receiver reads only its own log')"),
    Plant("the-egress-skips-the-fan-out", "check --size=default",
          [(M, "                if !self.may_make(s, parent, Next::Call) {", "                if s.made.contains(&(parent, Next::Call)) {")],
          "guard weakened: an outside call is not counted in its move's fan-out (S-WORK-16)"),
    Plant("a-refused-commit-makes-follow-ons", "check --size=default",
          [(M, "                if !s.history[parent as usize].refused {", "                if s.history.len() < 255 {")],
          "rule taken out: a refused follow-on still makes follow-ons and asks calls, as if it had committed as a move (S-WORK-16: 'the follow-on past the bound is refused')"),
    # Probes.
    Plant("refused-a-step-early+probe", "check --size=default", [EARLY, WITHIN], "the plant, with the candidate property"),
    Plant("probe-within-holds", "check --size=default", [WITHIN], "the candidate property, no plant"),
    Plant("a-refusal-is-dropped-by-another-road+probe", "check --size=default", [SILENT, ACCOUNTED], "the plant, with the candidate property"),
    Plant("a-follow-on-is-lost-on-its-way+probe", "check --size=small", [LOST, ACCOUNTED], "the plant, with the candidate property"),
    Plant("probe-accounted-holds", "check --size=default", [ACCOUNTED], "the candidate property, no plant"),
    Plant("probe-accounted-holds-small", "check --size=small", [ACCOUNTED], "the candidate property, no plant, with a copy and a restart"),
]

EGRESS_FAN = (M, "                if !self.may_make(s, parent, Next::Call) {", "                if s.made.contains(&(parent, Next::Call)) {")
REFUSED_MAKES = (M, "                if !s.history[parent as usize].refused {", "                if s.history.len() < 255 {")
CAUSES_NOTHING = prop("a_refused_commit_causes_nothing", """|_: &ChainBound, s: &State| {
            s.made.iter().all(|(p, _)| !s.history[*p as usize].refused)
                && s.history.iter().all(|c| c.why.parent().is_none_or(|p| !s.history[p as usize].refused))
        }""")
PLANTS += [
    Plant("the-egress-skips-the-fan-out-two-commits", "check --size=default --set COMMITS=2", [EGRESS_FAN],
          "the same plant at two commits, since at four the search passed the memory cap"),
    Plant("a-refused-commit-makes-follow-ons+probe", "check --size=default", [REFUSED_MAKES, CAUSES_NOTHING], "the plant, with the candidate property"),
    Plant("probe-causes-nothing-holds", "check --size=default", [CAUSES_NOTHING], "the candidate property, no plant"),
]
