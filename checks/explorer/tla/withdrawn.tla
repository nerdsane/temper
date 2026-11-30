---- MODULE withdrawn ----
\* A request's delivery can take the asking away and answer nothing, and a run can stop right after it.
EXTENDS Naturals
CONSTANT RecordCount
VARIABLES row, answered, late_row, reply_row, late_answered
vars == <<row, answered, late_row, reply_row, late_answered>>
Records == 1..RecordCount
Init == row = [r \in Records |-> FALSE] /\ answered = [r \in Records |-> FALSE]
        /\ late_row = [r \in Records |-> FALSE] /\ reply_row = [r \in Records |-> FALSE]
        /\ late_answered = [r \in Records |-> FALSE]
Ask(r) == ~row[r] /\ ~answered[r] /\ row' = [row EXCEPT ![r] = TRUE]
          /\ UNCHANGED <<answered, late_row, reply_row, late_answered>>
Answer(r) == ~answered[r] /\ answered' = [answered EXCEPT ![r] = TRUE]
             /\ UNCHANGED <<row, late_row, reply_row, late_answered>>
AskLate(r) == ~late_row[r] /\ ~reply_row[r] /\ ~late_answered[r] /\ late_row' = [late_row EXCEPT ![r] = TRUE]
              /\ UNCHANGED <<row, answered, reply_row, late_answered>>
Withdraw(r) == row[r] /\ row' = [row EXCEPT ![r] = FALSE]
               /\ UNCHANGED <<answered, late_row, reply_row, late_answered>>
Pass(r) == late_row[r] /\ late_row' = [late_row EXCEPT ![r] = FALSE] /\ reply_row' = [reply_row EXCEPT ![r] = TRUE]
           /\ UNCHANGED <<row, answered, late_answered>>
Reply(r) == reply_row[r] /\ reply_row' = [reply_row EXCEPT ![r] = FALSE]
            /\ late_answered' = [late_answered EXCEPT ![r] = TRUE] /\ UNCHANGED <<row, answered, late_row>>
Next == \E r \in Records : Ask(r) \/ Answer(r) \/ AskLate(r) \/ Withdraw(r) \/ Pass(r) \/ Reply(r)
\* Only what the kernel does by itself is fair: nobody has to ask or answer.
Spec == Init /\ [][Next]_vars /\ \A r \in Records : WF_vars(Withdraw(r)) /\ WF_vars(Pass(r)) /\ WF_vars(Reply(r))
asking_is_answered == \A r \in Records : row[r] ~> answered[r]
late_asking_is_answered == \A r \in Records : late_row[r] ~> late_answered[r]
====
