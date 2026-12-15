// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::{Edge, EdgePath, Graph};
use std::collections::VecDeque;

pub(super) fn incoming(edges: &[Vec<Edge>]) -> Vec<Vec<(usize, usize)>> {
    let mut reverse = vec![Vec::new(); edges.len()];
    for (from, list) in edges.iter().enumerate() {
        for (index, edge) in list.iter().enumerate() {
            reverse[edge.to].push((from, index));
        }
    }
    reverse
}

// Iterative Kosaraju. A reverse traversal records a real forward path back to
// its root, so each component yields one witness without enumerating cycles.
pub(super) fn cycles(graph: &[Vec<Edge>], reverse: &[Vec<(usize, usize)>]) -> Vec<EdgePath> {
    let n = graph.len();

    let mut seen = vec![false; n];
    let mut order = Vec::with_capacity(n);
    let mut stack = Vec::new();
    for start in 0..n {
        if seen[start] {
            continue;
        }
        seen[start] = true;
        stack.push((start, 0));
        while let Some((u, i)) = stack.pop() {
            if let Some(edge) = graph[u].get(i) {
                stack.push((u, i + 1));
                if !seen[edge.to] {
                    seen[edge.to] = true;
                    stack.push((edge.to, 0));
                }
            } else {
                order.push(u)
            }
        }
    }
    let mut component = vec![usize::MAX; n];
    let mut back = vec![0; n];
    let mut result = Vec::new();
    for root in order.into_iter().rev() {
        if component[root] != usize::MAX {
            continue;
        }
        component[root] = root;
        let mut pending = vec![root];
        while let Some(v) = pending.pop() {
            for &(u, i) in &reverse[v] {
                if component[u] == usize::MAX {
                    component[u] = root;
                    back[u] = i;
                    pending.push(u);
                }
            }
        }
        if let Some(i) = graph[root].iter().position(|e| component[e.to] == root) {
            let mut path = vec![(root, i)];
            let mut v = graph[root][i].to;
            while v != root {
                path.push((v, back[v]));
                v = graph[v][back[v]].to;
            }
            result.push(path);
        }
    }
    result
}

impl Graph {
    pub(crate) fn reached(&self, roots: &[usize], reverse: bool) -> Vec<bool> {
        let mut seen = vec![false; self.edges.len()];
        let mut queue = VecDeque::new();
        for &root in roots {
            seen[root] = true;
            queue.push_back(root);
        }
        while let Some(node) = queue.pop_front() {
            let mut visit = |next: usize| {
                if !seen[next] {
                    seen[next] = true;
                    queue.push_back(next);
                }
            };
            if reverse {
                for &(from, _) in &self.incoming[node] {
                    visit(from)
                }
            } else {
                for edge in &self.edges[node] {
                    visit(edge.to)
                }
            }
        }
        seen
    }

    // Remove leaves first. Pick the earliest declared edge on equal-length paths.
    pub(crate) fn longest(&self) -> &EdgePath {
        self.longest.get_or_init(|| {
            let mut remaining = self.edges.iter().map(Vec::len).collect::<Vec<_>>();
            let mut queue = (0..remaining.len())
                .filter(|&u| remaining[u] == 0)
                .collect::<VecDeque<_>>();
            let mut depth = vec![0usize; remaining.len()];
            while let Some(u) = queue.pop_front() {
                for &(parent, _) in &self.incoming[u] {
                    depth[parent] = depth[parent].max(depth[u] + 1);
                    remaining[parent] -= 1;
                    if remaining[parent] == 0 {
                        queue.push_back(parent);
                    }
                }
            }
            let Some(mut node) = (0..depth.len()).max_by_key(|&u| (depth[u], std::cmp::Reverse(u)))
            else {
                return vec![];
            };
            let mut path = Vec::with_capacity(depth[node]);
            while depth[node] > 0 {
                let index = self.edges[node]
                    .iter()
                    .position(|edge| depth[edge.to] + 1 == depth[node])
                    .expect("depth has a successor");
                path.push((node, index));
                node = self.edges[node][index].to;
            }
            path
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deep_chain_and_shared_leaves_are_acyclic() {
        let edge = |to| Edge {
            to,
            field: String::new(),
        };
        let mut graph: Vec<_> = (1..100_000).map(|to| vec![edge(to)]).collect();
        graph.push(Vec::new());
        graph[0].extend([edge(2), edge(2)]);
        let chain = Graph {
            incoming: incoming(&graph),
            edges: graph,
            labels: vec![],
            targets: Default::default(),
            complete: true,
            cycles: Default::default(),
            longest: Default::default(),
        };
        assert!(chain.cycles().is_empty());
        assert_eq!(chain.longest().len(), 99_999);
        assert!(chain.reached(&[99_999], true).iter().all(|&v| v));
        let mut graph = chain.edges;
        graph[99999].push(edge(99999));
        assert_eq!(cycles(&graph, &incoming(&graph)), vec![vec![(99999, 0)]]);
    }

    #[test]
    fn witnesses_follow_edges_in_each_component() {
        let graph = [vec![2], vec![0], vec![1, 3], vec![3]].map(|row| {
            row.into_iter()
                .map(|to| Edge {
                    to,
                    field: String::new(),
                })
                .collect()
        });
        let paths = cycles(&graph, &incoming(&graph));
        assert_eq!(paths.len(), 2);
        for path in paths {
            for (idx, &(u, i)) in path.iter().enumerate() {
                assert_eq!(graph[u][i].to, path[(idx + 1) % path.len()].0);
            }
        }
    }
}
