# Built and not on a production path

Sesh, 8 November: "dont keep stuff build but not wired, keep moving". This lists what `main` holds and no production path calls. Keep it true: a piece leaves the moment it is wired, in the same push.

**How it was found.** From rustc's MIR (`RUSTFLAGS=--emit=mir cargo check --workspace`), walking what each function body names from these roots: `main` of `temper-admission`, and what a node runs, `temper_host::Hosted` over the two real machines, `MoveMachine` and `PlatformMachine`. `temper-v2` links none of these crates. `temper-sim` and `temper-scenarios` are the harness, and only `checks/43-small-checker` runs `proof-gate`, so none of them counts as a path. A trait call with an unknown type reaches every impl, and an outside trait's impl (`Display`, `From`) counts as reached once its type is named, so this errs towards calling a thing wired. At `10ca8717`, 200 public functions were reached from no root, after striking the one that a `const` evaluates at build time, `DepthLeft::whole`, which MIR no longer shows as a call. The rows below group them with `promises/held.txt` and what the checks print as not yet.

**Route** says whether the unit that owns the caller is on the route to `first-path`, in the build's dependency order.

## The way in and the node

`temper-serve` (`crates/temper-serve`) joins `temper_api`, `temper_io::listen`, `temper_host::Hosted`, `ServedMachine`, `NodeBundles`, `decide_load` and the pinned runtime in one real process. `docs/FIRST-RUN.md` says what ran. What is thin in it:

| What | Where it stands | Unit |
|---|---|---|
| A node serves the bundle it was started with, one per app, named on its command line by its key prefix and hash. So a new app's first move waits on that node starting again, and no deploy reaches a running node | `bundles_of`, `Actor::Given` | deploy-one-node, once Sesh rules on `ctx.board()` |
| The node holds what the verdict that lets it load holds, through the IR's one decoder, and links no loader. The hash that verdict names is still over the spec's text, and the IR is bound by sitting inside it (S-EVOLVE-08) | `stored_bundle` | api-and-install |
| A node holds files open for each actor, and no program of v2's may raise its limit, so `temper-serve` only says at start what it has | `temperd_runtime::node::say_open_files` | start-path |
| Plain HTTP on a loopback name. No TLS, for the reason below | `run` | Sesh's words, then start-path |
| One node and no Messaging: what a handler sends leaves no node (`Event::Deliver` is dropped), and no node-local work runs, so no follow-on and no outside effect is carried out | `temperd_runtime::node::hear_events` | messages-between-actors, outside-effects |
| The door is not asked (`temper_host::door::at_the_door`), since nothing lists a bucket for it: a request for an actor with no files claims it, a read of no record included | `Shell::answer` | start-path |
| Only a first start's asks reach `NodeStarts`: how each actor's start ended goes to standard error, and no status route says it | `temperd_runtime::node::hear_events`, `first_start` | start-path |
| A request's nonce is a digest of the root key, the boot's clock and a count, as the crate has no random source of its own: a clock set back to the same millisecond could repeat one | `Shell::nonce` | start-path |
| The root key and the bucket's keys are files the operator names, and nothing rotates them | `run` | log-schema-and-key-table |
| What it says goes to standard output as plain lines, each request's path among them, and not through the typed views | `Shell::answer`, `tell_a_moves_end` | telemetry |
| What runs it: `checks/44-serve-runs`, the real program on a real bucket in docker, so what runs that check needs docker and the bucket's image | `checks/44-serve-runs` | start-path |

## What is thin on the first routes

