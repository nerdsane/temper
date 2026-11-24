# Red before green: a clock wait ends when it is due

Each line is what `temper-v2 dst a_clock_wait_ends_when_it_is_due --seed 0 --seeds 16` printed on the red commit,
whose simulator clamped an ordinary Advance to the next timer only, so it went past a node's other clock waits. Run on
box pwiautkl6pjhh6a1a4u3m (Tensorlake, 16 CPUs), 24 November 2026. Every seed went red: fifteen on a program's sleep
in its start, seed 11 on a held request's deadline.

## A clock wait ends when it is due (C-09)

scenario=a_clock_wait_ends_when_it_is_due seed=0 commit=2e8ac937583db4c0b1b58fa0621d3f549019d290 assertion=transition 79011: an ordinary move of the clock went 305 ms at transition 6606, past node 4's Program wait, due in 96 ms
scenario=a_clock_wait_ends_when_it_is_due seed=1 commit=2e8ac937583db4c0b1b58fa0621d3f549019d290 assertion=transition 51780: an ordinary move of the clock went 361 ms at transition 8626, past node 4's Program wait, due in 318 ms
scenario=a_clock_wait_ends_when_it_is_due seed=2 commit=2e8ac937583db4c0b1b58fa0621d3f549019d290 assertion=transition 42350: an ordinary move of the clock went 949 ms at transition 7905, past node 3's Program wait, due in 75 ms
scenario=a_clock_wait_ends_when_it_is_due seed=3 commit=2e8ac937583db4c0b1b58fa0621d3f549019d290 assertion=transition 48240: an ordinary move of the clock went 325 ms at transition 5741, past node 1's Program wait, due in 279 ms
scenario=a_clock_wait_ends_when_it_is_due seed=4 commit=2e8ac937583db4c0b1b58fa0621d3f549019d290 assertion=transition 129626: an ordinary move of the clock went 70 ms at transition 19979, past node 2's Program wait, due in 41 ms
scenario=a_clock_wait_ends_when_it_is_due seed=5 commit=2e8ac937583db4c0b1b58fa0621d3f549019d290 assertion=transition 49281: an ordinary move of the clock went 433 ms at transition 3826, past node 3's Program wait, due in 251 ms
scenario=a_clock_wait_ends_when_it_is_due seed=6 commit=2e8ac937583db4c0b1b58fa0621d3f549019d290 assertion=transition 36997: an ordinary move of the clock went 203 ms at transition 7597, past node 2's Program wait, due in 112 ms
scenario=a_clock_wait_ends_when_it_is_due seed=7 commit=2e8ac937583db4c0b1b58fa0621d3f549019d290 assertion=transition 37830: an ordinary move of the clock went 197 ms at transition 6693, past node 2's Program wait, due in 52 ms
scenario=a_clock_wait_ends_when_it_is_due seed=8 commit=2e8ac937583db4c0b1b58fa0621d3f549019d290 assertion=transition 201239: an ordinary move of the clock went 127 ms at transition 12284, past node 1's Program wait, due in 71 ms
scenario=a_clock_wait_ends_when_it_is_due seed=9 commit=2e8ac937583db4c0b1b58fa0621d3f549019d290 assertion=transition 87514: an ordinary move of the clock went 61 ms at transition 4005, past node 2's Program wait, due in 13 ms
scenario=a_clock_wait_ends_when_it_is_due seed=10 commit=2e8ac937583db4c0b1b58fa0621d3f549019d290 assertion=transition 108292: an ordinary move of the clock went 99 ms at transition 11679, past node 2's Program wait, due in 35 ms
scenario=a_clock_wait_ends_when_it_is_due seed=11 commit=2e8ac937583db4c0b1b58fa0621d3f549019d290 assertion=transition 66963: an ordinary move of the clock went 110 ms at transition 4139, past node 1's Held wait, due in 3 ms
scenario=a_clock_wait_ends_when_it_is_due seed=12 commit=2e8ac937583db4c0b1b58fa0621d3f549019d290 assertion=transition 95182: an ordinary move of the clock went 99 ms at transition 17520, past node 4's Program wait, due in 49 ms
scenario=a_clock_wait_ends_when_it_is_due seed=13 commit=2e8ac937583db4c0b1b58fa0621d3f549019d290 assertion=transition 40070: an ordinary move of the clock went 468 ms at transition 4995, past node 2's Program wait, due in 187 ms
scenario=a_clock_wait_ends_when_it_is_due seed=14 commit=2e8ac937583db4c0b1b58fa0621d3f549019d290 assertion=transition 29959: an ordinary move of the clock went 457 ms at transition 6056, past node 3's Program wait, due in 99 ms
scenario=a_clock_wait_ends_when_it_is_due seed=15 commit=2e8ac937583db4c0b1b58fa0621d3f549019d290 assertion=transition 74414: an ordinary move of the clock went 46 ms at transition 9679, past node 4's Program wait, due in 35 ms

