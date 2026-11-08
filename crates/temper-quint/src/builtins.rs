//! Quint's builtin operators and their types, as Quint's own table says them (S-IR-02).
//!
//! The typechecker reads these from this text with the one parser, so a signature is Quint's syntax and
//! nothing else. Forms of any arity, and those on records and tuples, are the typechecker's own. Typing an
//! operator admits nothing: only those `temper_closed_operators` lists lower to the IR.

/// A module of definitions with no body, as Quint's own `builtin.qnt` is written.
pub const SIGNATURES: &str = r#"module temper_builtins {
  pure val Nat: Set[int]
  pure val Int: Set[int]
  pure val Bool: Set[bool]
  pure def eq(x: a, y: a): bool
  pure def neq(x: a, y: a): bool
  pure def not(x: bool): bool
  pure def exists(s: Set[a], p: (a) => bool): bool
  pure def forall(s: Set[a], p: (a) => bool): bool
  pure def in(x: a, s: Set[a]): bool
  pure def contains(s: Set[a], x: a): bool
  pure def union(x: Set[a], y: Set[a]): Set[a]
  pure def intersect(x: Set[a], y: Set[a]): Set[a]
  pure def exclude(x: Set[a], y: Set[a]): Set[a]
  pure def subseteq(x: Set[a], y: Set[a]): bool
  pure def filter(s: Set[a], p: (a) => bool): Set[a]
  pure def map(s: Set[a], p: (a) => b): Set[b]
  pure def fold(s: Set[a], start: b, p: (b, a) => b): b
  pure def powerset(s: Set[a]): Set[Set[a]]
  pure def flatten(s: Set[Set[a]]): Set[a]
  pure def allLists(s: Set[a]): Set[List[a]]
  pure def allListsUpTo(s: Set[a], n: int): Set[List[a]]
  pure def getOnlyElement(s: Set[a]): a
  pure def chooseSome(s: Set[a]): a
  pure def oneOf(s: Set[a]): a
  pure def isFinite(s: Set[a]): bool
  pure def size(s: Set[a]): int
  pure def get(m: a -> b, k: a): b
  pure def keys(m: a -> b): Set[a]
  pure def mapBy(s: Set[a], p: (a) => b): a -> b
  pure def setToMap(s: Set[(a, b)]): a -> b
  pure def setOfMaps(x: Set[a], y: Set[b]): Set[a -> b]
  pure def set(m: a -> b, k: a, v: b): a -> b
  pure def setBy(m: a -> b, k: a, p: (b) => b): a -> b
  pure def put(m: a -> b, k: a, v: b): a -> b
  pure def append(l: List[a], x: a): List[a]
  pure def concat(x: List[a], y: List[a]): List[a]
  pure def head(l: List[a]): a
  pure def tail(l: List[a]): List[a]
  pure def length(l: List[a]): int
  pure def nth(l: List[a], i: int): a
  pure def indices(l: List[a]): Set[int]
  pure def replaceAt(l: List[a], i: int, x: a): List[a]
  pure def slice(l: List[a], i: int, j: int): List[a]
  pure def range(i: int, j: int): List[int]
  pure def select(l: List[a], p: (a) => bool): List[a]
  pure def foldl(l: List[a], start: b, p: (b, a) => b): b
  pure def foldr(l: List[a], start: b, p: (a, b) => b): b
  pure def iadd(x: int, y: int): int
  pure def isub(x: int, y: int): int
  pure def imul(x: int, y: int): int
  pure def idiv(x: int, y: int): int
  pure def imod(x: int, y: int): int
  pure def ipow(x: int, y: int): int
  pure def ilt(x: int, y: int): bool
  pure def igt(x: int, y: int): bool
  pure def ilte(x: int, y: int): bool
  pure def igte(x: int, y: int): bool
  pure def to(x: int, y: int): Set[int]
  pure def iuminus(x: int): int
  pure def always(x: bool): bool
  pure def eventually(x: bool): bool
  pure def next(x: a): a
  pure def orKeep(x: bool, y: a): bool
  pure def mustChange(x: bool, y: a): bool
  pure def enabled(x: bool): bool
  pure def weakFair(x: bool, y: a): bool
  pure def strongFair(x: bool, y: a): bool
  pure def ite(c: bool, x: a, y: a): a
  pure def then(x: bool, y: bool): bool
  pure def expect(x: bool, y: bool): bool
  pure def reps(n: int, p: (int) => bool): bool
  pure def fail(x: bool): bool
  pure def assert(x: bool): bool
}
"#;

/// The names Quint keeps for its operators, those of any arity included. No definition, parameter or
/// constructor may take one.
pub fn is_builtin_form(name: &str) -> bool {
    matches!(
        name,
        "List"
            | "Set"
            | "Map"
            | "Rec"
            | "Tup"
            | "and"
            | "or"
            | "iff"
            | "implies"
            | "leadsTo"
            | "actionAll"
            | "actionAny"
            | "matchVariant"
            | "tuples"
            | "with"
            | "field"
            | "fieldNames"
            | "item"
            | "variant"
            | "label"
            | "unpack"
            | "assign"
            | "ite"
    )
}
