//! An app stored at the release before's version, IR 18, read as this release's `App` (S-EVOLVE-04).
//! IR 19 changed only where a key is said to go. Every other part of an app is written the same at both versions, so
//! each is read here by this release's own decoder, and only the integrations are read differently.
//!
//! At IR 18 (d22b4870c4) a key handle held its place: a header or a query parameter, which only a route's verifier
//! read, or a header, a basic-auth password, or a JSON or form field of a call to one destination, which the kernel
//! filled in. At IR 19 a key handle is its name, a route's verifier names the header it reads, and a destination's keys
//! go only to the signing middleware it names (S-DOOR-10). So read from IR 18, a route's verifier reads the header its
//! key's place named, and a destination has no middleware and no keys: IR 18 named no middleware, and no kernel fills a
//! key in for one. A module admitted then that asks for a key is refused at the integration
//! (`temper_kernel::module_call::EgressReply::KeyWithoutMiddleware`) until it is re-admitted with a middleware
//! destination.

use alloc::vec::Vec;

use crate::encoding::fields::{read2, read3, read4, read5};
use crate::encoding::{Canonical, read_byte, spent};
use crate::errors::InputError;
use crate::kinds::action::Action;
use crate::kinds::converter::Converter;
use crate::kinds::integration::{
    Destination, HookMove, Integration, KeyHandle, Part, Reach, Route, StatusQuery, Verifier, VerifierKind, WireHint,
};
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

/// An app as IR 18 wrote it, at `at`, and where it ends: IR 18's `App` form, whose integrations are read as `IntegrationAt18`.
pub(super) fn app(input: &[u8], at: usize, depth: DepthLeft) -> Result<(App, usize), InputError> {
    let below = spent(depth.deeper())?;
    let ((records, actions, rules, timers, imports), n1) =
        read5::<Vec<Record>, Vec<Action>, Vec<Rule>, Vec<Timer>, Vec<Import>>(input, at, below.child())?;
    let ((integrations, module_contracts, converters, policy, limits), next) =
        read5::<Vec<IntegrationAt18>, Vec<ModuleContract>, Vec<Converter>, Policy, Vec<BundleLimit>>(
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
        integrations: integrations_at_19(integrations)?,
        module_contracts,
        converters,
        policy,
        limits,
    };
    Ok((app, next))
}

/// IR 18's integrations as IR 19 says them, in the order they were declared.
fn integrations_at_19(integrations: Vec<IntegrationAt18>) -> Result<Vec<Integration>, InputError> {
    let place_of = |key: &Name| {
        integrations.iter().find_map(|integration| match integration {
            IntegrationAt18::Key { name, place } if name == key => Some(place),
            IntegrationAt18::Key { .. } | IntegrationAt18::Route(_) | IntegrationAt18::Integration(_) => None,
        })
    };
    let mut read = Vec::new();
    for integration in &integrations {
        read.push(match integration {
            IntegrationAt18::Route(RouteAt18 {
                name,
                path,
                verifier: VerifierAt18(kind, key),
                event_id,
                moves,
            }) => {
                // IR 18's loader held a route's key to a header (`RouteKeyNotInAHeader`), so any other is no app it wrote.
                let Some(PlaceAt18::Header(header)) = place_of(key) else {
                    return Err(InputError::Malformed {
                        reading: "a route's key in no header",
                    });
                };
                let verifier = Verifier {
                    kind: kind.clone(),
                    key: key.clone(),
                    header: header.clone(),
                };
                Integration::Route(Route {
                    name: name.clone(),
                    path: path.clone(),
                    verifier,
                    event_id: event_id.clone(),
                    moves: moves.clone(),
                })
            }
            IntegrationAt18::Key { name, .. } => Integration::KeyHandle(KeyHandle { name: name.clone() }),
            IntegrationAt18::Integration(other) => other.clone(),
        });
    }
    Ok(read)
}

/// An integration as IR 18 wrote it: a route with its verifier's kind and key but no header, a key handle with its place, or
/// a destination or a mark as this release reads them.
enum IntegrationAt18 {
    Route(RouteAt18),
    Key { name: Name, place: PlaceAt18 },
    Integration(Integration),
}

/// Where IR 18 said a key sat: a header, which a route's verifier read, or anywhere else, which no IR-19 integration reads.
#[derive(PartialEq)]
enum PlaceAt18 {
    Header(Text),
    Elsewhere,
}

impl Canonical for IntegrationAt18 {
    fn encode(&self, _out: &mut Vec<u8>, _depth: DepthLeft) -> Result<(), InputError> {
        Err(READ_ONLY)
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        let below = spent(depth.deeper())?;
        let (tag, n0) = read_byte(input, at)?;
        match tag {
            b'\x00' => {
                let ((name, path, verifier, event_id, moves), next) =
                    read5::<Name, Text, VerifierAt18, Option<Part>, Vec<HookMove>>(input, n0, below.child())?;
                let route = RouteAt18 {
                    name,
                    path,
                    verifier,
                    event_id,
                    moves,
                };
                Ok((Self::Route(route), next))
            }
            b'\x01' => {
                let ((name, place), next) = read2::<Name, PlaceAt18>(input, n0, below.child())?;
                Ok((Self::Key { name, place }, next))
            }
            b'\x02' => {
                let (one, next) = DestinationAt18::decode(input, n0, below.child())?;
                Ok((Self::Integration(Integration::Destination(one.0)), next))
            }
            b'\x03' => {
                let (one, next) = WireHint::decode(input, n0, below.child())?;
                Ok((Self::Integration(Integration::Mark(one)), next))
            }
            _ => Err(InputError::Malformed {
                reading: "an integration",
            }),
        }
    }
}

/// A route as IR 18 wrote it, its verifier with no header.
struct RouteAt18 {
    name: Name,
    path: Text,
    verifier: VerifierAt18,
    event_id: Option<Part>,
    moves: Vec<HookMove>,
}

/// A route's verifier as IR 18 wrote it: its kind and its key's name.
struct VerifierAt18(VerifierKind, Name);

impl Canonical for VerifierAt18 {
    fn encode(&self, _out: &mut Vec<u8>, _depth: DepthLeft) -> Result<(), InputError> {
        Err(READ_ONLY)
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        let ((kind, key), next) = read2::<VerifierKind, Name>(input, at, spent(depth.deeper())?.child())?;
        Ok((Self(kind, key), next))
    }
}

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
            b'\x00' => {
                let (header, next) = Text::decode(input, n0, below.child())?;
                Ok((Self::Header(header), next))
            }
            b'\x01' => {
                let (_, next) = Text::decode(input, n0, below.child())?;
                Ok((Self::Elsewhere, next))
            }
            b'\x02' => {
                let (_, next) = read3::<Name, Text, Text>(input, n0, below.child())?;
                Ok((Self::Elsewhere, next))
            }
            b'\x03' | b'\x04' | b'\x05' => {
                let (_, next) = read2::<Name, Text>(input, n0, below.child())?;
                Ok((Self::Elsewhere, next))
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
