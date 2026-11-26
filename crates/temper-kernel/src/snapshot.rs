//! What a simulation reads of one actor (S-READ-10, docs/design/sim-anywhere.md section 8): its records whole, at the
//! position its log stands at, as its own machine folds them. [`SnapshotAsk`] asks for it and writes nothing: no log
//! append, no stored decision, no dedup entry and no timer change. The answer, an [`ActorSnapshot`], is record data that
//! does not pass the read door, as the operator's export is not a read surface (S-READ-01): a route carries its bytes
//! as they are, to the simulation program and never to a caller, and only the program reads inside them.

use alloc::collections::BTreeMap;
use alloc::vec::Vec;

use temper_ir::errors::InputError;
use temper_ir::kinds::App;
use temper_ir::values::{Name, OpaqueId, Value};
use temper_step::ActorRecords;

use crate::MachineError;
use crate::log::{Reader, put_count, put_position, read_position, read_value, write, write_value};

/// An ask for an actor's records whole, of its own machine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SnapshotAsk;

impl SnapshotAsk {
    #[must_use]
    pub fn to_bytes(&self) -> Vec<u8> {
        alloc::vec![b's']
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, MachineError> {
        let mut reader = Reader::over(bytes);
        let b's' = reader.byte()? else {
            return Err(InputError::Malformed {
                reading: "a snapshot ask's kind",
            }
            .into());
        };
        reader.finished()?;
        Ok(Self)
    }
}

/// One actor's records whole at a position of its log, none for an actor with no log yet. Only its machine makes one
/// (`MoveMachine`'s answer to a [`SnapshotAsk`]), and only the simulation program reads one back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActorSnapshot {
    position: Option<u64>,
    /// Each record, by its type and id, with its fields.
    records: Vec<(Name, OpaqueId, BTreeMap<Name, Value>)>,
}

impl ActorSnapshot {
    /// Every record of each type the app declares, as these records hold them at this position.
    pub(crate) fn of(position: Option<u64>, app: &App, records: &ActorRecords) -> Self {
        let mut each = Vec::new();
        for declared in &app.records {
            for id in records.ids_of(&declared.name) {
                if let Some(fields) = records.record(&declared.name, id) {
                    each.push((declared.name.clone(), id.clone(), fields));
                }
            }
        }
        Self {
            position,
            records: each,
        }
    }

    /// The position of the actor's log these records stand at.
    #[must_use]
    pub const fn position(&self) -> Option<u64> {
        self.position
    }

    /// The records, as the step reads an actor's.
    #[must_use]
    pub fn records(&self) -> ActorRecords {
        let mut records = ActorRecords::new();
        for (record, id, fields) in &self.records {
            records = records.with_stored(record, id, fields.clone());
        }
        records
    }

    pub fn to_bytes(&self) -> Result<Vec<u8>, MachineError> {
        let mut out = Vec::new();
        put_position(self.position, &mut out);
        put_count(self.records.len(), &mut out);
        for (record, id, fields) in &self.records {
            write(record, &mut out)?;
            write(id, &mut out)?;
            put_count(fields.len(), &mut out);
            for (field, value) in fields {
                write(field, &mut out)?;
                write_value(value, &mut out)?;
            }
        }
        Ok(out)
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, MachineError> {
        let mut reader = Reader::over(bytes);
        let position = read_position(&mut reader)?;
        let records = reader.many(|reader| {
            let record = reader.name()?;
            let id = reader.id()?;
            let fields = reader.many(|reader| Ok((reader.name()?, read_value(reader)?)))?;
            Ok((record, id, fields.into_iter().collect()))
        })?;
        reader.finished()?;
        Ok(Self { position, records })
    }
}
