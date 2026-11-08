---- MODULE wide ----
\* The two fields that move in a record with many. The others never change, so they are left out here.
EXTENDS Naturals
CONSTANT RecordCount
VARIABLES first, second
Records == 1..RecordCount
Init == first = [r \in Records |-> 0] /\ second = [r \in Records |-> 0]
BumpFirst(r) == first[r] < 3 /\ first' = [first EXCEPT ![r] = @ + 1] /\ UNCHANGED second
BumpSecond(r) == second[r] < 3 /\ second' = [second EXCEPT ![r] = @ + 1] /\ UNCHANGED first
ResetFirst(r) == first[r] # 0 /\ first' = [first EXCEPT ![r] = 0] /\ UNCHANGED second
Next == \E r \in Records : BumpFirst(r) \/ BumpSecond(r) \/ ResetFirst(r)
no_field_passes_another_by_more_than_the_range == \A r \in Records : first[r] <= 3 /\ second[r] <= 3
first_field_stays_put == \A r \in Records : first[r] = 0
====
