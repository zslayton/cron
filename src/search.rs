//! Finding the fire times of a schedule.
//!
//! The search has two layers:
//!
//! 1. [`ScheduleFields::first_match`] works on local calendar dates and
//!    times only. It finds the first local date and time that matches every
//!    field, searching forward or backward from a starting point. It knows
//!    nothing about time zones.
//! 2. [`Schedule::search`] turns those local times into
//!    instants in a time zone. A local time can map to no instant (it falls
//!    in a gap when clocks go forward), to one instant, or to two (it falls
//!    in a repeated period when clocks go back). The schedule's rules for
//!    clock changes then decide which of those instants are fire times, and
//!    this layer decides which fire time comes next.
//!
//! Both layers are written once and take a [`Direction`], so searching
//! backward uses exactly the same logic as searching forward.

use jiff::civil;
use jiff::tz::{AmbiguousOffset, Offset, TimeZone};
use jiff::{Timestamp, ZonedDateTime};

use crate::dialect::{ClockChanges, RepeatedTimes, SkippedTimes};
use crate::ordinal::{Ordinal, OrdinalSet, Ordinals, OrdinalsIter};
use crate::schedule::{Schedule, ScheduleFields};
use crate::time_unit::{
    DaysOfMonth, Hours, Minutes, Months, Seconds, TimeUnitField, TimeUnitSpec, FIRST_YEAR,
    LAST_YEAR,
};

/// Which way a search moves through time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Direction {
    /// Towards later times.
    Forward,
    /// Towards earlier times.
    Backward,
}

impl Direction {
    /// Whether `candidate` lies strictly beyond `start` in this direction:
    /// later than it when searching forward, earlier when searching backward.
    fn is_beyond<T: Ord>(self, candidate: &T, start: &T) -> bool {
        match self {
            Direction::Forward => candidate > start,
            Direction::Backward => candidate < start,
        }
    }

    /// Of two values, the one reached first when moving in this direction:
    /// the earlier one forward, the later one backward.
    fn nearer<T: Ord>(self, a: T, b: T) -> T {
        match self {
            Direction::Forward => a.min(b),
            Direction::Backward => a.max(b),
        }
    }

    /// Orders two values as `(nearer, farther)` for this direction.
    /// `earlier` must not be later than `later`.
    fn order<T>(self, earlier: T, later: T) -> (T, T) {
        match self {
            Direction::Forward => (earlier, later),
            Direction::Backward => (later, earlier),
        }
    }

    /// The ordinals of `set` within `lo..=hi`, visited in this direction.
    /// An empty window (`lo > hi`) visits nothing.
    fn walk(self, set: Ordinals<'_>, lo: Ordinal, hi: Ordinal) -> Walk<'_> {
        Walk {
            ordinals: set.range(lo, hi),
            direction: self,
        }
    }

    /// The window of values one field may take, as an inclusive `(lo, hi)`
    /// pair, given the field's full range `min..=max`.
    ///
    /// While every larger field still equals the starting point's (`at_start`),
    /// the field may not move past the starting point's value against the
    /// direction of the search: forward it starts at `start`, backward it
    /// stops there. Once a larger field has moved on, the whole range is open.
    fn window(
        self,
        at_start: bool,
        start: Ordinal,
        min: Ordinal,
        max: Ordinal,
    ) -> (Ordinal, Ordinal) {
        match (self, at_start) {
            (_, false) => (min, max),
            (Direction::Forward, true) => (start, max),
            (Direction::Backward, true) => (min, start),
        }
    }
}

/// An iterator over the ordinals of a set within a window, in one direction.
struct Walk<'a> {
    ordinals: OrdinalsIter<'a>,
    direction: Direction,
}

impl Iterator for Walk<'_> {
    type Item = Ordinal;

    fn next(&mut self) -> Option<Ordinal> {
        match self.direction {
            Direction::Forward => self.ordinals.next(),
            Direction::Backward => self.ordinals.next_back(),
        }
    }
}

/// Whether a search may return its starting point itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Bound {
    /// The starting point is returned if it matches.
    Inclusive,
    /// Only times strictly beyond the starting point are returned.
    Exclusive,
}

