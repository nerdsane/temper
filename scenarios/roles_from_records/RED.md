# Red before green: a role a record gives follows that record

What `temper-v2 dst a_role_follows_its_record --seed 0 --seeds 4` printed at e6e0e1c199, on the warm pool
(temper-v2-warm-1, job v2-roles-from-records-1796102978-56985), 1 December 2026. Seeds 0 to 3 all failed the same way:
the owner's add of a Founder record naming the second person committed, and its give of the role founder never ended
by its applied path, the record staying in its giving place. A committed `Planned::Grant` follow-on was delivered by
nothing (docs/NOT-WIRED.md's row), so the control actor never heard the give and the record never heard an outcome
(S-WORK-09).

## A Founder record's give of its role never ends (S-WORK-09, S-POLICY-03)

scenario=a_role_follows_its_record seed=0 commit=e6e0e1c199881582765e022cc4f55e6fa1b3fb13 assertion=transition 28631: the give of the role founder its add asked never ended applied: the Founder record was read as 200 {"actor":"teaca29d548843eae4646f3be4859ff31-a64d4b0eb7c3da6f4df2b4ee6c47e43cf-Founder-second-person","position":0,"chain_head":"720d941a393650f77e02d367d25f972f02c0eda8b674313ab942a662d263c92a","bundle":"7be1a3d5f28dc5ea0171e231d451f718eef1934aa0dcde4cd1ea7811868c4525","fields":{"created":318697,"holder":"ef99b8f92b1a1864282a3a7d1b94a2e051620bd91b5309fbc21b8110a520ea68","phase":"Giving","updated":318697}} after the faults stopped and 8 windows, where it should stand Holding
scenario=a_role_follows_its_record seed=1 commit=e6e0e1c199881582765e022cc4f55e6fa1b3fb13 assertion=transition 17702: the give of the role founder its add asked never ended applied: the Founder record was read as 200 {"actor":"teaca29d548843eae4646f3be4859ff31-a64d4b0eb7c3da6f4df2b4ee6c47e43cf-Founder-second-person","position":0,"chain_head":"95204894b51de6eefc4afecde889548855c058c5fe4e35d3149fb6490e0d4a2c","bundle":"7be1a3d5f28dc5ea0171e231d451f718eef1934aa0dcde4cd1ea7811868c4525","fields":{"created":477022,"holder":"6781de2ebccdf53fdb153bf2f60e12b0ade9cf3ac3f4b51303349f868a4e5657","phase":"Giving","updated":477022}} after the faults stopped and 8 windows, where it should stand Holding
scenario=a_role_follows_its_record seed=2 commit=e6e0e1c199881582765e022cc4f55e6fa1b3fb13 assertion=transition 22419: the give of the role founder its add asked never ended applied: the Founder record was read as 200 {"actor":"teaca29d548843eae4646f3be4859ff31-a64d4b0eb7c3da6f4df2b4ee6c47e43cf-Founder-second-person","position":0,"chain_head":"87e6c93a6ebe290a79d2ddf1ecd94ddb88aaa3b07dc515ada32945b419a0e491","bundle":"7be1a3d5f28dc5ea0171e231d451f718eef1934aa0dcde4cd1ea7811868c4525","fields":{"created":753012,"holder":"bb8f1d63eec538c4e972886ab1796b8c2dca44605b24ad0a5d2449a1fc46549f","phase":"Giving","updated":753012}} after the faults stopped and 8 windows, where it should stand Holding
scenario=a_role_follows_its_record seed=3 commit=e6e0e1c199881582765e022cc4f55e6fa1b3fb13 assertion=transition 18259: the give of the role founder its add asked never ended applied: the Founder record was read as 200 {"actor":"teaca29d548843eae4646f3be4859ff31-a64d4b0eb7c3da6f4df2b4ee6c47e43cf-Founder-second-person","position":0,"chain_head":"8ffee6fb69aa1a530687ef493b2fe36f5edae41a1513f0d54772413ec49063b0","bundle":"7be1a3d5f28dc5ea0171e231d451f718eef1934aa0dcde4cd1ea7811868c4525","fields":{"created":156977,"holder":"b150927942ddc3027113a192d11992ad6b8e9662d6f1c0a8ce5857d2fea2038f","phase":"Giving","updated":156977}} after the faults stopped and 8 windows, where it should stand Holding

## A crash between the Founder move's commit and the grant's delivery (condition a)

The lead's condition (a), a Forum post: at least one seed must put a node crash between the Founder move's
commit and the grant reaching the control actor, with the role still converging. On the green merged with main
(21caf914ed, warm pool, 1 December 2026), each seed's faults (`temper-scenarios --faults a_role_follows_its_record
--seed <n>`) and steps (`--steps ... 0 100000000`) were read for the first ask to the Founder record (the owner's add)
and every crash of the node holding that record until it next loads elsewhere. All 12 seeds pass `--seeds 12 --twice`
at that SHA.

- Seed 0: the add reaches the record on node 5 at transition 17471; node 5 dies inside a work job at 17610
  (`CrashInWork(5, ..)`); the record loads on node 2 at 17773, node 2 crashes at 17827, it loads on node 4 at 18555,
  and the give ends applied, the role then read as the record says.
- Seed 8: the add reaches the record on node 1 at 19472; node 1 dies inside a work job at 19628, and crashes again at
  20920, 21476 and 21539 before the record loads on it again at 23576; the give ends applied.
- Seed 4: the add reaches the record on node 1 at 11992; node 1 dies inside a work job at 13583, and the record's next
  holders crash at 14442, 15372 and 16216; the give ends applied.

What the trace does not name is which work job each `CrashInWork` hit, so it shows the record's node dying with work
outstanding after the commit, and the delivery resumed from the log on the next holder, not that the job was this
follow-on's.

## Plants caught (v2-roles-plant, a Forum post)

Each plant is one commit off the green d409b4d391, written by v2-roles-plant (not this check's author), never pushed. Its
job built clean and ran `temper-v2 dst a_role_follows_its_record --seed 0 --seeds 3 --twice` (and this file's seed 3) on the warm pool, 1 December
2026. Every seed failed by the scenario's own assertion.

Plant 1, f5bff06b86: delivery drops `Planned::Grant` from the work it carries out (crates/temper-kernel/src/commit/delivery.rs,
`is_work` loses `| Planned::Grant { .. }`). Job v2-roles-from-records-20261201T064856Z-36709 (temper-v2-warm-4, box job v2-roles-from-records-1796107825-37915).
Caught at the give's end: the record stays in its giving place.

scenario=a_role_follows_its_record seed=0 commit=f5bff06b869cb84b92325658f2d75bc356764065 assertion=transition 28631: the give of the role founder its add asked never ended applied: the Founder record was read as 200 {"actor":"teaca29d548843eae4646f3be4859ff31-a64d4b0eb7c3da6f4df2b4ee6c47e43cf-Found
scenario=a_role_follows_its_record seed=1 commit=f5bff06b869cb84b92325658f2d75bc356764065 assertion=transition 17702: the give of the role founder its add asked never ended applied: the Founder record was read as 200 {"actor":"teaca29d548843eae4646f3be4859ff31-a64d4b0eb7c3da6f4df2b4ee6c47e43cf-Found
scenario=a_role_follows_its_record seed=2 commit=f5bff06b869cb84b92325658f2d75bc356764065 assertion=transition 22419: the give of the role founder its add asked never ended applied: the Founder record was read as 200 {"actor":"teaca29d548843eae4646f3be4859ff31-a64d4b0eb7c3da6f4df2b4ee6c47e43cf-Found
scenario=a_role_follows_its_record seed=3 commit=f5bff06b869cb84b92325658f2d75bc356764065 assertion=transition 18259: the give of the role founder its add asked never ended applied: the Founder record was read as 200 {"actor":"teaca29d548843eae4646f3be4859ff31-a64d4b0eb7c3da6f4df2b4ee6c47e43cf-Found

Plant 2, 711d6a43d4: the control actor answers a grant's copy Applied without appending the grant
(crates/temper-kernel/src/control.rs, `Control::receive_grant`'s `Ok(row)` arm commits no `Fact::Grant`). Job v2-roles-from-records-20261201T064858Z-37909
(temper-v2-warm-10, box job v2-roles-from-records-1796108144-38251). The record reaches Holding, since the answer is
Applied; what catches it is the role read: the second person is refused the owner's paper.

scenario=a_role_follows_its_record seed=0 commit=711d6a43d4a22c7f11dec697dd5a3432a3440b93 assertion=transition 31878: the second person's read of the owner's paper, once their Founder record holds, was told 403 {"code":"not_allowed","refused_by":{"kind":"no_statement"},"would_pass":{"kind":"callers"
scenario=a_role_follows_its_record seed=1 commit=711d6a43d4a22c7f11dec697dd5a3432a3440b93 assertion=transition 24737: the second person's read of the owner's paper, once their Founder record holds, was told 403 {"code":"not_allowed","refused_by":{"kind":"no_statement"},"would_pass":{"kind":"callers"
scenario=a_role_follows_its_record seed=2 commit=711d6a43d4a22c7f11dec697dd5a3432a3440b93 assertion=transition 22303: the second person's read of the owner's paper, once their Founder record holds, was told 403 {"code":"not_allowed","refused_by":{"kind":"no_statement"},"would_pass":{"kind":"callers"
scenario=a_role_follows_its_record seed=3 commit=711d6a43d4a22c7f11dec697dd5a3432a3440b93 assertion=transition 19349: the second person's read of the owner's paper, once their Founder record holds, was told 403 {"code":"not_allowed","refused_by":{"kind":"no_statement"},"would_pass":{"kind":"callers"
