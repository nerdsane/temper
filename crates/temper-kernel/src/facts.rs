//! What the logs the kernel runs hold, each part typed (S-DOOR-09, C-03): a platform log's facts (S-LOG-11), and a
//! control actor's proposals, pointer and pending decisions (S-VERIFY-02, S-EVOLVE-03, S-POLICY-06). And what any
//! commit holds of who asked: a caller's key and trace context.
//!
//! A grant on a control actor's log is one such fact too (S-POLICY-03).
//!
//! A [`Fact`] is all those logs' commits are filled with, so what a caller sends goes through its type here before a
//! commit can hold it, and text past its type is refused with no row. No type here holds a string or a [`Value`], each
//! text is read by its own type's rule, and nothing makes one from a secret, whose crate this one does not link.
//!
//! Each text is one line within an id's length, by the one rule of [`OpaqueId`]. So a certificate is held to that and
//! no more, since no node joins by a certificate yet and nothing here reads one's form. A readable name is any such
//! text, since its owner chooses it. These types say what form a value has, and can't say it is not a key someone
//! pasted as a name.

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use temper_ir::errors::InputError;
use temper_ir::hash::Hash;
use temper_ir::kinds::policy::AppChange;
use temper_ir::limits::{IDEMPOTENCY_KEY, is_a_whole_commit_id};
use temper_ir::scope::{AppId, TenantId};
use temper_ir::values::{Int, Name, OpaqueId, Time, Value};

use crate::commit::index::word as index_word;
use crate::control::{
    ADMITTED, APPROVER, ASKED_MOVE, ASKED_OF, ASKED_READ, BUNDLE, CLASS, DECIDED, EXPIRY, GRANT, GROUP, HOLD, HOLDER,
    HOLDER_EPOCH, KEY_FOR_DESTINATION, KEY_OF_MODULE, MAKER, ON_HOLD, OWNERSHIP, PARENT, PENDING_DECISION, PERSON,
    POINTER, PROPOSAL, REFUSED_WHY, RETIRES, ROLE, SCOPE, SOURCE, TAKEN, USES, WHAT,
};
use crate::keys::bytes_of_hex;
use crate::outside::OutsideChange;
use crate::platform::{
    Fields, PlatformRefusal, a_position, a_user, app_in, app_value, bad_input, fact, field, field_in, is_a_kind_list,
    is_set, journaled, pair_id, tenant_value,
};
use crate::presentation::{is_a_key_set, is_an_issuer, key_of_parts, parts_of_a_key};
use crate::refusal::Asked;

/// The text of one line a value holds: not blank, within an id's length and with no control character.
fn one_line(value: &Value) -> Option<OpaqueId> {
    let Value::Text(text) = value else {
        return None;
    };
    if text.trim().is_empty() {
        return None;
    }
    OpaqueId::parse(text).ok()
}

fn text_of(id: &OpaqueId) -> Value {
    Value::Text(id.to_string().into())
}

/// The field a fact was written with, as a later move reads it to write the fact again.
fn held<'a>(fields: &'a Fields, word: &str) -> Result<&'a Value, PlatformRefusal> {
    field_in(fields, word).ok_or_else(|| bad_input("a fact without a field it is written with"))
}

/// A name the kernel made, such as a log's, as a fact holds it.
pub(crate) fn line_in(value: &Value) -> Result<OpaqueId, PlatformRefusal> {
    one_line(value).ok_or_else(|| bad_input("this input must be one line of text, within an id's length"))
}

/// A caller's idempotency key (S-COMMIT-03): one line of any alphabet, not blank, within its own bound. Anything else
/// is refused like a missing one, and only this makes the key a commit keeps.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CallerKey(OpaqueId);

impl CallerKey {
    pub(crate) fn parse(text: &str) -> Option<Self> {
        let bytes = u64::try_from(text.len()).ok()?;
        if bytes > IDEMPOTENCY_KEY.value().0 || text.trim().is_empty() {
            return None;
        }
        OpaqueId::parse(text).ok().map(Self)
    }

    pub(crate) fn text(&self) -> String {
        self.0.to_string()
    }
}

