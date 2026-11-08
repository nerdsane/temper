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

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use temper_ir::errors::LimitReached;
use temper_ir::limits::{Count, DepthLeft, TERM_NODES};

/*@ verus! { @*/

/// One term in its arena.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct TermId(usize);

/// The term `false`, as a proof can read it. Only this file can make a term.
const FALSE_TERM: TermId = TermId(1);

impl TermId {
    /*@
    /// Is this the term `false`?
    pub closed spec fn means_false(self) -> bool {
        self == FALSE_TERM
    }
    @*/

    /// Is this the term `false`? Terms share an arena, so a term is `false` exactly when its id is.
    pub fn is_false(self) -> bool /*@ named is_false @*/
    /*@ ensures is_false == self.means_false(), @*/ {
        self.0 == FALSE_TERM.0
    }
}

/*@ } @*/

/// The term `false`.
pub const FALSE: TermId = FALSE_TERM;

/// One sort in its arena.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct SortId(usize);

/// One name a question or a proof used.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct NameId(usize);

/// The sort of a truth value.
pub const BOOL: SortId = SortId(0);
/// The sort of an unbounded integer.
pub const INT: SortId = SortId(1);
/// The term `true`.
pub const TRUE: TermId = TermId(0);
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

impl Op {
    /// The operator a word of the language's text names. `-` names `Sub` here, and a reader that finds
    /// it with one argument means `Neg`.
    pub fn named(word: &str) -> Option<Op> {
        Some(match word {
            "not" => Op::Not,
            "and" => Op::And,
            "or" => Op::Or,
            "=>" => Op::Implies,
            "xor" => Op::Xor,
            "=" => Op::Eq,
            "distinct" => Op::Distinct,
            "ite" => Op::Ite,
            "+" => Op::Add,
            "-" => Op::Sub,
            "*" => Op::Mul,
            "<" => Op::Lt,
            "<=" => Op::Le,
            ">" => Op::Gt,
            ">=" => Op::Ge,
            "select" => Op::Select,
            "store" => Op::Store,
            _ => return None,
        })
    }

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

/// `forall` or `exists`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Quantifier {
    Forall,
    Exists,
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
}

impl Default for Terms {
    fn default() -> Self {
        Self::new()
    }
}

impl Terms {
    /// An arena that holds Bool, Int, `true` and `false`, under the ids the constants above give them.
    pub fn new() -> Self {
        let mut terms = Terms {
            entries: Vec::new(),
            ids: BTreeMap::new(),
            sorts: Vec::new(),
            sort_ids: BTreeMap::new(),
            names: Vec::new(),
            name_ids: BTreeMap::new(),
            symbols: BTreeMap::new(),
            constructors: BTreeMap::new(),
        };
        terms.sort(SortNode::Bool);
        terms.sort(SortNode::Int);
        terms.intern(Node::Bool(true), BOOL, Vec::new(), 1);
        terms.intern(Node::Bool(false), BOOL, Vec::new(), 1);
        terms
    }

    // ---- names and sorts ----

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

