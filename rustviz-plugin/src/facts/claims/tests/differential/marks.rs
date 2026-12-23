//! Interpret real model witnesses in the enumerated traces. Sample the
//! first resolvable representative per shape per model, preferring a
//! store for the dots and a block transition for an arrival.
use super::*;
use MarkWitness::*;

fn starts(w: &MarkWitness, out: &mut Vec<(Cut, Option<Location>, Vec<Cut>)>) {
    match w {
        Route { at, .. } => out.push((at.notification(), at.incoming(), vec![])),
        Point(c) => out.push((c.notification(), c.incoming(), vec![])),
        Edge(a, b) => out.push((Cut::Before(*b), Some(*a), vec![])),
        Span { from, to } => out.extend(from.iter().map(|c| (c.notification(), c.incoming(), to.clone()))),
        DrawnSpan { from, to, .. } => out.push((from.notification(), from.incoming(), to.clone())),
        LaneSpan { from, to, .. } => out.push((from.notification(), from.incoming(), vec![*to])),
        Union(ws) => {
            for w in ws {
                starts(w, out)
            }
        }
    }
}

// Is this the requested boundary, and (for a span) does its interior
// include an assignment statement? At is the only step that executes an effect.
struct Probe<'a>(&'a Accesses, Vec<Cut>, bool);
impl Monitor for Probe<'_> {
    type S = bool;
    fn init(&self) -> bool {
        false
    }
    fn step(&self, cut: Cut, _: Option<(Location, BranchValue)>, ph: Phase, started: &bool) -> Step<bool> {
        if ph != Phase::Inside {
            return Step::Continue(*started);
        }
        if !started && !self.1.contains(&cut) {
            return Step::No;
        }
        if !self.2 || matches!(cut,Cut::At(at) if !self.0[&at].call && self.0[&at].write.is_some()) {
            return Step::Yes;
        }
        Step::Continue(true)
    }
    fn at_end(&self, _: &bool) -> bool {
        false
    }
}
fn normal(g: &Graph, p: &Path, i: usize) -> bool {
    if g.blocks[p.steps[i].0.block.index()].returns {
        return true;
    }
    i + 1 < p.steps.len() && !matches!(p.steps[i].1, Imaginary | Unwind | CoroutineDrop)
}
// Find the end of the actual trace slice first. A different run
// reached before the destination disqualifies even an earlier write.
fn writes(
    g: &Graph,
    p: &Path,
    i: usize,
    start: Cut,
    via: Option<Location>,
    stops: &[Cut],
    avoid: &[Cut],
    arms: Option<&[Vec<(Location, Location, bool)>]>,
) -> Option<bool> {
    let (first, end) = tape(g, p, i, start, via, stops, avoid, arms)?;
    Some(
        p.steps[first..end]
            .iter()
            .any(|(at, _)| at.statement_index + 1 < g.blocks[at.block.index()].len && g.actions[at].write.is_some()),
    )
}
/// Place every event on an ordered tape. A non-normal departure
/// closes a requested output window but does not create an output.
/// Pick the first endpoint by position, then slice only instruction
/// events. No phase machine or reachability transfer is involved.
pub(super) fn interval(
    g: &Graph,
    p: &Path,
    i: usize,
    start: Cut,
    via: Option<Location>,
    stops: &[Cut],
    avoid: &[Cut],
) -> Option<(usize, usize)> {
    tape(g, p, i, start, via, stops, avoid, None)
}

