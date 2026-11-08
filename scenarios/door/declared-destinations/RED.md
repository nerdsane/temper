# Red

S-DOOR-08. Each scenario ran at the commit below through the real nodes, the kernel's one client and the simulator's outside world, with the door's real types in `crates/temper-egress/src/door.rs` and their bodies not yet doing the work: `EgressDoor::call` refuses every request as `NotDeclared`, `Refused::next_move` gives no move, and `RefusedFor::word` gives no word. Each failed on its own assertion.

scenario=door_refuses_private_addresses_in_any_form seed=1 commit=6b44d85e87bf02f8a1973c4dbb91dad8364de109 assertion=a name that answers 10.0.0.1 had to be refused for its address, and was refused at hop 0: NotDeclared
scenario=door_checks_the_address_it_reached seed=1 commit=6b44d85e87bf02f8a1973c4dbb91dad8364de109 assertion=a name about to rebind to 127.0.0.1 was refused at hop 0: NotDeclared
scenario=door_checks_every_redirect_hop seed=1 commit=6b44d85e87bf02f8a1973c4dbb91dad8364de109 assertion=a redirect to http://evil.example/@api.declared.example/ after 2 others had to be refused for its target, and was refused at hop 0: NotDeclared
scenario=door_parses_a_destination_once seed=1 commit=6b44d85e87bf02f8a1973c4dbb91dad8364de109 assertion="a/./b/../c" on api had to be answered, and was refused at hop 0: NotDeclared
scenario=door_drops_a_supplied_host_header seed=1 commit=6b44d85e87bf02f8a1973c4dbb91dad8364de109 assertion=a call with headers [("hOsT", "api.declared.example:8080"), ("x-note", "kept")] had to be answered, and was refused at hop 0: NotDeclared
scenario=door_refusal_goes_to_the_next_move seed=1 commit=6b44d85e87bf02f8a1973c4dbb91dad8364de109 assertion=lookup x was refused for the wrong cause: NotDeclared