/// A local calendar date and time of day, to the second, without a time
/// zone. Fields are in their usual ranges (months 1 to 12, days 1 to 31,
/// hours 0 to 23 and so on), and the date exists in the Gregorian calendar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct LocalDateTime {
    pub(crate) year: i32,
    pub(crate) month: Ordinal,
    pub(crate) day: Ordinal,
    pub(crate) hour: Ordinal,
    pub(crate) minute: Ordinal,
    pub(crate) second: Ordinal,
}

impl ScheduleFields {
    /// The first local date and time that matches every field, searching in
    /// `direction` from `start`. With [`Bound::Inclusive`], `start` itself is
    /// returned if it matches. Returns `None` if nothing matches between
    /// `start` and the end of the supported years (1970 to 3000) in that
    /// direction.
    ///
    /// The search is an odometer: it walks the years, and within each year
    /// the months, and so on down to seconds, always in `direction`, and the
    /// first complete combination it reaches is the answer. Combining fields
    /// in that order visits local times in chronological order, so the first
    /// match found is the nearest one.
    pub(crate) fn first_match(
        &self,
        start: LocalDateTime,
        direction: Direction,
        bound: Bound,
    ) -> Option<LocalDateTime> {
        // The rule for the day fields is fixed for the whole search, so it
        // is chosen once here rather than tested for every day. A search that
        // needs both day fields to match then runs no extra code, and neither
        // does one without days that depend on the month, such as `L`. Those
        // days are worked out with both rules, so the first parameter doesn't
        // matter for them.
        if !self.month_days.is_empty() {
            self.odometer::<false, true>(start, direction, bound)
        } else if self.either_day_field {
            self.odometer::<true, false>(start, direction, bound)
        } else {
            self.odometer::<false, false>(start, direction, bound)
        }
    }

    /// [`ScheduleFields::first_match`], for one rule for the day fields:
    /// with `EITHER_DAY_FIELD`, a day matching either day field matches.
    /// With `MONTH_DAYS`, the schedule has days that depend on the month,
    /// such as `L` or `5#3`, and the days that match are worked out once per
    /// month, with either rule.
    fn odometer<const EITHER_DAY_FIELD: bool, const MONTH_DAYS: bool>(
        &self,
        start: LocalDateTime,
        direction: Direction,
        bound: Bound,
    ) -> Option<LocalDateTime> {
        let (start, bound) = clamp_to_supported_years(start, direction, bound)?;
        // Most schedules allow every day of the week; skip the weekday
        // calculation for them.
        let all_days_of_week = self.days_of_week.is_all();
        // When either day field can match, a day outside the day-of-month
        // field may still match by its weekday, so every day is a candidate.
        let candidate_days = if EITHER_DAY_FIELD {
            Ordinals::Span(DaysOfMonth::inclusive_min(), DaysOfMonth::inclusive_max())
        } else {
            self.days_of_month.ordinals()
        };

        let years = direction.window(true, start.year as Ordinal, FIRST_YEAR, LAST_YEAR);
        for year in direction.walk(self.years.ordinals(), years.0, years.1) {
            let year_at_start = year == start.year as Ordinal;

            let months = direction.window(
                year_at_start,
                start.month,
                Months::inclusive_min(),
                Months::inclusive_max(),
            );
            for month in direction.walk(self.months.ordinals(), months.0, months.1) {
                let month_at_start = year_at_start && month == start.month;

                // The window is cut to the length of this month, so day 31
                // is never tried in a 30-day month.
                let days = direction.window(
                    month_at_start,
                    start.day,
                    DaysOfMonth::inclusive_min(),
                    days_in_month(month, year),
                );
                let matching_days;
                let (month_candidates, all_match) = if MONTH_DAYS {
                    // One 64-bit word starting at 0, since bit `n` of
                    // `matching_days` is day `n` and days run to 31.
                    matching_days =
                        OrdinalSet::<1, 0>::from_words([self.matching_days(year, month)]);
                    (Ordinals::Bits(matching_days.bits()), true)
                } else {
                    (candidate_days, false)
                };
                for day in direction.walk(month_candidates, days.0, days.1) {
                    let day_matches = all_match
                        || if EITHER_DAY_FIELD {
                            self.includes_day(day, weekday_from_sunday(year, month, day))
                        } else {
                            // Every candidate is in the day-of-month field.
                            all_days_of_week
                                || self
                                    .days_of_week
                                    .includes(weekday_from_sunday(year, month, day))
                        };
                    if !day_matches {
                        continue;
                    }
                    let day_at_start = month_at_start && day == start.day;

                    let hours = direction.window(
                        day_at_start,
                        start.hour,
                        Hours::inclusive_min(),
                        Hours::inclusive_max(),
                    );
                    for hour in direction.walk(self.hours.ordinals(), hours.0, hours.1) {
                        let hour_at_start = day_at_start && hour == start.hour;

                        let minutes = direction.window(
                            hour_at_start,
                            start.minute,
                            Minutes::inclusive_min(),
                            Minutes::inclusive_max(),
                        );
                        for minute in direction.walk(self.minutes.ordinals(), minutes.0, minutes.1)
                        {
                            let minute_at_start = hour_at_start && minute == start.minute;

                            let (lo, hi) = direction.window(
                                minute_at_start,
                                start.second,
                                Seconds::inclusive_min(),
                                Seconds::inclusive_max(),
                            );
                            // An exclusive search skips the starting second
                            // itself. If that empties the window (for example
                            // second 59 going forward), the loops above move
                            // on to the next minute, just as an odometer
                            // carries.
                            let (lo, hi) = match (minute_at_start, bound, direction) {
                                (true, Bound::Exclusive, Direction::Forward) => (lo + 1, hi),
                                (true, Bound::Exclusive, Direction::Backward) => {
                                    match hi.checked_sub(1) {
                                        Some(hi) => (lo, hi),
                                        None => continue,
                                    }
                                }
                                _ => (lo, hi),
                            };
                            if let Some(second) =
                                direction.walk(self.seconds.ordinals(), lo, hi).next()
                            {
                                return Some(LocalDateTime {
                                    year: year as i32,
                                    month,
                                    day,
                                    hour,
                                    minute,
                                    second,
                                });
                            }
                        }
                    }
                }
            }
        }
        None
    }
}

