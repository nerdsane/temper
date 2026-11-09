//! What a proof's steps have shown, scope by scope, and whether it has ended as a proof must (C-12,
//! S-VERIFY-03). `Run` in `mod.rs` reads each command and works out what it concludes, and this is what
//! it may then do with that: a scope's steps can't be named once it closes, what a scope shows counts at
//! the top only as an implication, and a proof that ends anywhere but on `false` at the top, cut short
//! among them, earns no token. The theorem in `proofs/lean/checker` is about a checker that does this,
//! and `checks/49-core-proofs` proves that this one does.

use alloc::collections::BTreeMap;
use alloc::vec::Vec;

use temper_step::terms::TermId;

use super::verdict::{ProofAccepted, RunEnd, accept};

/*@ verus! { @*/

/// One open scope: what it supposes, and the steps visible only until it closes.
pub(super) struct Scope<'t> {
    pub(super) assumption: TermId,
    pub(super) names: Vec<&'t str>,
}

/// One proof's steps so far.
pub(super) struct Steps<'t> {
    /// What each visible step concluded.
    pub(super) visible: BTreeMap<&'t str, TermId>,
    pub(super) scopes: Vec<Scope<'t>>,
    /// The last conclusion reached outside any scope.
    pub(super) last_at_top: Option<TermId>,
}

/*@
/// BTreeMap's get and insert say what they do only of a key whose order is lawful. A step's name is
/// text, and text's order is rustc's, in C-12's trusted base.
pub(super) open spec fn names_are_ordered() -> bool {
    vstd::std_specs::btree::key_obeys_cmp_spec::<&'static str>()
}
@*/

impl<'t> Steps<'t> {
    pub(super) fn new() -> Self /*@ named fresh @*/
    /*@
        ensures
            fresh.visible@ == Map::<&'t str, TermId>::empty(),
            fresh.scopes@.len() == 0,
            fresh.last_at_top is None,
    @*/ {
        Self {
            visible: BTreeMap::new(),
            scopes: Vec::new(),
            last_at_top: None,
        }
    }

