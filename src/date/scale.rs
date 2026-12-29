//! Semantic zoom on dates: scale-aware stamps (PoC).
//!
//! A plain `Date` collapses precision: « 2026 » and
//! « 2026-01-01 » are the same value. [`Stamp`] keeps the **declared
//! precision** as metadata, so the same helper serves time series
//! (nanoseconds), to-dos (hours), git (seconds), genealogy (years), insect
//! genetics (ISO weeks) and phylogeny (millions of years).
//!
//! Invariants (fail-closed, like the rest of `date`):
//!
//! - parsing never guesses: ambiguous or unknown formats return `None`;
//! - [`Stamp::project`] only **expands** to a coarser scale (as a range) —
//!   it never invents finer precision;
//! - cross-variant comparisons (calendar vs deep time) are incomparable.
//!
//! Deep time uses years **before 1950** (BP, the archaeology/geology
//! convention) and lives outside `time::Date`, whose year range is
//! ±9999 (±999 999 with `large-dates`) — far too small for phylogeny.

use std::cmp::Ordering;
use std::fmt;

use time::{Date, Duration, OffsetDateTime, Time, Weekday};

use super::{DateRange, parse_date, parse_date_flexible, ymd};

/// Precision scale of a [`Stamp`], ordered from finest (`Nano`) to coarsest
/// (`MegaYear`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Scale {
    /// Nanosecond precision (instant).
    Nano,
    /// Microsecond precision (instant).
    Micro,
    /// Millisecond precision (instant).
    Milli,
    /// Second precision (instant).
    Second,
    /// Minute precision (instant).
    Minute,
    /// Hour precision (instant).
    Hour,
    /// Calendar day precision.
    Day,
    /// ISO 8601 week precision (`YYYY-Www`).
    Week,
    /// Calendar year precision — or years BP inside [`Stamp::Deep`].
    Year,
    /// Thousands of years before 1950 (deep time only, `ka`).
    KiloYear,
    /// Millions of years before 1950 (deep time only, `Ma`).
    MegaYear,
}

impl Scale {
    /// `true` for instant scales (sub-day, carried by `OffsetDateTime`).
    fn is_instant(self) -> bool {
        matches!(
            self,
            Scale::Nano | Scale::Micro | Scale::Milli | Scale::Second | Scale::Minute | Scale::Hour
        )
    }

    /// Length of one unit, for instant scales.
    fn unit_duration(self) -> Option<Duration> {
        match self {
            Scale::Nano => Some(Duration::nanoseconds(1)),
            Scale::Micro => Some(Duration::microseconds(1)),
            Scale::Milli => Some(Duration::milliseconds(1)),
            Scale::Second => Some(Duration::seconds(1)),
            Scale::Minute => Some(Duration::minutes(1)),
            Scale::Hour => Some(Duration::hours(1)),
            _ => None,
        }
    }

    /// Years per unit, for deep-time scales (`Year` = years BP).
    fn years_per_unit(self) -> Option<i64> {
        match self {
            Scale::Year => Some(1),
            Scale::KiloYear => Some(1_000),
            Scale::MegaYear => Some(1_000_000),
            _ => None,
        }
    }
}

/// A date/time value carrying its declared precision.
///
/// - [`Stamp::Day`] : calendar day-based (day, ISO week, year), bounds
///   inclusive, `None` bound = open (GEDCOM `BEF`/`AFT`).
/// - [`Stamp::Instant`] : sub-day instant in UTC, `end` = last nanosecond of
///   the declared unit (`start + unit - 1ns`).
/// - [`Stamp::Deep`] : deep time, `value` in the scale's unit, years before
///   1950 (`65 Ma` = 65 million years BP).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stamp {
    /// Calendar day-based stamp (day, ISO week or year precision).
    Day {
        /// Declared precision.
        scale: Scale,
        /// Inclusive bounds; `None` = open bound.
        range: DateRange,
    },
    /// Sub-day instant stamp (hour down to nanosecond), UTC.
    Instant {
        /// Declared precision.
        scale: Scale,
        /// First nanosecond of the declared unit.
        start: OffsetDateTime,
        /// Last nanosecond of the declared unit.
        end: OffsetDateTime,
    },
    /// Deep time stamp (years before 1950).
    Deep {
        /// Unit of `value` (`Year` = years BP, `KiloYear` = ka, `MegaYear` = Ma).
        scale: Scale,
        /// Value in the scale's unit, `>= 0`.
        value: i64,
    },
}

