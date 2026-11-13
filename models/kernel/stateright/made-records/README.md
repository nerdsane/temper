# The made-records model

> On 13 November (decision 204 (b)), `a_receiver_answers_a_key_it_holds_from_its_log`'s race is judged by `a_sender_hears_what_its_receiver_decided` alone, which compares what the sender heard with the receiver's log, in place of `each_key_is_decided_once`, the guard's own check. `docs/MODELS.md` lists this model's remaining races that only show a rule's switch exists.

Records made by messages (decision 146): a make names a record type, the id the sender gives and the inputs of that type's first move, and a make if missing on a record that is there answers that it is there already and changes nothing. One id may name a record of each type. This is the protocol of S-COMMIT-04's and S-WORK-05's words in `work/build/SPEC-DRAFT-lang-146.md`, checked to a stated size, and it proves nothing for any size.

## What it is

Two senders' commits hold five makes: the first makes ticket 0 and its venue 0 if missing; the second makes ticket 0 again, pass 0, and venue 0 if missing. At the `minted` sizes the makes leave their ids to the kernel (decisions 174, 191 (p) 8): a shift's commit makes two tickets, its makes at steps 0 and 1, and a desk under the shift's own id, whose commit holds the same key at the same position, makes one at step 0, as one caller's key asked of both would. The kernel mints each id at the sender's commit as a digest of the sending record's type and id, the commit's key, its position and the make's step, and the commit stores it with the made type. A bundle deployed after the commits would read make 0 as a pass, and a caller asks for a ticket's first move under the id make 0 is minted under. Each make goes to the actor its type and id name. A holder of the sender sends copies of each make its log holds until the log journals how it ended, up to a bound, and its death loses nothing the log holds. Copies and answers can be lost, and late. A receiver decides a make in its own log: on an absent record its type's first move makes it; on a record that is there a plain make is refused and a make if missing is told it is there, each writing nothing. Once every copy has gone with nothing heard, the sender's log journals unknown.

## Promises and what fails without each rule

| Rule | SPEC | What fails without it |
|---|---|---|
| `a_receiver_answers_a_key_it_holds_from_its_log` | S-WORK-05, S-COMMIT-03 | `each_key_is_decided_once`, then `a_sender_hears_what_its_receiver_decided`: a copy of a make that landed is decided again, refused for the record it made itself |
| `an_actor_is_named_by_type_and_id` | S-COMMIT-04, decision 146 | `a_make_is_turned_back_only_by_its_own_types_record`: with actors named by id alone, a pass under the ticket's id is turned back by the ticket |
| `a_make_if_missing_writes_nothing_on_a_record_there` | decision 146 | `a_record_is_as_its_first_make_made_it`, `each_record_is_made_once`: the second venue make runs the first move again |
| `a_record_there_takes_the_applied_path_if_missing` | decision 146's default | `a_sender_goes_on_by_what_its_record_came_to` |
| `the_next_holder_sends_what_the_log_holds` | S-WORK-05 | `at_rest_every_make_has_ended`, at the `crash` size |
| `a_minted_id_takes_the_senders_full_name` | S-WORK-05, decision 174, DST-FINDINGS 173 | `a_minted_make_is_never_turned_back`: the shift's and the desk's first makes, digested over the bare id, mint one id, and the second is refused for the first's record |
| `the_commit_stores_the_made_type` | S-WORK-05, S-COMMIT-05 | `a_record_is_of_the_type_its_commit_names`: a copy delivered after the deploy makes a pass where the commit said a ticket |
| `a_given_id_in_the_minted_form_is_refused` | S-COMMIT-04, S-IR-05, decision 191 (p) | `a_minted_make_is_never_turned_back`: the caller's ticket holds the minted id first, and make 0 is refused |

The rules are the author's own. No plant agent has tried this model.

## What it answers

- A make lands once however its copies and answers fare, and its sender hears what its receiver decided, only because the receiver answers a key it holds from its log. Without that, the sender of the first ticket can hear "refused" for the ticket it made.
- A make under a minted id makes one record, however its copies fare and whoever else sends or asks: never refused for a record there, never told its record is there (`a_minted_make_is_never_turned_back`), never two records (`each_make_makes_at_most_one_record`), and of the type its commit names. Two makes of one commit make two records. Without each of the three minting rules one of these fails.
- A plain make and a make if missing onto a record that is there write the same, nothing, and differ only in the path their sender goes on by. The default that "already exists" takes the applied path is one rule, `a_record_there_takes_the_applied_path_if_missing`, so the other reading is that rule taken out.

## What it leaves out

The restore window of a replaced holder (`log` holds it), message order between one pair of actors (`messages` holds it), the bound in time behind unknown, and a copy that arrives after its sender journaled unknown, which S-WORK-05's staleness drop answers. A make's inputs and its first move's guard: a refusal by a guard is a refusal like this one.

## How the code is tied

Nothing on `main` makes a record by a message yet. The scenarios `a_quint_make_lands_once_under_retries_and_crashes`, `a_quint_make_if_missing_on_a_record_there_changes_nothing` and `two_quint_types_sharing_an_id_stay_two_records` under `scenarios/kernel/quint-apps/` on `work/lang-red` hold the program to the same promises, and are red there until the make is built.

A make under a minted id lands in the kernel only once this model checks it (decision 191 (p) 8); the code's checks name the three minting rules above.

## Runs

```sh
cargo run --release --offline --locked -- check
cargo run --release --offline --locked -- check --size=crash
cargo run --release --offline --locked -- check --size=losses
cargo run --release --offline --locked -- check --size=minted
cargo run --release --offline --locked -- check --size=minted-crash
cargo run --release --offline --locked -- races
```