/// What a W3C traceparent of the one version this reads looks like, each `x` a lower-case hex digit.
const TRACEPARENT: &str = "00-xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx-xxxxxxxxxxxxxxxx-xx";

/// Whether this is a traceparent, whose trace and parent ids are neither all zeros, as W3C says.
fn is_a_traceparent(text: &str) -> bool {
    let fits = |(letter, shape): (char, char)| {
        if shape == 'x' {
            matches!(letter, '0'..='9' | 'a'..='f')
        } else {
            letter == shape
        }
    };
    let all_zeros = |part: &str| part.chars().all(|letter| letter == '0');
    let mut parts = text.split('-');
    let ids = (parts.nth(1), parts.next());
    text.len() == TRACEPARENT.len()
        && text.chars().zip(TRACEPARENT.chars()).all(fits)
        && matches!(ids, (Some(trace), Some(parent)) if !all_zeros(trace) && !all_zeros(parent))
}

/// The W3C trace context of the request behind a commit: nothing a commit holds of one has not been read by this.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TraceContext(OpaqueId);

impl TraceContext {
    /// A request's trace context, if it sent a traceparent. One that is not is ignored, as W3C's Trace Context says a
    /// receiver does with a traceparent it can't parse, so the request starts a trace of its own and none of what came
    /// goes in its commit.
    pub(crate) fn of(bytes: &[u8]) -> Option<Self> {
        let text = core::str::from_utf8(bytes).ok()?;
        if !is_a_traceparent(text) {
            return None;
        }
        OpaqueId::parse(text).ok().map(Self)
    }

    /// What a commit holds of it, which is nothing if there is none.
    pub(crate) fn held(trace: Option<Self>) -> Vec<u8> {
        trace.map_or_else(Vec::new, |one| one.0.to_string().into_bytes())
    }
}

/// Who issues credentials, as a checked URL.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct IssuerUrl(OpaqueId);

impl IssuerUrl {
    pub(crate) fn of(value: &Value) -> Result<Self, PlatformRefusal> {
        let refused = || bad_input("an issuer is an https URL with a host, and no credentials, query or fragment");
        let Value::Text(text) = value else {
            return Err(refused());
        };
        if !is_an_issuer(text) {
            return Err(refused());
        }
        one_line(value).map(Self).ok_or_else(refused)
    }
}

/// Who a credential is for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Audience(OpaqueId);

impl Audience {
    pub(crate) fn of(value: &Value) -> Result<Self, PlatformRefusal> {
        one_line(value)
            .map(Self)
            .ok_or_else(|| bad_input("an audience is one line of text, within an id's length"))
    }

    /// The id of the fact that holds this pair: never text a caller framed, so no two pairs share one.
    pub(crate) fn pair_id_with(&self, issuer: &IssuerUrl) -> Result<OpaqueId, PlatformRefusal> {
        pair_id(&issuer.0.to_string(), &self.0.to_string())
    }
}

/// What an app's owner calls it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ReadableName(OpaqueId);

impl ReadableName {
    pub(crate) fn of(value: &Value) -> Result<Self, PlatformRefusal> {
        one_line(value)
            .map(Self)
            .ok_or_else(|| bad_input("a readable name is one line of text, within an id's length"))
    }
}

/// What a node joined with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct NodeCertificate(OpaqueId);

impl NodeCertificate {
    pub(crate) fn of(value: &Value) -> Result<Self, PlatformRefusal> {
        one_line(value)
            .map(Self)
            .ok_or_else(|| bad_input("a certificate is one line of text, within an id's length"))
    }
}

/// A person's subject as the authorizer sealed it, in lower-case hex (S-AUTH-01).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SealedSubject(OpaqueId);

impl SealedSubject {
    pub(crate) fn of(value: &Value) -> Result<Self, PlatformRefusal> {
        let refused = || bad_input("a sealed subject is lower-case hex, within an id's length");
        let Value::Text(text) = value else {
            return Err(refused());
        };
        if bytes_of_hex(text).is_none_or(|bytes| bytes.is_empty()) {
            return Err(refused());
        }
        one_line(value).map(Self).ok_or_else(refused)
    }
}

