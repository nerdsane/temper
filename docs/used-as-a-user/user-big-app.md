# Used as a user: a working tool of a small business's size

Recorded on 9 November 2026, at the commits named below. "Today" and "now" here mean then, and main has moved since: see `README.md` in this folder.

An agent building a tool on Temper from outside, from `docs/FIRST-RUN.md`, `docs/first-run/spec.qnt` and `tools/first-run/run.sh`, and reading code only after something failed. The tool is Spoke and Chain, a bicycle repair shop invented for this, `user-big-app/shop.qnt`: customers, parts, mechanics, jobs and invoices; a unique email on a customer and a unique SKU on a part; a job's accept sending a message to its part, its bench one to a mechanic, an invoice one to its customer; a quote that lapses after seven days and an invoice that falls due after its terms, both timers; an invoice charged to a card gateway outside; a manager's role for a write-off; six rules, one across jobs and invoices. Smaller apps on the way to it are beside it (`a-part`, `b-customer-part`, `c-three`, `d-four`, `e-five`), with `coord.qnt` for rules across two records and `module.qnt` for a module.

Nothing below is simulated: a SeaweedFS bucket in docker (`chrislusf/seaweedfs@sha256:ccad23e1...`, as `tools/first-run/run.sh` has it), keys made in files for each run and never printed, the built `temper-admission` with its pinned solvers, `temper-serve` running on the host's disk, and HTTP over TCP from curl and Python in other processes. The first admission ran on `workspace-temper-v2-10`; everything else on `workspace-temper-v2-7`, at a load of 20 to 150 on 16 threads all the while, so every time here is that machine's. The scripts are in `user-big-app/`: `lib.sh` (bucket, keys, node, calls), `run1.sh` (tenant, issuer, app, admission, node, deploy, then a `drive*.sh`), `admit.sh` and `admit5.sh` (generator and admission, timed), `gateway.py` (the card gateway), `tap.py` and `tapread.py` (a recorder between the node and its bucket). Findings are by their number in `docs/DST-FINDINGS.md`.

## Where it stands, at b92cda18

- **Works for a user:** a tenant, an issuer, an app, admission and a deploy; a node that starts on its first try (finding 62, fixed by another builder); five records with moves, guards and statuses, each refusal typed and in the app's words; unique keys, under a race too (finding 65, fixed here); idempotency keys; a role by a grant; a timer, after a restart too; `kill -9` with nothing lost; `$metadata` and `$history`.
- **Doesn't, yet:** a rule (every one of the shop's five one-record rules is proved, and admission stops at the evolution check, which hasn't landed; the rule across jobs and invoices is needs-coordination); a message between records and an outside call (each move answers 200 and its follow-on goes nowhere); a module; a list, `$offered`, `$commits`, `$openapi`, `/status`; a second version over a deployed one; a guide in `docs/` past one record, and a generator outside `checks/`.
- **Findings:** 62 (fixed by another builder), 63 (open), 64 and 65 (fixed here), 66 (harness, fixed in part).

## How a person learns to write an app

What's in `docs/` shows one record with no rule, no message, no timer and no outside call: `docs/first-run/spec.qnt`. Nothing in `docs/` says how to write a second record, a unique key, a message, a timer, an outside call, a role or a module. `docs/AUTHORING-PILOT.md` says what its sessions were given: the library's text in `crates/temper-quint/src/library.rs` and an app under `checks/explorer/gate_apps/`. So this app was written from those two, which is reading the crates. **Docs: a person has no guide past one record.**

The part of a spec between `// temper:generated begin` and `end` has to be written by the generator. The only way to run it is `checks/authoring-pilot/fill.rs`, compiled by hand with `rustc` against a target directory, as `checks/authoring-pilot/admit` does; its own comment says it stands where `temper-bundle` will. Nothing in `docs/` says this either.

## The stages, timed

