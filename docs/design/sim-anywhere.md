# Simulate anywhere: one runtime what-if call for every app (unit 4)

Task: t-v2-sim-anywhere. Source: Rita's cue of 26 November 2026 (Steerflow `a Forum post`): expose temper-sim-app
as a general V2 capability for all apps, a live snapshot read from the node and a general runtime simulate call, so any
app or agent can run counterfactuals on temper-step, off the serving hot path (C-15). Callers hand-craft no files.

Status: Rita approved it all on 26 Nov 2026, 3:34 PM ET (R1, S-READ-10, front.rs, checks/crates.txt, and simulating as other people when the caller's policy lets it read every grant and record the run reads); many-seed runs added at her word, 4:13 PM ET. The contract in section 7 replaces the request and response sketches in section 2.

## 1. How it works today

- `tools/temper-sim-app` is a CLI outside the node. `run <request.json>` reads a verdict directory from disk (the
  bundle admission wrote, `serving_verdict` for this release), loads its modules through temper-wasm, and runs a list of
  moves on a virtual clock through the kernel's and the step's own functions: `move_of`, `asked_first` (Cedar before the
  step), `step` / `step_on_message`, `authorize` (Cedar on what the move wrote), and what a commit leaves (intents,
  messages and their answers, makes, timers, module calls with `guard_holds` picking the module's answer move). It commits
  nothing. A module's egress call goes to an "oracle" the request names, at a URL with a key file the caller supplies, and
  each reply is journaled so `replay` gives the same `trace_hash` and calls nothing. `checks/44-app-sim` holds its
  records and refusals to a real node's for the same verdict and moves; `checks/44-app-sim-replay` holds replay.
- What it does not do (its own head says so): it never loads `snapshot`. The field is only hashed into the trace; every
  run starts from empty actors. It does not run the read authorizer's check of what a guard reads of other records
  (`guard_may_read`), minted ids, outside calls, or read anything from a node.
- The only "snapshot" route is `tools/app-sim-snapshot/snapshot.py` (57ca59ebc4): it pages `GET /apps/{app}/tdata/{Set}`
  through the read authorizer for its caller and writes a JSON file. The caller then hands that file, the verdict directory and
  the grants to the CLI. This is the hand-feeding Rita wants gone: three files, a per-set cut with no positions, the
  grants typed by hand (V2 has no grants read route), and data read under one caller's authority but run under grants
  the caller made up.
- The node's read side: each read asks one actor for one record (`ReadRequest`), and the record leaves only as an
  `AuthorizedRead` the one authorizer mints for that caller at a named position (S-READ-01, `crates/temper-kernel/src/read.rs`).
  A list is the index's rows, one moment per actor and saying so (S-READ-02). `POST /api/authorize` already asks an
  actor whether its own check allows a move now, for the caller about itself only, writing nothing (`AskedMove`,
  S-READ-03): a one-step what-if, run inside the actor's handler.
- Serve never runs admission: admission is its own program that writes verdicts to the app's store, and the node reads
  them (`verdicts_of`, C-15). That is the precedent for work that must not share a process with serving.
- A guard reads only its own actor's records (S-IR-04, entity groups), and a caller who may not read every row of a table
  a guard reads can't make the move (`guard_may_read`). So a move's outcome depends on one actor's records, the move's
  input, the caller's grants and the bundle, and nothing else. That is what makes a simulation's read small.

## 2. The primitive

One route, `POST /apps/{app}/simulations` (operation `simulate`), and one program, `temper-sim-app`, which the node runs
as a child process. The caller sends moves; the node reads everything else itself.

### Request

```json
{
  "moves": [{"record": "Note('first')", "action": "amend", "input": {"says": "hi"}, "at_ms": 1000,
             "as": {"client_id": "broom", "agent_kind": "helper"}}],
  "run_for_ms": 30000,
  "bundle": "<hash>",
  "replies": {"<destination>": [{"answered": {"status": 200, "headers": [["<name>", "<value>"]], "body": "<text>"}}]}
}
```

- `moves`: what to try, in order of `at_ms` (milliseconds after the snapshot's time). Each runs as the caller, or, with
  `as`, as an agent acting for the caller's own person (a person may name its own agents and their kinds; an agent
  caller runs only as itself).
- `run_for_ms`: how far the virtual clock runs after the last move, so due timers fire.
- `bundle` (optional): an admitted bundle other than the one the app serves, such as a check-only proposal.
- `replies` (optional): what each destination answers an egress call, in order: the caller's counterfactual of the
  outside world. A call with no stated reply hears `refused`.

### Who may call it (the Cedar decision)

Every decision is the app's own policy's, made by the kernel, and none is new vocabulary:

1. **Moves are the caller's own.** Each simulated move is decided by the app's Cedar policy for the caller (or the
   caller's own agent), under the grants the app's control log holds for them, exactly as the node decides it:
   `asked_first`, the guard's read check, the step, `authorize`. This is S-READ-03's rule for `POST /api/authorize`
   ("asks only about itself"), carried over time. A move as any other person is refused before anything runs
   (`not_your_move`).
2. **What the caller sees is the read authorizer's.** The answer's records are minted by the one authorizer for the caller, from the
   simulated end state, field by field, as a read of each record after those moves would give them. A follow-on's
   outcome is shown only on a record the caller may read at the end. Refusals carry the codes a node's caller hears,
   which reveal nothing of a record (S-READ-01).
3. **Another bundle** is simulated only by whom the policy lets read the app's proposals (`AppReadProposals`), and only a
   bundle that holds an admitting verdict in the app's store (C-15): its behaviour is what reading the proposal shows.

So a simulation tells its caller exactly what making those moves for real and then reading would tell them, and
nothing a real run would not. Probing a move without committing it is already open to every caller through
`POST /api/authorize`; this adds time and follow-ons to that, not new reach.

Considered and rejected: running the simulation on the caller's own view (the records it may read). It needs no new
data path, but a guard or a Cedar statement that reads a withheld field or row would then decide differently from the
node, and the forecast would be silently wrong; marking those cases "unforeseen" instead reveals which actors hold
rows hidden from the caller, which a list never says (S-READ-02 keeps silent row filtering). Also rejected: a new
`AppSimulate` permission. The three decisions above already bound what a caller learns, so a permission would guard
nothing; the cost a simulation puts on a node is a resource, bounded below.

### What it reads (the live snapshot)

The node reads it; the caller sends no records, grants or verdicts.

- **The bundle**: the one the app's pointer names, read as every route reads it (`deployed_pointer`), or the named
  admitted one, from the verdict store as a node loads it (`serving_verdict`, `read_stored`), with what admission
  compiled of its modules.
- **The grants**: the app's control log at its position (`ControlRequest::Grants`), as the node decides moves under
  them (S-POLICY-04). They go into the program and never into the answer.
- **The records**: for each actor the run touches, every record of that actor as its log holds it at its current
  position, read by the actor's own machine through a new read-only ask (`SnapshotAsk`), which appends nothing and
  stores no decision (S-READ-02). Each actor's position is named in the answer (`as_of`). Actors are read as the run
  reaches them: first those the moves name (`actor_name_of`), then any a follow-on sends to. The program answers
  `needs: [actor, ...]` when a message or a make reaches an actor it was not given; the route reads those and runs the
  whole simulation again from the start with them (the run is a pure function of its inputs, so a re-run is the same
  run with more of the world). Each pass reads at least one new actor, so passes are bounded by actors read.

An actor's snapshot is record data that does not pass the authorizer minted for the caller. It passes as an opaque value only
the machine makes (`ActorSnapshot`, no constructor elsewhere, no JSON form), which the route hands to the program and
never to an answer, as the operator's export is a surface that carries record data and is not a read surface
(S-READ-01). The program's answer is built only from what the authorizer mints over its end state. This is the one change to
S-READ-01's list and is a protected change: it waits on Rita's yes (row R1 below).

A snapshot is one moment per actor, not one moment of the app, as every read over several actors is (S-READ-02): each
actor has its own log and no order runs across them (S-LOG-01).

### What it runs

The program's existing world, unchanged in what it decides: each move through `move_of`, `asked_first`, the guard's
read check (`guard_may_read`, added: the CLI skipped it), `step` or `step_on_message`, `authorize`; then what the
commit left, as the node delivers it (`crates/temper-kernel/src/commit/delivery.rs`): intents before messages, a
message's end back on its sender, makes, timers by due time on the virtual clock, module calls through temper-wasm's
`AppModules::run` with the node's fuel and limits, and the module answer's first move whose guard holds.

What cannot run is named in `pending`, never guessed: a grant, a move to another app, a give-up, a minted id. A module's
egress call and an outside call never leave the node: they hear the request's stated reply for that destination, in
order, or `refused`. The CLI's live oracles (a caller's own key and URL) stay a CLI-only mode and are not reachable
through the route.

### What it returns

```json
{
  "code": "forecast",
  "bundle": "<hash>", "as_of": {"<actor>": 12},
  "outcomes": [{"step": 1, "at_ms": 1000, "cause": "request", "record": "Note('first')", "action": "amend",
                "asked": true, "applied": true}],
  "records": {"Note('first')": {"says": "hi"}},
  "pending": [{"timer": "remind", "record": "Note('first')", "due_ms": 90000}],
  "trace_hash": "<hex>"
}
```

`outcomes` holds every move the caller asked and each follow-on on a record the caller may read at the end; `records`
the minted end state of every record the run touched that the caller may read; `pending` what was still due or could
not run; `trace_hash` a digest of the bundle hash, the `as_of` positions, the request and the outcomes, so the same
inputs at the same positions hash the same (S-COMMIT-05's fold is deterministic; the program has no clock or randomness
but the request's).

Refusals of the route itself: `not_your_move`, `bundle_not_admitted`, `not_allowed` (another bundle without
`AppReadProposals`), `too_much` (a bound below, naming which), `busy` (no simulation slot free), and the usual
`no_bundle`, `no_such`, `gone`, `unavailable`.

### Where it runs

On the node's own host, as a child process the shell starts (`temper-sim-app simulate`, the request on standard input,
the answer on standard output, through `temper-io`), never on a handler or a serving thread. The route's pure state
machine in `temper-api` hands a `Turn::Simulate` to the shell as it hands `Turn::Admit`; serve runs the program; the
simulator's front runs the same program's library function in its world (the process is the I/O boundary, as the
module host is). A crash, stack overflow or runaway in a simulation then cannot take down serving, which is C-15's
reason for keeping admission out of serve. The serving binary still links no solver, verifier or module compiler: the
program links what serve already links (the step, the kernel, Cedar, temper-wasm's runner).

Serve runs no program but this one (C-15): `temper-sim-app` at its path beside the serving binary, as a release lays
its programs side by side, never one the search path finds; when the release's `SHA256SUMS` beside it names the
program, serve runs it only while its file is at that SHA-256, read before each run. temper-io's `SimulationProgram` is
that program and takes no path, and `checks/44-admission-out-of-serve` holds serve to it, with a plant for each way
round (a path one directory over, a program serve starts itself). A release must ship `temper-sim-app` beside
`temper-serve` for the route to answer.

Not the CI warm pool: a snapshot is the app's private records, and sending it to a build box would put app data in a
store outside the app's prefix (S-LOG-04). A node with no spare core answers `busy`.

### Bounds, each with the resource or attack it names

| Bound | Resource or attack | Value |
|---|---|---|
| Simulations at once on a node | each holds one core and its memory for its run; serving keeps the rest | a typed `Limit` in `temper_ir::limits`, set from the node's cores at boot |
| Wall time of one run | the request's connection thread, held as a status wait is (`STATUS_WAIT_HELD`'s reason) | the same hold; the shell kills the child at its end and answers `too_much: time` |
| Memory of one run | the host's memory: each actor read is at most `ACTOR_DATABASE` | actors read at most (the run's memory share) / `ACTOR_DATABASE`; `too_much: actors` |
| Steps of one run | the same core time, counted so the answer is deterministic, not a race with the clock | the request's `steps`, at most what one run's time holds at the measured step cost |
| A module call | an author's module holding a core | the node's own `CallLimits` and fuel, unchanged |
| Policy work | a request built to hold a node in policy evaluation | `POLICY_WORK`, unchanged |
| No outside effect | a simulation is no one's act in the world: a real call would be an unjournaled effect (S-DOOR-12) and would spend a vault key no move authorized | egress and outside calls hear only stated replies |
| Answer size | the reply framing's cap | the existing cap; past it, `too_much: answer` |

No count is invented: each value is the existing limit it names or is measured on the reference machine in the build
and recorded with its reason.

## 3. Three unusual apps

1. **A card game with hidden hands.** Each hand is a child record only its player may read; a play's guard reads the
   table's discard pile. A player asks "what if I play the 7 now and pass": the run reads the game's one actor whole,
   decides the play under the player's grants exactly as the node would (the guard reads the pile, which the player
   may read), runs the opponent's timer-driven auto-pass, and answers the player's own hand and the pile at the end. The
   other hands are in the snapshot and never in the answer; the outcomes are the codes the player would hear playing for
   real. A caller-view design would have had to drop the opponent's hand and forecast the auto-pass wrong.
