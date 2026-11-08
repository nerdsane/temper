---- MODULE calls ----
\* Callers ring seats by id. Records go in one line, callers first, then the two ids past them: one absent id
\* and one fresh id. A ring a shut seat refuses still commits, with the refusal as its outcome.
EXTENDS Naturals
CONSTANTS CallerCount, SeatCount
VARIABLES open, calling, outcome
Callers == 1..CallerCount
Seats == (CallerCount + 1)..(CallerCount + SeatCount)
Absent == CallerCount + SeatCount + 1
Fresh == CallerCount + SeatCount + 2
Slots == 1..Fresh
Init == open = [s \in Slots |-> FALSE] /\ calling = [s \in Slots |-> 0] /\ outcome = [s \in Slots |-> 0]
Open(id) == ~open[id] /\ open' = [open EXCEPT ![id] = TRUE] /\ UNCHANGED <<calling, outcome>>
Shut(id) == open[id] /\ open' = [open EXCEPT ![id] = FALSE] /\ UNCHANGED <<calling, outcome>>
Call(c, id) == calling[c] = 0 /\ calling' = [calling EXCEPT ![c] = id] /\ UNCHANGED <<open, outcome>>
Ring(c) == calling[c] # 0 /\ outcome[c] = 0 /\ UNCHANGED <<open, calling>>
           /\ outcome' = [outcome EXCEPT ![c] = IF open[calling[c]] THEN 1 ELSE 2]
Next == \/ \E id \in Seats \cup {Absent, Fresh} : Open(id)
        \/ \E id \in Seats \cup {Absent} : Shut(id)
        \/ \E c \in Callers, id \in Seats \cup {Absent} : Call(c, id)
        \/ \E c \in Callers : Ring(c)
no_call_is_refused == \A s \in Slots : outcome[s] # 2
answered_means_called == \A s \in Slots : outcome[s] = 0 \/ calling[s] # 0
absent_id_is_never_called == \A s \in Slots : calling[s] # Absent
fresh_id_stays_shut == ~open[Fresh]
====
