//! Ethos and Logos on an app's stored proofs. `judge_rules` is the real thing that proves an app, and the store it fills
//! keeps each proof as the checker reads it, in the one proof language, which neither of them reads. So each question is
//! put to the pinned cvc5 again, which writes the same proof each run, and what it wrote counts only if it translates to
//! the very proof the store holds. Every proof in the store has to be found that way, and then both must accept what
//! the solver wrote, since the small checker accepted it. A proof one of them refuses fails the checks.

use std::collections::BTreeSet;

use temper_admission::proof_budget::ProofStore;
use temper_admission::rules::{judge_rules, questions_of};
use temper_admission::solvers::{Answer, Tools, ask_cvc5, ethos_accepts, logos_accepts, translate};
use temper_check::checker::text::read_question;
use temper_check::obligation::Asking;
use temper_ir::kinds::App;
use temper_ir::limits::CVC5_WORK;
use temper_step::terms::Terms;

/// Every stored proof of the tree's apps, and what became of them.
#[derive(Debug, Default)]
pub struct ProofTally {
    pub stored: u64,
    pub judged: u64,
    pub broken: Vec<String>,
}

fn proofs_in(store_text: &str) -> u64 {
    let heads = store_text.lines().filter(|line| line.starts_with("proof "));
    u64::try_from(heads.count()).unwrap_or(u64::MAX)
}

pub fn stored_proofs_through_the_judges(
    file: &str,
    app: &App,
    tools: &Tools,
    tally: &mut ProofTally,
) -> Result<(), String> {
    let mut store = ProofStore::default();
    judge_rules(app, tools, &mut store).map_err(|why| format!("{file}: the gate's rule step stopped: {why:?}"))?;
    let stored = store.text();
    let held = proofs_in(&stored);
    tally.stored = tally.stored.saturating_add(held);
    let mut judged = BTreeSet::new();
    for (of_the_rule, _) in questions_of(app, Asking::OnePerRule) {
        for question in &of_the_rule.questions {
            let mut terms = Terms::new();
            let Ok(read) = read_question(&mut terms, question) else {
                continue;
            };
            let hash = read.obligation.hex();
            let answer = ask_cvc5(tools, question, CVC5_WORK).map_err(|why| format!("{file}: cvc5: {why:?}"))?;
            let Answer::Unsat { proof } = answer else {
                continue;
            };
            let Ok(translated) = translate(&proof, &hash) else {
                continue;
            };
            if !stored.contains(&translated) || !judged.insert(hash.clone()) {
                continue;
            }
            let scratch_name = format!("stored-{}", &hash[..16.min(hash.len())]);
            let ethos = ethos_accepts(tools, &proof, &scratch_name).map_err(|why| format!("Ethos: {why:?}"))?;
            let logos = logos_accepts(tools, &proof, &scratch_name).map_err(|why| format!("Logos: {why:?}"))?;
            if !ethos || !logos {
                tally.broken.push(format!(
                    "{file}, {}: the small checker accepted a proof that Ethos (accepts: {ethos}) and Logos (accepts: {logos}) did not both accept",
                    of_the_rule.rule
                ));
            }
        }
    }
    let judged = u64::try_from(judged.len()).unwrap_or(u64::MAX);
    tally.judged = tally.judged.saturating_add(judged);
    if judged != held {
        tally.broken.push(format!(
            "{file}: the store holds {held} proofs, and only {judged} of them went to Ethos and Logos"
        ));
    }
    Ok(())
}
