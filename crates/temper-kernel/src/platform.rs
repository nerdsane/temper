//! Platform logs (S-LOG-11) and what lives in them: tenants, issuer bindings and identity records, vault
//! metadata, the app registry and cluster membership, one log per tenant and one for the cluster, each the
//! log of one kernel-run actor under the same commit rules as any other actor's. Making, renaming and
//! deleting an app or a tenant (S-TENANT-09) are moves here.
//!
//! The cluster's log is the actor [`CLUSTER_LOG`]; a tenant's is the actor its create-tenant move names.
//! A request says who asks, from the credential the door verified, never from its input. A reply names
//! every log position its decision read.
//!
//! Not built yet: [`PlatformMachine`] refuses every request.

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use temper_ir::encoding::Canonical;
use temper_ir::errors::InputError;
pub use temper_ir::kinds::principal::{CallerKind, Principal};
pub use temper_ir::scope::{AppId, TenantId};
pub use temper_ir::values::{Int, Name, OpaqueId, Value};

use crate::log::{Reader, put_count, put_text, read_value, write_value};
use crate::{ActorMachine, DueTimer, MachineError, Txn};

/// The actor the cluster's platform log is the log of.
pub const CLUSTER_LOG: &str = "cluster-platform";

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
    /// The position in the cluster's log of the claim a binding commits under.
    pub const CLAIM_POSITION: &str = "claim_position";
    pub const TENANT: &str = "tenant";
    /// The actor a tenant's platform log is the log of.
    pub const LOG: &str = "log";
    pub const APP: &str = "app";
    pub const IMPORTER: &str = "importer";
    /// The apps whose imports name this one (S-EVOLVE-06).
    pub const IMPORTED_BY: &str = "imported_by";
    pub const READABLE_NAME: &str = "readable_name";
    /// Who installed the app, which never changes.
    pub const INSTALLING_OWNER: &str = "installing_owner";
    pub const USER: &str = "user";
    pub const HANDLE: &str = "handle";
    pub const NODE: &str = "node";
    pub const CERTIFICATE: &str = "certificate";
}

/// What a platform log can be asked. The cluster's log takes the first six, a tenant's the rest.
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
    ReadBinding,
    RecordIdentity,
    ReadIdentity,
    RecordVaultEntry,
    ReadVaultEntry,
    CreateApp,
    RenameApp,
    DeleteApp,
    ReadApp,
    RecordImport,
    DeleteTenant,
    EraseUser,
}

impl PlatformAction {
    const ALL: [Self; 20] = [
        Self::RecordPlatformIssuer,
        Self::ReadPlatformIssuer,
        Self::JoinNode,
        Self::ReadNode,
        Self::CreateTenant,
        Self::ClaimPair,
        Self::BindIssuer,
        Self::RotateKeys,
        Self::ReadBinding,
        Self::RecordIdentity,
        Self::ReadIdentity,
        Self::RecordVaultEntry,
        Self::ReadVaultEntry,
        Self::CreateApp,
        Self::RenameApp,
        Self::DeleteApp,
        Self::ReadApp,
        Self::RecordImport,
        Self::DeleteTenant,
        Self::EraseUser,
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
            Self::ReadBinding => "read_binding",
            Self::RecordIdentity => "record_identity",
            Self::ReadIdentity => "read_identity",
            Self::RecordVaultEntry => "record_vault_entry",
            Self::ReadVaultEntry => "read_vault_entry",
            Self::CreateApp => "create_app",
            Self::RenameApp => "rename_app",
            Self::DeleteApp => "delete_app",
            Self::ReadApp => "read_app",
            Self::RecordImport => "record_import",
            Self::DeleteTenant => "delete_tenant",
            Self::EraseUser => "erase_user",
        }
    }

    fn from_word(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|action| action.word() == word)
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
    /// Who it runs as, from the credential the door verified.
    pub principal: Principal,
    /// The pair that credential verified against. The platform issuer's has none.
    pub verified_under: Option<IssuerAudience>,
}

