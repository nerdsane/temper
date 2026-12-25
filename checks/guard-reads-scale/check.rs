//! `checks/49-guard-reads-scale` (S-READ-01): what one move's decision costs on an actor of many records grows with the
//! records it reads, once each, and not with their square or with how often the authorizer is asked again of the same rows.
//!
//! On a shelf of books (shelf.qnt), through the one generator, the one loader and the production machine under the app's
//! own Cedar authorizer, each asked as `POST /api/authorize` asks (`AskedMove`):
//! 1. A book's lend reads every other book of its shelf. The read authorization decides each row for the caller, and asks Cedar
//!    only what can differ between rows: with every read statement unconditional, a handful of evaluations for the whole
//!    table (`MOST_CEDAR`), not one for each of its `BIG` rows. Until 11 December 2026 each row asked Cedar again, and an
//!    actor of 550 child records spent seconds deciding one move (t-v2-authorize-held-fold).
//! 2. A table's ids become a set, as every rule and guard over a table reads them, in time near-linear in their number:
//!    sixteen times the ids take at most `MAX_RATIO` times as long. Until then the set grew one insertion at a time, each
//!    compared with every id before it, and a step reading hundreds of rows spent most of its time there.
//! 3. The decisions are the step's and the policy's as they were: a lend is allowed while every book is in and refused
//!    by its guard's sentence once another is lent; under a policy that lets no one read a book, a lend is refused by the
//!    policy; a shelve, whose rule reads the books' ids, is allowed; and a set built at once holds what inserting each in
//!    turn leaves, among values that repeat and values too deep to have a form.
//!
//! Exit 1 means a promise is broken; anything else that stops this is no finding, and exits 2.

use std::collections::BTreeMap;
use std::process::ExitCode;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use temper_check::loader::{BundleFile, load};
use temper_check::loader_checks::Ceilings;
use temper_ir::kinds::App;
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::limits::{DESTINATION_DEADLINE_CEILING, FORM_DEPTH, POLICY_WORK};
use temper_ir::sorted::SortedSet;
use temper_ir::values::{Int, Name, OpaqueId, Value};
use temper_kernel::asked::{AskedAnswer, AskedMove};
use temper_kernel::caller::CauseStanding;
use temper_kernel::commit::{StatelessAuthorizer, MoveMachine, MoveReply, MoveRequest, RefusedFor, Serving};
use temper_kernel::policy::{
    Authority, ChangeRequest, DecidedBy, PartRequest, PolicyAnswer, Authorizer, PolicyRequest, ReadAnswer, ReadRequest,
};
use temper_kernel::{ActorMachine, MachineError, Row, Txn};
use temper_policy::{CedarAuthorizer, ListAuthorizer};
use temper_step::TransitionTable;
use temper_step::authorized::{Authorized, NotAuthorized, WriteRecord};

const SHELF: &str = include_str!("shelf.qnt");
const SMALL: usize = 60;
const BIG: usize = 960;
/// The ids of the smaller set; the larger holds sixteen times as many.
const IDS: usize = 1_000;
/// Sixteen times the ids: a near-linear build takes some sixteen to twenty times as long, a quadratic one hundreds.
const MAX_RATIO: f64 = 48.0;
/// Cedar evaluations one lend's guard read may ask, however many books its shelf holds.
const MOST_CEDAR: u64 = 4;
const LENT_AT_A_TIME: &str = "One book of a shelf is lent at a time.";

/// Cedar's evaluations for reads, through the authorizer and each list authorizer it prepares.
static CEDAR: AtomicU64 = AtomicU64::new(0);

struct Stopped(String);

impl From<MachineError> for Stopped {
    fn from(why: MachineError) -> Self {
        Self(format!("{why:?}"))
    }
}

/// The app's own authorizer, counting the Cedar evaluations its reads take; it answers as the authorizer does.
#[derive(Debug)]
struct Counted(CedarAuthorizer);

