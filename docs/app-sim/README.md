# temper-sim-app: one app's moves, run in memory

A what-if run of one Temper V2 app, for Axia's world simulation: from a snapshot of records, a list of moves on a
virtual clock goes through the one step (`temper_step::one_move::step`), the app's Cedar policy and the request's
grants, and every follow-on it leaves (intents, messages and how they ended, timers) runs as a node would run it. It
is a program outside the node, as admission is (C-15): it runs on no serving node and commits nothing.

A module call runs as a node runs it, by temper-wasm's own module runner on what admission compiled (the same engine,
fuel and inputs), and its answer comes to the move its spec names for that outcome, the first whose guard holds.

Nothing leaves but a calling module's door call to a destination the request names in `oracles`, at the oracle's `url`
(by default where the app declares the destination), at most `budget` times, heard as a node's door tells a module. To a
destination that names no signing module the runner sends the call itself, as the module made it. To one that names a
signing module the call goes as a node's does: signed at send time by the app's own signer, at the virtual clock's
time, through the node's egress door over the bundle's own destinations, whose checks and reply scrub are the node's: it
goes only to the declared endpoint and reaches no private address, so an oracle whose `url` is elsewhere is refused it,
with nothing sent. The runner reads no vault and holds no key, so a signed destination that lists a key is refused `no_key`, with nothing
sent. Each reply is journaled with the call's `request_digest`, so `replay` with the journal gives the same
`trace_hash` and calls nothing, and refuses to go on where its journal holds no reply. Any other door call, and an outside
call, is refused. `checks/44-app-sim-replay` holds this.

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
  "oracles": {"<destination>": {"budget": 2, "url": "https://..."}},
  "limits": {"steps": 1000, "oracle_cost": 0}
}
```

A principal is the person its `subject` names, or with a `client_id` that program as an agent acting for them, of the
`agent_kind` it names, as a node's door makes a caller: the agent holds its person's grants. A principal's `issuer`, if
it names one, is the issuer it signs in under; a node keys a person by issuer and subject, so the same subject under
an issuer of its own is another person, whom the request's grants (the site's people) don't name.

`limits.steps` bounds how many steps the run takes; without it the run goes on until nothing is left to do.

## Response

`outcomes[]`, one per move a caller asked (`"asked": true`) and per follow-on, each `applied` or `refused` with the
status and code a node's caller would hear; `final_records` by record, as the read door gives a record's `fields`;
`pending`, the messages and timers still due at `run_until_ms`; `trace_hash`, sha256 over the request (its
`bundle_hash`, `snapshot`, `grants`, `clock_start_ms`, `seed` and `moves`), the journal and `final_records`, so two runs
that differ in any of them hash apart; `journal`.

## CLI

- `temper-sim-app run <request.json>` prints the response.
- `temper-sim-app replay <request.json> <journal.jsonl>` prints the same `trace_hash`.
