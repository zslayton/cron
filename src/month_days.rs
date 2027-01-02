//! Days that depend on the month they're in: `L`, `L-3`, `LW` and `15W` in
//! the day-of-month field, and `5L` and `5#3` in the day-of-week field.

use crate::ordinal::Ordinal;

/// The days of a schedule's day fields that depend on the month. Days of the
/// week are numbered with Sunday as 1, as in [`crate::time_unit::DaysOfWeek`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct MonthDays {
    /// Bit `n` for `L-n`, so bit 0 for `L`.
    // `n` is at most 30, so the bits fit in a u32.
    before_last: u32,
    /// Bit `n` for `nW`, and bit 0 for `LW`, the weekday nearest the last
    /// day.
    // `n` is at most 31, so the bits fit in a u32.
    nearest_weekday: u32,
    /// Bit `7 * (nth - 1) + (weekday - 1)` for `weekday#nth`, in bits 0 to
    /// 34, and bit `35 + (weekday - 1)` for `weekdayL`.
    weekdays: u64,
}

/// The first bit of [`MonthDays::weekdays`] for `weekdayL`. The bits below
/// it are for `weekday#nth`: one for each of the 7 days of the week in each
/// of the at most 5 weeks a day can occur in a month.
// 35 + 7 = 42 bits in all, so they fit in a u64.
const LAST_OF_WEEKDAY: u32 = 7 * 5;

impl MonthDays {
    /// Whether there are no such days.
    pub(crate) fn is_empty(&self) -> bool {
        *self == MonthDays::default()
    }

    /// Adds the day `days` before the last day of the month: the last day
    /// itself for 0. `days` must be at most 30.
    pub(crate) fn add_before_last(&mut self, days: Ordinal) {
        self.before_last |= 1 << days;
    }

    /// Adds the weekday nearest `day`, or nearest the last day of the month
    /// for 0. `day` must be at most 31.
    pub(crate) fn add_nearest_weekday(&mut self, day: Ordinal) {
        self.nearest_weekday |= 1 << day;
    }

    /// Adds the last `weekday` of the month.
    pub(crate) fn add_last_of(&mut self, weekday: Ordinal) {
        self.weekdays |= 1 << (LAST_OF_WEEKDAY + weekday - 1);
    }

    /// Adds the `nth` `weekday` of the month, for `nth` from 1 to 5.
    pub(crate) fn add_nth(&mut self, weekday: Ordinal, nth: Ordinal) {
        // Seven bits per week, one per day of the week, both counted from 0.
        self.weekdays |= 1 << (7 * (nth - 1) + weekday - 1);
    }

    /// The days these stand for in a month of `length` days whose first day
    /// is `first_weekday`: those from the day-of-month field, then those from
    /// the day-of-week field, each with bit `n` for day `n`.
    pub(crate) fn days(&self, length: Ordinal, first_weekday: Ordinal) -> (u64, u64) {
        // Day `day` is `day - 1` days after the 1st. Counting weekdays from 0
        // (`first_weekday - 1`) makes the wrap a plain `% 7`, and the `+ 1`
        // counts from 1 again. Together the two `- 1`s make the `- 2`.
        let weekday = |day: Ordinal| (first_weekday + day - 2) % 7 + 1;
        let mut by_month = 0u64;
        for days in bits(u64::from(self.before_last)) {
            // `L-n` is `n` days before the last day, which is day `length`.
            // A month of 28 days has no `L-28`, since it would be day 0.
            if days < length {
                by_month |= 1 << (length - days);
            }
        }
        for day in bits(u64::from(self.nearest_weekday)) {
            let day = if day == 0 { length } else { day };
            if day > length {
                continue;
            }
            // The nearest weekday never crosses into another month: from a
            // Saturday on the 1st it moves forward to Monday the 3rd, and
            // from a Sunday on the last day back to Friday.
            let nearest = match weekday(day) {
                7 if day == 1 => 3,
                7 => day - 1,
                1 if day == length => day - 2,
                1 => day + 1,
                _ => day,
            };
            by_month |= 1 << nearest;
        }
        let mut by_week = 0u64;
        for bit in bits(self.weekdays) {
            let day = if bit >= LAST_OF_WEEKDAY {
                let target = bit - LAST_OF_WEEKDAY + 1;
                // Step back from the last day by the number of days from
                // `target` to that day's weekday, 0 to 6. The `+ 7` keeps
                // the unsigned subtraction from going below 0.
                length - (weekday(length) + 7 - target) % 7
            } else {
                // The inverse of `add_nth`'s bit layout, back to counting
                // from 1.
                let (nth, target) = (bit / 7 + 1, bit % 7 + 1);
                // The first `target` is 0 to 6 days after the 1st, as many
                // days as from the 1st's weekday to `target` (`+ 7` keeps
                // the subtraction unsigned). Each later one is a week on.
                let first = 1 + (target + 7 - first_weekday) % 7;
                first + 7 * (nth - 1)
            };
            // A fifth occurrence can fall past the end of a short month.
            if day <= length {
                by_week |= 1 << day;
            }
        }
        (by_month, by_week)
    }
}

