# The first run outside the simulator

A Quint app answering over HTTP on TCP from a running `temper-serve` process, on the pinned temperd runtime, with an S3-compatible bucket and the host's disk, none of it simulated. Bucket, admission and node are separate processes. What follows is what ran, on what, and what did not.

## What ran

| | |
|---|---|
| Commit | `9f228485` on `work/serve`, the tree that landed on main with the four lines below |
| Where | `workspace-temper-v2-3`, a workspace, on 9 November 2026, about 13:30 UTC |
| The node | `target/debug/temper-serve`, one process, `Hosted<PlatformMachine>`, with a `ServedMachine` for an app's actors and the Cedar authorizer on each move and read, on `temperd_runtime::Runtime`: OS threads, SQLite files on disk under `--data`, one node with no Messaging. It links no loader, no skin and no `temper-check`, and holds what the verdict holds, through the IR's one decoder |
| The bucket | SeaweedFS 4.53 `4ab66fb76`, `chrislusf/seaweedfs@sha256:ccad23e18639c8b98cee17e7100b95830a06077b56d8e5b006d6dcf8ec5e94a0`, in docker on loopback: a tool outside the repo, not linked and no dependency. It is not AWS S3 |
| Admission | `target/debug/temper-admission`, its own process, with its pinned tools on `PATH`, writing to the app's own store, named by the app's handle's `app_key_prefix()` (decision 82). The verdict it writes holds the IR's canonical bytes of what the one loader made, and `decide_load` picks that verdict, so a node decodes and serves only what a verdict named |
| The app | `docs/first-run/spec.qnt`: the notes app of `scenarios/read/first-path/world.rs`, with its marked part written by the generator and two more statements, so a person may read a note and only a role closes one. It has no rules and no modules, which was all the install checks admitted that day: its verdict's basis names the steps that had not run. A second app has no verdict at all |
| The caller | `curl`, from `tools/first-run/run.sh`, under ES256 credentials from keys that script makes for that run. No production credential, and no credential or key printed |

The bucket answers what the runtime asks of one, and the node's start probes the same: a write if absent, again, is 412; a write if it matches, under the wrong tag, is 412, and under the right one 200; a missing read is 404.

## What is thin

Each of these works as far as it goes, and none is a stand-in. `docs/NOT-WIRED.md` says who thickens each.

- **One node's answer.** A running node learns an app from what admission wrote for it under `--stores`, with no restart, and `POST /apps/<id>/bundles` answers `"nodes_confirmed":true` once this node has adopted it. That says what this node knows: beyond one node the barrier waits on `cluster-and-barrier`. A new version over a deployed one names the version it replaces in its `parent` file, admission is given that version's files beside it, and its verdict names the version it was compared with; `checks/44-serve-evolves` runs that on a running node, and this run deploys a first version and no second.
- **A bundle's hash is over its spec's text.** The node links no loader and no skin, and decodes the verdict's bytes through the IR's one decoder. But S-EVOLVE-08 wants the lowered IR inside the hash, and what binds the IR here is that it sits inside the verdict that names the hash. Moving it into the hash needs what proposes a bundle to send canonical bytes, since a route can't lower a spec, and `checks/49-bundle-hash` and `checks/44-admission-out-of-serve` hold today's hash.
- **Plain HTTP on loopback.** No TLS: that needs a `uses` line and a linter row only Sesh can approve.
- **One node, and nothing between actors.** No Messaging, so what a handler sends leaves no node, and no follow-on or outside effect runs. So this says nothing of temperd's transport: the failing gRPC tests of `temperd-runtime --test messaging` run a code path this node does not, and no handler here failed to start. Since then a node takes part in Messaging, and a handler's message reaches its receiver: `docs/used-as-a-user/wire-way-in.md` says what ran. An outside effect still runs nowhere.
- **One request handler per cold ask.** A request for an actor with no files lists the bucket through `Node::has_files` and is answered at `intercept` with no claim. A listing has the bucket client's own timeouts, and a node forgets past 65,536 actors it has seen files of, which costs each one listing more.
- **What a node finds as it runs.** It reads and decodes a bundle's verdicts from disk for each activation and each description, with nothing kept between them, and its turn at its apps' pointers runs on one thread on a clock of 50 ms, so a control actor that answers slowly holds up every app's turn on that node.
- **Open files.** A node holds files open for each actor: under a shell's default of 1,024, `temper-v2-wt/temperd-tests`' run saw a running node's store fail at about 75 actors, and at the pin a message then went unanswered for 60 s, undiagnosed. No program of v2's may raise the limit, so `temper-serve` says at start what it has (`node: Max open files ...`), and `tools/first-run/run.sh` asks for all the shell allows. Nothing here ran near it: this run holds five actors.
- **What an operator names.** Each app by its key prefix, bundle's hash and verdicts directory on the command line; the root key and the bucket's keys as files, with nothing rotating them. A request's nonce is a digest of the root key, the node's number, the boot's clock and a count, not a random draw.
- **The app.** No rule was proven in this run. An app with rules is admitted now. Admission's last step, the vacuity and seed checks, runs too, and a verdict names it as not run only when it did not run whole (`crates/temper-check/src/gate.rs`). `docs/used-as-a-user/admit-with-rules.md` took one to a running node by `tools/first-run/with-rules.sh` on 9 November, when that step did not run yet (decision 115).

