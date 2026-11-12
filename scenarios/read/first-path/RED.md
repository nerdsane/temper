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

## On the one client, faults drawn in each of its waits

`work/dstp-B3-first-path` @ 4e6b2f4f9, merged with main 49c792e7c: the world's own `ask_now` and `Shell::raw` (replies
matched by a request's bytes alone, DST-FINDINGS 157's kind) removed; a request a script makes alone (`http`,
`http_with_disks_full_at`, `abandoned_once`), `commits` and the first start ask one ask at a time through the node's door
by crates/temper-scenarios/src/client.rs. `at_once` and what `under_faults` leaves are main's racing loop
(`round`/`run_out`), the world's own client still (inventory row B-23). Seeds 0-19 once at 821328772 (run fp-821328772,
ws-4, 06:18-06:20 UTC, 11 Nov): 284 of 300 red, by cause below (rows of run/unit-notes/dst-pathologies.md); the lines
below are of this commit's world (run pre-fp-4e6b2f4f9, ws-9). The red this move shows: a planted door that answers an
actor with files as one with none (scratch, never committed) fails every seed 0-2 here with "a tenant, under the
platform's credential should have gone through, and got 401 {"code":"unknown_issuer"}" (45 of 45, run plant-fp-a9601e2ce
at a9601e2ce, this world with only this text after it, ws-9, 13:59-14:00 UTC, 11 Nov; of the seeds the lines below name,
210 more fail the same way and seeds 5 and 14 fail on the first start, unanswered by the platform log, as unplanted), and passes at main
8c72881f6 on the world's own client, whose asks went past the door. No assertion changed. At 1cfbc83fd, main db7ac5173
merged (stream D's r6 changed `a_route_says_what_a_refusal_says` and `history_route_walks_a_records_pages`; its own
section is below), seeds 0-19 once (run pre-fp-1cfbc83fd, ws-9, 14:07-14:10 UTC, 11 Nov) gave the same 284 lines, each
of the same scenario, seed and assertion; this section's lines of those two scenarios name 1cfbc83fd, its others 4e6b2f4f9 but for main's own three (a_failed_commit_says_what_failed seeds 6, 7 and 15), which name main 8c72881f6.

