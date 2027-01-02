//! Gregorian calendar arithmetic for the search: month lengths, days of the
//! week, and the days that depend on the month, such as the last Friday.
//!
//! Everything here works on plain numbers, as the fields store them: months
//! from 1 to 12, days of the month from 1, and days of the week from Sunday
//! as 1 to Saturday as 7. The search calls these functions for every day it
//! visits, so they avoid building `jiff` dates. The tests check each one
//! against `jiff` for every year the search covers.

use crate::ordinal::Ordinal;

/// Sunday, in the numbering the day-of-week field is stored in.
pub(crate) const SUNDAY: Ordinal = 1;

/// Saturday, in the numbering the day-of-week field is stored in.
pub(crate) const SATURDAY: Ordinal = 7;

const DAYS_IN_A_WEEK: Ordinal = 7;

/// Whether `year` has a February 29th.
#[inline]
pub(crate) fn is_leap_year(year: Ordinal) -> bool {
    // Every fourth year is a leap year, except that years divisible by 100
    // are not, except that years divisible by 400 are after all: 2000 was a
    // leap year, 2100 won't be.
    year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400))
}

/// The number of days in `month` (1 to 12) of `year`.
#[inline]
pub(crate) fn days_in_month(month: Ordinal, year: Ordinal) -> Ordinal {
    match month {
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => 31,
    }
}

/// The day of the week of a date, from Sunday as 1 to Saturday as 7.
#[inline]
pub(crate) fn weekday(year: Ordinal, month: Ordinal, day: Ordinal) -> Ordinal {
    // Tomohiko Sakamoto's method. It counts the days since the start of
    // the calendar, keeping only the remainder after dividing by 7, since
    // only that decides the day of the week:
    //
    // - A year of 365 days is 52 weeks and 1 day, so each whole year before
    //   the date moves the day of the week on by 1, and each leap day by 1
    //   more. Those are the `y` and `leap_days` terms.
    // - The date's own year adds a leap day only once February is over. So
    //   for January and February the terms count up to the year before
    //   (`y` is `year - 1`), and from March on up to the year itself, which
    //   takes in its February 29th if it has one.
    // - `MONTH_OFFSETS` holds the days in the months before each month,
    //   modulo 7: 31 days before February leave 3. From March on each is
    //   one less, taking back the 1 that `y` gained by counting the date's
    //   own year. For example, 90 days come before April, which leaves 6,
    //   stored as 5.
    // - `day` adds the days into the month.
    //
    // A total of 0 is a Sunday: January 1st of year 1 was a Monday in the
    // Gregorian calendar, and its total is 1.
    const MONTH_OFFSETS: [Ordinal; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let y = if month < 3 { year - 1 } else { year };
    let leap_days = y / 4 - y / 100 + y / 400;
    let days_from_sunday = (y + leap_days + MONTH_OFFSETS[month as usize - 1] + day) % 7;
    days_from_sunday + SUNDAY
}

/// A day of the week written with Sunday as 0 or 7, as in a crontab, in the
/// numbering the day-of-week field is stored in, with Sunday as 1.
#[inline]
pub(crate) fn weekday_from_sunday_zero(weekday: Ordinal) -> Ordinal {
    // `% 7` turns 7 into 0, so Sunday is 0 however it was written. Every
    // day then moves up one.
    weekday % DAYS_IN_A_WEEK + 1
}

/// How many days forward it is from a day falling on `from` to the next day
/// (or the same day) falling on `to`: 0 to 6.
#[inline]
fn days_forward(from: Ordinal, to: Ordinal) -> Ordinal {
    // `to - from`, wrapped into 0 to 6. Adding a week first keeps the
    // subtraction from going below 0 when `to` comes before `from` in the
    // week, and doesn't change the remainder.
    (to + DAYS_IN_A_WEEK - from) % DAYS_IN_A_WEEK
}

/// The length of a month and the day of the week it starts on: all that
/// decides which day is the last Friday or the nearest weekday.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct MonthShape {
    /// The number of days, 28 to 31.
    pub(crate) length: Ordinal,
    /// The day of the week of the 1st, from Sunday as 1.
    pub(crate) first_weekday: Ordinal,
}

impl MonthShape {
    /// The shape of `month` (1 to 12) of `year`.
    #[inline]
    pub(crate) fn of(year: Ordinal, month: Ordinal) -> MonthShape {
        MonthShape {
            length: days_in_month(month, year),
            first_weekday: weekday(year, month, 1),
        }
    }

    /// The day of the week of `day`, from Sunday as 1.
    #[inline]
    pub(crate) fn weekday(self, day: Ordinal) -> Ordinal {
        // `day` is `day - 1` days after the 1st. Moving the 1st's day of
        // the week on by that many days, counted from Sunday as 0 so that
        // `% 7` wraps Saturday round to Sunday, and then back to counting
        // from 1.
        let first_from_sunday = self.first_weekday - SUNDAY;
        (first_from_sunday + (day - 1)) % DAYS_IN_A_WEEK + SUNDAY
    }

