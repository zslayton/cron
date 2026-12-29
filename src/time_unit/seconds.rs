use crate::ordinal::{Ordinal, OrdinalSet, Ordinals};
use crate::time_unit::TimeUnitField;
use std::borrow::Cow;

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
    fn name() -> Cow<'static, str> {
        Cow::from("Seconds")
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
