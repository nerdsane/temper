import Link.Print

/-!
# A printed question as a solver reads it

The text `printQuestion`'s output is, in the subset of SMT-LIB the proof checker reads. This is untrusted:
a proof is checked against `print` and `leaves` themselves, so text that said something else would get a
proof Lean's checker refuses.
-/

namespace Link

def sortText : Checker.Ty → String
  | .bool => "Bool"
  | .int => "Int"
  | .sort n | .data n => n
  | .map k v => s!"(Array {sortText k} {sortText v})"

def headText : Checker.Head → String
  | .not => "not" | .and => "and" | .or => "or" | .implies => "=>" | .xor => "xor" | .eq => "="
  | .distinct => "distinct" | .ite => "ite" | .add => "+" | .sub | .neg => "-" | .mul => "*"
  | .lt => "<" | .le => "<=" | .gt => ">" | .ge => ">=" | .select => "select" | .store => "store"
  | .symbol f => f
  | _ => "unprintable"

partial def termText : Checker.Term → String
  | .var v => v.name
  | .bool b => if b then "true" else "false"
  | .int n => if n < 0 then s!"(- {(-n).toNat})" else s!"{n.toNat}"
  | .app (.symbol f) [] => f
  | .app h args => s!"({headText h} {" ".intercalate (args.map termText)})"
  | .quant .forall_ vs body =>
    let bs := " ".intercalate (vs.map fun v => s!"({v.name} {sortText v.ty})")
    s!"(forall ({bs}) {termText body})"
  | .quant .exists_ vs body =>
    let bs := " ".intercalate (vs.map fun v => s!"({v.name} {sortText v.ty})")
    s!"(exists ({bs}) {termText body})"
  | _ => "unprintable"

/-- A question's declarations, and the assertion of its negation, which a proof must refute. -/
def questionText (q : Translation.Question) : String :=
  let sig := signatureOf (leaves q)
  let sorts := sig.sorts.map fun s => s!"(declare-sort {s} 0)"
  let consts := (sig.symbols.map fun s => s!"(declare-const {s.1} {sortText s.2.2})").eraseDups
  "\n".intercalate (sorts ++ consts ++ [s!"(assert {termText (.not (print q))})"]) ++ "\n"

/-- The same, with pairwise distinctness assertions for distinct literal constants of the same sort. -/
def questionTextWithDistinct (q : Translation.Question) : String :=
  let sig := signatureOf (leaves q)
  let sorts := sig.sorts.map fun s => s!"(declare-sort {s} 0)"
  let consts := (sig.symbols.map fun s => s!"(declare-const {s.1} {sortText s.2.2})").eraseDups
  let distincts := (distinctLiterals (leaves q)).map fun f => s!"(assert {termText f})"
  "\n".intercalate (sorts ++ consts ++ distincts ++ [s!"(assert {termText (.not (print q))})"]) ++ "\n"

end Link
