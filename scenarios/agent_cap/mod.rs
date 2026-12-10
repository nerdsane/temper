//! A credential says the roles it may move by, where its binding requires it (S-AUTH-08, decision 134 narrowed; task
//! t-v2-credential-caps-agent-moves, focus-temper-v2, a Forum post, a Forum post, a Forum post
//! and a Forum post). An agent acting for a person holds that person's roles (decision 134), so a pass limited to
//! some of them must be capped by its credential. The platform sets a binding's cap, whole
//! (`POST /tenants/<id>/issuers/cap`): that one is required, and the roles a credential may claim, a list kept apart
//! from its agent kinds; and reads both back (`GET /tenants/<id>/issuers/binding`). On a binding that requires a cap every
//! credential, a person's or an agent's, says the claim `only_roles`, a list of roles on the binding's list, the empty
//! list among them. One without it, one naming a role off the list, and any claim on a binding that requires none are
//! refused `cap_claim`; one of another shape is refused `malformed`, as any malformed claim. For a capped caller a
//! permit counts only through a role it claims and its person holds, or for an agent's kind its binding lists
//! (a Forum post): a permit to a caller's kind, to an imported app, to a group or to the owners never does.
//! Forbids apply as always, and its reads are its subject's.
//!
//! The run installs two apps through the front, with the seed's faults held, and the faults then begin: the crew
//! (`apps::crew`), whose person starts a counter, whose bump the role `bumper` makes and whose stop `stopper` makes, and
//! whose counters the role `watcher` reads, a role that names no move; and the plain counter (`apps::plain`), with no
//! roles, whose start is permitted to a person and to an agent of the kind `fixer`, and whose bump to a person and to any
//! agent acting for one. The platform binds one issuer to the
//! first tenant for three audiences of its own, each listing the kind `fixer`: hires, whose credentials, given to a
//! program, are agents for their subject; its people's, which sign that same subject in as a person; and runs, bound to
//! the plain counter alone, with neither sign-in mark, so each of its credentials is an agent too. What the run holds,
//! as callers at the fronts see them (a move asked by `POST /api/authorize`, which the record's actor decides as it
//! would decide the move, committing nothing, but for a crew bump and runs, whose moves are made):
//! - with no cap required, a credential of hires claiming `only_roles` is refused `cap_claim`, and one with no claim is
//!   let in;
//! - the platform gives the subject `watcher` and `bumper` in the crew, and the tenant's person starts a counter;
//! - the platform requires a cap of hires, listing `watcher`, `bumper` and `stopper`, and reads both back; then an agent
//!   with no claim, one claiming `ghost`, which the list doesn't hold, and one claiming the text `all` are refused;
//! - an agent claiming `watcher` may neither bump nor stop, and reads the counter; one claiming no role may not bump;
//!   one claiming `bumper` and `stopper` may bump and may not stop, its subject holding no `stopper`; a bump made
//!   by one claiming `watcher` is refused, and by one claiming `bumper` and `stopper` is made;
//! - the platform gives the subject `stopper`, and the same claim may then stop;
//! - in the plain counter an agent claiming no role may start, by its kind's permit, and one claiming the kind
//!   `stranger`, which hires doesn't list, may not;
//! - the platform requires a cap of its people's audience, listing `bumper`: the subject as a person with no claim, or
//!   claiming `watcher`, is refused; claiming no role it may not bump, and claiming `bumper` it may;
//! - the platform requires a cap of runs, listing no role: a run's credential claiming none starts a plain counter, by
//!   its kind's permit, and is refused a crew counter, its binding being the plain counter's; a hire claiming no
//!   role may not bump that counter, by the permit to any agent, which no capped caller counts, and the tenant's
//!   uncapped person may; one claiming `owner`,
//!   which the empty list doesn't hold, and one with no claim are refused `cap_claim`.
//!
//! A node's door answers a binding's read, and decides a move under the grants it last heard, from what it heard for up
//! to `GRANTS_ASK_AGAIN` on its own clock (decisions 178 and 200), so after each cap is set and after each grant the run
//! lets that window and twice the widest skew pass, under the faults while they are on, before it asks again.
//!
//! Each request is sent again while it is told 503 or nothing, `ATTEMPTS` times under the faults; one that is still not
//! ended there is sent again `ATTEMPTS` times more once the faults stop (`Sim::quiet`), and must end there: an answer
//! that ends a request is judged at once, faults or not. An authorize told 200 with a move decided at no position breaks
//! the run (`front::undecided`, task t-v2-authorize-200-with-nothing-decided).
//!
//! check = "an_agent_moves_only_by_the_roles_it_was_hired_for"
//! covers = ["S-AUTH-08"]
//! route = "dst"

