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
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_saturate() {
        assert_eq!(u32::from_usize(42).to_usize(), 42);
        assert_eq!(u16::from_usize(70_000), u16::MAX); // saturates
        assert_eq!(i64::from_usize(usize::MAX), i64::MAX);
        assert_eq!(u64::from_usize(usize::MAX).to_usize(), usize::MAX);
    }
}
