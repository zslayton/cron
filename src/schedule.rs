use jiff::tz::TimeZone;
use jiff::{Timestamp, ZonedDateTime};
use std::fmt::{Display, Formatter, Result as FmtResult};
use std::ops::RangeBounds;
use std::sync::Arc;

use crate::fire_times::{FireTimes, IntoZonedDateTime, ScheduleIterator};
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

    /// Whether `date_time` is a fire time of this schedule, judged by its
    /// local date and time in its own time zone. Any fraction of a second is
    /// ignored.
    pub fn includes(&self, date_time: &ZonedDateTime) -> bool {
        let year = date_time.year();
        self.fields.years.includes(year as Ordinal)
            && self.fields.months.includes(date_time.month() as Ordinal)
            && self.fields.includes_day(
                date_time.day() as Ordinal,
                date_time.weekday().to_sunday_one_offset() as Ordinal,
            )
            && self.fields.hours.includes(date_time.hour() as Ordinal)
            && self.fields.minutes.includes(date_time.minute() as Ordinal)
            && self.fields.seconds.includes(date_time.second() as Ordinal)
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
    /// [`DayMatching::Either`]: crate::DayMatching::Either
    /// [`Weekday`]: jiff::civil::Weekday
    pub fn days_of_week(&self) -> WeekdaySet {
        WeekdaySet::new(&self.fields.days_of_week)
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
        }
    }
}

#[cfg(test)]
mod test {
    use jiff::civil::date;
    use jiff::SignedDuration;
    #[cfg(feature = "serde")]
    use serde_test::{assert_tokens, Token};

    use super::*;
    use crate::dialect::WeekdayNumbering;
    use crate::Dialect;

    /// A date and time in UTC.
    fn utc(year: i16, month: i8, day: i8, hour: i8, minute: i8, second: i8) -> ZonedDateTime {
        date(year, month, day)
            .at(hour, minute, second, 0)
            .to_zoned_datetime(TimeZone::UTC)
            .unwrap()
    }

    fn now_utc() -> ZonedDateTime {
        Timestamp::now().to_zoned_datetime(TimeZone::UTC)
    }

    #[cfg(feature = "serde")]
    #[test]
    fn test_ser_de_schedule_tokens() {
        // Deserializing reads the expression with the default dialect.
        let schedule = Schedule::try_from("*/5 * * * *").expect("valid format");
        assert_tokens(&schedule, &[Token::String("*/5 * * * *")])
    }

    #[cfg(feature = "serde")]
    #[test]
    fn test_invalid_ser_de_schedule_tokens() {
        use serde_test::assert_de_tokens_error;

        // The error shows the expression with a caret under the `!`, the
        // first character that is not valid syntax.
        let expression = "definitively an invalid value for a cron schedule!";
        let caret = " ".repeat(expression.len() - 1) + "^";
        assert_de_tokens_error::<Schedule>(
            &[Token::String(expression)],
            &format!("{expression}\n{caret}\n"),
        );
    }

    #[cfg(feature = "serde")]
    #[test]
    fn test_ser_de_schedule_shorthand() {
        let serialized = postcard::to_stdvec(&Schedule::try_from("@hourly").expect("valid format"))
            .expect("serializable schedule");

        let schedule: Schedule =
            postcard::from_bytes(&serialized).expect("deserializable schedule");

        let starting_date = utc(2017, 2, 25, 22, 29, 36);
        assert!([
            utc(2017, 2, 25, 23, 0, 0),
            utc(2017, 2, 26, 0, 0, 0),
            utc(2017, 2, 26, 1, 0, 0),
        ]
        .into_iter()
        .eq(schedule.after(starting_date).take(3)));
    }

    #[cfg(feature = "serde")]
    #[test]
    fn test_ser_de_schedule_period_values_range() {
        let serialized =
            postcard::to_stdvec(&Schedule::try_from("0 0 1-31/10 * ?").expect("valid format"))
                .expect("serializable schedule");

        let schedule: Schedule =
            postcard::from_bytes(&serialized).expect("deserializable schedule");

        let starting_date = utc(2020, 1, 1, 0, 0, 0);
        assert!([
            utc(2020, 1, 11, 0, 0, 0),
            utc(2020, 1, 21, 0, 0, 0),
            utc(2020, 1, 31, 0, 0, 0),
            utc(2020, 2, 1, 0, 0, 0),
            utc(2020, 2, 11, 0, 0, 0),
            utc(2020, 2, 21, 0, 0, 0),
            utc(2020, 3, 1, 0, 0, 0),
        ]
        .into_iter()
        .eq(schedule.after(starting_date).take(7)));
    }

