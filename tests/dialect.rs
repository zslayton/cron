//! Reading expressions with different field layouts through `Dialect`.

use cron::{
    ClockChangeScope, DayMatching, Dialect, Presence, RepeatedTimes, Schedule, SkippedTimes,
    TimeUnitSpec, WeekdayNumbering,
};
use jiff::civil::date;
use jiff::tz::TimeZone;
use jiff::ZonedDateTime;
use std::str::FromStr;
use Presence::{Forbidden, Optional, Required};

/// Not `Dialect::quartz()`: Quartz's fields, day numbering and handling of
/// clock changes, read leniently, so `?` is optional, as in versions 0.18
/// and earlier.
fn lenient_quartz() -> Dialect {
    Dialect::builder()
        .seconds(Required)
        .years(Optional)
        .weekday_numbering(WeekdayNumbering::SundayIsOne)
        .day_matching(DayMatching::Both)
        .skipped_times(SkippedTimes::Skip)
        .repeated_times(RepeatedTimes::LastPass)
        .clock_change_scope(ClockChangeScope::AllSchedules)
        .build()
}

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
    for (expression, count) in [("0 30 9 ? * Mon-Fri", 6), ("0 30 9 ? * Mon-Fri 2030", 7)] {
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
    let quartz = Dialect::quartz().parse("0 0 12 ? * 2-6").unwrap();
    let crontab = Schedule::from_str("0 12 * * 1-5").unwrap();
    assert_eq!(quartz.days_of_week(), crontab.days_of_week());
    assert_eq!(after(&quartz, &start, 5), after(&crontab, &start, 5));
    assert!(Dialect::quartz().parse("0 0 12 ? * 0").is_err());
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
    let quartz = Dialect::quartz().parse("0 0 12 ? * 2-6").unwrap();
    assert_eq!(schedule.days_of_week(), quartz.days_of_week());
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
fn shortcuts_read_as_the_expressions_they_stand_for() {
    let shortcuts = [
        ("@yearly", "0 0 1 1 *"),
        ("@annually", "0 0 1 1 *"),
        ("@monthly", "0 0 1 * *"),
        ("@weekly", "0 0 * * sun"),
        ("@daily", "0 0 * * *"),
        ("@midnight", "0 0 * * *"),
        ("@hourly", "0 * * * *"),
    ];
    // Comparing the fields also compares the rules for clock changes, which
    // depend on whether a schedule is for fixed times of day: `@hourly`
    // isn't, and the others are.
    for (dialect, seconds) in [
        (Dialect::default(), ""),
        (Dialect::crontab(), ""),
        (Dialect::builder().seconds(Required).build(), "0 "),
        (
            Dialect::builder()
                .seconds(Required)
                .weekday_numbering(WeekdayNumbering::SundayIsOne)
                .build(),
            "0 ",
        ),
    ] {
        for (shortcut, expansion) in shortcuts {
            let expansion = format!("{seconds}{expansion}");
            let parsed = dialect.parse(shortcut).unwrap();
            assert!(
                parsed.timeunitspec_eq(&dialect.parse(&expansion).unwrap()),
                "{shortcut} and {expansion} with {dialect:?}"
            );
            assert_eq!(parsed.source(), shortcut);
        }
    }
    // Sunday, whatever the numbering.
    let sunday_one = Dialect::builder()
        .weekday_numbering(WeekdayNumbering::SundayIsOne)
        .build();
    assert!(sunday_one
        .parse("@weekly")
        .unwrap()
        .timeunitspec_eq(&Schedule::from_str("0 0 * * 0").unwrap()));
}

#[test]
fn shortcuts_are_written_exactly() {
    for expression in [" @daily", "@daily\t", "\n @daily \r\n"] {
        assert!(Schedule::from_str(expression).is_ok(), "{expression:?}");
    }
    for expression in ["@Daily", "@DAILY", "@dailyBla", "@ daily", "@"] {
        assert!(Schedule::from_str(expression).is_err(), "{expression:?}");
    }
    assert_eq!(
        Schedule::from_str("@fortnightly").unwrap_err().to_string(),
        "'@fortnightly' is not a shortcut; the shortcuts are @yearly, @annually, @monthly, \
         @weekly, @daily, @midnight and @hourly"
    );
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
    let quartz = Dialect::quartz().parse("0 0 12 ? * 2-6").unwrap();
    assert_eq!(crontab.days_of_week(), quartz.days_of_week());
    assert!(crontab
        .days_of_week()
        .iter()
        .eq([Monday, Tuesday, Wednesday, Thursday, Friday]));

    let sundays = Schedule::from_str("0 12 * * 0,7").unwrap();
    assert!(sundays.days_of_week().iter().eq([Sunday]));
}

/// The message of the error from parsing `expression` with `dialect`.
fn error(dialect: &Dialect, expression: &str) -> String {
    match dialect.parse(expression) {
        Ok(_) => panic!("{expression} parsed with {dialect:?}"),
        Err(error) => error.to_string(),
    }
}

#[test]
fn crontab_accepts_crontab_syntax_with_the_default_meaning() {
    for expression in [
        "*/5 * * * *",
        "0 9-17/2 * * mon-fri",
        "0 0 1,15 jan,JUL *",
        "30 4 * * 0,7",
        "0 12 * * mon-fri/2",
        "0 12 * * 5-0",
        "@yearly",
        "@annually",
        "@monthly",
        "@weekly",
        "@daily",
        "@midnight",
        "@hourly",
    ] {
        let crontab = Dialect::crontab().parse(expression).unwrap();
        let default = Schedule::from_str(expression).unwrap();
        assert!(crontab.timeunitspec_eq(&default), "{expression}");
    }
}

#[test]
fn crontab_rejects_what_cronie_rejects() {
    let crontab = Dialect::crontab();
    assert_eq!(
        error(&crontab, "0 12 ? * mon"),
        "a crontab does not accept '?'; use '*'"
    );
    assert_eq!(
        error(&crontab, "0 12 * * monday"),
        "a crontab accepts only three-letter names, such as 'mon' or 'jan'; found 'monday'"
    );
    assert_eq!(
        error(&crontab, "0 12 * * tues-thurs"),
        "a crontab accepts only three-letter names, such as 'mon' or 'jan'; found 'tues'"
    );
    assert_eq!(
        error(&crontab, "0 12 1 january *"),
        "a crontab accepts only three-letter names, such as 'mon' or 'jan'; found 'january'"
    );
    assert_eq!(
        error(&crontab, "5/10 * * * *"),
        "a crontab does not accept a step after a single value, as in '5/10'; use a range, \
         as in '5-59/10'"
    );
    assert!(crontab.parse("@reboot").is_err());
    assert!(crontab.parse("0 0 12 * * *").is_err());
    // The default accepts all of these, since their meaning is unambiguous.
    for expression in [
        "0 12 ? * mon",
        "0 12 * * monday",
        "0 12 * * tues-thurs",
        "5/10 * * * *",
    ] {
        assert!(Schedule::from_str(expression).is_ok(), "{expression}");
    }
}

#[test]
fn ranges_ending_with_sunday_as_0_wrap_around() {
    use jiff::civil::Weekday::*;
    for dialect in [Dialect::default(), Dialect::crontab()] {
        for expression in ["0 12 * * 5-0", "0 12 * * fri-sun", "0 12 * * 5-7"] {
            let days = dialect.parse(expression).unwrap().days_of_week();
            assert!(days.iter().eq([Sunday, Friday, Saturday]), "{expression}");
        }
    }
    // Only a range that ends with 0 wraps; other backward ranges are errors.
    assert!(Schedule::from_str("0 12 * * 5-1").is_err());
    // Quartz numbers Sunday as 1, so nothing wraps.
    assert!(Dialect::quartz().parse("0 0 12 ? * 6-1").is_err());
}

#[test]
fn ranges_can_join_a_number_and_a_name() {
    use jiff::civil::Weekday::*;
    // cronie reads each end of a range as a number or a name, so a crontab
    // accepts `1-fri` and `jan-6`.
    for dialect in [Dialect::default(), Dialect::crontab()] {
        for expression in ["0 12 * * mon-fri", "0 12 * * 1-fri", "0 12 * * mon-5"] {
            let days = dialect.parse(expression).unwrap().days_of_week();
            assert!(
                days.iter()
                    .eq([Monday, Tuesday, Wednesday, Thursday, Friday]),
                "{expression}"
            );
        }
        for (expression, expected) in [
            ("0 0 1 jan-6 *", vec![1, 2, 3, 4, 5, 6]),
            ("0 0 1 1-jun *", vec![1, 2, 3, 4, 5, 6]),
            ("0 0 1 jan-6/2 *", vec![1, 3, 5]),
        ] {
            let schedule = dialect.parse(expression).unwrap();
            let months: Vec<u32> = schedule.months().iter().collect();
            assert_eq!(months, expected, "{expression}");
        }
        let days = dialect.parse("0 12 * * 5-sun").unwrap().days_of_week();
        assert!(days.iter().eq([Sunday, Friday, Saturday]));
    }
    assert!(Dialect::crontab().parse("0 12 * * 1-friday").is_err());
}

#[test]
fn quartz_accepts_quartz_syntax() {
    for expression in [
        "0 0 12 * * ?",
        "0 0 12 ? * MON-FRI",
        "0 15 10 ? * 6",
        "0 0/5 14 * * ?",
        "0 0 12 ? JAN-MAR MON 2030",
        "0 0 12 1 * ? 2030-2040",
    ] {
        assert!(Dialect::quartz().parse(expression).is_ok(), "{expression}");
    }
    // `?` means any day, as `*` does in the lenient dialect with Quartz's
    // layout.
    let quartz = Dialect::quartz().parse("0 0 12 ? * MON-FRI").unwrap();
    let lenient = lenient_quartz().parse("0 0 12 * * MON-FRI").unwrap();
    assert!(quartz.timeunitspec_eq(&lenient));
}

#[test]
fn quartz_rejects_what_quartz_rejects() {
    let quartz = Dialect::quartz();
    let needs_one_question_mark = "Quartz requires '?' in exactly one of the day-of-month and \
                                   day-of-week fields, as in '0 0 12 * * ?' or '0 0 12 ? * MON-FRI'";
    assert_eq!(error(&quartz, "0 0 12 * * *"), needs_one_question_mark);
    assert_eq!(error(&quartz, "0 0 12 1 * MON"), needs_one_question_mark);
    assert_eq!(error(&quartz, "0 0 12 ? * ?"), needs_one_question_mark);
    assert_eq!(
        error(&quartz, "0 0 12 ?/2 * MON"),
        "Quartz accepts '?' only on its own in a field"
    );
    assert_eq!(
        error(&quartz, "@daily"),
        "Quartz does not accept shortcuts such as '@daily'"
    );
    assert_eq!(
        error(&quartz, "0 0 12 ? * MONDAY"),
        "Quartz accepts only three-letter names, such as 'mon' or 'jan'; found 'MONDAY'"
    );
    assert_eq!(
        error(&quartz, "0 0 12 ? * 2-FRI"),
        "Quartz does not accept a range that joins a number and a name, as in '2-FRI'; \
         use names or numbers at both ends"
    );
    assert_eq!(
        error(&quartz, "0 0 12 1 JAN-6/2 ?"),
        "Quartz does not accept a range that joins a number and a name, as in 'JAN-6'; \
         use names or numbers at both ends"
    );
    assert!(quartz.parse("0 0 12 ? * 0").is_err());
    assert!(quartz.parse("0 12 * * ?").is_err());
}

/// The days of January 2023 on which `schedule` fires at noon UTC.
fn january_2023_days(schedule: &Schedule) -> Vec<i8> {
    let start = utc(2022, 12, 31, 23, 0, 0);
    schedule
        .after(&start)
        .take_while(|t| t.date() <= date(2023, 1, 31))
        .map(|t| t.day())
        .collect()
}

#[test]
fn either_day_field_matches_by_default_when_both_restrict() {
    // January 2023 starts on a Sunday; its Fridays are the 6th, 13th, 20th
    // and 27th.
    let either = Schedule::from_str("0 12 13 * 5").unwrap();
    assert_eq!(january_2023_days(&either), [6, 13, 20, 27]);
    let either = Schedule::from_str("0 12 10 * 5").unwrap();
    assert_eq!(january_2023_days(&either), [6, 10, 13, 20, 27]);
    assert_eq!(
        january_2023_days(&Dialect::crontab().parse("0 12 10 * 5").unwrap()),
        [6, 10, 13, 20, 27]
    );

    let both = Dialect::builder().day_matching(DayMatching::Both).build();
    assert_eq!(january_2023_days(&both.parse("0 12 10 * 5").unwrap()), []);
    assert_eq!(january_2023_days(&both.parse("0 12 13 * 5").unwrap()), [13]);

    // The schedules differ, so they are not equal.
    assert!(!either.timeunitspec_eq(&both.parse("0 12 10 * 5").unwrap()));
}

#[test]
fn a_day_field_starting_with_star_or_question_mark_does_not_restrict() {
    // `*` or `?` alone: the other field alone decides.
    assert_eq!(
        january_2023_days(&Schedule::from_str("0 12 * * 5").unwrap()),
        [6, 13, 20, 27]
    );
    assert_eq!(
        january_2023_days(&Schedule::from_str("0 12 ? * 5").unwrap()),
        [6, 13, 20, 27]
    );
    // A step after `*` still counts as unrestricted, as in cronie, so both
    // fields must match: Mondays (2, 9, 16, 23, 30) on odd days.
    assert_eq!(
        january_2023_days(&Schedule::from_str("0 12 */2 * 1").unwrap()),
        [9, 23]
    );
    // So does a list that starts with `*`.
    assert_eq!(
        january_2023_days(&Schedule::from_str("0 12 *,10 * 1").unwrap()),
        [2, 9, 16, 23, 30]
    );
    // The same odd days written as a range restrict the days: either field
    // matches.
    let odd_or_monday = january_2023_days(&Schedule::from_str("0 12 1-31/2 * 1").unwrap());
    assert_eq!(
        odd_or_monday,
        [1, 2, 3, 5, 7, 9, 11, 13, 15, 16, 17, 19, 21, 23, 25, 27, 29, 30, 31]
    );
}

#[test]
fn includes_agrees_with_the_search_for_either_day_field() {
    let schedule = Schedule::from_str("0 12 10 * 5").unwrap();
    let fires = january_2023_days(&schedule);
    for day in 1..=31 {
        let noon = utc(2023, 1, day, 12, 0, 0);
        assert_eq!(
            schedule.includes(&noon),
            fires.contains(&day),
            "January {day}"
        );
    }
}

#[test]
fn quartz_requires_both_day_fields_to_match() {
    // Quartz requires `?` in one day field, so the other decides alone.
    let quartz = Dialect::quartz().parse("0 0 12 10 * ?").unwrap();
    assert_eq!(january_2023_days(&quartz), [10]);
    let quartz = Dialect::quartz().parse("0 0 12 ? * 6").unwrap();
    assert_eq!(january_2023_days(&quartz), [6, 13, 20, 27]);
    // The lenient Quartz layout keeps the rule of versions 0.18 and earlier.
    let both = lenient_quartz().parse("0 0 12 10 * 6").unwrap();
    assert_eq!(january_2023_days(&both), []);
}

/// The fire times of `schedule` on the days Paris's clocks changed in 2021,
/// with their offsets.
fn paris_transition_days(schedule: &Schedule) -> Vec<String> {
    let paris = TimeZone::get("Europe/Paris").unwrap();
    let mut times = Vec::new();
    for (start, end) in [
        ("2021-03-27T23:00:00Z", "2021-03-28T22:00:00Z"),
        ("2021-10-30T22:00:00Z", "2021-10-31T23:00:00Z"),
    ] {
        let at = |instant: &str| {
            instant
                .parse::<jiff::Timestamp>()
                .unwrap()
                .to_zoned_datetime(paris.clone())
        };
        times.extend(
            schedule
                .fire_times(at(start)..at(end))
                .map(|t| t.strftime("%m-%d %H:%M%:z").to_string()),
        );
    }
    times
}

#[test]
fn each_preset_handles_clock_changes_as_its_implementation_does() {
    // cronie: a skipped 02:30 fires at 03:00, and a repeated one fires the
    // first time.
    let cronie = ["03-28 03:00+02:00", "10-31 02:30+02:00"];
    for dialect in [Dialect::default(), Dialect::crontab()] {
        let schedule = dialect.parse("30 2 * * *").unwrap();
        assert_eq!(paris_transition_days(&schedule), cronie);
    }
    // Quartz: a skipped 02:30 doesn't fire, and a repeated one fires the
    // last time.
    let quartz = Dialect::quartz().parse("0 30 2 * * ?").unwrap();
    assert_eq!(paris_transition_days(&quartz), ["10-31 02:30+01:00"]);
    // Both fire every 20 minutes of the hour with a star in the minute field,
    // but cronie fires in both passes of the repeated hour.
    let every_20 = Schedule::from_str("*/20 2 * * *").unwrap();
    assert_eq!(
        paris_transition_days(&every_20),
        [
            "10-31 02:00+02:00",
            "10-31 02:20+02:00",
            "10-31 02:40+02:00",
            "10-31 02:00+01:00",
            "10-31 02:20+01:00",
            "10-31 02:40+01:00",
        ]
    );
    let quartz_every_20 = Dialect::quartz().parse("0 */20 2 ? * *").unwrap();
    assert_eq!(
        paris_transition_days(&quartz_every_20),
        [
            "10-31 02:00+01:00",
            "10-31 02:20+01:00",
            "10-31 02:40+01:00"
        ]
    );
}

#[test]
fn crontab_rejects_days_that_depend_on_the_month() {
    // cronie has none of them.
    for expression in [
        "0 12 L * *",
        "0 12 L-2 * *",
        "0 12 LW * *",
        "0 12 15W * *",
        "0 12 * * 5L",
        "0 12 * * 5#3",
    ] {
        let error = Dialect::crontab()
            .parse(expression)
            .expect_err(expression)
            .to_string();
        assert!(
            error.contains("a crontab does not accept"),
            "{expression:?}: {error}"
        );
        // The default accepts them.
        assert!(Schedule::from_str(expression).is_ok(), "{expression:?}");
    }
}

#[test]
fn quartz_reads_days_that_depend_on_the_month_with_its_numbering() {
    let after = |expression: &str| -> Vec<String> {
        let start = "2024-01-01T00:00:00Z"
            .parse::<jiff::Timestamp>()
            .unwrap()
            .to_zoned_datetime(TimeZone::UTC);
        Dialect::quartz()
            .parse(expression)
            .unwrap_or_else(|error| panic!("{expression:?}: {error}"))
            .after(&start)
            .take(2)
            .map(|time| time.strftime("%Y-%m-%d").to_string())
            .collect()
    };
    // Sunday is 1, so Friday is 6.
    assert_eq!(after("0 0 12 ? * 6L"), ["2024-01-26", "2024-02-23"]);
    assert_eq!(after("0 0 12 ? * FRIL"), ["2024-01-26", "2024-02-23"]);
    assert_eq!(after("0 0 12 ? * 6#3"), ["2024-01-19", "2024-02-16"]);
    assert_eq!(after("0 0 12 L * ?"), ["2024-01-31", "2024-02-29"]);
    assert_eq!(after("0 0 12 L-3 * ?"), ["2024-01-28", "2024-02-26"]);
    assert_eq!(after("0 0 12 LW * ?"), ["2024-01-31", "2024-02-29"]);
    assert_eq!(after("0 0 12 15W * ?"), ["2024-01-15", "2024-02-15"]);
    // Quartz reads expressions in uppercase.
    assert_eq!(after("0 0 12 lw * ?"), ["2024-01-31", "2024-02-29"]);
    // On its own in the day-of-week field, `L` is Saturday in Quartz.
    assert_eq!(after("0 0 12 ? * L"), ["2024-01-06", "2024-01-13"]);
}

#[test]
fn quartz_accepts_days_that_depend_on_the_month_only_on_their_own() {
    for expression in [
        "0 0 12 1,L * ?",
        "0 0 12 L,15W * ?",
        "0 0 12 ? * 6L,2",
        "0 0 12 ? * 6#1,6#3",
    ] {
        let error = Dialect::quartz()
            .parse(expression)
            .expect_err(expression)
            .to_string();
        assert!(
            error.contains("only on its own in a field"),
            "{expression:?}: {error}"
        );
    }
    // Names must have three letters, as elsewhere in Quartz.
    assert!(Dialect::quartz().parse("0 0 12 ? * FRIDAY#3").is_err());
}

#[test]
fn l_on_its_own_in_the_day_of_week_field_is_saturday_only_in_quartz() {
    // Outside Quartz, it would be a surprising way to write Saturday.
    let error = Schedule::from_str("0 12 * * L").unwrap_err().to_string();
    assert!(error.contains("accepts 'L' only after a day"), "{error}");
    let sunday_one = Dialect::builder()
        .weekday_numbering(WeekdayNumbering::SundayIsOne)
        .build();
    assert!(sunday_one.parse("0 12 * * L").is_err());
}

#[test]
fn days_that_depend_on_the_month_follow_the_dialects_numbering() {
    let sunday_one = Dialect::builder()
        .weekday_numbering(WeekdayNumbering::SundayIsOne)
        .build();
    // The last Friday, in each numbering.
    let default = Schedule::from_str("0 12 * * 5L").unwrap();
    let quartz_numbers = sunday_one.parse("0 12 * * 6L").unwrap();
    assert!(default.timeunitspec_eq(&quartz_numbers));
    assert!(sunday_one.parse("0 12 * * 0L").is_err());
}