/// One key of a set, in the form a binding holds: its id and its point on the one curve a binding takes.
#[derive(Clone, Debug, PartialEq, Eq)]
struct IssuerKey {
    kid: OpaqueId,
    x: OpaqueId,
    y: OpaqueId,
}

/// A set of keys the authenticator's own reading of a key takes (S-AUTH-02), and nothing beside any key's parts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct KeySet(Vec<IssuerKey>);

impl KeySet {
    pub(crate) fn of(value: &Value) -> Result<Self, PlatformRefusal> {
        let refused = || {
            bad_input(
                "this input must be a set of keys, within its bound, each id once and each on its curve, with nothing else in a key",
            )
        };
        let Value::List(keys) = value else {
            return Err(refused());
        };
        if !is_a_key_set(value) {
            return Err(refused());
        }
        let one = |key: &Value| {
            let (kid, x, y) = parts_of_a_key(key)?;
            Some(IssuerKey {
                kid: one_line(&Value::Text(kid.into()))?,
                x: OpaqueId::parse(x).ok()?,
                y: OpaqueId::parse(y).ok()?,
            })
        };
        keys.iter()
            .map(one)
            .collect::<Option<Vec<_>>>()
            .map(Self)
            .ok_or_else(refused)
    }

    fn value(&self) -> Result<Value, InputError> {
        let keys = self
            .0
            .iter()
            .map(|key| key_of_parts(&key.kid.to_string(), &key.x.to_string(), &key.y.to_string()));
        Ok(Value::List(keys.collect::<Result<_, _>>()?))
    }
}

/// The agent types a binding lets a verified claim name (S-AUTH-08).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct AgentKinds(Vec<Name>);

impl AgentKinds {
    pub(crate) fn of(value: &Value) -> Result<Self, PlatformRefusal> {
        names_of(value, "this input must be a list of agent types").map(Self)
    }

    fn value(&self) -> Value {
        listed_names(&self.0)
    }
}

/// The roles a binding lets a credential's cap claim (S-AUTH-08), a list kept apart from its agent kinds: none if it
/// holds no list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ClaimableRoles(Vec<Name>);

impl ClaimableRoles {
    pub(crate) fn of(value: &Value) -> Result<Self, PlatformRefusal> {
        names_of(value, "this input must be a list of roles").map(Self)
    }

    fn value(&self) -> Value {
        listed_names(&self.0)
    }
}

/// A list of names, as a request says it, or this refusal.
fn names_of(value: &Value, refusal: &str) -> Result<Vec<Name>, PlatformRefusal> {
    let refused = || bad_input(refusal);
    let Value::List(names) = value else {
        return Err(refused());
    };
    if !is_a_kind_list(value) {
        return Err(refused());
    }
    let one = |name: &Value| {
        let Value::Text(text) = name else {
            return None;
        };
        Name::parse(text).ok()
    };
    names.iter().map(one).collect::<Option<Vec<_>>>().ok_or_else(refused)
}

fn listed_names(names: &[Name]) -> Value {
    Value::List(names.iter().map(|name| Value::Text(name.as_str().into())).collect())
}

/// A bundle's content hash, which is what a bundle is known by (S-VERIFY-02).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct BundleHash(Hash);

impl BundleHash {
    /// The hash this lower-case hex is, and nothing for anything else.
    pub(crate) fn parse(text: &str) -> Option<Self> {
        Some(Self(Hash(bytes_of_hex(text)?.try_into().ok()?)))
    }

    pub(crate) fn hex(self) -> String {
        self.0.hex()
    }
}

/// The ref an app source pinned a proposal's bundle from (decision 190): the source's kind, the repository it read, the
/// bundle's directory there, and the commit's whole id, each parsed as the proposal comes in. It is the proposer's word,
/// which gives no identity or power.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PinnedSource {
    kind: OpaqueId,
    locator: OpaqueId,
    path: OpaqueId,
    commit: CommitId,
}

/// A commit's whole id as git names it, in lower-case hex (`is_a_whole_commit_id`): never a branch, a tag or a short
/// id, which can move or name more than one commit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CommitId(OpaqueId);

