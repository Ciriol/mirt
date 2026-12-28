//! CIDR prefix tree on `Graph<Multitree>` — IP network analysis demo.
//!
//! A routing table (RIB) is modeled as a **prefix containment tree**: each
//! node is a prefix, and the parent of a prefix is the longest prefix that
//! contains it. Prefix containment is *laminar* (two prefixes are either
//! disjoint or nested), so the result is a strict tree — a valid
//! [`Multitree`], with the default route `0.0.0.0/0` as root.
//!
//! Two longest-prefix-match (LPM) strategies are compared:
//!
//! - [`PrefixTable::lpm_tree`] descends the tree from the root: the children
//!   of a node are pairwise disjoint, so at most one child contains the
//!   queried IP. O(depth) per lookup, depth ≤ 32 for IPv4.
//! - [`PrefixTable::lpm_naive`] scans every prefix linearly. O(n).
//!
//! With `/32` host routes inserted as leaves, [`PrefixTable::common_cover`]
//! uses [`Graph::lowest_common_ancestor`] to get the deepest prefix covering
//! two hosts — the tree encodes containment as ancestry.

#![allow(clippy::expect_used)] // dev code (benches/examples): expect allowed — F7, MR-4
use mirt_core::Multitree;
use mirt_core::model::{Graph, NodeData};
use std::collections::HashMap;
use std::fmt;

/// An IPv4 prefix: network address (host bits zeroed) + mask length.
///
/// Construct with [`Prefix::new`] so host bits are zeroed; the fields are
/// public for convenient literal construction in demos.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Prefix {
    /// Network address, host bits zeroed.
    pub network: u32,
    /// Mask length in bits (0..=32).
    pub len: u8,
}

impl Prefix {
    /// Build a prefix from any address, zeroing the host bits.
    /// Returns `None` if `len > 32`.
    pub fn new(addr: u32, len: u8) -> Option<Self> {
        if len > 32 {
            return None;
        }
        Some(Prefix {
            network: addr & Self::mask_of(len),
            len,
        })
    }

    /// The default route `0.0.0.0/0` — contains every IPv4 address.
    pub fn default_route() -> Self {
        Prefix { network: 0, len: 0 }
    }

    /// The `/32` host route for an address.
    pub fn host(addr: u32) -> Self {
        Prefix {
            network: addr,
            len: 32,
        }
    }

    /// Mask of a given length as a `u32`.
    fn mask_of(len: u8) -> u32 {
        if len == 0 { 0 } else { u32::MAX << (32 - len) }
    }

    /// This prefix's mask as a `u32`.
    fn mask(&self) -> u32 {
        Self::mask_of(self.len)
    }

    /// Whether this prefix contains the IP address `ip`.
    pub fn contains(&self, ip: u32) -> bool {
        ip & self.mask() == self.network
    }

    /// Whether this prefix contains the whole `other` prefix
    /// (laminar property: two prefixes are disjoint or nested).
    pub fn contains_prefix(&self, other: &Prefix) -> bool {
        self.len <= other.len && self.contains(other.network)
    }

    /// Broadcast address — the last address of the prefix.
    pub fn broadcast(&self) -> u32 {
        self.network | !self.mask()
    }

    /// Wildcard mask (inverse mask), as used in Cisco-style ACLs.
    pub fn wildcard(&self) -> u32 {
        !self.mask()
    }

    /// Number of usable host addresses.
    ///
    /// Convention: for `len <= 30` the network and broadcast addresses are
    /// reserved (`2^(32-len) - 2` usable); a `/31` is a point-to-point link
    /// where both addresses are usable (RFC 3021); a `/32` is a single host
    /// route (1 usable address).
    pub fn host_count(&self) -> u64 {
        match self.len {
            32 => 1,
            31 => 2,
            _ => (1u64 << (32 - self.len)) - 2,
        }
    }

    /// First usable host address (the network address itself for `/31`
    /// and `/32`, see [`Prefix::host_count`]).
    pub fn first_host(&self) -> u32 {
        match self.len {
            31 | 32 => self.network,
            _ => self.network + 1,
        }
    }

    /// Last usable host address (the broadcast address itself for `/31`
    /// and `/32`, see [`Prefix::host_count`]).
    pub fn last_host(&self) -> u32 {
        match self.len {
            31 | 32 => self.broadcast(),
            _ => self.broadcast() - 1,
        }
    }

