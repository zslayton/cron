//! Reading expressions with different field layouts through `Dialect`.

use cron::{Dialect, Presence, Schedule, WeekdayNumbering};
use jiff::civil::date;
use jiff::tz::TimeZone;
use jiff::ZonedDateTime;
use std::str::FromStr;
use Presence::{Forbidden, Optional, Required};

fn dialect(seconds: Presence, years: Presence) -> Dialect {
    Dialect::builder().seconds(seconds).years(years).build()
}

fn utc(year: i16, month: i8, day: i8, hour: i8, minute: i8, second: i8) -> ZonedDateTime {
    date(year, month, day)
        .at(hour, minute, second, 0)
        .to_zoned_datetime(TimeZone::UTC)
        .unwrap()
}

/// The first `n` fire times after `start`.
fn after(schedule: &Schedule, start: &ZonedDateTime, n: usize) -> Vec<ZonedDateTime> {
    schedule.after(start).take(n).collect()
}

#[test]
fn default_dialect_matches_from_str() {
    for expression in ["30 9 * * Mon-Fri", "*/5 * 1 * ?", "@daily"] {
        let from_dialect = Dialect::default().parse(expression).unwrap();
        let from_str = Schedule::from_str(expression).unwrap();
        assert!(from_dialect.timeunitspec_eq(&from_str), "{expression}");
        assert_eq!(from_dialect.source(), expression);
    }
}

#[test]
fn six_or_seven_fields_need_another_dialect() {
    let hint = "; to read a seconds field, as in Quartz, use `Dialect::quartz()` \
                or `Dialect::builder().seconds(..)`";
    for (expression, count) in [("0 30 9 * * Mon-Fri", 6), ("0 30 9 * * Mon-Fri 2030", 7)] {
        let error = Schedule::from_str(expression).unwrap_err();
        assert_eq!(
            error.to_string(),
            format!("expected 5 fields, found {count}{hint}")
        );
        assert!(Dialect::quartz().parse(expression).is_ok());
    }
}

#[test]
fn default_numbers_sunday_as_zero_or_seven() {
    // Friday 2024-03-01. Each expression fires at noon on the listed days of
    // the following week, Saturday 2024-03-02 to Friday 2024-03-08.
    let start = utc(2024, 3, 1, 12, 0, 0);
    let week = |expression: &str| -> Vec<i8> {
        let schedule = Schedule::from_str(expression).unwrap();
        schedule
            .after(&start)
            .take_while(|t| t.date() <= date(2024, 3, 8))
            .map(|t| t.day())
            .collect()
    };
    // Saturday 2, Sunday 3, Monday 4, ..., Friday 8.
    assert_eq!(week("0 12 * * 1-5"), [4, 5, 6, 7, 8]);
    assert_eq!(week("0 12 * * Mon-Fri"), [4, 5, 6, 7, 8]);
    assert_eq!(week("0 12 * * 0"), [3]);
    assert_eq!(week("0 12 * * 7"), [3]);
    assert_eq!(week("0 12 * * 6"), [2]);
    // A range through 7 ends with Sunday.
    assert_eq!(week("0 12 * * 5-7"), [2, 3, 8]);
    // Steps count from 0: Sunday, Tuesday, Thursday and Saturday.
    assert_eq!(week("0 12 * * */2"), [2, 3, 5, 7]);
    assert_eq!(week("0 12 * * *"), [2, 3, 4, 5, 6, 7, 8]);
    assert!(Schedule::from_str("0 12 * * 8").is_err());
}

#[test]
fn quartz_numbers_sunday_as_one() {
    let start = utc(2024, 3, 1, 12, 0, 0);
    let quartz = Dialect::quartz().parse("0 0 12 * * 2-6").unwrap();
    let crontab = Schedule::from_str("0 12 * * 1-5").unwrap();
    assert!(quartz.timeunitspec_eq(&crontab));
    assert_eq!(after(&quartz, &start, 5), after(&crontab, &start, 5));
    assert!(Dialect::quartz().parse("0 0 12 * * 0").is_err());
}

#[test]
fn numbering_can_be_chosen_separately_from_the_layout() {
    let crontab_numbers_with_seconds = Dialect::builder()
        .seconds(Required)
        .weekday_numbering(WeekdayNumbering::SundayIsZero)
        .build();
    let schedule = crontab_numbers_with_seconds
        .parse("0 0 12 * * 1-5")
        .unwrap();
    let quartz = Dialect::quartz().parse("0 0 12 * * 2-6").unwrap();
    assert!(schedule.timeunitspec_eq(&quartz));
}

