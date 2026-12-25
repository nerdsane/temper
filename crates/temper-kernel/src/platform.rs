//! Platform logs (S-LOG-11) and what lives in them: tenants, issuer bindings and identity records, vault
//! metadata, the app registry and cluster membership, one log per tenant and one for the cluster, each the
//! log of one kernel-run actor under the same commit rules as any other actor's. Making, renaming and
//! deleting an app or a tenant (S-TENANT-09) are moves here.
//!
//! The cluster's log is the actor [`CLUSTER_LOG`]; a tenant's is the actor its create-tenant move names, and
//! the host tells the machine which it is from the name the runtime holds it under. A request says who asks,
//! from the credential the authenticator verified, never from its input. A reply names every log position its decision
//! read.
//!
//! [`PlatformMachine`] holds no fact between runs. Each run folds its log's rows, so a decision is never made
//! on anything older than the position it fills, and a move is one commit row, by the one line in `commit.rs`.
//! A fact is a written record, whole as the move left it, and what a log holds of it is the last one written.
//! Who may ask what is the one closed table in [`may_ask`], and what a move takes is closed by [`taken`]. A
//! decision reads what the fold holds and runs nothing, so all it can come to is a move, a fact or a refusal.
//!
//! What this can't do from inside one transaction: a tenant's log can't read the cluster's, since a move reads
//! its own actor alone (S-LOG-01). So a binding names the claim's position as the request handler that claimed it says,
//! and a tenant's log takes its own existence from whoever may ask it, the platform, as the request handler routes it.
//! A binding's uniqueness is the claim it names (S-COMMIT-04): the request handler claims the pair in the cluster's log, the
//! one log every claim on a pair is in, and binds it here naming that claim's position. What a claim does not do
//! yet is in `docs/NOT-WIRED.md`: it holds no attempt, and nothing releases it.
//! The key table has no shell yet (see `keys.rs`), so a key's making and destroying is its journaled commit.

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::mem::size_of;

use temper_ir::encoding::write_u64;
use temper_ir::errors::InputError;
use temper_ir::hash::sha256;
use temper_ir::kinds::principal::Cause;
pub use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::limits::Caps;
use temper_ir::scope::TenantScope;
pub use temper_ir::scope::{AppId, TenantId};
use temper_ir::sorted::SortedMap;
use temper_ir::values::Time;
pub use temper_ir::values::{Int, Name, OpaqueId, Value};

use crate::caller::CauseStanding;
use crate::chain::{HeadNamed, chain_head, head_named_after, naming_head, naming_head_at};
pub use crate::commit::PlatformPosition as LogPosition;
use crate::commit::{
    CommitKey, CommitRecord, FactsReceipt, MoveRequest, Serving, WrittenRecord, append_fact_move, blamed_on_a_row,
    commit_time_after, facts_bucket_receipt, kernel_set,
};
use crate::dedup::{DedupEntry, fingerprint, params_digest, window_opens};
use crate::effects::{put_input, read_input};
use crate::facts::{
    AgentKinds, Audience, Binding, CallerKey, ClaimableRoles, Fact, IssuerUrl, KeySet, NodeCertificate, Person,
    ReadableName, Registered, SealedSubject, line_in,
};
use crate::keys::{KeyId, TenantKey, VaultKey, bytes_of_hex, hex_of};
use crate::log::{
    Reader, commit_row_at, commit_rows_from, feed, log_key, put_option, put_text, read_value, write_value,
};
use crate::outside::{Journaled, OutsideChange};
use crate::overdue::OverduePace;
use crate::policy::AuthorizerFactory;
pub use crate::presentation::is_a_key_set;
use crate::read_models::latest_checkpoint;
use crate::scope::{ActorScope, RunningScope, ScopeHandle, mint_drawn_app, mint_drawn_tenant};
use crate::served::{FindsTables, ServedMachine};
use crate::start::{NotRecovered, NothingStored, ReadAnswer, StartFailure, StartRead};
use crate::{ActorMachine, DueTimer, MachineError, OnNode, Txn};

/// The actor the cluster's platform log is the log of.
pub const CLUSTER_LOG: &str = "cluster-platform";
/// What the read a log's start makes through its own authorizer is told from any caller's by. It commits nothing.
const START_READ: &str = "a log's start";

/// The names a request's input and a reply's facts use.
pub mod field {
    pub const ISSUER: &str = "issuer";
    pub const AUDIENCE: &str = "audience";
    /// A list of records, one per key: `kid`, `crv`, `x` and `y`, each text.
    pub const KEYS: &str = "keys";
    /// The binding's mark that it signs people in (S-AUTH-02).
    pub const SIGNS_PEOPLE_IN: &str = "signs_people_in";
    /// The binding's mark that it manages apps (S-AUTH-02).
    pub const MANAGES_APPS: &str = "manages_apps";
    /// The agent types a binding lets a verified claim name (S-AUTH-08).
    pub const AGENT_KINDS: &str = "agent_kinds";
    /// The binding's mark that every credential verified against it says its cap, the claim `only_roles`, and the roles
    /// that claim may name, a list kept apart from its agent kinds (S-AUTH-08). Only `set_cap` sets them, never a bind.
    pub const CAP_REQUIRED: &str = "cap_required";
    pub const CLAIMABLE_ROLES: &str = "claimable_roles";
    /// The position in the cluster's log of the claim a binding commits under.
    pub const CLAIM_POSITION: &str = "claim_position";
    pub const TENANT: &str = "tenant";
    /// The actor a tenant's platform log is the log of.
    pub const LOG: &str = "log";
    pub const APP: &str = "app";
    /// Every tenant the cluster's log made, each with its id and its log.
    pub const TENANTS: &str = "tenants";
    /// Every live app a tenant's log made, each with its id, its readable name and what its actors are called.
    pub const APPS: &str = "apps";
    /// What the name the runtime holds each actor of this app under starts with, as its create move's handle wrote it.
    pub const ACTORS: &str = "actors";
    pub const IMPORTER: &str = "importer";
    /// The apps whose imports name this one (S-EVOLVE-06).
    pub const IMPORTED_BY: &str = "imported_by";
    pub const READABLE_NAME: &str = "readable_name";
    /// Who installed the app, which never changes.
    pub const INSTALLING_OWNER: &str = "installing_owner";
    /// That this app's delete committed, so its id and its name stay taken for good.
    pub const RETIRED: &str = "retired";
    pub const USER: &str = "user";
    /// That this person's erasure committed.
    pub const ERASED: &str = "erased";
    /// That a credential yielding this id is refused from here on (S-AUTH-02).
    pub const REVOKED: &str = "revoked";
    /// How many times this person has been erased, held under their first id alone (S-AUTH-01).
    pub const ERASURES: &str = "erasures";
    /// The person's id before any erasure, which their count is held under.
    pub const FIRST_ID: &str = "first_id";
    /// How many erasures this id comes after.
    pub const GENERATION: &str = "generation";
    /// The subject, only as sealed under that person's key, with the nonce it took (S-AUTH-01).
    pub const SEALED_SUBJECT: &str = "sealed_subject";
    /// That an identity record of this id is held, so the authenticator that verifies its person makes none.
    pub const RECORDED: &str = "recorded";
    pub const HANDLE: &str = "handle";
    /// A vault key's version as its writer last read it, which a write compares against: 0 when it read none
    /// (S-DOOR-03).
    pub const EXPECTED: &str = "expected";
    /// A vault key's version: the position, in its tenant's log, of the commit that last sealed it.
    pub const VERSION: &str = "version";
    /// A position of this log, which a read of a commit names.
    pub const POSITION: &str = "position";
    /// The key the commit a read of one commit names was asked under, by which its receipt finds it once a checkpoint
    /// took it out (S-LOG-10).
    pub const KEY: &str = "key";
    /// The position of the app's control actor's log whose move permitted this rename, delete or vault write
    /// (S-TENANT-09, S-DOOR-03), which the platform carries here.
    pub const DECIDED_AT: &str = "decided_at";
    /// One commit of this log, as its row in hex, which holds names and never a value (S-LOG-04).
    pub const COMMIT: &str = "commit";
    /// What a commit a checkpoint took out changed outside every actor, in place of its row: only ever none, since one
    /// that changed something keeps its row while its receipt answers (S-LOG-10).
    pub const OUTSIDE: &str = "outside";
    pub const NODE: &str = "node";
    pub const CERTIFICATE: &str = "certificate";
}

/// What each fact a platform log holds is written as, each a record type no app's log shares.
pub(crate) mod fact {
    pub const PLATFORM_ISSUER: &str = "platform_issuer";
    pub const NODE: &str = "node";
    pub const TENANT: &str = "tenant";
    pub const CLAIM: &str = "claim";
    pub const BINDING: &str = "binding";
    pub const IDENTITY: &str = "identity";
    pub const ERASURES: &str = "erasures";
    pub const APP: &str = "app";
}

/// What a platform log can be asked. Which of them a log takes is [`Log::takes`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum PlatformAction {
    RecordPlatformIssuer,
    ReadPlatformIssuer,
    JoinNode,
    ReadNode,
    CreateTenant,
    ClaimPair,
    BindIssuer,
    RotateKeys,
    /// The platform sets a binding's agent kinds to the list it names, whole, so a kind can be added or taken away
    /// (S-AUTH-08). Its keys, marks and app are kept.
    SetAgentKinds,
    /// The platform sets a binding's cap, whole: whether every credential on it must say one, and the roles one may
    /// claim (S-AUTH-08). Its keys, marks, kinds and app are kept. A bind never sets it, so a release that has no such
    /// move can't read a log a cap is in and ignore the cap: it refuses the whole log.
    SetCap,
    ReadBinding,
    RecordIdentity,
    ReadIdentity,
    RevokeIdentity,
    RecordVaultEntry,
    ReadVaultEntry,
    /// A person or the platform writes a vault key, by compare-and-set against the version it names (S-DOOR-03).
    /// The move names the key and never carries the value, which the vault seals once this commit names it.
    WriteVaultKey,
    /// A person or the platform removes a vault key, by compare-and-set against the version it names (S-DOOR-03).
    /// Commits [`OutsideChange::VaultRemoved`] so the key is no longer readable from the vault.
    DeleteVaultKey,
    /// One commit of this log, so that a node can carry out what it changed outside every actor (S-LOG-04).
    ReadCommit,
    CreateApp,
    RenameApp,
    DeleteApp,
    ReadApp,
    /// Every tenant, for the platform's status of them (S-CLUSTER-07).
    ReadTenants,
    /// Every live app of this tenant, for the platform's status of them (S-CLUSTER-07).
    ReadApps,
    /// The app, for a caller who may change it: its owner, or an agent for its owner under a binding that manages
    /// apps (S-EVOLVE-01). Anyone else is refused, and it writes nothing.
    ReadAppToChange,
    /// The app an owner has under this readable name, which a request's redirect asks (S-READ-03).
    ReadAppNamed,
    RecordImport,
    DeleteTenant,
    EraseUser,
    ResolveIssuer,
    ReadStanding,
}

impl PlatformAction {
    pub const ALL: [Self; 32] = [
        Self::RecordPlatformIssuer,
        Self::ReadPlatformIssuer,
        Self::JoinNode,
        Self::ReadNode,
        Self::CreateTenant,
        Self::ClaimPair,
        Self::BindIssuer,
        Self::RotateKeys,
        Self::SetAgentKinds,
        Self::SetCap,
        Self::ReadBinding,
        Self::RecordIdentity,
        Self::ReadIdentity,
        Self::RevokeIdentity,
        Self::RecordVaultEntry,
        Self::ReadVaultEntry,
        Self::WriteVaultKey,
        Self::DeleteVaultKey,
        Self::ReadCommit,
        Self::CreateApp,
        Self::RenameApp,
        Self::DeleteApp,
        Self::ReadApp,
        Self::ReadTenants,
        Self::ReadApps,
        Self::ReadAppToChange,
        Self::ReadAppNamed,
        Self::RecordImport,
        Self::DeleteTenant,
        Self::EraseUser,
        Self::ResolveIssuer,
        Self::ReadStanding,
    ];

