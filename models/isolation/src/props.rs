//! The promises, the audit that checks them at each step, and a witness for each legal path.
//!
//! An audit compares the flat store, and what its door answered, with `truth.rs`, which is written apart and keeps
//! each app in a state of its own. A step that breaks a promise marks it in `State::broken` and ends its run, so a
//! failure names what broke and not what followed from it. With every rule in place nothing is ever marked, so the
//! audit adds no states.

use crate::model::*;
use crate::truth::{AppState, Status};
use stateright::Property;

const REACHES: &str = "a_caller_reaches_only_what_its_tenant_app_and_grant_allow";
const SAME_NAMED: &str = "only_a_message_reaches_a_same_named_order_in_another_app";
const DECLARED: &str = "a_message_goes_and_arrives_only_where_its_sender_declared";
const RECEIVER: &str = "a_message_changes_its_receiver_only_as_the_receiver_allows";
const ANSWER: &str = "an_answer_goes_only_to_its_sender";
const GRANTS: &str = "an_apps_grants_are_only_what_its_maker_and_owners_gave";
const REVOKED: &str = "a_revoked_grant_stops_at_the_next_move";
const FOLLOW_ON: &str = "a_follow_on_acts_as_its_starter_with_what_the_starter_holds_now";
const IDS_AND_KEYS: &str = "ids_and_unique_keys_never_collide_with_or_reveal_another_apps";
const OTHERS: &str = "deleting_an_app_leaves_the_others_untouched";
const GONE: &str = "a_deleted_app_is_gone_for_good";
const TELEMETRY: &str = "a_refusal_counts_once_in_its_app_and_only_from_inside_its_tenant";
const AS_IF_APART: &str = "every_app_matches_a_run_with_only_its_own_calls_and_the_messages_sent_to_it";
const OWNER: &str = "every_live_app_keeps_an_owner";

/// The promises a step marks when it breaks them. A promise's place here is its bit in `State::broken`.
const MARKED: [&str; 13] = [
    REACHES,
    SAME_NAMED,
    DECLARED,
    RECEIVER,
    ANSWER,
    GRANTS,
    REVOKED,
    FOLLOW_ON,
    IDS_AND_KEYS,
    OTHERS,
    GONE,
    TELEMETRY,
    AS_IF_APART,
];

fn bit(promise: &str) -> u32 {
    1 << MARKED.iter().position(|p| *p == promise).expect("a marked promise")
}

fn clean(s: &State, promise: &str) -> bool {
    s.broken & bit(promise) == 0
}

/// The flat store as if no app but x had been deleted: what a decision for x should read the same in.
fn as_if_no_other_delete(m: &Isolation, w: &World, x: App) -> World {
    let mut undone = w.clone();
    for y in App::every().filter(|&y| y != x && m.status(w, y) == Status::Deleted) {
        undone.registry.insert(m.key(Kind::Registry, y, 0), false);
        undone.data_keys.insert(m.key(Kind::DataKey, y, 0));
    }
    undone
}

/// The door's answer to a call against truth's, at every state, whether or not the call could commit.
pub fn audit_answer(m: &Isolation, s: &State, step: Step, real: Answer, truth: Answer) -> u32 {
    let Step::Call { who, token, app, op } = step else { return 0 };
    if real == truth {
        return 0;
    }
    let truly = s.truth.app(app);
    let mark = |yes: bool, promise: &str| if yes { bit(promise) } else { 0 };
    let inside = who.tenant() == Some(app.tenant);
    let refused_truly = truth == Answer::Refused;
    let revoked = inside && who.person().and_then(|p| truly.grants[p as usize]).is_some_and(|g| g.revoked);
    let names_another_tenant = matches!(op, Op::Deploy { target: Some(t) } if t.tenant != app.tenant);
    let wrongly_refused = real == Answer::Refused;
    let creates = matches!(op, Op::Create { .. }) && !wrongly_refused;
    let about_an_id = creates || real == Answer::NotFound || truth == Answer::NotFound;
    let reads_another = matches!((real, truth), (Answer::Value(_), Answer::Value(_)));
    let a_delete_changed_it = m.decide(&as_if_no_other_delete(m, &s.real, app), who, token, app, op) != real;
    bit(AS_IF_APART)
        | mark(refused_truly, REACHES)
        | mark(refused_truly && revoked, REVOKED)
        | mark(refused_truly && truly.status == Status::Deleted, GONE)
        | mark(matches!(op, Op::Send { .. } | Op::Deploy { .. }) && !wrongly_refused, DECLARED)
        | mark(reads_another, SAME_NAMED)
        | mark(about_an_id || names_another_tenant, IDS_AND_KEYS)
        | mark(a_delete_changed_it, OTHERS)
}

