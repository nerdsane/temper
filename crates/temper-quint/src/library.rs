pub const TEXT: &str = r#"// temper.qnt: the Temper library for Quint, version 19 of it, the IR encoding's version (S-IR-03).
//
// An app is one file, importing this with `import temper.* from "./temper"` and nothing else but the modules of that file
// (S-IR-01). It holds one module per record type, each declaring `record`, and last one module for the app's declarations and
// cross-record rules. Nothing here runs anything: Quint's tools see follow-ons as inert values, v2's own loader reads every
// form below as literal syntax with nothing evaluated, and the kernel carries them out after the commit.
//
// The forms of a record module. Each is a top-level definition, fully typed:
//   type Row = { ... }                                   the record's fields
//   type <Name>Id = Id                                   this record's id: a field of this type is a reference to it
//   type Msg = ...    type Ask = ...                     what its moves send and ask, or NoMsgs and NoAsks
//   pure val record: RecordDecl                          its wire name and which field is its status, a payload-free sum
//   pure val moves: List[MoveDecl[Status]]               its transition table: each action's source statuses, or `Opening`'s,
//                                                        for one wire name that also runs on an absent id from `initial`,
//                                                        which then gives every field; `FirstMove` for an initial action,
//                                                        or `Imported` for the one that brings a record in from another
//                                                        system, whose `In` holds `first_at`, `last_at` and `entered_at`
//   pure def <move>_guard(t: Row, i: In, c: Ctx): bool   a chain of require(condition, sentence), or `true`
//   pure def <move>_apply(t: Row, i: In, c: Ctx): Move[Row, Do, Msg, Ask]  { next: ..., follow: [ ... ] }
//                                                        `follow` may be `if (c) [ ... ] else [ ... ]`, where `c` reads only
//                                                        the status the move leaves, by == and != against the record's
//                                                        statuses, with and, or and not: `t.status` when the move leaves
//                                                        it as it is, or else a `val` the move's `next` gives its status
//                                                        A first move takes (i: In, c: Ctx). A record that owns children takes
//                                                        the generated `v: View` in place of `t`, with `v.id`, `v.self` and
//                                                        one `v.<child module>_rows` per child type it imports; a child
//                                                        may take one too, of its parent and siblings it imports and of
//                                                        its own type's records in its group, itself among them, as
//                                                        `v.<own module>_rows`, whose keys `v.id` is never compared with
//                                                        (decision 164 (s)), and read its parent as
//                                                        `v.<parent>_rows.get(parent_of(v.id))`.
//   pure val marks: List[Mark]                           what its fields and moves carry beyond their types
//   pure val initial: { ... }                            literal values for a record that has none yet
//   pure val timers: List[TimerDecl]                     the one timer kind; `WaitFromRecord` reads <timer>_wait(t: Row): Millis
//   pure val status_timers: List[StatusTimer[Status]]    the same kind declared on a status, which no `follow` names: the
//                                                        step arms it in the commit that moves a record into `while_in`
//                                                        and cancels it in the one that moves it out
//   pure val wire_names: List[WireName]                  a wire name where Quint or this library refuses the Quint name
//   val <rule>: bool = rule(condition, sentence)         or rule_proved, leads_to, leads_to_by, each_leads_to,
//                                                        each_leads_to_by, over the generated tables,
//                                                        or policy_rule, in the policy's own terms
//   pure def <rule>(before: Row, after: Row): bool = step_rule(condition, sentence)
//   pure def, pure val                                   helpers, inlined under the work budget (S-TENANT-06)
//   type                                                 records, sums and aliases over int, bool, str, Set, List, ->
//
// A move is named by its record type and its name, as the URL `<Set>('<id>')/App.<Action>` carries them, so each record module's
// moves are its own and two modules may each declare a move of one name. A form that names a move of its own module, an
// `Intent`'s or an `ArmTimer`'s value, a path, a timer's `fires` or a mark's `move`, names that module's. A form that names
// another module's move, by its value in `Msg` or by its Quint name in a route or a statement, names the one record module that
// declares a move of that Quint name, or for a `Make` and a statement the record type it names, and is refused where two do.
//
// The forms of the app module, all optional:
//   pure val imports: List[ImportDecl]     pure val integrations: List[IntegrationDecl]         pure val modules: List[ModuleDecl]
//   pure val converters: List[ConverterDecl]   pure val groups: List[str]         pure val roles: List[str]
//   pure val statements: List[Statement]   pure val limits: List[LimitDecl]       pure val templates: List[TemplateUse]
//   pure val agent_kinds: List[str]        the agent kinds the app names, each read by `agent_kind_is` or `CallerAgentOfKind`
//   pure val short_lived_replies: List[ShortLivedReply]    a destination's replies or a module's answers, by its name
//   pure val parents: List[str]            the hash of each bundle this one follows, which the authoring tool writes
//
// The accepted subset is exactly what those forms need, and these closed operators. Everything else is refused at its first
// use, with a reason naming it and its line and column. v2's generator writes the rest of the file into the part between its two
// marker lines: record tables, action templates and the wrapper Quint's simulator runs. The loader regenerates that part and
// refuses any difference.
module temper {
  pure val temper_closed_operators: List[str] = [
    "and", "or", "not", "implies", "iff", "eq", "neq", "if", "match",
    "iadd", "isub", "imul", "idiv", "imod", "iuminus", "ilt", "ilte", "igt", "igte",
    "Set", "contains", "in", "union", "intersect", "exclude", "subseteq", "size", "filter", "map", "forall", "exists", "fold",
    "List", "nth", "append", "concat", "head", "tail", "length", "select", "foldl",
    "Map", "keys", "get", "put", "set", "setBy", "mapBy", "field", "with",
    "after", "between", "milliseconds", "seconds", "minutes", "hours", "whole_days",
    "format", "as_text", "child_id", "parent_of", "person_of", "acting_for", "own_id", "sender", "created_at", "updated_at", "cron_next", "minted_id",
    "digest", "utc_year", "utc_month", "utc_day", "utc_hour", "utc_minute", "utc_second", "utc_weekday",
    "is_person", "is_agent", "is_app", "is_platform", "is_anonymous", "agent_kind_is",
    "by_request", "by_timer", "by_intent", "by_message", "by_module_answer", "by_effect_answer",
    "require", "rule", "rule_proved", "step_rule", "leads_to", "leads_to_by", "each_leads_to", "each_leads_to_by", "policy_rule",
  ]

