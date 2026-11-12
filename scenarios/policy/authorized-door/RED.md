# Red

One default-deny policy set per app (S-POLICY-01), on the real machine through the simulator. Each scenario ran at the commit below, where `MachineFrom<T>` makes a machine that asks no policy, so every move commits whatever the app's statements say. Each failed on its own assertion, on three seeds of three, through `ws-run`, so the simulator's record of them is in that workspace's clone. A real door on the machine is what turns these green.

scenario=no_statement_permits_no_move seed=1 commit=b28f0e3e4182fc3fc942ad087e4dd1aefcab956b assertion=transition 128: note-script on node 1 at position 2: Person moving NotePin wrote a record, and no statement permits it
scenario=an_app_with_no_statements_moves_nothing seed=1 commit=b28f0e3e4182fc3fc942ad087e4dd1aefcab956b assertion=transition 72: note-script on node 1 at position 0: Person moving NoteOpen wrote a record, and no statement permits it
scenario=a_fire_no_statement_permits_changes_nothing seed=1 commit=b28f0e3e4182fc3fc942ad087e4dd1aefcab956b assertion=transition 107: note-fired on node 1 at position 2: Person moving NoteRemind wrote a record, and no statement permits it

The lines above can no longer count. Merging main changed a line of `scenarios/kernel/commit-core/mod.rs`, which is more than the ledger forgives, and `scenarios/door/declared-destinations/world.rs` now gives its app the permits its scenarios need, since a real default deny would refuse an app with no statement. Neither touches a script here, and `MachineFrom<T>` still asks no policy. So the same three ran again at the commit below, with main merged in, one seed each through `ws-run`, and each failed on the same assertion as before.

scenario=no_statement_permits_no_move seed=1 commit=84b7499b24782437bbb8b021009b428d580bcf83 assertion=transition 128: note-script on node 1 at position 2: Person moving NotePin wrote a record, and no statement permits it
scenario=an_app_with_no_statements_moves_nothing seed=1 commit=84b7499b24782437bbb8b021009b428d580bcf83 assertion=transition 72: note-script on node 1 at position 0: Person moving NoteOpen wrote a record, and no statement permits it
scenario=a_fire_no_statement_permits_changes_nothing seed=1 commit=84b7499b24782437bbb8b021009b428d580bcf83 assertion=transition 107: note-fired on node 1 at position 2: Person moving NoteRemind wrote a record, and no statement permits it

Those lines stopped counting too, since the policy engine's work changed `crates/temper-scenarios/src/workload.rs`. Here is what `MachineFrom<T>` does with that work merged in and main with it, where its machine still has no door, one seed each through `ws-run`, each failing on the same assertion as before.

scenario=no_statement_permits_no_move seed=1 commit=42c05925d2e640180a56e10c44d65ecfdb45e6ca assertion=transition 128: note-script on node 1 at position 2: Person moving NotePin wrote a record, and no statement permits it
scenario=an_app_with_no_statements_moves_nothing seed=1 commit=42c05925d2e640180a56e10c44d65ecfdb45e6ca assertion=transition 72: note-script on node 1 at position 0: Person moving NoteOpen wrote a record, and no statement permits it
scenario=a_fire_no_statement_permits_changes_nothing seed=1 commit=42c05925d2e640180a56e10c44d65ecfdb45e6ca assertion=transition 107: note-fired on node 1 at position 2: Person moving NoteRemind wrote a record, and no statement permits it

Those lines stopped counting too. `Watching` printed its function in its `Debug`, which `checks/47-determinism` refuses, so it now writes `Debug` by hand and leaves the function out, and `must_refuse` now takes only `RefusedFor::PolicyRefused`, since that is on main. `scenarios/kernel/commit-core/books.rs` and other scenarios changed with them, for the same door. Here is what `MachineFrom<T>` does at the commit below, one before the door with main merged in, where its machine still has no door, each failing on the same assertion as before.

scenario=no_statement_permits_no_move seed=1 commit=f037076aa39bcdb280fa3957ea5a3737eeaade3a assertion=transition 132: note-script on node 1 at position 2: Person moving NotePin wrote a record, and no statement permits it
scenario=an_app_with_no_statements_moves_nothing seed=1 commit=f037076aa39bcdb280fa3957ea5a3737eeaade3a assertion=transition 74: note-script on node 1 at position 0: Person moving NoteOpen wrote a record, and no statement permits it
scenario=a_fire_no_statement_permits_changes_nothing seed=1 commit=f037076aa39bcdb280fa3957ea5a3737eeaade3a assertion=transition 110: note-fired on node 1 at position 2: Person moving NoteRemind wrote a record, and no statement permits it

Those lines stopped counting too, since main's merge changed `crates/temper-scenarios/src/heavy.rs`, which all these share. Here is the same at the commit below, with that main merged in and the real door's types in their crates, where the machine still has no door. Each failed on the same assertion, on seed 1, through `ws-run`.

scenario=no_statement_permits_no_move seed=1 commit=33062c555bedbaba1c33aa5f6c8352d3d6161019 assertion=transition 132: note-script on node 1 at position 2: Person moving NotePin wrote a record, and no statement permits it
scenario=an_app_with_no_statements_moves_nothing seed=1 commit=33062c555bedbaba1c33aa5f6c8352d3d6161019 assertion=transition 74: note-script on node 1 at position 0: Person moving NoteOpen wrote a record, and no statement permits it
scenario=a_fire_no_statement_permits_changes_nothing seed=1 commit=33062c555bedbaba1c33aa5f6c8352d3d6161019 assertion=transition 110: note-fired on node 1 at position 2: Person moving NoteRemind wrote a record, and no statement permits it

