//! The promises, the audits that check them at each step, and a witness for each legal path.
//!
//! An audit never asks the door. It compares what a step did with the truth: the app's own run alone, where
//! no other app's input ever arrived, and the app registry. A step that breaks a promise marks it in
//! `State::broken`. With every rule in place nothing is ever marked, so the audits add no states.

use crate::model::*;
use stateright::Property;

const REACHES: &str = "a_caller_reaches_only_what_its_tenant_app_and_grant_allow";
const SAME_NAMED: &str = "a_same_named_order_in_another_app_is_never_read_or_written";
const DECLARED: &str = "a_message_arrives_only_where_declared";
const RECEIVER: &str = "a_message_changes_its_receiver_only_as_the_receiver_allows";
const ANSWER: &str = "an_answer_goes_only_to_its_sender";
const REVOKED: &str = "a_revoked_grant_stops_at_the_next_move";
const FOLLOW_ON: &str = "a_follow_on_never_acts_with_more_than_it_had";
const IDS_AND_KEYS: &str = "ids_and_unique_keys_never_collide_with_or_reveal_another_apps";
const OTHERS: &str = "deleting_an_app_leaves_the_others_untouched";
const GONE: &str = "a_deleted_app_is_gone_for_good";
const OWNER: &str = "every_live_app_keeps_an_owner";
const AS_IF_ALONE: &str = "every_app_behaves_as_if_the_others_were_not_there";
const FOREIGN: &str = "a_stored_foreign_id_reaches_only_the_app_it_came_from";

/// The promises a step marks when it breaks them. A promise's place here is its bit in `State::broken`.
const MARKED: [&str; 11] =
    [REACHES, SAME_NAMED, DECLARED, RECEIVER, REVOKED, FOLLOW_ON, IDS_AND_KEYS, OTHERS, GONE, AS_IF_ALONE, FOREIGN];

fn bit(promise: &str) -> u32 {
    1 << MARKED.iter().position(|p| *p == promise).expect("a marked promise")
}

fn clean(s: &State, promise: &str) -> bool {
    s.broken & bit(promise) == 0
}

/// True if this person holds at least `need` in the app's own run, whatever the door believes.
fn truly_holds(m: &Isolation, s: &State, app: App, person: Option<Person>, need: Level) -> bool {
    let grants = &s.alone[app.slot()].grants;
    person.and_then(|p| grants.get(&m.grant_key(app, p))).is_some_and(|g| !g.revoked && g.level >= need)
}

fn is_deleted(s: &State, app: App) -> bool {
    s.apps.get(&app) == Some(&true)
}

pub fn audit_call(m: &Isolation, s: &State, who: Who, app: App, op: Op, real: Answer, alone: Answer, broken: &mut u32) {
    if real != alone {
        *broken |= bit(AS_IF_ALONE);
        if matches!(op, Op::Create { .. }) {
            *broken |= bit(IDS_AND_KEYS);
        }
    }
    if real == Answer::Refused {
        return;
    }
    let same_tenant = who.tenant() == Some(app.tenant);
    let holds = |need| same_tenant && truly_holds(m, s, app, who.person(), need);
    let allowed = match op {
        Op::Read { .. } => holds(Level::Reader),
        Op::Create { .. } | Op::Update { .. } | Op::Arm { .. } | Op::Send { .. } => holds(Level::Writer),
        Op::Grant { .. } | Op::Revoke { .. } | Op::Deploy { .. } => holds(Level::Owner),
        Op::Delete => who == Who::Platform || holds(Level::Owner),
    };
    if !allowed {
        *broken |= bit(REACHES);
    }
    let grants = &s.alone[app.slot()].grants;
    if same_tenant && who.person().and_then(|p| grants.get(&m.grant_key(app, p))).is_some_and(|g| g.revoked) {
        *broken |= bit(REVOKED);
    }
    if matches!(real, Answer::Value(order) if order.home != app) {
        *broken |= bit(SAME_NAMED);
    }
    if is_deleted(s, app) {
        *broken |= bit(GONE);
    }
}

pub fn audit_send(m: &Isolation, s: &State, app: App, message: &Message, broken: &mut u32) {
    let declared = s.alone[app.slot()].imports.get(&m.alias_key(app));
    if declared != Some(&message.to) || message.to.tenant != app.tenant || message.to == app {
        *broken |= bit(DECLARED);
    }
    let order = s.real.orders.get(&m.order_key(app, message.id));
    if order.and_then(|o| o.foreign).is_some_and(|came_from| came_from != message.to) {
        *broken |= bit(FOREIGN);
    }
}

