"""node-core: decision 125's stepping of one actor on two nodes (S-LOG-06's host facts, S-COMMIT-01, S-WORK-02)."""

M = "src/model.rs"
P = "src/props.rs"
T4 = "--threads=4"

# The probe: an arming leaves what the bucket holds only with its own firing (S-WORK-02, S-WORK-03: a timer is delivered at
# least once while set). Offered as a property the model lacks, not a change to the model.
PROBE = [(P, '        Property::always("at_rest_every_send_is_answered", at_rest_every_send_is_answered),\n',
          '        Property::always("at_rest_every_send_is_answered", at_rest_every_send_is_answered),\n'
          '        Property::always("probe_an_arming_leaves_the_bucket_only_with_its_firing", |m: &NodeCore, s: &State| {\n'
          '            !m.size.timer || s.bucket.durable.armed || durable_count(s, Kind::Fire) >= 1\n'
          '        }),\n')]

FIRE_AT_START = (M, """                        if !y.local.armed || y.running == Some(Kind::Fire) {
                            return None;
                        }
""", """                        if !y.local.armed || y.running == Some(Kind::Fire) {
                            return None;
                        }
                        y.local.armed = false;
""")
ANY_COMMIT_CONSUMES = (M, 'let consumes = kind == Kind::Fire && self.has("a_firing_consumes_its_arming_in_its_commit");',
                       'let consumes = self.has("a_firing_consumes_its_arming_in_its_commit");')

PLANTS = [
    Plant("control", f"check --size=default {T4}", [], "no plant"),
    Plant("control-two-messages", f"check --size=two-messages {T4}", [], "no plant"),
    Plant("control-three-epochs", f"check --size=three-epochs {T4}", [], "no plant"),
    Plant("control-bounds-lifted", f"check --size=three-epochs --set CRASHES=2 {T4}", [], "lift a bound: two crashes, three epochs"),
    Plant("probe-holds", f"check --size=default {T4}", PROBE, "no plant, the probe property added: it holds"),
    Plant("fence-releases-held-replies-as-ok", f"check --size=default {T4}",
          [(M, """        for (_, m) in &x.held {
            Self::reply(s, *m, ran);
        }""", """        for (_, m) in &x.held {
            let _ = ran;
            Self::reply(s, *m, Reply::Ok);
        }""")],
          "guard weakened: a fence releases the Ok replies it held for their check (S-LOG-06's planted variant: a reply from a holder the check would refuse)"),
    Plant("a-pass-releases-every-held-reply", f"check --size=two-messages {T4}",
          [(M, "x.held.iter().partition(|(w, _)| *w == work);", "x.held.iter().partition(|_| true);")],
          "guard weakened: one check's pass releases every reply held, not only its own work's (S-LOG-06, S-COMMIT-01)"),
    Plant("check-passes-on-the-holder-alone", f"check --size=default {T4}",
          [(M, "|| (t.bucket.epoch == epoch && t.bucket.holder == Some((node, boot)));", "|| t.bucket.holder == Some((node, boot));")],
          "guard weakened: the check reads the record's holder and not its epoch, so an older epoch's check from the same process passes (S-LOG-06)"),
    Plant("acquire-one-tick-before-the-lease-ends", f"check --size=default {T4}",
          [(M, "s.bucket.holder.is_some() && s.now < s.bucket.until {", "s.bucket.holder.is_some() && s.now + 1 < s.bucket.until {")],
          "bound off by one: a process takes the actor one tick before its lease record lapses (S-LOG-06's lease)"),
    Plant("holder-believes-its-lease-one-tick-longer", f"check --size=default {T4}",
          [(M, "y.lease_until = s.now + c.lease;", "y.lease_until = s.now + c.lease + 1;")],
          "bound: the core's own lease timer runs one tick past the record's, as a skew would (S-LOG-06)"),
    Plant("renew-without-reading-the-record", f"check --size=default {T4}",
          [(M, """                if s.bucket.holder != Some((n, x.boot)) || s.bucket.epoch != epoch {
                    return None;
                }
                t.bucket.until""", """                let _ = epoch;
                t.bucket.until""")],
          "guard weakened: a renewal extends the core's lease without the record naming it (S-LOG-06)"),
    Plant("takeover-loads-from-its-own-disk", f"check --size=default {T4}",
          [(M, "t.out.push(Out::Load { node: n, boot: x.boot, slot: y.slot, db: s.bucket.durable });",
            "t.out.push(Out::Load { node: n, boot: x.boot, slot: y.slot, db: s.nodes[n as usize].local });")],
          "rule out: a takeover builds from the node's own database, not an install from the bucket (S-LOG-06's restore; the barrier review's must-change 3)"),
    Plant("a-failed-commit-leaves-its-change-on-disk", f"check --size=default {T4}",
          [(M, """                    t.commit_fails += 1;
                    self.failed(&mut t, node, mem);""", """                    t.commit_fails += 1;
                    t.nodes[node as usize].local = Db { version: x.local.version + 1, armed: x.local.armed };
                    self.failed(&mut t, node, mem);""")],
          "guard weakened: a commit that failed leaves its change on the disk, a torn write (S-LOG-06's crash mid-append; failed only when nothing committed)"),
    Plant("a-held-reply-dropped-at-the-fence", f"check --size=default {T4}",
          [(M, """        for (_, m) in &x.held {
            Self::reply(s, *m, ran);
        }""", """        let _ = ran;""")],
          "message dropped: a fence forgets the replies it held, with no answer to their callers (S-LOG-06's blocked reply as a typed unknown)"),
    Plant("a-checks-answer-is-lost", f"check --size=default {T4}",
          [(M, """                if x.up && x.boot == boot {
                    t.out.push(Out::Checked""", """                if x.up && x.boot == boot && !pass {
                    t.out.push(Out::Checked""")],
          "message dropped: the bucket's answer to a check that passed never reaches its core"),
    Plant("an-old-epochs-failed-answer-fences-the-new-one", f"check --size=three-epochs {T4}",
          [(M, "} else if x.holds == Some(epoch) {", "} else if x.holds.is_some() {")],
          "guard weakened: a failed answer for an epoch the process already let go of fences the one it holds now"),
    Plant("arming-consumed-at-the-run-start", f"check --size=default {T4}", [FIRE_AT_START],
          "reorder: a firing takes its arming out of the database when its run starts, not in its commit (S-WORK-02, S-WORK-03 at least once)"),
    Plant("arming-consumed-at-the-run-start+probe", f"check --size=default {T4}", [FIRE_AT_START] + PROBE, "the same, with the probe"),
    Plant("any-commit-consumes-the-arming", f"check --size=default {T4}", [ANY_COMMIT_CONSUMES],
          "rule widened: a message's commit takes the arming out too (S-WORK-02)"),
    Plant("any-commit-consumes-the-arming+probe", f"check --size=default {T4}", [ANY_COMMIT_CONSUMES] + PROBE, "the same, with the probe"),
]
