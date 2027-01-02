use crate::error::{Error, ErrorKind};
use crate::parsing;
use crate::schedule::Schedule;

/// Whether an expression must, may or must not have a field.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Presence {
    /// Expressions must not have the field.
    Forbidden,
    /// Expressions may have the field or leave it out.
    Optional,
    /// Expressions must have the field.
    Required,
}

/// How the days of the week are numbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum WeekdayNumbering {
    /// Sunday is 0 and Saturday is 6, and 7 is also Sunday, as in a crontab.
    /// `1-5` is Monday to Friday.
    SundayIsZero,
    /// Sunday is 1 and Saturday is 7, as in Quartz. `2-6` is Monday to
    /// Friday.
    SundayIsOne,
}

/// How the day-of-month and day-of-week fields combine when both restrict
/// the days.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum DayMatching {
    /// A day must match both fields: `0 0 13 * 5` fires only on Friday the
    /// 13th. Spring's `CronExpression`, Cronos and fcron read expressions
    /// this way by default, as did versions 0.18 and earlier of this crate.
    Both,
    /// A day matching either field matches when both fields restrict the
    /// days, as in a crontab: `0 0 13 * 5` fires on every 13th and every
    /// Friday. As in cronie, a field that starts with `*` or `?` doesn't
    /// restrict the days, even with a step: `0 0 */2 * 1` fires on Mondays
    /// that fall on odd days of the month.
    Either,
}

/// What happens to a fire time whose local time doesn't exist, because
/// clocks went forward over it, as at the start of daylight saving time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum SkippedTimes {
    /// The fire time doesn't happen: on a day when clocks go forward from
    /// 02:00 to 03:00, a schedule for 02:30 doesn't fire. Quartz behaves
    /// this way.
    Skip,
    /// The fire time happens when the clocks go forward, at the end of the
    /// skipped period: a schedule for 02:30 fires at 03:00. Fire times
    /// skipped in the same period fire once, together. cronie behaves this
    /// way.
    RunAfterGap,
}

/// What happens to a fire time whose local time occurs more than once,
/// because clocks went back over it, as at the end of daylight saving
/// time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum RepeatedTimes {
    /// The fire time happens each time its local time does: on a day when
    /// clocks go back from 02:00 to 01:00, a schedule for 01:30 fires twice,
    /// an hour apart.
    EachPass,
    /// The fire time happens only the first time its local time does.
    /// cronie behaves this way.
    FirstPass,
    /// The fire time happens only the last time its local time does. Quartz
    /// behaves this way.
    LastPass,
}

/// Which schedules [`SkippedTimes`] and [`RepeatedTimes`] apply to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ClockChangeScope {
    /// Every schedule.
    AllSchedules,
    /// Only schedules for fixed times of day, whose seconds, minute and hour
    /// fields don't start with `*`, such as `30 2 * * *`, `0 9-17 * * *` and
    /// `@daily`. Other schedules, such as `*/15 * * * *` and `@hourly`, fire
    /// at every instant their fields allow: not at all in a skipped period,
    /// and each time a repeated period occurs. cronie behaves this way.
    FixedTimes,
}

