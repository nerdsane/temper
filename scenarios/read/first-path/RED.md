# Red

The first path (S-AUTH-02, on the first routes). Each scenario ran on the real path through the simulator: real nodes, the real host, the real machine a node runs, `MachineFrom<Notes>`, whose table the one loader reads from a real Quint spec, and the production API in `crates/temper-api`, whose bodies are not built yet. Issuers are programs outside v2, each with a real P-256 key the seed draws. Each scenario failed on its own assertion on seeds 1, 2 and 3.

scenario=a_token_acts_in_its_issuers_tenant_alone seed=1 commit=7e2a173e49d89a7d921dea58fffabf353a2b8369 assertion=the cluster's first start got no answer from the cluster's platform log
scenario=two_tenants_race_for_one_pair seed=1 commit=7e2a173e49d89a7d921dea58fffabf353a2b8369 assertion=the cluster's first start got no answer from the cluster's platform log
scenario=marks_say_who_makes_an_app seed=1 commit=7e2a173e49d89a7d921dea58fffabf353a2b8369 assertion=the cluster's first start got no answer from the cluster's platform log
scenario=an_outage_is_no_verdict_on_a_credential seed=1 commit=7e2a173e49d89a7d921dea58fffabf353a2b8369 assertion=the cluster's first start got no answer from the cluster's platform log
scenario=a_quint_app_answers_its_own_tenant seed=1 commit=7e2a173e49d89a7d921dea58fffabf353a2b8369 assertion=the cluster's first start got no answer from the cluster's platform log

These say less than each scenario holds. All five stop at the first thing missing, that `MachineFrom<T>` serves no platform log, so no assertion past it has run. A builder may find a script wrong and can say so.

## Red again, on the tree green will have

The lines above can't count any more. The builder found three things wrong in the scenarios, and fixing them changed `world.rs` and `a_quint_app_answers_its_own_tenant.rs`, and `crates/temper-scenarios/src/workload.rs` has changed under another unit since, which the ledger reads as another scenario. The commit below sits on a side branch: the old red, main as of a27bf1fd, so that every Rust file the scenarios share is what green holds, the builder's 8b1ebe57, which puts what the gate decides with no tool in `temper_check::gate`, and the three fixes:

- An answer goes to the exchange that asked that actor. A reply was matched by its body alone, so one tenant's answer to the door's read reached another tenant's identical read and let a stranger's move through.
- The scenarios read the gate from `temper_check::gate`, as `checks/44-admission-out-of-serve` holds they must.
- `Turn::Admit` hands back what the API gave it, so `Admitting` may hold private fields.

That tree has none of the builder's machine. Each scenario failed on its own assertion on seeds 0, 1 and 2, and again stops at the first thing missing.

scenario=a_token_acts_in_its_issuers_tenant_alone seed=1 commit=9e9bc92e64656b5186b67234521d44ea1f2f3127 assertion=the cluster's first start got no answer from the cluster's platform log
scenario=two_tenants_race_for_one_pair seed=1 commit=9e9bc92e64656b5186b67234521d44ea1f2f3127 assertion=the cluster's first start got no answer from the cluster's platform log
scenario=marks_say_who_makes_an_app seed=1 commit=9e9bc92e64656b5186b67234521d44ea1f2f3127 assertion=the cluster's first start got no answer from the cluster's platform log
scenario=an_outage_is_no_verdict_on_a_credential seed=1 commit=9e9bc92e64656b5186b67234521d44ea1f2f3127 assertion=the cluster's first start got no answer from the cluster's platform log
scenario=a_quint_app_answers_its_own_tenant seed=1 commit=9e9bc92e64656b5186b67234521d44ea1f2f3127 assertion=the cluster's first start got no answer from the cluster's platform log

## What the scenarios need of the production code

