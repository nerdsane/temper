//! The generated runtime checks: every move, a kernel move included, checks each safety rule whose reads
//! stay inside its own actor, on the exact next records the one step computed (S-VERIFY-06).
//!
//! A check comes only from `generate_checks`, which only reads the IR's list of rules and copies what
//! each says, so none is written by hand and it can't read another field than its rule does. It takes no
//! verdict, so a proven rule is checked like any other: this also catches the prover's mistakes.
//! `Reads` is what a check reads, which the gate compares with what the rule reads in the IR.
//!
//! A rule on one record is checked on each record the move wrote, and those are what can have changed.
//! A rule that reads the tables of another actor's types has no check: it can't be read in one actor's
//! transaction, and S-VERIFY-03's proof is what holds it.

use alloc::collections::BTreeSet;
use alloc::vec;
use alloc::vec::Vec;

use temper_ir::kinds::App;
use temper_ir::kinds::Sentence;
use temper_ir::kinds::action::Action;
use temper_ir::kinds::expr::Expr;
use temper_ir::kinds::rule::{Rule, RuleForm};
use temper_ir::limits::{Below, DepthLeft, RECURSION};
use temper_ir::values::Name;

use crate::interpret::{Frame, Refusal, Tables, Transition, evaluate, table_of};
use crate::value_side::{Step, ValueSide};
/*@ use crate::interpret::{means, names_are_ordered}; @*/
/*@ use crate::value_side::{Asked, StepError, copies_are_the_term}; @*/
/*@ use temper_ir::kinds::record::Record; @*/
/*@ use temper_ir::kinds::{first_record, gone_up, group_top}; @*/
/*@ use vstd::std_specs::iter::IteratorSpec; @*/

/*@ data { @*/

/// What an expression reads of an actor's records.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reads {
    /// Each field read, by record type and name.
    pub fields: BTreeSet<(Name, Name)>,
    /// Each table read as it stands: the records a rule is about.
    pub tables: BTreeSet<Name>,
    /// Each table read after the move, by a step rule.
    pub next_tables: BTreeSet<Name>,
}

/*@ } @*/

impl Reads {
    /// What this expression reads, at every level it can be read at: the step stops past `RECURSION`, and the
    /// loader refuses a deeper expression.
    pub fn of(holds: &Expr) -> Self {
        Self::within(holds, DepthLeft::of(RECURSION))
    }

    /// Every record type these reads touch.
    pub fn record_types(&self) -> impl Iterator<Item = &Name> {
        self.each_type().into_iter()
    }
}

/*@ verus! { @*/

