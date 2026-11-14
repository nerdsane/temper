import Explorer.OneOrder

/-!
# S-VERIFY-04's rule about records gives independence

S-VERIFY-04 says which moves the search may try in only one order: moves "that neither write nor read
each other's records nor both write records that one rule reads". `OneOrder.lean` needs `Independent`.
This file connects them: if a step keeps to the records it declares, the rule gives `Independent`.

A record here means any part of the state a move can touch. A queue, a counter or a log position that
two moves both write is a shared record, so those two moves are not independent.
-/

namespace Explorer

set_option linter.unusedSectionVars false

variable {Record Value Move : Type} [DecidableEq Move]

/-- The records each move may read and write. -/
structure Footprint (Record Move : Type) where
  reads : Move → Record → Prop
  writes : Move → Record → Prop

/-- The step keeps to its declared records. This is assumed: nothing here looks inside `step`, so it
is what the Rust step must be shown to do. -/
structure KeepsToFootprint (sys : System (Record → Value) Move) (footprint : Footprint Record Move) :
    Prop where
  /-- A move changes only the records it writes. -/
  writes_only : ∀ {before move after}, Step sys before move after →
    ∀ record, ¬ footprint.writes move record → after record = before record
  /-- Whether a move can run, and what it writes, depends only on the records it reads. -/
  reads_only : ∀ {before move after other}, Step sys before move after →
    (∀ record, footprint.reads move record → other record = before record) →
    ∃ otherAfter, Step sys other move otherAfter ∧
      ∀ record, footprint.writes move record → otherAfter record = after record

/-- The rule reads only these records. Also assumed. -/
def RuleReads (bad : (Record → Value) → Bool) (ruleReads : Record → Prop) : Prop :=
  ∀ one other, (∀ record, ruleReads record → one record = other record) → bad one = bad other

/-- S-VERIFY-04's rule for two moves, clause by clause. -/
structure MayTryOneOrder (footprint : Footprint Record Move) (ruleReads : Record → Prop)
    (one other : Move) : Prop where
  /-- `one` writes nothing `other` reads. -/
  one_writes_not_read : ∀ record, footprint.writes one record → ¬ footprint.reads other record
  /-- `other` writes nothing `one` reads. -/
  other_writes_not_read : ∀ record, footprint.writes other record → ¬ footprint.reads one record
  /-- They write no record in common. -/
  no_shared_write : ∀ record, footprint.writes one record → ¬ footprint.writes other record
  /-- They don't both write records the rule reads. -/
  not_both_seen : (∀ record, footprint.writes one record → ¬ ruleReads record) ∨
    (∀ record, footprint.writes other record → ¬ ruleReads record)

variable {sys : System (Record → Value) Move} {footprint : Footprint Record Move}
variable {bad : (Record → Value) → Bool} {ruleReads : Record → Prop}

/-- Writing only records the rule doesn't read leaves the rule's answer alone. -/
theorem unseen_of_writes_elsewhere (keeps : KeepsToFootprint sys footprint)
    (rule : RuleReads bad ruleReads) {move : Move}
    (elsewhere : ∀ record, footprint.writes move record → ¬ ruleReads record) :
    Unseen sys bad move := by
  intro before after step
  apply rule
  intro record seen
  exact keeps.writes_only step record fun written => elsewhere record written seen

/-- Two moves that write no record in common end in the same state in either order. -/
theorem both_orders_agree (keeps : KeepsToFootprint sys footprint) {one other : Move}
    (noShared : ∀ record, footprint.writes one record → ¬ footprint.writes other record)
    {start afterOne afterOther lastOne lastOther : Record → Value}
    (stepOne : Step sys start one afterOne) (stepOther : Step sys start other afterOther)
    (otherAfterOne : Step sys afterOne other lastOne)
    (otherValues : ∀ record, footprint.writes other record → lastOne record = afterOther record)
    (oneAfterOther : Step sys afterOther one lastOther)
    (oneValues : ∀ record, footprint.writes one record → lastOther record = afterOne record) :
    lastOne = lastOther := by
  funext record
  by_cases writtenOne : footprint.writes one record
  · have notOther := noShared record writtenOne
    rw [keeps.writes_only otherAfterOne record notOther, oneValues record writtenOne]
  · by_cases writtenOther : footprint.writes other record
    · rw [otherValues record writtenOther, keeps.writes_only oneAfterOther record writtenOne]
    · rw [keeps.writes_only otherAfterOne record writtenOther,
        keeps.writes_only oneAfterOther record writtenOne,
        keeps.writes_only stepOne record writtenOne, keeps.writes_only stepOther record writtenOther]

