---- MODULE door ----
\* Opening a door queues bringing something in, and the door may close before that lands.
EXTENDS Naturals
CONSTANT RecordCount
VARIABLES open, brought, queued
Records == 1..RecordCount
Init == open = [r \in Records |-> FALSE] /\ brought = [r \in Records |-> FALSE] /\ queued = [r \in Records |-> FALSE]
Open(r) == ~open[r] /\ ~queued[r] /\ open' = [open EXCEPT ![r] = TRUE] /\ queued' = [queued EXCEPT ![r] = TRUE]
           /\ UNCHANGED brought
Close(r) == open[r] /\ open' = [open EXCEPT ![r] = FALSE] /\ brought' = [brought EXCEPT ![r] = FALSE]
            /\ UNCHANGED queued
Bring(r) == queued[r] /\ brought' = [brought EXCEPT ![r] = TRUE] /\ queued' = [queued EXCEPT ![r] = FALSE]
            /\ UNCHANGED open
Next == \E r \in Records : Open(r) \/ Close(r) \/ Bring(r)
brought_only_while_open == \A r \in Records : brought[r] => open[r]
====
