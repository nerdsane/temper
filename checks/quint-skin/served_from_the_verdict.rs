//! What a node serves is what the verdict that lets it load holds, read with the IR crate's one decoder (S-IR-01,
//! S-EVOLVE-08). `checks/49-one-loader` and `checks/49-bundle-hash` each build this beside their fixtures, against
//! the one loader and admission: a node reads a verdict from its text, and what that holds must read back through
//! `from_ir_bytes`, the decoder a node's `read_stored` calls, as exactly the `App` the one loader made. Only that
//! decoder and the skin's lowering build an `App` (`checks/quint-skin/powers_inside.rs`), and nothing a node serves
//! from links the skin (`checks/quint-skin/one_loader_graph.rs`), so this is the only way a node has to an app.

use temper_admission::gate::verdict_on;
use temper_check::loader::{BundleFile, generate_marked_part, load};
use temper_check::loader_checks::Ceilings;
use temper_ir::encoding::from_ir_bytes;
use temper_ir::kinds::App;
use temper_ir::limits::{DepthLeft, RECURSION};
use temper_ir::verdict_record::VerdictRecord;

/// An app with no rule and no module, which is what the install checks take today, with its marked part still to write.
const ADMITTED_TODAY: &str = r#"module note_record {
  import temper.* from "./temper"

  type NoteId = Id
  type Phase = Open | Closed
  type Row = { phase: Phase, says: str }
  type Msg = NoMsgs
  type Ask = NoAsks
  type WriteIn = { says: str }

  pure val record: RecordDecl = { name: "Note", status: "phase" }
  pure val moves: List[MoveDecl[Phase]] = [
    { name: "write", from: FirstMove },
    { name: "amend", from: Statuses([Open]) },
  ]

  pure def write_guard(i: WriteIn, c: Ctx): bool = true
  pure def write_apply(i: WriteIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { phase: Open, says: i.says }, follow: [] }
  pure def amend_guard(t: Row, i: WriteIn, c: Ctx): bool = true
  pure def amend_apply(t: Row, i: WriteIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, says: i.says }, follow: [] }
  // temper:generated begin
  // temper:generated end
}

module notes {
  import temper.* from "./temper"
  import note_record as note_record

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Note", moves: ["write", "amend"] }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
"#;

/// What is wrong with what a node finds in the verdict that lets it load an app: each line one thing.
pub fn served_is_what_the_loader_made(ceilings: &Ceilings) -> Vec<String> {
    let text = match generate_marked_part(ADMITTED_TODAY) {
        Ok(text) => text,
        Err(refusal) => return vec![format!("an app the gate admits has no marked part to write: {refusal:?}")],
    };
    let bundle = [BundleFile {
        path: "notes.qnt".to_string(),
        text: text.clone(),
    }];
    let made = match load(&bundle, ceilings) {
        Ok(admitted) => admitted.ir,
        Err(refusal) => return vec![format!("the loader refuses an app the gate admits: {refusal:?}")],
    };
    let written = verdict_on(text.as_bytes(), Vec::new());
    let Some(verdict) = written.text().ok().as_deref().and_then(VerdictRecord::read) else {
        return vec!["a verdict that admits an app does not read back from its text".to_string()];
    };
    if !verdict.is_admitting() {
        return vec![format!(
            "the gate refuses an app with no rule and no module, so nothing here reads what a node serves: {:?}",
            verdict.refused_at
        )];
    }
    let Some(stored) = &verdict.stored else {
        return vec!["the verdict that admits an app holds nothing for a node to serve".to_string()];
    };
    match from_ir_bytes::<App>(stored, DepthLeft::of(RECURSION)) {
        Ok(read) if read == made => Vec::new(),
        Ok(_) => vec!["what an admitting verdict holds reads, through the IR's one decoder, as another app than the loader made".to_string()],
        Err(why) => vec![format!("what an admitting verdict holds does not read through the IR's one decoder: {why:?}")],
    }
}
