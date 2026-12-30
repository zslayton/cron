//! Helpers shared by the integration tests.

// Each test file uses a different subset of these helpers.
#![allow(dead_code)]

use cron::{Dialect, Presence, Schedule};
use jiff::civil::DateTime;
use jiff::tz::TimeZone;
use jiff::ZonedDateTime;

/// The default syntax, with an optional seconds field first and an optional
/// year field last: five fields are read as in a crontab, six start with
/// seconds, and seven also end with a year. Sunday is 0 or 7.
pub fn default_with_seconds() -> Dialect {
    Dialect::builder()
        .seconds(Presence::Optional)
        .years(Presence::Optional)
        .build()
}

/// `expression`, read with [`default_with_seconds`].
pub fn schedule(expression: &str) -> Schedule {
    default_with_seconds()
        .parse(expression)
        .unwrap_or_else(|error| panic!("{expression:?}: {error}"))
}

/// The instant written as `2020-01-31T12:00:00` in UTC.
pub fn utc(date_time: &str) -> ZonedDateTime {
    local(&TimeZone::UTC, date_time)
}

/// The local time written as `2020-01-31T12:00:00` in `time_zone`. Panics if
/// that time is repeated or skipped there.
pub fn local(time_zone: &TimeZone, date_time: &str) -> ZonedDateTime {
    let civil: DateTime = date_time
        .parse()
        .unwrap_or_else(|error| panic!("{date_time:?}: {error}"));
    time_zone
        .to_ambiguous_zoned_datetime(civil)
        .unambiguous()
        .unwrap()
}

/// The time zone named `name` in the tz database.
pub fn zone(name: &str) -> TimeZone {
    TimeZone::get(name).unwrap()
}

/// A date and time as RFC 3339 with its UTC offset, as in
/// `2022-11-06T01:00:00-07:00`, which tells apart the two passes through a
/// repeated hour.
pub fn rfc3339(date_time: &ZonedDateTime) -> String {
    date_time.strftime("%Y-%m-%dT%H:%M:%S%:z").to_string()
}

/// A date and time as `2020-01-31T12:00:00`, without its UTC offset.
pub fn civil(date_time: &ZonedDateTime) -> String {
    date_time.strftime("%Y-%m-%dT%H:%M:%S").to_string()
}

/// Asserts the first fire times of `expression` after `start`, both written
/// as `2020-01-31T12:00:00` in UTC.
#[track_caller]
pub fn assert_fires_after(expression: &str, start: &str, expected: &[&str]) {
    let fire_times: Vec<String> = schedule(expression)
        .after(utc(start))
        .take(expected.len())
        .map(|time| civil(&time))
        .collect();
    assert_eq!(fire_times, expected, "{expression:?} after {start}");
}
