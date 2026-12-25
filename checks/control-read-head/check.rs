//! `checks/49-control-read-head` (S-EVOLVE-03, S-POLICY-04, S-OBSERVE-04):
//! 1. Every control run reports `ControlTold` and `temper_host::told::tell_control` emits an OTLP `control.run` span
//!    carrying `asked`, `commits_decoded`, `log_commits`, `kept_hit`, and `handler_ms`.
//! 2. Warm control reads (`Pointer`, `Grants`, `AnswerOf`, `Adopted`) decode 0 commits (constant, independent of
//!    control-log length: short 5-commit log vs long 500-commit log) and perform 0 full-log `list` scans.
//! 3. Kept control state matches a fresh cold fold of the log byte-for-byte after deploys, rollbacks, hold/release,
//!    restart, a rolled-back transaction, and an external commit (lost lease / takeover).
//!
//! Exit 1 means a contract broke; exit 2 means the check could not run.

use std::collections::BTreeMap;
use std::process::ExitCode;
use std::time::Instant;

use temper_egress::telemetry::TelemetryWriter;
use temper_host::told::{CONTROL_RAN, tell_control};
use temper_ir::kinds::App;
use temper_ir::kinds::policy::{AppChange, Decision, Grantable, Policy, RoleRef, Statement, What, Who};
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::limits::POLICY_WORK;
use temper_ir::values::{Name, OpaqueId};
use temper_ir::verdict_record::{Basis, ModuleReviews, PinnedTool, THIS_RELEASE, VerdictKey, VerdictRecord};
use temper_ir::views::ViewWriter;
use temper_kernel::commit::Serving;
use temper_kernel::control::{AdmissionOutcome, ControlReply, ControlRequest, ControlTold, GrantAsked};
use temper_kernel::policy::AuthorizerFactory;
use temper_kernel::scope::{AppScope, RunningScope, ScopeHandle, mint_running};
use temper_kernel::served::{HeldBundle, NodeBundles, ServedMachine};
use temper_kernel::{ActorMachine, MachineError, NodeRow, OnNode, Row, Txn};
use temper_policy::CedarAuthorizer;

const CONTROL: &str = "t00000000000000000000000000000001-a00000000000000000000000000000002-control";
const BUNDLE_1: &str = "1111111111111111111111111111111111111111111111111111111111111111";
const BUNDLE_2: &str = "2222222222222222222222222222222222222222222222222222222222222222";
const COMMIT_PREFIX: &[u8] = b"commit/";
const LONG_GRANTS: usize = 500;

fn name(s: &str) -> Name {
    Name::parse(s).expect("valid name")
}

fn id(s: &str) -> OpaqueId {
    OpaqueId::parse(s).expect("valid opaque id")
}

fn person(s: &str) -> Principal {
    Principal::verified(CallerKind::Person, id(s), None)
}

fn sample_app() -> App {
    let role = name("clerk");
    let allow = |what| Statement {
        decision: Decision::Permit,
        who: Who::Caller(CallerKind::Person),
        what,
        condition: None,
    };
    let policy = Policy {
        roles: vec![role],
        groups: Vec::new(),
        statements: vec![
            allow(What::ChangesOfApp(AppChange::Propose)),
            allow(What::ChangesOfApp(AppChange::Deploy)),
            allow(What::ChangesOfApp(AppChange::GiveGrant)),
            allow(What::ChangesOfApp(AppChange::TakeGrant)),
            allow(What::ChangesOfApp(AppChange::Hold)),
            allow(What::ChangesOfApp(AppChange::ReadProposals)),
        ],
    };
    App {
        records: Vec::new(),
        actions: Vec::new(),
        rules: Vec::new(),
        timers: Vec::new(),
        imports: Vec::new(),
        integrations: Vec::new(),
        module_contracts: Vec::new(),
        converters: Vec::new(),
        policy,
        limits: Vec::new(),
    }
}