/// The conventions a cron expression is read with.
///
/// Cron implementations agree on the core of the syntax but differ in the
/// details, such as whether an expression starts with a seconds field and
/// how the days of the week are numbered. A `Dialect` states those
/// conventions, and [`Dialect::parse`] reads expressions with them.
///
/// [`Dialect::default`] reads expressions as a crontab does: five fields
/// (minutes, hours, day of month, month and day of week), with Sunday as 0
/// or 7. [`Schedule`]'s [`FromStr`] and [`TryFrom`] implementations use it.
/// It also accepts syntax from other dialects whose meaning is unambiguous,
/// such as `?`, full day names, and Quartz's days that depend on the month:
///
/// | Field | Syntax | Means |
/// |---|---|---|
/// | Day of month | `L` | The last day of the month |
/// | Day of month | `L-3` | Three days before the last day |
/// | Day of month | `15W` | The weekday (Monday to Friday) nearest the 15th, in the same month |
/// | Day of month | `LW` | The last weekday of the month |
/// | Day of week | `5L` or `FRIL` | The last Friday of the month |
/// | Day of week | `5#3` or `FRI#3` | The third Friday of the month |
///
/// These combine with other days in a list, as in `1,L`. With
/// [`DayMatching::Either`], a day matching either day field matches, so
/// `0 0 13 * 5L` runs on the 13th and on the last Friday of each month.
///
/// [`Dialect::crontab`] and [`Dialect::quartz`] follow those implementations
/// exactly, and reject syntax they don't accept. [`Dialect::builder`] starts
/// from the default conventions and changes the ones given; the dialects it
/// builds are lenient, like the default.
///
/// ```
/// use cron::{Dialect, Presence, Schedule};
/// use jiff::civil::date;
/// use jiff::tz::TimeZone;
/// use std::str::FromStr;
///
/// // Friday 2024-03-01, 10:00 UTC.
/// let start = date(2024, 3, 1).at(10, 0, 0, 0).to_zoned_datetime(TimeZone::UTC).unwrap();
///
/// // 09:30 on Monday to Friday, as in a crontab.
/// let schedule = Schedule::from_str("30 9 * * 1-5").unwrap();
/// let next = schedule.after(&start).next().unwrap();
/// assert_eq!(next.datetime(), date(2024, 3, 4).at(9, 30, 0, 0));
///
/// // The same schedule with a seconds field, in an otherwise default dialect.
/// let with_seconds = Dialect::builder().seconds(Presence::Required).build();
/// let schedule = with_seconds.parse("15 30 9 * * 1-5").unwrap();
/// let next = schedule.after(&start).next().unwrap();
/// assert_eq!(next.datetime(), date(2024, 3, 4).at(9, 30, 15, 0));
/// ```
///
/// Every field other than seconds and years always appears. When an
/// expression could match more than one combination of optional fields, the
/// seconds field is assumed to be present first: with both fields optional,
/// six fields are read as seconds followed by the five others.
///
/// When an expression has no seconds field, its schedules fire at the start
/// of each matching minute. When it has no year field, they fire in every
/// year.
///
/// The default and built dialects accept `?` in the day-of-month and
/// day-of-week fields, meaning any day, and the shortcuts `@yearly` (or
/// `@annually`), `@monthly`, `@weekly`, `@daily` (or `@midnight`) and
/// `@hourly`. Every dialect rejects `@reboot`, since it names no times.
///
/// [`FromStr`]: std::str::FromStr
#[derive(Clone, Debug, PartialEq, Eq, Hash, bon::Builder)]
pub struct Dialect {
    /// Whether expressions start with a seconds field. Defaults to
    /// [`Presence::Forbidden`].
    #[builder(default = Presence::Forbidden)]
    seconds: Presence,
    /// Whether expressions end with a year field. Defaults to
    /// [`Presence::Forbidden`].
    #[builder(default = Presence::Forbidden)]
    years: Presence,
    /// How the days of the week are numbered. Defaults to
    /// [`WeekdayNumbering::SundayIsZero`].
    #[builder(default = WeekdayNumbering::SundayIsZero)]
    weekday_numbering: WeekdayNumbering,
    /// How the day-of-month and day-of-week fields combine when both
    /// restrict the days. Defaults to [`DayMatching::Either`].
    #[builder(default = DayMatching::Either)]
    day_matching: DayMatching,
    /// What happens to a fire time whose local time is skipped when clocks
    /// go forward. Defaults to [`SkippedTimes::RunAfterGap`].
    #[builder(default = SkippedTimes::RunAfterGap)]
    skipped_times: SkippedTimes,
    /// What happens to a fire time whose local time repeats when clocks go
    /// back. Defaults to [`RepeatedTimes::FirstPass`].
    #[builder(default = RepeatedTimes::FirstPass)]
    repeated_times: RepeatedTimes,
    /// Which schedules `skipped_times` and `repeated_times` apply to.
    /// Defaults to [`ClockChangeScope::FixedTimes`].
    #[builder(default = ClockChangeScope::FixedTimes)]
    clock_change_scope: ClockChangeScope,
    // Presets that match an implementation exactly also reject syntax that
    // implementation doesn't accept. Built dialects are always lenient.
    #[builder(skip = Strictness::Lenient)]
    strictness: Strictness,
}

