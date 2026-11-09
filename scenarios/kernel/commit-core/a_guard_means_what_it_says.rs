//! covers = ["S-VERIFY-05"]
//! route = "dst"
//!
//! What a guard says is what the one step reads, for each operation it can hold, on the real machine under the seed's
//! faults. Each line here is a condition whose answer is written by hand: one that must hold lets its move through, one
//! that must not is refused by its guard, and one that has no meaning stops typed, and none of these is another. So a
//! division truncates towards zero and a remainder keeps its dividend's sign, a carry and a borrow cross bytes, a
//! number longer in bytes is the larger, a set's, a list's and a map's operations each mean theirs and not their
//! neighbour's, a fold runs in order, a count of milliseconds never goes below zero, and what the kernel hands a move
//! is what it is. `person_of` on a caller with no person stops a guard as having no meaning, and an effect by the name
//! of what it writes (S-AUTH-05).
use std::collections::BTreeSet;

use temper_ir::kinds::action::{Action, Require, Sources};
use temper_ir::kinds::expr::{BinaryOp, BindOp, Context, Expr, ManyOp, MatchArm, UnaryOp};
use temper_ir::kinds::policy::{ActionRef, Decision, Policy, RecordRef, Statement, What, Who};
use temper_ir::kinds::principal::{CallerKind, Cause, Principal};
use temper_ir::kinds::record::{Field, Record};
use temper_ir::kinds::{App, Sentence};
use temper_ir::schema::InputSchema;
use temper_ir::values::{Int, Name, OpaqueId, Time, Type, Value};
use temper_kernel::commit::{MachineFrom, MoveReply, MoveRequest, MoveTable, RefusedFor, Serving};
use temper_sim::{Event, Failure, NodeView, Options, Request, Scenario, Schedule, Sim, World};
use temper_step::TransitionTable;

use crate::Ending;

const CHECK: &str = "Check";
const OPEN: &str = "CheckOpen";
const STATUS: &str = "status";
const LIVE: &str = "Live";
const RECORD: &str = "check-1";
const SAYS: &str = "says no";
/// The sha-256 of "x", in hex.
const DIGEST_OF_X: &str = "2d711642b726b04401627ca9fbac32f5c8530fb1903cc4db02258717921a4881";
const SOME: &str = "Some";
const NONE: &str = "None";
const AGENT_KIND: &str = "helper";
/// How many times a fold doubles a text, past `MOVE_WORK`.
const DOUBLINGS: usize = 26;
/// A move whose effect writes the person of its caller, who may have none (S-AUTH-05).
const WRITES_ITS_PERSON: &str = "WritesItsPerson";
const WRITTEN: &str = "person";

fn name(text: &str) -> Name {
    Name::parse(text).expect("a name here is a name")
}

fn int(value: i128) -> Expr {
    Expr::Literal(Value::Int(Int::from_i128(value)))
}

fn value(number: i128) -> Value {
    Value::Int(Int::from_i128(number))
}

fn ms(value: i128) -> Expr {
    Expr::Literal(Value::Milliseconds(Int::from_i128(value)))
}

fn at(moment: i128) -> Expr {
    Expr::Literal(Value::Time(Time(Int::from_i128(moment))))
}

fn text(value: &str) -> Expr {
    Expr::Literal(Value::Text(value.to_owned()))
}

fn two(op: BinaryOp, one: Expr, other: Expr) -> Expr {
    Expr::Binary(op, Box::new(one), Box::new(other))
}

fn one(op: UnaryOp, of: Expr) -> Expr {
    Expr::Unary(op, Box::new(of))
}

fn is(one: Expr, other: Expr) -> Expr {
    two(BinaryOp::Equal, one, other)
}

fn set(items: &[i128]) -> Expr {
    Expr::Literal(Value::Set(items.iter().copied().map(value).collect()))
}

fn list(items: &[i128]) -> Expr {
    Expr::Literal(Value::List(items.iter().copied().map(value).collect()))
}

fn map(entries: &[(i128, i128)]) -> Expr {
    let held = entries.iter().map(|(key, entry)| (value(*key), value(*entry)));
    Expr::Literal(Value::Map(held.collect()))
}

