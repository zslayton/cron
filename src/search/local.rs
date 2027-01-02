//! The search in local time: the first local date and time that matches
//! every field, in either direction, with no time zone involved.

use jiff::civil;

use super::direction::Direction;
use crate::calendar::{days_in_month, weekday, MonthShape};
use crate::ordinal::{Ordinal, OrdinalSet, Ordinals};
use crate::schedule::ScheduleFields;
use crate::time_unit::{
    DaysOfMonth, Hours, Minutes, Months, Seconds, TimeUnitField, TimeUnitSpec, FIRST_YEAR,
    LAST_YEAR,
};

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
    /// `start` and the end of the supported years (1970 to 3000) in that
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
        // The rule for the day fields is fixed for the whole search, so it
        // is chosen once here rather than tested for every day. A search that
        // needs both day fields to match then runs no extra code, and neither
        // does one without days that depend on the month, such as `L`. Those
        // days are worked out with both rules, so the first parameter doesn't
        // matter for them.
        if !self.month_days.is_empty() {
            self.odometer::<false, true>(start, direction, bound)
        } else if self.either_day_field {
            self.odometer::<true, false>(start, direction, bound)
        } else {
            self.odometer::<false, false>(start, direction, bound)
        }
    }

    /// [`ScheduleFields::first_match`], for one rule for the day fields:
    /// with `EITHER_DAY_FIELD`, a day matching either day field matches.
    /// With `MONTH_DAYS`, the schedule has days that depend on the month,
    /// such as `L` or `5#3`, and the days that match are worked out once per
    /// month, with either rule.
    fn odometer<const EITHER_DAY_FIELD: bool, const MONTH_DAYS: bool>(
        &self,
        start: LocalDateTime,
        direction: Direction,
        bound: Bound,
    ) -> Option<LocalDateTime> {
        let (start, bound) = clamp_to_supported_years(start, direction, bound)?;
        // Most schedules allow every day of the week; skip the weekday
        // calculation for them.
        let all_days_of_week = self.days_of_week.is_all();
        // When either day field can match, a day outside the day-of-month
        // field may still match by its weekday, so every day is a candidate.
        let candidate_days = if EITHER_DAY_FIELD {
            Ordinals::Span(DaysOfMonth::MIN, DaysOfMonth::MAX)
        } else {
            self.days_of_month.ordinals()
        };

        let years = direction.window(true, start.year as Ordinal, FIRST_YEAR, LAST_YEAR);
        for year in direction.walk(self.years.ordinals(), years.0, years.1) {
            let year_at_start = year == start.year as Ordinal;

            let months = direction.window(year_at_start, start.month, Months::MIN, Months::MAX);
            for month in direction.walk(self.months.ordinals(), months.0, months.1) {
                let month_at_start = year_at_start && month == start.month;

                // The window is cut to the length of this month, so day 31
                // is never tried in a 30-day month.
                let days = direction.window(
                    month_at_start,
                    start.day,
                    DaysOfMonth::MIN,
                    days_in_month(month, year),
                );
                let matching_days;
                let (month_candidates, all_match) = if MONTH_DAYS {
                    // One 64-bit word starting at 0, since bit `n` of
                    // `matching_days` is day `n` and days run to 31.
                    matching_days =
                        OrdinalSet::<1, 0>::from_words([self.matching_days(year, month)]);
                    (Ordinals::Bits(matching_days.bits()), true)
                } else {
                    (candidate_days, false)
                };
                for day in direction.walk(month_candidates, days.0, days.1) {
                    let day_matches = all_match
                        || if EITHER_DAY_FIELD {
                            self.includes_day(day, weekday(year, month, day))
                        } else {
                            // Every candidate is in the day-of-month field.
                            all_days_of_week
                                || self.days_of_week.includes(weekday(year, month, day))
                        };
                    if !day_matches {
                        continue;
                    }
                    let day_at_start = month_at_start && day == start.day;

                    let hours = direction.window(day_at_start, start.hour, Hours::MIN, Hours::MAX);
                    for hour in direction.walk(self.hours.ordinals(), hours.0, hours.1) {
                        let hour_at_start = day_at_start && hour == start.hour;

                        let minutes = direction.window(
                            hour_at_start,
                            start.minute,
                            Minutes::MIN,
                            Minutes::MAX,
                        );
                        for minute in direction.walk(self.minutes.ordinals(), minutes.0, minutes.1)
                        {
                            let minute_at_start = hour_at_start && minute == start.minute;

                            let (lo, hi) = direction.window(
                                minute_at_start,
                                start.second,
                                Seconds::MIN,
                                Seconds::MAX,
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
    let first_year = FIRST_YEAR as i32;
    let last_year = LAST_YEAR as i32;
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

impl ScheduleFields {
    /// The days of `month` in `year` that the day fields allow, with bit `n`
    /// for day `n`. Used for schedules with days that depend on the month,
    /// such as `L` or `5#3`.
    fn matching_days(&self, year: Ordinal, month: Ordinal) -> u64 {
        let shape = MonthShape::of(year, month);
        let (by_month_extra, by_week_extra) = self.month_days.days(shape);
        let mut days = 0;
        for day in 1..=shape.length {
            let by_month = self.days_of_month.includes(day) || by_month_extra & (1 << day) != 0;
            let by_week =
                self.days_of_week.includes(shape.weekday(day)) || by_week_extra & (1 << day) != 0;
            let matches = if self.either_day_field {
                by_month || by_week
            } else {
                by_month && by_week
            };
            if matches {
                days |= 1 << day;
            }
        }
        days
    }

    /// Whether the local date and time `local` matches every field. Any
    /// fraction of a second is ignored.
    pub(crate) fn matches_local(&self, local: civil::DateTime) -> bool {
        self.years.includes(local.year() as Ordinal)
            && self.months.includes(local.month() as Ordinal)
            && if self.month_days.is_empty() {
                self.includes_day(
                    local.day() as Ordinal,
                    local.weekday().to_sunday_one_offset() as Ordinal,
                )
            } else {
                let days = self.matching_days(local.year() as Ordinal, local.month() as Ordinal);
                days & (1 << local.day()) != 0
            }
            && self.hours.includes(local.hour() as Ordinal)
            && self.minutes.includes(local.minute() as Ordinal)
            && self.seconds.includes(local.second() as Ordinal)
    }
}

/// The local date and time of `local`, dropping any fraction of a second.
pub(super) fn to_local(local: civil::DateTime) -> LocalDateTime {
    LocalDateTime {
        year: i32::from(local.year()),
        month: local.month() as Ordinal,
        day: local.day() as Ordinal,
        hour: local.hour() as Ordinal,
        minute: local.minute() as Ordinal,
        second: local.second() as Ordinal,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Dialect;

    fn local(s: &str) -> LocalDateTime {
        to_local(s.parse::<civil::DateTime>().unwrap())
    }

    fn first(
        expression: &str,
        start: &str,
        direction: Direction,
        bound: Bound,
    ) -> Option<LocalDateTime> {
        let schedule = Dialect::default_with_seconds().parse(expression).unwrap();
        schedule.fields.first_match(local(start), direction, bound)
    }

    #[test]
    fn inclusive_returns_a_matching_start_and_exclusive_does_not() {
        let start = "2021-06-15T12:00:00";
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
            Some(local("2021-06-15T13:00:00"))
        );
        assert_eq!(
            first("0 0 * * * *", start, Direction::Backward, Bound::Exclusive),
            Some(local("2021-06-15T11:00:00"))
        );
    }

    #[test]
    fn exclusive_carries_across_every_field() {
        // From the last second of a year forward, and from the first second
        // of a year backward, every field has to roll over.
        assert_eq!(
            first(
                "* * * * * *",
                "2020-12-31T23:59:59",
                Direction::Forward,
                Bound::Exclusive
            ),
            Some(local("2021-01-01T00:00:00"))
        );
        assert_eq!(
            first(
                "* * * * * *",
                "2021-01-01T00:00:00",
                Direction::Backward,
                Bound::Exclusive
            ),
            Some(local("2020-12-31T23:59:59"))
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
                "2021-06-15T12:00:00",
                Direction::Backward,
                Bound::Exclusive
            ),
            Some(local("2021-06-15T09:30:00"))
        );
        assert_eq!(
            first(
                "0 30 9,17 * * *",
                "2021-06-15T08:00:00",
                Direction::Backward,
                Bound::Exclusive
            ),
            Some(local("2021-06-14T17:30:00"))
        );
    }

    #[test]
    fn starts_outside_the_supported_years() {
        assert_eq!(
            first(
                "0 0 0 1 1 *",
                "1950-06-01T00:00:00",
                Direction::Forward,
                Bound::Exclusive
            ),
            Some(local("1970-01-01T00:00:00"))
        );
        assert_eq!(
            first(
                "0 0 0 1 1 *",
                "1950-06-01T00:00:00",
                Direction::Backward,
                Bound::Exclusive
            ),
            None
        );
        // Searches end with the year 3000.
        assert_eq!(
            first(
                "0 0 0 1 1 *",
                "3050-06-01T00:00:00",
                Direction::Backward,
                Bound::Exclusive
            ),
            Some(local("3000-01-01T00:00:00"))
        );
        assert_eq!(
            first(
                "0 0 0 1 1 *",
                "3050-06-01T00:00:00",
                Direction::Forward,
                Bound::Exclusive
            ),
            None
        );
    }

    #[test]
    fn years_run_to_3000() {
        // With or without named years, schedules fire up to 3000.
        assert_eq!(
            first(
                "0 0 0 1 1 *",
                "2999-06-01T00:00:00",
                Direction::Forward,
                Bound::Exclusive
            ),
            Some(local("3000-01-01T00:00:00"))
        );
        // A step without an end runs up to 3000: 2980, 2985, ..., 3000.
        assert_eq!(
            first(
                "0 0 0 1 1 * 2980/5",
                "2996-06-01T00:00:00",
                Direction::Forward,
                Bound::Exclusive
            ),
            Some(local("3000-01-01T00:00:00"))
        );
        assert_eq!(
            first(
                "0 0 0 1 1 * 2980/5",
                "3000-06-01T00:00:00",
                Direction::Forward,
                Bound::Exclusive
            ),
            None
        );
        // Named years across the whole range, from either end.
        assert_eq!(
            first(
                "0 0 0 1 1 * 1970,3000",
                "2500-06-01T00:00:00",
                Direction::Forward,
                Bound::Exclusive
            ),
            Some(local("3000-01-01T00:00:00"))
        );
        assert_eq!(
            first(
                "0 0 0 1 1 * 1970,3000",
                "2500-06-01T00:00:00",
                Direction::Backward,
                Bound::Exclusive
            ),
            Some(local("1970-01-01T00:00:00"))
        );
    }

    #[test]
    fn never_matching_date_returns_none_in_both_directions() {
        assert_eq!(
            first(
                "0 0 0 30 2 *",
                "2021-01-01T00:00:00",
                Direction::Forward,
                Bound::Inclusive
            ),
            None
        );
        assert_eq!(
            first(
                "0 0 0 30 2 *",
                "2021-01-01T00:00:00",
                Direction::Backward,
                Bound::Inclusive
            ),
            None
        );
    }
}