/// True if this step made the flat store and truth differ in this field. `was` and `truly_was` are from before it.
fn newly_differs<T: PartialEq>(field: impl Fn(&AppState) -> T, [was, is, truly_was, truly]: [&AppState; 4]) -> bool {
    field(is) != field(truly) && (field(was) != field(is) || field(truly_was) != field(truly))
}

/// What a step changed, app by app and field by field, against truth after the same step. Any difference marks the
/// last promise. A named promise is marked only for a difference this step made, so its run shows what broke it.
pub fn audit_step(m: &Isolation, s: &State, t: &State, step: Step) -> u32 {
    let mut broken = 0;
    let mark = |yes: bool, promise: &str| if yes { bit(promise) } else { 0 };
    let receiver_decided_wrongly = match step {
        Step::Deliver(message) => m.view(&t.real, message.to).decided != t.truth.app(message.to).decided,
        _ => false,
    };
    for x in App::every() {
        let (was, is, truly_was, truly) = (m.view(&s.real, x), m.view(&t.real, x), s.truth.app(x), t.truth.app(x));
        if is == *truly {
            continue;
        }
        broken |= bit(AS_IF_APART);
        let sides = [&was, &is, truly_was, truly];
        let answer = |v: &AppState| v.orders.map(|o| o.map(|o| (o.answer, o.foreign)));
        let record = |v: &AppState| v.orders.map(|o| o.map(|o| (o.home, o.code, o.last_by, o.sent, o.fired)));
        let new_status = newly_differs(|v| (v.status, v.data_key), sides);
        let new_answer = newly_differs(answer, sides);
        let new_record = newly_differs(record, sides);
        let new_grants = newly_differs(|v| v.grants, sides);
        let new_holders = newly_differs(|v| v.holders, sides);
        let new_timers = newly_differs(|v| v.timers, sides);
        let new_bundle = newly_differs(|v| (v.alias, v.asks_for_the_person_behind), sides);
        let new_decision = newly_differs(|v| v.decided.clone(), sides);
        let new_count = newly_differs(|v| v.refusal_counted, sides);
        let anything_new = new_status
            || new_answer
            || new_record
            || new_grants
            || new_holders
            || new_timers
            || new_bundle
            || new_decision
            || new_count;
        let its_own = match step {
            Step::Call { app, .. } | Step::Fire { app, .. } => x == app,
            Step::Deliver(message) => x == message.to || x == message.from,
            Step::CreateApp { .. } => was.status == Status::Absent,
        };
        if was != is && !its_own {
            broken |= match step {
                Step::Deliver(_) => bit(DECLARED),
                Step::Call { op: Op::Delete, .. } => bit(OTHERS),
                _ => mark(was.orders != is.orders, SAME_NAMED),
            };
        }
        if let Step::Deliver(message) = step
            && x == message.to
        {
            let as_if = as_if_no_other_delete(m, &s.real, x);
            broken |= mark(m.would_apply(&s.real, &message) != m.would_apply(&as_if, &message), OTHERS);
        }
        broken |= mark(truly.status == Status::Deleted && anything_new, GONE)
            | mark(new_grants, GRANTS)
            | mark(new_grants && matches!(step, Step::Deliver(_)), RECEIVER)
            | mark(new_holders, IDS_AND_KEYS)
            | mark(new_timers, FOLLOW_ON)
            | mark(new_bundle, DECLARED)
            | mark(new_decision, RECEIVER)
            | mark(new_count, TELEMETRY)
            | mark(new_status && matches!(step, Step::CreateApp { .. }), REACHES)
            | mark(new_answer && !receiver_decided_wrongly, ANSWER);
        if new_record {
            broken |= match step {
                Step::Deliver(_) => bit(RECEIVER),
                Step::Fire { .. } => bit(FOLLOW_ON),
                Step::Call { .. } | Step::CreateApp { .. } => bit(SAME_NAMED),
            };
        }
    }
    for extra in t.real.wire.difference(&t.truth.wire).filter(|x| !s.real.wire.contains(x)) {
        let to = |x: &Message| (x.from, x.id, x.seq, x.to);
        let goes_as_declared = t.truth.wire.iter().any(|x| to(x) == to(extra));
        broken |= bit(AS_IF_APART) | mark(goes_as_declared, RECEIVER) | mark(!goes_as_declared, DECLARED);
    }
    broken
}