use p256::ecdsa::signature::Signer;
use p256::ecdsa::{Signature, SigningKey};
use temper_api::ApiAnswer;
use temper_ir::limits::GRANTS_ASK_AGAIN;
use temper_sim::{Failure, Schedule, WIDEST_SKEW_MS};

use crate::client::To;
use crate::suite::apps::{self, Place, move_path};
use crate::suite::caller::{Claims, Issuer};
use crate::suite::front;
use crate::suite::storm::{AUDIENCE, Made, Run, person_of};
use crate::{Ending, Entry};

pub const SCENARIOS: &[Entry] = &[Entry {
    name: "an_agent_moves_only_by_the_roles_it_was_hired_for",
    run: an_agent_moves_only_by_the_roles_it_was_hired_for,
}];

/// The issuer, a program outside v2 that signs its credentials, and the audiences its pairs are bound for: hires, its
/// people's, and runs.
const AGENTS_ISSUER: &str = "https://hires.example/";
const AGENTS_AUDIENCE: &str = "hires";
const PEOPLE_AUDIENCE: &str = "hires-people";
const RUNS_AUDIENCE: &str = "runs";
/// The program a credential of hires is given to, which makes each holder an agent acting for its subject (S-AUTH-01).
const AGENTS_PROGRAM: &str = "hired-runner";
/// The one kind every binding lists, and one none does.
const FIXER: &str = "fixer";
const STRANGER: &str = "stranger";
/// The person every credential is for, as the issuer knows them.
const SUBJECT: &str = "hirer";
/// How many times a request is sent while it is not ended, under the faults and again once quiet.
const ATTEMPTS: usize = 8;
/// How long a credential the issuer signs is good for, in seconds: the issuer's own choice, outside v2.
const CREDENTIAL_LIFE_S: u64 = 3_600;
/// What a refusal of a credential's cap claim is called, and of a credential used on an app its binding isn't for.
const CAP_CLAIM: &str = r#""cap_claim""#;
/// What a credential whose cap claim is no list of names is refused: it makes no presentation, as any malformed claim.
const MALFORMED: &str = r#""malformed""#;
const BOUND_ELSEWHERE: &str = r#""bound_to_another_app""#;
const ALLOWED: &str = r#""allowed":true"#;
const NOT_ALLOWED: &str = r#""allowed":false"#;
/// What a move the policy refuses is answered.
const REFUSED_BY_POLICY: &str = r#""not_allowed""#;

