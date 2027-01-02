mod days_of_month;
mod days_of_week;
mod hours;
mod minutes;
mod months;
mod seconds;
mod years;

pub use self::days_of_month::DaysOfMonth;
pub use self::days_of_week::{DaysOfWeek, DaysOfWeekSundayZero};
pub use self::hours::Hours;
pub use self::minutes::Minutes;
pub use self::months::Months;
pub use self::seconds::Seconds;
pub use self::years::Years;
pub(crate) use self::years::{FIRST_YEAR, LAST_YEAR};

use crate::error::*;
use crate::ordinal::{Ordinal, Ordinals, OrdinalsIter};
use crate::specifier::{RangeEnd, RootSpecifier, Specifier};
use std::borrow::Cow;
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
    fn name() -> Cow<'static, str>;
    fn inclusive_min() -> Ordinal;
    fn inclusive_max() -> Ordinal;
    fn ordinals(&self) -> Ordinals<'_>;

    /// Whether the field allows every value. See [`TimeUnitSpec::is_all`].
    fn allows_all(&self) -> bool {
        let max_supported_ordinals = Self::inclusive_max() - Self::inclusive_min() + 1;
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

    /// Whether the field accepts `?`, which means every value.
    fn accepts_any() -> bool {
        false
    }
    fn from_ordinal(ordinal: Ordinal) -> Self {
        Self::from_ordinals([ordinal])
    }

    fn supported_ordinals() -> RangeInclusive<Ordinal> {
        Self::inclusive_min()..=Self::inclusive_max()
    }

    fn all() -> Self {
        Self::from_ordinals(Self::supported_ordinals())
    }

    fn ordinal_from_name(name: &str) -> Result<Ordinal, Error> {
        Err(ErrorKind::Expression(format!(
            "The '{}' field does not support using names. '{}' \
             specified.",
            Self::name(),
            name
        ))
        .into())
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
        //println!("validate_ordinal for {} => {}", Self::name(), ordinal);
        match ordinal {
            i if i < Self::inclusive_min() => Err(ErrorKind::Expression(format!(
                "{} must be greater than or equal to {}. ('{}' \
                 specified.)",
                Self::name(),
                Self::inclusive_min(),
                i
            ))
            .into()),
            i if i > Self::inclusive_max() => Err(ErrorKind::Expression(format!(
                "{} must be less than or equal to {}. ('{}' specified.)",
                Self::name(),
                Self::inclusive_max(),
                i
            ))
            .into()),
            i => Ok(i),
        }
    }

    /// The ordinals a specifier stands for: always a contiguous range. Single
    /// points are not validated here.
    fn ordinals_from_specifier(specifier: &Specifier) -> Result<RangeInclusive<Ordinal>, Error> {
        use self::Specifier::*;
        match *specifier {
            All => Ok(Self::supported_ordinals()),
            Any if Self::accepts_any() => Ok(Self::supported_ordinals()),
            Any => Err(ErrorKind::Expression(format!(
                "{} does not accept '?'; only the day fields do",
                Self::name()
            ))
            .into()),
            Point(ordinal) => Ok(ordinal..=ordinal),
            Range(start, written_end) => {
                let end = Self::range_end(start, written_end);
                match (Self::validate_ordinal(start), Self::validate_ordinal(end)) {
                    (Ok(start), Ok(end)) if start <= end => Ok(start..=end),
                    _ => Err(ErrorKind::Expression(format!(
                        "Invalid range for {}: {}-{}",
                        Self::name(),
                        start,
                        written_end
                    ))
                    .into()),
                }
            }
            NamedRange(ref start_name, ref end_name) => {
                let start = Self::ordinal_from_range_end(start_name)?;
                let end = Self::range_end(start, Self::ordinal_from_range_end(end_name)?);
                match (Self::validate_ordinal(start), Self::validate_ordinal(end)) {
                    (Ok(start), Ok(end)) if start <= end => Ok(start..=end),
                    _ => Err(ErrorKind::Expression(format!(
                        "Invalid named range for {}: {}-{}",
                        Self::name(),
                        start_name,
                        end_name
                    ))
                    .into()),
                }
            }
        }
    }

    /// The ordinals a root specifier stands for, in ascending order. Single
    /// points are not validated here.
    fn ordinals_from_root_specifier(root_specifier: &RootSpecifier) -> Result<Vec<Ordinal>, Error> {
        let ordinals = match root_specifier {
            RootSpecifier::Specifier(specifier) => {
                Self::ordinals_from_specifier(specifier)?.collect()
            }
            RootSpecifier::Period(_, 0) => Err(ErrorKind::Expression(
                "range step cannot be zero".to_string(),
            ))?,
            RootSpecifier::Period(start, step) => {
                if *step < 1 || *step > Self::inclusive_max() {
                    return Err(ErrorKind::Expression(format!(
                        "{} must be between 1 and {}. ('{}' specified.)",
                        Self::name(),
                        Self::inclusive_max(),
                        step,
                    ))
                    .into());
                }

                let base = match start {
                    // A point prior to a period implies a range whose start is the specified
                    // point and terminating inclusively with the inclusive max
                    Specifier::Point(start) => {
                        let start = Self::validate_ordinal(*start)?;
                        start..=Self::inclusive_max()
                    }
                    specifier => Self::ordinals_from_specifier(specifier)?,
                };
                base.into_iter().step_by(*step as usize).collect()
            }
            RootSpecifier::NamedPoint(ref name) => vec![Self::ordinal_from_name(name)?],
            // The day fields take these out before reading the rest.
            RootSpecifier::MonthDay(day) => Err(ErrorKind::Expression(format!(
                "{} does not accept '{}'; only the day fields do",
                Self::name(),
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
    fn upper_bound_error_allows_inclusive_max() {
        for (expr, expected) in [
            (
                "60 * * * *",
                "Minutes must be less than or equal to 59. ('60' specified.)",
            ),
            (
                "0 24 * * *",
                "Hours must be less than or equal to 23. ('24' specified.)",
            ),
            (
                "0 0 32 * *",
                "Days of Month must be less than or equal to 31. ('32' specified.)",
            ),
            (
                "0 0 * 13 *",
                "Months must be less than or equal to 12. ('13' specified.)",
            ),
        ] {
            let error = Dialect::default().parse(expr).unwrap_err().to_string();
            assert_eq!(error, expected, "{expr}");
        }
    }

    #[test]
    fn invalid_range_error_quotes_the_written_end() {
        let error = Dialect::default()
            .parse("0 0 * * 8-0")
            .unwrap_err()
            .to_string();
        assert_eq!(error, "Invalid range for Days of Week: 8-0");
    }
}
