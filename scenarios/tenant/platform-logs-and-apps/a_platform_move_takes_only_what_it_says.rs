//! covers = ["S-LOG-11"]
//! route = "dst"
//!
//! Each move of a platform log takes what it says it takes, once, and refuses the rest by name, leaving its log as it
//! was. A binding is made once, so what it was stays what it is. Its keys are a set of at least one whole key, and its
//! claim's position a position. Text must have something in it. An erased person reads as gone and can't be erased
//! again. An app's edges add up: a second importer leaves the first in place, and an app already gone can't import.
use super::load::{LOOK_STEPS, Shown};
use super::script::{
    Script, Stop, bind_input, get, input, key_version, keys, number, pair_input, person, rotate_input,
    scripted_then_under_faults, text, the_platform, user,
};
use crate::Ending;
use std::collections::BTreeSet;
use temper_kernel::platform::{IssuerAudience, PlatformAction, PlatformRefusal, Value, app_value, field};
use temper_sim::Options;

fn refused_as(
    script: &mut Script,
    log: &str,
    action: PlatformAction,
    keys: Vec<(String, Value)>,
    wanted: fn(&PlatformRefusal) -> bool,
) -> Result<(), Stop> {
    let reason = script.refused(log, &the_platform(), action, keys)?;
    if wanted(&reason) {
        Ok(())
    } else {
        Err(Stop::Said(format!("{} was refused for {reason:?}", action.word())))
    }
}

fn is_bad_input(reason: &PlatformRefusal) -> bool {
    matches!(reason, PlatformRefusal::BadInput { .. })
}

