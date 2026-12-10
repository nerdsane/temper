module proof_record {
  import temper.* from "./temper"

  type ProofId = Id
  type Phase = Listed | Retired
  type Row = { phase: Phase, title: str, body: str, before: str, after: str, limit: str, verified_at: str, sha: str, rank: int }
  type Msg = NoMsgs
  type Ask = NoAsks
  type PublishIn = { title: str, body: str, before: str, after: str, limit: str, verified_at: str, sha: str, rank: int }
  type ReviseIn = { title: str, body: str, before: str, after: str, limit: str, verified_at: str }

  pure val record: RecordDecl = { name: "Proof", status: "phase" }
  pure val moves: List[MoveDecl[Phase]] = [
    { name: "publish", from: FirstMove },
    { name: "revise", from: Statuses([Listed]) },
    { name: "retire", from: Statuses([Listed]) },
    { name: "restore", from: Statuses([Retired]) },
  ]
  pure val marks: List[Mark] = [
    MoveSays({ move: "publish", says: "Add a fix that real traffic proved." }),
    MoveSays({ move: "revise", says: "Change the card's words or readings." }),
    MoveSays({ move: "retire", says: "Take the card off the page." }),
    MoveSays({ move: "restore", says: "Put a retired card back." }),
    StatusSays({ status: "Listed", says: "Listed" }),
    StatusSays({ status: "Retired", says: "Retired" }),
    FieldSays({ field: "title", says: "Fix" }),
    FieldSays({ field: "body", says: "Words" }),
    FieldSays({ field: "before", says: "Before" }),
    FieldSays({ field: "after", says: "After" }),
    FieldSays({ field: "limit", says: "Limit" }),
    FieldSays({ field: "verified_at", says: "Proven at" }),
    FieldSays({ field: "sha", says: "Release" }),
    FieldSays({ field: "rank", says: "Order" }),
    Indexed("rank"),
  ]

  pure def publish_guard(i: PublishIn, c: Ctx): bool = and {
    require(i.title != "", "A proof names its fix."),
    require(i.sha != "", "A proof names the commit that shipped it."),
    require(i.verified_at != "", "A proof says when Pulse verified it."),
    require(i.rank >= 0, "A proof's order is zero or more."),
  }
  pure def publish_apply(i: PublishIn, c: Ctx): Move[Row, Do, Msg, Ask] =
    { next: { phase: Listed, title: i.title, body: i.body, before: i.before, after: i.after, limit: i.limit, verified_at: i.verified_at, sha: i.sha, rank: i.rank }, follow: [] }

  pure def revise_guard(t: Row, i: ReviseIn, c: Ctx): bool = and {
    require(i.title != "", "A proof names its fix."),
    require(i.verified_at != "", "A proof says when Pulse verified it."),
  }
  pure def revise_apply(t: Row, i: ReviseIn, c: Ctx): Move[Row, Do, Msg, Ask] =
    { next: { ...t, title: i.title, body: i.body, before: i.before, after: i.after, limit: i.limit, verified_at: i.verified_at }, follow: [] }

  pure def retire_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def retire_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] =
    { next: { ...t, phase: Retired }, follow: [] }

  pure def restore_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def restore_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] =
    { next: { ...t, phase: Listed }, follow: [] }

  val proof_names_commit: bool = rule(every(proof_record_rows, p => p.sha != ""), "Every proof names the commit that shipped it.")
  val rank_never_negative: bool = rule(every(proof_record_rows, p => p.rank >= 0), "A proof's order is never below zero.")
  // temper:generated begin
  // temper:generated end
}

module incident_record {
  import temper.* from "./temper"

  type IncidentId = Id
  type Phase = Firing | Judged | Diagnosed | Building | Shipped | Verified
  type Row = { phase: Phase, title: str, reading: int, limit: int, severity: int, cause: str, task: str, sha: str, after: int, steps: int, filed: bool, shipped: bool, verified: bool }
  type Msg = NoMsgs
  type Ask = NoAsks
  type AddIn = { title: str, reading: int, limit: int }
  type JudgeIn = { severity: int }
  type DiagnoseIn = { cause: str }
  type FileIn = { task: str }
  type ShipIn = { sha: str }
  type VerifyIn = { after: int }
  type StillOverIn = { after: int }
  type StillSlowIn = { reading: int }

