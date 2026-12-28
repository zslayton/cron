//! Finding the fire times of a schedule.
//!
//! The search has two layers:
//!
//! 1. [`ScheduleFields::first_match`] works on local calendar dates and
//!    times only. It finds the first local date and time that matches every
//!    field, searching forward or backward from a starting point. It knows
//!    nothing about time zones.
//! 2. [`Schedule::search`] turns those local times into
//!    instants in a time zone. A local time can map to no instant (it falls
//!    in a gap when clocks go forward), to one instant, or to two (it falls
//!    in a repeated period when clocks go back). This layer decides which
//!    instant comes next in time.
//!
//! Both layers are written once and take a [`Direction`], so searching
//! backward uses exactly the same logic as searching forward.

use std::collections::btree_set;
use std::iter::Rev;

use chrono::offset::{LocalResult, TimeZone};
use chrono::{DateTime, Datelike, NaiveDateTime, Timelike};

use crate::ordinal::{Ordinal, OrdinalSet};
use crate::schedule::{Schedule, ScheduleFields};
use crate::time_unit::{
    DaysOfMonth, Hours, Minutes, Months, Seconds, TimeUnitField, TimeUnitSpec, Years,
};

/// Which way a search moves through time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Direction {
    /// Towards later times.
    Forward,
    /// Towards earlier times.
    Backward,
}

impl Direction {
    /// Whether `candidate` lies strictly beyond `start` in this direction:
    /// later than it when searching forward, earlier when searching backward.
    fn is_beyond<T: Ord>(self, candidate: &T, start: &T) -> bool {
        match self {
            Direction::Forward => candidate > start,
            Direction::Backward => candidate < start,
        }
    }

    /// Of two values, the one reached first when moving in this direction:
    /// the earlier one forward, the later one backward.
    fn nearer<T: Ord>(self, a: T, b: T) -> T {
        match self {
            Direction::Forward => a.min(b),
            Direction::Backward => a.max(b),
        }
    }

    /// Orders two values as `(nearer, farther)` for this direction.
    /// `earlier` must not be later than `later`.
    fn order<T>(self, earlier: T, later: T) -> (T, T) {
        match self {
            Direction::Forward => (earlier, later),
            Direction::Backward => (later, earlier),
        }
    }

    /// The ordinals of `set` within `lo..=hi`, visited in this direction.
    /// An empty window (`lo > hi`) visits nothing.
    fn walk(self, set: &OrdinalSet, lo: Ordinal, hi: Ordinal) -> Walk<'_> {
        if lo > hi {
            return Walk::Empty;
        }
        let range = set.range(lo..=hi);
        match self {
            Direction::Forward => Walk::Forward(range),
            Direction::Backward => Walk::Backward(range.rev()),
        }
    }

    /// The window of values one field may take, as an inclusive `(lo, hi)`
    /// pair, given the field's full range `min..=max`.
    ///
    /// While every larger field still equals the starting point's (`at_start`),
    /// the field may not move past the starting point's value against the
    /// direction of the search: forward it starts at `start`, backward it
    /// stops there. Once a larger field has moved on, the whole range is open.
    fn window(
        self,
        at_start: bool,
        start: Ordinal,
        min: Ordinal,
        max: Ordinal,
    ) -> (Ordinal, Ordinal) {
        match (self, at_start) {
            (_, false) => (min, max),
            (Direction::Forward, true) => (start, max),
            (Direction::Backward, true) => (min, start),
        }
    }
}

/// An iterator over the ordinals of a set within a window, in one direction.
enum Walk<'a> {
    Empty,
    Forward(btree_set::Range<'a, Ordinal>),
    Backward(Rev<btree_set::Range<'a, Ordinal>>),
}

impl Iterator for Walk<'_> {
    type Item = Ordinal;

    fn next(&mut self) -> Option<Ordinal> {
        match self {
            Walk::Empty => None,
            Walk::Forward(range) => range.next().copied(),
            Walk::Backward(range) => range.next().copied(),
        }
    }
}