2. **A clinical schedule with a scoring module and a lab authorizer.** "What if the dose moves to day 3": timers run 30
   virtual days in one call, the dosing module runs with its fuel, and the lab's egress call hears the reply the request
   states (`replies`), so no lab is called and no vault key is spent. Each record's end is the minted one; the run's
   `as_of` names the actor's position it started from, so the team can say which data the forecast stood on.
3. **An agent that evolves its own app.** It proposes a bundle check-only, gets an admitting verdict, and asks the
   route to run the next week's usual moves on the live records under that bundle (`bundle`), before it deploys. It may,
   because the policy lets it read proposals; a stranger asking for the same bundle hears `not_allowed`. Records the new
   bundle reads differently show up as the step's own refusals in `outcomes`, not as a crash, because the program
   decides each move as a node would.

Each case needs nothing named for it: no per-app template, mode or list. The rule is the same in all three: the node
reads what the moves reach, runs the same decisions, and answers what the authorizer lets the caller read.

## 4. Open questions for Rita

- **Moves as other people.** Axia's world simulation runs moves as several people. Under rule 1, a caller simulates only
  itself and its own agents. A next step that keeps the same guarantee: a caller whom the policy lets read the app's
  grants (`AppGrants`) and its whole sheet (the approver) may also simulate moves as people the grants name, since what
  their moves would do follows from facts that caller may already read. Not built until she says yes.
