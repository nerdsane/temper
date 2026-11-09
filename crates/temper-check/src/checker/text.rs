//! The language's text: S-expressions, a question's commands and terms. Nothing here is trusted to
//! mean more than what the checker builds from it, and every term it reads goes through the sorted
//! constructors of `temper_step::terms`.
//!
//! A question is a list of declarations and facts in a subset of SMT-LIB, so a solver can read it as
//! it stands: `declare-sort`, `declare-const`, `declare-fun`, `declare-datatype` and `assert`. Anything
//! else is refused as unsupported, a definition included, since a fact must state the whole of what it
//! says.
//!
//! A proof is judged against what the reader here reads, and a stored proof asks no solver. So a question
//! has to mean to this reader what it means to cvc5 and Z3, and text they could read otherwise is refused:
//! a quoted name, a character past printable ASCII, a constructor or selector named as a solver's own function,
//! and what they refuse. `both/signatures.txt` under `proofs/lean/checker` holds the shapes, and what each solver
//! says of them.

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use temper_ir::limits::{DepthLeft, RECURSION};
use temper_step::terms::{ConstructorDeclaration, FieldDeclaration, Op, Quantifier, SortId, TRUE, TermId, Terms};

use super::Why;
use super::hash::{Hash, sha256};

/*@ data { @*/

/// One S-expression.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sexp<'a> {
    /// A word: a name, a number or an operator.
    Word(&'a str),
    /// A quoted string.
    Quoted(&'a str),
    List(Vec<Sexp<'a>>),
}

/*@ } @*/

impl<'a> Sexp<'a> {
    /// The word this is, if it is one.
    pub fn word(&self) -> Option<&'a str> {
        if let Sexp::Word(word) = self { Some(word) } else { None }
    }

    /// The list this is, if it is one.
    pub fn list(&self) -> Option<&[Sexp<'a>]> {
        if let Sexp::List(items) = self {
            Some(items)
        } else {
            None
        }
    }
}

/// Reads all the S-expressions in a text.
pub fn read_sexps(text: &str) -> Result<Vec<Sexp<'_>>, Why> {
    let mut rest = skip_blank(text);
    let mut found = Vec::new();
    while !rest.is_empty() {
        let (one, after) = read_one(rest, DepthLeft::of(RECURSION))?;
        found.push(one);
        rest = skip_blank(after);
    }
    Ok(found)
}

/// Past whitespace and comments.
fn skip_blank(mut text: &str) -> &str {
    loop {
        text = text.trim_start();
        let Some(comment) = text.strip_prefix(';') else {
            return text;
        };
        text = comment.split_once('\n').map_or("", |(_, after)| after);
    }
}

fn read_one(text: &str, depth: DepthLeft) -> Result<(Sexp<'_>, &str), Why> {
    if let Some(mut rest) = text.strip_prefix('(') {
        let below = depth.deeper()?;
        let mut items = Vec::new();
        loop {
            rest = skip_blank(rest);
            if let Some(after) = rest.strip_prefix(')') {
                return Ok((Sexp::List(items), after));
            }
            if rest.is_empty() {
                return Err(Why::Malformed);
            }
            let (item, after) = read_one(rest, below.child())?;
            items.push(item);
            rest = after;
        }
    }
    if let Some(rest) = text.strip_prefix('"') {
        let (quoted, after) = rest.split_once('"').ok_or(Why::Malformed)?;
        return Ok((Sexp::Quoted(quoted), after));
    }
    if text.starts_with(')') {
        return Err(Why::Malformed);
    }
    let ends_word = |c: char| c.is_whitespace() || matches!(c, '(' | ')' | ';' | '"');
    let end = text.find(ends_word).unwrap_or(text.len());
    let (word, after) = text.split_at_checked(end).ok_or(Why::Malformed)?;
    Ok((Sexp::Word(word), after))
}

/// Writes an S-expression with single spaces, so that blank space and comments change nothing.
pub fn write_sexp(sexp: &Sexp<'_>, out: &mut String, depth: DepthLeft) -> Result<(), Why> {
    match sexp {
        Sexp::Word(word) => out.push_str(word),
        Sexp::Quoted(quoted) => {
            out.push('"');
            out.push_str(quoted);
            out.push('"');
        }
        Sexp::List(items) => {
            let below = depth.deeper()?;
            out.push('(');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push(' ');
                }
                write_sexp(item, out, below.child())?;
            }
            out.push(')');
        }
    }
    Ok(())
}

