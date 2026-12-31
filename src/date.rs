//! Date/time helpers (wraps the `time` crate, replacing the unmaintained
//! `chrono` — issue #31 / RUSTSEC-2026-0543).
//!
//! All dates here are calendar dates `YYYY-MM-DD` in **local time**, matching
//! the upstream Go behaviour.
//!
//! [`scale`] adds the semantic zoom (PoC): scale-aware [`scale::Stamp`] values
//! carrying their declared precision (year, ISO week, day, hour … nanosecond,
//! deep time in years BP).

pub mod scale;

pub use time::{Date, Duration, Month, OffsetDateTime, UtcOffset, Weekday};

use time::format_description::FormatItem;
use time::macros::format_description;

/// `YYYY-MM-DD` format.
pub const DATE_FMT: &[FormatItem<'_>] = format_description!("[year]-[month]-[day]");
/// `YYYY-MM-DD HH:MM:SS` format.
pub const TS_FMT: &[FormatItem<'_>] =
    format_description!("[year]-[month]-[day] [hour]:[minute]:[second]");

/// Errors returned by the fallible date/time helpers.
///
/// `#[non_exhaustive]`: new variants may be added in minor releases. The
/// helpers are **fail-closed**: an invalid input is reported instead of
/// silently falling back to the current time or to an empty string.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum DateError {
    /// A Unix timestamp outside the range representable by
    /// `OffsetDateTime`.
    #[error("invalid Unix timestamp {timestamp}: {source}")]
    InvalidTimestamp {
        /// The rejected timestamp (seconds since the Unix epoch).
        timestamp: i64,
        /// Underlying `time` crate error.
        source: time::error::ComponentRange,
    },
    /// Formatting a date-time failed.
    #[error("date-time formatting failed: {source}")]
    Format {
        /// Underlying `time` crate error.
        source: time::error::Format,
    },
    /// The OS could not provide the local UTC offset.
    #[error("local UTC offset unavailable: {source}")]
    LocalOffsetUnavailable {
        /// Underlying `time` crate error.
        source: time::error::IndeterminateOffset,
    },
    /// The timestamp is valid in UTC, but applying the local UTC offset makes
    /// the local date-time overflow the range representable by
    /// `OffsetDateTime` (e.g. 9999-12-31 23:59:59 UTC with a positive offset
    /// → local year 10000).
    #[error(
        "local date-time out of range for timestamp {timestamp} once the local UTC offset is applied"
    )]
    LocalDateTimeOutOfRange {
        /// The rejected timestamp (seconds since the Unix epoch).
        timestamp: i64,
    },
    /// Day-bounds computation overflowed the representable range (extreme
    /// `date` and/or extreme `offset_hours`).
    #[error("day bounds out of range for date {date} with offset_hours {offset_hours}")]
    DayBoundsOutOfRange {
        /// The rejected calendar date.
        date: Date,
        /// The rejected day-start offset (hours).
        offset_hours: i64,
    },
}

/// Parse a strict `YYYY-MM-DD` calendar date.
pub fn parse_date(s: &str) -> Option<Date> {
    Date::parse(s, &DATE_FMT).ok()
}

/// Format a calendar date as `YYYY-MM-DD`.
///
/// Fail-closed (P1 MR 2, plan note 111): returns [`DateError::Format`]
/// instead of silently returning an empty string.
pub fn format_date(d: &Date) -> Result<String, DateError> {
    d.format(&DATE_FMT)
        .map_err(|source| DateError::Format { source })
}

/// Local UTC offset.
///
/// Fail-closed (P1 MR 2, plan note 111): returns
/// [`DateError::LocalOffsetUnavailable`] when the OS cannot provide the
/// offset, instead of silently falling back to UTC.
pub fn local_offset() -> Result<UtcOffset, DateError> {
    UtcOffset::current_local_offset().map_err(|source| DateError::LocalOffsetUnavailable { source })
}

/// Today's date as `YYYY-MM-DD` in local time.
///
/// Fail-closed (P1 MR 2, plan note 111): propagates
/// [`DateError::LocalOffsetUnavailable`] instead of silently falling back
/// to UTC.
pub fn today() -> Result<String, DateError> {
    let now = OffsetDateTime::now_local()
        .map_err(|source| DateError::LocalOffsetUnavailable { source })?;
    format_date(&now.date())
}

