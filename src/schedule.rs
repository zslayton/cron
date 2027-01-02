use jiff::tz::TimeZone;
use jiff::{Timestamp, ZonedDateTime};
use std::fmt::{Display, Formatter, Result as FmtResult};
use std::ops::RangeBounds;
use std::sync::Arc;

use crate::day_set::DaySet;
use crate::dialect::ClockChanges;
use crate::fire_times::{FireTimes, IntoZonedDateTime, ScheduleIterator};
use crate::month_days::MonthDays;
use crate::ordinal::*;
use crate::search::Direction;
use crate::time_unit::*;
use crate::weekday_set::WeekdaySet;

impl From<Schedule> for String {
    fn from(schedule: Schedule) -> String {
        schedule.source.to_string()
    }
}

/// A parsed cron expression.
///
/// A `Schedule` is cheap to clone.
// Cloning copies the fields, a few bitsets stored inline, and shares the
// source expression and any named years through `Arc`s.
#[derive(Clone, Debug, Eq)]
pub struct Schedule {
    source: Arc<str>,
    pub(crate) fields: ScheduleFields,
}

impl Schedule {
    pub(crate) fn new(source: &str, fields: ScheduleFields) -> Schedule {
        Schedule {
            source: source.into(),
            fields,
        }
    }

    /// Returns an iterator over the fire times strictly after the current
    /// time, in `time_zone`.
    pub fn upcoming(&self, time_zone: TimeZone) -> ScheduleIterator {
        self.after(Timestamp::now().to_zoned_datetime(time_zone))
    }

    /// Returns an iterator over the fire times strictly after `after`, in
    /// chronological order and in the time zone of `after`. `after` can be a
    /// [`ZonedDateTime`] or a reference to one. The iterator does not borrow
    /// the schedule.
    ///
    /// For only the next fire time, call [`next`](Iterator::next) on it:
    /// `schedule.after(t).next()`.
    pub fn after(&self, after: impl IntoZonedDateTime) -> ScheduleIterator {
        ScheduleIterator::new(
            self.clone(),
            after.into_zoned_date_time(),
            Direction::Forward,
        )
    }

    /// Returns an iterator over the fire times strictly before `before`,
    /// latest first, in the time zone of `before`. `before` can be a
    /// [`ZonedDateTime`] or a reference to one. The iterator does not borrow
    /// the schedule.
    ///
    /// For only the most recent fire time, call [`next`](Iterator::next) on
    /// it: `schedule.before(t).next()`. To include `before` itself if it is
    /// a fire time, use `schedule.fire_times(..=before).rev()`.
    pub fn before(&self, before: impl IntoZonedDateTime) -> ScheduleIterator {
        ScheduleIterator::new(
            self.clone(),
            before.into_zoned_date_time(),
            Direction::Backward,
        )
    }

    /// Returns an iterator over the fire times within `range`, which can be
    /// iterated from either end.
    ///
    /// The range follows the usual Rust conventions: `start..` includes
    /// `start`, `..end` excludes `end`, and `..=end` includes it. For a range
    /// that excludes its start, use a pair of [`Bound`](std::ops::Bound)s,
    /// such as `(Bound::Excluded(start), Bound::Unbounded)`. Bounds compare
    /// instants, so a range can start in one pass through a repeated hour
    /// and end in the other.
    ///
    /// The bounds can be [`ZonedDateTime`]s or references to them, as in
    /// `&start..&end`.
    ///
    /// Fire times are given in the time zone of the start of the range, or
    /// of its end if it has no start, or in UTC if it has neither.
    ///
    /// The iterator does not borrow the schedule.
    ///
    /// ```
    /// use cron::Schedule;
    /// use jiff::civil::date;
    /// use jiff::tz::TimeZone;
    /// use std::str::FromStr;
    ///
    /// let schedule = Schedule::from_str("0 12 * * *").unwrap();
    /// let t = date(2024, 3, 10).at(12, 0, 0, 0).to_zoned_datetime(TimeZone::UTC).unwrap();
    ///
    /// // The two most recent fire times up to and including `t`, latest first.
    /// let recent: Vec<String> = schedule
    ///     .fire_times(..=t)
    ///     .rev()
    ///     .take(2)
    ///     .map(|t| t.to_string())
    ///     .collect();
    /// assert_eq!(
    ///     recent,
    ///     ["2024-03-10T12:00:00+00:00[UTC]", "2024-03-09T12:00:00+00:00[UTC]"]
    /// );
    /// ```
    pub fn fire_times(&self, range: impl RangeBounds<ZonedDateTime>) -> FireTimes {
        FireTimes::new(self.clone(), range)
    }

