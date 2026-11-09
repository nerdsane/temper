# Red

What a refused caller reads and how it asks (S-POLICY-06), on the real machine under its real door, through the simulator. At the commit below the kernel has the typed value's shape, and a machine fills in none of it: `heard_refusal` says nothing, and a control actor refuses every ask.

scenario=a_forbid_names_its_statement seed=1 commit=022d89660b931789574a021d6257be1b916332bf assertion=transition 60: bob moving Purge on t1 was refused, and it says nothing a caller can read
scenario=no_statement_says_who_would_pass seed=1 commit=022d89660b931789574a021d6257be1b916332bf assertion=transition 60: carol moving Hold on t921 was refused, and it says nothing a caller can read
scenario=a_state_and_a_guard_say_what_would_pass seed=1 commit=022d89660b931789574a021d6257be1b916332bf assertion=transition 60: bob moving Close on t369 was refused, and it says nothing a caller can read
scenario=a_refusal_says_nothing_its_caller_may_not_read seed=1 commit=022d89660b931789574a021d6257be1b916332bf assertion=transition 60: carol moving Hold on t0 was refused, and it says nothing a caller can read
scenario=an_ask_files_one_decision seed=1 commit=022d89660b931789574a021d6257be1b916332bf assertion=transition 78: carol asking must file a decision, and it answered Refused { reason: Caller }

The lines above were taken before three things the scenarios asked too much of were fixed: a statement with a condition was held to say nothing would pass, what a stranger may hear left out whether a ticket is there, which a read of it says to anyone, and a script read the control log with no handler having loaded it. So what the scenarios test came out again at the commit below, and they failed as they now stand:

scenario=a_forbid_names_its_statement seed=1 commit=068a35a67a445e46e4b44978be8f1bcf67e29951 assertion=transition 60: bob moving Purge on t1 was refused, and it says nothing a caller can read
scenario=no_statement_says_who_would_pass seed=1 commit=068a35a67a445e46e4b44978be8f1bcf67e29951 assertion=transition 60: carol moving Hold on t921 was refused, and it says nothing a caller can read
scenario=a_state_and_a_guard_say_what_would_pass seed=1 commit=068a35a67a445e46e4b44978be8f1bcf67e29951 assertion=transition 60: bob moving Close on t369 was refused, and it says nothing a caller can read
scenario=a_refusal_says_nothing_its_caller_may_not_read seed=1 commit=068a35a67a445e46e4b44978be8f1bcf67e29951 assertion=transition 60: carol moving Hold on t0 was refused, and it says nothing a caller can read
scenario=an_ask_files_one_decision seed=1 commit=068a35a67a445e46e4b44978be8f1bcf67e29951 assertion=transition 94: carol asking must file a decision, and it answered Refused { reason: Caller }
