//! Byte for byte the file scenarios/kernel/quint-apps/texts/pagers.qnt.

pub const TEXT: &str = r####"// Pagers whose follow-ons depend on the status a move leaves, written for scenarios/kernel/quint-apps: real Quint through the one
// loader, on the real machine. It says nothing true of any real pager. A pager that rings is nagged by a timer of its own. A touch
// may come while it is quiet or ringing and leaves it where it was: from ringing it arms the nag again and nudges the pager, and
// from quiet it leaves its timers alone and sends nothing. A press counts, and the third leaves the pager silenced, so what
// follows a press is a nudge while it still rings and the end of its nagging once it is silenced. Which follow-ons a move has is
// the step's to say, from the status that move leaves.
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
}
"####;
