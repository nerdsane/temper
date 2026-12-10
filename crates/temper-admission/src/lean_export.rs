//! Automatic compilation of any Temper app (`.qnt` → `temper-ir`) to a machine-checked Lean 4 certificate.
//!
//! Reads a `.qnt` spec through the one real Temper loader (`temper_check::loader`), lowers the app's IR into
//! Lean's `Translation.App` and `Translation.Rule`, generates the exact SMT-LIB questions matching
//! `Link.questionTextWithDistinct`, asks cvc5 for proofs, translates them into the one proof language, verifies
//! every proof with Temper's fast Rust checker (`temper_check::checker::check`), and emits a standalone Lean 4
//! module whose theorems chain through `Link.accepted_proofs_with_distinct_mean_the_rule_holds` to
//! `rule.HoldsOnEveryRun app` using Lean's own kernel (`decide +kernel`), zero `sorry`, and only Lean's three
//! standard axioms.
//!
//! Everything here is untrusted: Lean's kernel re-computes `Translation.questionsFor`, `Link.printQuestion`,
//! `Link.distinctLiterals`, and `Checker.accepts` on the emitted module.

use std::collections::{BTreeMap, BTreeSet};

use temper_check::checker::check;
use temper_check::checker::hash::sha256;
use temper_check::checker::table::RULES;
use temper_check::checker::text::{Sexp, read_question, read_sexps};
use temper_check::gate::admitted_as_given;
use temper_check::loader::{BundleFile, generate_marked_part, load};
use temper_check::loader_checks::Ceilings;
use temper_io::{at_once, run_with_input};
use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Effect, FollowOn, OutcomePaths, Sources, Target};
use temper_ir::kinds::expr::{BinaryOp, BindOp, Context, Expr, ManyOp, UnaryOp};
use temper_ir::kinds::record::Record;
use temper_ir::kinds::rule::RuleForm;
use temper_ir::kinds::timer::{Timer, TimerWhen};
use temper_ir::limits::{CVC5_WORK, DESTINATION_DEADLINE_CEILING};
use temper_ir::sorted::SortedMap;
use temper_ir::values::{Name, Time, Type, Value};
use temper_step::terms::Terms;

use crate::solvers::{Answer, SolverFailure, Tools, ask_cvc5, translate};

/// Why exporting one app or rule could not finish.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExportError {
    Load(String),
    Solver(SolverFailure),
    Unsupported(String),
    TranslateProof(String),
    RustCheckerRefused(String),
    ProofToLean(String),
}

/// What became of one rule during Lean export.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RuleExportStatus {
    Proven {
        obligations: usize,
        used_synthesized_helper: bool,
        helper_count: usize,
        rust_checked: usize,
    },
    Counterexample {
        action: String,
    },
    Unsupported {
        reason: String,
    },
    SolverDidNotProve {
        action: String,
        detail: String,
    },
}

/// Summary of exporting one rule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuleExportReport {
    pub name: String,
    pub kind: String,
    pub status: RuleExportStatus,
}

/// Summary of exporting a whole Temper app to Lean 4.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppExportReport {
    pub module_name: String,
    pub lean_source: String,
    pub rules: Vec<RuleExportReport>,
    pub total_obligations_proved: usize,
    pub total_proof_bytes: usize,
}

// ---- Lean Translation.Ir AST mirror ----

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum LeanTy {
    Bool,
    Int,
    Text,
    Status,
    RecordId,
}