fn tape(
    g: &Graph,
    p: &Path,
    i: usize,
    start: Cut,
    via: Option<Location>,
    stops: &[Cut],
    avoid: &[Cut],
    arms: Option<&[Vec<(Location, Location, bool)>]>,
) -> Option<(usize, usize)> {
    let position = |j, c| {
        3 * j
            + match c {
                Cut::Before(_) | Cut::OnEdge(..) => 0,
                Cut::At(_) => 1,
                Cut::AfterNormal(_) => 2,
            }
    };
    let begin = position(i, start);
    let mut ends = vec![(3 * p.steps.len(), false)];
    let source = via.map_or(start, |a| Cut::OnEdge(a, start.at()));
    for (j, &(at, _)) in p.steps.iter().enumerate().skip(i) {
        let prev = j.checked_sub(1).map(|k| p.steps[k].0);
        for (&cut, reject) in stops.iter().map(|c| (c, false)).chain(avoid.iter().chain([&source]).map(|c| (c, true))) {
            let pos = position(j, cut);
            if pos < begin
                || reject && pos == begin
                || cut.at() != at
                || cut.incoming().is_some_and(|a| Some(a) != prev)
            {
                continue;
            }
            if (reject || arms.is_some()) && matches!(cut, Cut::AfterNormal(_)) && !normal(g, p, j) {
                continue;
            }
            ends.push((pos, reject));
        }
    }
    let (end, rejected) = ends.into_iter().min().unwrap();
    if let Some(required) = arms {
        if end == 3 * p.steps.len() {
            return None;
        }
        for exits in required {
            // Inspect the actual predecessor pairs backwards through the
            // stop. A bypass has no matching last commitment. A conflicting
            // commitment inside the interval rejects the traversal too.
            let mut trace = p
                .steps
                .windows(2)
                .enumerate()
                .take_while(|(j, _)| 3 * j + 2 <= end)
                .filter_map(|(j, w)| exits.iter().find(|&&(a, b, _)| (a, b) == (w[0].0, w[1].0)).map(|e| (j, e.2)));
            if trace.clone().last().is_none_or(|(_, taken)| !taken) || trace.any(|(j, taken)| j >= i && !taken) {
                return None;
            }
        }
    }
    (!rejected).then_some(((begin + 1) / 3, (end + 2) / 3))
}

/// Compare dot homes to the table cell read by the drawing, using
/// rustc's statement spans even when layout relocated the sample.
pub(super) fn homes(tcx: TyCtxt<'_>, body: &mir::Body<'_>, m: &BodyModel) -> [usize; 2] {
    use crate::facts::draw_model::CellRef;
    let mut counts = [0; 2];
    let sm = tcx.sess.source_map();
    for s in &m.sites.sites {
        if !matches!(s.origin, SiteOrigin::Mir { .. }) {
            continue;
        }
        let Some(CellRef::Point(p)) = &s.before() else {
            continue;
        };
        let expected = match *p {
            SegmentPoint::Before(a) | SegmentPoint::After(a) => a,
            SegmentPoint::Edge { from, .. } => from,
        };
        let span = body.source_info(expected).span;
        let actual = match witness(m, MarkRef::DotEffect(s.id)).1 {
            Point(c) => c.at(),
            Edge(a, _) => a,
            other => panic!("missing MIR home {other:?}"),
        };
        assert_eq!(body.source_info(actual).span, span, "wrong MIR span");
        assert_eq!(actual, expected, "wrong MIR home");
        let row = sm.lookup_char_pos(span.source_callsite().lo()).line;
        counts[usize::from(row != s.preferred_row as usize)] += 1;
    }
    counts
}
pub(super) fn check(g: &Graph, paths: &[Path], d: &Domain, s: &Support, stats: &mut Stats, kind: usize) {
    let mut obs = vec![];
    starts(&d.witness, &mut obs);
    let mut seen = vec![0; s.atoms.len()];
    for p in paths {
        for (id, (cut, via, stops)) in obs.iter().enumerate() {
            for i in 0..p.cycle.unwrap_or(p.steps.len()) {
                if p.steps[i].0 != cut.at()
                    || via.is_some_and(|a| i == 0 || p.steps[i - 1].0 != a)
                    || matches!(cut, Cut::AfterNormal(_)) && !normal(g, p, i)
                {
                    continue;
                }
                if let Route { from, avoid, at } = &d.witness {
                    if !on_route(p, i, *from, avoid, *at) {
                        continue;
                    }
                }
                let leaf = match &d.witness {
                    Union(ws) => &ws[id],
                    w => w,
                };
                let arms = match leaf {
                    DrawnSpan { arms, .. } => Some(arms.as_slice()),
                    _ => None,
                };
                let avoid = match leaf {
                    LaneSpan { avoid, .. } | DrawnSpan { avoid, .. } => avoid.as_slice(),
                    _ => &[],
                };
                let truth = if stops.is_empty() {
                    true
                } else {
                    let Some(truth) = writes(g, p, i, *cut, *via, stops, avoid, arms) else {
                        continue;
                    };
                    truth
                };
                let j = verify(g, p, i, id as u32, s, truth);

                seen[j] |= if truth { 1 } else { 2 };
                stats.observations[kind] += 1;
            }
        }
    }
    complete(s, &seen, stats);
}

