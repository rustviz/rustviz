//! A name can be full on two arrivals which disagree about whether
//! a move preceded the replacement. A question about the past does
//! not require additional copies of their identical continuation.
use super::*;
use history::Mode;
type Token = (usize, usize);

#[derive(Clone, Default)]
pub(super) struct Earlier {
    carries: BTreeSet<Slot>,
    routes: Vec<Route>,
}

#[derive(Clone)]
struct Route {
    entry: usize,
    to: Option<usize>,
    moves: BTreeMap<Token, Id>,
}

impl Earlier {
    pub(super) fn new<'a>(
        f: &Function,
        paths: impl Iterator<Item = (usize, Option<usize>, &'a History)>,
    ) -> Self {
        let carries = f
            .bindings
            .iter()
            .enumerate()
            .filter_map(|(i, b)| (b.scope == f.body.block).then_some(i))
            .collect();
        let routes = paths
            .map(|(entry, to, h)| {
                let moves = h
                    .events
                    .iter()
                    .enumerate()
                    .skip(h.first())
                    .filter_map(|(i, e)| match e.action {
                        Action::Read {
                            source,
                            mode: Mode::Move,
                            ..
                        } => Some((source.token.bounds(), i)),
                        _ => None,
                    })
                    .collect();
                Route { entry, to, moves }
            })
            .collect();
        Self { carries, routes }
    }

    // On which of these visits is some cited move unavoidable?
    // Find entries still reachable when no such move is allowed.
    pub(super) fn moved(
        &self,
        slot: Slot,
        arrivals: Ways,
        sites: &BTreeSet<Token>,
        before: impl Fn(usize, Id) -> bool,
    ) -> Ways {
        let persists = self.carries.contains(&slot);
        let mut paid = 0;
        let mut edges = BTreeMap::<usize, Vec<usize>>::new();
        for (i, r) in self.routes.iter().enumerate() {
            let mut any = false;
            for token in sites {
                if let Some(&k) = r.moves.get(token) {
                    any = true;
                    if arrivals & (1 << i) != 0 && before(i, k) {
                        paid |= 1 << i;
                    }
                }
            }
            if persists && !any {
                if let Some(to) = r.to {
                    edges.entry(r.entry).or_default().push(to);
                }
            }
        }
        if persists {
            let mut without = BTreeSet::from([0]);
            let mut todo = vec![0];
            while let Some(entry) = todo.pop() {
                for &to in edges.get(&entry).into_iter().flatten() {
                    if without.insert(to) {
                        todo.push(to);
                    }
                }
            }
            for (i, r) in self.routes.iter().enumerate() {
                if !without.contains(&r.entry) {
                    paid |= 1 << i;
                }
            }
        }
        paid & arrivals
    }
}