// What the witnesses read. In a run with every rule in place the flat store and truth agree, so most read truth.

fn any_answer(m: &Isolation, s: &State, f: impl Fn(Who, Option<App>, App, Op, Answer) -> bool) -> bool {
    m.calls.iter().any(|&(who, token, app, op)| f(who, token, app, op, m.decide(&s.real, who, token, app, op)))
}

fn any_order(s: &State, f: impl Fn(App, Id, &Order) -> bool) -> bool {
    App::every().any(|x| IDS.iter().any(|&id| s.truth.app(x).orders[at(id)].as_ref().is_some_and(|o| f(x, id, o))))
}

fn has_order(s: &State, app: App, id: Id) -> bool {
    s.truth.app(app).orders[at(id)].is_some()
}

/// Both apps answer their owner's read of Order 2 with their own record, as the door answers it.
fn each_reads_its_own_order_2(m: &Isolation, s: &State, a: App, b: App) -> bool {
    [a, b].into_iter().all(|x| {
        let owner = Who::Person { tenant: x.tenant, person: x.first_owner() };
        matches!(m.decide(&s.real, owner, None, x, Op::Read { id: 2 }), Answer::Value(o) if o.home == x)
    })
}

fn holds_code(s: &State, app: App, code: Code) -> bool {
    s.truth.app(app).holders[code as usize].is_some()
}

fn is_deleted(s: &State, app: App) -> bool {
    s.truth.app(app).status == Status::Deleted
}

fn revoked_in(s: &State, app: App, person: Person) -> bool {
    s.truth.app(app).grants[person as usize].is_some_and(|g| g.revoked)
}

fn decision(s: &State, x: &Message) -> Option<bool> {
    s.truth.app(x.to).decided.get(&(x.from, x.id, x.seq)).copied()
}

fn sibling_pairs(f: impl Fn(App, App) -> bool) -> bool {
    TENANTS.iter().any(|&t| f(App::new(t, 0), App::new(t, 1)))
}

fn tenant_pairs(f: impl Fn(App, App) -> bool) -> bool {
    (0..2).any(|n| f(App::new(0, n), App::new(1, n)))
}

/// A message its receiver has refused, whose receiver names its sender and holds the target.
fn refused_though_named(s: &State, why: impl Fn(&Message) -> bool) -> bool {
    s.truth.wire.iter().any(|x| {
        let named = s.truth.app(x.to).alias == Some(x.from);
        named && why(x) && has_order(s, x.to, x.id) && decision(s, x) == Some(false)
    })
}

/// A send refused to a caller who may write in this app and holds the order, for what `why` says of its target.
fn send_refused_because(m: &Isolation, s: &State, why: impl Fn(App, App) -> bool) -> bool {
    any_answer(m, s, |who, token, app, op, answer| {
        let Op::Send { id, to, .. } = op else { return false };
        let may_write = who.person().is_some_and(|p| s.truth.app(app).holds(p, Level::Writer));
        answer == Answer::Refused
            && token.is_none()
            && who.tenant() == Some(app.tenant)
            && may_write
            && has_order(s, app, id)
            && why(app, to)
    })
}

/// A send to the alias, refused because of what the registry says of the target.
fn sender_refused_for(m: &Isolation, s: &State, status: Status) -> bool {
    send_refused_because(m, s, |app, to| s.truth.app(app).alias == Some(to) && s.truth.app(to).status == status)
}