    /// The day of the last `weekday` of the month.
    #[inline]
    pub(crate) fn last(self, weekday: Ordinal) -> Ordinal {
        // Step back from the last day to the nearest day falling on
        // `weekday`: as many days as it is forward from `weekday` to the
        // last day's day of the week.
        self.length - days_forward(weekday, self.weekday(self.length))
    }

    /// The day of the `nth` `weekday` of the month, for `nth` from 1, or
    /// `None` if the month has fewer than `nth` of them.
    #[inline]
    pub(crate) fn nth(self, weekday: Ordinal, nth: Ordinal) -> Option<Ordinal> {
        // The first one is 0 to 6 days after the 1st, and each later one a
        // week after the one before.
        let first = 1 + days_forward(self.first_weekday, weekday);
        let day = first + DAYS_IN_A_WEEK * (nth - 1);
        (day <= self.length).then_some(day)
    }

    /// The weekday, Monday to Friday, nearest `day`, without leaving the
    /// month.
    #[inline]
    pub(crate) fn nearest_weekday(self, day: Ordinal) -> Ordinal {
        // A Saturday's nearest weekday is the Friday before and a Sunday's
        // the Monday after, unless that would leave the month. Then it's the
        // weekday two days the other way: Monday the 3rd for a Saturday on
        // the 1st, the Friday before for a Sunday on the last day.
        match self.weekday(day) {
            SATURDAY if day == 1 => 3,
            SATURDAY => day - 1,
            SUNDAY if day == self.length => day - 2,
            SUNDAY => day + 1,
            _ => day,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::time_unit::{FIRST_YEAR, LAST_YEAR};
    use jiff::civil::{date, Date, Weekday};

    /// The first of every month the search covers.
    fn months() -> impl Iterator<Item = Date> {
        (FIRST_YEAR as i16..=LAST_YEAR as i16)
            .flat_map(|year| (1..=12).map(move |month| date(year, month, 1)))
    }

    fn shape(month: Date) -> MonthShape {
        MonthShape::of(month.year() as Ordinal, month.month() as Ordinal)
    }

    fn sunday_one(weekday: Weekday) -> Ordinal {
        weekday.to_sunday_one_offset() as Ordinal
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
    fn days_in_month_agree_with_jiff() {
        for month in months() {
            assert_eq!(
                days_in_month(month.month() as Ordinal, month.year() as Ordinal),
                month.days_in_month() as Ordinal,
                "{month}"
            );
        }
    }

    #[test]
    fn weekdays_agree_with_jiff_for_every_day() {
        let mut day = date(FIRST_YEAR as i16, 1, 1);
        while day <= date(LAST_YEAR as i16, 12, 31) {
            let expected = sunday_one(day.weekday());
            let (year, month) = (day.year() as Ordinal, day.month() as Ordinal);
            assert_eq!(
                weekday(year, month, day.day() as Ordinal),
                expected,
                "{day}"
            );
            assert_eq!(
                MonthShape::of(year, month).weekday(day.day() as Ordinal),
                expected,
                "{day}"
            );
            day = day.tomorrow().unwrap();
        }
    }

    #[test]
    fn sunday_zero_numbers_convert_to_sunday_one() {
        let converted: Vec<Ordinal> = (0..=7).map(weekday_from_sunday_zero).collect();
        assert_eq!(converted, [1, 2, 3, 4, 5, 6, 7, 1]);
    }

    #[test]
    fn last_and_nth_weekdays_agree_with_jiff() {
        for month in months() {
            for weekday in WEEKDAYS {
                let last = month.nth_weekday_of_month(-1, weekday).unwrap();
                assert_eq!(
                    shape(month).last(sunday_one(weekday)),
                    last.day() as Ordinal,
                    "{month} last {weekday:?}"
                );
                for nth in 1..=5 {
                    let expected = month
                        .nth_weekday_of_month(nth as i8, weekday)
                        .ok()
                        .map(|day| day.day() as Ordinal);
                    assert_eq!(
                        shape(month).nth(sunday_one(weekday), nth),
                        expected,
                        "{month} {weekday:?} #{nth}"
                    );
                }
            }
        }
    }

    #[test]
    fn nearest_weekdays_agree_with_a_search_of_the_month() {
        let is_weekday = |day: &Date| !matches!(day.weekday(), Weekday::Saturday | Weekday::Sunday);
        for month in months() {
            for day in 1..=month.days_in_month() {
                // The closest weekday in the month. A weekend day is never
                // the same distance from two of them within the month.
                let expected = (1..=month.days_in_month())
                    .map(|d| month.with().day(d).build().unwrap())
                    .filter(is_weekday)
                    .min_by_key(|d| (d.day() - day).abs())
                    .unwrap();
                assert_eq!(
                    shape(month).nearest_weekday(day as Ordinal),
                    expected.day() as Ordinal,
                    "{month} {day}W"
                );
            }
        }
    }
}
