//! covers = ["S-READ-01", "S-AUTH-11"]
//! route = "dst"
//!
//! A read is decided for who asks it, as a move is: by kind, by an agent's kind, by whom it acts for, by its grants, by
//! its cause and by the time, on the real machine under the real door, on every node, whatever the faults do. A read's
//! caller reaches the door as what it is, so a read statement for apps says nothing to a person who has the same id. A
//! forbid on a read stops what it names. A read no statement can decide is said to be that: it gives no field, it is no
//! refusal and it is not absent (S-AUTH-11).
//!
//! A guard's read is decided the same way, as what caused the move and whichever row the move is on, of each row of
//! the table it reads but the move's own, of the field it reads, in each of its requires. A caller who may read a row's
//! other field, or another row, or who may read nothing the first require reads, is refused by policy, and hears
//! nothing of what the guard would say. A guard's read that can't be decided ends the move as an engine error. A read
//! and a statement that say how long a record has stood read the time as it is then.
//!
//! The machine is the one every node runs, over the app as admission stores it, and who is in which group is what the
//! app's owner gave on its control actor's log, which each node hears and decides under.
use std::collections::{BTreeMap, BTreeSet};

use temper_ir::encoding::value_to_ir_bytes;
use temper_ir::kinds::action::{Action, Effect, FollowOn, Require, Sources, Target};
use temper_ir::kinds::expr::{BinaryOp, Context, Expr, UnaryOp};
use temper_ir::kinds::policy::{
    ActionRef, Decision, Grantable, GroupRef, Policy, ReadFields, RecordRef, Statement, What, Who,
};
use temper_ir::kinds::principal::{CallerKind, Cause, Principal};
use temper_ir::kinds::record::{Field, Record, Stamp};
use temper_ir::kinds::timer::{Timer, TimerWhen};
use temper_ir::kinds::{App, Sentence};
use temper_ir::limits::{DepthLeft, RECURSION};
use temper_ir::schema::{InputKey, InputSchema, InputSource, ServerSource};
use temper_ir::values::{Int, Name, OpaqueId, Type, Value};
use temper_kernel::commit::{CommitRecord, MoveReply, MoveRequest, RefusedFor, Serving};
use temper_kernel::control::GrantAsked;
use temper_kernel::log::LOG_PREFIX;
use temper_kernel::outcome::{FailureCode, ReadOutcome, ReadRequest};
use temper_kernel::platform::PlatformMachine;
use temper_kernel::served::HeldBundle;
use temper_sim::{Event, Failure, NodeView, Options, Request, Scenario, Schedule, Sim, World};

use crate::Ending;
use crate::grants::{CONTROL, asked_until_answered, owner_gives};

