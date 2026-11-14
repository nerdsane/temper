//! The `structure` lints: what a project's crates may hold and reach, after expansion.
//!
//! Each rule is a lint of its own and off by default, so nothing changes for a
//! project that does not ask. [`GATE`] in the environment turns them all on and makes
//! a finding fail the build; `--force-warn=structure` only reports them. Which crate
//! each rule holds in is [`CRATES`], the one list here that belongs to a project, read
//! by package name so that every target of a package is held to it.

pub mod harness_reach;
pub mod kernel_panic;
pub mod pure_cache;
pub mod second_implementation;
pub mod suppression;
pub mod target;
pub mod test_code;
pub mod unlisted_crate;
pub mod world_reach;

use std::sync::LazyLock;
use std::{env, fs};

use rustc_hir::def::{DefKind, Res};
use rustc_hir::def_id::DefId;
use rustc_hir::{Attribute, Expr, ExprKind, HirId, Path};
use rustc_interface::interface::Config;
use rustc_lint::{LateContext, LintContext as _, LintId, LintStore};
use rustc_middle::ty::print::{with_no_trimmed_paths, with_no_visible_paths};
use rustc_middle::ty::{self, GenericArg, Ty};
use rustc_session::lint::{Level, Lint};
use rustc_span::{FileName, Span};

use crate::path::DefinitionPath as _;
use Rule::{ListedReach, NoPanic, NoSecondImplementation, NoStd, NoSuppression, NoTests, NoWorld};