impl Stamp {
    /// Declared precision of the stamp.
    pub fn scale(&self) -> Scale {
        match self {
            Stamp::Day { scale, .. } | Stamp::Instant { scale, .. } | Stamp::Deep { scale, .. } => {
                *scale
            }
        }
    }

    /// Parse a date/time string, inferring the scale from the format.
    ///
    /// Accepted forms (fail-closed, anything else returns `None`):
    ///
    /// - `2026` → year (range = whole year, Jan 1st – Dec 31st);
    /// - `2026-W03` → ISO week (range = Monday – Sunday; the week-year is the
    ///   ISO week-year, validated by `time`);
    /// - `2026-01-15` → exact day;
    /// - `2026-01-15T14`, `...T14:30`, `...T14:30:45` → hour / minute / second;
    /// - `...T14:30:45.123` → sub-second (1–3 digits = milli, 4–6 = micro,
    ///   7–9 = nano; right-padded to nanoseconds);
    /// - GEDCOM modifiers (`ABT`, `CAL`, `BEF`, `AFT`, `BET..AND..`,
    ///   `FROM..TO..`) on a year or full date → day-based stamp, with year
    ///   bounds expanded to whole years;
    /// - `12000 BP`, `12 ka`, `65 Ma` → deep time (years / ka / Ma before
    ///   1950, non-negative integer).
    ///
    /// Locale-ambiguous forms (`01/02/2026`) are refused, never guessed.
    pub fn parse(s: &str) -> Option<Stamp> {
        let t = s.trim();
        if t.is_empty() {
            return None;
        }
        if let Some(stamp) = parse_deep(t) {
            return Some(stamp);
        }
        if let Some(stamp) = parse_week(t) {
            return Some(stamp);
        }
        // Instant only when the part before the T/t separator is a full date
        // (otherwise « ABT 1900 » would be misread as an instant).
        let sep = t
            .find(|c: char| c.eq_ignore_ascii_case(&'T'))
            .filter(|&idx| parse_date(&t[..idx]).is_some());
        if sep.is_some() {
            return parse_instant(t);
        }
        let upper = t.to_ascii_uppercase();
        if ["ABT ", "CAL ", "BEF ", "AFT ", "BET ", "FROM "]
            .iter()
            .any(|k| upper.starts_with(k))
        {
            return parse_gedcom(t, &upper);
        }
        if t.len() == 4 && t.bytes().all(|b| b.is_ascii_digit()) {
            let y: i32 = t.parse().ok()?;
            return Some(Stamp::Day {
                scale: Scale::Year,
                range: DateRange {
                    start: Some(ymd(y, 1, 1)?),
                    end: Some(ymd(y, 12, 31)?),
                    approx: false,
                },
            });
        }
        let d = parse_date(t)?;
        Some(Stamp::Day {
            scale: Scale::Day,
            range: DateRange::exact(d),
        })
    }

