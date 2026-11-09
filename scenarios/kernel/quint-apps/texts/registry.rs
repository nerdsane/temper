//! Byte for byte the file checks/kernel-generic/registry/registry.qnt.

pub const TEXT: &str = r####"// An app in the shape a corpus app takes, written for checks/49-kernel-generic: the gate holds no one's private app. Its names are
// the ones v1's kernel special-cased, Repository, Ref, ToolDefinition, a status Deleted and a field Owner, so a kernel that keys on
// one of them behaves differently once `rename.rs` has renamed it. No name here may be a word of the Temper library, which a
// rename leaves alone. That program writes the marked parts.
module ref_record {
  import temper.* from "./temper"

  type RefId = Id
  type RefPhase = Pointing | Stale
  type Row = { phase: RefPhase, points_at: str }
  type Msg = NoMsgs
  type Ask = NoAsks
  type RepointIn = { points_at: str }

  pure val record: RecordDecl = { name: "Ref", status: "phase" }
  pure val moves: List[MoveDecl[RefPhase]] = [
    { name: "repoint", from: Statuses([Pointing]) },
  ]
  pure val marks: List[Mark] = [ChildOf("Repository")]

  pure def repoint_guard(t: Row, i: RepointIn, c: Ctx): bool = require(i.points_at != "", "A ref points somewhere.")
  pure def repoint_apply(t: Row, i: RepointIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, points_at: i.points_at }, follow: [] }
  // temper:generated begin
  // temper:generated end
}

module tool_definition_record {
  import temper.* from "./temper"

  type ToolDefinitionId = Id
  type ToolPhase = Listed | Deleted
  type Row = { phase: ToolPhase, title: str, Owner: User, launches: int }
  type Msg = NoMsgs
  type Ask = NoAsks
  type RegisterIn = { title: str }
  type BumpIn = { amount: int }

  pure val record: RecordDecl = { name: "ToolDefinition", status: "phase" }
  pure val moves: List[MoveDecl[ToolPhase]] = [
    { name: "register", from: FirstMove },
    { name: "bump", from: Statuses([Listed]) },
    { name: "delist", from: Statuses([Listed]) },
  ]
  pure val marks: List[Mark] = [ServerDerived("Owner"), Indexed("title")]

  pure def register_guard(i: RegisterIn, c: Ctx): bool = require(i.title != "", "A tool has a title.")
  pure def register_apply(i: RegisterIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { phase: Listed, title: i.title, Owner: person_of(c.principal), launches: 0 },
    follow: [],
  }
  pure def bump_guard(t: Row, i: BumpIn, c: Ctx): bool = require(i.amount > 0, "A bump adds something.")
  pure def bump_apply(t: Row, i: BumpIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, launches: t.launches + i.amount }, follow: [] }
  pure def delist_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def delist_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: Deleted }, follow: [] }

  val launches_stay_small: bool = rule(every(tool_definition_record_rows, tool => tool.launches <= 5), "A tool launches five times at most.")
  // temper:generated begin
  // temper:generated end
}

module repository_record {
  import temper.* from "./temper"
  import ref_record as ref_record

  type RepositoryId = Id
  type Phase = Draft | Released | Deleted
  type Flavor = Plain | Mirror({ upstream: str })
  type Row = { phase: Phase, title: str, Owner: User, stars: int, flavor: Flavor, labels: Set[str], motto: Opt[str], bumped: Time }
  type Msg = NoMsgs
  type Ask = NoAsks
  type CreateIn = { title: str, stars: int, flavor: Flavor, labels: Set[str], motto: Opt[str] }
  type StarIn = { amount: int, comment: Opt[str] }
  type RenameIn = { title: str }

  pure val record: RecordDecl = { name: "Repository", status: "phase" }
  pure val moves: List[MoveDecl[Phase]] = [
    { name: "create", from: FirstMove },
    { name: "publish", from: Statuses([Draft]) },
    { name: "star", from: Statuses([Released]) },
    { name: "retitle", from: Statuses([Draft, Released]) },
    { name: "tombstone", from: Statuses([Draft, Released]) },
  ]
  pure val marks: List[Mark] = [
    ServerDerived("Owner"),
    Indexed("stars"),
    MoveSays({ move: "publish", says: "Anyone may now read it." }),
    StatusSays({ status: "Deleted", says: "Nothing more happens to it." }),
    Superstate({ name: "Standing", statuses: ["Draft", "Released"] }),
  ]
  pure val timers: List[TimerDecl] = [
    { name: "nudge", fires: "star", when: WaitFor(hours(1)) },
  ]

