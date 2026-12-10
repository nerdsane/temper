# Red before the fix: an actor at its cap runs too soon after each failure

`an_actor_at_its_cap_backs_off_its_timers` (mod.rs) at its real cap, 65,536 pages of 4 KiB, as the tree's own
`temper-v2 dst` printed on the warm pool (16 CPUs), 30 November 2026: 4,136 s, at most 18,807 MB, trace
9d049d89aa56bb4e. The spacing check failed. With the window rule alone this seed passed before the fix, with 14 cap
failures, because a commit ended 13 of its 14 windows early.

Box-only; the before-fix tree never lands. Its tree is 23d9bb4a10db0254545bd5cb51d550efef4389d8: main before the fix
(938801ef71), the red branch's changes, this check, and the two wait fields of the fix's
`temperd_execution::Config` (execution/src/lib.rs:178-184 and 243-244) so the check compiles. Storm seed 0's trace
hash is the same there and at 938801ef71. The commit below was made on the box and never pushed, so it is no ancestor
of the green commit, and the line does not count as a red under AGENTS.md. The fix landed before this was recorded.
The other five reds and what they do not show are in the body of the commit that adds this file.

scenario=an_actor_at_its_cap_backs_off_its_timers seed=3 commit=499fa2829d2a2f7b325fbabfaa0d7bfdab026680 assertion=an actor at its cap of 65536 pages must, for each backoff of 2 s doubling to 300 s, run at most one handler and rebuild at most once, its timers' fires and the node's own asks among them, and delay no other actor: 9 of 9 gaps between cap failures were shorter than the least wait then in force (0 ms in one of 2000 ms). In 354770 ms with 0 asks of a caller: handler runs {Look: 2, Other: 5, Fire: 10}, timer fires 10, cap failures 10, failures under a disk fault 0, rebuilds 10. At the cap, the healthy actor's waits: 34 answered, p50 Some(303) ms, p90 Some(3180) ms, most Some(10279) ms, 4 not answered; with no cap, the healthy actor's waits: 96 answered, p50 Some(982) ms, p90 Some(6309) ms, most Some(65000) ms, 21 not answered

The slot case, `an_actor_at_its_cap_gives_a_slot_no_one_comes_for_to_its_timer`, at seed 0 (job30,
v2-actor-db-cap-20261201T005630Z-99001):
matches the control, blocked by a separate filed bug (t-v2-at-cap-start-after-stop).

## What the spacing check does not see

- It is a lower bound: the kernel can lengthen a wait (`again()`, cap.rs:122 at dfd1de822e), which is not modelled.
- It can be too strict. At a fenced unload, or a `lost_all` after an unload, the kernel drops its mark. The check heard
  `Unloaded`, so it keeps the wait.
- It can start again sooner than the kernel. After storage failed and a restore took the actor back to an earlier
  commit, a commit whose seq is not past the mark's is no write to the kernel and only lowers the mark's seq
  (cap.rs:147-148), but it is a write here: no event the check reads carries a seq. This matters only for a cap failure
  at least the longest wait after that commit, but less than that after the first write the kernel counts, if any.

## The small-cap forms at tree A, before the fix

The eight cases under `Caps::Small` (4 MiB, 1,024 pages), seeds 0-3, at tree A, 9d5d0e788853d717f7eea672494cbc0f916bf377
(job v2-actor-db-cap-20261201T210234Z-45637, warm-11, `finished exit=0`): R (d57bb25ecc, main 938801ef71 before the
fix) merged with the small-cap profile 5612f48dda, each conflict resolved as main's own merge ce767efa23 resolved it,
and execution, storage, runtime and messaging unchanged from R. Box-only: never pushed to main, never a landing parent.
Its record (tree-A.txt) is in the v2-actor-db-cap evidence. A red here counts only where it fails for the reason its
full-size red does: the same assertion and message, the cap's pages aside. Since then the scenario file gained only the
`Effects` type alias and the set-up pages in its "nothing tested" messages, and is the same at A (8ab611afba).