fn each() -> Expr {
    Expr::Bound(name("each"))
}

fn bind(op: BindOp, over: Expr, body: Expr) -> Expr {
    Expr::Bind {
        op,
        over: Box::new(over),
        bound: name("each"),
        body: Box::new(body),
    }
}

fn the_sum(variant: &str, payload: Option<i128>) -> Expr {
    Expr::Literal(Value::Sum {
        variant: name(variant),
        payload: payload.map(|number| Box::new(value(number))),
    })
}

/// How a move's guard must end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ends {
    Holds,
    Fails,
    /// It has no meaning, and that is no refusal by the guard.
    NoMeaning,
    /// An effect has no meaning: the move stops by the name of what it writes.
    EffectStops,
}

fn on_integers() -> Vec<(&'static str, Expr, Ends)> {
    use BinaryOp::{Add, Divide, Greater, GreaterOrEqual, Less, Multiply, Remainder, Subtract};
    use Ends::{Fails, Holds, NoMeaning};
    vec![
        ("DivideDown", is(two(Divide, int(7), int(2)), int(3)), Holds),
        (
            "DivideDividendNegative",
            is(two(Divide, int(-7), int(2)), int(-3)),
            Holds,
        ),
        (
            "DivideDivisorNegative",
            is(two(Divide, int(7), int(-2)), int(-3)),
            Holds,
        ),
        ("DivideBothNegative", is(two(Divide, int(-7), int(-2)), int(3)), Holds),
        (
            "RemainderDividendNegative",
            is(two(Remainder, int(-7), int(2)), int(-1)),
            Holds,
        ),
        (
            "RemainderDivisorNegative",
            is(two(Remainder, int(7), int(-2)), int(1)),
            Holds,
        ),
        ("DivideByNothing", is(two(Divide, int(7), int(0)), int(0)), NoMeaning),
        (
            "RemainderOfNothing",
            is(two(Remainder, int(7), int(0)), int(0)),
            NoMeaning,
        ),
        ("TimesOneNegative", is(two(Multiply, int(-3), int(4)), int(-12)), Holds),
        ("TimesBothNegative", is(two(Multiply, int(-3), int(-4)), int(12)), Holds),
        (
            "TimesAcrossBytes",
            is(two(Multiply, int(300), int(300)), int(90_000)),
            Holds,
        ),
        ("AddLargerSecond", is(two(Add, int(5), int(-7)), int(-2)), Holds),
        ("AddLargerFirst", is(two(Add, int(-5), int(7)), int(2)), Holds),
        ("AddToNothing", is(two(Add, int(-5), int(5)), int(0)), Holds),
        ("CarryOneByte", is(two(Add, int(255), int(1)), int(256)), Holds),
        ("CarryTwoBytes", is(two(Add, int(65_535), int(1)), int(65_536)), Holds),
        ("BorrowOneByte", is(two(Subtract, int(256), int(1)), int(255)), Holds),
        (
            "BorrowTwoBytes",
            is(two(Subtract, int(65_536), int(1)), int(65_535)),
            Holds,
        ),
        ("SubtractPastNothing", is(two(Subtract, int(3), int(5)), int(-2)), Holds),
        ("NegateNothing", is(one(UnaryOp::Negate, int(0)), int(0)), Holds),
        ("LongerIsLarger", two(Greater, int(256), int(2)), Holds),
        ("LongerNegativeIsSmaller", two(Less, int(-256), int(-2)), Holds),
        ("NegativeBelowPositive", two(Less, int(-1), int(1)), Holds),
        ("NotLessThanItself", two(Less, int(5), int(5)), Fails),
        ("AtLeastItself", two(GreaterOrEqual, int(5), int(5)), Holds),
    ]
}

