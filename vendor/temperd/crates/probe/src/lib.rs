//! Code probes: named rare branches that a core records when it takes them. A probe
//! decides nothing, so adding one changes no run. A simulator reads which probes a run
//! reached, and a sweep reports the probes that no seed reached, so a passing audit is
//! not taken as evidence about a branch that never ran.
//!
//! Declare a core's probes once with [`probes!`], keep a [`Reached`] in the core, and
//! call [`Reached::hit`] on each rare branch.
use std::marker::PhantomData;

/// One core's catalogue of probes. [`probes!`] implements it.
pub trait Probe: Copy + 'static {
    /// Every probe, in declaration order. At most 64.
    const ALL: &'static [Self];
    /// This probe's place in [`Probe::ALL`].
    fn index(self) -> usize;
    /// What the branch is, for reports. Unique across cores: it starts with the core's name.
    fn name(self) -> &'static str;
}

/// Which probes of one catalogue a process has taken. One bit per probe.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reached<P> {
    bits: u64,
    catalogue: PhantomData<P>,
}

impl<P> Reached<P> {
    /// No probe taken yet.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            bits: 0,
            catalogue: PhantomData,
        }
    }
}

impl<P> Default for Reached<P> {
    fn default() -> Self {
        Self::new()
    }
}

impl<P: Probe> Reached<P> {
    /// Record that this branch ran.
    pub fn hit(&mut self, probe: P) {
        self.bits |= 1 << probe.index();
    }
    /// The probes taken, one bit each, so a reader can tell cheaply that none is new.
    #[must_use]
    pub const fn bits(&self) -> u64 {
        self.bits
    }
    /// The probes taken, in declaration order.
    pub fn iter(&self) -> impl Iterator<Item = P> + '_ {
        P::ALL
            .iter()
            .copied()
            .filter(|p| self.bits & (1 << p.index()) != 0)
    }
}

/// Declare a core's probes: the enum, its catalogue and each probe's name, from one list,
/// so that no probe can be left out of the catalogue.
///
/// ```
/// temperd_probe::probes! {
///     /// Example probes.
///     pub enum Probe {
///         Retried => "example: a request was retried",
///     }
/// }
/// assert_eq!(Probe::ALL, &[Probe::Retried]);
/// ```
#[macro_export]
macro_rules! probes {
    ($(#[$meta:meta])* $vis:vis enum $name:ident { $($variant:ident => $label:literal,)+ }) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
        $vis enum $name {
            $(#[doc = $label] $variant,)+
        }
        impl $name {
            /// Every probe, in declaration order.
            pub const ALL: &'static [Self] = &[$(Self::$variant,)+];
            /// What the branch is, for reports.
            #[must_use]
            pub const fn name(self) -> &'static str {
                match self {
                    $(Self::$variant => $label,)+
                }
            }
        }
        impl $crate::Probe for $name {
            const ALL: &'static [Self] = Self::ALL;
            fn index(self) -> usize {
                self as usize
            }
            fn name(self) -> &'static str {
                Self::name(self)
            }
        }
        const _: () = assert!($name::ALL.len() <= 64, "a Reached holds at most 64 probes");
    };
}

#[cfg(test)]
mod tests {
    crate::probes! {
        /// Probes for the test.
        enum Example {
            First => "test: first",
            Second => "test: second",
            Third => "test: third",
        }
    }

    #[test]
    fn reached_lists_the_probes_taken_in_declaration_order() {
        let mut reached = crate::Reached::new();
        assert_eq!(reached.iter().count(), 0);
        reached.hit(Example::Third);
        reached.hit(Example::First);
        reached.hit(Example::Third);
        assert_eq!(
            reached.iter().collect::<Vec<_>>(),
            [Example::First, Example::Third]
        );
        assert_eq!(
            Example::ALL,
            &[Example::First, Example::Second, Example::Third]
        );
        assert_eq!(Example::Second.name(), "test: second");
    }
}