/// What the language's text reserves, and SMT-LIB and its solvers do. A question can't declare these, so
/// a term means one thing. A solver reads `let`, `!` and `lambda` as its own forms, and `@` and `.` start
/// the names it keeps for itself.
fn is_reserved(word: &str) -> bool {
    word.starts_with('@')
        || word.starts_with('.')
        || matches!(
            word,
            "true" | "false" | "forall" | "exists" | "var" | "is" | "purify" | "witness" | "list" | "_"
        )
        || matches!(
            word,
            "!" | "as"
                | "let"
                | "match"
                | "par"
                | "lambda"
                | "BINARY"
                | "DECIMAL"
                | "HEXADECIMAL"
                | "NUMERAL"
                | "STRING"
        )
        || Op::named(word).is_some()
        || word.parse::<i128>().is_ok()
        || is_number_of_any_size(word)
}

/// Whether a word is written as a number, whether or not the checker's arithmetic can hold it.
fn is_number_of_any_size(word: &str) -> bool {
    let digits = word.strip_prefix('-').unwrap_or(word);
    !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit())
}

/// A sort's name a solver holds for itself. `(declare-sort Int 0)` is no sort the text could then name.
fn is_builtin_sort(word: &str) -> bool {
    matches!(
        word,
        "Bool"
            | "Int"
            | "Array"
            | "Real"
            | "String"
            | "RegLan"
            | "BitVec"
            | "FloatingPoint"
            | "Float16"
            | "Float32"
            | "Float64"
            | "Float128"
            | "RoundingMode"
            | "Seq"
            | "Set"
            | "UnitTuple"
            | "Relation"
            | "Table"
    )
}

/// A name a solver keeps as its own function, whatever a question declares under it. cvc5 reads `(abs 1)` as the
/// theory's, which is 1, under a constructor named `abs`, and Z3 reads `(is-c x)` as its tester of `c`, under a
/// selector named `is-c`. A function a question declares is any function, so a proof over one of these names holds
/// of the solver's too. A constructor is injective and a selector reads its field, so a proof over one of those
/// doesn't: both checkers would accept a proof of what each solver finds a model of. These are what cvc5 1.4.2 and
/// Z3 4.15.4 were found to read so among all their programs hold, and `is-`, as Z3 makes a tester of any constructor.
fn is_solvers_function(word: &str) -> bool {
    [
        "is-",
        "bv",
        "bag.",
        "ff.",
        "fp.",
        "int.",
        "nullable.",
        "re.",
        "real.",
        "rel.",
        "sep.",
        "seq.",
        "set.",
        "str.",
        "table.",
        "tuple.",
    ]
    .iter()
    .any(|family| word.starts_with(family))
        || matches!(
            word,
            "/" | "/_total"
                | "^"
                | "abs"
                | "arccos"
                | "arccot"
                | "arccsc"
                | "arcsec"
                | "arcsin"
                | "arctan"
                | "bag"
                | "concat"
                | "cos"
                | "cot"
                | "csc"
                | "div"
                | "div_total"
                | "eqrange"
                | "exp"
                | "fp"
                | "is_int"
                | "mod"
                | "mod_total"
                | "piand"
                | "pto"
                | "root-obj"
                | "sec"
                | "sep"
                | "sin"
                | "sqrt"
                | "tan"
                | "to_int"
                | "to_real"
                | "tuple"
                | "sbv_to_int"
                | "ubv_to_int"
                | "wand"
                | "RNA"
                | "RNE"
                | "RTN"
                | "RTP"
                | "RTZ"
                | "roundNearestTiesToAway"
                | "roundNearestTiesToEven"
                | "roundTowardNegative"
                | "roundTowardPositive"
                | "roundTowardZero"
        )
}

/// Whether a question's text holds only what every reader of it takes the same way: printable ASCII, a
/// line's end and a tab. Rust's whitespace holds a no-break space and more that a solver reads as part of a
/// word, so `(assert` and `false)` around one is a fact to Rust and none to Z3. A comment is held to this
/// too: nothing that writes a question needs more, and a reader that ends a comment elsewhere can't then.
fn is_plain_text(text: &str) -> bool {
    text.chars().all(|c| matches!(c, ' '..='~' | '\n' | '\t'))
}

/// Whether SMT-LIB reads a word as what it looks like: a numeral, or a simple symbol. A bar starts a quoted
/// name, and `|x|` is `x`, so to read a bar as a letter is to read two names where a solver reads one, or
/// words where a solver reads a name holding them. `1x`, `1.5`, `#x0A`, `007` and `:k` are other things to a
/// solver, or nothing. A leading `-` is here as both solvers read it: `-5` is the number and `-x` a symbol.
fn is_plain_word(word: &str) -> bool {
    let unsigned = word.strip_prefix('-').unwrap_or(word);
    if unsigned.starts_with(|c: char| c.is_ascii_digit()) {
        return unsigned.chars().all(|c| c.is_ascii_digit()) && (unsigned == "0" || !unsigned.starts_with('0'));
    }
    word.chars()
        .all(|c| c.is_ascii_alphanumeric() || "~!@$%^&*_-+=<>.?/".contains(c))
}

