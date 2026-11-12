# Red

An agent's kind (S-AUTH-08), on the real machine through the simulator, from an app in Quint through the one loader. Each scenario ran at the commit below, where a principal can hold a kind and the library has no form that reads one, so the one loader refuses the app, and that is the assertion each failed on. These ran on a build workspace, through `ws-run`, so the simulator's record of them is in that workspace's clone.

scenario=a_guard_reads_an_agents_kind seed=1 commit=cd1038401e02424994339af27a9a63f85a252392 assertion=the one loader refused the app: Spec(Refusal { location: Location { line: 27, column: 13 }, reason: UnknownName, naming: Some(Name("agent_kind_is")) })
scenario=a_guard_reads_an_agents_kind seed=2 commit=cd1038401e02424994339af27a9a63f85a252392 assertion=the one loader refused the app: Spec(Refusal { location: Location { line: 27, column: 13 }, reason: UnknownName, naming: Some(Name("agent_kind_is")) })
scenario=a_guard_reads_an_agents_kind seed=3 commit=cd1038401e02424994339af27a9a63f85a252392 assertion=the one loader refused the app: Spec(Refusal { location: Location { line: 27, column: 13 }, reason: UnknownName, naming: Some(Name("agent_kind_is")) })

The three below ran through the real door, at the commit each names, where the claim already fills the principal and the step reads it, and Cedar's door holds a placeholder for what names an agent's kind, which ends each such move as an engine error. Each failed on what a move must end as, on seeds 1, 2 and 3. These ran on a build workspace too.

scenario=the_cap_and_the_forbid_through_the_real_door seed=1 commit=294cd4d628eb05da7e922163fd0f53e44d6a8b71 assertion=transition 88: Principal { kind: AgentForPerson, id: OpaqueId("agent-helper"), acting_for: Some(OpaqueId("ann")), agent_kind: Some(Name("helper")) } moving capped on the-note must end as Applied, and it answered Refused { reason: EngineError { why: "statement-5 could not be evaluated" } }
scenario=the_cap_and_the_forbid_through_the_real_door seed=2 commit=294cd4d628eb05da7e922163fd0f53e44d6a8b71 assertion=transition 90: Principal { kind: AgentForPerson, id: OpaqueId("agent-helper"), acting_for: Some(OpaqueId("ann")), agent_kind: Some(Name("helper")) } moving capped on the-note must end as Applied, and it answered Refused { reason: EngineError { why: "statement-5 could not be evaluated" } }
scenario=the_cap_and_the_forbid_through_the_real_door seed=3 commit=294cd4d628eb05da7e922163fd0f53e44d6a8b71 assertion=transition 88: Principal { kind: AgentForPerson, id: OpaqueId("agent-helper"), acting_for: Some(OpaqueId("ann")), agent_kind: Some(Name("helper")) } moving capped on the-note must end as Applied, and it answered Refused { reason: EngineError { why: "statement-5 could not be evaluated" } }
scenario=a_kind_on_the_list_is_read_and_no_other seed=1 commit=294cd4d628eb05da7e922163fd0f53e44d6a8b71 assertion=a program claiming helper, which the list holds heard Refused { reason: EngineError { why: "statement-5 could not be evaluated" } }
scenario=a_kind_on_the_list_is_read_and_no_other seed=2 commit=294cd4d628eb05da7e922163fd0f53e44d6a8b71 assertion=a program claiming helper, which the list holds heard Refused { reason: EngineError { why: "statement-5 could not be evaluated" } }
scenario=a_kind_on_the_list_is_read_and_no_other seed=3 commit=294cd4d628eb05da7e922163fd0f53e44d6a8b71 assertion=a program claiming helper, which the list holds heard Refused { reason: EngineError { why: "statement-5 could not be evaluated" } }
scenario=a_forged_claim_changes_nothing seed=1 commit=294cd4d628eb05da7e922163fd0f53e44d6a8b71 assertion=a program of no kind heard Refused { reason: EngineError { why: "statement-5 could not be evaluated" } }
scenario=a_forged_claim_changes_nothing seed=2 commit=294cd4d628eb05da7e922163fd0f53e44d6a8b71 assertion=a program of no kind heard Refused { reason: EngineError { why: "statement-5 could not be evaluated" } }
scenario=a_forged_claim_changes_nothing seed=3 commit=294cd4d628eb05da7e922163fd0f53e44d6a8b71 assertion=a program of no kind heard Refused { reason: EngineError { why: "statement-5 could not be evaluated" } }

