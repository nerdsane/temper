# Red before green: a node's file table

Each line is what `temper-v2 dst` printed on the red commit, while a node kept up to 10,000 actors loaded whatever
files its process may open (temperd's `Config::of_a_node`). Run on W-kernel-a's build sandbox (Tensorlake
`v2-kernel-build`, 16 CPUs), 21 November 2026. Seeds 1 to 5 failed the same way there, each with 144 opens refused.

## A node holds more records than its open files (S-CLUSTER-06)

scenario=a_node_holds_more_records_than_its_open_files seed=0 commit=b389b0aec31b57c269e08f13b2a59bc0dff778b9 assertion=transition 4232: the nodes' disks refused 144 opens for a full file table of 112: a node held more actors loaded than its files allow (18 on one at the end)
scenario=a_node_holds_more_records_than_its_open_files seed=0 commit=36220b14bf060acec51a41133179fcf0df25eda6 assertion=transition 2089: 32 of the 48 records' first moves committed in 6 sends, under a file table of 112

## A file brought in keeps its times and bytes by one move (S-READ-08, task t-v2-blobs U1)

What `temper-v2 dst` printed on the red commit, on warm-pool job v2-hire-roles-1796174894-5079, 2 December 2026: a doc
with two moves that take stored bytes has no upload route, so an import cannot bring its file in by one move.

scenario=a_file_brought_in_keeps_its_times_and_bytes_by_one_move seed=0 commit=982f54aa3ff551b95e391079f46cde9dd6bf2f28 assertion=transition 14600: under the faults, the bring-in of i-0-0 (PUT /apps/64d4b0eb7c3da6f4df2b4ee6c47e43cf/tdata/Doc('i-0-0')/$value naming bring_in, with its times) was answered 404 {"code":"no_upload_route"}
scenario=a_file_brought_in_keeps_its_times_and_bytes_by_one_move seed=1 commit=982f54aa3ff551b95e391079f46cde9dd6bf2f28 assertion=transition 9036: under the faults, the bring-in of i-1-0 (PUT /apps/64d4b0eb7c3da6f4df2b4ee6c47e43cf/tdata/Doc('i-1-0')/$value naming bring_in, with its times) was answered 404 {"code":"no_upload_route"}
scenario=a_file_brought_in_keeps_its_times_and_bytes_by_one_move seed=2 commit=982f54aa3ff551b95e391079f46cde9dd6bf2f28 assertion=transition 12817: under the faults, the bring-in of i-2-0 (PUT /apps/64d4b0eb7c3da6f4df2b4ee6c47e43cf/tdata/Doc('i-2-0')/$value naming bring_in, with its times) was answered 404 {"code":"no_upload_route"}

## An unnamed upload skips Sources::Imported moves (S-READ-08, task t-v2-unnamed-upload-skips-imported)

What `temper-v2 dst` printed on the red commit, on warm-pool job v2-wave2-1796223569-44308, 2 December 2026: on a doc
with both `attach` (FirstMove) and `bring_in` (Sources::Imported) taking stored bytes, an unnamed upload was refused
with `400 upload_action_unnamed`.

scenario=an_unnamed_upload_skips_import seed=0 commit=28b1ae1368529cf38ed24c5f072b05dfff6d19f4 assertion=transition 15465: under the faults, the unnamed upload of u-0-0 (PUT /apps/64d4b0eb7c3da6f4df2b4ee6c47e43cf/tdata/Doc('u-0-0')/$value) was answered 400 {"code":"upload_action_unnamed","names":"attach, bring_in"}
scenario=an_unnamed_upload_skips_import seed=1 commit=28b1ae1368529cf38ed24c5f072b05dfff6d19f4 assertion=transition 9036: under the faults, the unnamed upload of u-1-0 (PUT /apps/64d4b0eb7c3da6f4df2b4ee6c47e43cf/tdata/Doc('u-1-0')/$value) was answered 400 {"code":"upload_action_unnamed","names":"attach, bring_in"}
scenario=an_unnamed_upload_skips_import seed=2 commit=28b1ae1368529cf38ed24c5f072b05dfff6d19f4 assertion=transition 12817: under the faults, the unnamed upload of u-2-0 (PUT /apps/64d4b0eb7c3da6f4df2b4ee6c47e43cf/tdata/Doc('u-2-0')/$value) was answered 400 {"code":"upload_action_unnamed","names":"attach, bring_in"}

## A large file streams past REQUEST_BODY (S-READ-08, task t-v2-blob-upload-streams)

What `temper-v2 dst` printed on the red commit, on warm-pool job v2-blob-upload-streams-1796256610-84068, 2 December 2026:
a 192 KiB `PUT /$value` upload under `Caps::Small` (`REQUEST_BODY = 64 KiB`, `BLOB_SIZE_CEILING = 2 MiB` at that commit) was refused
with `400 body_past_its_limit` because `Api::begin` enforced `REQUEST_BODY` on `PUT /$value` uploads.

scenario=a_large_file_streams_past_request_body seed=0 commit=0acbc4920ddaeec18554aad9f08f249fb977b264 assertion=transition 13893: under the faults, the 196608 B upload of sd-0-0 (PUT /apps/64d4b0eb7c3da6f4df2b4ee6c47e43cf/tdata/Doc('sd-0-0')/$value) was answered 400 {"code":"body_past_its_limit","refused_by":{"kind":"limit","resource":"a request's body","unit":"bytes","most":65536,"set_by":{"kind":"attack","words":"a body sent long so that reading it holds a node's memory"}},"would_pass":{"kind":"within_the_limit"},"how_to_ask":{"kind":"no_decision_helps"},"words":"Refused by the limit on a request's body, at most 65536 bytes, against a body sent long so that reading it holds a node's memory; the same request within that limit would pass. No decision would change this."}
scenario=a_large_file_streams_past_request_body seed=1 commit=0acbc4920ddaeec18554aad9f08f249fb977b264 assertion=transition 8983: under the faults, the 196608 B upload of sd-1-0 (PUT /apps/64d4b0eb7c3da6f4df2b4ee6c47e43cf/tdata/Doc('sd-1-0')/$value) was answered 400 {"code":"body_past_its_limit","refused_by":{"kind":"limit","resource":"a request's body","unit":"bytes","most":65536,"set_by":{"kind":"attack","words":"a body sent long so that reading it holds a node's memory"}},"would_pass":{"kind":"within_the_limit"},"how_to_ask":{"kind":"no_decision_helps"},"words":"Refused by the limit on a request's body, at most 65536 bytes, against a body sent long so that reading it holds a node's memory; the same request within that limit would pass. No decision would change this."}
scenario=a_large_file_streams_past_request_body seed=2 commit=0acbc4920ddaeec18554aad9f08f249fb977b264 assertion=transition 12748: under the faults, the 196608 B upload of sd-2-0 (PUT /apps/64d4b0eb7c3da6f4df2b4ee6c47e43cf/tdata/Doc('sd-2-0')/$value) was answered 400 {"code":"body_past_its_limit","refused_by":{"kind":"limit","resource":"a request's body","unit":"bytes","most":65536,"set_by":{"kind":"attack","words":"a body sent long so that reading it holds a node's memory"}},"would_pass":{"kind":"within_the_limit"},"how_to_ask":{"kind":"no_decision_helps"},"words":"Refused by the limit on a request's body, at most 65536 bytes, against a body sent long so that reading it holds a node's memory; the same request within that limit would pass. No decision would change this."}
