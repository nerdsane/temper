//! A static that caches a pure function of a constant (Sesh, decision 164 (n)).
//!
//! `structure_world_reach` names all of `std` but what is known to reach nothing, and a process-wide static is
//! `std`'s: under one seed's run it holds whatever an earlier seed's run put there. A static is a pure cache when it
//! holds the same value whichever run made it, and then its own lines are no finding:
//!
//! - it is a `OnceLock` of this crate that no other crate can name, made empty by `OnceLock::new()`;
//! - nothing a `&` reaches of what it holds can change: no cell, as atomics and locks hold, and nothing a walk can't
//!   see into. An `Arc`'s two counts say how many share what it holds, and change none of it;
//! - it is only ever asked `get_or_init`, with a closure that captures nothing or a function, so nothing outside the
//!   initialiser goes into what it holds;
//! - nothing that initialiser can reach reads a clock, a file, the network, randomness or input.
//!
//! What it can reach is walked through this crate's code: every function, closure and constant it names, every trait
//! impl of a local type it holds (what `core` calls back into when it clones, compares or drops one) with those of the
//! local types inside it, every impl of a local trait it calls, and every static it names, which must be a pure cache
//! too. The walk stops at another crate, which counts only when it is `core` or `alloc` but `core::arch`, what `std`
//! holds that reaches nothing, or a crate its row holds to link no `std` (`Rule::NoStd`, held where that crate
//! compiles): a crate with no `std` below it has nothing to read any of those by. A call through a value whose code the
//! walk can't name, a static of another crate, and `asm!` are refused.

use std::collections::{HashMap, HashSet};

use rustc_ast::Mutability;
use rustc_hir::def::{DefKind, Res};
use rustc_hir::def_id::{DefId, LocalDefId};
use rustc_hir::intravisit::{self, Visitor};
use rustc_hir::{BodyId, Expr, ExprKind, HirId, Node, Pat, QPath};
use rustc_lint::LateContext;
use rustc_middle::hir::nested_filter;
use rustc_middle::ty::{self, GenericArg, Ty, TyCtxt, TypeckResults};

use super::harness_reach::from_where_it_says;
use super::world_reach::{CORE_WORLD, PURE_STD};
use super::{definitions_in, held_to_no_std, real_path, within};

/// The cell a pure cache is, and what of it a pure cache asks.
const CELL: &str = "std::sync::once_lock::OnceLock";
const MADE_EMPTY: &str = "std::sync::once_lock::OnceLock::new";
const MADE_ONCE: &str = "std::sync::once_lock::OnceLock::get_or_init";
/// What an `Arc` points at: two counts and, under this name, the value it shares.
const ARC_INNER: &str = "alloc::sync::ArcInner";
const ARC_VALUE: &str = "data";

/// Every place a static of this crate is named, and the body that names it.
type Named = HashMap<LocalDefId, Vec<(HirId, LocalDefId)>>;

/// The pure caches of the crate being compiled, and the places their `get_or_init` is asked.
#[derive(Default)]
pub struct PureCaches {
    statics: HashSet<LocalDefId>,
    asked: HashSet<HirId>,
}

impl PureCaches {
    /// Every static of this crate that is a pure cache.
    pub fn of(cx: &LateContext<'_>) -> Self {
        let tcx = cx.tcx;
        let named = named_statics(tcx);
        let mut caches = Self::default();
        for definition in tcx.hir_crate_items(()).definitions() {
            if !matches!(tcx.def_kind(definition), DefKind::Static { .. }) {
                continue;
            }
            if Reach::new(cx, &named).reads_nothing(definition) {
                caches.statics.insert(definition);
                for &(mention, _) in named.get(&definition).into_iter().flatten() {
                    caches.asked.insert(mention);
                    caches.asked.insert(tcx.parent_hir_id(mention));
                }
            }
        }
        caches
    }

    /// Whether a line of the cell at this place belongs to a pure cache: in its static's own item, which is its type
    /// and its `OnceLock::new()`, or at a `get_or_init` asked of it.
    pub fn hold(&self, place: HirId) -> bool {
        self.statics.contains(&place.owner.def_id) || self.asked.contains(&place)
    }