## A role on a running node

Run by `checks/44-serve-runs` on `workspace-temper-v2-5`, 9 November 2026, about 15:35 UTC, at `9e60c686`, and written as it ran then. Since 11 November the kernel holds no app owners (decision 191 (l)): the same routes take whom the policy of the version the app serves permits (`crates/temper-api/src/kernel_routes.rs`). A person with no grant is refused `close`, which only the role `closer` permits. The app's owner gives that role by `POST /apps/<id>/grants`, naming the person's subject, and the node's request handler, which reads the control actor's log, lets the same person's move through. After `kill -9` a new life reads the same log and lets a second one through. The owner takes the role by `POST /apps/<id>/grants/take`, and the next one is refused. That one node asks the log at boot and on each commit of it that it confirms, with a second's wait in the script between an owner's answer and the next move, and no barrier.

## What the refusals came from

`serve:` lines are the node's own log, in the kernel's words. The agent's move ran on the note's own actor, and that actor said `Refused { reason: PolicyRefused }`: the authorizer (`answers_through(CedarAuthorizers, ...)`, on main), since the app permits `CallerPerson` alone. A read by that agent is refused by the same authenticator's read statements, and no `said` line shows for it since a read's reply is no move's. Another tenant's person is refused by her own tenant's log, which holds no such app, and the platform's credential and no credential by `temper_kernel::caller`, none of which reached the actor or the authorizer.

## Retrying a write

- Every write takes an `Idempotency-Key` header of at most 255 bytes (`IDEMPOTENCY_KEY`). An empty one, two of them and none are each `400 no_idempotency_key`; a longer one is `400 key_past_its_limit`, naming the limit. A key that starts `hook/` is `400 reserved_idempotency_key`: only a hook's move is kept under that prefix (S-DOOR-05).
- The same key with the same request from the same caller is answered with its first receipt, on a platform route (`POST /tenants`, `/tenants/<id>/issuers`, `/apps`, `/apps/<id>/vault/<handle>`) as on a move. The same key with another body, or from another caller who may make that write, is `409 key_conflict`, and nothing is written. A key belongs to the log it reaches: a tenant's for `/apps`, the cluster's for `/tenants`.
- `If-Match` is a record's position, bare (`8`) or quoted (`"8"`). `W/"8"`, or anything else, is `400 malformed_if_match`. A repeat of a committed move gets its first receipt before `If-Match` is read.
- A request pins the bundle it was built for with `x-temper-pinned-version: <hash>`. An empty one is `400 malformed_pin`.

## What did not run

- The whole of `checks/61-no-unrun-code`. `checks/44-serve-runs` runs the production program, and by that check's own method, on this one script alone, 15 functions of `crates/temper-serve/` ran and none did not, and 9 of `crates/temper-io/src/listen.rs` and none. A function counts only if its process ends as a program does, not by `kill -9`, so its last life ends when its bucket goes away and the node stops itself.
- `temper-v2 check` and `plant all` were not run: the background checks run them on main.
- Nothing here ran under a fault: it is one run on one healthy machine, and a `kill -9`. The simulator is where the faults are.
- A run over gRPC between nodes: this is one node. temperd's own gRPC tests (`temperd-runtime --test messaging`) are another agent's, and this says nothing of them.

## The check lines, which Sesh allowed

`temper-serve` could not be written within the rows as they stood. Asked "Allow the 4 check lines that put `temper-serve` on main?", Sesh answered "1 3 4 5 6 - yes" (decision 99).