| case | seed | trace | outcome |
|---|---|---|---|
| asker | 0 | 27468511545fa6ea | red: 1 of 3 backoffs held more than one handler run or one rebuild |
| asker | 1 | 744cf34be973da97 | red: 1 of 11 backoffs held more than one handler run or one rebuild |
| asker | 2 | 78aed6c088daa4f5 | red: 2 of 4 backoffs held more than one handler run or one rebuild |
| asker | 3 | 74121fdf49c04e73 | red: 1 of 4 backoffs held more than one handler run or one rebuild |
| own | 0 | d12a15b512dde68b | red: 1 of 1 backoffs held more than one handler run or one rebuild |
| own | 1 | e33e159393a7ee40 | red: 1 of 2 backoffs held more than one handler run or one rebuild |
| own | 2 | c3b0a37ea2706ac5 | nothing tested: no run failed at the cap |
| own | 3 | 91351445c6471a41 | red: 1 of 1 backoffs held more than one handler run or one rebuild |
| timers | 0 | 4b207015f2892d64 | nothing tested: top-12 never came, so the actor never came to its cap |
| timers | 1 | a6ab8e1b4b0854f1 | nothing tested: no run failed at the cap |
| timers | 2 | 4833adc5218581e4 | red: 9 of 9 gaps between cap failures were shorter than the least wait then in force |
| timers | 3 | 47a34a78b95fb27f | passed |
| leaves_a_trace (the guard) | 0 | 978a62419b83db08 | nothing tested: no answer of pager came with a backoff at the cap open |
| leaves_a_trace (the guard) | 1 | 4dc1ad7dd5741536 | nothing tested: no answer of pager came with a backoff at the cap open |
| leaves_a_trace (the guard) | 2 | c35269387f77728a | nothing tested: no answer of pager came with a backoff at the cap open |
| leaves_a_trace (the guard) | 3 | 3088bea058c1142e | passed |
| (a) Delete | 0 | bba7a72db0e61f00 | red: 2 of 2 gaps between cap failures were shorter than the least wait then in force |
| (a) Delete | 1 | 64587b3ecad6b749 | red: 2 of 2 gaps between cap failures were shorter than the least wait then in force |
| (a) Delete | 2 | 5ab5da91cb1e8d50 | red: 1 of 1 gaps between cap failures were shorter than the least wait then in force |
| (a) Delete | 3 | b16a82a662da1301 | red: 9 of 9 gaps between cap failures were shorter than the least wait then in force |
| (b) ReadsAndTimers | 0 | 5f6d227cf3f0be99 | red: 7 of 8 gaps between cap failures were shorter than the least wait then in force |
| (b) ReadsAndTimers | 1 | cfbfa0bd8cd2c7b7 | red: 8 of 8 gaps between cap failures were shorter than the least wait then in force |
| (b) ReadsAndTimers | 2 | e6ea853dfe0fe586 | red: 7 of 8 gaps between cap failures were shorter than the least wait then in force |
| (b) ReadsAndTimers | 3 | d95e8b67fc596d0c | red: 6 of 7 gaps between cap failures were shorter than the least wait then in force |
| (c) Reads | 0 | fa52ea2bdbba3b4b | red: 15 of 22 backoffs held more than one handler run or one rebuild |
| (c) Reads | 1 | 3c7bee9a59e26666 | red: 19 of 25 backoffs held more than one handler run or one rebuild |
| (c) Reads | 2 | b5d7027403bab4c3 | red: 5 of 6 backoffs held more than one handler run or one rebuild |
| (c) Reads | 3 | 9f4b677fccdb27ee | red: 14 of 22 backoffs held more than one handler run or one rebuild |
| (d) Gone | 0 | bba7a72db0e61f00 | red: 2 of 2 gaps between cap failures were shorter than the least wait then in force |
| (d) Gone | 1 | 64587b3ecad6b749 | red: 2 of 2 gaps between cap failures were shorter than the least wait then in force |
| (d) Gone | 2 | 5ab5da91cb1e8d50 | red: 1 of 1 gaps between cap failures were shorter than the least wait then in force |
| (d) Gone | 3 | b16a82a662da1301 | red: 9 of 9 gaps between cap failures were shorter than the least wait then in force |

Red at A for the full-size reason: asker, (a), (b), (c) and (d) on all four seeds; own on 0, 1 and 3; timers on 2.
leaves_a_trace is the guard and is red nowhere, at either size. At the fix (f4a842b771, job
v2-actor-db-cap-20261201T210256Z-73942) asker and (c) pass on all four seeds; the other cases test nothing on most
seeds there, which the DST keeper has (v2-gack-seed100).
