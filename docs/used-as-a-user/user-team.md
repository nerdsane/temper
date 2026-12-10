# user-team: Temper used by a team

Recorded on 9 November 2026, at the commits named below. "Today" and "now" here mean then, and main has moved since: see `README.md` in this folder.

One agent using Temper as a team would: two tenants, several people and their programs, grants, and a policy on moves and reads. Learned from `docs/FIRST-RUN.md`, `docs/first-run/spec.qnt` and `tools/first-run/run.sh`; code read only after something failed, to say why. Everything below is HTTP over TCP from another process (`curl`, and the app's own generated `client.py`) to a running `temper-serve`, on a SeaweedFS bucket in docker (`chrislusf/seaweedfs@sha256:ccad23e1...`, the digest FIRST-RUN names), the host's disk and the built admission, on `workspace-temper-v2-9`, whose load stayed between 55 and 120 on 16 threads. Keys and credentials were made there for each run, in files, and never printed. The app is invented. Findings are numbered as in `docs/DST-FINDINGS.md`.

## The team and its app

- **Tenant A**, people signed in by `https://a.team.invalid/`: ann, who made the app; bob; carol. Ann's program and bob's program, each a credential of the same site with a `client_id`. Later three more issuers bound to tenant A: `c` (signs people in), `d` (signs none in), and `e` (signs none in, lists the agent kinds `helper` and `scraper`).
- **Tenant B**, people signed in by `https://b.team.invalid/`: bea, with her own copy of the app; ben; a person whose subject is also `subject-ann`; bea's program.
- **The platform**, under the operator's issuer the node was started with.
- **The app**, `docs/used-as-a-user/user-team/lending.qnt`: a shared tool shelf. `Loan` has `ask`, `lend`, `take_out`, `annotate`, `give_back`, `withdraw`, `write_off` and `seal`; `Cabinet` has `place`, and a `combination` only the app's owners read. A group `keepers` lends, a role `treasurer` writes off, an agent of kind `helper` annotates, the borrower takes out and gives back (`WhenHolds("is_borrower")`), and three forbids: no agent writes off, no agent annotates a deposit of 1000 or more, no `scraper` reads a cabinet. People read every field of a loan, agents only `tool` and `status`.

The file is the authored form. Its marked part was written by the generator in `checks/authoring-pilot/fill.rs`, built against the run's own `temper-check`, since `docs/` names no tool for it (`temper-bundle` isn't on main). The filled text was the same at `63b8ed80` and at `fc05daf4`; at `a2a55cb3` the same text was admitted under another hash, `3a55ea9a...` where it was `ba87c958...`.

## The runs

| Run | Commit | When (UTC, 9 Nov) | What |
|---|---|---|---|
| A1 | `25d874f9`: main at about 16:40 with the checker's key moved, as main later did (finding 57) | 16:55 to 17:03 | Credentials, tenants, routes, the team's moves and reads, an agent for a person, reach, keys: about 160 requests |
| A | `63b8ed80`, main at 17:13 | 17:20 to 17:40 | A fresh bucket and node: reach, grants, owners, decisions, issuers and kinds, credentials, the generated client, `/api/authorize`, ids: 301 requests, then the session was cut off |
| B | `fc05daf4`, main at 17:59 | 18:24 | A fresh bucket and node. Admission refused the app: `admission: will not run: the proof checker is not the one this release's key names`, so every move and read after answered `422 {"code":"no_bundle"}`. That is finding 64, found and fixed meanwhile by `user-big-app` |
| C | `a2a55cb3`: main's `60f66b38` with the scenario of finding 76 and nothing else | 18:29 to 18:33 | A fresh bucket and node, the same steps again where A1 and A found something: reach, an agent for a person, credentials, owners, decisions, a group, a new life: 63 requests. Admitted `3a55ea9a...`, `1-1-6-0-3.verdict` |
| D | `36e71869`: main with the fix of finding 76 | 18:45 to 18:48 | A fresh bucket and node: the credentials again, a group given and taken across a new life, and tenant B: 24 requests |