/// How one schedule handles clock changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct ClockChanges {
    pub(crate) skipped: SkippedTimes,
    pub(crate) repeated: RepeatedTimes,
}

impl ClockChanges {
    /// Fire at every instant the fields allow: never in a skipped period,
    /// and each time a repeated period occurs.
    pub(crate) const EVERY_INSTANT: ClockChanges = ClockChanges {
        skipped: SkippedTimes::Skip,
        repeated: RepeatedTimes::EachPass,
    };
}

/// Which implementation's syntax a dialect follows exactly, if any.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Strictness {
    /// Accept every syntax whose meaning is unambiguous.
    Lenient,
    /// Accept only what cronie's crontab parser accepts.
    Crontab,
    /// Accept only what Quartz's `CronExpression` accepts.
    Quartz,
}

impl Default for Dialect {
    fn default() -> Self {
        Dialect::builder().build()
    }
}

impl Dialect {
    /// Exactly the syntax of a crontab, as cronie reads it: five fields,
    /// with Sunday as 0 or 7, and three-letter names such as `mon` and
    /// `jan`.
    ///
    /// Unlike [`Dialect::default`], this dialect rejects syntax that a
    /// crontab doesn't accept: `?`, full names such as `monday`, a step
    /// after a single value, as in `5/10`, and days that depend on the
    /// month, such as `L` and `5#3`. As in a crontab, a day matching
    /// either day field matches when both restrict the days (see
    /// [`DayMatching::Either`]). It accepts the shortcuts
    /// `@yearly`, `@annually`, `@monthly`, `@weekly`, `@daily`, `@midnight`
    /// and `@hourly`.
    ///
    /// When clocks change, schedules for fixed times of day behave as in
    /// cronie: a fire time the clocks skip over happens when they go
    /// forward, and a fire time whose local time repeats happens only the
    /// first time. Other schedules fire at every instant their fields allow
    /// (see [`ClockChangeScope::FixedTimes`]).
    pub fn crontab() -> Dialect {
        Dialect {
            strictness: Strictness::Crontab,
            ..Dialect::default()
        }
    }

    /// Exactly the syntax of Quartz's `CronExpression`: a seconds field, an
    /// optional year field, Sunday as 1, and three-letter names such as
    /// `MON` and `JAN`.
    ///
    /// Quartz requires `?` in exactly one of the day-of-month and
    /// day-of-week fields, as in `0 0 12 * * ?` or `0 0 12 ? * MON-FRI`, and
    /// accepts no shortcuts such as `@daily`. It reads the days that depend
    /// on the month as the default does, with Sunday as 1 in the day-of-week
    /// field (`6L` is the last Friday), and accepts each only on its own in
    /// its field, as Quartz does. In the day-of-week field, `L` on its own
    /// means Saturday, the last day of Quartz's week.
    ///
    /// When clocks change, schedules behave as in Quartz: a fire time the
    /// clocks skip over doesn't happen, and a fire time whose local time
    /// repeats happens only the last time ([`SkippedTimes::Skip`] and
    /// [`RepeatedTimes::LastPass`]).
    ///
    /// Versions 0.18 and earlier read the same layout and numbering by
    /// default, but did not require `?`, accepted full names and shortcuts,
    /// required a day to match both day fields, and fired each time a local
    /// time repeated. A dialect built as below reads those expressions
    /// exactly as they did:
    ///
    /// ```
    /// use cron::{
    ///     DayMatching, Dialect, Presence, RepeatedTimes, SkippedTimes, WeekdayNumbering,
    /// };
    ///
    /// let like_0_18 = Dialect::builder()
    ///     .seconds(Presence::Required)
    ///     .years(Presence::Optional)
    ///     .weekday_numbering(WeekdayNumbering::SundayIsOne)
    ///     .day_matching(DayMatching::Both)
    ///     .skipped_times(SkippedTimes::Skip)
    ///     .repeated_times(RepeatedTimes::EachPass)
    ///     .build();
    /// assert!(like_0_18.parse("0 0 12 * * *").is_ok());
    /// assert!(Dialect::quartz().parse("0 0 12 * * *").is_err());
    /// assert!(Dialect::quartz().parse("0 0 12 * * ?").is_ok());
    /// ```
    pub fn quartz() -> Dialect {
        Dialect {
            strictness: Strictness::Quartz,
            ..Dialect::builder()
                .seconds(Presence::Required)
                .years(Presence::Optional)
                .weekday_numbering(WeekdayNumbering::SundayIsOne)
                .day_matching(DayMatching::Both)
                .skipped_times(SkippedTimes::Skip)
                .repeated_times(RepeatedTimes::LastPass)
                .clock_change_scope(ClockChangeScope::AllSchedules)
                .build()
        }
    }