fn on_time() -> Vec<(&'static str, Expr, Ends)> {
    use BinaryOp::{Add, Less, Subtract, TimeBetween, TimePlus};
    use Ends::{Holds, NoMeaning};
    vec![
        ("BetweenFirstLater", is(two(TimeBetween, at(10), at(3)), ms(7)), Holds),
        ("BetweenFirstEarlier", is(two(TimeBetween, at(3), at(10)), ms(7)), Holds),
        ("TimePlusIsLater", is(two(TimePlus, at(3), ms(2)), at(5)), Holds),
        ("CountsAdd", is(two(Add, ms(3), ms(2)), ms(5)), Holds),
        ("CountsSubtract", is(two(Subtract, ms(3), ms(2)), ms(1)), Holds),
        ("CountBelowNothing", is(two(Subtract, ms(2), ms(3)), ms(0)), NoMeaning),
        ("CountAndNumberDoNotCompare", two(Less, ms(2), int(3)), NoMeaning),
        ("CountAndNumberDoNotAdd", is(two(Add, ms(2), int(3)), ms(5)), NoMeaning),
    ]
}

fn on_sets() -> Vec<(&'static str, Expr, Ends)> {
    use BinaryOp::{Contains, Difference, Intersection, IsSubset, Union};
    use Ends::{Fails, Holds};
    vec![
        (
            "UnionHoldsBoth",
            is(two(Union, set(&[1]), set(&[2])), set(&[1, 2])),
            Holds,
        ),
        (
            "IntersectionHoldsWhatIsInBoth",
            is(two(Intersection, set(&[1, 2]), set(&[2, 3])), set(&[2])),
            Holds,
        ),
        (
            "DifferenceTakesAwayTheSecond",
            is(two(Difference, set(&[1, 2]), set(&[2])), set(&[1])),
            Holds,
        ),
        (
            "DifferenceIsNotTheOtherWay",
            is(two(Difference, set(&[2]), set(&[1, 2])), set(&[])),
            Holds,
        ),
        ("ASubset", two(IsSubset, set(&[1]), set(&[1, 2])), Holds),
        ("NoSubset", two(IsSubset, set(&[1, 2]), set(&[1])), Fails),
        ("ContainsWhatItHolds", two(Contains, set(&[1]), int(1)), Holds),
        ("ContainsNothingElse", two(Contains, set(&[1]), int(2)), Fails),
        ("SizeOfASet", is(one(UnaryOp::Size, set(&[4, 5])), int(2)), Holds),
    ]
}

fn on_lists() -> Vec<(&'static str, Expr, Ends)> {
    use BinaryOp::{Append, At, Concat};
    use Ends::{Holds, NoMeaning};
    vec![
        ("LengthOfAList", is(one(UnaryOp::Length, list(&[4, 5])), int(2)), Holds),
        (
            "HeadIsTheFirst",
            is(one(UnaryOp::Head, list(&[1, 2, 3])), int(1)),
            Holds,
        ),
        (
            "TailIsTheRest",
            is(one(UnaryOp::Tail, list(&[1, 2, 3])), list(&[2, 3])),
            Holds,
        ),
        ("HeadOfNothing", is(one(UnaryOp::Head, list(&[])), int(1)), NoMeaning),
        ("TailOfNothing", is(one(UnaryOp::Tail, list(&[])), list(&[])), NoMeaning),
        (
            "AppendGoesLast",
            is(two(Append, list(&[1]), int(2)), list(&[1, 2])),
            Holds,
        ),
        (
            "ConcatKeepsItsOrder",
            is(two(Concat, list(&[1]), list(&[2])), list(&[1, 2])),
            Holds,
        ),
        ("AtCountsFromNothing", is(two(At, list(&[7, 8]), int(0)), int(7)), Holds),
        ("AtTheLast", is(two(At, list(&[7, 8]), int(1)), int(8)), Holds),
        ("AtPastTheEnd", is(two(At, list(&[7, 8]), int(2)), int(0)), NoMeaning),
        ("AtANegative", is(two(At, list(&[7, 8]), int(-1)), int(8)), NoMeaning),
        (
            "MadeInOrder",
            is(Expr::Many(ManyOp::MakeList, vec![int(1), int(2)]), list(&[1, 2])),
            Holds,
        ),
    ]
}

