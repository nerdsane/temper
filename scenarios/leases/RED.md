# Red before green: a node left alone keeps its lease

Each line is what `temper-v2 dst a_node_left_alone_keeps_its_lease --seed 0 --seeds 16` printed on the red commit (92431ec497 at first; again at da93864838, the same simulator with the scenario code main holds since d7d399be26),
whose simulator let an ordinary Advance move the clock past a due timer. Run on box vagq3ms3godkylbznd881, and again on 642tg4naqbjf3blywikrx, (Tensorlake,
16 CPUs), 24 November 2026. Only seeds that drew a 3 s lease can go red there; seeds 8 and 10 did, and the other 14 passed.

## A node left alone keeps its lease (C-09)

scenario=a_node_left_alone_keeps_its_lease seed=8 commit=da9386483830c65e7e95cab6ef893421354a1ca6 assertion=transition 2970: node 2's runtime stopped at 242476 ms with no fault drawn, on a 3000 ms lease: lease expired
scenario=a_node_left_alone_keeps_its_lease seed=10 commit=da9386483830c65e7e95cab6ef893421354a1ca6 assertion=transition 7187: node 2's runtime stopped at 591834 ms with no fault drawn, on a 3000 ms lease: lease expired
