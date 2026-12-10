//! Which caller inputs and record fields can meet, and what each is compared with, so that a rule's search tries one
//! value of an input for each way the app can tell its values apart (S-VERIFY-04).
//!
//! An input and a field are in one class when a move copies one into the other, hands one to the other as a follow-on's
//! input, or a comparison sets one against the other. Two values of one class that agree on every literal comparison
//! of the class give states that every guard, pick, follow-on, policy and rule reads the same way. So one value for
//! each such agreement, one either side of each ordered literal, and three fresh values for a class whose members are
//! compared with each other keep every run the search found before, up to renaming within the class, for runs that
//! need at most three distinct unliteral values of one class: the search's small-scope bound (S-VERIFY-04). Where no
//! two members are compared, nothing tells two values apart that agree on the literals members are compared with, so
//! one value of each stretch those literals cut keeps every run. A value the app only sends out in a call or a message
//! is read by nothing after it is worked out, so it tells nothing. A member read in any other way, or a value this
//! reading can't follow, makes its class unsure, and an unsure class takes every value it took before.

use std::collections::{BTreeMap, BTreeSet};

use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, FollowOn, Target};
use temper_ir::kinds::expr::{BinaryOp, BindOp, Context, Expr, ManyOp, UnaryOp};
use temper_ir::kinds::policy::What;
use temper_ir::kinds::rule::{Rule, RuleForm};
use temper_ir::kinds::timer::TimerWhen;
use temper_ir::limits::{Below, DepthLeft, RECURSION};
use temper_ir::schema::{InputSource, ServerSource};
use temper_ir::values::{Name, Value};
use temper_step::integers;
use temper_step::interpret::reads_and_writes::{ActionParts, follow_on_exprs};

/// One place a value can be: an action's input key, by its record type, its action and its key, or a record's field.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Node {
    Input(Name, Name, Name),
    Field(Name, Name),
}

/// What one class of inputs and fields is compared with.
#[derive(Clone, Debug, Default)]
pub struct Class {
    /// Each literal a member is compared with, starts with or is given.
    pub literals: BTreeSet<Value>,
    /// Of those, each a member is compared with or asked to be in a set of.
    pub compared: BTreeSet<Value>,
    /// Whether two members are compared with each other.
    pub equated: bool,
    /// Whether a member is read in a way this reading does not follow.
    pub unsure: bool,
    /// Each literal a difference of two members, or a member moved by a literal, is compared with: values this far
    /// apart are what tells two members apart there.
    pub offsets: BTreeSet<Value>,
}

/// Every class of an app, worked out once.
pub struct ValueClasses {
    /// Each node's class, by the place of the class's top node.
    tops: BTreeMap<Node, usize>,
    classes: BTreeMap<usize, Class>,
    /// Whether something was read that no class can be told for, so that every class is unsure.
    lost: bool,
}

impl ValueClasses {
    /// The classes of an app whose every move runs at this commit time.
    pub fn of(app: &App, now: &Value) -> Self {
        let mut seen = Seen::default();
        for action in &app.actions {
            read_action(app, action, now, &mut seen);
        }
        for rule in &app.rules {
            read_rule(rule, now, &mut seen);
        }
        for statement in &app.policy.statements {
            let Some(condition) = &statement.condition else {
                continue;
            };
            let (this, actions) = match &statement.what {
                What::Moves { record, actions } => (
                    Some(&record.0),
                    actions.iter().map(|action| (&record.0, &action.0)).collect(),
                ),
                What::Reads { record, .. } => (Some(&record.0), Vec::new()),
                What::ReadsOfApp(_) | What::ChangesOfApp(_) => (None, Vec::new()),
            };
            Reader::new(&mut seen, Where { this, actions, now }).read(condition, DepthLeft::of(RECURSION));
        }
        for timer in &app.timers {
            // A wait is read when a move arms it, so `read_action` reads it there.
            let at = Where {
                this: Some(&timer.record),
                actions: Vec::new(),
                now,
            };
            match &timer.when {
                TimerWhen::WhileIn { after, .. } => Reader::new(&mut seen, at).read(after, DepthLeft::of(RECURSION)),
                TimerWhen::Wait { .. } | TimerWhen::Cron { .. } => {}
            }
        }
        for record in &app.records {
            for field in &record.fields {
                let node = Node::Field(record.name.clone(), field.name.clone());
                seen.nodes.push(node.clone());
                // A first move that sets no value of it leaves this one.
                if let Some(initial) = &field.initial {
                    seen.literals.push((node.clone(), initial.clone()));
                }
                if seen.whole.contains(&record.name) || seen.rebuilt.contains(&field.name) {
                    seen.unsure.push(node.clone());
                }
                // An alternate id's field is compared with the same field of each other record of its type.
                if record
                    .alternate_ids
                    .iter()
                    .any(|alternate| alternate.fields.contains(&field.name))
                {
                    seen.equated.push(node);
                }
            }
        }
        Self::joined(seen)
    }