/// Moves a starting point that lies outside the supported years to the
/// nearest supported time, or returns `None` if the search would only move
/// further away from them.
///
/// For example, a forward search from 1950 starts at the beginning of 1970
/// instead, inclusively, since 1970-01-01T00:00:00 is itself beyond the
/// original start.
fn clamp_to_supported_years(
    start: LocalDateTime,
    direction: Direction,
    bound: Bound,
) -> Option<(LocalDateTime, Bound)> {
    let first_year = FIRST_YEAR as i32;
    let last_year = LAST_YEAR as i32;
    let first = LocalDateTime {
        year: first_year,
        month: 1,
        day: 1,
        hour: 0,
        minute: 0,
        second: 0,
    };
    let last = LocalDateTime {
        year: last_year,
        month: 12,
        day: 31,
        hour: 23,
        minute: 59,
        second: 59,
    };
    match direction {
        _ if (first_year..=last_year).contains(&start.year) => Some((start, bound)),
        Direction::Forward if start.year < first_year => Some((first, Bound::Inclusive)),
        Direction::Backward if start.year > last_year => Some((last, Bound::Inclusive)),
        _ => None,
    }
}

impl Schedule {
    /// Whether `date_time`, whose local time doesn't match the fields, is
    /// still a fire time: the instant clocks went forward, when the rules
    /// move fire times skipped by the change there.
    pub(crate) fn fires_at_gap_end(&self, date_time: &ZonedDateTime) -> bool {
        if self.fields.clock_changes.skipped != SkippedTimes::RunAfterGap {
            return false;
        }
        let instant = date_time.timestamp();
        let Ok(just_before) = instant.checked_sub(jiff::SignedDuration::from_nanos(1)) else {
            return false;
        };
        let time_zone = date_time.time_zone();
        if date_time.offset() <= time_zone.to_offset(just_before) {
            // Clocks didn't go forward at this instant.
            return false;
        }
        // The search moves skipped fire times to this instant, so ask it
        // rather than repeat its work. Calling `first_match` here instead
        // would give it a second caller, which stops the compiler from
        // inlining it into the search loop and measurably slows searches.
        let just_before = just_before.to_zoned_datetime(time_zone.clone());
        self.search(&just_before, Direction::Forward).as_ref() == Some(date_time)
    }

