//! What S-LOG-03, S-READ-04 and S-LOG-07 promise, each as a property of every state, with a witness for each
//! thing a property would otherwise pass by never meeting.

use crate::model::*;
use stateright::Property;

/// S-LOG-03: every row names a position its actor has confirmed, and holds exactly what applying that log up to
/// that position gives, its chain head and next due time included. S-LOG-07: a read names the head at the position
/// it reflects.
fn each_row_is_its_log_at_its_position(m: &IndexModel, s: &State) -> bool {
    m.served(s).rows.iter().all(|(rec, row)| {
        let log = &s.logs[m.owner(*rec)];
        row.pos <= log.confirmed
            && IndexModel::content(&log.entries[..row.pos as usize]).row(*rec) == Some(row.shown())
            && row.head == m.head_at(log, row.pos)
    })
}

/// S-LOG-03: each position only moves forward, per record and per actor.
fn positions_only_move_forward(_: &IndexModel, s: &State) -> bool {
    !s.went_back
}

/// S-LOG-03: a read naming a minimum position is answered only from that actor's state at or after it. Each record
/// of the actor is shown as it stood at some confirmed position at or after the minimum.
fn a_min_position_read_is_at_or_after_it(m: &IndexModel, s: &State) -> bool {
    let served = m.served(s);
    (0..m.index()).filter(|a| m.kind(*a) == Kind::Records).all(|a| {
        let log = &s.logs[a];
        (1..=log.confirmed)
            .filter(|min| m.answers_min(&served, a, *min))
            .all(|min| {
                m.size.actors[a].records.iter().all(|rec| {
                    let found = served.live(*rec);
                    (min..=log.confirmed).any(|at| IndexModel::content(&log.entries[..at as usize]).live(*rec) == found)
                })
            })
    })
}

/// S-READ-04: the last commit that changes a row or due time, or a control or registry actor's last own commit.
fn last_worth_feeding(m: &IndexModel, a: Actor, log: &Log) -> Pos {
    let mut last = 0;
    for at in 1..=log.entries.len() {
        let body = &log.entries[at - 1].body;
        let changed = IndexModel::content(&log.entries[..at]) != IndexModel::content(&log.entries[..at - 1]);
        if changed || (m.kind(a) == Kind::HeadOnly && matches!(body, Body::Real)) {
            last = at as Pos;
        }
    }
    last
}

/// S-READ-04: at rest no actor has a feed left, so each goes idle; every record's row is what its log ends in, so a
/// lost feed was repaired; and the index has each actor's newest head worth feeding.
fn at_rest_the_index_matches_every_log(m: &IndexModel, s: &State) -> bool {
    if !m.at_rest(s) {
        return true;
    }
    let served = m.served(s);
    (0..m.index()).all(|a| {
        let log = &s.logs[a];
        let (content, out) = m.fold(a, &log.entries);
        let reached = last_worth_feeding(m, a, log);
        out.pending.is_none()
            && out.waiting.is_none()
            && (reached == 0 || served.heads.get(&a).is_some_and(|head| head.0 >= reached))
            && m.size.actors[a]
                .records
                .iter()
                .all(|rec| content.live(*rec) == served.live(*rec))
    }) && s.fill.as_ref().is_none_or(|fill| fill.filled)
}

/// S-READ-02 and S-READ-04: a list filtering on any value holds exactly the records a single read of each, at the
/// position its row names, would return, seen as the converters map them (S-LOG-03, S-EVOLVE-03).
fn a_list_holds_what_single_reads_return(m: &IndexModel, s: &State) -> bool {
    let served = m.served(s);
    (0..13).all(|wanted| {
        let single = |(rec, row): (&Rec, &Row)| {
            let log = &s.logs[m.owner(*rec)];
            let content = IndexModel::content(&log.entries[..(row.pos as usize).min(log.entries.len())]);
            let (value, shape) = content.records.get(rec).copied().unwrap_or((None, s.served));
            (IndexModel::read_as(s.served, value, shape) == Some(wanted)).then_some(*rec)
        };
        served
            .rows
            .iter()
            .filter_map(single)
            .collect::<std::collections::BTreeSet<_>>()
            == m.list(s, &served, wanted)
    })
}

/// S-LOG-03, S-READ-04: a list on a newly declared index answers only once the pass has filled it. A rebuild that
/// fails publishes nothing, so a filled index misses no row.
fn a_filled_index_misses_no_row(m: &IndexModel, s: &State) -> bool {
    let served = m.served(s);
    s.fill
        .as_ref()
        .is_none_or(|fill| !fill.filled || served.rows.keys().all(|rec| fill.covered.contains(rec)))
}

