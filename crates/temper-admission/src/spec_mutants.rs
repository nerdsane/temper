//! Rule bites (S-VERIFY-10): every admitted app is also mutation-tested off the request path. Each mutant is the app
//! with one thing in one action's guard or updates made wrong, and a mutant no rule catches survives. A rule judges a
//! mutant by its proof when cvc5 shows each of its questions holds on the app itself: the mutant's questions that
//! differ are asked, and one that can hold (sat) is a move of the mutant breaking the rule. Otherwise a rule whose
//! search of the app found nothing over all it reached judges by the explorer, at the same budget. A survivor refuses
//! nothing, since some mutants change nothing a rule could see: it is shown on the policy sheet as a rule that may not
//! bite where its author thinks it does.
//!
//! This is not [`crate::mutation`], which breaks solver proofs the checker must refuse. Mutants are made by position,
//! with no random choice, so the same app gives the same mutants in the same order.

use std::collections::{BTreeMap, BTreeSet};
use std::string::String;
use std::vec::Vec;

use temper_check::explorer::report::{Ending, Report};
use temper_check::explorer::{Budget, explore_app};
use temper_check::obligation::Asking;
use temper_io::at_once;
use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Effect};
use temper_ir::kinds::expr::{BinaryOp, Expr, ManyOp};
use temper_ir::limits::{DepthLeft, RECURSION};

use crate::explore_app::{AppMove, AppOnTheStep};
use crate::proof_budget::ProofBudget;
use crate::rules::questions_of;
use crate::solvers::{Answer, Tools, ask_cvc5_counted};

/// One thing to make wrong in one action, and what it makes wrong, in words. It holds no app: the wrong app is made
/// only while its search runs ([`bite_of`]), so a large app's thousands of mutants are never all held at once.
pub struct Mutation {
    at: usize,
    edit: Edit,
    pub said: String,
}

#[derive(Clone, Copy)]
enum Edit {
    DropGuard(usize),
    DropUpdate(usize),
    /// The `change`th change at the `site`th node of the expression at `place`, counted as [`walk`] visits.
    Change {
        place: Place,
        site: usize,
        change: Change,
    },
}

/// What the rules made of a mutant.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Bite {
    /// This rule caught it, by its proof or by a run of the explorer that breaks it.
    Caught(String),
    /// Every rule that judges held.
    Survived,
    /// No rule caught it and a judging rule gave no answer, so nothing is said either way.
    Unknown(String),
}

/// How the rules of an app judge its mutants, decided on the app itself.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Judges {
    /// Each rule cvc5 shows each question of holds on the app.
    pub by_proof: BTreeSet<String>,
    /// Each rule whose search of the app found nothing over all it reached, which judges what its proof does not.
    pub by_search: BTreeSet<String>,
    /// Each rule with neither, which judges nothing.
    pub none: BTreeSet<String>,
    /// By action, each rule's questions about that action's moves alone ([`one_move`]).
    moves: Vec<BTreeMap<String, Option<BTreeSet<String>>>>,
}

/// What a rule's questions answered.
enum Asked {
    Holds,
    Breaks,
    NoAnswer(String),
}

/// Where in an action an expression sits, for the words of a mutant.
#[derive(Clone, Copy)]
enum Place {
    Guard(usize),
    Update(usize),
}