| What | Where it stands | Unit |
|---|---|---|
| An app's generated API needs its IR, which a route has only from what its program hands `Api::hold`. `temper-serve` hands it what the verdict holds, through the same decoder, and an app under any other bundle has no `$metadata`, OpenAPI document, client or sheet, each answering `description_not_held` | `Api::hold`, `bundles_of` | api-and-install |
| A list's route reads its options and holds them to the IR, and then answers `list_not_served`, since no index actor exists. No cursor has been issued, so every `$skiptoken` is `invalid_cursor`. `$expand` on one record is held to the IR the same way, and then `not_served_yet` | `ListAsk`, `list_answer`, `read_refused_by_version` | lists-and-offered-moves |
| The subset's other routes answer `not_served_yet`, naming what: `$offered` (lists-and-offered-moves), `$events` (streams), `$value` both ways (files), `$commits` (S-LOG-07's chain, which is not on main). The names `$history` and `$offered` are this unit's, until the parity replay shows the site's own | `route.rs`, `under_a_record` | as named |
| A caller's budget on a proposal, `Admitting::wait_ms`, and `Api::waited_out`: only scenarios keep to it. A shell has to wait that long for the gate and answer with `waited_out`, and still bring the verdict to `Api::admitted`. `temper-serve` reads the verdict at once | `Api::waited_out` | start-path |
| Who reads an app's description: any verified caller of the app's tenant, since a read statement can't name it yet. A published action's shape stays inside the tenant too, and S-TENANT-02 says who else may read it | `heard_app_to_serve`, `Authority::sheet_for` | policy grants, messages-between-apps |
| A proposal's route ends in the gate only where a verdict is already written: `temper-serve` can't write where admission would pick a bundle up (`SERVE_MAY_NAME` reads only) and C-15 keeps it from running admission, so on a real node a bundle no one admitted beforehand answers `admission_unknown`. It waits on a line of `checks/admission-binary/structure.rs`, or on a program outside serve that holds the proposal's bytes | `Turn::Admit`, `verdict_for` | Sesh's words, then start-path |
| Admission's one kernel call for stored state (S-VERIFY-01), which returns counts, types and positions, doesn't exist: a count by type needs the index actor, and only the evolution check reads it. Nothing proposed over stored records gets that far: `new_version_not_checked_yet` answers first | `heard_pointer_of_proposal` | evolution-check |
| An input typed `User` holds the opaque id its caller wrote, as the one table of forms says. S-AUTH-01's default also lets a caller give a person's subject there, for the door to turn into the id, and nothing does: the route holds no types, the machine holds no identity key, and a subject sent there is stored as an id | `read_by_its_schema` | caller-identity |
| A move is not asked of `CallerDoor::move_from`, so the door holds no permit for its kind; the machine's own door decides it | `crates/temper-api/src/lib.rs`, `heard_pointer_of_move` | authorized-door |
| A claim is the pair's commit in the cluster's log and no more: no slot or attempt in its id, and nothing releases one whose binding can't commit. A tenant bound by its first door keeps the pair if it asks again under another key | `crates/temper-kernel/src/platform.rs`, `claim_pair` | unique-key-claims |
| A platform log compares a key with its action and principal, not its params, so the API puts the body in the key: another body under one key is another move, not a typed conflict | `platform_key`, `PlatformMachine::handle` | idempotent-retries |
| A bundle with a rule is refused once its rules have their verdicts, since `checks/44-admission-no-modes` holds that no run admits while its record names a step not run. A bundle with no rule and no module is admitted with its basis naming what has not run | `crates/temper-admission/src/gate.rs`, `NEXT_STEP_MISSING` | Sesh's ruling, then vacuity |
| A new version over a deployed one is refused at the route, `new_version_not_checked_yet`, stored records or none | `heard_pointer_of_proposal` | evolution-check |
| A deploy moves the pointer in the control log, and no running node follows it. An app's bundle has to be known when its node starts. So a route's answer is the admitted hash and the position the control log gave, with `nodes_confirmed` false: `ControlRequest::AnswerOf` says `Waiting` of every deploy, and `Answered` is the arm that takes `true` when it can come. This waits on Sesh's ruling on `ctx.board()`, and the code is on `work/deploy-swap` | `heard_deploy_answer` | deploy-one-node |
| Who may propose is the installing owner and an agent for them under a managing binding: the owners in the control actor's grants, and a caller the served policy permits, have no read here | `Asked::owner_of`, `read_app_to_change` | policy grants |
| An identity record comes with a person's first app, and not with a first move on an app another made | `heard_app` | caller-identity |
| TLS: `temper_io::listen` hands over a socket under its deadlines and caps, and nothing wraps it yet. It can't be in the I/O crate, since admission links that and `checks/44-admission-no-modes` holds what admission links. It waits on a `uses` line in `checks/crates.txt` and a row of the linter's `structure.rs` for the crate that holds it, and on `SERVE_MAY_NAME` in `checks/admission-binary/structure.rs` if that crate is `temper-serve` | no program yet | Sesh's words, then start-path |

## On a node

