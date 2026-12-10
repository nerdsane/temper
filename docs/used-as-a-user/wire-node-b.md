# wire-node-b: rows of "On a node" in `docs/NOT-WIRED.md`, wired and used from outside

Recorded on 9 November 2026, at the commits named below. "Today" and "now" here mean then, and main has moved since: see `README.md` in this folder.

One agent, using Temper as a person and an agent would, by `tools/first-run/orders.sh` and the steps of `docs/FIRST-RUN.md`. Everything below is HTTP over TCP from `curl`, a separate process, to a running `temper-serve` on the pinned temperd runtime, with a SeaweedFS bucket in docker (`chrislusf/seaweedfs@sha256:ccad23e1...`, the digest `checks/44-serve-runs` pins), the host's disk and the built `temper-admission` with its pinned tools. It ran on `workspace-temper-v2-4`, on 9 November 2026 at about 20:05 UTC, at commit `2b2acc31`, and again at `36c46ea4`, the tree pushed with this file. Keys were made for the run, in files, and none was printed. The app is invented: `docs/first-run/orders.qnt`, an order whose `total` keeps a text form and a customer whose email is a unique key, with a statement that forbids an agent `pay`. Its marked part was written at run time by the pilot's generator (`checks/authoring-pilot/fill.rs`), as an author's tool does before proposing it.

## The rows, and the three steps of each

| Row | Model | Simulator, through the production API | Used from outside |
|---|---|---|---|
| `created_id`: a first move whose path names no id | None new. The id is a digest of the caller and its key (`created_id`), so two creates under one key are one key on one actor, which `log`'s one commit per key and S-COMMIT-03's rows (`claims` S-2, `policy-first`) hold, as `docs/MODELS.md` says | `a_create_with_no_id_gets_one_by_its_key`: red at `d45e66b8` (`undeclared_route`), green at `2b2acc31`, seeds 0 to 2, twice | `POST .../tdata/Order/App.place` with no id: 200 with `"id"`, the same key again `replayed` with the same id, another body under that key `key_conflict`, another person under that key another id |
| `Asking::wait_ms`: serve waits what a claim's task says | `claims`: a task's asks and a claim that waits | The task's waits run in `scenarios/read/real-app-inputs/world.rs`, a shell of the harness, in `a_value_is_claimed_through_the_route`. No scenario runs `temper-serve`'s own shell. The line in `temper-serve` is main's, from another builder: this push only moves its row | Four first moves at once on `Customer('racer')`, one email: one 200, and three waited 60.2 s, the claim check's period, then heard `record_exists` |
| A refused page says why (S-POLICY-06), from the row "What a refusal says beyond a move and a read" | `policy-first` (decision 99: the policy decides first) and `stream` (a page is decided when it goes) | `a_refused_page_says_why`: red at `d45e66b8` (`{"code":"not_allowed"}` alone), green at `2b2acc31`, seeds 0 to 2, twice | An agent's `$history` of an order: 403 with `refused_by`, `would_pass` and `words`, as its read says. No credential: 401 |
| `field_to_json` on the way out (S-IR-06), read-authorization's row | None: a pure form, no state | `a_read_gives_what_a_move_takes`, written here, is the DST check of read-authorization's code (`bea70699`, `2442fa37`): red at `d45e66b8` and `599358fd`, green on their code at `2b2acc31`, seeds 0 to 2, twice | `total` reads as `"123456789012345678901234567890"`, in a read, a selected read and a page, and what a read gave goes back into `adjust`. A number there is `bad_input` |

With these, the OpenAPI document says a kept field is a string of digits in a move's input and in a read's row, and describes the no-id path as a first move (`x-temper-first-move`), and `$metadata` binds that action to the collection. That is this push's code, with the route.

## What it answered

The run, as `tools/first-run/orders.sh` printed it at `2b2acc31`, with each line cut at 330 characters and the two description bodies left out where the lines after them say what they held. It ran again at `36c46ea4`, main merged in, at about 20:21 UTC on the same workspace, and every request got the same status as here, but that another of the four racers was the one that committed.

