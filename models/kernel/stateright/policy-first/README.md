# The policy-first model

What a caller hears, and in what order it is decided, on one record's actor: Sesh's decision 99 on S-POLICY-06 ("policy decides first, so a refused caller hears only what the policy says"), with S-COMMIT-03's repeat, S-READ-03's If-Match, S-COMMIT-04's task that asks and then commits, S-AUTH-05's statements and S-AUTH-11's engine error. It is checked to a stated size and proves nothing for any size.

No other model reads this. `isolation` compares answers across apps and tenants, with the authorizer as one step and no repeats. The kernel models have no policy.

## What it is

- `src/model.rs`: one record, its log, a grant a control actor can change, and `authorizer`, the order under test. A request has a caller, an action, an input, a key (none, or one of three) and maybe a pin. A task's first ask (`Step::Ask`) writes nothing and commits later, with the grant and the record free to move in between. A pending decision is filed only by a caller's own ask.
- `src/props.rs`: what a caller may hear, by a reading of the bundle's statements and the record of its own (`policy_says`, `may_read`). Nothing there reads the order `authorizer` goes in, or a rule's switch. Each property asks every request of every caller at every state, so no step has to send it first.
- Two sides side by side: `a_refused_caller_hears_the_same_on_every_record` compares a refused caller's answer on each state with its answer on a blank one.

Callers: a member (a grant that can go), an owner (named by the record's owner field, no grant), a stranger, and a caller with no person behind it (an app or anonymous, which a statement must not read as a value). Actions: `Open`, a first move whose statement reads what it would make; `Close`, a statement on the record's owner field; `Reopen`; and an action the bundle doesn't declare.

## Rules, each with what must fail without it

`policy-first-model rules` prints them, and `races` takes each out and prints the shortest run. All 13 are as required.

| Rule | SPEC | What fails without it |
|---|---|---|
| `policy_decides_before_the_step` | S-POLICY-06, decision 99 | `a_refused_caller_hears_only_the_refusal` |
| `a_conflict_goes_only_to_who_may_move` | S-POLICY-06, S-COMMIT-03 | `a_used_key_tells_a_stranger_nothing` |
| `a_repeat_comes_before_the_policy` | S-COMMIT-03 | `a_repeat_gets_its_first_receipt` |
| `a_repeat_comes_before_if_match` | S-COMMIT-03, S-READ-03 | `a_repeat_gets_its_first_receipt` |
| `a_refusal_names_no_position` | S-POLICY-06, decision 99 | `a_refused_caller_hears_the_same_on_every_record` |
| `a_statement_of_nothing_holds_nothing` | S-AUTH-05, decision 99 | `a_refused_caller_hears_only_the_refusal` |
| `a_first_move_is_asked_of_what_it_would_make` | S-POLICY-06, S-AUTH-05 | `who_may_move_hears_why` |
| `a_permit_is_decided_again_at_its_commit` | S-COMMIT-04 | `each_commit_had_a_permit_at_its_position` |
| `a_refusal_writes_nothing` | section 0, S-COMMIT-02 | `a_refused_request_writes_nothing` |
| `a_receipt_shows_what_may_be_read_now` | S-COMMIT-03 | `a_receipt_shows_only_what_may_be_read_now` |
| `one_decision_waits_per_caller` | S-POLICY-06 | `at_most_one_decision_waits` |
| `an_engine_error_never_permits` | S-AUTH-11 | `an_engine_error_is_never_a_permit` |
| `a_read_is_refused_the_same_on_nothing` | S-POLICY-06, decision 99 | `a_refused_read_tells_nothing` |

The rules are the author's own. No plant agent has tried this model.

## What it leaves out

- **Faults.** A move commits in one step, a crash only drops a task's ask (`DropAsked`), and a takeover changes nothing here. The log model owns the rest of what a crash can do to a repeat.
- **More than one actor.** A claim's registry is a step that isn't here: `Step::Ask` stands for all of a task's asks.
- **The barrier.** The grant here is what this node has adopted. `barrier-on-host` owns when a change is answered.
- **What a refusal says beyond its kind.** Who would pass, its remedy and its sentence are S-POLICY-06's other half, which QA reads.
- **The dedup window.** A key stays used for good here.
- **Any statement but these.** A statement is one of a fixed table, so "what the policy says" can't be false in a new way.

## How the code is tied

The authorizer this model reads is on `main`: `MoveMachine::policy_first`, `refused_first`, `heard_as_a_repeat` and `run_write` in `crates/temper-kernel/src/commit.rs`, `asked_first` with `Authorizer::of_nothing`, `says_how_far_its_log_is` with `as_its_caller_hears` in `outcome.rs`, `read_of_nothing` in `read.rs`, and `temper_policy::CedarAuthorizer` with its budget.

`models/policy-first-tie` walks this model against that code: the model's own source, compiled beside the machine a node makes for an app's actor, under the code's Cedar authorizer, over rows in memory. On each state a walk reaches, both must agree on what each caller hears of a write, an ask and a read, and on what each step wrote. It holds 11 of the 13 rules to the code, each shown by taking it out of the model, and `checks/models-of-the-rest/walks.txt` names them; its README says what it leaves out (`one_decision_waits_per_caller`, which is the control actor's, and `a_receipt_shows_what_may_be_read_now`, since a receipt on `main` carries no body). `checks/79-models-of-the-rest` runs it.

The scenarios run the production machine under faults: `a_stranger_hears_one_answer_to_a_move`, `a_stranger_hears_one_answer_to_a_read`, `a_used_key_tells_a_stranger_nothing`, `a_permit_hears_every_refusal`, `a_statement_of_a_record_not_there_holds_nothing`, `ingress_checks_policy_first`. `checks/models-of-the-rest/ties.txt` names the scenarios that hold four of these rules.

## Runs

```sh
cd models/kernel/stateright/policy-first
cargo run --release --offline --locked -- check                   # about a second
cargo run --release --offline --locked -- check --size=long
cargo run --release --offline --locked -- races                   # every rule out, with its shortest run
cargo run --release --offline --locked -- check --without=policy_decides_before_the_step --stop=a_refused_caller_hears_only_the_refusal
```

`checks/79-models-of-the-rest` runs the default size and the races, and pins each word.