/// One wrong version of a node.
#[derive(Clone, Copy)]
enum Change {
    /// The operator becomes this one.
    Op(BinaryOp, &'static str),
    /// One part of an and goes.
    DropPart { drop: usize, of: usize },
}

impl Change {
    fn words(self) -> String {
        match self {
            Change::Op(_, words) => words.to_owned(),
            Change::DropPart { drop, of } => format!("part {} of {of} of an and dropped", drop.saturating_add(1)),
        }
    }
}

/// Every mutation of the app, in the order of its actions.
pub fn mutations_of(app: &App) -> Vec<Mutation> {
    let mut all = Vec::new();
    for (at, action) in app.actions.iter().enumerate() {
        let name = action.name.as_str();
        for (index, require) in action.guard.iter().enumerate() {
            let said = format!("{name}: the guard \"{}\" dropped", require.sentence.0.as_str());
            all.push(Mutation {
                at,
                edit: Edit::DropGuard(index),
                said,
            });
        }
        for (index, effect) in action.effects.iter().enumerate() {
            if let Effect::Set { field, .. } = effect {
                let said = format!("{name}: the update of {} dropped", field.as_str());
                all.push(Mutation {
                    at,
                    edit: Edit::DropUpdate(index),
                    said,
                });
            }
        }
        let places = (0..action.guard.len())
            .map(Place::Guard)
            .chain((0..action.effects.len()).map(Place::Update));
        for place in places {
            let (Some(expr), Some(where_said)) = (expr_at(action, place), place_said(action, place)) else {
                continue;
            };
            let mut site = 0usize;
            walk(expr, DepthLeft::of(RECURSION), &mut |node| {
                for change in changes_at(node) {
                    all.push(Mutation {
                        at,
                        edit: Edit::Change { place, site, change },
                        said: format!("{name}, {where_said}: {}", change.words()),
                    });
                }
                site = site.saturating_add(1);
            });
        }
    }
    all
}

/// How the rules of the app judge its mutants: the explorer over the app at admission's budget, and cvc5 on each
/// question of each rule under admission's per-rule budget. A rule broken on the app itself stops the readout, since
/// then no mutant says anything.
pub fn judges_of(app: &App, budget: &Budget, tools: &Tools) -> Result<Judges, String> {
    let report = explore_app(&AppOnTheStep::new(app.clone()), budget);
    let mut finished = BTreeSet::new();
    for searched in &report.rules {
        match &searched.ending {
            Ending::Exhausted | Ending::HitDepthBound => {
                finished.insert(searched.rule.clone().unwrap_or_default());
            }
            Ending::RanOutOfBudget(_) | Ending::AssignmentsPastBudget { .. } => {}
            Ending::Broken(_) | Ending::NeverAnswered(_) | Ending::SendRefused(_) | Ending::CheckerDefect(_) => {
                return Err(said_of(searched));
            }
        }
    }
    let questions = questions_by_rule(app);
    let asked: Vec<(&String, &String)> = questions
        .iter()
        .filter_map(|(rule, questions)| Some((rule, questions.as_ref()?)))
        .flat_map(|(rule, questions)| questions.iter().map(move |question| (rule, question)))
        .collect();
    let answers = at_once(&asked, |(_, question)| ask_all(tools, [*question]));
    let mut judges = Judges::default();
    for rule in &app.rules {
        let name = rule.name.as_str().to_owned();
        let mut mine = asked.iter().zip(&answers).filter(|((of, _), _)| **of == name);
        let proven = mine.all(|(_, answer)| matches!(answer, Asked::Holds));
        if proven && matches!(questions.get(&name), Some(Some(_))) {
            judges.by_proof.insert(name.clone());
        }
        if finished.contains(&name) {
            judges.by_search.insert(name.clone());
        }
        if !judges.by_proof.contains(&name) && !judges.by_search.contains(&name) {
            judges.none.insert(name);
        }
    }
    let actions: Vec<usize> = (0..app.actions.len()).collect();
    judges.moves = at_once(&actions, |at| {
        one_move(app, *at)
            .map(|one| questions_by_rule(&one))
            .unwrap_or_default()
    });
    Ok(judges)
}

/// The app with only the action at `at`. A rule's questions about one move read no other action, so this app's
/// questions are the app's own about that action's moves, but for the fresh names they use: and it is one action's
/// questions, not every action's, that each mutant asks again.
fn one_move(app: &App, at: usize) -> Option<App> {
    let action = app.actions.get(at)?.clone();
    let mut one = app.clone();
    one.actions = vec![action];
    Some(one)
}

/// What the judging rules make of one mutation of the app. A rule that catches it catches it, whatever the others
/// said. Its proof judges first; the explorer runs only for a rule whose search finishes on the app and that its proof
/// does not answer for this mutant.
pub fn bite_of(app: &App, mutation: &Mutation, judges: &Judges, budget: &Budget, tools: &Tools) -> Bite {
    let nothing = || Bite::Unknown(String::from("the mutation finds nothing to change"));
    let alone = Mutation {
        at: 0,
        edit: mutation.edit,
        said: String::new(),
    };
    let Some(mutant_alone) = one_move(app, mutation.at).and_then(|one| mutant_of(&one, &alone)) else {
        return nothing();
    };
    let mut unknown = BTreeMap::new();
    if !judges.by_proof.is_empty() {
        let now = questions_by_rule(&mutant_alone);
        let was = judges.moves.get(mutation.at);
        let none = BTreeSet::new();
        for rule in &judges.by_proof {
            let before = was
                .and_then(|was| was.get(rule))
                .and_then(Option::as_ref)
                .unwrap_or(&none);
            let Some(Some(questions)) = now.get(rule) else {
                unknown.insert(rule.clone(), format!("{rule}: the mutant gives it no question"));
                continue;
            };
            match ask_all(tools, questions.difference(before)) {
                Asked::Breaks => return Bite::Caught(format!("{rule}, by its proof")),
                Asked::Holds => {}
                Asked::NoAnswer(why) => {
                    unknown.insert(rule.clone(), format!("{rule}: {why}"));
                }
            }
        }
    }
    let searching = |rule: &String, unknown: &BTreeMap<String, String>| {
        judges.by_search.contains(rule) && (!judges.by_proof.contains(rule) || unknown.contains_key(rule))
    };
    if judges.by_search.iter().any(|rule| searching(rule, &unknown)) {
        let Some(mutant) = mutant_of(app, mutation) else {
            return nothing();
        };
        let report = explore_app(&AppOnTheStep::new(mutant), budget);
        for searched in &report.rules {
            let rule = searched.rule.clone().unwrap_or_default();
            if !searching(&rule, &unknown) {
                continue;
            }
            match &searched.ending {
                Ending::Broken(_) | Ending::NeverAnswered(_) => return Bite::Caught(format!("{rule}, by a run")),
                Ending::Exhausted | Ending::HitDepthBound => {
                    unknown.remove(&rule);
                }
                Ending::SendRefused(_)
                | Ending::RanOutOfBudget(_)
                | Ending::AssignmentsPastBudget { .. }
                | Ending::CheckerDefect(_) => {
                    unknown.insert(rule, said_of(searched));
                }
            }
        }
    }
    match unknown.into_values().next() {
        Some(why) => Bite::Unknown(why),
        None => Bite::Survived,
    }
}

/// Each rule's questions, one per move it owes something for, or none when it has no question.
fn questions_by_rule(app: &App) -> BTreeMap<String, Option<BTreeSet<String>>> {
    questions_of(app, Asking::OnePerMove)
        .into_iter()
        .map(|(asked, why)| (asked.rule, why.is_none().then(|| asked.questions.into_iter().collect())))
        .collect()
}

/// cvc5 on each question in turn, under admission's per-rule budget: breaks at the first that can hold (sat), and
/// otherwise holds only when each can't.
fn ask_all<'a>(tools: &Tools, questions: impl IntoIterator<Item = &'a String>) -> Asked {
    let mut none = None;
    for question in questions {
        match ask_cvc5_counted(tools, question, ProofBudget::CALIBRATED.cvc5_per_rule) {
            Ok((Answer::Sat, _)) => return Asked::Breaks,
            Ok((Answer::Unsat { .. }, _)) => {}
            Ok((Answer::Unknown, _)) => none = none.or_else(|| Some(String::from("cvc5 could not say"))),
            Ok((Answer::BudgetExhausted, _)) => none = none.or_else(|| Some(String::from("cvc5 ran out of time"))),
            Err(failure) => none = none.or_else(|| Some(format!("cvc5 did not answer: {failure:?}"))),
        }
    }
    none.map_or(Asked::Holds, Asked::NoAnswer)
}