impl CommitId {
    fn parse(text: &str) -> Option<Self> {
        let hex = |byte: u8| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte);
        if !u64::try_from(text.len()).is_ok_and(is_a_whole_commit_id) || !text.bytes().all(hex) {
            return None;
        }
        OpaqueId::parse(text).ok().map(Self)
    }
}

impl PinnedSource {
    /// The ref this text names, `kind locator path id` with one space between each, as the bundle route takes it
    /// (`x-temper-source`), and nothing for any other text.
    pub(crate) fn parse(text: &str) -> Option<Self> {
        let mut parts = text.split(' ');
        let (Some(kind), Some(locator), Some(path), Some(commit), None) =
            (parts.next(), parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return None;
        };
        let a_kind = |byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-';
        let graphic = |byte: u8| byte.is_ascii_graphic();
        Some(Self {
            kind: Self::part(kind, a_kind)?,
            locator: Self::part(locator, graphic)?,
            path: Self::part(path, graphic)?,
            commit: CommitId::parse(commit)?,
        })
    }

    /// One part of the ref: some text, every byte of it allowed, within an id's rule.
    fn part(text: &str, allowed: impl Fn(u8) -> bool) -> Option<OpaqueId> {
        if text.is_empty() || !text.bytes().all(allowed) {
            return None;
        }
        OpaqueId::parse(text).ok()
    }

    pub(crate) fn text(&self) -> String {
        alloc::format!("{} {} {} {}", self.kind, self.locator, self.path, self.commit.0)
    }
}

/// What a proposal was built on: what the pointer named, which is nothing before an app's first bundle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Parent {
    Nothing,
    Bundle(BundleHash),
}

impl Parent {
    pub(crate) fn parse(text: &str) -> Option<Self> {
        if text.is_empty() {
            return Some(Self::Nothing);
        }
        BundleHash::parse(text).map(Self::Bundle)
    }

    pub(crate) fn text(self) -> String {
        match self {
            Self::Nothing => String::new(),
            Self::Bundle(bundle) => bundle.hex(),
        }
    }
}

/// Why an admission's verdict did not admit its bundle, in the kernel's own words. The verdict's text stays in the
/// store that holds it, and only this goes in a commit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RefusedWhy {
    NoVerdict,
    OnAnotherBundle,
    DoesNotAdmit,
}

/// How an admission ended, in the kernel's own words: its bundle admitted, or refused, and why.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Ended {
    Admitted,
    Refused(RefusedWhy),
}

impl RefusedWhy {
    pub(crate) fn text(self) -> String {
        String::from(match self {
            Self::NoVerdict => "its text is no verdict record",
            Self::OnAnotherBundle => "its verdict is on another bundle",
            Self::DoesNotAdmit => "its verdict does not admit it",
        })
    }
}

/// An issuer's binding in a tenant's log (S-AUTH-02).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Binding {
    pub(crate) issuer: IssuerUrl,
    pub(crate) audience: Audience,
    pub(crate) keys: KeySet,
    pub(crate) signs_people_in: bool,
    pub(crate) manages_apps: bool,
    pub(crate) agent_kinds: Option<AgentKinds>,
    /// That every credential verified against it says its cap, and the roles a cap may claim (S-AUTH-08). Off and none
    /// unless a bind or `set_cap` set them, and a binding without them writes no such fields, so its row is as it was
    /// before they existed.
    pub(crate) cap_required: bool,
    pub(crate) claimable_roles: Option<ClaimableRoles>,
    pub(crate) app: Option<AppId>,
}

impl Binding {
    /// The binding a row holds, for a move that writes it again.
    pub(crate) fn held(fields: &Fields) -> Result<Self, PlatformRefusal> {
        let app = field_in(fields, field::APP).map(|app| app_in(app).ok_or_else(|| bad_input("no app's id")));
        Ok(Self {
            issuer: IssuerUrl::of(held(fields, field::ISSUER)?)?,
            audience: Audience::of(held(fields, field::AUDIENCE)?)?,
            keys: KeySet::of(held(fields, field::KEYS)?)?,
            signs_people_in: is_set(fields, field::SIGNS_PEOPLE_IN),
            manages_apps: is_set(fields, field::MANAGES_APPS),
            agent_kinds: field_in(fields, field::AGENT_KINDS).map(AgentKinds::of).transpose()?,
            cap_required: is_set(fields, field::CAP_REQUIRED),
            claimable_roles: field_in(fields, field::CLAIMABLE_ROLES)
                .map(ClaimableRoles::of)
                .transpose()?,
            app: app.transpose()?,
        })
    }
}