#[derive(Debug)]
struct CountedList(ListAuthorizer);

impl Authorizer for Counted {
    fn decide(&self, request: &PolicyRequest) -> PolicyAnswer {
        self.0.decide(request)
    }
    fn authorize(&self, request: &PolicyRequest, position: u64) -> Result<Authorized<WriteRecord>, NotAuthorized> {
        self.0.authorize(request, position)
    }
    fn decided_by(&self, request: &PolicyRequest) -> DecidedBy {
        self.0.decided_by(request)
    }
    fn readable(&self, request: &ReadRequest) -> ReadAnswer {
        let (answer, count) = self.0.readable_counted(request);
        CEDAR.fetch_add(count.authorizer_calls, Ordering::Relaxed);
        answer
    }
    fn read_decided_by(&self, request: &ReadRequest) -> DecidedBy {
        self.0.read_decided_by(request)
    }
    fn part_readable(&self, request: &PartRequest) -> PolicyAnswer {
        self.0.part_readable(request)
    }
    fn change_permitted(&self, request: &ChangeRequest) -> PolicyAnswer {
        self.0.change_permitted(request)
    }
    fn of_nothing(&self) -> StatelessAuthorizer<'_> {
        self.0.of_nothing()
    }
    /// The list authorizer the Cedar authorizer prepares, as it prepares it, counted the same way.
    fn for_list(&self, template: &ReadRequest) -> Option<Box<dyn Authorizer>> {
        self.0.for_list(template)?;
        let list = self.0.list_authorizer(template);
        CEDAR.fetch_add(list.prep_eval_count().authorizer_calls, Ordering::Relaxed);
        Some(Box::new(CountedList(list)))
    }
    fn for_conversion(&self) -> Option<Box<dyn Authorizer>> {
        self.0.for_conversion()
    }
}

impl Authorizer for CountedList {
    fn decide(&self, request: &PolicyRequest) -> PolicyAnswer {
        self.0.decide(request)
    }
    fn authorize(&self, request: &PolicyRequest, position: u64) -> Result<Authorized<WriteRecord>, NotAuthorized> {
        self.0.authorize(request, position)
    }
    fn decided_by(&self, request: &PolicyRequest) -> DecidedBy {
        self.0.decided_by(request)
    }
    fn readable(&self, request: &ReadRequest) -> ReadAnswer {
        let (answer, count) = self.0.readable_counted(request);
        CEDAR.fetch_add(count.authorizer_calls, Ordering::Relaxed);
        answer
    }
    fn read_decided_by(&self, request: &ReadRequest) -> DecidedBy {
        self.0.read_decided_by(request)
    }
    fn part_readable(&self, request: &PartRequest) -> PolicyAnswer {
        self.0.part_readable(request)
    }
    fn change_permitted(&self, request: &ChangeRequest) -> PolicyAnswer {
        self.0.change_permitted(request)
    }
    fn of_nothing(&self) -> StatelessAuthorizer<'_> {
        self.0.of_nothing()
    }
    fn for_list(&self, template: &ReadRequest) -> Option<Box<dyn Authorizer>> {
        self.0.for_list(template)
    }
    fn for_conversion(&self) -> Option<Box<dyn Authorizer>> {
        self.0.for_conversion()
    }
}

/// The actor's store, in memory.
#[derive(Default)]
struct Seam {
    rows: BTreeMap<Vec<u8>, Vec<u8>>,
    now_ms: u64,
}

impl Txn for Seam {
    fn in_files(&self) -> Result<temper_kernel::InFiles, temper_kernel::MachineError> {
        Ok(temper_kernel::InFiles::AT_ONCE)
    }

