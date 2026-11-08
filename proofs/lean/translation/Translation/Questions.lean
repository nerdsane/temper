import Translation.Meaning
import Translation.Logic

/-!
# The translation: from an app and a rule to logic questions

`termsAfter` is the step over terms, the Lean twin of the one step the prover runs over solver
terms (S-VERIFY-05). The questions say that every action keeps the rule, by induction over moves.
Other records appear as free variables, which is how one question covers any number of records.

`questionsFor` returns `none` for what it cannot translate, and no answer about those rules exists
(S-VERIFY-03: an unsupported construct never counts as proven).
-/

namespace Translation

/-- A term for every field of one record. -/
abbrev RowTerms := (field : Field) → Term field.type

/-- An IR expression as a logic term, given a term for each read. -/
def Expr.toTerm {Slot : Type} (reads : Slot → RowTerms) : {t : ValueType} → Expr Slot t → Term t
  | _, .literal value => .const value
  | _, .read slot field => reads slot field
  | _, .equal a b => .eq (a.toTerm reads) (b.toTerm reads)
  | _, .lessThan a b => .lt (a.toTerm reads) (b.toTerm reads)
  | _, .atMost a b => .neg (.lt (b.toTerm reads) (a.toTerm reads))
  | _, .plus a b => .add (a.toTerm reads) (b.toTerm reads)
  | _, .minus a b => .sub (a.toTerm reads) (b.toTerm reads)
  | _, .and a b => .conj (a.toTerm reads) (b.toTerm reads)
  | _, .or a b => .disj (a.toTerm reads) (b.toTerm reads)
  | _, .not a => .neg (a.toTerm reads)
  | _, .ifThenElse condition a b =>
    .ite (condition.toTerm reads) (a.toTerm reads) (b.toTerm reads)

/-- The record a move changes, before the move: free variables. -/
def movedRecord : RowTerms := Term.var .moved

/-- Any other record: free variables, so a question about it covers every other record. -/
def otherRecord : RowTerms := Term.var .other

/-- The record a first move starts from: its declared initial values, as constants. -/
def initialRecord (initial : Row) : RowTerms := fun field => .const (initial field)

/-- The record an action starts from. -/
def recordBefore (action : Action) : RowTerms :=
  match action.start with
  | .firstMove initial => initialRecord initial
  | .fromStatuses _ => movedRecord

/-- What a guard or an effect reads, as terms. -/
def moveReads (record : RowTerms) : MoveSlot → RowTerms
  | .record => record
  | .input => Term.var .input
  | .context => Term.var .context

/-- The step over terms: the moved record after the action's effects, each effect reading only
the record as it was before. -/
def termsAfter (action : Action) (before : RowTerms) : RowTerms := fun field =>
  match effectOn action.effects field with
  | some value => value.toTerm (moveReads before)
  | none => before field

/-- The moved record's status is one of these. -/
def statusIsOneOf : List String → Question
  | [] => .const false
  | status :: rest =>
    .disj (.eq (Term.var .moved statusField) (.const status)) (statusIsOneOf rest)

/-- The action may start and its guard passes. -/
def moveAllowed (action : Action) : Question :=
  let guard := action.guard.toTerm (moveReads (recordBefore action))
  match action.start with
  | .firstMove _ => guard
  | .fromStatuses statuses => .conj (statusIsOneOf statuses) guard

/-- A single-record fact about the record these terms stand for. -/
def factAbout (record : RowTerms) (fact : Expr OneRecord .bool) : Question :=
  fact.toTerm fun .record => record

/-- A move on an existing record may assume what held before it. A first move has no before. -/
def assumingBefore (action : Action) (heldBefore : Question) : Question :=
  match action.start with
  | .firstMove _ => .const true
  | .fromStatuses _ => heldBefore

/-- Does the action start from a record that already exists? -/
def Action.startsOnExisting (action : Action) : Bool :=
  match action.start with
  | .firstMove _ => false
  | .fromStatuses _ => true