    fn joined(seen: Seen) -> Self {
        let mut places = Places::default();
        for node in &seen.nodes {
            places.place(node);
        }
        for (one, two) in &seen.joined {
            let (one, two) = (places.place(one), places.place(two));
            places.join(one, two);
        }
        let mut classes: BTreeMap<usize, Class> = BTreeMap::new();
        for (node, value) in &seen.literals {
            classes
                .entry(places.top_of(node))
                .or_default()
                .literals
                .insert(value.clone());
        }
        for (node, value) in &seen.compared {
            let class = classes.entry(places.top_of(node)).or_default();
            class.literals.insert(value.clone());
            class.compared.insert(value.clone());
        }
        for node in &seen.equated {
            classes.entry(places.top_of(node)).or_default().equated = true;
        }
        for node in &seen.unsure {
            classes.entry(places.top_of(node)).or_default().unsure = true;
        }
        for (node, offset) in &seen.offsets {
            classes
                .entry(places.top_of(node))
                .or_default()
                .offsets
                .insert(offset.clone());
        }
        let tops = places
            .at
            .iter()
            .map(|(node, at)| (node.clone(), places.top(*at)))
            .collect();
        Self {
            tops,
            classes,
            lost: seen.lost,
        }
    }

    /// The class of one input key of an action, by its record type, its action and its key.
    pub fn of_input(&self, record: &Name, action: &Name, key: &Name) -> Class {
        let node = Node::Input(record.clone(), action.clone(), key.clone());
        let mut class = self
            .tops
            .get(&node)
            .and_then(|top| self.classes.get(top))
            .cloned()
            .unwrap_or_default();
        class.unsure |= self.lost;
        class
    }
}

/// Each node by its place, and the place each place joins, so that a class is the places that reach one top.
#[derive(Default)]
struct Places {
    at: BTreeMap<Node, usize>,
    up: Vec<usize>,
}

impl Places {
    fn place(&mut self, node: &Node) -> usize {
        if let Some(at) = self.at.get(node) {
            return *at;
        }
        let at = self.up.len();
        self.up.push(at);
        self.at.insert(node.clone(), at);
        at
    }

    /// A place only ever joins a top, so this climbs to one.
    fn top(&self, mut at: usize) -> usize {
        while let Some(up) = self.up.get(at).copied().filter(|up| *up != at) {
            at = up;
        }
        at
    }

    fn top_of(&mut self, node: &Node) -> usize {
        let at = self.place(node);
        self.top(at)
    }

    fn join(&mut self, one: usize, two: usize) {
        let (one, two) = (self.top(one), self.top(two));
        if one != two
            && let Some(up) = self.up.get_mut(one)
        {
            *up = two;
        }
    }
}

/// What the app's expressions say of its nodes, before they are joined into classes.
#[derive(Default)]
struct Seen {
    nodes: Vec<Node>,
    joined: Vec<(Node, Node)>,
    /// Literals a node is given or starts with.
    literals: Vec<(Node, Value)>,
    /// Literals a node is compared with.
    compared: Vec<(Node, Value)>,
    equated: Vec<Node>,
    unsure: Vec<Node>,
    /// Offsets a node's class is compared at.
    offsets: Vec<(Node, Value)>,
    /// Record types an expression reads whole, each of whose fields is unsure.
    whole: BTreeSet<Name>,
    /// Field names a record value is rebuilt with, unsure on every record type.
    rebuilt: BTreeSet<Name>,
    lost: bool,
}

fn read_action(app: &App, action: &Action, now: &Value, seen: &mut Seen) {
    for key in &action.input.keys {
        let node = Node::Input(action.record.clone(), action.name.clone(), key.name.clone());
        seen.nodes.push(node.clone());
        match &key.source {
            InputSource::Caller => {}
            InputSource::Server(ServerSource::Spec(value)) => seen.literals.push((node, value.clone())),
            InputSource::Server(ServerSource::CommitTime) => seen.literals.push((node, now.clone())),
            InputSource::Server(ServerSource::Principal | ServerSource::ActingFor | ServerSource::StoredBytes) => {
                seen.unsure.push(node);
            }
        }
    }
    let parts = ActionParts::of(action);
    let here = Where {
        this: Some(&action.record),
        actions: Vec::from([(&action.record, &action.name)]),
        now,
    };
    let mut reader = Reader::new(seen, here);
    for expr in parts.guards.iter().chain(&parts.picks) {
        reader.read(expr, DepthLeft::of(RECURSION));
    }
    for ((record, field), value) in &parts.sets {
        reader.copy(Node::Field(record.clone(), field.clone()), value);
    }
    for follow_on in &action.follow_ons {
        reader.follow_on(app, action, follow_on);
    }
}

