# The index actor and the hash chain

A small Stateright model of what S-READ-04, S-LOG-03 and S-LOG-07 say together: an app's index actor fed by reliable messages from its actors, the rows and anchor it serves, and the chain they name. `RESULTS.md` says what each run found.

## What is modelled

- **Actors.** A record or entity group feeds whole rows, a control or registry actor feeds only its head, and the one index actor feeds nothing. Each is a log, with what is confirmed and what is compacted marked on it. Everything else an actor holds, its feeds included, is a fold of that log, so a restored commit still holds its feed.
- **Host.** A commit is staged, then confirmed or lost with its tail, one in flight per actor. A position lost with a tail can hold another commit later. A takeover needs no step of its own: a new holder has the same log.
- **A feed.** Its commit holds it. It is sent only from what is confirmed, and only once the feed before it has an outcome in the log. Every copy ever sent stays on the wire, so one can land late, twice or never. The index decides each once and commits that. Its reply leaves only once that commit is confirmed.
- **Ending a feed.** The sender journals a known outcome, which feeds nothing, or journals unknown, in a commit that holds a fresh feed. Feeds waiting merge into one, the newest row per record winning, and a fresh feed merges with what waits, since none of that has been sent.
- **The index.** One row per record with its position, value, shape, next due time and chain head, kept after a delete, and the newest head per actor. A row or head older than what it has changes nothing.
- **Reads.** A pure function of what the index has confirmed, so a read and an anchor can't append to any log. A list filters each row as the converters map it. A read naming a minimum position is answered if the actor's newest feed reaches it, and gets a typed retryable outcome if not.
- **A deploy.** One commit of the control actor that moves the version. A record then converts by its own commit. A newly declared index is filled record by record, published only once whole, and a failed fill starts again with the old view serving.
- **The chain.** Each commit holds its sealed bytes and its previous hash. An owner's tool walks those from the first commit left in the log, and compares with the heads it kept. Compaction moves the first commit left. Erasure changes no byte.
- **Tampering.** Not a step: every property below tries every tampering of every confirmed position still in the log, on each state, against one kept head. Root edits an entry in place, edits one and rewrites every later previous hash, removes one, or swaps two.

## Properties

| Id | Function in `src/props.rs` | SPEC |
|---|---|---|
| R-1 | `each_row_is_its_log_at_its_position` | S-LOG-03, S-LOG-07 (a read names the head at its position), S-LOG-02 |
| R-2 | `positions_only_move_forward` | S-LOG-03, L2-019 |
| R-3 | `a_min_position_read_is_at_or_after_it` | S-LOG-03 |
| R-4 | `at_rest_the_index_matches_every_log` | S-READ-04: every actor goes idle, and a later or fresh feed repairs a lost one |
| R-5 | `a_list_holds_what_single_reads_return` | S-READ-02, S-READ-04, S-LOG-03's converters |
| R-6 | `a_filled_index_misses_no_row` | S-LOG-03's failed rebuild, S-READ-04's background pass |
| F-1 | `feeds_come_only_from_changes_and_unknowns` | S-READ-04 |
| F-2 | `a_head_feed_follows_the_actors_own_commit` | S-LOG-07, S-READ-04 |
| T-0 | `an_honest_log_verifies` | S-LOG-07: after compaction, and after erasure |
| T-1 | `a_tamper_shows_against_a_head_kept_at_or_after_it` | S-LOG-07 |
| T-2 | `an_in_place_edit_is_named` | S-LOG-07's plant |
| T-3 | `the_anchor_names_each_actors_true_head` | S-LOG-07 |
| X-1 | `at_rest_a_list_naming_any_receipt_is_answered` | Not a promise. It fails: finding F-1 |

T-0, T-1 and T-2 run only at the sizes with `tamper`, since they cost more than all else and rest on no interleaving. Every property has a witness, or a rule whose removal breaks it (`RESULTS.md`). A witness not reached is labelled vacuous.

## Rules

Each can be removed with `--without=<rule>`, and each removal breaks a property.