    /// Project the stamp onto a **coarser or equal** scale, expanding bounds
    /// into ranges. Finer targets, cross-variant targets (calendar ↔ deep
    /// time) and non-exact deep-unit conversions return `None`.
    pub fn project(&self, target: Scale) -> Option<Stamp> {
        match self {
            Stamp::Day { scale, range } => {
                if target == *scale {
                    return Some(self.clone());
                }
                if !matches!(target, Scale::Day | Scale::Week | Scale::Year) || target < *scale {
                    return None;
                }
                let range = match target {
                    Scale::Week => DateRange {
                        start: range.start.map(week_monday),
                        end: range.end.map(week_sunday),
                        approx: range.approx,
                    },
                    Scale::Year => DateRange {
                        start: range.start.and_then(|d| ymd(d.year(), 1, 1)),
                        end: range.end.and_then(|d| ymd(d.year(), 12, 31)),
                        approx: range.approx,
                    },
                    _ => *range,
                };
                Some(Stamp::Day {
                    scale: target,
                    range,
                })
            }
            Stamp::Instant { scale, start, end } => {
                if target == *scale {
                    return Some(self.clone());
                }
                if target.is_instant() {
                    if target < *scale {
                        return None;
                    }
                    let unit = target.unit_duration()?;
                    let start = floor_instant(*start, target)?;
                    let end = floor_instant(*end, target)? + unit - Duration::nanoseconds(1);
                    Some(Stamp::Instant {
                        scale: target,
                        start,
                        end,
                    })
                } else if matches!(target, Scale::Day | Scale::Week | Scale::Year) {
                    let day = Stamp::Day {
                        scale: Scale::Day,
                        range: DateRange {
                            start: Some(start.date()),
                            end: Some(end.date()),
                            approx: false,
                        },
                    };
                    day.project(target)
                } else {
                    None
                }
            }
            Stamp::Deep { scale, value } => {
                if target == *scale {
                    return Some(self.clone());
                }
                let from = scale.years_per_unit()?;
                let to = target.years_per_unit()?;
                let years = value.checked_mul(from)?;
                if years % to != 0 {
                    return None;
                }
                Some(Stamp::Deep {
                    scale: target,
                    value: years / to,
                })
            }
        }
    }

    /// Display the stamp at a chosen zoom level: project to `target` (coarser
    /// or equal) then render. Finer or cross-variant targets return `None`.
    pub fn format_at(&self, target: Scale) -> Option<String> {
        self.project(target).map(|s| s.to_string())
    }
}

impl fmt::Display for Stamp {
    /// Render at the stamp's own declared precision. `Instant` renders its
    /// start bound (the end is implied by the scale); `Day` renders
    /// `start..end` when the bounds differ.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Stamp::Day { scale, range } => {
                let approx = if range.approx { "~" } else { "" };
                match (range.start, range.end) {
                    (Some(s), Some(e)) => {
                        // Collapse when the bounds render identically at this
                        // scale (e.g. Jan 1st – Dec 31st at Year scale).
                        let (fs, fe) = (fmt_day_at(*scale, s), fmt_day_at(*scale, e));
                        if fs == fe {
                            write!(f, "{approx}{fs}")
                        } else {
                            write!(f, "{approx}{fs}..{fe}")
                        }
                    }
                    (Some(s), None) => write!(f, "{approx}{}..", fmt_day_at(*scale, s)),
                    (None, Some(e)) => write!(f, "..{approx}{}", fmt_day_at(*scale, e)),
                    (None, None) => write!(f, "{approx}?"),
                }
            }
            Stamp::Instant { scale, start, .. } => write!(f, "{}", fmt_instant_at(*scale, start)),
            Stamp::Deep { scale, value } => {
                let unit = match scale {
                    Scale::Year => "BP",
                    Scale::KiloYear => "ka",
                    Scale::MegaYear => "Ma",
                    _ => "?",
                };
                write!(f, "{value} {unit}")
            }
        }
    }
}

