//! Every limit, budget and ceiling in kernel code, once each (C-04).
//!
//! A limit is one typed value per resource. Its type says its unit, and it carries its reason: what a
//! provider or a resource can hold, a named attack, or the SPEC entry whose promise sets it. Every
//! layer reads it from here, the kernel model's constants included.
//!
//! `Limit::new` is private to this file, so no other file can make one. `temper-v2 limits` refuses a
//! bare number anywhere else in kernel code, a second entry for one resource and an entry whose reason
//! is none of these. An invented limit is removed, never turned into a setting.
//!
//! A number SPEC calls stated is added here, with its reason, by the unit that builds its promise.

use crate::errors::LimitReached;

/// What a limit is counted in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    Bytes,
    Milliseconds,
    Count,
    Levels,
}

/// An amount in one unit, which only a limit in that unit can be asked about.
pub trait Amount: Copy + PartialOrd {
    const UNIT: Unit;
    fn get(self) -> u64;
}

/// A number of bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Bytes(pub u64);

/// A length of time on the log holder's clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Milliseconds(pub u64);

/// A number of things of the kind the limit's resource names.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Count(pub u64);

/// A number of levels of nesting or recursion.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Levels(pub u64);

macro_rules! amount {
    ($name:ident) => {
        impl Amount for $name {
            const UNIT: Unit = Unit::$name;
            fn get(self) -> u64 {
                self.0
            }
        }
    };
}

amount!(Bytes);
amount!(Milliseconds);
amount!(Count);
amount!(Levels);

/// Why a limit is what it is. A number with none of these reasons is an invented limit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// What a provider or a resource can hold, in words.
    Resource(&'static str),
    /// The attack this limit stops, by name.
    Attack(&'static str),
    /// The SPEC entry whose promise sets this number, by ID, and what it sets.
    Spec(&'static str),
}

/// One limit: which resource, how much of it and why.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limit<A> {
    resource: &'static str,
    value: A,
    reason: Reason,
}

impl<A: Copy> Limit<A> {
    const fn new(resource: &'static str, value: A, reason: Reason) -> Self {
        Self {
            resource,
            value,
            reason,
        }
    }

    pub const fn resource(&self) -> &'static str {
        self.resource
    }

    pub const fn value(&self) -> A {
        self.value
    }

    pub const fn reason(&self) -> Reason {
        self.reason
    }
}

impl<A: Amount> Limit<A> {
    /// The amount, if this limit allows it, or else the typed refusal to show.
    pub fn within(&self, amount: A) -> Result<A, LimitReached> {
        if amount > self.value {
            return Err(LimitReached {
                resource: self.resource,
                unit: A::UNIT,
                limit: self.value.get(),
                amount: amount.get(),
            });
        }
        Ok(amount)
    }
}

/// How deep kernel code may recurse on what an app gave it. A deep input once overflowed the stack and
/// took every tenant on the node with it (L2-180).
pub const RECURSION: Limit<Levels> = Limit::new(
    "recursion on app input",
    Levels(128),
    Reason::Resource("a thread's default 2 MiB stack, at up to 16 KiB a level"),
);

/// How many more levels a recursive function may go. Every recursive function in kernel code takes one
/// and spends it, so that no input can take it past its limit (C-03). Spending one gives it up, so a
/// recursive call can't go on with the levels it started from.
#[derive(Debug, PartialEq, Eq)]
pub struct DepthLeft {
    limit: Limit<Levels>,
    left: u64,
}

impl DepthLeft {
    /// All of a limit's levels, for the outermost call.
    pub const fn of(limit: Limit<Levels>) -> Self {
        Self {
            limit,
            left: limit.value.0,
        }
    }

    /// The levels left below this one, or the typed refusal once none are.
    pub fn deeper(self) -> Result<Self, LimitReached> {
        match self.left.checked_sub(1) {
            Some(left) => Ok(Self { left, ..self }),
            None => Err(LimitReached {
                resource: self.limit.resource,
                unit: Unit::Levels,
                limit: self.limit.value.0,
                amount: self.limit.value.0.saturating_add(1),
            }),
        }
    }

    /// These same levels again, for the next of several children at one level.
    pub const fn again(&self) -> Self {
        Self {
            limit: self.limit,
            left: self.left,
        }
    }
}