const BOOK: &str = "Book";
const ENTRY: &str = "Entry";
const OPEN: &str = "BookOpen";
const PEEK: &str = "BookPeek";
const FILL: &str = "BookFill";
/// A move a statement lets through once a record has stood a while.
const STIR: &str = "BookStir";
/// A move of an entry, whose guard reads another entry.
const ENTRY_PEEK: &str = "EntryPeek";
/// Arms `ON_ITS_FIRE` as whoever asks it.
const ARM: &str = "BookArm";
/// A move a statement on what it reads lets through as a fire and not on a request.
const ON_ITS_FIRE: &str = "BookOnItsFire";
const SOON: &str = "soon";
/// How long after its arming a fire comes due, and how long a script lets time pass.
const SOON_MS: i128 = 2_000;
const A_WHILE_MS: u64 = 3_000;
const A_WAIT_MS: u64 = 30_000;
const MOST_WAITS: usize = 8;
const STATUS: &str = "status";
const OWNER: &str = "owner";
const FOR_AGENTS: &str = "for_agents";
const FOR_A_KIND: &str = "for_a_kind";
const FOR_APPS: &str = "for_apps";
const WHILE_ASKED: &str = "while_asked";
const WHILE_NOW: &str = "while_now";
const BARRED: &str = "barred";
const BROKEN: &str = "broken";
const PRICE: &str = "price";
const NOTE: &str = "note";
const SHOWN: &str = "shown";
const WHICH: &str = "which";
const LIVE: &str = "Live";
const AUDITOR: &str = "auditor";
/// What no refusal may ever hold.
const THE_PRICE: &str = "entry-price-canary";
const THE_BOOK: &str = "book-1";
/// What the kernel's one way of making a child's id makes of the book's id and a part.
const ENTRY_SHOWN: &str = "book-1.a";
const ENTRY_HIDDEN: &str = "book-1.b";
const ANN: &str = "ann";
const BOB: &str = "bob";
const BARB: &str = "barb";
const ERIN: &str = "erin";
const READER: &str = "reader";
const PRICER: &str = "pricer";
const FIRST_ROW_ONLY: &str = "first-row-only";
/// A person who may read an entry's note only as a fire.
const BEA: &str = "bea";
const AGENT_OF_ANN: &str = "agent-of-ann";
const AGENT_OF_BOB: &str = "agent-of-bob";
const AUDITOR_OF_ANN: &str = "auditor-of-ann";
const AUDITOR_OF_BOB: &str = "auditor-of-bob";
const AN_APP: &str = "an-app";
const THE_PLATFORM: &str = "the-platform";
const NO_ONE: &str = "no-one";
const IN_BARRED_GROUP: &str = "barred_people";
const IN_BREAKERS: &str = "breakers";
const IN_READERS: &str = "readers";
const IN_PRICERS: &str = "pricers";
const IN_FIRST_ROW: &str = "first_row";
/// The app's first owner, who gives its grants.
const OLGA: &str = "olga";
/// The tenant and app this app is, as the kernel writes a name.
const TENANT: u128 = 6;
const APP: u128 = 61;

fn name(text: &str) -> Name {
    Name::parse(text).expect("a name in this app is a name")
}

fn id(text: &str) -> OpaqueId {
    OpaqueId::new(text.to_owned())
}

fn text(value: &str) -> Expr {
    Expr::Literal(Value::Text(value.into()))
}

fn field(called: &str, ty: Type) -> Field {
    Field {
        name: name(called),
        ty,
        index: false,
        server_derived: false,
        personal_to: None,
        initial: None,
        elements_owned_by: None,
        third_party: None,
        short_lived: None,
        sentence: None,
    }
}

fn record_type(called: &str, parent: Option<&str>, more: Vec<Field>) -> Record {
    let live: BTreeMap<Name, Option<Type>> = [(name(LIVE), None)].into();
    let mut fields = vec![field(STATUS, Type::Sum(live.into()))];
    fields.extend(more);
    Record {
        name: name(called),
        fields,
        status: name(STATUS),
        status_sentences: Default::default(),
        superstates: vec![],
        alternate_ids: vec![],
        parent: parent.map(name),
    }
}

fn live() -> Expr {
    Expr::Variant {
        name: name(LIVE),
        payload: None,
    }
}

fn set(called: &str, value: Expr) -> Effect {
    Effect::Set {
        on: Target::This,
        field: name(called),
        value,
    }
}

fn its_field(of: &str, called: &str) -> Expr {
    Expr::Field {
        of: Box::new(Expr::This),
        record: name(of),
        field: name(called),
    }
}

/// A require of the book that holds for anyone, and reads nothing.
fn holds_for_anyone() -> Require {
    Require {
        condition: Expr::Literal(Value::Bool(true)),
        sentence: Sentence("a book can be peeked at".into()),
    }
}

/// Follows a reference its caller sets to an entry of the book, and says one thing of what it finds.
fn the_entry_is_cheap() -> Require {
    let the_entry = Expr::Binary(
        BinaryOp::Get,
        Box::new(Expr::Table(name(ENTRY))),
        Box::new(Expr::Input(name(WHICH))),
    );
    let price = Expr::Field {
        of: Box::new(the_entry),
        record: name(ENTRY),
        field: name(PRICE),
    };
    Require {
        condition: Expr::Binary(BinaryOp::Equal, Box::new(price), Box::new(text("cheap"))),
        sentence: Sentence("only a cheap entry can be peeked at".into()),
    }
}

