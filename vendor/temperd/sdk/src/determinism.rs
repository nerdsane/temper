//! Deterministic replacements for clocks, randomness, and hash collections.
//!
//! Default builds need only stable Rust and have no dependencies.
//!
//! # Clocks and randomness
//!
//! Passthrough is the default: no setup is required. Use [`install`] for a
//! process-wide configuration, or [`scope`] / [`scope_async`] to override it
//! for an operation. [`Config::seeded`]
//! provides reproducible randomness and a logical clock that advances one
//! millisecond per read. [`Config::passthrough`] opts into real system time and
//! OS entropy within a scope, even when a seeded configuration is installed.
//!
//! # Examples
//!
//! See [`collections`] for repeatable hash-collection tests and [`testing`] for
//! async time-travel tests with Tokio.
//!
//! # Feature flags
//!
//! Clocks, randomness, and collections are always available, with no external
//! dependencies. The optional `tokio` feature adds Tokio and
//! exposes the async test helpers. The [`collections`] examples do not need it.

mod clock;
pub mod collections;
mod entropy;
pub mod rand;
pub mod testing;
pub mod time;
use alloc::sync::Arc;
use core::cell::RefCell;

use core::future::{poll_fn, Future};
use core::sync::atomic::AtomicU64;
use core::time::Duration;
use core::{error::Error, fmt, pin::pin};

use std::sync::{LazyLock, Mutex, OnceLock};
use std::time::SystemTime;

thread_local! {
    static SCOPED: RefCell<Vec<Config>> = const { RefCell::new(Vec::new()) };
}

/// Optional process-wide default, installed once and overridden by thread-local scopes.
static INSTALLED: OnceLock<Config> = OnceLock::new();

/// Seconds since the Unix epoch that a seeded logical clock starts from.
///
/// A fixed, arbitrary, recognisable instant: 2023-11-14T22:13:20Z.
const LOGICAL_EPOCH_SECS: u64 = 1_700_000_000;

/// How far a seeded logical clock advances on each read.
const LOGICAL_TICK: Duration = Duration::from_millis(1);

/// The `SystemTime` a seeded logical clock starts from.
static LOGICAL_START: LazyLock<SystemTime> = LazyLock::new(|| {
    let epoch = SystemTime::UNIX_EPOCH.checked_add(Duration::from_secs(LOGICAL_EPOCH_SECS));
    assert!(
        epoch.is_some(),
        "logical epoch is outside the platform clock range"
    );
    // The assertion rejects overflow before the fallback can be observed.
    epoch.unwrap_or(SystemTime::UNIX_EPOCH)
});

/// A source of time.
///
/// Implement this to inject a clock explicitly rather than through an ambient
/// [`crate::determinism::scope`].
pub trait Clock: fmt::Debug + Send + Sync {
    /// Time elapsed on a monotonic clock since this clock's start.
    ///
    /// Unlike [`Clock::now`] this is guaranteed non-decreasing and unaffected
    /// by wall-clock adjustments.
    fn monotonic(&self) -> Duration;

    /// The current wall-clock time.
    fn now(&self) -> SystemTime;
}

/// The real system clock. Nothing about it is deterministic.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClock {
    /// Keeps construction behind the public constructors.
    _private: (),
}

/// A clock that starts at a fixed instant and advances by a fixed tick on each
/// read.
///
/// Reads are the only thing that move it, so a given sequence of operations
/// always yields the same sequence of times regardless of how fast the machine
/// runs. Time is shared across threads within a scope, so a multi-threaded
/// program is reproducible only if its read *order* is.
#[derive(Debug)]
pub struct LogicalClock {
    /// Duration advanced for each read.
    tick: Duration,
    /// Number of reads shared by all users of this clock.
    ticks: AtomicU64,
}

/// A source of random bytes.
///
/// Implement this to inject entropy explicitly rather than through an ambient
/// [`crate::determinism::scope`].
pub trait Entropy: fmt::Debug + Send + Sync {
    /// Fill `dst` with random bytes.
    fn fill(&self, dst: &mut [u8]);

    /// Whether this source is the machine's own, so that code which draws from the machine directly (the OS's
    /// random source, through `getrandom`) draws what this would. Only [`SystemEntropy`] is.
    #[inline]
    fn is_the_machines(&self) -> bool {
        false
    }
}