- **Row R1**, the node-side snapshot that carries record data outside the minted authorizer, as the export does.

## 5. SPEC rows (drafts, pending Rita's yes)

- **S-READ-10 A simulation of a caller's own moves runs off the serving path and answers only what the authorizer lets it
  read.** `POST /apps/{app}/simulations` runs the caller's own moves (and its own agents') on a snapshot the node reads
  itself (the bundle its pointer names or an admitted one the policy lets it read, the grants its control log holds,
  and each actor the run reaches at its current position, named in the answer), through the same decisions a node makes
  and the delivery it runs, in a process apart from serving; it appends nothing to any log and stores no decision; no
  egress or outside call leaves; and its answer holds only what the read authorizer mints for the caller over the run's end
  state, the outcomes a node's caller would hear, and what could not run. Route: dst (and a qa use as a user once
  wired). Planted defect: answer a record of the end state with no minted read (the hidden hand reaches the answer);
  variant: run one move without `guard_may_read`, so a move the node refuses is forecast applied.
- **R1, an amendment to S-READ-01**: "... telemetry, the operator's export and a simulation's snapshot, which are not
  read surfaces ...", the snapshot being a value only an actor's machine makes and only the simulation program reads.
- **C-15 is unchanged**: the program is no verifier, solver, Verus or module compiler, and serve does not run it in its
  own process.