/// As that, of its note, which no statement lets a caller read on a request.
fn the_entrys_note_is_cheap() -> Require {
    let the_entry = Expr::Binary(
        BinaryOp::Get,
        Box::new(Expr::Table(name(ENTRY))),
        Box::new(Expr::Input(name(WHICH))),
    );
    let note = Expr::Field {
        of: Box::new(the_entry),
        record: name(ENTRY),
        field: name(NOTE),
    };
    Require {
        condition: Expr::Binary(BinaryOp::Equal, Box::new(note), Box::new(text("cheap"))),
        sentence: Sentence("only a cheap note can be looked at".into()),
    }
}

fn spawned(part: &str, shown: bool) -> Effect {
    Effect::Spawn {
        record: name(ENTRY),
        id: Expr::Binary(BinaryOp::ChildId, Box::new(Expr::This), Box::new(text(part))),
        fields: [
            (name(STATUS), live()),
            (name(PRICE), text(THE_PRICE)),
            (name(NOTE), text("a note")),
            (name(SHOWN), Expr::Literal(Value::Bool(shown))),
        ]
        .into(),
    }
}

fn an_action(called: &str, sources: Sources, keys: Vec<InputKey>, guard: Vec<Require>, effects: Vec<Effect>) -> Action {
    Action {
        name: name(called),
        record: name(BOOK),
        sources,
        input: InputSchema { keys },
        guard,
        effects,
        follow_ons: vec![],
        published: false,
        sentence: None,
    }
}

fn reads(who: Who, of: &str, fields: &[&str], condition: Option<Expr>) -> Statement {
    Statement {
        decision: Decision::Permit,
        who,
        what: What::Reads {
            record: RecordRef(name(of)),
            fields: ReadFields::Only(fields.iter().map(|one| name(one)).collect()),
        },
        condition,
    }
}

fn group(called: &str) -> Who {
    Who::Group(GroupRef(name(called)))
}

fn two(op: BinaryOp, one: Expr, other: Expr) -> Expr {
    Expr::Binary(op, Box::new(one), Box::new(other))
}

/// What Cedar has no form for, so a statement that reaches it can't be decided.
fn no_form() -> Expr {
    Expr::Bound(name("held"))
}

fn book_statements() -> Vec<Statement> {
    let person = || Who::Caller(CallerKind::Person);
    let acting_for_owner = two(
        BinaryOp::Equal,
        Expr::Context(Context::ActingFor),
        its_field(BOOK, OWNER),
    );
    let its_own = two(
        BinaryOp::Equal,
        Expr::Unary(UnaryOp::PersonOf, Box::new(Expr::Context(Context::Principal))),
        its_field(BOOK, OWNER),
    );
    let made_by_now = two(
        BinaryOp::Greater,
        Expr::Context(Context::Now),
        Expr::Stamp {
            of: Box::new(Expr::This),
            which: Stamp::Created,
        },
    );
    let mut barred = reads(group(IN_BARRED_GROUP), BOOK, &[BARRED], None);
    barred.decision = Decision::Forbid;
    vec![
        reads(person(), BOOK, &[OWNER], Some(its_own)),
        reads(
            Who::Caller(CallerKind::AgentForPerson),
            BOOK,
            &[FOR_AGENTS],
            Some(acting_for_owner),
        ),
        reads(Who::AgentOfKind(name(AUDITOR)), BOOK, &[FOR_A_KIND], None),
        reads(Who::Caller(CallerKind::App), BOOK, &[FOR_APPS], None),
        reads(person(), BOOK, &[WHILE_ASKED], Some(Expr::CausedBy(Cause::Request))),
        reads(person(), BOOK, &[WHILE_NOW], Some(made_by_now)),
        reads(person(), BOOK, &[BARRED], None),
        barred,
        reads(group(IN_BREAKERS), BOOK, &[BROKEN], Some(no_form())),
    ]
}

fn entry_statements() -> Vec<Statement> {
    let shown = its_field(ENTRY, SHOWN);
    vec![
        reads(group(IN_READERS), ENTRY, &[NOTE], None),
        reads(group(IN_PRICERS), ENTRY, &[PRICE, NOTE], None),
        reads(group(IN_FIRST_ROW), ENTRY, &[PRICE, NOTE], Some(shown)),
        reads(group(IN_BREAKERS), ENTRY, &[PRICE], Some(no_form())),
        reads(
            Who::Caller(CallerKind::Person),
            ENTRY,
            &[NOTE],
            Some(Expr::CausedBy(Cause::TimerFire)),
        ),
    ]
}

