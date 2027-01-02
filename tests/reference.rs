//! Compares the schedule search with a brute-force reference.
//!
//! The reference does not share any search code with the library. It walks
//! the calendar one day at a time (jumping over whole years and months the
//! expression excludes) and, on each day that matches, tries every hour,
//! minute and second the expression allows. The only thing it borrows
//! from the library is the parsed field sets (`schedule.hours()` and so on),
//! so a mismatch points at the search, not at the parser.
//!
//! Expressions are generated from a fixed seed, so a failure always
//! reproduces; the failure message prints the expression and the start time.
//!
//! The reference only handles fixed offsets. Daylight-saving behavior is
//! covered by the golden-file test in `tests/golden.rs`.

use cron::{DayMatching, Dialect, Presence, Schedule, TimeUnitSpec};
use jiff::civil::{date, Date, DateTime, Weekday};
use jiff::tz::{Offset, TimeZone};
use jiff::{SignedDuration, ZonedDateTime};
use std::ops::Bound;

/// The default syntax, with a seconds field first and an optional year
/// field last, and the given rule for the day fields. Sunday is 0 or 7.
fn default_with_seconds(day_matching: DayMatching) -> Dialect {
    Dialect::builder()
        .seconds(Presence::Required)
        .years(Presence::Optional)
        .day_matching(day_matching)
        .build()
}

/// A small deterministic generator (xorshift64*), so no extra dependency is
/// needed and every run sees the same expressions.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// A number in `lo..=hi`.
    fn range(&mut self, lo: u32, hi: u32) -> u32 {
        lo + (self.next() % u64::from(hi - lo + 1)) as u32
    }

    fn chance(&mut self, percent: u32) -> bool {
        self.range(1, 100) <= percent
    }
}

/// One item of a field: `*`, `n`, `a-b`, `*/k`, `a/k` or `a-b/k`.
fn field_item(rng: &mut Rng, lo: u32, hi: u32) -> String {
    let a = rng.range(lo, hi);
    let b = rng.range(a, hi);
    let k = rng.range(1, (hi - lo).clamp(1, 12));
    match rng.range(0, 5) {
        0 => "*".to_string(),
        1 => a.to_string(),
        2 => format!("{a}-{b}"),
        3 => format!("*/{k}"),
        4 => format!("{a}/{k}"),
        _ => format!("{a}-{b}/{k}"),
    }
}

/// A whole field: usually one item, sometimes a list of two or three.
fn field(rng: &mut Rng, lo: u32, hi: u32) -> String {
    let items = if rng.chance(25) { rng.range(2, 3) } else { 1 };
    (0..items)
        .map(|_| field_item(rng, lo, hi))
        .collect::<Vec<_>>()
        .join(",")
}

/// A day-of-month field with days that depend on the month, such as `L`,
/// `L-3`, `LW` or `15W`, sometimes in a list with other days.
fn field_of_month_days(rng: &mut Rng) -> String {
    let items = rng.range(1, 3);
    (0..items)
        .map(|_| match rng.range(0, 5) {
            0 => "L".to_string(),
            1 => format!("L-{}", rng.range(0, 30)),
            2 => "LW".to_string(),
            3 | 4 => format!("{}W", rng.range(1, 31)),
            _ => field_item(rng, 1, 31),
        })
        .collect::<Vec<_>>()
        .join(",")
}

/// A day-of-week field with days that depend on the month, such as `5L` or
/// `5#3`, sometimes in a list with other days.
fn field_of_week_days(rng: &mut Rng) -> String {
    let items = rng.range(1, 3);
    (0..items)
        .map(|_| match rng.range(0, 4) {
            0 => format!("{}L", rng.range(0, 7)),
            1 | 2 => format!("{}#{}", rng.range(0, 7), rng.range(1, 5)),
            _ => field_item(rng, 0, 7),
        })
        .collect::<Vec<_>>()
        .join(",")
}