/// Refuses a question with any word `is_plain_word` doesn't take, wherever it stands.
fn refuse_words_a_solver_reads_otherwise(commands: &[Sexp<'_>]) -> Result<(), Why> {
    let mut waiting: Vec<&Sexp<'_>> = commands.iter().collect();
    while let Some(sexp) = waiting.pop() {
        match sexp {
            Sexp::Word(word) if !is_plain_word(word) => return Err(Why::Unsupported),
            Sexp::List(items) => waiting.extend(items),
            Sexp::Word(_) | Sexp::Quoted(_) => {}
        }
    }
    Ok(())
}

/// One name said once in a question. cvc5 and Z3 refuse the same declaration said again. The arena takes it,
/// as what a question and a lemma it cites both declare is one declaration, so this is said here.
fn said_once<'t>(said: &mut BTreeSet<&'t str>, name: &'t str) -> Result<(), Why> {
    if said.insert(name) {
        Ok(())
    } else {
        Err(Why::Term(temper_step::terms::TermError::DeclaredTwice))
    }
}

/// A question as the checker holds it: its facts, and the hash that names it (S-VERIFY-04's obligation
/// hash, here over a question's text until questions arrive from an app's rules).
pub struct Question {
    pub facts: Vec<TermId>,
    pub obligation: Hash,
}

/// Reads a question into an arena. Its facts are closed: the text has no way to write a free variable.
pub fn read_question(terms: &mut Terms, text: &str) -> Result<Question, Why> {
    if !is_plain_text(text) {
        return Err(Why::Unsupported);
    }
    let commands = read_sexps(text)?;
    refuse_words_a_solver_reads_otherwise(&commands)?;
    let mut sorts_said = BTreeSet::new();
    let mut functions_said = BTreeSet::new();
    let mut facts = Vec::new();
    let mut canonical = String::new();
    for command in &commands {
        write_sexp(command, &mut canonical, DepthLeft::of(RECURSION))?;
        canonical.push('\n');
        let items = command.list().ok_or(Why::Malformed)?;
        match items {
            [Sexp::Word("declare-sort"), Sexp::Word(name), Sexp::Word("0")] => {
                refuse_reserved_sort(name)?;
                said_once(&mut sorts_said, name)?;
                terms.declare_sort(name)?;
            }
            [Sexp::Word("declare-const"), Sexp::Word(name), sort] => {
                refuse_reserved(name)?;
                said_once(&mut functions_said, name)?;
                let result = read_sort(terms, sort, DepthLeft::of(RECURSION))?;
                terms.declare_function(name, Vec::new(), result)?;
            }
            [Sexp::Word("declare-fun"), Sexp::Word(name), Sexp::List(params), result] => {
                refuse_reserved(name)?;
                said_once(&mut functions_said, name)?;
                let mut sorts = Vec::new();
                for param in params {
                    sorts.push(read_sort(terms, param, DepthLeft::of(RECURSION))?);
                }
                let result = read_sort(terms, result, DepthLeft::of(RECURSION))?;
                terms.declare_function(name, sorts, result)?;
            }
            [
                Sexp::Word("declare-datatype"),
                Sexp::Word(name),
                Sexp::List(constructors),
            ] => {
                refuse_reserved_sort(name)?;
                said_once(&mut sorts_said, name)?;
                declare_datatype(terms, name, constructors)?;
            }
            [Sexp::Word("assert"), fact] => {
                let lets = BTreeMap::new();
                let mut reader = TermReader {
                    terms,
                    lets: &lets,
                    in_question: true,
                };
                let fact = reader.read(fact, &mut Vec::new(), DepthLeft::of(RECURSION))?;
                if reader.terms.sort_of(fact)? != temper_step::terms::BOOL {
                    return Err(Why::Term(temper_step::terms::TermError::IllSorted));
                }
                facts.push(fact);
            }
            _ => return Err(Why::Unsupported),
        }
    }
    Ok(Question {
        facts,
        obligation: sha256(canonical.as_bytes()),
    })
}

fn refuse_reserved(name: &str) -> Result<(), Why> {
    if is_reserved(name) {
        return Err(Why::ReservedName);
    }
    Ok(())
}

