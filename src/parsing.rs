use winnow::ascii::{alpha1, digit1, multispace0};
use winnow::combinator::{alt, delimited, eof, repeat_till, separated, separated_pair};
use winnow::prelude::*;

use std::borrow::Cow;
use std::convert::TryFrom;
use std::str::{self, FromStr};

use crate::dialect::{DayMatching, Dialect, Layout, Strictness, WeekdayNumbering};
use crate::error::{Error, ErrorKind};
use crate::schedule::{Schedule, ScheduleFields};
use crate::specifier::*;
use crate::time_unit::*;

impl TryFrom<Cow<'_, str>> for Schedule {
    type Error = Error;

    /// Parses `expression` with [`Dialect::default`].
    fn try_from(expression: Cow<'_, str>) -> Result<Self, Self::Error> {
        Dialect::default().parse(&expression)
    }
}

impl TryFrom<String> for Schedule {
    type Error = Error;

    /// Parses `expression` with [`Dialect::default`].
    fn try_from(expression: String) -> Result<Self, Self::Error> {
        Dialect::default().parse(&expression)
    }
}

impl TryFrom<&str> for Schedule {
    type Error = Error;

    /// Parses `expression` with [`Dialect::default`].
    fn try_from(expression: &str) -> Result<Self, Self::Error> {
        Dialect::default().parse(expression)
    }
}

impl FromStr for Schedule {
    type Err = Error;

    /// Parses `expression` with [`Dialect::default`].
    fn from_str(expression: &str) -> Result<Self, Self::Err> {
        Dialect::default().parse(expression)
    }
}

/// Reads `expression` with the conventions of `dialect`.
pub(crate) fn parse(dialect: &Dialect, expression: &str) -> Result<ScheduleFields, Error> {
    if expression.trim() == "@reboot" {
        return Err(ErrorKind::Expression(
            "@reboot runs a command at startup and names no times, so it is not a schedule"
                .to_string(),
        )
        .into());
    }
    if expression.trim_start().starts_with('@') && dialect.strictness() == Strictness::Quartz {
        return Err(ErrorKind::Expression(
            "Quartz does not accept shortcuts such as '@daily'".to_string(),
        )
        .into());
    }
    if expression.trim_start().starts_with('@') {
        return shorthand
            .parse(expression)
            .map_err(|parse_error| ErrorKind::Expression(format!("{parse_error}")).into());
    }
    // Checking for the end before each field spares a failed attempt to read
    // one more field after the last.
    let (fields, _): (Vec<Field>, _) = repeat_till(1.., field, eof)
        .parse(expression)
        .map_err(|parse_error| Error::from(ErrorKind::Expression(format!("{parse_error}"))))?;
    let layout = dialect.layout(fields.len())?;
    check_strict_syntax(dialect.strictness(), &fields, layout)?;
    // The day-of-month field comes third after any seconds field, and the
    // day-of-week field fifth.
    let first = usize::from(layout.seconds);
    let either_day_field = dialect.day_matching() == DayMatching::Either
        && fields[first + 2].restricts_days()
        && fields[first + 4].restricts_days();
    let mut fields = fields.into_iter();
    let mut next = || {
        fields
            .next()
            .expect("the layout matches the number of fields")
    };

    let seconds = if layout.seconds {
        Seconds::from_field(next())?
    } else {
        Seconds::from_ordinal(0)
    };
    let minutes = Minutes::from_field(next())?;
    let hours = Hours::from_field(next())?;
    let days_of_month = DaysOfMonth::from_field(next())?;
    let months = Months::from_field(next())?;
    let days_of_week = match dialect.weekday_numbering() {
        WeekdayNumbering::SundayIsZero => {
            DaysOfWeekSundayZero::from_field(next())?.into_days_of_week()
        }
        WeekdayNumbering::SundayIsOne => DaysOfWeek::from_field(next())?,
    };
    let years = if layout.years {
        Years::from_field(next())?
    } else {
        Years::all()
    };
    let mut schedule_fields = ScheduleFields::new(
        seconds,
        minutes,
        hours,
        days_of_month,
        months,
        days_of_week,
        years,
    );
    schedule_fields.either_day_field = either_day_field;
    Ok(schedule_fields)
}

