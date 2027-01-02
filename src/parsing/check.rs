//! The checks for dialects that follow an implementation exactly, such as
//! `Dialect::crontab()` and `Dialect::quartz()`: syntax the grammar reads
//! but that implementation rejects.

use crate::dialect::{Layout, Strictness};
use crate::error::{Error, ErrorKind};
use crate::specifier::*;

use super::grammar::Field;

/// Rejects syntax that the implementation a strict dialect follows doesn't
/// accept. Lenient dialects accept everything the grammar does.
pub(super) fn check_strict_syntax(
    strictness: Strictness,
    fields: &[Field],
    layout: Layout,
) -> Result<(), Error> {
    let implementation = match strictness {
        Strictness::Lenient => return Ok(()),
        Strictness::Crontab => "a crontab",
        Strictness::Quartz => "Quartz",
    };
    let error = |message: String| Err(ErrorKind::Expression(message).into());

    for field in fields {
        for root_specifier in &field.specifiers {
            for name in root_specifier.names() {
                if name.len() != 3 {
                    return error(format!(
                        "{implementation} accepts only three-letter names, such as 'mon' or \
                         'jan'; found '{name}'"
                    ));
                }
            }
            match root_specifier {
                RootSpecifier::Period(Specifier::Point(_), _)
                    if strictness == Strictness::Crontab =>
                {
                    return error(
                        "a crontab does not accept a step after a single value, as in '5/10'; \
                         use a range, as in '5-59/10'"
                            .to_string(),
                    );
                }
                RootSpecifier::MonthDay(day) if strictness == Strictness::Crontab => {
                    return error(format!(
                        "a crontab does not accept '{}': cronie has no days that depend on \
                         the month",
                        day.text()
                    ));
                }
                RootSpecifier::MonthDay(day) if field.specifiers.len() > 1 => {
                    return error(format!(
                        "Quartz accepts '{}' only on its own in a field",
                        day.text()
                    ));
                }
                _ if root_specifier.has_any() && strictness == Strictness::Crontab => {
                    return error("a crontab does not accept '?'; use '*'".to_string());
                }
                RootSpecifier::Specifier(Specifier::NamedRange(start, end))
                | RootSpecifier::Period(Specifier::NamedRange(start, end), _)
                    if root_specifier.mixes_numbers_and_names()
                        && strictness == Strictness::Quartz =>
                {
                    return error(format!(
                        "Quartz does not accept a range that joins a number and a name, as in \
                         '{start}-{end}'; use names or numbers at both ends"
                    ));
                }
                _ => {}
            }
        }
    }

    if strictness == Strictness::Quartz {
        let is_lone_any = |field: &Field| {
            matches!(
                field.specifiers.as_slice(),
                [RootSpecifier::Specifier(Specifier::Any)]
            )
        };
        let any_with_others = fields.iter().any(|field| {
            !is_lone_any(field) && field.specifiers.iter().any(RootSpecifier::has_any)
        });
        if any_with_others {
            return error("Quartz accepts '?' only on its own in a field".to_string());
        }
        // The day-of-month field comes third after any seconds field, and the
        // day-of-week field fifth.
        let first = usize::from(layout.seconds);
        let day_of_month = is_lone_any(&fields[first + 2]);
        let day_of_week = is_lone_any(&fields[first + 4]);
        if day_of_month == day_of_week {
            return error(
                "Quartz requires '?' in exactly one of the day-of-month and day-of-week \
                 fields, as in '0 0 12 * * ?' or '0 0 12 ? * MON-FRI'"
                    .to_string(),
            );
        }
    }
    Ok(())
}