    /// What a commit row calls this move.
    pub const fn word(self) -> &'static str {
        match self {
            Self::RecordPlatformIssuer => "record_platform_issuer",
            Self::ReadPlatformIssuer => "read_platform_issuer",
            Self::JoinNode => "join_node",
            Self::ReadNode => "read_node",
            Self::CreateTenant => "create_tenant",
            Self::ClaimPair => "claim_pair",
            Self::BindIssuer => "bind_issuer",
            Self::RotateKeys => "rotate_keys",
            Self::SetAgentKinds => "set_agent_kinds",
            Self::SetCap => "set_cap",
            Self::ReadBinding => "read_binding",
            Self::RecordIdentity => "record_identity",
            Self::ReadIdentity => "read_identity",
            Self::RevokeIdentity => "revoke_identity",
            Self::RecordVaultEntry => "record_vault_entry",
            Self::ReadVaultEntry => "read_vault_entry",
            Self::WriteVaultKey => "write_vault_key",
            Self::DeleteVaultKey => "delete_vault_key",
            Self::ReadCommit => "read_commit",
            Self::CreateApp => "create_app",
            Self::RenameApp => "rename_app",
            Self::DeleteApp => "delete_app",
            Self::ReadApp => "read_app",
            Self::ReadTenants => "read_tenants",
            Self::ReadApps => "read_apps",
            Self::ReadAppToChange => "read_app_to_change",
            Self::ReadAppNamed => "read_app_named",
            Self::RecordImport => "record_import",
            Self::DeleteTenant => "delete_tenant",
            Self::EraseUser => "erase_user",
            Self::ResolveIssuer => "resolve_issuer",
            Self::ReadStanding => "read_standing",
        }
    }

    pub(crate) fn from_word(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|action| action.word() == word)
    }

    /// Whether this only reads. A read commits nothing, so it has no receipt and no write's key is its business: the
    /// authenticator's reads all go under one key, and a start's read under the key of the record it may go on to make.
    pub(crate) const fn only_reads(self) -> bool {
        matches!(
            self,
            Self::ReadPlatformIssuer
                | Self::ReadNode
                | Self::ReadBinding
                | Self::ReadIdentity
                | Self::ReadVaultEntry
                | Self::ReadCommit
                | Self::ReadApp
                | Self::ReadTenants
                | Self::ReadApps
                | Self::ReadAppToChange
                | Self::ReadAppNamed
                | Self::ResolveIssuer
                | Self::ReadStanding
        )
    }
}

/// An issuer and audience pair, which is bound in at most one tenant (S-AUTH-02).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct IssuerAudience {
    pub issuer: String,
    pub audience: String,
}

/// One ask of a platform log.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlatformRequest {
    /// What tells this request from another: one delivered twice is one move, as on any actor.
    pub key: u64,
    pub action: PlatformAction,
    /// The caller's keys as sent.
    pub input: Vec<(String, Value)>,
    /// Who it runs as, from the credential the authenticator verified.
    pub principal: Principal,
    /// The pair that credential verified against. The platform issuer's has none.
    pub verified_under: Option<IssuerAudience>,
}

impl PlatformRequest {
    pub fn to_bytes(&self) -> Result<Vec<u8>, MachineError> {
        let mut out = Vec::new();
        write_u64(self.key, &mut out);
        put_text(self.action.word(), &mut out)?;
        put_input(&self.input, &mut out)?;
        write_value(&Value::Principal(self.principal.clone()), &mut out)?;
        put_option(self.verified_under.as_ref(), &mut out, |pair, out| {
            put_text(&pair.issuer, out)?;
            put_text(&pair.audience, out)
        })?;
        Ok(out)
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, MachineError> {
        let misread = |reading| MachineError::from(InputError::Malformed { reading });
        let mut reader = Reader::over(bytes);
        let key = reader.number()?;
        let action = PlatformAction::from_word(&reader.text()?).ok_or_else(|| misread("a platform action"))?;
        let input = read_input(&mut reader)?;
        let Value::Principal(principal) = read_value(&mut reader)? else {
            return Err(misread("a platform request's principal"));
        };
        let verified_under = match reader.byte()? {
            0 => None,
            1 => Some(IssuerAudience {
                issuer: reader.text()?,
                audience: reader.text()?,
            }),
            _ => return Err(misread("a platform request's pair")),
        };
        reader.finished()?;
        Ok(Self {
            key,
            action,
            input,
            principal,
            verified_under,
        })
    }
}

/// Why a platform log did not do what it was asked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlatformRefusal {
    /// This caller may not do this.
    NotAllowed,
    /// The input holds what this move does not take.
    BadInput {
        why: String,
    },
    /// This owner already has an app by that name, or once did.
    NameTaken,
    /// It is recorded once, and it was.
    AlreadyRecorded,
    /// That pair is claimed by another tenant.
    PairClaimed,
    NoSuch,
    /// It was deleted, and its id is retired for good.
    Gone,
    /// This key holds another write on this log: another move, another caller or other input. It wrote nothing, as
    /// on any other actor (S-COMMIT-03).
    KeyConflict,
    /// A vault key is at this version, and the write compared against another (S-DOOR-03).
    StaleVersion {
        current: u64,
    },
}

impl PlatformRefusal {
    fn write(&self, out: &mut Vec<u8>) -> Result<(), InputError> {
        match self {
            Self::NotAllowed => out.push(b'n'),
            Self::BadInput { why } => {
                out.push(b'b');
                put_text(why, out)?;
            }
            Self::NameTaken => out.push(b't'),
            Self::AlreadyRecorded => out.push(b'r'),
            Self::PairClaimed => out.push(b'c'),
            Self::NoSuch => out.push(b's'),
            Self::Gone => out.push(b'g'),
            Self::KeyConflict => out.push(b'k'),
            Self::StaleVersion { current } => {
                out.push(b'v');
                write_u64(*current, out);
            }
        }
        Ok(())
    }

    fn read(reader: &mut Reader<'_>) -> Result<Self, InputError> {
        Ok(match reader.byte()? {
            b'n' => Self::NotAllowed,
            b'b' => Self::BadInput { why: reader.text()? },
            b't' => Self::NameTaken,
            b'r' => Self::AlreadyRecorded,
            b'c' => Self::PairClaimed,
            b's' => Self::NoSuch,
            b'g' => Self::Gone,
            b'k' => Self::KeyConflict,
            b'v' => Self::StaleVersion {
                current: reader.number()?,
            },
            _ => {
                return Err(InputError::Malformed {
                    reading: "why a platform log refused",
                });
            }
        })
    }
}

/// What a platform log answers. Each form names every log position its decision read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlatformReply {
    /// It committed at this position of this log, and made these: a new tenant's id and log, or a new
    /// app's id.
    Applied {
        position: u64,
        read: Vec<LogPosition>,
        made: BTreeMap<Name, Value>,
    },
    /// What a read asked for.
    Found {
        read: Vec<LogPosition>,
        fact: BTreeMap<Name, Value>,
    },
    Refused {
        reason: PlatformRefusal,
        read: Vec<LogPosition>,
    },
}

fn read_fields(reader: &mut Reader<'_>) -> Result<BTreeMap<Name, Value>, MachineError> {
    let Value::Record(fields) = read_value(reader)? else {
        return Err(InputError::Malformed {
            reading: "a platform reply's fields",
        }
        .into());
    };
    Ok(fields.into_entries().into_iter().collect())
}

impl PlatformReply {
    pub fn to_bytes(&self) -> Result<Vec<u8>, MachineError> {
        let mut out = Vec::new();
        match self {
            Self::Applied { position, read, made } => {
                out.push(b'a');
                write_u64(*position, &mut out);
                LogPosition::put(read, &mut out)?;
                write_value(&Value::Record(made.clone().into()), &mut out)?;
            }
            Self::Found { read, fact } => {
                out.push(b'f');
                LogPosition::put(read, &mut out)?;
                write_value(&Value::Record(fact.clone().into()), &mut out)?;
            }
            Self::Refused { reason, read } => {
                out.push(b'r');
                reason.write(&mut out)?;
                LogPosition::put(read, &mut out)?;
            }
        }
        Ok(out)
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, MachineError> {
        Ok(Self::read_naming_its_head(bytes)?.0)
    }

    /// Where the log stands that this reply is a receipt of, if it says (S-LOG-07).
    pub fn head_named(bytes: &[u8]) -> Result<Option<HeadNamed>, MachineError> {
        Ok(Self::read_naming_its_head(bytes)?.1)
    }

    fn read_naming_its_head(bytes: &[u8]) -> Result<(Self, Option<HeadNamed>), MachineError> {
        let mut reader = Reader::over(bytes);
        let reply = match reader.byte()? {
            b'a' => Self::Applied {
                position: reader.number()?,
                read: LogPosition::read(&mut reader)?,
                made: read_fields(&mut reader)?,
            },
            b'f' => Self::Found {
                read: LogPosition::read(&mut reader)?,
                fact: read_fields(&mut reader)?,
            },
            b'r' => Self::Refused {
                reason: PlatformRefusal::read(&mut reader)?,
                read: LogPosition::read(&mut reader)?,
            },
            _ => {
                return Err(InputError::Malformed {
                    reading: "a platform reply",
                }
                .into());
            }
        };
        let head = head_named_after(&mut reader)?;
        Ok((reply, head))
    }

    /// What its caller hears: this reply and, if it is the receipt of a commit, where this log stands there (S-LOG-07).
    fn naming_its_head(&self, txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
        let mut answer = self.to_bytes()?;
        if let &Self::Applied { position, .. } = self {
            naming_head_at(position, &mut answer, txn)?;
        }
        Ok(answer)
    }
}

/// A tenant's id as a request or a reply holds it.
pub fn tenant_value(tenant: TenantId) -> Value {
    Value::Text(tenant.as_value_text().into())
}

/// The tenant's id a value holds, if it holds one.
pub fn tenant_in(value: &Value) -> Option<TenantId> {
    bits_in(value).map(TenantId::new)
}

/// An app's id as a request or a reply holds it.
pub fn app_value(app: AppId) -> Value {
    Value::Text(app.as_value_text().into())
}

/// The app's id a value holds, if it holds one.
pub fn app_in(value: &Value) -> Option<AppId> {
    bits_in(value).map(AppId::new)
}

fn bits_in(value: &Value) -> Option<u128> {
    let Value::Text(text) = value else {
        return None;
    };
    u128::from_str_radix(text, 16).ok()
}

pub(crate) type Fields = BTreeMap<Name, Value>;

/// A refusal of what an input holds, which says what was wrong and holds nothing the caller sent (C-03).
pub(crate) fn bad_input(why: &str) -> PlatformRefusal {
    PlatformRefusal::BadInput { why: String::from(why) }
}

/// One of this file's own words as a name, which each is.
fn word_name(word: &str) -> Result<Name, PlatformRefusal> {
    Name::parse(word).map_err(|_| bad_input("a platform word that is no name"))
}

/// A written record's fields, by the names in [`field`].
fn fields_of<const N: usize>(pairs: [(&str, Value); N]) -> Result<Fields, PlatformRefusal> {
    let mut fields = Fields::new();
    for (word, value) in pairs {
        fields.insert(word_name(word)?, value);
    }
    Ok(fields)
}

/// The field of this name, if it is there.
pub(crate) fn field_in<'a>(fields: &'a Fields, word: &str) -> Option<&'a Value> {
    fields.get(&Name::parse(word).ok()?)
}

/// One part of a record value, by its word.
pub(crate) fn part_in<'a>(parts: &'a SortedMap<Name, Value>, word: &str) -> Option<&'a Value> {
    parts.get(&Name::parse(word).ok()?)
}

pub(crate) fn is_set(fields: &Fields, word: &str) -> bool {
    field_in(fields, word) == Some(&Value::Bool(true))
}

/// One line of a list a read gives: these fields of a fact, all of which it was written with.
fn listed_record<const N: usize>(shown: [(&str, Option<Value>); N]) -> Result<Value, PlatformRefusal> {
    let mut fields = Fields::new();
    for (word, value) in shown {
        let value = value.ok_or_else(|| bad_input("a fact without a field it is written with"))?;
        fields.insert(word_name(word)?, value);
    }
    Ok(Value::Record(fields.into()))
}

/// One fact as a commit writes it, every part of it through its type (S-DOOR-09).
pub(crate) fn written(fact: &Fact) -> Result<WrittenRecord, InputError> {
    let (record, id, fields) = fact.parts()?;
    Ok(WrittenRecord { record, id, fields })
}

/// One change to a store outside every actor as a commit writes it (S-LOG-04).
pub(crate) fn journaled(change: &OutsideChange) -> Result<WrittenRecord, InputError> {
    change.to_written()
}

/// An id these facts name, by the one rule of an id.
fn opaque_id_of(text: &str) -> Result<OpaqueId, PlatformRefusal> {
    OpaqueId::parse(text).map_err(|_| bad_input("this is no id: it is empty, too long or holds a control character"))
}

/// An issuer and audience pair as one opaque id: never text a caller framed, so no two pairs share one.
pub(crate) fn pair_id(issuer: &str, audience: &str) -> Result<OpaqueId, PlatformRefusal> {
    let mut framed = Vec::new();
    put_text(issuer, &mut framed).map_err(|_| bad_input("an issuer that is no text"))?;
    put_text(audience, &mut framed).map_err(|_| bad_input("an audience that is no text"))?;
    opaque_id_of(&sha256(&framed).hex())
}

