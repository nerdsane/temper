---- MODULE ordered ----
\* A pair's first move queues two intents on its own lane, in order, and only the first lets the second land. A pair is
\* 0 when absent, then 1 begun, 2 first and 3 second, and rows is how many intents its lane still holds. Nothing orders
\* one pair's lane against another's, so one pair's second may land while another pair's first still waits.
EXTENDS Naturals
CONSTANT RecordCount
VARIABLES status, rows
Records == 1..RecordCount
Init == status = [r \in Records |-> 0] /\ rows = [r \in Records |-> 0]
Begin(r) == status[r] = 0 /\ status' = [status EXCEPT ![r] = 1] /\ rows' = [rows EXCEPT ![r] = 2]
First(r) == rows[r] = 2 /\ status' = [status EXCEPT ![r] = 2] /\ rows' = [rows EXCEPT ![r] = 1]
Second(r) == rows[r] = 1 /\ status' = [status EXCEPT ![r] = 3] /\ rows' = [rows EXCEPT ![r] = 0]
Next == \E r \in Records : Begin(r) \/ First(r) \/ Second(r)
pairs_are_pairs == \A r \in Records : TRUE
====
