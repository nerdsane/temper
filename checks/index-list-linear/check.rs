//! `checks/49-index-list-linear` (S-READ-02, S-READ-04): an index actor's cold reload (`IndexView::read`) and filtered
//! list/count (`run_list`) stay near-linear in the number of indexed records instead of going quadratic in `SortedMap`,
//! while keeping identical rows, totals, cursors, ordering, and events across a cold reload.
//!
//! Exit 1 means the scaling or list-correctness invariant broke; exit 2 means the check could not run.

use std::collections::BTreeMap;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Effect, Sources, Target};
use temper_ir::kinds::expr::Expr;
use temper_ir::kinds::policy::{ActionRef, Decision, Policy, ReadFields, RecordRef, Statement, What, Who};
use temper_ir::kinds::principal::CallerKind;
use temper_ir::kinds::principal::Principal;
use temper_ir::kinds::record::{Field, Record};
use temper_ir::limits::POLICY_WORK;
use temper_ir::schema::InputSchema;
use temper_ir::values::{Name, OpaqueId, Type, Value};
use temper_kernel::caller::CauseStanding;
use temper_kernel::commit::MoveRequest;
use temper_kernel::commit::index::{
    Compared, EventsAsked, Filter, INDEX_ACTOR, ListAsked, ListReply, Literal, behind_ask, feed_of, rows_ask,
};
use temper_kernel::policy::Authority;
use temper_kernel::scope::mint_running;
use temper_kernel::{ActorMachine, MachineError, Row, Txn};
use temper_policy::machine_for;

const PREFIX: &str = "t00000000000000000000000000000001-a00000000000000000000000000000002-";
const POST: &str = "Post";
const ADD: &str = "add";
const POSTED: &str = "Posted";
const HEARD: &str = "Heard";
const SMALL: usize = 400;
const BIG: usize = 6_000;
const BATCH: usize = 100;
/// `BIG / SMALL` is 15x: O(N log N) scales ~15-19x while O(N^2) `SortedMap` scans/inserts scale ~30-45x+.
const MAX_RATIO: f64 = 25.0;

#[derive(Clone, Default)]
struct MemTxn {
    rows: BTreeMap<Vec<u8>, Vec<u8>>,
    now_ms: u64,
    epoch: u64,
}

impl Txn for MemTxn {
    fn in_files(&self) -> Result<temper_kernel::InFiles, temper_kernel::MachineError> {
        Ok(temper_kernel::InFiles::AT_ONCE)
    }

    fn now(&self) -> u64 {
        self.now_ms
    }

    fn epoch(&self) -> u64 {
        self.epoch
    }

    fn get(&mut self, key: &[u8]) -> Result<Option<Vec<u8>>, MachineError> {
        Ok(self.rows.get(key).cloned())
    }

    fn put(&mut self, key: &[u8], value: &[u8]) -> Result<(), MachineError> {
        self.rows.insert(key.to_vec(), value.to_vec());
        Ok(())
    }

    fn delete(&mut self, key: &[u8]) -> Result<(), MachineError> {
        self.rows.remove(key);
        Ok(())
    }

    fn list(&mut self, prefix: &[u8], start: &[u8], most: usize) -> Result<Vec<Row>, MachineError> {
        let mut out = Vec::new();
        for (key, value) in &self.rows {
            if key.starts_with(prefix) && key.as_slice() >= start {
                out.push((key.clone(), value.clone()));
                if out.len() >= most {
                    break;
                }
            }
        }
        Ok(out)
    }

    fn send(&mut self, _to: &str, _id: u64, _body: Vec<u8>) -> Result<(), MachineError> {
        Ok(())
    }

    fn set_timer(&mut self, _name: &str, _deadline_ms: u64, _payload: &[u8], _retries: u32) -> Result<(), MachineError> {
        Ok(())
    }

    fn cancel_timer(&mut self, _name: &str) -> Result<(), MachineError> {
        Ok(())
    }
}

fn name(text: &str) -> Name {
    Name::parse(text).expect("valid fixture name")
}

fn id(text: &str) -> OpaqueId {
    OpaqueId::new(text.to_owned())
}

