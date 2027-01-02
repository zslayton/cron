#![deny(rust_2018_idioms)]
#![deny(rustdoc::broken_intra_doc_links)]
#![allow(clippy::needless_doctest_main)]
//! A cron expression parser and schedule explorer, built on
//! [jiff](https://docs.rs/jiff).
//!
//! Fire times are [`jiff::ZonedDateTime`] values. A schedule is evaluated in
//! the time zone of the starting time: `30 9 * * *` fires at 09:30 local
//! time there, whatever its offset from UTC that day. Around clock changes,
//! the default follows cronie: a schedule for a fixed time of day fires when
//! clocks go forward over its time, and only the first time when they go
//! back over it. Other schedules, such as `*/15 * * * *`, fire at every
//! instant their fields allow. [`SkippedTimes`], [`RepeatedTimes`] and
//! [`ClockChangeScope`] describe the choices.
//!
//! Schedules fire from 1970 to the year 3000, and in dialects with a year
//! field, an expression can name any year in that range.
//!
//! [`Schedule`]'s [`FromStr`](std::str::FromStr) implementation reads
//! expressions as a crontab does: five fields, with Sunday as 0 or 7. A
//! [`Dialect`] reads other conventions, such as Quartz's seconds and year
//! fields with [`Dialect::quartz`].
//!
//! # Example
//! ```
//! use cron::Schedule;
//! use jiff::civil::date;
//! use jiff::tz::TimeZone;
//! use std::str::FromStr;
//!
//! //               min   hour   day of month   month   day of week
//! let expression = "30   9,12,15     1,15       May-Aug       *";
//! let schedule = Schedule::from_str(expression).unwrap();
//! let start = date(2018, 1, 1).to_zoned_datetime(TimeZone::UTC).unwrap();
//! let fire_times: Vec<String> = schedule
//!     .after(start)
//!     .take(4)
//!     .map(|t| t.to_string())
//!     .collect();
//! assert_eq!(
//!     fire_times,
//!     [
//!         "2018-05-01T09:30:00+00:00[UTC]",
//!         "2018-05-01T12:30:00+00:00[UTC]",
//!         "2018-05-01T15:30:00+00:00[UTC]",
//!         "2018-05-15T09:30:00+00:00[UTC]",
//!     ]
//! );
//!
//! // From the current time, in the system time zone:
//! let next = schedule.upcoming(TimeZone::system()).next();
//! ```

/// Error types used by this crate.
pub mod error;

mod calendar;
mod day_set;
mod dialect;
mod fire_times;
mod month_days;
mod ordinal;
mod parsing;
mod schedule;
mod search;
#[cfg(feature = "serde")]
pub mod serde;
mod specifier;
mod time_unit;
mod weekday_set;

pub use crate::day_set::{DaySet, DaySetIter};
pub use crate::dialect::{
    ClockChangeScope, DayMatching, Dialect, Presence, RepeatedTimes, SkippedTimes, WeekdayNumbering,
};
pub use crate::fire_times::{FireTimes, IntoZonedDateTime, ScheduleIterator};
pub use crate::schedule::Schedule;
pub use crate::time_unit::TimeUnitSpec;
pub use crate::weekday_set::{WeekdaySet, WeekdaySetIter};