fn said_of(report: &Report<AppMove>) -> String {
    format!("{}: {}", report.rule.clone().unwrap_or_default(), report.ending_line())
}

/// The app with the mutation made, or none when what it names is not there.
fn mutant_of(app: &App, mutation: &Mutation) -> Option<App> {
    let mut changed = app.clone();
    let action = changed.actions.get_mut(mutation.at)?;
    match mutation.edit {
        Edit::DropGuard(index) => {
            if index >= action.guard.len() {
                return None;
            }
            action.guard.remove(index);
        }
        Edit::DropUpdate(index) => {
            if index >= action.effects.len() {
                return None;
            }
            action.effects.remove(index);
        }
        Edit::Change { place, site, change } => {
            let expr = expr_at_mut(action, place)?;
            let mut seen = 0usize;
            let mut made = false;
            walk_mut(expr, DepthLeft::of(RECURSION), &mut |node| {
                if seen == site && !made {
                    made = apply(node, change);
                }
                seen = seen.saturating_add(1);
            });
            if !made {
                return None;
            }
        }
    }
    Some(changed)
}

/// Makes the change at this node, saying whether it could.
fn apply(node: &mut Expr, change: Change) -> bool {
    match change {
        Change::Op(to, _) => {
            if let Expr::Binary(op, _, _) = node {
                *op = to;
                return true;
            }
            false
        }
        Change::DropPart { drop, .. } => {
            if let Expr::Many(ManyOp::And, items) = node
                && drop < items.len()
            {
                items.remove(drop);
                return true;
            }
            false
        }
    }
}

