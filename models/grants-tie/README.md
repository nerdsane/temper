# What ties the grants model to the real control actor and a node's following

`src/main.rs` compiles the grants model's own `model.rs` and `props.rs` with `temper-kernel`, takes seeded walks of the model's steps at `default`, `long`, `lost-tail` and `adoption`, and asks each step of the real code too: the control actor on the machine a host makes, `ServedMachine`, over rows in memory at the seam (`Txn`), and each of the model's nodes as a `FollowedGrants`, keeping what it adopts as a node's program does. The app starts as a create-app commit leaves it, its first owner recorded by `ControlRequest::first_owner`. The door is asked each move a caller of that size could try that `main` has a request for, not only the ones the model lets through, so each refusal is asked too, except two that the last section names.

At each step the two must agree on whether a change was written or refused, and at what position. Then they must agree on who the owners are (`owners_in`), which grants count (`grants_in`), and which decisions wait (`pending_decisions`). On each node they must agree on what each read on its way back saw, what position it adopted, and who the grants it decides under (`AdoptedGrants::authority_at`) make owners and holders of the role. So a change to the model's guards that the code doesn't make fails `checks/79-models-of-the-rest`, and so does a change to the code. If the model's types or the machine's change, it stops compiling, and that fails too.

It holds the code to `only_an_owner_changes_the_owners`, `no_kernel_rule_keys_on_a_role_called_owner`, `the_last_owner_is_never_taken`, `the_platform_records_an_owner_only_then`, `a_role_is_given_only_by_who_may_give_it` and `a_node_keeps_the_newest_it_heard`, the rules its row in `checks/models-of-the-rest/walks.txt` names. The app declares one role, called `owner`, so the rule that no kernel rule keys on a role an app calls owner is asked as SPEC words it. Walks that reached too little fail too: each count in its line has a floor. It's not a scenario, draws no faults of the simulator's and proves nothing about a node. `checks/44-serve-runs` runs `Give`, `Take` and `RecordOwner` on one real node, and the scenario `an_owners_agent_does_all_an_owner_does` runs them on a real node's control actor under the seed's faults.

The agent acting for the first owner is that owner at the door on both sides (Sesh, decision 164 (d), "Everything an owner can"): in the model by `Who::holds_the_grants_of`, and in the code by `holds_the_grants_of` in `crates/temper-kernel/src/policy.rs`, which `control.rs`'s `is_owner` reads. So its changes of the owners and the role land on both, and the walk asks them as it asks any caller's.

## How it shows it can fail

From the model: once its walks agree, it takes each rule its row in `walks.txt` names, as it was when the tie was built, out of the model in turn (`Grants::at(size, &[], Some(rule))`) and must find a walk where the machine still keeps it, or it exits 1 saying the rule isn't walked. Seeds go round the sizes, so each is found in a few walks. What it found for each, on stderr:

| Rule taken out of the model | The first walk that differs |
|---|---|
| `only_an_owner_changes_the_owners` | `default` seed 1: the member gives the second person ownership, and the machine refuses it, `NotAnOwner` |
| `no_kernel_rule_keys_on_a_role_called_owner` | `default` seed 1: the member, given the role by the first owner's agent, gives the second person the role, `NotAnOwner` |
| `the_last_owner_is_never_taken` | `default` seed 3: the first owner's agent takes the first owner's ownership, the last, `LastOwner` |
| `the_platform_records_an_owner_only_then` | `default` seed 6: the platform records the member as an owner, `HasOwners` |
| `a_role_is_given_only_by_who_may_give_it` | `default` seed 1: the member gives the first owner the role, `NotAnOwner` |
| `a_node_keeps_the_newest_it_heard` | `lost-tail` seed 1: the node hears an older answer last, and is at 1 in the model and 2 on the machine |

That table is the walk of 10 November, once the agent for the first owner held that owner's powers on both sides (decision 164 (d)); the one before it found `only_an_owner_changes_the_owners` by that agent's giving of ownership, which both sides now let through.

From the code: on scratch commits, never pushed, each guard taken out in turn of `control.rs` or `grants.rs` as they stood at `a7025d692`, and the walk run on a workspace. Those guards are the same since, through the deploy board's merge. Each exited 1 with this line:

| Guard taken out | What the walk printed |
|---|---|
| `give` and `take` ask `is_owner` only of a grant that isn't ownership | `default seed 3: GiveOwner { by: Guest, to: Member }: the model's door refuses it and the machine wrote a row, answering Committed { position: 1 }` |
| `give` asks `is_owner` only of an ownership | `default seed 1: GiveRole { by: Member, to: SecondPerson }: the model's door refuses it and the machine wrote a row, answering Committed { position: 1 }` |
| `is_owner` also takes a holder of a role called `owner` | `default seed 90: TakeRole { by: SecondPerson, from: SecondPerson }: the model's door refuses it and the machine wrote a row, answering Committed { position: 3 }` |
| `refuses_taking` without `LastOwner` | `default seed 63: TakeOwner { by: FirstOwner, from: FirstOwner }: the model's door refuses it and the machine wrote a row, answering Committed { position: 3 }` |
| `record_owner` without `HasOwners` | `default seed 41: GiveOwner { by: Platform, to: SecondPerson }: the model's door refuses it and the machine wrote a row, answering Committed { position: 1 }` |
| `FollowedGrants::heard` adopts any answer, the newest or not | `lost-tail seed 1: node 0 is at 2 in the model and has adopted 1 of the machine's, numbered as the model's` |

## What it doesn't reach

The rest of the grants model stands on code that isn't on `main`:

- **Erasure.** No move on `main` writes an `Erased` row to a control actor's log, though `Held::of` reads one: `OwnerErased` is on `work/grants-route` (`docs/NOT-WIRED.md`). So `only_the_platform_records_a_new_owner_after_the_last_is_erased` and the model's `Erased` entries aren't walked. The platform's other half, recording an owner only while there's none, is.
- **Approvals.** No move answers a pending decision on `main`, and `AcceptDiff` is on `work/grants-route`, so `Answer`, `ByApprover` and `AskApprover` aren't walked, nor `an_agent_never_approves`, `a_follow_on_never_approves`, `a_link_never_counts_toward_an_approval`, `an_approval_is_bound_to_its_content`, `a_widening_waits_for_an_owner_or_the_approver`, `an_ask_about_the_owners_goes_only_to_an_owner`, `the_approver_answers_no_ask_of_its_own` and `an_answer_is_journaled_once`. A person's ask for the role or ownership is walked as `AskDecision`, which files one decision per caller, action and record. A widening's ask and the approver's own have no request. `approvals` is its own unit.
- **Links, deploys, the approver and a timer as callers.** No grant on `main` is a link's, so `GiveLink` and `TakeLink` aren't walked, and the guest is a person holding nothing. The model's `Deploy` is a content, and `board-tie` walks the pointer. No route on `main` brings the approver or a timer armed by an owner to the control actor, so their moves aren't walked.
- **The barrier and leases.** `Answer` is the barrier, which answers no change of grants on `main`, and nothing in a node's following has a lease. So `a_change_waits_for_every_node`, `a_lease_comes_back_only_caught_up` and `a_node_with_no_lease_decides_nothing` aren't walked, nor are the `lease` size's steps. `barrier-on-host` models the barrier, and `cluster-and-barrier` brings it.
- **`only_what_is_in_the_log_decides`.** A node's ask is answered here on what has landed. That's the host's fence: a reply leaves only once what its handler read is durable (SPEC section 0). With the rule out of the model the walk does differ, but no guard of ours makes it, so `walks.txt` doesn't name it.

Two moves on `main` are left out where the model and the code differ and SPEC says neither:

- **A giving of what its holder already holds,** by an owner. The model's door refuses it as no change. The code writes a second row, and `owners_in` and `grants_in` read the same holders from it. A take removes both rows.
- **The role given to a guest.** The model's guest holds a link and nothing else, and the kernel has no guest: one is a person (S-POLICY-11's default).

`two-versions` changes only the contents a deploy or a widening has, so it isn't walked.

The model's numbering differs by one from the machine's: the model has the first owner before its log's first entry, and the machine's first row, at position 0, records that owner.
