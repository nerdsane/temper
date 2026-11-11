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

## Red with faults drawn in waits and tonight's fault kinds (decision 183, stream C, 11 November)

With faults drawn in `Sim::pass` and in a revived node's recovery, and the fault kinds added that night (a request that
outlives its sender, a disk failing reads for a handler's poll, a 409 on a timer entry, a handler holding its thread, a slow
store and network, an answer lost at the I/O boundary), at the gate's seeds on `work/dstp-c-waits` 3363c84c8, these
scenarios fail where main's own run does not. They stay in the gate, red where they fail; no scenario, assertion or bound
here changed for it. Each line says what it said and why, as far as that is known (routed in
run/unit-notes/dst-pathologies.md):

- `a_guard_reads_an_agents_kind` seeds 0: "the-note was asked from node 2 with no fault on, and said Ne". Cause: under faults in waits (F: reproduce and triage).
- `the_cap_and_the_forbid_through_the_real_door` seeds 3: "the-note was asked from node 3 with no fault on, and said Ne". Cause: under faults in waits (F: reproduce and triage).