/// A crate that decides, and ships in a node. A list here is what a dependency may be
/// called for, so a helper crate can't carry the world or the harness in.
const KERNEL: &[Rule] = &[
    NoTests,
    NoWorld(&[]),
    ListedReach(&[]),
    NoSuppression,
    NoPanic,
];
/// The same, for a crate that builds with no operating system, as `checks/crates.txt` classes its core crates, and that
/// links no `std`: nothing it runs can read a clock, a file, the network, randomness or input, so a scenario may cache
/// what it makes of a constant for the whole process (Sesh, decision 164 (n)). `temper-kernel` is core too, and links
/// the outside crates its row names, so it is not held to this.
const CORE: &[Rule] = &[
    NoTests,
    NoWorld(&[]),
    ListedReach(&[]),
    NoSuppression,
    NoPanic,
    NoStd,
];
/// The same, for the crate that seals and checks signatures, and what RustCrypto's AEAD and ES256 name in the types
/// they hand back.
const KERNEL_THAT_SEALS: &[Rule] = &[
    NoTests,
    NoWorld(&[]),
    ListedReach(&[
        "aead",
        "chacha20",
        "chacha20poly1305",
        "cipher",
        "crypto_common",
        "ecdsa",
        "elliptic_curve",
        "hybrid_array",
        "inout",
        "p256",
        "sec1",
        "signature",
        "typenum",
    ]),
    NoSuppression,
    NoPanic,
];
/// The crate that runs an app's modules: it decides, and asks wasmtime, which returns its errors as `anyhow`'s and says
/// what stopped a module by this one type.
const MODULE_HOST: &[Rule] = &[
    NoTests,
    NoWorld(&[]),
    ListedReach(&["anyhow", "wasmtime", "wasmtime_environ::trap_encoding::Trap"]),
    NoSuppression,
    NoPanic,
];
/// The crate that evaluates policy: it decides, and asks Cedar, the one engine it may call (S-POLICY-02), by Cedar's
/// syntax tree, whose names are made of this string type.
const POLICY: &[Rule] = &[
    NoTests,
    NoWorld(&[]),
    ListedReach(&["cedar_policy_core", "smol_str::SmolStr"]),
    NoSuppression,
    NoPanic,
];
/// The one crate with one `unsafe` call (Sesh: one small crate may use `unsafe` to load precompiled modules), which reaches
/// that call and what it takes and gives back. It has no `NoSuppression`, since its one call stands behind one `#[expect]`
/// and every other crate's `forbid` can't be lowered. `checks/49-one-unsafe-call` holds its code token by token instead.
const MODULE_LOAD: &[Rule] = &[
    NoTests,
    NoWorld(&[]),
    ListedReach(&[
        "anyhow::Error",
        "wasmtime::runtime::component::component::Component",
        "wasmtime::engine::Engine",
    ]),
    NoPanic,
];
/// The crate that decides, and alone touches the operating system or the network.
const KERNEL_WITH_IO: &[Rule] = &[NoTests, ListedReach(&[]), NoSuppression, NoPanic];
/// A crate that decides, and goes out only through that crate, whose failures say which
/// `ErrorKind` they were. No other crate may call it unless its row says so, since through
/// it they would go out too.
const THROUGH_IO: &[Rule] = &[
    NoTests,
    NoWorld(&[IO_FAILURE_KIND]),
    ListedReach(&[IO_CRATE]),
    NoSuppression,
    NoPanic,
];
/// The crate of the one way out: as [`THROUGH_IO`], and it puts rustls's TLS on every https connection, by
/// rustls's types and the certificate and name types rustls hands on (Sesh, decisions 138 item 7 and 143 item 12).
const EGRESS: &[Rule] = &[
    NoTests,
    NoWorld(&[IO_FAILURE_KIND]),
    ListedReach(&[IO_CRATE, "rustls", "rustls_pki_types"]),
    NoSuppression,
    NoPanic,
];
/// The same, for the install gate, whose binaries call its library.
const ADMISSION: &[Rule] = &[
    NoTests,
    NoWorld(&[IO_FAILURE_KIND]),
    ListedReach(&["temper_admission", IO_CRATE]),
    NoSuppression,
    NoPanic,
];
/// A crate that decides, and runs on the runtime's real seams.
const HOST: &[Rule] = &[
    NoTests,
    NoWorld(&[]),
    ListedReach(&[
        "temper_egress::door::Outcome",
        "temper_egress::effects::DoorCall",
        "temper_egress::effects::DoorCalling",
        "temper_egress::effects::attempt_heard",
        "temper_egress::effects::status_heard",
        "temperd_execution::FirePace",
        "temperd_execution::actor",
        // A node's facts (decision 188): the rules temper_host's one NodeFacts runs over a node's reads, which reads
        // nothing but the `NodeReads` it is handed.
        "temperd_execution::facts",
        "temperd_messaging::NeverRan",
        "temperd_messaging::SendError",
        "temperd_ownership::Activation",
        "temperd_ownership::Lease",
        "temperd_ownership::Process",
        "temperd_ownership::actor_prefix",
        "temperd_ownership::seam::LeaseState",
        "temperd_ownership::Now",
        "temperd_storage::db::Page",
        "temperd_storage::failure::FailureKind$",
        "temperd_storage::failure::FailureKind::DiskRefused",
        "temperd_storage::failure::FailureKind::FileUnreadable",
        "temperd_storage::failure::FailureKind::Other",
    ]),
    NoSuppression,
    NoPanic,
];
/// The serving program: it decides nothing, goes out through the I/O crate, and runs a node by what the runtime's
/// own node part offers a program, on plain settings. Its vault carries out only what a committed platform move
/// journaled, through egress's one client, and a failure from the runtime's node part is mapped, never read.
const SERVE: &[Rule] = &[
    NoTests,
    NoWorld(&[IO_FAILURE_KIND, "std::io::error::Error"]),
    ListedReach(&[
        IO_CRATE,
        "temper_egress::authorities",
        "temper_egress::client::Client",
        "temper_egress::client::target::ParseRefused",
        "temper_egress::door",
        "temper_egress::effects",
        "temper_egress::vault",
        "temperd_runtime::node",
        "temperd_s3::PlainSettings",
    ]),
    NoSuppression,
    NoPanic,
];
/// The simulator, and what it may call of the runtime, its harness alone among crates.
/// The runtime holds real clocks and files as well as the seams of its simulation, and
/// only a list tells them apart. Of the world, hyp's backend writes to any `Write` it is
/// handed, and the report's binary prints what it heard and survives a run that panics.
const SIMULATOR: &[Rule] = &[
    NoTests,
    NoSecondImplementation,
    NoWorld(&[
        "std::io::error::Error",
        "std::io::stdio::_print",
        "std::io::Write",
        "std::panic::catch_unwind",
        "std::sync::poison::mutex::Mutex",
        "std::sync::poison::mutex::MutexGuard",
        "std::sync::poison::PoisonError",
    ]),
    ListedReach(&[
        "elliptic_curve",
        "hybrid_array",
        "p256",
        "primeorder",
        "rcgen",
        "rustls",
        "rustls_pki_types",
        "sec1",
        "temper_egress::client::World",
        "temper_io::net::CertificateRefused",
        "temper_io::net::NetError",
        "temper_io::net::Network",
        "temper_io::net::Pending",
        "temper_io::net::Stream",
        "temper_sim",
        "temperd_dst",
        "temperd_execution::actor::Actor",
        "temperd_execution::core::Execution",
        "temperd_execution::core::View",
        // A node's facts (decision 188): the rules a node's program runs over its node's reads, which the simulator runs
        // over its own. They read nothing but the `NodeReads` they are handed.
        "temperd_execution::facts",
        "temperd_execution::engine",
        "temperd_execution::Firing",
        "temperd_execution::Message",
        "temperd_execution::Outcome",
        "temperd_execution::Outgoing",
        "temperd_messaging::router::Output",
        "temperd_messaging::wire::answer::Kind",
        "temperd_messaging::wire::Answer",
        "temperd_messaging::NeverRan",
        "temperd_messaging::SendError",
        "temperd_ownership::store::Operation",
        "temperd_ownership::Activation",
        "temperd_ownership::Effect",
        "temperd_ownership::Owner",
        "temperd_ownership::Process",
        "temperd_ownership::RequestId",
        "temperd_ownership::Timing",
        "temperd_storage::core::Status",
        "temperd_storage::db::TimerRow",
        "temperd_storage::names::Name",
        "temperd_storage::names::Plan",
        "temperd_storage::node::IoId",
        "temperd_storage::node::Node",
        "temperd_storage::node::Notice",
        "temperd_timers::core::Timers",
        "time::error::component_range::ComponentRange",
        "time::offset_date_time::OffsetDateTime",
        "typenum",
        // Sesh, decision 143, 9: the runtime's and egress's own production code, which the simulator drives as a node
        // does. None of them reads a clock, randomness, a file or the network.
        // A node's settings as a value, which `Config::of_a_node` builds from arguments, and a constant.
        "temperd_execution::Config",
        "temperd_execution::READ_POINTER",
        // How long a node's `Node::ask` has an ask go on, and how long past that its caller waits: two constants
        // (decision 188), so the simulator's asks are held to the node's own numbers and keep no copy.
        "temperd_messaging::retry::ASK_WITHIN_MS",
        "temperd_messaging::retry::HEAR_ITS_END_MS",
        // A reading of the simulated node's clock, as `cluster.now_on(node)` hands it out. The `$` keeps `Now::sample`,
        // the real clock's fallback, unlisted.
        "temperd_ownership::Now$",
        // Pure functions of names and keys, constants, and plain data types. `store::Response` is the answer to the
        // `store::Operation` above, which the simulated bucket hands back: a door's listing reads its `Listed` page.
        "temperd_ownership::store::Response",
        "temperd_ownership::actor_prefix",
        "temperd_ownership::Lease",
        "temperd_ownership::Ownership",
        "temperd_ownership::seam::adoption_key",
        "temperd_ownership::seam::APP_MARK",
        "temperd_ownership::seam::lease_state",
        "temperd_ownership::seam::LeaseState",
        // A key prefix, a parsed row, a page of rows, error types, and functions from names to keys.
        "temperd_storage::db::GAVE_UP_PREFIX",
        "temperd_storage::db::GiveUp",
        "temperd_storage::db::Page",
        "temperd_storage::failure",
        "temperd_storage::names::image_of",
        "temperd_storage::names::list_prefix",
        "temperd_storage::names::parse_key",
        "temperd_storage::names::seed_actor",
        // A snapshot's bytes loaded into an in-memory SQLite, with no file, and its rows listed in key order: the same
        // bytes give the same rows.
        "temperd_storage::db::open_image",
        "temperd_storage::db::image_kv",
        "rusqlite::Connection",
        // The real door and client, over the network the simulator hands them.
        "temper_egress::door",
        "temper_egress::client::Client$",
        "temper_egress::client::Client::over",
        "temper_egress::effects::DoorCall",
        "temper_egress::effects::DoorCalling",
        // The listener a node runs, which the simulator's doorway runs over its own connections and turns (S-DOOR-06,
        // DST-FINDINGS 79 and 169; decision 188): the listener's seam, the rule that holds a whole request for its node,
        // and the node's readiness. It reads no clock, randomness, file or network but the `Turns`, `Listener` and
        // `Connection` it is handed. `Ready` is listed item by item, so its one wait on a real clock stays unlisted.
        "temper_io::listen::Answers",
        "temper_io::listen::Connection",
        "temper_io::listen::Ended",
        "temper_io::listen::Held",
        "temper_io::listen::Listener",
        "temper_io::listen::Reading",
        "temper_io::listen::Reads",
        "temper_io::listen::Ready$",
        "temper_io::listen::Ready::already",
        "temper_io::listen::Ready::is_open",
        "temper_io::listen::Ready::not_yet",
        "temper_io::listen::Ready::open",
        "temper_io::listen::Turns",
        "temper_io::listen::Waiting",
        "temper_io::listen::deadline_from",
        "temper_io::listen::held_for_its_node",
        "temper_io::listen::take_connections",
        // The vault a node's key work carries a destroyed key out through, over `Client::over` the simulated network and
        // with the seed's draws (DST-FINDINGS 144 and 153, inventory E-L8; decision 188). It reads no clock, randomness,
        // file or network but what it is handed; `ParseRefused` is what `Vault::new` says of a store that is no URL.
        "temper_egress::vault::Vault",
        "temper_egress::vault::Draws",
        "temper_egress::vault::VaultFailed",
        "temper_egress::client::target::ParseRefused",
    ]),
];
/// The scenarios, and what the simulator hands on to them.
const SCENARIOS: &[Rule] = &[
    NoTests,
    NoSecondImplementation,
    NoWorld(&[
        "std::env::args",
        "std::env::Args",
        "std::io::stdio::_eprint",
        "std::io::stdio::_print",
    ]),
    ListedReach(&[
        "temper_egress::client::target::ParseRefused",
        "temper_egress::client::Client$",
        "temper_egress::client::Client::over",
        "temper_egress::client::ClientError",
        "temper_egress::client::ConnectRefused",
        "temper_egress::client::Method",
        "temper_egress::client::Reply",
        "temper_egress::door",
        "temper_io::net::Network",
        "temper_sim",
        "temperd_dst::exec::JobKind",
        "temperd_dst::Step",
        "temperd_dst::schedule::Schedule",
        "temperd_ownership::Process",
        "temperd_ownership::RequestId",
        "temperd_storage::node::IoId",
        // Sesh, decision 143, 9. A test issuer's ES256 signing: keys from seed bytes and the nonce by RFC 6979, with no
        // RNG, so the same seed gives the same signature. `typenum` and `hybrid_array` are type-level numbers and arrays.
        "p256",
        "ecdsa",
        "signature",
        "sec1",
        "typenum",
        "hybrid_array",
        // A header's name, a constant.
        "temper_egress::effects::KEY_HEADER",
        // Error enums the simulator's and the host's rows already list.
        "temper_io::net::NetError",
        "temper_io::net::CertificateRefused",
        "temperd_messaging::SendError",
        // An enum and a page of rows, read by the host conformance kit's scenarios.
        "temperd_ownership::seam::LeaseState",
        "temperd_storage::db::Page",
    ]),
];
/// The build's own tool.
const TOOL: &[Rule] = &[NoTests, NoSecondImplementation, ListedReach(&[])];

