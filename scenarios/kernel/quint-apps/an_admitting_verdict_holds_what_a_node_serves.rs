//! covers = ["S-TENANT-05"]
//! route = "dst"
//!
//! A verdict is all a node has to go by, so what it serves comes from the verdict that lets it (S-EVOLVE-08). The gate's
//! record of a bundle it admits holds that bundle's IR, and the record read back from its text still does, and a node
//! holding those bytes runs the app under the seed's faults. A verdict that admits nothing holds nothing to serve.
use temper_check::gate::verdict_on;
use temper_check::loader::generate_marked_part;
use temper_ir::verdict_record::VerdictRecord;

use super::running::{COMMITS_IN_A_RUN, STEPS, Sample, committed_at_least, ended, holding_stored_under_faults};
use super::texts::COUNTER;
use crate::Ending;

/// An app with no rule and no module, which is what the gate admits today.
const NOTES: Sample = Sample {
    path: "notes.qnt",
    text: r#"
module note_record {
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
"#,
    modules: &[],
    leaves_its_marked_part: true,
    permits_every_move: false,
};

/// What the gate says of this app's text, as what reads a verdict's file finds it.
fn verdict_as_read(text: &str) -> Result<VerdictRecord, String> {
    let written = generate_marked_part(text).map_err(|why| format!("the generator refused an app: {why:?}"))?;
    let record = verdict_on(written.as_bytes(), Vec::new());
    let text = record.text().map_err(|why| format!("a verdict has no text: {why:?}"))?;
    VerdictRecord::read(&text).ok_or_else(|| String::from("a verdict's text does not read"))
}

fn served_from_its_verdict() -> Result<Vec<u8>, String> {
    if verdict_as_read(COUNTER.text)?.stored.is_some() {
        return Err(String::from("a verdict that admits nothing holds something to serve"));
    }
    let verdict = verdict_as_read(NOTES.text)?;
    if !verdict.is_admitting() {
        return Err(format!(
            "the gate did not admit an app with no rule: {:?}",
            verdict.refused_at
        ));
    }
    verdict
        .stored
        .ok_or_else(|| String::from("a verdict that admits a bundle holds nothing to serve"))
}

pub fn run(seed: u64) -> Ending {
    let stored = match served_from_its_verdict() {
        Ok(stored) => stored,
        Err(why) => return Ending::failed(String::new(), why),
    };
    let (sim, run, failure) = match holding_stored_under_faults(seed, NOTES, STEPS, &stored) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    ended(&sim, failure, committed_at_least(&run.checks, COMMITS_IN_A_RUN))
}