fn post_app() -> App {
    let statuses: BTreeMap<Name, Option<Type>> = [(name(POSTED), None), (name(HEARD), None)].into();
    let status_field = Field {
        name: name("status"),
        ty: Type::Sum(statuses.into()),
        index: true,
        server_derived: false,
        personal_to: None,
        initial: None,
        elements_owned_by: None,
        third_party: None,
        short_lived: None,
        sentence: None,
    };
    let text_field = Field {
        name: name("text"),
        ty: Type::Text,
        index: false,
        server_derived: false,
        personal_to: None,
        initial: Some(Value::Text("hello".to_owned().into())),
        elements_owned_by: None,
        third_party: None,
        short_lived: None,
        sentence: None,
    };
    let post = Record {
        name: name(POST),
        fields: vec![status_field, text_field],
        status: name("status"),
        status_sentences: BTreeMap::new().into(),
        superstates: Vec::new(),
        alternate_ids: Vec::new(),
        parent: None,
    };
    let add = Action {
        name: name(ADD),
        record: name(POST),
        sources: Sources::Absent,
        input: InputSchema { keys: Vec::new() },
        guard: Vec::new(),
        effects: vec![Effect::Set {
            on: Target::This,
            field: name("status"),
            value: Expr::Literal(Value::Sum {
                variant: name(HEARD),
                payload: None,
            }),
        }],
        follow_ons: Vec::new(),
        published: false,
        sentence: None,
    };
    let statements = vec![
        Statement {
            decision: Decision::Permit,
            who: Who::Caller(CallerKind::Person),
            what: What::Moves {
                record: RecordRef(name(POST)),
                actions: vec![ActionRef(name(ADD))],
            },
            condition: None,
        },
        Statement {
            decision: Decision::Permit,
            who: Who::Caller(CallerKind::Person),
            what: What::Reads {
                record: RecordRef(name(POST)),
                fields: ReadFields::All,
            },
            condition: None,
        },
    ];
    App {
        records: vec![post],
        actions: vec![add],
        rules: Vec::new(),
        timers: Vec::new(),
        imports: Vec::new(),
        integrations: Vec::new(),
        module_contracts: Vec::new(),
        converters: Vec::new(),
        policy: Policy {
            groups: Vec::new(),
            roles: Vec::new(),
            statements,
        },
        limits: Vec::new(),
    }
}

fn caller() -> Principal {
    Principal::verified(CallerKind::Person, id("rita"), Some(id("rita")))
}

fn build_index_txn(app: &App, count: usize) -> Result<MemTxn, String> {
    let mut index_txn = MemTxn {
        now_ms: 1_000,
        epoch: 1,
        ..MemTxn::default()
    };
    let index_scope = mint_running(&format!("{PREFIX}{INDEX_ACTOR}")).map_err(|why| format!("index scope: {why:?}"))?;
    let mut index = machine_for(app.clone(), Authority::default(), POLICY_WORK.value());
    index
        .recovered(Some(&index_scope), &mut index_txn)
        .map_err(|why| format!("index recover: {why:?}"))?;
    let who = caller();
    let ask_rows = rows_ask();
    let mut batch = Vec::with_capacity(BATCH);
    for i in 0..count {
        let mut actor_txn = MemTxn {
            now_ms: 1_000 + u64::try_from(i).unwrap_or(0),
            epoch: 1,
            ..MemTxn::default()
        };
        // Feed in descending id order (like unsorted real-world ids) so non-append insertion into a Vec-backed map
        // exercises real shift/scan cost instead of best-case tail pushes.
        let record_id = format!("p-{:05}", count - 1 - i);
        let actor_scope =
            mint_running(&format!("{PREFIX}{POST}-{record_id}")).map_err(|why| format!("actor scope: {why:?}"))?;
        let mut actor = machine_for(app.clone(), Authority::default(), POLICY_WORK.value());
        actor
            .recovered(Some(&actor_scope), &mut actor_txn)
            .map_err(|why| format!("actor recover {i}: {why:?}"))?;
        let move_req = MoveRequest {
            set: name(POST),
            action: name(ADD),
            record: id(&record_id),
            input: Vec::new(),
            principal: who.clone(),
            key: format!("k-{i}"),
            trace_context: Vec::new(),
            platform_positions: Vec::new(),
            stored_bytes: None,
            only_roles: None,
            standing: CauseStanding::MayNot,
            asked: None,
        };
        let req_bytes = move_req.to_bytes().map_err(|why| format!("encode move: {why:?}"))?;
        let _ = actor
            .handle(&req_bytes, &mut actor_txn)
            .map_err(|why| format!("actor add {i}: {why:?}"))?;
        let rows = actor
            .handle(&ask_rows, &mut actor_txn)
            .map_err(|why| format!("actor rows {i}: {why:?}"))?;
        batch.push(rows);
        if batch.len() == BATCH || i + 1 == count {
            index_txn.now_ms += 1;
            let feed = feed_of(&batch).ok_or_else(|| "empty feed batch".to_owned())?;
            let reply = index
                .handle(&feed, &mut index_txn)
                .map_err(|why| format!("index feed at {i}: {why:?}"))?;
            if reply != b"w" {
                return Err(format!("expected feed to write at {i}, got {reply:?}"));
            }
            batch.clear();
        }
    }
    Ok(index_txn)
}