fn on_maps() -> Vec<(&'static str, Expr, Ends)> {
    use BinaryOp::Get;
    use Ends::{Holds, NoMeaning};
    let put = |key, entry| Expr::Put {
        map: Box::new(map(&[(1, 10)])),
        key: Box::new(int(key)),
        value: Box::new(int(entry)),
    };
    vec![
        (
            "GetsItsKey",
            is(two(Get, map(&[(1, 10), (2, 20)]), int(2)), int(20)),
            Holds,
        ),
        (
            "GetsNoOtherKey",
            is(two(Get, map(&[(1, 10)]), int(2)), int(0)),
            NoMeaning,
        ),
        (
            "KeysOfAMap",
            is(one(UnaryOp::Keys, map(&[(1, 10), (2, 20)])), set(&[1, 2])),
            Holds,
        ),
        ("PutAdds", is(put(2, 20), map(&[(1, 10), (2, 20)])), Holds),
        ("PutReplaces", is(put(1, 20), map(&[(1, 20)])), Holds),
    ]
}

fn on_binders() -> Vec<(&'static str, Expr, Ends)> {
    use BinaryOp::{Add, Greater, Less, Multiply};
    use BindOp::{Exists, Filter, ForAll, Transform};
    use Ends::{Fails, Holds, NoMeaning};
    let positive = || two(Greater, each(), int(0));
    let negative = || two(Less, each(), int(0));
    let digits = Expr::Fold {
        over: Box::new(list(&[1, 2, 3])),
        start: Box::new(int(0)),
        total: name("total"),
        bound: name("each"),
        body: Box::new(two(Add, two(Multiply, Expr::Bound(name("total")), int(10)), each())),
    };
    // A text that doubles this many times is past what one move may do, and small enough to hold if nothing stopped it.
    let doubling = Expr::Fold {
        over: Box::new(list(&[0; DOUBLINGS])),
        start: Box::new(text("x")),
        total: name("total"),
        bound: name("each"),
        body: Box::new(Expr::Format {
            template: "{}{}".to_owned(),
            values: vec![Expr::Bound(name("total")), Expr::Bound(name("total"))],
        }),
    };
    vec![
        ("ForAllOfThem", bind(ForAll, set(&[1, 2]), positive()), Holds),
        ("ForAllButOne", bind(ForAll, set(&[1, -2]), positive()), Fails),
        ("ForAllOfNothing", bind(ForAll, set(&[]), positive()), Holds),
        ("ExistsOne", bind(Exists, set(&[1, -2]), negative()), Holds),
        ("ExistsNone", bind(Exists, set(&[1, 2]), negative()), Fails),
        ("ExistsInNothing", bind(Exists, set(&[]), positive()), Fails),
        (
            "FilterKeepsWhatHolds",
            is(bind(Filter, set(&[-1, 2, 3]), positive()), set(&[2, 3])),
            Holds,
        ),
        (
            "FilterKeepsAList",
            is(bind(Filter, list(&[2, -1, 3]), positive()), list(&[2, 3])),
            Holds,
        ),
        (
            "TransformKeepsAList",
            is(bind(Transform, list(&[1, 1]), two(Add, each(), int(1))), list(&[2, 2])),
            Holds,
        ),
        ("FoldRunsInOrder", is(digits, int(123)), Holds),
        ("FoldPastItsWork", is(doubling, text("x")), NoMeaning),
    ]
}

