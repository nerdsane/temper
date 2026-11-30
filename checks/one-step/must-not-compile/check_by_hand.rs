//! A check written by hand: only the generator makes one (S-VERIFY-06).
use temper_ir::kinds::Sentence;
use temper_ir::kinds::expr::Expr;
use temper_ir::values::Name;
use temper_step::rule_checks::{CheckOver, GeneratedCheck, Reads};

pub fn by_hand(rule: Name) -> GeneratedCheck {
    GeneratedCheck {
        rule,
        sentence: Sentence(String::new().into()),
        over: CheckOver::NextTables { group: None },
        holds: Expr::This,
        reads: Reads::default(),
    }
}