The world's setup and the script under default faults (row B3-9; stream F traced a red of this kind, typed-status's
seed 5, F-10: a full disk, then a partition from the bucket that nothing could answer through; not production's): a script's request answered 503 "unavailable" or "unknown" (a tenant, a binding, an
app, a proposal, a first move, a good credential, a refusal asked twice and answered differently once), the cluster's
first start unanswered, or a read of a log never heard of. The world runs three nodes under `Options::default()`'s
faults, drawn in each ask of the one client, and, since stream C's waits (main 4d8f6bffc, after these lines ran), in
`Sim::pass` too, and since main e172d4153 in `Sim::drive`, until the run goes quiet (`Sim::quiet` clears them, so the asks after `under_faults`,
or after the history route's own quiet, draw none). checks/dst-guards/fault-free.txt still lists this folder's world.rs
`holder_dies`, `time_passes`, `disks_are_freed`, `outage_ends`, `round`, `run_out` and `under_faults`' quiet end, and
history_route_walks_a_records_pages.rs's `script quiet`, as owed.

scenario=a_caller_the_policy_refuses_hears_only_that seed=0 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=https://a.example/site's binding of records should have gone through, and got 503 {"code":"unavailable"}
scenario=a_caller_the_policy_refuses_hears_only_that seed=1 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=with no permit, write as a question of a note just written answered 503 {"code":"unavailable"}, and before it answered 200 {"caller":"1b9340606b157031b8db54ce87f2cb1cd44b7cff40222742e85731f93f10327c","answers":[{"set":"Note","id":"n1","action":"write","allowed":false,"position":null,"refusal":{"code":"not_allowed"}}]}
scenario=a_caller_the_policy_refuses_hears_only_that seed=2 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the owner's proposal should have gone through, and got 503 {"code":"unavailable"}
scenario=a_caller_the_policy_refuses_hears_only_that seed=3 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the owner's proposal should have gone through, and got 503 {"code":"unavailable"}
scenario=a_caller_the_policy_refuses_hears_only_that seed=4 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=a person's move on no note should have been refused as no_such_record, and got 503 {"code":"unavailable"}
scenario=a_caller_the_policy_refuses_hears_only_that seed=5 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the cluster's first start got no answer from the cluster's platform log
scenario=a_caller_the_policy_refuses_hears_only_that seed=6 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the app notes should have gone through, and got 503 {"code":"unavailable"}
scenario=a_caller_the_policy_refuses_hears_only_that seed=7 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the app notes should have gone through, and got 503 {"code":"unavailable"}
scenario=a_caller_the_policy_refuses_hears_only_that seed=8 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=https://a.example/site's binding of records should have gone through, and got 503 {"code":"unavailable"}
scenario=a_caller_the_policy_refuses_hears_only_that seed=9 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=a first move should have gone through, and got 503 {"code":"unknown"}
scenario=a_caller_the_policy_refuses_hears_only_that seed=10 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=with no permit, write as a question of a note just written answered 200 {"caller":"123762398bb4c607fde6825c6e7e0e600b093e629d2e453f59f8a9ee88202897","answers":[{"set":"Note","id":"n1","action":"write","allowed":false,"position":null,"refusal":{"code":"not_allowed"}}]}, and before it answered 503 {"code":"unavailable"}
scenario=a_caller_the_policy_refuses_hears_only_that seed=11 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=https://a.example/site's binding of records should have gone through, and got 503 {"code":"unavailable"}
scenario=a_caller_the_policy_refuses_hears_only_that seed=12 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the app notes should have gone through, and got 503 {"code":"unavailable"}
scenario=a_caller_the_policy_refuses_hears_only_that seed=13 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the app notes should have gone through, and got 503 {"code":"unavailable"}
scenario=a_caller_the_policy_refuses_hears_only_that seed=14 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the cluster's first start got no answer from the cluster's platform log
scenario=a_caller_the_policy_refuses_hears_only_that seed=15 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=a tenant, under the platform's credential should have gone through, and got 503 {"code":"unavailable"}
scenario=a_caller_the_policy_refuses_hears_only_that seed=16 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=a tenant, under the platform's credential should have gone through, and got 503 {"code":"unavailable"}
scenario=a_caller_the_policy_refuses_hears_only_that seed=17 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=with no permit, write as a write of a note just written answered 403 {"code":"not_allowed","refused_by":{"kind":"no_statement"},"would_pass":{"kind":"callers","who":[{"kind":"caller","name":"person","on_condition":false}]},"how_to_ask":{"kind":"no_decision_helps"},"words":"Refused by the app's policy, where no statement permits it; a person would pass. No decision would change this."}, and before it answered 503 {"code":"unavailable"}
scenario=a_caller_the_policy_refuses_hears_only_that seed=18 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the owner's proposal should have gone through, and got 503 {"code":"unavailable"}
scenario=a_caller_the_policy_refuses_hears_only_that seed=19 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=https://a.example/site's binding of records should have gone through, and got 503 {"code":"unavailable"}
scenario=a_failed_commit_says_what_failed seed=0 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=https://a.example/site's binding of records should have gone through, and got 503 {"code":"unavailable"}
scenario=a_failed_commit_says_what_failed seed=1 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=a first move on a note should have gone through, and got 503 {"code":"unknown"}
scenario=a_failed_commit_says_what_failed seed=2 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the owner's proposal should have gone through, and got 503 {"code":"unavailable"}
scenario=a_failed_commit_says_what_failed seed=3 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the owner's proposal should have gone through, and got 503 {"code":"unavailable"}
scenario=a_failed_commit_says_what_failed seed=4 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=a first move on a note should have gone through, and got 503 {"code":"unavailable"}
scenario=a_failed_commit_says_what_failed seed=5 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the cluster's first start got no answer from the cluster's platform log
scenario=a_failed_commit_says_what_failed seed=6 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the app notes should have gone through, and got 503 {"code":"unavailable"}
scenario=a_failed_commit_says_what_failed seed=7 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the app notes should have gone through, and got 503 {"code":"unavailable"}
scenario=a_failed_commit_says_what_failed seed=8 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=https://a.example/site's binding of records should have gone through, and got 503 {"code":"unavailable"}
scenario=a_failed_commit_says_what_failed seed=11 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=https://a.example/site's binding of records should have gone through, and got 503 {"code":"unavailable"}
scenario=a_failed_commit_says_what_failed seed=12 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the app notes should have gone through, and got 503 {"code":"unavailable"}
scenario=a_failed_commit_says_what_failed seed=13 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the app notes should have gone through, and got 503 {"code":"unavailable"}
scenario=a_failed_commit_says_what_failed seed=14 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the cluster's first start got no answer from the cluster's platform log
scenario=a_failed_commit_says_what_failed seed=15 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=a tenant, under the platform's credential should have gone through, and got 503 {"code":"unavailable"}
scenario=a_failed_commit_says_what_failed seed=16 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=a tenant, under the platform's credential should have gone through, and got 503 {"code":"unavailable"}
scenario=a_failed_commit_says_what_failed seed=17 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=a first move on a note should have gone through, and got 503 {"code":"unavailable"}
scenario=a_failed_commit_says_what_failed seed=18 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the owner's proposal should have gone through, and got 503 {"code":"unavailable"}
scenario=a_failed_commit_says_what_failed seed=19 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=https://a.example/site's binding of records should have gone through, and got 503 {"code":"unavailable"}
scenario=a_path_names_the_record_it_moves seed=0 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=https://a.example/site's binding of records should have gone through, and got 503 {"code":"unavailable"}
scenario=a_path_names_the_record_it_moves seed=1 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=a first move on a note should have gone through, and got 503 {"code":"unknown"}
scenario=a_path_names_the_record_it_moves seed=2 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the owner's proposal should have gone through, and got 503 {"code":"unavailable"}
scenario=a_path_names_the_record_it_moves seed=3 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the owner's proposal should have gone through, and got 503 {"code":"unavailable"}
scenario=a_path_names_the_record_it_moves seed=4 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=a first move on a note should have gone through, and got 503 {"code":"unavailable"}
scenario=a_path_names_the_record_it_moves seed=5 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the cluster's first start got no answer from the cluster's platform log
scenario=a_path_names_the_record_it_moves seed=6 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the app notes should have gone through, and got 503 {"code":"unavailable"}
scenario=a_path_names_the_record_it_moves seed=7 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the app notes should have gone through, and got 503 {"code":"unavailable"}
scenario=a_path_names_the_record_it_moves seed=8 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=https://a.example/site's binding of records should have gone through, and got 503 {"code":"unavailable"}
scenario=a_path_names_the_record_it_moves seed=11 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=https://a.example/site's binding of records should have gone through, and got 503 {"code":"unavailable"}
scenario=a_path_names_the_record_it_moves seed=12 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the app notes should have gone through, and got 503 {"code":"unavailable"}
scenario=a_path_names_the_record_it_moves seed=13 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the app notes should have gone through, and got 503 {"code":"unavailable"}
scenario=a_path_names_the_record_it_moves seed=14 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the cluster's first start got no answer from the cluster's platform log
scenario=a_path_names_the_record_it_moves seed=15 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=a tenant, under the platform's credential should have gone through, and got 503 {"code":"unavailable"}
scenario=a_path_names_the_record_it_moves seed=16 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=a tenant, under the platform's credential should have gone through, and got 503 {"code":"unavailable"}
scenario=a_path_names_the_record_it_moves seed=17 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=a first move on a note should have gone through, and got 503 {"code":"unavailable"}
scenario=a_path_names_the_record_it_moves seed=18 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the owner's proposal should have gone through, and got 503 {"code":"unavailable"}
scenario=a_path_names_the_record_it_moves seed=19 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=https://a.example/site's binding of records should have gone through, and got 503 {"code":"unavailable"}
scenario=history_route_walks_a_records_pages seed=0 commit=1cfbc83fdf5ac9a030b8c22b71b274631d86d3e3 assertion=a move of the record should have gone through, and got 503 {"code":"unavailable"}
scenario=history_route_walks_a_records_pages seed=1 commit=1cfbc83fdf5ac9a030b8c22b71b274631d86d3e3 assertion=a history for another tenant's person should have been refused with a typed reason, and got 503 {"code":"unavailable"}
scenario=history_route_walks_a_records_pages seed=2 commit=1cfbc83fdf5ac9a030b8c22b71b274631d86d3e3 assertion=https://a.example/site's binding of records should have gone through, and got 503 {"code":"unavailable"}
scenario=history_route_walks_a_records_pages seed=3 commit=1cfbc83fdf5ac9a030b8c22b71b274631d86d3e3 assertion=a move of the record should have gone through, and got 503 {"code":"unavailable"}
scenario=history_route_walks_a_records_pages seed=4 commit=1cfbc83fdf5ac9a030b8c22b71b274631d86d3e3 assertion=a history before any bundle should have been refused with a typed reason, and got 503 {"code":"unavailable"}
scenario=history_route_walks_a_records_pages seed=5 commit=1cfbc83fdf5ac9a030b8c22b71b274631d86d3e3 assertion=the cluster's first start got no answer from the cluster's platform log
scenario=history_route_walks_a_records_pages seed=6 commit=1cfbc83fdf5ac9a030b8c22b71b274631d86d3e3 assertion=a history before any bundle should have been refused with a typed reason, and got 503 {"code":"unavailable"}
scenario=history_route_walks_a_records_pages seed=7 commit=1cfbc83fdf5ac9a030b8c22b71b274631d86d3e3 assertion=the app notes should have gone through, and got 503 {"code":"unavailable"}
scenario=history_route_walks_a_records_pages seed=8 commit=1cfbc83fdf5ac9a030b8c22b71b274631d86d3e3 assertion=a tenant, under the platform's credential should have gone through, and got 503 {"code":"unavailable"}
scenario=history_route_walks_a_records_pages seed=10 commit=1cfbc83fdf5ac9a030b8c22b71b274631d86d3e3 assertion=a history of a record no move made should have been refused as no_such_record, and got 503 {"code":"unavailable"}
scenario=history_route_walks_a_records_pages seed=11 commit=1cfbc83fdf5ac9a030b8c22b71b274631d86d3e3 assertion=a tenant, under the platform's credential should have gone through, and got 503 {"code":"unavailable"}
scenario=history_route_walks_a_records_pages seed=12 commit=1cfbc83fdf5ac9a030b8c22b71b274631d86d3e3 assertion=the app notes should have gone through, and got 503 {"code":"unavailable"}
scenario=history_route_walks_a_records_pages seed=13 commit=1cfbc83fdf5ac9a030b8c22b71b274631d86d3e3 assertion=https://a.example/site's binding of records should have gone through, and got 503 {"code":"unavailable"}
scenario=history_route_walks_a_records_pages seed=14 commit=1cfbc83fdf5ac9a030b8c22b71b274631d86d3e3 assertion=the cluster's first start got no answer from the cluster's platform log
scenario=history_route_walks_a_records_pages seed=15 commit=1cfbc83fdf5ac9a030b8c22b71b274631d86d3e3 assertion=a tenant, under the platform's credential should have gone through, and got 503 {"code":"unavailable"}
scenario=history_route_walks_a_records_pages seed=16 commit=1cfbc83fdf5ac9a030b8c22b71b274631d86d3e3 assertion=a tenant, under the platform's credential should have gone through, and got 503 {"code":"unavailable"}
scenario=history_route_walks_a_records_pages seed=17 commit=1cfbc83fdf5ac9a030b8c22b71b274631d86d3e3 assertion=a history for the platform should have been refused with a typed reason, and got 503 {"code":"unavailable"}
scenario=history_route_walks_a_records_pages seed=18 commit=1cfbc83fdf5ac9a030b8c22b71b274631d86d3e3 assertion=https://a.example/site's binding of records should have gone through, and got 503 {"code":"unavailable"}
scenario=history_route_walks_a_records_pages seed=19 commit=1cfbc83fdf5ac9a030b8c22b71b274631d86d3e3 assertion=the app notes should have gone through, and got 503 {"code":"unavailable"}
scenario=read_route_answers_what_the_door_minted seed=0 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the move that makes the record should have gone through, and got 503 {"code":"unavailable"}
scenario=read_route_answers_what_the_door_minted seed=1 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=a read with an option no route takes should have been refused with a typed reason, and got 503 {"code":"unavailable"}
scenario=read_route_answers_what_the_door_minted seed=2 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=https://a.example/site's binding of records should have gone through, and got 503 {"code":"unavailable"}
scenario=read_route_answers_what_the_door_minted seed=3 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the owner's read after the move should have gone through, and got 503 {"code":"unavailable"}
scenario=read_route_answers_what_the_door_minted seed=4 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=a read before any bundle should have been refused with a typed reason, and got 503 {"code":"unavailable"}
scenario=read_route_answers_what_the_door_minted seed=5 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the cluster's first start got no answer from the cluster's platform log
scenario=read_route_answers_what_the_door_minted seed=6 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=a read before any bundle should have been refused with a typed reason, and got 503 {"code":"unavailable"}
scenario=read_route_answers_what_the_door_minted seed=7 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the app notes should have gone through, and got 503 {"code":"unavailable"}
scenario=read_route_answers_what_the_door_minted seed=8 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=a tenant, under the platform's credential should have gone through, and got 503 {"code":"unavailable"}
scenario=read_route_answers_what_the_door_minted seed=10 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=a read of a record no move made should have been refused as no_such_record, and got 503 {"code":"unavailable"}
scenario=read_route_answers_what_the_door_minted seed=11 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=a tenant, under the platform's credential should have gone through, and got 503 {"code":"unavailable"}
scenario=read_route_answers_what_the_door_minted seed=12 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the app notes should have gone through, and got 503 {"code":"unavailable"}
scenario=read_route_answers_what_the_door_minted seed=13 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=https://a.example/site's binding of records should have gone through, and got 503 {"code":"unavailable"}
scenario=read_route_answers_what_the_door_minted seed=14 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the cluster's first start got no answer from the cluster's platform log
scenario=read_route_answers_what_the_door_minted seed=15 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=a tenant, under the platform's credential should have gone through, and got 503 {"code":"unavailable"}
scenario=read_route_answers_what_the_door_minted seed=16 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=a tenant, under the platform's credential should have gone through, and got 503 {"code":"unavailable"}
scenario=read_route_answers_what_the_door_minted seed=18 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=https://a.example/site's binding of records should have gone through, and got 503 {"code":"unavailable"}
scenario=read_route_answers_what_the_door_minted seed=19 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the app notes should have gone through, and got 503 {"code":"unavailable"}
scenario=a_token_acts_in_its_issuers_tenant_alone seed=0 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=a's person naming a should have gone through, and got 503 {"code":"unavailable"}
scenario=a_token_acts_in_its_issuers_tenant_alone seed=1 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=a's person proposing to b's app should have been refused with a typed reason, and got 503 {"code":"unavailable"}
scenario=a_token_acts_in_its_issuers_tenant_alone seed=2 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=https://a.example/site's binding of records should have gone through, and got 503 {"code":"unavailable"}
scenario=a_token_acts_in_its_issuers_tenant_alone seed=3 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=a's person naming a should have gone through, and got 503 {"code":"unavailable"}
scenario=a_token_acts_in_its_issuers_tenant_alone seed=4 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the app made-in-b-first should have gone through, and got 503 {"code":"unavailable"}
scenario=a_token_acts_in_its_issuers_tenant_alone seed=5 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the cluster's first start got no answer from the cluster's platform log
scenario=a_token_acts_in_its_issuers_tenant_alone seed=6 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=a's person naming a should have gone through, and got 503 {"code":"unavailable"}
scenario=a_token_acts_in_its_issuers_tenant_alone seed=7 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the app made-in-a-first should have gone through, and got 503 {"code":"unavailable"}
scenario=a_token_acts_in_its_issuers_tenant_alone seed=8 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=a tenant, under the platform's credential should have gone through, and got 503 {"code":"unavailable"}
scenario=a_token_acts_in_its_issuers_tenant_alone seed=9 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=a's person naming a should have gone through, and got 503 {"code":"unavailable"}
scenario=a_token_acts_in_its_issuers_tenant_alone seed=11 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=a tenant, under the platform's credential should have gone through, and got 503 {"code":"unavailable"}
scenario=a_token_acts_in_its_issuers_tenant_alone seed=12 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the app made-in-a-first should have gone through, and got 503 {"code":"unavailable"}
scenario=a_token_acts_in_its_issuers_tenant_alone seed=13 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=https://a.example/site's binding of records should have gone through, and got 503 {"code":"unavailable"}
scenario=a_token_acts_in_its_issuers_tenant_alone seed=14 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the cluster's first start got no answer from the cluster's platform log
scenario=a_token_acts_in_its_issuers_tenant_alone seed=15 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=a tenant, under the platform's credential should have gone through, and got 503 {"code":"unavailable"}
scenario=a_token_acts_in_its_issuers_tenant_alone seed=16 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=a tenant, under the platform's credential should have gone through, and got 503 {"code":"unavailable"}
scenario=a_token_acts_in_its_issuers_tenant_alone seed=18 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=https://a.example/site's binding of records should have gone through, and got 503 {"code":"unavailable"}
scenario=a_token_acts_in_its_issuers_tenant_alone seed=19 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the app made-in-a-first should have gone through, and got 503 {"code":"unavailable"}
scenario=two_tenants_race_for_one_pair seed=5 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the cluster's first start got no answer from the cluster's platform log
scenario=two_tenants_race_for_one_pair seed=8 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=a tenant, under the platform's credential should have gone through, and got 503 {"code":"unavailable"}
scenario=two_tenants_race_for_one_pair seed=11 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=a tenant, under the platform's credential should have gone through, and got 503 {"code":"unavailable"}
scenario=two_tenants_race_for_one_pair seed=14 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the cluster's first start got no answer from the cluster's platform log
scenario=two_tenants_race_for_one_pair seed=15 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=a tenant, under the platform's credential should have gone through, and got 503 {"code":"unavailable"}
scenario=two_tenants_race_for_one_pair seed=16 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=a tenant, under the platform's credential should have gone through, and got 503 {"code":"unavailable"}
scenario=marks_say_who_makes_an_app seed=0 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=https://t.example/control's binding of apps should have gone through, and got 503 {"code":"unavailable"}
scenario=marks_say_who_makes_an_app seed=1 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=https://t.example/control's binding of apps should have gone through, and got 503 {"code":"unavailable"}
scenario=marks_say_who_makes_an_app seed=2 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=https://t.example/both's binding of both should have gone through, and got 503 {"code":"unavailable"}
scenario=marks_say_who_makes_an_app seed=3 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=https://t.example/both's binding of both should have gone through, and got 503 {"code":"unavailable"}
scenario=marks_say_who_makes_an_app seed=4 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=https://t.example/site's binding of records should have gone through, and got 503 {"code":"unavailable"}
scenario=marks_say_who_makes_an_app seed=5 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the cluster's first start got no answer from the cluster's platform log
scenario=marks_say_who_makes_an_app seed=6 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the app by-a-marked-agent should have gone through, and got 503 {"code":"unavailable"}
scenario=marks_say_who_makes_an_app seed=7 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=https://t.example/plain's binding of plain should have gone through, and got 503 {"code":"unavailable"}
scenario=marks_say_who_makes_an_app seed=8 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=https://t.example/site's binding of records should have gone through, and got 503 {"code":"unavailable"}
scenario=marks_say_who_makes_an_app seed=9 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=a tenant, under the platform's credential should have gone through, and got 503 {"code":"unavailable"}
scenario=marks_say_who_makes_an_app seed=10 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the app by-both-person should have gone through, and got 503 {"code":"unavailable"}
scenario=marks_say_who_makes_an_app seed=11 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=https://t.example/site's binding of records should have gone through, and got 503 {"code":"unavailable"}
scenario=marks_say_who_makes_an_app seed=12 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the app by-a-marked-agent should have gone through, and got 503 {"code":"unavailable"}
scenario=marks_say_who_makes_an_app seed=13 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the app by-a-person should have gone through, and got 503 {"code":"unavailable"}
scenario=marks_say_who_makes_an_app seed=14 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the cluster's first start got no answer from the cluster's platform log
scenario=marks_say_who_makes_an_app seed=15 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the app by-a-person should have gone through, and got 503 {"code":"unavailable"}
scenario=marks_say_who_makes_an_app seed=16 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=https://t.example/site's binding of records should have gone through, and got 503 {"code":"unavailable"}
scenario=marks_say_who_makes_an_app seed=17 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=https://t.example/both's binding of both should have gone through, and got 503 {"code":"unavailable"}
scenario=marks_say_who_makes_an_app seed=18 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=https://t.example/site's binding of records should have gone through, and got 503 {"code":"unavailable"}
scenario=marks_say_who_makes_an_app seed=19 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=https://t.example/site's binding of records should have gone through, and got 503 {"code":"unavailable"}
scenario=an_outage_is_no_verdict_on_a_credential seed=0 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=https://site.example/'s binding of records should have gone through, and got 503 {"code":"unavailable"}
scenario=an_outage_is_no_verdict_on_a_credential seed=4 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=a read of t10421e25a0cd8f0ea5b592d9a8d7b508-platform was never heard of
scenario=an_outage_is_no_verdict_on_a_credential seed=5 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the cluster's first start got no answer from the cluster's platform log
scenario=an_outage_is_no_verdict_on_a_credential seed=6 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=a credential past its time should have been refused as expired, and got 503 {"code":"unavailable"}
scenario=an_outage_is_no_verdict_on_a_credential seed=7 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=a good credential should have gone through, and got 503 {"code":"unavailable"}
scenario=an_outage_is_no_verdict_on_a_credential seed=8 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=https://site.example/'s binding of records should have gone through, and got 503 {"code":"unavailable"}
scenario=an_outage_is_no_verdict_on_a_credential seed=10 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=a good credential should have gone through, and got 503 {"code":"unavailable"}
scenario=an_outage_is_no_verdict_on_a_credential seed=11 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=https://site.example/'s binding of records should have gone through, and got 503 {"code":"unavailable"}
scenario=an_outage_is_no_verdict_on_a_credential seed=12 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=a good credential should have gone through, and got 503 {"code":"unavailable"}
scenario=an_outage_is_no_verdict_on_a_credential seed=13 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=a good credential should have gone through, and got 503 {"code":"unavailable"}
scenario=an_outage_is_no_verdict_on_a_credential seed=14 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the cluster's first start got no answer from the cluster's platform log
scenario=an_outage_is_no_verdict_on_a_credential seed=15 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=a tenant, under the platform's credential should have gone through, and got 503 {"code":"unavailable"}
scenario=an_outage_is_no_verdict_on_a_credential seed=16 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=a tenant, under the platform's credential should have gone through, and got 503 {"code":"unavailable"}
scenario=an_outage_is_no_verdict_on_a_credential seed=18 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=a good credential should have gone through, and got 503 {"code":"unavailable"}
scenario=an_outage_is_no_verdict_on_a_credential seed=19 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=https://site.example/'s binding of records should have gone through, and got 503 {"code":"unavailable"}
scenario=a_quint_app_answers_its_own_tenant seed=0 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=a proposal from a stranger to this app should have been refused with a typed reason, and got 503 {"code":"unavailable"}
scenario=a_quint_app_answers_its_own_tenant seed=1 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=a person's first move on a Quint app should have gone through, and got 503 {"code":"unavailable"}
scenario=a_quint_app_answers_its_own_tenant seed=2 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=https://a.example/site's binding of records should have gone through, and got 503 {"code":"unavailable"}
scenario=a_quint_app_answers_its_own_tenant seed=3 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=https://b.example/site's binding of records should have gone through, and got 503 {"code":"unavailable"}
scenario=a_quint_app_answers_its_own_tenant seed=4 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the app notes should have gone through, and got 503 {"code":"unavailable"}
scenario=a_quint_app_answers_its_own_tenant seed=5 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the cluster's first start got no answer from the cluster's platform log
scenario=a_quint_app_answers_its_own_tenant seed=6 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=a move before any bundle should have been refused with a typed reason, and got 503 {"code":"unavailable"}
scenario=a_quint_app_answers_its_own_tenant seed=7 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the app notes should have gone through, and got 503 {"code":"unavailable"}
scenario=a_quint_app_answers_its_own_tenant seed=8 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=a tenant, under the platform's credential should have gone through, and got 503 {"code":"unavailable"}
scenario=a_quint_app_answers_its_own_tenant seed=9 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=a proposal from the platform should have been refused with a typed reason, and got 503 {"code":"unavailable"}
scenario=a_quint_app_answers_its_own_tenant seed=10 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the owner's proposal of a bundle the gate admits should have gone through, and got 503 {"code":"unavailable"}
scenario=a_quint_app_answers_its_own_tenant seed=11 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=a tenant, under the platform's credential should have gone through, and got 503 {"code":"unavailable"}
scenario=a_quint_app_answers_its_own_tenant seed=12 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=https://b.example/site's binding of records should have gone through, and got 503 {"code":"unavailable"}
scenario=a_quint_app_answers_its_own_tenant seed=13 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=https://a.example/site's binding of records should have gone through, and got 503 {"code":"unavailable"}
scenario=a_quint_app_answers_its_own_tenant seed=14 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the cluster's first start got no answer from the cluster's platform log
scenario=a_quint_app_answers_its_own_tenant seed=15 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=a tenant, under the platform's credential should have gone through, and got 503 {"code":"unavailable"}
scenario=a_quint_app_answers_its_own_tenant seed=16 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=a tenant, under the platform's credential should have gone through, and got 503 {"code":"unavailable"}
scenario=a_quint_app_answers_its_own_tenant seed=17 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=https://b.example/site's binding of records should have gone through, and got 503 {"code":"unavailable"}
scenario=a_quint_app_answers_its_own_tenant seed=18 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=https://a.example/site's binding of records should have gone through, and got 503 {"code":"unavailable"}
scenario=a_quint_app_answers_its_own_tenant seed=19 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the app notes should have gone through, and got 503 {"code":"unavailable"}
scenario=a_route_says_what_a_refusal_says seed=0 commit=1cfbc83fdf5ac9a030b8c22b71b274631d86d3e3 assertion=a first move should have gone through, and got 503 {"code":"unavailable"}
scenario=a_route_says_what_a_refusal_says seed=1 commit=1cfbc83fdf5ac9a030b8c22b71b274631d86d3e3 assertion=a move from a status its action does not start from should have been refused as wrong_status, and got 503 {"code":"unknown"}
scenario=a_route_says_what_a_refusal_says seed=2 commit=1cfbc83fdf5ac9a030b8c22b71b274631d86d3e3 assertion=https://a.example/site's binding of records should have gone through, and got 503 {"code":"unavailable"}
scenario=a_route_says_what_a_refusal_says seed=3 commit=1cfbc83fdf5ac9a030b8c22b71b274631d86d3e3 assertion=a first move should have gone through, and got 503 {"code":"unknown"}
scenario=a_route_says_what_a_refusal_says seed=4 commit=1cfbc83fdf5ac9a030b8c22b71b274631d86d3e3 assertion=the owner's proposal should have gone through, and got 503 {"code":"unavailable"}
scenario=a_route_says_what_a_refusal_says seed=5 commit=1cfbc83fdf5ac9a030b8c22b71b274631d86d3e3 assertion=the cluster's first start got no answer from the cluster's platform log
scenario=a_route_says_what_a_refusal_says seed=6 commit=1cfbc83fdf5ac9a030b8c22b71b274631d86d3e3 assertion=the owner's proposal should have gone through, and got 503 {"code":"unavailable"}
scenario=a_route_says_what_a_refusal_says seed=7 commit=1cfbc83fdf5ac9a030b8c22b71b274631d86d3e3 assertion=the app notes should have gone through, and got 503 {"code":"unavailable"}
scenario=a_route_says_what_a_refusal_says seed=8 commit=1cfbc83fdf5ac9a030b8c22b71b274631d86d3e3 assertion=a tenant, under the platform's credential should have gone through, and got 503 {"code":"unavailable"}
scenario=a_route_says_what_a_refusal_says seed=9 commit=1cfbc83fdf5ac9a030b8c22b71b274631d86d3e3 assertion=a first move should have gone through, and got 503 {"code":"unknown"}
scenario=a_route_says_what_a_refusal_says seed=10 commit=1cfbc83fdf5ac9a030b8c22b71b274631d86d3e3 assertion=a first move should have gone through, and got 503 {"code":"unavailable"}
scenario=a_route_says_what_a_refusal_says seed=11 commit=1cfbc83fdf5ac9a030b8c22b71b274631d86d3e3 assertion=a tenant, under the platform's credential should have gone through, and got 503 {"code":"unavailable"}
scenario=a_route_says_what_a_refusal_says seed=12 commit=1cfbc83fdf5ac9a030b8c22b71b274631d86d3e3 assertion=the app notes should have gone through, and got 503 {"code":"unavailable"}
scenario=a_route_says_what_a_refusal_says seed=13 commit=1cfbc83fdf5ac9a030b8c22b71b274631d86d3e3 assertion=https://a.example/site's binding of records should have gone through, and got 503 {"code":"unavailable"}
scenario=a_route_says_what_a_refusal_says seed=14 commit=1cfbc83fdf5ac9a030b8c22b71b274631d86d3e3 assertion=the cluster's first start got no answer from the cluster's platform log
scenario=a_route_says_what_a_refusal_says seed=15 commit=1cfbc83fdf5ac9a030b8c22b71b274631d86d3e3 assertion=a tenant, under the platform's credential should have gone through, and got 503 {"code":"unavailable"}
scenario=a_route_says_what_a_refusal_says seed=16 commit=1cfbc83fdf5ac9a030b8c22b71b274631d86d3e3 assertion=a tenant, under the platform's credential should have gone through, and got 503 {"code":"unavailable"}
scenario=a_route_says_what_a_refusal_says seed=17 commit=1cfbc83fdf5ac9a030b8c22b71b274631d86d3e3 assertion=closing a note should have gone through, and got 503 {"code":"unknown"}
scenario=a_route_says_what_a_refusal_says seed=18 commit=1cfbc83fdf5ac9a030b8c22b71b274631d86d3e3 assertion=https://a.example/site's binding of records should have gone through, and got 503 {"code":"unavailable"}
scenario=a_route_says_what_a_refusal_says seed=19 commit=1cfbc83fdf5ac9a030b8c22b71b274631d86d3e3 assertion=the app notes should have gone through, and got 503 {"code":"unavailable"}
scenario=a_caller_no_statement_permits_reaches_nothing seed=0 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=https://a.example/site's binding of records should have gone through, and got 503 {"code":"unavailable"}
scenario=a_caller_no_statement_permits_reaches_nothing seed=1 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=her first note should have gone through, and got 503 {"code":"unknown"}
scenario=a_caller_no_statement_permits_reaches_nothing seed=2 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the owner's proposal should have gone through, and got 503 {"code":"unavailable"}
scenario=a_caller_no_statement_permits_reaches_nothing seed=3 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the owner's proposal should have gone through, and got 503 {"code":"unavailable"}
scenario=a_caller_no_statement_permits_reaches_nothing seed=4 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=her first note should have gone through, and got 503 {"code":"unavailable"}
scenario=a_caller_no_statement_permits_reaches_nothing seed=5 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the cluster's first start got no answer from the cluster's platform log
scenario=a_caller_no_statement_permits_reaches_nothing seed=6 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the app notes should have gone through, and got 503 {"code":"unavailable"}
scenario=a_caller_no_statement_permits_reaches_nothing seed=7 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the app notes should have gone through, and got 503 {"code":"unavailable"}
scenario=a_caller_no_statement_permits_reaches_nothing seed=8 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=https://a.example/site's binding of records should have gone through, and got 503 {"code":"unavailable"}
scenario=a_caller_no_statement_permits_reaches_nothing seed=9 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=closing her second note should have gone through, and got 503 {"code":"unavailable"}
scenario=a_caller_no_statement_permits_reaches_nothing seed=10 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=an ask about a move should have gone through, and got 503 {"code":"unavailable"}
scenario=a_caller_no_statement_permits_reaches_nothing seed=11 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=https://a.example/site's binding of records should have gone through, and got 503 {"code":"unavailable"}
scenario=a_caller_no_statement_permits_reaches_nothing seed=12 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the app notes should have gone through, and got 503 {"code":"unavailable"}
scenario=a_caller_no_statement_permits_reaches_nothing seed=13 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the app notes should have gone through, and got 503 {"code":"unavailable"}
scenario=a_caller_no_statement_permits_reaches_nothing seed=14 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the cluster's first start got no answer from the cluster's platform log
scenario=a_caller_no_statement_permits_reaches_nothing seed=15 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=a tenant, under the platform's credential should have gone through, and got 503 {"code":"unavailable"}
scenario=a_caller_no_statement_permits_reaches_nothing seed=16 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=a tenant, under the platform's credential should have gone through, and got 503 {"code":"unavailable"}
scenario=a_caller_no_statement_permits_reaches_nothing seed=17 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=her first note should have gone through, and got 503 {"code":"unavailable"}
scenario=a_caller_no_statement_permits_reaches_nothing seed=18 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the owner's proposal should have gone through, and got 503 {"code":"unavailable"}
scenario=a_caller_no_statement_permits_reaches_nothing seed=19 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=https://a.example/site's binding of records should have gone through, and got 503 {"code":"unavailable"}
scenario=what_is_no_id_is_no_outage seed=0 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=https://a.example/site's binding of records should have gone through, and got 503 {"code":"unavailable"}
scenario=what_is_no_id_is_no_outage seed=2 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the owner's proposal should have gone through, and got 503 {"code":"unavailable"}
scenario=what_is_no_id_is_no_outage seed=3 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the owner's proposal should have gone through, and got 503 {"code":"unavailable"}
scenario=what_is_no_id_is_no_outage seed=5 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the cluster's first start got no answer from the cluster's platform log
scenario=what_is_no_id_is_no_outage seed=6 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the app notes should have gone through, and got 503 {"code":"unavailable"}
scenario=what_is_no_id_is_no_outage seed=7 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the app notes should have gone through, and got 503 {"code":"unavailable"}
scenario=what_is_no_id_is_no_outage seed=8 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=https://a.example/site's binding of records should have gone through, and got 503 {"code":"unavailable"}
scenario=what_is_no_id_is_no_outage seed=11 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=https://a.example/site's binding of records should have gone through, and got 503 {"code":"unavailable"}
scenario=what_is_no_id_is_no_outage seed=12 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the app notes should have gone through, and got 503 {"code":"unavailable"}
scenario=what_is_no_id_is_no_outage seed=13 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the app notes should have gone through, and got 503 {"code":"unavailable"}
scenario=what_is_no_id_is_no_outage seed=14 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the cluster's first start got no answer from the cluster's platform log
scenario=what_is_no_id_is_no_outage seed=15 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=a tenant, under the platform's credential should have gone through, and got 503 {"code":"unavailable"}
scenario=what_is_no_id_is_no_outage seed=16 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=a tenant, under the platform's credential should have gone through, and got 503 {"code":"unavailable"}
scenario=what_is_no_id_is_no_outage seed=18 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the owner's proposal should have gone through, and got 503 {"code":"unavailable"}
scenario=what_is_no_id_is_no_outage seed=19 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=https://a.example/site's binding of records should have gone through, and got 503 {"code":"unavailable"}
scenario=the_platform_logs_run_again_once_disks_have_room seed=0 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=https://a.example/site's binding of records should have gone through, and got 503 {"code":"unavailable"}
scenario=the_platform_logs_run_again_once_disks_have_room seed=1 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=a first move on a note should have gone through, and got 503 {"code":"unknown"}
scenario=the_platform_logs_run_again_once_disks_have_room seed=2 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the owner's proposal should have gone through, and got 503 {"code":"unavailable"}
scenario=the_platform_logs_run_again_once_disks_have_room seed=3 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the owner's proposal should have gone through, and got 503 {"code":"unavailable"}
scenario=the_platform_logs_run_again_once_disks_have_room seed=4 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=a first move on a note should have gone through, and got 503 {"code":"unavailable"}
scenario=the_platform_logs_run_again_once_disks_have_room seed=5 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the cluster's first start got no answer from the cluster's platform log
scenario=the_platform_logs_run_again_once_disks_have_room seed=6 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the app notes should have gone through, and got 503 {"code":"unavailable"}
scenario=the_platform_logs_run_again_once_disks_have_room seed=7 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the app notes should have gone through, and got 503 {"code":"unavailable"}
scenario=the_platform_logs_run_again_once_disks_have_room seed=8 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=https://a.example/site's binding of records should have gone through, and got 503 {"code":"unavailable"}
scenario=the_platform_logs_run_again_once_disks_have_room seed=11 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=https://a.example/site's binding of records should have gone through, and got 503 {"code":"unavailable"}
scenario=the_platform_logs_run_again_once_disks_have_room seed=12 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the app notes should have gone through, and got 503 {"code":"unavailable"}
scenario=the_platform_logs_run_again_once_disks_have_room seed=13 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the app notes should have gone through, and got 503 {"code":"unavailable"}
scenario=the_platform_logs_run_again_once_disks_have_room seed=14 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the cluster's first start got no answer from the cluster's platform log
scenario=the_platform_logs_run_again_once_disks_have_room seed=15 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=a tenant, under the platform's credential should have gone through, and got 503 {"code":"unavailable"}
scenario=the_platform_logs_run_again_once_disks_have_room seed=16 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=a tenant, under the platform's credential should have gone through, and got 503 {"code":"unavailable"}
scenario=the_platform_logs_run_again_once_disks_have_room seed=17 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=a first move on a note should have gone through, and got 503 {"code":"unavailable"}
scenario=the_platform_logs_run_again_once_disks_have_room seed=18 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the owner's proposal should have gone through, and got 503 {"code":"unavailable"}
scenario=the_platform_logs_run_again_once_disks_have_room seed=19 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=https://a.example/site's binding of records should have gone through, and got 503 {"code":"unavailable"}
scenario=a_key_past_its_limit_is_refused_as_past_it seed=0 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=https://a.example/site's binding of records should have gone through, and got 503 {"code":"unavailable"}
scenario=a_key_past_its_limit_is_refused_as_past_it seed=1 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=a first move on a note should have gone through, and got 503 {"code":"unknown"}
scenario=a_key_past_its_limit_is_refused_as_past_it seed=2 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the owner's proposal should have gone through, and got 503 {"code":"unavailable"}
scenario=a_key_past_its_limit_is_refused_as_past_it seed=3 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the owner's proposal should have gone through, and got 503 {"code":"unavailable"}
scenario=a_key_past_its_limit_is_refused_as_past_it seed=4 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=a first move on a note should have gone through, and got 503 {"code":"unavailable"}
scenario=a_key_past_its_limit_is_refused_as_past_it seed=5 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the cluster's first start got no answer from the cluster's platform log
scenario=a_key_past_its_limit_is_refused_as_past_it seed=6 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the app notes should have gone through, and got 503 {"code":"unavailable"}
scenario=a_key_past_its_limit_is_refused_as_past_it seed=7 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the app notes should have gone through, and got 503 {"code":"unavailable"}
scenario=a_key_past_its_limit_is_refused_as_past_it seed=8 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=https://a.example/site's binding of records should have gone through, and got 503 {"code":"unavailable"}
scenario=a_key_past_its_limit_is_refused_as_past_it seed=11 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=https://a.example/site's binding of records should have gone through, and got 503 {"code":"unavailable"}
scenario=a_key_past_its_limit_is_refused_as_past_it seed=12 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the app notes should have gone through, and got 503 {"code":"unavailable"}
scenario=a_key_past_its_limit_is_refused_as_past_it seed=13 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the app notes should have gone through, and got 503 {"code":"unavailable"}
scenario=a_key_past_its_limit_is_refused_as_past_it seed=14 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the cluster's first start got no answer from the cluster's platform log
scenario=a_key_past_its_limit_is_refused_as_past_it seed=15 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=a tenant, under the platform's credential should have gone through, and got 503 {"code":"unavailable"}
scenario=a_key_past_its_limit_is_refused_as_past_it seed=16 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=a tenant, under the platform's credential should have gone through, and got 503 {"code":"unavailable"}
scenario=a_key_past_its_limit_is_refused_as_past_it seed=17 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=a first move on a note should have gone through, and got 503 {"code":"unavailable"}
scenario=a_key_past_its_limit_is_refused_as_past_it seed=18 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=the owner's proposal should have gone through, and got 503 {"code":"unavailable"}
scenario=a_key_past_its_limit_is_refused_as_past_it seed=19 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=https://a.example/site's binding of records should have gone through, and got 503 {"code":"unavailable"}

The world's own fault does not hold (row B3-10): `outage_begins` crashes every node and `disks_fill` fills every disk,
and the schedule the one client waits under brings the nodes back and frees the disks while it waits. So a request "in
an outage" is answered by a cluster that is up (a good credential's goes through, and its "never_" body is kept in a
row; an unknown or forged one is told what it is), and a move "on a full disk" commits. Production answers each rightly
for the cluster it met.

