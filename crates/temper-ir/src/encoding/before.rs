//! An app stored at the release before's version, IR 17, read as this release's `App` (S-EVOLVE-04, W-ir17-upgrade-red).
//! IR 18 changed only how a route is written. Every other part of an app is written the same at both versions, so each
//! is read here by this release's own decoder, and only the doors are read differently.
//!
//! At IR 17 (0bd69c0a28) a route held a name, a path, a verifier (its kind, `RequestSignature`, tag 0 with no fields,
//! and its key's name), and the record and move it named. It was declared and never served: only the route check and
//! the policy sheet read it. This release serves a route as it moves records, so a route read from IR 17 would move
//! what IR 17 never moved. Read from IR 17, never served: the route is dropped from the app read, which answers a
//! delivery to its path as IR 17 did, `undeclared_route`.

use alloc::vec::Vec;

use crate::encoding::fields::read5;
use crate::encoding::{Canonical, read_byte, spent};
use crate::errors::InputError;
use crate::kinds::action::Action;
use crate::kinds::converter::Converter;
use crate::kinds::door::{Destination, Door, DoorMark, KeyHandle};
use crate::kinds::message::Import;
use crate::kinds::module::ModuleContract;
use crate::kinds::policy::Policy;
use crate::kinds::record::Record;
use crate::kinds::rule::Rule;
use crate::kinds::timer::Timer;
use crate::kinds::{App, BundleLimit};
use crate::limits::{DepthLeft, IR_THE_RELEASE_BEFORE_WROTE};
use crate::values::{Name, Text};

/// The version this reads: the release before's.
pub(super) const VERSION: u64 = IR_THE_RELEASE_BEFORE_WROTE.value().0;

/// What a read-only form says when asked to write: nothing writes the release before's forms.
const READ_ONLY: InputError = InputError::Malformed {
    reading: "a form of the release before, which nothing writes",
};

/// An app as IR 17 wrote it, at `at`, and where it ends: IR 17's `App` form, whose doors are read as `DoorAt17`.
pub(super) fn app(input: &[u8], at: usize, depth: DepthLeft) -> Result<(App, usize), InputError> {
    let below = spent(depth.deeper())?;
    let ((records, actions, rules, timers, imports), n1) =
        read5::<Vec<Record>, Vec<Action>, Vec<Rule>, Vec<Timer>, Vec<Import>>(input, at, below.child())?;
    let ((doors, module_contracts, converters, policy, limits), next) =
        read5::<Vec<DoorAt17>, Vec<ModuleContract>, Vec<Converter>, Policy, Vec<BundleLimit>>(
            input,
            n1,
            below.child(),
        )?;
    let doors = doors.into_iter().filter_map(|door| door.0).collect();
    let app = App {
        records,
        actions,
        rules,
        timers,
        imports,
        doors,
        module_contracts,
        converters,
        policy,
        limits,
    };
    Ok((app, next))
}

/// A door as IR 17 wrote it: a route is read and dropped, and every other door is read as this release reads it.
struct DoorAt17(Option<Door>);

impl Canonical for DoorAt17 {
    fn encode(&self, _out: &mut Vec<u8>, _depth: DepthLeft) -> Result<(), InputError> {
        Err(READ_ONLY)
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        let below = spent(depth.deeper())?;
        let (tag, n0) = read_byte(input, at)?;
        let (door, next) = match tag {
            b'\x00' => {
                let (_, next) = RouteAt17::decode(input, n0, below.child())?;
                (None, next)
            }
            b'\x01' => {
                let (one, next) = KeyHandle::decode(input, n0, below.child())?;
                (Some(Door::KeyHandle(one)), next)
            }
            b'\x02' => {
                let (one, next) = Destination::decode(input, n0, below.child())?;
                (Some(Door::Destination(one)), next)
            }
            b'\x03' => {
                let (one, next) = DoorMark::decode(input, n0, below.child())?;
                (Some(Door::Mark(one)), next)
            }
            _ => return Err(InputError::Malformed { reading: "a door" }),
        };
        Ok((Self(door), next))
    }
}

/// A route as IR 17 wrote it, read to its end and kept by nothing: its name, path, verifier, record and move.
struct RouteAt17;

impl Canonical for RouteAt17 {
    fn encode(&self, _out: &mut Vec<u8>, _depth: DepthLeft) -> Result<(), InputError> {
        Err(READ_ONLY)
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        let below = spent(depth.deeper())?;
        let (_, next) = read5::<Name, Text, VerifierAt17, Name, Name>(input, at, below.child())?;
        Ok((Self, next))
    }
}

/// A route's verifier as IR 17 wrote it: its one kind, tag 0, then its key's name.
struct VerifierAt17;

impl Canonical for VerifierAt17 {
    fn encode(&self, _out: &mut Vec<u8>, _depth: DepthLeft) -> Result<(), InputError> {
        Err(READ_ONLY)
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        let below = spent(spent(depth.deeper())?.child().deeper())?;
        let (kind, n1) = read_byte(input, at)?;
        if kind != b'\x00' {
            return Err(InputError::Malformed { reading: "a verifier" });
        }
        let (_, next) = Name::decode(input, n1, below.child())?;
        Ok((Self, next))
    }
}
