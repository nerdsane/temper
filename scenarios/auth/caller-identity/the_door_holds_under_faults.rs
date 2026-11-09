//! covers = ["S-AUTH-01", "S-AUTH-02", "S-AUTH-03", "S-AUTH-08"]
//! route = "dst"
//!
//! The door runs while the seed's faults do: each verification's asks are the seed's workload, sent again as a shell
//! would when one is lost, so what it reads it reads through crashes, takeovers, partitions and disk faults. Whatever
//! they do, a good credential comes to the very caller it came to with no fault on, or to unavailable, and never to a
//! refusal or anyone else (L2-092). A forged, revoked, expired or unknown one, or one naming another tenant, comes to
//! its own refusal, or to unavailable, and never verifies. An ask nothing answers makes unavailable, at every step, and
//! one that was answered never does. What a verified caller then asks of its log is decided by who the door found: its
//! binding's marks say if it may make an app (S-TENANT-09), what only the platform writes stays the platform's
//! (S-AUTH-03), a commit holds who the door verified and no row holds a subject (S-AUTH-01), and a move names its
//! caller's kind for the policy to read (S-AUTH-08). When the faults are over, every credential comes to exactly what
//! it should, and no one remembers the outage. The floor is at the bottom: a look that verified, refused or lost too
//! little tested less than this says, and fails.
use super::world::{
    Checks, Claims, Issuer, Marks, Stop, Tenant, World, asked_move, asking, door_of, ended, in_a_world, input, notes,
    pair_of, presenting, text, user, with_header,
};
use crate::Ending;
use crate::workload::folded;
use std::collections::BTreeMap;
use temper_ir::kinds::policy::Policy;
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::values::Value;
use temper_kernel::caller::{
    ActsIn, Arrival, CallerDoor, CallerRefusal, Verification, VerifiedCaller, Verifying, VerifyingAsk,
};
use temper_kernel::platform::{
    PlatformAction, PlatformMachine, PlatformRefusal, PlatformReply, TenantId, app_value, field,
};
use temper_kernel::seal::Nonce;
use temper_sim::{Event, NodeView, Options, Request, Scenario, Schedule, World as SimWorld};

/// How many transitions one seed's faults get to act on the door.
const STEPS: usize = 6_000;
/// How many times one ask is sent before it counts as never answered.
const TRIES: u32 = 4;
/// How long a try waits to hear before another goes, with it still out.
const PATIENCE_MS: u64 = 2_000;
/// How long a shell waits to try again, once it has heard a try failed. It doubles with each try.
const FIRST_WAIT_MS: u64 = 50;
const MOST_WAIT_MS: u64 = 2_000;
/// Long past any time one of these runs for, so that none of these credentials goes bad on its own.
const FAR_S: u64 = 10_000_000;
/// A look goes on for as many seeds as it takes to see enough, up to this.
const MOST_SEEDS: u64 = 8;
/// What a look must show. The checks hold what must be true. These say it was tried.
const VERIFIED: u64 = 8;
const REFUSED: u64 = 8;
const UNAVAILABLE: u64 = 1;
const LOST: u64 = 4;
const ASKED_OF_A_LOG: u64 = 4;
const FAULTS: u64 = 16;

const ANN: &str = "subject-ann-d001";
const ERASED: &str = "subject-eve-d002";
const REVOKED: &str = "subject-rob-d003";
const ROTATED: &str = "subject-ria-d004";
const DAN: &str = "subject-dan-d005";

/// What one request must come to, or else to unavailable.
#[derive(Clone, Debug)]
enum Want {
    Is {
        principal: Principal,
        acts_in: ActsIn,
        /// Whether what its binding says lets it make an app.
        makes_apps: bool,
    },
    Refused(CallerRefusal),
}

impl Want {
    fn agrees(&self, verification: &Verification) -> bool {
        match (self, verification) {
            (Self::Is { principal, acts_in, .. }, Verification::Verified(found)) => {
                found.principal == *principal && found.acts_in == *acts_in
            }
            (Self::Refused(reason), Verification::Refused(said)) => said == reason,
            _ => false,
        }
    }
}

