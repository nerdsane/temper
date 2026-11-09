//! covers = ["S-AUTH-02"]
//! route = "dst"
//!
//! The mark that a binding manages apps is what lets an agent verified against it act for a person in the moves
//! that make, change and delete an app, and it needs its own audience, so a token of the same issuer on the
//! records audience can't. Without the mark, delete-app is refused with the data keys intact. A person needs no
//! such mark, and a platform credential makes and changes no app, whoever it names. A pair bound to one app is good
//! for that app and no more, so neither its person nor its agent makes or changes an app, whatever its marks say.
use super::world::{
    Claims, Issuer, Marks, Stop, Tenant, World, door_of, ended, in_a_world, input, keys_of, pair_of, presenting, text,
    user, with_faults,
};
use crate::Ending;
use temper_kernel::caller::{CallerDoor, VerifiedCaller};
use temper_kernel::platform::{AppId, PlatformAction, PlatformMachine, PlatformReply, app_value, field};

const ANN: &str = "subject-ann-dd55";

fn refused(
    world: &mut World<PlatformMachine>,
    tenant: &Tenant,
    who: &VerifiedCaller,
    action: PlatformAction,
    asked: Vec<(String, temper_kernel::platform::Value)>,
    what: &str,
) -> Result<(), Stop> {
    let before = world.log_of(&tenant.log)?.len();
    match world.by(&tenant.log, who, action, asked)? {
        PlatformReply::Refused { .. } => {}
        other => return Err(format!("{what} should have been refused, and got {other:?}").into()),
    }
    if world.log_of(&tenant.log)?.len() == before {
        Ok(())
    } else {
        Err(format!("{what} was refused and added to the log").into())
    }
}

fn verify_of(
    world: &mut World<PlatformMachine>,
    door: &CallerDoor,
    issuer: &Issuer,
    claims: &Claims,
    who: &str,
) -> Result<VerifiedCaller, Stop> {
    world.verified(door, &presenting(&issuer.signed(claims)), who)
}

fn delete_input(app: AppId) -> Vec<(String, temper_kernel::platform::Value)> {
    input([(field::APP, app_value(app))])
}

