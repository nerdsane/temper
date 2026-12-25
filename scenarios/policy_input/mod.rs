//! An app whose policy reads its move's own input is refused at admission, so no node ever serves one (S-AUTH-05's
//! reading of 1 December 2026, focus-temper-v2: no author can write such a condition in Quint, so the kernel would hold
//! a path no scenario reaches). A request's input is what the request gives: a key its body gives, or the hash and size
//! of the bytes it uploads. A key the kernel fills (the principal, who they act for, the commit's time, a value the
//! spec writes) is not, and a condition may still read it.
//!
//! Quint can't write the condition, so the IR is made here, as the counter's own with one statement more, and goes
//! through the loader's checks every bundle goes through (`check_app`). Admission runs outside the cluster, so what its
//! run leaves in the admission store is made from what those checks said: the gate's own refused record if they refused
//! the IR, and otherwise the counter's admitting record on this bundle, storing the IR.
//!
//! The run's first tenant installs the suite's apps with the seed's faults held, and the faults then begin. Its person
//! makes an app of their own and proposes that bundle as its first. The person must be told `refused_by_admission`,
//! naming `PolicyReadsInput`. Each seed takes one of the cases in `cases`, in turn: a permit, a forbid, a read deep in
//! a condition, and a read of the stored bytes' key. Before that, on every seed, the same checks must take the counter
//! with a statement that reads each key the kernel fills. Every invariant judges every step.
//!
//! Each request is sent again under its one key while it is told 503, 202 or nothing, `ATTEMPTS` times under the seed's
//! faults and, if none of those ended it, `ATTEMPTS` more once they stop.
//!
//! It claims nothing (docs/DST-CLAIMS.md): what it holds is a reading of S-AUTH-05, whose own defect is another.

use temper_api::ApiAnswer;
use temper_check::gate::{Judged, PARSE, bundle_hash, verdict_record_of};
use temper_check::loader::LoadRefusal;
use temper_check::loader_checks::{Ceilings, LoaderRefusal, check_app};
use temper_ir::encoding::value_to_ir_bytes;
use temper_ir::kinds::App;
use temper_ir::kinds::expr::{BinaryOp, Expr, ManyOp, UnaryOp};
use temper_ir::kinds::policy::{ActionRef, Decision, RecordRef, Statement, What, Who};
use temper_ir::kinds::principal::{CallerKind, Cause};
use temper_ir::limits::{DESTINATION_DEADLINE_CEILING, DepthLeft, RECURSION};
use temper_ir::schema::{InputKey, InputSource, ServerSource};
use temper_ir::values::{Name, Type};
use temper_ir::verdict_record::VerdictRecord;
use temper_sim::Failure;

use crate::client::To;
use crate::suite::apps::{self, Loaded, Place};
use crate::suite::caller::{Claims, Issuer};
use crate::suite::front;
use crate::suite::storm::{AUDIENCE, Run, person_of};
use crate::{Ending, Entry};

pub const SCENARIOS: &[Entry] = &[Entry {
    name: "a_policy_that_reads_input_is_refused_at_admission",
    run: a_policy_that_reads_input_is_refused_at_admission,
}];

/// The counter's record type, its first move and the one key that move's caller gives.
const COUNTER: &str = "Counter";
const START: &str = "start";
const FROM_COUNT: &str = "from_count";
/// What the API answers a proposal admission refused, and what that refusal names.
const REFUSED: &str = "refused_by_admission";
const READS_INPUT: &str = "PolicyReadsInput";
/// How many times a request is sent under the faults, and how many more once they stop.
const ATTEMPTS: usize = 8;

pub fn a_policy_that_reads_input_is_refused_at_admission(seed: u64) -> Ending {
    let mut run = match Run::start_set_up_before_the_faults(seed, vec![]) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let judged = refused(&mut run).err();
    run.ended(judged)
}

/// One statement more for the counter, and any key its first move gains for that statement to read.
struct Case {
    said: &'static str,
    key: Option<InputKey>,
    statement: Statement,
}