scenario=a_failed_commit_says_what_failed seed=9 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=a commit that failed on a full disk was answered 200 {"actor":"ta426317831d3dc446094186ffe2755ef-a88e1cf5ccb3249b766e973e6cda4eea9-Note-n1","position":1,"chain_head":"","bundle":"9bd0283cb909d5336f8010cb7b2b91bab876f49932a071aa30dacfa6407f4e41","mark":"recorded"}
scenario=an_outage_is_no_verdict_on_a_credential seed=1 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=transition 1655: ta426317831d3dc446094186ffe2755ef-platform: the row under commit/00000000000000000003 holds never_
scenario=an_outage_is_no_verdict_on_a_credential seed=2 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=an unknown issuer's credential in an outage should have been answered unavailable, and got 401 {"code":"unknown_issuer"}
scenario=an_outage_is_no_verdict_on_a_credential seed=3 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=a forged credential in an outage should have been answered unavailable, and got 401 {"code":"bad_signature"}
scenario=an_outage_is_no_verdict_on_a_credential seed=9 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=transition 1986: ta426317831d3dc446094186ffe2755ef-platform: the row under commit/00000000000000000003 holds never_
scenario=an_outage_is_no_verdict_on_a_credential seed=17 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=transition 1322: teaca29d548843eae4646f3be4859ff31-platform: the row under commit/00000000000000000003 holds never_
scenario=the_platform_logs_run_again_once_disks_have_room seed=9 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=a move went through with every node's disk full: 200 {"actor":"ta426317831d3dc446094186ffe2755ef-a88e1cf5ccb3249b766e973e6cda4eea9-Note-n1","position":1,"chain_head":"","bundle":"9bd0283cb909d5336f8010cb7b2b91bab876f49932a071aa30dacfa6407f4e41","mark":"recorded"}

