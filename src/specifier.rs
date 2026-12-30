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
    NamedRange(String, String),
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
            Specifier::NamedRange(start, end) => vec![start.as_str(), end.as_str()],
            _ => Vec::new(),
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