  pure val record: RecordDecl = { name: "Incident", status: "phase" }
  pure val moves: List[MoveDecl[Phase]] = [
    { name: "add", from: FirstMove },
    { name: "judge", from: Statuses([Firing]) },
    { name: "diagnose", from: Statuses([Judged]) },
    { name: "file", from: Statuses([Diagnosed]) },
    { name: "ship", from: Statuses([Building]) },
    { name: "verify", from: Statuses([Shipped]) },
    { name: "still_over", from: Statuses([Shipped]) },
    { name: "still_slow", from: Statuses([Shipped]) },
    { name: "reopen", from: Statuses([Verified]) },
  ]
  pure val marks: List[Mark] = [
    MoveSays({ move: "add", says: "A reading goes over its limit and a case opens." }),
    MoveSays({ move: "judge", says: "Check whether the case is real, and how serious it is, from 0 to 3." }),
    MoveSays({ move: "diagnose", says: "Name the cause in plain words." }),
    MoveSays({ move: "file", says: "File the fix task, with the limit the fix has to meet." }),
    MoveSays({ move: "ship", says: "Ship the fix live." }),
    MoveSays({ move: "verify", says: "Real traffic after the release is at or under the limit, so the case is verified." }),
    MoveSays({ move: "still_over", says: "Real traffic after the release is still over the limit, so the case reopens." }),
    MoveSays({ move: "still_slow", says: "Real traffic after the release is still over the limit, so the case reopens at that reading." }),
    MoveSays({ move: "reopen", says: "The reading goes over its limit again, so the case reopens." }),
    StatusSays({ status: "Firing", says: "Spotted" }),
    StatusSays({ status: "Judged", says: "Checked" }),
    StatusSays({ status: "Diagnosed", says: "Diagnosed" }),
    StatusSays({ status: "Building", says: "Filed" }),
    StatusSays({ status: "Shipped", says: "Shipped" }),
    StatusSays({ status: "Verified", says: "Verified" }),
    FieldSays({ field: "title", says: "Case" }),
    FieldSays({ field: "reading", says: "Reading when spotted (milliseconds)" }),
    FieldSays({ field: "limit", says: "Limit (milliseconds)" }),
    FieldSays({ field: "severity", says: "How serious" }),
    FieldSays({ field: "cause", says: "Cause" }),
    FieldSays({ field: "task", says: "Fix task" }),
    FieldSays({ field: "sha", says: "Release" }),
    FieldSays({ field: "after", says: "Real traffic after the fix (milliseconds)" }),
    FieldSays({ field: "steps", says: "Steps taken" }),
    FieldSays({ field: "filed", says: "Task filed" }),
    FieldSays({ field: "shipped", says: "Fix shipped" }),
    FieldSays({ field: "verified", says: "Fix verified" }),
  ]

  pure def add_guard(i: AddIn, c: Ctx): bool = and {
    require(i.title != "", "A case has a title."),
    require(i.limit > 0, "A limit is above zero."),
    require(i.reading > i.limit, "A case opens only when its reading is over the limit."),
  }
  pure def add_apply(i: AddIn, c: Ctx): Move[Row, Do, Msg, Ask] =
    { next: { phase: Firing, title: i.title, reading: i.reading, limit: i.limit, severity: 0, cause: "", task: "", sha: "", after: 0, steps: 0, filed: false, shipped: false, verified: false }, follow: [] }

  pure def judge_guard(t: Row, i: JudgeIn, c: Ctx): bool = and {
    require(i.severity >= 0, "How serious is from 0 to 3."),
    require(i.severity <= 3, "How serious is from 0 to 3."),
  }
  pure def judge_apply(t: Row, i: JudgeIn, c: Ctx): Move[Row, Do, Msg, Ask] =
    { next: { ...t, phase: Judged, severity: i.severity, steps: t.steps + 1 }, follow: [] }

  pure def diagnose_guard(t: Row, i: DiagnoseIn, c: Ctx): bool = require(i.cause != "", "A diagnosis names the cause.")
  pure def diagnose_apply(t: Row, i: DiagnoseIn, c: Ctx): Move[Row, Do, Msg, Ask] =
    { next: { ...t, phase: Diagnosed, cause: i.cause, steps: t.steps + 1 }, follow: [] }

  pure def file_guard(t: Row, i: FileIn, c: Ctx): bool = require(i.task != "", "Filing names the fix task.")
  pure def file_apply(t: Row, i: FileIn, c: Ctx): Move[Row, Do, Msg, Ask] =
    { next: { ...t, phase: Building, task: i.task, steps: t.steps + 1, filed: true }, follow: [] }

  pure def ship_guard(t: Row, i: ShipIn, c: Ctx): bool = require(i.sha != "", "Shipping names the release.")
  pure def ship_apply(t: Row, i: ShipIn, c: Ctx): Move[Row, Do, Msg, Ask] =
    { next: { ...t, phase: Shipped, sha: i.sha, steps: t.steps + 1, shipped: true }, follow: [] }

  pure def verify_guard(t: Row, i: VerifyIn, c: Ctx): bool = and {
    require(i.after >= 0, "A reading is zero or more."),
    require(i.after <= t.limit, "A case is verified only when real traffic is at or under its limit."),
  }
  pure def verify_apply(t: Row, i: VerifyIn, c: Ctx): Move[Row, Do, Msg, Ask] =
    { next: { ...t, phase: Verified, after: i.after, steps: t.steps + 1, verified: true }, follow: [] }

