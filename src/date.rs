//! Date/time helpers (wraps the `time` crate, replacing the unmaintained
//! `chrono` — issue #31 / RUSTSEC-2026-0543).
//!
//! All dates here are calendar dates `YYYY-MM-DD` in **local time**, matching
//! the upstream Go behaviour.

pub use time::{Date, Duration, Month, OffsetDateTime, UtcOffset, Weekday};

use time::format_description::FormatItem;
use time::macros::format_description;

/// `YYYY-MM-DD` format.
pub const DATE_FMT: &[FormatItem<'_>] = format_description!("[year]-[month]-[day]");
/// `YYYY-MM-DD HH:MM:SS` format.
pub const TS_FMT: &[FormatItem<'_>] =
    format_description!("[year]-[month]-[day] [hour]:[minute]:[second]");

/// Parse a strict `YYYY-MM-DD` calendar date.
pub fn parse_date(s: &str) -> Option<Date> {
    Date::parse(s, &DATE_FMT).ok()
}

/// Format a calendar date as `YYYY-MM-DD`.
pub fn format_date(d: &Date) -> String {
    d.format(&DATE_FMT).unwrap_or_default()
}

/// Local UTC offset (falls back to UTC when the OS cannot provide it).
pub fn local_offset() -> UtcOffset {
    UtcOffset::current_local_offset().unwrap_or(UtcOffset::UTC)
}

/// Today's date as `YYYY-MM-DD` in local time.
pub fn today() -> String {
    format_date(
        &OffsetDateTime::now_local()
            .unwrap_or_else(|_| OffsetDateTime::now_utc())
            .date(),
    )
}

/// Current Unix timestamp (seconds).
pub fn now_timestamp() -> i64 {
    OffsetDateTime::now_utc().unix_timestamp()
}

/// Convert a Unix timestamp to a local date-time.
pub fn ts_to_local(ts: i64) -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp(ts)
        .unwrap_or_else(|_| OffsetDateTime::now_utc())
        .to_offset(local_offset())
}

/// Format a Unix timestamp as local `YYYY-MM-DD HH:MM:SS`.
pub fn format_ts_local(ts: i64) -> String {
    ts_to_local(ts).format(&TS_FMT).unwrap_or_default()
}

/// Start/end Unix timestamps of the local day containing `date`, where the
/// "day" starts at `offset_hours` A.M. (upstream convention: 4 A.M.).
pub fn day_bounds(date: &Date, offset_hours: i64) -> (i64, i64) {
    let midnight = date
        .with_time(time::Time::MIDNIGHT)
        .assume_offset(local_offset());
    let start = midnight + Duration::hours(offset_hours);
    let end = start + Duration::hours(24);
    (start.unix_timestamp(), end.unix_timestamp())
}

/// Build a calendar date from year/month/day, if valid.
pub fn ymd(y: i32, m: u8, d: u8) -> Option<Date> {
    Date::from_calendar_date(y, Month::try_from(m).ok()?, d).ok()
}

/// Build a calendar date from (year, month, day) as i32/u32, if valid.
pub fn ymd_i32(y: i32, m: u32, d: u32) -> Option<Date> {
    ymd(y, u8::try_from(m).ok()?, u8::try_from(d).ok()?)
}
