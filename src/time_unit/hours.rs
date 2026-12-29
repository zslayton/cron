use crate::ordinal::{Bits, Ordinal, OrdinalSet};
use crate::time_unit::TimeUnitField;
use std::borrow::Cow;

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
    fn name() -> Cow<'static, str> {
        Cow::from("Hours")
    }
    fn inclusive_min() -> Ordinal {
        0
    }
    fn inclusive_max() -> Ordinal {
        23
    }
    fn ordinals(&self) -> Bits<'_> {
        self.ordinals.bits()
    }
}