    /// Whether `date_time` is exactly a fire time: its local time matches
    /// and it has no fraction of a second.
    pub(crate) fn is_fire_time(&self, date_time: &ZonedDateTime) -> bool {
        date_time.subsec_nanosecond() == 0 && self.includes(date_time)
    }

    /// Whether `date_time` is a fire time of this schedule in its time zone.
    /// Any fraction of a second is ignored.
    ///
    /// Around clock changes, this agrees with the fire times that
    /// [`Schedule::after`] and [`Schedule::before`] find: for example, with
    /// [`RepeatedTimes::FirstPass`], the second 01:30 of a day when clocks go
    /// back is not a fire time, and with [`SkippedTimes::RunAfterGap`], the
    /// end of a skipped period can be one.
    ///
    /// [`RepeatedTimes::FirstPass`]: crate::RepeatedTimes::FirstPass
    /// [`SkippedTimes::RunAfterGap`]: crate::SkippedTimes::RunAfterGap
    pub fn includes(&self, date_time: &ZonedDateTime) -> bool {
        if self.fields.matches_local(date_time.datetime()) {
            self.fields.fires_in_pass_of(date_time)
        } else {
            self.fires_at_gap_end(date_time)
        }
    }

    /// Returns a [TimeUnitSpec] describing the years included in this [Schedule].
    pub fn years(&self) -> &impl TimeUnitSpec {
        &self.fields.years
    }

    /// Returns a [TimeUnitSpec] describing the months of the year included in this [Schedule].
    pub fn months(&self) -> &impl TimeUnitSpec {
        &self.fields.months
    }

    /// Returns a [TimeUnitSpec] describing the days of the month in this
    /// [Schedule]'s day-of-month field.
    ///
    /// When a day matching either day field matches (see
    /// [`DayMatching::Either`]), the schedule can also fire on other days of
    /// the month, those that fall on a day of the week in
    /// [`Schedule::days_of_week`].
    ///
    /// Days that depend on the month, such as `L` or `15W`, aren't included.
    /// For the days the schedule fires on in a given month, taking all of
    /// this into account, use [`Schedule::days_in`].
    ///
    /// [`DayMatching::Either`]: crate::DayMatching::Either
    pub fn days_of_month(&self) -> &impl TimeUnitSpec {
        &self.fields.days_of_month
    }

    /// The days of the week in this schedule's day-of-week field, as
    /// [`Weekday`] values.
    ///
    /// When a day matching either day field matches (see
    /// [`DayMatching::Either`]), the schedule can also fire on other days of
    /// the week, on the days of the month in [`Schedule::days_of_month`].
    ///
    /// Days that depend on the month, such as `5L` or `5#3`, aren't
    /// included. For the days the schedule fires on in a given month, taking
    /// all of this into account, use [`Schedule::days_in`].
    ///
    /// [`DayMatching::Either`]: crate::DayMatching::Either
    /// [`Weekday`]: jiff::civil::Weekday
    pub fn days_of_week(&self) -> WeekdaySet {
        WeekdaySet::new(&self.fields.days_of_week)
    }

    /// The days of `month` (1 to 12) in `year` that this schedule fires on.
    ///
    /// This takes in everything that decides the days: the year and month
    /// fields, both day fields and the rule for combining them (see
    /// [`DayMatching`]), and days that depend on the month, such as `L`,
    /// `15W` or `5#3`. The set is empty for a month the schedule doesn't
    /// fire in, a month outside 1 to 12, or a year outside 1970 to 3000.
    ///
    /// Times of day aren't considered. On a day clocks change, a time the
    /// clocks skip may not fire at all (see [`SkippedTimes`]), so a day in
    /// the set can still pass without a fire time.
    ///
    /// ```
    /// use cron::Schedule;
    /// use std::str::FromStr;
    ///
    /// // The last weekday of each month, at 17:00.
    /// let schedule = Schedule::from_str("0 17 LW * *").unwrap();
    /// // 2024-06-30 is a Sunday, so that's Friday the 28th.
    /// assert!(schedule.days_in(2024, 6).iter().eq([28]));
    /// assert!(schedule.days_in(2024, 7).iter().eq([31]));
    /// ```
    ///
    /// [`DayMatching`]: crate::DayMatching
    /// [`SkippedTimes`]: crate::SkippedTimes
    pub fn days_in(&self, year: i16, month: i8) -> DaySet {
        let (Ok(year), Ok(month)) = (Ordinal::try_from(year), Ordinal::try_from(month)) else {
            return DaySet::from_bits(0);
        };
        let in_range = (FIRST_YEAR..=LAST_YEAR).contains(&year) && (1..=12).contains(&month);
        if !in_range || !self.fields.years.includes(year) || !self.fields.months.includes(month) {
            return DaySet::from_bits(0);
        }
        DaySet::from_bits(self.fields.matching_days(year, month))
    }

