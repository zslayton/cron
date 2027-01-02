use std::fmt;
use std::marker::PhantomData;

use crate::error::*;
use crate::ordinal::{Ordinal, OrdinalSet, Ordinals};
use crate::time_unit::TimeUnitField;

/// What sets one field apart from another: the values it takes, how error
/// messages describe it, and the names it accepts, if any.
pub trait FieldKind {
    /// The smallest value.
    const MIN: Ordinal;
    /// The largest value.
    const MAX: Ordinal;
    /// See [`TimeUnitField::FIELD`].
    const FIELD: &'static str;
    /// See [`TimeUnitField::VALUES`].
    const VALUES: &'static str;
    /// The name of the field's type, as its `Debug` output shows it.
    const TYPE_NAME: &'static str;
    /// See [`TimeUnitField::ACCEPTS_ANY`].
    const ACCEPTS_ANY: bool = false;

    /// See [`TimeUnitField::ordinal_from_name`]. Fields without names
    /// reject every name.
    fn ordinal_from_name(name: &str) -> Result<Ordinal, Error> {
        Err(no_names(Self::FIELD, name))
    }

    /// See [`TimeUnitField::range_end`].
    fn range_end(_start: Ordinal, end: Ordinal) -> Ordinal {
        end
    }
}

/// The error for a name in `field`, a field that accepts only numbers.
pub(crate) fn no_names(field: &str, name: &str) -> Error {
    ErrorKind::Expression(format!(
        "{field} accepts only numbers, not names such as '{name}'"
    ))
    .into()
}

/// A field whose values all fit in one 64-bit word: every field but the
/// years.
pub struct BitField<K> {
    pub(super) ordinals: OrdinalSet<1, 0>,
    kind: PhantomData<K>,
}

// Written out rather than derived: a derive would require `K` itself to be
// `Clone`, `PartialEq` and so on, and the `Debug` output keeps the field's
// own name, as in `Minutes { ordinals: {0, 30} }`.
impl<K> Clone for BitField<K> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<K> Copy for BitField<K> {}

impl<K> PartialEq for BitField<K> {
    fn eq(&self, other: &Self) -> bool {
        self.ordinals == other.ordinals
    }
}

impl<K> Eq for BitField<K> {}

impl<K: FieldKind> fmt::Debug for BitField<K> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(K::TYPE_NAME)
            .field("ordinals", &self.ordinals)
            .finish()
    }
}

impl<K: FieldKind> TimeUnitField for BitField<K> {
    const MIN: Ordinal = K::MIN;
    const MAX: Ordinal = K::MAX;
    const FIELD: &'static str = K::FIELD;
    const VALUES: &'static str = K::VALUES;
    const ACCEPTS_ANY: bool = K::ACCEPTS_ANY;

    fn from_ordinals(ordinals: impl IntoIterator<Item = Ordinal>) -> Self {
        BitField {
            ordinals: OrdinalSet::new(ordinals),
            kind: PhantomData,
        }
    }
    fn all() -> Self {
        BitField {
            ordinals: OrdinalSet::full(K::MIN, K::MAX),
            kind: PhantomData,
        }
    }
    fn ordinals(&self) -> Ordinals<'_> {
        Ordinals::Bits(self.ordinals.bits())
    }
    fn ordinal_from_name(name: &str) -> Result<Ordinal, Error> {
        K::ordinal_from_name(name)
    }
    fn range_end(start: Ordinal, end: Ordinal) -> Ordinal {
        K::range_end(start, end)
    }
}

/// The seconds field: 0 to 59.
pub enum Second {}

impl FieldKind for Second {
    const MIN: Ordinal = 0;
    const MAX: Ordinal = 59;
    const FIELD: &'static str = "the seconds field";
    const VALUES: &'static str = "seconds";
    const TYPE_NAME: &'static str = "Seconds";
}

/// The minute field: 0 to 59.
pub enum Minute {}

impl FieldKind for Minute {
    const MIN: Ordinal = 0;
    const MAX: Ordinal = 59;
    const FIELD: &'static str = "the minute field";
    const VALUES: &'static str = "minutes";
    const TYPE_NAME: &'static str = "Minutes";
}

/// The hour field: 0 to 23.
pub enum Hour {}

impl FieldKind for Hour {
    const MIN: Ordinal = 0;
    const MAX: Ordinal = 23;
    const FIELD: &'static str = "the hour field";
    const VALUES: &'static str = "hours";
    const TYPE_NAME: &'static str = "Hours";
}

/// The day-of-month field: 1 to 31, or `?` for every day.
pub enum DayOfMonth {}

impl FieldKind for DayOfMonth {
    const MIN: Ordinal = 1;
    const MAX: Ordinal = 31;
    const FIELD: &'static str = "the day-of-month field";
    const VALUES: &'static str = "days of the month";
    const TYPE_NAME: &'static str = "DaysOfMonth";
    const ACCEPTS_ANY: bool = true;
}
