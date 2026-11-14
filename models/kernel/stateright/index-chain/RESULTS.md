# Results

What each run found. Every line below is a complete search unless it says otherwise, labelled by the size it ran at: checked to that size, and proven at none. Runs were on `workspace-temper-v2-9` with stateright 0.31.0 and 4 threads, under `nice -n 10`, by `check_all.sh`. They ran on commit `1e1a90f8`, and only formatting has touched the sources since. The last section says what ran again after that.

## The sizes

| Size | States | Result |
|---|---|---|
| `group` | 8,633 | every property holds, every witness reached |
| `actors` | 292,501 | every property holds, every witness reached |
| `due` | 4,771 | every property holds, every witness reached |
| `heads` | 6,334 | every property holds, every witness reached |
| `deploy` | 206,600 | every property holds, every witness reached |
| `chain` | 45,646 | every promised property holds, X-1 fails (F-1), every witness reached |
| `full` | 6,728,132 | every promised property holds, X-1 fails (F-1), every witness reached; 796 s |
| `group` with LOSSES 2, UNKNOWNS 2 | 211,666 | every property holds, every witness reached |
| `due` with UNKNOWNS 2 | 65,603 | every property holds, every witness reached |
| `heads` with UNKNOWNS 2 | 73,152 | every property holds, every witness reached |

## Each rule removed

Each removal breaks at least one property, so no rule is decoration and no property is vacuous there. X-1 is left out of the table: it also fails in some of these runs, as a side effect.

| Removed | At size | What fails |
|---|---|---|
| G-CONFIRMED | `group` | R-1, R-3, R-4, R-5, T-3 |
| G-ORDER | `group` | R-3 |
| G-POSITION | `group` | R-2, R-4, T-3 |
| G-TOMBSTONE | `group` | R-2, R-3, R-4 |
| G-NEWEST | `due` | R-3, R-4 |
| G-FRESH | `group` | R-3, R-4, T-3 |
| G-FRESH-MERGES | `group` | R-3 |
| G-OUTCOME-NO-FEED | `group` | R-4, F-1, T-3 |
| G-OWN-WAKE | `due` | R-4, F-1, T-3 |
| G-HEAD-MOVED | `heads` | R-4, F-2, T-3 |
| G-READ-GATE | `group` | R-2, T-3 |
| G-PER-ACTOR | `actors` | R-3 |
| G-MAP | `deploy` | R-5 |
| G-FILL | `deploy` | R-6 |
| G-CHAIN-PREV | `chain` | T-1 |
| G-ANCHOR-ALL | `heads` | T-3 |
| G-PREV-IN-READ | `chain` | T-0, T-2 |
| G-SEALED-CHAIN | `chain` | T-0, T-2 |

Shortest runs, from `--mode=shortest`:

- **G-ORDER, R-3, 7 steps.** Set x at 1, Set y at 2, both confirmed, and y's feed goes first and lands. The actor's newest feed is at 2, so a read with minimum 2 is answered, with no row for x.
- **G-POSITION, R-2, 10 steps.** Set x at 1, its feed ends unknown with a copy on the wire, and the fresh feed at 2 lands. The late copy of the feed at 1 then overwrites it. This is L2-019's shape.
- **G-PER-ACTOR, R-3, 7 steps.** Two actors each commit at 1, and only the first's feed has landed. With one position for both, a read naming the second's receipt is answered with no row. This is S-LOG-03's plant.

## Findings

**F-1: a list naming the receipt of a commit that feeds nothing never gets an answer.** X-1 fails at `chain` and `full`. S-READ-04 sends no feed for a commit that changes neither a row nor a due time, so that actor's newest position in the index stays behind that commit's. S-LOG-03 and S-READ-03 let a list name the receipt's position as its minimum, and the answer is then a typed retryable outcome, however long the caller retries. The shortest run, 28 steps at `chain`, ends with Set at 1, Set at 2 and a Nop at 3, every feed ended, and nothing left to do. A retryable that can't succeed is allowed by the letter of S-LOG-03, so no promise fails, and X-1 is not one. This is for Sesh: what a list should do here. One way that costs no scan: a list that misses its minimum asks that one actor, whose answer costs one read per minimum named, and S-READ-01 already lets a value come from its actor. The model does not build that, so it is argued and not run.

**F-2: "only if it moved" has to leave out a feed's own commits.** S-LOG-07 has a control or registry actor feed its head only if it moved. Its feed is a commit and its outcome is another, and both move the head. Read as any commit at all, with G-HEAD-MOVED removed, the actor feeds every period for ever: F-2 and R-4 fail, and the shortest run takes 10 steps. The model reads "moved" with S-READ-04's "none for a commit that changes neither or only journals a feed's outcome", whose own Why gives the reason, and with that reading everything holds. The builder should do the same. It is a reading, so Sesh may want it in the words of the entry. The head an anchor names then stops at the feed's own commit, which covers every commit before it.

