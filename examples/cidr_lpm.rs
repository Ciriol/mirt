//! Longest prefix match (LPM) on a CIDR prefix tree — IP network analysis
//! demo for mirt-core.
//!
//! A routing table is modeled as a **prefix containment tree** on
//! `Graph<Multitree>` (see `demos/cidr.rs`): each prefix's parent is the
//! longest prefix containing it, and the default route `0.0.0.0/0` is the
//! root. Lookup then descends the tree — O(depth), depth ≤ 32 — instead of
//! scanning every prefix — O(n). With `/32` host routes as leaves,
//! `lowest_common_ancestor` gives the deepest prefix covering two hosts.
//!
//! Usage:
//! ```text
//! cargo run --example cidr_lpm                    # demo + correctness check
//! cargo run --release --example cidr_lpm -- --bench 100000
//! cargo run --example cidr_lpm -- --dot tree.dot  # DOT export of the tree
//! ```

#![allow(clippy::unwrap_used, clippy::expect_used)] // examples are allowed to unwrap/expect (F7, MR-4)

mod demos;

use demos::cidr::{Prefix, PrefixTable, Rng, random_prefixes, random_queries, summarize};
use std::net::Ipv4Addr;
use std::time::Instant;

/// Shorthand: prefix from octets + mask length.
fn p(addr: [u8; 4], len: u8) -> Prefix {
    Prefix::new(u32::from_be_bytes(addr), len).expect("valid prefix length")
}

/// A small enterprise RIB: RFC1918 aggregates, per-site prefixes, a DMZ,
/// documentation ranges (TEST-NET-2/3) and a few `/32` host routes.
/// Prefixes are written as CIDR literals and parsed with `FromStr`.
fn synthetic_table() -> PrefixTable {
    let prefixes = [
        "10.0.0.0/8",      // corp aggregate (RFC1918)
        "10.1.0.0/16",     // site Paris
        "10.1.2.0/24",     // Paris DMZ
        "10.1.2.128/25",   // DMZ servers
        "10.2.0.0/16",     // site Lyon
        "172.16.0.0/12",   // RFC1918
        "192.168.0.0/16",  // legacy (RFC1918)
        "203.0.113.0/24",  // TEST-NET-3 (documentation)
        "198.51.100.0/24", // TEST-NET-2 (documentation)
    ];
    let mut table = PrefixTable::build(&prefixes.map(|s| s.parse().expect("valid CIDR literal")));
    for ip in ["10.1.2.10", "10.1.2.11", "10.2.0.5", "203.0.113.7"] {
        let addr: Ipv4Addr = ip.parse().expect("valid IPv4 literal");
        table.add_host_route(u32::from(addr));
    }
    table
}

fn print_tree(table: &PrefixTable) {
    println!("== Prefix containment tree ({} prefixes) ==", table.len());
    for (depth, prefix) in table.tree_lines() {
        println!("{}{}", "  ".repeat(depth), prefix);
    }
    println!();
}

fn print_subnet_helpers() {
    println!("== Subnet helpers (anatomy + splitting) ==");
    let dmz: Prefix = "10.1.2.0/24".parse().expect("valid CIDR literal");
    println!(
        "{} : network {} · broadcast {} · usable hosts {}-{} ({}) · wildcard {}",
        dmz,
        Ipv4Addr::from(dmz.network),
        Ipv4Addr::from(dmz.broadcast()),
        Ipv4Addr::from(dmz.first_host()),
        Ipv4Addr::from(dmz.last_host()),
        dmz.host_count(),
        Ipv4Addr::from(dmz.wildcard())
    );
    let parts: Vec<String> = dmz
        .subnets(26)
        .expect("26 >= 24")
        .map(|p| p.to_string())
        .collect();
    println!("split {} into /26 : {}", dmz, parts.join(", "));
    // summary route: smallest prefix covering a set of prefixes
    let webs = ["10.1.2.10/32", "10.1.2.11/32"].map(|s| s.parse().expect("valid CIDR literal"));
    let sites = ["10.1.0.0/16", "10.2.0.0/16"].map(|s| s.parse().expect("valid CIDR literal"));
    for (label, set) in [
        ("web1 + web2", &webs[..]),
        ("site Paris + site Lyon", &sites[..]),
    ] {
        match summarize(set) {
            Some(s) => println!("summary route of {label} : {s}"),
            None => println!("summary route of {label} : none (empty set)"),
        }
    }
    println!();
}

