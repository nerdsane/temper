---- MODULE calls ----
\* Callers send to seats by id. Records go in one line, callers first, then the two ids past them: one absent id
\* and one fresh id. A send its seat refuses still commits, with the refusal as its outcome. A wish is a first
\* move its own guard always refuses, so it never appears here.
EXTENDS Naturals
CONSTANTS CallerCount, SeatCount
VARIABLES status, calling, sowing, outcome
Callers == 1..CallerCount
Seats == (CallerCount + 1)..(CallerCount + SeatCount)
Absent == CallerCount + SeatCount + 1
Fresh == CallerCount + SeatCount + 2
Slots == 1..Fresh
Init == status = [s \in Slots |-> 0] /\ calling = [s \in Slots |-> 0]
        /\ sowing = [s \in Slots |-> FALSE] /\ outcome = [s \in Slots |-> 0]
Open(id) == status[id] = 0 /\ status' = [status EXCEPT ![id] = 1] /\ UNCHANGED <<calling, sowing, outcome>>
Shut(id) == status[id] = 1 /\ status' = [status EXCEPT ![id] = 2] /\ UNCHANGED <<calling, sowing, outcome>>
Send(c, id, sows) == calling[c] = 0 /\ calling' = [calling EXCEPT ![c] = id]
                     /\ sowing' = [sowing EXCEPT ![c] = sows] /\ UNCHANGED <<status, outcome>>
Pending(c) == calling[c] # 0 /\ outcome[c] = 0
Ring(c) == Pending(c) /\ ~sowing[c] /\ UNCHANGED <<status, calling, sowing>>
           /\ outcome' = [outcome EXCEPT ![c] = IF status[calling[c]] = 1 THEN 1 ELSE 2]
Sprout(c) == Pending(c) /\ sowing[c] /\ UNCHANGED <<calling, sowing>>
             /\ IF status[calling[c]] = 2
                THEN outcome' = [outcome EXCEPT ![c] = 2] /\ UNCHANGED status
                ELSE outcome' = [outcome EXCEPT ![c] = 1] /\ status' = [status EXCEPT ![calling[c]] = 1]
Next == \/ \E id \in Seats \cup {Absent, Fresh} : Open(id)
        \/ \E id \in Seats \cup {Absent} : Shut(id)
        \/ \E c \in Callers, id \in Seats \cup {Absent}, sows \in BOOLEAN : Send(c, id, sows)
        \/ \E c \in Callers : Ring(c) \/ Sprout(c)
no_ring_is_refused == \A s \in Slots : outcome[s] # 2 \/ sowing[s]
no_sprout_is_refused == \A s \in Slots : outcome[s] # 2 \/ ~sowing[s]
answered_means_called == \A s \in Slots : outcome[s] = 0 \/ calling[s] # 0
absent_id_is_never_called == \A s \in Slots : calling[s] # Absent
fresh_id_stays_blank == status[Fresh] = 0
====
