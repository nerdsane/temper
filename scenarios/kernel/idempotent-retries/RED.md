# Red

Retries return the first receipt (S-COMMIT-03), on the real machine through the simulator. Each scenario ran at the commit below, where `MoveMachine` writes no dedup entry and reads none, so every repeat runs again, takes a write with no key, keeps no params digest and no follow-on keys, reads neither If-Match nor a pin, and makes no digest for a key of its own. Each failed on its own assertion against that unfinished production path. These are the seed 0 lines, pasted as `temper-v2 dst` printed them, taken again after the scenarios' files were edited (`LogView::entry`'s latest entry, the last look of `a_repeat_comes_before_if_match_and_a_pin`, and names that lints reject), which is what makes this commit's lines the ones that count.

scenario=a_repeat_gets_its_first_receipt seed=0 commit=9e5bfc206432a08fea2bc5d63a792a1cf351fdbe assertion=transition 156: repeated on node 1, Deposit at position 2: its key Caller("pay") is already in the commit at 1
scenario=same_key_another_write_is_a_typed_conflict seed=0 commit=9e5bfc206432a08fea2bc5d63a792a1cf351fdbe assertion=transition 134: contested on node 1, Withdraw at position 2: its key Caller("pay") is already in the commit at 1
scenario=a_write_without_a_key_is_refused seed=0 commit=9e5bfc206432a08fea2bc5d63a792a1cf351fdbe assertion=transition 86: unkeyed on node 1, Deposit at position 1: it commits under a key of 0 bytes
scenario=keys_stay_out_of_record_state seed=0 commit=9e5bfc206432a08fea2bc5d63a792a1cf351fdbe assertion=transition 72: kept on node 1, Open at position 0: its commit keeps no digest of its params
scenario=a_repeat_comes_before_if_match_and_a_pin seed=0 commit=9e5bfc206432a08fea2bc5d63a792a1cf351fdbe assertion=transition 162: moved-on on node 1, Deposit at position 2: its key Caller("pay") is already in the commit at 1
scenario=a_key_belongs_to_the_actor_it_reaches seed=0 commit=9e5bfc206432a08fea2bc5d63a792a1cf351fdbe assertion=transition 151: a repeat of "open" on here, first committed at 0, was refused: RecordExists
scenario=follow_ons_keep_keys_of_their_own seed=0 commit=9e5bfc206432a08fea2bc5d63a792a1cf351fdbe assertion=transition 142: sender-one on node 1, Tell at position 1: its commit holds 1 follow-ons and 0 keys for them
scenario=a_caller_cannot_take_a_kernel_key seed=0 commit=9e5bfc206432a08fea2bc5d63a792a1cf351fdbe assertion=transition 138: the commit that arms it keeps [], and a caller worked out Kernel([])
scenario=a_kernel_move_keeps_a_digest_of_its_cause seed=0 commit=9e5bfc206432a08fea2bc5d63a792a1cf351fdbe assertion=transition 114: booked on node 1, kernel_commit at position 1: a kernel's commit keeps a key of 10 bytes
scenario=past_the_window_a_repeat_is_new seed=0 commit=9e5bfc206432a08fea2bc5d63a792a1cf351fdbe assertion=transition 210: busy-1 on node 1, Deposit at position 2: its key Caller("seed-write-1") committed 0 ms before, inside the window

A scenario stops at the first thing it holds that fails, so each ran only as far as the line above. What its script asks after that has not run, and the builder is the first to meet it. If a scenario is wrong, say so.

These ran on a build workspace, through `ws-run`, so the simulator's record of them is in that workspace's clone, and not in any other checkout's results.

What the builder fills in, all of it already in the production crates with its body not doing the work: `DedupEntry::to_row` and `from_row` and `follow_on_key` in `crates/temper-kernel/src/dedup.rs`, and in `crates/temper-kernel/src/commit.rs` the path through `MoveMachine::handle` and `commit_move`, which must read `Conditional`, answer `MoveReply::Replayed` and the new `RefusedFor` reasons, and fill a commit's `params_digest` and `follow_on_keys`, and a fire's and a kernel move's key.

The pointer that names an app's bundle and its barrier are not built, so `Script::deploy` in `accounts.rs` is what a node can see of a deploy: the table and `Serving` that `Accounts` gives change, and every node starts again, so each machine from then on is the real machine made from the version after it. When the pointer is built, this is what to replace.

Not here, because the machine each needs is not built, and left to the units that build it: that a receipt shows only what the caller may read now, since a `MoveReply` shows only a position so far (the reads, S-READ-01); a calling module's key, stored in its call's start (S-MODULE-11); and an inbound webhook's key, its provider's event id (the inbound door).

The builder of messages between actors found that `follow_ons_keep_keys_of_their_own` and `past_the_window_a_repeat_is_new` fixed the positions of writes after `Tell`, whose message outcome now takes a position in the sender's log that depends on timing. Each now reads a position from its reply and must apply past the last it knew, and the lines above for these two can no longer count.