    /// Lazy iterator over the usable host addresses. A `/0` yields ~4
    /// billion addresses — take only what you need.
    pub fn hosts(&self) -> std::ops::RangeInclusive<u32> {
        self.first_host()..=self.last_host()
    }

    /// Split this prefix into sub-prefixes of mask length `new_len`
    /// (lazy iterator). Returns `None` if `new_len < self.len` or
    /// `new_len > 32`; `subnets(self.len)` yields the prefix itself.
    ///
    /// ```text
    /// "10.1.2.0/24" → subnets(26) → 10.1.2.0/26, 10.1.2.64/26,
    ///                  10.1.2.128/26, 10.1.2.192/26
    /// ```
    pub fn subnets(&self, new_len: u8) -> Option<Subnets> {
        if new_len < self.len || new_len > 32 {
            return None;
        }
        let count = 1u64 << (new_len - self.len);
        let step = 1u64 << (32 - new_len);
        let start = u64::from(self.network);
        Some(Subnets {
            next: start,
            end: start + count * step,
            step,
            len: new_len,
        })
    }
}

/// Lazy iterator over the sub-prefixes of a prefix — see
/// [`Prefix::subnets`].
pub struct Subnets {
    next: u64,
    end: u64,
    step: u64,
    len: u8,
}

impl Iterator for Subnets {
    type Item = Prefix;

    fn next(&mut self) -> Option<Prefix> {
        if self.next >= self.end {
            return None;
        }
        let prefix = Prefix {
            network: self.next as u32,
            len: self.len,
        };
        self.next += self.step;
        Some(prefix)
    }
}

/// Summary route: the **smallest prefix covering every prefix** of `set`
/// (route aggregation). Returns `None` for an empty set.
///
/// The summary length is `min(min input len, common leading bits of all
/// network addresses)` — the common bits are computed from the smallest
/// and largest network addresses only (all networks lie between them).
///
/// ```text
/// summarize(&[10.1.0.0/16, 10.2.0.0/16])  → 10.0.0.0/14
/// summarize(&[10.1.2.10/32, 10.1.2.11/32]) → 10.1.2.10/31
/// ```
pub fn summarize(set: &[Prefix]) -> Option<Prefix> {
    let first = set.first()?;
    let mut min_net = first.network;
    let mut max_net = first.network;
    let mut min_len = first.len;
    for p in &set[1..] {
        min_net = min_net.min(p.network);
        max_net = max_net.max(p.network);
        min_len = min_len.min(p.len);
    }
    // leading zeros of (min ^ max) = leading bits common to all networks
    // (0u32::leading_zeros() == 32, so identical networks give 32)
    let common_bits = (min_net ^ max_net).leading_zeros() as u8;
    Prefix::new(min_net, min_len.min(common_bits))
}

impl fmt::Display for Prefix {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let o = self.network.to_be_bytes();
        write!(f, "{}.{}.{}.{}/{}", o[0], o[1], o[2], o[3], self.len)
    }
}

/// Error returned when parsing a [`Prefix`] from a string.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsePrefixError {
    input: String,
}

impl fmt::Display for ParsePrefixError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid CIDR prefix: {:?}", self.input)
    }
}

impl std::error::Error for ParsePrefixError {}

/// Parse `"a.b.c.d/len"` (host bits are zeroed) or a bare `"a.b.c.d"`
/// (a `/32` host route).
///
/// ```text
/// "10.1.2.0/24".parse::<Prefix>()  // Ok(10.1.2.0/24)
/// "10.1.2.3/24".parse::<Prefix>()  // Ok(10.1.2.0/24) — host bits zeroed
/// "10.1.2.3".parse::<Prefix>()     // Ok(10.1.2.3/32)
/// ```
impl std::str::FromStr for Prefix {
    type Err = ParsePrefixError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let err = || ParsePrefixError {
            input: s.to_string(),
        };
        let (addr_part, len_part) = match s.split_once('/') {
            Some((a, l)) => (a, Some(l)),
            None => (s, None),
        };
        let octets: Vec<&str> = addr_part.split('.').collect();
        if octets.len() != 4 {
            return Err(err());
        }
        let mut addr = 0u32;
        for o in octets {
            let byte: u8 = o.parse().map_err(|_| err())?;
            addr = (addr << 8) | u32::from(byte);
        }
        let len: u8 = match len_part {
            Some(l) => l.parse().map_err(|_| err())?,
            None => 32,
        };
        Prefix::new(addr, len).ok_or_else(err)
    }
}