Under study (row B3-11): `commits` reads a log through the client and takes its holder's copy; here the read was
answered and no node holds the log ready. Not yet read further: either the door answered the read on its own listing of
no files, or the holder was no longer ready.

scenario=two_tenants_race_for_one_pair seed=0 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=teaca29d548843eae4646f3be4859ff31-platform answered and no node holds it
scenario=two_tenants_race_for_one_pair seed=1 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=ta426317831d3dc446094186ffe2755ef-platform answered and no node holds it
scenario=two_tenants_race_for_one_pair seed=2 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=ta426317831d3dc446094186ffe2755ef-platform answered and no node holds it
scenario=two_tenants_race_for_one_pair seed=3 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=t261c6b3e229663c314935bf7c4b2343d-platform answered and no node holds it
scenario=two_tenants_race_for_one_pair seed=4 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=t10421e25a0cd8f0ea5b592d9a8d7b508-platform answered and no node holds it
scenario=two_tenants_race_for_one_pair seed=6 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=teaca29d548843eae4646f3be4859ff31-platform answered and no node holds it
scenario=two_tenants_race_for_one_pair seed=7 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=teaca29d548843eae4646f3be4859ff31-platform answered and no node holds it
scenario=two_tenants_race_for_one_pair seed=9 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=ta426317831d3dc446094186ffe2755ef-platform answered and no node holds it
scenario=two_tenants_race_for_one_pair seed=10 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=teaca29d548843eae4646f3be4859ff31-platform answered and no node holds it
scenario=two_tenants_race_for_one_pair seed=12 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=teaca29d548843eae4646f3be4859ff31-platform answered and no node holds it
scenario=two_tenants_race_for_one_pair seed=13 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=teaca29d548843eae4646f3be4859ff31-platform answered and no node holds it
scenario=two_tenants_race_for_one_pair seed=17 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=teaca29d548843eae4646f3be4859ff31-platform answered and no node holds it
scenario=two_tenants_race_for_one_pair seed=18 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=t261c6b3e229663c314935bf7c4b2343d-platform answered and no node holds it
scenario=two_tenants_race_for_one_pair seed=19 commit=4e6b2f4f93e47c2d7037b63ff905d4778e5d2fdc assertion=teaca29d548843eae4646f3be4859ff31-platform answered and no node holds it

