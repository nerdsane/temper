//! What a check's fixture machine runs under, now that a machine with no authorizer moves nothing (S-AUTH-04): the one
//! authorizer, over the app it serves, with a statement that lets every caller make every move of the app. Policy is not
//! what these fixtures are about, so it decides nothing they assert, and their moves still go through it.
use temper_ir::kinds::App;
use temper_ir::kinds::policy::{ActionRef, Decision, Policy, RecordRef, Statement, What, Who};
use temper_ir::kinds::principal::CallerKind;
use temper_ir::limits::POLICY_WORK;
use temper_kernel::commit::{MoveMachine, Serving};
use temper_kernel::policy::Authority;
use temper_policy::CedarAuthorizer;
use temper_step::TransitionTable;

const EVERY_CALLER: [CallerKind; 5] = [
    CallerKind::Person,
    CallerKind::AgentForPerson,
    CallerKind::App,
    CallerKind::Platform,
    CallerKind::Anonymous,
];

fn every_move_permitted(app: &App) -> Policy {
    let mut statements = Vec::new();
    for action in &app.actions {
        for caller in EVERY_CALLER {
            statements.push(Statement {
                decision: Decision::Permit,
                who: Who::Caller(caller),
                what: What::Moves {
                    record: RecordRef(action.record.clone()),
                    actions: vec![ActionRef(action.name.clone())],
                },
                condition: None,
            });
        }
    }
    Policy {
        groups: Vec::new(),
        roles: Vec::new(),
        statements,
    }
}

/// The one kernel machine serving this table, its moves going through the one authorizer.
pub fn with_authorizer(table: TransitionTable, serving: Serving) -> MoveMachine {
    let mut app = table.app().clone();
    app.policy = every_move_permitted(&app);
    let authorizer = CedarAuthorizer::new(&app, POLICY_WORK.value());
    MoveMachine::new(TransitionTable::new(app), serving).under_policy(Box::new(authorizer), Authority::default())
}
