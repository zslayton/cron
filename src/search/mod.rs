//! Finding the fire times of a schedule.
//!
//! The search has two layers:
//!
//! 1. [`ScheduleFields::first_match`], in [`local`], works on local calendar
//!    dates and times only. It finds the first local date and time that
//!    matches every field, searching forward or backward from a starting
//!    point. It knows nothing about time zones.
//! 2. [`Schedule::search`], in [`zoned`], turns those local times into
//!    instants in a time zone. A local time can map to no instant (it falls
//!    in a gap when clocks go forward), to one instant, or to two (it falls
//!    in a repeated period when clocks go back). The schedule's rules for
//!    clock changes then decide which of those instants are fire times, and
//!    this layer decides which fire time comes next.
//!
//! Both layers are written once and take a [`Direction`], so searching
//! backward uses exactly the same logic as searching forward.
//!
//! [`ScheduleFields::first_match`]: crate::schedule::ScheduleFields::first_match
//! [`Schedule::search`]: crate::Schedule::search

mod direction;
mod local;
mod zoned;

pub(crate) use direction::Direction;
