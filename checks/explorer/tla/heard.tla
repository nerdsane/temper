---- MODULE heard ----
\* A message hands a flag to its receiver, and its outcome comes back to its sender as a move of its own, heard if it
\* was applied and unheard if it was refused. A sender is 0 when absent, then 1 sent, 2 heard and 3 unheard. What a
\* message carries is 1 for false and 2 for true, and what comes back is 1 for heard and 2 for unheard.
EXTENDS Naturals
CONSTANTS SenderCount, ReceiverCount
VARIABLES sender, receiver, took, aimed_at, carrying, back_row
Senders == 1..SenderCount
Receivers == 1..ReceiverCount
\* An id no receiver has.
AbsentReceiver == ReceiverCount + 1
Init == sender = [s \in Senders |-> 0] /\ receiver = [r \in Receivers |-> 0] /\ took = [r \in Receivers |-> FALSE]
        /\ aimed_at = [s \in Senders |-> 0] /\ carrying = [s \in Senders |-> 0] /\ back_row = [s \in Senders |-> 0]
Send(s, r, f) == sender[s] = 0 /\ sender' = [sender EXCEPT ![s] = 1] /\ aimed_at' = [aimed_at EXCEPT ![s] = r]
                 /\ carrying' = [carrying EXCEPT ![s] = f] /\ UNCHANGED <<receiver, took, back_row>>
OpenReceiver(r) == receiver[r] = 0 /\ receiver' = [receiver EXCEPT ![r] = 1]
                   /\ UNCHANGED <<sender, took, aimed_at, carrying, back_row>>
Take(s) == aimed_at[s] # 0 /\ aimed_at' = [aimed_at EXCEPT ![s] = 0] /\ carrying' = [carrying EXCEPT ![s] = 0]
           /\ UNCHANGED <<sender, receiver>>
           /\ IF aimed_at[s] # AbsentReceiver /\ receiver[aimed_at[s]] = 1
              THEN took' = [took EXCEPT ![aimed_at[s]] = (carrying[s] = 2)] /\ back_row' = [back_row EXCEPT ![s] = 1]
              ELSE back_row' = [back_row EXCEPT ![s] = 2] /\ UNCHANGED took
ComesBack(s) == back_row[s] # 0 /\ sender' = [sender EXCEPT ![s] = back_row[s] + 1]
                /\ back_row' = [back_row EXCEPT ![s] = 0] /\ UNCHANGED <<receiver, took, aimed_at, carrying>>
Next == \/ \E s \in Senders, r \in Receivers \cup {AbsentReceiver}, f \in {1, 2} : Send(s, r, f)
        \/ \E r \in Receivers : OpenReceiver(r)
        \/ \E s \in Senders : Take(s) \/ ComesBack(s)
Heard == \E s \in Senders : sender[s] = 2
Taken == \E r \in Receivers : took[r]
heard_means_taken == Heard => Taken
took_means_heard == Taken => Heard
====
