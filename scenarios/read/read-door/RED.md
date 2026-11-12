# Red

A read decided for who asks (S-READ-01, S-AUTH-11), at a commit that takes its behaviour out: an engine error on a read gives every field. The next commit but one puts it back.

scenario=a_read_is_decided_for_who_asks seed=1 commit=d2dd0d4b79b3abab41765c2afd59c8ab6ce95e79 assertion=transition 145: erin's read of the book heard Found { fields: {Name("barred"): Text("barred"), Name("broken"): Text("broken"), Name("created"): Time(Time(Int { negative: false, magnitude: [] })), Name("for_a_kind"): Text("for_a_kind"), Name("for_agents"): Text("for_agents"), Name("for_apps"): Text("for_apps"), Name("owner"): User(OpaqueId("ann")), Name("status"): Sum { variant: Name("Live"), payload: None }, Name("updated"): Time(Time(Int { negative: false, magnitude: [11, 184] })), Name("while_asked"): Text("while_asked"), Name("while_now"): Text("while_now")}, reflects: Reflects { actor: "book-1", position: Some(2) } }

These scenarios' own files changed for one reason: the IR's text and maps became what S-IR-03's proof can read, so `.to_owned()` became `.into()` and the like, with nothing asserted changed. A changed file needs a new red, so each ran again at the commit below with the kernel put back to unfinished: no move commits, no read finds anything, and no platform log answers.

scenario=a_read_is_decided_for_who_asks seed=0 commit=f38459681d8a00000751fb2192116bb5a45c287d assertion=transition 76: BookOpen must apply, and it answered Ok(Refused { reason: NoKey })
scenario=reads_and_guards_go_through_the_door seed=0 commit=f38459681d8a00000751fb2192116bb5a45c287d assertion=transition 92: ann's read of a Order heard Absent { reflects: Reflects { actor: "order-1", position: None } }, and must hear Some({"created", "owner", "secret", "status", "title", "updated"})

Their own files changed again, for one reason: their app is now served as a node that ships serves it, the machine every node runs over the app's IR as admission stores it, under the door its host makes, deciding under what the app's owner gave on its control actor's log, where before it was served by a table that named its own door and constant grants (DST audit, finding 3). So each ran again at the commit below, with what a node adopts of its app's grants taken out: `MoveMachine::decides_under` did nothing. The next commit puts it back.

scenario=reads_and_guards_go_through_the_door seed=0 commit=67a8106652d74668a151e1c48763f36867c120c0 assertion=transition 307: clerk's read of a Order heard Failed { code: ReadRefused, reflects: Reflects { actor: "t00000000000000000000000000000007-a00000000000000000000000000000047-order-1", position: None } }, and must hear Some({"title"})
scenario=a_read_is_decided_for_who_asks seed=0 commit=67a8106652d74668a151e1c48763f36867c120c0 assertion=transition 369: barb's read of the book heard Found { fields: {Name("barred"): Text(barred), Name("while_asked"): Text(while_asked), Name("while_now"): Text(while_now)}, reflects: Reflects { actor: "t00000000000000000000000000000006-a0000000000000000000000000000003d-book-1", position: Some(2) } }

## A child's id as the wire writes it

Its entries' ids now say `<parent>.<own>`, SPEC's form, with the step still writing the old one.

scenario=a_read_is_decided_for_who_asks seed=1 commit=0dfb80024d3bca665ea066eb8b13140a92abacfc assertion=transition 249: pricer's peek at an entry heard Refused { reason: CouldNotRun { why: "NoSuchKey" } }

Again on main's code at a later merge, with nothing of this work's under `crates/`, so the red is the one just before its green.

scenario=a_read_is_decided_for_who_asks seed=1 commit=68ed0021e2d7d1165d475186192365cca233d62d assertion=transition 249: pricer's peek at an entry heard Refused { reason: CouldNotRun { why: "NoSuchKey" } }

Again at a later merge, where main had changed shared files of the scenarios crate and, for read-door, this scenario's own file: the scenarios as they stand, over main's code with nothing of this work's under `crates/`.

scenario=a_read_is_decided_for_who_asks seed=1 commit=9071e878aeaa5ece7d3caad0099a5ba283029a59 assertion=transition 359: pricer's peek at an entry heard Refused { reason: CouldNotRun { why: "NoSuchKey" } }

## Red of a node that paces its grants by the cluster's clock

`a_node_asks_its_grants_again_by_its_own_clock` ran on 4 seeds at the commit below through `ws-run`, on main's code with nothing taken out, and failed on an assertion on all 4. With a node's clock put back by half of `GRANTS_ASK_AGAIN` just after it asked, it asked again when the wait had passed on the cluster's clock, 5 seconds early on its own. The simulator's grants turn reads `elapsed_ms`, while a real node's following reads `Node::now_ms`.

