mod bit_field;
mod days_of_week;
mod months;
mod years;

pub use self::bit_field::{BitField, FieldKind};
pub use self::years::Years;

pub type Seconds = BitField<bit_field::Second>;
pub type Minutes = BitField<bit_field::Minute>;
pub type Hours = BitField<bit_field::Hour>;
pub type DaysOfMonth = BitField<bit_field::DayOfMonth>;
pub type Months = BitField<months::Month>;
/// Days of the week, stored with Sunday as 1.
pub type DaysOfWeek = BitField<days_of_week::DayOfWeek>;
/// Days of the week as a crontab numbers them, before conversion to
/// [`DaysOfWeek`].
pub type DaysOfWeekSundayZero = BitField<days_of_week::DayOfWeekSundayZero>;
pub(crate) use self::years::{FIRST_YEAR, LAST_YEAR};

use crate::error::*;
use crate::ordinal::{Ordinal, Ordinals, OrdinalsIter};
use crate::specifier::{RangeEnd, RootSpecifier, Specifier};
use std::ops::{Bound, RangeBounds, RangeInclusive};

/// An iterator over the ordinals of a [`TimeUnitSpec`], from lowest to
/// highest. See [`TimeUnitSpec::iter`].
pub struct OrdinalIter<'a> {
    bits: OrdinalsIter<'a>,
}

impl Iterator for OrdinalIter<'_> {
    type Item = Ordinal;
    fn next(&mut self) -> Option<Ordinal> {
        self.bits.next()
    }
}

impl DoubleEndedIterator for OrdinalIter<'_> {
    fn next_back(&mut self) -> Option<Self::Item> {
        self.bits.next_back()
    }
}

/// An iterator over the ordinals of a [`TimeUnitSpec`] within a range, from
/// lowest to highest. See [`TimeUnitSpec::range`].
pub struct OrdinalRangeIter<'a> {
    bits: OrdinalsIter<'a>,
}

impl Iterator for OrdinalRangeIter<'_> {
    type Item = Ordinal;
    fn next(&mut self) -> Option<Ordinal> {
        self.bits.next()
    }
}

impl DoubleEndedIterator for OrdinalRangeIter<'_> {
    fn next_back(&mut self) -> Option<Self::Item> {
        self.bits.next_back()
    }
}

/// Methods exposing a schedule's configured ordinals for each individual unit of time.
/// # Example
/// ```
/// use cron::{Dialect, TimeUnitSpec};
/// use std::ops::Bound::{Included,Excluded};
///
/// let expression = "* * * * * ? 2015-2044";
/// let schedule = Dialect::quartz().parse(expression).expect("Failed to parse expression.");
///
/// // Membership
/// assert_eq!(true, schedule.years().includes(2031));
/// assert_eq!(false, schedule.years().includes(1969));
///
/// // Number of years specified
/// assert_eq!(30, schedule.years().count());
///
/// // Iterator
/// let mut years_iter = schedule.years().iter();
/// assert_eq!(Some(2015), years_iter.next());
/// assert_eq!(Some(2016), years_iter.next());
/// // ...
///
/// // Range Iterator
/// let mut five_year_plan = schedule.years().range((Included(2017), Excluded(2017 + 5)));
/// assert_eq!(Some(2017), five_year_plan.next());
/// assert_eq!(Some(2018), five_year_plan.next());
/// assert_eq!(Some(2019), five_year_plan.next());
/// assert_eq!(Some(2020), five_year_plan.next());
/// assert_eq!(Some(2021), five_year_plan.next());
/// assert_eq!(None, five_year_plan.next());
/// ```
pub trait TimeUnitSpec {
    /// Returns true if the provided ordinal was included in the schedule spec for the unit of time
    /// being described.
    /// # Example
    /// ```
    /// use cron::{Dialect, TimeUnitSpec};
    ///
    /// let expression = "* * * * * ? 2015-2044";
    /// let schedule = Dialect::quartz().parse(expression).expect("Failed to parse expression.");
    ///
    /// // Membership
    /// assert_eq!(true, schedule.years().includes(2031));
    /// assert_eq!(false, schedule.years().includes(2004));
    /// ```
    fn includes(&self, ordinal: Ordinal) -> bool;

    /// Provides an iterator which will return each included ordinal for this schedule in order from
    /// lowest to highest.
    /// # Example
    /// ```
    /// use cron::{Schedule,TimeUnitSpec};
    /// use std::str::FromStr;
    ///
    /// let expression = "* * * 5-8 *";
    /// let schedule = Schedule::from_str(expression).expect("Failed to parse expression.");
    ///
    /// // Iterator
    /// let mut summer = schedule.months().iter();
    /// assert_eq!(Some(5), summer.next());
    /// assert_eq!(Some(6), summer.next());
    /// assert_eq!(Some(7), summer.next());
    /// assert_eq!(Some(8), summer.next());
    /// assert_eq!(None, summer.next());
    /// ```
    fn iter(&self) -> OrdinalIter<'_>;

