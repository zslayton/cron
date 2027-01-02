use winnow::ascii::{alpha1, digit1, multispace0, multispace1, Caseless};
use winnow::combinator::{
    alt, delimited, eof, fail, preceded, repeat_till, separated, separated_pair,
};
use winnow::error::{ContextError, StrContext, StrContextValue};
use winnow::prelude::*;
use winnow::token::take_while;

use std::borrow::Cow;
use std::convert::TryFrom;
use std::str::{self, FromStr};

use crate::dialect::{DayMatching, Dialect, Layout, Strictness, WeekdayNumbering};
use crate::error::{Error, ErrorKind};
use crate::month_days::MonthDays;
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
    let (mut fields, fixed_times) = read_fields(dialect, expression)?;
    fields.clock_changes = dialect.clock_changes(fixed_times);
    Ok(fields)
}

/// Reads the fields of `expression`, and whether it is for fixed times of
/// day: whether none of its seconds, minute and hour fields starts with `*`,
/// as cronie decides.
fn read_fields(dialect: &Dialect, expression: &str) -> Result<(ScheduleFields, bool), Error> {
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
        let fields = shorthand
            .parse(expression)
            .map_err(|parse_error| Error::from(ErrorKind::Expression(format!("{parse_error}"))))?;
        // cronie reads `@hourly` as `0 * * * *`, whose hour field is `*`.
        let fixed_times = expression.trim() != "@hourly";
        return Ok((fields, fixed_times));
    }
    // Checking for the end before each field spares a failed attempt to read
    // one more field after the last.
    let (fields, _): (Vec<Field>, _) = preceded(multispace0, repeat_till(1.., separate_field, eof))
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
    // The seconds field, if any, the minute field and the hour field.
    let fixed_times = !fields[..first + 2].iter().any(Field::starts_with_star);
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
    let mut month_days = MonthDays::default();
    let (day_of_month_field, days) = take_month_days(next());
    for day in days {
        add_day_of_month(&mut month_days, day)?;
    }
    let days_of_month = DaysOfMonth::from_field(day_of_month_field)?;
    let months = Months::from_field(next())?;
    let (mut day_of_week_field, days) = take_month_days(next());
    for day in days {
        if let Some(saturday) = add_day_of_week(&mut month_days, day, dialect)? {
            day_of_week_field.specifiers.push(saturday);
        }
    }
    let days_of_week = match dialect.weekday_numbering() {
        WeekdayNumbering::SundayIsZero => {
            DaysOfWeekSundayZero::from_field(day_of_week_field)?.into_days_of_week()
        }
        WeekdayNumbering::SundayIsOne => DaysOfWeek::from_field(day_of_week_field)?,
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
    schedule_fields.month_days = month_days;
    Ok((schedule_fields, fixed_times))
}

/// Takes the days that depend on the month, such as `L`, out of a day field,
/// leaving its other values.
fn take_month_days(field: Field) -> (Field, Vec<MonthDay>) {
    let mut days = Vec::new();
    let mut specifiers = Vec::new();
    for specifier in field.specifiers {
        match specifier {
            RootSpecifier::MonthDay(day) => days.push(day),
            other => specifiers.push(other),
        }
    }
    (Field { specifiers }, days)
}

fn expression_error<T>(message: String) -> Result<T, Error> {
    Err(ErrorKind::Expression(message).into())
}

/// Adds a day from the day-of-month field.
fn add_day_of_month(month_days: &mut MonthDays, day: MonthDay) -> Result<(), Error> {
    match day {
        MonthDay::Last => month_days.add_before_last(0),
        MonthDay::BeforeLast(days @ 0..=30) => month_days.add_before_last(days),
        MonthDay::BeforeLast(days) => {
            return expression_error(format!(
                "'L-{days}' must count at most 30 days back from the last day of the month"
            ))
        }
        MonthDay::LastWeekday => month_days.add_nearest_weekday(0),
        MonthDay::NearestWeekday(day @ 1..=31) => month_days.add_nearest_weekday(day),
        MonthDay::NearestWeekday(day) => {
            return expression_error(format!("'{day}W' must name a day from 1 to 31"))
        }
        MonthDay::LastOf(_) | MonthDay::Nth(..) => {
            return expression_error(format!("'{}' belongs in the day-of-week field", day.text()))
        }
    }
    Ok(())
}