/// A new id's bits: a digest of the one place in the one log it is drawn at, which no two commits an answer can
/// name ever share, and in which no caller's text has any part (S-TENANT-09). The epoch keeps a holder from
/// drawing what a replaced holder drew at that position and never answered.
fn drawn_bits(kind: &str, log: &str, position: u64, epoch: u64) -> u128 {
    let mut seed = Vec::new();
    feed(kind.as_bytes(), &mut seed);
    feed(log.as_bytes(), &mut seed);
    write_u64(position, &mut seed);
    write_u64(epoch, &mut seed);
    let mut bits = [0; size_of::<u128>()];
    for (to, from) in bits.iter_mut().zip(sha256(&seed).0) {
        *to = from;
    }
    u128::from_be_bytes(bits)
}

/// Which log a machine runs, as the host minted it.
#[derive(Clone, Copy)]
enum Log<'a> {
    Cluster,
    Tenant(&'a ScopeHandle<TenantScope>),
}

impl Log<'_> {
    fn name(self) -> String {
        match self {
            Self::Cluster => String::from(CLUSTER_LOG),
            Self::Tenant(handle) => handle.platform_log_name(),
        }
    }

    const fn takes(self, action: PlatformAction) -> bool {
        match action {
            PlatformAction::RecordPlatformIssuer
            | PlatformAction::ReadPlatformIssuer
            | PlatformAction::JoinNode
            | PlatformAction::ReadNode
            | PlatformAction::CreateTenant
            | PlatformAction::ReadTenants
            | PlatformAction::ClaimPair
            | PlatformAction::ResolveIssuer => matches!(self, Self::Cluster),
            PlatformAction::BindIssuer
            | PlatformAction::RotateKeys
            | PlatformAction::SetAgentKinds
            | PlatformAction::SetCap
            | PlatformAction::ReadBinding
            | PlatformAction::RecordIdentity
            | PlatformAction::ReadIdentity
            | PlatformAction::RevokeIdentity
            | PlatformAction::ReadVaultEntry
            | PlatformAction::WriteVaultKey
            | PlatformAction::DeleteVaultKey
            | PlatformAction::CreateApp
            | PlatformAction::RenameApp
            | PlatformAction::DeleteApp
            | PlatformAction::ReadApp
            | PlatformAction::ReadApps
            | PlatformAction::ReadAppToChange
            | PlatformAction::ReadAppNamed
            | PlatformAction::RecordImport
            | PlatformAction::DeleteTenant
            | PlatformAction::EraseUser
            | PlatformAction::ReadStanding => matches!(self, Self::Tenant(_)),
            PlatformAction::ReadCommit => true,
            PlatformAction::RecordVaultEntry => false,
        }
    }
}

/// A log's rows, folded: everything a decision on this log reads.
#[derive(Debug, Default)]
struct Facts {
    next_position: u64,
    last_time: Option<Time>,
    /// The last of each fact its commits wrote, with the principal of the commit that wrote it: who bound an issuer,
    /// made or renamed an app or set its agent kinds, kept so who did it outlives the commit a checkpoint takes out.
    /// Nothing reads who yet.
    records: BTreeMap<(Name, OpaqueId), (Fields, Principal)>,
    /// The vault's keys sealed here, each whole, so a name in one app or for one user says nothing of another's, and
    /// each at its version: the position of the commit that last sealed it, with that commit's principal, which nothing
    /// reads yet either.
    vault: BTreeMap<VaultKey, (u64, Principal)>,
    /// The keys each app's create move made, by the app's id.
    app_keys: BTreeMap<OpaqueId, Vec<KeyId>>,
    /// The first commit under each key folded since the latest checkpoint, which a later write under that key is held to
    /// inside the window (S-COMMIT-03), as every actor's log holds its keys (`dedup::DedupEntry::answers_at`). A
    /// release that keeps checkpoints moves them to their dedup buckets at each, where a key's lookup finds the rest
    /// (`commit::FactsReceipt`).
    receipts: BTreeMap<CommitKey, Receipt>,
    /// The rows a read of one commit answers with, as the log stores them, by position: each commit's since the latest
    /// checkpoint, and that checkpoint's own. A receipt keeps the row of a commit taken out that changed something
    /// outside every actor, so what a repeat carries out it can still read.
    rows: BTreeMap<u64, Vec<u8>>,
    /// A delete-tenant committed here.
    gone: bool,
    /// Whether this fold started at a checkpoint the log holds, which only a release that keeps checkpoints writes. A
    /// key is held to its first commit for the window only then (`Facts::holds_to`).
    windowed: bool,
}

/// The form a platform log's checkpoint row is written in: its first byte, a tag and no limit. This release reads one
/// and writes none.
const fn facts_checkpoint_form() -> u8 {
    b'\x01'
}

/// What a repeat under a commit's key is told, kept as a record actor's dedup entry is (`dedup::DedupEntry`), so the
/// log can take the commit out at a checkpoint and still answer it inside the window: the reply its first got, the
/// chain head at its commit, and its row if it changed something outside every actor, which a node reads again to
/// carry that out (`temper_api::shell::carried_out`). A node reads every commit it is told of so, a repeat's and one a
/// later commit's checkpoint took out included: one whose receipt kept no row is read as changing nothing there.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Receipt {
    position: u64,
    time: Time,
    fingerprint: Vec<u8>,
    head: Vec<u8>,
    read: Vec<LogPosition>,
    made: Fields,
    row: Option<Vec<u8>>,
}

impl Receipt {
    fn of(action: PlatformAction, commit: &CommitRecord, row: &[u8]) -> Result<Self, MachineError> {
        Ok(Self {
            position: commit.position,
            time: commit.commit_time.clone(),
            fingerprint: DedupEntry::of(commit)?.fingerprint,
            head: chain_head(&commit.previous_hash, row),
            read: commit.platform_positions.clone(),
            made: made_by(action, commit),
            row: (!commit.outside_changes()?.is_empty()).then(|| row.to_vec()),
        })
    }

    /// Whether a repeat at this time still gets this receipt: its commit is inside the window then.
    fn answers_at(&self, now: &Time) -> Result<bool, MachineError> {
        Ok(self.time >= window_opens(now)?)
    }
}

impl FactsReceipt for Receipt {
    fn bucket_form() -> u8 {
        b'\x02'
    }

    /// Reads a receipt as a release that keeps checkpoints writes it into its key's bucket row: the key, position,
    /// time, fingerprint, head, the positions its decision read, what it made, and its row if it kept one.
    fn read(reader: &mut Reader<'_>) -> Result<(CommitKey, Self), MachineError> {
        let key = CommitKey::read(reader)?;
        let receipt = Self {
            position: reader.number()?,
            time: reader.read()?,
            fingerprint: reader.bytes()?,
            head: reader.bytes()?,
            read: LogPosition::read(reader)?,
            made: read_fields(reader)?,
            row: reader.optional(Reader::bytes)?,
        };
        Ok((key, receipt))
    }
}

impl Facts {
    /// The log in this transaction: from its latest checkpoint, if it holds one, and every row after, in order. A row
    /// that does not read stops it, and nothing is said from the rows before it.
    fn fold(txn: &mut impl Txn) -> Result<Self, MachineError> {
        let mut facts = Self::from_latest_checkpoint(txn)?;
        facts.fold_rows(
            commit_rows_from(facts.next_position, txn)?
                .into_iter()
                .map(|(_, row)| row),
        )?;
        Ok(facts)
    }

    /// The log as this transaction sees it, from what an earlier request of this holder folded when the last row it
    /// folded is still the log's row there, so a request folds only the rows committed since and not the log's whole
    /// history (on 4 December a node's tenant log held 3,900 commits, folded again for every request). A log only
    /// grows past its checkpoint, and each row carries the chain's head, so that row being the same says every row
    /// before it is. Anything else, or nothing kept, folds the log from its latest checkpoint.
    fn folded_on(kept: Option<Self>, txn: &mut impl Txn) -> Result<Self, MachineError> {
        let mut facts = match kept {
            Some(kept) if kept.ends_the_log_of(txn)? => kept,
            _ => Self::from_latest_checkpoint(txn)?,
        };
        facts.fold_rows(
            commit_rows_from(facts.next_position, txn)?
                .into_iter()
                .map(|(_, row)| row),
        )?;
        Ok(facts)
    }

    /// What the log's latest checkpoint holds, and the row of the commit it was kept at, which the log keeps; or
    /// nothing, for a log that holds no checkpoint, whose fold starts at its first row.
    fn from_latest_checkpoint(txn: &mut impl Txn) -> Result<Self, MachineError> {
        let Some(row) = latest_checkpoint(txn)? else {
            return Ok(Self::default());
        };
        let mut facts = Self::from_checkpoint(&row)?;
        let at = facts.next_position.saturating_sub(1);
        // A checkpoint is stored with its commit, and only a later checkpoint takes that commit out.
        let commit = commit_row_at(at, txn)?
            .ok_or_else(|| MachineError(format!("the checkpoint at {at} is in a log that holds no commit there")))?;
        facts.rows.insert(at, commit);
        Ok(facts)
    }

    /// Reads a platform log's checkpoint row as a release that keeps checkpoints writes it at a commit: its form, the
    /// position after that commit, the time of the last commit, whether the tenant is gone, every fact with the
    /// principal of the commit that last wrote it, every vault key at its version with its sealer, and each app's keys.
    /// Its receipts are in their dedup buckets.
    fn from_checkpoint(row: &[u8]) -> Result<Self, MachineError> {
        let reading = "a platform log's checkpoint";
        let mut reader = Reader::over(row);
        reader.kind(facts_checkpoint_form(), reading)?;
        let next_position = reader.number()?;
        if next_position == 0 {
            return Err(InputError::Malformed { reading }.into());
        }
        let mut facts = Self {
            next_position,
            last_time: reader.optional(Reader::read)?,
            gone: reader.present()?,
            windowed: true,
            ..Self::default()
        };
        for _ in 0..reader.number()? {
            let kind = reader.name()?;
            let id = reader.id()?;
            let fields = read_fields(&mut reader)?;
            facts.records.insert((kind, id), (fields, reader.read()?));
        }
        for _ in 0..reader.number()? {
            let key = VaultKey::parse(&reader.text()?, KeyId::parse)?;
            facts.vault.insert(key, (reader.number()?, reader.read()?));
        }
        for _ in 0..reader.number()? {
            let app = reader.id()?;
            let keys = reader.many(|reader| KeyId::parse(&reader.text()?))?;
            facts.app_keys.insert(app, keys);
        }
        reader.finished()?;
        Ok(facts)
    }

    /// The first commit under this key, as the receipts since the latest checkpoint keep it, or else its dedup bucket's
    /// row in this transaction, under `caps`, the profile its node runs under, which its buckets were written under.
    fn receipt(&self, key: &CommitKey, caps: Caps, txn: &mut impl Txn) -> Result<Option<Receipt>, MachineError> {
        match self.receipts.get(key) {
            Some(first) => Ok(Some(first.clone())),
            None => facts_bucket_receipt(key, caps, txn),
        }
    }

    /// Whether a write under a key at `now` is still held to this first commit under it. On a log that holds a
    /// checkpoint, only inside the window (S-COMMIT-03): a release that keeps checkpoints takes commits out and keeps
    /// their receipts in dedup buckets for the window alone. On a log that holds none, at any age, as the releases
    /// before this one answer: they keep no window on this log, and callers re-send a fixed key after weeks and take
    /// only its first answer (a repeated ClaimPair decided again is refused PairClaimed; kernel a Forum post).
    fn holds_to(&self, first: &Receipt, now: &Time) -> Result<bool, MachineError> {
        Ok(!self.windowed || first.answers_at(now)?)
    }

    /// Whether the last row this folded is the log's row at its position in this transaction.
    fn ends_the_log_of(&self, txn: &mut impl Txn) -> Result<bool, MachineError> {
        let Some(last) = self.next_position.checked_sub(1) else {
            return Ok(true);
        };
        let Some(row) = self.rows.get(&last) else {
            return Ok(false);
        };
        Ok(txn.get(&log_key(last))?.as_ref() == Some(row))
    }