fn on_values() -> Vec<(&'static str, Expr, Ends)> {
    use Ends::{Fails, Holds, NoMeaning};
    let matched = |on: Expr| Expr::Match {
        on: Box::new(on),
        arms: vec![
            MatchArm {
                variant: name(SOME),
                bound: Some(name("each")),
                body: each(),
            },
            MatchArm {
                variant: name(NONE),
                bound: None,
                body: int(0),
            },
        ],
    };
    let unmatched = Expr::Match {
        on: Box::new(the_sum(NONE, None)),
        arms: vec![MatchArm {
            variant: name(SOME),
            bound: Some(name("each")),
            body: each(),
        }],
    };
    let a_record = |number| Expr::MakeRecord([(name("level"), int(number))].into());
    let with_level = Expr::With {
        of: Box::new(a_record(1)),
        field: name("level"),
        value: Box::new(int(2)),
    };
    vec![
        (
            "MatchReadsThePayload",
            is(matched(the_sum(SOME, Some(5))), int(5)),
            Holds,
        ),
        ("MatchTakesItsArm", is(matched(the_sum(NONE, None)), int(0)), Holds),
        ("MatchOfNoArm", is(unmatched, int(0)), NoMeaning),
        ("WithChangesTheField", is(with_level, a_record(2)), Holds),
        (
            "VariantsDiffer",
            is(the_sum(SOME, Some(5)), the_sum(SOME, Some(6))),
            Fails,
        ),
        (
            "FormatFillsInOrder",
            is(
                Expr::Format {
                    template: "a{}b{}".to_owned(),
                    values: vec![int(1), int(2)],
                },
                text("a1b2"),
            ),
            Holds,
        ),
        (
            "FormatOfTooMany",
            is(
                Expr::Format {
                    template: "a{}".to_owned(),
                    values: vec![int(1), int(2)],
                },
                text("a1"),
            ),
            NoMeaning,
        ),
        (
            "DigestOfWhatItIsGiven",
            is(Expr::Digest(Box::new(text("x"))), text(DIGEST_OF_X)),
            Holds,
        ),
    ]
}

fn table() -> Vec<(&'static str, Expr, Ends)> {
    let mut table = on_integers();
    table.extend(on_time());
    table.extend(on_sets());
    table.extend(on_lists());
    table.extend(on_maps());
    table.extend(on_binders());
    table.extend(on_values());
    table
}

/// What the kernel hands a move, read in a guard, by who asks.
fn about_the_caller() -> Vec<(&'static str, Expr)> {
    vec![
        ("CallerIsAPerson", Expr::CallerIs(CallerKind::Person)),
        ("CallerIsAnAgent", Expr::CallerIs(CallerKind::AgentForPerson)),
        ("CallerIsAnApp", Expr::CallerIs(CallerKind::App)),
        ("KindIsHelper", Expr::AgentKindIs(name(AGENT_KIND))),
        ("CausedByARequest", Expr::CausedBy(Cause::Request)),
        ("CausedByAFire", Expr::CausedBy(Cause::TimerFire)),
        (
            "ActsForAnn",
            is(Expr::Context(Context::ActingFor), Expr::Literal(Value::User(id(ANN)))),
        ),
        (
            "PersonIsAnn",
            is(
                one(UnaryOp::PersonOf, Expr::Context(Context::Principal)),
                Expr::Literal(Value::User(id(ANN))),
            ),
        ),
    ]
}

const ANN: &str = "ann";
const HELPER_OF_ANN: &str = "helper-of-ann";
const AGENT_OF_BOB: &str = "agent-of-bob";
const SERVICE: &str = "service";

fn id(text: &str) -> OpaqueId {
    OpaqueId::new(text.to_owned())
}

fn caller(who: &str) -> Principal {
    match who {
        HELPER_OF_ANN => Principal::verified_agent(id(who), id(ANN), Some(name(AGENT_KIND))),
        AGENT_OF_BOB => Principal::verified_agent(id(who), id("bob"), None),
        SERVICE => Principal::verified(CallerKind::App, id(who), None),
        _ => Principal::verified(CallerKind::Person, id(who), None),
    }
}

/// Which callers each of those holds for, and who has no person for it to read.
fn caller_ends(tag: &str, who: &str) -> Ends {
    let holds_for: &[&str] = match tag {
        "CallerIsAPerson" => &[ANN],
        "CallerIsAnAgent" | "KindIsHelper" => {
            if tag == "CallerIsAnAgent" {
                &[HELPER_OF_ANN, AGENT_OF_BOB]
            } else {
                &[HELPER_OF_ANN]
            }
        }
        "CallerIsAnApp" => &[SERVICE],
        "CausedByARequest" => &[ANN, HELPER_OF_ANN, AGENT_OF_BOB, SERVICE],
        "ActsForAnn" | "PersonIsAnn" => &[ANN, HELPER_OF_ANN],
        _ => &[],
    };
    let reads_a_person = matches!(tag, "ActsForAnn" | "PersonIsAnn");
    if reads_a_person && who == SERVICE {
        Ends::NoMeaning
    } else if holds_for.contains(&who) {
        Ends::Holds
    } else {
        Ends::Fails
    }
}