| File | The line | Why |
|---|---|---|
| `checks/crates.txt` | `crate temper-serve kernel` becomes `crate temper-serve kernel runtime` | What runs a node depends on the pinned runtime |
| `vendor/temperd/determinism/linter/src/structure.rs` | `("temper-serve", KERNEL)` becomes `("temper-serve", SERVE)`, a new row: `NoWorld(&[IO_FAILURE_KIND])`, `ListedReach(&[IO_CRATE, "temperd_runtime::node", "temperd_s3::PlainSettings"])` | `KERNEL` reaches neither the I/O crate, whose `arguments` `SERVE_MAY_NAME` already lets it name, nor the runtime. The row's world stays closed: threads, channels and the clock are in `temperd_runtime::node` |
| `checks/admission-binary/structure.rs` | `SERVE_MAY_NAME` gains `"listen"` | Nothing it names takes a connection |
| `checks/48-scope` | `scope_parser_uses` gains an arm for `crates/temper-serve/src/bin/temper-serve.rs`: its import of `mint_running`, and a call of it | `NodeBundles::hold` takes a handle, the authorizer is the only way to one, and a node's program has to hold a bundle before any actor runs. The name comes from the operator's command line, and no request or record picks it |

And one that is no line: `checks/44-serve-runs` runs the production program on a SeaweedFS bucket, and needs docker and the bucket's image, pinned by its digest, on whichever machine runs it. On the background checks' `workspace-temper-v2`, docker 29.9.2-2 is there and that digest pulls, and `checks/61-no-unrun-code` runs it side by side with the rest. It exits 2 where it can't run.

## What the checks said

By name, with the lines above in. Findings that name no file of this work are listed as what they are, and were not looked into.

| Check | Result |
|---|---|
| `41-crate-graph`, `44-admission-out-of-serve`, `44-listener`, `44-serve-runs`, `48-scope`, `50-ledger` | pass on the tree that landed, `44-serve-runs` and this run at `9f228485` |
| `47-determinism` | `temper-serve` holds no finding under its row, and `determinism: ok`. Its structure lints find `temper-kernel`'s P-256 calls past `KERNEL_THAT_SEALS`, in `presentation.rs` and `lib.rs`, until the keeper's change lands |
| `81-lines-and-packages` | fails on its total alone, as main did before this: past its budget of 185617, and `temper-serve` adds to that. No outside package is unapproved |
| `42-no-escapes`, `43-one-way-out`, `45-app-input`, `46-limits`, `48-typed-ids`, `49-kernel-generic`, `49-one-loader`, `49-one-owner`, `49-policy-sheet`, `49-read-authorization` | not run at this commit. At earlier merges their findings named no file of this work |
| `a_quint_app_answers_its_own_tenant`, `a_stored_bundle_runs_what_the_loader_made`, `an_admitting_verdict_holds_what_a_node_serves` | pass seeds 0, 1 and 2 at `e5fefa62`, under the authorizer. Each of the last two was red first, in `scenarios/kernel/quint-apps/RED.md` |

## Again, by hand

```bash
cargo build -p temper-serve -p temper-admission -p temper-sim
docker run -d --name temper-first-run-s3 --user "$(id -u):$(id -g)" -p 127.0.0.1:18333:8333 \
  -v "$data:/data" -v "$secrets/s3.json:/s3.json:ro" docker.io/chrislusf/seaweedfs:latest \
  server -dir=/data -s3 -s3.config=/s3.json -s3.port=8333 -volume.max=200 -master.volumeSizeLimitMB=128
```

`s3.json` holds a throwaway access key and secret made for the run, as SeaweedFS's identities file has them, and the file passed as `--bucket-keys` the same two on two lines. Then a bucket no earlier run used, since a cluster's log keeps its first platform issuer and each run makes a new one: a later run in the same bucket answers `401 bad_signature`, as it should. Then, on a machine that keeps admission's pinned tools where a workspace does:

```bash
tools/first-run/run.sh <run directory> http://127.0.0.1:18333 <bucket> <file of the bucket's keys>
```

## A deploy on a running node, as it printed

`tools/first-run/run.sh` again, at `e3f1cd30` on `work/deploy-board` (main merged in, so the checker key is the one main fixed), on `workspace-temper-v2-3` on 9 November 2026 at about 18:55 UTC, with the load at 93 on 16 threads. The node was started with `--stores` and no `--app`. Admission wrote its verdict while the node ran, and `POST /apps/<id>/bundles` deployed to that same process with no restart. It answered `"nodes_confirmed":true` once this node had adopted the bundle, and the next move ran under it. Two things after that are not this work. The two `POST /grants` answered 422 `bad_grant`, so `cara` is still refused. And the later life stopped at its start with `S3 startup conditional-write probe failed: Create was told Failed("deadline elapsed")`, which is finding 62 under that load. So this run shows nothing of a restart.