fn read_rule(rule: &Rule, now: &Value, seen: &mut Seen) {
    let this = match &rule.form {
        RuleForm::SingleRecord { record, .. }
        | RuleForm::Step { record, .. }
        | RuleForm::RecordLiveness { record, .. } => Some(record),
        RuleForm::CrossRecord { .. } | RuleForm::Liveness { .. } | RuleForm::Policy { .. } => None,
    };
    let mut held: Vec<&Expr> = match &rule.form {
        RuleForm::SingleRecord { holds, .. } | RuleForm::CrossRecord { holds } | RuleForm::Step { holds, .. } => {
            Vec::from([holds])
        }
        RuleForm::Liveness { when, leads_to } | RuleForm::RecordLiveness { when, leads_to, .. } => {
            Vec::from([when, leads_to])
        }
        RuleForm::Policy { .. } => Vec::new(),
    };
    held.extend(rule.helper_facts.iter().map(|fact| &fact.holds));
    let mut reader = Reader::new(
        seen,
        Where {
            this,
            actions: Vec::new(),
            now,
        },
    );
    for expr in held {
        reader.read(expr, DepthLeft::of(RECURSION));
    }
}

/// Where an expression is read: the record `Expr::This` is, the actions whose input `Expr::Input` reads, and the one
/// commit time of the search.
struct Where<'a> {
    this: Option<&'a Name>,
    actions: Vec<(&'a Name, &'a Name)>,
    now: &'a Value,
}

/// What a name bound in an expression may hold: no record, records of one type, or records of a type not told.
#[derive(Clone, PartialEq, Eq)]
enum Holds {
    Nothing,
    Rows(Name),
    Unknown,
}

fn merged(one: Holds, two: Holds) -> Holds {
    match (one, two) {
        (Holds::Nothing, other) | (other, Holds::Nothing) => other,
        (Holds::Rows(one), Holds::Rows(two)) if one == two => Holds::Rows(one),
        (Holds::Rows(_) | Holds::Unknown, Holds::Rows(_) | Holds::Unknown) => Holds::Unknown,
    }
}

/// One side of a comparison or a copy.
enum Side {
    Literal(Value),
    Node(Node),
    Other,
}

/// A side of a comparison that is a node moved by a literal, added or taken away, or one node less another.
enum Term {
    Moved(Node, Value, bool),
    Less(Node, Node),
}

/// A whole number or a span moved by one of its own kind, added or taken away, where the step gives one.
pub fn moved(value: &Value, by: &Value, added: bool) -> Option<Value> {
    let step = if added { integers::add } else { integers::subtract };
    if let (Value::Int(one), Value::Int(two)) = (value, by) {
        return step(one, two).ok().map(Value::Int);
    }
    if let (Value::Milliseconds(one), Value::Milliseconds(two)) = (value, by) {
        return step(one, two).ok().map(Value::Milliseconds);
    }
    None
}

/// Is this a record value as it is stored, so that a field read of it reads that field's value?
fn is_row(of: &Expr) -> bool {
    match of {
        Expr::This | Expr::Bound(_) => true,
        Expr::Binary(BinaryOp::Get, table, _) => matches!(table.as_ref(), Expr::Table(_) | Expr::NextTable(_)),
        Expr::Literal(_)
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
        | Expr::Calendar { .. } => false,
    }
}

/// The literals a set or list holds, where it is written of literals alone.
fn literal_members(set: &Expr) -> Option<Vec<Value>> {
    if let Expr::Literal(Value::Set(items)) = set {
        return Some(items.iter().cloned().collect());
    }
    if let Expr::Literal(Value::List(items)) = set {
        return Some(items.clone());
    }
    if let Expr::Many(ManyOp::MakeSet | ManyOp::MakeList, items) = set {
        let literal = |item: &Expr| {
            if let Expr::Literal(value) = item {
                Some(value.clone())
            } else {
                None
            }
        };
        return items.iter().map(literal).collect();
    }
    None
}

struct Reader<'a> {
    seen: &'a mut Seen,
    at: Where<'a>,
    /// Each name bound around what is read now, innermost last.
    bound: Vec<(Name, Holds)>,
}