    fn fold_rows(&mut self, rows: impl IntoIterator<Item = Vec<u8>>) -> Result<(), MachineError> {
        let facts = self;
        for row in rows {
            let commit = CommitRecord::from_row(&row)?;
            facts.next_position = commit
                .position
                .checked_add(1)
                .ok_or_else(|| MachineError(format!("the log is full at {}", commit.position)))?;
            // p1 recovery, 27 Nov 2026: a deploy-only release with outside-world's IR 20 wrote one
            // `record_node_issuer` commit on a production node before it was rolled back. That move records a node's app
            // issuer, a fact this release does not have; its position is kept and nothing of it is read.
            if commit.action.as_str() == "record_node_issuer" {
                facts.last_time = Some(commit.commit_time.clone());
                facts.rows.insert(commit.position, row);
                continue;
            }
            let action = PlatformAction::from_word(commit.action.as_str())
                .ok_or_else(|| MachineError(format!("the commit at {} is no platform move", commit.position)))?;
            facts.gone |= action == PlatformAction::DeleteTenant;
            let mut made = Vec::new();
            for journaled in commit.outside_changes()? {
                if let OutsideChange::VaultSealed { key } = journaled.change() {
                    facts
                        .vault
                        .insert(key.clone(), (journaled.position(), commit.principal.clone()));
                }
                if let OutsideChange::VaultRemoved { key } = journaled.change() {
                    facts.vault.remove(key);
                }
                if let OutsideChange::KeyMade { key } = journaled.change() {
                    made.push(key.clone());
                }
            }
            for one in &commit.written {
                facts.records.insert(
                    (one.record.clone(), one.id.clone()),
                    (one.fields.clone(), commit.principal.clone()),
                );
            }
            if action == PlatformAction::CreateApp
                && let Some(app) = commit.written.first()
            {
                facts.app_keys.insert(app.id.clone(), made);
            }
            facts.last_time = Some(commit.commit_time.clone());
            // A key's first commit answers it while it is inside the window; a later commit under it is one made once
            // the first no longer did, and answers it from then.
            let answers = match facts.receipts.get(&commit.key) {
                Some(first) => facts.holds_to(first, &commit.commit_time)?,
                None => false,
            };
            if !answers {
                let receipt = Receipt::of(action, &commit, &row)?;
                facts.receipts.insert(commit.key.clone(), receipt);
            }
            facts.rows.insert(commit.position, row);
        }
        Ok(())
    }

    fn fact(&self, kind: &str, id: &OpaqueId) -> Option<&Fields> {
        self.records
            .get(&(Name::parse(kind).ok()?, id.clone()))
            .map(|(fields, _)| fields)
    }

    fn binding(&self, pair: &IssuerAudience) -> Option<&Fields> {
        self.fact(fact::BINDING, &pair_id(&pair.issuer, &pair.audience).ok()?)
    }

    /// Every fact of this kind, each with its id.
    fn all_of(&self, kind: &str) -> impl Iterator<Item = (&OpaqueId, &Fields)> {
        let kind = Name::parse(kind).ok();
        self.records
            .iter()
            .filter(move |((of_kind, _), _)| Some(of_kind) == kind.as_ref())
            .map(|((_, id), (fields, _))| (id, fields))
    }

    /// The position of the last commit, which is what a decision here read.
    fn read_by_a_decision(&self, log: Log<'_>) -> Vec<LogPosition> {
        self.next_position
            .checked_sub(1)
            .map(|position| LogPosition {
                log: log.name(),
                position,
            })
            .into_iter()
            .collect()
    }
}

/// Who a request's caller is here, by the bindings of this log: the verified principal, under the marks of the
/// binding it was verified against (S-AUTH-02).
#[derive(Clone, Copy)]
enum Standing<'a> {
    Platform,
    /// A person, under a binding that signs people in.
    Person(&'a OpaqueId),
    /// An agent for this person, under a binding that manages apps.
    AgentFor(&'a OpaqueId),
    /// Anyone else, which no table's row names.
    Other,
}

impl<'a> Standing<'a> {
    fn of(request: &'a PlatformRequest, facts: &Facts) -> Self {
        let under = request.verified_under.as_ref().and_then(|pair| facts.binding(pair));
        Self::under(&request.principal, request.verified_under.is_some(), under)
    }

    /// Who this principal is here, verified under a pair (`verified`) whose binding this log holds as `under`, or under
    /// none: the one rule a platform request and a move's cause are both read by (S-AUTH-02, [`cause_standing`]).
    fn under(principal: &'a Principal, verified: bool, under: Option<&Fields>) -> Self {
        let marked = |word| under.is_some_and(|binding| is_set(binding, word));
        // A pair bound to one app is good for that app, and can't make or change an app (S-AUTH-02).
        if under.is_some_and(|binding| field_in(binding, field::APP).is_some()) {
            return Self::Other;
        }
        match (principal.kind(), principal.acting_for()) {
            (CallerKind::Platform, None) if !verified => Self::Platform,
            (CallerKind::Person, None) if marked(field::SIGNS_PEOPLE_IN) => Self::Person(principal.id()),
            (CallerKind::AgentForPerson, Some(person)) if marked(field::MANAGES_APPS) => Self::AgentFor(person),
            (
                CallerKind::Person
                | CallerKind::AgentForPerson
                | CallerKind::App
                | CallerKind::Platform
                | CallerKind::Anonymous
                | CallerKind::Hook,
                _,
            ) => Self::Other,
        }
    }

    /// Whether this caller may change an app itself: the one rule a move's cause is kept by ([`cause_standing`]).
    const fn cause_standing(self) -> CauseStanding {
        match self {
            Self::Platform | Self::Person(_) | Self::AgentFor(_) => CauseStanding::MayChangeApps,
            Self::Other => CauseStanding::MayNot,
        }
    }

    /// The person behind this caller, who owns what this caller makes.
    const fn person(self) -> Option<&'a OpaqueId> {
        match self {
            Self::Person(person) | Self::AgentFor(person) => Some(person),
            Self::Platform | Self::Other => None,
        }
    }
}

/// Whether this principal, verified under a pair (`verified`) whose binding is `under`, or under none, may change an
/// app itself: the platform's own caller, a person under a binding that signs people in, or an agent under one that
/// manages apps, never under a pair bound to one app (S-AUTH-02). A direct change of a grant asks exactly this of the
/// tenant's log (`ReadAppToChange`), and a move's commit keeps it, so a grant its follow-on gives or takes is decided as
/// its cause's own direct change would be (S-POLICY-09). A caller hired for only some roles (`only_roles`, S-AUTH-08)
/// changes no app, directly or through what its moves set going, so it may not, whatever its binding's marks: the same
/// rule the API's authorizer applies to its direct changes, decided here for its follow-ons.
pub(crate) fn cause_standing(
    principal: &Principal,
    verified: bool,
    under: Option<&Fields>,
    only_roles: Option<&[Name]>,
) -> CauseStanding {
    if only_roles.is_some() {
        return CauseStanding::MayNot;
    }
    Standing::under(principal, verified, under).cause_standing()
}

/// Who may ask what of a platform log, the one closed table (S-LOG-11, S-TENANT-09). A row may leave more to its
/// move: whether this is the person being erased. An app's rename and delete, and a vault write, come from the
/// platform alone: a person's is decided first by the app's control actor (S-POLICY-09, C1), whose position the
/// platform carries here, and the operator's control plane writes keys as the platform (S-DOOR-03).
const fn may_ask(action: PlatformAction, who: Standing<'_>) -> bool {
    let platform = matches!(who, Standing::Platform);
    let person = matches!(who, Standing::Person(_));
    let agent = matches!(who, Standing::AgentFor(_));
    match action {
        PlatformAction::RecordPlatformIssuer
        | PlatformAction::ReadPlatformIssuer
        | PlatformAction::JoinNode
        | PlatformAction::ReadNode
        | PlatformAction::CreateTenant
        | PlatformAction::ClaimPair
        | PlatformAction::BindIssuer
        | PlatformAction::RotateKeys
        | PlatformAction::SetAgentKinds
        | PlatformAction::SetCap
        | PlatformAction::ReadBinding
        | PlatformAction::RecordIdentity
        | PlatformAction::ReadIdentity
        | PlatformAction::RevokeIdentity
        | PlatformAction::ReadVaultEntry
        | PlatformAction::ReadApp
        | PlatformAction::ReadAppNamed
        | PlatformAction::ReadTenants
        | PlatformAction::ReadApps
        | PlatformAction::RecordImport
        | PlatformAction::DeleteTenant
        | PlatformAction::ResolveIssuer
        | PlatformAction::ReadStanding
        | PlatformAction::ReadCommit
        | PlatformAction::RenameApp
        | PlatformAction::DeleteApp
        | PlatformAction::WriteVaultKey
        | PlatformAction::DeleteVaultKey => platform,
        PlatformAction::CreateApp | PlatformAction::ReadAppToChange => person || agent,
        PlatformAction::EraseUser => platform || person,
        PlatformAction::RecordVaultEntry => false,
    }
}

/// The values of exactly these inputs, and nothing but these, since no move takes what it does not name
/// (S-IR-06): no caller names an id or an owner this way.
fn taken<'a, const N: usize>(
    request: &'a PlatformRequest,
    words: [&str; N],
) -> Result<[&'a Value; N], PlatformRefusal> {
    let holds_nothing_else = request.input.len() == N;
    let values: Option<Vec<&Value>> = words
        .iter()
        .map(|word| {
            let found = request.input.iter().find(|(key, _)| key == word);
            found.map(|(_, value)| value)
        })
        .collect();
    match values.map(<[&Value; N]>::try_from) {
        Some(Ok(values)) if holds_nothing_else => Ok(values),
        Some(_) | None => Err(bad_input("this move takes other inputs")),
    }
}

/// As [`taken`], for a move that may also take these: each comes at most once, and what it leaves out it leaves
/// off, so nothing it does not name goes in that way either.
fn taken_and_maybe<'a, const N: usize, const M: usize>(
    request: &'a PlatformRequest,
    words: [&str; N],
    maybe: [&str; M],
) -> Result<([&'a Value; N], [Option<&'a Value>; M]), PlatformRefusal> {
    let refused = || bad_input("this move takes other inputs");
    let mut seen = BTreeSet::new();
    let known = |key: &str| words.iter().chain(maybe.iter()).any(|word| *word == key);
    if !request
        .input
        .iter()
        .all(|(key, _)| known(key) && seen.insert(key.as_str()))
    {
        return Err(refused());
    }
    let find = |word: &str| {
        let found = request.input.iter().find(|(key, _)| key == word);
        found.map(|(_, value)| value)
    };
    let values: Vec<&Value> = words
        .iter()
        .map(|word| find(word))
        .collect::<Option<_>>()
        .ok_or_else(refused)?;
    let values = <[&Value; N]>::try_from(values).map_err(|_| refused())?;
    Ok((values, maybe.map(find)))
}

/// Text with something in it.
fn some_text(value: &Value) -> Result<&str, PlatformRefusal> {
    if let Value::Text(text) = value
        && !text.trim().is_empty()
    {
        Ok(text.as_str())
    } else {
        Err(bad_input("this input must be text with something in it"))
    }
}

pub(crate) fn a_user(value: &Value) -> Result<&OpaqueId, PlatformRefusal> {
    if let Value::User(user) = value {
        Ok(user)
    } else {
        Err(bad_input("this input must be a user"))
    }
}

/// A mark's value: off unless set (S-AUTH-02).
fn a_mark(value: Option<&Value>) -> Result<bool, PlatformRefusal> {
    match value {
        None => Ok(false),
        Some(Value::Bool(set)) => Ok(*set),
        Some(_) => Err(bad_input("a binding's marks are each yes or no")),
    }
}

/// Whether this value is a list of the agent types apps read: each a name, which is all a binding's list can hold
/// (S-AUTH-08).
pub fn is_a_kind_list(value: &Value) -> bool {
    let is_a_name = |kind: &Value| matches!(kind, Value::Text(text) if Name::parse(text).is_ok());
    matches!(value, Value::List(kinds) if kinds.iter().all(is_a_name))
}

pub(crate) fn a_position(value: &Value) -> Result<u64, PlatformRefusal> {
    let refused = || bad_input("this input must be a log's position");
    let Value::Int(number) = value else {
        return Err(refused());
    };
    if number.is_negative() || number.magnitude().len() > size_of::<u64>() {
        return Err(refused());
    }
    let shifted = |total: u64, byte: &u8| total.wrapping_shl(u8::BITS) | u64::from(*byte);
    Ok(number.magnitude().iter().fold(0, shifted))
}

/// A read of a log that only the platform may make, as a node asks it.
fn platform_ask(action: PlatformAction, input: Vec<(String, Value)>) -> Result<Vec<u8>, MachineError> {
    let platform = OpaqueId::parse("platform").map_err(|_| MachineError(String::from("the platform's own id")))?;
    PlatformRequest {
        key: 0,
        action,
        input,
        principal: Principal::verified(CallerKind::Platform, platform, None),
        verified_under: None,
    }
    .to_bytes()
}

/// What a node asks a log it just heard a move's commit from, to carry out what that commit changed outside every
/// actor: the commit at this position, and the key it was asked under if the ask names it, by which a log that took
/// the commit out at a checkpoint still finds it. A log of the release before this one refuses a key as an input it
/// does not take (`PlatformRefusal::BadInput`), and is asked by position alone. Only the platform may read it.
pub fn commit_ask(position: u64, key: Option<u64>) -> Result<Vec<u8>, MachineError> {
    let mut input = alloc::vec![(String::from(field::POSITION), position_value(position))];
    input.extend(key.map(|key| (String::from(field::KEY), position_value(key))));
    platform_ask(PlatformAction::ReadCommit, input)
}

