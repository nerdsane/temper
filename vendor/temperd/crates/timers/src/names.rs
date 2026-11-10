//! Entry keys, minutes, the covering test and the backoff. Pure functions with no clock.
//!
//! `wake/2026-11-28/09/00/account-42/7-31` asks for `account-42` to be loaded at 09:00 UTC on
//! 28 November. `7-31` is the epoch and a sequence number, which make the key unique. The date,
//! hour and minute have fixed widths, so key order is time order within `wake/`.
use temperd_ownership::{bucket_segment, is_shortened};

/// What every entry key starts with, and what a scan lists.
pub const PREFIX: &str = "wake/";
/// The elected scanner's record. It sorts after every entry and does not parse as one.
pub const SCANNER_KEY: &str = "wake/scanner.json";
/// The last millisecond of the year 9999. A later deadline would break key order, so the library
/// refuses it.
pub const MAX_DEADLINE_MS: u64 = 253_402_300_799_999;

const MINUTE_MS: u64 = 60_000;
const DAY_MS: u64 = 1_440 * MINUTE_MS;
const BACKOFF_BASE_MS: u64 = 2_000;
const BACKOFF_CAP_MS: u64 = 120_000;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct EntryName {
    pub minute_ms: u64,
    pub actor: String,
    pub epoch: u64,
    pub sequence: u64,
}

/// The start of the minute holding this time.
#[must_use]
pub const fn minute_of(ms: u64) -> u64 {
    ms - ms % MINUTE_MS
}

/// Whether an entry for this minute wakes the actor by this deadline.
#[must_use]
pub const fn covers(entry_minute_ms: u64, earliest_ms: u64) -> bool {
    entry_minute_ms <= minute_of(earliest_ms)
}

/// The wait after this many failed firings: 2 s doubling to 2 min.
#[must_use]
pub fn backoff_ms(attempt: u64) -> u64 {
    u32::try_from(attempt)
        .ok()
        .and_then(|a| 2_u64.checked_pow(a))
        .and_then(|factor| BACKOFF_BASE_MS.checked_mul(factor))
        .map_or(BACKOFF_CAP_MS, |wait| wait.min(BACKOFF_CAP_MS))
}

/// `wake/<day>/<hour>/<minute>/<actor>/<epoch>-<sequence>`, in UTC.
#[must_use]
pub fn entry_key(name: &EntryName) -> String {
    let day = name.minute_ms / DAY_MS;
    let (year, month, date) = civil_from_days(day);
    let minutes = (name.minute_ms % DAY_MS) / MINUTE_MS;
    format!(
        "{PREFIX}{year:04}-{month:02}-{date:02}/{:02}/{:02}/{}/{}-{}",
        minutes / 60,
        minutes % 60,
        bucket_segment(&name.actor),
        name.epoch,
        name.sequence,
    )
}

/// The inverse of [`entry_key`]. Anything else is `None`, such as the scanner's record, so one
/// entry has one key. So is an entry whose actor's segment is shortened, which names its actor only
/// by a digest: [`parse_entry_key_of`] reads it for an actor already known, and the entry's body says
/// the name ([`entry_body`]).
#[must_use]
pub fn parse_entry_key(key: &str) -> Option<EntryName> {
    let (minute_ms, segment, epoch, sequence) = entry_parts(key)?;
    Some(EntryName {
        minute_ms,
        actor: decode_segment(segment)?,
        epoch,
        sequence,
    })
}

/// [`parse_entry_key`] for an entry of this actor, whatever its segment: `None` if it is another's.
#[must_use]
pub fn parse_entry_key_of(key: &str, actor: &str) -> Option<EntryName> {
    let (minute_ms, segment, epoch, sequence) = entry_parts(key)?;
    (segment == bucket_segment(actor)).then(|| EntryName {
        minute_ms,
        actor: actor.to_owned(),
        epoch,
        sequence,
    })
}

/// The minute of an entry, whoever's it is.
#[must_use]
pub fn entry_minute(key: &str) -> Option<u64> {
    entry_parts(key).map(|(minute_ms, ..)| minute_ms)
}