/// The indexes of the bits set in `word`, from lowest to highest.
fn bits(mut word: u64) -> impl Iterator<Item = Ordinal> {
    std::iter::from_fn(move || {
        if word == 0 {
            return None;
        }
        let index = word.trailing_zeros();
        // Subtracting 1 clears the lowest set bit and sets the bits below
        // it, which were clear; the `&` then clears those again.
        word &= word - 1;
        Some(index)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::{date, Date, Weekday};

    /// The days of the month with the given bits, in order.
    fn days_of(mask: u64) -> Vec<i8> {
        bits(mask).map(|day| day as i8).collect()
    }

    fn resolve(month_days: MonthDays, month: Date) -> (Vec<i8>, Vec<i8>) {
        let first = month.first_of_month();
        let first_weekday = first.weekday().to_sunday_one_offset() as Ordinal;
        let (by_month, by_week) = month_days.days(month.days_in_month() as Ordinal, first_weekday);
        (days_of(by_month), days_of(by_week))
    }

    fn sunday_one(weekday: Weekday) -> Ordinal {
        weekday.to_sunday_one_offset() as Ordinal
    }

    /// Every month from 2020 to 2031, which covers every length and first
    /// day of the week.
    fn months() -> impl Iterator<Item = Date> {
        (2020..=2031).flat_map(|year| (1..=12).map(move |month| date(year, month, 1)))
    }

    const WEEKDAYS: [Weekday; 7] = [
        Weekday::Sunday,
        Weekday::Monday,
        Weekday::Tuesday,
        Weekday::Wednesday,
        Weekday::Thursday,
        Weekday::Friday,
        Weekday::Saturday,
    ];

    #[test]
    fn days_before_the_last_agree_with_jiff() {
        for month in months() {
            for days in 0..=30 {
                let mut month_days = MonthDays::default();
                month_days.add_before_last(days);
                let last = month.last_of_month();
                let expected: Vec<i8> = last
                    .checked_sub(jiff::Span::new().days(days))
                    .ok()
                    .filter(|day| day.month() == month.month())
                    .map(|day| day.day())
                    .into_iter()
                    .collect();
                assert_eq!(resolve(month_days, month).0, expected, "{month} L-{days}");
            }
        }
    }

    #[test]
    fn nearest_weekdays_agree_with_a_search_of_the_month() {
        let is_weekday = |day: Date| !matches!(day.weekday(), Weekday::Saturday | Weekday::Sunday);
        for month in months() {
            let length = month.days_in_month();
            for day in 0..=31 {
                let mut month_days = MonthDays::default();
                month_days.add_nearest_weekday(day);
                let target = if day == 0 { length } else { day as i8 };
                // The closest weekday in the month, preferring the earlier
                // one at the same distance, which never happens for a
                // weekend day.
                let expected: Vec<i8> = if target > length {
                    Vec::new()
                } else {
                    let closest = (1..=length)
                        .map(|d| month.with().day(d).build().unwrap())
                        .filter(|d| is_weekday(*d))
                        .min_by_key(|d| (d.day() - target).abs())
                        .unwrap();
                    vec![closest.day()]
                };
                assert_eq!(resolve(month_days, month).0, expected, "{month} {day}W");
            }
        }
    }

    #[test]
    fn last_and_nth_weekdays_agree_with_jiff() {
        for month in months() {
            for weekday in WEEKDAYS {
                let mut month_days = MonthDays::default();
                month_days.add_last_of(sunday_one(weekday));
                let last = month.nth_weekday_of_month(-1, weekday).unwrap().day();
                assert_eq!(
                    resolve(month_days, month).1,
                    [last],
                    "{month} last {weekday:?}"
                );

                for nth in 1..=5 {
                    let mut month_days = MonthDays::default();
                    month_days.add_nth(sunday_one(weekday), nth);
                    let expected: Vec<i8> = month
                        .nth_weekday_of_month(nth as i8, weekday)
                        .ok()
                        .map(|day| day.day())
                        .into_iter()
                        .collect();
                    assert_eq!(
                        resolve(month_days, month).1,
                        expected,
                        "{month} {weekday:?} #{nth}"
                    );
                }
            }
        }
    }

    #[test]
    fn several_days_combine() {
        let mut month_days = MonthDays::default();
        month_days.add_before_last(0);
        month_days.add_nearest_weekday(15);
        month_days.add_nth(sunday_one(Weekday::Friday), 2);
        month_days.add_last_of(sunday_one(Weekday::Monday));
        // June 2024: the 15th is a Saturday, so 15W is Friday the 14th.
        assert_eq!(
            resolve(month_days, date(2024, 6, 1)),
            (vec![14, 30], vec![14, 24])
        );
    }
}