  // ---- Small values

  /// A value that may be missing. An input key of this type may be left out, meaning None (S-IR-06).
  type Opt[a] = Some(a) | None

  pure def is_some(o: Opt[a]): bool = match o {
    | Some(_) => true
    | None => false
  }

  pure def or_else(o: Opt[a], otherwise: a): a = match o {
    | Some(x) => x
    | None => otherwise
  }

  /// What a personal field holds: its value, or once its owner is erased, the erased value (S-LOG-08).
  type Personal[a] = PersonalValue(a) | ErasedValue

  pure def larger(a: int, b: int): int = if (a >= b) a else b
  pure def smaller(a: int, b: int): int = if (a <= b) a else b
  pure def minus_stop_at_zero(a: int, b: int): int = if (a >= b) a - b else 0

  /// For an action that takes no input, a record that sends no message and one that asks nothing.
  type NoInput = | Nothing
  type NoMsgs = | NoMessageSent
  type NoAsks = | NoAskMade

  // ---- Time: a moment and a count of milliseconds, each a type of its own in v2 and integers to Quint.

  type Time = int
  type Millis = int

  pure def milliseconds(n: int): Millis = n
  pure def seconds(n: int): Millis = n * 1000
  pure def minutes(n: int): Millis = n * 60 * 1000
  pure def hours(n: int): Millis = n * 60 * 60 * 1000
  pure def whole_days(n: int): Millis = n * 24 * 60 * 60 * 1000
  pure def after(t: Time, d: Millis): Time = t + d
  pure def between(a: Time, b: Time): Millis = if (a <= b) b - a else a - b
  /// A cron timer's next time after a moment: a pure function the kernel computes, opaque like format.
  pure def cron_next(timer: str, moment: Time): Time = moment
  /// A record's two times, which the kernel keeps from the commit's time. No field takes their names.
  pure def created_at(r: a): Time = 0
  pure def updated_at(r: a): Time = 0

  // ---- Ids: opaque. They are stored, sent and compared for equality, and nothing else.