    /// What this visible step concluded.
    pub(super) fn visible(&self, name: &'t str) -> Option<TermId> /*@ named seen @*/
    /*@
        requires
            names_are_ordered(),
        ensures
            seen == (if self.visible@.contains_key(name) { Some(self.visible@[name]) } else { None::<TermId> }),
    @*/ {
        self.visible.get(&name).copied()
    }

    /// Records a step's conclusion under its name, in the innermost scope open. A name given twice among
    /// what is visible is refused.
    pub(super) fn conclude(&mut self, name: &'t str, concluded: TermId) -> bool /*@ named fresh_name @*/
    /*@
        requires
            names_are_ordered(),
        ensures
            fresh_name == !old(self).visible@.contains_key(name),
            fresh_name ==> {
                &&& final(self).visible@ == old(self).visible@.insert(name, concluded)
                &&& final(self).scopes@.len() == old(self).scopes@.len()
                // Inside a scope, what it concludes counts for nothing at the top.
                &&& old(self).scopes@.len() > 0 ==> {
                    &&& final(self).last_at_top == old(self).last_at_top
                    &&& final(self).scopes@.last().names@ == old(self).scopes@.last().names@.push(name)
                    &&& final(self).scopes@.last().assumption == old(self).scopes@.last().assumption
                    &&& final(self).scopes@.drop_last() == old(self).scopes@.drop_last()
                }
                &&& old(self).scopes@.len() == 0 ==> final(self).last_at_top == Some(concluded)
            },
    @*/ {
        if self.visible.insert(name, concluded).is_some() {
            return false;
        }
        match self.scopes.pop() {
            Some(mut scope) => {
                scope.names.push(name);
                self.scopes.push(scope);
                /*@ proof { assert(self.scopes@.drop_last() =~= old(self).scopes@.drop_last()); } @*/
            }
            None => self.last_at_top = Some(concluded),
        }
        true
    }

    /// Opens a scope: `assumption` holds until it closes.
    pub(super) fn open(&mut self, assumption: TermId)
    /*@
        ensures
            final(self).visible == old(self).visible,
            final(self).last_at_top == old(self).last_at_top,
            final(self).scopes@.len() == old(self).scopes@.len() + 1,
            final(self).scopes@.last().assumption == assumption,
            final(self).scopes@.last().names@.len() == 0,
            final(self).scopes@.drop_last() == old(self).scopes@,
    @*/
    {
        self.scopes.push(Scope {
            assumption,
            names: Vec::new(),
        });
        /*@ proof { assert(self.scopes@.drop_last() =~= old(self).scopes@); } @*/
    }

    /// Closes the innermost scope and says what it supposed, or nothing if none is open. What it held is
    /// gone: no later step can name a step of it.
    pub(super) fn close(&mut self) -> Option<TermId> /*@ named supposed @*/
    /*@
        requires
            names_are_ordered(),
        ensures
            supposed is None <==> old(self).scopes@.len() == 0,
            supposed is None ==> final(self).visible@ == old(self).visible@,
            final(self).last_at_top == old(self).last_at_top,
            supposed matches Some(assumption) ==> {
                let closed = old(self).scopes@.last();
                &&& assumption == closed.assumption
                &&& final(self).scopes@ == old(self).scopes@.drop_last()
                &&& forall|gone: &'t str| #[trigger] closed.names@.contains(gone)
                    ==> !final(self).visible@.contains_key(gone)
                &&& forall|kept: &'t str| #[trigger] final(self).visible@.contains_key(kept)
                    ==> old(self).visible@.contains_key(kept)
                        && final(self).visible@[kept] == old(self).visible@[kept]
                &&& forall|kept: &'t str| old(self).visible@.contains_key(kept) && !closed.names@.contains(kept)
                    ==> #[trigger] final(self).visible@.contains_key(kept)
            },
    @*/ {
        let scope = self.scopes.pop()?;
        /*@ let ghost before = self.visible@; @*/
        for gone in /*@ it: @*/ scope.names.iter()
        /*@
            invariant
                names_are_ordered(),
                forall|name: &'t str| #[trigger] scope.names@.take(it.index@ as int).contains(name)
                    ==> !self.visible@.contains_key(name),
                forall|kept: &'t str| #[trigger] self.visible@.contains_key(kept)
                    ==> before.contains_key(kept) && self.visible@[kept] == before[kept],
                forall|kept: &'t str| before.contains_key(kept) && !scope.names@.take(it.index@ as int).contains(kept)
                    ==> #[trigger] self.visible@.contains_key(kept),
        @*/
        {
            /*@ let ghost visible_before = self.visible@; @*/
            self.visible.remove(gone);
            /*@
            proof {
                let at = it.index@ as int;
                assert forall|name: &'t str| #[trigger] scope.names@.take(at + 1).contains(name)
                    implies !self.visible@.contains_key(name) by {
                    let place = choose|place: int| 0 <= place < at + 1 && #[trigger] scope.names@.take(at + 1)[place] == name;
                    if place < at {
                        assert(scope.names@.take(at)[place] == name);
                        assert(scope.names@.take(at).contains(name));
                        assert(!visible_before.contains_key(name));
                    } else {
                        assert(name == *gone);
                    }
                }
                assert forall|kept: &'t str| before.contains_key(kept) && !scope.names@.take(at + 1).contains(kept)
                    implies #[trigger] self.visible@.contains_key(kept) by {
                    assert(scope.names@.take(at + 1)[at] == *gone);
                    assert(kept != *gone);
                    if scope.names@.take(at).contains(kept) {
                        let place = choose|place: int| 0 <= place < at && #[trigger] scope.names@.take(at)[place] == kept;
                        assert(scope.names@.take(at + 1)[place] == kept);
                    }
                }
            }
            @*/
        }
        /*@ proof { assert(scope.names@.take(scope.names@.len() as int) =~= scope.names@); } @*/
        Some(scope.assumption)
    }

    /// What each open scope supposes, outermost first.
    pub(super) fn open_assumptions(&self) -> Vec<TermId> /*@ named open @*/
    /*@
        ensures
            open@.len() == self.scopes@.len(),
            forall|at: int| 0 <= at < open@.len() ==> open@[at] == #[trigger] self.scopes@[at].assumption,
    @*/ {
        let mut open = Vec::new();
        for scope in /*@ it: @*/ self.scopes.iter()
        /*@
            invariant
                open@.len() == it.index@,
                forall|at: int| 0 <= at < it.index@ ==> open@[at] == #[trigger] self.scopes@[at].assumption,
        @*/
        {
            open.push(scope.assumption);
        }
        open
    }

    /// The token a proof earns, if it has ended as a proof must: named for this question, with no scope
    /// open and its last step at the top on `false`. A proof cut short ends any other way.
    pub(super) fn earned(&self, names_this_obligation: bool) -> Option<ProofAccepted> /*@ named token @*/
    /*@
        ensures
            (token is Some) <==> (
                names_this_obligation
                && self.scopes@.len() == 0
                && self.last_at_top is Some
                && self.last_at_top.unwrap().means_false()
            ),
    @*/ {
        let ends_on_false = match self.last_at_top {
            Some(last) => last.is_false(),
            None => false,
        };
        accept(&RunEnd {
            names_this_obligation,
            no_scope_open: self.scopes.is_empty(),
            ends_on_false,
        })
    }
}

/*@ } @*/