impl LeanTy {
    fn lean_name(self) -> &'static str {
        match self {
            Self::Bool => ".bool",
            Self::Int => ".int",
            Self::Text => ".text",
            Self::Status => ".status",
            Self::RecordId => ".recordId",
        }
    }

    fn type_prefix(self) -> &'static str {
        match self {
            Self::Bool => "bool",
            Self::Int => "int",
            Self::Text => "text",
            Self::Status => "status",
            Self::RecordId => "id",
        }
    }

    fn smt_sort(self) -> &'static str {
        match self {
            Self::Bool => "Bool",
            Self::Int => "Int",
            Self::Text => "Text",
            Self::Status => "Status",
            Self::RecordId => "RecordId",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct LeanField {
    name: String,
    ty: LeanTy,
}

impl LeanField {
    fn status() -> Self {
        Self {
            name: String::from("status"),
            ty: LeanTy::Status,
        }
    }

    fn now() -> Self {
        Self {
            name: String::from("now"),
            ty: LeanTy::Int,
        }
    }

    fn lean_expr(&self) -> String {
        if self.name == "status" && self.ty == LeanTy::Status {
            String::from("Translation.statusField")
        } else if self.name == "now" && self.ty == LeanTy::Int {
            String::from("Translation.nowField")
        } else {
            format!("⟨{}, {}⟩", lean_str(&self.name), self.ty.lean_name())
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum LeanLit {
    Bool(bool),
    Int(i128),
    Text(String),
    Status(String),
    RecordId(u64),
}

impl LeanLit {
    fn ty(&self) -> LeanTy {
        match self {
            Self::Bool(_) => LeanTy::Bool,
            Self::Int(_) => LeanTy::Int,
            Self::Text(_) => LeanTy::Text,
            Self::Status(_) => LeanTy::Status,
            Self::RecordId(_) => LeanTy::RecordId,
        }
    }

    fn lean_val(&self) -> String {
        match self {
            Self::Bool(b) => {
                if *b {
                    String::from("true")
                } else {
                    String::from("false")
                }
            }
            Self::Int(n) => format!("({n} : Int)"),
            Self::Text(s) | Self::Status(s) => lean_str(s),
            Self::RecordId(n) => format!("({n} : Nat)"),
        }
    }

    fn lean_expr(&self) -> String {
        format!("(.literal (t := {}) {})", self.ty().lean_name(), self.lean_val())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum MoveSlot {
    Record,
    Input,
    Context,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum ExprSlot {
    Move(MoveSlot),
    OneRecord,
    Before,
    After,
    Left,
    Right,
}

impl ExprSlot {
    fn lean_name(self) -> &'static str {
        match self {
            Self::Move(MoveSlot::Record) => ".record",
            Self::Move(MoveSlot::Input) => ".input",
            Self::Move(MoveSlot::Context) => ".context",
            Self::OneRecord => ".record",
            Self::Before => ".before",
            Self::After => ".after",
            Self::Left => ".left",
            Self::Right => ".right",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum LeanExpr {
    Lit(LeanLit),
    Read(ExprSlot, LeanField),
    Equal(Box<LeanExpr>, Box<LeanExpr>),
    LessThan(Box<LeanExpr>, Box<LeanExpr>),
    AtMost(Box<LeanExpr>, Box<LeanExpr>),
    Plus(Box<LeanExpr>, Box<LeanExpr>),
    Minus(Box<LeanExpr>, Box<LeanExpr>),
    MinusCount(Box<LeanExpr>, Box<LeanExpr>),
    And(Box<LeanExpr>, Box<LeanExpr>),
    Or(Box<LeanExpr>, Box<LeanExpr>),
    Not(Box<LeanExpr>),
    IfThenElse(Box<LeanExpr>, Box<LeanExpr>, Box<LeanExpr>),
}

impl LeanExpr {
    fn lean_code(&self) -> String {
        match self {
            Self::Lit(lit) => lit.lean_expr(),
            Self::Read(slot, field) => format!("(.read {} {})", slot.lean_name(), field.lean_expr()),
            Self::Equal(a, b) => format!("(.equal {} {})", a.lean_code(), b.lean_code()),
            Self::LessThan(a, b) => format!("(.lessThan {} {})", a.lean_code(), b.lean_code()),
            Self::AtMost(a, b) => format!("(.atMost {} {})", a.lean_code(), b.lean_code()),
            Self::Plus(a, b) => format!("(.plus {} {})", a.lean_code(), b.lean_code()),
            Self::Minus(a, b) => format!("(.minus {} {})", a.lean_code(), b.lean_code()),
            Self::MinusCount(a, b) => format!("(.minusCount {} {})", a.lean_code(), b.lean_code()),
            Self::And(a, b) => format!("(.and {} {})", a.lean_code(), b.lean_code()),
            Self::Or(a, b) => format!("(.or {} {})", a.lean_code(), b.lean_code()),
            Self::Not(a) => format!("(.not {})", a.lean_code()),
            Self::IfThenElse(c, a, b) => {
                format!("(.ifThenElse {} {} {})", c.lean_code(), a.lean_code(), b.lean_code())
            }
        }
    }

    fn ty(&self) -> LeanTy {
        match self {
            Self::Lit(lit) => lit.ty(),
            Self::Read(_, field) => field.ty,
            Self::Equal(..) | Self::LessThan(..) | Self::AtMost(..) | Self::And(..) | Self::Or(..) | Self::Not(_) => {
                LeanTy::Bool
            }
            Self::Plus(..) | Self::Minus(..) | Self::MinusCount(..) => LeanTy::Int,
            Self::IfThenElse(_, a, _) => a.ty(),
        }
    }

    fn and(a: Self, b: Self) -> Self {
        Self::And(Box::new(a), Box::new(b))
    }

    fn or(a: Self, b: Self) -> Self {
        Self::Or(Box::new(a), Box::new(b))
    }

    fn not(a: Self) -> Self {
        Self::Not(Box::new(a))
    }

    fn implies(a: Self, b: Self) -> Self {
        Self::or(Self::not(a), b)
    }
}

#[derive(Clone, Debug)]
enum LeanStart {
    FirstMove(Vec<(LeanField, LeanLit)>),
    FromStatuses(Vec<String>),
}

/// `Translation.OutcomePaths`: the action each outcome goes on to.
#[derive(Clone, Debug, Default)]
struct LeanPaths {
    applied: Option<String>,
    failed: Option<String>,
    unknown: Option<String>,
    refused: Option<String>,
}

impl LeanPaths {
    fn lean_code(&self) -> String {
        let one = |path: &Option<String>| match path {
            Some(name) => format!("some {}", lean_str(name)),
            None => String::from("none"),
        };
        format!(
            "{{ applied := {}, failed := {}, unknown := {}, refused := {} }}",
            one(&self.applied),
            one(&self.failed),
            one(&self.unknown),
            one(&self.refused)
        )
    }
}

/// `Translation.FollowOnKind`, with its expressions as an action declares them.
#[derive(Clone, Debug)]
enum LeanFollowOnKind {
    /// `wait` reads `.record` as the record the move leaves.
    Timer {
        fires: String,
        wait: LeanExpr,
    },
    Intent {
        action: String,
    },
    Message {
        action: String,
        to: LeanExpr,
        paths: LeanPaths,
    },
    Call {
        request: LeanExpr,
        paths: LeanPaths,
    },
}

/// `Translation.FollowOn`.
#[derive(Clone, Debug)]
struct LeanFollowOn {
    name: String,
    kind: LeanFollowOnKind,
    input: Vec<(LeanField, LeanExpr)>,
}

impl LeanFollowOn {
    fn lean_code(&self) -> String {
        let kind = match &self.kind {
            LeanFollowOnKind::Timer { fires, wait } => format!(".timer {} {}", lean_str(fires), wait.lean_code()),
            LeanFollowOnKind::Intent { action } => format!(".intent {}", lean_str(action)),
            LeanFollowOnKind::Message { action, to, paths } => {
                format!(".message {} {} {}", lean_str(action), to.lean_code(), paths.lean_code())
            }
            LeanFollowOnKind::Call { request, paths } => format!(
                ".call ⟨{}, {}⟩ {}",
                request.ty().lean_name(),
                request.lean_code(),
                paths.lean_code()
            ),
        };
        format!(
            "{{ name := {}, kind := {kind}, input := [{}] }}",
            lean_str(&self.name),
            effects_code(&self.input)
        )
    }
}

fn effects_code(effects: &[(LeanField, LeanExpr)]) -> String {
    let items: Vec<String> = effects
        .iter()
        .map(|(field, value)| format!("⟨{}, {}⟩", field.lean_expr(), value.lean_code()))
        .collect();
    items.join(", ")
}

#[derive(Clone, Debug)]
struct LeanAction {
    name: String,
    record_type: String,
    start: LeanStart,
    guard: LeanExpr,
    effects: Vec<(LeanField, LeanExpr)>,
    follow_ons: Vec<LeanFollowOn>,
}

impl LeanAction {
    fn effect_on(&self, field: &LeanField) -> Option<&LeanExpr> {
        self.effects
            .iter()
            .find(|(effect_field, _)| effect_field == field)
            .map(|(_, value)| value)
    }

    fn initial_value(&self, field: &LeanField) -> LeanLit {
        if let LeanStart::FirstMove(inits) = &self.start
            && let Some((_, lit)) = inits.iter().find(|(init_field, _)| init_field == field)
        {
            return lit.clone();
        }
        blank_lit(field.ty)
    }

    fn lean_code(&self) -> String {
        let start_code = match &self.start {
            LeanStart::FirstMove(inits) => {
                if inits.is_empty() {
                    String::from(".firstMove Translation.blankRow")
                } else {
                    let mut body = String::from("Translation.blankRow field");
                    for (field, lit) in inits.iter().rev() {
                        body = format!(
                            "if h : field = {} then h ▸ ({}) else ({body})",
                            field.lean_expr(),
                            lit.lean_val()
                        );
                    }
                    format!(".firstMove (fun field => {body})")
                }
            }
            LeanStart::FromStatuses(statuses) => {
                let items: Vec<String> = statuses.iter().map(|s| lean_str(s)).collect();
                format!(".fromStatuses [{}]", items.join(", "))
            }
        };
        let follow_ons: Vec<String> = self.follow_ons.iter().map(LeanFollowOn::lean_code).collect();
        format!(
            "{{ name := {}, recordType := {}, start := {}, guard := {}, effects := [{}], followOns := [{}] }}",
            lean_str(&self.name),
            lean_str(&self.record_type),
            start_code,
            self.guard.lean_code(),
            effects_code(&self.effects),
            follow_ons.join(", ")
        )
    }
}

fn blank_lit(ty: LeanTy) -> LeanLit {
    match ty {
        LeanTy::Bool => LeanLit::Bool(false),
        LeanTy::Int => LeanLit::Int(0),
        LeanTy::Text => LeanLit::Text(String::new()),
        LeanTy::Status => LeanLit::Status(String::new()),
        LeanTy::RecordId => LeanLit::RecordId(0),
    }
}

// ---- Exact mirror of Translation.Logic + Translation.Questions + Link.Print ----

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum LogicSlot {
    Moved,
    Other,
    Input,
    Context,
}

impl LogicSlot {
    fn name(self) -> &'static str {
        match self {
            Self::Moved => "moved",
            Self::Other => "other",
            Self::Input => "input",
            Self::Context => "context",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum LTerm {
    Var(LogicSlot, LeanField),
    Const(LeanLit),
    Eq(Box<LTerm>, Box<LTerm>),
    Lt(Box<LTerm>, Box<LTerm>),
    Add(Box<LTerm>, Box<LTerm>),
    Sub(Box<LTerm>, Box<LTerm>),
    Neg(Box<LTerm>),
    Conj(Box<LTerm>, Box<LTerm>),
    Disj(Box<LTerm>, Box<LTerm>),
    Implies(Box<LTerm>, Box<LTerm>),
    Ite(Box<LTerm>, Box<LTerm>, Box<LTerm>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Leaf {
    Var(LogicSlot, LeanField),
    Text(String),
    Status(String),
    RecordId(u64),
}

impl Leaf {
    fn name(&self) -> String {
        match self {
            Self::Var(slot, field) => format!("{}.{}.{}", slot.name(), field.ty.type_prefix(), field.name),
            Self::Text(value) => format!("text.x{}", hex_encode(value)),
            Self::Status(value) => format!("status.{value}"),
            Self::RecordId(value) => format!("id.{value}"),
        }
    }

    fn sort(&self) -> &'static str {
        match self {
            Self::Var(_, field) => field.ty.smt_sort(),
            Self::Text(_) => "Text",
            Self::Status(_) => "Status",
            Self::RecordId(_) => "RecordId",
        }
    }

    fn same_literal_kind(&self, other: &Self) -> bool {
        matches!(
            (self, other),
            (Self::Text(_), Self::Text(_))
                | (Self::Status(_), Self::Status(_))
                | (Self::RecordId(_), Self::RecordId(_))
        )
    }
}

fn hex_encode(s: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(s.len().saturating_mul(2));
    for byte in s.as_bytes() {
        let hi = usize::from(byte >> 4);
        let lo = usize::from(byte & 0x0f);
        if let (Some(&h), Some(&l)) = (HEX.get(hi), HEX.get(lo)) {
            out.push(char::from(h));
            out.push(char::from(l));
        }
    }
    out
}

fn push_line(out: &mut String, line: &str) {
    out.push_str(line);
    out.push('\n');
}

fn push_blank(out: &mut String) {
    out.push('\n');
}

fn collect_leaves(term: &LTerm, out: &mut Vec<Leaf>) {
    match term {
        LTerm::Var(slot, field) => out.push(Leaf::Var(*slot, field.clone())),
        LTerm::Const(lit) => match lit {
            LeanLit::Bool(_) | LeanLit::Int(_) => {}
            LeanLit::Text(v) => out.push(Leaf::Text(v.clone())),
            LeanLit::Status(v) => out.push(Leaf::Status(v.clone())),
            LeanLit::RecordId(v) => out.push(Leaf::RecordId(*v)),
        },
        LTerm::Eq(a, b)
        | LTerm::Lt(a, b)
        | LTerm::Add(a, b)
        | LTerm::Sub(a, b)
        | LTerm::Conj(a, b)
        | LTerm::Disj(a, b)
        | LTerm::Implies(a, b) => {
            collect_leaves(a, out);
            collect_leaves(b, out);
        }
        LTerm::Neg(a) => collect_leaves(a, out),
        LTerm::Ite(c, a, b) => {
            collect_leaves(c, out);
            collect_leaves(a, out);
            collect_leaves(b, out);
        }
    }
}

/// Exact mirror of `Link.dedupLeaves`: keep the last occurrence of each leaf in order.
fn dedup_leaves(leaves: &[Leaf]) -> Vec<Leaf> {
    let mut out = Vec::new();
    for (idx, leaf) in leaves.iter().enumerate() {
        let appears_later = leaves
            .get(idx.saturating_add(1)..)
            .is_some_and(|rest| rest.contains(leaf));
        if !appears_later {
            out.push(leaf.clone());
        }
    }
    out
}

fn smt_term(term: &LTerm) -> String {
    match term {
        LTerm::Var(slot, field) => Leaf::Var(*slot, field.clone()).name(),
        LTerm::Const(lit) => match lit {
            LeanLit::Bool(true) => String::from("true"),
            LeanLit::Bool(false) => String::from("false"),
            LeanLit::Int(n) => {
                if *n < 0 {
                    format!("(- {})", n.unsigned_abs())
                } else {
                    format!("{n}")
                }
            }
            LeanLit::Text(v) => Leaf::Text(v.clone()).name(),
            LeanLit::Status(v) => Leaf::Status(v.clone()).name(),
            LeanLit::RecordId(v) => Leaf::RecordId(*v).name(),
        },
        LTerm::Eq(a, b) => format!("(= {} {})", smt_term(a), smt_term(b)),
        LTerm::Lt(a, b) => format!("(< {} {})", smt_term(a), smt_term(b)),
        LTerm::Add(a, b) => format!("(+ {} {})", smt_term(a), smt_term(b)),
        LTerm::Sub(a, b) => format!("(- {} {})", smt_term(a), smt_term(b)),
        LTerm::Neg(a) => format!("(not {})", smt_term(a)),
        LTerm::Conj(a, b) => format!("(and {} {})", smt_term(a), smt_term(b)),
        LTerm::Disj(a, b) => format!("(or {} {})", smt_term(a), smt_term(b)),
        LTerm::Implies(a, b) => format!("(=> {} {})", smt_term(a), smt_term(b)),
        LTerm::Ite(c, a, b) => format!("(ite {} {} {})", smt_term(c), smt_term(a), smt_term(b)),
    }
}

/// Exact mirror of `Link.questionTextWithDistinct`.
fn question_smt2_with_distinct(question: &LTerm) -> String {
    let mut leaves = Vec::new();
    collect_leaves(question, &mut leaves);
    let mut lines = vec![
        String::from("(declare-sort Text 0)"),
        String::from("(declare-sort Status 0)"),
        String::from("(declare-sort RecordId 0)"),
    ];
    let mut seen_decls = BTreeSet::new();
    for leaf in &leaves {
        let decl = format!("(declare-const {} {})", leaf.name(), leaf.sort());
        if seen_decls.insert(decl.clone()) {
            lines.push(decl);
        }
    }
    let unique = dedup_leaves(&leaves);
    for (i, a) in unique.iter().enumerate() {
        if let Some(rest) = unique.get(i.saturating_add(1)..) {
            for b in rest {
                if a.same_literal_kind(b) && a != b {
                    lines.push(format!("(assert (not (= {} {})))", a.name(), b.name()));
                }
            }
        }
    }
    lines.push(format!("(assert (not {}))", smt_term(question)));
    let mut out = lines.join("\n");
    out.push('\n');
    out
}

/// Evaluates `Expr.toTerm` over a closure mapping `(ExprSlot, &LeanField) -> LTerm`.
fn expr_to_term(expr: &LeanExpr, read: &dyn Fn(ExprSlot, &LeanField) -> LTerm) -> LTerm {
    match expr {
        LeanExpr::Lit(lit) => LTerm::Const(lit.clone()),
        LeanExpr::Read(slot, field) => read(*slot, field),
        LeanExpr::Equal(a, b) => LTerm::Eq(Box::new(expr_to_term(a, read)), Box::new(expr_to_term(b, read))),
        LeanExpr::LessThan(a, b) => LTerm::Lt(Box::new(expr_to_term(a, read)), Box::new(expr_to_term(b, read))),
        LeanExpr::AtMost(a, b) => LTerm::Neg(Box::new(LTerm::Lt(
            Box::new(expr_to_term(b, read)),
            Box::new(expr_to_term(a, read)),
        ))),
        LeanExpr::Plus(a, b) => LTerm::Add(Box::new(expr_to_term(a, read)), Box::new(expr_to_term(b, read))),
        LeanExpr::Minus(a, b) | LeanExpr::MinusCount(a, b) => {
            LTerm::Sub(Box::new(expr_to_term(a, read)), Box::new(expr_to_term(b, read)))
        }
        LeanExpr::And(a, b) => LTerm::Conj(Box::new(expr_to_term(a, read)), Box::new(expr_to_term(b, read))),
        LeanExpr::Or(a, b) => LTerm::Disj(Box::new(expr_to_term(a, read)), Box::new(expr_to_term(b, read))),
        LeanExpr::Not(a) => LTerm::Neg(Box::new(expr_to_term(a, read))),
        LeanExpr::IfThenElse(c, a, b) => LTerm::Ite(
            Box::new(expr_to_term(c, read)),
            Box::new(expr_to_term(a, read)),
            Box::new(expr_to_term(b, read)),
        ),
    }
}

fn stops_term(expr: &LeanExpr, read: &dyn Fn(ExprSlot, &LeanField) -> LTerm) -> LTerm {
    match expr {
        LeanExpr::Lit(_) | LeanExpr::Read(_, _) => LTerm::Const(LeanLit::Bool(false)),
        LeanExpr::Equal(a, b)
        | LeanExpr::LessThan(a, b)
        | LeanExpr::AtMost(a, b)
        | LeanExpr::Plus(a, b)
        | LeanExpr::Minus(a, b) => LTerm::Disj(Box::new(stops_term(a, read)), Box::new(stops_term(b, read))),
        LeanExpr::MinusCount(a, b) => LTerm::Disj(
            Box::new(LTerm::Disj(
                Box::new(stops_term(a, read)),
                Box::new(stops_term(b, read)),
            )),
            Box::new(LTerm::Lt(
                Box::new(LTerm::Sub(
                    Box::new(expr_to_term(a, read)),
                    Box::new(expr_to_term(b, read)),
                )),
                Box::new(LTerm::Const(LeanLit::Int(0))),
            )),
        ),
        LeanExpr::And(a, b) => LTerm::Disj(
            Box::new(stops_term(a, read)),
            Box::new(LTerm::Conj(
                Box::new(expr_to_term(a, read)),
                Box::new(stops_term(b, read)),
            )),
        ),
        LeanExpr::Or(a, b) => LTerm::Disj(
            Box::new(stops_term(a, read)),
            Box::new(LTerm::Conj(
                Box::new(LTerm::Neg(Box::new(expr_to_term(a, read)))),
                Box::new(stops_term(b, read)),
            )),
        ),
        LeanExpr::Not(a) => stops_term(a, read),
        LeanExpr::IfThenElse(c, a, b) => LTerm::Disj(
            Box::new(stops_term(c, read)),
            Box::new(LTerm::Ite(
                Box::new(expr_to_term(c, read)),
                Box::new(stops_term(a, read)),
                Box::new(stops_term(b, read)),
            )),
        ),
    }
}

fn any_holds(items: &[LTerm]) -> LTerm {
    match items.split_first() {
        None => LTerm::Const(LeanLit::Bool(false)),
        Some((first, rest)) => LTerm::Disj(Box::new(first.clone()), Box::new(any_holds(rest))),
    }
}

fn status_is_one_of(statuses: &[String]) -> LTerm {
    match statuses.split_first() {
        None => LTerm::Const(LeanLit::Bool(false)),
        Some((first, rest)) => LTerm::Disj(
            Box::new(LTerm::Eq(
                Box::new(LTerm::Var(LogicSlot::Moved, LeanField::status())),
                Box::new(LTerm::Const(LeanLit::Status(first.clone()))),
            )),
            Box::new(status_is_one_of(rest)),
        ),
    }
}

fn record_before(action: &LeanAction, field: &LeanField) -> LTerm {
    match &action.start {
        LeanStart::FirstMove(_) => LTerm::Const(action.initial_value(field)),
        LeanStart::FromStatuses(_) => LTerm::Var(LogicSlot::Moved, field.clone()),
    }
}

fn move_read(action: &LeanAction, slot: ExprSlot, field: &LeanField) -> LTerm {
    match slot {
        ExprSlot::Move(MoveSlot::Record)
        | ExprSlot::OneRecord
        | ExprSlot::Before
        | ExprSlot::Left
        | ExprSlot::Right => record_before(action, field),
        ExprSlot::Move(MoveSlot::Input) => LTerm::Var(LogicSlot::Input, field.clone()),
        ExprSlot::Move(MoveSlot::Context) => LTerm::Var(LogicSlot::Context, field.clone()),
        ExprSlot::After => terms_after(action, field),
    }
}

fn terms_after(action: &LeanAction, field: &LeanField) -> LTerm {
    match action.effect_on(field) {
        Some(value) => expr_to_term(value, &|slot, f| move_read(action, slot, f)),
        None => record_before(action, field),
    }
}

fn move_stops(action: &LeanAction) -> LTerm {
    let guard_stops = stops_term(&action.guard, &|slot, f| move_read(action, slot, f));
    let follow_on_stops: Vec<LTerm> = action
        .follow_ons
        .iter()
        .map(|follow_on| follow_on_stops(action, follow_on))
        .collect();
    LTerm::Disj(
        Box::new(LTerm::Disj(
            Box::new(guard_stops),
            Box::new(effects_stop(action, &action.effects)),
        )),
        Box::new(any_holds(&follow_on_stops)),
    )
}

/// Exact mirror of `Translation.effectsStopTerm` over the record a move starts from.
fn effects_stop(action: &LeanAction, effects: &[(LeanField, LeanExpr)]) -> LTerm {
    let stops: Vec<LTerm> = effects
        .iter()
        .map(|(_, val)| stops_term(val, &|slot, f| move_read(action, slot, f)))
        .collect();
    any_holds(&stops)
}

/// Exact mirror of `Translation.FollowOn.stopsTerm`: a timer's wait reads the record as the move leaves it.
fn follow_on_stops(action: &LeanAction, follow_on: &LeanFollowOn) -> LTerm {
    let before = |slot: ExprSlot, f: &LeanField| move_read(action, slot, f);
    let kind = match &follow_on.kind {
        LeanFollowOnKind::Timer { wait, .. } => stops_term(wait, &|slot, f| match slot {
            ExprSlot::Move(MoveSlot::Record) => terms_after(action, f),
            ExprSlot::Move(_)
            | ExprSlot::OneRecord
            | ExprSlot::Before
            | ExprSlot::After
            | ExprSlot::Left
            | ExprSlot::Right => move_read(action, slot, f),
        }),
        LeanFollowOnKind::Intent { .. } => LTerm::Const(LeanLit::Bool(false)),
        LeanFollowOnKind::Message { to, .. } => stops_term(to, &before),
        LeanFollowOnKind::Call { request, .. } => stops_term(request, &before),
    };
    LTerm::Disj(Box::new(effects_stop(action, &follow_on.input)), Box::new(kind))
}

fn move_allowed(action: &LeanAction) -> LTerm {
    let goes = LTerm::Conj(
        Box::new(expr_to_term(&action.guard, &|slot, f| move_read(action, slot, f))),
        Box::new(LTerm::Neg(Box::new(move_stops(action)))),
    );
    match &action.start {
        LeanStart::FirstMove(_) => goes,
        LeanStart::FromStatuses(statuses) => LTerm::Conj(Box::new(status_is_one_of(statuses)), Box::new(goes)),
    }
}

fn fact_about_moved(fact: &LeanExpr) -> LTerm {
    expr_to_term(fact, &|_, f| LTerm::Var(LogicSlot::Moved, f.clone()))
}

fn fact_about_after(action: &LeanAction, fact: &LeanExpr) -> LTerm {
    expr_to_term(fact, &|_, f| terms_after(action, f))
}

/// Exact mirror of `Translation.keepsFact`.
fn keeps_fact(fact: &LeanExpr, action: &LeanAction) -> LTerm {
    let before = match &action.start {
        LeanStart::FirstMove(_) => LTerm::Const(LeanLit::Bool(true)),
        LeanStart::FromStatuses(_) => fact_about_moved(fact),
    };
    LTerm::Implies(
        Box::new(LTerm::Conj(Box::new(before), Box::new(move_allowed(action)))),
        Box::new(fact_about_after(action, fact)),
    )
}

/// Exact mirror of `Translation.keepsStepRule`.
fn keeps_step_rule(holds: &LeanExpr, of_new_record: &LeanExpr, action: &LeanAction) -> LTerm {
    let body = match &action.start {
        LeanStart::FirstMove(_) => fact_about_after(action, of_new_record),
        LeanStart::FromStatuses(_) => expr_to_term(holds, &|slot, f| match slot {
            ExprSlot::After => terms_after(action, f),
            ExprSlot::Before | ExprSlot::OneRecord | ExprSlot::Move(_) | ExprSlot::Left | ExprSlot::Right => {
                LTerm::Var(LogicSlot::Moved, f.clone())
            }
        }),
    };
    LTerm::Implies(Box::new(move_allowed(action)), Box::new(body))
}

/// Exact mirror of `Translation.keepsPairOnLeft` (`moved_is_left`) and `Translation.keepsPairOnRight`: the other
/// record is free variables that meet its side's helper fact.
fn keeps_pair(holds: &LeanExpr, other_helper: &LeanExpr, action: &LeanAction, moved_is_left: bool) -> LTerm {
    let pair = |moved: &dyn Fn(&LeanField) -> LTerm| {
        expr_to_term(holds, &|slot, f| {
            let is_moved = matches!(slot, ExprSlot::Left) == moved_is_left;
            if is_moved {
                moved(f)
            } else {
                LTerm::Var(LogicSlot::Other, f.clone())
            }
        })
    };
    let before = match &action.start {
        LeanStart::FirstMove(_) => LTerm::Const(LeanLit::Bool(true)),
        LeanStart::FromStatuses(_) => pair(&|f| LTerm::Var(LogicSlot::Moved, f.clone())),
    };
    let other_helper_holds = expr_to_term(other_helper, &|_, f| LTerm::Var(LogicSlot::Other, f.clone()));
    LTerm::Implies(
        Box::new(LTerm::Conj(
            Box::new(LTerm::Conj(Box::new(before), Box::new(other_helper_holds))),
            Box::new(move_allowed(action)),
        )),
        Box::new(pair(&|f| terms_after(action, f))),
    )
}

// ---- Lowering from temper_ir::kinds::App ----

fn lower_type(ty: &Type) -> Result<LeanTy, String> {
    match ty {
        Type::Bool => Ok(LeanTy::Bool),
        Type::Int | Type::Time | Type::Milliseconds => Ok(LeanTy::Int),
        Type::Text => Ok(LeanTy::Text),
        Type::Sum(variants) => {
            if variants.entries().iter().all(|(_, payload)| payload.is_none()) {
                Ok(LeanTy::Status)
            } else {
                Err(String::from("sum type with payload is not yet in Translation.Ir"))
            }
        }
        Type::Id(_) | Type::ForeignId(_) => Ok(LeanTy::RecordId),
        Type::Blob
        | Type::Bytes
        | Type::Record(_)
        | Type::List(_)
        | Type::Set(_)
        | Type::Map(..)
        | Type::User
        | Type::Principal => Err(format!("field type {ty:?} is not yet in Translation.Ir")),
    }
}

fn lower_literal(value: &Value, expected: Option<LeanTy>) -> Result<LeanLit, String> {
    match value {
        Value::Bool(b) => Ok(LeanLit::Bool(*b)),
        Value::Int(n) | Value::Time(Time(n)) | Value::Milliseconds(n) => n
            .small()
            .map(LeanLit::Int)
            .ok_or_else(|| String::from("integer literal exceeds i128")),
        Value::Text(s) => Ok(LeanLit::Text(s.to_string())),
        Value::Sum { variant, payload: None } => Ok(LeanLit::Status(variant.as_str().to_string())),
        Value::Id { id, .. } | Value::ForeignId { id, .. } => {
            let num = id.as_str().parse::<u64>().unwrap_or(0);
            let _ = expected;
            Ok(LeanLit::RecordId(num))
        }
        Value::Sum { payload: Some(_), .. }
        | Value::Blob(_)
        | Value::Bytes(_)
        | Value::Record(_)
        | Value::List(_)
        | Value::Set(_)
        | Value::Map(_)
        | Value::User(_)
        | Value::Principal(_) => Err(format!("literal {value:?} is not yet in Translation.Ir")),
    }
}

/// A row a rule reads through a bound key, `table.get(key)` (`next_table.get(key)` when `next`), and the slot it is.
struct BoundRow {
    next: bool,
    record: String,
    key: String,
    slot: ExprSlot,
}

struct LowerCtx<'a> {
    records: BTreeMap<String, &'a Record>,
    input_types: BTreeMap<String, LeanTy>,
    default_record_slot: ExprSlot,
    bound_rows: Vec<BoundRow>,
    step_record: Option<String>,
    /// In an action, the records its expressions read: `before`, or `after` for a timer's wait. None in a rule.
    opaque_view: Option<&'static str>,
}

impl<'a> LowerCtx<'a> {
    fn bound_slot(&self, table: &Expr, key: &Expr) -> Option<(String, ExprSlot)> {
        let (next, record) = if let Expr::Table(t) = table {
            (false, t)
        } else if let Expr::NextTable(t) = table {
            (true, t)
        } else {
            return None;
        };
        let Expr::Bound(key) = key else {
            return None;
        };
        self.bound_rows
            .iter()
            .find(|row| row.next == next && row.record == record.as_str() && row.key == key.as_str())
            .map(|row| (row.record.clone(), row.slot))
    }

    /// What an action computes that `Translation.Ir` can't write is a value its move's context carries: any value
    /// of its type, which never stops. Every Lean run takes any caller's move with any context, so this lets more
    /// moves through and never fewer, and a rule that holds of them holds of the app's. One expression read on one
    /// view is one value, as the Rust step's evaluation is, so it is one field of the context. A rule reads no
    /// context, so there what can't be written leaves the rule unsupported.
    fn or_opaque(&self, lowered: Result<LeanExpr, String>, expr: &Expr, ty: LeanTy) -> Result<LeanExpr, String> {
        match (lowered, self.opaque_view) {
            (Err(_), Some(view)) => {
                let hash = sha256(format!("{view}|{expr:?}").as_bytes()).hex();
                let name = format!("of.{}", hash.get(..16).unwrap_or(&hash));
                Ok(LeanExpr::Read(
                    ExprSlot::Move(MoveSlot::Context),
                    LeanField { name, ty },
                ))
            }
            (lowered, _) => lowered,
        }
    }

    fn lower_as(&self, expr: &Expr, ty: LeanTy) -> Result<LeanExpr, String> {
        self.or_opaque(self.lower_expr(expr), expr, ty)
    }

    /// Two expressions of one type: one that can't be written takes the other's type.
    fn lower_pair(&self, a: &Expr, b: &Expr) -> Result<(LeanExpr, LeanExpr), String> {
        match (self.lower_expr(a), self.lower_expr(b)) {
            (Ok(la), lb) => {
                let lb = self.or_opaque(lb, b, la.ty())?;
                Ok((la, lb))
            }
            (la, Ok(lb)) => Ok((self.or_opaque(la, a, lb.ty())?, lb)),
            (Err(why), Err(_)) => Err(why),
        }
    }

    fn record_field(&self, rec_name: &str, field_name: &str) -> Result<LeanField, String> {
        let rec = self
            .records
            .get(rec_name)
            .ok_or_else(|| format!("unknown record {rec_name}"))?;
        if rec.status.as_str() == field_name {
            return Ok(LeanField::status());
        }
        let field = rec
            .fields
            .iter()
            .find(|f| f.name.as_str() == field_name)
            .ok_or_else(|| format!("unknown field {rec_name}.{field_name}"))?;
        let ty = lower_type(&field.ty)?;
        Ok(LeanField {
            name: field_name.to_string(),
            ty,
        })
    }

    fn is_millis_expr(&self, expr: &Expr) -> bool {
        match expr {
            Expr::Literal(Value::Milliseconds(_)) => true,
            Expr::Field { record, field, .. } => self
                .records
                .get(record.as_str())
                .and_then(|r| r.field(field))
                .is_some_and(|f| matches!(f.ty, Type::Milliseconds)),
            Expr::Literal(_)
            | Expr::Bound(_)
            | Expr::This
            | Expr::OwnId
            | Expr::Sender
            | Expr::Table(_)
            | Expr::NextTable(_)
            | Expr::Input(_)
            | Expr::Context(_)
            | Expr::CausedBy(_)
            | Expr::CallerIs(_)
            | Expr::AgentKindIs(_)
            | Expr::Stamp { .. }
            | Expr::Unary(..)
            | Expr::Binary(..)
            | Expr::Many(..)
            | Expr::If { .. }
            | Expr::MakeRecord(_)
            | Expr::With { .. }
            | Expr::MakeMap(_)
            | Expr::Put { .. }
            | Expr::Variant { .. }
            | Expr::Match { .. }
            | Expr::Bind { .. }
            | Expr::Fold { .. }
            | Expr::Format { .. }
            | Expr::CronNext { .. }
            | Expr::Digest(_)
            | Expr::Calendar { .. } => false,
        }
    }

    fn lower_record_map(&self, expr: &Expr) -> Result<(String, BTreeMap<String, LeanExpr>), String> {
        match expr {
            Expr::This => {
                // Find the unique record for default_record_slot (used by actions on Target::This).
                let rec_name = self
                    .step_record
                    .clone()
                    .ok_or_else(|| String::from("no current record context for whole-record expression"))?;
                let rec = self
                    .records
                    .get(&rec_name)
                    .copied()
                    .ok_or_else(|| format!("unknown record {rec_name}"))?;
                let mut fields = BTreeMap::new();
                for f in &rec.fields {
                    let lf = self.record_field(&rec_name, f.name.as_str())?;
                    fields.insert(
                        f.name.as_str().to_string(),
                        LeanExpr::Read(self.default_record_slot, lf),
                    );
                }
                Ok((rec_name, fields))
            }
            Expr::Binary(BinaryOp::Get, table, key) => {
                let (rec_name, slot) = self
                    .bound_slot(table, key)
                    .ok_or_else(|| String::from("unsupported table lookup in whole-record expression"))?;
                let rec = self
                    .records
                    .get(&rec_name)
                    .copied()
                    .ok_or_else(|| format!("unknown record {rec_name}"))?;
                let mut fields = BTreeMap::new();
                for f in &rec.fields {
                    let lf = self.record_field(&rec_name, f.name.as_str())?;
                    fields.insert(f.name.as_str().to_string(), LeanExpr::Read(slot, lf));
                }
                Ok((rec_name, fields))
            }
            Expr::With { of, field, value } => {
                let (rec_name, mut fields) = self.lower_record_map(of)?;
                let val = self.lower_expr(value)?;
                fields.insert(field.as_str().to_string(), val);
                Ok((rec_name, fields))
            }
            Expr::Literal(_)
            | Expr::Bound(_)
            | Expr::OwnId
            | Expr::Sender
            | Expr::Table(_)
            | Expr::NextTable(_)
            | Expr::Input(_)
            | Expr::Context(_)
            | Expr::CausedBy(_)
            | Expr::CallerIs(_)
            | Expr::AgentKindIs(_)
            | Expr::Field { .. }
            | Expr::Stamp { .. }
            | Expr::Unary(..)
            | Expr::Binary(..)
            | Expr::Many(..)
            | Expr::If { .. }
            | Expr::MakeRecord(_)
            | Expr::MakeMap(_)
            | Expr::Put { .. }
            | Expr::Variant { .. }
            | Expr::Match { .. }
            | Expr::Bind { .. }
            | Expr::Fold { .. }
            | Expr::Format { .. }
            | Expr::CronNext { .. }
            | Expr::Digest(_)
            | Expr::Calendar { .. } => Err(String::from("not a whole-record expression")),
        }
    }

    fn lower_expr(&self, expr: &Expr) -> Result<LeanExpr, String> {
        match expr {
            Expr::Literal(v) => Ok(LeanExpr::Lit(lower_literal(v, None)?)),
            Expr::Variant { name, payload: None } => Ok(LeanExpr::Lit(LeanLit::Status(name.as_str().to_string()))),
            Expr::Field { of, record, field } => {
                let lean_field = self.record_field(record.as_str(), field.as_str())?;
                match of.as_ref() {
                    Expr::This => Ok(LeanExpr::Read(self.default_record_slot, lean_field)),
                    Expr::Binary(BinaryOp::Get, table, key) => match self.bound_slot(table, key) {
                        Some((_, slot)) => Ok(LeanExpr::Read(slot, lean_field)),
                        None => Err(format!(
                            "unsupported table lookup in field read {}.{}",
                            record.as_str(),
                            field.as_str()
                        )),
                    },
                    Expr::With {
                        of: inner,
                        field: updated,
                        value,
                    } => {
                        if updated == field {
                            self.lower_expr(value)
                        } else {
                            self.lower_expr(&Expr::Field {
                                of: inner.clone(),
                                record: record.clone(),
                                field: field.clone(),
                            })
                        }
                    }
                    Expr::Literal(_)
                    | Expr::Bound(_)
                    | Expr::OwnId
                    | Expr::Sender
                    | Expr::Table(_)
                    | Expr::NextTable(_)
                    | Expr::Input(_)
                    | Expr::Context(_)
                    | Expr::CausedBy(_)
                    | Expr::CallerIs(_)
                    | Expr::AgentKindIs(_)
                    | Expr::Field { .. }
                    | Expr::Stamp { .. }
                    | Expr::Unary(..)
                    | Expr::Binary(..)
                    | Expr::Many(..)
                    | Expr::If { .. }
                    | Expr::MakeRecord(_)
                    | Expr::MakeMap(_)
                    | Expr::Put { .. }
                    | Expr::Variant { .. }
                    | Expr::Match { .. }
                    | Expr::Bind { .. }
                    | Expr::Fold { .. }
                    | Expr::Format { .. }
                    | Expr::CronNext { .. }
                    | Expr::Digest(_)
                    | Expr::Calendar { .. } => Err(format!(
                        "unsupported receiver in field read {}.{}",
                        record.as_str(),
                        field.as_str()
                    )),
                }
            }
            Expr::Input(name) => {
                let ty = self
                    .input_types
                    .get(name.as_str())
                    .copied()
                    .ok_or_else(|| format!("unknown input key {}", name.as_str()))?;
                Ok(LeanExpr::Read(
                    ExprSlot::Move(MoveSlot::Input),
                    LeanField {
                        name: name.as_str().to_string(),
                        ty,
                    },
                ))
            }
            Expr::Context(Context::Now) => Ok(LeanExpr::Read(ExprSlot::Move(MoveSlot::Context), LeanField::now())),
            Expr::CallerIs(kind) => Ok(LeanExpr::Read(
                ExprSlot::Move(MoveSlot::Context),
                LeanField {
                    name: format!("caller_is_{kind:?}"),
                    ty: LeanTy::Bool,
                },
            )),
            Expr::CausedBy(cause) => Ok(LeanExpr::Read(
                ExprSlot::Move(MoveSlot::Context),
                LeanField {
                    name: format!("caused_by_{cause:?}"),
                    ty: LeanTy::Bool,
                },
            )),
            Expr::AgentKindIs(kind) => Ok(LeanExpr::Read(
                ExprSlot::Move(MoveSlot::Context),
                LeanField {
                    name: format!("agent_kind_is_{}", kind.as_str()),
                    ty: LeanTy::Bool,
                },
            )),
            Expr::Unary(UnaryOp::Not, inner) => Ok(LeanExpr::not(self.lower_as(inner, LeanTy::Bool)?)),
            Expr::Unary(UnaryOp::Negate, inner) => Ok(LeanExpr::Minus(
                Box::new(LeanExpr::Lit(LeanLit::Int(0))),
                Box::new(self.lower_as(inner, LeanTy::Int)?),
            )),
            Expr::Binary(op, a, b) => {
                if matches!(op, BinaryOp::Equal | BinaryOp::NotEqual)
                    && let (Ok((ra, ma)), Ok((rb, mb))) = (self.lower_record_map(a), self.lower_record_map(b))
                    && ra == rb
                {
                    let mut eqs = Vec::new();
                    for (fname, va) in ma {
                        if let Some(vb) = mb.get(&fname) {
                            eqs.push(LeanExpr::Equal(Box::new(va), Box::new(vb.clone())));
                        }
                    }
                    let all_eq = conjoin_exprs(&eqs);
                    return if matches!(op, BinaryOp::Equal) {
                        Ok(all_eq)
                    } else {
                        Ok(LeanExpr::not(all_eq))
                    };
                }
                let same = || self.lower_pair(a, b).map(|(la, lb)| (Box::new(la), Box::new(lb)));
                let both = |ty| -> Result<(Box<LeanExpr>, Box<LeanExpr>), String> {
                    Ok((Box::new(self.lower_as(a, ty)?), Box::new(self.lower_as(b, ty)?)))
                };
                match op {
                    BinaryOp::Equal | BinaryOp::Iff => same().map(|(la, lb)| LeanExpr::Equal(la, lb)),
                    BinaryOp::NotEqual => same().map(|(la, lb)| LeanExpr::not(LeanExpr::Equal(la, lb))),
                    BinaryOp::Less => both(LeanTy::Int).map(|(la, lb)| LeanExpr::LessThan(la, lb)),
                    BinaryOp::LessOrEqual => both(LeanTy::Int).map(|(la, lb)| LeanExpr::AtMost(la, lb)),
                    BinaryOp::Greater => both(LeanTy::Int).map(|(la, lb)| LeanExpr::LessThan(lb, la)),
                    BinaryOp::GreaterOrEqual => both(LeanTy::Int).map(|(la, lb)| LeanExpr::AtMost(lb, la)),
                    BinaryOp::Add | BinaryOp::TimePlus => both(LeanTy::Int).map(|(la, lb)| LeanExpr::Plus(la, lb)),
                    BinaryOp::Subtract => {
                        let counts = self.is_millis_expr(a) && self.is_millis_expr(b);
                        both(LeanTy::Int).map(|(la, lb)| {
                            if counts {
                                LeanExpr::MinusCount(la, lb)
                            } else {
                                LeanExpr::Minus(la, lb)
                            }
                        })
                    }
                    BinaryOp::TimeBetween => both(LeanTy::Int).map(|(la, lb)| LeanExpr::Minus(la, lb)),
                    BinaryOp::Implies => both(LeanTy::Bool).map(|(la, lb)| LeanExpr::implies(*la, *lb)),
                    BinaryOp::Multiply
                    | BinaryOp::Divide
                    | BinaryOp::Remainder
                    | BinaryOp::Contains
                    | BinaryOp::Union
                    | BinaryOp::Intersection
                    | BinaryOp::Difference
                    | BinaryOp::IsSubset
                    | BinaryOp::Append
                    | BinaryOp::Concat
                    | BinaryOp::At
                    | BinaryOp::Get
                    | BinaryOp::ChildId => Err(format!("binary op {op:?} is not yet in Translation.Ir")),
                }
            }
            Expr::Many(ManyOp::And, items) => {
                let mut iter = items.iter();
                let Some(first) = iter.next() else {
                    return Ok(LeanExpr::Lit(LeanLit::Bool(true)));
                };
                let mut acc = self.lower_as(first, LeanTy::Bool)?;
                for item in iter {
                    acc = LeanExpr::and(acc, self.lower_as(item, LeanTy::Bool)?);
                }
                Ok(acc)
            }
            Expr::Many(ManyOp::Or, items) => {
                let mut iter = items.iter();
                let Some(first) = iter.next() else {
                    return Ok(LeanExpr::Lit(LeanLit::Bool(false)));
                };
                let mut acc = self.lower_as(first, LeanTy::Bool)?;
                for item in iter {
                    acc = LeanExpr::or(acc, self.lower_as(item, LeanTy::Bool)?);
                }
                Ok(acc)
            }
            Expr::If {
                condition,
                then,
                otherwise,
            } => {
                let (then, otherwise) = self.lower_pair(then, otherwise)?;
                Ok(LeanExpr::IfThenElse(
                    Box::new(self.lower_as(condition, LeanTy::Bool)?),
                    Box::new(then),
                    Box::new(otherwise),
                ))
            }
            Expr::Bound(_)
            | Expr::This
            | Expr::OwnId
            | Expr::Sender
            | Expr::Table(_)
            | Expr::NextTable(_)
            | Expr::Context(Context::Principal | Context::ActingFor)
            | Expr::Stamp { .. }
            | Expr::Unary(
                UnaryOp::Size
                | UnaryOp::Length
                | UnaryOp::Head
                | UnaryOp::Tail
                | UnaryOp::Keys
                | UnaryOp::PersonOf
                | UnaryOp::ParentOf,
                _,
            )
            | Expr::Many(ManyOp::MakeSet | ManyOp::MakeList, _)
            | Expr::MakeRecord(_)
            | Expr::With { .. }
            | Expr::MakeMap(_)
            | Expr::Put { .. }
            | Expr::Variant { payload: Some(_), .. }
            | Expr::Match { .. }
            | Expr::Bind { .. }
            | Expr::Fold { .. }
            | Expr::Format { .. }
            | Expr::CronNext { .. }
            | Expr::Digest(_)
            | Expr::Calendar { .. } => Err(format!("expression {expr:?} is not yet in Translation.Ir")),
        }
    }
}

fn initial_row_for(rec: &Record) -> Vec<(LeanField, LeanLit)> {
    let mut out = Vec::new();
    for field in &rec.fields {
        if let Some(init) = &field.initial
            && let Ok(ty) = lower_type(&field.ty)
            && let Ok(lit) = lower_literal(init, Some(ty))
        {
            let lf = if field.name == rec.status {
                LeanField::status()
            } else {
                LeanField {
                    name: field.name.as_str().to_string(),
                    ty,
                }
            };
            out.push((lf, lit));
        }
    }
    out
}

/// A Lean action's name. The IR names an action within its record type (`App::action`), and Lean finds one by its
/// name alone (`App.actionNamed`), so the record type is part of it.
fn lean_action_name(record: &str, action: &str) -> String {
    format!("{record}.{action}")
}

/// The records an action writes: its own, and any child of its entity group.
fn written_records(action: &Action) -> Vec<String> {
    let mut out = vec![action.record.as_str().to_string()];
    for effect in &action.effects {
        match effect {
            Effect::Set {
                on: Target::Child { record, .. },
                ..
            }
            | Effect::Spawn { record, .. } => out.push(record.as_str().to_string()),
            Effect::Set { on: Target::This, .. } => {}
        }
    }
    out
}

/// What an action's guard, effects and follow-ons read: its record before the move, or after it (`view`).
fn action_ctx<'a>(app: &'a App, action: &Action, view: &'static str) -> LowerCtx<'a> {
    let mut input_types = BTreeMap::new();
    for key in &action.input.keys {
        if let Ok(ty) = lower_type(&key.ty) {
            input_types.insert(key.name.as_str().to_string(), ty);
        }
    }
    LowerCtx {
        records: app.records.iter().map(|r| (r.name.as_str().to_string(), r)).collect(),
        input_types,
        default_record_slot: ExprSlot::Move(MoveSlot::Record),
        bound_rows: Vec::new(),
        step_record: Some(action.record.as_str().to_string()),
        opaque_view: Some(view),
    }
}

fn lean_paths(record: &str, paths: &OutcomePaths) -> LeanPaths {
    let one = |path: &Option<Name>| path.as_ref().map(|name| lean_action_name(record, name.as_str()));
    LeanPaths {
        applied: one(&paths.applied),
        failed: one(&paths.failed),
        unknown: one(&paths.unknown),
        refused: one(&paths.refused),
    }
}

/// A follow-on's input for the action its move runs. A key of a type `Translation.Ir` has no row for is not in it.
fn lower_follow_on_input(
    ctx: &LowerCtx<'_>,
    app: &App,
    record: &Name,
    action: &Name,
    input: &SortedMap<Name, Expr>,
) -> Result<Vec<(LeanField, LeanExpr)>, String> {
    let mut out = Vec::new();
    if let Some(target) = app.action(record, action) {
        for key in &target.input.keys {
            if let (Ok(ty), Some(expr)) = (lower_type(&key.ty), input.get(&key.name)) {
                out.push((
                    LeanField {
                        name: key.name.as_str().to_string(),
                        ty,
                    },
                    ctx.lower_as(expr, ty)?,
                ));
            }
        }
    }
    Ok(out)
}

/// The follow-ons `Translation.FollowOnKind` has a kind for. A rule is about every run, and a Lean run takes any
/// caller's move of any action with any input and context, so a follow-on's delivery adds no run: what a follow-on
/// evaluates matters to a rule only because it can stop its move. So one Lean can't write as it is (a cancel, a
/// grant, a message to another app, a make, a cron timer, a module call with several candidate paths, and one held
/// behind a `WhenLeft` or `WhenHolds`) is left out, which lets more moves through and never fewer.
fn lower_follow_ons(app: &App, action: &Action) -> Result<Vec<LeanFollowOn>, String> {
    let ctx = action_ctx(app, action, "before");
    let own = action.record.as_str();
    let call = |request: &Expr, paths: LeanPaths| -> Result<LeanFollowOnKind, String> {
        // A request that can't be written is opaque: only whether it stops matters to a rule.
        let request = ctx.or_opaque(ctx.lower_expr(request), request, LeanTy::Bool)?;
        Ok(LeanFollowOnKind::Call { request, paths })
    };
    let mut out = Vec::new();
    let mut held = false;
    for follow_on in &action.follow_ons {
        let was_held = core::mem::replace(&mut held, false);
        let lowered = match follow_on {
            FollowOn::WhenLeft { .. } | FollowOn::WhenHolds { .. } => {
                held = true;
                None
            }
            _ if was_held => None,
            FollowOn::Intent {
                action: next,
                on: Target::This,
                input,
            } => Some(LeanFollowOn {
                name: next.as_str().to_string(),
                kind: LeanFollowOnKind::Intent {
                    action: lean_action_name(own, next.as_str()),
                },
                input: lower_follow_on_input(&ctx, app, &action.record, next, input)?,
            }),
            FollowOn::Intent {
                on: Target::Child { .. },
                ..
            } => {
                return Err(format!(
                    "action {} moves a child record (entity groups not yet in Translation.Ir)",
                    action.name.as_str()
                ));
            }
            FollowOn::Message {
                record,
                action: next,
                to,
                input,
                paths,
            } => Some(LeanFollowOn {
                name: next.as_str().to_string(),
                kind: LeanFollowOnKind::Message {
                    action: lean_action_name(record.as_str(), next.as_str()),
                    to: ctx.lower_as(to, LeanTy::RecordId)?,
                    paths: lean_paths(own, paths),
                },
                input: lower_follow_on_input(&ctx, app, record, next, input)?,
            }),
            FollowOn::ArmTimer { timer, input } => {
                match app
                    .timers
                    .iter()
                    .find(|t| t.name == *timer && t.record == action.record)
                {
                    Some(Timer {
                        when: TimerWhen::Wait { after },
                        fires,
                        ..
                    }) => Some(LeanFollowOn {
                        name: timer.as_str().to_string(),
                        kind: LeanFollowOnKind::Timer {
                            fires: lean_action_name(own, fires.as_str()),
                            wait: action_ctx(app, action, "after").lower_as(after, LeanTy::Int)?,
                        },
                        input: lower_follow_on_input(&ctx, app, &action.record, fires, input)?,
                    }),
                    Some(Timer {
                        when: TimerWhen::Cron { .. } | TimerWhen::WhileIn { .. },
                        ..
                    })
                    | None => None,
                }
            }
            FollowOn::OutsideCall {
                destination,
                request,
                paths,
                ..
            } => Some(LeanFollowOn {
                name: destination.as_str().to_string(),
                kind: call(request, lean_paths(own, paths))?,
                input: Vec::new(),
            }),
            FollowOn::ModuleCall { module, input, paths } => {
                let one = |candidates: &Vec<Name>| match candidates.as_slice() {
                    [] => Some(None),
                    [path] => Some(Some(lean_action_name(own, path.as_str()))),
                    _ => None,
                };
                match (
                    one(&paths.applied),
                    one(&paths.failed),
                    one(&paths.unknown),
                    one(&paths.refused),
                ) {
                    (Some(applied), Some(failed), Some(unknown), Some(refused)) => Some(LeanFollowOn {
                        name: module.as_str().to_string(),
                        kind: call(
                            input,
                            LeanPaths {
                                applied,
                                failed,
                                unknown,
                                refused,
                            },
                        )?,
                        input: Vec::new(),
                    }),
                    _ => None,
                }
            }
            FollowOn::ToOtherApp(_) | FollowOn::CancelTimer { .. } | FollowOn::Grant(_) | FollowOn::Make { .. } => None,
        };
        out.extend(lowered);
    }
    Ok(out)
}

fn lower_action(app: &App, action: &Action) -> Result<Vec<LeanAction>, String> {
    let ctx = action_ctx(app, action, "before");
    let rec = ctx
        .records
        .get(action.record.as_str())
        .copied()
        .ok_or_else(|| format!("unknown record {}", action.record.as_str()))?;
    let mut guard = LeanExpr::Lit(LeanLit::Bool(true));
    for (idx, req) in action.guard.iter().enumerate() {
        let cond = ctx.lower_as(&req.condition, LeanTy::Bool)?;
        guard = if idx == 0 { cond } else { LeanExpr::and(guard, cond) };
    }
    let mut effects = Vec::new();
    for effect in &action.effects {
        match effect {
            Effect::Set {
                on: Target::This,
                field,
                value,
            } => {
                // A field of a type `Translation.Ir` has no row for is not in the Lean row.
                if let Ok(lf) = ctx.record_field(action.record.as_str(), field.as_str()) {
                    let val = ctx.lower_as(value, lf.ty)?;
                    effects.push((lf, val));
                }
            }
            Effect::Set {
                on: Target::Child { .. },
                ..
            }
            | Effect::Spawn { .. } => {
                return Err(format!(
                    "action {} writes a child record (entity groups not yet in Translation.Ir)",
                    action.name.as_str()
                ));
            }
        }
    }
    let follow_ons = lower_follow_ons(app, action)?;
    let record_type = action.record.as_str().to_string();
    let name = lean_action_name(&record_type, action.name.as_str());
    let from_statuses =
        |statuses: &Vec<Name>| LeanStart::FromStatuses(statuses.iter().map(|s| s.as_str().to_string()).collect());
    let lean_action = |name: String, start: LeanStart| LeanAction {
        name,
        record_type: record_type.clone(),
        start,
        guard: guard.clone(),
        effects: effects.clone(),
        follow_ons: follow_ons.clone(),
    };
    match &action.sources {
        Sources::Absent | Sources::Imported => Ok(vec![lean_action(name, LeanStart::FirstMove(initial_row_for(rec)))]),
        Sources::Statuses(statuses) => Ok(vec![lean_action(name, from_statuses(statuses))]),
        Sources::Opening(statuses) => Ok(vec![
            lean_action(format!("{name}_first"), LeanStart::FirstMove(initial_row_for(rec))),
            lean_action(format!("{name}_existing"), from_statuses(statuses)),
        ]),
    }
}

/// Unwraps `lower_app.rs`'s `RuleForm::Step` universal quantifier back into a `BeforeAndAfter` expression.
fn unwrap_step_holds<'a>(record: &Name, expr: &'a Expr) -> Option<(&'a str, &'a Expr)> {
    let Expr::Bind {
        op: BindOp::ForAll,
        over,
        bound,
        body,
    } = expr
    else {
        return None;
    };
    let Expr::Unary(UnaryOp::Keys, table) = over.as_ref() else {
        return None;
    };
    let Expr::Table(t_name) = table.as_ref() else {
        return None;
    };
    if t_name != record {
        return None;
    }
    let Expr::Binary(BinaryOp::Implies, lhs, rhs) = body.as_ref() else {
        return None;
    };
    let Expr::Binary(BinaryOp::Contains, next_keys, key_expr) = lhs.as_ref() else {
        return None;
    };
    let Expr::Unary(UnaryOp::Keys, next_table) = next_keys.as_ref() else {
        return None;
    };
    let Expr::NextTable(nt_name) = next_table.as_ref() else {
        return None;
    };
    let Expr::Bound(k_name) = key_expr.as_ref() else {
        return None;
    };
    if nt_name == record && k_name == bound {
        Some((bound.as_str(), rhs.as_ref()))
    } else {
        None
    }
}

/// Unwraps `every_pair` over two record types, or `every_two` over one (`one == two or p`), into
/// `Translation.Rule.crossRecord`'s rule of every two different records: the left type and key, the right type and
/// key, and what holds of the pair. `every_pair` over one type also holds of a record paired with itself, which
/// `crossRecord` does not say, so it is not this shape.
fn unwrap_cross_record(holds: &Expr) -> Option<(&Name, &Name, &Name, &Name, &Expr)> {
    fn every(expr: &Expr) -> Option<(&Name, &Name, &Expr)> {
        let Expr::Bind {
            op: BindOp::ForAll,
            over,
            bound,
            body,
        } = expr
        else {
            return None;
        };
        let Expr::Unary(UnaryOp::Keys, table) = over.as_ref() else {
            return None;
        };
        let Expr::Table(record) = table.as_ref() else {
            return None;
        };
        Some((record, bound, body.as_ref()))
    }
    let (left, left_key, inner) = every(holds)?;
    let (right, right_key, body) = every(inner)?;
    if left != right {
        return Some((left, left_key, right, right_key, body));
    }
    let Expr::Many(ManyOp::Or, items) = body else {
        return None;
    };
    let [Expr::Binary(BinaryOp::Equal, a, b), pair] = items.as_slice() else {
        return None;
    };
    let same_keys = match (a.as_ref(), b.as_ref()) {
        (Expr::Bound(x), Expr::Bound(y)) => (x == left_key && y == right_key) || (x == right_key && y == left_key),
        _ => false,
    };
    same_keys.then_some((left, left_key, right, right_key, pair))
}

/// One question of a rule: the action it is about, its Lean expression, and its terms.
type Asked = (String, String, LTerm);

/// A rule's Lean form, its proved questions with their Lean expressions, and how many helpers it synthesized; or
/// why it has no certificate.
type RuleCertificate = Result<(String, Vec<(String, ProvedObligation)>, usize), RuleExportStatus>;

/// A cross-record rule's certificate, or why there is none. Each side's helper fact is what the app's rules already
/// prove of that type; if the pairs need more, the inductive status helpers about the fields the rule reads join
/// it. The questions are `Translation.crossRecordQuestions`, in its order.
fn cross_record_rule(
    tools: &Tools,
    records: &BTreeMap<String, &Record>,
    actions: &[LeanAction],
    unsupported: &BTreeMap<String, String>,
    proven: &BTreeMap<String, Vec<LeanExpr>>,
    holds: &Expr,
) -> Result<RuleCertificate, ExportError> {
    let not_supported = |reason: String| Ok(Err(RuleExportStatus::Unsupported { reason }));
    let Some((left, left_key, right, right_key, body)) = unwrap_cross_record(holds) else {
        return not_supported(String::from(
            "cross-record rule is not every_pair over two record types or every_two over one",
        ));
    };
    for side in [left, right] {
        if let Some(why) = unsupported.get(side.as_str()) {
            return not_supported(why.clone());
        }
    }
    let ctx = LowerCtx {
        records: records.clone(),
        input_types: BTreeMap::new(),
        default_record_slot: ExprSlot::OneRecord,
        bound_rows: [(left, left_key, ExprSlot::Left), (right, right_key, ExprSlot::Right)]
            .into_iter()
            .map(|(record, key, slot)| BoundRow {
                next: false,
                record: record.as_str().to_string(),
                key: key.as_str().to_string(),
                slot,
            })
            .collect(),
        step_record: None,
        opaque_view: None,
    };
    let holds = match ctx.lower_expr(body) {
        Ok(lowered) => lowered,
        Err(reason) => return not_supported(reason),
    };
    let on = |record: &Name| -> Vec<(usize, &LeanAction)> {
        actions
            .iter()
            .enumerate()
            .filter(|(_, action)| action.record_type == record.as_str())
            .collect()
    };
    let (left_on, right_on) = (on(left), on(right));
    let pairs = |left_helper: &LeanExpr, right_helper: &LeanExpr| -> Vec<Asked> {
        let code = holds.lean_code();
        let on_left = left_on.iter().map(|(idx, action)| {
            (
                action.name.clone(),
                format!(
                    "Translation.keepsPairOnLeft {code} {} action_{idx}",
                    right_helper.lean_code()
                ),
                keeps_pair(&holds, right_helper, action, true),
            )
        });
        let on_right = right_on.iter().map(|(idx, action)| {
            (
                action.name.clone(),
                format!(
                    "Translation.keepsPairOnRight {code} {} action_{idx}",
                    left_helper.lean_code()
                ),
                keeps_pair(&holds, left_helper, action, false),
            )
        });
        on_left.chain(on_right).collect()
    };
    let first_not_proved = |asked: &[Asked]| -> Result<Option<String>, ExportError> {
        for ((action, _, _), unsat) in asked.iter().zip(at_once(asked, |(_, _, q)| probe_unsat(tools, q))) {
            if !unsat.map_err(ExportError::Solver)? {
                return Ok(Some(action.clone()));
            }
        }
        Ok(None)
    };
    let known = |record: &Name| conjoin_exprs(proven.get(record.as_str()).map_or(&[][..], Vec::as_slice));
    let (mut left_helper, mut right_helper) = (known(left), known(right));
    let mut helper_count = 0_usize;
    if first_not_proved(&pairs(&left_helper, &right_helper))?.is_some() {
        let mut focus = BTreeSet::new();
        referenced_fields(&holds, &mut focus);
        for (record, side_on, helper) in [
            (left, &left_on, &mut left_helper),
            (right, &right_on, &mut right_helper),
        ] {
            let rec = records
                .get(record.as_str())
                .copied()
                .ok_or_else(|| ExportError::Unsupported(format!("unknown record {}", record.as_str())))?;
            let side_actions: Vec<LeanAction> = side_on.iter().map(|(_, action)| (*action).clone()).collect();
            let found = inductive_candidates(tools, rec, &side_actions, &focus, helper).map_err(ExportError::Solver)?;
            helper_count = helper_count.saturating_add(found.len());
            if !found.is_empty() {
                *helper = LeanExpr::and(helper.clone(), conjoin_exprs(&found));
            }
        }
        if let Some(action) = first_not_proved(&pairs(&left_helper, &right_helper))? {
            return Ok(Err(RuleExportStatus::Counterexample { action }));
        }
    }
    let mut asked: Vec<Asked> = Vec::new();
    for (helper, side_on) in [(&left_helper, &left_on), (&right_helper, &right_on)] {
        let fact = LeanExpr::and(helper.clone(), LeanExpr::Lit(LeanLit::Bool(true)));
        for (idx, action) in side_on {
            asked.push((
                action.name.clone(),
                format!(
                    "Translation.keepsFact (.and {} Translation.nothingMore) action_{idx}",
                    helper.lean_code()
                ),
                keeps_fact(&fact, action),
            ));
        }
    }
    asked.extend(pairs(&left_helper, &right_helper));
    let proved = at_once(&asked, |(action, _, q)| prove_question_and_emit(tools, q, action));
    let mut obligations = Vec::new();
    for ((action, question, _), result) in asked.into_iter().zip(proved) {
        match result {
            Ok(ob) => obligations.push((question, ob)),
            Err(err) => {
                return Ok(Err(RuleExportStatus::SolverDidNotProve {
                    action,
                    detail: format!("{err:?}"),
                }));
            }
        }
    }
    let rule_code = format!(
        "Translation.Rule.crossRecord {} {} {} {} {}",
        lean_str(left.as_str()),
        lean_str(right.as_str()),
        holds.lean_code(),
        left_helper.lean_code(),
        right_helper.lean_code()
    );
    Ok(Ok((rule_code, obligations, helper_count)))
}

// ---- Automatic Houdini inductive helper synthesizer (100% untrusted, proved inside Lean!) ----

fn conjoin_exprs(exprs: &[LeanExpr]) -> LeanExpr {
    let mut iter = exprs.iter();
    let Some(first) = iter.next() else {
        return LeanExpr::Lit(LeanLit::Bool(true));
    };
    let mut acc = first.clone();
    for item in iter {
        acc = LeanExpr::and(acc, item.clone());
    }
    acc
}

fn referenced_fields(expr: &LeanExpr, out: &mut BTreeSet<String>) {
    match expr {
        LeanExpr::Lit(_) => {}
        LeanExpr::Read(_, field) => {
            out.insert(field.name.clone());
        }
        LeanExpr::Equal(a, b)
        | LeanExpr::LessThan(a, b)
        | LeanExpr::AtMost(a, b)
        | LeanExpr::Plus(a, b)
        | LeanExpr::Minus(a, b)
        | LeanExpr::MinusCount(a, b)
        | LeanExpr::And(a, b)
        | LeanExpr::Or(a, b) => {
            referenced_fields(a, out);
            referenced_fields(b, out);
        }
        LeanExpr::Not(a) => referenced_fields(a, out),
        LeanExpr::IfThenElse(c, a, b) => {
            referenced_fields(c, out);
            referenced_fields(a, out);
            referenced_fields(b, out);
        }
    }
}

fn candidate_status_helpers(rec: &Record, focus_fields: &BTreeSet<String>) -> Vec<LeanExpr> {
    let mut candidates = Vec::new();
    let Some(statuses) = rec.statuses() else {
        return candidates;
    };
    let status_names: Vec<String> = statuses.entries().iter().map(|(n, _)| n.as_str().to_string()).collect();
    // Each candidate in each status, and then in every status at once, as a status's sort holds more than its names.
    for status in status_names.iter().map(Some).chain(core::iter::once(None)) {
        let in_status = status.map(|status| {
            LeanExpr::Equal(
                Box::new(LeanExpr::Read(ExprSlot::OneRecord, LeanField::status())),
                Box::new(LeanExpr::Lit(LeanLit::Status(status.clone()))),
            )
        });
        let when = |fact: LeanExpr| match &in_status {
            Some(in_status) => LeanExpr::implies(in_status.clone(), fact),
            None => fact,
        };
        for field in &rec.fields {
            if field.name == rec.status {
                continue;
            }
            if !focus_fields.is_empty() && !focus_fields.contains(field.name.as_str()) {
                continue;
            }
            let Ok(ty) = lower_type(&field.ty) else {
                continue;
            };
            let read = LeanExpr::Read(
                ExprSlot::OneRecord,
                LeanField {
                    name: field.name.as_str().to_string(),
                    ty,
                },
            );
            match ty {
                LeanTy::Bool => {
                    candidates.push(when(read.clone()));
                    candidates.push(when(LeanExpr::not(read)));
                }
                LeanTy::Int => {
                    candidates.push(when(LeanExpr::AtMost(
                        Box::new(LeanExpr::Lit(LeanLit::Int(0))),
                        Box::new(read.clone()),
                    )));
                    candidates.push(when(LeanExpr::LessThan(
                        Box::new(LeanExpr::Lit(LeanLit::Int(0))),
                        Box::new(read),
                    )));
                }
                LeanTy::Text => {
                    candidates.push(when(LeanExpr::not(LeanExpr::Equal(
                        Box::new(read),
                        Box::new(LeanExpr::Lit(LeanLit::Text(String::new()))),
                    ))));
                }
                LeanTy::Status | LeanTy::RecordId => {}
            }
        }
    }
    candidates
}

/// Fast proof-less satisfiability probe for Houdini helper discovery (untrusted; final proofs use full cvc5 + Rust + Lean).
fn probe_unsat(tools: &Tools, question: &LTerm) -> Result<bool, SolverFailure> {
    let smt = question_smt2_with_distinct(question);
    let mut input = String::from("(set-logic ALL)\n");
    input.push_str(&smt);
    input.push_str("(check-sat)\n");
    let args = [String::from("--lang=smt2"), String::from("--rlimit=200000")];
    let finished = run_with_input(&tools.cvc5, &args, &input)?;
    let first = finished.output.split_whitespace().next().unwrap_or_default();
    Ok(first == "unsat")
}

/// Houdini fixpoint: the maximal conjunction of status-implication helpers about `focus` fields that every action
/// on the record keeps, assuming `base_helper`.
fn inductive_candidates(
    tools: &Tools,
    rec: &Record,
    actions: &[LeanAction],
    focus: &BTreeSet<String>,
    base_helper: &LeanExpr,
) -> Result<Vec<LeanExpr>, SolverFailure> {
    let mut surviving = candidate_status_helpers(rec, focus);
    if surviving.is_empty() {
        return Ok(surviving);
    }
    // Step 1: filter by all FirstMove actions (in parallel)
    let first_moves: Vec<&LeanAction> = actions
        .iter()
        .filter(|a| matches!(a.start, LeanStart::FirstMove(_)))
        .collect();
    let first_results: Vec<Result<bool, SolverFailure>> = at_once(&surviving, |cand| {
        for act in &first_moves {
            if !probe_unsat(tools, &keeps_fact(cand, act))? {
                return Ok(false);
            }
        }
        Ok(true)
    });
    let mut kept = Vec::new();
    for (cand, res) in surviving.into_iter().zip(first_results) {
        if res? {
            kept.push(cand);
        }
    }
    surviving = kept;

    // Step 2: Houdini fixpoint over existing-record actions (in parallel per round)
    let existing_moves: Vec<&LeanAction> = actions
        .iter()
        .filter(|a| matches!(a.start, LeanStart::FromStatuses(_)))
        .collect();
    for _round in 0..12_usize {
        if surviving.is_empty() {
            break;
        }
        let assumed = LeanExpr::and(base_helper.clone(), conjoin_exprs(&surviving));
        let round_results: Vec<Result<bool, SolverFailure>> = at_once(&surviving, |cand| {
            for act in &existing_moves {
                let q = LTerm::Implies(
                    Box::new(LTerm::Conj(
                        Box::new(fact_about_moved(&assumed)),
                        Box::new(move_allowed(act)),
                    )),
                    Box::new(fact_about_after(act, cand)),
                );
                if !probe_unsat(tools, &q)? {
                    return Ok(false);
                }
            }
            Ok(true)
        });
        let mut next = Vec::new();
        let mut dropped = false;
        for (cand, res) in surviving.into_iter().zip(round_results) {
            if res? {
                next.push(cand);
            } else {
                dropped = true;
            }
        }
        surviving = next;
        if !dropped {
            break;
        }
    }
    Ok(surviving)
}

/// Discovers the maximal inductive conjunction of status-implication helpers, then greedily minimizes it to only
/// the helpers actually needed to prove `holds`.
fn synthesize_inductive_helper(
    tools: &Tools,
    rec: &Record,
    actions: &[LeanAction],
    holds: &LeanExpr,
    base_helper: &LeanExpr,
) -> Result<Option<Vec<LeanExpr>>, SolverFailure> {
    let mut focus = BTreeSet::new();
    referenced_fields(holds, &mut focus);
    let surviving = inductive_candidates(tools, rec, actions, &focus, base_helper)?;
    if surviving.is_empty() {
        return Ok(None);
    }

    // Check whether `holds ∧ base_helper ∧ surviving` is now inductive on all actions!
    let full_helper = LeanExpr::and(base_helper.clone(), conjoin_exprs(&surviving));
    let full_fact = LeanExpr::and(holds.clone(), full_helper);
    let check_all = at_once(actions, |act| probe_unsat(tools, &keeps_fact(&full_fact, act)));
    for res in check_all {
        if !res? {
            return Ok(None);
        }
    }

    // Step 3: Greedily minimize `surviving` so Lean `decide +kernel` proofs stay tiny and fast!
    let mut minimal = surviving;
    let mut idx = 0_usize;
    while idx < minimal.len() {
        let mut without = Vec::new();
        for (j, item) in minimal.iter().enumerate() {
            if j != idx {
                without.push(item.clone());
            }
        }
        let test_helper = if without.is_empty() {
            base_helper.clone()
        } else {
            LeanExpr::and(base_helper.clone(), conjoin_exprs(&without))
        };
        let test_fact = LeanExpr::and(holds.clone(), test_helper);
        let test_results = at_once(actions, |act| probe_unsat(tools, &keeps_fact(&test_fact, act)));
        let mut all_ok = true;
        for res in test_results {
            if !res? {
                all_ok = false;
                break;
            }
        }
        if all_ok {
            minimal = without;
        } else {
            idx = idx.saturating_add(1);
        }
    }
    Ok(Some(minimal))
}

// ---- Proof-language (.proof) → Lean Checker.Command emitter ----

struct ProofEmitter {
    names: BTreeMap<String, String>,
    defs: Vec<String>,
    seen: BTreeMap<String, String>,
    lets: BTreeMap<String, String>,
    ids: BTreeMap<String, usize>,
    visible: BTreeSet<String>,
    scopes: Vec<Vec<String>>,
    commands: Vec<String>,
    rule_names: BTreeSet<&'static str>,
}

impl ProofEmitter {
    fn new(question_text: &str) -> Result<(Self, String), String> {
        let sexps = read_sexps(question_text).map_err(|w| format!("question sexp error: {w:?}"))?;
        let mut canonical = String::new();
        let mut names = BTreeMap::new();
        for cmd in &sexps {
            write_sexp_canon(cmd, &mut canonical);
            canonical.push('\n');
            if let Sexp::List(items) = cmd {
                match items.as_slice() {
                    [Sexp::Word("declare-const"), Sexp::Word(name), _] => {
                        names.insert((*name).to_string(), (*name).to_string());
                    }
                    [Sexp::Word("declare-fun"), Sexp::Word(name), _, _] => {
                        names.insert((*name).to_string(), (*name).to_string());
                    }
                    _ => {}
                }
            }
        }
        let hash = sha256(canonical.as_bytes()).hex();
        let rule_names = RULES.iter().map(|r| r.name).collect();
        Ok((
            Self {
                names,
                defs: Vec::new(),
                seen: BTreeMap::new(),
                lets: BTreeMap::new(),
                ids: BTreeMap::new(),
                visible: BTreeSet::new(),
                scopes: Vec::new(),
                commands: Vec::new(),
                rule_names,
            },
            hash,
        ))
    }

    fn named(&mut self, written: String) -> String {
        if let Some(existing) = self.seen.get(&written) {
            return existing.clone();
        }
        let name = format!("t{}", self.defs.len());
        self.defs.push(format!("def {name} : Term := {written}"));
        self.seen.insert(written, name.clone());
        name
    }

    fn app(&mut self, head: &str, args: &[String]) -> String {
        self.named(format!("(.app {head} [{}])", args.join(", ")))
    }

    fn term(&mut self, sexp: &Sexp<'_>, scope: &mut Vec<(String, String)>) -> Result<String, String> {
        match sexp {
            Sexp::Word(word) => {
                if *word == "true" {
                    return Ok(String::from(".true_"));
                }
                if *word == "false" {
                    return Ok(String::from(".false_"));
                }
                if let Ok(n) = word.parse::<i128>() {
                    return Ok(format!("(.int ({n}))"));
                }
                for (bname, bvar) in scope.iter().rev() {
                    if bname == word {
                        return Ok(bvar.clone());
                    }
                }
                if let Some(let_term) = self.lets.get(*word) {
                    return Ok(let_term.clone());
                }
                if self.names.contains_key(*word) {
                    return Ok(self.app(&format!("(.symbol {})", lean_str(word)), &[]));
                }
                Err(format!("unknown symbol {word} in proof"))
            }
            Sexp::Quoted(_) => Err(String::from("unexpected quoted string in proof term")),
            Sexp::List(items) => match items.as_slice() {
                [Sexp::Word(quant @ ("forall" | "exists")), Sexp::List(binders), body] => {
                    let outer = scope.len();
                    let mut written_binders = Vec::new();
                    for b in binders {
                        let Sexp::List(pair) = b else {
                            return Err(String::from("malformed binder"));
                        };
                        let [Sexp::Word(vname), sort_sexp] = pair.as_slice() else {
                            return Err(String::from("malformed binder pair"));
                        };
                        let sort = sort_to_lean(sort_sexp)?;
                        let vterm = self.named(format!("(.var ⟨{}, {sort}⟩)", lean_str(vname)));
                        written_binders.push(format!("⟨{}, {sort}⟩", lean_str(vname)));
                        scope.push(((*vname).to_string(), vterm));
                    }
                    let body_term = self.term(body, scope)?;
                    scope.truncate(outer);
                    let q = if *quant == "forall" { ".forall_" } else { ".exists_" };
                    Ok(self.named(format!("(.quant {q} [{}] {body_term})", written_binders.join(", "))))
                }
                [Sexp::Word("var"), Sexp::Word(vname), sort_sexp] => {
                    let sort = sort_to_lean(sort_sexp)?;
                    Ok(self.named(format!("(.var ⟨{}, {sort}⟩)", lean_str(vname))))
                }
                [Sexp::Word("purify"), inner] => {
                    let t = self.term(inner, scope)?;
                    Ok(self.app(".purify", &[t]))
                }
                [Sexp::Word("witness"), inner, Sexp::Word(idx)] => {
                    let t = self.term(inner, scope)?;
                    Ok(self.named(format!("(.witness {t} {idx})")))
                }
                [Sexp::Word(head), args @ ..] => {
                    let mut lowered_args = Vec::new();
                    for a in args {
                        lowered_args.push(self.term(a, scope)?);
                    }
                    if *head == "-"
                        && let [single] = lowered_args.as_slice()
                    {
                        if let Some(num) = single.strip_prefix("(.int (").and_then(|s| s.strip_suffix("))"))
                            && !num.starts_with('-')
                        {
                            return Ok(format!("(.int (-{num}))"));
                        }
                        return Ok(self.app(".neg", lowered_args.as_slice()));
                    }
                    if let Some(op) = op_to_lean(head) {
                        return Ok(self.app(op, lowered_args.as_slice()));
                    }
                    if self.names.contains_key(*head) {
                        return Ok(self.app(&format!("(.symbol {})", lean_str(head)), lowered_args.as_slice()));
                    }
                    Err(format!("unknown head {head} in proof"))
                }
                _ => Err(String::from("malformed term list in proof")),
            },
        }
    }

    fn argument(&mut self, sexp: &Sexp<'_>) -> Result<String, String> {
        if let Sexp::List(items) = sexp
            && let [Sexp::Word("list"), rest @ ..] = items.as_slice()
        {
            let mut terms = Vec::new();
            let mut scope = Vec::new();
            for item in rest {
                terms.push(self.term(item, &mut scope)?);
            }
            return Ok(format!("(.list [{}])", terms.join(", ")));
        }
        let mut scope = Vec::new();
        self.term(sexp, &mut scope)
    }

    fn conclude(&mut self, name: &str) -> Result<(), String> {
        if !self.visible.insert(name.to_string()) {
            return Err(format!("repeated step name {name}"));
        }
        self.ids.insert(name.to_string(), self.commands.len());
        if let Some(top) = self.scopes.last_mut() {
            top.push(name.to_string());
        }
        Ok(())
    }

    fn premise(&self, sexp: &Sexp<'_>) -> Result<String, String> {
        let Sexp::Word(name) = sexp else {
            return Err(String::from("malformed premise"));
        };
        let id = self.ids.get(*name).copied().unwrap_or(1_000_000_000);
        Ok(id.to_string())
    }

    fn read_proof(&mut self, proof_text: &str, expected_hash: &str) -> Result<(), String> {
        let sexps = read_sexps(proof_text).map_err(|w| format!("proof sexp error: {w:?}"))?;
        let Some((first, rest)) = sexps.split_first() else {
            return Err(String::from("empty proof"));
        };
        let Sexp::List(header) = first else {
            return Err(String::from("malformed proof header"));
        };
        match header.as_slice() {
            [Sexp::Word("proves"), Sexp::Word(h)] if *h == expected_hash => {}
            _ => return Err(String::from("proof header hash mismatch")),
        }
        for cmd in rest {
            let Sexp::List(items) = cmd else {
                return Err(String::from("malformed proof command"));
            };
            let lean_cmd = match items.as_slice() {
                [Sexp::Word("let"), Sexp::Word(name), term_sexp] => {
                    let mut scope = Vec::new();
                    let t = self.term(term_sexp, &mut scope)?;
                    self.lets.insert((*name).to_string(), t.clone());
                    format!(".read {t}")
                }
                [Sexp::Word("assume"), Sexp::Word(name), fact_sexp] => {
                    let mut scope = Vec::new();
                    let t = self.term(fact_sexp, &mut scope)?;
                    self.conclude(name)?;
                    format!(".assume {t}")
                }
                [Sexp::Word("suppose"), Sexp::Word(name), fact_sexp] => {
                    let mut scope = Vec::new();
                    let t = self.term(fact_sexp, &mut scope)?;
                    self.scopes.push(Vec::new());
                    self.conclude(name)?;
                    format!(".suppose {t}")
                }
                [Sexp::Word("discharge"), Sexp::Word(name), prem_sexp] => {
                    let p = self.premise(prem_sexp)?;
                    if let Some(closed) = self.scopes.pop() {
                        for item in closed {
                            self.visible.remove(&item);
                        }
                    }
                    self.conclude(name)?;
                    format!(".discharge {p}")
                }
                [
                    Sexp::Word("step"),
                    Sexp::Word(name),
                    Sexp::Word(rule),
                    Sexp::List(prems),
                    Sexp::List(args),
                    stated @ ..,
                ] => {
                    if !self.rule_names.contains(*rule) {
                        return Err(format!("unknown rule {rule}"));
                    }
                    let mut p_ids = Vec::new();
                    for p in prems {
                        p_ids.push(self.premise(p)?);
                    }
                    let mut a_terms = Vec::new();
                    for a in args {
                        a_terms.push(self.argument(a)?);
                    }
                    let stated_lean = match stated {
                        [] => String::from("none"),
                        [s] => {
                            let mut scope = Vec::new();
                            format!("(some {})", self.term(s, &mut scope)?)
                        }
                        _ => return Err(String::from("extra trailing items in step")),
                    };
                    self.conclude(name)?;
                    format!(
                        ".step .{} [{}] [{}] {stated_lean}",
                        camel_rule(rule),
                        p_ids.join(", "),
                        a_terms.join(", ")
                    )
                }
                _ => return Err(String::from("unsupported proof command")),
            };
            self.commands.push(lean_cmd);
        }
        Ok(())
    }
}

fn write_sexp_canon(sexp: &Sexp<'_>, out: &mut String) {
    match sexp {
        Sexp::Word(w) => out.push_str(w),
        Sexp::Quoted(q) => {
            out.push('"');
            out.push_str(q);
            out.push('"');
        }
        Sexp::List(items) => {
            out.push('(');
            for (idx, item) in items.iter().enumerate() {
                if idx > 0 {
                    out.push(' ');
                }
                write_sexp_canon(item, out);
            }
            out.push(')');
        }
    }
}

fn sort_to_lean(sexp: &Sexp<'_>) -> Result<String, String> {
    match sexp {
        Sexp::Word("Bool") => Ok(String::from(".bool")),
        Sexp::Word("Int") => Ok(String::from(".int")),
        Sexp::Word(other) => Ok(format!("(.sort {})", lean_str(other))),
        Sexp::List(items) => match items.as_slice() {
            [Sexp::Word("Array"), k, v] => Ok(format!("(.map {} {})", sort_to_lean(k)?, sort_to_lean(v)?)),
            _ => Err(String::from("unsupported sort in proof")),
        },
        Sexp::Quoted(_) => Err(String::from("quoted sort in proof")),
    }
}

fn op_to_lean(head: &str) -> Option<&'static str> {
    match head {
        "not" => Some(".not"),
        "and" => Some(".and"),
        "or" => Some(".or"),
        "=>" => Some(".implies"),
        "xor" => Some(".xor"),
        "=" => Some(".eq"),
        "distinct" => Some(".distinct"),
        "ite" => Some(".ite"),
        "+" => Some(".add"),
        "-" => Some(".sub"),
        "*" => Some(".mul"),
        "<" => Some(".lt"),
        "<=" => Some(".le"),
        ">" => Some(".gt"),
        ">=" => Some(".ge"),
        "select" => Some(".select"),
        "store" => Some(".store"),
        _ => None,
    }
}

fn camel_rule(name: &str) -> String {
    let mut out = String::new();
    let mut upper = false;
    for ch in name.chars() {
        if ch == '-' || ch == '_' {
            upper = true;
        } else if upper {
            for u in ch.to_uppercase() {
                out.push(u);
            }
            upper = false;
        } else {
            out.push(ch);
        }
    }
    out
}

fn lean_str(s: &str) -> String {
    let mut out = String::from("\"");
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

fn lean_ident(name: &str) -> String {
    let mut out = String::new();
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    if out.is_empty() || out.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        format!("r_{out}")
    } else {
        out
    }
}

struct ProvedObligation {
    action_name: String,
    defs: Vec<String>,
    commands: Vec<String>,
    proof_bytes: usize,
}

enum LoweredRule {
    SingleRecord {
        record_type: String,
        holds: LeanExpr,
        helper: LeanExpr,
    },
    StepRule {
        record_type: String,
        holds: LeanExpr,
        of_new_record: LeanExpr,
    },
}

impl LoweredRule {
    fn lean_code(&self) -> String {
        match self {
            Self::SingleRecord {
                record_type,
                holds,
                helper,
            } => format!(
                "Translation.Rule.singleRecord {} {} {}",
                lean_str(record_type),
                holds.lean_code(),
                helper.lean_code()
            ),
            Self::StepRule {
                record_type,
                holds,
                of_new_record,
            } => format!(
                "Translation.Rule.stepRule {} {} {}",
                lean_str(record_type),
                holds.lean_code(),
                of_new_record.lean_code()
            ),
        }
    }

    fn question_expr_lean(&self, action_idx: usize) -> String {
        match self {
            Self::SingleRecord { holds, helper, .. } => format!(
                "Translation.keepsFact (.and {} {}) action_{action_idx}",
                holds.lean_code(),
                helper.lean_code()
            ),
            Self::StepRule {
                holds, of_new_record, ..
            } => format!(
                "Translation.keepsStepRule {} {} action_{action_idx}",
                holds.lean_code(),
                of_new_record.lean_code()
            ),
        }
    }
}

fn prove_question_and_emit(
    tools: &Tools,
    question: &LTerm,
    action_name: &str,
) -> Result<ProvedObligation, ExportError> {
    let smt2 = question_smt2_with_distinct(question);
    let mut terms = Terms::new();
    let parsed_q = read_question(&mut terms, &smt2).map_err(|w| ExportError::RustCheckerRefused(format!("{w:?}")))?;
    let hash = parsed_q.obligation.hex();
    let answer = ask_cvc5(tools, &smt2, CVC5_WORK).map_err(ExportError::Solver)?;
    let Answer::Unsat { proof } = answer else {
        return Err(ExportError::TranslateProof(format!(
            "cvc5 returned {answer:?} on action {action_name}"
        )));
    };
    let translated = translate(&proof, &hash).map_err(|w| ExportError::TranslateProof(format!("{w:?}")))?;
    // Verify immediately with Temper's fast Verus-proved Rust checker!
    let _accepted = check(&smt2, &translated, &[]).map_err(|r| ExportError::RustCheckerRefused(format!("{r:?}")))?;
    let (mut emitter, em_hash) = ProofEmitter::new(&smt2).map_err(ExportError::ProofToLean)?;
    emitter
        .read_proof(&translated, &em_hash)
        .map_err(ExportError::ProofToLean)?;
    Ok(ProvedObligation {
        action_name: action_name.to_string(),
        defs: emitter.defs,
        commands: emitter.commands,
        proof_bytes: translated.len(),
    })
}

/// Automatically compiles any Temper `.qnt` spec into a complete, standalone Lean 4 certificate,
/// verifying every proof with Temper's fast Rust checker along the way.
pub fn export_quint_to_lean(
    spec_path: &str,
    spec_text: &str,
    module_name: &str,
    tools: &Tools,
) -> Result<AppExportReport, ExportError> {
    export_bundle_files_to_lean(
        &[BundleFile {
            path: spec_path.to_string(),
            text: spec_text.to_string(),
        }],
        module_name,
        tools,
    )
}

/// Compiles a full Temper app bundle (`.qnt` spec plus any `.rs` module sources) into a standalone
/// Lean 4 certificate using the same destination-deadline ceiling as production admission.
pub fn export_bundle_files_to_lean(
    files: &[BundleFile],
    module_name: &str,
    tools: &Tools,
) -> Result<AppExportReport, ExportError> {
    let mut prepared: Vec<BundleFile> = Vec::with_capacity(files.len());
    for file in files {
        let text = if file.path.ends_with(".qnt") {
            match generate_marked_part(&file.text) {
                Ok(gen_text) => gen_text,
                Err(_) => file.text.clone(),
            }
        } else {
            file.text.clone()
        };
        prepared.push(BundleFile {
            path: file.path.clone(),
            text,
        });
    }
    let ceilings = Ceilings {
        destination_deadline: DESTINATION_DEADLINE_CEILING.value(),
    };
    let admitted = load(&prepared, &ceilings).map_err(|e| ExportError::Load(format!("{e:?}")))?;
    export_app_to_lean(&admitted.ir, module_name, tools)
}

/// Compiles raw Temper bundle bytes (exactly as handed to `temper-admission --bundle`) into a
/// standalone Lean 4 certificate.
pub fn export_bundle_bytes_to_lean(
    bundle: &[u8],
    module_name: &str,
    tools: &Tools,
) -> Result<AppExportReport, ExportError> {
    let admitted = admitted_as_given(bundle).map_err(ExportError::Load)?;
    export_app_to_lean(&admitted.ir, module_name, tools)
}

/// Compiles a validated `temper_ir::kinds::App` into a complete, standalone Lean 4 certificate.
pub fn export_app_to_lean(app: &App, module_name: &str, tools: &Tools) -> Result<AppExportReport, ExportError> {
    let mut lowered_actions: Vec<LeanAction> = Vec::new();
    let mut unsupported_records: BTreeMap<String, String> = BTreeMap::new();
    for action in &app.actions {
        match lower_action(app, action) {
            Ok(mut acts) => lowered_actions.append(&mut acts),
            Err(why) => {
                for record in written_records(action) {
                    unsupported_records.entry(record).or_insert_with(|| why.clone());
                }
            }
        }
    }

    let records_map: BTreeMap<String, &Record> = app.records.iter().map(|r| (r.name.as_str().to_string(), r)).collect();

    let mut lean = String::new();
    push_line(&mut lean, "import Link.Main");
    push_blank(&mut lean);
    push_line(&mut lean, "/-!");
    push_line(
        &mut lean,
        &format!("# Automatic Lean 4 certificate for `{module_name}`"),
    );
    push_blank(&mut lean);
    push_line(
        &mut lean,
        "Generated automatically by Temper (`proof-gate export-lean`) from the app's Quint spec.",
    );
    push_line(
        &mut lean,
        "Every proof below was produced by cvc5, verified by Temper's fast Rust checker, and is re-checked",
    );
    push_line(
        &mut lean,
        "here by Lean's own kernel (`decide +kernel`), chaining through `Link` and `Translation` to",
    );
    push_line(&mut lean, "`rule.HoldsOnEveryRun app` with no unproven steps.");
    push_line(&mut lean, "-/");
    push_blank(&mut lean);
    push_line(&mut lean, "set_option maxRecDepth 100000");
    push_line(&mut lean, "set_option maxHeartbeats 0");
    push_blank(&mut lean);
    push_line(&mut lean, &format!("namespace {module_name}"));
    push_blank(&mut lean);

    for (idx, act) in lowered_actions.iter().enumerate() {
        push_line(&mut lean, &format!("def action_{idx} : Translation.Action :="));
        push_line(&mut lean, &format!("  {}", act.lean_code()));
        push_blank(&mut lean);
    }
    let act_refs: Vec<String> = (0..lowered_actions.len()).map(|i| format!("action_{i}")).collect();
    push_line(&mut lean, "def app : Translation.App where");
    push_line(&mut lean, &format!("  actions := [{}]", act_refs.join(", ")));
    push_blank(&mut lean);

    let mut rule_reports = Vec::new();
    let mut proved_theorem_names = Vec::new();
    let mut total_obligations_proved = 0_usize;
    let mut total_proof_bytes = 0_usize;
    // What each record type is proved to keep, which a cross-record rule's helper facts start from.
    let mut proven_facts: BTreeMap<String, Vec<LeanExpr>> = BTreeMap::new();
    let (cross_rules, one_actor_rules): (Vec<_>, Vec<_>) = app
        .rules
        .iter()
        .partition(|rule| matches!(rule.form, RuleForm::CrossRecord { .. }));

    for rule in one_actor_rules.into_iter().chain(cross_rules) {
        let rname = rule.name.as_str().to_string();
        let rident = lean_ident(&rname);
        match &rule.form {
            RuleForm::SingleRecord { record, holds } => {
                let rec_name = record.as_str().to_string();
                if let Some(why) = unsupported_records.get(&rec_name) {
                    rule_reports.push(RuleExportReport {
                        name: rname,
                        kind: String::from("SingleRecord"),
                        status: RuleExportStatus::Unsupported { reason: why.clone() },
                    });
                    continue;
                }
                let Some(rec) = records_map.get(&rec_name).copied() else {
                    rule_reports.push(RuleExportReport {
                        name: rname,
                        kind: String::from("SingleRecord"),
                        status: RuleExportStatus::Unsupported {
                            reason: format!("unknown record {rec_name}"),
                        },
                    });
                    continue;
                };
                let ctx = LowerCtx {
                    records: records_map.clone(),
                    input_types: BTreeMap::new(),
                    default_record_slot: ExprSlot::OneRecord,
                    bound_rows: Vec::new(),
                    step_record: None,
                    opaque_view: None,
                };
                let holds_lean = match ctx.lower_expr(holds) {
                    Ok(e) => e,
                    Err(reason) => {
                        rule_reports.push(RuleExportReport {
                            name: rname,
                            kind: String::from("SingleRecord"),
                            status: RuleExportStatus::Unsupported { reason },
                        });
                        continue;
                    }
                };
                let mut base_helpers = Vec::new();
                let mut helper_err = None;
                for hf in &rule.helper_facts {
                    match ctx.lower_expr(&hf.holds) {
                        Ok(e) => base_helpers.push(e),
                        Err(e) => {
                            helper_err = Some(e);
                            break;
                        }
                    }
                }
                if let Some(reason) = helper_err {
                    rule_reports.push(RuleExportReport {
                        name: rname,
                        kind: String::from("SingleRecord"),
                        status: RuleExportStatus::Unsupported { reason },
                    });
                    continue;
                }
                let base_helper = conjoin_exprs(&base_helpers);
                let matching: Vec<(usize, &LeanAction)> = lowered_actions
                    .iter()
                    .enumerate()
                    .filter(|(_, a)| a.record_type == rec_name)
                    .collect();
                let matching_owned: Vec<LeanAction> = matching.iter().map(|(_, a)| (*a).clone()).collect();

                // First check if direct proof works without synthesizing extra helpers.
                let direct_fact = LeanExpr::and(holds_lean.clone(), base_helper.clone());
                let direct_probes = at_once(&matching, |(_, act)| probe_unsat(tools, &keeps_fact(&direct_fact, act)));
                let mut first_sat: Option<String> = None;
                for ((_, act), res) in matching.iter().zip(direct_probes) {
                    if !res.map_err(ExportError::Solver)? {
                        first_sat = Some(act.name.clone());
                        break;
                    }
                }

                let (final_helper, used_synth, helper_count) = if first_sat.is_none() {
                    (base_helper, false, base_helpers.len())
                } else {
                    match synthesize_inductive_helper(tools, rec, &matching_owned, &holds_lean, &base_helper)
                        .map_err(ExportError::Solver)?
                    {
                        Some(synth) => {
                            let cnt = synth.len();
                            let combined = if base_helpers.is_empty() {
                                conjoin_exprs(&synth)
                            } else {
                                LeanExpr::and(base_helper, conjoin_exprs(&synth))
                            };
                            (combined, true, cnt)
                        }
                        None => {
                            rule_reports.push(RuleExportReport {
                                name: rname,
                                kind: String::from("SingleRecord"),
                                status: RuleExportStatus::Counterexample {
                                    action: first_sat.unwrap_or_else(|| String::from("unknown")),
                                },
                            });
                            continue;
                        }
                    }
                };

                let lowered_rule = LoweredRule::SingleRecord {
                    record_type: rec_name.clone(),
                    holds: holds_lean.clone(),
                    helper: final_helper.clone(),
                };
                let full_fact = LeanExpr::and(holds_lean, final_helper);
                proven_facts.entry(rec_name).or_default().push(full_fact.clone());
                let proved_results = at_once(&matching, |(act_idx, act)| {
                    let q = keeps_fact(&full_fact, act);
                    prove_question_and_emit(tools, &q, &act.name).map(|ob| (*act_idx, ob))
                });
                let mut proved_obs = Vec::new();
                let mut fail_status: Option<RuleExportStatus> = None;
                for ((_, act), res) in matching.iter().zip(proved_results) {
                    match res {
                        Ok(pair) => proved_obs.push(pair),
                        Err(err) => {
                            fail_status = Some(RuleExportStatus::SolverDidNotProve {
                                action: act.name.clone(),
                                detail: format!("{err:?}"),
                            });
                            break;
                        }
                    }
                }
                if let Some(status) = fail_status {
                    rule_reports.push(RuleExportReport {
                        name: rname,
                        kind: String::from("SingleRecord"),
                        status,
                    });
                    continue;
                }
                let ob_count = proved_obs.len();
                let bytes: usize = proved_obs.iter().map(|(_, o)| o.proof_bytes).sum();
                total_obligations_proved = total_obligations_proved.saturating_add(ob_count);
                total_proof_bytes = total_proof_bytes.saturating_add(bytes);
                let proved_obs: Vec<(String, ProvedObligation)> = proved_obs
                    .into_iter()
                    .map(|(act_idx, ob)| (lowered_rule.question_expr_lean(act_idx), ob))
                    .collect();
                emit_rule_certificate(&mut lean, &rident, &lowered_rule.lean_code(), &proved_obs);
                proved_theorem_names.push(rident);
                rule_reports.push(RuleExportReport {
                    name: rname,
                    kind: String::from("SingleRecord"),
                    status: RuleExportStatus::Proven {
                        obligations: ob_count,
                        used_synthesized_helper: used_synth,
                        helper_count,
                        rust_checked: ob_count,
                    },
                });
            }
            RuleForm::Step { record, holds } => {
                let rec_name = record.as_str().to_string();
                if let Some(why) = unsupported_records.get(&rec_name) {
                    rule_reports.push(RuleExportReport {
                        name: rname,
                        kind: String::from("Step"),
                        status: RuleExportStatus::Unsupported { reason: why.clone() },
                    });
                    continue;
                }
                let Some((bound_key, inner_holds)) = unwrap_step_holds(record, holds) else {
                    rule_reports.push(RuleExportReport {
                        name: rname,
                        kind: String::from("Step"),
                        status: RuleExportStatus::Unsupported {
                            reason: String::from("step rule shape is not per-record before/after"),
                        },
                    });
                    continue;
                };
                let ctx = LowerCtx {
                    records: records_map.clone(),
                    input_types: BTreeMap::new(),
                    default_record_slot: ExprSlot::Before,
                    bound_rows: [(false, ExprSlot::Before), (true, ExprSlot::After)]
                        .into_iter()
                        .map(|(next, slot)| BoundRow {
                            next,
                            record: rec_name.clone(),
                            key: bound_key.to_string(),
                            slot,
                        })
                        .collect(),
                    step_record: Some(rec_name.clone()),
                    opaque_view: None,
                };
                let holds_lean = match ctx.lower_expr(inner_holds) {
                    Ok(e) => e,
                    Err(reason) => {
                        rule_reports.push(RuleExportReport {
                            name: rname,
                            kind: String::from("Step"),
                            status: RuleExportStatus::Unsupported { reason },
                        });
                        continue;
                    }
                };
                let of_new = LeanExpr::Lit(LeanLit::Bool(true));
                let matching: Vec<(usize, &LeanAction)> = lowered_actions
                    .iter()
                    .enumerate()
                    .filter(|(_, a)| a.record_type == rec_name)
                    .collect();
                let lowered_rule = LoweredRule::StepRule {
                    record_type: rec_name,
                    holds: holds_lean.clone(),
                    of_new_record: of_new.clone(),
                };
                let mut proved_obs = Vec::new();
                let mut fail_status: Option<RuleExportStatus> = None;
                for (act_idx, act) in &matching {
                    let q = keeps_step_rule(&holds_lean, &of_new, act);
                    match prove_question_and_emit(tools, &q, &act.name) {
                        Ok(ob) => proved_obs.push((*act_idx, ob)),
                        Err(err) => {
                            fail_status = Some(RuleExportStatus::SolverDidNotProve {
                                action: act.name.clone(),
                                detail: format!("{err:?}"),
                            });
                            break;
                        }
                    }
                }
                if let Some(status) = fail_status {
                    rule_reports.push(RuleExportReport {
                        name: rname,
                        kind: String::from("Step"),
                        status,
                    });
                    continue;
                }
                let ob_count = proved_obs.len();
                let bytes: usize = proved_obs.iter().map(|(_, o)| o.proof_bytes).sum();
                total_obligations_proved = total_obligations_proved.saturating_add(ob_count);
                total_proof_bytes = total_proof_bytes.saturating_add(bytes);
                let proved_obs: Vec<(String, ProvedObligation)> = proved_obs
                    .into_iter()
                    .map(|(act_idx, ob)| (lowered_rule.question_expr_lean(act_idx), ob))
                    .collect();
                emit_rule_certificate(&mut lean, &rident, &lowered_rule.lean_code(), &proved_obs);
                proved_theorem_names.push(rident);
                rule_reports.push(RuleExportReport {
                    name: rname,
                    kind: String::from("Step"),
                    status: RuleExportStatus::Proven {
                        obligations: ob_count,
                        used_synthesized_helper: false,
                        helper_count: 0,
                        rust_checked: ob_count,
                    },
                });
            }
            RuleForm::CrossRecord { holds } => {
                let status = match cross_record_rule(
                    tools,
                    &records_map,
                    &lowered_actions,
                    &unsupported_records,
                    &proven_facts,
                    holds,
                )? {
                    Ok((rule_code, proved_obs, helper_count)) => {
                        let ob_count = proved_obs.len();
                        let bytes: usize = proved_obs.iter().map(|(_, o)| o.proof_bytes).sum();
                        total_obligations_proved = total_obligations_proved.saturating_add(ob_count);
                        total_proof_bytes = total_proof_bytes.saturating_add(bytes);
                        emit_rule_certificate(&mut lean, &rident, &rule_code, &proved_obs);
                        proved_theorem_names.push(rident);
                        RuleExportStatus::Proven {
                            obligations: ob_count,
                            used_synthesized_helper: helper_count > 0,
                            helper_count,
                            rust_checked: ob_count,
                        }
                    }
                    Err(status) => status,
                };
                rule_reports.push(RuleExportReport {
                    name: rname,
                    kind: String::from("CrossRecord"),
                    status,
                });
            }
            RuleForm::Liveness { .. } | RuleForm::RecordLiveness { .. } => {
                rule_reports.push(RuleExportReport {
                    name: rname,
                    kind: String::from("Liveness"),
                    status: RuleExportStatus::Unsupported {
                        reason: String::from("liveness outline lowering is not yet wired"),
                    },
                });
            }
            RuleForm::Policy { .. } => {
                rule_reports.push(RuleExportReport {
                    name: rname,
                    kind: String::from("Policy"),
                    status: RuleExportStatus::Unsupported {
                        reason: String::from("policy rules are checked by the Cedar differential check"),
                    },
                });
            }
        }
    }

    rule_reports.sort_by_key(|report| app.rules.iter().position(|rule| rule.name.as_str() == report.name));
    push_line(&mut lean, &format!("end {module_name}"));
    push_blank(&mut lean);
    for thm in &proved_theorem_names {
        push_line(&mut lean, &format!("#print axioms {module_name}.{thm}"));
    }

    Ok(AppExportReport {
        module_name: module_name.to_string(),
        lean_source: lean,
        rules: rule_reports,
        total_obligations_proved,
        total_proof_bytes,
    })
}

fn emit_rule_certificate(lean: &mut String, rident: &str, rule_code: &str, obligations: &[(String, ProvedObligation)]) {
    push_line(lean, &format!("def rule_{rident} : Translation.Rule :="));
    push_line(lean, &format!("  {rule_code}"));
    push_blank(lean);
    push_line(lean, &format!("namespace Cert_{rident}"));
    push_blank(lean);
    for (q_idx, (question, ob)) in obligations.iter().enumerate() {
        push_line(lean, &format!("-- Action `{}`", ob.action_name));
        push_line(lean, &format!("def q{q_idx} : Translation.Question :="));
        push_line(lean, &format!("  {question}"));
        push_blank(lean);
        push_line(lean, &format!("namespace Q{q_idx}"));
        push_line(lean, "open Checker");
        push_blank(lean);
        for d in &ob.defs {
            push_line(lean, d);
        }
        push_blank(lean);
        push_line(lean, "def commands : List Command := [");
        for (c_idx, cmd) in ob.commands.iter().enumerate() {
            let comma = if c_idx.saturating_add(1) < ob.commands.len() {
                ","
            } else {
                ""
            };
            push_line(lean, &format!("  {cmd}{comma}"));
        }
        push_line(lean, "]");
        push_blank(lean);
        push_line(lean, &format!("theorem printed : Link.printQuestion q{q_idx} ="));
        push_line(
            lean,
            &format!("    some (Link.signatureOf (Link.leaves q{q_idx}), Link.print q{q_idx}) := by"),
        );
        push_line(
            lean,
            &format!("  have h : Link.namesAreGood (Link.leaves q{q_idx}) = true := by decide +kernel"),
        );
        push_line(lean, "  simp [Link.printQuestion, h]");
        push_blank(lean);
        push_line(
            lean,
            &format!("theorem accepted : Checker.accepts (Link.signatureOf (Link.leaves q{q_idx})) []"),
        );
        push_line(
            lean,
            &format!(
                "    (Link.distinctLiterals (Link.leaves q{q_idx}) ++ [.not (Link.print q{q_idx})]) commands = true := by"
            ),
        );
        push_line(lean, "  decide +kernel");
        push_blank(lean);
        push_line(lean, &format!("end Q{q_idx}"));
        push_blank(lean);
    }
    push_line(lean, &format!("end Cert_{rident}"));
    push_blank(lean);

    let q_list: Vec<String> = (0..obligations.len()).map(|i| format!("Cert_{rident}.q{i}")).collect();
    push_line(
        lean,
        &format!("theorem {rident} : rule_{rident}.HoldsOnEveryRun app :="),
    );
    push_line(
        lean,
        &format!(
            "  Link.accepted_proofs_with_distinct_mean_the_rule_holds (questions := [{}]) rfl (by",
            q_list.join(", ")
        ),
    );
    push_line(lean, "    intro q hq");
    push_line(lean, "    simp only [List.mem_cons, List.not_mem_nil, or_false] at hq");
    if obligations.is_empty() {
        push_line(lean, "    exact False.elim hq)");
    } else if obligations.len() == 1 {
        push_line(lean, "    subst hq");
        push_line(
            lean,
            &format!("    exact ⟨_, _, _, Cert_{rident}.Q0.printed, Cert_{rident}.Q0.accepted⟩)"),
        );
    } else {
        let rfls: Vec<&str> = (0..obligations.len()).map(|_| "rfl").collect();
        push_line(lean, &format!("    rcases hq with {}", rfls.join(" | ")));
        for q_idx in 0..obligations.len() {
            push_line(
                lean,
                &format!("    · exact ⟨_, _, _, Cert_{rident}.Q{q_idx}.printed, Cert_{rident}.Q{q_idx}.accepted⟩"),
            );
        }
        push_line(lean, "  )");
    }
    push_blank(lean);
}