/// Which crate each rule holds in, by package name.
static CRATES: &[(&str, &[Rule])] = &[
    ("temper-ir", CORE),
    ("temper-step", CORE),
    ("temper-check", CORE),
    ("temper-kernel", KERNEL_THAT_SEALS),
    ("temper-quint", CORE),
    ("temper-quint-parser", CORE),
    ("temper-host", HOST),
    ("temper-api", KERNEL),
    ("temper-wasm", MODULE_HOST),
    // Carved out of temper-wasm, with the same reach: what both engines share and what a module may import.
    ("temper-module-engine", MODULE_HOST),
    ("temper-module-load", MODULE_LOAD),
    ("temper-policy", POLICY),
    ("temper-serve", SERVE),
    ("temper-admission", ADMISSION),
    ("temper-bundle", THROUGH_IO),
    // An app's source outside the node (decision 190): a ref in a local git directory, read by running git through the
    // I/O crate, with nothing else of it.
    ("temper-source", THROUGH_IO),
    ("temper-egress", EGRESS),
    ("temper-io", KERNEL_WITH_IO),
    ("temper-sim", SIMULATOR),
    ("temper-scenarios", SCENARIOS),
    ("temper-v2", TOOL),
];

/// In the environment of a run, this makes it a gate. Flags can be replaced or lost, as
/// a target's `rustflags` replace `build.rustflags`, and a build script or a `[env]` table
/// can add to the environment but not take away from it.
pub const GATE: &str = "DETERMINISM_STRUCTURE";
/// The other lint group of this driver.
const DETERMINISM: &str = "determinism";
/// A binary a package may build besides its own, by package and by compiled name, held to
/// that package's row all the same. The gate's run of the small checker needs what admission
/// holds, nothing else may link admission (C-15), and admission's own binary has no modes
/// (S-VERIFY-07), so it can be neither a crate of its own nor part of that binary.
const OTHER_BINARIES: &[(&str, &str)] = &[("temper-admission", "proof_gate")];
/// The crate that does the I/O, under its compiled name.
const IO_CRATE: &str = "temper_io";
/// What a failure from that crate says it was: plain data, reaching nothing.
const IO_FAILURE_KIND: &str = "std::io::error::ErrorKind";
/// The prefix of the runtime's crate names, and where those crates are.
const RUNTIME: (&str, &str) = ("temperd_", "vendor/temperd/");
/// The only `cfg` names a crate on the list may ask after. A `cfg` that evaluates false
/// hides whatever it holds from every lint here, so a switch has to be asked for first.
const LISTED_CFGS: &[&str] = &[];
/// Where a crate outside production may still implement [`SEAM`], from the workspace root:
/// the scenarios' folders, and the two files that name the simulator's own test actors.
const SAMPLE_FOLDERS: &[&str] = &[
    "scenarios/sim/foundation",
    "scenarios/host/conformance",
    "crates/temper-scenarios/src/sample.rs",
    "crates/temper-sim/src/assertions/report.rs",
];
/// What each of the suite's judges may reach past its package's row, file by file from the workspace root, and no other
/// file (v2's own patch, decision 188): an invariant holds a run to the truth the runtime and the vault record, read
/// with their own types (decision 189's independent audit), so these three files may name exactly these paths.
const JUDGE_REACH: &[(&str, &[&str])] = &[
    (
        "scenarios/suite/invariant.rs",
        &[
            "temperd_dst::HandlerPanic$",
            "temperd_dst::ReadFailed$",
            "temperd_dst::ReadFailed::Poisoned$",
            "temperd_dst::ReadFailed::Storage$",
            "temperd_storage::failure::Failure$",
            "temperd_storage::failure::FailureKind$",
            "temperd_storage::failure::FailureKind::DiskRefused$",
        ],
    ),
    ("scenarios/suite/inv_no_panic.rs", &["temperd_dst::HandlerPanic$"]),
    (
        "scenarios/suite/inv_vault.rs",
        &[
            "temper_egress::vault::object_named$",
            "temper_egress::vault::opened$",
            "temper_egress::vault::VaultFailed$",
            "temper_egress::secret::value::Secret$",
        ],
    ),
];
/// The traits only production code implements, and the crate that defines them.
const SEAM: (&str, &[&str]) = ("temper_kernel", &["ActorMachine", "Txn"]);

