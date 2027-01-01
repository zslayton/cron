//! Serializing and deserializing schedules with a chosen [`Dialect`].
//!
//! A [`Schedule`] serializes as its source expression, and its
//! [`Deserialize`](::serde::Deserialize) implementation reads that
//! expression with [`Dialect::default`]. An expression written for another
//! dialect must be read back with the same dialect, or it is rejected or
//! read with a different meaning.
//!
//! For a field of a type that derives `Deserialize`, the modules here name a
//! dialect with `#[serde(with = ...)]`:
//!
//! ```
//! use cron::Schedule;
//! use serde::{Deserialize, Serialize};
//!
//! #[derive(Serialize, Deserialize)]
//! struct Job {
//!     #[serde(with = "cron::serde::quartz")]
//!     schedule: Schedule,
//! }
//!
//! let job: Job = serde_json::from_str(r#"{"schedule": "0 30 9 ? * 2-6"}"#).unwrap();
//! assert_eq!(job.schedule.source(), "0 30 9 ? * 2-6");
//! ```
//!
//! For any other dialect, [`Dialect`] implements
//! [`DeserializeSeed`], and a function for
//! `#[serde(deserialize_with = ...)]` takes a few lines:
//!
//! ```
//! use cron::{Dialect, Presence, Schedule};
//! use serde::de::{DeserializeSeed, Deserializer};
//! use serde::Deserialize;
//!
//! fn crontab_with_seconds<'de, D: Deserializer<'de>>(
//!     deserializer: D,
//! ) -> Result<Schedule, D::Error> {
//!     Dialect::builder()
//!         .seconds(Presence::Required)
//!         .build()
//!         .deserialize(deserializer)
//! }
//!
//! #[derive(Deserialize)]
//! struct Job {
//!     #[serde(deserialize_with = "crontab_with_seconds")]
//!     schedule: Schedule,
//! }
//!
//! let job: Job = serde_json::from_str(r#"{"schedule": "15 30 9 * * 1-5"}"#).unwrap();
//! assert_eq!(job.schedule.source(), "15 30 9 * * 1-5");
//! ```

use ::serde::de::{self, DeserializeSeed, Deserializer, Visitor};
use std::fmt;

use crate::{Dialect, Schedule};

/// Reads a schedule's expression with [`Dialect::quartz`], for
/// `#[serde(with = "cron::serde::quartz")]`. Serializing writes the source
/// expression, as the [`Schedule`]'s own implementation does.
pub mod quartz {
    use ::serde::{Deserializer, Serializer};

    use crate::{Dialect, Schedule};

    /// Writes the schedule's source expression.
    pub fn serialize<S: Serializer>(schedule: &Schedule, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(schedule.source())
    }

    /// Reads an expression with [`Dialect::quartz`].
    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Schedule, D::Error> {
        ::serde::de::DeserializeSeed::deserialize(&Dialect::quartz(), deserializer)
    }
}

/// Reads an expression with this dialect.
impl<'de> DeserializeSeed<'de> for &Dialect {
    type Value = Schedule;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Schedule, D::Error> {
        // Either form works: the schedule copies its source into shared
        // storage in both cases.
        deserializer.deserialize_string(ExpressionVisitor { dialect: self })
    }
}

/// Reads an expression with this dialect.
impl<'de> DeserializeSeed<'de> for Dialect {
    type Value = Schedule;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Schedule, D::Error> {
        (&self).deserialize(deserializer)
    }
}

impl<'de> ::serde::Deserialize<'de> for Schedule {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Dialect::default().deserialize(deserializer)
    }
}

impl ::serde::Serialize for Schedule {
    fn serialize<S: ::serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.source())
    }
}

struct ExpressionVisitor<'a> {
    dialect: &'a Dialect,
}

impl Visitor<'_> for ExpressionVisitor<'_> {
    type Value = Schedule;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a valid cron expression")
    }

    fn visit_str<E: de::Error>(self, expression: &str) -> Result<Schedule, E> {
        self.dialect.parse(expression).map_err(de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::serde::{Deserialize, Serialize};
    use std::str::FromStr;

    #[derive(Debug, Serialize, Deserialize)]
    struct DefaultJob {
        schedule: Schedule,
    }

    #[derive(Debug, Serialize, Deserialize)]
    struct QuartzJob {
        #[serde(with = "crate::serde::quartz")]
        schedule: Schedule,
    }

    #[test]
    fn schedules_serialize_as_their_expression() {
        let schedule = Schedule::from_str("*/5 * * * *").unwrap();
        serde_test::assert_tokens(&schedule, &[serde_test::Token::String("*/5 * * * *")]);
    }

    #[test]
    fn errors_point_at_the_first_character_that_is_not_valid_syntax() {
        // The caret is under the `!`.
        let expression = "definitively an invalid value for a cron schedule!";
        let caret = " ".repeat(expression.len() - 1) + "^";
        serde_test::assert_de_tokens_error::<Schedule>(
            &[serde_test::Token::String(expression)],
            &format!("{expression}\n{caret}\n"),
        );
    }

    #[test]
    fn schedules_round_trip_through_a_binary_format() {
        for expression in ["@hourly", "0 0 1-31/10 * ?"] {
            let schedule = Schedule::from_str(expression).unwrap();
            let bytes = postcard::to_stdvec(&schedule).unwrap();
            let read_back: Schedule = postcard::from_bytes(&bytes).unwrap();
            assert!(read_back.timeunitspec_eq(&schedule), "{expression}");
            assert_eq!(read_back.source(), expression);
        }
    }

    #[test]
    fn quartz_module_round_trips_quartz_expressions() {
        let json = r#"{"schedule":"0 30 9 ? * 2-6"}"#;
        let job: QuartzJob = serde_json::from_str(json).unwrap();
        let expected = Dialect::quartz().parse("0 30 9 ? * 2-6").unwrap();
        assert!(job.schedule.timeunitspec_eq(&expected));
        assert_eq!(serde_json::to_string(&job).unwrap(), json);
    }

    #[test]
    fn default_rejects_quartz_expressions() {
        let json = r#"{"schedule":"0 30 9 ? * 2-6"}"#;
        let error = serde_json::from_str::<DefaultJob>(json).unwrap_err();
        assert!(error.to_string().contains("`Dialect::quartz()`"), "{error}");
    }

    #[test]
    fn dialects_deserialize_by_value_and_by_reference() {
        let with_seconds = Dialect::builder()
            .seconds(crate::Presence::Required)
            .build();
        let expected = with_seconds.parse("15 30 9 * * 1-5").unwrap();

        let mut json = serde_json::Deserializer::from_str(r#""15 30 9 * * 1-5""#);
        let by_reference = (&with_seconds).deserialize(&mut json).unwrap();
        assert!(by_reference.timeunitspec_eq(&expected));

        let mut json = serde_json::Deserializer::from_str(r#""15 30 9 * * 1-5""#);
        let by_value = with_seconds.deserialize(&mut json).unwrap();
        assert!(by_value.timeunitspec_eq(&expected));
    }
}
