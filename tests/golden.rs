//! Golden-file test for the schedule search.
//!
//! Each case below names a cron expression, a time zone and a start instant.
//! Expressions use the default syntax, with an optional seconds field first
//! and an optional year field last, and the default rules unless a case says
//! otherwise (see `Rules`).
//! The test computes the fire times strictly after that start ("next", from
//! `Schedule::after`) and strictly before it ("prev", from `Schedule::before`),
//! and compares them, as RFC 3339 text, with `tests/golden/schedules.txt`.
//!
//! The fixture records the exact results, including how daylight-saving gaps
//! and repeated hours are handled, so any change to the search, intended or
//! not, shows up as a diff of the fixture. A fire time at a clock change ends
//! with a comment saying which pass through a repeated local time it is in,
//! or that clocks went forward at that instant. The fixture is plain text and does
//! not depend on a date-time library, so the same file applies whichever
//! library the crate is built on.
//!
//! When a change in behavior is intended, regenerate the fixture and review
//! the diff:
//!
//! ```text
//! UPDATE_GOLDEN=1 cargo test --test golden
//! ```
//!
//! Time zone rules occasionally change. To keep the fixture independent of
//! which tz database version is installed, cases use past dates, or future
//! dates only in zones whose rules have been stable for decades.

use cron::{ClockChangeScope, DayMatching, Dialect, Presence, RepeatedTimes, SkippedTimes};
use jiff::tz::{AmbiguousOffset, TimeZone};
use jiff::{SignedDuration, Timestamp, ZonedDateTime};
use std::fmt::Write as _;
use std::path::PathBuf;

/// How many fire times to record in each direction unless a case says otherwise.
const DEFAULT_COUNT: usize = 6;

/// The rules a case reads its expression with, beyond the syntax.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Rules {
    /// The defaults: a day matching either day field matches, and schedules
    /// for fixed times of day handle clock changes as cronie does.
    Default,
    /// A day must match both day fields.
    BothDays,
    /// Every schedule fires at every instant its fields allow: never in a
    /// skipped period, and each time a repeated period occurs.
    EveryInstant,
    /// Clock changes are handled as Quartz does: skipped fire times don't
    /// happen, and repeated ones happen only the last time.
    Quartz,
}

impl Rules {
    /// How the fixture names these rules, or `None` for the defaults.
    fn label(self) -> Option<&'static str> {
        match self {
            Rules::Default => None,
            Rules::BothDays => Some("both day fields must match"),
            Rules::EveryInstant => Some("every instant: skip gaps, fire in each pass"),
            Rules::Quartz => Some("as Quartz: skip gaps, fire in the last pass"),
        }
    }

    /// The default syntax, with an optional seconds field first and an
    /// optional year field last: five fields are read as in a crontab, six
    /// start with seconds, and seven also end with a year. Sunday is 0 or 7.
    fn dialect(self) -> Dialect {
        let builder = Dialect::builder()
            .seconds(Presence::Optional)
            .years(Presence::Optional);
        match self {
            Rules::Default => builder.build(),
            Rules::BothDays => builder.day_matching(DayMatching::Both).build(),
            Rules::EveryInstant => builder
                .skipped_times(SkippedTimes::Skip)
                .repeated_times(RepeatedTimes::EachPass)
                .clock_change_scope(ClockChangeScope::AllSchedules)
                .build(),
            Rules::Quartz => builder
                .skipped_times(SkippedTimes::Skip)
                .repeated_times(RepeatedTimes::LastPass)
                .clock_change_scope(ClockChangeScope::AllSchedules)
                .build(),
        }
    }
}

struct Case {
    /// A short, unique identifier, shown in the fixture and in failures.
    name: &'static str,
    expression: &'static str,
    /// An IANA time zone name.
    zone: &'static str,
    /// RFC 3339, with an explicit offset so that a start inside a repeated
    /// hour is unambiguous.
    start: &'static str,
    /// Fire times to record in each direction.
    count: usize,
    rules: Rules,
}

impl Case {
    /// This case, read with `rules` instead of the defaults.
    const fn with(self, rules: Rules) -> Case {
        Case { rules, ..self }
    }
}