/// A deterministic generator: the same seed always yields the same sequence.
///
/// Uses xoshiro256\*\* seeded through `SplitMix64` — a small, fully specified,
/// statistically strong generator. It is deliberately **not** cryptographic.
/// The purpose here is reproducibility, and hand-rolling a stream cipher to get
/// it would trade a real liability for no benefit. Code that needs
/// unpredictability should keep using the OS source and record the exception.
///
/// The sequence is stable across platforms, compiler versions, and releases of
/// this crate: it is part of the public contract, because a replay that changes
/// when you upgrade is not a replay.
#[derive(Debug)]
pub struct SeededEntropy {
    /// Generator state, locked for an entire fill so each caller consumes contiguous words.
    state: Mutex<[u64; 4]>,
}

/// A nondeterministic entropy source, varying from process to process.
///
/// This exists for one purpose: so a program can opt into *not* being
/// deterministic explicitly, instead of getting that by forgetting to install a
/// configuration. It is what [`crate::determinism::Config::passthrough`] uses.
///
/// # This is not a cryptographic generator
///
/// It is seeded from `RandomState`, which std seeds from the operating system
/// once per process, and then streams from the same xoshiro256\*\* construction
/// as [`SeededEntropy`]. That makes it genuinely different on every run, which
/// is all the passthrough path promises. It is **not** suitable for keys,
/// nonces, tokens, or anything else where an adversary matters.
///
/// The reason it is not simply the OS CSPRNG: `std::random` is still unstable,
/// and this crate keeps a zero-dependency, stable-only guarantee rather than
/// taking a dependency to reach it. Security-sensitive code should use a
/// dedicated crate directly and record the exception with
/// `#[expect(nondeterministic_os_rng)]` — the lint never suggests replacing `OsRng`, precisely
/// because no deterministic substitute preserves its properties.
#[derive(Debug)]
pub struct SystemEntropy {
    /// Reproducible generator initialized with an operating-system-derived seed.
    inner: SeededEntropy,
}

/// The deterministic sources installed for a scope or a process.
#[derive(Clone, Debug)]
#[must_use]
pub struct Config {
    /// Wall and monotonic clock used by SDK time accessors.
    clock: Arc<dyn Clock>,
    /// Stream consumed by SDK random-value accessors.
    entropy: Arc<dyn Entropy>,
    /// Independent seeded hash-key stream, or standard hashing when absent.
    hash_entropy: Option<Arc<dyn Entropy>>,
}

impl Config {
    /// Capture the active sources for a worker or deferred operation.
    ///
    /// The snapshot shares clocks and entropy streams; it neither advances nor
    /// reseeds them. Install it with [`scope`] or [`scope_async`] on the worker.
    #[inline]
    pub fn capture() -> Self {
        config()
    }

    /// Real system time, OS entropy, and std's randomized collection hashing.
    ///
    /// Used by default when no configuration is installed or scoped.
    #[inline]
    pub fn passthrough() -> Self {
        Self {
            clock: {
                static SYSTEM: LazyLock<Arc<dyn Clock>> =
                    LazyLock::new(|| Arc::new(SystemClock::new()));
                Arc::clone(&SYSTEM)
            },
            entropy: Arc::new(SystemEntropy::new()),
            hash_entropy: None,
        }
    }

    /// A fully deterministic configuration derived from `seed`.
    ///
    /// The clock starts at a fixed instant and advances by a fixed tick on each
    /// read, so a given sequence of operations always produces the same values.
    /// Collections draw hash keys from a separate seeded stream, independent
    /// of random-value reads. Cloned configurations share both streams.
    #[inline]
    pub fn seeded(seed: u64) -> Self {
        Self {
            clock: Arc::new(LogicalClock::new()),
            entropy: Arc::new(SeededEntropy::new(seed)),
            hash_entropy: Some(Arc::new(SeededEntropy::new(seed))),
        }
    }

    /// Replace the clock, keeping the rest of the configuration.
    ///
    /// Use this for code that prefers explicit injection over ambient state.
    #[inline]
    pub fn with_clock(mut self, clock: Arc<dyn Clock>) -> Self {
        self.clock = clock;
        self
    }

