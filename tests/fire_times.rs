//! Iterating over fire times: `after`, `before`, `upcoming` and
//! `fire_times`, in time zones whose clocks change. Expressions are read
//! with the default syntax, with an optional seconds field first and an
//! optional year field last (see `common::default_with_seconds`). How each
//! kind of clock change is handled is recorded in `tests/golden.rs`; the
//! tests here check properties of the iterators.

mod common;

use common::{local, rfc3339, schedule, utc, zone};
use jiff::civil::date;
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp, ZonedDateTime};
use std::ops::Bound;

#[test]
fn upcoming_starts_from_the_current_time() {
    let daily = schedule("0 0 0 * * *");
    let before_call = Timestamp::now();
    let next = daily.upcoming(TimeZone::UTC).next().unwrap();
    let after_call = Timestamp::now();
    // The next midnight is after the call, and at most a day after it.
    assert!(next.timestamp() > before_call);
    assert!(next.timestamp() <= after_call + SignedDuration::from_hours(24));
    assert_eq!(next.time_zone(), &TimeZone::UTC);
}

#[test]
fn upcoming_works_in_the_system_time_zone() {
    let schedule = schedule("0 0,30 0,6,12,18 1,15 Jan-Mar *");
    let before_call = Timestamp::now();
    let times: Vec<_> = schedule.upcoming(TimeZone::system()).take(3).collect();
    assert_eq!(times.len(), 3);
    assert!(times[0].timestamp() > before_call);
    assert!(times[0] < times[1] && times[1] < times[2]);
}

#[test]
fn before_a_fire_time_finds_the_one_before_it() {
    // `after` and `before` step through the same fire times in opposite
    // directions: at 17:05, 17:13, 17:40, 17:41 and 17:42 on January 1.
    let schedule = schedule("0 5,13,40-42 17 1 Jan *");
    let start = utc("2024-06-15T00:00:00");
    let forward: Vec<_> = schedule.after(&start).take(6).collect();
    assert_eq!(
        forward.iter().map(common::civil).collect::<Vec<_>>(),
        [
            "2025-01-01T17:05:00",
            "2025-01-01T17:13:00",
            "2025-01-01T17:40:00",
            "2025-01-01T17:41:00",
            "2025-01-01T17:42:00",
            "2026-01-01T17:05:00",
        ]
    );
    let mut backward: Vec<_> = schedule.before(&forward[5]).take(5).collect();
    backward.reverse();
    assert_eq!(backward, forward[..5]);
    // A start just after a fire time finds that fire time going back.
    let just_after = forward[5]
        .checked_add(SignedDuration::from_nanos(100))
        .unwrap();
    assert_eq!(
        schedule.before(&just_after).next().as_ref(),
        Some(&forward[5])
    );
}

#[test]
fn searches_from_awkward_starts_do_not_panic() {
    // A start in the repeated hour in London, where the clock went back on
    // 2019-10-27 (a Sunday).
    let weekends = schedule("* * * * * Sat,Sun *");
    let repeated_hour = local(&zone("Europe/London"), "2019-10-27T00:03:29")
        .checked_add(SignedDuration::from_hours(1))
        .unwrap();
    assert!(weekends.after(&repeated_hour).next().unwrap() > repeated_hour);
    assert!(weekends.before(&repeated_hour).nth(1).unwrap() < repeated_hour);

    // A start on a leap day, for a schedule whose only year is not a leap
    // year.
    let leap_day = "2024-02-29T10:00:00+08:00"
        .parse::<Timestamp>()
        .unwrap()
        .to_zoned_datetime(TimeZone::fixed(jiff::tz::offset(8)));
    let only_2100 = schedule("0 0 0 * * * 2100");
    assert!(only_2100.after(&leap_day).next().unwrap() > leap_day);
}