/// Rejects syntax that the implementation a strict dialect follows doesn't
/// accept. Lenient dialects accept everything the grammar does.
fn check_strict_syntax(
    strictness: Strictness,
    fields: &[Field],
    layout: Layout,
) -> Result<(), Error> {
    let implementation = match strictness {
        Strictness::Lenient => return Ok(()),
        Strictness::Crontab => "a crontab",
        Strictness::Quartz => "Quartz",
    };
    let error = |message: String| Err(ErrorKind::Expression(message).into());

    for field in fields {
        for root_specifier in &field.specifiers {
            for name in root_specifier.names() {
                if name.len() != 3 {
                    return error(format!(
                        "{implementation} accepts only three-letter names, such as 'mon' or \
                         'jan'; found '{name}'"
                    ));
                }
            }
            match root_specifier {
                RootSpecifier::Period(Specifier::Point(_), _)
                    if strictness == Strictness::Crontab =>
                {
                    return error(
                        "a crontab does not accept a step after a single value, as in '5/10'; \
                         use a range, as in '5-59/10'"
                            .to_string(),
                    );
                }
                _ if root_specifier.has_any() && strictness == Strictness::Crontab => {
                    return error("a crontab does not accept '?'; use '*'".to_string());
                }
                _ => {}
            }
        }
    }

    if strictness == Strictness::Quartz {
        let is_lone_any = |field: &Field| {
            matches!(
                field.specifiers.as_slice(),
                [RootSpecifier::Specifier(Specifier::Any)]
            )
        };
        let any_with_others = fields.iter().any(|field| {
            !is_lone_any(field) && field.specifiers.iter().any(RootSpecifier::has_any)
        });
        if any_with_others {
            return error("Quartz accepts '?' only on its own in a field".to_string());
        }
        // The day-of-month field comes third after any seconds field, and the
        // day-of-week field fifth.
        let first = usize::from(layout.seconds);
        let day_of_month = is_lone_any(&fields[first + 2]);
        let day_of_week = is_lone_any(&fields[first + 4]);
        if day_of_month == day_of_week {
            return error(
                "Quartz requires '?' in exactly one of the day-of-month and day-of-week \
                 fields, as in '0 0 12 * * ?' or '0 0 12 ? * MON-FRI'"
                    .to_string(),
            );
        }
    }
    Ok(())
}

#[derive(Debug, PartialEq)]
pub struct Field {
    pub specifiers: Vec<RootSpecifier>,
}

impl Field {
    /// Whether this day field restricts the days, for combining the two day
    /// fields. As in cronie, a field that starts with `*` or `?` doesn't,
    /// even when a step or other values follow, as in `*/2`.
    fn restricts_days(&self) -> bool {
        let starts_unrestricted = match self.specifiers.first() {
            Some(RootSpecifier::Specifier(specifier) | RootSpecifier::Period(specifier, _)) => {
                matches!(specifier, Specifier::All | Specifier::Any)
            }
            _ => false,
        };
        !starts_unrestricted
    }
}

trait FromField
where
    Self: Sized,
{
    fn from_field(field: Field) -> Result<Self, Error>;
}

impl<T> FromField for T
where
    T: TimeUnitField,
{
    fn from_field(field: Field) -> Result<T, Error> {
        if let [RootSpecifier::Specifier(specifier)] = field.specifiers.as_slice() {
            if *specifier == Specifier::All || (*specifier == Specifier::Any && T::accepts_any()) {
                return Ok(T::all());
            }
        }
        let mut ordinals = Vec::new();
        for specifier in field.specifiers {
            for ordinal in T::ordinals_from_root_specifier(&specifier)? {
                ordinals.push(T::validate_ordinal(ordinal)?);
            }
        }
        Ok(T::from_ordinals(ordinals))
    }
}

fn ordinal(i: &mut &str) -> winnow::Result<u32> {
    delimited(multispace0, digit1, multispace0)
        .try_map(u32::from_str)
        .parse_next(i)
}

fn name(i: &mut &str) -> winnow::Result<String> {
    delimited(multispace0, alpha1, multispace0)
        .map(ToOwned::to_owned)
        .parse_next(i)
}

fn point(i: &mut &str) -> winnow::Result<Specifier> {
    ordinal.map(Specifier::Point).parse_next(i)
}

fn named_point(i: &mut &str) -> winnow::Result<RootSpecifier> {
    name.map(RootSpecifier::NamedPoint).parse_next(i)
}

fn period(i: &mut &str) -> winnow::Result<RootSpecifier> {
    separated_pair(specifier, "/", ordinal)
        .map(|(start, step)| RootSpecifier::Period(start, step))
        .parse_next(i)
}

fn range(i: &mut &str) -> winnow::Result<Specifier> {
    separated_pair(ordinal, "-", ordinal)
        .map(|(start, end)| Specifier::Range(start, end))
        .parse_next(i)
}