/// A person's identity record (S-AUTH-01).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Person {
    pub(crate) user: OpaqueId,
    pub(crate) issuer: IssuerUrl,
    pub(crate) sealed_subject: Option<SealedSubject>,
    pub(crate) first_id: Option<OpaqueId>,
    pub(crate) generation: Option<u64>,
    pub(crate) revoked: bool,
}

impl Person {
    pub(crate) fn held(fields: &Fields) -> Result<Self, PlatformRefusal> {
        let generation = field_in(fields, field::GENERATION).map(a_position);
        Ok(Self {
            user: a_user(held(fields, field::USER)?)?.clone(),
            issuer: IssuerUrl::of(held(fields, field::ISSUER)?)?,
            sealed_subject: field_in(fields, field::SEALED_SUBJECT)
                .map(SealedSubject::of)
                .transpose()?,
            first_id: field_in(fields, field::FIRST_ID).map(a_user).transpose()?.cloned(),
            generation: generation.transpose()?,
            revoked: is_set(fields, field::REVOKED),
        })
    }
}

/// An app in a tenant's registry (S-TENANT-09).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Registered {
    pub(crate) app: AppId,
    pub(crate) readable: ReadableName,
    pub(crate) owner: OpaqueId,
    pub(crate) imported_by: BTreeSet<AppId>,
    pub(crate) actors: OpaqueId,
    pub(crate) retired: bool,
}

impl Registered {
    pub(crate) fn held(fields: &Fields) -> Result<Self, PlatformRefusal> {
        let no_app = || bad_input("no app's id");
        let Value::List(edges) = held(fields, field::IMPORTED_BY)? else {
            return Err(no_app());
        };
        Ok(Self {
            app: app_in(held(fields, field::APP)?).ok_or_else(no_app)?,
            readable: ReadableName::of(held(fields, field::READABLE_NAME)?)?,
            owner: a_user(held(fields, field::INSTALLING_OWNER)?)?.clone(),
            imported_by: edges.iter().map(app_in).collect::<Option<_>>().ok_or_else(no_app)?,
            actors: line_in(held(fields, field::ACTORS)?)?,
            retired: is_set(fields, field::RETIRED),
        })
    }
}

/// What a grant gives (S-POLICY-03).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum GrantGives {
    Group(Name),
    Role(Name),
    Class(Name),
    KeyUse { module: Name, destination: Name },
    Ownership,
    Approver,
}

/// One grant given or taken, as a control actor's log holds it (S-POLICY-03).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct GrantRow {
    pub(crate) at: u64,
    pub(crate) holder: OpaqueId,
    pub(crate) gives: GrantGives,
    pub(crate) scope: Option<OpaqueId>,
    pub(crate) expiry: Option<Int>,
    pub(crate) budget: Option<Int>,
    pub(crate) taken: bool,
}

