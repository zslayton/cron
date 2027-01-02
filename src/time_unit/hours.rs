use crate::ordinal::{Ordinal, OrdinalSet, Ordinals};
use crate::time_unit::TimeUnitField;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hours {
    ordinals: OrdinalSet<1, 0>,
}

impl TimeUnitField for Hours {
    fn from_ordinals(ordinals: impl IntoIterator<Item = Ordinal>) -> Self {
        Hours {
            ordinals: OrdinalSet::new(ordinals),
        }
    }
    fn all() -> Self {
        Hours {
            ordinals: OrdinalSet::full(Self::inclusive_min(), Self::inclusive_max()),
        }
    }
    const FIELD: &'static str = "the hour field";
    const VALUES: &'static str = "hours";
    fn inclusive_min() -> Ordinal {
        0
    }
    fn inclusive_max() -> Ordinal {
        23
    }
    fn ordinals(&self) -> Ordinals<'_> {
        Ordinals::Bits(self.ordinals.bits())
    }
}