/*@
/// BTreeSet's insert and walk need their key's order to be lawful. Names and pairs of them are in the derived
/// orders of their text, which are rustc's and in C-12's trusted base.
pub open spec fn reads_are_ordered() -> bool {
    &&& names_are_ordered()
    &&& vstd::std_specs::btree::key_obeys_cmp_spec::<(Name, Name)>()
}

/// `inner` is `root` or inside it, within this many levels. Past them the step stops, as `eval` does.
pub open spec fn within(root: Expr, inner: Expr, levels: nat) -> bool
    decreases levels,
{
    levels > 0 && (root == inner
        || exists|part: Expr| #[trigger] root.holds_part(part) && within(part, inner, (levels - 1) as nat))
}

/// The field of a record type that reading this expression reads, if it is one that does.
pub open spec fn field_read(expr: Expr) -> Option<(Seq<char>, Seq<char>)> {
    match expr {
        Expr::Field { record, field, .. } => Some((record@, field@)),
        _ => None,
    }
}

/// The table that reading this expression reads as it stands, if it is one that does.
pub open spec fn table_read(expr: Expr) -> Option<Seq<char>> {
    match expr {
        Expr::Table(record) => Some(record@),
        _ => None,
    }
}

/// The table that reading this expression reads after the move, if it is one that does.
pub open spec fn next_table_read(expr: Expr) -> Option<Seq<char>> {
    match expr {
        Expr::NextTable(record) => Some(record@),
        _ => None,
    }
}

pub open spec fn holds_field(reads: Reads, record: Seq<char>, field: Seq<char>) -> bool {
    exists|pair: (Name, Name)| #[trigger] reads.fields@.contains(pair) && pair.0@ == record && pair.1@ == field
}

pub open spec fn holds_table(reads: Reads, record: Seq<char>) -> bool {
    exists|name: Name| #[trigger] reads.tables@.contains(name) && name@ == record
}

pub open spec fn holds_next_table(reads: Reads, record: Seq<char>) -> bool {
    exists|name: Name| #[trigger] reads.next_tables@.contains(name) && name@ == record
}

/// These reads hold what this expression reads at every level it can be read at, and nothing else.
pub open spec fn reads_just(holds: Expr, levels: nat, reads: Reads) -> bool {
    &&& forall|record: Seq<char>, field: Seq<char>| #[trigger] holds_field(reads, record, field)
        <==> exists|inner: Expr| within(holds, inner, levels) && #[trigger] field_read(inner) == Some((record, field))
    &&& forall|record: Seq<char>| #[trigger] holds_table(reads, record)
        <==> exists|inner: Expr| within(holds, inner, levels) && #[trigger] table_read(inner) == Some(record)
    &&& forall|record: Seq<char>| #[trigger] holds_next_table(reads, record)
        <==> exists|inner: Expr| within(holds, inner, levels) && #[trigger] next_table_read(inner) == Some(record)
}

/// This expression reads this record type, at a level it can be read at.
pub open spec fn reads_type(holds: Expr, levels: nat, record: Seq<char>) -> bool {
    exists|inner: Expr| #[trigger] within(holds, inner, levels) && {
        ||| field_read(inner) matches Some(pair) && pair.0 == record
        ||| table_read(inner) == Some(record)
        ||| next_table_read(inner) == Some(record)
    }
}

/// Every record type this expression reads is of one entity group, and so of one actor.
pub open spec fn stays_in_one_group(app: App, holds: Expr, levels: nat) -> bool {
    forall|one: Name, other: Name| reads_type(holds, levels, one@) && reads_type(holds, levels, other@)
        ==> #[trigger] group_top(app, one)@ == #[trigger] group_top(app, other)@
}

proof fn lemma_within_more(root: Expr, inner: Expr, levels: nat, more: nat)
    requires
        within(root, inner, levels),
        levels <= more,
    ensures
        within(root, inner, more),
    decreases levels,
{
    if root != inner {
        let part = choose|part: Expr| #[trigger] root.holds_part(part) && within(part, inner, (levels - 1) as nat);
        lemma_within_more(part, inner, (levels - 1) as nat, (more - 1) as nat);
    }
}

proof fn lemma_within_part(root: Expr, inner: Expr, part: Expr, levels: nat)
    requires
        within(root, inner, levels),
        inner.holds_part(part),
    ensures
        within(root, part, levels + 1),
    decreases levels,
{
    if root == inner {
        assert(within(part, part, levels));
    } else {
        let next = choose|next: Expr| #[trigger] root.holds_part(next) && within(next, inner, (levels - 1) as nat);
        lemma_within_part(next, inner, part, (levels - 1) as nat);
    }
}

proof fn lemma_one_group_reads_only_the_name(records: Seq<Record>, one: Name, other: Name)
    requires
        one@ == other@,
    ensures
        first_record(records, one) == first_record(records, other),
    decreases records.len(),
{
    if records.len() > 0 {
        lemma_one_group_reads_only_the_name(records.drop_last(), one, other);
    }
}

proof fn lemma_gone_up_reads_only_the_name(app: App, one: Name, other: Name, steps: nat)
    requires
        one@ == other@,
    ensures
        gone_up(app, one, steps)@ == gone_up(app, other, steps)@,
    decreases steps,
{
    if steps > 0 {
        let (below_one, below_other) = (gone_up(app, one, (steps - 1) as nat), gone_up(app, other, (steps - 1) as nat));
        lemma_gone_up_reads_only_the_name(app, one, other, (steps - 1) as nat);
        lemma_one_group_reads_only_the_name(app.records@, below_one, below_other);
    }
}

/// These reads touch this record type.
pub open spec fn touches(reads: Reads, record: Name) -> bool {
    ||| exists|pair: (Name, Name)| #[trigger] reads.fields@.contains(pair) && pair.0 == record
    ||| reads.tables@.contains(record)
    ||| reads.next_tables@.contains(record)
}

/// What a walk has read holds what this expression reads itself.
spec fn noted(expr: Expr, reads: Reads) -> bool {
    &&& field_read(expr) matches Some(pair) ==> holds_field(reads, pair.0, pair.1)
    &&& table_read(expr) matches Some(record) ==> holds_table(reads, record)
    &&& next_table_read(expr) matches Some(record) ==> holds_next_table(reads, record)
}

/// What a walk has read holds nothing but what these expressions read themselves.
spec fn only_from(reads: Reads, seen: Set<Expr>) -> bool {
    &&& forall|record: Seq<char>, field: Seq<char>| #[trigger] holds_field(reads, record, field)
        ==> exists|inner: Expr| seen.contains(inner) && #[trigger] field_read(inner) == Some((record, field))
    &&& forall|record: Seq<char>| #[trigger] holds_table(reads, record)
        ==> exists|inner: Expr| seen.contains(inner) && #[trigger] table_read(inner) == Some(record)
    &&& forall|record: Seq<char>| #[trigger] holds_next_table(reads, record)
        ==> exists|inner: Expr| seen.contains(inner) && #[trigger] next_table_read(inner) == Some(record)
}

/// These reads hold all of those, and past them only what this expression reads itself.
spec fn grew_by(before: Reads, after: Reads, expr: Expr) -> bool {
    &&& forall|pair: (Name, Name)| #[trigger] after.fields@.contains(pair)
        <== before.fields@.contains(pair)
    &&& forall|name: Name| #[trigger] after.tables@.contains(name) <== before.tables@.contains(name)
    &&& forall|name: Name| #[trigger] after.next_tables@.contains(name) <== before.next_tables@.contains(name)
    &&& forall|pair: (Name, Name)| #[trigger] after.fields@.contains(pair)
        ==> before.fields@.contains(pair) || field_read(expr) == Some((pair.0@, pair.1@))
    &&& forall|name: Name| #[trigger] after.tables@.contains(name)
        ==> before.tables@.contains(name) || table_read(expr) == Some(name@)
    &&& forall|name: Name| #[trigger] after.next_tables@.contains(name)
        ==> before.next_tables@.contains(name) || next_table_read(expr) == Some(name@)
}

proof fn lemma_reads_just(holds: Expr, levels: nat, reads: Reads, seen: Set<Expr>)
    requires
        forall|expr: Expr| seen.contains(expr) ==> within(holds, expr, levels),
        forall|expr: Expr| within(holds, expr, levels) ==> seen.contains(expr),
        forall|expr: Expr| seen.contains(expr) ==> noted(expr, reads),
        only_from(reads, seen),
    ensures
        reads_just(holds, levels, reads),
{
    assert forall|record: Seq<char>, field: Seq<char>| #[trigger] holds_field(reads, record, field)
        <== exists|inner: Expr| within(holds, inner, levels) && #[trigger] field_read(inner) == Some((record, field)) by {
        if exists|inner: Expr| within(holds, inner, levels) && #[trigger] field_read(inner) == Some((record, field)) {
            let inner = choose|inner: Expr| within(holds, inner, levels) && #[trigger] field_read(inner) == Some((record, field));
            assert(noted(inner, reads));
        }
    }
    assert forall|record: Seq<char>| #[trigger] holds_table(reads, record)
        <== exists|inner: Expr| within(holds, inner, levels) && #[trigger] table_read(inner) == Some(record) by {
        if exists|inner: Expr| within(holds, inner, levels) && #[trigger] table_read(inner) == Some(record) {
            let inner = choose|inner: Expr| within(holds, inner, levels) && #[trigger] table_read(inner) == Some(record);
            assert(noted(inner, reads));
        }
    }
    assert forall|record: Seq<char>| #[trigger] holds_next_table(reads, record)
        <== exists|inner: Expr| within(holds, inner, levels) && #[trigger] next_table_read(inner) == Some(record) by {
        if exists|inner: Expr| within(holds, inner, levels) && #[trigger] next_table_read(inner) == Some(record) {
            let inner = choose|inner: Expr| within(holds, inner, levels) && #[trigger] next_table_read(inner) == Some(record);
            assert(noted(inner, reads));
        }
    }
}

proof fn lemma_grew_keeps(before: Reads, after: Reads, current: Expr, seen: Set<Expr>)
    requires
        grew_by(before, after, current),
        noted(current, after),
        forall|expr: Expr| seen.contains(expr) ==> noted(expr, before),
        only_from(before, seen),
    ensures
        forall|expr: Expr| seen.insert(current).contains(expr) ==> noted(expr, after),
        only_from(after, seen.insert(current)),
{
    assert forall|expr: Expr| seen.insert(current).contains(expr) implies noted(expr, after) by {
        if expr != current {
            assert(noted(expr, before));
            match field_read(expr) {
                Some(pair) => {
                    let held = choose|held: (Name, Name)| #[trigger] before.fields@.contains(held) && held.0@ == pair.0 && held.1@ == pair.1;
                    assert(after.fields@.contains(held));
                },
                None => {},
            }
            match table_read(expr) {
                Some(record) => {
                    let held = choose|held: Name| #[trigger] before.tables@.contains(held) && held@ == record;
                    assert(after.tables@.contains(held));
                },
                None => {},
            }
            match next_table_read(expr) {
                Some(record) => {
                    let held = choose|held: Name| #[trigger] before.next_tables@.contains(held) && held@ == record;
                    assert(after.next_tables@.contains(held));
                },
                None => {},
            }
        }
    }
    let all = seen.insert(current);
    assert forall|record: Seq<char>, field: Seq<char>| #[trigger] holds_field(after, record, field)
        implies exists|inner: Expr| all.contains(inner) && #[trigger] field_read(inner) == Some((record, field)) by {
        let held = choose|held: (Name, Name)| #[trigger] after.fields@.contains(held) && held.0@ == record && held.1@ == field;
        if before.fields@.contains(held) {
            assert(holds_field(before, record, field));
            let inner = choose|inner: Expr| seen.contains(inner) && #[trigger] field_read(inner) == Some((record, field));
            assert(all.contains(inner));
        } else {
            assert(all.contains(current));
        }
    }
    assert forall|record: Seq<char>| #[trigger] holds_table(after, record)
        implies exists|inner: Expr| all.contains(inner) && #[trigger] table_read(inner) == Some(record) by {
        let held = choose|held: Name| #[trigger] after.tables@.contains(held) && held@ == record;
        if before.tables@.contains(held) {
            assert(holds_table(before, record));
            let inner = choose|inner: Expr| seen.contains(inner) && #[trigger] table_read(inner) == Some(record);
            assert(all.contains(inner));
        } else {
            assert(all.contains(current));
        }
    }
    assert forall|record: Seq<char>| #[trigger] holds_next_table(after, record)
        implies exists|inner: Expr| all.contains(inner) && #[trigger] next_table_read(inner) == Some(record) by {
        let held = choose|held: Name| #[trigger] after.next_tables@.contains(held) && held@ == record;
        if before.next_tables@.contains(held) {
            assert(holds_next_table(before, record));
            let inner = choose|inner: Expr| seen.contains(inner) && #[trigger] next_table_read(inner) == Some(record);
            assert(all.contains(inner));
        } else {
            assert(all.contains(current));
        }
    }
}
@*/

