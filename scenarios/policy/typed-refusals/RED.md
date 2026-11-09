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

These scenarios' own files changed for one reason: the IR's text and maps became what S-IR-03's proof can read, so `.to_owned()` became `.into()` and the like, with nothing asserted changed. A changed file needs a new red, so each ran again at the commit below with the kernel put back to unfinished: no move commits, no read finds anything, and no platform log answers.

scenario=a_refusal_says_nothing_its_caller_may_not_read seed=0 commit=81ca37a923498892deb3bf892e3cb81a32143342 assertion=transition 46: bob moving Open on t0 must apply, and it answered Some(Refused { reason: NoKey })
scenario=a_state_and_a_guard_say_what_would_pass seed=0 commit=81ca37a923498892deb3bf892e3cb81a32143342 assertion=transition 46: bob moving Open on t496 must apply, and it answered Some(Refused { reason: NoKey })

Main's code as it stood, finding 60: an ask about a move answers what stopped the step, so it says what state a ticket is in to someone no statement lets move it. `docs/DST-STRENGTH.md`, "The door round". Through `ws-run`, on seed 1.

scenario=an_ask_hears_what_its_move_would seed=1 commit=0a7dcf86f5684a848265cec5685077638773ebd8 assertion=transition 92: carol may do nothing on a ticket, and an ask about Release when open heard WrongStatus

The same at the commit below, with main merged in, through `ws-run`, on seed 1.

scenario=an_ask_hears_what_its_move_would seed=1 commit=f771d37c5a705c84d040b287e8e217bbd2b61ad8 assertion=transition 92: carol may do nothing on a ticket, and an ask about Release when open heard WrongStatus

The same at the commit below, with policy first merged in and its own ask taken out as its red took it out, through `ws-run`, on seed 1.

scenario=an_ask_hears_what_its_move_would seed=1 commit=4cf00c11d0e12ce4d0ef72400afa4d86961244fe assertion=transition 92: carol may do nothing on a ticket, and an ask about Release when open heard WrongStatus
