//! A kernel move as its cause brings it to the kernel machine, for a check's fixture rows. The commit that left it
//! is stored in the actor's log beside the machine, as a holder restoring that log would find it, and then the
//! machine's own path for that cause runs: an intent from the actor's wake-up, a message as the copy a sending
//! actor's wake-up sends, received, and a module's or an outside effect's answer as the node-local task that ran
//! it tells the actor. So what decides and journals these moves on a node decides and journals them here, and
//! nothing here decides one. A request and a timer's fire each check delivers for itself.
//!
//! What this stands in for is what the host does around those paths: it moves the copy from one actor to the
//! other, and it plays the module and the outside destination, whose answers are the bytes a node would hand in.

use std::collections::BTreeMap;

use temper_ir::json::{Json, to_json};
use temper_ir::kinds::App;
use temper_ir::kinds::action::{ModulePaths, OutcomePaths};
use temper_ir::kinds::principal::Cause;
use temper_ir::limits::{Count, DepthLeft, RECURSION};
use temper_ir::values::{Int, Name, OpaqueId, Time, Value};
use temper_kernel::caller::CauseStanding;
use temper_kernel::commit::{
    CommitCause, CommitKey, CommitRecord, MoveMachine, MoveReply, MoveRequest, Serving, WrittenRecord,
};
use temper_kernel::effects::{AskedEffect, AttemptHeard, EffectAsk, WAKE_TIMER};
use temper_kernel::log::{LOG_PREFIX, log_key};
use temper_kernel::module_call::{AskedModule, ModuleEnded};
use temper_kernel::{ActorMachine, DueTimer, MachineError, Row, Txn};
use temper_step::Planned;

/// The id of the actor a delivered message comes from.
pub const SENDER: &str = "sender";
/// The module whose answer a delivered module answer is.
pub const MODULE: &str = "answering_module";
/// The destination whose answer a delivered effect answer is.
pub const DESTINATION: &str = "answering_destination";
/// What a delivered module ran, in the engine's units.
pub const INSTRUCTIONS: u64 = 1;

/// One actor's log as a check's fixture holds it behind the transaction.
pub trait FixtureLog: Txn {
    /// The position the actor's next commit fills.
    fn next_position(&self) -> u64;
    /// The position of the log's first commit these rows still hold: past 0 once the log is taken out behind a
    /// checkpoint (S-LOG-10).
    fn first_position(&self) -> u64;
    /// Stores this commit at its position, beside the machine, as a holder restoring the log would find it.
    fn store(&mut self, commit: &CommitRecord) -> Result<(), MachineError>;
    /// The commit at this position, read beside the machine.
    fn commit_at(&self, position: u64) -> Result<CommitRecord, MachineError>;
    /// Every commit the log still holds, in order: what the fixture reads to name the records its moves wrote. Rows
    /// that keep what a checkpoint took out (S-LOG-10) give those commits too; no check judges the log by them.
    fn history(&self) -> Result<Vec<CommitRecord>, MachineError> {
        (self.first_position()..self.next_position()).map(|position| self.commit_at(position)).collect()
    }
}

/// Where an actor's log in these rows starts, and the position its next commit fills. A log may start past 0 at its
/// checkpoint (S-LOG-10), so neither is the count of its rows.
pub fn log_span(rows: &BTreeMap<Vec<u8>, Vec<u8>>) -> (u64, u64) {
    let mut positions = rows.keys().filter_map(|key| {
        let digits = key.strip_prefix(LOG_PREFIX)?;
        core::str::from_utf8(digits).ok()?.parse::<u64>().ok()
    });
    let first = positions.next();
    let last = positions.last().or(first);
    (first.unwrap_or(0), last.map_or(0, |last| last.saturating_add(1)))
}