/// What the answer to [`commit_ask`] says that commit changed outside every actor.
pub fn changes_in_commit(reply: &[u8]) -> Option<Vec<Journaled>> {
    let PlatformReply::Found { fact, .. } = PlatformReply::from_bytes(reply).ok()? else {
        return None;
    };
    if let Some(Value::List(changes)) = field_in(&fact, field::OUTSIDE)
        && changes.is_empty()
    {
        return Some(Vec::new());
    }
    let Some(Value::Text(row)) = field_in(&fact, field::COMMIT) else {
        return None;
    };
    CommitRecord::from_row(&bytes_of_hex(row.as_str())?)
        .ok()?
        .outside_changes()
        .ok()
}

/// What a node asks an app's tenant's log for the version of the app's own vault key under this handle, which a call
/// names to go out with (S-DOOR-03, S-DOOR-10, decision 173): only the platform may read it, and it names no user, so it
/// finds only a key scoped to the app.
pub fn vault_entry_ask(app: AppId, handle: &Name) -> Result<Vec<u8>, MachineError> {
    let handle = (String::from(field::HANDLE), Value::Text(handle.as_str().into()));
    let input = alloc::vec![(String::from(field::APP), app_value(app)), handle];
    platform_ask(PlatformAction::ReadVaultEntry, input)
}

/// What the answer to [`vault_entry_ask`] says: the version the key's value was sealed at, or that the log holds no value
/// under it, which a refusal of any kind says. `None` is an answer that says neither.
pub fn vault_entry_version(reply: &[u8]) -> Option<Option<u64>> {
    match PlatformReply::from_bytes(reply).ok()? {
        PlatformReply::Found { fact, .. } => a_position(field_in(&fact, field::VERSION)?).ok().map(Some),
        PlatformReply::Refused { .. } => Some(None),
        PlatformReply::Applied { .. } => None,
    }
}

/// A log's position as a fact holds it.
fn position_value(position: u64) -> Value {
    Value::Int(Int::from_i128(i128::from(position)))
}

/// What one decision on this log comes to.
enum Decided {
    /// A move, one commit, with what else its decision read and what it made.
    Moved {
        writes: Vec<Fact>,
        also_read: Option<LogPosition>,
        made: Fields,
    },
    Found(Fields),
}

impl Decided {
    const fn moved(writes: Vec<Fact>) -> Self {
        Self::Moved {
            writes,
            also_read: None,
            made: Fields::new(),
        }
    }
}

/// The receipt under the key a read of one commit names, if this request is one and its key has one in this
/// transaction: how a commit a checkpoint took out is found ([`commit_ask`]).
fn receipt_named(
    request: &PlatformRequest,
    (facts, caps): (&Facts, Caps),
    txn: &mut impl Txn,
) -> Result<Option<Receipt>, MachineError> {
    if request.action != PlatformAction::ReadCommit {
        return Ok(None);
    }
    let named = request.input.iter().find(|(word, _)| word == field::KEY);
    let key = named.and_then(|(_, key)| a_position(key).ok());
    let Some(key) = key.and_then(|key| CallerKey::parse(&format!("{key}"))) else {
        return Ok(None);
    };
    facts.receipt(&CommitKey::of_caller(&key), caps, txn)
}

/// One request on one log, with what a move's decision reads.
struct Asked<'a> {
    request: &'a PlatformRequest,
    log: Log<'a>,
    facts: &'a Facts,
    who: Standing<'a>,
    epoch: u64,
    /// The receipt under the key a read of one commit names, which finds a commit a checkpoint took out: none for
    /// any other request (`receipt_named`).
    named: Option<Receipt>,
}

