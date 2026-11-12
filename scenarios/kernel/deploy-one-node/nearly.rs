//! A record whose actors' own names begin as the control actor's does, for the scenario that holds an actor is the
//! control actor only by its whole name. A node's door names an app record's actor by the record's type and its id
//! (S-COMMIT-04, decision 135, DST-FINDINGS 129 and 171), and no real request or send reaches one by its bare id, so
//! only a record of such a name gives an actor whose own name begins with `control`. Every bundle the node holds of the
//! first app declares it beside `deploying`'s order, as `deploying::held` holds them.
use super::deploying::{
    APP, CONVERTED, CONVERTING, FIRST, NEVER, NoMore, OTHER_APP, Run, SECOND, THIRD, a_person, actor_of, app,
    control_of, held, name, on_one_node,
};
use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Effect, Sources, Target};
use temper_ir::kinds::converter::Converter;
use temper_ir::kinds::expr::Expr;
use temper_ir::kinds::policy::{ActionRef, Decision, RecordRef, Statement, What, Who};
use temper_ir::kinds::principal::CallerKind;
use temper_ir::kinds::record::{Field, Record};
use temper_ir::schema::InputSchema;
use temper_ir::values::{OpaqueId, Type, Value};
use temper_kernel::claims::name_at_the_door;
use temper_kernel::commit::{CommitRecord, MoveReply, MoveRequest, Serving};
use temper_kernel::served::HeldBundle;
use temper_sim::{Failure, Options};

/// The record whose actors' names begin as the control actor's does: the door names one of id `o0` `controlled-o0`.
const NEARLY: &str = "controlled";
const OPEN: &str = "OpenNearly";
const TOUCH: &str = "TouchNearly";

fn field(called: &str, ty: Type) -> Field {
    Field {
        name: name(called),
        ty,
        index: false,
        server_derived: false,
        personal_to: None,
        initial: None,
        elements_owned_by: None,
        third_party: None,
        short_lived: None,
        sentence: None,
    }
}

fn set(called: &str, value: Expr) -> Effect {
    Effect::Set {
        on: Target::This,
        field: name(called),
        value,
    }
}

/// The first app's bundle of this name, as `deploying::app` makes it, with the nearly named record beside the order: it
/// opens and is touched as an order is, and each of its moves says which bundle it ran under.
fn with_nearly(bundle: &str, converters: Vec<Converter>) -> App {
    let mut app = app(bundle, converters);
    let open = Type::Sum([(name("Open"), None)].into());
    let moved = |called: &str, sources, mut effects: Vec<Effect>| {
        effects.push(set("served_by", Expr::Literal(Value::Text(bundle.into()))));
        Action {
            name: name(called),
            record: name(NEARLY),
            sources,
            input: InputSchema { keys: vec![] },
            guard: vec![],
            effects,
            follow_ons: vec![],
            published: false,
            sentence: None,
        }
    };
    let opened = Expr::Variant {
        name: name("Open"),
        payload: None,
    };
    let actions = vec![
        moved(OPEN, Sources::Absent, vec![set("status", opened)]),
        moved(TOUCH, Sources::Statuses([name("Open")].into_iter().collect()), vec![]),
    ];
    app.policy.statements.push(Statement {
        decision: Decision::Permit,
        who: Who::Caller(CallerKind::Person),
        what: What::Moves {
            record: RecordRef(name(NEARLY)),
            actions: actions.iter().map(|action| ActionRef(action.name.clone())).collect(),
        },
        condition: None,
    });
    app.records.push(Record {
        name: name(NEARLY),
        fields: vec![field("status", open), field("served_by", Type::Text)],
        status: name("status"),
        status_sentences: Default::default(),
        superstates: vec![],
        alternate_ids: vec![],
        parent: None,
    });
    app.actions.extend(actions);
    app
}

/// What the node holds of the first app: `deploying::held`'s bundles, each with the nearly named record too.
fn held_with_nearly() -> HeldBundle {
    let serving = Serving {
        bundle: FIRST.to_owned(),
        control_position: 0,
    };
    let converter = Converter {
        record: name("Order"),
        from_version: FIRST.as_bytes().to_vec(),
        fields: [(name("label"), Expr::Literal(Value::Text(CONVERTED.into())))]
            .into_iter()
            .collect(),
    };
    HeldBundle::of(with_nearly(FIRST, vec![]), serving)
        .also_holds(SECOND, with_nearly(SECOND, vec![]))
        .also_holds(THIRD, with_nearly(THIRD, vec![]))
        .also_holds(NEVER, with_nearly(NEVER, vec![]))
        .also_holds(CONVERTING, with_nearly(CONVERTING, vec![converter]))
}

/// One node, as `deploying::on_one_node` has it with no steps under faults, whose first app also declares the nearly
/// named record.
pub fn on_one_node_with_nearly() -> Options {
    let mut options = on_one_node(0);
    options.apps = vec![(control_of(APP), held_with_nearly()), (control_of(OTHER_APP), held())];
    options
}

/// The first app's actor of the nearly named record of this id, as a node's door names it.
pub fn nearly(id: &str) -> String {
    actor_of(APP, &name_at_the_door(&name(NEARLY), id))
}

fn move_body(action: &str, id: &str, key: &str) -> Vec<u8> {
    MoveRequest {
        set: name(NEARLY),
        action: name(action),
        record: OpaqueId::new(id.to_owned()),
        input: vec![],
        principal: a_person(),
        key: key.to_owned(),
        trace_context: vec![],
        platform_positions: vec![],
    }
    .to_bytes()
    .expect("a move of this app has a form")
}

/// This move on the nearly named record of this id, which must commit, and the row it committed.
fn commits(run: &mut Run<NoMore>, action: &str, id: &str) -> Result<CommitRecord, Failure> {
    let actor = nearly(id);
    let key = run.key();
    let reply = run.ask_again(&actor, &move_body(action, id, &key))?;
    let position = match MoveReply::from_bytes(&reply) {
        Ok(MoveReply::Applied { position }) => position,
        other => return run.fail(format!("{action} on {actor} did not commit: it answered {other:?}")),
    };
    let log = run.log(&actor)?;
    match log.into_iter().find(|commit| commit.position == position) {
        Some(commit) => Ok(commit),
        None => run.fail(format!(
            "{action} on {actor} answered position {position}, and no such row"
        )),
    }
}

/// The nearly named record of this id opens, and a move on it runs, each under this bundle with its table, as one on
/// any order does.
pub fn opens_and_runs_under(run: &mut Run<NoMore>, id: &str, bundle: &str) -> Result<(), Failure> {
    for action in [OPEN, TOUCH] {
        let commit = commits(run, action, id)?;
        let served = commit
            .written
            .iter()
            .find(|one| one.record == name(NEARLY))
            .and_then(|one| match one.fields.get(&name("served_by")) {
                Some(Value::Text(text)) => Some(text.as_str()),
                _ => None,
            });
        if commit.bundle != bundle || served != Some(bundle) {
            return run.fail(format!(
                "{action} on {} ran under {} with the table of {served:?}, and it must run under {bundle}",
                nearly(id),
                commit.bundle
            ));
        }
    }
    Ok(())
}