    pub fn is_empty(&self) -> bool {
        self.statics.is_empty()
    }
}

/// Whether a definition is the cell a pure cache is, or one of its methods.
pub fn of_the_cell(real: &str) -> bool {
    within(real, CELL)
}

/// Whether nothing a `&` reaches of a value of this type can change once it is made.
pub fn fixed_once_made<'tcx>(
    cx: &LateContext<'tcx>,
    held: Ty<'tcx>,
    seen: &mut HashSet<Ty<'tcx>>,
) -> bool {
    let tcx = cx.tcx;
    let Ok(held) = tcx.try_normalize_erasing_regions(ty::TypingEnv::fully_monomorphized(), held)
    else {
        return false;
    };
    if !seen.insert(held) {
        return true;
    }
    match *held.kind() {
        ty::Bool
        | ty::Char
        | ty::Int(_)
        | ty::Uint(_)
        | ty::Float(_)
        | ty::Str
        | ty::Never
        | ty::FnDef(..)
        | ty::FnPtr(..) => true,
        ty::Array(part, _)
        | ty::Slice(part)
        | ty::Ref(_, part, _)
        | ty::RawPtr(part, _)
        | ty::Pat(part, _) => fixed_once_made(cx, part, seen),
        ty::Tuple(parts) => parts.iter().all(|part| fixed_once_made(cx, part, seen)),
        ty::Adt(adt, arguments) => {
            if adt.is_unsafe_cell() {
                return false;
            }
            let counts_beside = real_path(cx, adt.did()) == ARC_INNER;
            let fields: Vec<Ty<'tcx>> = adt
                .all_fields()
                .filter(|field| !counts_beside || field.name.as_str() == ARC_VALUE)
                .map(|field| field.ty(tcx, arguments))
                .collect();
            fields
                .into_iter()
                .chain(arguments.types())
                .all(|part| fixed_once_made(cx, part, seen))
        }
        _ => false,
    }
}

/// Every place a static of this crate is named, and the body that names it. Each closure is a body of its own.
fn named_statics(tcx: TyCtxt<'_>) -> Named {
    struct Names<'a> {
        owner: LocalDefId,
        found: &'a mut Named,
    }
    impl<'v> Visitor<'v> for Names<'_> {
        fn visit_expr(&mut self, expr: &'v Expr<'v>) {
            if let ExprKind::Path(QPath::Resolved(_, path)) = expr.kind {
                if let Res::Def(DefKind::Static { .. }, definition) = path.res {
                    if let Some(definition) = definition.as_local() {
                        self.found
                            .entry(definition)
                            .or_default()
                            .push((expr.hir_id, self.owner));
                    }
                }
            }
            intravisit::walk_expr(self, expr);
        }
    }
    let mut found = Named::new();
    for owner in tcx.hir_body_owners() {
        let mut names = Names {
            owner,
            found: &mut found,
        };
        names.visit_body(tcx.hir_body_owned_by(owner));
    }
    found
}

/// What the walk has yet to read, or has read.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Reached {
    /// A function, a closure or a constant, by its body.
    Code(LocalDefId),
    /// A local type: what `core` and `alloc` call back into of it.
    Type(LocalDefId),
    /// A local trait: every impl a call of it can land on.
    Trait(LocalDefId),
    /// A static, which must be a pure cache.
    Static(LocalDefId),
}

/// A walk of everything one static's initialisers can reach.
struct Reach<'a, 'tcx> {
    cx: &'a LateContext<'tcx>,
    named: &'a Named,
    to_read: Vec<Reached>,
    seen: HashSet<Reached>,
    /// Whether something reached reads outside the program, or could.
    reads: bool,
}

impl<'a, 'tcx> Reach<'a, 'tcx> {
    fn new(cx: &'a LateContext<'tcx>, named: &'a Named) -> Self {
        Self {
            cx,
            named,
            to_read: Vec::new(),
            seen: HashSet::new(),
            reads: false,
        }
    }

    /// Whether this static is a pure cache.
    fn reads_nothing(mut self, cache: LocalDefId) -> bool {
        self.reach(Reached::Static(cache));
        while let Some(next) = self.to_read.pop() {
            if self.reads {
                break;
            }
            match next {
                Reached::Code(code) => self.code(code),
                Reached::Type(local) => self.local_type(local),
                Reached::Trait(local) => self.local_trait(local),
                Reached::Static(local) => self.cache(local),
            }
        }
        !self.reads
    }