impl Asked<'_> {
    /// This log's handle, for a move only a tenant's log takes.
    fn tenant_handle(&self) -> Result<&ScopeHandle<TenantScope>, PlatformRefusal> {
        match self.log {
            Log::Tenant(handle) => Ok(handle),
            Log::Cluster => Err(PlatformRefusal::NotAllowed),
        }
    }

    /// The app this input names, and that it is one this log made and has not retired.
    fn live_app(&self, value: &Value) -> Result<(OpaqueId, &Fields), PlatformRefusal> {
        let id = app_in(value).ok_or_else(|| bad_input("this input must be an app's id"))?;
        let id = opaque_id_of(&id.as_value_text())?;
        let fields = self.facts.fact(fact::APP, &id).ok_or(PlatformRefusal::NoSuch)?;
        if is_set(fields, field::RETIRED) {
            return Err(PlatformRefusal::Gone);
        }
        Ok((id, fields))
    }

    /// Whether this owner has, or once had, an app by this name: a retired one's stays taken for that owner alone.
    fn name_is_taken(&self, owner: &Value, readable: &Value) -> bool {
        self.facts.all_of(fact::APP).any(|(_, app)| {
            field_in(app, field::INSTALLING_OWNER) == Some(owner)
                && field_in(app, field::READABLE_NAME) == Some(readable)
        })
    }

    fn record_platform_issuer(&self) -> Result<Decided, PlatformRefusal> {
        let [issuer, keys] = taken(self.request, [field::ISSUER, field::KEYS])?;
        let issuer = IssuerUrl::of(issuer)?;
        let keys = KeySet::of(keys)?;
        let id = opaque_id_of(fact::PLATFORM_ISSUER)?;
        if self.facts.fact(fact::PLATFORM_ISSUER, &id).is_some() {
            return Err(PlatformRefusal::AlreadyRecorded);
        }
        Ok(Decided::moved(vec![Fact::PlatformIssuer { issuer, keys }]))
    }

    fn read_platform_issuer(&self) -> Result<Decided, PlatformRefusal> {
        taken(self.request, [])?;
        let id = opaque_id_of(fact::PLATFORM_ISSUER)?;
        let found = self.facts.fact(fact::PLATFORM_ISSUER, &id);
        Ok(Decided::Found(found.ok_or(PlatformRefusal::NoSuch)?.clone()))
    }

    fn join_node(&self) -> Result<Decided, PlatformRefusal> {
        let [node, certificate] = taken(self.request, [field::NODE, field::CERTIFICATE])?;
        let id = opaque_id_of(some_text(node)?)?;
        let certificate = NodeCertificate::of(certificate)?;
        if self.facts.fact(fact::NODE, &id).is_some() {
            return Err(PlatformRefusal::AlreadyRecorded);
        }
        Ok(Decided::moved(vec![Fact::Node { node: id, certificate }]))
    }

    fn read_node(&self) -> Result<Decided, PlatformRefusal> {
        let [node] = taken(self.request, [field::NODE])?;
        let id = opaque_id_of(some_text(node)?)?;
        let found = self.facts.fact(fact::NODE, &id);
        Ok(Decided::Found(found.ok_or(PlatformRefusal::NoSuch)?.clone()))
    }

    /// Draws a tenant's id, in the cluster's log, and names its log and makes its keys from that id alone.
    fn create_tenant(&self) -> Result<Decided, PlatformRefusal> {
        taken(self.request, [])?;
        let drawn = drawn_bits(fact::TENANT, &self.log.name(), self.facts.next_position, self.epoch);
        let tenant = TenantId::new(drawn);
        let handle = mint_drawn_tenant(tenant);
        let made = fields_of([
            (field::TENANT, tenant_value(tenant)),
            (field::LOG, Value::Text(handle.platform_log_name().into())),
        ])?;
        let writes = vec![
            Fact::Tenant {
                tenant,
                log: opaque_id_of(&handle.platform_log_name())?,
            },
            Fact::Change(OutsideChange::KeyMade {
                key: KeyId::of_tenant(&handle, TenantKey::Data),
            }),
            Fact::Change(OutsideChange::KeyMade {
                key: KeyId::of_tenant(&handle, TenantKey::Identity),
            }),
        ];
        Ok(Decided::Moved {
            writes,
            also_read: None,
            made,
        })
    }

    /// Every tenant this log made: its id and its log, and nothing else of it.
    fn read_tenants(&self) -> Result<Decided, PlatformRefusal> {
        taken(self.request, [])?;
        let listed = self.facts.all_of(fact::TENANT).map(|(_, tenant)| {
            let shown = [field::TENANT, field::LOG].map(|word| (word, field_in(tenant, word).cloned()));
            listed_record(shown)
        });
        let tenants = Value::List(listed.collect::<Result<_, _>>()?);
        Ok(Decided::Found(fields_of([(field::TENANTS, tenants)])?))
    }

    /// Every app this log made and has not retired: its id, its readable name and what its actors are called.
    fn read_apps(&self) -> Result<Decided, PlatformRefusal> {
        taken(self.request, [])?;
        let live = self
            .facts
            .all_of(fact::APP)
            .filter(|(_, app)| !is_set(app, field::RETIRED));
        let listed = live.map(|(_, app)| {
            let shown =
                [field::APP, field::READABLE_NAME, field::ACTORS].map(|word| (word, field_in(app, word).cloned()));
            listed_record(shown)
        });
        let apps = Value::List(listed.collect::<Result<_, _>>()?);
        Ok(Decided::Found(fields_of([(field::APPS, apps)])?))
    }

    /// Claims a pair for a tenant this log made, in the one log every claim on a pair is in (S-AUTH-02).
    fn claim_pair(&self) -> Result<Decided, PlatformRefusal> {
        let [issuer, audience, tenant] = taken(self.request, [field::ISSUER, field::AUDIENCE, field::TENANT])?;
        let (issuer, audience) = (IssuerUrl::of(issuer)?, Audience::of(audience)?);
        let id = audience.pair_id_with(&issuer)?;
        let tenant_id = tenant_in(tenant).ok_or_else(|| bad_input("this input must be a tenant's id"))?;
        let known = opaque_id_of(&tenant_id.as_value_text())?;
        let claimant = self.facts.fact(fact::TENANT, &known).ok_or(PlatformRefusal::NoSuch)?;
        let log = field_in(claimant, field::LOG).ok_or(PlatformRefusal::NoSuch)?;
        if self.facts.fact(fact::CLAIM, &id).is_some() {
            return Err(PlatformRefusal::PairClaimed);
        }
        Ok(Decided::Moved {
            writes: vec![Fact::Claim {
                issuer,
                audience,
                tenant: tenant_id,
                log: line_in(log)?,
            }],
            also_read: None,
            made: fields_of([(field::LOG, log.clone())])?,
        })
    }

    /// Whose a pair is: the tenant that claimed it, with that tenant's log, or else, if its issuer is the
    /// platform's, the platform's own keys. A credential of a tenant's pair yields only that tenant's callers
    /// whoever else its issuer is (S-AUTH-08), so a claim comes first.
    fn resolve_issuer(&self) -> Result<Decided, PlatformRefusal> {
        let [issuer, audience] = taken(self.request, [field::ISSUER, field::AUDIENCE])?;
        let id = pair_id(some_text(issuer)?, some_text(audience)?)?;
        if let Some(claim) = self.facts.fact(fact::CLAIM, &id) {
            let known = field_in(claim, field::TENANT).and_then(tenant_in);
            let known = known.map(|tenant| opaque_id_of(&tenant.as_value_text())).transpose()?;
            let tenant = known.and_then(|known| self.facts.fact(fact::TENANT, &known));
            return Ok(Decided::Found(tenant.ok_or(PlatformRefusal::NoSuch)?.clone()));
        }
        let id = OpaqueId::new(String::from(fact::PLATFORM_ISSUER));
        match self.facts.fact(fact::PLATFORM_ISSUER, &id) {
            Some(platform) if field_in(platform, field::ISSUER) == Some(issuer) => Ok(Decided::Found(platform.clone())),
            Some(_) | None => Err(PlatformRefusal::NoSuch),
        }
    }

    /// Binds a pair, under the claim it names, with both marks off unless it sets them.
    fn bind_issuer(&self) -> Result<Decided, PlatformRefusal> {
        let ([issuer, audience, keys, claim], [signs, manages, kinds, app]) = taken_and_maybe(
            self.request,
            [field::ISSUER, field::AUDIENCE, field::KEYS, field::CLAIM_POSITION],
            [
                field::SIGNS_PEOPLE_IN,
                field::MANAGES_APPS,
                field::AGENT_KINDS,
                field::APP,
            ],
        )?;
        let (issuer, audience) = (IssuerUrl::of(issuer)?, Audience::of(audience)?);
        let id = audience.pair_id_with(&issuer)?;
        let keys = KeySet::of(keys)?;
        let claim = a_position(claim)?;
        if self.facts.fact(fact::BINDING, &id).is_some() {
            return Err(PlatformRefusal::AlreadyRecorded);
        }
        let (signs_people_in, manages_apps) = (a_mark(signs)?, a_mark(manages)?);
        let agent_kinds = kinds.map(AgentKinds::of).transpose()?;
        let bound_to = |app: &Value| {
            self.live_app(app)?;
            app_in(app).ok_or_else(|| bad_input("this input must be an app's id"))
        };
        let binding = Binding {
            issuer,
            audience,
            keys,
            signs_people_in,
            manages_apps,
            agent_kinds,
            cap_required: false,
            claimable_roles: None,
            app: app.map(bound_to).transpose()?,
        };
        Ok(Decided::Moved {
            writes: vec![Fact::Binding(binding)],
            also_read: Some(LogPosition {
                log: String::from(CLUSTER_LOG),
                position: claim,
            }),
            made: Fields::new(),
        })
    }

    fn the_binding(&self, issuer: &Value, audience: &Value) -> Result<(OpaqueId, &Fields), PlatformRefusal> {
        let id = pair_id(some_text(issuer)?, some_text(audience)?)?;
        let fields = self.facts.fact(fact::BINDING, &id).ok_or(PlatformRefusal::NoSuch)?;
        Ok((id, fields))
    }

    /// The binding with its new keys, its marks as they were, so a read after this reads these keys however the
    /// log's holder changes: there is no other table for an old key to come back from (L2-103).
    fn rotate_keys(&self) -> Result<Decided, PlatformRefusal> {
        let [issuer, audience, keys] = taken(self.request, [field::ISSUER, field::AUDIENCE, field::KEYS])?;
        let (_, binding) = self.the_binding(issuer, audience)?;
        let keys = KeySet::of(keys)?;
        Ok(Decided::moved(vec![Fact::Binding(Binding {
            keys,
            ..Binding::held(binding)?
        })]))
    }

    /// The binding with the agent kinds named, the whole list, its keys, marks and app as they were: what an authenticator reads
    /// of an agent's kind from then on (S-AUTH-08).
    fn set_agent_kinds(&self) -> Result<Decided, PlatformRefusal> {
        let [issuer, audience, kinds] = taken(self.request, [field::ISSUER, field::AUDIENCE, field::AGENT_KINDS])?;
        let (_, binding) = self.the_binding(issuer, audience)?;
        let agent_kinds = AgentKinds::of(kinds)?;
        Ok(Decided::moved(vec![Fact::Binding(Binding {
            agent_kinds: Some(agent_kinds),
            ..Binding::held(binding)?
        })]))
    }

    /// The binding with its cap as named, whole: whether it requires one, and the roles a cap may claim, its keys, marks,
    /// kinds and app as they were. From then on every credential verified against a binding that requires a cap says
    /// one, of roles on its list, and one that says a cap under a binding that requires none is refused (S-AUTH-08).
    fn set_cap(&self) -> Result<Decided, PlatformRefusal> {
        let [issuer, audience, required, roles] = taken(
            self.request,
            [
                field::ISSUER,
                field::AUDIENCE,
                field::CAP_REQUIRED,
                field::CLAIMABLE_ROLES,
            ],
        )?;
        let (_, binding) = self.the_binding(issuer, audience)?;
        let (cap_required, claimable_roles) = (a_mark(Some(required))?, ClaimableRoles::of(roles)?);
        Ok(Decided::moved(vec![Fact::Binding(Binding {
            cap_required,
            claimable_roles: Some(claimable_roles),
            ..Binding::held(binding)?
        })]))
    }

    fn read_binding(&self) -> Result<Decided, PlatformRefusal> {
        let [issuer, audience] = taken(self.request, [field::ISSUER, field::AUDIENCE])?;
        let (_, binding) = self.the_binding(issuer, audience)?;
        Ok(Decided::Found(binding.clone()))
    }

    /// A person's identity record and user key, made with their first write (S-AUTH-01). Past the id and the
    /// issuer it holds their subject only as the authenticator sealed it, and where their count of erasures is kept.
    fn record_identity(&self) -> Result<Decided, PlatformRefusal> {
        let ([user, issuer], [sealed, first, generation]) = taken_and_maybe(
            self.request,
            [field::USER, field::ISSUER],
            [field::SEALED_SUBJECT, field::FIRST_ID, field::GENERATION],
        )?;
        let id = a_user(user)?.clone();
        let issuer = IssuerUrl::of(issuer)?;
        if self.facts.fact(fact::IDENTITY, &id).is_some() {
            return Err(PlatformRefusal::AlreadyRecorded);
        }
        let person = Person {
            user: id.clone(),
            issuer,
            sealed_subject: sealed.map(SealedSubject::of).transpose()?,
            first_id: first.map(a_user).transpose()?.cloned(),
            generation: generation.map(a_position).transpose()?,
            revoked: false,
        };
        let key = KeyId::of_user(self.tenant_handle()?, id);
        Ok(Decided::moved(vec![
            Fact::Person(person),
            Fact::Change(OutsideChange::KeyMade { key }),
        ]))
    }

    fn read_identity(&self) -> Result<Decided, PlatformRefusal> {
        let [user] = taken(self.request, [field::USER])?;
        let found = self.facts.fact(fact::IDENTITY, a_user(user)?);
        let fields = found.ok_or(PlatformRefusal::NoSuch)?;
        if is_set(fields, field::ERASED) {
            return Err(PlatformRefusal::Gone);
        }
        Ok(Decided::Found(fields.clone()))
    }

    /// A credential that yields this id is refused as revoked from here on (S-AUTH-02).
    fn revoke_identity(&self) -> Result<Decided, PlatformRefusal> {
        let [user] = taken(self.request, [field::USER])?;
        let id = a_user(user)?;
        let held = self.facts.fact(fact::IDENTITY, id).ok_or(PlatformRefusal::NoSuch)?;
        if is_set(held, field::ERASED) {
            return Err(PlatformRefusal::Gone);
        }
        Ok(Decided::moved(vec![Fact::Person(Person {
            revoked: true,
            ..Person::held(held)?
        })]))
    }

    /// What the authenticator reads of an id on the way to who a caller is: the count held under it, if it is a first id,
    /// whether it was erased or revoked, and whether its identity record is held, so the authenticator asks for one only
    /// when it isn't (S-AUTH-01). It holds no subject, and an id no one has written with reads as clean.
    fn read_standing(&self) -> Result<Decided, PlatformRefusal> {
        let [user] = taken(self.request, [field::USER])?;
        let id = a_user(user)?;
        let held = self.facts.fact(fact::IDENTITY, id);
        let holds = |word| held.is_some_and(|fields| is_set(fields, word));
        let count = self.facts.fact(fact::ERASURES, id);
        let count = count.and_then(|held| field_in(held, field::ERASURES)).cloned();
        Ok(Decided::Found(fields_of([
            (field::ERASURES, count.unwrap_or_else(|| Value::Int(Int::from_i128(0)))),
            (field::ERASED, Value::Bool(holds(field::ERASED))),
            (field::REVOKED, Value::Bool(holds(field::REVOKED))),
            (field::RECORDED, Value::Bool(held.is_some())),
        ])?))
    }

    /// The vault key these inputs name: a handle in a live app, scoped to one user of it if they name one (S-DOOR-03).
    /// Its scope comes from the data key the app's create move made from the app's own handle, so the id in the input
    /// finds that key and never becomes a scope.
    fn vault_key_named(&self, app: &Value, user: Option<&Value>, handle: &Value) -> Result<VaultKey, PlatformRefusal> {
        let user = user.map(a_user).transpose()?;
        let name = Name::parse(some_text(handle)?).map_err(|_| bad_input("a vault's handle is a declared name"))?;
        let (id, _) = self.live_app(app)?;
        let mut made = self.facts.app_keys.get(&id).into_iter().flatten();
        let key = made.find_map(|data_key| match user {
            Some(user) => VaultKey::of_user(data_key, user.clone(), name.clone()),
            None => VaultKey::of_app(data_key, name.clone()),
        });
        key.ok_or(PlatformRefusal::NoSuch)
    }

    /// The vault key a move that takes nothing else names, with the input's handle.
    fn vault_key(&self) -> Result<(VaultKey, &Value), PlatformRefusal> {
        let ([app, handle], [user]) = taken_and_maybe(self.request, [field::APP, field::HANDLE], [field::USER])?;
        Ok((self.vault_key_named(app, user, handle)?, handle))
    }

    /// It finds only what was sealed under this very key, with no fallback to another app's or another user's, or
    /// from a user's to the app's.
    fn read_vault_entry(&self) -> Result<Decided, PlatformRefusal> {
        let (key, handle) = self.vault_key()?;
        let Some((version, _)) = self.facts.vault.get(&key) else {
            return Err(PlatformRefusal::NoSuch);
        };
        Ok(Decided::Found(fields_of([
            (field::HANDLE, handle.clone()),
            (field::VERSION, position_value(*version)),
        ])?))
    }

    /// A write of a vault key by compare-and-set (S-DOOR-03): it commits [`OutsideChange::VaultSealed`] only if the
    /// key's version is what the input's [`field::EXPECTED`] says, and says the new version as [`field::VERSION`]. A
    /// key at another version is [`PlatformRefusal::StaleVersion`], and the input holds no value.
    fn write_vault_key(&self) -> Result<Decided, PlatformRefusal> {
        let ([app, handle, expected, decided_at], [user]) = taken_and_maybe(
            self.request,
            [field::APP, field::HANDLE, field::EXPECTED, field::DECIDED_AT],
            [field::USER],
        )?;
        a_position(decided_at)?;
        let expected = a_position(expected)?;
        let key = self.vault_key_named(app, user, handle)?;
        let current = self.facts.vault.get(&key).map_or(0, |(at, _)| *at);
        if current != expected {
            return Err(PlatformRefusal::StaleVersion { current });
        }
        Ok(Decided::Moved {
            writes: vec![Fact::Change(OutsideChange::VaultSealed { key })],
            also_read: None,
            made: fields_of([(field::VERSION, position_value(self.facts.next_position))])?,
        })
    }

    /// Removal of a vault key by compare-and-set (S-DOOR-03): commits [`OutsideChange::VaultRemoved`] only if the key
    /// is held at the version [`field::EXPECTED`] names, and says the removal commit's position as [`field::VERSION`].
    /// A missing key is [`PlatformRefusal::NoSuch`], and a key at another version is [`PlatformRefusal::StaleVersion`].
    fn delete_vault_key(&self) -> Result<Decided, PlatformRefusal> {
        let ([app, handle, expected, decided_at], [user]) = taken_and_maybe(
            self.request,
            [field::APP, field::HANDLE, field::EXPECTED, field::DECIDED_AT],
            [field::USER],
        )?;
        a_position(decided_at)?;
        let expected = a_position(expected)?;
        let key = self.vault_key_named(app, user, handle)?;
        let Some(&(current, _)) = self.facts.vault.get(&key) else {
            return Err(PlatformRefusal::NoSuch);
        };
        if current != expected {
            return Err(PlatformRefusal::StaleVersion { current });
        }
        Ok(Decided::Moved {
            writes: vec![Fact::Change(OutsideChange::VaultRemoved { key })],
            also_read: None,
            made: fields_of([(field::VERSION, position_value(self.facts.next_position))])?,
        })
    }

    /// One commit of this log, which holds what it changed outside every actor by name alone: its row as the log
    /// stores it, which is no encoding of this machine's own.
    fn read_commit(&self) -> Result<Decided, PlatformRefusal> {
        // The key is optional: a node of the release before this one asks by position alone, and takes nothing else.
        let ([position], [key]) = taken_and_maybe(self.request, [field::POSITION], [field::KEY])?;
        let position = a_position(position)?;
        key.map(a_position).transpose()?;
        // Taken out at a checkpoint, the commit is found by its receipt under the key the read names, which keeps its
        // row if it changed something outside every actor; one that kept none changed nothing there, which is all a
        // node reads it for, and is told so (`changes_in_commit`). Asked by position alone, a commit taken out is
        // NoSuch: its receipt is found by its key alone, so the asker learns nothing it can carry out, and its call ends
        // MayHaveRun rather than carried out (`temper_api::shell::carried_out`).
        let kept = self.named.as_ref().filter(|receipt| receipt.position == position);
        let row = match (self.facts.rows.get(&position), kept) {
            (Some(row), _) | (None, Some(Receipt { row: Some(row), .. })) => row,
            (None, Some(Receipt { row: None, .. })) => {
                return Ok(Decided::Found(fields_of([(field::OUTSIDE, Value::List(Vec::new()))])?));
            }
            (None, None) => return Err(PlatformRefusal::NoSuch),
        };
        Ok(Decided::Found(fields_of([(
            field::COMMIT,
            Value::Text(hex_of(row).into()),
        )])?))
    }

    /// Draws an app's id, before its first bundle, for the person behind this caller, who no input can name.
    fn create_app(&self) -> Result<Decided, PlatformRefusal> {
        let [readable] = taken(self.request, [field::READABLE_NAME])?;
        let name = ReadableName::of(readable)?;
        let person = self.who.person().ok_or(PlatformRefusal::NotAllowed)?;
        if self.name_is_taken(&Value::User(person.clone()), readable) {
            return Err(PlatformRefusal::NameTaken);
        }
        let tenant = self.tenant_handle()?;
        let drawn = drawn_bits(fact::APP, &self.log.name(), self.facts.next_position, self.epoch);
        let app = AppId::new(drawn);
        let key = KeyId::of_app(&mint_drawn_app(tenant, app));
        let actors = Value::Text(String::from(key.scope_prefix()).into());
        let registered = Registered {
            app,
            readable: name,
            owner: person.clone(),
            imported_by: BTreeSet::new(),
            actors: opaque_id_of(key.scope_prefix())?,
            retired: false,
        };
        let writes = vec![Fact::App(registered), Fact::Change(OutsideChange::KeyMade { key })];
        Ok(Decided::Moved {
            writes,
            also_read: None,
            made: fields_of([(field::APP, app_value(app)), (field::ACTORS, actors)])?,
        })
    }

    /// The app's control actor's move at this position decided the rename, which the platform carries here (C1).
    fn rename_app(&self) -> Result<Decided, PlatformRefusal> {
        let [value, readable, decided_at] = taken(self.request, [field::APP, field::READABLE_NAME, field::DECIDED_AT])?;
        a_position(decided_at)?;
        let name = ReadableName::of(readable)?;
        let (_, app) = self.live_app(value)?;
        let owner = field_in(app, field::INSTALLING_OWNER).ok_or(PlatformRefusal::NotAllowed)?;
        if self.name_is_taken(owner, readable) {
            return Err(PlatformRefusal::NameTaken);
        }
        Ok(Decided::moved(vec![Fact::App(Registered {
            readable: name,
            ..Registered::held(app)?
        })]))
    }

    /// One move that retires the app's id, and its name for the person who made it alone, and destroys what its create
    /// made. The app's control actor's move at this position decided it, which the platform carries here (C1).
    fn delete_app(&self) -> Result<Decided, PlatformRefusal> {
        let [value, decided_at] = taken(self.request, [field::APP, field::DECIDED_AT])?;
        a_position(decided_at)?;
        let (id, app) = self.live_app(value)?;
        let mut writes = Vec::new();
        for key in self.facts.app_keys.get(&id).into_iter().flatten() {
            writes.push(Fact::Change(OutsideChange::KeyDestroyed { key: key.clone() }));
        }
        writes.push(Fact::App(Registered {
            retired: true,
            ..Registered::held(app)?
        }));
        Ok(Decided::moved(writes))
    }

    fn read_app(&self) -> Result<Decided, PlatformRefusal> {
        let [value] = taken(self.request, [field::APP])?;
        let (_, app) = self.live_app(value)?;
        Ok(Decided::Found(app.clone()))
    }

    /// The app, if this caller may change an app at all: a person, or an agent under a binding that manages apps. Which
    /// of them may change this one is who owns it now, by its control actor's grants, which the route reads next and the
    /// control actor holds again (S-EVOLVE-01, S-POLICY-09).
    fn read_app_to_change(&self) -> Result<Decided, PlatformRefusal> {
        let [value] = taken(self.request, [field::APP])?;
        let (_, app) = self.live_app(value)?;
        if self.who.person().is_none() {
            return Err(PlatformRefusal::NotAllowed);
        }
        Ok(Decided::Found(app.clone()))
    }

    /// The app this owner has under this name now, if it is still live: a retired one's name reaches nothing, though it
    /// stays taken for its owner.
    fn read_app_named(&self) -> Result<Decided, PlatformRefusal> {
        let [owner, readable] = taken(self.request, [field::INSTALLING_OWNER, field::READABLE_NAME])?;
        let named = |app: &&Fields| {
            field_in(app, field::INSTALLING_OWNER) == Some(owner)
                && field_in(app, field::READABLE_NAME) == Some(readable)
        };
        let mut apps = self.facts.all_of(fact::APP).map(|(_, app)| app);
        let app = apps.find(named).ok_or(PlatformRefusal::NoSuch)?;
        if is_set(app, field::RETIRED) {
            return Err(PlatformRefusal::Gone);
        }
        Ok(Decided::Found(app.clone()))
    }

    /// An edge of who imports this app, added after the importer's deploy (S-EVOLVE-06).
    fn record_import(&self) -> Result<Decided, PlatformRefusal> {
        let [value, importer] = taken(self.request, [field::APP, field::IMPORTER])?;
        let (_, app) = self.live_app(value)?;
        self.live_app(importer)?;
        let importer = app_in(importer).ok_or_else(|| bad_input("this input must be an app's id"))?;
        let mut registered = Registered::held(app)?;
        registered.imported_by.insert(importer);
        Ok(Decided::moved(vec![Fact::App(registered)]))
    }

    /// One move that destroys every key this tenant's data is sealed under, and after it this log takes nothing.
    fn delete_tenant(&self) -> Result<Decided, PlatformRefusal> {
        taken(self.request, [])?;
        let tenant = self.tenant_handle()?;
        let mut keys = vec![
            KeyId::of_tenant(tenant, TenantKey::Data),
            KeyId::of_tenant(tenant, TenantKey::Identity),
        ];
        for (id, app) in self.facts.all_of(fact::APP) {
            if !is_set(app, field::RETIRED) {
                keys.extend(self.facts.app_keys.get(id).into_iter().flatten().cloned());
            }
        }
        for (id, identity) in self.facts.all_of(fact::IDENTITY) {
            if !is_set(identity, field::ERASED) {
                keys.push(KeyId::of_user(tenant, id.clone()));
            }
        }
        let mut writes = Vec::new();
        for key in keys {
            writes.push(Fact::Change(OutsideChange::KeyDestroyed { key }));
        }
        Ok(Decided::moved(writes))
    }

    /// A person erases themselves, or the platform does at the tenant's request, by destroying that user's key.
    /// It adds one to the count under their first id, so no one is given this id again (S-AUTH-01). An id erased
    /// before any record of it has no first id to name, so its own count stands for it and the authenticator passes it.
    fn erase_user(&self) -> Result<Decided, PlatformRefusal> {
        let [user] = taken(self.request, [field::USER])?;
        let id = a_user(user)?;
        if !matches!(self.who, Standing::Platform) && self.who.person() != Some(id) {
            return Err(PlatformRefusal::NotAllowed);
        }
        let held = self.facts.fact(fact::IDENTITY, id);
        if held.is_some_and(|fields| is_set(fields, field::ERASED)) {
            return Err(PlatformRefusal::Gone);
        }
        let first = held.and_then(|fields| field_in(fields, field::FIRST_ID));
        let first = first.map_or(Ok(id), a_user)?;
        let generation = held.and_then(|fields| field_in(fields, field::GENERATION));
        let generation = generation.map_or(Ok(0), a_position)?;
        let count = Int::from_i128(i128::from(generation).saturating_add(1));
        Ok(Decided::moved(vec![
            Fact::Erased { user: id.clone() },
            Fact::Erasures {
                first: first.clone(),
                count,
            },
            Fact::Change(OutsideChange::KeyDestroyed {
                key: KeyId::of_user(self.tenant_handle()?, id.clone()),
            }),
        ]))
    }

    /// May this ask at all? Every read and every move of this log passes here first. A deleted tenant's last commit
    /// still says which keys to destroy.
    fn may_go_on(&self) -> Result<(), PlatformRefusal> {
        if self.facts.gone && self.request.action != PlatformAction::ReadCommit {
            return Err(PlatformRefusal::Gone);
        }
        if !self.log.takes(self.request.action) || !may_ask(self.request.action, self.who) {
            return Err(PlatformRefusal::NotAllowed);
        }
        Ok(())
    }

    /// One decision, and that what it would commit has a record: a key's name made of what a caller sent may be too
    /// long to be an id, which refuses it here as what it was given and not after it has been decided.
    fn decide(&self) -> Result<Decided, PlatformRefusal> {
        let decided = self.decide_by_table()?;
        if let Decided::Moved { writes, .. } = &decided {
            for one in writes {
                written(one).map_err(|_| bad_input("a change that names no store"))?;
            }
        }
        Ok(decided)
    }

    fn decide_by_table(&self) -> Result<Decided, PlatformRefusal> {
        self.may_go_on()?;
        match self.request.action {
            PlatformAction::RecordPlatformIssuer => self.record_platform_issuer(),
            PlatformAction::ReadPlatformIssuer => self.read_platform_issuer(),
            PlatformAction::JoinNode => self.join_node(),
            PlatformAction::ReadNode => self.read_node(),
            PlatformAction::CreateTenant => self.create_tenant(),
            PlatformAction::ClaimPair => self.claim_pair(),
            PlatformAction::BindIssuer => self.bind_issuer(),
            PlatformAction::RotateKeys => self.rotate_keys(),
            PlatformAction::SetAgentKinds => self.set_agent_kinds(),
            PlatformAction::SetCap => self.set_cap(),
            PlatformAction::ReadBinding => self.read_binding(),
            PlatformAction::RecordIdentity => self.record_identity(),
            PlatformAction::ReadIdentity => self.read_identity(),
            PlatformAction::RevokeIdentity => self.revoke_identity(),
            PlatformAction::RecordVaultEntry => Err(PlatformRefusal::NotAllowed),
            PlatformAction::ReadVaultEntry => self.read_vault_entry(),
            PlatformAction::WriteVaultKey => self.write_vault_key(),
            PlatformAction::DeleteVaultKey => self.delete_vault_key(),
            PlatformAction::ReadCommit => self.read_commit(),
            PlatformAction::CreateApp => self.create_app(),
            PlatformAction::RenameApp => self.rename_app(),
            PlatformAction::DeleteApp => self.delete_app(),
            PlatformAction::ReadApp => self.read_app(),
            PlatformAction::ReadTenants => self.read_tenants(),
            PlatformAction::ReadApps => self.read_apps(),
            PlatformAction::ReadAppToChange => self.read_app_to_change(),
            PlatformAction::ReadAppNamed => self.read_app_named(),
            PlatformAction::RecordImport => self.record_import(),
            PlatformAction::DeleteTenant => self.delete_tenant(),
            PlatformAction::EraseUser => self.erase_user(),
            PlatformAction::ResolveIssuer => self.resolve_issuer(),
            PlatformAction::ReadStanding => self.read_standing(),
        }
    }
}

