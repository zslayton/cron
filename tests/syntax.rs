//! What expressions mean: the fire times that lists, ranges, steps, names and
//! `?` produce. Expressions are read with the default syntax, with an
//! optional seconds field first and an optional year field last (see
//! `common::default_with_seconds`). Times are in UTC.

mod common;

use common::{assert_fires_after, default_with_seconds};
use cron::Schedule;
use std::str::FromStr;

#[test]
fn readme_example() {
    // Written exactly as in the README, extra spaces included.
    let schedule = Schedule::from_str("30   9,12,15     1,15       May-Aug       *").unwrap();
    let start = common::utc("2024-01-01T00:00:00");
    let fire_times: Vec<String> = schedule
        .after(&start)
        .take(7)
        .map(|time| common::civil(&time))
        .collect();
    assert_eq!(
        fire_times,
        [
            "2024-05-01T09:30:00",
            "2024-05-01T12:30:00",
            "2024-05-01T15:30:00",
            "2024-05-15T09:30:00",
            "2024-05-15T12:30:00",
            "2024-05-15T15:30:00",
            "2024-06-01T09:30:00",
        ]
    );
}

#[test]
fn every_field_a_star_fires_every_second() {
    assert_fires_after(
        "* * * * * * *",
        "2020-12-31T23:59:58",
        &[
            "2020-12-31T23:59:59",
            "2021-01-01T00:00:00",
            "2021-01-01T00:00:01",
        ],
    );
}

#[test]
fn lists_of_values_and_ranges() {
    // Hours 1 to 3 and 6, at minutes 2, 17 and 51, on the 4th and 29th.
    assert_fires_after(
        "0 2,17,51 1-3,6,9-11 4,29 2,3,7 *",
        "2024-01-01T00:00:00",
        &[
            "2024-02-04T01:02:00",
            "2024-02-04T01:17:00",
            "2024-02-04T01:51:00",
            "2024-02-04T02:02:00",
            "2024-02-04T02:17:00",
            "2024-02-04T02:51:00",
            "2024-02-04T03:02:00",
            "2024-02-04T03:17:00",
            "2024-02-04T03:51:00",
            "2024-02-04T06:02:00",
        ],
    );
}

#[test]
fn steps_in_several_fields_combine() {
    // Every 20 seconds, in every fifth minute, of midnight on January 1.
    assert_fires_after(
        "0/20 0/5 0 1 1 * *",
        "2017-06-15T14:29:36",
        &[
            "2018-01-01T00:00:00",
            "2018-01-01T00:00:20",
            "2018-01-01T00:00:40",
            "2018-01-01T00:05:00",
            "2018-01-01T00:05:20",
            "2018-01-01T00:05:40",
            "2018-01-01T00:10:00",
        ],
    );
}

#[test]
fn a_step_that_does_not_divide_the_field_restarts_each_period() {
    // 0, 17, 34 and 51, then 0 again in the next minute.
    assert_fires_after(
        "*/17 * * * * *",
        "2020-01-01T00:00:00",
        &[
            "2020-01-01T00:00:17",
            "2020-01-01T00:00:34",
            "2020-01-01T00:00:51",
            "2020-01-01T00:01:00",
            "2020-01-01T00:01:17",
        ],
    );
    assert_fires_after(
        "0 */21 * * * *",
        "2020-01-01T00:00:00",
        &[
            "2020-01-01T00:21:00",
            "2020-01-01T00:42:00",
            "2020-01-01T01:00:00",
            "2020-01-01T01:21:00",
        ],
    );
}

#[test]
fn a_step_over_a_range_starts_at_the_range_start() {
    let midnight_2020 = "2020-01-01T00:00:00";
    assert_fires_after(
        "0 0 10-12/2 * * *",
        midnight_2020,
        &[
            "2020-01-01T10:00:00",
            "2020-01-01T12:00:00",
            "2020-01-02T10:00:00",
        ],
    );
    // Days 1, 11, 21 and 31; months without a 31st skip it.
    assert_fires_after(
        "0 0 0 1-31/10 * *",
        midnight_2020,
        &[
            "2020-01-11T00:00:00",
            "2020-01-21T00:00:00",
            "2020-01-31T00:00:00",
            "2020-02-01T00:00:00",
            "2020-02-11T00:00:00",
            "2020-02-21T00:00:00",
            "2020-03-01T00:00:00",
        ],
    );
    assert_fires_after(
        "0 0 0 1 1-4/2 *",
        midnight_2020,
        &[
            "2020-03-01T00:00:00",
            "2021-01-01T00:00:00",
            "2021-03-01T00:00:00",
        ],
    );
    assert_fires_after(
        "0 0 0 1 1 * 2020-2040/10",
        midnight_2020,
        &["2030-01-01T00:00:00", "2040-01-01T00:00:00"],
    );
}