- `MachineFrom<T>` is one machine for every actor, the cluster's log and each tenant's platform log among them. A run has one `Sim<MachineFrom<Notes>>`, so one node serves all of them, as a real node must.
- `Api::begin`, `Api::heard` and `Api::admitted` say what to do next, and a scenario moves bytes and no more. `Turn::Ask` goes to the actor it names, whose reply comes back to `heard`, with `None` when none came. `Turn::Admit` is what the install program does: here `temper_check::gate::verdict_on` on the bytes it names, with no tools, whose record comes back to `admitted`. The scenarios link nothing of admission (C-15). So an app that states no rule must be admitted with no solver named. `Asking` and `Admitting` may gain private fields, and a scenario reads only `bundle` of `Admitting`.
- Paths: `POST /tenants`, `POST /tenants/<id>/issuers`, `POST /apps`, `POST /apps/<id>/bundles`, `POST /apps/<id>/tdata/Note('<id>')/App.<action>`. A set in a path is the record's declared name. Every POST carries an `Idempotency-Key` header, and a platform move takes it as its key too, since a repeat must get its first answer.
- Request bodies are JSON, except a bundle's, which is the spec's text. A tenant takes `{}`. A binding takes `issuer`, `audience`, `keys`, each key `kid`, `crv` and `x` and `y` in hex, and `signs_people_in` and `manages_apps`, each left out when off. An app takes `readable_name`. A move takes its action's inputs.
- Answers are JSON. A tenant's answer holds `tenant` and `log`, the name of its platform log. An app's holds `app`, a bundle's `bundle`, the admitted hash, and a move's `position`, that actor's log position. A refusal is 4xx with a typed `code`, and `unavailable` is 503.
- The codes the scripts name: `names_another_tenant`, `two_authorizations`, `tenant_headers_disagree`, `not_allowed`, `pair_claimed`, `bad_signature`, `expired`, `unknown_issuer`, `malformed`, `unavailable`. `revoked` is one no good credential may hear. Elsewhere a script asks only for some typed reason, so the name is the builder's.
- A credential's form is the one `scenarios/auth/caller-identity` uses: a compact ES256 JWS with its `kid` in the header, and `iss`, `aud`, `sub`, `exp` in seconds and an optional `client_id`.
- A log's commits keep what the platform logs write today: a `claim` record with `issuer`, `audience` and `tenant`, a `binding` record with `issuer` and `audience`, whose commit's `platform_positions` names the claim, and an app record's `installing_owner`. A retry of a binding under its key, after its door died, has to finish on the claim it already holds, where `claim_pair` refuses it today.

## Not here

- A pending decision answered under a binding that doesn't sign people in, and delete-app from an agent under a binding that doesn't manage apps: neither has a route in this unit. `scenarios/auth/caller-identity` holds both at the door.
- `revoked`, a pair bound to one app and a key rotation: no route carries them here.
- A module's never receiving a raw credential: no module host exists. Every scenario holds that no row and no answer holds a raw credential or a subject.
- Rules in the app. A rule needs a solver, which the scenarios binary can't reach, so its Quint app states none.

These scenarios' own files changed for one reason: the IR's text and maps became what S-IR-03's proof can read, so `.to_owned()` became `.into()` and the like, with nothing asserted changed. A changed file needs a new red, so each ran again at the commit below with the kernel put back to unfinished: no move commits, no read finds anything, and no platform log answers.

scenario=two_tenants_race_for_one_pair seed=0 commit=f38459681d8a00000751fb2192116bb5a45c287d assertion=the cluster's first start did not record its platform issuer: Refused { reason: NoSuch, read: [] }

What a refused caller reads, on the routes (S-POLICY-06). At the commit below a refused move answers its code alone, and no route takes an ask:

scenario=a_route_says_what_a_refusal_says seed=1 commit=35a9a2182798cfc4b90adffb58a5ee7268d64f3b assertion=a move from a status its action does not start from should say "refused_by": and says {"code":"wrong_status"}
scenario=history_route_walks_a_records_pages seed=0 commit=0fbc72c5a9bbe8ce094ab56a005a85fab2126bee assertion=a history of a record no move made should have been refused as no_such_record, and got 503 {"code":"not_served_yet","names":"a record's history"}

Main's code as it stood, finding 117, through the production API: an agent no statement names asks about a move on a closed note and hears `wrong_status`. `docs/DST-STRENGTH.md`, "The door round". Through `ws-run`, on seed 1.

scenario=a_caller_no_statement_permits_reaches_nothing seed=1 commit=0a7dcf86f5684a848265cec5685077638773ebd8 assertion=an ask about amend on closed-one from an agent no statement names heard {"caller":"8457c15a4cb033693026816a29468b0e0fdbc06cc9ae10ca1fdd0613ebd9db36","answers":[{"set":"Note","id":"closed-one","action":"amend","allowed":false,"position":1,"refusal":{"code":"wrong_status"}}]}