    /// The nearest fire time strictly beyond `start` in `direction`: the
    /// first one after it when searching forward, the last one before it
    /// when searching backward, in the time zone of `start`. Returns `None`
    /// if there is none within the supported years.
    ///
    /// Candidates come from [`ScheduleFields::first_match`] in local time and
    /// are converted to instants in the time zone of `start`:
    ///
    /// * A local time in a gap (clocks went forward over it) has no instant.
    ///   Depending on the schedule's rules, it is skipped or fires at the end
    ///   of the gap. Several local times in one gap then share that instant,
    ///   and the search returns it once, since the next search starts from
    ///   it.
    /// * A local time in a repeated period (clocks went back over it) has
    ///   two instants, one in each pass. Depending on the schedule's rules,
    ///   it fires at one of them or at both. When both, local order and
    ///   chronological order
    ///   then disagree: going forward, the second pass through 02:00 comes
    ///   after the first pass through 02:50. So when a candidate's nearer
    ///   instant is not beyond `start` but its farther one is, the farther
    ///   instant is kept aside, and the search continues until a candidate
    ///   is certainly beyond `start`. The nearer of the two is the answer.
    /// * When `start` itself is in the first pass of a repeated period (the
    ///   nearer pass for this direction), the second pass of earlier local
    ///   times can still be beyond it. The search therefore begins that much
    ///   earlier in local time (later, going backward): the length of the
    ///   repeated period.
    pub(crate) fn search(
        &self,
        start: &ZonedDateTime,
        direction: Direction,
    ) -> Option<ZonedDateTime> {
        let time_zone = start.time_zone();
        let start_instant = start.timestamp();
        let mut cursor = start.datetime();
        if let AmbiguousOffset::Fold { before, after } =
            time_zone.to_ambiguous_timestamp(cursor).offset()
        {
            // `before` is the offset in effect before clocks went back: it
            // gives the first pass, and `after` the second. `order` takes them
            // in that chronological order; it does not compare the offsets,
            // whose numeric order is the reverse.
            let overlap = before.duration_since(after);
            let (nearer_offset, _) = direction.order(before, after);
            if start.offset() == nearer_offset {
                let moved = match direction {
                    Direction::Forward => cursor.checked_sub(overlap),
                    Direction::Backward => cursor.checked_add(overlap),
                };
                // Only fails at the very ends of jiff's supported range, far
                // outside the years a schedule can match.
                cursor = moved.unwrap_or(cursor);
            }
        }

        // `cursor` keeps any fraction of a second that `start` has, and
        // `to_local` drops it. The local time at the cursor therefore never
        // has an instant beyond `start` going forward: its instants are
        // `start` (in the other pass, if the cursor was moved above) or
        // earlier, by the fraction or by being in the earlier pass. So the
        // search can exclude it. Going backward, one of its instants is
        // beyond `start` exactly when `start` has a fraction: 12:00:00 comes
        // before 12:00:00.5.
        let has_fraction = start.subsec_nanosecond() != 0;
        let mut bound = match direction {
            Direction::Backward if has_fraction => Bound::Inclusive,
            _ => Bound::Exclusive,
        };
        let mut cursor = to_local(cursor);
        // The farther instant of a repeated local time, while it is the best
        // answer found so far but a nearer one may still turn up.
        let mut set_aside: Option<Timestamp> = None;
        let nearest = |set_aside: Option<Timestamp>, candidate: Timestamp| match set_aside {
            Some(kept) => direction.nearer(kept, candidate),
            None => candidate,
        };

        while let Some(local) = self.fields.first_match(cursor, direction, bound) {
            match instants(time_zone, local, self.fields.clock_changes) {
                Instants::None => {}
                Instants::One(instant) => {
                    if direction.is_beyond(&instant, &start_instant) {
                        return Some(in_zone(nearest(set_aside, instant), time_zone));
                    }
                }
                Instants::Two(earlier, later) => {
                    let (nearer, farther) = direction.order(earlier, later);
                    if direction.is_beyond(&nearer, &start_instant) {
                        return Some(in_zone(nearest(set_aside, nearer), time_zone));
                    }
                    if direction.is_beyond(&farther, &start_instant) {
                        set_aside = Some(nearest(set_aside, farther));
                    }
                }
            }
            cursor = local;
            bound = Bound::Exclusive;
        }
        set_aside.map(|instant| in_zone(instant, time_zone))
    }
}

