# Red before green: a node's file table

Each line is what `temper-v2 dst` printed on the red commit, while a node kept up to 10,000 actors loaded whatever
files its process may open (temperd's `Config::of_a_node`). Run on W-kernel-a's build sandbox (Tensorlake
`v2-kernel-build`, 16 CPUs), 21 November 2026. Seeds 1 to 5 failed the same way there, each with 144 opens refused.

## A node holds more records than its open files (S-CLUSTER-06)

scenario=a_node_holds_more_records_than_its_open_files seed=0 commit=b389b0aec31b57c269e08f13b2a59bc0dff778b9 assertion=transition 4232: the nodes' disks refused 144 opens for a full file table of 112: a node held more actors loaded than its files allow (18 on one at the end)
scenario=a_node_holds_more_records_than_its_open_files seed=0 commit=36220b14bf060acec51a41133179fcf0df25eda6 assertion=transition 2089: 32 of the 48 records' first moves committed in 6 sends, under a file table of 112