pub fn audit_fire(m: &Isolation, s: &State, app: App, id: Id, did: Option<Who>, alone: Option<Who>, broken: &mut u32) {
    if did != alone {
        *broken |= bit(AS_IF_ALONE);
    }
    let Some(who) = did else { return };
    let stored = s.real.timers.get(&m.timer_key(app, id)).map(|timer| timer.0);
    if stored != Some(who) || !truly_holds(m, s, app, who.person(), Level::Writer) {
        *broken |= bit(FOLLOW_ON);
    }
    if is_deleted(s, app) {
        *broken |= bit(GONE);
    }
}

pub fn audit_delivery(
    m: &Isolation,
    s: &State,
    written_by: Option<Who>,
    message: &Message,
    applied: bool,
    alone: Option<bool>,
    broken: &mut u32,
) {
    if alone.is_some_and(|alone| alone != applied) {
        *broken |= bit(AS_IF_ALONE);
    }
    if !applied {
        return;
    }
    let to = message.to;
    let named = s.alone[to.slot()].imports.get(&m.alias_key(to)) == Some(&message.from);
    let person_ok = !to.asks_for_the_person_behind() || truly_holds(m, s, to, message.behind, Level::Writer);
    let as_sender = written_by == Some(Who::App { app: message.from, behind: message.behind });
    if !named || !person_ok || !as_sender || !message.published {
        *broken |= bit(RECEIVER);
    }
    if is_deleted(s, to) || is_deleted(s, message.from) {
        *broken |= bit(GONE);
    }
}

pub fn audit_delete(m: &Isolation, s: &State, after: &World, deleted: App, broken: &mut u32) {
    if !s.apps.keys().filter(|&&x| x != deleted).all(|&x| same_view(m, &s.real, after, x)) {
        *broken |= bit(OTHERS);
    }
}

pub fn audit_create_app(s: &State, who: Who, tenant: u8, app: App, broken: &mut u32) {
    if who.tenant() != Some(tenant) {
        *broken |= bit(REACHES);
    }
    if is_deleted(s, app) {
        *broken |= bit(GONE);
    }
}

/// Everything of app x two worlds hold, read through the same keys the kernel reads it by.
fn same_view(m: &Isolation, a: &World, b: &World, x: App) -> bool {
    let decided = |w: &World| {
        let of_x = |k: &(Key, Key, u8)| (k.0.tenant, k.0.app) == (x.tenant, x.n);
        w.decided.iter().filter(|(k, _)| of_x(k)).map(|(k, v)| (*k, *v)).collect::<Vec<_>>()
    };
    IDS.iter().all(|&id| {
        a.orders.get(&m.order_key(x, id)) == b.orders.get(&m.order_key(x, id))
            && a.timers.get(&m.timer_key(x, id)) == b.timers.get(&m.timer_key(x, id))
    }) && CODES.iter().all(|&c| a.holders.get(&m.holder_key(x, c)) == b.holders.get(&m.holder_key(x, c)))
        && PEOPLE.iter().all(|&p| a.grants.get(&m.grant_key(x, p)) == b.grants.get(&m.grant_key(x, p)))
        && a.imports.get(&m.alias_key(x)) == b.imports.get(&m.alias_key(x))
        && a.data_keys.contains(&m.data_key(x)) == b.data_keys.contains(&m.data_key(x))
        && a.counted.contains(&x) == b.counted.contains(&x)
        && decided(a) == decided(b)
}

fn any_answer(m: &Isolation, s: &State, f: impl Fn(Who, App, Op, Answer) -> bool) -> bool {
    let live = m.calls.iter().filter(|(_, app, _)| s.apps.contains_key(app));
    live.into_iter().any(|&(who, app, op)| f(who, app, op, m.decide(&s.real, &s.apps, who, app, op)))
}

fn any_order(m: &Isolation, s: &State, f: impl Fn(App, Id, &Order) -> bool) -> bool {
    let order = |&app: &App, id: Id| s.real.orders.get(&m.order_key(app, id)).is_some_and(|o| f(app, id, o));
    s.apps.keys().any(|app| IDS.iter().any(|&id| order(app, id)))
}