impl<'a> Reader<'a> {
    fn new(seen: &'a mut Seen, at: Where<'a>) -> Self {
        Self {
            seen,
            at,
            bound: Vec::new(),
        }
    }

    fn side(&self, expr: &Expr) -> Side {
        match expr {
            Expr::Literal(value) => Side::Literal(value.clone()),
            // Every move of a search runs at one moment, so `now` is that constant.
            Expr::Context(Context::Now) => Side::Literal(self.at.now.clone()),
            Expr::Input(key) => {
                if let [(record, action)] = self.at.actions.as_slice() {
                    Side::Node(Node::Input((*record).clone(), (*action).clone(), key.clone()))
                } else {
                    Side::Other
                }
            }
            Expr::Field { of, record, field } if is_row(of) => Side::Node(Node::Field(record.clone(), field.clone())),
            // A negated whole-number literal is the literal it gives, as the step gives it.
            Expr::Unary(UnaryOp::Negate, inner) => {
                if let Expr::Literal(Value::Int(number)) = inner.as_ref()
                    && number.in_its_one_form()
                    && let Ok(negated) = integers::negate(number)
                {
                    Side::Literal(Value::Int(negated))
                } else {
                    Side::Other
                }
            }
            Expr::Field { .. }
            | Expr::Context(Context::Principal | Context::ActingFor)
            | Expr::Bound(_)
            | Expr::This
            | Expr::OwnId
            | Expr::Sender
            | Expr::Table(_)
            | Expr::NextTable(_)
            | Expr::CausedBy(_)
            | Expr::CallerIs(_)
            | Expr::AgentKindIs(_)
            | Expr::Stamp { .. }
            | Expr::Unary(
                UnaryOp::Not
                | UnaryOp::Size
                | UnaryOp::Length
                | UnaryOp::Head
                | UnaryOp::Tail
                | UnaryOp::Keys
                | UnaryOp::PersonOf
                | UnaryOp::ParentOf,
                _,
            )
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
            | Expr::Calendar { .. } => Side::Other,
        }
    }

    /// Reads what a side holds besides its node or its literal: the key a row is looked up by, or all of an other.
    fn reach(&mut self, expr: &Expr, side: &Side, depth: DepthLeft) {
        match side {
            Side::Literal(_) => {}
            Side::Node(_) => self.read_row_key(expr, depth),
            Side::Other => self.read(expr, depth),
        }
    }

    /// The key a stored row is looked up by, where a field or stamp read names one.
    fn read_row_key(&mut self, expr: &Expr, depth: DepthLeft) {
        if let Expr::Field { of, .. } | Expr::Stamp { of, .. } = expr
            && let Expr::Binary(BinaryOp::Get, _, key) = of.as_ref()
        {
            self.read(key, depth);
        }
    }

    /// A move writes this value to this field.
    fn copy(&mut self, field: Node, value: &Expr) {
        let side = self.side(value);
        self.reach(value, &side, DepthLeft::of(RECURSION));
        match side {
            Side::Node(node) => self.seen.joined.push((field, node)),
            Side::Literal(literal) => self.seen.literals.push((field, literal)),
            Side::Other => self.seen.unsure.push(field),
        }
    }

    /// What a follow-on of this action reads, and what it hands a move of this app as its input.
    fn follow_on(&mut self, app: &App, action: &Action, follow_on: &FollowOn) {
        let (record, target, input) = match follow_on {
            FollowOn::Intent {
                action: target,
                on,
                input,
            } => match on {
                Target::This => (&action.record, target, input),
                Target::Child { record, id } => {
                    self.read(id, DepthLeft::of(RECURSION));
                    (record, target, input)
                }
            },
            FollowOn::Message {
                record,
                action: target,
                to,
                input,
                ..
            } => {
                self.read(to, DepthLeft::of(RECURSION));
                (record, target, input)
            }
            FollowOn::Make {
                record,
                id,
                action: target,
                input,
                ..
            } => {
                if let Some(id) = id {
                    self.read(id, DepthLeft::of(RECURSION));
                }
                (record, target, input)
            }
            FollowOn::ArmTimer { timer, input } => {
                let Some(timer) = app.timers.iter().find(|declared| declared.name == *timer) else {
                    self.seen.lost = true;
                    return;
                };
                if let TimerWhen::Wait { after } = &timer.when {
                    self.read(after, DepthLeft::of(RECURSION));
                }
                (&timer.record, &timer.fires, input)
            }
            // What a call or a message sends leaves the app: the explorer's answer row keeps none of it, and an
            // answer's input is a value of its pools, so no step reads it back. Only working it out can fail.
            FollowOn::ToOtherApp(message) => {
                for sent in message.foreign_id.iter().chain(message.input.values()) {
                    self.carry(sent, DepthLeft::of(RECURSION));
                }
                return;
            }
            FollowOn::OutsideCall { request: sent, .. } | FollowOn::ModuleCall { input: sent, .. } => {
                self.carry(sent, DepthLeft::of(RECURSION));
                return;
            }
            FollowOn::Grant(_) | FollowOn::WhenHolds { .. } => {
                for expr in follow_on_exprs(follow_on) {
                    self.read(expr, DepthLeft::of(RECURSION));
                }
                return;
            }
            FollowOn::CancelTimer { .. } | FollowOn::WhenLeft { .. } => return,
        };
        // The move it starts takes this value as its input, so the input is a copy of it.
        for (key, value) in input.iter() {
            self.copy(Node::Input(record.clone(), target.clone(), key.clone()), value);
        }
    }

