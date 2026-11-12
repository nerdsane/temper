# Red

S-DOOR-08. Each scenario ran at the commit below through the real nodes, the kernel's one client and the simulator's outside world, with the door's real types in `crates/temper-egress/src/door.rs` and their bodies not yet doing the work: `EgressDoor::call` refuses every request as `NotDeclared`, `Refused::next_move` gives no move, and `RefusedFor::word` gives no word. Each failed on its own assertion.

scenario=door_refuses_private_addresses_in_any_form seed=1 commit=6b44d85e87bf02f8a1973c4dbb91dad8364de109 assertion=a name that answers 10.0.0.1 had to be refused for its address, and was refused at hop 0: NotDeclared
scenario=door_checks_the_address_it_reached seed=1 commit=6b44d85e87bf02f8a1973c4dbb91dad8364de109 assertion=a name about to rebind to 127.0.0.1 was refused at hop 0: NotDeclared
scenario=door_checks_every_redirect_hop seed=1 commit=6b44d85e87bf02f8a1973c4dbb91dad8364de109 assertion=a redirect to http://evil.example/@api.declared.example/ after 2 others had to be refused for its target, and was refused at hop 0: NotDeclared
scenario=door_parses_a_destination_once seed=1 commit=6b44d85e87bf02f8a1973c4dbb91dad8364de109 assertion="a/./b/../c" on api had to be answered, and was refused at hop 0: NotDeclared
scenario=door_drops_a_supplied_host_header seed=1 commit=6b44d85e87bf02f8a1973c4dbb91dad8364de109 assertion=a call with headers [("hOsT", "api.declared.example:8080"), ("x-note", "kept")] had to be answered, and was refused at hop 0: NotDeclared
scenario=door_refusal_goes_to_the_next_move seed=1 commit=6b44d85e87bf02f8a1973c4dbb91dad8364de109 assertion=lookup x was refused for the wrong cause: NotDeclared

The lines above can no longer count: the scenarios moved from a wrapper of their own around the real machine to `MachineFrom`, so that they hold no `impl ActorMachine`, which `checks/47-determinism` refuses outside the sample folders. That edited `world.rs`, which all six share. What each scenario asserts did not change, and the door's bodies are as unfinished as they were. Each scenario ran again at the commit below and failed on its own assertion on five seeds of five. These ran on a build workspace, through `ws-run`, so the simulator's record of them is in that workspace's clone.

scenario=door_refuses_private_addresses_in_any_form seed=1 commit=db09771efac17c3752d271b479121448b276c10a assertion=a name that answers 10.0.0.1 had to be refused for its address, and was refused at hop 0: NotDeclared
scenario=door_checks_the_address_it_reached seed=1 commit=db09771efac17c3752d271b479121448b276c10a assertion=a name about to rebind to 127.0.0.1 was refused at hop 0: NotDeclared
scenario=door_checks_every_redirect_hop seed=1 commit=db09771efac17c3752d271b479121448b276c10a assertion=a redirect to http://evil.example/@api.declared.example/ after 2 others had to be refused for its target, and was refused at hop 0: NotDeclared
scenario=door_parses_a_destination_once seed=1 commit=db09771efac17c3752d271b479121448b276c10a assertion="a/./b/../c" on api had to be answered, and was refused at hop 0: NotDeclared
scenario=door_drops_a_supplied_host_header seed=1 commit=db09771efac17c3752d271b479121448b276c10a assertion=a call with headers [("hOsT", "api.declared.example:8080"), ("x-note", "kept")] had to be answered, and was refused at hop 0: NotDeclared
scenario=door_refusal_goes_to_the_next_move seed=1 commit=db09771efac17c3752d271b479121448b276c10a assertion=lookup x was refused for the wrong cause: NotDeclared

The lines above can no longer count either: another unit's scenarios added lines to `crates/temper-scenarios/src/main.rs` on main, and the ledger forgives added lines in a `mod.rs` and not there. Nothing here changed. Each scenario ran again at the commit below, with main merged in, and failed on its own assertion. A landing must find nothing changed under `scenarios/` and `crates/temper-scenarios/` since this commit but a new file, a `RED.md`, another scenario's own file or a line added to a `mod.rs`, or these lines go the way of those above.