#[derive(Clone, Debug)]
struct Case {
    what: &'static str,
    arrival: Arrival,
    want: Want,
}

/// A request that verifies, and who it comes to with no fault on, which it must come to whatever the faults do.
fn good(
    world: &mut World<PlatformMachine>,
    door: &CallerDoor,
    what: &'static str,
    arrival: Arrival,
    makes_apps: bool,
) -> Result<Case, Stop> {
    let found = world.verified(door, &arrival, what)?;
    let want = Want::Is {
        principal: found.principal,
        acts_in: found.acts_in,
        makes_apps,
    };
    Ok(Case { what, arrival, want })
}

/// A request that is refused, for this reason, with no fault on and whatever the faults do.
fn bad(
    world: &mut World<PlatformMachine>,
    door: &CallerDoor,
    what: &'static str,
    arrival: Arrival,
    reason: CallerRefusal,
) -> Result<Case, Stop> {
    world.refused(door, &arrival, what, reason)?;
    let want = Want::Refused(reason);
    Ok(Case { what, arrival, want })
}

/// A credential's claims, good past the end of any run.
fn far(audience: &str, subject: &str, now: u64) -> Claims {
    Claims {
        expires: now / 1_000 + FAR_S,
        ..Claims::of(audience, subject, now)
    }
}

/// Everything the workload draws from.
struct Stage {
    tenant: Tenant,
    /// A tenant no case acts in or may touch.
    stranger: Tenant,
    cases: Vec<Case>,
    /// What only the platform writes, each complete, so that all that can stop it is who asks.
    only_the_platform: Vec<(PlatformAction, Vec<(String, Value)>)>,
}