## A step on the wire is a clock wait (C-09)

Each line is what the same command printed at cb97b8dc35, whose simulator noted a step of the outside world on the
wire as a clock wait due a turn from now (`WaitKind::Wire`) but did not yet stop an Advance at it. Run on box
zow2g5zbh2gu9otyoqzr6 (Tensorlake, 16 CPUs), 24 November 2026. Every seed went red, each on an ordinary move of 66 to
340 ms past the run's Wire wait. At 2e8018a800 and at 0221c31d81 all sixteen pass.

scenario=a_clock_wait_ends_when_it_is_due seed=0 commit=cb97b8dc356b218dc2f312cfc445d92ead5c4816 assertion=transition 85466: an ordinary move of the clock went 148 ms at transition 385, past node 0's Wire wait, due in 1 ms
scenario=a_clock_wait_ends_when_it_is_due seed=1 commit=cb97b8dc356b218dc2f312cfc445d92ead5c4816 assertion=transition 53200: an ordinary move of the clock went 142 ms at transition 276, past node 0's Wire wait, due in 1 ms
scenario=a_clock_wait_ends_when_it_is_due seed=2 commit=cb97b8dc356b218dc2f312cfc445d92ead5c4816 assertion=transition 43136: an ordinary move of the clock went 74 ms at transition 209, past node 0's Wire wait, due in 1 ms
scenario=a_clock_wait_ends_when_it_is_due seed=3 commit=cb97b8dc356b218dc2f312cfc445d92ead5c4816 assertion=transition 44990: an ordinary move of the clock went 304 ms at transition 212, past node 0's Wire wait, due in 1 ms
scenario=a_clock_wait_ends_when_it_is_due seed=4 commit=cb97b8dc356b218dc2f312cfc445d92ead5c4816 assertion=transition 131459: an ordinary move of the clock went 316 ms at transition 551, past node 0's Wire wait, due in 1 ms
scenario=a_clock_wait_ends_when_it_is_due seed=5 commit=cb97b8dc356b218dc2f312cfc445d92ead5c4816 assertion=transition 48383: an ordinary move of the clock went 234 ms at transition 287, past node 0's Wire wait, due in 1 ms
scenario=a_clock_wait_ends_when_it_is_due seed=6 commit=cb97b8dc356b218dc2f312cfc445d92ead5c4816 assertion=transition 44163: an ordinary move of the clock went 105 ms at transition 204, past node 0's Wire wait, due in 1 ms
scenario=a_clock_wait_ends_when_it_is_due seed=7 commit=cb97b8dc356b218dc2f312cfc445d92ead5c4816 assertion=transition 41985: an ordinary move of the clock went 236 ms at transition 276, past node 0's Wire wait, due in 1 ms
scenario=a_clock_wait_ends_when_it_is_due seed=8 commit=cb97b8dc356b218dc2f312cfc445d92ead5c4816 assertion=transition 163149: an ordinary move of the clock went 293 ms at transition 223, past node 0's Wire wait, due in 1 ms
scenario=a_clock_wait_ends_when_it_is_due seed=9 commit=cb97b8dc356b218dc2f312cfc445d92ead5c4816 assertion=transition 73761: an ordinary move of the clock went 66 ms at transition 240, past node 0's Wire wait, due in 1 ms
scenario=a_clock_wait_ends_when_it_is_due seed=10 commit=cb97b8dc356b218dc2f312cfc445d92ead5c4816 assertion=transition 125728: an ordinary move of the clock went 179 ms at transition 211, past node 0's Wire wait, due in 1 ms
scenario=a_clock_wait_ends_when_it_is_due seed=11 commit=cb97b8dc356b218dc2f312cfc445d92ead5c4816 assertion=transition 78009: an ordinary move of the clock went 340 ms at transition 218, past node 0's Wire wait, due in 1 ms
scenario=a_clock_wait_ends_when_it_is_due seed=12 commit=cb97b8dc356b218dc2f312cfc445d92ead5c4816 assertion=transition 88026: an ordinary move of the clock went 267 ms at transition 417, past node 0's Wire wait, due in 1 ms
scenario=a_clock_wait_ends_when_it_is_due seed=13 commit=cb97b8dc356b218dc2f312cfc445d92ead5c4816 assertion=transition 38871: an ordinary move of the clock went 123 ms at transition 212, past node 0's Wire wait, due in 1 ms
scenario=a_clock_wait_ends_when_it_is_due seed=14 commit=cb97b8dc356b218dc2f312cfc445d92ead5c4816 assertion=transition 29194: an ordinary move of the clock went 192 ms at transition 204, past node 0's Wire wait, due in 1 ms
scenario=a_clock_wait_ends_when_it_is_due seed=15 commit=cb97b8dc356b218dc2f312cfc445d92ead5c4816 assertion=transition 69210: an ordinary move of the clock went 70 ms at transition 260, past node 0's Wire wait, due in 1 ms
