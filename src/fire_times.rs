//! Iterators over the fire times of a schedule.

use std::iter::FusedIterator;
use std::ops::{Bound, RangeBounds};

use jiff::civil::date;
use jiff::tz::TimeZone;
use jiff::ZonedDateTime;

use crate::schedule::Schedule;
use crate::search::Direction;
use crate::time_unit::{FIRST_YEAR, LAST_SEARCHED_YEAR};

/// The fire times of a [`Schedule`] within a range of instants, in
/// chronological order. See [`Schedule::fire_times`].
///
/// Iterating from the back with [`next_back`](DoubleEndedIterator::next_back)
/// or [`rev`](Iterator::rev) yields the same fire times, latest first. A
/// range without an end still has a last fire time, since searches end with
/// the year 3000.
#[derive(Clone, Debug)]
pub struct FireTimes {
    schedule: Schedule,
    /// Where the next fire time from the front is searched from.
    front: Edge,
    /// Where the next fire time from the back is searched from.
    back: Edge,
    /// Set once the two ends have met, so that the iterator stays empty.
    done: bool,
}

/// One end of the part of the range that has not been iterated yet.
#[derive(Clone, Debug)]
struct Edge {
    at: ZonedDateTime,
    /// Whether `at` itself is part of the range.
    inclusive: bool,
}

impl FireTimes {
    pub(crate) fn new(schedule: Schedule, range: impl RangeBounds<ZonedDateTime>) -> FireTimes {
        let start = range.start_bound().cloned();
        let end = range.end_bound().cloned();
        // All fire times are given in one time zone: that of the start of
        // the range, or of its end if it has no start.
        let time_zone = match (&start, &end) {
            (Bound::Included(t) | Bound::Excluded(t), _) => t.time_zone().clone(),
            (Bound::Unbounded, Bound::Included(t) | Bound::Excluded(t)) => t.time_zone().clone(),
            (Bound::Unbounded, Bound::Unbounded) => TimeZone::UTC,
        };
        let front = match start {
            Bound::Included(t) => Edge::new(t, true, &time_zone),
            Bound::Excluded(t) => Edge::new(t, false, &time_zone),
            Bound::Unbounded => Edge {
                at: earliest_supported(&time_zone),
                inclusive: true,
            },
        };
        let back = match end {
            Bound::Included(t) => Edge::new(t, true, &time_zone),
            Bound::Excluded(t) => Edge::new(t, false, &time_zone),
            Bound::Unbounded => Edge {
                at: after_latest_supported(&time_zone),
                inclusive: false,
            },
        };
        FireTimes {
            schedule,
            front,
            back,
            done: false,
        }
    }

    /// The nearest fire time from `edge` in `direction`, including the edge
    /// itself when it is inclusive.
    fn nearest(&self, edge: &Edge, direction: Direction) -> Option<ZonedDateTime> {
        if edge.inclusive && self.schedule.is_fire_time(&edge.at) {
            Some(edge.at.clone())
        } else {
            self.schedule.search(&edge.at, direction)
        }
    }

    /// Takes the nearest fire time from one end, if it is still within the
    /// other end, and moves that end past it.
    fn take_from(&mut self, direction: Direction) -> Option<ZonedDateTime> {
        if self.done {
            return None;
        }
        let (near, far) = match direction {
            Direction::Forward => (&self.front, &self.back),
            Direction::Backward => (&self.back, &self.front),
        };
        let within = |t: &ZonedDateTime| match (direction, far.inclusive) {
            (Direction::Forward, true) => *t <= far.at,
            (Direction::Forward, false) => *t < far.at,
            (Direction::Backward, true) => *t >= far.at,
            (Direction::Backward, false) => *t > far.at,
        };
        match self.nearest(near, direction).filter(within) {
            Some(t) => {
                let near = match direction {
                    Direction::Forward => &mut self.front,
                    Direction::Backward => &mut self.back,
                };
                *near = Edge {
                    at: t.clone(),
                    inclusive: false,
                };
                Some(t)
            }
            None => {
                self.done = true;
                None
            }
        }
    }
}

