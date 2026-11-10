//! covers = ["S-POLICY-09", "S-EVOLVE-01"]
//! route = "dst"
//!
//! Who may deploy an app is who owns it now: its owners are whoever holds an ownership grant on its control actor's log
//! (S-POLICY-09), and no one else, whoever made it. The person who made the app gives another person ownership, and that
//! person takes the maker's. Then the new owner's deploy goes through, and the maker's is refused, as her grant and her
//! moves already are.
use super::world::{Cast, Stop, World, goes, parcels_bundle, ran, shown};
use crate::Ending;

fn grant(world: &mut World, cast: &Cast, by: &str, path: &str, subject: &str) -> Result<(), Stop> {
    let body = format!(r#"{{"subject":"{subject}","ownership":true}}"#);
    let request = world.post(&cast.path(path), Some(by), &body);
    goes(&world.http(&request)?, &format!("{path} of {subject}'s ownership"))
}

fn script(world: &mut World, cast: &Cast) -> Result<(), Stop> {
    // Cara has made something, so a grant can name her.
    let request = world.post("/apps", Some(&cast.cara), r#"{"readable_name":"cara-first"}"#);
    goes(&world.http(&request)?, "cara's own app")?;
    grant(world, cast, &cast.ann, "/grants", "subject-cara")?;
    grant(world, cast, &cast.cara, "/grants/take", "subject-ann")?;

    let bundles = cast.path("/bundles");
    let by_the_maker = world.post(&bundles, Some(&cast.ann), &parcels_bundle());
    let answer = world.http(&by_the_maker)?;
    if answer.status != 403 {
        return Err(format!(
            "ann made the app and her ownership was taken, and her deploy answered {}",
            shown(&answer)
        )
        .into());
    }
    let by_the_owner = world.post(&bundles, Some(&cast.cara), &parcels_bundle());
    goes(&world.http(&by_the_owner)?, "cara's deploy, an owner by grant")
}

pub fn run(seed: u64) -> Ending {
    ran(seed, |world| {
        let cast = world.cast(seed)?;
        script(world, &cast)
    })
}