| Piece | What it is | What should call it | Unit | Route |
|---|---|---|---|---|
| `temperd_runtime::Runtime::start_with_given_and_messaging` | A real node with Messaging whose actors start with what its program gives. Only `vendor/temperd/crates/runtime/tests/node_start.rs` calls it. `start_with_messaging` no longer compiles for an actor given anything, so a program can't drop what it was given | a node's `main`, once it has Messaging | messages-between-actors | yes |
| `ServedMachine`, `NodeBundles`, `HeldBundle`, `ActorMachine::serves`, `Runtime::start_with` | How a node serves what the one loader returned: `Hosted<PlatformMachine>` is the one machine for every actor it holds, a platform log's and a control actor's among them, with nothing made per app. It is thin: a node serves what its program was started with, one bundle per app, with no swap and no pointer, it takes the `App` itself, not stored bytes through the IR's one decoder, and the door has no bundle, so a request for an actor with no files claims it. Only the simulator starts a node with a bundle | a node's `main`, then the deploy move once the pointer names a bundle | deploy-one-node | yes |
| `NodeBundles::hold_stored`, `HeldBundle::of_stored`, `Options::stored_apps`, `VerdictRecord::stored`, `MoveTable::bundle_of` | What a node's program finds of an app, as bytes, and how those are read (S-TENANT-05, S-EVOLVE-08): the verdict that lets a bundle load holds the IR's canonical bytes of what the one loader made, and `read_stored` reads them through the one decoder. Bytes that don't read fail that app's actors alone. The simulator holds a bundle this way, and `crates/temper-serve`. The hash a verdict names is still over the spec's text | a node's `main` | start-path | yes |
| `Expr::CronNext`, `ValueSide::cron_next` | A cron's next time (S-WORK-10). Over values it stops with `NoCronFunction`, so a move that writes one is refused. `checks/49-quint-walks-the-step` counts those moves apart | the function S-WORK-10 asks for, over pinned time-zone rules | cron | no |
| `temper_kernel::start::NodeStarts`, `status_of`, `app_status_of`, `temper_host::door::at_the_door`, `temperd_runtime::Event::StartEnded`, `Event::StoreFailed` | One start path (S-CLUSTER-02, S-CLUSTER-03): how each start on a node ended, what the node asks the cluster's log when it boots, and what its door answers with no claim, asked of the machine of the actor's own scope under the bundle its node holds of that app. The simulator drives them as a node's shell would, and its listing reads the bucket with no step of its own and fails only when a scenario says so. `temper-serve` asks the cluster's log at boot and holds no door yet, so there a request for an actor with no files claims it. `at_the_door` takes a scope someone minted, since `checks/48-scope` keeps `mint_running` out of `temper-host` but for its one call, and that program's arm of that check, one of the lines waiting on Sesh, is where its door gets one. A store's failure is told apart by the words the file system and SQLite use, by what the runtime says of a stored file that does not read, and by what it says of a hook that panicked, none of them a type yet, and a node loads an app's bundle once per actor's start, where B-06's Why asks for once per app and `checks/48-scope` refuses an `Arc` over a table. A machine that wraps another, as `PlatformMachine` does a `ServedMachine` and that a `MoveMachine`, hands on `recovered`, `read_at_start` and `told_on_nothing` | `temper-serve`: its event loop, its status route and its door, listing through the bucket | start-path | yes |
| `temper_api::Api::reported`, `Api::changed`, `Asking::of_the_node`, `Asking::moved_by`, `temper_kernel::status`, `NodeStarts::actor_reports` | The platform's typed status (S-CLUSTER-07): `GET /status` and `GET /status/<app>`, and a wait with `?after=<version>`. Only the simulator's shell answers its two asks of the node, with what each `NodeView` says. A real node has no way yet to say what it holds: the runtime keeps its slots inside its core thread and gives no event when an actor unloads, and a node has no commit or durability setting, as it has no command line for them. So it needs: a pinned-runtime call for what `Execution::view` and `earliest_known_ms` say, an unload event beside `Event::StartEnded`, `Config::tell_commits` to wake a wait, `--kernel-commit` and the bucket's reach as settings, since no kernel crate reads a variable while compiling and none has a build script, and asking other nodes over the transport, which that one-node program has none of | `temper-serve` | start-path | yes |
| An asleep app's next due time | `AppReading::next_due_ms` is the earliest of what a node has loaded, so an app with no actor loaded reads null whether or not a timer waits. The entry reads it from the index, one row per record with its next due time, which is not built | the index actor (S-READ-04) | none named here; S-READ-04's | no |
| A node's kernel commit in its telemetry | S-CLUSTER-07 says a node's telemetry carries its commit as its status does. No node sends telemetry yet | the telemetry writer's caller in `temper-serve` | observability | no |
| `TransitionTable::new`, `generate_checks`, `GeneratedCheck`, `MoveMachine::new`, `MachineFrom`, `MoveTable` | A machine from an app's table. Only scenarios make one | what serves an admitted bundle on a node | deploy-one-node | yes |
| `CallerDoor`, `Arrival`, `Verification`, `VerifiedCaller`, `identity_ask`, `subject_in`, `move_from` | Who is calling: a request's credential checked against the platform logs, what makes its identity record, what that record opens to, and the move it makes. `temper_api`'s routes go through it, and no program runs that yet. Only scenarios ask `move_from` | a node's `main`; `move_from` the action routes | start-path, authorized-door | yes |
| `ControlRequest`, `ControlReply`, `pointer_moves`, `HeldBundle::also_compiled` | An app's control actor, which `ServedMachine` runs: a proposal, its admission's end, a deploy, a conflict and the pointer. A deploy of a bundle the node was not started with compiled is refused, since a node's bundles are what it was started with. `temper_api`'s bundle route asks it, and no program runs that yet | a node's `main` | start-path | yes |
| `write_outcome`, `read_outcome`, `CallEnded`, `MoveReply::from_bytes`, `MoveReply::reflecting`, `FailureCode::sentence` | What a caller hears of a call. Only `temper_sim::Event` reads one, which also holds the only mapping of the runtime's `SendError` to `CallEnded`. Moving that mapping to `temper-host/src/confirm.rs` was tried on a commit not on main, and `checks/47-determinism` refuses it: the linter's `HOST` row reaches neither `temperd_messaging::SendError` nor `NeverRan`, and changing that row needs Sesh's words, so it goes with its caller | the action routes and the read door, by way of `temper-host/src/confirm.rs` | first-path, read-door | yes |
| `temper_policy::machine_for`, `CedarDoor::new`, `MoveMachine::under_policy`, `MoveTable::policy`, `Authority::of` | A machine made with its own door and grants (S-POLICY-02, S-AUTH-05, S-AUTH-11). `temper_host::Hosted` now hands every machine `CedarDoors`, with no grants, since nothing reads them from a control actor's log yet, so on a node a statement on a group, a role or the owners decides as if no one were in it. Only scenarios and checks make one with grants | what serves an admitted bundle on a node, with the grants its control actor's log holds | deploy-one-node | yes |
| The door following a deploy | `MoveMachine` asks the door it was first handed, and no node takes up a move of the pointer yet (`work/deploy-swap`, in the row on a node's pointer below). Whatever swaps the table must swap the door with it, or the old bundle's forbid decides on (S-POLICY-01, L2-112). `a_new_version_replaces_the_policy_whole` is its scenario, not written yet, since a node holds only the name of any bundle but its first (`HeldBundle::also_compiled`), and it can't pass until a node takes up the pointer. `another_apps_statements_decide_nothing` holds two apps to their own statements with neither deploying | what swaps a machine's table when the pointer moves | deploy-one-node, then authorized-door | yes |
| A first move at a node's door | `temper_host::door::at_the_door` has no handle to make a policy door from, since `checks/48-scope` holds `mint_running` to its one call. So `MoveMachine::told_on_nothing` answers what the step refuses and sends what the step lets through to the actor, which asks the door there. A first move the policy refuses claims its actor and writes no record of the app | the door, once it can name the app of what it is asked | first-path | yes |
| An app's own budget for a policy evaluation | `CedarDoors` gives every app the ceiling, `POLICY_WORK`, since no IR form declares less | what serves an admitted bundle | none names it; the nearest is deploy-one-node | yes |
| `Authorized<Op>` for a conversion and for an approver's answer | S-AUTH-04 takes a conversion's value from the version it converts to and an approver's from its envelope. Only `WriteRecord` exists, since neither move does | the conversion move, the commit of an approver's answer | S-EVOLVE-03's and S-POLICY-10's units | no |
| `PolicyDoor::decide` | One answer with no value, which only `checks/49-policy-typed` asks: a move goes through `PolicyDoor::authorize` | nothing on a path needs it; that check reads it | none | no |
| `PolicyDoor::part_readable`, `PartRequest::for_part` | What the door says of a read of a part of the app. Only `checks/49-policy-typed` asks | what reads a part of the app | authorized-door | yes |
| A flow of a personal value into a door not declared to carry it | `personal_flows` finds it and the policy sheet shows it, with that door marked as not declared for it. Nothing refuses it yet, as S-LOG-08 asks | the loader's checks | erasure | no |
| What the policy sheet says of a rule that holds only while no message is in flight | S-VERIFY-03's default says the sheet says so. No rule form can say that yet, and the sheet gains the words with the form | the rule form | none names it | no |
| A journal-only send's run on the policy sheet | `RefusedSend::journal_only` says what the sheet should show of a refused send, and only the explorer's own fixtures set it: the IR has no such mark, and an app's search sets none. The sheet gains it with the mark | the mark and the app's search | none names it; the nearest is messages-between-actors | yes |
| `OffPathFindings`, with anything in it | What a guided search and mutation testing off the admission path found (S-VERIFY-04, S-VERIFY-10). Neither exists, so every sheet says each has not run, and nothing renders a sheet again after admission | those two checks | none names them | no |
| Grants' generated set | S-POLICY-02's default: grants get a generated set with the same reads and paging as any other. Not built: the door decides a statement on grants, and `crates/temper-api`, which would generate the set, is only a line in `checks/crates.txt` | the API generator | none names it; the nearest is authorized-door | no |
| `created_id` | The id a create with none gets. Only scenarios call it, since the action route takes every id from its path | a route that takes a create with no id | first-path | yes |
| `Asking::wait_ms` | How long the action route's claims task waits before an ask. No program runs `Api` yet, and `scenarios/read/first-path/world.rs` asks at once, which only spends the task's attempts sooner, where `scenarios/read/real-app-inputs/world.rs` waits | what joins `Api` to the listener | deploy-one-node, first-path | yes |
| `field_to_json` | A field's kept text form on the way out (S-IR-06). Only checks and scenarios use it: a read's answer goes by `to_json`, which knows no kept text form, so such a field reads back as a number, where a move takes only its digits | the read route | read-door | yes |
| `temper_wasm::ModuleHost`, `LoadedModule`, `DeadlineClock`, `DeclaredInputs`, `Given`, `InputRefused`, `CallLimits` | The module host: a call in a fresh instance, inside its limits, from what its contract declares (S-MODULE-04, S-MODULE-05, S-MODULE-09). Only `checks/49-module-host` and `checks/49-module-inputs` call. `FailedCall` and `InputRefused` are recorded by no one yet, a call's `instructions` are charged to no budget, a calling module's most calls are enforced by no runner, its debug messages reach no telemetry, and no node ticks its deadline. A node can't link this as it stands: `temper-serve` may not link `cranelift-codegen`, and the one way to run a precompiled module, `Component::deserialize`, is `unsafe`, which a kernel crate forbids. That needs a ruling | what delivers `Planned::ModuleCall`, a calling module's runner, the follow-on budget, `temper-serve/src/telemetry.rs`, a node's `main` | S-MODULE-06's and S-MODULE-11's units, typed-refusals, telemetry, start-path | no |
| `ModuleHost::read`, `imports::allowed` | Admission's refusal of a module's imports (S-MODULE-01). Only `checks/49-module-imports` asks: the gate has no module step, and refuses a bundle that names a module before it gets there. The fixtures are in WebAssembly's text form until modules build from Rust | the gate's step for the modules a spec names, `temper-admission/src/gate.rs` | S-MODULE-03's unit | no |
| `DedupEntry::from_row` | A log row's dedup entry, as scenarios read it | the receipts' reader, which reads the fold today | none names it | no |
| `ScopeHandle::runtime_name`, `actor_key_prefix`, `ActorScope::app_scope` | The name a door addresses an actor by | the action and read routes | first-path | yes |
| `temperd_ownership::APP_MARK`, `control_of`, `READ_POINTER`, the router's `Todo::AskPointer` | A start hook's read of its app's pointer (S-LOG-06's kit holds it). It reads only for a name that holds the mark, and no name the kernel writes does, so only the kit's actors read a pointer | the start of an actor on a kernel-named app, once a node adopts what the pointer names | deploy-one-node | yes |
| `HandlerTxn::delete` | The seam's one-row delete. Machines delete nothing | compaction's | compaction | no |
| `NodeStarts::read_by_start`, `StartRead` | What an actor's start read through its transaction (S-CLUSTER-06, B-06). `checks/83-start-read-idle` reads it from the simulator's nodes, and no route shows it | the node's status route, by way of `temper-serve` | start-path | yes |
| `NodeSeam::keep_loaded` | Keeps an actor loaded while its outside work is pending (S-CLUSTER-06). Only the simulator's seam carries it to the engine, as `Step::Pin` and `Step::Unpin`. A node's real seam calls `Input::Pin` and `Input::Unpin`. A pending message or intent wakes its actor well inside the idle period, which `limits.rs` holds, and a calling module's run, which doesn't exist yet, keeps its actor loaded the same way. A control actor's change never ends yet, so it does nothing of its own there | `temper-serve`'s `NodeSeam`; deploy-one-node, which keeps a control actor loaded while a change is unanswered | start-path, deploy-one-node | yes |
| `ACTOR_IDLE_PERIOD` | The stated idle period (B-07). The runtime's default is that number, and `checks/83-start-read-idle` holds the two equal. A node's `main` should set it from here | a node's `main` | start-path | yes |
| `MoveMachine::journal_outside`, `CommitRecord::outside_changes`, `Journaled` | A move that names a change to a store outside every actor (S-LOG-04, held) | what writes the key table, the vault and blob bytes | log-schema-and-key-table; vault, files | yes; no |
| `KeyTable`, `RootKey`, `KeyId::per_record`, `short_lived`, `parse` | The key table's decisions, moving no byte (S-LOG-04, held) | the key store's shell, `temper-egress/src/key_store.rs`, `temper-io/src/key_store.rs` | log-schema-and-key-table | yes |
| `seal`, `open`, `KeyMaterial::from_bytes` | Sealing. Only `RootKey` calls it | the key table, the vault, sealed fields | log-schema-and-key-table; vault, erasure | yes; no |
| `ScopedMap` | A process-wide map keyed by scope. No shell holds such a map yet | the first shell that does | none names it; the nearest is start-path | yes |
| `tenant_bucket_prefix`, `app_bucket_prefix` | What a scope keeps in the bucket | what exports, restores or deletes a scope's objects | restore-and-export | no |
| `destination_naming_own_api` | A deploy refuses a destination naming this API (S-DOOR-07) | the deploy move | deploy-one-node | yes |
| `CommitRecord::caused_by`, `CommitCause::of_move` | A log row's cause. Only scenarios read it: a page of history holds no cause | none yet | none names it | no |
| `offered_moves` | Which moves a record offers | the list and read answers | lists-and-offered-moves | no |
| `Limit::resource`, `Limit::reason` | A limit's own words. Only checks read them | a typed refusal that names its limit | typed-refusals | no |
| A policy refusal over HTTP | `temper_api`'s `of_move` writes who would pass, a forbid's name and a decision's body, and answers `not_allowed` to a caller the policy stops. A node's machine has no policy door yet, so no route says any of those, and only the machine's own scenarios read them | a door on what a node serves | authorized-door | yes |
| What a refusal says beyond a move and a read | A refused page of history, and a refusal by `ControlRefusal`, `PlatformRefusal` or `CallerRefusal`, has a typed code and none of these fields | those replies | none names it | no |
| The approval that names a pending decision by its id | No move answers one, so every decision filed waits for good, and an ask only ever finds it. S-POLICY-05 says who may answer, and it reads owner grants the control actor's log doesn't hold yet | the approval move | approvals | no |
| A statement's scope in its name | `CedarDoor::new` names a statement from what it says, in no scope, so the same words in two apps have one name until a door is made for the app serving it (S-POLICY-01). `CedarDoor::serving`, on `work/authorized-door`, is that door | what hands a machine its door | authorized-door | yes |

