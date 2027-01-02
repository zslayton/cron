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

/// The specifier as it would be written, for error messages. Numbers are
/// written without leading zeros.
impl std::fmt::Display for Specifier {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Specifier::All => f.write_str("*"),
            Specifier::Any => f.write_str("?"),
            Specifier::Point(ordinal) => write!(f, "{ordinal}"),
            Specifier::Range(start, end) => write!(f, "{start}-{end}"),
            Specifier::NamedRange(start, end) => write!(f, "{start}-{end}"),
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
    /// A day that depends on the month, such as `L` or `5#3`.
    MonthDay(MonthDay),
}

/// The root specifier as it would be written, for error messages.
impl std::fmt::Display for RootSpecifier {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RootSpecifier::Specifier(specifier) => write!(f, "{specifier}"),
            RootSpecifier::Period(start, step) => write!(f, "{start}/{step}"),
            RootSpecifier::NamedPoint(name) => f.write_str(name),
            RootSpecifier::MonthDay(day) => f.write_str(&day.text()),
        }
    }
}

/// A day of the week in a [`MonthDay`], as written: a number in the
/// expression's numbering, or a name.
#[derive(Debug, PartialEq)]
pub enum Weekday {
    Number(u32),
    Name(String),
}

/// A day that depends on the month it's in.
#[derive(Debug, PartialEq)]
pub enum MonthDay {
    /// `L`: the last day of the month in the day-of-month field. In Quartz's
    /// day-of-week field, on its own, Saturday.
    Last,
    /// `L-3`: the given number of days before the last day of the month.
    BeforeLast(u32),
    /// `LW`: the last weekday (Monday to Friday) of the month.
    LastWeekday,
    /// `15W`: the weekday nearest the given day, in the same month.
    NearestWeekday(u32),
    /// `5L` or `FRIL`: the last of the given day of the week in the month.
    LastOf(Weekday),
    /// `5#3` or `FRI#3`: the given occurrence, from 1 to 5, of the day of
    /// the week in the month.
    Nth(Weekday, u32),
}

impl MonthDay {
    /// The day as written in an expression, for error messages.
    pub fn text(&self) -> String {
        let weekday = |weekday: &Weekday| match weekday {
            Weekday::Number(number) => number.to_string(),
            Weekday::Name(name) => name.clone(),
        };
        match self {
            MonthDay::Last => "L".to_string(),
            MonthDay::BeforeLast(days) => format!("L-{days}"),
            MonthDay::LastWeekday => "LW".to_string(),
            MonthDay::NearestWeekday(day) => format!("{day}W"),
            MonthDay::LastOf(day) => format!("{}L", weekday(day)),
            MonthDay::Nth(day, nth) => format!("{}#{nth}", weekday(day)),
        }
    }

    /// Whether this day belongs in the day-of-month field rather than the
    /// day-of-week field. `L` on its own can appear in either.
    pub fn in_day_of_month(&self) -> bool {
        matches!(
            self,
            MonthDay::Last
                | MonthDay::BeforeLast(_)
                | MonthDay::LastWeekday
                | MonthDay::NearestWeekday(_)
        )
    }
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
            RootSpecifier::MonthDay(MonthDay::LastOf(Weekday::Name(name)))
            | RootSpecifier::MonthDay(MonthDay::Nth(Weekday::Name(name), _)) => {
                return vec![name.as_str()]
            }
            RootSpecifier::MonthDay(_) => return Vec::new(),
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