In A1, A and C the node started once to make the tenants, issuers and apps, admission wrote each app's verdict to its own store (at `63b8ed80`: `admission: admitted ba87c958...`, `1-1-5-0-3.verdict`), and the node started again told of both apps, as `tools/first-run/run.sh` does. Each owner then proposed the same text: `200 {"bundle":"ba87c958...","position":3,"nodes_confirmed":false}`.

## What a team can do today

### Credentials (A1, `25d874f9`)

Each signed by an issuer outside v2, on `GET /apps/<ann's app>/$metadata`.

| Presented | Answer |
|---|---|
| nothing | `401 no_credential` |
| `not.a.token` | `401 malformed` |
| `alg: none`, empty signature | `401 bad_signature` |
| ann's signature over a changed subject | `401 bad_signature` |
| expired | `401 expired` |
| no `exp`; no `sub`; an empty `sub` | `401 malformed` each |
| another audience; an issuer no tenant bound | `401 unknown_issuer` each |
| a stranger's key; a `kid` the binding hasn't; `HS256` | `401 bad_signature` each |
| ann's own | `422 no_bundle`, before a bundle: it got past the authorizer |

### Tenants and the platform (A1 and A)

| Tried | Answer |
|---|---|
| ann, her program, bea: `POST /tenants`, `POST /tenants/<B>/issuers` | `403 not_allowed` each |
| the platform: ann's `$metadata`, `Loan('x')`, `POST /apps` | `403 not_allowed` each |
| bea, tenant B: ann's app's `$metadata`, a loan, `$sheet`, `grants`, `decisions`, `/api/authorize` | `404 no_such` each, the same as an app that isn't there (`/apps/9999...`) |
| ann: bea's app | `404 no_such` |
| tenant B's person whose subject is also `subject-ann`: ann's app, a loan of it | `404 no_such`; her own `POST /apps` `200` |
| the same app id with a leading zero, or in capitals, as ann; as bea | `200` the same loan; `404 no_such` |
| the platform binds issuer `c` to tenant A, then to tenant B | `200 {"position":3}`, then `409 pair_claimed` |
| tenant A's site bound again with another key | `409 pair_claimed`. No route rotates a binding's key, and a credential under the new key answers `401 bad_signature` |
| `subject-ann` under tenant A's issuer `c`, giving back ann's loan | `403 not_allowed`: another issuer's subject is another person |

### Moves and reads by who you are (A1 and A)

| Tried | Answer |
|---|---|
| ann asks `Loan('drill')`; bob reads it | `200`; `200` with every field |
| ann's program, bob's program read it | `200` with `tool` and `status` only. `$select=deposit,note,borrower` gives `"fields":{}`, `$filter=deposit gt 5` `400 undeclared_index`, `$history` only those two fields of each move |
| bob withdraws ann's loan | `422 guard`, `"Only the person who asked can withdraw."`, printed `(the person it acts for == borrower of this)` |
| bob takes out ann's loan | `403`: "a person, where its statement's condition holds would pass" |
| ann takes it out; again | `200`; `409 wrong_status`, "a record in Asked would pass" |
| ann lends | `403`: "a member of the group keepers, by a grant would pass", with `how_to_ask` `file_decision` |
| ann, who made the app, seals a loan and reads the cabinet, both the owners' | `200` each at `63b8ed80`. At `25d874f9` each was `403`, "an owner of the app, by a grant would pass" |
| bob lends, after ann gives him `keepers` | `200`. After `kill -9` and a new life on the same disk and bucket, `200` again |
| bob's program lends, bob being a keeper | `403`, the same words: a group is a person's and not their program's |
| a negative deposit; a body naming `borrower`, or `principal` | `422 guard` with its sentence; `400 bad_input` `Undeclared` each |
| ann's program writes off | `403`, by the forbid: "nothing in this version would pass" |
| issuer `e`'s `helper` annotates; on a deposit of 5000 | `200`; `403` by the forbid, "it would pass where that statement's condition does not hold" |
| `e`'s `scraper` reads a cabinet; `e`'s `helper` | `403` by the forbid; `200` with `status` only |
| an agent claiming `helper` under a binding that lists no kinds; a person claiming `scraper` | `403`; read as a person, every field |
| issuer `d`, which signs no people in, with no `client_id` | read as an agent: `tool` and `status` |