scenario=a_node_asks_its_grants_again_by_its_own_clock seed=0 commit=9e9fa2a67b0366bebee4eb246161272209cc81d7 assertion=transition 1060: node 1 asked its app's grants again 10000 ms after it last did on the cluster's clock, which is 5000 ms on its own, short of the 10000 ms it waits
scenario=a_node_asks_its_grants_again_by_its_own_clock seed=1 commit=9e9fa2a67b0366bebee4eb246161272209cc81d7 assertion=transition 1026: node 1 asked its app's grants again 10000 ms after it last did on the cluster's clock, which is 5000 ms on its own, short of the 10000 ms it waits
scenario=a_node_asks_its_grants_again_by_its_own_clock seed=2 commit=9e9fa2a67b0366bebee4eb246161272209cc81d7 assertion=transition 991: node 1 asked its app's grants again 10000 ms after it last did on the cluster's clock, which is 5000 ms on its own, short of the 10000 ms it waits
scenario=a_node_asks_its_grants_again_by_its_own_clock seed=3 commit=9e9fa2a67b0366bebee4eb246161272209cc81d7 assertion=transition 926: node 1 asked its app's grants again 10000 ms after it last did on the cluster's clock, which is 5000 ms on its own, short of the 10000 ms it waits

## Red of a node that never hears the commits it confirms

`a_node_asks_its_grants_on_each_commit_it_confirms` ran at seeds 0 to 2 at the commit below through `ws-run` (workspace 9), on main's code with only the scenario and `NodeView::hears_its_commits` added, and failed on its assertion at each. Every node runs as a node's program is configured, with no seam, and the pinned harness's `ExecTuning` had no `tell_commits`, so the engine told no confirmed commit, and the node holding the control actor asked it nothing on a give it confirmed. The commit after this one adds `ExecTuning::tell_commits` (decision 188), which the simulator sets from `Config::of_a_node`.

scenario=a_node_asks_its_grants_on_each_commit_it_confirms seed=0 commit=8cc14cfd98468e5095d7cd7a5630663bad316fe1 assertion=transition 2412: node 2 confirmed a give of the app's control actor at transition 933, while its program heard its commits, and sent that actor no grants ask before step 953 (the clock moved or a life began or ended at Some(953), or 64 steps passed), and none after: a node's program asks it again on each commit of it that its node confirms
scenario=a_node_asks_its_grants_on_each_commit_it_confirms seed=1 commit=8cc14cfd98468e5095d7cd7a5630663bad316fe1 assertion=transition 1626: node 1 confirmed a give of the app's control actor at transition 417, while its program heard its commits, and sent that actor no grants ask before step 434 (the clock moved or a life began or ended at Some(434), or 64 steps passed), and none after: a node's program asks it again on each commit of it that its node confirms
scenario=a_node_asks_its_grants_on_each_commit_it_confirms seed=2 commit=8cc14cfd98468e5095d7cd7a5630663bad316fe1 assertion=transition 1133: node 1 confirmed a give of the app's control actor at transition 293, while its program heard its commits, and sent that actor no grants ask before step 293 (the clock moved or a life began or ended at Some(293), or 64 steps passed), and none after: a node's program asks it again on each commit of it that its node confirms

## Frozen reds of owners out, step 3b and C1 (decision 191 (l), (p) B1, C1 and D; owners-kernel, about 10:21 pm, 11 Nov)

Run by `temper-v2 dst all --seeds 1` on ws-8 at work/kernel-owners-door 8adef4fcd and at main's code 41ae3bb30 (main 6f1cf1040 with only checks/44-vault-runs and docs/first-run/vault.qnt taken from the joint branch). Under decision 191 (p) D they are recorded as frozen reds and their files are not edited. Owner: none to fix (frozen); D deletes them once the suite covers S-POLICY-09, S-LOG-11 and S-EVOLVE-01.

Red at the tip and green at main's code, in the tip's words, cut at 200 characters:

- `a_node_asks_its_grants_on_each_commit_it_confirms` seeds 0,1,2: "transition 588: the app's owner gave its grants, and Group(GroupRef(Name("clerks"))) to clerk: t00000000000000000000000000000007-a00000000000000000000000000000047-control said Ok(Refused { reason: Pol". Why: who may give or take a grant is the policy of the version the pointer names since step 3b (S-POLICY-09); this bundle permits no one, so the owner's give is refused.

Red on main already and red another way at the tip, main's words then the tip's, each cut at 120 characters:

- `a_node_asks_its_grants_again_by_its_own_clock` seeds 0,1,2,3: main "transition 1622: node 1 never asked its app's grants"; tip "transition 588: the app's owner gave its grants, and Group(GroupRef(Name("clerks"))) to clerk: t000000000000000000000000". Why: who may give or take a grant is the policy of the version the pointer names since step 3b (S-POLICY-09); this bundle permits no one, so the owner's give is refused.
- `a_read_is_decided_for_who_asks` seeds 0,1: main "transition 847: BookOpen must apply, and it answered Ok(Refused { reason: NoSuchRecord })"; tip "transition 588: the app's owner gave its grants, and Group(GroupRef(Name("barred_people"))) to barb: t000000000000000000". Why: who may give or take a grant is the policy of the version the pointer names since step 3b (S-POLICY-09); this bundle permits no one, so the owner's give is refused.
- `reads_and_guards_go_through_the_door` seeds 0: main "transition 767: ann's read of a Order heard Failed { code: ReadRefused, reflects: Reflects { actor: "t000000000000000000"; tip "transition 588: the app's owner gave its grants, and Group(GroupRef(Name("clerks"))) to clerk: t000000000000000000000000". Why: who may give or take a grant is the policy of the version the pointer names since step 3b (S-POLICY-09); this bundle permits no one, so the owner's give is refused.