    /// Returns a [TimeUnitSpec] describing the hours of the day included in this [Schedule].
    pub fn hours(&self) -> &impl TimeUnitSpec {
        &self.fields.hours
    }

    /// Returns a [TimeUnitSpec] describing the minutes of the hour included in this [Schedule].
    pub fn minutes(&self) -> &impl TimeUnitSpec {
        &self.fields.minutes
    }

    /// Returns a [TimeUnitSpec] describing the seconds of the minute included in this [Schedule].
    pub fn seconds(&self) -> &impl TimeUnitSpec {
        &self.fields.seconds
    }

    /// Whether this schedule fires at the same times as `other`, whatever
    /// their expressions: `@weekly` and `0 0 * * 0` do. Unlike `==`, this
    /// doesn't compare the expressions as written.
    ///
    /// Schedules read with different dialects can differ around clock
    /// changes even when every field is the same (see
    /// [`SkippedTimes`](crate::SkippedTimes) and
    /// [`RepeatedTimes`](crate::RepeatedTimes)).
    pub fn timeunitspec_eq(&self, other: &Schedule) -> bool {
        self.fields == other.fields
    }

    /// Returns a reference to the source cron expression.
    pub fn source(&self) -> &str {
        &self.source
    }
}

impl Display for Schedule {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        write!(f, "{}", self.source)
    }
}

/// Schedules are equal if they were read from the same expression and name the
/// same times. One expression can name different times in different dialects.
impl PartialEq for Schedule {
    fn eq(&self, other: &Schedule) -> bool {
        self.source == other.source && self.fields == other.fields
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScheduleFields {
    pub(crate) years: Years,
    pub(crate) days_of_week: DaysOfWeek,
    pub(crate) months: Months,
    pub(crate) days_of_month: DaysOfMonth,
    pub(crate) hours: Hours,
    pub(crate) minutes: Minutes,
    pub(crate) seconds: Seconds,
    /// Whether a day matching either day field matches, rather than only a
    /// day matching both. Set only when the dialect says so and both fields
    /// restrict the days.
    pub(crate) either_day_field: bool,
    /// How the schedule handles clock changes.
    pub(crate) clock_changes: ClockChanges,
    /// Days in the day fields that depend on the month, such as `L` or
    /// `5#3`. The two fields above hold only the other days.
    pub(crate) month_days: MonthDays,
}

impl ScheduleFields {
    /// Whether the day fields allow the day `day_of_month`, which falls on
    /// `day_of_week` (counting Sunday as 1).
    pub(crate) fn includes_day(&self, day_of_month: Ordinal, day_of_week: Ordinal) -> bool {
        let by_month = self.days_of_month.includes(day_of_month);
        let by_week = self.days_of_week.includes(day_of_week);
        if self.either_day_field {
            by_month || by_week
        } else {
            by_month && by_week
        }
    }

    pub(crate) fn new(
        seconds: Seconds,
        minutes: Minutes,
        hours: Hours,
        days_of_month: DaysOfMonth,
        months: Months,
        days_of_week: DaysOfWeek,
        years: Years,
    ) -> ScheduleFields {
        ScheduleFields {
            years,
            days_of_week,
            months,
            days_of_month,
            hours,
            minutes,
            seconds,
            either_day_field: false,
            clock_changes: ClockChanges::EVERY_INSTANT,
            month_days: MonthDays::default(),
        }
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::Dialect;

    #[test]
    fn schedule_is_small_and_needs_no_allocation_to_clone() {
        // Six fields of one `u64` each, the years (a pointer to the shared
        // named years, or null for every year), the flag for combining the
        // day fields and the rules for clock changes (padded to a word), the
        // days that depend on the month (two words), and the shared source
        // (a pointer and a length).
        assert_eq!(std::mem::size_of::<ScheduleFields>(), 6 * 8 + 8 + 8 + 16);
        assert_eq!(std::mem::size_of::<Schedule>(), 6 * 8 + 8 + 8 + 16 + 16);
        let schedule = Dialect::default().parse("30 9 * * Mon-Fri").unwrap();
        let clone = schedule.clone();
        assert!(Arc::ptr_eq(&schedule.source, &clone.source));
    }
}