### An agent acting for a person (A1)

| Tried | Answer |
|---|---|
| ann's program asks `Loan('agent-asked')` | `200`; ann reads it as hers |
| ann's program takes it out | `403`: only the borrower in person |
| ann takes it out | `200` |
| bob's program, then bob, give it back | `403` each: neither acts for the borrower |
| ann's program gives it back | `200` |
| bob's program gives back bob's own loan; ann and ann's program try | `200`; `403` each |
| ann's program through the app's own `client.py` (`GET /apps/<id>/client.py`): `Loan_ask --key k-ask-1`, twice | `200 "mark":"recorded"`, then `200 "mark":"replayed"` |
| bob's program through `client.py`: `Loan_write_off` | `403` by the forbid |

### Grants and owners (A)

| Tried | Answer |
|---|---|
| bob, either program, gives bob `treasurer` | `403 not_an_owner` each; bea `404 no_such`; the platform `403 not_allowed`; nobody `401` |
| ann gives a role or a group the app hasn't | `422 bad_grant` |
| two at once, nothing, or an unknown key | `400 malformed_body` |
| ann gives bob `treasurer` and takes it at once, then bob writes off, five times | `403` all five: a taking counts on the next move |
| ann gives it, then bob writes off at once, three times | `200` all three |
| ann makes carol an owner, before carol made anything | `422 bad_grant`, with no word of why. A role for carol, the same way: `200` |
| after carol made an app of her own | `200`. carol reads the cabinet's combination |
| carol takes ann's ownership | `200`. ann's read of the cabinet `403`, her grant `403 not_an_owner` |
| carol, the last owner, takes her own | `422 last_owner` |
| after `kill -9`: carol and ann read the cabinet, bob lends | `200` each, as before the life ended |

### What is not there yet (A1 and A)

| Tried | Answer |
|---|---|
| `GET /`, `/tenants`, `/apps`, `/apps/<id>`, `/me`, `/whoami` | `404 undeclared_route`: a person can't list or see her apps |
| `GET Loan`, the list | `503 list_not_served` |
| `$offered`, `$commits` | `503 not_served_yet` |
| `GET /apps/<id>/decisions`, `POST .../decisions/1/approve` | `404 undeclared_route`: a decision filed can't be read or answered |
| `GET /status`, `/status/<app>` as the platform | `503 unavailable`, the node logging `the authorizer of reports-of-the-nodes could not read what it was asked`, as `docs/NOT-WIRED.md` says |
| `DELETE` of an app or a loan, `PATCH`, `PUT` | `404 undeclared_route` |
| `GET /named/subject-ann/lending` | `404 no_such`. The owner in that path is ann's id as `/api/authorize` answers it (`"caller":"aadf2c9d..."`), which `docs/` doesn't say: by it, `307 {"app":...}` |

## What went wrong

