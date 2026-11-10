//! A module contract's constraints in Verus's own terms (S-MODULE-08): the specification the module step generates and its
//! author can't edit, so what an operator means for that proof is read here, in the obligation builder
//! (`checks/49-one-owner`), and the module step only writes the text around it.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use temper_ir::kinds::expr::{BinaryOp, Expr, ManyOp, UnaryOp};
use temper_ir::limits::DepthLeft;
use temper_ir::values::Value;

use crate::gate::ModuleStepFailed;

/// Rust's own words, which a field or a case may be named too. Verus reads a raw name on a field and not on a case, so
/// only what must be raw is.
const RUST_WORDS: &[&str] = &[
    "abstract", "as", "async", "await", "become", "box", "break", "const", "continue", "do", "dyn", "else", "enum",
    "extern", "false", "final", "fn", "for", "gen", "if", "impl", "in", "let", "loop", "macro", "match", "mod", "move",
    "mut", "override", "priv", "pub", "ref", "return", "static", "struct", "trait", "true", "try", "type", "typeof",
    "unsafe", "unsized", "use", "virtual", "where", "while", "yield",
];

/// A declared name as Rust's.
pub fn rust_name(name: &str) -> String {
    if RUST_WORDS.contains(&name) {
        format!("r#{name}")
    } else {
        name.to_string()
    }
}

/// The symbol Verus writes for this operator, of those a contract's constraint can say here.
const fn verus_operator(op: BinaryOp) -> Option<&'static str> {
    Some(match op {
        BinaryOp::Implies => "==>",
        BinaryOp::Iff | BinaryOp::Equal => "==",
        BinaryOp::NotEqual => "!=",
        BinaryOp::Add => "+",
        BinaryOp::Subtract => "-",
        BinaryOp::Multiply => "*",
        BinaryOp::Less => "<",
        BinaryOp::LessOrEqual => "<=",
        BinaryOp::Greater => ">",
        BinaryOp::GreaterOrEqual => ">=",
        BinaryOp::Divide
        | BinaryOp::Remainder
        | BinaryOp::TimePlus
        | BinaryOp::TimeBetween
        | BinaryOp::Contains
        | BinaryOp::Union
        | BinaryOp::Intersection
        | BinaryOp::Difference
        | BinaryOp::IsSubset
        | BinaryOp::Append
        | BinaryOp::Concat
        | BinaryOp::At
        | BinaryOp::Get
        | BinaryOp::ChildId => return None,
    })
}

/// A constraint in Verus's own terms, or why it can't be stated: only what this prints can be proved, and a contract
/// states little (S-MODULE-08).
pub fn verus_spec_of(expr: &Expr, depth: DepthLeft) -> Result<String, ModuleStepFailed> {
    let below = depth.deeper()?;
    if let Expr::Bound(name) = expr {
        return Ok(rust_name(name.as_str()));
    }
    if let Expr::Literal(Value::Bool(held)) = expr {
        return Ok(held.to_string());
    }
    if let Expr::Literal(Value::Int(held)) = expr {
        return Ok(held.to_decimal());
    }
    if let Expr::Field { of, field, .. } = expr {
        return Ok(format!(
            "({}).{}",
            verus_spec_of(of, below.child())?,
            rust_name(field.as_str())
        ));
    }
    if let Expr::Unary(UnaryOp::Not, of) = expr {
        return Ok(format!("(!{})", verus_spec_of(of, below.child())?));
    }
    if let Expr::Unary(UnaryOp::Negate, of) = expr {
        return Ok(format!("(-{})", verus_spec_of(of, below.child())?));
    }
    if let Expr::Binary(op, one, other) = expr {
        let symbol = verus_operator(*op)
            .ok_or_else(|| ModuleStepFailed::NoForm(format!("{op:?} in a constraint has no form Verus reads here")))?;
        return Ok(format!(
            "({} {symbol} {})",
            verus_spec_of(one, below.child())?,
            verus_spec_of(other, below.child())?
        ));
    }
    if let Expr::Many(op, items) = expr {
        let joined_by = match op {
            ManyOp::And => " && ",
            ManyOp::Or => " || ",
            ManyOp::MakeSet | ManyOp::MakeList => {
                return Err(ModuleStepFailed::NoForm(
                    "a set or a list in a constraint has no form Verus reads here".to_string(),
                ));
            }
        };
        let mut said = Vec::new();
        for item in items {
            said.push(verus_spec_of(item, below.child())?);
        }
        return Ok(format!("({})", said.join(joined_by)));
    }
    if let Expr::If {
        condition,
        then,
        otherwise,
    } = expr
    {
        return Ok(format!(
            "(if {} {{ {} }} else {{ {} }})",
            verus_spec_of(condition, below.child())?,
            verus_spec_of(then, below.child())?,
            verus_spec_of(otherwise, below.child())?
        ));
    }
    Err(ModuleStepFailed::NoForm(SPEC_FORMS.to_string()))
}

/// What a constraint can say and be proved, which is all a refused one is told.
const SPEC_FORMS: &str = "this constraint has no form Verus reads here: a constraint reads names, fields, true and false, \
    whole numbers, !, -, the comparisons, +, -, *, ==>, && and ||, and if";
