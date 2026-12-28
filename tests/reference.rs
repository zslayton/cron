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

use chrono::{
    DateTime, Datelike, Duration, FixedOffset, Months, NaiveDate, NaiveDateTime, TimeZone,
};
use cron::{Schedule, TimeUnitSpec};
use std::str::FromStr;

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

/// A random 6- or 7-field expression. Fields are biased towards `*` so that
/// most expressions fire often enough to be checked several times.
fn expression(rng: &mut Rng) -> String {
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
        f(1, 7, 60),
    ];
    if rng.chance(30) {
        let start = rng.range(1975, 2090);
        let end = rng.range(start, (start + 12).min(2100));
        let years = match rng.range(0, 2) {
            0 => format!("{start}-{end}"),
            1 => format!("{start}/{}", rng.range(1, 5)),
            _ => format!("{start},{end}"),
        };
        parts.push(years);
    }
    parts.join(" ")
}

/// Whether the local calendar date matches the year, month and day fields.
fn date_matches(schedule: &Schedule, date: NaiveDate) -> bool {
    schedule.years().includes(date.year() as u32)
        && schedule.months().includes(date.month())
        && schedule.days_of_month().includes(date.day())
        && schedule
            .days_of_week()
            .includes(date.weekday().number_from_sunday())
}

/// The first matching local time on `date` that is strictly after `after`.
/// Hours and minutes that are already too early are skipped as a whole.
fn first_on_day_after(
    schedule: &Schedule,
    date: NaiveDate,
    after: NaiveDateTime,
) -> Option<NaiveDateTime> {
    for h in schedule.hours().iter() {
        let hour_end = date.and_hms_opt(h, 59, 59).unwrap();
        if hour_end <= after {
            continue;
        }
        for m in schedule.minutes().iter() {
            if date.and_hms_opt(h, m, 59).unwrap() <= after {
                continue;
            }
            for s in schedule.seconds().iter() {
                let t = date.and_hms_opt(h, m, s).unwrap();
                if t > after {
                    return Some(t);
                }
            }
        }
    }
    None
}

/// The last matching local time on `date` that is strictly before `before`.
fn last_on_day_before(
    schedule: &Schedule,
    date: NaiveDate,
    before: NaiveDateTime,
) -> Option<NaiveDateTime> {
    for h in schedule.hours().iter().rev() {
        if date.and_hms_opt(h, 0, 0).unwrap() >= before {
            continue;
        }
        for m in schedule.minutes().iter().rev() {
            if date.and_hms_opt(h, m, 0).unwrap() >= before {
                continue;
            }
            for s in schedule.seconds().iter().rev() {
                let t = date.and_hms_opt(h, m, s).unwrap();
                if t < before {
                    return Some(t);
                }
            }
        }
    }
    None
}

/// The supported years, as in the library: 1970 to 2100.
const FIRST_YEAR: i32 = 1970;
const LAST_YEAR: i32 = 2100;

/// The first matching local time strictly after `after`, or `None` if there
/// is none before the end of 2100.
fn reference_next(schedule: &Schedule, after: NaiveDateTime) -> Option<NaiveDateTime> {
    let mut date = after.date();
    while date.year() <= LAST_YEAR {
        if !schedule.years().includes(date.year() as u32) {
            // Skip to January 1 of the next year.
            date = NaiveDate::from_ymd_opt(date.year() + 1, 1, 1)?;
        } else if !schedule.months().includes(date.month()) {
            // Skip to the first day of the next month.
            date = date.with_day(1)?.checked_add_months(Months::new(1))?;
        } else {
            if date_matches(schedule, date) {
                if let Some(t) = first_on_day_after(schedule, date, after) {
                    return Some(t);
                }
            }
            date = date.succ_opt()?;
        }
    }
    None
}

/// The last matching local time strictly before `before`, or `None` if there
/// is none since the start of 1970.
fn reference_prev(schedule: &Schedule, before: NaiveDateTime) -> Option<NaiveDateTime> {
    let mut date = before.date();
    while date.year() >= FIRST_YEAR {
        if !schedule.years().includes(date.year() as u32) {
            // Skip to December 31 of the previous year.
            date = NaiveDate::from_ymd_opt(date.year() - 1, 12, 31)?;
        } else if !schedule.months().includes(date.month()) {
            // Skip to the last day of the previous month.
            date = date.with_day(1)?.pred_opt()?;
        } else {
            if date_matches(schedule, date) {
                if let Some(t) = last_on_day_before(schedule, date, before) {
                    return Some(t);
                }
            }
            date = date.pred_opt()?;
        }
    }
    None
}

/// Checks one direction from `start`, following up to `steps` results.
fn check_direction(
    schedule: &Schedule,
    expression: &str,
    start: DateTime<FixedOffset>,
    forward: bool,
    steps: usize,
) {
    let mut iter = schedule.after(&start);
    let mut expected_from = start.naive_local();
    let direction = if forward { "next" } else { "prev" };
    for step in 0..steps {
        let actual = if forward {
            iter.next()
        } else {
            iter.next_back()
        };
        let expected = if forward {
            reference_next(schedule, expected_from)
        } else {
            reference_prev(schedule, expected_from)
        };
        assert_eq!(
            actual.map(|a| a.naive_local()),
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
    let mut rng = Rng(0x5EED_CAFE_F00D_0001);
    let offsets = [0, 5 * 3600 + 1800, -3 * 3600];
    let mut checked = 0;
    for _ in 0..2000 {
        let expression = expression(&mut rng);
        let schedule = match Schedule::from_str(&expression) {
            Ok(schedule) => schedule,
            // The generator can produce ranges the parser rejects (for
            // example a step larger than the field); those are not
            // interesting here.
            Err(_) => continue,
        };
        for _ in 0..3 {
            let offset = FixedOffset::east_opt(offsets[rng.range(0, 2) as usize]).unwrap();
            // With a year field, start within a year of an included year, so
            // that both directions cross the schedule's year boundaries,
            // where bugs like #159 occur. Otherwise, start anywhere from
            // 1975 to 2094.
            let base_year = if schedule.years().is_all() {
                rng.range(1975, 2094) as i32
            } else {
                let years: Vec<u32> = schedule.years().iter().collect();
                let year = years[rng.range(0, years.len() as u32 - 1) as usize] as i32;
                (year - 1 + rng.range(0, 2) as i32).clamp(1970, 2099)
            };
            let seconds_into_year = rng.next() % (365 * 86_400);
            let start = offset.from_utc_datetime(
                &(NaiveDate::from_ymd_opt(base_year, 1, 1)
                    .unwrap()
                    .and_hms_opt(0, 0, 0)
                    .unwrap()
                    + Duration::seconds(seconds_into_year as i64)),
            );
            check_direction(&schedule, &expression, start, true, 4);
            check_direction(&schedule, &expression, start, false, 4);
            checked += 1;
        }
    }
    // Guard against a generator change that silently skips most expressions.
    assert!(checked > 4500, "only {checked} start points were checked");
}
