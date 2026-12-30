use crate::ordinal::{Bits, Ordinal, OrdinalSet};
use crate::time_unit::TimeUnitField;
use std::borrow::Cow;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Years {
    ordinals: OrdinalSet<3, 1970>,
}

impl TimeUnitField for Years {
    fn from_ordinals(ordinals: impl IntoIterator<Item = Ordinal>) -> Self {
        Years {
            ordinals: OrdinalSet::new(ordinals),
        }
    }
    fn all() -> Self {
        Years {
            ordinals: OrdinalSet::full(Self::inclusive_min(), Self::inclusive_max()),
        }
    }
    fn name() -> Cow<'static, str> {
        Cow::from("Years")
    }
    fn inclusive_min() -> Ordinal {
        1970
    }
    fn inclusive_max() -> Ordinal {
        2100
    }
    fn ordinals(&self) -> Bits<'_> {
        self.ordinals.bits()
    }
}
