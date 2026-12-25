//! `checks/49-policy-list-batch` (S-POLICY-02, S-READ-02):
//! 1. Verdict equivalence: across unconditional permits, missing fields on older-version records (`totals.rs`),
//!    unconditional forbids, mixed unconditional + record-reading fields, conditional forbids, record-ID (`Expr::This`)
//!    conditions, role/group grants, per-row budget exhaustion (`POLICY_WORK`), and `NoForm` engine errors on one field
//!    group, `MoveMachine::run_list` returns the exact same visible records, field maps, and totals as per-record reads
//!    (`AuthorizedRead::mint` / `CedarAuthorizer::readable`).
//! 2. Speedup: listing `BENCH_COUNT` records whose read statements do not inspect the record reuses the policy decision
//!    across rows and runs at least `MIN_SPEEDUP`x faster than listing the exact same index under a condition on each
//!    record's id (`this != Post/none`), which every row still asks Cedar.
//! 3. Serving's authorizer: the `CachedAuthorizer` serving holds each app's compiled policy in hands over the list
//!    authorizer its `CedarAuthorizer` makes, and that list authorizer answers each row as the cached authorizer does.
//!    Until 9 December 2026 it handed over none, so no list in production got the list authorizer while 1 and 2 held of
//!    the `CedarAuthorizer` alone.
//! 4. Remembered decisions: a list authorizer decides a group whose statements read the record only by its fields' names
//!    once for each set of those fields' values its rows hold (a row lacking a field is its own set), for a capped caller
//!    as for any, and answers every row as `CedarAuthorizer::readable` does; a group that reads the record's id is still
//!    decided on every row.

use std::collections::{BTreeMap, BTreeSet};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use temper_host::modules::cached_authorizer;
use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Effect, Sources, Target};
use temper_ir::kinds::expr::{BinaryOp, Context, Expr, UnaryOp};
use temper_ir::kinds::policy::{
    ActionRef, Decision, Grantable, Policy, ReadFields, RecordRef, RoleRef, Statement, What, Who,
};
use temper_ir::kinds::principal::{CallerKind, Cause, Principal};
use temper_ir::kinds::record::{Field, Record};
use temper_ir::limits::{Count, POLICY_WORK};
use temper_ir::schema::{InputKey, InputSchema, InputSource};
use temper_ir::values::{Int, Name, OpaqueId, Time, Type, Value};
use temper_kernel::caller::CauseStanding;
use temper_kernel::commit::index::{INDEX_ACTOR, ListAsked, ListReply, feed_of, rows_ask};
use temper_kernel::commit::{MoveReply, MoveRequest};
use temper_kernel::policy::{Authority, Authorizer, HeldGrant, ReadAnswer, ReadRequest, RequestResource};
use temper_kernel::scope::{RunningScope, mint_running};
use temper_kernel::{ActorMachine, MachineError, Row, Txn};
use temper_policy::{CedarAuthorizer, machine_for};

const PREFIX: &str = "t00000000000000000000000000000001-a00000000000000000000000000000001-";
const POST: &str = "Post";
const ADD: &str = "Add";
const LIVE: &str = "Live";
const READER: &str = "reader";
const BENCH_COUNT: usize = 2_000;
const BATCH: usize = 64;
const MIN_SPEEDUP: f64 = 3.0;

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

fn name(s: &str) -> Name {
    Name::parse(s).expect("fixture name")
}

fn id(s: &str) -> OpaqueId {
    OpaqueId::new(s.to_owned())
}

fn person(s: &str) -> Principal {
    Principal::verified(CallerKind::Person, id(s), Some(id(s)))
}

fn field(called: &str, ty: Type, index: bool) -> Field {
    Field {
        name: name(called),
        ty,
        index,
        server_derived: false,
        personal_to: None,
        initial: None,
        elements_owned_by: None,
        third_party: None,
        short_lived: None,
        sentence: None,
    }
}

fn live_variant() -> Expr {
    Expr::Variant {
        name: name(LIVE),
        payload: None,
    }
}

