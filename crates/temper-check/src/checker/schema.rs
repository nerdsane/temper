//! Applies a schema row of the rule table: matches its premises and arguments against what a step
//! gives, then builds its conclusion through the sorted constructors. What a row says is all it does.

use alloc::collections::BTreeMap;
use alloc::vec::Vec;

use temper_ir::limits::{DepthLeft, RECURSION};
use temper_step::terms::{BOOL, FALSE, INT, Node, Op, SortNode, TRUE, TermId, Terms};

use super::text::{Sexp, read_sexps};
use super::{Arg, Why};

/// What a row's variable may hold.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Bool,
    Int,
    /// Any sort that fits how the row uses it. `Array`, `Index` and `Element` are this too, and say what
    /// the row reads it as, for a reader and for `instances_of_row`.
    Any,
    Array,
    Index,
    Element,
    /// A list of Booleans, given as the operator's own list or its identity.
    List,
}

fn kind_named(word: &str) -> Result<Kind, Why> {
    Ok(match word {
        "Bool" => Kind::Bool,
        "Int" => Kind::Int,
        "Any" => Kind::Any,
        "Array" => Kind::Array,
        "Index" => Kind::Index,
        "Element" => Kind::Element,
        "List" => Kind::List,
        _ => return Err(Why::Malformed),
    })
}

struct Vars<'r> {
    kinds: BTreeMap<&'r str, Kind>,
    bound: BTreeMap<&'r str, TermId>,
}

/// The conclusion of a schema row on these premises and arguments.
pub fn apply_schema(
    terms: &mut Terms,
    vars: &str,
    premises: &str,
    args: &str,
    conclusion: &str,
    given_premises: &[TermId],
    given_args: &[Arg],
) -> Result<TermId, Why> {
    let var_sexps = read_sexps(vars)?;
    let mut read = Vars {
        kinds: BTreeMap::new(),
        bound: BTreeMap::new(),
    };
    for var in &var_sexps {
        let Some([Sexp::Word(name), Sexp::Word(kind)]) = var.list() else {
            return Err(Why::Malformed);
        };
        read.kinds.insert(name, kind_named(kind)?);
    }
    let premise_shapes = read_sexps(premises)?;
    if premise_shapes.len() != given_premises.len() {
        return Err(Why::PremisesDoNotFit);
    }
    for (shape, premise) in premise_shapes.iter().zip(given_premises) {
        match_shape(terms, shape, *premise, &mut read, DepthLeft::of(RECURSION)).map_err(|why| {
            if why == Why::DoesNotMatch {
                Why::PremisesDoNotFit
            } else {
                why
            }
        })?;
    }
    let arg_shapes = read_sexps(args)?;
    if arg_shapes.len() != given_args.len() {
        return Err(Why::ArgumentsDoNotFit);
    }
    for (shape, arg) in arg_shapes.iter().zip(given_args) {
        let Arg::Term(arg) = arg else {
            return Err(Why::ArgumentsDoNotFit);
        };
        match_shape(terms, shape, *arg, &mut read, DepthLeft::of(RECURSION)).map_err(|why| {
            if why == Why::DoesNotMatch {
                Why::ArgumentsDoNotFit
            } else {
                why
            }
        })?;
    }
    let conclusions = read_sexps(conclusion)?;
    let [conclusion] = conclusions.as_slice() else {
        return Err(Why::Malformed);
    };
    build(terms, conclusion, &read, DepthLeft::of(RECURSION))
}

/// One use of a schema row on variables of its own: what its premises are, and what it concluded.
pub struct RowInstance {
    pub premises: Vec<TermId>,
    pub conclusion: TermId,
}

