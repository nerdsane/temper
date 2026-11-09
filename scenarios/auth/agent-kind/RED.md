# Red

An agent's kind (S-AUTH-08), on the real machine through the simulator, from an app in Quint through the one loader. Each scenario ran at the commit below, where a principal can hold a kind and the library has no form that reads one, so the one loader refuses the app, and that is the assertion each failed on. These ran on a build workspace, through `ws-run`, so the simulator's record of them is in that workspace's clone.

scenario=a_guard_reads_an_agents_kind seed=1 commit=cd1038401e02424994339af27a9a63f85a252392 assertion=the one loader refused the app: Spec(Refusal { location: Location { line: 27, column: 13 }, reason: UnknownName, naming: Some(Name("agent_kind_is")) })
scenario=a_guard_reads_an_agents_kind seed=2 commit=cd1038401e02424994339af27a9a63f85a252392 assertion=the one loader refused the app: Spec(Refusal { location: Location { line: 27, column: 13 }, reason: UnknownName, naming: Some(Name("agent_kind_is")) })
scenario=a_guard_reads_an_agents_kind seed=3 commit=cd1038401e02424994339af27a9a63f85a252392 assertion=the one loader refused the app: Spec(Refusal { location: Location { line: 27, column: 13 }, reason: UnknownName, naming: Some(Name("agent_kind_is")) })
