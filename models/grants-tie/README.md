# What ties the grants model to the code's control actor and a node's following

`src/main.rs` compiles the grants-held model's own `model.rs` and `props.rs` with `temper-kernel` and `temper-policy`. It
takes seeded walks of the model's steps at `default`, `long`, `second`, `lost-tail` and `adoption`, and asks each step of the code
too: the control actor on the machine a host makes, `ServedMachine`, over rows in memory at the seam (`Txn`), deciding by
Cedar's authorizer (`CedarAuthorizers`) of the version its pointer names, and each of the model's nodes adopting what that actor answers
by the kernel's rule, `AdoptedGrants::heard`, and keeping what it adopts as a node's program does (`temper_host::grants`). The authorizer is asked each move a caller of that size could try that the code has a
request for, not only the ones the model lets through, so each refusal is asked too, except two that the last section names.

Since decision 191 (l) the app has no owners. It serves one version from the start.
- At most sizes that's the model's content 1, as UniKon's ports say it: the role `owner` may give and take any role and read
  the grants.
- At `second` it's content 2: the role `editor` may, and the role `owner` may do nothing. So a holder of a role an app
  happens to call owner is refused there by the code too, which is what ties S-POLICY-09's "no kernel rule names an owner"
  to the code.
- At both, the platform may give and take roles.
These are the app's own statements (`held`); the library's built-ins under them give no grant (S-POLICY-09).

