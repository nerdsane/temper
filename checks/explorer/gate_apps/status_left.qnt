// The pagers of scenarios/kernel/quint-apps/texts/pagers.qnt with two rules, for checks/48-explorer-follow-ons: a follow-on that
// depends on the status its move leaves (decision 146), as admission's explorer and prover read it. A touch that leaves a pager
// ringing nudges it, so `never_nudged` is false on a run the explorer finds, and no proof of it may stand. A touch that leaves it
// quiet sends nothing, and nothing leaves a pager quiet once it has rung, so no run nudges a quiet pager: only a reading that
// sends the nudge from quiet as well finds one against `a_quiet_pager_is_never_nudged`. It says nothing true of any real pager.
module pager_record {
  import temper.* from "./temper"

  type PagerId = Id
  type PagerStatus = Quiet | Ringing | Silenced
  type Row = { status: PagerStatus, touches: int, presses: int, nags: int, nudges: int }
  type Msg = NoMsgs
  type Ask = NoAsks

  pure val record: RecordDecl = { name: "Pager", status: "status" }
  pure val moves: List[MoveDecl[PagerStatus]] = [
    { name: "set_up", from: FirstMove },
    { name: "ring", from: Statuses([Quiet]) },
    { name: "touch", from: Statuses([Quiet, Ringing]) },
    { name: "press", from: Statuses([Ringing]) },
    { name: "nag", from: Statuses([Ringing]) },
    { name: "nudge", from: Statuses([Quiet, Ringing, Silenced]) },
  ]
  pure val timers: List[TimerDecl] = [
    { name: "nagging", fires: "nag", when: WaitFor(seconds(30)) },
  ]

  pure def set_up_guard(i: NoInput, c: Ctx): bool = true
  pure def set_up_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { status: Quiet, touches: 0, presses: 0, nags: 0, nudges: 0 },
    follow: [],
  }
  pure def ring_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def ring_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, status: Ringing },
    follow: [ArmTimer({ timer: "nagging", input: DoNag(Nothing) })],
  }
  // A touch leaves the pager in the status it found, so that is the status it leaves.
  pure def touch_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def touch_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, touches: t.touches + 1 },
    follow: if (t.status == Ringing) [ArmTimer({ timer: "nagging", input: DoNag(Nothing) }), Intent(DoNudge(Nothing))] else [],
  }
  // The third press leaves the pager silenced, and what follows reads the status the press leaves.
  pure def press_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def press_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    val left = if (t.presses + 1 >= 3) Silenced else Ringing
    {
      next: { ...t, status: left, presses: t.presses + 1 },
      follow: if (left == Silenced) [CancelTimer("nagging")] else [Intent(DoNudge(Nothing))],
    }
  }
  pure def nag_guard(t: Row, i: NoInput, c: Ctx): bool = require(by_timer(c), "A pager is nagged by its timer.")
  pure def nag_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, nags: t.nags + 1 },
    follow: [ArmTimer({ timer: "nagging", input: DoNag(Nothing) })],
  }
  pure def nudge_guard(t: Row, i: NoInput, c: Ctx): bool = require(by_intent(c), "A pager is nudged by a move of its own.")
  pure def nudge_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, nudges: t.nudges + 1 }, follow: [] }

  /// False: a touch that leaves a pager ringing nudges it.
  val never_nudged: bool = rule(every(pager_record_rows, pager => pager.nudges == 0), "No pager is nudged.")
  /// True, since only a move that leaves a pager ringing nudges it, and no move leaves a pager quiet once it has rung.
  val a_quiet_pager_is_never_nudged: bool = rule(
    every(pager_record_rows, pager => pager.status != Quiet or pager.nudges == 0),
    "A quiet pager has never been nudged.",
  )
  // temper:generated begin
  // temper:generated end
}

module pagers {
  import temper.* from "./temper"
  import pager_record as pager_record

  pure val statements: List[Statement] = [
    {
      decide: Permit,
      who: CallerPerson,
      what: MovesOf({ record: "Pager", moves: ["set_up", "ring", "touch", "press", "nag", "nudge"] }),
      when: Always,
    },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Pager", fields: AllFields }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
