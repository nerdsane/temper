# Red before green: an authorize asks one record's actor once a move

What `temper-v2 dst an_authorize_asks_a_record_once --seed 0 --seeds 4` printed at 5a3990402c, on the warm pool
(temper-v2-warm-11), 29 November 2026 (task t-v2-perf-authorize-one-turn). Seeds 0 to 3 all failed the same way, on
the turns assertion, after every answer of the six-move authorize was byte for byte the one-move answer for its action:
the six-move authorize asked the counter's actors 7 times under its request's span (the app's control pointer once, then
the record's actor once a move), where a one-move authorize asked them 2 times.

## The asks of a record's actor grow with the moves asked of it

scenario=an_authorize_asks_a_record_once seed=0 commit=5a3990402cf7e21779b62ad0e1fc51ab235f1a72 assertion=transition 16030: an authorize of 6 moves of the one record r-0 asked the counter's actors 7 times, where an authorize of one move of it asked them 2 (one move alone: bump 2, start 2, stop 2): the turns of a record's actor grow with the moves asked of it
scenario=an_authorize_asks_a_record_once seed=1 commit=5a3990402cf7e21779b62ad0e1fc51ab235f1a72 assertion=transition 9727: an authorize of 6 moves of the one record r-1 asked the counter's actors 7 times, where an authorize of one move of it asked them 2 (one move alone: bump 2, start 2, stop 2): the turns of a record's actor grow with the moves asked of it
scenario=an_authorize_asks_a_record_once seed=2 commit=5a3990402cf7e21779b62ad0e1fc51ab235f1a72 assertion=transition 13142: an authorize of 6 moves of the one record r-2 asked the counter's actors 7 times, where an authorize of one move of it asked them 2 (one move alone: bump 2, start 2, stop 2): the turns of a record's actor grow with the moves asked of it
scenario=an_authorize_asks_a_record_once seed=3 commit=5a3990402cf7e21779b62ad0e1fc51ab235f1a72 assertion=transition 13425: an authorize of 6 moves of the one record r-3 asked the counter's actors 7 times, where an authorize of one move of it asked them 2 (one move alone: bump 2, start 2, stop 2): the turns of a record's actor grow with the moves asked of it

## Two records interleaved, with refusals and repeats: each record's actor asked once a move

The scenario widened from the fix's review: seven moves on two counters, R1 counting and R2 stopped, interleaved (R1
bump, R2 bump, R1 start, R2 stop, R1 bump, R1 stop, R2 bump), two allowed and five refused, bump asked twice of each.
The lines above were recorded on its earlier file and count no more. What `temper-v2 dst an_authorize_asks_a_record_once
--seed 0 --seeds 4` printed at 96878b8258, on the warm pool (temper-v2-warm-11), 29 November 2026. Seeds 0 to 3 all
failed the same way, on the turns assertion, after each of the seven answers matched the answer for that move asked alone
byte for byte: R1's actor was asked 4 times and R2's 3 (the control actor once), where an authorize of one move of R1
asked R1's actor once.

scenario=an_authorize_asks_a_record_once seed=0 commit=96878b825818dac6b155476ae92872482fcc4a36 assertion=transition 24845: an authorize of 7 moves on two records, interleaved, asked r1-0's actor 4 times and r2-0's actor 3 times, where an authorize of one move of r1-0 asked its actor 1 (asks by actor: Counter-r1-0 4, Counter-r2-0 3, control 1; each move alone: r1-0 bump: Counter-r1-0 1, control 1; r1-0 start: Counter-r1-0 1, control 1; r1-0 stop: Counter-r1-0 1, control 1; r2-0 bump: Counter-r2-0 1, control 1; r2-0 stop: Counter-r2-0 1, control 1): the turns of a record's actor grow with the moves asked of it
scenario=an_authorize_asks_a_record_once seed=1 commit=96878b825818dac6b155476ae92872482fcc4a36 assertion=transition 9815: an authorize of 7 moves on two records, interleaved, asked r1-1's actor 4 times and r2-1's actor 3 times, where an authorize of one move of r1-1 asked its actor 1 (asks by actor: Counter-r1-1 4, Counter-r2-1 3, control 1; each move alone: r1-1 bump: Counter-r1-1 1, control 1; r1-1 start: Counter-r1-1 1, control 1; r1-1 stop: Counter-r1-1 1, control 1; r2-1 bump: Counter-r2-1 1, control 1; r2-1 stop: Counter-r2-1 1, control 1): the turns of a record's actor grow with the moves asked of it
scenario=an_authorize_asks_a_record_once seed=2 commit=96878b825818dac6b155476ae92872482fcc4a36 assertion=transition 13272: an authorize of 7 moves on two records, interleaved, asked r1-2's actor 4 times and r2-2's actor 3 times, where an authorize of one move of r1-2 asked its actor 1 (asks by actor: Counter-r1-2 4, Counter-r2-2 3, control 1; each move alone: r1-2 bump: Counter-r1-2 1, control 1; r1-2 start: Counter-r1-2 1, control 1; r1-2 stop: Counter-r1-2 1, control 1; r2-2 bump: Counter-r2-2 1, control 1; r2-2 stop: Counter-r2-2 1, control 1): the turns of a record's actor grow with the moves asked of it
scenario=an_authorize_asks_a_record_once seed=3 commit=96878b825818dac6b155476ae92872482fcc4a36 assertion=transition 18278: an authorize of 7 moves on two records, interleaved, asked r1-3's actor 4 times and r2-3's actor 3 times, where an authorize of one move of r1-3 asked its actor 1 (asks by actor: Counter-r1-3 4, Counter-r2-3 3, control 1; each move alone: r1-3 bump: Counter-r1-3 1, control 1; r1-3 start: Counter-r1-3 1, control 1; r1-3 stop: Counter-r1-3 1, control 1; r2-3 bump: Counter-r2-3 1, control 1; r2-3 stop: Counter-r2-3 1, control 1): the turns of a record's actor grow with the moves asked of it