```text
e3f1cd30 Merge branch 'main' of https://github.com/nerdsane/temper-v2 into work/deploy-board
$ temper-serve --listen :40657 --bucket-endpoint http://127.0.0.1:37852 --bucket run --data /tmp/tmp.BjJk3wiFnL/run/data --stores /tmp/tmp.BjJk3wiFnL/run/stores   # pid 3404250
$ curl -X POST http://127.0.0.1:40657/tenants  # as platform
200 {"tenant":"eaca29d548843eae4646f3be4859ff31","log":"teaca29d548843eae4646f3be4859ff31-platform"}
$ curl -X POST http://127.0.0.1:40657/tenants/eaca29d548843eae4646f3be4859ff31/issuers  # as platform
200 {"position":0}
$ curl -X POST http://127.0.0.1:40657/tenants  # as platform
200 {"tenant":"6f575988fc751ff919085bfa62d6c733","log":"t6f575988fc751ff919085bfa62d6c733-platform"}
$ curl -X POST http://127.0.0.1:40657/tenants/6f575988fc751ff919085bfa62d6c733/issuers  # as platform
200 {"position":0}
$ curl -X POST http://127.0.0.1:40657/apps  # as ann
200 {"app":"6f975a03c365100fee98037f396bc42","position":1}
$ curl -X POST http://127.0.0.1:40657/apps  # as ann
200 {"app":"ede208a4adf2cf6fe88350b08f783444","position":3}
$ temper-admission --bundle docs/first-run/spec.qnt --store /tmp/tmp.BjJk3wiFnL/run/stores/teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-
admission: admitted b1a967773897e7a79b12f687858c010240a50e76746ef19a77501ed96ec1066b: /tmp/tmp.BjJk3wiFnL/run/stores/teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-/b1a967773897e7a79b12f687858c010240a50e76746ef19a77501ed96ec1066b/1-1-6-0-3.verdict
exit 0
$ curl -X POST http://127.0.0.1:40657/apps/6f975a03c365100fee98037f396bc42/tdata/Note('first')/App.write  # as ann
422 {"code":"no_bundle"}
$ curl -X POST http://127.0.0.1:40657/apps/6f975a03c365100fee98037f396bc42/bundles  # as ann
200 {"bundle":"b1a967773897e7a79b12f687858c010240a50e76746ef19a77501ed96ec1066b","position":3,"nodes_confirmed":true}
$ curl -X POST http://127.0.0.1:40657/apps/6f975a03c365100fee98037f396bc42/tdata/Note('first')/App.write  # as ann
200 {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Note-first","position":0,"chain_head":"","bundle":"b1a967773897e7a79b12f687858c010240a50e76746ef19a77501ed96ec1066b","mark":"recorded"}
$ curl -X GET http://127.0.0.1:40657/apps/6f975a03c365100fee98037f396bc42/tdata/Note('first')  # as ann
200 {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Note-first","position":0,"chain_head":"d37415c0cd65f60cf1419ee149f168d0b0d7bebcb262e082233ab34961308659","bundle":"b1a967773897e7a79b12f687858c010240a50e76746ef19a77501ed96ec1066b","fields":{"says":"written over real http","phase":"Open","created":1794250579473,"updated":1794250579473}}
$ curl -X GET http://127.0.0.1:40657/apps/6f975a03c365100fee98037f396bc42/$metadata  # as ann
200 <?xml version="1.0" encoding="utf-8"?><edmx:Edmx Version="4.01" xmlns:edmx="http://docs.oasis-open.org/odata/ns/edmx"><edmx:DataServices><Schema Namespace="6f975a03c365100fee98037f396bc42" Alias="App" xmlns="http://docs.oasis-open.org/odata/ns/edm"><EntityType Name="Note"><Key><PropertyRef Name="id"/></Key><Property Name="id" Type="Edm.String" Nullable="false"/><Property Name="phase" Type="Edm.String"/><Property Name="says" Type="Edm.String"/></EntityType><Action Name="write" IsBound="true"><Parameter Name="bindingParameter" Type="App.Note"/><Parameter Name="says" Type="Edm.String"/></Acti
$ curl -X POST http://127.0.0.1:40657/apps/6f975a03c365100fee98037f396bc42/tdata/Note('first')/App.amend  # as agent
403 {"code":"not_allowed","refused_by":{"kind":"no_statement"},"would_pass":{"kind":"callers","who":[{"kind":"caller","name":"person","on_condition":false}]},"how_to_ask":{"kind":"no_decision_helps"},"words":"Refused by the app's policy, where no statement permits it; a person would pass. No decision would change this."}
$ curl -X GET http://127.0.0.1:40657/apps/6f975a03c365100fee98037f396bc42/tdata/Note('first')  # as agent
403 {"code":"not_allowed","refused_by":{"kind":"no_statement"},"would_pass":{"kind":"callers","who":[{"kind":"caller","name":"person","on_condition":false}]},"how_to_ask":{"kind":"no_decision_helps"},"words":"Refused by the app's policy, where no statement permits it; a person would pass. No decision would change this."}
$ curl -X POST http://127.0.0.1:40657/apps/6f975a03c365100fee98037f396bc42/tdata/Note('first')/App.amend  # as bea
404 {"code":"no_such"}
$ curl -X POST http://127.0.0.1:40657/apps/6f975a03c365100fee98037f396bc42/tdata/Note('first')/App.amend  # as platform
403 {"code":"not_allowed"}
$ curl -X POST http://127.0.0.1:40657/apps/6f975a03c365100fee98037f396bc42/tdata/Note('first')/App.amend  # as none
401 {"code":"no_credential"}
$ curl -X GET http://127.0.0.1:40657/apps/6f975a03c365100fee98037f396bc42/tdata/Note('first')  # as ann
200 {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Note-first","position":0,"chain_head":"d37415c0cd65f60cf1419ee149f168d0b0d7bebcb262e082233ab34961308659","bundle":"b1a967773897e7a79b12f687858c010240a50e76746ef19a77501ed96ec1066b","fields":{"says":"written over real http","phase":"Open","created":1794250579473,"updated":1794250579473}}
$ curl -X POST http://127.0.0.1:40657/apps/6f975a03c365100fee98037f396bc42/tdata/Note('second')/App.write  # as ann
200 {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Note-second","position":0,"chain_head":"","bundle":"b1a967773897e7a79b12f687858c010240a50e76746ef19a77501ed96ec1066b","mark":"recorded"}
$ curl -X POST http://127.0.0.1:40657/apps/6f975a03c365100fee98037f396bc42/tdata/Note('second')/App.close  # as cara
403 {"code":"not_allowed","refused_by":{"kind":"no_statement"},"would_pass":{"kind":"callers","who":[{"kind":"role","name":"closer","on_condition":false}]},"how_to_ask":{"kind":"file_decision","post_to":"decisions","body":{"action":"close","record":"second"}},"words":"Refused by the app's policy, where no statement permits it; a holder of the role closer, by a grant would pass. To ask, file a pending decision on a move of close on second."}
$ curl -X POST http://127.0.0.1:40657/apps/6f975a03c365100fee98037f396bc42/grants  # as ann
422 {"code":"bad_grant"}
$ curl -X POST http://127.0.0.1:40657/apps/6f975a03c365100fee98037f396bc42/grants  # as ann
422 {"code":"bad_grant"}
$ curl -X POST http://127.0.0.1:40657/apps/6f975a03c365100fee98037f396bc42/tdata/Note('second')/App.close  # as cara
403 {"code":"not_allowed","refused_by":{"kind":"no_statement"},"would_pass":{"kind":"callers","who":[{"kind":"role","name":"closer","on_condition":false}]},"how_to_ask":{"kind":"file_decision","post_to":"decisions","body":{"action":"close","record":"second"}},"words":"Refused by the app's policy, where no statement permits it; a holder of the role closer, by a grant would pass. To ask, file a pending decision on a move of close on second."}
$ kill -9 3404250
$ temper-serve --listen :40657 --bucket-endpoint http://127.0.0.1:37852 --bucket run --data /tmp/tmp.BjJk3wiFnL/run/data --stores /tmp/tmp.BjJk3wiFnL/run/stores --app teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42- b1a967773897e7a79b12f687858c010240a50e76746ef19a77501ed96ec1066b /tmp/tmp.BjJk3wiFnL/run/stores/teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-/b1a967773897e7a79b12f687858c010240a50e76746ef19a77501ed96ec1066b --app teaca29d548843eae4646f3be4859ff31-aede208a4adf2cf6fe88350b08f783444- b1a967773897e7a79b12f687858c010240a50e76746ef19a77501ed96ec
the node exited
serve: teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Note-first said Refused { reason: PolicyRefused }
serve: POST /apps/6f975a03c365100fee98037f396bc42/tdata/Note('first')/App.amend 403
serve: GET /apps/6f975a03c365100fee98037f396bc42/tdata/Note('first') 403
serve: POST /apps/6f975a03c365100fee98037f396bc42/tdata/Note('first')/App.amend 404
serve: POST /apps/6f975a03c365100fee98037f396bc42/tdata/Note('first')/App.amend 403
serve: POST /apps/6f975a03c365100fee98037f396bc42/tdata/Note('first')/App.amend 401
serve: GET /apps/6f975a03c365100fee98037f396bc42/tdata/Note('first') 200
serve: teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Note-second said Applied { position: 0 }
serve: POST /apps/6f975a03c365100fee98037f396bc42/tdata/Note('second')/App.write 200
serve: teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Note-second said Refused { reason: PolicyRefused }
serve: POST /apps/6f975a03c365100fee98037f396bc42/tdata/Note('second')/App.close 403
serve: POST /apps/6f975a03c365100fee98037f396bc42/grants 422
serve: POST /apps/6f975a03c365100fee98037f396bc42/grants 422
serve: teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Note-second said Refused { reason: PolicyRefused }
serve: POST /apps/6f975a03c365100fee98037f396bc42/tdata/Note('second')/App.close 403
serve: not built by a release, so this is a development build
serve: teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42- serves b1a967773897e7a79b12f687858c010240a50e76746ef19a77501ed96ec1066b, as a verdict holds it
serve: no verdict lets this node load b1a967773897e7a79b12f687858c010240a50e76746ef19a77501ed96ec1066b, so it serves teaca29d548843eae4646f3be4859ff31-aede208a4adf2cf6fe88350b08f783444- nothing
node: Max open files 524288 524288 files
node: stopped: S3 startup conditional-write probe failed: Create was told Failed("deadline elapsed")
```