## 6. Build plan, red then green

Each unit ends in a check before the next. Protected paths are named; each waits on Rita's yes before it lands.

1. **Red.** A new DST scenario area, `scenarios/simulate/` (new files; `crates/temper-scenarios/src/main.rs` gains only
   its `#[path]` module and `.chain`): through the suite's front, under seeded faults, a person and an owner of the notes
   app make real moves, then ask `/simulations` for further moves. Assertions: (a) the forecast's records equal what the
   same moves then make for real on the node, record by record, when nothing else moved those actors in between (the
   node itself is the oracle, as `checks/44-app-sim` holds the CLI to one); (b) a record the person may not read never
   appears in their answer; (c) no log's position moved during the simulation; (d) a move as another person is refused
   `not_your_move`. Today the route is undeclared, so (a) fails on its assertion, not a crash.
2. **Kernel** (`temper-kernel`): `SnapshotAsk` / `ActorSnapshot` on the move machine, read-only; the guard read check
   reachable by the program (`guard_may_read` made public through the read module, not copied).
3. **Program** (`tools/temper-sim-app` becomes a library and a thin binary): load the snapshot into its actors, run the
   guard read check, mint the answer through the authorizer, `replies` in place of oracles on the route path, `needs`.
4. **API** (`temper-api`): the route in `KERNEL_ROUTES`, `Job::Simulate`, the pointer, grants and snapshot asks,
   `Turn::Simulate` and its re-run on `needs`; `promises/routes.txt` regenerated.
