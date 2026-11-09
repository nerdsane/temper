
These scenarios' own files changed for one reason: the IR's text and maps became what S-IR-03's proof can read, so `.to_owned()` became `.into()` and the like, with nothing asserted changed. A changed file needs a new red, so each ran again at the commit below with the kernel put back to unfinished: no move commits, no read finds anything, and no platform log answers.

scenario=app_input_crashes_nothing seed=0 commit=f38459681d8a00000751fb2192116bb5a45c287d assertion=transition 76: a move before anything bad did not commit: it answered Ok(Refused { reason: NoKey })