    /// Replace the entropy source, keeping the rest of the configuration.
    #[inline]
    pub fn with_entropy(mut self, entropy: Arc<dyn Entropy>) -> Self {
        self.entropy = entropy;
        self
    }

    /// Replace the source of seeded collections' hash keys, keeping the rest of the configuration.
    #[inline]
    pub fn with_hash_entropy(mut self, entropy: Arc<dyn Entropy>) -> Self {
        self.hash_entropy = Some(entropy);
        self
    }
}

/// Returned by [`install`] when a process-wide configuration already exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AlreadyInstalled {
    /// Only a failed installation constructs this error.
    _private: (),
}

impl fmt::Display for AlreadyInstalled {
    #[inline]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a determinism configuration is already installed for this process")
    }
}

impl Error for AlreadyInstalled {}

/// Removes one thread-local configuration even when the scoped operation unwinds.
struct ScopeGuard;

impl Drop for ScopeGuard {
    fn drop(&mut self) {
        SCOPED.with(|stack| {
            stack.borrow_mut().pop();
        });
    }
}

/// Install a process-wide configuration.
///
/// May be called after using default passthrough behavior.
///
/// # Errors
///
/// Returns [`AlreadyInstalled`] if a configuration is already installed, since
/// silently replacing one would make the effective configuration depend on
/// initialisation order.
#[inline]
pub fn install(config: Config) -> Result<(), AlreadyInstalled> {
    INSTALLED
        .set(config)
        .map_err(|_config| AlreadyInstalled { _private: () })
}

/// Run `operation` with `config` installed for the current thread.
///
/// Scopes nest; the innermost wins. A scope overrides any process-wide
/// configuration from [`install`].
#[inline]
pub fn scope<T, F>(config: Config, operation: F) -> T
where
    F: FnOnce() -> T,
{
    SCOPED.with(|stack| stack.borrow_mut().push(config));
    // A guard rather than a plain pop, so an unwinding panic inside `operation` cannot
    // leave the scope stack corrupted for the rest of the thread's life.
    let _guard = ScopeGuard;
    operation()
}

/// Run `future` with `config` installed whenever it is being polled.
///
/// The configuration is installed around each individual `poll` rather than for
/// the whole await, so it follows the future across await points without
/// leaking into unrelated tasks that share the executor thread.
///
/// The inner future is pinned without boxing and is dropped when this operation
/// completes or is cancelled. Its destructor runs outside this configuration's
/// scope. The future need not implement [`Unpin`] or [`Send`].
#[inline]
pub async fn scope_async<F>(config: Config, future: F) -> F::Output
where
    F: Future,
{
    let mut pinned_future = pin!(future);
    // Keep the scope guard inside each poll, never across an await point.
    poll_fn(move |cx| scope(config.clone(), || pinned_future.as_mut().poll(cx))).await
}

/// Whether code may draw from the machine's own random source directly, as `getrandom` does.
///
/// It may only where the configuration in effect draws from it too, as passthrough does. A seeded configuration, or
/// one whose entropy panics, says no, so a draw that would go around it is refused instead of making the run depend on
/// the machine.
#[must_use]
#[inline]
pub fn the_machine_may_draw() -> bool {
    // A draw while this thread's locals are torn down sees no scope, as `config` would see none.
    let scoped = SCOPED
        .try_with(|stack| stack.borrow().last().cloned())
        .ok()
        .flatten();
    scoped
        .or_else(|| INSTALLED.get().cloned())
        .is_none_or(|config| config.entropy.is_the_machines())
}

/// The configuration in effect, or `None` if nothing is installed.
#[cfg(test)]
fn current() -> Option<Config> {
    let scoped = SCOPED.with(|stack| stack.borrow().last().cloned());
    scoped.or_else(|| INSTALLED.get().cloned())
}

/// Scoped configuration wins over installation, then the shared passthrough default.
fn config() -> Config {
    static PASSTHROUGH: OnceLock<Config> = OnceLock::new();
    let scoped = SCOPED.with(|stack| stack.borrow().last().cloned());
    scoped
        .or_else(|| INSTALLED.get().cloned())
        .unwrap_or_else(|| PASSTHROUGH.get_or_init(Config::passthrough).clone())
}

#[cfg(test)]
mod tests;