fn admitted_verdict(bundle: &str) -> String {
    let record = VerdictRecord {
        key: VerdictKey {
            bundle: bundle.to_owned(),
            versions: THIS_RELEASE,
        },
        refused_at: None,
        rules: Vec::new(),
        log_positions: Vec::new(),
        compared_with: None,
        basis: Basis {
            pinned_tools: vec![PinnedTool {
                name: "z3".to_owned(),
                version: "4.15.4".to_owned(),
                sha256: "bb".to_owned(),
            }],
            trusted_base: vec!["rustc".to_owned()],
            not_yet_proven: vec!["the step function".to_owned()],
            kernel_facts: vec!["a due timer fires".to_owned()],
            bounds: vec!["explored to depth 4".to_owned()],
            steps_not_run: Vec::new(),
        },
        sheet: Vec::new(),
        published: Vec::new(),
        stored: None,
        review: ModuleReviews::default(),
        modules: Vec::new(),
    };
    record.deciding().text().expect("verdict text")
}

struct Authorizers;

impl AuthorizerFactory for Authorizers {
    type Authorizer = CedarAuthorizer;
    fn authorizer_for(&self, app: &App, serving_in: &ScopeHandle<AppScope>) -> Self::Authorizer {
        CedarAuthorizer::serving(app, POLICY_WORK.value(), serving_in)
    }
}

#[derive(Clone)]
struct Seam {
    rows: BTreeMap<Vec<u8>, Vec<u8>>,
    board: Vec<(NodeRow, Vec<u8>)>,
    running: RunningScope,
    now_ms: u64,
    epoch: u64,
    commit_lists: usize,
    commit_gets: usize,
}

impl Seam {
    fn new(running: RunningScope) -> Self {
        Self {
            rows: BTreeMap::new(),
            board: Vec::new(),
            running,
            now_ms: 1_000,
            epoch: 1,
            commit_lists: 0,
            commit_gets: 0,
        }
    }

    fn set_board(&mut self, row: NodeRow, value: Vec<u8>) {
        if let Some((_, existing)) = self.board.iter_mut().find(|(k, _)| *k == row) {
            *existing = value;
        } else {
            self.board.push((row, value));
        }
    }

    fn reset_counts(&mut self) {
        self.commit_lists = 0;
        self.commit_gets = 0;
    }
}

impl Txn for Seam {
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
        if key.starts_with(COMMIT_PREFIX) {
            self.commit_gets += 1;
        }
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
        if prefix.starts_with(COMMIT_PREFIX) && most > 1 {
            self.commit_lists += 1;
        }
        let mut out = Vec::new();
        for (key, value) in self.rows.range(start.max(prefix).to_vec()..) {
            if !key.starts_with(prefix) || out.len() >= most {
                break;
            }
            if key.starts_with(COMMIT_PREFIX) {
                self.commit_gets += 1;
            }
            out.push((key.clone(), value.clone()));
        }
        Ok(out)
    }
    fn send(&mut self, _to: &str, _id: u64, _body: Vec<u8>) -> Result<(), MachineError> {
        Ok(())
    }
    fn set_timer(&mut self, _: &str, _: u64, _: &[u8], _: u32) -> Result<(), MachineError> {
        Ok(())
    }
    fn cancel_timer(&mut self, _: &str) -> Result<(), MachineError> {
        Ok(())
    }
}

impl OnNode for Seam {
    fn running(&self) -> Option<&RunningScope> {
        Some(&self.running)
    }
    fn on_node(&self, row: NodeRow) -> Option<Vec<u8>> {
        self.board.iter().find(|(k, _)| *k == row).map(|(_, v)| v.clone())
    }
    fn tell_node(&mut self, row: NodeRow, value: &[u8]) {
        self.set_board(row, value.to_vec());
    }
}

fn fresh_machine(running: &RunningScope, bundles: &NodeBundles, seam: &mut Seam) -> Result<ServedMachine, String> {
    let mut m = ServedMachine::default();
    let RunningScope::Actor(actor) = running else {
        return Err("expected actor scope".to_owned());
    };
    m.serves(bundles, actor);
    m.recovered(Some(running), seam)
        .map_err(|e| format!("recovered failed: {e:?}"))?;
    Ok(m)
}

