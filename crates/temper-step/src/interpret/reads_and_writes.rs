use alloc::collections::BTreeSet;
use alloc::vec::Vec;

use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Effect, FollowOn, Target};
use temper_ir::kinds::expr::{BinaryOp, Expr, UnaryOp};
use temper_ir::values::Name;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reads {
    pub inputs: BTreeSet<Name>,
    pub fields: BTreeSet<(Name, Name)>,
    pub tables: BTreeSet<Name>,
    pub this_whole: bool,
    pub bound_whole: bool,
    pub stamp: bool,
}

impl Reads {
    pub fn of<'e>(exprs: impl IntoIterator<Item = &'e Expr>) -> Self {
        let mut reads = Reads::default();
        let mut waiting: Vec<&Expr> = exprs.into_iter().collect();
        while let Some(expr) = waiting.pop() {
            match expr {
                Expr::Field { of, record, field } => {
                    reads.fields.insert((record.clone(), field.clone()));
                    if !matches!(of.as_ref(), Expr::This | Expr::Bound(_)) {
                        waiting.push(of.as_ref());
                    }
                }
                Expr::Input(key) => {
                    reads.inputs.insert(key.clone());
                }
                Expr::Table(record) | Expr::NextTable(record) => {
                    reads.tables.insert(record.clone());
                }
                Expr::This => reads.this_whole = true,
                Expr::Bound(_) => reads.bound_whole = true,
                Expr::Stamp { .. } => reads.stamp = true,
                Expr::Literal(_)
                | Expr::OwnId
                | Expr::Sender
                | Expr::Context(_)
                | Expr::CausedBy(_)
                | Expr::CallerIs(_)
                | Expr::AgentKindIs(_)
                | Expr::Unary(..)
                | Expr::Binary(..)
                | Expr::Many(..)
                | Expr::If { .. }
                | Expr::MakeRecord(_)
                | Expr::With { .. }
                | Expr::MakeMap(_)
                | Expr::Put { .. }
                | Expr::Variant { .. }
                | Expr::Match { .. }
                | Expr::Bind { .. }
                | Expr::Fold { .. }
                | Expr::Format { .. }
                | Expr::CronNext { .. }
                | Expr::Digest(_)
                | Expr::Calendar { .. } => waiting.extend(expr.parts()),
            }
        }
        reads
    }
}

pub fn is_literal(expr: &Expr) -> bool {
    matches!(expr, Expr::Literal(_))
}

/// A lookup by key, `table.get(key)`'s operator.
pub const fn is_lookup(op: BinaryOp) -> bool {
    matches!(op, BinaryOp::Get)
}

/// The parent of an id, `parent_of(v.id)`'s operator.
pub const fn is_parent_of(op: UnaryOp) -> bool {
    matches!(op, UnaryOp::ParentOf)
}

/// A child's id under the moving record's own, `child_id(v.id, part)`, the one id the one loader lets a spawn take
/// (S-COMMIT-04).
pub fn is_own_child_id(expr: &Expr) -> bool {
    matches!(expr, Expr::Binary(BinaryOp::ChildId, of, _) if matches!(of.as_ref(), Expr::This))
}

/// The id of the move's own record's parent, which only the kernel reads: the key of a lookup of the parent's table, or
/// an intent's target, in a move of a child type (S-IR-04, decision 204 (c)).
pub fn is_the_parent_id(expr: &Expr) -> bool {
    matches!(expr, Expr::Unary(op, of) if is_parent_of(*op) && matches!(of.as_ref(), Expr::OwnId))
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ActionParts<'a> {
    pub guards: Vec<&'a Expr>,
    pub sets: Vec<((Name, Name), &'a Expr)>,
    pub sets_own: BTreeSet<Name>,
    pub spawns: Vec<(Name, BTreeSet<Name>)>,
    pub picks: Vec<&'a Expr>,
    pub follow_ons: Vec<&'a Expr>,
}

impl<'a> ActionParts<'a> {
    pub fn of(action: &'a Action) -> Self {
        let mut parts = ActionParts {
            guards: action.guard.iter().map(|link| &link.condition).collect(),
            ..ActionParts::default()
        };
        for effect in &action.effects {
            match effect {
                Effect::Set {
                    on: Target::This,
                    field,
                    value,
                } => {
                    parts.sets.push(((action.record.clone(), field.clone()), value));
                    parts.sets_own.insert(field.clone());
                }
                Effect::Set {
                    on: Target::Child { record, id },
                    field,
                    value,
                } => {
                    parts.sets.push(((record.clone(), field.clone()), value));
                    parts.picks.push(id);
                }
                Effect::Spawn { record, id, fields } => {
                    parts.picks.push(id);
                    for (field, value) in fields.iter() {
                        parts.sets.push(((record.clone(), field.clone()), value));
                    }
                    parts.spawns.push((record.clone(), fields.keys().cloned().collect()));
                }
            }
        }
        parts.follow_ons = action.follow_ons.iter().flat_map(follow_on_exprs).collect();
        parts
    }
}

fn target_exprs(on: &Target) -> Vec<&Expr> {
    match on {
        Target::This => Vec::new(),
        Target::Child { id, .. } => Vec::from([id]),
    }
}

pub fn follow_on_exprs(follow_on: &FollowOn) -> Vec<&Expr> {
    match follow_on {
        FollowOn::Intent { on, input, .. } => {
            let mut all = target_exprs(on);
            all.extend(input.iter().map(|(_, value)| value));
            all
        }
        FollowOn::Message { to, input, .. } => {
            let mut all = Vec::from([to]);
            all.extend(input.iter().map(|(_, value)| value));
            all
        }
        FollowOn::ToOtherApp(message) => {
            let mut all: Vec<&Expr> = message.foreign_id.iter().collect();
            all.extend(message.input.iter().map(|(_, value)| value));
            all
        }
        FollowOn::ArmTimer { input, .. } => input.iter().map(|(_, value)| value).collect(),
        FollowOn::CancelTimer { .. } => Vec::new(),
        FollowOn::OutsideCall { request, .. } => Vec::from([request]),
        FollowOn::ModuleCall { input, .. } => Vec::from([input]),
        FollowOn::Grant(change) => {
            let mut all = Vec::from([&change.holder]);
            all.extend(change.scope.iter().chain(&change.expiry).chain(&change.budget));
            all
        }
        FollowOn::Make { id, input, .. } => {
            let mut all: Vec<&Expr> = id.iter().collect();
            all.extend(input.iter().map(|(_, value)| value));
            all
        }
        FollowOn::WhenLeft { .. } => Vec::new(),
        FollowOn::WhenHolds { of, .. } => Vec::from([of]),
    }
}

pub fn outside_destinations(app: &App) -> BTreeSet<&Name> {
    let follow_ons = app.actions.iter().flat_map(|action| &action.follow_ons);
    follow_ons
        .filter_map(|follow_on| match follow_on {
            FollowOn::OutsideCall { destination, .. } => Some(destination),
            _ => None,
        })
        .collect()
}

pub fn calls_out(app: &App) -> bool {
    !outside_destinations(app).is_empty()
}
