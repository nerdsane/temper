# Red

One start path that adds no move (S-CLUSTER-02), ready means recovered (S-CLUSTER-03) and failure that stays in its actor or app (S-TENANT-05), on the real machines through the simulator. Each scenario ran at the commit below, where a node's start does nothing beyond the runtime's own: nothing reads the operator's configuration, nothing lists an actor's files before claiming it, `MoveTable::bundle_of` has no caller, and `NodeView::start_status`, `NodeView::start_reports` and `World::app_status` are the production signatures with no body doing the work. Each failed on its own assertion on seeds 0, 1 and 2.

scenario=first_start_records_the_platform_issuer_once seed=0 commit=da6ee4c3b354d0b0b9bcbeeb077158dd3eac7e9b assertion=transition 161: the operator's configuration names a platform issuer, and the cluster's log holds none
scenario=no_later_start_adds_a_move seed=0 commit=da6ee4c3b354d0b0b9bcbeeb077158dd3eac7e9b assertion=transition 161: the cluster's first start recorded no platform issuer, so no start here is a later one
scenario=a_configured_value_that_differs_is_reported_not_applied seed=0 commit=da6ee4c3b354d0b0b9bcbeeb077158dd3eac7e9b assertion=transition 264: node 1 booted on a configured issuer that differs from the stored one, and reported []
scenario=a_read_of_nothing_claims_nothing seed=0 commit=da6ee4c3b354d0b0b9bcbeeb077158dd3eac7e9b assertion=transition 74: a read on nothing-read, which has no files, left owner epoch Some(1), files [StoredFile { epoch: 1, txid: 1, snapshot: true }], a claim true, a handler true
scenario=ready_means_recovered seed=0 commit=da6ee4c3b354d0b0b9bcbeeb077158dd3eac7e9b assertion=transition 67: a caller's request ran on r1 on node 1, whose start there reports Some(Starting)
scenario=a_full_store_reports_failed_and_delays_no_one seed=0 commit=da6ee4c3b354d0b0b9bcbeeb077158dd3eac7e9b assertion=transition 92: beside-it committed a move beside a full disk and no node reports it ready: [(1, Starting), (2, Starting), (3, Starting)]
scenario=boot_with_a_corrupt_record_and_a_malformed_bundle seed=0 commit=da6ee4c3b354d0b0b9bcbeeb077158dd3eac7e9b assertion=transition 5310: t00000000000000000000000000000003-a0000000000000000000000000000000c-order can't start, and a read of it was told Some(Absent { reflects: Reflects { actor: "t00000000000000000000000000000003-a0000000000000000000000000000000c-order", position: None } })

What the builder fills in, by what the scenarios call: `temper_kernel::start`'s types are the words; `Options::operator`, `Sim::configure_operator`, `Sim::call`, `Sim::fail_listings`, `NodeView::start_status`, `NodeView::start_reports` and `World::app_status` are in `crates/temper-sim/src/lib.rs`, each with nothing behind it yet. `Sim::rot_stored_files` is finished: it is the fault that makes the corrupt record, since the runtime's own audit refuses a damaged disk's page reaching the bucket by a snapshot, so a bad row on a holder's disk can't outlive that holder.

What each red has already been through on the real code: `boot_with_a_corrupt_record_and_a_malformed_bundle` gets past the rotted record, whose calls fail, the healthy actors, a timer beside it and a new actor, and is red at the malformed bundle. `a_full_store_reports_failed_and_delays_no_one` gets past the move beside the full disk, and is red at the first status it asks for.

Clauses with no scenario here yet, and why:

- S-CLUSTER-02: serving the deploy its node has adopted, and never a hash older than its actor's last commit records. An actor's `Serving` is fixed for a run until the control actor lands, so this waits for `deploy-one-node`, whose scenarios cover the restart half.
- S-CLUSTER-03: resuming pending intents, messages and calling modules' runs, and journaling a start with no end as unknown. Nothing delivers those on main yet (`messages-between-actors`, `outside-effects`).
- S-TENANT-05: a failed module call. No module host is on a path yet.

