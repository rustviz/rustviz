//! A drawn visit starts at one cut and ends on the first stop. A
//! conflicting boundary, a restart, or leaving the chosen arm cancels
//! that visit. An infinite walk alone cannot witness a stroke.
use super::*;

type Graph = BTreeMap<Location, Vec<Location>>;

fn cyclic(graph: &Graph, points: &BTreeSet<Location>) -> bool {
    let mut degree: BTreeMap<_, usize> = points.iter().map(|&p| (p, 0)).collect();
    for p in points {
        for z in &graph[p] {
            if let Some(d) = degree.get_mut(z) {
                *d += 1
            }
        }
    }
    let mut open: Vec<_> = degree
        .iter()
        .filter_map(|(&p, &n)| (n == 0).then_some(p))
        .collect();
    let mut left = points.len();
    while let Some(p) = open.pop() {
        left -= 1;
        for z in &graph[&p] {
            if let Some(d) = degree.get_mut(z) {
                *d -= 1;
                if *d == 0 {
                    open.push(*z)
                }
            }
        }
    }
    left != 0
}

impl Compiler<'_, '_> {
    // Compute the least fixed point of forward reachability up to a
    // boundary, then backward reachability from the required stop.
    // Keep imaginary edges for restrictions. The permission meet uses
    // rustc's global dataflow fixed points at *every* retained point,
    // including all revisits and all incoming states at a merge.
    pub(super) fn interval(
        &self,
        from: Cut,
        start: Location,
        stop: Location,
        avoid: &[Cut],
        arms: &[Vec<(Location, Location, bool)>],
    ) -> Option<(BTreeSet<Location>, SpanProof)> {
        let mut blocked = BTreeSet::new();
        let mut edges = BTreeSet::new();
        for &cut in avoid {
            match cut {
                Cut::OnEdge(a, b) => {
                    edges.insert((a, b));
                }
                Cut::Before(x) => {
                    blocked.insert(x);
                }
                Cut::At(x) | Cut::AfterNormal(x) if x != stop => {
                    blocked.insert(x);
                }
                _ => {}
            }
        }
        if blocked.contains(&start) || blocked.contains(&stop) {
            return None;
        }
        match from {
            Cut::OnEdge(a, b) if edges.contains(&(a, b)) => return None,
            Cut::AfterNormal(a) if edges.contains(&(a, start)) => return None,
            _ => {}
        }
        let mut marked = BTreeMap::<_, (u64, u64)>::new();
        if arms.len() > 32 {
            return None;
        }
        for (i, group) in arms.iter().enumerate() {
            for &(a, b, chosen) in group {
                if !self.next.get(&a).is_some_and(|v| v.contains(&b)) {
                    continue;
                }
                let (yes, no) = marked.entry((a, b)).or_default();
                if chosen {
                    *yes |= 1 << i
                } else {
                    *no |= 1 << i
                }
                if *yes & *no != 0 {
                    return None;
                }
            }
        }
        let mut todo = vec![start];
        let mut forward = Graph::new();
        let mut back = Graph::new();
        let mut filtered = false;
        while let Some(p) = todo.pop() {
            if forward.contains_key(&p) {
                continue;
            }
            if forward.len() >= 8192 {
                return None;
            }
            let successors = forward.entry(p).or_default();
            if p == stop {
                continue;
            }
            for &z in self.next.get(&p)? {
                let restart = match from {
                    Cut::Before(x) => z == x,
                    Cut::AfterNormal(x) => p == x,
                    Cut::OnEdge(a, b) => (p, z) == (a, b),
                    Cut::At(_) => return None,
                };
                if restart
                    || blocked.contains(&z)
                    || edges.contains(&(p, z))
                    || marked.get(&(p, z)).is_some_and(|&(_, no)| no != 0)
                {
                    filtered = true;
                    continue;
                }
                successors.push(z);
                back.entry(z).or_default().push(p);
                todo.push(z);
            }
        }
        if !forward.contains_key(&stop) {
            return None;
        }
        let mut run = BTreeSet::new();
        todo.push(stop);
        while let Some(p) = todo.pop() {
            if run.insert(p) {
                if let Some(pred) = back.get(&p) {
                    todo.extend(pred);
                }
            }
        }
        filtered |= run.len() != forward.len();
        if !run.contains(&start)
            || !self.witness_visit(from, start, stop, &forward, &marked, arms.len())
        {
            return None;
        }
        let proof = SpanProof {
            samples: run.len(),
            filtered,
            cyclic: cyclic(&forward, &run),
        };
        Some((run, proof))
    }

    // At least one real route must commit all arm choices and finish
    // the selected visit. Before the start we can defer selection until
    // a later iteration. Once selected, use only the interval edges.
    fn witness_visit(
        &self,
        from: Cut,
        start: Location,
        stop: Location,
        graph: &Graph,
        marked: &BTreeMap<(Location, Location), (u64, u64)>,
        groups: usize,
    ) -> bool {
        let mut todo = if groups == 0 {
            vec![(start, 0u64, true)]
        } else {
            vec![(START_BLOCK.start_location(), 0u64, false)]
        };
        let mut seen = BTreeSet::new();
        while let Some((p, bits, inside)) = todo.pop() {
            if seen.len() >= 8192 {
                return false;
            }
            if !seen.insert((p, bits, inside)) {
                continue;
            }
            if inside && p == stop {
                if bits == (1 << groups) - 1 {
                    return true;
                }
                continue;
            }
            if !inside && from == Cut::Before(p) {
                todo.push((p, bits, true))
            }
            for &z in if inside { &graph[&p] } else { &self.next[&p] } {
                if !self.real_edge(p, z) {
                    continue;
                }
                let (yes, no) = marked.get(&(p, z)).copied().unwrap_or_default();
                let mask = (bits | yes) & !no;
                if !inside
                    && z == start
                    && (from == Cut::AfterNormal(p) || from == Cut::OnEdge(p, z))
                {
                    todo.push((z, mask, true));
                }
                todo.push((z, mask, inside));
            }
        }
        false
    }
}
