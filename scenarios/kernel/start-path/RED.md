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
