//! Where an app's expressions sit and what they name, read from the IR's kinds: what some expressions read, what each
//! action's effects write, what its guards, follow-ons and record picks hold, and whether an app calls out.
//!
//! The install gate's last step judges from these which rules no move can affect and which inputs nothing reads
//! (S-VERIFY-10, `temper_check::vacuity`), and admission and the seed program ask whether an app calls out. Reading the
//! IR's kinds is the one step's (C-01), so this is here, beside the `match` that gives them their meaning. It computes
//! no value: it only says where each expression goes and which inputs, fields, tables and records it names.

use alloc::collections::BTreeSet;
use alloc::vec::Vec;

use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Effect, FollowOn, Target};
use temper_ir::kinds::expr::Expr;
use temper_ir::values::Name;

/// What some expressions read, by name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reads {
    /// Each input they name.
    pub inputs: BTreeSet<Name>,
    /// Each field of a record they read, by record type and name.
    pub fields: BTreeSet<(Name, Name)>,
    /// Each table they read, before or after the move.
    pub tables: BTreeSet<Name>,
    /// They hold `This` as a whole value, not only through one of its fields.
    pub this_whole: bool,
    /// They hold a bound value as a whole, not only through one of its fields.
    pub bound_whole: bool,
    /// They read a record's created or updated time.
    pub stamp: bool,
}

impl Reads {
    /// What these expressions read. A field's record is read through that field alone when it is `This` or a bound
    /// value, and is walked for what else it reads otherwise. What a time stamp's record reads is not walked, since a
    /// stamp already says what these names can't tie to fields.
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

/// Is this expression a literal, the same value whatever the records hold?
pub fn is_literal(expr: &Expr) -> bool {
    matches!(expr, Expr::Literal(_))
}

/// Where one action's expressions go: its guards, where its effects put what they compute and what picks the records
/// they go to, and what its follow-ons hold.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ActionParts<'a> {
    /// Each guard's condition, in the guard's order.
    pub guards: Vec<&'a Expr>,
    /// Each field its effects set, by record type and name, with the expression it is set to, in its effects' order: a
    /// field of its own record or of a child, and each field a spawned child is given.
    pub sets: Vec<((Name, Name), &'a Expr)>,
    /// Each field it sets on its own record.
    pub sets_own: BTreeSet<Name>,
    /// Each child it spawns, by record type, with the fields it gives that child, in its effects' order.
    pub spawns: Vec<(Name, BTreeSet<Name>)>,
    /// Each expression that picks a child its effects go to, which matters whatever it is.
    pub picks: Vec<&'a Expr>,
    /// Every expression its follow-ons hold: the record an intent goes to, whom a message goes to, what each carries,
    /// what an outside call or a module call is handed, and a grant's holder, scope, expiry and budget.
    pub follow_ons: Vec<&'a Expr>,
}

impl<'a> ActionParts<'a> {
    /// Where this action's expressions go.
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

/// The expression that picks a target's record, if it names one.
fn target_exprs(on: &Target) -> Vec<&Expr> {
    match on {
        Target::This => Vec::new(),
        Target::Child { id, .. } => Vec::from([id]),
    }
}

/// Every expression a follow-on holds, in its one order: the record an intent goes to, whom a message goes to, a follow-on
/// to another app's id, then what each carries; what an outside call or a module call is handed; a grant's holder, scope,
/// expiry and budget; a make's id, then what it carries; what a `WhenHolds` asks holds a variant. The statuses a `WhenLeft`
/// names are names, no expression.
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
        // A condition on the follow-on after it: the statuses it names read nothing, and what holds a variant is read
        // on the records before the move, as that follow-on's own expressions are.
        FollowOn::WhenLeft { .. } => Vec::new(),
        FollowOn::WhenHolds { of, .. } => Vec::from([of]),
    }
}

/// Some action of this app calls out, through the egress door to a declared destination.
pub fn calls_out(app: &App) -> bool {
    let calls_out = |follow_on: &FollowOn| matches!(follow_on, FollowOn::OutsideCall { .. });
    app.actions.iter().any(|action| action.follow_ons.iter().any(calls_out))
}
