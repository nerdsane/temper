# Red

Who an app's owners are (S-POLICY-09), with real credentials through the real door to a real tenant's log, then the app's real control actor on real nodes, all through the simulator. Each line was printed by `temper-v2 dst <name> --seed 1` through `ws-run`, and seeds 2 and 3 fail on the same assertion. At this commit `temper_kernel::control` holds the real types and signatures with the work not done: `owner_news`, `owners_in`, `authority_in` and `accepted_diffs` come back empty, and `RecordOwner`, `OwnerErased`, `Give`, `Take` and `AcceptDiff` are refused every time. So each scenario stops at its first need for an owner: the tenant's log has told the app's control actor nothing. What each asserts after that has not run.

scenario=an_install_names_its_first_owner seed=1 commit=05d936244c65f391f02636557c1ffcc3cf91aa97 assertion=app AppId(225764889088785048229505637188269353069) was made, and its tenant's log told its control actor nothing
scenario=only_a_current_owner_changes_the_owners seed=1 commit=05d936244c65f391f02636557c1ffcc3cf91aa97 assertion=app AppId(225764889088785048229505637188269353069) was made, and its tenant's log told its control actor nothing
scenario=the_last_owner_stays seed=1 commit=05d936244c65f391f02636557c1ffcc3cf91aa97 assertion=app AppId(225764889088785048229505637188269353069) was made, and its tenant's log told its control actor nothing
scenario=a_role_called_owner_is_no_owner seed=1 commit=05d936244c65f391f02636557c1ffcc3cf91aa97 assertion=app AppId(225764889088785048229505637188269353069) was made, and its tenant's log told its control actor nothing
scenario=after_the_last_owner_is_erased_the_platform_names_the_next seed=1 commit=05d936244c65f391f02636557c1ffcc3cf91aa97 assertion=the tenant's log told the control actor nothing of its first owner
scenario=owners_hold_under_faults seed=1 commit=05d936244c65f391f02636557c1ffcc3cf91aa97 assertion=app AppId(225764889088785048229505637188269353069) was made, and its tenant's log told its control actor nothing

## What these scenarios read the entry as

If one of these is wrong, say so rather than work around it, since the scenario's file can't change without a new red.

- A platform log and an app's actors are two simulators here, as in `scenarios/auth/caller-identity`, since no one machine runs both. So what a tenant's log tells a control actor crosses by `owner_news`, a pure function of the commit, and the scenario delivers what it returns. A create-app gives `RecordOwner`, an erasure gives `OwnerErased`, in the log's order, each under a key from its commit, so a second delivery is one move. `an_install_names_its_first_owner` and `after_the_last_owner_is_erased_the_platform_names_the_next` read them in that order.
- `RecordOwner` is the platform's one way to name an owner, for an app with none, at install or after the last owner's erasure. The platform's `Give` of ownership is refused.
- An erased owner's id is the pseudonym: an id the door never gives out again (S-AUTH-01). The grant's row stays on the log, `owners_in` leaves it out, and that id is refused here too.
- An agent acting for an owner is no owner, for accepting a diff or for changing the owners.
- A current owner's `Give` of a role or group the bundle declares commits, which is how `a_role_called_owner_is_no_owner` makes its holder. The barrier is not asserted here (S-POLICY-04): each change is read from the log once it commits.
- The scenarios share `Claims`, `Issuer`, `World` and the like from `scenarios/auth/caller-identity`.
