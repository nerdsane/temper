use alloc::vec::Vec;

use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, FollowOn, GrantChange};
use temper_ir::kinds::expr::Expr;
use temper_ir::kinds::policy::{AppChange, AppPart, Decision, Grantable, ReadFields, Statement, What, Who};
use temper_ir::values::Name;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Power {
    Move { record: Name, action: Name },
    Read { record: Name, field: Name },
    ReadOfApp(AppPart),
    ChangeOfApp(AppChange),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Raises {
    pub action: Name,
    pub who: Who,
    pub gives: bool,
    pub what: Grantable,
    pub beyond: Option<Power>,
}

fn powers_of<'a>(app: &App, statement: &'a Statement) -> Vec<(Power, Option<&'a Expr>)> {
    let condition = statement.condition.as_ref();
    let powers: Vec<Power> = match &statement.what {
        What::Moves { record, actions } => actions
            .iter()
            .map(|one| Power::Move {
                record: record.0.clone(),
                action: one.0.clone(),
            })
            .collect(),
        What::Reads { record, fields } => {
            let fields: Vec<Name> = match fields {
                ReadFields::Only(named) => named.clone(),
                ReadFields::All => app
                    .record(&record.0)
                    .map(|declared| declared.fields.iter().map(|one| one.name.clone()).collect())
                    .unwrap_or_default(),
            };
            let read = |field| Power::Read {
                record: record.0.clone(),
                field,
            };
            fields.into_iter().map(read).collect()
        }
        What::ReadsOfApp(part) => alloc::vec![Power::ReadOfApp(*part)],
        What::ChangesOfApp(change) => alloc::vec![Power::ChangeOfApp(*change)],
    };
    powers.into_iter().map(|power| (power, condition)).collect()
}

fn said_of<'a>(app: &'a App, who: &Who, decision: Decision) -> Vec<(Power, Option<&'a Expr>)> {
    let statements = app.policy.statements.iter();
    let ones = statements.filter(|one| one.decision == decision && one.who == *who);
    ones.flat_map(|one| powers_of(app, one)).collect()
}

fn beyond(app: &App, who: &Who, grant: &Who) -> Option<Power> {
    let has = said_of(app, who, Decision::Permit);
    let taken_back = said_of(app, who, Decision::Forbid);
    let covered = |power: &Power, condition: Option<&Expr>| {
        let permitted = has
            .iter()
            .any(|(held, under)| held == power && (under.is_none() || *under == condition));
        permitted && !taken_back.iter().any(|(forbidden, _)| forbidden == power)
    };
    said_of(app, grant, Decision::Permit)
        .into_iter()
        .find(|(power, condition)| !covered(power, *condition))
        .map(|(power, _)| power)
}

fn lacks(app: &App, who: &Who, change: &GrantChange) -> Option<Option<Power>> {
    if *who == Who::Owners {
        return None;
    }
    let grant = match &change.what {
        Grantable::Group(group) => Who::Group(group.clone()),
        Grantable::Role(role) => Who::Role(role.clone()),
        Grantable::Ownership | Grantable::Approver => return Some(None),
        Grantable::ConsequenceClass(_) | Grantable::KeyUse { .. } => return change.gives.then_some(None),
    };
    if !change.gives || *who == grant {
        return None;
    }
    beyond(app, who, &grant).map(Some)
}

fn grants_of(action: &Action) -> impl Iterator<Item = &GrantChange> {
    action.follow_ons.iter().filter_map(|one| match one {
        FollowOn::Grant(change) => Some(&**change),
        FollowOn::Intent { .. }
        | FollowOn::Message { .. }
        | FollowOn::ToOtherApp(_)
        | FollowOn::ArmTimer { .. }
        | FollowOn::CancelTimer { .. }
        | FollowOn::OutsideCall { .. }
        | FollowOn::ModuleCall { .. }
        | FollowOn::Make { .. }
        | FollowOn::WhenLeft { .. }
        | FollowOn::WhenHolds { .. } => None,
    })
}

fn makers_of<'a>(app: &'a App, action: &'a Action) -> impl Iterator<Item = &'a Who> {
    let names_it = |statement: &&Statement| {
        statement.decision == Decision::Permit
            && matches!(&statement.what, What::Moves { record, actions }
                if record.0 == action.record && actions.iter().any(|one| one.0 == action.name))
    };
    app.policy.statements.iter().filter(names_it).map(|one| &one.who)
}

pub fn a_move_that_raises(app: &App) -> Option<Raises> {
    for action in &app.actions {
        for change in grants_of(action) {
            for who in makers_of(app, action) {
                if let Some(beyond) = lacks(app, who, change) {
                    return Some(Raises {
                        action: action.name.clone(),
                        who: who.clone(),
                        gives: change.gives,
                        what: change.what.clone(),
                        beyond,
                    });
                }
            }
        }
    }
    None
}