/// One thing a log the kernel runs holds, which is one record of its commit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Fact {
    PlatformIssuer {
        issuer: IssuerUrl,
        keys: KeySet,
    },
    Node {
        node: OpaqueId,
        certificate: NodeCertificate,
    },
    Tenant {
        tenant: TenantId,
        log: OpaqueId,
    },
    Claim {
        issuer: IssuerUrl,
        audience: Audience,
        tenant: TenantId,
        log: OpaqueId,
    },
    Binding(Binding),
    Person(Person),
    /// That this person's erasure committed: all that stays of their record.
    Erased {
        user: OpaqueId,
    },
    Erasures {
        first: OpaqueId,
        count: Int,
    },
    App(Registered),
    /// A change to a store outside every actor (S-LOG-04), a closed list that names and carries nothing.
    Change(OutsideChange),
    /// A proposal of a bundle, with the ref its app source pinned it from if one did (decision 190): the proposer's
    /// word, which gives nothing.
    Proposal {
        at: u64,
        bundle: BundleHash,
        parent: Parent,
        holder_epoch: u64,
        source: Option<PinnedSource>,
    },
    /// The end of the admission of the proposal at this position.
    AdmissionEnded {
        proposal: u64,
        ended: Ended,
    },
    Pointer {
        bundle: BundleHash,
        parent: Parent,
    },
    /// The app held at this position of its control actor's log, or served again (S-EVOLVE-15).
    Hold {
        at: u64,
        held: bool,
    },
    PendingDecision {
        at: u64,
        asked: Asked,
        record: OpaqueId,
    },
    Grant(GrantRow),
    /// The person who made the app, recorded in its control actor's log at this position (S-POLICY-09).
    Maker {
        at: u64,
        person: OpaqueId,
    },
    /// A change of the app its control actor's log decided at this position, which the tenant's log makes (C1), and for
    /// a delete, that it retires the app there (S-TENANT-09).
    Decided {
        at: u64,
        change: AppChange,
        retires: bool,
    },
    /// Where an actor's files stood in the store when an index's pass caught it up (S-READ-04).
    IndexPlace {
        actor: OpaqueId,
        epoch: u64,
        txid: u64,
    },
    /// The highest log position of a same-root actor observed completely with zero matching rows on a per-record-type
    /// index, so `X-Temper-Min-Position` does not stall on parent-without-child commits (S-LOG-03).
    IndexReached {
        actor: OpaqueId,
        position: u64,
    },
    /// The latest checkpoint an index's commit names: the position of a commit that holds every copy and every actor's
    /// place, as the index stood there (S-READ-04).
    IndexCheckpoint {
        at: u64,
    },
}

/// One of the kernel's own words for what its own logs hold, as a name. No app declares anything on these logs, and no
/// decision here keys on one of these from anything an app chose.
fn word_of(word: &str) -> Result<Name, InputError> {
    Name::parse(word)
}

/// What a record's fields hold, by each field's name.
fn fields_of<const N: usize>(pairs: [(&str, Value); N]) -> Result<Fields, InputError> {
    let mut fields = BTreeMap::new();
    for (word, value) in pairs {
        fields.insert(Name::parse(word)?, value);
    }
    Ok(fields)
}

fn number(value: u64) -> Value {
    Value::Int(Int::from_i128(i128::from(value)))
}

fn id_of_position(position: u64) -> Result<OpaqueId, InputError> {
    OpaqueId::parse(&position.to_string())
}