/// Current Unix timestamp (seconds).
pub fn now_timestamp() -> i64 {
    OffsetDateTime::now_utc().unix_timestamp()
}

/// Convert a Unix timestamp to a local date-time.
///
/// Fail-closed: an out-of-range timestamp returns
/// [`DateError::InvalidTimestamp`], and a timestamp whose **local** date-time
/// overflows once the offset is applied returns
/// [`DateError::LocalDateTimeOutOfRange`] — instead of panicking
/// (`to_offset` panics on overflow) or silently falling back to the current
/// time.
pub fn ts_to_local(ts: i64) -> Result<OffsetDateTime, DateError> {
    let utc =
        OffsetDateTime::from_unix_timestamp(ts).map_err(|source| DateError::InvalidTimestamp {
            timestamp: ts,
            source,
        })?;
    let offset = local_offset()?;
    // Fail-closed (MR date-panics, backlog note 119 F1): `checked_to_offset`
    // instead of `to_offset`, which panics when the local date-time overflows.
    utc.checked_to_offset(offset)
        .ok_or(DateError::LocalDateTimeOutOfRange { timestamp: ts })
}

/// Format a Unix timestamp as local `YYYY-MM-DD HH:MM:SS`.
///
/// Fail-closed: propagates [`DateError::InvalidTimestamp`] for out-of-range
/// timestamps and returns [`DateError::Format`] if formatting fails, instead
/// of silently returning an empty string.
pub fn format_ts_local(ts: i64) -> Result<String, DateError> {
    let local = ts_to_local(ts)?;
    local
        .format(&TS_FMT)
        .map_err(|source| DateError::Format { source })
}

/// Start/end Unix timestamps of the local day containing `date`, where the
/// "day" starts at `offset_hours` A.M. (upstream convention: 4 A.M.).
///
/// The returned interval is **`[start, end)`**: `start` inclusive, `end`
/// exclusive (the day spans `start .. start + 24h`; callers test
/// `ts >= start && ts < end`, e.g. `Node::is_completed_on_date`).
///
/// Fail-closed (P1 MR 2, plan note 111): propagates
/// [`DateError::LocalOffsetUnavailable`] instead of silently falling back
/// to UTC. Fail-closed (MR date-panics, backlog note 119 F2): extreme
/// `date`/`offset_hours` return [`DateError::DayBoundsOutOfRange`] instead of
/// panicking (overflowing `Duration` construction or date-time addition).
pub fn day_bounds(date: &Date, offset_hours: i64) -> Result<(i64, i64), DateError> {
    let midnight = date
        .with_time(time::Time::MIDNIGHT)
        .assume_offset(local_offset()?);
    // Fail-closed: checked arithmetic everywhere — `Duration::hours` panics on
    // multiplication overflow and `+` panics on date-time overflow.
    let start_secs = offset_hours
        .checked_mul(3_600)
        .ok_or(DateError::DayBoundsOutOfRange {
            date: *date,
            offset_hours,
        })?;
    let start = midnight.checked_add(Duration::seconds(start_secs)).ok_or(
        DateError::DayBoundsOutOfRange {
            date: *date,
            offset_hours,
        },
    )?;
    let end = start
        .checked_add(Duration::hours(24))
        .ok_or(DateError::DayBoundsOutOfRange {
            date: *date,
            offset_hours,
        })?;
    Ok((start.unix_timestamp(), end.unix_timestamp()))
}

/// Build a calendar date from year/month/day, if valid.
pub fn ymd(y: i32, m: u8, d: u8) -> Option<Date> {
    Date::from_calendar_date(y, Month::try_from(m).ok()?, d).ok()
}

/// Build a calendar date from (year, month, day) as i32/u32, if valid.
pub fn ymd_i32(y: i32, m: u32, d: u32) -> Option<Date> {
    ymd(y, u8::try_from(m).ok()?, u8::try_from(d).ok()?)
}