5. **Serve** (`temper-serve`): the shell runs the program as a child with the bounds above.
6. **Simulator front** (`scenarios/suite/front.rs`, protected): `ShellsNode`'s new method runs the program's library in
   the simulated world. Held for Rita's yes, with R1 and S-READ-10.

Protected paths this plan touches: `scenarios/suite/front.rs`; S-READ-01 (R1) and the new S-READ-10 in SPEC.md; any line
in `crates/temper-sim/`. Everything else is new files or ordinary code under the push gate's checks.

## 7. The contract

Caller: any signed-in caller of the app's tenant (person, or agent for a person), with a Bearer credential, as every route. No Idempotency-Key: it writes nothing. JSON in, JSON out.

### Request

```json
{
  "moves": [
    {
      "record": "World('w1')",
      "action": "tick",
      "input": {"amount": 3, "roll": {"draw": {"int": [1, 6]}}, "seed": {"draw": "seed"}},
      "at_ms": 0,
      "as": {"person": "<a person id as GET grants names it>", "client_id": "broom", "agent_kind": "helper"}
    }
  ],
  "run_for_ms": 30000,
  "steps": 5000,
  "seeds": [1, 2, 3],
  "seed_start": 1, "count": 100,
  "bundle": "<hex hash>",
  "replies": {"<destination>": [{"answered": {"status": 200, "headers": [["<name>", "<value>"]], "body": "<text>"}}, {"failed": {"status": 503}}, "refused"]}
}
```

- `moves` (array, required, at least 1). Each move:
  - `record` (string): `Type('id')`, as routes name a record.
  - `action` (string): one of the app's actions.
  - `input` (object): the action's input as its route's body takes it.
  - `at_ms` (integer ≥ 0, default 0): milliseconds after the snapshot's time.
  - `as` (object, optional). Omitted means the caller itself. `client_id` and `agent_kind` without `person` mean an agent acting for the caller's own person. `person` means another person, allowed only when the app's Cedar policy lets the caller read the app's grants (AppGrants) and every record the run reads. Otherwise the request is refused `not_your_move`.
