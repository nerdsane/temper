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
