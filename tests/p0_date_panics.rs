//! Phase-0 probes — MR « date fail-closed » (backlog note 119, findings F1+F2).
//!
//! Written against the UNFIXED code first (project phase-0 pattern): on
//! `master` (`83528ed`) the « never panics » probes FAIL (real panic caught);
//! the fix in this same MR turns them green. The « preservation » probes pass
//! before AND after (nominal behavior unchanged).
//!
//! Target contract: these helpers NEVER panic — invalid input or overflow
//! → `Err(DateError::…)` (fail-closed), nominal input → `Ok`.

#![cfg(feature = "dates")]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use mirt_core::date::{Date, DateError, day_bounds, format_ts_local, ts_to_local, ymd};
use std::panic::catch_unwind;

/// F1 — `ts_to_local` must never panic, including on extreme timestamps
/// (valid in UTC but overflowing once the local offset is applied, e.g.
/// 9999-12-31 23:59:59 UTC with a positive offset → local year 10000).
#[test]
fn probe_ts_to_local_never_panics() {
    // 253_402_300_799 = 9999-12-31T23:59:59Z ; -377_705_116_800 ≈ lower bound.
    for ts in [i64::MIN, i64::MAX, 253_402_300_799, -377_705_116_800, 0] {
        let result = catch_unwind(|| ts_to_local(ts));
        assert!(
            result.is_ok(),
            "PROBE F1: ts_to_local({ts}) panicked instead of returning Ok/Err (fail-closed)"
        );
    }
}

/// F1 — same through `format_ts_local` (inherits `ts_to_local`).
#[test]
fn probe_format_ts_local_never_panics() {
    for ts in [i64::MIN, i64::MAX, 253_402_300_799, -377_705_116_800, 0] {
        let result = catch_unwind(|| format_ts_local(ts));
        assert!(
            result.is_ok(),
            "PROBE F1: format_ts_local({ts}) panicked instead of returning Ok/Err"
        );
    }
}

/// F2 — `day_bounds` must never panic: extreme dates and extreme
/// `offset_hours` (overflow of the duration construction and of the adds).
#[test]
fn probe_day_bounds_never_panics() {
    let late = ymd(9999, 12, 31).unwrap();
    let early = ymd(-9999, 1, 1).unwrap();
    let nominal = ymd(2020, 11, 10).unwrap();
    let cases: [(Date, i64); 6] = [
        (late, 0),
        (late, 24),
        (early, 0),
        (early, -24),
        (nominal, i64::MAX),
        (nominal, i64::MIN),
    ];
    for (date, offset_hours) in cases {
        let result = catch_unwind(|| day_bounds(&date, offset_hours));
        assert!(
            result.is_ok(),
            "PROBE F2: day_bounds({date}, {offset_hours}) panicked instead of returning Ok/Err"
        );
    }
}

/// Preservation — an out-of-range timestamp still returns
/// `Err(InvalidTimestamp)` (already fail-closed before this fix).
#[test]
fn probe_invalid_timestamp_still_err() {
    match ts_to_local(i64::MAX) {
        Err(DateError::InvalidTimestamp { timestamp, .. }) => assert_eq!(timestamp, i64::MAX),
        other => panic!("PROBE preservation: expected Err(InvalidTimestamp), got {other:?}"),
    }
}

/// Preservation — nominal behavior unchanged: `day_bounds` on an ordinary
/// date with the upstream offset (4 A.M.) returns a 24 h window.
#[test]
fn probe_day_bounds_nominal_preserved() {
    let d = ymd(2020, 11, 10).unwrap();
    let (start, end) = day_bounds(&d, 4).expect("nominal day must stay Ok");
    assert_eq!(end - start, 86_400, "the window must stay 24 h (absolute)");
}