/// S-READ-04: one feed for each commit that changes a row or its actor's next due time and none for any other, a
/// feed that ended unknown being followed by a fresh one. So each record actor's feeds are bounded by its work.
fn feeds_come_only_from_changes_and_unknowns(m: &IndexModel, s: &State) -> bool {
    (0..m.index()).filter(|a| m.kind(*a) == Kind::Records).all(|a| {
        let entries = &s.logs[a].entries;
        let changes = (1..=entries.len())
            .filter(|at| IndexModel::content(&entries[..*at]) != IndexModel::content(&entries[..*at - 1]))
            .count();
        let unknowns = entries
            .iter()
            .filter(|e| matches!(e.body, Body::Outcome { known: false, .. }))
            .count();
        m.fold(a, entries).1.feeds_made as usize <= changes + unknowns
    })
}

/// S-LOG-07 with S-READ-04: a control or registry actor feeds its head at most once a period and only if it moved,
/// where the feed's own commit and its outcome's are not a move, or it would feed every period for ever.
fn a_head_feed_follows_the_actors_own_commit(m: &IndexModel, s: &State) -> bool {
    (0..m.index()).filter(|a| m.kind(*a) == Kind::HeadOnly).all(|a| {
        let entries = &s.logs[a].entries;
        let count = |wanted: fn(&Body) -> bool| entries.iter().filter(|e| wanted(&e.body)).count();
        count(|body| matches!(body, Body::HeadFeed)) <= count(|body| matches!(body, Body::Real))
    })
}

/// Every tampering of one confirmed position left in this log, with the links it gives.
fn each_tamper(m: &IndexModel, log: &Log, mut check: impl FnMut(Pos, Tamper, Vec<Link>) -> bool) -> bool {
    let links = m.links(log);
    (log.base + 1..=log.confirmed).all(|p| {
        [
            Tamper::EditInPlace(p),
            Tamper::EditAndRelink(p),
            Tamper::Remove(p),
            Tamper::Swap(p),
        ]
        .into_iter()
        .all(|tamper| m.tampered(&links, tamper).is_none_or(|forged| check(p, tamper, forged)))
    })
}

/// S-LOG-07: an untampered log verifies against every head it ever gave, after compaction and after erasure, which
/// rewrites nothing, since what the chain covers is sealed.
fn an_honest_log_verifies(m: &IndexModel, s: &State) -> bool {
    s.logs.iter().all(|log| {
        let kept: Vec<_> = (log.base + 1..=log.confirmed)
            .map(|at| (at, m.head_at(log, at)))
            .collect();
        m.verify(&m.links(log), log.base, s.erased, &kept) == Verdict::Holds
    })
}

/// S-LOG-07: a rewrite, removal or reordering of a confirmed entry still in the log shows against one head kept from
/// that position or later, for each actor, the index actor included.
fn a_tamper_shows_against_a_head_kept_at_or_after_it(m: &IndexModel, s: &State) -> bool {
    s.logs.iter().all(|log| {
        each_tamper(m, log, |p, _, forged| {
            (p..=log.confirmed)
                .all(|q| m.verify(&forged, log.base, s.erased, &[(q, m.head_at(log, q))]) != Verdict::Holds)
        })
    })
}

/// S-LOG-07's plant: an in-place edit of one entry, with a head kept from that position or later, is named exactly.
fn an_in_place_edit_is_named(m: &IndexModel, s: &State) -> bool {
    s.logs.iter().all(|log| {
        each_tamper(m, log, |p, tamper, forged| {
            !matches!(tamper, Tamper::EditInPlace(_))
                || (p..=log.confirmed).all(|q| {
                    let verdict = m.verify(&forged, log.base, s.erased, &[(q, m.head_at(log, q))]);
                    verdict == Verdict::BrokenAt(p) || verdict == Verdict::HeadDiffersAt(p)
                })
        })
    })
}

/// S-LOG-07: the anchor names heads each true at its position, and at rest it names every actor that has committed,
/// each at or after its last commit worth feeding, so removing a whole log shows against it.
fn the_anchor_names_each_actors_true_head(m: &IndexModel, s: &State) -> bool {
    let anchor = m.anchor(s, &m.served(s));
    let true_heads = anchor.iter().all(|(a, (pos, head))| {
        let log = &s.logs[*a];
        *pos <= log.confirmed && *head == m.head_at(log, *pos)
    });
    let every_actor = !m.at_rest(s)
        || (0..m.index()).all(|a| {
            let reached = last_worth_feeding(m, a, &s.logs[a]);
            reached == 0 || anchor.get(&a).is_some_and(|head| head.0 >= reached)
        });
    true_heads && every_actor
}

