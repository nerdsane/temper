//! An app stored at the release before's version, IR 18, read as this release's `App` (S-EVOLVE-04).
//! IR 19 changed only where keys go and what verifies a route. Every other part of an app is written the same at both
//! versions, so each is read here by this release's own decoder, and only the doors are read differently.
//!
//! At IR 18 (d22b4870c4) a key handle held its place, which the kernel filled in on a call, and a route was verified by
//! one of the kernel's own verifiers. At IR 19 a key handle is its name, only a middleware module a destination or a
//! route names is handed a key (S-DOOR-10, S-DOOR-05), and the kernel fills in nothing. So read from IR 18, a key
//! handle is its name and a destination has no middleware and is handed no key: a call to it goes as its module made
//! it, and a module admitted then that asks a key in its call is refused at the node
//! (`temper_kernel::module_call::DoorReply::KeyWithoutMiddleware`). A route can't be read: no verifier IR 19 can name
//! checks it, so an app that declares one is re-admitted with a verifying module.

use alloc::vec::Vec;

use crate::encoding::fields::{read2, read3, read4, read5};
use crate::encoding::{Canonical, read_byte, spent};
use crate::errors::InputError;
use crate::kinds::action::Action;
use crate::kinds::converter::Converter;
use crate::kinds::door::{Destination, Door, DoorMark, KeyHandle, Reach, StatusQuery};
use crate::kinds::message::Import;
use crate::kinds::module::ModuleContract;
use crate::kinds::policy::Policy;
use crate::kinds::record::Record;
use crate::kinds::rule::Rule;
use crate::kinds::timer::Timer;
use crate::kinds::{App, BundleLimit};
use crate::limits::{DepthLeft, IR_THE_RELEASE_BEFORE_WROTE, Milliseconds};
use crate::sorted::SortedMap;
use crate::values::{Name, Text};

/// The version this reads: the release before's.
pub(super) const VERSION: u64 = IR_THE_RELEASE_BEFORE_WROTE.value().0;

/// What a read-only form says when asked to write: nothing writes the release before's forms.
const READ_ONLY: InputError = InputError::Malformed {
    reading: "a form of the release before, which nothing writes",
};

/// An app as IR 18 wrote it, at `at`, and where it ends: IR 18's `App` form, whose doors are read as `DoorAt18`.
pub(super) fn app(input: &[u8], at: usize, depth: DepthLeft) -> Result<(App, usize), InputError> {
    let below = spent(depth.deeper())?;
    let ((records, actions, rules, timers, imports), n1) =
        read5::<Vec<Record>, Vec<Action>, Vec<Rule>, Vec<Timer>, Vec<Import>>(input, at, below.child())?;
    let ((doors, module_contracts, converters, policy, limits), next) =
        read5::<Vec<DoorAt18>, Vec<ModuleContract>, Vec<Converter>, Policy, Vec<BundleLimit>>(
            input,
            n1,
            below.child(),
        )?;
    let app = App {
        records,
        actions,
        rules,
        timers,
        imports,
        doors: doors_at_19(doors),
        module_contracts,
        converters,
        policy,
        limits,
    };
    Ok((app, next))
}

/// IR 18's doors as IR 19 says them, in the order they were declared.
fn doors_at_19(doors: Vec<DoorAt18>) -> Vec<Door> {
    let mut read = Vec::new();
    for door in doors {
        read.push(match door {
            DoorAt18::Key(name) => Door::KeyHandle(KeyHandle { name }),
            DoorAt18::Door(door) => door,
        });
    }
    read
}

/// A door as IR 18 wrote it but a route, which IR 19 can't say: a key handle, whose place is not kept, or a destination
/// or a mark as this release reads them.
enum DoorAt18 {
    Key(Name),
    Door(Door),
}

impl Canonical for DoorAt18 {
    fn encode(&self, _out: &mut Vec<u8>, _depth: DepthLeft) -> Result<(), InputError> {
        Err(READ_ONLY)
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        let below = spent(depth.deeper())?;
        let (tag, n0) = read_byte(input, at)?;
        match tag {
            // No verifier IR 19 can name checks it.
            b'\x00' => Err(InputError::Malformed {
                reading: "a route a kernel verifier checked: re-admit it with a verifying module",
            }),
            b'\x01' => {
                let ((name, _), next) = read2::<Name, PlaceAt18>(input, n0, below.child())?;
                Ok((Self::Key(name), next))
            }
            b'\x02' => {
                let (one, next) = DestinationAt18::decode(input, n0, below.child())?;
                Ok((Self::Door(Door::Destination(one.0)), next))
            }
            b'\x03' => {
                let (one, next) = DoorMark::decode(input, n0, below.child())?;
                Ok((Self::Door(Door::Mark(one)), next))
            }
            _ => Err(InputError::Malformed { reading: "a door" }),
        }
    }
}

/// Where IR 18 said a key sat, read only to be passed over.
struct PlaceAt18;

impl Canonical for PlaceAt18 {
    fn encode(&self, _out: &mut Vec<u8>, _depth: DepthLeft) -> Result<(), InputError> {
        Err(READ_ONLY)
    }

    /// IR 18's tags: 0 a header, 1 a query parameter, 2 a header of a call (destination, header, prefix), 3 a basic
    /// password (destination, user), 4 a JSON field and 5 a form field (destination, field).
    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        let below = spent(depth.deeper())?;
        let (tag, n0) = read_byte(input, at)?;
        match tag {
            b'\x00' | b'\x01' => {
                let (_, next) = Text::decode(input, n0, below.child())?;
                Ok((Self, next))
            }
            b'\x02' => {
                let (_, next) = read3::<Name, Text, Text>(input, n0, below.child())?;
                Ok((Self, next))
            }
            b'\x03' | b'\x04' | b'\x05' => {
                let (_, next) = read2::<Name, Text>(input, n0, below.child())?;
                Ok((Self, next))
            }
            _ => Err(InputError::Malformed {
                reading: "a key's place",
            }),
        }
    }
}

/// A destination as IR 18 wrote it: this release's fields but its middleware and keys, which it had none of.
struct DestinationAt18(Destination);

impl Canonical for DestinationAt18 {
    fn encode(&self, _out: &mut Vec<u8>, _depth: DepthLeft) -> Result<(), InputError> {
        Err(READ_ONLY)
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        let below = spent(depth.deeper())?;
        let ((name, deadline, honours_keys, may_carry_personal_data), n1) =
            read4::<Name, Milliseconds, bool, bool>(input, at, below.child())?;
        let ((keeps_keys_for, status_query, at_most_once, reach), next) =
            read4::<Option<Milliseconds>, Option<StatusQuery>, bool, Reach>(input, n1, below.child())?;
        let destination = Destination {
            name,
            deadline,
            honours_keys,
            may_carry_personal_data,
            keeps_keys_for,
            status_query,
            at_most_once,
            reach,
            middleware: None,
            params: SortedMap::default(),
            keys: Vec::new(),
        };
        Ok((Self(destination), next))
    }
}