    fn reach(&mut self, reached: Reached) {
        if self.seen.insert(reached) {
            self.to_read.push(reached);
        }
    }

    fn refuse(&mut self) {
        self.reads = true;
    }

    /// A static is a pure cache, or what it holds is whatever made it first.
    fn cache(&mut self, cache: LocalDefId) {
        let tcx = self.cx.tcx;
        let plain = matches!(
            tcx.def_kind(cache),
            DefKind::Static {
                mutability: Mutability::Not,
                nested: false,
                ..
            }
        );
        if !plain || tcx.is_foreign_item(cache) || tcx.effective_visibilities(()).is_exported(cache)
        {
            return self.refuse();
        }
        let ty::Adt(cell, held) = *tcx.type_of(cache).instantiate_identity().kind() else {
            return self.refuse();
        };
        if real_path(self.cx, cell.did()) != CELL
            || !fixed_once_made(self.cx, held.type_at(0), &mut HashSet::new())
        {
            return self.refuse();
        }
        // It is made empty.
        let made = tcx.hir_body_owned_by(cache).value;
        let made_empty = match made.kind {
            ExprKind::Call(callee, []) => self.is_made_empty(tcx.typeck(cache), callee),
            _ => false,
        };
        if !made_empty {
            return self.refuse();
        }
        // It is only ever asked `get_or_init`, by an initialiser that takes nothing from whoever asks.
        let named = self.named;
        for &(mention, owner) in named.get(&cache).into_iter().flatten() {
            let results = tcx.typeck(owner);
            let Node::Expr(asked) = tcx.parent_hir_node(mention) else {
                return self.refuse();
            };
            let ExprKind::MethodCall(_, receiver, [initialiser], _) = asked.kind else {
                return self.refuse();
            };
            let method = results
                .type_dependent_def_id(asked.hir_id)
                .map(|method| real_path(self.cx, method));
            if receiver.hir_id != mention || method.as_deref() != Some(MADE_ONCE) {
                return self.refuse();
            }
            match initialiser.kind {
                ExprKind::Closure(closure) if tcx.closure_captures(closure.def_id).is_empty() => {
                    self.reach(Reached::Code(closure.def_id));
                }
                // A function named as the initialiser is walked as the expression it is, so the types its path names, the
                // `Self` of a trait's method and a generic's arguments, are read with their impls.
                ExprKind::Path(ref qpath) => match results.qpath_res(qpath, initialiser.hir_id) {
                    Res::Def(DefKind::Fn | DefKind::AssocFn, _) => Walk {
                        reach: self,
                        results,
                    }
                    .visit_expr(initialiser),
                    _ => self.refuse(),
                },
                _ => self.refuse(),
            }
        }
    }

    /// Whether a call's callee is `OnceLock::new`.
    fn is_made_empty(&self, results: &TypeckResults<'tcx>, callee: &Expr<'_>) -> bool {
        let ExprKind::Path(ref qpath) = callee.kind else {
            return false;
        };
        let Res::Def(_, definition) = results.qpath_res(qpath, callee.hir_id) else {
            return false;
        };
        real_path(self.cx, definition) == MADE_EMPTY
    }

    /// Everything a body reaches.
    fn code(&mut self, code: LocalDefId) {
        let tcx = self.cx.tcx;
        let Some(body) = tcx.hir_maybe_body_owned_by(code) else {
            return;
        };
        let results = tcx.typeck(code);
        let mut walk = Walk {
            reach: self,
            results,
        };
        walk.visit_body(body);
    }

