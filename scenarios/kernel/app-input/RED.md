
These scenarios' own files changed for one reason: the IR's text and maps became what S-IR-03's proof can read, so `.to_owned()` became `.into()` and the like, with nothing asserted changed. A changed file needs a new red, so each ran again at the commit below with the kernel put back to unfinished: no move commits, no read finds anything, and no platform log answers.

scenario=app_input_crashes_nothing seed=0 commit=f38459681d8a00000751fb2192116bb5a45c287d assertion=transition 76: a move before anything bad did not commit: it answered Ok(Refused { reason: NoKey })

## Red with faults drawn in drive and in every tick of a pass (decision 187, stream C, 11 November)

Since a5a8b009a, a scenario's own `Sim::drive` draws the seed's faults between its steps, and every tick of a pass draws
with its Advance and its Timer, both only while the run's faults are on. Before that, a drive drew none, and a pass drew
one only after a work step. At the checks' seeds these scenarios fail at a5a8b009a, and they did not fail on main just
before it (ba3c1e147). They stay in the checks, red where they fail; no scenario, assertion or bound here changed for it.
Each line says what it said and why, as far as that is known:

- `app_input_crashes_nothing` seeds 0,1,2: "gets-bad-input was asked from node 1 and said NeverRan(Refus". Cause: under faults in waits (F: reproduce and triage).