/// The row of the package being compiled, which cargo names.
static HERE: LazyLock<Option<&'static [Rule]>> = LazyLock::new(|| {
    let Ok(package) = env::var("CARGO_PKG_NAME") else {
        return None;
    };
    let row = CRATES.iter().find(|(name, _)| *name == package);
    row.map(|(_, rules)| *rules)
});

/// One rule a crate can be held to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rule {
    /// [`harness_reach`]: only these, beyond itself, the standard library, and the
    /// production crates that touch no I/O.
    ListedReach(&'static [&'static str]),
    /// [`kernel_panic`].
    NoPanic,
    /// [`second_implementation`].
    NoSecondImplementation,
    /// [`harness_reach`]: links nothing but `core`, `alloc` and crates held to this too, and holds no static whose
    /// value can change, so nothing it runs reads anything but what it is handed and its constants. A scenario's
    /// static may cache what it makes of a constant ([`pure_cache`]).
    NoStd,
    /// [`suppression`].
    NoSuppression,
    /// [`test_code`].
    NoTests,
    /// [`world_reach`], but for what this names: a binary's arguments, verdict and output.
    NoWorld(&'static [&'static str]),
}

/// Set the group up on what the driver hands its callbacks.
pub trait SetUp {
    /// Prepare this for the group.
    fn set_up(&mut self);
}