    #[test]
    fn test_after_and_before() {
        let expression = "0 5,13,40-42 17 1 Jan *";
        let schedule = Dialect::lenient_quartz().parse(expression).unwrap();

        let next = schedule.after(now_utc()).next();
        println!("NEXT AFTER for {} {:?}", expression, next);
        assert!(next.is_some());

        let next2 = schedule.after(next.as_ref().unwrap()).next();
        println!("NEXT2 AFTER for {} {:?}", expression, next2);
        assert!(next2.is_some());

        let prev = schedule.before(next2.as_ref().unwrap()).next();
        println!("PREV FROM for {} {:?}", expression, prev);
        assert!(prev.is_some());
        assert_eq!(prev, next);

        let prev2 = schedule
            .before(
                next2
                    .as_ref()
                    .unwrap()
                    .checked_add(SignedDuration::from_nanos(100))
                    .unwrap(),
            )
            .next();
        println!("PREV2 FROM for {} {:?}", expression, prev2);
        assert!(prev2.is_some());
        assert_eq!(prev2, next2);
    }

    #[test]
    fn test_after_past_date_next_year() {
        // Schedule after 2021-10-27
        let starting_point = utc(2021, 10, 27, 0, 0, 0);

        // Triggers on 2022-06-01. Note that the month and day are smaller than
        // the month and day in `starting_point`.
        let expression = "0 5 17 1 6 ? 2022".to_string();
        let schedule = Dialect::lenient_quartz().parse(&expression).unwrap();
        let next = schedule.after(starting_point).next();
        println!("NEXT AFTER for {} {:?}", expression, next);
        assert!(next.is_some());
    }

    #[test]
    fn test_before_future_date_previous_year() {
        // Schedule before 2022-06-01
        let starting_point = utc(2022, 6, 1, 0, 0, 0);

        // Triggers on 2021-10-27. Note that the month and day are larger than
        // the month and day in `starting_point`.
        let expression = "0 5 17 27 10 ? 2021".to_string();
        let schedule = Dialect::lenient_quartz().parse(&expression).unwrap();
        let prev = schedule.before(starting_point).next();
        assert_eq!(prev, Some(utc(2021, 10, 27, 17, 5, 0)));

        // The last fire time of an earlier year must not be bounded by the
        // starting month, day and time either.
        let schedule = Dialect::lenient_quartz()
            .parse("0 0 12 * * * 2020")
            .unwrap();
        let starting_point = utc(2027, 5, 9, 18, 28, 50);
        let prev = schedule.before(starting_point).next();
        assert_eq!(prev, Some(utc(2020, 12, 31, 12, 0, 0)));

        // An earlier year must not be skipped when the starting month is not
        // part of the schedule.
        let schedule = Dialect::lenient_quartz()
            .parse("0 0 0 1 May,Aug-Dec * 1970/10")
            .unwrap();
        let starting_point = utc(2025, 1, 31, 1, 1, 36);
        let prev = schedule.before(starting_point).next();
        assert_eq!(prev, Some(utc(2020, 12, 1, 0, 0, 0)));
    }

    #[test]
    fn test_before() {
        let expression = "0 5,13,40-42 17 1 Jan *";
        let schedule = Dialect::lenient_quartz().parse(expression).unwrap();
        let prev = schedule.before(now_utc()).next();
        println!("PREV FROM for {} {:?}", expression, prev);
        assert!(prev.is_some());
    }

    #[test]
    fn test_after() {
        let expression = "0 5,13,40-42 17 1 Jan *";
        let schedule = Dialect::lenient_quartz().parse(expression).unwrap();
        let next = schedule.after(now_utc()).next();
        println!("NEXT AFTER for {} {:?}", expression, next);
        assert!(next.is_some());
    }