/-- The actions that write records of this type. -/
def actionsOn (app : App) (recordType : String) : List Action :=
  app.actions.filter (·.recordType == recordType)

/-- If the fact held before and the move is allowed, the fact holds after. -/
def keepsFact (fact : Expr OneRecord .bool) (action : Action) : Question :=
  .implies
    (.conj (assumingBefore action (factAbout movedRecord fact)) (moveAllowed action))
    (factAbout (termsAfter action (recordBefore action)) fact)

/-- Single-record rule: one question per action on the type. A helper fact is proved along with
the rule, so assuming it adds no assumption (S-VERIFY-03). -/
def singleRecordQuestions (app : App) (recordType : String)
    (holds helper : Expr OneRecord .bool) : List Question :=
  (actionsOn app recordType).map (keepsFact (.and holds helper))

/-- What a cross-record rule reads, as terms. -/
def pairReads (left right : RowTerms) : TwoRecords → RowTerms
  | .left => left
  | .right => right

/-- A cross-record rule stays true when the moved record is its left record, for any right record
at all that meets the helper fact. -/
def keepsPairOnLeft (holds : Expr TwoRecords .bool) (rightHelper : Expr OneRecord .bool)
    (action : Action) : Question :=
  .implies
    (.conj
      (.conj (assumingBefore action (holds.toTerm (pairReads movedRecord otherRecord)))
        (factAbout otherRecord rightHelper))
      (moveAllowed action))
    (holds.toTerm (pairReads (termsAfter action (recordBefore action)) otherRecord))

/-- The same when the moved record is the right record. -/
def keepsPairOnRight (holds : Expr TwoRecords .bool) (leftHelper : Expr OneRecord .bool)
    (action : Action) : Question :=
  .implies
    (.conj
      (.conj (assumingBefore action (holds.toTerm (pairReads otherRecord movedRecord)))
        (factAbout otherRecord leftHelper))
      (moveAllowed action))
    (holds.toTerm (pairReads otherRecord (termsAfter action (recordBefore action))))

/-- A helper fact that needs no helper of its own. -/
def nothingMore : Expr OneRecord .bool := .literal true

/-- Cross-record rule: prove each side's helper fact, then ask of each action on each side. A move
writes one record, so with the two records different, only one side changes at a time. -/
def crossRecordQuestions (app : App) (leftType rightType : String)
    (holds : Expr TwoRecords .bool) (leftHelper rightHelper : Expr OneRecord .bool) :
    List Question :=
  singleRecordQuestions app leftType leftHelper nothingMore ++
  singleRecordQuestions app rightType rightHelper nothingMore ++
  (actionsOn app leftType).map (keepsPairOnLeft holds rightHelper) ++
  (actionsOn app rightType).map (keepsPairOnRight holds leftHelper)

/-- What a step rule reads, as terms. -/
def beforeAndAfterReads (before after : RowTerms) : BeforeAndAfter → RowTerms
  | .before => before
  | .after => after

/-- If the move is allowed, the step rule holds of it: of the record before and after a move on a
record that exists, and of the record a first move makes. -/
def keepsStepRule (holds : Expr BeforeAndAfter .bool) (ofNewRecord : Expr OneRecord .bool)
    (action : Action) : Question :=
  .implies (moveAllowed action)
    (match action.start with
    | .firstMove _ => factAbout (termsAfter action (recordBefore action)) ofNewRecord
    | .fromStatuses _ =>
      holds.toTerm (beforeAndAfterReads movedRecord (termsAfter action movedRecord)))

/-- Step rule: one question per action on the type, first moves included (S-IR-04). -/
def stepRuleQuestions (app : App) (recordType : String)
    (holds : Expr BeforeAndAfter .bool) (ofNewRecord : Expr OneRecord .bool) : List Question :=
  (actionsOn app recordType).map (keepsStepRule holds ofNewRecord)

/-- A record is waiting: the rule's trigger holds and what it leads to does not yet. -/
def waiting (whenever eventually : Expr OneRecord .bool) (record : RowTerms) : Question :=
  .conj (factAbout record whenever) (.neg (factAbout record eventually))