const fn case(
    name: &'static str,
    expression: &'static str,
    zone: &'static str,
    start: &'static str,
) -> Case {
    case_n(name, expression, zone, start, DEFAULT_COUNT)
}

const fn case_n(
    name: &'static str,
    expression: &'static str,
    zone: &'static str,
    start: &'static str,
    count: usize,
) -> Case {
    Case {
        name,
        expression,
        zone,
        start,
        count,
        rules: Rules::Default,
    }
}

const CASES: &[Case] = &[
    // ---- Basic field handling (UTC, so no offset changes) ----

    // Lists, ranges, names and a year step together, on days that match
    // both day fields.
    case(
        "lists_ranges_names_and_year_step",
        "0 30 9,12,15 1,15 May-Aug Mon,Wed,Fri 2018/2",
        "UTC",
        "2018-01-01T00:00:00Z",
    )
    .with(Rules::BothDays),
    // Every second: the smallest step, carrying across minute, hour and day.
    case(
        "every_second_across_midnight",
        "* * * * * *",
        "UTC",
        "2020-12-31T23:59:57Z",
    ),
    // A start exactly on a fire time: neither "next" nor "prev" includes the start itself.
    case(
        "start_exactly_on_a_match",
        "0 0 * * * *",
        "UTC",
        "2021-06-15T12:00:00Z",
    ),
    // A start with a fraction of a second: the previous fire time is the
    // start's own whole second, and the next one is the following second.
    case(
        "start_with_fractional_second",
        "* * * * * *",
        "UTC",
        "2021-06-15T12:00:00.500Z",
    ),
    // A minute step that does not divide 60 restarts at :00 each hour.
    case(
        "minute_step_restarts_each_hour",
        "0 */7 * * * *",
        "UTC",
        "2021-06-15T12:40:00Z",
    ),
    // A list in the seconds field.
    case(
        "seconds_list",
        "0,15,30,45 * * * * *",
        "UTC",
        "2021-06-15T12:00:10Z",
    ),
    // A step that starts partway through a range.
    case(
        "stepped_range",
        "0 10-50/20 8-18/5 * * *",
        "UTC",
        "2021-06-15T12:00:00Z",
    ),
    // Day 31 skips the months that do not have one.
    case(
        "day_31_skips_short_months",
        "0 0 0 31 * *",
        "UTC",
        "2021-01-15T00:00:00Z",
    ),
    // February 29 only fires in leap years, so each step crosses several years.
    case(
        "february_29_leap_years_only",
        "0 0 0 29 2 *",
        "UTC",
        "2021-03-01T00:00:00Z",
    ),
    // 2100 is not a leap year (divisible by 100 but not 400), so only 2096 matches.
    case(
        "february_29_century_rule",
        "0 0 0 29 2 * 2090-2100",
        "UTC",
        "2093-01-01T00:00:00Z",
    ),
    // February 30 never exists: both directions must end without a result, not loop or panic.
    case(
        "february_30_never_fires",
        "0 0 0 30 2 *",
        "UTC",
        "2021-01-01T00:00:00Z",
    ),
    // Numeric day of week follows crontab: 0 is Sunday.
    case(
        "day_of_week_0_is_sunday",
        "0 0 12 * * 0",
        "UTC",
        "2021-06-15T00:00:00Z",
    ),
    // A day-of-week range by name.
    case(
        "day_of_week_range_by_name",
        "0 0 17 * * Mon-Sat",
        "UTC",
        "2021-06-18T18:00:00Z",
    ),
    // `?` in the day-of-week field means any day, as in Quartz.
    case(
        "question_mark_day_of_week",
        "0 0 9 1 * ?",
        "UTC",
        "2021-06-15T00:00:00Z",
    ),
    // Month names, including a range by name.
    case(
        "month_names",
        "0 0 0 1 Jan,Apr-Jun *",
        "UTC",
        "2021-03-15T00:00:00Z",
    ),
    // Crossing a year boundary forward from the last second of the year.
    case(
        "new_year_forward",
        "0 0 0 1 1 *",
        "UTC",
        "2019-12-31T23:59:59Z",
    ),
    // ---- The year field ----

    // A bounded year range: the search stops after the last year and before the first.
    case(
        "year_range_ends",
        "0 0 0 1 1 * 2030-2032",
        "UTC",
        "2031-06-01T00:00:00Z",
    ),
    // A year step from the earliest supported year, 1970.
    case(
        "year_step_from_1970",
        "0 0 0 1 1 * 1970/10",
        "UTC",
        "2001-01-01T00:00:00Z",
    ),
    // A single named year: nothing comes after its last fire time, or before
    // its first.
    case(
        "single_named_year",
        "0 0 0 31 12 * 2100",
        "UTC",
        "2099-01-01T00:00:00Z",
    ),
    // 3000 is the last year an expression can name.
    case(
        "last_nameable_year",
        "0 0 0 31 12 * 2997-3000",
        "UTC",
        "2998-06-01T00:00:00Z",
    ),
    // A year step without an end runs up to 3000: 2980, 2987, 2994, but not
    // 3001.
    case(
        "open_year_step_ends_with_3000",
        "0 0 0 1 1 * 2980/7",
        "UTC",
        "2990-06-01T00:00:00Z",
    ),
    // Schedules end with 3000: nothing comes after its last fire time.
    case(
        "any_year_ends_with_3000",
        "0 0 0 1 1,7 *",
        "UTC",
        "2998-03-01T00:00:00Z",
    ),
    // A start after 3000: nothing comes after it, and going back starts from
    // the end of 3000.
    case(
        "start_after_last_year",
        "0 0 0 1 1 *",
        "UTC",
        "3050-06-01T00:00:00Z",
    ),
    // Regression for #159: going back into an earlier year must not keep the
    // starting month and day as limits.
    case(
        "issue_159_previous_year_later_month",
        "0 5 17 27 10 ? 2021",
        "UTC",
        "2022-06-01T00:00:00Z",
    ),
    // Regression for #159: the last fire time of an earlier year is its last day.
    case(
        "issue_159_previous_year_last_day",
        "0 0 12 * * * 2020",
        "UTC",
        "2027-05-09T18:28:50Z",
    ),
    // Regression for #159: an earlier year must not be skipped when the
    // starting month is not part of the schedule.
    case(
        "issue_159_previous_year_not_skipped",
        "0 0 0 1 May,Aug-Dec * 1970/10",
        "UTC",
        "2025-01-31T01:01:36Z",
    ),
    // ---- Fixed offsets ----

    // A half-hour offset with no daylight saving: fire times are in local time, not UTC.
    case(
        "half_hour_offset_kolkata",
        "0 0 9 * * *",
        "Asia/Kolkata",
        "2021-06-15T00:00:00+05:30",
    ),
    // A POSIX-style zone name (note the inverted sign: Etc/GMT+3 is UTC-3).
    case(
        "posix_style_fixed_zone",
        "0 30 23 * * *",
        "Etc/GMT+3",
        "2021-06-15T00:00:00-03:00",
    ),
    // ---- Clocks going forward (a gap in local time) ----

    // Hourly in Paris: 02:00 does not exist on 2021-03-28 and is skipped.
    case(
        "paris_spring_forward_hourly",
        "0 0 * * * *",
        "Europe/Paris",
        "2021-03-28T00:30:00+01:00",
    ),
    // Daily at 02:30 in Paris: 2021-03-28 has no 02:30, so the schedule
    // fires when the clocks go forward, at 03:00.
    case(
        "paris_spring_forward_daily_in_gap",
        "0 30 2 * * *",
        "Europe/Paris",
        "2021-03-26T12:00:00+01:00",
    ),
    // Every 10 minutes on Lord Howe Island, where clocks jump 30 minutes (02:00 to 02:30).
    case_n(
        "lord_howe_spring_forward_half_hour",
        "0 */10 * * * *",
        "Australia/Lord_Howe",
        "2022-10-02T01:35:00+10:30",
        10,
    ),
    // Midnight does not exist in Sao Paulo on 2018-11-04 (00:00 to 01:00), so
    // a midnight schedule fires at 01:00 that day.
    case(
        "sao_paulo_midnight_gap",
        "0 0 0 * * *",
        "America/Sao_Paulo",
        "2018-11-02T12:00:00-03:00",
    ),
    // Samoa skipped 2011-12-30 entirely when it moved across the date line.
    // Noon on that day fires when the clocks jumped, at midnight starting
    // 2011-12-31.
    case(
        "apia_skipped_day",
        "0 0 12 * * *",
        "Pacific/Apia",
        "2011-12-28T00:00:00-10:00",
    ),
    // ---- Clocks going back (a repeated hour) ----

    // Every 15 minutes in Paris: both passes through 02:xx appear, first
    // +02:00, then +01:00, in chronological order.
    case_n(
        "paris_fall_back_quarter_hours",
        "0 */15 * * * *",
        "Europe/Paris",
        "2021-10-31T01:40:00+02:00",
        12,
    ),
    // Daily at 02:30 in Paris on the fall-back day: 02:30 happens twice, and
    // the schedule fires only the first time.
    case(
        "paris_fall_back_daily_in_repeated_hour",
        "0 30 2 * * *",
        "Europe/Paris",
        "2021-10-29T12:00:00+02:00",
    ),
    // Starting inside the first pass of the repeated hour (+02:00).
    case(
        "paris_start_in_first_pass",
        "0 */20 * * * *",
        "Europe/Paris",
        "2021-10-31T02:50:00+02:00",
    ),
    // Starting inside the second pass of the repeated hour (+01:00): the
    // previous fire times must include the end of the first pass.
    case(
        "paris_start_in_second_pass",
        "0 */20 * * * *",
        "Europe/Paris",
        "2021-10-31T02:10:00+01:00",
    ),
    // Regression for #156: in Africa/Ceuta the two passes through the repeated
    // hour must not be interleaved.
    case_n(
        "issue_156_ceuta_fall_back",
        "0 */15 * * * *",
        "Africa/Ceuta",
        "2019-10-27T01:30:00+02:00",
        12,
    ),
    // Daily at 01:30 in New York on the fall-back day: 01:30 happens twice,
    // and the schedule fires only the first time.
    case(
        "new_york_fall_back_daily",
        "0 30 1 * * *",
        "America/New_York",
        "2022-11-05T12:00:00-04:00",
    ),
    // Lord Howe Island turns clocks back 30 minutes (02:00 to 01:30): only
    // 01:30 to 02:00 repeats.
    case_n(
        "lord_howe_fall_back_half_hour",
        "0 */10 * * * *",
        "Australia/Lord_Howe",
        "2022-04-03T01:15:00+11:00",
        10,
    ),
    // Troll station (Antarctica) turns clocks back two hours (03:00 +02:00 to
    // 01:00 +00:00), so the repeated period spans two clock hours. Starting
    // late in the first pass, the next hourly fire time is 01:00 in the
    // second pass, even though 01:00 is two clock hours earlier.
    case(
        "troll_two_hour_fall_back",
        "0 0 * * * *",
        "Antarctica/Troll",
        "2022-10-30T02:30:00+02:00",
    ),
    // Southern hemisphere: Sydney turns clocks back in April.
    case_n(
        "sydney_fall_back",
        "0 0,30 * * * *",
        "Australia/Sydney",
        "2022-04-03T01:15:00+11:00",
        8,
    ),
    // Santiago turned clocks back at midnight (2019-04-07 00:00 to 2019-04-06
    // 23:00), so the date itself repeats an hour. 23:00 fires only the first
    // time.
    case(
        "santiago_fall_back_at_midnight",
        "0 0 0,23 * * *",
        "America/Santiago",
        "2019-04-05T12:00:00-03:00",
    ),
    // ---- Longer periods across offset changes ----

    // Weekly on Sunday at 02:30 in Paris, across both 2021 offset changes:
    // at 03:00 on the day clocks go forward, and once on the day they go
    // back.
    case_n(
        "paris_weekly_across_both_changes",
        "0 30 2 * * Sun",
        "Europe/Paris",
        "2021-03-14T00:00:00+01:00",
        34,
    ),
    // Monthly on the 1st at midnight in New York, across offset changes and a year boundary.
    case_n(
        "new_york_monthly_across_year",
        "0 0 0 1 * *",
        "America/New_York",
        "2022-10-15T00:00:00-04:00",
        8,
    ),
    // A date decades ahead, in a zone whose rules (EU, since 1996) have not
    // changed: offset changes that far ahead come from the zone's recurring
    // rule rather than from a list of known transitions.
    case(
        "paris_future_fall_back",
        "0 0 * * * *",
        "Europe/Paris",
        "2087-10-26T01:30:00+02:00",
    ),
    // ---- The rules for clock changes ----

    // With the default rules, a fixed-time schedule whose time is skipped
    // fires when the clocks go forward: 02:30 on 2021-03-28 in Paris fires
    // at 03:00. With every-instant rules, it doesn't fire that day.
    case(
        "paris_spring_forward_daily_in_gap_every_instant",
        "0 30 2 * * *",
        "Europe/Paris",
        "2021-03-26T12:00:00+01:00",
    )
    .with(Rules::EveryInstant),
    // Several fixed times skipped by the same change fire once, together,
    // at 03:00, which is itself a fire time. Starting after the change shows
    // the same going backward.
    case(
        "paris_spring_forward_several_fixed_times_in_gap",
        "0 0,30 2,3 * * *",
        "Europe/Paris",
        "2021-03-28T03:15:00+02:00",
    ),
    // A range of hours is still a fixed time of day: on the fall-back day,
    // 02:00 fires only in the first pass.
    case(
        "paris_fall_back_hour_range_is_fixed_time",
        "0 0 1-3 * * *",
        "Europe/Paris",
        "2021-10-30T12:00:00+02:00",
    ),
    // The same daily 02:30 on the fall-back day, under each rule for
    // repeated times: first pass by default, each pass, and last pass.
    case(
        "paris_fall_back_daily_every_instant",
        "0 30 2 * * *",
        "Europe/Paris",
        "2021-10-29T12:00:00+02:00",
    )
    .with(Rules::EveryInstant),
    case(
        "paris_fall_back_daily_as_quartz",
        "0 30 2 * * *",
        "Europe/Paris",
        "2021-10-29T12:00:00+02:00",
    )
    .with(Rules::Quartz),
    // A minute field starting with `*` makes the schedule not a fixed time
    // of day, so it fires at every instant its fields allow: nothing in the
    // skipped hour, and both passes of the repeated one.
    case(
        "paris_spring_forward_star_minutes_not_fixed_time",
        "0 */20 2 * * *",
        "Europe/Paris",
        "2021-03-27T12:00:00+01:00",
    ),
    case_n(
        "paris_fall_back_star_minutes_not_fixed_time",
        "0 */20 2 * * *",
        "Europe/Paris",
        "2021-10-30T12:00:00+02:00",
        8,
    ),
    // So does a seconds field starting with `*`.
    case(
        "paris_spring_forward_star_seconds_not_fixed_time",
        "*/20 30 2 * * *",
        "Europe/Paris",
        "2021-03-27T12:00:00+01:00",
    ),
    // Quartz's rules apply to every schedule: every 15 minutes fires only in
    // the last pass of the repeated hour.
    case_n(
        "paris_fall_back_quarter_hours_as_quartz",
        "0 */15 * * * *",
        "Europe/Paris",
        "2021-10-31T01:40:00+02:00",
        8,
    )
    .with(Rules::Quartz),
    // Lord Howe Island's clocks jump 30 minutes, from 02:00 to 02:30: a
    // fixed time of 02:15 fires at 02:30.
    case(
        "lord_howe_spring_forward_fixed_time",
        "0 15 2 * * *",
        "Australia/Lord_Howe",
        "2022-10-01T12:00:00+10:30",
    ),
    // ---- Days that depend on the month ----

    // The last day of February, across leap years.
    case(
        "last_day_of_february",
        "0 0 12 L 2 *",
        "UTC",
        "2023-01-01T00:00:00Z",
    ),
    // Two days before the last day of each month.
    case(
        "two_days_before_the_last",
        "0 12 L-2 * *",
        "UTC",
        "2024-01-15T00:00:00Z",
    ),
    // The weekday nearest the 1st and the last weekday stay in their month:
    // 2024-06-01 is a Saturday, so 1W is Monday the 3rd, and 2024-06-30 is a
    // Sunday, so LW is Friday the 28th.
    case_n(
        "nearest_weekdays_at_the_edges_of_a_month",
        "0 12 1W,LW * *",
        "UTC",
        "2024-05-15T00:00:00Z",
        8,
    ),
    // A fifth Friday happens in only some months.
    case_n(
        "fifth_friday",
        "0 12 * * 5#5",
        "UTC",
        "2024-01-01T00:00:00Z",
        8,
    ),
    // The last Sunday of March is when clocks go forward in Paris, so 02:30
    // on that day is always skipped, and fires at 03:00.
    case(
        "paris_last_sunday_of_march_in_gap",
        "30 2 * 3 0L",
        "Europe/Paris",
        "2021-01-01T00:00:00+01:00",
    ),
    // The last Sunday of October is when they go back, so 02:30 happens
    // twice, and fires the first time.
    case(
        "paris_last_sunday_of_october_in_repeated_hour",
        "30 2 * 10 0L",
        "Europe/Paris",
        "2021-01-01T00:00:00+01:00",
    ),
    // Both day fields restrict the days, so either can match: the 13th, or
    // the last Friday.
    case_n(
        "either_day_field_with_a_last_weekday",
        "0 12 13 * 5L",
        "UTC",
        "2024-01-01T00:00:00Z",
        8,
    ),
    // ---- Combining the day-of-month and day-of-week fields ----

    // With both day fields restricted, a day that matches either fires:
    // every 13th and every Friday. January 2023 has Fridays on the 6th,
    // 13th, 20th and 27th, and the 13th is one of them.
    case_n(
        "either_day_field_matches",
        "0 12 13 * 5",
        "UTC",
        "2023-01-01T00:00:00Z",
        8,
    ),
    // The same days read with the rule that both must match: only Friday
    // the 13th.
    case_n(
        "both_day_fields_must_match",
        "0 12 13 * 5",
        "UTC",
        "2023-01-01T00:00:00Z",
        4,
    )
    .with(Rules::BothDays),
    // A day field that starts with `*` doesn't restrict the days, even with
    // a step, so both fields must match: Mondays that fall on odd days.
    case_n(
        "star_step_day_field_needs_both",
        "0 12 */2 * 1",
        "UTC",
        "2023-01-01T00:00:00Z",
        6,
    ),
    // The same odd days written as a range do restrict the days, so either
    // field can match: every odd day, and every Monday.
    case_n(
        "range_step_day_field_allows_either",
        "0 12 1-31/2 * 1",
        "UTC",
        "2023-01-01T00:00:00Z",
        10,
    ),
    // Either rule across a clock-forward gap in New York: 02:30 on the 13th
    // or on Sundays. Sunday 2023-03-12 has no 02:30, so it fires at 03:00,
    // and Monday the 13th still fires.
    case_n(
        "either_day_field_across_gap",
        "30 2 13 * 0",
        "America/New_York",
        "2023-03-04T00:00:00-05:00",
        4,
    ),
];

