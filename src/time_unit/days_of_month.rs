use crate::ordinal::{Ordinal, OrdinalSet, Ordinals};
use crate::time_unit::TimeUnitField;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DaysOfMonth {
    ordinals: OrdinalSet<1, 0>,
}

impl TimeUnitField for DaysOfMonth {
    fn from_ordinals(ordinals: impl IntoIterator<Item = Ordinal>) -> Self {
        DaysOfMonth {
            ordinals: OrdinalSet::new(ordinals),
        }
    }
    fn all() -> Self {
        DaysOfMonth {
            ordinals: OrdinalSet::full(Self::inclusive_min(), Self::inclusive_max()),
        }
    }
    fn accepts_any() -> bool {
        true
    }
    const FIELD: &'static str = "the day-of-month field";
    const VALUES: &'static str = "days of the month";
    fn inclusive_min() -> Ordinal {
        1
    }
    fn inclusive_max() -> Ordinal {
        31
    }
    fn ordinals(&self) -> Ordinals<'_> {
        Ordinals::Bits(self.ordinals.bits())
    }
}
