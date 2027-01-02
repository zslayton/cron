use crate::error::*;
use crate::ordinal::{Ordinal, OrdinalSet, Ordinals};
use crate::time_unit::TimeUnitField;
use phf::phf_map;

static MONTH_MAP: phf::Map<&'static str, Ordinal> = phf_map! {
    "jan" => 1,
    "january" => 1,
    "feb" => 2,
    "february" => 2,
    "mar" => 3,
    "march" => 3,
    "apr" => 4,
    "april" => 4,
    "may" => 5,
    "jun" => 6,
    "june" => 6,
    "jul" => 7,
    "july" => 7,
    "aug" => 8,
    "august" => 8,
    "sep" => 9,
    "september" => 9,
    "oct" => 10,
    "october" => 10,
    "nov" => 11,
    "november" => 11,
    "dec" => 12,
    "december" => 12,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Months {
    ordinals: OrdinalSet<1, 0>,
}

impl TimeUnitField for Months {
    fn from_ordinals(ordinals: impl IntoIterator<Item = Ordinal>) -> Self {
        Months {
            ordinals: OrdinalSet::new(ordinals),
        }
    }
    fn all() -> Self {
        Months {
            ordinals: OrdinalSet::full(Self::inclusive_min(), Self::inclusive_max()),
        }
    }
    const FIELD: &'static str = "the month field";
    const VALUES: &'static str = "months";
    fn inclusive_min() -> Ordinal {
        1
    }
    fn inclusive_max() -> Ordinal {
        12
    }
    fn ordinal_from_name(name: &str) -> Result<Ordinal, Error> {
        MONTH_MAP
            .get(name.to_lowercase().as_ref())
            .copied()
            .ok_or_else(|| {
                ErrorKind::Expression(format!(
                    "'{name}' is not a month; use a number from 1 to 12 or a name such as 'jan'"
                ))
                .into()
            })
    }
    fn ordinals(&self) -> Ordinals<'_> {
        Ordinals::Bits(self.ordinals.bits())
    }
}
