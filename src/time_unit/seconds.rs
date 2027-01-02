use crate::ordinal::{Ordinal, OrdinalSet, Ordinals};
use crate::time_unit::TimeUnitField;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seconds {
    ordinals: OrdinalSet<1, 0>,
}

impl TimeUnitField for Seconds {
    fn from_ordinals(ordinals: impl IntoIterator<Item = Ordinal>) -> Self {
        Seconds {
            ordinals: OrdinalSet::new(ordinals),
        }
    }
    fn all() -> Self {
        Seconds {
            ordinals: OrdinalSet::full(Self::inclusive_min(), Self::inclusive_max()),
        }
    }
    const FIELD: &'static str = "the seconds field";
    const VALUES: &'static str = "seconds";
    fn inclusive_min() -> Ordinal {
        0
    }
    fn inclusive_max() -> Ordinal {
        59
    }
    fn ordinals(&self) -> Ordinals<'_> {
        Ordinals::Bits(self.ordinals.bits())
    }
}
