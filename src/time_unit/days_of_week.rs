use crate::calendar::weekday_from_sunday_zero;
use crate::error::*;
use crate::ordinal::{Ordinal, OrdinalSet, Ordinals};
use crate::time_unit::TimeUnitField;
use phf::phf_map;

/// Day names with Sunday as 1, as in Quartz. This is also how days of the
/// week are stored, whatever an expression's numbering.
static DAY_OF_WEEK_MAP_SUNDAY_ONE: phf::Map<&'static str, Ordinal> = phf_map! {
    "sun" => 1,
    "sunday" => 1,
    "mon" => 2,
    "monday" => 2,
    "tue" => 3,
    "tues" => 3,
    "tuesday" => 3,
    "wed" => 4,
    "wednesday" => 4,
    "thu" => 5,
    "thurs" => 5,
    "thursday" => 5,
    "fri" => 6,
    "friday" => 6,
    "sat" => 7,
    "saturday" => 7,
};

/// The error for `name`, which names no day of the week, in a field
/// numbered as `T` is.
fn not_a_day_of_week<T: TimeUnitField>(name: &str) -> Error {
    ErrorKind::Expression(format!(
        "'{name}' is not a day of the week; use a number from {} to {} or a name such as 'mon'",
        T::inclusive_min(),
        T::inclusive_max()
    ))
    .into()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DaysOfWeek {
    ordinals: OrdinalSet<1, 0>,
}

impl TimeUnitField for DaysOfWeek {
    fn from_ordinals(ordinals: impl IntoIterator<Item = Ordinal>) -> Self {
        DaysOfWeek {
            ordinals: OrdinalSet::new(ordinals),
        }
    }
    fn all() -> Self {
        DaysOfWeek {
            ordinals: OrdinalSet::full(Self::inclusive_min(), Self::inclusive_max()),
        }
    }
    fn accepts_any() -> bool {
        true
    }
    const FIELD: &'static str = "the day-of-week field";
    const VALUES: &'static str = "days of the week";
    fn inclusive_min() -> Ordinal {
        1
    }
    fn inclusive_max() -> Ordinal {
        7
    }
    fn ordinal_from_name(name: &str) -> Result<Ordinal, Error> {
        DAY_OF_WEEK_MAP_SUNDAY_ONE
            .get(name.to_lowercase().as_ref())
            .copied()
            .ok_or_else(|| not_a_day_of_week::<Self>(name))
    }
    fn ordinals(&self) -> Ordinals<'_> {
        Ordinals::Bits(self.ordinals.bits())
    }
}

/// Day names with Sunday as 0, as in a crontab.
static DAY_OF_WEEK_MAP_SUNDAY_ZERO: phf::Map<&'static str, Ordinal> = phf_map! {
    "sun" => 0,
    "sunday" => 0,
    "mon" => 1,
    "monday" => 1,
    "tue" => 2,
    "tues" => 2,
    "tuesday" => 2,
    "wed" => 3,
    "wednesday" => 3,
    "thu" => 4,
    "thurs" => 4,
    "thursday" => 4,
    "fri" => 5,
    "friday" => 5,
    "sat" => 6,
    "saturday" => 6,
};

/// A day-of-week field numbered as in a crontab: 0 to 6 from Sunday, with 7
/// also meaning Sunday. Ranges and steps are expanded in this numbering, so
/// `5-7` is Friday to Sunday and `*/2` is Sunday, Tuesday, Thursday and
/// Saturday, before the days are converted with `into_days_of_week`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DaysOfWeekSundayZero {
    ordinals: OrdinalSet<1, 0>,
}

impl DaysOfWeekSundayZero {
    /// The same days, stored with Sunday as 1.
    pub fn into_days_of_week(self) -> DaysOfWeek {
        DaysOfWeek::from_ordinals(self.ordinals.bits().iter().map(weekday_from_sunday_zero))
    }
}

impl TimeUnitField for DaysOfWeekSundayZero {
    /// A range that ends with 0 ends with Sunday as 7, so `5-0` and `fri-sun`
    /// run from Friday to Sunday.
    fn range_end(start: Ordinal, end: Ordinal) -> Ordinal {
        if end == 0 && start > 0 {
            7
        } else {
            end
        }
    }
    fn from_ordinals(ordinals: impl IntoIterator<Item = Ordinal>) -> Self {
        DaysOfWeekSundayZero {
            ordinals: OrdinalSet::new(ordinals),
        }
    }
    fn all() -> Self {
        DaysOfWeekSundayZero {
            ordinals: OrdinalSet::full(Self::inclusive_min(), Self::inclusive_max()),
        }
    }
    fn accepts_any() -> bool {
        true
    }
    const FIELD: &'static str = "the day-of-week field";
    const VALUES: &'static str = "days of the week";
    fn inclusive_min() -> Ordinal {
        0
    }
    fn inclusive_max() -> Ordinal {
        7
    }
    fn ordinal_from_name(name: &str) -> Result<Ordinal, Error> {
        DAY_OF_WEEK_MAP_SUNDAY_ZERO
            .get(name.to_lowercase().as_ref())
            .copied()
            .ok_or_else(|| not_a_day_of_week::<Self>(name))
    }
    fn ordinals(&self) -> Ordinals<'_> {
        Ordinals::Bits(self.ordinals.bits())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn days(field: DaysOfWeekSundayZero) -> Vec<Ordinal> {
        field.into_days_of_week().ordinals().iter().collect()
    }

    #[test]
    fn sunday_zero_numbers_convert_to_sunday_one() {
        // 0 and 7 are both Sunday, stored as 1; Saturday, 6, is stored as 7.
        assert_eq!(days(DaysOfWeekSundayZero::from_ordinals([0])), [1]);
        assert_eq!(days(DaysOfWeekSundayZero::from_ordinals([7])), [1]);
        assert_eq!(days(DaysOfWeekSundayZero::from_ordinals([0, 7])), [1]);
        assert_eq!(
            days(DaysOfWeekSundayZero::from_ordinals([1, 2, 3, 4, 5])),
            [2, 3, 4, 5, 6]
        );
        assert_eq!(
            days(DaysOfWeekSundayZero::from_ordinals([5, 6, 7])),
            [1, 6, 7]
        );
        assert_eq!(days(DaysOfWeekSundayZero::all()), [1, 2, 3, 4, 5, 6, 7]);
    }

    #[test]
    fn names_agree_between_numberings() {
        for name in DAY_OF_WEEK_MAP_SUNDAY_ONE.keys() {
            let sunday_one = DaysOfWeek::ordinal_from_name(name).unwrap();
            let sunday_zero = DaysOfWeekSundayZero::ordinal_from_name(name).unwrap();
            assert_eq!(weekday_from_sunday_zero(sunday_zero), sunday_one, "{name}");
        }
        assert_eq!(
            DAY_OF_WEEK_MAP_SUNDAY_ONE.len(),
            DAY_OF_WEEK_MAP_SUNDAY_ZERO.len()
        );
    }
}