/// Node payload: a prefix plus its adjacency lists (`NodeData` impl).
///
/// The `Debug` impl prints only the prefix — it is used as the node label
/// by [`Graph::to_dot`], so adjacency lists would only add noise.
#[derive(Clone)]
pub struct PrefixNode {
    id: i64,
    /// The prefix this node represents.
    pub prefix: Prefix,
    parents: Vec<i64>,
    children: Vec<i64>,
}

impl PrefixNode {
    fn new(id: i64, prefix: Prefix) -> Self {
        PrefixNode {
            id,
            prefix,
            parents: Vec::new(),
            children: Vec::new(),
        }
    }
}

impl fmt::Debug for PrefixNode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.prefix)
    }
}

impl NodeData for PrefixNode {
    fn id(&self) -> i64 {
        self.id
    }
    fn set_id(&mut self, id: i64) {
        self.id = id;
    }
    fn parents(&self) -> &[i64] {
        &self.parents
    }
    fn children(&self) -> &[i64] {
        &self.children
    }
    fn add_parent(&mut self, id: i64) {
        self.parents.push(id);
    }
    fn add_child(&mut self, id: i64) {
        self.children.push(id);
    }
    fn remove_parent(&mut self, id: i64) {
        self.parents.retain(|&p| p != id);
    }
    fn remove_child(&mut self, id: i64) {
        self.children.retain(|&c| c != id);
    }
    fn clear_links(&mut self) {
        self.parents.clear();
        self.children.clear();
    }
    fn label_hash<H: std::hash::Hasher>(&self, state: &mut H) {
        use std::hash::Hash;
        self.prefix.hash(state);
    }
}

/// A routing table modeled as a prefix containment tree on `Graph<Multitree>`.
pub struct PrefixTable {
    graph: Graph<Multitree, PrefixNode>,
    /// Every prefix of the table (root included), in insertion order —
    /// used by the naive scan.
    prefixes: Vec<Prefix>,
    /// Node id per prefix.
    ids: HashMap<Prefix, i64>,
    /// Node id of the default route (root).
    root: i64,
    next_id: i64,
}

impl PrefixTable {
    /// Build the containment tree from `prefixes` (duplicates ignored).
    /// The default route `0.0.0.0/0` is always inserted as root.
    ///
    /// Prefixes are inserted by increasing mask length, so a prefix's
    /// container is always present when it is inserted; its parent is the
    /// longest already-inserted prefix containing it — unique, because two
    /// distinct prefixes of the same length are disjoint.
    pub fn build(prefixes: &[Prefix]) -> Self {
        let mut table = PrefixTable {
            graph: Graph::new(),
            prefixes: Vec::new(),
            ids: HashMap::new(),
            root: 1,
            next_id: 2,
        };
        let root = Prefix::default_route();
        table.graph.add_node(PrefixNode::new(table.root, root));
        table.prefixes.push(root);
        table.ids.insert(root, table.root);
        let mut sorted: Vec<Prefix> = prefixes
            .iter()
            .copied()
            .filter(|p| p.len > 0)
            .collect::<std::collections::HashSet<_>>()
            .into_iter()
            .collect();
        sorted.sort_by_key(|p| p.len);
        for p in sorted {
            table.insert(p);
        }
        table
    }

    /// Insert one prefix under its longest container; returns its node id
    /// (the existing id if the prefix is already present).
    ///
    /// The link is valid by construction: the parent strictly contains the
    /// child, so it can create neither a cycle nor a diamond (single parent).
    fn insert(&mut self, prefix: Prefix) -> i64 {
        if let Some(&id) = self.ids.get(&prefix) {
            return id;
        }
        let id = self.next_id;
        self.next_id += 1;
        let parent = self
            .prefixes
            .iter()
            .filter(|p| p.contains_prefix(&prefix))
            .max_by_key(|p| p.len)
            .copied()
            .unwrap_or_else(Prefix::default_route);
        let parent_id = self.ids.get(&parent).copied().unwrap_or(self.root);
        self.graph.add_node(PrefixNode::new(id, prefix));
        self.graph
            .link(parent_id, id)
            .expect("containment link is valid by construction");
        self.prefixes.push(prefix);
        self.ids.insert(prefix, id);
        id
    }

