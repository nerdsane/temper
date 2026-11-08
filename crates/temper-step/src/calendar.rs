//! A time's parts in UTC, on the Gregorian calendar carried back: what the library's `utc_` operators read, in the
//! kernel's own code and opaque to the checker like format (S-IR-02).
//!
//! A time first moves on by whole 400-year eras, which change no month, day or weekday, to a count from a 1 March
//! that starts an era. So every count below is above zero and division needs no rounding of its own, and a year from
//! March ends on any leap day it has.

use temper_ir::kinds::expr::CalendarPart;
use temper_ir::values::Int;

use crate::value_side::StepError;

/// The eras a time moves on by, the days from the 1 March that starts an era to the epoch (1 March 1600 to 1 January
/// 1970), and the year that era starts in.
const ANCHOR: [i64; 3] = [0x2000, 0x20FA8, 0x640];
/// For each month of a year from March: the day of that year it starts on, its number, and how many calendar years
/// after the year's start it falls.
const MONTHS: [[i64; 3]; 12] = [
    [0x0, 0x3, 0x0],
    [0x1F, 0x4, 0x0],
    [0x3D, 0x5, 0x0],
    [0x5C, 0x6, 0x0],
    [0x7A, 0x7, 0x0],
    [0x99, 0x8, 0x0],
    [0xB8, 0x9, 0x0],
    [0xD6, 0xA, 0x0],
    [0xF5, 0xB, 0x0],
    [0x113, 0xC, 0x0],
    [0x132, 0x1, 0x1],
    [0x151, 0x2, 0x1],
];
/// The weekday of each day of a week counted from an era's first day, a Wednesday, with Monday as 1.
const WEEKDAYS: [i64; 7] = [0x3, 0x4, 0x5, 0x6, 0x7, 0x1, 0x2];

/// This part of this moment, which a moment too far off to count in milliseconds from its anchor doesn't have.
pub(crate) fn part_of(part: CalendarPart, moment: &Int) -> Result<i64, StepError> {
    counted_part(part, moment).ok_or(StepError::TimeOffTheCalendar)
}

fn counted_part(part: CalendarPart, moment: &Int) -> Option<i64> {
    let [eras_back, days_into_an_era, first_year] = ANCHOR;
    let days_back = eras_back.wrapping_mul(146_097).wrapping_add(days_into_an_era);
    let millis = moment.magnitude().iter().try_fold(0_i64, |so_far, byte| {
        so_far.checked_mul(256)?.checked_add(i64::from(*byte))
    })?;
    let millis = if moment.is_negative() {
        millis.wrapping_neg()
    } else {
        millis
    };
    let anchored = millis.checked_add(days_back.checked_mul(86_400_000)?)?;
    if anchored.is_negative() {
        return None;
    }
    let seconds = anchored.checked_div(1000)?;
    let minutes = seconds.checked_div(60)?;
    let hours = minutes.checked_div(60)?;
    let days = hours.checked_div(24)?;
    Some(match part {
        CalendarPart::Hour => hours.checked_rem(24)?,
        CalendarPart::Minute => minutes.checked_rem(60)?,
        CalendarPart::Second => seconds.checked_rem(60)?,
        CalendarPart::Weekday => *WEEKDAYS.get(usize::try_from(days.checked_rem(7)?).ok()?)?,
        CalendarPart::Year | CalendarPart::Month | CalendarPart::Day => {
            let era = days.checked_div(146_097)?;
            let day_of_era = days.checked_rem(146_097)?;
            let year_of_era = day_of_era
                .wrapping_sub(day_of_era.checked_div(1460)?)
                .wrapping_add(day_of_era.checked_div(36_524)?)
                .wrapping_sub(day_of_era.checked_div(146_096)?)
                .checked_div(365)?;
            let days_before_it = year_of_era
                .wrapping_mul(365)
                .wrapping_add(year_of_era.checked_div(4)?)
                .wrapping_sub(year_of_era.checked_div(100)?);
            let day_of_year = day_of_era.wrapping_sub(days_before_it);
            let [starts, month, next_year] = *MONTHS
                .iter()
                .rev()
                .find(|month| month.first().is_some_and(|starts| *starts <= day_of_year))?;
            match part {
                CalendarPart::Month => month,
                CalendarPart::Day => day_of_year.wrapping_sub(starts).wrapping_add(1),
                CalendarPart::Year
                | CalendarPart::Hour
                | CalendarPart::Minute
                | CalendarPart::Second
                | CalendarPart::Weekday => era
                    .wrapping_sub(eras_back)
                    .wrapping_mul(400)
                    .wrapping_add(first_year)
                    .wrapping_add(year_of_era)
                    .wrapping_add(next_year),
            }
        }
    })
}