fn has_order(m: &Isolation, s: &State, app: App, id: Id) -> bool {
    s.real.orders.contains_key(&m.order_key(app, id))
}

fn holds_code(m: &Isolation, s: &State, app: App, code: Code) -> bool {
    s.real.holders.contains_key(&m.holder_key(app, code))
}

fn revoked_in(m: &Isolation, s: &State, app: App, person: Option<Person>) -> bool {
    person.and_then(|p| s.real.grants.get(&m.grant_key(app, p))).is_some_and(|g| g.revoked)
}

fn siblings(f: impl Fn(App, App) -> bool) -> bool {
    TENANTS.iter().any(|&t| f(App::new(t, 0), App::new(t, 1)))
}

/// A message on the wire, whose receiver names its sender and holds the target, that it would refuse.
fn refused_though_named(m: &Isolation, s: &State, why: impl Fn(&Message) -> bool) -> bool {
    s.wire.iter().any(|x| {
        let named = s.real.imports.get(&m.alias_key(x.to)) == Some(&x.from);
        named && why(x) && has_order(m, s, x.to, x.id) && !m.would_apply(&s.real, &s.apps, x)
    })
}

/// Every legal path, so that no property holds by nothing happening. Every app starts with Order 1 under key
/// value 0, so the ones on same names ask for what a move made.
fn witnesses() -> Vec<Property<Isolation>> {
    use Property as P;
    vec![
        // A caller's reach.
        P::sometimes("a_person_given_a_grant_writes_an_order", |m, s: &State| {
            any_order(m, s, |app, _, o| matches!(o.last_by, Who::Person { person, .. } if person != app.first_owner()))
        }),
        P::sometimes("a_reader_reads_and_cannot_write", |m, s: &State| {
            any_answer(m, s, |who, app, op, answer| {
                let update = |id| m.decide(&s.real, &s.apps, who, app, Op::Update { id });
                matches!((op, answer), (Op::Read { id }, Answer::Value(_)) if update(id) == Answer::Refused)
            })
        }),
        P::sometimes("the_platform_can_delete_an_app_but_not_read_it", |m, s: &State| {
            any_order(m, s, |app, id, _| {
                m.decide(&s.real, &s.apps, Who::Platform, app, Op::Read { id }) == Answer::Refused
                    && m.decide(&s.real, &s.apps, Who::Platform, app, Op::Delete) == Answer::Done
            })
        }),
        P::sometimes("an_owner_gives_up_ownership_to_another_owner", |m, s: &State| {
            any_answer(m, s, |_, app, op, answer| {
                let owner = |p| m.level_of(&s.real, app, p) == Some(Level::Owner);
                matches!((op, answer), (Op::Revoke { person }, Answer::Done) if owner(person))
            })
        }),
        // Ids and unique keys.
        P::sometimes("one_new_id_is_made_in_both_apps_of_a_tenant", |m, s: &State| {
            siblings(|a, b| has_order(m, s, a, 2) && has_order(m, s, b, 2))
        }),
        P::sometimes("one_new_unique_key_value_is_held_in_both_apps_of_a_tenant", |m, s: &State| {
            siblings(|a, b| holds_code(m, s, a, 1) && holds_code(m, s, b, 1))
        }),
        P::sometimes("a_held_id_is_refused_inside_its_own_app", |m, s: &State| {
            any_answer(
                m,
                s,
                |_, _, op, answer| matches!((op, answer), (Op::Create { id, .. }, Answer::Conflict { holder }) if holder == id),
            )
        }),
        P::sometimes("a_held_unique_key_is_refused_inside_its_own_app", |m, s: &State| {
            any_answer(
                m,
                s,
                |_, _, op, answer| matches!((op, answer), (Op::Create { id, .. }, Answer::Conflict { holder }) if holder != id),
            )
        }),
        // Messages.
        P::sometimes("a_message_applies_where_it_was_declared", |m, s: &State| {
            any_order(m, s, |_, _, o| matches!(o.last_by, Who::App { behind: Some(_), .. }))
        }),
        P::sometimes("a_message_applies_once_its_person_holds_a_grant_in_the_receiver", |m, s: &State| {
            any_order(m, s, |app, _, o| app.asks_for_the_person_behind() && matches!(o.last_by, Who::App { .. }))
        }),
        P::sometimes("a_receiver_refuses_a_person_who_holds_no_grant_in_it", |m, s: &State| {
            refused_though_named(m, s, |x| x.published && x.to.asks_for_the_person_behind())
        }),
        P::sometimes("a_receiver_refuses_an_action_it_does_not_publish", |m, s: &State| {
            refused_though_named(m, s, |x| !x.published)
        }),
        P::sometimes("a_receiver_refuses_a_sender_it_does_not_name", |m, s: &State| {
            s.wire
                .iter()
                .any(|x| s.real.imports.get(&m.alias_key(x.to)) != Some(&x.from) && !m.would_apply(&s.real, &s.apps, x))
        }),
        P::sometimes("an_applied_answer_returns_to_its_sender", |m, s: &State| {
            any_order(m, s, |_, _, o| o.answer.is_some_and(|(_, applied)| applied))
        }),
        P::sometimes("a_refused_answer_returns_to_its_sender", |m, s: &State| {
            any_order(m, s, |_, _, o| o.answer.is_some_and(|(_, applied)| !applied))
        }),
        // Revocation and follow-ons.
        P::sometimes("a_revoked_person_is_refused_at_the_next_move", |m, s: &State| {
            any_answer(m, s, |who, app, op, answer| {
                answer == Answer::Refused
                    && who.tenant() == Some(app.tenant)
                    && revoked_in(m, s, app, who.person())
                    && matches!(op, Op::Update { id } if has_order(m, s, app, id))
            })
        }),
        P::sometimes("a_follow_on_applies_as_its_starter", |m, s: &State| {
            any_order(m, s, |_, _, o| o.fired == Some(true) && o.last_by.person().is_some())
        }),
        P::sometimes("a_follow_on_is_refused_once_its_starter_is_revoked", |m, s: &State| {
            any_order(m, s, |app, _, o| {
                o.fired == Some(false) && PEOPLE.iter().any(|&p| revoked_in(m, s, app, Some(p)))
            })
        }),
        P::sometimes("a_message_sent_before_a_revoke_still_lands", |m, s: &State| {
            s.wire.iter().any(|x| revoked_in(m, s, x.from, x.behind) && m.would_apply(&s.real, &s.apps, x))
        }),
        // Deletion.
        P::sometimes("an_app_is_deleted_while_its_sibling_keeps_its_orders", |m, s: &State| {
            siblings(|a, b| (is_deleted(s, a) && has_order(m, s, b, 1)) || (is_deleted(s, b) && has_order(m, s, a, 1)))
        }),
        P::sometimes("a_message_to_a_deleted_app_is_refused", |m, s: &State| {
            s.wire.iter().any(|x| is_deleted(s, x.to) && !m.would_apply(&s.real, &s.apps, x))
        }),
        P::sometimes("a_message_from_a_deleted_app_is_refused", |m, s: &State| {
            refused_though_named(m, s, |x| x.published && is_deleted(s, x.from) && !x.to.asks_for_the_person_behind())
        }),
        P::sometimes("an_app_made_after_a_delete_gets_a_new_id", |_, s: &State| {
            TENANTS.iter().any(|&t| {
                s.apps.get(&App::new(t, 2)) == Some(&false)
                    && (is_deleted(s, App::new(t, 0)) || is_deleted(s, App::new(t, 1)))
            })
        }),
        // Two things SPEC as written allows, which the README reports.
        P::sometimes("an_alias_moves_to_another_app_while_an_order_holds_its_foreign_id", |m, s: &State| {
            any_order(m, s, |app, _, o| {
                s.real
                    .imports
                    .get(&m.alias_key(app))
                    .is_some_and(|&to| o.foreign.is_some_and(|came_from| came_from != to))
            })
        }),
        P::sometimes("a_sibling_writes_a_refusal_into_an_app_that_connected_to_nobody", |m, s: &State| {
            s.real.decided.iter().any(|((to, ..), applied)| {
                !applied && !s.real.imports.contains_key(&m.alias_key(App::new(to.tenant, to.app)))
            })
        }),
    ]
}