    /// Reads a value the app sends out and never reads back: an input or a field it only carries gives its class
    /// nothing, and what is worked out of one is read as it is, since working it out can fail.
    fn carry(&mut self, expr: &Expr, depth: DepthLeft) {
        let Ok(below) = depth.deeper() else {
            self.seen.lost = true;
            return;
        };
        match expr {
            Expr::MakeRecord(fields) => {
                for (_, value) in fields.iter() {
                    self.carry(value, below.child());
                }
            }
            Expr::Many(ManyOp::MakeSet | ManyOp::MakeList, items) | Expr::Format { values: items, .. } => {
                for item in items {
                    self.carry(item, below.child());
                }
            }
            Expr::MakeMap(entries) => {
                for (key, value) in entries {
                    self.carry(key, below.child());
                    self.carry(value, below.child());
                }
            }
            Expr::Variant { payload, .. } => {
                if let Some(payload) = payload {
                    self.carry(payload, below.child());
                }
            }
            Expr::If {
                condition,
                then,
                otherwise,
            } => {
                self.read(condition, below.child());
                self.carry(then, below.child());
                self.carry(otherwise, below.child());
            }
            Expr::Literal(_)
            | Expr::OwnId
            | Expr::Sender
            | Expr::This
            | Expr::Table(_)
            | Expr::NextTable(_)
            | Expr::Input(_)
            | Expr::Context(_)
            | Expr::CausedBy(_)
            | Expr::CallerIs(_)
            | Expr::AgentKindIs(_)
            | Expr::Bound(_)
            | Expr::Field { .. }
            | Expr::Stamp { .. }
            | Expr::Unary(..)
            | Expr::Binary(..)
            | Expr::Many(ManyOp::And | ManyOp::Or, _)
            | Expr::With { .. }
            | Expr::Put { .. }
            | Expr::Match { .. }
            | Expr::Bind { .. }
            | Expr::Fold { .. }
            | Expr::CronNext { .. }
            | Expr::Digest(_)
            | Expr::Calendar { .. } => {
                let side = self.side(expr);
                self.reach(expr, &side, below.child());
            }
        }
    }

    /// A difference of two members, or a member moved by a literal, compared with a literal or a member: the members
    /// meet in one class whose values are tried at that offset from each other. Whether it was one.
    fn difference(&mut self, one: &Expr, two: &Expr, below: &Below) -> bool {
        let (term, other) = match (self.term(one), self.term(two)) {
            (Some(term), None) => (term, self.side(two)),
            (None, Some(term)) => (term, self.side(one)),
            (Some(_), Some(_)) | (None, None) => return false,
        };
        match (term, other) {
            (Term::Moved(node, by, added), Side::Literal(value)) => {
                let Some(at) = moved(&value, &by, !added) else {
                    return false;
                };
                self.seen.compared.push((node, at));
            }
            (Term::Moved(node, by, _), Side::Node(other)) => {
                self.seen.equated.push(node.clone());
                self.seen.offsets.push((node.clone(), by));
                self.seen.joined.push((node, other));
            }
            (Term::Less(node, other), Side::Literal(value)) => {
                self.seen.equated.push(node.clone());
                self.seen.offsets.push((node.clone(), value));
                self.seen.joined.push((node, other));
            }
            (Term::Less(..), Side::Node(_) | Side::Other) | (Term::Moved(..), Side::Other) => return false,
        }
        self.read_terms(one, below);
        self.read_terms(two, below);
        true
    }