## Covering S-READ-02, with R1's stop before a bump it would refuse

The lead's ruling: the scenario covers S-READ-02 for its answers, and its turn count stays a guard pending S-READ-11. B
is reordered so a batch decided on its own earlier outcomes answers otherwise than its moves alone: R1 bump, R2 bump, R1
stop, R2 stop, R1 bump, R1 start, R2 bump. The lines above were recorded on its earlier file and count no more. What
`temper-v2 dst an_authorize_asks_a_record_once --seed 0 --seeds 4` printed at f728466bb2, main 20e43ba167 with this
branch, on the warm pool, 29 November 2026. Seeds 0 to 3 all failed the same way, on the turns assertion, after each of
the seven answers matched the answer for that move asked alone byte for byte: R1's actor was asked 4 times and R2's 3
(the control actor once), where an authorize of one move of R1 asked R1's actor once.

scenario=an_authorize_asks_a_record_once seed=0 commit=f728466bb25449c15871f05e6d654ed7d6f97517 assertion=transition 24845: an authorize of 7 moves on two records, interleaved, asked r1-0's actor 4 times and r2-0's actor 3 times, where an authorize of one move of r1-0 asked its actor 1 (asks by actor: Counter-r1-0 4, Counter-r2-0 3, control 1; each move alone: r1-0 bump: Counter-r1-0 1, control 1; r1-0 start: Counter-r1-0 1, control 1; r1-0 stop: Counter-r1-0 1, control 1; r2-0 bump: Counter-r2-0 1, control 1; r2-0 stop: Counter-r2-0 1, control 1): the turns of a record's actor grow with the moves asked of it
scenario=an_authorize_asks_a_record_once seed=1 commit=f728466bb25449c15871f05e6d654ed7d6f97517 assertion=transition 9815: an authorize of 7 moves on two records, interleaved, asked r1-1's actor 4 times and r2-1's actor 3 times, where an authorize of one move of r1-1 asked its actor 1 (asks by actor: Counter-r1-1 4, Counter-r2-1 3, control 1; each move alone: r1-1 bump: Counter-r1-1 1, control 1; r1-1 start: Counter-r1-1 1, control 1; r1-1 stop: Counter-r1-1 1, control 1; r2-1 bump: Counter-r2-1 1, control 1; r2-1 stop: Counter-r2-1 1, control 1): the turns of a record's actor grow with the moves asked of it
scenario=an_authorize_asks_a_record_once seed=2 commit=f728466bb25449c15871f05e6d654ed7d6f97517 assertion=transition 13272: an authorize of 7 moves on two records, interleaved, asked r1-2's actor 4 times and r2-2's actor 3 times, where an authorize of one move of r1-2 asked its actor 1 (asks by actor: Counter-r1-2 4, Counter-r2-2 3, control 1; each move alone: r1-2 bump: Counter-r1-2 1, control 1; r1-2 start: Counter-r1-2 1, control 1; r1-2 stop: Counter-r1-2 1, control 1; r2-2 bump: Counter-r2-2 1, control 1; r2-2 stop: Counter-r2-2 1, control 1): the turns of a record's actor grow with the moves asked of it
scenario=an_authorize_asks_a_record_once seed=3 commit=f728466bb25449c15871f05e6d654ed7d6f97517 assertion=transition 18278: an authorize of 7 moves on two records, interleaved, asked r1-3's actor 4 times and r2-3's actor 3 times, where an authorize of one move of r1-3 asked its actor 1 (asks by actor: Counter-r1-3 4, Counter-r2-3 3, control 1; each move alone: r1-3 bump: Counter-r1-3 1, control 1; r1-3 start: Counter-r1-3 1, control 1; r1-3 stop: Counter-r1-3 1, control 1; r2-3 bump: Counter-r2-3 1, control 1; r2-3 stop: Counter-r2-3 1, control 1): the turns of a record's actor grow with the moves asked of it
