//! Which things depend on each other, and in which order they can be looked at.

/// Puts the nodes of a graph into groups, each one after those it depends on. Nodes that depend
/// on each other share a group, and every other one is alone.
///
/// This is Tarjan's algorithm without recursion, because a hostile file can hold a chain of any
/// length.
pub(crate) fn groups(edges: &[Vec<usize>]) -> Vec<Vec<usize>> {
    const UNSEEN: usize = usize::MAX;

    let mut found = Vec::new();
    let mut order = vec![UNSEEN; edges.len()];
    let mut lowest = vec![0; edges.len()];
    let mut waiting = vec![false; edges.len()];
    let mut stack = Vec::new();
    let mut count = 0;

    for root in 0..edges.len() {
        if order[root] != UNSEEN {
            continue;
        }

        let mut path = vec![(root, 0)];

        while let Some((node, next)) = path.last_mut() {
            let node = *node;

            if *next == 0 {
                order[node] = count;
                lowest[node] = count;
                waiting[node] = true;
                stack.push(node);
                count += 1;
            }

            if let Some(&target) = edges[node].get(*next) {
                *next += 1;

                if order[target] == UNSEEN {
                    path.push((target, 0));
                } else if waiting[target] {
                    lowest[node] = lowest[node].min(order[target]);
                }

                continue;
            }

            path.pop();

            if let Some((parent, _)) = path.last() {
                lowest[*parent] = lowest[*parent].min(lowest[node]);
            }

            if lowest[node] == order[node] {
                let start = stack.iter().rposition(|other| *other == node).unwrap_or(0);
                let mut group = stack.split_off(start);

                for member in &group {
                    waiting[*member] = false;
                }

                group.sort_unstable();
                found.push(group);
            }
        }
    }

    found
}

/// Whether a group holds a cycle: several nodes, or one that depends on itself.
pub(crate) fn is_cycle(group: &[usize], edges: &[Vec<usize>]) -> bool {
    group.len() > 1 || edges[group[0]].contains(&group[0])
}

/// One way around a cycle, from the first node of its group.
pub(crate) fn way_around(group: &[usize], edges: &[Vec<usize>]) -> Vec<usize> {
    // The shortest way back to the start, so the message names no detour.
    let start = group[0];
    let mut came_from = std::collections::HashMap::new();
    let mut queue = std::collections::VecDeque::from([start]);

    while let Some(node) = queue.pop_front() {
        for &target in &edges[node] {
            if target == start {
                let mut way = vec![node];

                while let Some(&earlier) = way.last().and_then(|last| came_from.get(last)) {
                    way.push(earlier);
                }

                way.reverse();

                return way;
            }

            if group.binary_search(&target).is_ok() && !came_from.contains_key(&target) {
                came_from.insert(target, node);
                queue.push_back(target);
            }
        }
    }

    vec![start]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_others_depend_on_comes_first() {
        let edges = [vec![1, 2], vec![2], vec![], vec![0]];

        assert_eq!(groups(&edges), [vec![2], vec![1], vec![0], vec![3]]);
    }

    #[test]
    fn a_cycle_is_one_group_and_shows_its_shortest_way() {
        let edges = [vec![1], vec![2, 3], vec![0], vec![2], vec![4]];
        let found = groups(&edges);

        assert_eq!(found, [vec![0, 1, 2, 3], vec![4]]);
        assert!(found.iter().all(|group| is_cycle(group, &edges)));
        assert_eq!(way_around(&found[0], &edges), [0, 1, 2]);
        assert_eq!(way_around(&found[1], &edges), [4]);
    }

    #[test]
    fn a_long_chain_needs_no_deep_stack() {
        let length = 200_000;
        let edges: Vec<_> = (1..=length).map(|next| vec![next % length]).collect();

        assert_eq!(groups(&edges).len(), 1);
        assert_eq!(way_around(&groups(&edges)[0], &edges).len(), length);
    }
}