fn app() -> App {
    let owner_key = InputKey {
        name: name(OWNER),
        ty: Type::User,
        source: InputSource::Server(ServerSource::ActingFor),
    };
    let which = InputKey {
        name: name(WHICH),
        ty: Type::Id(name(ENTRY)),
        source: InputSource::Caller,
    };
    let book_fields = [FOR_AGENTS, FOR_A_KIND, FOR_APPS, WHILE_ASKED, WHILE_NOW, BARRED, BROKEN];
    let mut opened = vec![set(STATUS, live()), set(OWNER, Expr::Input(name(OWNER)))];
    opened.extend(book_fields.map(|one| set(one, text(one))));
    let mut book = vec![field(OWNER, Type::User)];
    book.extend(book_fields.map(|one| field(one, Type::Text)));
    let entry = vec![
        field(PRICE, Type::Text),
        field(NOTE, Type::Text),
        field(SHOWN, Type::Bool),
    ];
    let moves = What::Moves {
        record: RecordRef(name(BOOK)),
        actions: [OPEN, FILL, PEEK, ARM, ON_ITS_FIRE]
            .iter()
            .map(|one| ActionRef(name(one)))
            .collect(),
    };
    let anyone_moves = |kind| Statement {
        decision: Decision::Permit,
        who: Who::Caller(kind),
        what: moves.clone(),
        condition: None,
    };
    let of_an_entry = What::Moves {
        record: RecordRef(name(ENTRY)),
        actions: vec![ActionRef(name(ENTRY_PEEK))],
    };
    let stirred = two(
        BinaryOp::Greater,
        Expr::Context(Context::Now),
        Expr::Stamp {
            of: Box::new(Expr::This),
            which: Stamp::Created,
        },
    );
    let mut statements = vec![
        anyone_moves(CallerKind::Person),
        anyone_moves(CallerKind::AgentForPerson),
        Statement {
            decision: Decision::Permit,
            who: Who::Caller(CallerKind::Person),
            what: of_an_entry,
            condition: None,
        },
        Statement {
            decision: Decision::Permit,
            who: Who::Caller(CallerKind::Person),
            what: What::Moves {
                record: RecordRef(name(BOOK)),
                actions: vec![ActionRef(name(STIR))],
            },
            condition: Some(stirred),
        },
    ];
    statements.extend(book_statements());
    statements.extend(entry_statements());
    App {
        records: vec![record_type(BOOK, None, book), record_type(ENTRY, Some(BOOK), entry)],
        actions: vec![
            an_action(OPEN, Sources::Absent, vec![owner_key], vec![], opened),
            an_action(
                FILL,
                Sources::Statuses(vec![name(LIVE)]),
                vec![],
                vec![],
                vec![spawned("a", true), spawned("b", false)],
            ),
            an_action(
                PEEK,
                Sources::Statuses(vec![name(LIVE)]),
                vec![which.clone()],
                vec![holds_for_anyone(), the_entry_is_cheap()],
                vec![],
            ),
            an_action(STIR, Sources::Statuses(vec![name(LIVE)]), vec![], vec![], vec![]),
            Action {
                record: name(ENTRY),
                ..an_action(
                    ENTRY_PEEK,
                    Sources::Statuses(vec![name(LIVE)]),
                    vec![which.clone()],
                    vec![the_entry_is_cheap()],
                    vec![],
                )
            },
            Action {
                follow_ons: vec![FollowOn::ArmTimer {
                    timer: name(SOON),
                    input: [(name(WHICH), Expr::Input(name(WHICH)))].into(),
                }],
                ..an_action(
                    ARM,
                    Sources::Statuses(vec![name(LIVE)]),
                    vec![which.clone()],
                    vec![],
                    vec![],
                )
            },
            an_action(
                ON_ITS_FIRE,
                Sources::Statuses(vec![name(LIVE)]),
                vec![which],
                vec![the_entrys_note_is_cheap()],
                vec![],
            ),
        ],
        rules: vec![],
        timers: vec![Timer {
            name: name(SOON),
            record: name(BOOK),
            when: TimerWhen::Wait {
                after: Expr::Literal(Value::Milliseconds(Int::from_i128(SOON_MS))),
            },
            fires: name(ON_ITS_FIRE),
        }],
        imports: vec![],
        doors: vec![],
        module_contracts: vec![],
        converters: vec![],
        policy: Policy {
            groups: [IN_BARRED_GROUP, IN_BREAKERS, IN_READERS, IN_PRICERS, IN_FIRST_ROW]
                .map(name)
                .to_vec(),
            roles: vec![],
            statements,
        },
        limits: vec![],
    }
}

