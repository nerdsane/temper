---- MODULE seats ----
\* A reservation claims a seat, with a guard that reads only its own record.
EXTENDS Integers
CONSTANTS RecordCount, SeatInputsPlusOne
VARIABLES held, seat
Records == 1..RecordCount
SeatInputs == {s - 1 : s \in SeatInputsPlusOne}
Init == held = [r \in Records |-> FALSE] /\ seat = [r \in Records |-> 0]
Claim(r, s) == ~held[r] /\ 0 <= s /\ s < 2 /\ held' = [held EXCEPT ![r] = TRUE] /\ seat' = [seat EXCEPT ![r] = s]
Release(r) == held[r] /\ held' = [held EXCEPT ![r] = FALSE] /\ seat' = [seat EXCEPT ![r] = 0]
Next == \E r \in Records : Release(r) \/ \E s \in SeatInputs : Claim(r, s)
one_holder_per_seat == \A a, b \in Records : (held[a] /\ held[b] /\ seat[a] = seat[b]) => a = b
seat_in_range == \A r \in Records : 0 <= seat[r] /\ seat[r] < 2
====