#[test]
fn month_names_in_ranges_with_steps() {
    let midnight_2020 = "2020-01-01T00:00:00";
    assert_fires_after(
        "0 0 0 1 January-April/2 *",
        midnight_2020,
        &[
            "2020-03-01T00:00:00",
            "2021-01-01T00:00:00",
            "2021-03-01T00:00:00",
        ],
    );
    assert_fires_after(
        "0 0 0 1 Jan-Jun/1 *",
        midnight_2020,
        &[
            "2020-02-01T00:00:00",
            "2020-03-01T00:00:00",
            "2020-04-01T00:00:00",
            "2020-05-01T00:00:00",
            "2020-06-01T00:00:00",
            "2021-01-01T00:00:00",
        ],
    );
}

#[test]
fn a_question_mark_in_a_day_field_means_any_day() {
    for expression in ["0 0 0 ? * *", "0 0 0 * * ?"] {
        assert_fires_after(
            expression,
            "2020-09-17T00:00:00",
            &["2020-09-18T00:00:00", "2020-09-19T00:00:00"],
        );
    }
}

#[test]
fn a_start_between_two_steps_finds_the_next_step() {
    // Regression test: the last second of a minute and the first second of
    // the next minute lead to the same fire time.
    for start in ["2017-10-24T00:00:59", "2017-10-24T00:01:00"] {
        assert_fires_after("0 0/10 * * * * *", start, &["2017-10-24T00:10:00"]);
    }
}

#[test]
fn a_later_hour_on_the_same_day_is_found() {
    // Regression test: values written with a leading zero, and an hour
    // later on the start's own day.
    assert_fires_after(
        "00 00 23 * * * *",
        "2018-11-15T22:30:00",
        &["2018-11-15T23:00:00", "2018-11-16T23:00:00"],
    );
}

#[test]
fn a_step_of_zero_is_an_error_not_a_panic() {
    // Regression test for #105: a step of zero used to panic.
    for expression in [
        "1/0 * * * * *",
        "0/0 * * * * *",
        "* 1/0 * * * *",
        "* * */0 * * *",
        "* * * 1-10/0 * *",
        "* * * * 1/0 *",
        "* * * * * 1/0",
        "0 0 0 1 1 * 2020/0",
        "0/0 * * * *",
    ] {
        let result = std::panic::catch_unwind(|| default_with_seconds().parse(expression));
        assert!(
            matches!(result, Ok(Err(_))),
            "{expression:?} should be rejected without panicking"
        );
    }
}

#[test]
fn fields_must_be_separated_by_whitespace() {
    for expression in [
        "*****",
        "0 12 * *1",
        "*/5* * * *",
        "0 0 1-5* *",
        "0 9 1,15* 2",
    ] {
        let error = Schedule::from_str(expression)
            .expect_err(expression)
            .to_string();
        assert!(
            error.contains("expected whitespace between fields"),
            "{expression:?}: {error}"
        );
    }
    // A field that is unfinished, rather than run into the next one, isn't
    // described as missing whitespace.
    for expression in ["0 12 * * 1-", "0 12 * * 1,", "0 12 */ * *"] {
        let error = Schedule::from_str(expression)
            .expect_err(expression)
            .to_string();
        assert!(!error.contains("whitespace"), "{expression:?}: {error}");
    }
}

#[test]
fn fields_contain_no_whitespace() {
    use cron::Dialect;

    // Whitespace before or after a `,`, `-` or `/` ends the field, as in
    // every cron implementation, so what follows can't start a field.
    let dialects = [
        ("default", Dialect::default()),
        ("crontab", Dialect::crontab()),
        ("quartz", Dialect::quartz()),
    ];
    for (name, dialect) in &dialects {
        for expression in [
            "0 0 12 1 , 15 * ?",
            "0 0 12 1, 15 * ?",
            "0 0 12 ? * MON - FRI",
            "0 0 12 ? * MON- FRI",
            "0 0 12 ? * MON -FRI",
            "0 0/15 * ? * MON-FRI /2",
            "0 0 12 ? * 2 - 6",
        ] {
            let error = dialect.parse(expression).expect_err(expression).to_string();
            assert!(
                error.contains("expected no whitespace inside a field"),
                "{name}, {expression:?}: {error}"
            );
        }
    }
    // The examples from #181, each in the dialect it was reported for.
    for (dialect, expression) in [
        (Dialect::crontab(), "0 ,30 12 * * *"),
        (Dialect::crontab(), "0 12 * * MON - FRI"),
        (Dialect::quartz(), "0 0 12 ? * MON-FRI /2"),
    ] {
        assert!(dialect.parse(expression).is_err(), "{expression:?}");
    }
    // Whitespace around the fields, of any kind, is still fine.
    for expression in ["  0 12 * * 1-5  ", "0\t12\t*\t*\t1-5", "0 12 * *\n1-5"] {
        assert!(
            Schedule::from_str(expression).is_ok(),
            "{expression:?} should parse"
        );
    }
}

