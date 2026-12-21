#!/usr/bin/env python3
"""Python mirror of the cross-library benchmark harness (examples/crosslib).

Drives rustworkx and networkx on the SAME graph and workloads as the Rust
binary (main.rs) so timings are comparable. See README.md / README.fr.md.

Usage:
    python3 rx_nx.py emit-edges > edges.txt          # same generator as Rust
    python3 rx_nx.py rustworkx build30 edges.txt
    python3 rx_nx.py networkx dij30 edges.txt

Libraries: rustworkx | networkx
Modes: emit-edges | build30 | build30_rev | fair30 | lp30 | dij30 | rm30
Edges file: 3rd arg, or $DAGBENCH_EDGES, or ./edges.txt
Density for emit-edges: $DAGBENCH_P (default 0.003)

Every mode prints a functional checksum on stdout: checksums must match the
Rust binary and the other Python library for a given graph.
"""

import os
import resource
import sys

MASK = (1 << 64) - 1
N = 1000
SEED = 42


class Xorshift64:
    """Exact mirror of the Rust generator in main.rs."""

    def __init__(self, seed):
        self.s = seed & MASK

    def next(self):
        x = self.s
        x ^= (x << 13) & MASK
        x ^= x >> 7
        x ^= (x << 17) & MASK
        self.s = x & MASK
        return self.s

    def next_f64(self):
        return (self.next() >> 11) / float(1 << 53)


def density():
    return float(os.environ.get("DAGBENCH_P", "0.003"))


def generate_edges():
    rng = Xorshift64(SEED)
    p = density()
    out = []
    for i in range(N):
        for j in range(i + 1, N):
            if rng.next_f64() < p:
                w = 1 + rng.next() % 100
                out.append((i, j, w))
    return out


def edges_path(arg):
    return arg or os.environ.get("DAGBENCH_EDGES") or "edges.txt"


def load_edges(path):
    out = []
    with open(path) as f:
        for line in f:
            line = line.strip()
            if line:
                a, b, w = line.split()
                out.append((int(a), int(b), int(w)))
    return out


def peak_rss_kib():
    return resource.getrusage(resource.RUSAGE_SELF).ru_maxrss


def build_rx(es):
    import rustworkx as rx

    g = rx.PyDiGraph()
    g.add_nodes_from(range(N))
    g.extend_from_weighted_edge_list([(a, b, w) for (a, b, w) in es])
    return g


def build_nx(es):
    import networkx as nx

    g = nx.DiGraph()
    g.add_nodes_from(range(N))
    g.add_edges_from([(a, b, {"weight": w}) for (a, b, w) in es])
    return g


def main():
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    first = sys.argv[1]

    if first == "emit-edges":
        es = generate_edges()
        for a, b, w in es:
            print(f"{a} {b} {w}")
        print(f"emitted {len(es)} edges (n={N}, p={density()})", file=sys.stderr)
        return

    if len(sys.argv) < 3:
        sys.exit(__doc__)
    lib, mode = first, sys.argv[2]
    path_arg = sys.argv[3] if len(sys.argv) > 3 else None

    path = edges_path(path_arg)
    es = load_edges(path)
    print(f"graph: n={N} edges={len(es)} file={path}", file=sys.stderr)
    reversed_es = list(reversed(es))

    if lib == "rustworkx":
        import rustworkx as rx

        if mode in ("build30", "build30_rev"):
            edges = reversed_es if mode == "build30_rev" else es
            last = 0
            for _ in range(30):
                g = build_rx(edges)
                last = g.num_nodes()
            print(f"checksum nodes={last}")
        elif mode == "fair30":
            checksum = 0
            for _ in range(30):
                g = build_rx(es)
                order = rx.topological_sort(g)
                export = str(g.weighted_edge_list())
                checksum = len(order) + len(export)
            print(f"checksum topo+export={checksum}")
        elif mode == "lp30":
            # build ONCE, then 30 reps of the query
            g = build_rx(es)
            checksum = ""
            for _ in range(30):
                res = rx.dag_longest_path(g, weight_fn=lambda *_args: 1)
                path = res[0] if isinstance(res, tuple) else res
                checksum = f"len={len(path)}"
            print(f"checksum lp {checksum}")
        elif mode == "dij30":
            g = build_rx(es)
            checksum = ""
            for _ in range(30):
                dist = rx.digraph_dijkstra_shortest_path_lengths(
                    g, 0, edge_cost_fn=lambda e: e
                )
                vals = list(dist.values())
                # rustworkx excludes the source node from the mapping
                # (mirt/petgraph/networkx include it with dist 0)
                reachable = len([v for v in vals if v is not None]) + 1
                distsum = int(sum(v for v in vals if v is not None))
                checksum = f"reachable={reachable} distsum={distsum}"
            print(f"checksum dij {checksum}")
        elif mode == "rm30":
            g = build_rx(es)
            last = 0
            for _ in range(30):
                c = g.copy()
                for i in range(N - 1, 899, -1):
                    c.remove_node(i)
                last = c.num_nodes()
            print(f"checksum rm nodes={last}")
        else:
            sys.exit(f"unknown mode {mode} for rustworkx")
    elif lib == "networkx":
        import networkx as nx

        if mode in ("build30", "build30_rev"):
            edges = reversed_es if mode == "build30_rev" else es
            last = 0
            for _ in range(30):
                g = build_nx(edges)
                last = g.number_of_nodes()
            print(f"checksum nodes={last}")
        elif mode == "fair30":
            checksum = 0
            for _ in range(30):
                g = build_nx(es)
                order = list(nx.topological_sort(g))
                export = str(list(g.edges(data=True)))
                checksum = len(order) + len(export)
            print(f"checksum topo+export={checksum}")
        elif mode == "lp30":
            g = build_nx(es)
            checksum = ""
            for _ in range(30):
                path = nx.dag_longest_path(g, weight=None)  # unit costs
                checksum = f"len={len(path)}"
            print(f"checksum lp {checksum}")
        elif mode == "dij30":
            g = build_nx(es)
            checksum = ""
            for _ in range(30):
                dist = nx.single_source_dijkstra_path_length(g, 0)
                checksum = f"reachable={len(dist)} distsum={int(sum(dist.values()))}"
            print(f"checksum dij {checksum}")
        elif mode == "rm30":
            g = build_nx(es)
            last = 0
            for _ in range(30):
                c = g.copy()
                c.remove_nodes_from(range(900, N))
                last = c.number_of_nodes()
            print(f"checksum rm nodes={last}")
        else:
            sys.exit(f"unknown mode {mode} for networkx")
    else:
        sys.exit(f"unknown lib {lib}")

    print(f"rss_kib={peak_rss_kib()}", file=sys.stderr)


if __name__ == "__main__":
    main()