pub fn all() -> Vec<Property<Isolation>> {
    use Property as P;
    let mut properties = vec![
        P::always(REACHES, |_, s: &State| clean(s, REACHES)),
        P::always(SAME_NAMED, |m, s: &State| clean(s, SAME_NAMED) && !any_order(m, s, |app, _, o| o.home != app)),
        P::always(DECLARED, |_, s: &State| clean(s, DECLARED)),
        P::always(RECEIVER, |_, s: &State| clean(s, RECEIVER)),
        P::always(ANSWER, |m, s: &State| {
            !any_order(m, s, |app, _, o| o.answer.is_some_and(|(sender, _)| sender != app))
        }),
        P::always(REVOKED, |_, s: &State| clean(s, REVOKED)),
        P::always(FOLLOW_ON, |_, s: &State| clean(s, FOLLOW_ON)),
        P::always(IDS_AND_KEYS, |_, s: &State| clean(s, IDS_AND_KEYS)),
        P::always(OTHERS, |_, s: &State| clean(s, OTHERS)),
        P::always(GONE, |_, s: &State| clean(s, GONE)),
        P::always(OWNER, |m, s: &State| {
            let has_owner = |app: App| PEOPLE.iter().any(|&p| truly_holds(m, s, app, Some(p), Level::Owner));
            s.apps.iter().all(|(&app, &deleted)| deleted || has_owner(app))
        }),
        P::always(AS_IF_ALONE, |m, s: &State| {
            clean(s, AS_IF_ALONE) && s.apps.keys().all(|&x| same_view(m, &s.real, &s.alone[x.slot()], x))
        }),
        P::always(FOREIGN, |_, s: &State| clean(s, FOREIGN)),
    ];
    properties.extend(witnesses());
    properties
}

