// A small app with one foldl in an unrelated rule (Bucket.weights_nonneg) and an action (Pool.split) that computes
// `share: t.total / i.parts` where nothing reads `share`. Because `i.parts` is computed with (not directly copied),
// decision 153 (2) must NOT restrict `i.parts` to the single value 0 (which would divide by zero on every try and
// falsely refuse `split` as NeverEnabled). For checks/85-vacuity-bound.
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

module pool_record {
  import temper.* from "./temper"

  type PoolId = Id
  type Phase = Open | Split
  type Row = { phase: Phase, total: int, share: int }
  type Msg = NoMsgs
  type Ask = NoAsks
  type SplitIn = { parts: int }

  pure val record: RecordDecl = { name: "Pool", status: "phase" }
  pure val moves: List[MoveDecl[Phase]] = [
    { name: "open", from: FirstMove },
    { name: "split", from: Statuses([Open]) },
  ]

  pure def open_guard(i: NoInput, c: Ctx): bool = true
  pure def open_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { phase: Open, total: 100, share: 0 }, follow: [] }
  pure def split_guard(t: Row, i: SplitIn, c: Ctx): bool = true
  pure def split_apply(t: Row, i: SplitIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: Split, share: t.total / i.parts }, follow: [] }
  // temper:generated begin
  // temper:generated end
}

module split_unread {
  import temper.* from "./temper"
  import bucket_record as bucket_record
  import pool_record as pool_record

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Bucket", moves: ["open", "add_weight"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Pool", moves: ["open", "split"] }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
