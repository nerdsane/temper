use alloc::collections::BTreeMap;
use alloc::string::{String, ToString};
use alloc::sync::Arc;
use alloc::vec::Vec;

use temper_ir::errors::LimitReached;
use temper_ir::limits::{Below, DepthLeft, RECURSION};

use crate::refusal::{Reason, TypeWord};

/*@ data { @*/

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Nominal {
    Time,
    Millis,
    Id,
    ForeignId,
    User,
    Principal,
    Cause,
    Blob,
}

/*@ } @*/

impl Nominal {
    pub const ALL: [(&'static str, Nominal); 8] = [
        ("Time", Nominal::Time),
        ("Millis", Nominal::Millis),
        ("Id", Nominal::Id),
        ("ForeignId", Nominal::ForeignId),
        ("User", Nominal::User),
        ("Principal", Nominal::Principal),
        ("Cause", Nominal::Cause),
        ("Blob", Nominal::Blob),
    ];
}

/*@ data { @*/

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ty {
    Int,
    Bool,
    Str,
    Var(usize),
    Named(String),
    Constant(String),
    Set(Arc<Ty>),
    List(Arc<Ty>),
    Map(Arc<Ty>, Arc<Ty>),
    Tuple(Arc<Vec<Ty>>),
    Record(Arc<Row>),
    Sum(Arc<Row>),
    Oper(Arc<Vec<Ty>>, Arc<Ty>),
    Nominal(Nominal, Option<String>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Tail {
    Closed,
    Var(usize),
    Named(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub fields: BTreeMap<String, Ty>,
    pub tail: Tail,
    pub has_var: bool,
    pub has_named: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clash {
    Reason(Reason),
    Limit(LimitReached),
}

#[derive(Default)]
pub struct Unifier {
    types: Vec<Option<Ty>>,
    tails: Vec<Option<Row>>,
}

/*@ } @*/

impl Row {
    pub fn of(fields: BTreeMap<String, Ty>, tail: Tail) -> Self {
        let mut has_var = matches!(tail, Tail::Var(_));
        let mut has_named = matches!(tail, Tail::Named(_));
        for ty in fields.values() {
            let (v, n) = ty_flags(ty, DepthLeft::of(RECURSION));
            has_var = has_var || v;
            has_named = has_named || n;
        }
        Self {
            fields,
            tail,
            has_var,
            has_named,
        }
    }

    pub fn closed(fields: BTreeMap<String, Ty>) -> Self {
        Self::of(fields, Tail::Closed)
    }
}

impl From<LimitReached> for Clash {
    fn from(reached: LimitReached) -> Self {
        Clash::Limit(reached)
    }
}

impl From<Clash> for Reason {
    fn from(clash: Clash) -> Self {
        match clash {
            Clash::Reason(reason) => reason,
            Clash::Limit(reached) => Reason::Limit(reached),
        }
    }
}

/*@ verus! { @*/

impl Nominal {
    fn word(self) -> TypeWord {
        match self {
            Nominal::Time => TypeWord::Time,
            Nominal::Millis => TypeWord::Millis,
            Nominal::Id => TypeWord::Id,
            Nominal::ForeignId => TypeWord::ForeignId,
            Nominal::User => TypeWord::User,
            Nominal::Principal => TypeWord::Principal,
            Nominal::Cause => TypeWord::Cause,
            Nominal::Blob => TypeWord::Blob,
        }
    }
}

fn word_of(ty: &Ty) -> TypeWord {
    match ty {
        Ty::Int => TypeWord::Int,
        Ty::Bool => TypeWord::Bool,
        Ty::Str => TypeWord::Str,
        Ty::Var(_) | Ty::Named(_) => TypeWord::Variable,
        Ty::Constant(_) => TypeWord::Constant,
        Ty::Set(_) => TypeWord::Set,
        Ty::List(_) => TypeWord::List,
        Ty::Map(..) => TypeWord::Map,
        Ty::Tuple(_) => TypeWord::Tuple,
        Ty::Record(_) => TypeWord::Record,
        Ty::Sum(_) => TypeWord::Sum,
        Ty::Oper(..) => TypeWord::Operator,
        Ty::Nominal(kind, _) => kind.word(),
    }
}

fn copied<T: Clone>(one: &T) -> T {
    one.clone()
}

fn ty_flags(ty: &Ty, depth: DepthLeft) -> (bool, bool)
/*@ decreases depth.levels(), @*/ {
    /*@ let ghost levels = depth.levels(); @*/
    let Ok(below) = depth.deeper() else {
        return (true, true);
    };
    match ty {
        Ty::Var(_) => (true, false),
        Ty::Named(_) => (false, true),
        Ty::Int | Ty::Bool | Ty::Str | Ty::Constant(_) | Ty::Nominal(..) => (false, false),
        Ty::Set(item) | Ty::List(item) => ty_flags(item, below.child()),
        Ty::Map(key, value) => {
            let (kv, kn) = ty_flags(key, below.child());
            let (vv, vn) = ty_flags(value, below.child());
            (kv || vv, kn || vn)
        }
        Ty::Tuple(items) => {
            let mut has_var = false;
            let mut has_named = false;
            for item in items.iter()
            /*@ invariant below.levels() + 1 == levels, levels == depth.levels(), @*/
            {
                let (v, n) = ty_flags(item, below.child());
                has_var = has_var || v;
                has_named = has_named || n;
            }
            (has_var, has_named)
        }
        Ty::Record(row) | Ty::Sum(row) => (row.has_var, row.has_named),
        Ty::Oper(arguments, result) => {
            let (mut has_var, mut has_named) = ty_flags(result, below.child());
            for argument in arguments.iter()
            /*@ invariant below.levels() + 1 == levels, levels == depth.levels(), @*/
            {
                let (v, n) = ty_flags(argument, below.child());
                has_var = has_var || v;
                has_named = has_named || n;
            }
            (has_var, has_named)
        }
    }
}

fn no_variable_joins(one_tail: &Tail, two_tail: &Tail, nothing_only_one: bool) -> Result<(), Clash> {
    match (one_tail, two_tail) {
        (Tail::Closed, Tail::Closed) if nothing_only_one => Ok(()),
        (Tail::Named(first), Tail::Named(second)) if first == second && nothing_only_one => Ok(()),
        (Tail::Closed | Tail::Named(_) | Tail::Var(_), Tail::Closed | Tail::Named(_) | Tail::Var(_)) => {
            Err(Clash::Reason(Reason::LabelsDiffer))
        }
    }
}

/*@
/// A row's labels are text, which rustc's `Ord` orders lawfully, so a map of them goes through what it holds.
pub open spec fn labels_are_lawful() -> bool {
    vstd::std_specs::btree::key_obeys_cmp_spec::<String>()
}

/// A copy of a type is that type: rustc derives each, in C-12's trusted base.
pub open spec fn types_copy_as_they_are() -> bool {
    forall|one: Ty, copy: Ty| #[trigger] vstd::pervasive::cloned(one, copy) ==> one == copy
}

/// The step a chain of variables takes from this one, if it is bound to a variable, is to one of lower rank.
pub open spec fn steps_down(types: Seq<Option<Ty>>, rank: Seq<nat>, at: int) -> bool {
    match types[at] {
        Some(Ty::Var(next)) => (next as int) < types.len() ==> rank[next as int] < rank[at],
        _ => true,
    }
}

/// Every variable bound to a variable is bound to one of lower rank, so no chain of them comes back to where it began.
pub open spec fn ranked(types: Seq<Option<Ty>>, rank: Seq<nat>) -> bool {
    &&& rank.len() == types.len()
    &&& forall|at: int| 0 <= at < types.len() ==> #[trigger] steps_down(types, rank, at)
}

/// How many more steps a chain from this type may take, at most.
pub open spec fn height(types: Seq<Option<Ty>>, rank: Seq<nat>, ty: Ty) -> nat {
    match ty {
        Ty::Var(at) => if (at as int) < types.len() { rank[at as int] + 1 } else { 0 },
        _ => 0,
    }
}

/// Binding a variable that is bound to nothing, to what is no variable bound to something and not itself, leaves no
/// chain that comes back to where it began.
proof fn binding_keeps_a_rank(types: Seq<Option<Ty>>, at: int, to: Ty)
    requires
        exists|rank: Seq<nat>| ranked(types, rank),
        0 <= at < types.len(),
        types[at] is None,
        to matches Ty::Var(next) ==> next as int != at && !((next as int) < types.len() && types[next as int] is Some),
    ensures
        exists|rank: Seq<nat>| ranked(types.update(at, Some(to)), rank),
{
    let rank = choose|rank: Seq<nat>| ranked(types, rank);
    let bound = types.update(at, Some(to));
    let lowest = match to {
        Ty::Var(next) => next as int,
        _ => -1,
    };
    let lowered = Seq::new(types.len(), |one: int| if one == lowest { 0nat } else { (rank[one] + 1) as nat });
    assert forall|one: int| 0 <= one < bound.len() implies #[trigger] steps_down(bound, lowered, one) by {
        if one != at {
            assert(steps_down(types, rank, one));
        }
    }
    assert(ranked(bound, lowered));
}
@*/

fn same_type(one: &Ty) -> Ty /*@ named copy @*/
/*@
    requires
        types_copy_as_they_are(),
    ensures
        copy == *one,
@*/
{
    let copy = one.clone();
    /*@ proof { assert(vstd::pervasive::cloned(*one, copy)); } @*/
    copy
}

impl Unifier {
    /*@
    /// No variable is bound, through others, back to itself (S-IR-02). A unifier starts with none, as `Default` makes it.
    pub closed spec fn well(&self) -> bool {
        exists|rank: Seq<nat>| ranked(self.types@, rank)
    }

    /// What its type variables are bound to.
    pub closed spec fn bindings(&self) -> Seq<Option<Ty>> {
        self.types@
    }

    /// This variable is bound to something.
    pub closed spec fn binds(&self, at: usize) -> bool {
        (at as int) < self.types@.len() && self.types@[at as int] is Some
    }
    @*/

    pub fn fresh(&mut self) -> Ty /*@ named made @*/
    /*@
        requires
            old(self).well(),
        ensures
            final(self).well(),
            made matches Ty::Var(at) && !final(self).binds(at),
    @*/ {
        let at = self.types.len();
        self.types.push(None);
        /*@
        proof {
            let rank = choose|rank: Seq<nat>| ranked(old(self).types@, rank);
            let raised = Seq::new(self.types@.len(), |one: int| if one < at as int { (rank[one] + 1) as nat } else { 0nat });
            assert forall|one: int| 0 <= one < self.types@.len() implies #[trigger] steps_down(self.types@, raised, one) by {
                if one < at {
                    assert(steps_down(old(self).types@, rank, one));
                }
            }
            assert(ranked(self.types@, raised));
        }
        @*/
        Ty::Var(at)
    }

    pub fn fresh_tail(&mut self) -> Tail /*@ named made @*/
    /*@
        ensures
            final(self).bindings() == old(self).bindings(),
            old(self).well() ==> final(self).well(),
    @*/ {
        let at = self.tails.len();
        self.tails.push(None);
        /*@
        proof {
            if old(self).well() {
                let rank = choose|rank: Seq<nat>| ranked(old(self).types@, rank);
                assert(ranked(self.types@, rank));
            }
        }
        @*/
        Tail::Var(at)
    }

    pub fn shallow(&self, ty: &Ty) -> Ty /*@ named found @*/
    /*@
        requires
            self.well(),
            types_copy_as_they_are(),
        ensures
            !(found matches Ty::Var(at) && self.binds(at)),
    @*/ {
        /*@ let ghost rank = choose|rank: Seq<nat>| ranked(self.types@, rank); @*/
        let mut current = ty;
        while let Ty::Var(variable) = current
        /*@
            invariant
                ranked(self.types@, rank),
            ensures
                !(*current matches Ty::Var(at) && self.binds(at)),
            decreases
                height(self.types@, rank, *current),
        @*/
        {
            match self.types.get(*variable) {
                Some(Some(bound)) => {
                    /*@ proof { assert(steps_down(self.types@, rank, *variable as int)); } @*/
                    current = bound;
                }
                Some(None) | None => break,
            }
        }
        same_type(current)
    }

    fn flat_row(&self, row: &Row) -> Row
/*@ requires labels_are_lawful(), @*/ {
        let mut flat = copied(row);
        for _ in 0..self.tails.len()
        /*@ invariant labels_are_lawful(), @*/
        {
            let variable = if let Tail::Var(variable) = flat.tail {
                variable
            } else {
                break;
            };
            let bound = match self.tails.get(variable) {
                Some(Some(bound)) => bound,
                Some(None) | None => break,
            };
            for (label, ty) in bound.fields.iter()
            /*@ invariant labels_are_lawful(), @*/
            {
                flat.fields.insert(label.clone(), copied(ty));
            }
            flat.tail = copied(&bound.tail);
        }
        let mut has_var = matches!(flat.tail, Tail::Var(_));
        let mut has_named = matches!(flat.tail, Tail::Named(_));
        for ty in flat.fields.values()
        /*@ invariant labels_are_lawful(), @*/
        {
            let (v, n) = ty_flags(ty, DepthLeft::of(RECURSION));
            has_var = has_var || v;
            has_named = has_named || n;
        }
        flat.has_var = has_var;
        flat.has_named = has_named;
        flat
    }

    fn occurs(&self, variable: usize, ty: &Ty, depth: DepthLeft) -> Result<bool, Clash>
/*@
    requires
        labels_are_lawful(),
        types_copy_as_they_are(),
        self.well(),
    decreases
        depth.levels(), 1nat,
    @*/ {
        /*@ let ghost levels = depth.levels(); @*/
        let below = match depth.deeper() {
            Ok(below) => below,
            Err(reached) => return Err(Clash::Limit(reached)),
        };
        /*@ let ghost rank = choose|rank: Seq<nat>| ranked(self.types@, rank); @*/
        let mut current = ty;
        while let Ty::Var(other) = current
        /*@
            invariant
                ranked(self.types@, rank),
            decreases
                height(self.types@, rank, *current),
        @*/
        {
            match self.types.get(*other) {
                Some(Some(bound)) => {
                    /*@ proof { assert(steps_down(self.types@, rank, *other as int)); } @*/
                    current = bound;
                }
                Some(None) | None => break,
            }
        }
        Ok(match current {
            Ty::Var(other) => *other == variable,
            Ty::Int | Ty::Bool | Ty::Str | Ty::Named(_) | Ty::Constant(_) | Ty::Nominal(..) => false,
            Ty::Set(item) | Ty::List(item) => self.occurs(variable, item, below.child())?,
            Ty::Map(key, value) => {
                self.occurs(variable, key, below.child())? || self.occurs(variable, value, below.child())?
            }
            Ty::Tuple(items) => {
                let mut found = false;
                for item in items.iter()
                /*@ invariant labels_are_lawful(), types_copy_as_they_are(), self.well(), below.levels() + 1 == levels, levels == depth.levels(), @*/
                {
                    found = found || self.occurs(variable, item, below.child())?;
                }
                found
            }
            Ty::Record(row) | Ty::Sum(row) => self.row_occurs(variable, row, &below)?,
            Ty::Oper(arguments, result) => {
                let mut found = self.occurs(variable, result, below.child())?;
                for argument in arguments.iter()
                /*@ invariant labels_are_lawful(), types_copy_as_they_are(), self.well(), below.levels() + 1 == levels, levels == depth.levels(), @*/
                {
                    found = found || self.occurs(variable, argument, below.child())?;
                }
                found
            }
        })
    }

    fn row_occurs(&self, variable: usize, row: &Row, below: &Below) -> Result<bool, Clash>
/*@
    requires
        labels_are_lawful(),
        types_copy_as_they_are(),
        self.well(),
    decreases
        below.levels(), 2nat,
    @*/ {
        if !row.has_var {
            return Ok(false);
        }
        let tail_bound = if let Tail::Var(tail) = row.tail {
            match self.tails.get(tail) {
                Some(Some(_)) => true,
                Some(None) | None => false,
            }
        } else {
            false
        };
        let owned = if tail_bound { Some(self.flat_row(row)) } else { None };
        let flat = match &owned {
            Some(flat) => flat,
            None => row,
        };
        for field in flat.fields.values()
        /*@ invariant labels_are_lawful(), types_copy_as_they_are(), self.well(), @*/
        {
            if self.occurs(variable, field, below.child())? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    pub fn unify(&mut self, one: &Ty, two: &Ty, depth: DepthLeft) -> Result<(), Clash>
/*@
    requires
        labels_are_lawful(),
        types_copy_as_they_are(),
        old(self).well(),
    ensures
        final(self).well(),
    decreases
        depth.levels(),
    @*/ {
        /*@ let ghost levels = depth.levels(); @*/
        let below = match depth.deeper() {
            Ok(below) => below,
            Err(reached) => return Err(Clash::Limit(reached)),
        };
        /*@ let ghost rank = choose|rank: Seq<nat>| ranked(self.types@, rank); @*/
        let mut one_ref = one;
        let mut one_from_self = false;
        while let Ty::Var(variable) = one_ref
        /*@
            invariant
                ranked(self.types@, rank),
            ensures
                !(*one_ref matches Ty::Var(at) && self.binds(at)),
            decreases
                height(self.types@, rank, *one_ref),
        @*/
        {
            match self.types.get(*variable) {
                Some(Some(bound)) => {
                    /*@ proof { assert(steps_down(self.types@, rank, *variable as int)); } @*/
                    one_ref = bound;
                    one_from_self = true;
                }
                Some(None) | None => break,
            }
        }
        let mut two_ref = two;
        let mut two_from_self = false;
        while let Ty::Var(variable) = two_ref
        /*@
            invariant
                ranked(self.types@, rank),
            ensures
                !(*two_ref matches Ty::Var(at) && self.binds(at)),
            decreases
                height(self.types@, rank, *two_ref),
        @*/
        {
            match self.types.get(*variable) {
                Some(Some(bound)) => {
                    /*@ proof { assert(steps_down(self.types@, rank, *variable as int)); } @*/
                    two_ref = bound;
                    two_from_self = true;
                }
                Some(None) | None => break,
            }
        }
        match (one_ref, two_ref) {
            (Ty::Var(first), Ty::Var(second)) if first == second => return Ok(()),
            (Ty::Var(variable), other) | (other, Ty::Var(variable)) => {
                let variable = *variable;
                if self.occurs(variable, other, below.child())? {
                    return Err(Clash::Reason(Reason::InfiniteType));
                }
                let bound_ty = same_type(other);
                /*@ let ghost before = self.types@; @*/
                if let Some(bound) = self.types.get_mut(variable) {
                    *bound = Some(same_type(&bound_ty));
                    /*@
                    proof {
                        binding_keeps_a_rank(before, variable as int, bound_ty);
                        assert(self.types@ =~= before.update(variable as int, Some(bound_ty)));
                        assert(self.well());
                    }
                    @*/
                } else {
                    /*@ proof { assert(ranked(self.types@, rank)); } @*/
                }
                return Ok(());
            }
            (Ty::Int, Ty::Int) | (Ty::Bool, Ty::Bool) | (Ty::Str, Ty::Str) => return Ok(()),
            (Ty::Named(first), Ty::Named(second)) if first == second => return Ok(()),
            (Ty::Constant(first), Ty::Constant(second)) if first == second => return Ok(()),
            (Ty::Nominal(first, said_one), Ty::Nominal(second, said_two))
                if first == second && (said_one.is_none() || said_two.is_none() || said_one == said_two) =>
            {
                return Ok(());
            }
            (Ty::Nominal(Nominal::Id, _), Ty::Int) | (Ty::Int, Ty::Nominal(Nominal::Id, _)) => {
                return Err(Clash::Reason(Reason::OrderingOrArithmeticOnAnId));
            }
            (Ty::Named(_), _) | (_, Ty::Named(_)) => return Err(Clash::Reason(Reason::AnnotationTooGeneral)),
            _ => {}
        }
        let one_owned = if one_from_self { Some(same_type(one_ref)) } else { None };
        let two_owned = if two_from_self { Some(same_type(two_ref)) } else { None };
        let one = match &one_owned {
            Some(ty) => ty,
            None => one,
        };
        let two = match &two_owned {
            Some(ty) => ty,
            None => two,
        };
        match (one, two) {
            (Ty::Set(first), Ty::Set(second)) | (Ty::List(first), Ty::List(second)) => {
                self.unify(first, second, below.child())
            }
            (Ty::Map(key_one, value_one), Ty::Map(key_two, value_two)) => {
                self.unify(key_one, key_two, below.child())?;
                self.unify(value_one, value_two, below.child())
            }
            (Ty::Tuple(first), Ty::Tuple(second)) => {
                if first.len() != second.len() {
                    return Err(Clash::Reason(Reason::WrongArgumentCount));
                }
                for at in 0..first.len()
                /*@ invariant labels_are_lawful(), types_copy_as_they_are(), self.well(), below.levels() + 1 == levels, levels == depth.levels(), @*/
                {
                    let (Some(item_one), Some(item_two)) = (first.get(at), second.get(at)) else {
                        break;
                    };
                    self.unify(item_one, item_two, below.child())?;
                }
                Ok(())
            }
            (Ty::Oper(arguments_one, result_one), Ty::Oper(arguments_two, result_two)) => {
                if arguments_one.len() != arguments_two.len() {
                    return Err(Clash::Reason(Reason::WrongArgumentCount));
                }
                for at in 0..arguments_one.len()
                /*@ invariant labels_are_lawful(), types_copy_as_they_are(), self.well(), below.levels() + 1 == levels, levels == depth.levels(), @*/
                {
                    let (Some(argument_one), Some(argument_two)) = (arguments_one.get(at), arguments_two.get(at))
                    else {
                        break;
                    };
                    self.unify(argument_one, argument_two, below.child())?;
                }
                self.unify(result_one, result_two, below.child())
            }
            (Ty::Record(first), Ty::Record(second)) | (Ty::Sum(first), Ty::Sum(second)) => {
                self.unify_rows(first, second, below.child())
            }
            _ => Err(Clash::Reason(Reason::TypeMismatch {
                expected: word_of(one),
                found: word_of(two),
            })),
        }
    }

    fn unify_rows(&mut self, one: &Row, two: &Row, depth: DepthLeft) -> Result<(), Clash>
/*@
    requires
        labels_are_lawful(),
        types_copy_as_they_are(),
        old(self).well(),
    ensures
        final(self).well(),
    decreases
        depth.levels(),
    @*/ {
        /*@ let ghost levels = depth.levels(); @*/
        let below = match depth.deeper() {
            Ok(below) => below,
            Err(reached) => return Err(Clash::Limit(reached)),
        };
        let one_bound = if let Tail::Var(tail) = one.tail {
            match self.tails.get(tail) {
                Some(Some(_)) => true,
                Some(None) | None => false,
            }
        } else {
            false
        };
        let two_bound = if let Tail::Var(tail) = two.tail {
            match self.tails.get(tail) {
                Some(Some(_)) => true,
                Some(None) | None => false,
            }
        } else {
            false
        };
        let one_owned = if one_bound { Some(self.flat_row(one)) } else { None };
        let two_owned = if two_bound { Some(self.flat_row(two)) } else { None };
        let one = match &one_owned {
            Some(flat) => flat,
            None => one,
        };
        let two = match &two_owned {
            Some(flat) => flat,
            None => two,
        };
        let mut shared_labels = Vec::new();
        let mut only_one = BTreeMap::new();
        for (label, ty) in one.fields.iter()
        /*@ invariant labels_are_lawful(), @*/
        {
            match two.fields.get(label) {
                Some(other) => shared_labels.push((ty, other)),
                None => {
                    only_one.insert(label.clone(), copied(ty));
                }
            }
        }
        for at in 0..shared_labels.len()
        /*@ invariant labels_are_lawful(), types_copy_as_they_are(), self.well(), below.levels() + 1 == levels, levels == depth.levels(), @*/
        {
            let Some((ty, other)) = shared_labels.get(at) else {
                break;
            };
            self.unify(ty, other, below.child())?;
        }
        let mut only_two = BTreeMap::new();
        if !only_one.is_empty() || one.fields.len() != two.fields.len() {
            for (label, ty) in two.fields.iter()
            /*@ invariant labels_are_lawful(), types_copy_as_they_are(), self.well(), below.levels() + 1 == levels, levels == depth.levels(), @*/
            {
                if !one.fields.contains_key(label) {
                    only_two.insert(label.clone(), copied(ty));
                }
            }
        }
        /*@ let ghost before = self.types@; @*/
        let joined = self.join_tails(&one.tail, &two.tail, only_one, only_two);
        /*@
        proof {
            let rank = choose|rank: Seq<nat>| ranked(before, rank);
            assert(ranked(self.types@, rank));
        }
        @*/
        joined
    }

    fn join_tails(
        &mut self,
        one_tail: &Tail,
        two_tail: &Tail,
        only_one: BTreeMap<String, Ty>,
        only_two: BTreeMap<String, Ty>,
    ) -> Result<(), Clash>
/*@
        ensures
            final(self).types@ == old(self).types@,
    @*/ {
        match (one_tail, two_tail) {
            (Tail::Var(first), Tail::Var(second)) => self.join_two_variables(*first, *second, only_one, only_two),
            (Tail::Var(variable), other) => self.join_a_variable(*variable, other, only_one, only_two),
            (other, Tail::Var(variable)) => self.join_a_variable(*variable, other, only_two, only_one),
            (Tail::Closed | Tail::Named(_), Tail::Closed | Tail::Named(_)) => {
                no_variable_joins(one_tail, two_tail, only_one.is_empty() && only_two.is_empty())
            }
        }
    }

    fn join_two_variables(
        &mut self,
        first: usize,
        second: usize,
        only_one: BTreeMap<String, Ty>,
        only_two: BTreeMap<String, Ty>,
    ) -> Result<(), Clash>
/*@
        ensures
            final(self).types@ == old(self).types@,
    @*/ {
        if first == second {
            return if only_one.is_empty() && only_two.is_empty() {
                Ok(())
            } else {
                Err(Clash::Reason(Reason::InfiniteType))
            };
        }
        let shared = self.fresh_tail();
        self.bind_tail(
            first,
            Row {
                fields: only_two,
                tail: copied(&shared),
                has_var: true,
                has_named: true,
            },
        );
        self.bind_tail(
            second,
            Row {
                fields: only_one,
                tail: shared,
                has_var: true,
                has_named: true,
            },
        );
        Ok(())
    }

    fn join_a_variable(
        &mut self,
        variable: usize,
        other: &Tail,
        only_own: BTreeMap<String, Ty>,
        only_other: BTreeMap<String, Ty>,
    ) -> Result<(), Clash>
/*@
        ensures
            final(self).types@ == old(self).types@,
    @*/ {
        if !only_own.is_empty() {
            return Err(Clash::Reason(Reason::LabelsDiffer));
        }
        self.bind_tail(
            variable,
            Row {
                fields: only_other,
                tail: copied(other),
                has_var: true,
                has_named: true,
            },
        );
        Ok(())
    }

    fn bind_tail(&mut self, variable: usize, row: Row)
    /*@
        ensures
            final(self).types@ == old(self).types@,
    @*/
    {
        if let Some(tail) = self.tails.get_mut(variable) {
            *tail = Some(row);
        }
    }

    pub fn resolve(&self, ty: &Ty, depth: DepthLeft) -> Result<Ty, LimitReached>
/*@
    requires
        labels_are_lawful(),
        types_copy_as_they_are(),
        self.well(),
    decreases
        depth.levels(),
    @*/ {
        /*@ let ghost levels = depth.levels(); @*/
        let below = depth.deeper()?;
        /*@ let ghost rank = choose|rank: Seq<nat>| ranked(self.types@, rank); @*/
        let mut current = ty;
        while let Ty::Var(variable) = current
        /*@
            invariant
                ranked(self.types@, rank),
            decreases
                height(self.types@, rank, *current),
        @*/
        {
            match self.types.get(*variable) {
                Some(Some(bound)) => {
                    /*@ proof { assert(steps_down(self.types@, rank, *variable as int)); } @*/
                    current = bound;
                }
                Some(None) | None => break,
            }
        }
        Ok(match current {
            Ty::Int | Ty::Bool | Ty::Str | Ty::Var(_) | Ty::Named(_) | Ty::Constant(_) | Ty::Nominal(..) => {
                same_type(current)
            }
            Ty::Set(item) => Ty::Set(Arc::new(self.resolve(item, below.child())?)),
            Ty::List(item) => Ty::List(Arc::new(self.resolve(item, below.child())?)),
            Ty::Map(key, value) => Ty::Map(
                Arc::new(self.resolve(key, below.child())?),
                Arc::new(self.resolve(value, below.child())?),
            ),
            Ty::Tuple(items) => {
                let mut resolved = Vec::new();
                for item in items.iter()
                /*@ invariant labels_are_lawful(), types_copy_as_they_are(), self.well(), below.levels() + 1 == levels, levels == depth.levels(), @*/
                {
                    resolved.push(self.resolve(item, below.child())?);
                }
                Ty::Tuple(Arc::new(resolved))
            }
            Ty::Record(row) => Ty::Record(self.resolve_row(row, below.child())?),
            Ty::Sum(row) => Ty::Sum(self.resolve_row(row, below.child())?),
            Ty::Oper(arguments, result) => {
                let mut resolved = Vec::new();
                for argument in arguments.iter()
                /*@ invariant labels_are_lawful(), types_copy_as_they_are(), self.well(), below.levels() + 1 == levels, levels == depth.levels(), @*/
                {
                    resolved.push(self.resolve(argument, below.child())?);
                }
                Ty::Oper(Arc::new(resolved), Arc::new(self.resolve(result, below.child())?))
            }
        })
    }

    fn resolve_row(&self, row: &Arc<Row>, depth: DepthLeft) -> Result<Arc<Row>, LimitReached>
/*@
    requires
        labels_are_lawful(),
        types_copy_as_they_are(),
        self.well(),
    decreases
        depth.levels(),
    @*/ {
        /*@ let ghost levels = depth.levels(); @*/
        let below = depth.deeper()?;
        if !row.has_var {
            return Ok(Arc::clone(row));
        }
        let tail_bound = if let Tail::Var(tail) = row.tail {
            match self.tails.get(tail) {
                Some(Some(_)) => true,
                Some(None) | None => false,
            }
        } else {
            false
        };
        let owned = if tail_bound { Some(self.flat_row(row)) } else { None };
        let flat: &Row = match &owned {
            Some(flat) => flat,
            None => row,
        };
        let mut fields = BTreeMap::new();
        let mut has_var = matches!(flat.tail, Tail::Var(_));
        let mut has_named = matches!(flat.tail, Tail::Named(_));
        for (label, ty) in flat.fields.iter()
        /*@ invariant labels_are_lawful(), types_copy_as_they_are(), self.well(), below.levels() + 1 == levels, levels == depth.levels(), @*/
        {
            let resolved = self.resolve(ty, below.child())?;
            let (v, n) = ty_flags(&resolved, below.child());
            has_var = has_var || v;
            has_named = has_named || n;
            fields.insert(label.clone(), resolved);
        }
        Ok(Arc::new(Row {
            fields,
            tail: copied(&flat.tail),
            has_var,
            has_named,
        }))
    }
}

/*@ } @*/

pub fn generalize(ty: &Ty, depth: DepthLeft) -> Result<Ty, LimitReached> {
    let below = depth.deeper()?;
    Ok(match ty {
        Ty::Var(variable) => Ty::Named(variable_name(*variable)),
        Ty::Int | Ty::Bool | Ty::Str | Ty::Named(_) | Ty::Constant(_) | Ty::Nominal(..) => ty.clone(),
        Ty::Set(item) => Ty::Set(Arc::new(generalize(item, below.child())?)),
        Ty::List(item) => Ty::List(Arc::new(generalize(item, below.child())?)),
        Ty::Map(key, value) => Ty::Map(
            Arc::new(generalize(key, below.child())?),
            Arc::new(generalize(value, below.child())?),
        ),
        Ty::Tuple(items) => {
            let mut general = Vec::new();
            for item in items.iter() {
                general.push(generalize(item, below.child())?);
            }
            Ty::Tuple(Arc::new(general))
        }
        Ty::Record(row) => Ty::Record(generalize_row(row, below.child())?),
        Ty::Sum(row) => Ty::Sum(generalize_row(row, below.child())?),
        Ty::Oper(arguments, result) => {
            let mut general = Vec::new();
            for argument in arguments.iter() {
                general.push(generalize(argument, below.child())?);
            }
            Ty::Oper(Arc::new(general), Arc::new(generalize(result, below.child())?))
        }
    })
}

fn generalize_row(row: &Arc<Row>, depth: DepthLeft) -> Result<Arc<Row>, LimitReached> {
    let below = depth.deeper()?;
    if !row.has_var {
        return Ok(Arc::clone(row));
    }
    let mut fields = BTreeMap::new();
    for (label, field) in &row.fields {
        fields.insert(label.clone(), generalize(field, below.child())?);
    }
    let tail = match &row.tail {
        Tail::Var(variable) => Tail::Named(variable_name(*variable)),
        Tail::Closed | Tail::Named(_) => row.tail.clone(),
    };
    Ok(Arc::new(Row::of(fields, tail)))
}

fn variable_name(variable: usize) -> String {
    let mut name = String::from("_t");
    name.push_str(&variable.to_string());
    name
}

/*@ verus! { @*/

pub fn instantiate(unifier: &mut Unifier, ty: &Ty, depth: DepthLeft) -> Result<Ty, LimitReached>
/*@
requires
    labels_are_lawful(),
    types_copy_as_they_are(),
    old(unifier).well(),
ensures
    final(unifier).well(),
@*/
{
    let mut seen = BTreeMap::new();
    let mut seen_tails = BTreeMap::new();
    instantiate_with(unifier, ty, depth, &mut seen, &mut seen_tails)
}

fn instantiate_with(
    unifier: &mut Unifier,
    ty: &Ty,
    depth: DepthLeft,
    seen: &mut BTreeMap<String, Ty>,
    seen_tails: &mut BTreeMap<String, Tail>,
) -> Result<Ty, LimitReached>
/*@
requires
    labels_are_lawful(),
    types_copy_as_they_are(),
    old(unifier).well(),
ensures
    final(unifier).well(),
decreases
    depth.levels(),
@*/
{
    /*@ let ghost levels = depth.levels(); @*/
    let below = depth.deeper()?;
    Ok(match ty {
        Ty::Named(name) => match seen.get(name) {
            Some(fresh) => copied(fresh),
            None => {
                let fresh = unifier.fresh();
                seen.insert(name.clone(), copied(&fresh));
                fresh
            }
        },
        Ty::Int | Ty::Bool | Ty::Str | Ty::Var(_) | Ty::Constant(_) | Ty::Nominal(..) => copied(ty),
        Ty::Set(item) => Ty::Set(Arc::new(instantiate_with(
            unifier,
            item,
            below.child(),
            seen,
            seen_tails,
        )?)),
        Ty::List(item) => Ty::List(Arc::new(instantiate_with(
            unifier,
            item,
            below.child(),
            seen,
            seen_tails,
        )?)),
        Ty::Map(key, value) => Ty::Map(
            Arc::new(instantiate_with(unifier, key, below.child(), seen, seen_tails)?),
            Arc::new(instantiate_with(unifier, value, below.child(), seen, seen_tails)?),
        ),
        Ty::Tuple(items) => {
            let mut made = Vec::new();
            for item in items.iter()
            /*@ invariant labels_are_lawful(), types_copy_as_they_are(), unifier.well(), below.levels() + 1 == levels, levels == depth.levels(), @*/
            {
                made.push(instantiate_with(unifier, item, below.child(), seen, seen_tails)?);
            }
            Ty::Tuple(Arc::new(made))
        }
        Ty::Record(row) | Ty::Sum(row) => {
            if !row.has_named {
                return Ok(copied(ty));
            }
            let mut fields = BTreeMap::new();
            let mut has_var = false;
            let mut has_named = false;
            for (label, field) in row.fields.iter()
            /*@ invariant labels_are_lawful(), types_copy_as_they_are(), unifier.well(), below.levels() + 1 == levels, levels == depth.levels(), @*/
            {
                let inst = instantiate_with(unifier, field, below.child(), seen, seen_tails)?;
                let (v, n) = ty_flags(&inst, below.child());
                has_var = has_var || v;
                has_named = has_named || n;
                fields.insert(label.clone(), inst);
            }
            let tail = match &row.tail {
                Tail::Named(name) => match seen_tails.get(name) {
                    Some(fresh) => copied(fresh),
                    None => {
                        let fresh = unifier.fresh_tail();
                        seen_tails.insert(name.clone(), copied(&fresh));
                        fresh
                    }
                },
                Tail::Closed | Tail::Var(_) => copied(&row.tail),
            };
            has_var = has_var || matches!(tail, Tail::Var(_));
            has_named = has_named || matches!(tail, Tail::Named(_));
            let made = Arc::new(Row {
                fields,
                tail,
                has_var,
                has_named,
            });
            if matches!(ty, Ty::Record(_)) {
                Ty::Record(made)
            } else {
                Ty::Sum(made)
            }
        }
        Ty::Oper(arguments, result) => {
            let mut made = Vec::new();
            for argument in arguments.iter()
            /*@ invariant labels_are_lawful(), types_copy_as_they_are(), unifier.well(), below.levels() + 1 == levels, levels == depth.levels(), @*/
            {
                made.push(instantiate_with(unifier, argument, below.child(), seen, seen_tails)?);
            }
            Ty::Oper(
                Arc::new(made),
                Arc::new(instantiate_with(unifier, result, below.child(), seen, seen_tails)?),
            )
        }
    })
}

/*@ } @*/

pub fn show(ty: &Ty, plain: &BTreeMap<Nominal, Ty>, depth: DepthLeft) -> Result<String, LimitReached> {
    let mut out = String::new();
    let mut names = BTreeMap::new();
    write_type(ty, plain, depth, &mut names, &mut out)?;
    Ok(out)
}

fn named_by_first_use(key: String, names: &mut BTreeMap<String, String>) -> &str {
    let next = names.len();
    names.entry(key).or_insert_with(|| {
        let mut name = String::from("v");
        name.push_str(&next.to_string());
        name
    })
}

fn write_type(
    ty: &Ty,
    plain: &BTreeMap<Nominal, Ty>,
    depth: DepthLeft,
    names: &mut BTreeMap<String, String>,
    out: &mut String,
) -> Result<(), LimitReached> {
    let below = depth.deeper()?;
    match ty {
        Ty::Int => out.push_str("int"),
        Ty::Bool => out.push_str("bool"),
        Ty::Str => out.push_str("str"),
        Ty::Var(variable) => out.push_str(named_by_first_use(variable_name(*variable), names)),
        Ty::Named(name) => out.push_str(named_by_first_use(name.clone(), names)),
        Ty::Constant(name) => out.push_str(name),
        Ty::Set(item) => {
            out.push_str("Set[");
            write_type(item, plain, below.child(), names, out)?;
            out.push(']');
        }
        Ty::List(item) => {
            out.push_str("List[");
            write_type(item, plain, below.child(), names, out)?;
            out.push(']');
        }
        Ty::Map(key, value) => {
            out.push('(');
            write_type(key, plain, below.child(), names, out)?;
            out.push_str("->");
            write_type(value, plain, below.child(), names, out)?;
            out.push(')');
        }
        Ty::Tuple(items) => {
            out.push('(');
            write_list(items, plain, below.child(), names, out)?;
            out.push(')');
        }
        Ty::Record(row) => {
            out.push('{');
            write_row(row, plain, below.child(), names, out)?;
            out.push('}');
        }
        Ty::Sum(row) => {
            out.push('<');
            write_row(row, plain, below.child(), names, out)?;
            out.push('>');
        }
        Ty::Oper(arguments, result) => {
            out.push('(');
            write_list(arguments, plain, below.child(), names, out)?;
            out.push_str(")=>");
            write_type(result, plain, below.child(), names, out)?;
        }
        Ty::Nominal(kind, _) => match plain.get(kind) {
            Some(written) => write_type(written, plain, below.child(), names, out)?,
            None => out.push_str(nominal_name(*kind)),
        },
    }
    Ok(())
}

fn nominal_name(kind: Nominal) -> &'static str {
    Nominal::ALL
        .iter()
        .find(|(_, one)| *one == kind)
        .map_or("nominal", |(name, _)| name)
}

fn write_list(
    items: &[Ty],
    plain: &BTreeMap<Nominal, Ty>,
    depth: DepthLeft,
    names: &mut BTreeMap<String, String>,
    out: &mut String,
) -> Result<(), LimitReached> {
    let below = depth.deeper()?;
    let mut first = true;
    for item in items {
        if !first {
            out.push(',');
        }
        first = false;
        write_type(item, plain, below.child(), names, out)?;
    }
    Ok(())
}

fn write_row(
    row: &Row,
    plain: &BTreeMap<Nominal, Ty>,
    depth: DepthLeft,
    names: &mut BTreeMap<String, String>,
    out: &mut String,
) -> Result<(), LimitReached> {
    let below = depth.deeper()?;
    let mut first = true;
    for (label, ty) in &row.fields {
        if !first {
            out.push(',');
        }
        first = false;
        out.push_str(label);
        out.push(':');
        write_type(ty, plain, below.child(), names, out)?;
    }
    match &row.tail {
        Tail::Closed => {}
        Tail::Var(variable) => {
            out.push('|');
            out.push_str(named_by_first_use(variable_name(*variable), names));
        }
        Tail::Named(name) => {
            out.push('|');
            out.push_str(named_by_first_use(name.clone(), names));
        }
    }
    Ok(())
}