    /// What `core` and `alloc` call back into of a local type they are handed: its trait impls, its `Drop` among them,
    /// and those of the local types it holds. An impl counts when its trait reference names the type anywhere, its
    /// `Self` or the trait's own arguments, so `impl From<Local> for String` is read as `impl Default for Local` is.
    fn local_type(&mut self, local: LocalDefId) {
        let tcx = self.cx.tcx;
        let local = local.to_def_id();
        for impls in tcx.all_local_trait_impls(()).values() {
            for implementation in impls {
                let named = tcx.impl_trait_ref(*implementation).instantiate_identity().args;
                let mentions = named.iter().flat_map(|arg| arg.walk()).any(|part| {
                    matches!(part.as_type().map(Ty::kind), Some(ty::Adt(adt, _)) if adt.did() == local)
                });
                if mentions {
                    self.items_of(implementation.to_def_id());
                }
            }
        }
        for field in tcx.adt_def(local).all_fields() {
            self.types(tcx.type_of(field.did).instantiate_identity());
        }
    }

    /// Every impl of a local trait, since a call on a type parameter or a `dyn` can land on any, and its own bodies.
    fn local_trait(&mut self, local: LocalDefId) {
        let tcx = self.cx.tcx;
        self.items_of(local.to_def_id());
        if let Some(impls) = tcx.all_local_trait_impls(()).get(&local.to_def_id()) {
            for implementation in impls {
                self.items_of(implementation.to_def_id());
            }
        }
    }

    fn items_of(&mut self, owner: DefId) {
        let tcx = self.cx.tcx;
        for item in tcx.associated_item_def_ids(owner) {
            if let Some(local) = item.as_local() {
                if matches!(tcx.def_kind(*item), DefKind::AssocFn | DefKind::AssocConst) {
                    self.reach(Reached::Code(local));
                }
            }
        }
    }

    /// Everything a type names. The walk fails closed: a type it can't pin down to what runs, a parameter, an alias or
    /// a projection, an associated type among them, or a trait object of a trait not this crate's, whose impls it can't
    /// all read, could be anything at run time, so it makes the static a finding.
    fn types(&mut self, held: Ty<'tcx>) {
        if held.walk().filter_map(GenericArg::as_type).any(unpinned) {
            return self.refuse();
        }
        for definition in definitions_in(held) {
            self.definition(definition);
        }
    }

    /// A definition the walk lands on.
    fn definition(&mut self, definition: DefId) {
        let tcx = self.cx.tcx;
        let kind = tcx.def_kind(definition);
        let Some(local) = definition.as_local() else {
            if matches!(kind, DefKind::Static { .. }) || !reads_nothing_outside(self.cx, definition)
            {
                self.refuse();
            }
            return;
        };
        if tcx.is_foreign_item(definition) {
            return self.refuse();
        }
        match kind {
            DefKind::AssocFn | DefKind::AssocConst => {
                if let Some(of) = tcx.trait_of_assoc(definition).and_then(DefId::as_local) {
                    self.reach(Reached::Trait(of));
                }
                self.reach(Reached::Code(local));
            }
            DefKind::Fn | DefKind::Closure | DefKind::Const | DefKind::InlineConst => {
                self.reach(Reached::Code(local));
            }
            DefKind::Static { .. } => self.reach(Reached::Static(local)),
            DefKind::Struct | DefKind::Enum | DefKind::Union => self.reach(Reached::Type(local)),
            DefKind::Trait => self.reach(Reached::Trait(local)),
            // A constructor, a variant or a field reads nothing: the type it is of is held where it is, and walked there.
            DefKind::Ctor(..) | DefKind::Variant | DefKind::Field => {}
            // Anything else the walk can't follow, an associated type, an alias or a generic's parameter, is a finding.
            _ => self.refuse(),
        }
    }
}

/// A type the walk can't pin down to the code that runs for it.
fn unpinned(part: Ty<'_>) -> bool {
    match *part.kind() {
        ty::Param(_) | ty::Alias(..) | ty::Bound(..) | ty::Placeholder(_) | ty::Infer(_) | ty::Error(_) => true,
        ty::Dynamic(bounds, ..) => !bounds.principal_def_id().is_some_and(|principal| principal.is_local()),
        _ => false,
    }
}

/// Whether a definition of another crate reads nothing outside the program, as far as this crate can know: `core` and
/// `alloc` but `core::arch`, what `std` holds that reaches nothing, and a crate held to link no `std`.
fn reads_nothing_outside(cx: &LateContext<'_>, definition: DefId) -> bool {
    let real = real_path(cx, definition);
    if within(&real, CORE_WORLD) || !from_where_it_says(cx, definition.krate) {
        return false;
    }
    let krate = cx.tcx.crate_name(definition.krate);
    match krate.as_str() {
        "core" | "alloc" => true,
        "std" => PURE_STD.iter().any(|path| within(&real, path)),
        name => held_to_no_std(name),
    }
}