/// X-1: a list naming any receipt as its minimum position gets an answer once nothing is left to do. Not a promise:
/// S-LOG-03 allows a typed retryable outcome. It fails: a commit that changes neither a row nor a due time feeds
/// nothing, so its receipt's position is never reached. Finding F-1 in RESULTS.md.
fn at_rest_a_list_naming_any_receipt_is_answered(m: &IndexModel, s: &State) -> bool {
    if !m.at_rest(s) {
        return true;
    }
    let served = m.served(s);
    (0..m.index()).filter(|a| m.kind(*a) == Kind::Records).all(|a| {
        let log = &s.logs[a];
        let receipts = (1..=log.confirmed).filter(|at| matches!(log.entries[*at as usize - 1].body, Body::Move { .. }));
        receipts.into_iter().all(|at| m.answers_min(&served, a, at))
    })
}

pub const EXPECTED_TO_FAIL: &[&str] = &["X-1 at_rest_a_list_naming_any_receipt_is_answered"];

fn sometimes(name: &'static str, reached: fn(&IndexModel, &State) -> bool) -> Property<IndexModel> {
    Property::sometimes(name, reached)
}

fn witnesses(size: &Size) -> Vec<Property<IndexModel>> {
    let mut all = vec![
        // S-LOG-03: a minimum position not reached yet gets the typed retryable outcome.
        sometimes("W-retry a_min_position_read_gets_a_retryable", |m, s| {
            let served = m.served(s);
            (0..m.index()).any(|a| (1..=s.logs[a].confirmed).any(|min| !m.answers_min(&served, a, min)))
        }),
        // A commit that feeds nothing leaves the row where it was, and the chain moved on.
        sometimes("W-behind the_log_is_past_the_row_with_no_feed_due", |m, s| {
            let served = m.served(s);
            (0..m.index()).any(|a| {
                let log = &s.logs[a];
                let (_, out) = m.fold(a, &log.entries);
                out.pending.is_none() && served.heads.get(&a).is_some_and(|head| head.0 < log.confirmed)
            })
        }),
    ];
    if size.tamper {
        // The limit S-LOG-07 states: a relinked edit past the head a tool kept shows nothing to that tool.
        all.push(sometimes(
            "W-unseen a_tamper_past_every_kept_head_stays_unseen",
            |m, s| {
                s.logs.iter().any(|log| {
                    !each_tamper(m, log, |p, tamper, forged| {
                        !matches!(tamper, Tamper::EditAndRelink(_))
                            || (log.base + 1..p).all(|q| {
                                m.verify(&forged, log.base, s.erased, &[(q, m.head_at(log, q))]) != Verdict::Holds
                            })
                    })
                })
            },
        ));
        // Root rewrote the later hashes, so the tool says which kept head differs, not which entry changed.
        all.push(sometimes(
            "W-relink a_relinked_edit_is_named_only_by_its_kept_head",
            |m, s| {
                s.logs.iter().any(|log| {
                    !each_tamper(m, log, |p, tamper, forged| {
                        !matches!(tamper, Tamper::EditAndRelink(_))
                            || (p + 1..=log.confirmed).all(|q| {
                                m.verify(&forged, log.base, s.erased, &[(q, m.head_at(log, q))])
                                    != Verdict::HeadDiffersAt(q)
                            })
                    })
                })
            },
        ));
    }
    if size
        .actors
        .iter()
        .any(|spec| spec.work.iter().filter(|(_, op)| *op != Op::Nop).count() >= 3)
    {
        // S-READ-04: a later commit's feed merged into what waited.
        all.push(sometimes("W-merge feeds_waiting_behind_another_merged", |m, s| {
            (0..m.index()).any(|a| m.fold(a, &s.logs[a].entries).1.merged)
        }));
    }
    if size.unknowns > 0 {
        // S-READ-04: a late copy of an older feed reaches the index, and the newest row stays.
        all.push(sometimes("W-late an_older_copy_lands_behind_a_newer_row", |m, s| {
            m.served(s).stale_copy_met
        }));
        // S-READ-04: a row from the fresh feed in the commit that journals an unknown.
        all.push(sometimes("W-repair a_fresh_feed_repairs_an_unknown", |m, s| {
            m.served(s).rows.iter().any(|(rec, row)| {
                let entry = s.logs[m.owner(*rec)].entries.get(row.pos as usize - 1);
                entry.is_some_and(|e| matches!(e.body, Body::Outcome { known: false, .. }))
            })
        }));
    }
    if size.losses > 0 {
        // S-LOG-02: a position lost with a tail, holding another commit later.
        all.push(sometimes("W-refill a_lost_position_holds_another_commit", |_, s| {
            s.lost.is_some_and(|(a, at)| s.logs[a].confirmed > at)
        }));
    }
    if size
        .actors
        .iter()
        .any(|spec| spec.work.iter().any(|(_, op)| *op == Op::Delete))
    {
        // L2-019: a stale create racing a delete.
        all.push(sometimes(
            "W-tomb a_create_copy_is_on_the_wire_behind_a_delete",
            |m, s| {
                m.served(s)
                    .rows
                    .iter()
                    .filter(|(_, row)| row.value.is_none())
                    .any(|(rec, row)| {
                        s.wire.iter().any(|(_, feed)| {
                            feed.rows
                                .get(rec)
                                .is_some_and(|old| old.pos < row.pos && old.value.is_some())
                        })
                    })
            },
        ));
    }
    if size.actors.iter().any(|spec| spec.records.len() > 1) {
        // A record of a group is answered at a feed's position past its own row's, since it did not change.
        all.push(sometimes("W-group a_row_older_than_the_minimum_is_answered", |m, s| {
            let served = m.served(s);
            (0..m.index()).any(|a| {
                (1..=s.logs[a].confirmed).any(|min| {
                    m.answers_min(&served, a, min)
                        && m.size.actors[a]
                            .records
                            .iter()
                            .any(|rec| served.rows.get(rec).is_some_and(|row| row.pos < min))
                })
            })
        }));
    }
    if size.periods > 0 {
        all.push(sometimes("W-head the_anchor_names_a_head_only_actor", |m, s| {
            m.anchor(s, &m.served(s)).keys().any(|a| m.kind(*a) == Kind::HeadOnly)
        }));
    }
    if size.compactions > 0 {
        // The chain no longer covers what compaction removed, and the row stands.
        all.push(sometimes("W-compact a_row_stands_behind_a_compaction", |m, s| {
            m.served(s)
                .rows
                .iter()
                .any(|(rec, row)| row.pos <= s.logs[m.owner(*rec)].base)
        }));
    }
    if size.erases > 0 {
        all.push(sometimes("W-erase the_chain_verifies_after_an_erasure", |m, s| {
            s.erased && s.logs.iter().any(|log| m.links(log).iter().any(|link| link.personal))
        }));
    }
    if size.deploys > 0 {
        // S-LOG-03: a row not yet converted, read as its converters map it.
        all.push(sometimes("W-map a_row_in_its_old_shape_is_read_as_mapped", |m, s| {
            m.served(s)
                .rows
                .values()
                .any(|row| row.shape < s.served && row.value.is_some())
        }));
    }
    if size.fill_fails > 0 {
        // S-LOG-03: a rebuild failed and published nothing, and the view before it still serves.
        all.push(sometimes(
            "W-fillfail a_failed_fill_leaves_the_old_view_serving",
            |m, s| s.fill_fails > 0 && s.fill.as_ref().is_some_and(|fill| !fill.filled) && !m.served(s).rows.is_empty(),
        ));
    }
    all
}