Sesh, decision 99. An app, the platform and no one have no statement for these moves, so they hear the policy and not a guard. At the commit below they still hear the guard.

scenario=a_guard_reads_an_agents_kind seed=0 commit=52a72530d8cfa0d489d9ecfe9489993ae6d11052 assertion=transition 238: Principal { kind: App, id: OpaqueId(another-app), acting_for: None, agent_kind: None } moving capped on the-note must end as PolicyRefused, and it answered Refused { reason: Guard { sentence: Sentence(Only a person's helper or a service moves this.) } }
scenario=a_guard_reads_an_agents_kind seed=1 commit=52a72530d8cfa0d489d9ecfe9489993ae6d11052 assertion=transition 238: Principal { kind: App, id: OpaqueId(another-app), acting_for: None, agent_kind: None } moving capped on the-note must end as PolicyRefused, and it answered Refused { reason: Guard { sentence: Sentence(Only a person's helper or a service moves this.) } }

The four took a new red when their apps stopped living in OnceLock statics, which 47-determinism refuses once it reads temper-scenarios: a process-wide static outlives a seed. At the commit below the library has no `agent_kind_is`, so the one loader refuses GUARDED and POLICED, and each scenario fails on that, as its first red did. The commit after this line puts `agent_kind_is` back byte for byte.

scenario=a_guard_reads_an_agents_kind seed=0 commit=7b1344c741d9bc9fed725ab9be91e46681e96bbb assertion=the one loader refused the app: Spec(Refusal { location: Location { line: 27, column: 13 }, reason: UnknownName, naming: Some(Name("agent_kind_is")) })
scenario=a_guard_reads_an_agents_kind seed=1 commit=7b1344c741d9bc9fed725ab9be91e46681e96bbb assertion=the one loader refused the app: Spec(Refusal { location: Location { line: 27, column: 13 }, reason: UnknownName, naming: Some(Name("agent_kind_is")) })
scenario=a_forged_claim_changes_nothing seed=0 commit=7b1344c741d9bc9fed725ab9be91e46681e96bbb assertion=the one loader refused the app: Spec(Refusal { location: Location { line: 24, column: 47 }, reason: UnknownName, naming: Some(Name("agent_kind_is")) })
scenario=a_forged_claim_changes_nothing seed=1 commit=7b1344c741d9bc9fed725ab9be91e46681e96bbb assertion=the one loader refused the app: Spec(Refusal { location: Location { line: 24, column: 47 }, reason: UnknownName, naming: Some(Name("agent_kind_is")) })
scenario=a_kind_on_the_list_is_read_and_no_other seed=0 commit=7b1344c741d9bc9fed725ab9be91e46681e96bbb assertion=the one loader refused the app: Spec(Refusal { location: Location { line: 24, column: 47 }, reason: UnknownName, naming: Some(Name("agent_kind_is")) })
scenario=a_kind_on_the_list_is_read_and_no_other seed=1 commit=7b1344c741d9bc9fed725ab9be91e46681e96bbb assertion=the one loader refused the app: Spec(Refusal { location: Location { line: 24, column: 47 }, reason: UnknownName, naming: Some(Name("agent_kind_is")) })
scenario=the_cap_and_the_forbid_through_the_real_door seed=0 commit=7b1344c741d9bc9fed725ab9be91e46681e96bbb assertion=the one loader refused the app: Spec(Refusal { location: Location { line: 24, column: 47 }, reason: UnknownName, naming: Some(Name("agent_kind_is")) })
scenario=the_cap_and_the_forbid_through_the_real_door seed=1 commit=7b1344c741d9bc9fed725ab9be91e46681e96bbb assertion=the one loader refused the app: Spec(Refusal { location: Location { line: 24, column: 47 }, reason: UnknownName, naming: Some(Name("agent_kind_is")) })

## On the one client

The world's own caller (Sesh, decision 164 (h); FOR-SESH-SHORT 46): `answered` sent each move from a node round the
seed's list, moved work along with no time passing, let 25 s pass with no fault drawn, and took the last `Answered` it
had heard, of any body, as this move's answer; and every node's restart let its leases run out with no fault drawn. At
the base, main 8c72881f6, the four scenarios passed seeds 0-19 each once with that caller (stream B2's run
B2-base-main, ws-4, 10 Nov), so it left no red line here.

On the scenarios' one client (faults drawn while it waits, asked again only as production lets a caller, an end heard
by its actor and bytes) and the restart's lease wait under the seed's schedule, at the commit below, seeds 0-19 twice
(B2-land-ak-642dfcc33, ws-3, 07:26-07:33 UTC, 11 Nov): a_guard_reads_an_agents_kind and
the_cap_and_the_forbid_through_the_real_door fail every seed, the same both times. a_kind_on_the_list_is_read_and_no_other
and a_forged_claim_changes_nothing pass every seed, but they ask through caller-identity's world (credentials.rs), which
keeps its own caller until that folder moves onto the client, so here they are not yet on it. Every answer behind those 40 is one
production may give, and none is production's by its message; four seeds read step by step (a_guard 0, 8, 18; the_cap
6) agree. Both kinds are the world's (stream B2's row B2-10 in run/unit-notes/dst-pathologies.md):

- The Judge's workload (`next_request`) is drawn while the script walks, since the client waits under the seed's whole
  schedule, where the old caller's `drive` drew no request. A workload move on the-note sent before the opening's
  `open` has committed answers `NoSuchRecord`, where the Judge's table expects its guard's or its policy's end: 4 seeds.
- The walk's own ask, while the workload runs: in 35 seeds an ask to the-note, the one record every workload move goes
  to, which waits behind dozens of workload calls on it (54 and 70 in the two such seeds read step by step), and in one
  (a_guard seed 9) an ask to the scripted arming armed-8. Under the seed's faults each try ends before its answer
  comes, so within its 65 s it hears only
  `Unknown("the connection broke")`, "the caller's node died", "may have run", `NeverRan(NoConnection)`, "this node
  stopped", "this node lost the actor", or nothing: 36 seeds.

The fix is the world's: keep the walk's record apart from the workload's, or pause the workload while the script
walks. No assertion changed.

S-COMMIT-03's repeat, planted (`heard_again`'s first receipt made a KeyConflict; scratch, never committed), seeds 0-19
once each: with the world's own caller, at the base, none of the four caught it (80 of 80 passed). On the client, at
ce891aeb5 (this move on `work/real-client-pf` @ aeb90268e, kept as `work/dstp-B2-agent-kind-on-pf-aeb90268e`: its agent-kind folder is the commit below's, and
its client.rs differs from it in one doc comment; stream B2's run B2-w3-1), the client's keyed resends after a
"may have run" reach it: a_guard 2, 6, 8, 9 and the_cap 2, 3, 4, 8, 9, 12, 17 end on its KeyConflict instead (for
instance "ann moving open on the-note must end as Applied, and it answered Refused { reason: KeyConflict }"). Those
seeds are red without it, so here it is reached, not caught cleanly.

The workload before the opening's `open`:

scenario=a_guard_reads_an_agents_kind seed=4 commit=642dfcc33771236e86da2d40a7a4888bc92d21ee assertion=transition 875: Principal { kind: AgentForPerson, id: OpaqueId(agent-reviewer, 14), acting_for: Some(OpaqueId(ann, 3)), agent_kind: Some(Name("reviewer")) } moving capped on the-note must end as Guarded, and it answered Refused { reason: NoSuchRecord }
scenario=a_guard_reads_an_agents_kind seed=18 commit=642dfcc33771236e86da2d40a7a4888bc92d21ee assertion=transition 158: Principal { kind: AgentForPerson, id: OpaqueId(agent-of-no-kind, 16), acting_for: Some(OpaqueId(ann, 3)), agent_kind: None } moving person_or_helper on the-note must end as Guarded, and it answered Refused { reason: NoSuchRecord }
scenario=the_cap_and_the_forbid_through_the_real_door seed=6 commit=642dfcc33771236e86da2d40a7a4888bc92d21ee assertion=transition 689: Principal { kind: AgentForPerson, id: OpaqueId(agent-reviewer, 14), acting_for: Some(OpaqueId(ann, 3)), agent_kind: Some(Name("reviewer")) } moving forbids_on_a_condition on the-note must end as PolicyRefused, and it answered Refused { reason: NoSuchRecord }
scenario=the_cap_and_the_forbid_through_the_real_door seed=15 commit=642dfcc33771236e86da2d40a7a4888bc92d21ee assertion=transition 530: Principal { kind: AgentForPerson, id: OpaqueId(agent-service, 13), acting_for: Some(OpaqueId(ann, 3)), agent_kind: Some(Name("service")) } moving capped_by_forbid on the-note must end as Applied, and it answered Refused { reason: NoSuchRecord }

The walk's own ask, while the workload runs (the node a line names is the one the walk asked first):

scenario=a_guard_reads_an_agents_kind seed=0 commit=642dfcc33771236e86da2d40a7a4888bc92d21ee assertion=transition 1128: the-note was asked from node 2, and said Unknown("the connection broke")
scenario=a_guard_reads_an_agents_kind seed=1 commit=642dfcc33771236e86da2d40a7a4888bc92d21ee assertion=transition 2368: the-note was asked from node 3, and said the caller's node died
scenario=a_guard_reads_an_agents_kind seed=2 commit=642dfcc33771236e86da2d40a7a4888bc92d21ee assertion=transition 1777: the-note was asked from node 1, and said Unknown("the connection broke")
scenario=a_guard_reads_an_agents_kind seed=3 commit=642dfcc33771236e86da2d40a7a4888bc92d21ee assertion=transition 939: the-note was asked from node 3, and said Unknown("the connection broke")
scenario=a_guard_reads_an_agents_kind seed=5 commit=642dfcc33771236e86da2d40a7a4888bc92d21ee assertion=transition 1265: the-note was asked from node 2, and said nothing
scenario=a_guard_reads_an_agents_kind seed=6 commit=642dfcc33771236e86da2d40a7a4888bc92d21ee assertion=transition 1819: the-note was asked from node 2, and said no end was heard within the ask's limit, so a handler may have run
scenario=a_guard_reads_an_agents_kind seed=7 commit=642dfcc33771236e86da2d40a7a4888bc92d21ee assertion=transition 549: the-note was asked from node 2, and said NeverRan(NoConnection)
scenario=a_guard_reads_an_agents_kind seed=8 commit=642dfcc33771236e86da2d40a7a4888bc92d21ee assertion=transition 1739: the-note was asked from node 3, and said nothing
scenario=a_guard_reads_an_agents_kind seed=9 commit=642dfcc33771236e86da2d40a7a4888bc92d21ee assertion=transition 7432: armed-8 was asked from node 3, and said nothing
scenario=a_guard_reads_an_agents_kind seed=10 commit=642dfcc33771236e86da2d40a7a4888bc92d21ee assertion=transition 9204: the-note was asked from node 2, and said the caller's node died
scenario=a_guard_reads_an_agents_kind seed=11 commit=642dfcc33771236e86da2d40a7a4888bc92d21ee assertion=transition 1045: the-note was asked from node 1, and said no end was heard within the ask's limit, so a handler may have run
scenario=a_guard_reads_an_agents_kind seed=12 commit=642dfcc33771236e86da2d40a7a4888bc92d21ee assertion=transition 2264: the-note was asked from node 3, and said Unknown("the connection broke")
scenario=a_guard_reads_an_agents_kind seed=13 commit=642dfcc33771236e86da2d40a7a4888bc92d21ee assertion=transition 1343: the-note was asked from node 2, and said nothing
scenario=a_guard_reads_an_agents_kind seed=14 commit=642dfcc33771236e86da2d40a7a4888bc92d21ee assertion=transition 1177: the-note was asked from node 1, and said Unknown("the connection broke")
scenario=a_guard_reads_an_agents_kind seed=15 commit=642dfcc33771236e86da2d40a7a4888bc92d21ee assertion=transition 1830: the-note was asked from node 1, and said the caller's node died
scenario=a_guard_reads_an_agents_kind seed=16 commit=642dfcc33771236e86da2d40a7a4888bc92d21ee assertion=transition 767: the-note was asked from node 1, and said Unknown("the connection broke")
scenario=a_guard_reads_an_agents_kind seed=17 commit=642dfcc33771236e86da2d40a7a4888bc92d21ee assertion=transition 2735: the-note was asked from node 2, and said the caller's node died
scenario=a_guard_reads_an_agents_kind seed=19 commit=642dfcc33771236e86da2d40a7a4888bc92d21ee assertion=transition 1255: the-note was asked from node 1, and said the caller's node died
scenario=the_cap_and_the_forbid_through_the_real_door seed=0 commit=642dfcc33771236e86da2d40a7a4888bc92d21ee assertion=transition 540: the-note was asked from node 1, and said Unknown("the connection broke")
scenario=the_cap_and_the_forbid_through_the_real_door seed=1 commit=642dfcc33771236e86da2d40a7a4888bc92d21ee assertion=transition 743: the-note was asked from node 1, and said Unknown("the connection broke")
scenario=the_cap_and_the_forbid_through_the_real_door seed=2 commit=642dfcc33771236e86da2d40a7a4888bc92d21ee assertion=transition 2347: the-note was asked from node 1, and said nothing
scenario=the_cap_and_the_forbid_through_the_real_door seed=3 commit=642dfcc33771236e86da2d40a7a4888bc92d21ee assertion=transition 2552: the-note was asked from node 1, and said nothing
scenario=the_cap_and_the_forbid_through_the_real_door seed=4 commit=642dfcc33771236e86da2d40a7a4888bc92d21ee assertion=transition 2339: the-note was asked from node 2, and said nothing
scenario=the_cap_and_the_forbid_through_the_real_door seed=5 commit=642dfcc33771236e86da2d40a7a4888bc92d21ee assertion=transition 839: the-note was asked from node 1, and said Unknown("the connection broke")
scenario=the_cap_and_the_forbid_through_the_real_door seed=7 commit=642dfcc33771236e86da2d40a7a4888bc92d21ee assertion=transition 899: the-note was asked from node 3, and said no end was heard within the ask's limit, so a handler may have run
scenario=the_cap_and_the_forbid_through_the_real_door seed=8 commit=642dfcc33771236e86da2d40a7a4888bc92d21ee assertion=transition 1282: the-note was asked from node 3, and said NeverRan(NoConnection)
scenario=the_cap_and_the_forbid_through_the_real_door seed=9 commit=642dfcc33771236e86da2d40a7a4888bc92d21ee assertion=transition 5481: the-note was asked from node 2, and said Unknown("the connection broke")
scenario=the_cap_and_the_forbid_through_the_real_door seed=10 commit=642dfcc33771236e86da2d40a7a4888bc92d21ee assertion=transition 1169: the-note was asked from node 1, and said Unknown("this node stopped")
scenario=the_cap_and_the_forbid_through_the_real_door seed=11 commit=642dfcc33771236e86da2d40a7a4888bc92d21ee assertion=transition 2450: the-note was asked from node 1, and said Unknown("this node stopped")
scenario=the_cap_and_the_forbid_through_the_real_door seed=12 commit=642dfcc33771236e86da2d40a7a4888bc92d21ee assertion=transition 2933: the-note was asked from node 2, and said Unknown("the connection broke")
scenario=the_cap_and_the_forbid_through_the_real_door seed=13 commit=642dfcc33771236e86da2d40a7a4888bc92d21ee assertion=transition 937: the-note was asked from node 3, and said Unknown("the connection broke")
scenario=the_cap_and_the_forbid_through_the_real_door seed=14 commit=642dfcc33771236e86da2d40a7a4888bc92d21ee assertion=transition 1931: the-note was asked from node 1, and said nothing
scenario=the_cap_and_the_forbid_through_the_real_door seed=16 commit=642dfcc33771236e86da2d40a7a4888bc92d21ee assertion=transition 550: the-note was asked from node 1, and said Unknown("this node lost the actor")
scenario=the_cap_and_the_forbid_through_the_real_door seed=17 commit=642dfcc33771236e86da2d40a7a4888bc92d21ee assertion=transition 1270: the-note was asked from node 3, and said nothing
scenario=the_cap_and_the_forbid_through_the_real_door seed=18 commit=642dfcc33771236e86da2d40a7a4888bc92d21ee assertion=transition 1844: the-note was asked from node 1, and said nothing
scenario=the_cap_and_the_forbid_through_the_real_door seed=19 commit=642dfcc33771236e86da2d40a7a4888bc92d21ee assertion=transition 1691: the-note was asked from node 3, and said Unknown("the connection broke")

## Red with faults drawn in waits and tonight's fault kinds (decision 183, stream C, 11 November)

With faults drawn in `Sim::pass` and in a revived node's recovery, and the fault kinds added that night (a request that
outlives its sender, a disk failing reads for a handler's poll, a 409 on a timer entry, a handler holding its thread, a slow
store and network, an answer lost at the I/O boundary), at the checks' seeds on `work/dstp-c-waits` 3363c84c8, these
scenarios fail where main's own run does not. They stay in the checks, red where they fail; no scenario, assertion or bound
here changed for it. Each line says what it said and why, as far as that is known (routed in
run/unit-notes/dst-pathologies.md):

- `a_guard_reads_an_agents_kind` seeds 0: "the-note was asked from node 2 with no fault on, and said Ne". Cause: under faults in waits (F: reproduce and triage).
- `the_cap_and_the_forbid_through_the_real_door` seeds 3: "the-note was asked from node 3 with no fault on, and said Ne". Cause: under faults in waits (F: reproduce and triage).

## On the node's one real machine (inventory E-W67, stream F, decision 187)

At the commit below the moves go to `ServedMachine`, the app held as a node holds it (`Options.apps`), with each note at the name a node's door gives its actor. Before, they went to `Policed`, a bare `MoveMachine` from temper-policy's `machine_for`, and to `a_guard_reads_an_agents_kind`'s `MachineFrom<Guarded>`. Run on workspace 4 at seeds 0 to 3, at the commit below and at main c952d892d, the four fail the same seeds by the same kinds of words: an ask of the note that ends unanswered or before `open` has committed (the two kinds this file's section "On the one client" names), and `create_tenant` or a verification unanswered in caller-identity's world, which this move leaves as it was. They differ in the actor's name, and at some seeds in the transition, the node asked and what it heard. Both sets of lines are below, the commit's first and then main's. A plant on the node's door-making, `CedarDoors::door_of` dropping the app's forbids, was run as a scratch patch that was never pushed, on `the_cap_and_the_forbid_through_the_real_door` alone at seeds 0 to 19. At main it went unseen: none of the 20 failed on it, and each failed by one of main's own kinds of words (main without the plant was run at seeds 0 to 3 only). At the commit below, 15 of 20 seeds failed on it with "committed a move no caller may make: (…, "forbids_a_kind" | "capped_by_forbid" | "forbids_on_a_condition", …)".

scenario=a_guard_reads_an_agents_kind seed=0 commit=728a3de7762e546a36777e7c7289cd67eee6f075 assertion=transition 4491: t00000000000000000000000000000005-a00000000000000000000000000000033-Note-the-note was asked from node 2, and said Unknown("this node stopped")
scenario=a_guard_reads_an_agents_kind seed=1 commit=728a3de7762e546a36777e7c7289cd67eee6f075 assertion=transition 215: Principal { kind: Person, id: OpaqueId(ann, 3), acting_for: None, agent_kind: None } moving capped on t00000000000000000000000000000005-a00000000000000000000000000000033-Note-the-note must end as Guarded, and it answered Refused { reason: NoSuchRecord }
scenario=a_guard_reads_an_agents_kind seed=2 commit=728a3de7762e546a36777e7c7289cd67eee6f075 assertion=transition 3656: t00000000000000000000000000000005-a00000000000000000000000000000033-Note-the-note was asked from node 3, and said nothing
scenario=a_guard_reads_an_agents_kind seed=3 commit=728a3de7762e546a36777e7c7289cd67eee6f075 assertion=transition 1668: t00000000000000000000000000000005-a00000000000000000000000000000033-Note-the-note was asked from node 2, and said Unknown("this node stopped")
scenario=the_cap_and_the_forbid_through_the_real_door seed=0 commit=728a3de7762e546a36777e7c7289cd67eee6f075 assertion=transition 140: Principal { kind: AgentForPerson, id: OpaqueId(agent-service, 13), acting_for: Some(OpaqueId(ann, 3)), agent_kind: Some(Name("service")) } moving told_its_kind on t00000000000000000000000000000005-a00000000000000000000000000000033-Note-the-note must end as Applied, and it answered Refused { reason: NoSuchRecord }
scenario=the_cap_and_the_forbid_through_the_real_door seed=1 commit=728a3de7762e546a36777e7c7289cd67eee6f075 assertion=transition 1260: t00000000000000000000000000000005-a00000000000000000000000000000033-Note-the-note was asked from node 1, and said Unknown("this node lost the actor")
scenario=the_cap_and_the_forbid_through_the_real_door seed=2 commit=728a3de7762e546a36777e7c7289cd67eee6f075 assertion=transition 2396: t00000000000000000000000000000005-a00000000000000000000000000000033-Note-the-note was asked from node 1, and said nothing
scenario=the_cap_and_the_forbid_through_the_real_door seed=3 commit=728a3de7762e546a36777e7c7289cd67eee6f075 assertion=transition 3362: t00000000000000000000000000000005-a00000000000000000000000000000033-Note-the-note was asked from node 2, and said the caller's node died
scenario=a_kind_on_the_list_is_read_and_no_other seed=0 commit=728a3de7762e546a36777e7c7289cd67eee6f075 assertion=create_tenant on cluster-platform was never answered
scenario=a_kind_on_the_list_is_read_and_no_other seed=1 commit=728a3de7762e546a36777e7c7289cd67eee6f075 assertion=create_tenant on cluster-platform was never answered
scenario=a_kind_on_the_list_is_read_and_no_other seed=2 commit=728a3de7762e546a36777e7c7289cd67eee6f075 assertion=t00000000000000000000000000000005-a00000000000000000000000000000033-Note-the-note never answered a program claiming " helper", near a listed kind
scenario=a_kind_on_the_list_is_read_and_no_other seed=3 commit=728a3de7762e546a36777e7c7289cd67eee6f075 assertion=ann, in person should have verified, and got Unavailable
scenario=a_forged_claim_changes_nothing seed=0 commit=728a3de7762e546a36777e7c7289cd67eee6f075 assertion=create_tenant on cluster-platform was never answered
scenario=a_forged_claim_changes_nothing seed=1 commit=728a3de7762e546a36777e7c7289cd67eee6f075 assertion=create_tenant on cluster-platform was never answered
scenario=a_forged_claim_changes_nothing seed=2 commit=728a3de7762e546a36777e7c7289cd67eee6f075 assertion=a program with a kind in a header should have verified, and got Unavailable
scenario=a_forged_claim_changes_nothing seed=3 commit=728a3de7762e546a36777e7c7289cd67eee6f075 assertion=a program with a kind in a header should have verified, and got Unavailable

scenario=a_guard_reads_an_agents_kind seed=0 commit=c952d892d24bc4600377a5f803e16e6735e3fb60 assertion=transition 4083: the-note was asked from node 1, and said nothing
scenario=a_guard_reads_an_agents_kind seed=1 commit=c952d892d24bc4600377a5f803e16e6735e3fb60 assertion=transition 215: Principal { kind: Person, id: OpaqueId(ann, 3), acting_for: None, agent_kind: None } moving capped on the-note must end as Guarded, and it answered Refused { reason: NoSuchRecord }
scenario=a_guard_reads_an_agents_kind seed=2 commit=c952d892d24bc4600377a5f803e16e6735e3fb60 assertion=transition 3109: the-note was asked from node 3, and said NeverRan(NoConnection)
scenario=a_guard_reads_an_agents_kind seed=3 commit=c952d892d24bc4600377a5f803e16e6735e3fb60 assertion=transition 1668: the-note was asked from node 2, and said Unknown("this node stopped")
scenario=the_cap_and_the_forbid_through_the_real_door seed=0 commit=c952d892d24bc4600377a5f803e16e6735e3fb60 assertion=transition 140: Principal { kind: AgentForPerson, id: OpaqueId(agent-service, 13), acting_for: Some(OpaqueId(ann, 3)), agent_kind: Some(Name("service")) } moving told_its_kind on the-note must end as Applied, and it answered Refused { reason: NoSuchRecord }
scenario=the_cap_and_the_forbid_through_the_real_door seed=1 commit=c952d892d24bc4600377a5f803e16e6735e3fb60 assertion=transition 1006: the-note was asked from node 1, and said Unknown("the connection broke")
scenario=the_cap_and_the_forbid_through_the_real_door seed=2 commit=c952d892d24bc4600377a5f803e16e6735e3fb60 assertion=transition 2396: the-note was asked from node 1, and said nothing
scenario=the_cap_and_the_forbid_through_the_real_door seed=3 commit=c952d892d24bc4600377a5f803e16e6735e3fb60 assertion=transition 3928: the-note was asked from node 1, and said Unknown("the connection broke")
scenario=a_kind_on_the_list_is_read_and_no_other seed=0 commit=c952d892d24bc4600377a5f803e16e6735e3fb60 assertion=create_tenant on cluster-platform was never answered
scenario=a_kind_on_the_list_is_read_and_no_other seed=1 commit=c952d892d24bc4600377a5f803e16e6735e3fb60 assertion=create_tenant on cluster-platform was never answered
scenario=a_kind_on_the_list_is_read_and_no_other seed=2 commit=c952d892d24bc4600377a5f803e16e6735e3fb60 assertion=the-note never answered a program claiming " helper", near a listed kind
scenario=a_kind_on_the_list_is_read_and_no_other seed=3 commit=c952d892d24bc4600377a5f803e16e6735e3fb60 assertion=ann, in person should have verified, and got Unavailable
scenario=a_forged_claim_changes_nothing seed=0 commit=c952d892d24bc4600377a5f803e16e6735e3fb60 assertion=create_tenant on cluster-platform was never answered
scenario=a_forged_claim_changes_nothing seed=1 commit=c952d892d24bc4600377a5f803e16e6735e3fb60 assertion=create_tenant on cluster-platform was never answered
scenario=a_forged_claim_changes_nothing seed=2 commit=c952d892d24bc4600377a5f803e16e6735e3fb60 assertion=a program with a kind in a header should have verified, and got Unavailable
scenario=a_forged_claim_changes_nothing seed=3 commit=c952d892d24bc4600377a5f803e16e6735e3fb60 assertion=a program with a kind in a header should have verified, and got Unavailable

## Red with faults drawn in drive and in every tick of a pass (decision 187, stream C, 11 November)

Since a5a8b009a, a scenario's own `Sim::drive` draws the seed's faults between its steps, and every tick of a pass draws
with its Advance and its Timer, both only while the run's faults are on. Before that, a drive drew none, and a pass drew
one only after a work step. At the checks' seeds these scenarios fail at a5a8b009a, and they did not fail on main just
before it (ba3c1e147). They stay in the checks, red where they fail; no scenario, assertion or bound here changed for it.
Each line says what it said and why, as far as that is known:

- `a_forged_claim_changes_nothing` seeds 0,1,2,3: "create_tenant on cluster-platform was never answered". Cause: under faults in waits (F: reproduce and triage) (seeds 0,1); one ask under faults, none again under its key (B: the one client) (seeds 2,3).
- `a_kind_on_the_list_is_read_and_no_other` seeds 0,1,2,3: "create_tenant on cluster-platform was never answered". Cause: under faults in waits (F: reproduce and triage) (seeds 0,1); a claim release or binding under faults in waits (F: reproduce and triage) (seeds 2); one ask under faults, none again under its key (B: the one client) (seeds 3).