Sesh, decision 99: policy decides first. `a_caller_the_policy_refuses_hears_only_that` came after the code it holds, so its red is at the commit below, with the machine's asking of the policy taken out for that one commit and restored byte for byte at the next, as the lead asked (decision 106).

scenario=a_caller_the_policy_refuses_hears_only_that seed=0 commit=e85902ed31ddf72930cf43b1796766db64ef378b assertion=with no permit, a read answered no_such_record: {"code":"no_such_record"}
scenario=a_caller_the_policy_refuses_hears_only_that seed=1 commit=e85902ed31ddf72930cf43b1796766db64ef378b assertion=with no permit, a read answered no_such_record: {"code":"no_such_record"}

A path whose set isn't its action's record (S-COMMIT-04), at a commit that takes its behaviour out: the route's set isn't read. The commit after next puts it back.

scenario=a_path_names_the_record_it_moves seed=1 commit=d12ffc164c6d475281dfc4dd76ae8f2ffd2773ea assertion=a path naming a set no app declares made a second note n1, at Some("teaca29d548843eae4646f3be4859ff31-ad43f9971da3f83f9f2c9332a15d2328c-Elsewhere-n1") beside Some("teaca29d548843eae4646f3be4859ff31-ad43f9971da3f83f9f2c9332a15d2328c-Note-n1"): {"actor":"teaca29d548843eae4646f3be4859ff31-ad43f9971da3f83f9f2c9332a15d2328c-Elsewhere-n1","position":0,"bundle":"b9a553982cc32f81e4b583255ea041100bb02521daf21a1b45dd36a95b7fe3be","mark":"recorded"}

Again beside main as it stood before this landed, since the Rust these scenarios share moved under the reds above: at a commit that takes the behaviour out. The commit after next puts it back.

scenario=a_path_names_the_record_it_moves seed=1 commit=2de9acf12874aa3942c7bab2c97298db3fc38865 assertion=a path naming a set no app declares made a second note n1, at Some("teaca29d548843eae4646f3be4859ff31-ad43f9971da3f83f9f2c9332a15d2328c-Elsewhere-n1") beside Some("teaca29d548843eae4646f3be4859ff31-ad43f9971da3f83f9f2c9332a15d2328c-Note-n1"): {"actor":"teaca29d548843eae4646f3be4859ff31-ad43f9971da3f83f9f2c9332a15d2328c-Elsewhere-n1","position":0,"chain_head":"","bundle":"b9a553982cc32f81e4b583255ea041100bb02521daf21a1b45dd36a95b7fe3be","mark":"recorded"}

The same at the commit below, with main merged in, through `ws-run`, on seed 1.

scenario=a_caller_no_statement_permits_reaches_nothing seed=1 commit=f771d37c5a705c84d040b287e8e217bbd2b61ad8 assertion=an ask about amend on closed-one from an agent no statement names heard {"caller":"8457c15a4cb033693026816a29468b0e0fdbc06cc9ae10ca1fdd0613ebd9db36","answers":[{"set":"Note","id":"closed-one","action":"amend","allowed":false,"position":1,"refusal":{"code":"wrong_status"}}]}

The same at the commit below, with policy first merged in and its own ask taken out as its red took it out, through `ws-run`, on seed 1.

scenario=a_caller_no_statement_permits_reaches_nothing seed=1 commit=4cf00c11d0e12ce4d0ef72400afa4d86961244fe assertion=an ask about amend on closed-one from an agent no statement names heard {"caller":"8457c15a4cb033693026816a29468b0e0fdbc06cc9ae10ca1fdd0613ebd9db36","answers":[{"set":"Note","id":"closed-one","action":"amend","allowed":false,"position":1,"refusal":{"code":"wrong_status"}}]}

What is no id (S-IR-05), found used as a user (`docs/used-as-a-user/user-first-time.md`, finding 58): the route kept an id as text, and an id it couldn't parse reached the kernel as no bytes, which read as an outage.

scenario=what_is_no_id_is_no_outage seed=0 commit=18c715b177ddb947e0a4e4649f0aa0f482c0a7d3 assertion=a read of an empty id should have been refused with a typed reason, and got 503 {"code":"unavailable"}

## The read route, red at last, and under the seed's faults