| Rule | What it says | SPEC |
|---|---|---|
| G-CONFIRMED | a feed leaves only from what is confirmed | S-LOG-02 |
| G-ORDER | an actor's next feed leaves only once the one before has an outcome in its log | protocol 4.3 |
| G-POSITION | the index takes a row only if it is newer | S-LOG-03's plant |
| G-TOMBSTONE | a deleted record's row stays, with its position | L2-019: a stale create racing a delete |
| G-NEWEST | a merge keeps the newest row per record | S-READ-04 |
| G-FRESH | a feed that ends unknown is followed by a fresh one in the same commit | S-READ-04 |
| G-FRESH-MERGES | that fresh feed goes with what waited | a reading: finding F-3 |
| G-OUTCOME-NO-FEED | journaling a known outcome feeds nothing | S-READ-04's plant |
| G-OWN-WAKE | the wake-up behind a feed is no change of next due time | S-READ-04 |
| G-HEAD-MOVED | a control or registry actor's head has moved only by a commit other than its feed's or an outcome's | a reading: finding F-2 |
| G-READ-GATE | a read sees only what the index has confirmed | S-LOG-06's host fact |
| G-PER-ACTOR | a minimum position is compared with that actor's position alone | S-LOG-03's plant |
| G-MAP | a list sees a row not yet converted as its converters map it | S-LOG-03's Why |
| G-FILL | a failed rebuild publishes nothing | S-LOG-03 (L2-183) |
| G-CHAIN-PREV | each entry's hash takes in the previous hash | S-LOG-07's plant |
| G-ANCHOR-ALL | the anchor names every actor | S-LOG-07's plant |
| G-PREV-IN-READ | an owner's read gives each commit's previous hash, so a tool can start where compaction left off | S-LOG-07 |
| G-SEALED-CHAIN | the chain is over the sealed bytes, so erasure leaves it whole | S-LOG-07 |

## Sizes

Each is small, and each stands for one part of the promises. See `size` in `src/main.rs`.

| Size | What it has |
|---|---|
| `group` | a group of two records: create, create, delete; one lost tail, one unknown; tampering |
| `actors` | two actors of two moves each, one lost tail, one unknown |
| `due` | a group whose next due time moves, one unknown; tampering |
| `heads` | a control or registry actor over more periods than it has commits, beside a record, one unknown; tampering |
| `deploy` | a deploy with a converter and a new index whose first fill fails |
| `chain` | a move that changes nothing, compaction, erasure; tampering |
| `full` | `group` and three moves on a second actor, one of them changing nothing; run once, not for the checks |

## Running

```sh
./check_all.sh sizes     # each size
./check_all.sh rules     # each rule removed, at a size where it matters
./check_all.sh big       # the bigger sizes
../run.sh index-chain check --size=heads --without=G-HEAD-MOVED --mode=shortest --stop=F-2
```

`../run.sh` needs a user systemd scope, which the the upstream team workspaces don't have. There, `check_all.sh` runs the binary itself under `nice -n 10`, with 7G of address space and 20 minutes a run.

## What is left out, and why

- **Index parts.** One part. G-ORDER holds per receiver, so if a group's records hash to two parts, R-3's check against the actor's newest feed no longer stands for the rows at the other part, and each part's position stops at the last commit that touched it. Splitting by the sending actor's key keeps one actor's feeds at one part. That is argued and not run, and so is an anchor built across parts.
- **A feed the index refuses.** S-READ-04 says what follows an unknown, and nothing of a refusal, for example at a size limit. Such a row stays behind until the next feed.
- **The barrier and G-CP.** A deploy takes effect as it commits here. `../barrier-on-host` owns how nodes adopt it, and when the index may decide a feed under it.
- **What messages promise on their own.** Dedup past its window, resends and their bound are `../on-host/messages-held`'s. Here a copy past any bound can still land, which allows more runs, not fewer.
- **Holders.** No epochs, nodes or snapshots: `../log` owns these. Here a commit is confirmed or lost, which is what those come to for a reader.
- **Queries and cost.** The filter grammar, `$expand`, pages and bytes read: S-READ-04 is routed to a budget, and a model counts no bytes. The model only has no step that loads an actor to answer a list.
- **Sealing.** Bytes are one opaque number and the key is one flag. S-LOG-08 owns the rest.
- **A plain hash.** Heads come from a small mix, enough for this few states, not a cryptographic hash. A collision could only hide a run, and the runs that must fail do.

## Not checked against the code

There is no index actor in the code as this is written. Nothing here says the code does what this model does.
