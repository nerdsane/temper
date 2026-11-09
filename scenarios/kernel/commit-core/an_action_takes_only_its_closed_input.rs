//! covers = ["S-IR-06"]
//! route = "dst"
//!
//! An action's input is closed and typed: on the real machine, a request with a key its action does not declare, a key
//! the kernel gives, a value of the wrong type, a key given twice or a required key left out is refused with a reason
//! naming the key, and its log is as it was. What the kernel gives comes only from what it holds of the verified
//! caller and the commit, so what it stores of who asked and when is that, whatever the request says. A fire takes
//! what its arming's caller was, not whoever delivered it.
use crate::Ending;
use crate::kernel_commit_core::books::{
    self, Script, action, from, input, int, move_of, name, request_of, script_then_faults, set, taking,
};
use crate::kernel_commit_core::orders::{LogRule, LogView};
use temper_ir::kinds::App;
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::schema::{InputKey, InputSource, ServerSource};
use temper_ir::values::{OpaqueId, Time, Type, Value};
use temper_kernel::commit::{CommitKey, CommitRecord, MachineFrom, MoveRequest, MoveTable, RefusedFor, Serving};
use temper_sim::{Failure, Request, Schedule};
use temper_step::TransitionTable;

const ACCOUNT: &str = "signed";
const ACCOUNTS: [&str; 2] = ["i0", "i1"];

fn server(key: &str, ty: Type, source: ServerSource) -> InputKey {
    InputKey {
        name: name(key),
        ty,
        source: InputSource::Server(source),
    }
}

fn app() -> App {
    let mut app = books::app();
    if let Some(account) = app.records.iter_mut().find(|record| record.name == name("Account")) {
        account.fields.extend([
            books::field("signed_by", Type::Principal, None),
            books::field("signed_for", Type::User, None),
            books::field("signed_at", Type::Time, None),
            books::field("stated", Type::Text, None),
        ]);
    }
    let mut sign = action(
        "Sign",
        "Account",
        from(&["Active"]),
        vec![
            set("signed_by", input("by")),
            set("signed_for", input("for_whom")),
            set("signed_at", input("at")),
            set("stated", input("stated")),
            set(
                "balance",
                books::binary(
                    temper_ir::kinds::expr::BinaryOp::Add,
                    books::own("Account", "balance"),
                    input("amount"),
                ),
            ),
        ],
        vec![],
    );
    sign.input = taking(&[("amount", Type::Int)]);
    sign.input.keys.extend([
        server("by", Type::Principal, ServerSource::Principal),
        server("for_whom", Type::User, ServerSource::ActingFor),
        server("at", Type::Time, ServerSource::CommitTime),
        server(
            "stated",
            Type::Text,
            ServerSource::Spec(Value::Text("as the spec says".to_owned())),
        ),
    ]);
    app.actions.push(sign);
    // Under a real default deny these moves need their permits. Who may move is not what this scenario asks.
    app.policy = books::everyone_moves(&app.actions);
    app
}

#[derive(Debug)]
struct SigningApp;
impl MoveTable for SigningApp {
    fn table() -> TransitionTable {
        TransitionTable::new(app())
    }
    fn serving() -> Serving {
        Serving {
            bundle: books::BUNDLE.to_owned(),
            control_position: books::CONTROL_POSITION,
        }
    }
}

type Signing = MachineFrom<SigningApp>;

/// Who asks here, as the door would verify them.
fn asker(agent: &str, person: &str) -> Principal {
    Principal::verified(
        CallerKind::AgentForPerson,
        OpaqueId::new(agent.to_owned()),
        Some(OpaqueId::new(person.to_owned())),
    )
}

#[derive(Debug, Default)]
struct FromTheKernelAlone {
    next_key: u64,
    /// Each request by its key.
    sent: std::collections::BTreeMap<String, MoveRequest>,
}

impl FromTheKernelAlone {
    fn send(&mut self, request: MoveRequest) -> MoveRequest {
        self.sent.insert(request.key.clone(), request.clone());
        request
    }