fn stage(world: &mut World<PlatformMachine>, door: &CallerDoor, seed: u64) -> Result<Stage, Stop> {
    let tenant = world.tenant()?;
    let stranger = world.tenant()?;
    let closing = world.tenant()?;
    world
        .checks
        .secrets
        .extend([ANN, ERASED, REVOKED, ROTATED, DAN].map(str::to_owned));

    let site = Issuer::drawn(seed, "https://acme.example/site", 1);
    world.bind(&tenant, &site, "records", Marks::PEOPLE)?;
    world.bind(&tenant, &site, "apps", Marks::APPS)?;
    let ci = Issuer::drawn(seed, "https://acme.example/ci", 1);
    world.bind(&tenant, &ci, "records", Marks::NONE)?;
    let rotating = Issuer::drawn(seed, "https://acme.example/rotating", 1);
    world.bind(&tenant, &rotating, "records", Marks::PEOPLE)?;
    let operator = Issuer::drawn(seed, "https://operator.example/", 1);
    world.platform_issuer(&operator)?;
    world.bind(&tenant, &operator, "tenant-records", Marks::PEOPLE)?;
    let closing_site = Issuer::drawn(seed, "https://closing.example/site", 1);
    world.bind(&closing, &closing_site, "records", Marks::PEOPLE)?;

    let now = world.now_ms();
    let by_site = |audience: &str, subject: &str| far(audience, subject, now);
    let ann_token = site.signed(&by_site("records", ANN));
    let ann = world.verified(door, &presenting(&ann_token), "ann")?;
    world.checks.secrets.push(ann_token.clone());

    // Someone revoked, someone erased who comes back new, and a key rotated out.
    let revoked_token = site.signed(&by_site("records", REVOKED));
    let revoked = world.verified(door, &presenting(&revoked_token), "someone to revoke")?;
    world.first_write(door, &revoked)?;
    let revoke = input([(field::USER, user(revoked.principal.id()))]);
    world.platform(&tenant.log, PlatformAction::RevokeIdentity, revoke)?;
    let erased_token = site.signed(&by_site("records", ERASED));
    let erased = world.verified(door, &presenting(&erased_token), "someone to erase")?;
    world.first_write(door, &erased)?;
    let erase = input([(field::USER, user(erased.principal.id()))]);
    world.platform(&tenant.log, PlatformAction::EraseUser, erase)?;
    let old_key = rotating.signed(&by_site("records", ROTATED));
    let rotated = Issuer::drawn(seed, &rotating.name, 2);
    let rotate = input([
        (field::ISSUER, text(&rotating.name)),
        (field::AUDIENCE, text("records")),
        (field::KEYS, rotated.keys()),
    ]);
    world.platform(&tenant.log, PlatformAction::RotateKeys, rotate)?;

    // A deleted tenant's person.
    let closed = closing_site.signed(&by_site("records", ANN));
    world.platform(&closing.log, PlatformAction::DeleteTenant, vec![])?;

    // Forgeries, under the names of a site and of the platform.
    let mut pretender = Issuer::drawn(seed, "https://pretender.example/", 1);
    pretender.name.clone_from(&site.name);
    let mut platform_pretender = Issuer::drawn(seed, "https://platform-pretender.example/", 1);
    platform_pretender.name.clone_from(&operator.name);
    let unknown = Issuer::drawn(seed, "https://unknown.example/", 1);
    let other_way = r#"{"alg":"HS256","kid":"k1"}"#;
    let of_the_platform = far("platform", "operator", now);
    let long_ago = Claims {
        expires: 0,
        ..of_the_platform.clone()
    };
    let operators = operator.signed(&of_the_platform);
    let on_a_route = |owner: TenantId, arrival: Arrival| Arrival {
        route_owner: Some(owner),
        ..arrival
    };

    let cases = vec![
        good(world, door, "ann", presenting(&ann_token), true)?,
        good(
            world,
            door,
            "ann's helper, under no mark that it manages apps",
            presenting(&site.signed(&by_site("records", ANN).by_program("helper"))),
            false,
        )?,
        good(
            world,
            door,
            "ann's control, under the mark that it manages apps",
            presenting(&site.signed(&by_site("apps", ANN).by_program("control"))),
            true,
        )?,
        good(
            world,
            door,
            "a program's key, whatever it claims",
            presenting(&ci.signed(&by_site("records", ANN).saying("kind", "person"))),
            false,
        )?,
        good(
            world,
            door,
            "a subject with a service prefix",
            presenting(&site.signed(&by_site("records", "service:kernel"))),
            true,
        )?,
        good(
            world,
            door,
            "someone erased, signing in again",
            presenting(&erased_token),
            true,
        )?,
        good(
            world,
            door,
            "a credential under the new key",
            presenting(&rotated.signed(&by_site("records", ROTATED))),
            true,
        )?,
        good(
            world,
            door,
            "a tenant's pair of the operator's issuer",
            presenting(&operator.signed(&by_site("tenant-records", DAN))),
            true,
        )?,
        good(world, door, "the operator", presenting(&operators), false)?,
        good(
            world,
            door,
            "no credential, on a tenant's declared route",
            on_a_route(tenant.id, Arrival::default()),
            false,
        )?,
        bad(
            world,
            door,
            "someone revoked",
            presenting(&revoked_token),
            CallerRefusal::Revoked,
        )?,
        bad(
            world,
            door,
            "a credential under a key rotated out",
            presenting(&old_key),
            CallerRefusal::BadSignature,
        )?,
        bad(
            world,
            door,
            "another key under a site's name",
            presenting(&pretender.signed(&by_site("records", ANN))),
            CallerRefusal::BadSignature,
        )?,
        bad(
            world,
            door,
            "a site's key, saying it signed some other way",
            presenting(&site.signed_with_header(other_way, &by_site("records", ANN))),
            CallerRefusal::BadSignature,
        )?,
        bad(
            world,
            door,
            "another key under the platform issuer's name",
            presenting(&platform_pretender.signed(&of_the_platform)),
            CallerRefusal::BadSignature,
        )?,
        bad(
            world,
            door,
            "a platform credential long past",
            presenting(&operator.signed(&long_ago)),
            CallerRefusal::Expired,
        )?,
        bad(
            world,
            door,
            "a platform credential naming a tenant",
            with_header(presenting(&operators), "X-Tenant-Id", &tenant.id.as_value_text()),
            CallerRefusal::NamesAnotherTenant,
        )?,
        bad(
            world,
            door,
            "a person naming another tenant",
            with_header(presenting(&ann_token), "X-Tenant-Id", &stranger.id.as_value_text()),
            CallerRefusal::NamesAnotherTenant,
        )?,
        bad(
            world,
            door,
            "a person on another tenant's route",
            on_a_route(stranger.id, presenting(&ann_token)),
            CallerRefusal::NamesAnotherTenant,
        )?,
        bad(
            world,
            door,
            "an issuer no one bound",
            presenting(&unknown.signed(&by_site("records", ANN))),
            CallerRefusal::UnknownIssuer,
        )?,
        bad(
            world,
            door,
            "a person of a deleted tenant",
            presenting(&closed),
            CallerRefusal::UnknownIssuer,
        )?,
        bad(
            world,
            door,
            "what is no credential",
            on_a_route(
                tenant.id,
                with_header(Arrival::default(), "Authorization", "Bearer garbled"),
            ),
            CallerRefusal::Malformed,
        )?,
    ];

    let mine = Issuer::drawn(seed, "https://mine.example/", 1);
    let claim = world.claim(&tenant, &pair_of(&mine, "records"))?;
    let hers = world.app_by(&tenant, &ann, "hers")?;
    let only_the_platform = vec![
        (
            PlatformAction::BindIssuer,
            world.bind_input(&mine, "records", Marks::PEOPLE, claim),
        ),
        (
            PlatformAction::RecordVaultEntry,
            input([(field::APP, app_value(hers)), (field::HANDLE, text("stolen"))]),
        ),
        (
            PlatformAction::RecordIdentity,
            input([
                (field::USER, user(ann.principal.id())),
                (field::ISSUER, text(&site.name)),
            ]),
        ),
        (PlatformAction::DeleteTenant, vec![]),
    ];
    Ok(Stage {
        tenant,
        stranger,
        cases,
        only_the_platform,
    })
}