- Draws: any value in `input`, or `at_ms`, may be a draw, filled per run from that run's seed before the move runs. A draw is one of:
  - `{"draw": "seed"}`: the run's seed itself.
  - `{"draw": {"int": [lo, hi]}}`: a whole number, both ends included.
  - `{"draw": {"one_of": [v, ...]}}`: one of the listed values.
  - The generator is fixed and named in the answer (`draws`), so a seed always gives the same values.
  - To be literal JSON `{"draw": ...}` in an input, write `{"literal": {...}}`.
- `run_for_ms` (integer ≥ 0, default 0): how far the virtual clock runs past the last move, so due timers fire.
- `steps` (integer ≥ 1, optional): most steps per run. Defaults to, and is capped at, the node's measured per-run budget.
- Seeds, mutually exclusive: `seeds` (array of integers ≥ 0, distinct) or `seed_start` + `count`. Neither means one run with seed 0.
- `bundle` (string, optional): another admitted bundle of this app. Needs the policy to let the caller read the app's proposals (AppReadProposals).
- `replies` (object, optional): per destination, the replies an egress adapter or outside call hears, in order. A call past the list, or to an unlisted destination, hears `refused`. Nothing ever leaves the node. An `answered` reply's `headers` may be left out, and its body is `body`, the text as it is, or `body_base64`, bytes in base64: one of the two.

Scope: there is no scope field because none is needed. A run reads only the actors its moves name and its follow-ons reach, each whole at its position, so a World's run reads that World's actors and nothing else of the app.

### Response 200

```json
{
  "code": "forecast",
  "bundle": "<hex hash>",
  "as_of": {"World('w1')": 41},
  "draws": "sha256-counter-v1",
  "runs": [
    {
      "seed": 1,
      "outcomes": [
        {"step": 1, "at_ms": 0, "cause": "request", "record": "World('w1')", "action": "tick", "asked": true,
         "input": {"amount": 3, "roll": 4, "seed": 1}, "applied": true},
        {"step": 2, "at_ms": 0, "cause": "timer", "record": "World('w1')", "action": "settle", "applied": true},
        {"step": 3, "at_ms": 5, "cause": "request", "record": "World('w1')", "action": "close", "asked": true,
         "refused": {"status": 403, "code": "not_allowed"}}
      ],
      "records": [{"record": "World('w1')", "fields": {"phase": "Settled", "count": 7}}],
      "pending": [{"timer": "remind", "record": "World('w1')", "due_ms": 90000},
                  {"grant": "not run here", "record": "World('w1')"}],
      "trace_hash": "<hex>"
    }
  ],
  "summary": {
    "runs": 3,
    "moves": [{"asked": 0, "applied": 3, "refused": {}}, {"asked": 1, "applied": 1, "refused": {"not_allowed": 2}}],
    "records": [{"record": "World('w1')", "ends": [{"fields": {"phase": "Settled", "count": 7}, "runs": 2},
                                                    {"fields": {"phase": "Open", "count": 4}, "runs": 1}]}]
  }
}
```