fn fixture_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/schedules.txt")
}

/// Formats a date and time as RFC 3339 with its UTC offset, as in
/// `2021-10-31T02:30:00+01:00`. UTC is written `+00:00`, and a fraction of a
/// second is written in groups of three digits (`.500`, not `.5`).
fn rfc3339(t: &ZonedDateTime) -> String {
    let nanos = t.subsec_nanosecond();
    let fraction = if nanos == 0 {
        String::new()
    } else if nanos % 1_000_000 == 0 {
        format!(".{:03}", nanos / 1_000_000)
    } else if nanos % 1_000 == 0 {
        format!(".{:06}", nanos / 1_000)
    } else {
        format!(".{nanos:09}")
    };
    format!(
        "{}{fraction}{}",
        t.strftime("%Y-%m-%dT%H:%M:%S"),
        t.strftime("%:z")
    )
}

/// A note on a fire time at a clock change, or `None` for any other time:
/// the pass through a repeated local time that it's in, or the jump it
/// follows when clocks went forward at that instant, which is where skipped
/// fire times can move.
fn clock_change_note(t: &ZonedDateTime) -> Option<String> {
    let time_zone = t.time_zone();
    if let AmbiguousOffset::Fold { before, .. } =
        time_zone.to_ambiguous_timestamp(t.datetime()).offset()
    {
        let pass = if t.offset() == before {
            "first"
        } else {
            "second"
        };
        return Some(format!("repeated local time, {pass} pass"));
    }
    let just_before = t
        .timestamp()
        .checked_sub(SignedDuration::from_nanos(1))
        .ok()?;
    let offset_before = time_zone.to_offset(just_before);
    if offset_before >= t.offset() {
        return None;
    }
    // The clock read `from` just before this instant, and jumped to `to`.
    let from = offset_before.to_datetime(t.timestamp());
    let to = t.datetime();
    let format = if from.date() == to.date() {
        "%H:%M"
    } else {
        "%Y-%m-%d %H:%M"
    };
    Some(format!(
        "clocks went forward from {} to {}",
        from.strftime(format),
        to.strftime(format)
    ))
}