/// What a follow-on's move under `cause` came to on the actor these rows hold, and the position it filled: a kernel move
/// answers nobody, so what became of it is in its row. `sender` is another machine of the same app, which sends a
/// message from an actor of its own.
pub fn deliver_follow_on<R: FixtureLog>(
    (machine, sender): (&mut MoveMachine, &mut MoveMachine),
    (app, serving): (&App, &Serving),
    request: &MoveRequest,
    cause: Cause,
    rows: &mut R,
) -> Result<(MoveReply, u64), MachineError> {
    let now = rows.now();
    let asking = Asking { app, serving, request, now };
    match cause {
        Cause::IntentDelivery => {
            let own = own_record(rows)?;
            let on = (own.id != request.record).then(|| asking.target()).transpose()?;
            let intent = Planned::Intent {
                action: request.action.clone(),
                on,
                input: asking.input()?,
            };
            rows.store(&asking.commit(rows.next_position(), Some(own), intent))?;
            machine.on_timer(&wake_up(now), rows)?;
        }
        Cause::Message => {
            let message = Planned::Message {
                action: request.action.clone(),
                to: asking.target()?.1,
                input: asking.input()?,
                paths: OutcomePaths::default(),
            };
            let (record, _) = asking.target()?;
            let own = WrittenRecord {
                record,
                id: OpaqueId::new(SENDER.to_string()),
                fields: BTreeMap::new(),
            };
            let mut sending = Sending { now, rows: BTreeMap::new(), sent: Vec::new() };
            sending.store(&asking.commit(0, Some(own), message))?;
            sender.on_timer(&wake_up(now), &mut sending)?;
            let [(_, copy)] = sending.sent.as_slice() else {
                return Err(MachineError(format!("a sender's wake-up sent {} copies", sending.sent.len())));
            };
            machine.handle(copy, rows)?;
        }
        Cause::ModuleAnswer => {
            let own = sender_of_a_call(rows, &asking)?;
            let call = Planned::ModuleCall {
                module: Name::parse(MODULE)?,
                input: Value::Record(BTreeMap::new().into()),
                paths: ModulePaths {
                    applied: vec![asking.request.action.clone()],
                    ..ModulePaths::default()
                },
            };
            let mut commit = asking.commit(rows.next_position(), Some(own), call);
            commit.asked_modules = vec![AskedModule {
                key: request.key.clone(),
                record: request.record.clone(),
            }];
            rows.store(&commit)?;
            let answer = asking.input()?.into_iter().collect::<BTreeMap<_, _>>();
            let ended = EffectAsk::ModuleEnded {
                key: request.key.clone(),
                module: Name::parse(MODULE)?,
                ended: ModuleEnded::Answered(Some(Value::Record(answer.into()))),
                instructions: Count(INSTRUCTIONS),
            };
            machine.handle(&ended.to_bytes()?, rows)?;
        }
        Cause::EffectAnswer => {
            let own = sender_of_a_call(rows, &asking)?;
            let text = |text: &str| Value::Text(text.to_string().into());
            let sent = [("method", text("POST")), ("path", text("/")), ("body", text(""))];
            let call = Planned::OutsideCall {
                destination: Name::parse(DESTINATION)?,
                request: Value::Record(sent.into_iter().map(|(key, value)| (name(key), value)).collect::<BTreeMap<_, _>>().into()),
                paths: asking.paths(),
            };
            let mut commit = asking.commit(rows.next_position(), Some(own), call);
            commit.asked_effects = vec![AskedEffect {
                destination: Name::parse(DESTINATION)?,
                key: request.key.clone(),
                may_repeat: true,
                record: request.record.clone(),
            }];
            rows.store(&commit)?;
            let begin = EffectAsk::Begin {
                key: request.key.clone(),
                attempt: 1,
                epoch: rows.epoch(),
            };
            let began_at = rows.next_position();
            machine.handle(&begin.to_bytes()?, rows)?;
            if rows.next_position() == began_at {
                return Err(MachineError("an effect's attempt was not let begin".to_string()));
            }
            let end = EffectAsk::End {
                key: request.key.clone(),
                attempt: 1,
                heard: AttemptHeard::Answered(asking.body()?),
                jitter: 0,
            };
            machine.handle(&end.to_bytes()?, rows)?;
        }
        Cause::Request | Cause::TimerFire => {
            return Err(MachineError("a request and a fire are each check's own to deliver".to_string()));
        }
    }
    let position = rows.next_position().checked_sub(1).ok_or_else(|| MachineError("the log is empty".to_string()))?;
    let commit = rows.commit_at(position)?;
    if commit.cause != CommitCause::Move(cause) || commit.action != request.action {
        return Err(MachineError("the follow-on's delivery committed no move of its own".to_string()));
    }
    let reply = commit.refused.map_or(MoveReply::Applied { position }, |reason| MoveReply::Refused { reason });
    Ok((reply, position))
}