/// What a commit's move made, as its first delivery answered.
fn made_by(action: PlatformAction, commit: &CommitRecord) -> Fields {
    if matches!(action, PlatformAction::WriteVaultKey | PlatformAction::DeleteVaultKey) {
        // A vault write or removal's version is its commit's own position, which no field of it holds.
        let version = word_name(field::VERSION).map(|name| (name, position_value(commit.position)));
        return version.into_iter().collect();
    }
    let wanted: &[&str] = if action == PlatformAction::CreateTenant {
        &[field::TENANT, field::LOG]
    } else if action == PlatformAction::CreateApp {
        &[field::APP, field::ACTORS]
    } else if action == PlatformAction::ClaimPair {
        &[field::LOG]
    } else {
        &[]
    };
    let mut made = Fields::new();
    if let Some(first) = commit.written.first() {
        for word in wanted {
            if let (Ok(name), Some(value)) = (word_name(word), field_in(&first.fields, word)) {
                made.insert(name, value.clone());
            }
        }
    }
    made
}

/// Decide and fold for a platform log. It keeps only which log it runs, which the host told it, and that costs
/// nothing to lose: another instance is told the same.
///
/// A node runs one machine for every actor it holds, and this is that machine, since only this says what a name in no
/// scope is. It hands its [`ServedMachine`] every actor of an app and holds on to the platform logs.
#[derive(Debug)]
pub struct PlatformMachine {
    running: Option<RunningScope>,
    /// What this holder's start read through its authorizer came to.
    read_at_start: Result<ReadAnswer, StartFailure>,
    /// What that start read through its transaction, which its node reports.
    read_by_start: StartRead,
    apps: ServedMachine,
    /// The platform log as the last request here folded it, which the next request folds on from (`Facts::folded_on`).
    folded: Option<Facts>,
    /// The profile of limits its node runs under, which a platform log keeps its checkpoint by (S-LOG-10): production's
    /// until its node hands it in with a request (`handle_on_node`).
    caps: Caps,
}

impl Default for PlatformMachine {
    fn default() -> Self {
        Self {
            running: None,
            read_at_start: Ok(ReadAnswer::Absent),
            read_by_start: StartRead { rows: 0, bytes: 0 },
            apps: ServedMachine::empty(),
            folded: None,
            caps: Caps::Production,
        }
    }
}