    /// Provides an iterator which will return each included ordinal within the specified range.
    /// # Example
    /// ```
    /// use cron::{Schedule,TimeUnitSpec};
    /// use std::ops::Bound::{Included,Excluded};
    /// use std::str::FromStr;
    ///
    /// let expression = "* * 1,15 * *";
    /// let schedule = Schedule::from_str(expression).expect("Failed to parse expression.");
    ///
    /// // Range Iterator
    /// let mut mid_month_paydays = schedule.days_of_month().range((Included(10), Included(20)));
    /// assert_eq!(Some(15), mid_month_paydays.next());
    /// assert_eq!(None, mid_month_paydays.next());
    /// ```
    fn range<R>(&self, range: R) -> OrdinalRangeIter<'_>
    where
        R: RangeBounds<Ordinal>;

    /// Returns the number of ordinals included in the associated schedule
    /// # Example
    /// ```
    /// use cron::{Schedule,TimeUnitSpec};
    /// use std::str::FromStr;
    ///
    /// let expression = "* * 1,15 * *";
    /// let schedule = Schedule::from_str(expression).expect("Failed to parse expression.");
    ///
    /// assert_eq!(2, schedule.days_of_month().count());
    /// ```
    fn count(&self) -> u32;

    /// Checks if this TimeUnitSpec is defined as all possibilities (thus created with a '*', '?' or in the case of weekdays '1-7')
    /// # Example
    /// ```
    /// use cron::{Schedule,TimeUnitSpec};
    /// use std::str::FromStr;
    ///
    /// let expression = "* * 1,15 * *";
    /// let schedule = Schedule::from_str(expression).expect("Failed to parse expression.");
    ///
    /// assert_eq!(false, schedule.days_of_month().is_all());
    /// assert_eq!(true, schedule.months().is_all());
    /// ```
    fn is_all(&self) -> bool;
}

impl<T> TimeUnitSpec for T
where
    T: TimeUnitField,
{
    fn includes(&self, ordinal: Ordinal) -> bool {
        self.ordinals().contains(ordinal)
    }
    fn iter(&self) -> OrdinalIter<'_> {
        OrdinalIter {
            bits: self.ordinals().iter(),
        }
    }
    fn range<R>(&'_ self, range: R) -> OrdinalRangeIter<'_>
    where
        R: RangeBounds<Ordinal>,
    {
        // An empty range is represented by `lo > hi`.
        let lo = match range.start_bound() {
            Bound::Included(&lo) => Some(lo),
            Bound::Excluded(&lo) => lo.checked_add(1),
            Bound::Unbounded => Some(Ordinal::MIN),
        };
        let hi = match range.end_bound() {
            Bound::Included(&hi) => Some(hi),
            Bound::Excluded(&hi) => hi.checked_sub(1),
            Bound::Unbounded => Some(Ordinal::MAX),
        };
        let (lo, hi) = match (lo, hi) {
            (Some(lo), Some(hi)) => (lo, hi),
            _ => (1, 0),
        };
        OrdinalRangeIter {
            bits: self.ordinals().range(lo, hi),
        }
    }
    fn count(&self) -> u32 {
        self.ordinals().len()
    }

    fn is_all(&self) -> bool {
        self.allows_all()
    }
}

