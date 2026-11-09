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
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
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

/*@ } @*/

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
/// what a proof can tell apart. `Node`'s order is rustc's derived one, which reads a list's items, so two
/// lists with the same items are one key. Lists of sorts, terms and names are no more than their items.
pub open spec fn keys_are_lawful() -> bool {
    &&& vstd::std_specs::btree::key_obeys_cmp_spec::<Node>()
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

/// One arena of terms, with the declarations they are built from.
pub struct Terms {
    entries: Vec<Entry>,
    ids: BTreeMap<Node, TermId>,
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

/// What a walk over terms may go to. An arena holds them so that what a proof reads can name them.
#[derive(Clone, Copy, Debug)]
struct WalkLimits {
    recursion: Limit<Levels>,
    nodes: Limit<Count>,
    monomials: Limit<Count>,
}

/*@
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
        &&& forall|at: int| 0 <= at < self.entries@.len()
            ==> self.ids@.contains_key(#[trigger] self.entries@[at].node)
                && self.ids@[self.entries@[at].node].at() == at
        &&& forall|node: Node| #[trigger] self.ids@.contains_key(node)
            ==> 0 <= self.ids@[node].at() < self.entries@.len() && self.entries@[self.ids@[node].at()].node == node
    }

    /// Everything this arena held, the one after it holds as it was, under the same declarations.
    pub open spec fn keeps(&self, after: &Terms) -> bool {
        &&& after.sig() == self.sig()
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

impl Terms {
    /// An arena that holds Bool, Int, `true` and `false`, under the ids the constants above give them.
    fn starting(limits: WalkLimits) -> Self /*@ named fresh @*/
    /*@
        requires
            keys_are_lawful(),
        ensures
            fresh.well(),
    @*/ {
        let mut entries = Vec::new();
        let mut sorts = Vec::new();
        let mut ids = BTreeMap::new();
        let mut sort_ids = BTreeMap::new();
        entries.push(Entry {
            node: Node::Bool(true),
            sort: BOOL,
            free: Vec::new(),
            nodes: 1,
        });
        entries.push(Entry {
            node: Node::Bool(false),
            sort: BOOL,
            free: Vec::new(),
            nodes: 1,
        });
        ids.insert(Node::Bool(true), TRUE);
        ids.insert(Node::Bool(false), FALSE);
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
            assert forall|at: int| 0 <= at < fresh.entries@.len()
                implies fresh.ids@.contains_key(#[trigger] fresh.entries@[at].node)
                    && fresh.ids@[fresh.entries@[at].node].at() == at by {
                assert(at == 0 || at == 1);
            }
            assert forall|node: Node| #[trigger] fresh.ids@.contains_key(node)
                implies 0 <= fresh.ids@[node].at() < fresh.entries@.len()
                    && fresh.entries@[fresh.ids@[node].at()].node == node by {
                assert(node == Node::Bool(true) || node == Node::Bool(false));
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
        if let Some(found) = self.ids.get(&node) {
            /*@
            proof {
                let at = found.at();
                assert(self.entries@[at].node == node);
                assert(entry_right(self.trees@, self.sig(), self.entries@[at], at));
            }
            @*/
            return *found;
        }
        /*@ let ghost before = self.trees@; let ghost n = before.len() as int; let ghost tree = lifted(before, node); let ghost sig = self.sig(); @*/
        /*@ let ghost entries_before = self.entries@; let ghost ids_before = self.ids@; @*/
        let id = TermId(self.entries.len());
        let copy = node.copied();
        self.entries.push(Entry {
            node: copy,
            sort,
            free,
            nodes,
        });
        self.ids.insert(node, id);
        /*@
        proof {
            self.trees = Ghost(before.push(tree));
            let trees = self.trees@;
            assert forall|i: int| 0 <= i < before.len() implies trees[i] == before[i] by {}
            assert(trees[n] == tree);
            assert(copy == node) by {
                match copy {
                    Node::Op { args: a, .. } | Node::Call { args: a, .. } => {
                        match node {
                            Node::Op { args: b, .. } | Node::Call { args: b, .. } => { assert(same_ids(a, b)); }
                            _ => {}
                        }
                    }
                    Node::Quantified { vars: a, .. } => {
                        match node {
                            Node::Quantified { vars: b, .. } => { assert(same_ids(a, b)); }
                            _ => {}
                        }
                    }
                    _ => {}
                }
            }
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
                    assert(ids_before.contains_key(entries_before[k].node));
                    assert(false);
                }
            }
            assert forall|at: int| 0 <= at < self.entries@.len()
                implies self.ids@.contains_key(#[trigger] self.entries@[at].node)
                    && self.ids@[self.entries@[at].node].at() == at by {
                if at < n {
                    assert(self.entries@[at] == entries_before[at]);
                    assert(ids_before.contains_key(entries_before[at].node));
                    assert(entries_before[at].node != node);
                }
            }
            assert forall|k: Node| #[trigger] self.ids@.contains_key(k)
                implies 0 <= self.ids@[k].at() < self.entries@.len() && self.entries@[self.ids@[k].at()].node == k by {
                if k != node {
                    assert(ids_before.contains_key(k));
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
                return Ok(false);
            }
            at = at.saturating_add(1);
        }
        Ok(true)
    }

    fn op_sort(&self, op: Op, args: &[TermId]) -> Result<SortId, TermError> /*@ named found @*/
    /*@
        requires
            self.well(),
        ensures
            found matches Ok(sort) ==> self.all_held(args@)
                && sort_of(self.sig(), Tm::App(Head::Op(op), self.tms(args@))) == Some(sort),
    @*/ {
        /*@
        let ghost sig = self.sig();
        let ghost ts = self.tms(args@);
        proof { self.lemma_right_arena(); }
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
                    Err(illsorted)
                }
            }
            Op::Ite => {
                let [condition, then, otherwise] = args else {
                    return Err(illsorted);
                };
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
            read matches Ok(node) ==> sort_node_of(self.sig(), sort) == Some(*node),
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
    @*/ {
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
    @*/ {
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
    @*/ {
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

/*@ } @*/

impl Default for Terms {
    fn default() -> Self {
        Self::new()
    }
}

impl Terms {
    /// An arena that holds Bool, Int, `true` and `false`, under the ids the constants above give them.
    pub fn new() -> Self {
        Self::starting(WalkLimits {
            recursion: RECURSION,
            nodes: TERM_NODES,
            monomials: POLYNOMIAL_TERMS,
        })
    }

    /// The id of a name, the same each time it is asked for.
    pub fn name(&mut self, text: &str) -> NameId {
        if let Some(id) = self.name_ids.get(text) {
            return *id;
        }
        let id = NameId(self.names.len());
        self.names.push(text.to_string());
        self.name_ids.insert(text.to_string(), id);
        id
    }

    /// The id of a name, if anything has used it.
    pub fn known_name(&self, text: &str) -> Option<NameId> {
        self.name_ids.get(text).copied()
    }

    /// The text of a name.
    pub fn name_text(&self, name: NameId) -> Option<&str> {
        self.names.get(name.0).map(String::as_str)
    }

    /// The id of a sort, the same each time it is asked for.
    pub fn sort(&mut self, node: SortNode) -> SortId {
        if let Some(id) = self.sort_ids.get(&node) {
            return *id;
        }
        let id = SortId(self.sorts.len());
        self.sorts.push(node.clone());
        self.sort_ids.insert(node, id);
        id
    }

    /// Declares a sort, or finds the one this name already declared. A declared sort and a datatype of
    /// one name are two different sorts, so the second to arrive is refused.
    pub fn declare_sort(&mut self, name: &str) -> Result<SortId, TermError> {
        let name = self.name(name);
        if self.sort_ids.contains_key(&SortNode::Datatype(name)) {
            return Err(TermError::DeclaredTwice);
        }
        Ok(self.sort(SortNode::Declared(name)))
    }

    /// The sort a name declared, whichever kind it is.
    pub fn named_sort(&self, name: &str) -> Result<SortId, TermError> {
        let name = self.known_name(name).ok_or(TermError::UnknownName)?;
        let declared = self.sort_ids.get(&SortNode::Declared(name));
        let datatype = self.sort_ids.get(&SortNode::Datatype(name));
        declared.or(datatype).copied().ok_or(TermError::UnknownName)
    }

    /// Declares a function, or a constant when it takes no parameters. Declaring one name twice the
    /// same way is one declaration, since a lemma's question can declare what this one does.
    pub fn declare_function(&mut self, name: &str, params: Vec<SortId>, result: SortId) -> Result<NameId, TermError> {
        let name = self.name(name);
        let symbol = Symbol::Function { params, result };
        self.declare(name, symbol)?;
        Ok(name)
    }

    fn declare(&mut self, name: NameId, symbol: Symbol) -> Result<(), TermError> {
        if let Some(existing) = self.symbols.get(&name) {
            return if *existing == symbol {
                Ok(())
            } else {
                Err(TermError::DeclaredTwice)
            };
        }
        self.symbols.insert(name, symbol);
        Ok(())
    }

    /// Declares a datatype by its constructors. The caller has made its sort with `datatype_sort`, so
    /// that a constructor's fields can name it.
    pub fn declare_datatype(
        &mut self,
        datatype: SortId,
        constructors: &[ConstructorDeclaration],
    ) -> Result<(), TermError> {
        if constructors.is_empty() {
            return Err(TermError::IllSorted);
        }
        self.refuse_bad_shape(datatype, constructors)?;
        let mut names = Vec::new();
        for constructor in constructors {
            let constructor_name = self.name(&constructor.name);
            let mut fields = Vec::new();
            let mut selectors = Vec::new();
            for field in &constructor.fields {
                let selector = self.name(&field.selector);
                self.declare(
                    selector,
                    Symbol::Selector {
                        datatype,
                        constructor: constructor_name,
                        field: field.sort,
                    },
                )?;
                fields.push(field.sort);
                selectors.push(selector);
            }
            self.declare(
                constructor_name,
                Symbol::Constructor {
                    datatype,
                    fields,
                    selectors,
                },
            )?;
            names.push(constructor_name);
        }
        if let Some(existing) = self.constructors.get(&datatype)
            && *existing != names
        {
            return Err(TermError::DeclaredTwice);
        }
        self.constructors.insert(datatype, names);
        Ok(())
    }

    /// Refuses a datatype that says one name twice, or that has no finite value. A declaration equal to
    /// one already held comes through here too, so what a lemma's question declares is held to this.
    fn refuse_bad_shape(&self, datatype: SortId, constructors: &[ConstructorDeclaration]) -> Result<(), TermError> {
        let mut names = BTreeSet::new();
        let mut has_a_value = false;
        for constructor in constructors {
            if !names.insert(constructor.name.as_str()) {
                return Err(TermError::BadDatatype);
            }
            let mut fields_have_values = true;
            for field in &constructor.fields {
                if !names.insert(field.selector.as_str()) {
                    return Err(TermError::BadDatatype);
                }
                fields_have_values &= self.has_a_value_without(datatype, field.sort)?;
            }
            has_a_value |= fields_have_values;
        }
        if has_a_value {
            Ok(())
        } else {
            Err(TermError::BadDatatype)
        }
    }

    /// Whether a sort has a value that doesn't first need one of this datatype. Every datatype already
    /// declared has a finite value, and a map has a value if its elements do.
    fn has_a_value_without(&self, datatype: SortId, sort: SortId) -> Result<bool, TermError> {
        let mut sort = sort;
        loop {
            match self.sort_node(sort)? {
                SortNode::Array { element, .. } => sort = *element,
                SortNode::Datatype(_) => return Ok(sort != datatype && self.constructors.contains_key(&sort)),
                SortNode::Bool | SortNode::Int | SortNode::Declared(_) => return Ok(true),
            }
        }
    }

    /// The sort of a map, if its keys can hold no map, however deep. A datatype still being declared
    /// counts as holding one: it names this map among its own fields.
    pub fn array_sort(&mut self, index: SortId, element: SortId) -> Result<SortId, TermError> {
        let mut seen = BTreeSet::new();
        let mut waiting = alloc::vec![index];
        while let Some(sort) = waiting.pop() {
            if !seen.insert(sort) {
                continue;
            }
            match self.sort_node(sort)? {
                SortNode::Array { .. } => return Err(TermError::KeyHoldsAMap),
                SortNode::Datatype(_) => {
                    let held = self.constructors.get(&sort).ok_or(TermError::KeyHoldsAMap)?;
                    for name in held {
                        if let Some(Symbol::Constructor { fields, .. }) = self.symbols.get(name) {
                            waiting.extend(fields.iter().copied());
                        }
                    }
                }
                SortNode::Bool | SortNode::Int | SortNode::Declared(_) => {}
            }
        }
        Ok(self.sort(SortNode::Array { index, element }))
    }

    /// The sort of a datatype, before its constructors are declared.
    pub fn datatype_sort(&mut self, name: &str) -> Result<SortId, TermError> {
        let name = self.name(name);
        if self.sort_ids.contains_key(&SortNode::Declared(name)) {
            return Err(TermError::DeclaredTwice);
        }
        Ok(self.sort(SortNode::Datatype(name)))
    }

    /// A variable. One name and sort is one variable, wherever it is written.
    pub fn var(&mut self, name: &str, sort: SortId) -> TermId {
        let name = self.name(name);
        let node = Node::Var { name, sort };
        if let Some(id) = self.ids.get(&node) {
            return *id;
        }
        let id = TermId(self.entries.len());
        self.entries.push(Entry {
            node: node.clone(),
            sort,
            free: alloc::vec![id],
            nodes: 1,
        });
        self.ids.insert(node, id);
        id
    }
}