/// What a look showed, over its seeds.
#[derive(Clone, Copy, Debug, Default)]
struct Shown {
    begun: u64,
    verified: u64,
    refused: u64,
    /// Verifications that came to unavailable, each ask of them having gone unanswered through all its tries.
    unavailable: u64,
    /// Tries a caller heard failed, each of which the door read as unavailable.
    lost: u64,
    /// Asks by a verified caller of its log, answered.
    asked_of_a_log: u64,
    faults: u64,
}

impl Shown {
    fn enough(&self) -> bool {
        self.verified >= VERIFIED
            && self.refused >= REFUSED
            && self.unavailable >= UNAVAILABLE
            && self.lost >= LOST
            && self.asked_of_a_log >= ASKED_OF_A_LOG
            && self.faults >= FAULTS
    }
}

/// One verification on its way, on the ask it is waiting to hear.
#[derive(Debug)]
struct Underway {
    case: usize,
    asked: VerifyingAsk,
    tries: u32,
    /// Tries sent and not heard of.
    out: u32,
    sent_ms: u64,
    /// Not before this, once it has heard its tries failed.
    again_ms: u64,
}

/// What an ask by a verified caller must come to.
#[derive(Clone, Copy, Debug)]
enum Owed {
    /// It commits, its answer naming that.
    Commits,
    /// It commits, or an earlier ask already made what it makes.
    Recorded,
    /// Who asked can't, and that is why it is refused.
    NotAllowed,
}

/// The door's work under the seed's faults, around the checks every run holds.
struct Load<'a> {
    checks: &'a mut Checks,
    door: &'a CallerDoor,
    stage: &'a Stage,
    policy: Policy,
    underway: Option<Underway>,
    /// Who the last verification found, with what it may now ask.
    verified: Option<(usize, Box<VerifiedCaller>)>,
    /// Each ask by a verified caller, by its body, the key in it telling each from the others.
    owed: BTreeMap<Vec<u8>, Owed>,
    next_key: u64,
    now_ms: u64,
    broken: Option<String>,
    shown: Shown,
}