    /// The row keys the nodes of a term or a side are read by.
    fn read_terms(&mut self, expr: &Expr, below: &Below) {
        if let Expr::Binary(BinaryOp::Add | BinaryOp::Subtract, one, two) = expr {
            self.read_row_key(one, below.child());
            self.read_row_key(two, below.child());
        } else {
            self.read_row_key(expr, below.child());
        }
    }

    /// A node moved by a literal, or one node less another.
    fn term(&self, expr: &Expr) -> Option<Term> {
        let (added, one, two) = if let Expr::Binary(BinaryOp::Add, one, two) = expr {
            (true, one, two)
        } else if let Expr::Binary(BinaryOp::Subtract, one, two) = expr {
            (false, one, two)
        } else {
            return None;
        };
        match (self.side(one), self.side(two)) {
            (Side::Node(node), Side::Literal(by)) => Some(Term::Moved(node, by, added)),
            (Side::Literal(by), Side::Node(node)) if added => Some(Term::Moved(node, by, true)),
            (Side::Node(node), Side::Node(other)) if !added => Some(Term::Less(node, other)),
            (Side::Literal(_), Side::Node(_))
            | (Side::Node(_), Side::Node(_) | Side::Other)
            | (Side::Other, Side::Node(_))
            | (Side::Literal(_) | Side::Other, Side::Literal(_) | Side::Other) => None,
        }
    }

    fn compare(&mut self, one: &Expr, two: &Expr, below: &Below) {
        if self.difference(one, two, below) {
            return;
        }
        let (first, second) = (self.side(one), self.side(two));
        self.reach(one, &first, below.child());
        self.reach(two, &second, below.child());
        match (first, second) {
            (Side::Literal(value), Side::Node(node)) | (Side::Node(node), Side::Literal(value)) => {
                self.seen.compared.push((node, value));
            }
            (Side::Node(one), Side::Node(two)) => {
                self.seen.equated.push(one.clone());
                self.seen.joined.push((one, two));
            }
            (Side::Node(node), Side::Other) | (Side::Other, Side::Node(node)) => self.seen.unsure.push(node),
            (Side::Literal(_) | Side::Other, Side::Literal(_) | Side::Other) => {}
        }
    }

    /// Does this set hold this item? Against a set of literals, it is an item's comparison with each.
    fn contains(&mut self, set: &Expr, item: &Expr, below: &Below) {
        let side = self.side(item);
        self.reach(item, &side, below.child());
        match (literal_members(set), side) {
            (Some(members), Side::Node(node)) => {
                for member in members {
                    self.seen.compared.push((node.clone(), member));
                }
            }
            (None, Side::Node(node)) => {
                self.seen.unsure.push(node);
                self.read(set, below.child());
            }
            (Some(_) | None, Side::Literal(_) | Side::Other) => self.read(set, below.child()),
        }
    }

    fn binder(&self, name: &Name) -> Holds {
        let found = self.bound.iter().rev().find(|(bound, _)| bound == name);
        found.map_or(Holds::Unknown, |(_, holds)| holds.clone())
    }

    /// What reads a value whole reads of each record it may hold: all of it.
    fn whole(&mut self, holds: Holds) {
        match holds {
            Holds::Nothing => {}
            Holds::Rows(record) => {
                self.seen.whole.insert(record);
            }
            Holds::Unknown => self.seen.lost = true,
        }
    }

    /// Reads an expression whose items are gone through, counted or keyed, but not read whole.
    fn read_items(&mut self, expr: &Expr, depth: DepthLeft) {
        if let Expr::Table(_) | Expr::NextTable(_) = expr {
            return;
        }
        if let Expr::Bind {
            op: BindOp::Filter,
            over,
            bound,
            body,
        } = expr
        {
            let Ok(below) = depth.deeper() else {
                self.seen.lost = true;
                return;
            };
            self.read_items(over, below.child());
            let holds = self.holds(over, below.child());
            self.bound.push((bound.clone(), holds));
            self.read(body, below.child());
            self.bound.pop();
            return;
        }
        self.read(expr, depth);
    }