impl Edge {
    fn new(at: ZonedDateTime, inclusive: bool, time_zone: &TimeZone) -> Edge {
        Edge {
            at: at.with_time_zone(time_zone.clone()),
            inclusive,
        }
    }
}

/// The first instant of the first searched year in `time_zone`: no fire
/// time comes before it.
fn earliest_supported(time_zone: &TimeZone) -> ZonedDateTime {
    time_zone
        .to_ambiguous_zoned_datetime(date(FIRST_YEAR as i16, 1, 1).at(0, 0, 0, 0))
        .earlier()
        .expect("the searched years are within jiff's supported range")
}

/// The last instant of midnight after the last searched year, in
/// `time_zone`: every fire time comes before it.
fn after_latest_supported(time_zone: &TimeZone) -> ZonedDateTime {
    time_zone
        .to_ambiguous_zoned_datetime(date(LAST_SEARCHED_YEAR as i16 + 1, 1, 1).at(0, 0, 0, 0))
        .later()
        .expect("the searched years are within jiff's supported range")
}

impl Iterator for FireTimes {
    type Item = ZonedDateTime;

    fn next(&mut self) -> Option<ZonedDateTime> {
        self.take_from(Direction::Forward)
    }
}

impl DoubleEndedIterator for FireTimes {
    fn next_back(&mut self) -> Option<ZonedDateTime> {
        self.take_from(Direction::Backward)
    }
}

impl FusedIterator for FireTimes {}

/// The fire times of a [`Schedule`] strictly after or strictly before a point
/// in time, nearest first. See [`Schedule::after`], [`Schedule::before`] and
/// [`Schedule::upcoming`].
///
/// This iterator goes one way only. For fire times within a range, iterated
/// from either end, use [`Schedule::fire_times`].
#[derive(Clone, Debug)]
pub struct ScheduleIterator {
    fire_times: FireTimes,
    direction: Direction,
}

impl ScheduleIterator {
    pub(crate) fn new(
        schedule: Schedule,
        from: ZonedDateTime,
        direction: Direction,
    ) -> ScheduleIterator {
        let range = match direction {
            Direction::Forward => (Bound::Excluded(from), Bound::Unbounded),
            Direction::Backward => (Bound::Unbounded, Bound::Excluded(from)),
        };
        ScheduleIterator {
            fire_times: FireTimes::new(schedule, range),
            direction,
        }
    }
}

impl Iterator for ScheduleIterator {
    type Item = ZonedDateTime;

    fn next(&mut self) -> Option<ZonedDateTime> {
        self.fire_times.take_from(self.direction)
    }
}

impl FusedIterator for ScheduleIterator {}

/// A point in time that a search can start from: a [`ZonedDateTime`], owned
/// or borrowed. A borrowed one is cloned, which is cheap.
///
/// [`Schedule::after`] and [`Schedule::before`] accept either, so callers
/// that keep using their date and time can pass a reference:
///
/// ```
/// use cron::Schedule;
/// use jiff::ZonedDateTime;
/// use std::str::FromStr;
///
/// let schedule = Schedule::from_str("0 0 * * * *").unwrap();
/// let now = ZonedDateTime::now();
/// let next = schedule.after(&now).next();
/// let prev = schedule.before(now).next();
/// ```
///
/// This trait is sealed: it cannot be implemented outside this crate.
pub trait IntoZonedDateTime: sealed::Sealed {
    /// Converts `self` into an owned [`ZonedDateTime`].
    fn into_zoned_date_time(self) -> ZonedDateTime;
}

impl IntoZonedDateTime for ZonedDateTime {
    fn into_zoned_date_time(self) -> ZonedDateTime {
        self
    }
}

impl IntoZonedDateTime for &ZonedDateTime {
    fn into_zoned_date_time(self) -> ZonedDateTime {
        self.clone()
    }
}

mod sealed {
    use jiff::ZonedDateTime;

    pub trait Sealed {}
    impl Sealed for ZonedDateTime {}
    impl Sealed for &ZonedDateTime {}
}
