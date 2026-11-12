// An app for the install gate's second step, written for checks/82-proof-budget: small enough that a search finishes, with
// a rule of each kind of ending. Its fields are named what the solvers keep as their own functions, which a question must
// rename. The check reads what becomes of each rule by the name it has here.
module lamp_record {
  import temper.* from "./temper"

  type LampId = Id
  type Status = Off | Lit | Broken
  type Row = { status: Status, mod: int, exp: int, abs: bool, sqrt: int, is_int: int, fitter: User }
  type Msg = NoMsgs
  type Ask = NoAsks
  type FitIn = { div: bool, fitter: User }

  pure val record: RecordDecl = { name: "Lamp", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "fit", from: FirstMove },
    { name: "light", from: Statuses([Off]) },
    { name: "copy_up", from: Statuses([Off, Lit]) },
    { name: "smash", from: Statuses([Off, Lit]) },
    { name: "mend", from: Statuses([Broken]) },
  ]
  pure val marks: List[Mark] = [KeyActingFor({ move: "fit", key: "fitter" })]

  pure def fit_guard(i: FitIn, c: Ctx): bool = require(i.div or not(i.div), "A lamp is fitted either way.")
  pure def fit_apply(i: FitIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { status: Off, mod: 0, exp: 0, abs: i.div, sqrt: 0, is_int: 0, fitter: i.fitter },
    follow: [],
  }
  pure def light_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def light_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Lit, mod: 1, is_int: 1 }, follow: [] }
  pure def copy_up_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def copy_up_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, sqrt: t.is_int }, follow: [] }
  pure def smash_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def smash_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Broken }, follow: [] }
  pure def mend_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def mend_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Off, exp: 1 }, follow: [] }

  /// True, and each move keeps it.
  val mod_stays_small: bool = rule(every(lamp_record_rows, lamp => lamp.mod >= 0 and lamp.mod <= 1), "A lamp's mod is zero or one.")
  /// False: a lamp mended has exp one, in a run the search finds.
  val exp_stays_zero: bool = rule(every(lamp_record_rows, lamp => lamp.exp == 0), "A lamp's exp stays zero.")
  /// True and no move can break it by itself: it holds only since is_int is never below zero, which it doesn't say. The
  /// search finds nothing, a solver finds no proof, and a one-record rule is then checked on every move.
  val sqrt_not_below_zero: bool = rule(every(lamp_record_rows, lamp => lamp.sqrt >= 0), "A lamp's sqrt is never below zero.")
  /// True of a move, read before and after it.
  pure def mod_never_falls(before: Row, after_move: Row): bool = step_rule(after_move.mod >= before.mod, "A lamp's mod never falls.")
  // temper:generated begin
  // temper:generated end
}

module lamps {
  import temper.* from "./temper"
  import lamp_record as lamp_record

  /// True of any two records, by each one's own: across actors, and so only a proof can hold it.
  val either_is_small: bool = rule(
    every_two(lamp_record::lamp_record_rows, (one, other) => one.mod <= 1 or other.mod <= 1),
    "Of any two lamps, one has a small mod.",
  )
  /// False across actors, since two lamps may both be lit.
  val only_one_lit: bool = rule(
    every_two(lamp_record::lamp_record_rows, (one, other) => one.status != lamp_record::Lit or other.status != lamp_record::Lit),
    "At most one lamp is lit.",
  )
  /// False, on a run that stops: nobody owes a lamp its mending.
  val broken_is_mended: bool = leads_to(
    lamp_record::lamp_record_rows.keys().exists(id => lamp_record::lamp_record_rows.get(id).status == lamp_record::Broken),
    lamp_record::lamp_record_rows.keys().forall(id => lamp_record::lamp_record_rows.get(id).status != lamp_record::Broken),
    "A broken lamp is mended.",
  )
  /// True at once, of each lamp: a lit lamp has mod one wherever it is lit, so on every run it comes to have it, with
  /// nothing owed by anyone. Proven by its own single-record questions, assuming nothing of the kernel.
  val lit_has_its_mod: bool = each_leads_to(
    lamp_record::lamp_record_rows,
    lamp => lamp.status == lamp_record::Lit,
    lamp => lamp.mod == 1,
    "A lit lamp comes to have mod one.",
  )
  /// Not at once: a broken lamp is mended only if someone mends it, which nobody owes it. With no fair step asked of
  /// yet, it is not yet proven, and the search claims no run of this form.
  val each_broken_is_mended: bool = each_leads_to(
    lamp_record::lamp_record_rows,
    lamp => lamp.status == lamp_record::Broken,
    lamp => lamp.status != lamp_record::Broken,
    "Each broken lamp is mended.",
  )
  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Lamp", moves: ["fit", "light", "copy_up", "smash", "mend"] }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
