//! Entry keys, minutes, the covering test and the backoff.
use temperd_timers::names::{
    EntryName, MAX_DEADLINE_MS, SCANNER_KEY, backoff_ms, covers, entry_key, minute_of,
    parse_entry_key,
};

const MINUTE: u64 = 60_000;
const DAY: u64 = 1_440 * MINUTE;
/// 2026-11-28 00:00 UTC.
const NOV_28: u64 = 1_795_824_000_000;

fn at(minute_ms: u64) -> EntryName {
    EntryName {
        minute_ms,
        actor: "account-42".into(),
        epoch: 7,
        sequence: 31,
    }
}

#[test]
fn the_key_in_the_plan() {
    let name = at(NOV_28 + 9 * 60 * MINUTE);
    assert_eq!(entry_key(&name), "wake/2026-11-28/09/00/account-42/7-31");
    assert_eq!(parse_entry_key(&entry_key(&name)), Some(name));
}

#[test]
fn month_and_year_ends_roll_over() {
    // (days since the epoch, the date it must print).
    let cases = [
        (0, "1970-01-01"),
        (30, "1970-01-31"),
        (31, "1970-02-01"),
        (58, "1970-02-28"),
        (59, "1970-03-01"),
        (364, "1970-12-31"),
        (365, "1971-01-01"),
        (789, "1972-02-29"),
        (790, "1972-03-01"),
        (10_956, "1999-12-31"),
        (10_957, "2000-01-01"),
        (11_016, "2000-02-29"),
        (11_017, "2000-03-01"),
        (47_540, "2100-02-28"),
        (47_541, "2100-03-01"),
        (20_819, "2027-01-01"),
        (20_818, "2026-12-31"),
    ];
    for (days, date) in cases {
        let name = at(days * DAY);
        let key = entry_key(&name);
        assert_eq!(key, format!("wake/{date}/00/00/account-42/7-31"), "{days}");
        assert_eq!(parse_entry_key(&key), Some(name));
    }
    let last = at(minute_of(MAX_DEADLINE_MS));
    assert_eq!(entry_key(&last), "wake/9999-12-31/23/59/account-42/7-31");
    assert_eq!(parse_entry_key(&entry_key(&last)), Some(last));
}

#[test]
fn every_day_round_trips_and_key_order_is_time_order() {
    let mut previous: Option<String> = None;
    let mut day = 0;
    // Each day for 500 years from 1970, then a step through the rest up to 9999.
    while day * DAY <= MAX_DEADLINE_MS {
        for minute in [0, 1, 59, 60, 1_439] {
            let name = at(day * DAY + minute * MINUTE);
            let key = entry_key(&name);
            assert_eq!(parse_entry_key(&key).as_ref(), Some(&name), "{key}");
            if let Some(p) = &previous {
                assert!(p < &key, "{p} before {key}");
            }
            previous = Some(key);
        }
        day += if day < 182_500 { 1 } else { 97 };
    }
}

#[test]
fn a_minute_rounds_down() {
    assert_eq!(minute_of(0), 0);
    assert_eq!(minute_of(MINUTE - 1), 0);
    assert_eq!(minute_of(MINUTE), MINUTE);
    assert_eq!(minute_of(NOV_28 + 1), NOV_28);
}

#[test]
fn an_entry_covers_deadlines_at_or_after_its_minute() {
    assert!(covers(MINUTE, MINUTE));
    assert!(covers(MINUTE, MINUTE + 59_999));
    assert!(covers(MINUTE, 5 * MINUTE));
    assert!(!covers(2 * MINUTE, 2 * MINUTE - 1));
}

#[test]
fn the_backoff_doubles_from_two_seconds_up_to_two_minutes() {
    let waits: Vec<u64> = (0..9).map(backoff_ms).collect();
    assert_eq!(
        waits,
        [
            2_000, 4_000, 8_000, 16_000, 32_000, 64_000, 120_000, 120_000, 120_000
        ]
    );
    assert_eq!(backoff_ms(63), 120_000);
    assert_eq!(backoff_ms(64), 120_000);
    assert_eq!(backoff_ms(u64::MAX), 120_000);
}

#[test]
fn an_actor_name_with_a_slash_stays_one_segment() {
    for actor in [
        "a/b",
        "/",
        "account 42",
        "100%",
        "é",
        "a-b_c",
        "wake/2026",
        "%2F",
    ] {
        let name = EntryName {
            minute_ms: NOV_28,
            actor: actor.into(),
            epoch: 1,
            sequence: 1,
        };
        let key = entry_key(&name);
        let segments: Vec<&str> = key.split('/').collect();
        assert_eq!(segments.len(), 6, "{key}");
        assert_eq!(parse_entry_key(&key), Some(name), "{key}");
    }
    assert_eq!(
        entry_key(&EntryName {
            minute_ms: NOV_28,
            actor: "a/b".into(),
            epoch: 1,
            sequence: 2,
        }),
        "wake/2026-11-28/00/00/a%2Fb/1-2"
    );
}

#[test]
fn only_what_entry_key_writes_parses() {
    assert_eq!(parse_entry_key(SCANNER_KEY), None);
    for key in [
        "",
        "wake/",
        "other/2026-11-28/09/00/a/1-1",
        "wake/2026-11-28/09/00/a",
        "wake/2026-11-28/09/00/a/1",
        "wake/2026-11-28/09/00/a/1-1/extra",
        // Widths must be fixed, or key order would not be time order.
        "wake/2026-1-28/09/00/a/1-1",
        "wake/2026-11-28/9/00/a/1-1",
        "wake/2026-11-28/09/0/a/1-1",
        "wake/26-11-28/09/00/a/1-1",
        // No such dates or times.
        "wake/2026-13-01/09/00/a/1-1",
        "wake/2026-00-01/09/00/a/1-1",
        "wake/2026-02-29/09/00/a/1-1",
        "wake/2026-04-31/09/00/a/1-1",
        "wake/2026-11-00/09/00/a/1-1",
        "wake/2026-11-28/24/00/a/1-1",
        "wake/2026-11-28/09/60/a/1-1",
        "wake/1969-12-31/23/59/a/1-1",
        // One entry has one key.
        "wake/2026-11-28/09/00/a/01-1",
        "wake/2026-11-28/09/00/a/1-01",
        "wake/2026-11-28/09/00/a/-1",
        "wake/2026-11-28/09/00/a/1-",
        "wake/2026-11-28/09/00/%61/1-1",
        "wake/2026-11-28/09/00/a%2f/1-1",
        "wake/2026-11-28/09/00/a%/1-1",
        "wake/2026-11-28/09/00/a b/1-1",
        "wake/2026-11-28/09/00/%FF/1-1",
    ] {
        assert_eq!(parse_entry_key(key), None, "{key}");
    }
}
