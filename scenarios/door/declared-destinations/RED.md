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

## Red with faults drawn in waits and tonight's fault kinds (decision 183, stream C, 11 November)

With faults drawn in `Sim::pass` and in a revived node's recovery, and the fault kinds added that night (a request that
outlives its sender, a torn bucket read, a disk failing reads for a handler's poll, a 409 on a timer entry, a handler holding
its thread, a slow store and network, an answer lost at the I/O boundary), at the gate's seeds 0-2 on `work/dstp-c-waits`
a3b3738a5, these scenarios fail. They stay in the gate, red where they fail; no scenario, assertion or bound here changed for
it. Each line says what it said and why, as far as that is known (routed in run/unit-notes/dst-pathologies.md):

- `a_cut_handshake_is_no_connection` seeds 0: "over 50 calls none reached a handshake its far side never an". Cause: a floor or a window the faults in waits now keep from being met (D: more workload; C: the weight).