impl PlatformMachine {
    /// What this log says to a request that writes nothing, which a start asks with no bytes on the way. One that
    /// would move says so as no read.
    fn what_a_read_finds(
        &self,
        request: &PlatformRequest,
        txn: &mut impl Txn,
    ) -> Result<Result<Fields, PlatformRefusal>, MachineError> {
        let log = self.log()?;
        let facts = Facts::fold(txn)?;
        let asked = Asked {
            request,
            log,
            facts: &facts,
            who: Standing::of(request, &facts),
            epoch: txn.epoch(),
            named: None,
        };
        // Past `may_go_on`, this goes straight to the one read a start asks. `decide`'s match also holds every move, and
        // a start must not even reach those (S-CLUSTER-02).
        let found = asked.may_go_on().and_then(|()| asked.read_platform_issuer());
        match found {
            Err(reason) => Ok(Err(reason)),
            Ok(Decided::Found(fact)) => Ok(Ok(fact)),
            Ok(Decided::Moved { .. }) => Err(MachineError(String::from("a read would move this log"))),
        }
    }

    /// A node's machine whose actors of apps are served by this, whatever its node was started with.
    pub(crate) fn beside(apps: ServedMachine) -> Self {
        Self {
            apps,
            ..Self::default()
        }
    }

    /// The machine this actor is an app's actor of, if it is one.
    fn of_an_app(&mut self) -> Option<&mut ServedMachine> {
        match self.running {
            Some(RunningScope::Actor(_)) => Some(&mut self.apps),
            Some(RunningScope::PlatformLog(_)) | None => None,
        }
    }

    /// Which log this is. A name in no scope is the cluster's, the one log that belongs to no tenant.
    fn log(&self) -> Result<Log<'_>, MachineError> {
        match &self.running {
            None => Ok(Log::Cluster),
            Some(RunningScope::PlatformLog(handle)) => Ok(Log::Tenant(handle)),
            Some(RunningScope::Actor(_)) => Err(MachineError(String::from("an app's actor is no platform log"))),
        }
    }
}

/// What a node's start is told by a platform log with no files, with no claim, as the log's own reply to it
/// (S-CLUSTER-02): what the one read a start asks finds on no rows, and `None` for any other ask, which goes to the log
/// as ever. A request handler would run the log's whole decision on no rows, and that holds every move of the log, which a start
/// must not even reach.
pub fn a_start_told_on_nothing(
    running: Result<RunningScope, InputError>,
    body: &[u8],
    now_ms: u64,
) -> Result<Option<Vec<u8>>, MachineError> {
    let asked = PlatformRequest::from_bytes(body)?;
    if asked.action != PlatformAction::ReadPlatformIssuer {
        return Ok(None);
    }
    let machine = PlatformMachine {
        running: running.ok(),
        ..PlatformMachine::default()
    };
    let mut nothing = NothingStored { now_ms, wrote: false };
    let read = Facts::fold(&mut nothing)?.read_by_a_decision(machine.log()?);
    let reply = match machine.what_a_read_finds(&asked, &mut nothing)? {
        Ok(fact) => PlatformReply::Found { read, fact },
        Err(reason) => PlatformReply::Refused { reason, read },
    };
    Ok(Some(reply.to_bytes()?))
}

/// The key of an ask no caller makes: the start of a digest of what it is, so no caller's key comes near it.
pub(crate) fn key_named(what: &str) -> u64 {
    let digest = sha256(what.as_bytes());
    digest
        .0
        .iter()
        .take(size_of::<u64>())
        .fold(0, |key, byte| (key << u8::BITS) | u64::from(*byte))
}

impl ActorMachine for PlatformMachine {
    const STARTS_ON_ITS_FIRST_SNAPSHOT: bool = true;

    /// The one machine that runs in no scope, since the cluster's log belongs to no tenant and no app.
    fn runs_in(&mut self, running: Result<RunningScope, InputError>) -> Result<(), MachineError> {
        self.running = running.ok();
        self.folded = None;
        Ok(())
    }

    /// Reads what this log says of the platform issuer, as the platform. A tenant's log refuses, which shows the
    /// read path works as well as any answer (S-CLUSTER-03). It folds the whole log to say so, as every request of a
    /// platform log does, so this start reads its history (`checks/83-start-read-idle` prints it as not yet).
    fn recovered(&mut self, running: Option<&RunningScope>, txn: &mut impl Txn) -> Result<(), NotRecovered> {
        if let Some(app) = self.of_an_app() {
            return app.recovered(running, txn);
        }
        self.folded = None;
        let read = PlatformRequest {
            key: key_named(START_READ),
            action: PlatformAction::ReadPlatformIssuer,
            input: Vec::new(),
            principal: Principal::verified(CallerKind::Platform, OpaqueId::new(String::from("platform")), None),
            verified_under: None,
        };
        self.read_at_start = match self.what_a_read_finds(&read, txn) {
            Err(why) => {
                blamed_on_a_row(why, txn)?;
                Err(StartFailure::CorruptRecord)
            }
            Ok(Ok(_)) => Ok(ReadAnswer::Found),
            Ok(Err(PlatformRefusal::NoSuch)) => Ok(ReadAnswer::Absent),
            Ok(Err(_)) => Ok(ReadAnswer::Refused),
        };
        Ok(())
    }

    fn started_on(&mut self, read: StartRead) {
        self.read_by_start = read;
    }

    fn read_by_start(&self) -> StartRead {
        self.read_by_start
    }

    fn read_at_start(&self) -> Result<ReadAnswer, StartFailure> {
        match &self.running {
            Some(RunningScope::Actor(_)) => self.apps.read_at_start(),
            Some(RunningScope::PlatformLog(_)) | None => self.read_at_start,
        }
    }

    /// An app's actor is its app's to say. A platform log answers for itself, the one way it decides anything, on no
    /// rows: what leaves nothing is its answer, and what tried to leave something goes to the log, which claims as ever.
    fn told_on_nothing(
        &mut self,
        running: Option<&RunningScope>,
        request: &[u8],
        now_ms: u64,
    ) -> Result<Option<Vec<u8>>, MachineError> {
        if let Some(app) = self.of_an_app() {
            return app.told_on_nothing(running, request, now_ms);
        }
        let mut nothing = NothingStored { now_ms, wrote: false };
        let reply = self.handle(request, &mut nothing)?;
        Ok((!nothing.wrote).then_some(reply))
    }

    fn serves(&mut self, given: &impl FindsTables, actor: &ScopeHandle<ActorScope>) {
        if let Some(machine) = self.of_an_app() {
            machine.serves(given, actor);
        }
    }

    fn can_serve(&mut self, txn: &mut impl OnNode) -> bool {
        self.of_an_app().is_none_or(|app| app.can_serve(txn))
    }

    fn hears_its_grants(&mut self, given: &impl FindsTables, txn: &mut impl OnNode) -> bool {
        self.of_an_app().is_none_or(|app| app.hears_its_grants(given, txn))
    }

    fn waits_for_its_grants(&mut self, request: &[u8], given: &impl FindsTables, txn: &mut impl OnNode) -> bool {
        self.of_an_app()
            .is_some_and(|app| app.waits_for_its_grants(request, given, txn))
    }

    fn follow_the_pointer(
        &mut self,
        row: Option<&[u8]>,
        given: &impl FindsTables,
        authorizers: &impl AuthorizerFactory,
        running: Option<&RunningScope>,
    ) -> Result<(), MachineError> {
        match self.of_an_app() {
            Some(app) => app.follow_the_pointer(row, given, authorizers, running),
            None => Ok(()),
        }
    }

    /// A control actor's request reads and tells its node, and nothing else of an app's or a log's does.
    fn handle_on_node(
        &mut self,
        request: &[u8],
        given: &impl FindsTables,
        authorizers: &impl AuthorizerFactory,
        txn: &mut impl OnNode,
    ) -> Option<Result<Vec<u8>, MachineError>> {
        self.caps = given.caps();
        self.of_an_app()?.handle_on_node(request, given, authorizers, txn)
    }

    fn keeps_overdue_to(&mut self, pace: OverduePace) {
        if let Some(app) = self.of_an_app() {
            app.keeps_overdue_to(pace);
        }
    }

    fn overdue_pace(&self) -> Option<&OverduePace> {
        self.apps.overdue_pace()
    }

    fn answers_through(&mut self, authorizers: &impl AuthorizerFactory, running: &RunningScope) {
        if let Some(app) = self.of_an_app() {
            app.answers_through(authorizers, running);
        }
    }

    /// One delivery of a request. Under a key that holds a commit, a write is that commit's own, told its first
    /// receipt, or is another, a typed conflict that writes nothing and hears nothing of the first (S-COMMIT-03).
    /// Anything else is one decision, on this log as this transaction sees it, that commits one row or writes nothing.
    fn handle(&mut self, request: &[u8], txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
        if let Some(app) = self.of_an_app() {
            return app.handle(request, txn);
        }
        let request = PlatformRequest::from_bytes(request)?;
        let facts = Facts::folded_on(self.folded.take(), txn)?;
        let log = self.log()?;
        let key = format!("{}", request.key);
        let word = Name::parse(request.action.word())?;
        let record = OpaqueId::parse(fact::PLATFORM_ISSUER)?;
        // The set its commit names, which its repeat is digested under too, so every try under a key is one write.
        let set = kernel_set()?;
        let typed_key = CallerKey::parse(&key).ok_or_else(|| MachineError(String::from("a number that is no key")))?;
        let mut read = facts.read_by_a_decision(log);
        let time = commit_time_after(facts.last_time.as_ref(), txn.now());
        // A read commits nothing, so no key of one holds a receipt.
        let first = if request.action.only_reads() {
            None
        } else {
            facts.receipt(&CommitKey::of_caller(&typed_key), self.caps, txn)?
        };
        let repeat = match first {
            Some(first) if facts.holds_to(&first, &time)? => {
                let digest = params_digest(&set, &record, &request.input)?;
                Some(
                    if first.fingerprint == fingerprint(&word, &digest, &request.principal)? {
                        let reply = PlatformReply::Applied {
                            position: first.position,
                            read: first.read.clone(),
                            made: first.made.clone(),
                        };
                        // The head its receipt kept, though the log may have taken its commit out at a checkpoint since.
                        let mut answer = reply.to_bytes()?;
                        naming_head(first.position, &first.head, &mut answer)?;
                        answer
                    } else {
                        let reply = PlatformReply::Refused {
                            reason: PlatformRefusal::KeyConflict,
                            read: read.clone(),
                        };
                        reply.to_bytes()?
                    },
                )
            }
            _ => None,
        };
        if let Some(answer) = repeat {
            self.folded = Some(facts);
            return Ok(answer);
        }
        let asked = Asked {
            request: &request,
            log,
            facts: &facts,
            who: Standing::of(&request, &facts),
            epoch: txn.epoch(),
            named: receipt_named(&request, (&facts, self.caps), txn)?,
        };
        let standing = asked.who.cause_standing();
        let reply = match asked.decide() {
            Err(reason) => PlatformReply::Refused { reason, read },
            Ok(Decided::Found(fact)) => PlatformReply::Found { read, fact },
            Ok(Decided::Moved {
                writes,
                also_read,
                made,
            }) => {
                read.extend(also_read);
                let commit = MoveRequest {
                    set,
                    action: word,
                    record,
                    input: request.input.clone(),
                    principal: request.principal.clone(),
                    key,
                    trace_context: Vec::new(),
                    platform_positions: read.clone(),
                    stored_bytes: None,
                    only_roles: None,
                    standing,
                    asked: None,
                };
                // A platform log runs under no bundle and no control actor, so its commits name neither.
                let serving = Serving {
                    bundle: String::new(),
                    control_position: 0,
                };
                let at = facts.next_position;
                append_fact_move(&commit, Cause::Request, &serving, at, time, &writes, txn)?;
                PlatformReply::Applied {
                    position: at,
                    read,
                    made,
                }
            }
        };
        let answer = reply.naming_its_head(txn);
        self.folded = Some(facts);
        answer
    }

    /// A platform log arms no timer.
    fn on_timer(&mut self, timer: &DueTimer, txn: &mut impl Txn) -> Result<(), MachineError> {
        match self.of_an_app() {
            Some(app) => app.on_timer(timer, txn),
            None => Ok(()),
        }
    }

    fn waits_while_held(&mut self, timer: &DueTimer, txn: &mut impl OnNode) -> Result<bool, MachineError> {
        match self.of_an_app() {
            Some(app) => app.waits_while_held(timer, txn),
            None => Ok(false),
        }
    }

    fn take_told(&mut self) -> Vec<crate::moved::MoveTold> {
        self.of_an_app().map(ActorMachine::take_told).unwrap_or_default()
    }

    fn take_missed(&mut self) -> Vec<crate::status::Missed> {
        self.of_an_app().map(ActorMachine::take_missed).unwrap_or_default()
    }

    fn take_control_told(&mut self) -> Option<crate::control::ControlTold> {
        self.of_an_app().and_then(ActorMachine::take_control_told)
    }

    fn on_give_up(&mut self, timer: &DueTimer, txn: &mut impl Txn) -> Result<bool, MachineError> {
        match self.of_an_app() {
            Some(app) => app.on_give_up(timer, txn),
            None => Ok(false),
        }
    }
}
