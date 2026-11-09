//! The words of the one start path (S-CLUSTER-02, S-CLUSTER-03, S-TENANT-05): how an actor's start stands on a
//! node, why one failed, what the operator's configuration names and what a start reports of it. A start adds no
//! move to any log but the cluster's very first, so all of this is what a node says and nothing an actor stores.

use alloc::string::String;

use temper_ir::values::Value;

/// What the read an actor's start path put through the read door answered. Any of these shows the door works,
/// so the read needs no permit, and no other ending marks the actor ready (S-CLUSTER-03).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadAnswer {
    Found,
    Absent,
    Refused,
}

/// Why a start failed (S-TENANT-05). It fails only the actor it names, or the app if that actor is its control actor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartFailure {
    /// A row of its log does not read.
    CorruptRecord,
    /// What is stored under the hash its app's pointer names does not read as a bundle.
    MalformedBundle,
    /// Its store refuses what its start has to write.
    StoreCannotWrite,
    /// Its start panicked.
    Panicked,
    /// Its recovery failed some other way.
    RecoveryFailed,
}

/// How an actor's start stands on a node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartStatus {
    /// This node has no finished start of it: it holds no such actor, or its start path is still going.
    Starting,
    /// Recovered, so it admits outside requests (S-CLUSTER-03).
    Ready {
        read: ReadAnswer,
    },
    Failed {
        why: StartFailure,
    },
}

/// How an app stands: as its control actor does (S-CLUSTER-03, S-TENANT-05).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppStatus {
    Starting,
    Ready,
    Failed { why: StartFailure },
}

/// The platform issuer an operator names: its name, and its key set in the form a platform log takes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfiguredIssuer {
    pub issuer: String,
    pub keys: Value,
}

/// What the operator's configuration names, as a node reads it when it boots.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OperatorConfig {
    pub platform_issuer: Option<ConfiguredIssuer>,
}

/// What a start says of a configured value it did not apply (S-CLUSTER-02).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StartReport {
    PlatformIssuerDiffers {
        stored: ConfiguredIssuer,
        configured: ConfiguredIssuer,
    },
}

/// Why what a host holds of a bundle can't be loaded (S-TENANT-05).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BundleUnreadable {
    Malformed,
}
