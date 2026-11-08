// -*- mode: Bluespec; -*-
/*
 * Metered counters and a bounded queue, written for checks/49-quint-parser: arithmetic, sets, maps,
 * lists, tuples and types, in the forms a spec writes them. No promise is made about any of it.
 */
module meters {
  type Reading = { meter: str, value: int }
  type Pair[a, b] = (a, b)
  type Named[t] = { name: str, held: t }
  type Tagged[row] = { tag: str | row }
  type Choice[a] = Some(a) | None
  type Unit = {}

  pure val ZERO = 0
  pure val BIG = 1_000_000
  pure val HEX = 0xFF
  pure val BYTES: Set[int] = 0.to(HEX)
  pure val EMPTY: Set[int] = Set()
  pure val NAMES = Set("a", "two words", "with-marks: (1, 2)", "")
  pure val YES = true and not(false)
  pure val PAIR: Pair[int, str] = (1, "one")
  pure val FIRST = PAIR._1 + (2, 3)._2
  pure val BOOLS = Bool
  pure val WHOLE = Int.exclude(Nat)
  pure val TABLE: str -> int = Map("x" -> 1, "y" -> 2)
  pure val NESTED = { outer: { inner: [1, 2, 3], other: (4, "five") } }
  pure val DEEP = NESTED.outer.inner[0] + NESTED.outer.other._1
  pure val POWERS = 2^10 + 7 % 3 - 9 / 2 * -1

  pure def inc(n: int): int = n + 1
  pure def add(a: int, b: int): int = a + b
  pure def twice(f: int => int, n: int): int = f(f(n))
  pure def compose(f: (int) => int, g: (int) => int): (int) => int = x => g(f(x))
  pure def identity(x: a): a = x
  pure def some_of(value: a): Choice[a] = Some(value)
  pure def or_else(choice: Choice[a], fallback: a): a = match choice {
    | Some(value) => value
    | None => fallback
  }
  pure def sum(values: Set[int]): int = values.fold(0, (total, value) => total + value)
  pure def total(readings: List[Reading]): int = readings.foldl(0, (running, reading) => running + reading.value)
  pure def backwards(items: List[a]): List[a] = items.foldr([], (one, rest) => rest.append(one))
  pure def largest(values: Set[int]): int = values.fold(-BIG, (best, value) => if (value > best) value else best)
  pure def between(low: int, n: int, high: int): bool = low <= n and n <= high
  pure def classify(n: int): str =
    if (n < 0) "negative"
    else if (n == 0) "zero"
    else if (n < 10) "small"
    else "large"
  pure def swap_all(pairs: Set[(int, str)]): Set[(str, int)] = pairs.map(((number, name)) => (name, number))
  pure def by_name(readings: Set[Reading]): str -> int = readings.fold(Map(), (table, reading) =>
    table.put(reading.meter, reading.value))
  pure def windows(items: List[int], width: int): List[List[int]] =
    range(0, items.length() - width + 1).foldl([], (found, at) => found.append(items.slice(at, at + width)))
  pure def destructured(pair: (int, int)): int = {
    val (left, right) = pair
    pure def scaled(n: int): int = n * left
    scaled(right) + left
  }

  pure val SETS = all {
    Set(1, 2).union(Set(3)).size() == 3,
    Set(1, 2).intersect(Set(2)).contains(2),
    Set(1, 2).exclude(Set(2)).subseteq(Set(1)),
    Set(1).in(Set(1, 2).powerset()),
    Set(Set(1), Set(2)).flatten() == Set(1, 2),
    Set(1, 2).exists(n => n > 1),
    Set(1, 2).forall(n => n > 0),
    Set(1, 2).filter(n => n > 1).map(n => n * 2) == Set(4),
    tuples(Set(1), Set(2)).size() == 1,
    Set(5).getOnlyElement() == 5,
    Set(1, 2).isFinite(),
    Set(1, 2).mapBy(n => n + 1).keys() == Set(1, 2),
    setOfMaps(Set(1), Set(2)).size() == 1,
    1.in(Set(1)) iff true,
    false implies true,
    2 != 3,
  }
  pure val LISTS = and {
    [1, 2].append(3) == [1, 2, 3],
    [1].concat([2]).head() == 1,
    [1, 2].tail().length() == 1,
    List(1, 2).nth(0) == [1, 2][0],
    [1, 2].indices() == Set(0, 1),
    [1, 2, 3].select(n => n > 1).replaceAt(0, 9) == [9, 3],
  }
  pure val MAPS = or {
    Map(1 -> 2).get(1) == 2,
    Map(1 -> 2).set(1, 3).keys() == Set(1),
    Map(1 -> 2).setBy(1, old => old + 1).put(2, 2).keys().size() == 2,
    Map(1 -> 2) == Map(),
  }
  pure val RECORDS = {
    val reading = { meter: "m", value: 1 }
    val (changed, kept) = ({ ...reading, value: 2 }, reading.with("value", 3))
    changed.value + kept.value + reading.fieldNames().size()
  }
}

module queue {
  import meters.* from "./meters"
  import meters as m from "./meters"
  const CAPACITY: int
  var items: List[int]
  var sent: int
  var pending: Choice[int]

  action init = all { items' = [], sent' = 0, pending' = None }
  action unchanged_sent = sent' = sent
  action push(one: int): bool = all {
    items.length() < CAPACITY,
    items' = items.append(one),
    sent' = sent + 1,
    pending' = Some(one),
  }
  action pop: bool = all {
    items.length() > 0,
    items' = items.tail(),
    unchanged_sent,
    pending' = None,
  }
  action step = {
    nondet one = oneOf(1.to(3))
    any { push(one), pop }
  }
  val bounded = items.length() <= CAPACITY
  val counted = m::sum(items.indices()) >= 0 and sent >= items.length()
  temporal drains = always(items.length() > 0 implies eventually(items.length() == 0))
  temporal moves = always(step.orKeep((items, sent, pending)))
    and weakFair(pop, (items, sent, pending))
    and strongFair(step, items)
  temporal changes = always(step.mustChange(sent)) and enabled(pop) or next(bounded)
  run one_in_one_out = init.then(push(1)).then(pop).expect(items == [] and sent == 1)
  run debugged = init.then(all { q::debug("sent", sent) >= 0, push(q::debug(2)) })
}
