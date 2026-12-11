// One actor on a sibling. Restart leaves its first epoch in place.
module peer_claim {
  type S = { live: bool, boot: int, owner: int, sealed: bool, mut: str }
  var s: S
  pure val initial: S = { live: true, boot: 1, owner: 1, sealed: true, mut: "" }
  action init = s' = initial
  action init_IGNORE_BOOT = s' = { ...initial, mut: "boot" }
  action init_LOCAL_ONLY = s' = { ...initial, mut: "local" }
  val stored = s.live and s.sealed and (s.boot == s.owner or s.mut == "boot")
  val askPeer = s.live and s.owner < s.boot and not(stored) and s.mut != "local"
  action crash = s' = { ...s, live: false }
  action restart = all { not(s.live), s.boot == 1, s' = { ...s, boot: 2, live: true } }
  action claim = all { askPeer, s' = { ...s, owner: s.boot, sealed: false } }
  action seal = all { s.live, s.owner == s.boot, s' = { ...s, sealed: true } }
  action step = any { crash, restart, claim, seal }
  val barrier = (not(stored) or (s.live and s.sealed and s.owner == s.boot))
    and (not(s.live) or s.owner == s.boot or askPeer)
}