fn action(
    called: &str,
    guard: Vec<Require>,
    sources: Sources,
    effects: Vec<temper_ir::kinds::action::Effect>,
) -> Action {
    Action {
        name: name(called),
        record: name(CHECK),
        sources,
        input: InputSchema { keys: vec![] },
        guard,
        effects,
        follow_ons: vec![],
        published: false,
        sentence: None,
    }
}

fn app() -> App {
    use temper_ir::kinds::action::{Effect, Target};
    let opened = vec![Effect::Set {
        on: Target::This,
        field: name(STATUS),
        value: Expr::Variant {
            name: name(LIVE),
            payload: None,
        },
    }];
    let mut actions = vec![action(OPEN, vec![], Sources::Absent, opened)];
    let guarded = |tag: &str, condition: Expr| {
        let guard = vec![Require {
            condition,
            sentence: Sentence(SAYS.to_owned()),
        }];
        action(tag, guard, Sources::Statuses(vec![name(LIVE)]), vec![])
    };
    actions.push(action(
        WRITES_ITS_PERSON,
        vec![],
        Sources::Statuses(vec![name(LIVE)]),
        vec![Effect::Set {
            on: Target::This,
            field: name(WRITTEN),
            value: one(UnaryOp::PersonOf, Expr::Context(Context::Principal)),
        }],
    ));
    actions.extend(table().into_iter().map(|(tag, condition, _)| guarded(tag, condition)));
    actions.extend(
        about_the_caller()
            .into_iter()
            .map(|(tag, condition)| guarded(tag, condition)),
    );
    let live = [(name(LIVE), None)].into();
    let status = Field {
        name: name(STATUS),
        ty: Type::Sum(live),
        index: false,
        server_derived: false,
        personal_to: None,
        initial: None,
        elements_owned_by: None,
        third_party: None,
        short_lived: None,
        sentence: None,
    };
    let written = Field {
        name: name(WRITTEN),
        ty: Type::User,
        ..status.clone()
    };
    App {
        records: vec![Record {
            name: name(CHECK),
            fields: vec![status, written],
            status: name(STATUS),
            status_sentences: std::collections::BTreeMap::new(),
            superstates: vec![],
            alternate_ids: vec![],
            parent: None,
        }],
        rules: vec![],
        timers: vec![],
        imports: vec![],
        doors: vec![],
        module_contracts: vec![],
        converters: vec![],
        policy: Policy {
            groups: vec![],
            roles: vec![],
            statements: [CallerKind::Person, CallerKind::AgentForPerson, CallerKind::App]
                .into_iter()
                .map(|who| Statement {
                    decision: Decision::Permit,
                    who: Who::Caller(who),
                    what: What::Moves {
                        record: RecordRef(name(CHECK)),
                        actions: actions.iter().map(|one| ActionRef(one.name.clone())).collect(),
                    },
                    condition: None,
                })
                .collect(),
        },
        actions,
        limits: vec![],
    }
}

struct Served;
impl MoveTable for Served {
    fn table() -> TransitionTable {
        TransitionTable::new(app())
    }
    fn serving() -> Serving {
        Serving {
            bundle: "bundle-of-checks".to_owned(),
            control_position: 1,
        }
    }
}
type Node = MachineFrom<Served>;

/// One ask, by who, under a key of its own, and how it must end.
fn body_of(action: &str, who: &str, key: u64) -> Vec<u8> {
    let asked = MoveRequest {
        action: name(action),
        record: id(RECORD),
        input: vec![],
        principal: caller(who),
        key: format!("ask-{key}"),
        trace_context: vec![],
        platform_positions: vec![],
    };
    asked.to_bytes().expect("a move here has a form")
}

fn the_asks() -> Vec<(&'static str, &'static str, Ends)> {
    let mut asks: Vec<(&'static str, &'static str, Ends)> =
        table().into_iter().map(|(tag, _, ends)| (tag, ANN, ends)).collect();
    for (tag, _) in about_the_caller() {
        for who in [ANN, HELPER_OF_ANN, AGENT_OF_BOB, SERVICE] {
            asks.push((tag, who, caller_ends(tag, who)));
        }
    }
    asks.push((WRITES_ITS_PERSON, ANN, Ends::Holds));
    asks.push((WRITES_ITS_PERSON, HELPER_OF_ANN, Ends::Holds));
    asks.push((WRITES_ITS_PERSON, SERVICE, Ends::EffectStops));
    asks
}

