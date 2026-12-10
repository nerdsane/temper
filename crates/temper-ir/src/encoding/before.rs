//! An app stored at the release before's version, IR 20, read as this release's `App` (S-EVOLVE-04). IR 21 replaced
//! the closed route verifier (`VerifierKind`, `key`, `header`) with sealed verifying middleware (`middleware`,
//! `params`, `keys`) and added `ModuleForm::Verifying` (decision 224). Every other part of an app is written the same
//! at both versions, so each is read here by this release's own decoder; IR 20 routes are read fail-closed with
//! `middleware: None` (mirroring IR 18 -> 19 destinations) until re-admitted with a `VerifyingModule`.

use alloc::vec::Vec;

use crate::encoding::fields::{read4, read5};
use crate::encoding::{Canonical, read_byte, read_u64, spent};
use crate::errors::InputError;
use crate::kinds::action::Action;
use crate::kinds::converter::Converter;
use crate::kinds::integration::{Destination, HookMove, Integration, KeyHandle, Part, Route, Verifier, WireHint};
use crate::kinds::message::Import;
use crate::kinds::module::{ModuleContract, ModuleForm};
use crate::kinds::policy::{Policy, Statement};
use crate::kinds::record::Record;
use crate::kinds::rule::Rule;
use crate::kinds::timer::Timer;
use crate::kinds::{App, BundleLimit};
use crate::limits::{DepthLeft, IR_THE_RELEASE_BEFORE_WROTE};
use crate::sorted::SortedMap;
use crate::values::{Name, Text};

/// The version this reads: the release before's.
pub(super) const VERSION: u64 = IR_THE_RELEASE_BEFORE_WROTE.value().0;

/// An app as IR 20 wrote it, at `at`, and where it ends: IR 20's `App` form, whose routes fail closed until
/// re-admitted with verifying middleware, and whose modules declare no `Verifying` form.
pub(super) fn app(input: &[u8], at: usize, depth: DepthLeft) -> Result<(App, usize), InputError> {
    let below = spent(depth.deeper())?;
    let ((records, actions, rules, timers, imports), n1) =
        read5::<Vec<Record>, Vec<Action>, Vec<Rule>, Vec<Timer>, Vec<Import>>(input, at, below.child())?;
    // The second group of five fields in `App`: integrations (IR 20 form), module_contracts, converters, policy, limits.
    let group = spent(below.child().deeper())?;
    let (integrations, n2) = integrations_at_20(input, n1, group.child())?;
    let (module_contracts, n3) = Vec::<ModuleContract>::decode(input, n2, group.child())?;
    if module_contracts
        .iter()
        .any(|contract| contract.form == ModuleForm::Verifying)
    {
        return Err(InputError::Malformed {
            reading: "a module's form",
        });
    }
    let (converters, n4) = Vec::<Converter>::decode(input, n3, group.child())?;
    let (policy, n5) = policy_at_20(input, n4, group.child())?;
    let (limits, next) = Vec::<BundleLimit>::decode(input, n5, group.child())?;
    let app = App {
        records,
        actions,
        rules,
        timers,
        imports,
        integrations,
        module_contracts,
        converters,
        policy,
        limits,
    };
    Ok((app, next))
}

/// `Policy` as IR 20 wrote it: `groups`, `roles`, the retired `0u64` 3rd slot (dropped in IR 21), and `statements`.
fn policy_at_20(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Policy, usize), InputError> {
    let below = spent(depth.deeper())?;
    let ((groups, roles, retired, statements), next) =
        read4::<Vec<Name>, Vec<Name>, u64, Vec<Statement>>(input, at, below.child())?;
    if retired != 0 {
        return Err(InputError::Malformed { reading: "policy" });
    }
    Ok((
        Policy {
            groups,
            roles,
            statements,
        },
        next,
    ))
}