/// Formats every case's results in the fixture's text format.
fn render() -> String {
    let mut out = String::new();
    writeln!(
        out,
        "# Generated by tests/golden.rs. Regenerate with:\n\
         #   UPDATE_GOLDEN=1 cargo test --test golden\n\
         # Review any diff: a change here is a change in behavior."
    )
    .unwrap();
    for case in CASES {
        let tz = TimeZone::get(case.zone).unwrap_or_else(|e| panic!("case {}: {e}", case.name));
        let schedule = case
            .rules
            .dialect()
            .parse(case.expression)
            .unwrap_or_else(|e| panic!("case {}: {e}", case.name));
        let start = case
            .start
            .parse::<Timestamp>()
            .unwrap_or_else(|e| panic!("case {}: {e}", case.name))
            .to_zoned_datetime(tz);
        // The offset written in the case must be the zone's offset at that
        // instant. Otherwise the local time is not the one the comment
        // describes, for example the wrong pass through a repeated hour.
        let written = case.start.replace('Z', "+00:00");
        assert_eq!(
            rfc3339(&start),
            written,
            "case {}: start offset does not match {} at that instant",
            case.name,
            case.zone
        );

        writeln!(out).unwrap();
        writeln!(out, "== {}", case.name).unwrap();
        if let Some(label) = case.rules.label() {
            writeln!(out, "rules: {label}").unwrap();
        }
        writeln!(out, "expression: {}", case.expression).unwrap();
        writeln!(out, "zone: {}", case.zone).unwrap();
        writeln!(out, "start: {}", rfc3339(&start)).unwrap();

        let next: Vec<_> = schedule.after(&start).take(case.count).collect();
        let prev: Vec<_> = schedule.before(start).take(case.count).collect();
        for (label, times) in [("next", next), ("prev", prev)] {
            if times.is_empty() {
                writeln!(out, "{label}: none").unwrap();
            }
            for t in times {
                match clock_change_note(&t) {
                    Some(note) => writeln!(out, "{label}: {}  # {note}", rfc3339(&t)),
                    None => writeln!(out, "{label}: {}", rfc3339(&t)),
                }
                .unwrap();
            }
        }
    }
    out
}