impl PartialOrd for Stamp {
    /// Order by lower bound, then upper bound, then scale — **within the same
    /// variant only**. Cross-variant pairs (calendar vs instant vs deep time)
    /// are incomparable (`None`), and containment across scales is not
    /// expressed by this order.
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        match (self, other) {
            (
                Stamp::Day {
                    scale: s1,
                    range: r1,
                },
                Stamp::Day {
                    scale: s2,
                    range: r2,
                },
            ) => Some(
                cmp_start(r1.start, r2.start)
                    .then_with(|| cmp_end(r1.end, r2.end))
                    .then_with(|| s1.cmp(s2)),
            ),
            (
                Stamp::Instant {
                    scale: s1,
                    start: a1,
                    end: b1,
                },
                Stamp::Instant {
                    scale: s2,
                    start: a2,
                    end: b2,
                },
            ) => Some(a1.cmp(a2).then_with(|| b1.cmp(b2)).then_with(|| s1.cmp(s2))),
            (
                Stamp::Deep {
                    scale: s1,
                    value: v1,
                },
                Stamp::Deep {
                    scale: s2,
                    value: v2,
                },
            ) => {
                let y1 = v1.checked_mul(s1.years_per_unit()?)?;
                let y2 = v2.checked_mul(s2.years_per_unit()?)?;
                Some(y1.cmp(&y2).then_with(|| s1.cmp(s2)))
            }
            _ => None,
        }
    }
}

// ─── Parsing helpers ────────────────────────────────────────────────────────

/// Deep time: `N BP` (years), `N ka` (kilo-years), `N Ma` (mega-years),
/// case-insensitive unit, optional whitespace, non-negative integer.
fn parse_deep(t: &str) -> Option<Stamp> {
    let lower = t.to_ascii_lowercase();
    for (suffix, scale) in [
        ("ma", Scale::MegaYear),
        ("ka", Scale::KiloYear),
        ("bp", Scale::Year),
    ] {
        if let Some(num) = lower.strip_suffix(suffix) {
            let num = num.trim();
            if num.is_empty() || !num.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            let value: i64 = num.parse().ok()?;
            return Some(Stamp::Deep { scale, value });
        }
    }
    None
}

/// ISO week: `YYYY-Www` (week 1–53, validated by `time`; the year is the ISO
/// week-year). Range = Monday – Sunday of that week.
fn parse_week(t: &str) -> Option<Stamp> {
    let (y, w) = t.split_once("-W").or_else(|| t.split_once("-w"))?;
    if y.len() != 4 || !y.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let year: i32 = y.parse().ok()?;
    let week: u8 = w.parse().ok()?;
    let monday = Date::from_iso_week_date(year, week, Weekday::Monday).ok()?;
    let sunday = Date::from_iso_week_date(year, week, Weekday::Sunday).ok()?;
    Some(Stamp::Day {
        scale: Scale::Week,
        range: DateRange {
            start: Some(monday),
            end: Some(sunday),
            approx: false,
        },
    })
}

/// Instant: `YYYY-MM-DDTHH[:MM[:SS[.frac]]]` (UTC). The number of fractional
/// digits declares the sub-second scale.
fn parse_instant(t: &str) -> Option<Stamp> {
    let idx = t.find(|c: char| c.eq_ignore_ascii_case(&'T'))?;
    let (date_part, time_part) = t.split_at(idx);
    let time_part = &time_part[1..];
    let date = parse_date(date_part)?;
    let (scale, time) = parse_time_of_day(time_part)?;
    let start = date.with_time(time).assume_utc();
    let unit = scale.unit_duration()?;
    let end = start + unit - Duration::nanoseconds(1);
    Some(Stamp::Instant { scale, start, end })
}

/// Time of day: `HH` → hour, `HH:MM` → minute, `HH:MM:SS` → second,
/// `HH:MM:SS.frac` → sub-second (1–9 digits). Leap seconds (`:60`) and
/// missing seconds with a fraction are refused.
fn parse_time_of_day(t: &str) -> Option<(Scale, Time)> {
    let (hms, frac) = match t.split_once('.') {
        Some((a, b)) => (a, Some(b)),
        None => (t, None),
    };
    let colons = hms.matches(':').count();
    if frac.is_some() && colons < 2 {
        return None;
    }
    if colons > 2 {
        return None;
    }
    let mut it = hms.split(':');
    let h: u8 = it.next()?.parse().ok()?;
    let m: u8 = match it.next() {
        Some(p) => p.parse().ok()?,
        None => 0,
    };
    let s: u8 = match it.next() {
        Some(p) => p.parse().ok()?,
        None => 0,
    };
    let (scale, nano) = match frac {
        None => match colons {
            0 => (Scale::Hour, 0),
            1 => (Scale::Minute, 0),
            _ => (Scale::Second, 0),
        },
        Some(f) => {
            if f.is_empty() || f.len() > 9 || !f.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            let scale = match f.len() {
                1..=3 => Scale::Milli,
                4..=6 => Scale::Micro,
                _ => Scale::Nano,
            };
            let mut padded = f.to_string();
            while padded.len() < 9 {
                padded.push('0');
            }
            let nano: u32 = padded.parse().ok()?;
            (scale, nano)
        }
    };
    let time = Time::from_hms_nano(h, m, s, nano).ok()?;
    Some((scale, time))
}

