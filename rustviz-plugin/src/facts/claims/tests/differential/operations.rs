//! Complete finite paths are sufficient to test both directions of
//! naming, and to compare each cell of a common refinement.
use super::*;
pub(super) fn naming(
    s: &Support,
    g: &Graph,
    paths: &[Path],
    events: &[Location],
    guards: &[Guard],
    prefix: bool,
    complement: bool,
) {
    let mut positive = false;
    let mut safe = true;
    let mut exact = true;
    for p in paths {
        let hit = p.steps.iter().any(|x| events.contains(&x.0));
        let j = verify(g, p, 0, 0, s, hit);
        let names = guards.iter().all(|x| s.atoms[j].guards.contains(x));
        positive |= names && hit;
        exact &= names == hit;
        // Only a conflicting, actually evaluated decision can rule out
        // a path. A missing condition cannot justify a prefix.
        let conflict = guards.iter().any(|x| match x {
            Guard::Edge { at, value, .. } => {
                s.atoms[j].guards.iter().any(|y| matches!(y,Guard::Edge{at:l,value:v,..} if at==l && v!=value))
            }
            _ => false,
        });
        safe &= hit || conflict;
        if prefix && guards.iter().all(|&x| p.matches(g, 0, x)) {
            assert!(hit, "false prefix")
        }
    }
    assert_eq!(prefix, safe && positive, "prefix");
    assert_eq!(complement, positive && safe && exact, "complement");
}
pub(super) fn audit(f: &BodyFacts, g: &Graph, paths: &[Path], d: &Domain, stats: &mut Stats) {
    if !g.loops.is_empty() || paths.is_empty() || paths.len() > 128 {
        return;
    }
    let Some(a) =
        paths[0].steps.iter().skip(1).map(|x| x.0).find(|l| paths.iter().any(|p| !p.steps.iter().any(|x| x.0 == *l)))
    else {
        return;
    };
    let Some(b) = paths.iter().flat_map(|p| &p.steps).map(|x| x.0).find(|l| !paths[0].steps.iter().any(|x| x.0 == *l))
    else {
        return;
    };
    let solve_hit = |at| solve(f, d, &Hit(at, Phase::After), Budget::default());
    let x = solve_hit(a);
    let y = solve_hit(b);
    let (u, v) = x.refine(&y);
    assert_eq!(u.atoms, v.atoms);
    let mut src = point_at(f, a);
    src.view = g.view;
    src.witness = MarkWitness::Union(vec![src.witness, d.witness.clone()]);
    let s = solve(f, &src, &Hit(a, Phase::Inside), Budget::default());
    let event = s.rebase(f, &src, d, PredKind::EventAtMark);
    let state = s.rebase(f, &src, d, PredKind::State);
    let other = Domain { witness: MarkWitness::Point(Cut::Before(a)), ..d.clone() };
    let shifted = s.rebase(f, &src, &other, PredKind::State);
    assert_eq!(shifted.unknown.len(), 1);
    let mut hits = vec![];
    let mut cells = BTreeSet::new();
    let mut pairs = BTreeSet::new();
    for p in paths {
        let hit = p.steps.iter().any(|x| x.0 == a);
        let alt = p.steps.iter().any(|x| x.0 == b);
        hits.push(hit);
        pairs.insert((verify(g, p, 0, 0, &x, hit), verify(g, p, 0, 0, &y, alt)));
        for (r, answer) in [(&u, hit), (&v, alt), (&event, hit), (&state, false)] {
            let j = verify(g, p, 0, 0, r, answer);
            assert!(if answer { r.yes.contains(&j) } else { r.no.contains(&j) }, "lost answer {:?}", r.atoms);
            if std::ptr::eq(r, &u) {
                cells.insert(j);
            }
        }
    }
    assert_eq!(cells.len(), pairs.len());
    assert_eq!(u.atoms.len(), cells.len());
    for (pred, expected) in
        [(fam3::P::Restricted, hits.iter().any(|b| *b)), (fam3::P::Permitted, hits.iter().all(|b| *b))]
    {
        assert_eq!(x.checker_asserts(0, &Predicate::State(pred)), g.view == View::Borrowck && expected);
    }
    let mut names = BTreeSet::from([vec![]]);
    for atom in &x.atoms {
        names.insert(atom.guards.clone());
        names.extend(atom.guards.iter().map(|&x| vec![x]));
    }
    for gs in names {
        naming(&x, g, paths, &[a], &gs, x.can_name(&gs, false), x.can_name(&gs, true));
        stats.names += 1;
    }
    stats.operations += 1;
    stats.operation_paths += paths.len();
}