#[derive(Default)]
struct Judge {
    keys: u64,
    answered: BTreeSet<(String, String)>,
    asks: Vec<(&'static str, &'static str, Ends)>,
}

impl Judge {
    fn must_end(&self, action: &str, who: &str) -> Option<Ends> {
        self.asks
            .iter()
            .find(|(tag, by, _)| *tag == action && *by == who)
            .map(|(_, _, ends)| *ends)
    }
}

impl Scenario for Judge {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        let (tag, who, _) = *self.asks.get(rng.choose(self.asks.len()))?;
        self.keys += 1;
        Some(Request {
            actor: RECORD.to_owned(),
            body: body_of(tag, who, self.keys),
        })
    }

    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        let Event::Answered { body, reply, .. } = event else {
            return Ok(());
        };
        let Ok(asked) = MoveRequest::from_bytes(body) else {
            return Ok(());
        };
        let who = asked.principal.id().as_str().to_owned();
        let action = asked.action.as_str().to_owned();
        let Some(ends) = self.must_end(&action, &who) else {
            return Ok(());
        };
        let heard = MoveReply::from_bytes(reply).map_err(|why| format!("{action}: {why:?}"))?;
        let fine = match (&heard, ends) {
            (MoveReply::Applied { .. } | MoveReply::Replayed { .. }, Ends::Holds) => true,
            (MoveReply::Refused { reason }, Ends::Fails) => {
                matches!(reason, RefusedFor::Guard { sentence } if sentence.0 == SAYS)
            }
            (MoveReply::Refused { reason }, Ends::NoMeaning) => matches!(reason, RefusedFor::CouldNotRun { .. }),
            (MoveReply::Refused { reason }, Ends::EffectStops) => {
                matches!(reason, RefusedFor::EffectCannotApply { effect } if effect.as_str() == WRITTEN)
            }
            _ => false,
        };
        if !fine {
            return Err(format!(
                "{action} by {who} must end as {ends:?}, and it answered {heard:?}"
            ));
        }
        self.answered.insert((action, who));
        Ok(())
    }
}

fn asked(sim: &mut Sim<Node>, judge: &mut Judge, body: &[u8]) -> Result<(), Failure> {
    let up: Vec<u64> = sim.world().nodes().iter().map(NodeView::id).collect();
    let from = up.first().copied().unwrap_or(1);
    sim.send(from, RECORD, body, judge)?;
    sim.drive(judge, |_| true, |_| false)?;
    Ok(())
}

fn script(sim: &mut Sim<Node>, judge: &mut Judge, seed: u64) -> Result<(), Failure> {
    judge.keys += 1;
    asked(sim, judge, &body_of(OPEN, ANN, judge.keys))?;
    for (tag, who, _) in judge.asks.clone() {
        judge.keys += 1;
        asked(sim, judge, &body_of(tag, who, judge.keys))?;
    }
    let (all, answered) = (judge.asks.len(), judge.answered.len());
    if answered < all {
        return Err(Failure {
            seed,
            transition: sim.world().transition(),
            message: format!("with no fault drawn, only {answered} of {all} were answered"),
            trace: sim.trace_hash(),
        });
    }
    sim.run(judge)
}

pub fn run(seed: u64) -> Ending {
    let mut judge = Judge {
        asks: the_asks(),
        ..Judge::default()
    };
    let mut sim = match Sim::<Node>::start(seed, Options::default(), &mut judge) {
        Ok(sim) => sim,
        Err(failure) => return Ending::failed(failure.trace, failure.message),
    };
    match script(&mut sim, &mut judge, seed) {
        Ok(()) => Ending::passed(sim.trace_hash()),
        Err(failure) => Ending::failed(
            failure.trace,
            format!("transition {}: {}", failure.transition, failure.message),
        ),
    }
}
