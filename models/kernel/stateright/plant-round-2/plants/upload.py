"""upload: S-READ-08's naming, move and sweep. x_a_committed_uploads_bytes_are_never_swept fails in the model as it stands
(finding F-1, pinned failing; decision 157 item 21 (a) answers it, not yet in the model), so a plant counts as caught only
by some other property failing or a witness going unreached."""

M = "src/model.rs"
UPLOAD_PUSH = "                next.on_its_way.push(OnItsWay { record, hash, key, started: s.now });"
MOVE_BODY = """                next.unnamed.retain(|one| one.hash != hash);
                if !next.named.contains(&hash) {
                    next.named.push(hash);
                    next.named.sort();
                }
                if !next.ever_named.contains(&hash) {
                    next.ever_named.push(hash);
                    next.ever_named.sort();
                }"""

PLANTS = [
    Plant("control", "check --size=default", [], "no plant: the model as it stands"),
    Plant("control-two-records", "check --size=two-records", [], "no plant, two records"),
    Plant("control-three-uploads", "check --size=three-uploads", [], "no plant, three uploads"),
    Plant("control-bounds-lifted", "check --size=two-records --set UPLOADS=3 --set MAX_TIME=5", [],
          "lift a bound: no plant, two records, three uploads, more time"),
    Plant("control-deadline-as-long-as-the-window", "check --size=default --set DEADLINE=2", [],
          "lift a bound: no plant, a request's deadline as long as the window (the README says it must be shorter)"),
    Plant("control-deadline-and-window-wider", "check --size=default --set DEADLINE=2 --set WINDOW=3 --set MAX_TIME=5", [],
          "lift a bound: no plant, a longer deadline under a still longer window"),
    Plant("caller-claims-any-hash", "check --size=default",
          [(M, UPLOAD_PUSH, "                next.on_its_way.push(OnItsWay { record, hash: (hash + 1) % self.size.hashes, key, started: s.now });")],
          "guard taken out: the move names the hash the caller claims, not the one the kernel computed (S-READ-08's planted defect, L2-012)"),
    Plant("caller-claims-a-hash-the-store-has", "check --size=default",
          [(M, UPLOAD_PUSH, """                let claimed = s.unnamed.iter().map(|one| one.hash).chain(s.named.iter().copied()).find(|h| *h != hash).unwrap_or(hash);
                next.on_its_way.push(OnItsWay { record, hash: claimed, key, started: s.now });""")],
          "the same, where the caller claims another file's bytes the store holds (L2-012: 'a File pointed at another File's bytes')"),
    Plant("read-serves-bytes-of-a-move-on-its-way", "check --size=default",
          [(M, 'let gave = self.read_finds(s, hash) && (named || !self.has("served_only_when_a_commit_names_them"));',
            'let gave = self.read_finds(s, hash) && (named || s.on_its_way.iter().any(|one| one.hash == hash) || !self.has("served_only_when_a_commit_names_them"));')],
          "guard weakened: a read serves bytes whose move is on its way, not yet committed (S-READ-08's variant: 'serve bytes by hash before a committed move names them')"),
    Plant("second-upload-keeps-the-first-upload-time", "check --size=default",
          [(M, "                next.unnamed.dedup();", "                next.unnamed.dedup_by_key(|one| one.hash);")],
          "bound: bytes uploaded again under a hash already unnamed keep the first upload's time, so the sweep's clock runs from the older upload (S-READ-08: 'with their upload time')"),
    Plant("sweep-one-tick-early", "check --size=default",
          [(M, "next.unnamed.retain(|one| waits && s.now < one.uploaded + window);", "next.unnamed.retain(|one| waits && s.now + 1 < one.uploaded + window);")],
          "guard weakened: the sweep takes bytes one tick before the window has passed (S-READ-08: 'once the dedup window has passed')"),
    Plant("sweep-twice-in-a-window-by-one", "check --size=default",
          [(M, 'if !due && self.has("a_sweep_a_window") {',
            'if !(due || s.last_sweep.is_some_and(|last| s.now + 1 >= last + self.size.window)) && self.has("a_sweep_a_window") {')],
          "guard weakened: a sweep may come one tick before a window since the last (S-READ-08, B-07: 'at most once per window')"),
    Plant("an-empty-sweep-counts", "check --size=default",
          [(M, """                if next.unnamed == s.unnamed && next.named == s.named {
                    return None;
                }
                next.last_sweep = Some(s.now);""", "                next.last_sweep = Some(s.now);")],
          "rule taken out: a sweep that removed nothing still counts as the window's sweep (S-READ-08: removed 'once the dedup window has passed')"),
    Plant("bytes-stored-after-the-commit", "check --size=default",
          [(M, """                next.unnamed.push(Unnamed { hash, uploaded: s.now });
                next.unnamed.sort_by_key(|one| (one.hash, one.uploaded));
                next.unnamed.dedup();
""", ""),
           (M, "                next.log.push(Commit { record: one.record, hash: one.hash, key: one.key });",
            """                next.log.push(Commit { record: one.record, hash: one.hash, key: one.key });
                next.unnamed.push(Unnamed { hash: one.hash, uploaded: s.now });
                next.unnamed.sort_by_key(|one| (one.hash, one.uploaded));
                next.unnamed.dedup();""")],
          "reorder: the move commits and then the bytes are stored (S-READ-08: 'bytes go first under an unnamed prefix')"),
    Plant("commit-past-its-deadline-by-one", "check --size=default",
          [(M, "s.now > one.started + self.size.deadline {", "s.now > one.started + self.size.deadline + 1 {")],
          "bound lifted: a naming move may commit one tick past its request's deadline (S-READ-08, S-TENANT-11)"),
    Plant("move-to-name-loses-the-copy", "check --size=default",
          [(M, MOVE_BODY, """                next.unnamed.retain(|one| one.hash != hash);
                if hash == 0 {
                    if !next.named.contains(&hash) {
                        next.named.push(hash);
                        next.named.sort();
                    }
                    if !next.ever_named.contains(&hash) {
                        next.ever_named.push(hash);
                        next.ever_named.sort();
                    }
                }""")],
          "reorder and drop: for one hash the move deletes the unnamed copy and its copy under the name is lost (S-READ-08: 'the holder moves them to their name')"),
    Plant("a-move-to-its-name-is-never-run", "check --size=default",
          [(M, "        for commit in &s.log {\n            steps.push(Step::MoveToItsName(commit.hash));",
            "        for commit in s.log.iter().filter(|commit| commit.hash == 0) {\n            steps.push(Step::MoveToItsName(commit.hash));")],
          "message dropped: the wake-up behind one hash's move to its name is lost, so its bytes never move (S-READ-08: 'as pending work behind a wake-up', S-WORK-01)"),
    Plant("key-scoped-to-the-record", "check --size=two-records",
          [(M, "let earlier = s.log.iter().find(|commit| commit.key == one.key);",
            "let earlier = s.log.iter().find(|commit| commit.key == one.key && commit.record == one.record);")],
          "S-COMMIT-03's own scope: a key is the actor's, so one key on two records is two writes (S-READ-08's default: the digest covers nothing of the record)"),
]