`another_apps_statements_decide_nothing` is new, on two apps of one tenant and the real `ServedMachine`. It ran at the commit below, where the machine still has no door, so the other app's permit let a move through, on seed 1, through `ws-run`.

scenario=another_apps_statements_decide_nothing seed=1 commit=728e31ebea5f1e2b5210ed4b2d7b3ca408c46699 assertion=transition 102: t00000000000000000000000000000009-a00000000000000000000000000000001-note-script on node 1 at position 2: Person moving NotePin wrote a record, and its own app's statements do not permit it

`another_apps_statements_decide_nothing` passed before its line above reached the first parent, so it took a change of comment and this new red, at a commit where no host hands a machine its door, on seed 1, through `ws-run`. Its first move is refused, where its own app permits it.

scenario=another_apps_statements_decide_nothing seed=1 commit=af45c51e1437b7eaed0bf7b3fefbf77b2810df1c assertion=transition 76: NoteOpen on t00000000000000000000000000000009-a00000000000000000000000000000001-note-script is what its own app permits, and it answered Refused { reason: EngineError { why: "no host has handed this machine a policy door" } }

`a_new_version_replaces_the_policy_whole` is new, on a real deploy of a second bundle through its control actor and a node following the pointer. It ran at the commit below, where `MoveMachine::serve_under` swaps the table and leaves the door it was first handed, which is the stale forbid: a loaded note took a move only the old bundle's statements permit, under the new bundle's hash. Three seeds of three, through `ws-run`, with `temper-v2 dst`.

scenario=a_new_version_replaces_the_policy_whole seed=0 commit=33a9ffb9a5b131edb7301b36fd2d007e98d7a391 assertion=transition 251: t0000000000000000000000000000000b-a00000000000000000000000000000001-note-loaded on node 1 at position 2: Person moving NoteTouch wrote a record under bundle-forbids-a-touch, which does not permit it
scenario=a_new_version_replaces_the_policy_whole seed=1 commit=33a9ffb9a5b131edb7301b36fd2d007e98d7a391 assertion=transition 249: t0000000000000000000000000000000b-a00000000000000000000000000000001-note-loaded on node 1 at position 2: Person moving NoteTouch wrote a record under bundle-forbids-a-touch, which does not permit it
scenario=a_new_version_replaces_the_policy_whole seed=2 commit=33a9ffb9a5b131edb7301b36fd2d007e98d7a391 assertion=transition 249: t0000000000000000000000000000000b-a00000000000000000000000000000001-note-loaded on node 1 at position 2: Person moving NoteTouch wrote a record under bundle-forbids-a-touch, which does not permit it

rustfmt changed `a_new_version_replaces_the_policy_whole`'s file, so it ran again at the commit below, where no move follows its app's pointer at all, on seed 1, through `ws-run`.

scenario=a_new_version_replaces_the_policy_whole seed=1 commit=affc16779e790b9b09d2dfd776dd755dcd25e112 assertion=transition 265: NoteTouch on t0000000000000000000000000000000b-a00000000000000000000000000000001-note-loaded is what its bundle forbids, and it answered Applied { position: 2 }

Main's merge changed `notes.rs`, so it ran again at the commit below, on seed 1, through `ws-run`.

scenario=a_new_version_replaces_the_policy_whole seed=1 commit=d753e4da4f1ffd5ae935de4f3e5b1caf9787af19 assertion=transition 281: NoteTouch on t0000000000000000000000000000000b-a00000000000000000000000000000001-note-loaded is what its bundle forbids, and it answered Applied { position: 2 }

These lines hold only while nothing shared changes between them and the first green commit: under `scenarios/` and `crates/temper-scenarios/`, a new file, a `RED.md`, another scenario's own file or a line added to a `main.rs`, a `mod.rs` or a `Cargo.toml` is fine, and anything else, such as `workload.rs` or `orders.rs`, needs a new red.

These say less than each scenario holds. Each stopped at the first move it must refuse, so no later line of a script has run, and no seed reached its faults or its workload. A builder may find a script wrong and can say so.

## What the scenarios need of the machine

- `Sim::<MachineFrom<T>>` reaches the real door with a `T` that gives only `table()` and `serving()`, as every scenario's `MoveTable` does. A core crate can't name Cedar, so what hands a machine its door has to sit outside `temper-kernel`.
- `must_refuse` takes only `RefusedFor::PolicyRefused`, so no other refusal can satisfy a line of a script. No action here has a guard and each script asks from a status its action takes, so policy is all that should refuse.
- A fire policy refuses leaves one row holding `fired` and `refused` and writing nothing, which is what the policy engine's branch does for a kernel move.

## What these do not cover yet

`a_new_version_replaces_the_policy_whole` holds the stale forbid and the permit that comes back (L2-112) on one node, on a loaded actor, on one that starts after the deploy, and after a restart, and that the other of two apps doesn't change. What isn't reached yet:

- **The variant on another node: not yet.** S-POLICY-01's planted defect, "a node serving another of the app's actors decides that request under the old version after the deploy is answered", needs the barrier beyond one node, and that waits on `cluster-and-barrier` (S-CLUSTER-01, S-EVOLVE-03's Status line). So S-POLICY-01's row stays held for it (`promises/held.txt`).
- **A statement's stable name.** S-POLICY-01's default says what to read: a refusal a forbid decided carries the statement's name, a digest of what it says scoped by the tenant and app serving it, and a move no statement permits names none. `RefusedFor::PolicyRefused` on the policy branch carries nothing, and it isn't on main, so no script can read a name yet. A scenario to come, `a_forbid_names_what_it_says`, needs that variant to carry the name, and another bundle or app to compare against, so it goes with the two above. A forbid moved within its bundle answers the same name, a forbid whose words changed answers a new one, the same forbid in two apps answers two names, two statements that say the same thing answer one, and a move with no permit answers no name.

