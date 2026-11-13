# The effect-slots model, held to what its plants found

> The first `effect-slots`, which this copy began beside, was retired on 13 November (decision 204 (b)): this copy holds all it held. Where this file names `effect-slots` or `../effect-slots`, it means that copy as it stood at main `12d937200`.

`../effect-slots` with what the second independent plant round (`../plant-round-2/RESULTS-2.md`, its findings ES-1 to ES-4) found that model doesn't read. It stands beside `../effect-slots`, as C-11's default puts anything new: `../effect-slots` is as it was, and its rows in `checks/models-of-the-rest/results.txt` are unchanged. It is checked to a stated size and proves nothing for any size.

What it models is `../effect-slots`'s: one actor holding a parent record and a child, whose effects are asked by commits, begin, may hang, and end, and a crash that leaves a start with no end for a later holder to journal unknown (S-WORK-07). That README says what it answers about `EffectsSoFar` and `calls`' F3, and what it leaves out; all of it holds here. This one says what is new.

## What is new

The round found that every property read the journal's standing and nothing else, and that an end heard and an unknown journaled both became one `Ended`, so a plant that ends an effect with nothing performed, begins one before or after its time, or has the wrong life journal its end, passes. Here the properties read what happened:

- `started` is what was performed and `asked` what the log asked, as before, and each new property reads one of them, not only whether the slot came free.
- The journal keeps an unknown apart from an end heard: `Standing::Unknown { began, by }` and `Standing::Ended { began, by }`. `began` and `by` are ghosts, the life that journaled the attempt's start and the life that journaled its ending, set at the step that journals it; the journal itself holds only the outcome.
- The three guards these properties rest on, which `../effect-slots` has and names no rule for, are rules now, so `races` shows each is needed.

| Finding | SPEC (S-WORK-07) | New here | What the round's plant does now |
|---|---|---|---|
| ES-1. Nothing says an effect asked is ever performed | "a second effect waiting as a durable intent"; "delivery is at least once" | `every_ended_effect_began`: an effect whose outcome is journaled is in `started`. `at_rest_every_effect_asked_has_ended`: at rest, each effect in `asked` has its outcome journaled, so an intent lost back to "not asked" is read too | `a-crash-drops-the-waiting-intents` and the child's form fail `every_ended_effect_began`; this model's `a-crash-forgets-the-waiting-intents` fails the at-rest one |
| ES-2. Nothing says an effect begins only after the commit that asks it | "performed only after its move's commit is confirmed" | `nothing_begins_before_it_is_asked`: every effect in `started` is in `asked`. Rule `an_effect_begins_only_from_its_waiting_intent` | `begin-before-its-commit` and the child's form fail it |
| ES-3. Nothing says an effect is performed at most once | the final outcome "is journaled with the declared move it feeds, so replay folds it and never performs the call again" | `each_effect_begins_at_most_once`: no effect is twice in `started` (one attempt per effect here). The same rule | `an-ended-effect-begins-again` and the child's form fail it |
| ES-4. Only a later holder journals an unknown, and only the sender hears an end: neither is read | "a new holder that finds a start with no end journals it unknown"; "only the node that journaled a start sends that attempt, once" | `only_a_later_holder_journals_unknown`: each `Unknown`'s `by` is a later life than its `began`. `each_end_is_heard_by_the_life_that_began_it`: each `Ended`'s `by` is its `began`. Rules `only_a_later_holder_journals_unknown` and `only_the_life_that_began_it_hears_its_end`; witness `a_later_holder_journals_an_unknown` | `the-holder-that-began-it-journals-it-unknown` fails the first, and `a-later-life-hears-the-end`, which on `../effect-slots` reached no new state (a later life's `End` landed where its `Unknown` would), now reaches a state with `by` past `began` and fails the second |

`Ask` reads `asked`, the log, beside the standing, so one commit asks each effect: with every rule in, the two agree, and the search's states are the same; with an intent lost back to "not asked", only the log says it was asked.

## Promises and what fails without each rule

`effect-slots-held-model rules` lists the 7 rules, `../effect-slots`'s 4 and three new, and `races` takes each out and prints the shortest run. `../effect-slots`'s README has the table of the 4; the new ones are:

| Rule | SPEC | What fails without it |
|---|---|---|
| `an_effect_begins_only_from_its_waiting_intent` | S-WORK-07 | `nothing_begins_before_it_is_asked` |
| `only_a_later_holder_journals_unknown` | S-WORK-07 | `only_a_later_holder_journals_unknown` |
| `only_the_life_that_began_it_hears_its_end` | S-WORK-07 | `each_end_is_heard_by_the_life_that_began_it` |

## How the code is tied

As `../effect-slots`: `crates/temper-kernel/src/effects.rs` holds `EffectsSoFar`, no check walks this model against it, and no scenario on `main` has two records of one actor ask a call.

## Runs

`RESULTS.md` has what each run found. No check runs this model yet: its rows for `checks/models-of-the-rest/results.txt` wait for Sesh's words on branch `work/models-held-c-nr-pins`. On a workspace, never on the laptop:

```sh
cargo run --release --offline --locked -- check
cargo run --release --offline --locked -- check --size=crash
cargo run --release --offline --locked -- check --size=four
cargo run --release --offline --locked -- races
python3 -I plants.py                                       # the round's plants, aimed at this model
```
