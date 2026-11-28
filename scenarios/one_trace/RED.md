# Red before green: a chain is one trace, and a wake is told by the ask it began in

What `temper-v2 dst a_chain_is_one_trace --seed 0 --seeds 4` printed at fb5d4ee100, the red commit of v2-host/wake-once
(the refused read held to its own record ask, which pays no listing, and each owner.claim held inside the ask it began
in, B-06), on the warm pool (temper-v2-warm, 16 CPUs), 28 November 2026. Seeds 0 to 3 failed. At the head it passes on
seeds 0 to 199, and S-OBSERVE-04/a-door-listing-told-of-no-ask is caught by it.

## A wake's claim is told by an ask it did not begin in, and a refused read lists first (S-OBSERVE-04, S-CLUSTER-02)

scenario=a_chain_is_one_trace seed=0 commit=fb5d4ee100b46c3b92e393def7abc27bf4cbc4a8 assertion=transition 15271: a wake's claim is told by an ask it did not begin in (B-06): owner.claim trace_id=a80f4c6831a7faa2a9254bbb7a076199 span_id=f0dc388f6874c141 start_unix_nano=177352000000 end_unix_nano=177352000000 parent_span_id=d9d78491618e8e5f app_id=b02bd89400d51455324270161c18525c
scenario=a_chain_is_one_trace seed=1 commit=fb5d4ee100b46c3b92e393def7abc27bf4cbc4a8 assertion=transition 10785: a wake's claim is told by an ask it did not begin in (B-06): owner.claim trace_id=96a31ad51077fdf1d915e2ff9a252408 span_id=52b9eb627857a4da start_unix_nano=155242000000 end_unix_nano=155293000000 parent_span_id=b2bad9f89dbbd33f
scenario=a_chain_is_one_trace seed=2 commit=fb5d4ee100b46c3b92e393def7abc27bf4cbc4a8 assertion=transition 14424: the refused read paid ["door.listing"] before its refusal, which is decided before any listing or wake
scenario=a_chain_is_one_trace seed=3 commit=fb5d4ee100b46c3b92e393def7abc27bf4cbc4a8 assertion=transition 14269: the refused read paid ["door.listing"] before its refusal, which is decided before any listing or wake