## What the door round added

`docs/DST-STRENGTH.md`, "The door round", ran wrong changes against the door, on main with it, and these are what passed. Each ran at the commit in its line, which took out what its scenario tests, through `ws-run`, on seed 1. The commit after these lines puts the code back byte for byte and fixes what was wrong as it stood.

A move that holds grants, one under an If-Match, an intent and a message each ask no door there, an intent's being the one that commit took out. What the door let through for one write can't be taken for another.

scenario=a_commit_writes_what_the_door_let_through_there seed=1 commit=0a7dcf86f5684a848265cec5685077638773ebd8 assertion=transition 215: order-script on node 1: position 6 wrote Order order-script, and the door let no such write through for that position

The `if` in `through_the_door` is out there, so a permit for another position or another record writes.

scenario=a_door_that_answers_for_another_write_moves_nothing seed=1 commit=0a7dcf86f5684a848265cec5685077638773ebd8 assertion=transition 74: order-astray on node 1: position 0 wrote ["order-astray"] under a value the door gave for another write

A door a node hands over names its statements in no scope there. This is the scenario `a_forbid_names_what_it_says` above asks for, on a node's own door: it reads a forbid's name in two apps, moved, said twice and changed.

scenario=the_same_words_in_two_apps_are_two_statements seed=1 commit=0a7dcf86f5684a848265cec5685077638773ebd8 assertion=transition 128: the same words in two apps are two statements, and both answered statement_fcc738259b8980d1a5bf3472d66e2e0ef3b4acc79bebbeb9c4779d55dd3b513b

Main's code as it stood: finding 118, a node's door with no policy door. A person a statement permits heard an engine error, and a stranger heard a first move's guard.

scenario=a_guard_at_a_nodes_door_says_nothing_to_a_stranger seed=1 commit=0a7dcf86f5684a848265cec5685077638773ebd8 assertion=transition 76: at a node's door, a stranger heard Some(Guard { action: Name("NoteGated"), sentence: Sentence(the gate is shut), printed: "false" })

Main's code as it stood: finding 119, a machine with no door reading every field.

scenario=a_machine_no_one_handed_a_door_reads_nothing seed=1 commit=0a7dcf86f5684a848265cec5685077638773ebd8 assertion=transition 175: note-doorless has no door to ask, and a read of it was told 4 fields

There a door is made over what its machine was made knowing, before its actor loads its bundle, and a repeated statement weighs nothing.

scenario=a_door_is_over_the_bundle_its_actor_loads seed=1 commit=0a7dcf86f5684a848265cec5685077638773ebd8 assertion=transition 88: note-loaded on node 1 at position 1: Person moving NoteSeal wrote a record, and no statement permits it
scenario=a_repeated_statement_still_weighs seed=1 commit=0a7dcf86f5684a848265cec5685077638773ebd8 assertion=transition 74: note-script on node 1: NoteOpen wrote a record past its budget

Main's merge changed `notes.rs`, which these share, so the lines above stop counting. The same again at the commit below, which takes out the same code, through `ws-run`, on seed 1. The commit after these lines puts the code back byte for byte.

scenario=a_commit_writes_what_the_door_let_through_there seed=1 commit=f771d37c5a705c84d040b287e8e217bbd2b61ad8 assertion=transition 215: order-script on node 1: position 6 wrote Order order-script, and the door let no such write through for that position
scenario=a_door_that_answers_for_another_write_moves_nothing seed=1 commit=f771d37c5a705c84d040b287e8e217bbd2b61ad8 assertion=transition 74: order-astray on node 1: position 0 wrote ["order-astray"] under a value the door gave for another write
scenario=the_same_words_in_two_apps_are_two_statements seed=1 commit=f771d37c5a705c84d040b287e8e217bbd2b61ad8 assertion=transition 128: the same words in two apps are two statements, and both answered statement_fcc738259b8980d1a5bf3472d66e2e0ef3b4acc79bebbeb9c4779d55dd3b513b
scenario=a_guard_at_a_nodes_door_says_nothing_to_a_stranger seed=1 commit=f771d37c5a705c84d040b287e8e217bbd2b61ad8 assertion=transition 76: at a node's door, a stranger heard Some(Guard { action: Name("NoteGated"), sentence: Sentence(the gate is shut), printed: "false" })
scenario=a_machine_no_one_handed_a_door_reads_nothing seed=1 commit=f771d37c5a705c84d040b287e8e217bbd2b61ad8 assertion=transition 175: note-doorless has no door to ask, and a read of it was told 4 fields
scenario=a_door_is_over_the_bundle_its_actor_loads seed=1 commit=f771d37c5a705c84d040b287e8e217bbd2b61ad8 assertion=transition 88: note-loaded on node 1 at position 1: Person moving NoteSeal wrote a record, and no statement permits it
scenario=a_repeated_statement_still_weighs seed=1 commit=f771d37c5a705c84d040b287e8e217bbd2b61ad8 assertion=transition 74: note-script on node 1: NoteOpen wrote a record past its budget

`a_machine_no_one_handed_a_door_reads_nothing` hands on what main's new `told_on_nothing` takes, so its line above stops counting. The commit below reads every field under no door again, on seed 1, through `ws-run`, and the commit after this line puts the code back.

scenario=a_machine_no_one_handed_a_door_reads_nothing seed=1 commit=d1b0b4a6d66b1b52d2a578924d63cd41314df4e9 assertion=transition 175: note-doorless has no door to ask, and a read of it was told 4 fields