scenario=door_refuses_private_addresses_in_any_form seed=1 commit=7d675fe34370406c11cb1a3546179fb98681c0a9 assertion=a name that answers 10.0.0.1 had to be refused for its address, and was refused at hop 0: NotDeclared
scenario=door_checks_the_address_it_reached seed=1 commit=7d675fe34370406c11cb1a3546179fb98681c0a9 assertion=a name about to rebind to 127.0.0.1 was refused at hop 0: NotDeclared
scenario=door_checks_every_redirect_hop seed=1 commit=7d675fe34370406c11cb1a3546179fb98681c0a9 assertion=a redirect to http://evil.example/@api.declared.example/ after 2 others had to be refused for its target, and was refused at hop 0: NotDeclared
scenario=door_parses_a_destination_once seed=1 commit=7d675fe34370406c11cb1a3546179fb98681c0a9 assertion="a/./b/../c" on api had to be answered, and was refused at hop 0: NotDeclared
scenario=door_drops_a_supplied_host_header seed=1 commit=7d675fe34370406c11cb1a3546179fb98681c0a9 assertion=a call with headers [("hOsT", "api.declared.example:8080"), ("x-note", "kept")] had to be answered, and was refused at hop 0: NotDeclared
scenario=door_refusal_goes_to_the_next_move seed=1 commit=7d675fe34370406c11cb1a3546179fb98681c0a9 assertion=lookup x was refused for the wrong cause: NotDeclared

## What wrong platform and door code passed

Wrong changes that passed every scenario, from `docs/DST-STRENGTH.md`. The commit named below took these out of code that exists: a cell of a platform log's table, its answer to a second delivery, a binding made once, a tenant's delete of a person's key, a platform commit's time, the epoch in a drawn id, a 303's method, an escape decoded past once, an unknown outcome, and multicast addresses. Each scenario ran there and failed on its own assertion. The commit after these lines puts the code back byte for byte. So they show that each scenario can fail on what it is for, on the same simulator and machine it now passes on, and not a run before the code was first written. They ran on a build workspace through `ws-run`.

A 303 goes on with the method it came with.

scenario=door_a_redirect_asks_what_its_status_says seed=0 commit=f44911db0d3b1a79d574e7b902dd96c5f8d0dd39 assertion=a GET redirected by a 303 went on with 35 bytes, and had to with 0

An escape is decoded only once.

scenario=door_reads_a_path_as_its_far_side_would seed=0 commit=f44911db0d3b1a79d574e7b902dd96c5f8d0dd39 assertion=..%25252fadmin at hop 0 was answered 200

A call that may have reached its far side says failed.

scenario=door_says_failed_only_when_nothing_left seed=0 commit=f44911db0d3b1a79d574e7b902dd96c5f8d0dd39 assertion=a call that got as far as sending said failed: Lost(Closed)

A multicast address is taken for a public one.

scenario=door_refuses_every_address_a_name_gives seed=0 commit=f44911db0d3b1a79d574e7b902dd96c5f8d0dd39 assertion=transition 11121: the door dialled 224.0.0.1:80, which it had to refuse

## What more wrong code passed

Wrong changes that passed every scenario, from `docs/DST-STRENGTH.md`. The commit named below took these out of code that exists: a key's destroying in its order, a node's join recorded once, an unknown outcome of a call, and credentials in a `Location`. Each scenario ran there and failed on its own assertion. The commit after these lines puts the code back byte for byte. So they show that each scenario can fail on what it is for, on the same simulator and machine it now passes on, and not a run before the code was first written. They ran on a build workspace through `ws-run`. `door_says_failed_only_when_nothing_left` changed after its line above, to stop once it has seen enough, so the line here is the one that counts.

A call that may have reached its far side says failed.

scenario=door_says_failed_only_when_nothing_left seed=0 commit=c4b9f331f8f84508da02327cf463f6b8d9c05789 assertion=a call that got as far as sending said failed: Lost(Closed)

Credentials in a `Location` go on to be read as a host.

scenario=door_says_why_the_one_parse_refused seed=0 commit=c4b9f331f8f84508da02327cf463f6b8d9c05789 assertion=http://user:secret@api.declared.example/v1/x had to be refused for Credentials, and was refused at hop 1: NoParse(Port)

These scenarios' own files changed for one reason: the IR's text and maps became what S-IR-03's proof can read, so `.to_owned()` became `.into()` and the like, with nothing asserted changed. A changed file needs a new red, so each ran again at the commit below with the kernel put back to unfinished: no move commits, no read finds anything, and no platform log answers.

scenario=door_reads_a_path_as_its_far_side_would seed=0 commit=f38459681d8a00000751fb2192116bb5a45c287d assertion=asking for a call was refused: NoKey

## door_refusal_goes_to_the_next_move, again

Its line above at 7d675fe3 stopped counting when the file changed at adea63354 (`promises/held.txt`). This edit makes it ask more: two refusals on a redirect hop go to the next move too, one to this cluster's own API and one redirect past the door's limit, so eight causes in all, and each refusal must be on the hop its cause is reached at, where before the hop was read back from the refusal itself. The scenario ran at the commit below with `Refused::next_move` in `crates/temper-egress/src/door.rs` not yet giving a move, and failed on its own assertion on five seeds of five, through `ws-run` on a build workspace. The builder puts that body back.