/// Derive expected boundaries directly from the arena. A stand-alone
/// sample already carries a side; an effect has a separate successful exit.
fn site(access: &Accesses, m: &BodyModel, s: SiteId) -> Option<[MarkWitness; 3]> {
    let origin = &m.sites.get(s).origin;
    let instruction = |l, output| [Point(Cut::Before(l)), Point(Cut::At(l)), output];
    let p = match *origin {
        SiteOrigin::Effect { effect, .. } | SiteOrigin::Structural { effect: Some(effect), .. } => {
            let effect = &m.effect_ids[effect.0 as usize].0;
            let o = &effect.occurrence;
            if o.exit.is_some() {
                return None;
            }
            let mut cuts = instruction(o.at, o.successor.map_or(Point(Cut::AfterNormal(o.at)), |to| Edge(o.at, to)));
            use crate::facts::effects::EffectKind;
            if o.successor.is_some() && matches!(effect.role, EffectKind::BorrowEnd | EffectKind::HoldEnd) {
                return Some(std::array::from_fn(|_| cuts[2].clone()));
            }
            if effect.role == EffectKind::Init && access[&o.at].call {
                cuts[1] = cuts[2].clone()
            }
            return Some(cuts);
        }
        SiteOrigin::Mir { point, .. }
        | SiteOrigin::Point { point, .. }
        | SiteOrigin::Terminal { point, .. }
        | SiteOrigin::Control { point: Some(point), .. } => point,
        _ => return None,
    };
    Some(match p {
        SegmentPoint::Before(l) => instruction(l, Point(Cut::Before(l))),
        SegmentPoint::After(l) => std::array::from_fn(|_| Point(Cut::AfterNormal(l))),
        SegmentPoint::Edge { from, to } => std::array::from_fn(|_| Edge(from, to)),
    })
}
// The trace reader knows which terminators actually return, and the
// arena cell tells us which side a derived site copied.
fn stroke_site(a: &Accesses, m: &BodyModel, g: &Graph, id: SiteId, output: bool) -> Option<MarkWitness> {
    let mut id = id;
    while let SiteOrigin::Derived { rule, of: Some(parent) } = m.sites.get(id).origin {
        if rule == "path_end" && !output {
            return None;
        }
        id = m.sites.fill_homes.get(&id).or_else(|| m.sites.arrivals.get(&id)).copied().unwrap_or(parent);
    }
    match m.sites.get(id).origin {
        SiteOrigin::Structural { what: "fn_entry" | "fn_entry_field", effect: None } => {
            Some(Point(Cut::Before(loc(0, 0))))
        }
        SiteOrigin::Structural { what: "fn_exit", effect: None } => {
            let s = m.sites.get(id);
            let [p] = m.sites.places[s.place.0 as usize].typed.as_slice() else {
                return None;
            };
            let exits = m.sites.exits.get(&(p.local, s.preferred_row as usize))?;
            Some(union(exits.iter().map(|&ret| {
                assert!(g.blocks[ret.block.index()].returns);
                Point(Cut::Before(ret))
            }).collect()))
        }
        _ => {
            let sides = site(a, m, id)?;
            let take_output = output;
            Some(sides[if take_output { 2 } else { 0 }].clone())
        }
    }
}