    fn hold(&self, commit: &CommitRecord) -> Result<(), String> {
        if commit.action != name("Sign") {
            return Ok(());
        }
        let CommitKey::Caller(key) = &commit.key else {
            return Err(format!("its key is {:?}", commit.key));
        };
        let Some(request) = self.sent.get(key) else {
            return Err(format!("its key {key:?} is no request's"));
        };
        let Some(wrote) = commit.written.iter().find(|one| one.record == name("Account")) else {
            return Err("it wrote no account".to_owned());
        };
        let holds = |field: &str, value: Value| {
            if wrote.fields.get(&name(field)) == Some(&value) {
                Ok(())
            } else {
                Err(format!(
                    "it stored {:?} as {field}, and the kernel had {value:?}",
                    wrote.fields.get(&name(field))
                ))
            }
        };
        let person = request
            .principal
            .acting_for()
            .cloned()
            .ok_or("its caller acts for nobody")?;
        holds("signed_by", Value::Principal(request.principal.clone()))?;
        holds("signed_for", Value::User(person))?;
        holds("signed_at", Value::Time(commit.commit_time.clone()))?;
        holds("stated", Value::Text("as the spec says".to_owned()))
    }
}

impl LogRule for FromTheKernelAlone {
    fn view(&mut self, view: &LogView) -> Result<(), String> {
        for commit in &view.commits {
            self.hold(commit).map_err(|why| {
                format!(
                    "{} on node {}, {} at position {}: {why}",
                    view.actor,
                    view.node,
                    commit.action.as_str(),
                    commit.position
                )
            })?;
        }
        Ok(())
    }
    fn next(&mut self, rng: &mut Schedule) -> Option<Request> {
        self.next_key += 1;
        let key = format!("work-{}", self.next_key);
        let account = ACCOUNTS[rng.choose(ACCOUNTS.len())];
        let request = if rng.choose(3) == 0 {
            move_of("Open", account, &key, vec![])
        } else {
            let mut request = move_of("Sign", account, &key, vec![("amount", int(1))]);
            request.principal = asker(
                &format!("agent-{}", rng.choose(3)),
                &format!("person-{}", rng.choose(3)),
            );
            request
        };
        Some(request_of(&self.send(request)))
    }
}

type Run = Script<Signing, FromTheKernelAlone>;

fn asked(run: &mut Run, keys: Vec<(&str, Value)>) -> MoveRequest {
    run.eyes.rule.next_key += 1;
    let key = format!("script-{}", run.eyes.rule.next_key);
    let request = move_of("Sign", ACCOUNT, &key, keys);
    run.eyes.rule.send(request)
}

fn is_bad_input(reason: &RefusedFor, key: &str) -> bool {
    matches!(reason, RefusedFor::BadInput { why } if why.contains(key))
}

fn refused(run: &mut Run, keys: Vec<(&str, Value)>, says: &str) -> Result<(), Failure> {
    let request = asked(run, keys);
    let reason = run.refused(1, &request)?;
    if !is_bad_input(&reason, says) {
        return run.fail(format!(
            "{:?} was refused for {reason:?}, which names no {says}",
            request.input
        ));
    }
    Ok(())
}

fn script(run: &mut Run) -> Result<(), Failure> {
    let open = move_of("Open", ACCOUNT, "open", vec![]);
    run.moved(1, &open)?;
    let amount = || ("amount", int(1));
    refused(run, vec![amount(), ("no_such_key", int(1))], "no_such_key")?;
    refused(
        run,
        vec![amount(), ("by", Value::Principal(asker("forged", "forged")))],
        "ServerDerived",
    )?;
    refused(
        run,
        vec![
            amount(),
            ("at", Value::Time(Time(temper_ir::values::Int::from_i128(1)))),
        ],
        "ServerDerived",
    )?;
    refused(run, vec![("amount", Value::Text("one".to_owned()))], "WrongType")?;
    refused(run, vec![amount(), amount()], "Repeated")?;
    refused(run, vec![], "Missing")?;
    // What the kernel gives is the verified caller's, each time.
    let mut first = asked(run, vec![amount()]);
    first.principal = asker("agent-a", "person-a");
    run.eyes.rule.send(first.clone());
    run.moved(1, &first)?;
    let mut second = asked(run, vec![amount()]);
    second.principal = asker("agent-b", "person-b");
    run.eyes.rule.send(second.clone());
    let at = run.moved(1, &second)?;
    let commit = run.commit_at(1, ACCOUNT, at)?;
    let wrote = commit.written.iter().find(|one| one.record == name("Account"));
    let by = wrote.and_then(|one| one.fields.get(&name("signed_by")));
    if by != Some(&Value::Principal(second.principal.clone())) {
        return run.fail(format!("a move by {:?} stored {by:?} as who signed", second.principal));
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    script_then_faults::<Signing, _>(seed, books::under_faults(), FromTheKernelAlone::default(), script)
}