    /// Read a node by id (internal ids are always valid).
    fn node(&self, id: i64) -> &PrefixNode {
        self.graph.get(id).expect("internal node id is valid")
    }

    /// Longest prefix match by **tree descent**: from the default route,
    /// follow the unique child containing `ip` until none does.
    /// O(depth) per lookup (depth ≤ 32 for IPv4); the children of a node
    /// are pairwise disjoint, so the `find` scans few candidates.
    pub fn lpm_tree(&self, ip: u32) -> Prefix {
        let mut cur = self.root;
        loop {
            let node = self.node(cur);
            let prefix = node.prefix;
            let children = node.children().to_vec();
            let next = children
                .iter()
                .copied()
                .find(|&c| self.node(c).prefix.contains(ip));
            match next {
                Some(c) => cur = c,
                None => return prefix,
            }
        }
    }

    /// Longest prefix match by **linear scan** over every prefix. O(n).
    /// Reference implementation used to validate [`PrefixTable::lpm_tree`].
    pub fn lpm_naive(&self, ip: u32) -> Prefix {
        self.prefixes
            .iter()
            .filter(|p| p.contains(ip))
            .max_by_key(|p| p.len)
            .copied()
            .unwrap_or_else(Prefix::default_route) // the root always matches
    }

    /// Insert a `/32` host route under its longest matching prefix.
    /// Returns the node id of the host leaf (the existing id if the host
    /// route is already present).
    pub fn add_host_route(&mut self, ip: u32) -> i64 {
        let host = Prefix::new(ip, 32).expect("mask length 32 is valid");
        self.insert(host)
    }

    /// Deepest prefix covering both nodes — [`Graph::lowest_common_ancestor`]
    /// in the containment tree. With `/32` host leaves, this is the longest
    /// prefix of the table containing both hosts.
    pub fn common_cover(&self, a: i64, b: i64) -> Option<Prefix> {
        self.graph
            .lowest_common_ancestor(a, b)
            .map(|id| self.node(id).prefix)
    }

    /// The matched prefix plus all its covering aggregates, from the most
    /// specific to the default route — the chain a router would report.
    pub fn covering_chain(&self, ip: u32) -> Vec<Prefix> {
        let matched = self.lpm_tree(ip);
        let mut chain = Vec::new();
        let mut cur = self.ids.get(&matched).copied();
        while let Some(id) = cur {
            let node = self.node(id);
            chain.push(node.prefix);
            cur = node.parents().first().copied();
        }
        chain
    }

    /// Pre-order DFS listing of `(depth, prefix)` for display.
    pub fn tree_lines(&self) -> Vec<(usize, Prefix)> {
        let mut out = Vec::new();
        let mut stack = vec![(self.root, 0usize)];
        while let Some((id, depth)) = stack.pop() {
            let node = self.node(id);
            out.push((depth, node.prefix));
            let mut children = node.children().to_vec();
            children.sort_unstable_by_key(|&c| self.node(c).prefix);
            for &c in children.iter().rev() {
                stack.push((c, depth + 1));
            }
        }
        out
    }

    /// The underlying constrained graph (DOT export, invariant checks…).
    pub fn graph(&self) -> &Graph<Multitree, PrefixNode> {
        &self.graph
    }

    /// Node id of the default route (root of the tree).
    pub fn root_id(&self) -> i64 {
        self.root
    }

    /// Number of prefixes in the table (default route included).
    pub fn len(&self) -> usize {
        self.prefixes.len()
    }

    /// Whether the table holds only the default route.
    pub fn is_empty(&self) -> bool {
        self.prefixes.len() <= 1
    }

    /// All prefixes of the table, in insertion order (root first).
    pub fn prefixes(&self) -> &[Prefix] {
        &self.prefixes
    }

    /// Node id of a prefix, if present.
    pub fn id_of(&self, prefix: Prefix) -> Option<i64> {
        self.ids.get(&prefix).copied()
    }
}

/// xorshift64* PRNG (deterministic, no external dependency) — same
/// construction as the library's internal `random` module.
pub struct Rng(u64);

