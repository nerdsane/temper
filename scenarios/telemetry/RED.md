# Red before green: each committed move told once as a typed view

Each line is what `temper-v2 dst moves_are_told_once_as_typed_views --seed N` printed on the red commit (20adaa828e), where no node tells a
committed move as a view yet. Run on box 1jtwjsqz5iffft4ugf5uz (Tensorlake, 16 CPUs), 24 November 2026, seeds 0, 1 and 2.

## Each committed move told once as a typed view (S-DOOR-09)

scenario=moves_are_told_once_as_typed_views seed=0 commit=20adaa828e96677fc09884961f1018f455e6c0aa assertion=transition 41145: no node said a move line: 3 lines said in all, none a typed view of a committed move
scenario=moves_are_told_once_as_typed_views seed=1 commit=20adaa828e96677fc09884961f1018f455e6c0aa assertion=transition 21948: no node said a move line: 2 lines said in all, none a typed view of a committed move
scenario=moves_are_told_once_as_typed_views seed=2 commit=20adaa828e96677fc09884961f1018f455e6c0aa assertion=transition 23736: no node said a move line: 4 lines said in all, none a typed view of a committed move

## 44-secret-type's findings at release 2 (task t-v2-release-2, 29 November 2026)

No seed is red here. This row is a check's red, which the hub accepted (Forum a Forum post) until
v2-observability's 44 cleanup lands. At main the check didn't build and printed 3 lines. At release 2
(78ffd105e5) it builds and prints 77, each naming a telemetry or log-writer path that main already holds
(gate-speed's wide gate, answers c4 against the base's bc4-1).

44-secret-type: main's 77 telemetry/log-writer findings, unseen at main because the check didn't build; fixed by v2-observability's 44 cleanup

## 49-one-timer-kind's lines at release 2 (task t-v2-release-2, 29 November 2026)

No seed is red here. This row is a check's red, which the hub accepted (Forum a Forum post). The check's list
of allowed seam calls has been out of date at main since 964f8b601e. At 20e43ba167 it prints 10 lines (gate-speed's
wide gate, the base's bc6-1). At release 2 (5009830933, job v2-actor-db-cap-20261129T210158Z-18238) it prints 7, each
one, apart from its line number, a line main prints.

49-one-timer-kind: main's list out of date since 964f8b601e (seam_row); release 2 prints 7 of main's own 10 lines, none new (a Forum post)
