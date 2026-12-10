# wire-node-a: what a caller hears of a call the store could not take, and admission of a personal value by an undeclared authorizer

Recorded on 9 November 2026, at the commits named below. "Today" and "now" here mean then, and main has moved since: see `README.md` in this folder.

One agent, using Temper from outside as an author and a person would. Everything below is the built `temper-admission` and HTTP over TCP from `curl`, a separate process, to a running `temper-serve` on a SeaweedFS bucket in docker (`chrislusf/seaweedfs@sha256:ccad23e1...`, as `checks/44-serve-runs` pins it) and the host's disk, on `workspace-temper-v2-7`, whose load stayed between 85 and 140 on 16 threads. What ran is `docs/used-as-a-user/wire-node-a.sh`, and its app `docs/used-as-a-user/wire-node-a.qnt`, an invented members app whose `tell` hands a member's email to an egress called `mailer`. The notes app is `docs/first-run/spec.qnt`. Keys were made for each run, in files, and none was printed.

The answers below are from the run on `389344a9`, about 21:00 UTC on 9 November 2026. This push holds that code merged with main once more, on which the build and both scenarios ran again (`4fa38d6e`, below); the run as a user did not.

## Admission: a member's email by an authorizer not declared to carry it (S-LOG-08)

An author's tool writes the marked part with its generator before a bundle is proposed. `temper-bundle` isn't on main, so this used the authoring pilot's, `checks/authoring-pilot/fill.rs`, built against the checkout's own build.

| Tried | Answer |
|---|---|
| `temper-admission` on the app as written, with its marked part empty (run on `27aa5363`) | `refused ...: Spec(Refusal { location: Location { line: 32, column: 3 }, reason: GeneratedPartDiffers, naming: Some(Name("member_record")) })`, both ways round: an author can't reach the authorizer check without the generator |
| `fill`, then `temper-admission`, with `mailer`'s `may_carry_personal_data: false` | `refused a3b4751c...: parse and type-check into canonical IR: Checks(LoaderRefusal { kind: Egress, within: Name("mailer"), problem: PersonalValueToUndeclaredDestination { action: Name("tell"), field: Name("email") } })`, exit 1, and the verdict file it names |
| The same with `may_carry_personal_data: true` | `admitted 44608563...`, exit 0, and the loader read `moves=2 moves_with_modules=0 rules=0` |

So the only difference between the two apps is what the authorizer is declared to carry, and the refusal names the move, the field and the authorizer.

## What a caller hears of a call the store could not take (S-COMMIT-02)

The notes app, admitted, served, and a person `ann` writing to it.

| Tried | Answer |
|---|---|
| The directory where the node keeps its actors made unwritable (`chmod a-w`), then a first move on a new note | `503 {"code":"unknown"}`. The node's log: `node: the store gave up on ...-Note-on-a-closed-disk: Permission denied (os error 13)`, 270 times |
| Made writable again, the same request under the same key | `200 {..."position":0,...,"mark":"recorded"}`, and a read gives what it wrote |
| `kill -9`, the note `refused-first`'s own directory made unwritable (`chmod -R a-w`), a new life, then `amend` | `503 {"code":"unknown"}`, with `the store gave up` 261 times |
| Made writable again, the same request under the same key | `200 {..."position":1,...,"mark":"replayed"}`: the first try had committed after all, once its store let it, and the repeat got its receipt |

`unknown` was the right answer to both: the runtime ended each ask as one that may have run, and one of the two did. A `failed` answer, with `"failed"` naming its code and `"words"` that code's sentence, needs the runtime to say a handler failed or never ran, and no failure a person could make here got that from it. So the `failed` arm was seen only in the simulator, in `a_failed_commit_says_what_failed`. On `62aeb409` the run was the same, except that there the first note's repeat was `replayed` too.

## Policy-first's request handler, as the bucket shows it

This is policy-first's, here only to look at what the bucket holds after it.

| Tried | Answer |
|---|---|
| Objects in the bucket under `Note-refused-first` | 0 |
| An agent's first move on it, which no statement permits | `403 {"code":"not_allowed","refused_by":{"kind":"no_statement"},...}` |
| Objects in the bucket under it after | 0 |
| `ann`'s first move on it, then a read | `200 ... "mark":"recorded"`, then its fields; 3 objects in the bucket |

## What ran, on what, and what didn't

- DST, through `temper-v2 dst --seeds 3 --twice` on `389344a9` and again on `4fa38d6e`, whose code this push holds: `a_failed_commit_says_what_failed` and `a_personal_value_leaves_only_by_a_declared_destination`, seeds 0 to 2, each twice, all passing. Their reds are at `1c4b05f6` and `9e9a5beb`, seeds 0 to 2 each.
- `cargo build --workspace` and `cargo fmt --all --check` on `389344a9`, and the build again on `4fa38d6e`: clean. `cargo clippy` with every warning an error on `temper-api`, `temper-check`, `temper-serve` and `temper-kernel`, all targets, with only `manual_is_multiple_of` allowed, since `temper-egress` stops it there: clean.
- The first try of this run, on `27aa5363`, stopped at admission (`the proof checker is not the one this release's key names`, finding 64) and at the node's start (`S3 startup conditional-write probe failed`, finding 62). Both were fixed on main before the runs above.
- Not run: `checks/49-ir-vocabulary`, `checks/20-lint` and `checks/44-serve-runs` on the pushed commit. On `27aa5363`, `49-policy-sheet` and `49-quint-skin` passed; `49-ir-vocabulary` failed on lines in `explore_app.rs`, `loader_checks.rs` and `temper-ir/src/json.rs` that are not this push's, and is red in main's checks too; `20-lint` stopped at `temper-egress`'s `manual_is_multiple_of`, red in main's checks too; and `44-serve-runs` failed as the first try did.
- A retry once every simulated disk had room again never went through: DST-FINDINGS 96. Nothing above is that case.