fn script(world: &mut World<PlatformMachine>, door: &CallerDoor, seed: u64) -> Result<(), Stop> {
    let tenant = world.tenant()?;
    let site = Issuer::drawn(seed, "https://acme.example/site", 1);
    // One issuer: people on one audience, a program for them on a second marked to manage apps, and a run's token
    // on a third, with neither mark, so only the mark tells the last two apart.
    world.bind(&tenant, &site, "records", Marks::PEOPLE)?;
    world.bind(&tenant, &site, "apps", Marks::APPS)?;
    world.bind(&tenant, &site, "uploads", Marks::NONE)?;
    let operator = Issuer::drawn(seed, "https://operator.example/", 1);
    world.platform_issuer(&operator)?;
    let now = world.now_ms();
    let verify = |world: &mut World<PlatformMachine>, claims: &Claims, who: &str| {
        world.verified(door, &presenting(&site.signed(claims)), who)
    };
    let ann = verify(world, &Claims::of("records", ANN, now), "ann")?;
    let managing = verify(
        world,
        &Claims::of("apps", ANN, now).by_program("control"),
        "control, for ann",
    )?;
    let plain = verify(
        world,
        &Claims::of("uploads", ANN, now).by_program("uploader"),
        "an upload's token, for ann",
    )?;
    let on_records = verify(
        world,
        &Claims::of("records", ANN, now).by_program("run"),
        "a run's token, for ann",
    )?;
    let platform = world.verified(
        door,
        &presenting(&operator.signed(&Claims::of("platform", "operator", now))),
        "the operator",
    )?;

    let name_of = |readable: &str| input([(field::READABLE_NAME, text(readable))]);

    // An agent with no mark makes nothing, and neither does the platform, whoever it names.
    refused(
        world,
        &tenant,
        &plain,
        PlatformAction::CreateApp,
        name_of("no_a"),
        "create-app by an unmarked agent",
    )?;
    refused(
        world,
        &tenant,
        &on_records,
        PlatformAction::CreateApp,
        name_of("no_b"),
        "create-app on the records audience",
    )?;
    refused(
        world,
        &tenant,
        &platform,
        PlatformAction::CreateApp,
        name_of("no_c"),
        "create-app by the platform",
    )?;
    let naming = input([
        (field::READABLE_NAME, text("no_d")),
        (field::INSTALLING_OWNER, user(ann.principal.id())),
    ]);
    refused(
        world,
        &tenant,
        &platform,
        PlatformAction::CreateApp,
        naming,
        "create-app by the platform, naming ann",
    )?;

    // A person makes one, and an agent under the mark makes one for that person.
    let hers = world.app_by(&tenant, &ann, "hers")?;
    let by_control = world.app_by(&tenant, &managing, "by_control")?;

    // An agent with no mark changes and deletes nothing, with the data keys intact.
    let rename = input([(field::APP, app_value(hers)), (field::READABLE_NAME, text("no_e"))]);
    refused(
        world,
        &tenant,
        &plain,
        PlatformAction::RenameApp,
        rename.clone(),
        "rename by an unmarked agent",
    )?;
    refused(
        world,
        &tenant,
        &platform,
        PlatformAction::RenameApp,
        rename,
        "rename by the platform",
    )?;
    for (who, what) in [(&plain, "an upload's token"), (&on_records, "a run's token")] {
        let asked = delete_input(hers);
        refused(
            world,
            &tenant,
            who,
            PlatformAction::DeleteApp,
            asked,
            &format!("delete-app by {what}"),
        )?;
    }
    for commit in world.log_of(&tenant.log)? {
        let (_, destroyed) = keys_of(&commit)?;
        if !destroyed.is_empty() {
            return Err(format!("a refused delete left these keys destroyed: {destroyed:?}").into());
        }
    }

    // A pair bound to one app makes no app and changes none, whatever its marks say, and whoever is behind it.
    let to_one_app = Issuer::drawn(seed, "https://acme.example/one-app", 1);
    let claim = world.claim(&tenant, &pair_of(&to_one_app, "apps"))?;
    let both = Marks {
        people: true,
        apps: true,
    };
    let mut asked = world.bind_input(&to_one_app, "apps", both, claim);
    asked.push((field::APP.to_owned(), app_value(hers)));
    world.platform(&tenant.log, PlatformAction::BindIssuer, asked)?;
    let of_one_app = [
        (Claims::of("apps", ANN, now), "ann under a pair of one app"),
        (
            Claims::of("apps", ANN, now).by_program("control"),
            "an agent under a pair of one app",
        ),
    ];
    for (claims, what) in &of_one_app {
        let who = verify_of(world, door, &to_one_app, claims, what)?;
        refused(
            world,
            &tenant,
            &who,
            PlatformAction::CreateApp,
            name_of("no_f"),
            &format!("create-app by {what}"),
        )?;
        let rename = input([(field::APP, app_value(hers)), (field::READABLE_NAME, text("no_g"))]);
        refused(
            world,
            &tenant,
            &who,
            PlatformAction::RenameApp,
            rename,
            &format!("rename by {what}"),
        )?;
        refused(
            world,
            &tenant,
            &who,
            PlatformAction::DeleteApp,
            delete_input(hers),
            &format!("delete-app by {what}"),
        )?;
    }
    for commit in world.log_of(&tenant.log)? {
        let (_, destroyed) = keys_of(&commit)?;
        if !destroyed.is_empty() {
            return Err(format!("a refused delete under a pair of one app destroyed {destroyed:?}").into());
        }
    }

    // Under the mark, the same person's agent deletes it, and the keys go.
    let PlatformReply::Applied { position, .. } =
        world.by(&tenant.log, &managing, PlatformAction::DeleteApp, delete_input(hers))?
    else {
        return Err("delete-app by an agent for its owner, under the mark, was refused".into());
    };
    let commits = world.log_of(&tenant.log)?;
    let Some(deleted) = commits.iter().find(|commit| commit.position == position) else {
        return Err("the log holds no delete at the position its answer named".into());
    };
    if keys_of(deleted)?.1.is_empty() {
        return Err("a delete destroyed no key".into());
    }

    // The platform may delete, as S-TENANT-09 says, though it makes and changes nothing.
    let PlatformReply::Applied { .. } = world.by(
        &tenant.log,
        &platform,
        PlatformAction::DeleteApp,
        delete_input(by_control),
    )?
    else {
        return Err("delete-app by a verified platform credential was refused".into());
    };
    world.under_faults_with(&tenant, &ann)?;
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let door = door_of(seed);
    let mut traces = vec![];
    let went = in_a_world::<PlatformMachine, _>(seed, with_faults(), &mut traces, |world| script(world, &door, seed));
    ended(&traces, went)
}
