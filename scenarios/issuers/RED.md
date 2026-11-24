# Red before green: an agent's kinds follow its binding's list

What `temper-v2 dst agent_kinds_follow_the_binding --seed 0 --seeds 8` printed at d528e81d04, before
`set_agent_kinds` and its route existed, on a Tensorlake box (16 CPUs), 24 November 2026. Seeds 0 to 7 all failed the
same way, each after the agent's first ask was told it may not start a counter, its kind off the list.

## Setting a binding's agent kinds has no route (S-AUTH-08)

scenario=agent_kinds_follow_the_binding seed=0 commit=d528e81d045c5990e2f8049c98767e4def66b110 assertion=transition 24793: the platform's set_agent_kinds of finder, fixer was told 404 {"code":"undeclared_route","names":"POST /tenants/eaca29d548843eae4646f3be4859ff31/issuers/agent-kinds"}, where it should be done
scenario=agent_kinds_follow_the_binding seed=1 commit=d528e81d045c5990e2f8049c98767e4def66b110 assertion=transition 10552: the platform's set_agent_kinds of finder, fixer was told 404 {"code":"undeclared_route","names":"POST /tenants/eaca29d548843eae4646f3be4859ff31/issuers/agent-kinds"}, where it should be done
scenario=agent_kinds_follow_the_binding seed=2 commit=d528e81d045c5990e2f8049c98767e4def66b110 assertion=transition 13616: the platform's set_agent_kinds of finder, fixer was told 404 {"code":"undeclared_route","names":"POST /tenants/eaca29d548843eae4646f3be4859ff31/issuers/agent-kinds"}, where it should be done
scenario=agent_kinds_follow_the_binding seed=3 commit=d528e81d045c5990e2f8049c98767e4def66b110 assertion=transition 13809: the platform's set_agent_kinds of finder, fixer was told 404 {"code":"undeclared_route","names":"POST /tenants/eaca29d548843eae4646f3be4859ff31/issuers/agent-kinds"}, where it should be done
