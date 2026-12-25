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
  | _, .minusCount a b => .sub (a.toTerm reads) (b.toTerm reads)
  | _, .and a b => .conj (a.toTerm reads) (b.toTerm reads)
  | _, .or a b => .disj (a.toTerm reads) (b.toTerm reads)
  | _, .not a => .neg (a.toTerm reads)
  | _, .ifThenElse condition a b =>
    .ite (condition.toTerm reads) (a.toTerm reads) (b.toTerm reads)
  | _, .times a b => .mul (a.toTerm reads) (b.toTerm reads)
  | _, .bound name k => .bvar name k
  | _, .emptySet k => .setEmpty k
  | _, .setContains s x => .setMem (s.toTerm reads) (x.toTerm reads)
  | _, .setInsert s x => .setAdd (s.toTerm reads) (x.toTerm reads)
  | _, .setRemove s x => .setDel (s.toTerm reads) (x.toTerm reads)
  | _, .setFilter s name pred =>
    .setFilt (s.toTerm reads) name (pred.toTerm fun slot field => .closed (reads slot field))
  | _, .emptyMap k v => .mapEmpty k v
  | _, .mapGet m x => .mapSelect (m.toTerm reads) (x.toTerm reads)
  | _, .mapPut m x val => .mapStore (m.toTerm reads) (x.toTerm reads) (val.toTerm reads)
  | _, .forAll s name body =>
    .forAll (s.toTerm reads) name (body.toTerm fun slot field => .closed (reads slot field))
  | _, .exists_ s name body =>
    .exists_ (s.toTerm reads) name (body.toTerm fun slot field => .closed (reads slot field))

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

/-- Disjoin two stop conditions, dropping a vacuous `false`. -/
@[simp] def disjOpt : Question → Question → Question
  | .const false, b => b
  | a, .const false => a
  | a, b => .disj a b

/-- Conjoin a guard with a stop condition, dropping a vacuous `false`. -/
@[simp] def conjOpt (a : Question) : Question → Question
  | .const false => .const false
  | b => .conj a b

/-- Branch between two stop conditions, collapsing when neither branch stops. -/
@[simp] def iteOpt (c : Question) : Question → Question → Question
  | .const false, .const false => .const false
  | a, b => .ite c a b

/-- Disjoin a set's stop condition with whether any element's body stops, omitting a vacuous `false`. -/
def disjExistsOpt {k : KeyType} (sStops : Question) (sTerm : Term (.set k))
    (name : String) : Question → Question
  | .const false => sStops
  | p => disjOpt sStops (.exists_ sTerm name p)

/-- Whether evaluating an expression stops (`Expr.stops`), as a term. -/
def Expr.stopsTerm {Slot : Type} (reads : Slot → RowTerms) : {t : ValueType} → Expr Slot t → Question
  | _, .literal _ => .const false
  | _, .read _ _ => .const false
  | _, .equal a b => disjOpt (a.stopsTerm reads) (b.stopsTerm reads)
  | _, .lessThan a b => disjOpt (a.stopsTerm reads) (b.stopsTerm reads)
  | _, .atMost a b => disjOpt (a.stopsTerm reads) (b.stopsTerm reads)
  | _, .plus a b => disjOpt (a.stopsTerm reads) (b.stopsTerm reads)
  | _, .minus a b => disjOpt (a.stopsTerm reads) (b.stopsTerm reads)
  | _, .minusCount a b =>
    disjOpt (disjOpt (a.stopsTerm reads) (b.stopsTerm reads))
      (.lt (.sub (a.toTerm reads) (b.toTerm reads)) (.const (0 : Int)))
  | _, .and a b => disjOpt (a.stopsTerm reads) (conjOpt (a.toTerm reads) (b.stopsTerm reads))
  | _, .or a b => disjOpt (a.stopsTerm reads) (conjOpt (.neg (a.toTerm reads)) (b.stopsTerm reads))
  | _, .not a => a.stopsTerm reads
  | _, .ifThenElse condition a b =>
    disjOpt (condition.stopsTerm reads)
      (iteOpt (condition.toTerm reads) (a.stopsTerm reads) (b.stopsTerm reads))
  | _, .times a b => disjOpt (a.stopsTerm reads) (b.stopsTerm reads)
  | _, .bound _ _ => .const false
  | _, .emptySet _ => .const false
  | _, .setContains s x => disjOpt (s.stopsTerm reads) (x.stopsTerm reads)
  | _, .setInsert s x => disjOpt (s.stopsTerm reads) (x.stopsTerm reads)
  | _, .setRemove s x => disjOpt (s.stopsTerm reads) (x.stopsTerm reads)
  | _, .setFilter s name pred =>
    disjExistsOpt (s.stopsTerm reads) (s.toTerm reads) name
      (pred.stopsTerm fun slot field => .closed (reads slot field))
  | _, .emptyMap _ _ => .const false
  | _, .mapGet m x => disjOpt (m.stopsTerm reads) (x.stopsTerm reads)
  | _, .mapPut m x val => disjOpt (disjOpt (m.stopsTerm reads) (x.stopsTerm reads)) (val.stopsTerm reads)
  | _, .forAll s name body =>
    disjExistsOpt (s.stopsTerm reads) (s.toTerm reads) name
      (body.stopsTerm fun slot field => .closed (reads slot field))
  | _, .exists_ s name body =>
    disjExistsOpt (s.stopsTerm reads) (s.toTerm reads) name
      (body.stopsTerm fun slot field => .closed (reads slot field))

