---- MODULE approvals ----
\* What must eventually happen, where the kernel's own follow-ons are all that fairness may assume.
EXTENDS Naturals
CONSTANT RecordCount
VARIABLES asked, answer_row, answered, approved, poked, retry
vars == <<asked, answer_row, answered, approved, poked, retry>>
Records == 1..RecordCount
Init == asked = [r \in Records |-> FALSE] /\ answer_row = [r \in Records |-> FALSE]
        /\ answered = [r \in Records |-> FALSE] /\ approved = [r \in Records |-> FALSE]
        /\ poked = [r \in Records |-> FALSE] /\ retry = [r \in Records |-> 0]
Ask(r) == ~asked[r] /\ asked' = [asked EXCEPT ![r] = TRUE] /\ answer_row' = [answer_row EXCEPT ![r] = TRUE]
          /\ UNCHANGED <<answered, approved, poked, retry>>
Approve(r) == asked[r] /\ ~approved[r] /\ approved' = [approved EXCEPT ![r] = TRUE]
              /\ UNCHANGED <<asked, answer_row, answered, poked, retry>>
Poke(r) == poked' = [poked EXCEPT ![r] = ~@] /\ UNCHANGED <<asked, answer_row, answered, approved, retry>>
Start(r) == retry[r] = 0 /\ retry' = [retry EXCEPT ![r] = 1]
            /\ UNCHANGED <<asked, answer_row, answered, approved, poked>>
Answer(r) == answer_row[r] /\ answer_row' = [answer_row EXCEPT ![r] = FALSE] /\ answered' = [answered EXCEPT ![r] = TRUE]
             /\ UNCHANGED <<asked, approved, poked, retry>>
Fire(r) == retry[r] # 0 /\ retry' = [retry EXCEPT ![r] = 3 - @]
           /\ UNCHANGED <<asked, answer_row, answered, approved, poked>>
Next == \E r \in Records : Ask(r) \/ Approve(r) \/ Poke(r) \/ Start(r) \/ Answer(r) \/ Fire(r)
\* Only what the kernel does by itself is fair: nobody has to ask, approve, poke or start.
Spec == Init /\ [][Next]_vars /\ \A r \in Records : WF_vars(Answer(r)) /\ WF_vars(Fire(r))
asked_is_answered == \A r \in Records : asked[r] ~> answered[r]
asked_is_approved == \A r \in Records : asked[r] ~> approved[r]
started_gets_done == \A r \in Records : (retry[r] # 0) ~> FALSE
====