fn refused(run: &mut Run) -> Result<(), Failure> {
    let counter = apps::counter().map_err(|why| failed(run, why))?;
    the_kernels_keys_are_read(&counter.app).map_err(|why| failed(run, why))?;
    let mut cases = cases();
    let at = usize::try_from(run.swarm.seed).unwrap_or_default() % cases.len();
    let case = cases.swap_remove(at);
    let said = case.said;
    let version = judged(&counter, case).map_err(|why| failed(run, why))?;

    let Some(made) = run.made.first().cloned() else {
        return Err(failed(run, "nothing tested: the run made no tenant".to_owned()));
    };
    let person = (made.issuer.clone(), person_of(0, &made.tenant));
    let mut quiet = false;
    let app = until_ended(
        run,
        &mut quiet,
        &person,
        ("/apps", "policy-input-app"),
        r#"{"readable_name":"policy input"}"#,
    )?;
    let made_app = app.as_ref().filter(|app| front::done(app));
    let Some(id) = made_app.and_then(|app| front::said(app, "app")) else {
        return Err(failed(
            run,
            format!("nothing tested: the person's app was told {}", told(app.as_ref())),
        ));
    };
    let (Ok(tenant), Ok(app)) = (u128::from_str_radix(&made.tenant, 16), u128::from_str_radix(&id, 16)) else {
        return Err(failed(
            run,
            format!("a made tenant's or app's id is no hex: {}, {id}", made.tenant),
        ));
    };
    // The operator's run of admission on the bundle left its record in the app's place in the storm's store.
    apps::admit(&run.front.store, &Place { tenant, app }.actor(""), &version);
    let path = format!("/apps/{id}/bundles");
    let answer = until_ended(
        run,
        &mut quiet,
        &person,
        (&path, "policy-input-version"),
        &version.written,
    )?;
    let answer = told(answer.as_ref());
    if !answer.contains(REFUSED) || !answer.contains(READS_INPUT) {
        return Err(failed(
            run,
            format!("the proposal of an app with {said} was told {answer}, not {REFUSED} naming {READS_INPUT}"),
        ));
    }
    Ok(())
}

/// The statements that read what the request gives, each with a key its first move needs for it.
fn cases() -> Vec<Case> {
    let below_zero = || binary(BinaryOp::Less, Expr::Input(name(FROM_COUNT)), zero());
    let bytes = InputKey {
        name: name("bytes"),
        ty: Type::Blob,
        source: InputSource::Server(ServerSource::StoredBytes),
    };
    let deep = Expr::Many(
        ManyOp::And,
        vec![
            Expr::CausedBy(Cause::Request),
            Expr::Unary(UnaryOp::Not, Box::new(below_zero())),
        ],
    );
    vec![
        Case {
            said: "a permit that reads a key of its move's input",
            key: None,
            statement: on_start(
                Decision::Permit,
                binary(BinaryOp::GreaterOrEqual, Expr::Input(name(FROM_COUNT)), zero()),
            ),
        },
        Case {
            said: "a forbid that reads a key of its move's input",
            key: None,
            statement: on_start(Decision::Forbid, below_zero()),
        },
        Case {
            said: "a permit that reads a key of its move's input deep in its condition",
            key: None,
            statement: on_start(Decision::Permit, deep),
        },
        Case {
            said: "a permit that reads the hash and size of the bytes its move uploads",
            statement: on_start(Decision::Permit, read_itself(&bytes)),
            key: Some(bytes),
        },
    ]
}

/// The loader's checks take the counter with a statement that reads each key the kernel fills.
fn the_kernels_keys_are_read(counter: &App) -> Result<(), String> {
    let filled = [
        ("principal", Type::Principal, ServerSource::Principal),
        ("person", Type::User, ServerSource::ActingFor),
        ("at", Type::Time, ServerSource::CommitTime),
        ("fixed", Type::Int, ServerSource::Spec(apps::int(0))),
    ];
    for (called, ty, source) in filled {
        let key = InputKey {
            name: name(called),
            ty,
            source: InputSource::Server(source),
        };
        let case = Case {
            said: "a permit that reads a key the kernel fills",
            statement: on_start(Decision::Permit, read_itself(&key)),
            key: Some(key),
        };
        let said = case.said;
        checked(&with(counter, case)?).map_err(|refusal| {
            format!("the loader's checks refuse an app with {said} ({called}), which is not its input: {refusal:?}")
        })?;
    }
    Ok(())
}

/// The counter's IR with this case's statement and key.
fn with(counter: &App, case: Case) -> Result<App, String> {
    let mut app = counter.clone();
    let start = app.actions.iter_mut().find(|action| action.name.as_str() == START);
    let start = start.ok_or_else(|| format!("nothing tested: the counter has no move {START}"))?;
    if start.input.key(&name(FROM_COUNT)).is_none() {
        return Err(format!(
            "nothing tested: the counter's {START} takes no key {FROM_COUNT}"
        ));
    }
    start.input.keys.extend(case.key);
    app.policy.statements.push(case.statement);
    Ok(app)
}