fn script(script: &mut Script) -> Result<(), Stop> {
    let tenant = script.tenant("acme")?;
    let log = tenant.log.clone();
    let fresh = IssuerAudience {
        issuer: "https://acme.example/fresh".to_owned(),
        audience: "records".to_owned(),
    };

    // A binding is made once, and what it was stays what it is.
    let reason = script.refused(
        &log,
        &the_platform(),
        PlatformAction::BindIssuer,
        bind_input(&tenant.people, 3, false, true, 0),
    )?;
    if reason != PlatformRefusal::AlreadyRecorded {
        return Err(Stop::Said(format!(
            "a second binding of a pair was refused for {reason:?}"
        )));
    }
    let bound = script.found(
        &log,
        &the_platform(),
        PlatformAction::ReadBinding,
        pair_input(&tenant.people),
    )?;
    if get(&bound, field::KEYS).ok().and_then(key_version) != Some(1)
        || get(&bound, field::SIGNS_PEOPLE_IN)? != &Value::Bool(true)
    {
        return Err(Stop::Said(format!(
            "a refused second binding changed the first: {bound:?}"
        )));
    }

    // What a binding is made of.
    let with = |keys_held: Value, claim: Value| {
        input([
            (field::ISSUER, text(&fresh.issuer)),
            (field::AUDIENCE, text(&fresh.audience)),
            (field::KEYS, keys_held),
            (field::SIGNS_PEOPLE_IN, Value::Bool(true)),
            (field::MANAGES_APPS, Value::Bool(false)),
            (field::CLAIM_POSITION, claim),
        ])
    };
    let negative = Value::Int(temper_kernel::platform::Int::from_i128(-1));
    refused_as(
        script,
        &log,
        PlatformAction::BindIssuer,
        with(keys(1), negative),
        is_bad_input,
    )?;
    refused_as(
        script,
        &log,
        PlatformAction::BindIssuer,
        with(Value::List(vec![]), number(0)),
        is_bad_input,
    )?;
    let Value::List(whole) = keys(1) else {
        return Err("a key set is a list".into());
    };
    let Some(Value::Record(mut key)) = whole.first().cloned() else {
        return Err("a key set holds a key".into());
    };
    key.remove(&super::script::name("y"));
    let part_of_a_key = Value::List(vec![Value::Record(key)]);
    refused_as(
        script,
        &log,
        PlatformAction::BindIssuer,
        with(part_of_a_key, number(0)),
        is_bad_input,
    )?;
    let mut rotated = rotate_input(&tenant.people, 2);
    rotated.retain(|(key, _)| key != field::KEYS);
    rotated.push((field::KEYS.to_owned(), Value::List(vec![])));
    refused_as(script, &log, PlatformAction::RotateKeys, rotated, is_bad_input)?;
    for blank in ["", " ", "\t \n"] {
        let blank_issuer = input([
            (field::ISSUER, text(blank)),
            (field::AUDIENCE, text("records")),
            (field::KEYS, keys(1)),
            (field::SIGNS_PEOPLE_IN, Value::Bool(true)),
            (field::MANAGES_APPS, Value::Bool(false)),
            (field::CLAIM_POSITION, number(0)),
        ]);
        refused_as(script, &log, PlatformAction::BindIssuer, blank_issuer, is_bad_input)?;
    }

    // An erased person reads as gone, and is erased once.
    let identity = input([(field::USER, user("ann")), (field::ISSUER, text(&tenant.people.issuer))]);
    script.applied(&log, &the_platform(), PlatformAction::RecordIdentity, identity)?;
    let again = input([
        (field::USER, user("ann")),
        (field::ISSUER, text("https://another.example")),
    ]);
    refused_as(script, &log, PlatformAction::RecordIdentity, again, |reason| {
        *reason == PlatformRefusal::AlreadyRecorded
    })?;
    let erase = || input([(field::USER, user("ann"))]);
    script.applied(&log, &the_platform(), PlatformAction::EraseUser, erase())?;
    refused_as(script, &log, PlatformAction::ReadIdentity, erase(), |reason| {
        *reason == PlatformRefusal::Gone
    })?;
    refused_as(script, &log, PlatformAction::EraseUser, erase(), |reason| {
        *reason == PlatformRefusal::Gone
    })?;

    // An app's edges add up, and an app that is gone imports nothing.
    let bob = person("bob", &tenant.people);
    let (imported, _) = script.app(&tenant, &bob, "imported")?;
    let (first, _) = script.app(&tenant, &bob, "first")?;
    let (second, _) = script.app(&tenant, &bob, "second")?;
    let (gone, _) = script.app(&tenant, &bob, "gone")?;
    let edge = |importer| {
        input([
            (field::APP, app_value(imported)),
            (field::IMPORTER, app_value(importer)),
        ])
    };
    script.applied(&log, &the_platform(), PlatformAction::RecordImport, edge(first))?;
    script.applied(&log, &the_platform(), PlatformAction::RecordImport, edge(second))?;
    let read = input([(field::APP, app_value(imported))]);
    let held = script.found(&log, &the_platform(), PlatformAction::ReadApp, read)?;
    let Value::List(edges) = get(&held, field::IMPORTED_BY)? else {
        return Err(Stop::Said(format!("an app's edges read as {held:?}")));
    };
    let edges: BTreeSet<&Value> = edges.iter().collect();
    if !edges.contains(&app_value(first)) || !edges.contains(&app_value(second)) {
        return Err(Stop::Said(format!(
            "two apps import this one, and its edges read {edges:?}"
        )));
    }
    script.applied(
        &log,
        &the_platform(),
        PlatformAction::DeleteApp,
        input([(field::APP, app_value(gone))]),
    )?;
    refused_as(script, &log, PlatformAction::RecordImport, edge(gone), |reason| {
        *reason == PlatformRefusal::Gone
    })?;
    Ok(())
}

fn options() -> Options {
    Options {
        steps: LOOK_STEPS,
        ..Options::default()
    }
}

fn enough(shown: &Shown) -> Result<(), String> {
    if shown.bound == 0 {
        Err("no binding was answered".to_owned())
    } else {
        Ok(())
    }
}

pub fn run(seed: u64) -> Ending {
    scripted_then_under_faults(seed, script, options, enough)
}