/// What the app's owner gives on its control actor's log: each group this scenario names, to who is in it.
fn the_grants() -> Vec<GrantAsked> {
    let grant = |holder: &str, of: &str| GrantAsked::of(id(holder), Grantable::Group(GroupRef(name(of))));
    vec![
        grant(BARB, IN_BARRED_GROUP),
        grant(ERIN, IN_BREAKERS),
        grant(READER, IN_READERS),
        grant(PRICER, IN_PRICERS),
        grant(FIRST_ROW_ONLY, IN_FIRST_ROW),
    ]
}

/// The machine every node runs, for every platform log and every actor of every app it holds.
type Node = PlatformMachine;

/// The name a node holds an actor of this app under, as the kernel writes it.
fn actor_of(called: &str) -> String {
    format!("t{TENANT:032x}-a{APP:032x}-{called}")
}

/// The book's actor.
fn the_book() -> String {
    actor_of(THE_BOOK)
}

/// What every node is started with: this app's IR as admission stores it, under the bundle it serves.
fn held() -> HeldBundle {
    let depth = || DepthLeft::of(RECURSION);
    let stored = value_to_ir_bytes(&app(), depth(), depth()).expect("this app has a stored form");
    let serving = Serving {
        bundle: "bundle-of-books-under-a-door".to_owned(),
        control_position: 1,
    };
    HeldBundle::of_stored(stored.as_slice(), serving)
}

/// Each caller as the door finds it.
fn caller(who: &str) -> Principal {
    let agent = |of: &str, kind: Option<&str>| Principal::verified_agent(id(who), id(of), kind.map(name));
    match who {
        AGENT_OF_ANN => agent(ANN, None),
        AGENT_OF_BOB => agent(BOB, None),
        AUDITOR_OF_ANN => agent(ANN, Some(AUDITOR)),
        AUDITOR_OF_BOB => agent(BOB, Some(AUDITOR)),
        AN_APP => Principal::verified(CallerKind::App, id(who), None),
        THE_PLATFORM => Principal::verified(CallerKind::Platform, id(who), None),
        NO_ONE => Principal::verified(CallerKind::Anonymous, id(who), None),
        _ => Principal::verified(CallerKind::Person, id(who), None),
    }
}

const READS_THE_BOOK: [&str; 12] = [
    ANN,
    BOB,
    BARB,
    ERIN,
    AGENT_OF_ANN,
    AGENT_OF_BOB,
    AUDITOR_OF_ANN,
    AUDITOR_OF_BOB,
    AN_APP,
    THE_PLATFORM,
    NO_ONE,
    READER,
];
const PEEKS: [&str; 7] = [BOB, READER, PRICER, FIRST_ROW_ONLY, ERIN, AGENT_OF_ANN, AUDITOR_OF_BOB];
const ENTRY_PEEKS: [&str; 3] = [BOB, PRICER, FIRST_ROW_ONLY];

