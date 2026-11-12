# The grants model, held to what its plants found, with no owners

An app's grants and changes as entries of its control actor's log: who may make which change, what an approval is bound to,
who may approve, and what a node may decide under (S-POLICY-03, 04, 05, 09, 10 and 11, and S-EVOLVE-01). It is checked to a
stated size and proves nothing for any size.

It began as `../grants` with what the second independent plant round found that model doesn't read (`../plant-round-2/RESULTS.md`,
G-1 to G-6), and the third round's F1 and F2. Since decision 191 (l) ("the owner needs to be taken out of the kernel") it has
no owners. `../grants` was deleted on 11 November (decision 192 (d)), and its tie walks this model now.

## What it models now

**Who may change the app is the policy of the version served at the change's position.** That is S-POLICY-09 as the SPEC draft
`work/build/SPEC-DRAFT-owners-out.md` words it, under Sesh's choices A2, B1 and C1 (decision 191 (p)) and P2 (decision
191 (q)). There is no owner, no
ownership grant, no last owner and no platform recording one. In their place:

- **Roles the app declares.** `Owner` and `Editor`, given and taken by `GiveRole` and `TakeRole`. No kernel rule reads either
  name; `Owner` is the name UniKon's apps use.
- **Versions, each with its own statements.**
  - Content 0 is no bundle.
  - Content 1 is as UniKon's ports say it: the role owner may make every change, and the platform, as UniKon's control
    plane calls, may give and take roles.
  - Content 2 says much: the role editor may make every change, anyone may deploy, and anyone may answer an approval it
    may make. The role owner and the platform may do nothing, and a forbid keeps anyone from taking the editor role.
  - So the door is searched under a sheet that permits little and one that permits too much, and the kernel's own rules
    must hold under both. The `second` size starts at content 2, so a holder of the role an app calls owner is searched where
    its version gives it nothing.
  - `permitted` (model.rs) reads the statements, one to an arm, beside `fold`, and the door and most properties share it.
    So `SHEET` writes the same statements again as data, as the sheet would list them, and
    `the_door_reads_the_sheet_as_written` holds `permitted` to it at every point of the log, for every caller and change,
    reading roles and erasure from the log by `read_back` rather than `fold`. A mistake in `permitted`, such as erasure
    dropped from `Authority::holds`, fails there.
- **The library's built-in statements** name no app role (A2). SPEC's (109aca8 on) permit the platform to delete an app, hold
  it, read its status and write its vault keys, none of which is a change here, so here they permit nothing. Whether they
  should also let the platform give and take any grant is held for Sesh (run/held-for-sesh.md). Until he says, the
  platform gives roles only where a version's own statements let it, as content 1's do.