  type Id = IdOf(List[str])
  /// An id in another app, which the sender can only store and send. `type Foreign_<alias> = ForeignId` qualifies it.
  type ForeignId = ForeignIdOf(str)
  /// A child's id, from its parent's and a part. The id type's one constructor.
  pure def child_id(parent: Id, part: str): Id = match parent {
    | IdOf(path) => IdOf(path.append(part))
  }
  /// A child's parent's id, only a key of its parent's table or an `IntentOnChild`'s `child` (decision 204 (c)).
  pure def parent_of(id: Id): Id = match id {
    | IdOf(path) => IdOf(path.slice(0, path.length() - 1))
  }
  pure def child_of(key: Id, parent: Id): bool = match key {
    | IdOf(path) => match parent {
      | IdOf(prefix) => path.length() == prefix.length() + 1 and path.slice(0, prefix.length()) == prefix
    }
  }

  /// What a blob field holds: the hash and size of its bytes, which the kernel computes.
  type Blob = BlobOf({ hash: str, size: int })
  /// Bytes as they are, which need not be text: what crosses into a module as an HTTP body or a key.
  type Bytes = BytesOf(List[int])

  // ---- Who acts, and why. Only the kernel builds these: a spec reads them through the operators below.

  type User = UserOf(str)
  type Principal =
    | Person(User)
    | AgentFor({ agent: str, person: User, kind: Opt[str] })
    | FromApp(str)
    | ThePlatform
    | Nobody
  type Cause = ByRequest | ByTimer | ByIntent | ByMessage | ByModuleAnswer | ByEffectAnswer
  /// What every guard and apply receives besides the record and the input. `now` is the commit's own time.
  type Ctx = { now: Time, principal: Principal, cause: Cause }

  pure def person_of(p: Principal): User = match p {
    | Person(u) => u
    | AgentFor(a) => a.person
    | _ => UserOf("")
  }
  pure def acting_for(c: Ctx): User = person_of(c.principal)
  /// The id of the move's own record, typed as an id of its type: the record a first move makes, or the one a later move is
  /// on. Only a make's `id` may read it, and reads it as it is, so a record of another type is made under the sender's own
  /// id, typed (S-IR-02, S-WORK-05, decisions 164 (s) and 191 (p)). A message's input never holds it: its receiver reads
  /// `sender(c)` (decision 191 (j)). The kernel knows the id, and in Quint this is a stand-in, opaque as `format` is
  /// (S-VERIFY-05).
  pure def own_id(c: Ctx): Id = IdOf(["r0"])
  /// The record whose message the move takes, as an id it can send its answer to: the kernel hands it from the message it
  /// delivered, as it hands `now`, so the sender writes nothing and nobody can forge it (S-WORK-05, decision 191 (j)). Only
  /// a move a message caused has one, and the loader lets only such a move read it: one of an action some message or make
  /// of the app names, published to no other app and taken as no follow-on's path, and only past a guard link that is
  /// `require(by_message(c), ...)`. A message to it runs an action of the type of every record that sends this move one.
  /// In Quint this is a stand-in, opaque as `format` is (S-VERIFY-05).
  pure def sender(c: Ctx): Id = IdOf(["r0"])
  pure def is_person(c: Ctx): bool = match c.principal { | Person(_) => true | _ => false }
  pure def is_agent(c: Ctx): bool = match c.principal { | AgentFor(_) => true | _ => false }
  pure def is_app(c: Ctx): bool = match c.principal { | FromApp(_) => true | _ => false }
  pure def is_platform(c: Ctx): bool = match c.principal { | ThePlatform => true | _ => false }
  pure def is_anonymous(c: Ctx): bool = match c.principal { | Nobody => true | _ => false }
  /// Is the caller an agent known to be of this kind? A kind comes from a verified claim, and only if the caller's issuer's
  /// binding lists it. So a person has none, and neither has an agent whose claim names no kind or one its binding doesn't
  /// list, and for each of them this is false. It takes a kind by its literal name, which `agent_kinds` must declare. A
  /// condition may read it only where its being true lets more through (S-AUTH-08): `not(agent_kind_is(c, k))` in a guard
  /// or a permit, or `agent_kind_is(c, k)` in a forbid's condition, would let a caller whose kind is unknown past what
  /// stops one of that kind, and the loader refuses both. To forbid a kind, a statement names it: `CallerAgentOfKind(k)`.
  pure def agent_kind_is(c: Ctx, kind: str): bool = match c.principal { | AgentFor(a) => a.kind == Some(kind) | _ => false }
  pure def by_request(c: Ctx): bool = c.cause == ByRequest
  pure def by_timer(c: Ctx): bool = c.cause == ByTimer
  pure def by_intent(c: Ctx): bool = c.cause == ByIntent
  pure def by_message(c: Ctx): bool = c.cause == ByMessage
  pure def by_module_answer(c: Ctx): bool = c.cause == ByModuleAnswer
  pure def by_effect_answer(c: Ctx): bool = c.cause == ByEffectAnswer
  /// A make's `id` left to the kernel, which mints it at the sender's commit: a digest of the sending record's type and
  /// id, the commit's key, its position in that record's log and the make's step, so a replay or a retry makes the same
  /// record and two makes of one move two records, and the commit stores it with the made type (S-WORK-05, S-COMMIT-04,
  /// decisions 174 and 191 (p)). Only a make's `id` may say it, as it is. In Quint this is a stand-in, opaque as
  /// `format` is (S-VERIFY-05).
  pure def minted_id(c: Ctx): Id = IdOf(["minted"])