fn build_app(extra_fields: &[(&str, Type)], statements: Vec<Statement>) -> App {
    let mut sum = BTreeMap::new();
    sum.insert(name(LIVE), None);
    let mut fields = vec![field("status", Type::Sum(sum.into()), true)];
    let mut keys = Vec::new();
    let mut effects = vec![Effect::Set {
        on: Target::This,
        field: name("status"),
        value: live_variant(),
    }];
    for (fname, fty) in extra_fields {
        fields.push(field(fname, fty.clone(), false));
        keys.push(InputKey {
            name: name(fname),
            ty: fty.clone(),
            source: InputSource::Caller,
        });
        effects.push(Effect::Set {
            on: Target::This,
            field: name(fname),
            value: Expr::Input(name(fname)),
        });
    }
    let post = Record {
        name: name(POST),
        fields,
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
        input: InputSchema { keys },
        guard: Vec::new(),
        effects,
        follow_ons: Vec::new(),
        published: true,
        sentence: None,
    };
    let mut all_statements = vec![Statement {
        decision: Decision::Permit,
        who: Who::Caller(CallerKind::Person),
        what: What::Moves {
            record: RecordRef(name(POST)),
            actions: vec![ActionRef(name(ADD))],
        },
        condition: None,
    }];
    all_statements.extend(statements);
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
            roles: vec![name(READER)],
            statements: all_statements,
        },
        limits: Vec::new(),
    }
}

fn commit_and_rows(
    app: &App,
    record_id: &str,
    inputs: Vec<(String, Value)>,
    now_ms: u64,
) -> Result<(Vec<u8>, BTreeMap<Name, Value>), String> {
    let mut actor_txn = MemTxn {
        now_ms,
        epoch: 1,
        ..MemTxn::default()
    };
    let actor_scope =
        mint_running(&format!("{PREFIX}{POST}-{record_id}")).map_err(|why| format!("actor scope: {why:?}"))?;
    let mut actor = machine_for(app.clone(), Authority::default(), POLICY_WORK.value());
    actor
        .recovered(Some(&actor_scope), &mut actor_txn)
        .map_err(|why| format!("actor recover: {why:?}"))?;
    let move_req = MoveRequest {
        set: name(POST),
        action: name(ADD),
        record: id(record_id),
        input: inputs,
        principal: person("alice"),
        key: format!("add-{record_id}"),
        trace_context: Vec::new(),
        platform_positions: Vec::new(),
        stored_bytes: None,
        only_roles: None,
        standing: CauseStanding::MayNot,
        asked: None,
    }
    .to_bytes()
    .map_err(|why| format!("encode move: {why:?}"))?;
    let reply = actor
        .handle(&move_req, &mut actor_txn)
        .map_err(|why| format!("move {record_id}: {why:?}"))?;
    match MoveReply::from_bytes(&reply).map_err(|why| format!("decode move: {why:?}"))? {
        MoveReply::Applied { .. } => {}
        other => return Err(format!("move {record_id} not applied: {other:?}")),
    }
    let rows = actor
        .handle(&rows_ask(), &mut actor_txn)
        .map_err(|why| format!("rows_ask {record_id}: {why:?}"))?;
    // Include server stamps written on commit by reading back via a permissive authorizer.
    let mut permissive = app.clone();
    permissive.policy.statements.push(Statement {
        decision: Decision::Permit,
        who: Who::Caller(CallerKind::Person),
        what: What::Reads {
            record: RecordRef(name(POST)),
            fields: ReadFields::All,
        },
        condition: None,
    });
    let mut reader = machine_for(permissive, Authority::default(), POLICY_WORK.value());
    reader
        .recovered(Some(&actor_scope), &mut actor_txn)
        .map_err(|why| format!("reader recover: {why:?}"))?;
    let read_req = temper_kernel::outcome::ReadRequest {
        principal: person("alice"),
        record: name(POST),
        id: id(record_id),
        under: 0,
    }
    .to_bytes()
    .map_err(|why| format!("encode read: {why:?}"))?;
    let read_reply = reader
        .handle(&read_req, &mut actor_txn)
        .map_err(|why| format!("read {record_id}: {why:?}"))?;
    let actor_name = format!("{POST}-{record_id}");
    let full_fields = match temper_kernel::outcome::read_outcome(
        &actor_name,
        temper_kernel::outcome::CallEnded::Replied(&read_reply),
    ) {
        temper_kernel::outcome::ReadOutcome::Found { fields, .. } => fields,
        other => return Err(format!("unexpected permissive read {record_id}: {other:?}")),
    };
    Ok((rows, full_fields))
}