scenario=door_refusal_goes_to_the_next_move seed=1 commit=278d2102f308a41fe5c6899f9bd25109fd4fda82 assertion=Refused { hop: 1, cause: LeavesDestination } went to no next move, though its effect declares a refused path

TLS on a declared https destination (S-DOOR-08), on the TLS surface with nothing behind it (5137b66e6): the far side answers in plain text, so a certificate it was set to show refuses nothing and the seed cuts no handshake.

scenario=door_refuses_a_certificate_it_cannot_trust seed=0 commit=30afef224979146fa9680e4b19e68f042fac0df3 assertion=a far side showing a certificate Untrusted heard 1 requests

scenario=a_cut_handshake_is_no_connection seed=0 commit=30afef224979146fa9680e4b19e68f042fac0df3 assertion=over 2000 calls the seed cut 0 handshakes: nothing tested

Again with both ending in the refusal every door run gets into a log, on the same surface:

scenario=door_refuses_a_certificate_it_cannot_trust seed=0 commit=7a2bc0ab6b6dcbdfa7a57d44718fa763e05e2d19 assertion=a far side showing a certificate Untrusted heard 1 requests

scenario=a_cut_handshake_is_no_connection seed=0 commit=7a2bc0ab6b6dcbdfa7a57d44718fa763e05e2d19 assertion=over 2000 calls the seed cut 0 handshakes: nothing tested

## The world's own caller, before the scenarios' one client

The world's own caller (Sesh, decision 164 (h); FOR-SESH-SHORT 46). Its `commit` handed a move to the seed's load and took what came. On any NotAnswered it queued the same move again, a write's handler failure among them. It ran 300 steps a wait for up to 12 waits, and at the sixth it ended the faults (`sim.quiet`) if no refusal had reached a log yet. At main 68b46d719, before the folder moved onto the scenarios' one client, every scenario here ran at seeds 0 to 19 on a build workspace through `ws-run`. None failed on that caller. The eight that failed were all `a_cut_handshake_is_no_connection`, on the scenario's own TLS calls (seeds 4, 10, 16 and 19: "a call whose handshake its far side never answered ended failed, NotConnected(Refused)"; seeds 8, 12, 15 and 18: "over 50 calls none reached a handshake its far side never answered"). That run is base-main-68b46d719 on ws-5. This folder's files there are as at main e0069c0fb, though the code below them has moved on. There, at seeds 0 to 19 once, every run of this folder passed except `a_cut_handshake_is_no_connection` at seeds 4, 8, 10, 12, 15, 16, 18 and 19, which failed on its own TLS calls. So main shows no red of this caller to record here, and the runs after the move are in the next section.

The move below takes only the world's moves onto the one client, and keeps every check the world had: a move with no answer still ends only its own part, at least one refusal must reach a log, and a next move is read at its answer, sent again up to `READS` times for a holder to read. Stream D's restorations of this folder's checks (its rows 16 and 18), with the read of every refusal's log once the faults are over, are held for Sesh (held-for-sesh.md, 11 Nov, about 12:12 am and about 4:53 am: `work/dstp-B1-dd-row16-held` and `land/dstp-B1-declared-destinations` @ 4e14e0850).

## On the scenarios' one client

With the world's moves on the one client and its checks as on main (the commit before this one), every scenario here ran at seeds 0 to 19 twice at the commit below, on ws-7 through `ws-run` (land3-6f4e94e74). That is 241 of 260 seed-runs. None of the reds is production's.

World reds. Under the seed's faults, each of these runs' few refused calls had their asking or their next move end with no answer. A handler failure goes back to the world at once. A move told it may have run is asked again under its key, as decision 164 (h) has it, until the client's bound (60 s, and 5 s to hear the last end), and then its last end goes back. Main's caller sent the move again until it was answered and ended the faults halfway if no refusal had reached a log. So the world's floor, that at least one refusal reaches a log, found nothing to test. Only door_says_failed_only_when_nothing_left at seed 3 was traced: node 3 was lost mid-run, the run rolled back, and its ask was told its handler failed (the same trace, 78bd575dd01a5f50, as a diagnostic run on ws-2 that logged its events). The other ten were not traced one by one, so "none of the reds is production's" above rests on seed 3 and on these reds' one message:

scenario=door_a_redirect_asks_what_its_status_says seed=4 commit=30fe4216f07fc6aff2e221cc900a2dd6e8569f0d assertion=no refusal reached an actor's log: nothing tested
scenario=door_a_redirect_asks_what_its_status_says seed=9 commit=30fe4216f07fc6aff2e221cc900a2dd6e8569f0d assertion=no refusal reached an actor's log: nothing tested
scenario=door_a_redirect_asks_what_its_status_says seed=15 commit=30fe4216f07fc6aff2e221cc900a2dd6e8569f0d assertion=no refusal reached an actor's log: nothing tested
scenario=door_drops_a_supplied_host_header seed=18 commit=30fe4216f07fc6aff2e221cc900a2dd6e8569f0d assertion=no refusal reached an actor's log: nothing tested
scenario=door_refuses_a_certificate_it_cannot_trust seed=13 commit=30fe4216f07fc6aff2e221cc900a2dd6e8569f0d assertion=no refusal reached an actor's log: nothing tested
scenario=door_refuses_a_certificate_it_cannot_trust seed=16 commit=30fe4216f07fc6aff2e221cc900a2dd6e8569f0d assertion=no refusal reached an actor's log: nothing tested
scenario=door_refuses_a_certificate_it_cannot_trust seed=19 commit=30fe4216f07fc6aff2e221cc900a2dd6e8569f0d assertion=no refusal reached an actor's log: nothing tested
scenario=door_says_failed_only_when_nothing_left seed=3 commit=30fe4216f07fc6aff2e221cc900a2dd6e8569f0d assertion=no refusal reached an actor's log: nothing tested
scenario=door_says_failed_only_when_nothing_left seed=7 commit=30fe4216f07fc6aff2e221cc900a2dd6e8569f0d assertion=no refusal reached an actor's log: nothing tested
scenario=door_says_failed_only_when_nothing_left seed=16 commit=30fe4216f07fc6aff2e221cc900a2dd6e8569f0d assertion=no refusal reached an actor's log: nothing tested
scenario=door_says_failed_only_when_nothing_left seed=18 commit=30fe4216f07fc6aff2e221cc900a2dd6e8569f0d assertion=no refusal reached an actor's log: nothing tested

As at main, not of this move: `a_cut_handshake_is_no_connection` fails on its own TLS calls, through `run_task` and no client, the same two ways:

scenario=a_cut_handshake_is_no_connection seed=4 commit=30fe4216f07fc6aff2e221cc900a2dd6e8569f0d assertion=a call whose handshake its far side never answered ended failed, NotConnected(Refused)
scenario=a_cut_handshake_is_no_connection seed=8 commit=30fe4216f07fc6aff2e221cc900a2dd6e8569f0d assertion=over 50 calls none reached a handshake its far side never answered
scenario=a_cut_handshake_is_no_connection seed=10 commit=30fe4216f07fc6aff2e221cc900a2dd6e8569f0d assertion=a call whose handshake its far side never answered ended failed, NotConnected(Refused)
scenario=a_cut_handshake_is_no_connection seed=12 commit=30fe4216f07fc6aff2e221cc900a2dd6e8569f0d assertion=over 50 calls none reached a handshake its far side never answered
scenario=a_cut_handshake_is_no_connection seed=15 commit=30fe4216f07fc6aff2e221cc900a2dd6e8569f0d assertion=over 50 calls none reached a handshake its far side never answered
scenario=a_cut_handshake_is_no_connection seed=16 commit=30fe4216f07fc6aff2e221cc900a2dd6e8569f0d assertion=a call whose handshake its far side never answered ended failed, NotConnected(Refused)
scenario=a_cut_handshake_is_no_connection seed=18 commit=30fe4216f07fc6aff2e221cc900a2dd6e8569f0d assertion=over 50 calls none reached a handshake its far side never answered
scenario=a_cut_handshake_is_no_connection seed=19 commit=30fe4216f07fc6aff2e221cc900a2dd6e8569f0d assertion=a call whose handshake its far side never answered ended failed, NotConnected(Refused)

## Red with faults drawn in drive and in every tick of a pass (decision 187, stream C, 11 November)

Since a5a8b009a, a scenario's own `Sim::drive` draws the seed's faults between its steps, and every tick of a pass draws
with its Advance and its Timer, both only while the run's faults are on. Before that, a drive drew none, and a pass drew
one only after a work step. At the checks' seeds these scenarios fail at a5a8b009a, and they did not fail on main just
before it (ba3c1e147). They stay in the checks, red where they fail; no scenario, assertion or bound here changed for it.
Each line says what it said and why, as far as that is known:

- `a_cut_handshake_is_no_connection` seeds 10,16: "a call whose handshake its far side never answered ended fai". Cause: under faults in waits (F: reproduce and triage) (seeds 10); a floor or a window the faults in waits now keep from being met (D: more workload; C: the weight) (seeds 16).