- **An install, as UniKon does it.** The log starts with the maker deploying the first bundle and the platform giving the maker
  the role owner (`INSTALL`), which content 1's own statements permit. That is the grant route the lead recommends to Sesh
  (the draft's section 7). The `install` size
  starts with no bundle instead, so the first bundle and the declared-role rule are searched.
- **What the kernel keeps, whatever a statement says:**
  - only a person, or an agent acting for one, deploys (S-EVOLVE-01, decision 191 (k) #6), and an answer that serves a
    version is a deploy, so the platform, the app or a follow-on answers no widening;
  - while no bundle is served, only its maker, or an agent for them, deploys one, and no approval of a version does (B1);
  - no role or link is given while no bundle declares one (S-POLICY-03);
  - a link never counts toward an approval (S-POLICY-11);
  - the approver answers no ask of its own (S-POLICY-05);
  - the approver answers only through its call, never as a caller (S-POLICY-10, G-1). Its principal holds no grant and
    deploys nothing, so no rule of its own is needed: `the_approver_answered_only_through_its_call` holds by those;
  - no answer of the approver's gives a role whose holders the policy lets change what the approver may do, or serves a
    version that changes which roles may. This is S-POLICY-10's added half in the draft, which replaces "a request to add an
    owner goes only to an owner";
  - an erased person, an agent for them or a follow-on they armed makes no move (S-LOG-08: "a pseudonym no one can act as").
- **Who approves (P2, decision 191 (q), "person - yes dont overcomplicate").** The kernel keeps only that no one answers
  their own ask, an agent or follow-on for the asker's person counting as the asker. Who may approve is the policy's: the
  built-ins let a person answer, and content 2 lets anyone. An answer must also be one the policy lets its caller make: the
  role it gives, or the version it deploys.
- **Erasure.** An erased person makes no move, by themselves, an agent or a follow-on, and their grants count for nothing
  (S-LOG-08).
  - Before, that held for an owner's powers only. A role holder who was erased could still answer: finding F4, held for
    Sesh on `work/models-round4-grants-held`, whose fix this is.
  - With owners gone the two are one kind of grant, and the first review of this change found the owner-only reading left
    an erased maker bringing the first bundle and an erased person deploying where a version lets anyone. So the rule is
    read for every move. It narrows what an erased role holder may do, which is F4's question for Sesh.

The nodes, the lease, the barrier, the approver's calls (G-1, F1) and the projection read back (`read_back`) are as they were.
The three node sizes reach exactly the states they did before: 200, 1,622 and 15,944.

## What went, and what took its place

| Before (rule or property) | Now |
|---|---|
| `only_an_owner_changes_the_owners`, `a_role_is_given_only_by_who_may_give_it`; `each_change_of_owners_was_a_current_owners`, `no_one_gave_what_they_may_not_give`, and G-3 to G-5's `each_deploy_was_an_owners`, `each_link_change_was_an_owners`, `each_role_taken_was_an_owners` | `the_door_asks_the_served_policy`, `a_forbid_overrides_a_permit`; `each_change_was_permitted_by_the_policy_it_was_decided_under` |
| `no_kernel_rule_keys_on_a_role_called_owner` (a role called owner gave no owner's powers) | the same name: a role called owner gives only what the version's statements give it, searched at `two-versions`, where content 2 gives it nothing |
| `the_last_owner_is_never_taken`, `only_the_platform_records_a_new_owner_after_the_last_is_erased`, `the_platform_records_an_owner_only_then`; G-2's two properties; `a_live_app_has_an_owner_unless_its_last_was_erased` | gone with owners. The platform gives a role where the version's statements let it, as content 1's do (witnesses `the_platform_gives_a_role`, `the_platform_gives_owner_again_once_no_one_holds_it`) |
| `a_widening_waits_for_an_owner_or_the_approver`; `each_approval_of_a_widening_was_an_owners_or_the_approvers` | `a_callers_approval_is_one_the_policy_permits`; `each_callers_approval_was_one_the_policy_permits` |
| `an_agent_never_approves`, `a_follow_on_never_approves`; `each_approval_was_a_persons_or_the_approvers` | gone with P1: who approves is the policy's (decision 191 (q)). `no_link_answered` and `the_approver_answered_no_ask_of_its_own` keep what of it the kernel keeps, and `no_one_answers_their_own_ask` is new |
| `an_ask_about_the_owners_goes_only_to_an_owner` | `nothing_the_approver_answers_reaches_it`; `no_approver_answer_reached_the_approver`, `the_approver_answered_only_through_its_call` |
| none | `only_a_person_or_their_agent_deploys`, `the_maker_brings_the_first_bundle`, `a_grant_names_a_declared_role`, `an_erased_person_makes_no_move`, each with its property, and `the_door_reads_the_sheet_as_written` |

## Promises and what fails without each rule

`grants-held-model rules` lists the 20 rules, and `races` takes each out and prints the shortest run. All 20 are as required
(`RESULTS.md`). They are the author's own: no plant round has read this version. Its rows in
`checks/models-of-the-rest/results.txt` change with it.

## Plants

`plants.py`, `plants-round-3.py` and `plants-round-4.py` are the rounds' plants on the model before decision 191 (l). Most edit
owner rules that are gone, so their texts no longer occur here and they don't run as written. They stay, with
`RESULTS-round-3.md` and `RESULTS-round-4.md`, as the record of what those rounds found. This version needs a plant round of its
own, by an agent that didn't write it.

## How the code is tied

`models/grants-tie` compiles this model's own source and walks it against the control actor of owners-out's step 3b, whose
give and take ask the door of the version the pointer names (`may_change`, `crates/temper-kernel/src/control.rs`). The app
serves content 1 from the start, as `INSTALL` has it, or content 2 at `second`. It holds the code to
`the_door_asks_the_served_policy`, `no_kernel_rule_keys_on_a_role_called_owner` and `a_node_keeps_the_newest_it_heard`
(`checks/models-of-the-rest/walks.txt`). Its README says what it reaches and what it
doesn't.

## Runs

`RESULTS.md` has what each run found. `checks/79-models-of-the-rest` runs its rows. On a workspace, never on the laptop:

```sh
cargo run --release --offline --locked -- check                     # the door, every caller, an installed app
cargo run --release --offline --locked -- check --size=two-versions # a second version that says much
cargo run --release --offline --locked -- check --size=install      # no bundle yet: the first bundle and declared roles
cargo run --release --offline --locked -- check --size=second       # content 2 first: the role owner holds nothing
cargo run --release --offline --locked -- check --size=adoption     # what two nodes do with a change
cargo run --release --offline --locked -- check --size=lease        # and with a lapse
cargo run --release --offline --locked -- check --size=lost-tail    # a commit that never lands
cargo run --release --offline --locked -- races
```
