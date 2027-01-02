use crate::ordinal::{Ordinal, OrdinalSet, Ordinals};
use crate::time_unit::TimeUnitField;
use std::sync::Arc;

/// The first year a schedule can fire in.
pub(crate) const FIRST_YEAR: Ordinal = 1970;

/// The last year a schedule can fire in, and the last year an expression can
/// name.
pub(crate) const LAST_YEAR: Ordinal = 3000;

/// Enough words to hold every year from `FIRST_YEAR` to `LAST_YEAR`.
const WORDS: usize = (LAST_YEAR - FIRST_YEAR) as usize / 64 + 1;

const _: () = assert!(LAST_YEAR <= OrdinalSet::<WORDS, FIRST_YEAR>::MAX);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Years {
    storage: YearStorage,
}

/// How a [`Years`] field holds its years.
#[derive(Clone, Debug, PartialEq, Eq)]
enum YearStorage {
    /// Every year from `FIRST_YEAR` to `LAST_YEAR`, as for `*`.
    All,
    /// The years named in the expression.
    // Most expressions name no years, so the set is shared rather than
    // stored inline, which keeps a `Schedule` small and cheap to clone.
    Set(Arc<OrdinalSet<WORDS, FIRST_YEAR>>),
}

impl TimeUnitField for Years {
    fn from_ordinals(ordinals: impl IntoIterator<Item = Ordinal>) -> Self {
        let set = OrdinalSet::new(ordinals);
        if set.bits().len() == LAST_YEAR - FIRST_YEAR + 1 {
            // Naming every year is the same as `*`.
            return Self::all();
        }
        Years {
            storage: YearStorage::Set(Arc::new(set)),
        }
    }
    fn all() -> Self {
        Years {
            storage: YearStorage::All,
        }
    }
    const FIELD: &'static str = "the year field";
    const VALUES: &'static str = "years";
    fn inclusive_min() -> Ordinal {
        FIRST_YEAR
    }
    fn inclusive_max() -> Ordinal {
        LAST_YEAR
    }
    fn ordinals(&self) -> Ordinals<'_> {
        match &self.storage {
            YearStorage::All => Ordinals::Span(FIRST_YEAR, LAST_YEAR),
            YearStorage::Set(set) => Ordinals::Bits(set.bits()),
        }
    }
}