fn refuse_reserved_sort(name: &str) -> Result<(), Why> {
    if is_builtin_sort(name) {
        return Err(Why::ReservedName);
    }
    refuse_reserved(name)
}

/// What a constructor or a selector can't be named: what no name can be, and a solver's own function.
fn refuse_datatype_name(name: &str) -> Result<(), Why> {
    if is_solvers_function(name) {
        return Err(Why::ReservedName);
    }
    refuse_reserved(name)
}

fn declare_datatype(terms: &mut Terms, name: &str, constructors: &[Sexp<'_>]) -> Result<(), Why> {
    let datatype = terms.datatype_sort(name)?;
    let mut declared = Vec::new();
    for constructor in constructors {
        let Some([Sexp::Word(constructor_name), fields @ ..]) = constructor.list() else {
            return Err(Why::Malformed);
        };
        refuse_datatype_name(constructor_name)?;
        let mut read_fields = Vec::new();
        for field in fields {
            let Some([Sexp::Word(selector), sort]) = field.list() else {
                return Err(Why::Malformed);
            };
            refuse_datatype_name(selector)?;
            read_fields.push(FieldDeclaration {
                selector: selector.to_string(),
                sort: read_sort(terms, sort, DepthLeft::of(RECURSION))?,
            });
        }
        declared.push(ConstructorDeclaration {
            name: constructor_name.to_string(),
            fields: read_fields,
        });
    }
    terms.declare_datatype(datatype, &declared)?;
    Ok(())
}

/// Reads a sort. A sort this language does not have is refused here, so no term can have it.
pub fn read_sort(terms: &mut Terms, sexp: &Sexp<'_>, depth: DepthLeft) -> Result<SortId, Why> {
    match sexp {
        Sexp::Word("Bool") => Ok(temper_step::terms::BOOL),
        Sexp::Word("Int") => Ok(temper_step::terms::INT),
        Sexp::Word(name) => terms.named_sort(name).map_err(|_| Why::Unsupported),
        Sexp::List(items) => {
            let below = depth.deeper()?;
            match items.as_slice() {
                [Sexp::Word("Array"), index, element] => {
                    let index = read_sort(terms, index, below.child())?;
                    let element = read_sort(terms, element, below.child())?;
                    Ok(terms.array_sort(index, element)?)
                }
                _ => Err(Why::Unsupported),
            }
        }
        Sexp::Quoted(_) => Err(Why::Malformed),
    }
}

/// An integer literal, if this word is one. A number past what the checker's arithmetic holds is
/// refused, not cut down.
fn read_number(word: &str) -> Result<Option<i128>, Why> {
    let digits = word.strip_prefix('-').unwrap_or(word);
    if digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit()) {
        return Ok(None);
    }
    word.parse::<i128>().map(Some).map_err(|_| Why::Unsupported)
}

/// Reads terms, for a question or for a proof.
pub struct TermReader<'a> {
    pub terms: &'a mut Terms,
    /// The names a proof's `let` commands gave. A question has none.
    pub lets: &'a BTreeMap<String, TermId>,
    /// A question can write no free variable, no solver's skolem and no shared name.
    pub in_question: bool,
}