| Tried | Answer | Commit | What |
|---|---|---|---|
| A credential of ann's site, her subject, with `"client_id":7`, `null`, or `["a"]` | each read every field of ann's loan, as only a person may; with `7`, `give_back` of her loan as its borrower `200`. With `""` it read as a program, `tool` and `status`. At `a2a55cb3` the same, and `{"id":...}` too, and `take_out`, the borrower's in person, `200` | `63b8ed80` | Finding 76: a program's id that is no text makes a person. Fixed at `716526bb`, run D |
| carol, owner by grant: `POST /apps/<id>/bundles`; `GET $sheet` | `403 not_allowed`; `{"lines":["None."]}`. The same at `a2a55cb3` | `63b8ed80` | Not wired: `docs/NOT-WIRED.md` says who may propose is the installing owner, and `sheet_answer` reads the owner as "who its log says installed it". So a new owner can't deploy |
| ann, once carol took her ownership: the same two | `200 {"bundle":"ba87c958...","position":3}`; the whole sheet. The same at `a2a55cb3` | `63b8ed80` | The same row, the other way: an owner whose ownership was taken still deploys and reads all of the sheet, while the policy and the grants route already refuse her |
| bob files decisions on a move `nonesuch`, a set `Nonesuch`, `lend` of a loan not there, and `ask`, which he may already make | `200 {"decision":32}`, `35`, `33`, `36`: each taken. The same one twice: the same number | `63b8ed80` | Finding 77 |
| a refused caller, on a record there and one not: bob reads `Cabinet('there')`; bob's program lends `Loan('there')`, places `Cabinet('there')`; bob writes off | `403 not_allowed` there, and `404 no_such_record` or `409 record_exists` the other way: whether a record is there showed | `63b8ed80` | Finding 56, policy first, which landed on main after this build. Run again below |
| `Loan('')` | `503 unavailable` | `63b8ed80` | Finding 58 |
| an id of 185 bytes | move `503 {"code":"unknown"}`, read `404` | `63b8ed80` | Finding 59 |
| ids `.`, `..`, `a..b`, `it''s` (OData's quote), `sp%20ace`, `sl%2Fash`, `%C3%A9t%C3%A9` | `404 undeclared_route`, naming the route as if it weren't declared | `63b8ed80` | Words: the id is what is refused |
| `POST /api/authorize` with `{"app":...,"moves":[{"action":"lend","record":"kinds"}]}`, the shape a refusal's `how_to_ask` names | `400 malformed_body`. Its OpenAPI schema is `{"type":"object"}`; `{"set","id","action","input"}` works | `63b8ed80` | Words |
| a forbid's refusal | `"refused_by":{"kind":"statement","name":"statement_d0f0983f..."}`: a hash its author can't find in what she wrote | `63b8ed80` | Words |

## Run C, on newest main (`a2a55cb3`)

| Tried | Answer |
|---|---|
| Policy first: bob reads `Cabinet('there')` and `('not-there')`; bob's program lends `Loan('there')` and `('not-there')`, takes them out, places `Cabinet('there')` and `('not-there')`; bob writes off both | `403 not_allowed` each, the pair the same but for the id it names back in `how_to_ask`. Finding 56 holds for a user |
| bob's program annotates under bob's used key, and under a new one | `403 not_allowed` each, the same |
| the platform reads both; bea reads both | `403 not_allowed` each; `404 no_such` each |
| bob's program asks `/api/authorize` of `lend` on both and `place` on `Cabinet('there')` | `"allowed":false,"position":null,"refusal":{"code":"not_allowed"}` for each |
| ann's program asks `Loan('for-ann')`, reads it, its `$history` | `200`; `tool` and `status` only, in each move of the history |
| ann's program takes it out; ann does | `403`; `200` |
| bob's program, bob, give it back; ann's program | `403` each; `200` |
| ann's program writes it off | `403`, by the forbid |
| credentials with `client_id` `7`, `null`, `["a-program"]`, `{"id":"a-program"}` read `Loan('cid')` | every field, each. `""`: `tool` and `status`. Finding 76 |
| the one with `7` takes out ann's loan | `200`. Finding 76 |
| ann makes carol an owner before carol made anything; after | `422 bad_grant`; `200` |
| carol reads the cabinet; proposes the bundle; reads the sheet | `200`; `403 not_allowed`; `{"lines":["None."]}` |
| carol takes ann's ownership; ann reads the cabinet, grants, proposes, reads the sheet | `200`; `403`; `403 not_an_owner`; `200 {"bundle":"3a55ea9a...","position":3}`; the whole sheet |
| bob files a decision on `lend` of `there`, twice; on `nonesuch`; on a set `Nonesuch`; on `ask` of `not-there` | `200 {"decision":7}` twice, then `8`, `9`, `10`. Finding 77 |
| bob lends `g1` before and after ann gives him `keepers`; bob's program lends `g2`; tenant B's `subject-ann` lends `g2` | `403`, `200`; `403`; `404 no_such` |
| `kill -9`, and the node started again on the same disk and bucket | it stopped each of 6 tries, `node: stopped: S3 startup conditional-write probe failed: Create was told Failed("deadline elapsed")` or `Duplicate(...)`, on a host at load 95. Finding 62. So the steps after a new life, and tenant B's own moves, did not run in C: at `63b8ed80` a new life came up and grants held |

## Run D, after the fix (`36e71869`)

| Tried | Answer |
|---|---|
| `Loan('cid')` read under `client_id` `7`, `null`, `["a-program"]`, `{"id":"a-program"}` | `401 {"code":"malformed"}` each |
| the one with `7` takes out ann's loan | `401 {"code":"malformed"}`, and ann reads it still at position 0 |
| under `""`, and as ann's program | `tool` and `status`, each: a program |
| bob lends `g1` before and after `keepers`; bob's program lends `g2`; tenant B's `subject-ann` | `403`, `200`; `403`; `404 no_such` |
| `kill -9`, a new life on the same disk and bucket: bob lends `g2` | it came up on its first try, `200` |
| ann takes `keepers` back; bob lends `g3` | `200`; `403`, at once |
| bea asks in her own app; reads it; ann reads it; tenant B's `subject-ann` reads it, and ann's | `200`; `200`; `404 no_such`; `200`, and `404 no_such` |
| bea's program reads ann's app | `404 no_such` |

The fix's scenario, `a_program_id_that_is_no_text_is_no_person`, passed seeds 0 to 2 twice at `36e71869` through `temper-v2 dst`, after its red at `a2a55cb3` (`scenarios/read/real-app-inputs/RED.md`), and `a_kind_comes_from_its_credential_alone` and `a_credential_is_read_one_way`, which read credentials too, passed a seed each. On the merges with later main, `0899e999`, `e3680fdd` and `dc0e08b7`, the first passed seeds 0 to 2 twice again, and `temper-serve`, `temper-admission` built and `cargo fmt --all --check` passed each time; the whole workspace built at `0899e999` and `e3680fdd`, and at `0899e999` the second passed a seed too. `temper-v2 check` and `plant all` were not run: the checks run them on main.

## What `docs/` doesn't tell a team

1. How to write the generated part of an app, or which statement forms exist (`CallerAgentOfKind`, `InGroup`, `AppOwners`, `WhenHolds`, `OnlyFields`, `Forbid`): only the library the import names, inside `crates/temper-quint`, says.
2. That making someone an owner needs them to have made something first: before, `422 bad_grant` with no word why.
3. How a program's credential differs from its person's: `client_id`, and `agent_kind` read only under a binding that lists it. `run.sh` shows the first by example.
4. What `/api/authorize` takes: its schema is `{"type":"object"}`, and a refusal's `how_to_ask` body has another shape.
5. That `/named/<owner>/<name>` takes the owner's opaque id, which only `/api/authorize`'s `caller` shows.
6. That a refusal names a forbid by a hash: the author has to match `statement_<hash>` to her text herself.
7. That a new owner can't deploy and an old one still can, until the grants are read there (`docs/NOT-WIRED.md`).

## What did not run

- `GET /status` past the `503` above; key rotation, since no route does it; a decision's answer, since no route takes one; lists, `$offered` and `$commits`, `503` each.
- Anything under a fault but `kill -9`: the simulator is where the faults are.
- Run C's new life and tenant B, since the node didn't come back (finding 62). Run D did both.
- The steps of A1 and A not repeated in C or D (credentials' typed refusals, kinds, the generated client, ids, the platform's routes) ran only at `25d874f9` and `63b8ed80`.
