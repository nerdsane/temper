//! The small step functions, each with its TLA+ twin in `tla/`, written from the same few lines of
//! description and sharing no code, and `altered`, which changes one of them in one way.

pub mod altered;
pub mod approvals;
pub mod calls;
pub mod climb;
pub mod door;
pub mod orders;
pub mod pairs;
pub mod quarantine;
pub mod registry;
pub mod rounds;
pub mod seats;
pub mod wide;
pub mod withdrawn;

use temper_step::explore::{ExploreStep, Instance};

/// What the search must find for one safety rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Known {
    /// False, and the first bad run is this many moves.
    FalseAt(u64),
    Holds,
}

/// What the search must find for one liveness rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KnownLiveness {
    /// False, on a run that stops with nothing owed.
    FalseStopping,
    /// False, on a run that goes round for ever.
    FalseCycling,
    Holds,
}

/// A step function and how TLC reads the same app.
pub trait Twin: ExploreStep {
    /// The file in `tla/`, and the module in it.
    const MODULE: &'static str;

    /// The lines of a TLC model's constants for this instance. Both sides read their bounds from it.
    fn constants(&self, instance: &Instance<Self::Value>) -> Vec<String>;

    /// The state as `variable = value` lines, as TLC prints them, leaving out white space.
    fn tla_state(&self, state: &Self::State) -> Vec<String>;

    /// What is known of each rule, by name: the planted bugs it must find and the rules it must clear.
    fn known(&self) -> Vec<(&'static str, Known)> {
        Vec::new()
    }

    fn known_liveness(&self) -> Vec<(&'static str, KnownLiveness)> {
        Vec::new()
    }
}

/// `<<a,b>>`, which is how TLC prints a sequence, and a function over `1..n`.
pub fn sequence(items: impl IntoIterator<Item = String>) -> String {
    format!("<<{}>>", items.into_iter().collect::<Vec<_>>().join(","))
}

pub fn boolean(value: bool) -> String {
    (if value { "TRUE" } else { "FALSE" }).to_string()
}

pub fn text(value: &str) -> String {
    format!("\"{value}\"")
}

/// Reads bytes in order, for `decode`.
pub struct Reader<'a>(pub &'a [u8]);

impl Reader<'_> {
    pub fn byte(&mut self) -> Option<u8> {
        let (first, rest) = self.0.split_first()?;
        self.0 = rest;
        Some(*first)
    }

    pub fn flag(&mut self) -> Option<bool> {
        self.byte().map(|byte| byte != 0)
    }

    pub fn is_done(&self) -> bool {
        self.0.is_empty()
    }
}
