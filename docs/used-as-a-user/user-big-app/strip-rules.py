#!/usr/bin/env python3
"""shop-no-rules.qnt is shop.qnt without its rules, since a bundle with a rule can't be admitted today."""
import re, sys
s = open(sys.argv[1]).read()
s = re.sub(r"\n  val \w+: bool = rule\(every\(.*?\n", "\n", s)
s = re.sub(r"\n  // A rule across two record types.*?\n  val money_across_jobs_and_invoices: bool = rule\(.*?\n  \)\n", "\n", s, flags=re.S)
open(sys.argv[2], "w").write(s)