/// Whether a search may return its starting point itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Bound {
    /// The starting point is returned if it matches.
    Inclusive,
    /// Only times strictly beyond the starting point are returned.
    Exclusive,
}

/// A local calendar date and time of day, to the second, without a time
/// zone. Fields are in their usual ranges (months 1 to 12, days 1 to 31,
/// hours 0 to 23 and so on), and the date exists in the Gregorian calendar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct LocalDateTime {
    pub(crate) year: i32,
    pub(crate) month: Ordinal,
    pub(crate) day: Ordinal,
    pub(crate) hour: Ordinal,
    pub(crate) minute: Ordinal,
    pub(crate) second: Ordinal,
}

impl ScheduleFields {
    /// The first local date and time that matches every field, searching in
    /// `direction` from `start`. With [`Bound::Inclusive`], `start` itself is
    /// returned if it matches. Returns `None` if nothing matches between
    /// `start` and the end of the supported years (1970 to 2100) in that
    /// direction.
    ///
    /// The search is an odometer: it walks the years, and within each year
    /// the months, and so on down to seconds, always in `direction`, and the
    /// first complete combination it reaches is the answer. Combining fields
    /// in that order visits local times in chronological order, so the first
    /// match found is the nearest one.
    pub(crate) fn first_match(
        &self,
        start: LocalDateTime,
        direction: Direction,
        bound: Bound,
    ) -> Option<LocalDateTime> {
        let (start, bound) = clamp_to_supported_years(start, direction, bound)?;
        // Most schedules allow every day of the week; skip the weekday
        // calculation for them.
        let all_days_of_week = self.days_of_week.is_all();

        let years = direction.window(
            true,
            start.year as Ordinal,
            Years::inclusive_min(),
            Years::inclusive_max(),
        );
        for year in direction.walk(self.years.ordinals(), years.0, years.1) {
            let year_at_start = year == start.year as Ordinal;

            let months = direction.window(
                year_at_start,
                start.month,
                Months::inclusive_min(),
                Months::inclusive_max(),
            );
            for month in direction.walk(self.months.ordinals(), months.0, months.1) {
                let month_at_start = year_at_start && month == start.month;

                // The window is cut to the length of this month, so day 31
                // is never tried in a 30-day month.
                let days = direction.window(
                    month_at_start,
                    start.day,
                    DaysOfMonth::inclusive_min(),
                    days_in_month(month, year),
                );
                for day in direction.walk(self.days_of_month.ordinals(), days.0, days.1) {
                    if !all_days_of_week
                        && !self
                            .days_of_week
                            .includes(weekday_from_sunday(year, month, day))
                    {
                        continue;
                    }
                    let day_at_start = month_at_start && day == start.day;

                    let hours = direction.window(
                        day_at_start,
                        start.hour,
                        Hours::inclusive_min(),
                        Hours::inclusive_max(),
                    );
                    for hour in direction.walk(self.hours.ordinals(), hours.0, hours.1) {
                        let hour_at_start = day_at_start && hour == start.hour;

                        let minutes = direction.window(
                            hour_at_start,
                            start.minute,
                            Minutes::inclusive_min(),
                            Minutes::inclusive_max(),
                        );
                        for minute in direction.walk(self.minutes.ordinals(), minutes.0, minutes.1)
                        {
                            let minute_at_start = hour_at_start && minute == start.minute;

                            let (lo, hi) = direction.window(
                                minute_at_start,
                                start.second,
                                Seconds::inclusive_min(),
                                Seconds::inclusive_max(),
                            );
                            // An exclusive search skips the starting second
                            // itself. If that empties the window (for example
                            // second 59 going forward), the loops above move
                            // on to the next minute, just as an odometer
                            // carries.
                            let (lo, hi) = match (minute_at_start, bound, direction) {
                                (true, Bound::Exclusive, Direction::Forward) => (lo + 1, hi),
                                (true, Bound::Exclusive, Direction::Backward) => {
                                    match hi.checked_sub(1) {
                                        Some(hi) => (lo, hi),
                                        None => continue,
                                    }
                                }
                                _ => (lo, hi),
                            };
                            if let Some(second) =
                                direction.walk(self.seconds.ordinals(), lo, hi).next()
                            {
                                return Some(LocalDateTime {
                                    year: year as i32,
                                    month,
                                    day,
                                    hour,
                                    minute,
                                    second,
                                });
                            }
                        }
                    }
                }
            }
        }
        None
    }
}

