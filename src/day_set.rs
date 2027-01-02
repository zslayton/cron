/// The days of one month that a [`Schedule`](crate::Schedule) fires on, as
/// given by [`Schedule::days_in`](crate::Schedule::days_in).
///
/// Days are numbered from 1, as [`jiff::civil::Date::day`] numbers them.
///
/// ```
/// use cron::Schedule;
/// use std::str::FromStr;
///
/// // The 1st and the last Friday of the month.
/// let schedule = Schedule::from_str("0 9 1 * 5L").unwrap();
/// let days = schedule.days_in(2024, 3);
/// assert!(days.includes(1) && days.includes(29));
/// assert!(!days.includes(22));
/// assert_eq!(days.count(), 2);
/// assert!(days.iter().eq([1, 29]));
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DaySet {
    // Bit n is set for day n. Bit 0 is never set.
    days: u64,
}

impl DaySet {
    /// A set with the days whose bits are set in `days`, bit `n` for day `n`.
    pub(crate) fn from_bits(days: u64) -> DaySet {
        debug_assert_eq!(days & 1, 0, "there is no day 0");
        DaySet { days }
    }

    /// Whether the schedule fires on `day`.
    pub fn includes(&self, day: i8) -> bool {
        (1..=31).contains(&day) && self.days & (1 << day) != 0
    }

    /// The days the schedule fires on, in order. Iterating from the back
    /// gives them latest first.
    pub fn iter(&self) -> DaySetIter {
        DaySetIter { days: self.days }
    }

    /// How many days the schedule fires on.
    pub fn count(&self) -> u32 {
        self.days.count_ones()
    }

    /// Whether the schedule fires on no day of the month.
    pub fn is_empty(&self) -> bool {
        self.days == 0
    }
}

impl IntoIterator for DaySet {
    type Item = i8;
    type IntoIter = DaySetIter;

    fn into_iter(self) -> DaySetIter {
        self.iter()
    }
}

/// An iterator over the days in a [`DaySet`], in order.
#[derive(Clone, Debug)]
pub struct DaySetIter {
    days: u64,
}

impl Iterator for DaySetIter {
    type Item = i8;

    fn next(&mut self) -> Option<i8> {
        if self.days == 0 {
            return None;
        }
        let day = self.days.trailing_zeros();
        self.days &= !(1 << day);
        Some(day as i8)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let len = self.days.count_ones() as usize;
        (len, Some(len))
    }
}

impl DoubleEndedIterator for DaySetIter {
    fn next_back(&mut self) -> Option<i8> {
        if self.days == 0 {
            return None;
        }
        let day = u64::BITS - 1 - self.days.leading_zeros();
        self.days &= !(1 << day);
        Some(day as i8)
    }
}

impl ExactSizeIterator for DaySetIter {}

impl std::iter::FusedIterator for DaySetIter {}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(days: &[i8]) -> DaySet {
        DaySet::from_bits(days.iter().fold(0, |bits, day| bits | (1 << day)))
    }

    #[test]
    fn iterates_from_either_end() {
        let days = set(&[1, 15, 31]);
        assert!(days.iter().eq([1, 15, 31]));
        assert!(days.iter().rev().eq([31, 15, 1]));
        let mut iter = days.iter();
        assert_eq!(iter.len(), 3);
        assert_eq!(iter.next(), Some(1));
        assert_eq!(iter.next_back(), Some(31));
        assert_eq!(iter.next(), Some(15));
        assert_eq!(iter.next_back(), None);
        assert_eq!(iter.next(), None);
    }

    #[test]
    fn includes_only_the_days_in_the_set() {
        let days = set(&[1, 31]);
        assert!(days.includes(1) && days.includes(31));
        assert!(!days.includes(2));
        for outside in [-1, 0, 32, 63, 64, i8::MAX, i8::MIN] {
            assert!(!days.includes(outside), "{outside}");
        }
        assert_eq!(days.count(), 2);
        assert!(!days.is_empty());
        assert!(set(&[]).is_empty());
        assert_eq!(set(&[]).iter().next(), None);
    }
}