fn named_range(i: &mut &str) -> winnow::Result<Specifier> {
    separated_pair(name, "-", name)
        .map(|(start, end)| Specifier::NamedRange(start, end))
        .parse_next(i)
}

fn all(i: &mut &str) -> winnow::Result<Specifier> {
    "*".map(|_| Specifier::All).parse_next(i)
}

fn any(i: &mut &str) -> winnow::Result<Specifier> {
    "?".map(|_| Specifier::Any).parse_next(i)
}

fn specifier(i: &mut &str) -> winnow::Result<Specifier> {
    alt((any, all, range, point, named_range)).parse_next(i)
}

fn root_specifier(i: &mut &str) -> winnow::Result<RootSpecifier> {
    alt((period, specifier.map(RootSpecifier::from), named_point)).parse_next(i)
}

fn root_specifier_list(i: &mut &str) -> winnow::Result<Vec<RootSpecifier>> {
    let list = separated(1.., root_specifier, ",");
    let single_item = root_specifier.map(|spec| vec![spec]);
    delimited(multispace0, alt((list, single_item)), multispace0).parse_next(i)
}

/// One field of an expression. Whether `?` is allowed depends on which field
/// this turns out to be, so it is checked when the field is converted.
fn field(i: &mut &str) -> winnow::Result<Field> {
    let specifiers = root_specifier_list.parse_next(i)?;
    Ok(Field { specifiers })
}

fn shorthand_yearly(i: &mut &str) -> winnow::Result<ScheduleFields> {
    alt(("@yearly", "@annually")).parse_next(i)?;
    let fields = ScheduleFields::new(
        Seconds::from_ordinal(0),
        Minutes::from_ordinal(0),
        Hours::from_ordinal(0),
        DaysOfMonth::from_ordinal(1),
        Months::from_ordinal(1),
        DaysOfWeek::all(),
        Years::all(),
    );
    Ok(fields)
}

fn shorthand_monthly(i: &mut &str) -> winnow::Result<ScheduleFields> {
    "@monthly".parse_next(i)?;
    let fields = ScheduleFields::new(
        Seconds::from_ordinal(0),
        Minutes::from_ordinal(0),
        Hours::from_ordinal(0),
        DaysOfMonth::from_ordinal(1),
        Months::all(),
        DaysOfWeek::all(),
        Years::all(),
    );
    Ok(fields)
}

fn shorthand_weekly(i: &mut &str) -> winnow::Result<ScheduleFields> {
    "@weekly".parse_next(i)?;
    let fields = ScheduleFields::new(
        Seconds::from_ordinal(0),
        Minutes::from_ordinal(0),
        Hours::from_ordinal(0),
        DaysOfMonth::all(),
        Months::all(),
        DaysOfWeek::from_ordinal(1),
        Years::all(),
    );
    Ok(fields)
}

fn shorthand_daily(i: &mut &str) -> winnow::Result<ScheduleFields> {
    alt(("@daily", "@midnight")).parse_next(i)?;
    let fields = ScheduleFields::new(
        Seconds::from_ordinal(0),
        Minutes::from_ordinal(0),
        Hours::from_ordinal(0),
        DaysOfMonth::all(),
        Months::all(),
        DaysOfWeek::all(),
        Years::all(),
    );
    Ok(fields)
}

fn shorthand_hourly(i: &mut &str) -> winnow::Result<ScheduleFields> {
    "@hourly".parse_next(i)?;
    let fields = ScheduleFields::new(
        Seconds::from_ordinal(0),
        Minutes::from_ordinal(0),
        Hours::all(),
        DaysOfMonth::all(),
        Months::all(),
        DaysOfWeek::all(),
        Years::all(),
    );
    Ok(fields)
}

fn shorthand(i: &mut &str) -> winnow::Result<ScheduleFields> {
    let keywords = alt((
        shorthand_yearly,
        shorthand_monthly,
        shorthand_weekly,
        shorthand_daily,
        shorthand_hourly,
    ));
    delimited(multispace0, keywords, multispace0).parse_next(i)
}

#[cfg(test)]
mod test {
    use super::*;

    /// Most of these tests use expressions with a seconds field, read
    /// leniently.
    fn parse_quartz(expression: &str) -> Result<ScheduleFields, Error> {
        parse(&Dialect::lenient_quartz(), expression)
    }

    #[test]
    fn test_nom_valid_number() {
        let expression = "1997";
        point.parse(expression).unwrap();
    }

    #[test]
    fn test_nom_invalid_point() {
        let expression = "a";
        assert!(point.parse(expression).is_err());
    }