## Red again, on the tree green will have

The lines at the top can't count any more: `crates/temper-scenarios/src/workload.rs` changed under another unit after them, and the ledger reads that as another scenario. Every Rust file these scenarios share is the same from the commit below to green. So each ran again at that commit, which holds what green holds with three stand-ins: `NodeStarts::status` says every start is starting, `NodeStarts::next_ask` asks the cluster's log nothing, and `at_the_door` sends everything to the actor. The commit after these lines takes the stand-ins back, and nothing else. Each failed on its own assertion on seeds 0, 1 and 2, on a workspace through `ws-run`.

scenario=first_start_records_the_platform_issuer_once seed=0 commit=4db1527c882210a5e9b5c4c468e2702719c787bc assertion=transition 163: the operator's configuration names a platform issuer, and the cluster's log holds none
scenario=first_start_records_the_platform_issuer_once seed=1 commit=4db1527c882210a5e9b5c4c468e2702719c787bc assertion=transition 163: the operator's configuration names a platform issuer, and the cluster's log holds none
scenario=first_start_records_the_platform_issuer_once seed=2 commit=4db1527c882210a5e9b5c4c468e2702719c787bc assertion=transition 141: the operator's configuration names a platform issuer, and the cluster's log holds none
scenario=no_later_start_adds_a_move seed=0 commit=4db1527c882210a5e9b5c4c468e2702719c787bc assertion=transition 163: the cluster's first start recorded no platform issuer, so no start here is a later one
scenario=no_later_start_adds_a_move seed=1 commit=4db1527c882210a5e9b5c4c468e2702719c787bc assertion=transition 163: the cluster's first start recorded no platform issuer, so no start here is a later one
scenario=no_later_start_adds_a_move seed=2 commit=4db1527c882210a5e9b5c4c468e2702719c787bc assertion=transition 141: the cluster's first start recorded no platform issuer, so no start here is a later one
scenario=a_configured_value_that_differs_is_reported_not_applied seed=0 commit=4db1527c882210a5e9b5c4c468e2702719c787bc assertion=transition 268: node 1 booted on a configured issuer that differs from the stored one, and reported []
scenario=a_configured_value_that_differs_is_reported_not_applied seed=1 commit=4db1527c882210a5e9b5c4c468e2702719c787bc assertion=transition 268: node 1 booted on a configured issuer that differs from the stored one, and reported []
scenario=a_configured_value_that_differs_is_reported_not_applied seed=2 commit=4db1527c882210a5e9b5c4c468e2702719c787bc assertion=transition 246: node 1 booted on a configured issuer that differs from the stored one, and reported []
scenario=a_read_of_nothing_claims_nothing seed=0 commit=4db1527c882210a5e9b5c4c468e2702719c787bc assertion=transition 76: a read on nothing-read, which has no files, left owner epoch Some(1), files [StoredFile { epoch: 1, txid: 1, snapshot: true }], a claim true, a handler true
scenario=a_read_of_nothing_claims_nothing seed=1 commit=4db1527c882210a5e9b5c4c468e2702719c787bc assertion=transition 76: a read on nothing-read, which has no files, left owner epoch Some(1), files [StoredFile { epoch: 1, txid: 1, snapshot: true }], a claim true, a handler true
scenario=a_read_of_nothing_claims_nothing seed=2 commit=4db1527c882210a5e9b5c4c468e2702719c787bc assertion=transition 78: a read on nothing-read, which has no files, left owner epoch Some(1), files [StoredFile { epoch: 1, txid: 1, snapshot: true }], a claim true, a handler true
scenario=ready_means_recovered seed=0 commit=4db1527c882210a5e9b5c4c468e2702719c787bc assertion=transition 69: a caller's request ran on r1 on node 1, whose start there reports Some(Starting)
scenario=ready_means_recovered seed=1 commit=4db1527c882210a5e9b5c4c468e2702719c787bc assertion=transition 69: a caller's request ran on r1 on node 1, whose start there reports Some(Starting)
scenario=ready_means_recovered seed=2 commit=4db1527c882210a5e9b5c4c468e2702719c787bc assertion=transition 71: a caller's request ran on r1 on node 1, whose start there reports Some(Starting)
scenario=a_full_store_reports_failed_and_delays_no_one seed=0 commit=4db1527c882210a5e9b5c4c468e2702719c787bc assertion=transition 94: beside-it committed a move beside a full disk and no node reports it ready: [(1, Starting), (2, Starting), (3, Starting)]
scenario=a_full_store_reports_failed_and_delays_no_one seed=1 commit=4db1527c882210a5e9b5c4c468e2702719c787bc assertion=transition 94: beside-it committed a move beside a full disk and no node reports it ready: [(1, Starting), (2, Starting), (3, Starting)]
scenario=a_full_store_reports_failed_and_delays_no_one seed=2 commit=4db1527c882210a5e9b5c4c468e2702719c787bc assertion=transition 96: beside-it committed a move beside a full disk and no node reports it ready: [(1, Starting), (2, Starting), (3, Starting)]
scenario=boot_with_a_corrupt_record_and_a_malformed_bundle seed=0 commit=4db1527c882210a5e9b5c4c468e2702719c787bc assertion=transition 8072: t00000000000000000000000000000003-a0000000000000000000000000000000b-beside answered beside the failures and no node reports it ready: [(1, Starting), (2, Starting), (3, Starting)]
scenario=boot_with_a_corrupt_record_and_a_malformed_bundle seed=1 commit=4db1527c882210a5e9b5c4c468e2702719c787bc assertion=transition 7325: t00000000000000000000000000000003-a0000000000000000000000000000000b-beside answered beside the failures and no node reports it ready: [(1, Starting), (2, Starting), (3, Starting)]
scenario=boot_with_a_corrupt_record_and_a_malformed_bundle seed=2 commit=4db1527c882210a5e9b5c4c468e2702719c787bc assertion=transition 6554: t00000000000000000000000000000003-a0000000000000000000000000000000b-beside answered beside the failures and no node reports it ready: [(1, Starting), (2, Starting), (3, Starting)]