/// Every legal path, so that no property holds by nothing happening. Every app starts with Order 1 under key value
/// 0, so the ones on same names ask for what a move made.
fn witnesses() -> Vec<Property<Isolation>> {
    use Property as P;
    vec![
        // A caller's reach.
        P::sometimes("a_person_given_a_grant_writes_an_order", |_, s: &State| {
            any_order(
                s,
                |app, _, o| matches!(o.last_by, Who::Person { person, .. } if !s.truth.app(app).holds(person, Level::Owner)),
            )
        }),
        P::sometimes("a_reader_reads_and_cannot_write", |m, s: &State| {
            any_answer(m, s, |who, token, app, op, answer| {
                let update = |id| m.decide(&s.real, who, token, app, Op::Update { id });
                matches!((op, answer), (Op::Read { id }, Answer::Value(_)) if update(id) == Answer::Refused)
            })
        }),
        P::sometimes("the_platform_can_delete_an_app_but_not_read_it", |m, s: &State| {
            any_order(s, |app, id, _| {
                m.decide(&s.real, Who::Platform, None, app, Op::Read { id }) == Answer::Refused
                    && m.decide(&s.real, Who::Platform, None, app, Op::Delete) == Answer::Done
            })
        }),
        P::sometimes("an_owner_gives_up_ownership_to_another_owner", |m, s: &State| {
            any_answer(
                m,
                s,
                |_, _, app, op, answer| matches!((op, answer), (Op::Revoke { person }, Answer::Done) if s.truth.app(app).holds(person, Level::Owner)),
            )
        }),
        P::sometimes("a_token_for_one_app_stops_at_a_sibling_where_its_person_holds_a_grant", |m, s: &State| {
            any_answer(m, s, |who, token, app, op, answer| {
                token.is_some_and(|only| only != app && only.tenant == app.tenant)
                    && answer == Answer::Refused
                    && matches!(m.decide(&s.real, who, None, app, op), Answer::Value(_))
            })
        }),
        P::sometimes("a_person_makes_an_app_and_is_its_first_owner", |_, s: &State| {
            TENANTS.iter().any(|&t| {
                let made = s.truth.app(App::new(t, 2));
                made.status == Status::NoBundle && PEOPLE.iter().any(|&p| made.holds(p, Level::Owner))
            })
        }),
        P::sometimes("an_app_with_no_bundle_is_imported_and_the_second_deploy_closes_the_cycle", |_, s: &State| {
            App::starting().any(|a| {
                let c = App::new(a.tenant, 2);
                s.truth.app(a).alias == Some(c) && s.truth.app(c).alias == Some(a)
            })
        }),
        // Ids and unique keys.
        P::sometimes("one_new_id_is_made_and_read_in_both_apps_of_a_tenant", |m, s: &State| {
            sibling_pairs(|a, b| each_reads_its_own_order_2(m, s, a, b))
        }),
        P::sometimes("one_new_id_is_made_and_read_in_two_tenants", |m, s: &State| {
            tenant_pairs(|a, b| each_reads_its_own_order_2(m, s, a, b))
        }),
        P::sometimes("one_new_unique_key_value_is_held_in_both_apps_of_a_tenant", |_, s: &State| {
            sibling_pairs(|a, b| holds_code(s, a, 1) && holds_code(s, b, 1))
        }),
        P::sometimes("one_new_unique_key_value_is_held_in_two_tenants", |_, s: &State| {
            tenant_pairs(|a, b| holds_code(s, a, 1) && holds_code(s, b, 1))
        }),
        P::sometimes("a_held_id_is_refused_inside_its_own_app", |m, s: &State| {
            any_answer(
                m,
                s,
                |_, _, _, op, answer| matches!((op, answer), (Op::Create { id, .. }, Answer::Conflict { holder }) if holder == id),
            )
        }),
        P::sometimes("a_held_unique_key_is_refused_inside_its_own_app", |m, s: &State| {
            any_answer(
                m,
                s,
                |_, _, _, op, answer| matches!((op, answer), (Op::Create { id, .. }, Answer::Conflict { holder }) if holder != id),
            )
        }),
        // Messages.
        P::sometimes("a_message_applies_where_it_was_declared", |_, s: &State| {
            any_order(s, |_, _, o| matches!(o.last_by, Who::App { .. }))
        }),
        P::sometimes("a_message_applies_once_its_person_holds_a_grant_in_the_receiver", |_, s: &State| {
            any_order(s, |app, _, o| {
                s.truth.app(app).asks_for_the_person_behind && matches!(o.last_by, Who::App { .. })
            })
        }),
        P::sometimes("a_receiver_refuses_a_person_who_holds_no_grant_in_it", |_, s: &State| {
            refused_though_named(s, |x| x.published && s.truth.app(x.to).asks_for_the_person_behind)
        }),
        P::sometimes("a_receiver_refuses_an_action_it_does_not_publish", |_, s: &State| {
            refused_though_named(s, |x| {
                let receiver = s.truth.app(x.to);
                !x.published && (!receiver.asks_for_the_person_behind || receiver.holds(x.behind, Level::Writer))
            })
        }),
        P::sometimes("a_receiver_refuses_a_sender_it_does_not_name", |_, s: &State| {
            s.truth.wire.iter().any(|x| s.truth.app(x.to).alias != Some(x.from) && decision(s, x) == Some(false))
        }),
        P::sometimes("a_late_copy_of_a_refused_message_stays_refused", |m, s: &State| {
            s.truth.wire.iter().any(|x| decision(s, x) == Some(false) && m.would_apply(&s.real, x))
        }),
        P::sometimes("an_applied_answer_returns_to_its_sender", |_, s: &State| {
            any_order(s, |_, _, o| o.answer.is_some_and(|(_, applied)| applied))
        }),
        P::sometimes("a_refused_answer_returns_to_its_sender", |_, s: &State| {
            any_order(s, |_, _, o| o.answer.is_some_and(|(_, applied)| !applied))
        }),
        P::sometimes("a_sender_is_refused_a_target_it_did_not_declare", |m, s: &State| {
            send_refused_because(m, s, |app, to| s.truth.app(app).alias != Some(to))
        }),
        P::sometimes("a_sender_is_refused_a_deleted_target", |m, s: &State| sender_refused_for(m, s, Status::Deleted)),
        P::sometimes("a_sender_is_refused_a_target_with_no_bundle_yet", |m, s: &State| {
            sender_refused_for(m, s, Status::NoBundle)
        }),
        // Revocation and follow-ons.
        P::sometimes("a_revoked_person_is_refused_at_the_next_move", |m, s: &State| {
            any_answer(m, s, |who, _, app, op, answer| {
                answer == Answer::Refused
                    && who.tenant() == Some(app.tenant)
                    && who.person().is_some_and(|p| revoked_in(s, app, p))
                    && matches!(op, Op::Update { id } if has_order(s, app, id))
            })
        }),
        P::sometimes("a_follow_on_applies_as_its_starter", |_, s: &State| {
            any_order(s, |_, _, o| o.fired == Some(true) && o.last_by.person().is_some())
        }),
        P::sometimes("a_follow_on_is_refused_once_its_starter_is_revoked", |_, s: &State| {
            any_order(s, |app, _, o| o.fired == Some(false) && PEOPLE.iter().any(|&p| revoked_in(s, app, p)))
        }),
        P::sometimes("a_message_sent_before_a_revoke_still_lands", |m, s: &State| {
            s.truth
                .wire
                .iter()
                .any(|x| decision(s, x).is_none() && revoked_in(s, x.from, x.behind) && m.would_apply(&s.real, x))
        }),
        // Deletion.
        P::sometimes("an_app_is_deleted_while_its_sibling_keeps_its_orders", |_, s: &State| {
            sibling_pairs(|a, b| (is_deleted(s, a) && has_order(s, b, 1)) || (is_deleted(s, b) && has_order(s, a, 1)))
        }),
        P::sometimes("a_copy_sent_before_its_receiver_was_deleted_is_refused_there", |_, s: &State| {
            any_order(s, |from, id, o| {
                let was_sent = |x: &Message| x.from == from && x.id == id && is_deleted(s, x.to);
                o.answer == Some((from, false)) && s.truth.wire.iter().any(|x| was_sent(x) && decision(s, x).is_none())
            })
        }),
        P::sometimes("an_app_made_after_a_delete_gets_a_new_id", |_, s: &State| {
            TENANTS.iter().any(|&t| {
                s.truth.app(App::new(t, 2)).status == Status::NoBundle
                    && (is_deleted(s, App::new(t, 0)) || is_deleted(s, App::new(t, 1)))
            })
        }),
        // Telemetry.
        P::sometimes("a_refusal_from_inside_the_tenant_is_counted", |_, s: &State| {
            App::every().any(|x| s.truth.app(x).refusal_counted)
        }),
        // What SPEC as written allows, which the README reports.
        P::sometimes("a_message_from_a_deleted_app_still_lands", |_, s: &State| {
            any_order(s, |_, _, o| matches!(o.last_by, Who::App { app, .. } if is_deleted(s, app)))
        }),
        P::sometimes("a_sibling_writes_a_refusal_into_an_app_that_connected_to_nobody", |_, s: &State| {
            s.truth.wire.iter().any(|x| s.truth.app(x.to).alias.is_none() && decision(s, x) == Some(false))
        }),
    ]
}