impl Load<'_> {
    fn wait_after(tries: u32) -> u64 {
        let doublings = tries.saturating_sub(1).min(16);
        FIRST_WAIT_MS.saturating_mul(1 << doublings).min(MOST_WAIT_MS)
    }

    /// A verification came to this, which it must, or to unavailable.
    fn came_to(&mut self, case: usize, verification: Verification) {
        let Case { what, want, .. } = &self.stage.cases[case];
        if verification == Verification::Unavailable {
            self.shown.unavailable += 1;
        } else if !want.agrees(&verification) {
            self.broken = Some(format!(
                "under faults, {what} should come to {want:?} or unavailable, and came to {verification:?}"
            ));
        } else if let Verification::Verified(found) = verification {
            self.shown.verified += 1;
            self.verified = Some((case, found));
        } else {
            self.shown.refused += 1;
        }
    }

    fn went(&mut self, case: usize, at: Verifying) {
        match at {
            Verifying::Done(verification) => self.came_to(case, verification),
            Verifying::Ask(asked) => {
                self.underway = Some(Underway {
                    case,
                    asked,
                    tries: 0,
                    out: 0,
                    sent_ms: 0,
                    again_ms: 0,
                });
            }
        }
    }

    /// The next try of the ask under way, if one is due. One that has had all its tries is never answered.
    fn next_try(&mut self) -> Option<Request> {
        let now = self.now_ms;
        let underway = self.underway.as_mut()?;
        let due = if underway.out == 0 {
            underway.again_ms
        } else {
            underway.sent_ms.saturating_add(PATIENCE_MS)
        };
        if now < due {
            return None;
        }
        if underway.tries >= TRIES {
            let given_up = self.underway.take()?;
            let (case, asked) = (given_up.case, given_up.asked);
            let at = self.door.heard(asked, None);
            if at == Verifying::Done(Verification::Unavailable) {
                self.shown.unavailable += 1;
            } else {
                let what = self.stage.cases[case].what;
                self.broken = Some(format!("{what}: an ask nothing answered read as {at:?}"));
            }
            return None;
        }
        underway.tries += 1;
        underway.out += 1;
        underway.sent_ms = now;
        Some(Request {
            actor: underway.asked.log.clone(),
            body: underway.asked.body.clone(),
        })
    }

    /// An ask by this caller of its log, under a key of its own.
    fn by_caller(
        &mut self,
        found: &VerifiedCaller,
        action: PlatformAction,
        asked: Vec<(String, Value)>,
        owed: Owed,
    ) -> Option<Request> {
        self.next_key += 1;
        let key = self.next_key;
        self.checks.asked_as.insert(key.to_string(), found.principal.clone());
        let body = asking(key, found, action, asked).to_bytes().ok()?;
        self.owed.insert(body.clone(), owed);
        Some(Request {
            actor: self.stage.tenant.log.clone(),
            body,
        })
    }

    /// The door's other two steps, which touch nothing, and what a verified caller then asks of its log.
    fn what_it_asks(&mut self, case: usize, found: &VerifiedCaller, rng: &mut Schedule) -> Option<Request> {
        self.hold_its_moves(case, found);
        let platform = found.principal.kind() == CallerKind::Platform;
        let makes_apps = matches!(self.stage.cases[case].want, Want::Is { makes_apps: true, .. });
        match rng.choose(3) {
            0 => {
                let mut bytes = [0; 12];
                for byte in &mut bytes {
                    *byte = u8::try_from(rng.choose(256)).unwrap_or(0);
                }
                self.next_key += 1;
                let pending = self.door.identity_ask(found, self.next_key, &Nonce(bytes));
                let no_person = matches!(found.principal.kind(), CallerKind::Platform | CallerKind::Anonymous);
                if pending.is_some() == no_person {
                    self.broken = Some(format!("{found:?} and the door's identity ask is {pending:?}"));
                }
                let pending = pending?;
                self.owed.insert(pending.body.clone(), Owed::Recorded);
                Some(Request {
                    actor: pending.log,
                    body: pending.body,
                })
            }
            1 if !platform => {
                let at = rng.choose(self.stage.only_the_platform.len());
                let (action, asked) = self.stage.only_the_platform[at].clone();
                self.by_caller(found, action, asked, Owed::NotAllowed)
            }
            _ => {
                let readable = format!("load_{}", self.next_key);
                let asked = input([(field::READABLE_NAME, text(&readable))]);
                let owed = if makes_apps { Owed::Commits } else { Owed::NotAllowed };
                self.by_caller(found, PlatformAction::CreateApp, asked, owed)
            }
        }
    }

    /// A move names its caller as the door found it, for the policy to read its kind, and what arrives with it is
    /// read again: naming a tenant this caller is not in makes no move.
    fn hold_its_moves(&mut self, case: usize, found: &VerifiedCaller) {
        let Case { what, arrival, .. } = &self.stage.cases[case];
        let reserved = |key: &str| asked_move("Approve", "n", key, vec![]);
        let may_press = found.principal.kind() == CallerKind::Person;
        match self
            .door
            .move_from(found, arrival, reserved("under-faults"), &self.policy)
        {
            Ok(request) if may_press && request.principal == found.principal => {}
            Err(CallerRefusal::NoPermitForKind) if !may_press => {}
            other => {
                self.broken = Some(format!(
                    "under faults, {what}'s move reserved for a person got {other:?}"
                ));
            }
        }
        let naming = Arrival {
            named_tenants: vec![self.stage.stranger.id],
            ..arrival.clone()
        };
        match self.door.move_from(found, &naming, reserved("naming"), &self.policy) {
            Err(CallerRefusal::NamesAnotherTenant) => {}
            other => {
                self.broken = Some(format!("under faults, {what}'s move naming a stranger got {other:?}"));
            }
        }
    }

    fn answered(&mut self, actor: &str, body: &[u8], reply: &[u8]) -> Result<(), String> {
        let now = self.now_ms;
        if let Some(underway) = self.underway.as_mut().filter(|underway| underway.asked.body == body) {
            underway.out = underway.out.saturating_sub(1);
            // A takeover may have aimed it at another actor, which says nothing of the log it asked.
            if underway.asked.log != actor {
                underway.again_ms = now.saturating_add(Self::wait_after(underway.tries));
                return Ok(());
            }
            let Some(answered) = self.underway.take() else {
                return Ok(());
            };
            let (case, asked) = (answered.case, answered.asked);
            let at = self.door.heard(asked, Some(reply));
            if at == Verifying::Done(Verification::Unavailable) {
                let what = self.stage.cases[case].what;
                return Err(format!("{what}: its log answered, and that read as unavailable"));
            }
            self.went(case, at);
            return Ok(());
        }
        let Some(owed) = self.owed.get(body).copied() else {
            return Ok(());
        };
        if self.stage.tenant.log != actor {
            return Ok(());
        }
        let said = PlatformReply::from_bytes(reply).map_err(|error| format!("a reply did not read: {}", error.0))?;
        let as_owed = matches!(
            (owed, &said),
            (Owed::Commits | Owed::Recorded, PlatformReply::Applied { .. })
                | (
                    Owed::Recorded,
                    PlatformReply::Refused {
                        reason: PlatformRefusal::AlreadyRecorded,
                        ..
                    },
                )
                | (
                    Owed::NotAllowed,
                    PlatformReply::Refused {
                        reason: PlatformRefusal::NotAllowed,
                        ..
                    },
                )
        );
        if !as_owed {
            return Err(format!("under faults, an ask that owed {owed:?} got {said:?}"));
        }
        self.shown.asked_of_a_log += 1;
        Ok(())
    }

    /// A caller heard a try failed. To the door, that is no answer, and so unavailable, at whatever step it is on.
    fn not_answered(&mut self, body: &[u8]) {
        let now = self.now_ms;
        let Some(underway) = self.underway.as_mut().filter(|underway| underway.asked.body == body) else {
            return;
        };
        underway.out = underway.out.saturating_sub(1);
        underway.again_ms = now.saturating_add(Self::wait_after(underway.tries));
        let (case, asked) = (underway.case, underway.asked.clone());
        self.shown.lost += 1;
        let at = self.door.heard(asked, None);
        if at != Verifying::Done(Verification::Unavailable) {
            let what = self.stage.cases[case].what;
            self.broken = Some(format!("{what}: a lost ask read as {at:?}"));
        }
    }
}

