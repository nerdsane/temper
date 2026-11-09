//! A committed effect's call through the door (S-WORK-07, S-DOOR-12).
//!
//! An `OutsideCall`'s request is a record of `method`, `path` and `body`, each text: the path goes below its
//! destination's prefix, as an [`EffectDescriptor`](crate::door::EffectDescriptor)'s does. A status query is a GET
//! of the destination's declared path, under its prefix. Any 2xx says the effect was done, with what the effect's
//! own answer would hold if it holds anything, and any other answer says it was not.
//!
//! Not yet: nothing sends an effect or asks a query.

/// The header that carries an effect's stored key, on every attempt and every status query, whether or not
/// its destination honours keys.
pub const KEY_HEADER: &str = "idempotency-key";
