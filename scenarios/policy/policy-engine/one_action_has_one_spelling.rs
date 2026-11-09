//! covers = ["S-AUTH-05"]
//! route = "dst"
//!
//! L2-121, L2-109: `Action::"X"` and `Action::"Type.X"` were two actions, and a name parsed again skipped the
//! binding of its parameters. An action has its one id from the IR. Under it a permit lets a move through and a
//! forbid stops it, and each other way to write it is no action at all, which no statement can let through. Its
//! input reaches a statement only under its own typed key, through its closed schema, so a name carries no
//! parameter, and a request whose keys don't bind is refused.
use super::judge::{Asked, Ends, run_moves, shuffled};
use super::twins::{ALICE, LABEL, NOTE, Named, TAG, TwinApp, action_name, actor_of, caller, open, request_of};
use crate::Ending;
use temper_ir::values::{Int, Name, Value};
use temper_sim::{Options, Schedule};

const RECORD: Named<'static> = (NOTE, "n0");
/// The action with no statement against it, and the one a forbid stops.
const STAMP: &str = "Stamp";
const BANNED: &str = "Banned";

/// A move by Alice on the record, under whatever name this is.
fn move_named(action: &str, input: Vec<(String, Value)>, ends: Ends) -> Asked {
    Asked {
        actor: actor_of(RECORD),
        request: request_of(RECORD.1, action, &caller(ALICE), input),
        ends,
    }
}

fn tagged(input: Vec<(&str, Value)>, ends: Ends) -> Asked {
    let input = input.into_iter().map(|(key, value)| (key.to_owned(), value)).collect();
    move_named(&action_name(NOTE, TAG), input, ends)
}

/// Each other way to write this kind's action that a name can hold.
fn other_spellings(kind: &str) -> Vec<String> {
    vec![
        kind.to_owned(),
        format!("{NOTE}_{kind}"),
        format!("{}{kind}", NOTE.to_ascii_lowercase()),
        format!("{NOTE}{kind}").to_ascii_uppercase(),
        format!("{NOTE}{kind}_"),
        format!("{NOTE}_{NOTE}{kind}"),
        format!("Action_{NOTE}{kind}"),
    ]
}

pub fn run(seed: u64) -> Ending {
    let mut rng = Schedule::stream(seed, "one_action_has_one_spelling");
    let ok = || Value::Text("ok".to_owned());
    let mut moves = vec![
        move_named(&action_name(NOTE, STAMP), vec![], Ends::Applied),
        move_named(&action_name(NOTE, BANNED), vec![], Ends::PolicyRefused),
        tagged(vec![(LABEL, ok())], Ends::Applied),
        tagged(vec![(LABEL, Value::Text("no".to_owned()))], Ends::PolicyRefused),
        tagged(vec![], Ends::BadInput),
        tagged(vec![(LABEL, Value::Int(Int::from_i128(1)))], Ends::BadInput),
        tagged(vec![(LABEL, ok()), ("label2", ok())], Ends::BadInput),
        tagged(vec![(LABEL, ok()), ("role", ok())], Ends::BadInput),
    ];
    for spelled in other_spellings(STAMP).iter().chain(&other_spellings(BANNED)) {
        moves.push(move_named(spelled, vec![], Ends::Undeclared));
    }
    let with_its_type = format!("{NOTE}.{}", action_name(NOTE, STAMP));
    if Name::parse(&with_its_type).is_ok() {
        return Ending::failed(String::new(), format!("{with_its_type} can be an action's name"));
    }
    let opens = [open(RECORD, &mut rng)];
    let walk = shuffled(moves.clone(), &mut rng);
    run_moves::<TwinApp>(seed, Options::default(), &opens, moves, &walk)
}
