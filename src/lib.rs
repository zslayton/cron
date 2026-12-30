#![deny(rust_2018_idioms)]
#![deny(rustdoc::broken_intra_doc_links)]
#![allow(clippy::needless_doctest_main)]
//! A cron expression parser and schedule explorer, built on
//! [jiff](https://docs.rs/jiff).
//!
//! Fire times are [`jiff::ZonedDateTime`] values. A schedule is evaluated in
//! the time zone of the starting time: `0 30 9 * * *` fires at 09:30 local
//! time there, whatever its offset from UTC that day. When clocks go forward,
//! fire times in the skipped period do not occur. When clocks go back, fire
//! times in the repeated period occur once in each pass.
//!
//! Schedules fire from 1970 to the year 3000, and the year field of an
//! expression can name any year in that range.
//!
//! [`Schedule`]'s [`FromStr`](std::str::FromStr) implementation reads
//! expressions that start with a seconds field and may end with a year
//! field. A [`Dialect`] reads other layouts, such as the five fields of a
//! crontab.
//!
//! # Example
//! ```
//! use cron::Schedule;
//! use jiff::civil::date;
//! use jiff::tz::TimeZone;
//! use std::str::FromStr;
//!
//! //               sec  min   hour   day of month   month   day of week   year
//! let expression = "0   30   9,12,15     1,15       May-Aug  Mon,Wed,Fri  2018/2";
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
//!         "2018-06-01T09:30:00+00:00[UTC]",
//!         "2018-06-01T12:30:00+00:00[UTC]",
//!         "2018-06-01T15:30:00+00:00[UTC]",
//!         "2018-06-15T09:30:00+00:00[UTC]",
//!     ]
//! );
//!
//! // From the current time, in the system time zone:
//! let next = schedule.upcoming(TimeZone::system()).next();
//! ```

/// Error types used by this crate.
pub mod error;

mod dialect;
mod fire_times;
mod ordinal;
mod parsing;
mod schedule;
mod search;
mod specifier;
mod time_unit;

pub use crate::dialect::{Dialect, Presence};
pub use crate::fire_times::{FireTimes, IntoZonedDateTime, ScheduleIterator};
pub use crate::schedule::Schedule;
pub use crate::time_unit::TimeUnitSpec;