/-- Does this action's commit arm the outline's follow-on on its own record? -/
def Action.arms (action : Action) (outline : LeadsToOutline) : Bool :=
  action.followOns.any fun followOn =>
    followOn.name == outline.followOn && followOn.action == outline.onFire &&
    followOn.giveUpAction == some outline.onGiveUp &&
    match followOn.target with
    | .ownRecord => true
    | .recordAt _ => false

/-- No move takes a waiting record anywhere but to waiting or to arrival. -/
def staysWaitingOrArrives (whenever eventually : Expr OneRecord .bool) (action : Action) :
    Question :=
  let after := termsAfter action movedRecord
  .implies (.conj (waiting whenever eventually movedRecord) (moveAllowed action))
    (.disj (waiting whenever eventually after) (factAbout after eventually))

/-- A move that does not arm the follow-on cannot start a record waiting. -/
def cannotStartWaiting (whenever eventually : Expr OneRecord .bool) (action : Action) : Question :=
  .implies
    (.conj (assumingBefore action (.neg (waiting whenever eventually movedRecord)))
      (moveAllowed action))
    (.neg (waiting whenever eventually (termsAfter action (recordBefore action))))

/-- When the follow-on fires or gives up, its action runs on a waiting record whatever the input,
is not refused, and arrives. Both paths are asked (S-VERIFY-03). -/
def endingArrives (eventually whenever : Expr OneRecord .bool) (action : Action) : Question :=
  .implies (waiting whenever eventually movedRecord)
    (.conj (moveAllowed action) (factAbout (termsAfter action movedRecord) eventually))

/-- What one action must answer for a liveness rule. -/
def livenessQuestionsOf (whenever eventually : Expr OneRecord .bool) (outline : LeadsToOutline)
    (action : Action) : List Question :=
  (if action.startsOnExisting then [staysWaitingOrArrives whenever eventually action] else []) ++
  (if action.arms outline then [] else [cannotStartWaiting whenever eventually action])

/-- Liveness rule, for one outline: the outline must name real actions on the type that move
existing records, or nothing can be asked. -/
def livenessQuestions (app : App) (recordType : String) (whenever eventually : Expr OneRecord .bool)
    (outline : LeadsToOutline) : Option (List Question) :=
  match app.actionNamed outline.onFire, app.actionNamed outline.onGiveUp with
  | some fire, some giveUp =>
    if fire.recordType == recordType && giveUp.recordType == recordType &&
        fire.startsOnExisting && giveUp.startsOnExisting then
      some (endingArrives eventually whenever fire :: endingArrives eventually whenever giveUp ::
        (actionsOn app recordType).flatMap (livenessQuestionsOf whenever eventually outline))
    else none
  | _, _ => none

/-- The translation: the questions whose validity is enough for the rule, or `none` if it cannot
ask any. A liveness rule with no outline has none, so it can never be proven this way. -/
def questionsFor (app : App) : Rule → Option (List Question)
  | .singleRecord recordType holds helper =>
    some (singleRecordQuestions app recordType holds helper)
  | .crossRecord leftType rightType holds leftHelper rightHelper =>
    some (crossRecordQuestions app leftType rightType holds leftHelper rightHelper)
  | .stepRule recordType holds ofNewRecord =>
    some (stepRuleQuestions app recordType holds ofNewRecord)
  | .liveness _ _ _ none => none
  | .liveness recordType whenever eventually (some outline) =>
    livenessQuestions app recordType whenever eventually outline

/-- The claim, for one app and one rule: if the translation asks questions and all are valid, the
rule holds. `Main.lean` proves this for every app and rule. A planted bug's witness under `plants/`
refutes it for one app and one rule. -/
def ValidQuestionsMeanTheRuleHolds (app : App) (rule : Rule) : Prop :=
  ∀ questions, questionsFor app rule = some questions →
    (∀ question ∈ questions, question.Valid) → rule.HoldsOnEveryRun app

end Translation