impl Fact {
    /// The type, the id and the fields of this fact's record.
    pub(crate) fn parts(&self) -> Result<(Name, OpaqueId, Fields), InputError> {
        let (kind, id, fields) = match self {
            Self::Change(change) => {
                let one = journaled(change)?;
                return Ok((one.record, one.id, one.fields));
            }
            Self::PlatformIssuer { issuer, keys } => (
                fact::PLATFORM_ISSUER,
                OpaqueId::parse(fact::PLATFORM_ISSUER)?,
                fields_of([(field::ISSUER, text_of(&issuer.0)), (field::KEYS, keys.value()?)])?,
            ),
            Self::Node { node, certificate } => (
                fact::NODE,
                node.clone(),
                fields_of([
                    (field::NODE, text_of(node)),
                    (field::CERTIFICATE, text_of(&certificate.0)),
                ])?,
            ),
            Self::Tenant { tenant, log } => (
                fact::TENANT,
                OpaqueId::parse(&tenant.as_value_text())?,
                fields_of([(field::TENANT, tenant_value(*tenant)), (field::LOG, text_of(log))])?,
            ),
            Self::Claim {
                issuer,
                audience,
                tenant,
                log,
            } => (
                fact::CLAIM,
                audience
                    .pair_id_with(issuer)
                    .map_err(|_| InputError::Malformed { reading: "a pair's id" })?,
                fields_of([
                    (field::ISSUER, text_of(&issuer.0)),
                    (field::AUDIENCE, text_of(&audience.0)),
                    (field::TENANT, tenant_value(*tenant)),
                    (field::LOG, text_of(log)),
                ])?,
            ),
            Self::Binding(binding) => (
                fact::BINDING,
                binding
                    .audience
                    .pair_id_with(&binding.issuer)
                    .map_err(|_| InputError::Malformed { reading: "a pair's id" })?,
                binding.fields()?,
            ),
            Self::Person(person) => (fact::IDENTITY, person.user.clone(), person.fields()?),
            Self::Erased { user } => (
                fact::IDENTITY,
                user.clone(),
                fields_of([
                    (field::USER, Value::User(user.clone())),
                    (field::ERASED, Value::Bool(true)),
                ])?,
            ),
            Self::Erasures { first, count } => (
                fact::ERASURES,
                first.clone(),
                fields_of([(field::ERASURES, Value::Int(count.clone()))])?,
            ),
            Self::App(app) => (fact::APP, OpaqueId::parse(&app.app.as_value_text())?, app.fields()?),
            Self::Proposal {
                at,
                bundle,
                parent,
                holder_epoch,
                source,
            } => {
                let mut fields = fields_of([
                    (BUNDLE, Value::Text(bundle.hex().into())),
                    (PARENT, Value::Text(parent.text().into())),
                    (HOLDER_EPOCH, number(*holder_epoch)),
                ])?;
                if let Some(source) = source {
                    fields.insert(Name::parse(SOURCE)?, Value::Text(source.text().into()));
                }
                (PROPOSAL, id_of_position(*at)?, fields)
            }
            Self::AdmissionEnded { proposal, ended } => (
                PROPOSAL,
                id_of_position(*proposal)?,
                match ended {
                    Ended::Refused(why) => fields_of([(REFUSED_WHY, Value::Text(why.text().into()))])?,
                    Ended::Admitted => fields_of([(ADMITTED, Value::Bool(true))])?,
                },
            ),
            Self::Pointer { bundle, parent } => (
                POINTER,
                OpaqueId::parse(POINTER)?,
                fields_of([
                    (BUNDLE, Value::Text(bundle.hex().into())),
                    (PARENT, Value::Text(parent.text().into())),
                ])?,
            ),
            Self::Hold { at, held } => {
                let fields = fields_of([(ON_HOLD, Value::Bool(*held))])?;
                (HOLD, id_of_position(*at)?, fields)
            }
            Self::PendingDecision { at, asked, record } => {
                let what = match asked {
                    Asked::Move { action } => (ASKED_MOVE, Value::Text(action.as_str().into())),
                    Asked::Read { record } => (ASKED_READ, Value::Text(record.as_str().into())),
                };
                (
                    PENDING_DECISION,
                    id_of_position(*at)?,
                    fields_of([what, (ASKED_OF, text_of(record))])?,
                )
            }
            Self::Grant(row) => (GRANT, id_of_position(row.at)?, row.fields()?),
            Self::Maker { at, person } => (
                MAKER,
                id_of_position(*at)?,
                fields_of([(PERSON, Value::User(person.clone()))])?,
            ),
            Self::Decided { at, change, retires } => {
                let what = (WHAT, Value::Text(change.name().as_str().into()));
                // A change that retires nothing keeps the row every release before wrote.
                let fields = if *retires {
                    fields_of([what, (RETIRES, Value::Bool(true))])?
                } else {
                    fields_of([what])?
                };
                (DECIDED, id_of_position(*at)?, fields)
            }
            Self::IndexPlace { actor, epoch, txid } => (
                index_word::PLACE,
                actor.clone(),
                fields_of([
                    (index_word::ACTOR, text_of(actor)),
                    (index_word::EPOCH, number(*epoch)),
                    (index_word::TXID, number(*txid)),
                ])?,
            ),
            Self::IndexReached { actor, position } => (
                index_word::REACHED,
                actor.clone(),
                fields_of([(index_word::ACTOR, text_of(actor)), (index_word::AT, number(*position))])?,
            ),
            Self::IndexCheckpoint { at } => (
                index_word::CHECKPOINT,
                OpaqueId::parse(index_word::CHECKPOINT)?,
                fields_of([(index_word::AT, number(*at))])?,
            ),
        };
        Ok((word_of(kind)?, id, fields))
    }
}

