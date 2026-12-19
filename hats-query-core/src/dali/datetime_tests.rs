//! Unit tests of [`crate::dali::datetime`].

use super::*;
use chrono::{FixedOffset, Timelike as _};

#[test]
fn utc() {
    let date_time = Utc
        .with_ymd_and_hms(2026, 11, 16, 10, 0, 0)
        .unwrap()
        .with_nanosecond(123_456_789)
        .unwrap();
    assert_eq!(date_time.to_ivoa(), "2026-11-16T10:00:00.123456Z");
}

#[test]
fn other_timezone() {
    let date_time = FixedOffset::east_opt(2 * 3600)
        .unwrap()
        .with_ymd_and_hms(2026, 11, 16, 12, 0, 0)
        .unwrap();
    assert_eq!(date_time.to_ivoa(), "2026-11-16T10:00:00.000000Z");
}