So these are a second kind of red, and they say less than a first one. The code is on main. The commit below took two behaviours out on purpose: a commit keeps no keys for its follow-ons, in `crates/temper-kernel/src/commit.rs`, and a dedup entry answers a repeat past its window too, in `crates/temper-kernel/src/dedup.rs`. Each scenario then failed on its own assertion on all three seeds from 0 to 2, with that behaviour missing. A later commit on that branch puts the code back exactly. They show that each scenario can fail on what it is for, on the same simulator and machine it now passes on. They do not show a run before the code was first written. These ran on a build workspace, through `ws-run`, so the simulator's record of them starts in that workspace's clone.

scenario=follow_ons_keep_keys_of_their_own seed=0 commit=2acaa8c3157fdd7536fd3235be6914f2c2bbf8ef assertion=transition 142: sender-one on node 1, Tell at position 1: its commit holds 1 follow-ons and 0 keys for them
scenario=past_the_window_a_repeat_is_new seed=0 commit=2acaa8c3157fdd7536fd3235be6914f2c2bbf8ef assertion=transition 3876: a repeat past the window, from node 1: windowed answered Replayed { position: 1 }, and must apply after 3

## A real deploy

A process-wide flag stood in for a deploy here (R-2 of the DST review). Now a node holds both versions, and `Script::deploy` goes through the app's control actor as far as its answer. Every node still starts again after it, since a node that holds no control actor hears of a deploy at its next start until `cluster-and-barrier` lands. This ran at the commit below, where no move follows its app's pointer, through `ws-run`.

scenario=a_repeat_comes_before_if_match_and_a_pin seed=1 commit=affc16779e790b9b09d2dfd776dd755dcd25e112 assertion=transition 4024: a repeat of "seed-pinned-19" across the deploy answered Applied { position: 30 }, and must answer Replayed { position: 30 }

The same with main merged in, at the commit below.

scenario=a_repeat_comes_before_if_match_and_a_pin seed=1 commit=d753e4da4f1ffd5ae935de4f3e5b1caf9787af19 assertion=transition 7452: the deploy of the version after was never answered

## A platform log's key

The unit's first user found that a platform log keeps no caller key as a record's log does (`docs/NOT-WIRED.md`, "A platform log compares a key with its action and principal, not its params"). These two scenarios hold S-COMMIT-03 on a tenant's platform log (S-LOG-11) over the production API, on the first path's world: real nodes, `POST /apps` with an `Idempotency-Key`, and the tenant's log. They ran at the commit below, which is main as it is with only these scenarios added, through `ws-run`, on seeds 0 to 2, after clippy on the scenarios crate and `checks/46-limits` found nothing in these files. Each failed on all three seeds on its first assertion, the one the missing behaviour reaches first: the API keys a platform log by the caller's key, path and body, and `PlatformMachine::handle` takes a key found with another principal as new, so both answers below are a second app under a used key. These are the seed 0 lines, pasted as `temper-v2 dst` printed them.

scenario=a_platform_key_with_another_body_is_a_conflict seed=0 commit=1afc394661086fbf44035e89380baffefb07a11b assertion=Ann's z two under k-z, the key of her z one should have been 409 key_conflict, and got 200 {"app":"ede208a4adf2cf6fe88350b08f783444","position":3}
scenario=a_platform_key_from_another_caller_is_a_conflict seed=0 commit=1afc394661086fbf44035e89380baffefb07a11b assertion=Cara's w one under k-w, Ann's key should have been 409 key_conflict, and got 200 {"app":"ede208a4adf2cf6fe88350b08f783444","position":3}

What each holds after that has not run, and the builder is the first to meet it: that the log gained no row, that the first request's repeat gets its first receipt (the same app at the same position) after the conflict and from the log's next holder, and, in the second, a workload under the seed's faults in which Ann and Cara send under four shared keys with the same and other bodies while Ann repeats, after which no node's copy of the tenant's log holds a key in two rows or more apps than its keys allow, and Ann's repeat still gets its first receipt. If a scenario is wrong, say so.

The check of the log under faults reads every node's copy once the faults are over, and before them, not on every transition: the first path's world, which these use and which is not this unit's, has no hook for it. A row a key committed twice stays in the copy that holds it, so it shows there.

These use the first path's world through one new line in `scenarios/read/first-path/mod.rs`, which exports it, and `platform_keys.rs` beside them. `accounts.rs` and the scenarios above are not touched.

What the builder fills in, none of it written here: the API's key for a platform log, which `job_with` in `crates/temper-api/src/lib.rs` makes from the caller's key, path and body; a platform commit's params digest, which `PlatformMachine::handle` in `crates/temper-kernel/src/platform.rs` leaves empty; and in that `handle`, a key found with another action, params digest or principal answered as a typed key conflict that commits nothing, `409 key_conflict` in `crates/temper-api/src/refusal.rs`.