**F-3: a fresh feed has to go with what waits, not behind it.** S-READ-04 says a fresh feed follows an unknown, and that waiting feeds merge. If the fresh one simply queues, with G-FRESH-MERGES removed, R-3 fails in 9 steps: Set x at 1, Set y at 2, x's feed ends unknown, and y's feed lands first. The actor's newest feed then says 2 with x's row missing. With the two merged in that commit, every property holds.

**Design notes for whoever builds this:**

- **A minimum position is compared with the actor's newest feed, not each row's position.** A record of a group that did not change keeps its older position, and is that actor's state at the newest feed's position, by G-ORDER and F-3. Compared per row, a list over a group would stay retryable after any commit touching another of its records. W-group reaches this case and R-3 holds through it. The index already has the position it needs, in the head it keeps per actor.
- **Keep a deleted record's row.** With G-TOMBSTONE removed, a late copy of a create brings back a row a delete took away. How long the row must stay depends on how long a copy can land, which `../on-host/messages-held` bounds.
- **A commit can't hold its own hash.** A row holds its chain head and a feed lives in its commit, so if the commit's sealed bytes hold the feed, the head can't be worked out. In this model the hash covers a body with no feed in it, and the feed is a fold of the log. The code needs one of the same two things: fill the head in when the message is sent, or leave the outbox row out of what is hashed.
- **What a tool can name.** T-2 holds for an edit in place: a head kept from that position or later names it exactly. When root also rewrites the later hashes, a tool can only say which kept head differs (W-relink), and a tool with no head at or after the edit sees nothing (W-unseen), as S-LOG-07 says plainly. S-LOG-07's plant asks for the first broken position, and that is met for the plant's edit.

## Not wired into the checks

Adding a model is free, but `checks/models-on-host/results.txt` is an existing file, and changing it needs Sesh's words. So `checks/73-models-on-host` does not run this model yet. Its rows, as the runs above give them, would be the block below. They take about 20 seconds in all on that workspace.

```
index-chain | check --size=group | 8633 | R-1=holds R-2=holds R-3=holds R-4=holds R-5=holds R-6=holds F-1=holds F-2=holds T-3=holds X-1=holds T-0=holds T-1=holds T-2=holds W-retry=reached W-behind=reached W-unseen=reached W-relink=reached W-merge=reached W-late=reached W-repair=reached W-refill=reached W-tomb=reached W-group=reached
index-chain | check --size=actors | 292501 | R-1=holds R-2=holds R-3=holds R-4=holds R-5=holds R-6=holds F-1=holds F-2=holds T-3=holds X-1=holds W-retry=reached W-behind=reached W-late=reached W-repair=reached W-refill=reached
index-chain | check --size=due | 4771 | R-1=holds R-2=holds R-3=holds R-4=holds R-5=holds R-6=holds F-1=holds F-2=holds T-3=holds X-1=holds T-0=holds T-1=holds T-2=holds W-retry=reached W-behind=reached W-unseen=reached W-relink=reached W-merge=reached W-late=reached W-repair=reached W-group=reached
index-chain | check --size=heads | 6334 | R-1=holds R-2=holds R-3=holds R-4=holds R-5=holds R-6=holds F-1=holds F-2=holds T-3=holds X-1=holds T-0=holds T-1=holds T-2=holds W-retry=reached W-behind=reached W-unseen=reached W-relink=reached W-late=reached W-repair=reached W-head=reached
index-chain | check --size=deploy | 206600 | R-1=holds R-2=holds R-3=holds R-4=holds R-5=holds R-6=holds F-1=holds F-2=holds T-3=holds X-1=holds W-retry=reached W-behind=reached W-head=reached W-map=reached W-fillfail=reached
index-chain | check --size=chain | 45646 | R-1=holds R-2=holds R-3=holds R-4=holds R-5=holds R-6=holds F-1=holds F-2=holds T-3=holds X-1=FAILS T-0=holds T-1=holds T-2=holds W-retry=reached W-behind=reached W-unseen=reached W-relink=reached W-head=reached W-compact=reached W-erase=reached
```

## Run again after formatting and merging main

On merge commit `2fcb4028`, `check_all.sh sizes` and `check_all.sh rules` gave the same state count for every run, and the same failing properties for every removed rule. `check_all.sh big`, with `full` among it, did not run again.