/// Uses a schema row on fresh variables, through the same code as a proof's step, once for each size of
/// list its list variables can stand for. If a conclusion does not follow from its premises here, the row
/// is wrong, whichever proof reaches it, and a gate can ask a solver that with no trust in this code.
pub fn instances_of_row(
    terms: &mut Terms,
    vars: &str,
    premises: &str,
    args: &str,
    conclusion: &str,
) -> Result<Vec<RowInstance>, Why> {
    let var_sexps = read_sexps(vars)?;
    let conclusion_shapes = read_sexps(conclusion)?;
    let has_lists = var_sexps
        .iter()
        .any(|var| matches!(var.list(), Some([_, Sexp::Word("List")])));
    let sizes: &[usize] = if has_lists { &[0, 1, 1 + 1] } else { &[0] };
    let mut instances = Vec::new();
    for size in sizes {
        let mut fresh = Vars {
            kinds: BTreeMap::new(),
            bound: BTreeMap::new(),
        };
        for var in &var_sexps {
            let Some([Sexp::Word(name), Sexp::Word(kind)]) = var.list() else {
                return Err(Why::Malformed);
            };
            let kind = kind_named(kind)?;
            let value = match kind {
                Kind::Bool => terms.var(name, BOOL),
                Kind::Int | Kind::Any | Kind::Index | Kind::Element => terms.var(name, INT),
                Kind::Array => {
                    let sort = terms.sort(SortNode::Array {
                        index: INT,
                        element: INT,
                    });
                    terms.var(name, sort)
                }
                Kind::List => list_of_size(terms, name, &conclusion_shapes, *size)?,
            };
            fresh.kinds.insert(name, kind);
            fresh.bound.insert(name, value);
        }
        let built_premises = built_list(terms, premises, &fresh)?;
        let built_args: Vec<Arg> = built_list(terms, args, &fresh)?.into_iter().map(Arg::Term).collect();
        let concluded = apply_schema(terms, vars, premises, args, conclusion, &built_premises, &built_args)?;
        instances.push(RowInstance {
            premises: built_premises,
            conclusion: concluded,
        });
    }
    Ok(instances)
}

/// A list variable's value at a size: the identity of the operator the row spreads it into, or that
/// operator over this many fresh variables.
fn list_of_size(terms: &mut Terms, name: &str, shapes: &[Sexp<'_>], size: usize) -> Result<TermId, Why> {
    let op = shapes
        .iter()
        .find_map(|shape| spread_into(shape, name, DepthLeft::of(RECURSION)))
        .ok_or(Why::Malformed)?;
    let mut items = Vec::new();
    for index in 0..size {
        items.push(terms.var(&alloc::format!("{name}_{index}"), BOOL));
    }
    if items.is_empty() {
        return identity_of(op).ok_or(Why::Malformed);
    }
    Ok(terms.op(op, items)?)
}

/// The operator that a variable is written directly under in a shape.
fn spread_into(shape: &Sexp<'_>, name: &str, depth: DepthLeft) -> Option<Op> {
    let [Sexp::Word(head), rest @ ..] = shape.list()? else {
        return None;
    };
    if rest.iter().any(|item| item.word() == Some(name)) {
        return Op::named(head);
    }
    let below = depth.deeper().ok()?;
    rest.iter().find_map(|item| spread_into(item, name, below.child()))
}

fn built_list(terms: &mut Terms, shapes: &str, vars: &Vars<'_>) -> Result<Vec<TermId>, Why> {
    let shapes = read_sexps(shapes)?;
    let mut built = Vec::new();
    for shape in &shapes {
        built.push(build(terms, shape, vars, DepthLeft::of(RECURSION))?);
    }
    Ok(built)
}

/// Binds the row's variables so that `shape` is `term`, or says it can't be.
fn match_shape<'r>(
    terms: &Terms,
    shape: &Sexp<'r>,
    term: TermId,
    vars: &mut Vars<'r>,
    depth: DepthLeft,
) -> Result<(), Why> {
    match shape {
        Sexp::Word(word) => {
            if let Some(kind) = vars.kinds.get(word) {
                let sort = terms.sort_of(term)?;
                let fits = match kind {
                    Kind::Bool | Kind::List => sort == BOOL,
                    Kind::Int => sort == INT,
                    Kind::Any | Kind::Array | Kind::Index | Kind::Element => true,
                };
                if !fits {
                    return Err(Why::DoesNotMatch);
                }
                return match vars.bound.get(word) {
                    Some(bound) if *bound != term => Err(Why::DoesNotMatch),
                    Some(_) => Ok(()),
                    None => {
                        vars.bound.insert(word, term);
                        Ok(())
                    }
                };
            }
            let literal = match *word {
                "true" => TRUE,
                "false" => FALSE,
                _ => return Err(Why::Malformed),
            };
            if literal == term {
                Ok(())
            } else {
                Err(Why::DoesNotMatch)
            }
        }
        Sexp::List(items) => {
            let [Sexp::Word(head), shapes @ ..] = items.as_slice() else {
                return Err(Why::Malformed);
            };
            let op = Op::named(head).ok_or(Why::Malformed)?;
            let Node::Op { op: found, args } = terms.node(term)? else {
                return Err(Why::DoesNotMatch);
            };
            if *found != op || args.len() != shapes.len() {
                return Err(Why::DoesNotMatch);
            }
            let args = args.clone();
            let below = depth.deeper()?;
            for (shape, arg) in shapes.iter().zip(args) {
                match_shape(terms, shape, arg, vars, below.child())?;
            }
            Ok(())
        }
        Sexp::Quoted(_) => Err(Why::Malformed),
    }
}