#[test]
fn shortcuts_and_their_synonyms() {
    let parse = |expression: &str| Schedule::from_str(expression).unwrap();
    assert!(parse("@annually").timeunitspec_eq(&parse("@yearly")));
    assert!(parse("@midnight").timeunitspec_eq(&parse("@daily")));
    assert!(parse("@yearly").timeunitspec_eq(&parse("0 0 1 1 *")));
    assert!(parse("@monthly").timeunitspec_eq(&parse("0 0 1 * *")));
    assert!(parse("@weekly").timeunitspec_eq(&parse("0 0 * * 0")));
    assert!(parse("@daily").timeunitspec_eq(&parse("0 0 * * *")));
    assert!(parse("@hourly").timeunitspec_eq(&parse("0 * * * *")));
}

#[test]
fn reboot_is_not_a_schedule() {
    let error = Schedule::from_str("@reboot").unwrap_err();
    assert_eq!(
        error.to_string(),
        "@reboot runs a command at startup and names no times, so it is not a schedule"
    );
}

#[test]
fn five_fields_fire_at_the_start_of_each_minute() {
    // Minutes, hours, day of month, month and day of week, as in a crontab.
    let crontab_layout = dialect(Forbidden, Forbidden);
    let schedule = crontab_layout.parse("*/20 9 * * Mon").unwrap();
    // Friday 2024-03-01.
    let start = utc(2024, 3, 1, 12, 0, 0);
    assert_eq!(
        after(&schedule, &start, 4),
        [
            utc(2024, 3, 4, 9, 0, 0),
            utc(2024, 3, 4, 9, 20, 0),
            utc(2024, 3, 4, 9, 40, 0),
            utc(2024, 3, 11, 9, 0, 0),
        ]
    );
    assert!(crontab_layout.parse("0 */20 9 * * Mon").is_err());
}

#[test]
fn a_year_without_seconds() {
    // Minutes through day of week, then a required year.
    let year_last = dialect(Forbidden, Required);
    let schedule = year_last.parse("0 12 1 Jan * 2030-2031").unwrap();
    let start = utc(2024, 1, 1, 0, 0, 0);
    assert_eq!(
        after(&schedule, &start, 3),
        [utc(2030, 1, 1, 12, 0, 0), utc(2031, 1, 1, 12, 0, 0)]
    );
    assert!(year_last.parse("0 12 1 Jan *").is_err());
}

#[test]
fn optional_seconds_and_years_are_told_apart_by_the_number_of_fields() {
    // Five fields have neither, six have seconds, and seven have both.
    let both_optional = dialect(Optional, Optional);
    let start = utc(2024, 1, 1, 0, 0, 0);
    let five = both_optional.parse("30 9 1 Feb *").unwrap();
    let six = both_optional.parse("15 30 9 1 Feb *").unwrap();
    let seven = both_optional.parse("15 30 9 1 Feb * 2027").unwrap();
    assert_eq!(after(&five, &start, 1), [utc(2024, 2, 1, 9, 30, 0)]);
    assert_eq!(after(&six, &start, 1), [utc(2024, 2, 1, 9, 30, 15)]);
    assert_eq!(after(&seven, &start, 1), [utc(2027, 2, 1, 9, 30, 15)]);
}

#[test]
fn shortcuts_are_accepted_in_every_layout() {
    for seconds in [Forbidden, Optional, Required] {
        for years in [Forbidden, Optional, Required] {
            let dialect = dialect(seconds, years);
            for shortcut in ["@yearly", "@monthly", "@weekly", "@daily", "@hourly"] {
                let parsed = dialect.parse(shortcut).unwrap();
                let default = Schedule::from_str(shortcut).unwrap();
                assert!(
                    parsed.timeunitspec_eq(&default),
                    "{shortcut} with {dialect:?}"
                );
            }
        }
    }
}

#[test]
fn field_count_errors_name_the_allowed_counts() {
    let message = |dialect: Dialect, expression| dialect.parse(expression).unwrap_err().to_string();
    assert_eq!(
        message(dialect(Forbidden, Forbidden), "30 9 * Mon"),
        "expected 5 fields, found 4"
    );
    assert_eq!(
        message(dialect(Optional, Optional), "0 30 9 * * Mon 2030 1"),
        "expected 5, 6 or 7 fields, found 8"
    );
}

#[test]
fn days_of_week_are_the_same_weekdays_in_every_numbering() {
    use jiff::civil::Weekday::*;
    let crontab = Schedule::from_str("0 12 * * 1-5").unwrap();
    let quartz = Dialect::quartz().parse("0 0 12 * * 2-6").unwrap();
    assert_eq!(crontab.days_of_week(), quartz.days_of_week());
    assert!(crontab
        .days_of_week()
        .iter()
        .eq([Monday, Tuesday, Wednesday, Thursday, Friday]));

    let sundays = Schedule::from_str("0 12 * * 0,7").unwrap();
    assert!(sundays.days_of_week().iter().eq([Sunday]));
}