impl SetUp for Config {
    /// Have rustc refuse every `cfg` but [`LISTED_CFGS`], in a crate on the list.
    ///
    /// A `cfg` that evaluates false leaves nothing for a lint pass to see, but rustc
    /// checks every name it parses, in `#[cfg]`, `cfg_attr` and `cfg!`, inside macro
    /// output too. So the names go from what it expects, and the check stays on,
    /// whatever a build script or the command line declared: `cfg(any())` turns it off.
    /// `unexpected_cfgs` reports them at the group's level. Names rustc does not check
    /// are `cfg(true)` and `cfg(false)`, which switch on nothing, and the nightly
    /// `version` and `target` forms, which a stable build refuses.
    fn set_up(&mut self) {
        // Under a gate no flag has a say. `--cap-lints` is the one thing that beats a
        // forbid, and what a forbid can't beat is a force-warn that got there first. It
        // is forbidden lint by lint, because rustc lets an attribute lower a forbidden
        // group, with a warning.
        let gate = env::var_os(GATE).is_some();
        if gate {
            let gate_owns = |name: &str| name.starts_with("structure") || name == "unexpected_cfgs";
            self.opts.lint_opts.retain(|(name, _)| !gate_owns(name));
            self.opts
                .lint_opts
                .extend(lints().map(|lint| (lint.name_lower(), Level::Forbid)));
            self.opts.lint_cap = None;
            // This gate is not the one that judges determinism, which holds in fewer crates.
            self.opts
                .lint_opts
                .push((DETERMINISM.to_owned(), Level::Allow));
        }
        let asked = |(name, set): &&(String, Level)| name == "structure" && *set != Level::Allow;
        let given = self
            .opts
            .lint_opts
            .iter()
            .rev()
            .find(asked)
            .map(|(_, set)| *set);
        let level = if gate { Some(Level::Forbid) } else { given };
        if let (Some(on), Some(_)) = (level, *HERE) {
            self.opts.lint_opts.push(("unexpected_cfgs".to_owned(), on));
            self.crate_check_cfg.push("cfg()".to_owned());
            self.psess_created = Some(Box::new(|psess| {
                let check = &mut psess.check_config;
                check.exhaustive_names = true;
                check
                    .expecteds
                    .retain(|name, _| LISTED_CFGS.contains(&name.as_str()));
            }));
        }
    }
}

