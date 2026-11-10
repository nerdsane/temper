//! covers = ["S-VERIFY-03", "S-VERIFY-01"]
//! route = "dst"
//!
//! A bundle the gate refuses tells whoever proposed it what to do instead, where its refusal has one thing to suggest: a
//! rule that counts records outside the closed forms hears to keep a count by message or read it from an index. The
//! author hears it through the one route, whether the proposal only checks or asks for a deploy, under the seed's faults
//! too, and such a proposal leaves the app as it was. A refusal with nothing to suggest suggests nothing.
use super::world::{Holds, Stop, Work, World, goes, json_of, ran, shown, text_at};
use crate::Ending;
use temper_api::ApiAnswer;
use temper_check::loader::generate_marked_part;
use temper_check::loader_checks::Problem;

/// One record, and a rule that counts its rows through a map, which is none of the closed forms.
const COUNTS_OUTSIDE_THE_FORMS: &str = r#"
module parcel_record {
  import temper.* from "./temper"

  type ParcelId = Id
  type Phase = | Open
  type Row = { phase: Phase }
  type Msg = NoMsgs
  type Ask = NoAsks

  pure val record: RecordDecl = { name: "Parcel", status: "phase" }
  pure val moves: List[MoveDecl[Phase]] = [
    { name: "make", from: FirstMove },
  ]

  pure def make_guard(i: NoInput, c: Ctx): bool = true
  pure def make_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { phase: Open }, follow: [] }
  // temper:generated begin
  // temper:generated end
}

module parcels {
  import temper.* from "./temper"
  import parcel_record as parcel_record

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Parcel", moves: ["make"] }), when: Always },
  ]
  val counted: bool = rule(
    parcel_record::parcel_record_rows.keys().map(id => id).size() >= 0,
    "There are never fewer than no parcels.",
  )
  // temper:generated begin
  // temper:generated end
}
"#;

/// What a proposal with nothing to suggest brings: no spec at all.
const NO_SPEC: &str = "module broken { this is no spec";

fn counted_spec() -> Result<String, Stop> {
    generate_marked_part(COUNTS_OUTSIDE_THE_FORMS)
        .map_err(|why| format!("the generator should write this spec's marked part: {why:?}").into())
}

/// What the loader's checks suggest for a count, as their own type says it, and not a copy of it.
fn suggested() -> Result<&'static str, Stop> {
    Problem::CountOutsideTheAggregateForms
        .suggestion()
        .ok_or_else(|| "a refused count should have something to suggest".into())
}

fn check_only(world: &World, path: &str, credential: &str, bundle: &str) -> temper_api::ApiRequest {
    let mut request = world.get(&format!("{path}?check_only=true"), Some(credential));
    request.method = "POST".to_owned();
    request.body = bundle.as_bytes().to_vec();
    request
}

/// That a proposal's whole answer holds what to do instead, and which rule it was refused for.
fn says_what_instead(answer: &ApiAnswer, suggestion: &str, field: &str, what: &str) -> Result<(), String> {
    let said = text_at(answer, field).unwrap_or_default();
    if said.contains(suggestion) && said.contains("counted") {
        return Ok(());
    }
    Err(format!(
        "{what} should say what to do instead, {suggestion:?}, and got {}",
        shown(answer)
    ))
}

/// A proposal under the seed's faults: refused in the same words, under this field, or an outage that says nothing.
fn refused_in_words(suggestion: &'static str, field: &'static str) -> Holds {
    Box::new(move |answer| {
        let code = text_at(answer, "code");
        if matches!(code.as_deref(), Some("unavailable" | "admission_unknown")) {
            return Ok(());
        }
        says_what_instead(answer, suggestion, field, "a refused proposal under faults")
    })
}

fn script(world: &mut World, seed: u64) -> Result<(), Stop> {
    let suggestion = suggested()?;
    let cast = world.cast(seed)?;
    let bundles = cast.path("/bundles");
    let counted = counted_spec()?;
    let before = world.commits_of_app(&cast.app);

    let request = check_only(world, &bundles, &cast.ann, &counted);
    let answer = world.http(&request)?;
    goes(&answer, "a check of what the gate refuses, which is an answer")?;
    says_what_instead(&answer, suggestion, "refused_at", "a check of a refused count")?;
    if world.commits_of_app(&cast.app) != before {
        return Err("a check journaled something".into());
    }

    let request = check_only(world, &bundles, &cast.ann, NO_SPEC);
    let answer = world.http(&request)?;
    goes(&answer, "a check of no spec")?;
    if json_of(&answer).is_none() || text_at(&answer, "refused_at").is_none_or(|said| said.contains(suggestion)) {
        return Err(format!("no spec is refused with nothing to suggest, and got {}", shown(&answer)).into());
    }

    let request = world.post(&bundles, Some(&cast.ann), &counted);
    let answer = world.http(&request)?;
    if text_at(&answer, "code").as_deref() != Some("refused_by_admission") {
        return Err(format!(
            "a proposal of a refused count is refused by admission, and got {}",
            shown(&answer)
        )
        .into());
    }
    says_what_instead(&answer, suggestion, "why", "a proposal of a refused count")?;

    let mut work = Vec::new();
    for _ in 0..8 {
        work.push(Work {
            request: world.post(&bundles, Some(&cast.ann), &counted),
            holds: refused_in_words(suggestion, "why"),
        });
        work.push(Work {
            request: check_only(world, &bundles, &cast.ann, &counted),
            holds: refused_in_words(suggestion, "refused_at"),
        });
    }
    world.under_faults(work)?;

    // None of that moved a pointer, so the app's first version is still its first.
    world.deploy(&cast)
}

pub fn run(seed: u64) -> Ending {
    ran(seed, |world| script(world, seed))
}
