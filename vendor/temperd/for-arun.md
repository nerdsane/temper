# Notes for Arun (direct `vendor/temperd` patches, W-temperd-direct)

## `crates/testing/tests/release_storm.rs`: widen `SEEDS` to 600 and sync `NEVER_TAKEN`

- **Cause:** Commit `989a29026d7f` (3-way merge of upstream `cd0735c8f7` on 9 Nov 2026) imported upstream's `NEVER_TAKEN` list verbatim, even though on v2's vendored tree seeds `0..200` already took `"messaging: a wake found its actor's record naming another node"` (1/200) and `"messaging: pick chose this node"` (1/200) and did not hit `"messaging: refusal names this node"` (0/200; parent `0bc8bf02139e` passed with that probe listed). None of the three probe sites changed (`MovedHere` and `PickedThisNode` since `ba20753fc2`, `WakeMoved` since `c1ef5e45b9`).
- **Patch:** Raised `SEEDS` from `200` to `600` (~30 s) so `release_storm` reaches `"messaging: refusal names this node"` three times (seeds `451`, `569`, `586`) without weakening coverage, and removed the 7 probes taken across `0..600` from `NEVER_TAKEN` (34 -> 27). Nothing needed upstream unless upstream wants the wider seed window too.