At the base, main 8c72881f6, with the world's own client, seeds 0-19 once (run main-8c72881f6, ws-4, 05:13-06:08 UTC, 11
Nov), three were red, each with its trace: seed 6 e70d5c5c48ca9d45, seed 7 ad93c7f2a05b4e08, seed 15 1533f8feadcaf11e.
With a planted door that answers an actor with files as one with none (scratch, never committed), seeds 0-2: here every
seed fails "a tenant, under the platform's credential should have gone through, and got 401 {"code":"unknown_issuer"}";
at the base the plant passes, the world's asks having gone past the door.

scenario=a_failed_commit_says_what_failed seed=6 commit=8c72881f66624b7b78f624209b0e35a47fae421d assertion=a commit that failed on a full disk was answered 503 {"code":"unknown"}
scenario=a_failed_commit_says_what_failed seed=7 commit=8c72881f66624b7b78f624209b0e35a47fae421d assertion=a commit that failed on a full disk was answered 503 {"code":"unknown"}
scenario=a_failed_commit_says_what_failed seed=15 commit=8c72881f66624b7b78f624209b0e35a47fae421d assertion=a commit that failed on a full disk was answered 503 {"code":"unknown"}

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
store and network, an answer lost at the I/O boundary), at the checks' seeds on `work/dstp-c-waits` 3363c84c8, these
scenarios fail where main's own run does not. They stay in the checks, red where they fail; no scenario, assertion or bound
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

