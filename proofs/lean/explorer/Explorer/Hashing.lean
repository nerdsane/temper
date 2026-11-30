import Explorer.Finds

/-!
# State hashing

S-VERIFY-04 says the search stores full canonical states. A hash only picks the bucket: a lookup then
compares whole encoded states, so a collision costs time and never a state. Here a hash table is a
`Store.Lawful` for **any** hash function, so every theorem about the search holds of it.

Comparing the hash alone is the other design, and it isn't lawful: see `fingerprints_need_no_collision`
here and `fingerprints_can_lose_a_violation` in `Explorer/Counterexamples.lean`.
-/

namespace Explorer

variable {State Code : Type} [DecidableEq Code]

/-- A hash table of encoded states: a bucket per hash, each bucket a list of whole encodings.
`encode` is the canonical encoding and `hash` is any function. As a function from bucket to list this
is a model of the table, and resizing or probing doesn't change what it holds. `bytes` is whatever
the budget counts for it: what the table's layout in memory costs isn't modelled, and no proof needs it. -/
def hashTable (encode : State → Code) (hash : Code → Nat) (bytes : (Nat → List Code) → Nat) :
    Store State (Nat → List Code) where
  empty := fun _ => []
  insert state seen := fun bucket =>
    if bucket = hash (encode state) then encode state :: seen bucket else seen bucket
  contains seen state := (seen (hash (encode state))).contains (encode state)
  bytes := bytes

/-- **Hashing loses nothing.** For any hash function, collisions included, a hash table comparing
whole encodings is lawful. It needs only that the encoding is one-to-one: two different states never
share an encoding. -/
theorem hashTable_is_lawful {encode : State → Code} (hash : Code → Nat)
    (bytes : (Nat → List Code) → Nat)
    (oneToOne : ∀ one other, encode one = encode other → one = other) :
    (hashTable encode hash bytes).Lawful where
  contains_empty := by simp [hashTable]
  contains_insert := by
    intro seen added state
    simp only [hashTable, List.contains_iff_mem]
    by_cases same : state = added
    · simp [same]
    · have different : encode state ≠ encode added := fun equal => same (oneToOne _ _ equal)
      split <;> simp [same, different]

/-- A store of fingerprints: it remembers each state's hash and nothing else. -/
def fingerprints (hash : State → Nat) : Store State (List Nat) where
  empty := []
  insert state seen := hash state :: seen
  contains seen state := seen.contains (hash state)
  bytes _ := 0

/-- Fingerprints are lawful only if the hash has no collision at all, which nothing can promise. -/
theorem fingerprints_need_no_collision {hash : State → Nat} (lawful : (fingerprints hash).Lawful)
    (one other : State) (collide : hash one = hash other) : one = other := by
  have inserted : (fingerprints hash).contains
      ((fingerprints hash).insert other (fingerprints hash).empty) one = true := by
    simp [fingerprints, collide]
  rcases (lawful.contains_insert _ _ _).mp inserted with same | stored
  · exact same
  · simp [lawful.contains_empty] at stored

end Explorer