impl SetUp for LintStore {
    /// Register every structure lint, its pass, and the group.
    fn set_up(&mut self) {
        self.register_lints(&lints());
        self.register_group(true, "structure", None, lints().map(LintId::of).to_vec());
        self.register_late_pass(|_| Box::new(test_code::TestCode));
        self.register_late_pass(|_| Box::new(second_implementation::SecondImplementation));
        self.register_late_pass(|_| Box::new(world_reach::WorldReach::default()));
        self.register_late_pass(|_| Box::new(harness_reach::HarnessReach));
        self.register_late_pass(|_| Box::new(suppression::Suppression));
        self.register_late_pass(|_| Box::new(kernel_panic::KernelPanic));
        self.register_late_pass(|_| Box::new(unlisted_crate::UnlistedCrate));
        self.register_late_pass(|_| Box::new(target::Target));
    }
}

/// Every lint of the group. A function, because rustc tells lints apart by address, and
/// a list built at compile time may hold copies of them.
fn lints() -> [&'static Lint; 8] {
    [
        test_code::STRUCTURE_TEST_CODE,
        second_implementation::STRUCTURE_SECOND_IMPLEMENTATION,
        world_reach::STRUCTURE_WORLD_REACH,
        harness_reach::STRUCTURE_HARNESS_REACH,
        suppression::STRUCTURE_SUPPRESSION,
        kernel_panic::STRUCTURE_KERNEL_PANIC,
        unlisted_crate::STRUCTURE_UNLISTED_CRATE,
        target::STRUCTURE_TARGET,
    ]
}