/// Adds a day from the day-of-week field. Returns the specifier to read in
/// its place when the day is a plain day of the week: Saturday, for `L` on
/// its own in Quartz.
fn add_day_of_week(
    month_days: &mut MonthDays,
    day: MonthDay,
    dialect: &Dialect,
) -> Result<Option<RootSpecifier>, Error> {
    let (weekday, nth) = match &day {
        MonthDay::Last if dialect.strictness() == Strictness::Quartz => {
            return Ok(Some(RootSpecifier::NamedPoint("sat".to_string())))
        }
        MonthDay::Last => {
            return expression_error(
                "the day-of-week field accepts 'L' only after a day, as in '5L' for the \
                 last Friday of the month"
                    .to_string(),
            )
        }
        MonthDay::LastOf(weekday) => (weekday, None),
        MonthDay::Nth(weekday, nth) => (weekday, Some(*nth)),
        MonthDay::BeforeLast(_) | MonthDay::LastWeekday | MonthDay::NearestWeekday(_) => {
            return expression_error(format!(
                "'{}' belongs in the day-of-month field",
                day.text()
            ))
        }
    };
    // Days of the week are stored with Sunday as 1.
    let weekday = match (weekday, dialect.weekday_numbering()) {
        (Weekday::Name(name), WeekdayNumbering::SundayIsOne) => {
            DaysOfWeek::ordinal_from_name(name)?
        }
        // Looked up in the dialect's numbering, so that an unknown name's
        // error gives the numbers this dialect accepts. See below for the
        // conversion.
        (Weekday::Name(name), WeekdayNumbering::SundayIsZero) => {
            DaysOfWeekSundayZero::ordinal_from_name(name)? % 7 + 1
        }
        // `% 7` makes Sunday 0 whether written as 0 or 7, and `+ 1` moves
        // every day up one, to Sunday as 1.
        (Weekday::Number(number @ 0..=7), WeekdayNumbering::SundayIsZero) => number % 7 + 1,
        (Weekday::Number(number @ 1..=7), WeekdayNumbering::SundayIsOne) => *number,
        (Weekday::Number(_), WeekdayNumbering::SundayIsZero) => {
            return expression_error(format!(
                "'{}' must name a day of the week from 0 to 7",
                day.text()
            ))
        }
        (Weekday::Number(_), WeekdayNumbering::SundayIsOne) => {
            return expression_error(format!(
                "'{}' must name a day of the week from 1 to 7",
                day.text()
            ))
        }
    };
    match nth {
        None => month_days.add_last_of(weekday),
        Some(nth @ 1..=5) => month_days.add_nth(weekday, nth),
        Some(_) => {
            return expression_error(format!(
                "'{}' must count from 1 to 5, since a month has at most five of each day",
                day.text()
            ))
        }
    }
    Ok(None)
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
                RootSpecifier::MonthDay(day) if strictness == Strictness::Crontab => {
                    return error(format!(
                        "a crontab does not accept '{}': cronie has no days that depend on \
                         the month",
                        day.text()
                    ));
                }
                RootSpecifier::MonthDay(day) if field.specifiers.len() > 1 => {
                    return error(format!(
                        "Quartz accepts '{}' only on its own in a field",
                        day.text()
                    ));
                }
                _ if root_specifier.has_any() && strictness == Strictness::Crontab => {
                    return error("a crontab does not accept '?'; use '*'".to_string());
                }
                RootSpecifier::Specifier(Specifier::NamedRange(start, end))
                | RootSpecifier::Period(Specifier::NamedRange(start, end), _)
                    if root_specifier.mixes_numbers_and_names()
                        && strictness == Strictness::Quartz =>
                {
                    return error(format!(
                        "Quartz does not accept a range that joins a number and a name, as in \
                         '{start}-{end}'; use names or numbers at both ends"
                    ));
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
    /// Whether this field starts with `*` or `?`, even when a step or other
    /// values follow, as in `*/2` or `*,5`.
    fn starts_with_star(&self) -> bool {
        match self.specifiers.first() {
            Some(RootSpecifier::Specifier(specifier) | RootSpecifier::Period(specifier, _)) => {
                matches!(specifier, Specifier::All | Specifier::Any)
            }
            _ => false,
        }
    }

    /// Whether this day field restricts the days, for combining the two day
    /// fields. As in cronie, a field that starts with `*` or `?` doesn't,
    /// even when a step or other values follow, as in `*/2`.
    fn restricts_days(&self) -> bool {
        !self.starts_with_star()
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
    digit1.try_map(u32::from_str).parse_next(i)
}

fn name(i: &mut &str) -> winnow::Result<String> {
    alpha1.map(ToOwned::to_owned).parse_next(i)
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

fn range_end(i: &mut &str) -> winnow::Result<RangeEnd> {
    alt((ordinal.map(RangeEnd::Ordinal), name.map(RangeEnd::Name))).parse_next(i)
}

/// A range with a name at one end or both, such as `mon-fri` or `1-fri`.
/// Two numbers are read by `range`.
fn named_range(i: &mut &str) -> winnow::Result<Specifier> {
    separated_pair(range_end, "-", range_end)
        .verify(|(start, end)| {
            matches!(start, RangeEnd::Name(_)) || matches!(end, RangeEnd::Name(_))
        })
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
    alt((any, all, range, named_range, point)).parse_next(i)
}

fn root_specifier(i: &mut &str) -> winnow::Result<RootSpecifier> {
    alt((
        month_day.map(RootSpecifier::MonthDay),
        period,
        specifier.map(RootSpecifier::from),
        named_point,
    ))
    .parse_next(i)
}

/// A day that depends on the month: `L`, `L-3`, `LW`, `15W`, `5L`, `FRIL`,
/// `5#3` or `FRI#3`. `L` and `W` can be lowercase, as in Quartz, which reads
/// expressions in uppercase.
fn month_day(i: &mut &str) -> winnow::Result<MonthDay> {
    // A weekday name followed by `L` is three letters, as in Quartz, so that
    // a name such as `jul` is never read as `ju` and `L`.
    let three_letters = take_while(3, |c: char| c.is_ascii_alphabetic());
    alt((
        (Caseless("L-"), ordinal).map(|(_, days)| MonthDay::BeforeLast(days)),
        Caseless("LW").map(|_| MonthDay::LastWeekday),
        Caseless("L").map(|_| MonthDay::Last),
        (ordinal, Caseless("W")).map(|(day, _)| MonthDay::NearestWeekday(day)),
        (ordinal, Caseless("L")).map(|(day, _)| MonthDay::LastOf(Weekday::Number(day))),
        (ordinal, "#", ordinal).map(|(day, _, nth)| MonthDay::Nth(Weekday::Number(day), nth)),
        (three_letters, Caseless("L"))
            .map(|(name, _): (&str, _)| MonthDay::LastOf(Weekday::Name(name.to_owned()))),
        (name, "#", ordinal).map(|(name, _, nth)| MonthDay::Nth(Weekday::Name(name), nth)),
    ))
    .parse_next(i)
}

fn root_specifier_list(i: &mut &str) -> winnow::Result<Vec<RootSpecifier>> {
    let list = separated(1.., root_specifier, ",");
    let single_item = root_specifier.map(|spec| vec![spec]);
    alt((list, single_item)).parse_next(i)
}

/// One field of an expression. Whether `?` is allowed depends on which field
/// this turns out to be, so it is checked when the field is converted.
fn field(i: &mut &str) -> winnow::Result<Field> {
    let specifiers = root_specifier_list.parse_next(i)?;
    Ok(Field { specifiers })
}

/// A field, and the whitespace that ends it unless it ends the expression.
/// Fields are separated by whitespace and contain none, as in every cron
/// implementation: `0 12 * *1` is not `0 12 * * 1`, and `MON - FRI` is not
/// `MON-FRI`.
fn separate_field(i: &mut &str) -> winnow::Result<Field> {
    fn continues_after_whitespace(rest: &str) -> bool {
        let trimmed = rest.trim_start_matches(|c: char| c.is_ascii_whitespace());
        trimmed.len() < rest.len() && trimmed.starts_with(|c: char| c.is_ascii_alphanumeric())
    }

    let field = field.parse_next(i)?;
    if i.is_empty() {
        return Ok(field);
    }
    let separated = multispace1::<_, ContextError>.parse_next(i).is_ok();
    let separator_next = i.starts_with([',', '-', '/']);
    if separated && !separator_next {
        return Ok(field);
    }
    let problem = if separated {
        // As in `1 ,15`: whitespace before a separator.
        "no whitespace inside a field"
    } else if separator_next && continues_after_whitespace(&i[1..]) {
        // As in `1, 15`: whitespace after a separator, then a number or
        // name that would complete it.
        "no whitespace inside a field"
    } else if i.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '*' || c == '?') {
        // As in `*1`: text that could start another field.
        "whitespace between fields"
    } else {
        // Anything else, such as the `-` of an unfinished range, is a
        // mistake in this field, which the generic error describes better.
        return fail.parse_next(i);
    };
    fail.context(StrContext::Expected(StrContextValue::Description(problem)))
        .parse_next(i)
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

    /// Reads `expression` with the default syntax, with an optional seconds
    /// field first and an optional year field last.
    fn parse_with_seconds(expression: &str) -> Result<ScheduleFields, Error> {
        parse(&Dialect::default_with_seconds(), expression)
    }

    /// Asserts that `rule` reads each of `accepted` in full, and none of
    /// `rejected`.
    #[track_caller]
    fn assert_rule<O>(
        mut rule: impl FnMut(&mut &str) -> winnow::Result<O>,
        accepted: &[&str],
        rejected: &[&str],
    ) {
        for input in accepted {
            assert!(rule.parse(input).is_ok(), "{input:?} should be accepted");
        }
        for input in rejected {
            assert!(rule.parse(input).is_err(), "{input:?} should be rejected");
        }
    }

    /// Asserts that each of `accepted` parses as a whole expression, and none
    /// of `rejected`.
    #[track_caller]
    fn assert_expressions(accepted: &[&str], rejected: &[&str]) {
        for expression in accepted {
            if let Err(error) = parse_with_seconds(expression) {
                panic!("{expression:?} should be accepted: {error}");
            }
        }
        for expression in rejected {
            assert!(
                parse_with_seconds(expression).is_err(),
                "{expression:?} should be rejected"
            );
        }
    }

    #[test]
    fn points_are_numbers() {
        assert_rule(point, &["0", "1997"], &["a", "-4", ""]);
    }

    #[test]
    fn named_points_are_names() {
        assert_rule(named_point, &["WED", "jan"], &["8"]);
    }

    #[test]
    fn ranges_join_numbers_or_names() {
        assert_rule(range, &["1-4"], &["-4", "1-", "MON-FRI"]);
        assert_rule(
            named_range,
            &["TUES-THURS", "Jan-Mar", "3-THURS", "Jan-6"],
            &["1-4", "MON-", "-FRI"],
        );
    }

    #[test]
    fn periods_step_through_a_star_a_range_or_a_starting_point() {
        assert_rule(
            period,
            &[
                "*/2",
                "10-20/2",
                "Mon-Thurs/2",
                "February-November/2",
                "1/2",
                "10/2",
                // Whether `?` is allowed depends on the field; see
                // `question_mark_is_only_accepted_in_day_fields`.
                "?/2",
            ],
            // A step after a single name, and a step that is not a number.
            &["Wed/4", "February/2", "10-12/*"],
        );
    }

    #[test]
    fn fields_are_lists_separated_by_commas() {
        assert_rule(field, &["1,2", "1-5,58", "*"], &[",1,2", "1,", "1,,2"]);
    }

    #[test]
    fn question_mark_is_only_accepted_in_day_fields() {
        assert_expressions(
            &[
                "0 0 0 ? * *",
                "0 0 0 * * ?",
                "0 0 0 ? * ?",
                "0 0 0 ?/2 * ?",
                "0 0 0 ? * ? *",
            ],
            &[
                "? 0 0 * * *",
                "0 ? 0 * * *",
                "0 0 ? * * *",
                "0 0 0 * ? *",
                "0 0 0 * * * ?",
                "?/2 0 0 * * *",
            ],
        );
    }

    #[test]
    fn values_must_be_in_their_field() {
        assert_expressions(
            &["0,20,40 * * * * *", "0-40 * * * * *", "0-5,58 * * * * *"],
            &["0-65 * * * * *", "103,12 * * * * *", "0-5,102 * * * * *"],
        );
    }

    #[test]
    fn names_must_be_known() {
        assert_expressions(
            &["* * * * * MON,WED,FRI", "* * * * * MON-FRI"],
            &["* * * * * MON,TURTLE", "* * * * * BEAR-OWL"],
        );
    }

    #[test]
    fn steps_must_be_numbers_no_larger_than_the_field() {
        // Regression test for #59.
        assert_expressions(
            &[
                "1-5/59 * * * * *",
                "*/10 2 3 4 5 6",
                "* */30 * * * *",
                "* * */23 * * *",
                "* * * */30 * *",
                "* * * * */10 *",
                "1,2,3/5 * * * * *",
                "0 0 0 1 1 ? 2020-2040/10",
            ],
            &[
                "1-5/61 * * * * *",
                "*/61 2 3 4 5 6",
                "* */61 * * * *",
                "* * */25 * * *",
                "* * * */32 * *",
                "* * * * */13 *",
                "1,2,3/60 * * * * *",
                "0 0 0 1 1 ? 2020-2040/3001",
                "10-12/10-12 * * * * *",
            ],
        );
    }

    #[test]
    fn expressions_must_not_have_trailing_characters() {
        // Regression test for #86, for shortcuts.
        assert_expressions(
            &["@daily", " @daily "],
            &[
                "* * * * * *foo *",
                "* * * * * * * foo",
                "@dailyBla",
                " @dailyBla ",
            ],
        );
    }

    #[test]
    fn schedules_can_be_made_from_any_kind_of_string() {
        let expression = "* * ? * ?";
        let expected = Schedule::from_str(expression).unwrap();
        for schedule in [
            Schedule::try_from(expression).unwrap(),
            Schedule::try_from(String::from(expression)).unwrap(),
            Schedule::try_from(Cow::Borrowed(expression)).unwrap(),
            Schedule::try_from(Cow::Owned(String::from(expression))).unwrap(),
        ] {
            assert!(schedule.timeunitspec_eq(&expected));
            assert_eq!(schedule.source(), expression);
        }
    }
}