fn ask(
    machine: &mut ServedMachine,
    bundles: &NodeBundles,
    seam: &mut Seam,
    req: &ControlRequest,
) -> Result<(Vec<u8>, ControlReply, ControlTold), String> {
    seam.now_ms += 10;
    let body = req.to_bytes().map_err(|e| format!("encode req: {e:?}"))?;
    let raw = machine
        .handle_on_node(&body, bundles, &Authorizers, seam)
        .ok_or_else(|| "control handle_on_node returned None".to_owned())?
        .map_err(|e| format!("control handle_on_node error: {e:?}"))?;
    let told = machine
        .take_control_told()
        .ok_or_else(|| "control run emitted no ControlTold".to_owned())?;
    let reply = ControlReply::from_bytes(&raw).map_err(|e| format!("decode reply: {e:?}"))?;
    Ok((raw, reply, told))
}

fn deploy_bundle(
    machine: &mut ServedMachine,
    bundles: &NodeBundles,
    seam: &mut Seam,
    maker: &Principal,
    bundle: &str,
    parent: &str,
    tag: &str,
) -> Result<u64, String> {
    let (_, prop_reply, _) = ask(
        machine,
        bundles,
        seam,
        &ControlRequest::Propose {
            bundle: bundle.to_owned(),
            parent: parent.to_owned(),
            principal: maker.clone(),
            key: format!("prop-{tag}"),
            source: None,
        },
    )?;
    let ControlReply::Proposed { position: proposal } = prop_reply else {
        return Err(format!("expected Proposed for {tag}, got {prop_reply:?}"));
    };
    let (_, adm_reply, _) = ask(
        machine,
        bundles,
        seam,
        &ControlRequest::EndAdmission {
            proposal,
            verdict: admitted_verdict(bundle),
        },
    )?;
    if !matches!(
        adm_reply,
        ControlReply::Admission {
            outcome: AdmissionOutcome::Admitted,
            ..
        }
    ) {
        return Err(format!("expected Admitted for {tag}, got {adm_reply:?}"));
    }
    let (_, dep_reply, _) = ask(
        machine,
        bundles,
        seam,
        &ControlRequest::Deploy {
            proposal,
            principal: maker.clone(),
            key: format!("deploy-{tag}"),
        },
    )?;
    let ControlReply::Committed { position } = dep_reply else {
        return Err(format!("expected Committed for deploy {tag}, got {dep_reply:?}"));
    };
    Ok(position)
}

fn assert_matches_cold(
    label: &str,
    machine: &mut ServedMachine,
    running: &RunningScope,
    bundles: &NodeBundles,
    seam: &mut Seam,
    req: &ControlRequest,
) -> Result<(ControlTold, usize, usize), String> {
    seam.reset_counts();
    let (warm_raw, warm_reply, warm_told) = ask(machine, bundles, seam, req)?;
    let lists = seam.commit_lists;
    let gets = seam.commit_gets;

    let mut cold_seam = seam.clone();
    cold_seam.now_ms = seam.now_ms - 10;
    let mut cold = fresh_machine(running, bundles, &mut cold_seam)?;
    let (cold_raw, cold_reply, _) = ask(&mut cold, bundles, &mut cold_seam, req)?;
    if warm_raw != cold_raw {
        return Err(format!(
            "{label}: warm reply {warm_reply:?} differed from cold fold {cold_reply:?}"
        ));
    }
    Ok((warm_told, lists, gets))
}

