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
/// [`Dialect::quartz`] reads expressions with a seconds field and an
/// optional year, with Sunday as 1. [`Dialect::builder`] starts from the
/// default conventions and changes the ones given.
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
/// Every dialect accepts `?` in the day-of-month and day-of-week fields,
/// meaning any day, and the shortcuts `@yearly` (or `@annually`), `@monthly`,
/// `@weekly`, `@daily` (or `@midnight`) and `@hourly`. `@reboot` is rejected,
/// since it names no times.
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
}

impl Default for Dialect {
    fn default() -> Self {
        Dialect::builder().build()
    }
}

impl Dialect {
    /// Quartz's conventions: a seconds field, an optional year field, and
    /// Sunday as 1.
    ///
    /// This dialect reads the same expressions, with the same meaning, as
    /// `Schedule::from_str` did in versions 0.18 and earlier.
    pub fn quartz() -> Dialect {
        Dialect::builder()
            .seconds(Presence::Required)
            .years(Presence::Optional)
            .weekday_numbering(WeekdayNumbering::SundayIsOne)
            .build()
    }

    pub(crate) fn weekday_numbering(&self) -> WeekdayNumbering {
        self.weekday_numbering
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