/// `Vec<Integration>` as IR 20 wrote it.
fn integrations_at_20(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Vec<Integration>, usize), InputError> {
    let below = spent(depth.deeper())?;
    let (count, mut cursor) = read_u64(input, at)?;
    let mut integrations = Vec::new();
    for _ in 0..count {
        let (integration, next) = integration_at_20(input, cursor, below.child())?;
        integrations.push(integration);
        cursor = next;
    }
    Ok((integrations, cursor))
}

/// One `Integration` as IR 20 wrote it: `KeyHandle`, `Destination` and `Mark` are unchanged; `Route` carries IR 20's
/// `Verifier` and reads fail-closed with `middleware: None`.
fn integration_at_20(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Integration, usize), InputError> {
    let below = spent(depth.deeper())?;
    let (tag, n0) = read_byte(input, at)?;
    match tag {
        b'\x00' => {
            let (route, next) = route_at_20(input, n0, below.child())?;
            Ok((Integration::Route(route), next))
        }
        b'\x01' => {
            let (handle, next) = KeyHandle::decode(input, n0, below.child())?;
            Ok((Integration::KeyHandle(handle), next))
        }
        b'\x02' => {
            let (destination, next) = Destination::decode(input, n0, below.child())?;
            Ok((Integration::Destination(destination), next))
        }
        b'\x03' => {
            let (mark, next) = WireHint::decode(input, n0, below.child())?;
            Ok((Integration::Mark(mark), next))
        }
        _ => Err(InputError::Malformed {
            reading: "an integration",
        }),
    }
}

/// One `Route` as IR 20 wrote it: `name`, `path`, IR 20 `verifier`, `event_id`, `moves`.
fn route_at_20(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Route, usize), InputError> {
    let below = spent(depth.deeper())?;
    let fields = spent(below.child().deeper())?;
    let (name, n1) = Name::decode(input, at, fields.child())?;
    let (path, n2) = Text::decode(input, n1, fields.child())?;
    let (verifier, n3) = verifier_at_20(input, n2, fields.child())?;
    let (event_id, n4) = Option::<Part>::decode(input, n3, fields.child())?;
    let (moves, next) = Vec::<HookMove>::decode(input, n4, fields.child())?;
    Ok((
        Route {
            name,
            path,
            verifier,
            event_id,
            moves,
        },
        next,
    ))
}

/// IR 20's `Verifier` (`VerifierKind`, `key: Name`, `header: Text`), validated canonically and mapped fail-closed
/// to IR 21's `Verifier { middleware: None, params: empty, keys: empty }`.
fn verifier_at_20(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Verifier, usize), InputError> {
    let below = spent(depth.deeper())?;
    let fields = spent(below.child().deeper())?;
    let n1 = skip_verifier_kind_at_20(input, at, fields.child())?;
    let (_key, n2) = Name::decode(input, n1, fields.child())?;
    let (_header, next) = Text::decode(input, n2, fields.child())?;
    Ok((
        Verifier {
            middleware: None,
            params: SortedMap::default(),
            keys: Vec::new(),
        },
        next,
    ))
}

/// IR 20's `VerifierKind` (`0 => RequestSignature { digest, prefix, signed_time }`, `1 => Token`).
fn skip_verifier_kind_at_20(input: &[u8], at: usize, depth: DepthLeft) -> Result<usize, InputError> {
    let below = spent(depth.deeper())?;
    let (tag, n0) = read_byte(input, at)?;
    match tag {
        b'\x00' => {
            let fields = spent(below.child().deeper())?;
            let (digest_tag, n1) = read_byte(input, n0)?;
            if !matches!(digest_tag, b'\x00' | b'\x01') {
                return Err(InputError::Malformed { reading: "a digest" });
            }
            let (_prefix, n2) = Text::decode(input, n1, fields.child())?;
            let (_signed_time, next) = Option::<Part>::decode(input, n2, fields.child())?;
            Ok(next)
        }
        b'\x01' => Ok(n0),
        _ => Err(InputError::Malformed { reading: "a verifier" }),
    }
}