impl ScheduleFields {
    /// The days of `month` in `year` that the day fields allow, with bit `n`
    /// for day `n`. Used for schedules with days that depend on the month,
    /// such as `L` or `5#3`.
    fn matching_days(&self, year: Ordinal, month: Ordinal) -> u64 {
        let length = days_in_month(month, year);
        let first_weekday = weekday_from_sunday(year, month, 1);
        let (by_month_extra, by_week_extra) = self.month_days.days(length, first_weekday);
        let mut days = 0;
        for day in 1..=length {
            // As in `MonthDays::days`: count weekdays from 0 to wrap with
            // `% 7`, then from 1 again.
            let weekday = (first_weekday + day - 2) % 7 + 1;
            let by_month = self.days_of_month.includes(day) || by_month_extra & (1 << day) != 0;
            let by_week = self.days_of_week.includes(weekday) || by_week_extra & (1 << day) != 0;
            let matches = if self.either_day_field {
                by_month || by_week
            } else {
                by_month && by_week
            };
            if matches {
                days |= 1 << day;
            }
        }
        days
    }

    /// Whether the local date and time `local` matches every field. Any
    /// fraction of a second is ignored.
    pub(crate) fn matches_local(&self, local: civil::DateTime) -> bool {
        self.years.includes(local.year() as Ordinal)
            && self.months.includes(local.month() as Ordinal)
            && if self.month_days.is_empty() {
                self.includes_day(
                    local.day() as Ordinal,
                    local.weekday().to_sunday_one_offset() as Ordinal,
                )
            } else {
                let days = self.matching_days(local.year() as Ordinal, local.month() as Ordinal);
                days & (1 << local.day()) != 0
            }
            && self.hours.includes(local.hour() as Ordinal)
            && self.minutes.includes(local.minute() as Ordinal)
            && self.seconds.includes(local.second() as Ordinal)
    }

    /// Whether `date_time`, whose local time matches every field, is a fire
    /// time: false only when its local time repeats and the rules for
    /// repeated times leave out the pass it is in.
    pub(crate) fn fires_in_pass_of(&self, date_time: &ZonedDateTime) -> bool {
        if self.clock_changes.repeated == RepeatedTimes::EachPass {
            return true;
        }
        // The instants the search would produce for this local time. Reusing
        // `instants` keeps the two in agreement, and keeps jiff's offset
        // lookup to the callers it had, which the compiler inlines into the
        // search loop.
        let local = to_local(date_time.datetime());
        let instant = date_time.timestamp();
        match instants(date_time.time_zone(), local, self.clock_changes) {
            Instants::None => false,
            Instants::One(only) => only == instant,
            Instants::Two(earlier, later) => earlier == instant || later == instant,
        }
    }
}

/// The instants at which a matching local date and time fires.
enum Instants {
    /// None: the local time falls in a gap, and the rules skip it.
    None,
    /// One: the local time occurs once, or the rules pick one of its
    /// instants.
    One(Timestamp),
    /// Two, earlier then later: the local time falls in a repeated period,
    /// and fires in each pass.
    Two(Timestamp, Timestamp),
}

/// The instants at which `local` fires in `time_zone`, under the schedule's
/// rules for clock changes.
fn instants(time_zone: &TimeZone, local: LocalDateTime, rules: ClockChanges) -> Instants {
    // Every `LocalDateTime` the search produces is a valid date and time in
    // the supported years, so neither the conversion nor the offsets can
    // fail; treat a failure like a gap rather than panic.
    let Ok(local) = civil::DateTime::new(
        local.year as i16,
        local.month as i8,
        local.day as i8,
        local.hour as i8,
        local.minute as i8,
        local.second as i8,
        0,
    ) else {
        return Instants::None;
    };
    match time_zone.to_ambiguous_timestamp(local).offset() {
        AmbiguousOffset::Unambiguous { offset } => match offset.to_timestamp(local) {
            Ok(instant) => Instants::One(instant),
            Err(_) => Instants::None,
        },
        ambiguous => clock_change_instants(time_zone, local, ambiguous, rules),
    }
}

/// [`instants`] for a local time that a clock change skips or repeats.
// Clock changes are rare, so this is kept out of line, away from the path
// every other local time takes.
#[cold]
#[inline(never)]
fn clock_change_instants(
    time_zone: &TimeZone,
    local: civil::DateTime,
    offset: AmbiguousOffset,
    rules: ClockChanges,
) -> Instants {
    match offset {
        AmbiguousOffset::Unambiguous { offset } => match offset.to_timestamp(local) {
            Ok(instant) => Instants::One(instant),
            Err(_) => Instants::None,
        },
        AmbiguousOffset::Gap { after, .. } => match rules.skipped {
            SkippedTimes::Skip => Instants::None,
            SkippedTimes::RunAfterGap => match gap_end(time_zone, local, after) {
                Some(end) => Instants::One(end),
                None => Instants::None,
            },
        },
        AmbiguousOffset::Fold { before, after } => {
            match (before.to_timestamp(local), after.to_timestamp(local)) {
                (Ok(earlier), Ok(later)) => match rules.repeated {
                    RepeatedTimes::EachPass => Instants::Two(earlier, later),
                    RepeatedTimes::FirstPass => Instants::One(earlier),
                    RepeatedTimes::LastPass => Instants::One(later),
                },
                _ => Instants::None,
            }
        }
    }
}