/// GEDCOM modifiers: delegate the range semantics to [`parse_date_flexible`],
/// infer the scale from the first date token, and expand collapsed year
/// bounds to whole years (a bare year means the whole year, not Jan 1st).
fn parse_gedcom(t: &str, upper: &str) -> Option<Stamp> {
    let range = parse_date_flexible(t)?;
    let rest = ["ABT ", "CAL ", "BEF ", "AFT ", "BET ", "FROM "]
        .iter()
        .find_map(|k| upper.strip_prefix(k))?;
    let first = match rest.split_once(" AND ") {
        Some((a, _)) => a,
        None => match rest.split_once(" TO ") {
            Some((a, _)) => a,
            None => rest,
        },
    }
    .trim();
    let scale = if first.len() == 4 && first.bytes().all(|b| b.is_ascii_digit()) {
        Scale::Year
    } else if parse_date(first).is_some() {
        Scale::Day
    } else {
        return None;
    };
    let range = if scale == Scale::Year {
        DateRange {
            start: range.start.and_then(|d| ymd(d.year(), 1, 1)),
            end: range.end.and_then(|d| ymd(d.year(), 12, 31)),
            approx: range.approx,
        }
    } else {
        range
    };
    Some(Stamp::Day { scale, range })
}

// ─── Calendar helpers ───────────────────────────────────────────────────────

/// Monday of the ISO week containing `d`.
fn week_monday(d: Date) -> Date {
    let back = i64::from(d.weekday().number_from_monday()) - 1;
    d - Duration::days(back)
}

/// Sunday of the ISO week containing `d`.
fn week_sunday(d: Date) -> Date {
    week_monday(d) + Duration::days(6)
}

/// ISO week-year of `d`: the calendar year of the week's Thursday.
fn iso_week_year(d: Date) -> i32 {
    (week_monday(d) + Duration::days(3)).year()
}

/// ISO week number of `d` (1–53), computed from the week-1 Monday (the week
/// containing Jan 4th).
fn iso_week_number(d: Date) -> u8 {
    let monday = week_monday(d);
    let jan4 = ymd(iso_week_year(d), 1, 4).unwrap_or(monday);
    let week1_monday = week_monday(jan4);
    let weeks = (monday - week1_monday).whole_days().div_euclid(7);
    u8::try_from(weeks + 1).unwrap_or(1)
}

/// Floor an instant to the start of its `scale` unit.
fn floor_instant(dt: OffsetDateTime, scale: Scale) -> Option<OffsetDateTime> {
    let nano = dt.nanosecond();
    let truncated = match scale {
        Scale::Hour => 0,
        Scale::Minute => 0,
        Scale::Second => 0,
        Scale::Milli => nano - nano % 1_000_000,
        Scale::Micro => nano - nano % 1_000,
        Scale::Nano => nano,
        _ => return None,
    };
    let (h, m, s) = match scale {
        Scale::Hour => (dt.hour(), 0, 0),
        Scale::Minute => (dt.hour(), dt.minute(), 0),
        _ => (dt.hour(), dt.minute(), dt.second()),
    };
    let time = Time::from_hms_nano(h, m, s, truncated).ok()?;
    Some(dt.date().with_time(time).assume_utc())
}