    /// Reads an expression in a place that uses its value as it is.
    fn read(&mut self, expr: &Expr, depth: DepthLeft) {
        let Ok(below) = depth.deeper() else {
            self.seen.lost = true;
            return;
        };
        match expr {
            Expr::Literal(_)
            | Expr::OwnId
            | Expr::Sender
            | Expr::Context(_)
            | Expr::CausedBy(_)
            | Expr::CallerIs(_)
            | Expr::AgentKindIs(_) => {}
            Expr::Input(key) => {
                if self.at.actions.is_empty() {
                    self.seen.lost = true;
                }
                for (record, action) in &self.at.actions {
                    let node = Node::Input((*record).clone(), (*action).clone(), key.clone());
                    self.seen.unsure.push(node);
                }
            }
            Expr::Field { of, .. } => match self.side(expr) {
                Side::Node(node) => {
                    self.seen.unsure.push(node);
                    self.read_row_key(expr, below.child());
                }
                Side::Literal(_) | Side::Other => self.read(of, below.child()),
            },
            // A stamp is no input's value, so only the record it is read of matters.
            Expr::Stamp { of, .. } => {
                if is_row(of) {
                    self.read_row_key(expr, below.child());
                } else {
                    self.read(of, below.child());
                }
            }
            Expr::This => match self.at.this {
                Some(record) => {
                    self.seen.whole.insert(record.clone());
                }
                None => self.seen.lost = true,
            },
            Expr::Table(record) | Expr::NextTable(record) => {
                self.seen.whole.insert(record.clone());
            }
            Expr::Bound(name) => {
                let holds = self.binder(name);
                self.whole(holds);
            }
            Expr::Unary(op, inner) => match op {
                UnaryOp::Size | UnaryOp::Length | UnaryOp::Keys => self.read_items(inner, below.child()),
                UnaryOp::Not
                | UnaryOp::Negate
                | UnaryOp::Head
                | UnaryOp::Tail
                | UnaryOp::PersonOf
                | UnaryOp::ParentOf => {
                    self.read(inner, below.child());
                }
            },
            Expr::Binary(op, one, two) => match op {
                BinaryOp::Equal
                | BinaryOp::NotEqual
                | BinaryOp::Less
                | BinaryOp::LessOrEqual
                | BinaryOp::Greater
                | BinaryOp::GreaterOrEqual => self.compare(one, two, &below),
                BinaryOp::Contains => self.contains(one, two, &below),
                BinaryOp::Implies
                | BinaryOp::Iff
                | BinaryOp::Add
                | BinaryOp::Subtract
                | BinaryOp::Multiply
                | BinaryOp::Divide
                | BinaryOp::Remainder
                | BinaryOp::TimePlus
                | BinaryOp::TimeBetween
                | BinaryOp::Union
                | BinaryOp::Intersection
                | BinaryOp::Difference
                | BinaryOp::IsSubset
                | BinaryOp::Append
                | BinaryOp::Concat
                | BinaryOp::At
                | BinaryOp::Get
                | BinaryOp::ChildId => {
                    self.read(one, below.child());
                    self.read(two, below.child());
                }
            },
            Expr::Many(_, items) | Expr::Format { values: items, .. } => {
                for item in items {
                    self.read(item, below.child());
                }
            }
            Expr::If {
                condition: one,
                then: two,
                otherwise: three,
            }
            | Expr::Put {
                map: one,
                key: two,
                value: three,
            } => {
                for part in [one, two, three] {
                    self.read(part, below.child());
                }
            }
            Expr::MakeRecord(fields) => {
                for (_, value) in fields.iter() {
                    self.read(value, below.child());
                }
            }
            Expr::With { of, field, value } => {
                self.seen.rebuilt.insert(field.clone());
                self.read(of, below.child());
                self.read(value, below.child());
            }
            Expr::MakeMap(entries) => {
                for (key, value) in entries {
                    self.read(key, below.child());
                    self.read(value, below.child());
                }
            }
            Expr::Variant { payload, .. } => {
                if let Some(payload) = payload {
                    self.read(payload, below.child());
                }
            }
            Expr::Match { on, arms } => {
                self.read(on, below.child());
                let holds = self.holds(on, below.child());
                for arm in arms {
                    self.bound
                        .extend(arm.bound.iter().map(|bound| (bound.clone(), holds.clone())));
                    self.read(&arm.body, below.child());
                    if arm.bound.is_some() {
                        self.bound.pop();
                    }
                }
            }
            Expr::Bind { op, over, bound, body } => {
                let holds = self.holds(over, below.child());
                // A filter's value is the records it keeps, read whole here.
                if *op == BindOp::Filter {
                    self.whole(holds.clone());
                }
                self.read_items(over, below.child());
                self.bound.push((bound.clone(), holds));
                self.read(body, below.child());
                self.bound.pop();
            }
            Expr::Fold {
                over,
                start,
                total,
                bound,
                body,
            } => {
                self.read_items(over, below.child());
                self.read(start, below.child());
                let total_holds = self.fold_holds(over, start, (total, bound, body), &below);
                let item = self.holds(over, below.child());
                self.bound.push((total.clone(), total_holds));
                self.bound.push((bound.clone(), item));
                self.read(body, below.child());
                self.bound.pop();
                self.bound.pop();
            }
            Expr::CronNext { after: of, .. } | Expr::Digest(of) | Expr::Calendar { of, .. } => {
                self.read(of, below.child());
            }
        }
    }

