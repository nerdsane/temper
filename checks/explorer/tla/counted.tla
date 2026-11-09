---- MODULE counted ----
\* Rules that compare a count of records with a number, each of which only that many records and one more can break.
\* A lamp is 0 when absent, then 1 lit and 2 dim, and its weight is 1 from when it is first lit. A bin is 0 when absent,
\* then 1 full and 2 empty.
EXTENDS Naturals, FiniteSets
CONSTANTS LampCount, BinCount
VARIABLES lamp, bin
Lamps == 1..LampCount
Bins == 1..BinCount
Init == lamp = [l \in Lamps |-> 0] /\ bin = [b \in Bins |-> 0]
Light(l) == lamp[l] = 0 /\ lamp' = [lamp EXCEPT ![l] = 1] /\ UNCHANGED bin
Dim(l) == lamp[l] = 1 /\ lamp' = [lamp EXCEPT ![l] = 2] /\ UNCHANGED bin
Relight(l) == lamp[l] = 2 /\ lamp' = [lamp EXCEPT ![l] = 1] /\ UNCHANGED bin
Fill(b) == bin[b] = 0 /\ bin' = [bin EXCEPT ![b] = 1] /\ UNCHANGED lamp
Empty(b) == bin[b] = 1 /\ bin' = [bin EXCEPT ![b] = 2] /\ UNCHANGED lamp
Refill(b) == bin[b] = 2 /\ bin' = [bin EXCEPT ![b] = 1] /\ UNCHANGED lamp
Next == \/ \E l \in Lamps : Light(l) \/ Dim(l) \/ Relight(l)
        \/ \E b \in Bins : Fill(b) \/ Empty(b) \/ Refill(b)
Lit == Cardinality({l \in Lamps : lamp[l] = 1})
Full == Cardinality({b \in Bins : bin[b] = 1})
at_most_two_lit == Lit <= 2
at_most_three_lit == Lit <= 3
at_most_two_lit_or_full == Lit + Full <= 2
weight_at_most_three == Cardinality({l \in Lamps : lamp[l] # 0}) <= 3
no_four_lit == \A a, b, c, d \in Lamps : ~(lamp[a] = 1 /\ lamp[b] = 1 /\ lamp[c] = 1 /\ lamp[d] = 1
                                         /\ a # b /\ a # c /\ a # d /\ b # c /\ b # d /\ c # d)
at_most_four_lit == Lit <= 4
at_most_a_million_lit == Lit <= 1000000
====