pub trait TimeUnitField
where
    Self: Sized,
{
    /// The field with exactly the given ordinals, which must already be
    /// validated.
    fn from_ordinals(ordinals: impl IntoIterator<Item = Ordinal>) -> Self;
    /// The field, for error messages, as in "the minute field".
    const FIELD: &'static str;
    /// What the field's values are, for error messages, as in "minutes".
    const VALUES: &'static str;
    /// The smallest value the field takes.
    const MIN: Ordinal;
    /// The largest value the field takes.
    const MAX: Ordinal;
    /// Whether the field accepts `?`, which means every value.
    const ACCEPTS_ANY: bool = false;
    fn ordinals(&self) -> Ordinals<'_>;

    /// Whether the field allows every value. See [`TimeUnitSpec::is_all`].
    fn allows_all(&self) -> bool {
        let max_supported_ordinals = Self::MAX - Self::MIN + 1;
        self.ordinals().len() == max_supported_ordinals
    }

    /// The end of a range written as `start-end`, before the range is
    /// checked. Most fields use `end` as written. A field can override this
    /// to give some backward ranges a meaning, as the crontab day-of-week
    /// field does for `5-0` (Friday to Sunday); the override can look at
    /// `start` to tell such a range apart.
    fn range_end(_start: Ordinal, end: Ordinal) -> Ordinal {
        end
    }

    fn from_ordinal(ordinal: Ordinal) -> Self {
        Self::from_ordinals([ordinal])
    }

    fn supported_ordinals() -> RangeInclusive<Ordinal> {
        Self::MIN..=Self::MAX
    }

    fn all() -> Self {
        Self::from_ordinals(Self::supported_ordinals())
    }

    fn ordinal_from_name(name: &str) -> Result<Ordinal, Error> {
        Err(bit_field::no_names(Self::FIELD, name))
    }
    /// The ordinal one end of a range stands for, whether it is a number or
    /// a name.
    fn ordinal_from_range_end(end: &RangeEnd) -> Result<Ordinal, Error> {
        match end {
            RangeEnd::Ordinal(ordinal) => Ok(*ordinal),
            RangeEnd::Name(name) => Self::ordinal_from_name(name),
        }
    }
    fn validate_ordinal(ordinal: Ordinal) -> Result<Ordinal, Error> {
        if Self::supported_ordinals().contains(&ordinal) {
            Ok(ordinal)
        } else {
            Err(ErrorKind::Expression(format!(
                "'{ordinal}' is out of range: {} run from {} to {}",
                Self::VALUES,
                Self::MIN,
                Self::MAX
            ))
            .into())
        }
    }

    /// The range from `start` to `end`, the ends of the range `written`,
    /// after checking each end and their order.
    fn validate_range(
        start: Ordinal,
        end: Ordinal,
        written: &Specifier,
    ) -> Result<RangeInclusive<Ordinal>, Error> {
        let start = Self::validate_ordinal(start)?;
        let end = Self::validate_ordinal(Self::range_end(start, end))?;
        if start <= end {
            Ok(start..=end)
        } else {
            Err(ErrorKind::Expression(format!(
                "the range '{written}' runs backward, and ranges can't wrap around; \
                 list two ranges instead"
            ))
            .into())
        }
    }

    /// The ordinals a specifier stands for: always a contiguous range. Single
    /// points are not validated here.
    fn ordinals_from_specifier(specifier: &Specifier) -> Result<RangeInclusive<Ordinal>, Error> {
        use self::Specifier::*;
        match *specifier {
            All => Ok(Self::supported_ordinals()),
            Any if Self::ACCEPTS_ANY => Ok(Self::supported_ordinals()),
            Any => Err(ErrorKind::Expression(format!(
                "{} does not accept '?'; only the day fields do",
                Self::FIELD
            ))
            .into()),
            Point(ordinal) => Ok(ordinal..=ordinal),
            Range(start, end) => Self::validate_range(start, end, specifier),
            NamedRange(ref start, ref end) => Self::validate_range(
                Self::ordinal_from_range_end(start)?,
                Self::ordinal_from_range_end(end)?,
                specifier,
            ),
        }
    }

    /// The ordinals a root specifier stands for, in ascending order. Single
    /// points are not validated here.
    fn ordinals_from_root_specifier(root_specifier: &RootSpecifier) -> Result<Vec<Ordinal>, Error> {
        let ordinals = match root_specifier {
            RootSpecifier::Specifier(specifier) => {
                Self::ordinals_from_specifier(specifier)?.collect()
            }
            RootSpecifier::Period(start, step) => {
                if *step < 1 || *step > Self::MAX {
                    return Err(ErrorKind::Expression(format!(
                        "the step in '{root_specifier}' must be from 1 to {}",
                        Self::MAX,
                    ))
                    .into());
                }

                let base = match start {
                    // A point prior to a period implies a range whose start is the specified
                    // point and terminating inclusively with the inclusive max
                    Specifier::Point(start) => {
                        let start = Self::validate_ordinal(*start)?;
                        start..=Self::MAX
                    }
                    specifier => Self::ordinals_from_specifier(specifier)?,
                };
                base.into_iter().step_by(*step as usize).collect()
            }
            RootSpecifier::NamedPoint(ref name) => vec![Self::ordinal_from_name(name)?],
            // The day fields take these out before reading the rest.
            RootSpecifier::MonthDay(day) => Err(ErrorKind::Expression(format!(
                "{} does not accept '{}'; only the day fields do",
                Self::FIELD,
                day.text()
            )))?,
        };
        Ok(ordinals)
    }
}

#[cfg(test)]
mod tests {
    use crate::Dialect;

    #[test]
    fn out_of_range_errors_give_the_whole_range() {
        for (expr, expected) in [
            (
                "60 * * * *",
                "'60' is out of range: minutes run from 0 to 59",
            ),
            ("0 24 * * *", "'24' is out of range: hours run from 0 to 23"),
            (
                "0 0 32 * *",
                "'32' is out of range: days of the month run from 1 to 31",
            ),
            (
                "0 0 * 13 *",
                "'13' is out of range: months run from 1 to 12",
            ),
        ] {
            let error = Dialect::default().parse(expr).unwrap_err().to_string();
            assert_eq!(error, expected, "{expr}");
        }
    }

    #[test]
    fn range_errors_quote_the_written_end() {
        // In the crontab numbering, a range ending in 0 ends on Sunday as 7,
        // but the error names the ends as written.
        let error = Dialect::default()
            .parse("0 0 * * 8-0")
            .unwrap_err()
            .to_string();
        assert_eq!(
            error,
            "'8' is out of range: days of the week run from 0 to 7"
        );
        let error = Dialect::default()
            .parse("0 0 * * 3-1")
            .unwrap_err()
            .to_string();
        assert_eq!(
            error,
            "the range '3-1' runs backward, and ranges can't wrap around; \
             list two ranges instead"
        );
    }
}