`read_route_answers_what_the_door_minted` landed with its code in ab971864b and had no line here, so it counted for nothing, and it drew no fault but the holder deaths a script draws. It now runs its reads again under the seed's faults and reads the record once more after them. The commit below made the read route name the position after the one it read, so the owner's read no longer reflects the move's position, and each seed failed on that. The next commit puts the line back exactly.

scenario=read_route_answers_what_the_door_minted seed=0 commit=2c07c1186cd83e6e7b9abbce5573d64069236ae5 assertion=the read after the move should reflect the move's position: {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Note-n1","position":1,"chain_head":"efe77e3bccb1004a4cf06c2ccfdd4bfa73e84c8682cb1a0fd2d66ae46a60fe64","bundle":"93bf329b5d4a263f3004aa8d9f3b641c178f3e92188e1a5baeb854fcd1291b3a","fields":{"says":"note-text-a-read-gives-back","phase":"Open","created":100000,"updated":100000}}
scenario=read_route_answers_what_the_door_minted seed=1 commit=2c07c1186cd83e6e7b9abbce5573d64069236ae5 assertion=the read after the move should reflect the move's position: {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Note-n1","position":1,"chain_head":"a246224ff4a239a8e6d619647b93968e8fe507612794ce3ce5b5098fd734a02a","bundle":"93bf329b5d4a263f3004aa8d9f3b641c178f3e92188e1a5baeb854fcd1291b3a","fields":{"says":"note-text-a-read-gives-back","phase":"Open","created":125000,"updated":125000}}
scenario=read_route_answers_what_the_door_minted seed=2 commit=2c07c1186cd83e6e7b9abbce5573d64069236ae5 assertion=the read after the move should reflect the move's position: {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Note-n1","position":1,"chain_head":"c13be025a459934a3643aa301e61fbf49971cb9cedb652b793fd3fe53e474fc0","bundle":"93bf329b5d4a263f3004aa8d9f3b641c178f3e92188e1a5baeb854fcd1291b3a","fields":{"says":"note-text-a-read-gives-back","phase":"Open","created":75000,"updated":75000}}

## Red of a commit that failed

The API heard a reply or none, so a call that failed was said as unknown, which is for what the kernel can't tell, and no answer held what failed.

scenario=a_failed_commit_says_what_failed seed=0 commit=cfe28386685879c13b4596348f14c97b1f49e199 assertion=a commit that failed on a full disk was answered 503 {"code":"unknown"}

Again beside main as it stood when this landed, since `scenarios/read/first-path/` gained a scenario of policy-first's while this waited, on the merge commit below, before the code.

scenario=a_failed_commit_says_what_failed seed=0 commit=e6b7545b7c099895f8a75a54e8383e535e1c6de1 assertion=a commit that failed on a full disk was answered 503 {"code":"unknown"}

Its retry once the disks have room never went through, on any seed tried, since the platform logs never ran again (DST-FINDINGS 96), so the scenario now stops at what the failed move is told. It took a new red at the commit below, which reads how a call ended as only its reply for that one commit, and the commit after this line puts that line back byte for byte (decision 106).

scenario=a_failed_commit_says_what_failed seed=0 commit=2fba0f988daff75a231dfcc82973d90c550ea8d0 assertion=a commit that failed on a full disk was answered 503 {"code":"unknown"}
scenario=a_failed_commit_says_what_failed seed=1 commit=2fba0f988daff75a231dfcc82973d90c550ea8d0 assertion=a commit that failed on a full disk was answered 503 {"code":"unknown"}
scenario=a_failed_commit_says_what_failed seed=2 commit=2fba0f988daff75a231dfcc82973d90c550ea8d0 assertion=a commit that failed on a full disk was answered 503 {"code":"unknown"}

Again once its comment named its finding by its title, since finding numbers moved on main, at a commit that reads how a call ended as only its reply for that one commit. The commit after this line puts that line back byte for byte (decision 106).

scenario=a_failed_commit_says_what_failed seed=0 commit=1c4b05f695a32c0e7adbd2b8ac753b0c830eaf51 assertion=a commit that failed on a full disk was answered 503 {"code":"unknown"}
scenario=a_failed_commit_says_what_failed seed=1 commit=1c4b05f695a32c0e7adbd2b8ac753b0c830eaf51 assertion=a commit that failed on a full disk was answered 503 {"code":"unknown"}
scenario=a_failed_commit_says_what_failed seed=2 commit=1c4b05f695a32c0e7adbd2b8ac753b0c830eaf51 assertion=a commit that failed on a full disk was answered 503 {"code":"unknown"}