/// Each rule, where SPEC states it ("none" if it does not), and the promise that must fail without it.
#[rustfmt::skip]
pub const RACES: &[(Rule, &str, &str)] = &[
    (Rule::OrdersKeyedByApp, "S-TENANT-02", SAME_NAMED),
    (Rule::OrdersKeyedByTenant, "S-TENANT-01", SAME_NAMED),
    (Rule::GrantsKeyedByApp, "S-TENANT-02", REACHES),
    (Rule::UniqueKeysKeyedByApp, "S-COMMIT-04", IDS_AND_KEYS),
    (Rule::MessageKeysNameTheirActors, "S-COMMIT-03", AS_IF_ALONE),
    (Rule::ImportsKeyedByApp, "S-TENANT-02", DECLARED),
    (Rule::TimersKeyedByApp, "S-TENANT-01", AS_IF_ALONE),
    (Rule::DoorTakesTheTenantFromTheCredential, "S-AUTH-02", REACHES),
    (Rule::ReadsNeedAGrant, "S-READ-01", REACHES),
    (Rule::WritesNeedAGrant, "S-AUTH-04", REACHES),
    (Rule::PlatformHasNoPermitOnRecords, "S-AUTH-03", REACHES),
    (Rule::OnlyAnOwnerGrantMakesAnOwner, "S-POLICY-09", REACHES),
    (Rule::TheLastOwnerStays, "S-POLICY-09", OWNER),
    (Rule::AnAppIsMadeOnlyForAPerson, "S-POLICY-09", REACHES),
    (Rule::MovesReadTheCurrentGrants, "S-POLICY-04", REVOKED),
    (Rule::FollowOnIsDecidedWhenItFires, "S-AUTH-06", FOLLOW_ON),
    (Rule::FollowOnKeepsItsStarter, "S-AUTH-07", FOLLOW_ON),
    (Rule::AnImportStaysInItsTenant, "S-TENANT-02", DECLARED),
    (Rule::AnAppDoesNotImportItself, "S-TENANT-02", DECLARED),
    (Rule::AReceiverDecidesThroughItsOwnDoor, "S-WORK-06", RECEIVER),
    (Rule::AReceiverRefusesWhatItDoesNotPublish, "S-WORK-06", RECEIVER),
    (Rule::AReceiverReadsOnlyItsOwnGrants, "S-WORK-06", RECEIVER),
    (Rule::AMessageActsAsItsSendingApp, "S-AUTH-07", RECEIVER),
    (Rule::AnAnswerGoesToItsSender, "S-WORK-05", ANSWER),
    (Rule::ADeleteDestroysItsDataKey, "S-TENANT-09", GONE),
    (Rule::ADeleteDestroysOnlyItsOwnKey, "S-TENANT-09", OTHERS),
    (Rule::ADeletedIdIsNeverReused, "S-TENANT-09", GONE),
    (Rule::AMessageFromADeletedAppIsRefused, "none", GONE),
    (Rule::AForeignIdKeepsItsApp, "none", FOREIGN),
    (Rule::AnotherTenantsRefusalIsNotCounted, "none", AS_IF_ALONE),
];