/// A random 6- or 7-field expression. Fields are biased towards `*` so that
/// most expressions fire often enough to be checked several times. With
/// `month_days`, the day fields use days that depend on the month.
fn expression(rng: &mut Rng, month_days: bool, day_matching: DayMatching) -> String {
    let mut f = |lo, hi, star_percent| {
        if rng.chance(star_percent) {
            "*".to_string()
        } else {
            field(rng, lo, hi)
        }
    };
    let mut parts = vec![
        f(0, 59, 10),
        f(0, 59, 10),
        f(0, 23, 20),
        f(1, 31, 50),
        f(1, 12, 50),
        f(0, 7, 60),
    ];
    if month_days {
        // When a day must match both fields, such days in both would rarely
        // coincide, which would make the reference walk for centuries, so
        // only one field gets them.
        let in_both = day_matching == DayMatching::Either;
        if rng.chance(60) {
            parts[3] = field_of_month_days(rng);
            if !in_both {
                parts[5] = "*".to_string();
            }
        } else {
            parts[5] = field_of_week_days(rng);
            if !in_both {
                parts[3] = "*".to_string();
            } else if rng.chance(50) {
                parts[3] = field_of_month_days(rng);
            }
        }
    }
    if rng.chance(30) {
        let start = rng.range(1975, 2990);
        let end = rng.range(start, (start + 12).min(3000));
        let years = match rng.range(0, 2) {
            0 => format!("{start}-{end}"),
            1 => format!("{start}/{}", rng.range(1, 5)),
            _ => format!("{start},{end}"),
        };
        parts.push(years);
    }
    parts.join(" ")
}

/// How the reference reads an expression's day fields, beyond the values
/// the schedule's accessors report.
struct Days {
    /// Whether a day matching either day field matches, rather than only a
    /// day matching both: with `DayMatching::Either`, when neither day field
    /// starts with `*` or `?`, as in cronie.
    either: bool,
    /// The days that depend on the month in the day-of-month field, such as
    /// `L` and `15W`, which the accessors leave out.
    of_month: Vec<String>,
    /// The same for the day-of-week field, such as `5L` and `5#3`.
    of_week: Vec<String>,
}

/// Reads the day fields of `expression`. Expressions here start with a
/// seconds field, so the day fields are the fourth and sixth.
fn days(day_matching: DayMatching, expression: &str) -> Days {
    let fields: Vec<&str> = expression.split_whitespace().collect();
    let restricts = |field: &str| !field.starts_with('*') && !field.starts_with('?');
    let month_days = |field: &str| -> Vec<String> {
        field
            .split(',')
            .filter(|item| item.contains(['L', 'W', '#']))
            .map(str::to_string)
            .collect()
    };
    Days {
        either: day_matching == DayMatching::Either && restricts(fields[3]) && restricts(fields[5]),
        of_month: month_days(fields[3]),
        of_week: month_days(fields[5]),
    }
}

/// Whether `day` is the day that `item`, such as `L`, `L-3`, `LW` or `15W`,
/// stands for in its month.
fn is_day_of_month(item: &str, day: Date) -> bool {
    let last = day.last_of_month();
    let is_weekday = |d: Date| !matches!(d.weekday(), Weekday::Saturday | Weekday::Sunday);
    // The weekday in the month closest to `target`: a weekend day is never
    // more than two days from one, and a Saturday is one day from Friday,
    // so trying the nearest days first, earlier before later, finds it.
    let nearest_weekday = |target: i8| {
        [0, -1, 1, -2, 2]
            .into_iter()
            .map(|offset| target + offset)
            .filter(|d| (1..=day.days_in_month()).contains(d))
            .map(|d| day.first_of_month().with().day(d).build().unwrap())
            .find(|d| is_weekday(*d))
    };
    if item == "L" {
        day == last
    } else if item == "LW" {
        nearest_weekday(last.day()) == Some(day)
    } else if let Some(days) = item.strip_prefix("L-") {
        let days: i8 = days.parse().unwrap();
        last.day() - days == day.day()
    } else {
        let target: i8 = item.strip_suffix('W').unwrap().parse().unwrap();
        target <= day.days_in_month() && nearest_weekday(target) == Some(day)
    }
}