fn name(text: &str) -> Name {
    Name::parse(text).expect("a fixed name is a name")
}

/// The actor's one wake-up behind pending work, due now.
fn wake_up(now: u64) -> DueTimer {
    DueTimer {
        name: WAKE_TIMER.to_string(),
        deadline_ms: now,
        attempt: 0,
        payload: Vec::new(),
    }
}

/// The record this actor's log names it by, its first commit's first record, as the last commit that wrote it left it.
/// A move writes its own record, so a move that left work for later rewrote it.
fn own_record<R: FixtureLog>(rows: &R) -> Result<WrittenRecord, MachineError> {
    let mut own: Option<WrittenRecord> = None;
    for commit in rows.history()? {
        for written in commit.written {
            match &own {
                Some(held) if held.record != written.record || held.id != written.id => {}
                _ => own = Some(written),
            }
        }
    }
    own.ok_or_else(|| MachineError("no move has committed on this actor, so none left it work".to_string()))
}

/// The record the move that asked a module or an outside effect wrote first: the one this request moves, as the last
/// commit that wrote it left it, since every path of a call's outcome is an action of the sender's own record type and
/// moves the record the sender moved (S-IR-05, decision 191 (o)). Where the request names no declared action, or no
/// commit has written its record yet, it is the actor's own record, as it was before a move was named by its type.
fn sender_of_a_call<R: FixtureLog>(rows: &R, asking: &Asking<'_>) -> Result<WrittenRecord, MachineError> {
    let Ok((record, _)) = asking.target() else {
        return own_record(rows);
    };
    let mut moved = None;
    for commit in rows.history()? {
        for written in commit.written {
            if written.record == record && written.id == asking.request.record {
                moved = Some(written);
            }
        }
    }
    moved.map_or_else(|| own_record(rows), Ok)
}

/// The move that left a follow-on for this request, as its commit holds it.
struct Asking<'a> {
    app: &'a App,
    serving: &'a Serving,
    request: &'a MoveRequest,
    now: u64,
}

impl Asking<'_> {
    /// The record the request moves, as a follow-on names it.
    fn target(&self) -> Result<(Name, Value), MachineError> {
        let Some(action) = self.app.action(&self.request.set, &self.request.action) else {
            return Err(MachineError("a follow-on names an action its app declares".to_string()));
        };
        let id = Value::Id {
            record: action.record.clone(),
            id: self.request.record.clone(),
        };
        Ok((action.record.clone(), id))
    }

    fn input(&self) -> Result<BTreeMap<Name, Value>, MachineError> {
        let named = self.request.input.iter().map(|(key, value)| Ok((Name::parse(key)?, value.clone())));
        named.collect()
    }

    /// The paths of a module call or an outside effect, whose answer is this request's move.
    fn paths(&self) -> OutcomePaths {
        OutcomePaths {
            applied: Some(self.request.action.clone()),
            ..OutcomePaths::default()
        }
    }

    /// The destination's answer: the request's input as one JSON object.
    fn body(&self) -> Result<Vec<u8>, MachineError> {
        let mut fields = Vec::new();
        for (key, value) in &self.request.input {
            let json = to_json(value, DepthLeft::of(RECURSION)).map_err(|why| MachineError(format!("{why:?}")))?;
            fields.push((key.clone(), json));
        }
        let mut text = String::new();
        json_text(&Json::Object(fields), &mut text);
        Ok(text.into_bytes())
    }

    /// The commit at this position of a move that left this one follow-on, under the request's key, and wrote its own
    /// record.
    fn commit(&self, position: u64, own: Option<WrittenRecord>, follow_on: Planned<Value>) -> CommitRecord {
        CommitRecord {
            position,
            action: self.request.action.clone(),
            cause: CommitCause::Move(Cause::Request),
            principal: self.request.principal.clone(),
            commit_time: Time(Int::from_i128(i128::from(self.now))),
            written: own.into_iter().collect(),
            key: CommitKey::Caller(format!("asked at {position}")),
            params_digest: Vec::new(),
            bundle: self.serving.bundle.clone(),
            control_position: self.serving.control_position,
            platform_positions: Vec::new(),
            follow_ons: vec![follow_on],
            follow_on_keys: vec![CommitKey::Kernel(self.request.key.clone().into_bytes())],
            next_due: None,
            trace_context: self.request.trace_context.clone(),
            refused: None,
            fired: None,
            caused_by: None,
            message_outcome: None,
            claims: Vec::new(),
            asked_effects: Vec::new(),
            effect_journal: Vec::new(),
            previous_hash: Vec::new(),
            asked_modules: Vec::new(),
            module_journal: Vec::new(),
            egress_journal: Vec::new(),
            moved: None,
            standing: CauseStanding::MayChangeApps,
        }
    }
}