impl TermReader<'_> {
    /// Reads one term. `scope` holds the variables the quantifiers above it bind.
    pub fn read<'t>(
        &mut self,
        sexp: &Sexp<'t>,
        scope: &mut Vec<(&'t str, TermId)>,
        depth: DepthLeft,
    ) -> Result<TermId, Why> {
        match sexp {
            Sexp::Word(word) => self.read_word(word, scope),
            Sexp::Quoted(_) => Err(Why::Unsupported),
            Sexp::List(items) => {
                let below = depth.deeper()?;
                match items.as_slice() {
                    [Sexp::Word(word @ ("forall" | "exists")), Sexp::List(binder), body] => {
                        let quantifier = if *word == "forall" {
                            Quantifier::Forall
                        } else {
                            Quantifier::Exists
                        };
                        let outer = scope.len();
                        let mut vars = Vec::new();
                        for binding in binder {
                            let Some([Sexp::Word(name), sort]) = binding.list() else {
                                return Err(Why::Malformed);
                            };
                            // A solver reads `true` under a binder of that name as the variable, and
                            // the reader here as the constant. A question must mean one thing to both.
                            if self.in_question {
                                refuse_reserved(name)?;
                            }
                            let sort = read_sort(self.terms, sort, below.child())?;
                            let var = self.terms.var(name, sort);
                            vars.push(var);
                            scope.push((name, var));
                        }
                        let body = self.read(body, scope, below.child());
                        scope.truncate(outer);
                        Ok(self.terms.quantified(quantifier, vars, body?)?)
                    }
                    [Sexp::Word("var"), Sexp::Word(name), sort] if !self.in_question => {
                        let sort = read_sort(self.terms, sort, below.child())?;
                        Ok(self.terms.var(name, sort))
                    }
                    [Sexp::Word("purify"), of] if !self.in_question => {
                        let of = self.read(of, scope, below.child())?;
                        Ok(self.terms.purified(of)?)
                    }
                    [Sexp::Word("witness"), of, Sexp::Word(index)] if !self.in_question => {
                        let of = self.read(of, scope, below.child())?;
                        let index = index.parse::<usize>().map_err(|_| Why::Malformed)?;
                        Ok(self.terms.witness(of, index)?)
                    }
                    // No solver reads this way of writing a tester, so only a proof may use it.
                    [Sexp::Word("is"), Sexp::Word(constructor), of] if !self.in_question => {
                        let of = self.read(of, scope, below.child())?;
                        self.read_tester(constructor, of)
                    }
                    [Sexp::List(head), of] => match head.as_slice() {
                        [Sexp::Word("_"), Sexp::Word("is"), Sexp::Word(constructor)] => {
                            self.refuse_hidden_head(constructor, scope)?;
                            let of = self.read(of, scope, below.child())?;
                            self.read_tester(constructor, of)
                        }
                        _ => Err(Why::Unsupported),
                    },
                    [Sexp::Word(head), arguments @ ..] => {
                        // `(x)` is no term of SMT-LIB's.
                        if self.in_question && arguments.is_empty() {
                            return Err(Why::Unsupported);
                        }
                        self.refuse_hidden_head(head, scope)?;
                        let mut args = Vec::new();
                        for argument in arguments {
                            args.push(self.read(argument, scope, below.child())?);
                        }
                        self.read_call(head, args)
                    }
                    _ => Err(Why::Unsupported),
                }
            }
        }
    }

    /// A binder hides a function or constructor of its name, so in a question a solver reads `(f 1)` under a
    /// binder named `f` as applying a variable. This reader looks a call up among declarations alone.
    fn refuse_hidden_head(&self, head: &str, scope: &[(&str, TermId)]) -> Result<(), Why> {
        if self.in_question && scope.iter().any(|(name, _)| *name == head) {
            return Err(Why::Unsupported);
        }
        Ok(())
    }

    fn read_word(&mut self, word: &str, scope: &[(&str, TermId)]) -> Result<TermId, Why> {
        match word {
            "true" => return Ok(TRUE),
            "false" => return Ok(self.terms.truth(false)),
            _ => {}
        }
        if let Some(value) = read_number(word)? {
            return Ok(self.terms.int(value));
        }
        if let Some((_, var)) = scope.iter().rev().find(|(name, _)| *name == word) {
            return Ok(*var);
        }
        if let Some(shared) = self.lets.get(word) {
            return Ok(*shared);
        }
        let name = self.terms.known_name(word).ok_or(Why::Unsupported)?;
        self.terms.call(name, Vec::new()).map_err(|_| Why::Unsupported)
    }

    fn read_tester(&mut self, constructor: &str, of: TermId) -> Result<TermId, Why> {
        let constructor = self.terms.known_name(constructor).ok_or(Why::Unsupported)?;
        Ok(self.terms.is_built_by(constructor, of)?)
    }

    fn read_call(&mut self, head: &str, args: Vec<TermId>) -> Result<TermId, Why> {
        if head == "-"
            && let [arg] = args.as_slice()
        {
            return self.negate(*arg);
        }
        if let Some(op) = Op::named(head) {
            return Ok(self.terms.op(op, args)?);
        }
        if is_reserved(head) {
            return Err(Why::Unsupported);
        }
        let name = self.terms.known_name(head).ok_or(Why::Unsupported)?;
        self.terms.call(name, args).map_err(|error| {
            if error == temper_step::terms::TermError::UnknownName {
                Why::Unsupported
            } else {
                Why::Term(error)
            }
        })
    }

    /// `(- 5)` is the literal -5, as a solver prints it. Anything else stays a negation.
    fn negate(&mut self, arg: TermId) -> Result<TermId, Why> {
        if let temper_step::terms::Node::Int(value) = self.terms.node(arg)?
            && *value >= 0
        {
            let negative = value.checked_neg().ok_or(Why::Unsupported)?;
            return Ok(self.terms.int(negative));
        }
        Ok(self.terms.op(Op::Neg, alloc::vec![arg])?)
    }
}