/// Moves a starting point that lies outside the supported years to the
/// nearest supported time, or returns `None` if the search would only move
/// further away from them.
///
/// For example, a forward search from 1950 starts at the beginning of 1970
/// instead, inclusively, since 1970-01-01T00:00:00 is itself beyond the
/// original start.
fn clamp_to_supported_years(
    start: LocalDateTime,
    direction: Direction,
    bound: Bound,
) -> Option<(LocalDateTime, Bound)> {
    let first_year = Years::inclusive_min() as i32;
    let last_year = Years::inclusive_max() as i32;
    let first = LocalDateTime {
        year: first_year,
        month: 1,
        day: 1,
        hour: 0,
        minute: 0,
        second: 0,
    };
    let last = LocalDateTime {
        year: last_year,
        month: 12,
        day: 31,
        hour: 23,
        minute: 59,
        second: 59,
    };
    match direction {
        _ if (first_year..=last_year).contains(&start.year) => Some((start, bound)),
        Direction::Forward if start.year < first_year => Some((first, Bound::Inclusive)),
        Direction::Backward if start.year > last_year => Some((last, Bound::Inclusive)),
        _ => None,
    }
}

impl Schedule {
    /// The nearest fire time strictly beyond `start` in `direction`: the
    /// first one after it when searching forward, the last one before it
    /// when searching backward. Returns `None` if there is none within the
    /// supported years.
    ///
    /// Candidates come from [`ScheduleFields::first_match`] in local time and
    /// are converted to instants in the time zone of `start`:
    ///
    /// * A local time in a gap (clocks went forward over it) has no instant
    ///   and is skipped.
    /// * A local time in a repeated period (clocks went back over it) has
    ///   two instants, one in each pass. Local order and chronological order
    ///   then disagree: going forward, the second pass through 02:00 comes
    ///   after the first pass through 02:50. So when a candidate's nearer
    ///   instant is not beyond `start` but its farther one is, the farther
    ///   instant is kept aside, and the search continues until a candidate
    ///   is certainly beyond `start`. The nearer of the two is the answer.
    /// * When `start` itself is in the first pass of a repeated period (the
    ///   nearer pass for this direction), the second pass of earlier local
    ///   times can still be beyond it. The search therefore begins that much
    ///   earlier in local time (later, going backward): the length of the
    ///   repeated period.
    pub(crate) fn search<Z: TimeZone>(
        &self,
        start: &DateTime<Z>,
        direction: Direction,
    ) -> Option<DateTime<Z>> {
        let time_zone = start.timezone();
        let mut cursor = start.naive_local();
        if let LocalResult::Ambiguous(earlier, later) = time_zone.from_local_datetime(&cursor) {
            let overlap = later.clone() - earlier.clone();
            let (nearer, _) = direction.order(earlier, later);
            if *start == nearer {
                cursor = match direction {
                    Direction::Forward => cursor - overlap,
                    Direction::Backward => cursor + overlap,
                };
            }
        }

        // `cursor` keeps any fraction of a second that `start` has, and
        // `to_local` drops it. The local time at the cursor therefore never
        // has an instant beyond `start` going forward: its instants are
        // `start` (in the other pass, if the cursor was moved above) or
        // earlier, by the fraction or by being in the earlier pass. So the
        // search can exclude it. Going backward, one of its instants is
        // beyond `start` exactly when `start` has a fraction: 12:00:00 comes
        // before 12:00:00.5.
        let has_fraction = start.timestamp_subsec_nanos() > 0;
        let mut bound = match direction {
            Direction::Backward if has_fraction => Bound::Inclusive,
            _ => Bound::Exclusive,
        };
        let mut cursor = to_local(&cursor);
        // The farther instant of a repeated local time, while it is the best
        // answer found so far but a nearer one may still turn up.
        let mut set_aside: Option<DateTime<Z>> = None;
        let nearest = |set_aside: Option<DateTime<Z>>, candidate: DateTime<Z>| match set_aside {
            Some(kept) => direction.nearer(kept, candidate),
            None => candidate,
        };

        while let Some(local) = self.fields.first_match(cursor, direction, bound) {
            match time_zone.with_ymd_and_hms(
                local.year,
                local.month,
                local.day,
                local.hour,
                local.minute,
                local.second,
            ) {
                LocalResult::None => {}
                LocalResult::Single(instant) => {
                    if direction.is_beyond(&instant, start) {
                        return Some(nearest(set_aside, instant));
                    }
                }
                LocalResult::Ambiguous(earlier, later) => {
                    let (nearer, farther) = direction.order(earlier, later);
                    if direction.is_beyond(&nearer, start) {
                        return Some(nearest(set_aside, nearer));
                    }
                    if direction.is_beyond(&farther, start) {
                        set_aside = Some(nearest(set_aside, farther));
                    }
                }
            }
            cursor = local;
            bound = Bound::Exclusive;
        }
        set_aside
    }
}