## The door

| Piece | What it is | What should call it | Unit | Route |
|---|---|---|---|---|
| `NodeWork`, `NodeSeam`, `EgressDoor`, `Client::on_this_host`, `OsNetwork`, `OsStream`, `temperd_runtime::Event::Confirmed`, `Config::tell_commits`, `node::Node::run_off_handlers`, `on_a_thread`, `run_here`, `Confirmed` | A node's outside work over the one way out (S-WORK-07). Only the simulator runs a `NodeWork` on main, over its own `NodeSeam` and network. Branch `work/outside-effects-serve`, on top of `work/serve`, wires it into `temper-serve`: each commit a node confirms starts its pass, a wait of any kind gets a thread of its own, and `tools/first-run/outside.sh` runs an app through it for real. It lands with `temper-serve`, on Sesh's words on that crate's check lines | a node's `main`, `crates/temper-serve` | start-path, deploy-one-node | yes |
| A real `NodeSeam`, and whose door each pass uses | No real `NodeSeam` exists: only the simulator's, in `crates/temper-sim/src/node_work.rs`. `EgressDoor` is one app's door and `NodeWork` is one per node, so a real seam has to choose each pass's door by app. `checks/48-scope` doesn't read the simulator's, so it has not answered this: `NodeWork` being generic over its seam only keeps the sharing out of what it reads | a node's `main`, `crates/temper-serve` | start-path, deploy-one-node | yes |
| `Refused`, `RefusedFor::word` | The door's typed refusal. Only `temper-egress/src/effects.rs` reads one, for the `refused` path's move | the same node's `main` | start-path | yes |
| `Destination::may_repeat` in the consequence class | The "may repeat" label (S-DOOR-12). A commit stores it and the policy sheet shows it, and nothing counts it as irreversible yet | the consequence class | none names it; the nearest is approvals | no |
| One effect in flight per actor, not per record | S-WORK-07's default gives a child record its own slot, so a record's stuck call delays only its own. `EffectsSoFar` keeps one in flight per log, which holds at most one per record, and a child in its parent's actor waits behind its parent's call. No scenario has two records of one actor ask a call, and the calls model has not grown to it (C-11) | `EffectsSoFar::first`, `NodeWork` | outside-effects, once the model and a scenario say how | no |
| A request a Quint app can send | A door sends a request that is a record of `method`, `path` and `body`, each text, so a Quint app declares `type Ask = { method: str, path: str, body: str }`. A request of any other form, such as `AskCharge({ amount: 1 })`, ends the effect as a typed failure with nothing sent. Nothing says yet how a typed ask becomes a request | `DoorCall::of_attempt` | what names a request's form | no |
| An effect's budget, a contract's key from named input fields, and a bound on one node's attempts in flight | S-WORK-09 charges each effect to its app's budget, S-WORK-07's default lets a contract declare a key, and each node takes effects in turn across destinations. No effect is charged yet, no contract declares a key, and one attempt per actor with an effect waiting goes at once, so nothing delays anything but its own actor | the follow-on budget, calling modules | typed-refusals, the module units | no |
| `Secret`, `send_with_key`, `presented`, `matches`, `unsealed` | The secret type's few doors (S-DOOR-09) | the vault's and the inbound routes' code | vault, routes-and-webhooks | no |
| `TelemetryWriter`, `LogWriter`, `View::encoded` | The writers of typed views. Nothing writes a log or a telemetry line yet | `temper-serve/src/telemetry.rs` | telemetry | no |