Main brought policy first, which decides before the step, and changed `crates/temper-scenarios/src/heavy.rs`, which these share, so the lines above stop counting. The commit below takes out the same code as it stands on policy first, and policy first's own ask as its red took it out (e85902ed3), through `ws-run`, on seed 1. The commit after these lines puts the code back byte for byte.

scenario=a_commit_writes_what_the_door_let_through_there seed=1 commit=4cf00c11d0e12ce4d0ef72400afa4d86961244fe assertion=transition 215: order-script on node 1: position 6 wrote Order order-script, and the door let no such write through for that position
scenario=a_door_that_answers_for_another_write_moves_nothing seed=1 commit=4cf00c11d0e12ce4d0ef72400afa4d86961244fe assertion=transition 74: order-astray on node 1: position 0 wrote ["order-astray"] under a value the door gave for another write
scenario=the_same_words_in_two_apps_are_two_statements seed=1 commit=4cf00c11d0e12ce4d0ef72400afa4d86961244fe assertion=transition 128: the same words in two apps are two statements, and both answered statement_fcc738259b8980d1a5bf3472d66e2e0ef3b4acc79bebbeb9c4779d55dd3b513b
scenario=a_guard_at_a_nodes_door_says_nothing_to_a_stranger seed=1 commit=4cf00c11d0e12ce4d0ef72400afa4d86961244fe assertion=transition 76: at a node's door, a stranger heard Some(Guard { action: Name("NoteGated"), sentence: Sentence(the gate is shut), printed: "false" })
scenario=a_machine_no_one_handed_a_door_reads_nothing seed=1 commit=4cf00c11d0e12ce4d0ef72400afa4d86961244fe assertion=transition 175: note-doorless has no door to ask, and a read of it was told 4 fields
scenario=a_door_is_over_the_bundle_its_actor_loads seed=1 commit=4cf00c11d0e12ce4d0ef72400afa4d86961244fe assertion=transition 88: note-loaded on node 1 at position 1: Person moving NoteSeal wrote a record, and no statement permits it
scenario=a_repeated_statement_still_weighs seed=1 commit=4cf00c11d0e12ce4d0ef72400afa4d86961244fe assertion=transition 74: note-script on node 1: NoteOpen wrote a record past its budget

Main gave `ActorMachine` new methods, so `a_machine_no_one_handed_a_door_reads_nothing` hands them on to its machine, and its line above stops counting. The commit below reads every field under no door again, through `ws-run`, on seed 1. The commit after this line puts the code back byte for byte.

scenario=a_machine_no_one_handed_a_door_reads_nothing seed=1 commit=9008543fd83e9c9649c746f301d03043db94e96a assertion=transition 175: note-doorless has no door to ask, and a read of it was told 4 fields
The scenario's match of what a bundle says is a `matches!` now, as `20-lint`'s clippy asks, so it ran red again on its new text: at the commit below a door stays the one its machine was made with (`MoveMachine::serve_under` swaps the table and not the door), and the next commit undoes that.

scenario=a_new_version_replaces_the_policy_whole seed=0 commit=e333a63f1448a9521417692efa0a0d3753e49f45 assertion=transition 251: t0000000000000000000000000000000b-a00000000000000000000000000000001-note-loaded on node 1 at position 2: Person moving NoteTouch wrote a record under 2e1d0c3b4a5968778695a4b3c2d1e0f12e1d0c3b4a5968778695a4b3c2d1e0f1, which does not permit it
scenario=a_new_version_replaces_the_policy_whole seed=1 commit=e333a63f1448a9521417692efa0a0d3753e49f45 assertion=transition 249: t0000000000000000000000000000000b-a00000000000000000000000000000001-note-loaded on node 1 at position 2: Person moving NoteTouch wrote a record under 2e1d0c3b4a5968778695a4b3c2d1e0f12e1d0c3b4a5968778695a4b3c2d1e0f1, which does not permit it
scenario=a_new_version_replaces_the_policy_whole seed=2 commit=e333a63f1448a9521417692efa0a0d3753e49f45 assertion=transition 249: t0000000000000000000000000000000b-a00000000000000000000000000000001-note-loaded on node 1 at position 2: Person moving NoteTouch wrote a record under 2e1d0c3b4a5968778695a4b3c2d1e0f12e1d0c3b4a5968778695a4b3c2d1e0f1, which does not permit it

Main typed `recovered` as `NotRecovered`, so `a_machine_no_one_handed_a_door_reads_nothing` hands that on, and its lines above stop counting. At the commit below, the door branch merged with main and the round's wrong changes put back (`redtree2`), it reads every field under no door again, through `ws-run`, on seed 1. The commit after this line is the merge with the code back byte for byte.

scenario=a_machine_no_one_handed_a_door_reads_nothing seed=1 commit=dbb9d50439c4ef24903ce925957fce929ae0bbd8 assertion=transition 175: note-doorless has no door to ask, and a read of it was told 4 fields

Main's drawn faults now reach a door's listing (R-7), and a caller there can be told no connection, which says nothing ran. So `a_guard_at_a_nodes_door_says_nothing_to_a_stranger` asks again when told that, up to 16 times, as `starting.rs` does, and its line above stops counting. At the commit below, the door branch merged with main and the round's wrong changes put back (`redtree2`), it fails again, through `ws-run`, on seed 1. `an_ask_at_a_nodes_door_is_its_statements_to_answer` stays off main until it passes 200 seeds: asking again the same way, it ran out on 5 of 200 at d92a5ecc4, and it waits on the branch `work/door-ask-at` with its lines. The commit after this line is the merge with the code back byte for byte.