/// Whether the package being compiled is held to `rule`.
fn holds(rule: Rule) -> bool {
    HERE.is_some_and(|rules| rules.contains(&rule))
}

/// Whether the crate compiled under this name is a package of the list held to [`NoStd`].
fn held_to_no_std(compiled_name: &str) -> bool {
    CRATES.iter().any(|(package, rules)| {
        package.replace('-', "_") == compiled_name && rules.contains(&NoStd)
    })
}

/// Where the package being compiled may reach, if it is held to [`ListedReach`].
fn may_reach() -> Option<&'static [&'static str]> {
    HERE.unwrap_or_default().iter().find_map(|rule| {
        if let ListedReach(may) = *rule {
            Some(may)
        } else {
            None
        }
    })
}

/// What the package being compiled may reach of the world, if it is held to [`NoWorld`].
fn may_reach_of_the_world() -> Option<&'static [&'static str]> {
    HERE.unwrap_or_default().iter().find_map(|rule| {
        if let NoWorld(may) = *rule {
            Some(may)
        } else {
            None
        }
    })
}

/// Where the code at `span` was written, from the workspace root. Where the file really is,
/// so neither `..` in a `#[path]` nor a symlink can place it somewhere else.
fn written_in(cx: &LateContext<'_>, span: Span) -> Option<std::path::PathBuf> {
    let written_in = cx
        .sess()
        .source_map()
        .span_to_filename(span.source_callsite());
    let file = if let FileName::Real(real) = written_in {
        real.local_path()
            .and_then(|path| fs::canonicalize(path).ok())
    } else {
        None
    };
    let root = env::current_dir().and_then(fs::canonicalize).ok();
    file.zip(root)
        .and_then(|(at, from)| at.strip_prefix(from).ok().map(std::path::Path::to_path_buf))
}

/// Whether the code at `span` was written in a sample folder.
fn in_a_sample_folder(cx: &LateContext<'_>, span: Span) -> bool {
    written_in(cx, span).is_some_and(|inside| {
        SAMPLE_FOLDERS
            .iter()
            .any(|folder| inside.starts_with(folder))
    })
}

