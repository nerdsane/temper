use alloc::collections::BTreeSet;
use alloc::vec::Vec;

use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Effect, FollowOn, Target};
use temper_ir::kinds::expr::{BinaryOp, BindOp, Expr, ManyOp, UnaryOp};
use temper_ir::limits::{DepthLeft, RECURSION};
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

fn bound_may_hold_row(env: &[(Name, bool)], name: &Name) -> bool {
    // Unknown (unbound) variables stay conservative so the analysis stays sound.
    env.iter()
        .rev()
        .find(|(bound, _)| bound == name)
        .is_none_or(|(_, holds_row)| *holds_row)
}

/// Could evaluating `expr` yield a stored record row (or a composite value containing one)?
/// Conservative: returns `true` whenever a value could hold a row or recursion depth runs out.
fn may_hold_row(expr: &Expr, env: &mut Vec<(Name, bool)>, depth: DepthLeft) -> bool {
    let Ok(below) = depth.deeper() else {
        return true;
    };
    match expr {
        Expr::This | Expr::Table(_) | Expr::NextTable(_) => true,
        Expr::Bound(name) => bound_may_hold_row(env, name),
        Expr::Literal(_)
        | Expr::OwnId
        | Expr::Sender
        | Expr::Input(_)
        | Expr::Context(_)
        | Expr::CausedBy(_)
        | Expr::CallerIs(_)
        | Expr::AgentKindIs(_)
        | Expr::Field { .. }
        | Expr::Stamp { .. }
        | Expr::Format { .. }
        | Expr::CronNext { .. }
        | Expr::Digest(_)
        | Expr::Calendar { .. } => false,
        Expr::Unary(op, inner) => match op {
            UnaryOp::Head | UnaryOp::Tail => may_hold_row(inner, env, below.child()),
            UnaryOp::Keys => {
                !matches!(inner.as_ref(), Expr::Table(_) | Expr::NextTable(_))
                    && may_hold_row(inner, env, below.child())
            }
            UnaryOp::Not
            | UnaryOp::Negate
            | UnaryOp::Size
            | UnaryOp::Length
            | UnaryOp::PersonOf
            | UnaryOp::ParentOf => false,
        },
        Expr::Binary(op, left, right) => match op {
            BinaryOp::Union | BinaryOp::Intersection | BinaryOp::Difference | BinaryOp::Append | BinaryOp::Concat => {
                may_hold_row(left, env, below.child()) || may_hold_row(right, env, below.child())
            }
            BinaryOp::At | BinaryOp::Get => may_hold_row(left, env, below.child()),
            BinaryOp::Implies
            | BinaryOp::Iff
            | BinaryOp::Equal
            | BinaryOp::NotEqual
            | BinaryOp::Add
            | BinaryOp::Subtract
            | BinaryOp::Multiply
            | BinaryOp::Divide
            | BinaryOp::Remainder
            | BinaryOp::Less
            | BinaryOp::LessOrEqual
            | BinaryOp::Greater
            | BinaryOp::GreaterOrEqual
            | BinaryOp::TimePlus
            | BinaryOp::TimeBetween
            | BinaryOp::Contains
            | BinaryOp::IsSubset
            | BinaryOp::ChildId => false,
        },
        Expr::Many(op, items) => match op {
            ManyOp::And | ManyOp::Or => false,
            ManyOp::MakeSet | ManyOp::MakeList => items.iter().any(|item| may_hold_row(item, env, below.child())),
        },
        Expr::If { then, otherwise, .. } => {
            may_hold_row(then, env, below.child()) || may_hold_row(otherwise, env, below.child())
        }
        Expr::MakeRecord(fields) => fields
            .entries()
            .iter()
            .any(|(_, value)| may_hold_row(value, env, below.child())),
        Expr::With { of, value, .. } => may_hold_row(of, env, below.child()) || may_hold_row(value, env, below.child()),
        Expr::MakeMap(entries) => entries
            .iter()
            .any(|(key, value)| may_hold_row(key, env, below.child()) || may_hold_row(value, env, below.child())),
        Expr::Put { map, key, value } => {
            may_hold_row(map, env, below.child())
                || may_hold_row(key, env, below.child())
                || may_hold_row(value, env, below.child())
        }
        Expr::Variant { payload, .. } => payload
            .as_deref()
            .is_some_and(|inner| may_hold_row(inner, env, below.child())),
        Expr::Match { on, arms } => {
            let on_row = may_hold_row(on, env, below.child());
            for arm in arms {
                if let Some(bound) = &arm.bound {
                    env.push((bound.clone(), on_row));
                }
                let arm_row = may_hold_row(&arm.body, env, below.child());
                if arm.bound.is_some() {
                    env.pop();
                }
                if arm_row {
                    return true;
                }
            }
            false
        }
        Expr::Bind { op, over, bound, body } => match op {
            BindOp::ForAll | BindOp::Exists => false,
            BindOp::Filter => may_hold_row(over, env, below.child()),
            BindOp::Transform => {
                let item_row = may_hold_row(over, env, below.child());
                env.push((bound.clone(), item_row));
                let out_row = may_hold_row(body, env, below.child());
                env.pop();
                out_row
            }
        },
        Expr::Fold {
            over,
            start,
            total,
            bound,
            body,
        } => {
            let item_row = may_hold_row(over, env, below.child());
            if may_hold_row(start, env, below.child()) {
                return true;
            }
            env.push((total.clone(), false));
            env.push((bound.clone(), item_row));
            let body_row = may_hold_row(body, env, below.child());
            env.pop();
            env.pop();
            body_row
        }
    }
}

