//! What one committed move did to its own record, as its holder tells it once the commit is confirmed (S-OBSERVE-03,
//! S-DOOR-09): its record's type, id and action, the status it left and the one it entered, whether it applied or the
//! code it was refused for, its commit time and position, and the trace context its commit keeps. A move on no record
//! type the app declares, as the kernel's own commits are, is told nothing. It holds no field's value: a
//! status is a name the app declares, and a record's id is the id the actor's name already holds.
//!
//! The machine keeps it until its host takes it once the run returns (`ActorMachine::take_told`), outside the transaction
//! SPEC's section 0 lists. The host keeps it with the run's commit, so it is told only once that commit passes its
//! ownership check, and never for a run that failed or a commit that was fenced.

use alloc::collections::BTreeMap;
use alloc::vec::Vec;

use temper_ir::encoding::write_u64;
use temper_ir::kinds::App;
use temper_ir::values::{Name, OpaqueId, Value};

use crate::MachineError;
use crate::commit::{MoveRequest, RefusedFor, WrittenRecord};
use crate::facts::TraceContext;
use crate::log::{Reader, put_bytes, put_option, write};
use temper_step::ActorRecords;

/// The outcome of a move that applied. No refusal's code is this word.
const APPLIED: &str = "applied";

/// One committed move of a record, as its holder tells it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MoveTold {
    /// The position of its actor's log it filled.
    pub position: u64,
    /// The record type it moved and the action it ran, as the app declares them.
    pub set: Name,
    pub action: Name,
    pub record: OpaqueId,
    /// The record's status before the move, if the record was there, and after it, if the move applied.
    pub from: Option<Name>,
    pub to: Option<Name>,
    /// `applied`, or the code a kernel move was refused for, journaled with its cause (`RefusedFor::code`). A refused
    /// request commits nothing, so it is never told.
    pub outcome: Name,
    /// The move's now, in milliseconds of the wall clock.
    pub commit_ms: u64,
    /// The id of who the move ran as, as its request's principal names them.
    pub principal: OpaqueId,
    /// The traceparent its commit keeps, read as the commit reads it, which is empty when the request sent none, sent one
    /// that is no traceparent, or the kernel started the move.
    pub trace_context: Vec<u8>,
}

impl MoveTold {
    /// What `request` did to its record at `position`, from the records before it and what it wrote, under this app:
    /// refused for `refused`, or else applied. Nothing, for a move on no record type the app declares.
    pub(crate) fn of(
        app: &App,
        (request, position, commit_ms): (&MoveRequest, u64, u64),
        before: &ActorRecords,
        (written, refused): (&[WrittenRecord], Option<&RefusedFor>),
    ) -> Option<Self> {
        let (set, record) = (&request.set, &request.record);
        let status = &app.record(set)?.status;
        let status_in = |fields: &BTreeMap<Name, Value>| match fields.get(status) {
            Some(Value::Sum { variant, .. }) => Some(variant.clone()),
            _ => None,
        };
        let to = written
            .iter()
            .find(|one| &one.record == set && &one.id == record)
            .and_then(|one| status_in(&one.fields));
        Some(Self {
            position,
            set: set.clone(),
            action: request.action.clone(),
            record: record.clone(),
            from: before.record(set, record).as_ref().and_then(status_in),
            to: to.filter(|_| refused.is_none()),
            outcome: Name::parse(refused.map_or(APPLIED, RefusedFor::code)).ok()?,
            commit_ms,
            principal: request.principal.id().clone(),
            trace_context: TraceContext::held(TraceContext::of(&request.trace_context)),
        })
    }

    /// Whether the move applied, as against refused.
    #[must_use]
    pub fn applied(&self) -> bool {
        self.outcome.as_str() == APPLIED
    }

    pub fn to_bytes(&self) -> Result<Vec<u8>, MachineError> {
        let mut out = Vec::new();
        write_u64(self.position, &mut out);
        write(&self.set, &mut out)?;
        write(&self.action, &mut out)?;
        write(&self.record, &mut out)?;
        put_option(self.from.as_ref(), &mut out, write)?;
        put_option(self.to.as_ref(), &mut out, write)?;
        write(&self.outcome, &mut out)?;
        write_u64(self.commit_ms, &mut out);
        write(&self.principal, &mut out)?;
        put_bytes(&self.trace_context, &mut out)?;
        Ok(out)
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, MachineError> {
        let mut reader = Reader::over(bytes);
        let told = Self {
            position: reader.number()?,
            set: reader.name()?,
            action: reader.name()?,
            record: reader.id()?,
            from: reader.optional(Reader::name)?,
            to: reader.optional(Reader::name)?,
            outcome: reader.name()?,
            commit_ms: reader.number()?,
            principal: reader.id()?,
            trace_context: reader.bytes()?,
        };
        reader.finished()?;
        Ok(told)
    }
}