#[test]
fn l_is_the_last_day_of_the_month() {
    // Including February in a leap year and in a common year.
    assert_fires_after(
        "0 12 L * *",
        "2024-01-01T00:00:00",
        &[
            "2024-01-31T12:00:00",
            "2024-02-29T12:00:00",
            "2024-03-31T12:00:00",
            "2024-04-30T12:00:00",
        ],
    );
    assert_fires_after(
        "0 12 L 2 *",
        "2025-01-01T00:00:00",
        &["2025-02-28T12:00:00", "2026-02-28T12:00:00"],
    );
    // `L-2` is two days before the last day.
    assert_fires_after(
        "0 12 L-2 * *",
        "2024-01-01T00:00:00",
        &[
            "2024-01-29T12:00:00",
            "2024-02-27T12:00:00",
            "2024-03-29T12:00:00",
        ],
    );
    // A day that doesn't exist in a month is skipped: February has no day
    // 29 days before its last.
    assert_fires_after(
        "0 12 L-29 * *",
        "2025-01-01T00:00:00",
        &["2025-01-02T12:00:00", "2025-03-02T12:00:00"],
    );
    // `L` combines with other days.
    assert_fires_after(
        "0 12 1,15,L * *",
        "2024-02-01T00:00:00",
        &[
            "2024-02-01T12:00:00",
            "2024-02-15T12:00:00",
            "2024-02-29T12:00:00",
            "2024-03-01T12:00:00",
        ],
    );
}

#[test]
fn w_is_the_nearest_weekday_in_the_same_month() {
    // 2024-06-15 is a Saturday, so the nearest weekday is Friday the 14th.
    // 2024-09-15 is a Sunday, so it's Monday the 16th.
    assert_fires_after(
        "0 12 15W 6,7,9 *",
        "2024-06-01T00:00:00",
        &[
            "2024-06-14T12:00:00",
            "2024-07-15T12:00:00",
            "2024-09-16T12:00:00",
        ],
    );
    // 2024-06-01 is a Saturday: the nearest weekday in June is Monday the
    // 3rd, not Friday, May 31.
    assert_fires_after(
        "0 12 1W 6 *",
        "2024-01-01T00:00:00",
        &["2024-06-03T12:00:00"],
    );
    // 2024-06-30 is a Sunday: the nearest weekday in June is Friday the
    // 28th, not Monday, July 1.
    assert_fires_after(
        "0 12 30W 6 *",
        "2024-01-01T00:00:00",
        &["2024-06-28T12:00:00"],
    );
    // A day the month doesn't have doesn't fire: 31W skips June.
    assert_fires_after(
        "0 12 31W 5-7 *",
        "2024-01-01T00:00:00",
        &["2024-05-31T12:00:00", "2024-07-31T12:00:00"],
    );
    // `LW` is the last weekday: 2024-03-31 is a Sunday, and 2024-08-31 a
    // Saturday.
    assert_fires_after(
        "0 12 LW 3,8 *",
        "2024-01-01T00:00:00",
        &["2024-03-29T12:00:00", "2024-08-30T12:00:00"],
    );
}

#[test]
fn l_after_a_day_of_the_week_is_the_last_one_in_the_month() {
    for expression in ["0 12 * * 5L", "0 12 * * FRIL", "0 12 * * fril"] {
        assert_fires_after(
            expression,
            "2024-01-01T00:00:00",
            &[
                "2024-01-26T12:00:00",
                "2024-02-23T12:00:00",
                "2024-03-29T12:00:00",
            ],
        );
    }
    // Sunday can be 0 or 7.
    for expression in ["0 12 * * 0L", "0 12 * * 7L"] {
        assert_fires_after(expression, "2024-03-01T00:00:00", &["2024-03-31T12:00:00"]);
    }
}

#[test]
fn a_hash_picks_the_nth_day_of_the_week_in_the_month() {
    for expression in ["0 12 * * 5#3", "0 12 * * FRI#3", "0 12 * * friday#3"] {
        assert_fires_after(
            expression,
            "2024-01-01T00:00:00",
            &[
                "2024-01-19T12:00:00",
                "2024-02-16T12:00:00",
                "2024-03-15T12:00:00",
            ],
        );
    }
    // A fifth Monday happens only in some months: 2024 has one in January,
    // April and July.
    assert_fires_after(
        "0 12 * * 1#5",
        "2024-01-01T00:00:00",
        &[
            "2024-01-29T12:00:00",
            "2024-04-29T12:00:00",
            "2024-07-29T12:00:00",
        ],
    );
    // Days combine in a list, here the first and third Mondays.
    assert_fires_after(
        "0 12 * * 1#1,1#3",
        "2024-01-01T00:00:00",
        &[
            "2024-01-01T12:00:00",
            "2024-01-15T12:00:00",
            "2024-02-05T12:00:00",
        ],
    );
}

