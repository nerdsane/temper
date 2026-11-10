"""refusal-counts: S-OBSERVE-07 (counts keyed by node and period, kept until committed, one commit a period, each key once)."""

M = "src/model.rs"
P = "src/props.rs"
ANCHOR = '        Property::sometimes("one_commit_holds_two_nodes",'

# Probe for "in one commit": a ghost counts the log entries since the last tick, so many entries from one step show.
PROBE_ONE_ENTRY = [
    (M, "    pub let_go_uncommitted: bool,\n", "    pub let_go_uncommitted: bool,\n    pub entries_this_period: u8,\n"),
    (M, "            drops: 0,\n        }]", "            drops: 0,\n            entries_this_period: 0,\n        }]"),
    (M, "                next.committed_this_period = false;\n            }", "                next.committed_this_period = false;\n                next.entries_this_period = 0;\n            }"),
    (P, ANCHOR, '        Property::always("probe_one_log_entry_a_period", |_: &RefusalCounts, s: &State| s.entries_this_period <= 1),\n' + ANCHOR),
]
ENTRY_COUNTED = [(M, """                if !commit.is_empty() {
                    next.log.push(commit);""", """                if !commit.is_empty() {
                    next.entries_this_period += 1;
                    next.log.push(commit);""")]
EACH_ITS_OWN = [(M, """                if !commit.is_empty() {
                    next.log.push(commit);""", """                if !commit.is_empty() {
                    for (key, count) in commit {
                        next.log.push(BTreeMap::from([(key, count)]));
                    }""")]
EACH_ITS_OWN_COUNTED = [(M, """                if !commit.is_empty() {
                    next.log.push(commit);""", """                if !commit.is_empty() {
                    for (key, count) in commit {
                        next.entries_this_period += 1;
                        next.log.push(BTreeMap::from([(key, count)]));
                    }""")]

# Probe for "at most its period in progress, and earlier periods only while the log could not take them": a step makes a period's send
# due (the clock goes past a period only once each node has sent what it holds of the periods already ended), and a crash may lose,
# unsent, only the period in progress or the one just ended.
PROBE_SEND_DUE = [
    (M, "    pub lost_by_a_crash: Vec<Key>,\n", "    pub lost_by_a_crash: Vec<Key>,\n    pub sent_ever: Vec<Key>,\n    pub lost_unsent_old: bool,\n"),
    (M, "            let_go_uncommitted: false,\n", "            let_go_uncommitted: false,\n            sent_ever: vec![],\n            lost_unsent_old: false,\n"),
    (M, """            Step::Tick => {
                if s.now < self.size.periods {""", """            Step::Tick => {
                let unsent = (0..self.size.nodes).any(|node| s.held[node as usize].keys().any(|&p| p < s.now && !s.sent_ever.contains(&(node, p))));
                if unsent {
                    return None;
                }
                if s.now < self.size.periods {"""),
    (M, """                next.wire.push(sent);
                next.wire.sort();""", """                next.wire.push(sent);
                next.wire.sort();
                if !next.sent_ever.contains(&(node, period)) {
                    next.sent_ever.push((node, period));
                    next.sent_ever.sort();
                }"""),
    (M, """                    if !Self::in_the_log(s, (node, period)) {
                        next.lost_by_a_crash.push((node, period));
                    }""", """                    if !Self::in_the_log(s, (node, period)) {
                        next.lost_by_a_crash.push((node, period));
                        if !s.sent_ever.contains(&(node, period)) && period + 1 < s.now {
                            next.lost_unsent_old = true;
                        }
                    }"""),
    (P, ANCHOR, '        Property::always("probe_a_crash_loses_unsent_only_the_newest_periods", |_: &RefusalCounts, s: &State| !s.lost_unsent_old),\n' + ANCHOR),
]
SEND_LATE = [(M, """                if self.has("a_period_is_sent_once_it_ends") && period >= s.now {
                    return None;
                }""", """                if self.has("a_period_is_sent_once_it_ends") && (period >= s.now || s.now < self.size.periods) {
                    return None;
                }""")]

