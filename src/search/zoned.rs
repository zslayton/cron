//! The search in a time zone: turning matching local times into instants,
//! under the schedule's rules for clock changes.

use jiff::civil;
use jiff::tz::{AmbiguousOffset, Offset, TimeZone};
use jiff::{Timestamp, ZonedDateTime};

use super::direction::Direction;
use super::local::{to_local, Bound, LocalDateTime};
use crate::dialect::{ClockChanges, RepeatedTimes, SkippedTimes};
use crate::schedule::{Schedule, ScheduleFields};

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