// ─── Formatting helpers ─────────────────────────────────────────────────────

fn fmt_date(d: Date) -> String {
    format!("{:04}-{:02}-{:02}", d.year(), u8::from(d.month()), d.day())
}

fn fmt_day_at(scale: Scale, d: Date) -> String {
    match scale {
        Scale::Year => format!("{}", d.year()),
        Scale::Week => format!("{}-W{:02}", iso_week_year(d), iso_week_number(d)),
        _ => fmt_date(d),
    }
}

fn fmt_instant_at(scale: Scale, dt: &OffsetDateTime) -> String {
    let date = fmt_date(dt.date());
    let (h, m, s, nano) = (dt.hour(), dt.minute(), dt.second(), dt.nanosecond());
    match scale {
        Scale::Hour => format!("{date}T{h:02}:00"),
        Scale::Minute => format!("{date}T{h:02}:{m:02}"),
        Scale::Second => format!("{date}T{h:02}:{m:02}:{s:02}"),
        Scale::Milli => format!("{date}T{h:02}:{m:02}:{s:02}.{:03}", nano / 1_000_000),
        Scale::Micro => format!("{date}T{h:02}:{m:02}:{s:02}.{:06}", nano / 1_000),
        Scale::Nano => format!("{date}T{h:02}:{m:02}:{s:02}.{nano:09}"),
        _ => format!("{date}T{h:02}:{m:02}:{s:02}"),
    }
}

fn cmp_start(a: Option<Date>, b: Option<Date>) -> Ordering {
    match (a, b) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Less,
        (Some(_), None) => Ordering::Greater,
        (Some(x), Some(y)) => x.cmp(&y),
    }
}

