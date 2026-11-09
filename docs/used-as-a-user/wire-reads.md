# wire-reads: an app with children, used from outside

One agent, using a real `temper-serve` as a person or program would, for the rows `docs/NOT-WIRED.md` held about a child's id: a read of a child over HTTP and a page of its history, a conflict naming a child that holds a value, and a message to a child of another group. All of it ran on `workspace-temper-v2-8`, at `56568751`, on 9 November 2026 at about 19:09 UTC, with load between 90 and 137 on 16 threads. The app is invented for this: orders, each with lines in its own actor, a line's sku a unique key, and shipments whose move sends to a line. Its text is `GROUPS_SPEC` in `scenarios/read/real-app-inputs/groups.rs`, with its marked part written by the real generator (`checks/authoring-pilot/fill.rs`, built against the workspace's `temper-check`).

What ran: a real SeaweedFS in docker (`chrislusf/seaweedfs@sha256:ccad23e1...`) on loopback, the real `temper-admission` with its pinned tools writing the app's own store, and one `temper-serve` process on the real temperd runtime and real disk, killed with `kill -9` and started again on the same disk and bucket. Every request is `curl` from another process, under ES256 credentials from keys made there for the run by `tools/first-run/token.py`. No key or credential was printed. `ann` is a person; `agent` is a program acting for her, which the app's policy lets move orders and lets read nothing. The script is the one `checks/44-serve-runs` and `tools/first-run/run.sh` follow, with this app's requests in place of the notes app's.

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
| The same as `agent` | 409 `key_held`, no `by`, and `GET Line('o1.l1')` as `agent` is 403 | The holder is not named to one its door refuses |
| The same with the sku `green` | 200 | The conflict left nothing |
| `Shipment('s1')`'s `send_off` to `o3.l1`, then 10 s and a read of the line | 200, then `"status":"Placed"` | **The message never landed.** The bucket holds a wake for `...-Shipment-s1` and nothing more: this node has no Messaging, so what a handler sends leaves no node ("The way in and the node" in `docs/NOT-WIRED.md`). The simulator holds this one (`a_message_reaches_a_child_of_another_group`) and a real node does not yet |
| `GET Order('')`, `POST Order('')/App.open_order` | 404 `no_such_record`, 400 `invalid_id` | What no id is was absent, and a first move naming it refused by type, at this commit. Since then main's route refuses it as `undeclared_route` (b0999af1e, finding 58), which `what_is_no_id_is_no_outage` holds, and this work's own refusal of it went: not run again here |
| `GET` of an id of 1,025 bytes, past `RECORD_ID` | 404 `no_such_record` | The same, and the same since |
| An id of 300 bytes: read, `open_order`, read | 404, then 200 in `...-Order-_0d704c10...`, then 200 `"status":"Standing"` | An id past 96 bytes stands in its actor's name as its digest, so a real disk takes it: finding 59's id no longer becomes a file name |
| After `kill -9` and a new life: the lines, the 300-byte order, and `Order('o4')`'s `add_line` with the sku `red` | 200 each as before, and 409 `"by":"o1.l1"` | A later life reads the same logs and the same registry |

## The run, as it printed

Only what is long is shortened: `<300 o's>` and `<1025 o's>` stand for those ids, and `<run>` for the run's directory.

```text
$ temper-serve --listen :42823 --bucket run --data <run>/data   # pid 4161197
$ curl -X POST /tenants  # as platform
200 {"tenant":"eaca29d548843eae4646f3be4859ff31","log":"teaca29d548843eae4646f3be4859ff31-platform"}
$ curl -X POST /tenants/eaca29d548843eae4646f3be4859ff31/issuers  # as platform
200 {"position":0}
$ curl -X POST /apps  # as ann
200 {"app":"6f975a03c365100fee98037f396bc42","position":1}
$ temper-admission --bundle orders.qnt --store <run>/stores/teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-
admission: admitted 169afdf9a75a93094d986ae249e1cb0bb67d8686f60b1235429a659f15854442: <run>/stores/teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-/169afdf9a75a93094d986ae249e1cb0bb67d8686f60b1235429a659f15854442/1-1-6-0-3.verdict
exit 0
$ kill -9 4161197
$ temper-serve --listen :42823 --bucket run --data <run>/data --app teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42- 169afdf9a75a93094d986ae249e1cb0bb67d8686f60b1235429a659f15854442 <run>/stores/teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-/169afdf9a75a93094d986ae249e1cb0bb67d8686f60b1235429a659f15854442  # pid 4162149
$ curl -X POST /apps/6f975a03c365100fee98037f396bc42/bundles  # as ann
200 {"bundle":"169afdf9a75a93094d986ae249e1cb0bb67d8686f60b1235429a659f15854442","position":3,"nodes_confirmed":false}
$ curl -X POST /apps/6f975a03c365100fee98037f396bc42/tdata/Order('o1')/App.open_order  # as ann
200 {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Order-o1","position":0,"chain_head":"","bundle":"169afdf9a75a93094d986ae249e1cb0bb67d8686f60b1235429a659f15854442","mark":"recorded"}
$ curl -X POST /apps/6f975a03c365100fee98037f396bc42/tdata/Order('o1')/App.add_line  # as ann
200 {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Order-o1","position":1,"chain_head":"","bundle":"169afdf9a75a93094d986ae249e1cb0bb67d8686f60b1235429a659f15854442","mark":"recorded"}
$ curl -X GET /apps/6f975a03c365100fee98037f396bc42/tdata/Line('o1.l1')  # as ann
200 {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Order-o1","position":1,"chain_head":"86c3642a1dfd86f6fdbd8e8d64432307034b7e16ccb552f5ae1a6c7582424f4e","bundle":"169afdf9a75a93094d986ae249e1cb0bb67d8686f60b1235429a659f15854442","fields":{"sku":"red","status":"Placed","created":1794251366492,"updated":1794251366492}}
$ curl -X GET /apps/6f975a03c365100fee98037f396bc42/tdata/Line('o1.l1')/$history  # as ann
200 {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Order-o1","position":1,"bundle":"169afdf9a75a93094d986ae249e1cb0bb67d8686f60b1235429a659f15854442","moves":[{"position":1,"action":"add_line","time":1794251366492,"fields":{"sku":"red","status":"Placed","created":1794251366492,"updated":1794251366492}}],"next":null,"reach":{"since":1794251366492,"oldest":1},"end_of_window":false}
$ curl -X POST /apps/6f975a03c365100fee98037f396bc42/tdata/Line('o1.l1')/App.pack  # as ann
200 {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Order-o1","position":2,"chain_head":"","bundle":"169afdf9a75a93094d986ae249e1cb0bb67d8686f60b1235429a659f15854442","mark":"recorded"}
$ curl -X GET /apps/6f975a03c365100fee98037f396bc42/tdata/Line('o1.l1')  # as ann
200 {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Order-o1","position":2,"chain_head":"d116697448bb08f7f1ae6f5e27e959633601a78c3f9d9daf8ea80b1a756d8d21","bundle":"169afdf9a75a93094d986ae249e1cb0bb67d8686f60b1235429a659f15854442","fields":{"sku":"red","status":"Packed","created":1794251366492,"updated":1794251366845}}
$ curl -X GET /apps/6f975a03c365100fee98037f396bc42/tdata/Order('o1')/$history  # as ann
200 {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Order-o1","position":2,"bundle":"169afdf9a75a93094d986ae249e1cb0bb67d8686f60b1235429a659f15854442","moves":[{"position":0,"action":"open_order","time":1794251366223,"fields":{"status":"Standing","created":1794251366223,"updated":1794251366223}},{"position":1,"action":"add_line","time":1794251366492,"fields":{"status":"Standing","created":1794251366223,"updated":1794251366492}}],"next":null,"reach":{"since":1794251366223,"oldest":0},"end_of_window":false}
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
200 {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Order-_a59fc73a350919be3ba21edd929202df9cf2f3e8ef36a5c183b17ddb11fcca09","position":1,"chain_head":"9121717e8b961d3eea2b866143315b7adff9b233b3df8711f71c8adc0ab5a367","bundle":"169afdf9a75a93094d986ae249e1cb0bb67d8686f60b1235429a659f15854442","fields":{"sku":"blue","status":"Placed","created":1794251368020,"updated":1794251368020}}
$ curl -X GET /apps/6f975a03c365100fee98037f396bc42/tdata/Order('o1.b')  # as ann
200 {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Order-_a59fc73a350919be3ba21edd929202df9cf2f3e8ef36a5c183b17ddb11fcca09","position":1,"chain_head":"9121717e8b961d3eea2b866143315b7adff9b233b3df8711f71c8adc0ab5a367","bundle":"169afdf9a75a93094d986ae249e1cb0bb67d8686f60b1235429a659f15854442","fields":{"status":"Standing","created":1794251367847,"updated":1794251368020}}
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
200 {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Order-o3","position":1,"chain_head":"3c4d60c52f5395edaf53bc865d00ca77397fec2acf499cd43748599075161498","bundle":"169afdf9a75a93094d986ae249e1cb0bb67d8686f60b1235429a659f15854442","fields":{"sku":"yellow","status":"Placed","created":1794251369251,"updated":1794251369251}}
$ curl -X GET /apps/6f975a03c365100fee98037f396bc42/tdata/Shipment('s1')  # as ann
200 {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Shipment-s1","position":1,"chain_head":"fbff1ce63037fd494a254db6d86eb49539aed627fdb864b7859d2385d3d22a99","bundle":"169afdf9a75a93094d986ae249e1cb0bb67d8686f60b1235429a659f15854442","fields":{"status":"Sent","created":1794251369414,"updated":1794251369529}}
$ curl -X GET /apps/6f975a03c365100fee98037f396bc42/tdata/Order('')  # as ann
404 {"code":"no_such_record"}
$ curl -X POST /apps/6f975a03c365100fee98037f396bc42/tdata/Order('')/App.open_order  # as ann
400 {"code":"invalid_id"}
$ curl -X GET /apps/6f975a03c365100fee98037f396bc42/tdata/Order('<1025 o's>')  # as ann
404 {"code":"no_such_record"}
(the id above is 1025 bytes; the next three name one of 300 bytes)
$ curl -X GET /apps/6f975a03c365100fee98037f396bc42/tdata/Order('<300 o's>')  # as ann
404 {"code":"no_such_record"}
$ curl -X POST /apps/6f975a03c365100fee98037f396bc42/tdata/Order('<300 o's>')/App.open_order  # as ann
200 {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Order-_0d704c10080d07e82be4f1c94491b4122d8794197c043c2122ac534d367dcb48","position":0,"chain_head":"","bundle":"169afdf9a75a93094d986ae249e1cb0bb67d8686f60b1235429a659f15854442","mark":"recorded"}
$ curl -X GET /apps/6f975a03c365100fee98037f396bc42/tdata/Order('<300 o's>')  # as ann
200 {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Order-_0d704c10080d07e82be4f1c94491b4122d8794197c043c2122ac534d367dcb48","position":0,"chain_head":"6f920313d3c03a1fbad8786f9ccf81da7b71b1cc986e4f3b666b6cb32f9ad51f","bundle":"169afdf9a75a93094d986ae249e1cb0bb67d8686f60b1235429a659f15854442","fields":{"status":"Standing","created":1794251380513,"updated":1794251380513}}
$ kill -9 4162149
$ temper-serve --listen :42823 --bucket run --data <run>/data --app teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42- 169afdf9a75a93094d986ae249e1cb0bb67d8686f60b1235429a659f15854442 <run>/stores/teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-/169afdf9a75a93094d986ae249e1cb0bb67d8686f60b1235429a659f15854442  # pid 4163533
$ curl -X GET /apps/6f975a03c365100fee98037f396bc42/tdata/Line('o1.l1')  # as ann
200 {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Order-o1","position":2,"chain_head":"d116697448bb08f7f1ae6f5e27e959633601a78c3f9d9daf8ea80b1a756d8d21","bundle":"169afdf9a75a93094d986ae249e1cb0bb67d8686f60b1235429a659f15854442","fields":{"sku":"red","status":"Packed","created":1794251366492,"updated":1794251366845}}
$ curl -X GET /apps/6f975a03c365100fee98037f396bc42/tdata/Line('o1.b.l1')  # as ann
200 {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Order-_a59fc73a350919be3ba21edd929202df9cf2f3e8ef36a5c183b17ddb11fcca09","position":1,"chain_head":"9121717e8b961d3eea2b866143315b7adff9b233b3df8711f71c8adc0ab5a367","bundle":"169afdf9a75a93094d986ae249e1cb0bb67d8686f60b1235429a659f15854442","fields":{"sku":"blue","status":"Placed","created":1794251368020,"updated":1794251368020}}
$ curl -X POST /apps/6f975a03c365100fee98037f396bc42/tdata/Order('o4')/App.open_order  # as ann
200 {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Order-o4","position":0,"chain_head":"","bundle":"169afdf9a75a93094d986ae249e1cb0bb67d8686f60b1235429a659f15854442","mark":"recorded"}
$ curl -X POST /apps/6f975a03c365100fee98037f396bc42/tdata/Order('o4')/App.add_line  # as ann
409 {"code":"key_held","key":"by_sku","by":"o1.l1","refused_by":{"kind":"key_held","key":"by_sku","by":"o1.l1"},"would_pass":{"kind":"another_value_of_the_key"},"how_to_ask":{"kind":"no_decision_helps"},"words":"Refused by the unique key by_sku, whose value o1.l1 holds; another value of that key would pass. No decision would change this."}
$ curl -X GET /apps/6f975a03c365100fee98037f396bc42/tdata/Line('o3.l1')  # as ann
200 {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Order-o3","position":1,"chain_head":"3c4d60c52f5395edaf53bc865d00ca77397fec2acf499cd43748599075161498","bundle":"169afdf9a75a93094d986ae249e1cb0bb67d8686f60b1235429a659f15854442","fields":{"sku":"yellow","status":"Placed","created":1794251369251,"updated":1794251369251}}
$ curl -X GET /apps/6f975a03c365100fee98037f396bc42/tdata/Order('<300 o's>')  # as ann
200 {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Order-_0d704c10080d07e82be4f1c94491b4122d8794197c043c2122ac534d367dcb48","position":0,"chain_head":"6f920313d3c03a1fbad8786f9ccf81da7b71b1cc986e4f3b666b6cb32f9ad51f","bundle":"169afdf9a75a93094d986ae249e1cb0bb67d8686f60b1235429a659f15854442","fields":{"status":"Standing","created":1794251380513,"updated":1794251380513}}
$ kill -9 4163533
```

The bucket after it, by actor: `Order-o1` 6 objects, `Order-o2` 4, `Order-o3` 5, `Order-o4` 3, the two digests' 4 and 5, `Shipment-s1` 4, `registry-Line-by_sku` 7, `control` 8, and one `wake/.../Shipment-s1/1-1`.

## What did not run

- A message that lands on a real node: none can until a node has Messaging (messages-between-actors).
- Faults: this is one healthy node and a `kill -9`. The faults are the simulator's: the scenarios below, under the seed's faults.
- Two nodes, and a child whose group's actor lives on another node.
- A role or grant on a child: this app has no roles.

## The same in the simulator, at `56568751` and again at `7e4025de`, the merge this pushed

`a_child_is_reached_by_its_id`, `any_id_names_one_actor`, `a_conflict_names_the_child_that_holds_a_value`, `a_message_reaches_a_child_of_another_group`, `a_repeat_must_ask_what_its_first_asked`, `a_read_finds_only_the_record_it_names`, `a_commit_holds_each_follow_on_as_declared` and `a_read_is_decided_for_who_asks`: seeds 0 to 2, each twice, pass. 104 more scenarios of the folders that name a child or a route, seed 1: all pass but `an_app_is_described_from_what_it_serves`, which fails on `POST /apps/{app}/vault/{handle}`, whose `{handle}` it does not fill, a route this work does not touch. It was not run on main without this work. The `entity-groups` model passes at `default`, `small` and `long`, and each of its six rules taken out breaks what it keeps.

At `7e4025de` the eight ran again, seeds 0 to 2 each twice, after their reds were taken again over main's code at `68ed0021`, since main's change to this folder's `world.rs` had `groups.rs` change. They pass, and the 104 give the same answers as at `56568751`. The user's run above was not repeated at `7e4025de`.