## Admission

| Piece | What it is | What should call it | Unit | Route |
|---|---|---|---|---|
| `explore_app`, `AppReport`, `AppOnTheStep`, `AppState`, `slot_id`, `rule_reads_true`, `compared_literals`, `tables_gone_through`, `actions_it_sends_to`, `actions_it_sends_to_input`, `Reads`, `search`, `search_liveness`, `search_sends`, `replay`, `Report`, `StateStore`, `input_candidates`, `instance_for`, `renamings`, `sends_no_rule_reaches`; `Instance`, `Renaming`, `Taken`, `run_is_fair` | The explorer. Only `checks/explorer` runs it (S-VERIFY-04, S-WORK-12, held) | the gate's rule step, `temper-admission/src/gate.rs`, on branch `work/rule-verdicts` | first-path | yes |
| `prove_app`, `ProofStore`, `AppProof` | A whole app's proving under its budget. Only `checks/explorer` runs it (B-04, held) | the same | first-path | yes |
| `verdict_of`, `issue`, `Issued`, `Basis::today`, `Acceptance`, `instances_of_row`, `solver_input`, `cvc5_version`, `ask_cvc5`, `ask_cvc5_counted`, `second_opinion_counted`, `translate`, `judge_claims`, `ethos_accepts`, `logos_accepts`, `mutants_of`, `compare_at`, `suggested_fix`, `Op::word`, `Terms::name_text`, `temper_io::read_text`, `write_text`, `files_in`, `run_with_input` | A rule's verdict from real solvers and the small checker. Only `proof-gate` runs them (S-VERIFY-03, held) | the same | first-path, small-checker | yes |
| `Kind::proof_method`, `AggregateForm::proof_method` | The proof method a rule's kind gets (S-IR-04). Only a check reads it | the same | first-path | yes |
| `Problem::suggestion` | What a refusal suggests instead (S-VERIFY-03). The gate prints a refusal with no suggestion | the gate's refused line, `temper-admission/src/gate.rs` | first-path | yes |
| `OnTerms`, `move_over_terms`, `Fact::on`, `Terms::depth`, `Terms::monomials` | The step over solver terms. Only scenarios and `checks/one-meaning` run it | the gate's obligations | first-path | yes |
| `Evaluator`, `compare_move`, `values_of_the_move`, `replay_moves` | The one-meaning comparison (S-VERIFY-05). Only scenarios and checks run it, which is what it is for, and the gate's own comparison is to come | the gate's rule step | first-path; one-meaning-cross-checks | yes; no |
| `table::computed`, `rewrite`, `from_premise` | The small checker's rule table's forms. Only checks read them | the same | first-path, small-checker | yes |
| `generate_marked_part`, `write_generated`, `with_generated_parts`, `types::show`, `Typed::shown` | A spec's generated part (S-IR-01). Only checks run it | `temper-bundle`, on branch `work/bundle-tool` | quint-skin | yes |
| `checks/authoring-pilot/sessions.py` | B-15's scripted fresh-agent sessions, which only ever ran by hand. A rise goes to Sesh only if something runs them again, and the two sets cost $24 and $35, with `claude` on the laptop and the pinned tools on a workspace. `fill.rs` beside it does what `temper-bundle` will, and an author's refusals are Rust's debug form of the typed reason | the build's own schedule, when the skin, the library or a refusal's words change; `temper-bundle` | none names the schedule; bundle-tool | no |