impl Rng {
    /// Create a PRNG from a seed. `0` is aliased to `1` (all-zero fixed
    /// point); distinct nonzero seeds map to distinct states — same
    /// remapping as the library's internal `random` module since the P0
    /// fix (MR 3 `agent/fix-p0-date-rng`): the historical `seed | 1`
    /// collided every even/odd pair (e.g. 42 and 43).
    pub fn new(seed: u64) -> Self {
        Rng(if seed == 0 { 1 } else { seed })
    }

    /// Next raw `u64`.
    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// Uniform integer in `0..n` (modulo bias acceptable for demos).
    pub fn below(&mut self, n: u64) -> u64 {
        self.next_u64() % n
    }

    /// Random IPv4 address.
    pub fn ipv4(&mut self) -> u32 {
        self.next_u64() as u32
    }
}

/// Generate `n` distinct random prefixes (excluding the default route),
/// half of them nested inside an existing prefix to create realistic
/// containment chains.
pub fn random_prefixes(rng: &mut Rng, n: usize) -> Vec<Prefix> {
    let mut out: Vec<Prefix> = Vec::with_capacity(n);
    while out.len() < n {
        let candidate = if out.is_empty() || rng.below(2) == 0 {
            let len = (rng.below(32) + 1) as u8; // 1..=32
            Prefix::new(rng.ipv4(), len)
        } else {
            let base = out[rng.below(out.len() as u64) as usize];
            let len = (base.len + 1 + rng.below(8) as u8).min(32);
            if len == base.len {
                continue; // base is already a /32
            }
            let host_bits = 32 - len;
            let random_part = if host_bits == 0 {
                0
            } else {
                rng.ipv4() & ((1u32 << host_bits) - 1)
            };
            Prefix::new(base.network | random_part, len)
        };
        if let Some(p) = candidate.filter(|p| !out.contains(p)) {
            out.push(p);
        }
    }
    out
}