/// Whether `day` is the day that `item`, such as `5L` or `5#3`, stands for in
/// its month. Days of the week are numbered from Sunday as 0.
fn is_day_of_week(item: &str, day: Date) -> bool {
    // `% 7` reads 7 as Sunday, like 0.
    let weekday =
        |number: &str| Weekday::from_sunday_zero_offset(number.parse::<i8>().unwrap() % 7).unwrap();
    let nth = match item.strip_suffix('L') {
        Some(number) => (-1, weekday(number)),
        None => {
            let (number, nth) = item.split_once('#').unwrap();
            (nth.parse().unwrap(), weekday(number))
        }
    };
    day.nth_weekday_of_month(nth.0, nth.1).ok() == Some(day)
}

/// Whether the local calendar date matches the year, month and day fields.
fn date_matches(schedule: &Schedule, days: &Days, day: Date) -> bool {
    let by_month = schedule.days_of_month().includes(day.day() as u32)
        || days.of_month.iter().any(|item| is_day_of_month(item, day));
    let by_week = schedule.days_of_week().includes(day.weekday())
        || days.of_week.iter().any(|item| is_day_of_week(item, day));
    schedule.years().includes(day.year() as u32)
        && schedule.months().includes(day.month() as u32)
        && if days.either {
            by_month || by_week
        } else {
            by_month && by_week
        }
}

/// The local time `hour:minute:second` on `day`.
fn at(day: Date, hour: u32, minute: u32, second: u32) -> DateTime {
    day.at(hour as i8, minute as i8, second as i8, 0)
}

/// The first matching local time on `day` that is strictly after `after`.
/// Hours and minutes that are already too early are skipped as a whole.
fn first_on_day_after(schedule: &Schedule, day: Date, after: DateTime) -> Option<DateTime> {
    for h in schedule.hours().iter() {
        let hour_end = at(day, h, 59, 59);
        if hour_end <= after {
            continue;
        }
        for m in schedule.minutes().iter() {
            if at(day, h, m, 59) <= after {
                continue;
            }
            for s in schedule.seconds().iter() {
                let t = at(day, h, m, s);
                if t > after {
                    return Some(t);
                }
            }
        }
    }
    None
}

/// The last matching local time on `day` that is strictly before `before`.
fn last_on_day_before(schedule: &Schedule, day: Date, before: DateTime) -> Option<DateTime> {
    for h in schedule.hours().iter().rev() {
        if at(day, h, 0, 0) >= before {
            continue;
        }
        for m in schedule.minutes().iter().rev() {
            if at(day, h, m, 0) >= before {
                continue;
            }
            for s in schedule.seconds().iter().rev() {
                let t = at(day, h, m, s);
                if t < before {
                    return Some(t);
                }
            }
        }
    }
    None
}

/// The supported years, as in the library: 1970 to 3000.
const FIRST_YEAR: i16 = 1970;
const LAST_YEAR: i16 = 3000;

/// The first matching local time strictly after `after`, or `None` if there
/// is none before the end of 3000.
fn reference_next(schedule: &Schedule, days: &Days, after: DateTime) -> Option<DateTime> {
    let mut day = after.date();
    while day.year() <= LAST_YEAR {
        if !schedule.years().includes(day.year() as u32) {
            // Skip to January 1 of the next year.
            day = date(day.year() + 1, 1, 1);
        } else if !schedule.months().includes(day.month() as u32) {
            // Skip to the first day of the next month.
            day = day.last_of_month().tomorrow().ok()?;
        } else {
            if date_matches(schedule, days, day) {
                if let Some(t) = first_on_day_after(schedule, day, after) {
                    return Some(t);
                }
            }
            day = day.tomorrow().ok()?;
        }
    }
    None
}

/// The last matching local time strictly before `before`, or `None` if there
/// is none since the start of 1970.
fn reference_prev(schedule: &Schedule, days: &Days, before: DateTime) -> Option<DateTime> {
    let mut day = before.date();
    while day.year() >= FIRST_YEAR {
        if !schedule.years().includes(day.year() as u32) {
            // Skip to December 31 of the previous year.
            day = date(day.year() - 1, 12, 31);
        } else if !schedule.months().includes(day.month() as u32) {
            // Skip to the last day of the previous month.
            day = day.first_of_month().yesterday().ok()?;
        } else {
            if date_matches(schedule, days, day) {
                if let Some(t) = last_on_day_before(schedule, day, before) {
                    return Some(t);
                }
            }
            day = day.yesterday().ok()?;
        }
    }
    None
}