    /// The default syntax, with an optional seconds field first and an
    /// optional year field last: five fields are read as in a crontab, six
    /// start with seconds, and seven also end with a year. Only tests can
    /// use it.
    #[cfg(test)]
    pub(crate) fn default_with_seconds() -> Dialect {
        Dialect::builder()
            .seconds(Presence::Optional)
            .years(Presence::Optional)
            .build()
    }

    pub(crate) fn seconds(&self) -> Presence {
        self.seconds
    }

    pub(crate) fn years(&self) -> Presence {
        self.years
    }

    pub(crate) fn weekday_numbering(&self) -> WeekdayNumbering {
        self.weekday_numbering
    }

    pub(crate) fn day_matching(&self) -> DayMatching {
        self.day_matching
    }

    /// How a schedule handles clock changes, given whether it is for fixed
    /// times of day.
    pub(crate) fn clock_changes(&self, fixed_times: bool) -> ClockChanges {
        if fixed_times || self.clock_change_scope == ClockChangeScope::AllSchedules {
            ClockChanges {
                skipped: self.skipped_times,
                repeated: self.repeated_times,
            }
        } else {
            ClockChanges::EVERY_INSTANT
        }
    }

    pub(crate) fn strictness(&self) -> Strictness {
        self.strictness
    }

    /// Parses `expression` with this dialect's conventions.
    pub fn parse(&self, expression: &str) -> Result<Schedule, Error> {
        let fields = parsing::parse(self, expression)?;
        Ok(Schedule::new(expression, fields))
    }

    /// Which optional fields an expression with `count` fields has, or an
    /// error if this dialect doesn't allow that many fields.
    pub(crate) fn layout(&self, count: usize) -> Result<Layout, Error> {
        let required = self.required_count();
        let optional = self.optional_count();
        if count < required || count > required + optional {
            let mut message = format!(
                "expected {} fields, found {count}",
                expected_counts(required, required + optional)
            );
            // One or two extra fields may be a seconds field, and a year.
            let extra = count.saturating_sub(required + optional);
            if self.seconds == Presence::Forbidden && (1..=2).contains(&extra) {
                message.push_str(
                    "; to read a seconds field, as in Quartz, use `Dialect::quartz()` \
                     or `Dialect::builder().seconds(..)`",
                );
            }
            return Err(ErrorKind::Expression(message).into());
        }
        // Optional fields fill in order: seconds first, then years.
        let mut extra = count - required;
        let mut take = |presence: Presence| match presence {
            Presence::Required => true,
            Presence::Optional if extra > 0 => {
                extra -= 1;
                true
            }
            _ => false,
        };
        let seconds = take(self.seconds);
        let years = take(self.years);
        Ok(Layout { seconds, years })
    }

    /// How many fields every expression has: the five from minutes to day of
    /// week, plus seconds and years where they are required.
    fn required_count(&self) -> usize {
        5 + [self.seconds, self.years]
            .iter()
            .filter(|&&p| p == Presence::Required)
            .count()
    }

    /// How many fields an expression may have beyond the required ones.
    fn optional_count(&self) -> usize {
        [self.seconds, self.years]
            .iter()
            .filter(|&&p| p == Presence::Optional)
            .count()
    }
}

/// Which of the optional fields an expression has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Layout {
    pub(crate) seconds: bool,
    pub(crate) years: bool,
}