fn place_said(action: &Action, place: Place) -> Option<String> {
    match place {
        Place::Guard(index) => Some(format!(
            "the guard \"{}\"",
            action.guard.get(index)?.sentence.0.as_str()
        )),
        Place::Update(index) => match action.effects.get(index)? {
            Effect::Set { field, .. } => Some(format!("the update of {}", field.as_str())),
            Effect::Spawn { .. } => None,
        },
    }
}

fn expr_at(action: &Action, place: Place) -> Option<&Expr> {
    match place {
        Place::Guard(index) => action.guard.get(index).map(|require| &require.condition),
        Place::Update(index) => match action.effects.get(index)? {
            Effect::Set { value, .. } => Some(value),
            Effect::Spawn { .. } => None,
        },
    }
}

fn expr_at_mut(action: &mut Action, place: Place) -> Option<&mut Expr> {
    match place {
        Place::Guard(index) => action.guard.get_mut(index).map(|require| &mut require.condition),
        Place::Update(index) => match action.effects.get_mut(index)? {
            Effect::Set { value, .. } => Some(value),
            Effect::Spawn { .. } => None,
        },
    }
}

/// The wrong versions of one node.
fn changes_at(node: &Expr) -> Vec<Change> {
    match node {
        Expr::Binary(op, _, _) => swapped(*op)
            .map(|(to, words)| Change::Op(to, words))
            .into_iter()
            .collect(),
        Expr::Many(ManyOp::And, items) if items.len() >= 2 => (0..items.len())
            .map(|drop| Change::DropPart { drop, of: items.len() })
            .collect(),
        Expr::Literal(_)
        | Expr::Bound(_)
        | Expr::This
        | Expr::OwnId
        | Expr::Sender
        | Expr::Table(_)
        | Expr::NextTable(_)
        | Expr::Input(_)
        | Expr::Context(_)
        | Expr::CausedBy(_)
        | Expr::CallerIs(_)
        | Expr::AgentKindIs(_)
        | Expr::Field { .. }
        | Expr::Stamp { .. }
        | Expr::Unary(..)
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
        | Expr::Calendar { .. } => Vec::new(),
    }
}

/// A comparison moved across its boundary or turned round, or an addition turned into a subtraction.
fn swapped(op: BinaryOp) -> Option<(BinaryOp, &'static str)> {
    Some(match op {
        BinaryOp::Less => (BinaryOp::LessOrEqual, "< became <="),
        BinaryOp::LessOrEqual => (BinaryOp::Less, "<= became <"),
        BinaryOp::Greater => (BinaryOp::GreaterOrEqual, "> became >="),
        BinaryOp::GreaterOrEqual => (BinaryOp::Greater, ">= became >"),
        BinaryOp::Equal => (BinaryOp::NotEqual, "== became !="),
        BinaryOp::NotEqual => (BinaryOp::Equal, "!= became =="),
        BinaryOp::Add => (BinaryOp::Subtract, "+ became -"),
        BinaryOp::Subtract => (BinaryOp::Add, "- became +"),
        BinaryOp::Implies
        | BinaryOp::Iff
        | BinaryOp::Multiply
        | BinaryOp::Divide
        | BinaryOp::Remainder
        | BinaryOp::TimePlus
        | BinaryOp::TimeBetween
        | BinaryOp::Contains
        | BinaryOp::Union
        | BinaryOp::Intersection
        | BinaryOp::Difference
        | BinaryOp::IsSubset
        | BinaryOp::Append
        | BinaryOp::Concat
        | BinaryOp::At
        | BinaryOp::Get
        | BinaryOp::ChildId => return None,
    })
}

