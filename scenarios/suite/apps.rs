//! The apps a storm loads, each through production's one loader as an author's file is. The first is a fixture: the
//! counter checks/admission-binary runs through admission, a keyed write on one record (`bump`) among its moves.
use temper_check::loader::{BundleFile, generate_marked_part, load};
use temper_check::loader_checks::Ceilings;
use temper_ir::hash::sha256;
use temper_ir::kinds::App;
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::limits::DESTINATION_DEADLINE_CEILING;
use temper_ir::values::{Int, Name, OpaqueId, Value};
use temper_kernel::commit::{MoveRequest, Serving};
use temper_kernel::served::HeldBundle;
use temper_sim::Request;

/// The counter's text, as its author's file has it, its marked part left for the generator.
const COUNTER: &str = include_str!("../../checks/admission-binary/app.qnt");

/// An app a storm can load, as the one loader made it and as a node holds it.
pub struct Loaded {
    pub app: App,
    pub bundle: HeldBundle,
    /// The hash of the bundle it is served under.
    pub hash: String,
}

/// The counter, through the real generator and the one loader.
pub fn counter() -> Result<Loaded, String> {
    let text = generate_marked_part(COUNTER).map_err(|why| format!("the generator refused the counter: {why:?}"))?;
    let files = [BundleFile {
        path: "counter.qnt".to_owned(),
        text,
    }];
    let ceilings = Ceilings {
        destination_deadline: DESTINATION_DEADLINE_CEILING.value(),
    };
    let admitted = load(&files, &ceilings).map_err(|why| format!("the one loader refused the counter: {why:?}"))?;
    let hash: String = sha256(COUNTER.as_bytes())
        .0
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let serving = Serving {
        bundle: hash.clone(),
        control_position: 0,
    };
    Ok(Loaded {
        bundle: HeldBundle::of(admitted.ir.clone(), serving),
        app: admitted.ir,
        hash,
    })
}

/// The one person a storm's callers act as.
fn person() -> Principal {
    let person = OpaqueId::new("person-1".to_owned());
    Principal::verified(CallerKind::Person, person.clone(), Some(person))
}

/// A move of the counter's record under this id, as a caller sends it under its own key: the actor is the record's.
pub fn counter_move(record: &str, action: &str, input: Vec<(String, Value)>, key: &str) -> Result<Request, String> {
    let request = MoveRequest {
        action: Name::parse(action).map_err(|why| format!("no action {action}: {why:?}"))?,
        record: OpaqueId::new(record.to_owned()),
        input,
        principal: person(),
        key: key.to_owned(),
        trace_context: format!("trace of {key}").into_bytes(),
        platform_positions: vec![],
    };
    let body = request
        .to_bytes()
        .map_err(|why| format!("a counter move has no form: {why:?}"))?;
    Ok(Request {
        actor: record.to_owned(),
        body,
    })
}

/// A whole number, as a move's input holds one.
#[must_use]
pub fn int(n: i128) -> Value {
    Value::Int(Int::from_i128(n))
}