impl Reads {
    /// Adds what reading this expression itself reads.
    fn note(&mut self, current: &Expr)
    /*@
        requires
            reads_are_ordered(),
        ensures
            noted(*current, *final(self)),
            grew_by(*old(self), *final(self), *current),
    @*/
    {
        match current {
            Expr::Field { record, field, .. } => {
                let pair = (record.clone(), field.clone());
                /*@ let ghost held = pair; @*/
                self.fields.insert(pair);
                /*@ proof { assert(self.fields@.contains(held)); } @*/
            }
            Expr::Table(record) => {
                let name = record.clone();
                /*@ let ghost held = name; @*/
                self.tables.insert(name);
                /*@ proof { assert(self.tables@.contains(held)); } @*/
            }
            Expr::NextTable(record) => {
                let name = record.clone();
                /*@ let ghost held = name; @*/
                self.next_tables.insert(name);
                /*@ proof { assert(self.next_tables@.contains(held)); } @*/
            }
            Expr::Literal(_)
            | Expr::Bound(_)
            | Expr::This
            | Expr::OwnId
            | Expr::Sender
            | Expr::Input(_)
            | Expr::Context(_)
            | Expr::CausedBy(_)
            | Expr::CallerIs(_)
            | Expr::AgentKindIs(_)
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
            | Expr::Calendar { .. } => {}
        }
    }

