//! Node identifier type (`Ix`), à la petgraph's `IndexType`.
//!
//! `Graph` is generic over its node id type `Ix: IndexType` (4th type
//! parameter, default `i64` for backward compatibility). Implemented for
//! the usual unsigned/signed integer types; pick the smallest that fits your
//! node count (a `u32` id is ~10 % faster than `i64` on hash-heavy workloads,
//! see vault note 26 — cache footprint of the map keys).

use std::fmt::{Debug, Display};
use std::hash::Hash;

/// A node identifier type usable as `Ix` in [`crate::model::Graph`].
///
/// Must be a plain integer (copyable, hashable, ordered, displayable).
/// `from_usize` saturates at the type's max; `to_usize` widens.
pub trait IndexType: Copy + Default + Eq + Hash + Ord + Debug + Display + 'static {
    /// Build an id from a `usize` (saturating at the type's max).
    fn from_usize(u: usize) -> Self;
    /// Widen an id to `usize`.
    fn to_usize(self) -> usize;
    /// Returns `true` when this id survives the `usize` round-trip
    /// (`from_usize(to_usize(self)) == self`), i.e. it can be widened to a
    /// `usize` and read back unchanged.
    ///
    /// Negative signed ids **wrap** when widened (`-1i64 as usize` is huge)
    /// and ids too large for the platform's `usize` **truncate**; both
    /// return `false`. petgraph's node-indexed algorithms require
    /// representable ids — see `Graph::check_petgraph_node_ids` (feature
    /// `petgraph-compat`), which validates a whole graph against this
    /// predicate.
    fn is_representable_as_index(self) -> bool {
        Self::from_usize(self.to_usize()) == self
    }
}

macro_rules! impl_index_type {
    ($t:ty) => {
        impl IndexType for $t {
            #[inline]
            fn from_usize(u: usize) -> Self {
                u.min(<$t>::MAX as usize) as $t
            }
            #[inline]
            fn to_usize(self) -> usize {
                self as usize
            }
        }
    };
}

impl_index_type!(u16);
impl_index_type!(u32);
impl_index_type!(u64);
impl_index_type!(usize);
impl_index_type!(i16);
impl_index_type!(i32);
impl_index_type!(i64);

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_saturate() {
        assert_eq!(u32::from_usize(42).to_usize(), 42);
        assert_eq!(u16::from_usize(70_000), u16::MAX); // saturates
        assert_eq!(i64::from_usize(usize::MAX), i64::MAX);
        assert_eq!(u64::from_usize(usize::MAX).to_usize(), usize::MAX);
    }

    #[test]
    fn representability_roundtrip() {
        // Unsigned ids that fit in `usize` on any target round-trip.
        assert!(0u16.is_representable_as_index());
        assert!(u16::MAX.is_representable_as_index());
        assert!(0u32.is_representable_as_index());
        assert!(u32::MAX.is_representable_as_index());
        assert!(42usize.is_representable_as_index());
        assert!(usize::MAX.is_representable_as_index());
        // Non-negative signed ids that fit in `usize` round-trip.
        assert!(0i64.is_representable_as_index());
        assert!(42i32.is_representable_as_index());
        // Negative signed ids always wrap when widened (from_usize
        // saturates at MAX, so the round-trip cannot come back equal).
        assert!(!(-1i16).is_representable_as_index());
        assert!(!(-1i32).is_representable_as_index());
        assert!(!(-5i64).is_representable_as_index());
        assert!(!i64::MIN.is_representable_as_index());
        // Platform-dependent extremes.
        #[cfg(target_pointer_width = "64")]
        {
            assert!(i64::MAX.is_representable_as_index());
            assert!(u64::MAX.is_representable_as_index());
        }
        #[cfg(target_pointer_width = "32")]
        {
            // i64/u64 ids above u32::MAX truncate on 32-bit targets.
            assert!(!i64::MAX.is_representable_as_index());
            assert!(!u64::MAX.is_representable_as_index());
        }
    }
}