pub fn an_agent_moves_only_by_the_roles_it_was_hired_for(seed: u64) -> Ending {
    let apps = apps::crew().and_then(|crew| Ok(vec![("crew", crew), ("plain", apps::plain()?)]));
    let mut run = match apps
        .map_err(|why| Ending::failed(String::new(), why))
        .and_then(|apps| Run::start_set_up_before_the_faults(seed, apps))
    {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let judged = held(&mut run);
    run.ended(judged.err())
}

/// What a credential claims of its cap: nothing, a text, which is no cap's shape, or a list of roles.
#[derive(Clone)]
enum Cap {
    None,
    Text(&'static str),
    Only(&'static [&'static str]),
}

impl Cap {
    /// The claim as its credential's JSON holds it, with the comma before it, or nothing.
    fn claim(&self) -> String {
        match self {
            Self::None => String::new(),
            Self::Text(text) => format!(r#","only_roles":"{text}""#),
            Self::Only(roles) => format!(r#","only_roles":{}"#, listed(roles)),
        }
    }

    fn said(&self) -> String {
        match self {
            Self::None => "no cap claim".to_owned(),
            Self::Text(text) => format!("the claim {text:?}"),
            Self::Only(roles) => format!("the claim {}", listed(roles)),
        }
    }
}

/// What a credential of the issuer says: the audience it is for, whether it is given to a program, the kind it claims,
/// if any, and its cap.
#[derive(Clone)]
struct Pass {
    audience: &'static str,
    program: bool,
    kind: Option<&'static str>,
    cap: Cap,
}

impl Pass {
    /// An agent of hires, of the kind `fixer`.
    fn hired(cap: Cap) -> Self {
        Self {
            audience: AGENTS_AUDIENCE,
            program: true,
            kind: Some(FIXER),
            cap,
        }
    }

    /// The subject as a person, on its people's audience.
    fn person(cap: Cap) -> Self {
        Self {
            audience: PEOPLE_AUDIENCE,
            program: false,
            kind: None,
            cap,
        }
    }

    /// A run's agent, of the kind `fixer`, on runs.
    fn run(cap: Cap) -> Self {
        Self {
            audience: RUNS_AUDIENCE,
            program: false,
            kind: Some(FIXER),
            cap,
        }
    }

    fn said(&self) -> String {
        format!("a credential of {} with {}", self.audience, self.cap.said())
    }
}

/// Who signs a request: the platform, the tenant's issuer for its person, or the issuer of hires, people and runs.
#[derive(Clone)]
enum By {
    Platform,
    Person(Box<Issuer>, String),
    Agent(AgentsIssuer, Pass),
}

/// Where a request is: under the faults, or once they stopped.
struct Asking {
    quiet: bool,
}

/// What ends a request: an answer not 503, and for an authorize one with each move decided.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Ends {
    Answered,
    Known,
}

impl Ends {
    fn by(self, answer: &ApiAnswer) -> bool {
        !front::unavailable(answer) && (self == Self::Answered || !front::undecided(answer))
    }
}

/// The run's two apps and the tenant they are in.
struct Apps {
    crew: String,
    plain: String,
    made: Made,
}

fn held(run: &mut Run) -> Result<(), Failure> {
    let places: Vec<Option<Place>> = run.more.clone();
    let found = |at: usize| places.get(at).copied().flatten().and_then(|place| app_at(run, place));
    let (Some((crew, made)), Some((plain, _))) = (found(0), found(1)) else {
        return Err(failed(
            run,
            "nothing tested: the first tenant does not have the crew and the plain counter installed through the front"
                .to_owned(),
        ));
    };
    let apps = Apps { crew, plain, made };
    let seed = run.swarm.seed;
    let agents = AgentsIssuer::drawn(seed);
    let mut asking = Asking { quiet: false };
    let tenant = apps.made.tenant.clone();
    bind(
        run,
        &mut asking,
        (&tenant, AGENTS_AUDIENCE),
        &agents.binding(AGENTS_AUDIENCE, "", None),
    )?;

    // With no cap required the claim is refused, and an agent with none is let in, as before.
    let counter = format!("c-{seed}");
    let bump = authorize(&apps.crew, &counter, "bump", r#"{"amount":1}"#);
    let stop = authorize(&apps.crew, &counter, "stop", "{}");
    let hired = |roles: &'static [&'static str]| Pass::hired(Cap::Only(roles));
    refused(
        run,
        &mut asking,
        (&agents, hired(&["watcher"])),
        &bump,
        "with no cap required",
    )?;
    asks(
        run,
        &mut asking,
        &agents,
        &[(
            Pass::hired(Cap::None),
            bump.as_str(),
            NOT_ALLOWED,
            "with no cap required, an agent with no claim, its subject holding no role, asking to bump,",
        )],
    )?;

    // The subject holds watcher and bumper; the tenant's own person starts a counter.
    give(run, &mut asking, &apps, ("watcher", "bumper"))?;
    let person = By::Person(Box::new(apps.made.issuer.clone()), person_of(0, &tenant));
    let start = move_path(&apps.crew, "Counter", &counter, "start");
    let answer = ended(
        run,
        &mut asking,
        (&person, Ends::Answered),
        (&start, &format!("start-{seed}")),
        r#"{"from_count":0}"#,
    )?;
    expect(run, answer.as_ref(), "", "the tenant's person starting a crew counter")?;

    // Hires requires a cap: from now each of its credentials says one, of roles on its list.
    require_cap(
        run,
        &mut asking,
        (&tenant, AGENTS_AUDIENCE),
        &["watcher", "bumper", "stopper"],
    )?;
    for cap in [Cap::None, Cap::Only(&["bumper", "ghost"])] {
        refused(
            run,
            &mut asking,
            (&agents, Pass::hired(cap)),
            &bump,
            "once hires requires a cap",
        )?;
    }
    let all = By::Agent(agents.clone(), Pass::hired(Cap::Text("all")));
    let answer = ended(run, &mut asking, (&all, Ends::Known), ("/api/authorize", ""), &bump)?;
    expect_refused(
        run,
        answer.as_ref(),
        MALFORMED,
        "once hires requires a cap, the claim \"all\" asking to bump",
    )?;
    asks(
        run,
        &mut asking,
        &agents,
        &[
            (
                hired(&["watcher"]),
                bump.as_str(),
                NOT_ALLOWED,
                "an agent claiming watcher asking to bump",
            ),
            (
                hired(&["watcher"]),
                stop.as_str(),
                NOT_ALLOWED,
                "an agent claiming watcher asking to stop",
            ),
            (
                hired(&[]),
                bump.as_str(),
                NOT_ALLOWED,
                "an agent claiming no role asking to bump, its subject holding bumper,",
            ),
            (
                hired(&["bumper", "stopper"]),
                bump.as_str(),
                ALLOWED,
                "an agent claiming bumper and stopper asking to bump",
            ),
            (
                hired(&["bumper", "stopper"]),
                stop.as_str(),
                NOT_ALLOWED,
                "an agent claiming bumper and stopper asking to stop, its subject holding no stopper,",
            ),
        ],
    )?;
    // The cap holds of a move made, not only of one asked: an agent claiming watcher is refused the bump its subject's
    // bumper permits, and one claiming bumper and stopper makes it (v2-kernel's review, a Forum post).
    let bump_move = move_path(&apps.crew, "Counter", &counter, "bump");
    for (claim, refused_it, what) in [
        (
            hired(&["watcher"]),
            true,
            "an agent claiming watcher bumping a crew counter, its subject holding bumper,",
        ),
        (
            hired(&["bumper", "stopper"]),
            false,
            "an agent claiming bumper and stopper bumping a crew counter",
        ),
    ] {
        let key = format!("bump-{}-{seed}", u8::from(refused_it));
        let by = By::Agent(agents.clone(), claim);
        let answer = ended(
            run,
            &mut asking,
            (&by, Ends::Answered),
            (&bump_move, &key),
            r#"{"amount":1}"#,
        )?;
        if refused_it {
            expect_refused(run, answer.as_ref(), REFUSED_BY_POLICY, what)?;
        } else {
            expect(run, answer.as_ref(), "", what)?;
        }
    }
    reads(run, &mut asking, (&agents, &apps.crew), &counter)?;

    // The subject is given stopper: the same claim now stops.
    give(run, &mut asking, &apps, ("stopper", ""))?;
    asks(
        run,
        &mut asking,
        &agents,
        &[(
            hired(&["bumper", "stopper"]),
            stop.as_str(),
            ALLOWED,
            "an agent claiming bumper and stopper asking to stop, once its subject holds stopper,",
        )],
    )?;

    // The plain counter has no roles: an agent's kind permits it there, a kind its binding doesn't list does not.
    let plain_start = authorize(&apps.plain, &format!("p-{seed}"), "start", r#"{"from_count":0}"#);
    let stranger = Pass {
        kind: Some(STRANGER),
        ..hired(&[])
    };
    asks(
        run,
        &mut asking,
        &agents,
        &[
            (
                hired(&[]),
                plain_start.as_str(),
                ALLOWED,
                "an agent of the kind fixer claiming no role asking to start a plain counter, by its kind's permit,",
            ),
            (
                stranger,
                plain_start.as_str(),
                NOT_ALLOWED,
                "an agent claiming the kind stranger, which hires doesn't list, asking to start a plain counter",
            ),
        ],
    )?;

    // The subject as a person, on its people's audience, is capped as an agent is.
    let people = agents.binding(PEOPLE_AUDIENCE, r#","signs_people_in":true"#, None);
    bind(run, &mut asking, (&tenant, PEOPLE_AUDIENCE), &people)?;
    require_cap(run, &mut asking, (&tenant, PEOPLE_AUDIENCE), &["bumper"])?;
    for cap in [Cap::None, Cap::Only(&["watcher"])] {
        let when = "once its people's audience requires a cap";
        refused(run, &mut asking, (&agents, Pass::person(cap)), &bump, when)?;
    }
    asks(
        run,
        &mut asking,
        &agents,
        &[
            (
                Pass::person(Cap::Only(&[])),
                bump.as_str(),
                NOT_ALLOWED,
                "the subject as a person claiming no role asking to bump",
            ),
            (
                Pass::person(Cap::Only(&["bumper"])),
                bump.as_str(),
                ALLOWED,
                "the subject as a person claiming bumper asking to bump",
            ),
        ],
    )?;

    // Runs is bound to the plain counter alone, and lets no role be claimed: a run moves there by its kind alone.
    let runs = agents.binding(RUNS_AUDIENCE, "", Some(&apps.plain));
    bind(run, &mut asking, (&tenant, RUNS_AUDIENCE), &runs)?;
    require_cap(run, &mut asking, (&tenant, RUNS_AUDIENCE), &[])?;
    let started = format!("r-{seed}");
    let by = By::Agent(agents.clone(), Pass::run(Cap::Only(&[])));
    let plain_run = move_path(&apps.plain, "Counter", &started, "start");
    let crew_run = move_path(&apps.crew, "Counter", &started, "start");
    let begin = r#"{"from_count":0}"#;
    let answer = ended(
        run,
        &mut asking,
        (&by, Ends::Answered),
        (&plain_run, &format!("run-{seed}")),
        begin,
    )?;
    let what = "a run's credential claiming no role starting a plain counter, by its kind's permit,";
    expect(run, answer.as_ref(), "", what)?;
    let answer = ended(
        run,
        &mut asking,
        (&by, Ends::Answered),
        (&crew_run, &format!("run-crew-{seed}")),
        begin,
    )?;
    let what = "a run's credential, its binding the plain counter's, starting a crew counter";
    expect_refused(run, answer.as_ref(), BOUND_ELSEWHERE, what)?;
    // A permit to any agent acting for a person comes by no role and no kind its binding lists, so it never counts for a
    // capped caller (focus-temper-v2, a Forum post): a hire claiming no role may not bump. The run's own ask
    // waits for the were_told judge to hold a binding that signs no one in to the agent's id (inv_who.rs), as main's
    // holds a credential with no client_id to a person's; a run's bump made would be judged by plain's table, which no
    // cap is in.
    let bump_started = authorize(&apps.plain, &started, "bump", r#"{"amount":1}"#);
    let what = "a hire claiming no role asking to bump a plain counter, by a permit to any agent,";
    asks(
        run,
        &mut asking,
        &agents,
        &[(hired(&[]), bump_started.as_str(), NOT_ALLOWED, what)],
    )?;
    // The tenant's person may bump that counter, by the permit to a person, not the one to any agent: this shows the
    // counter can be bumped, not that the refusal above is the cap's. The crew's committed bumps are the cap's twins.
    let answer = ended(
        run,
        &mut asking,
        (&person, Ends::Known),
        ("/api/authorize", ""),
        &bump_started,
    )?;
    let what = "the tenant's person, uncapped, asking to bump that plain counter";
    expect(run, answer.as_ref(), ALLOWED, what)?;
    for (at, cap) in [Cap::Only(&["owner"]), Cap::None].into_iter().enumerate() {
        let pass = Pass::run(cap);
        let what = format!(
            "once runs requires a cap listing no role, {} starting a plain counter",
            pass.said()
        );
        let by = By::Agent(agents.clone(), pass);
        let key = format!("run-refused-{at}-{seed}");
        let answer = ended(run, &mut asking, (&by, Ends::Answered), (&plain_run, &key), begin)?;
        expect_refused(run, answer.as_ref(), CAP_CLAIM, &what)?;
    }
    Ok(())
}

/// The platform binds the issuer to the tenant for one of its audiences.
fn bind(run: &mut Run, asking: &mut Asking, (tenant, audience): (&str, &str), body: &str) -> Result<(), Failure> {
    let path = format!("/tenants/{tenant}/issuers");
    let key = format!("bind-{audience}-{}", run.swarm.seed);
    let answer = ended(run, asking, (&By::Platform, Ends::Answered), (&path, &key), body)?;
    expect(run, answer.as_ref(), "", "the platform's binding of the issuer")
}

/// The platform requires a cap of this audience, listing these roles, and reads both back, and the window passes.
fn require_cap(
    run: &mut Run,
    asking: &mut Asking,
    (tenant, audience): (&str, &str),
    roles: &[&str],
) -> Result<(), Failure> {
    let roles = listed(roles);
    let body = format!(
        r#"{{"issuer":"{AGENTS_ISSUER}","audience":"{audience}","cap_required":true,"claimable_roles":{roles}}}"#
    );
    let path = format!("/tenants/{tenant}/issuers/cap");
    let key = format!("cap-{audience}-{}", run.swarm.seed);
    let answer = ended(run, asking, (&By::Platform, Ends::Answered), (&path, &key), &body)?;
    expect(
        run,
        answer.as_ref(),
        "",
        &format!("the platform's set_cap on {audience}"),
    )?;
    let read = format!("/tenants/{tenant}/issuers/binding?issuer={AGENTS_ISSUER}&audience={audience}");
    let answer = ended(run, asking, (&By::Platform, Ends::Answered), (&read, ""), "")?;
    let says = format!(r#""cap_required":true,"claimable_roles":{roles}"#);
    expect(
        run,
        answer.as_ref(),
        &says,
        &format!("the platform's read back of {audience}'s binding"),
    )?;
    wait_out_the_window(run)
}

/// A credential of the issuer with this pass asking to bump: refused `cap_claim`.
fn refused(
    run: &mut Run,
    asking: &mut Asking,
    (agents, pass): (&AgentsIssuer, Pass),
    bump: &str,
    when: &str,
) -> Result<(), Failure> {
    let what = format!("{when}, {} asking to bump", pass.said());
    let by = By::Agent(agents.clone(), pass);
    let answer = ended(run, asking, (&by, Ends::Known), ("/api/authorize", ""), bump)?;
    expect_refused(run, answer.as_ref(), CAP_CLAIM, &what)
}

/// Each of these asks of the front whether a move may be made, by a credential of the issuer, told what it should be.
fn asks(
    run: &mut Run,
    asking: &mut Asking,
    agents: &AgentsIssuer,
    steps: &[(Pass, &str, &str, &str)],
) -> Result<(), Failure> {
    for (pass, body, says, what) in steps {
        let by = By::Agent(agents.clone(), pass.clone());
        let answer = ended(run, asking, (&by, Ends::Known), ("/api/authorize", ""), body)?;
        expect(run, answer.as_ref(), says, what)?;
    }
    Ok(())
}

/// The platform gives the agents' person these roles in the crew (the second may be empty), and the window passes.
fn give(run: &mut Run, asking: &mut Asking, apps: &Apps, (first, second): (&str, &str)) -> Result<(), Failure> {
    let grants = format!("/tenants/{}/apps/{}/grants", apps.made.tenant, apps.crew);
    for role in [first, second].into_iter().filter(|role| !role.is_empty()) {
        let body = format!(r#"{{"issuer":"{AGENTS_ISSUER}","subject":"{SUBJECT}","role":"{role}"}}"#);
        let key = format!("give-{role}-{}", run.swarm.seed);
        let answer = ended(run, asking, (&By::Platform, Ends::Answered), (&grants, &key), &body)?;
        expect(
            run,
            answer.as_ref(),
            "",
            &format!("the platform giving the agents' person the role {role}"),
        )?;
    }
    wait_out_the_window(run)
}

/// An agent hired as watcher reads the crew's counter, as its person may.
fn reads(
    run: &mut Run,
    asking: &mut Asking,
    (agents, crew): (&AgentsIssuer, &str),
    counter: &str,
) -> Result<(), Failure> {
    let by = By::Agent(agents.clone(), Pass::hired(Cap::Only(&["watcher"])));
    let path = format!("/apps/{crew}/tdata/Counter('{counter}')");
    let answer = ended(run, asking, (&by, Ends::Answered), (&path, ""), "")?;
    expect(
        run,
        answer.as_ref(),
        r#""count""#,
        "an agent hired as watcher reading the counter",
    )
}

/// What asks the front whether this move may be made, in this app.
fn authorize(app: &str, id: &str, action: &str, input: &str) -> String {
    format!(r#"{{"app":"{app}","moves":[{{"set":"Counter","id":"{id}","action":"{action}","input":{input}}}]}}"#)
}

/// The window a node's door may answer from what it last heard, on any node's clock: `GRANTS_ASK_AGAIN` and twice the
/// widest skew, let pass on the run's clock with every node taking steps.
fn wait_out_the_window(run: &mut Run) -> Result<(), Failure> {
    let window = GRANTS_ASK_AGAIN
        .value()
        .0
        .saturating_add(WIDEST_SKEW_MS)
        .saturating_add(WIDEST_SKEW_MS);
    let every = run.swarm.nodes.clone();
    run.sim.pass(window, &every, &mut run.judge)
}

/// A request sent while it is not ended, `ATTEMPTS` times under the faults and, if none of those ended it, `ATTEMPTS`
/// times more once the faults stop: its last answer. An empty body is a read.
fn ended(
    run: &mut Run,
    asking: &mut Asking,
    (by, ends): (&By, Ends),
    (path, key): (&str, &str),
    body: &str,
) -> Result<Option<ApiAnswer>, Failure> {
    let mut last = told(run, (by, ends), (path, key), body)?;
    if !last.as_ref().is_some_and(|answer| ends.by(answer)) && !asking.quiet {
        run.sim.quiet(&mut run.judge)?;
        run.drain()?;
        asking.quiet = true;
        last = told(run, (by, ends), (path, key), body)?;
    }
    Ok(last)
}

/// A request at whichever front its tries reach, sent again, under its key if it has one, while no try is answered or
/// its answer does not end it, at most `ATTEMPTS` times: its last answer.
fn told(
    run: &mut Run,
    (by, ends): (&By, Ends),
    (path, key): (&str, &str),
    body: &str,
) -> Result<Option<ApiAnswer>, Failure> {
    let mut last = None;
    for _ in 0..ATTEMPTS {
        let (path, key, body, by, platform) = (
            path.to_owned(),
            key.to_owned(),
            body.to_owned(),
            by.clone(),
            run.platform.clone(),
        );
        let request = Box::new(move |now_ms: u64| {
            let credential = match &by {
                By::Platform => platform.signed(&Claims::of("platform", "operator", now_ms)),
                By::Person(issuer, subject) => issuer.signed(&Claims::of(AUDIENCE, subject, now_ms)),
                By::Agent(agents, pass) => agents.signed(pass, now_ms),
            };
            if body.is_empty() {
                front::get(&path, Some(&credential))
            } else {
                front::post(&path, &key, Some(&credential), &body)
            }
        });
        last = run.at_a_front(To::Any, None, request)?;
        if ends == Ends::Known && last.as_ref().is_some_and(front::undecided) {
            return Err(failed(
                run,
                format!(
                    "an authorize was told {}, a move of it decided at no position",
                    said(last.as_ref())
                ),
            ));
        }
        if last.as_ref().is_some_and(|answer| ends.by(answer)) {
            break;
        }
    }
    Ok(last)
}

/// That an answer is done (200), and says this.
fn expect(run: &Run, answer: Option<&ApiAnswer>, says: &str, what: &str) -> Result<(), Failure> {
    if answer.is_some_and(|answer| front::done(answer) && String::from_utf8_lossy(&answer.body).contains(says)) {
        return Ok(());
    }
    let wanted = if says.is_empty() {
        "done".to_owned()
    } else {
        format!("done saying {says}")
    };
    Err(failed(
        run,
        format!("{what} was told {}, where it should be {wanted}", said(answer)),
    ))
}

/// That an answer refuses its credential, saying this code.
fn expect_refused(run: &Run, answer: Option<&ApiAnswer>, code: &str, what: &str) -> Result<(), Failure> {
    if answer.is_some_and(|answer| {
        !front::done(answer) && !front::unavailable(answer) && String::from_utf8_lossy(&answer.body).contains(code)
    }) {
        return Ok(());
    }
    Err(failed(
        run,
        format!(
            "{what} was told {}, where its credential should be refused {code}",
            said(answer)
        ),
    ))
}

/// The issuer: a program outside v2 with a key of its own, whose credentials are for its one subject.
#[derive(Clone)]
struct AgentsIssuer {
    signing: SigningKey,
}

impl AgentsIssuer {
    /// Its key, drawn from the seed.
    fn drawn(seed: u64) -> Self {
        let mut draws = Schedule::stream(seed, "hires issuer");
        loop {
            let mut bytes = [0; 32];
            for byte in &mut bytes {
                *byte = u8::try_from(draws.choose(256)).unwrap_or(0);
            }
            if let Ok(signing) = SigningKey::from_slice(&bytes) {
                return Self { signing };
            }
        }
    }

    /// The one key it publishes, as a request says it.
    fn key_json(&self) -> String {
        let point = self.signing.verifying_key().to_sec1_point(false);
        let (x, y) = point.as_bytes()[1..].split_at(32);
        format!(r#"{{"kid":"k1","crv":"P-256","x":"{}","y":"{}"}}"#, hex(x), hex(y))
    }

    /// What binds it to a tenant for this audience, listing the kind `fixer`, with these marks (each with the comma
    /// before it) and bound to this app, if one: no cap is required until the platform sets one.
    fn binding(&self, audience: &str, marks: &str, app: Option<&str>) -> String {
        let app = app.map_or_else(String::new, |app| format!(r#","app":"{app}""#));
        format!(
            r#"{{"issuer":"{AGENTS_ISSUER}","audience":"{audience}","keys":[{}],"agent_kinds":["{FIXER}"]{marks}{app}}}"#,
            self.key_json()
        )
    }

    /// A credential for its subject as this pass says, good for the issuer's credential life.
    fn signed(&self, pass: &Pass, now_ms: u64) -> String {
        let expires = (now_ms / 1_000).saturating_add(CREDENTIAL_LIFE_S);
        let header = r#"{"alg":"ES256","kid":"k1"}"#;
        let program = if pass.program {
            format!(r#","client_id":"{AGENTS_PROGRAM}""#)
        } else {
            String::new()
        };
        let kind = pass
            .kind
            .map_or_else(String::new, |kind| format!(r#","agent_kind":"{kind}""#));
        let payload = format!(
            r#"{{"iss":"{AGENTS_ISSUER}","aud":"{}","sub":"{SUBJECT}","exp":{expires}{program}{kind}{}}}"#,
            pass.audience,
            pass.cap.claim()
        );
        let signing_input = format!("{}.{}", base64url(header.as_bytes()), base64url(payload.as_bytes()));
        let signature: Signature = self.signing.sign(signing_input.as_bytes());
        format!("{signing_input}.{}", base64url(signature.to_bytes().as_slice()))
    }
}

fn listed(names: &[&str]) -> String {
    let each: Vec<String> = names.iter().map(|name| format!(r#""{name}""#)).collect();
    format!("[{}]", each.join(","))
}

fn base64url(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let bits = chunk.iter().fold(0_u32, |total, byte| (total << 8) | u32::from(*byte)) << (8 * (3 - chunk.len()));
        for at in 0..=chunk.len() {
            let index = (bits >> (18 - 6 * at)) & 63;
            out.push(char::from(LETTERS[usize::try_from(index).unwrap_or(0)]));
        }
    }
    out
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// An app's id, as the API named it, and the made tenant it is in.
fn app_at(run: &Run, place: Place) -> Option<(String, Made)> {
    let hex = |id: &str| u128::from_str_radix(id, 16).ok();
    let made = run.made.iter().find(|made| hex(&made.tenant) == Some(place.tenant))?;
    let app = made.apps.iter().find(|(_, id)| hex(id) == Some(place.app))?;
    Some((app.1.clone(), made.clone()))
}

fn said(answer: Option<&ApiAnswer>) -> String {
    answer.map_or_else(
        || "nothing".to_owned(),
        |answer| format!("{} {}", answer.status, String::from_utf8_lossy(&answer.body)),
    )
}

fn failed(run: &Run, message: String) -> Failure {
    Failure {
        seed: run.swarm.seed,
        transition: run.sim.world().transition(),
        message,
        trace: run.sim.trace_hash(),
    }
}