    /// What this expression reads, level by level, so that the walk ends whatever it is given.
    fn within(holds: &Expr, depth: DepthLeft) -> Self /*@ named reads @*/
    /*@
        requires
            reads_are_ordered(),
        ensures
            reads_just(*holds, depth.levels(), reads),
    @*/ {
        let mut reads = Self {
            fields: BTreeSet::new(),
            tables: BTreeSet::new(),
            next_tables: BTreeSet::new(),
        };
        let mut level: Vec<&Expr> = vec![holds];
        let mut left = depth;
        /*@ let ghost total = depth.levels(); @*/
        /*@ let ghost mut seen = Set::<Expr>::empty(); @*/
        /*@
        proof {
            assert(level@[0] == *holds);
            assert(within(*holds, *holds, 1));
            assert forall|expr: Expr| within(*holds, expr, total)
                implies exists|from: int| 0 <= from < level@.len() && within(*level@[from], expr, total) by {
                assert(within(*level@[0], expr, total));
            }
        }
        @*/
        loop
        /*@
            invariant
                reads_are_ordered(),
                left.levels() <= total,
                forall|at: int| 0 <= at < level@.len() ==> within(*holds, *level@[at], (total - left.levels() + 1) as nat),
                forall|expr: Expr| seen.contains(expr) ==> within(*holds, expr, total),
                forall|expr: Expr| seen.contains(expr) ==> noted(expr, reads),
                only_from(reads, seen),
                forall|expr: Expr| within(*holds, expr, total) ==> seen.contains(expr)
                    || exists|from: int| 0 <= from < level@.len() && within(*level@[from], expr, left.levels()),
            ensures
                left.levels() == 0,
                forall|expr: Expr| seen.contains(expr) ==> within(*holds, expr, total),
                forall|expr: Expr| seen.contains(expr) ==> noted(expr, reads),
                only_from(reads, seen),
                forall|expr: Expr| within(*holds, expr, total) ==> seen.contains(expr),
            decreases left.levels(),
        @*/
        {
            let mut next: Vec<&Expr> = Vec::new();
            let Ok(below) = left.deeper() else {
                /*@
                proof {
                    assert forall|expr: Expr| within(*holds, expr, total) implies seen.contains(expr) by {
                        if !seen.contains(expr) {
                            let from = choose|from: int| 0 <= from < level@.len() && within(*level@[from], expr, left.levels());
                            assert(!within(*level@[from], expr, 0));
                        }
                    }
                }
                @*/
                break;
            };
            for current in /*@ it: @*/ level.iter()
            /*@
                invariant
                    reads_are_ordered(),
                    left.levels() > 0,
                    below.levels() == left.levels() - 1,
                    left.levels() <= total,
                    forall|at: int| 0 <= at < level@.len() ==> within(*holds, *level@[at], (total - left.levels() + 1) as nat),
                    forall|at: int| 0 <= at < next@.len() ==> within(*holds, *next@[at], (total - left.levels() + 2) as nat),
                    forall|expr: Expr| seen.contains(expr) ==> within(*holds, expr, total),
                    forall|expr: Expr| seen.contains(expr) ==> noted(expr, reads),
                    only_from(reads, seen),
                    forall|expr: Expr| within(*holds, expr, total) ==> {
                        ||| seen.contains(expr)
                        ||| exists|from: int| it.index@ <= from < level@.len() && within(*level@[from], expr, left.levels())
                        ||| exists|from: int| 0 <= from < next@.len() && within(*next@[from], expr, below.levels())
                    },
            @*/
            {
                /*@ let ghost at = it.index@ as int; @*/
                /*@ let ghost (reads_before, seen_before, next_before) = (reads, seen, next@); @*/
                reads.note(current);
                let mut parts = current.parts();
                /*@ let ghost parts_before = parts@; @*/
                next.append(&mut parts);
                /*@
                proof {
                    lemma_grew_keeps(reads_before, reads, **current, seen_before);
                    seen = seen.insert(**current);
                    assert(*level@[at] == **current);
                    let before = (total - left.levels() + 1) as nat;
                    lemma_within_more(*holds, **current, before, total);
                    assert forall|from: int| 0 <= from < next@.len()
                        implies within(*holds, *next@[from], before + 1) by {
                        if from < next_before.len() {
                            assert(next@[from] == next_before[from]);
                        } else {
                            let part = *next@[from];
                            assert(next@[from] == parts_before[from - next_before.len()]);
                            assert(parts_before.contains(&part));
                            lemma_within_part(*holds, **current, part, before);
                        }
                    }
                    assert forall|expr: Expr| within(*holds, expr, total) implies {
                        ||| seen.contains(expr)
                        ||| exists|from: int| at + 1 <= from < level@.len() && within(*level@[from], expr, left.levels())
                        ||| exists|from: int| 0 <= from < next@.len() && within(*next@[from], expr, below.levels())
                    } by {
                        if !seen.contains(expr) {
                            if exists|from: int| 0 <= from < next_before.len() && within(*next_before[from], expr, below.levels()) {
                                let from = choose|from: int| 0 <= from < next_before.len() && within(*next_before[from], expr, below.levels());
                                assert(next@[from] == next_before[from]);
                            } else {
                                let from = choose|from: int| at <= from < level@.len() && within(*level@[from], expr, left.levels());
                                if from == at {
                                    assert(**current != expr);
                                    let part = choose|part: Expr| #[trigger] (**current).holds_part(part) && within(part, expr, (left.levels() - 1) as nat);
                                    assert(parts_before.contains(&part));
                                    let place = choose|place: int| 0 <= place < parts_before.len() && parts_before[place] == part;
                                    assert(next@[next_before.len() + place] == parts_before[place]);
                                    assert(within(*next@[next_before.len() + place], expr, below.levels()));
                                }
                            }
                        }
                    }
                }
                @*/
            }
            level = next;
            left = below.child();
        }
        /*@ proof { lemma_reads_just(*holds, total, reads, seen); } @*/
        reads
    }

    /// Every record type these reads touch, once for each way it does.
    fn each_type(&self) -> Vec<&Name> /*@ named each @*/
    /*@
        requires
            reads_are_ordered(),
        ensures
            forall|at: int| 0 <= at < each@.len() ==> touches(*self, *each@[at]),
            forall|pair: (Name, Name)| #[trigger] self.fields@.contains(pair)
                ==> exists|at: int| 0 <= at < each@.len() && *each@[at] == pair.0,
            forall|name: Name| #[trigger] self.tables@.contains(name)
                ==> exists|at: int| 0 <= at < each@.len() && *each@[at] == name,
            forall|name: Name| #[trigger] self.next_tables@.contains(name)
                ==> exists|at: int| 0 <= at < each@.len() && *each@[at] == name,
    @*/ {
        let mut each: Vec<&Name> = Vec::new();
        let pairs = self.fields.iter();
        /*@ let ghost all = pairs.remaining(); @*/
        for pair in /*@ it: @*/ pairs
        /*@
            invariant
                reads_are_ordered(),
                it.seq() == all,
                all.unref().to_set() == self.fields@,
                each@.len() == it.index@,
                forall|at: int| 0 <= at < each@.len() ==> *each@[at] == all[at].0,
        @*/
        {
            each.push(&pair.0);
        }
        /*@
        proof {
            assert forall|at: int| 0 <= at < each@.len() implies touches(*self, *each@[at]) by {
                assert(all.unref()[at] == *all[at]);
                assert(all.unref().contains(*all[at]));
                assert(all.unref().to_set().contains(*all[at]));
            }
            assert forall|pair: (Name, Name)| #[trigger] self.fields@.contains(pair)
                implies exists|at: int| 0 <= at < each@.len() && *each@[at] == pair.0 by {
                assert(all.unref().to_set().contains(pair));
                assert(all.unref().contains(pair));
                let at = choose|at: int| 0 <= at < all.unref().len() && all.unref()[at] == pair;
                assert(*each@[at] == pair.0);
            }
        }
        @*/
        names_into(&self.tables, &mut each);
        names_into(&self.next_tables, &mut each);
        /*@
        proof {
            assert forall|at: int| 0 <= at < each@.len() implies touches(*self, *each@[at]) by {
            }
        }
        @*/
        each
    }
}