Main changed `world.rs` (an ask that came to nothing tells the API how it ended), so the lines above stop counting. At the commit below, the door branch merged with main and the round's wrong changes put back, `a_caller_no_statement_permits_reaches_nothing` fails again, through `ws-run`, on seed 1.

scenario=a_caller_no_statement_permits_reaches_nothing seed=1 commit=dbb9d50439c4ef24903ce925957fce929ae0bbd8 assertion=an ask about amend on closed-one from an agent no statement names heard {"caller":"8457c15a4cb033693026816a29468b0e0fdbc06cc9ae10ca1fdd0613ebd9db36","answers":[{"set":"Note","id":"closed-one","action":"amend","allowed":false,"position":1,"refusal":{"code":"wrong_status"}}]}

## Red of a key past its limit

`a_key_past_its_limit_is_refused_as_past_it`, for DST-FINDINGS 80, which agents found using a real `temper-serve` (`docs/used-as-a-user/user-breaker.md`). It ran through `temper-v2 dst` on workspace-temper-v2-8 at the commit below, main at 91a2ceeb6 with this scenario and no product code changed, and failed on its own assertion on seeds 0 to 3. It was red the same way at cf137a3ec on `work/realuse-red`.

scenario=a_key_past_its_limit_is_refused_as_past_it seed=0 commit=2e6214d32ce70f2a84a787264d6ea238e9aeb098 assertion=a key one byte past its limit came with a key, and was refused as having none: 400 {"code":"no_idempotency_key"}
scenario=a_key_past_its_limit_is_refused_as_past_it seed=1 commit=2e6214d32ce70f2a84a787264d6ea238e9aeb098 assertion=a key one byte past its limit came with a key, and was refused as having none: 400 {"code":"no_idempotency_key"}
scenario=a_key_past_its_limit_is_refused_as_past_it seed=2 commit=2e6214d32ce70f2a84a787264d6ea238e9aeb098 assertion=a key one byte past its limit came with a key, and was refused as having none: 400 {"code":"no_idempotency_key"}
scenario=a_key_past_its_limit_is_refused_as_past_it seed=3 commit=2e6214d32ce70f2a84a787264d6ea238e9aeb098 assertion=a key one byte past its limit came with a key, and was refused as having none: 400 {"code":"no_idempotency_key"}

## Restored by stream D (r6), red with plant writer p6's plants in

`a_route_says_what_a_refusal_says` asks again that an ask from another tenant's person is refused `no_such` and one from the platform `not_allowed`, and that a decision's id is a number (history row 34, 35a9a2182). `history_route_walks_a_records_pages` refuses a cursor given twice and a bare `$top` again (row 80, 01083f8d2). At the commit below, p6's plants S-POLICY-06--a-wrong-status-names-no-status and S-READ-05--a-last-page-still-names-a-cursor were in (with p6's six others, aimed at other scenarios), and each scenario failed on an assertion, through stream D's queue on ws10. The next commit takes the plants out.