/// Each node of an expression, parent before children, as far as the depth limit reaches. A record made from fields
/// is visited but not entered, since its fields sit in a sorted map that gives no mutable access.
fn walk(expr: &Expr, depth: DepthLeft, visit: &mut dyn FnMut(&Expr)) {
    visit(expr);
    let Ok(below) = depth.deeper() else {
        return;
    };
    for child in children(expr) {
        walk(child, below.child(), visit);
    }
}

fn walk_mut(expr: &mut Expr, depth: DepthLeft, visit: &mut dyn FnMut(&mut Expr)) {
    visit(expr);
    let Ok(below) = depth.deeper() else {
        return;
    };
    for child in children_mut(expr) {
        walk_mut(child, below.child(), visit);
    }
}

fn children(expr: &Expr) -> Vec<&Expr> {
    match expr {
        Expr::Field { of, .. } | Expr::Stamp { of, .. } | Expr::Unary(_, of) | Expr::Digest(of) => Vec::from([&**of]),
        Expr::Calendar { of, .. } | Expr::CronNext { after: of, .. } => Vec::from([&**of]),
        Expr::Binary(_, left, right) => Vec::from([&**left, &**right]),
        Expr::Many(_, items) | Expr::Format { values: items, .. } => items.iter().collect(),
        Expr::If {
            condition,
            then,
            otherwise,
        } => Vec::from([&**condition, &**then, &**otherwise]),
        Expr::With { of, value, .. } => Vec::from([&**of, &**value]),
        Expr::MakeMap(pairs) => pairs.iter().flat_map(|(key, value)| [key, value]).collect(),
        Expr::Put { map, key, value } => Vec::from([&**map, &**key, &**value]),
        Expr::Variant { payload, .. } => payload.iter().map(|payload| &**payload).collect(),
        Expr::Match { on, arms } => core::iter::once(&**on)
            .chain(arms.iter().map(|arm| &arm.body))
            .collect(),
        Expr::Bind { over, body, .. } => Vec::from([&**over, &**body]),
        Expr::Fold { over, start, body, .. } => Vec::from([&**over, &**start, &**body]),
        Expr::Literal(_)
        | Expr::Bound(_)
        | Expr::This
        | Expr::OwnId
        | Expr::Sender
        | Expr::Table(_)
        | Expr::NextTable(_)
        | Expr::Input(_)
        | Expr::Context(_)
        | Expr::CausedBy(_)
        | Expr::CallerIs(_)
        | Expr::AgentKindIs(_)
        | Expr::MakeRecord(_) => Vec::new(),
    }
}

fn children_mut(expr: &mut Expr) -> Vec<&mut Expr> {
    match expr {
        Expr::Field { of, .. } | Expr::Stamp { of, .. } | Expr::Unary(_, of) | Expr::Digest(of) => {
            Vec::from([&mut **of])
        }
        Expr::Calendar { of, .. } | Expr::CronNext { after: of, .. } => Vec::from([&mut **of]),
        Expr::Binary(_, left, right) => Vec::from([&mut **left, &mut **right]),
        Expr::Many(_, items) | Expr::Format { values: items, .. } => items.iter_mut().collect(),
        Expr::If {
            condition,
            then,
            otherwise,
        } => Vec::from([&mut **condition, &mut **then, &mut **otherwise]),
        Expr::With { of, value, .. } => Vec::from([&mut **of, &mut **value]),
        Expr::MakeMap(pairs) => pairs.iter_mut().flat_map(|(key, value)| [key, value]).collect(),
        Expr::Put { map, key, value } => Vec::from([&mut **map, &mut **key, &mut **value]),
        Expr::Variant { payload, .. } => payload.iter_mut().map(|payload| &mut **payload).collect(),
        Expr::Match { on, arms } => core::iter::once(&mut **on)
            .chain(arms.iter_mut().map(|arm| &mut arm.body))
            .collect(),
        Expr::Bind { over, body, .. } => Vec::from([&mut **over, &mut **body]),
        Expr::Fold { over, start, body, .. } => Vec::from([&mut **over, &mut **start, &mut **body]),
        Expr::Literal(_)
        | Expr::Bound(_)
        | Expr::This
        | Expr::OwnId
        | Expr::Sender
        | Expr::Table(_)
        | Expr::NextTable(_)
        | Expr::Input(_)
        | Expr::Context(_)
        | Expr::CausedBy(_)
        | Expr::CallerIs(_)
        | Expr::AgentKindIs(_)
        | Expr::MakeRecord(_) => Vec::new(),
    }
}