/// JSON as a destination writes it.
fn json_text(json: &Json, out: &mut String) {
    match json {
        Json::Null => out.push_str("null"),
        Json::Bool(held) => out.push_str(if *held { "true" } else { "false" }),
        Json::Number(number) => out.push_str(&number.to_decimal()),
        Json::Text(text) => {
            out.push('"');
            for c in text.chars() {
                match c {
                    '"' => out.push_str("\\\""),
                    '\\' => out.push_str("\\\\"),
                    c if u32::from(c) < 0x20 => out.push_str(&format!("\\u{:04x}", u32::from(c))),
                    c => out.push(c),
                }
            }
            out.push('"');
        }
        Json::Array(items) => {
            out.push('[');
            for (at, item) in items.iter().enumerate() {
                if at > 0 {
                    out.push(',');
                }
                json_text(item, out);
            }
            out.push(']');
        }
        Json::Object(fields) => {
            out.push('{');
            for (at, (key, value)) in fields.iter().enumerate() {
                if at > 0 {
                    out.push(',');
                }
                json_text(&Json::Text(key.clone()), out);
                out.push(':');
                json_text(value, out);
            }
            out.push('}');
        }
    }
}

/// The sending actor's rows, and what its wake-up sent.
struct Sending {
    now: u64,
    rows: BTreeMap<Vec<u8>, Vec<u8>>,
    sent: Vec<(String, Vec<u8>)>,
}

impl FixtureLog for Sending {
    fn next_position(&self) -> u64 {
        log_span(&self.rows).1
    }

    fn first_position(&self) -> u64 {
        log_span(&self.rows).0
    }

    fn store(&mut self, commit: &CommitRecord) -> Result<(), MachineError> {
        self.rows.insert(log_key(commit.position), commit.to_row()?);
        Ok(())
    }

    fn commit_at(&self, position: u64) -> Result<CommitRecord, MachineError> {
        let row = self.rows.get(&log_key(position));
        CommitRecord::from_row(row.ok_or_else(|| MachineError(format!("no commit at {position}")))?)
    }
}

impl Txn for Sending {
    fn in_files(&self) -> Result<temper_kernel::InFiles, temper_kernel::MachineError> {
        Ok(temper_kernel::InFiles::AT_ONCE)
    }

    fn now(&self) -> u64 {
        self.now
    }

    fn epoch(&self) -> u64 {
        1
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
        let under = self.rows.iter().filter(|(key, _)| key.starts_with(prefix) && key.as_slice() >= start);
        Ok(under.take(most).map(|(key, value)| (key.clone(), value.clone())).collect())
    }

    fn send(&mut self, to: &str, _id: u64, body: Vec<u8>) -> Result<(), MachineError> {
        self.sent.push((to.to_string(), body));
        Ok(())
    }

    fn set_timer(&mut self, _name: &str, _deadline_ms: u64, _payload: &[u8], _retries: u32) -> Result<(), MachineError> {
        Ok(())
    }

    fn cancel_timer(&mut self, _name: &str) -> Result<(), MachineError> {
        Ok(())
    }
}