  // ---- Text: only the format function builds text from values, and a rule that reads such text is refused.

  /// The template with each {} filled from `args` in the kernel. In Quint it returns the template.
  pure def format(template: str, args: List[str]): str = template
  /// A value as text, for `format`.
  pure def as_text(v: a): str = "{}"
  /// The lower-case hex of a text's SHA-256, in the kernel's own code and opaque like `format`. In Quint it returns the text.
  pure def digest(text: str): str = text

  // ---- A time's parts in UTC: in the kernel's own code and opaque like `format`, so in Quint each is a stand-in.

  pure def utc_year(t: Time): int = 1970
  pure def utc_month(t: Time): int = 1
  pure def utc_day(t: Time): int = 1
  pure def utc_hour(t: Time): int = 0
  pure def utc_minute(t: Time): int = 0
  pure def utc_second(t: Time): int = 0
  /// 1 for Monday to 7 for Sunday.
  pure def utc_weekday(t: Time): int = 4

  // ---- Guards and rules

  /// One link of a guard. Quint sees `condition`; v2 keeps the sentence and shows it when the link refuses a move.
  pure def require(condition: bool, sentence: str): bool = condition

  /// A rule over the generated tables, with its sentence.
  pure def rule(condition: bool, sentence: str): bool = condition
  /// An agent's helper facts and proof steps, part of the spec and inside its hash.
  type ProofNote =
    | HelperFact({ name: str, holds: bool })
    | ProofStep({ claim: bool, cites: List[str] })
  pure def rule_proved(condition: bool, sentence: str, notes: List[ProofNote]): bool = condition
  /// A pure value over one actor's records before and after one move, checked on every move.
  pure def step_rule(condition: bool, sentence: str): bool = condition
  /// From any state where `when` holds, `later` eventually does. Data to Quint; the small checker proves it.
  pure def leads_to(when: bool, later: bool, sentence: str): bool = true
  pure def leads_to_by(when: bool, later: bool, outline: List[bool], sentence: str): bool = true
  /// From any state where `when` holds of a record of a table, `later` eventually holds of that record. Each reads that
  /// one record alone, so it is one actor's; `outline` gives the states of a record it passes through on the way, as a
  /// list. Data to Quint; the small checker proves it.
  pure def each_leads_to(table: k -> r, when: (r) => bool, later: (r) => bool, sentence: str): bool = true
  pure def each_leads_to_by(table: k -> r, when: (r) => bool, later: (r) => bool, outline: (r) => List[bool], sentence: str): bool = true
  /// `p` holds of every record of a table. Reading only that one record, this is a single-record rule.
  pure def every(table: k -> r, p: (r) => bool): bool = table.keys().forall(id => p(table.get(id)))
  pure def every_pair(one: j -> r, two: k -> s, p: (r, s) => bool): bool =
    one.keys().forall(i => two.keys().forall(j => p(one.get(i), two.get(j))))
  pure def every_two(table: k -> r, p: (r, r) => bool): bool =
    table.keys().forall(one => table.keys().forall(two => one == two or p(table.get(one), table.get(two))))

  // ---- What one move returns: the record after the move, every field computed from the record before it, and its follow-ons.

