//! What a node says on stderr, each line with when it said it (v2's own patch, decision 188): the UTC time and the
//! seconds since this process's node started, so a line of a node's log can be placed beside another, and beside a
//! request that waited on it, without whatever keeps the log adding a time of its own.
use std::fmt;
use std::io::{self, Write};
use std::sync::OnceLock;
use temperd_ownership::Now;

/// The monotonic time this process's node started, which each line counts its seconds from.
static STARTED_MONO_MS: OnceLock<u64> = OnceLock::new();

/// Marks now as the node's start, if nothing has yet. The first line said marks it otherwise.
pub fn node_starts() {
    let _ = STARTED_MONO_MS.get_or_init(|| Now::sample().mono_ms);
}

/// Says this on stderr as one line: `node: <UTC time> +<seconds since the node started>s <words>`.
pub fn line(words: fmt::Arguments<'_>) {
    let now = Now::sample();
    let since = now
        .mono_ms
        .saturating_sub(*STARTED_MONO_MS.get_or_init(|| now.mono_ms));
    // A line that cannot be written is lost, never a panic: the core thread and the restore lane say these.
    let _ = writeln!(
        io::stderr().lock(),
        "node: {} +{}.{:03}s {words}",
        utc(now.wall_ms),
        since / 1_000,
        since % 1_000
    );
}

/// A wall-clock time in milliseconds as UTC, such as `2026-11-28T15:04:05.123Z`.
fn utc(wall_ms: u64) -> String {
    let seconds = wall_ms / 1_000;
    let (year, month, date) = civil_from_days(seconds / 86_400);
    let of_day = seconds % 86_400;
    format!(
        "{year:04}-{month:02}-{date:02}T{:02}:{:02}:{:02}.{:03}Z",
        of_day / 3_600,
        of_day / 60 % 60,
        of_day % 60,
        wall_ms % 1_000
    )
}

/// The civil date for a count of days since 1970-01-01, as `temperd_timers::names` reckons it for an entry's key.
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