/-- At least one of these holds. -/
def anyHolds : List Question → Question
  | [] => .const false
  | question :: rest => disjOpt question (anyHolds rest)

/-- Whether evaluating any of these effects stops, as a term. -/
def effectsStopTerm (effects : List Effect) (reads : MoveSlot → RowTerms) : Question :=
  anyHolds (effects.map fun effect => effect.value.stopsTerm reads)

/-- Whether fixing a follow-on's values stops, as a term. `after` is what a timer's wait reads. -/
def FollowOn.stopsTerm (followOn : FollowOn) (record after : RowTerms) : Question :=
  disjOpt (effectsStopTerm followOn.input (moveReads record))
    (match followOn.kind with
    | .timer _ wait => wait.stopsTerm (moveReads after)
    | .intent _ => .const false
    | .message _ to _ => to.stopsTerm (moveReads record)
    | .call request _ => request.2.stopsTerm (moveReads record))

/-- Whether anything the move evaluates stops, as a term. -/
def moveStops (action : Action) : Question :=
  let record := recordBefore action
  disjOpt
    (disjOpt (action.guard.stopsTerm (moveReads record)) (effectsStopTerm action.effects (moveReads record)))
    (anyHolds (action.followOns.map fun followOn =>
      followOn.stopsTerm record (termsAfter action record)))

/-- The guard passes and nothing the move evaluates stops (`Action.goesThrough`). -/
def moveGoesThrough (action : Action) : Question :=
  .conj (action.guard.toTerm (moveReads (recordBefore action))) (.neg (moveStops action))

/-- The action may start and it goes through. So a question that concludes this, as `endingArrives` does,
asks that the move can't stop, and one that assumes it asks nothing of a move that stops. -/
def moveAllowed (action : Action) : Question :=
  match action.start with
  | .firstMove _ => moveGoesThrough action
  | .fromStatuses statuses => .conj (statusIsOneOf statuses) (moveGoesThrough action)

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

/-- The action a follow-on's delivery runs on the record that armed it, if it runs one there. A message's
runs on the record it names, and its outcome returns later, so that is not one hop and is not asked here. -/
def FollowOnKind.deliveredOnOwn {Wait To Request : Type} : FollowOnKind Wait To Request → Option String
  | .timer fires _ => some fires
  | .intent action => some action
  | .message _ _ _ => none
  | .call _ paths => paths.applied

/-- Does each way this follow-on ends run an action that arrives, on the record that armed it? With
`everyPath`, that is its delivery and each other outcome (S-VERIFY-03: "on each of those paths"). A timer
and an intent have no paths, since their give-up writes no record, so they never meet that. Without it, only
its delivery is asked about. -/
def FollowOnKind.endsIn {Wait To Request : Type} (everyPath : Bool) (arrivals : List String)
    (kind : FollowOnKind Wait To Request) : Bool :=
  (kind.deliveredOnOwn.any arrivals.contains) &&
    (!everyPath || [Outcome.failed, .unknown, .refused].all fun outcome =>
      (kind.pathOn outcome).any arrivals.contains)

