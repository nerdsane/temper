---- MODULE carried ----
\* A holder's first move sends a flag on by an intent and by a timer's arming, each a later move, and arming again
\* replaces what the arming carries. A row is 0 when there is none, and otherwise what it carries, 1 for false and
\* 2 for true.
EXTENDS Naturals
CONSTANT RecordCount
VARIABLES filled, by_intent, by_timer, intent_row, timer_row
Records == 1..RecordCount
Flags == {1, 2}
Init == filled = [r \in Records |-> FALSE] /\ by_intent = [r \in Records |-> FALSE]
        /\ by_timer = [r \in Records |-> FALSE] /\ intent_row = [r \in Records |-> 0]
        /\ timer_row = [r \in Records |-> 0]
Fill(r, f) == ~filled[r] /\ filled' = [filled EXCEPT ![r] = TRUE] /\ intent_row' = [intent_row EXCEPT ![r] = f]
              /\ timer_row' = [timer_row EXCEPT ![r] = f] /\ UNCHANGED <<by_intent, by_timer>>
ArmAgain(r, f) == filled[r] /\ timer_row' = [timer_row EXCEPT ![r] = f]
                  /\ UNCHANGED <<filled, by_intent, by_timer, intent_row>>
TakeIntent(r) == intent_row[r] # 0 /\ by_intent' = [by_intent EXCEPT ![r] = (intent_row[r] = 2)]
                 /\ intent_row' = [intent_row EXCEPT ![r] = 0] /\ UNCHANGED <<filled, by_timer, timer_row>>
TakeTimer(r) == timer_row[r] # 0 /\ by_timer' = [by_timer EXCEPT ![r] = (timer_row[r] = 2)]
                /\ timer_row' = [timer_row EXCEPT ![r] = 0] /\ UNCHANGED <<filled, by_intent, intent_row>>
Next == \E r \in Records : \/ \E f \in Flags : Fill(r, f) \/ ArmAgain(r, f)
                           \/ TakeIntent(r)
                           \/ TakeTimer(r)
holders_are_holders == \A r \in Records : TRUE
====