## Red with faults drawn in drive and in every tick of a pass (decision 187, stream C, 11 November)

Since a5a8b009a, a scenario's own `Sim::drive` draws the seed's faults between its steps, and every tick of a pass draws
with its Advance and its Timer, both only while the run's faults are on. Before that, a drive drew none, and a pass drew
one only after a work step. At the checks' seeds these scenarios fail at a5a8b009a, and they did not fail on main just
before it (ba3c1e147). They stay in the checks, red where they fail; no scenario, assertion or bound here changed for it.
Each line says what it said and why, as far as that is known:

- `a_key_past_its_limit_is_refused_as_past_it` seeds 1,2: "a move under a key of exactly its limit should have gone thr". Cause: one ask under faults, none again under its key (B: the one client).
- `a_path_names_the_record_it_moves` seeds 2: "the owner's proposal should have gone through, and got 503 {". Cause: one ask under faults, none again under its key (B: the one client).
- `a_token_acts_in_its_issuers_tenant_alone` seeds 1,3,9,12: "a's person naming b in a header should have been refused as". Cause: one ask under faults, none again under its key (B: the one client).
- `history_route_walks_a_records_pages` seeds 3,7,10: "https://b.example/site's binding of records should have gone". Cause: one ask under faults, none again under its key (B: the one client).
- `read_route_answers_what_the_door_minted` seeds 1,3,10: "the move that makes the record should have gone through, and". Cause: one ask under faults, none again under its key (B: the one client).
- `the_platform_logs_run_again_once_disks_have_room` seeds 2,9: "the owner's proposal should have gone through, and got 503 {". Cause: one ask under faults, none again under its key (B: the one client).
- `what_is_no_id_is_no_outage` seeds 2,3,7,13: "the owner's proposal should have gone through, and got 503 {". Cause: one ask under faults, none again under its key (B: the one client).

## Red another way with a stopped node's exit (sim-core-2, the lead's Q2, 11 November)

Since be84d450e, which lands with this section, a node whose runtime stops ends that life, as a real node's `std::process::exit(1)` does on `Event::Stopped`. A run then takes one more crash step after each stop, so every later draw of its seed moves, and which seeds fail, and how, moves with it. The lead read the change by failure kind, not seed by seed (about 6:08 pm, 11 November). These scenarios are frozen under decision 189, so this is a record, not a fix: no scenario, assertion or bound here changed.

What ran: each scenario of this folder that pre-push found red here and not on main at the tip (run/logs/sc2-q2/prepush-at-79b0da5dc.log), by `temper-v2 dst` at seeds 0 to 2 and at each seed its folder's RED.md names. A scenario that only went green was not run. It ran on ws-10, at 79b0da5dc (the exit on main, with this section's first cut) and at its base, main fd0748d24 (run/logs/sc2-q2/moved-at-79b0da5dc-and-fd0748d24.log). Each pair at seeds 0 to 2 whose words changed, with numbers set aside, is below:

- `a_caller_no_statement_permits_reaches_nothing` seed 0, red another way. Now: "the app notes should have gone through, and got 503 {"code":"unavailable"}". At the base: "the owner's proposal should have gone through, and got 503 {"code":"unavailable"}".
- `a_caller_no_statement_permits_reaches_nothing` seed 1, red another way. Now: "the app notes should have gone through, and got 503 {"code":"unavailable"}". At the base: "the owner's proposal should have gone through, and got 503 {"code":"unavailable"}".
- `a_caller_the_policy_refuses_hears_only_that` seed 0, red another way. Now: "the app notes should have gone through, and got 503 {"code":"unavailable"}". At the base: "the owner's proposal should have gone through, and got 503 {"code":"unavailable"}".
- `a_caller_the_policy_refuses_hears_only_that` seed 1, red another way. Now: "the app notes should have gone through, and got 503 {"code":"unavailable"}". At the base: "the owner's proposal should have gone through, and got 503 {"code":"unavailable"}".
- `a_failed_commit_says_what_failed` seed 0, red another way. Now: "the app notes should have gone through, and got 503 {"code":"unavailable"}". At the base: "the owner's proposal should have gone through, and got 503 {"code":"unavailable"}".
- `a_failed_commit_says_what_failed` seed 1, red another way. Now: "the app notes should have gone through, and got 503 {"code":"unavailable"}". At the base: "the owner's proposal should have gone through, and got 503 {"code":"unavailable"}".
- `a_key_past_its_limit_is_refused_as_past_it` seed 0, red another way. Now: "the app notes should have gone through, and got 503 {"code":"unavailable"}". At the base: "the owner's proposal should have gone through, and got 503 {"code":"unavailable"}".
- `a_key_past_its_limit_is_refused_as_past_it` seed 1, red another way. Now: "the app notes should have gone through, and got 503 {"code":"unavailable"}". At the base: "the owner's proposal should have gone through, and got 503 {"code":"unavailable"}".
- `an_outage_is_no_verdict_on_a_credential` seed 1, red another way. Now: "a forged credential in an outage should have been answered unavailable, and got 401 {"code":"bad_signature"}". At the base: "transition 1728: t261c6b3e229663c314935bf7c4b2343d-platform: the row under commit/00000000000000000003 holds never_".
- `a_path_names_the_record_it_moves` seed 0, red another way. Now: "the app notes should have gone through, and got 503 {"code":"unavailable"}". At the base: "the owner's proposal should have gone through, and got 503 {"code":"unavailable"}".
- `a_path_names_the_record_it_moves` seed 1, red another way. Now: "the app notes should have gone through, and got 503 {"code":"unavailable"}". At the base: "the owner's proposal should have gone through, and got 503 {"code":"unavailable"}".
- `a_quint_app_answers_its_own_tenant` seed 0, red another way. Now: "a proposal from a stranger to this app should have been refused with a typed reason, and got 503 {"code":"unavailable"}". At the base: "a move before any bundle should have been refused with a typed reason, and got 503 {"code":"unavailable"}".
- `a_quint_app_answers_its_own_tenant` seed 1, green now. At the base: "a bundle that does not parse should have been refused with a typed reason, and got 503 {"code":"unavailable"}".
- `a_route_says_what_a_refusal_says` seed 0, red another way. Now: "the owner's proposal should have gone through, and got 503 {"code":"unavailable"}". At the base: "a first move should have gone through, and got 503 {"code":"unavailable"}".
- `a_route_says_what_a_refusal_says` seed 1, red another way. Now: "the same ask again should have gone through, and got 503 {"code":"unavailable"}". At the base: "closing a note should have gone through, and got 503 {"code":"unavailable"}".
- `a_route_says_what_a_refusal_says` seed 2, red another way. Now: "closing a note should have gone through, and got 503 {"code":"unavailable","failed":"store","words":"the store could not answer"}". At the base: "a move on a record that is not there should have been refused as no_such_record, and got 503 {"code":"unavailable"}".
- `a_token_acts_in_its_issuers_tenant_alone` seed 0, red another way. Now: "a's person moving on b's app should have been refused with a typed reason, and got 503 {"code":"unavailable"}". At the base: "the app made-in-b-first should have gone through, and got 503 {"code":"unavailable"}".
- `a_token_acts_in_its_issuers_tenant_alone` seed 2, red another way. Now: "a's person naming a should have gone through, and got 503 {"code":"unavailable"}". At the base: "a's person naming b in a header should have been refused as names_another_tenant, and got 503 {"code":"unavailable"}".
- `history_route_walks_a_records_pages` seed 0, green now. At the base: "the owner's proposal should have gone through, and got 503 {"code":"unavailable"}".
- `history_route_walks_a_records_pages` seed 1, newly red: "the owner's proposal should have gone through, and got 503 {"code":"unavailable"}".
- `history_route_walks_a_records_pages` seed 2, red another way. Now: "a history for another tenant's person should have been refused with a typed reason, and got 503 {"code":"unavailable"}". At the base: "a move of the record should have gone through, and got 503 {"code":"unavailable"}".
- `marks_say_who_makes_an_app` seed 1, newly red: "the app by-both-agent should have gone through, and got 503 {"code":"unavailable"}".
- `read_route_answers_what_the_door_minted` seed 0, green now. At the base: "the owner's proposal should have gone through, and got 503 {"code":"unavailable"}".
- `read_route_answers_what_the_door_minted` seed 1, newly red: "the owner's proposal should have gone through, and got 503 {"code":"unavailable"}".
- `read_route_answers_what_the_door_minted` seed 2, red another way. Now: "a read from another tenant's person should have been refused with a typed reason, and got 503 {"code":"unavailable"}". At the base: "the owner's read after the move should have gone through, and got 503 {"code":"unavailable"}".
- `the_platform_logs_run_again_once_disks_have_room` seed 0, red another way. Now: "the app notes should have gone through, and got 503 {"code":"unavailable"}". At the base: "the owner's proposal should have gone through, and got 503 {"code":"unavailable"}".
- `the_platform_logs_run_again_once_disks_have_room` seed 1, red another way. Now: "the app notes should have gone through, and got 503 {"code":"unavailable"}". At the base: "the owner's proposal should have gone through, and got 503 {"code":"unavailable"}".
- `what_is_no_id_is_no_outage` seed 0, red another way. Now: "the app notes should have gone through, and got 503 {"code":"unavailable"}". At the base: "the owner's proposal should have gone through, and got 503 {"code":"unavailable"}".
- `what_is_no_id_is_no_outage` seed 1, red another way. Now: "the app notes should have gone through, and got 503 {"code":"unavailable"}". At the base: "the owner's proposal should have gone through, and got 503 {"code":"unavailable"}".
- Beyond seeds 0 to 2, at the seeds this file names, 168 more pairs moved, in `a_caller_no_statement_permits_reaches_nothing`, `a_caller_the_policy_refuses_hears_only_that`, `a_failed_commit_says_what_failed`, `a_key_past_its_limit_is_refused_as_past_it`, `a_path_names_the_record_it_moves`, `a_quint_app_answers_its_own_tenant`, `a_route_says_what_a_refusal_says`, `a_token_acts_in_its_issuers_tenant_alone`, `an_outage_is_no_verdict_on_a_credential`, `history_route_walks_a_records_pages`, `marks_say_who_makes_an_app`, `read_route_answers_what_the_door_minted`, `the_platform_logs_run_again_once_disks_have_room`, `what_is_no_id_is_no_outage`. Each is in the log, where it failed, with its whole words. Seeds 0 to 2 are the checks', and the ones pre-push compared.

Each pair newly red at seeds 0 to 2, as `dst` printed it at 79b0da5dc:

scenario=history_route_walks_a_records_pages seed=1 commit=79b0da5dc52112fc7cb90766a0cef1f7be1c594c assertion=the owner's proposal should have gone through, and got 503 {"code":"unavailable"}
scenario=marks_say_who_makes_an_app seed=1 commit=79b0da5dc52112fc7cb90766a0cef1f7be1c594c assertion=the app by-both-agent should have gone through, and got 503 {"code":"unavailable"}
scenario=read_route_answers_what_the_door_minted seed=1 commit=79b0da5dc52112fc7cb90766a0cef1f7be1c594c assertion=the owner's proposal should have gone through, and got 503 {"code":"unavailable"}

## Frozen reds of owners out, step 3b and C1 (decision 191 (l), (p) B1, C1 and D; owners-kernel, about 10:47 pm, 11 Nov)

Run by `temper-v2 dst all --seeds 1` on ws-8 at work/kernel-owners-door d3a6351e5 and at main's code 41ae3bb30 (main 6f1cf1040 with only checks/44-vault-runs and docs/first-run/vault.qnt taken from the joint branch). Under decision 191 (p) D they are recorded as frozen reds and their files are not edited. Owner: none to fix (frozen); D deletes them once the suite covers S-POLICY-09, S-LOG-11 and S-EVOLVE-01.

Red at the tip and green at main's code, in the tip's words, cut at 200 characters:

- `a_caller_no_statement_permits_reaches_nothing` seeds 10,11,17: "the owner's proposal should have gone through, and got 403 {"code":"not_allowed"}". Why: the node was started with the app's bundle, so the pointer names it from position 0 and B1's window, while the app serves no bundle, never opens; that bundle's policy permits no person to propose, check or deploy (S-POLICY-09). Whether the maker's first bundle goes through here anyway is held for Sesh (run/held-for-sesh.md, owners-spec's row of the B1 reading; review run/reviews/joint-owners-out-1342b804d.md).
- `a_failed_commit_says_what_failed` seeds 5,11,14: "the owner's proposal should have gone through, and got 403 {"code":"not_allowed"}". Why: the node was started with the app's bundle, so the pointer names it from position 0 and B1's window, while the app serves no bundle, never opens; that bundle's policy permits no person to propose, check or deploy (S-POLICY-09). Whether the maker's first bundle goes through here anyway is held for Sesh (run/held-for-sesh.md, owners-spec's row of the B1 reading; review run/reviews/joint-owners-out-1342b804d.md).
- `a_key_past_its_limit_is_refused_as_past_it` seeds 5,11,15,17: "the owner's proposal should have gone through, and got 403 {"code":"not_allowed"}". Why: the node was started with the app's bundle, so the pointer names it from position 0 and B1's window, while the app serves no bundle, never opens; that bundle's policy permits no person to propose, check or deploy (S-POLICY-09). Whether the maker's first bundle goes through here anyway is held for Sesh (run/held-for-sesh.md, owners-spec's row of the B1 reading; review run/reviews/joint-owners-out-1342b804d.md).
- `a_path_names_the_record_it_moves` seeds 4,5,11,14,17: "the owner's proposal should have gone through, and got 403 {"code":"not_allowed"}". Why: the node was started with the app's bundle, so the pointer names it from position 0 and B1's window, while the app serves no bundle, never opens; that bundle's policy permits no person to propose, check or deploy (S-POLICY-09). Whether the maker's first bundle goes through here anyway is held for Sesh (run/held-for-sesh.md, owners-spec's row of the B1 reading; review run/reviews/joint-owners-out-1342b804d.md).
- `a_quint_app_answers_its_own_tenant` seeds 1,3,10,11: "the owner's proposal of a bundle the gate admits should have gone through, and got 403 {"code":"not_allowed"}". Why: the node was started with the app's bundle, so the pointer names it from position 0 and B1's window, while the app serves no bundle, never opens; that bundle's policy permits no person to propose, check or deploy (S-POLICY-09). Whether the maker's first bundle goes through here anyway is held for Sesh (run/held-for-sesh.md, owners-spec's row of the B1 reading; review run/reviews/joint-owners-out-1342b804d.md).
- `a_route_says_what_a_refusal_says` seeds 3,10: "the owner's proposal should have gone through, and got 403 {"code":"not_allowed"}". Why: the node was started with the app's bundle, so the pointer names it from position 0 and B1's window, while the app serves no bundle, never opens; that bundle's policy permits no person to propose, check or deploy (S-POLICY-09). Whether the maker's first bundle goes through here anyway is held for Sesh (run/held-for-sesh.md, owners-spec's row of the B1 reading; review run/reviews/joint-owners-out-1342b804d.md).
- `history_route_walks_a_records_pages` seeds 0,3,5,11: "the owner's proposal should have gone through, and got 403 {"code":"not_allowed"}". Why: the node was started with the app's bundle, so the pointer names it from position 0 and B1's window, while the app serves no bundle, never opens; that bundle's policy permits no person to propose, check or deploy (S-POLICY-09). Whether the maker's first bundle goes through here anyway is held for Sesh (run/held-for-sesh.md, owners-spec's row of the B1 reading; review run/reviews/joint-owners-out-1342b804d.md).
- `read_route_answers_what_the_door_minted` seeds 0,3,5,11,12: "the owner's proposal should have gone through, and got 403 {"code":"not_allowed"}". Why: the node was started with the app's bundle, so the pointer names it from position 0 and B1's window, while the app serves no bundle, never opens; that bundle's policy permits no person to propose, check or deploy (S-POLICY-09). Whether the maker's first bundle goes through here anyway is held for Sesh (run/held-for-sesh.md, owners-spec's row of the B1 reading; review run/reviews/joint-owners-out-1342b804d.md).
- `the_platform_logs_run_again_once_disks_have_room` seeds 4,5,11,14: "the owner's proposal should have gone through, and got 403 {"code":"not_allowed"}". Why: the node was started with the app's bundle, so the pointer names it from position 0 and B1's window, while the app serves no bundle, never opens; that bundle's policy permits no person to propose, check or deploy (S-POLICY-09). Whether the maker's first bundle goes through here anyway is held for Sesh (run/held-for-sesh.md, owners-spec's row of the B1 reading; review run/reviews/joint-owners-out-1342b804d.md).
- `what_is_no_id_is_no_outage` seeds 5,6,7,11,14,15: "the owner's proposal should have gone through, and got 403 {"code":"not_allowed"}". Why: the node was started with the app's bundle, so the pointer names it from position 0 and B1's window, while the app serves no bundle, never opens; that bundle's policy permits no person to propose, check or deploy (S-POLICY-09). Whether the maker's first bundle goes through here anyway is held for Sesh (run/held-for-sesh.md, owners-spec's row of the B1 reading; review run/reviews/joint-owners-out-1342b804d.md).

Red on main already and red another way at the tip, main's words then the tip's, each cut at 120 characters:

- `a_caller_no_statement_permits_reaches_nothing` seeds 4,5,6,7,8,13,14,15: main "closing her second note should have gone through, and got 503 {"code":"unavailable"}"; tip "the owner's proposal should have gone through, and got 403 {"code":"not_allowed"}". Why: the node was started with the app's bundle, so the pointer names it from position 0 and B1's window, while the app serves no bundle, never opens; that bundle's policy permits no person to propose, check or deploy (S-POLICY-09). Whether the maker's first bundle goes through here anyway is held for Sesh (run/held-for-sesh.md, owners-spec's row of the B1 reading; review run/reviews/joint-owners-out-1342b804d.md).
- `a_caller_the_policy_refuses_hears_only_that` seeds 4,5,6,7,8,10,11,13,14,15,17: main "with no permit, a read of a note just written answered 503 {"code":"unavailable"}, and before it answered 403 {"code":"n"; tip "the owner's proposal should have gone through, and got 403 {"code":"not_allowed"}". Why: the node was started with the app's bundle, so the pointer names it from position 0 and B1's window, while the app serves no bundle, never opens; that bundle's policy permits no person to propose, check or deploy (S-POLICY-09). Whether the maker's first bundle goes through here anyway is held for Sesh (run/held-for-sesh.md, owners-spec's row of the B1 reading; review run/reviews/joint-owners-out-1342b804d.md).
- `a_failed_commit_says_what_failed` seeds 4,6,7,8,13,15,17: main "a commit that failed on a full disk was answered 503 {"code":"unknown"}"; tip "the owner's proposal should have gone through, and got 403 {"code":"not_allowed"}". Why: the node was started with the app's bundle, so the pointer names it from position 0 and B1's window, while the app serves no bundle, never opens; that bundle's policy permits no person to propose, check or deploy (S-POLICY-09). Whether the maker's first bundle goes through here anyway is held for Sesh (run/held-for-sesh.md, owners-spec's row of the B1 reading; review run/reviews/joint-owners-out-1342b804d.md).
- `a_key_past_its_limit_is_refused_as_past_it` seeds 4,6,7,8,13,14: main "a move under a key of exactly its limit should have gone through, and got 503 {"code":"unavailable"}"; tip "the owner's proposal should have gone through, and got 403 {"code":"not_allowed"}". Why: the node was started with the app's bundle, so the pointer names it from position 0 and B1's window, while the app serves no bundle, never opens; that bundle's policy permits no person to propose, check or deploy (S-POLICY-09). Whether the maker's first bundle goes through here anyway is held for Sesh (run/held-for-sesh.md, owners-spec's row of the B1 reading; review run/reviews/joint-owners-out-1342b804d.md).
- `a_path_names_the_record_it_moves` seeds 6,7,8,13,15: main "a first move on a note should have gone through, and got 503 {"code":"unavailable"}"; tip "the owner's proposal should have gone through, and got 403 {"code":"not_allowed"}". Why: the node was started with the app's bundle, so the pointer names it from position 0 and B1's window, while the app serves no bundle, never opens; that bundle's policy permits no person to propose, check or deploy (S-POLICY-09). Whether the maker's first bundle goes through here anyway is held for Sesh (run/held-for-sesh.md, owners-spec's row of the B1 reading; review run/reviews/joint-owners-out-1342b804d.md).
- `a_quint_app_answers_its_own_tenant` seeds 9,12: main "the owner's proposal of a bundle the gate admits should have gone through, and got 503 {"code":"unavailable"}"; tip "the owner's proposal of a bundle the gate admits should have gone through, and got 403 {"code":"not_allowed"}". Why: the node was started with the app's bundle, so the pointer names it from position 0 and B1's window, while the app serves no bundle, never opens; that bundle's policy permits no person to propose, check or deploy (S-POLICY-09). Whether the maker's first bundle goes through here anyway is held for Sesh (run/held-for-sesh.md, owners-spec's row of the B1 reading; review run/reviews/joint-owners-out-1342b804d.md).
- `a_route_says_what_a_refusal_says` seeds 0,1,2,5,6,7,9,11,12,14,15: main "the owner's proposal should have gone through, and got 503 {"code":"unavailable"}"; tip "the owner's proposal should have gone through, and got 403 {"code":"not_allowed"}". Why: the node was started with the app's bundle, so the pointer names it from position 0 and B1's window, while the app serves no bundle, never opens; that bundle's policy permits no person to propose, check or deploy (S-POLICY-09). Whether the maker's first bundle goes through here anyway is held for Sesh (run/held-for-sesh.md, owners-spec's row of the B1 reading; review run/reviews/joint-owners-out-1342b804d.md).
- `history_route_walks_a_records_pages` seeds 1,2,6,7,10,12,14,15: main "the owner's proposal should have gone through, and got 503 {"code":"unavailable"}"; tip "the owner's proposal should have gone through, and got 403 {"code":"not_allowed"}". Why: the node was started with the app's bundle, so the pointer names it from position 0 and B1's window, while the app serves no bundle, never opens; that bundle's policy permits no person to propose, check or deploy (S-POLICY-09). Whether the maker's first bundle goes through here anyway is held for Sesh (run/held-for-sesh.md, owners-spec's row of the B1 reading; review run/reviews/joint-owners-out-1342b804d.md).
- `read_route_answers_what_the_door_minted` seeds 1,2,6,7,10,14,15: main "the owner's proposal should have gone through, and got 503 {"code":"unavailable"}"; tip "the owner's proposal should have gone through, and got 403 {"code":"not_allowed"}". Why: the node was started with the app's bundle, so the pointer names it from position 0 and B1's window, while the app serves no bundle, never opens; that bundle's policy permits no person to propose, check or deploy (S-POLICY-09). Whether the maker's first bundle goes through here anyway is held for Sesh (run/held-for-sesh.md, owners-spec's row of the B1 reading; review run/reviews/joint-owners-out-1342b804d.md).
- `the_platform_logs_run_again_once_disks_have_room` seeds 6,7,8,13,15,17: main "a first move on a note should have gone through, and got 503 {"code":"unavailable"}"; tip "the owner's proposal should have gone through, and got 403 {"code":"not_allowed"}". Why: the node was started with the app's bundle, so the pointer names it from position 0 and B1's window, while the app serves no bundle, never opens; that bundle's policy permits no person to propose, check or deploy (S-POLICY-09). Whether the maker's first bundle goes through here anyway is held for Sesh (run/held-for-sesh.md, owners-spec's row of the B1 reading; review run/reviews/joint-owners-out-1342b804d.md).
- `what_is_no_id_is_no_outage` seeds 8,13: main "the owner's proposal should have gone through, and got 503 {"code":"unavailable"}"; tip "the owner's proposal should have gone through, and got 403 {"code":"not_allowed"}". Why: the node was started with the app's bundle, so the pointer names it from position 0 and B1's window, while the app serves no bundle, never opens; that bundle's policy permits no person to propose, check or deploy (S-POLICY-09). Whether the maker's first bundle goes through here anyway is held for Sesh (run/held-for-sesh.md, owners-spec's row of the B1 reading; review run/reviews/joint-owners-out-1342b804d.md).
