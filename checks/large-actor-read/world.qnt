// A world and its children, shaped as a large deployed app's is: hundreds of child records of four types in its
// own log, each made by a move of the world that names it in one of the world's sets, then moved on its own. Only the
// authored part is here: the check writes the marked part as an authoring tool would, and then the one loader reads it.
module event_record {
  import temper.* from "./temper"

  type EventNodeId = Id
  type Status = Open | Resolved
  type Row = { status: Status, part: str, name: str, states: List[str], probs_bp: List[int], prior_bp: List[int], source: str }
  type Msg = NoMsgs
  type Ask = NoAsks

  pure val record: RecordDecl = { name: "EventNode", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "resolve", from: Statuses([Open]) },
  ]
  pure val marks: List[Mark] = [ChildOf("World")]

  pure def resolve_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def resolve_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Resolved }, follow: [] }
}

module edge_record {
  import temper.* from "./temper"

  type CausalEdgeId = Id
  type Status = Active | Dropped
  type Row = { status: Status, part: str, from_event: str, to_event: str, probs_bp: List[int], value_bp: int, n_obs: int, ticker: str }
  type Msg = NoMsgs
  type Ask = NoAsks
  type RecalibrateIn = { n_obs: int, value_bp: int }

  pure val record: RecordDecl = { name: "CausalEdge", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "recalibrate", from: Statuses([Active]) },
  ]
  pure val marks: List[Mark] = [ChildOf("World")]

  pure def recalibrate_guard(t: Row, i: RecalibrateIn, c: Ctx): bool = require(i.n_obs >= 0, "An edge's observations are never below zero.")
  pure def recalibrate_apply(t: Row, i: RecalibrateIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, n_obs: i.n_obs, value_bp: i.value_bp },
    follow: [],
  }
}

module run_record {
  import temper.* from "./temper"

  type SimRunId = Id
  type Status = Rolled | Archived
  type Row = {
    status: Status, part: str, graph_digest: str, seed_count: int, mass_ppb: int,
    tickers: List[str], mean_q_shifts_bp: List[int], mean_p_shifts_bp: List[int], prior_shifts_bp: List[int],
    sigs: List[int], sig_mass_ppb: List[int], sig_q_shifts_bp: List[int], sig_p_shifts_bp: List[int],
  }
  type Msg = NoMsgs
  type Ask = NoAsks

  pure val record: RecordDecl = { name: "SimRun", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "archive", from: Statuses([Rolled]) },
  ]
  pure val marks: List[Mark] = [ChildOf("World")]

  pure def archive_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def archive_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Archived }, follow: [] }
}

module play_record {
  import temper.* from "./temper"

  type PlayId = Id
  type Status = Proposed | Priced
  type Row = {
    status: Status, part: str, ticker: str, contract: str, sim_run: str, strike_c: int, spot_c: int, bid_c: int, ask_c: int,
    upside_c: int, downside_c: int, risk_c: int, ev_c: int, win_bp: int, spread_bp: int, entry_iv_bp: int, exit_iv_bp: int,
    kelly_star_bp: int, kelly_exec_bp: int, peak_ev_c: int, prices: int,
    cp_days: List[int], cp_ev_c: List[int], proj_p10_c: List[int], proj_p50_c: List[int], proj_p90_c: List[int],
    branch_q_shift_bp: List[int], branch_mass_ppb: List[int], why: str,
  }
  type Msg = NoMsgs
  type Ask = NoAsks
  type PriceIn = { ev_c: int, win_bp: int, proj_p50_c: List[int], why: str }

  pure val record: RecordDecl = { name: "Play", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "price", from: Statuses([Proposed, Priced]) },
  ]
  pure val marks: List[Mark] = [ChildOf("World")]

  pure def price_guard(t: Row, i: PriceIn, c: Ctx): bool = require(i.win_bp >= 0, "A play's win rate is never below zero.")
  pure def price_apply(t: Row, i: PriceIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, status: Priced, ev_c: i.ev_c, win_bp: i.win_bp, proj_p50_c: i.proj_p50_c, why: i.why, prices: t.prices + 1 },
    follow: [],
  }
}

