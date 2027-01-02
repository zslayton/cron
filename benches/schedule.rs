//! Benchmarks for parsing schedules and searching for fire times.
//!
//! Run with `cargo bench`. To compare a change against a saved baseline:
//!
//! ```text
//! cargo bench -- --save-baseline before
//! # ...make the change...
//! cargo bench -- --baseline before
//! ```

use std::hint::black_box;

use criterion::{criterion_group, criterion_main, BenchmarkId, Criterion, Throughput};
use cron::{DayMatching, Dialect, Presence, Schedule, WeekdayNumbering};
use jiff::civil::date;
use jiff::tz::TimeZone;
use jiff::ZonedDateTime;
use std::str::FromStr;

/// Not `Dialect::quartz()`: Quartz's fields and day numbering, read
/// leniently, so `?` is optional, as in versions 0.18 and earlier. These
/// benchmarks are about schedules, not about Quartz's syntax rules.
fn lenient_quartz() -> Dialect {
    Dialect::builder()
        .seconds(Presence::Required)
        .years(Presence::Optional)
        .weekday_numbering(WeekdayNumbering::SundayIsOne)
        .day_matching(DayMatching::Both)
        .build()
}

/// A local date and time in `zone`.
fn at(
    zone: &str,
    year: i16,
    month: i8,
    day: i8,
    hour: i8,
    minute: i8,
    second: i8,
) -> ZonedDateTime {
    date(year, month, day)
        .at(hour, minute, second, 0)
        .in_tz(zone)
        .unwrap()
}

fn utc(year: i16, month: i8, day: i8) -> ZonedDateTime {
    date(year, month, day)
        .to_zoned_datetime(TimeZone::UTC)
        .unwrap()
}

fn schedule(expression: &str) -> Schedule {
    lenient_quartz().parse(expression).unwrap()
}

fn bench_parse(c: &mut Criterion) {
    let mut group = c.benchmark_group("parse");
    for (name, expression) in [
        ("every_second", "* * * * * * *"),
        (
            "lists_and_names",
            "0 30 9,12,15 1,15 May-Aug Mon,Wed,Fri 2018/2",
        ),
        ("year_range_with_step", "0 0 0 29 2 * 2024-2096/4"),
    ] {
        group.bench_with_input(BenchmarkId::from_parameter(name), expression, |b, e| {
            b.iter(|| lenient_quartz().parse(black_box(e)).unwrap())
        });
    }
    group.finish();
}

fn bench_includes(c: &mut Criterion) {
    let business_hours = schedule("0 0/15 9-17 * * Mon-Fri *");
    let hit = at("UTC", 2024, 6, 17, 9, 15, 0);
    let miss = at("UTC", 2024, 6, 17, 18, 0, 0);
    let mut group = c.benchmark_group("includes");
    group.bench_function("hit", |b| {
        b.iter(|| business_hours.includes(black_box(&hit)))
    });
    group.bench_function("miss", |b| {
        b.iter(|| business_hours.includes(black_box(&miss)))
    });
    group.finish();
}

/// Many consecutive fire times close together: the cost per fire time of
/// the search itself.
fn bench_dense(c: &mut Criterion) {
    const COUNT: usize = 2_000;
    let start = utc(2024, 1, 1);
    let mut group = c.benchmark_group("dense");
    group.throughput(Throughput::Elements(COUNT as u64));
    for (name, expression) in [
        ("every_second", "* * * * * * *"),
        ("every_15_seconds", "0/15 * * * * * *"),
    ] {
        let schedule = schedule(expression);
        group.bench_function(format!("{name}_forward"), |b| {
            b.iter(|| schedule.after(black_box(&start)).take(COUNT).last())
        });
        group.bench_function(format!("{name}_backward"), |b| {
            b.iter(|| schedule.before(black_box(&start)).take(COUNT).last())
        });
    }
    group.finish();
}