/// How a read of the book by this caller must end.
enum Hears {
    Fields(BTreeSet<&'static str>),
    Refused,
    Undecided,
}

fn of_the_book(who: &str) -> Hears {
    let fields = |names: &[&'static str]| Hears::Fields(names.iter().copied().collect());
    let any_person = [WHILE_ASKED, WHILE_NOW, BARRED];
    match who {
        ANN => fields(&[OWNER, WHILE_ASKED, WHILE_NOW, BARRED]),
        BOB | READER => fields(&any_person),
        BARB => fields(&[WHILE_ASKED, WHILE_NOW]),
        ERIN => Hears::Undecided,
        AGENT_OF_ANN => fields(&[FOR_AGENTS]),
        AUDITOR_OF_ANN => fields(&[FOR_AGENTS, FOR_A_KIND]),
        AUDITOR_OF_BOB => fields(&[FOR_A_KIND]),
        AN_APP => fields(&[FOR_APPS]),
        _ => Hears::Refused,
    }
}

/// How a peek by this caller must end: a guard's refusal is what only a caller who may read what it reads may hear.
fn peek_ends(who: &str) -> fn(&RefusedFor) -> bool {
    match who {
        PRICER => |reason| matches!(reason, RefusedFor::Guard { .. }),
        ERIN => |reason| matches!(reason, RefusedFor::EngineError { .. }),
        _ => |reason| matches!(reason, RefusedFor::PolicyRefused),
    }
}

/// How a peek of an entry from another must end. A guard asks of each row but the move's own: a caller who can't read
/// the row the move is on can still make it, and one who can't read any other can't.
fn entry_peek_ends(who: &str, own: &str) -> fn(&RefusedFor) -> bool {
    match (who, own) {
        (PRICER, _) | (FIRST_ROW_ONLY, ENTRY_HIDDEN) => |reason| matches!(reason, RefusedFor::Guard { .. }),
        _ => |reason| matches!(reason, RefusedFor::PolicyRefused),
    }
}

fn a_move(action: &str, who: &str, key: String, input: Vec<(String, Value)>) -> Vec<u8> {
    a_move_of(action, who, THE_BOOK, key, input)
}

/// The record type of this app's one action of this name, which a move of it names.
fn set_of(app: &App, action: &str) -> Name {
    app.actions
        .iter()
        .find(|one| one.name == name(action))
        .map(|one| one.record.clone())
        .expect("a move here is of this app's action")
}

fn a_move_of(action: &str, who: &str, record: &str, key: String, input: Vec<(String, Value)>) -> Vec<u8> {
    let asked = MoveRequest {
        set: set_of(&app(), action),
        action: name(action),
        record: id(record),
        input,
        principal: caller(who),
        key,
        trace_context: vec![],
        platform_positions: vec![],
    };
    asked.to_bytes().expect("a move of this app has a form")
}

fn peek(who: &str, entry: &str, key: u64) -> Vec<u8> {
    let which = Value::Id {
        record: name(ENTRY),
        id: id(entry),
    };
    a_move(PEEK, who, format!("peek-{key}"), vec![(WHICH.to_owned(), which)])
}

fn the_entry(entry: &str) -> Vec<(String, Value)> {
    let which = Value::Id {
        record: name(ENTRY),
        id: id(entry),
    };
    vec![(WHICH.to_owned(), which)]
}

fn read(who: &str) -> Vec<u8> {
    let asked = ReadRequest {
        record: name(BOOK),
        id: id(THE_BOOK),
        principal: caller(who),
    };
    asked.to_bytes().expect("a read of this app has a form")
}

#[derive(Default)]
struct Judge {
    keys: u64,
    reads: u64,
    peeks: u64,
}

impl Judge {
    fn judge_read(&mut self, asked: &ReadRequest, event: &Event) -> Result<(), String> {
        let who = asked.principal.id().as_str();
        let said = format!("{who}'s read of the book");
        let outcome = event.read_outcome().ok_or_else(|| format!("{said} ended in nothing"))?;
        let fine = match (&outcome, of_the_book(who)) {
            (ReadOutcome::Found { fields, .. }, Hears::Fields(must)) => {
                let heard: BTreeSet<&str> = fields.keys().map(|field| field.as_str()).collect();
                heard == must
            }
            (
                ReadOutcome::Failed {
                    code: FailureCode::ReadRefused,
                    reflects,
                },
                Hears::Refused,
            )
            | (
                ReadOutcome::Failed {
                    code: FailureCode::PolicyEngine,
                    reflects,
                },
                Hears::Undecided,
            ) => reflects.position.is_none(),
            _ => false,
        };
        if !fine {
            return Err(format!("{said} heard {outcome:?}"));
        }
        self.reads += 1;
        Ok(())
    }

    fn judge_peek(&mut self, asked: &MoveRequest, reply: &[u8]) -> Result<(), String> {
        let who = asked.principal.id().as_str();
        let on_an_entry = asked.action == name(ENTRY_PEEK);
        let said = format!("{who}'s peek at an entry");
        if reply
            .windows(THE_PRICE.len())
            .any(|bytes| bytes == THE_PRICE.as_bytes())
        {
            return Err(format!("{said} was told the entry's price"));
        }
        let heard = MoveReply::from_bytes(reply).map_err(|why| format!("{said}: {why:?}"))?;
        let MoveReply::Refused { reason } = &heard else {
            return Err(format!("{said} heard {heard:?}"));
        };
        let must = if on_an_entry {
            entry_peek_ends(who, asked.record.as_str())
        } else {
            peek_ends(who)
        };
        if !must(reason) {
            return Err(format!("{said} heard {heard:?}"));
        }
        self.peeks += 1;
        Ok(())
    }
}

impl Scenario for Judge {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        self.keys += 1;
        let body = if rng.choose(2) == 0 {
            read(READS_THE_BOOK[rng.choose(READS_THE_BOOK.len())])
        } else if rng.choose(3) == 0 {
            let own = if rng.choose(2) == 0 { ENTRY_SHOWN } else { ENTRY_HIDDEN };
            let who = ENTRY_PEEKS[rng.choose(ENTRY_PEEKS.len())];
            let key = format!("entry-peek-{}", self.keys);
            a_move_of(ENTRY_PEEK, who, own, key, the_entry(ENTRY_SHOWN))
        } else {
            let entry = if rng.choose(2) == 0 { ENTRY_SHOWN } else { ENTRY_HIDDEN };
            peek(PEEKS[rng.choose(PEEKS.len())], entry, self.keys)
        };
        Some(Request {
            actor: the_book(),
            body,
        })
    }

    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        let Event::Answered { body, reply, .. } = event else {
            return Ok(());
        };
        if let Ok(asked) = ReadRequest::from_bytes(body) {
            return self.judge_read(&asked, event);
        }
        match MoveRequest::from_bytes(body) {
            Ok(asked) if asked.action == name(PEEK) || asked.action == name(ENTRY_PEEK) => {
                self.judge_peek(&asked, reply)
            }
            Ok(asked) if asked.action == name(ON_ITS_FIRE) => match MoveReply::from_bytes(reply) {
                Ok(MoveReply::Refused {
                    reason: RefusedFor::PolicyRefused,
                }) => Ok(()),
                heard => Err(format!("a request of what only a fire may read answered {heard:?}")),
            },
            Ok(asked) => match MoveReply::from_bytes(reply) {
                Ok(MoveReply::Applied { .. } | MoveReply::Replayed { .. }) => Ok(()),
                heard => Err(format!(
                    "{} must apply, and it answered {heard:?}",
                    asked.action.as_str()
                )),
            },
            Err(_) => Ok(()),
        }
    }
}

