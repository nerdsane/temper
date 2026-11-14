---- MODULE rounds ----
\* A timer goes round three armings, each arming the next, and only a person's finish can end it.
EXTENDS Naturals
CONSTANT RecordCount
VARIABLES phase, done
vars == <<phase, done>>
Records == 1..RecordCount
Init == phase = [r \in Records |-> 0] /\ done = [r \in Records |-> FALSE]
Start(r) == phase[r] = 0 /\ ~done[r] /\ phase' = [phase EXCEPT ![r] = 1] /\ UNCHANGED done
Finish(r) == phase[r] # 0 /\ phase' = [phase EXCEPT ![r] = 0] /\ done' = [done EXCEPT ![r] = TRUE]
Fire(r) == phase[r] # 0 /\ phase' = [phase EXCEPT ![r] = (@ % 3) + 1] /\ UNCHANGED done
Next == \E r \in Records : Start(r) \/ Finish(r) \/ Fire(r)
\* Only what the kernel does by itself is fair: nobody has to start or finish.
Spec == Init /\ [][Next]_vars /\ \A r \in Records : WF_vars(Fire(r))
started_gets_done == \A r \in Records : (phase[r] # 0) ~> done[r]
second_arming_passes == (phase[1] = 2) ~> (phase[1] # 2)
\* What the same app's rules say as a rule of the production step reads: of the state, not of one record.
any_started_gets_done == (\E r \in Records : phase[r] # 0) ~> (\E r \in Records : done[r])
some_second_arming_leaves == (\E r \in Records : phase[r] = 2)
                             ~> (\E r \in Records : phase[r] \in {1, 3} \/ done[r])
====
