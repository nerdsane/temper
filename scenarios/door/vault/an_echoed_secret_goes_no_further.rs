//! covers = ["S-DOOR-02"]
//! route = "dst"
//!
//! A far side can send a key back, as an echo service does, in plain text or in any common encoding, in a body or in
//! a redirect the door does not follow. What the door gives back holds none of it, however the door gets there, so
//! no answer, commit or module ever carries it. A redaction by exact substring lets the encoded echoes pass, which is
//! what upstream's does.
use super::world::{API_ADDRESS, Canary, Going, KEY_HANDLE, Run, get, name, person, run_with};
use crate::Ending;
use temper_sim::outside::Answer;

fn scenario(run: &mut Run) -> Going<()> {
    let tenant = run.tenant("acme")?;
    let app = run.app(&tenant, "records")?;
    let key = Canary::drawn(&mut run.rng, "echo");
    run.never_lets_out(&key);
    let written = run.write_key(&person("ann", &tenant.people), &app, (None, KEY_HANDLE), 0, &key)?;
    let secret = run.opens_as(&written, KEY_HANDLE, &key)?;

    let api = name("api");
    let forms: Vec<(String, String)> = key
        .forms()
        .map(|(how, form)| (how.to_owned(), String::from_utf8_lossy(form).into_owned()))
        .collect();
    let mut gave_back = 0;
    for (at, (_, form)) in forms.iter().enumerate() {
        let path = format!("echo{at}");
        let target = format!("/v1/{path}");
        run.outside.answer(
            API_ADDRESS,
            &target,
            Answer::plain(200, &format!("you sent {form}, thanks")),
        );
        gave_back += usize::from(run.with_key(&get(&api, &path, &[]), &secret)?.is_some());
        run.outside
            .answer(API_ADDRESS, &target, Answer::plain(401, &format!("{form} is no good")));
        gave_back += usize::from(run.with_key(&get(&api, &path, &[]), &secret)?.is_some());
        let not_followed = Answer {
            status: 300,
            location: Some(format!("/v1/choose?token={form}")),
            body: String::new(),
            declared_length: None,
        };
        run.outside.answer(API_ADDRESS, &target, not_followed);
        gave_back += usize::from(run.with_key(&get(&api, &path, &[]), &secret)?.is_some());
    }
    super::world::holds(gave_back > 0, || {
        "no echo came back in any go: nothing tested".to_owned()
    })?;
    run.look_at_everything()
}

pub fn run(seed: u64) -> Ending {
    run_with(seed, scenario)
}
