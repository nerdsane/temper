# wire-reads: an app with children, used from outside

Recorded on 9 November 2026, at the commits named below. "Today" and "now" here mean then, and main has moved since: see `README.md` in this folder.

One agent, using a running `temper-serve` as a person or program would, for the rows `docs/NOT-WIRED.md` held about a child's id: a read of a child over HTTP and a page of its history, a conflict naming a child that holds a value, and a message to a child of another group. The run below is at `c9899362`, on `workspace-temper-v2-4`, on 9 November 2026 at about 22:23 UTC. A first run at `56568751` on `workspace-temper-v2-8`, at 19:09 UTC, gave the same answers but two, said where below. The app is invented for this: orders, each with lines in its own actor, a line's sku a unique key, and shipments whose move sends to a line. Its text is `GROUPS_SPEC` in `scenarios/read/real-app-inputs/groups.rs`, with its marked part written by the pilot's generator (`checks/authoring-pilot/fill.rs`, built against the workspace's `temper-check`).

What ran: a SeaweedFS in docker (`chrislusf/seaweedfs@sha256:ccad23e1...`) on loopback, the built `temper-admission` with its pinned tools writing the app's own store, and one `temper-serve` process on the pinned temperd runtime and the host's disk, with Messaging under a node certificate from `tools/first-run/node-keys.sh`, killed with `kill -9` and started again on the same disk and bucket. Every request is `curl` from another process, under ES256 credentials from keys made there for the run by `tools/first-run/token.py`. No key or credential was printed. `ann` is a person; `agent` is a program acting for her, which the app's policy lets move orders and lets read nothing. The script follows `tools/first-run/run.sh` and `errands.sh`, with this app's requests in place of theirs.

## What it answered