#[test]
fn after_is_strictly_increasing_across_a_repeated_hour() {
    // Regression test for #156: in Africa/Ceuta the clock went back from
    // 03:00 +02:00 to 02:00 +01:00 on 2019-10-27. The two passes through
    // the repeated hour must not be interleaved.
    let start = utc("2019-10-26T01:00:00").with_time_zone(zone("Africa/Ceuta"));
    let end = utc("2019-10-28T01:00:00");
    let schedule = schedule("0 */15 * * * *");
    let times: Vec<_> = schedule.after(start).take_while(|t| *t <= end).collect();

    // 48 elapsed hours, four times per hour, 15 minutes apart: no gaps, no
    // duplicates and no steps back.
    assert_eq!(times.len(), 48 * 4);
    for pair in times.windows(2) {
        assert_eq!(
            pair[1].timestamp().duration_since(pair[0].timestamp()),
            SignedDuration::from_mins(15),
            "{} is followed by {}",
            pair[0],
            pair[1]
        );
    }

    // Both passes through 02:xx are present: first +02:00, then +01:00.
    let repeated: Vec<_> = times
        .iter()
        .filter(|t| t.date() == date(2019, 10, 27) && t.hour() == 2)
        .map(rfc3339)
        .collect();
    assert_eq!(
        repeated,
        [
            "2019-10-27T02:00:00+02:00",
            "2019-10-27T02:15:00+02:00",
            "2019-10-27T02:30:00+02:00",
            "2019-10-27T02:45:00+02:00",
            "2019-10-27T02:00:00+01:00",
            "2019-10-27T02:15:00+01:00",
            "2019-10-27T02:30:00+01:00",
            "2019-10-27T02:45:00+01:00",
        ]
    );
}

#[test]
fn fire_times_honors_each_kind_of_range_bound() {
    let schedule = schedule("0 0 * * * *");
    let at = |hour| utc(&format!("2021-06-15T{hour:02}:00:00"));
    let hours = |times: Vec<ZonedDateTime>| times.iter().map(|t| t.hour()).collect::<Vec<_>>();

    // `start..end` includes a start that is a fire time and excludes the end.
    assert_eq!(
        hours(schedule.fire_times(at(10)..at(13)).collect()),
        [10, 11, 12]
    );
    assert_eq!(
        hours(schedule.fire_times(at(10)..=at(13)).collect()),
        [10, 11, 12, 13]
    );
    // Iterating from the back yields the same fire times, latest first.
    assert_eq!(
        hours(schedule.fire_times(at(10)..at(13)).rev().collect()),
        [12, 11, 10]
    );
    // `..=end` includes the end: the most recent fire time up to and
    // including it.
    assert_eq!(schedule.fire_times(..=at(13)).next_back(), Some(at(13)));
    assert_eq!(schedule.fire_times(..at(13)).next_back(), Some(at(12)));
    // A pair of bounds can exclude the start.
    let range = (Bound::Excluded(at(10)), Bound::Included(at(12)));
    assert_eq!(hours(schedule.fire_times(range).collect()), [11, 12]);
    // An empty or inverted range has no fire times.
    assert_eq!(schedule.fire_times(at(10)..at(10)).next(), None);
    assert_eq!(schedule.fire_times(at(12)..at(10)).next_back(), None);
}

#[test]
fn fire_times_without_bounds_covers_the_supported_years() {
    let schedule_2000s = schedule("0 0 0 1 1 * 2000-2002");
    let years = |times: Vec<ZonedDateTime>| times.iter().map(|t| t.year()).collect::<Vec<_>>();
    // A range without bounds yields every fire time, in UTC.
    let all: Vec<_> = schedule_2000s.fire_times(..).collect();
    assert_eq!(years(all.clone()), [2000, 2001, 2002]);
    assert!(all.iter().all(|t| t.time_zone() == &TimeZone::UTC));
    assert_eq!(
        years(schedule_2000s.fire_times(..).rev().collect()),
        [2002, 2001, 2000]
    );
    // A range without an end still has a last fire time.
    let start = utc("2000-06-01T00:00:00");
    assert_eq!(
        schedule_2000s.fire_times(start..).next_back(),
        Some(utc("2002-01-01T00:00:00"))
    );
    // Searches run from 1970 to 3000.
    let every_year = schedule("0 0 0 1 1 * *");
    assert_eq!(
        every_year.fire_times(..).next(),
        Some(utc("1970-01-01T00:00:00"))
    );
    assert_eq!(
        every_year.fire_times(..).next_back(),
        Some(utc("3000-01-01T00:00:00"))
    );
}

#[test]
fn fire_times_are_in_the_time_zone_of_the_range() {
    let schedule = schedule("0 0 12 * * *");
    let paris = zone("Europe/Paris");
    let start = local(&paris, "2021-06-15T00:00:00");
    let end = utc("2021-06-17T00:00:00");
    // The start of the range decides the time zone: noon in Paris.
    let times: Vec<_> = schedule
        .fire_times(&start..&end)
        .map(|t| rfc3339(&t))
        .collect();
    assert_eq!(
        times,
        ["2021-06-15T12:00:00+02:00", "2021-06-16T12:00:00+02:00"]
    );
    // Without a start, the end decides: noon in UTC.
    let last = schedule.fire_times(..end).next_back().unwrap();
    assert_eq!(rfc3339(&last), "2021-06-16T12:00:00+00:00");
}

