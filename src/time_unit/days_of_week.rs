use crate::error::*;
use crate::ordinal::{Ordinal, OrdinalSet, Ordinals};
use crate::time_unit::TimeUnitField;
use phf::phf_map;
use std::borrow::Cow;

static DAY_OF_WEEK_MAP: phf::Map<&'static str, Ordinal> = phf_map! {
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
    fn name() -> Cow<'static, str> {
        Cow::from("Days of Week")
    }
    fn inclusive_min() -> Ordinal {
        1
    }
    fn inclusive_max() -> Ordinal {
        7
    }
    fn ordinal_from_name(name: &str) -> Result<Ordinal, Error> {
        DAY_OF_WEEK_MAP
            .get(name.to_lowercase().as_ref())
            .copied()
            .ok_or_else(|| {
                ErrorKind::Expression(format!("'{}' is not a valid day of the week.", name)).into()
            })
    }
    fn ordinals(&self) -> Ordinals<'_> {
        Ordinals::Bits(self.ordinals.bits())
    }
}
