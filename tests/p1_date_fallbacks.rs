//! P1 characterization tests — MR P1-2 `agent/fix-p1-date-fallbacks`
//! (plan note 111, strategic cadrage note 113).
//!
//! The defect fixed here is **latent**: the silent UTC fallbacks of
//! `local_offset` / `today` / `day_bounds` / `format_date` only triggered on
//! hosts where the OS cannot provide the local offset (or on a formatting
//! failure) — not reproducible on a normal CI host. This MR makes the API
//! fail-closed **by construction**: all four helpers return
//! `Result<_, DateError>` and a new variant `DateError::LocalOffsetUnavailable`
//! reports the offset failure instead of silently falling back to UTC.
//! These tests characterize the preserved Ok-path behavior; the error path
//! itself only triggers on hosts without local-offset information
//! (documented limitation, not deterministically testable in CI).

#![cfg(feature = "dates")]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use mirt_core::Node;
use mirt_core::date::{self, format_date};

/// Compile-time check of the P1-1 root re-export: both paths name the same
/// type (`mirt_core::DateError` == `mirt_core::date::DateError`).
#[allow(dead_code)]
fn root_reexport_is_the_same_type(e: mirt_core::DateError) -> mirt_core::date::DateError {
    e
}

#[test]
fn format_date_ok_path() {
    let d = date::parse_date("2020-11-10").unwrap();
    assert_eq!(format_date(&d).expect("valid date formats"), "2020-11-10");
}

#[test]
fn local_offset_ok_path() {
    // Ok on any host with local-offset information (all CI runners).
    let offset = date::local_offset().expect("local offset available on this host");
    assert!(
        offset.whole_seconds().abs() <= 24 * 3600,
        "implausible UTC offset: {offset:?}"
    );
}

#[test]
fn today_ok_path() {
    let s = date::today().expect("local offset available on this host");
    assert_eq!(s.len(), 10, "unexpected format: {s}");
    assert!(
        date::parse_date(&s).is_some(),
        "today() must return a parseable YYYY-MM-DD: {s}"
    );
    // the model::today() wrapper agrees with date::today()
    assert_eq!(
        mirt_core::model::today().expect("local offset available"),
        s
    );
}

#[test]
fn day_bounds_ok_path() {
    let d = date::parse_date("2020-11-10").unwrap();
    let (start, end) = date::day_bounds(&d, 4).expect("local offset available");
    assert_eq!(end - start, 24 * 3600, "a day is 24h");
    // start is 04:00 local on 2020-11-10 → its local calendar date is 2020-11-10
    let start_local = date::ts_to_local(start).expect("valid timestamp");
    assert_eq!(
        format_date(&start_local.date()).expect("formatting"),
        "2020-11-10"
    );
}

#[test]
fn is_completed_on_date_ok_path() {
    let mut n = Node::new(1, "t");
    // not completed → Ok(false)
    assert!(
        !n.is_completed_on_date("2020-11-10", 4)
            .expect("local offset")
    );
    n.completed = Some(0);
    // unparseable date string still yields Ok(false) — semantics unchanged
    assert!(
        !n.is_completed_on_date("not a date", 4)
            .expect("local offset")
    );
    // a completed node on a parseable date → Ok(bool), no panic
    let _ = n
        .is_completed_on_date("1970-01-01", 4)
        .expect("local offset");
}