fn collect_reads(expr: &Expr, env: &mut Vec<(Name, bool)>, reads: &mut Reads, depth: DepthLeft) {
    let Ok(below) = depth.deeper() else {
        // Unreachable on any loaded app: loader_checks.rs:341, 356-360 refuses expressions deeper than RECURSION.
        reads.bound_whole = true;
        return;
    };
    match expr {
        Expr::Field { of, record, field } => {
            reads.fields.insert((record.clone(), field.clone()));
            if !matches!(of.as_ref(), Expr::This | Expr::Bound(_)) {
                collect_reads(of, env, reads, below.child());
            }
        }
        Expr::Input(key) => {
            reads.inputs.insert(key.clone());
        }
        Expr::Table(record) | Expr::NextTable(record) => {
            reads.tables.insert(record.clone());
        }
        Expr::This => reads.this_whole = true,
        Expr::Bound(name) => {
            if bound_may_hold_row(env, name) {
                reads.bound_whole = true;
            }
        }
        Expr::Stamp { of, .. } => {
            reads.stamp = true;
            collect_reads(of, env, reads, below.child());
        }
        Expr::Bind { over, bound, body, .. } => {
            collect_reads(over, env, reads, below.child());
            let item_row = may_hold_row(over, env, below.child());
            env.push((bound.clone(), item_row));
            collect_reads(body, env, reads, below.child());
            env.pop();
        }
        Expr::Fold {
            over,
            start,
            total,
            bound,
            body,
        } => {
            collect_reads(over, env, reads, below.child());
            collect_reads(start, env, reads, below.child());
            let item_row = may_hold_row(over, env, below.child());
            let total_row = if may_hold_row(start, env, below.child()) {
                true
            } else {
                env.push((total.clone(), false));
                env.push((bound.clone(), item_row));
                let body_row = may_hold_row(body, env, below.child());
                env.pop();
                env.pop();
                body_row
            };
            let (total_holds, item_holds) = if total == bound {
                (total_row || item_row, total_row || item_row)
            } else {
                (total_row, item_row)
            };
            env.push((total.clone(), total_holds));
            env.push((bound.clone(), item_holds));
            collect_reads(body, env, reads, below.child());
            env.pop();
            env.pop();
        }
        Expr::Match { on, arms } => {
            collect_reads(on, env, reads, below.child());
            let on_row = may_hold_row(on, env, below.child());
            for arm in arms {
                if let Some(bound) = &arm.bound {
                    env.push((bound.clone(), on_row));
                }
                collect_reads(&arm.body, env, reads, below.child());
                if arm.bound.is_some() {
                    env.pop();
                }
            }
        }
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
        | Expr::Format { .. }
        | Expr::CronNext { .. }
        | Expr::Digest(_)
        | Expr::Calendar { .. } => {
            for part in expr.parts() {
                collect_reads(part, env, reads, below.child());
            }
        }
    }
}

impl Reads {
    pub fn of<'e>(exprs: impl IntoIterator<Item = &'e Expr>) -> Self {
        let mut reads = Reads::default();
        let mut env = Vec::new();
        for expr in exprs {
            collect_reads(expr, &mut env, &mut reads, DepthLeft::of(RECURSION));
        }
        reads
    }
}

pub fn is_literal(expr: &Expr) -> bool {
    matches!(expr, Expr::Literal(_))
}

pub fn is_input(expr: &Expr, key: &Name) -> bool {
    matches!(expr, Expr::Input(input) if input == key)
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
    let mut named = BTreeSet::new();
    for follow_on in app.actions.iter().flat_map(|action| &action.follow_ons) {
        if let FollowOn::OutsideCall { destination, .. } = follow_on {
            named.insert(destination);
        }
    }
    named
}

pub fn calls_out(app: &App) -> bool {
    !outside_destinations(app).is_empty()
}