/// Adds each of these names.
fn names_into<'a>(names: &'a BTreeSet<Name>, each: &mut Vec<&'a Name>)
/*@
    requires
        names_are_ordered(),
    ensures
        final(each)@.len() >= old(each)@.len(),
        forall|at: int| 0 <= at < old(each)@.len() ==> final(each)@[at] == old(each)@[at],
        forall|at: int| old(each)@.len() <= at < final(each)@.len() ==> names@.contains(*final(each)@[at]),
        forall|name: Name| #[trigger] names@.contains(name)
            ==> exists|at: int| old(each)@.len() <= at < final(each)@.len() && *final(each)@[at] == name,
@*/
{
    let walk = names.iter();
    /*@ let ghost all = walk.remaining(); @*/
    /*@ let ghost start = each@.len() as int; @*/
    for name in /*@ it: @*/ walk
    /*@
        invariant
            names_are_ordered(),
            it.seq() == all,
            all.unref().to_set() == names@,
            start == old(each)@.len(),
            each@.len() == start + it.index@,
            forall|at: int| 0 <= at < start ==> each@[at] == old(each)@[at],
            forall|at: int| 0 <= at < it.index@ ==> *each@[start + at] == *all[at],
    @*/
    {
        each.push(name);
    }
    /*@
    proof {
        assert forall|at: int| start <= at < each@.len() implies names@.contains(*each@[at]) by {
            assert(all.unref()[at - start] == *all[at - start]);
            assert(all.unref().contains(*each@[at]));
            assert(all.unref().to_set().contains(*each@[at]));
        }
        assert forall|name: Name| #[trigger] names@.contains(name)
            implies exists|at: int| start <= at < each@.len() && *each@[at] == name by {
            assert(all.unref().to_set().contains(name));
            assert(all.unref().contains(name));
            let at = choose|at: int| 0 <= at < all.unref().len() && all.unref()[at] == name;
            assert(*each@[start + at] == name);
        }
    }
    @*/
}

/*@ } @*/

/*@ data { @*/

/// Which moves a check runs on, and on what.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CheckOver {
    /// Each record of this type the move wrote, as `Expr::This`.
    EachRecordWritten { record: Name },
    /// The next records of the actor of this entity group, whose top type this names, as the tables. A
    /// rule that reads no record names none, and it runs on every move.
    NextTables { group: Option<Name> },
    /// The actor's records before the move and after it, on moves of this entity group.
    BeforeAndAfter { group: Name },
}

/// One rule's check on every move. Only `generate_checks` makes one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GeneratedCheck {
    rule: Name,
    sentence: Sentence,
    over: CheckOver,
    holds: Expr,
    reads: Reads,
}

/*@ } @*/

impl GeneratedCheck {
    /// What is wrong with these next records, if anything.
    pub fn run<S: ValueSide>(
        &self,
        side: &mut S,
        app: &App,
        action: &Action,
        before: &Tables<S::Term>,
        moved: &Transition<S::Term>,
    ) -> Option<Refusal> {
        self.run_within(side, app, action, before, moved, &DepthLeft::whole(RECURSION))
    }

    pub fn rule(&self) -> &Name {
        &self.rule
    }

    pub fn over(&self) -> &CheckOver {
        &self.over
    }

    pub fn holds(&self) -> &Expr {
        &self.holds
    }

    pub fn reads(&self) -> &Reads {
        &self.reads
    }
}

/*@ verus! { @*/

/*@
/// This expression means something in this frame, and a run may go on past it: the rule held there.
pub open spec fn held_in<S: ValueSide>(
    answers: spec_fn(Asked<S::Term>) -> Option<S::Term>,
    holds: Expr,
    frame: Frame<'_, S::Term>,
    levels: nat,
) -> bool {
    means::<S>(answers, holds, frame, levels) matches Some(made) && S::goes_on(made)
}

/// A move of this action is one this check runs on: its records are in the check's entity group, and a
/// rule that reads no record runs on every move.
pub open spec fn runs_on_it(over: CheckOver, app: App, action: Action) -> bool {
    match over {
        CheckOver::EachRecordWritten { record } => group_top(app, record)@ == group_top(app, action.record)@,
        CheckOver::NextTables { group: None } => true,
        CheckOver::NextTables { group: Some(group) } => group_top(app, group)@ == group_top(app, action.record)@,
        CheckOver::BeforeAndAfter { group } => group_top(app, group)@ == group_top(app, action.record)@,
    }
}

/// This frame reads this app, these records as `Expr::Table`, those as `Expr::NextTable` and this one as
/// `Expr::This`, and nothing else.
pub open spec fn reads_exactly<T>(
    frame: Frame<'_, T>,
    app: App,
    tables: Tables<T>,
    next: Option<Tables<T>>,
    own: Option<(T, T)>,
) -> bool {
    &&& frame.reads_app() == app
    &&& frame.reads_tables() == tables
    &&& frame.reads_next() == next
    &&& frame.reads_own() == own
    &&& frame.binds_nothing()
}

/// The rule held on what the move left of this record, read as the rule's own record.
pub open spec fn held_on_record<S: ValueSide>(
    answers: spec_fn(Asked<S::Term>) -> Option<S::Term>,
    holds: Expr,
    app: App,
    next: Tables<S::Term>,
    id: S::Term,
    levels: nat,
) -> bool {
    exists|row: S::Term, frame: Frame<'_, S::Term>| {
        &&& #[trigger] reads_exactly(frame, app, next, None, Some((row, id)))
        &&& held_in::<S>(answers, holds, frame, levels)
    }
}

/// The rule held in a frame that reads these records.
pub open spec fn held_on_tables<S: ValueSide>(
    answers: spec_fn(Asked<S::Term>) -> Option<S::Term>,
    holds: Expr,
    app: App,
    tables: Tables<S::Term>,
    next: Option<Tables<S::Term>>,
    levels: nat,
) -> bool {
    exists|frame: Frame<'_, S::Term>| {
        &&& #[trigger] reads_exactly(frame, app, tables, next, None)
        &&& held_in::<S>(answers, holds, frame, levels)
    }
}

/// What a check that found nothing wrong has done: if it runs on this move, the rule held on each record
/// of its type the move wrote, or on the records the move leaves, or on those and the records before them.
pub closed spec fn passed<S: ValueSide>(
    answers: spec_fn(Asked<S::Term>) -> Option<S::Term>,
    check: GeneratedCheck,
    app: App,
    action: Action,
    before: Tables<S::Term>,
    next: Tables<S::Term>,
    written: Seq<(Name, S::Term)>,
    levels: nat,
) -> bool {
    runs_on_it(check.over, app, action) ==> match check.over {
        CheckOver::EachRecordWritten { record } => forall|at: int|
            0 <= at < written.len() && (#[trigger] written[at]).0@ == record@
            ==> held_on_record::<S>(answers, check.holds, app, next, written[at].1, levels),
        CheckOver::NextTables { .. } => held_on_tables::<S>(answers, check.holds, app, next, None, levels),
        CheckOver::BeforeAndAfter { .. } => held_on_tables::<S>(answers, check.holds, app, before, Some(next), levels),
    }
}

/// Every one of these checks found nothing wrong.
pub open spec fn all_passed<S: ValueSide>(
    answers: spec_fn(Asked<S::Term>) -> Option<S::Term>,
    checks: Seq<GeneratedCheck>,
    app: App,
    action: Action,
    before: Tables<S::Term>,
    next: Tables<S::Term>,
    written: Seq<(Name, S::Term)>,
    levels: nat,
) -> bool {
    forall|at: int| 0 <= at < checks.len()
        ==> passed::<S>(answers, #[trigger] checks[at], app, action, before, next, written, levels)
}
@*/