## The chain (S-LOG-07)

Every commit row holds its previous hash, and the action and read routes say the chain head of what they answer, on the real path. These have no caller yet.

| Piece | What it is | What should call it | Unit | Route |
|---|---|---|---|---|
| `CommitRange`, `links_from_reply`, `chain::verify` | The owner-only read of a range of commits, and what an owner's tool does with it | one owner-only route in `temper-api`, and the tool QA uses | routes-and-webhooks | no |
| A chain head in a platform log's or a control actor's reply | Their commits are chained as any actor's, and `PlatformReply` and `ControlReply` name no head | the platform and bundle routes | platform-logs-and-apps, deploy-one-node | yes |

## Read only by checks, and nothing on a path needs them

Each is named by a check, so it stays. A caller would add nothing.

| Piece | Named by | Unit | Route |
|---|---|---|---|
| `TransitionTable::checks`, `GeneratedCheck::rule`, `over`, `holds`, `reads`, `RefusedMove::is_kernel_move` (the machine asks `cause == Cause::Request` itself, which also covers a refusal the step never saw) | `checks/one-step` | one-step | yes |
| `ActorRecords::new` | `checks/quint-skin` | quint-skin | yes |
| `App::final_statuses`, `App::reply_short_lived`, `CheckedInput::keys` | `checks/ir-vocabulary` | ir-vocabulary | yes |
| `MoveMachine::run_move` (a follow-on's move runs under the key its commit stored, which this has no way to take) | `checks/one-step`, `checks/kernel-generic` | one-step | yes |
| `QualifiedName::parts` | `checks/quint-parser` | quint-parser | yes |

## What the read door doesn't reach yet (S-READ-01)

Every read of a machine goes through `AuthorizedRead::mint`, and a move's answer holds no value. These surfaces don't exist yet, and each meets `checks/49-read-door` the day it does.

| Surface or part | What it needs | Unit | Route |
|---|---|---|---|
| Grants at a read | `Authority` is what the machine was made with, not what the control actor's log holds now | deploy-one-node, policy-sheet | yes; no |
| Lists, totals, `$expand` | A `StoredRecord` from an index row (S-READ-04) | lists-and-offered-moves | no |
| A short-lived field on a page of history | A page should show only that it changed (`ShortLived`). Nothing seals one yet, so a page holds what its commit holds, as far as the door lets it | whichever unit seals short-lived fields; none names it | no |
| Streams and waits | Minting at delivery (S-READ-06, S-WORK-04) | none names them | no |
| Blob bytes, under a fixed content type and never inline | The upload and download routes (S-READ-08) | none names them | no |
| Outbound webhooks, module reads, explain answers | Those surfaces | routes-and-webhooks; none names the others | no |
| Telemetry's personal fields as pseudonyms (S-OBSERVE-03), and why an engine error withheld a read | The telemetry writer. `ReadReply::of` drops the why until then | telemetry | no |
| A refused read's count (S-READ-02) | The denial event and the control actor's counts | none names them | no |
| A read of a child record over HTTP, and a page of its history | The route names a record's actor by its own set and id, as a move does, and a child's actor is its parent's | none names it; lists-and-offered-moves | no |
| Which row a guard's read picks | A guard names a table and a value picks the row, which only the step knows, so `guard_may_read` asks of every other row of that table. It refuses more than it must, and never less | none names it | no |

## Can't be wired as the checks stand

| Piece | Why | Unit | Route |
|---|---|---|---|
| A node's pointer: `NodeBoard`, `Ctx::board`, `temper_host::pointers`, on the branch `work/deploy-swap` | How a loaded actor learns of a swap, how an activation learns what the pointer names, and how a deploy is answered. `checks/48-scope` holds a handler's `ctx` to its list, and `ctx.board()` is not on it. It needs a ruling. Until then every actor runs under what its node was started with, a deploy moves the pointer and changes no move, `ControlRequest::AnswerOf` says `Waiting` of every deploy, so `temper_api` answers a deploy with `nodes_confirmed` false, and no converter runs | deploy-one-node | yes |
| `moves_run_under_the_hash_their_position_named`, `refused_admission_leaves_every_app_as_it_was`, `crashed_admission_ends_refused_and_unknown`, `the_old_hash_serves_through_admission_and_the_flip`, `a_deploy_survives_a_restart`, `a_deploy_is_one_small_move`, `a_second_proposal_on_one_base_is_a_conflict`, `a_deploy_answers_after_moves_already_sent`, `converted_records_move_by_their_own_commits`, on the same branch | Each waits for a deploy's answer or for a move under the new hash, so all need that ruling. All nine pass there, at 4235448f | deploy-one-node | dst |
| A statement that lets someone read an app's policy sheet (S-POLICY-08, "anyone the app's policy allows") | A statement names what it reads by `AppPart`, and `checks/policy-typed/lint.rs` holds that list closed, a new one being a SPEC change. It needs a variant for the sheet, the library's name for it, and that line in the check, which needs Sesh's words. Until then only owners and the approver read a whole sheet, which refuses more than it must and never less | policy-sheet | no |
| `JournalWriter`, `at`, `write` | `checks/49-one-log-schema` refuses any caller, since it writes a row of its own form beside the commit, and `checks/44-secret-type` and three more name it, so it can't be deleted without Sesh's words. It needs a ruling | secret-type | no |

## Rows and lines that say what isn't connected

| Row or line | What it waits for | Unit | Route |
|---|---|---|---|
| C-03 | a simulator run with bad bundles and corrupt rows | construction-rules | no |
| C-15, `checks/44-admission-out-of-serve` | the serving binary | start-path, admission-binary | yes |
| S-TENANT-01 | a run with two tenants | two-app-isolation | no |
| S-LOG-04 | the key store's shell and the control actor | log-schema-and-key-table, deploy-one-node | yes |
| S-VERIFY-03, S-VERIFY-04, S-VERIFY-07, S-WORK-12, B-04, `checks/48-explorer-search`, `checks/48-explorer-follow-ons`, `checks/82-proof-budget` | the gate's rule step, then real apps through it | first-path, explorer; proof-budget | yes; no |
| S-EVOLVE-08, `checks/49-bundle-hash` | the lowered IR's bytes in a bundle's hash, which needs a route that takes canonical bytes, since it can't lower a spec | api-and-install | no |
| S-EVOLVE-08, `checks/49-bundle-hash` | an approval and a deploy naming the hash, since no such move exists yet | approvals, deploy-one-node | no |
| S-IR-02, `checks/49-quint-forms` | `cron_next`'s answer through the step, which gives `NoCronFunction` until the cron function lands, so only its lowering is held | S-WORK-10's unit | no |
| S-WORK-01, `checks/49-one-timer-kind` | the machine's own wake-up in an actor's next due time, below | pending-work | no |
| S-VERIFY-05, `checks/49-one-meaning` | what that check prints as waiting: the prover's encoding of policy, and the corpus apps | one-meaning-cross-checks | no |
| C-06, C-07, C-11, C-12, C-17, `checks/49-core-proofs`, `checks/43-small-checker` | plants, proofs and coverage, not wiring | core-proofs, kernel-models-on-host | no |
| S-LOG-06 | its plants, and a send to another app's actor, which the seam can't write yet, with `kit_send_to_another_apps_actor` back with a new red | host-conformance-kit, messages-between-apps | no |
| S-CLUSTER-06, B-06, B-07, `checks/83-start-read-idle` | what that check prints as not yet, and their plants | B-10's unit, deploy-one-node, read-model-index (S-READ-04), module-host, a real run on the bucket, the serving binary | yes; no |
| S-WORK-03 | its plants, and scenarios for Quarantine's exception, for firing through a deploy and for firing through compaction, not wiring | timers, evolution-check, deploy-one-node, compaction | yes |
| B-15, `checks/83-authoring-pilot` | its plant, and sessions whose rules can pass: `docs/AUTHORING-PILOT.md` says two apps of three stop at B-04's budget, and every bundle with a rule at the evolution check | plant-keeper; Sesh's reading of B-04, then evolution-check | no |

## Thin on the way to a message

Delivery is on the real path: a commit's intents and messages go from the log, through `MoveMachine` and `temper_host::Hosted`. What it does not do yet:

| What is thin | What it waits for | Unit | Route |
|---|---|---|---|
| A follow-on is charged to no budget and kept in no count (S-WORK-09): each outcome names its cause in the log and that is all, since `BundleLimit` holds no budget of follow-ons | per-app budgets | budgets (S-TENANT-03), follow-on-chains (S-WORK-16) | no |
| No bound on a chain or a fan-out of follow-ons (S-WORK-16), so nothing reaches or refuses at one | the chain's count from the logs | follow-on-chains | no |
| The wake timer does not count in a commit's `next_due` (S-WORK-01): commit-core's and the timers' scenarios hold `next_due` to the soonest arming | those scenarios, then one line in `LogSoFar::next_due` | pending-work | no |
| A message's receiver is the actor its id names, so a message reaches a child of another actor's group only when the child's id is its actor's name | entity groups' addressing | none names it; the nearest is read-door | no |
| `G-CP` compares a copy with the control position the machine was built with, and drops what is ahead of it for the sender's next copy. Nothing takes up the later position | what serves an admitted bundle | deploy-one-node | yes |
| `ToOtherApp`, `ModuleCall` and `Grant` follow-ons wait in their commit, delivered by nothing here. An `OutsideCall` goes by `effects`, on the same wake-up | S-WORK-06, S-MODULE-11, S-POLICY-03 | other-apps, modules, grants | yes; no; no |
| An outcome's path takes no input, since `OutcomePaths` names only an action. Its values come to the record through a later read | a path's form with the message's result | none names it; the nearest is S-MODULE-06's handlers | no |
| No row is ever held: a quarantined record's work goes like any other (S-EVOLVE-15) | quarantine | quarantine | no |

## Thin on the way to a unique value

A registry actor holds each value, a move commits only while holding its claim, and a claim that waits is settled by its claiming actor's own log, on the real machine (S-COMMIT-04). What it does not do yet:

| What is thin | What it waits for | Unit | Route |
|---|---|---|---|
| A conflict names the holder by the id its actor's name holds, under the caller's own read door, so a value a child of a group holds is named by no one, since its id is not that one | child ids at the door, with S-IR-02's form | first-path | yes |
| A slot is a plain digest of the value, not a keyed digest under the app's data key, so whoever reads a registry row can test a guess. A value sealed under an erased user's key still counts as held (S-LOG-08) | the app's data key reaching the machine, then erasure | log-schema-and-key-table, erasure | yes; no |
| A move the kernel makes on its own that would give a value has no task to claim for it, so it commits its refusal, `NeedsClaims`. Nothing at admission refuses such an action | a rule at admission, or a task for kernel moves | none names it; the nearest is S-WORK-09's | no |
| An If-Match or a pin is read at a write's first ask only, since `GrantedMove` holds a plain `MoveRequest` | conditional writes at the door | read-door | no |
| `actor_of_record` reads the door's `<parent>.<own>`, and `BinaryOp::ChildId` still makes `<length>:<parent><part>`, so it does not read a spawned child's id. A root's id with a dot names no actor, since `ActorId::new` refuses a dot. A child of exactly one per parent has no mark in the IR, so it is read as any other | child ids at the door, with S-IR-02's form | first-path | yes |
| A value given up stays held for good if its release message ends unknown unapplied, as SPEC says, and no scenario takes a message's whole bound to show it | a scenario over the bound | unique-key-claims | no |
| A machine knows an actor by two names, its record's id and the door's `<Set>-<id>`, since the scenarios of the kernel name actors by id and the door by both. The door's is the one that runs. A move with neither name is held only as a granted move, so a bare `MoveRequest` naming another record commits there, which only something other than the door can send. A start's read of its own record asks by the actor's name, so behind the door it reads absent | one name for an actor, and the scenarios that name actors freely moved to it | unique-key-claims, with whoever writes those scenarios | no |

## Wired

| Piece | Now called by | Held by |
|---|---|---|
| `HandlerTxn::send`, `name_under` | `MoveMachine`'s delivery, for a message and for its answer | `messages_land_in_their_senders_log_order`, `refusal_behind_a_success_is_journaled` |
| `may_go_next` | `MoveMachine`'s delivery, which reads what goes next from it as the explorer does | `messages_land_in_their_senders_log_order`, `checks/49-messages-between-actors` |
| `ActorScope::actor`, `ActorId::as_str` | `MoveMachine::recovered`, for the name a message's answer comes back to | `refusal_behind_a_success_is_journaled` |
| `Span::location` | `temper_quint::refusal`, for every refusal's line and column | `checks/49-quint-skin`, which holds each refused file to the line it marks |
| `field_from_json`, `App::keeps_text_form`, by `key_as_its_type` | `MoveMachine`'s `read_by_its_schema`, for a request's move, and `refused_on_its_route`, which holds a route's move to its form and its path's set to its action's record | `a_move_reads_what_its_app_declares`, `a_wrong_value_moves_nothing`, `an_input_option_takes_what_it_holds`, `a_path_names_its_actions_record`, `a_repeat_is_read_as_it_was_sent` |
| A binding's `agent_kinds` on `POST /tenants/<id>/issuers` | `temper_api`'s `binding_of`, then `bind_issuer`, then `CallerDoor` reads it to take a verified claim | `a_binding_lists_its_agents_kinds`, `a_kind_comes_from_its_credential_alone` |
| `read_models::tail_from`, `HandlerTxn::get` | `MoveMachine::run_read` and every actor's start: a read of the end of the log starts there (S-CLUSTER-06) | `checks/83-start-read-idle` |
| `read_models::rows_of`, by `store_rows_of` | `MoveMachine::append_commit`, for every commit, a platform log's too | `checks/49-one-log-schema`: its structure holds the call right after the commit line, and its fixture holds that a machine's store has what folding the log gives |

## Gone

| Piece | Why |
|---|---|
| `QualifiedName::span` | Nothing called it, and no check or SPEC entry named it |