/// A possibly fuzzy calendar-date range, genealogy-style: exact, approximate
/// (`ABT`), or bounded (`BEF`/`AFT`/`BET..AND`/`FROM..TO`).
///
/// This is a plain helper (no constraint): domains with rich dates (GEDCOM /
/// Gramps exports) parse them with [`parse_date_flexible`] and store the
/// result in their own payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DateRange {
    /// Inclusive lower bound (`None` = unbounded, e.g. `AFT`/`FROM`).
    pub start: Option<Date>,
    /// Inclusive upper bound (`None` = unbounded, e.g. `BEF`/`TO`).
    pub end: Option<Date>,
    /// `true` for approximate dates (`ABT`/`CAL`).
    pub approx: bool,
}

impl DateRange {
    /// An exact single date.
    pub fn exact(d: Date) -> Self {
        Self {
            start: Some(d),
            end: Some(d),
            approx: false,
        }
    }

    /// `true` if `d` falls inside the range (bounds inclusive, `None` = open).
    pub fn contains(&self, d: Date) -> bool {
        self.start.is_none_or(|s| d >= s) && self.end.is_none_or(|e| d <= e)
    }

    /// `true` if the two ranges share at least one day.
    pub fn overlaps(&self, other: &DateRange) -> bool {
        let lo = match (self.start, other.start) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (a, b) => a.or(b),
        };
        let hi = match (self.end, other.end) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        lo.is_none_or(|l| hi.is_none_or(|h| l <= h))
    }
}

/// Format a date for `Display` impls. [`format_date`] is fail-closed
/// (P1 MR 2) but cannot fail here: a valid `Date` formatted with the
/// constant `DATE_FMT` always succeeds. On the unreachable error path,
/// render a visible marker instead of silently defaulting.
fn format_date_display(d: &Date) -> String {
    match format_date(d) {
        Ok(s) => s,
        Err(e) => format!("<date error: {e}>"),
    }
}

impl std::fmt::Display for DateRange {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let approx = if self.approx { "~" } else { "" };
        match (self.start, self.end) {
            (Some(s), Some(e)) if s == e => write!(f, "{approx}{}", format_date_display(&s)),
            (Some(s), Some(e)) => write!(
                f,
                "{approx}{}..{}",
                format_date_display(&s),
                format_date_display(&e)
            ),
            (Some(s), None) => write!(f, "{approx}{}..", format_date_display(&s)),
            (None, Some(e)) => write!(f, "..{approx}{}", format_date_display(&e)),
            (None, None) => write!(f, "{approx}?"),
        }
    }
}

/// Parse one date part: full `YYYY-MM-DD` or a bare year `YYYY` (expanded to
/// Jan 1st, or Dec 31st when `is_end` for range bounds).
fn parse_date_part(s: &str, is_end: bool) -> Option<Date> {
    let s = s.trim();
    if let Some(d) = parse_date(s) {
        return Some(d);
    }
    if s.len() == 4 && s.chars().all(|c| c.is_ascii_digit()) {
        let y: i32 = s.parse().ok()?;
        return if is_end { ymd(y, 12, 31) } else { ymd(y, 1, 1) };
    }
    None
}

