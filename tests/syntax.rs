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