/// The instant at which the gap containing the local time `local` ends:
/// when clocks went forward over it. `after` is the offset in effect after
/// the gap.
fn gap_end(time_zone: &TimeZone, local: civil::DateTime, after: Offset) -> Option<Timestamp> {
    // Read with the offset from after the gap, a local time in the gap
    // names an instant before the clocks went forward, and no other
    // transition lies between the two.
    let before_the_change = after.to_timestamp(local).ok()?;
    let change = time_zone.following(before_the_change).next()?;
    Some(change.timestamp())
}

fn in_zone(instant: Timestamp, time_zone: &TimeZone) -> ZonedDateTime {
    instant.to_zoned_datetime(time_zone.clone())
}

/// The local date and time of `local`, dropping any fraction of a second.
fn to_local(local: civil::DateTime) -> LocalDateTime {
    LocalDateTime {
        year: i32::from(local.year()),
        month: local.month() as Ordinal,
        day: local.day() as Ordinal,
        hour: local.hour() as Ordinal,
        minute: local.minute() as Ordinal,
        second: local.second() as Ordinal,
    }
}

fn is_leap_year(year: Ordinal) -> bool {
    year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400))
}

/// The number of days in `month` (1 to 12) of `year`.
fn days_in_month(month: Ordinal, year: Ordinal) -> Ordinal {
    match month {
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => 31,
    }
}

