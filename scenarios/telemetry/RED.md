# Red before green: each committed move told once as a typed view

Each line is what `temper-v2 dst moves_are_told_once_as_typed_views --seed N` printed on the red commit (20adaa828e), where no node tells a
committed move as a view yet. Run on box 1jtwjsqz5iffft4ugf5uz (Tensorlake, 16 CPUs), 24 November 2026, seeds 0, 1 and 2.

## Each committed move told once as a typed view (S-DOOR-09)

scenario=moves_are_told_once_as_typed_views seed=0 commit=20adaa828e96677fc09884961f1018f455e6c0aa assertion=transition 41145: no node said a move line: 3 lines said in all, none a typed view of a committed move
scenario=moves_are_told_once_as_typed_views seed=1 commit=20adaa828e96677fc09884961f1018f455e6c0aa assertion=transition 21948: no node said a move line: 2 lines said in all, none a typed view of a committed move
scenario=moves_are_told_once_as_typed_views seed=2 commit=20adaa828e96677fc09884961f1018f455e6c0aa assertion=transition 23736: no node said a move line: 4 lines said in all, none a typed view of a committed move