impl GeneratedCheck {
    fn runs_on(&self, app: &App, action: &Action) -> bool /*@ named runs @*/
    /*@ ensures runs == runs_on_it(self.over, *app, *action), @*/ {
        match &self.over {
            CheckOver::EachRecordWritten { record } => app.same_group(record, &action.record),
            CheckOver::NextTables { group: None } => true,
            CheckOver::NextTables { group: Some(group) } | CheckOver::BeforeAndAfter { group } => {
                app.same_group(group, &action.record)
            }
        }
    }

    fn broken(&self) -> Refusal {
        Refusal::RuleBroken {
            rule: self.rule.clone(),
            sentence: self.sentence.clone(),
        }
    }

    /// What is wrong with these next records, if anything, with this many levels for the rule.
    pub(crate) fn run_within<S: ValueSide>(
        &self,
        side: &mut S,
        app: &App,
        action: &Action,
        before: &Tables<S::Term>,
        moved: &Transition<S::Term>,
        depth: &Below,
    ) -> Option<Refusal> /*@ named wrong @*/
    /*@
        requires
            names_are_ordered(),
            copies_are_the_term::<S::Term>(),
        ensures
            final(side).answers() == old(side).answers(),
            wrong is None ==> passed::<S>(old(side).answers(), *self, *app, *action, *before, moved.next, moved.written@, depth.levels()),
    @*/ {
        if !self.runs_on(app, action) {
            return None;
        }
        match self.run_on_it(side, app, before, moved, depth) {
            Ok(found) => found,
            Err(why) => Some(Refusal::RuleUnreadable {
                rule: self.rule.clone(),
                why,
            }),
        }
    }

    fn run_on_it<S: ValueSide>(
        &self,
        side: &mut S,
        app: &App,
        before: &Tables<S::Term>,
        moved: &Transition<S::Term>,
        depth: &Below,
    ) -> Step<Option<Refusal>> /*@ named found @*/
    /*@
        requires
            names_are_ordered(),
            copies_are_the_term::<S::Term>(),
        ensures
            final(side).answers() == old(side).answers(),
            found matches Ok(None) ==> match self.over {
                CheckOver::EachRecordWritten { record } => forall|at: int|
                    0 <= at < moved.written@.len() && (#[trigger] moved.written@[at]).0@ == record@
                    ==> held_on_record::<S>(old(side).answers(), self.holds, *app, moved.next, moved.written@[at].1, depth.levels()),
                CheckOver::NextTables { .. } => held_on_tables::<S>(old(side).answers(), self.holds, *app, moved.next, None, depth.levels()),
                CheckOver::BeforeAndAfter { .. } => held_on_tables::<S>(old(side).answers(), self.holds, *app, *before, Some(moved.next), depth.levels()),
            },
    @*/ {
        /*@ let ghost answers = side.answers(); @*/
        match &self.over {
            CheckOver::EachRecordWritten { record } => {
                for entry in /*@ it: @*/ moved.written.iter()
                /*@
                    invariant
                        names_are_ordered(),
                        copies_are_the_term::<S::Term>(),
                        (*side).answers() == answers,
                        answers == old(side).answers(),
                        forall|at: int| 0 <= at < it.index@ && (#[trigger] moved.written@[at]).0@ == record@
                            ==> held_on_record::<S>(answers, self.holds, *app, moved.next, moved.written@[at].1, depth.levels()),
                @*/
                {
                    if entry.0.same(record) {
                        let table = table_of(&moved.next, &entry.0)?;
                        let row = side.get(table, &entry.1)?;
                        let frame = Frame::over(app, &moved.next).reading_this(&row, &entry.1);
                        if !self.holds_on(side, &frame, depth)? {
                            return Ok(Some(self.broken()));
                        }
                        /*@
                        proof {
                            assert(moved.written@[it.index@ as int] == *entry);
                            assert(reads_exactly(frame, *app, moved.next, None, Some((row, entry.1))));
                        }
                        @*/
                    }
                }
                Ok(None)
            }
            CheckOver::NextTables { .. } => {
                let frame = Frame::over(app, &moved.next);
                /*@ proof { assert(reads_exactly(frame, *app, moved.next, None, None)); } @*/
                if self.holds_on(side, &frame, depth)? {
                    Ok(None)
                } else {
                    Ok(Some(self.broken()))
                }
            }
            CheckOver::BeforeAndAfter { .. } => {
                let frame = Frame::over(app, before).reading_next(&moved.next);
                /*@ proof { assert(reads_exactly(frame, *app, *before, Some(moved.next), None)); } @*/
                if self.holds_on(side, &frame, depth)? {
                    Ok(None)
                } else {
                    Ok(Some(self.broken()))
                }
            }
        }
    }