| Stage | What ran | Took | Commit |
|---|---|---|---|
| Build | `cargo build -p temper-serve -p temper-admission -p temper-check -p temper-ir`, then `fill.rs` by `rustc` | 157 s, warm | 11c17197 |
| Generator | `fill` on each app | 0.14 to 2.5 s | 11c17197 |
| Parse, explorer, proof, admission | `temper-admission --bundle <filled spec> --store <dir>`, `shop-no-rules` (35 moves, no rule) | 10.45 s, 3.58 s and 4.27 s on three runs | 58fe5099 |
| The same, on newest main | every app | refused in 3 to 14 s before reading the bundle, **finding 64** | 11c17197 |
| Node start | `temper-serve ... --app <prefix> <hash> <store>/<hash>` | 1.3 to 3.7 s when it started; 1 to 5 tries, **finding 62** | 58fe5099 |
| Serving | a move, a read | most 0.06 to 0.4 s; about one in ten 2.1 to 2.5 s, **finding 62** | 58fe5099 |
| Parse, explorer, proof, admission, with the key fixed | `shop-no-rules`; `shop` with six rules; `c-three` | 10.6 s admitted; 33.4 s refused; 22.9 s refused | 73ee1a47 |

## What was tried

### Admission on 1aaa8c75

```
$ temper-admission --bundle s/shop.qnt --store st
admission: will not run: the proof checker is not the one this release's key names
```

Exit 1 in 4.9 s, for any bundle. Another user reached it first: finding 57, fixed at c858e3447.

### Admission, app by app, at 58fe5099

| App | Generator read | Admission said | Fair? |
|---|---|---|---|
| `a-part`: one record, one rule | moves=5 rules=1 | refused: `stock_never_below_zero rejected-not-yet-proven`; `explored to depth 4: 375 states, 15000 moves tried; cvc5 0 z3 0 checker 0; ran out of states per rule` | The rule is `stock >= 0` over a `take` whose guard holds `stock >= count`. The search ran out, and the prover was never asked (cvc5 0, z3 0). Nothing says what to do. SPEC 0.3's S-VERIFY-03 now says such a rule goes on to the prover |
| `b-customer-part`: two records, two rules | moves=10 rules=2 | both `rejected-not-yet-proven`, cvc5 0 z3 0, ran out of states | as above |
| `c-three`: three records, three rules | moves=15 rules=3 | `bench_is_never_overfull proven` (depth 11, 153 states, cvc5 8098 z3 9650 checker 301); the other two `rejected-not-yet-proven`, prover never asked | The rule the search finished was proved |
| `d-four`: four records, four rules | moves=26 rules=4 | all four `rejected-not-yet-proven`; three `explored to depth 1: 135 states` | A fourth record took `bench_is_never_overfull` from proven to not proven: its states went to the other records' moves |
| `coord`: two records; a rule that holds by each alone, one that needs both, one false | moves=5 rules=3 | `holds_by_each_alone rejected-needs-coordination`; `needs_them_to_agree rejected-false` with its run (`open_till`, `shut`, `fill`); `no_two_tills_share_a_sku rejected-false` with its run (two `open_till` with one SKU) | The runs are what a person needs. `rejected-needs-coordination` of a sum of two fields each never below zero says nothing of what to change |
| `e-five`, the shop as first written, with `milliseconds(t.terms)` as the invoice timer's wait (`e-five.qnt` now holds the fix) | none | refused at parse: `Spec(Refusal { location: Location { line: 577, column: 45 }, reason: DurationNotLiteral, naming: Some(Name("milliseconds")) })` | The line is in the generator's output, not the file the person wrote, and the words are Rust's debug print. A wait written `t.terms`, a field typed `Millis`, is taken |
| `module`: a part's price from a pure module | none | refused at parse: `ModuleMissing { hash: [0, 0, ... 0] }` | Fair that it's refused: `docs/NOT-WIRED.md` and `docs/AUTHORING-PILOT.md` say a bundle naming a module is refused. But the words are 32 zeros in a debug print, and nothing tells a person how a module's source or hash is given |
| `shop-no-rules`: the shop with its rules taken out by `strip-rules.py` | moves=35 rules=0 | `admitted cd23a9a9...`, then `eca3e06f...` with the manager's role | At this run a bundle with a rule couldn't be admitted at all (since `df51d385` one can): `crates/temper-admission/src/gate.rs` stopped one whose every rule is proven at `the evolution check against stored records: it has not landed`. So the shop served is the shop without its rules |

### Serving the shop at 58fe5099 (`runs/r2`, `r3`, `r4`, `t1`)

Each run: a tenant and an issuer made by the operator, an app made by its owner, admission into the app's store, the node started again with that bundle, the deploy posted, then the moves. Answers are cut to what matters.

