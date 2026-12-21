//! DALI timestamps.

use chrono::{DateTime, SecondsFormat, TimeZone, Utc};

/// Conversion of a timestamp to its IVOA string representation.
pub trait DateTimeToIvoa {
    /// Formats as a DALI timestamp.
    fn to_ivoa(&self) -> String;
}

impl<Tz: TimeZone> DateTimeToIvoa for DateTime<Tz> {
    /// DALI timestamp converted to UTC, with microseconds, e.g. "2026-11-16T10:00:00.123456Z".
    ///
    /// Microseconds are consistent with pyvo's `IVOA_DATETIME_FORMAT`, "%Y-%m-%dT%H:%M:%S.%fZ".
    fn to_ivoa(&self) -> String {
        self.with_timezone(&Utc)
            .to_rfc3339_opts(SecondsFormat::Micros, true)
    }
}

#[cfg(test)]
#[path = "datetime_tests.rs"]
mod tests;