pub fn all() -> Vec<Property<Isolation>> {
    use Property as P;
    let mut properties = vec![
        P::always(REACHES, |_, s: &State| clean(s, REACHES)),
        P::always(SAME_NAMED, |_, s: &State| clean(s, SAME_NAMED)),
        P::always(DECLARED, |_, s: &State| clean(s, DECLARED)),
        P::always(RECEIVER, |_, s: &State| clean(s, RECEIVER)),
        P::always(ANSWER, |_, s: &State| clean(s, ANSWER)),
        P::always(GRANTS, |_, s: &State| clean(s, GRANTS)),
        P::always(REVOKED, |_, s: &State| clean(s, REVOKED)),
        P::always(FOLLOW_ON, |_, s: &State| clean(s, FOLLOW_ON)),
        P::always(IDS_AND_KEYS, |_, s: &State| clean(s, IDS_AND_KEYS)),
        P::always(OTHERS, |_, s: &State| clean(s, OTHERS)),
        P::always(GONE, |_, s: &State| clean(s, GONE)),
        P::always(TELEMETRY, |_, s: &State| clean(s, TELEMETRY)),
        P::always(AS_IF_APART, |_, s: &State| clean(s, AS_IF_APART)),
        P::always(OWNER, |m: &Isolation, s: &State| {
            App::every().all(|x| {
                !m.is_live(&s.real, x) || PEOPLE.iter().any(|&p| m.level_of(&s.real, x, p) == Some(Level::Owner))
            })
        }),
    ];
    properties.extend(witnesses());
    properties
}