fn median_duration<F: FnMut() -> Result<(), String>>(runs: usize, mut f: F) -> Result<Duration, String> {
    let mut samples = Vec::with_capacity(runs);
    for _ in 0..runs {
        let start = Instant::now();
        f()?;
        samples.push(start.elapsed());
    }
    samples.sort();
    Ok(samples[runs / 2])
}

fn measure_scale(app: &App, count: usize) -> Result<(Duration, Duration), String> {
    let mut txn = build_index_txn(app, count)?;
    let empty_behind = behind_ask(&[]).map_err(|why| format!("behind_ask: {why:?}"))?;
    let index_scope = mint_running(&format!("{PREFIX}{INDEX_ACTOR}")).map_err(|why| format!("index scope: {why:?}"))?;
    let reload = median_duration(3, || {
        let mut cold = machine_for(app.clone(), Authority::default(), POLICY_WORK.value());
        cold.recovered(Some(&index_scope), &mut txn)
            .map_err(|why| format!("cold recover ({count}): {why:?}"))?;
        let _ = cold
            .handle(&empty_behind, &mut txn)
            .map_err(|why| format!("cold reload ({count}): {why:?}"))?;
        Ok(())
    })?;

    // Warm machine for list/count measurements and correctness checks.
    let mut warm = machine_for(app.clone(), Authority::default(), POLICY_WORK.value());
    warm.recovered(Some(&index_scope), &mut txn)
        .map_err(|why| format!("warm recover ({count}): {why:?}"))?;
    let _ = warm
        .handle(&empty_behind, &mut txn)
        .map_err(|why| format!("warm load ({count}): {why:?}"))?;

    let count_req = ListAsked {
        principal: caller(),
        record: name(POST),
        filter: Some(Filter::Compare {
            field: "status".to_owned(),
            compared: Compared::Eq,
            literal: Literal::Text(HEARD.to_owned()),
        }),
        order: vec![("id".to_owned(), false)],
        top: 0,
        after: None,
        count: true,
        least: Vec::new(),
    }
    .to_bytes()
    .map_err(|why| format!("encode count list: {why:?}"))?;

    let expected = u64::try_from(count).unwrap_or(u64::MAX);
    let list_time = median_duration(3, || {
        let reply = warm
            .handle(&count_req, &mut txn)
            .map_err(|why| format!("run_list count ({count}): {why:?}"))?;
        match ListReply::from_bytes(&reply).map_err(|why| format!("decode count reply: {why:?}"))? {
            ListReply::Page {
                rows,
                next,
                count: Some(total),
                ..
            } => {
                if !rows.is_empty() || next.is_some() || total != expected {
                    return Err(format!(
                        "top=0 count mismatch for {count}: rows={} next={:?} total={total}",
                        rows.len(),
                        next
                    ));
                }
            }
            other => return Err(format!("unexpected count reply for {count}: {other:?}")),
        }
        Ok(())
    })?;

    // Verify paginated list ordering, cursor, and events after cold reload.
    let page1_req = ListAsked {
        principal: caller(),
        record: name(POST),
        filter: Some(Filter::Compare {
            field: "status".to_owned(),
            compared: Compared::Eq,
            literal: Literal::Text(HEARD.to_owned()),
        }),
        order: vec![("id".to_owned(), false)],
        top: 5,
        after: None,
        count: true,
        least: Vec::new(),
    }
    .to_bytes()
    .map_err(|why| format!("encode page1: {why:?}"))?;
    let page1_bytes = warm
        .handle(&page1_req, &mut txn)
        .map_err(|why| format!("page1 ({count}): {why:?}"))?;
    let (ids1, cursor1, index_at) = match ListReply::from_bytes(&page1_bytes).map_err(|why| format!("{why:?}"))? {
        ListReply::Page {
            rows,
            next,
            count: Some(total),
            index_at,
        } => {
            if total != expected {
                return Err(format!("page1 total {total} != {expected}"));
            }
            let ids: Vec<String> = rows.into_iter().map(|r| r.id).collect();
            (ids, next, index_at)
        }
        other => return Err(format!("unexpected page1 reply: {other:?}")),
    };
    let expected1: Vec<String> = (0..5).map(|i| format!("p-{i:05}")).collect();
    if ids1 != expected1 {
        return Err(format!("page1 ids {ids1:?} != {expected1:?}"));
    }
    let page2_req = ListAsked {
        principal: caller(),
        record: name(POST),
        filter: None,
        order: vec![("id".to_owned(), false)],
        top: 5,
        after: cursor1,
        count: false,
        least: Vec::new(),
    }
    .to_bytes()
    .map_err(|why| format!("encode page2: {why:?}"))?;
    let page2_bytes = warm
        .handle(&page2_req, &mut txn)
        .map_err(|why| format!("page2 ({count}): {why:?}"))?;
    let ids2: Vec<String> = match ListReply::from_bytes(&page2_bytes).map_err(|why| format!("{why:?}"))? {
        ListReply::Page { rows, .. } => rows.into_iter().map(|r| r.id).collect(),
        other => return Err(format!("unexpected page2 reply: {other:?}")),
    };
    let expected2: Vec<String> = (5..10).map(|i| format!("p-{i:05}")).collect();
    if ids2 != expected2 {
        return Err(format!("page2 ids {ids2:?} != {expected2:?}"));
    }
    if let Some(at) = index_at
        && at > 0
    {
        let ev_req = EventsAsked {
            principal: caller(),
            record: name(POST),
            filter: None,
            after: Some(at - 1),
            top: 5,
        }
        .to_bytes()
        .map_err(|why| format!("encode events: {why:?}"))?;
        let ev_bytes = warm
            .handle(&ev_req, &mut txn)
            .map_err(|why| format!("events ({count}): {why:?}"))?;
        match ListReply::from_bytes(&ev_bytes).map_err(|why| format!("{why:?}"))? {
            ListReply::Page { rows, .. } if !rows.is_empty() => {}
            other => return Err(format!("events after {} returned empty/unexpected: {other:?}", at - 1)),
        }
    }

    Ok((reload, list_time))
}

