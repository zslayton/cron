use crate::ordinal::{Ordinal, OrdinalSet, Ordinals};
use crate::time_unit::TimeUnitField;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Minutes {
    ordinals: OrdinalSet<1, 0>,
}

impl TimeUnitField for Minutes {
    fn from_ordinals(ordinals: impl IntoIterator<Item = Ordinal>) -> Self {
        Minutes {
            ordinals: OrdinalSet::new(ordinals),
        }
    }
    fn all() -> Self {
        Minutes {
            ordinals: OrdinalSet::full(Self::inclusive_min(), Self::inclusive_max()),
        }
    }
    const FIELD: &'static str = "the minute field";
    const VALUES: &'static str = "minutes";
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