  /// The moves a typed outcome goes on to, each by its action's name.
  type Paths = { applied: Opt[str], failed: Opt[str], unknown: Opt[str], refused: Opt[str] }
  pure val no_paths: Paths = { applied: None, failed: None, unknown: None, refused: None }
  /// The moves a module call's outcome goes on to: for each outcome an ordered list of candidate moves, by their
  /// actions' names, and the first whose guard holds over the result is taken (S-MODULE-06). An empty list moves nothing.
  type ModulePaths = { applied: List[str], failed: List[str], unknown: List[str], refused: List[str] }
  pure val no_module_paths: ModulePaths = { applied: [], failed: [], unknown: [], refused: [] }

  /// What a grant gives (S-POLICY-03).
  type Grantable =
    | GrantGroup(str)
    | GrantRole(str)
    | GrantClass(str)
    | GrantKeyUse({ mod: str, destination: str })
    | GrantOwnership
    | GrantApprover
  type GrantChange = { holder: User, what: Grantable, scope: Opt[str], expiry: Opt[Time], budget: Opt[int], paths: Paths }

  /// `a` is this record's move values, `m` the values naming another record's or app's actions, `q` what it asks.
  /// A make names a root record type by its wire name, the new record's id, typed: the maker's own id, `own_id(c)`, or one
  /// the kernel mints, `minted_id(c)`, and nothing else (decision 191 (p)), and that type's initial action as `msg`. Made if missing, a record that is there already is left as it is,
  /// and the sender goes on by its applied path. One id may name a record of each type. A message if any goes only
  /// while `to` holds an id, read on the records before the move, to the record it names; with none it goes nowhere. An
  /// `IntentOnChild` is a later move on another record of the move's entity group, its parent's by `parent_of(v.id)`.
  type Follow[a, m, q] =
    | Intent(a)
    | IntentOnChild({ child: Id, msg: m })
    | SendToRecord({ to: Id, msg: m, paths: Paths })
    | SendToRecordIfAny({ to: Opt[Id], msg: m, paths: Paths })
    | SendToApp({ alias: str, msg: m, foreign_id: Opt[ForeignId], paths: Paths })
    | ArmTimer({ timer: str, input: a })
    | CancelTimer(str)
    | CallOutside({ destination: str, request: q, paths: Paths })
    | RunModule({ mod: str, input: q, paths: ModulePaths })
    | GiveGrant(GrantChange)
    | TakeGrant(GrantChange)
    | Make({ record: str, id: Id, msg: m, paths: Paths })
    | MakeIfMissing({ record: str, id: Id, msg: m, paths: Paths })

  type Move[r, a, m, q] = { next: r, follow: List[Follow[a, m, q]] }

  // ---- Declarations of a record module

  type RecordDecl = { name: str, status: str }
  /// `Imported` is an initial action that brings a record in from another system, one per record type, taking the times
  /// it moved first and last and entered its status as `first_at`, `last_at` and `entered_at`, each a Time (S-EVOLVE-05).
  type From[s] = Statuses(List[s]) | FirstMove | Opening(List[s]) | Imported
  type MoveDecl[s] = { name: str, from: From[s] }
  type WireName = { quint: str, wire: str }

  type SpecValue = SpecInt(int) | SpecText(str) | SpecBool(bool)

  type Mark =
    | Indexed(str)
    | ServerDerived(str)
    | PersonalTo({ field: str, owner: str })
    | ElementsOwnedBy({ field: str, owners: str })
    | ThirdParty({ field: str, owner: Opt[str], destroyed_by: Opt[str] })
    | ShortLived({ field: str, destroyed_by: Opt[str], expires_after: Opt[Millis] })
    | KeepsTextForm(str)
    | FieldSays({ field: str, says: str })
    | StatusSays({ status: str, says: str })
    | Superstate({ name: str, statuses: List[str] })
    | AlternateId({ name: str, fields: List[str] })
    | ChildOf(str)
    | MoveSays({ move: str, says: str })
    | Published(str)
    | KeyFromPrincipal({ move: str, key: str })
    | KeyActingFor({ move: str, key: str })
    | KeyCommitTime({ move: str, key: str })
    | KeyStoredBytes({ move: str, key: str })
    | KeyFromSpec({ move: str, key: str, value: SpecValue })

  type TimerWhen = WaitFor(Millis) | WaitFromRecord | CronAt({ schedule: str, zone: str })
  type TimerDecl = { name: str, fires: str, when: TimerWhen }
  /// While a record is in `while_in`, `after` from the commit that moved it there, its move `fires` runs, with no input.
  /// A move from that status back to itself leaves the timer as it is (S-WORK-01).
  type StatusTimer[s] = { name: str, while_in: s, after: Millis, fires: str }

