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
    /// Create a PRNG from a seed (`0` is remapped to avoid the all-zero
    /// fixed point).
    pub fn new(seed: u64) -> Self {
        Rng(seed | 1)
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