fn feed_index(app: &App, batches: Vec<Vec<u8>>) -> Result<MemTxn, String> {
    let mut index_txn = MemTxn {
        now_ms: 5_000,
        epoch: 1,
        ..MemTxn::default()
    };
    let index_scope = mint_running(&format!("{PREFIX}{INDEX_ACTOR}")).map_err(|why| format!("index scope: {why:?}"))?;
    let mut index = machine_for(app.clone(), Authority::default(), POLICY_WORK.value());
    index
        .recovered(Some(&index_scope), &mut index_txn)
        .map_err(|why| format!("index recover: {why:?}"))?;
    for chunk in batches.chunks(BATCH) {
        index_txn.now_ms += 1;
        let feed = feed_of(chunk).ok_or_else(|| "empty feed chunk".to_owned())?;
        let reply = index
            .handle(&feed, &mut index_txn)
            .map_err(|why| format!("feed: {why:?}"))?;
        if reply != b"w" {
            return Err(format!("expected feed write, got {reply:?}"));
        }
    }
    Ok(index_txn)
}

/// Compare `MoveMachine::run_list` against direct per-record `CedarAuthorizer::readable` for every record.
fn verify_equivalence(
    case: &str,
    app: &App,
    index_txn: &MemTxn,
    stored_records: &[(String, BTreeMap<Name, Value>)],
    caller: &Principal,
    authority: &Authority,
    budget: Count,
) -> Result<(), String> {
    let mut txn = index_txn.clone();
    txn.now_ms = 9_000;
    let index_scope = mint_running(&format!("{PREFIX}{INDEX_ACTOR}")).map_err(|why| format!("index scope: {why:?}"))?;
    let mut index = machine_for(app.clone(), authority.clone(), budget);
    index
        .recovered(Some(&index_scope), &mut txn)
        .map_err(|why| format!("{case}: index recover: {why:?}"))?;

    // Compute ground-truth expected rows via direct CedarAuthorizer::readable on each record independently.
    let authorizer = CedarAuthorizer::new(app, budget);
    let now = Time(Int::from_i128(9_000));
    let mut expected: BTreeMap<String, BTreeMap<Name, Value>> = BTreeMap::new();
    for (rec_id, fields) in stored_records {
        let req = ReadRequest::for_record(
            caller,
            Cause::Request,
            now.clone(),
            RequestResource {
                record: name(POST),
                id: id(rec_id),
                fields: fields.clone(),
            },
            authority,
        );
        if let ReadAnswer::Fields(allowed) = authorizer.readable(&req)
            && !allowed.is_empty()
        {
            let mut kept = fields.clone();
            kept.retain(|k, _| allowed.contains(k));
            expected.insert(rec_id.clone(), kept);
        }
    }

    // List ascending and descending, full page and $top=1&$count=true.
    for (desc, top) in [(false, 100_u64), (true, 100_u64), (false, 1_u64), (true, 1_u64)] {
        let asked = ListAsked {
            principal: caller.clone(),
            record: name(POST),
            filter: None,
            order: vec![("id".to_owned(), desc)],
            top,
            after: None,
            count: true,
            least: Vec::new(),
        }
        .to_bytes()
        .map_err(|why| format!("{case}: encode list: {why:?}"))?;
        let reply_bytes = index
            .handle(&asked, &mut txn)
            .map_err(|why| format!("{case}: run_list: {why:?}"))?;
        let (rows, total) = match ListReply::from_bytes(&reply_bytes)
            .map_err(|why| format!("{case}: decode list: {why:?}"))?
        {
            ListReply::Page {
                rows,
                count: Some(total),
                ..
            } => (rows, total),
            other => return Err(format!("{case}: unexpected list reply: {other:?}")),
        };
        let expected_count = u64::try_from(expected.len()).unwrap_or(u64::MAX);
        if total != expected_count {
            return Err(format!(
                "{case} (desc={desc}, top={top}): count {total} != expected {expected_count}"
            ));
        }
        let mut expected_ids: Vec<&String> = expected.keys().collect();
        if desc {
            expected_ids.reverse();
        }
        let expected_page_ids: Vec<&String> = expected_ids.into_iter().take(usize::try_from(top).unwrap_or(0)).collect();
        let got_ids: Vec<&String> = rows.iter().map(|r| &r.id).collect();
        if got_ids != expected_page_ids {
            return Err(format!(
                "{case} (desc={desc}, top={top}): ids {got_ids:?} != expected {expected_page_ids:?}"
            ));
        }
        for row in &rows {
            let exp_fields = expected
                .get(&row.id)
                .ok_or_else(|| format!("{case}: unexpected row {}", row.id))?;
            if &row.fields != exp_fields {
                return Err(format!(
                    "{case} (desc={desc}, top={top}): row {} fields {:?} != expected {:?}",
                    row.id, row.fields, exp_fields
                ));
            }
        }
    }
    Ok(())
}