    /// What a sort is.
    pub fn sort_node(&self, sort: SortId) -> Result<&SortNode, TermError> {
        self.sorts.get(sort.0).ok_or(TermError::NotInThisArena)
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

    /// What a declared name is.
    pub fn symbol(&self, name: NameId) -> Option<&Symbol> {
        self.symbols.get(&name)
    }

    /// The constructors of a datatype, in their declared order.
    pub fn constructors_of(&self, datatype: SortId) -> Option<&[NameId]> {
        self.constructors.get(&datatype).map(Vec::as_slice)
    }

    // ---- reading a term ----

    /// What a term is.
    pub fn node(&self, term: TermId) -> Result<&Node, TermError> {
        self.entry(term).map(|entry| &entry.node)
    }

    /// A term's sort.
    pub fn sort_of(&self, term: TermId) -> Result<SortId, TermError> {
        self.entry(term).map(|entry| entry.sort)
    }

    /// A term's free variables, sorted.
    pub fn free_vars(&self, term: TermId) -> Result<&[TermId], TermError> {
        self.entry(term).map(|entry| entry.free.as_slice())
    }

    /// Whether this variable is free in this term.
    pub fn is_free_in(&self, var: TermId, term: TermId) -> Result<bool, TermError> {
        Ok(self.free_vars(term)?.binary_search(&var).is_ok())
    }

    fn entry(&self, term: TermId) -> Result<&Entry, TermError> {
        self.entries.get(term.0).ok_or(TermError::NotInThisArena)
    }

    /// The arguments of `term` if it is this operator.
    pub fn op_args(&self, term: TermId, op: Op) -> Result<Option<&[TermId]>, TermError> {
        if let Node::Op { op: found, args } = self.node(term)?
            && *found == op
        {
            return Ok(Some(args.as_slice()));
        }
        Ok(None)
    }

    /// The two sides of `term` if it is an equality.
    pub fn eq_sides(&self, term: TermId) -> Result<Option<(TermId, TermId)>, TermError> {
        Ok(match self.op_args(term, Op::Eq)? {
            Some([left, right]) => Some((*left, *right)),
            _ => None,
        })
    }

    /// The term under a `not`, if `term` is one.
    pub fn negated(&self, term: TermId) -> Result<Option<TermId>, TermError> {
        Ok(match self.op_args(term, Op::Not)? {
            Some([under]) => Some(*under),
            _ => None,
        })
    }

    // ---- building a term ----

    fn intern(&mut self, node: Node, sort: SortId, free: Vec<TermId>, nodes: u64) -> TermId {
        if let Some(id) = self.ids.get(&node) {
            return *id;
        }
        let id = TermId(self.entries.len());
        self.entries.push(Entry {
            node: node.clone(),
            sort,
            free,
            nodes,
        });
        self.ids.insert(node, id);
        id
    }

    /// The nodes of a term over these parts, written out in full, if a term that size may exist.
    fn nodes_over(&self, parts: &[TermId]) -> Result<u64, TermError> {
        let mut nodes: u64 = 1;
        for part in parts {
            nodes = nodes.saturating_add(self.entry(*part)?.nodes);
        }
        TERM_NODES.within(Count(nodes))?;
        Ok(nodes)
    }

    /// The free variables of terms taken together, sorted.
    fn free_of(&self, terms: &[TermId]) -> Result<Vec<TermId>, TermError> {
        let mut free = BTreeSet::new();
        for term in terms {
            free.extend(self.free_vars(*term)?.iter().copied());
        }
        Ok(free.into_iter().collect())
    }

    /// `true` or `false`.
    pub fn truth(&self, value: bool) -> TermId {
        if value { TRUE } else { FALSE }
    }

    /// An integer literal.
    pub fn int(&mut self, value: i128) -> TermId {
        self.intern(Node::Int(value), INT, Vec::new(), 1)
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

    /// An operator applied to its arguments, if their sorts fit it.
    pub fn op(&mut self, op: Op, args: Vec<TermId>) -> Result<TermId, TermError> {
        let sort = self.op_sort(op, &args)?;
        let free = self.free_of(&args)?;
        let nodes = self.nodes_over(&args)?;
        Ok(self.intern(Node::Op { op, args }, sort, free, nodes))
    }

    fn op_sort(&self, op: Op, args: &[TermId]) -> Result<SortId, TermError> {
        let all = |sort: SortId| -> Result<bool, TermError> {
            for arg in args {
                if self.sort_of(*arg)? != sort {
                    return Ok(false);
                }
            }
            Ok(true)
        };
        let fits = |ok: bool, sort: SortId| if ok { Ok(sort) } else { Err(TermError::IllSorted) };
        match (op, args) {
            (Op::Not, [_]) | (Op::Implies | Op::Xor, [_, _]) => fits(all(BOOL)?, BOOL),
            (Op::And | Op::Or, [_, ..]) => fits(all(BOOL)?, BOOL),
            (Op::Eq, [left, right]) => fits(self.sort_of(*left)? == self.sort_of(*right)?, BOOL),
            (Op::Distinct, [first, _, ..]) => fits(all(self.sort_of(*first)?)?, BOOL),
            (Op::Ite, [condition, then, otherwise]) => {
                let sort = self.sort_of(*then)?;
                let ok = self.sort_of(*condition)? == BOOL && self.sort_of(*otherwise)? == sort;
                fits(ok, sort)
            }
            (Op::Add | Op::Mul, [_, ..]) | (Op::Neg, [_]) | (Op::Sub, [_, _]) => fits(all(INT)?, INT),
            (Op::Lt | Op::Le | Op::Gt | Op::Ge, [_, _]) => fits(all(INT)?, BOOL),
            (Op::Select, [array, index]) => {
                let SortNode::Array {
                    index: index_sort,
                    element,
                } = self.sort_node(self.sort_of(*array)?)?
                else {
                    return Err(TermError::IllSorted);
                };
                fits(self.sort_of(*index)? == *index_sort, *element)
            }
            (Op::Store, [array, index, value]) => {
                let sort = self.sort_of(*array)?;
                let SortNode::Array {
                    index: index_sort,
                    element,
                } = self.sort_node(sort)?
                else {
                    return Err(TermError::IllSorted);
                };
                let ok = self.sort_of(*index)? == *index_sort && self.sort_of(*value)? == *element;
                fits(ok, sort)
            }
            _ => Err(TermError::IllSorted),
        }
    }

    /// `not`, a common enough case to save a call's vector.
    pub fn not(&mut self, term: TermId) -> Result<TermId, TermError> {
        self.op(Op::Not, alloc::vec![term])
    }

    /// `=`, likewise.
    pub fn equals(&mut self, left: TermId, right: TermId) -> Result<TermId, TermError> {
        self.op(Op::Eq, alloc::vec![left, right])
    }

    /// A declared name applied to its arguments, if their sorts fit it.
    pub fn call(&mut self, symbol: NameId, args: Vec<TermId>) -> Result<TermId, TermError> {
        let sort = match self.symbol(symbol).ok_or(TermError::UnknownName)? {
            Symbol::Function { params, result } => {
                self.params_fit(params, &args)?;
                *result
            }
            Symbol::Constructor { datatype, fields, .. } => {
                self.params_fit(fields, &args)?;
                *datatype
            }
            Symbol::Selector { datatype, field, .. } => {
                self.params_fit(core::slice::from_ref(datatype), &args)?;
                *field
            }
        };
        let free = self.free_of(&args)?;
        let nodes = self.nodes_over(&args)?;
        Ok(self.intern(Node::Call { symbol, args }, sort, free, nodes))
    }

    fn params_fit(&self, params: &[SortId], args: &[TermId]) -> Result<(), TermError> {
        if params.len() != args.len() {
            return Err(TermError::IllSorted);
        }
        for (param, arg) in params.iter().zip(args) {
            if self.sort_of(*arg)? != *param {
                return Err(TermError::IllSorted);
            }
        }
        Ok(())
    }

    /// Whether a datatype value was built by this constructor.
    pub fn is_built_by(&mut self, constructor: NameId, of: TermId) -> Result<TermId, TermError> {
        match self.symbol(constructor) {
            Some(Symbol::Constructor { datatype, .. }) if *datatype == self.sort_of(of)? => {}
            _ => return Err(TermError::IllSorted),
        }
        let free = self.free_vars(of)?.to_vec();
        let nodes = self.nodes_over(&[of])?;
        Ok(self.intern(Node::Is { constructor, of }, BOOL, free, nodes))
    }

    /// A quantified formula over distinct variables.
    pub fn quantified(&mut self, quantifier: Quantifier, vars: Vec<TermId>, body: TermId) -> Result<TermId, TermError> {
        if vars.is_empty() || self.sort_of(body)? != BOOL {
            return Err(TermError::BadBinder);
        }
        let mut distinct = BTreeSet::new();
        for var in &vars {
            if !matches!(self.node(*var)?, Node::Var { .. }) || !distinct.insert(*var) {
                return Err(TermError::BadBinder);
            }
        }
        let free: Vec<TermId> = self
            .free_vars(body)?
            .iter()
            .copied()
            .filter(|free| !distinct.contains(free))
            .collect();
        let bound = u64::try_from(vars.len()).unwrap_or(u64::MAX);
        let nodes = self.nodes_over(&[body])?.saturating_add(bound);
        let node = Node::Quantified { quantifier, vars, body };
        Ok(self.intern(node, BOOL, free, nodes))
    }

    /// A name for a term, standing for its value.
    pub fn purified(&mut self, of: TermId) -> Result<TermId, TermError> {
        let sort = self.sort_of(of)?;
        let free = self.free_vars(of)?.to_vec();
        let nodes = self.nodes_over(&[of])?;
        Ok(self.intern(Node::Purified { of }, sort, free, nodes))
    }

    /// The `index`th witness of a closed `forall` being false.
    pub fn witness(&mut self, of: TermId, index: usize) -> Result<TermId, TermError> {
        if !self.free_vars(of)?.is_empty() {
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
        let var = vars.get(index).ok_or(TermError::BadBinder)?;
        let sort = self.sort_of(*var)?;
        // A witness stands for one value, and no walk goes on into what it witnesses.
        Ok(self.intern(Node::Witness { of, index }, sort, Vec::new(), 1))
    }

    // ---- rebuilding a term ----

    /// `term` with each free occurrence of a variable in `map` replaced by what `map` gives it. Under a
    /// binder, a variable it binds is not free and stays. A replacement that would put one of its free
    /// variables under a binder of that variable is refused, not renamed around: a proof step's meaning
    /// is what it says, and no solver's proof has needed this.
    pub fn substitute(
        &mut self,
        term: TermId,
        map: &BTreeMap<TermId, TermId>,
        depth: DepthLeft,
    ) -> Result<TermId, TermError> {
        let mut seen = BTreeMap::new();
        self.substitute_in(term, map, &mut seen, depth)
    }

    fn substitute_in(
        &mut self,
        term: TermId,
        map: &BTreeMap<TermId, TermId>,
        seen: &mut BTreeMap<TermId, TermId>,
        depth: DepthLeft,
    ) -> Result<TermId, TermError> {
        if let Some(done) = seen.get(&term) {
            return Ok(*done);
        }
        // A term with none of these variables free comes back as it is.
        let free = self.free_vars(term)?;
        if !free.iter().any(|var| map.contains_key(var)) {
            return Ok(term);
        }
        let below = depth.deeper()?;
        let node = self.node(term)?.clone();
        let rebuilt = match node {
            Node::Bool(_) | Node::Int(_) => term,
            Node::Var { .. } => map.get(&term).copied().unwrap_or(term),
            Node::Op { op, args } => {
                let mut changed = Vec::new();
                for arg in args {
                    changed.push(self.substitute_in(arg, map, seen, below.child())?);
                }
                self.op(op, changed)?
            }
            Node::Call { symbol, args } => {
                let mut changed = Vec::new();
                for arg in args {
                    changed.push(self.substitute_in(arg, map, seen, below.child())?);
                }
                self.call(symbol, changed)?
            }
            Node::Is { constructor, of } => {
                let of = self.substitute_in(of, map, seen, below.child())?;
                self.is_built_by(constructor, of)?
            }
            Node::Quantified { quantifier, vars, body } => {
                let mut inner = map.clone();
                for var in &vars {
                    inner.remove(var);
                }
                for (replaced, replacement) in &inner {
                    if self.is_free_in(*replaced, body)? {
                        for var in &vars {
                            if self.is_free_in(*var, *replacement)? {
                                return Err(TermError::WouldCapture);
                            }
                        }
                    }
                }
                // What is below a binder sees another map, so what it found can't be kept for above.
                let mut inner_seen = BTreeMap::new();
                let body = self.substitute_in(body, &inner, &mut inner_seen, below.child())?;
                self.quantified(quantifier, vars, body)?
            }
            Node::Purified { of } => {
                let of = self.substitute_in(of, map, seen, below.child())?;
                self.purified(of)?
            }
            // A witness is closed, so the check above has already returned it.
            Node::Witness { .. } => term,
        };
        seen.insert(term, rebuilt);
        Ok(rebuilt)
    }
}