    #[test]
    fn test_upcoming_utc() {
        let expression = "0 0,30 0,6,12,18 1,15 Jan-March Thurs";
        let schedule = Dialect::lenient_quartz().parse(expression).unwrap();
        let mut upcoming = schedule.upcoming(TimeZone::UTC);
        let next1 = upcoming.next();
        assert!(next1.is_some());
        let next2 = upcoming.next();
        assert!(next2.is_some());
        let next3 = upcoming.next();
        assert!(next3.is_some());
        println!("Upcoming 1 for {} {:?}", expression, next1);
        println!("Upcoming 2 for {} {:?}", expression, next2);
        println!("Upcoming 3 for {} {:?}", expression, next3);
    }

    #[test]
    fn test_fire_times_before_now_utc() {
        let expression = "0 0,30 0,6,12,18 1,15 Jan-March Thurs";
        let schedule = Dialect::lenient_quartz().parse(expression).unwrap();
        let now = now_utc();
        let prev: Vec<_> = schedule.fire_times(..&now).rev().take(3).collect();
        assert_eq!(prev.len(), 3);
        assert!(prev[0] < now && prev[1] < prev[0] && prev[2] < prev[1]);
    }

    #[test]
    fn test_upcoming_local() {
        let expression = "0 0,30 0,6,12,18 1,15 Jan-March Thurs";
        let schedule = Dialect::lenient_quartz().parse(expression).unwrap();
        let mut upcoming = schedule.upcoming(TimeZone::system());
        let next1 = upcoming.next();
        assert!(next1.is_some());
        let next2 = upcoming.next();
        assert!(next2.is_some());
        let next3 = upcoming.next();
        assert!(next3.is_some());
        println!("Upcoming 1 for {} {:?}", expression, next1);
        println!("Upcoming 2 for {} {:?}", expression, next2);
        println!("Upcoming 3 for {} {:?}", expression, next3);
    }

    #[test]
    fn test_schedule_to_string() {
        let expression = "* 1,2,3 * * * *";
        let schedule: Schedule = Dialect::lenient_quartz().parse(expression).unwrap();
        let result = String::from(schedule);
        assert_eq!(expression, result);
    }

    #[test]
    fn test_display_schedule() {
        use std::fmt::Write;
        let expression = "@monthly";
        let schedule = Dialect::lenient_quartz().parse(expression).unwrap();
        let mut result = String::new();
        write!(result, "{}", schedule).unwrap();
        assert_eq!(expression, result);
    }

    #[test]
    fn test_valid_from_str() {
        let schedule = Dialect::lenient_quartz().parse("0 0,30 0,6,12,18 1,15 Jan-March Thurs");
        schedule.unwrap();
    }

    #[test]
    fn test_invalid_from_str() {
        let schedule =
            Dialect::lenient_quartz().parse("cheesecake 0,30 0,6,12,18 1,15 Jan-March Thurs");
        assert!(schedule.is_err());
    }

    #[test]
    fn test_no_panic_on_nonexistent_time_after() {
        let dt = date(2019, 10, 27)
            .at(0, 3, 29, 0)
            .in_tz("Europe/London")
            .unwrap()
            .checked_add(SignedDuration::from_hours(1)) // puts it in the middle of the DST transition
            .unwrap();
        let schedule = Dialect::lenient_quartz()
            .parse("* * * * * Sat,Sun *")
            .unwrap();
        let next = schedule.after(&dt).next().unwrap();
        assert!(next > dt); // test is ensuring line above does not panic
    }

    #[test]
    fn test_no_panic_on_nonexistent_time_before() {
        let dt = date(2019, 10, 27)
            .at(0, 3, 29, 0)
            .in_tz("Europe/London")
            .unwrap()
            .checked_add(SignedDuration::from_hours(1)) // puts it in the middle of the DST transition
            .unwrap();
        let schedule = Dialect::lenient_quartz()
            .parse("* * * * * Sat,Sun *")
            .unwrap();
        let prev = schedule.before(&dt).nth(1).unwrap();
        assert!(prev < dt); // test is ensuring line above does not panic
    }