fn cmp_end(a: Option<Date>, b: Option<Date>) -> Ordering {
    cmp_start(b, a)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn parse_bare_year_is_whole_year() {
        let Stamp::Day { scale, range } = Stamp::parse("2026").unwrap() else {
            panic!("expected Day stamp");
        };
        assert_eq!(scale, Scale::Year);
        assert_eq!(range.start.unwrap(), ymd(2026, 1, 1).unwrap());
        assert_eq!(range.end.unwrap(), ymd(2026, 12, 31).unwrap());
        assert_eq!(Stamp::parse("2026").unwrap().to_string(), "2026");
    }

    #[test]
    fn parse_iso_week() {
        let Stamp::Day { scale, range } = Stamp::parse("2026-W03").unwrap() else {
            panic!("expected Day stamp");
        };
        assert_eq!(scale, Scale::Week);
        // 2026-W03: Monday 2026-01-12 .. Sunday 2026-01-18.
        assert_eq!(range.start.unwrap(), ymd(2026, 1, 12).unwrap());
        assert_eq!(range.end.unwrap(), ymd(2026, 1, 18).unwrap());
        assert_eq!(Stamp::parse("2026-W03").unwrap().to_string(), "2026-W03");
        // Invalid week (2026 has 53 ISO weeks; 54 never exists).
        assert!(Stamp::parse("2026-W54").is_none());
        assert!(Stamp::parse("2019-W53").is_none()); // 2019 has 52 ISO weeks
    }

    #[test]
    fn parse_full_date_and_instant() {
        let Stamp::Day { scale, range } = Stamp::parse("2026-01-15").unwrap() else {
            panic!("expected Day stamp");
        };
        assert_eq!(scale, Scale::Day);
        assert_eq!(range.start, range.end);

        let Stamp::Instant { scale, start, end } = Stamp::parse("2026-01-15T14:30").unwrap() else {
            panic!("expected Instant stamp");
        };
        assert_eq!(scale, Scale::Minute);
        assert_eq!(start.hour(), 14);
        assert_eq!(start.minute(), 30);
        assert_eq!(end, start + Duration::minutes(1) - Duration::nanoseconds(1));
        assert_eq!(
            Stamp::parse("2026-01-15T14:30").unwrap().to_string(),
            "2026-01-15T14:30"
        );
    }

    #[test]
    fn parse_subsecond_by_digit_count() {
        for (input, scale) in [
            ("2026-01-15T14:30:45.1", Scale::Milli),
            ("2026-01-15T14:30:45.123", Scale::Milli),
            ("2026-01-15T14:30:45.1234", Scale::Micro),
            ("2026-01-15T14:30:45.123456", Scale::Micro),
            ("2026-01-15T14:30:45.1234567", Scale::Nano),
            ("2026-01-15T14:30:45.123456789", Scale::Nano),
        ] {
            let Stamp::Instant { scale: s, .. } = Stamp::parse(input).unwrap() else {
                panic!("expected Instant stamp for {input}");
            };
            assert_eq!(s, scale, "input {input}");
        }
        assert_eq!(
            Stamp::parse("2026-01-15T14:30:45.123").unwrap().to_string(),
            "2026-01-15T14:30:45.123"
        );
        // Fail-closed: fraction without seconds, too many digits, leap second.
        assert!(Stamp::parse("2026-01-15T14:30.5").is_none());
        assert!(Stamp::parse("2026-01-15T14:30:45.1234567890").is_none());
        assert!(Stamp::parse("2026-01-15T14:30:60").is_none());
    }

    #[test]
    fn parse_deep_time() {
        let Stamp::Deep { scale, value } = Stamp::parse("65 Ma").unwrap() else {
            panic!("expected Deep stamp");
        };
        assert_eq!((scale, value), (Scale::MegaYear, 65));
        assert_eq!(Stamp::parse("65 Ma").unwrap().to_string(), "65 Ma");
        assert_eq!(Stamp::parse("12000 BP").unwrap().to_string(), "12000 BP");
        let Stamp::Deep { scale, value } = Stamp::parse("12ka").unwrap() else {
            panic!("expected Deep stamp");
        };
        assert_eq!((scale, value), (Scale::KiloYear, 12));
        // Fail-closed: negative, non-numeric, unknown unit.
        assert!(Stamp::parse("-65 Ma").is_none());
        assert!(Stamp::parse("abc Ma").is_none());
        assert!(Stamp::parse("65 Ga").is_none());
    }

    #[test]
    fn parse_gedcom_keeps_scale_and_expands_years() {
        let Stamp::Day { scale, range } = Stamp::parse("ABT 1900").unwrap() else {
            panic!("expected Day stamp");
        };
        assert_eq!(scale, Scale::Year);
        assert!(range.approx);
        assert_eq!(range.start.unwrap(), ymd(1900, 1, 1).unwrap());
        assert_eq!(range.end.unwrap(), ymd(1900, 12, 31).unwrap());
        assert_eq!(Stamp::parse("ABT 1900").unwrap().to_string(), "~1900");

        let Stamp::Day { range, .. } = Stamp::parse("BEF 1900").unwrap() else {
            panic!("expected Day stamp");
        };
        assert_eq!(range.start, None);
        assert_eq!(range.end.unwrap(), ymd(1900, 12, 31).unwrap());

        let Stamp::Day { scale, range } = Stamp::parse("BET 1900 AND 1910").unwrap() else {
            panic!("expected Day stamp");
        };
        assert_eq!(scale, Scale::Year);
        assert_eq!(range.start.unwrap(), ymd(1900, 1, 1).unwrap());
        assert_eq!(range.end.unwrap(), ymd(1910, 12, 31).unwrap());

        let Stamp::Day { scale, .. } = Stamp::parse("ABT 1900-05-01").unwrap() else {
            panic!("expected Day stamp");
        };
        assert_eq!(scale, Scale::Day);
    }

    #[test]
    fn parse_refuses_ambiguous_and_unknown() {
        assert!(Stamp::parse("01/02/2026").is_none()); // FR/US ambiguity
        assert!(Stamp::parse("2026-13-01").is_none());
        assert!(Stamp::parse("hello").is_none());
        assert!(Stamp::parse("").is_none());
        assert!(Stamp::parse("2026-01-15 14:30").is_none()); // space separator refused
    }

    #[test]
    fn project_expands_never_invents() {
        let year = Stamp::parse("2026").unwrap();
        // Year → Week/Day (finer): refused, no invented precision.
        assert!(year.project(Scale::Week).is_none());
        assert!(year.project(Scale::Day).is_none());
        // Year → instant / deep: refused (cross-variant).
        assert!(year.project(Scale::Hour).is_none());
        assert!(year.project(Scale::MegaYear).is_none());
        // Same scale: identity.
        assert_eq!(year.project(Scale::Year).unwrap(), year);
        // Week → Year (coarser): expands to the whole calendar year.
        let week = Stamp::parse("2026-W03").unwrap();
        let Stamp::Day { scale, range } = week.project(Scale::Year).unwrap() else {
            panic!("expected Day stamp");
        };
        assert_eq!(scale, Scale::Year);
        assert_eq!(range.start.unwrap(), ymd(2026, 1, 1).unwrap());
        assert_eq!(range.end.unwrap(), ymd(2026, 12, 31).unwrap());

        let minute = Stamp::parse("2026-01-15T14:30").unwrap();
        let Stamp::Instant { scale, start, .. } = minute.project(Scale::Hour).unwrap() else {
            panic!("expected Instant stamp");
        };
        assert_eq!(scale, Scale::Hour);
        assert_eq!(start.hour(), 14);
        assert_eq!(start.minute(), 0);
        assert!(minute.project(Scale::Second).is_none()); // finer refused
        let Stamp::Day { scale, .. } = minute.project(Scale::Day).unwrap() else {
            panic!("expected Day stamp");
        };
        assert_eq!(scale, Scale::Day);

        let deep = Stamp::parse("65 Ma").unwrap();
        let Stamp::Deep { scale, value } = deep.project(Scale::KiloYear).unwrap() else {
            panic!("expected Deep stamp");
        };
        assert_eq!((scale, value), (Scale::KiloYear, 65_000));
        let Stamp::Deep { value, .. } = deep.project(Scale::Year).unwrap() else {
            panic!("expected Deep stamp");
        };
        assert_eq!(value, 65_000_000);
        assert!(deep.project(Scale::Day).is_none()); // cross-variant
        // Non-exact conversion refused: 1500 BP → ka is 1.5.
        let bp = Stamp::parse("1500 BP").unwrap();
        assert!(bp.project(Scale::KiloYear).is_none());
    }

    #[test]
    fn format_at_zooms_display() {
        let year = Stamp::parse("2026").unwrap();
        assert_eq!(year.format_at(Scale::Year).unwrap(), "2026");
        assert!(year.format_at(Scale::Day).is_none());
        let week = Stamp::parse("2026-W03").unwrap();
        assert_eq!(week.format_at(Scale::Year).unwrap(), "2026");
        let deep = Stamp::parse("65 Ma").unwrap();
        assert_eq!(deep.format_at(Scale::KiloYear).unwrap(), "65000 ka");
    }

    #[test]
    fn partial_ord_within_variant_only() {
        let year = Stamp::parse("2026").unwrap();
        let day = Stamp::parse("2026-06-01").unwrap();
        assert_eq!(year.partial_cmp(&day), Some(Ordering::Less)); // Jan 1 < Jun 1
        let instant = Stamp::parse("2026-01-15T14:30").unwrap();
        assert_eq!(year.partial_cmp(&instant), None); // cross-variant
        let deep_a = Stamp::parse("65 Ma").unwrap();
        let deep_b = Stamp::parse("12000 BP").unwrap();
        assert_eq!(deep_a.partial_cmp(&deep_b), Some(Ordering::Greater));
        // Open bounds: None start sorts before any bound start.
        let bef = Stamp::parse("BEF 1900").unwrap();
        assert_eq!(bef.partial_cmp(&year), Some(Ordering::Less));
    }
}