## The run, as it printed

```text
9f228485 Merge branch 'work/serve-land' into work/serve
run directory /home/user/first-run/run-130725, bucket first-run-130725
make bucket 200
$ temper-serve --listen :18080 --bucket-endpoint http://127.0.0.1:18333 --bucket first-run-130725 --data /home/user/first-run/run-130725/data   # pid 3866541
$ curl -X POST http://127.0.0.1:18080/tenants  # as platform
200 {"tenant":"eaca29d548843eae4646f3be4859ff31","log":"teaca29d548843eae4646f3be4859ff31-platform"}
$ curl -X POST http://127.0.0.1:18080/tenants/eaca29d548843eae4646f3be4859ff31/issuers  # as platform
200 {"position":0}
$ curl -X POST http://127.0.0.1:18080/tenants  # as platform
200 {"tenant":"6f575988fc751ff919085bfa62d6c733","log":"t6f575988fc751ff919085bfa62d6c733-platform"}
$ curl -X POST http://127.0.0.1:18080/tenants/6f575988fc751ff919085bfa62d6c733/issuers  # as platform
200 {"position":0}
$ curl -X POST http://127.0.0.1:18080/apps  # as ann
200 {"app":"6f975a03c365100fee98037f396bc42","position":1}
$ curl -X POST http://127.0.0.1:18080/apps  # as ann
200 {"app":"ede208a4adf2cf6fe88350b08f783444","position":3}
$ temper-admission --bundle docs/first-run/spec.qnt --store /home/user/first-run/run-130725/stores/teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-
admission: admitted b9a553982cc32f81e4b583255ea041100bb02521daf21a1b45dd36a95b7fe3be: /home/user/first-run/run-130725/stores/teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-/b9a553982cc32f81e4b583255ea041100bb02521daf21a1b45dd36a95b7fe3be/1-1-3-0-2.verdict
exit 0
$ kill -9 3866541
$ temper-serve --listen :18080 --bucket-endpoint http://127.0.0.1:18333 --bucket first-run-130725 --data /home/user/first-run/run-130725/data --app teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42- b9a553982cc32f81e4b583255ea041100bb02521daf21a1b45dd36a95b7fe3be /home/user/first-run/run-130725/stores/teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-/b9a553982cc32f81e4b583255ea041100bb02521daf21a1b45dd36a95b7fe3be --app teaca29d548843eae4646f3be4859ff31-aede208a4adf2cf6fe88350b08f783444- b9a553982cc32f81e4b583255ea041100bb02521daf21a1b45dd36a95b7fe3be /home/user/first-run/run-130725/stores/no-verdict-was-written  # pid 3867659
$ curl -X POST http://127.0.0.1:18080/apps/6f975a03c365100fee98037f396bc42/tdata/Note('first')/App.write  # as ann
422 {"code":"no_bundle"}
$ curl -X POST http://127.0.0.1:18080/apps/6f975a03c365100fee98037f396bc42/bundles  # as ann
200 {"bundle":"b9a553982cc32f81e4b583255ea041100bb02521daf21a1b45dd36a95b7fe3be","position":2,"nodes_confirmed":false}
$ curl -X POST http://127.0.0.1:18080/apps/6f975a03c365100fee98037f396bc42/tdata/Note('first')/App.write  # as ann
200 {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Note-first","position":0,"bundle":"b9a553982cc32f81e4b583255ea041100bb02521daf21a1b45dd36a95b7fe3be","mark":"recorded"}
$ curl -X GET http://127.0.0.1:18080/apps/6f975a03c365100fee98037f396bc42/tdata/Note('first')  # as ann
200 {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Note-first","position":0,"bundle":"b9a553982cc32f81e4b583255ea041100bb02521daf21a1b45dd36a95b7fe3be","fields":{"says":"written over real http","phase":"Open","created":1794229652024,"updated":1794229652024}}
$ curl -X GET http://127.0.0.1:18080/apps/6f975a03c365100fee98037f396bc42/$metadata  # as ann
200 <?xml version="1.0" encoding="utf-8"?><edmx:Edmx Version="4.01" xmlns:edmx="http://docs.oasis-open.org/odata/ns/edmx"><edmx:DataServices><Schema Namespace="6f975a03c365100fee98037f396bc42" Alias="App" xmlns="http://docs.oasis-open.org/odata/ns/edm"><EntityType Name="Note"><Key><PropertyRef Name="id"/></Key><Property Name="id" Type="Edm.String" Nullable="false"/><Property Name="phase" Type="Edm.String"/><Property Name="says" Type="Edm.String"/></EntityType><Action Name="write" IsBound="true"><Parameter Name="bindingParameter" Type="App.Note"/><Parameter Name="says" Type="Edm.String"/></Action><Action Name="amend" IsBound="true"><Parameter Name="bindingParameter" Type="App.Note"/><Parameter Name="says" Type="Edm.String"/></Action><Action Name="close" IsBound="true"><Parameter Name="bindingParameter" Type="App.Note"/></Action><EntityContainer Name="Container"><EntitySet Name="Note" EntityType="App.Note"/></EntityContainer></Schema></edmx:DataServices></edmx:Edmx>
$ curl -X POST http://127.0.0.1:18080/apps/6f975a03c365100fee98037f396bc42/tdata/Note('first')/App.amend  # as agent
403 {"code":"not_allowed","refused_by":{"kind":"no_statement"},"would_pass":{"kind":"callers","who":[{"kind":"caller","name":"person","on_condition":false}]},"how_to_ask":{"kind":"no_decision_helps"},"words":"Refused by the app's policy, where no statement permits it; a person would pass. No decision would change this."}
$ curl -X GET http://127.0.0.1:18080/apps/6f975a03c365100fee98037f396bc42/tdata/Note('first')  # as agent
403 {"code":"not_allowed","refused_by":{"kind":"no_statement"},"would_pass":{"kind":"callers","who":[{"kind":"caller","name":"person","on_condition":false}]},"how_to_ask":{"kind":"no_decision_helps"},"words":"Refused by the app's policy, where no statement permits it; a person would pass. No decision would change this."}
$ curl -X POST http://127.0.0.1:18080/apps/6f975a03c365100fee98037f396bc42/tdata/Note('first')/App.amend  # as bea
404 {"code":"no_such"}
$ curl -X POST http://127.0.0.1:18080/apps/6f975a03c365100fee98037f396bc42/tdata/Note('first')/App.amend  # as platform
403 {"code":"not_allowed"}
$ curl -X POST http://127.0.0.1:18080/apps/6f975a03c365100fee98037f396bc42/tdata/Note('first')/App.amend  # as none
401 {"code":"no_credential"}
$ curl -X GET http://127.0.0.1:18080/apps/6f975a03c365100fee98037f396bc42/tdata/Note('first')  # as ann
200 {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Note-first","position":0,"bundle":"b9a553982cc32f81e4b583255ea041100bb02521daf21a1b45dd36a95b7fe3be","fields":{"says":"written over real http","phase":"Open","created":1794229652024,"updated":1794229652024}}
$ kill -9 3867659
$ temper-serve --listen :18080 --bucket-endpoint http://127.0.0.1:18333 --bucket first-run-130725 --data /home/user/first-run/run-130725/data --app teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42- b9a553982cc32f81e4b583255ea041100bb02521daf21a1b45dd36a95b7fe3be /home/user/first-run/run-130725/stores/teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-/b9a553982cc32f81e4b583255ea041100bb02521daf21a1b45dd36a95b7fe3be --app teaca29d548843eae4646f3be4859ff31-aede208a4adf2cf6fe88350b08f783444- b9a553982cc32f81e4b583255ea041100bb02521daf21a1b45dd36a95b7fe3be /home/user/first-run/run-130725/stores/no-verdict-was-written  # pid 3868415
$ curl -X GET http://127.0.0.1:18080/apps/6f975a03c365100fee98037f396bc42/tdata/Note('first')  # as ann
200 {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Note-first","position":0,"bundle":"b9a553982cc32f81e4b583255ea041100bb02521daf21a1b45dd36a95b7fe3be","fields":{"says":"written over real http","phase":"Open","created":1794229652024,"updated":1794229652024}}
$ curl -X POST http://127.0.0.1:18080/apps/6f975a03c365100fee98037f396bc42/tdata/Note('first')/App.amend  # as ann
200 {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Note-first","position":1,"bundle":"b9a553982cc32f81e4b583255ea041100bb02521daf21a1b45dd36a95b7fe3be","mark":"recorded"}
$ curl -X GET http://127.0.0.1:18080/apps/6f975a03c365100fee98037f396bc42/tdata/Note('first')  # as ann
200 {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Note-first","position":1,"bundle":"b9a553982cc32f81e4b583255ea041100bb02521daf21a1b45dd36a95b7fe3be","fields":{"says":"amended by a later life","phase":"Open","created":1794229652024,"updated":1794229654101}}
$ curl -X POST http://127.0.0.1:18080/apps/ede208a4adf2cf6fe88350b08f783444/bundles  # as ann
503 {"code":"admission_unknown"}
$ curl -X POST http://127.0.0.1:18080/apps/ede208a4adf2cf6fe88350b08f783444/tdata/Note('first')/App.write  # as ann
422 {"code":"no_bundle"}
$ kill -9 3868415
script exit 0
---- node log
node: Max open files 524288 524288 files
serve: listening on :18080
serve: POST /tenants 200
serve: POST /tenants/eaca29d548843eae4646f3be4859ff31/issuers 200
serve: POST /tenants 200
serve: POST /tenants/6f575988fc751ff919085bfa62d6c733/issuers 200
serve: POST /apps 200
serve: POST /apps 200
serve: teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42- serves b9a553982cc32f81e4b583255ea041100bb02521daf21a1b45dd36a95b7fe3be, as a verdict holds it
serve: no verdict lets this node load b9a553982cc32f81e4b583255ea041100bb02521daf21a1b45dd36a95b7fe3be, so it serves teaca29d548843eae4646f3be4859ff31-aede208a4adf2cf6fe88350b08f783444- nothing
node: Max open files 524288 524288 files
serve: listening on :18080
serve: POST /apps/6f975a03c365100fee98037f396bc42/tdata/Note('first')/App.write 422
serve: POST /apps/6f975a03c365100fee98037f396bc42/bundles 200
serve: teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Note-first said Applied { position: 0 }
serve: POST /apps/6f975a03c365100fee98037f396bc42/tdata/Note('first')/App.write 200
serve: GET /apps/6f975a03c365100fee98037f396bc42/tdata/Note('first') 200
serve: GET /apps/6f975a03c365100fee98037f396bc42/$metadata 200
serve: teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Note-first said Refused { reason: PolicyRefused }
serve: POST /apps/6f975a03c365100fee98037f396bc42/tdata/Note('first')/App.amend 403
serve: GET /apps/6f975a03c365100fee98037f396bc42/tdata/Note('first') 403
serve: POST /apps/6f975a03c365100fee98037f396bc42/tdata/Note('first')/App.amend 404
serve: POST /apps/6f975a03c365100fee98037f396bc42/tdata/Note('first')/App.amend 403
serve: POST /apps/6f975a03c365100fee98037f396bc42/tdata/Note('first')/App.amend 401
serve: GET /apps/6f975a03c365100fee98037f396bc42/tdata/Note('first') 200
serve: teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42- serves b9a553982cc32f81e4b583255ea041100bb02521daf21a1b45dd36a95b7fe3be, as a verdict holds it
serve: no verdict lets this node load b9a553982cc32f81e4b583255ea041100bb02521daf21a1b45dd36a95b7fe3be, so it serves teaca29d548843eae4646f3be4859ff31-aede208a4adf2cf6fe88350b08f783444- nothing
node: Max open files 524288 524288 files
serve: listening on :18080
serve: GET /apps/6f975a03c365100fee98037f396bc42/tdata/Note('first') 200
serve: teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Note-first said Applied { position: 1 }
serve: POST /apps/6f975a03c365100fee98037f396bc42/tdata/Note('first')/App.amend 200
serve: GET /apps/6f975a03c365100fee98037f396bc42/tdata/Note('first') 200
serve: POST /apps/ede208a4adf2cf6fe88350b08f783444/bundles 503
serve: POST /apps/ede208a4adf2cf6fe88350b08f783444/tdata/Note('first')/App.write 422
---- the bucket
      1 actors/cluster-platform
      6 actors/cluster-platform/e1
      1 actors/cluster-platform/e2
      1 actors/cluster-platform/e3
      2 actors/t…-platform
      7 actors/t…-platform/e1
      2 actors/t…-platform/e2
      1 actors/t…-platform/e3
      1 actors/t…-…-Note-first
      2 actors/t…-…-Note-first/e1
      2 actors/t…-…-Note-first/e2
      2 actors/t…-…-control
      6 actors/t…-…-control/e1
      1 actors/t…-…-control/e2
      1 nodes
      3 probes/1
      1 wake
---- the disk
400K	/home/user/first-run/run-130725/data
actors
```