/// Checks one direction from `start`, following up to `steps` results.
fn check_direction(
    schedule: &Schedule,
    days: &Days,
    expression: &str,
    start: ZonedDateTime,
    forward: bool,
    steps: usize,
) {
    let mut iter = if forward {
        schedule.after(&start)
    } else {
        schedule.before(&start)
    };
    let mut expected_from = start.datetime();
    let direction = if forward { "next" } else { "prev" };
    for step in 0..steps {
        let actual = iter.next();
        let expected = if forward {
            reference_next(schedule, days, expected_from)
        } else {
            reference_prev(schedule, days, expected_from)
        };
        assert_eq!(
            actual.map(|a| a.datetime()),
            expected,
            "{direction} #{step} for {expression:?} from {start}"
        );
        match expected {
            Some(e) => expected_from = e,
            None => return,
        }
    }
}

#[test]
fn search_matches_brute_force_reference() {
    check_random_schedules(DayMatching::Both, false, 0x5EED_CAFE_F00D_0001);
}

#[test]
fn search_matches_brute_force_reference_when_either_day_field_matches() {
    check_random_schedules(DayMatching::Either, false, 0x5EED_CAFE_F00D_0003);
}

#[test]
fn search_matches_brute_force_reference_with_days_that_depend_on_the_month() {
    check_random_schedules(DayMatching::Both, true, 0x5EED_CAFE_F00D_0004);
    check_random_schedules(DayMatching::Either, true, 0x5EED_CAFE_F00D_0005);
}

/// Compares the search with the reference for random expressions, read with
/// the given rule for the day fields, and with days that depend on the month
/// if `month_days`.
fn check_random_schedules(day_matching: DayMatching, month_days: bool, seed: u64) {
    let dialect = default_with_seconds(day_matching);
    let mut rng = Rng(seed);
    let offsets = [0, 5 * 3600 + 1800, -3 * 3600];
    let mut checked = 0;
    // Days that depend on the month make the reference slower, so fewer
    // expressions are checked with them.
    let expressions = if month_days { 1500 } else { 2000 };
    for _ in 0..expressions {
        let expression = expression(&mut rng, month_days, day_matching);
        let days = days(day_matching, &expression);
        let schedule = match dialect.parse(&expression) {
            Ok(schedule) => schedule,
            // The generator can produce ranges the parser rejects (for
            // example a step larger than the field); those are not
            // interesting here.
            Err(_) => continue,
        };
        for _ in 0..3 {
            let offset = Offset::from_seconds(offsets[rng.range(0, 2) as usize]).unwrap();
            // With a year field, start within a year of an included year, so
            // that both directions cross the schedule's year boundaries,
            // where bugs like #159 occur. Otherwise, start anywhere from
            // 1975 to 2994.
            let base_year = if schedule.years().is_all() {
                rng.range(1975, 2994) as i16
            } else {
                let years: Vec<u32> = schedule.years().iter().collect();
                let year = years[rng.range(0, years.len() as u32 - 1) as usize] as i16;
                (year - 1 + rng.range(0, 2) as i16).clamp(1970, 3000)
            };
            let seconds_into_year = rng.next() % (365 * 86_400);
            let year_start = date(base_year, 1, 1)
                .at(0, 0, 0, 0)
                .to_zoned_datetime(TimeZone::UTC)
                .unwrap()
                .timestamp();
            let start = (year_start + SignedDuration::from_secs(seconds_into_year as i64))
                .to_zoned_datetime(TimeZone::fixed(offset));
            check_direction(&schedule, &days, &expression, start.clone(), true, 4);
            check_direction(&schedule, &days, &expression, start, false, 4);
            checked += 1;
        }
    }
    // Guard against a generator change that silently skips most expressions.
    // Each expression that parses gives 3 start points, so this requires
    // three quarters of them (3 * 3 / 4) to parse.
    assert!(
        checked > expressions * 9 / 4,
        "only {checked} start points were checked"
    );
}