# Variants, each one plant above at another size.
_by_name = {p.name: p for p in PLANTS}
PLANTS += [
    Plant("move-to-name-loses-the-copy-one-upload", "check --size=default --set UPLOADS=1", _by_name["move-to-name-loses-the-copy"].edits,
          "the same loss, with one upload, so no second commit names the lost hash"),
    Plant("a-move-to-its-name-is-never-run-larger", "check --size=two-records --set UPLOADS=3 --set MAX_TIME=5",
          _by_name["a-move-to-its-name-is-never-run"].edits, "the same lost wake-up, at two records, three uploads, more time"),
    Plant("an-empty-sweep-counts-larger", "check --size=two-records --set UPLOADS=3 --set MAX_TIME=5",
          _by_name["an-empty-sweep-counts"].edits, "the same, at two records, three uploads, more time"),
]
PLANTS += [
    Plant("caller-claims-a-hash-standing-under-its-name", "check --size=default",
          [(M, UPLOAD_PUSH, """                let claimed = s.named.iter().copied().find(|h| *h != hash).unwrap_or(hash);
                next.on_its_way.push(OnItsWay { record, hash: claimed, key, started: s.now });""")],
          "L2-012 again, where the caller claims another file's bytes that already stand under their name, so no sweep can take them"),
]
