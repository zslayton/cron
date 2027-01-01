use crate::ordinal::*;

#[derive(Debug, PartialEq)]
pub enum Specifier {
    /// `*`: every value.
    All,
    /// `?`: no particular value. Only the day fields accept it, and there it
    /// means every value.
    Any,
    Point(Ordinal),
    Range(Ordinal, Ordinal),
    /// A range with a name at one end or both, as in `mon-fri` or `1-fri`.
    NamedRange(RangeEnd, RangeEnd),
}

/// One end of a [`Specifier::NamedRange`]: a number or a name.
#[derive(Debug, PartialEq)]
pub enum RangeEnd {
    Ordinal(Ordinal),
    Name(String),
}

impl std::fmt::Display for RangeEnd {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RangeEnd::Ordinal(ordinal) => write!(f, "{ordinal}"),
            RangeEnd::Name(name) => f.write_str(name),
        }
    }
}

// Separating out a root specifier allows for a higher tiered specifier, allowing us to achieve
// periods with base values that are more advanced than an ordinal:
// - all: '*/2'
// - range: '10-2/2'
// - named range: 'Mon-Thurs/2'
//
// Without this separation we would end up with invalid combinations such as 'Mon/2'
#[derive(Debug, PartialEq)]
pub enum RootSpecifier {
    Specifier(Specifier),
    Period(Specifier, u32),
    NamedPoint(String),
}

impl From<Specifier> for RootSpecifier {
    fn from(specifier: Specifier) -> Self {
        Self::Specifier(specifier)
    }
}

impl RootSpecifier {
    /// The names this specifier uses, such as `mon` and `fri` in `mon-fri/2`.
    pub fn names(&self) -> Vec<&str> {
        let specifier = match self {
            RootSpecifier::NamedPoint(name) => return vec![name.as_str()],
            RootSpecifier::Specifier(specifier) | RootSpecifier::Period(specifier, _) => specifier,
        };
        match specifier {
            Specifier::NamedRange(start, end) => [start, end]
                .into_iter()
                .filter_map(|end| match end {
                    RangeEnd::Name(name) => Some(name.as_str()),
                    RangeEnd::Ordinal(_) => None,
                })
                .collect(),
            _ => Vec::new(),
        }
    }

    /// Whether this specifier is a range with a number at one end and a
    /// name at the other, as in `1-fri`.
    pub fn mixes_numbers_and_names(&self) -> bool {
        match self {
            RootSpecifier::Specifier(Specifier::NamedRange(start, end))
            | RootSpecifier::Period(Specifier::NamedRange(start, end), _) => {
                matches!(start, RangeEnd::Ordinal(_)) || matches!(end, RangeEnd::Ordinal(_))
            }
            _ => false,
        }
    }

    /// Whether this specifier uses `?`, alone or as the start of a step.
    pub fn has_any(&self) -> bool {
        matches!(
            self,
            RootSpecifier::Specifier(Specifier::Any) | RootSpecifier::Period(Specifier::Any, _)
        )
    }
}
