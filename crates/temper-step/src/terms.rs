//! The terms of the one proof language (S-VERIFY-03): what a question states, what a proof step
//! concludes, and what the step over solver terms will compute.
//!
//! Terms live in one arena and are shared: a term built twice is the same `TermId`, so two terms are
//! equal exactly when their ids are, and a proof's terms cost what their distinct pieces cost. Nothing
//! here holds itself through a pointer, so dropping a term can't recurse.
//!
//! Every term is well sorted from the moment it exists. The constructors refuse anything else, so a
//! rule that builds a conclusion can't build one that means nothing.
//!
//! Sorts are Bool, Int, sorts a question declares, datatypes it declares, and arrays of those, keyed by
//! what holds no array. A type the language has no sort for has no term, and a proof about it counts for
//! nothing, which is what S-VERIFY-03 asks of an unsupported type or construct. Lean's proofs of the
//! rules speak only of the signatures it can say, so a shape the Rust reads and Lean can't say is a proof
//! with no theorem behind it: `declare_datatype` and `array_sort` refuse those.
//!
//! `checks/49-core-proofs` proves what is in this file's `verus!` marks. Each id stands for a tree, `Tm`,
//! which is Lean's `Term` of `proofs/lean/checker/Checker/Syntax.lean` as a Verus type, and the arena holds
//! that: a term's sort is what Lean's `sortOf` says of its tree, its free variables are what `freeVars`
//! says, and two ids are one exactly when their trees are. So a rule proved over these trees is a rule
//! proved over what Lean's theorems speak of. That the `Tm` here says what Lean's `Term` says is compared by
//! reading, as `proofs/lean/checker/README.md` says.

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use temper_ir::errors::LimitReached;
use temper_ir::limits::{Count, DepthLeft, Levels, Limit, POLYNOMIAL_TERMS, RECURSION, TERM_NODES};

/*@ use alloc::boxed::Box; @*/
/*@ use vstd::iset::ISet; @*/
/*@ use vstd::std_specs::iter::*; @*/

/*@ verus! { @*/

/// One term in its arena.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct TermId(usize);

/*@
impl vstd::std_specs::cmp::PartialEqSpecImpl for TermId {
    open spec fn obeys_eq_spec() -> bool { true }
    open spec fn eq_spec(&self, other: &TermId) -> bool { *self == *other }
}

impl vstd::std_specs::cmp::PartialOrdSpecImpl for TermId {
    open spec fn obeys_partial_cmp_spec() -> bool { true }
    closed spec fn partial_cmp_spec(&self, other: &TermId) -> Option<core::cmp::Ordering> {
        Some(order_of(self.0 as int, other.0 as int))
    }
}

impl vstd::std_specs::cmp::OrdSpecImpl for TermId {
    open spec fn obeys_cmp_spec() -> bool { true }
    closed spec fn cmp_spec(&self, other: &TermId) -> core::cmp::Ordering {
        order_of(self.0 as int, other.0 as int)
    }
}

/// The order of two numbers, which is what rustc derives on a type that wraps one.
pub open spec fn order_of(a: int, b: int) -> core::cmp::Ordering {
    if a < b {
        core::cmp::Ordering::Less
    } else if a == b {
        core::cmp::Ordering::Equal
    } else {
        core::cmp::Ordering::Greater
    }
}

/// Two ids are equal when their numbers are, which is what rustc derives.
pub proof fn term_ids_read_as_numbers()
    ensures
        forall|a: TermId, b: TermId| a.at() == b.at() ==> a == b,
{
}

/// A set or a map of term ids says what it does. Its order is rustc's, derived from the number an id holds.
pub proof fn term_ids_are_ordered()
    ensures
        vstd::laws_cmp::obeys_cmp::<TermId>(),
{
    reveal(vstd::laws_eq::obeys_eq_spec_properties);
    reveal(vstd::laws_cmp::obeys_partial_cmp_spec_properties);
    reveal(vstd::laws_cmp::obeys_cmp_partial_ord);
    reveal(vstd::laws_cmp::obeys_cmp_ord);
}
@*/

/// The term `false`, as a proof can read it. Only this file can make a term.
const FALSE_TERM: TermId = TermId(1);

impl TermId {
    /*@
    /// Is this the term `false`?
    pub closed spec fn means_false(self) -> bool {
        self == FALSE_TERM
    }

    /// The place this id names in an arena.
    pub closed spec fn at(self) -> int {
        self.0 as int
    }
    @*/

    /// Whether this id comes before that one, or is it.
    pub fn comes_before(self, other: TermId) -> bool /*@ named before @*/
    /*@ ensures before == (self.at() <= other.at()), @*/ {
        self.0 <= other.0
    }

    /// Is this the term `false`? Terms share an arena, so a term is `false` exactly when its id is.
    pub fn is_false(self) -> bool /*@ named is_false @*/
    /*@ ensures is_false == self.means_false(), @*/ {
        self.0 == FALSE_TERM.0
    }
}

/// One sort in its arena.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct SortId(usize);

/*@
impl vstd::std_specs::cmp::PartialEqSpecImpl for SortId {
    open spec fn obeys_eq_spec() -> bool { true }
    open spec fn eq_spec(&self, other: &SortId) -> bool { *self == *other }
}

impl vstd::std_specs::cmp::PartialOrdSpecImpl for SortId {
    open spec fn obeys_partial_cmp_spec() -> bool { true }
    closed spec fn partial_cmp_spec(&self, other: &SortId) -> Option<core::cmp::Ordering> {
        Some(order_of(self.0 as int, other.0 as int))
    }
}

impl vstd::std_specs::cmp::OrdSpecImpl for SortId {
    open spec fn obeys_cmp_spec() -> bool { true }
    closed spec fn cmp_spec(&self, other: &SortId) -> core::cmp::Ordering {
        order_of(self.0 as int, other.0 as int)
    }
}

/// A map keyed by sorts says what it does, as one keyed by terms does.
pub proof fn sort_ids_are_ordered()
    ensures
        vstd::laws_cmp::obeys_cmp::<SortId>(),
{
    reveal(vstd::laws_eq::obeys_eq_spec_properties);
    reveal(vstd::laws_cmp::obeys_partial_cmp_spec_properties);
    reveal(vstd::laws_cmp::obeys_cmp_partial_ord);
    reveal(vstd::laws_cmp::obeys_cmp_ord);
}

impl SortId {
    /// The place this id names in an arena's sorts.
    pub closed spec fn at(self) -> int {
        self.0 as int
    }
}
@*/

/// One name a question or a proof used.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct NameId(usize);

/*@
impl vstd::std_specs::cmp::PartialEqSpecImpl for NameId {
    open spec fn obeys_eq_spec() -> bool { true }
    open spec fn eq_spec(&self, other: &NameId) -> bool { *self == *other }
}

impl vstd::std_specs::cmp::PartialOrdSpecImpl for NameId {
    open spec fn obeys_partial_cmp_spec() -> bool { true }
    closed spec fn partial_cmp_spec(&self, other: &NameId) -> Option<core::cmp::Ordering> {
        Some(order_of(self.0 as int, other.0 as int))
    }
}

impl vstd::std_specs::cmp::OrdSpecImpl for NameId {
    open spec fn obeys_cmp_spec() -> bool { true }
    closed spec fn cmp_spec(&self, other: &NameId) -> core::cmp::Ordering {
        order_of(self.0 as int, other.0 as int)
    }
}

/// A map keyed by names says what it does, as one keyed by terms does.
pub proof fn name_ids_are_ordered()
    ensures
        vstd::laws_cmp::obeys_cmp::<NameId>(),
{
    reveal(vstd::laws_eq::obeys_eq_spec_properties);
    reveal(vstd::laws_cmp::obeys_partial_cmp_spec_properties);
    reveal(vstd::laws_cmp::obeys_cmp_partial_ord);
    reveal(vstd::laws_cmp::obeys_cmp_ord);
}
@*/

/// The sort of a truth value.
pub /*@ closed @*/ const BOOL: SortId = SortId(0);
/// The sort of an unbounded integer.
pub /*@ closed @*/ const INT: SortId = SortId(1);
/// The term `true`.
pub /*@ closed @*/ const TRUE: TermId = TermId(0);
/// The term `false`.
pub /*@ closed @*/ const FALSE: TermId = FALSE_TERM;

/// The language's built-in operators, each with one meaning.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Op {
    Not,
    And,
    Or,
    Implies,
    Xor,
    Eq,
    Distinct,
    Ite,
    Add,
    Sub,
    Neg,
    Mul,
    Lt,
    Le,
    Gt,
    Ge,
    Select,
    Store,
}

/*@
impl vstd::std_specs::cmp::PartialEqSpecImpl for Op {
    open spec fn obeys_eq_spec() -> bool { true }
    open spec fn eq_spec(&self, other: &Op) -> bool { *self == *other }
}
@*/

/// `forall` or `exists`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Quantifier {
    Forall,
    Exists,
}

/*@ } @*/

/*@ verus! { @*/

/*@
/// What `Op::named` reads, and `OPS` in `translate/rows_from_table.py`.
pub open spec fn op_named(word: Seq<char>) -> Option<Op> {
    if word == "not"@ {
        Some(Op::Not)
    } else if word == "and"@ {
        Some(Op::And)
    } else if word == "or"@ {
        Some(Op::Or)
    } else if word == "=>"@ {
        Some(Op::Implies)
    } else if word == "xor"@ {
        Some(Op::Xor)
    } else if word == "="@ {
        Some(Op::Eq)
    } else if word == "distinct"@ {
        Some(Op::Distinct)
    } else if word == "ite"@ {
        Some(Op::Ite)
    } else if word == "+"@ {
        Some(Op::Add)
    } else if word == "-"@ {
        Some(Op::Sub)
    } else if word == "*"@ {
        Some(Op::Mul)
    } else if word == "<"@ {
        Some(Op::Lt)
    } else if word == "<="@ {
        Some(Op::Le)
    } else if word == ">"@ {
        Some(Op::Gt)
    } else if word == ">="@ {
        Some(Op::Ge)
    } else if word == "select"@ {
        Some(Op::Select)
    } else if word == "store"@ {
        Some(Op::Store)
    } else {
        None
    }
}
@*/

impl Op {
    /// The operator a word of the language's text names. `-` names `Sub` here, and a reader that finds
    /// it with one argument means `Neg`.
    pub fn named(word: &str) -> Option<Op> /*@ named op @*/
    /*@
        ensures
            op == op_named(word@),
    @*/ {
        if word == "not" {
            Some(Op::Not)
        } else if word == "and" {
            Some(Op::And)
        } else if word == "or" {
            Some(Op::Or)
        } else if word == "=>" {
            Some(Op::Implies)
        } else if word == "xor" {
            Some(Op::Xor)
        } else if word == "=" {
            Some(Op::Eq)
        } else if word == "distinct" {
            Some(Op::Distinct)
        } else if word == "ite" {
            Some(Op::Ite)
        } else if word == "+" {
            Some(Op::Add)
        } else if word == "-" {
            Some(Op::Sub)
        } else if word == "*" {
            Some(Op::Mul)
        } else if word == "<" {
            Some(Op::Lt)
        } else if word == "<=" {
            Some(Op::Le)
        } else if word == ">" {
            Some(Op::Gt)
        } else if word == ">=" {
            Some(Op::Ge)
        } else if word == "select" {
            Some(Op::Select)
        } else if word == "store" {
            Some(Op::Store)
        } else {
            None
        }
    }
}

/*@ } @*/

impl Op {
    /// The word the language's text writes this operator with.
    pub fn word(self) -> &'static str {
        match self {
            Op::Not => "not",
            Op::And => "and",
            Op::Or => "or",
            Op::Implies => "=>",
            Op::Xor => "xor",
            Op::Eq => "=",
            Op::Distinct => "distinct",
            Op::Ite => "ite",
            Op::Add => "+",
            Op::Sub | Op::Neg => "-",
            Op::Mul => "*",
            Op::Lt => "<",
            Op::Le => "<=",
            Op::Gt => ">",
            Op::Ge => ">=",
            Op::Select => "select",
            Op::Store => "store",
        }
    }
}

/*@ data { @*/

/// What a sort is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum SortNode {
    Bool,
    Int,
    /// A sort a question declares, with nothing known of its values.
    Declared(NameId),
    /// A datatype a question declares, closed over its constructors.
    Datatype(NameId),
    Array {
        index: SortId,
        element: SortId,
    },
}

/// What a term is.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Node {
    Bool(bool),
    Int(i128),
    /// A variable, free in a proof step's schema or bound by a quantifier above it.
    Var {
        name: NameId,
        sort: SortId,
    },
    Op {
        op: Op,
        args: Vec<TermId>,
    },
    /// A declared constant, function, constructor or selector applied to its arguments.
    Call {
        symbol: NameId,
        args: Vec<TermId>,
    },
    /// Whether a datatype value was built by this constructor.
    Is {
        constructor: NameId,
        of: TermId,
    },
    Quantified {
        quantifier: Quantifier,
        vars: Vec<TermId>,
        body: TermId,
    },
    /// A name for a term, standing for its value (a solver's purification skolem).
    Purified {
        of: TermId,
    },
    /// The `index`th witness of a closed `forall` being false (a solver's skolem).
    Witness {
        of: TermId,
        index: usize,
    },
}

/// What a declared name is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Symbol {
    /// A function, or a constant when it takes no parameters.
    Function { params: Vec<SortId>, result: SortId },
    Constructor {
        datatype: SortId,
        fields: Vec<SortId>,
        selectors: Vec<NameId>,
    },
    Selector {
        datatype: SortId,
        constructor: NameId,
        field: SortId,
    },
}

/// One field of a constructor, as a question declares it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldDeclaration {
    pub selector: String,
    pub sort: SortId,
}

/// One constructor of a datatype, as a question declares it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConstructorDeclaration {
    pub name: String,
    pub fields: Vec<FieldDeclaration>,
}

/*@ } @*/

/*@ verus! { @*/

/// Why a term or a declaration can't exist. These hold no text from what was read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TermError {
    /// An operator or symbol got arguments of the wrong number or sort.
    IllSorted,
    /// A name no declaration gave.
    UnknownName,
    /// A name declared again as something else.
    DeclaredTwice,
    /// An id from another arena.
    NotInThisArena,
    /// Substituting would have put a free variable under a binder of the same name.
    WouldCapture,
    /// A witness of a formula with free variables, which would name no one value.
    WitnessOfOpenFormula,
    /// A quantifier over no variables, or over one variable twice.
    BadBinder,
    /// A datatype that says one name twice among its constructors and selectors, or has no finite value.
    /// cvc5 and Z3 refuse each, and no model has one: Lean's `Signature` holds a field by its position,
    /// so it can't say that one selector reads two fields.
    BadDatatype,
    /// A map keyed by a map, or by a datatype holding one. Lean's values can't hold a function from maps.
    KeyHoldsAMap,
    /// Went past a limit, a depth limit included.
    Limit(LimitReached),
}

impl From<LimitReached> for TermError {
    fn from(reached: LimitReached) -> Self {
        Self::Limit(reached)
    }
}

/*@
impl vstd::std_specs::convert::FromSpecImpl<LimitReached> for TermError {
    open spec fn obeys_from_spec() -> bool { true }
    open spec fn from_spec(reached: LimitReached) -> TermError { TermError::Limit(reached) }
}
@*/

/*@
// ---- Lean's terms, as a Verus type ----
//
// What follows mirrors `Checker/Syntax.lean` and `Checker/Sorts.lean`, under the same names as far as Rust's
// case allows. Lean's `Name` is a `NameId` here, and its `Ty` a `SortId`: an arena holds one id for each. A
// `Head.symbol`, `.ctor` and `.field` of Lean's are all `Head::Symbol` here, and which it is is what the
// signature says of that name, since a name is one of those. `.isCtor d c` is `Head::Is(c)`.

/// Lean's `Var`.
pub ghost struct V {
    pub name: NameId,
    pub sort: SortId,
}

/// Lean's `Head`.
pub ghost enum Head {
    Op(Op),
    Purify,
    List,
    Symbol(NameId),
    Is(NameId),
}

/// Lean's `Term`.
pub ghost enum Tm {
    Var(V),
    Bool(bool),
    Int(int),
    App(Head, Seq<Tm>),
    Quant(Quantifier, Seq<V>, Box<Tm>),
    Witness(Box<Tm>, nat),
}

/// Lean's `Term.not`.
pub open spec fn tm_not(a: Tm) -> Tm { Tm::App(Head::Op(Op::Not), seq![a]) }
/// Lean's `Term.and`.
pub open spec fn tm_and(fs: Seq<Tm>) -> Tm { Tm::App(Head::Op(Op::And), fs) }
/// Lean's `Term.or`.
pub open spec fn tm_or(fs: Seq<Tm>) -> Tm { Tm::App(Head::Op(Op::Or), fs) }
/// Lean's `Term.implies`.
pub open spec fn tm_implies(a: Tm, b: Tm) -> Tm { Tm::App(Head::Op(Op::Implies), seq![a, b]) }
/// Lean's `Term.eq`.
pub open spec fn tm_eq(a: Tm, b: Tm) -> Tm { Tm::App(Head::Op(Op::Eq), seq![a, b]) }
/// Lean's `Term.list`.
pub open spec fn tm_list(ts: Seq<Tm>) -> Tm { Tm::App(Head::List, ts) }
/// Lean's `Term.purify`.
pub open spec fn tm_purify(t: Tm) -> Tm { Tm::App(Head::Purify, seq![t]) }

/// Lean's `Term.freeVars`.
pub open spec fn free_vars(t: Tm) -> Seq<V>
    decreases t,
{
    match t {
        Tm::Var(v) => seq![v],
        Tm::Bool(_) | Tm::Int(_) | Tm::Witness(..) => seq![],
        Tm::App(_, args) => free_vars_list(args),
        Tm::Quant(_, vs, body) => free_vars(*body).filter(|x: V| !vs.contains(x)),
    }
}

/// Lean's `Term.freeVarsList`.
pub open spec fn free_vars_list(ts: Seq<Tm>) -> Seq<V>
    decreases ts,
{
    if ts.len() == 0 {
        seq![]
    } else {
        free_vars(ts[0]) + free_vars_list(ts.drop_first())
    }
}

/// Lean's `Term.hasFree`.
pub open spec fn has_free(x: V, t: Tm) -> bool {
    free_vars(t).contains(x)
}

/// Lean's `Signature`, as an arena holds it: which sorts there are, what each name declares, and each
/// datatype's constructors.
pub ghost struct Sig {
    pub sorts: Seq<SortNode>,
    pub symbols: Map<NameId, Symbol>,
    pub constructors: Map<SortId, Vec<NameId>>,
}

/// What a constructor's fields are, if this name is one.
pub open spec fn fields_of(sig: Sig, constructor: NameId) -> Option<Seq<SortId>> {
    if sig.symbols.contains_key(constructor) && sig.symbols[constructor] is Constructor {
        Some(sig.symbols[constructor]->fields@)
    } else {
        None
    }
}

/// Lean's `Signature.ctorsOf`.
pub open spec fn ctors_of(sig: Sig, d: SortId) -> Seq<NameId> {
    if sig.constructors.contains_key(d) { sig.constructors[d]@ } else { seq![] }
}

/// What a sort is, if the signature holds it.
pub open spec fn sort_node_of(sig: Sig, s: SortId) -> Option<SortNode> {
    if 0 <= s.at() < sig.sorts.len() { Some(sig.sorts[s.at()]) } else { None }
}

/// Lean's `Signature.noMapGiven`.
pub open spec fn no_map_given(sig: Sig, key_data: Set<SortId>, s: SortId) -> bool {
    match sort_node_of(sig, s) {
        Some(SortNode::Array { .. }) => false,
        Some(SortNode::Datatype(_)) => key_data.contains(s),
        _ => true,
    }
}

/// Lean's `Signature.stillNoMap`.
pub open spec fn still_no_map(sig: Sig, key_data: Set<SortId>) -> Set<SortId> {
    key_data.filter(|d: SortId| forall|c: int, f: int|
        0 <= c < ctors_of(sig, d).len()
            && #[trigger] fields_of(sig, ctors_of(sig, d)[c]) is Some
            && 0 <= f < fields_of(sig, ctors_of(sig, d)[c])->0.len()
            ==> no_map_given(sig, key_data, #[trigger] fields_of(sig, ctors_of(sig, d)[c])->0[f]))
}

/// Lean's `Signature.keySearch`, after this many rounds.
pub open spec fn key_search(sig: Sig, rounds: nat) -> Set<SortId>
    decreases rounds,
{
    if rounds == 0 {
        sig.constructors.dom()
    } else {
        still_no_map(sig, key_search(sig, (rounds - 1) as nat))
    }
}

/// Lean's `Signature.keyDatatypes`.
pub open spec fn key_datatypes(sig: Sig) -> Set<SortId> {
    let found = key_search(sig, sig.constructors.dom().len());
    if still_no_map(sig, found) == found { found } else { Set::empty() }
}

/// Lean's `Signature.isKey`.
pub open spec fn is_key(sig: Sig, s: SortId) -> bool {
    match sort_node_of(sig, s) {
        Some(SortNode::Array { .. }) => false,
        Some(SortNode::Datatype(_)) => key_datatypes(sig).contains(s),
        _ => true,
    }
}

/// Lean's `Signature.declared`. A sort is in the signature's table only if it was declared or built from
/// what was.
pub open spec fn declared(sig: Sig, s: SortId) -> bool
    decreases s.at(),
{
    match sort_node_of(sig, s) {
        Some(SortNode::Bool) | Some(SortNode::Int) | Some(SortNode::Declared(_)) => true,
        Some(SortNode::Datatype(_)) => ctors_of(sig, s).len() > 0,
        Some(SortNode::Array { index, element }) => {
            if s.at() > index.at() >= 0 && s.at() > element.at() >= 0 {
                is_key(sig, index) && declared(sig, index) && declared(sig, element)
            } else {
                false
            }
        }
        None => false,
    }
}

/// Every one of these sorts is this one.
pub open spec fn all_are(tys: Seq<SortId>, s: SortId) -> bool {
    forall|i: int| 0 <= i < tys.len() ==> #[trigger] tys[i] == s
}

/// Lean's `Head.resultSort`.
pub open spec fn result_sort(sig: Sig, head: Head, tys: Seq<SortId>) -> Option<SortId> {
    match head {
        Head::Op(op) => match op {
            Op::Not => if tys =~= seq![BOOL] { Some(BOOL) } else { None },
            Op::And | Op::Or => if tys.len() >= 1 && all_are(tys, BOOL) { Some(BOOL) } else { None },
            Op::Implies | Op::Xor => if tys =~= seq![BOOL, BOOL] { Some(BOOL) } else { None },
            Op::Eq => if tys.len() == 2 && tys[0] == tys[1] { Some(BOOL) } else { None },
            Op::Distinct => if tys.len() >= 2 && all_are(tys, tys[0]) { Some(BOOL) } else { None },
            Op::Ite => if tys.len() == 3 && tys[0] == BOOL && tys[1] == tys[2] { Some(tys[1]) } else { None },
            Op::Add | Op::Mul => if tys.len() >= 1 && all_are(tys, INT) { Some(INT) } else { None },
            Op::Sub => if tys =~= seq![INT, INT] { Some(INT) } else { None },
            Op::Neg => if tys =~= seq![INT] { Some(INT) } else { None },
            Op::Lt | Op::Le | Op::Gt | Op::Ge => if tys =~= seq![INT, INT] { Some(BOOL) } else { None },
            Op::Select => if tys.len() == 2 {
                match sort_node_of(sig, tys[0]) {
                    Some(SortNode::Array { index, element }) =>
                        if is_key(sig, index) && tys[1] == index { Some(element) } else { None },
                    _ => None,
                }
            } else {
                None
            },
            Op::Store => if tys.len() == 3 {
                match sort_node_of(sig, tys[0]) {
                    Some(SortNode::Array { index, element }) =>
                        if is_key(sig, index) && tys[1] == index && tys[2] == element { Some(tys[0]) } else { None },
                    _ => None,
                }
            } else {
                None
            },
        },
        Head::Purify => if tys.len() == 1 { Some(tys[0]) } else { None },
        Head::List => None,
        Head::Symbol(name) => {
            if sig.symbols.contains_key(name) {
                match sig.symbols[name] {
                    Symbol::Function { params, result } => if params@ =~= tys { Some(result) } else { None },
                    Symbol::Constructor { datatype, fields, .. } =>
                        if fields@ =~= tys { Some(datatype) } else { None },
                    Symbol::Selector { datatype, field, .. } =>
                        if tys =~= seq![datatype] && declared(sig, field) { Some(field) } else { None },
                }
            } else {
                None
            }
        }
        Head::Is(constructor) => {
            if tys.len() == 1 && sig.symbols.contains_key(constructor) {
                match sig.symbols[constructor] {
                    Symbol::Constructor { datatype, .. } => if datatype == tys[0] { Some(BOOL) } else { None },
                    _ => None,
                }
            } else {
                None
            }
        }
    }
}

/// Lean's `distinctVars`.
pub open spec fn distinct_vars(vs: Seq<V>) -> bool {
    forall|i: int, j: int| 0 <= i < j < vs.len() ==> #[trigger] vs[i] != #[trigger] vs[j]
}

/// Lean's `bindsWell`.
pub open spec fn binds_well(sig: Sig, vs: Seq<V>) -> bool {
    &&& vs.len() > 0
    &&& distinct_vars(vs)
    &&& forall|i: int| 0 <= i < vs.len() ==> declared(sig, #[trigger] vs[i].sort)
}

/// Lean's `sortOf`.
pub open spec fn sort_of(sig: Sig, t: Tm) -> Option<SortId>
    decreases t,
{
    match t {
        Tm::Var(v) => if declared(sig, v.sort) { Some(v.sort) } else { None },
        Tm::Bool(_) => Some(BOOL),
        Tm::Int(_) => Some(INT),
        Tm::App(head, args) => match sorts_of(sig, args) {
            Some(tys) => result_sort(sig, head, tys),
            None => None,
        },
        Tm::Quant(_, vs, body) =>
            if binds_well(sig, vs) && sort_of(sig, *body) == Some(BOOL) { Some(BOOL) } else { None },
        Tm::Witness(of, index) => match *of {
            Tm::Quant(Quantifier::Forall, vs, body) =>
                if binds_well(sig, vs) && sort_of(sig, *body) == Some(BOOL)
                    && free_vars(Tm::Quant(Quantifier::Forall, vs, body)).len() == 0 && index < vs.len() {
                    Some(vs[index as int].sort)
                } else {
                    None
                },
            _ => None,
        },
    }
}

/// Lean's `sortsOf`.
pub open spec fn sorts_of(sig: Sig, ts: Seq<Tm>) -> Option<Seq<SortId>>
    decreases ts,
{
    if ts.len() == 0 {
        Some(seq![])
    } else {
        match (sort_of(sig, ts[0]), sorts_of(sig, ts.drop_first())) {
            (Some(s), Some(ss)) => Some(seq![s] + ss),
            _ => None,
        }
    }
}

// ---- what an arena holds ----

/// The trees these ids stand for.
pub open spec fn trees_at(trees: Seq<Tm>, ids: Seq<TermId>) -> Seq<Tm> {
    ids.map_values(|id: TermId| trees[id.at()])
}

/// The tree a node stands for, given the trees its parts stand for.
pub open spec fn lifted(trees: Seq<Tm>, node: Node) -> Tm {
    match node {
        Node::Bool(b) => Tm::Bool(b),
        Node::Int(n) => Tm::Int(n as int),
        Node::Var { name, sort } => Tm::Var(V { name, sort }),
        Node::Op { op, args } => Tm::App(Head::Op(op), trees_at(trees, args@)),
        Node::Call { symbol, args } => Tm::App(Head::Symbol(symbol), trees_at(trees, args@)),
        Node::Is { constructor, of } => Tm::App(Head::Is(constructor), seq![trees[of.at()]]),
        Node::Quantified { quantifier, vars, body } =>
            Tm::Quant(quantifier, vars_of(trees_at(trees, vars@)), Box::new(trees[body.at()])),
        Node::Purified { of } => Tm::App(Head::Purify, seq![trees[of.at()]]),
        Node::Witness { of, index } => Tm::Witness(Box::new(trees[of.at()]), index as nat),
    }
}

/// The variables these trees are, each of which is one.
pub open spec fn vars_of(ts: Seq<Tm>) -> Seq<V> {
    ts.map_values(|t: Tm| t->Var_0)
}

/// Every id here is below this place.
pub open spec fn ids_below(ids: Seq<TermId>, bound: int) -> bool {
    forall|i: int| 0 <= i < ids.len() ==> 0 <= #[trigger] ids[i].at() < bound
}

/// A node's parts are all below this place.
pub open spec fn parts_below(node: Node, bound: int) -> bool {
    match node {
        Node::Op { args, .. } | Node::Call { args, .. } => ids_below(args@, bound),
        Node::Is { of, .. } | Node::Purified { of } | Node::Witness { of, .. } => 0 <= of.at() < bound,
        Node::Quantified { vars, body, .. } => ids_below(vars@, bound) && 0 <= body.at() < bound,
        _ => true,
    }
}

/// Every one of these trees is a variable.
pub open spec fn all_vars(ts: Seq<Tm>) -> bool {
    forall|i: int| 0 <= i < ts.len() ==> #[trigger] ts[i] is Var
}

/// A quantifier's parts are variables.
pub open spec fn binds_vars(trees: Seq<Tm>, node: Node) -> bool {
    match node {
        Node::Quantified { vars, .. } => all_vars(trees_at(trees, vars@)),
        _ => true,
    }
}

/// Strictly increasing, so a search finds what it holds and it holds each once.
pub open spec fn sorted_ids(ids: Seq<TermId>) -> bool {
    forall|i: int, j: int| 0 <= i < j < ids.len() ==> #[trigger] ids[i].at() < #[trigger] ids[j].at()
}

/// One of these ids is this variable.
pub open spec fn names_var(trees: Seq<Tm>, ids: Seq<TermId>, x: V) -> bool {
    exists|k: int| 0 <= k < ids.len() && trees[#[trigger] ids[k].at()] == Tm::Var(x)
}

/// These ids are the variables free in this tree, in order.
pub open spec fn frees_match(trees: Seq<Tm>, free: Seq<TermId>, t: Tm, bound: int) -> bool {
    &&& sorted_ids(free)
    &&& ids_below(free, bound)
    &&& forall|k: int| 0 <= k < free.len() ==> #[trigger] trees[free[k].at()] is Var
    &&& forall|x: V| #[trigger] has_free(x, t) == names_var(trees, free, x)
}

/// BTreeMap's lookups say what they do only of a key whose order is lawful, and they tell keys apart by
/// what a proof can tell apart. A list of terms' order is rustc's derived one, which reads its items, so two
/// lists with the same items are one key. Lists of sorts, terms and names are no more than their items. An
/// arena finds its nodes by `Index`, which rests on no order.
pub open spec fn keys_are_lawful() -> bool {
    &&& vstd::std_specs::btree::key_obeys_cmp_spec::<Vec<TermId>>()
    &&& forall|a: Vec<TermId>, b: Vec<TermId>| #[trigger] same_ids(a, b) ==> a == b
}

/// Two lists of ids with the same items.
pub open spec fn same_ids(a: Vec<TermId>, b: Vec<TermId>) -> bool {
    a@ == b@
}

impl Node {
    /// What this node reads as, with a list's items in place of the list.
    pub open spec fn same_as(self, other: Node) -> bool {
        match (self, other) {
            (Node::Op { op: o, args: a }, Node::Op { op: p, args: b }) => o == p && same_ids(a, b),
            (Node::Call { symbol: o, args: a }, Node::Call { symbol: p, args: b }) => o == p && same_ids(a, b),
            (Node::Quantified { quantifier: o, vars: a, body: x }, Node::Quantified { quantifier: p, vars: b, body: y }) =>
                o == p && same_ids(a, b) && x == y,
            _ => self == other,
        }
    }
}

@*/

/*@ } @*/

/*@ data { @*/

struct Entry {
    node: Node,
    sort: SortId,
    /// The term's free variables, sorted, so that asking costs nothing.
    free: Vec<TermId>,
    /// How many nodes it has written out in full, which is what a walk over it costs.
    nodes: u64,
}

/// Where each node of an arena is: a table of slots, each empty, as 0, or holding an id and one more.
struct Index {
    slots: Vec<usize>,
    /// What each id's node hashes to, by id.
    prints: Vec<usize>,
    /*@ far: Ghost<Seq<nat>>, @*/
}

/// One arena of terms, with the declarations they are built from.
pub struct Terms {
    entries: Vec<Entry>,
    ids: Index,
    sorts: Vec<SortNode>,
    sort_ids: BTreeMap<SortNode, SortId>,
    names: Vec<String>,
    name_ids: BTreeMap<String, NameId>,
    symbols: BTreeMap<NameId, Symbol>,
    constructors: BTreeMap<SortId, Vec<NameId>>,
    limits: WalkLimits,
    /*@ trees: Ghost<Seq<Tm>>, @*/
}

/*@ } @*/

/*@ verus! { @*/

// ---- where each node is ----
//
// An arena finds a node it already holds by hashing it, so asking costs a few reads and not a walk down a tree of
// nodes, which compared a list at every step. Nothing here is trusted: what a node hashes to is a spec function, the
// table's code is proved to find every node it was given, and a node it doesn't find is no node it holds.

/// Whether two quantifiers are one.
fn same_quantifier(a: Quantifier, b: Quantifier) -> bool /*@ named same @*/
/*@ ensures same == (a == b), @*/ {
    match (a, b) {
        (Quantifier::Forall, Quantifier::Forall) | (Quantifier::Exists, Quantifier::Exists) => true,
        (Quantifier::Forall, Quantifier::Exists) | (Quantifier::Exists, Quantifier::Forall) => false,
    }
}

/// Whether two nodes say one thing.
fn same_node(a: &Node, b: &Node) -> bool /*@ named same @*/
/*@ ensures same == a.same_as(*b), @*/ {
    match (a, b) {
        (Node::Bool(x), Node::Bool(y)) => *x == *y,
        (Node::Int(x), Node::Int(y)) => *x == *y,
        (Node::Var { name: x, sort: s }, Node::Var { name: y, sort: t }) => *x == *y && *s == *t,
        (Node::Op { op: o, args: x }, Node::Op { op: p, args: y }) => *o == *p && same_list(x.as_slice(), y.as_slice()),
        (Node::Call { symbol: o, args: x }, Node::Call { symbol: p, args: y }) => {
            *o == *p && same_list(x.as_slice(), y.as_slice())
        }
        (Node::Is { constructor: o, of: x }, Node::Is { constructor: p, of: y }) => *o == *p && *x == *y,
        (
            Node::Quantified {
                quantifier: o,
                vars: x,
                body: b,
            },
            Node::Quantified {
                quantifier: p,
                vars: y,
                body: c,
            },
        ) => same_quantifier(*o, *p) && *b == *c && same_list(x.as_slice(), y.as_slice()),
        (Node::Purified { of: x }, Node::Purified { of: y }) => *x == *y,
        (Node::Witness { of: x, index: i }, Node::Witness { of: y, index: j }) => *x == *y && *i == *j,
        _ => false,
    }
}

/*@
/// One word mixed into a hash.
spec fn mix(h: usize, w: usize) -> usize {
    (h ^ w).wrapping_mul(0x9E37_79B9)
}

/// These ids mixed in, in order.
spec fn mixed_ids(h: usize, ids: Seq<TermId>) -> usize
    decreases ids.len(),
{
    if ids.len() == 0 {
        h
    } else {
        mixed_ids(mix(h, ids[0].0), ids.drop_first())
    }
}

/// A number's word, where it has one.
spec fn int_word(value: i128) -> usize {
    if 0 <= value <= usize::MAX { value as usize } else { 0 }
}

/// What a node hashes to. Nodes that read alike hash alike, as a list here is its items.
spec fn print_of(node: Node) -> usize {
    match node {
        Node::Bool(b) => if b { 1 } else { 0 },
        Node::Int(value) => int_word(value),
        Node::Var { name, sort } => mix(name.0, sort.0),
        Node::Op { args, .. } => mixed_ids(0, args@),
        Node::Call { symbol, args } => mixed_ids(symbol.0, args@),
        Node::Is { constructor, of } => mix(constructor.0, of.0),
        Node::Quantified { vars, body, .. } => mixed_ids(body.0, vars@),
        Node::Purified { of } => mix(1, of.0),
        Node::Witness { of, index } => mix(of.0, index),
    }
}
@*/

fn mixed(h: usize, w: usize) -> usize /*@ named r @*/
/*@ ensures r == mix(h, w), @*/ {
    (h ^ w).wrapping_mul(0x9E37_79B9)
}

fn mix_ids(start: usize, ids: &[TermId]) -> usize /*@ named r @*/
/*@ ensures r == mixed_ids(start, ids@), @*/ {
    let mut h = start;
    let mut at: usize = 0;
    /*@ proof { assert(ids@.skip(0) =~= ids@); } @*/
    while at < ids.len()
    /*@
        invariant
            at <= ids@.len(),
            mixed_ids(start, ids@) == mixed_ids(h, ids@.skip(at as int)),
        decreases ids@.len() - at,
    @*/
    {
        let id = id_at(ids, at);
        /*@
        proof {
            let rest = ids@.skip(at as int);
            assert(rest[0] == id);
            assert(rest.drop_first() =~= ids@.skip(at as int + 1));
        }
        @*/
        h = mixed(h, id.0);
        at = at.saturating_add(1);
    }
    /*@ proof { assert(ids@.skip(at as int) =~= Seq::<TermId>::empty()); } @*/
    h
}

/// What this node hashes to.
fn printed(node: &Node) -> usize /*@ named r @*/
/*@ ensures r == print_of(*node), @*/ {
    match node {
        Node::Bool(b) => {
            if *b {
                1
            } else {
                0
            }
        }
        Node::Int(value) => usize::try_from(*value).ok().unwrap_or(0),
        Node::Var { name, sort } => mixed(name.0, sort.0),
        Node::Op { args, .. } => mix_ids(0, args.as_slice()),
        Node::Call { symbol, args } => mix_ids(symbol.0, args.as_slice()),
        Node::Is { constructor, of } => mixed(constructor.0, of.0),
        Node::Quantified { vars, body, .. } => mix_ids(body.0, vars.as_slice()),
        Node::Purified { of } => mixed(1, of.0),
        Node::Witness { of, index } => mixed(of.0, *index),
    }
}

/*@
/// The slot after this one, round from the last to the first.
spec fn slot_after(i: int, len: int) -> int {
    if i + 1 >= len { 0 } else { i + 1 }
}

/// The `k`th slot a search reads, from the one it starts at.
spec fn slot_probed(start: int, k: nat, len: int) -> int
    decreases k,
{
    if k == 0 { start } else { slot_after(slot_probed(start, (k - 1) as nat, len), len) }
}

/// The slot a search for this print starts at.
spec fn slot_home(print: usize, len: int) -> int {
    print as int % len
}

/// How many slots hold an id.
spec fn slots_filled(slots: Seq<usize>) -> nat
    decreases slots.len(),
{
    if slots.len() == 0 {
        0
    } else {
        slots_filled(slots.drop_last()) + if slots.last() != 0 { 1nat } else { 0nat }
    }
}

proof fn lemma_filled_at_most(slots: Seq<usize>)
    ensures
        slots_filled(slots) <= slots.len(),
    decreases slots.len(),
{
    if slots.len() > 0 {
        lemma_filled_at_most(slots.drop_last());
    }
}

proof fn lemma_filling_a_slot(slots: Seq<usize>, p: int, v: usize)
    requires
        0 <= p < slots.len(),
        slots[p] == 0,
        v != 0,
    ensures
        slots_filled(slots.update(p, v)) == slots_filled(slots) + 1,
    decreases slots.len(),
{
    let after = slots.update(p, v);
    if p == slots.len() - 1 {
        assert(after.drop_last() =~= slots.drop_last());
    } else {
        assert(after.drop_last() =~= slots.drop_last().update(p, v));
        lemma_filling_a_slot(slots.drop_last(), p, v);
    }
}

proof fn lemma_an_empty_slot(slots: Seq<usize>) -> (p: int)
    requires
        slots_filled(slots) < slots.len(),
    ensures
        0 <= p < slots.len(),
        slots[p] == 0,
    decreases slots.len(),
{
    if slots.last() == 0 {
        slots.len() - 1
    } else {
        lemma_filled_at_most(slots.drop_last());
        lemma_an_empty_slot(slots.drop_last())
    }
}

proof fn lemma_no_slot_filled(len: nat)
    ensures
        slots_filled(Seq::new(len, |i: int| 0usize)) == 0,
    decreases len,
{
    if len > 0 {
        assert(Seq::new(len, |i: int| 0usize).drop_last() =~= Seq::new((len - 1) as nat, |i: int| 0usize));
        lemma_no_slot_filled((len - 1) as nat);
    }
}

/// A search reads slot after slot, round from the last to the first.
proof fn lemma_probed_is_mod(start: int, k: nat, len: int)
    requires
        0 <= start < len,
    ensures
        slot_probed(start, k, len) == (start + k) % len,
        0 <= slot_probed(start, k, len) < len,
    decreases k,
{
    if k == 0 {
        vstd::arithmetic::div_mod::lemma_fundamental_div_mod_converse(start, len, 0, start);
    } else {
        let k1 = (k - 1) as nat;
        lemma_probed_is_mod(start, k1, len);
        let i = slot_probed(start, k1, len);
        let q = (start + k1) / len;
        vstd::arithmetic::div_mod::lemma_fundamental_div_mod(start + k1, len);
        assert(start + k1 == q * len + i);
        if i + 1 >= len {
            assert(start + k == (q + 1) * len + 0) by (nonlinear_arith)
                requires start + k1 == q * len + i, i + 1 == len, k == k1 + 1;
            vstd::arithmetic::div_mod::lemma_fundamental_div_mod_converse(start + k, len, q + 1, 0);
        } else {
            assert(start + k == q * len + (i + 1)) by (nonlinear_arith)
                requires start + k1 == q * len + i, k == k1 + 1;
            vstd::arithmetic::div_mod::lemma_fundamental_div_mod_converse(start + k, len, q, i + 1);
        }
    }
}

/// A search that reads `len` slots has read every one.
proof fn lemma_probed_reaches(start: int, p: int, len: int) -> (k: nat)
    requires
        0 <= start < len,
        0 <= p < len,
    ensures
        k < len,
        slot_probed(start, k, len) == p,
{
    let k: nat = if p >= start { (p - start) as nat } else { (p + len - start) as nat };
    lemma_probed_is_mod(start, k, len);
    if p >= start {
        vstd::arithmetic::div_mod::lemma_fundamental_div_mod_converse(start + k, len, 0, p);
    } else {
        vstd::arithmetic::div_mod::lemma_fundamental_div_mod_converse(start + k, len, 1, p);
    }
    k
}
@*/

impl Index {
    /*@
    /// The first `count` ids are each where a search for its print finds it, past slots that hold one.
    pub closed spec fn placed(&self, count: int) -> bool {
        let len = self.slots@.len() as int;
        &&& len > 0
        &&& self.far@.len() == count
        &&& 0 <= count <= self.prints@.len()
        &&& forall|p: int| 0 <= p < len ==> #[trigger] self.slots@[p] <= count
        &&& forall|at: int| 0 <= at < count ==> {
            &&& #[trigger] self.far@[at] < len
            &&& self.slots@[slot_probed(slot_home(self.prints@[at], len), self.far@[at], len)] == at + 1
            &&& forall|j: nat| j < self.far@[at]
                ==> self.slots@[#[trigger] slot_probed(slot_home(self.prints@[at], len), j, len)] != 0
        }
        &&& slots_filled(self.slots@) == count
    }

    /// It holds where each of these entries' nodes is.
    pub closed spec fn right(&self, entries: Seq<Entry>) -> bool {
        &&& self.placed(entries.len() as int)
        &&& self.prints@.len() == entries.len()
        &&& forall|at: int| 0 <= at < entries.len() ==> #[trigger] self.prints@[at] == print_of(entries[at].node)
    }
    @*/

    fn zeros(len: usize) -> Vec<usize> /*@ named slots @*/
    /*@ ensures slots@ == Seq::new(len as nat, |i: int| 0usize), @*/ {
        let mut slots = Vec::new();
        while slots.len() < len
        /*@
            invariant
                slots@.len() <= len,
                forall|i: int| 0 <= i < slots@.len() ==> #[trigger] slots@[i] == 0,
            decreases len - slots@.len(),
        @*/
        {
            slots.push(0);
        }
        /*@ proof { assert(slots@ =~= Seq::new(len as nat, |i: int| 0usize)); } @*/
        slots
    }

    /// An index of no entry.
    fn empty() -> Self /*@ named index @*/
    /*@ ensures index.right(Seq::<Entry>::empty()), @*/ {
        let slots = Index::zeros(1);
        /*@ proof { lemma_no_slot_filled(1); } @*/
        Index {
            slots,
            prints: Vec::new(),
            /*@ far: Ghost(Seq::empty()), @*/
        }
    }

    /// Where a search for this print starts.
    fn start(&self, print: usize) -> usize /*@ named i @*/
    /*@
        requires
            self.slots@.len() > 0,
        ensures
            i as int == slot_home(print, self.slots@.len() as int),
            i < self.slots@.len(),
    @*/ {
        print.checked_rem(self.slots.len()).unwrap_or(0)
    }

    fn after(&self, i: usize) -> usize /*@ named next @*/
    /*@
        requires
            i < self.slots@.len(),
        ensures
            next as int == slot_after(i as int, self.slots@.len() as int),
            next < self.slots@.len(),
    @*/ {
        let next = i.saturating_add(1);
        if next >= self.slots.len() { 0 } else { next }
    }

    /// What this slot holds.
    fn slot(&self, i: usize) -> usize /*@ named held @*/
    /*@
        requires
            i < self.slots@.len(),
        ensures
            held == self.slots@[i as int],
    @*/ {
        match self.slots.get(i) {
            Some(held) => *held,
            None => 0,
        }
    }

    /// The id of an entry whose node is this one, if one is.
    fn find(&self, print: usize, node: &Node, entries: &[Entry]) -> Option<usize> /*@ named found @*/
    /*@
        requires
            self.right(entries@),
            print == print_of(*node),
            keys_are_lawful(),
        ensures
            match found {
                Some(at) => at < entries@.len() && entries@[at as int].node == *node,
                None => forall|at: int| 0 <= at < entries@.len() ==> #[trigger] entries@[at].node != *node,
            },
    @*/ {
        let len = self.slots.len();
        /*@ let ghost start = slot_home(print, len as int); @*/
        let mut i = self.start(print);
        let mut k: usize = 0;
        while k < len
        /*@
            invariant
                self.right(entries@),
                keys_are_lawful(),
                len == self.slots@.len(),
                print == print_of(*node),
                k <= len,
                i < len,
                i as int == slot_probed(start, k as nat, len as int),
                start == slot_home(print, len as int),
                forall|j: nat| j < k ==> {
                    let s = #[trigger] self.slots@[slot_probed(start, j, len as int)];
                    s != 0 && entries@[s - 1].node != *node
                },
            decreases len - k,
        @*/
        {
            let s = self.slot(i);
            if s == 0 {
                /*@
                proof {
                    assert forall|at: int| 0 <= at < entries@.len() implies #[trigger] entries@[at].node != *node by {
                        if entries@[at].node == *node {
                            let d = self.far@[at];
                            assert(self.prints@[at] == print);
                            if d < k {
                                assert(self.slots@[slot_probed(start, d, len as int)] == at + 1);
                            } else if d > k {
                                assert(self.slots@[slot_probed(start, k as nat, len as int)] != 0);
                            }
                        }
                    }
                }
                @*/
                return None;
            }
            let at = s.wrapping_sub(1);
            let alike = match (self.prints.get(at), entries.get(at)) {
                (Some(held), Some(entry)) => *held == print && same_node(&entry.node, node),
                _ => false,
            };
            if alike {
                /*@ proof { lemma_same_is_equal(entries@[at as int].node, *node); } @*/
                return Some(at);
            }
            /*@
            proof {
                assert(s <= entries@.len());
                if entries@[at as int].node == *node {
                    assert(self.prints@[at as int] == print);
                    assert(entries@[at as int].node.same_as(*node));
                }
            }
            @*/
            i = self.after(i);
            k = k.saturating_add(1);
        }
        /*@
        proof {
            assert forall|at: int| 0 <= at < entries@.len() implies #[trigger] entries@[at].node != *node by {
                if entries@[at].node == *node {
                    let d = self.far@[at];
                    assert(self.prints@[at] == print);
                    assert(self.slots@[slot_probed(start, d, len as int)] == at + 1);
                }
            }
        }
        @*/
        None
    }

    /// Puts id `at` in the first empty slot a search for its print reads.
    fn place(&mut self, at: usize)
    /*@
        requires
            old(self).placed(at as int),
            at < old(self).prints@.len(),
            at < old(self).slots@.len(),
        ensures
            final(self).placed(at as int + 1),
            final(self).prints@ == old(self).prints@,
            final(self).slots@.len() == old(self).slots@.len(),
    @*/
    {
        let len = self.slots.len();
        let print = match self.prints.get(at) {
            Some(print) => *print,
            None => 0,
        };
        /*@ let ghost start = slot_home(print, len as int); @*/
        let mut i = self.start(print);
        let mut k: usize = 0;
        /*@ proof { lemma_probed_is_mod(start, 0, len as int); } @*/
        while k < len && self.slot(i) != 0
        /*@
            invariant
                self.placed(at as int),
                at < self.prints@.len(),
                at < self.slots@.len(),
                len == self.slots@.len(),
                print == self.prints@[at as int],
                start == slot_home(print, len as int),
                0 <= start < len,
                k < len,
                i < len,
                i as int == slot_probed(start, k as nat, len as int),
                forall|j: nat| j < k ==> self.slots@[#[trigger] slot_probed(start, j, len as int)] != 0,
            decreases len - k,
        @*/
        {
            /*@
            proof {
                assert(self.slots@[i as int] != 0);
                if k + 1 >= len {
                    let p = lemma_an_empty_slot(self.slots@);
                    let r = lemma_probed_reaches(start, p, len as int);
                    if r < k {
                        assert(self.slots@[slot_probed(start, r, len as int)] != 0);
                    }
                    assert(false);
                }
            }
            @*/
            i = self.after(i);
            k = k.saturating_add(1);
        }
        /*@ let ghost before = self.slots@; @*/
        /*@ proof { lemma_filling_a_slot(before, i as int, (at + 1) as usize); } @*/
        if let Some(slot) = self.slots.get_mut(i) {
            *slot = at.saturating_add(1);
        }
        /*@
        proof {
            self.far = Ghost(self.far@.push(k as nat));
            let slots = self.slots@;
            assert(slots == before.update(i as int, (at + 1) as usize));
            assert forall|b: int| 0 <= b < at + 1 implies {
                &&& #[trigger] self.far@[b] < len
                &&& slots[slot_probed(slot_home(self.prints@[b], len as int), self.far@[b], len as int)] == b + 1
                &&& forall|j: nat| j < self.far@[b]
                    ==> slots[#[trigger] slot_probed(slot_home(self.prints@[b], len as int), j, len as int)] != 0
            } by {
                if b < at {
                    let pb = slot_probed(slot_home(self.prints@[b], len as int), self.far@[b], len as int);
                    assert(before[pb] == b + 1);
                    assert forall|j: nat| j < self.far@[b]
                        implies slots[#[trigger] slot_probed(slot_home(self.prints@[b], len as int), j, len as int)] != 0 by {
                        assert(before[slot_probed(slot_home(self.prints@[b], len as int), j, len as int)] != 0);
                    }
                }
            }
        }
        @*/
    }

    /// Places the first `count` ids again, over `len` slots.
    fn regrow(&mut self, len: usize, count: usize)
    /*@
        requires
            len > count,
            count <= old(self).prints@.len(),
        ensures
            final(self).placed(count as int),
            final(self).prints@ == old(self).prints@,
            final(self).slots@.len() == len,
    @*/
    {
        self.slots = Index::zeros(len);
        /*@
        proof {
            lemma_no_slot_filled(len as nat);
            self.far = Ghost(Seq::empty());
        }
        @*/
        let mut at: usize = 0;
        while at < count
        /*@
            invariant
                self.placed(at as int),
                self.prints@ == old(self).prints@,
                count <= self.prints@.len(),
                self.slots@.len() == len,
                len > count,
                at <= count,
            decreases count - at,
        @*/
        {
            self.place(at);
            at = at.saturating_add(1);
        }
    }

    /// Indexes the entry last pushed. Past half full, the table doubles, so a search reads few slots.
    fn add(&mut self, print: usize /*@ , Ghost(entries): Ghost<Seq<Entry>> @*/)
    /*@
        requires
            old(self).right(entries.drop_last()),
            entries.len() > 0,
            print == print_of(entries.last().node),
        ensures
            final(self).right(entries),
    @*/
    {
        let count = self.prints.len();
        self.prints.push(print);
        let total = self.prints.len();
        let len = self.slots.len();
        /*@
        proof {
            assert(total == count + 1);
            lemma_filled_at_most(self.slots@);
        }
        @*/
        if total.saturating_mul(2) > len {
            self.regrow(len.saturating_mul(2), count);
        }
        self.place(count);
        /*@
        proof {
            assert forall|at: int| 0 <= at < entries.len() implies #[trigger] self.prints@[at] == print_of(entries[at].node) by {
                if at < count {
                    assert(entries.drop_last()[at] == entries[at]);
                }
            }
        }
        @*/
    }
}

/// What a walk over terms may go to. An arena holds them so that what a proof reads can name them.
#[derive(Clone, Copy, Debug)]
struct WalkLimits {
    recursion: Limit<Levels>,
    nodes: Limit<Count>,
    monomials: Limit<Count>,
}

/*@
/// What an arena declares, as one value.
pub ghost struct Declarations {
    pub names: Seq<String>,
    pub name_ids: Map<String, NameId>,
    pub sorts: Seq<SortNode>,
    pub sort_ids: Map<SortNode, SortId>,
    pub symbols: Map<NameId, Symbol>,
    pub constructors: Map<SortId, Vec<NameId>>,
}

/// One id for one tree.
pub open spec fn injective(trees: Seq<Tm>) -> bool {
    forall|i: int, j: int| 0 <= i < trees.len() && 0 <= j < trees.len() && #[trigger] trees[i] == #[trigger] trees[j]
        ==> i == j
}

proof fn lemma_trees_tell_ids_apart(trees: Seq<Tm>, x: Seq<TermId>, y: Seq<TermId>)
    requires
        injective(trees),
        ids_below(x, trees.len() as int),
        ids_below(y, trees.len() as int),
        trees_at(trees, x) == trees_at(trees, y),
    ensures
        x == y,
{
    assert(x.len() == trees_at(trees, x).len());
    assert(y.len() == trees_at(trees, y).len());
    assert forall|i: int| 0 <= i < x.len() implies x[i] == y[i] by {
        assert(trees_at(trees, x)[i] == trees[x[i].at()]);
        assert(trees_at(trees, y)[i] == trees[y[i].at()]);
        assert(0 <= x[i].at() < trees.len());
        assert(0 <= y[i].at() < trees.len());
    }
    assert(x =~= y);
}

/// The trees two nodes stand for are one, when no two ids stand for one tree, only if the nodes read alike.
proof fn lemma_lifted_tells_nodes_apart(trees: Seq<Tm>, a: Node, b: Node)
    requires
        injective(trees),
        parts_below(a, trees.len() as int),
        parts_below(b, trees.len() as int),
        binds_vars(trees, a),
        binds_vars(trees, b),
        lifted(trees, a) == lifted(trees, b),
    ensures
        a.same_as(b),
{
    match (a, b) {
        (Node::Op { op: o, args: x }, Node::Op { op: p, args: y }) => {
            lemma_trees_tell_ids_apart(trees, x@, y@);
        }
        (Node::Call { symbol: o, args: x }, Node::Call { symbol: p, args: y }) => {
            lemma_trees_tell_ids_apart(trees, x@, y@);
        }
        (Node::Quantified { quantifier: o, vars: x, body: c }, Node::Quantified { quantifier: p, vars: y, body: d }) => {
            let vx = trees_at(trees, x@);
            let vy = trees_at(trees, y@);
            assert(vx.len() == vy.len()) by {
                assert(vars_of(vx).len() == vars_of(vy).len());
            }
            assert forall|i: int| 0 <= i < vx.len() implies vx[i] == vy[i] by {
                assert(vars_of(vx)[i] == vars_of(vy)[i]);
                assert(vars_of(vx)[i] == vx[i]->Var_0);
                assert(vars_of(vy)[i] == vy[i]->Var_0);
                assert(vx[i] is Var);
                assert(vy[i] is Var);
            }
            assert(vx =~= vy);
            lemma_trees_tell_ids_apart(trees, x@, y@);
        }
        (Node::Is { constructor: c1, of: o1 }, Node::Is { constructor: c2, of: o2 }) => {
            assert(seq![trees[o1.at()]][0] == seq![trees[o2.at()]][0]);
        }
        (Node::Purified { of: o1 }, Node::Purified { of: o2 }) => {
            assert(seq![trees[o1.at()]][0] == seq![trees[o2.at()]][0]);
        }
        _ => {}
    }
}

/// What holds of one entry of an arena, at its place.
spec fn entry_right(trees: Seq<Tm>, sig: Sig, entry: Entry, at: int) -> bool {
    &&& parts_below(entry.node, at)
    &&& binds_vars(trees, entry.node)
    &&& lifted(trees, entry.node) == trees[at]
    &&& sort_of(sig, trees[at]) == Some(entry.sort)
    &&& frees_match(trees, entry.free@, trees[at], at + 1)
}

/// Each array in the table is keyed by a key, and each selector reads a declared sort, as Lean's `sortOf` asks.
spec fn sig_right(sig: Sig) -> bool {
    &&& sig.sorts.len() >= 2
    &&& sig.sorts[0] == SortNode::Bool
    &&& sig.sorts[1] == SortNode::Int
    &&& forall|s: int| 0 <= s < sig.sorts.len() ==> match #[trigger] sig.sorts[s] {
        SortNode::Array { index, .. } => is_key(sig, index),
        _ => true,
    }
    &&& forall|name: NameId| #[trigger] sig.symbols.contains_key(name) ==> match sig.symbols[name] {
        Symbol::Selector { field, .. } => declared(sig, field),
        _ => true,
    }
    &&& forall|d: SortId| #[trigger] sig.constructors.contains_key(d) ==> sort_node_of(sig, d) matches Some(SortNode::Datatype(_))
}

impl Terms {
    /// What this arena's id stands for.
    pub closed spec fn tm(&self, id: TermId) -> Tm {
        self.trees@[id.at()]
    }

    /// What this id's node is.
    pub closed spec fn node_at(&self, id: TermId) -> Node {
        self.entries@[id.at()].node
    }

    /// This id names a term of this arena.
    pub closed spec fn holds(&self, id: TermId) -> bool {
        0 <= id.at() < self.trees@.len()
    }

    /// What this arena declares.
    pub closed spec fn sig(&self) -> Sig {
        Sig { sorts: self.sorts@, symbols: self.symbols@, constructors: self.constructors@ }
    }

    /// The trees these ids stand for.
    pub open spec fn tms(&self, ids: Seq<TermId>) -> Seq<Tm> {
        ids.map_values(|id: TermId| self.tm(id))
    }

    /// All of these are this arena's.
    pub open spec fn all_held(&self, ids: Seq<TermId>) -> bool {
        forall|i: int| 0 <= i < ids.len() ==> self.holds(#[trigger] ids[i])
    }

    /// What this arena says of a node's tree.
    pub open spec fn lift(&self, node: Node) -> Tm {
        match node {
            Node::Bool(b) => Tm::Bool(b),
            Node::Int(n) => Tm::Int(n as int),
            Node::Var { name, sort } => Tm::Var(V { name, sort }),
            Node::Op { op, args } => Tm::App(Head::Op(op), self.tms(args@)),
            Node::Call { symbol, args } => Tm::App(Head::Symbol(symbol), self.tms(args@)),
            Node::Is { constructor, of } => Tm::App(Head::Is(constructor), seq![self.tm(of)]),
            Node::Quantified { quantifier, vars, body } =>
                Tm::Quant(quantifier, vars_of(self.tms(vars@)), Box::new(self.tm(body))),
            Node::Purified { of } => Tm::App(Head::Purify, seq![self.tm(of)]),
            Node::Witness { of, index } => Tm::Witness(Box::new(self.tm(of)), index as nat),
        }
    }

    /// A node's parts are this arena's.
    pub open spec fn parts_held(&self, node: Node) -> bool {
        match node {
            Node::Op { args, .. } | Node::Call { args, .. } => self.all_held(args@),
            Node::Is { of, .. } | Node::Purified { of } | Node::Witness { of, .. } => self.holds(of),
            Node::Quantified { vars, body, .. } => self.all_held(vars@) && self.holds(body) && all_vars(self.tms(vars@)),
            _ => true,
        }
    }

    /// What every term of this arena is, and how its parts relate. Everything here keeps it.
    pub closed spec fn well(&self) -> bool {
        &&& keys_are_lawful()
        &&& self.trees@.len() == self.entries@.len()
        &&& self.entries@.len() >= 2
        &&& self.entries@[0].node == Node::Bool(true)
        &&& self.entries@[1].node == Node::Bool(false)
        &&& sig_right(self.sig())
        &&& injective(self.trees@)
        &&& forall|at: int| 0 <= at < self.entries@.len()
            ==> entry_right(self.trees@, self.sig(), #[trigger] self.entries@[at], at)
        &&& self.ids.right(self.entries@)
    }

    /// Everything this arena held, the one after it holds as it was, under the same declarations.
    pub open spec fn keeps(&self, after: &Terms) -> bool {
        &&& after.sig() == self.sig()
        &&& after.declarations() == self.declarations()
        &&& forall|id: TermId| self.holds(id) ==> #[trigger] after.holds(id)
        &&& forall|id: TermId| self.holds(id) ==> #[trigger] after.tm(id) == self.tm(id)
    }

    /// The trees this arena's ids stand for are what `lifted` reads.
    proof fn lemma_tms_are_trees_at(&self, ids: Seq<TermId>)
        ensures
            self.tms(ids) == trees_at(self.trees@, ids),
    {
        assert(self.tms(ids) =~= trees_at(self.trees@, ids));
    }

    proof fn lemma_lift_is_lifted(&self, node: Node)
        ensures
            self.lift(node) == lifted(self.trees@, node),
    {
        match node {
            Node::Op { args, .. } | Node::Call { args, .. } => {
                self.lemma_tms_are_trees_at(args@);
            }
            Node::Quantified { vars, .. } => {
                self.lemma_tms_are_trees_at(vars@);
            }
            _ => {}
        }
    }

    /// In a well arena, a node's parts are held and its tree is what its parts make.
    pub proof fn lemma_one_tree_one_id(&self, a: TermId, b: TermId)
        requires
            self.well(),
            self.holds(a),
            self.holds(b),
            self.tm(a) == self.tm(b),
        ensures
            a == b,
    {
    }

    /// What a well arena rests on holds.
    pub proof fn lemma_keys_lawful(&self)
        requires
            self.well(),
        ensures
            keys_are_lawful(),
    {
    }

    /// Two held ids with one tree are one id, so asking of ids is asking of trees.
    pub proof fn lemma_trees_tell_ids(&self)
        requires
            self.well(),
        ensures
            forall|a: TermId, b: TermId| self.holds(a) && self.holds(b) && #[trigger] self.tm(a) == #[trigger] self.tm(b) ==> a == b,
    {
    }

    /// What this arena held, the one it grew to says the same trees of.
    pub proof fn lemma_tms_kept(&self, after: &Terms, ids: Seq<TermId>)
        requires
            self.keeps(after),
            self.all_held(ids),
        ensures
            after.tms(ids) == self.tms(ids),
            after.all_held(ids),
    {
        assert(after.tms(ids) =~= self.tms(ids)) by {
            assert forall|i: int| 0 <= i < ids.len() implies after.tm(ids[i]) == self.tm(ids[i]) by {
                assert(self.holds(ids[i]));
            }
        }
        assert forall|i: int| 0 <= i < ids.len() implies after.holds(#[trigger] ids[i]) by {
            assert(self.holds(ids[i]));
        }
    }

    /// A variable has its own sort.
    pub proof fn lemma_var_is_sorted(&self, var: TermId)
        requires
            self.well(),
            self.holds(var),
            self.tm(var) is Var,
        ensures
            sort_of(self.sig(), self.tm(var)) == Some(self.tm(var)->Var_0.sort),
    {
        self.lemma_held_sorted(var);
    }

    /// A sort with constructors is a datatype.
    pub proof fn lemma_constructors_of_a_datatype(&self, sort: SortId)
        requires
            self.well(),
            self.sig().constructors.contains_key(sort),
        ensures
            sort_node_of(self.sig(), sort) matches Some(SortNode::Datatype(_)),
    {
    }

    /// A tester with a sort tests a constructor of the sort of what it reads.
    pub proof fn lemma_tester_sorted(&self, constructor: NameId, of: TermId)
        requires
            self.well(),
            self.holds(of),
            sort_of(self.sig(), Tm::App(Head::Is(constructor), seq![self.tm(of)])) is Some,
        ensures
            self.sig().symbols.contains_key(constructor),
            self.sig().symbols[constructor] matches Symbol::Constructor { datatype, .. }
                ==> sort_of(self.sig(), self.tm(of)) == Some(datatype),
    {
        let ts = seq![self.tm(of)];
        lemma_parts_sorted(self.sig(), Head::Is(constructor), ts);
        assert(ts[0] == self.tm(of));
    }

    /// A constructor over arguments with a sort has as many as it has fields.
    pub proof fn lemma_constructor_call_fits(&self, constructor: NameId, args: Seq<Tm>)
        requires
            self.well(),
            self.sig().symbols.contains_key(constructor),
            self.sig().symbols[constructor] is Constructor,
            sort_of(self.sig(), Tm::App(Head::Symbol(constructor), args)) is Some,
        ensures
            args.len() == self.sig().symbols[constructor]->fields@.len(),
    {
        lemma_parts_sorted(self.sig(), Head::Symbol(constructor), args);
    }

    /// A held term has a sort.
    pub proof fn lemma_held_sorted(&self, id: TermId)
        requires
            self.well(),
            self.holds(id),
        ensures
            sort_of(self.sig(), self.tm(id)) is Some,
    {
        assert(entry_right(self.trees@, self.sig(), self.entries@[id.at()], id.at()));
    }

    /// `true` and `false` are what they say.
    pub proof fn lemma_truths(&self)
        requires
            self.well(),
        ensures
            self.holds(TRUE),
            self.holds(FALSE),
            self.tm(TRUE) == Tm::Bool(true),
            self.tm(FALSE) == Tm::Bool(false),
            forall|id: TermId| self.holds(id) && #[trigger] self.tm(id) == Tm::Bool(false) ==> id == FALSE && id.means_false(),
            forall|id: TermId| #[trigger] id.means_false() ==> id == FALSE,
            forall|id: TermId| self.holds(id) && #[trigger] self.tm(id) == Tm::Bool(true) ==> id == TRUE,
    {
        assert(entry_right(self.trees@, self.sig(), self.entries@[0], 0));
        assert(entry_right(self.trees@, self.sig(), self.entries@[1], 1));
    }
}

// What growing by one keeps.
proof fn lemma_lifted_grows(trees: Seq<Tm>, more: Seq<Tm>, node: Node, bound: int)
    requires
        parts_below(node, bound),
        bound <= trees.len(),
        trees.len() <= more.len(),
        forall|i: int| 0 <= i < trees.len() ==> more[i] == trees[i],
    ensures
        lifted(more, node) == lifted(trees, node),
        binds_vars(more, node) == binds_vars(trees, node),
{
    match node {
        Node::Op { args, .. } | Node::Call { args, .. } => {
            assert(trees_at(more, args@) =~= trees_at(trees, args@));
        }
        Node::Quantified { vars, .. } => {
            assert(trees_at(more, vars@) =~= trees_at(trees, vars@));
        }
        _ => {}
    }
}

proof fn lemma_frees_grow(trees: Seq<Tm>, more: Seq<Tm>, free: Seq<TermId>, t: Tm, bound: int)
    requires
        frees_match(trees, free, t, bound),
        bound <= trees.len(),
        trees.len() <= more.len(),
        forall|i: int| 0 <= i < trees.len() ==> more[i] == trees[i],
    ensures
        frees_match(more, free, t, bound),
{
    assert forall|x: V| #[trigger] has_free(x, t) == names_var(more, free, x) by {
        if names_var(more, free, x) {
            let k = choose|k: int| 0 <= k < free.len() && more[#[trigger] free[k].at()] == Tm::Var(x);
            assert(trees[free[k].at()] == Tm::Var(x));
            assert(names_var(trees, free, x));
        }
        if names_var(trees, free, x) {
            let k = choose|k: int| 0 <= k < free.len() && trees[#[trigger] free[k].at()] == Tm::Var(x);
            assert(more[free[k].at()] == Tm::Var(x));
            assert(names_var(more, free, x));
        }
    }
    assert forall|k: int| 0 <= k < free.len() implies #[trigger] more[free[k].at()] is Var by {
        assert(trees[free[k].at()] is Var);
    }
}

// What a tree's free variables are, one level at a time.
proof fn lemma_free_list(x: V, ts: Seq<Tm>)
    ensures
        free_vars_list(ts).contains(x) <==> exists|i: int| 0 <= i < ts.len() && #[trigger] has_free(x, ts[i]),
    decreases ts.len(),
{
    if ts.len() > 0 {
        lemma_free_list(x, ts.drop_first());
        let rest = ts.drop_first();
        if free_vars_list(ts).contains(x) {
            let at = choose|k: int| 0 <= k < free_vars_list(ts).len() && free_vars_list(ts)[k] == x;
            if at < free_vars(ts[0]).len() {
                assert(free_vars(ts[0])[at] == x);
                assert(has_free(x, ts[0]));
            } else {
                assert(free_vars_list(rest)[at - free_vars(ts[0]).len()] == x);
                assert(free_vars_list(rest).contains(x));
                let i = choose|i: int| 0 <= i < rest.len() && #[trigger] has_free(x, rest[i]);
                assert(ts[i + 1] == rest[i]);
            }
        }
        if exists|i: int| 0 <= i < ts.len() && #[trigger] has_free(x, ts[i]) {
            let i = choose|i: int| 0 <= i < ts.len() && #[trigger] has_free(x, ts[i]);
            if i == 0 {
                let k = choose|k: int| 0 <= k < free_vars(ts[0]).len() && free_vars(ts[0])[k] == x;
                assert(free_vars_list(ts)[k] == x);
            } else {
                assert(rest[i - 1] == ts[i]);
                assert(has_free(x, rest[i - 1]));
                let k = choose|k: int| 0 <= k < free_vars_list(rest).len() && free_vars_list(rest)[k] == x;
                assert(free_vars_list(ts)[free_vars(ts[0]).len() + k] == x);
            }
        }
    }
}

/// What a variable free in an application is: free in one of its arguments.
pub proof fn lemma_has_free_app(x: V, head: Head, ts: Seq<Tm>)
    ensures
        has_free(x, Tm::App(head, ts)) <==> exists|i: int| 0 <= i < ts.len() && #[trigger] has_free(x, ts[i]),
{
    lemma_free_list(x, ts);
}

/// What a variable free under a quantifier is: free in its body and not one it binds.
pub proof fn lemma_has_free_quant(x: V, q: Quantifier, vs: Seq<V>, body: Tm)
    ensures
        has_free(x, Tm::Quant(q, vs, Box::new(body))) <==> has_free(x, body) && !vs.contains(x),
{
    let pred = |y: V| !vs.contains(y);
    let held = free_vars(body);
    held.filter_lemma(pred);
    assert(free_vars(Tm::Quant(q, vs, Box::new(body))) == held.filter(pred));
    if held.filter(pred).contains(x) {
        let k = choose|k: int| 0 <= k < held.filter(pred).len() && held.filter(pred)[k] == x;
        assert(pred(held.filter(pred)[k]));
        assert(held.contains(x)) by {
            broadcast use vstd::seq_lib::group_filter_ensures;
            assert(held.to_set().contains(x) || true);
            lemma_filter_keeps(held, pred, k);
        }
    }
    if has_free(x, body) && !vs.contains(x) {
        let k = choose|k: int| 0 <= k < held.len() && held[k] == x;
        assert(pred(held[k]));
        assert(held.filter(pred).contains(held[k]));
    }
}

/// What a filter keeps it had.
proof fn lemma_filter_keeps(s: Seq<V>, pred: spec_fn(V) -> bool, k: int)
    requires
        0 <= k < s.filter(pred).len(),
    ensures
        s.contains(s.filter(pred)[k]),
    decreases s.len(),
{
    reveal(Seq::filter);
    if s.len() > 0 {
        let front = s.drop_last();
        let last = s.last();
        if pred(last) {
            assert(s.filter(pred) =~= front.filter(pred).push(last));
            if k < front.filter(pred).len() {
                lemma_filter_keeps(front, pred, k);
                let p = choose|p: int| 0 <= p < front.len() && front[p] == front.filter(pred)[k];
                assert(s[p] == front[p]);
            } else {
                assert(s[s.len() - 1] == s.filter(pred)[k]);
            }
        } else {
            assert(s.filter(pred) =~= front.filter(pred));
            lemma_filter_keeps(front, pred, k);
            let p = choose|p: int| 0 <= p < front.len() && front[p] == front.filter(pred)[k];
            assert(s[p] == front[p]);
        }
    }
}

/// What a list's sorts say of each of its trees.
pub proof fn lemma_sorts_of_each(sig: Sig, ts: Seq<Tm>)
    ensures
        sorts_of(sig, ts) matches Some(tys) ==> tys.len() == ts.len()
            && forall|i: int| 0 <= i < ts.len() ==> sort_of(sig, #[trigger] ts[i]) == Some(tys[i]),
    decreases ts.len(),
{
    if ts.len() > 0 {
        let rest = ts.drop_first();
        lemma_sorts_of_each(sig, rest);
        if let Some(tys) = sorts_of(sig, ts) {
            let ss = sorts_of(sig, rest)->0;
            assert(tys == seq![sort_of(sig, ts[0])->0] + ss);
            assert forall|i: int| 0 <= i < ts.len() implies sort_of(sig, #[trigger] ts[i]) == Some(tys[i]) by {
                if i > 0 {
                    assert(ts[i] == rest[i - 1]);
                    assert(tys[i] == ss[i - 1]);
                }
            }
        }
    }
}

/// A `not` that has a sort is over a formula.
pub proof fn lemma_not_sorted(sig: Sig, l: Tm)
    ensures
        sort_of(sig, tm_not(l)) is Some ==> sort_of(sig, l) == Some(BOOL),
{
    let ts = seq![l];
    lemma_sorts_of_each(sig, ts);
    assert(ts[0] == l);
    assert(tm_not(l) == Tm::App(Head::Op(Op::Not), ts));
    if sort_of(sig, tm_not(l)) is Some {
        let tys = sorts_of(sig, ts)->0;
        assert(tys =~= seq![BOOL]);
        assert(tys[0] == BOOL);
    }
}

/// The sorts of trees held by a well arena are what each one's sort is.
proof fn lemma_sorts_of(sig: Sig, ts: Seq<Tm>, tys: Seq<SortId>)
    requires
        ts.len() == tys.len(),
        forall|i: int| 0 <= i < ts.len() ==> sort_of(sig, #[trigger] ts[i]) == Some(tys[i]),
    ensures
        sorts_of(sig, ts) == Some(tys),
    decreases ts.len(),
{
    if ts.len() > 0 {
        let rest = ts.drop_first();
        let rest_tys = tys.drop_first();
        assert forall|i: int| 0 <= i < rest.len() implies sort_of(sig, #[trigger] rest[i]) == Some(rest_tys[i]) by {
            assert(rest[i] == ts[i + 1]);
            assert(rest_tys[i] == tys[i + 1]);
        }
        lemma_sorts_of(sig, rest, rest_tys);
        assert(sort_of(sig, ts[0]) == Some(tys[0]));
        assert(seq![tys[0]] + rest_tys =~= tys);
    }
}

// ---- Checker/Substitution.lean ----
//
// A `Subst` here is a map from a variable to what replaces it, where Lean's is a list whose first entry for a
// variable counts. So `σ.lookup v` is `σ[v]`, and `σ.filter` is what `inner_of` takes away. What a list says of a
// variable it names twice can't reach a proof: every `Subst` a rule makes is over a binder's variables, which
// are distinct, and `zip_subst` keeps the first of each as Lean's lookup does.

/// Lean's `σ.filter fun p => !vs.contains p.1`.
pub open spec fn inner_of(sigma: Map<V, Tm>, vs: Seq<V>) -> Map<V, Tm> {
    Map::new(sigma.dom().filter(|x: V| !vs.contains(x)), |x: V| sigma[x])
}

/// Lean's `inner.any fun p => hasFree p.1 body && vs.any fun v => hasFree v p.2`.
pub open spec fn captures(inner: Map<V, Tm>, vs: Seq<V>, body: Tm) -> bool {
    exists|x: V, v: V| #[trigger] inner.contains_key(x) && has_free(x, body) && #[trigger] vs.contains(v) && has_free(v, inner[x])
}

/// Lean's `Term.subst`.
pub open spec fn subst(sigma: Map<V, Tm>, t: Tm) -> Option<Tm>
    decreases t,
{
    match t {
        Tm::Var(v) => Some(if sigma.contains_key(v) { sigma[v] } else { t }),
        Tm::Bool(_) | Tm::Int(_) | Tm::Witness(..) => Some(t),
        Tm::App(head, args) => match subst_list(sigma, args) {
            Some(ts) => Some(Tm::App(head, ts)),
            None => None,
        },
        Tm::Quant(q, vs, body) => {
            let inner = inner_of(sigma, vs);
            if captures(inner, vs, *body) {
                None
            } else {
                match subst(inner, *body) {
                    Some(b) => Some(Tm::Quant(q, vs, Box::new(b))),
                    None => None,
                }
            }
        }
    }
}

/// Lean's `Term.substList`.
pub open spec fn subst_list(sigma: Map<V, Tm>, ts: Seq<Tm>) -> Option<Seq<Tm>>
    decreases ts,
{
    if ts.len() == 0 {
        Some(seq![])
    } else {
        match (subst(sigma, ts[0]), subst_list(sigma, ts.drop_first())) {
            (Some(t), Some(rest)) => Some(seq![t] + rest),
            _ => None,
        }
    }
}

/// Lean's `vs.zip ts`, and its `lookup`: the first entry for a variable counts.
pub open spec fn zip_subst(vs: Seq<V>, ts: Seq<Tm>) -> Map<V, Tm>
    decreases vs.len(),
{
    if vs.len() == 0 || ts.len() == 0 {
        Map::empty()
    } else {
        zip_subst(vs.drop_first(), ts.drop_first()).insert(vs[0], ts[0])
    }
}

/// A list of trees each of which comes to what this list says.
pub proof fn lemma_subst_list(sigma: Map<V, Tm>, ts: Seq<Tm>, rs: Seq<Tm>)
    requires
        ts.len() == rs.len(),
        forall|i: int| 0 <= i < ts.len() ==> subst(sigma, #[trigger] ts[i]) == Some(rs[i]),
    ensures
        subst_list(sigma, ts) == Some(rs),
    decreases ts.len(),
{
    if ts.len() > 0 {
        let (t, r) = (ts.drop_first(), rs.drop_first());
        assert forall|i: int| 0 <= i < t.len() implies subst(sigma, #[trigger] t[i]) == Some(r[i]) by {
            assert(t[i] == ts[i + 1]);
            assert(r[i] == rs[i + 1]);
        }
        lemma_subst_list(sigma, t, r);
        assert(subst(sigma, ts[0]) == Some(rs[0]));
        assert(seq![rs[0]] + r =~= rs);
    }
}

/// A tree none of whose free variables is replaced stays as it is.
pub proof fn lemma_subst_unfree(sigma: Map<V, Tm>, t: Tm)
    requires
        forall|x: V| #[trigger] has_free(x, t) ==> !sigma.contains_key(x),
    ensures
        subst(sigma, t) == Some(t),
    decreases t,
{
    match t {
        Tm::Var(v) => {
            assert(free_vars(t) =~= seq![v]);
            assert(free_vars(t)[0] == v);
            assert(has_free(v, t));
        }
        Tm::App(head, args) => {
            assert forall|x: V, i: int| 0 <= i < args.len() && has_free(x, args[i]) implies !sigma.contains_key(x) by {
                lemma_has_free_app(x, head, args);
                assert(has_free(x, t));
            }
            lemma_subst_list_unfree(sigma, args);
        }
        Tm::Quant(q, vs, body) => {
            let inner = inner_of(sigma, vs);
            assert forall|x: V| #[trigger] has_free(x, *body) implies !inner.contains_key(x) by {
                lemma_has_free_quant(x, q, vs, *body);
                if inner.contains_key(x) {
                    assert(!vs.contains(x));
                    assert(has_free(x, t));
                    assert(!sigma.contains_key(x));
                    assert(false);
                }
            }
            lemma_subst_unfree(inner, *body);
            assert(!captures(inner, vs, *body)) by {
                if captures(inner, vs, *body) {
                    let (x, v) = choose|x: V, v: V| #[trigger] inner.contains_key(x) && has_free(x, *body) && #[trigger] vs.contains(v) && has_free(v, inner[x]);
                    assert(has_free(x, *body));
                }
            }
        }
        _ => {}
    }
}

proof fn lemma_subst_list_unfree(sigma: Map<V, Tm>, ts: Seq<Tm>)
    requires
        forall|x: V, i: int| 0 <= i < ts.len() && #[trigger] has_free(x, ts[i]) ==> !sigma.contains_key(x),
    ensures
        subst_list(sigma, ts) == Some(ts),
    decreases ts,
{
    if ts.len() > 0 {
        let rest = ts.drop_first();
        assert forall|x: V| #[trigger] has_free(x, ts[0]) implies !sigma.contains_key(x) by {
            assert(has_free(x, ts[0]));
        }
        lemma_subst_unfree(sigma, ts[0]);
        assert forall|x: V, i: int| 0 <= i < rest.len() && #[trigger] has_free(x, rest[i]) implies !sigma.contains_key(x) by {
            assert(rest[i] == ts[i + 1]);
            assert(has_free(x, ts[i + 1]));
        }
        lemma_subst_list_unfree(sigma, rest);
        assert(seq![ts[0]] + rest =~= ts);
    }
}

/// Substituting in one tree is substituting in a list of it.
proof fn lemma_subst_one(sigma: Map<V, Tm>, t: Tm, r: Tm)
    requires
        subst(sigma, t) == Some(r),
    ensures
        subst_list(sigma, seq![t]) == Some(seq![r]),
{
    lemma_subst_list(sigma, seq![t], seq![r]);
}

/// What each of a list of trees is, when the application over them has a sort.
pub proof fn lemma_parts_sorted(sig: Sig, head: Head, ts: Seq<Tm>)
    ensures
        sort_of(sig, Tm::App(head, ts)) is Some ==> {
            &&& sorts_of(sig, ts) is Some
            &&& result_sort(sig, head, sorts_of(sig, ts)->0) == sort_of(sig, Tm::App(head, ts))
            &&& sorts_of(sig, ts)->0.len() == ts.len()
            &&& forall|i: int| 0 <= i < ts.len() ==> sort_of(sig, #[trigger] ts[i]) == Some(sorts_of(sig, ts)->0[i])
        },
{
    lemma_sorts_of_each(sig, ts);
}

/// The two sides of an equation with a sort have one sort.
pub proof fn lemma_eq_sorted(sig: Sig, a: Tm, b: Tm)
    ensures
        sort_of(sig, tm_eq(a, b)) is Some ==> sort_of(sig, a) is Some && sort_of(sig, a) == sort_of(sig, b),
{
    let ts = seq![a, b];
    assert(tm_eq(a, b) == Tm::App(Head::Op(Op::Eq), ts));
    lemma_parts_sorted(sig, Head::Op(Op::Eq), ts);
    assert(ts[0] == a);
    assert(ts[1] == b);
}

/// A quantifier with a sort binds distinct variables, each of a declared sort.
pub proof fn lemma_quant_sorted(sig: Sig, q: Quantifier, vs: Seq<V>, body: Tm)
    ensures
        sort_of(sig, Tm::Quant(q, vs, Box::new(body))) is Some ==> binds_well(sig, vs) && sort_of(sig, body) == Some(BOOL),
{
}

/// What `vs.zip ts` says of each variable, when they are distinct.
pub proof fn lemma_zip_subst(vs: Seq<V>, ts: Seq<Tm>)
    requires
        vs.len() == ts.len(),
        distinct_vars(vs),
    ensures
        forall|i: int| 0 <= i < vs.len() ==> #[trigger] zip_subst(vs, ts).contains_key(vs[i]) && zip_subst(vs, ts)[vs[i]] == ts[i],
        forall|x: V| #[trigger] zip_subst(vs, ts).contains_key(x) ==> vs.contains(x),
    decreases vs.len(),
{
    if vs.len() > 0 {
        let (v, t) = (vs.drop_first(), ts.drop_first());
        assert(distinct_vars(v)) by {
            assert forall|i: int, j: int| 0 <= i < j < v.len() implies #[trigger] v[i] != #[trigger] v[j] by {
                assert(v[i] == vs[i + 1]);
                assert(v[j] == vs[j + 1]);
            }
        }
        lemma_zip_subst(v, t);
        let rest = zip_subst(v, t);
        assert(zip_subst(vs, ts) == rest.insert(vs[0], ts[0]));
        assert forall|i: int| 0 <= i < vs.len() implies #[trigger] zip_subst(vs, ts).contains_key(vs[i]) && zip_subst(vs, ts)[vs[i]] == ts[i] by {
            if i > 0 {
                assert(vs[i] == v[i - 1]);
                assert(ts[i] == t[i - 1]);
                assert(vs[0] != vs[i]);
                assert(rest.contains_key(v[i - 1]));
                assert(rest[v[i - 1]] == t[i - 1]);
            }
        }
        assert forall|x: V| #[trigger] zip_subst(vs, ts).contains_key(x) implies vs.contains(x) by {
            if x == vs[0] {
                assert(vs[0] == x);
            } else {
                assert(rest.contains_key(x));
                assert(v.contains(x));
                let p = choose|p: int| 0 <= p < v.len() && v[p] == x;
                assert(vs[p + 1] == x);
            }
        }
    }
}

/// Merging keeps what each holds, in order.
spec fn ids_contain(ids: Seq<TermId>, id: TermId) -> bool {
    ids.contains(id)
}
@*/

/// The id at this place of a list, which its caller has shown the list has: Verus holds every caller to that, so the
/// other arm is never taken, and nothing here can panic.
pub fn id_at(ids: &[TermId], at: usize) -> TermId /*@ named id @*/
/*@
    requires
        at < ids@.len(),
    ensures
        id == ids@[at as int],
@*/ {
    match ids.get(at) {
        Some(id) => *id,
        None => TRUE,
    }
}

/// Two sorted lists of ids as one, each once.
fn merged(left: &[TermId], right: &[TermId]) -> Vec<TermId> /*@ named out @*/
/*@
    requires
        sorted_ids(left@),
        sorted_ids(right@),
    ensures
        sorted_ids(out@),
        forall|id: TermId| out@.contains(id) <==> left@.contains(id) || right@.contains(id),
@*/
{
    let mut out: Vec<TermId> = Vec::new();
    let mut i: usize = 0;
    let mut j: usize = 0;
    while i < left.len() || j < right.len()
    /*@
        invariant
            0 <= i <= left.len(),
            0 <= j <= right.len(),
            sorted_ids(left@),
            sorted_ids(right@),
            sorted_ids(out@),
            forall|k: int| 0 <= k < out@.len() && i < left@.len() ==> #[trigger] out@[k].at() < left@[i as int].at(),
            forall|k: int| 0 <= k < out@.len() && j < right@.len() ==> #[trigger] out@[k].at() < right@[j as int].at(),
            forall|id: TermId| out@.contains(id) <==> left@.take(i as int).contains(id) || right@.take(j as int).contains(id),
        decreases left.len() + right.len() - i - j,
    @*/
    {
        /*@ let ghost before = out@; let ghost (i0, j0) = (i as int, j as int); @*/
        let take_left = if i == left.len() {
            false
        } else if j == right.len() {
            true
        } else {
            id_at(left, i).0 <= id_at(right, j).0
        };
        let next = if take_left { id_at(left, i) } else { id_at(right, j) };
        out.push(next);
        if take_left {
            if j < right.len() && id_at(right, j).0 == id_at(left, i).0 {
                j = j.saturating_add(1);
            }
            i = i.saturating_add(1);
        } else {
            j = j.saturating_add(1);
        }
        /*@
        proof {
            assert(out@ == before.push(next));
            assert forall|a: int, b: int| 0 <= a < b < out@.len() implies #[trigger] out@[a].at() < #[trigger] out@[b].at() by {
                if b == before.len() {
                    assert(out@[a] == before[a]);
                    if take_left {
                        assert(before[a].at() < left@[i0].at());
                    } else {
                        assert(before[a].at() < right@[j0].at());
                    }
                }
            }
            assert forall|k: int| 0 <= k < out@.len() && i < left@.len() implies #[trigger] out@[k].at() < left@[i as int].at() by {
                if k < before.len() {
                    assert(out@[k] == before[k]);
                    if i0 < left@.len() {
                        assert(before[k].at() < left@[i0].at());
                    }
                    if i0 < i {
                        assert(left@[i0].at() < left@[i as int].at());
                    }
                } else if take_left {
                    assert(left@[i0].at() < left@[i as int].at());
                } else {
                    assert(right@[j0].at() < left@[i0].at() || j0 < 0 || i0 >= left@.len());
                }
            }
            assert forall|k: int| 0 <= k < out@.len() && j < right@.len() implies #[trigger] out@[k].at() < right@[j as int].at() by {
                if k < before.len() {
                    assert(out@[k] == before[k]);
                    if j0 < right@.len() {
                        assert(before[k].at() < right@[j0].at());
                    }
                    if j0 < j {
                        assert(right@[j0].at() < right@[j as int].at());
                    }
                } else if take_left {
                    if j0 == j {
                        assert(left@[i0].at() < right@[j0].at());
                    } else {
                        assert(right@[j0].at() < right@[j as int].at());
                    }
                } else {
                    assert(right@[j0].at() < right@[j as int].at());
                }
            }
            assert forall|id: TermId| out@.contains(id) <==> left@.take(i as int).contains(id) || right@.take(j as int).contains(id) by {
                if out@.contains(id) {
                    let k = choose|k: int| 0 <= k < out@.len() && out@[k] == id;
                    if k < before.len() {
                        assert(before[k] == id);
                        assert(before.contains(id));
                        if left@.take(i0).contains(id) {
                            let p = choose|p: int| 0 <= p < i0 && left@.take(i0)[p] == id;
                            assert(left@.take(i as int)[p] == id);
                        } else {
                            assert(right@.take(j0).contains(id));
                            let p = choose|p: int| 0 <= p < j0 && right@.take(j0)[p] == id;
                            assert(right@.take(j as int)[p] == id);
                        }
                    } else if take_left {
                        assert(left@.take(i as int)[i0] == id);
                    } else {
                        assert(right@.take(j as int)[j0] == id);
                    }
                }
                if left@.take(i as int).contains(id) {
                    let p = choose|p: int| 0 <= p < i && left@.take(i as int)[p] == id;
                    if p < i0 {
                        assert(left@.take(i0)[p] == id);
                        assert(before.contains(id));
                        let k = choose|k: int| 0 <= k < before.len() && before[k] == id;
                        assert(out@[k] == id);
                    } else {
                        assert(out@[before.len() as int] == id);
                    }
                }
                if right@.take(j as int).contains(id) {
                    let p = choose|p: int| 0 <= p < j && right@.take(j as int)[p] == id;
                    if p < j0 {
                        assert(right@.take(j0)[p] == id);
                        assert(before.contains(id));
                        let k = choose|k: int| 0 <= k < before.len() && before[k] == id;
                        assert(out@[k] == id);
                    } else {
                        assert(p == j0);
                        assert(out@[before.len() as int].at() == id.at());
                        assert(out@[before.len() as int] == id);
                    }
                }
            }
        }
        @*/
    }
    /*@ proof { assert(left@.take(left@.len() as int) =~= left@); assert(right@.take(right@.len() as int) =~= right@); } @*/
    out
}

/*@ } @*/

/*@ verus! { @*/

impl Node {
    /// A second copy of this node.
    pub fn copied(&self) -> Node /*@ named out @*/
    /*@ ensures out.same_as(*self), @*/ {
        match self {
            Node::Bool(value) => Node::Bool(*value),
            Node::Int(value) => Node::Int(*value),
            Node::Var { name, sort } => Node::Var {
                name: *name,
                sort: *sort,
            },
            Node::Op { op, args } => Node::Op {
                op: *op,
                args: args.clone(),
            },
            Node::Call { symbol, args } => Node::Call {
                symbol: *symbol,
                args: args.clone(),
            },
            Node::Is { constructor, of } => Node::Is {
                constructor: *constructor,
                of: *of,
            },
            Node::Quantified { quantifier, vars, body } => Node::Quantified {
                quantifier: *quantifier,
                vars: vars.clone(),
                body: *body,
            },
            Node::Purified { of } => Node::Purified { of: *of },
            Node::Witness { of, index } => Node::Witness { of: *of, index: *index },
        }
    }
}

/*@
// ---- Lean's `Signature`, line for line ----
//
// `proofs/lean/checker/Checker/Syntax.lean` says what a question declares and which signatures it takes, and every
// theorem there speaks only of those. Each definition here is the one of that name there, in the same order, so a
// reader can lay the two side by side: `List.all` is a `forall`, `List.any` an `exists`, and `Nat.repeat` a
// function that counts down. `checks/49-core-proofs` can't compare the two. A person has to.

/// `abbrev Name := String`.
pub type Name = Seq<char>;

/// `inductive Ty`: the sorts a term can have.
pub ghost enum Ty {
    Bool,
    Int,
    Sort(Name),
    Data(Name),
    Map(Box<Ty>, Box<Ty>),
}

/// `structure Signature`: the sorts, symbols and datatypes a question declares.
pub ghost struct Signature {
    pub sorts: Seq<Name>,
    pub symbols: Seq<(Name, (Seq<Ty>, Ty))>,
    pub datatypes: Seq<(Name, Seq<(Name, Seq<Ty>)>)>,
}

/// `List.lookup`.
pub open spec fn list_lookup<B>(list: Seq<(Name, B)>, key: Name) -> Option<B>
    decreases list.len(),
{
    if list.len() == 0 {
        None
    } else if list[0].0 == key {
        Some(list[0].1)
    } else {
        list_lookup(list.drop_first(), key)
    }
}

/// `noRepeats`: whether a list says no name twice.
pub open spec fn no_repeats(names: Seq<Name>) -> bool
    decreases names.len(),
{
    names.len() == 0 || (!names.drop_first().contains(names[0]) && no_repeats(names.drop_first()))
}

/// `noMapGiven`: holds no map, given which datatypes hold none.
pub open spec fn no_map_given_in(key_data: Seq<Name>, ty: Ty) -> bool {
    match ty {
        Ty::Map(_, _) => false,
        Ty::Data(d) => key_data.contains(d),
        Ty::Bool | Ty::Int | Ty::Sort(_) => true,
    }
}

impl Signature {
    /// `datatypes.map (·.1)`.
    pub open spec fn datatype_names(self) -> Seq<Name> {
        self.datatypes.map_values(|d: (Name, Seq<(Name, Seq<Ty>)>)| d.0)
    }

    /// `symbolOf`.
    pub open spec fn symbol_of(self, f: Name) -> Option<(Seq<Ty>, Ty)> {
        list_lookup(self.symbols, f)
    }

    /// `ctorsOf`.
    pub open spec fn ctors_of(self, d: Name) -> Seq<(Name, Seq<Ty>)> {
        match list_lookup(self.datatypes, d) {
            Some(ctors) => ctors,
            None => Seq::empty(),
        }
    }

    /// `fieldsOf`.
    pub open spec fn fields_of(self, d: Name, c: Name) -> Option<Seq<Ty>> {
        list_lookup(self.ctors_of(d), c)
    }

    /// `stillNoMap`: takes out the datatypes that hold a map, given which were thought to hold none.
    pub open spec fn still_no_map(self, key_data: Seq<Name>) -> Seq<Name> {
        key_data.filter(|d: Name| self.holds_no_map_given_in(key_data, d))
    }

    /// The test `stillNoMap` filters by: `(ctorsOf d).all fun c => c.2.all (noMapGiven keyData)`.
    pub open spec fn holds_no_map_given_in(self, key_data: Seq<Name>, d: Name) -> bool {
        forall|c: int, t: int|
            0 <= c < self.ctors_of(d).len() && 0 <= t < self.ctors_of(d)[c].1.len()
                ==> no_map_given_in(key_data, #[trigger] self.ctors_of(d)[c].1[t])
    }

    /// `Nat.repeat sig.stillNoMap n (sig.datatypes.map (·.1))`.
    pub open spec fn key_search_from(self, n: nat) -> Seq<Name>
        decreases n,
    {
        if n == 0 {
            self.datatype_names()
        } else {
            self.still_no_map(self.key_search_from((n - 1) as nat))
        }
    }

    /// `keySearch`: takes out a datatype that holds a map, as many times as there are datatypes.
    pub open spec fn key_search(self) -> Seq<Name> {
        self.key_search_from(self.datatypes.len())
    }

    /// `keyDatatypes`: the datatypes that hold no map. If the search has not settled it has no answer, and none count.
    pub open spec fn key_datatypes(self) -> Seq<Name> {
        if self.still_no_map(self.key_search()) == self.key_search() {
            self.key_search()
        } else {
            Seq::empty()
        }
    }

    /// `isKey`: a sort that can key a map.
    pub open spec fn is_key(self, ty: Ty) -> bool {
        match ty {
            Ty::Map(_, _) => false,
            Ty::Data(d) => self.key_datatypes().contains(d),
            Ty::Bool | Ty::Int | Ty::Sort(_) => true,
        }
    }

    /// `declared`: a sort a question may use.
    pub open spec fn declared(self, ty: Ty) -> bool
        decreases ty,
    {
        match ty {
            Ty::Bool | Ty::Int => true,
            Ty::Sort(n) => self.sorts.contains(n),
            Ty::Data(d) => self.ctors_of(d).len() != 0,
            Ty::Map(k, v) => self.is_key(*k) && self.declared(*k) && self.declared(*v),
        }
    }

    /// `hasValueGiven`: a sort with a value, given which datatypes have one. A map has one if its values do.
    pub open spec fn has_value_given(self, known: Seq<Name>, ty: Ty) -> bool
        decreases ty,
    {
        match ty {
            Ty::Bool | Ty::Int => true,
            Ty::Sort(n) => self.sorts.contains(n),
            Ty::Data(d) => known.contains(d),
            Ty::Map(_, v) => self.has_value_given(known, *v),
        }
    }

    /// The test `valuesGrow` filters by: a constructor of `d` whose fields all have values.
    pub open spec fn has_a_constructor_with_values(self, known: Seq<Name>, d: Name) -> bool {
        exists|c: int| 0 <= c < self.ctors_of(d).len() && #[trigger] self.constructor_has_values(known, d, c)
    }

    /// That test of one constructor: `sig.fieldsOf d c.1 == some c.2 && c.2.all (sig.hasValueGiven known)`.
    pub open spec fn constructor_has_values(self, known: Seq<Name>, d: Name, c: int) -> bool {
        &&& self.fields_of(d, self.ctors_of(d)[c].0) == Some(self.ctors_of(d)[c].1)
        &&& forall|t: int| 0 <= t < self.ctors_of(d)[c].1.len() ==> self.has_value_given(known, #[trigger] self.ctors_of(d)[c].1[t])
    }

    /// `valuesGrow`: the datatypes with a constructor whose fields all have values, given which datatypes have them.
    pub open spec fn values_grow(self, known: Seq<Name>) -> Seq<Name> {
        self.datatype_names().filter(|d: Name| self.has_a_constructor_with_values(known, d))
    }

    /// `Nat.repeat sig.valuesGrow n []`.
    pub open spec fn values_after(self, n: nat) -> Seq<Name>
        decreases n,
    {
        if n == 0 {
            Seq::empty()
        } else {
            self.values_grow(self.values_after((n - 1) as nat))
        }
    }

    /// `datatypesWithValues`: the datatypes with a finite value.
    pub open spec fn datatypes_with_values(self) -> Seq<Name> {
        self.values_after(self.datatypes.len())
    }

    /// `wellFormed`: a signature the checker takes: one with a model, by `model_exists`, and no constructor said twice
    /// in a datatype, which cvc5 and Z3 refuse.
    pub open spec fn well_formed(self) -> bool {
        &&& forall|i: int| 0 <= i < self.datatypes.len() ==> self.datatype_is_well_formed(#[trigger] self.datatypes[i])
        &&& forall|i: int| 0 <= i < self.symbols.len() ==> self.symbol_is_well_formed(#[trigger] self.symbols[i])
    }

    /// What `wellFormed` asks of one datatype.
    pub open spec fn datatype_is_well_formed(self, d: (Name, Seq<(Name, Seq<Ty>)>)) -> bool {
        &&& self.ctors_of(d.0).len() != 0
        &&& self.datatypes_with_values().contains(d.0)
        &&& forall|c: int, t: int|
            0 <= c < self.ctors_of(d.0).len() && 0 <= t < self.ctors_of(d.0)[c].1.len()
                ==> self.declared(#[trigger] self.ctors_of(d.0)[c].1[t])
        &&& no_repeats(d.1.map_values(|c: (Name, Seq<Ty>)| c.0))
    }

    /// What `wellFormed` asks of one symbol.
    pub open spec fn symbol_is_well_formed(self, s: (Name, (Seq<Ty>, Ty))) -> bool {
        &&& forall|t: int| 0 <= t < s.1.0.len() ==> self.declared(#[trigger] s.1.0[t])
        &&& self.declared(s.1.1)
    }
}

// ---- what makes a signature well formed, from what the arena holds ----

/// A name's entry is the one `lookup` finds, in a list that says no name twice.
proof fn lookup_comes_from<B>(list: Seq<(Name, B)>, key: Name) -> (at: int)
    requires
        list_lookup(list, key) is Some,
    ensures
        0 <= at < list.len(),
        list[at].0 == key,
        list_lookup(list, key) == Some(list[at].1),
    decreases list.len(),
{
    if list[0].0 == key {
        0
    } else {
        let rest = list.drop_first();
        let below = lookup_comes_from(rest, key);
        assert(rest[below] == list[below + 1]);
        below + 1
    }
}

proof fn lookup_finds_its_entry<B>(list: Seq<(Name, B)>, at: int)
    requires
        0 <= at < list.len(),
        forall|one: int, other: int| 0 <= one < other < list.len() ==> #[trigger] list[one].0 != #[trigger] list[other].0,
    ensures
        list_lookup(list, list[at].0) == Some(list[at].1),
    decreases list.len(),
{
    if at > 0 {
        let rest = list.drop_first();
        assert(list[0].0 != list[at].0);
        assert forall|one: int, other: int| 0 <= one < other < rest.len() implies #[trigger] rest[one].0 != #[trigger] rest[other].0 by {
            assert(rest[one] == list[one + 1]);
            assert(rest[other] == list[other + 1]);
        }
        assert(rest[at - 1] == list[at]);
        lookup_finds_its_entry(rest, at - 1);
    }
}

/// `no_repeats` says what it says of each pair.
proof fn no_repeats_of_distinct(names: Seq<Name>)
    requires
        forall|one: int, other: int| 0 <= one < other < names.len() ==> #[trigger] names[one] != #[trigger] names[other],
    ensures
        no_repeats(names),
    decreases names.len(),
{
    if names.len() > 0 {
        let rest = names.drop_first();
        assert forall|one: int, other: int| 0 <= one < other < rest.len() implies #[trigger] rest[one] != #[trigger] rest[other] by {
            assert(rest[one] == names[one + 1]);
            assert(rest[other] == names[other + 1]);
        }
        no_repeats_of_distinct(rest);
        if rest.contains(names[0]) {
            let at = choose|at: int| 0 <= at < rest.len() && rest[at] == names[0];
            assert(names[at + 1] == names[0]);
        }
    }
}

/// A filtered list keeps what passes.
proof fn filter_keeps(names: Seq<Name>, keep: spec_fn(Name) -> bool, d: Name)
    requires
        names.contains(d),
        keep(d),
    ensures
        names.filter(keep).contains(d),
{
    let at = choose|at: int| 0 <= at < names.len() && names[at] == d;
    names.lemma_filter_contains(keep, at);
}

/// `has_value_given` only grows with what is known.
proof fn has_value_grows(sig: Signature, known: Seq<Name>, more: Seq<Name>, ty: Ty)
    requires
        forall|d: Name| known.contains(d) ==> more.contains(d),
        sig.has_value_given(known, ty),
    ensures
        sig.has_value_given(more, ty),
    decreases ty,
{
    if let Ty::Map(_, v) = ty {
        has_value_grows(sig, known, more, *v);
    }
}

/// A constructor whose fields all have values still has them, given more known.
proof fn has_a_constructor_grows(sig: Signature, known: Seq<Name>, more: Seq<Name>, d: Name)
    requires
        forall|n: Name| known.contains(n) ==> more.contains(n),
        sig.has_a_constructor_with_values(known, d),
    ensures
        sig.has_a_constructor_with_values(more, d),
{
    let c = choose|c: int| 0 <= c < sig.ctors_of(d).len() && #[trigger] sig.constructor_has_values(known, d, c);
    assert forall|t: int| 0 <= t < sig.ctors_of(d)[c].1.len() implies sig.has_value_given(more, #[trigger] sig.ctors_of(d)[c].1[t]) by {
        has_value_grows(sig, known, more, sig.ctors_of(d)[c].1[t]);
    }
    assert(sig.constructor_has_values(more, d, c));
}

/// If each datatype has a constructor with values given those before it, `valuesGrow` finds the first `n` in `n` rounds.
proof fn values_found(sig: Signature, n: nat)
    requires
        n <= sig.datatypes.len(),
        forall|i: int| 0 <= i < sig.datatypes.len()
            ==> sig.has_a_constructor_with_values(sig.datatype_names().take(i), #[trigger] sig.datatype_names()[i]),
    ensures
        forall|i: int| 0 <= i < n ==> sig.values_after(n).contains(#[trigger] sig.datatype_names()[i]),
    decreases n,
{
    if n > 0 {
        let names = sig.datatype_names();
        let m = (n - 1) as nat;
        values_found(sig, m);
        let known = sig.values_after(m);
        let grow = |d: Name| sig.has_a_constructor_with_values(known, d);
        assert forall|i: int| 0 <= i < n implies sig.values_after(n).contains(#[trigger] sig.datatype_names()[i]) by {
            assert forall|d: Name| names.take(i).contains(d) implies known.contains(d) by {
                let at = choose|at: int| 0 <= at < names.take(i).len() && names.take(i)[at] == d;
                assert(names[at] == d);
            }
            has_a_constructor_grows(sig, names.take(i), known, names[i]);
            assert(grow(names[i]));
            assert(names.contains(names[i]));
            filter_keeps(names, grow, names[i]);
        }
    }
}

/// So every datatype has a finite value.
proof fn every_datatype_has_a_value(sig: Signature, i: int)
    requires
        0 <= i < sig.datatypes.len(),
        forall|i: int| 0 <= i < sig.datatypes.len()
            ==> sig.has_a_constructor_with_values(sig.datatype_names().take(i), #[trigger] sig.datatype_names()[i]),
    ensures
        sig.datatypes_with_values().contains(sig.datatypes[i].0),
{
    values_found(sig, sig.datatypes.len());
    assert(sig.datatype_names()[i] == sig.datatypes[i].0);
}

/// A list holds its filtered self if the filter takes nothing out.
proof fn filter_of_the_same_length(names: Seq<Name>, keep: spec_fn(Name) -> bool)
    requires
        names.filter(keep).len() == names.len(),
    ensures
        names.filter(keep) == names,
    decreases names.len(),
{
    reveal(Seq::filter);
    if names.len() > 0 {
        names.drop_last().lemma_filter_len(keep);
        if !keep(names.last()) {
            assert(names.filter(keep) == names.drop_last().filter(keep));
        } else {
            filter_of_the_same_length(names.drop_last(), keep);
            assert(names.drop_last().push(names.last()) =~= names);
        }
    }
}

/// `stillNoMap` takes out at least one each round until it takes out none, and then it never takes out any.
proof fn key_search_settles_from(sig: Signature, n: nat)
    requires
        n <= sig.datatypes.len(),
    ensures
        sig.key_search_from(n).len() + n <= sig.datatypes.len() || sig.key_search_from(n + 1) == sig.key_search_from(n),
    decreases n,
{
    if n == 0 {
        assert(sig.key_search_from(0).len() == sig.datatypes.len());
    } else {
        let m = (n - 1) as nat;
        key_search_settles_from(sig, m);
        let before = sig.key_search_from(m);
        let now = sig.key_search_from(n);
        let keep = |d: Name| sig.holds_no_map_given_in(before, d);
        assert(now == before.filter(keep));
        before.lemma_filter_len(keep);
        if now.len() == before.len() {
            filter_of_the_same_length(before, keep);
            assert(now == before);
        }
    }
}

/// `keySearch` has settled by its last round.
proof fn key_search_settles(sig: Signature)
    ensures
        sig.still_no_map(sig.key_search()) == sig.key_search(),
{
    let last = sig.datatypes.len();
    key_search_settles_from(sig, last);
    if sig.key_search_from(last).len() == 0 {
        reveal(Seq::filter);
        let keep = |d: Name| sig.holds_no_map_given_in(sig.key_search(), d);
        assert(sig.key_search().filter(keep) =~= sig.key_search());
    }
}

/// What holds no map and only names datatypes that hold none stays in every round of the search.
proof fn keys_stay_in_the_search(sig: Signature, keys: ISet<Name>, n: nat)
    requires
        forall|d: Name| keys.contains(d) ==> sig.datatype_names().contains(d),
        forall|d: Name, c: int, t: int|
            keys.contains(d) && 0 <= c < sig.ctors_of(d).len() && 0 <= t < sig.ctors_of(d)[c].1.len()
                ==> holds_only(keys, #[trigger] sig.ctors_of(d)[c].1[t]),
    ensures
        forall|d: Name| keys.contains(d) ==> #[trigger] sig.key_search_from(n).contains(d),
    decreases n,
{
    if n > 0 {
        let m = (n - 1) as nat;
        keys_stay_in_the_search(sig, keys, m);
        let before = sig.key_search_from(m);
        let keep = |d: Name| sig.holds_no_map_given_in(before, d);
        assert forall|d: Name| keys.contains(d) implies #[trigger] sig.key_search_from(n).contains(d) by {
            assert forall|c: int, t: int|
                0 <= c < sig.ctors_of(d).len() && 0 <= t < sig.ctors_of(d)[c].1.len()
                    implies no_map_given_in(before, #[trigger] sig.ctors_of(d)[c].1[t]) by {
                assert(holds_only(keys, sig.ctors_of(d)[c].1[t]));
                if let Ty::Data(e) = sig.ctors_of(d)[c].1[t] {
                    assert(keys.contains(e));
                }
            }
            assert(keep(d));
            assert(sig.key_search_from(m).contains(d));
            filter_keeps(before, keep, d);
        }
    }
}

/// So such a datatype can key a map.
proof fn keys_are_keys(sig: Signature, keys: ISet<Name>, d: Name)
    requires
        keys.contains(d),
        forall|d: Name| keys.contains(d) ==> sig.datatype_names().contains(d),
        forall|d: Name, c: int, t: int|
            keys.contains(d) && 0 <= c < sig.ctors_of(d).len() && 0 <= t < sig.ctors_of(d)[c].1.len()
                ==> holds_only(keys, #[trigger] sig.ctors_of(d)[c].1[t]),
    ensures
        sig.is_key(Ty::Data(d)),
{
    keys_stay_in_the_search(sig, keys, sig.datatypes.len());
    key_search_settles(sig);
}

/// Whether a sort holds no map, and only these datatypes.
pub open spec fn holds_only(keys: ISet<Name>, ty: Ty) -> bool {
    match ty {
        Ty::Map(_, _) => false,
        Ty::Data(d) => keys.contains(d),
        Ty::Bool | Ty::Int | Ty::Sort(_) => true,
    }
}

@*/

/*@
// ---- how Lean's sort check carries on as a signature grows ----

/// What this signature held, that one holds as it was.
pub open spec fn sig_extends(more: Sig, sig: Sig) -> bool {
    &&& sig.sorts.len() <= more.sorts.len()
    &&& forall|at: int| 0 <= at < sig.sorts.len() ==> #[trigger] more.sorts[at] == sig.sorts[at]
    &&& forall|name: NameId| #[trigger] sig.symbols.contains_key(name)
        ==> more.symbols.contains_key(name) && more.symbols[name] == sig.symbols[name]
    &&& forall|datatype: SortId| #[trigger] sig.constructors.contains_key(datatype)
        ==> more.constructors.contains_key(datatype) && more.constructors[datatype]@ == sig.constructors[datatype]@
}

/// Each map in the table is keyed by a key, as `sig_right` asks.
pub open spec fn maps_are_keyed(sig: Sig) -> bool {
    forall|s: int| 0 <= s < sig.sorts.len() ==> match #[trigger] sig.sorts[s] {
        SortNode::Array { index, .. } => is_key(sig, index),
        _ => true,
    }
}

pub proof fn declared_grows(sig: Sig, more: Sig, s: SortId)
    requires
        sig_extends(more, sig),
        maps_are_keyed(more),
        declared(sig, s),
    ensures
        declared(more, s),
    decreases s.at(),
{
    assert(sig_extends(more, sig));
    if let Some(SortNode::Array { index, element }) = sort_node_of(sig, s) {
        assert(more.sorts[s.at()] == sig.sorts[s.at()]);
        declared_grows(sig, more, index);
        declared_grows(sig, more, element);
    } else if let Some(SortNode::Datatype(_)) = sort_node_of(sig, s) {
        assert(more.sorts[s.at()] == sig.sorts[s.at()]);
        assert(sig.constructors.contains_key(s));
    } else {
        assert(more.sorts[s.at()] == sig.sorts[s.at()]);
    }
}

proof fn result_sort_grows(sig: Sig, more: Sig, head: Head, tys: Seq<SortId>)
    requires
        sig_extends(more, sig),
        maps_are_keyed(more),
        result_sort(sig, head, tys) is Some,
    ensures
        result_sort(more, head, tys) == result_sort(sig, head, tys),
{
    match head {
        Head::Op(op) => match op {
            Op::Select | Op::Store => {
                assert(more.sorts[tys[0].at()] == sig.sorts[tys[0].at()]);
                assert(sort_node_of(more, tys[0]) == sort_node_of(sig, tys[0]));
                if let Some(SortNode::Array { index, .. }) = sort_node_of(more, tys[0]) {
                    assert(is_key(more, index));
                }
            }
            _ => {}
        },
        Head::Purify | Head::List => {}
        Head::Symbol(name) => {
            assert(more.symbols[name] == sig.symbols[name]);
            if let Symbol::Selector { field, .. } = sig.symbols[name] {
                declared_grows(sig, more, field);
            }
        }
        Head::Is(constructor) => {
            assert(more.symbols[constructor] == sig.symbols[constructor]);
        }
    }
}

proof fn binds_well_grows(sig: Sig, more: Sig, vs: Seq<V>)
    requires
        sig_extends(more, sig),
        maps_are_keyed(more),
        binds_well(sig, vs),
    ensures
        binds_well(more, vs),
{
    assert forall|i: int| 0 <= i < vs.len() implies declared(more, #[trigger] vs[i].sort) by {
        declared_grows(sig, more, vs[i].sort);
    }
}

pub proof fn sort_of_grows(sig: Sig, more: Sig, t: Tm)
    requires
        sig_extends(more, sig),
        maps_are_keyed(more),
        sort_of(sig, t) is Some,
    ensures
        sort_of(more, t) == sort_of(sig, t),
    decreases t,
{
    match t {
        Tm::Var(v) => {
            declared_grows(sig, more, v.sort);
        }
        Tm::Bool(_) | Tm::Int(_) => {}
        Tm::App(head, args) => {
            sorts_of_grows(sig, more, args);
            result_sort_grows(sig, more, head, sorts_of(sig, args)->0);
        }
        Tm::Quant(_, vs, body) => {
            binds_well_grows(sig, more, vs);
            sort_of_grows(sig, more, *body);
        }
        Tm::Witness(of, _) => {
            if let Tm::Quant(Quantifier::Forall, vs, body) = *of {
                binds_well_grows(sig, more, vs);
                sort_of_grows(sig, more, *body);
            }
        }
    }
}

pub proof fn sorts_of_grows(sig: Sig, more: Sig, ts: Seq<Tm>)
    requires
        sig_extends(more, sig),
        maps_are_keyed(more),
        sorts_of(sig, ts) is Some,
    ensures
        sorts_of(more, ts) == sorts_of(sig, ts),
    decreases ts,
{
    if ts.len() > 0 {
        sort_of_grows(sig, more, ts[0]);
        sorts_of_grows(sig, more, ts.drop_first());
    }
}

// ---- a signature growing keeps what it said ----

/// What a signature names sits in its own table, and each datatype in it has its constructors.
pub open spec fn sig_fits(sig: Sig) -> bool {
    &&& sig.sorts.len() >= 2
    &&& sig.sorts[0] == SortNode::Bool
    &&& sig.sorts[1] == SortNode::Int
    &&& forall|s: int| 0 <= s < sig.sorts.len() ==> match #[trigger] sig.sorts[s] {
        SortNode::Array { index, element } => 0 <= index.at() < s && 0 <= element.at() < s,
        _ => true,
    }
    &&& forall|d: SortId| 0 <= d.at() < sig.sorts.len() && #[trigger] sig.sorts[d.at()] is Datatype
        ==> sig.constructors.contains_key(d)
    &&& forall|name: NameId| #[trigger] sig.symbols.contains_key(name) ==> match sig.symbols[name] {
        Symbol::Function { result, .. } => 0 <= result.at() < sig.sorts.len(),
        Symbol::Constructor { datatype, fields, .. } => 0 <= datatype.at() < sig.sorts.len()
            && forall|f: int| 0 <= f < fields@.len() ==> 0 <= #[trigger] fields@[f].at() < sig.sorts.len(),
        Symbol::Selector { field, .. } => 0 <= field.at() < sig.sorts.len(),
    }
    &&& forall|d: SortId, c: int| #[trigger] sig.constructors.contains_key(d) && 0 <= c < sig.constructors[d]@.len()
        ==> sig.symbols.contains_key(#[trigger] sig.constructors[d]@[c]) && sig.symbols[sig.constructors[d]@[c]] is Constructor
}

/// That signature grew from this one, and keeps all this one says.
pub open spec fn sig_grows(sig: Sig, more: Sig) -> bool {
    &&& sig_extends(more, sig)
    &&& maps_are_keyed(more)
    &&& sig_fits(sig)
}

/// A sort a term has is in the table.
pub proof fn sort_is_in_the_table(sig: Sig, t: Tm)
    requires
        sig_fits(sig),
        sort_of(sig, t) is Some,
    ensures
        0 <= sort_of(sig, t)->0.at() < sig.sorts.len(),
    decreases t,
{
    term_ids_read_as_numbers();
    match t {
        Tm::Var(v) => {
            declared_is_in_the_table(sig, v.sort);
        }
        Tm::Bool(_) | Tm::Int(_) => {}
        Tm::App(head, args) => {
            let tys = sorts_of(sig, args)->0;
            lemma_parts_sorted(sig, head, args);
            assert forall|i: int| 0 <= i < tys.len() implies 0 <= #[trigger] tys[i].at() < sig.sorts.len() by {
                assert(sort_of(sig, args[i]) == Some(tys[i]));
                sort_is_in_the_table(sig, args[i]);
            }
            match head {
                Head::Op(Op::Select) => {
                    assert(0 <= tys[0].at() < sig.sorts.len());
                    assert(sig.sorts[tys[0].at()] == sort_node_of(sig, tys[0])->0);
                }
                Head::Op(Op::Ite) => {
                    assert(0 <= tys[1].at() < sig.sorts.len());
                }
                Head::Op(Op::Store) | Head::Purify => {
                    assert(0 <= tys[0].at() < sig.sorts.len());
                }
                Head::Symbol(name) => {
                    assert(sig.symbols.contains_key(name));
                    if let Symbol::Selector { field, .. } = sig.symbols[name] {
                        declared_is_in_the_table(sig, field);
                    }
                }
                _ => {}
            }
        }
        Tm::Quant(_, _, _) => {}
        Tm::Witness(of, index) => {
            if let Tm::Quant(Quantifier::Forall, vs, _) = *of {
                assert(declared(sig, vs[index as int].sort));
                declared_is_in_the_table(sig, vs[index as int].sort);
            }
        }
    }
}

proof fn declared_is_in_the_table(sig: Sig, s: SortId)
    requires
        declared(sig, s),
    ensures
        0 <= s.at() < sig.sorts.len(),
{
}

/// What is in a round of the search is one of the signature's datatypes.
proof fn search_is_of_datatypes(sig: Sig, n: nat)
    ensures
        key_search(sig, n).subset_of(sig.constructors.dom()),
    decreases n,
{
    if n > 0 {
        let m = (n - 1) as nat;
        search_is_of_datatypes(sig, m);
        still_no_map_only_takes_out(sig, key_search(sig, m));
    }
}

/// A set of datatypes each of whose fields needs only the set stays through every round of the search.
proof fn closed_stays_in_the_search(sig: Sig, keys: Set<SortId>, n: nat)
    requires
        keys.subset_of(sig.constructors.dom()),
        forall|d: SortId, c: int, f: int|
            keys.contains(d) && 0 <= c < ctors_of(sig, d).len()
                && #[trigger] fields_of(sig, ctors_of(sig, d)[c]) is Some
                && 0 <= f < fields_of(sig, ctors_of(sig, d)[c])->0.len()
                ==> no_map_given(sig, keys, #[trigger] fields_of(sig, ctors_of(sig, d)[c])->0[f]),
    ensures
        keys.subset_of(key_search(sig, n)),
    decreases n,
{
    if n > 0 {
        let m = (n - 1) as nat;
        closed_stays_in_the_search(sig, keys, m);
        let before = key_search(sig, m);
        assert forall|d: SortId| keys.contains(d) implies #[trigger] key_search(sig, n).contains(d) by {
            assert(before.contains(d));
            assert forall|c: int, f: int|
                0 <= c < ctors_of(sig, d).len()
                    && #[trigger] fields_of(sig, ctors_of(sig, d)[c]) is Some
                    && 0 <= f < fields_of(sig, ctors_of(sig, d)[c])->0.len()
                implies no_map_given(sig, before, #[trigger] fields_of(sig, ctors_of(sig, d)[c])->0[f]) by {
                assert(no_map_given(sig, keys, fields_of(sig, ctors_of(sig, d)[c])->0[f]));
            }
            assert(still_no_map(sig, before).contains(d));
        }
    }
}

/// A sort that is a key stays one.
pub proof fn is_key_grows(sig: Sig, more: Sig, s: SortId)
    requires
        sig_grows(sig, more),
        is_key(sig, s),
        0 <= s.at() < sig.sorts.len(),
    ensures
        is_key(more, s),
{
    assert(more.sorts[s.at()] == sig.sorts[s.at()]);
    if sig.sorts[s.at()] is Datatype {
        let keys = key_datatypes(sig);
        let last = sig.constructors.dom().len();
        sig_key_search_settles(sig);
        search_is_of_datatypes(sig, last);
        assert(keys == key_search(sig, last));
        assert(still_no_map(sig, keys) == keys);
        assert(keys.subset_of(more.constructors.dom())) by {
            assert forall|d: SortId| keys.contains(d) implies more.constructors.dom().contains(d) by {
                assert(sig.constructors.dom().contains(d));
            }
        }
        assert forall|d: SortId, c: int, f: int|
            keys.contains(d) && 0 <= c < ctors_of(more, d).len()
                && #[trigger] fields_of(more, ctors_of(more, d)[c]) is Some
                && 0 <= f < fields_of(more, ctors_of(more, d)[c])->0.len()
            implies no_map_given(more, keys, #[trigger] fields_of(more, ctors_of(more, d)[c])->0[f]) by {
            assert(sig.constructors.dom().contains(d));
            assert(ctors_of(more, d) == ctors_of(sig, d));
            let name = ctors_of(sig, d)[c];
            assert(sig.constructors[d]@[c] == name);
            assert(sig.symbols.contains_key(name));
            assert(more.symbols[name] == sig.symbols[name]);
            assert(fields_of(more, name) == fields_of(sig, name));
            let field = fields_of(sig, name)->0[f];
            assert(still_no_map(sig, keys).contains(d));
            assert(no_map_given(sig, keys, fields_of(sig, ctors_of(sig, d)[c])->0[f]));
            assert(sig.symbols[name]->fields@[f] == field);
            assert(0 <= field.at() < sig.sorts.len());
            assert(more.sorts[field.at()] == sig.sorts[field.at()]);
            assert(sort_node_of(more, field) == sort_node_of(sig, field));
        }
        let most = more.constructors.dom().len();
        closed_stays_in_the_search(more, keys, most);
        sig_key_search_settles(more);
        assert(key_datatypes(more) == key_search(more, most));
        assert(key_search(more, most).contains(s));
    }
}

// ---- how Lean's search for keys ends ----

proof fn still_no_map_only_takes_out(sig: Sig, key_data: Set<SortId>)
    ensures
        still_no_map(sig, key_data).subset_of(key_data),
{
}

/// `stillNoMap` takes out at least one each round until it takes out none, and then it never takes out any.
proof fn sig_key_search_settles_from(sig: Sig, n: nat)
    requires
        n <= sig.constructors.dom().len(),
    ensures
        key_search(sig, n).len() + n <= sig.constructors.dom().len() || key_search(sig, n + 1) == key_search(sig, n),
    decreases n,
{
    if n > 0 {
        let m = (n - 1) as nat;
        sig_key_search_settles_from(sig, m);
        still_no_map_only_takes_out(sig, key_search(sig, m));
        vstd::set_lib::lemma_len_subset(key_search(sig, n), key_search(sig, m));
        if key_search(sig, n).len() == key_search(sig, m).len() {
            vstd::set_lib::lemma_subset_equality(key_search(sig, n), key_search(sig, m));
            assert(key_search(sig, n) == key_search(sig, m));
        }
        assert(key_search(sig, n + 1) == still_no_map(sig, key_search(sig, n)));
    }
}

/// `keySearch` has settled by its last round.
proof fn sig_key_search_settles(sig: Sig)
    ensures
        still_no_map(sig, key_search(sig, sig.constructors.dom().len())) == key_search(sig, sig.constructors.dom().len()),
{
    let last = sig.constructors.dom().len();
    sig_key_search_settles_from(sig, last);
    let found = key_search(sig, last);
    if found.len() == 0 {
        vstd::set_lib::lemma_set_empty_equivalency_len(found);
        assert(still_no_map(sig, found) =~= found);
    } else {
        assert(key_search(sig, last + 1) == still_no_map(sig, found));
    }
}
@*/

/*@
// ---- what an arena holds ----

/// A sort's name as a question wrote it, a constructor's or a selector's, and what a symbol reads as a list.
pub ghost enum SymbolView {
    Function { params: Seq<SortId>, result: SortId },
    Constructor { datatype: SortId, fields: Seq<SortId>, selectors: Seq<NameId> },
    Selector { datatype: SortId, constructor: NameId, field: SortId },
}

pub open spec fn symbol_view(symbol: Symbol) -> SymbolView {
    match symbol {
        Symbol::Function { params, result } => SymbolView::Function { params: params@, result },
        Symbol::Constructor { datatype, fields, selectors } => SymbolView::Constructor {
            datatype,
            fields: fields@,
            selectors: selectors@,
        },
        Symbol::Selector { datatype, constructor, field } => SymbolView::Selector { datatype, constructor, field },
    }
}

/// A map's sorts sit before it, so that a walk down a sort ends.
pub closed spec fn points_back(node: SortNode, place: int) -> bool {
    node matches SortNode::Array { index, element } ==> index.0 < place && element.0 < place
}

/// How many of these are still false.
spec fn left_to_see(seen: Seq<bool>) -> nat
    decreases seen.len(),
{
    if seen.len() == 0 {
        0
    } else {
        left_to_see(seen.drop_last()) + (if seen.last() { 0nat } else { 1nat })
    }
}

proof fn seeing_one_leaves_one_less(seen: Seq<bool>, at: int)
    requires
        0 <= at < seen.len(),
        !seen[at],
    ensures
        left_to_see(seen.update(at, true)) + 1 == left_to_see(seen),
    decreases seen.len(),
{
    let updated = seen.update(at, true);
    if at == seen.len() - 1 {
        assert(updated.drop_last() =~= seen.drop_last());
    } else {
        seeing_one_leaves_one_less(seen.drop_last(), at);
        assert(updated.drop_last() =~= seen.drop_last().update(at, true));
    }
}

/// rustc's derived order on what an arena's declarations are keyed by is a lawful one, and two strings that say one
/// text are one key, as C-12's trusted base holds of rustc. A map finds a name only by this.
pub open spec fn declarations_are_lawful() -> bool {
    &&& vstd::std_specs::btree::key_obeys_cmp_spec::<SortNode>()
    &&& vstd::std_specs::btree::key_obeys_cmp_spec::<String>()
    &&& vstd::std_specs::btree::key_obeys_cmp_spec::<&'static str>()
    &&& forall|one: String, other: String| #[trigger] one@ == #[trigger] other@ ==> one == other
    &&& forall|one: &str, other: &str| #[trigger] one@ == #[trigger] other@ ==> one == other
}
@*/

/*@
// ---- which names a datatype says ----

/// A name a declaration says: a constructor's, where `field` is below 0, or a selector's.
pub open spec fn name_said(declared: Seq<ConstructorDeclaration>, constructor: int, field: int) -> Name {
    if field < 0 {
        declared[constructor].name@
    } else {
        declared[constructor].fields@[field].selector@
    }
}

/// Whether a declaration says this name before it comes to that place.
pub open spec fn is_said_before(declared: Seq<ConstructorDeclaration>, constructor: int, field: int, upto: int, upto_field: int) -> bool {
    &&& 0 <= constructor < declared.len()
    &&& -1 <= field < declared[constructor].fields@.len()
    &&& constructor < upto || (constructor == upto && field < upto_field)
}

/// Whether a declaration says each name once, up to this place.
pub open spec fn says_once_before(declared: Seq<ConstructorDeclaration>, upto: int, upto_field: int) -> bool {
    forall|one: int, field: int, other: int, other_field: int|
        is_said_before(declared, one, field, upto, upto_field) && is_said_before(declared, other, other_field, upto, upto_field)
            && (one != other || field != other_field)
            ==> #[trigger] name_said(declared, one, field) != #[trigger] name_said(declared, other, other_field)
}

/// Whether a declaration says each name once, its constructors and its selectors together. cvc5 and Z3 refuse
/// one that doesn't, and `Signature` holds a field by its position, so it can't say that one selector reads two.
pub open spec fn says_each_name_once(declared: Seq<ConstructorDeclaration>) -> bool {
    says_once_before(declared, declared.len() as int, -1)
}

spec fn said_before(said: Set<Name>, declared: Seq<ConstructorDeclaration>, upto: int, upto_field: int) -> bool {
    forall|one: int, field: int| is_said_before(declared, one, field, upto, upto_field)
        ==> #[trigger] said.contains(name_said(declared, one, field))
}

proof fn past_a_constructor(said: Set<Name>, declared: Seq<ConstructorDeclaration>, at: int)
    requires
        0 <= at < declared.len(),
        said_before(said, declared, at, declared[at].fields@.len() as int),
        says_once_before(declared, at, declared[at].fields@.len() as int),
    ensures
        said_before(said, declared, at + 1, -1),
        says_once_before(declared, at + 1, -1),
{
    assert forall|one: int, field: int| is_said_before(declared, one, field, at + 1, -1)
        implies #[trigger] said.contains(name_said(declared, one, field)) by {
        assert(is_said_before(declared, one, field, at, declared[at].fields@.len() as int));
    }
    assert forall|one: int, field: int, other: int, other_field: int|
        is_said_before(declared, one, field, at + 1, -1) && is_said_before(declared, other, other_field, at + 1, -1)
            && (one != other || field != other_field)
        implies #[trigger] name_said(declared, one, field) != #[trigger] name_said(declared, other, other_field) by {
        assert(is_said_before(declared, one, field, at, declared[at].fields@.len() as int));
        assert(is_said_before(declared, other, other_field, at, declared[at].fields@.len() as int));
    }
}

proof fn a_new_name_is_said_once(said: Set<Name>, declared: Seq<ConstructorDeclaration>, upto: int, upto_field: int)
    requires
        0 <= upto < declared.len(),
        -1 <= upto_field < declared[upto].fields@.len(),
        said_before(said, declared, upto, upto_field),
        says_once_before(declared, upto, upto_field),
        !said.contains(name_said(declared, upto, upto_field)),
    ensures
        says_once_before(declared, upto, upto_field + 1),
{
    assert forall|one: int, field: int, other: int, other_field: int|
        is_said_before(declared, one, field, upto, upto_field + 1) && is_said_before(declared, other, other_field, upto, upto_field + 1)
            && (one != other || field != other_field)
        implies #[trigger] name_said(declared, one, field) != #[trigger] name_said(declared, other, other_field) by {
        if one == upto && field == upto_field {
            assert(is_said_before(declared, other, other_field, upto, upto_field));
            assert(said.contains(name_said(declared, other, other_field)));
        } else if other == upto && other_field == upto_field {
            assert(is_said_before(declared, one, field, upto, upto_field));
            assert(said.contains(name_said(declared, one, field)));
        } else {
            assert(is_said_before(declared, one, field, upto, upto_field));
            assert(is_said_before(declared, other, other_field, upto, upto_field));
        }
    }
}

proof fn one_constructor_is_said_once(declared: Seq<ConstructorDeclaration>, one: int, other: int)
    requires
        says_each_name_once(declared),
        0 <= one < other < declared.len(),
    ensures
        declared[one].name@ != declared[other].name@,
{
    assert(is_said_before(declared, one, -1, declared.len() as int, -1));
    assert(is_said_before(declared, other, -1, declared.len() as int, -1));
    assert(name_said(declared, one, -1) != name_said(declared, other, -1));
}

proof fn one_selector_is_said_once(declared: Seq<ConstructorDeclaration>, at: int, one: int, other: int)
    requires
        says_each_name_once(declared),
        0 <= at < declared.len(),
        0 <= one < other < declared[at].fields@.len(),
    ensures
        declared[at].fields@[one].selector@ != declared[at].fields@[other].selector@,
{
    assert(is_said_before(declared, at, one, declared.len() as int, -1));
    assert(is_said_before(declared, at, other, declared.len() as int, -1));
    assert(name_said(declared, at, one) != name_said(declared, at, other));
}

// ---- the maps that find names and sorts ----

/// Each text has one name, and the map finds it.
spec fn names_are_one_to_one_in(names: Seq<String>, ids: Map<String, NameId>) -> bool {
    &&& forall|at: int| 0 <= at < names.len() ==> #[trigger] ids.contains_key(names[at])
        && ids[names[at]] == NameId(at as usize)
    &&& forall|key: String| #[trigger] ids.contains_key(key) ==> {
        &&& ids[key].0 < names.len()
        &&& names[ids[key].0 as int] == key
    }
    &&& forall|one: int, other: int| 0 <= one < other < names.len()
        ==> #[trigger] names[one]@ != #[trigger] names[other]@
}

/// Each kind of sort has one id, and the map finds it.
spec fn sorts_are_one_to_one_in(sorts: Seq<SortNode>, ids: Map<SortNode, SortId>) -> bool {
    &&& forall|at: int| 0 <= at < sorts.len() ==> #[trigger] ids.contains_key(sorts[at])
        && ids[sorts[at]] == SortId(at as usize)
    &&& forall|node: SortNode| #[trigger] ids.contains_key(node) ==> {
        &&& ids[node].0 < sorts.len()
        &&& sorts[ids[node].0 as int] == node
    }
}

// ---- a walk over sorts ----

/// Whether a sort has been seen, or is still to be.
spec fn seen_or_waiting(seen: Seq<bool>, waiting: Seq<SortId>, sort: SortId) -> bool {
    (sort.0 < seen.len() && seen[sort.0 as int]) || waiting.contains(sort)
}

proof fn a_push_keeps(before: Seq<SortId>, pushed: SortId, element: SortId)
    requires
        before.contains(element),
    ensures
        before.push(pushed).contains(element),
{
    let at = choose|at: int| 0 <= at < before.len() && before[at] == element;
    assert(before.push(pushed)[at] == element);
}

/// What a pop leaves: what was waiting still is, or it was the one popped.
proof fn a_pop_keeps_what_waits(seen: Seq<bool>, before: Seq<SortId>, popped: SortId)
    requires
        before.len() > 0,
        before.last() == popped,
        popped.0 < seen.len(),
        seen[popped.0 as int],
    ensures
        forall|sort: SortId| seen_or_waiting(seen, before, sort) ==> #[trigger] seen_or_waiting(seen, before.drop_last(), sort),
{
    assert forall|sort: SortId| seen_or_waiting(seen, before, sort) implies #[trigger] seen_or_waiting(seen, before.drop_last(), sort) by {
        if before.contains(sort) && sort != popped {
            let at = choose|at: int| 0 <= at < before.len() && before[at] == sort;
            assert(before.drop_last()[at] == sort);
        }
    }
}

proof fn seeing_and_a_pop_keep_what_waits(seen: Seq<bool>, before: Seq<SortId>, popped: SortId)
    requires
        before.len() > 0,
        before.last() == popped,
        popped.0 < seen.len(),
    ensures
        forall|sort: SortId| seen_or_waiting(seen, before, sort)
            ==> #[trigger] seen_or_waiting(seen.update(popped.0 as int, true), before.drop_last(), sort),
{
    let now = seen.update(popped.0 as int, true);
    assert forall|sort: SortId| seen_or_waiting(seen, before, sort)
        implies #[trigger] seen_or_waiting(now, before.drop_last(), sort) by {
        if sort.0 < seen.len() && seen[sort.0 as int] {
            assert(now[sort.0 as int]);
        } else if sort == popped {
            assert(now[popped.0 as int]);
        } else {
            let at = choose|at: int| 0 <= at < before.len() && before[at] == sort;
            assert(before.drop_last()[at] == sort);
        }
    }
}
@*/

impl Symbol {
    /// Whether these say the same, field by field, as the derived `PartialEq` has it.
    fn same(&self, other: &Symbol) -> bool /*@ named same @*/
    /*@
        ensures
            same == (symbol_view(*self) == symbol_view(*other)),
    @*/ {
        match (self, other) {
            (
                Symbol::Function { params, result },
                Symbol::Function {
                    params: other_params,
                    result: other_result,
                },
            ) => same_list(params.as_slice(), other_params.as_slice()) && *result == *other_result,
            (
                Symbol::Constructor {
                    datatype,
                    fields,
                    selectors,
                },
                Symbol::Constructor {
                    datatype: other_datatype,
                    fields: other_fields,
                    selectors: other_selectors,
                },
            ) => {
                *datatype == *other_datatype
                    && same_list(fields.as_slice(), other_fields.as_slice())
                    && same_list(selectors.as_slice(), other_selectors.as_slice())
            }
            (
                Symbol::Selector {
                    datatype,
                    constructor,
                    field,
                },
                Symbol::Selector {
                    datatype: other_datatype,
                    constructor: other_constructor,
                    field: other_field,
                },
            ) => *datatype == *other_datatype && *constructor == *other_constructor && *field == *other_field,
            _ => false,
        }
    }
}

/// Whether two lists hold one list of sorts.
/// What can be asked whether it is another: an id of an arena, which is no more than its number.
trait OneOf: Sized {
    /// Whether this is that one.
    fn is_one_with(&self, other: &Self) -> bool /*@ named same @*/
    /*@
        ensures
            same == (*self == *other),
    @*/;
}

impl OneOf for SortId {
    fn is_one_with(&self, other: &Self) -> bool {
        *self == *other
    }
}

impl OneOf for NameId {
    fn is_one_with(&self, other: &Self) -> bool {
        *self == *other
    }
}

impl OneOf for TermId {
    fn is_one_with(&self, other: &Self) -> bool {
        *self == *other
    }
}

/// Whether two lists of ids are one list.
fn same_list<T: OneOf>(one: &[T], other: &[T]) -> bool /*@ named same @*/
/*@
    ensures
        same == (one@ == other@),
@*/ {
    if one.len() != other.len() {
        return false;
    }
    let mut at: usize = 0;
    while at < one.len()
    /*@
        invariant
            one@.len() == other@.len(),
            at <= one@.len(),
            forall|place: int| 0 <= place < at ==> #[trigger] one@[place] == other@[place],
        decreases one@.len() - at,
    @*/
    {
        let alike = match (one.get(at), other.get(at)) {
            (Some(mine), Some(theirs)) => mine.is_one_with(theirs),
            _ => false,
        };
        if !alike {
            return false;
        }
        at = at.saturating_add(1);
    }
    /*@ proof { assert(one@ =~= other@); } @*/
    true
}

impl Terms {
    /// An arena that holds Bool, Int, `true` and `false`, under the ids the constants above give them.
    fn starting(limits: WalkLimits) -> Self /*@ named fresh @*/
    /*@
        requires
            keys_are_lawful(),
            declarations_are_lawful(),
        ensures
            fresh.well(),
            fresh.ready(),
    @*/ {
        let mut entries = Vec::new();
        let mut sorts = Vec::new();
        let mut ids = Index::empty();
        let mut sort_ids = BTreeMap::new();
        entries.push(Entry {
            node: Node::Bool(true),
            sort: BOOL,
            free: Vec::new(),
            nodes: 1,
        });
        /*@ proof { assert(entries@.drop_last() =~= Seq::<Entry>::empty()); } @*/
        ids.add(printed(&Node::Bool(true)) /*@ , Ghost(entries@) @*/);
        entries.push(Entry {
            node: Node::Bool(false),
            sort: BOOL,
            free: Vec::new(),
            nodes: 1,
        });
        /*@ proof { assert(entries@.drop_last() =~= seq![entries@[0]]); } @*/
        ids.add(printed(&Node::Bool(false)) /*@ , Ghost(entries@) @*/);
        sorts.push(SortNode::Bool);
        sorts.push(SortNode::Int);
        sort_ids.insert(SortNode::Bool, BOOL);
        sort_ids.insert(SortNode::Int, INT);
        /*@ let ghost start = seq![Tm::Bool(true), Tm::Bool(false)]; @*/
        let fresh = Terms {
            entries,
            ids,
            sorts,
            sort_ids,
            names: Vec::new(),
            name_ids: BTreeMap::new(),
            symbols: BTreeMap::new(),
            constructors: BTreeMap::new(),
            limits,
            /*@ trees: Ghost(start), @*/
        };
        /*@
        proof {
            let trees = fresh.trees@;
            assert forall|x: V| #[trigger] has_free(x, trees[0]) == names_var(trees, seq![], x) by {}
            assert forall|x: V| #[trigger] has_free(x, trees[1]) == names_var(trees, seq![], x) by {}
            assert(fresh.entries@[0].free@ =~= seq![]);
            assert(fresh.entries@[1].free@ =~= seq![]);
            assert(trees[0] != trees[1]);
            assert forall|at: int| 0 <= at < fresh.entries@.len()
                implies entry_right(trees, fresh.sig(), #[trigger] fresh.entries@[at], at) by {
                assert(at == 0 || at == 1);
            }
            assert(fresh.names@ =~= Seq::<String>::empty());
            assert(fresh.sorts@ =~= seq![SortNode::Bool, SortNode::Int]);
            assert forall|node: SortNode| #[trigger] fresh.sort_ids@.contains_key(node)
                implies fresh.sort_ids@[node].0 < fresh.sorts@.len() && fresh.sorts@[fresh.sort_ids@[node].0 as int] == node by {
                assert(node == SortNode::Bool || node == SortNode::Int);
            }
            assert forall|i: int, j: int| 0 <= i < trees.len() && 0 <= j < trees.len() && #[trigger] trees[i] == #[trigger] trees[j]
                implies i == j by {
                assert(i == 0 || i == 1);
                assert(j == 0 || j == 1);
            }
        }
        @*/
        fresh
    }

    /// All the levels a walk over a term may go down.
    pub fn depth(&self) -> DepthLeft {
        DepthLeft::of(self.limits.recursion)
    }

    /// How many monomials a polynomial of a proof step may have.
    pub fn monomials(&self) -> Limit<Count> {
        self.limits.monomials
    }

    /// Whether a map in this arena is keyed by this sort, which it can be only if this sort is a key.
    pub fn keys_a_map(&self, sort: SortId) -> bool /*@ named keys @*/
    /*@
        requires
            self.well(),
        ensures
            keys ==> is_key(self.sig(), sort),
    @*/ {
        let mut at: usize = 0;
        while at < self.sorts.len()
        /*@
            invariant
                self.well(),
                0 <= at <= self.sorts@.len(),
            decreases self.sorts@.len() - at,
        @*/
        {
            let Some(node) = self.sorts.as_slice().get(at) else {
                return false;
            };
            let keyed = match node {
                SortNode::Array { index, .. } => *index == sort,
                SortNode::Bool | SortNode::Int | SortNode::Declared(_) | SortNode::Datatype(_) => false,
            };
            if keyed {
                /*@
                proof {
                    assert(sig_right(self.sig()));
                    assert(self.sig().sorts[at as int] == self.sorts@[at as int]);
                }
                @*/
                return true;
            }
            at = at.saturating_add(1);
        }
        false
    }

    // ---- reading a term ----

    fn entry(&self, term: TermId) -> Result<&Entry, TermError> /*@ named found @*/
    /*@
        requires
            self.well(),
        ensures
            match found {
                Ok(entry) => self.holds(term) && *entry == self.entries@[term.at()],
                Err(_) => !self.holds(term),
            },
    @*/ {
        match self.entries.as_slice().get(term.0) {
            Some(entry) => Ok(entry),
            None => Err(TermError::NotInThisArena),
        }
    }

    /// What a term is.
    pub fn node(&self, term: TermId) -> Result<&Node, TermError> /*@ named read @*/
    /*@
        requires
            self.well(),
        ensures
            match read {
                Ok(node) => self.holds(term) && self.tm(term) == self.lift(*node) && self.parts_held(*node)
                    && *node == self.node_at(term),
                Err(_) => !self.holds(term),
            },
    @*/ {
        let entry = self.entry(term)?;
        /*@
        proof {
            assert(entry_right(self.trees@, self.sig(), self.entries@[term.at()], term.at()));
            self.lemma_lift_is_lifted(entry.node);
            self.lemma_parts_held(entry.node, term.at());
        }
        @*/
        Ok(&entry.node)
    }

    /// A term's sort.
    pub fn sort_of(&self, term: TermId) -> Result<SortId, TermError> /*@ named read @*/
    /*@
        requires
            self.well(),
        ensures
            match read {
                Ok(sort) => self.holds(term) && sort_of(self.sig(), self.tm(term)) == Some(sort),
                Err(_) => !self.holds(term),
            },
    @*/ {
        let entry = self.entry(term)?;
        /*@ proof { assert(entry_right(self.trees@, self.sig(), self.entries@[term.at()], term.at())); } @*/
        Ok(entry.sort)
    }

    /// A term's free variables, sorted.
    pub fn free_vars(&self, term: TermId) -> Result<&[TermId], TermError> /*@ named read @*/
    /*@
        requires
            self.well(),
        ensures
            match read {
                Ok(free) => self.holds(term) && self.frees_are(free@, self.tm(term)),
                Err(_) => !self.holds(term),
            },
    @*/ {
        let entry = self.entry(term)?;
        /*@
        proof {
            assert(entry_right(self.trees@, self.sig(), self.entries@[term.at()], term.at()));
            self.lemma_frees_are(entry.free@, self.tm(term), term.at() + 1);
        }
        @*/
        Ok(entry.free.as_slice())
    }

    /// Whether this variable is free in this term.
    pub fn is_free_in(&self, var: TermId, term: TermId) -> Result<bool, TermError> /*@ named read @*/
    /*@
        requires
            self.well(),
            self.holds(var),
        ensures
            read matches Ok(found) ==> self.holds(term)
                && (found ==> self.tm(var) is Var)
                && (self.tm(var) is Var ==> found == has_free(self.tm(var)->Var_0, self.tm(term))),
    @*/ {
        let free = self.free_vars(term)?;
        let mut low: usize = 0;
        let mut high: usize = free.len();
        while low < high
        /*@
            invariant
                0 <= low <= high <= free@.len(),
                self.well(),
                self.holds(var),
                self.holds(term),
                self.frees_are(free@, self.tm(term)),
                forall|k: int| 0 <= k < low ==> #[trigger] free@[k].at() < var.at(),
                forall|k: int| high <= k < free@.len() ==> #[trigger] free@[k].at() > var.at(),
            decreases high - low,
        @*/
        {
            let middle = low.saturating_add(high.saturating_sub(low) / 2);
            if id_at(free, middle).0 == var.0 {
                /*@
                proof {
                    assert(free@[middle as int] == var);
                    assert(self.tm(var) is Var);
                    assert(names_var(self.trees@, free@, self.tm(var)->Var_0));
                }
                @*/
                return Ok(true);
            } else if id_at(free, middle).0 < var.0 {
                low = middle.saturating_add(1);
            } else {
                high = middle;
            }
        }
        /*@
        proof {
            if self.tm(var) is Var && has_free(self.tm(var)->Var_0, self.tm(term)) {
                let k = choose|k: int| 0 <= k < free@.len() && self.trees@[#[trigger] free@[k].at()] == Tm::Var(self.tm(var)->Var_0);
                assert(self.tm(free@[k]) == self.tm(var));
                self.lemma_one_tree_one_id(free@[k], var);
            }
        }
        @*/
        Ok(false)
    }

    /// The arguments of `term` if it is this operator.
    pub fn op_args(&self, term: TermId, op: Op) -> Result<Option<&[TermId]>, TermError> /*@ named read @*/
    /*@
        requires
            self.well(),
        ensures
            match read {
                Ok(Some(args)) => self.holds(term) && self.all_held(args@)
                    && self.tm(term) == Tm::App(Head::Op(op), self.tms(args@))
                    && forall|k: int| 0 <= k < args@.len() ==> 0 <= #[trigger] args@[k].at() < term.at(),
                Ok(None) => self.holds(term) && !(self.tm(term) is App && self.tm(term)->App_0 == Head::Op(op)),
                Err(_) => !self.holds(term),
            },
    @*/ {
        let Node::Op { op: found, args } = self.node(term)? else {
            return Ok(None);
        };
        /*@ proof { assert(entry_right(self.trees@, self.sig(), self.entries@[term.at()], term.at())); } @*/
        if *found == op {
            Ok(Some(args.as_slice()))
        } else {
            Ok(None)
        }
    }

    /// The two sides of `term` if it is an equality.
    pub fn eq_sides(&self, term: TermId) -> Result<Option<(TermId, TermId)>, TermError> /*@ named read @*/
    /*@
        requires
            self.well(),
        ensures
            match read {
                Ok(Some((left, right))) => self.holds(term) && self.holds(left) && self.holds(right)
                    && self.tm(term) == tm_eq(self.tm(left), self.tm(right)),
                Ok(None) => self.holds(term) && !exists|a: Tm, b: Tm| self.tm(term) == #[trigger] tm_eq(a, b),
                Err(_) => !self.holds(term),
            },
    @*/ {
        let Some(args) = self.op_args(term, Op::Eq)? else {
            return Ok(None);
        };
        let [left, right] = args else {
            /*@ proof { assert(self.tms(args@).len() == args@.len()); } @*/
            return Ok(None);
        };
        /*@ proof { assert(self.tms(args@) =~= seq![self.tm(args@[0]), self.tm(args@[1])]); } @*/
        Ok(Some((*left, *right)))
    }

    /// The term under a `not`, if `term` is one.
    pub fn negated(&self, term: TermId) -> Result<Option<TermId>, TermError> /*@ named read @*/
    /*@
        requires
            self.well(),
        ensures
            match read {
                Ok(Some(under)) => self.holds(term) && self.holds(under) && self.tm(term) == tm_not(self.tm(under)),
                Ok(None) => self.holds(term) && !exists|a: Tm| self.tm(term) == #[trigger] tm_not(a),
                Err(_) => !self.holds(term),
            },
    @*/ {
        let Some(args) = self.op_args(term, Op::Not)? else {
            return Ok(None);
        };
        let [under] = args else {
            /*@ proof { assert(self.tms(args@).len() == args@.len()); } @*/
            return Ok(None);
        };
        /*@ proof { assert(self.tms(args@) =~= seq![self.tm(args@[0])]); } @*/
        Ok(Some(*under))
    }

    // ---- building a term ----

    /// The term for this node, which is new or the one already held.
    fn intern(&mut self, node: Node, sort: SortId, free: Vec<TermId>, nodes: u64) -> TermId /*@ named id @*/
    /*@
        requires
            old(self).well(),
            parts_below(node, old(self).entries@.len() as int),
            binds_vars(old(self).trees@, node),
            sort_of(old(self).sig(), lifted(old(self).trees@, node)) == Some(sort),
            frees_match(old(self).trees@, free@, lifted(old(self).trees@, node), old(self).entries@.len() as int),
        ensures
            final(self).well(),
            old(self).keeps(final(self)),
            final(self).holds(id),
            final(self).tm(id) == lifted(old(self).trees@, node),
    @*/ {
        let print = printed(&node);
        if let Some(at) = self.ids.find(print, &node, self.entries.as_slice()) {
            /*@
            proof {
                assert(self.entries@[at as int].node == node);
                assert(entry_right(self.trees@, self.sig(), self.entries@[at as int], at as int));
            }
            @*/
            return TermId(at);
        }
        /*@ let ghost before = self.trees@; let ghost n = before.len() as int; let ghost tree = lifted(before, node); let ghost sig = self.sig(); @*/
        /*@ let ghost entries_before = self.entries@; let ghost made = node; @*/
        let id = TermId(self.entries.len());
        self.entries.push(Entry {
            node,
            sort,
            free,
            nodes,
        });
        /*@ proof { assert(self.entries@.drop_last() =~= entries_before); } @*/
        self.ids.add(print /*@ , Ghost(self.entries@) @*/);
        /*@
        proof {
            let node = made;
            self.trees = Ghost(before.push(tree));
            let trees = self.trees@;
            assert forall|i: int| 0 <= i < before.len() implies trees[i] == before[i] by {}
            assert(trees[n] == tree);
            lemma_lifted_grows(before, trees, node, n);
            assert forall|at: int| 0 <= at < self.entries@.len()
                implies entry_right(trees, sig, #[trigger] self.entries@[at], at) by {
                if at < n {
                    assert(self.entries@[at] == entries_before[at]);
                    assert(entry_right(before, sig, entries_before[at], at));
                    lemma_lifted_grows(before, trees, entries_before[at].node, at);
                    lemma_frees_grow(before, trees, entries_before[at].free@, before[at], at + 1);
                } else {
                    assert(self.entries@[at].free@ == free@);
                    lemma_frees_grow(before, trees, free@, tree, n);
                    assert(ids_below(free@, n + 1));
                }
            }
            assert forall|i: int, j: int| 0 <= i < trees.len() && 0 <= j < trees.len() && #[trigger] trees[i] == #[trigger] trees[j]
                implies i == j by {
                if i < n && j == n || i == n && j < n {
                    let k = if i < n { i } else { j };
                    assert(trees[k] == before[k]);
                    assert(entry_right(before, sig, entries_before[k], k));
                    assert(lifted(before, entries_before[k].node) == tree);
                    lemma_lifted_below(entries_before[k].node, k, n);
                    lemma_lifted_tells_nodes_apart(before, entries_before[k].node, node);
                    assert(entries_before[k].node == node) by {
                        lemma_same_is_equal(entries_before[k].node, node);
                    }
                    assert(false);
                }
            }
            assert(self.sig() == sig);
        }
        @*/
        id
    }

    /// The nodes of a term over these parts, written out in full, if a term that size may exist.
    fn nodes_over(&self, parts: &[TermId]) -> Result<u64, TermError> /*@ named count @*/
    /*@
        requires
            self.well(),
        ensures
            count is Ok ==> self.all_held(parts@),
            count matches Err(why) ==> !self.all_held(parts@) || why is Limit,
    @*/ {
        let mut nodes: u64 = 1;
        let mut at: usize = 0;
        while at < parts.len()
        /*@
            invariant
                self.well(),
                0 <= at <= parts@.len(),
                forall|k: int| 0 <= k < at ==> self.holds(#[trigger] parts@[k]),
            decreases parts@.len() - at,
        @*/
        {
            nodes = nodes.saturating_add(self.entry(id_at(parts, at))?.nodes);
            at = at.saturating_add(1);
        }
        self.limits.nodes.within(Count(nodes))?;
        Ok(nodes)
    }

    /// The free variables of terms taken together, sorted.
    fn free_of(&self, terms: &[TermId]) -> Result<Vec<TermId>, TermError> /*@ named out @*/
    /*@
        requires
            self.well(),
        ensures
            out matches Ok(free) ==> self.all_held(terms@) && self.frees_are_list(free@, self.tms(terms@)),
            out is Err ==> !self.all_held(terms@),
    @*/ {
        let mut free: Vec<TermId> = Vec::new();
        let mut at: usize = 0;
        /*@ proof { assert(self.frees_are_list(free@, self.tms(terms@.take(0)))); } @*/
        while at < terms.len()
        /*@
            invariant
                self.well(),
                0 <= at <= terms@.len(),
                forall|k: int| 0 <= k < at ==> self.holds(#[trigger] terms@[k]),
                self.frees_are_list(free@, self.tms(terms@.take(at as int))),
            decreases terms@.len() - at,
        @*/
        {
            let next = self.free_vars(id_at(terms, at))?;
            let joined = merged(free.as_slice(), next);
            /*@
            proof {
                let before = self.tms(terms@.take(at as int));
                let after = self.tms(terms@.take(at as int + 1));
                assert(after =~= before.push(self.tm(terms@[at as int])));
                assert forall|k: int| 0 <= k < joined@.len() implies #[trigger] joined@[k].at() >= 0 && self.holds(joined@[k]) && self.tm(joined@[k]) is Var by {
                    assert(joined@.contains(joined@[k]));
                    if free@.contains(joined@[k]) {
                        let p = choose|p: int| 0 <= p < free@.len() && free@[p] == joined@[k];
                        assert(self.holds(free@[p]) && self.tm(free@[p]) is Var);
                    } else {
                        let p = choose|p: int| 0 <= p < next@.len() && next@[p] == joined@[k];
                        assert(self.holds(next@[p]) && self.tm(next@[p]) is Var);
                    }
                }
                assert forall|x: V| self.names_free(joined@, x) == (exists|i: int| 0 <= i < after.len() && #[trigger] has_free(x, after[i])) by {
                    if self.names_free(joined@, x) {
                        let k = choose|k: int| 0 <= k < joined@.len() && self.tm(#[trigger] joined@[k]) == Tm::Var(x);
                        assert(joined@.contains(joined@[k]));
                        if free@.contains(joined@[k]) {
                            let p = choose|p: int| 0 <= p < free@.len() && free@[p] == joined@[k];
                            assert(self.names_free(free@, x));
                            let i = choose|i: int| 0 <= i < before.len() && #[trigger] has_free(x, before[i]);
                            assert(after[i] == before[i]);
                        } else {
                            let p = choose|p: int| 0 <= p < next@.len() && next@[p] == joined@[k];
                            assert(self.names_free(next@, x));
                            assert(has_free(x, after[before.len() as int]));
                        }
                    }
                    if exists|i: int| 0 <= i < after.len() && #[trigger] has_free(x, after[i]) {
                        let i = choose|i: int| 0 <= i < after.len() && #[trigger] has_free(x, after[i]);
                        if i < before.len() {
                            assert(before[i] == after[i]);
                            assert(self.names_free(free@, x));
                            let k = choose|k: int| 0 <= k < free@.len() && self.tm(#[trigger] free@[k]) == Tm::Var(x);
                            assert(free@.contains(free@[k]));
                            assert(joined@.contains(free@[k]));
                            let p = choose|p: int| 0 <= p < joined@.len() && joined@[p] == free@[k];
                            assert(self.tm(joined@[p]) == Tm::Var(x));
                        } else {
                            assert(after[i] == self.tm(terms@[at as int]));
                            assert(self.names_free(next@, x));
                            let k = choose|k: int| 0 <= k < next@.len() && self.tm(#[trigger] next@[k]) == Tm::Var(x);
                            assert(next@.contains(next@[k]));
                            assert(joined@.contains(next@[k]));
                            let p = choose|p: int| 0 <= p < joined@.len() && joined@[p] == next@[k];
                            assert(self.tm(joined@[p]) == Tm::Var(x));
                        }
                    }
                }
            }
            @*/
            free = joined;
            at = at.saturating_add(1);
        }
        /*@ proof { assert(terms@.take(terms@.len() as int) =~= terms@); } @*/
        Ok(free)
    }

    /// `true` or `false`.
    pub fn truth(&self, value: bool) -> TermId /*@ named made @*/
    /*@
        requires
            self.well(),
        ensures
            self.holds(made),
            self.tm(made) == Tm::Bool(value),
    @*/ {
        /*@ proof { self.lemma_truths(); } @*/
        if value { TRUE } else { FALSE }
    }

    /// An integer literal.
    pub fn int(&mut self, value: i128) -> TermId /*@ named made @*/
    /*@
        requires
            old(self).well(),
        ensures
            final(self).well(),
            old(self).keeps(final(self)),
            final(self).holds(made),
            final(self).tm(made) == Tm::Int(value as int),
    @*/ {
        /*@
        proof {
            let tree = Tm::Int(value as int);
            assert forall|x: V| #[trigger] has_free(x, tree) == names_var(self.trees@, seq![], x) by {}
        }
        @*/
        let free: Vec<TermId> = Vec::new();
        /*@ proof { assert(free@ =~= seq![]); } @*/
        self.intern(Node::Int(value), INT, free, 1)
    }

    /// An operator applied to its arguments, if their sorts fit it.
    pub fn op(&mut self, op: Op, args: Vec<TermId>) -> Result<TermId, TermError> /*@ named made @*/
    /*@
        requires
            old(self).well(),
        ensures
            final(self).well(),
            old(self).keeps(final(self)),
            made matches Ok(id) ==> final(self).holds(id) && old(self).all_held(args@)
                && final(self).tm(id) == Tm::App(Head::Op(op), old(self).tms(args@)),
            made matches Err(why) ==> *final(self) == *old(self) && (
                !old(self).all_held(args@)
                || sort_of(old(self).sig(), Tm::App(Head::Op(op), old(self).tms(args@))) is None
                || why is Limit
            ),
    @*/ {
        let sort = self.op_sort(op, args.as_slice())?;
        let free = self.free_of(args.as_slice())?;
        let nodes = self.nodes_over(args.as_slice())?;
        /*@
        proof {
            self.lemma_new_app(Head::Op(op), args@, free@);
            self.lemma_tms_are_trees_at(args@);
            assert(parts_below(Node::Op { op, args }, self.entries@.len() as int));
        }
        @*/
        Ok(self.intern(Node::Op { op, args }, sort, free, nodes))
    }

    fn all_of_sort(&self, args: &[TermId], sort: SortId) -> Result<bool, TermError> /*@ named all @*/
    /*@
        requires
            self.well(),
        ensures
            all matches Ok(true) ==> self.all_held(args@) && forall|k: int| 0 <= k < args@.len()
                ==> sort_of(self.sig(), self.tm(#[trigger] args@[k])) == Some(sort),
            all matches Ok(false) ==> exists|k: int| 0 <= k < args@.len() && self.holds(#[trigger] args@[k])
                && sort_of(self.sig(), self.tm(args@[k])) != Some(sort),
            all is Err ==> !self.all_held(args@),
    @*/ {
        let mut at: usize = 0;
        while at < args.len()
        /*@
            invariant
                self.well(),
                0 <= at <= args@.len(),
                forall|k: int| 0 <= k < at ==> self.holds(#[trigger] args@[k]) && sort_of(self.sig(), self.tm(args@[k])) == Some(sort),
            decreases args@.len() - at,
        @*/
        {
            if self.sort_of(id_at(args, at))? != sort {
                /*@ proof { assert(self.holds(args@[at as int])); } @*/
                return Ok(false);
            }
            at = at.saturating_add(1);
        }
        Ok(true)
    }

    /*@
    /// What it takes for an operator to have a sort on these: each has a sort, and the operator's rule takes those.
    proof fn a_sorted_op_says(&self, head: Head, args: Seq<TermId>)
        requires
            self.all_held(args),
            sort_of(self.sig(), Tm::App(head, self.tms(args))) is Some,
        ensures
            sorts_of(self.sig(), self.tms(args)) is Some,
            sorts_of(self.sig(), self.tms(args))->Some_0.len() == args.len(),
            forall|k: int| 0 <= k < args.len()
                ==> sort_of(self.sig(), self.tm(#[trigger] args[k])) == Some(sorts_of(self.sig(), self.tms(args))->Some_0[k]),
            result_sort(self.sig(), head, sorts_of(self.sig(), self.tms(args))->Some_0) is Some,
    {
        let ts = self.tms(args);
        lemma_sorts_of_each(self.sig(), ts);
        assert forall|k: int| 0 <= k < args.len()
            implies sort_of(self.sig(), self.tm(#[trigger] args[k])) == Some(sorts_of(self.sig(), ts)->Some_0[k]) by {
            assert(ts[k] == self.tm(args[k]));
        }
    }
    @*/

    fn op_sort(&self, op: Op, args: &[TermId]) -> Result<SortId, TermError> /*@ named found @*/
    /*@
        requires
            self.well(),
        ensures
            found matches Ok(sort) ==> self.all_held(args@)
                && sort_of(self.sig(), Tm::App(Head::Op(op), self.tms(args@))) == Some(sort),
            found is Err ==> !self.all_held(args@) || sort_of(self.sig(), Tm::App(Head::Op(op), self.tms(args@))) is None,
    @*/ {
        /*@
        let ghost sig = self.sig();
        let ghost ts = self.tms(args@);
        let ghost sorted = self.all_held(args@) && sort_of(sig, Tm::App(Head::Op(op), ts)) is Some;
        let ghost tys = sorts_of(sig, ts)->Some_0;
        proof {
            self.lemma_right_arena();
            if sorted {
                self.a_sorted_op_says(Head::Op(op), args@);
            }
        }
        @*/
        let illsorted = TermError::IllSorted;
        match op {
            Op::Not | Op::Neg => {
                let sort = if op == Op::Not { BOOL } else { INT };
                let [_] = args else {
                    return Err(illsorted);
                };
                if self.all_of_sort(args, sort)? {
                    /*@ proof { self.lemma_all_sorted(args@, sort); } @*/
                    Ok(sort)
                } else {
                    /*@ proof { if sorted { assert(tys =~= seq![sort]); assert(args@.len() == 1); } } @*/
                    Err(illsorted)
                }
            }
            Op::Implies | Op::Xor | Op::Sub | Op::Lt | Op::Le | Op::Gt | Op::Ge => {
                let is_logic = op == Op::Implies || op == Op::Xor;
                let sort = if is_logic { BOOL } else { INT };
                let [_, _] = args else {
                    return Err(illsorted);
                };
                if self.all_of_sort(args, sort)? {
                    /*@ proof { self.lemma_all_sorted(args@, sort); } @*/
                    Ok(if is_logic || op != Op::Sub { BOOL } else { INT })
                } else {
                    /*@ proof { if sorted { assert(tys =~= seq![sort, sort]); } } @*/
                    Err(illsorted)
                }
            }
            Op::And | Op::Or | Op::Add | Op::Mul => {
                let sort = if op == Op::And || op == Op::Or { BOOL } else { INT };
                if !args.is_empty() && self.all_of_sort(args, sort)? {
                    /*@ proof { self.lemma_all_sorted(args@, sort); } @*/
                    Ok(sort)
                } else {
                    Err(illsorted)
                }
            }
            Op::Eq => {
                let [left, right] = args else {
                    return Err(illsorted);
                };
                /*@ proof { assert(args@[0] == *left); assert(args@[1] == *right); } @*/
                let left = self.sort_of(*left)?;
                let right = self.sort_of(*right)?;
                if left == right {
                    /*@ proof { self.lemma_sorted_list(args@, seq![left, right]); } @*/
                    Ok(BOOL)
                } else {
                    Err(illsorted)
                }
            }
            Op::Distinct => {
                if args.len() <= 1 {
                    return Err(illsorted);
                }
                let first = self.sort_of(id_at(args, 0))?;
                if self.all_of_sort(args, first)? {
                    /*@ proof { self.lemma_all_sorted(args@, first); } @*/
                    Ok(BOOL)
                } else {
                    /*@ proof { if sorted { assert(tys[0] == first); } } @*/
                    Err(illsorted)
                }
            }
            Op::Ite => {
                let [condition, then, otherwise] = args else {
                    return Err(illsorted);
                };
                /*@ proof { assert(args@[0] == *condition); assert(args@[1] == *then); assert(args@[2] == *otherwise); } @*/
                let sort = self.sort_of(*then)?;
                if self.sort_of(*condition)? == BOOL && self.sort_of(*otherwise)? == sort {
                    /*@ proof { self.lemma_sorted_list(args@, seq![BOOL, sort, sort]); } @*/
                    Ok(sort)
                } else {
                    Err(illsorted)
                }
            }
            Op::Select => {
                let [array, index] = args else {
                    return Err(illsorted);
                };
                /*@ proof { assert(args@[0] == *array); assert(args@[1] == *index); } @*/
                let array = self.sort_of(*array)?;
                let SortNode::Array {
                    index: index_sort,
                    element,
                } = self.sort_node(array)?
                else {
                    return Err(illsorted);
                };
                if self.sort_of(*index)? == *index_sort {
                    /*@ proof { self.lemma_sorted_list(args@, seq![array, *index_sort]); self.lemma_array_keyed(array); } @*/
                    Ok(*element)
                } else {
                    Err(illsorted)
                }
            }
            Op::Store => {
                let [array, index, value] = args else {
                    return Err(illsorted);
                };
                /*@ proof { assert(args@[0] == *array); assert(args@[1] == *index); assert(args@[2] == *value); } @*/
                let array = self.sort_of(*array)?;
                let SortNode::Array {
                    index: index_sort,
                    element,
                } = self.sort_node(array)?
                else {
                    return Err(illsorted);
                };
                if self.sort_of(*index)? == *index_sort && self.sort_of(*value)? == *element {
                    /*@ proof { self.lemma_sorted_list(args@, seq![array, *index_sort, *element]); self.lemma_array_keyed(array); } @*/
                    Ok(array)
                } else {
                    Err(illsorted)
                }
            }
        }
    }

    /// What a sort is.
    pub fn sort_node(&self, sort: SortId) -> Result<&SortNode, TermError> /*@ named read @*/
    /*@
        ensures
            match read {
                Ok(node) => sort_node_of(self.sig(), sort) == Some(*node),
                Err(why) => sort_node_of(self.sig(), sort) is None && why is NotInThisArena,
            },
    @*/ {
        match self.sorts.as_slice().get(sort.0) {
            Some(node) => Ok(node),
            None => Err(TermError::NotInThisArena),
        }
    }

    /// `not`, a common enough case to save a call's vector.
    pub fn not(&mut self, term: TermId) -> Result<TermId, TermError> /*@ named made @*/
    /*@
        requires
            old(self).well(),
        ensures
            final(self).well(),
            old(self).keeps(final(self)),
            made matches Ok(id) ==> final(self).holds(id) && old(self).holds(term)
                && final(self).tm(id) == tm_not(old(self).tm(term)),
    @*/ {
        let args = Self::list_of(&[term]);
        /*@ proof { assert(old(self).tms(args@) =~= seq![old(self).tm(term)]); assert(args@[0] == term); } @*/
        self.op(Op::Not, args)
    }

    /// `=`, likewise.
    pub fn equals(&mut self, left: TermId, right: TermId) -> Result<TermId, TermError> /*@ named made @*/
    /*@
        requires
            old(self).well(),
        ensures
            final(self).well(),
            old(self).keeps(final(self)),
            made matches Ok(id) ==> final(self).holds(id) && old(self).holds(left) && old(self).holds(right)
                && final(self).tm(id) == tm_eq(old(self).tm(left), old(self).tm(right)),
    @*/ {
        let args = Self::list_of(&[left, right]);
        /*@ proof { assert(old(self).tms(args@) =~= seq![old(self).tm(left), old(self).tm(right)]); assert(args@[0] == left); assert(args@[1] == right); } @*/
        self.op(Op::Eq, args)
    }

    /// What a declared name is.
    pub fn symbol(&self, name: NameId) -> Option<&Symbol> /*@ named found @*/
    /*@
        ensures
            match found {
                Some(symbol) => self.sig().symbols.contains_key(name) && self.sig().symbols[name] == *symbol,
                None => !self.sig().symbols.contains_key(name),
            },
    @*/ {
        /*@ proof { name_ids_are_ordered(); } @*/
        self.symbols.get(&name)
    }

    /// The constructors of a datatype, in their declared order.
    pub fn constructors_of(&self, datatype: SortId) -> Option<&[NameId]> /*@ named found @*/
    /*@
        ensures
            match found {
                Some(names) => self.sig().constructors.contains_key(datatype) && ctors_of(self.sig(), datatype) == names@,
                None => !self.sig().constructors.contains_key(datatype),
            },
    @*/ {
        /*@ proof { sort_ids_are_ordered(); } @*/
        match self.constructors.get(&datatype) {
            Some(names) => Some(names.as_slice()),
            None => None,
        }
    }

    /// A declared name applied to its arguments, if their sorts fit it.
    pub fn call(&mut self, symbol: NameId, args: Vec<TermId>) -> Result<TermId, TermError> /*@ named made @*/
    /*@
        requires
            old(self).well(),
        ensures
            final(self).well(),
            old(self).keeps(final(self)),
            made matches Ok(id) ==> final(self).holds(id) && old(self).all_held(args@)
                && final(self).tm(id) == Tm::App(Head::Symbol(symbol), old(self).tms(args@)),
            made matches Err(why) ==> *final(self) == *old(self) && (
                !old(self).all_held(args@)
                || sort_of(old(self).sig(), Tm::App(Head::Symbol(symbol), old(self).tms(args@))) is None
                || why is Limit
            ),
    @*/ {
        /*@ let ghost sorted = old(self).all_held(args@) && sort_of(old(self).sig(), Tm::App(Head::Symbol(symbol), old(self).tms(args@))) is Some; @*/
        /*@ proof { if sorted { old(self).a_sorted_op_says(Head::Symbol(symbol), args@); } } @*/
        let sort = match self.symbol(symbol) {
            None => return Err(TermError::UnknownName),
            Some(Symbol::Function { params, result }) => {
                self.params_fit(params.as_slice(), args.as_slice())?;
                /*@ proof { assert(params@ =~= params@); } @*/
                *result
            }
            Some(Symbol::Constructor { datatype, fields, .. }) => {
                self.params_fit(fields.as_slice(), args.as_slice())?;
                *datatype
            }
            Some(Symbol::Selector { datatype, field, .. }) => {
                if args.len() != 1 {
                    return Err(TermError::IllSorted);
                }
                if self.sort_of(id_at(args.as_slice(), 0))? != *datatype {
                    /*@ proof { if sorted { assert(sorts_of(self.sig(), self.tms(args@))->Some_0 =~= seq![*datatype]); assert(sorts_of(self.sig(), self.tms(args@))->Some_0[0] == *datatype); } } @*/
                    return Err(TermError::IllSorted);
                }
                /*@ proof { self.lemma_sorted_list(args@, seq![*datatype]); } @*/
                *field
            }
        };
        let free = self.free_of(args.as_slice())?;
        let nodes = self.nodes_over(args.as_slice())?;
        /*@
        proof {
            self.lemma_new_app(Head::Symbol(symbol), args@, free@);
            self.lemma_tms_are_trees_at(args@);
            assert(parts_below(Node::Call { symbol, args }, self.entries@.len() as int));
            self.lemma_call_sorted(symbol, args@, sort);
        }
        @*/
        Ok(self.intern(Node::Call { symbol, args }, sort, free, nodes))
    }

    fn params_fit(&self, params: &[SortId], args: &[TermId]) -> Result<(), TermError> /*@ named fit @*/
    /*@
        requires
            self.well(),
        ensures
            fit is Ok ==> self.all_held(args@) && params@.len() == args@.len()
                && sorts_of(self.sig(), self.tms(args@)) == Some(params@),
            fit is Err ==> !self.all_held(args@) || sorts_of(self.sig(), self.tms(args@)) != Some(params@),
    @*/ {
        /*@ proof { lemma_sorts_of_each(self.sig(), self.tms(args@)); } @*/
        if params.len() != args.len() {
            return Err(TermError::IllSorted);
        }
        let mut at: usize = 0;
        while at < params.len()
        /*@
            invariant
                self.well(),
                params@.len() == args@.len(),
                0 <= at <= params@.len(),
                forall|k: int| 0 <= k < at ==> self.holds(#[trigger] args@[k]) && sort_of(self.sig(), self.tm(args@[k])) == Some(params@[k]),
            decreases params@.len() - at,
        @*/
        {
            let Some(param) = params.get(at) else {
                return Err(TermError::IllSorted);
            };
            if self.sort_of(id_at(args, at))? != *param {
                /*@
                proof {
                    let ts = self.tms(args@);
                    assert(ts[at as int] == self.tm(args@[at as int]));
                    assert(params@[at as int] == *param);
                    lemma_sorts_of_each(self.sig(), ts);
                    if sorts_of(self.sig(), ts) == Some(params@) {
                        assert(sort_of(self.sig(), ts[at as int]) == Some(params@[at as int]));
                    }
                }
                @*/
                return Err(TermError::IllSorted);
            }
            at = at.saturating_add(1);
        }
        /*@ proof { self.lemma_sorted_list(args@, params@); } @*/
        Ok(())
    }

    /// A list of these ids.
    pub fn list_of(ids: &[TermId]) -> Vec<TermId> /*@ named out @*/
    /*@ ensures out@ == ids@, @*/ {
        let mut out = Vec::new();
        let mut at: usize = 0;
        while at < ids.len()
        /*@
            invariant
                0 <= at <= ids@.len(),
                out@ == ids@.take(at as int),
            decreases ids@.len() - at,
        @*/
        {
            out.push(id_at(ids, at));
            at = at.saturating_add(1);
            /*@ proof { assert(out@ =~= ids@.take(at as int)); } @*/
        }
        /*@ proof { assert(ids@.take(ids@.len() as int) =~= ids@); } @*/
        out
    }

    /// Whether a datatype value was built by this constructor.
    pub fn is_built_by(&mut self, constructor: NameId, of: TermId) -> Result<TermId, TermError> /*@ named made @*/
    /*@
        requires
            old(self).well(),
        ensures
            final(self).well(),
            old(self).keeps(final(self)),
            made matches Ok(id) ==> final(self).holds(id) && old(self).holds(of)
                && final(self).tm(id) == Tm::App(Head::Is(constructor), seq![old(self).tm(of)]),
            made matches Err(why) ==> *final(self) == *old(self) && (
                !old(self).holds(of)
                || sort_of(old(self).sig(), Tm::App(Head::Is(constructor), seq![old(self).tm(of)])) is None
                || why is Limit
            ),
    @*/ {
        /*@
        proof {
            if old(self).holds(of) {
                assert(old(self).tms(seq![of]) =~= seq![old(self).tm(of)]);
                lemma_sorts_of_each(old(self).sig(), seq![old(self).tm(of)]);
            }
        }
        @*/
        let fits = if let Some(Symbol::Constructor { datatype, .. }) = self.symbol(constructor) {
            *datatype == self.sort_of(of)?
        } else {
            false
        };
        if !fits {
            return Err(TermError::IllSorted);
        }
        let held = self.free_vars(of)?;
        let free = Self::list_of(held);
        let parts = [of];
        let nodes = self.nodes_over(&parts)?;
        /*@
        proof {
            let tree = lifted(self.trees@, Node::Is { constructor, of });
            let ts = seq![self.tm(of)];
            assert(tree == Tm::App(Head::Is(constructor), ts));
            assert forall|x: V| #[trigger] has_free(x, tree) == self.names_free(free@, x) by {
                lemma_has_free_app(x, Head::Is(constructor), ts);
                if exists|i: int| 0 <= i < ts.len() && #[trigger] has_free(x, ts[i]) {
                    let i = choose|i: int| 0 <= i < ts.len() && #[trigger] has_free(x, ts[i]);
                    assert(i == 0);
                }
                if has_free(x, self.tm(of)) {
                    assert(has_free(x, ts[0]));
                }
            }
            assert(self.frees_are(free@, tree));
            self.lemma_frees_match(free@, tree);
            let sort = self.sort_at_held(of);
            assert(sorts_of(self.sig(), ts) == Some(seq![sort])) by {
                lemma_sorts_of(self.sig(), ts, seq![sort]);
            }
        }
        @*/
        Ok(self.intern(Node::Is { constructor, of }, BOOL, free, nodes))
    }

    /// A quantified formula over distinct variables.
    pub fn quantified(&mut self, quantifier: Quantifier, vars: Vec<TermId>, body: TermId) -> Result<TermId, TermError> /*@ named made @*/
    /*@
        requires
            old(self).well(),
        ensures
            final(self).well(),
            old(self).keeps(final(self)),
            made matches Ok(id) ==> final(self).holds(id) && old(self).holds(body) && old(self).all_held(vars@)
                && all_vars(old(self).tms(vars@))
                && final(self).tm(id) == Tm::Quant(quantifier, vars_of(old(self).tms(vars@)), Box::new(old(self).tm(body))),
            made matches Err(why) ==> *final(self) == *old(self) && (
                !old(self).holds(body)
                || !old(self).all_held(vars@)
                || !all_vars(old(self).tms(vars@))
                || sort_of(old(self).sig(), Tm::Quant(quantifier, vars_of(old(self).tms(vars@)), Box::new(old(self).tm(body)))) is None
                || why is Limit
            ),
    @*/ {
        if vars.is_empty() || self.sort_of(body)? != BOOL {
            return Err(TermError::BadBinder);
        }
        /*@ proof { term_ids_are_ordered(); } @*/
        let mut distinct: BTreeSet<TermId> = BTreeSet::new();
        let mut at: usize = 0;
        while at < vars.len()
        /*@
            invariant
                self.well(),
                vstd::laws_cmp::obeys_cmp::<TermId>(),
                0 <= at <= vars@.len(),
                forall|k: int| 0 <= k < at ==> self.holds(#[trigger] vars@[k]) && self.tm(vars@[k]) is Var,
                forall|k: int| 0 <= k < at ==> distinct@.contains(#[trigger] vars@[k]),
                forall|id: TermId| #[trigger] distinct@.contains(id) ==> vars@.take(at as int).contains(id),
                forall|i: int, j: int| 0 <= i < j < at ==> #[trigger] vars@[i] != #[trigger] vars@[j],
            decreases vars@.len() - at,
        @*/
        {
            let is_var = matches!(self.node(id_at(vars.as_slice(), at))?, Node::Var { .. });
            /*@ let ghost seen = distinct@; let ghost so_far = vars@.take(at as int); @*/
            if !is_var || !distinct.insert(id_at(vars.as_slice(), at)) {
                /*@
                proof {
                    let ts = self.tms(vars@);
                    if is_var && self.all_held(vars@) && all_vars(ts) {
                        // This one was said before, so two of the binders are one variable.
                        assert(seen.contains(vars@[at as int]));
                        let p = choose|p: int| 0 <= p < so_far.len() && #[trigger] so_far[p] == vars@[at as int];
                        assert(vars@[p] == vars@[at as int]);
                        assert(ts[p] == self.tm(vars@[p]));
                        assert(ts[at as int] == self.tm(vars@[at as int]));
                        assert(vars_of(ts)[p] == vars_of(ts)[at as int]);
                        assert(!distinct_vars(vars_of(ts)));
                    }
                    if !is_var && self.all_held(vars@) {
                        assert(self.holds(vars@[at as int]));
                        assert(ts[at as int] == self.tm(vars@[at as int]));
                        assert(!all_vars(ts));
                    }
                }
                @*/
                return Err(TermError::BadBinder);
            }
            at = at.saturating_add(1);
            /*@
            proof {
                assert forall|id: TermId| #[trigger] distinct@.contains(id) implies vars@.take(at as int).contains(id) by {
                    if seen.contains(id) {
                        let p = choose|p: int| 0 <= p < so_far.len() && #[trigger] so_far[p] == id;
                        assert(vars@.take(at as int)[p] == id);
                    } else {
                        assert(id == vars@[at - 1]);
                        assert(vars@.take(at as int)[at - 1] == id);
                    }
                }
            }
            @*/
        }
        /*@ proof { assert(vars@.take(at as int) =~= vars@); } @*/
        let held = self.free_vars(body)?;
        let mut free: Vec<TermId> = Vec::new();
        let mut at_free: usize = 0;
        while at_free < held.len()
        /*@
            invariant
                self.well(),
                vstd::laws_cmp::obeys_cmp::<TermId>(),
                0 <= at_free <= held@.len(),
                sorted_ids(held@),
                self.frees_are(held@, self.tm(body)),
                forall|id: TermId| #[trigger] distinct@.contains(id) ==> vars@.contains(id),
                forall|k: int| 0 <= k < vars@.len() ==> distinct@.contains(#[trigger] vars@[k]),
                sorted_ids(free@),
                forall|k: int| 0 <= k < free@.len() ==> #[trigger] free@[k].at() >= 0,
                forall|k: int| 0 <= k < free@.len() && at_free < held@.len() ==> #[trigger] free@[k].at() < held@[at_free as int].at(),
                forall|id: TermId| #[trigger] free@.contains(id) <==> (held@.take(at_free as int).contains(id) && !distinct@.contains(id)),
            decreases held@.len() - at_free,
        @*/
        {
            /*@ let ghost before = free@; let ghost at0 = at_free as int; @*/
            let next = id_at(held, at_free);
            if !distinct.contains(&next) {
                free.push(next);
            }
            at_free = at_free.saturating_add(1);
            /*@
            proof {
                assert forall|a: int, b: int| 0 <= a < b < free@.len() implies #[trigger] free@[a].at() < #[trigger] free@[b].at() by {
                    if b >= before.len() {
                        assert(before[a].at() < held@[at0].at());
                    }
                }
                assert forall|k: int| 0 <= k < free@.len() && at_free < held@.len() implies #[trigger] free@[k].at() < held@[at_free as int].at() by {
                    assert(held@[at0].at() < held@[at_free as int].at());
                    if k < before.len() {
                        assert(free@[k] == before[k]);
                        assert(before[k].at() < held@[at0].at());
                    }
                }
                assert forall|id: TermId| #[trigger] free@.contains(id) <==> (held@.take(at_free as int).contains(id) && !distinct@.contains(id)) by {
                    if free@.contains(id) {
                        let k = choose|k: int| 0 <= k < free@.len() && free@[k] == id;
                        if k < before.len() {
                            assert(before[k] == id);
                            assert(before.contains(id));
                            let p = choose|p: int| 0 <= p < at0 && held@.take(at0)[p] == id;
                            assert(held@.take(at_free as int)[p] == id);
                        } else {
                            assert(held@.take(at_free as int)[at0] == id);
                        }
                    }
                    if held@.take(at_free as int).contains(id) && !distinct@.contains(id) {
                        let p = choose|p: int| 0 <= p < at_free && held@.take(at_free as int)[p] == id;
                        if p < at0 {
                            assert(held@.take(at0)[p] == id);
                            assert(before.contains(id));
                            let k = choose|k: int| 0 <= k < before.len() && before[k] == id;
                            assert(free@[k] == id);
                        } else {
                            assert(id == next);
                            assert(free@[before.len() as int] == id);
                        }
                    }
                }
            }
            @*/
        }
        /*@ proof { assert(held@.take(held@.len() as int) =~= held@); } @*/
        let bound = u64::try_from(vars.len()).ok().unwrap_or(u64::MAX);
        let parts = [body];
        let nodes = self.nodes_over(&parts)?.saturating_add(bound);
        /*@
        proof {
            let sig = self.sig();
            let trees = self.trees@;
            let ts = self.tms(vars@);
            let vs = vars_of(ts);
            let body_tree = self.tm(body);
            let tree = Tm::Quant(quantifier, vs, Box::new(body_tree));
            self.lemma_tms_are_trees_at(vars@);
            assert(lifted(trees, Node::Quantified { quantifier, vars, body }) == tree);
            assert forall|k: int| 0 <= k < vars@.len() implies 0 <= #[trigger] vars@[k].at() < trees.len() by {
                assert(self.holds(vars@[k]));
            }
            assert(all_vars(trees_at(trees, vars@))) by {
                assert forall|i: int| 0 <= i < trees_at(trees, vars@).len() implies #[trigger] trees_at(trees, vars@)[i] is Var by {
                    assert(trees_at(trees, vars@)[i] == self.tm(vars@[i]));
                }
            }
            assert(binds_well(sig, vs)) by {
                assert forall|i: int, j: int| 0 <= i < j < vs.len() implies #[trigger] vs[i] != #[trigger] vs[j] by {
                    assert(vs[i] == self.tm(vars@[i])->Var_0);
                    assert(vs[j] == self.tm(vars@[j])->Var_0);
                    if vs[i] == vs[j] {
                        assert(self.tm(vars@[i]) == self.tm(vars@[j]));
                        self.lemma_one_tree_one_id(vars@[i], vars@[j]);
                    }
                }
                assert forall|i: int| 0 <= i < vs.len() implies declared(sig, #[trigger] vs[i].sort) by {
                    self.lemma_var_declared(vars@[i]);
                    assert(vs[i] == self.tm(vars@[i])->Var_0);
                }
            }
            assert(sort_of(sig, tree) == Some(BOOL));
            assert(self.frees_are(free@, tree)) by {
                assert forall|i: int| 0 <= i < free@.len() implies self.holds(#[trigger] free@[i]) && self.tm(free@[i]) is Var by {
                    assert(free@.contains(free@[i]));
                    let p = choose|p: int| 0 <= p < held@.len() && held@[p] == free@[i];
                    assert(self.holds(held@[p]) && self.tm(held@[p]) is Var);
                }
                assert forall|x: V| #[trigger] has_free(x, tree) == self.names_free(free@, x) by {
                    lemma_has_free_quant(x, quantifier, vs, body_tree);
                    if self.names_free(free@, x) {
                        let k = choose|k: int| 0 <= k < free@.len() && self.tm(#[trigger] free@[k]) == Tm::Var(x);
                        assert(free@.contains(free@[k]));
                        let p = choose|p: int| 0 <= p < held@.len() && held@[p] == free@[k];
                        assert(self.names_free(held@, x));
                        assert(has_free(x, body_tree));
                        if vs.contains(x) {
                            let i = choose|i: int| 0 <= i < vs.len() && vs[i] == x;
                            assert(vs[i] == self.tm(vars@[i])->Var_0);
                            assert(self.tm(vars@[i]) == Tm::Var(x));
                            self.lemma_one_tree_one_id(vars@[i], free@[k]);
                            assert(distinct@.contains(vars@[i]));
                        }
                    }
                    if has_free(x, body_tree) && !vs.contains(x) {
                        assert(self.names_free(held@, x));
                        let p = choose|p: int| 0 <= p < held@.len() && self.tm(#[trigger] held@[p]) == Tm::Var(x);
                        if distinct@.contains(held@[p]) {
                            assert(vars@.contains(held@[p]));
                            let i = choose|i: int| 0 <= i < vars@.len() && vars@[i] == held@[p];
                            assert(vs[i] == x);
                            assert(vs.contains(x));
                        }
                        assert(free@.contains(held@[p]));
                        let k = choose|k: int| 0 <= k < free@.len() && free@[k] == held@[p];
                        assert(self.tm(free@[k]) == Tm::Var(x));
                    }
                }
            }
            self.lemma_frees_match(free@, tree);
        }
        @*/
        let node = Node::Quantified { quantifier, vars, body };
        Ok(self.intern(node, BOOL, free, nodes))
    }

    /// A name for a term, standing for its value.
    pub fn purified(&mut self, of: TermId) -> Result<TermId, TermError> /*@ named made @*/
    /*@
        requires
            old(self).well(),
        ensures
            final(self).well(),
            old(self).keeps(final(self)),
            made matches Ok(id) ==> final(self).holds(id) && old(self).holds(of)
                && final(self).tm(id) == tm_purify(old(self).tm(of)),
    @*/ {
        let sort = self.sort_of(of)?;
        let held = self.free_vars(of)?;
        let free = Self::list_of(held);
        let parts = [of];
        let nodes = self.nodes_over(&parts)?;
        /*@
        proof {
            let ts = seq![self.tm(of)];
            let tree = Tm::App(Head::Purify, ts);
            assert(lifted(self.trees@, Node::Purified { of }) == tree);
            assert forall|x: V| #[trigger] has_free(x, tree) == self.names_free(free@, x) by {
                lemma_has_free_app(x, Head::Purify, ts);
                if exists|i: int| 0 <= i < ts.len() && #[trigger] has_free(x, ts[i]) {
                    let i = choose|i: int| 0 <= i < ts.len() && #[trigger] has_free(x, ts[i]);
                    assert(i == 0);
                }
                if has_free(x, self.tm(of)) {
                    assert(has_free(x, ts[0]));
                }
            }
            assert(self.frees_are(free@, tree));
            self.lemma_frees_match(free@, tree);
            lemma_sorts_of(self.sig(), ts, seq![sort]);
        }
        @*/
        Ok(self.intern(Node::Purified { of }, sort, free, nodes))
    }

    /// The `index`th witness of a closed `forall` being false.
    pub fn witness(&mut self, of: TermId, index: usize) -> Result<TermId, TermError> /*@ named made @*/
    /*@
        requires
            old(self).well(),
        ensures
            final(self).well(),
            old(self).keeps(final(self)),
            made matches Ok(id) ==> final(self).holds(id) && old(self).holds(of)
                && free_vars(old(self).tm(of)).len() == 0
                && final(self).tm(id) == Tm::Witness(Box::new(old(self).tm(of)), index as nat),
    @*/ {
        let held = self.free_vars(of)?;
        if !held.is_empty() {
            return Err(TermError::WitnessOfOpenFormula);
        }
        let Node::Quantified {
            quantifier: Quantifier::Forall,
            vars,
            ..
        } = self.node(of)?
        else {
            return Err(TermError::BadBinder);
        };
        if index >= vars.len() {
            return Err(TermError::BadBinder);
        }
        let sort = self.sort_of(id_at(vars, index))?;
        /*@
        proof {
            let sig = self.sig();
            let tree = Tm::Witness(Box::new(self.tm(of)), index as nat);
            assert(lifted(self.trees@, Node::Witness { of, index }) == tree);
            assert(free_vars(self.tm(of)).len() == 0) by {
                if free_vars(self.tm(of)).len() > 0 {
                    let x = free_vars(self.tm(of))[0];
                    assert(has_free(x, self.tm(of)));
                    assert(self.names_free(held@, x));
                }
            }
            assert(entry_right(self.trees@, sig, self.entries@[of.at()], of.at()));
            self.lemma_witness_sorted(of, index, sort);
            assert(self.frees_are(seq![], tree)) by {
                assert forall|x: V| #[trigger] has_free(x, tree) == self.names_free(seq![], x) by {}
            }
            self.lemma_frees_match(seq![], tree);
        }
        @*/
        let free: Vec<TermId> = Vec::new();
        /*@ proof { assert(free@ =~= seq![]); } @*/
        // A witness stands for one value, and no walk goes on into what it witnesses.
        Ok(self.intern(Node::Witness { of, index }, sort, free, 1))
    }

    /*@
    /// A held term's sort, as a proof reads it.
    spec fn sort_at_held(&self, id: TermId) -> SortId {
        self.entries@[id.at()].sort
    }

    proof fn lemma_var_declared(&self, id: TermId)
        requires
            self.well(),
            self.holds(id),
            self.tm(id) is Var,
        ensures
            declared(self.sig(), self.tm(id)->Var_0.sort),
    {
        assert(entry_right(self.trees@, self.sig(), self.entries@[id.at()], id.at()));
    }

    proof fn lemma_call_sorted(&self, symbol: NameId, args: Seq<TermId>, sort: SortId)
        requires
            self.well(),
            self.sig().symbols.contains_key(symbol),
            self.sig().symbols[symbol] matches Symbol::Function { params, result } ==>
                sorts_of(self.sig(), self.tms(args)) == Some(params@) && sort == result,
            self.sig().symbols[symbol] matches Symbol::Constructor { datatype, fields, .. } ==>
                sorts_of(self.sig(), self.tms(args)) == Some(fields@) && sort == datatype,
            self.sig().symbols[symbol] matches Symbol::Selector { datatype, field, .. } ==>
                sorts_of(self.sig(), self.tms(args)) == Some(seq![datatype]) && sort == field,
        ensures
            sort_of(self.sig(), Tm::App(Head::Symbol(symbol), self.tms(args))) == Some(sort),
    {
        match self.sig().symbols[symbol] {
            Symbol::Function { params, result } => {
                assert(params@ =~= params@);
            }
            Symbol::Constructor { datatype, fields, .. } => {
                assert(fields@ =~= fields@);
            }
            Symbol::Selector { datatype, field, .. } => {
                assert(seq![datatype] =~= seq![datatype]);
                assert(sig_right(self.sig()));
            }
        }
    }

    proof fn lemma_witness_sorted(&self, of: TermId, index: usize, sort: SortId)
        requires
            self.well(),
            self.holds(of),
            free_vars(self.tm(of)).len() == 0,
            self.entries@[of.at()].node matches Node::Quantified { quantifier: Quantifier::Forall, vars, .. } ==> {
                &&& index < vars@.len()
                &&& sort_of(self.sig(), self.tm(vars@[index as int])) == Some(sort)
            },
            self.entries@[of.at()].node is Quantified,
            self.entries@[of.at()].node->quantifier == Quantifier::Forall,
        ensures
            sort_of(self.sig(), Tm::Witness(Box::new(self.tm(of)), index as nat)) == Some(sort),
    {
        let sig = self.sig();
        assert(entry_right(self.trees@, sig, self.entries@[of.at()], of.at()));
        match self.entries@[of.at()].node {
            Node::Quantified { quantifier, vars, body } => {
                self.lemma_tms_are_trees_at(vars@);
                let vs = vars_of(self.tms(vars@));
                assert(self.tm(of) == Tm::Quant(Quantifier::Forall, vs, Box::new(self.tm(body))));
                assert(sort_of(sig, self.tm(of)) == Some(self.entries@[of.at()].sort));
                assert(vs[index as int] == self.tm(vars@[index as int])->Var_0);
                assert(self.tm(vars@[index as int]) is Var) by {
                    assert(all_vars(trees_at(self.trees@, vars@)));
                    assert(trees_at(self.trees@, vars@)[index as int] == self.tm(vars@[index as int]));
                }
            }
            _ => {}
        }
    }
    @*/

    /*@
    /// This map of ids says what this `Subst` says.
    pub open spec fn map_says(&self, map: Map<TermId, TermId>, sigma: Map<V, Tm>) -> bool {
        &&& forall|k: TermId| #[trigger] map.contains_key(k) ==> {
            &&& self.holds(k)
            &&& self.holds(map[k])
            &&& self.tm(k) is Var
            &&& sigma.contains_key(self.tm(k)->Var_0)
            &&& sigma[self.tm(k)->Var_0] == self.tm(map[k])
        }
        &&& forall|x: V| #[trigger] sigma.contains_key(x) ==> exists|k: TermId| #[trigger] map.contains_key(k) && self.tm(k) == Tm::Var(x)
    }

    /// What this memo holds is what substituting gives.
    pub open spec fn memo_says(&self, seen: Map<TermId, TermId>, sigma: Map<V, Tm>) -> bool {
        forall|k: TermId| #[trigger] seen.contains_key(k) ==> {
            &&& self.holds(k)
            &&& self.holds(seen[k])
            &&& subst(sigma, self.tm(k)) == Some(self.tm(seen[k]))
        }
    }

    /// A map built from distinct variables and what each is given says what `vs.zip ts` says.
    pub proof fn lemma_zip_says(&self, vars: Seq<TermId>, values: Seq<TermId>, map: Map<TermId, TermId>)
        requires
            self.well(),
            self.all_held(vars),
            self.all_held(values),
            all_vars(self.tms(vars)),
            distinct_vars(vars_of(self.tms(vars))),
            vars.len() == values.len(),
            forall|i: int| 0 <= i < vars.len() ==> #[trigger] map.contains_key(vars[i]) && map[vars[i]] == values[i],
            forall|k: TermId| #[trigger] map.contains_key(k) ==> vars.contains(k),
        ensures
            self.map_says(map, zip_subst(vars_of(self.tms(vars)), self.tms(values))),
    {
        let vs = vars_of(self.tms(vars));
        let ts = self.tms(values);
        lemma_zip_subst(vs, ts);
        let sigma = zip_subst(vs, ts);
        assert forall|k: TermId| #[trigger] map.contains_key(k) implies {
            &&& self.holds(k)
            &&& self.holds(map[k])
            &&& self.tm(k) is Var
            &&& sigma.contains_key(self.tm(k)->Var_0)
            &&& sigma[self.tm(k)->Var_0] == self.tm(map[k])
        } by {
            assert(vars.contains(k));
            let i = choose|i: int| 0 <= i < vars.len() && vars[i] == k;
            assert(self.tms(vars)[i] == self.tm(k));
            assert(self.tm(k) is Var);
            assert(vs[i] == self.tm(k)->Var_0);
            assert(ts[i] == self.tm(values[i]));
            assert(self.holds(k));
            assert(self.holds(values[i]));
        }
        assert forall|x: V| #[trigger] sigma.contains_key(x) implies exists|k: TermId| #[trigger] map.contains_key(k) && self.tm(k) == Tm::Var(x) by {
            assert(vs.contains(x));
            let i = choose|i: int| 0 <= i < vs.len() && vs[i] == x;
            assert(self.tms(vars)[i] == self.tm(vars[i]));
            assert(self.tm(vars[i]) is Var);
            assert(map.contains_key(vars[i]));
            assert(self.tm(vars[i]) == Tm::Var(x));
        }
    }

    /// The arena growing keeps what a map says.
    proof fn lemma_map_grows(&self, after: &Terms, map: Map<TermId, TermId>, sigma: Map<V, Tm>)
        requires
            self.well(),
            self.keeps(after),
            self.map_says(map, sigma),
        ensures
            after.map_says(map, sigma),
    {
        assert forall|x: V| #[trigger] sigma.contains_key(x) implies exists|k: TermId| #[trigger] map.contains_key(k) && after.tm(k) == Tm::Var(x) by {
            let k = choose|k: TermId| #[trigger] map.contains_key(k) && self.tm(k) == Tm::Var(x);
            assert(self.holds(k));
            assert(after.tm(k) == self.tm(k));
        }
        assert forall|k: TermId| #[trigger] map.contains_key(k) implies {
            &&& after.holds(k)
            &&& after.holds(map[k])
            &&& after.tm(k) is Var
            &&& sigma.contains_key(after.tm(k)->Var_0)
            &&& sigma[after.tm(k)->Var_0] == after.tm(map[k])
        } by {
            assert(self.holds(k));
            assert(self.holds(map[k]));
        }
    }

    /// The arena growing keeps what a memo says.
    proof fn lemma_memo_grows(&self, after: &Terms, seen: Map<TermId, TermId>, sigma: Map<V, Tm>)
        requires
            self.well(),
            self.keeps(after),
            self.memo_says(seen, sigma),
        ensures
            after.memo_says(seen, sigma),
    {
        assert forall|k: TermId| #[trigger] seen.contains_key(k) implies {
            &&& after.holds(k)
            &&& after.holds(seen[k])
            &&& subst(sigma, after.tm(k)) == Some(after.tm(seen[k]))
        } by {
            assert(self.holds(k));
            assert(self.holds(seen[k]));
        }
    }
    @*/

    /// `term` with each free occurrence of a variable in `map` replaced by what `map` gives it. Under a
    /// binder, a variable it binds is not free and stays. A replacement that would put one of its free
    /// variables under a binder of that variable is refused, not renamed around: a proof step's meaning
    /// is what it says, and no solver's proof has needed this.
    pub fn substitute(
        &mut self,
        term: TermId,
        map: &BTreeMap<TermId, TermId>,
        /*@ Ghost(sigma): Ghost<Map<V, Tm>>, @*/
        depth: DepthLeft,
    ) -> Result<TermId, TermError> /*@ named made @*/
    /*@
        requires
            old(self).well(),
            old(self).holds(term),
            old(self).map_says(map@, sigma),
        ensures
            final(self).well(),
            old(self).keeps(final(self)),
            made matches Ok(id) ==> final(self).holds(id) && subst(sigma, old(self).tm(term)) == Some(final(self).tm(id)),
    @*/ {
        let mut seen = BTreeMap::new();
        self.substitute_in(term, map, &mut seen, /*@ Ghost(sigma), @*/ depth)
    }

    fn substitute_in(
        &mut self,
        term: TermId,
        map: &BTreeMap<TermId, TermId>,
        seen: &mut BTreeMap<TermId, TermId>,
        /*@ Ghost(sigma): Ghost<Map<V, Tm>>, @*/
        depth: DepthLeft,
    ) -> Result<TermId, TermError> /*@ named made @*/
    /*@
        requires
            old(self).well(),
            old(self).holds(term),
            old(self).map_says(map@, sigma),
            old(self).memo_says(old(seen)@, sigma),
        ensures
            final(self).well(),
            old(self).keeps(final(self)),
            made matches Ok(id) ==> final(self).holds(id) && subst(sigma, old(self).tm(term)) == Some(final(self).tm(id))
                && final(self).memo_says(final(seen)@, sigma),
        decreases
            depth.levels(),
    @*/ {
        /*@
        let ghost start = *self;
        let ghost tree = start.tm(term);
        proof { term_ids_are_ordered(); self.lemma_trees_tell_ids(); }
        @*/
        if let Some(done) = seen.get(&term) {
            return Ok(*done);
        }
        // A term with none of these variables free comes back as it is.
        let free = self.free_vars(term)?;
        let mut any = false;
        let mut at: usize = 0;
        while at < free.len()
        /*@
            invariant
                vstd::laws_cmp::obeys_cmp::<TermId>(),
                0 <= at <= free@.len(),
                !any ==> forall|k: int| 0 <= k < at ==> !map@.contains_key(#[trigger] free@[k]),
            decreases free@.len() - at,
        @*/
        {
            if map.contains_key(&id_at(free, at)) {
                any = true;
            }
            at = at.saturating_add(1);
        }
        if !any {
            /*@
            proof {
                assert forall|x: V| #[trigger] has_free(x, tree) implies !sigma.contains_key(x) by {
                    assert(self.names_free(free@, x));
                    let k = choose|k: int| 0 <= k < free@.len() && self.tm(#[trigger] free@[k]) == Tm::Var(x);
                    if sigma.contains_key(x) {
                        let m = choose|m: TermId| #[trigger] map@.contains_key(m) && self.tm(m) == Tm::Var(x);
                        assert(self.holds(m));
                        assert(self.holds(free@[k]));
                        assert(m == free@[k]);
                        assert(!map@.contains_key(free@[k]));
                    }
                }
                lemma_subst_unfree(sigma, tree);
            }
            @*/
            return Ok(term);
        }
        let below = depth.deeper()?;
        let node = self.node(term)?.copied();
        /*@
        proof {
            lemma_same_is_equal(node, self.node_at(term));
            assert(self.tm(term) == self.lift(node));
        }
        @*/
        // What a head over a list of parts has of them, substituted.
        let mut changed: Vec<TermId> = Vec::new();
        if let Node::Op { args, .. } | Node::Call { args, .. } = &node {
            /*@ let ghost ts = start.tms(args@); @*/
            let mut at: usize = 0;
            while at < args.len()
            /*@
                invariant
                    self.well(),
                    start == *old(self),
                    start.well(),
                    start.keeps(&*self),
                    start.all_held(args@),
                    ts == start.tms(args@),
                    self.map_says(map@, sigma),
                    self.memo_says(seen@, sigma),
                    0 <= at <= args@.len(),
                    changed@.len() == at,
                    below.levels() < depth.levels(),
                    forall|k: int| 0 <= k < at ==> self.holds(#[trigger] changed@[k]) && subst(sigma, ts[k]) == Some(self.tm(changed@[k])),
                decreases args@.len() - at,
            @*/
            {
                /*@ let ghost mid = *self; let ghost was = changed@; let ghost memo = seen@; proof { assert(start.holds(args@[at as int])); assert(ts[at as int] == start.tm(args@[at as int])); } @*/
                let one = self.substitute_in(
                    id_at(args.as_slice(), at),
                    map,
                    seen,
                    /*@ Ghost(sigma), @*/ below.child(),
                )?;
                changed.push(one);
                at = at.saturating_add(1);
                /*@
                proof {
                    mid.lemma_map_grows(&*self, map@, sigma);
                    assert forall|k: int| 0 <= k < at implies self.holds(#[trigger] changed@[k]) && subst(sigma, ts[k]) == Some(self.tm(changed@[k])) by {
                        if k < at - 1 {
                            assert(changed@[k] == was[k]);
                            assert(mid.holds(was[k]));
                        }
                    }
                }
                @*/
            }
            /*@
            proof {
                let rs = self.tms(changed@);
                assert forall|i: int| 0 <= i < ts.len() implies subst(sigma, #[trigger] ts[i]) == Some(rs[i]) by {
                    assert(rs[i] == self.tm(changed@[i]));
                }
                lemma_subst_list(sigma, ts, rs);
            }
            @*/
        }
        let rebuilt = match node {
            Node::Bool(_) | Node::Int(_) => term,
            Node::Var { .. } => {
                /*@
                proof {
                    let x = tree->Var_0;
                    if sigma.contains_key(x) {
                        let m = choose|m: TermId| #[trigger] map@.contains_key(m) && self.tm(m) == Tm::Var(x);
                        assert(self.holds(m));
                        assert(m == term);
                    }
                }
                @*/
                match map.get(&term) {
                    Some(replacement) => *replacement,
                    None => term,
                }
            }
            Node::Op { op, .. } => {
                /*@ let ghost mid = *self; @*/
                let rebuilt = self.op(op, changed)?;
                /*@ proof { mid.lemma_memo_grows(&*self, seen@, sigma); } @*/
                rebuilt
            }
            Node::Call { symbol, .. } => {
                /*@ let ghost mid = *self; @*/
                let rebuilt = self.call(symbol, changed)?;
                /*@ proof { mid.lemma_memo_grows(&*self, seen@, sigma); } @*/
                rebuilt
            }
            Node::Is { constructor, of } => {
                let of_changed = self.substitute_in(of, map, seen, /*@ Ghost(sigma), @*/ below.child())?;
                /*@ let ghost mid = *self; proof { lemma_subst_one(sigma, start.tm(of), self.tm(of_changed)); } @*/
                let rebuilt = self.is_built_by(constructor, of_changed)?;
                /*@ proof { mid.lemma_memo_grows(&*self, seen@, sigma); } @*/
                rebuilt
            }
            Node::Quantified { quantifier, vars, body } => {
                let mut inner = map.clone();
                let mut at_var: usize = 0;
                /*@
                let ghost vs = vars_of(start.tms(vars@));
                let ghost inner_sigma = inner_of(sigma, vs);
                @*/
                while at_var < vars.len()
                /*@
                    invariant
                        vstd::laws_cmp::obeys_cmp::<TermId>(),
                        *self == start,
                        start == *old(self),
                        start.well(),
                        start.all_held(vars@),
                        all_vars(start.tms(vars@)),
                        vs == vars_of(start.tms(vars@)),
                        0 <= at_var <= vars@.len(),
                        forall|k: TermId| #[trigger] inner@.contains_key(k) <==> map@.contains_key(k) && !vars@.take(at_var as int).contains(k),
                        forall|k: TermId| #[trigger] inner@.contains_key(k) ==> inner@[k] == map@[k],
                    decreases vars@.len() - at_var,
                @*/
                {
                    /*@ let ghost was = inner@; let ghost so_far = vars@.take(at_var as int); @*/
                    inner.remove(&id_at(vars.as_slice(), at_var));
                    at_var = at_var.saturating_add(1);
                    /*@
                    proof {
                        let now = vars@.take(at_var as int);
                        assert(now =~= so_far.push(vars@[at_var - 1]));
                        assert forall|k: TermId| #[trigger] inner@.contains_key(k) <==> map@.contains_key(k) && !now.contains(k) by {
                            if now.contains(k) {
                                let p = choose|p: int| 0 <= p < now.len() && now[p] == k;
                                if p < so_far.len() {
                                    assert(so_far[p] == k);
                                }
                            }
                            if so_far.contains(k) {
                                let p = choose|p: int| 0 <= p < so_far.len() && so_far[p] == k;
                                assert(now[p] == k);
                            }
                            if k == vars@[at_var - 1] {
                                assert(now[at_var - 1] == k);
                            }
                        }
                    }
                    @*/
                }
                /*@
                proof {
                    assert(vars@.take(at_var as int) =~= vars@);
                    self.lemma_inner_says(map@, inner@, sigma, vars@);
                }
                @*/
                let held = self.free_vars(body)?;
                let mut at_held: usize = 0;
                while at_held < held.len()
                /*@
                    invariant
                        vstd::laws_cmp::obeys_cmp::<TermId>(),
                        *self == start,
                        start == *old(self),
                        start.well(),
                        start.all_held(vars@),
                        all_vars(start.tms(vars@)),
                        vs == vars_of(start.tms(vars@)),
                        start.holds(body),
                        start.frees_are(held@, start.tm(body)),
                        start.map_says(inner@, inner_sigma),
                        0 <= at_held <= held@.len(),
                        forall|i: int, v: int| 0 <= i < at_held && 0 <= v < vs.len() && inner@.contains_key(held@[i])
                            ==> !has_free(#[trigger] vs[v], start.tm(inner@[#[trigger] held@[i]])),
                    decreases held@.len() - at_held,
                @*/
                {
                    if let Some(replacement) = inner.get(&id_at(held, at_held)) {
                        /*@ proof { assert(inner@.contains_key(held@[at_held as int])); assert(start.holds(*replacement)); } @*/
                        let mut at_binder: usize = 0;
                        while at_binder < vars.len()
                        /*@
                            invariant
                                *self == start,
                                start == *old(self),
                                start.well(),
                                start.all_held(vars@),
                                all_vars(start.tms(vars@)),
                                vs == vars_of(start.tms(vars@)),
                                start.holds(*replacement),
                                0 <= at_binder <= vars@.len(),
                                forall|v: int| 0 <= v < at_binder ==> !has_free(#[trigger] vs[v], start.tm(*replacement)),
                            decreases vars@.len() - at_binder,
                        @*/
                        {
                            /*@ proof { let n = at_binder as int; assert(start.holds(vars@[n])); assert(start.tms(vars@)[n] == start.tm(vars@[n])); assert(start.tm(vars@[n]) is Var); assert(vs[n] == start.tm(vars@[n])->Var_0); } @*/
                            if self.is_free_in(id_at(vars.as_slice(), at_binder), *replacement)? {
                                return Err(TermError::WouldCapture);
                            }
                            at_binder = at_binder.saturating_add(1);
                        }
                    }
                    at_held = at_held.saturating_add(1);
                }
                /*@
                proof {
                    let body_tree = start.tm(body);
                    if captures(inner_sigma, vs, body_tree) {
                        let (x, v) = choose|x: V, v: V| #[trigger] inner_sigma.contains_key(x) && has_free(x, body_tree)
                            && #[trigger] vs.contains(v) && has_free(v, inner_sigma[x]);
                        let k = choose|k: TermId| #[trigger] inner@.contains_key(k) && start.tm(k) == Tm::Var(x);
                        let p = choose|p: int| 0 <= p < vs.len() && vs[p] == v;
                        assert(start.names_free(held@, x));
                        let i = choose|i: int| 0 <= i < held@.len() && start.tm(#[trigger] held@[i]) == Tm::Var(x);
                        assert(start.holds(k));
                        assert(start.holds(held@[i]));
                        start.lemma_trees_tell_ids();
                        assert(held@[i] == k);
                        assert(!has_free(vs[p], start.tm(inner@[held@[i]])));
                    }
                }
                @*/
                let mut inner_seen = BTreeMap::new();
                // What is below a binder sees another map, so what it found can't be kept for above.
                let body_changed = self.substitute_in(
                    body,
                    &inner,
                    &mut inner_seen,
                    /*@ Ghost(inner_sigma), @*/ below.child(),
                )?;
                /*@ let ghost vars_said = vars@; let ghost mid = *self; @*/
                let rebuilt = self.quantified(quantifier, vars, body_changed)?;
                /*@
                proof {
                    start.lemma_memo_grows(&*self, seen@, sigma);
                    start.lemma_tms_kept(&mid, vars_said);
                    assert(self.tm(rebuilt) == Tm::Quant(quantifier, vs, Box::new(mid.tm(body_changed))));
                    assert(tree == Tm::Quant(quantifier, vs, Box::new(start.tm(body))));
                    assert(subst(inner_sigma, start.tm(body)) == Some(mid.tm(body_changed)));
                }
                @*/
                rebuilt
            }
            Node::Purified { of } => {
                let of_changed = self.substitute_in(of, map, seen, /*@ Ghost(sigma), @*/ below.child())?;
                /*@ let ghost mid = *self; proof { lemma_subst_one(sigma, start.tm(of), self.tm(of_changed)); } @*/
                let rebuilt = self.purified(of_changed)?;
                /*@ proof { mid.lemma_memo_grows(&*self, seen@, sigma); } @*/
                rebuilt
            }
            // A witness is closed, so the check above has already returned it.
            Node::Witness { .. } => term,
        };
        /*@
        proof {
            assert(self.holds(rebuilt));
            assert(subst(sigma, tree) == Some(self.tm(rebuilt)));
            assert(self.memo_says(seen@, sigma));
        }
        @*/
        seen.insert(term, rebuilt);
        /*@
        proof {
            assert(self.tm(term) == start.tm(term));
            assert(start.holds(term));
            assert forall|k: TermId| #[trigger] seen@.contains_key(k) implies {
                &&& self.holds(k)
                &&& self.holds(seen@[k])
                &&& subst(sigma, self.tm(k)) == Some(self.tm(seen@[k]))
            } by {
                if k != term {
                    assert(old(seen)@.contains_key(k) || true);
                }
            }
        }
        @*/
        Ok(rebuilt)
    }

    /*@
    /// What is left of a map without a binder's variables says what `inner_of` says.
    proof fn lemma_inner_says(&self, map: Map<TermId, TermId>, inner: Map<TermId, TermId>, sigma: Map<V, Tm>, vars: Seq<TermId>)
        requires
            self.well(),
            self.all_held(vars),
            all_vars(self.tms(vars)),
            self.map_says(map, sigma),
            forall|k: TermId| #[trigger] inner.contains_key(k) <==> map.contains_key(k) && !vars.contains(k),
            forall|k: TermId| #[trigger] inner.contains_key(k) ==> inner[k] == map[k],
        ensures
            self.map_says(inner, inner_of(sigma, vars_of(self.tms(vars)))),
    {
        let vs = vars_of(self.tms(vars));
        let want = inner_of(sigma, vs);
        self.lemma_trees_tell_ids();
        assert forall|k: TermId| #[trigger] inner.contains_key(k) implies {
            &&& self.holds(k)
            &&& self.holds(inner[k])
            &&& self.tm(k) is Var
            &&& want.contains_key(self.tm(k)->Var_0)
            &&& want[self.tm(k)->Var_0] == self.tm(inner[k])
        } by {
            assert(map.contains_key(k));
            assert(!vs.contains(self.tm(k)->Var_0)) by {
                if vs.contains(self.tm(k)->Var_0) {
                    let p = choose|p: int| 0 <= p < vs.len() && vs[p] == self.tm(k)->Var_0;
                    assert(self.tms(vars)[p] == self.tm(vars[p]));
                    assert(self.tm(vars[p]) is Var);
                    assert(self.tm(vars[p]) == self.tm(k));
                    assert(self.holds(vars[p]));
                    assert(vars[p] == k);
                    assert(vars.contains(k));
                }
            }
        }
        assert forall|x: V| #[trigger] want.contains_key(x) implies exists|k: TermId| #[trigger] inner.contains_key(k) && self.tm(k) == Tm::Var(x) by {
            let k = choose|k: TermId| #[trigger] map.contains_key(k) && self.tm(k) == Tm::Var(x);
            assert(!vars.contains(k)) by {
                if vars.contains(k) {
                    let p = choose|p: int| 0 <= p < vars.len() && vars[p] == k;
                    assert(self.tms(vars)[p] == self.tm(k));
                    assert(vs[p] == x);
                    assert(vs.contains(x));
                }
            }
            assert(inner.contains_key(k));
        }
    }
    @*/

    /*@
    /// These ids are the variables free in this tree.
    pub open spec fn frees_are(&self, free: Seq<TermId>, t: Tm) -> bool {
        &&& sorted_ids(free)
        &&& self.all_held(free)
        &&& forall|k: int| 0 <= k < free.len() ==> self.tm(#[trigger] free[k]) is Var
        &&& forall|x: V| #[trigger] has_free(x, t) == self.names_free(free, x)
    }

    /// One of these ids is this variable.
    pub open spec fn names_free(&self, free: Seq<TermId>, x: V) -> bool {
        exists|k: int| 0 <= k < free.len() && self.tm(#[trigger] free[k]) == Tm::Var(x)
    }

    /// These ids are the variables free in any of these trees.
    pub open spec fn frees_are_list(&self, free: Seq<TermId>, ts: Seq<Tm>) -> bool {
        &&& sorted_ids(free)
        &&& self.all_held(free)
        &&& forall|k: int| 0 <= k < free.len() ==> self.tm(#[trigger] free[k]) is Var
        &&& forall|x: V| self.names_free(free, x) == (exists|i: int| 0 <= i < ts.len() && #[trigger] has_free(x, ts[i]))
    }

    proof fn lemma_frees_are(&self, free: Seq<TermId>, t: Tm, bound: int)
        requires
            self.well(),
            bound <= self.trees@.len(),
            frees_match(self.trees@, free, t, bound),
        ensures
            self.frees_are(free, t),
    {
        assert forall|x: V| #[trigger] has_free(x, t) == self.names_free(free, x) by {
            assert(has_free(x, t) == names_var(self.trees@, free, x));
            if names_var(self.trees@, free, x) {
                let k = choose|k: int| 0 <= k < free.len() && self.trees@[#[trigger] free[k].at()] == Tm::Var(x);
                assert(self.tm(free[k]) == Tm::Var(x));
            }
            if self.names_free(free, x) {
                let k = choose|k: int| 0 <= k < free.len() && self.tm(#[trigger] free[k]) == Tm::Var(x);
                assert(self.trees@[free[k].at()] == Tm::Var(x));
            }
        }
        assert forall|i: int| 0 <= i < free.len() implies self.holds(#[trigger] free[i]) by {}
        assert forall|k: int| 0 <= k < free.len() implies self.tm(#[trigger] free[k]) is Var by {
            assert(self.trees@[free[k].at()] is Var);
        }
    }

    proof fn lemma_frees_match(&self, free: Seq<TermId>, t: Tm)
        requires
            self.well(),
            self.frees_are(free, t),
        ensures
            frees_match(self.trees@, free, t, self.trees@.len() as int),
    {
        assert forall|x: V| #[trigger] has_free(x, t) == names_var(self.trees@, free, x) by {
            assert(has_free(x, t) == self.names_free(free, x));
            if names_var(self.trees@, free, x) {
                let k = choose|k: int| 0 <= k < free.len() && self.trees@[#[trigger] free[k].at()] == Tm::Var(x);
                assert(self.tm(free[k]) == Tm::Var(x));
            }
            if self.names_free(free, x) {
                let k = choose|k: int| 0 <= k < free.len() && self.tm(#[trigger] free[k]) == Tm::Var(x);
                assert(self.trees@[free[k].at()] == Tm::Var(x));
            }
        }
        assert forall|k: int| 0 <= k < free.len() implies #[trigger] self.trees@[free[k].at()] is Var by {
            assert(self.tm(free[k]) is Var);
        }
        assert forall|i: int| 0 <= i < free.len() implies 0 <= #[trigger] free[i].at() < self.trees@.len() by {
            assert(self.holds(free[i]));
        }
    }

    /// An application's free variables are what its arguments have, as `free_of` gives them.
    proof fn lemma_new_app(&self, head: Head, args: Seq<TermId>, free: Seq<TermId>)
        requires
            self.well(),
            self.all_held(args),
            self.frees_are_list(free, self.tms(args)),
        ensures
            frees_match(self.trees@, free, Tm::App(head, self.tms(args)), self.trees@.len() as int),
    {
        let ts = self.tms(args);
        assert forall|x: V| #[trigger] has_free(x, Tm::App(head, ts)) == self.names_free(free, x) by {
            lemma_has_free_app(x, head, ts);
        }
        assert(self.frees_are(free, Tm::App(head, ts)));
        self.lemma_frees_match(free, Tm::App(head, ts));
    }

    proof fn lemma_parts_held(&self, node: Node, at: int)
        requires
            self.well(),
            0 <= at < self.trees@.len(),
            parts_below(node, at),
            binds_vars(self.trees@, node),
        ensures
            self.parts_held(node),
    {
        match node {
            Node::Op { args, .. } | Node::Call { args, .. } => {
                assert forall|i: int| 0 <= i < args@.len() implies self.holds(#[trigger] args@[i]) by {
                    assert(0 <= args@[i].at() < at);
                }
            }
            Node::Quantified { vars, .. } => {
                assert forall|i: int| 0 <= i < vars@.len() implies self.holds(#[trigger] vars@[i]) by {
                    assert(0 <= vars@[i].at() < at);
                }
                self.lemma_tms_are_trees_at(vars@);
            }
            _ => {}
        }
    }

    proof fn lemma_right_arena(&self)
        requires
            self.well(),
        ensures
            sig_right(self.sig()),
    {
    }

    /// A map's key is a key.
    proof fn lemma_array_keyed(&self, array: SortId)
        requires
            self.well(),
        ensures
            sort_node_of(self.sig(), array) matches Some(SortNode::Array { index, .. }) ==> is_key(self.sig(), index),
    {
        if 0 <= array.at() < self.sig().sorts.len() {
            assert(match self.sig().sorts[array.at()] {
                SortNode::Array { index, .. } => is_key(self.sig(), index),
                _ => true,
            });
        }
    }

    /// An operator over arguments of these sorts.
    proof fn lemma_sorted_list(&self, args: Seq<TermId>, tys: Seq<SortId>)
        requires
            args.len() == tys.len(),
            forall|k: int| 0 <= k < args.len() ==> sort_of(self.sig(), self.tm(#[trigger] args[k])) == Some(tys[k]),
        ensures
            sorts_of(self.sig(), self.tms(args)) == Some(tys),
    {
        let ts = self.tms(args);
        assert forall|i: int| 0 <= i < ts.len() implies sort_of(self.sig(), #[trigger] ts[i]) == Some(tys[i]) by {
            assert(ts[i] == self.tm(args[i]));
        }
        lemma_sorts_of(self.sig(), ts, tys);
    }

    /// An operator over arguments all of one sort.
    proof fn lemma_all_sorted(&self, args: Seq<TermId>, sort: SortId)
        requires
            self.all_held(args),
            forall|k: int| 0 <= k < args.len() ==> sort_of(self.sig(), self.tm(#[trigger] args[k])) == Some(sort),
        ensures
            sorts_of(self.sig(), self.tms(args)) == Some(Seq::new(args.len(), |k: int| sort)),
    {
        let ts = self.tms(args);
        let tys = Seq::new(args.len(), |k: int| sort);
        assert forall|i: int| 0 <= i < ts.len() implies sort_of(self.sig(), #[trigger] ts[i]) == Some(tys[i]) by {
            assert(ts[i] == self.tm(args[i]));
        }
        lemma_sorts_of(self.sig(), ts, tys);
    }
    @*/
}

/*@
/// Two nodes that read alike are one, under the law of keys.
proof fn lemma_same_is_equal(a: Node, b: Node)
    requires
        keys_are_lawful(),
        a.same_as(b),
    ensures
        a == b,
{
    match (a, b) {
        (Node::Op { args: x, .. }, Node::Op { args: y, .. }) => { assert(same_ids(x, y)); }
        (Node::Call { args: x, .. }, Node::Call { args: y, .. }) => { assert(same_ids(x, y)); }
        (Node::Quantified { vars: x, .. }, Node::Quantified { vars: y, .. }) => { assert(same_ids(x, y)); }
        _ => {}
    }
}

/// A copy of a held node lifts to its tree.
pub proof fn lemma_node_copy_lifts(terms: Terms, node: Node, term: TermId)
    requires
        terms.well(),
        terms.holds(term),
        node.same_as(terms.node_at(term)),
    ensures
        terms.tm(term) == terms.lift(node),
        terms.parts_held(node),
        node == terms.node_at(term),
{
    lemma_same_is_equal(node, terms.node_at(term));
    assert(entry_right(terms.trees@, terms.sig(), terms.entries@[term.at()], term.at()));
    terms.lemma_lift_is_lifted(node);
    terms.lemma_parts_held(node, term.at());
}

/// Parts below one place are below a later one.
proof fn lemma_lifted_below(node: Node, at: int, bound: int)
    requires
        parts_below(node, at),
        at <= bound,
    ensures
        parts_below(node, bound),
{
    match node {
        Node::Op { args, .. } | Node::Call { args, .. } => {
            assert forall|i: int| 0 <= i < args@.len() implies 0 <= #[trigger] args@[i].at() < bound by {
                assert(0 <= args@[i].at() < at);
            }
        }
        Node::Quantified { vars, .. } => {
            assert forall|i: int| 0 <= i < vars@.len() implies 0 <= #[trigger] vars@[i].at() < bound by {
                assert(0 <= vars@[i].at() < at);
            }
        }
        _ => {}
    }
}
@*/

impl Terms {
    /*@
    // ---- names ----

    pub closed spec fn name_count(&self) -> int {
        self.names@.len() as int
    }

    /// The text of a name.
    pub closed spec fn text_of(&self, name: NameId) -> Name {
        self.names@[name.0 as int]@
    }

    pub closed spec fn holds_name(&self, name: NameId) -> bool {
        name.0 < self.names@.len()
    }

    /// Each text has one name, and the map finds it.
    spec fn names_are_one_to_one(&self) -> bool {
        names_are_one_to_one_in(self.names@, self.name_ids@)
    }

    // ---- sorts ----

    /// How many sorts it holds.
    pub closed spec fn sort_count(&self) -> int {
        self.sorts@.len() as int
    }

    /// What a sort in it is.
    pub closed spec fn sort_at(&self, sort: SortId) -> SortNode {
        self.sorts@[sort.0 as int]
    }

    pub closed spec fn holds_sort(&self, sort: SortId) -> bool {
        sort.0 < self.sorts@.len()
    }

    /// Whether this sort is the one a question declared, or a datatype it declared, under this text.
    pub closed spec fn is_named(&self, sort: SortId, text: Name) -> bool {
        sort.0 < self.sorts@.len() && match self.sorts@[sort.0 as int] {
            SortNode::Declared(name) | SortNode::Datatype(name) => self.text_of(name) == text,
            SortNode::Bool | SortNode::Int | SortNode::Array { .. } => false,
        }
    }

    pub closed spec fn declares_sort(&self, sort: SortId, text: Name) -> bool {
        sort.0 < self.sorts@.len() && self.sorts@[sort.0 as int] is Declared && self.is_named(sort, text)
    }

    pub closed spec fn has_a_datatype_named(&self, text: Name) -> bool {
        exists|place: int| 0 <= place < self.sorts@.len() && #[trigger] self.sorts@[place] is Datatype
            && self.is_named(SortId(place as usize), text)
    }

    pub closed spec fn is_datatype(&self, sort: SortId) -> bool {
        sort.0 < self.sorts@.len() && self.sorts@[sort.0 as int] is Datatype
    }

    /// Each kind of sort has one id, and the map finds it.
    spec fn sorts_are_one_to_one(&self) -> bool {
        sorts_are_one_to_one_in(self.sorts@, self.sort_ids@)
    }

    /// What a sort names is in the arena, and what comes before it is what it reads.
    pub closed spec fn node_fits(&self, node: SortNode, place: int) -> bool {
        match node {
            SortNode::Bool | SortNode::Int => true,
            SortNode::Declared(name) => name.0 < self.names@.len() && !self.sort_ids@.contains_key(SortNode::Datatype(name)),
            SortNode::Datatype(name) => name.0 < self.names@.len() && !self.sort_ids@.contains_key(SortNode::Declared(name)),
            SortNode::Array { index, element } => index.0 < place && element.0 < place && self.can_key(index),
        }
    }

    // ---- symbols ----

    /// A symbol's sorts and names are in the arena.
    spec fn symbol_fits(&self, symbol: SymbolView) -> bool {
        match symbol {
            SymbolView::Function { params, result } => {
                &&& forall|at: int| 0 <= at < params.len() ==> self.holds_sort(#[trigger] params[at])
                &&& self.holds_sort(result)
            },
            SymbolView::Constructor { datatype, fields, selectors } => {
                &&& self.holds_sort(datatype)
                &&& forall|at: int| 0 <= at < fields.len() ==> self.holds_sort(#[trigger] fields[at])
                &&& forall|at: int| 0 <= at < selectors.len() ==> self.holds_name(#[trigger] selectors[at])
            },
            SymbolView::Selector { datatype, constructor, field } => {
                &&& self.holds_sort(datatype)
                &&& self.holds_name(constructor)
                &&& self.holds_sort(field)
            },
        }
    }

    // ---- datatypes ----

    /// A constructor of this datatype, each of its selectors reading its own field. `Signature` holds a field by its
    /// position, so it can't say that a selector reads two: no selector here does.
    pub closed spec fn is_constructor_of(&self, name: NameId, datatype: SortId) -> bool {
        &&& self.holds_name(name)
        &&& self.symbols@.contains_key(name)
        &&& match symbol_view(self.symbols@[name]) {
            SymbolView::Constructor { datatype: of, fields, selectors } => {
                &&& of == datatype
                &&& fields.len() == selectors.len()
                &&& forall|at: int| 0 <= at < fields.len() ==> {
                    &&& self.symbols@.contains_key(#[trigger] selectors[at])
                    &&& symbol_view(self.symbols@[selectors[at]]) == (SymbolView::Selector {
                        datatype,
                        constructor: name,
                        field: fields[at],
                    })
                }
                &&& forall|one: int, other: int| 0 <= one < other < selectors.len()
                    ==> #[trigger] selectors[one] != #[trigger] selectors[other]
            },
            SymbolView::Function { .. } | SymbolView::Selector { .. } => false,
        }
    }

    /// Whether a sort has a value that needs no datatype from this place on.
    spec fn has_a_value_below(&self, sort: SortId, below: int) -> bool
        decreases sort.0,
    {
        if sort.0 >= self.sorts@.len() {
            false
        } else {
            match self.sorts@[sort.0 as int] {
                SortNode::Array { element, .. } => element.0 < sort.0 && self.has_a_value_below(element, below),
                SortNode::Datatype(_) => sort.0 < below && self.constructors@.contains_key(sort),
                SortNode::Bool | SortNode::Int | SortNode::Declared(_) => true,
            }
        }
    }

    /// Whether a sort has a value that doesn't first need one of this datatype, as `has_a_value_without` asks.
    spec fn has_a_value_without_it(&self, datatype: SortId, sort: SortId) -> bool
        decreases sort.0,
    {
        if sort.0 >= self.sorts@.len() {
            false
        } else {
            match self.sorts@[sort.0 as int] {
                SortNode::Array { element, .. } => element.0 < sort.0 && self.has_a_value_without_it(datatype, element),
                SortNode::Datatype(_) => sort != datatype && self.constructors@.contains_key(sort),
                SortNode::Bool | SortNode::Int | SortNode::Declared(_) => true,
            }
        }
    }

    /// Whether every field of a declared constructor has a value that doesn't first need one of this datatype.
    spec fn has_values_without(&self, datatype: SortId, constructor: ConstructorDeclaration) -> bool {
        forall|at: int| 0 <= at < constructor.fields@.len()
            ==> self.has_a_value_without_it(datatype, #[trigger] constructor.fields@[at].sort)
    }

    /// Whether every field of this constructor has a value below its datatype.
    spec fn constructor_has_a_value(&self, name: NameId, datatype: SortId) -> bool {
        match symbol_view(self.symbols@[name]) {
            SymbolView::Constructor { fields, .. } => {
                forall|at: int| 0 <= at < fields.len() ==> self.has_a_value_below(#[trigger] fields[at], datatype.0 as int)
            },
            SymbolView::Function { .. } | SymbolView::Selector { .. } => false,
        }
    }

    /// A datatype whose constructors are declared: it says each once, and has a finite value without itself.
    spec fn is_closed(&self, datatype: SortId) -> bool {
        let names = self.constructors@[datatype]@;
        &&& self.constructors@.contains_key(datatype)
        &&& datatype.0 < self.sorts@.len()
        &&& self.sorts@[datatype.0 as int] is Datatype
        &&& names.len() > 0
        &&& forall|at: int| 0 <= at < names.len() ==> self.is_constructor_of(#[trigger] names[at], datatype)
        &&& forall|one: int, other: int| 0 <= one < other < names.len() ==> #[trigger] names[one] != #[trigger] names[other]
        &&& exists|at: int| 0 <= at < names.len() && self.constructor_has_a_value(#[trigger] names[at], datatype)
    }

    /// Whether this constructor holds what this declaration said of it.
    pub closed spec fn holds_declared_constructor(&self, name: NameId, datatype: SortId, declared: ConstructorDeclaration) -> bool {
        &&& self.text_of(name) == declared.name@
        &&& self.is_constructor_of(name, datatype)
        &&& match symbol_view(self.symbols@[name]) {
            SymbolView::Constructor { fields, selectors, .. } => {
                &&& fields.len() == declared.fields@.len()
                &&& forall|at: int| 0 <= at < fields.len() ==> {
                    &&& #[trigger] fields[at] == declared.fields@[at].sort
                    &&& self.holds_name(selectors[at])
                    &&& self.text_of(selectors[at]) == declared.fields@[at].selector@
                }
            },
            SymbolView::Function { .. } | SymbolView::Selector { .. } => false,
        }
    }

    /// Whether this datatype holds what this declaration said of it.
    pub closed spec fn holds_declared_datatype(&self, datatype: SortId, declared: Seq<ConstructorDeclaration>) -> bool {
        let names = self.constructors@[datatype]@;
        &&& self.constructors@.contains_key(datatype)
        &&& names.len() == declared.len()
        &&& forall|at: int| 0 <= at < names.len() ==> self.holds_declared_constructor(#[trigger] names[at], datatype, declared[at])
    }

    /// A datatype may take these constructors if it holds them already, or if no datatype declared yet needs it.
    pub closed spec fn may_close(&self, datatype: SortId) -> bool {
        self.constructors@.contains_key(datatype)
            || forall|other: SortId| #[trigger] self.constructors@.contains_key(other) ==> other.0 < datatype.0
    }

    // ---- what can key a map ----

    /// Whether a sort holds no map, and any datatype it holds is closed with its fields among these.
    spec fn is_key_among(&self, keys: ISet<SortId>, sort: SortId) -> bool {
        &&& sort.0 < self.sorts@.len()
        &&& match self.sorts@[sort.0 as int] {
            SortNode::Array { .. } => false,
            SortNode::Datatype(_) => self.constructors@.contains_key(sort)
                && forall|at: int| 0 <= at < self.constructors@[sort]@.len() ==> self.fields_are_among(keys, #[trigger] self.constructors@[sort]@[at]),
            SortNode::Bool | SortNode::Int | SortNode::Declared(_) => true,
        }
    }

    spec fn fields_are_among(&self, keys: ISet<SortId>, name: NameId) -> bool {
        self.symbols@.contains_key(name) && match symbol_view(self.symbols@[name]) {
            SymbolView::Constructor { fields, .. } => forall|at: int| 0 <= at < fields.len() ==> #[trigger] keys.contains(fields[at]),
            SymbolView::Function { .. } | SymbolView::Selector { .. } => false,
        }
    }

    /// A set of sorts that hold no map, however deep.
    spec fn are_keys(&self, keys: ISet<SortId>) -> bool {
        forall|sort: SortId| #[trigger] keys.contains(sort) ==> self.is_key_among(keys, sort)
    }

    /// Whether a sort can key a map.
    spec fn can_key(&self, sort: SortId) -> bool {
        exists|keys: ISet<SortId>| #[trigger] keys.contains(sort) && self.are_keys(keys)
    }

    /// What holds of what an arena's sorts, symbols and datatypes say.
    spec fn what_it_declares_is_well(&self) -> bool {
        &&& forall|place: int| 0 <= place < self.sorts@.len() ==> self.node_fits(#[trigger] self.sorts@[place], place)
        &&& forall|name: NameId| #[trigger] self.symbols@.contains_key(name)
            ==> self.holds_name(name) && self.symbol_fits(symbol_view(self.symbols@[name]))
        &&& forall|datatype: SortId| #[trigger] self.constructors@.contains_key(datatype) ==> self.is_closed(datatype)
        &&& self.sorts@.len() >= 2
        &&& self.sorts@[0] == SortNode::Bool
        &&& self.sorts@[1] == SortNode::Int
    }

    /// Whether this function is what this declaration said of it.
    pub closed spec fn declares_function(&self, id: NameId, text: Name, params: Seq<SortId>, result: SortId) -> bool {
        &&& self.holds_name(id)
        &&& self.text_of(id) == text
        &&& self.symbols@.contains_key(id)
        &&& symbol_view(self.symbols@[id]) == (SymbolView::Function { params, result })
    }

    /// What holds of what an arena declares however it was built, and whatever a run of it refused.
    pub closed spec fn reads_well(&self) -> bool {
        &&& self.names_are_one_to_one()
        &&& self.sorts_are_one_to_one()
        &&& self.what_it_declares_is_well()
    }

    /// Every datatype in it has its constructors, as one does once `declare_datatype` is done with it.
    pub closed spec fn complete(&self) -> bool {
        forall|place: int| 0 <= place < self.sorts@.len() && #[trigger] self.sorts@[place] is Datatype
            ==> self.constructors@.contains_key(SortId(place as usize))
    }

    /// Every datatype in it but this one has its constructors.
    pub closed spec fn complete_but(&self, open: SortId) -> bool {
        forall|place: int| 0 <= place < self.sorts@.len() && #[trigger] self.sorts@[place] is Datatype && place != open.0
            ==> self.constructors@.contains_key(SortId(place as usize))
    }

    /// It holds what that one held, as that one held it, and maybe more after it.
    pub closed spec fn extends(&self, before: &Terms) -> bool {
        &&& self.names@.len() >= before.names@.len()
        &&& forall|at: int| 0 <= at < before.names@.len() ==> #[trigger] self.names@[at] == before.names@[at]
        &&& self.sorts@.len() >= before.sorts@.len()
        &&& forall|at: int| 0 <= at < before.sorts@.len() ==> #[trigger] self.sorts@[at] == before.sorts@[at]
        &&& forall|name: NameId| #[trigger] before.symbols@.contains_key(name)
            ==> self.symbols@.contains_key(name) && self.symbols@[name] == before.symbols@[name]
        &&& forall|datatype: SortId| #[trigger] before.constructors@.contains_key(datatype)
            ==> self.constructors@.contains_key(datatype) && self.constructors@[datatype]@ == before.constructors@[datatype]@
    }

    /// It grew only by names and maps, and declared nothing else.
    pub closed spec fn adds_only_terms(&self, before: &Terms) -> bool {
        &&& self.extends(before)
        &&& self.symbols@ == before.symbols@
        &&& self.constructors@ == before.constructors@
        &&& forall|at: int| before.sorts@.len() <= at < self.sorts@.len() ==> #[trigger] self.sorts@[at] is Array
    }

    /// A sort made past another arena's is a map, or has a name among these.
    spec fn new_sort_is_named(&self, node: SortNode, sorts: Seq<Name>, datatypes: Seq<Name>) -> bool {
        match node {
            SortNode::Declared(name) => sorts.contains(self.text_of(name)),
            SortNode::Datatype(name) => datatypes.contains(self.text_of(name)),
            SortNode::Bool | SortNode::Int | SortNode::Array { .. } => true,
        }
    }

    /// What it declares past that one has these names, and nothing else does.
    pub closed spec fn declares_only(&self, before: &Terms, sorts: Seq<Name>, functions: Seq<Name>, datatypes: Seq<Name>) -> bool {
        &&& self.extends(before)
        &&& forall|at: int| before.sorts@.len() <= at < self.sorts@.len() ==> self.new_sort_is_named(#[trigger] self.sorts@[at], sorts, datatypes)
        &&& forall|name: NameId| #[trigger] self.names_a_function(name) && !before.names_a_function(name) ==> functions.contains(self.text_of(name))
    }

    /// It grew by names and by nothing else.
    pub closed spec fn adds_only_names(&self, before: &Terms) -> bool {
        &&& self.sorts@ == before.sorts@
        &&& self.sort_ids@ == before.sort_ids@
        &&& self.symbols@ == before.symbols@
        &&& self.constructors@ == before.constructors@
    }

    /// It holds this one sort more, after what that one held.
    pub closed spec fn one_sort_more_than(&self, before: &Terms, node: SortNode) -> bool {
        self.sorts@ == before.sorts@.push(node)
    }

    /// Whatever sorts it grew by, what it declares of its names is as it was.
    pub closed spec fn same_constructors_and_symbols(&self, before: &Terms) -> bool {
        self.symbols@ == before.symbols@ && self.constructors@ == before.constructors@
    }

    /// What it declares, as one value.
    pub closed spec fn declarations(&self) -> Declarations {
        Declarations {
            names: self.names@,
            name_ids: self.name_ids@,
            sorts: self.sorts@,
            sort_ids: self.sort_ids@,
            symbols: self.symbols@,
            constructors: self.constructors@,
        }
    }

    /// Nothing about what it declares has changed.
    pub closed spec fn same_declarations(&self, before: &Terms) -> bool {
        self.declarations() == before.declarations()
    }

    // ---- how what an arena holds carries on as it grows ----

    pub proof fn extends_itself(&self)
        ensures
            self.extends(self),
            self.adds_only_terms(self),
    {
    }

    pub proof fn extends_on(&self, middle: &Terms, before: &Terms)
        requires
            self.extends(middle),
            middle.extends(before),
        ensures
            self.extends(before),
    {
        assert forall|at: int| 0 <= at < before.names@.len() implies #[trigger] self.names@[at] == before.names@[at] by {
            assert(middle.names@[at] == before.names@[at]);
        }
        assert forall|at: int| 0 <= at < before.sorts@.len() implies #[trigger] self.sorts@[at] == before.sorts@[at] by {
            assert(middle.sorts@[at] == before.sorts@[at]);
        }
    }

    pub proof fn adds_only_terms_on(&self, middle: &Terms, before: &Terms)
        requires
            self.adds_only_terms(middle),
            middle.adds_only_terms(before),
        ensures
            self.adds_only_terms(before),
    {
        self.extends_on(middle, before);
        assert forall|at: int| before.sorts@.len() <= at < self.sorts@.len() implies !(#[trigger] self.sorts@[at] is Datatype) by {
            if at < middle.sorts@.len() {
                assert(self.sorts@[at] == middle.sorts@[at]);
            }
        }
    }

    pub proof fn complete_carries_on(&self, before: &Terms)
        requires
            self.adds_only_terms(before),
            before.complete(),
        ensures
            self.complete(),
    {
        assert forall|place: int| 0 <= place < self.sorts@.len() && #[trigger] self.sorts@[place] is Datatype
            implies self.constructors@.contains_key(SortId(place as usize)) by {
            if place < before.sorts@.len() {
                assert(self.sorts@[place] == before.sorts@[place]);
            }
        }
    }

    pub proof fn complete_but_carries_on(&self, before: &Terms, open: SortId)
        requires
            self.adds_only_terms(before),
            before.complete_but(open),
        ensures
            self.complete_but(open),
    {
        assert forall|place: int| 0 <= place < self.sorts@.len() && #[trigger] self.sorts@[place] is Datatype && place != open.0
            implies self.constructors@.contains_key(SortId(place as usize)) by {
            if place < before.sorts@.len() {
                assert(self.sorts@[place] == before.sorts@[place]);
            }
        }
    }

    pub proof fn may_close_carries_on(&self, before: &Terms, datatype: SortId)
        requires
            self.adds_only_terms(before),
            before.may_close(datatype),
        ensures
            self.may_close(datatype),
    {
    }

    pub proof fn is_datatype_carries_on(&self, before: &Terms, datatype: SortId)
        requires
            self.extends(before),
            before.is_datatype(datatype),
        ensures
            self.is_datatype(datatype),
    {
        assert(self.sorts@[datatype.0 as int] == before.sorts@[datatype.0 as int]);
    }

    proof fn has_a_value_below_carries_on(&self, before: &Terms, sort: SortId, below: int)
        requires
            self.extends(before),
            before.has_a_value_below(sort, below),
        ensures
            self.has_a_value_below(sort, below),
        decreases sort.0,
    {
        assert(self.sorts@[sort.0 as int] == before.sorts@[sort.0 as int]);
        if let SortNode::Array { element, .. } = before.sorts@[sort.0 as int] {
            self.has_a_value_below_carries_on(before, element, below);
        }
    }

    proof fn is_constructor_of_carries_on(&self, before: &Terms, name: NameId, datatype: SortId)
        requires
            self.extends(before),
            before.is_constructor_of(name, datatype),
        ensures
            self.is_constructor_of(name, datatype),
    {
        assert(self.symbols@[name] == before.symbols@[name]);
        if let SymbolView::Constructor { fields, selectors, .. } = symbol_view(before.symbols@[name]) {
            assert forall|at: int| 0 <= at < fields.len() implies {
                &&& self.symbols@.contains_key(#[trigger] selectors[at])
                &&& symbol_view(self.symbols@[selectors[at]]) == (SymbolView::Selector {
                    datatype,
                    constructor: name,
                    field: fields[at],
                })
            } by {
                assert(before.symbols@.contains_key(selectors[at]));
            }
        }
    }

    proof fn holds_declared_constructor_carries_on(&self, before: &Terms, name: NameId, datatype: SortId, declared: ConstructorDeclaration)
        requires
            self.extends(before),
            before.holds_declared_constructor(name, datatype, declared),
        ensures
            self.holds_declared_constructor(name, datatype, declared),
    {
        self.is_constructor_of_carries_on(before, name, datatype);
        assert(self.names@[name.0 as int] == before.names@[name.0 as int]);
        assert(self.symbols@[name] == before.symbols@[name]);
        if let SymbolView::Constructor { fields, selectors, .. } = symbol_view(before.symbols@[name]) {
            assert forall|at: int| 0 <= at < fields.len() implies {
                &&& #[trigger] fields[at] == declared.fields@[at].sort
                &&& self.holds_name(selectors[at])
                &&& self.text_of(selectors[at]) == declared.fields@[at].selector@
            } by {
                assert(fields[at] == declared.fields@[at].sort);
                assert(before.holds_name(selectors[at]));
                assert(before.text_of(selectors[at]) == declared.fields@[at].selector@);
                assert(self.names@[selectors[at].0 as int] == before.names@[selectors[at].0 as int]);
            }
        }
    }

    proof fn is_closed_carries_on(&self, before: &Terms, datatype: SortId)
        requires
            self.extends(before),
            before.is_closed(datatype),
        ensures
            self.is_closed(datatype),
    {
        let names = before.constructors@[datatype]@;
        assert(self.constructors@[datatype]@ == names);
        assert(self.sorts@[datatype.0 as int] == before.sorts@[datatype.0 as int]);
        assert forall|at: int| 0 <= at < names.len() implies self.is_constructor_of(#[trigger] names[at], datatype) by {
            self.is_constructor_of_carries_on(before, names[at], datatype);
        }
        let with_a_value = choose|at: int| 0 <= at < names.len() && before.constructor_has_a_value(#[trigger] names[at], datatype);
        assert(before.is_constructor_of(names[with_a_value], datatype));
        assert(self.symbols@[names[with_a_value]] == before.symbols@[names[with_a_value]]);
        if let SymbolView::Constructor { fields, .. } = symbol_view(before.symbols@[names[with_a_value]]) {
            assert forall|at: int| 0 <= at < fields.len() implies self.has_a_value_below(#[trigger] fields[at], datatype.0 as int) by {
                self.has_a_value_below_carries_on(before, fields[at], datatype.0 as int);
            }
        }
        assert(self.constructor_has_a_value(names[with_a_value], datatype));
    }

    proof fn are_keys_carries_on(&self, before: &Terms, keys: ISet<SortId>)
        requires
            self.extends(before),
            before.are_keys(keys),
        ensures
            self.are_keys(keys),
    {
        assert forall|sort: SortId| #[trigger] keys.contains(sort) implies self.is_key_among(keys, sort) by {
            assert(before.is_key_among(keys, sort));
            assert(self.sorts@[sort.0 as int] == before.sorts@[sort.0 as int]);
            if before.sorts@[sort.0 as int] is Datatype {
                assert(self.constructors@[sort]@ == before.constructors@[sort]@);
                assert forall|at: int| 0 <= at < self.constructors@[sort]@.len() implies self.fields_are_among(keys, #[trigger] self.constructors@[sort]@[at]) by {
                    let name = before.constructors@[sort]@[at];
                    assert(before.fields_are_among(keys, name));
                    assert(self.symbols@[name] == before.symbols@[name]);
                }
            }
        }
    }

    proof fn can_key_carries_on(&self, before: &Terms, sort: SortId)
        requires
            self.extends(before),
            before.can_key(sort),
        ensures
            self.can_key(sort),
    {
        let keys = choose|keys: ISet<SortId>| #[trigger] keys.contains(sort) && before.are_keys(keys);
        self.are_keys_carries_on(before, keys);
    }

    /// What was well stays so when an arena grows and its map of sorts stays as it was.
    proof fn what_it_declares_carries_on(&self, before: &Terms)
        requires
            self.extends(before),
            before.what_it_declares_is_well(),
            self.sorts@ == before.sorts@,
            self.sort_ids@ == before.sort_ids@,
            forall|name: NameId| #[trigger] self.symbols@.contains_key(name) && !before.symbols@.contains_key(name)
                ==> self.holds_name(name) && self.symbol_fits(symbol_view(self.symbols@[name])),
            forall|datatype: SortId| #[trigger] self.constructors@.contains_key(datatype) && !before.constructors@.contains_key(datatype)
                ==> self.is_closed(datatype),
        ensures
            self.what_it_declares_is_well(),
    {
        assert forall|place: int| 0 <= place < self.sorts@.len() implies self.node_fits(#[trigger] self.sorts@[place], place) by {
            let node = before.sorts@[place];
            assert(before.node_fits(node, place));
            if let SortNode::Array { index, .. } = node {
                self.can_key_carries_on(before, index);
            }
        }
        assert forall|name: NameId| #[trigger] self.symbols@.contains_key(name)
            implies self.holds_name(name) && self.symbol_fits(symbol_view(self.symbols@[name])) by {
            if before.symbols@.contains_key(name) {
                assert(self.symbols@[name] == before.symbols@[name]);
                assert(before.symbol_fits(symbol_view(before.symbols@[name])));
            }
        }
        assert forall|datatype: SortId| #[trigger] self.constructors@.contains_key(datatype) implies self.is_closed(datatype) by {
            if before.constructors@.contains_key(datatype) {
                self.is_closed_carries_on(before, datatype);
            }
        }
    }

    proof fn a_name_adds_only_terms(&self, before: &Terms)
        requires
            self.extends(before),
            self.adds_only_names(before),
        ensures
            self.adds_only_terms(before),
    {
    }

    proof fn same_declarations_keep_it(&self, before: &Terms)
        requires
            self.same_declarations(before),
            before.reads_well(),
        ensures
            self.reads_well(),
            self.adds_only_terms(before),
    {
        self.what_it_declares_carries_on(before);
    }
    @*/

    /*@
    // ---- how each step of an arena's growth keeps it well ----

    /// A new name changes nothing that was declared.
    proof fn names_grew_only(&self, before: &Terms)
        requires
            before.reads_well(),
            self.extends(before),
            self.sorts@ == before.sorts@,
            self.sort_ids@ == before.sort_ids@,
            self.symbols@ == before.symbols@,
            self.constructors@ == before.constructors@,
        ensures
            self.what_it_declares_is_well(),
    {
        self.what_it_declares_carries_on(before);
    }

    /// A new sort that fits keeps what was there.
    proof fn sort_grew_only(&self, before: &Terms, node: SortNode)
        requires
            before.reads_well(),
            self.names@ == before.names@,
            self.symbols@ == before.symbols@,
            self.constructors@ == before.constructors@,
            self.sorts@ == before.sorts@.push(node),
            self.sort_ids@ == before.sort_ids@.insert(node, SortId(before.sorts@.len() as usize)),
            !before.sort_ids@.contains_key(node),
            before.node_fits(node, before.sorts@.len() as int),
        ensures
            self.extends(before),
            self.what_it_declares_is_well(),
    {
        assert forall|at: int| 0 <= at < before.sorts@.len() implies #[trigger] self.sorts@[at] == before.sorts@[at] by {
            assert(self.sorts@[at] == before.sorts@[at]);
        }
        assert(self.extends(before));
        assert forall|place: int| 0 <= place < self.sorts@.len() implies self.node_fits(#[trigger] self.sorts@[place], place) by {
            let at_place = self.sorts@[place];
            if place < before.sorts@.len() {
                assert(self.sorts@[place] == before.sorts@[place]);
                assert(before.node_fits(at_place, place));
                assert(before.sort_ids@.contains_key(at_place));
            }
            match at_place {
                SortNode::Array { index, .. } => self.can_key_carries_on(before, index),
                SortNode::Declared(_) | SortNode::Datatype(_) | SortNode::Bool | SortNode::Int => {},
            }
        }
        assert forall|name: NameId| #[trigger] self.symbols@.contains_key(name)
            implies self.holds_name(name) && self.symbol_fits(symbol_view(self.symbols@[name])) by {
            assert(before.symbol_fits(symbol_view(before.symbols@[name])));
        }
        assert forall|datatype: SortId| #[trigger] self.constructors@.contains_key(datatype) implies self.is_closed(datatype) by {
            self.is_closed_carries_on(before, datatype);
        }
    }

    /// A new symbol that fits keeps what was there.
    proof fn a_symbol_grew_only(&self, before: &Terms, name: NameId, symbol: Symbol)
        requires
            before.reads_well(),
            self.names@ == before.names@,
            self.name_ids@ == before.name_ids@,
            self.sorts@ == before.sorts@,
            self.sort_ids@ == before.sort_ids@,
            self.constructors@ == before.constructors@,
            self.symbols@ == before.symbols@.insert(name, symbol),
            !before.symbols@.contains_key(name),
            before.holds_name(name),
            before.symbol_fits(symbol_view(symbol)),
        ensures
            self.extends(before),
            self.what_it_declares_is_well(),
    {
        assert(self.extends(before));
        self.what_it_declares_carries_on(before);
    }

    /// Whether what was seen holds no map, but for this sort, and what it holds is seen or still to be.
    spec fn closed_under_but(&self, seen: Seq<bool>, waiting: Seq<SortId>, but: int) -> bool {
        forall|place: int| 0 <= place < self.sorts@.len() && #[trigger] seen[place] && place != but
            ==> self.place_is_closed_under(seen, waiting, place)
    }

    spec fn place_is_closed_under(&self, seen: Seq<bool>, waiting: Seq<SortId>, place: int) -> bool {
        let sort = SortId(place as usize);
        match self.sorts@[place] {
            SortNode::Array { .. } => false,
            SortNode::Datatype(_) => self.constructors@.contains_key(sort)
                && forall|at: int| 0 <= at < self.constructors@[sort]@.len()
                    ==> self.fields_are_seen_or_waiting(seen, waiting, #[trigger] self.constructors@[sort]@[at]),
            SortNode::Bool | SortNode::Int | SortNode::Declared(_) => true,
        }
    }

    spec fn fields_are_seen_or_waiting(&self, seen: Seq<bool>, waiting: Seq<SortId>, name: NameId) -> bool {
        self.symbols@.contains_key(name) && match symbol_view(self.symbols@[name]) {
            SymbolView::Constructor { fields, .. } => forall|at: int| 0 <= at < fields.len()
                ==> seen_or_waiting(seen, waiting, #[trigger] fields[at]),
            SymbolView::Function { .. } | SymbolView::Selector { .. } => false,
        }
    }

    /// What is waiting moved on: anything that was waiting still is, or has been seen.
    proof fn closed_moves_on(&self, seen: Seq<bool>, waiting: Seq<SortId>, seen_now: Seq<bool>, waiting_now: Seq<SortId>, but: int, but_now: int)
        requires
            seen.len() == self.sorts@.len(),
            seen_now.len() == self.sorts@.len(),
            self.closed_under_but(seen, waiting, but),
            forall|place: int| 0 <= place < seen.len() && #[trigger] seen_now[place] && place != but_now ==> seen[place] && place != but,
            forall|sort: SortId| seen_or_waiting(seen, waiting, sort) ==> #[trigger] seen_or_waiting(seen_now, waiting_now, sort),
        ensures
            self.closed_under_but(seen_now, waiting_now, but_now),
    {
        assert forall|place: int| 0 <= place < self.sorts@.len() && #[trigger] seen_now[place] && place != but_now
            implies self.place_is_closed_under(seen_now, waiting_now, place) by {
            assert(seen[place]);
            assert(self.place_is_closed_under(seen, waiting, place));
            let sort = SortId(place as usize);
            if self.sorts@[place] is Datatype {
                assert forall|at: int| 0 <= at < self.constructors@[sort]@.len()
                    implies self.fields_are_seen_or_waiting(seen_now, waiting_now, #[trigger] self.constructors@[sort]@[at]) by {
                    let name = self.constructors@[sort]@[at];
                    assert(self.fields_are_seen_or_waiting(seen, waiting, name));
                    if let SymbolView::Constructor { fields, .. } = symbol_view(self.symbols@[name]) {
                        assert forall|field: int| 0 <= field < fields.len() implies seen_or_waiting(seen_now, waiting_now, #[trigger] fields[field]) by {
                            assert(seen_or_waiting(seen, waiting, fields[field]));
                        }
                    }
                }
            }
        }
    }

    /// A set of the sorts seen, with nothing left waiting, is a set of keys.
    proof fn keys_from_what_was_seen(&self, seen: Seq<bool>, index: SortId)
        requires
            seen.len() == self.sorts@.len(),
            self.closed_under_but(seen, Seq::empty(), -1),
            index.0 < seen.len(),
            seen[index.0 as int],
        ensures
            self.can_key(index),
    {
        let keys = ISet::new(|sort: SortId| sort.0 < seen.len() && seen[sort.0 as int]);
        assert forall|sort: SortId| #[trigger] keys.contains(sort) implies self.is_key_among(keys, sort) by {
            let place = sort.0 as int;
            assert(SortId(place as usize) == sort);
            assert(self.place_is_closed_under(seen, Seq::empty(), place));
            if self.sorts@[place] is Datatype {
                assert forall|at: int| 0 <= at < self.constructors@[sort]@.len()
                    implies self.fields_are_among(keys, #[trigger] self.constructors@[sort]@[at]) by {
                    let name = self.constructors@[sort]@[at];
                    assert(self.fields_are_seen_or_waiting(seen, Seq::empty(), name));
                    if let SymbolView::Constructor { fields, .. } = symbol_view(self.symbols@[name]) {
                        assert forall|field: int| 0 <= field < fields.len() implies #[trigger] keys.contains(fields[field]) by {
                            assert(seen_or_waiting(seen, Seq::empty(), fields[field]));
                        }
                    }
                }
            }
        }
        assert(keys.contains(index));
    }

    /// A map sort adds only a term's worth.
    proof fn a_datatype_sort_may_close(&self, before: &Terms, named: &Terms, sort: SortId)
        requires
            before.reads_well(),
            before.complete(),
            named.extends(before),
            named.sorts@ == before.sorts@,
            named.sort_ids@ == before.sort_ids@,
            named.symbols@ == before.symbols@,
            named.constructors@ == before.constructors@,
            self.reads_well(),
            self.constructors@ == named.constructors@,
            self.symbols@ == named.symbols@,
            self.holds_sort(sort),
            self.sort_at(sort) is Datatype,
            named.holds_sort(sort) ==> self.sorts@ == named.sorts@,
            !named.holds_sort(sort) ==> sort.0 == named.sorts@.len() && self.sorts@ == named.sorts@.push(self.sort_at(sort)),
        ensures
            self.complete_but(sort),
            self.may_close(sort),
    {
        if named.holds_sort(sort) {
            assert(self.sorts@[sort.0 as int] == before.sorts@[sort.0 as int]);
            assert(self.constructors@.contains_key(SortId(sort.0)));
            assert(SortId(sort.0) == sort);
        } else {
            assert forall|other: SortId| #[trigger] self.constructors@.contains_key(other) implies other.0 < sort.0 by {
                assert(before.is_closed(other));
            }
        }
        assert forall|place: int| 0 <= place < self.sorts@.len() && #[trigger] self.sorts@[place] is Datatype && place != sort.0
            implies self.constructors@.contains_key(SortId(place as usize)) by {
            assert(self.sorts@[place] == before.sorts@[place]);
        }
    }
    @*/

    /*@
    pub closed spec fn same_sorts_as(&self, before: &Terms) -> bool {
        self.sorts@ == before.sorts@ && self.sort_ids@ == before.sort_ids@
    }

    /// Whether this selector holds what this field said of it, reading this field of this constructor.
    spec fn selector_holds(&self, selector: NameId, datatype: SortId, constructor: NameId, field: SortId, declared: FieldDeclaration) -> bool {
        &&& field == declared.sort
        &&& self.holds_name(selector)
        &&& self.text_of(selector) == declared.selector@
        &&& self.symbols@.contains_key(selector)
        &&& symbol_view(self.symbols@[selector]) == (SymbolView::Selector { datatype, constructor, field })
    }

    proof fn declared_constructors_carry_on(&self, before: &Terms, names: Seq<NameId>, datatype: SortId, declared: Seq<ConstructorDeclaration>, upto: int)
        requires
            self.extends(before),
            upto <= names.len() || upto == names.len(),
            forall|at: int| 0 <= at < upto ==> before.holds_declared_constructor(#[trigger] names[at], datatype, declared[at]),
        ensures
            forall|at: int| 0 <= at < upto ==> self.holds_declared_constructor(#[trigger] names[at], datatype, declared[at]),
    {
        assert forall|at: int| 0 <= at < upto implies self.holds_declared_constructor(#[trigger] names[at], datatype, declared[at]) by {
            self.holds_declared_constructor_carries_on(before, names[at], datatype, declared[at]);
        }
    }

    proof fn selectors_carry_on(&self, before: &Terms, selectors: Seq<NameId>, fields: Seq<SortId>, datatype: SortId, constructor: NameId, declared: Seq<FieldDeclaration>, upto: int)
        requires
            self.extends(before),
            forall|place: int| 0 <= place < upto ==> before.selector_holds(selectors[place], datatype, constructor, #[trigger] fields[place], declared[place]),
        ensures
            forall|place: int| 0 <= place < upto ==> self.selector_holds(selectors[place], datatype, constructor, #[trigger] fields[place], declared[place]),
    {
        assert forall|place: int| 0 <= place < upto implies self.selector_holds(selectors[place], datatype, constructor, #[trigger] fields[place], declared[place]) by {
            assert(before.selector_holds(selectors[place], datatype, constructor, fields[place], declared[place]));
            assert(self.names@[selectors[place].0 as int] == before.names@[selectors[place].0 as int]);
            assert(self.symbols@[selectors[place]] == before.symbols@[selectors[place]]);
        }
    }
    @*/

    /*@
    /// Whether this constructor's symbol holds these fields and selectors, after the loop that read them.
    proof fn a_constructor_holds(
        &self,
        before: &Terms,
        name: NameId,
        datatype: SortId,
        fields: Seq<SortId>,
        selectors: Seq<NameId>,
        declared: Seq<ConstructorDeclaration>,
        at: int,
    )
        requires
            self.extends(before),
            before.holds_name(name),
            before.text_of(name) == declared[at].name@,
            self.symbols@.contains_key(name),
            symbol_view(self.symbols@[name]) == (SymbolView::Constructor { datatype, fields, selectors }),
            0 <= at < declared.len(),
            fields.len() == selectors.len(),
            fields.len() == declared[at].fields@.len(),
            says_each_name_once(declared),
            forall|place: int| 0 <= place < fields.len() ==> before.selector_holds(selectors[place], datatype, name, #[trigger] fields[place], declared[at].fields@[place]),
        ensures
            self.holds_declared_constructor(name, datatype, declared[at]),
    {
        assert(self.names@[name.0 as int] == before.names@[name.0 as int]);
        assert forall|place: int| 0 <= place < fields.len() implies {
            &&& self.symbols@.contains_key(#[trigger] selectors[place])
            &&& symbol_view(self.symbols@[selectors[place]]) == (SymbolView::Selector {
                datatype,
                constructor: name,
                field: fields[place],
            })
        } by {
            assert(before.selector_holds(selectors[place], datatype, name, fields[place], declared[at].fields@[place]));
            assert(self.symbols@[selectors[place]] == before.symbols@[selectors[place]]);
        }
        assert forall|one: int, other: int| 0 <= one < other < selectors.len()
            implies #[trigger] selectors[one] != #[trigger] selectors[other] by {
            assert(before.selector_holds(selectors[one], datatype, name, fields[one], declared[at].fields@[one]));
            assert(before.selector_holds(selectors[other], datatype, name, fields[other], declared[at].fields@[other]));
            one_selector_is_said_once(declared, at, one, other);
        }
        assert forall|place: int| 0 <= place < fields.len() implies {
            &&& #[trigger] fields[place] == declared[at].fields@[place].sort
            &&& self.holds_name(selectors[place])
            &&& self.text_of(selectors[place]) == declared[at].fields@[place].selector@
        } by {
            assert(before.selector_holds(selectors[place], datatype, name, fields[place], declared[at].fields@[place]));
            assert(self.names@[selectors[place].0 as int] == before.names@[selectors[place].0 as int]);
        }
    }

    /// A datatype with all its constructors in the symbols takes them, and stays well.
    proof fn closing_a_datatype(&self, first: &Terms, all_declared: &Terms, datatype: SortId, names: Seq<NameId>, declared: Seq<ConstructorDeclaration>)
        requires
            first.reads_well(),
            first.is_datatype(datatype),
            first.may_close(datatype),
            all_declared.reads_well(),
            all_declared.extends(first),
            all_declared.same_sorts_as(first),
            all_declared.constructors@ == first.constructors@,
            self.names@ == all_declared.names@,
            self.name_ids@ == all_declared.name_ids@,
            self.sorts@ == all_declared.sorts@,
            self.sort_ids@ == all_declared.sort_ids@,
            self.symbols@ == all_declared.symbols@,
            self.constructors@.contains_key(datatype),
            self.constructors@[datatype]@ == names,
            self.constructors@.remove(datatype) == all_declared.constructors@.remove(datatype),
            all_declared.constructors@.contains_key(datatype) ==> all_declared.constructors@[datatype]@ == names,
            names.len() == declared.len(),
            declared.len() > 0,
            says_each_name_once(declared),
            forall|at: int| 0 <= at < names.len() ==> all_declared.holds_declared_constructor(#[trigger] names[at], datatype, declared[at]),
            exists|one: int| 0 <= one < declared.len() && first.has_values_without(datatype, #[trigger] declared[one]),
        ensures
            self.reads_well(),
            self.extends(first),
            self.same_sorts_as(first),
            first.complete_but(datatype) ==> self.complete(),
            self.holds_declared_datatype(datatype, declared),
    {
        assert forall|other: SortId| #[trigger] all_declared.constructors@.contains_key(other)
            implies self.constructors@.contains_key(other) && self.constructors@[other]@ == all_declared.constructors@[other]@ by {
            if other != datatype {
                assert(self.constructors@.remove(datatype).contains_key(other));
                assert(self.constructors@[other] == self.constructors@.remove(datatype)[other]);
                assert(all_declared.constructors@[other] == all_declared.constructors@.remove(datatype)[other]);
            }
        }
        assert(self.extends(all_declared));
        self.extends_on(all_declared, first);
        assert forall|at: int| 0 <= at < names.len() implies self.holds_declared_constructor(#[trigger] names[at], datatype, declared[at]) by {
            self.holds_declared_constructor_carries_on(all_declared, names[at], datatype, declared[at]);
        }
        if all_declared.constructors@.contains_key(datatype) {
            assert(all_declared.is_closed(datatype));
            self.is_closed_carries_on(all_declared, datatype);
        } else {
            assert forall|place: int| 0 <= place < names.len() implies self.is_constructor_of(#[trigger] names[place], datatype) by {
                assert(self.holds_declared_constructor(names[place], datatype, declared[place]));
            }
            assert forall|one: int, other: int| 0 <= one < other < names.len()
                implies #[trigger] names[one] != #[trigger] names[other] by {
                assert(self.holds_declared_constructor(names[one], datatype, declared[one]));
                assert(self.holds_declared_constructor(names[other], datatype, declared[other]));
                one_constructor_is_said_once(declared, one, other);
            }
            let one = choose|one: int| 0 <= one < declared.len() && first.has_values_without(datatype, #[trigger] declared[one]);
            assert(self.holds_declared_constructor(names[one], datatype, declared[one]));
            if let SymbolView::Constructor { fields, .. } = symbol_view(self.symbols@[names[one]]) {
                assert forall|at: int| 0 <= at < fields.len() implies self.has_a_value_below(#[trigger] fields[at], datatype.0 as int) by {
                    assert(fields[at] == declared[one].fields@[at].sort);
                    assert(first.has_a_value_without_it(datatype, declared[one].fields@[at].sort));
                    first.without_it_means_below_it(datatype, fields[at]);
                    self.has_a_value_below_carries_on(first, fields[at], datatype.0 as int);
                }
            }
            assert(self.constructor_has_a_value(names[one], datatype));
            assert(self.is_closed(datatype));
        }
        assert forall|name: NameId| #[trigger] self.symbols@.contains_key(name) && !all_declared.symbols@.contains_key(name)
            implies self.holds_name(name) && self.symbol_fits(symbol_view(self.symbols@[name])) by {
        }
        assert forall|other: SortId| #[trigger] self.constructors@.contains_key(other) && !all_declared.constructors@.contains_key(other)
            implies self.is_closed(other) by {
            if other != datatype {
                assert(self.constructors@.remove(datatype).contains_key(other));
            }
        }
        self.what_it_declares_carries_on(all_declared);
        if first.complete_but(datatype) {
            assert forall|place: int| 0 <= place < self.sorts@.len() && #[trigger] self.sorts@[place] is Datatype
                implies self.constructors@.contains_key(SortId(place as usize)) by {
                if place == datatype.0 {
                    assert(SortId(place as usize) == datatype);
                }
            }
        }
    }

    /// With no datatype from here on closed, a value without this one is a value below it.
    proof fn without_it_means_below_it(&self, datatype: SortId, sort: SortId)
        requires
            self.may_close(datatype),
            !self.constructors@.contains_key(datatype),
            self.has_a_value_without_it(datatype, sort),
        ensures
            self.has_a_value_below(sort, datatype.0 as int),
        decreases sort.0,
    {
        if let SortNode::Array { element, .. } = self.sorts@[sort.0 as int] {
            self.without_it_means_below_it(datatype, element);
        }
    }

    /// Past its own place, what was closed stays so.
    proof fn closed_with_its_place(&self, seen: Seq<bool>, waiting: Seq<SortId>, place: int)
        requires
            self.closed_under_but(seen, waiting, place),
            self.place_is_closed_under(seen, waiting, place),
        ensures
            self.closed_under_but(seen, waiting, -1),
    {
        assert forall|other: int| 0 <= other < self.sorts@.len() && #[trigger] seen[other] && other != -1
            implies self.place_is_closed_under(seen, waiting, other) by {
        }
    }

    /// More waiting keeps what was closed, and the fields already seen to.
    proof fn more_waiting_keeps_what_was_closed(&self, seen: Seq<bool>, before: Seq<SortId>, after: Seq<SortId>, held: Seq<NameId>, upto: int, but: SortId, index: SortId)
        requires
            seen.len() == self.sorts@.len(),
            forall|element: SortId| before.contains(element) ==> #[trigger] after.contains(element),
            self.closed_under_but(seen, before, but.0 as int),
            forall|at: int| 0 <= at < upto ==> self.fields_are_seen_or_waiting(seen, before, #[trigger] held[at]),
            seen_or_waiting(seen, before, index),
        ensures
            self.closed_under_but(seen, after, but.0 as int),
            forall|at: int| 0 <= at < upto ==> self.fields_are_seen_or_waiting(seen, after, #[trigger] held[at]),
            seen_or_waiting(seen, after, index),
    {
        self.closed_moves_on(seen, before, seen, after, but.0 as int, but.0 as int);
        assert forall|at: int| 0 <= at < upto implies self.fields_are_seen_or_waiting(seen, after, #[trigger] held[at]) by {
            assert(self.fields_are_seen_or_waiting(seen, before, held[at]));
            if let SymbolView::Constructor { fields, .. } = symbol_view(self.symbols@[held[at]]) {
                assert forall|field: int| 0 <= field < fields.len() implies seen_or_waiting(seen, after, #[trigger] fields[field]) by {
                    assert(seen_or_waiting(seen, before, fields[field]));
                }
            }
        }
    }

    /// A map sort is no datatype.
    proof fn a_map_adds_only_terms(&self, before: &Terms)
        requires
            self.extends(before),
            self.symbols@ == before.symbols@,
            self.constructors@ == before.constructors@,
            self.sorts@ == before.sorts@ || (self.sorts@.len() == before.sorts@.len() + 1 && self.sorts@[before.sorts@.len() as int] is Array),
        ensures
            self.adds_only_terms(before),
    {
    }

    /// A sort that is no datatype keeps every datatype's constructors.
    proof fn complete_after_a_sort(&self, before: &Terms)
        requires
            before.complete(),
            self.constructors@ == before.constructors@,
            self.sorts@ == before.sorts@ || (self.sorts@ == before.sorts@.push(self.sorts@.last()) && !(self.sorts@.last() is Datatype)),
        ensures
            self.complete(),
    {
        assert forall|place: int| 0 <= place < self.sorts@.len() && #[trigger] self.sorts@[place] is Datatype
            implies self.constructors@.contains_key(SortId(place as usize)) by {
            if place < before.sorts@.len() {
                assert(self.sorts@[place] == before.sorts@[place]);
            }
        }
    }
    @*/

    /*@
    // ---- how what a proof reads of an arena carries on as it declares more ----

    /// Its terms are those of that one.
    pub closed spec fn same_terms_as(&self, before: &Terms) -> bool {
        &&& self.entries == before.entries
        &&& self.ids == before.ids
        &&& self.trees == before.trees
        &&& self.limits == before.limits
    }

    /// Every term that one held, it holds as it was.
    pub open spec fn keeps_terms_of(&self, before: &Terms) -> bool {
        &&& forall|id: TermId| before.holds(id) ==> #[trigger] self.holds(id)
        &&& forall|id: TermId| before.holds(id) ==> #[trigger] self.tm(id) == before.tm(id)
    }

    /// An arena a question can be read into: every datatype in it has its constructors.
    pub closed spec fn ready(&self) -> bool {
        self.well() && self.reads_well() && self.complete()
    }

    /// An arena in the middle of declaring this datatype.
    pub closed spec fn ready_but(&self, open: SortId) -> bool {
        self.well() && self.reads_well() && self.complete_but(open)
    }

    /// It read terms and made maps and names for them, and declared nothing else.
    pub closed spec fn read_more_of(&self, before: &Terms) -> bool {
        self.adds_only_terms(before) && self.keeps_terms_of(before)
    }

    pub proof fn read_nothing_more(&self)
        ensures
            self.read_more_of(self),
    {
        self.extends_itself();
    }

    pub proof fn read_more_on(&self, middle: &Terms, before: &Terms)
        requires
            self.read_more_of(middle),
            middle.read_more_of(before),
        ensures
            self.read_more_of(before),
    {
        self.adds_only_terms_on(middle, before);
    }

    pub proof fn ready_carries_on(&self, before: &Terms)
        requires
            self.read_more_of(before),
            before.ready(),
            self.well(),
            self.reads_well(),
        ensures
            self.ready(),
    {
        self.complete_carries_on(before);
    }

    pub proof fn ready_but_carries_on(&self, before: &Terms, open: SortId)
        requires
            self.read_more_of(before),
            before.ready_but(open),
            self.well(),
            self.reads_well(),
        ensures
            self.ready_but(open),
    {
        self.complete_but_carries_on(before, open);
    }

    /// Terms that keep their declarations read no further than that.
    pub proof fn kept_is_read_more(&self, before: &Terms)
        requires
            before.reads_well(),
            before.keeps(self),
        ensures
            self.reads_well(),
            self.read_more_of(before),
    {
        self.same_declarations_keep_it(before);
    }

    /// A key set's datatypes stay in each round of Lean's search.
    proof fn keys_stay_in_the_search(&self, keys: ISet<SortId>, n: nat)
        requires
            self.are_keys(keys),
        ensures
            forall|d: SortId| keys.contains(d) && self.sorts@[d.0 as int] is Datatype
                ==> #[trigger] key_search(self.sig(), n).contains(d),
        decreases n,
    {
        let sig = self.sig();
        if n > 0 {
            let m = (n - 1) as nat;
            self.keys_stay_in_the_search(keys, m);
            let before = key_search(sig, m);
            assert forall|d: SortId| keys.contains(d) && self.sorts@[d.0 as int] is Datatype
                implies #[trigger] key_search(sig, n).contains(d) by {
                assert(self.is_key_among(keys, d));
                assert(before.contains(d));
                assert forall|c: int, f: int|
                    0 <= c < ctors_of(sig, d).len()
                        && #[trigger] fields_of(sig, ctors_of(sig, d)[c]) is Some
                        && 0 <= f < fields_of(sig, ctors_of(sig, d)[c])->0.len()
                    implies no_map_given(sig, before, #[trigger] fields_of(sig, ctors_of(sig, d)[c])->0[f]) by {
                    let name = self.constructors@[d]@[c];
                    assert(self.fields_are_among(keys, name));
                    let field = fields_of(sig, name)->0[f];
                    assert(symbol_view(self.symbols@[name])->fields[f] == field);
                    assert(keys.contains(field));
                    assert(self.is_key_among(keys, field));
                }
            }
        } else {
            assert forall|d: SortId| keys.contains(d) && self.sorts@[d.0 as int] is Datatype
                implies #[trigger] key_search(sig, n).contains(d) by {
                assert(self.is_key_among(keys, d));
            }
        }
    }

    /// What can key a map here is what Lean's `isKey` says can.
    proof fn can_key_is_key(&self, index: SortId)
        requires
            self.can_key(index),
        ensures
            is_key(self.sig(), index),
    {
        let keys = choose|keys: ISet<SortId>| #[trigger] keys.contains(index) && self.are_keys(keys);
        assert(self.is_key_among(keys, index));
        if self.sorts@[index.0 as int] is Datatype {
            let sig = self.sig();
            self.keys_stay_in_the_search(keys, sig.constructors.dom().len());
            sig_key_search_settles(sig);
        }
    }

    /// Each map here is keyed by a key, by what `array_sort` asked of it.
    /// A ready arena's signature names only what is in its table.
    pub proof fn ready_sig_fits(&self)
        requires
            self.ready(),
        ensures
            sig_fits(self.sig()),
    {
        let sig = self.sig();
        assert forall|s: int| 0 <= s < sig.sorts.len() implies match #[trigger] sig.sorts[s] {
            SortNode::Array { index, element } => 0 <= index.at() < s && 0 <= element.at() < s,
            _ => true,
        } by {
            assert(self.node_fits(self.sorts@[s], s));
        }
        assert forall|d: SortId| 0 <= d.at() < sig.sorts.len() && #[trigger] sig.sorts[d.at()] is Datatype
            implies sig.constructors.contains_key(d) by {
            assert(SortId(d.at() as usize) == d);
        }
        assert forall|name: NameId| #[trigger] sig.symbols.contains_key(name) implies match sig.symbols[name] {
            Symbol::Function { result, .. } => 0 <= result.at() < sig.sorts.len(),
            Symbol::Constructor { datatype, fields, .. } => 0 <= datatype.at() < sig.sorts.len()
                && forall|f: int| 0 <= f < fields@.len() ==> 0 <= #[trigger] fields@[f].at() < sig.sorts.len(),
            Symbol::Selector { field, .. } => 0 <= field.at() < sig.sorts.len(),
        } by {
            assert(self.symbol_fits(symbol_view(self.symbols@[name])));
            if let Symbol::Constructor { fields, .. } = sig.symbols[name] {
                let view = symbol_view(self.symbols@[name]);
                assert(view->fields == fields@);
                assert forall|f: int| 0 <= f < fields@.len() implies 0 <= #[trigger] fields@[f].at() < sig.sorts.len() by {
                    assert(view->fields[f] == fields@[f]);
                    assert(self.holds_sort(view->fields[f]));
                }
            }
        }
        assert forall|d: SortId, c: int| #[trigger] sig.constructors.contains_key(d) && 0 <= c < sig.constructors[d]@.len()
            implies sig.symbols.contains_key(#[trigger] sig.constructors[d]@[c]) && sig.symbols[sig.constructors[d]@[c]] is Constructor by {
            assert(self.is_closed(d));
            assert(self.is_constructor_of(self.constructors@[d]@[c], d));
        }
    }

    /// This arena's signature grew from that one's.
    pub proof fn sig_grew_from(&self, before: &Terms)
        requires
            before.ready(),
            self.reads_well(),
            self.extends(before),
        ensures
            sig_grows(before.sig(), self.sig()),
    {
        self.these_maps_are_keyed();
        self.sig_extends_with_it(before);
        before.ready_sig_fits();
    }

    proof fn these_maps_are_keyed(&self)
        requires
            self.reads_well(),
        ensures
            maps_are_keyed(self.sig()),
    {
        assert forall|s: int| 0 <= s < self.sig().sorts.len() implies match #[trigger] self.sig().sorts[s] {
            SortNode::Array { index, .. } => is_key(self.sig(), index),
            _ => true,
        } by {
            assert(self.node_fits(self.sorts@[s], s));
            if let SortNode::Array { index, .. } = self.sorts@[s] {
                self.can_key_is_key(index);
            }
        }
    }

    proof fn sig_extends_with_it(&self, before: &Terms)
        requires
            self.extends(before),
        ensures
            sig_extends(self.sig(), before.sig()),
    {
    }

    /// A sort in a complete arena is one Lean's `declared` takes.
    pub proof fn every_sort_is_declared(&self, sort: SortId)
        requires
            self.reads_well(),
            self.complete(),
            self.holds_sort(sort),
        ensures
            declared(self.sig(), sort),
        decreases sort.at(),
    {
        let place = sort.0 as int;
        assert(SortId(place as usize) == sort);
        assert(self.node_fits(self.sorts@[place], place));
        match self.sorts@[place] {
            SortNode::Array { index, element } => {
                self.can_key_is_key(index);
                self.every_sort_is_declared(index);
                self.every_sort_is_declared(element);
            }
            SortNode::Datatype(_) => {
                assert(self.is_closed(sort));
            }
            SortNode::Bool | SortNode::Int | SortNode::Declared(_) => {}
        }
    }

    /// What was `well` stays so when an arena declares more, and what it declares of a selector is declared.
    proof fn well_as_it_declares_more(&self, before: &Terms)
        requires
            before.well(),
            self.reads_well(),
            self.extends(before),
            self.same_terms_as(before),
            forall|name: NameId| #[trigger] self.symbols@.contains_key(name) && !before.symbols@.contains_key(name)
                ==> (self.symbols@[name] matches Symbol::Selector { field, .. } ==> declared(self.sig(), field)),
        ensures
            self.well(),
    {
        let sig = before.sig();
        let more = self.sig();
        self.sig_extends_with_it(before);
        self.these_maps_are_keyed();
        assert(sig_right(sig));
        assert forall|name: NameId| #[trigger] more.symbols.contains_key(name) implies match more.symbols[name] {
            Symbol::Selector { field, .. } => declared(more, field),
            _ => true,
        } by {
            if before.symbols@.contains_key(name) {
                assert(more.symbols[name] == sig.symbols[name]);
                if let Symbol::Selector { field, .. } = sig.symbols[name] {
                    declared_grows(sig, more, field);
                }
            }
        }
        assert(sig_right(more));
        assert forall|at: int| 0 <= at < self.entries@.len()
            implies entry_right(self.trees@, more, #[trigger] self.entries@[at], at) by {
            assert(entry_right(before.trees@, sig, before.entries@[at], at));
            sort_of_grows(sig, more, before.trees@[at]);
        }
    }

    proof fn ready_but_reads_well(&self, open: SortId)
        requires
            self.ready_but(open),
        ensures
            self.well(),
            self.reads_well(),
            self.complete_but(open),
    {
    }

    pub proof fn ready_holds(&self)
        requires
            self.ready(),
        ensures
            self.well(),
            self.reads_well(),
            self.complete(),
    {
    }

    pub proof fn ready_but_holds(&self, open: SortId)
        requires
            self.ready_but(open),
        ensures
            self.well(),
            self.reads_well(),
            self.complete_but(open),
    {
    }

    pub proof fn bool_and_int_are_held(&self)
        requires
            self.reads_well(),
        ensures
            self.holds_sort(BOOL),
            self.holds_sort(INT),
            self.ty_of(BOOL) == Ty::Bool,
            self.ty_of(INT) == Ty::Int,
    {
    }

    /// The sort a name's sort made is all that is new past what was there before the name.
    proof fn only_this_sort_is_new(&self, before: &Terms, named: &Terms, sort: SortId, node: SortNode)
        requires
            named.adds_only_names(before),
            self.sort_at(sort) == node,
            self.holds_sort(sort),
            named.holds_sort(sort) ==> self.same_sorts_as(named),
            !named.holds_sort(sort) ==> self.one_sort_more_than(named, node),
        ensures
            forall|at: int| before.sorts@.len() <= at < self.sorts@.len() ==> #[trigger] self.sorts@[at] == node,
    {
    }

    /// A read declares nothing.
    pub proof fn a_read_declares_nothing(&self, before: &Terms)
        requires
            self.read_more_of(before),
        ensures
            self.declares_only(before, Seq::empty(), Seq::empty(), Seq::empty()),
    {
        assert forall|at: int| before.sorts@.len() <= at < self.sorts@.len()
            implies self.new_sort_is_named(#[trigger] self.sorts@[at], Seq::empty(), Seq::empty()) by {
            assert(self.sorts@[at] is Array);
        }
    }

    /// What was declared past this arena, then past what that declared, has the names of both.
    pub proof fn declares_only_through(
        &self,
        middle: &Terms,
        before: &Terms,
        later: (Seq<Name>, Seq<Name>, Seq<Name>),
        earlier: (Seq<Name>, Seq<Name>, Seq<Name>),
        all: (Seq<Name>, Seq<Name>, Seq<Name>),
    )
        requires
            self.declares_only(middle, later.0, later.1, later.2),
            middle.declares_only(before, earlier.0, earlier.1, earlier.2),
            middle.reads_well(),
            forall|text: Name| #[trigger] all.0.contains(text) <== later.0.contains(text) || earlier.0.contains(text),
            forall|text: Name| #[trigger] all.1.contains(text) <== later.1.contains(text) || earlier.1.contains(text),
            forall|text: Name| #[trigger] all.2.contains(text) <== later.2.contains(text) || earlier.2.contains(text),
        ensures
            self.declares_only(before, all.0, all.1, all.2),
    {
        self.extends_on(middle, before);
        assert forall|at: int| before.sorts@.len() <= at < self.sorts@.len()
            implies self.new_sort_is_named(#[trigger] self.sorts@[at], all.0, all.2) by {
            if at < middle.sorts@.len() {
                assert(self.sorts@[at] == middle.sorts@[at]);
                assert(middle.new_sort_is_named(middle.sorts@[at], earlier.0, earlier.2));
                assert(middle.node_fits(middle.sorts@[at], at));
                match middle.sorts@[at] {
                    SortNode::Declared(name) | SortNode::Datatype(name) => {
                        self.name_stays(middle, name);
                    }
                    SortNode::Bool | SortNode::Int | SortNode::Array { .. } => {}
                }
            } else {
                assert(self.new_sort_is_named(self.sorts@[at], later.0, later.2));
            }
        }
        assert forall|name: NameId| #[trigger] self.names_a_function(name) && !before.names_a_function(name)
            implies all.1.contains(self.text_of(name)) by {
            if middle.names_a_function(name) {
                assert(middle.holds_name(name));
                self.name_stays(middle, name);
                assert(earlier.1.contains(middle.text_of(name)));
            } else {
                assert(later.1.contains(self.text_of(name)));
            }
        }
    }

    /// What `Signature` holds past another arena's has the names this arena declared.
    pub proof fn signature_holds_only(&self, before: &Terms, text: Name, sorts: Seq<Name>, functions: Seq<Name>, datatypes: Seq<Name>)
        requires
            self.declares_only(before, sorts, functions, datatypes),
            before.ready(),
            self.ready(),
        ensures
            self.signature().sorts.contains(text) ==> before.signature().sorts.contains(text) || sorts.contains(text),
            self.signature().symbol_of(text) is Some ==> before.signature().symbol_of(text) is Some || functions.contains(text),
            self.signature().ctors_of(text).len() > 0 ==> before.signature().ctors_of(text).len() > 0 || datatypes.contains(text),
    {
        if self.signature().sorts.contains(text) {
            let place = self.sorts_said_come_from(self.sorts@.len() as int, text);
            let name = self.sorts@[place]->Declared_0;
            if place < before.sorts@.len() {
                assert(before.sorts@[place] == self.sorts@[place]);
                assert(before.node_fits(before.sorts@[place], place));
                self.name_stays(before, name);
                before.sorts_said_hold(before.sorts@.len() as int, place, name);
            } else {
                assert(self.new_sort_is_named(self.sorts@[place], sorts, datatypes));
            }
        }
        if self.signature().symbol_of(text) is Some {
            let at = lookup_comes_from(self.signature().symbols, text);
            let upto = self.names@.len() as int;
            self.functions_said_hold(upto);
            let name = self.functions_said(upto)[at];
            assert(self.names_a_function(name));
            assert(self.signature().symbols[at] == self.function_entry(name));
            if before.names_a_function(name) {
                assert(before.holds_name(name));
                self.name_stays(before, name);
                before.symbol_of_a_function(name);
            }
        }
        if self.signature().ctors_of(text).len() > 0 {
            let at = lookup_comes_from(self.signature().datatypes, text);
            self.datatype_places_hold(self.sorts@.len() as int);
            let datatype = self.datatypes_held()[at];
            let place = datatype.at();
            assert(self.sorts@[place] is Datatype);
            assert(self.signature().datatypes[at] == self.datatype_entry(datatype));
            if place < before.sorts@.len() {
                assert(before.sorts@[place] == self.sorts@[place]);
                assert(before.node_fits(before.sorts@[place], place));
                self.name_stays(before, before.sorts@[place]->Datatype_0);
                assert(SortId(place as usize) == datatype);
                assert(before.constructors@.contains_key(datatype));
                assert(before.is_closed(datatype));
                before.ctors_of_a_datatype(datatype);
                assert(before.datatype_entry(datatype).1.len() == before.constructors@[datatype]@.len());
            } else {
                assert(self.new_sort_is_named(self.sorts@[place], sorts, datatypes));
            }
        }
    }

    /// A name says what it said as an arena grows.
    pub proof fn name_stays(&self, before: &Terms, name: NameId)
        requires
            self.extends(before),
            before.holds_name(name),
        ensures
            self.holds_name(name),
            self.text_of(name) == before.text_of(name),
    {
        assert(self.names@[name.0 as int] == before.names@[name.0 as int]);
    }

    /// A sort is what it was as an arena grows.
    pub proof fn ty_stays(&self, before: &Terms, sort: SortId)
        requires
            self.extends(before),
            before.reads_well(),
            before.holds_sort(sort),
        ensures
            self.holds_sort(sort),
            self.ty_of(sort) == before.ty_of(sort),
        decreases sort.at(),
    {
        let at = sort.at();
        assert(self.sorts@[at] == before.sorts@[at]);
        assert(before.node_fits(before.sorts@[at], at));
        match before.sorts@[at] {
            SortNode::Declared(name) | SortNode::Datatype(name) => {
                self.name_stays(before, name);
            }
            SortNode::Array { index, element } => {
                self.ty_stays(before, index);
                self.ty_stays(before, element);
            }
            SortNode::Bool | SortNode::Int => {}
        }
    }

    /// What a sort of a name is, as Lean's `Ty` has it.
    pub proof fn ty_of_what_is_named(&self, sort: SortId, text: Name)
        requires
            self.is_named(sort, text),
        ensures
            self.ty_of(sort) == Ty::Sort(text) || self.ty_of(sort) == Ty::Data(text),
    {
    }

    /// The sort of a map is the map of its parts.
    proof fn a_map_is_a_map(&self, sort: SortId)
        requires
            self.reads_well(),
            self.holds_sort(sort),
            self.sorts@[sort.at()] is Array,
        ensures
            self.ty_of(sort) == Ty::Map(
                Box::new(self.ty_of(self.sorts@[sort.at()]->index)),
                Box::new(self.ty_of(self.sorts@[sort.at()]->element)),
            ),
    {
        assert(self.node_fits(self.sorts@[sort.at()], sort.at()));
    }

    /// An arena that kept its declarations is as ready as it was.
    pub proof fn kept_stays_ready(&self, before: &Terms)
        requires
            before.ready(),
            before.keeps(self),
            self.well(),
        ensures
            self.ready(),
            self.read_more_of(before),
    {
        self.kept_is_read_more(before);
        self.complete_carries_on(before);
    }

    /// Every term kept on from one arena to another is kept on from the first to the third.
    pub proof fn keeps_on(&self, middle: &Terms, before: &Terms)
        requires
            self.keeps_terms_of(middle),
            middle.keeps_terms_of(before),
        ensures
            self.keeps_terms_of(before),
    {
    }

    /// What reading more of an arena leaves of what it extended.
    pub proof fn reading_keeps(&self, middle: &Terms, before: &Terms)
        requires
            self.read_more_of(middle),
            middle.extends(before),
            middle.keeps_terms_of(before),
        ensures
            self.extends(before),
            self.keeps_terms_of(before),
    {
        self.extends_on(middle, before);
    }

    pub proof fn a_read_extends(&self, before: &Terms)
        requires
            self.read_more_of(before),
        ensures
            self.extends(before),
            self.keeps_terms_of(before),
    {
    }

    pub proof fn a_read_adds_only_terms(&self, before: &Terms)
        requires
            self.read_more_of(before),
        ensures
            self.adds_only_terms(before),
    {
    }

    /// `reading_keeps` by another name, for what ends a declaration's reading early.
    pub proof fn ends_the_same(&self, middle: &Terms, before: &Terms)
        requires
            self.read_more_of(middle),
            middle.extends(before),
            middle.keeps_terms_of(before),
        ensures
            self.extends(before),
            self.keeps_terms_of(before),
    {
        self.extends_on(middle, before);
    }

    pub proof fn sorts_are_held_on(&self, before: &Terms, sorts: Seq<SortId>)
        requires
            self.extends(before),
            forall|at: int| 0 <= at < sorts.len() ==> before.holds_sort(#[trigger] sorts[at]),
        ensures
            forall|at: int| 0 <= at < sorts.len() ==> self.holds_sort(#[trigger] sorts[at]),
    {
    }

    pub proof fn fields_are_held_on(&self, before: &Terms, fields: Seq<FieldDeclaration>)
        requires
            self.extends(before),
            forall|at: int| 0 <= at < fields.len() ==> before.holds_sort(#[trigger] fields[at].sort),
        ensures
            forall|at: int| 0 <= at < fields.len() ==> self.holds_sort(#[trigger] fields[at].sort),
    {
    }

    pub proof fn declared_are_held_on(&self, before: &Terms, declared: Seq<ConstructorDeclaration>)
        requires
            self.extends(before),
            forall|place: int, each: int| 0 <= place < declared.len() && 0 <= each < declared[place].fields@.len()
                ==> before.holds_sort(#[trigger] declared[place].fields@[each].sort),
        ensures
            forall|place: int, each: int| 0 <= place < declared.len() && 0 <= each < declared[place].fields@.len()
                ==> self.holds_sort(#[trigger] declared[place].fields@[each].sort),
    {
    }

    /// This id holds a formula: what Lean's `sortOf` says is a `Bool`.
    pub open spec fn is_a_formula(&self, id: TermId) -> bool {
        self.holds(id) && sort_of(self.sig(), self.tm(id)) == Some(BOOL)
    }

    /// A formula stays one as an arena declares more.
    pub proof fn formulas_stay(&self, before: &Terms, ids: Seq<TermId>)
        requires
            self.reads_well(),
            self.extends(before),
            self.keeps_terms_of(before),
            forall|at: int| 0 <= at < ids.len() ==> before.is_a_formula(#[trigger] ids[at]),
        ensures
            forall|at: int| 0 <= at < ids.len() ==> self.is_a_formula(#[trigger] ids[at]),
    {
        self.sig_extends_with_it(before);
        self.these_maps_are_keyed();
        assert forall|at: int| 0 <= at < ids.len() implies self.is_a_formula(#[trigger] ids[at]) by {
            assert(before.is_a_formula(ids[at]));
            sort_of_grows(before.sig(), self.sig(), before.tm(ids[at]));
        }
    }

    /// What was complete but for one datatype still is.
    pub proof fn complete_for(&self, before: &Terms, open: SortId)
        requires
            self.ready_but(open),
        ensures
            self.ready_but(open),
    {
    }

    /// A name changes nothing a question reads into an arena by.
    proof fn ready_after_names(&self, before: &Terms)
        requires
            before.ready(),
            self.reads_well(),
            self.adds_only_names(before),
            self.same_terms_as(before),
        ensures
            self.ready(),
    {
        self.well_with_the_same_signature(before);
    }

    /// A datatype that closes leaves every selector reading a sort Lean's `declared` takes.
    proof fn well_as_a_datatype_closes(&self, before: &Terms)
        requires
            before.well(),
            self.reads_well(),
            self.complete(),
            self.extends(before),
            self.same_terms_as(before),
        ensures
            self.well(),
    {
        assert forall|name: NameId| #[trigger] self.symbols@.contains_key(name) && !before.symbols@.contains_key(name)
            implies (self.symbols@[name] matches Symbol::Selector { field, .. } ==> declared(self.sig(), field)) by {
            assert(self.symbol_fits(symbol_view(self.symbols@[name])));
            if let Symbol::Selector { field, .. } = self.symbols@[name] {
                self.every_sort_is_declared(field);
            }
        }
        self.well_as_it_declares_more(before);
    }

    /// What was `well` stays so if only its names changed.
    proof fn well_with_the_same_signature(&self, before: &Terms)
        requires
            before.well(),
            self.same_terms_as(before),
            self.sig() == before.sig(),
        ensures
            self.well(),
    {
        assert forall|at: int| 0 <= at < self.entries@.len()
            implies entry_right(self.trees@, self.sig(), #[trigger] self.entries@[at], at) by {
            assert(entry_right(before.trees@, before.sig(), before.entries@[at], at));
        }
    }
    @*/

    /*@
    // ---- what an arena declares, as Lean's `Signature` says it ----

    /// A sort of this arena, as Lean's `Ty` says it.
    pub closed spec fn ty_of(&self, sort: SortId) -> Ty
        decreases sort.at(),
    {
        if !(0 <= sort.at() < self.sorts@.len()) {
            Ty::Bool
        } else {
            match self.sorts@[sort.at()] {
                SortNode::Bool => Ty::Bool,
                SortNode::Int => Ty::Int,
                SortNode::Declared(name) => Ty::Sort(self.text_of(name)),
                SortNode::Datatype(name) => Ty::Data(self.text_of(name)),
                SortNode::Array { index, element } => {
                    if 0 <= index.at() < sort.at() && 0 <= element.at() < sort.at() {
                        Ty::Map(Box::new(self.ty_of(index)), Box::new(self.ty_of(element)))
                    } else {
                        Ty::Bool
                    }
                }
            }
        }
    }

    /// Each sort at a place below this that a question declared, in the order it did.
    spec fn sorts_said(&self, upto: int) -> Seq<Name>
        decreases upto,
    {
        if upto <= 0 || upto > self.sorts@.len() {
            Seq::empty()
        } else {
            match self.sorts@[upto - 1] {
                SortNode::Declared(name) => self.sorts_said(upto - 1).push(self.text_of(name)),
                _ => self.sorts_said(upto - 1),
            }
        }
    }

    /// Each datatype at a place below this, in the order a question declared them.
    spec fn datatype_places(&self, upto: int) -> Seq<SortId>
        decreases upto,
    {
        if upto <= 0 || upto > self.sorts@.len() {
            Seq::empty()
        } else if self.sorts@[upto - 1] is Datatype {
            self.datatype_places(upto - 1).push(SortId((upto - 1) as usize))
        } else {
            self.datatype_places(upto - 1)
        }
    }

    spec fn datatypes_held(&self) -> Seq<SortId> {
        self.datatype_places(self.sorts@.len() as int)
    }

    /// A constructor's fields, by position.
    spec fn fields_at(&self, name: NameId) -> Seq<SortId> {
        match symbol_view(self.symbols@[name]) {
            SymbolView::Constructor { fields, .. } => fields,
            SymbolView::Function { .. } | SymbolView::Selector { .. } => Seq::empty(),
        }
    }

    /// A constructor as `Signature` holds it: its name and its fields' sorts, by position.
    spec fn constructor_entry(&self, name: NameId) -> (Name, Seq<Ty>) {
        (self.text_of(name), self.fields_at(name).map_values(|field: SortId| self.ty_of(field)))
    }

    /// A datatype's name.
    spec fn datatype_name(&self, datatype: SortId) -> Name {
        match self.sorts@[datatype.at()] {
            SortNode::Datatype(name) => self.text_of(name),
            _ => Seq::empty(),
        }
    }

    /// A datatype as `Signature` holds it.
    spec fn datatype_entry(&self, datatype: SortId) -> (Name, Seq<(Name, Seq<Ty>)>) {
        (
            self.datatype_name(datatype),
            self.constructors@[datatype]@.map_values(|name: NameId| self.constructor_entry(name)),
        )
    }

    /// Each function at a name below this, in the order the arena first heard of each.
    spec fn functions_said(&self, upto: int) -> Seq<NameId>
        decreases upto,
    {
        if upto <= 0 || upto > self.names@.len() {
            Seq::empty()
        } else if self.symbols@.contains_key(NameId((upto - 1) as usize))
            && self.symbols@[NameId((upto - 1) as usize)] is Function {
            self.functions_said(upto - 1).push(NameId((upto - 1) as usize))
        } else {
            self.functions_said(upto - 1)
        }
    }

    /// A function as `Signature` holds it.
    spec fn function_entry(&self, name: NameId) -> (Name, (Seq<Ty>, Ty)) {
        match symbol_view(self.symbols@[name]) {
            SymbolView::Function { params, result } => (
                self.text_of(name),
                (params.map_values(|param: SortId| self.ty_of(param)), self.ty_of(result)),
            ),
            SymbolView::Constructor { .. } | SymbolView::Selector { .. } => (self.text_of(name), (Seq::empty(), Ty::Bool)),
        }
    }

    /// What this arena declares, as Lean's `Signature` says it.
    pub closed spec fn signature(&self) -> Signature {
        Signature {
            sorts: self.sorts_said(self.sorts@.len() as int),
            symbols: self.functions_said(self.names@.len() as int).map_values(|name: NameId| self.function_entry(name)),
            datatypes: self.datatypes_held().map_values(|datatype: SortId| self.datatype_entry(datatype)),
        }
    }

    /// Each selector of each constructor reads the one field at its own place. `Signature` holds a field by its
    /// position, so this is what it can't say, and what `translate/proof_to_lean.py` refuses a shape for: a selector
    /// read twice let the Rust checker accept a proof of false from no facts.
    pub closed spec fn each_selector_reads_one_field(&self) -> bool {
        forall|datatype: SortId, at: int| self.constructors@.contains_key(datatype)
            && 0 <= at < self.constructors@[datatype]@.len()
            ==> self.is_constructor_of(#[trigger] self.constructors@[datatype]@[at], datatype)
    }

    /// The signature an arena holds is one Lean's checker takes, with no selector it couldn't say.
    pub closed spec fn says_only_what_lean_can(&self) -> bool {
        self.signature().well_formed() && self.each_selector_reads_one_field()
    }

    // ---- the proof that it is ----

    /// A list is no longer than a `usize` can count.
    proof fn counts_fit(&self)
        ensures
            self.sorts@.len() <= usize::MAX,
            self.names@.len() <= usize::MAX,
    {
        assert(self.sorts.len() as int == self.sorts@.len());
        assert(self.names.len() as int == self.names@.len());
    }

    proof fn datatype_places_hold(&self, upto: int)
        requires
            0 <= upto <= self.sorts@.len(),
        ensures
            forall|at: int| 0 <= at < self.datatype_places(upto).len()
                ==> 0 <= #[trigger] self.datatype_places(upto)[at].at() < upto,
            forall|at: int| 0 <= at < self.datatype_places(upto).len()
                ==> self.sorts@[#[trigger] self.datatype_places(upto)[at].at()] is Datatype,
            forall|one: int, other: int| 0 <= one < other < self.datatype_places(upto).len()
                ==> #[trigger] self.datatype_places(upto)[one].at() < #[trigger] self.datatype_places(upto)[other].at(),
            forall|place: int| 0 <= place < upto && #[trigger] self.sorts@[place] is Datatype
                ==> self.datatype_places(upto).contains(SortId(place as usize)),
        decreases upto,
    {
        self.counts_fit();
        if upto > 0 {
            self.datatype_places_hold(upto - 1);
            let before = self.datatype_places(upto - 1);
            if self.sorts@[upto - 1] is Datatype {
                let now = before.push(SortId((upto - 1) as usize));
                assert(self.datatype_places(upto) == now);
                assert forall|at: int| 0 <= at < before.len() implies #[trigger] now[at] == before[at] by {}
                assert(now[before.len() as int] == SortId((upto - 1) as usize));
                assert(SortId((upto - 1) as usize).at() == upto - 1);
                assert forall|at: int| 0 <= at < now.len() implies 0 <= #[trigger] now[at].at() < upto by {
                    if at == before.len() {
                        assert(now[at].at() == upto - 1);
                    } else {
                        assert(before[at].at() < upto - 1);
                    }
                }
                assert forall|at: int| 0 <= at < now.len() implies self.sorts@[#[trigger] now[at].at()] is Datatype by {
                    if at == before.len() {
                        assert(now[at].at() == upto - 1);
                    } else {
                        assert(self.sorts@[before[at].at()] is Datatype);
                    }
                }
                assert forall|one: int, other: int| 0 <= one < other < now.len()
                    implies #[trigger] now[one].at() < #[trigger] now[other].at() by {
                    assert(now[one] == before[one]);
                    assert(before[one].at() < upto - 1);
                    if other < before.len() {
                        assert(now[other] == before[other]);
                        assert(before[one].at() < before[other].at());
                    } else {
                        assert(now[other].at() == upto - 1);
                    }
                }
                assert forall|place: int| 0 <= place < upto && #[trigger] self.sorts@[place] is Datatype
                    implies now.contains(SortId(place as usize)) by {
                    if place == upto - 1 {
                        assert(now[before.len() as int] == SortId(place as usize));
                    } else {
                        assert(before.contains(SortId(place as usize)));
                        let at = choose|at: int| 0 <= at < before.len() && before[at] == SortId(place as usize);
                        assert(now[at] == SortId(place as usize));
                    }
                }
            } else {
                assert(self.datatype_places(upto) == before);
                assert forall|place: int| 0 <= place < upto && #[trigger] self.sorts@[place] is Datatype
                    implies before.contains(SortId(place as usize)) by {
                }
            }
        }
    }

    proof fn sorts_said_hold(&self, upto: int, place: int, name: NameId)
        requires
            0 <= place < upto <= self.sorts@.len(),
            self.sorts@[place] == SortNode::Declared(name),
        ensures
            self.sorts_said(upto).contains(self.text_of(name)),
        decreases upto,
    {
        let before = self.sorts_said(upto - 1);
        if place == upto - 1 {
            assert(self.sorts_said(upto) == before.push(self.text_of(name)));
            assert(self.sorts_said(upto)[before.len() as int] == self.text_of(name));
        } else {
            self.sorts_said_hold(upto - 1, place, name);
            let at = choose|at: int| 0 <= at < before.len() && before[at] == self.text_of(name);
            match self.sorts@[upto - 1] {
                SortNode::Declared(other) => {
                    assert(self.sorts_said(upto) == before.push(self.text_of(other)));
                    assert(self.sorts_said(upto)[at] == self.text_of(name));
                }
                _ => {}
            }
        }
    }

    /// Two datatypes are not one name.
    proof fn datatypes_have_their_own_names(&self, one: SortId, other: SortId)
        requires
            self.reads_well(),
            0 <= one.at() < self.sorts@.len(),
            0 <= other.at() < self.sorts@.len(),
            self.sorts@[one.at()] is Datatype,
            self.sorts@[other.at()] is Datatype,
            one != other,
        ensures
            self.datatype_name(one) != self.datatype_name(other),
    {
        assert(self.node_fits(self.sorts@[one.at()], one.at()));
        assert(self.node_fits(self.sorts@[other.at()], other.at()));
        if let (SortNode::Datatype(mine), SortNode::Datatype(theirs)) = (self.sorts@[one.at()], self.sorts@[other.at()]) {
            if mine == theirs {
                self.counts_fit();
                assert(sorts_are_one_to_one_in(self.sorts@, self.sort_ids@));
                assert(self.sort_ids@.contains_key(self.sorts@[one.at()]));
                assert(self.sort_ids@.contains_key(self.sorts@[other.at()]));
                assert(self.sort_ids@[self.sorts@[one.at()]] == SortId(one.at() as usize));
                assert(self.sort_ids@[self.sorts@[other.at()]] == SortId(other.at() as usize));
                assert(one.at() == other.at());
            } else if mine.0 < theirs.0 {
                assert(self.names@[mine.0 as int]@ != self.names@[theirs.0 as int]@);
            } else {
                assert(self.names@[theirs.0 as int]@ != self.names@[mine.0 as int]@);
            }
        }
    }

    /// Two ids are two texts.
    proof fn names_have_their_own_text(&self, one: NameId, other: NameId)
        requires
            self.reads_well(),
            self.holds_name(one),
            self.holds_name(other),
            one != other,
        ensures
            self.text_of(one) != self.text_of(other),
    {
        if one.0 < other.0 {
            assert(self.names@[one.0 as int]@ != self.names@[other.0 as int]@);
        } else {
            assert(self.names@[other.0 as int]@ != self.names@[one.0 as int]@);
        }
    }

    /// Where a datatype sits among those held, and what `Signature` holds for it there.
    proof fn datatype_is_listed(&self, datatype: SortId) -> (at: int)
        requires
            self.reads_well(),
            0 <= datatype.at() < self.sorts@.len(),
            self.sorts@[datatype.at()] is Datatype,
        ensures
            0 <= at < self.datatypes_held().len(),
            self.datatypes_held()[at] == datatype,
            self.signature().datatypes[at] == self.datatype_entry(datatype),
            self.signature().datatype_names()[at] == self.datatype_name(datatype),
            self.signature().datatypes.len() == self.datatypes_held().len(),
    {
        let upto = self.sorts@.len() as int;
        self.datatype_places_hold(upto);
        assert(SortId(datatype.at() as usize) == datatype);
        let places = self.datatypes_held();
        assert(places.contains(datatype));
        let at = choose|at: int| 0 <= at < places.len() && places[at] == datatype;
        at
    }

    /// `Signature` holds no name of a datatype twice.
    proof fn datatype_names_differ(&self)
        requires
            self.reads_well(),
        ensures
            forall|one: int, other: int| 0 <= one < other < self.signature().datatypes.len()
                ==> #[trigger] self.signature().datatypes[one].0 != #[trigger] self.signature().datatypes[other].0,
    {
        let places = self.datatypes_held();
        self.datatype_places_hold(self.sorts@.len() as int);
        assert forall|one: int, other: int| 0 <= one < other < self.signature().datatypes.len()
            implies #[trigger] self.signature().datatypes[one].0 != #[trigger] self.signature().datatypes[other].0 by {
            assert(places[one].at() < places[other].at());
            assert(0 <= places[one].at() < self.sorts@.len());
            assert(0 <= places[other].at() < self.sorts@.len());
            assert(self.sorts@[places[one].at()] is Datatype);
            assert(self.sorts@[places[other].at()] is Datatype);
            self.datatypes_have_their_own_names(places[one], places[other]);
        }
    }

    /// `ctorsOf` finds a held datatype's constructors.
    proof fn ctors_of_a_datatype(&self, datatype: SortId)
        requires
            self.reads_well(),
            0 <= datatype.at() < self.sorts@.len(),
            self.sorts@[datatype.at()] is Datatype,
        ensures
            self.signature().ctors_of(self.datatype_name(datatype)) == self.datatype_entry(datatype).1,
    {
        let at = self.datatype_is_listed(datatype);
        self.datatype_names_differ();
        lookup_finds_its_entry(self.signature().datatypes, at);
    }

    /// `Signature` holds no name of a constructor twice in a datatype, as the arena holds none.
    proof fn constructor_names_differ(&self, datatype: SortId)
        requires
            self.reads_well(),
            self.constructors@.contains_key(datatype),
        ensures
            forall|one: int, other: int| 0 <= one < other < self.datatype_entry(datatype).1.len()
                ==> #[trigger] self.datatype_entry(datatype).1[one].0 != #[trigger] self.datatype_entry(datatype).1[other].0,
    {
        assert(self.is_closed(datatype));
        let names = self.constructors@[datatype]@;
        assert forall|one: int, other: int| 0 <= one < other < self.datatype_entry(datatype).1.len()
            implies #[trigger] self.datatype_entry(datatype).1[one].0 != #[trigger] self.datatype_entry(datatype).1[other].0 by {
            assert(names[one] != names[other]);
            assert(self.is_constructor_of(names[one], datatype));
            assert(self.is_constructor_of(names[other], datatype));
            self.names_have_their_own_text(names[one], names[other]);
        }
    }

    /// A value below a datatype's place is a value given the datatypes `Signature` lists before it.
    proof fn value_below_is_given(&self, datatype: SortId, at: int, sort: SortId)
        requires
            self.reads_well(),
            0 <= at < self.datatypes_held().len(),
            self.datatypes_held()[at] == datatype,
            self.has_a_value_below(sort, datatype.at()),
        ensures
            self.signature().has_value_given(self.signature().datatype_names().take(at), self.ty_of(sort)),
        decreases sort.at(),
    {
        let sig = self.signature();
        let known = sig.datatype_names().take(at);
        match self.sorts@[sort.at()] {
            SortNode::Array { element, index } => {
                assert(self.node_fits(self.sorts@[sort.at()], sort.at()));
                self.value_below_is_given(datatype, at, element);
            }
            SortNode::Datatype(_) => {
                self.datatype_places_hold(self.sorts@.len() as int);
                let other = self.datatype_is_listed(sort);
                let places = self.datatypes_held();
                assert(other < at) by {
                    if other == at {
                        assert(places[other] == places[at]);
                    } else if other > at {
                        assert(places[at].at() < places[other].at());
                    }
                }
                assert(known[other] == self.datatype_name(sort));
                assert(known.contains(self.datatype_name(sort)));
            }
            SortNode::Declared(name) => {
                self.sorts_said_hold(self.sorts@.len() as int, sort.at(), name);
            }
            SortNode::Bool | SortNode::Int => {}
        }
    }

    /// Lean's `isKey` takes what can key a map here.
    proof fn key_is_lean_key(&self, index: SortId)
        requires
            self.reads_well(),
            self.can_key(index),
        ensures
            self.signature().is_key(self.ty_of(index)),
    {
        let keys = choose|keys: ISet<SortId>| #[trigger] keys.contains(index) && self.are_keys(keys);
        assert(self.is_key_among(keys, index));
        if let SortNode::Datatype(_) = self.sorts@[index.at()] {
            let sig = self.signature();
            let names = ISet::new(|text: Name| self.is_the_name_of_a_key(keys, text));
            assert(names.contains(self.datatype_name(index))) by {
                assert(self.is_the_name_of_a_key(keys, self.datatype_name(index))) by {
                    assert(self.names_a_key(keys, index, self.datatype_name(index)));
                }
            }
            assert forall|d: Name| names.contains(d) implies sig.datatype_names().contains(d) by {
                let key = choose|key: SortId| #[trigger] self.names_a_key(keys, key, d);
                let at = self.datatype_is_listed(key);
                assert(sig.datatype_names()[at] == d);
            }
            assert forall|d: Name, c: int, t: int|
                names.contains(d) && 0 <= c < sig.ctors_of(d).len() && 0 <= t < sig.ctors_of(d)[c].1.len()
                implies holds_only(names, #[trigger] sig.ctors_of(d)[c].1[t]) by {
                let key = choose|key: SortId| #[trigger] self.names_a_key(keys, key, d);
                self.ctors_of_a_datatype(key);
                assert(self.is_key_among(keys, key));
                let name = self.constructors@[key]@[c];
                assert(self.fields_are_among(keys, name));
                assert(sig.ctors_of(d)[c] == self.constructor_entry(name));
                let field = self.fields_at(name)[t];
                assert(sig.ctors_of(d)[c].1[t] == self.ty_of(field));
                assert(keys.contains(field));
                assert(self.is_key_among(keys, field));
                if let SortNode::Datatype(_) = self.sorts@[field.at()] {
                    assert(self.names_a_key(keys, field, self.datatype_name(field)));
                    assert(self.is_the_name_of_a_key(keys, self.datatype_name(field)));
                }
            }
            keys_are_keys(sig, names, self.datatype_name(index));
        }
    }

    /// This set of sorts, one of its datatypes by this text.
    spec fn names_a_key(&self, keys: ISet<SortId>, key: SortId, text: Name) -> bool {
        &&& keys.contains(key)
        &&& 0 <= key.at() < self.sorts@.len()
        &&& self.sorts@[key.at()] is Datatype
        &&& self.datatype_name(key) == text
    }

    spec fn is_the_name_of_a_key(&self, keys: ISet<SortId>, text: Name) -> bool {
        exists|key: SortId| #[trigger] self.names_a_key(keys, key, text)
    }

    /// Every sort of a complete arena is one Lean's `declared` takes.
    proof fn every_sort_is_lean_declared(&self, sort: SortId)
        requires
            self.reads_well(),
            self.complete(),
            0 <= sort.at() < self.sorts@.len(),
        ensures
            self.signature().declared(self.ty_of(sort)),
        decreases sort.at(),
    {
        let sig = self.signature();
        assert(SortId(sort.at() as usize) == sort);
        assert(self.node_fits(self.sorts@[sort.at()], sort.at()));
        match self.sorts@[sort.at()] {
            SortNode::Array { index, element } => {
                self.key_is_lean_key(index);
                self.every_sort_is_lean_declared(index);
                self.every_sort_is_lean_declared(element);
            }
            SortNode::Datatype(_) => {
                self.ctors_of_a_datatype(sort);
                assert(self.is_closed(sort));
            }
            SortNode::Declared(name) => {
                self.sorts_said_hold(self.sorts@.len() as int, sort.at(), name);
            }
            SortNode::Bool | SortNode::Int => {}
        }
    }

    /// Each datatype has a constructor with values, given those `Signature` lists before it.
    proof fn values_of_a_datatype(&self, at: int)
        requires
            self.reads_well(),
            self.complete(),
            0 <= at < self.signature().datatypes.len(),
        ensures
            self.signature().has_a_constructor_with_values(
                self.signature().datatype_names().take(at),
                self.signature().datatype_names()[at],
            ),
    {
        let sig = self.signature();
        let places = self.datatypes_held();
        self.datatype_places_hold(self.sorts@.len() as int);
        let datatype = places[at];
        assert(0 <= datatype.at() < self.sorts@.len());
        assert(self.sorts@[datatype.at()] is Datatype);
        assert(SortId(datatype.at() as usize) == datatype);
        assert(self.is_closed(datatype));
        let names = self.constructors@[datatype]@;
        let with = choose|with: int| 0 <= with < names.len() && self.constructor_has_a_value(#[trigger] names[with], datatype);
        let d = sig.datatype_names()[at];
        self.ctors_of_a_datatype(datatype);
        assert(d == self.datatype_name(datatype));
        self.constructor_names_differ(datatype);
        let ctors = sig.ctors_of(d);
        assert(ctors == self.datatype_entry(datatype).1);
        lookup_finds_its_entry(ctors, with);
        let known = sig.datatype_names().take(at);
        assert forall|t: int| 0 <= t < ctors[with].1.len() implies sig.has_value_given(known, #[trigger] ctors[with].1[t]) by {
            let field = self.fields_at(names[with])[t];
            assert(ctors[with] == self.constructor_entry(names[with]));
            assert(ctors[with].1[t] == self.ty_of(field));
            self.value_below_is_given(datatype, at, field);
        }
        assert(sig.constructor_has_values(known, d, with));
    }

    /// Whatever a question read into a complete arena, Lean's `Signature` can say and Lean's checker takes.
    pub proof fn says_it_as_lean_can(&self)
        requires
            self.reads_well(),
            self.complete(),
        ensures
            self.says_only_what_lean_can(),
    {
        let sig = self.signature();
        let places = self.datatypes_held();
        self.datatype_places_hold(self.sorts@.len() as int);
        assert forall|at: int| 0 <= at < sig.datatypes.len() implies sig.has_a_constructor_with_values(
            sig.datatype_names().take(at),
            #[trigger] sig.datatype_names()[at],
        ) by {
            self.values_of_a_datatype(at);
        }
        assert forall|i: int| 0 <= i < sig.datatypes.len() implies sig.datatype_is_well_formed(#[trigger] sig.datatypes[i]) by {
            let datatype = places[i];
            assert(0 <= datatype.at() < self.sorts@.len());
            assert(self.sorts@[datatype.at()] is Datatype);
            assert(SortId(datatype.at() as usize) == datatype);
            assert(self.is_closed(datatype));
            assert(sig.datatypes[i] == self.datatype_entry(datatype));
            self.ctors_of_a_datatype(datatype);
            self.constructor_names_differ(datatype);
            every_datatype_has_a_value(sig, i);
            let d = sig.datatypes[i];
            let names = self.constructors@[datatype]@;
            assert forall|c: int, t: int|
                0 <= c < sig.ctors_of(d.0).len() && 0 <= t < sig.ctors_of(d.0)[c].1.len()
                implies sig.declared(#[trigger] sig.ctors_of(d.0)[c].1[t]) by {
                assert(sig.ctors_of(d.0)[c] == self.constructor_entry(names[c]));
                assert(self.is_constructor_of(names[c], datatype));
                let field = self.fields_at(names[c])[t];
                assert(sig.ctors_of(d.0)[c].1[t] == self.ty_of(field));
                assert(self.symbol_fits(symbol_view(self.symbols@[names[c]])));
                self.every_sort_is_lean_declared(field);
            }
            let ctor_names = d.1.map_values(|c: (Name, Seq<Ty>)| c.0);
            assert forall|one: int, other: int| 0 <= one < other < ctor_names.len()
                implies #[trigger] ctor_names[one] != #[trigger] ctor_names[other] by {
                assert(ctor_names[one] == d.1[one].0);
                assert(ctor_names[other] == d.1[other].0);
            }
            no_repeats_of_distinct(ctor_names);
        }
        assert forall|i: int| 0 <= i < sig.symbols.len() implies sig.symbol_is_well_formed(#[trigger] sig.symbols[i]) by {
            self.functions_said_hold(self.names@.len() as int);
            let name = self.functions_said(self.names@.len() as int)[i];
            assert(sig.symbols[i] == self.function_entry(name));
            assert(self.names_a_function(name));
            assert(self.symbol_fits(symbol_view(self.symbols@[name])));
            if let SymbolView::Function { params, result } = symbol_view(self.symbols@[name]) {
                self.every_sort_is_lean_declared(result);
                assert forall|t: int| 0 <= t < sig.symbols[i].1.0.len() implies sig.declared(#[trigger] sig.symbols[i].1.0[t]) by {
                    assert(sig.symbols[i].1.0[t] == self.ty_of(params[t]));
                    self.every_sort_is_lean_declared(params[t]);
                }
            }
        }
        assert forall|datatype: SortId, at: int| self.constructors@.contains_key(datatype)
            && 0 <= at < self.constructors@[datatype]@.len()
            implies self.is_constructor_of(#[trigger] self.constructors@[datatype]@[at], datatype) by {
            assert(self.is_closed(datatype));
            assert(self.is_constructor_of(self.constructors@[datatype]@[at], datatype));
        }
    }

    /// This name declares a function.
    spec fn names_a_function(&self, name: NameId) -> bool {
        self.symbols@.contains_key(name) && self.symbols@[name] is Function
    }

    proof fn functions_said_hold(&self, upto: int)
        requires
            0 <= upto <= self.names@.len(),
        ensures
            forall|at: int| 0 <= at < self.functions_said(upto).len() ==> self.names_a_function(#[trigger] self.functions_said(upto)[at]),
        decreases upto,
    {
        if upto > 0 {
            self.functions_said_hold(upto - 1);
            let before = self.functions_said(upto - 1);
            let name = NameId((upto - 1) as usize);
            if self.names_a_function(name) {
                assert(self.functions_said(upto) == before.push(name));
                assert forall|at: int| 0 <= at < self.functions_said(upto).len() implies self.names_a_function(#[trigger] self.functions_said(upto)[at]) by {
                    if at < before.len() {
                        assert(self.functions_said(upto)[at] == before[at]);
                    } else {
                        assert(self.functions_said(upto)[at] == name);
                    }
                }
            } else {
                assert(self.functions_said(upto) == before);
            }
        }
    }

    /// The functions said go up by name, and each function below this is among them.
    proof fn functions_said_rise(&self, upto: int)
        requires
            0 <= upto <= self.names@.len(),
        ensures
            forall|at: int| 0 <= at < self.functions_said(upto).len() ==> (#[trigger] self.functions_said(upto)[at]).0 < upto,
            forall|one: int, other: int| 0 <= one < other < self.functions_said(upto).len()
                ==> #[trigger] self.functions_said(upto)[one].0 < #[trigger] self.functions_said(upto)[other].0,
            forall|name: NameId| name.0 < upto && self.names_a_function(name) ==> #[trigger] self.functions_said(upto).contains(name),
        decreases upto,
    {
        self.counts_fit();
        if upto > 0 {
            self.functions_said_rise(upto - 1);
            let before = self.functions_said(upto - 1);
            let last = NameId((upto - 1) as usize);
            if self.names_a_function(last) {
                let now = before.push(last);
                assert(self.functions_said(upto) == now);
                assert forall|at: int| 0 <= at < now.len() implies (#[trigger] now[at]).0 < upto by {
                    if at < before.len() {
                        assert(now[at] == before[at]);
                    }
                }
                assert forall|one: int, other: int| 0 <= one < other < now.len() implies #[trigger] now[one].0 < #[trigger] now[other].0 by {
                    assert(now[one] == before[one]);
                    if other < before.len() {
                        assert(now[other] == before[other]);
                    } else {
                        assert(now[other] == last);
                    }
                }
                assert forall|name: NameId| name.0 < upto && self.names_a_function(name) implies #[trigger] now.contains(name) by {
                    if name.0 == upto - 1 {
                        assert(name == last);
                        assert(now[before.len() as int] == name);
                    } else {
                        assert(before.contains(name));
                        let at = choose|at: int| 0 <= at < before.len() && before[at] == name;
                        assert(now[at] == name);
                    }
                }
            } else {
                assert(self.functions_said(upto) == before);
                assert forall|name: NameId| name.0 < upto && self.names_a_function(name) implies #[trigger] before.contains(name) by {
                    if name.0 == upto - 1 {
                        assert(name == last);
                    }
                }
            }
        }
    }

    /// `symbolOf` finds a function an arena holds.
    proof fn symbol_of_a_function(&self, name: NameId)
        requires
            self.reads_well(),
            self.holds_name(name),
            self.names_a_function(name),
        ensures
            self.signature().symbol_of(self.text_of(name)) == Some(self.function_entry(name).1),
    {
        let upto = self.names@.len() as int;
        self.functions_said_rise(upto);
        self.functions_said_hold(upto);
        let names = self.functions_said(upto);
        let list = self.signature().symbols;
        assert(names.contains(name));
        let at = choose|at: int| 0 <= at < names.len() && names[at] == name;
        assert(list[at] == self.function_entry(name));
        assert forall|one: int, other: int| 0 <= one < other < list.len() implies #[trigger] list[one].0 != #[trigger] list[other].0 by {
            assert(names[one].0 < names[other].0);
            assert(names[one].0 < upto);
            assert(names[other].0 < upto);
            assert(self.names_a_function(names[one]));
            assert(self.names_a_function(names[other]));
            assert(list[one] == self.function_entry(names[one]));
            assert(list[other] == self.function_entry(names[other]));
            self.names_have_their_own_text(names[one], names[other]);
        }
        lookup_finds_its_entry(list, at);
    }

    /// What `Signature` holds of a function is what it was declared with.
    pub proof fn signature_says_function(&self, id: NameId, text: Name, params: Seq<SortId>, result: SortId)
        requires
            self.reads_well(),
            self.declares_function(id, text, params, result),
        ensures
            self.signature().symbol_of(text) == Some((params.map_values(|param: SortId| self.ty_of(param)), self.ty_of(result))),
    {
        self.symbol_of_a_function(id);
    }

    /// `Signature` holds a sort that was declared.
    pub proof fn signature_says_sort(&self, sort: SortId, text: Name)
        requires
            self.declares_sort(sort, text),
        ensures
            self.signature().sorts.contains(text),
    {
        self.sorts_said_hold(self.sorts@.len() as int, sort.0 as int, self.sorts@[sort.0 as int]->Declared_0);
    }

    /// What `Signature` holds of a datatype is what it was declared with: each constructor's name, and its fields'
    /// sorts by position.
    pub proof fn signature_says_datatype(&self, datatype: SortId, text: Name, declared: Seq<ConstructorDeclaration>)
        requires
            self.reads_well(),
            self.is_datatype(datatype),
            self.is_named(datatype, text),
            self.holds_declared_datatype(datatype, declared),
        ensures
            self.signature().ctors_of(text).len() == declared.len(),
            forall|at: int| 0 <= at < declared.len() ==> self.says_constructor_as_declared(#[trigger] self.signature().ctors_of(text)[at], declared[at]),
    {
        assert(SortId(datatype.at() as usize) == datatype);
        self.ctors_of_a_datatype(datatype);
        let names = self.constructors@[datatype]@;
        assert forall|at: int| 0 <= at < declared.len() implies self.says_constructor_as_declared(#[trigger] self.signature().ctors_of(text)[at], declared[at]) by {
            assert(self.holds_declared_constructor(names[at], datatype, declared[at]));
            assert(self.signature().ctors_of(text)[at] == self.constructor_entry(names[at]));
            let fields = self.fields_at(names[at]);
            assert forall|each: int| 0 <= each < declared[at].fields@.len()
                implies #[trigger] self.constructor_entry(names[at]).1[each] == self.ty_of(declared[at].fields@[each].sort) by {
                assert(fields[each] == declared[at].fields@[each].sort);
            }
        }
    }

    /// This is what `Signature` holds of this constructor as it was declared.
    pub closed spec fn says_constructor_as_declared(&self, entry: (Name, Seq<Ty>), declared: ConstructorDeclaration) -> bool {
        &&& entry.0 == declared.name@
        &&& entry.1.len() == declared.fields@.len()
        &&& forall|each: int| 0 <= each < declared.fields@.len() ==> #[trigger] entry.1[each] == self.ty_of(declared.fields@[each].sort)
    }

    /// What `says_constructor_as_declared` says.
    pub proof fn a_constructor_as_declared(&self, entry: (Name, Seq<Ty>), declared: ConstructorDeclaration)
        requires
            self.says_constructor_as_declared(entry, declared),
        ensures
            entry.0 == declared.name@,
            entry.1.len() == declared.fields@.len(),
            forall|each: int| 0 <= each < declared.fields@.len() ==> #[trigger] entry.1[each] == self.ty_of(declared.fields@[each].sort),
    {
    }

    /// A sort `Signature` holds was declared, at a place below this.
    proof fn sorts_said_come_from(&self, upto: int, text: Name) -> (place: int)
        requires
            self.sorts_said(upto).contains(text),
        ensures
            0 <= place < upto <= self.sorts@.len(),
            self.sorts@[place] is Declared,
            self.text_of(self.sorts@[place]->Declared_0) == text,
        decreases upto,
    {
        let before = self.sorts_said(upto - 1);
        let at = choose|at: int| 0 <= at < self.sorts_said(upto).len() && self.sorts_said(upto)[at] == text;
        match self.sorts@[upto - 1] {
            SortNode::Declared(name) => {
                assert(self.sorts_said(upto) == before.push(self.text_of(name)));
                if at == before.len() {
                    upto - 1
                } else {
                    assert(before[at] == text);
                    assert(before.contains(text));
                    self.sorts_said_come_from(upto - 1, text)
                }
            }
            _ => {
                assert(self.sorts_said(upto) == before);
                self.sorts_said_come_from(upto - 1, text)
            }
        }
    }

    proof fn sort_of_signature_stays(&self, before: &Terms, text: Name)
        requires
            self.extends(before),
            before.reads_well(),
            before.signature().sorts.contains(text),
        ensures
            self.signature().sorts.contains(text),
    {
        let place = before.sorts_said_come_from(before.sorts@.len() as int, text);
        let name = before.sorts@[place]->Declared_0;
        assert(before.node_fits(before.sorts@[place], place));
        assert(self.sorts@[place] == before.sorts@[place]);
        self.name_stays(before, name);
        self.sorts_said_hold(self.sorts@.len() as int, place, name);
    }

    proof fn symbol_of_signature_stays(&self, before: &Terms, text: Name)
        requires
            self.extends(before),
            before.reads_well(),
            self.reads_well(),
            before.signature().symbol_of(text) is Some,
        ensures
            self.signature().symbol_of(text) == before.signature().symbol_of(text),
    {
        let upto = before.names@.len() as int;
        let at = lookup_comes_from(before.signature().symbols, text);
        before.functions_said_hold(upto);
        before.functions_said_rise(upto);
        let names = before.functions_said(upto);
        let name = names[at];
        assert(before.names_a_function(name));
        assert(name.0 < upto);
        assert(before.signature().symbols[at] == before.function_entry(name));
        before.symbol_of_a_function(name);
        self.name_stays(before, name);
        assert(self.symbols@[name] == before.symbols@[name]);
        assert(self.names_a_function(name));
        self.symbol_of_a_function(name);
        assert(before.symbol_fits(symbol_view(before.symbols@[name])));
        if let SymbolView::Function { params, result } = symbol_view(before.symbols@[name]) {
            self.ty_stays(before, result);
            let now = params.map_values(|param: SortId| self.ty_of(param));
            let then = params.map_values(|param: SortId| before.ty_of(param));
            assert forall|place: int| 0 <= place < params.len() implies #[trigger] now[place] == then[place] by {
                self.ty_stays(before, params[place]);
            }
            assert(now =~= then);
        }
    }

    proof fn ctors_of_signature_stay(&self, before: &Terms, text: Name)
        requires
            self.extends(before),
            before.ready(),
            self.ready(),
            before.signature().ctors_of(text).len() > 0,
        ensures
            self.signature().ctors_of(text) == before.signature().ctors_of(text),
    {
        let at = lookup_comes_from(before.signature().datatypes, text);
        before.datatype_places_hold(before.sorts@.len() as int);
        let datatype = before.datatypes_held()[at];
        let place = datatype.at();
        assert(before.sorts@[place] is Datatype);
        assert(self.sorts@[place] == before.sorts@[place]);
        assert(before.signature().datatypes[at] == before.datatype_entry(datatype));
        before.ctors_of_a_datatype(datatype);
        self.ctors_of_a_datatype(datatype);
        assert(before.node_fits(before.sorts@[place], place));
        self.name_stays(before, before.sorts@[place]->Datatype_0);
        assert(SortId(place as usize) == datatype);
        assert(before.constructors@.contains_key(datatype));
        assert(before.is_closed(datatype));
        let names = before.constructors@[datatype]@;
        assert(self.constructors@[datatype]@ == names);
        assert forall|one: int| 0 <= one < names.len() implies #[trigger] self.datatype_entry(datatype).1[one] == before.datatype_entry(datatype).1[one] by {
            let name = names[one];
            assert(before.is_constructor_of(name, datatype));
            self.name_stays(before, name);
            assert(self.symbols@[name] == before.symbols@[name]);
            assert(before.symbol_fits(symbol_view(before.symbols@[name])));
            let fields = before.fields_at(name);
            assert(self.fields_at(name) == fields);
            let now = fields.map_values(|field: SortId| self.ty_of(field));
            let then = fields.map_values(|field: SortId| before.ty_of(field));
            assert forall|each: int| 0 <= each < fields.len() implies #[trigger] now[each] == then[each] by {
                self.ty_stays(before, fields[each]);
            }
            assert(now =~= then);
        }
        assert(self.datatype_entry(datatype).1 =~= before.datatype_entry(datatype).1);
    }

    /// What `Signature` holds of a declaration it goes on holding as an arena grows.
    pub proof fn signature_stays(&self, before: &Terms, text: Name)
        requires
            self.extends(before),
            before.ready(),
            self.ready(),
        ensures
            before.signature().sorts.contains(text) ==> self.signature().sorts.contains(text),
            before.signature().symbol_of(text) is Some ==> self.signature().symbol_of(text) == before.signature().symbol_of(text),
            before.signature().ctors_of(text).len() > 0 ==> self.signature().ctors_of(text) == before.signature().ctors_of(text),
    {
        if before.signature().sorts.contains(text) {
            self.sort_of_signature_stays(before, text);
        }
        if before.signature().symbol_of(text) is Some {
            self.symbol_of_signature_stays(before, text);
        }
        if before.signature().ctors_of(text).len() > 0 {
            self.ctors_of_signature_stay(before, text);
        }
    }

    /// A datatype's name stays what it said as more is declared.
    pub proof fn is_named_carries_on(&self, before: &Terms, sort: SortId, text: Name)
        requires
            self.extends(before),
            before.reads_well(),
            before.is_named(sort, text),
        ensures
            self.is_named(sort, text),
    {
        let at = sort.0 as int;
        assert(self.sorts@[at] == before.sorts@[at]);
        assert(before.node_fits(before.sorts@[at], at));
        match before.sorts@[at] {
            SortNode::Declared(name) | SortNode::Datatype(name) => {
                self.name_stays(before, name);
            }
            SortNode::Bool | SortNode::Int | SortNode::Array { .. } => {}
        }
    }
    @*/

    /// The id of a name, the same each time it is asked for.
    pub fn name(&mut self, text: &str) -> NameId /*@ named id @*/
    /*@
        requires
            old(self).reads_well(),
            declarations_are_lawful(),
        ensures
            final(self).reads_well(),
            final(self).extends(old(self)),
            final(self).holds_name(id),
            final(self).text_of(id) == text@,
            final(self).adds_only_names(old(self)),
            final(self).same_terms_as(old(self)),
            old(self).well() ==> final(self).well(),
    @*/ {
        /*@ proof { old(self).extends_itself(); if old(self).well() { self.well_with_the_same_signature(old(self)); } } @*/
        let key = text.to_string();
        if let Some(id) = self.name_ids.get(&key) {
            /*@ proof { assert(self.names@[id.0 as int] == key); } @*/
            return *id;
        }
        let id = NameId(self.names.len());
        self.names.push(text.to_string());
        self.name_ids.insert(key, id);
        /*@
        proof {
            let before = old(self);
            assert forall|at: int| 0 <= at < before.names@.len() implies #[trigger] self.names@[at] == before.names@[at] by {
                assert(self.names@[at] == before.names@[at]);
            }
            assert forall|at: int| 0 <= at < self.names@.len() implies #[trigger] self.name_ids@.contains_key(self.names@[at])
                && self.name_ids@[self.names@[at]] == NameId(at as usize) by {
                if at < before.names@.len() {
                    assert(self.names@[at] == before.names@[at]);
                    assert(before.names@[at] != key);
                }
            }
            assert forall|one: int, other: int| 0 <= one < other < self.names@.len()
                implies #[trigger] self.names@[one]@ != #[trigger] self.names@[other]@ by {
                if other == before.names@.len() {
                    assert(self.names@[one] == before.names@[one]);
                    assert(before.names@[one] != key);
                } else {
                    assert(self.names@[one] == before.names@[one]);
                    assert(self.names@[other] == before.names@[other]);
                }
            }
            self.names_grew_only(before);
            if before.well() {
                self.well_with_the_same_signature(before);
            }
        }
        @*/
        id
    }

    /// The id of a name, if anything has used it.
    pub fn known_name(&self, text: &str) -> Option<NameId> /*@ named id @*/
    /*@
        requires
            self.reads_well(),
            declarations_are_lawful(),
        ensures
            match id {
                Some(id) => self.holds_name(id) && self.text_of(id) == text@,
                None => forall|name: NameId| self.holds_name(name) ==> self.text_of(name) != text@,
            },
    @*/ {
        let key = text.to_string();
        let id = self.name_ids.get(&key).copied();
        /*@
        proof {
            if let Some(id) = id {
                assert(self.names@[id.0 as int] == key);
            } else {
                assert forall|name: NameId| self.holds_name(name) implies self.text_of(name) != text@ by {
                    let at = name.0 as int;
                    assert(self.name_ids@.contains_key(self.names@[at]));
                }
            }
        }
        @*/
        id
    }

    /// The id of a sort, the same each time it is asked for.
    pub fn sort(&mut self, node: SortNode) -> SortId /*@ named id @*/
    /*@
        requires
            old(self).reads_well(),
            declarations_are_lawful(),
            old(self).node_fits(node, old(self).sort_count()),
        ensures
            final(self).reads_well(),
            final(self).extends(old(self)),
            final(self).holds_sort(id),
            final(self).sort_at(id) == node,
            final(self).same_terms_as(old(self)),
            final(self).same_constructors_and_symbols(old(self)),
            old(self).holds_sort(id) ==> final(self).same_sorts_as(old(self)),
            !old(self).holds_sort(id) ==> id.at() == old(self).sort_count() && final(self).one_sort_more_than(old(self), node),
    @*/ {
        /*@ proof { old(self).extends_itself(); } @*/
        if let Some(id) = self.sort_ids.get(&node) {
            return *id;
        }
        let id = SortId(self.sorts.len());
        self.sorts.push(node);
        self.sort_ids.insert(node, id);
        /*@
        proof {
            let before = old(self);
            assert forall|at: int| 0 <= at < self.sorts@.len() implies #[trigger] self.sort_ids@.contains_key(self.sorts@[at])
                && self.sort_ids@[self.sorts@[at]] == SortId(at as usize) by {
                if at < before.sorts@.len() {
                    assert(self.sorts@[at] == before.sorts@[at]);
                    assert(before.sort_ids@.contains_key(before.sorts@[at]));
                    assert(before.sorts@[at] != node);
                }
            }
            assert forall|key: SortNode| #[trigger] self.sort_ids@.contains_key(key) implies {
                &&& self.sort_ids@[key].0 < self.sorts@.len()
                &&& self.sorts@[self.sort_ids@[key].0 as int] == key
            } by {
                if key != node {
                    assert(before.sort_ids@.contains_key(key));
                }
            }
            self.sort_grew_only(before, node);
        }
        @*/
        id
    }

    /// Declares a sort, or finds the one this name already declared. A declared sort and a datatype of
    /// one name are two different sorts, so the second to arrive is refused.
    pub fn declare_sort(&mut self, name: &str) -> Result<SortId, TermError> /*@ named sort @*/
    /*@
        requires
            old(self).ready(),
            declarations_are_lawful(),
        ensures
            final(self).ready(),
            final(self).extends(old(self)),
            final(self).keeps_terms_of(old(self)),
            match sort {
                Ok(sort) => {
                    &&& final(self).declares_sort(sort, name@)
                    &&& final(self).declares_only(old(self), seq![name@], Seq::empty(), Seq::empty())
                },
                Err(why) => final(self).has_a_datatype_named(name@) && why is DeclaredTwice,
            },
    @*/ {
        let id = self.name(name);
        if self.sort_ids.contains_key(&SortNode::Datatype(id)) {
            /*@
            proof {
                let at = self.sort_ids@[SortNode::Datatype(id)].0 as int;
                assert(self.sorts@[at] == SortNode::Datatype(id));
                assert(self.is_named(SortId(at as usize), name@));
                self.ready_after_names(old(self));
            }
            @*/
            return Err(TermError::DeclaredTwice);
        }
        /*@ let ghost named = *self; @*/
        let sort = self.sort(SortNode::Declared(id));
        /*@
        proof {
            self.extends_on(&named, old(self));
            self.complete_after_a_sort(old(self));
            self.well_as_it_declares_more(old(self));
            self.only_this_sort_is_new(old(self), &named, sort, SortNode::Declared(id));
            assert forall|at: int| old(self).sorts@.len() <= at < self.sorts@.len()
                implies self.new_sort_is_named(#[trigger] self.sorts@[at], seq![name@], Seq::empty()) by {
                assert(self.sorts@[at] == SortNode::Declared(id));
                assert(seq![name@][0] == name@);
            }
        }
        @*/
        Ok(sort)
    }

    /// The sort a name declared, whichever kind it is.
    pub fn named_sort(&self, name: &str) -> Result<SortId, TermError> /*@ named sort @*/
    /*@
        requires
            self.reads_well(),
            declarations_are_lawful(),
        ensures
            match sort {
                Ok(sort) => self.holds_sort(sort) && self.is_named(sort, name@),
                Err(_) => forall|sort: SortId| self.holds_sort(sort) ==> !self.is_named(sort, name@),
            },
    @*/ {
        let id = self.known_name(name).ok_or(TermError::UnknownName)?;
        let found = match self.sort_ids.get(&SortNode::Declared(id)) {
            Some(declared) => Ok(*declared),
            None => self
                .sort_ids
                .get(&SortNode::Datatype(id))
                .copied()
                .ok_or(TermError::UnknownName),
        };
        /*@
        proof {
            if found is Err {
                assert forall|sort: SortId| self.holds_sort(sort) implies !self.is_named(sort, name@) by {
                    let at = sort.0 as int;
                    if self.is_named(sort, name@) {
                        assert(self.sort_ids@.contains_key(self.sorts@[at]));
                        let named = self.sorts@[at];
                        match named {
                            SortNode::Declared(other) | SortNode::Datatype(other) => {
                                assert(self.node_fits(named, at));
                                assert(self.names@[other.0 as int]@ == self.names@[id.0 as int]@);
                                assert(other == id) by {
                                    if other.0 != id.0 {
                                        if other.0 < id.0 {
                                            assert(self.names@[other.0 as int]@ != self.names@[id.0 as int]@);
                                        } else {
                                            assert(self.names@[id.0 as int]@ != self.names@[other.0 as int]@);
                                        }
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }
        }
        @*/
        found
    }

    /// Declares a function, or a constant when it takes no parameters. Declaring one name twice the
    /// same way is one declaration, since a lemma's question can declare what this one does.
    pub fn declare_function(&mut self, name: &str, params: Vec<SortId>, result: SortId) -> Result<NameId, TermError> /*@ named id @*/
    /*@
        requires
            old(self).ready(),
            declarations_are_lawful(),
            forall|at: int| 0 <= at < params@.len() ==> old(self).holds_sort(#[trigger] params@[at]),
            old(self).holds_sort(result),
        ensures
            final(self).ready(),
            final(self).extends(old(self)),
            final(self).keeps_terms_of(old(self)),
            id matches Ok(id) ==> final(self).declares_function(id, name@, params@, result),
            id matches Err(why) ==> why is DeclaredTwice,
            id is Ok ==> final(self).declares_only(old(self), Seq::empty(), seq![name@], Seq::empty()),
    @*/ {
        let id = self.name(name);
        let symbol = Symbol::Function { params, result };
        /*@ proof { assert(self.symbol_fits(symbol_view(symbol))); } @*/
        /*@ let ghost named = *self; @*/
        let done = self.declare(id, symbol);
        /*@
        proof {
            self.extends_on(&named, old(self));
            assert forall|other: NameId| #[trigger] self.symbols@.contains_key(other) && !old(self).symbols@.contains_key(other)
                implies (self.symbols@[other] matches Symbol::Selector { field, .. } ==> declared(self.sig(), field)) by {
                assert(other == id);
            }
            self.well_as_it_declares_more(old(self));
            assert forall|at: int| old(self).sorts@.len() <= at < self.sorts@.len()
                implies self.new_sort_is_named(#[trigger] self.sorts@[at], Seq::empty(), Seq::empty()) by {
            }
            assert forall|other: NameId| #[trigger] self.names_a_function(other) && !old(self).names_a_function(other)
                implies seq![name@].contains(self.text_of(other)) by {
                if old(self).symbols@.contains_key(other) {
                    assert(self.symbols@[other] == old(self).symbols@[other]);
                }
                assert(other == id);
                assert(seq![name@][0] == name@);
            }
            self.complete_after_a_sort(old(self));
        }
        @*/
        match done {
            Ok(()) => Ok(id),
            Err(error) => Err(error),
        }
    }

    fn declare(&mut self, name: NameId, symbol: Symbol) -> Result<(), TermError> /*@ named declared @*/
    /*@
        requires
            old(self).reads_well(),
            declarations_are_lawful(),
            old(self).holds_name(name),
            old(self).symbol_fits(symbol_view(symbol)),
        ensures
            final(self).reads_well(),
            final(self).extends(old(self)),
            final(self).names@ == old(self).names@,
            final(self).name_ids@ == old(self).name_ids@,
            final(self).sorts@ == old(self).sorts@,
            final(self).sort_ids@ == old(self).sort_ids@,
            final(self).constructors@ == old(self).constructors@,
            final(self).same_terms_as(old(self)),
            final(self).symbols@ == old(self).symbols@ || final(self).symbols@ == old(self).symbols@.insert(name, symbol),
            declared matches Err(why) ==> why is DeclaredTwice,
            declared is Ok ==> final(self).symbols@.contains_key(name) && symbol_view(final(self).symbols@[name]) == symbol_view(symbol),
    @*/ {
        /*@ proof { name_ids_are_ordered(); old(self).extends_itself(); } @*/
        if let Some(existing) = self.symbols.get(&name) {
            return if existing.same(&symbol) {
                Ok(())
            } else {
                Err(TermError::DeclaredTwice)
            };
        }
        self.symbols.insert(name, symbol);
        /*@ proof { self.a_symbol_grew_only(old(self), name, symbol); } @*/
        Ok(())
    }

    /// Declares a datatype by its constructors. The caller has made its sort with `datatype_sort`, so
    /// that a constructor's fields can name it.
    pub fn declare_datatype(
        &mut self,
        datatype: SortId,
        constructors: &[ConstructorDeclaration],
    ) -> Result<(), TermError> /*@ named declared @*/
    /*@
        requires
            old(self).ready_but(datatype),
            declarations_are_lawful(),
            old(self).is_datatype(datatype),
            old(self).may_close(datatype),
            forall|one: int, each: int| 0 <= one < constructors@.len() && 0 <= each < constructors@[one].fields@.len()
                ==> old(self).holds_sort(#[trigger] constructors@[one].fields@[each].sort),
        ensures
            final(self).reads_well(),
            final(self).extends(old(self)),
            final(self).same_sorts_as(old(self)),
            final(self).keeps_terms_of(old(self)),
            declared is Ok ==> {
                &&& final(self).ready()
                &&& constructors@.len() > 0
                &&& says_each_name_once(constructors@)
                &&& final(self).holds_declared_datatype(datatype, constructors@)
                &&& final(self).declares_only(old(self), Seq::empty(), Seq::empty(), Seq::empty())
            },
            declared matches Err(why) ==> constructors@.len() == 0 || why is DeclaredTwice || why is BadDatatype || why is NotInThisArena,
    @*/ {
        /*@ proof { old(self).extends_itself(); old(self).ready_but_reads_well(datatype); } @*/
        if constructors.is_empty() {
            return Err(TermError::IllSorted);
        }
        self.refuse_bad_shape(datatype, constructors)?;
        let mut names: Vec<NameId> = Vec::new();
        for constructor in /*@ one: @*/ constructors.iter()
        /*@
            invariant
                self.reads_well(),
                declarations_are_lawful(),
                self.extends(old(self)),
                self.same_sorts_as(old(self)),
                self.same_terms_as(old(self)),
                self.constructors@ == old(self).constructors@,
                old(self).reads_well(),
                old(self).is_datatype(datatype),
                says_each_name_once(constructors@),
                forall|other: NameId| #[trigger] self.names_a_function(other) ==> old(self).names_a_function(other),
                names@.len() == one.index@,
                forall|at: int| 0 <= at < one.index@ ==> self.holds_declared_constructor(#[trigger] names@[at], datatype, constructors@[at]),
                forall|one_of: int, each: int| 0 <= one_of < constructors@.len() && 0 <= each < constructors@[one_of].fields@.len()
                    ==> self.holds_sort(#[trigger] constructors@[one_of].fields@[each].sort),
        @*/
        {
            /*@ let ghost at = one.index@ as int; @*/
            /*@ let ghost before_name = *self; @*/
            let constructor_name = self.name(constructor.name.as_str());
            /*@
            proof {
                assert forall|other: NameId| #[trigger] self.names_a_function(other) implies old(self).names_a_function(other) by {
                    assert(before_name.names_a_function(other));
                }
            }
            @*/
            /*@ proof { self.extends_on(&before_name, old(self)); self.declared_constructors_carry_on(&before_name, names@, datatype, constructors@, at); } @*/
            let mut fields: Vec<SortId> = Vec::new();
            let mut selectors: Vec<NameId> = Vec::new();
            for field in /*@ each: @*/ constructor.fields.iter()
            /*@
                invariant
                    self.reads_well(),
                    declarations_are_lawful(),
                    self.extends(old(self)),
                    self.same_sorts_as(old(self)),
                    self.same_terms_as(old(self)),
                    self.constructors@ == old(self).constructors@,
                    old(self).reads_well(),
                    old(self).is_datatype(datatype),
                    says_each_name_once(constructors@),
                    forall|other: NameId| #[trigger] self.names_a_function(other) ==> old(self).names_a_function(other),
                    0 <= at < constructors@.len(),
                    *constructor == constructors@[at],
                    names@.len() == at,
                    self.holds_name(constructor_name),
                    self.text_of(constructor_name) == constructor.name@,
                    fields@.len() == each.index@,
                    selectors@.len() == each.index@,
                    forall|place: int| 0 <= place < each.index@ ==> self.selector_holds(selectors@[place], datatype, constructor_name, #[trigger] fields@[place], constructor.fields@[place]),
                    forall|at_before: int| 0 <= at_before < at ==> self.holds_declared_constructor(#[trigger] names@[at_before], datatype, constructors@[at_before]),
                    forall|one_of: int, each_of: int| 0 <= one_of < constructors@.len() && 0 <= each_of < constructors@[one_of].fields@.len()
                        ==> self.holds_sort(#[trigger] constructors@[one_of].fields@[each_of].sort),
            @*/
            {
                /*@ let ghost before_selector = *self; @*/
                /*@ let ghost place = each.index@ as int; @*/
                let selector = self.name(field.selector.as_str());
                /*@ let ghost named = *self; @*/
                let symbol = Symbol::Selector {
                    datatype,
                    constructor: constructor_name,
                    field: field.sort,
                };
                /*@
                proof {
                    assert(self.holds_sort(datatype));
                    assert(self.holds_name(constructor_name));
                    assert(self.holds_sort(constructors@[at].fields@[place].sort));
                    assert(self.symbol_fits(symbol_view(symbol)));
                    assert(self.text_of(selector) == field.selector@);
                }
                @*/
                let declared = self.declare(selector, symbol);
                /*@
                proof {
                    self.extends_on(&named, &before_selector);
                    self.extends_on(&before_selector, old(self));
                    assert forall|other: NameId| #[trigger] self.names_a_function(other) implies old(self).names_a_function(other) by {
                        assert(named.names_a_function(other));
                        assert(before_selector.names_a_function(other));
                    }
                    self.declared_constructors_carry_on(&before_selector, names@, datatype, constructors@, at);
                    self.selectors_carry_on(&before_selector, selectors@, fields@, datatype, constructor_name, constructor.fields@, place);
                }
                @*/
                declared?;
                fields.push(field.sort);
                selectors.push(selector);
                /*@
                proof {
                    assert forall|at_place: int| 0 <= at_place < place + 1
                        implies self.selector_holds(selectors@[at_place], datatype, constructor_name, #[trigger] fields@[at_place], constructor.fields@[at_place]) by {
                        if at_place == place {
                            assert(self.names@[selector.0 as int] == named.names@[selector.0 as int]);
                        }
                    }
                }
                @*/
            }
            /*@ let ghost before_constructor = *self; @*/
            /*@ let ghost fields_said = fields@; @*/
            /*@ let ghost selectors_said = selectors@; @*/
            let symbol = Symbol::Constructor {
                datatype,
                fields,
                selectors,
            };
            /*@
            proof {
                assert forall|place: int| 0 <= place < fields_said.len() implies self.holds_sort(#[trigger] fields_said[place]) by {
                    assert(self.selector_holds(selectors_said[place], datatype, constructor_name, fields_said[place], constructor.fields@[place]));
                    assert(self.holds_sort(constructors@[at].fields@[place].sort));
                }
                assert forall|place: int| 0 <= place < selectors_said.len() implies self.holds_name(#[trigger] selectors_said[place]) by {
                    assert(self.selector_holds(selectors_said[place], datatype, constructor_name, fields_said[place], constructor.fields@[place]));
                }
                assert(self.symbol_fits(symbol_view(symbol)));
            }
            @*/
            let declared = self.declare(constructor_name, symbol);
            /*@
            proof {
                self.extends_on(&before_constructor, old(self));
                self.declared_constructors_carry_on(&before_constructor, names@, datatype, constructors@, at);
                assert forall|other: NameId| #[trigger] self.names_a_function(other) implies old(self).names_a_function(other) by {
                    assert(before_constructor.names_a_function(other));
                }
                if declared is Ok {
                    self.a_constructor_holds(&before_constructor, constructor_name, datatype, fields_said, selectors_said, constructors@, at);
                }
            }
            @*/
            declared?;
            names.push(constructor_name);
            /*@
            proof {
                assert forall|at_before: int| 0 <= at_before < at + 1
                    implies self.holds_declared_constructor(#[trigger] names@[at_before], datatype, constructors@[at_before]) by {
                }
            }
            @*/
        }
        /*@ let ghost all_declared = *self; @*/
        /*@ let ghost names_said = names@; @*/
        /*@ proof { sort_ids_are_ordered(); } @*/
        let held = self.constructors.get(&datatype);
        let clashes = match held {
            Some(existing) => !same_list(existing.as_slice(), names.as_slice()),
            None => false,
        };
        if clashes {
            return Err(TermError::DeclaredTwice);
        }
        if held.is_none() {
            self.constructors.insert(datatype, names);
        }
        /*@
        proof {
            assert(self.constructors@.remove(datatype) =~= all_declared.constructors@.remove(datatype));
            self.closing_a_datatype(old(self), &all_declared, datatype, names_said, constructors@);
            self.well_as_a_datatype_closes(old(self));
            assert forall|other: NameId| #[trigger] self.names_a_function(other) implies old(self).names_a_function(other) by {
                assert(all_declared.names_a_function(other));
            }
        }
        @*/
        Ok(())
    }

    /// Refuses a datatype that says one name twice, or that has no finite value. A declaration equal to
    /// one already held comes through here too, so what a lemma's question declares is held to this.
    fn refuse_bad_shape(&self, datatype: SortId, constructors: &[ConstructorDeclaration]) -> Result<(), TermError> /*@ named shape @*/
    /*@
        requires
            self.reads_well(),
            declarations_are_lawful(),
        ensures
            shape is Ok ==> {
                &&& says_each_name_once(constructors@)
                &&& exists|one: int| 0 <= one < constructors@.len() && self.has_values_without(datatype, #[trigger] constructors@[one])
            },
            shape matches Err(why) ==> why is BadDatatype || why is NotInThisArena,
    @*/ {
        let mut names: BTreeSet<&str> = BTreeSet::new();
        /*@ let ghost mut said: Set<Name> = Set::empty(); @*/
        let mut has_a_value = false;
        for constructor in /*@ one: @*/ constructors.iter()
        /*@
            invariant
                self.reads_well(),
                declarations_are_lawful(),
                forall|text: &str| #[trigger] said.contains(text@) ==> names@.contains(text),
                said_before(said, constructors@, one.index@ as int, -1),
                says_once_before(constructors@, one.index@ as int, -1),
                has_a_value ==> exists|one_of: int| 0 <= one_of < one.index@ && self.has_values_without(datatype, #[trigger] constructors@[one_of]),
        @*/
        {
            /*@ let ghost at = one.index@ as int; @*/
            let constructor_name: &str = constructor.name.as_str();
            if !names.insert(constructor_name) {
                return Err(TermError::BadDatatype);
            }
            /*@
            proof {
                a_new_name_is_said_once(said, constructors@, at, -1);
                said = said.insert(constructor_name@);
            }
            @*/
            let mut fields_have_values = true;
            for field in /*@ each: @*/ constructor.fields.iter()
            /*@
                invariant
                    self.reads_well(),
                    declarations_are_lawful(),
                    0 <= at < constructors@.len(),
                    *constructor == constructors@[at],
                    forall|text: &str| #[trigger] said.contains(text@) ==> names@.contains(text),
                    said_before(said, constructors@, at, each.index@ as int),
                    says_once_before(constructors@, at, each.index@ as int),
                    fields_have_values ==> forall|place: int| 0 <= place < each.index@
                        ==> self.has_a_value_without_it(datatype, #[trigger] constructor.fields@[place].sort),
                    has_a_value ==> exists|one_of: int| 0 <= one_of < at && self.has_values_without(datatype, #[trigger] constructors@[one_of]),
            @*/
            {
                /*@ let ghost place = each.index@ as int; @*/
                let selector: &str = field.selector.as_str();
                if !names.insert(selector) {
                    return Err(TermError::BadDatatype);
                }
                /*@
                proof {
                    a_new_name_is_said_once(said, constructors@, at, place);
                    said = said.insert(selector@);
                }
                @*/
                if !self.has_a_value_without(datatype, field.sort)? {
                    fields_have_values = false;
                }
            }
            /*@ proof { past_a_constructor(said, constructors@, at); } @*/
            if fields_have_values {
                has_a_value = true;
            }
        }
        if has_a_value {
            Ok(())
        } else {
            Err(TermError::BadDatatype)
        }
    }

    /// Whether a sort has a value that doesn't first need one of this datatype. Every datatype already
    /// declared has a finite value, and a map has a value if its elements do.
    fn has_a_value_without(&self, datatype: SortId, sort: SortId) -> Result<bool, TermError> /*@ named has @*/
    /*@
        requires
            self.reads_well(),
            declarations_are_lawful(),
        ensures
            match has {
                Ok(has) => has == self.has_a_value_without_it(datatype, sort),
                Err(why) => !self.has_a_value_without_it(datatype, sort) && why is NotInThisArena,
            },
    @*/ {
        let mut at = sort;
        loop
        /*@
            invariant
                self.reads_well(),
                declarations_are_lawful(),
                self.has_a_value_without_it(datatype, sort) == self.has_a_value_without_it(datatype, at),
            decreases at.0,
        @*/
        {
            match self.sort_node(at)? {
                SortNode::Array { element, .. } => {
                    /*@ proof { assert(self.node_fits(self.sorts@[at.0 as int], at.0 as int)); } @*/
                    at = *element;
                }
                SortNode::Datatype(_) => {
                    /*@ proof { sort_ids_are_ordered(); } @*/
                    return Ok(at != datatype && self.constructors.contains_key(&at));
                }
                SortNode::Bool | SortNode::Int | SortNode::Declared(_) => return Ok(true),
            }
        }
    }

    /// The sort of a map, if its keys can hold no map, however deep. A datatype still being declared
    /// counts as holding one: it names this map among its own fields.
    pub fn array_sort(&mut self, index: SortId, element: SortId) -> Result<SortId, TermError> /*@ named sort @*/
    /*@
        requires
            old(self).well(),
            old(self).reads_well(),
            declarations_are_lawful(),
        ensures
            final(self).well(),
            final(self).reads_well(),
            final(self).read_more_of(old(self)),
            sort matches Ok(sort) ==> {
                &&& final(self).holds_sort(sort)
                &&& old(self).holds_sort(index)
                &&& old(self).holds_sort(element)
                &&& final(self).ty_of(sort) == Ty::Map(Box::new(old(self).ty_of(index)), Box::new(old(self).ty_of(element)))
            },
            sort matches Err(why) ==> why is KeyHoldsAMap || why is NotInThisArena,
    @*/ {
        /*@ proof { old(self).read_nothing_more(); sort_ids_are_ordered(); name_ids_are_ordered(); } @*/
        let mut seen: Vec<bool> = Vec::new();
        while seen.len() < self.sorts.len()
        /*@
            invariant
                seen@.len() <= self.sorts@.len(),
                forall|at: int| 0 <= at < seen@.len() ==> !#[trigger] seen@[at],
                *self == *old(self),
            decreases self.sorts@.len() - seen@.len(),
        @*/
        {
            seen.push(false);
        }
        self.sort_node(index)?;
        let mut waiting: Vec<SortId> = alloc::vec![index];
        /*@
        proof {
            assert(waiting@[0] == index);
            assert(waiting@.contains(index));
            assert(seen_or_waiting(seen@, waiting@, index));
            assert(self.closed_under_but(seen@, waiting@, -1));
        }
        @*/
        while !waiting.is_empty()
        /*@
            invariant
                seen@.len() == self.sorts@.len(),
                self.well(),
                self.reads_well(),
                declarations_are_lawful(),
                self.holds_sort(index),
                seen_or_waiting(seen@, waiting@, index),
                self.closed_under_but(seen@, waiting@, -1),
                *self == *old(self),
                vstd::laws_cmp::obeys_cmp::<SortId>(),
                vstd::laws_cmp::obeys_cmp::<NameId>(),
            decreases left_to_see(seen@), waiting@.len(),
        @*/
        {
            /*@ let ghost before_pop = waiting@; @*/
            /*@ let ghost seen_before = seen@; @*/
            let Some(sort) = waiting.pop() else {
                continue;
            };
            /*@ proof { assert(waiting@ =~= before_pop.drop_last()); } @*/
            let node = self.sort_node(sort)?;
            if matches!(seen.get(sort.0), Some(true)) {
                /*@
                proof {
                    a_pop_keeps_what_waits(seen@, before_pop, sort);
                    self.closed_moves_on(seen@, before_pop, seen@, waiting@, -1, -1);
                }
                @*/
                continue;
            }
            if let Some(slot) = seen.get_mut(sort.0) {
                *slot = true;
            }
            /*@
            proof {
                seeing_one_leaves_one_less(seen_before, sort.0 as int);
                assert(seen@ == seen_before.update(sort.0 as int, true));
                seeing_and_a_pop_keep_what_waits(seen_before, before_pop, sort);
                self.closed_moves_on(seen_before, before_pop, seen@, waiting@, -1, sort.0 as int);
                assert(seen_or_waiting(seen@, waiting@, index));
            }
            @*/
            match node {
                SortNode::Array { .. } => return Err(TermError::KeyHoldsAMap),
                SortNode::Datatype(_) => {
                    let held = self.constructors.get(&sort).ok_or(TermError::KeyHoldsAMap)?;
                    /*@ proof { assert(self.is_closed(sort)); } @*/
                    for name in /*@ one: @*/ held.iter()
                    /*@
                        invariant
                            self.constructors@.contains_key(sort),
                            held@ == self.constructors@[sort]@,
                            seen@.len() == self.sorts@.len(),
                            self.reads_well(),
                            declarations_are_lawful(),
                            self.holds_sort(index),
                            *self == *old(self),
                            vstd::laws_cmp::obeys_cmp::<NameId>(),
                            self.is_closed(sort),
                            seen_or_waiting(seen@, waiting@, index),
                            self.closed_under_but(seen@, waiting@, sort.0 as int),
                            forall|at: int| 0 <= at < one.index@ ==> self.fields_are_seen_or_waiting(seen@, waiting@, #[trigger] held@[at]),
                    @*/
                    {
                        /*@ let ghost before_fields = waiting@; @*/
                        /*@ proof { assert(self.is_constructor_of(held@[one.index@ as int], sort)); } @*/
                        if let Some(Symbol::Constructor { fields, .. }) = self.symbols.get(name) {
                            for field in /*@ each: @*/ fields.iter()
                            /*@
                                invariant
                                    forall|element: SortId| before_fields.contains(element) ==> #[trigger] waiting@.contains(element),
                                    forall|at: int| 0 <= at < each.index@ ==> waiting@.contains(#[trigger] fields@[at]),
                            @*/
                            {
                                /*@ let ghost before_push = waiting@; @*/
                                waiting.push(*field);
                                /*@
                                proof {
                                    assert forall|element: SortId| before_push.contains(element) implies #[trigger] waiting@.contains(element) by {
                                        a_push_keeps(before_push, *field, element);
                                    }
                                    assert(waiting@[before_push.len() as int] == *field);
                                }
                                @*/
                            }
                            /*@
                            proof {
                                self.more_waiting_keeps_what_was_closed(seen@, before_fields, waiting@, held@, one.index@ as int, sort, index);
                                assert forall|field: int| 0 <= field < fields@.len() implies seen_or_waiting(seen@, waiting@, #[trigger] fields@[field]) by {
                                    assert(waiting@.contains(fields@[field]));
                                }
                                assert(self.fields_are_seen_or_waiting(seen@, waiting@, held@[one.index@ as int]));
                            }
                            @*/
                        }
                    }
                    /*@
                    proof {
                        assert(self.place_is_closed_under(seen@, waiting@, sort.0 as int));
                        self.closed_with_its_place(seen@, waiting@, sort.0 as int);
                    }
                    @*/
                }
                SortNode::Bool | SortNode::Int | SortNode::Declared(_) => {
                    /*@
                    proof {
                        assert(self.place_is_closed_under(seen@, waiting@, sort.0 as int));
                        self.closed_with_its_place(seen@, waiting@, sort.0 as int);
                    }
                    @*/
                }
            }
        }
        self.sort_node(element)?;
        /*@
        proof {
            assert(waiting@ =~= Seq::<SortId>::empty());
            self.keys_from_what_was_seen(seen@, index);
        }
        @*/
        /*@ let ghost walked = *self; @*/
        let made = self.sort(SortNode::Array { index, element });
        /*@
        proof {
            self.a_map_adds_only_terms(&walked);
            self.adds_only_terms_on(&walked, old(self));
            self.well_as_it_declares_more(old(self));
            self.ty_stays(old(self), index);
            self.ty_stays(old(self), element);
            self.a_map_is_a_map(made);
        }
        @*/
        Ok(made)
    }

    /// The sort of a datatype, before its constructors are declared.
    pub fn datatype_sort(&mut self, name: &str) -> Result<SortId, TermError> /*@ named sort @*/
    /*@
        requires
            old(self).ready(),
            declarations_are_lawful(),
        ensures
            final(self).extends(old(self)),
            final(self).keeps_terms_of(old(self)),
            final(self).same_constructors_and_symbols(old(self)),
            match sort {
                Ok(sort) => {
                    &&& final(self).ready_but(sort)
                    &&& final(self).is_datatype(sort)
                    &&& final(self).is_named(sort, name@)
                    &&& final(self).may_close(sort)
                    &&& final(self).declares_only(old(self), Seq::empty(), Seq::empty(), seq![name@])
                },
                Err(why) => final(self).ready() && why is DeclaredTwice,
            },
    @*/ {
        let id = self.name(name);
        if self.sort_ids.contains_key(&SortNode::Declared(id)) {
            /*@ proof { self.ready_after_names(old(self)); } @*/
            return Err(TermError::DeclaredTwice);
        }
        /*@ let ghost named = *self; @*/
        let sort = self.sort(SortNode::Datatype(id));
        /*@
        proof {
            self.extends_on(&named, old(self));
            self.a_datatype_sort_may_close(old(self), &named, sort);
            self.well_as_it_declares_more(old(self));
            self.only_this_sort_is_new(old(self), &named, sort, SortNode::Datatype(id));
            assert forall|at: int| old(self).sorts@.len() <= at < self.sorts@.len()
                implies self.new_sort_is_named(#[trigger] self.sorts@[at], Seq::empty(), seq![name@]) by {
                assert(self.sorts@[at] == SortNode::Datatype(id));
                assert(seq![name@][0] == name@);
            }
        }
        @*/
        Ok(sort)
    }

    /// A variable. One name and sort is one variable, wherever it is written.
    pub fn var(&mut self, name: &str, sort: SortId) -> TermId /*@ named id @*/
    /*@
        requires
            old(self).well(),
            old(self).reads_well(),
            declarations_are_lawful(),
            declared(old(self).sig(), sort),
        ensures
            final(self).well(),
            final(self).reads_well(),
            final(self).read_more_of(old(self)),
            final(self).holds(id),
            final(self).tm(id) is Var,
            final(self).tm(id)->Var_0.sort == sort,
            final(self).holds_name(final(self).tm(id)->Var_0.name),
            final(self).text_of(final(self).tm(id)->Var_0.name) == name@,
    @*/ {
        let name = self.name(name);
        /*@ let ghost named = *self; @*/
        /*@ proof { self.a_name_adds_only_terms(old(self)); } @*/
        let node = Node::Var { name, sort };
        let print = printed(&node);
        if let Some(at) = self.ids.find(print, &node, self.entries.as_slice()) {
            /*@
            proof {
                assert(self.entries@[at as int].node == node);
                assert(entry_right(self.trees@, self.sig(), self.entries@[at as int], at as int));
            }
            @*/
            return TermId(at);
        }
        /*@ let ghost before = self.trees@; let ghost n = before.len() as int; let ghost tree = lifted(before, node); let ghost sig = self.sig(); @*/
        /*@ let ghost entries_before = self.entries@; let ghost made = node; @*/
        let id = TermId(self.entries.len());
        self.entries.push(Entry {
            node,
            sort,
            free: alloc::vec![id],
            nodes: 1,
        });
        /*@ proof { assert(self.entries@.drop_last() =~= entries_before); } @*/
        self.ids.add(print /*@ , Ghost(self.entries@) @*/);
        /*@
        proof {
            let node = made;
            self.trees = Ghost(before.push(tree));
            let trees = self.trees@;
            assert forall|i: int| 0 <= i < before.len() implies trees[i] == before[i] by {}
            assert(trees[n] == tree);
            assert(tree == Tm::Var(V { name, sort }));
            assert(sort_of(sig, tree) == Some(sort));
            lemma_lifted_grows(before, trees, node, n);
            let free = seq![id];
            assert(self.entries@[n as int].free@ =~= free);
            assert forall|x: V| #[trigger] has_free(x, tree) == names_var(trees, free, x) by {
                assert(free_vars(tree) == seq![V { name, sort }]);
                if x == (V { name, sort }) {
                    assert(free_vars(tree)[0] == x);
                    assert(trees[free[0].at()] == Tm::Var(x));
                }
                if names_var(trees, free, x) {
                    let k = choose|k: int| 0 <= k < free.len() && trees[#[trigger] free[k].at()] == Tm::Var(x);
                    assert(k == 0);
                }
            }
            assert forall|at: int| 0 <= at < self.entries@.len()
                implies entry_right(trees, sig, #[trigger] self.entries@[at], at) by {
                if at < n {
                    assert(self.entries@[at] == entries_before[at]);
                    assert(entry_right(before, sig, entries_before[at], at));
                    lemma_lifted_grows(before, trees, entries_before[at].node, at);
                    lemma_frees_grow(before, trees, entries_before[at].free@, before[at], at + 1);
                }
            }
            assert forall|i: int, j: int| 0 <= i < trees.len() && 0 <= j < trees.len() && #[trigger] trees[i] == #[trigger] trees[j]
                implies i == j by {
                if i < n && j == n || i == n && j < n {
                    let k = if i < n { i } else { j };
                    assert(trees[k] == before[k]);
                    assert(entry_right(before, sig, entries_before[k], k));
                    assert(lifted(before, entries_before[k].node) == tree);
                    lemma_lifted_below(entries_before[k].node, k, n);
                    lemma_lifted_tells_nodes_apart(before, entries_before[k].node, node);
                    assert(entries_before[k].node == node) by {
                        lemma_same_is_equal(entries_before[k].node, node);
                    }
                    assert(false);
                }
            }
            assert(self.sig() == sig);
            self.same_declarations_keep_it(&named);
        }
        @*/
        id
    }
}

/*@ } @*/

impl Default for Terms {
    fn default() -> Self {
        Self::new()
    }
}

/*@ verus! { @*/

impl Terms {
    /// An arena that holds Bool, Int, `true` and `false`, under the ids the constants above give them.
    pub fn new() -> Self /*@ named fresh @*/
    /*@
        requires
            keys_are_lawful(),
            declarations_are_lawful(),
        ensures
            fresh.well(),
            fresh.ready(),
    @*/ {
        Self::starting(WalkLimits {
            recursion: RECURSION,
            nodes: TERM_NODES,
            monomials: POLYNOMIAL_TERMS,
        })
    }

    /// The text of a name.
    pub fn name_text(&self, name: NameId) -> Option<&str> /*@ named text @*/
    /*@
        ensures
            match text {
                Some(said) => self.holds_name(name) && said@ == self.text_of(name),
                None => !self.holds_name(name),
            },
    @*/ {
        match self.names.as_slice().get(name.0) {
            Some(held) => Some(held.as_str()),
            None => None,
        }
    }
}

/*@ } @*/