/// Builds what a row says, from what its variables hold.
fn build(terms: &mut Terms, shape: &Sexp<'_>, vars: &Vars<'_>, depth: DepthLeft) -> Result<TermId, Why> {
    match shape {
        Sexp::Word(word) => {
            if let Some(bound) = vars.bound.get(word) {
                return Ok(*bound);
            }
            match *word {
                "true" => Ok(TRUE),
                "false" => Ok(FALSE),
                _ => {
                    let value = word.parse::<i128>().map_err(|_| Why::Malformed)?;
                    Ok(terms.int(value))
                }
            }
        }
        Sexp::List(items) => {
            let below = depth.deeper()?;
            let [Sexp::Word(head), shapes @ ..] = items.as_slice() else {
                return Err(Why::Malformed);
            };
            if *head == "singleton_elim" {
                let [inner] = shapes else {
                    return Err(Why::Malformed);
                };
                let built = build(terms, inner, vars, below.child())?;
                for op in [Op::And, Op::Or] {
                    if let Some([only]) = terms.op_args(built, op)? {
                        return Ok(*only);
                    }
                }
                return Ok(built);
            }
            let op = Op::named(head).ok_or(Why::Malformed)?;
            let mut args = Vec::new();
            for shape in shapes {
                if let Sexp::Word(word) = shape
                    && vars.kinds.get(word) == Some(&Kind::List)
                {
                    let list = *vars.bound.get(word).ok_or(Why::ArgumentsDoNotFit)?;
                    spread(terms, op, list, &mut args)?;
                } else {
                    args.push(build(terms, shape, vars, below.child())?);
                }
            }
            if args.is_empty() {
                return identity_of(op).ok_or(Why::Malformed);
            }
            Ok(terms.op(op, args)?)
        }
        Sexp::Quoted(_) => Err(Why::Malformed),
    }
}

/// What a list of no items of this operator is: `and`'s and `or`'s identity, and no other has one.
fn identity_of(op: Op) -> Option<TermId> {
    if op == Op::And {
        Some(TRUE)
    } else if op == Op::Or {
        Some(FALSE)
    } else {
        None
    }
}

/// A list variable's items: the operator's identity holds none, its own list holds its items, and
/// anything else is no list of this operator.
fn spread(terms: &Terms, op: Op, list: TermId, args: &mut Vec<TermId>) -> Result<(), Why> {
    let identity = identity_of(op).ok_or(Why::Malformed)?;
    if list == identity {
        return Ok(());
    }
    let items = terms.op_args(list, op)?.ok_or(Why::ArgumentsDoNotFit)?;
    args.extend_from_slice(items);
    Ok(())
}
