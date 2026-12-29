use crate::ordinal::{Ordinal, OrdinalSet, Ordinals};
use crate::time_unit::TimeUnitField;
use std::borrow::Cow;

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
    fn name() -> Cow<'static, str> {
        Cow::from("Minutes")
    }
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