    fn now(&self) -> u64 {
        self.now_ms
    }
    fn epoch(&self) -> u64 {
        1
    }
    fn get(&mut self, key: &[u8]) -> Result<Option<Vec<u8>>, MachineError> {
        Ok(self.rows.get(key).cloned())
    }
    fn put(&mut self, key: &[u8], value: &[u8]) -> Result<(), MachineError> {
        self.rows.insert(key.to_vec(), value.to_vec());
        Ok(())
    }
    fn delete(&mut self, key: &[u8]) -> Result<(), MachineError> {
        self.rows.remove(key);
        Ok(())
    }
    fn list(&mut self, prefix: &[u8], start: &[u8], most: usize) -> Result<Vec<Row>, MachineError> {
        let mut out = Vec::new();
        for (key, value) in self.rows.range(start.to_vec()..) {
            if key.starts_with(prefix) {
                out.push((key.clone(), value.clone()));
                if out.len() >= most {
                    break;
                }
            } else if key.as_slice() > prefix {
                break;
            }
        }
        Ok(out)
    }
    fn send(&mut self, _to: &str, _id: u64, _body: Vec<u8>) -> Result<(), MachineError> {
        Ok(())
    }
    fn set_timer(
        &mut self,
        _name: &str,
        _deadline_ms: u64,
        _payload: &[u8],
        _retries: u32,
    ) -> Result<(), MachineError> {
        Ok(())
    }
    fn cancel_timer(&mut self, _name: &str) -> Result<(), MachineError> {
        Ok(())
    }
}

fn person() -> Principal {
    let id = OpaqueId::new("person".to_string());
    Principal::verified(CallerKind::Person, id.clone(), Some(id))
}

fn name(text: &str) -> Result<Name, Stopped> {
    Name::parse(text).map_err(|why| Stopped(format!("{text} is no name: {why:?}")))
}

/// The fixture through the one generator and the one loader, as an author's file is admitted.
fn loaded(text: &str) -> Result<App, Stopped> {
    let written = text.to_string();
    let files = [BundleFile {
        path: "shelf.qnt".to_string(),
        text: written,
    }];
    let ceilings = Ceilings {
        destination_deadline: DESTINATION_DEADLINE_CEILING.value(),
    };
    load(&files, &ceilings)
        .map(|admitted| admitted.ir)
        .map_err(|why| Stopped(format!("the one loader refused it: {why:?}")))
}

/// One shelf's actor under the app's own policy, through the production machine.
struct Shelf {
    machine: MoveMachine,
    seam: Seam,
    moves: usize,
}

impl Shelf {
    /// A shelf of `books` books, each in.
    fn of(app: &App, books: usize) -> Result<Self, Stopped> {
        let serving = Serving {
            bundle: "a fixture's bundle".to_string(),
            control_position: 0,
        };
        let authorizer = Counted(CedarAuthorizer::new(app, POLICY_WORK.value()));
        let machine = MoveMachine::new(TransitionTable::new(app.clone()), serving)
            .under_policy(Box::new(authorizer), Authority::default());
        let mut shelf = Self {
            machine,
            seam: Seam {
                now_ms: 10_000,
                ..Seam::default()
            },
            moves: 0,
        };
        shelf.applied("Shelf", "put_up", "s1", Vec::new())?;
        for book in 0..books {
            shelf.applied("Shelf", "shelve", "s1", part(book))?;
        }
        Ok(shelf)
    }

    fn request(
        &mut self,
        set: &str,
        action: &str,
        record: &str,
        input: Vec<(String, Value)>,
    ) -> Result<MoveRequest, Stopped> {
        self.moves += 1;
        Ok(MoveRequest {
            set: name(set)?,
            action: name(action)?,
            record: OpaqueId::new(record.to_string()),
            input,
            principal: person(),
            key: format!("move-{}", self.moves),
            trace_context: Vec::new(),
            platform_positions: Vec::new(),
            stored_bytes: None,
            only_roles: None,
            standing: CauseStanding::MayNot,
            asked: None,
        })
    }

