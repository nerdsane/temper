//! What `checks/49-module-proofs` and `checks/49-module-build` share: a contract, the real tools, and a real small app.

use std::path::Path;

use temper_admission::modules::{ModuleBuilder, ModuleToolPaths};
use temper_check::gate::{ReviewAsk, Reviewer};
use temper_check::loader::{BundleFile, generate_marked_part};
use temper_ir::hash::sha256;
use temper_ir::kinds::module::{ModuleContract, ModuleForm};
use temper_ir::values::{Name, Type};
use temper_ir::verdict_record::ReviewAnswer;

pub fn name(text: &str) -> Name {
    Name::parse(text).expect("a name in these fixtures is a name")
}

pub fn pure_contract(called: &str, source: &str, input: Type, answer: Type) -> ModuleContract {
    ModuleContract {
        name: name(called),
        source_hash: sha256(source.as_bytes()).0.to_vec(),
        form: ModuleForm::Pure,
        input,
        answer,
        constraints: Vec::new(),
    }
}

/// The directory a tool's file is in, `.` for a bare name, which is where what runs beside it is: as admission has it
/// from the search path that found the tool.
fn directory_of(file: &str) -> String {
    match Path::new(file).parent() {
        Some(directory) if !directory.as_os_str().is_empty() => directory.to_string_lossy().into_owned(),
        _ => ".".to_owned(),
    }
}

/// Where a run's tools are, as its script found them.
#[derive(Clone, Debug)]
pub struct Found {
    pub verus: String,
    pub rustc: String,
    pub macros: String,
    pub built: String,
    /// What compiles a built module for a node.
    pub module_compile: String,
}

impl Found {
    /// The real builder over a store of this name.
    pub fn builder(&self, store: &str) -> ModuleBuilder {
        ModuleBuilder {
            tools: ModuleToolPaths {
                verus_macros: self.macros.clone(),
                ..ModuleToolPaths::beside(
                    (&self.verus, &directory_of(&self.verus)),
                    (&self.rustc, &directory_of(&self.rustc)),
                    &self.module_compile,
                )
            },
            store: format!("{}/stores/{store}", self.built),
            artefacts: format!("{}/artefacts/{store}", self.built),
            compiled: Default::default(),
            given: Default::default(),
        }
    }
}

/// A reviewer that passes each module, so that what a run shows here is what the deterministic steps did.
pub struct PassesAll;

impl Reviewer for PassesAll {
    fn version(&self) -> String {
        "stand-in 1".to_string()
    }
    fn review(&mut self, _: &ReviewAsk<'_>) -> Option<ReviewAnswer> {
        Some(ReviewAnswer::Pass)
    }
}

/// A small real app that takes a module's answer into a record, whose guard and rules a fixture writes.
fn app_text(guard: &str, rule: &str, contract_constraints: &str, more: &str, source: &str) -> String {
    let hash = sha256(source.as_bytes()).hex();
    let text = format!(
        r#"
module score_record {{
  import temper.* from "./temper"

  type ScoreId = Id
  type Phase = Open | Closed
  type Row = {{ phase: Phase, score: int }}
  type Msg = NoMsgs
  type Ask = NoAsks
  type TakeIn = {{ score: int }}

  pure val record: RecordDecl = {{ name: "Score", status: "phase" }}
  pure val moves: List[MoveDecl[Phase]] = [
    {{ name: "take", from: FirstMove }},
    {{ name: "again", from: Statuses([Open]) }},
  ]

  pure def take_guard(i: TakeIn, c: Ctx): bool = {guard}
  pure def take_apply(i: TakeIn, c: Ctx): Move[Row, Do, Msg, Ask] = {{ next: {{ phase: Open, score: i.score }}, follow: [] }}
  pure def again_guard(t: Row, i: TakeIn, c: Ctx): bool = {guard}
  pure def again_apply(t: Row, i: TakeIn, c: Ctx): Move[Row, Do, Msg, Ask] = {{ next: {{ ...t, score: i.score }}, follow: [] }}
  {rule}
  // temper:generated begin
  // temper:generated end
}}

module scores {{
  import temper.* from "./temper"
  import score_record as score_record

  type ScoreIn = {{ says: str }}
  type ScoreOut = int
  {more}
  pure val modules: List[ModuleDecl] = [
    {{ name: "scorer", source_hash: "{hash}", form: PureModule, input: "ScoreIn", answer: "ScoreOut", constraints: [{contract_constraints}] }},
  ]
  pure val statements: List[Statement] = [
    {{ decide: Permit, who: CallerPerson, what: MovesOf({{ record: "Score", moves: ["take", "again"] }}), when: Always }},
  ]
  // temper:generated begin
  // temper:generated end
}}
"#
    );
    generate_marked_part(&text).expect("the generator takes this fixture")
}

/// The files of that app with this module source beside its spec.
pub fn app_files(guard: &str, rule: &str, constraints: &str, more: &str, source: &str) -> Vec<BundleFile> {
    vec![
        BundleFile {
            path: "scores.qnt".to_string(),
            text: app_text(guard, rule, constraints, more, source),
        },
        BundleFile {
            path: "scorer.rs".to_string(),
            text: source.to_string(),
        },
    ]
}