impl PlatformRequest {
    pub fn to_bytes(&self) -> Result<Vec<u8>, MachineError> {
        let mut out = Vec::new();
        self.key.encode(&mut out);
        put_text(self.action.word(), &mut out);
        put_count(self.input.len(), &mut out);
        for (key, value) in &self.input {
            put_text(key, &mut out);
            write_value(value, &mut out)?;
        }
        write_value(&Value::Principal(self.principal.clone()), &mut out)?;
        match &self.verified_under {
            Some(pair) => {
                out.push(1);
                put_text(&pair.issuer, &mut out);
                put_text(&pair.audience, &mut out);
            }
            None => out.push(0),
        }
        Ok(out)
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, MachineError> {
        let misread = |reading| MachineError::from(InputError::Malformed { reading });
        let mut reader = Reader::over(bytes);
        let key = reader.number()?;
        let action = PlatformAction::from_word(&reader.text()?).ok_or_else(|| misread("a platform action"))?;
        let mut input = Vec::new();
        for _ in 0..reader.number()? {
            let name = reader.text()?;
            input.push((name, read_value(&mut reader)?));
        }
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

/// One position of one platform log, which a decision read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogPosition {
    /// The actor whose log it is.
    pub log: String,
    pub position: u64,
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
}

impl PlatformRefusal {
    fn write(&self, out: &mut Vec<u8>) {
        match self {
            Self::NotAllowed => out.push(b'n'),
            Self::BadInput { why } => {
                out.push(b'b');
                put_text(why, out);
            }
            Self::NameTaken => out.push(b't'),
            Self::AlreadyRecorded => out.push(b'r'),
            Self::PairClaimed => out.push(b'c'),
            Self::NoSuch => out.push(b's'),
            Self::Gone => out.push(b'g'),
        }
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

fn put_positions(read: &[LogPosition], out: &mut Vec<u8>) {
    put_count(read.len(), out);
    for one in read {
        put_text(&one.log, out);
        one.position.encode(out);
    }
}

fn read_positions(reader: &mut Reader<'_>) -> Result<Vec<LogPosition>, InputError> {
    let mut read = Vec::new();
    for _ in 0..reader.number()? {
        read.push(LogPosition {
            log: reader.text()?,
            position: reader.number()?,
        });
    }
    Ok(read)
}

fn read_fields(reader: &mut Reader<'_>) -> Result<BTreeMap<Name, Value>, MachineError> {
    let Value::Record(fields) = read_value(reader)? else {
        return Err(InputError::Malformed {
            reading: "a platform reply's fields",
        }
        .into());
    };
    Ok(fields)
}

impl PlatformReply {
    pub fn to_bytes(&self) -> Result<Vec<u8>, MachineError> {
        let mut out = Vec::new();
        match self {
            Self::Applied { position, read, made } => {
                out.push(b'a');
                position.encode(&mut out);
                put_positions(read, &mut out);
                write_value(&Value::Record(made.clone()), &mut out)?;
            }
            Self::Found { read, fact } => {
                out.push(b'f');
                put_positions(read, &mut out);
                write_value(&Value::Record(fact.clone()), &mut out)?;
            }
            Self::Refused { reason, read } => {
                out.push(b'r');
                reason.write(&mut out);
                put_positions(read, &mut out);
            }
        }
        Ok(out)
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, MachineError> {
        let mut reader = Reader::over(bytes);
        let reply = match reader.byte()? {
            b'a' => Self::Applied {
                position: reader.number()?,
                read: read_positions(&mut reader)?,
                made: read_fields(&mut reader)?,
            },
            b'f' => Self::Found {
                read: read_positions(&mut reader)?,
                fact: read_fields(&mut reader)?,
            },
            b'r' => Self::Refused {
                reason: PlatformRefusal::read(&mut reader)?,
                read: read_positions(&mut reader)?,
            },
            _ => {
                return Err(InputError::Malformed {
                    reading: "a platform reply",
                }
                .into());
            }
        };
        reader.finished()?;
        Ok(reply)
    }
}

/// A tenant's id as a request or a reply holds it.
pub fn tenant_value(tenant: TenantId) -> Value {
    Value::Text(format!("{:x}", tenant.bits()))
}

/// The tenant's id a value holds, if it holds one.
pub fn tenant_in(value: &Value) -> Option<TenantId> {
    bits_in(value).map(TenantId::new)
}

/// An app's id as a request or a reply holds it.
pub fn app_value(app: AppId) -> Value {
    Value::Text(format!("{:x}", app.bits()))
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

/// Decide and fold for a platform log.
#[derive(Debug, Default)]
pub struct PlatformMachine;

impl ActorMachine for PlatformMachine {
    /// Not built yet: it refuses every request.
    fn handle(&mut self, request: &[u8], _txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
        PlatformRequest::from_bytes(request)?;
        PlatformReply::Refused {
            reason: PlatformRefusal::NotAllowed,
            read: Vec::new(),
        }
        .to_bytes()
    }

    fn on_timer(&mut self, _timer: &DueTimer, _txn: &mut impl Txn) -> Result<(), MachineError> {
        Ok(())
    }
}