/// Generate `n` query IPs against `table`: half derived from a random
/// table prefix (realistic hits at various depths), half fully random.
pub fn random_queries(rng: &mut Rng, table: &PrefixTable, n: usize) -> Vec<u32> {
    (0..n)
        .map(|_| {
            if rng.below(2) == 0 && table.len() > 1 {
                let p = table.prefixes()[rng.below(table.len() as u64) as usize];
                if p.len == 0 {
                    rng.ipv4()
                } else {
                    let host_bits = 32 - p.len;
                    p.network | (rng.ipv4() & ((1u32 << host_bits) - 1))
                }
            } else {
                rng.ipv4()
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv4Addr;

    fn p(addr: [u8; 4], len: u8) -> Prefix {
        Prefix::new(u32::from_be_bytes(addr), len).expect("valid prefix length")
    }

    #[test]
    fn subnet_anatomy() {
        let p24 = p([10, 1, 2, 0], 24);
        assert_eq!(p24.broadcast(), u32::from_be_bytes([10, 1, 2, 255]));
        assert_eq!(p24.wildcard(), u32::from_be_bytes([0, 0, 0, 255]));
        assert_eq!(p24.first_host(), u32::from_be_bytes([10, 1, 2, 1]));
        assert_eq!(p24.last_host(), u32::from_be_bytes([10, 1, 2, 254]));
        assert_eq!(p24.host_count(), 254);
        let first_three: Vec<u32> = p24.hosts().take(3).collect();
        assert_eq!(
            first_three,
            vec![
                u32::from_be_bytes([10, 1, 2, 1]),
                u32::from_be_bytes([10, 1, 2, 2]),
                u32::from_be_bytes([10, 1, 2, 3]),
            ]
        );
        // /31 point-to-point (RFC 3021): both addresses are usable
        let p31 = p([10, 1, 2, 0], 31);
        assert_eq!(p31.host_count(), 2);
        assert_eq!(p31.first_host(), p31.network);
        assert_eq!(p31.last_host(), p31.broadcast());
        // /32 host route: a single address
        let p32 = p([10, 1, 2, 7], 32);
        assert_eq!(p32.host_count(), 1);
        assert_eq!(p32.first_host(), p32.network);
        assert_eq!(p32.last_host(), p32.network);
        assert_eq!(p32.broadcast(), p32.network);
        // /0 default route
        assert_eq!(Prefix::default_route().host_count(), (1u64 << 32) - 2);
    }

    #[test]
    fn subnets_split_and_cover_parent() {
        let p24: Prefix = "10.1.2.0/24".parse().expect("valid CIDR literal");
        let parts: Vec<Prefix> = p24.subnets(26).expect("26 >= 24").collect();
        assert_eq!(parts.len(), 4);
        assert_eq!(parts[0], p([10, 1, 2, 0], 26));
        assert_eq!(parts[3], p([10, 1, 2, 192], 26));
        // every part is contained in the parent, at the requested length
        for part in &parts {
            assert!(p24.contains_prefix(part));
            assert_eq!(part.len, 26);
        }
        // same length → the prefix itself; out of range → None
        assert_eq!(
            p24.subnets(24).expect("equal len").collect::<Vec<_>>(),
            vec![p24]
        );
        assert!(p24.subnets(23).is_none());
        assert!(p24.subnets(33).is_none());
        // /32 → itself
        let h = Prefix::host(u32::from_be_bytes([10, 1, 2, 7]));
        assert_eq!(
            h.subnets(32).expect("equal len").collect::<Vec<_>>(),
            vec![h]
        );
        // larger split: /16 → 256 /24s, first and last
        let p16 = p([10, 1, 0, 0], 16);
        let parts: Vec<Prefix> = p16.subnets(24).expect("24 >= 16").collect();
        assert_eq!(parts.len(), 256);
        assert_eq!(parts[0], p([10, 1, 0, 0], 24));
        assert_eq!(parts[255], p([10, 1, 255, 0], 24));
    }

    #[test]
    fn summarize_is_smallest_covering_prefix() {
        // empty set → None; single prefix → itself
        assert_eq!(summarize(&[]), None);
        let single = p([10, 1, 2, 0], 24);
        assert_eq!(summarize(&[single]), Some(single));
        // known examples
        assert_eq!(
            summarize(&[p([10, 1, 0, 0], 16), p([10, 2, 0, 0], 16)]),
            Some(p([10, 0, 0, 0], 14))
        );
        assert_eq!(
            summarize(&[p([10, 1, 2, 10], 32), p([10, 1, 2, 11], 32),]),
            Some(p([10, 1, 2, 10], 31))
        );
        // a default route in the set forces the /0 summary
        assert_eq!(
            summarize(&[Prefix::default_route(), p([10, 1, 2, 0], 24)]),
            Some(Prefix::default_route())
        );
        // property: smallest covering prefix, on seeded random sets
        let mut rng = Rng::new(5);
        for _ in 0..50 {
            let n = 1 + rng.below(20) as usize;
            let set = random_prefixes(&mut rng, n);
            let s = summarize(&set).expect("non-empty set");
            // covers every input prefix
            for p in &set {
                assert!(s.contains_prefix(p), "{s} must contain {p}");
            }
            let min_net = set.iter().map(|p| p.network).min().expect("non-empty");
            let min_len = set.iter().map(|p| p.len).min().expect("non-empty");
            assert!(s.len <= min_len);
            // minimality: no longer prefix covers all (checking len+1
            // suffices — any longer covering prefix would have a
            // covering ancestor at len+1)
            if s.len < 32 {
                let longer = Prefix::new(min_net, s.len + 1).expect("valid len");
                assert!(
                    set.iter().any(|p| !longer.contains_prefix(p)),
                    "{s} is not minimal for {set:?}"
                );
            }
        }
    }

    #[test]
    fn parse_prefix_from_str() {
        assert_eq!("10.1.2.0/24".parse::<Prefix>(), Ok(p([10, 1, 2, 0], 24)));
        // host bits are zeroed
        assert_eq!("10.1.2.3/24".parse::<Prefix>(), Ok(p([10, 1, 2, 0], 24)));
        // a bare IP is a /32 host route
        assert_eq!("10.1.2.3".parse::<Prefix>(), Ok(p([10, 1, 2, 3], 32)));
        assert_eq!("0.0.0.0/0".parse::<Prefix>(), Ok(Prefix::default_route()));
        for bad in [
            "",
            "abc",
            "10.0.0/24",
            "10.0.0.256/24",
            "10.0.0.0/33",
            "10.0.0.0/-1",
            "10.0.0.0/24/extra",
            "10.0.0.0/",
        ] {
            assert!(bad.parse::<Prefix>().is_err(), "{bad:?} should not parse");
        }
    }

    #[test]
    fn host_constructor_is_a_32() {
        let h = Prefix::host(u32::from_be_bytes([10, 1, 2, 3]));
        assert_eq!(h, p([10, 1, 2, 3], 32));
        assert!(h.contains(u32::from_be_bytes([10, 1, 2, 3])));
        assert!(!h.contains(u32::from_be_bytes([10, 1, 2, 4])));
    }

    #[test]
    fn default_route_matches_everything() {
        let table = PrefixTable::build(&[]);
        assert!(table.is_empty());
        for ip in [0u32, 1, 0x7F00_0001, 0xFFFF_FFFF] {
            assert_eq!(table.lpm_tree(ip), Prefix::default_route());
            assert_eq!(table.lpm_naive(ip), Prefix::default_route());
        }
    }

    #[test]
    fn specific_prefix_wins_over_aggregate() {
        let table = PrefixTable::build(&[p([10, 0, 0, 0], 8), p([10, 1, 2, 0], 24)]);
        assert_eq!(
            table.lpm_tree(u32::from_be_bytes([10, 1, 2, 5])),
            p([10, 1, 2, 0], 24)
        );
        assert_eq!(
            table.lpm_tree(u32::from_be_bytes([10, 2, 0, 1])),
            p([10, 0, 0, 0], 8)
        );
        assert_eq!(
            table.lpm_naive(u32::from_be_bytes([10, 1, 2, 5])),
            table.lpm_tree(u32::from_be_bytes([10, 1, 2, 5]))
        );
    }

    #[test]
    fn host_route_wins_and_common_cover_uses_lca() {
        let mut table = PrefixTable::build(&[p([10, 0, 0, 0], 8), p([10, 1, 0, 0], 16)]);
        let web1 = table.add_host_route(u32::from_be_bytes([10, 1, 2, 1]));
        let web2 = table.add_host_route(u32::from_be_bytes([10, 1, 2, 2]));
        let lyon = table.add_host_route(u32::from_be_bytes([10, 2, 0, 1]));
        // the /32 host route is the LPM for its own address
        assert_eq!(table.lpm_tree(u32::from_be_bytes([10, 1, 2, 1])).len, 32);
        // LCA of two hosts under the same /16 → the /16
        assert_eq!(table.common_cover(web1, web2), Some(p([10, 1, 0, 0], 16)));
        // LCA across sites → the /8 aggregate
        assert_eq!(table.common_cover(web1, lyon), Some(p([10, 0, 0, 0], 8)));
    }

    #[test]
    fn tree_is_a_valid_multitree() {
        let mut rng = Rng::new(42);
        let table = PrefixTable::build(&random_prefixes(&mut rng, 200));
        assert!(table.graph().check_invariants().is_empty());
        // strict tree: every non-root node has exactly one parent
        for id in table.graph().all_ids() {
            let parents = table.node(id).parents();
            if id != table.root_id() {
                assert_eq!(parents.len(), 1, "node {id} must have one parent");
            } else {
                assert!(parents.is_empty(), "root must have no parent");
            }
        }
    }

    #[test]
    fn build_is_order_independent() {
        let mut rng = Rng::new(7);
        let prefixes = random_prefixes(&mut rng, 100);
        let a = PrefixTable::build(&prefixes);
        let mut reversed = prefixes.clone();
        reversed.reverse();
        let b = PrefixTable::build(&reversed);
        let mut rng = Rng::new(99);
        for ip in random_queries(&mut rng, &a, 1000) {
            assert_eq!(a.lpm_tree(ip), b.lpm_tree(ip), "mismatch for {ip}");
        }
    }

    #[test]
    fn lpm_tree_matches_naive_on_random_tables() {
        for (n_prefixes, n_queries, seed) in
            [(50usize, 2000usize, 1u64), (500, 5000, 2), (2000, 5000, 3)]
        {
            let mut rng = Rng::new(seed);
            let table = PrefixTable::build(&random_prefixes(&mut rng, n_prefixes));
            for ip in random_queries(&mut rng, &table, n_queries) {
                assert_eq!(
                    table.lpm_tree(ip),
                    table.lpm_naive(ip),
                    "mismatch for {} (table of {n_prefixes} prefixes, seed {seed})",
                    Ipv4Addr::from(ip)
                );
            }
        }
    }
}