/// One call through a node's door, with no fault drawn, asked again with time passing until it is answered: a node
/// decides nothing of this app until it has heard what its control actor's log holds of its grants.
fn asked(sim: &mut Sim<Node>, judge: &mut Judge, body: &[u8]) -> Result<(), Failure> {
    asked_until_answered(sim, judge, &the_book(), body)
}

/// The app's owner gives its grants, before anything else is asked.
fn the_owner_gives_its_grants(sim: &mut Sim<Node>, judge: &mut Judge, seed: u64) -> Result<(), Failure> {
    let gave = owner_gives(sim, judge, (&actor_of(CONTROL), &caller(OLGA)), the_grants())?;
    gave.map_err(|message| Failure {
        seed,
        transition: sim.world().transition(),
        message: format!("the app's owner gave its grants, and {message}"),
        trace: sim.trace_hash(),
    })
}

fn script(sim: &mut Sim<Node>, judge: &mut Judge, seed: u64) -> Result<(), Failure> {
    the_owner_gives_its_grants(sim, judge, seed)?;
    asked(sim, judge, &a_move(OPEN, ANN, "open".to_owned(), vec![]))?;
    asked(sim, judge, &a_move(FILL, ANN, "fill".to_owned(), vec![]))?;
    // A read and a move that say how long a record has stood read the time as it is now, and not at its making.
    let up: Vec<u64> = sim.world().nodes().iter().map(NodeView::id).collect();
    sim.pass(A_WHILE_MS, &up, judge)?;
    asked(sim, judge, &a_move(STIR, ANN, "stir".to_owned(), vec![]))?;
    for who in READS_THE_BOOK {
        asked(sim, judge, &read(who))?;
    }
    for who in PEEKS {
        for entry in [ENTRY_SHOWN, ENTRY_HIDDEN] {
            judge.keys += 1;
            asked(sim, judge, &peek(who, entry, judge.keys))?;
        }
    }
    for who in ENTRY_PEEKS {
        // Each row is the move's own in turn, and the guard reads the one that is not hidden, or the other row.
        for (own, which) in [(ENTRY_HIDDEN, ENTRY_SHOWN), (ENTRY_SHOWN, ENTRY_SHOWN)] {
            judge.keys += 1;
            let key = format!("entry-peek-{}", judge.keys);
            asked(sim, judge, &a_move_of(ENTRY_PEEK, who, own, key, the_entry(which)))?;
        }
    }
    let on_request = a_move(ON_ITS_FIRE, BEA, "asked-of-a-fire".to_owned(), the_entry(ENTRY_SHOWN));
    asked(sim, judge, &on_request)?;
    let arming = a_move(ARM, BEA, "arm".to_owned(), the_entry(ENTRY_SHOWN));
    asked(sim, judge, &arming)?;
    Ok(())
}