| Asked | Answered | So |
|---|---|---|
| `GET Line('o1.l1')`, the line `Order('o1')`'s `add_line` made | 200 from the actor `...-Order-o1`, `"sku":"red","status":"Placed"` | A child is read by the id the wire gives it, from its order's actor. This was 404 `undeclared_route` before |
| `GET Line('o1.l1')/$history` | 200, one move, `add_line` at position 1 | A page of a child's history |
| `POST Line('o1.l1')/App.pack`, then a read | 200 at position 2 in `...-Order-o1`, then `"status":"Packed"` | A child's move by its id alone lands in its group's one log |
| `GET Line('o1.none')`, `GET Line('none.l1')`, `POST Line('o1.none')/App.pack` | 404 `no_such_record` each, the move's with its typed refusal | What no commit wrote is absent, whichever part is missing |
| `add_line` with the part `x.y` | 422 `effect` | A part with a dot makes no child |
| `Order('o1.b')`: open, a line `l1`, then `GET Line('o1.b.l1')` | 200 each, in `...-Order-_a59fc73a...`, `"sku":"blue"` | A root's id with a dot names its own actor, by its digest, and its line is its own |
| `Order('o2')`'s `add_line` with the sku `red`, as `ann` | 409 `key_held`, `"by":"o1.l1"` | A conflict names the child that holds the value, to one who may read it |
| The same as `agent` | 409 `key_held`, no `by`, and `GET Line('o1.l1')` as `agent` is 403 | The holder is not named to one its authorizer refuses |
| The same with the sku `green` | 200 | The conflict left nothing |
| `Shipment('s1')`'s `send_off` to `o3.l1`, then a read of the line | 200 at position 1, then `"status":"Packed"` in `...-Order-o3` at position 2, and `Shipment('s1')` at position 2, `"Sent"` | The message landed on the line, in its order's log, and its end came back to the shipment. At `56568751` the node had no Messaging and the line stayed `Placed` |
| `GET Order('')`, `POST Order('')/App.open_order`, a `GET` of an id of 1,025 bytes | 404 `undeclared_route` each | What is no id names no actor (main's route, b0999af1e). At `56568751` these were 404 `no_such_record` and 400 `invalid_id`, from this work's own refusal, since gone |
| An id of 300 bytes: read, `open_order`, read | 404, then 200 in `...-Order-ooo...o`, its whole id in the actor's name, then 200 `"status":"Standing"` | A long id stands in its actor's name as it is, and the node names its directory by a digest (finding 59's fix in the runtime) |
| An id of 1,000 bytes: `open_order`, read | 200 each, in `...-Order-_95e5f33e...` | Past 800 bytes an actor's name holds the id's digest, so the keys a bucket keeps of it stay inside S3's 1,024 bytes |
| After `kill -9` and a new life: the lines, both long orders, and `Order('o4')`'s `add_line` with the sku `red` | 200 each as before, `Line('o3.l1')` still `Packed`, and 409 `"by":"o1.l1"` | A later life reads the same logs and the same registry |

## The run, as it printed

Only what is long is shortened: `<300 o's>`, `<1000 o's>` and `<1025 o's>` stand for those ids, and `<run>` for the run's directory.

```text
$ temper-serve --listen :49472 --messaging :54679 --bucket run --data <run>/data   # pid 3149437
$ curl -X POST /tenants  # as platform
200 {"tenant":"eaca29d548843eae4646f3be4859ff31","log":"teaca29d548843eae4646f3be4859ff31-platform"}
$ curl -X POST /tenants/eaca29d548843eae4646f3be4859ff31/issuers  # as platform
200 {"position":0}
$ curl -X POST /apps  # as ann
200 {"app":"6f975a03c365100fee98037f396bc42","position":1}
$ temper-admission --bundle orders.qnt --store <run>/stores/teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-
admission: admitted 169afdf9a75a93094d986ae249e1cb0bb67d8686f60b1235429a659f15854442: <run>/stores/teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-/169afdf9a75a93094d986ae249e1cb0bb67d8686f60b1235429a659f15854442/1-1-6-0-4.verdict
exit 0
$ kill -9 3149437
$ temper-serve --listen :49472 --messaging :54679 --bucket run --data <run>/data --app teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42- 169afdf9a75a93094d986ae249e1cb0bb67d8686f60b1235429a659f15854442 <run>/stores/teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-/169afdf9a75a93094d986ae249e1cb0bb67d8686f60b1235429a659f15854442  # pid 3150176
$ curl -X POST /apps/6f975a03c365100fee98037f396bc42/bundles  # as ann
200 {"bundle":"169afdf9a75a93094d986ae249e1cb0bb67d8686f60b1235429a659f15854442","position":3,"nodes_confirmed":true}
$ curl -X POST /apps/6f975a03c365100fee98037f396bc42/tdata/Order('o1')/App.open_order  # as ann
200 {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Order-o1","position":0,"chain_head":"","bundle":"169afdf9a75a93094d986ae249e1cb0bb67d8686f60b1235429a659f15854442","mark":"recorded"}
$ curl -X POST /apps/6f975a03c365100fee98037f396bc42/tdata/Order('o1')/App.add_line  # as ann
200 {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Order-o1","position":1,"chain_head":"","bundle":"169afdf9a75a93094d986ae249e1cb0bb67d8686f60b1235429a659f15854442","mark":"recorded"}
$ curl -X GET /apps/6f975a03c365100fee98037f396bc42/tdata/Line('o1.l1')  # as ann
200 {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Order-o1","position":1,"chain_head":"a562e604b12a133b4c158f0c06a623985f99dcffdcd09766adb5785c1fec63bf","bundle":"169afdf9a75a93094d986ae249e1cb0bb67d8686f60b1235429a659f15854442","fields":{"created":1794263040325,"sku":"red","status":"Placed","updated":1794263040325}}
$ curl -X GET /apps/6f975a03c365100fee98037f396bc42/tdata/Line('o1.l1')/$history  # as ann
200 {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Order-o1","position":1,"bundle":"169afdf9a75a93094d986ae249e1cb0bb67d8686f60b1235429a659f15854442","moves":[{"position":1,"action":"add_line","time":1794263040325,"fields":{"created":1794263040325,"sku":"red","status":"Placed","updated":1794263040325}}],"next":null,"reach":{"since":1794263040325,"oldest":1},"end_of_window":false}
$ curl -X POST /apps/6f975a03c365100fee98037f396bc42/tdata/Line('o1.l1')/App.pack  # as ann
200 {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Order-o1","position":2,"chain_head":"","bundle":"169afdf9a75a93094d986ae249e1cb0bb67d8686f60b1235429a659f15854442","mark":"recorded"}
$ curl -X GET /apps/6f975a03c365100fee98037f396bc42/tdata/Line('o1.l1')  # as ann
200 {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Order-o1","position":2,"chain_head":"a70f79a560154867a7e2744354ac491bc49e3950344bb392c067d5cf66f39562","bundle":"169afdf9a75a93094d986ae249e1cb0bb67d8686f60b1235429a659f15854442","fields":{"created":1794263040325,"sku":"red","status":"Packed","updated":1794263040619}}
$ curl -X GET /apps/6f975a03c365100fee98037f396bc42/tdata/Order('o1')/$history  # as ann
200 {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Order-o1","position":2,"bundle":"169afdf9a75a93094d986ae249e1cb0bb67d8686f60b1235429a659f15854442","moves":[{"position":0,"action":"open_order","time":1794263040127,"fields":{"created":1794263040127,"status":"Standing","updated":1794263040127}},{"position":1,"action":"add_line","time":1794263040325,"fields":{"created":1794263040127,"status":"Standing","updated":1794263040325}}],"next":null,"reach":{"since":1794263040127,"oldest":0},"end_of_window":false}
$ curl -X GET /apps/6f975a03c365100fee98037f396bc42/tdata/Line('o1.none')  # as ann
404 {"code":"no_such_record"}
$ curl -X GET /apps/6f975a03c365100fee98037f396bc42/tdata/Line('none.l1')  # as ann
404 {"code":"no_such_record"}
$ curl -X POST /apps/6f975a03c365100fee98037f396bc42/tdata/Line('o1.none')/App.pack  # as ann
404 {"code":"no_such_record","refused_by":{"kind":"sources","action":"pack"},"would_pass":{"kind":"a_record_that_exists"},"how_to_ask":{"kind":"no_decision_helps"},"words":"Refused by where pack may start; a record that is there would pass. No decision would change this."}
$ curl -X POST /apps/6f975a03c365100fee98037f396bc42/tdata/Order('o1')/App.add_line  # as ann
422 {"code":"effect","why":"Line","refused_by":{"kind":"effect","action":"add_line","effect":"Line"},"would_pass":{"kind":"another_state"},"how_to_ask":{"kind":"no_decision_helps"},"words":"Refused by what add_line does to Line; the record in a state where that holds would pass. No decision would change this."}
$ curl -X POST /apps/6f975a03c365100fee98037f396bc42/tdata/Order('o1.b')/App.open_order  # as ann
200 {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Order-_a59fc73a350919be3ba21edd929202df9cf2f3e8ef36a5c183b17ddb11fcca09","position":0,"chain_head":"","bundle":"169afdf9a75a93094d986ae249e1cb0bb67d8686f60b1235429a659f15854442","mark":"recorded"}
$ curl -X POST /apps/6f975a03c365100fee98037f396bc42/tdata/Order('o1.b')/App.add_line  # as ann
200 {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Order-_a59fc73a350919be3ba21edd929202df9cf2f3e8ef36a5c183b17ddb11fcca09","position":1,"chain_head":"","bundle":"169afdf9a75a93094d986ae249e1cb0bb67d8686f60b1235429a659f15854442","mark":"recorded"}
$ curl -X GET /apps/6f975a03c365100fee98037f396bc42/tdata/Line('o1.b.l1')  # as ann
200 {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Order-_a59fc73a350919be3ba21edd929202df9cf2f3e8ef36a5c183b17ddb11fcca09","position":1,"chain_head":"afe0cd3836bc2eef16f8bf79d04e66eb22e71e1bd8475e86ba89ef8a2fda634d","bundle":"169afdf9a75a93094d986ae249e1cb0bb67d8686f60b1235429a659f15854442","fields":{"created":1794263041413,"sku":"blue","status":"Placed","updated":1794263041413}}
$ curl -X GET /apps/6f975a03c365100fee98037f396bc42/tdata/Order('o1.b')  # as ann
200 {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Order-_a59fc73a350919be3ba21edd929202df9cf2f3e8ef36a5c183b17ddb11fcca09","position":1,"chain_head":"afe0cd3836bc2eef16f8bf79d04e66eb22e71e1bd8475e86ba89ef8a2fda634d","bundle":"169afdf9a75a93094d986ae249e1cb0bb67d8686f60b1235429a659f15854442","fields":{"created":1794263041260,"status":"Standing","updated":1794263041413}}
$ curl -X POST /apps/6f975a03c365100fee98037f396bc42/tdata/Order('o2')/App.open_order  # as ann
200 {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Order-o2","position":0,"chain_head":"","bundle":"169afdf9a75a93094d986ae249e1cb0bb67d8686f60b1235429a659f15854442","mark":"recorded"}
$ curl -X POST /apps/6f975a03c365100fee98037f396bc42/tdata/Order('o2')/App.add_line  # as ann
409 {"code":"key_held","key":"by_sku","by":"o1.l1","refused_by":{"kind":"key_held","key":"by_sku","by":"o1.l1"},"would_pass":{"kind":"another_value_of_the_key"},"how_to_ask":{"kind":"no_decision_helps"},"words":"Refused by the unique key by_sku, whose value o1.l1 holds; another value of that key would pass. No decision would change this."}
$ curl -X POST /apps/6f975a03c365100fee98037f396bc42/tdata/Order('o2')/App.add_line  # as agent
409 {"code":"key_held","key":"by_sku","refused_by":{"kind":"key_held","key":"by_sku"},"would_pass":{"kind":"another_value_of_the_key"},"how_to_ask":{"kind":"no_decision_helps"},"words":"Refused by the unique key by_sku, whose value another record holds; another value of that key would pass. No decision would change this."}
$ curl -X POST /apps/6f975a03c365100fee98037f396bc42/tdata/Order('o2')/App.add_line  # as ann
200 {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Order-o2","position":1,"chain_head":"","bundle":"169afdf9a75a93094d986ae249e1cb0bb67d8686f60b1235429a659f15854442","mark":"recorded"}
$ curl -X GET /apps/6f975a03c365100fee98037f396bc42/tdata/Line('o1.l1')  # as agent
403 {"code":"not_allowed","refused_by":{"kind":"no_statement"},"would_pass":{"kind":"callers","who":[{"kind":"caller","name":"person","on_condition":false}]},"how_to_ask":{"kind":"no_decision_helps"},"words":"Refused by the app's policy, where no statement permits it; a person would pass. No decision would change this."}
$ curl -X POST /apps/6f975a03c365100fee98037f396bc42/tdata/Order('o3')/App.open_order  # as ann
200 {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Order-o3","position":0,"chain_head":"","bundle":"169afdf9a75a93094d986ae249e1cb0bb67d8686f60b1235429a659f15854442","mark":"recorded"}
$ curl -X POST /apps/6f975a03c365100fee98037f396bc42/tdata/Order('o3')/App.add_line  # as ann
200 {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Order-o3","position":1,"chain_head":"","bundle":"169afdf9a75a93094d986ae249e1cb0bb67d8686f60b1235429a659f15854442","mark":"recorded"}
$ curl -X POST /apps/6f975a03c365100fee98037f396bc42/tdata/Shipment('s1')/App.load_up  # as ann
200 {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Shipment-s1","position":0,"chain_head":"","bundle":"169afdf9a75a93094d986ae249e1cb0bb67d8686f60b1235429a659f15854442","mark":"recorded"}
$ curl -X POST /apps/6f975a03c365100fee98037f396bc42/tdata/Shipment('s1')/App.send_off  # as ann
200 {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Shipment-s1","position":1,"chain_head":"","bundle":"169afdf9a75a93094d986ae249e1cb0bb67d8686f60b1235429a659f15854442","mark":"recorded"}
$ curl -X GET /apps/6f975a03c365100fee98037f396bc42/tdata/Line('o3.l1')  # as ann
200 {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Order-o3","position":2,"chain_head":"c84a82fa2756de10573820d28aa03213a48ad32ff882487af73617e9a1715423","bundle":"169afdf9a75a93094d986ae249e1cb0bb67d8686f60b1235429a659f15854442","fields":{"created":1794263042319,"sku":"yellow","status":"Packed","updated":1794263042537}}
$ curl -X GET /apps/6f975a03c365100fee98037f396bc42/tdata/Order('o3')/$history  # as ann
200 {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Order-o3","position":2,"bundle":"169afdf9a75a93094d986ae249e1cb0bb67d8686f60b1235429a659f15854442","moves":[{"position":0,"action":"open_order","time":1794263042224,"fields":{"created":1794263042224,"status":"Standing","updated":1794263042224}},{"position":1,"action":"add_line","time":1794263042319,"fields":{"created":1794263042224,"status":"Standing","updated":1794263042319}}],"next":null,"reach":{"since":1794263042224,"oldest":0},"end_of_window":false}
$ curl -X GET /apps/6f975a03c365100fee98037f396bc42/tdata/Shipment('s1')  # as ann
200 {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Shipment-s1","position":2,"chain_head":"669b4656c8ab7959bb878d2802284a579a3b712e1971fab0605878084946ba3c","bundle":"169afdf9a75a93094d986ae249e1cb0bb67d8686f60b1235429a659f15854442","fields":{"created":1794263042447,"status":"Sent","updated":1794263042520}}
$ curl -X GET /apps/6f975a03c365100fee98037f396bc42/tdata/Order('')  # as ann
404 {"code":"undeclared_route","names":"GET /apps/6f975a03c365100fee98037f396bc42/tdata/Order('')"}
$ curl -X POST /apps/6f975a03c365100fee98037f396bc42/tdata/Order('')/App.open_order  # as ann
404 {"code":"undeclared_route","names":"POST /apps/6f975a03c365100fee98037f396bc42/tdata/Order('')/App.open_order"}
$ curl -X GET /apps/6f975a03c365100fee98037f396bc42/tdata/Order('<1025 o's>')  # as ann
404 {"code":"undeclared_route","names":"GET /apps/6f975a03c365100fee98037f396bc42/tdata/Order('<1025 o's>')"}
(the id above is 1025 bytes; the next three name one of 300 bytes)
$ curl -X GET /apps/6f975a03c365100fee98037f396bc42/tdata/Order('<300 o's>')  # as ann
404 {"code":"no_such_record"}
(the next two name one of 1000 bytes)
$ curl -X POST /apps/6f975a03c365100fee98037f396bc42/tdata/Order('<1000 o's>')/App.open_order  # as ann
200 {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Order-_95e5f33e95422b3ef84e8b4492d1e762b25396e29652f141be90f0b0851f7dcc","position":0,"chain_head":"","bundle":"169afdf9a75a93094d986ae249e1cb0bb67d8686f60b1235429a659f15854442","mark":"recorded"}
$ curl -X GET /apps/6f975a03c365100fee98037f396bc42/tdata/Order('<1000 o's>')  # as ann
200 {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Order-_95e5f33e95422b3ef84e8b4492d1e762b25396e29652f141be90f0b0851f7dcc","position":0,"chain_head":"dca82a606b5da37ec5687c75022f5750a673c3f96d2d73748da77165184a768a","bundle":"169afdf9a75a93094d986ae249e1cb0bb67d8686f60b1235429a659f15854442","fields":{"created":1794263043258,"status":"Standing","updated":1794263043258}}
$ curl -X POST /apps/6f975a03c365100fee98037f396bc42/tdata/Order('<300 o's>')/App.open_order  # as ann
200 {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Order-<300 o's>","position":0,"chain_head":"","bundle":"169afdf9a75a93094d986ae249e1cb0bb67d8686f60b1235429a659f15854442","mark":"recorded"}
$ curl -X GET /apps/6f975a03c365100fee98037f396bc42/tdata/Order('<300 o's>')  # as ann
200 {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Order-<300 o's>","position":0,"chain_head":"c03beba2b5eb6cd9c6a0bfecbccf70ebf118b7c85e001ce091b2cea813eff035","bundle":"169afdf9a75a93094d986ae249e1cb0bb67d8686f60b1235429a659f15854442","fields":{"created":1794263043532,"status":"Standing","updated":1794263043532}}
$ kill -9 3150176
$ temper-serve --listen :49472 --messaging :54679 --bucket run --data <run>/data --app teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42- 169afdf9a75a93094d986ae249e1cb0bb67d8686f60b1235429a659f15854442 <run>/stores/teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-/169afdf9a75a93094d986ae249e1cb0bb67d8686f60b1235429a659f15854442  # pid 3150916
$ curl -X GET /apps/6f975a03c365100fee98037f396bc42/tdata/Line('o1.l1')  # as ann
200 {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Order-o1","position":2,"chain_head":"a70f79a560154867a7e2744354ac491bc49e3950344bb392c067d5cf66f39562","bundle":"169afdf9a75a93094d986ae249e1cb0bb67d8686f60b1235429a659f15854442","fields":{"created":1794263040325,"sku":"red","status":"Packed","updated":1794263040619}}
$ curl -X GET /apps/6f975a03c365100fee98037f396bc42/tdata/Line('o1.b.l1')  # as ann
200 {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Order-_a59fc73a350919be3ba21edd929202df9cf2f3e8ef36a5c183b17ddb11fcca09","position":1,"chain_head":"afe0cd3836bc2eef16f8bf79d04e66eb22e71e1bd8475e86ba89ef8a2fda634d","bundle":"169afdf9a75a93094d986ae249e1cb0bb67d8686f60b1235429a659f15854442","fields":{"created":1794263041413,"sku":"blue","status":"Placed","updated":1794263041413}}
$ curl -X POST /apps/6f975a03c365100fee98037f396bc42/tdata/Order('o4')/App.open_order  # as ann
200 {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Order-o4","position":0,"chain_head":"","bundle":"169afdf9a75a93094d986ae249e1cb0bb67d8686f60b1235429a659f15854442","mark":"recorded"}
$ curl -X POST /apps/6f975a03c365100fee98037f396bc42/tdata/Order('o4')/App.add_line  # as ann
409 {"code":"key_held","key":"by_sku","by":"o1.l1","refused_by":{"kind":"key_held","key":"by_sku","by":"o1.l1"},"would_pass":{"kind":"another_value_of_the_key"},"how_to_ask":{"kind":"no_decision_helps"},"words":"Refused by the unique key by_sku, whose value o1.l1 holds; another value of that key would pass. No decision would change this."}
$ curl -X GET /apps/6f975a03c365100fee98037f396bc42/tdata/Line('o3.l1')  # as ann
200 {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Order-o3","position":2,"chain_head":"c84a82fa2756de10573820d28aa03213a48ad32ff882487af73617e9a1715423","bundle":"169afdf9a75a93094d986ae249e1cb0bb67d8686f60b1235429a659f15854442","fields":{"created":1794263042319,"sku":"yellow","status":"Packed","updated":1794263042537}}
$ curl -X GET /apps/6f975a03c365100fee98037f396bc42/tdata/Order('<300 o's>')  # as ann
200 {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Order-<300 o's>","position":0,"chain_head":"c03beba2b5eb6cd9c6a0bfecbccf70ebf118b7c85e001ce091b2cea813eff035","bundle":"169afdf9a75a93094d986ae249e1cb0bb67d8686f60b1235429a659f15854442","fields":{"created":1794263043532,"status":"Standing","updated":1794263043532}}
$ curl -X GET /apps/6f975a03c365100fee98037f396bc42/tdata/Order('<1000 o's>')  # as ann
200 {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Order-_95e5f33e95422b3ef84e8b4492d1e762b25396e29652f141be90f0b0851f7dcc","position":0,"chain_head":"dca82a606b5da37ec5687c75022f5750a673c3f96d2d73748da77165184a768a","bundle":"169afdf9a75a93094d986ae249e1cb0bb67d8686f60b1235429a659f15854442","fields":{"created":1794263043258,"status":"Standing","updated":1794263043258}}
$ kill -9 3150916
```

## What did not run

- Faults: this is one healthy node and a `kill -9`. The faults are the simulator's: the scenarios below, under the seed's faults.
- Two nodes, and a child whose group's actor lives on another node from the one that sends to it.
- A role or grant on a child: this app has no roles.
- An id of 801 to 1,024 bytes that only letters and digits make, by hand: the 1,000-byte one here is that, and `any_id_names_one_actor` makes one of 1,024.

## The same in the simulator

At `c9899362`, seeds 0 to 2 each twice, all pass: `a_child_is_reached_by_its_id`, `any_id_names_one_actor`, `a_conflict_names_the_child_that_holds_a_value`, `a_message_reaches_a_child_of_another_group`, `a_repeat_must_ask_what_its_first_asked`, `a_read_finds_only_the_record_it_names`, `a_commit_holds_each_follow_on_as_declared`, `a_read_is_decided_for_who_asks`, and main's `what_is_no_id_is_no_outage`, `a_program_id_that_is_no_text_is_no_person`, `a_long_id_is_kept_as_a_short_one` and `reads_and_guards_require_authorization`. At `56568751`, 104 more scenarios of the folders that name a child or a route, seed 1, all passed but `an_app_is_described_from_what_it_serves`, which fails on `POST /apps/{app}/vault/{handle}`, whose `{handle}` it does not fill, a route this work does not touch; those 104 were not run again at `c9899362`. The `entity-groups` model passes at `default`, `small` and `long`, and each of its six rules taken out breaks what it keeps.
