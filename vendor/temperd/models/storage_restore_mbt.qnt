// Random bucket contents, and what storage.qnt's restore returns for each. The driver
// `temperd-dst restore-choice` asks plan_restore the same question.
//
// Each file's log holds only its own ID, so a restore's result is the list of objects
// it applied. The newest snapshot in the run discards what came before it, which is why
// the objects before that snapshot need not be downloaded.
module storage_restore_mbt {
  import storage.* from "./storage"

  // ID is epoch * 100 + TXID. A kind is 0 for no object, 1 for a change file, 2 for a snapshot.
  var kinds: int -> int
  var chosen: List[int]

  pure def objectId(e: int, t: int): int = e * 100 + t
  pure val SLOTS = tuples(EPOCHS, TXIDS)

  pure def restored(picked: (int, int) -> int): List[int] = {
    val files = EPOCHS.mapBy(e => TXIDS.mapBy(t => {
      present: picked.get((e, t)) > 0,
      snapshot: picked.get((e, t)) == 2,
      log: [objectId(e, t)],
    }))
    restoreFromListing(files, presentIn(files))
  }
  action pick = {
    nondet picked = SLOTS.setOfMaps(Set(0, 1, 2)).oneOf()
    all {
      kinds' = SLOTS.map(x => (objectId(x._1, x._2), picked.get(x))).setToMap(),
      chosen' = restored(picked),
      s' = initialState(NONE),
    }
  }
}
