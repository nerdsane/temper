// Fixed schedules for the Rust driver, for sequences random traces rarely line up.
// Each is exported as an ITF trace and followed by the real cluster.
module storage_mbt_scenarios {
  import storage.* from "./storage"
  import storage_mbt.* from "./storage_mbt"

  action say(name: str, n: int): bool = driver' = { ...quiet, name: name, node: n }
  action land(p: Put): bool = all { uploadLand(p), driver' = { ...quiet, name: "uploadLand", put: p } }
  action write(n: int, i: int): bool = all { invoke(n, i, true), driver' = { ...quiet, name: "invoke", node: n, op: i, write: true } }
  action handled(n: int, i: int): bool = all { handle(n, i), driver' = { ...quiet, name: "handle", node: n, op: i } }

  // Node 2's listing is out while node 1 stores TXIDs 2 and 3. TXID 2 lands just behind
  // the listing's position and TXID 3 just ahead of it, so it shows 3 without 2. The
  // restore must stop at the gap.
  run listingGapTest =
    mbtInit
    .then(all { readClaim(1), say("readClaim", 1) })
    .then(all { claimCAS(1), say("claimCAS", 1) })
    .then(all { listStart(1), say("listStart", 1) })
    .then(all { listFinish(1, Set(), Set()), say("listFinish", 1) })
    .then(land({ epoch: 1, txid: 1, snapshot: true, log: [] }))
    .then(all { uploadAck(1), say("uploadAck", 1) })
    .then(all { readClaim(2), say("readClaim", 2) })
    .then(all { claimCAS(2), say("claimCAS", 2) })
    .then(all { listStart(2), say("listStart", 2) })
    .then(write(1, 1))
    .then(handled(1, 1))
    .then(all { shipFile(1, false), say("shipFile", 1) })
    .then(land({ epoch: 1, txid: 2, snapshot: false, log: [1] }))
    .then(all { uploadAck(1), say("uploadAck", 1) })
    .then(all { checkStart(1), say("checkStart", 1) })
    .then(write(1, 2))
    .then(handled(1, 2))
    .then(all { shipFile(1, false), say("shipFile", 1) })
    .then(land({ epoch: 1, txid: 3, snapshot: false, log: [2] }))
    .then(all { uploadAck(1), say("uploadAck", 1) })
    .then(all { listFinish(2, Set((1, 3)), Set()),
      driver' = { ...quiet, name: "listFinish", node: 2, hidden: Set((1, 2)) } })
    .then(all { assert(s.nodes.get(2).local == []), land({ epoch: 2, txid: 1, snapshot: true, log: [] }) })
    .then(all { uploadAck(2), say("uploadAck", 2) })

  // Node 1 evicts on its first snapshot, so its close stores no other file. Then it
  // loses power and claims again at the next epoch. It may have lost
  // commits, so nothing in memory or on disk may let it reuse its file: it must list.
  run restartAfterEvictionTest =
    mbtInit
    .then(all { readClaim(1), say("readClaim", 1) })
    .then(all { claimCAS(1), say("claimCAS", 1) })
    .then(all { listStart(1), say("listStart", 1) })
    .then(all { listFinish(1, Set(), Set()), say("listFinish", 1) })
    .then(land({ epoch: 1, txid: 1, snapshot: true, log: [] }))
    .then(all { uploadAck(1), say("uploadAck", 1) })
    .then(all { finalSnapshot(1), say("finalSnapshot", 1) })
    .then(all { assert(s.puts == Set() and s.nodes.get(1).sending == 0), evictFinish(1), say("evictFinish", 1) })
    .then(all { powerLoss(1, 0), say("powerLoss", 1) })
    .then(all { start(1), say("start", 1) })
    .then(all { readClaim(1), say("readClaim", 1) })
    .then(all { claimCAS(1), say("claimCAS", 1) })
    .then(all { listStart(1), say("listStart", 1) })
    .then(all { listFinish(1, Set(), Set()), say("listFinish", 1) })
    .then(land({ epoch: 2, txid: 1, snapshot: true, log: [] }))
    .then(all { uploadAck(1), say("uploadAck", 1) })
}
