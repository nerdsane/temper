# wire-way-in: a message between two actors, on running nodes

Recorded on 9 November 2026, at the commits named below. "Today" and "now" here mean then, and main has moved since: see `README.md` in this folder.

One agent, using Temper as a person would, from `docs/FIRST-RUN.md`, `docs/first-run/errands.qnt` and `tools/first-run/errands.sh`. Everything below is HTTP over TCP from a separate process to a running `temper-serve`, on a SeaweedFS bucket in docker (`chrislusf/seaweedfs@sha256:ccad23e1...`, version 4.53 `4ab66fb76`), the host's disk and the built admission, on `workspace-temper-v2-7`, 9 November 2026, about 18:45 to 19:00 UTC, whose load was between 41 and 112 on 16 threads. Keys were made for the run, in files, and never printed. The app, `errands`, is invented: an errand is sent to a desk, which is an actor of its own, so only a message reaches it, and the message's end comes back to the errand as its next move. A desk tidies itself by a timer.

What this wires: a node used to start the engine alone, and its event loop dropped `Event::Deliver`, so nothing a handler sent left its node (`docs/NOT-WIRED.md`, "The way in and the node"). Now `temperd_runtime::node::Node::start` starts the router and its transport, over mutual TLS under the operator's own authority, and `temper-serve` takes `--messaging <port>`, `--node-authority`, `--node-certificate` and `--node-key`, and won't start without them. `tools/first-run/node-keys.sh` makes a node's certificate for a run, under an authority made for that run.

## What ran, and where

| | |
|---|---|
| Commit | `e3832f8e`, the green below, with `temper-serve` and `temper-admission` from `cargo build --workspace` there |
| Model | `models/on-host/messages`, M-1 to M-5 and L-4 (`docs/MODELS.md`): at most once in the receiver, in log order, at or after the sender's position. Nothing new: it covers what a node now runs. Not run again here |
| Simulator | `a_quint_message_reaches_another_actor` (`scenarios/kernel/quint-apps/`), the app's own text through the one loader on the production machine, as a node's program is configured, under the seed's faults: three errands, each ending `Landed`, with a follow-on committed for each. Red at `cf2f99a5` seed 1, where the router drops what a handler sends: `3 errands were sent to Desk-d1 and no message landed`. Green at `e3832f8e`, seeds 0, 1 and 2, each twice, the same trace both times |
| One node | `tools/first-run/errands.sh`, its node killed with `kill -9` twice |
| Two nodes | by hand, below, on the bucket and verdict the one-node run left |

## One node, across kill -9

The answers, as the node gave them, with each record's actor, chain head and bundle left out:

| Asked | Answer |
|---|---|
| `temper-admission --bundle docs/first-run/errands.qnt --store <the app's store>` | `admission: admitted b8037d7500eb...`, verdict `1-1-6-0-3.verdict` |
| `POST /apps/<app>/bundles`, the same text | `200 {"position": 3, "nodes_confirmed": false}`: no node follows a deploy yet, as `NOT-WIRED.md` says |
| `POST .../Desk('front')/App.open_desk` | `200 {"position": 0, "mark": "recorded"}` |
| `POST .../Errand('first')/App.send {"desk":"front"}` | `200 {"position": 0, "mark": "recorded"}` |
| `GET .../Errand('first')`, at once | `200 {"position": 1, "fields": {"desk": "front", "status": "Landed", ...}}`: the message's end came back as the errand's move at position 1, 34 ms after it was sent |
| `GET .../Desk('front')` | `200 {"position": 1, "fields": {"taken": 1, "status": "Open", "tidied": false, "last_from": "an errand", ...}}` |
| `POST .../Desk('front')/App.take {"from":"a person"}`, ann asking it herself | `422 {"code": "guard", "why": "A desk takes an errand by a message."}` |
| `POST .../Errand('second')/App.send`, then `kill -9` at once | `200 {"position": 0, "mark": "recorded"}` |
| A new life. Its first try stopped itself on its bucket's start probe (`Failed("deadline elapsed")`), as a node does when the bucket is too slow, and `errands.sh` started it again | `serve: listening on :43123` |
| `GET .../Errand('second')` | `200 {"position": 1, "fields": {"status": "Landed", ...}}`: the next life sent it from the errand's commit, 30 s after the first life was killed |
| `GET .../Desk('front')` | `200 {"position": 3, "fields": {"taken": 2, "tidied": true, ...}}`: each errand taken once, and the desk's timer came due with nothing asking |

`errands.sh` ended 0. The node's own lines say the same: `Errand-first said Applied { position: 0 }`, `Errand-second said Applied { position: 0 }`, `Desk-front said Refused { reason: Guard { sentence: Sentence(A desk takes an errand by a message.) } }`, and no `message ... ended` line, which is what a node prints when a message ends in error.

## Two nodes

Nodes 1 and 2 as separate processes on the same bucket, with their own disks and the app's verdict, each with its Messaging port and the run's node certificate. Node 2 stopped itself three times on its bucket's start probe under this load and was started again. Then:

| Asked | Answer |
|---|---|
| `POST .../Desk('side')/App.open_desk`, to node 2 | `200 {"position": 0, "mark": "recorded"}`, and node 2's log: `Desk-side said Applied { position: 0 }` |
| `POST .../Errand('fourth')/App.send {"desk":"side"}`, to node 1 | `200 {"position": 0, "mark": "recorded"}`, and node 1's log: `Errand-fourth said Applied { position: 0 }` |
| `GET .../Errand('fourth')`, to node 1 | `200 {"position": 1, "fields": {"desk": "side", "status": "Landed", ...}}`, about 2.6 s after it was sent |
| `GET .../Desk('side')`, to node 2 | `200 {"position": 1, "fields": {"taken": 1, "status": "Open", ...}}`, chain head `43bfece9...` |
| `GET .../Desk('side')`, to node 1 | `200`, the same position, fields and chain head `43bfece9...` |

So one actor answered both nodes, and an errand held by node 1 reached a desk node 2 opened. Which way the hop went is not shown: `ss`, asked once the errand had landed for a socket from node 1's process to node 2's Messaging port, listed none, and nothing here says why. Neither node printed a `message ... ended` line.

An earlier try at this, before the script waited out a node's start probe, had node 2 stop before its desk was opened. The errand's message then ended at a desk that didn't exist, and the errand went to `"status":"Turned"`, its declared rejection path, which is what S-WORK-05 asks of a refusal.

## What did not run

- Not the full checks. At `de00532e`, a merge with main after the runs above, on the same workspace: `checks/44-serve-messages` (this run, by `errands.sh`, as a check), `44-serve-runs` and `44-vault-runs` each passed, and `a_quint_message_reaches_another_actor` passed seeds 0 to 2 twice at `5c834b74`, the merge before it. That merge took main's fix for finding 62, which explains the start-probe stops seen above, and those three checks ran with it.
- No fault but `kill -9` and a slow bucket: the simulator is where the faults are.
- More than two nodes, or nodes on two machines. No TLS on the HTTP way in, as `NOT-WIRED.md` says.
- An outside effect: no node-local work runs one yet (`NOT-WIRED.md`).
- `temperd-runtime --test messaging`, temperd's own tests over gRPC with mutual TLS on loopback.
