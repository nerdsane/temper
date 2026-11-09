//! What a module call starts from (S-MODULE-04) and the limits it runs under (S-MODULE-09), which decide before any
//! module runs. The engine that runs one is `temper-wasm`, and it takes only [`DeclaredInputs`], which only
//! [`DeclaredInputs::gather`] makes, so a call can't start from anything this has not looked at.

use alloc::collections::BTreeMap;
use alloc::vec::Vec;

use temper_ir::errors::LimitReached;
use temper_ir::json::{from_json, json_from_text};
use temper_ir::kinds::App;
use temper_ir::kinds::BundleLimit;
use temper_ir::kinds::module::ModuleContract;
use temper_ir::limits::{
    Bytes, Count, DepthLeft, MODULE_CALL_INPUT_CEILING, MODULE_CALL_INSTRUCTIONS_CEILING, MODULE_CALL_MEMORY_CEILING,
    MODULE_RUN_CALLS_CEILING, RECURSION,
};
use temper_ir::values::{Name, Type, Value};

use crate::log::write_value;
use crate::outcome::ReadOutcome;

/// What one call of a module runs under: what its bundle declares, and never more than the operator's ceiling. A
/// bundle that declares nothing gets the ceiling.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CallLimits {
    pub memory: Bytes,
    pub instructions: Count,
    /// The most door calls one run may make, which only a calling module has.
    pub calls: Count,
}

impl CallLimits {
    /// What this app's bundle gives this module, under the ceilings.
    pub fn for_module(app: &App, module: &Name) -> Self {
        let mut limits = Self {
            memory: MODULE_CALL_MEMORY_CEILING.value(),
            instructions: MODULE_CALL_INSTRUCTIONS_CEILING.value(),
            calls: MODULE_RUN_CALLS_CEILING.value(),
        };
        for limit in &app.limits {
            match limit {
                BundleLimit::ModuleFuel { module: named, fuel } if named == module => {
                    limits.instructions = limits.instructions.min(*fuel);
                }
                BundleLimit::ModuleMemory { module: named, memory } if named == module => {
                    limits.memory = limits.memory.min(*memory);
                }
                BundleLimit::ModuleCalls { module: named, calls } if named == module => {
                    limits.calls = limits.calls.min(*calls);
                }
                BundleLimit::ModuleFuel { .. }
                | BundleLimit::ModuleMemory { .. }
                | BundleLimit::ModuleCalls { .. }
                | BundleLimit::ChainBound { .. }
                | BundleLimit::BlobSize { .. } => {}
            }
        }
        limits
    }
}

/// What the kernel has for one declared input.
#[derive(Debug)]
pub enum Given<'a> {
    /// A typed value the kernel built: what a move's commit stored, or who it verified is calling.
    Built(Value),
    /// A field of a record, as the one read door answered the read of it (S-READ-01). Only this field is taken, however
    /// much else the read holds.
    Read { outcome: &'a ReadOutcome, field: Name },
    /// An effect's response as it came, which the kernel decodes into the input's type, so no module parses it.
    Response(&'a [u8]),
}

/// Why a call did not start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InputRefusedFor {
    /// The kernel has no value for it, or the record it reads is not there.
    NoValue,
    /// The read door refused it, or let the read through without this field.
    ReadRefused,
    /// An effect's response is not a value of the input's type.
    ResponseDidNotDecode,
    /// A value the kernel has is not of the type the contract declares.
    NotItsType,
    /// The inputs so far, this one included, are past the call's input-size limit.
    OverInputLimit(LimitReached),
}

/// A call that did not start, what the kernel records in its place: the module and the input, by name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InputRefused {
    pub module: Name,
    pub input: Name,
    pub why: InputRefusedFor,
}

/// Exactly the inputs a contract declares, as typed values. Its one maker is [`DeclaredInputs::gather`].
#[derive(Debug, PartialEq, Eq)]
pub struct DeclaredInputs {
    value: Value,
}

impl DeclaredInputs {
    /// The inputs of one call of this module, or the refusal that stands in for it. Each field of a contract's record
    /// type is one declared input. A contract whose input is any other type has one input, which goes by the module's
    /// name. Nothing is taken from `given` but what the contract declares.
    pub fn gather(contract: &ModuleContract, given: &BTreeMap<Name, Given<'_>>) -> Result<Self, InputRefused> {
        let refused = |input: &Name, why| InputRefused {
            module: contract.name.clone(),
            input: input.clone(),
            why,
        };
        let mut encoded = Vec::new();
        let mut one = |input: &Name, expected: &Type| {
            let value = one_input(given.get(input), expected).map_err(|why| refused(input, why))?;
            write_value(&value, &mut encoded).map_err(|_| refused(input, InputRefusedFor::NotItsType))?;
            let size = u64::try_from(encoded.len()).unwrap_or(u64::MAX);
            MODULE_CALL_INPUT_CEILING
                .within(Bytes(size))
                .map_err(|reached| refused(input, InputRefusedFor::OverInputLimit(reached)))?;
            Ok(value)
        };
        let value = match &contract.input {
            Type::Record(fields) => {
                let mut values = BTreeMap::new();
                for (input, expected) in fields {
                    values.insert(input.clone(), one(input, expected)?);
                }
                Value::Record(values.into())
            }
            Type::Bool
            | Type::Int
            | Type::Text
            | Type::Time
            | Type::Milliseconds
            | Type::Blob
            | Type::List(..)
            | Type::Set(..)
            | Type::Map(..)
            | Type::Sum(..)
            | Type::Id(..)
            | Type::ForeignId(..)
            | Type::User
            | Type::Principal => one(&contract.name, &contract.input)?,
        };
        Ok(Self { value })
    }

    /// The value the call's one input parameter carries.
    pub const fn value(&self) -> &Value {
        &self.value
    }
}

/// One declared input's value, of its declared type, or why it has none.
fn one_input(given: Option<&Given<'_>>, expected: &Type) -> Result<Value, InputRefusedFor> {
    let value = match given.ok_or(InputRefusedFor::NoValue)? {
        Given::Built(value) => value.clone(),
        Given::Read { outcome, field } => match outcome {
            ReadOutcome::Found { fields, .. } => fields.get(field).cloned().ok_or(InputRefusedFor::ReadRefused)?,
            ReadOutcome::Absent { .. } => return Err(InputRefusedFor::NoValue),
            ReadOutcome::Failed { .. } => return Err(InputRefusedFor::ReadRefused),
        },
        Given::Response(bytes) => {
            let json =
                json_from_text(bytes, DepthLeft::of(RECURSION)).map_err(|_| InputRefusedFor::ResponseDidNotDecode)?;
            from_json(&json, expected, DepthLeft::of(RECURSION)).map_err(|_| InputRefusedFor::ResponseDidNotDecode)?
        }
    };
    if value.conforms_to(expected, DepthLeft::of(RECURSION)) == Ok(true) {
        Ok(value)
    } else {
        Err(InputRefusedFor::NotItsType)
    }
}
