# Red

The policy request (S-AUTH-05) and engine errors (S-AUTH-11), on the real machine through the simulator, as a host makes one and with fires from declared timers. An earlier version of these scenarios had its own impl of the machine, so it failed `checks/47-determinism`, and this is the red of the scenarios as they now stand. Each ran at the commit below, where `CedarDoor` refuses every request, so no permit can match. Each failed on its own assertion, a first move that must apply and was refused. The door's body in `temper-policy` and what a condition means in `temper-step` are what turn these green.

scenario=record_fields_named_like_the_request seed=1 commit=ecec5e896cd93c9810c6b15c7441d534e85cc1b0 assertion=transition 74: alice moving NoteOpen on note-n0 must end as Applied, and it answered Refused { reason: PolicyRefused }
scenario=input_keys_named_like_the_request seed=1 commit=ecec5e896cd93c9810c6b15c7441d534e85cc1b0 assertion=transition 74: alice moving NoteOpen on note-n0 must end as Applied, and it answered Refused { reason: PolicyRefused }
scenario=record_with_the_callers_id_merges_nothing seed=1 commit=ecec5e896cd93c9810c6b15c7441d534e85cc1b0 assertion=transition 74: alice moving PersonOpen on person-alice must end as Applied, and it answered Refused { reason: PolicyRefused }
scenario=no_person_is_a_value_every_statement_reads seed=1 commit=ecec5e896cd93c9810c6b15c7441d534e85cc1b0 assertion=transition 74: alice moving NoteOpen on note-n0 must end as Applied, and it answered Refused { reason: PolicyRefused }
scenario=cause_is_in_every_request seed=1 commit=ecec5e896cd93c9810c6b15c7441d534e85cc1b0 assertion=transition 44: alice moving NoteOpen on note-fired must end as Applied, and it answered Refused { reason: PolicyRefused }
scenario=one_action_has_one_spelling seed=1 commit=ecec5e896cd93c9810c6b15c7441d534e85cc1b0 assertion=transition 74: alice moving NoteOpen on note-n0 must end as Applied, and it answered Refused { reason: PolicyRefused }
scenario=erroring_statement_is_never_skipped seed=1 commit=ecec5e896cd93c9810c6b15c7441d534e85cc1b0 assertion=transition 74: alice moving AccountOpen on small must end as Applied, and it answered Refused { reason: PolicyRefused }
scenario=exhausted_budget_is_an_engine_error seed=1 commit=ecec5e896cd93c9810c6b15c7441d534e85cc1b0 assertion=transition 74: alice moving AccountOpen on small must end as Applied, and it answered Refused { reason: PolicyRefused }
scenario=over_large_request_is_an_engine_error seed=1 commit=ecec5e896cd93c9810c6b15c7441d534e85cc1b0 assertion=transition 74: alice moving AccountOpen on small must end as Applied, and it answered Refused { reason: PolicyRefused }
scenario=over_deep_request_is_an_engine_error seed=1 commit=ecec5e896cd93c9810c6b15c7441d534e85cc1b0 assertion=transition 74: alice moving AccountOpen on small must end as Applied, and it answered Refused { reason: PolicyRefused }
scenario=nested_input_stops_no_one_else seed=1 commit=ecec5e896cd93c9810c6b15c7441d534e85cc1b0 assertion=transition 74: alice moving AccountOpen on small must end as Applied, and it answered Refused { reason: PolicyRefused }
scenario=engine_error_on_a_fire_is_journaled seed=1 commit=ecec5e896cd93c9810c6b15c7441d534e85cc1b0 assertion=transition 44: alice moving AccountOpen on fire-clean must end as Applied, and it answered Refused { reason: PolicyRefused }
scenario=a_condition_with_no_form_is_never_dropped seed=1 commit=ecec5e896cd93c9810c6b15c7441d534e85cc1b0 assertion=transition 74: alice moving GaugeOpen on g0 must end as Applied, and it answered Refused { reason: PolicyRefused }

A person as the real door finds them, whose commit holds no one they act for, read as no person in a statement. No behaviour was taken out here: this is what main did. A guard read the same person right, through `Principal::person()`.

scenario=acting_for_is_the_person_behind_the_move seed=1 commit=44f5abb500d0eeb4dc5ea8320373038078ac3f3c assertion=transition 94: c0 on node 1: NotBanned by 509fb34c9908adb8b768821b84d1d6a28a7a73e89fdd245ac6c6cc00ccd527c6 is in its log at 1, and nothing that policy lets through asked it
scenario=acting_for_is_the_person_behind_the_move seed=2 commit=44f5abb500d0eeb4dc5ea8320373038078ac3f3c assertion=transition 151: c0 on node 1: NotBanned by 4f15bb6f1828aa2bc6e0c76b5302bfba2a9d4f99ba1abfe302a7f54cfffdbeb0 is in its log at 3, and nothing that policy lets through asked it
scenario=acting_for_is_the_person_behind_the_move seed=3 commit=44f5abb500d0eeb4dc5ea8320373038078ac3f3c assertion=transition 136: 6f4de0308cc8be74d2c2f407dda625be29b944bc012c1c2b782be378dce96c93 moving Mine on c0 must end as Applied, and it answered Refused { reason: PolicyRefused }

A time between two times read as a subtraction in Cedar, so below zero when the earlier came first, where the step reads the count between them. No behaviour was taken out here: this is what main did.

