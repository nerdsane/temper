---- MODULE registry ----
\* Records ask one registry actor for the one thing it holds, by messages in the sender's log order.
EXTENDS Naturals, Sequences
CONSTANT RecordCount
VARIABLES status, to_registry, reply, holder
Records == 1..RecordCount
Init == status = [r \in Records |-> "idle"] /\ to_registry = [r \in Records |-> <<>>]
        /\ reply = [r \in Records |-> "none"] /\ holder = 0
Ask(r) == status[r] = "idle" /\ status' = [status EXCEPT ![r] = "asking"]
          /\ to_registry' = [to_registry EXCEPT ![r] = Append(@, "ask")] /\ UNCHANGED <<reply, holder>>
Drop(r) == status[r] = "holding" /\ status' = [status EXCEPT ![r] = "idle"]
           /\ to_registry' = [to_registry EXCEPT ![r] = Append(@, "release")] /\ UNCHANGED <<reply, holder>>
Deliver(r) == to_registry[r] # <<>> /\ to_registry' = [to_registry EXCEPT ![r] = Tail(@)] /\ UNCHANGED status
              /\ IF Head(to_registry[r]) = "ask"
                 THEN IF holder = 0
                      THEN holder' = r /\ reply' = [reply EXCEPT ![r] = "grant"]
                      ELSE UNCHANGED holder /\ reply' = [reply EXCEPT ![r] = "deny"]
                 ELSE holder' = (IF holder = r THEN 0 ELSE holder) /\ UNCHANGED reply
Answer(r) == reply[r] # "none" /\ status' = [status EXCEPT ![r] = IF reply[r] = "grant" THEN "holding" ELSE "idle"]
             /\ reply' = [reply EXCEPT ![r] = "none"] /\ UNCHANGED <<to_registry, holder>>
Next == \E r \in Records : Ask(r) \/ Drop(r) \/ Deliver(r) \/ Answer(r)
one_holder_at_most == \A a, b \in Records : (status[a] = "holding" /\ status[b] = "holding") => a = b
a_holder_is_registered == \A r \in Records : status[r] = "holding" => holder = r
nobody_is_denied == \A r \in Records : reply[r] # "deny"
====
