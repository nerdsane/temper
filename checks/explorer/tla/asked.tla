---- MODULE asked ----
\* A job's first move makes a call, and only that call's answer settles it. A job is 0 when absent, then 1 waiting and
\* 2 settled, and a row says that a call of that job is waiting. A call waits on the record that made it.
EXTENDS Naturals
CONSTANTS JobCount, StampCount
VARIABLES job, row, stamp
Jobs == 1..JobCount
Stamps == 1..StampCount
Init == job = [j \in Jobs |-> 0] /\ row = [j \in Jobs |-> FALSE] /\ stamp = [s \in Stamps |-> FALSE]
Begin(j) == job[j] = 0 /\ job' = [job EXCEPT ![j] = 1] /\ row' = [row EXCEPT ![j] = TRUE] /\ UNCHANGED stamp
Answer(j) == row[j] /\ job' = [job EXCEPT ![j] = 2] /\ row' = [row EXCEPT ![j] = FALSE] /\ UNCHANGED stamp
OpenStamp(s) == ~stamp[s] /\ stamp' = [stamp EXCEPT ![s] = TRUE] /\ UNCHANGED <<job, row>>
Next == \/ \E j \in Jobs : Begin(j) \/ Answer(j)
        \/ \E s \in Stamps : OpenStamp(s)
settled_has_a_stamp == (\E j \in Jobs : job[j] = 2) => (\E s \in Stamps : stamp[s])
====