fn print_lookups(table: &PrefixTable) {
    println!("== Longest prefix match (tree descent) ==");
    for ip in [
        [10, 1, 2, 130],  // DMZ servers /25
        [10, 1, 2, 10],   // web1 host route /32
        [10, 1, 2, 5],    // DMZ /24
        [10, 2, 3, 4],    // Lyon /16
        [192, 168, 1, 1], // legacy /16
        [203, 0, 113, 7], // public host route /32
        [8, 8, 8, 8],     // default route
    ] {
        let ip = u32::from_be_bytes(ip);
        let chain = table.covering_chain(ip);
        let via = chain
            .iter()
            .map(|p| p.to_string())
            .collect::<Vec<_>>()
            .join(" <- ");
        println!(
            "{:<15} -> {:<15} (via {})",
            Ipv4Addr::from(ip),
            chain[0],
            via
        );
    }
    println!();
}

fn print_common_cover(table: &PrefixTable) {
    println!("== Deepest common covering prefix (LCA of host routes) ==");
    for (a, b, label) in [
        ([10, 1, 2, 10], [10, 1, 2, 11], "web1 & web2"),
        ([10, 1, 2, 10], [10, 2, 0, 5], "web1 & lyon-gw"),
        ([10, 1, 2, 10], [203, 0, 113, 7], "web1 & public host"),
    ] {
        let (ia, ib) = (u32::from_be_bytes(a), u32::from_be_bytes(b));
        let cover = match (table.id_of(p(a, 32)), table.id_of(p(b, 32))) {
            (Some(ida), Some(idb)) => table.common_cover(ida, idb),
            _ => None,
        };
        println!(
            "{:<18} {} & {} -> {}",
            label,
            Ipv4Addr::from(ia),
            Ipv4Addr::from(ib),
            cover
                .map(|c| c.to_string())
                .unwrap_or_else(|| "none".to_string())
        );
    }
    println!();
}

fn check_correctness() -> PrefixTable {
    println!("== Correctness: tree descent vs naive scan ==");
    let mut rng = Rng::new(42);
    let table = PrefixTable::build(&random_prefixes(&mut rng, 1000));
    let queries = random_queries(&mut rng, &table, 20_000);
    let mismatches = queries
        .iter()
        .filter(|&&ip| table.lpm_tree(ip) != table.lpm_naive(ip))
        .count();
    println!(
        "{}/{} lookups identical ({} random prefixes, seed 42)",
        queries.len() - mismatches,
        queries.len(),
        table.len()
    );
    println!();
    table
}

fn bench(table: &PrefixTable, n_queries: usize) {
    println!(
        "== Bench: {} lookups, tree descent vs naive scan ==",
        n_queries
    );
    println!("(run with --release for meaningful timings)");
    let mut rng = Rng::new(7);
    let queries = random_queries(&mut rng, table, n_queries);

    let start = Instant::now();
    let mut sink = 0u64;
    for &ip in &queries {
        sink = sink.wrapping_add(table.lpm_tree(ip).len as u64);
    }
    let tree_time = start.elapsed();

    let start = Instant::now();
    for &ip in &queries {
        sink = sink.wrapping_add(table.lpm_naive(ip).len as u64);
    }
    let naive_time = start.elapsed();
    std::hint::black_box(sink);

    let per_lookup = |t: std::time::Duration| t.as_secs_f64() * 1e9 / queries.len() as f64;
    println!("tree descent : {:>10.1} ns/lookup", per_lookup(tree_time));
    println!("naive scan   : {:>10.1} ns/lookup", per_lookup(naive_time));
    println!(
        "speedup      : {:>10.1}x (table of {} prefixes)",
        naive_time.as_secs_f64() / tree_time.as_secs_f64(),
        table.len()
    );
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut bench_n: Option<usize> = None;
    let mut dot_path: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--bench" => {
                bench_n = args.get(i + 1).and_then(|v| v.parse().ok());
                i += 2;
            }
            "--dot" => {
                dot_path = args.get(i + 1).cloned();
                i += 2;
            }
            other => {
                eprintln!("unknown argument: {other}");
                eprintln!("usage: cidr_lpm [--bench N] [--dot FILE]");
                std::process::exit(2);
            }
        }
    }

    let table = synthetic_table();
    print_tree(&table);
    print_subnet_helpers();
    print_lookups(&table);
    print_common_cover(&table);
    let big = check_correctness();

    if let Some(n) = bench_n {
        bench(&big, n);
    }
    if let Some(path) = dot_path {
        std::fs::write(&path, table.graph().to_dot()).expect("write DOT file");
        println!("DOT export written to {path}");
    }
}