    /// What a fold's total may hold: what it starts with, or what its body gives from that and an item.
    fn fold_holds(
        &mut self,
        over: &Expr,
        start: &Expr,
        (total, bound, body): (&Name, &Name, &Expr),
        below: &Below,
    ) -> Holds {
        let item = self.holds(over, below.child());
        let started = self.holds(start, below.child());
        self.bound.push((total.clone(), started.clone()));
        self.bound.push((bound.clone(), item));
        let given = self.holds(body, below.child());
        self.bound.pop();
        self.bound.pop();
        merged(started, given)
    }

    /// What records an expression's value may hold.
    fn holds(&mut self, expr: &Expr, depth: DepthLeft) -> Holds {
        let Ok(below) = depth.deeper() else {
            return Holds::Unknown;
        };
        match expr {
            Expr::Table(record) | Expr::NextTable(record) => Holds::Rows(record.clone()),
            Expr::This => self
                .at
                .this
                .map_or(Holds::Unknown, |record| Holds::Rows(record.clone())),
            Expr::Bound(name) => self.binder(name),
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
            | Expr::Calendar { .. } => Holds::Nothing,
            Expr::Unary(op, inner) => match op {
                UnaryOp::Head | UnaryOp::Tail => self.holds(inner, below.child()),
                UnaryOp::Keys => {
                    if let Expr::Table(_) | Expr::NextTable(_) = inner.as_ref() {
                        Holds::Nothing
                    } else {
                        self.holds(inner, below.child())
                    }
                }
                UnaryOp::Not
                | UnaryOp::Negate
                | UnaryOp::Size
                | UnaryOp::Length
                | UnaryOp::PersonOf
                | UnaryOp::ParentOf => Holds::Nothing,
            },
            Expr::Binary(op, one, two) => match op {
                BinaryOp::Union
                | BinaryOp::Intersection
                | BinaryOp::Difference
                | BinaryOp::Append
                | BinaryOp::Concat => {
                    let first = self.holds(one, below.child());
                    merged(first, self.holds(two, below.child()))
                }
                BinaryOp::At | BinaryOp::Get => self.holds(one, below.child()),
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
                | BinaryOp::ChildId => Holds::Nothing,
            },
            Expr::Many(op, items) => match op {
                ManyOp::And | ManyOp::Or => Holds::Nothing,
                ManyOp::MakeSet | ManyOp::MakeList => self.holds_any(items.iter(), &below),
            },
            Expr::If { then, otherwise, .. } => self.holds_any([then.as_ref(), otherwise.as_ref()], &below),
            Expr::MakeRecord(fields) => self.holds_any(fields.iter().map(|(_, value)| value), &below),
            Expr::With { of, value, .. } => self.holds_any([of.as_ref(), value.as_ref()], &below),
            Expr::MakeMap(entries) => {
                let parts = entries.iter().flat_map(|(key, value)| [key, value]);
                self.holds_any(parts, &below)
            }
            Expr::Put { map, key, value } => self.holds_any([map.as_ref(), key.as_ref(), value.as_ref()], &below),
            Expr::Variant { payload, .. } => self.holds_any(payload.as_deref(), &below),
            Expr::Match { on, arms } => {
                let on_holds = self.holds(on, below.child());
                let mut holds = Holds::Nothing;
                for arm in arms {
                    self.bound
                        .extend(arm.bound.iter().map(|bound| (bound.clone(), on_holds.clone())));
                    holds = merged(holds, self.holds(&arm.body, below.child()));
                    if arm.bound.is_some() {
                        self.bound.pop();
                    }
                }
                holds
            }
            Expr::Bind { op, over, bound, body } => match op {
                BindOp::ForAll | BindOp::Exists => Holds::Nothing,
                BindOp::Filter => self.holds(over, below.child()),
                BindOp::Transform => {
                    let item = self.holds(over, below.child());
                    self.bound.push((bound.clone(), item));
                    let holds = self.holds(body, below.child());
                    self.bound.pop();
                    holds
                }
            },
            Expr::Fold {
                over,
                start,
                total,
                bound,
                body,
            } => self.fold_holds(over, start, (total, bound, body), &below),
        }
    }

    fn holds_any<'e>(&mut self, parts: impl IntoIterator<Item = &'e Expr>, below: &Below) -> Holds {
        let mut holds = Holds::Nothing;
        for part in parts {
            holds = merged(holds, self.holds(part, below.child()));
        }
        holds
    }
}