#[test]
fn month_days_follow_the_rule_for_combining_the_day_fields() {
    // Both day fields restrict the days, so a day matching either fires:
    // the 13th, or the second Friday.
    assert_fires_after(
        "0 12 13 * 5#2",
        "2024-01-01T00:00:00",
        &[
            "2024-01-12T12:00:00",
            "2024-01-13T12:00:00",
            "2024-02-09T12:00:00",
            "2024-02-13T12:00:00",
        ],
    );
    // With `*` in one of them, only the other restricts the days.
    assert_fires_after(
        "0 12 * * 5#2",
        "2024-01-01T00:00:00",
        &["2024-01-12T12:00:00", "2024-02-09T12:00:00"],
    );
}

#[test]
fn month_days_are_searched_backward_too() {
    let before: Vec<String> = common::schedule("0 12 L * *")
        .before(common::utc("2024-03-15T00:00:00"))
        .take(3)
        .map(|time| common::civil(&time))
        .collect();
    assert_eq!(
        before,
        [
            "2024-02-29T12:00:00",
            "2024-01-31T12:00:00",
            "2023-12-31T12:00:00"
        ]
    );
}

#[test]
fn month_days_out_of_place_or_out_of_range_are_errors() {
    for (expression, message) in [
        ("0 12 * * 15W", "'15W' belongs in the day-of-month field"),
        ("0 12 * * LW", "'LW' belongs in the day-of-month field"),
        ("0 12 5L * *", "'5L' belongs in the day-of-week field"),
        ("0 12 5#3 * *", "'5#3' belongs in the day-of-week field"),
        ("0 L * * *", "does not accept 'L'; only the day fields do"),
        ("0 12 * L *", "does not accept 'L'; only the day fields do"),
        ("0 12 L-31 * *", "'L-31' must count at most 30 days back"),
        ("0 12 32W * *", "'32W' must name a day from 1 to 31"),
        ("0 12 0W * *", "'0W' must name a day from 1 to 31"),
        (
            "0 12 * * 8L",
            "'8L' must name a day of the week from 0 to 7",
        ),
        ("0 12 * * 5#6", "'5#6' must count from 1 to 5"),
        ("0 12 * * 5#0", "'5#0' must count from 1 to 5"),
        (
            "0 12 * * MOO#2",
            "'MOO' is not a day of the week; use a number from 0 to 7 or a name such as 'mon'",
        ),
        ("0 12 * * L", "accepts 'L' only after a day"),
        ("0 12 L/2 * *", ""),
    ] {
        let error = Schedule::from_str(expression)
            .expect_err(expression)
            .to_string();
        assert!(error.contains(message), "{expression:?}: {error}");
    }
}

#[test]
fn errors_name_the_value_and_what_the_field_accepts() {
    for (expression, message) in [
        (
            "60 * * * *",
            "'60' is out of range: minutes run from 0 to 59",
        ),
        ("* 24 * * *", "'24' is out of range: hours run from 0 to 23"),
        (
            "* * 0 * *",
            "'0' is out of range: days of the month run from 1 to 31",
        ),
        (
            "* * * jan-13 *",
            "'13' is out of range: months run from 1 to 12",
        ),
        (
            "* * * * mon-9",
            "'9' is out of range: days of the week run from 0 to 7",
        ),
        ("*/0 * * * *", "the step in '*/0' must be from 1 to 59"),
        ("*/61 * * * *", "the step in '*/61' must be from 1 to 59"),
        ("* * * * */8", "the step in '*/8' must be from 1 to 7"),
        (
            "* 22-2 * * *",
            "the range '22-2' runs backward, and ranges can't wrap around; \
             list two ranges instead",
        ),
        (
            "* * * oct-feb *",
            "the range 'oct-feb' runs backward, and ranges can't wrap around; \
             list two ranges instead",
        ),
        (
            "* * * xyz *",
            "'xyz' is not a month; use a number from 1 to 12 or a name such as 'jan'",
        ),
        (
            "* * * * moo",
            "'moo' is not a day of the week; use a number from 0 to 7 or a name such as 'mon'",
        ),
        (
            "* * fri * *",
            "the day-of-month field accepts only numbers, not names such as 'fri'",
        ),
        (
            "? * * * *",
            "the minute field does not accept '?'; only the day fields do",
        ),
    ] {
        let error = Schedule::from_str(expression).unwrap_err().to_string();
        assert_eq!(error, message, "{expression:?}");
    }
}
