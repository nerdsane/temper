//! The apps a storm loads, each through production's one loader as an author's file is: the suite's own fixtures, the
//! counter checks/admission-binary runs through admission (a keyed write on one record, `bump`, among its moves) and a
//! relay (relay.qnt: a message to the record its input names). Each tenant of a storm holds one of each, under its own
//! app's scope, as a node is started with an app's bundles.
use temper_check::loader::{BundleFile, generate_marked_part, load};
use temper_check::loader_checks::Ceilings;
use std::sync::OnceLock;
use temper_check::gate::bundle_hash;
use temper_ir::encoding::value_to_ir_bytes;
use temper_ir::limits::{DepthLeft, RECURSION};
use temper_kernel::scope::{AppScope, ScopeHandle};
use temper_ir::kinds::App;
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::limits::DESTINATION_DEADLINE_CEILING;
use temper_ir::values::{Int, Name, OpaqueId, Value};
use temper_kernel::claims::name_at_the_door;
use temper_kernel::commit::{MoveRequest, Serving};
use temper_kernel::control::CONTROL_ACTOR;
use temper_kernel::served::HeldBundle;
use temper_sim::Request;

/// The counter's text, as its author's file has it, its marked part left for the generator.
const COUNTER: &str = include_str!("../../../checks/admission-binary/app.qnt");
/// The relay's text.
const RELAY: &str = include_str!("relay.qnt");

/// An app a storm can load, as the one loader made it and as a node holds it.
pub struct Loaded {
    pub app: App,
    pub bundle: HeldBundle,
    /// The hash of the bundle it is served under, as production hashes a bundle's bytes.
    pub hash: String,
    /// The bundle's bytes as its author proposes them: its text, its marked part written.
    pub written: String,
}

/// The counter, through the real generator and the one loader.
pub fn counter() -> Result<Loaded, String> {
    loaded("counter.qnt", COUNTER)
}

/// The relay, through the real generator and the one loader.
pub fn relay() -> Result<Loaded, String> {
    loaded("relay.qnt", RELAY)
}

/// An app's text, through the real generator and the one loader, held as a node holds it before any deploy.
fn loaded(path: &str, text: &str) -> Result<Loaded, String> {
    let written = generate_marked_part(text).map_err(|why| format!("the generator refused {path}: {why:?}"))?;
    let files = [BundleFile {
        path: path.to_owned(),
        text: written,
    }];
    let ceilings = Ceilings {
        destination_deadline: DESTINATION_DEADLINE_CEILING.value(),
    };
    let admitted = load(&files, &ceilings).map_err(|why| format!("the one loader refused {path}: {why:?}"))?;
    let hash = bundle_hash(files[0].text.as_bytes());
    let serving = Serving {
        bundle: hash.clone(),
        control_position: 0,
    };
    Ok(Loaded {
        bundle: HeldBundle::of(admitted.ir.clone(), serving),
        app: admitted.ir,
        hash,
        written: files[0].text.clone(),
    })
}

/// What a node's program finds in admission's store for a bundle it was not started with: the IR the one loader made of
/// each of the suite's apps, as the IR's one encoder writes it, by the hash of the bundle it was admitted from.
pub fn stored(_at: &str, _app: &ScopeHandle<AppScope>, bundle: &str) -> Option<Vec<u8>> {
    static HELD: OnceLock<Vec<(String, Vec<u8>)>> = OnceLock::new();
    let held = HELD.get_or_init(|| {
        let depth = || DepthLeft::of(RECURSION);
        [counter(), relay()]
            .into_iter()
            .flatten()
            .filter_map(|loaded| {
                let bytes = value_to_ir_bytes(&loaded.app, depth(), depth()).ok()?;
                Some((loaded.hash, bytes.as_slice().to_vec()))
            })
            .collect()
    });
    held.iter().find(|(hash, _)| hash == bundle).map(|(_, bytes)| bytes.clone())
}

/// An app's place: the tenant and the app it is, as a node's runtime names scope its actors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    pub tenant: u128,
    pub app: u128,
}

impl Place {
    /// The runtime name of this app's actor of this name, as a host scopes it.
    #[must_use]
    pub fn actor(self, name: &str) -> String {
        format!("t{:032x}-a{:032x}-{name}", self.tenant, self.app)
    }

    /// The runtime name of this app's control actor.
    #[must_use]
    pub fn control(self) -> String {
        self.actor(CONTROL_ACTOR)
    }

    /// The runtime name of the actor of this record of this type, as the door names it (S-COMMIT-04).
    #[must_use]
    pub fn record(self, set: &str, id: &str) -> String {
        Name::parse(set).map_or_else(|_| self.actor(id), |set| self.actor(&name_at_the_door(&set, id)))
    }
}

/// Who a caller is, as the door verified it: a person of this tenant, or now and then another kind of caller, which an
/// app's policy may refuse.
#[must_use]
pub fn caller(tenant: u128, kind: CallerKind) -> Principal {
    let id = OpaqueId::new(format!("{}-of-t{tenant}", kind_word(kind)));
    let person = matches!(kind, CallerKind::Person | CallerKind::AgentForPerson).then(|| id.clone());
    Principal::verified(kind, id, person)
}

/// A word for a kind of caller, in its id.
const fn kind_word(kind: CallerKind) -> &'static str {
    match kind {
        CallerKind::Person => "person",
        CallerKind::AgentForPerson => "agent",
        CallerKind::App => "app",
        CallerKind::Anonymous => "anonymous",
        CallerKind::Platform => "platform",
    }
}

/// A move of a record of this type under this id, in this app, by this caller, under its own key.
pub fn a_move(
    place: Place,
    (set, record): (&str, &str),
    (action, input): (&str, Vec<(String, Value)>),
    principal: Principal,
    key: &str,
) -> Result<Request, String> {
    let request = MoveRequest {
        action: Name::parse(action).map_err(|why| format!("no action {action}: {why:?}"))?,
        record: OpaqueId::new(record.to_owned()),
        input,
        principal,
        key: key.to_owned(),
        trace_context: format!("trace of {key}").into_bytes(),
        platform_positions: vec![],
    };
    let body = request
        .to_bytes()
        .map_err(|why| format!("a move has no form: {why:?}"))?;
    Ok(Request {
        actor: place.record(set, record),
        body,
    })
}

/// A record's id, of this type, as a move's input names one: `None` if the type is no name.
#[must_use]
pub fn id(set: &str, record: &str) -> Option<Value> {
    Some(Value::Id {
        record: Name::parse(set).ok()?,
        id: OpaqueId::new(record.to_owned()),
    })
}

/// A whole number, as a move's input holds one.
#[must_use]
pub fn int(n: i128) -> Value {
    Value::Int(Int::from_i128(n))
}