scenario=a_route_says_what_a_refusal_says seed=0 commit=8062bb04035880d4386afb8991449b49f93f6ab6 assertion=a move from a status its action does not start from should say "statuses":["Open"] and says {"code":"wrong_status","refused_by":{"kind":"sources","action":"amend"},"would_pass":{"kind":"another_state"},"how_to_ask":{"kind":"no_decision_helps"},"words":"Refused by where amend may start; the record in a state where that holds would pass. No decision would change this."}
scenario=a_route_says_what_a_refusal_says seed=1 commit=8062bb04035880d4386afb8991449b49f93f6ab6 assertion=a move from a status its action does not start from should say "statuses":["Open"] and says {"code":"wrong_status","refused_by":{"kind":"sources","action":"amend"},"would_pass":{"kind":"another_state"},"how_to_ask":{"kind":"no_decision_helps"},"words":"Refused by where amend may start; the record in a state where that holds would pass. No decision would change this."}
scenario=a_route_says_what_a_refusal_says seed=2 commit=8062bb04035880d4386afb8991449b49f93f6ab6 assertion=a move from a status its action does not start from should say "statuses":["Open"] and says {"code":"wrong_status","refused_by":{"kind":"sources","action":"amend"},"would_pass":{"kind":"another_state"},"how_to_ask":{"kind":"no_decision_helps"},"words":"Refused by where amend may start; the record in a state where that holds would pass. No decision would change this."}
scenario=history_route_walks_a_records_pages seed=0 commit=8062bb04035880d4386afb8991449b49f93f6ab6 assertion=a page that reached the last move should say "next":null: {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Note-n1","position":2,"bundle":"93bf329b5d4a263f3004aa8d9f3b641c178f3e92188e1a5baeb854fcd1291b3a","moves":[{"position":2,"action":"amend","time":150000,"fields":{"created":100000,"phase":"Open","says":"history-says-third","updated":150000}}],"next":2,"reach":null,"end_of_window":false}
scenario=history_route_walks_a_records_pages seed=1 commit=8062bb04035880d4386afb8991449b49f93f6ab6 assertion=a page that reached the last move should say "next":null: {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Note-n1","position":2,"bundle":"93bf329b5d4a263f3004aa8d9f3b641c178f3e92188e1a5baeb854fcd1291b3a","moves":[{"position":2,"action":"amend","time":150000,"fields":{"created":125000,"phase":"Open","says":"history-says-third","updated":150000}}],"next":2,"reach":null,"end_of_window":false}
scenario=history_route_walks_a_records_pages seed=2 commit=8062bb04035880d4386afb8991449b49f93f6ab6 assertion=a page that reached the last move should say "next":null: {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Note-n1","position":2,"bundle":"93bf329b5d4a263f3004aa8d9f3b641c178f3e92188e1a5baeb854fcd1291b3a","moves":[{"position":2,"action":"amend","time":125000,"fields":{"created":75000,"phase":"Open","says":"history-says-third","updated":125000}}],"next":2,"reach":null,"end_of_window":false}

## Red with faults drawn in waits and tonight's fault kinds (decision 183, stream C, 11 November)

With faults drawn in `Sim::pass` and in a revived node's recovery, and the fault kinds added that night (a request that
outlives its sender, a disk failing reads for a handler's poll, a 409 on a timer entry, a handler holding its thread, a slow
store and network, an answer lost at the I/O boundary), at the gate's seeds on `work/dstp-c-waits` 3363c84c8, these
scenarios fail where main's own run does not. They stay in the gate, red where they fail; no scenario, assertion or bound
here changed for it. Each line says what it said and why, as far as that is known (routed in
run/unit-notes/dst-pathologies.md):

- `a_caller_no_statement_permits_reaches_nothing` seeds 0: "an ask about a move should have gone through, and got 503 {"". Cause: one ask under faults, none again under its key (B: the one client).
- `a_caller_the_policy_refuses_hears_only_that` seeds 0: "with no permit, a read of a note just written answered 503 {". Cause: one ask under faults, none again under its key (B: the one client).
- `a_failed_commit_says_what_failed` seeds 0: "a commit that failed on a full disk was answered 200 {"actor". Cause: under faults in waits (F: reproduce and triage).
- `a_key_past_its_limit_is_refused_as_past_it` seeds 0: "a move under a key of exactly its limit should have gone thr". Cause: one ask under faults, none again under its key (B: the one client).
- `a_quint_app_answers_its_own_tenant` seeds 0: "the owner's proposal of a bundle the gate admits should have". Cause: one ask under faults, none again under its key (B: the one client).
- `a_route_says_what_a_refusal_says` seeds 0: "an ask about a read should have gone through, and got 503 {"". Cause: one ask under faults, none again under its key (B: the one client).
- `an_outage_is_no_verdict_on_a_credential` seeds 0,1: "a good credential after an outage should have gone through,". Cause: one ask under faults, none again under its key (B: the one client) (seeds 0); under faults in waits (F: reproduce and triage) (seeds 1).
- `history_route_walks_a_records_pages` seeds 0: "the owner's first page should have gone through, and got 503". Cause: one ask under faults, none again under its key (B: the one client).
- `read_route_answers_what_the_door_minted` seeds 0: "a read with an option no route takes should have been refuse". Cause: one ask under faults, none again under its key (B: the one client).
- `the_platform_logs_run_again_once_disks_have_room` seeds 0: "a move went through with every node's disk full: 200 {"actor". Cause: under faults in waits (F: reproduce and triage).
