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

The scenario's match of what a bundle says is a `matches!` now, as `20-lint`'s clippy asks, so it ran red again on its new text: at the commit below a door stays the one its machine was made with (`MoveMachine::serve_under` swaps the table and not the door), and the next commit undoes that.

scenario=a_new_version_replaces_the_policy_whole seed=0 commit=e333a63f1448a9521417692efa0a0d3753e49f45 assertion=transition 251: t0000000000000000000000000000000b-a00000000000000000000000000000001-note-loaded on node 1 at position 2: Person moving NoteTouch wrote a record under 2e1d0c3b4a5968778695a4b3c2d1e0f12e1d0c3b4a5968778695a4b3c2d1e0f1, which does not permit it
scenario=a_new_version_replaces_the_policy_whole seed=1 commit=e333a63f1448a9521417692efa0a0d3753e49f45 assertion=transition 249: t0000000000000000000000000000000b-a00000000000000000000000000000001-note-loaded on node 1 at position 2: Person moving NoteTouch wrote a record under 2e1d0c3b4a5968778695a4b3c2d1e0f12e1d0c3b4a5968778695a4b3c2d1e0f1, which does not permit it
scenario=a_new_version_replaces_the_policy_whole seed=2 commit=e333a63f1448a9521417692efa0a0d3753e49f45 assertion=transition 249: t0000000000000000000000000000000b-a00000000000000000000000000000001-note-loaded on node 1 at position 2: Person moving NoteTouch wrote a record under 2e1d0c3b4a5968778695a4b3c2d1e0f12e1d0c3b4a5968778695a4b3c2d1e0f1, which does not permit it