pub(super) fn arrow(r: &crate::facts::draw_model::ArrowRecord, w: &MarkWitness) {
    use crate::facts::effects::EffectSlot;
    use crate::facts::draw_model::Arrow;
    let edge = r.edge.filter(|_| {
        matches!(r.arrow, Arrow::Release { .. })
            || r.call_result.is_some()
            || r.from_call.is_some()
            || matches!(r.effect.as_ref().map(|e| &e.slot), Some(EffectSlot::Result))
    });
    if let Some(e) = edge {
        assert_eq!(w, &Edge(e.from, e.to), "arrow edge")
    } else if let Some(at) = r.at {
        assert_eq!(w, &Point(Cut::At(at)), "arrow instruction")
    }
}
fn on_route(p: &Path, i: usize, from: SegmentPoint, avoid: &BTreeSet<SegmentPoint>, target: Cut) -> bool {
    use SegmentPoint::*;
    // Read the actual tape backwards, latest boundary first.
    for j in (0..i).rev() {
        let (l, v) = p.steps[j];
        let next = p.steps[j + 1].0;
        let edge = Edge { from: l, to: next };
        if from == edge {
            return true;
        }
        if avoid.contains(&edge) && target != Cut::OnEdge(l, next) {
            return false;
        }
        if !matches!(v, Imaginary | Unwind | CoroutineDrop) {
            if from == After(l) {
                return true;
            }
            if avoid.contains(&After(l)) {
                return false;
            }
        }
        if from == Before(l) {
            return true;
        }
        let previous = match target {
            Cut::OnEdge(a, b) => (l, next) == (a, b) && j + 1 < i,
            _ => l == p.steps[i].0,
        };
        if previous || avoid.contains(&Before(l)) {
            return false;
        }
    }
    false
}