    fn holds_on<S: ValueSide>(&self, side: &mut S, frame: &Frame<'_, S::Term>, depth: &Below) -> Step<bool> /*@ named held @*/
    /*@
        requires
            names_are_ordered(),
            copies_are_the_term::<S::Term>(),
        ensures
            final(side).answers() == old(side).answers(),
            held == Ok::<bool, StepError>(true) ==> held_in::<S>(old(side).answers(), self.holds, *frame, depth.levels()),
    @*/ {
        let holds = evaluate(side, &self.holds, frame, depth.child())?;
        side.may_go_on(&holds)
    }
}

/*@ } @*/

/// Each safety rule of an app whose reads stay inside one actor, as a check. This is the only way to one. What
/// each check is and which rules get one is `plan_checks`', proved, and this copies out what each plan names.
pub fn generate_checks(app: &App) -> Vec<GeneratedCheck> {
    let plans = plan_checks(app, &DepthLeft::whole(RECURSION));
    let checks = plans.into_iter().map(|plan| GeneratedCheck {
        rule: plan.rule.name.clone(),
        sentence: plan.rule.sentence.clone(),
        over: plan.over,
        holds: plan.holds.clone(),
        reads: plan.reads,
    });
    checks.collect()
}

/*@ verus! { @*/

/*@
/// A rule gets a check unless what it says can't be checked on one actor's move: what must eventually happen,
/// what the policy decides, and what reads more than one actor's records (S-VERIFY-06).
pub open spec fn gets_a_check(app: App, form: RuleForm, levels: nat) -> bool {
    match form {
        RuleForm::SingleRecord { .. } | RuleForm::Step { .. } => true,
        RuleForm::CrossRecord { holds } => stays_in_one_group(app, holds, levels),
        RuleForm::Liveness { .. } | RuleForm::Policy { .. } => false,
    }
}

/// What a rule's check reads is what the rule says, and it runs on the moves the rule is about.
pub open spec fn checks_it(app: App, form: RuleForm, levels: nat, over: CheckOver, holds: Expr) -> bool {
    match form {
        RuleForm::SingleRecord { record, holds: said } => {
            holds == said && (over matches CheckOver::EachRecordWritten { record: named } && named@ == record@)
        },
        RuleForm::CrossRecord { holds: said } => holds == said && match over {
            // A rule that reads no record runs on every move.
            CheckOver::NextTables { group: None } => forall|record: Seq<char>| !reads_type(holds, levels, record),
            CheckOver::NextTables { group: Some(group) } => {
                &&& exists|record: Seq<char>| reads_type(holds, levels, record)
                &&& forall|record: Name| reads_type(holds, levels, record@) ==> #[trigger] group_top(app, record)@ == group@
            },
            _ => false,
        },
        RuleForm::Step { record, holds: said } => {
            holds == said && (over matches CheckOver::BeforeAndAfter { group } && group@ == group_top(app, record)@)
        },
        RuleForm::Liveness { .. } | RuleForm::Policy { .. } => false,
    }
}

/// Of these rules, those that get a check, in their order.
pub open spec fn rules_with_checks(app: App, rules: Seq<Rule>, levels: nat) -> Seq<Rule>
    decreases rules.len(),
{
    if rules.len() == 0 {
        Seq::empty()
    } else if gets_a_check(app, rules.last().form, levels) {
        rules_with_checks(app, rules.drop_last(), levels).push(rules.last())
    } else {
        rules_with_checks(app, rules.drop_last(), levels)
    }
}

proof fn lemma_touched_is_read(holds: Expr, levels: nat, reads: Reads, record: Name)
    requires
        reads_just(holds, levels, reads),
        touches(reads, record),
    ensures
        reads_type(holds, levels, record@),
{
    if reads.tables@.contains(record) {
        assert(holds_table(reads, record@));
        let inner = choose|inner: Expr| within(holds, inner, levels) && #[trigger] table_read(inner) == Some(record@);
        assert(within(holds, inner, levels));
    } else if reads.next_tables@.contains(record) {
        assert(holds_next_table(reads, record@));
        let inner = choose|inner: Expr| within(holds, inner, levels) && #[trigger] next_table_read(inner) == Some(record@);
        assert(within(holds, inner, levels));
    } else {
        let pair = choose|pair: (Name, Name)| #[trigger] reads.fields@.contains(pair) && pair.0 == record;
        assert(holds_field(reads, record@, pair.1@));
        let inner = choose|inner: Expr| within(holds, inner, levels) && #[trigger] field_read(inner) == Some((record@, pair.1@));
        assert(within(holds, inner, levels));
    }
}

/// Every record type an expression reads is one these reads touch.
proof fn lemma_read_is_touched(holds: Expr, levels: nat, reads: Reads, record: Seq<char>) -> (touched: Name)
    requires
        reads_just(holds, levels, reads),
        reads_type(holds, levels, record),
    ensures
        touches(reads, touched),
        touched@ == record,
{
    let inner = choose|inner: Expr| #[trigger] within(holds, inner, levels) && {
        ||| field_read(inner) matches Some(pair) && pair.0 == record
        ||| table_read(inner) == Some(record)
        ||| next_table_read(inner) == Some(record)
    };
    if table_read(inner) == Some(record) {
        assert(holds_table(reads, record));
        choose|name: Name| #[trigger] reads.tables@.contains(name) && name@ == record
    } else if next_table_read(inner) == Some(record) {
        assert(holds_next_table(reads, record));
        choose|name: Name| #[trigger] reads.next_tables@.contains(name) && name@ == record
    } else {
        let read = field_read(inner).unwrap();
        assert(holds_field(reads, record, read.1));
        let pair = choose|pair: (Name, Name)| #[trigger] reads.fields@.contains(pair) && pair.0@ == record && pair.1@ == read.1;
        pair.0
    }
}
@*/

/// What one rule's check is: all of it but its copy of what the rule says.
struct CheckPlan<'a> {
    rule: &'a Rule,
    over: CheckOver,
    holds: &'a Expr,
    reads: Reads,
}

/// The entity group these record types are all of, if they are, and which group that is, if there are any.
fn inside_one_actor(app: &App, each: &[&Name]) -> Option<Option<Name>> /*@ named inside @*/
/*@
    ensures
        match inside {
            None => exists|one: int, other: int| {
                &&& 0 <= one < each@.len()
                &&& 0 <= other < each@.len()
                &&& group_top(*app, *each@[one])@ != group_top(*app, *each@[other])@
            },
            Some(None) => each@.len() == 0,
            Some(Some(group)) => each@.len() > 0
                && forall|at: int| 0 <= at < each@.len() ==> group_top(*app, *each@[at])@ == group@,
        },
@*/
{
    let mut group: Option<&Name> = None;
    for record in /*@ it: @*/ each.iter()
    /*@
        invariant
            group is None <==> it.index@ == 0,
            group matches Some(top) ==> forall|at: int| 0 <= at < it.index@ ==> group_top(*app, *each@[at])@ == top@,
    @*/
    {
        let root = app.group_root(record);
        /*@ proof { assert(*each@[it.index@ as int] == **record); } @*/
        let differs = match group {
            Some(found) => !found.same(root),
            None => false,
        };
        if differs {
            /*@
            proof {
                assert(group_top(*app, *each@[0])@ == group.unwrap()@);
                assert(group_top(*app, *each@[it.index@ as int])@ != group_top(*app, *each@[0])@);
            }
            @*/
            return None;
        }
        group = Some(root);
    }
    match group {
        Some(found) => Some(Some(found.clone())),
        None => Some(None),
    }
}

