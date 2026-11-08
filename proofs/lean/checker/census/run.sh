#!/bin/bash
# Asks cvc5 each question in questions/, keeps its proof in proofs/, and counts the rules used.
# usage: CVC5=<path to cvc5 1.4.2> ./run.sh
set -euo pipefail
cd "$(dirname "$0")"
mkdir -p proofs
for q in questions/*.smt2; do
  b=$(basename "$q" .smt2)
  "$CVC5" --dump-proofs --proof-format-mode=cpc --proof-granularity=dsl-rewrite \
    --dag-thresh=0 --proof-print-conclusion "$q" > "proofs/$b.proof"
  [ "$(head -1 "proofs/$b.proof")" = unsat ] || { echo "$b: cvc5 did not say unsat" >&2; exit 1; }
done
{
  "$CVC5" --version | head -1
  echo "questions: $(ls questions/*.smt2 | wc -l)"
  echo "rule uses across all proofs, most used first:"
  grep -oh ':rule [a-zA-Z0-9_-]*' proofs/*.proof | awk '{print $2}' | sort | uniq -c | sort -rn
} > rules-used.txt