## Under the door

`starting.rs`'s app permitted moves and no read, so a real default deny refused every caller's read. It now permits an agent, the kind `the_agent()` reads as, to read an order, and nothing asserts less. These ran at the commit below, where no machine has a door and a machine with none moves nothing, each failing on its own script, on seed 1, through `ws-run`.

scenario=a_read_of_nothing_claims_nothing seed=1 commit=7f1576e9b4e0fddf9f8b130e58358502bc9e8401 assertion=transition 52: a first move was told Some(Failed { code: PolicyEngine, reflects: Reflects { actor: "real", position: None } })
scenario=ready_means_recovered seed=1 commit=7f1576e9b4e0fddf9f8b130e58358502bc9e8401 assertion=transition 76: Hold on r1 from node 1 was told Some(Failed { code: PolicyEngine, reflects: Reflects { actor: "r1", position: None } })
scenario=boot_with_a_corrupt_record_and_a_malformed_bundle seed=1 commit=7f1576e9b4e0fddf9f8b130e58358502bc9e8401 assertion=transition 76: Open on t00000000000000000000000000000003-a0000000000000000000000000000000b-corrupt from node 1 was told Some(Failed { code: PolicyEngine, reflects: Reflects { actor: "t00000000000000000000000000000003-a0000000000000000000000000000000b-corrupt", position: None } })
scenario=a_full_store_reports_failed_and_delays_no_one seed=1 commit=7f1576e9b4e0fddf9f8b130e58358502bc9e8401 assertion=transition 88: Open on beside-it from node 2 was told Some(Failed { code: PolicyEngine, reflects: Reflects { actor: "beside-it", position: None } })

`first_start_records_the_platform_issuer_once`, `no_later_start_adds_a_move` and `a_configured_value_that_differs_is_reported_not_applied` ask only the platform's log, so they passed on seeds 1 to 3 at that commit, with no door to miss. Their own files did not change, so their reds above still count.
