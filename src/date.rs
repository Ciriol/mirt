//! Date/time helpers (wraps the `time` crate, replacing the unmaintained
//! `chrono` — issue #31 / RUSTSEC-2026-0543).
//!
//! All dates here are calendar dates `YYYY-MM-DD`, matching the upstream Go
//! behaviour. **Local-time anchoring is opt-in** (PoC, branch
//! `agent/poc-local-tz-feature`): without the `local-tz` feature, the
//! local-time helpers fall back to **UTC** and the pure-local helpers
//! (`local_offset`, `ts_to_local`, `format_ts_local`) are `#[deprecated]`
//! stubs — enabling `local-tz` restores the OS local offset at the cost of
//! `libc` + `num_threads` in the dependency tree (and re-blocks no_std).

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

/// Offset actually used for local-time anchoring: the OS local offset with
/// the `local-tz` feature, `UtcOffset::UTC` without it. Private so internal
/// callers never trigger the deprecation lint on the public stubs.
#[cfg(feature = "local-tz")]
fn local_offset_or_utc() -> UtcOffset {
    UtcOffset::current_local_offset().unwrap_or(UtcOffset::UTC)
}

/// Without `local-tz`: UTC fallback (see module docs).
#[cfg(not(feature = "local-tz"))]
fn local_offset_or_utc() -> UtcOffset {
    UtcOffset::UTC
}

/// Local UTC offset (falls back to UTC when the OS cannot provide it).
///
/// **Deprecated without the `local-tz` feature**: returns `UtcOffset::UTC`.
/// Enable `local-tz` to get the OS local offset (adds `libc` +
/// `num_threads` to the dependency tree).
#[cfg_attr(
    not(feature = "local-tz"),
    deprecated(
        since = "0.17.0",
        note = "local-time helpers are opt-in: enable the `local-tz` feature to get the OS local offset (adds libc/num_threads); without it this returns UTC"
    )
)]
pub fn local_offset() -> UtcOffset {
    local_offset_or_utc()
}

/// Today's date as `YYYY-MM-DD` in local time (UTC without the `local-tz`
/// feature — documented fallback, not deprecated: the function keeps a
/// sane meaning in both configurations).
pub fn today() -> String {
    #[cfg(feature = "local-tz")]
    let now = OffsetDateTime::now_local().unwrap_or_else(|_| OffsetDateTime::now_utc());
    #[cfg(not(feature = "local-tz"))]
    let now = OffsetDateTime::now_utc();
    format_date(&now.date())
}

/// Current Unix timestamp (seconds).
pub fn now_timestamp() -> i64 {
    OffsetDateTime::now_utc().unix_timestamp()
}

/// Timestamp anchored at the local offset (UTC without `local-tz`).
fn ts_to_offset(ts: i64) -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp(ts)
        .unwrap_or_else(|_| OffsetDateTime::now_utc())
        .to_offset(local_offset_or_utc())
}

/// Convert a Unix timestamp to a local date-time.
///
/// **Deprecated without the `local-tz` feature**: converts to UTC instead.
/// Enable `local-tz` to restore the OS local offset.
#[cfg_attr(
    not(feature = "local-tz"),
    deprecated(
        since = "0.17.0",
        note = "local-time helpers are opt-in: enable the `local-tz` feature; without it this converts to UTC"
    )
)]
pub fn ts_to_local(ts: i64) -> OffsetDateTime {
    ts_to_offset(ts)
}

/// Format a Unix timestamp as local `YYYY-MM-DD HH:MM:SS`.
///
/// **Deprecated without the `local-tz` feature**: formats in UTC instead.
/// Enable `local-tz` to restore the OS local offset.
#[cfg_attr(
    not(feature = "local-tz"),
    deprecated(
        since = "0.17.0",
        note = "local-time helpers are opt-in: enable the `local-tz` feature; without it this formats in UTC"
    )
)]
pub fn format_ts_local(ts: i64) -> String {
    ts_to_offset(ts).format(&TS_FMT).unwrap_or_default()
}

/// Start/end Unix timestamps of the day containing `date`, where the "day"
/// starts at `offset_hours` A.M. (upstream convention: 4 A.M.). Anchored at
/// the OS local offset with the `local-tz` feature, at **UTC** without it
/// (documented fallback — affects `Node::is_completed_on_date` for users
/// outside UTC who do not enable `local-tz`).
pub fn day_bounds(date: &Date, offset_hours: i64) -> (i64, i64) {
    let midnight = date
        .with_time(time::Time::MIDNIGHT)
        .assume_offset(local_offset_or_utc());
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

impl std::fmt::Display for DateRange {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let approx = if self.approx { "~" } else { "" };
        match (self.start, self.end) {
            (Some(s), Some(e)) if s == e => write!(f, "{approx}{}", format_date(&s)),
            (Some(s), Some(e)) => write!(f, "{approx}{}..{}", format_date(&s), format_date(&e)),
            (Some(s), None) => write!(f, "{approx}{}..", format_date(&s)),
            (None, Some(e)) => write!(f, "..{approx}{}", format_date(&e)),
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
#[allow(clippy::unwrap_used)]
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

    #[cfg(not(feature = "local-tz"))]
    #[test]
    #[allow(deprecated)]
    fn local_helpers_fall_back_to_utc_without_feature() {
        assert_eq!(local_offset(), UtcOffset::UTC);
        let ts = 0; // 1970-01-01T00:00:00Z
        assert_eq!(ts_to_local(ts).offset(), UtcOffset::UTC);
        assert_eq!(format_ts_local(ts), "1970-01-01 00:00:00");
        // day_bounds anchors at UTC midnight without the feature
        let (start, end) = day_bounds(&ymd(1970, 1, 1).unwrap(), 0);
        assert_eq!((start, end), (0, 86_400));
    }

    #[cfg(feature = "local-tz")]
    #[test]
    fn local_helpers_use_os_offset_with_feature() {
        let off = local_offset();
        assert_eq!(ts_to_local(0).offset(), off);
        let (start, end) = day_bounds(&ymd(1970, 1, 1).unwrap(), 0);
        assert_eq!(end - start, 86_400);
        let _ = start; // value depends on the host timezone
    }
}