| Asked | Answer | Fair? |
|---|---|---|
| Start the node: `temper-serve --listen ... --bucket-endpoint ... --bucket run --bucket-keys ... --node 1 --data ... --root-key ... --platform-issuer ...` | on 1 to 4 tries in 5: `node: stopped: S3 startup conditional-write probe failed: Duplicate("...") was told Failed("deadline elapsed")`, and `Create`, `Replace`, `Stale` the same, each about 2.2 s after it began | No. **Finding 62**: the bucket answered every probe within 10 ms |
| `POST /tenants`, `/tenants/<t>/issuers`, `/apps`, `/apps/<a>/bundles` | 200 each; the deploy `{"bundle":"cd23a9a9...","position":3,"nodes_confirmed":false}` | Yes; `nodes_confirmed` false is what NOT-WIRED says |
| `POST .../Customer('asha')/App.sign_up` `{"email":"asha@shop.invalid","name":"Asha"}` | 200 `recorded`, 0.28 s | Yes |
| `POST .../Invoice('i1')/App.raise_it` with `terms` 3000, whose timer fires `fall_due` (`r3`) | 8 s and 28 s on: position 1, status still `Raised`, `$history` one move, the node's log nothing | No. **Finding 63**: the policy didn't let a person make `fall_due`, so the fire, acting as its armer, was refused, and admission had admitted that |
| The same with `fall_due` permitted to a person (`r4`) | 8 s on: `Overdue`, `updated` exactly 3000 ms after `created`; `$history` shows `fall_due` | Yes |
| `POST .../Invoice('i3')/App.fall_due` by hand | 422 `guard`: `Only the clock makes an invoice overdue.`, `caused by TimerFire`, `no_decision_helps` | Yes, in the app's words |
| The invoice's message to its customer, `DoOwe` | 8 s on, the customer's `owed` is 0 at position 0 | It never left: NOT-WIRED says a node has no Messaging, so no follow-on runs. The move answers 200 `recorded`, and nothing a caller can read says its message went nowhere |
| `POST .../Invoice('i2')/App.charge`, an outside call to `gateway.py` on 127.0.0.1:18099 | 200 `recorded`; 8 s on, still `Charging`; the gateway heard nothing | As above: NOT-WIRED says no outside effect is carried out. The record stays `Charging` for good, and nothing says why |
| One idempotency key three times, the third with another body | `recorded`, `replayed`, then 409 `key_conflict`, `another idempotency key would pass` | Yes |
| `kill -9`, then a start on the same disk and bucket | the part's stock and position as they were; the next move at the next position | Yes |
| An invoice with `terms` 2000, the node killed at once and started 6 s later | read after the start: `Overdue`, `updated` 2000 ms after `created` | Yes: the timer ran after the restart, at its time |
| A second version over the deployed one | 422 `{"code":"new_version_not_checked_yet"}` | What NOT-WIRED says. The answer has no `words` and no way on, unlike the other refusals |
| `GET /status`, `/status/<app>`, as the operator and as the owner | 503 `{"code":"unavailable"}` | No route says whether the node is well |
| `POST .../Invoice('i1')/App.write_off`, which needs a manager | 403 `not_allowed`: `a holder of the role manager, by a grant would pass. To ask, file a pending decision on a move of write_off on i1.` | Yes, and it says what to do |
| `POST /apps/<a>/grants` `{"subject":"subject-owner","role":"manager"}`, then the write-off again | 200, then 200 `recorded`, `WrittenOff` | Yes |
| 30 `take` of one from a part holding 22, on 10 threads | 22 `recorded`, 8 422 `guard`; stock 0 | Yes: none lost, none over |
| One email under ten ids at once | 1 `recorded`, 9 409 `key_held` | Yes |
| 200 sign-ups one by one, each its own email | all 200 `recorded`, 1.1 a second, p50 0.19 s, p90 2.43 s, max 6.7 s | Slow: a unique key costs a claim |
| 200 more on 16 threads | all 200, 1.8 a second, p50 7.4 s, max 20.5 s | Slow |
| 300 moves on one record, one by one | all 300, 10.1 a second, p50 0.09 s, max 0.24 s | |
| 40 hires one by one, no unique key | 34 in 0.11 to 0.46 s; 6 in 2.25 to 2.40 s | **Finding 62** |
| 25 more through `tap.py` | 24 in 0.17 to 0.30 s, one in 2.48 s; every bucket answer within 0.8 s, most within 10 ms; in the slow one the node sent nothing to the bucket for 2.25 s after a 200 it was given | **Finding 62** |