- `as_of`: each actor the run read, named by its record as the route names it (the actor's entity root), with the log position it was read at. Every run starts from the same snapshot.
- `runs`: one per seed, in the order asked.
  - `outcomes` holds every asked move (`asked: true`, with its drawn `input`), and each follow-on (`intent`, `message`, `timer`, `module_answer`, `outside_answer`) on a record the caller may read at the end.
  - `refused.status` and `code` are what a real caller of that move would hear.
  - `records` holds the end state of each record the run touched that the caller may read, `fields` as GET of that record gives them.
  - `pending` holds timers and messages still due at the end, plus what a simulation does not run: `grant`, `to_other_app`, `give_up`, `make_minted`, named.
  - `trace_hash`: sha256 of the bundle, `as_of`, the request, the seed and the run's outcomes. The same seed on the same snapshot always gives the same hash.
- `summary` is general and computed from `runs` alone. `moves[i]` counts how asked move i ended across runs (applied, or refused by code). `records[*].ends` counts the distinct end `fields` across runs. A record a run did not reach, or that the caller may not read, is not counted.

### Errors

All have the shape `{"code": "<code>", ...}`, the API's usual refusal.

| status | code | when / extra fields |
|---|---|---|
| 400 | `bad_request` | `why`: malformed JSON, an unknown field, `seeds` and `seed_start` both given, a bad draw, a record or action the bundle does not declare, an input its schema refuses (per move, `move`: index) |
| 403 | `not_your_move` | `move`: index. `as` names another person and the caller may not read the app's grants, or a record that run reads, wholly |
| 403 | `not_allowed` | `bundle` names another bundle and the caller may not read proposals |
| 404 | `bundle_not_admitted` | `bundle` holds no admitting verdict in this app's store |
| 413 | `too_much` | `what`: `steps` (count x steps over the per-request budget, with `most`), `actors` (the run reaches more actors than one run's memory holds, with `most`), `answer` (over the reply cap) |
| 503 | `busy` | every simulation slot on the node is taken; ask again |
| 503 | `unavailable` | a fault kept it from its end; ask again (it changes nothing) |
| 503 | `modules_not_loaded` | `module`, `why`: a module the app declares did not load from what admission compiled of it, as serving would refuse that app's actors; asking again gives the same answer until the app is admitted again |
| 404/410 | `no_such`, `gone`, `no_bundle` | as every app route |

Determinism: a request's answer is a function of the snapshot (`as_of`), the bundle, the request and the seeds. Runs fan out over the node's simulation slots in parallel, and their order in `runs` is the request's.

Randomness, real versus simulated: a real move today has no random source. Its next state is a pure function of its records, its input, its principal and the commit's time. A minted id is a digest of the commit's key. Modules have no random source either. So in a simulation, randomness enters exactly where it enters a real move: as move inputs (and `at_ms`), drawn before the move from the run's seed. Every simulated move is a move that could be made for real with that input. An app that wants stochastic dynamics inside its own model (EventNode timers, SendToRecord messages) takes a seed as an input once (`{"draw": "seed"}`), keeps it in a record, and derives what it needs from it in its guards, effects or a pure module. Real and simulated runs then can't diverge. A kernel-given draw on every move (a `Ctx` value, from the commit's key) would be an IR vocabulary change with a version bump; not proposed here.

## 8. Inside the node: the route, the snapshot ask and the program

Three pieces, joined by two byte formats. Nothing else crosses between them.

**The snapshot ask (temper-kernel, `crates/temper-kernel/src/snapshot.rs`).** `SnapshotAsk` is an ask body (`to_bytes`/`from_bytes`, first byte `b's'`, as `asked.rs`'s `AskedMove` is `b'a'`) that any actor's move machine answers through `ShellsNode::ask(actor, body)` with `ActorSnapshot` bytes: the actor's position (none for an actor with no log yet) and its records whole, in the kernel's own encoding, which only `temper-simulate` decodes. It reads only: no log append, no stored decision, no dedup entry, no timer change. It is the only code that makes an `ActorSnapshot`, and nothing in temper-api reads inside it (the S-READ-01 clause): the API carries it as opaque bytes.

**The program (`crates/temper-simulate`, `pub fn answer(request: &[u8]) -> Vec<u8>`).** Pure: no I/O, no clock, no randomness but the seeds. `tools/temper-sim-app` becomes a thin bin whose `simulate` subcommand reads the request on standard input and writes the answer on standard output; its `run`/`replay` subcommands go (they were the hand-fed CLI). The request is JSON, written by temper-api:

```json
{
  "asked": {"moves": [...], "seeds": [...], "...": "the caller's body, verbatim"},
  "bundle": "<bundle hash>",
  "verdict": "<the serving VerdictRecord, as its text>",
  "artefacts": {"<file name the verdict's module lines name>": "<hex bytes>"},
  "principal": {"kind": "person", "id": "...", "acting_for": null, "agent_kind": "..."},
  "grants": "<hex of the control actor's ControlReply::Grants bytes, as it answered ControlRequest::Grants>",
  "now_ms": 0,
  "actors": {"<actor name as the authorizer gives it>": "<hex ActorSnapshot bytes>"},
  "subjects": {"<subject a move names by subject>": "<the id the tenant's log says it goes by>"},
  "issuer": "<the issuer the caller was verified under, or null>"
}
```

`principal` is the route's resolved caller in temper-ir's JSON form of a principal (`to_json(&Value::Principal(..))`: `kind` is `person` or `agent_for_person`, `agent_kind` only when it has one). `grants` is the control actor's own reply, untouched: the program reads it with `ControlReply::from_bytes` and gives each move `AdoptedGrants { position, grants }.authority_at(<the move's time>)`, as the read route does (`heard_grants_to_serve`). `now_ms` is the route's clock, the snapshot's time 0 for `at_ms`. `subjects` is each person a move's `User` input may name by subject (`{"subject": "<s>"}`, as given, in a literal or among a `one_of` draw's values: `temper_api::drawn::may_be`), found by the route before the program runs by the move route's step (`Subjects`), and counted with the actors against `READS_ONE_SIMULATION_MAKES`. Each run puts the id in place of what it fills (`temper_api::subject_named`, under `issuer`), decides the move on it and shows the input as drawn; a subject that step refuses (`subject_of_another_issuer`, `subject_not_named`) is that move's outcome in that run, a 400 before any step.

The answer is JSON, one of:

- `{"needs": ["<actor name>", ...]}`: the run reached actors the request did not carry. The route asks each for its snapshot and asks again with them added. The first ask carries no actors, so the program, not the route, decides which actors a request reaches (from its moves and their follow-ons).
- `{"status": 200, "body": {"code": "forecast", ...}}`, or any status and body of section 7's table: the route answers it as is.

Simulating as someone else has one gate, the route's, before any snapshot is asked: a move runs as another when `temper_api::runs_as` says so (a person runs as itself and its own agents; an agent only as itself, so its own person is another to it). Such a request needs the route's Cedar answer to "may this caller read the app's grants" (`MayRead { part: AppPart::Grants }`), or it is refused `not_your_move`, and each snapshot is then asked with the caller as its reader, answered `Withheld` (and so `not_your_move`) unless the caller may read every record of it whole. The program sends each record of its answer through the read authorizer for the caller. Another bundle (`asked.bundle`) is resolved by the route: it needs `MayRead`/AppReadProposals, then sends that bundle's verdict and artefacts.

**The route (temper-api, `POST /apps/{app}/simulations`).** A `Job::Simulate` whose turns are: the pointer (which bundle serves), the grants from the control log, the policy answers above, then `Turn::Simulate(request bytes)`, which the shell runs by `ShellsNode::simulate`; on `needs`, one `Turn::Ask` per named actor with `SnapshotAsk`, then `Turn::Simulate` again. The rounds end when the program answers anything but `needs`; an actor count past the run's memory bound ends them `413 too_much` (`what: actors`). `None` from the shell is `503 unavailable` or `busy`, as the shell says.

**The shell (temper-serve).** `ShellsNode::simulate` runs `temper-sim-app simulate` as a child process with the request on stdin, never on a serving thread (C-15): a fixed number of slots, each a child (one CPU each, the node's measured share; none free answers `busy`), killed past its time budget. temper-io gains a run-a-program-with-these-stdin-bytes call. The DST front (`scenarios/suite/front.rs`) calls `temper_simulate::answer` in process, so the scenario runs the same program.
