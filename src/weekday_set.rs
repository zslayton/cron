use jiff::civil::Weekday;

use crate::time_unit::{DaysOfWeek, TimeUnitSpec};

/// The days of the week a [`Schedule`](crate::Schedule) fires on.
///
/// A set of [`Weekday`]s, so it means the same thing whichever dialect the
/// expression was read with: `1-5` in a crontab and `2-6` in Quartz both
/// give Monday to Friday.
///
/// ```
/// use cron::Schedule;
/// use jiff::civil::Weekday;
/// use std::str::FromStr;
///
/// let schedule = Schedule::from_str("0 9 * * 1-5").unwrap();
/// let days = schedule.days_of_week();
/// assert!(days.includes(Weekday::Monday));
/// assert!(!days.includes(Weekday::Sunday));
/// assert_eq!(days.count(), 5);
/// assert_eq!(days.iter().next(), Some(Weekday::Monday));
/// assert_eq!(days.iter().next_back(), Some(Weekday::Friday));
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WeekdaySet {
    // Bit n is set for the day whose number, counting Sunday as 1, is n.
    days: u8,
}

impl WeekdaySet {
    pub(crate) fn new(days_of_week: &DaysOfWeek) -> WeekdaySet {
        let days = days_of_week.iter().fold(0u8, |days, day| days | (1 << day));
        WeekdaySet { days }
    }

    /// Whether the schedule fires on `weekday`.
    pub fn includes(&self, weekday: Weekday) -> bool {
        self.days & (1 << weekday.to_sunday_one_offset()) != 0
    }

    /// The days the schedule fires on, from Sunday to Saturday. Iterating
    /// from the back gives them from Saturday to Sunday.
    pub fn iter(&self) -> WeekdaySetIter {
        WeekdaySetIter { days: self.days }
    }

    /// How many days of the week the schedule fires on.
    pub fn count(&self) -> u32 {
        self.days.count_ones()
    }

    /// Whether the schedule fires on every day of the week.
    pub fn is_all(&self) -> bool {
        self.count() == 7
    }
}

impl IntoIterator for WeekdaySet {
    type Item = Weekday;
    type IntoIter = WeekdaySetIter;

    fn into_iter(self) -> WeekdaySetIter {
        self.iter()
    }
}

/// An iterator over the days in a [`WeekdaySet`], from Sunday to Saturday.
#[derive(Clone, Debug)]
pub struct WeekdaySetIter {
    days: u8,
}

fn weekday(day: u32) -> Weekday {
    Weekday::from_sunday_one_offset(day as i8).expect("day numbers run from 1 to 7")
}

impl Iterator for WeekdaySetIter {
    type Item = Weekday;

    fn next(&mut self) -> Option<Weekday> {
        if self.days == 0 {
            return None;
        }
        let day = self.days.trailing_zeros();
        self.days &= !(1 << day);
        Some(weekday(day))
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let len = self.days.count_ones() as usize;
        (len, Some(len))
    }
}

impl DoubleEndedIterator for WeekdaySetIter {
    fn next_back(&mut self) -> Option<Weekday> {
        if self.days == 0 {
            return None;
        }
        let day = u8::BITS - 1 - self.days.leading_zeros();
        self.days &= !(1 << day);
        Some(weekday(day))
    }
}

impl ExactSizeIterator for WeekdaySetIter {}

impl std::iter::FusedIterator for WeekdaySetIter {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ordinal::Ordinal;
    use crate::time_unit::TimeUnitField;
    use Weekday::*;

    fn set(days: &[Ordinal]) -> WeekdaySet {
        WeekdaySet::new(&DaysOfWeek::from_ordinals(days.iter().copied()))
    }

    #[test]
    fn days_are_numbered_from_sunday_as_one() {
        let weekend = set(&[1, 7]);
        assert!(weekend.iter().eq([Sunday, Saturday]));
        assert!(weekend.includes(Sunday) && weekend.includes(Saturday));
        assert!(!weekend.includes(Monday));
    }

    #[test]
    fn iterates_from_either_end() {
        let days = set(&[2, 4, 6]);
        assert!(days.iter().eq([Monday, Wednesday, Friday]));
        assert!(days.iter().rev().eq([Friday, Wednesday, Monday]));
        let mut iter = days.iter();
        assert_eq!(iter.len(), 3);
        assert_eq!(iter.next(), Some(Monday));
        assert_eq!(iter.next_back(), Some(Friday));
        assert_eq!(iter.next(), Some(Wednesday));
        assert_eq!(iter.next_back(), None);
        assert_eq!(iter.next(), None);
    }

    #[test]
    fn counts_and_recognizes_every_day() {
        let all = set(&[1, 2, 3, 4, 5, 6, 7]);
        assert!(all.is_all());
        assert_eq!(all.count(), 7);
        assert!(all
            .iter()
            .eq([Sunday, Monday, Tuesday, Wednesday, Thursday, Friday, Saturday]));
        assert!(!set(&[1, 2, 3, 4, 5, 6]).is_all());
        assert_eq!(set(&[]).count(), 0);
        assert_eq!(set(&[]).iter().next(), None);
    }
}