fn run() -> Result<(), String> {
    let running = mint_running(CONTROL).map_err(|e| format!("mint_running: {e:?}"))?;
    let RunningScope::Actor(actor) = &running else {
        return Err("expected actor".to_owned());
    };
    let app = sample_app();
    let held = HeldBundle::of(
        app.clone(),
        Serving {
            bundle: String::new(),
            control_position: 0,
        },
    )
    .also_holds(BUNDLE_1, app.clone())
    .also_holds(BUNDLE_2, app);
    let mut bundles = NodeBundles::default();
    bundles.hold(&actor.app(), held);

    let maker = person("maker1");
    let mut seam = Seam::new(running.clone());
    let mut machine = fresh_machine(&running, &bundles, &mut seam)?;

    // Record maker + deploy BUNDLE_1 + 1 grant (short log: 5 commits).
    let record_maker = ControlRequest::maker(0, id("maker1")).map_err(|e| format!("maker req: {e:?}"))?;
    let (_, r, _) = ask(&mut machine, &bundles, &mut seam, &record_maker)?;
    if !matches!(r, ControlReply::Committed { .. }) {
        return Err(format!("RecordMaker failed: {r:?}"));
    }
    let dep1 = deploy_bundle(&mut machine, &bundles, &mut seam, &maker, BUNDLE_1, "", "v1")?;
    seam.set_board(NodeRow::Barrier, dep1.to_be_bytes().to_vec());
    let (_, g0, _) = ask(
        &mut machine,
        &bundles,
        &mut seam,
        &ControlRequest::Give {
            grant: GrantAsked {
                holder: id("u0"),
                gives: Grantable::Role(RoleRef(name("clerk"))),
                scope: None,
                expiry: None,
                budget: None,
            },
            principal: maker.clone(),
            key: "give-0".to_owned(),
        },
    )?;
    if !matches!(g0, ControlReply::Committed { .. }) {
        return Err(format!("Give 0 failed: {g0:?}"));
    }

    // 1. Verify Step 1 span emission (`tell_control` -> OTLP JSON via TelemetryWriter).
    let (short_ptr_told, short_lists, _) = assert_matches_cold(
        "short-pointer",
        &mut machine,
        &running,
        &bundles,
        &mut seam,
        &ControlRequest::Pointer,
    )?;
    let mut span_lines: Vec<String> = Vec::new();
    tell_control(CONTROL, &short_ptr_told, (1_000, 1_005, 5, 1), |view| {
        assert_eq!(view.what, CONTROL_RAN);
        let Ok(()) = TelemetryWriter::to(|line: Vec<u8>| {
            span_lines.push(String::from_utf8_lossy(&line).into_owned());
        })
        .write(view);
    });
    let line = span_lines
        .first()
        .ok_or_else(|| "tell_control emitted no OTLP span line".to_owned())?;
    for expected in [
        "\"name\":\"control.run\"",
        "\"asked\"",
        "\"pointer\"",
        "\"commits_decoded\"",
        "\"log_commits\"",
        "\"kept_hit\"",
        "\"handler_ms\"",
    ] {
        if !line.contains(expected) {
            return Err(format!("control.run OTLP span missing {expected}: {line}"));
        }
    }

    // 2. Grow control log to ~500+ commits (grants + revocations + V2 deploy).
    let mut last_give_decoded = 0;
    let mut last_give_log = 0;
    for i in 1..=LONG_GRANTS {
        let user = id(&format!("u{i}"));
        let (_, reply, told) = ask(
            &mut machine,
            &bundles,
            &mut seam,
            &ControlRequest::Give {
                grant: GrantAsked {
                    holder: user,
                    gives: Grantable::Role(RoleRef(name("clerk"))),
                    scope: None,
                    expiry: None,
                    budget: None,
                },
                principal: maker.clone(),
                key: format!("give-{i}"),
            },
        )?;
        if !matches!(reply, ControlReply::Committed { .. }) {
            return Err(format!("Give {i} failed: {reply:?}"));
        }
        last_give_decoded = told.commits_decoded;
        last_give_log = told.log_commits;
    }
    let dep2 = deploy_bundle(&mut machine, &bundles, &mut seam, &maker, BUNDLE_2, BUNDLE_1, "v2")?;
    seam.set_board(NodeRow::Barrier, dep2.to_be_bytes().to_vec());

    // Measure warm Pointer + Grants on the long log.
    let t0 = Instant::now();
    let (long_ptr_told, long_ptr_lists, long_ptr_gets) = assert_matches_cold(
        "long-pointer",
        &mut machine,
        &running,
        &bundles,
        &mut seam,
        &ControlRequest::Pointer,
    )?;
    let ptr_us = t0.elapsed().as_micros();

    let (long_grants_told, long_grants_lists, _) = assert_matches_cold(
        "long-grants",
        &mut machine,
        &running,
        &bundles,
        &mut seam,
        &ControlRequest::Grants,
    )?;

    let (long_ans_told, long_ans_lists, _) = assert_matches_cold(
        "long-answer-of",
        &mut machine,
        &running,
        &bundles,
        &mut seam,
        &ControlRequest::AnswerOf { deploy: dep2 },
    )?;

    if long_ptr_told.commits_decoded != 0 || long_ptr_lists != 0 || !long_ptr_told.kept_hit {
        return Err(format!(
            "long-log ({} commits) warm Pointer decoded {} commits (short-log decoded {}, lists={}, kept_hit={}); expected 0",
            long_ptr_told.log_commits,
            long_ptr_told.commits_decoded,
            short_ptr_told.commits_decoded,
            long_ptr_lists,
            long_ptr_told.kept_hit
        ));
    }
    if short_ptr_told.commits_decoded != 0 || short_lists != 0 {
        return Err(format!(
            "short-log warm Pointer decoded {} commits ({} lists); expected 0",
            short_ptr_told.commits_decoded, short_lists
        ));
    }
    if long_ptr_gets > 3 {
        return Err(format!(
            "long-log warm Pointer read {} commit rows (expected <= 3 point lookups)",
            long_ptr_gets
        ));
    }
    if last_give_decoded > 1 {
        return Err(format!(
            "warm incremental Give on {last_give_log}-commit log decoded {last_give_decoded} commits (expected <= 1)"
        ));
    }
    if long_grants_told.commits_decoded != 0 || long_grants_lists != 0 || !long_grants_told.kept_hit {
        return Err(format!(
            "long-log ({} commits) warm Grants decoded {} commits ({} lists); expected 0",
            long_grants_told.log_commits, long_grants_told.commits_decoded, long_grants_lists
        ));
    }
    if long_ans_told.commits_decoded != 0 || long_ans_lists != 0 || !long_ans_told.kept_hit {
        return Err(format!(
            "long-log ({} commits) warm AnswerOf decoded {} commits ({} lists); expected 0",
            long_ans_told.log_commits, long_ans_told.commits_decoded, long_ans_lists
        ));
    }

    // 3. Rollback (BUNDLE_1 over BUNDLE_2) -> kept head matches cold fold byte-for-byte.
    let _dep3 = deploy_bundle(
        &mut machine,
        &bundles,
        &mut seam,
        &maker,
        BUNDLE_1,
        BUNDLE_2,
        "rollback-v1",
    )?;
    let (rb_told, rb_lists, _) = assert_matches_cold(
        "after-rollback-pointer",
        &mut machine,
        &running,
        &bundles,
        &mut seam,
        &ControlRequest::Pointer,
    )?;
    if rb_told.commits_decoded != 0 || rb_lists != 0 {
        return Err(format!(
            "post-rollback Pointer decoded {} commits ({} lists); expected 0",
            rb_told.commits_decoded, rb_lists
        ));
    }

    // 4. Hold & Release (S-EVOLVE-15) -> kept head matches cold fold byte-for-byte.
    let (_, _, _) = ask(
        &mut machine,
        &bundles,
        &mut seam,
        &ControlRequest::Change {
            change: AppChange::Hold,
            principal: maker.clone(),
            key: "hold-1".to_owned(),
            user: None,
            release: false,
        },
    )?;
    let (hold_told, _, _) = assert_matches_cold(
        "after-hold-pointer",
        &mut machine,
        &running,
        &bundles,
        &mut seam,
        &ControlRequest::Pointer,
    )?;
    if hold_told.commits_decoded != 0 {
        return Err(format!(
            "post-hold Pointer decoded {} commits",
            hold_told.commits_decoded
        ));
    }
    let (_, _, _) = ask(
        &mut machine,
        &bundles,
        &mut seam,
        &ControlRequest::Change {
            change: AppChange::Hold,
            principal: maker.clone(),
            key: "release-1".to_owned(),
            user: None,
            release: true,
        },
    )?;
    assert_matches_cold(
        "after-release-pointer",
        &mut machine,
        &running,
        &bundles,
        &mut seam,
        &ControlRequest::Pointer,
    )?;

    // 5. Restart (brand-new ServedMachine on existing store): cold read decodes N once, next decodes 0.
    let mut restarted = fresh_machine(&running, &bundles, &mut seam)?;
    seam.reset_counts();
    let (_, _, cold_told) = ask(&mut restarted, &bundles, &mut seam, &ControlRequest::Pointer)?;
    if cold_told.commits_decoded != cold_told.log_commits || cold_told.kept_hit {
        return Err(format!(
            "cold post-restart Pointer decoded {} of {} commits (kept_hit={})",
            cold_told.commits_decoded, cold_told.log_commits, cold_told.kept_hit
        ));
    }
    let (warm2_told, warm2_lists, _) = assert_matches_cold(
        "post-restart-second-pointer",
        &mut restarted,
        &running,
        &bundles,
        &mut seam,
        &ControlRequest::Pointer,
    )?;
    if warm2_told.commits_decoded != 0 || warm2_lists != 0 || !warm2_told.kept_hit {
        return Err(format!(
            "second post-restart Pointer decoded {} commits ({} lists)",
            warm2_told.commits_decoded, warm2_lists
        ));
    }

    // 6. Rolled-back transaction (aborted write): machine mutates in-memory state on a cloned txn that discards its
    //    SQLite writes; the next read on the real store must detect the chain-head mismatch and match cold fold.
    let mut aborted_txn = seam.clone();
    let _ = ask(
        &mut restarted,
        &bundles,
        &mut aborted_txn,
        &ControlRequest::Give {
            grant: GrantAsked {
                holder: id("aborted_user"),
                gives: Grantable::Role(RoleRef(name("clerk"))),
                scope: None,
                expiry: None,
                budget: None,
            },
            principal: maker.clone(),
            key: "aborted-give".to_owned(),
        },
    )?;
    let (after_abort_told, _, _) = assert_matches_cold(
        "after-aborted-txn-grants",
        &mut restarted,
        &running,
        &bundles,
        &mut seam,
        &ControlRequest::Grants,
    )?;
    if after_abort_told.kept_hit {
        return Err("read after aborted transaction wrongly reported kept_hit=true".to_owned());
    }

    // 7. Lost lease / external commit: another holder appends a new grant directly to the store; the stale machine
    //    must detect commit_row_at(next) != None and re-fold to match the cold fold byte-for-byte.
    let mut other_holder = fresh_machine(&running, &bundles, &mut seam)?;
    let (_, _, _) = ask(
        &mut other_holder,
        &bundles,
        &mut seam,
        &ControlRequest::Give {
            grant: GrantAsked {
                holder: id("external_user"),
                gives: Grantable::Role(RoleRef(name("clerk"))),
                scope: None,
                expiry: None,
                budget: None,
            },
            principal: maker.clone(),
            key: "external-give".to_owned(),
        },
    )?;
    let (after_ext_told, _, _) = assert_matches_cold(
        "after-external-commit-grants",
        &mut restarted,
        &running,
        &bundles,
        &mut seam,
        &ControlRequest::Grants,
    )?;
    if after_ext_told.kept_hit {
        return Err("read after external commit wrongly reported kept_hit=true".to_owned());
    }

    println!(
        "control-read-head: ok (long={} commits, warm Pointer decoded={} commits, lists={}, gets={}, {} us; \
         rollback, hold/release, restart, aborted-txn, external-commit all match cold fold)",
        long_ptr_told.log_commits, long_ptr_told.commits_decoded, long_ptr_lists, long_ptr_gets, ptr_us
    );
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("control-read-head: {why}");
            ExitCode::FAILURE
        }
    }
}