/// Each fire's guard was read as a fire: the statement that lets a note through only then lets the guard run, so its
/// row says what the guard said and no refusal by policy.
fn fires_read_as_fires(sim: &mut Sim<Node>, judge: &mut Judge, seed: u64) -> Result<(), Failure> {
    let stop = |sim: &Sim<Node>, message: String| Failure {
        seed,
        transition: sim.world().transition(),
        message,
        trace: sim.trace_hash(),
    };
    for _ in 0..MOST_WAITS {
        let up: Vec<u64> = sim.world().nodes().iter().map(NodeView::id).collect();
        sim.pass(A_WAIT_MS, &up, judge)?;
        sim.quiet(judge)?;
        // An actor nothing asks unloads, and a look at it brings it back to be read.
        asked(sim, judge, &read(ANN))?;
        let world = sim.world();
        let mut longest = Vec::new();
        for node in world.nodes() {
            if let Ok(Some(rows)) = node.rows(&the_book(), LOG_PREFIX)
                && rows.len() > longest.len()
            {
                longest = rows;
            }
        }
        let mut fired = 0;
        for (_, row) in &longest {
            let Ok(commit) = CommitRecord::from_row(row) else {
                return Err(stop(sim, "a row of the book's log does not read".to_owned()));
            };
            if commit.action != name(ON_ITS_FIRE) {
                continue;
            }
            if !matches!(commit.refused, Some(RefusedFor::Guard { .. })) {
                let said = format!(
                    "a fire's guard must read as a fire, and its row reads {:?}",
                    commit.refused
                );
                return Err(stop(sim, said));
            }
            fired += 1;
        }
        if fired > 0 {
            return Ok(());
        }
    }
    Err(stop(sim, "the armed fire never came".to_owned()))
}

pub fn run(seed: u64) -> Ending {
    let mut judge = Judge::default();
    let options = Options {
        apps: vec![(actor_of("any"), held())],
        ..Options::default()
    };
    let mut sim = match Sim::<Node>::start(seed, options, &mut judge) {
        Ok(sim) => sim,
        Err(failure) => return Ending::failed(failure.trace, failure.message),
    };
    let went = script(&mut sim, &mut judge, seed).and_then(|()| {
        let (reads, peeks) = (judge.reads, judge.peeks);
        if reads < 12 || peeks < 14 {
            return Err(Failure {
                seed,
                transition: sim.world().transition(),
                message: format!("with no fault drawn, only {reads} reads and {peeks} peeks were answered"),
                trace: sim.trace_hash(),
            });
        }
        sim.run(&mut judge)?;
        sim.quiet(&mut judge)?;
        fires_read_as_fires(&mut sim, &mut judge, seed)
    });
    match went {
        Ok(()) => Ending::passed(sim.trace_hash()),
        Err(failure) => Ending::failed(
            failure.trace,
            format!("transition {}: {}", failure.transition, failure.message),
        ),
    }
}
