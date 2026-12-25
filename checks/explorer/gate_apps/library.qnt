// The library's digest, format and calendar parts, for checks/explorer. A rule can't read what they make (the loader
// refuses it), so they are read here in guards: a move whose guard can't hold never goes through, which the solver
// terms must prove, and one whose guard holds only at a time the search never reaches (it searches at the time none)
// or for a text it never tries must not be proven never to, which a digest said different from a text, a year said to
// start at 1970 or an hour counted on the wrong dial would prove. A template filled short stays a gap.
module stamp_record {
  import temper.* from "./temper"

  type StampId = Id
  type Status = Open | Shut
  type Row = {
    status: Status,
    label: str,
    n: int,
    off_the_dial: bool,
    off_the_calendar: bool,
    digests_split: bool,
    formats_split: bool,
    first_seen: bool,
    thursday: bool,
    late: bool,
    old: bool,
    hit: bool,
    misformatted: bool,
  }
  type Msg = NoMsgs
  type Ask = NoAsks
  type LabelIn = { label: str }
  type SayIn = { n: int }

  pure val record: RecordDecl = { name: "Stamp", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "open", from: FirstMove },
    { name: "relabel", from: Statuses([Open]) },
    { name: "say", from: Statuses([Open]) },
    { name: "dial", from: Statuses([Open]) },
    { name: "calendar", from: Statuses([Open]) },
    { name: "split_digests", from: Statuses([Open]) },
    { name: "split_formats", from: Statuses([Open]) },
    { name: "see_first", from: Statuses([Open]) },
    { name: "on_thursday", from: Statuses([Open]) },
    { name: "at_23", from: Statuses([Open]) },
    { name: "before_1970", from: Statuses([Open]) },
    { name: "on_that_digest", from: Statuses([Open]) },
    { name: "misformat", from: Statuses([Open]) },
  ]

  pure def open_guard(i: NoInput, c: Ctx): bool = true
  pure def open_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: {
      status: Open,
      label: "a",
      n: 1,
      off_the_dial: false,
      off_the_calendar: false,
      digests_split: false,
      formats_split: false,
      first_seen: false,
      thursday: false,
      late: false,
      old: false,
      hit: false,
      misformatted: false,
    },
    follow: [],
  }
  pure def relabel_guard(t: Row, i: LabelIn, c: Ctx): bool = true
  pure def relabel_apply(t: Row, i: LabelIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, label: i.label }, follow: [] }
  pure def say_guard(t: Row, i: SayIn, c: Ctx): bool = true
  pure def say_apply(t: Row, i: SayIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, n: i.n }, follow: [] }
  // Never holds: each part of the clock is on its dial.
  pure def dial_guard(t: Row, i: NoInput, c: Ctx): bool =
    require(utc_hour(c.now) >= 24 or utc_hour(c.now) < 0 or utc_minute(c.now) >= 60 or utc_minute(c.now) < 0 or utc_second(c.now) >= 60 or utc_second(c.now) < 0 or utc_weekday(c.now) > 7 or utc_weekday(c.now) < 1, "Off the dial.")
  pure def dial_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, off_the_dial: true }, follow: [] }
  // Never holds: a month is one of twelve and a day one of thirty-one.
  pure def calendar_guard(t: Row, i: NoInput, c: Ctx): bool =
    require(utc_month(c.now) > 12 or utc_month(c.now) < 1 or utc_day(c.now) > 31 or utc_day(c.now) < 1, "Off the calendar.")
  pure def calendar_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, off_the_calendar: true }, follow: [] }
  // Never holds: the same text has the same digest.
  pure def split_digests_guard(t: Row, i: NoInput, c: Ctx): bool = require(digest(t.label) != digest(t.label), "Two digests of one text.")
  pure def split_digests_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, digests_split: true }, follow: [] }
  // Never holds: the same number fills the template the same way.
  pure def split_formats_guard(t: Row, i: NoInput, c: Ctx): bool =
    require(format("n{}", [as_text(t.n)]) != format("n{}", [as_text(t.n)]), "Two texts of one number.")
  pure def split_formats_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, formats_split: true }, follow: [] }
  // Holds within the search's depth: the first label is "a".
  pure def see_first_guard(t: Row, i: NoInput, c: Ctx): bool = require(digest(t.label) == digest("a"), "The first label's digest.")
  pure def see_first_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, first_seen: true }, follow: [] }
  // Holds within the search's depth: the time none was a Thursday.
  pure def on_thursday_guard(t: Row, i: NoInput, c: Ctx): bool = require(utc_weekday(c.now) == 4, "A Thursday.")
  pure def on_thursday_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, thursday: true }, follow: [] }
  // Holds only past the search's depth: the clock reads 23 for an hour of each day.
  pure def at_23_guard(t: Row, i: NoInput, c: Ctx): bool = require(utc_hour(c.now) == 23, "The hour is 23.")
  pure def at_23_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, late: true }, follow: [] }
  // Holds only past the search's depth: a time before the time none is in a year before 1970.
  pure def before_1970_guard(t: Row, i: NoInput, c: Ctx): bool = require(utc_year(c.now) < 1970, "Before 1970.")
  pure def before_1970_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, old: true }, follow: [] }
  // Holds only past the search's depth: relabelled "zz9", the label's digest is this one.
  pure def on_that_digest_guard(t: Row, i: NoInput, c: Ctx): bool =
    require(digest(t.label) == "bd57f5b7df1966c83f9a3a897649fd63d079476bc85ea4e1ff8baf0307ab2e19", "The digest of zz9.")
  pure def on_that_digest_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, hit: true }, follow: [] }
  // A template with more places than values stays a gap.
  pure def misformat_guard(t: Row, i: NoInput, c: Ctx): bool = require(format("{} {}", [as_text(t.n)]) == "1", "Two places, one value.")
  pure def misformat_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, misformatted: true }, follow: [] }

  // True, by induction over every move: no guard of these can hold.
  val dial_holds: bool = rule(every(stamp_record_rows, s => not(s.off_the_dial)), "The clock is never off its dial.")
  val calendar_holds: bool = rule(every(stamp_record_rows, s => not(s.off_the_calendar)), "The date is never off the calendar.")
  val digests_agree: bool = rule(every(stamp_record_rows, s => not(s.digests_split)), "One text never has two digests.")
  val formats_agree: bool = rule(every(stamp_record_rows, s => not(s.formats_split)), "One number never fills a template two ways.")
  // False within the search's depth.
  val first_never_seen: bool = rule(every(stamp_record_rows, s => not(s.first_seen)), "The first label's digest is never seen.")
  val never_thursday: bool = rule(every(stamp_record_rows, s => not(s.thursday)), "The clock never reads Thursday.")
  // False, and only past the search's depth.
  val never_late: bool = rule(every(stamp_record_rows, s => not(s.late)), "The clock never reads 23.")
  val never_old: bool = rule(every(stamp_record_rows, s => not(s.old)), "The year is never before 1970.")
  val never_hit: bool = rule(every(stamp_record_rows, s => not(s.hit)), "The label's digest is never that of zz9.")
  // A gap, never proven: what a template with more places than values makes.
  val never_misformatted: bool = rule(every(stamp_record_rows, s => not(s.misformatted)), "A template is never filled short.")
  // temper:generated begin
  // temper:generated end
}

module stamps {
  import temper.* from "./temper"
  import stamp_record as stamp_record

  pure val statements: List[Statement] = [
    {
      decide: Permit,
      who: CallerPerson,
      what: MovesOf({
        record: "Stamp",
        moves: ["open", "relabel", "say", "dial", "calendar", "split_digests", "split_formats", "see_first", "on_thursday", "at_23", "before_1970", "on_that_digest", "misformat"],
      }),
      when: Always,
    },
  ]
  // temper:generated begin
  // temper:generated end
}