```text
run directory run-200524, bucket orders on SeaweedFS at docker.io/chrislusf/seaweedfs@sha256:ccad23e18639c8b98cee17e7100b95830a06077b56d8e5b006d6dcf8ec5e94a0
$ fill docs/first-run/orders.qnt  # the loader read: moves=4 moves_with_modules=0 rules=0
$ temper-serve --listen :43286 --bucket orders    # pid 2260516
$ curl -X POST /tenants  # as platform, key orders-1
200 (0.023462 s) {"tenant":"eaca29d548843eae4646f3be4859ff31","log":"teaca29d548843eae4646f3be4859ff31-platform"}
$ curl -X POST /tenants/eaca29d548843eae4646f3be4859ff31/issuers  # as platform, key orders-2
200 (0.135492 s) {"position":0}
$ curl -X POST /apps  # as ann, key orders-3
200 (0.150119 s) {"app":"6f975a03c365100fee98037f396bc42","position":1}
$ curl -X POST /apps  # as ann, key orders-4
200 (0.112014 s) {"app":"ede208a4adf2cf6fe88350b08f783444","position":3}
$ temper-admission --bundle orders.qnt --store stores/teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-
admission: admitted b97b0db5f06b0b237ddc5d6af11fedbd860c6bd26956dd1a03a08f8fd97d4a2c: stores/teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-/<hash>/1-1-6-0-4.verdict
$ temper-admission --bundle orders.qnt --store stores/teaca29d548843eae4646f3be4859ff31-aede208a4adf2cf6fe88350b08f783444-
admission: admitted b97b0db5f06b0b237ddc5d6af11fedbd860c6bd26956dd1a03a08f8fd97d4a2c: stores/teaca29d548843eae4646f3be4859ff31-aede208a4adf2cf6fe88350b08f783444-/<hash>/1-1-6-0-4.verdict
$ kill -9 2260516
$ temper-serve --listen :43286 --bucket orders --app teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42- b97b0db5f06b0b237ddc5d6af11fedbd860c6bd26956dd1a03a08f8fd97d4a2c stores/teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-/<hash> --app teaca29d548843eae4646f3be4859ff31-aede208a4adf2cf6fe88
$ curl -X POST /apps/6f975a03c365100fee98037f396bc42/bundles  # as ann, key orders-5
200 (0.296132 s) {"bundle":"b97b0db5f06b0b237ddc5d6af11fedbd860c6bd26956dd1a03a08f8fd97d4a2c","position":3,"nodes_confirmed":true}
$ curl -X POST /apps/ede208a4adf2cf6fe88350b08f783444/bundles  # as ann, key orders-6
200 (0.204082 s) {"bundle":"b97b0db5f06b0b237ddc5d6af11fedbd860c6bd26956dd1a03a08f8fd97d4a2c","position":3,"nodes_confirmed":true}
---- a create that names no id, and what its receipt says ----
$ curl -X POST /apps/6f975a03c365100fee98037f396bc42/tdata/Order/App.place  # as ann, key first-order
200 (0.164648 s) {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Order-9615c237d0d58c0870c4eb52271d1a38dc1244c96f7fe1fc3bcfa390b5f4aabc","position":0,"chain_head":"","bundle":"b97b0db5f06b0b237ddc5d6af11fedbd860c6bd26956dd1a03a08f8fd97d4a2c","mark":"recorded","id":"9615c237d0d58c0870c4eb52271d1a38dc
$ curl -X POST /apps/6f975a03c365100fee98037f396bc42/tdata/Order/App.place  # as ann, key first-order
200 (0.061623 s) {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Order-9615c237d0d58c0870c4eb52271d1a38dc1244c96f7fe1fc3bcfa390b5f4aabc","position":0,"chain_head":"","bundle":"b97b0db5f06b0b237ddc5d6af11fedbd860c6bd26956dd1a03a08f8fd97d4a2c","mark":"replayed","id":"9615c237d0d58c0870c4eb52271d1a38dc
$ curl -X POST /apps/6f975a03c365100fee98037f396bc42/tdata/Order/App.place  # as ann, key first-order
409 (0.067055 s) {"code":"key_conflict","refused_by":{"kind":"request"},"would_pass":{"kind":"another_key"},"how_to_ask":{"kind":"no_decision_helps"},"words":"Refused by what the request carried; another idempotency key would pass. No decision would change this."}
$ curl -X POST /apps/6f975a03c365100fee98037f396bc42/tdata/Order/App.place  # as bea, key first-order
200 (0.159099 s) {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Order-5a61ac56308c011ea5476050614745430b6dc0ab4eaf9cb096d614e29fa125a8","position":0,"chain_head":"","bundle":"b97b0db5f06b0b237ddc5d6af11fedbd860c6bd26956dd1a03a08f8fd97d4a2c","mark":"recorded","id":"5a61ac56308c011ea5476050614745430b
$ curl -X POST /apps/6f975a03c365100fee98037f396bc42/tdata/Order/App.place  # as ann, key second-order
200 (0.137593 s) {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Order-0c5875fbf5adac4cef035203c1ccc510c538e60da3e02eec5cba75592edcaab9","position":0,"chain_head":"","bundle":"b97b0db5f06b0b237ddc5d6af11fedbd860c6bd26956dd1a03a08f8fd97d4a2c","mark":"recorded","id":"0c5875fbf5adac4cef035203c1ccc510c5
$ curl -X POST /apps/6f975a03c365100fee98037f396bc42/tdata/Order/App.adjust  # as ann, key orders-12
404 (0.039164 s) {"code":"no_such_record","refused_by":{"kind":"sources","action":"adjust"},"would_pass":{"kind":"a_record_that_exists"},"how_to_ask":{"kind":"no_decision_helps"},"words":"Refused by where adjust may start; a record that is there would pass. No decision would change this."}
$ curl -X POST /apps/6f975a03c365100fee98037f396bc42/tdata/Nothing/App.place  # as ann, key orders-13
403 (0.052445 s) {"code":"action_of_another_set","names":"place"}
---- a kept text form, and sending back what a read gave ----
$ curl -X GET /apps/6f975a03c365100fee98037f396bc42/tdata/Order('9615c237d0d58c0870c4eb52271d1a38dc1244c96f7fe1fc3bcfa390b5f4aabc')  # as ann, key orders-14
200 (0.063625 s) {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Order-9615c237d0d58c0870c4eb52271d1a38dc1244c96f7fe1fc3bcfa390b5f4aabc","position":0,"chain_head":"bad59136d2dee5b5cce436c39d520cca8fd7e9995f4e9f7a83ace9712539bfc7","bundle":"b97b0db5f06b0b237ddc5d6af11fedbd860c6bd26956dd1a03a08f8fd97d
$ curl -X GET /apps/6f975a03c365100fee98037f396bc42/tdata/Order('9615c237d0d58c0870c4eb52271d1a38dc1244c96f7fe1fc3bcfa390b5f4aabc')?$select=total  # as ann, key orders-15
200 (0.100932 s) {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Order-9615c237d0d58c0870c4eb52271d1a38dc1244c96f7fe1fc3bcfa390b5f4aabc","position":0,"chain_head":"bad59136d2dee5b5cce436c39d520cca8fd7e9995f4e9f7a83ace9712539bfc7","bundle":"b97b0db5f06b0b237ddc5d6af11fedbd860c6bd26956dd1a03a08f8fd97d
$ curl -X POST /apps/6f975a03c365100fee98037f396bc42/tdata/Order('9615c237d0d58c0870c4eb52271d1a38dc1244c96f7fe1fc3bcfa390b5f4aabc')/App.adjust  # as ann, key orders-16
200 (0.061462 s) {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Order-9615c237d0d58c0870c4eb52271d1a38dc1244c96f7fe1fc3bcfa390b5f4aabc","position":1,"chain_head":"","bundle":"b97b0db5f06b0b237ddc5d6af11fedbd860c6bd26956dd1a03a08f8fd97d4a2c","mark":"recorded"}
$ curl -X POST /apps/6f975a03c365100fee98037f396bc42/tdata/Order('9615c237d0d58c0870c4eb52271d1a38dc1244c96f7fe1fc3bcfa390b5f4aabc')/App.adjust  # as ann, key orders-17
400 (0.032497 s) {"code":"bad_input","why":"InputRefusal { key: \"total\", reason: WrongType }","refused_by":{"kind":"input","action":"adjust","key":"total","problem":"wrong_type"},"would_pass":{"kind":"input_its_schema_takes"},"how_to_ask":{"kind":"no_decision_helps"},"words":"Refused by the input of adjust at total: its value 
$ curl -X GET /apps/6f975a03c365100fee98037f396bc42/tdata/Order('9615c237d0d58c0870c4eb52271d1a38dc1244c96f7fe1fc3bcfa390b5f4aabc')  # as ann, key orders-18
200 (0.048500 s) {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Order-9615c237d0d58c0870c4eb52271d1a38dc1244c96f7fe1fc3bcfa390b5f4aabc","position":1,"chain_head":"c5282d59c30fa74e362445ba3f58c32c3d2d79a3069125bdd85a40ec621cb517","bundle":"b97b0db5f06b0b237ddc5d6af11fedbd860c6bd26956dd1a03a08f8fd97d
$ curl -X GET /apps/6f975a03c365100fee98037f396bc42/tdata/Order('9615c237d0d58c0870c4eb52271d1a38dc1244c96f7fe1fc3bcfa390b5f4aabc')/$history  # as ann, key orders-19
200 (0.077844 s) {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Order-9615c237d0d58c0870c4eb52271d1a38dc1244c96f7fe1fc3bcfa390b5f4aabc","position":1,"bundle":"b97b0db5f06b0b237ddc5d6af11fedbd860c6bd26956dd1a03a08f8fd97d4a2c","moves":[{"position":0,"action":"place","time":1794254773636,"fields":{"cr
$ curl -X GET /apps/6f975a03c365100fee98037f396bc42/openapi.json  # as ann, key orders-20
openapi: paths of Order: ['/tdata/Order', "/tdata/Order('{id}')", "/tdata/Order('{id}')/App.adjust", "/tdata/Order('{id}')/App.pay", "/tdata/Order('{id}')/App.place", '/tdata/Order/App.place']
openapi: a move's total: {'type': 'string', 'pattern': '^-?[0-9]+$'} due: {'type': 'integer'}
openapi: a read's total: {'type': 'string', 'pattern': '^-?[0-9]+$'}
openapi: the no-id path is a first move: True adjust has one: False
$ curl -X GET /apps/6f975a03c365100fee98037f396bc42/$metadata  # as ann, key orders-21
metadata: <Action Name="place" IsBound="true"><Parameter Name="bindingParameter" Type="Collection(App.Order)"/><Parameter Name="due" Type="Edm.Int64"/><Parameter Name="label" Type="Edm.String"/><Parameter Name="total" Type="Edm.Decimal"/></Action>---- what a refused caller hears, of a read and of a page ----
$ curl -X GET /apps/6f975a03c365100fee98037f396bc42/tdata/Order('9615c237d0d58c0870c4eb52271d1a38dc1244c96f7fe1fc3bcfa390b5f4aabc')  # as agent, key orders-22
403 (0.046856 s) {"code":"not_allowed","refused_by":{"kind":"no_statement"},"would_pass":{"kind":"callers","who":[{"kind":"caller","name":"person","on_condition":false}]},"how_to_ask":{"kind":"no_decision_helps"},"words":"Refused by the app's policy, where no statement permits it; a person would pass. No decision would change th
$ curl -X GET /apps/6f975a03c365100fee98037f396bc42/tdata/Order('9615c237d0d58c0870c4eb52271d1a38dc1244c96f7fe1fc3bcfa390b5f4aabc')/$history  # as agent, key orders-23
403 (0.059968 s) {"code":"not_allowed","refused_by":{"kind":"no_statement"},"would_pass":{"kind":"callers","who":[{"kind":"caller","name":"person","on_condition":false}]},"how_to_ask":{"kind":"no_decision_helps"},"words":"Refused by the app's policy, where no statement permits it; a person would pass. No decision would change th
$ curl -X GET /apps/6f975a03c365100fee98037f396bc42/tdata/Order('9615c237d0d58c0870c4eb52271d1a38dc1244c96f7fe1fc3bcfa390b5f4aabc')/$history  # as none, key orders-24
401 (0.004150 s) {"code":"no_credential"}
---- a statement's name is its app's ----
$ curl -X POST /apps/6f975a03c365100fee98037f396bc42/tdata/Order('9615c237d0d58c0870c4eb52271d1a38dc1244c96f7fe1fc3bcfa390b5f4aabc')/App.pay  # as agent, key orders-25
403 (0.049697 s) {"code":"not_allowed","refused_by":{"kind":"statement","name":"statement_4014c25ca2742693daf5dc1a3931607a9767fa830cf8fac8d3a131a5323a9417"},"would_pass":{"kind":"nothing"},"how_to_ask":{"kind":"no_decision_helps"},"words":"Refused by the statement statement_4014c25ca2742693daf5dc1a3931607a9767fa830cf8fac8d3a131a
$ curl -X POST /apps/ede208a4adf2cf6fe88350b08f783444/tdata/Order('in-b')/App.place  # as ann, key orders-26
200 (0.139548 s) {"actor":"teaca29d548843eae4646f3be4859ff31-aede208a4adf2cf6fe88350b08f783444-Order-in-b","position":0,"chain_head":"","bundle":"b97b0db5f06b0b237ddc5d6af11fedbd860c6bd26956dd1a03a08f8fd97d4a2c","mark":"recorded"}
$ curl -X POST /apps/ede208a4adf2cf6fe88350b08f783444/tdata/Order('in-b')/App.pay  # as agent, key orders-27
403 (0.079380 s) {"code":"not_allowed","refused_by":{"kind":"statement","name":"statement_251282155410fae54589c8abb98928ef3fa69d6c08db6eba38991c547099e1f8"},"would_pass":{"kind":"nothing"},"how_to_ask":{"kind":"no_decision_helps"},"words":"Refused by the statement statement_251282155410fae54589c8abb98928ef3fa69d6c08db6eba38991c5
$ curl -X POST /apps/6f975a03c365100fee98037f396bc42/tdata/Order('9615c237d0d58c0870c4eb52271d1a38dc1244c96f7fe1fc3bcfa390b5f4aabc')/App.adjust  # as agent, key orders-28
200 (0.081756 s) {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Order-9615c237d0d58c0870c4eb52271d1a38dc1244c96f7fe1fc3bcfa390b5f4aabc","position":2,"chain_head":"","bundle":"b97b0db5f06b0b237ddc5d6af11fedbd860c6bd26956dd1a03a08f8fd97d4a2c","mark":"recorded"}
---- a unique value, with no id, and a race for one that waits ----
$ curl -X POST /apps/6f975a03c365100fee98037f396bc42/tdata/Customer/App.sign_up  # as ann, key orders-29
200 (0.274458 s) {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Customer-0f470a11ac42b00fe7a199ca7247d54f7b890ad806895d0e0c5e6071c238c500","position":0,"chain_head":"","bundle":"b97b0db5f06b0b237ddc5d6af11fedbd860c6bd26956dd1a03a08f8fd97d4a2c","mark":"recorded","id":"0f470a11ac42b00fe7a199ca7247d54
$ curl -X POST /apps/6f975a03c365100fee98037f396bc42/tdata/Customer/App.sign_up  # as ann, key orders-30
409 (0.163674 s) {"code":"key_held","key":"by_email","by":"0f470a11ac42b00fe7a199ca7247d54f7b890ad806895d0e0c5e6071c238c500","refused_by":{"kind":"key_held","key":"by_email","by":"0f470a11ac42b00fe7a199ca7247d54f7b890ad806895d0e0c5e6071c238c500"},"would_pass":{"kind":"another_value_of_the_key"},"how_to_ask":{"kind":"no_decision_
$ curl -X POST /apps/6f975a03c365100fee98037f396bc42/tdata/Customer('racer')/App.sign_up  # as ann, key race-1
409 (60.189986 s) {"code":"record_exists","refused_by":{"kind":"sources","action":"sign_up"},"would_pass":{"kind":"an_absent_record"},"how_to_ask":{"kind":"no_decision_helps"},"words":"Refused by where sign_up may start; a record that is not there yet would pass. No decision would change this."}
$ curl -X POST /apps/6f975a03c365100fee98037f396bc42/tdata/Customer('racer')/App.sign_up  # as ann, key race-2
200 (0.213839 s) {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Customer-racer","position":0,"chain_head":"","bundle":"b97b0db5f06b0b237ddc5d6af11fedbd860c6bd26956dd1a03a08f8fd97d4a2c","mark":"recorded"}
$ curl -X POST /apps/6f975a03c365100fee98037f396bc42/tdata/Customer('racer')/App.sign_up  # as ann, key race-3
409 (60.204990 s) {"code":"record_exists","refused_by":{"kind":"sources","action":"sign_up"},"would_pass":{"kind":"an_absent_record"},"how_to_ask":{"kind":"no_decision_helps"},"words":"Refused by where sign_up may start; a record that is not there yet would pass. No decision would change this."}
$ curl -X POST /apps/6f975a03c365100fee98037f396bc42/tdata/Customer('racer')/App.sign_up  # as ann, key race-4
409 (60.188500 s) {"code":"record_exists","refused_by":{"kind":"sources","action":"sign_up"},"would_pass":{"kind":"an_absent_record"},"how_to_ask":{"kind":"no_decision_helps"},"words":"Refused by where sign_up may start; a record that is not there yet would pass. No decision would change this."}
$ curl -X GET /apps/6f975a03c365100fee98037f396bc42/tdata/Customer('racer')  # as ann, key orders-31
200 (0.080915 s) {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Customer-racer","position":0,"chain_head":"fcf02488a847cb7aaf702790e73bfa59919d8ef38e1bf5906d48d08a64c57956","bundle":"b97b0db5f06b0b237ddc5d6af11fedbd860c6bd26956dd1a03a08f8fd97d4a2c","fields":{"created":1794254779335,"email":"race@fi
---- the node dies, and comes back on the same disk and bucket ----
$ kill -9 2262574
$ temper-serve --listen :43286 --bucket orders --app teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42- b97b0db5f06b0b237ddc5d6af11fedbd860c6bd26956dd1a03a08f8fd97d4a2c stores/teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-/<hash> --app teaca29d548843eae4646f3be4859ff31-aede208a4adf2cf6fe88
$ curl -X GET /apps/6f975a03c365100fee98037f396bc42/tdata/Order('9615c237d0d58c0870c4eb52271d1a38dc1244c96f7fe1fc3bcfa390b5f4aabc')  # as ann, key orders-32
200 (0.327681 s) {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Order-9615c237d0d58c0870c4eb52271d1a38dc1244c96f7fe1fc3bcfa390b5f4aabc","position":2,"chain_head":"7533a5879e08ad77e04b24600901aace00ee8a29e95453eec1a72457ef76b4b2","bundle":"b97b0db5f06b0b237ddc5d6af11fedbd860c6bd26956dd1a03a08f8fd97d
$ curl -X POST /apps/6f975a03c365100fee98037f396bc42/tdata/Order/App.place  # as ann, key first-order
200 (0.052356 s) {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Order-9615c237d0d58c0870c4eb52271d1a38dc1244c96f7fe1fc3bcfa390b5f4aabc","position":0,"chain_head":"","bundle":"b97b0db5f06b0b237ddc5d6af11fedbd860c6bd26956dd1a03a08f8fd97d4a2c","mark":"replayed","id":"9615c237d0d58c0870c4eb52271d1a38dc
$ curl -X GET /apps/6f975a03c365100fee98037f396bc42/tdata/Order('9615c237d0d58c0870c4eb52271d1a38dc1244c96f7fe1fc3bcfa390b5f4aabc')/$history  # as ann, key orders-34
200 (0.049741 s) {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Order-9615c237d0d58c0870c4eb52271d1a38dc1244c96f7fe1fc3bcfa390b5f4aabc","position":2,"bundle":"b97b0db5f06b0b237ddc5d6af11fedbd860c6bd26956dd1a03a08f8fd97d4a2c","moves":[{"position":0,"action":"place","time":1794254773636,"fields":{"cr
$ kill -9 2266837
```