    #[test]
    fn test_no_panic_on_leap_day_time_after() {
        let dt = "2024-02-29T10:00:00.000+08:00"
            .parse::<Timestamp>()
            .unwrap()
            .to_zoned_datetime(TimeZone::fixed(jiff::tz::offset(8)));
        let schedule = Dialect::lenient_quartz().parse("0 0 0 * * * 2100").unwrap();
        let next = schedule.after(&dt).next().unwrap();
        assert!(next > dt); // test is ensuring line above does not panic
    }

    #[test]
    fn schedule_is_small_and_needs_no_allocation_to_clone() {
        // Six fields of one `u64` each, the years (a pointer to the shared
        // named years, or null for every year), the flag for combining the
        // day fields (padded to a word), and the shared source (a pointer
        // and a length).
        assert_eq!(std::mem::size_of::<ScheduleFields>(), 6 * 8 + 8 + 8);
        assert_eq!(std::mem::size_of::<Schedule>(), 6 * 8 + 8 + 8 + 16);
        let schedule = Dialect::lenient_quartz()
            .parse("0 30 9 * * Mon-Fri")
            .unwrap();
        let clone = schedule.clone();
        assert!(Arc::ptr_eq(&schedule.source, &clone.source));
    }

    #[test]
    fn test_time_unit_spec_equality() {
        let schedule_1 = Dialect::lenient_quartz().parse("@weekly").unwrap();
        let schedule_2 = Dialect::lenient_quartz().parse("0 0 0 * * 1 *").unwrap();
        let schedule_3 = Dialect::lenient_quartz().parse("0 0 0 * * 1-7 *").unwrap();
        let schedule_4 = Dialect::lenient_quartz().parse("0 0 0 * * * *").unwrap();
        assert_ne!(schedule_1, schedule_2);
        assert!(schedule_1.timeunitspec_eq(&schedule_2));
        assert!(schedule_3.timeunitspec_eq(&schedule_4));
    }

    #[test]
    fn test_same_expression_in_two_dialects_is_not_equal() {
        // Day of week 2 is Tuesday in a crontab and Monday in Quartz.
        let crontab = Dialect::default().parse("0 12 * * 2").unwrap();
        let sunday_one = Dialect::builder()
            .weekday_numbering(WeekdayNumbering::SundayIsOne)
            .build()
            .parse("0 12 * * 2")
            .unwrap();
        assert_ne!(crontab, sunday_one);
        assert_eq!(crontab, Dialect::crontab().parse("0 12 * * 2").unwrap());
    }

    #[test]
    fn test_dst_ambiguous_time_after() {
        let dt = date(2022, 11, 5)
            .at(23, 30, 0, 0)
            .in_tz("America/Chicago")
            .unwrap();
        let schedule = Dialect::lenient_quartz().parse("0 0 * * * * *").unwrap();
        let times = schedule
            .after(dt)
            .map(|x| x.strftime("%Y-%m-%d %H:%M:%S %Z").to_string())
            .take(5)
            .collect::<Vec<_>>();
        let expected_times = [
            "2022-11-06 00:00:00 CDT".to_string(),
            "2022-11-06 01:00:00 CDT".to_string(),
            "2022-11-06 01:00:00 CST".to_string(), // 1 AM happens again
            "2022-11-06 02:00:00 CST".to_string(),
            "2022-11-06 03:00:00 CST".to_string(),
        ];

        assert_eq!(times.as_slice(), expected_times.as_slice());
    }

    #[test]
    fn test_dst_ambiguous_time_before() {
        let dt = date(2022, 11, 6)
            .at(3, 30, 0, 0)
            .in_tz("America/Chicago")
            .unwrap();
        let schedule = Dialect::lenient_quartz().parse("0 0 * * * * *").unwrap();
        let times = schedule
            .fire_times(..dt)
            .rev()
            .map(|x| x.strftime("%Y-%m-%d %H:%M:%S %Z").to_string())
            .take(5)
            .collect::<Vec<_>>();
        let expected_times = [
            "2022-11-06 03:00:00 CST".to_string(),
            "2022-11-06 02:00:00 CST".to_string(),
            "2022-11-06 01:00:00 CST".to_string(),
            "2022-11-06 01:00:00 CDT".to_string(), // 1 AM happens again
            "2022-11-06 00:00:00 CDT".to_string(),
        ];

        assert_eq!(times.as_slice(), expected_times.as_slice());
    }
}