    /// This move, committed.
    fn applied(&mut self, set: &str, action: &str, record: &str, input: Vec<(String, Value)>) -> Result<(), Stopped> {
        self.seam.now_ms += 1_000;
        let request = self.request(set, action, record, input)?;
        let reply = MoveReply::from_bytes(&self.machine.handle(&request.to_bytes()?, &mut self.seam)?)?;
        match reply {
            MoveReply::Applied { .. } => Ok(()),
            other => Err(Stopped(format!("{set} {record}'s {action} was not applied: {other:?}"))),
        }
    }

    /// What the actor says of this move, asked as `POST /api/authorize` asks, with the Cedar evaluations it took.
    fn asked(
        &mut self,
        set: &str,
        action: &str,
        record: &str,
        input: Vec<(String, Value)>,
    ) -> Result<(AskedAnswer, u64), Stopped> {
        let request = self.request(set, action, record, input)?;
        let asked = AskedMove {
            requests: vec![request],
            repeat_only: false,
            under: 0,
        };
        let bytes = asked.to_bytes()?;
        let before = CEDAR.load(Ordering::Relaxed);
        let reply = self.machine.handle(&bytes, &mut self.seam)?;
        Ok((
            AskedAnswer::only_from_bytes(&reply)?,
            CEDAR.load(Ordering::Relaxed) - before,
        ))
    }
}

fn part(book: usize) -> Vec<(String, Value)> {
    vec![("part".to_string(), Value::Text(format!("b{book:04}").into()))]
}

fn book(at: usize) -> String {
    format!("s1.b{at:04}")
}

fn allowed(answer: &AskedAnswer) -> bool {
    matches!(answer, AskedAnswer::Allowed { .. })
}

fn refused_by_guard(answer: &AskedAnswer, sentence: &str) -> bool {
    matches!(answer, AskedAnswer::Refused { reason: RefusedFor::Guard { sentence: said }, .. } if said.0.as_str() == sentence)
}

/// 1 and 3: the lend's guard read of every other book, its Cedar evaluations and its answers.
fn lends(app: &App, broken: &mut Vec<String>) -> Result<(), Stopped> {
    let mut shelf = Shelf::of(app, BIG)?;
    let (answer, cedar) = shelf.asked("Book", "lend", &book(0), Vec::new())?;
    println!(
        "guard-reads-scale: a lend reading {} other books asked Cedar {cedar} times",
        BIG - 1
    );
    if !allowed(&answer) {
        broken.push(format!("a lend with every book in was not allowed: {answer:?}"));
    }
    if cedar > MOST_CEDAR {
        broken.push(format!(
            "a lend's guard read of {} other books asked Cedar {cedar} times (at most {MOST_CEDAR})",
            BIG - 1
        ));
    }
    shelf.applied("Book", "lend", &book(1), Vec::new())?;
    let (answer, _) = shelf.asked("Book", "lend", &book(0), Vec::new())?;
    if !refused_by_guard(&answer, LENT_AT_A_TIME) {
        broken.push(format!(
            "a lend while another book is lent was not refused by its guard: {answer:?}"
        ));
    }
    // A policy that lets no one read a book: the guard's read is refused, and says nothing of the books.
    let unread = SHELF.replace(
        "    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: \"Book\", fields: AllFields }), when: Always },\n",
        "",
    );
    if unread == SHELF {
        return Err(Stopped(
            "the fixture's read statement for books was not found".to_string(),
        ));
    }
    let mut shelf = Shelf::of(&loaded(&unread)?, SMALL)?;
    let (answer, cedar) = shelf.asked("Book", "lend", &book(0), Vec::new())?;
    if !matches!(
        answer,
        AskedAnswer::Refused {
            reason: RefusedFor::PolicyRefused,
            ..
        }
    ) {
        broken.push(format!(
            "a lend whose caller may read no book was not refused by the policy: {answer:?}"
        ));
    }
    if cedar > MOST_CEDAR {
        broken.push(format!(
            "a refused guard read asked Cedar {cedar} times (at most {MOST_CEDAR})"
        ));
    }
    Ok(())
}