### Newest main, 11c17197

| Asked | Answer | Commit |
|---|---|---|
| `admit5.sh shop shop-no-rules coord module c-three`: the new generator, then `temper-admission` | every one `admission: will not run: the proof checker is not the one this release's key names`, exit 1 in 3.2 to 13.6 s. **Finding 64**, fixed in this push | 11c17197 |
| The key moved to `small-checker-6` and the table's hash, then the same on `shop-no-rules` | `admission: admitted 9572e0c9...`, exit 0 in 10.6 s, verdict `1-1-6-0-3.verdict` | 73ee1a47 |
| `checks/44-admission-no-modes` on that commit, which holds the key's pair | the pair holds; still red on two lines of another change, c1a38c88a's checking of stored proofs on every core: `admission's library names temper_io::at_once, which is no declared input` and the same of `temper_io::shared`. Not mine to loosen: `ADMISSION_MAY_NAME` in `checks/admission-binary/structure.rs` is a check, so that is Sesh's | 73ee1a47 |

### Admission and serving at 73ee1a47, newest main with the key fixed (`runs/admit6-73ee1a47.txt`, `runs/r6.txt`)

| Asked | Answer | Fair? |
|---|---|---|
| `admit5.sh` with `B=built3`: `shop`, all six rules | refused in 33.4 s: five `rejected-not-yet-proven`, all but one `explored to depth 1: 135 states, 15000 moves tried; cvc5 0 z3 0`, and `money_across_jobs_and_invoices rejected-needs-coordination` | The whole shop's search gives each rule depth 1, and the prover is never asked. Nothing says what to do but take rules out. S-VERIFY-03 in SPEC 0.3 sends such a rule to the prover, which `proof-explorer-3` has in hand |
| `coord`, `module`, `c-three` | as at 58fe5099, in 3.8 s, 6.0 s and 22.9 s | as above |
| Start the node | `Create was told Failed("deadline elapsed")` once, then up in 4.4 s | Finding 62, fixed since on main by another builder (2950632a), not retried here yet |
| `POST .../Customer('asha')/App.sign_up` `{"email":"asha@shop.invalid","name":"Asha"}`, the first move of a record with a unique key | 503 `{"code":"DispatchTransient"}` in 1.45 s; then `GET .../Customer('asha')` 404 `no_such_record` | No. **Finding 65** |
| The same email under `asha2` | 409 `key_held`: `Refused by the unique key email, whose value another record holds` | No: no record holds it. Finding 65 |
| `Part('brake')` and `Part('chain')` `list_part`, each with a fresh SKU | 503 `DispatchTransient`, each | Finding 65 |
| `Mechanic('mo')/App.hire`, `Job('j1')/App.quote`, `accept`, a record with no unique key | 200 `recorded` each; the job `Reserving` | Yes; its message to the part goes nowhere, as NOT-WIRED says |
| `GET .../Customer(email='asha@shop.invalid')` | 404 `undeclared_route` | A record by its unique key isn't a route a caller has, and nothing in `docs/` says so |
| `GET .../Customer` | 503 `{"code":"list_not_served","names":"Customer"}` | What NOT-WIRED says: no list yet |
| `sign_up` with `email` `""` | 422 `guard`, `A customer has an email.` | Yes |
| `sign_up` with no `email`; `owe` with `"lots"`; `owe` with an extra `tip`; `no_such_move` | 400 `bad_input` `it was left out`; 400 `its value is not of the key's type`; 400 `it declares no such key`; 404 `undeclared_action` | Yes, each names the key and what's wrong. `why` still holds Rust's debug text, `InputRefusal { key: "email", reason: Missing }` |
| A move and a read on a record that isn't there | 404 `no_such_record`, `a record that is there would pass` | Yes |
| An agent's move | 403 `not_allowed`, `a person would pass` | Yes: the policy permits people |
| No credential | 401 `no_credential` | Yes |
| `GET /apps/<a>/$metadata` | 200, the five entity types with their fields | Yes |
| `GET /apps/<a>/$openapi` | 404 `undeclared_route` | Not there, and nothing says where an OpenAPI document is |
| `GET /status`, `/status/<a>` as the owner | 403 `not_allowed`, where at 58fe5099 it was 503 | Fair for an owner; still nothing for one to read |
| `GET .../$offered`, `/apps/<a>/$commits` | 503 `not_served_yet`, naming what | What NOT-WIRED says |
| An invoice with `terms` 3000, read 8 s on | `Overdue`, `updated` 3025 ms after `created` | Yes |
| `charge`, the outside call | 200 `recorded`; 8 s on still `Charging`, the gateway heard 0 requests | As at 58fe5099 |
| A second version | 422 `new_version_not_checked_yet` | As at 58fe5099 |
| `GET /status` as the operator | 503 `unavailable` | As at 58fe5099 |
| 40 hires one by one | all 200, 0.13 to 0.51 s, none past 0.6 s | The 2.2 s stalls of finding 62 didn't come in these 40 |