/-- **S-VERIFY-04's rule gives independence.** For a step that keeps to its footprint and a rule that
reads only `ruleReads`, two moves the rule allows are `Independent`, in both orders. -/
theorem independent_of_may_try_one_order (keeps : KeepsToFootprint sys footprint)
    (rule : RuleReads bad ruleReads) {deferred tried : Move}
    (allowed : MayTryOneOrder footprint ruleReads deferred tried) :
    Independent sys bad deferred tried where
  swap := by
    intro start middle last stepDeferred stepTried
    -- `tried` reads nothing `deferred` wrote, so it runs from `start` and writes the same values.
    have triedSees : ∀ record, footprint.reads tried record → start record = middle record := by
      intro record reads
      exact (keeps.writes_only stepDeferred record
        fun written => allowed.one_writes_not_read record written reads).symm
    obtain ⟨other, stepOther, triedValues⟩ := keeps.reads_only stepTried triedSees
    -- `deferred` reads nothing `tried` wrote, so it runs after that too.
    have deferredSees : ∀ record, footprint.reads deferred record → other record = start record := by
      intro record reads
      exact keeps.writes_only stepOther record
        fun written => allowed.other_writes_not_read record written reads
    obtain ⟨final, stepFinal, deferredValues⟩ := keeps.reads_only stepDeferred deferredSees
    have same : last = final := both_orders_agree keeps allowed.no_shared_write stepDeferred stepOther
      stepTried (fun record written => (triedValues record written).symm) stepFinal deferredValues
    exact ⟨other, stepOther, same ▸ stepFinal⟩
  diamond := by
    intro start afterDeferred afterTried stepDeferred stepTried
    have triedSees : ∀ record, footprint.reads tried record →
        afterDeferred record = start record := by
      intro record reads
      exact keeps.writes_only stepDeferred record
        fun written => allowed.one_writes_not_read record written reads
    obtain ⟨last, triedAfter, triedValues⟩ := keeps.reads_only stepTried triedSees
    have deferredSees : ∀ record, footprint.reads deferred record →
        afterTried record = start record := by
      intro record reads
      exact keeps.writes_only stepTried record
        fun written => allowed.other_writes_not_read record written reads
    obtain ⟨other, deferredAfter, deferredValues⟩ := keeps.reads_only stepDeferred deferredSees
    have same : last = other := both_orders_agree keeps allowed.no_shared_write stepDeferred stepTried
      triedAfter triedValues deferredAfter deferredValues
    exact ⟨last, triedAfter, same ▸ deferredAfter⟩
  oneUnseen := by
    rcases allowed.not_both_seen with deferredElsewhere | triedElsewhere
    · exact Or.inl (unseen_of_writes_elsewhere keeps rule deferredElsewhere)
    · exact Or.inr (unseen_of_writes_elsewhere keeps rule triedElsewhere)

/-- **The first half of `SafeToDefer`, from the rule.** If in every state each deferred move and each
tried move meet S-VERIFY-04's rule, any run of deferred moves stays independent of the tried ones. -/
theorem independent_runs_of_may_try_one_order (keeps : KeepsToFootprint sys footprint)
    (rule : RuleReads bad ruleReads) {tried : (Record → Value) → Move → Bool}
    (allowed : ∀ state move other, tried state move = false → tried state other = true →
      MayTryOneOrder footprint ruleReads move other) :
    ∀ state run last, replay sys state run = some last →
      (∀ move ∈ run, tried state move = false) →
      ∀ move ∈ run, ∀ other, tried state other = true → Independent sys bad move other :=
  fun state _ _ _ deferred move member other isTried =>
    independent_of_may_try_one_order keeps rule (allowed state move other (deferred move member) isTried)

end Explorer
