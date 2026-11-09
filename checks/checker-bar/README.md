# The checker's same-work comparison

Sesh's bar: the small checker as accurate as Ethos and faster than Bend, single-core and multi-core. Ethos and Logos
read the same proofs, so they have a direct number. Bend doesn't: it checks dependent types, and our checker checks the
steps of a refutation. This folder is what gives it one. No check in the gate runs it, and it judges nothing.

## What is compared

`same-work/bend_bench_port.py` takes Bend's own benchmark, `bench/checker/proofs_<n>` of bendlang/bend, on Bend's home
ground: laws proved by structural induction over three families of datatypes. It writes each law's base case and step
case as one question and a proof with the same rewrites as Bend's, so `%add_zero(a) : ...; {==}` in Bend is
`instantiate`, `cong`, `trans`, `contra` here. The theorems, their count and the size of the steps are the same.

How comparable that is:

| | Bend | small checker |
|---|---|---|
| the same statements | yes | yes, a law's cases |
| the same rewrites, one for one | yes | yes, by a generator written from Bend's text |
| that the definitions terminate and are total | checked | not checked: a function's equations are facts of the question |
| the linear `cpy` terms | checked | no such thing |
| that base and step are all the cases of an induction | checked | not checked: no question says so |
| one environment for the whole file | yes | no: each case reads its own declarations again |
| the trusted kernel | BendTT, proved in Lean, compiled to C | this checker, its rules proved in Lean and its Rust in Verus |

So the fair readings are these, and `compare.py` gives all of them:

1. Whole against whole: the BendTT kernel on the whole file, against every case here. Bend does more per definition and
   we do more per case.
2. Theorems against proofs: Bend's whole file less the same file with its theorems taken out, against every case here
   less reading the questions alone. This takes each side's reading of definitions off.
3. Our whole against Bend's theorems alone, the least favourable to us, which gives Bend its definitions for free and
   charges us for reading every declaration again.

`bend --check-only`, Bend's fast checker, is not its proven kernel, so it is a number beside these and not the bar.

Multi-core: neither `bendtt` nor `bend --check-only` takes one file on many cores, though `bend`'s runtime uses a few of
them. The most a process per file can give is `bend_chunks.py`: the bench in 16 files, each with its prelude, run at
once. A single proof here takes one core, since one arena holds its terms: what runs at once is the proofs.

`temper_rules.py` is the other reading, on what Temper asks: the account, the order and the 30-state machine that the
earlier trial wrote as Bend proofs, as questions, with cvc5's proofs through the translator. Bend's proofs there are an
agent's, and a solver's are longer, so `scale30_hand.py` writes the 30-state machine's as an agent would: by the cases
of the state and the action, one fact each.

## Running it

```sh
# Build `checker-bar` from this folder. Then, with Bend's bench at $B:
same-work/bend_bench_port.py 3200 p3200.raw
checker-bar stamp p3200.raw p3200.pack              # each proof's first line names its question's hash
checker-bar run p3200.pack 1 5                      # one thread, the least of 5
checker-bar run p3200.pack 16 5                     # 16 threads
checker-bar agree p3200.pack                        # the same answers on 1, 2, 4, 8 and 16 threads, half of them refused
same-work/bend_split.py $B/main.bend 3200 whole.bend defs.bend
same-work/bend_chunks.py $B/main.bend 16 chunks
same-work/compare.py out.tsv                        # reads the paths at its top
```
