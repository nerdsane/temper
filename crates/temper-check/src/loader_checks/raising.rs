//! The raising proof (S-POLICY-03): no move lets a principal give itself or anyone else a role, group or grant that
//! policy does not allow that principal to grant, and admission refuses a bundle when this can't be shown.
//!
//! An action gives or takes a grant only by the library's follow-on, and what it gives is a name in the IR, so an input
//! can't choose it. A move of any cause runs only under a permit of its own, so who can make a giving move is exactly
//! who its action's permits name, and this reads each of those.
//!
//! A statement says who may do what, and the policy has no other word for who may grant. So a permit on a giving move
//! lets its principal grant only what that principal already has the use of, which is what stops a member adding a
//! member to a group above them, and two members raising each other. A principal controls a grant when one of these
//! holds:
//!
//! - it is an owner, who answers for all the app declares;
//! - it holds that group or role itself, and is passing it on;
//! - the same statements that say what the group or role lets its holders do also say it of this principal, under no
//!   narrower condition, and no forbid takes it back.
//!
//! Ownership, the approver, a consequence class and a key's use say what they give nowhere in the statements, so only
//! an owner controls those, and the same goes for taking ownership or the approver (S-POLICY-09, S-POLICY-10).
//!
//! It reads only the typed lists, and so holds in every state, reachable or not. Where it can't tell, as with a permit
//! under another condition than the one it would have to cover, that counts as raising: an undecided proof refuses the
//! bundle as a failed one does.

use alloc::vec::Vec;

use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, FollowOn, GrantChange};
use temper_ir::kinds::expr::Expr;
use temper_ir::kinds::policy::{AppChange, AppPart, Decision, Grantable, ReadFields, Statement, What, Who};
use temper_ir::values::Name;

/// The least a statement can let a principal do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Power {
    /// A move, by its record type and its name (S-IR-05).
    Move {
        record: Name,
        action: Name,
    },
    Read {
        record: Name,
        field: Name,
    },
    ReadOfApp(AppPart),
    ChangeOfApp(AppChange),
}

/// A move that raises, for the refusal to show: this action's move, which a statement lets this principal make, gives
/// or takes this grant, and it does not control that.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Raises {
    pub action: Name,
    pub who: Who,
    pub gives: bool,
    pub what: Grantable,
    /// What the grant would let its holder do that no statement says of this principal, where the statements say
    /// anything of the grant at all.
    pub beyond: Option<Power>,
}

/// Each least thing this statement lets its principal do, with the condition it holds under.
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

/// What this decision's statements say of this principal.
fn said_of<'a>(app: &'a App, who: &Who, decision: Decision) -> Vec<(Power, Option<&'a Expr>)> {
    let statements = app.policy.statements.iter();
    let ones = statements.filter(|one| one.decision == decision && one.who == *who);
    ones.flat_map(|one| powers_of(app, one)).collect()
}

/// The first thing a holder of this group or role may do that this principal can't be shown to.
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

/// Whether this principal controls this grant, and if not, why not.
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

/// Who a permit lets make a move of this action.
fn makers_of<'a>(app: &'a App, action: &'a Action) -> impl Iterator<Item = &'a Who> {
    let names_it = |statement: &&Statement| {
        statement.decision == Decision::Permit
            && matches!(&statement.what, What::Moves { record, actions }
                if record.0 == action.record && actions.iter().any(|one| one.0 == action.name))
    };
    app.policy.statements.iter().filter(names_it).map(|one| &one.who)
}

/// The first move of this app that raises anyone, if one does. An app with none is what admission asks for.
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