/// Fire times far apart, where the search skips over whole days, months or
/// years between them.
fn bench_sparse(c: &mut Criterion) {
    const COUNT: usize = 16;
    let mut group = c.benchmark_group("sparse");
    group.throughput(Throughput::Elements(COUNT as u64));
    for (name, expression, start) in [
        ("leap_days", "0 0 0 29 2 * 2024-2096/4", utc(2023, 1, 1)),
        ("monthly", "0 0 0 1 * * *", utc(2024, 1, 1)),
        ("friday_13th", "0 0 0 13 * Fri *", utc(1980, 1, 1)),
    ] {
        let schedule = schedule(expression);
        group.bench_function(format!("{name}_forward"), |b| {
            b.iter(|| schedule.after(black_box(&start)).take(COUNT).last())
        });
    }
    // In crontab syntax, with both day fields restricted, a day matching
    // either one fires: every 13th and every Friday.
    let friday_or_13th = Schedule::from_str("0 0 13 * Fri").unwrap();
    let start = utc(1980, 1, 1);
    group.bench_function("friday_or_13th_forward", |b| {
        b.iter(|| friday_or_13th.after(black_box(&start)).take(COUNT).last())
    });
    // Days that depend on the month, worked out for each month visited.
    for (name, expression) in [
        ("last_day", "0 0 L * *"),
        ("last_friday", "0 0 * * 5L"),
        ("nearest_weekday", "0 0 15W * *"),
    ] {
        let schedule = Schedule::from_str(expression).unwrap();
        let start = utc(1980, 1, 1);
        group.bench_function(format!("{name}_forward"), |b| {
            b.iter(|| schedule.after(black_box(&start)).take(COUNT).last())
        });
    }
    group.throughput(Throughput::Elements(1));
    let far_future = schedule("0 0 0 1 1 * 2099");
    let start = utc(1970, 1, 1);
    group.bench_function("single_year_far_ahead", |b| {
        b.iter(|| far_future.after(black_box(&start)).next())
    });
    let never = schedule("0 0 0 31 2 * *");
    group.bench_function("no_fire_time_at_all", |b| {
        b.iter(|| never.after(black_box(&start)).next())
    });
    group.finish();
}

/// Iteration across daylight-saving transitions, where local times are
/// skipped or repeated.
fn bench_dst(c: &mut Criterion) {
    const COUNT: usize = 8;
    let hourly = schedule("0 0 * * * * *");
    let quarter_hourly = schedule("0 */15 * * * * *");
    let fall_back = at("America/Los_Angeles", 2022, 11, 6, 0, 59, 59);
    let spring_forward = at("America/Los_Angeles", 2022, 3, 13, 0, 59, 59);
    let mut group = c.benchmark_group("dst");
    group.throughput(Throughput::Elements(COUNT as u64));
    group.bench_function("hourly_fall_back", |b| {
        b.iter(|| hourly.after(black_box(&fall_back)).take(COUNT).last())
    });
    group.bench_function("hourly_spring_forward", |b| {
        b.iter(|| hourly.after(black_box(&spring_forward)).take(COUNT).last())
    });
    group.bench_function("quarter_hourly_fall_back", |b| {
        b.iter(|| {
            quarter_hourly
                .after(black_box(&fall_back))
                .take(COUNT)
                .last()
        })
    });
    group.finish();
}

/// Finding one fire time with a new iterator each time, as a scheduler loop
/// does. This includes the cost of copying the schedule into the iterator.
fn bench_single_lookup(c: &mut Criterion) {
    let schedule = schedule("0 30 9,12,15 1,15 May-Aug Mon,Wed,Fri *");
    let start = utc(2024, 1, 1);
    let mut group = c.benchmark_group("single_lookup");
    group.bench_function("after_next", |b| {
        b.iter(|| schedule.after(black_box(&start)).next())
    });
    group.bench_function("before_next", |b| {
        b.iter(|| schedule.before(black_box(&start)).next())
    });
    group.bench_function("clone_schedule", |b| {
        b.iter(|| black_box(&schedule).clone())
    });
    let named_years = lenient_quartz().parse("0 0 0 29 2 * 2024-2096/4").unwrap();
    group.bench_function("clone_schedule_with_named_years", |b| {
        b.iter(|| black_box(&named_years).clone())
    });
    group.finish();
}

criterion_group!(
    benches,
    bench_parse,
    bench_includes,
    bench_dense,
    bench_sparse,
    bench_dst,
    bench_single_lookup
);
criterion_main!(benches);