impl Scenario for Load<'_> {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        if let Some((case, found)) = self.verified.take()
            && let Some(request) = self.what_it_asks(case, &found, rng)
        {
            return Some(request);
        }
        if self.underway.is_none() {
            let case = rng.choose(self.stage.cases.len());
            self.shown.begun += 1;
            let at = self.door.begin(&self.stage.cases[case].arrival, self.now_ms);
            self.went(case, at);
        }
        self.next_try()
    }
    fn heard(&mut self, event: &Event, world: &SimWorld<'_>) -> Result<(), String> {
        self.now_ms = world.elapsed_ms();
        self.checks.heard(event, world)?;
        match event {
            Event::Answered { actor, body, reply, .. } => self.answered(actor, body, reply),
            Event::NotAnswered { body, .. } => {
                self.not_answered(body);
                Ok(())
            }
            _ => Ok(()),
        }
    }
    fn in_node(&mut self, node: &NodeView<'_>) -> Result<(), String> {
        self.checks.in_node(node)
    }
    fn across_nodes(&mut self, _: &SimWorld<'_>) -> Result<(), String> {
        self.broken.take().map_or(Ok(()), Err)
    }
}

fn script(world: &mut World<PlatformMachine>, door: &CallerDoor, seed: u64, shown: &mut Shown) -> Result<(), Stop> {
    let stage = stage(world, door, seed)?;
    let stranger_held = world.log_of(&stage.stranger.log)?.len();
    let next_key = world.next_key_from_here();
    let mut load = Load {
        checks: &mut world.checks,
        door,
        stage: &stage,
        policy: notes().policy,
        underway: None,
        verified: None,
        owed: BTreeMap::new(),
        next_key,
        now_ms: 0,
        broken: None,
        shown: Shown::default(),
    };
    world.sim.run(&mut load)?;
    let seen = load.shown;
    shown.begun += seen.begun;
    shown.verified += seen.verified;
    shown.refused += seen.refused;
    shown.unavailable += seen.unavailable;
    shown.lost += seen.lost;
    shown.asked_of_a_log += seen.asked_of_a_log;
    shown.faults += world.sim.fired().values().sum::<u64>();

    // With the faults over, each comes to exactly what it should, and nothing remembers them.
    world.faults_over()?;
    for Case { what, arrival, want } in &stage.cases {
        let came_to = world.verify(door, arrival)?;
        if !want.agrees(&came_to) {
            return Err(
                format!("with the faults over, {what} should come to {want:?}, and came to {came_to:?}").into(),
            );
        }
    }

    // A caller of a tenant made its apps there, nothing only the platform writes, and touched no one else's log.
    let create_app = PlatformAction::CreateApp.word();
    for commit in world.log_of(&stage.tenant.log)? {
        if commit.principal.kind() != CallerKind::Platform && commit.action.as_str() != create_app {
            return Err(format!(
                "{} at {} is in a tenant's log, by {:?}",
                commit.action.as_str(),
                commit.position,
                commit.principal
            )
            .into());
        }
    }
    if world.log_of(&stage.stranger.log)?.len() != stranger_held {
        return Err("the log of a tenant no case acts in moved".into());
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let mut shown = Shown::default();
    let mut traces = vec![];
    for one in seed..seed.saturating_add(MOST_SEEDS) {
        let options = Options {
            steps: STEPS,
            ..Options::default()
        };
        let door = door_of(one);
        let went =
            in_a_world::<PlatformMachine, _>(one, options, &mut traces, |world| script(world, &door, one, &mut shown));
        if went.is_err() {
            return ended(&traces, went);
        }
        if shown.enough() {
            return ended(&traces, Ok(()));
        }
    }
    Ending::failed(
        folded(&traces),
        format!("over {MOST_SEEDS} seeds under faults, the door was not tried enough: {shown:?}"),
    )
}