  // ---- Declarations of the app module

  /// A published input's shape names a type of the app module, written by value (S-TENANT-02).
  type PublishedDecl = { move: str, shape: str, personal: List[str] }
  type ImportDecl = { alias: str, app: str, published: List[PublishedDecl] }

  type UrlScheme = PlainHttp | SecureHttp
  type StreamForm = DeltasInServerSentEvents | DeltasInNewlineJson
  type Reach =
    | ReachEndpoint({ scheme: UrlScheme, host: str, port: int, path_prefix: str, streamed: Opt[StreamForm] })
    | ReachService({ service: str, tool: str })
  /// An integration's plain parameters for its middleware, such as the header a key goes in: never a secret.
  type IntegrationParam = { name: str, value: str }
  /// `middleware` names a `SigningModule` every call here goes through at send time, `params` what it is handed in the
  /// clear, and `keys` the `Secret`s it alone is handed the values of; a destination with no middleware names neither.
  type DestinationDecl = {
    name: str, deadline: Millis, honours_keys: bool, may_carry_personal_data: bool, keeps_keys_for: Opt[Millis],
    status_query: Opt[str], at_most_once: bool, reach: Reach, middleware: Opt[str], params: List[IntegrationParam], keys: List[str],
  }
  /// Where a value sits in a webhook's delivery: a header by its name, or a value of its JSON body by its pointer.
  type HookPart = FromHeader(str) | FromBody(str)
  type HookDigest = HmacSha256 | HmacSha1
  /// A route's verifier is of the kernel's closed set: `SignedBody` is an HMAC of the raw body in the key's header,
  /// after `prefix`, with the signed time where the scheme has one; `SharedToken` is the header's whole value.
  type VerifierDecl =
    | SignedBody({ digest: HookDigest, prefix: str, signed_time: Opt[HookPart] })
    | SharedToken
  type HookIs = { part: HookPart, is: str }
  type HookInput = { field: str, part: HookPart }
  /// `move` names a move of any record module, as a statement does. The first move whose `when` all hold runs.
  type HookMove = { when: List[HookIs], move: str, id: HookPart, inputs: List[HookInput] }
  /// `key` names a `Secret`, which the verifier reads from the delivery's `header`. `event_id` names one delivery, or the
  /// body's digest does when it is `None`.
  type IntegrationDecl =
    | Route({ name: str, path: str, verifier: VerifierDecl, key: str, header: str, event_id: Opt[HookPart], moves: List[HookMove] })
    | Secret({ name: str })
    | Destination(DestinationDecl)

  /// Legacy declarations for deployed specs using `pure val doors: List[DoorDecl]`.
  type DoorParam = IntegrationParam
  type DoorDecl =
    | RouteDoor({ name: str, path: str, verifier: VerifierDecl, key: str, header: str, event_id: Opt[HookPart], moves: List[HookMove] })
    | KeyDoor({ name: str })
    | DestinationDoor(DestinationDecl)

  /// `input` and `answer` name types of the app module. A constraint names a pure def of one parameter, the answer.
  type ConstraintDecl = { holds: str, must_never_fail: bool }
  /// A `SigningModule` is middleware, whose `input` and `answer` are the kernel's and left "".
  type ModuleForm = PureModule | CallingModule(List[str]) | SigningModule
  type ModuleDecl = {
    name: str, source_hash: str, form: ModuleForm, input: str, answer: str, constraints: List[ConstraintDecl],
  }

  /// `of` names a destination or a module, whose replies are sealed under a key a move or an expiry destroys.
  type ShortLivedReply = { of: str, destroyed_by: Opt[str], expires_after: Opt[Millis] }

  /// `by` names a pure def of one parameter in the record's module: the old record, giving this version's fields.
  type ConverterDecl = { record: str, from_version: str, by: str }