  pure def still_over_guard(t: Row, i: StillOverIn, c: Ctx): bool = and {
    require(i.after >= 0, "A reading is zero or more."),
    require(i.after > t.limit, "A case reopens only when real traffic is still over its limit."),
  }
  pure def still_over_apply(t: Row, i: StillOverIn, c: Ctx): Move[Row, Do, Msg, Ask] =
    { next: { ...t, phase: Firing, severity: 0, cause: "", task: "", sha: "", after: i.after, steps: t.steps + 1, filed: false, shipped: false, verified: false }, follow: [] }

  pure def still_slow_guard(t: Row, i: StillSlowIn, c: Ctx): bool =
    require(i.reading > t.limit, "A case reopens only when real traffic is still over its limit.")
  pure def still_slow_apply(t: Row, i: StillSlowIn, c: Ctx): Move[Row, Do, Msg, Ask] =
    { next: { ...t, phase: Firing, reading: i.reading, severity: 0, cause: "", task: "", sha: "", after: 0, steps: t.steps + 1, filed: false, shipped: false, verified: false }, follow: [] }

  pure def reopen_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def reopen_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] =
    { next: { ...t, phase: Firing, severity: 0, cause: "", task: "", sha: "", after: 0, steps: t.steps + 1, filed: false, shipped: false, verified: false }, follow: [] }

  val shipped_was_filed: bool = rule(every(incident_record_rows, r => r.shipped implies r.filed), "A fix is never shipped without a filed task.")
  val verified_was_shipped: bool = rule(every(incident_record_rows, r => r.verified implies r.shipped), "A fix is never verified without a shipped commit.")
  val verified_under_limit: bool = rule(every(incident_record_rows, r => r.verified implies r.after <= r.limit), "A verified fix has a reading at or under its limit.")
  val severity_in_range: bool = rule(every(incident_record_rows, r => r.severity >= 0 and r.severity <= 3), "Severity stays between 0 and 3.")
  val steps_never_negative: bool = rule(every(incident_record_rows, r => r.steps >= 0), "An incident's change count is never below zero.")
  val after_matches_outcome: bool = rule(every(incident_record_rows, r => r.after == 0 or r.verified or r.after > r.limit), "A non-zero post-fix reading belongs either to a verified incident or to one still over its limit.")
  // temper:generated begin
  // temper:generated end
}

module pulse_live {
  import temper.* from "./temper"
  import proof_record as proof_record
  import incident_record as incident_record

  pure val roles: List[str] = ["owner", "member"]
  pure val statements: List[Statement] = [
    { decide: Permit, who: HasRole("owner"), what: ChangesOfApp(AppPropose), when: Always },
    { decide: Permit, who: HasRole("owner"), what: ChangesOfApp(AppDeploy), when: Always },
    { decide: Permit, who: HasRole("owner"), what: ChangesOfApp(AppGiveGrant), when: Always },
    { decide: Permit, who: HasRole("owner"), what: ChangesOfApp(AppTakeGrant), when: Always },
    { decide: Permit, who: HasRole("owner"), what: MovesOf({ record: "Proof", moves: ["publish", "revise", "retire", "restore"] }), when: Always },
    { decide: Permit, who: HasRole("owner"), what: ReadsOf({ record: "Proof", fields: AllFields }), when: Always },
    { decide: Permit, who: HasRole("owner"), what: MovesOf({ record: "Incident", moves: ["add", "judge", "diagnose", "file", "ship", "verify", "still_over", "still_slow", "reopen"] }), when: Always },
    { decide: Permit, who: HasRole("owner"), what: ReadsOf({ record: "Incident", fields: AllFields }), when: Always },
    { decide: Permit, who: HasRole("member"), what: ReadsOf({ record: "Proof", fields: AllFields }), when: Always },
    { decide: Permit, who: HasRole("member"), what: MovesOf({ record: "Incident", moves: ["add", "judge", "diagnose", "file", "ship", "verify", "still_over", "still_slow", "reopen"] }), when: Always },
    { decide: Permit, who: HasRole("member"), what: ReadsOf({ record: "Incident", fields: AllFields }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Proof", fields: AllFields }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Incident", moves: ["add", "judge", "diagnose", "file", "ship", "verify", "still_over", "still_slow", "reopen"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Incident", fields: AllFields }), when: Always },
    { decide: Permit, who: CallerAnonymous, what: ReadsOf({ record: "Proof", fields: AllFields }), when: Always },
    { decide: Permit, who: CallerAnonymous, what: MovesOf({ record: "Incident", moves: ["add", "judge", "diagnose", "file", "ship", "verify", "still_over", "still_slow", "reopen"] }), when: Always },
    { decide: Permit, who: CallerAnonymous, what: ReadsOf({ record: "Incident", fields: AllFields }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}