    #[test]
    fn test_nom_valid_named_point() {
        let expression = "WED";
        named_point.parse(expression).unwrap();
    }

    #[test]
    fn test_nom_invalid_named_point() {
        let expression = "8";
        assert!(named_point.parse(expression).is_err());
    }

    #[test]
    fn test_nom_valid_period() {
        let expression = "1/2";
        period.parse(expression).unwrap();
    }

    #[test]
    fn test_nom_invalid_period() {
        let expression = "Wed/4";
        assert!(period.parse(expression).is_err());
    }

    #[test]
    fn test_nom_valid_number_list() {
        let expression = "1,2";
        field.parse(expression).unwrap();
    }

    #[test]
    fn test_nom_invalid_number_list() {
        let expression = ",1,2";
        assert!(field.parse(expression).is_err());
    }

    #[test]
    fn question_mark_is_only_accepted_in_day_fields() {
        for valid in [
            "0 0 0 ? * *",
            "0 0 0 * * ?",
            "0 0 0 ?/2 * ?",
            "0 0 0 ? * ? *",
        ] {
            assert!(parse_quartz(valid).is_ok(), "{valid}");
        }
        for invalid in [
            "? 0 0 * * *",
            "0 ? 0 * * *",
            "0 0 ? * * *",
            "0 0 0 * ? *",
            "0 0 0 * * * ?",
            "?/2 0 0 * * *",
        ] {
            assert!(parse_quartz(invalid).is_err(), "{invalid}");
        }
    }

    #[test]
    fn test_nom_valid_range_field() {
        let expression = "1-4";
        range.parse(expression).unwrap();
    }

    #[test]
    fn test_nom_valid_period_all() {
        let expression = "*/2";
        period.parse(expression).unwrap();
    }

    #[test]
    fn test_nom_valid_period_range() {
        let expression = "10-20/2";
        period.parse(expression).unwrap();
    }

    #[test]
    fn test_nom_valid_period_named_range() {
        let expression = "Mon-Thurs/2";
        period.parse(expression).unwrap();

        let expression = "February-November/2";
        period.parse(expression).unwrap();
    }

    #[test]
    fn test_nom_valid_period_point() {
        let expression = "10/2";
        period.parse(expression).unwrap();
    }

    #[test]
    fn test_nom_invalid_period_named_point() {
        let expression = "Tues/2";
        assert!(period.parse(expression).is_err());

        let expression = "February/2";
        assert!(period.parse(expression).is_err());
    }

    #[test]
    fn test_nom_invalid_period_specifier_range() {
        let expression = "10-12/*";
        assert!(period.parse(expression).is_err());
    }

    #[test]
    fn test_nom_valid_period_any() {
        // Whether `?` is allowed depends on the field; see
        // `question_mark_is_only_accepted_in_day_fields`.
        let expression = "?/2";
        period.parse(expression).unwrap();
    }

    #[test]
    fn test_nom_invalid_range_field() {
        let expression = "-4";
        assert!(range.parse(expression).is_err());
    }

    #[test]
    fn test_nom_valid_named_range_field() {
        let expression = "TUES-THURS";
        named_range.parse(expression).unwrap();
    }

    #[test]
    fn test_nom_invalid_named_range_field() {
        let expression = "3-THURS";
        assert!(named_range.parse(expression).is_err());
    }

    #[test]
    fn test_nom_valid_schedule() {
        let expression = "* * * * * *";
        parse_quartz(expression).unwrap();
    }

    #[test]
    fn test_nom_invalid_schedule() {
        let expression = "* * * *";
        assert!(parse_quartz(expression).is_err());
    }

    #[test]
    fn test_nom_valid_seconds_list() {
        let expression = "0,20,40 * * * * *";
        parse_quartz(expression).unwrap();
    }

    #[test]
    fn test_nom_valid_seconds_range() {
        let expression = "0-40 * * * * *";
        parse_quartz(expression).unwrap();
    }

    #[test]
    fn test_nom_valid_seconds_mix() {
        let expression = "0-5,58 * * * * *";
        parse_quartz(expression).unwrap();
    }

    #[test]
    fn test_nom_invalid_seconds_range() {
        let expression = "0-65 * * * * *";
        assert!(parse_quartz(expression).is_err());
    }

    #[test]
    fn test_nom_invalid_seconds_list() {
        let expression = "103,12 * * * * *";
        assert!(parse_quartz(expression).is_err());
    }