pub fn all(size: &Size) -> Vec<Property<IndexModel>> {
    let mut properties = vec![
        Property::always(
            "R-1 each_row_is_its_log_at_its_position",
            each_row_is_its_log_at_its_position,
        ),
        Property::always("R-2 positions_only_move_forward", positions_only_move_forward),
        Property::always(
            "R-3 a_min_position_read_is_at_or_after_it",
            a_min_position_read_is_at_or_after_it,
        ),
        Property::always(
            "R-4 at_rest_the_index_matches_every_log",
            at_rest_the_index_matches_every_log,
        ),
        Property::always(
            "R-5 a_list_holds_what_single_reads_return",
            a_list_holds_what_single_reads_return,
        ),
        Property::always("R-6 a_filled_index_misses_no_row", a_filled_index_misses_no_row),
        Property::always(
            "F-1 feeds_come_only_from_changes_and_unknowns",
            feeds_come_only_from_changes_and_unknowns,
        ),
        Property::always(
            "F-2 a_head_feed_follows_the_actors_own_commit",
            a_head_feed_follows_the_actors_own_commit,
        ),
        Property::always(
            "T-3 the_anchor_names_each_actors_true_head",
            the_anchor_names_each_actors_true_head,
        ),
        Property::always(
            "X-1 at_rest_a_list_naming_any_receipt_is_answered",
            at_rest_a_list_naming_any_receipt_is_answered,
        ),
    ];
    if size.tamper {
        properties.extend([
            Property::always(
                "T-0 an_honest_log_verifies",
                an_honest_log_verifies as fn(&IndexModel, &State) -> bool,
            ),
            Property::always(
                "T-1 a_tamper_shows_against_a_head_kept_at_or_after_it",
                a_tamper_shows_against_a_head_kept_at_or_after_it,
            ),
            Property::always("T-2 an_in_place_edit_is_named", an_in_place_edit_is_named),
        ]);
    }
    properties.extend(witnesses(size));
    properties
}