/// One body's walk, and its closures'.
struct Walk<'r, 'a, 'tcx> {
    reach: &'r mut Reach<'a, 'tcx>,
    results: &'tcx TypeckResults<'tcx>,
}

impl<'tcx> Walk<'_, '_, 'tcx> {
    /// The static a `get_or_init` is asked of.
    fn asked_of_a_static(&self, asked: &Expr<'_>, receiver: &Expr<'_>) -> Option<LocalDefId> {
        let ExprKind::Path(QPath::Resolved(None, path)) = receiver.kind else {
            return None;
        };
        let Res::Def(DefKind::Static { .. }, cache) = path.res else {
            return None;
        };
        let method = self.results.type_dependent_def_id(asked.hir_id)?;
        if real_path(self.reach.cx, method) == MADE_ONCE {
            cache.as_local()
        } else {
            None
        }
    }

    fn held(&mut self, held: Option<Ty<'tcx>>) {
        if let Some(held) = held {
            self.reach.types(held);
        }
    }
}

impl<'tcx> Visitor<'tcx> for Walk<'_, '_, 'tcx> {
    type NestedFilter = nested_filter::OnlyBodies;

    fn maybe_tcx(&mut self) -> Self::MaybeTyCtxt {
        self.reach.cx.tcx
    }

    // A closure runs with the code that makes it, whose typeck results it shares. A constant's body ran while
    // compiling, and is walked by its own results when it is named, for the functions it names.
    fn visit_nested_body(&mut self, id: BodyId) {
        let tcx = self.reach.cx.tcx;
        if tcx.is_closure_like(tcx.hir_body_owner_def_id(id).to_def_id()) {
            self.visit_body(tcx.hir_body(id));
        }
    }

    fn visit_pat(&mut self, pat: &'tcx Pat<'tcx>) {
        self.held(self.results.node_type_opt(pat.hir_id));
        intravisit::walk_pat(self, pat);
    }

    fn visit_expr(&mut self, expr: &'tcx Expr<'tcx>) {
        let results = self.results;
        // A pure cache asked of another answers for itself and its initialisers, and its cell is no reading.
        if let ExprKind::MethodCall(_, receiver, arguments, _) = expr.kind {
            if let Some(cache) = self.asked_of_a_static(expr, receiver) {
                self.reach.reach(Reached::Static(cache));
                self.held(results.node_type_opt(expr.hir_id));
                for argument in arguments {
                    self.visit_expr(argument);
                }
                return;
            }
        }
        match expr.kind {
            ExprKind::Path(ref qpath) => match results.qpath_res(qpath, expr.hir_id) {
                Res::Def(_, definition) => self.reach.definition(definition),
                Res::Local(_) | Res::SelfCtor(_) => {}
                _ => self.reach.refuse(),
            },
            // A function is named by its path, and a closure here is walked here. Anything else called is a value
            // whose code the walk can't name.
            ExprKind::Call(callee, _) => match results.expr_ty_adjusted_opt(callee).map(Ty::kind) {
                Some(ty::FnDef(..)) => {}
                Some(&ty::Closure(closure, _)) => self.reach.definition(closure),
                _ => self.reach.refuse(),
            },
            ExprKind::ConstBlock(block) => self.reach.definition(block.def_id.to_def_id()),
            ExprKind::InlineAsm(_) => self.reach.refuse(),
            _ => {}
        }
        // A method, an operator, an index or a call of a closure, as typeck resolved it.
        if let Some(definition) = results.type_dependent_def_id(expr.hir_id) {
            self.reach.definition(definition);
        }
        self.held(results.node_type_opt(expr.hir_id));
        if let Some(arguments) = results.node_args_opt(expr.hir_id) {
            for argument in arguments.types() {
                self.reach.types(argument);
            }
        }
        for adjustment in results.expr_adjustments(expr) {
            self.reach.types(adjustment.target);
        }
        intravisit::walk_expr(self, expr);
    }
}