fn main() -> ExitCode {
    let app = post_app();
    let (small_reload, small_list) = match measure_scale(&app, SMALL) {
        Ok(times) => times,
        Err(why) => {
            eprintln!("index-list-linear: small ({SMALL}) failed: {why}");
            return ExitCode::FAILURE;
        }
    };
    let (big_reload, big_list) = match measure_scale(&app, BIG) {
        Ok(times) => times,
        Err(why) => {
            eprintln!("index-list-linear: big ({BIG}) failed: {why}");
            return ExitCode::FAILURE;
        }
    };
    let ratio = |big: Duration, small: Duration| -> f64 {
        big.as_secs_f64() / small.as_secs_f64().max(0.000_050)
    };
    let reload_ratio = ratio(big_reload, small_reload);
    let list_ratio = ratio(big_list, small_list);
    println!(
        "index-list-linear: reload {SMALL}={:.2}ms {BIG}={:.2}ms ({reload_ratio:.1}x); \
         list {SMALL}={:.2}ms {BIG}={:.2}ms ({list_ratio:.1}x)",
        small_reload.as_secs_f64() * 1e3,
        big_reload.as_secs_f64() * 1e3,
        small_list.as_secs_f64() * 1e3,
        big_list.as_secs_f64() * 1e3,
    );
    let mut failed = false;
    if reload_ratio > MAX_RATIO {
        eprintln!(
            "index-list-linear: cold IndexView::read scaled {reload_ratio:.1}x for 15x records (limit {MAX_RATIO:.1}x)"
        );
        failed = true;
    }
    if list_ratio > MAX_RATIO {
        eprintln!(
            "index-list-linear: warm run_list scaled {list_ratio:.1}x for 15x records (limit {MAX_RATIO:.1}x)"
        );
        failed = true;
    }
    if failed {
        return ExitCode::FAILURE;
    }
    println!("index-list-linear: ok");
    ExitCode::SUCCESS
}