The app starts as UniKon's install leaves it, the model's `INSTALL`. The platform records the maker (`ControlRequest::maker`,
position 0, where the model has the maker's first deploy, which the machine serves from the start), then gives the maker the
role `owner` (position 1). Each node has adopted both, as the model's nodes start. So the model's positions and the machine's
are the same.

At each step the two must agree on whether a change was written or refused, and at what position. Then they must agree on
who holds which role (`grants_held`) and which decisions wait (`pending_decisions`). On each node they must agree on:
- what each read on its way back saw;
- what position it adopted;
- who holds which role under the grants it decides under (`AdoptedGrants::authority_at`).

So a change to the model's authorizer that the code doesn't make fails `checks/79-models-of-the-rest`, and so does a change to the
code. If the model's types or the machine's change, it stops compiling, and that fails too.

It holds the code to `the_authorizer_uses_the_served_policy`, `no_kernel_rule_keys_on_a_role_called_owner` and
`a_node_keeps_the_newest_it_heard`, the rules its row in `checks/models-of-the-rest/walks.txt` names. Walks that reached too little fail too: each count in its line has a floor, about
half of what the walks reached when this was written, the takes' floor a little over. It's not a scenario, draws no faults of the simulator's and proves
nothing about a node.

## How it shows it can fail

Once its walks agree, it takes each rule its row in `walks.txt` names out of the model in turn
(`Grants::at(size, &[], Some(rule))`) and must find a walk where the machine still keeps it, or it exits 1 saying the rule
isn't walked. What it found, on stderr, against owners-out's code (`work/kernel-owners-authorizer` @ `ccdbc53e0`, with the
platform's and a person's own-key built-ins, merged at `6ed4aadad`), on workspace-temper-v2-7, with 3,000 walks each at
`default`, `long` and `second` and 400 at `lost-tail` and `adoption`:

| Rule taken out of the model | The first walk that differs |
|---|---|
| `the_authorizer_uses_the_served_policy` | `default` seed 1: the second person, who holds no role, gives the member the role owner, and the machine refuses it, `PolicyRefused` |
| `no_kernel_rule_keys_on_a_role_called_owner` | `second` seed 1: the maker, who holds the role owner, gives the second person the role editor where the version gives owner nothing, and the machine refuses it, `PolicyRefused` |
| `a_node_keeps_the_newest_it_heard` | `lost-tail` seed 1: the node hears an older answer last, and is at 3 in the model and has adopted 4 of the machine's |

From the code, the two functions a node's program asks and adopts by, each changed alone as a patch applied to `ece18b29d`'s
tree on workspace-temper-v2-4, 12 November 2026, never committed, the walk run with the three rules named, and each exits 1:

| Changed in the code | Where | What the walk printed |
|---|---|---|
| The node asks the control actor for its pointer, not its grants (`ControlRequest::Pointer` for `ControlRequest::Grants`) | `AdoptedGrants::ask`, `crates/temper-kernel/src/grants.rs` | `lost-tail seed 1: node 0's read 0 came back as Ok(Pointer { bundle: "0000000000000000000000000000000000000000000000000000000000000001", position: 0 })` |
| The node keeps what it first heard (`if held.is_some() { return false; }` for the position test) | `AdoptedGrants::heard`, `crates/temper-kernel/src/grants.rs` | `lost-tail seed 1: node 0 is at 3 in the model and has adopted 2 of the machine's` |

That run's line, rerun at `6ed4aadad` itself (not carried forward): 102,705 steps, 31,600 rows landed, 10,936 refusals, 16,456
roles given, 5,359 taken, 2,928 owners given to another, 8,156 roles the platform gave, 9,081 refusals of what the version
doesn't permit, 1,142 refusals of a holder of the role called owner where the version gives it nothing, 304 tails lost, 269
older answers heard and 12,412 answers decided under. Each floor is about half of that, but for roles taken. That one is 2,900
again: content 2's forbid on the platform's takes (`7955324fe`) brought the takes from 5,953 down to 5,359, and the floor
stays where it was before, a little over half.

Before decision 191 (l) this walked `../kernel/stateright/grants`, an owner model since deleted (decision 192 (d)), and held the code to six rules. Three of them
were owner rules that went with owners: `only_an_owner_changes_the_owners`, `the_last_owner_is_never_taken` and
`the_platform_records_an_owner_only_then`. `a_role_is_given_only_by_who_may_give_it` is now part of
`the_authorizer_uses_the_served_policy`. `no_kernel_rule_keys_on_a_role_called_owner` is walked again, at `second`, and the
floor that counted its refusals before (`role_holder_refused`, 150) is now `named_owner_refused`.

## What it doesn't reach

The rest of grants-held stands on code that isn't on `main`, or on more than one version:

- **A second version.** A deploy is three commits on the machine (propose, end of admission, deploy) and one entry in the
  model, so `two-versions` isn't walked, and neither is the first bundle at `install`. `second` serves content 2 from the
  start. So the rules that need a deploy, or no bundle, aren't walked:
  - `a_forbid_overrides_a_permit`, at `two-versions`. At `second` the forbid is walked as a refusal both sides make (the
    platform takes no role there), but the rule's own race needs content 2 reached by a deploy;
  - `only_a_person_or_their_agent_deploys`;
  - `the_maker_brings_the_first_bundle`;
  - `a_grant_names_a_declared_role`.

  `board-tie` walks the pointer.
- **Erasure.** No move on `main` writes an `Erased` row to a control actor's log. So `an_erased_person_makes_no_move` and the
  model's `Erased` entries aren't walked.
- **Approvals.** No move answers a pending decision on `main`, so `Answer`, `ByApprover` and `AskApprover` aren't walked, nor
  the approval rules. A person's ask for a role is walked as `AskDecision`, which files one decision per caller, action and
  record. A widening's ask and the approver's own have no request.
- **Links, the approver and a timer as callers.** No grant on `main` is a link's, so `GiveLink` and `TakeLink` aren't walked,
  and the guest is a person holding nothing. No route brings the approver or a timer to the control actor.
- **The barrier and leases.** `Answer` is the barrier, which answers no change of grants on `main`, and nothing in a node's
  following has a lease. So `a_change_waits_for_every_node`, `a_lease_comes_back_only_caught_up` and
  `a_node_with_no_lease_decides_nothing` aren't walked, nor the `lease` size's steps.
- **`only_what_is_in_the_log_decides`.** A node's ask is answered here on what has landed. That's the host's fence: a reply
  leaves only once what its handler read is durable (SPEC section 0). No guard of ours makes it, so `walks.txt` doesn't name
  it.

Two moves are left out where the model and the code differ and SPEC says neither:

- **A giving of what its holder already holds**, by a caller the version permits. The model's authorizer refuses it as no change.
  The code writes a second row, and `grants_held` reads the same holders from it. A take removes both rows.
- **A role given to a guest.** The model's guest holds a link and nothing else, and the kernel has no guest: one is a person
  (S-POLICY-11's default).