    #[test]
    fn test_nom_invalid_seconds_mix() {
        let expression = "0-5,102 * * * * *";
        assert!(parse_quartz(expression).is_err());
    }

    #[test]
    fn test_nom_valid_days_of_week_list() {
        let expression = "* * * * * MON,WED,FRI";
        parse_quartz(expression).unwrap();
    }

    #[test]
    fn test_nom_invalid_days_of_week_list() {
        let expression = "* * * * * MON,TURTLE";
        assert!(parse_quartz(expression).is_err());
    }

    #[test]
    fn test_nom_valid_days_of_week_range() {
        let expression = "* * * * * MON-FRI";
        parse_quartz(expression).unwrap();
    }

    #[test]
    fn test_nom_invalid_days_of_week_range() {
        let expression = "* * * * * BEAR-OWL";
        assert!(parse_quartz(expression).is_err());
    }

    #[test]
    fn test_nom_invalid_period_with_range_specifier() {
        let expression = "10-12/10-12 * * * * ?";
        assert!(parse_quartz(expression).is_err());
    }

    #[test]
    fn test_nom_valid_days_of_month_any() {
        let expression = "* * * ? * *";
        parse_quartz(expression).unwrap();
    }

    #[test]
    fn test_nom_valid_days_of_week_any() {
        let expression = "* * * * * ?";
        parse_quartz(expression).unwrap();
    }

    #[test]
    fn test_nom_valid_days_of_month_any_days_of_week_specific() {
        let expression = "* * * ? * Mon,Thu";
        parse_quartz(expression).unwrap();
    }

    #[test]
    fn test_nom_valid_days_of_week_any_days_of_month_specific() {
        let expression = "* * * 1,2 * ?";
        parse_quartz(expression).unwrap();
    }

    #[test]
    fn test_nom_valid_dom_and_dow_any() {
        let expression = "* * * ? * ?";
        parse_quartz(expression).unwrap();
    }

    #[test]
    fn test_nom_invalid_other_fields_any() {
        let expression = "? * * * * *";
        assert!(parse_quartz(expression).is_err());

        let expression = "* ? * * * *";
        assert!(parse_quartz(expression).is_err());

        let expression = "* * ? * * *";
        assert!(parse_quartz(expression).is_err());

        let expression = "* * * * ? *";
        assert!(parse_quartz(expression).is_err());
    }

    #[test]
    fn test_nom_invalid_trailing_characters() {
        let expression = "* * * * * *foo *";
        assert!(parse_quartz(expression).is_err());

        let expression = "* * * * * * * foo";
        assert!(parse_quartz(expression).is_err());
    }

    /// Issue #86
    #[test]
    fn shorthand_must_match_whole_input() {
        let expression = "@dailyBla";
        assert!(parse_quartz(expression).is_err());
        let expression = " @dailyBla ";
        assert!(parse_quartz(expression).is_err());
    }

    #[test]
    fn test_try_from_cow_str_owned() {
        let expression = Cow::Owned(String::from("* * ? * ?"));
        Schedule::try_from(expression).unwrap();
    }

    #[test]
    fn test_try_from_cow_str_borrowed() {
        let expression = Cow::Borrowed("* * ? * ?");
        Schedule::try_from(expression).unwrap();
    }

    #[test]
    fn test_try_from_string() {
        let expression = String::from("* * ? * ?");
        Schedule::try_from(expression).unwrap();
    }

    #[test]
    fn test_try_from_str() {
        let expression = "* * ? * ?";
        Schedule::try_from(expression).unwrap();
    }

    #[test]
    fn test_from_str() {
        let expression = "* * ? * ?";
        Schedule::from_str(expression).unwrap();
    }

    /// Issue #59
    #[test]
    fn test_reject_invalid_interval() {
        for invalid_expression in [
            "1-5/61 * * * * *",
            "*/61 2 3 4 5 6",
            "* */61 * * * *",
            "* * */25 * * *",
            "* * * */32 * *",
            "* * * * */13 *",
            "1,2,3/60 * * * * *",
            "0 0 0 1 1 ? 2020-2040/3001",
        ] {
            assert!(parse_quartz(invalid_expression).is_err());
        }

        for valid_expression in [
            "1-5/59 * * * * *",
            "*/10 2 3 4 5 6",
            "* */30 * * * *",
            "* * */23 * * *",
            "* * * */30 * *",
            "* * * * */10 *",
            "1,2,3/5 * * * * *",
            "0 0 0 1 1 ? 2020-2040/10",
        ] {
            assert!(parse_quartz(valid_expression).is_ok());
        }
    }
}