fn checked(app: &App) -> Result<(), LoaderRefusal> {
    let ceilings = Ceilings {
        destination_deadline: DESTINATION_DEADLINE_CEILING.value(),
    };
    check_app(app, &ceilings)
}

/// A first bundle of an app, the counter's text with a line of its own, and the record admission journals on it when
/// its IR is the counter's with this case's statement (the module's head says how that record is made).
fn judged(counter: &Loaded, case: Case) -> Result<Loaded, String> {
    let app = with(&counter.app, case)?;
    let written = format!("{}// A bundle whose policy reads its move's input.\n", counter.written);
    let hash = bundle_hash(written.as_bytes());
    let record = match checked(&app) {
        Err(refusal) => {
            let why = format!("{PARSE}: {:?}", LoadRefusal::Checks(refusal));
            verdict_record_of(written.as_bytes(), Judged::stopped_at(PARSE, why), vec![])
        }
        Ok(()) => {
            let depth = || DepthLeft::of(RECURSION);
            let ir = value_to_ir_bytes(&app, depth(), depth())
                .map_err(|why| format!("the IR whose policy reads input has no bytes: {why:?}"))?;
            let mut record = VerdictRecord::read(&counter.journaled.1).ok_or("the counter's verdict is no record")?;
            record.key.bundle = hash.clone();
            record.stored = Some(ir.as_slice().to_vec());
            record
        }
    };
    let text = record
        .text()
        .map_err(|why| format!("the record on the bundle whose policy reads input has no text: {why:?}"))?;
    Ok(Loaded {
        app,
        hash,
        written,
        journaled: (record.key.file_name(), text),
        artefacts: vec![],
    })
}

/// A statement for any person on the counter's first move, under this condition.
fn on_start(decision: Decision, condition: Expr) -> Statement {
    Statement {
        decision,
        who: Who::Caller(CallerKind::Person),
        what: What::Moves {
            record: RecordRef(name(COUNTER)),
            actions: vec![ActionRef(name(START))],
        },
        condition: Some(condition),
    }
}

/// A condition that reads this key and holds whatever it is.
fn read_itself(key: &InputKey) -> Expr {
    let read = || Expr::Input(key.name.clone());
    binary(BinaryOp::Equal, read(), read())
}

fn binary(op: BinaryOp, one: Expr, two: Expr) -> Expr {
    Expr::Binary(op, Box::new(one), Box::new(two))
}

fn zero() -> Expr {
    Expr::Literal(apps::int(0))
}

fn name(text: &str) -> Name {
    Name::parse(text).expect("a name in this scenario's IR is a name")
}

/// A POST of this body at this path, signed as this person, under this key, until it is ended: `ATTEMPTS` times under
/// the faults, and, if none of those ended it, `ATTEMPTS` more once they stop: its last answer.
fn until_ended(
    run: &mut Run,
    quiet: &mut bool,
    (issuer, subject): &(Issuer, String),
    (path, key): (&str, &str),
    body: &str,
) -> Result<Option<ApiAnswer>, Failure> {
    let mut last = None;
    for attempt in 0..2 * ATTEMPTS {
        if attempt >= ATTEMPTS && !*quiet {
            run.sim.quiet(&mut run.judge)?;
            run.drain()?;
            *quiet = true;
        }
        let (issuer, subject) = (issuer.clone(), subject.clone());
        let (path, key, body) = (path.to_owned(), key.to_owned(), body.to_owned());
        let request = Box::new(move |now_ms: u64| {
            let credential = issuer.signed(&Claims::of(AUDIENCE, &subject, now_ms));
            front::post(&path, &key, Some(&credential), &body)
        });
        last = run.at_a_front(To::Any, None, request)?;
        if last
            .as_ref()
            .is_some_and(|answer| !front::unavailable(answer) && !front::under_way(answer))
        {
            break;
        }
    }
    Ok(last)
}

fn told(answer: Option<&ApiAnswer>) -> String {
    answer.map_or_else(
        || "nothing".to_owned(),
        |answer| format!("{} {}", answer.status, String::from_utf8_lossy(&answer.body)),
    )
}

fn failed(run: &Run, message: String) -> Failure {
    Failure {
        seed: run.swarm.seed,
        transition: run.sim.world().transition(),
        message,
        trace: run.sim.trace_hash(),
    }
}
