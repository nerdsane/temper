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

## What it said

On this laptop (AMD Ryzen AI 7 PRO 350, 8 cores and 16 threads, under a load of about 25 from other work), on 9 November 2026,
with Bend 2.0.39. Each is the least of a few runs of a whole process, one core being `taskset`, and instructions in user
code. It says what these ran on and no more: run it again before reading a number as today's.

| `proofs_3200`: 17,074 cases | one core, ms | instructions | many cores, ms |
|---|---|---|---|
| small checker | 535 | 5.81e9 | 83, on 16 threads |
| BendTT kernel, the proven one | 1,488 | 10.29e9 | 196, 16 files at once |
| `bend --check-only`, the fast one, not proven | 4,961 | | 1,813, as it runs |
| `bend --verdict`, both | | | 6,630, as it runs |

Each side's reading of definitions taken off: small checker 310 ms and 2.69e9, BendTT 939 ms and 4.51e9. The third
reading above, our whole against Bend's theorems alone: 535 ms against 939 ms by the clock, and 5.81e9 against 4.51e9
instructions, which it loses. Sizes 100, 400 and 1600 say the same.

| Temper's claims, one core | small checker, ms, instructions | BendTT kernel, ms, instructions | `bend --check-only`, ms |
|---|---|---|---|
| the account, 3 questions, cvc5's proofs | 3.7, 10.5e6 | 6.0, 10.7e6 | 444 |
| the order, cvc5's proof | 3.0, 13.1e6 | 4.5, 8.0e6 | 391 |
| the 30-state machine, cvc5's proof, 18,518 commands | 46.1, 318.6e6 | 24.5, 251.3e6 | 733 |
| the 30-state machine, an agent's proof, 9,927 commands | 22.4, 196.8e6 | 24.5, 251.3e6 | 733 |

So a solver's proof of the 30-state machine loses to Bend's kernel on one core: Bend's proof is an agent's and comes
to 900 computations, and cvc5's is twice as long as one an agent would write.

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