#[test]
fn case_names_are_unique() {
    let mut names: Vec<_> = CASES.iter().map(|c| c.name).collect();
    names.sort();
    let before = names.len();
    names.dedup();
    assert_eq!(before, names.len(), "duplicate case name");
}

#[test]
fn schedules_match_golden_file() {
    let actual = render();
    let path = fixture_path();
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, &actual).unwrap();
        return;
    }
    let expected = std::fs::read_to_string(&path).unwrap_or_else(|e| {
        panic!(
            "cannot read {}: {e}\nGenerate it with UPDATE_GOLDEN=1 cargo test --test golden",
            path.display()
        )
    });
    if actual != expected {
        // Report the first difference with the case it belongs to, which is
        // easier to act on than two long strings.
        let mut case_name = "(header)";
        for (line_no, pair) in actual.lines().zip(expected.lines()).enumerate() {
            if let Some(name) = pair.1.strip_prefix("== ") {
                case_name = name;
            }
            if pair.0 != pair.1 {
                panic!(
                    "golden file differs at line {} in case {case_name}\n  \
                     expected: {}\n    actual: {}\n\
                     If the change is intended, run UPDATE_GOLDEN=1 cargo test --test golden \
                     and review the diff.",
                    line_no + 1,
                    pair.1,
                    pair.0
                );
            }
        }
        panic!(
            "golden file has {} lines but the output has {}",
            expected.lines().count(),
            actual.lines().count()
        );
    }
}