PLANTS = [
    Plant("control", "check --size=default --threads=4", [], "no plant"),
    Plant("control-small", "check --size=small", [], "no plant, at the model's smaller size"),
    Plant("control-three-periods", "check --size=three-periods --threads=4", [], "lift a bound: no plant, three periods and four refusals (a size no check pins)"),
    Plant("control-bounds-lifted", "check --size=small --set DROPS=2 --set NODE_CRASHES=2 --threads=4", [], "lift a bound: no plant, two drops and two node crashes"),
    Plant("probe-holds", "check --size=default --threads=4", PROBE_ONE_ENTRY + ENTRY_COUNTED + PROBE_SEND_DUE,
          "no plant: the proposed properties and the send-due step, to show they hold"),
    Plant("arrive-adds-a-resend", "check --size=small",
          [(M, "                next.reached.insert(key, taken.max(count));", "                next.reached.insert(key, taken + count);")],
          "guard weakened: what reaches the holder adds to what reached it before, so a resend counts twice (S-OBSERVE-07, 'each key once however often it is resent')"),
    Plant("arrive-overwrites", "check --size=default --threads=4",
          [(M, "                next.reached.insert(key, taken.max(count));", "                let _ = taken;\n                next.reached.insert(key, count);")],
          "guard weakened: a copy that reaches the holder overwrites one that came before, a lower one included"),
    Plant("each-key-once-against-the-last-commit", "check --size=three-periods --threads=4",
          [(M, "                    commit.retain(|key, _| !Self::in_the_log(s, *key));",
            "                    commit.retain(|key, _| !s.log.last().is_some_and(|last| last.contains_key(key)));")],
          "guard weakened: a key is checked only against the last commit, not the whole log (S-OBSERVE-07, S-COMMIT-03)"),
    Plant("node-lets-go-once-its-count-reached-the-holder", "check --size=default --threads=4",
          [(M, """            Step::Hear(node, period) => {
                if !Self::in_the_log(s, (node, period)) {""", """            Step::Hear(node, period) => {
                if !Self::in_the_log(s, (node, period)) && !s.reached.contains_key(&(node, period)) {""")],
          "reorder: a node lets go once its count reached the holder's memory, before a commit holds it (S-OBSERVE-07, 'keeps them until they are committed')"),
    Plant("a-commit-is-heard-before-it-is-durable", "check --size=default --threads=4",
          [(M, """            Step::ReplaceHolder => {
                next.reached.clear();""", """            Step::ReplaceHolder => {
                next.reached.clear();
                next.log.pop();""")],
          "reorder: the answer is heard before the commit is durable, so a replaced holder loses the last commit a node let go of (S-OBSERVE-07)"),
    Plant("a-new-holder-forgets-it-committed-this-period", "check --size=default --threads=4",
          [(M, """            Step::ReplaceHolder => {
                next.reached.clear();""", """            Step::ReplaceHolder => {
                next.reached.clear();
                next.committed_this_period = false;""")],
          "guard weakened: a replaced holder doesn't read that this period's commit is made (S-OBSERVE-07, 'once per period')"),
    Plant("key-without-its-node", "check --size=small",
          [(M, "                let sent = ((node, period), count);", "                let sent = ((0, period), count);")],
          "guard weakened: a count is keyed by period alone, not node and period (S-OBSERVE-07, 'keyed by node and period')"),
    Plant("each-refusal-its-own-commit", "check --size=default --threads=4", EACH_ITS_OWN,
          "SPEC's planted variant: what reached the holder goes in as one commit per key, many in one step (S-OBSERVE-07, 'in one commit')"),
    Plant("each-refusal-its-own-commit+probe", "check --size=default --threads=4", PROBE_ONE_ENTRY + EACH_ITS_OWN_COUNTED,
          "the plant with the proposed property"),
    Plant("send-waits-for-the-last-period", "check --size=default --threads=4", SEND_LATE,
          "bound lifted: a node holds every period's counts until the last period ends, so a crash loses all it held (S-OBSERVE-07, 'at most ... its period in progress, and earlier periods only while the control actor's log could not take them')"),
    Plant("send-waits-for-the-last-period+probe", "check --size=default --threads=4", SEND_LATE + PROBE_SEND_DUE,
          "the plant with the proposed send-due step and property"),
    # Reruns after the first pass: an added count grows with every resend, so its search has no end and only the
    # shortest-run search can answer; three periods ran out of the memory cap, so the last-commit plant runs at default too.
    Plant("arrive-adds-a-resend-shortest", "check --size=small --stop=a_count_committed_is_the_count_refused",
          [(M, "                next.reached.insert(key, taken.max(count));", "                next.reached.insert(key, taken + count);")],
          "the same plant as arrive-adds-a-resend, by the shortest-run search, since its states have no bound"),
    Plant("each-key-once-against-the-last-commit-default", "check --size=default --threads=4",
          [(M, "                    commit.retain(|key, _| !Self::in_the_log(s, *key));",
            "                    commit.retain(|key, _| !s.log.last().is_some_and(|last| last.contains_key(key)));")],
          "the same plant as each-key-once-against-the-last-commit, at default"),
    Plant("a-new-holder-forgets-it-committed-this-period+probe", "check --size=default --threads=4",
          [(M, """            Step::ReplaceHolder => {
                next.reached.clear();""", """            Step::ReplaceHolder => {
                next.reached.clear();
                next.committed_this_period = false;""")] + PROBE_ONE_ENTRY + ENTRY_COUNTED,
          "the plant with the proposed property"),
    Plant("each-key-once-against-the-last-commit-shortest", "check --size=default --stop=each_key_is_committed_once",
          [(M, "                    commit.retain(|key, _| !Self::in_the_log(s, *key));",
            "                    commit.retain(|key, _| !s.log.last().is_some_and(|last| last.contains_key(key)));")],
          "the same plant, by the shortest-run search: a key taken again grows the log with no bound"),
]