fn owner_is_person() -> Expr {
    let owner = Expr::Field {
        of: Box::new(Expr::This),
        record: name(POST),
        field: name("owner"),
    };
    let who = Expr::Unary(UnaryOp::PersonOf, Box::new(Expr::Context(Context::Principal)));
    Expr::Binary(BinaryOp::Equal, Box::new(owner), Box::new(who))
}

fn field_eq_text(fname: &str, value: &str) -> Expr {
    let lhs = Expr::Field {
        of: Box::new(Expr::This),
        record: name(POST),
        field: name(fname),
    };
    Expr::Binary(
        BinaryOp::Equal,
        Box::new(lhs),
        Box::new(Expr::Literal(Value::Text(value.to_owned().into()))),
    )
}

fn check_equivalence_matrix() -> Result<(), String> {
    let full_schema = [
        ("title", Type::Text),
        ("owner", Type::User),
        ("secret", Type::Text),
        ("flag", Type::Text),
    ];
    let base_app = build_app(&full_schema, vec![]);
    let rows_spec = [
        ("p-0", "t0", "alice", "s0", "open"),
        ("p-1", "t1", "bob", "s1", "locked"),
        ("p-2", "t2", "alice", "s2", "locked"),
        ("p-3", "t3", "bob", "s3", "open"),
    ];
    let mut batches = Vec::new();
    let mut stored = Vec::new();
    for (idx, (rid, title, owner, secret, flag)) in rows_spec.iter().enumerate() {
        let (raw, fields) = commit_and_rows(
            &base_app,
            rid,
            vec![
                ("title".to_owned(), Value::Text((*title).to_owned().into())),
                ("owner".to_owned(), Value::User(id(owner))),
                ("secret".to_owned(), Value::Text((*secret).to_owned().into())),
                ("flag".to_owned(), Value::Text((*flag).to_owned().into())),
            ],
            1_000 + u64::try_from(idx).unwrap_or(0),
        )?;
        batches.push(raw);
        stored.push(((*rid).to_owned(), fields));
    }
    let full_index = feed_index(&base_app, batches)?;

    // Case 1: unconditional permit all
    let app1 = build_app(
        &full_schema,
        vec![Statement {
            decision: Decision::Permit,
            who: Who::Caller(CallerKind::Person),
            what: What::Reads {
                record: RecordRef(name(POST)),
                fields: ReadFields::All,
            },
            condition: None,
        }],
    );
    verify_equivalence("1-uncond-all", &app1, &full_index, &stored, &person("alice"), &Authority::default(), POLICY_WORK.value())?;

    // Case 2: missing field on older-version records (totals.rs invariant)
    let v1_schema = [("title", Type::Text)];
    let v2_schema = [("title", Type::Text), ("worth", Type::Int)];
    let v1_app = build_app(&v1_schema, vec![]);
    let v2_app = build_app(
        &v2_schema,
        vec![Statement {
            decision: Decision::Permit,
            who: Who::Caller(CallerKind::Person),
            what: What::Reads {
                record: RecordRef(name(POST)),
                fields: ReadFields::Only(vec![name("worth")]),
            },
            condition: None,
        }],
    );
    let mut evo_batches = Vec::new();
    let mut evo_stored = Vec::new();
    for (i, rid) in ["b", "m"].iter().enumerate() {
        let (raw, fields) = commit_and_rows(
            &v1_app,
            rid,
            vec![("title".to_owned(), Value::Text((*rid).to_owned().into()))],
            1_000 + u64::try_from(i).unwrap_or(0),
        )?;
        evo_batches.push(raw);
        evo_stored.push(((*rid).to_owned(), fields));
    }
    for (i, rid) in ["c", "z"].iter().enumerate() {
        let (raw, fields) = commit_and_rows(
            &v2_app,
            rid,
            vec![
                ("title".to_owned(), Value::Text((*rid).to_owned().into())),
                ("worth".to_owned(), Value::Int(Int::from_i128(5))),
            ],
            1_100 + u64::try_from(i).unwrap_or(0),
        )?;
        evo_batches.push(raw);
        evo_stored.push(((*rid).to_owned(), fields));
    }
    let evo_index = feed_index(&v2_app, evo_batches)?;
    verify_equivalence("2-missing-field-totals", &v2_app, &evo_index, &evo_stored, &person("alice"), &Authority::default(), POLICY_WORK.value())?;

    // Case 3: unconditional permit all + unconditional forbid on secret
    let app3 = build_app(
        &full_schema,
        vec![
            Statement {
                decision: Decision::Permit,
                who: Who::Caller(CallerKind::Person),
                what: What::Reads {
                    record: RecordRef(name(POST)),
                    fields: ReadFields::All,
                },
                condition: None,
            },
            Statement {
                decision: Decision::Forbid,
                who: Who::Caller(CallerKind::Person),
                what: What::Reads {
                    record: RecordRef(name(POST)),
                    fields: ReadFields::Only(vec![name("secret")]),
                },
                condition: None,
            },
        ],
    );
    verify_equivalence("3-uncond-forbid", &app3, &full_index, &stored, &person("alice"), &Authority::default(), POLICY_WORK.value())?;

    // Case 4: mixed unconditional + record-reading fields on the same record
    let app4 = build_app(
        &full_schema,
        vec![
            Statement {
                decision: Decision::Permit,
                who: Who::Caller(CallerKind::Person),
                what: What::Reads {
                    record: RecordRef(name(POST)),
                    fields: ReadFields::Only(vec![name("status"), name("title")]),
                },
                condition: None,
            },
            Statement {
                decision: Decision::Permit,
                who: Who::Caller(CallerKind::Person),
                what: What::Reads {
                    record: RecordRef(name(POST)),
                    fields: ReadFields::Only(vec![name("secret")]),
                },
                condition: Some(owner_is_person()),
            },
        ],
    );
    verify_equivalence("4-mixed-uncond-cond-alice", &app4, &full_index, &stored, &person("alice"), &Authority::default(), POLICY_WORK.value())?;
    verify_equivalence("4-mixed-uncond-cond-bob", &app4, &full_index, &stored, &person("bob"), &Authority::default(), POLICY_WORK.value())?;

    // Case 5: conditional forbid (reads_the_record)
    let app5 = build_app(
        &full_schema,
        vec![
            Statement {
                decision: Decision::Permit,
                who: Who::Caller(CallerKind::Person),
                what: What::Reads {
                    record: RecordRef(name(POST)),
                    fields: ReadFields::All,
                },
                condition: None,
            },
            Statement {
                decision: Decision::Forbid,
                who: Who::Caller(CallerKind::Person),
                what: What::Reads {
                    record: RecordRef(name(POST)),
                    fields: ReadFields::Only(vec![name("secret")]),
                },
                condition: Some(field_eq_text("flag", "locked")),
            },
        ],
    );
    verify_equivalence("5-cond-forbid", &app5, &full_index, &stored, &person("alice"), &Authority::default(), POLICY_WORK.value())?;

    // Case 6: record-ID condition (`Expr::This == Post/p-1`, CedarForm::Resource)
    let app6 = build_app(
        &full_schema,
        vec![
            Statement {
                decision: Decision::Permit,
                who: Who::Caller(CallerKind::Person),
                what: What::Reads {
                    record: RecordRef(name(POST)),
                    fields: ReadFields::All,
                },
                condition: None,
            },
            Statement {
                decision: Decision::Forbid,
                who: Who::Caller(CallerKind::Person),
                what: What::Reads {
                    record: RecordRef(name(POST)),
                    fields: ReadFields::Only(vec![name("secret")]),
                },
                condition: Some(Expr::Binary(
                    BinaryOp::Equal,
                    Box::new(Expr::This),
                    Box::new(Expr::Literal(Value::Id {
                        record: name(POST),
                        id: id("p-1"),
                    })),
                )),
            },
        ],
    );
    verify_equivalence("6-this-id-forbid", &app6, &full_index, &stored, &person("alice"), &Authority::default(), POLICY_WORK.value())?;

    // Case 7: role-granted vs ungranted caller
    let app7 = build_app(
        &full_schema,
        vec![Statement {
            decision: Decision::Permit,
            who: Who::Role(RoleRef(name(READER))),
            what: What::Reads {
                record: RecordRef(name(POST)),
                fields: ReadFields::Only(vec![name("title")]),
            },
            condition: None,
        }],
    );
    let granted = Authority::of(vec![HeldGrant {
        holder: id("alice"),
        gives: Grantable::Role(RoleRef(name(READER))),
    }]);
    verify_equivalence("7-role-granted", &app7, &full_index, &stored, &person("alice"), &granted, POLICY_WORK.value())?;
    verify_equivalence("7-role-denied", &app7, &full_index, &stored, &person("bob"), &granted, POLICY_WORK.value())?;

    // Case 8: per-row budget overflow on an unconditional policy
    let list_schema = [("items", Type::List(Box::new(Type::Int)))];
    let app8 = build_app(
        &list_schema,
        vec![Statement {
            decision: Decision::Permit,
            who: Who::Caller(CallerKind::Person),
            what: What::Reads {
                record: RecordRef(name(POST)),
                fields: ReadFields::All,
            },
            condition: None,
        }],
    );
    let small_items = Value::List(vec![Value::Int(Int::from_i128(1))]);
    let big_items = Value::List((0..80_i128).map(|n| Value::Int(Int::from_i128(n))).collect());
    let (raw_small, fields_small) = commit_and_rows(&app8, "b-small", vec![("items".to_owned(), small_items)], 1_000)?;
    let (raw_big, fields_big) = commit_and_rows(&app8, "b-big", vec![("items".to_owned(), big_items)], 1_001)?;
    let budget_index = feed_index(&app8, vec![raw_small, raw_big])?;
    let budget_stored = vec![("b-small".to_owned(), fields_small), ("b-big".to_owned(), fields_big)];
    // Budget tight enough to allow b-small (~5 values * 4 fields) and reject b-big (~84 values * 4 fields).
    verify_equivalence(
        "8-per-row-budget",
        &app8,
        &budget_index,
        &budget_stored,
        &person("alice"),
        &Authority::default(),
        Count(200),
    )?;

    // Case 9: NoForm engine error on one field group (`worth`), while older records lacking `worth` still succeed!
    let app9 = build_app(
        &v2_schema,
        vec![
            Statement {
                decision: Decision::Permit,
                who: Who::Caller(CallerKind::Person),
                what: What::Reads {
                    record: RecordRef(name(POST)),
                    fields: ReadFields::Only(vec![name("title")]),
                },
                condition: None,
            },
            Statement {
                decision: Decision::Permit,
                who: Who::Caller(CallerKind::Person),
                what: What::Reads {
                    record: RecordRef(name(POST)),
                    fields: ReadFields::Only(vec![name("worth")]),
                },
                condition: Some(Expr::Binary(
                    BinaryOp::Equal,
                    Box::new(Expr::OwnId),
                    Box::new(Expr::Literal(Value::Text("x".to_owned().into()))),
                )),
            },
        ],
    );
    verify_equivalence("9-noform-partial-group", &app9, &evo_index, &evo_stored, &person("alice"), &Authority::default(), POLICY_WORK.value())?;

    Ok(())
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

fn check_speedup() -> Result<(), String> {
    let schema = [("title", Type::Text), ("owner", Type::User), ("secret", Type::Text)];
    let uncond_app = build_app(
        &schema,
        vec![Statement {
            decision: Decision::Permit,
            who: Who::Caller(CallerKind::Person),
            what: What::Reads {
                record: RecordRef(name(POST)),
                fields: ReadFields::All,
            },
            condition: None,
        }],
    );
    let cond_app = build_app(
        &schema,
        vec![Statement {
            decision: Decision::Permit,
            who: Who::Caller(CallerKind::Person),
            what: What::Reads {
                record: RecordRef(name(POST)),
                fields: ReadFields::All,
            },
            condition: Some(Expr::Binary(
                BinaryOp::NotEqual,
                Box::new(Expr::This),
                Box::new(Expr::Literal(Value::Id {
                    record: name(POST),
                    id: id("none"),
                })),
            )),
        }],
    );

    let mut batches = Vec::with_capacity(BENCH_COUNT);
    for i in 0..BENCH_COUNT {
        let rid = format!("p-{i:05}");
        let (raw, _) = commit_and_rows(
            &uncond_app,
            &rid,
            vec![
                ("title".to_owned(), Value::Text(format!("title-{i}").into())),
                ("owner".to_owned(), Value::User(id("alice"))),
                ("secret".to_owned(), Value::Text(format!("sec-{i}").into())),
            ],
            1_000 + u64::try_from(i).unwrap_or(0),
        )?;
        batches.push(raw);
    }
    let index_txn = feed_index(&uncond_app, batches)?;

    let count_req = ListAsked {
        principal: person("alice"),
        record: name(POST),
        filter: None,
        order: vec![("id".to_owned(), false)],
        top: 0,
        after: None,
        count: true,
        least: Vec::new(),
    }
    .to_bytes()
    .map_err(|why| format!("encode count req: {why:?}"))?;
    let expected = u64::try_from(BENCH_COUNT).unwrap_or(u64::MAX);
    let index_scope = mint_running(&format!("{PREFIX}{INDEX_ACTOR}")).map_err(|why| format!("index scope: {why:?}"))?;

    let measure = |app: &App, label: &str| -> Result<Duration, String> {
        let mut txn = index_txn.clone();
        let mut warm = machine_for(app.clone(), Authority::default(), POLICY_WORK.value());
        warm.recovered(Some(&index_scope), &mut txn)
            .map_err(|why| format!("{label} recover: {why:?}"))?;
        // Warm up IndexView once.
        let _ = warm
            .handle(&count_req, &mut txn)
            .map_err(|why| format!("{label} warmup: {why:?}"))?;
        median_duration(5, || {
            let reply = warm
                .handle(&count_req, &mut txn)
                .map_err(|why| format!("{label} run_list: {why:?}"))?;
            match ListReply::from_bytes(&reply).map_err(|why| format!("{label} decode: {why:?}"))? {
                ListReply::Page {
                    count: Some(total), ..
                } if total == expected => Ok(()),
                other => Err(format!("{label} expected count {expected}, got {other:?}")),
            }
        })
    };

    let uncond = measure(&uncond_app, "uncond")?;
    let cond = measure(&cond_app, "cond")?;
    let uncond_ms = uncond.as_secs_f64() * 1_000.0;
    let cond_ms = cond.as_secs_f64() * 1_000.0;
    let speedup = cond_ms / uncond_ms.max(0.001);
    println!("policy-list-batch: {BENCH_COUNT} rows: uncond={uncond_ms:.2}ms cond={cond_ms:.2}ms ({speedup:.2}x)");
    if speedup < MIN_SPEEDUP {
        return Err(format!(
            "unconditional list was only {speedup:.2}x faster than record-conditional list (need >= {MIN_SPEEDUP:.1}x): uncond={uncond_ms:.2}ms cond={cond_ms:.2}ms"
        ));
    }
    Ok(())
}

/// The authorizer serving holds (`temper_host::modules::cached_authorizer` over `CedarAuthorizer::serving`) hands over
/// a list authorizer, and that list authorizer answers each row as the cached authorizer does.
fn check_serving_authorizer() -> Result<(), String> {
    let app = build_app(
        &[("title", Type::Text)],
        vec![Statement {
            decision: Decision::Permit,
            who: Who::Caller(CallerKind::Person),
            what: What::Reads {
                record: RecordRef(name(POST)),
                fields: ReadFields::All,
            },
            condition: None,
        }],
    );
    let RunningScope::Actor(actor) =
        mint_running(&format!("{PREFIX}{POST}-p1")).map_err(|why| format!("actor scope: {why:?}"))?
    else {
        return Err("an actor's name minted no actor scope".to_owned());
    };
    let serving_in = actor.app();
    let authorizer = cached_authorizer(&serving_in, CedarAuthorizer::serving(&app, POLICY_WORK.value(), &serving_in));
    let caller = person("alice");
    let read_of = |row: &str, title: &str| {
        let mut fields = BTreeMap::new();
        fields.insert(name("title"), Value::Text(title.to_owned().into()));
        ReadRequest::for_record(
            &caller,
            Cause::Request,
            Time(Int::from_i128(9_000)),
            RequestResource {
                record: name(POST),
                id: id(row),
                fields,
            },
            &Authority::default(),
        )
    };
    let listed = authorizer
        .for_list(&read_of("p1", "first"))
        .ok_or("serving's authorizer gave no list authorizer, so every row of a list asks Cedar")?;
    for (row, title) in [("p1", "first"), ("p2", "second"), ("p3", "")] {
        let read = read_of(row, title);
        let by_row = authorizer.readable(&read);
        if !matches!(&by_row, ReadAnswer::Fields(allowed) if !allowed.is_empty()) {
            return Err(format!(
                "{row}: the policy lets a person read the post, but serving's authorizer said {by_row:?}"
            ));
        }
        let by_list = listed.readable(&read);
        if by_list != by_row {
            return Err(format!(
                "{row}: the list authorizer said {by_list:?}, serving's authorizer {by_row:?}"
            ));
        }
    }
    Ok(())
}

fn statement(decision: Decision, who: Who, fields: ReadFields, condition: Option<Expr>) -> Statement {
    Statement {
        decision,
        who,
        what: What::Reads {
            record: RecordRef(name(POST)),
            fields,
        },
        condition,
    }
}

/// Every row read through one list authorizer as `CedarAuthorizer::readable` reads it alone, and the Cedar calls the list authorizer made.
fn calls_of_a_list(
    case: &str,
    app: &App,
    rows: &[(String, BTreeMap<Name, Value>)],
    caller: &Principal,
    (authority, only_roles): (&Authority, Option<&[Name]>),
) -> Result<u64, String> {
    let authorizer = CedarAuthorizer::new(app, POLICY_WORK.value());
    let read_of = |row: &str, fields: BTreeMap<Name, Value>| {
        let resource = RequestResource {
            record: name(POST),
            id: id(row),
            fields,
        };
        let mut read = ReadRequest::for_record(caller, Cause::Request, Time(Int::from_i128(9_000)), resource, authority);
        read.principal.only_roles = only_roles.map(<[Name]>::to_vec);
        read
    };
    let listed = authorizer.list_authorizer(&read_of("", BTreeMap::new()));
    let mut calls = 0_u64;
    for (row, fields) in rows {
        let read = read_of(row, fields.clone());
        let alone = authorizer.readable(&read);
        let (in_list, count) = listed.readable_counted(&read);
        if in_list != alone {
            return Err(format!("{case}: row {row} read {in_list:?} in a list and {alone:?} alone"));
        }
        calls = calls.saturating_add(count.authorizer_calls);
    }
    Ok(calls)
}

fn check_remembered() -> Result<(), String> {
    let text = |said: &str| Value::Text(said.to_owned().into());
    let flags = ["open", "locked", "draft"];
    let mut rows = Vec::new();
    let mut held = BTreeSet::new();
    for at in 0..60_usize {
        let mut fields = BTreeMap::new();
        fields.insert(name("title"), text(&format!("t{at}")));
        fields.insert(name("secret"), text(&format!("s{at}")));
        let flag = (at % 7 != 0).then(|| text(flags[at % flags.len()]));
        if let Some(flag) = &flag {
            fields.insert(name("flag"), flag.clone());
        }
        held.insert(flag);
        rows.push((format!("p-{at}"), fields));
    }
    let sets = u64::try_from(held.len()).unwrap_or(u64::MAX);
    let schema = [("title", Type::Text), ("secret", Type::Text), ("flag", Type::Text)];
    let by_fields = build_app(
        &schema,
        vec![
            statement(Decision::Permit, Who::Caller(CallerKind::Person), ReadFields::All, None),
            statement(
                Decision::Forbid,
                Who::Caller(CallerKind::Person),
                ReadFields::Only(vec![name("secret")]),
                Some(field_eq_text("flag", "locked")),
            ),
            statement(
                Decision::Permit,
                Who::Role(RoleRef(name(READER))),
                ReadFields::Only(vec![name("secret")]),
                Some(field_eq_text("flag", "open")),
            ),
        ],
    );
    let granted = Authority::of(vec![HeldGrant {
        holder: id("alice"),
        gives: Grantable::Role(RoleRef(name(READER))),
    }]);
    let reader = [name(READER)];
    for (case, cap) in [("by-fields", None), ("by-fields-capped", Some(&reader[..]))] {
        let calls = calls_of_a_list(case, &by_fields, &rows, &person("alice"), (&granted, cap))?;
        if calls != sets {
            return Err(format!("{case}: {calls} Cedar calls for {} rows holding {sets} sets of `flag`", rows.len()));
        }
    }
    let this_is = Expr::Binary(
        BinaryOp::Equal,
        Box::new(Expr::This),
        Box::new(Expr::Literal(Value::Id {
            record: name(POST),
            id: id("p-1"),
        })),
    );
    let by_id = build_app(
        &schema,
        vec![
            statement(Decision::Permit, Who::Caller(CallerKind::Person), ReadFields::All, None),
            statement(
                Decision::Forbid,
                Who::Caller(CallerKind::Person),
                ReadFields::Only(vec![name("secret")]),
                Some(this_is),
            ),
        ],
    );
    let calls = calls_of_a_list("by-id", &by_id, &rows, &person("alice"), (&Authority::default(), None))?;
    let each = u64::try_from(rows.len()).unwrap_or(u64::MAX);
    if calls != each {
        return Err(format!("by-id: {calls} Cedar calls for {each} rows, though its forbid reads each row's id"));
    }
    Ok(())
}

fn main() -> ExitCode {
    if let Err(why) = check_remembered() {
        eprintln!("policy-list-batch: remembered decisions: {why}");
        return ExitCode::from(1);
    }
    if let Err(why) = check_equivalence_matrix() {
        eprintln!("policy-list-batch: equivalence failed: {why}");
        return ExitCode::from(1);
    }
    if let Err(why) = check_serving_authorizer() {
        eprintln!("policy-list-batch: serving's authorizer: {why}");
        return ExitCode::from(1);
    }
    if let Err(why) = check_speedup() {
        eprintln!("policy-list-batch: {why}");
        return ExitCode::from(1);
    }
    println!("policy-list-batch: ok");
    ExitCode::SUCCESS
}