/-- Does this action's commit arm the outline's follow-on, with its ends arriving? Every follow-on it declares
by that name must end so, since a later one replaces an earlier one if they are timers (`enqueue`). -/
def Action.arms (everyPath : Bool) (action : Action) (outline : LeadsToOutline) : Bool :=
  (action.followOns.any fun followOn =>
    followOn.name == outline.followOn && followOn.kind.endsIn everyPath outline.arrivals) &&
  action.followOns.all fun followOn =>
    followOn.name != outline.followOn || followOn.kind.endsIn everyPath outline.arrivals

/-- Does this action's commit arm the outline's follow-on again, if it is a timer? That replaces the arming a
waiting record has (`enqueue`). -/
def Action.rearms (action : Action) (outline : LeadsToOutline) : Bool :=
  action.followOns.any fun followOn => followOn.kind.isTimer && followOn.name == outline.followOn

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

/-- An action the follow-on's end takes runs on a waiting record whatever the input, is not refused for its
status, its guard or a count below zero, and arrives. Each one is asked (S-VERIFY-03). -/
def endingArrives (eventually whenever : Expr OneRecord .bool) (action : Action) : Question :=
  .implies (waiting whenever eventually movedRecord)
    (.conj (moveAllowed action) (factAbout (termsAfter action movedRecord) eventually))

/-- A move that arms the outline's timer again takes a waiting record to arrival. Its commit replaces the arming
the record waits on, so if it could leave the record waiting, moves like it could put that timer off for ever and
the rule would be false (`a_timer_armed_again_for_ever_leaves_the_rule_false`). -/
def rearmingArrives (whenever eventually : Expr OneRecord .bool) (action : Action) : Question :=
  .implies (.conj (waiting whenever eventually movedRecord) (moveAllowed action))
    (factAbout (termsAfter action movedRecord) eventually)

/-- What one action must answer for a liveness rule. -/
def livenessQuestionsOf (everyPath : Bool) (whenever eventually : Expr OneRecord .bool)
    (outline : LeadsToOutline) (action : Action) : List Question :=
  (if action.startsOnExisting then [staysWaitingOrArrives whenever eventually action] else []) ++
  (if action.startsOnExisting && action.rearms outline then [rearmingArrives whenever eventually action]
    else []) ++
  (if action.arms everyPath outline then [] else [cannotStartWaiting whenever eventually action])

/-- The questions about one record: the outline's arrivals must be declared actions on the type that move
existing records, or nothing can be asked. -/
def livenessQuestions (everyPath : Bool) (app : App) (recordType : String)
    (whenever eventually : Expr OneRecord .bool) (outline : LeadsToOutline) : Option (List Question) :=
  if outline.arrivals.all fun name => (app.actionNamed name).any fun action =>
      action.recordType == recordType && action.startsOnExisting then
    some ((outline.arrivals.filterMap app.actionNamed).map (endingArrives eventually whenever) ++
      (actionsOn app recordType).flatMap (livenessQuestionsOf everyPath whenever eventually outline))
  else none

/-- A liveness rule reads whole tables and these questions are about one record, so the only form they
reach is "there is a record such that" on both sides: the record that started waiting is the one that
arrives. A rule like "some invoice is open leads to none being open" is another claim, which an app that
keeps opening invoices breaks while each of them settles, so it gets no questions. -/
def livenessRuleQuestions (everyPath : Bool) (app : App) (outline : LeadsToOutline) :
    TablesExpr → TablesExpr → Option (List Question)
  | .someRecord recordType whenever, .someRecord otherType eventually =>
    if recordType == otherType then
      livenessQuestions everyPath app recordType whenever eventually outline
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
  | .liveness _ _ none => none
  | .liveness whenever eventually (some outline) =>
    livenessRuleQuestions true app outline whenever eventually

/-- The claim, for one app and one rule: if the translation asks questions and all are valid, the
rule holds. `Main.lean` proves this for every app and rule. A planted bug's witness under `plants/`
refutes it for one app and one rule. -/
def ValidQuestionsMeanTheRuleHolds (app : App) (rule : Rule) : Prop :=
  ∀ questions, questionsFor app rule = some questions →
    (∀ question ∈ questions, question.Valid) → rule.HoldsOnEveryRun app

/-- The questions for the weaker claim about a liveness rule, which ask only about delivery. Only a rule
resting on a timer or an intent needs them: `Rule.HoldsWhileNothingGivesUp`. -/
def questionsWhileNothingGivesUp (app : App) : Rule → Option (List Question)
  | .liveness whenever eventually (some outline) =>
    livenessRuleQuestions false app outline whenever eventually
  | _ => none

end Translation