### The fix for finding 65, and again as a user

`told_on_nothing` sends a reply that names claims to the actor (c4647466). `a_first_create_at_ingress_claims_its_value_once`, which sends each ask through the request handler as a production node does, was red on seeds 0 and 1 at b5f76e7c and passed on both at c4647466 and again at b92cda18, with the same traces (`scenarios/kernel/unique-key-claims/RED.md`). `two_creates_of_one_value_make_one_record` passed seeds 0 and 1 at b92cda18 with the traces it had before the fix.

### Again as a user at b92cda18: main with findings 62 and 65 fixed (`runs/r7.txt`, `runs/admit7-b92cda18.txt`)

| Asked | Answer | Fair? |
|---|---|---|
| Start the node, three lives with a `kill -9` between | up on the first try each time, in 1.9 to 2.4 s | Yes: finding 62's fix holds here |
| `Customer('asha')/App.sign_up` with a fresh email | 200 `recorded`, 1.48 s; the read shows her | Yes: finding 65's fix holds |
| The same email under `asha2` | 409 `key_held`, `by: "asha"`: `whose value asha holds; another value of that key would pass` | Yes, and it names who |
| `Part('chain')` with a SKU, `receive` 12; the SKU again under `chain2` | 200, 200; 409 `key_held` `by: "chain"` | Yes |
| `discontinue`, then `receive` | 200; 409 `wrong_status`: `a record in Stocked would pass` | Yes |
| `put_back` on a discontinued part | 200, stock 13 | Yes, as the app says |
| `owe` 300, `close_account`, `settle` 500, `settle` 300, `close_account` | 200; 422 `An account that owes stays open.`; 422 `A customer can't settle more than they owe.`; 200; 200; `$history` shows all four moves | Yes |
| One email under ten ids at once | 1 `recorded`, 9 `key_held`, all in 1.05 s | Yes |
| 30 sign-ups one by one | all 30, 3.0 a second, p50 0.32 s, max 0.59 s | At 58fe5099 it was 1.1 a second with a max of 6.7 s |
| 40 hires one by one | all 200, 0.15 to 1.70 s, none at 2.2 s | |
| After `kill -9` and a start | `asha` `Closed` at position 3; a new sign-up 200 | Yes |
| Admission of `shop-no-rules` | admitted, verdict `1-1-6-0-4.verdict`, in 32.6 s | Three times what it took at 73ee1a47, at about the same load: B-04's budgets moved on main between |
| Admission of `shop`, six rules | refused in 90.8 s: five `proven`, each after a search that ran out at depth 1 or 2; `money_across_jobs_and_invoices rejected-needs-coordination` (cvc5 9167, z3 0) | The five went on to the prover and were proved, which at 73ee1a47 they weren't. The sixth reads a job and an invoice, two actors, and SPEC's S-VERIFY-06 proves only a rule inside one actor or an entity group, so needs-coordination is the typed answer. But SPEC says a refusal carries a suggested fix, here an entity group, and the verdict says none |
| Admission of `shop-one-record-rules`, the shop with only its five rules that each read one record | refused in 85.5 s: all five `proven`, then `the evolution check against stored records: it has not landed, so this step can't run` | Fair and plain: every rule proved, and the step after isn't built, so no app with a rule can be served yet |

## What doesn't exist yet, tried

- **A rule admitted.** None could be then: at b92cda18 the shop's five one-record rules are all proved, and admission stopped at the evolution check, which hadn't landed. Since `df51d385` an app with rules is admitted.
- **A message between records, an outside call.** Each move answers 200 and its follow-on goes nowhere (above).
- **A module.** Refused at parse (above).