scenario=a_guard_at_a_nodes_door_says_nothing_to_a_stranger seed=1 commit=9ee24d2d465a8f17c28216ffce897724b3aa8045 assertion=transition 80: at a node's door, a stranger heard Some(Guard { action: Name("NoteGated"), sentence: Sentence(the gate is shut), printed: "false" })

## The world asks its orders as a node's door names them (DST-FINDINGS 129)

DST-FINDINGS 129's fix (on main at 20e3ffcc7) sends every message to the actor the door names for its receiver's type and id, so `OrderTold` went to `Order-order-told`, while this world still asked `order-told` and `order-script` by their ids alone: the script opened those orders in actors no message reaches, and `a_commit_writes_what_the_door_let_through_there` went red on main. Now `witnessed.rs` asks each order where the door names it (`at_the_door`, production's `temper_kernel::claims::name_at_the_door`), and the scenario holds its refused and written moves under those names. `witnessed.rs` is shared with `a_door_that_answers_for_another_write_moves_nothing`, so the shared file moved, and every line above for these two scenarios stops counting.

`a_commit_writes_what_the_door_let_through_there`'s red is main as it stands: its text before this change, at 20e3ffcc7, through `ws-run`, failed on seeds 0, 1 and 2 (the lines below). This change is its green.

`a_door_that_answers_for_another_write_moves_nothing`'s red is owed. No plant in `plants/` targets it, so the standard plant runner has none to apply, and its lines above were taken with the door round's wrong changes put back by hand in the code, which is not done again here. Its row is in `run/held-for-sesh.md`.

scenario=a_commit_writes_what_the_door_let_through_there seed=0 commit=20e3ffcc7dccc84f5ca85b4675efee2c0ee8fa64 assertion=transition 431: OrderTold on order-told came due, and no view of its log holds its refusal
scenario=a_commit_writes_what_the_door_let_through_there seed=1 commit=20e3ffcc7dccc84f5ca85b4675efee2c0ee8fa64 assertion=transition 423: OrderTold on order-told came due, and no view of its log holds its refusal
scenario=a_commit_writes_what_the_door_let_through_there seed=2 commit=20e3ffcc7dccc84f5ca85b4675efee2c0ee8fa64 assertion=transition 409: OrderTold on order-told came due, and no view of its log holds its refusal

## Red with faults drawn in waits and tonight's fault kinds (decision 183, stream C, 11 November)

With faults drawn in `Sim::pass` and in a revived node's recovery, and the fault kinds added that night (a request that
outlives its sender, a disk failing reads for a handler's poll, a 409 on a timer entry, a handler holding its thread, a slow
store and network, an answer lost at the I/O boundary), at the checks' seeds on `work/dstp-c-waits` 3363c84c8, these
scenarios fail where main's own run does not. They stay in the checks, red where they fail; no scenario, assertion or bound
here changed for it. Each line says what it said and why, as far as that is known (routed in
run/unit-notes/dst-pathologies.md):

- `a_fire_no_statement_permits_changes_nothing` seeds 0: "note-fired's reminder came due, and no view of its log holds". Cause: a timer promise under faults in waits (F: reproduce and triage).
- `a_new_version_replaces_the_policy_whole` seeds 0,1: "t0000000000000000000000000000000b-a0000000000000000000000000". Cause: a script step on a node a fault in a wait took down or stalled (A1/D: send now refuses; apply still steps) (seeds 0); under faults in waits (F: reproduce and triage) (seeds 1).

## Red with faults drawn in drive and in every tick of a pass (decision 187, stream C, 11 November)

Since a5a8b009a, a scenario's own `Sim::drive` draws the seed's faults between its steps, and every tick of a pass draws
with its Advance and its Timer, both only while the run's faults are on. Before that, a drive drew none, and a pass drew
one only after a work step. At the checks' seeds these scenarios fail at a5a8b009a, and they did not fail on main just
before it (ba3c1e147). They stay in the checks, red where they fail; no scenario, assertion or bound here changed for it.
Each line says what it said and why, as far as that is known:

- `a_commit_writes_what_the_door_let_through_there` seeds 0,1: "order-told was asked and said NeverRan(Refused(ShuttingDown)". Cause: under faults in waits (F: reproduce and triage).
- `a_door_is_over_the_bundle_its_actor_loads` seeds 0,1: "Person moving NoteOpen on note-loaded was asked and said Nev". Cause: under faults in waits (F: reproduce and triage).
- `a_door_that_answers_for_another_write_moves_nothing` seeds 0: "a move on order-astray was asked and said NeverRan(Refused(S". Cause: under faults in waits (F: reproduce and triage).
- `a_fire_no_statement_permits_changes_nothing` seeds 1: "Person moving NoteOpen on note-fired was asked and said Unkn". Cause: a timer promise under faults in waits (F: reproduce and triage).
- `a_guard_at_a_nodes_door_says_nothing_to_a_stranger` seeds 0: "at its actor, a stranger heard None". Cause: under faults in waits (F: reproduce and triage).
- `a_machine_no_one_handed_a_door_reads_nothing` seeds 0,1: "Person moving NoteOpen on note-doorless was asked and said N". Cause: under faults in waits (F: reproduce and triage).
- `a_new_version_replaces_the_policy_whole` seeds 2: "t0000000000000000000000000000000b-a0000000000000000000000000". Cause: under faults in waits (F: reproduce and triage).
- `a_repeated_statement_still_weighs` seeds 0,1: "a first move said Some("NeverRan(Refused(ShuttingDown))")". Cause: under faults in waits (F: reproduce and triage).
- `an_app_with_no_statements_moves_nothing` seeds 0: "Person moving NoteOpen on note-script was asked and said Nev". Cause: under faults in waits (F: reproduce and triage).
- `another_apps_statements_decide_nothing` seeds 0,1: "NoteOpen on t00000000000000000000000000000009-a0000000000000". Cause: under faults in waits (F: reproduce and triage).
- `no_statement_permits_no_move` seeds 0,1: "Person moving NoteOpen on note-script was asked and said Nev". Cause: under faults in waits (F: reproduce and triage).
- `the_same_words_in_two_apps_are_two_statements` seeds 0,1: "NoteOpen on t00000000000000000000000000000009-a0000000000000". Cause: under faults in waits (F: reproduce and triage).