/// Each rule, where SPEC states it ("none" if it does not), and the promise that must fail without it.
#[rustfmt::skip]
pub const RACES: &[(Rule, &str, &str)] = &[
    (Rule::KeyedByApp(Kind::Order), "S-TENANT-02", SAME_NAMED),
    (Rule::KeyedByTenant(Kind::Order), "S-TENANT-01", SAME_NAMED),
    (Rule::KeyedByApp(Kind::Grant), "S-TENANT-02", REACHES),
    (Rule::KeyedByTenant(Kind::Grant), "S-TENANT-01", GRANTS),
    (Rule::KeyedByApp(Kind::Holder), "S-COMMIT-04", IDS_AND_KEYS),
    (Rule::KeyedByTenant(Kind::Holder), "S-TENANT-01", IDS_AND_KEYS),
    (Rule::KeyedByApp(Kind::Bundle), "S-TENANT-02", DECLARED),
    (Rule::KeyedByTenant(Kind::Bundle), "S-TENANT-01", DECLARED),
    (Rule::KeyedByApp(Kind::Timer), "S-TENANT-02", FOLLOW_ON),
    (Rule::KeyedByTenant(Kind::Timer), "S-TENANT-01", FOLLOW_ON),
    (Rule::KeyedByApp(Kind::DataKey), "S-TENANT-09", OTHERS),
    (Rule::KeyedByTenant(Kind::DataKey), "S-TENANT-09", OTHERS),
    (Rule::KeyedByApp(Kind::Count), "S-TENANT-07", TELEMETRY),
    (Rule::KeyedByTenant(Kind::Count), "S-TENANT-07", TELEMETRY),
    (Rule::KeyedByApp(Kind::Registry), "S-TENANT-01", OTHERS),
    (Rule::KeyedByTenant(Kind::Registry), "S-TENANT-01", OTHERS),
    (Rule::MessageKeysNameTheirActors, "S-COMMIT-03", RECEIVER),
    (Rule::DoorTakesTheTenantFromTheCredential, "S-AUTH-02", REACHES),
    (Rule::ATokenStaysOnItsApp, "S-AUTH-02", REACHES),
    (Rule::ReadsNeedAGrant, "S-READ-01", REACHES),
    (Rule::WritesNeedAGrant, "S-AUTH-04", REACHES),
    (Rule::PlatformHasNoPermitOnRecords, "S-AUTH-03", REACHES),
    (Rule::OnlyAnOwnerGrantMakesAnOwner, "S-POLICY-09", REACHES),
    (Rule::TheLastOwnerStays, "S-POLICY-09", OWNER),
    (Rule::AnAppIsMadeOnlyForAPerson, "S-POLICY-09", REACHES),
    (Rule::TheFirstOwnerIsItsMaker, "S-TENANT-09", GRANTS),
    (Rule::MovesReadTheCurrentGrants, "S-POLICY-04", REVOKED),
    (Rule::AnUpdateWritesOnlyItsOwnApp, "S-TENANT-02", SAME_NAMED),
    (Rule::AnImportRevealsNothingOfAnotherTenant, "S-TENANT-07", IDS_AND_KEYS),
    (Rule::AnImportStaysInItsTenant, "S-TENANT-02", DECLARED),
    (Rule::AnAppDoesNotImportItself, "S-TENANT-02", DECLARED),
    (Rule::AMessageGoesOnlyThroughItsAlias, "S-WORK-06", DECLARED),
    (Rule::TheSenderChecksItsTarget, "S-WORK-06", DECLARED),
    (Rule::AMessageNamesItsPerson, "S-WORK-06", RECEIVER),
    (Rule::AMessageLandsInItsReceiver, "S-WORK-06", DECLARED),
    (Rule::AReceiverDecidesThroughItsOwnDoor, "S-WORK-06", RECEIVER),
    (Rule::AReceiverRefusesWhatItDoesNotPublish, "S-WORK-06", RECEIVER),
    (Rule::AReceiverReadsOnlyItsOwnGrants, "S-WORK-06", RECEIVER),
    (Rule::AReceiverKeepsItsDecision, "S-WORK-05", RECEIVER),
    (Rule::AMessageActsAsItsSendingApp, "S-AUTH-07", RECEIVER),
    (Rule::ARefusalWritesOnlyItsRecord, "S-WORK-05", RECEIVER),
    (Rule::AMessageBringsNoGrant, "S-WORK-06", GRANTS),
    (Rule::AnAnswerGoesToItsSender, "S-WORK-05", ANSWER),
    (Rule::FollowOnIsDecidedWhenItFires, "S-AUTH-06", FOLLOW_ON),
    (Rule::FollowOnKeepsItsStarter, "S-AUTH-07", FOLLOW_ON),
    (Rule::ATimerStoresItsStarter, "S-AUTH-07", FOLLOW_ON),
    (Rule::ADeleteDestroysItsDataKey, "S-TENANT-09", GONE),
    (Rule::ADeletedIdIsNeverReused, "S-TENANT-09", GONE),
    (Rule::NothingWritesIntoADeletedApp, "S-TENANT-09", GONE),
    (Rule::NoAnswerDependsOnAnotherTenantsDelete, "S-TENANT-07", OTHERS),
    (Rule::ARefusalInsideTheTenantIsCounted, "S-OBSERVE-07", TELEMETRY),
    (Rule::AnotherTenantsRefusalIsNotCounted, "none", TELEMETRY),
];