/// "5", "6 or 7", "5, 6 or 7".
fn expected_counts(min: usize, max: usize) -> String {
    let counts: Vec<String> = (min..=max).map(|n| n.to_string()).collect();
    match counts.split_last() {
        Some((last, [])) => last.clone(),
        Some((last, rest)) => format!("{} or {last}", rest.join(", ")),
        None => unreachable!("a dialect allows at least one field count"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Presence::*;

    fn dialect(seconds: Presence, years: Presence) -> Dialect {
        Dialect::builder().seconds(seconds).years(years).build()
    }

    /// The fields an expression of `count` fields is read as having, or
    /// `None` if the dialect rejects that many fields. The five fields from
    /// minutes to day of week are always present, so they are written as
    /// "five".
    fn reading(seconds: Presence, years: Presence, count: usize) -> Option<&'static str> {
        let layout = dialect(seconds, years).layout(count).ok()?;
        Some(match (layout.seconds, layout.years) {
            (false, false) => "five",
            (true, false) => "seconds + five",
            (false, true) => "five + years",
            (true, true) => "seconds + five + years",
        })
    }

    /// Checks that a dialect with these settings reads each count in
    /// `accepted` as listed, and rejects every other count from 1 to 9.
    fn assert_readings(seconds: Presence, years: Presence, accepted: &[(usize, &str)]) {
        for count in 1..=9 {
            let expected = accepted
                .iter()
                .find(|(accepted_count, _)| *accepted_count == count)
                .map(|(_, reading)| *reading);
            assert_eq!(
                reading(seconds, years, count),
                expected,
                "seconds {seconds:?}, years {years:?}, {count} fields"
            );
        }
    }

    #[test]
    fn each_field_count_has_at_most_one_reading() {
        assert_readings(Forbidden, Forbidden, &[(5, "five")]);
        assert_readings(Forbidden, Optional, &[(5, "five"), (6, "five + years")]);
        assert_readings(Forbidden, Required, &[(6, "five + years")]);

        assert_readings(Optional, Forbidden, &[(5, "five"), (6, "seconds + five")]);
        // Six fields could be seconds or years; seconds come first.
        assert_readings(
            Optional,
            Optional,
            &[
                (5, "five"),
                (6, "seconds + five"),
                (7, "seconds + five + years"),
            ],
        );
        assert_readings(
            Optional,
            Required,
            &[(6, "five + years"), (7, "seconds + five + years")],
        );

        assert_readings(Required, Forbidden, &[(6, "seconds + five")]);
        assert_readings(
            Required,
            Optional,
            &[(6, "seconds + five"), (7, "seconds + five + years")],
        );
        assert_readings(Required, Required, &[(7, "seconds + five + years")]);
    }

    #[test]
    fn errors_name_the_allowed_counts() {
        let error_for = |seconds, years, count| {
            dialect(seconds, years)
                .layout(count)
                .unwrap_err()
                .to_string()
        };
        assert_eq!(
            error_for(Forbidden, Forbidden, 4),
            "expected 5 fields, found 4"
        );
        // Without a seconds field, one or two extra fields suggest a dialect
        // that reads them.
        let hint = "; to read a seconds field, as in Quartz, use `Dialect::quartz()` \
                    or `Dialect::builder().seconds(..)`";
        assert_eq!(
            error_for(Forbidden, Forbidden, 6),
            format!("expected 5 fields, found 6{hint}")
        );
        assert_eq!(
            error_for(Forbidden, Optional, 8),
            format!("expected 5 or 6 fields, found 8{hint}")
        );
        assert_eq!(
            error_for(Forbidden, Forbidden, 8),
            "expected 5 fields, found 8"
        );
        assert_eq!(
            error_for(Required, Optional, 5),
            "expected 6 or 7 fields, found 5"
        );
        assert_eq!(
            error_for(Optional, Optional, 8),
            "expected 5, 6 or 7 fields, found 8"
        );
    }

    #[test]
    fn default_matches_the_builder_defaults() {
        let crontab_conventions = Dialect::builder()
            .seconds(Forbidden)
            .years(Forbidden)
            .weekday_numbering(WeekdayNumbering::SundayIsZero)
            .build();
        assert_eq!(Dialect::default(), crontab_conventions);
    }
}
