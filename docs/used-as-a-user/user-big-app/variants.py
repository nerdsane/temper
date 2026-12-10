#!/usr/bin/env python3
"""Cuts shop.qnt down to some of its records, to see how far a search gets as an app grows: variants.py <shop.qnt> <out dir>."""
import re, sys

text = open(sys.argv[1]).read()
parts = re.split(r"(?m)^(?=module )", text)
head, modules = parts[0], parts[1:]
by_name = {re.match(r"module (\w+)", m).group(1): m for m in modules}
last = by_name["spoke_and_chain"]
RECORD = {"customer_record": "Customer", "part_record": "Part", "mechanic_record": "Mechanic", "job_record": "Job", "invoice_record": "Invoice"}
CUTS = {
    "a-part": ["part_record"],
    "b-customer-part": ["customer_record", "part_record"],
    "c-three": ["customer_record", "part_record", "mechanic_record"],
    "d-four": ["customer_record", "part_record", "mechanic_record", "job_record"],
    "e-five": ["customer_record", "part_record", "mechanic_record", "job_record", "invoice_record"],
}
for name, keep in CUTS.items():
    out = head + "".join(by_name[k] for k in keep)
    app = last
    for record, wire in RECORD.items():
        if record not in keep:
            app = re.sub(rf"  import {record} as {record}\n", "", app)
            app = re.sub(rf"    \{{ decide: Permit, who: CallerPerson, what: \w+\(\{{ record: \"{wire}\",.*\n", "", app)
    if "invoice_record" not in keep:
        app = re.sub(r"  pure val integrations: List\[IntegrationDecl\] = \[.*?\n  \]\n", "", app, flags=re.S)
    if not ("invoice_record" in keep and "job_record" in keep):
        app = re.sub(r"  // A rule across two record types.*?\n  val money_across_jobs_and_invoices: bool = rule\(.*?\n  \)\n", "", app, flags=re.S)
    open(f"{sys.argv[2]}/{name}.qnt", "w").write(out + app)
