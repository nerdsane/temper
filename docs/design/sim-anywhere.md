# Simulate anywhere: one runtime what-if call for every app (unit 4)

Task: t-v2-sim-anywhere. Source: Rita's cue of 26 November 2026 (Steerflow `a Forum post`): expose temper-sim-app
as a general V2 capability for all apps, a live snapshot read from the node and a general runtime simulate call, so any
app or agent can run counterfactuals on temper-step, off the serving hot path (C-15). Callers hand-craft no files.

Status: design. The SPEC rows below are drafts, pending Rita's yes. Nothing here is built yet.

## 1. How it works today

- `tools/temper-sim-app` is a CLI outside the node. `run <request.json>` reads a verdict directory from disk (the
  bundle admission wrote, `serving_verdict` for this release), loads its modules through temper-wasm, and runs a list of
  moves on a virtual clock through the kernel's and the step's own functions: `move_of`, `asked_first` (Cedar before the
  step), `step` / `step_on_message`, `through_the_door` (Cedar on what the move wrote), and what a commit leaves (intents,
  messages and their answers, makes, timers, module calls with `guard_holds` picking the module's answer move). It commits
  nothing. A module's door call goes to an "oracle" the request names, at a URL with a key file the caller supplies, and
  each reply is journaled so `replay` gives the same `trace_hash` and calls nothing. `checks/44-app-sim` holds its
  records and refusals to a real node's for the same verdict and moves; `checks/44-app-sim-replay` holds replay.
- What it does not do (its own head says so): it never loads `snapshot`. The field is only hashed into the trace; every
  run starts from empty actors. It does not run the read door's check of what a guard reads of other records
  (`guard_may_read`), minted ids, outside calls, or read anything from a node.
- The only "snapshot" route is `tools/app-sim-snapshot/snapshot.py` (57ca59ebc4): it pages `GET /apps/{app}/tdata/{Set}`
  through the read door for its caller and writes a JSON file. The caller then hands that file, the verdict directory and
  the grants to the CLI. This is the hand-feeding Rita wants gone: three files, a per-set cut with no positions, the
  grants typed by hand (V2 has no grants read route), and data read under one caller's authority but run under grants
  the caller made up.
- The node's read side: each read asks one actor for one record (`ReadRequest`), and the record leaves only as an
  `AuthorizedRead` the one door mints for that caller at a named position (S-READ-01, `crates/temper-kernel/src/read.rs`).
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
  "replies": {"<destination>": [{"answered": {"status": 200, "body": "..."}}]}
}
```

- `moves`: what to try, in order of `at_ms` (milliseconds after the snapshot's time). Each runs as the caller, or, with
  `as`, as an agent acting for the caller's own person (a person may name its own agents and their kinds; an agent
  caller runs only as itself).
- `run_for_ms`: how far the virtual clock runs after the last move, so due timers fire.
- `bundle` (optional): an admitted bundle other than the one the app serves, such as a check-only proposal.
- `replies` (optional): what each destination answers a door call, in order: the caller's counterfactual of the
  outside world. A call with no stated reply hears `refused`.

### Who may call it (the Cedar decision)

Every decision is the app's own policy's, made by the kernel, and none is new vocabulary:

1. **Moves are the caller's own.** Each simulated move is decided by the app's Cedar policy for the caller (or the
   caller's own agent), under the grants the app's control log holds for them, exactly as the node decides it:
   `asked_first`, the guard's read check, the step, `through_the_door`. This is S-READ-03's rule for `POST /api/authorize`
   ("asks only about itself"), carried over time. A move as any other person is refused before anything runs
   (`not_your_move`).
2. **What the caller sees is the read door's.** The answer's records are minted by the one door for the caller, from the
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
  reaches them: first those the moves name (`actor_at_the_door`), then any a follow-on sends to. The program answers
  `needs: [actor, ...]` when a message or a make reaches an actor it was not given; the route reads those and runs the
  whole simulation again from the start with them (the run is a pure function of its inputs, so a re-run is the same
  run with more of the world). Each pass reads at least one new actor, so passes are bounded by actors read.

An actor's snapshot is record data that does not pass the door minted for the caller. It passes as an opaque value only
the machine makes (`ActorSnapshot`, no constructor elsewhere, no JSON form), which the route hands to the program and
never to an answer, as the operator's export is a surface that carries record data and is not a read surface
(S-READ-01). The program's answer is built only from what the door mints over its end state. This is the one change to
S-READ-01's list and is a protected change: it waits on Rita's yes (row R1 below).

A snapshot is one moment per actor, not one moment of the app, as every read over several actors is (S-READ-02): each
actor has its own log and no order runs across them (S-LOG-01).

### What it runs

The program's existing world, unchanged in what it decides: each move through `move_of`, `asked_first`, the guard's
read check (`guard_may_read`, added: the CLI skipped it), `step` or `step_on_message`, `through_the_door`; then what the
commit left, as the node delivers it (`crates/temper-kernel/src/commit/delivery.rs`): intents before messages, a
message's end back on its sender, makes, timers by due time on the virtual clock, module calls through temper-wasm's
`AppModules::run` with the node's fuel and limits, and the module answer's first move whose guard holds.

What cannot run is named in `pending`, never guessed: a grant, a move to another app, a give-up, a minted id. A module's
door call and an outside call never leave the node: they hear the request's stated reply for that destination, in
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
| No outside effect | a simulation is no one's act in the world: a real call would be an unjournaled effect (S-DOOR-12) and would spend a vault key no move authorized | door and outside calls hear only stated replies |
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
2. **A clinical schedule with a scoring module and a lab door.** "What if the dose moves to day 3": timers run 30
   virtual days in one call, the dosing module runs with its fuel, and the lab's door call hears the reply the request
   states (`replies`), so no lab is called and no vault key is spent. Each record's end is the minted one; the run's
   `as_of` names the actor's position it started from, so the team can say which data the forecast stood on.
3. **An agent that evolves its own app.** It proposes a bundle check-only, gets an admitting verdict, and asks the
   route to run the next week's usual moves on the live records under that bundle (`bundle`), before it deploys. It may,
   because the policy lets it read proposals; a stranger asking for the same bundle hears `not_allowed`. Records the new
   bundle reads differently show up as the step's own refusals in `outcomes`, not as a crash, because the program
   decides each move as a node would.

Each case needs nothing named for it: no per-app template, mode or list. The rule is the same in all three: the node
reads what the moves reach, runs the same decisions, and answers what the door lets the caller read.

## 4. Open questions for Rita

- **Moves as other people.** Axia's world simulation runs moves as several people. Under rule 1, a caller simulates only
  itself and its own agents. A next step that keeps the same guarantee: a caller whom the policy lets read the app's
  grants (`AppGrants`) and its whole sheet (the approver) may also simulate moves as people the grants name, since what
  their moves would do follows from facts that caller may already read. Not built until she says yes.
- **Row R1**, the node-side snapshot that carries record data outside the minted door, as the export does.

## 5. SPEC rows (drafts, pending Rita's yes)

- **S-READ-10 A simulation of a caller's own moves runs off the serving path and answers only what the door lets it
  read.** `POST /apps/{app}/simulations` runs the caller's own moves (and its own agents') on a snapshot the node reads
  itself (the bundle its pointer names or an admitted one the policy lets it read, the grants its control log holds,
  and each actor the run reaches at its current position, named in the answer), through the same decisions a node makes
  and the delivery it runs, in a process apart from serving; it appends nothing to any log and stores no decision; no
  door or outside call leaves; and its answer holds only what the read door mints for the caller over the run's end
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
   guard read check, mint the answer through the door, `replies` in place of oracles on the route path, `needs`.
4. **API** (`temper-api`): the route in `KERNEL_ROUTES`, `Job::Simulate`, the pointer, grants and snapshot asks,
   `Turn::Simulate` and its re-run on `needs`; `promises/routes.txt` regenerated.
5. **Serve** (`temper-serve`): the shell runs the program as a child with the bounds above.
6. **Simulator front** (`scenarios/suite/front.rs`, protected): `ShellsNode`'s new method runs the program's library in
   the simulated world. Held for Rita's yes, with R1 and S-READ-10.

Protected paths this plan touches: `scenarios/suite/front.rs`; S-READ-01 (R1) and the new S-READ-10 in SPEC.md; any line
in `crates/temper-sim/`. Everything else is new files or ordinary code under the push gate's checks.