/// Parse a flexible date string as found in GEDCOM / Gramps exports:
/// `1900`, `1900-05-01`, `ABT 1900`, `BEF 1900`, `AFT 1900`,
/// `BET 1900 AND 1910`, `FROM 1900 TO 1910`. Returns `None` if nothing parses.
pub fn parse_date_flexible(s: &str) -> Option<DateRange> {
    let t = s.trim();
    let upper = t.to_ascii_uppercase();
    let rest = |kw: &str| -> Option<String> { Some(upper.strip_prefix(kw)?.trim().to_string()) };
    if let Some(r) = rest("ABT ").or_else(|| rest("CAL ")) {
        return parse_date_part(&r, false).map(|d| DateRange {
            start: Some(d),
            end: Some(d),
            approx: true,
        });
    }
    if let Some(r) = rest("BEF ") {
        return parse_date_part(&r, true).map(|d| DateRange {
            start: None,
            end: Some(d),
            approx: false,
        });
    }
    if let Some(r) = rest("AFT ") {
        return parse_date_part(&r, false).map(|d| DateRange {
            start: Some(d),
            end: None,
            approx: false,
        });
    }
    if let Some(r) = rest("BET ") {
        let (a, b) = r.split_once(" AND ")?;
        let s = parse_date_part(a, false)?;
        let e = parse_date_part(b, true)?;
        return Some(DateRange {
            start: Some(s),
            end: Some(e),
            approx: false,
        });
    }
    if let Some(r) = rest("FROM ") {
        let (a, b) = r.split_once(" TO ")?;
        let s = parse_date_part(a, false)?;
        let e = parse_date_part(b, true)?;
        return Some(DateRange {
            start: Some(s),
            end: Some(e),
            approx: false,
        });
    }
    parse_date_part(t, false).map(DateRange::exact)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod fallible_tests {
    use super::*;

    /// The new P1 MR 2 variant: Display contract + `source()` chain.
    /// `IndeterminateOffset` is a unit struct, constructible here.
    #[test]
    fn local_offset_unavailable_display_contract() {
        let e = DateError::LocalOffsetUnavailable {
            source: time::error::IndeterminateOffset,
        };
        let msg = format!("{e}");
        assert!(
            msg.contains("local UTC offset"),
            "unexpected display: {msg}"
        );
        assert!(
            std::error::Error::source(&e).is_some(),
            "source() must expose the underlying time error"
        );
    }

    #[test]
    fn format_date_ok_path_unit() {
        let d = ymd(2020, 11, 10).unwrap();
        assert_eq!(format_date(&d).unwrap(), "2020-11-10");
    }

    /// New MR date-panics variants: Display contract (no `source()` chain —
    /// `checked_to_offset`/`checked_add` return `Option`, not an error).
    #[test]
    fn local_datetime_out_of_range_display_contract() {
        let e = DateError::LocalDateTimeOutOfRange {
            timestamp: 253_402_300_799,
        };
        let msg = format!("{e}");
        assert!(
            msg.contains("local date-time out of range"),
            "unexpected display: {msg}"
        );
        assert!(msg.contains("253402300799"));
    }

    #[test]
    fn day_bounds_out_of_range_display_contract() {
        let d = ymd(9999, 12, 31).unwrap();
        let e = DateError::DayBoundsOutOfRange {
            date: d,
            offset_hours: i64::MAX,
        };
        let msg = format!("{e}");
        assert!(
            msg.contains("day bounds out of range"),
            "unexpected display: {msg}"
        );
        assert!(msg.contains("9999-12-31"));
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod range_tests {
    use super::*;

    #[test]
    fn parses_gedcom_style_dates() {
        let d = parse_date_flexible("1900-05-01").unwrap();
        assert_eq!(d, DateRange::exact(ymd(1900, 5, 1).unwrap()));
        assert!(!d.approx);

        let y = parse_date_flexible("1900").unwrap();
        assert_eq!(y, DateRange::exact(ymd(1900, 1, 1).unwrap()));

        let abt = parse_date_flexible("ABT 1900").unwrap();
        assert!(abt.approx);
        assert_eq!(abt.start, Some(ymd(1900, 1, 1).unwrap()));

        let bef = parse_date_flexible("BEF 1900").unwrap();
        assert_eq!(bef.end, Some(ymd(1900, 12, 31).unwrap()));
        assert!(bef.start.is_none());

        let aft = parse_date_flexible("AFT 1900").unwrap();
        assert_eq!(aft.start, Some(ymd(1900, 1, 1).unwrap()));
        assert!(aft.end.is_none());

        let bet = parse_date_flexible("BET 1900 AND 1910").unwrap();
        assert_eq!(bet.start, Some(ymd(1900, 1, 1).unwrap()));
        assert_eq!(bet.end, Some(ymd(1910, 12, 31).unwrap()));

        let from = parse_date_flexible("FROM 1900 TO 1910").unwrap();
        assert_eq!(from, bet);

        assert!(parse_date_flexible("not a date").is_none());
    }

    #[test]
    fn contains_and_overlaps() {
        let bet = parse_date_flexible("BET 1900 AND 1910").unwrap();
        assert!(bet.contains(ymd(1905, 6, 15).unwrap()));
        assert!(!bet.contains(ymd(1911, 1, 1).unwrap()));
        let abt = parse_date_flexible("ABT 1905").unwrap();
        assert!(bet.overlaps(&abt));
        let later = parse_date_flexible("1920").unwrap();
        assert!(!bet.overlaps(&later));
        assert_eq!(format!("{}", bet), "1900-01-01..1910-12-31");
        assert_eq!(format!("{}", abt), "~1905-01-01");
    }
}