/// The local date and time of `naive`, dropping any fraction of a second.
fn to_local(naive: &NaiveDateTime) -> LocalDateTime {
    LocalDateTime {
        year: naive.year(),
        month: naive.month(),
        day: naive.day(),
        hour: naive.hour(),
        minute: naive.minute(),
        second: naive.second(),
    }
}

fn is_leap_year(year: Ordinal) -> bool {
    year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400))
}

/// The number of days in `month` (1 to 12) of `year`.
fn days_in_month(month: Ordinal, year: Ordinal) -> Ordinal {
    match month {
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => 31,
    }
}

/// The day of the week of a Gregorian date, numbered as in the day-of-week
/// field: Sunday is 1 and Saturday is 7.
fn weekday_from_sunday(year: Ordinal, month: Ordinal, day: Ordinal) -> Ordinal {
    // Sakamoto's method: count days from a fixed Sunday, treating January
    // and February as the last months of the previous year so that the leap
    // day falls at the end.
    const MONTH_OFFSETS: [Ordinal; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let y = if month < 3 { year - 1 } else { year };
    let sunday_based =
        (y + y / 4 - y / 100 + y / 400 + MONTH_OFFSETS[month as usize - 1] + day) % 7;
    sunday_based + 1
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;
    use std::str::FromStr;

    fn local(s: &str) -> LocalDateTime {
        to_local(&NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S").unwrap())
    }

    fn first(
        expression: &str,
        start: &str,
        direction: Direction,
        bound: Bound,
    ) -> Option<LocalDateTime> {
        let schedule = Schedule::from_str(expression).unwrap();
        schedule.fields.first_match(local(start), direction, bound)
    }

    #[test]
    fn weekday_matches_chrono_for_every_supported_day() {
        let mut date = NaiveDate::from_ymd_opt(1969, 1, 1).unwrap();
        let end = NaiveDate::from_ymd_opt(2101, 12, 31).unwrap();
        while date <= end {
            assert_eq!(
                weekday_from_sunday(date.year() as Ordinal, date.month(), date.day()),
                date.weekday().number_from_sunday(),
                "{date}"
            );
            date = date.succ_opt().unwrap();
        }
    }

    #[test]
    fn days_in_month_matches_chrono_for_every_supported_month() {
        for year in 1969..=2101 {
            for month in 1..=12 {
                let first = NaiveDate::from_ymd_opt(year, month, 1).unwrap();
                let next = first.checked_add_months(chrono::Months::new(1)).unwrap();
                let expected = (next - first).num_days() as Ordinal;
                assert_eq!(
                    days_in_month(month, year as Ordinal),
                    expected,
                    "{year}-{month}"
                );
            }
        }
    }

    #[test]
    fn inclusive_returns_a_matching_start_and_exclusive_does_not() {
        let start = "2021-06-15 12:00:00";
        assert_eq!(
            first("0 0 * * * *", start, Direction::Forward, Bound::Inclusive),
            Some(local(start))
        );
        assert_eq!(
            first("0 0 * * * *", start, Direction::Backward, Bound::Inclusive),
            Some(local(start))
        );
        assert_eq!(
            first("0 0 * * * *", start, Direction::Forward, Bound::Exclusive),
            Some(local("2021-06-15 13:00:00"))
        );
        assert_eq!(
            first("0 0 * * * *", start, Direction::Backward, Bound::Exclusive),
            Some(local("2021-06-15 11:00:00"))
        );
    }

    #[test]
    fn exclusive_carries_across_every_field() {
        // From the last second of a year forward, and from the first second
        // of a year backward, every field has to roll over.
        assert_eq!(
            first(
                "* * * * * *",
                "2020-12-31 23:59:59",
                Direction::Forward,
                Bound::Exclusive
            ),
            Some(local("2021-01-01 00:00:00"))
        );
        assert_eq!(
            first(
                "* * * * * *",
                "2021-01-01 00:00:00",
                Direction::Backward,
                Bound::Exclusive
            ),
            Some(local("2020-12-31 23:59:59"))
        );
    }

    #[test]
    fn backward_starts_each_earlier_period_at_its_end() {
        // Once the search has moved back past the starting day, the earlier
        // day is searched from its last matching time, not from the
        // starting time of day.
        assert_eq!(
            first(
                "0 30 9,17 * * *",
                "2021-06-15 12:00:00",
                Direction::Backward,
                Bound::Exclusive
            ),
            Some(local("2021-06-15 09:30:00"))
        );
        assert_eq!(
            first(
                "0 30 9,17 * * *",
                "2021-06-15 08:00:00",
                Direction::Backward,
                Bound::Exclusive
            ),
            Some(local("2021-06-14 17:30:00"))
        );
    }

    #[test]
    fn starts_outside_the_supported_years() {
        assert_eq!(
            first(
                "0 0 0 1 1 *",
                "1950-06-01 00:00:00",
                Direction::Forward,
                Bound::Exclusive
            ),
            Some(local("1970-01-01 00:00:00"))
        );
        assert_eq!(
            first(
                "0 0 0 1 1 *",
                "1950-06-01 00:00:00",
                Direction::Backward,
                Bound::Exclusive
            ),
            None
        );
        assert_eq!(
            first(
                "0 0 0 1 1 *",
                "2150-06-01 00:00:00",
                Direction::Backward,
                Bound::Exclusive
            ),
            Some(local("2100-01-01 00:00:00"))
        );
        assert_eq!(
            first(
                "0 0 0 1 1 *",
                "2150-06-01 00:00:00",
                Direction::Forward,
                Bound::Exclusive
            ),
            None
        );
    }

    #[test]
    fn never_matching_date_returns_none_in_both_directions() {
        assert_eq!(
            first(
                "0 0 0 30 2 *",
                "2021-01-01 00:00:00",
                Direction::Forward,
                Bound::Inclusive
            ),
            None
        );
        assert_eq!(
            first(
                "0 0 0 30 2 *",
                "2021-01-01 00:00:00",
                Direction::Backward,
                Bound::Inclusive
            ),
            None
        );
    }
}