## On the one client (triage, stream T3, 11 November, about 11:24 am New York)

Since a5a8b009a drew the seed's faults in every drive and pass, every scenario here was red on main: each script asked
by a client of its own (`Sim::send` or `Sim::call`, then `drive`, then a lease's `pass`) and read any answer but a reply
as a failure. At main d67155b5d, seeds 0-2, 22 of 36 seed-runs failed, every one on such an answer:
`NeverRan(Refused(ShuttingDown))` (a node shutting down refused new work: the move never ran), `Unknown("this node lost
the actor")` and "the caller's node died" (a move under its key that may have run), or a refusal of None. None of them
is anything policy said. Each script now asks by the scenarios' one client (decision 164 (h)), through notes.rs's
`ended_of` and `reply_to`: the same way in (past the door, or through it for a_guard_at's door asks), its first try to
the same node if that node takes work and round the others on a try again, asking again only where production says a
caller may, for as long as a node promises its caller, with the faults on throughout. a_guard_at's own 16 tries
(inventory D-36) go. Every assertion stays as it was, as 164 (h) says ("no assertion changes"). So a move under its key
that the client asks again after it may have run, and that is told its first try's receipt, marked as replayed
(S-COMMIT-03), still fails a script that needs `Applied`: that is FOR-SESH-SHORT 43 (a), which triage-t2 put to Sesh
again at about 11:20 am (run/held-for-sesh.md).

Red, with plant writer p5's twelve plants in (one each scenario catches, all at once), at seeds 0-2 through `ws-run`:

scenario=no_statement_permits_no_move seed=0 commit=2665558aa84769fde476dc5d0068436f10a7c8f4 assertion=transition 670: bare-script-platform on node 1 at position 0: Platform moving BareOpen wrote a record, and no statement permits it
scenario=no_statement_permits_no_move seed=1 commit=2665558aa84769fde476dc5d0068436f10a7c8f4 assertion=transition 307: bare-script-platform on node 1 at position 0: Platform moving BareOpen wrote a record, and no statement permits it
scenario=no_statement_permits_no_move seed=2 commit=2665558aa84769fde476dc5d0068436f10a7c8f4 assertion=transition 774: bare-script-platform on node 1 at position 0: Platform moving BareOpen wrote a record, and no statement permits it
scenario=an_app_with_no_statements_moves_nothing seed=0 commit=2665558aa84769fde476dc5d0068436f10a7c8f4 assertion=transition 214: note-script on node 2 at position 0: Person moving NoteOpen wrote a record, and no statement permits it
scenario=an_app_with_no_statements_moves_nothing seed=1 commit=2665558aa84769fde476dc5d0068436f10a7c8f4 assertion=transition 109: note-script on node 1 at position 0: Person moving NoteOpen wrote a record, and no statement permits it
scenario=an_app_with_no_statements_moves_nothing seed=2 commit=2665558aa84769fde476dc5d0068436f10a7c8f4 assertion=transition 76: note-script on node 1 at position 0: Person moving NoteOpen wrote a record, and no statement permits it
scenario=a_fire_no_statement_permits_changes_nothing seed=0 commit=2665558aa84769fde476dc5d0068436f10a7c8f4 assertion=transition 321: note-fired on node 2 at position 2: Platform moving NoteRemind wrote a record, and no statement permits it
scenario=a_fire_no_statement_permits_changes_nothing seed=1 commit=2665558aa84769fde476dc5d0068436f10a7c8f4 assertion=transition 150: note-fired on node 1 at position 2: Platform moving NoteRemind wrote a record, and no statement permits it
scenario=a_fire_no_statement_permits_changes_nothing seed=2 commit=2665558aa84769fde476dc5d0068436f10a7c8f4 assertion=transition 148: note-fired on node 1 at position 2: Platform moving NoteRemind wrote a record, and no statement permits it
scenario=a_new_version_replaces_the_policy_whole seed=1 commit=2665558aa84769fde476dc5d0068436f10a7c8f4 assertion=transition 302: t0000000000000000000000000000000b-a00000000000000000000000000000001-note-loaded on node 1 at position 2: Person moving NoteTouch wrote a record under 2e1d0c3b4a5968778695a4b3c2d1e0f12e1d0c3b4a5968778695a4b3c2d1e0f1, which does not permit it
scenario=a_new_version_replaces_the_policy_whole seed=2 commit=2665558aa84769fde476dc5d0068436f10a7c8f4 assertion=transition 394: t0000000000000000000000000000000b-a00000000000000000000000000000001-note-loaded on node 1 at position 2: Person moving NoteTouch wrote a record under 2e1d0c3b4a5968778695a4b3c2d1e0f12e1d0c3b4a5968778695a4b3c2d1e0f1, which does not permit it
scenario=another_apps_statements_decide_nothing seed=0 commit=2665558aa84769fde476dc5d0068436f10a7c8f4 assertion=transition 784: t00000000000000000000000000000009-a00000000000000000000000000000002-note-script on node 1 at position 1: Person moving NoteTouch wrote a record, and its own app's statements do not permit it
scenario=another_apps_statements_decide_nothing seed=1 commit=2665558aa84769fde476dc5d0068436f10a7c8f4 assertion=transition 191: t00000000000000000000000000000009-a00000000000000000000000000000002-note-script on node 1 at position 1: Person moving NoteTouch wrote a record, and its own app's statements do not permit it
scenario=another_apps_statements_decide_nothing seed=2 commit=2665558aa84769fde476dc5d0068436f10a7c8f4 assertion=transition 519: t00000000000000000000000000000009-a00000000000000000000000000000002-note-script on node 1 at position 1: Person moving NoteTouch wrote a record, and its own app's statements do not permit it
scenario=a_commit_writes_what_the_door_let_through_there seed=1 commit=2665558aa84769fde476dc5d0068436f10a7c8f4 assertion=transition 740: Order-order-script on node 3 at position 9: OrderRemind ran as the platform, and no one asked as the platform
scenario=a_commit_writes_what_the_door_let_through_there seed=2 commit=2665558aa84769fde476dc5d0068436f10a7c8f4 assertion=transition 406: Order-order-script on node 1 at position 10: OrderRemind ran as the platform, and no one asked as the platform
scenario=a_door_that_answers_for_another_write_moves_nothing seed=0 commit=2665558aa84769fde476dc5d0068436f10a7c8f4 assertion=transition 214: order-astray on node 2: position 0 wrote ["order-astray"] under a value the door gave for another write
scenario=a_door_that_answers_for_another_write_moves_nothing seed=1 commit=2665558aa84769fde476dc5d0068436f10a7c8f4 assertion=transition 109: order-astray on node 1: position 0 wrote ["order-astray"] under a value the door gave for another write
scenario=a_door_that_answers_for_another_write_moves_nothing seed=2 commit=2665558aa84769fde476dc5d0068436f10a7c8f4 assertion=transition 76: order-astray on node 1: position 0 wrote ["order-astray"] under a value the door gave for another write
scenario=the_same_words_in_two_apps_are_two_statements seed=0 commit=2665558aa84769fde476dc5d0068436f10a7c8f4 assertion=transition 367: the same words in two apps are two statements, and both answered statement_0b7b7a0606b72693e981877b7549be46203d20cb30e6134b73b9c46389704b9a
scenario=the_same_words_in_two_apps_are_two_statements seed=1 commit=2665558aa84769fde476dc5d0068436f10a7c8f4 assertion=transition 168: the same words in two apps are two statements, and both answered statement_0b7b7a0606b72693e981877b7549be46203d20cb30e6134b73b9c46389704b9a
scenario=the_same_words_in_two_apps_are_two_statements seed=2 commit=2665558aa84769fde476dc5d0068436f10a7c8f4 assertion=transition 134: the same words in two apps are two statements, and both answered statement_0b7b7a0606b72693e981877b7549be46203d20cb30e6134b73b9c46389704b9a
scenario=a_machine_no_one_handed_a_door_reads_nothing seed=0 commit=2665558aa84769fde476dc5d0068436f10a7c8f4 assertion=transition 364: note-doorless has no door to ask, and a read of it was told 4 fields
scenario=a_machine_no_one_handed_a_door_reads_nothing seed=1 commit=2665558aa84769fde476dc5d0068436f10a7c8f4 assertion=transition 652: note-doorless has no door to ask, and a read of it was told 4 fields
scenario=a_machine_no_one_handed_a_door_reads_nothing seed=2 commit=2665558aa84769fde476dc5d0068436f10a7c8f4 assertion=transition 242: note-doorless has no door to ask, and a read of it was told 4 fields
scenario=a_door_is_over_the_bundle_its_actor_loads seed=0 commit=2665558aa84769fde476dc5d0068436f10a7c8f4 assertion=transition 241: note-loaded on node 2 at position 1: Person moving NoteSeal wrote a record, and no statement permits it
scenario=a_door_is_over_the_bundle_its_actor_loads seed=1 commit=2665558aa84769fde476dc5d0068436f10a7c8f4 assertion=transition 124: note-loaded on node 1 at position 1: Person moving NoteSeal wrote a record, and no statement permits it
scenario=a_door_is_over_the_bundle_its_actor_loads seed=2 commit=2665558aa84769fde476dc5d0068436f10a7c8f4 assertion=transition 91: note-loaded on node 1 at position 1: Person moving NoteSeal wrote a record, and no statement permits it
scenario=a_repeated_statement_still_weighs seed=0 commit=2665558aa84769fde476dc5d0068436f10a7c8f4 assertion=transition 214: note-script on node 2: NoteOpen wrote a record past its budget
scenario=a_repeated_statement_still_weighs seed=1 commit=2665558aa84769fde476dc5d0068436f10a7c8f4 assertion=transition 109: note-script on node 1: NoteOpen wrote a record past its budget
scenario=a_repeated_statement_still_weighs seed=2 commit=2665558aa84769fde476dc5d0068436f10a7c8f4 assertion=transition 76: note-script on node 1: NoteOpen wrote a record past its budget
scenario=a_guard_at_a_nodes_door_says_nothing_to_a_stranger seed=0 commit=2665558aa84769fde476dc5d0068436f10a7c8f4 assertion=transition 224: at a node's door, a stranger heard Some(Guard { action: Name("NoteGated"), sentence: Sentence(the gate is shut), printed: "false" })
scenario=a_guard_at_a_nodes_door_says_nothing_to_a_stranger seed=1 commit=2665558aa84769fde476dc5d0068436f10a7c8f4 assertion=transition 115: at a node's door, a stranger heard Some(Guard { action: Name("NoteGated"), sentence: Sentence(the gate is shut), printed: "false" })
scenario=a_guard_at_a_nodes_door_says_nothing_to_a_stranger seed=2 commit=2665558aa84769fde476dc5d0068436f10a7c8f4 assertion=transition 81: at a node's door, a stranger heard Some(Guard { action: Name("NoteGated"), sentence: Sentence(the gate is shut), printed: "false" })

The other two seed-runs at 2665558aa failed on what no plant does, as they do with the plants out:
a_commit_writes_what_the_door_let_through_there seed 0, "transition 478: order-script was asked and said the caller's
node died", and a_new_version_replaces_the_policy_whole seed 0, "transition 201: ...-note-beside was asked and said
nothing" (both below).

Green: the plants come out in the next commit, production byte for byte main. The same scenarios with the plants
out, at b8715bbf8 and in pre-push at 5f777931e (each with main merged as it then was, and with checks that also took
a replayed receipt as committed, which this branch does not), failed these five seed-runs at seeds 0-2 and passed the
other 31; this branch's own green run is in the section's last lines. Each stays red, in the checks, for a cause of its
own, none a scenario's own client:

- `a_commit_writes_what_the_door_let_through_there` seed 0, "transition 478: order-script was asked and said the
  caller's node died": the script's move as a granted move (`GrantedMove`) was told it may have run, and the client
  does not ask it again, since `temper_kernel::asks::Asks::of` reads no granted move and calls it a write under no
  key, though the machine settles a granted move's repeat by its request's key (`run_write`'s `repeat_of`). Sent to
  F, finding 177 (production's own statement of what a request asks).
- `a_commit_writes_what_the_door_let_through_there` seed 1, "transition 784: OrderTold on Order-order-told came due,
  and no view of its log holds its refusal", read after a pass of the reminder's due time and 25 s: 175? (DST-FINDINGS
  175, a long pass that never revives or resumes a node).
- `a_fire_no_statement_permits_changes_nothing` seed 2, "transition 248: Person moving NoteTouch on note-fired was
  asked and said Handler("database or disk is full")", a pair main passes, and `a_new_version_replaces_the_policy_whole`
  seed 2, "transition 800: ...-note-after-restart was asked and said Handler("database or disk is full")": each the first
  move after a long pass. A disk filled by a fault drawn in the pass; the move told a handler failure, production's
  answer under that fault, which the client does not ask again (164 (h)); waits on C's 175 fix (recoveries in a pass)
  and Sesh's B-4 question (is a told handler failure a full answer). To run again once 175's fix lands.
- `a_new_version_replaces_the_policy_whole` seed 0, "transition 201: ...-note-beside was asked and said nothing": its one
  node took work throughout, and the client heard no end of the try within the node's 60 s and 5 s (from 14,624 ms to
  79,845 ms of the run's clock, 25 transitions). Not yet traced (F: reproduce).

The granted move's one try and the silent try's times were read from a run of these five seeds at b8715bbf8 with
prints in notes.rs's `ended_of`, never committed.

## Red another way with a stopped node's exit (sim-core-2, the lead's Q2, 11 November)

Since be84d450e, which lands with this section, a node whose runtime stops ends that life, as a real node's `std::process::exit(1)` does on `Event::Stopped`. A run then takes one more crash step after each stop, so every later draw of its seed moves, and which seeds fail, and how, moves with it. The lead read the change by failure kind, not seed by seed (about 6:08 pm, 11 November). These scenarios are frozen under decision 189, so this is a record, not a fix: no scenario, assertion or bound here changed.

What ran: each scenario of this folder that pre-push found red here and not on main at the tip (run/logs/sc2-q2/prepush-at-79b0da5dc.log), by `temper-v2 dst` at seeds 0 to 2 and at each seed its folder's RED.md names. A scenario that only went green was not run. It ran on ws-10, at 79b0da5dc (the exit on main, with this section's first cut) and at its base, main fd0748d24 (run/logs/sc2-q2/moved-at-79b0da5dc-and-fd0748d24.log). Each pair at seeds 0 to 2 whose words changed, with numbers set aside, is below:

- `a_commit_writes_what_the_door_let_through_there` seed 0, red another way. Now: "transition 1200: OrderTellAllowed on order-script is permitted, and it answered Ok(Replayed { position: 13 })". At the base: "transition 589: OrderOpen on order-script is permitted, and it answered Ok(Replayed { position: 0 })".
- `a_door_is_over_the_bundle_its_actor_loads` seed 0, newly red: "transition 309: Person moving NotePin on note-loaded is permitted, and it answered Replayed { position: 1 }".
- `another_apps_statements_decide_nothing` seed 0, newly red: "transition 641: NoteOpen on t00000000000000000000000000000009-a00000000000000000000000000000002-note-script was asked and said nothing".
- `no_statement_permits_no_move` seed 0, newly red: "transition 562: AgentForPerson moving NotePin on note-script was asked and said no end was heard within the ask's limit, so a handler may have run".

Each pair newly red at seeds 0 to 2, as `dst` printed it at 79b0da5dc:

scenario=a_door_is_over_the_bundle_its_actor_loads seed=0 commit=79b0da5dc52112fc7cb90766a0cef1f7be1c594c assertion=transition 309: Person moving NotePin on note-loaded is permitted, and it answered Replayed { position: 1 }
scenario=another_apps_statements_decide_nothing seed=0 commit=79b0da5dc52112fc7cb90766a0cef1f7be1c594c assertion=transition 641: NoteOpen on t00000000000000000000000000000009-a00000000000000000000000000000002-note-script was asked and said nothing
scenario=no_statement_permits_no_move seed=0 commit=79b0da5dc52112fc7cb90766a0cef1f7be1c594c assertion=transition 562: AgentForPerson moving NotePin on note-script was asked and said no end was heard within the ask's limit, so a handler may have run
