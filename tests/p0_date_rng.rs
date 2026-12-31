//! P0 regression probes — MR 3 `agent/fix-p0-date-rng` (plan note 106,
//! defects reproduced in the expert review note 105).
//!
//! Phase 0 record: written against the UNFIXED code (master `9d3afc8`),
//! **3/6 probes failed** under `--features dates` (1/4 under default
//! features): seeds 2/3 collided to the same `wl_fingerprint` (the
//! `seed | 1` remapping), `i64::MIN` silently mapped to « now » in
//! `ts_to_local`, and was formatted as a current-date string by
//! `format_ts_local`. The date probes are now migrated to the fail-closed
//! `DateError` API with exact error-variant assertions; the PRNG probes
//! were already written against the stable public API (`random_dag`'s
//! signature is unchanged).
//!
//! Date probes are gated on `feature = "dates"` (the module does not exist
//! without it); PRNG probes are feature-independent. No
//! `not(feature = "unchecked")` gate is needed here: `random_dag` only
//! links `i < j` (acyclic by construction, even when `link` skips
//! validation under `unchecked`) and the date helpers do not depend on
//! constraint validation.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use mirt_core::random::random_dag;

#[cfg(feature = "dates")]
use mirt_core::date::{DateError, format_ts_local, ts_to_local};

// ---------------------------------------------------------------------------
// PRNG probes (public API — `random_dag` signature is unchanged by the fix)
// ---------------------------------------------------------------------------

/// Distinct seeds must produce distinct generators: the historical
/// `seed | 1` remapping collided every even/odd pair (42 and 43 both
/// became 43).
#[test]
fn even_odd_seed_pairs_must_not_collide() {
    for (a, b) in [(2u64, 3u64), (42, 43), (100, 101)] {
        let ga = random_dag::<i64>(64, 0.5, a);
        let gb = random_dag::<i64>(64, 0.5, b);
        assert_ne!(
            ga.wl_fingerprint(),
            gb.wl_fingerprint(),
            "seeds {a} and {b} collided (seed | 1 remapping)"
        );
    }
}

#[test]
fn same_seed_reproduces_the_same_dag() {
    let a = random_dag::<i64>(64, 0.5, 42);
    let b = random_dag::<i64>(64, 0.5, 42);
    assert_eq!(a.wl_fingerprint(), b.wl_fingerprint());
}

/// Documented contract: `0` is aliased to `1` (xorshift fixed point at 0).
#[test]
fn zero_seed_is_aliased_to_one_by_contract() {
    let zero = random_dag::<i64>(64, 0.5, 0);
    let one = random_dag::<i64>(64, 0.5, 1);
    assert_eq!(zero.wl_fingerprint(), one.wl_fingerprint());
}

#[test]
fn generated_dags_remain_valid_for_boundary_seeds() {
    for seed in [0u64, 1, 2, 42, 43] {
        let g = random_dag::<i64>(64, 0.5, seed);
        assert!(!g.has_back_edge(), "seed {seed}: cycle in random DAG");
        assert_eq!(g.topological_order().len(), 64);
    }
}

// ---------------------------------------------------------------------------
// Date probes (feature `dates`) — fail-closed `DateError` API
// ---------------------------------------------------------------------------

/// Out-of-range timestamps are refused with the exact error variant
/// (previously: silent fallback to « now »).
#[cfg(feature = "dates")]
#[test]
fn invalid_timestamps_return_err() {
    for ts in [i64::MIN, i64::MAX] {
        match ts_to_local(ts) {
            Err(DateError::InvalidTimestamp { timestamp, .. }) => {
                assert_eq!(timestamp, ts);
            }
            other => panic!("expected InvalidTimestamp for {ts}, got {other:?}"),
        }
    }
}

/// `format_ts_local` propagates the refusal instead of formatting a
/// current-date string (or silently returning an empty string).
#[cfg(feature = "dates")]
#[test]
fn format_ts_local_propagates_invalid_timestamp_err() {
    match format_ts_local(i64::MIN) {
        Err(DateError::InvalidTimestamp { timestamp, .. }) => {
            assert_eq!(timestamp, i64::MIN);
        }
        other => panic!("expected InvalidTimestamp, got {other:?}"),
    }
}

/// A valid timestamp converts and formats normally.
#[cfg(feature = "dates")]
#[test]
fn valid_timestamp_converts_and_formats() {
    let dt = ts_to_local(0).expect("epoch is a valid timestamp");
    assert_eq!(dt.unix_timestamp(), 0);
    let s = format_ts_local(0).expect("epoch formats");
    assert_eq!(s.len(), 19, "unexpected format: {s}");
    assert_eq!(&s[4..5], "-");
    assert_eq!(&s[7..8], "-");
    assert_eq!(&s[10..11], " ");
    assert_eq!(&s[13..14], ":");
    assert_eq!(&s[16..17], ":");
}

/// The error `Display` includes the rejected timestamp.
#[cfg(feature = "dates")]
#[test]
fn date_error_display_includes_the_timestamp() {
    let err = ts_to_local(i64::MIN).expect_err("i64::MIN is out of range");
    let msg = format!("{err}");
    assert!(
        msg.contains("-9223372036854775808"),
        "display missing the timestamp: {msg}"
    );
}
