# Red

Who an app's owners are (S-POLICY-09) and what a grant does (S-POLICY-03), with real credentials through the real door to a real tenant's log, then the app's real control actor on real nodes, all through the simulator. Each line was printed by `temper-v2 dst <name> --seed 1` through `ws-run`, and seeds 2 and 3 fail on the same assertion.

The first six were taken on a branch from the last commit before the owners' machine with main merged in, since editing `owners.rs` needs a new red and the machine would have turned them green. At that commit `temper_kernel::control` holds the real types and signatures with the work not done: `owner_news`, `owners_in`, `authority_in` and `accepted_diffs` come back empty, and `RecordOwner`, `OwnerErased`, `Give`, `Take` and `AcceptDiff` are refused every time. So each stops at its first need for an owner: the tenant's log has told the app's control actor nothing. What each asserts after that has not run there.

The last two were taken with the owners' machine in, since what they are about is what it doesn't do. `a_grant_comes_by_its_follow_on` gets past its first owner and past its move being answered with the control actor's holder stalled, on 300 seeds of 300, and stops because `Planned::Grant` stays in its commit, so the control log never gets the row. `a_role_on_the_log_decides_a_move` stops at its first decision, on 100 seeds of 100: a node's machine has no policy door yet, so a person with no grant moves. Once `authorized-door` is merged in, it should stop at its next one instead, the same person with the role's grant on the log being refused, since a node's `Authority` is what its machine was made with. That second stop has not been run.

scenario=an_install_names_its_first_owner seed=1 commit=05d936244c65f391f02636557c1ffcc3cf91aa97 assertion=app AppId(225764889088785048229505637188269353069) was made, and its tenant's log told its control actor nothing
scenario=only_a_current_owner_changes_the_owners seed=1 commit=05d936244c65f391f02636557c1ffcc3cf91aa97 assertion=app AppId(225764889088785048229505637188269353069) was made, and its tenant's log told its control actor nothing
scenario=the_last_owner_stays seed=1 commit=05d936244c65f391f02636557c1ffcc3cf91aa97 assertion=app AppId(225764889088785048229505637188269353069) was made, and its tenant's log told its control actor nothing
scenario=a_role_called_owner_is_no_owner seed=1 commit=05d936244c65f391f02636557c1ffcc3cf91aa97 assertion=app AppId(225764889088785048229505637188269353069) was made, and its tenant's log told its control actor nothing
scenario=after_the_last_owner_is_erased_the_platform_names_the_next seed=1 commit=05d936244c65f391f02636557c1ffcc3cf91aa97 assertion=the tenant's log told the control actor nothing of its first owner
scenario=owners_hold_under_faults seed=1 commit=05d936244c65f391f02636557c1ffcc3cf91aa97 assertion=app AppId(225764889088785048229505637188269353069) was made, and its tenant's log told its control actor nothing
scenario=a_role_on_the_log_decides_a_move seed=1 commit=12288e1bdfc9ad52a7bb2830328338289852f316 assertion=the log holds no grant of the role: Principal { kind: Person, id: OpaqueId(486997d2bcf30ed68f4724de6d0186405e6235fbf43c8fb1d043bd01508a7304), acting_for: None, agent_kind: None } asked for Edit, and it answered Applied { position: 1 }

`a_grant_comes_by_its_follow_on` is left out of this tree for now: main's `FollowOn::Grant` took a box, so its file no longer compiles, and it needs its writer's edit and a new red. Its file and its first red are on the branch `work/grants-and-owners-red`, at 0e878c23.

## What these scenarios read the entry as

If one of these is wrong, say so rather than work around it, since the scenario's file can't change without a new red.

- A platform log and an app's actors are two simulators here, as in `scenarios/auth/caller-identity`, since no one machine runs both. So what a tenant's log tells a control actor crosses by `owner_news`, a pure function of the commit, and the scenario delivers what it returns. A create-app gives `RecordOwner`, an erasure gives `OwnerErased`, in the log's order, each under a key from its commit, so a second delivery is one move. `an_install_names_its_first_owner` and `after_the_last_owner_is_erased_the_platform_names_the_next` read them in that order.
- `RecordOwner` is the platform's one way to name an owner, for an app with none, at install or after the last owner's erasure. The platform's `Give` of ownership is refused.
- An erased owner's id is the pseudonym: an id the door never gives out again (S-AUTH-01). The grant's row stays on the log, `owners_in` leaves it out, and that id is refused here too.
- An agent acting for an owner is no owner, for accepting a diff or for changing the owners.
- A current owner's `Give` of a role or group the bundle declares commits, which is how `a_role_called_owner_is_no_owner` makes its holder. The barrier is not asserted here (S-POLICY-04): each change is read from the log once it commits.
- A holder replaced between a proposal and the end of its admission has ended that admission unknown (S-EVOLVE-03), so `a_diff` proposes again, up to four times, and any other end of it fails.
- A grant's follow-on is a message (S-IR-04), so its message reaches a control actor's handler as a body no caller sent, and `a_grant_comes_by_its_follow_on` delivers those bodies again as they were. A repeat adds no row, whatever it is answered.
- The move on the control actor's log runs as whoever made the action's move (S-AUTH-07), under `Cause::Message`, and its action's path takes the outcome in the commit with `message_outcome` set, at step 0 of the move that sent it (S-WORK-09).
- A follow-on giving ownership is a current owner's move like any other: started by an owner it is applied, and started by anyone else it is refused, whatever the reason says. The reason isn't asserted.
- A move is answered at its commit: with the control actor's holder paused and no time passing, a move that leaves a grant's follow-on is answered, on another node.
- `a_role_on_the_log_decides_a_move` gives a change on the control actor's log five minutes to reach a node, and doesn't assert the barrier (S-POLICY-04). What a node decides after that is what it holds: the grant at the end of the log decides, on whichever holder. It makes the app with `HeldBundle::of` and asks for no door, since the host hands a machine its door on `work/authorized-door`.
- These scenarios read a follow-on's route no further than the control actor: `crates/temper-api` has no route that makes a grant, and no scenario here asks one.
- The scenarios share `Claims`, `Issuer`, `World` and the like from `scenarios/auth/caller-identity`.