  type Decide = Permit | Forbid
  /// `CallerAgentOfKind` is an agent of this kind. A permit holds only for an agent known to be of it. A forbid holds as well
  /// for an agent whose kind is unknown, which could be this one. Neither holds for a caller who is no agent.
  type WhoDecl =
    | CallerPerson
    | CallerAgent
    | CallerAgentOfKind(str)
    | CallerApp
    | CallerPlatform
    | CallerAnonymous
    | CallerHook
    | InGroup(str)
    | HasRole(str)
    | ImportedApp(str)
    | AppOwners
  type ReadsDecl = AllFields | OnlyFields(List[str])
  /// What the kernel keeps for an app. A statement may name these, and no bundle declares them.
  type AppPart = AppGrants | AppEventStream | AppPendingWork | AppVaultKeys | AppStatus | AppCommits
  /// A change to an app, each a journaled move of its control actor. A statement may name these, and no bundle declares them.
  type AppChange =
    | AppPropose
    | AppDeploy
    | AppGiveGrant
    | AppTakeGrant
    | AppReadProposals
    | AppSetApprover
    | AppSetEnvelope
    | AppSetStandingPolicy
    | AppHold
    | AppRename
    | AppDelete
    | AppWriteVaultKey
  type WhatDecl =
    | MovesOf({ record: str, moves: List[str] })
    | ReadsOf({ record: str, fields: ReadsDecl })
    | ReadsOfApp(AppPart)
    | ChangesOfApp(AppChange)
  /// A condition names a pure def of (t: Row, c: Ctx) in the record's module, so a statement of ReadsOfApp or ChangesOfApp
  /// has none.
  type WhenDecl = Always | WhenHolds(str)
  type Statement = { decide: Decide, who: WhoDecl, what: WhatDecl, when: WhenDecl }
  /// What the policy itself must decide for this caller, whatever else its statements say. Data to Quint.
  pure def policy_rule(who: WhoDecl, what: WhatDecl, decide: Decide, sentence: str): bool = true

  type LimitDecl =
    | ModuleFuelLimit({ mod: str, fuel: int })
    | ModuleMemoryLimit({ mod: str, bytes: int })
    | ModuleCallsLimit({ mod: str, calls: int })
    | ChainBoundLimit(int)
    | BlobSizeLimit({ record: str, field: str, bytes: int })

  /// A template's text is pasted in under a local prefix the authoring tool owns. This keeps its hash, which the sheet shows.
  type TemplateUse = { prefix: str, hash: str }

  // ---- What only the generated part calls

  /// The children of one parent, out of a child type's table.
  pure def children_of(table: Id -> r, parent: Id): Id -> r =
    table.keys().filter(key => child_of(key, parent)).mapBy(key => table.get(key))
  /// A record type's table, of the records in the entity group of the record this id names.
  pure def in_group(table: Id -> r, id: Id): Id -> r = match id {
    | IdOf(path) => table.keys().filter(key => match key { | IdOf(at) => at.head() == path.head() }).mapBy(key => table.get(key))
  }
  /// Whether an id names as many parents as its record type has, which a record of a child type is made only under, as
  /// the step makes it.
  pure def names_its_parents(id: Id, parents: int): bool = match id { | IdOf(path) => path.length() > parents }
  /// A child type's table, with what a move left of one parent's children written over it.
  pure def written_over(table: Id -> r, later: Id -> r): Id -> r =
    later.keys().fold(table, (so_far, key) => so_far.put(key, later.get(key)))
  // What the wrapper picks from for Quint's simulator, and nothing else can name.
  pure val wrapper_ids: Set[Id] = Set(IdOf(["r0"]), IdOf(["r1"]))
  pure val wrapper_start: Time = 0
  pure val wrapper_times: Set[Time] = Set(0, 1000)
  pure val wrapper_spans: Set[Millis] = Set(0, 1000)
  pure val wrapper_users: Set[User] = Set(UserOf("p0"), UserOf("p1"))
  pure val wrapper_blobs: Set[Blob] = Set(BlobOf({ hash: "h0", size: 1 }))
  pure val wrapper_foreign_ids: Set[ForeignId] = Set(ForeignIdOf("x0"))
  pure val wrapper_people: Set[Principal] =
    Set(Person(UserOf("p0")), AgentFor({ agent: "a0", person: UserOf("p0"), kind: None }), FromApp("x0"), ThePlatform, Nobody)
  /// The same, with an agent of each kind the app declares.
  pure def wrapper_people_of(kinds: Set[str]): Set[Principal] =
    wrapper_people.union(kinds.map(kind => AgentFor({ agent: "a0", person: UserOf("p0"), kind: Some(kind) })))
}
"#;