#[test]
fn fire_times_bounds_compare_instants_within_a_repeated_hour() {
    // In Europe/Paris, 02:00 to 03:00 occurred twice on 2021-10-31: first
    // at +02:00, then at +01:00. A range can start in the first pass and
    // end in the second.
    let paris = zone("Europe/Paris");
    let schedule = schedule("0 0/20 * * * *");
    let at = |instant: &str| {
        instant
            .parse::<Timestamp>()
            .unwrap()
            .to_zoned_datetime(paris.clone())
    };
    let start = at("2021-10-31T02:40:00+02:00");
    let end = at("2021-10-31T02:20:00+01:00");
    let expected = [
        "2021-10-31T02:40:00+02:00",
        "2021-10-31T02:00:00+01:00",
        "2021-10-31T02:20:00+01:00",
    ];
    let forward: Vec<_> = schedule
        .fire_times(&start..=&end)
        .map(|t| rfc3339(&t))
        .collect();
    assert_eq!(forward, expected);
    let mut backward: Vec<_> = schedule
        .fire_times(start..=end)
        .rev()
        .map(|t| rfc3339(&t))
        .collect();
    backward.reverse();
    assert_eq!(backward, expected);
}

#[test]
fn includes_agrees_with_the_search_around_clock_changes() {
    use cron::{ClockChangeScope, Dialect, Presence, RepeatedTimes, SkippedTimes};

    let rules = [
        (SkippedTimes::RunAfterGap, RepeatedTimes::FirstPass),
        (SkippedTimes::Skip, RepeatedTimes::EachPass),
        (SkippedTimes::Skip, RepeatedTimes::LastPass),
    ];
    let expressions = [
        "0 30 2 * * *",
        "0 0,30 2,3 * * *",
        "0 15 2 * * *",
        "0 */20 2 * * *",
        "0 0 * * * *",
    ];
    // Both of Paris's changes in 2021, and Lord Howe's 30-minute ones.
    let days = [
        ("Europe/Paris", "2021-03-27T22:00:00Z"),
        ("Europe/Paris", "2021-10-30T21:00:00Z"),
        ("Australia/Lord_Howe", "2022-10-01T14:00:00Z"),
        ("Australia/Lord_Howe", "2022-04-02T13:00:00Z"),
    ];
    for (skipped, repeated) in rules {
        for scope in [ClockChangeScope::FixedTimes, ClockChangeScope::AllSchedules] {
            let dialect = Dialect::builder()
                .seconds(Presence::Optional)
                .skipped_times(skipped)
                .repeated_times(repeated)
                .clock_change_scope(scope)
                .build();
            for expression in expressions {
                let schedule = dialect.parse(expression).unwrap();
                for (name, start) in days {
                    let start = start
                        .parse::<Timestamp>()
                        .unwrap()
                        .to_zoned_datetime(zone(name));
                    let end = start.checked_add(SignedDuration::from_hours(6)).unwrap();
                    let fire_times: Vec<_> = schedule.fire_times(&start..&end).collect();
                    // Every minute of the six hours around the change.
                    let mut minute = start.clone();
                    while minute < end {
                        assert_eq!(
                            schedule.includes(&minute),
                            fire_times.contains(&minute),
                            "{expression:?} at {} with {skipped:?}, {repeated:?}, {scope:?}",
                            rfc3339(&minute),
                        );
                        minute = minute.checked_add(SignedDuration::from_mins(1)).unwrap();
                    }
                }
            }
        }
    }
}

#[test]
fn includes_agrees_with_the_search_for_days_that_depend_on_the_month() {
    for expression in [
        "0 12 L * *",
        "0 12 L-3,15W * *",
        "0 12 LW * *",
        "0 12 * * 5L,1#2",
        "0 12 13 * 5#5",
    ] {
        let schedule = common::schedule(expression);
        let start = utc("2024-01-01T00:00:00");
        let end = utc("2025-01-01T00:00:00");
        let fire_times: Vec<_> = schedule.fire_times(&start..&end).collect();
        assert!(!fire_times.is_empty(), "{expression:?}");
        // Noon on every day of 2024, and a time that is never a fire time.
        let mut day = start.clone();
        while day < end {
            let noon = day.checked_add(SignedDuration::from_hours(12)).unwrap();
            assert_eq!(
                schedule.includes(&noon),
                fire_times.contains(&noon),
                "{expression:?} at {}",
                rfc3339(&noon)
            );
            let later = noon.checked_add(SignedDuration::from_hours(1)).unwrap();
            assert!(!schedule.includes(&later), "{expression:?}");
            day = day.checked_add(SignedDuration::from_hours(24)).unwrap();
        }
    }
}