/// What the code at `span` may reach past its package's row because it was written in one of the suite's judges
/// ([`JUDGE_REACH`]), and nothing for any other file.
fn judge_may_reach(cx: &LateContext<'_>, span: Span) -> &'static [&'static str] {
    written_in(cx, span)
        .and_then(|inside| {
            JUDGE_REACH
                .iter()
                .find(|(file, _)| inside == std::path::Path::new(file))
                .map(|(_, paths)| *paths)
        })
        .unwrap_or_default()
}

/// Where a definition really lives, whichever path or re-export named it.
fn real_path(cx: &LateContext<'_>, definition: DefId) -> String {
    let shown = with_no_trimmed_paths!(with_no_visible_paths!(cx.tcx.def_path_str(definition)));
    shown.strip_generics().replace("::::", "::")
}

/// Report at the code the user wrote, under the lint levels of `hir_id`.
fn report(cx: &LateContext<'_>, lint: &'static Lint, hir_id: HirId, span: Span, message: String) {
    cx.tcx
        .node_span_lint(lint, hir_id, span.source_callsite(), |diag| {
            diag.primary_message(message);
        });
}

/// Every attribute of the crate, and the node it is on. rustc's lint pass hands over only
/// those on the nodes it visits, and attributes on generic parameters and on the fields of a
/// struct pattern can lower lints too.
fn every_attribute<'tcx>(cx: &LateContext<'tcx>) -> impl Iterator<Item = (HirId, &'tcx Attribute)> {
    let tcx = cx.tcx;
    tcx.hir_crate_items(()).owners().flat_map(move |owner| {
        tcx.hir_attr_map(owner)
            .map
            .iter()
            .flat_map(move |&(local_id, attributes)| {
                attributes
                    .iter()
                    .map(move |attribute| (HirId { owner, local_id }, attribute))
            })
    })
}

/// What a value of this type holds and can run, under any generics, whatever path it came by.
fn definitions_in(held: Ty<'_>) -> impl Iterator<Item = DefId> + '_ {
    let parts = held.walk().filter_map(GenericArg::as_type);
    parts.filter_map(|part| {
        let kind = *part.kind();
        if let ty::Adt(adt, _) = kind {
            Some(adt.did())
        } else if let ty::FnDef(definition, _) | ty::Foreign(definition) = kind {
            Some(definition)
        } else if let ty::Alias(_, alias) = kind {
            Some(alias.def_id)
        } else if let ty::Dynamic(bounds, ..) = kind {
            bounds.principal_def_id()
        } else {
            None
        }
    })
}

/// Every definition held by a value of the body being linted, and where it first shows:
/// every expression and pattern has a type, so a value reached by a field, an operator or
/// a `for` loop shows. What `passed` says of a place is left out there, and shows where next held.
fn held_in_body(
    cx: &LateContext<'_>,
    passed: impl Fn(DefId, HirId) -> bool,
) -> Vec<(DefId, HirId, Span)> {
    let results = cx.typeck_results();
    let mut held: Vec<(DefId, HirId, Span)> = Vec::new();
    for (local_id, value) in results.node_types().items_in_stable_order() {
        let hir_id = HirId {
            owner: results.hir_owner,
            local_id,
        };
        for definition in definitions_in(*value) {
            let first = !held.iter().any(|(seen, ..)| *seen == definition);
            if !definition.is_local() && first && !passed(definition, hir_id) {
                held.push((definition, hir_id, cx.tcx.hir_span(hir_id)));
            }
        }
    }
    held
}

/// What a path names, and if it names a type alias, what the alias stands for: `type Mine =
/// Harness` lands on `Harness` in a signature, where no value is there to show it.
fn named_by_path(cx: &LateContext<'_>, path: &Path<'_>) -> Vec<DefId> {
    let mut named: Vec<DefId> = path.res.opt_def_id().into_iter().collect();
    if let Res::Def(DefKind::TyAlias, alias) = path.res {
        named.extend(definitions_in(cx.tcx.type_of(alias).skip_binder()));
    }
    named
}

/// The definition an expression calls or names, however it got there.
fn resolved(cx: &LateContext<'_>, expr: &Expr<'_>) -> Option<DefId> {
    if let ExprKind::Path(qpath) = &expr.kind {
        cx.qpath_res(qpath, expr.hir_id).opt_def_id()
    } else if matches!(expr.kind, ExprKind::MethodCall(..)) {
        cx.typeck_results().type_dependent_def_id(expr.hir_id)
    } else {
        None
    }
}

/// Whether `real_path` is `path`, or something inside it. A path ending in `$` is that
/// item alone, so a row can name a type and leave out one of its functions.
fn within(real_path: &str, path: &str) -> bool {
    if let Some(alone) = path.strip_suffix('$') {
        return real_path == alone;
    }
    real_path
        .strip_prefix(path)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with("::"))
}