/// The minute of an entry whose actor's segment is shortened, which the scan reads the name of from
/// its body. `None` for any other key.
#[must_use]
pub fn shortened_entry_minute(key: &str) -> Option<u64> {
    let (minute_ms, segment, _, _) = entry_parts(key)?;
    is_shortened(segment).then_some(minute_ms)
}

/// What an entry's object holds: nothing, as it always has, unless its actor's segment is shortened,
/// when it is the actor's name, which its key can't give back.
#[must_use]
pub fn entry_body(actor: &str) -> Vec<u8> {
    if is_shortened(&bucket_segment(actor)) {
        actor.as_bytes().to_vec()
    } else {
        vec![]
    }
}

/// An entry key's minute, actor segment, epoch and sequence, in exactly the form [`entry_key`] writes.
fn entry_parts(key: &str) -> Option<(u64, &str, u64, u64)> {
    let mut parts = key.strip_prefix(PREFIX)?.split('/');
    let (day, hour, minute, actor, id) = (
        parts.next()?,
        parts.next()?,
        parts.next()?,
        parts.next()?,
        parts.next()?,
    );
    if parts.next().is_some() {
        return None;
    }
    let mut date = day.split('-');
    let (year, month, date_of_month) = (date.next()?, date.next()?, date.next()?);
    if date.next().is_some() {
        return None;
    }
    let year = fixed(year, 4)?;
    let month = fixed(month, 2)?;
    let date_of_month = fixed(date_of_month, 2)?;
    let hour = fixed(hour, 2)?;
    let minute = fixed(minute, 2)?;
    if !(1..=12).contains(&month) || date_of_month == 0 || date_of_month > month_days(year, month) {
        return None;
    }
    if hour >= 24 || minute >= 60 {
        return None;
    }
    let days = days_from_civil(year, month, date_of_month)?;
    let (epoch, sequence) = id.split_once('-')?;
    Some((
        days * DAY_MS + (hour * 60 + minute) * MINUTE_MS,
        actor,
        number(epoch)?,
        number(sequence)?,
    ))
}

fn fixed(text: &str, width: usize) -> Option<u64> {
    (text.len() == width && text.bytes().all(|b| b.is_ascii_digit()))
        .then(|| text.parse().ok())
        .flatten()
}

fn number(text: &str) -> Option<u64> {
    // Exactly the form entry_key writes, so one entry has one key.
    (text == "0" || (!text.starts_with('0') && text.bytes().all(|b| b.is_ascii_digit())))
        .then(|| text.parse().ok())
        .flatten()
}

/// The actor a key's segment encodes, or `None` if `bucket_segment` would not write this segment.
fn decode_segment(segment: &str) -> Option<String> {
    let bytes = segment.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while let Some(&b) = bytes.get(i) {
        if b == b'%' {
            let hex = segment.get(i + 1..i + 3)?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(b);
            i += 1;
        }
    }
    let actor = String::from_utf8(out).ok()?;
    (bucket_segment(&actor) == segment).then_some(actor)
}

const fn is_leap(year: u64) -> bool {
    year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400))
}

const fn month_days(year: u64, month: u64) -> u64 {
    match month {
        2 if is_leap(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Days since 1970-01-01 for a civil date, or `None` before 1970.
const fn days_from_civil(year: u64, month: u64, date: u64) -> Option<u64> {
    // Years run from March, so the leap day comes last in its year.
    let y = if month <= 2 {
        year.wrapping_sub(1)
    } else {
        year
    };
    let m = if month > 2 { month - 3 } else { month + 9 };
    let era = y / 400;
    let year_of_era = y - era * 400;
    let day_of_year = (153 * m + 2) / 5 + date - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    (era * 146_097 + day_of_era).checked_sub(719_468)
}

/// The civil date for a count of days since 1970-01-01.
const fn civil_from_days(days: u64) -> (u64, u64, u64) {
    let z = days + 719_468;
    let era = z / 146_097;
    let day_of_era = z - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let m = (5 * day_of_year + 2) / 153;
    let date = day_of_year - (153 * m + 2) / 5 + 1;
    let month = if m < 10 { m + 3 } else { m - 9 };
    let year = year_of_era + era * 400 + if month <= 2 { 1 } else { 0 };
    (year, month, date)
}
