# Red

One default-deny policy set per app (S-POLICY-01), on the real machine through the simulator. Each scenario ran at the commit below, where `MachineFrom<T>` makes a machine that asks no policy, so every move commits whatever the app's statements say. Each failed on its own assertion, on three seeds of three, through `ws-run`, so the simulator's record of them is in that workspace's clone. A real door on the machine is what turns these green.

scenario=no_statement_permits_no_move seed=1 commit=b28f0e3e4182fc3fc942ad087e4dd1aefcab956b assertion=transition 128: note-script on node 1 at position 2: Person moving NotePin wrote a record, and no statement permits it
scenario=an_app_with_no_statements_moves_nothing seed=1 commit=b28f0e3e4182fc3fc942ad087e4dd1aefcab956b assertion=transition 72: note-script on node 1 at position 0: Person moving NoteOpen wrote a record, and no statement permits it
scenario=a_fire_no_statement_permits_changes_nothing seed=1 commit=b28f0e3e4182fc3fc942ad087e4dd1aefcab956b assertion=transition 107: note-fired on node 1 at position 2: Person moving NoteRemind wrote a record, and no statement permits it

These say less than each scenario holds. Each stopped at the first move it must refuse, so no later line of a script has run, and no seed reached its faults or its workload. A builder may find a script wrong and can say so.

## What the scenarios need of the machine

- `Sim::<MachineFrom<T>>` reaches the real door with a `T` that gives only `table()` and `serving()`, as every scenario's `MoveTable` does. A core crate can't name Cedar, so what hands a machine its door has to sit outside `temper-kernel`.
- `must_refuse` takes any `MoveReply::Refused`. `RefusedFor::PolicyRefused` was not on main at the red commit, so a script can't name it. No action here has a guard and each script asks from a status its action takes, so policy is all that should refuse, and a builder must not satisfy a line of a script by another refusal.
- A fire policy refuses leaves one row holding `fired` and `refused` and writing nothing, which is what the policy engine's branch does for a kernel move.

## What these do not cover yet

Nothing here reaches S-POLICY-01's planted defect, or the v1 defects it names, so these three don't meet its row. They wait on what isn't on main:

- **The stale forbid, and the permit that comes back (L2-112).** A scenario to come, `a_new_version_replaces_the_policy_whole`, needs a deploy: `temper_kernel::control`, `MoveTable::table_of` and the node's pointer, from deploy-one-node. A first bundle forbids a person's move and permits another. A second forbids the other and permits the first. Before the deploy the first is refused and the other applies, once the deploy is answered the reverse holds, and still after every node restarts, and on every view of every log a commit that wrote was permitted by the bundle it names.
- **Another app's statements.** A scenario to come, `another_apps_statements_decide_nothing`, needs the same. Two apps of one tenant serve the first bundle, only one deploys the second, and each app's moves are decided by its own bundle's statements alone, with no statement of the two merged.
- **The variant on another node.** "A node serving another of the app's actors decides that request under the old version after the deploy is answered" needs the barrier beyond one node, which waits on Sesh's answer (S-CLUSTER-01, S-EVOLVE-03's Status line).
- **A statement's stable name.** The entry's "under a stable name scoped to tenant, app and statement" has nothing to read yet. `Statement` in the IR and the Quint library's `Statement` hold no name, the policy engine's branch calls Cedar's policies `statement-{at}`, by position, and `RefusedFor::PolicyRefused` names no statement. A scenario needs a name the simulator can see, such as one a refusal carries (S-POLICY-06).
