# temper-sim-app: one app's moves, run in memory

A what-if run of one Temper V2 app, for Axia's world simulation: from a snapshot of records, a list of moves on a
virtual clock goes through the one step (`temper_step::one_move::step`), the app's Cedar policy and the request's
grants, and every follow-on it leaves (intents, messages and how they ended, timers) runs as a node would run it. It
is a program outside the node, as admission is (C-15): it runs on no serving node and commits nothing.

A module call runs as a node runs it, by temper-wasm's own module runner on what admission compiled (the same engine,
fuel and inputs), and its answer comes to the move its spec names for that outcome, the first whose guard holds.

Nothing leaves: an outside call, and a calling module's door call, is refused unless the request names its destination
in `oracles`. An
oracle's answer is journaled as an input, so `replay` with the journal gives the same `trace_hash` with no call.

`checks/44-app-sim` holds it to a real node: the same verdict and the same moves must reach the same records and
the same refusals.

## Request

```json
{
  "bundle_hash": "<hex>", "bundle": "<the verdict directory admission wrote for that hash>",
  "snapshot": {"<Type>('<id>')": {"<field>": "<JSON as the read door gives it>"}},
  "grants": [{"subject": "subject-ann", "role": "owner"}],
  "clock_start_ms": 1764000000000, "seed": 1,
  "moves": [{"action": "write", "record": "Note('first')", "input": {"says": "hi"},
             "principal": {"subject": "subject-ann"}, "at_ms": 1764000001000}],
  "run_until_ms": 1764000030000,
  "oracles": {"<destination>": {"budget": 0}},
  "limits": {"steps": 1000, "oracle_cost": 0}
}
```

A principal is the person its `subject` names, or with a `client_id` that program as an agent acting for them, of the
`agent_kind` it names, as a node's door makes a caller: the agent holds its person's grants.

## Response

`outcomes[]`, one per move a caller asked (`"asked": true`) and per follow-on, each `applied` or `refused` with the
status and code a node's caller would hear; `final_records` by record, as the read door gives a record's `fields`;
`pending`, the messages and timers still due at `run_until_ms`; `trace_hash`; `journal`.

## CLI

- `temper-sim-app run <request.json>` prints the response.
- `temper-sim-app replay <request.json> <journal.jsonl>` prints the same `trace_hash`.