What the node said of the claims, from its own log: the first sign-up's actor said `NeedsClaims` once and then committed; the second, under another id, said `NeedsClaims` twice and was refused `key_held`; the racers' record said `NeedsClaims` four times and `RecordExists` three times.

## Before this, on the way

- At `19308e6e`, before main's `c4647466`, the same script's first sign-up answered 503 `DispatchTransient` after 240 s, and each racer after 240 to 300 s, while a second sign-up of that email was refused `key_held`. That is finding 65, which `c4647466` fixed. At `2b2acc31` it is gone.
- At `af2c3ff0`, admission said `the proof checker is not the one this release's key names` of the bundle. That is finding 64, fixed on main before `2b2acc31`.
- `orders.sh` first sent the bundle as `$(cat file)`, which drops its last newline and so changes its hash, so `POST /bundles` answered `admission_unknown`. The script now sends the bytes admission read. This was the script's bug, not Temper's.

## What did not run

- The full `temper-v2 check`, `plant all`, and every check under `checks/`: the checks run them on main. `81-lines-and-packages` stays with Sesh.
- At `36c46ea4`, the three scenarios here on seeds 0 to 2 twice, and 11 others of the routes, claims and history on seed 0 and the seeds their `RED.md` names, all passed. On `2b2acc31`, 29 scenarios of the read routes, the API, history, the read authorizer and the `real-app-inputs` unit ran on seed 0 and the seeds their `RED.md` names, and all passed but `an_app_is_described_from_what_it_serves`, which fails on main's vault route and not on anything here: finding 103.
- Nothing in the user run ran under a fault. One node, one healthy machine, three `kill -9`s.