/// 3: a shelve, whose step reads the books' ids in a rule, is allowed as it was.
fn shelves(app: &App, broken: &mut Vec<String>) -> Result<(), Stopped> {
    let mut shelf = Shelf::of(app, SMALL)?;
    let (answer, _) = shelf.asked("Shelf", "shelve", "s1", part(SMALL))?;
    if !allowed(&answer) {
        broken.push(format!(
            "a new book's shelve on a shelf of {SMALL} was not allowed: {answer:?}"
        ));
    }
    Ok(())
}

/// 2: the time a table's ids take to become a set, against their number; the middle of three builds.
fn ids(broken: &mut Vec<String>) -> Result<(), Stopped> {
    let books = name("Book")?;
    let mut times = Vec::new();
    for count in [IDS, 16 * IDS] {
        let ids: Vec<Value> = (0..count)
            .map(|at| Value::Id {
                record: books.clone(),
                id: OpaqueId::new(format!("s1.b{at}")),
            })
            .collect();
        let mut took: Vec<Duration> = Vec::new();
        for _ in 0..3 {
            let started = Instant::now();
            let set: SortedSet<Value> = ids.clone().into_iter().collect();
            took.push(started.elapsed());
            if set.len() != count {
                broken.push(format!("{count} distinct ids became a set of {}", set.len()));
            }
        }
        took.sort();
        times.push(took[1]);
    }
    let ratio = times[1].as_secs_f64() / times[0].as_secs_f64().max(1e-9);
    println!(
        "guard-reads-scale: {IDS} ids became a set in {:.2} ms, {} in {:.2} ms ({ratio:.1}x)",
        times[0].as_secs_f64() * 1e3,
        16 * IDS,
        times[1].as_secs_f64() * 1e3
    );
    if ratio > MAX_RATIO {
        broken.push(format!(
            "{} ids took {ratio:.1}x as long to become a set as {IDS} (at most {MAX_RATIO:.1}x)",
            16 * IDS
        ));
    }
    Ok(())
}

/// 3: a set built at once is the set inserting each in turn leaves.
fn sets(broken: &mut Vec<String>) -> Result<(), Stopped> {
    let books = name("Book")?;
    let deep = |seed: i128| {
        let mut value = Value::Int(Int::from_i128(seed));
        for _ in 0..=FORM_DEPTH.value().0 {
            value = Value::List(vec![value]);
        }
        value
    };
    let mut seed: u64 = 7;
    for round in 0..200 {
        let mut items = Vec::new();
        for _ in 0..(round % 23) {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            let pick = i128::from(seed >> 59);
            items.push(match pick % 4 {
                0 => Value::Int(Int::from_i128(pick)),
                1 => Value::Text(format!("t{}", pick % 5).into()),
                2 => Value::Id {
                    record: books.clone(),
                    id: OpaqueId::new(format!("s1.b{}", pick % 6)),
                },
                _ => deep(pick % 3),
            });
        }
        let mut inserted = SortedSet::new();
        for item in items.clone() {
            inserted.insert(item);
        }
        let collected: SortedSet<Value> = items.clone().into_iter().collect();
        if collected != inserted {
            broken.push(format!(
                "a set built at once differs from inserting each in turn, of {items:?}"
            ));
            return Ok(());
        }
    }
    Ok(())
}

fn check(broken: &mut Vec<String>) -> Result<(), Stopped> {
    let app = loaded(SHELF)?;
    sets(broken)?;
    ids(broken)?;
    lends(&app, broken)?;
    shelves(&app, broken)
}

fn main() -> ExitCode {
    let mut broken = Vec::new();
    if let Err(Stopped(why)) = check(&mut broken) {
        eprintln!("guard-reads-scale: could not run: {why}");
        return ExitCode::from(2);
    }
    if broken.is_empty() {
        println!("guard-reads-scale: ok");
        return ExitCode::SUCCESS;
    }
    for why in &broken {
        println!("guard-reads-scale: {why}");
    }
    ExitCode::from(1)
}