/// What this rule's check is, if it gets one. What must eventually happen can't be checked on one move, and no
/// move changes the policy.
fn plan_of<'a>(app: &App, rule: &'a Rule, depth: &Below) -> Option<CheckPlan<'a>> /*@ named plan @*/
/*@
    requires
        reads_are_ordered(),
    ensures
        plan is Some <==> gets_a_check(*app, rule.form, depth.levels()),
        plan matches Some(plan) ==> {
            &&& plan.rule == rule
            &&& checks_it(*app, rule.form, depth.levels(), plan.over, *plan.holds)
            &&& reads_just(*plan.holds, depth.levels(), plan.reads)
        },
@*/
{
    /*@ let ghost levels = depth.levels(); @*/
    match &rule.form {
        RuleForm::SingleRecord { record, holds } => Some(CheckPlan {
            rule,
            over: CheckOver::EachRecordWritten { record: record.clone() },
            holds,
            reads: Reads::within(holds, depth.child()),
        }),
        RuleForm::CrossRecord { holds } => {
            let reads = Reads::within(holds, depth.child());
            let each = reads.each_type();
            let inside = inside_one_actor(app, each.as_slice());
            /*@
            proof {
                assert forall|at: int| 0 <= at < each@.len() implies reads_type(*holds, levels, each@[at]@) by {
                    lemma_touched_is_read(*holds, levels, reads, *each@[at]);
                }
                assert forall|record: Seq<char>| #[trigger] reads_type(*holds, levels, record)
                    implies exists|at: int| 0 <= at < each@.len() && each@[at]@ == record by {
                    let touched = lemma_read_is_touched(*holds, levels, reads, record);
                    if !reads.tables@.contains(touched) && !reads.next_tables@.contains(touched) {
                        let pair = choose|pair: (Name, Name)| #[trigger] reads.fields@.contains(pair) && pair.0 == touched;
                        assert(reads.fields@.contains(pair));
                    }
                }
            }
            @*/
            let Some(group) = inside else {
                /*@
                proof {
                    let (one, other) = choose|one: int, other: int| {
                        &&& 0 <= one < each@.len()
                        &&& 0 <= other < each@.len()
                        &&& group_top(*app, *each@[one])@ != group_top(*app, *each@[other])@
                    };
                    assert(reads_type(*holds, levels, (*each@[one])@));
                    assert(reads_type(*holds, levels, (*each@[other])@));
                }
                @*/
                return None;
            };
            /*@ let ghost named = group; @*/
            /*@
            proof {
                match named {
                    Some(top) => {
                        assert forall|one: Name| reads_type(*holds, levels, one@)
                            implies #[trigger] group_top(*app, one)@ == top@ by {
                            let at = choose|at: int| 0 <= at < each@.len() && each@[at]@ == one@;
                            lemma_gone_up_reads_only_the_name(*app, one, *each@[at], app.records@.len());
                        }
                        assert(reads_type(*holds, levels, (*each@[0])@));
                    },
                    None => {
                        assert forall|record: Seq<char>| !reads_type(*holds, levels, record) by {
                            if reads_type(*holds, levels, record) {
                                let at = choose|at: int| 0 <= at < each@.len() && each@[at]@ == record;
                            }
                        }
                    },
                }
            }
            @*/
            Some(CheckPlan {
                rule,
                over: CheckOver::NextTables { group },
                holds,
                reads,
            })
        }
        RuleForm::Step { record, holds } => Some(CheckPlan {
            rule,
            over: CheckOver::BeforeAndAfter {
                group: app.group_root(record).clone(),
            },
            holds,
            reads: Reads::within(holds, depth.child()),
        }),
        RuleForm::Liveness { .. } | RuleForm::Policy { .. } => None,
    }
}

/// The check of every rule that gets one, in the rules' order, and of no other.
fn plan_checks<'a>(app: &'a App, depth: &Below) -> Vec<CheckPlan<'a>> /*@ named plans @*/
/*@
    requires
        reads_are_ordered(),
    ensures
        plans@.len() == rules_with_checks(*app, app.rules@, depth.levels()).len(),
        forall|at: int| 0 <= at < plans@.len() ==> {
            &&& *plans@[at].rule == rules_with_checks(*app, app.rules@, depth.levels())[at]
            &&& checks_it(*app, plans@[at].rule.form, depth.levels(), plans@[at].over, *plans@[at].holds)
            &&& reads_just(*plans@[at].holds, depth.levels(), plans@[at].reads)
        },
@*/
{
    let mut plans: Vec<CheckPlan<'a>> = Vec::new();
    for rule in /*@ it: @*/ app.rules.iter()
    /*@
        invariant
            reads_are_ordered(),
            plans@.len() == rules_with_checks(*app, app.rules@.take(it.index@ as int), depth.levels()).len(),
            forall|at: int| 0 <= at < plans@.len() ==> {
                &&& *plans@[at].rule == rules_with_checks(*app, app.rules@.take(it.index@ as int), depth.levels())[at]
                &&& checks_it(*app, plans@[at].rule.form, depth.levels(), plans@[at].over, *plans@[at].holds)
                &&& reads_just(*plans@[at].holds, depth.levels(), plans@[at].reads)
            },
    @*/
    {
        /*@ let ghost before = plans@; @*/
        if let Some(plan) = plan_of(app, rule, depth) {
            plans.push(plan);
        }
        /*@
        proof {
            let at = it.index@ as int;
            let upto = app.rules@.take(at + 1);
            assert(upto.drop_last() =~= app.rules@.take(at));
            assert(upto.last() == *rule);
        }
        @*/
    }
    /*@ proof { assert(app.rules@.take(app.rules@.len() as int) =~= app.rules@); } @*/
    plans
}

/*@ } @*/
