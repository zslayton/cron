//! The grammar of a cron expression: how the text splits into fields, and
//! each field into a list of specifiers such as `*/15`, `mon-fri` or `L`.
//! Which field is which, and which values each accepts, is decided later.

use winnow::ascii::{alpha1, digit1, multispace1, Caseless};
use winnow::combinator::{alt, fail, separated, separated_pair};
use winnow::error::{ContextError, StrContext, StrContextValue};
use winnow::prelude::*;
use winnow::token::take_while;

use std::str::{self, FromStr};

use crate::specifier::*;

#[derive(Debug, PartialEq)]
pub struct Field {
    pub specifiers: Vec<RootSpecifier>,
}

impl Field {
    /// Whether this field starts with `*` or `?`, even when a step or other
    /// values follow, as in `*/2` or `*,5`.
    pub(super) fn starts_with_star(&self) -> bool {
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
    pub(super) fn restricts_days(&self) -> bool {
        !self.starts_with_star()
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
pub(super) fn separate_field(i: &mut &str) -> winnow::Result<Field> {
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

#[cfg(test)]
mod test {
    use super::*;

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
}