  pure def is_ours(t: Row, c: Ctx): bool = person_of(c.principal) == t.Owner
  pure def plain_stars(flavor: Flavor, stars: int): int = match flavor {
    | Plain(_) => stars
    | Mirror(_) => 0
  }

  pure def create_guard(i: CreateIn, c: Ctx): bool = and {
    require(i.stars >= 0, "Stars are never below zero."),
    require(i.stars <= 2, "A new repository has two stars at most."),
    require(is_person(c) or is_agent(c), "A person makes a repository, in person or through an agent."),
  }
  pure def create_apply(i: CreateIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: {
      phase: Draft,
      title: i.title,
      Owner: person_of(c.principal),
      stars: plain_stars(i.flavor, i.stars),
      flavor: i.flavor,
      labels: i.labels,
      motto: i.motto,
      bumped: c.now,
    },
    follow: [],
  }
  pure def publish_guard(v: View, i: NoInput, c: Ctx): bool = require(v.self.title != "", "A published repository has a title.")
  pure def publish_apply(v: View, i: NoInput, c: Ctx): Move[View, Do, Msg, Ask] = {
    next: { ...v, self: { ...v.self, phase: Released } },
    follow: [],
  }
  pure def star_guard(v: View, i: StarIn, c: Ctx): bool = and {
    require(i.amount > 0, "A star adds something."),
    require(not(v.self.labels.contains("frozen")), "A frozen repository takes no star."),
  }
  pure def star_apply(v: View, i: StarIn, c: Ctx): Move[View, Do, Msg, Ask] = {
    next: { ...v, self: { ...v.self, stars: v.self.stars + i.amount, motto: if (is_some(i.comment)) i.comment else v.self.motto, bumped: c.now } },
    follow: [],
  }
  pure def retitle_guard(v: View, i: RenameIn, c: Ctx): bool = require(i.title != v.self.title, "A new title differs.")
  pure def retitle_apply(v: View, i: RenameIn, c: Ctx): Move[View, Do, Msg, Ask] = {
    next: { ...v, self: { ...v.self, title: i.title } },
    follow: [],
  }
  pure def tombstone_guard(v: View, i: NoInput, c: Ctx): bool = true
  pure def tombstone_apply(v: View, i: NoInput, c: Ctx): Move[View, Do, Msg, Ask] = {
    next: { ...v, self: { ...v.self, phase: Deleted } },
    follow: [],
  }

  val stars_stay_small: bool = rule(every(repository_record_rows, one => one.stars <= 4), "A repository has four stars at most.")
  pure def stars_never_fall(before: Row, after_move: Row): bool = step_rule(after_move.stars >= before.stars, "Stars never fall.")
  // temper:generated begin
  // temper:generated end
}

module registry {
  import temper.* from "./temper"
  import ref_record as ref_record
  import tool_definition_record as tool_definition_record
  import repository_record as repository_record

  pure val groups: List[str] = ["maintainers"]
  pure val roles: List[str] = ["steward"]
  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Repository", moves: ["create", "publish", "star", "retitle", "tombstone"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "ToolDefinition", moves: ["register", "bump", "delist"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Ref", moves: ["repoint"] }), when: Always },
    { decide: Permit, who: CallerAgent, what: MovesOf({ record: "Repository", moves: ["create", "publish", "star", "retitle", "tombstone"] }), when: WhenHolds("is_ours") },
    { decide: Permit, who: InGroup("maintainers"), what: ReadsOf({ record: "Repository", fields: AllFields }), when: Always },
    { decide: Permit, who: HasRole("steward"), what: ReadsOf({ record: "ToolDefinition", fields: OnlyFields(["title", "launches"]) }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
"####;
