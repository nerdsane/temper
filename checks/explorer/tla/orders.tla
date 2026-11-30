---- MODULE orders ----
\* An order is paid, which queues its shipping, a later move of its own.
EXTENDS Naturals
CONSTANT RecordCount
VARIABLES status, ship_queued
Records == 1..RecordCount
Init == status = [r \in Records |-> "new"] /\ ship_queued = [r \in Records |-> FALSE]
Pay(r) == status[r] = "new" /\ status' = [status EXCEPT ![r] = "paid"]
          /\ ship_queued' = [ship_queued EXCEPT ![r] = TRUE]
Cancel(r) == status[r] = "new" /\ status' = [status EXCEPT ![r] = "cancelled"] /\ UNCHANGED ship_queued
Refund(r) == status[r] = "returned" /\ status' = [status EXCEPT ![r] = "cancelled"] /\ UNCHANGED ship_queued
Ship(r) == ship_queued[r] /\ ship_queued' = [ship_queued EXCEPT ![r] = FALSE]
           /\ status' = IF status[r] = "paid" THEN [status EXCEPT ![r] = "shipped"] ELSE status
Next == \E r \in Records : Pay(r) \/ Cancel(r) \/ Refund(r) \/ Ship(r)
no_order_sits_paid == \A r \in Records : status[r] # "paid"
queued_only_when_paid == \A r \in Records : ship_queued[r] => status[r] = "paid"
====
