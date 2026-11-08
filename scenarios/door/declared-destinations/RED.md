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
