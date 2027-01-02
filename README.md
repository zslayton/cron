# cron [![Rust](https://github.com/zslayton/cron/workflows/Rust/badge.svg)](https://github.com/zslayton/cron/actions) [![](https://img.shields.io/crates/v/cron.svg)](https://crates.io/crates/cron) [![](https://docs.rs/cron/badge.svg)](https://docs.rs/cron)
A cron expression parser, built on [jiff](https://docs.rs/jiff). Requires Rust 1.87 or newer.

```rust
use cron::Schedule;
use jiff::civil::date;
use jiff::tz::TimeZone;
use std::str::FromStr;

fn main() {
  //               min   hour   day of month   month   day of week
  let expression = "30   9,12,15     1,15       May-Aug       *";
  let schedule = Schedule::from_str(expression).unwrap();
  let start = date(2018, 1, 1).to_zoned_datetime(TimeZone::UTC).unwrap();
  println!("Fire times after {start}:");
  for datetime in schedule.after(start).take(10) {
    println!("-> {datetime}");
  }
}

/*
Fire times after 2018-01-01T00:00:00+00:00[UTC]:
-> 2018-05-01T09:30:00+00:00[UTC]
-> 2018-05-01T12:30:00+00:00[UTC]
-> 2018-05-01T15:30:00+00:00[UTC]
-> 2018-05-15T09:30:00+00:00[UTC]
-> 2018-05-15T12:30:00+00:00[UTC]
-> 2018-05-15T15:30:00+00:00[UTC]
-> 2018-06-01T09:30:00+00:00[UTC]
-> 2018-06-01T12:30:00+00:00[UTC]
-> 2018-06-01T15:30:00+00:00[UTC]
-> 2018-06-15T09:30:00+00:00[UTC]
*/
```

To start from the current time, use `schedule.upcoming(time_zone)`, for
example `schedule.upcoming(TimeZone::system())`. To follow another zone's
clock, start in that zone:

```rust
// Midnight in Jakarta, whatever the system's time zone.
let jakarta = TimeZone::get("Asia/Jakarta")?;
let next_midnight = Schedule::from_str("0 0 * * *")?.upcoming(jakarta).next();
```

Other ways to query a schedule:

```rust
// The next fire time strictly after `t`, and the most recent one strictly before it.
let next = schedule.after(&t).next();
let prev = schedule.before(&t).next();

// Fire times within a range, which can be iterated from either end.
// `start..end` includes `start` and excludes `end`; `..=end` includes `end`.
let in_range: Vec<_> = schedule.fire_times(start..end).collect();
let latest_first: Vec<_> = schedule.fire_times(..=t).rev().take(3).collect();
```

A schedule is evaluated in the time zone of the starting time: `30 9 * * *`
fires at 09:30 local time there. Around clock changes, the default follows
cronie: a schedule for a fixed time of day, such as `30 2 * * *`, fires at
03:00 on a day when clocks go forward from 02:00 to 03:00, and once, the first
time, on a day when 02:30 happens twice. A schedule whose minute or hour
field starts with `*`, such as `*/15 * * * *`, fires at every instant its
fields allow: not at all in the skipped hour, and in each pass through the
repeated one. `Dialect::builder()` can choose other rules, and
`Dialect::quartz()` follows Quartz.

Schedules fire from 1970 to the year 3000, and in dialects with a year field,
such as Quartz's `0 0 12 1 1 ? 2030-2040`, an expression can name any year in
that range.

## Syntax and dialects

Expressions are read as in a crontab: five fields (minutes, hours, day of
month, month and day of week), with Sunday as 0 or 7, names such as `Mon` and
`Aug`, ranges, lists and steps. `?` means any day in the day fields, and the
shortcuts `@yearly`, `@annually`, `@monthly`, `@weekly`, `@daily`,
`@midnight` and `@hourly` are accepted.

As in a crontab, when both the day-of-month and day-of-week fields restrict
the days, a day matching either one fires: `0 0 13 * 5` runs on every 13th
and every Friday. A field that starts with `*` or `?` doesn't restrict the
days, even with a step, so `0 0 */2 * 1` runs only on Mondays that fall on
odd days.

The day fields also accept days that depend on the month, as in Quartz:

| Field | Syntax | Means |
|---|---|---|
| Day of month | `L` | the last day of the month |
| Day of month | `L-3` | three days before the last day |
| Day of month | `15W` | the weekday (Monday to Friday) nearest the 15th, in the same month |
| Day of month | `LW` | the last weekday of the month |
| Day of week | `5L` or `FRIL` | the last Friday of the month |
| Day of week | `5#3` or `FRI#3` | the third Friday of the month |

So `0 0 L * *` runs at midnight on the last day of every month, and
`0 9 * * 1#1` at 9:00 on the first Monday. cronie doesn't read them, so
`Dialect::crontab()` rejects them.

The default also accepts syntax from other dialects whose meaning is
unambiguous, such as `?` and full names like `monday`. A `Dialect` reads
expressions with other conventions:

- `Dialect::crontab()` accepts exactly what a crontab accepts, as cronie
  reads it.
- `Dialect::quartz()` accepts exactly what Quartz accepts: a seconds field,
  an optional year field, Sunday as 1, and `?` in exactly one of the day
  fields. In the day-of-week field, `L` on its own means Saturday.
- `Dialect::builder()` starts from the default conventions and changes the
  ones given.

```rust
use cron::{Dialect, Presence};

let schedule = Dialect::quartz().parse("0 30 9 ? * 2-6").unwrap(); // Monday to Friday

// A crontab expression with a seconds field.
let with_seconds = Dialect::builder().seconds(Presence::Required).build();
let schedule = with_seconds.parse("15 30 9 * * 1-5").unwrap();
```

With the `serde` feature, a schedule serializes as its expression and
deserializes with the default dialect. `#[serde(with = "cron::serde::quartz")]`
reads a field with `Dialect::quartz()` instead, and the `cron::serde` module
shows how to use any other dialect.

## Using cron with chrono

Versions 0.17 and earlier used [chrono](https://docs.rs/chrono). Since 0.18,
schedules take and return `jiff::ZonedDateTime`. Code that works with chrono
types can convert at the boundary:

```rust
use chrono::{DateTime, Utc};
use jiff::{tz::TimeZone, Timestamp, ZonedDateTime};

/// Converts a chrono date and time to the same instant in `time_zone`.
fn to_jiff<Tz: chrono::TimeZone>(t: &DateTime<Tz>, time_zone: TimeZone) -> ZonedDateTime {
    Timestamp::new(t.timestamp(), t.timestamp_subsec_nanos() as i32)
        .expect("not a leap second, and within jiff's range")
        .to_zoned_datetime(time_zone)
}

/// Converts a jiff date and time to the same instant in UTC.
fn to_chrono(t: &ZonedDateTime) -> DateTime<Utc> {
    DateTime::from_timestamp(t.timestamp().as_second(), t.subsec_nanosecond() as u32)
        .expect("within chrono's range")
}
```

The time zone passed to `to_jiff` decides the local times the schedule matches:

| chrono time zone | jiff time zone |
|---|---|
| `chrono::Utc` | `TimeZone::UTC` |
| `chrono::FixedOffset` | `TimeZone::fixed(jiff::tz::Offset::from_seconds(offset.local_minus_utc())?)` |
| `chrono_tz::Tz` | `TimeZone::get(tz.name())?` |
| `chrono::Local` | `TimeZone::system()` |

For example, with `chrono_tz`:

```rust
let tz = chrono_tz::Europe::Berlin;
let now = Utc::now().with_timezone(&tz);
let next = schedule
    .after(to_jiff(&now, TimeZone::get(tz.name())?))
    .next()
    .map(|t| to_chrono(&t).with_timezone(&tz));
```

## License

Licensed under either of
 * Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE) or https://www.apache.org/licenses/LICENSE-2.0)
 * MIT license ([LICENSE-MIT](LICENSE-MIT) or https://opensource.org/licenses/MIT)
at your option.

### Contribution

Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in the work by you shall be dual licensed as above, without any
additional terms or conditions.
