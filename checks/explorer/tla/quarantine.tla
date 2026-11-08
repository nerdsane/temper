---- MODULE quarantine ----
\* What a run owes when a record is quarantined: a release is a person's move, so only rows that can go are fair.
EXTENDS Naturals
CONSTANT RecordCount
VARIABLES asked, first_row, second_row, first_done, second_done, quarantined
vars == <<asked, first_row, second_row, first_done, second_done, quarantined>>
Records == 1..RecordCount
Init == asked = [r \in Records |-> FALSE] /\ first_row = [r \in Records |-> FALSE]
        /\ second_row = [r \in Records |-> FALSE] /\ first_done = [r \in Records |-> FALSE]
        /\ second_done = [r \in Records |-> FALSE] /\ quarantined = [r \in Records |-> FALSE]
Ask(r) == ~asked[r] /\ asked' = [asked EXCEPT ![r] = TRUE] /\ first_row' = [first_row EXCEPT ![r] = TRUE]
          /\ second_row' = [second_row EXCEPT ![r] = TRUE] /\ UNCHANGED <<first_done, second_done, quarantined>>
Quarantine(r) == ~quarantined[r] /\ quarantined' = [quarantined EXCEPT ![r] = TRUE]
                 /\ UNCHANGED <<asked, first_row, second_row, first_done, second_done>>
Release(r) == quarantined[r] /\ quarantined' = [quarantined EXCEPT ![r] = FALSE]
              /\ UNCHANGED <<asked, first_row, second_row, first_done, second_done>>
First(r) == first_row[r] /\ ~quarantined[r] /\ first_row' = [first_row EXCEPT ![r] = FALSE]
            /\ first_done' = [first_done EXCEPT ![r] = TRUE]
            /\ UNCHANGED <<asked, second_row, second_done, quarantined>>
Second(r) == second_row[r] /\ ~first_row[r] /\ second_row' = [second_row EXCEPT ![r] = FALSE]
             /\ second_done' = [second_done EXCEPT ![r] = TRUE]
             /\ UNCHANGED <<asked, first_row, first_done, quarantined>>
Next == \E r \in Records : Ask(r) \/ Quarantine(r) \/ Release(r) \/ First(r) \/ Second(r)
\* Only what the kernel does by itself is fair: nobody has to ask, quarantine or release.
Spec == Init /\ [][Next]_vars /\ \A r \in Records : WF_vars(First(r)) /\ WF_vars(Second(r))
first_lands == \A r \in Records : asked[r] ~> first_done[r]
second_lands == \A r \in Records : asked[r] ~> second_done[r]
a_free_row_lands == (asked[1] /\ ~first_done[1] /\ ~quarantined[1]) ~> (first_done[1] \/ quarantined[1])
====
