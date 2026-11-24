// A small app with one foldl in an unrelated rule (Bucket.weights_nonneg) and an action (Sensor.report) whose bytes
// and digest inputs are only copied into fields nothing reads. The fold's bound variables hold plain integers, not
// rows, so decision 153 (2) must still give Sensor.report's bytes and digest one value each. For checks/85-vacuity-bound.
module bucket_record {
  import temper.* from "./temper"

  type BucketId = Id
  type Status = | Open
  type Row = { status: Status, weights: List[int] }
  type Msg = NoMsgs
  type Ask = NoAsks
  type AddWeightIn = { weight: int }

  pure val record: RecordDecl = { name: "Bucket", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "open", from: FirstMove },
    { name: "add_weight", from: Statuses([Open]) },
  ]

  pure def total_weight(weights: List[int]): int = weights.foldl(0, (acc, w) => acc + w)

  pure def open_guard(i: NoInput, c: Ctx): bool = true
  pure def open_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { status: Open, weights: [] }, follow: [] }
  pure def add_weight_guard(t: Row, i: AddWeightIn, c: Ctx): bool = require(i.weight >= 0, "A weight is zero or more.")
  pure def add_weight_apply(t: Row, i: AddWeightIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, weights: t.weights.append(i.weight) }, follow: [] }

  val weights_nonneg: bool = rule(every(bucket_record_rows, b => total_weight(b.weights) >= 0), "A bucket's weights never sum below zero.")
  // temper:generated begin
  // temper:generated end
}

module sensor_record {
  import temper.* from "./temper"

  type SensorId = Id
  type Phase = Idle | Swept
  type Row = { phase: Phase, ok: bool, bytes: int, digest: int }
  type Msg = NoMsgs
  type Ask = NoAsks
  type ReportIn = { ok: bool, bytes: int, digest: int }

  pure val record: RecordDecl = { name: "Sensor", status: "phase" }
  pure val moves: List[MoveDecl[Phase]] = [
    { name: "arm", from: FirstMove },
    { name: "report", from: Statuses([Idle]) },
  ]

  pure def arm_guard(i: NoInput, c: Ctx): bool = true
  pure def arm_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { phase: Idle, ok: false, bytes: 0, digest: 0 }, follow: [] }
  pure def report_guard(t: Row, i: ReportIn, c: Ctx): bool = require(i.ok, "The report succeeded.")
  pure def report_apply(t: Row, i: ReportIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: Swept, ok: i.ok, bytes: i.bytes, digest: i.digest }, follow: [] }
  // temper:generated begin
  // temper:generated end
}

module fold_unread {
  import temper.* from "./temper"
  import bucket_record as bucket_record
  import sensor_record as sensor_record

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Bucket", moves: ["open", "add_weight"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Sensor", moves: ["arm", "report"] }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
