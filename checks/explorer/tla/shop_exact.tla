---- MODULE shop_exact ----
\* The module shop, but for what a refusal on its way back remembers: which id refused it, as the real step's row does. So
\* this one has the same number of states as the step, where shop has the same states only once that is left out.
\* An order paid queues its shipping for itself and its bill for an invoice, each a later move, and a bill can
\* reach an invoice that isn't open, which sends a refusal back to the order.
EXTENDS Naturals
CONSTANTS OrderCount, InvoiceCount
VARIABLES order, invoice, ship_row, bill_row, back_row, bill_refused
Orders == 1..OrderCount
Invoices == 1..InvoiceCount
\* An id no invoice has.
AbsentInvoice == InvoiceCount + 1
Init == order = [o \in Orders |-> 0] /\ invoice = [i \in Invoices |-> 0] /\ ship_row = [o \in Orders |-> FALSE]
        /\ bill_row = [o \in Orders |-> 0] /\ back_row = [o \in Orders |-> 0]
        /\ bill_refused = [o \in Orders |-> FALSE]
Pay(o, i) == order[o] = 0 /\ order' = [order EXCEPT ![o] = 1] /\ ship_row' = [ship_row EXCEPT ![o] = TRUE]
             /\ bill_row' = [bill_row EXCEPT ![o] = i] /\ UNCHANGED <<invoice, back_row, bill_refused>>
OpenInvoice(i) == invoice[i] = 0 /\ invoice' = [invoice EXCEPT ![i] = 1]
                  /\ UNCHANGED <<order, ship_row, bill_row, back_row, bill_refused>>
Ship(o) == ship_row[o] /\ ship_row' = [ship_row EXCEPT ![o] = FALSE] /\ order' = [order EXCEPT ![o] = 2]
           /\ UNCHANGED <<invoice, bill_row, back_row, bill_refused>>
Bill(o) == bill_row[o] # 0 /\ bill_row' = [bill_row EXCEPT ![o] = 0] /\ UNCHANGED <<order, ship_row, bill_refused>>
           /\ IF bill_row[o] # AbsentInvoice /\ invoice[bill_row[o]] = 1
              THEN invoice' = [invoice EXCEPT ![bill_row[o]] = 2] /\ UNCHANGED back_row
              ELSE back_row' = [back_row EXCEPT ![o] = bill_row[o]] /\ UNCHANGED invoice
Back(o) == back_row[o] # 0 /\ back_row' = [back_row EXCEPT ![o] = 0]
           /\ bill_refused' = [bill_refused EXCEPT ![o] = TRUE] /\ UNCHANGED <<order, invoice, ship_row, bill_row>>
Next == \/ \E o \in Orders, i \in Invoices \cup {AbsentInvoice} : Pay(o, i)
        \/ \E i \in Invoices : OpenInvoice(i)
        \/ \E o \in Orders : Ship(o) \/ Bill(o) \/ Back(o)
Billed == \E i \in Invoices : invoice[i] = 2
billed_has_a_payment == Billed => \E o \in Orders : order[o] # 0
paid_has_a_bill == \A o \in Orders : order[o] = 1 => Billed
shipped_has_a_bill == \A o \in Orders : order[o] = 2 => Billed
====