/// The local time one second before `t`.
fn one_second_before(t: DateTime) -> DateTime {
    t.checked_sub(SignedDuration::from_secs(1)).unwrap()
}

#[test]
fn bounded_ranges_match_brute_force_reference_from_both_ends() {
    let mut rng = Rng(0x5EED_CAFE_F00D_0002);
    let zone = TimeZone::fixed(Offset::from_seconds(5 * 3600 + 1800).unwrap());
    let at = |t: DateTime| t.to_zoned_datetime(zone.clone()).unwrap();
    let mut checked = 0;
    for _ in 0..1500 {
        let expression = expression(&mut rng, false, DayMatching::Either);
        let Ok(schedule) = default_with_seconds(DayMatching::Either).parse(&expression) else {
            continue;
        };
        let days = days(DayMatching::Either, &expression);
        let base_year = if schedule.years().is_all() {
            rng.range(1975, 2994) as i16
        } else {
            let years: Vec<u32> = schedule.years().iter().collect();
            years[rng.range(0, years.len() as u32 - 1) as usize] as i16
        };
        let mut start = date(base_year, 1, 1).at(0, 0, 0, 0)
            + SignedDuration::from_secs((rng.next() % (365 * 86_400)) as i64);
        let mut end = start + SignedDuration::from_secs((rng.next() % (3 * 86_400)) as i64);
        // Half of the time, move each end onto a fire time, so that whether
        // an end is included matters.
        if rng.range(0, 1) == 1 {
            if let Some(t) = reference_next(&schedule, &days, one_second_before(start)) {
                start = t;
            }
        }
        if rng.range(0, 1) == 1 {
            if let Some(t) = reference_prev(&schedule, &days, end + SignedDuration::from_secs(1)) {
                end = t;
            }
        }
        let include_start = rng.range(0, 1) == 1;
        let include_end = rng.range(0, 1) == 1;

        // Every fire time in the range, from the reference search.
        // Ranges with too many fire times are skipped, to keep the test fast.
        let mut expected = Vec::new();
        let mut from = if include_start {
            one_second_before(start)
        } else {
            start
        };
        while let Some(t) = reference_next(&schedule, &days, from) {
            if t > end || (t == end && !include_end) || expected.len() > 300 {
                break;
            }
            expected.push(t);
            from = t;
        }
        if expected.len() > 300 {
            continue;
        }

        let bound = |t: DateTime, included: bool| {
            if included {
                Bound::Included(at(t))
            } else {
                Bound::Excluded(at(t))
            }
        };
        let range = (bound(start, include_start), bound(end, include_end));
        let label = format!(
            "{expression:?} over {range:?}",
            range = (&range.0, &range.1)
        );
        let fire_times = || schedule.fire_times(range.clone());

        let forward: Vec<_> = fire_times().map(|t| t.datetime()).collect();
        assert_eq!(forward, expected, "forward, {label}");

        let mut backward: Vec<_> = fire_times().rev().map(|t| t.datetime()).collect();
        backward.reverse();
        assert_eq!(backward, expected, "backward, {label}");

        // Taking from both ends in a random order meets in the middle,
        // without skipping or repeating a fire time.
        let mut iter = fire_times();
        let (mut front, mut back) = (Vec::new(), Vec::new());
        loop {
            let (taken, into) = if rng.range(0, 1) == 1 {
                (iter.next(), &mut front)
            } else {
                (iter.next_back(), &mut back)
            };
            match taken {
                Some(t) => into.push(t.datetime()),
                None => break,
            }
        }
        assert_eq!(iter.next(), None, "fused, {label}");
        assert_eq!(iter.next_back(), None, "fused, {label}");
        back.reverse();
        front.extend(back);
        assert_eq!(front, expected, "both ends, {label}");
        checked += 1;
    }
    assert!(checked > 1000, "only {checked} ranges were checked");
}