impl GrantRow {
    /// What a grant's row holds, which [`crate::control`] reads back by the same names.
    pub(crate) fn fields(&self) -> Result<Fields, InputError> {
        let mut fields = fields_of([(HOLDER, Value::User(self.holder.clone()))])?;
        let mut holds = |word: &str, value: Value| -> Result<(), InputError> {
            fields.insert(Name::parse(word)?, value);
            Ok(())
        };
        let named = |name: &Name| Value::Text(name.as_str().into());
        match &self.gives {
            GrantGives::Group(group) => holds(GROUP, named(group))?,
            GrantGives::Role(role) => holds(ROLE, named(role))?,
            GrantGives::Class(class) => holds(CLASS, named(class))?,
            GrantGives::KeyUse { module, destination } => {
                holds(KEY_OF_MODULE, named(module))?;
                holds(KEY_FOR_DESTINATION, named(destination))?;
            }
            GrantGives::Ownership => holds(OWNERSHIP, Value::Bool(true))?,
            GrantGives::Approver => holds(APPROVER, Value::Bool(true))?,
        }
        if let Some(scope) = &self.scope {
            holds(SCOPE, text_of(scope))?;
        }
        if let Some(expiry) = &self.expiry {
            holds(EXPIRY, Value::Time(Time(expiry.clone())))?;
        }
        if let Some(budget) = &self.budget {
            holds(USES, Value::Int(budget.clone()))?;
        }
        if self.taken {
            holds(TAKEN, Value::Bool(true))?;
        }
        Ok(fields)
    }
}

impl Binding {
    fn fields(&self) -> Result<Fields, InputError> {
        let mut fields = fields_of([
            (field::ISSUER, text_of(&self.issuer.0)),
            (field::AUDIENCE, text_of(&self.audience.0)),
            (field::KEYS, self.keys.value()?),
            (field::SIGNS_PEOPLE_IN, Value::Bool(self.signs_people_in)),
            (field::MANAGES_APPS, Value::Bool(self.manages_apps)),
        ])?;
        if let Some(kinds) = &self.agent_kinds {
            fields.insert(word_of(field::AGENT_KINDS)?, kinds.value());
        }
        if self.cap_required {
            fields.insert(word_of(field::CAP_REQUIRED)?, Value::Bool(true));
        }
        if let Some(roles) = &self.claimable_roles {
            fields.insert(word_of(field::CLAIMABLE_ROLES)?, roles.value());
        }
        if let Some(app) = self.app {
            fields.insert(word_of(field::APP)?, app_value(app));
        }
        Ok(fields)
    }
}

impl Person {
    fn fields(&self) -> Result<Fields, InputError> {
        let mut fields = fields_of([
            (field::USER, Value::User(self.user.clone())),
            (field::ISSUER, text_of(&self.issuer.0)),
        ])?;
        if let Some(sealed) = &self.sealed_subject {
            fields.insert(word_of(field::SEALED_SUBJECT)?, text_of(&sealed.0));
        }
        if let Some(first) = &self.first_id {
            fields.insert(word_of(field::FIRST_ID)?, Value::User(first.clone()));
        }
        if let Some(generation) = self.generation {
            fields.insert(word_of(field::GENERATION)?, number(generation));
        }
        if self.revoked {
            fields.insert(word_of(field::REVOKED)?, Value::Bool(true));
        }
        Ok(fields)
    }
}

impl Registered {
    fn fields(&self) -> Result<Fields, InputError> {
        let edges = self.imported_by.iter().map(|app| app_value(*app)).collect();
        let mut fields = fields_of([
            (field::APP, app_value(self.app)),
            (field::READABLE_NAME, text_of(&self.readable.0)),
            (field::INSTALLING_OWNER, Value::User(self.owner.clone())),
            (field::IMPORTED_BY, Value::List(edges)),
            (field::ACTORS, text_of(&self.actors)),
        ])?;
        if self.retired {
            fields.insert(word_of(field::RETIRED)?, Value::Bool(true));
        }
        Ok(fields)
    }
}