/// The day of the week of a Gregorian date, numbered as in the day-of-week
/// field: Sunday is 1 and Saturday is 7.
fn weekday_from_sunday(year: Ordinal, month: Ordinal, day: Ordinal) -> Ordinal {
    // Sakamoto's method: count days from a fixed Sunday, treating January
    // and February as the last months of the previous year so that the leap
    // day falls at the end.
    const MONTH_OFFSETS: [Ordinal; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let y = if month < 3 { year - 1 } else { year };
    let sunday_based =
        (y + y / 4 - y / 100 + y / 400 + MONTH_OFFSETS[month as usize - 1] + day) % 7;
    sunday_based + 1
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Dialect;
    use jiff::civil::{date, Date};

    fn local(s: &str) -> LocalDateTime {
        to_local(s.parse::<civil::DateTime>().unwrap())
    }

    fn first(
        expression: &str,
        start: &str,
        direction: Direction,
        bound: Bound,
    ) -> Option<LocalDateTime> {
        let schedule = Dialect::default_with_seconds().parse(expression).unwrap();
        schedule.fields.first_match(local(start), direction, bound)
    }

    #[test]
    fn weekday_matches_jiff_for_every_supported_day() {
        let mut day: Date = date(1969, 1, 1);
        while day <= date(2101, 12, 31) {
            assert_eq!(
                weekday_from_sunday(
                    day.year() as Ordinal,
                    day.month() as Ordinal,
                    day.day() as Ordinal
                ),
                day.weekday().to_sunday_one_offset() as Ordinal,
                "{day}"
            );
            day = day.tomorrow().unwrap();
        }
    }

    #[test]
    fn days_in_month_matches_jiff_for_every_supported_month() {
        for year in 1969..=2101 {
            for month in 1..=12 {
                assert_eq!(
                    days_in_month(month as Ordinal, year as Ordinal),
                    date(year, month, 1).days_in_month() as Ordinal,
                    "{year}-{month}"
                );
            }
        }
    }

    #[test]
    fn inclusive_returns_a_matching_start_and_exclusive_does_not() {
        let start = "2021-06-15T12:00:00";
        assert_eq!(
            first("0 0 * * * *", start, Direction::Forward, Bound::Inclusive),
            Some(local(start))
        );
        assert_eq!(
            first("0 0 * * * *", start, Direction::Backward, Bound::Inclusive),
            Some(local(start))
        );
        assert_eq!(
            first("0 0 * * * *", start, Direction::Forward, Bound::Exclusive),
            Some(local("2021-06-15T13:00:00"))
        );
        assert_eq!(
            first("0 0 * * * *", start, Direction::Backward, Bound::Exclusive),
            Some(local("2021-06-15T11:00:00"))
        );
    }

    #[test]
    fn exclusive_carries_across_every_field() {
        // From the last second of a year forward, and from the first second
        // of a year backward, every field has to roll over.
        assert_eq!(
            first(
                "* * * * * *",
                "2020-12-31T23:59:59",
                Direction::Forward,
                Bound::Exclusive
            ),
            Some(local("2021-01-01T00:00:00"))
        );
        assert_eq!(
            first(
                "* * * * * *",
                "2021-01-01T00:00:00",
                Direction::Backward,
                Bound::Exclusive
            ),
            Some(local("2020-12-31T23:59:59"))
        );
    }

    #[test]
    fn backward_starts_each_earlier_period_at_its_end() {
        // Once the search has moved back past the starting day, the earlier
        // day is searched from its last matching time, not from the
        // starting time of day.
        assert_eq!(
            first(
                "0 30 9,17 * * *",
                "2021-06-15T12:00:00",
                Direction::Backward,
                Bound::Exclusive
            ),
            Some(local("2021-06-15T09:30:00"))
        );
        assert_eq!(
            first(
                "0 30 9,17 * * *",
                "2021-06-15T08:00:00",
                Direction::Backward,
                Bound::Exclusive
            ),
            Some(local("2021-06-14T17:30:00"))
        );
    }

    #[test]
    fn starts_outside_the_supported_years() {
        assert_eq!(
            first(
                "0 0 0 1 1 *",
                "1950-06-01T00:00:00",
                Direction::Forward,
                Bound::Exclusive
            ),
            Some(local("1970-01-01T00:00:00"))
        );
        assert_eq!(
            first(
                "0 0 0 1 1 *",
                "1950-06-01T00:00:00",
                Direction::Backward,
                Bound::Exclusive
            ),
            None
        );
        // Searches end with the year 3000.
        assert_eq!(
            first(
                "0 0 0 1 1 *",
                "3050-06-01T00:00:00",
                Direction::Backward,
                Bound::Exclusive
            ),
            Some(local("3000-01-01T00:00:00"))
        );
        assert_eq!(
            first(
                "0 0 0 1 1 *",
                "3050-06-01T00:00:00",
                Direction::Forward,
                Bound::Exclusive
            ),
            None
        );
    }

    #[test]
    fn years_run_to_3000() {
        // With or without named years, schedules fire up to 3000.
        assert_eq!(
            first(
                "0 0 0 1 1 *",
                "2999-06-01T00:00:00",
                Direction::Forward,
                Bound::Exclusive
            ),
            Some(local("3000-01-01T00:00:00"))
        );
        // A step without an end runs up to 3000: 2980, 2985, ..., 3000.
        assert_eq!(
            first(
                "0 0 0 1 1 * 2980/5",
                "2996-06-01T00:00:00",
                Direction::Forward,
                Bound::Exclusive
            ),
            Some(local("3000-01-01T00:00:00"))
        );
        assert_eq!(
            first(
                "0 0 0 1 1 * 2980/5",
                "3000-06-01T00:00:00",
                Direction::Forward,
                Bound::Exclusive
            ),
            None
        );
        // Named years across the whole range, from either end.
        assert_eq!(
            first(
                "0 0 0 1 1 * 1970,3000",
                "2500-06-01T00:00:00",
                Direction::Forward,
                Bound::Exclusive
            ),
            Some(local("3000-01-01T00:00:00"))
        );
        assert_eq!(
            first(
                "0 0 0 1 1 * 1970,3000",
                "2500-06-01T00:00:00",
                Direction::Backward,
                Bound::Exclusive
            ),
            Some(local("1970-01-01T00:00:00"))
        );
    }

    #[test]
    fn never_matching_date_returns_none_in_both_directions() {
        assert_eq!(
            first(
                "0 0 0 30 2 *",
                "2021-01-01T00:00:00",
                Direction::Forward,
                Bound::Inclusive
            ),
            None
        );
        assert_eq!(
            first(
                "0 0 0 30 2 *",
                "2021-01-01T00:00:00",
                Direction::Backward,
                Bound::Inclusive
            ),
            None
        );
    }
}