module world_record {
  import temper.* from "./temper"
  import event_record as event_record
  import edge_record as edge_record
  import run_record as run_record
  import play_record as play_record

  type WorldId = Id
  type Status = Drafting | Debated
  type Row = {
    status: Status, title: str, evolves: int, persona_sim: str,
    events: Set[str], event_list: List[str], edges: Set[str], edge_list: List[str], sim_runs: Set[str], plays: Set[str],
    debated_tickers: List[str],
  }
  type Msg = NoMsgs
  type Ask = NoAsks
  type OpenIn = { title: str }
  type PartIn = { part: str }
  type DebatedIn = { persona_sim: str, debated_tickers: List[str] }

  pure val record: RecordDecl = { name: "World", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "open", from: FirstMove },
    { name: "debated", from: Statuses([Drafting, Debated]) },
    { name: "add_event", from: Statuses([Drafting, Debated]) },
    { name: "add_edge", from: Statuses([Drafting, Debated]) },
    { name: "record_sim_run", from: Statuses([Drafting, Debated]) },
    { name: "propose_play", from: Statuses([Drafting, Debated]) },
  ]

  pure def fresh(parts: Set[str], part: str): bool = part != "" and not(parts.contains(part))

  pure def open_guard(i: OpenIn, c: Ctx): bool = require(i.title != "", "A world has a title.")
  pure def open_apply(i: OpenIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: {
      status: Drafting, title: i.title, evolves: 0, persona_sim: "",
      events: Set(), event_list: [], edges: Set(), edge_list: [], sim_runs: Set(), plays: Set(), debated_tickers: [],
    },
    follow: [],
  }
  pure def debated_guard(v: View, i: DebatedIn, c: Ctx): bool = true
  pure def debated_apply(v: View, i: DebatedIn, c: Ctx): Move[View, Do, Msg, Ask] = {
    next: {
      ...v,
      self: { ...v.self, status: Debated, evolves: v.self.evolves + 1, persona_sim: i.persona_sim, debated_tickers: i.debated_tickers },
    },
    follow: [],
  }
  pure def add_event_guard(v: View, i: PartIn, c: Ctx): bool = require(fresh(v.self.events, i.part), "A new event.")
  pure def add_event_apply(v: View, i: PartIn, c: Ctx): Move[View, Do, Msg, Ask] = {
    next: {
      ...v,
      self: { ...v.self, events: v.self.events.union(Set(i.part)), event_list: v.self.event_list.append(i.part) },
      event_record_rows: v.event_record_rows.put(child_id(v.id, i.part), {
        status: event_record::Open, part: i.part, name: "an event of the world", states: ["yes", "no"],
        probs_bp: [5500, 4500], prior_bp: [5000, 5000], source: "a researcher's reading of the news",
      }),
    },
    follow: [],
  }
  pure def add_edge_guard(v: View, i: PartIn, c: Ctx): bool = require(fresh(v.self.edges, i.part), "A new edge.")
  pure def add_edge_apply(v: View, i: PartIn, c: Ctx): Move[View, Do, Msg, Ask] = {
    next: {
      ...v,
      self: { ...v.self, edges: v.self.edges.union(Set(i.part)), edge_list: v.self.edge_list.append(i.part) },
      edge_record_rows: v.edge_record_rows.put(child_id(v.id, i.part), {
        status: edge_record::Active, part: i.part, from_event: "e0", to_event: "e1", probs_bp: [6000, 4000],
        value_bp: 120, n_obs: 3, ticker: "NVDA",
      }),
    },
    follow: [],
  }
  pure def record_sim_run_guard(v: View, i: PartIn, c: Ctx): bool = require(fresh(v.self.sim_runs, i.part), "A new run.")
  pure def record_sim_run_apply(v: View, i: PartIn, c: Ctx): Move[View, Do, Msg, Ask] = {
    next: {
      ...v,
      self: { ...v.self, sim_runs: v.self.sim_runs.union(Set(i.part)) },
      run_record_rows: v.run_record_rows.put(child_id(v.id, i.part), {
        status: run_record::Rolled, part: i.part, graph_digest: "sha256:4f1c0e9b7a2d3c5e6f8091a2b3c4d5e6f708192a3b4c5d6e7f8091a2b3c4d5e",
        seed_count: 64, mass_ppb: 999000000,
        tickers: ["NVDA", "AMD", "TSM", "AVGO", "MSFT", "GOOGL"],
        mean_q_shifts_bp: [12, -4, 33, 7, -18, 2], mean_p_shifts_bp: [10, -6, 31, 5, -20, 1], prior_shifts_bp: [0, 0, 0, 0, 0, 0],
        sigs: [1, 2, 3, 4, 5, 6, 7, 8], sig_mass_ppb: [125000000, 125000000, 125000000, 125000000, 125000000, 125000000, 125000000, 125000000],
        sig_q_shifts_bp: [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45, 46, 47, 48],
        sig_p_shifts_bp: [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45, 46, 47, 48],
      }),
    },
    follow: [],
  }
  pure def propose_play_guard(v: View, i: PartIn, c: Ctx): bool = require(fresh(v.self.plays, i.part), "A new play.")
  pure def propose_play_apply(v: View, i: PartIn, c: Ctx): Move[View, Do, Msg, Ask] = {
    next: {
      ...v,
      self: { ...v.self, plays: v.self.plays.union(Set(i.part)) },
      play_record_rows: v.play_record_rows.put(child_id(v.id, i.part), {
        status: play_record::Proposed, part: i.part, ticker: "NVDA", contract: "NVDA 2027-01-15 C 150", sim_run: "r0",
        strike_c: 15000, spot_c: 14210, bid_c: 1210, ask_c: 1250, upside_c: 4200, downside_c: -1250, risk_c: 1250,
        ev_c: 310, win_bp: 4200, spread_bp: 320, entry_iv_bp: 5200, exit_iv_bp: 4800, kelly_star_bp: 800,
        kelly_exec_bp: 200, peak_ev_c: 900, prices: 0,
        cp_days: [1, 3, 5, 8, 13, 21, 34, 55], cp_ev_c: [10, 30, 50, 80, 130, 210, 340, 550],
        proj_p10_c: [14000, 13800, 13600, 13400, 13200, 13000, 12800, 12600],
        proj_p50_c: [14210, 14300, 14400, 14500, 14600, 14700, 14800, 14900],
        proj_p90_c: [14500, 14800, 15100, 15400, 15700, 16000, 16300, 16600],
        branch_q_shift_bp: [1, 2, 3, 4, 5, 6, 7, 8], branch_mass_ppb: [125000000, 125000000, 125000000, 125000000, 125000000, 125000000, 125000000, 125000000],
        why: "Proposed from the world's newest multi-seed run, its catalyst inside expiry.",
      }),
    },
    follow: [],
  }
}

module world {
  import temper.* from "./temper"
  import world_record as world_record
  import event_record as event_record
  import edge_record as edge_record
  import run_record as run_record
  import play_record as play_record

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "World", moves: ["open", "debated", "add_event", "add_edge", "record_sim_run", "propose_play"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "EventNode", moves: ["resolve"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "CausalEdge", moves: ["recalibrate"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "SimRun", moves: ["archive"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Play", moves: ["price"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "World", fields: AllFields }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "EventNode", fields: AllFields }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "CausalEdge", fields: AllFields }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "SimRun", fields: AllFields }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Play", fields: AllFields }), when: Always },
  ]
}