pub(super) fn audit(f: &BodyFacts, m: &BodyModel, a: &Accesses, g: &Graph, paths: &[Path], stats: &mut Stats) {
    use MarkRef::*;
    let get = |mark| {
        let window = if matches!(mark, Stroke { .. }) { Window::Throughout } else { Window::At };
        let d = domain(f, m, mark, g.view, window);
        if g.view == View::Runtime {
            assert_eq!((d.body.clone(), d.witness.clone()), witness(m, mark));
        }
        d
    };
    stats.dot_candidates += 3 * m.sites.sites.len();
    stats.arrival_candidates += m.sites.edges.len();
    stats.arrow_candidates += m.arrow_records.len();
    let mut queries = vec![];
    let mut after = false;
    let mut call = false;
    let mut release = false;
    let mut result = false;
    for s in &m.sites.sites {
        if matches!(s.origin, SiteOrigin::Structural { what: "fn_exit", effect: None }) {
            if let Some(expected) = stroke_site(a, m, g, s.id, false) {
                assert_eq!(get(DotInput(s.id)).witness, expected);
            }
        }
        let Some([a, b, c]) = site(a, m, s.id) else {
            stats.unresolved_dots += 3;
            continue;
        };
        let ds = [get(DotInput(s.id)), get(DotEffect(s.id)), get(DotOutput(s.id))];
        let mut c = c;
        if let SiteOrigin::Control { role: "join" | "entry_join", point: Some(SegmentPoint::Before(at)), .. } = s.origin
        {
            let incoming: Vec<_> = g
                .blocks
                .iter()
                .enumerate()
                .filter(|(_, b)| b.exits.iter().any(|e| e.1.start_location() == at))
                .map(|(i, b)| Edge(loc(i, b.len - 1), at))
                .collect();
            if incoming.len() > 1 {
                c = Union(incoming);
            }
        }
        assert_eq!(ds.each_ref().map(|d| d.witness.clone()), [a, b, c], "site {:?}", s.origin);
        // An edge release no longer has a Before input. Probe its
        // single shared home on the first such effect in this view.
        // A result Init can have no explicit occurrence successor.
        if !release && matches!(s.origin, SiteOrigin::Effect { .. } | SiteOrigin::Structural { effect: Some(_), .. }) {
            if let Edge(from, to) = ds[0].witness {
                let block = &g.blocks[from.block.index()];
                let present = if from.statement_index + 1 == block.len {
                    block.exits.iter().any(|e| e.1.start_location() == to)
                } else {
                    from.successor_within_block() == to
                };
                if present {
                    queries.push((9, ds[0].clone()));
                    release = true;
                }
            }
        }
        if !result && matches!((&ds[0].witness, &ds[1].witness), (Point(Cut::Before(_)), Point(Cut::AfterNormal(_)))) {
            queries.push((9, ds[1].clone()));
            result = true;
        }
        let extra = match (&ds[0].witness, &ds[2].witness) {
            (Point(Cut::AfterNormal(_)), _) if !after => {
                after = true;
                true
            }
            (Point(Cut::Before(_)), Edge(..)) if !call => {
                call = true;
                true
            }
            _ => false,
        };
        if extra {
            queries
                .extend(ds.map(|d| (if after && matches!(d.witness, Point(Cut::AfterNormal(_))) { 8 } else { 9 }, d)))
        }
    }
    let dot = m
        .sites
        .sites
        .iter()
        .filter_map(|s| {
            let Point(Cut::At(l)) = site(a, m, s.id)?[1] else {
                return None;
            };
            Some((s.id, l))
        })
        .min_by_key(|(_, l)| g.actions[l].write.is_none());
    if let Some((id, _)) = dot {
        let input = get(DotInput(id));
        let output = get(DotOutput(id));
        let union = Domain { witness: Union(vec![input.witness.clone(), output.witness.clone()]), ..input.clone() };
        queries.extend([(0, input), (1, get(DotEffect(id))), (2, output), (5, union)]);
    }
    let mut within = false;
    for e in &m.sites.edges {
        if e.role != crate::facts::draw_model::sites::FlowRole::Within {
            continue;
        }
        let Some([input, effect, _]) = site(a, m, e.to) else {
            stats.unresolved_arrivals += 1;
            continue;
        };
        let d = get(Arrival { site: e.to, incoming: e.id });
        let expected = if matches!(
            m.sites.get(e.to).origin,
            SiteOrigin::Effect { .. } | SiteOrigin::Structural { effect: Some(_), .. }
        ) {
            effect
        } else {
            input
        };
        assert_eq!(d.witness, expected, "within");
        if !within {
            queries.push((7, d));
            within = true
        }
    }
    let mut arrival = None;
    let mut sampled = false;
    for e in &m.sites.edges {
        if e.role == crate::facts::draw_model::sites::FlowRole::Within {
            continue;
        }
        let d = get(Arrival { site: e.to, incoming: e.id });
        if matches!(&d.witness, Union(ws) if ws.is_empty()) {
            stats.unresolved_arrivals += 1;
        } else if !sampled {
            match &d.witness {
                Route { .. } => {
                    arrival = Some(d);
                    sampled = true
                }
                Edge(a, b) => {
                    sampled = a.block != b.block;
                    arrival = Some(d)
                }
                Union(_) => {
                    queries.push((5, d));
                    sampled = true
                }
                _ => {}
            }
        }
    }
    if let Some(d) = arrival {
        // Check sequences against the last intervening occurrence on
        // the place, independently of the producer's CFG traversal.
        if let Arrival { site: dst, incoming } = d.mark {
            let src = m.sites.get(m.sites.edges[incoming.0 as usize].from);
            if let (Some([_, _, out]), Some([Point(Cut::Before(target)), _, _])) = (site(a, m, src.id), site(a, m, dst))
            {
                let from = match src.origin {
                    SiteOrigin::Mir { point, .. }
                    | SiteOrigin::Point { point, .. }
                    | SiteOrigin::Terminal { point, .. } => Some(point),
                    _ => match out {
                        Edge(from, to) => Some(SegmentPoint::Edge { from, to }),
                        _ => None,
                    },
                };
                if let Some(from) = from {
                    let blocked = m
                        .sites
                        .sites
                        .iter()
                        .filter(|s| s.place == src.place)
                        .filter_map(|s| {
                            if !matches!(
                                s.origin,
                                SiteOrigin::Effect { .. } | SiteOrigin::Structural { effect: Some(_), .. }
                            ) {
                                return None;
                            }
                            match site(a, m, s.id)?[1] {
                                Edge(from, to) => Some(SegmentPoint::Edge { from, to }),
                                Point(Cut::At(l)) => Some(SegmentPoint::Before(l)),
                                Point(Cut::AfterNormal(l)) => Some(SegmentPoint::After(l)),
                                _ => None,
                            }
                        })
                        .collect();
                    for p in paths {
                        for i in 1..p.cycle.unwrap_or(p.steps.len()) {
                            if p.steps[i].0 != target {
                                continue;
                            }
                            let expected = on_route(p, i, from, &blocked, Cut::Before(target));
                            let actual = match &d.witness {
                                Edge(a, b) => (*a, *b) == (p.steps[i - 1].0, target),
                                Route { from, avoid, at } => {
                                    *at == Cut::Before(target) && on_route(p, i, *from, avoid, *at)
                                }
                                _ => continue,
                            };
                            assert_eq!(actual, expected, "sequence {from:?} {target:?}");
                        }
                    }
                }
            }
        }
        queries.push((3, d))
    }
    let mut stroke = None;
    for (i, l) in m.places.values().flat_map(|p| p.plan.lanes.values()).enumerate() {
        for run in &l.spans {
            stats.stroke_candidates += 1;
            let (Some(left), Some(right)) = (run.sites.from, run.sites.to) else {
                stats.unresolved_strokes += 1;
                continue;
            };
            let d = get(Stroke { lane: LaneId(i as u32), from: left, to: right });
            let (start, stops) = match &d.witness {
                Point(_) | Edge(..) => {
                    let source = stroke_site(a, m, g, left, true).unwrap();
                    let end = stroke_site(a, m, g, right, false).unwrap();
                    assert_eq!(source, d.witness);
                    assert!(end == source || matches!((source, end), (Edge(_, v), Point(Cut::Before(w))) if v == w));
                    if stroke.is_none() {
                        stroke = Some(d);
                    }
                    continue;
                }
                DrawnSpan { from, to, .. } => (*from, to.clone()),
                Union(ws) if !ws.is_empty() => {
                    for w in ws {
                        let (DrawnSpan { from: Cut::OnEdge(a, b), .. } | Edge(a,b)) = w else { panic!("unexpected join: {w:?}") };
                        assert!(g.blocks[a.block.index()].exits.iter().any(|e| e.1.start_location() == *b));
                    }
                    if stroke.is_none() {
                        stroke = Some(d)
                    }
                    continue;
                }
                Span { from, to } => (from[0], to.clone()),
                LaneSpan { from, to, .. } => (*from, vec![*to]),
                _ => {
                    stats.unresolved_strokes += 1;
                    continue;
                }
            };
            let expected = |cut| match cut {
                Cut::OnEdge(a, b) => Edge(a, b),
                c => Point(c),
            };
            let source = stroke_site(a, m, g, left, true).unwrap();
            if let (Cut::OnEdge(pred, at), Point(Cut::Before(input))) = (start, &source) {
                assert_eq!(at,*input);
                assert!(g.blocks[pred.block.index()].exits.iter().any(|e| e.1.start_location() == at));
            } else {
                assert_eq!(source, expected(start));
            }
            let end = stroke_site(a, m, g, right, false).unwrap();
            assert_eq!(end, union(stops.iter().copied().map(expected).collect()));
            // Reconstruct competitors from the drawn lane's other
            // endpoints, independent of the supplied witness exclusions.
            let mut blockers = Vec::new();
            for id in l.spans.iter().flat_map(|r| [r.sites.from, r.sites.to]).flatten() {
                if id == left || id == right {
                    continue;
                }
                let Some(input) = stroke_site(a, m, g, id, false) else {
                    continue;
                };
                let mut inputs = vec![];
                starts(&input, &mut inputs);
                for (c, pred, _) in inputs {
                    let c = pred.map_or(c, |p| Cut::OnEdge(p, c.at()));
                    if c != start && !stops.contains(&c) && !blockers.contains(&c) {
                        blockers.push(c)
                    }
                }
            }
            let actual = match &d.witness {
                LaneSpan { avoid, .. } | DrawnSpan { avoid, .. } => avoid.as_slice(),
                _ => &[],
            };
            assert_eq!(actual, blockers, "wrong competing lane endpoints");
            if stroke.is_none() || matches!(start, Cut::OnEdge(..)) {
                stroke = Some(d)
            }
        }
    }
    if let Some(d) = stroke {
        queries.push((4, d))
    }
    let mut kinds = BTreeSet::new();
    for (i, r) in m.arrow_records.iter().enumerate() {
        let d = get(Arrow(ArrowId(i as u32)));
        arrow(r, &d.witness);
        if matches!(&d.witness,Union(ws) if ws.is_empty()) {
            stats.unresolved_arrows += 1;
        }
        if r.at.is_some() && kinds.insert(matches!(d.witness, Edge(..))) {
            queries.push((6, d))
        }
    }
    for (kind, d) in queries {
        let mut obs = vec![];
        starts(&d.witness, &mut obs);
        stats.shapes[match d.witness {
            Point(_) => 0,
            Edge(..) => 1,
            Span { .. } | LaneSpan { .. } | DrawnSpan { .. } => 2,
            Union(_) => 3,
            Route { .. } => 4,
        }] += 1;
        for (c, _, _) in &obs {
            stats.cuts[match c {
                Cut::Before(_) | Cut::OnEdge(..) => 0,
                Cut::At(_) => 1,
                Cut::AfterNormal(_) => 2,
            }] += 1
        }
        let probe = Probe(a, obs.iter().map(|x| x.0).collect(), d.window == Window::Throughout);
        let s = solve(f, &d, &probe, Budget::default());
        stats.marks[kind] += 1;
        stats.mark_unknown += usize::from(!s.unknown.is_empty());
        stats.mark_losses[kind] += usize::from(!s.unknown.is_empty());
        stats.mark_cutoffs += s.cutoffs;
        stats.mark_maybe += s.maybe.len();
        check(g, paths, &d, &s, stats, kind);
        if kind < 3 {
            let at = obs[0].0.at();
            if let Some(dst) = g.actions[&at].write {
                let r = solve(f, &d, &Assigned(a, dst, vec![at]), Budget::default());
                let mut seen = vec![0; r.atoms.len()];
                for p in paths {
                    for i in 0..p.cycle.unwrap_or(p.steps.len()) {
                        if p.steps[i].0 != at
                            || obs[0].1.is_some_and(|v| i == 0 || p.steps[i - 1].0 != v)
                            || matches!(obs[0].0, Cut::AfterNormal(_)) && !normal(g, p, i)
                        {
                            continue;
                        }
                        let truth = matches!(obs[0].0, Cut::AfterNormal(_))
                            || p.steps[..i]
                                .iter()
                                .rev()
                                .find(|(l, branch)| {
                                    let e = &g.actions[l];
                                    *branch != Unwind && e.write.or(e.dead) == Some(dst)
                                })
                                .is_some_and(|(l, _)| *l == at);
                        let j = verify(g, p, i, 0, &r, truth);
                        seen[j] |= if truth { 1 } else { 2 };
                        stats.store_checks += 1;
                    }
                }
                complete(&r, &seen, stats);
                stats.stores += 1;
                stats.mark_unknown += usize::from(!r.unknown.is_empty());
                stats.mark_losses[10] += usize::from(!r.unknown.is_empty());
                stats.mark_cutoffs += r.cutoffs;
                stats.mark_maybe += r.maybe.len();
            }
        }
    }
}

