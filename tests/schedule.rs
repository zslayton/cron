//! Inspecting a schedule: its source text, its fields through
//! `TimeUnitSpec` and `days_of_week`, `includes`, and comparing schedules.
//! Expressions are read with the default syntax, with an optional seconds
//! field first and an optional year field last (see
//! `common::default_with_seconds`).

mod common;

use common::{default_with_seconds, schedule};
use cron::{DayMatching, Dialect, Schedule, TimeUnitSpec, WeekdayNumbering};
use std::ops::Bound::{Excluded, Included};

#[test]
fn years() {
    let schedule = schedule("* * * * * * 2015-2044");
    let years = schedule.years();
    assert!(years.includes(2031));
    assert!(!years.includes(1969));
    assert_eq!(years.count(), 30);
    assert_eq!(years.iter().take(2).collect::<Vec<_>>(), [2015, 2016]);
    let five_year_plan = years.range((Included(2017), Excluded(2017 + 5)));
    assert_eq!(
        five_year_plan.collect::<Vec<_>>(),
        [2017, 2018, 2019, 2020, 2021]
    );
}

#[test]
fn months() {
    let schedule = schedule("* * * * 5-8 * *");
    let summer = schedule.months();
    assert!(!summer.includes(4));
    assert!(summer.includes(6));
    assert_eq!(summer.count(), 4);
    assert_eq!(summer.iter().collect::<Vec<_>>(), [5, 6, 7, 8]);
    let first_half_of_the_year = summer.range((Included(1), Included(6)));
    assert_eq!(first_half_of_the_year.collect::<Vec<_>>(), [5, 6]);
}

#[test]
fn days_of_month() {
    let schedule = schedule("* * * 1,15 * * *");
    let paydays = schedule.days_of_month();
    assert!(paydays.includes(1));
    assert!(!paydays.includes(7));
    assert_eq!(paydays.count(), 2);
    assert_eq!(paydays.iter().collect::<Vec<_>>(), [1, 15]);
    let mid_month = paydays.range((Included(5), Included(25)));
    assert_eq!(mid_month.collect::<Vec<_>>(), [15]);
}

#[test]
fn is_all_tells_whether_a_field_allows_every_value() {
    // A field allows every value whether it is written as `*`, `?`, a full
    // range, or left out (the year).
    let schedule = schedule("0-59 * 0-23 */2 1,2-4 ?");
    assert!(schedule.seconds().is_all());
    assert!(schedule.minutes().is_all());
    assert!(schedule.hours().is_all());
    assert!(!schedule.days_of_month().is_all());
    assert!(!schedule.months().is_all());
    assert!(schedule.days_of_week().is_all());
    assert!(schedule.years().is_all());
}

#[test]
fn includes_tells_whether_a_time_is_a_fire_time() {
    // Days 2, 12, 22 at midnight.
    let schedule = schedule("0 0 0 2-31/10 * *");
    assert!(schedule.includes(&common::utc("2020-01-12T00:00:00")));
    assert!(!schedule.includes(&common::utc("2020-01-11T00:00:00")));
    assert!(!schedule.includes(&common::utc("2020-01-12T00:00:01")));
}

#[test]
fn years_run_from_1970_to_3000() {
    let dialect = default_with_seconds();
    assert!(dialect.parse("0 0 0 1 1 * 3000").is_ok());
    assert!(dialect.parse("0 0 0 1 1 * 3001").is_err());
    assert!(dialect.parse("0 0 0 1 1 * 1969").is_err());
    let named = schedule("0 0 0 1 1 * 2980/5");
    assert_eq!(named.years().iter().next_back(), Some(3000));
    assert!(!named.years().is_all());

    // A year field of `*`, none, or every year named, covers every year
    // from 1970 to 3000.
    let any_year = schedule("0 0 0 1 1 *");
    for expression in ["0 0 0 1 1 * *", "0 0 0 1 1 *", "0 0 0 1 1 * 1970-3000"] {
        let schedule = schedule(expression);
        let years = schedule.years();
        assert!(years.is_all(), "{expression}");
        assert_eq!(years.count(), 3000 - 1970 + 1);
        assert!(years.includes(3000) && !years.includes(3001));
        assert_eq!(years.iter().next(), Some(1970));
        assert_eq!(years.iter().next_back(), Some(3000));
        assert!(years.range(2999..).eq([2999, 3000]));
        assert!(schedule.timeunitspec_eq(&any_year), "{expression}");
    }
}

#[test]
fn a_schedule_displays_as_its_expression() {
    for expression in ["* 1,2,3 * * * *", "@monthly", "30   9 * * *"] {
        let schedule = schedule(expression);
        assert_eq!(schedule.source(), expression);
        assert_eq!(schedule.to_string(), expression);
        assert_eq!(String::from(schedule), expression);
    }
}

#[test]
fn schedules_are_equal_when_their_expressions_and_times_are() {
    // `==` compares the expressions as written and the times they name;
    // `timeunitspec_eq` compares only the times.
    let weekly = schedule("@weekly");
    let sundays_at_midnight = schedule("0 0 0 * * 0 *");
    assert_ne!(weekly, sundays_at_midnight);
    assert!(weekly.timeunitspec_eq(&sundays_at_midnight));
    assert_eq!(weekly, schedule("@weekly"));

    let every_day = schedule("0 0 0 * * 0-6 *");
    assert!(every_day.timeunitspec_eq(&schedule("0 0 0 * * * *")));
    assert!(!every_day.timeunitspec_eq(&weekly));
}

#[test]
fn one_expression_read_with_different_meanings_is_not_equal() {
    // Day of week 2 is Tuesday in crontab numbering and Monday when Sunday
    // is 1.
    let tuesdays = Dialect::default().parse("0 12 * * 2").unwrap();
    let mondays = Dialect::builder()
        .weekday_numbering(WeekdayNumbering::SundayIsOne)
        .build()
        .parse("0 12 * * 2")
        .unwrap();
    assert_ne!(tuesdays, mondays);
    // Dialects that read the expression the same way give equal schedules.
    assert_eq!(tuesdays, Dialect::crontab().parse("0 12 * * 2").unwrap());

    // Every 13th and every Friday, or only Friday the 13th.
    let either = Dialect::default().parse("0 0 13 * 5").unwrap();
    let both = Dialect::builder()
        .day_matching(DayMatching::Both)
        .build()
        .parse("0 0 13 * 5")
        .unwrap();
    assert_ne!(either, both);
}

#[test]
fn an_expression_that_is_not_valid_syntax_is_an_error() {
    let error = Schedule::try_from("cheesecake 0,30 0,6,12,18 1,15 Jan-Mar *").unwrap_err();
    assert!(!error.to_string().is_empty());
}
