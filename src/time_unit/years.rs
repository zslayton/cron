use crate::ordinal::{Ordinal, OrdinalSet, Ordinals};
use crate::time_unit::TimeUnitField;
use std::borrow::Cow;

/// The first year a schedule can fire in.
pub(crate) const FIRST_YEAR: Ordinal = 1970;

/// The last year an expression can name explicitly, as in `2024-2160` or
/// `2024/4`.
pub(crate) const LAST_EXPLICIT_YEAR: Ordinal = 2160;

/// The last year a search looks in. A year field of `*`, or no year field,
/// matches every year up to this one.
pub(crate) const LAST_SEARCHED_YEAR: Ordinal = 3000;

const _: () = assert!(LAST_EXPLICIT_YEAR <= OrdinalSet::<3, FIRST_YEAR>::MAX);
const _: () = assert!(LAST_EXPLICIT_YEAR <= LAST_SEARCHED_YEAR);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Years {
    /// The years named in the expression, or `None` for any year.
    ordinals: Option<OrdinalSet<3, FIRST_YEAR>>,
}

impl TimeUnitField for Years {
    fn from_ordinals(ordinals: impl IntoIterator<Item = Ordinal>) -> Self {
        Years {
            ordinals: Some(OrdinalSet::new(ordinals)),
        }
    }
    fn all() -> Self {
        Years { ordinals: None }
    }
    fn name() -> Cow<'static, str> {
        Cow::from("Years")
    }
    fn inclusive_min() -> Ordinal {
        FIRST_YEAR
    }
    fn inclusive_max() -> Ordinal {
        LAST_EXPLICIT_YEAR
    }
    fn ordinals(&self) -> Ordinals<'_> {
        match &self.ordinals {
            Some(set) => Ordinals::Bits(set.bits()),
            None => Ordinals::Span(FIRST_YEAR, LAST_SEARCHED_YEAR),
        }
    }
    /// Only `*`, `?` or a missing year field means any year. An explicit
    /// range of every nameable year still ends with [`LAST_EXPLICIT_YEAR`].
    fn allows_all(&self) -> bool {
        self.ordinals.is_none()
    }
}