scenario=a_condition_decides_what_it_says seed=1 commit=bcd9c2d23c315722f2c67a49f00608dce1ec1ad1 assertion=transition 538: alice moving SinceMade on d0 must end as Applied, and it answered Refused { reason: PolicyRefused }
scenario=a_condition_decides_what_it_says seed=2 commit=bcd9c2d23c315722f2c67a49f00608dce1ec1ad1 assertion=transition 560: alice moving SinceMade on d0 must end as Applied, and it answered Refused { reason: PolicyRefused }

Each of these at a commit that takes its behaviour out: the approver's grant makes an owner, a request's work counts its values and not its conditions' nodes, and a statement reads every cause as a request. The commit after this puts all three back.

scenario=a_grant_gives_only_what_it_names seed=1 commit=93dd88210789735ce792dd5d42590dce3357a020 assertion=transition 644: desk-0 on node 1: ByOwners by apra is in its log at 9, and nothing that policy lets through asked it
scenario=a_request_is_weighed_before_it_is_read seed=1 commit=93dd88210789735ce792dd5d42590dce3357a020 assertion=transition 168: a move that must end as EngineError answered Applied { position: 3 }

These scenarios' own files changed for one reason: the IR's text and maps became what S-IR-03's proof can read, so `.to_owned()` became `.into()` and the like, with nothing asserted changed. A changed file needs a new red, so each ran again at the commit below with the kernel put back to unfinished: no move commits, no read finds anything, and no platform log answers.

scenario=a_condition_with_no_form_is_never_dropped seed=0 commit=f38459681d8a00000751fb2192116bb5a45c287d assertion=transition 76: alice moving GaugeOpen on g0 must end as Applied, and it answered Refused { reason: NoKey }
scenario=a_request_is_weighed_before_it_is_read seed=0 commit=f38459681d8a00000751fb2192116bb5a45c287d assertion=transition 76: a move that must end as Applied answered Refused { reason: NoKey }
scenario=one_action_has_one_spelling seed=0 commit=f38459681d8a00000751fb2192116bb5a45c287d assertion=transition 76: alice moving NoteOpen on note-n0 must end as Applied, and it answered Refused { reason: NoKey }

A permit for a record of another actor (S-COMMIT-04), on `twins.rs` as it names an actor now: as the door does. The machine doesn't read a move's record against its actor at this commit.

scenario=a_permit_moves_only_a_record_of_its_actor seed=1 commit=343efa922292d912ab0f10e2e6905a2d651905cf assertion=transition 154: alice moving NoteOpen on Note-there must end as NoSuchRecord, and it answered Applied { position: 1 }

`cause_is_in_every_request`'s own file changed to name its look at a note by the record, at a commit that takes its behaviour out: a fire's cause reads as a request. The commit after next puts it back.

scenario=cause_is_in_every_request seed=1 commit=d12ffc164c6d475281dfc4dd76ae8f2ffd2773ea assertion=transition 184: Note-stamped on node 1: NoteStamp by alice is in its log at 2, and nothing that policy lets through asked it

The same scenario after no move ran at the other type's own actor any more, since a fault that re-aimed one rightly made it there, at a commit that takes the machine's hold out. The commit after next puts it back.

scenario=a_permit_moves_only_a_record_of_its_actor seed=1 commit=9dbc7c84fe8efd56cb938def31cce178f1d6047f assertion=transition 154: alice moving NoteOpen on Note-there must end as NoSuchRecord, and it answered Applied { position: 1 }

Again beside main as it stood before this landed, since the Rust these scenarios share moved under the reds above: at a commit that takes the behaviour out. The commit after next puts it back.

scenario=a_permit_moves_only_a_record_of_its_actor seed=1 commit=2de9acf12874aa3942c7bab2c97298db3fc38865 assertion=transition 154: alice moving NoteOpen on Note-there must end as NoSuchRecord, and it answered Applied { position: 1 }
scenario=cause_is_in_every_request seed=1 commit=2de9acf12874aa3942c7bab2c97298db3fc38865 assertion=transition 184: Note-stamped on node 1: NoteStamp by alice is in its log at 2, and nothing that policy lets through asked it

A fire under the faults, renamed to say it leaves out a bad disk and with a full disk taken in, at a commit that takes its behaviour out: a fire's cause reads as a request. The commit after next puts it back.

scenario=a_fire_is_decided_under_every_fault_but_a_bad_disk seed=1 commit=77da65ae61567417b62aa33a8d1baefa9d99f295 assertion=transition 256: Note-stamped on node 2: NoteStamp by alice is in its log at 2, and nothing that policy lets through asked it

Sesh, decision 134: "I think it gets the person's roles." `a_grant_gives_only_what_it_names` held that an agent acting for an owner is no owner and that an agent holds a grant named by its own id. Now an agent of each holder holds what its person holds, and an agent a grant names by its own id holds nothing. At the commit below the door's change for the ruling is taken out for that one commit, and it comes back byte for byte at the next.

scenario=a_grant_gives_only_what_it_names seed=0 commit=c018d8542f130d766cf6331e09f86cb3b1514a34 assertion=transition 210: agent-of-rita moving ByRole on desk-0 must end as Applied, and it answered Refused { reason: PolicyRefused }
scenario=a_grant_gives_only_what_it_names seed=1 commit=c018d8542f130d766cf6331e09f86cb3b1514a34 assertion=transition 112: agent-of-rita moving ByRole on desk-0 must end as Applied, and it answered Refused { reason: PolicyRefused }