/// Probe both clients on a real store and its outgoing edge. Select
/// the defining store by looking backwards, and the first use or
/// replacement by scanning the trace forwards from the window.
pub(super) fn phases(f: &BodyFacts, a: &Accesses, g: &Graph, paths: &[Path], stats: &mut Stats) {
    let Some((at, next, l)) = paths
        .iter()
        .flat_map(|p| p.steps.windows(2))
        .filter_map(|w| Some((w[0].0, w[1].0, g.actions[&w[0].0].writes().next()?)))
        .min_by_key(|(at, _, _)| at.statement_index + 1 != g.blocks[at.block.index()].len)
    else {
        return;
    };
    // For Used choose a read when one exists, to exercise both answers.
    let read = g.actions[&at].reads.first().copied().unwrap_or(l);
    let end = Cut::Before(next);
    for (k, start) in
        [Cut::Before(at), Cut::AfterNormal(at), Cut::OnEdge(at, next), Cut::At(at)].into_iter().enumerate()
    {
        let d = Domain {
            view: g.view,
            window: if k == 3 { Window::Throughout } else { Window::At },
            witness: if k == 3 { Span { from: vec![start], to: vec![end] } } else { Point(start) },
            ..point_at(f, at)
        };
        let used = solve(f, &d, &Used(a, read), Budget::default());
        let assigned = solve(f, &d, &Assigned(a, l, vec![at]), Budget::default());
        let mut seen = [vec![0; used.atoms.len()], vec![0; assigned.atoms.len()]];
        for p in paths {
            for i in 0..p.cycle.unwrap_or(p.steps.len()) {
                if p.steps[i].0 != start.at()
                    || start.incoming().is_some_and(|from| i == 0 || p.steps[i - 1].0 != from)
                    || k == 1 && !normal(g, p, i)
                {
                    continue;
                }
                let first = i + usize::from(k == 1);
                let after = if k == 3 {
                    let Some((_, stop)) = interval(g, p, i, start, None, &[end], &[]) else {
                        continue;
                    };
                    stop
                } else {
                    first
                };
                let last = p.steps[..first].iter().rev().find(|(pos, exit)| {
                    let e = &g.actions[pos];
                    e.dead == Some(l) || *exit != Unwind && e.defines(l)
                });
                let assigned_here = last.is_some_and(|(pos, _)| *pos == at);
                let mut aliases = BTreeSet::new();
                let mut again = false;
                for (j, &(pos, exit)) in
                    p.steps.iter().chain(p.cycle.into_iter().flat_map(|c| &p.steps[c..])).enumerate()
                {
                    let e = &g.actions[&pos];
                    let handoff = if j >= after && after > first {
                        let prev = &g.actions[&p.steps[after - 1].0];
                        prev.write.filter(|_| prev.handoff == Some(pos) && prev.address == Some(read)
                            && j+1-after == pos.statement_index.saturating_sub(p.steps[after-1].0.statement_index))
                    } else {
                        None
                    };
                    if j >= after
                        && (e.reads.contains(&read) || e.reads.intersection(&aliases).any(|l| Some(*l) != handoff))
                    {
                        again = true;
                        break;
                    }
                    if j >= first && (e.dead == Some(read) || exit != Unwind && e.defines(read)) {
                        break;
                    }
                    for slot in e.writes().filter(|_| exit != Unwind).chain(e.dead) {
                        aliases.remove(&slot);
                        if e.address == Some(read) {
                            aliases.insert(slot);
                        }
                    }
                }
                for (ix, (s, answer)) in [(&used, again), (&assigned, assigned_here)].into_iter().enumerate() {
                    let j = verify(g, p, i, 0, s, answer);
                    seen[ix][j] |= if answer { 1 } else { 2 };
                    stats.phase_checks += 1;
                }
            }
        }
        for (ix, s) in [&used, &assigned].into_iter().enumerate() {
            complete(s, &seen[ix], stats);
            stats.phases[4 * ix + k] += 1;
            stats.phase_unknown[4 * ix + k] += usize::from(!s.unknown.is_empty());
        }
    }
}
