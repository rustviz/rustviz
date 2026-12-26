//! Position the explicit marks of each body on the shared page.
pub(crate) use crate::plan::Body as SingleBody;
use crate::{plan as drawing,graph_lines::lines::Falls};
use crate::data::BodyId;
use crate::rows::{ModelRow,SvgRow};
use std::collections::{BTreeMap,BTreeSet};
use super::*;
use super::super::rv_attrs::Identity;

#[path = "single/render.rs"]
mod render;
#[path = "closure_inline.rs"]
pub(crate) mod closure_inline;

#[derive(Default)]
struct ModelArrows {
    /// Each arrow with its row and its two dot positions, when present.
    events: Vec<(usize, crate::data::GivenArrow)>,
    ends: BTreeMap<usize, ArrowDots>,
    /// What each stands for.
    identities: BTreeMap<usize, Identity>,
}

/// A column for a reference also describes what it points to. A
/// single row may assign both. Keep both destinations even where
/// the actions have one explanation in evaluation order.
#[derive(Default, Clone, Copy)]
struct Writes {
    binding: bool,
    referent: bool,
}

impl Writes {
    fn of(mark: &drawing::Mark, holders: &[rustviz_words::Place]) -> Self {
        use rustviz_words::{By, Destruction, EndCause, Event, Fact, Part, Passage, Receipt, To};
        let mut writes = Self::default();
        if holders.is_empty() { return writes; }
        for reason in mark.explained() {
            let Fact::Event { what, .. } = &reason.data else { continue };
            let place = match what {
                Event::Destruction(Destruction::Old { of, .. }) => &of.place,
                Event::Change { through:Some(by), .. } => {
                    writes.referent |= by.place.as_ref().is_some_and(|p| holders.contains(p));
                    continue;
                }
                Event::Change { what, .. } => &what.place,
                // A write can be the last use of the holder(s). The
                // outgoing return still belongs to that binding.
                Event::Transfer(Passage::Back { from, .. }) => {
                    let Some(EndCause::Last { holders: last, .. }) = &from.value else { continue };
                    for holder in last.as_slice() {
                        let Some(p) = &holder.0.place else { continue };
                        for h in holders.iter().filter(|h| h.local == p.local) {
                            match p.projection.strip_prefix(h.projection.as_slice()) {
                                Some([]) => writes.binding = true,
                                Some([Part::Deref, ..]) => writes.referent = true,
                                _ => {}
                            }
                        }
                    }
                    continue;
                }
                Event::Transfer(Passage::Give { to, .. }) => {
                    let To::Place(name) = &to.delivered.value else { continue };
                    &name.place
                }
                Event::Transfer(Passage::Lend { to, .. }) => {
                    let By::Holder(k) = &to.delivered.value else { continue };
                    &k.0.place
                }
                Event::Store(receipt) |
                Event::Transfer(Passage::Result { to:rustviz_words::Arrival { delivered:rustviz_words::Delivered { value:receipt,.. },.. }, .. }) => {
                    match receipt {
                        Receipt::Into { what, .. } | Receipt::Moved { what, .. } => &what.place,
                        Receipt::Borrow { by:By::Holder(k), .. } => &k.0.place,
                        _ => continue,
                    }
                }
                _ => continue,
            };
            let Some(p) = place else { continue };
            for h in holders.iter().filter(|h| h.local == p.local) {
                match p.projection.strip_prefix(h.projection.as_slice()) {
                    Some([]) => writes.binding = true,
                    Some([Part::Deref, ..]) => writes.referent = true,
                    _ => {}
                }
            }
        }
        writes
    }
}

/// The dot events after which a column holds nothing more to state (the
/// invariant checker's `END`, `PASS_END` and temporary drops).
struct SingleDot {
    hash:u64, x:i64, y:i64, owner_key:i64, is_member:bool,
    var:String, row:usize, events:Vec<&'static str>,
    drop:Falls, dead:bool, identity:Identity, binding:Option<i64>,
}

impl SingleDot {
    fn positions(&self) -> impl Iterator<Item=(u64,i64,i64,usize)> + '_ {
        std::iter::once(self.x).chain(self.binding).map(|x|(self.hash,x,self.y,self.row))
    }
}

pub(super) fn column_extents(bodies: &[SingleBody]) -> BTreeMap<u64, (i64, i64)> {
    bodies.iter().flat_map(|b| &b.graph.columns).map(|c| (c.drawn.hash, (0, c.drawn.lanes.max(1) as i64 - 1))).collect()
}

/// lfF: the columns the single renderer draws nothing for because the
/// model has no place for them (a `static` the facts don't name, D40.3/D34:
/// `let g = GREETING;` states the static on g's own mark). They get no
/// layout slot and no header: a label over an empty column reads as a
/// variable that exists and does nothing.
pub(super) fn placeless_columns(vd: &VisualizationData, bodies: &[SingleBody]) -> BTreeSet<u64> {
        let drawn: BTreeSet<u64> = bodies.iter().flat_map(|b| &b.graph.columns).filter(|c| !c.drawn.pieces.is_empty() || !c.drawn.dots.is_empty()).map(|c| c.drawn.hash).collect();
        vd.timelines.iter().filter(|(h, t)| !t.resource_access_point.is_fn() && !drawn.contains(h)).map(|(h, _)| *h).collect()
}

/// The model's drawn arrows and dot positions from a side-effect-free pre-pass,
/// used by `timeline_panel::plan_arrow_stack_rows` to compute exact blank-row
/// insertions without running `untangle` or Handlebars rendering.
pub(super) struct PlannedArrows {
    pub(super) events: Vec<(usize, crate::data::GivenArrow)>,
    pub(super) ends: BTreeMap<usize, ArrowDots>,
    pub(super) dots: Vec<(u64, i64, i64, usize)>,
    /// Where a triangle says that a value is dropped.
    pub(super) drops: BTreeSet<(i64, i64)>,
    /// The columns' own lines.
    pub(super) strokes: Vec<((f64, f64), (f64, f64))>,
    /// Reference brackets' segments.
    pub(super) brackets: Vec<((f64, f64), (f64, f64))>,
    /// Exit ticks planned on this figure.
    pub(super) ticks: Vec<crate::svg::arrow_layout::TickSpec>,
    /// Unhomed return marks in the gutter.
    pub(super) own_marks: Vec<OwnMark>,
    /// Body owning each stand-alone return, including in the planning pass.
    pub(super) identities:BTreeMap<usize,Identity>,
}

/// Plans the model's drawn arrows and dot positions on the current provisional
/// `vd.rows`, with no SVG output.
pub(super) fn plan_arrows(
    vd: &VisualizationData,
    layout: &BTreeMap<u64, TimelineColumnData>,
    rctx: &mut RenderCtx,
) -> Option<PlannedArrows> {
    if vd.rows.is_none() {
        return None;
    }
    let mut dummy_output = BTreeMap::new();
    let dummy_registry = Handlebars::new();
    let mut planned = None;
    let bodies = std::rc::Rc::clone(&rctx.bodies);
    render_with(&bodies, &mut dummy_output, vd, layout, &dummy_registry, 0, Some(&mut planned), rctx);
    planned
}

/// Renders every column from its model. Returns `(lowest painted y, updated width)`.
pub(super) fn render(
    output: &mut BTreeMap<i64, (TimelinePanelData, TimelinePanelData)>,
    vd: &VisualizationData,
    layout: &BTreeMap<u64, TimelineColumnData>,
    registry: &Handlebars,
    width: i32,
    rctx: &mut RenderCtx,
) -> (i64, i32) {
    let bodies = std::rc::Rc::clone(&rctx.bodies);
    render_with(&bodies, output, vd, layout, registry, width, None, rctx)
}

#[allow(clippy::too_many_arguments)]
fn render_with(
    bodies: &[SingleBody],
    output: &mut BTreeMap<i64, (TimelinePanelData, TimelinePanelData)>,
    vd: &VisualizationData,
    layout: &BTreeMap<u64, TimelineColumnData>,
    registry: &Handlebars,
    width: i32,
    plan_out: Option<&mut Option<PlannedArrows>>,
    rctx: &mut RenderCtx,
) -> (i64, i32) {
    render::render_with(bodies, output, vd, layout, registry, width, plan_out, rctx)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_body(index:u32,_name:&str)->BodyId { BodyId(index) }
    #[test]
    fn body_identity_does_not_depend_on_its_diagnostic_label() {
        assert_eq!(test_body(1, "first"), test_body(1, "renamed"));
        assert_ne!(test_body(1, "value"), test_body(2, "value"));
    }

    #[test]
    fn mark_effects_retain_body_identity() {
        // identity_figure_columns.rs has independent moves of _1 in two
        // bodies. Attribute tokens are body-relative; they cannot be used
        // as the identity of an effect before serialization.
        let effect=|index:u32,name:&str| {
            let body=test_body(index,name);
            use rustviz_words::{Fact,Event,Passage,Method,Located,To};
            let site=drawing::Evidence { spot:crate::plan::Spot::Step,individual:None,supplier:None,copied:None, fact:drawing::Key::Access(crate::plan::Input {at:0,index:0}),
                at:0,way:None,arms:vec![],row:1,jump:None,piece:None,entering:false,sign:None,interval:None };
            let reason=drawing::Reason {site,data:Fact::Event {when:None,may:rustviz_words::Certainty::Certain,what:Event::Transfer(
                Passage::Give {from:Located::new(drawing::Tip::Column(1,0),"v".into()),
                    to:rustviz_words::Arrival::new(drawing::Tip::Call(0),To::Into(rustviz_words::Callee::written("drop",0..4).unwrap())),method:Method::Move})}};
            Identity::of(body.0,&drawing::Mark { causes:vec![reason],..Default::default() })
        };
        let (a,b)=(effect(1,"first"),effect(2,"second"));
        let mut quiet=a.clone();
        let mark=&mut quiet.parts[0].1;
        mark.omitted.insert(mark.causes[0].fact);
        assert!(Identity::merge([quiet.clone(),quiet.clone()]).text().is_empty());
        assert_eq!(Identity::merge([quiet.clone(),a.clone()]).text().words(),a.text().words());
        assert_eq!(Identity::merge([a.clone(),quiet]).text().words(),a.text().words());
        let both=Identity::merge([a,b.clone(),b]);
        assert_eq!(both.parts.iter().map(|(id,m)|(*id,m.causes.len())).collect::<Vec<_>>(),[(1,1),(2,1)]);
    }
}

/// The picture before layout, for a comparison against the actual SVG
/// elements. No captions or layout coordinates are used in this inventory.
pub(crate) fn inventory(bodies:&[SingleBody]) -> serde_json::Value {
    use serde_json::json;
    use drawing::End;
    let keys=|m:&drawing::Mark| m.causes.iter().map(|r|r.fact).collect::<Vec<_>>();
    let list=bodies.iter().map(|b| {
        let end=|tip| match tip {
            End::Caller=>json!("Caller"),
            End::Expression{..}=>json!("Returned"),
            End::Call(n)=>json!({"Function":b.calls[&n].name}),
            End::Dot(c,_)=>json!({"Column":b.graph.columns[c].drawn.hash}),
        };
        let columns=b.graph.columns.iter().map(|c| {
            let dots=c.dots.iter().map(&keys).collect::<Vec<_>>();
            let lines=c.lines.iter().flatten().map(|l| l.site.fact).collect::<Vec<_>>();
            (c.drawn.hash,dots,lines)
        }).collect::<Vec<_>>();
        let transfers=b.graph.arrows.iter().map(|a|
            (end(a.from),end(a.to),a.what,keys(&a.mark))
        ).collect::<Vec<_>>();
        (b.function.body.0,columns,transfers)
    }).collect::<Vec<_>>();
    json!(list)
}

/// Sections of the outside reference strand and all the points
/// supporting the target printed in each section.
pub(crate) fn strands(bodies:&[SingleBody]) -> serde_json::Value {
    let sections=bodies.iter().flat_map(|b|b.graph.columns.iter().flat_map(move |c|
        c.strand.iter().map(move |part|(
            b.function.body.0,c.drawn.hash,part.line.site.fact,&part.points
        )))).collect::<Vec<_>>();
    serde_json::to_value(sections).unwrap()
}

/// Simultaneous strokes, in the order chosen by the column alone.
struct Pair {
    column: usize,
    left: usize,
    right: usize,
}

/// A site at a join can still be drawn once per incoming path.
type DotSite<'a> = (usize, Option<usize>, &'a [usize]);
type InputSite<'a> = (usize, &'a [usize]);

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Order<'a> {
    Sites(usize, InputSite<'a>, InputSite<'a>),
    /// The paths can still run side by side above and below a
    /// junction. Tie their order across rows and through dots.
    Arms(usize, usize),
    Points(usize, DotSite<'a>, DotSite<'a>),
}

/// Comparisons of the same paths agree, or are mirror images. Record
/// which, relative to a representative of each group.
#[derive(Default)]
struct Orders {
    parent: Vec<(usize, bool, usize)>,
    conflict: bool,
}

impl Orders {
    fn add(&mut self) -> usize {
        let i = self.parent.len();
        self.parent.push((i, false, 1));
        i
    }

    fn group(&self, mut i: usize) -> (usize, bool) {
        let mut reverse = false;
        while i != self.parent[i].0 {
            reverse ^= self.parent[i].1;
            i = self.parent[i].0;
        }
        (i, reverse)
    }

    // Prefer relations recorded earlier. Two unrelated paths can
    // legitimately share a stroke in one column and part in another.
    fn bind(&mut self, (i,a): (usize,bool), (j,b): (usize,bool)) {
        let (mut x, p) = self.group(i);
        let (mut y, q) = self.group(j);
        if x == y {self.conflict |= a ^ b ^ p ^ q; return;}
        if self.parent[x].2 < self.parent[y].2 {std::mem::swap(&mut x, &mut y);}
        self.parent[x].2 += self.parent[y].2;
        self.parent[y].0 = x;
        self.parent[y].1 = a ^ b ^ p ^ q;
    }

    /// A majority for each pair need not be transitive at a wider
    /// fork. The simultaneous pieces form an interval graph, so
    /// every directed cycle contains a triangle. Reverse a whole
    /// group only if doing so resolves more cycles than it creates.
    fn reconcile(&self, pairs: &[Pair], swap: &mut [bool], votes: &[isize]) -> bool {
        let lookup: BTreeMap<_, _> = pairs.iter().enumerate()
            .map(|(i, p)| ((p.column, p.left, p.right), i)).collect();
        let mut triangles = Vec::new();
        let mut using = vec![Vec::new(); pairs.len()];
        for (i, p) in pairs.iter().enumerate() {
            let first = (p.column, p.right, 0);
            let last = (p.column, p.right, usize::MAX);
            for (&(_, _, third), &j) in lookup.range(first..=last) {
                if let Some(&k) = lookup.get(&(p.column, p.left, third)) {
                    let t = [i, j, k].map(|x| self.group(x));
                    for (group, _) in t { using[group].push(triangles.len()); }
                    triangles.push(t);
                }
            }
        }
        for list in &mut using {list.dedup();}
        let cyclic = |t: [(usize, bool); 3], swap: &[bool], flip: Option<usize>| {
            let [a, b, c] = t.map(|(g, rev)| swap[g] ^ rev ^ (flip == Some(g)));
            a == b && b != c
        };
        loop {
            let mut changed = false;
            for &t in &triangles {
                if !cyclic(t, swap, None) {continue;}
                let cost = |g: usize| {
                    let delta = using[g].iter().map(|&i| {
                        let q = triangles[i];
                        cyclic(q, swap, Some(g)) as isize - cyclic(q, swap, None) as isize
                    }).sum::<isize>();
                    (delta, votes[g].abs(), self.parent[g].2, g)
                };
                let (delta, _, _, g) = t.map(|(g, _)| cost(g)).into_iter().min().unwrap();
                if delta < 0 {
                    swap[g] ^= true;
                    changed = true;
                }
            }
            if !changed {break;}
        }
        !triangles.into_iter().any(|t| cyclic(t, swap, None))
    }

    /// Retain as many local continuations as possible. In a tie prefer
    /// the ordering at the widest fork, which has the most information.
    fn preferences(&self, columns: &[drawing::Shown], pairs: &[Pair]) -> (Vec<(bool,usize)>,bool) {
        let mut votes = vec![0isize; pairs.len()];
        let mut widest = vec![(0,false); pairs.len()];
        for (i, p) in pairs.iter().enumerate() {
            let (k, reverse) = self.group(i);
            votes[k] += if reverse {-1} else {1};
            let lanes = columns[p.column].drawn.lanes;
            if lanes > widest[k].0 {widest[k] = (lanes, reverse);}
        }
        let mut swap = (0..pairs.len()).map(|k|
            votes[k] < 0 || votes[k] == 0 && widest[k].1
        ).collect::<Vec<_>>();
        let straight = !widest.iter().any(|&(n, _)| n > 2) ||
            self.reconcile(pairs, &mut swap, &votes);
        let choices = (0..pairs.len()).map(|i| {
            let (k, reverse) = self.group(i);
            (swap[k] != reverse, self.parent[k].2)
        }).collect();
        (choices, straight && !self.conflict)
    }
}

/// One stretch of ink can stand for several arms in succession.
/// For example, of three fields taken in different arms, each can
/// have one path waiting while the other two are taken. They cannot
/// all stay on the outside of a single fixed ordering. Make every
/// change of input a possible bend. The two pieces still carry the
/// same path evidence and meet one another at a private node.
fn bends(c: &mut drawing::Shown) {
    use crate::graph_lines::strokes::stretches;
    use std::mem::take;
    let d = &mut c.drawn;
    let changed = |p:&[drawing::Line]| p.windows(2).any(|w|w[0].site.arms!=w[1].site.arms);
    if d.lanes < 2 || !c.lines.iter().any(|p| changed(p)) {return;}
    let mut fresh = d.rows.keys().chain(d.meets.keys()).copied().max().unwrap_or(0)+1;
    let mut ink = take(&mut d.ink).into_iter();
    for (mut piece, mut lines) in take(&mut d.pieces).into_iter().zip(take(&mut c.lines)) {
        let mut pen = ink.next();
        if changed(&lines) {
            let rows = stretches(d, &piece);
            let mut start=0;
            for i in 1..rows.len() {
                if lines[0].site.arms==lines[i-start].site.arms {continue;}
                let mut above=piece.clone();
                above.to=fresh;
                piece.from=fresh;
                d.rows.insert(fresh, rows[i].0);
                d.meets.insert(fresh, piece.lane);
                fresh+=1;
                d.pieces.push(above);
                c.lines.push(lines.drain(..i-start).collect());
                if let Some(p)=&mut pen {d.ink.push(p.drain(..i-start).collect());}
                start=i;
            }
        }
        d.pieces.push(piece);
        c.lines.push(lines);
        if let Some(p)=pen {d.ink.push(p);}
    }
}

/// Compare simultaneous stretches at every gap. Prefer sharing an
/// order by the compiler sites and arms over continuing straight
/// through a row with another path passing on one side.
fn pair_orders(columns: &[drawing::Shown]) -> (Vec<Pair>, Orders) {
    use crate::graph_lines::strokes::stretches;
    let mut first = BTreeMap::new();
    let mut bind = |orders:&mut Orders, key, here| {
        if let Some(&prior) = first.get(&key) {orders.bind(here,prior);}
        else {first.insert(key,here);}
    };
    let mut orders = Orders::default();
    let mut follow = Vec::new();
    let mut pairs = Vec::new();
    for (column, c) in columns.iter().enumerate() {
        let d = &c.drawn;
        if d.lanes < 2 {continue;}
        let start = |i:usize| d.rows[&d.pieces[i].from];
        let end = |i:usize| d.rows[&d.pieces[i].to];
        let mut by_row = (0..d.pieces.len()).collect::<Vec<_>>();
        by_row.sort_by_key(|&i| start(i));
        let mut active = Vec::<usize>::new();
        let mut between = BTreeMap::new();
        let parts = d.pieces.iter().map(|p| stretches(d,p)).collect::<Vec<_>>();
        for i in by_row {
            active.retain(|&j| end(j) > start(i));
            for &j in &active {
                let (left, right) = if d.pieces[i].lane < d.pieces[j].lane {(i,j)} else {(j,i)};
                let pair = orders.add();
                pairs.push(Pair {column, left, right});
                for row in [start(i), end(i).min(end(j))] {
                    // A path can join several others at its very start.
                    // Each incoming leg also has an order on this row.
                    let legs = |k:usize| {
                        let p = &d.pieces[k];
                        if start(k) == row {
                            let mut legs = vec![(true,d.meets[&p.from])];
                            if let Some(arms) = d.inlets.get(&p.from) {
                                legs.extend(arms.iter().map(|&x| (true,x)));
                            }
                            legs
                        } else if end(k) == row {vec![(true,d.meets[&p.to])]}
                        else {vec![(false,k)]}
                    };
                    for a in legs(left) {
                        for b in legs(right) {
                            if a == b {continue;}
                            let here = (pair, a>b);
                            if let Some(other) = between.insert((row,a.min(b),a.max(b)), here) {
                                follow.push((here,other));
                            }
                        }
                    }
                }
                for (&(a,b), x) in parts[left].iter().zip(&c.lines[left]) {
                    for (&(u,v), y) in parts[right].iter().zip(&c.lines[right]) {
                        let start=a.max(u);
                        let end=b.min(v);
                        if start>=end {continue;}
                        let (p,q) = (&x.site, &y.site);
                        let lo = (p.at,p.arms.as_slice());
                        let hi = (q.at,q.arms.as_slice());
                        if lo != hi {
                            for r in start..end {
                                bind(&mut orders, Order::Sites(r,lo.min(hi),lo.max(hi)), (pair,lo>hi));
                            }
                        }
                        for &f in p.arms.iter().filter(|f| !q.arms.contains(f)) {
                            for &g in q.arms.iter().filter(|g| !p.arms.contains(g)) {
                                bind(&mut orders, Order::Arms(f.min(g),f.max(g)), (pair,f>g));
                            }
                        }
                    }
                }
            }
            active.push(i);
        }
        // A pair of moves can start and end on one row. The arms
        // may join immediately, leaving no simultaneous strokes at
        // the receiving end. Compare the distinct action sites too.
        // Several actions can share a dot. Use the same representative
        // here and when placing it, just as we keep the caption whole.
        let n = d.pieces.len();
        let mut at_row = BTreeMap::new();
        for (i, dot) in d.dots.iter().enumerate() {
            let paths = at_row.entry(dot.row).or_insert_with(BTreeMap::new);
            let (_, sites, arms) = paths.entry(dot.lane)
                .or_insert_with(|| (n+i, BTreeSet::new(), BTreeSet::new()));
            for r in &c.dots[i].causes {
                sites.insert((r.at, r.jump, r.arms.as_slice()));
                arms.extend(r.arms.iter().copied());
            }
        }
        for (row, paths) in at_row {
            for (&y, &(right, ref t, ref g)) in &paths {
                for (&x, &(left, ref s, ref f)) in paths.range(..y) {
                    let pair = orders.add();
                    pairs.push(Pair {column, left, right});
                    if let Some(&other) = between.get(&(row, (true,x), (true,y))) {
                        follow.push(((pair,false),other));
                    }
                    for &p in s.difference(t) {
                        for &q in t.difference(s) {
                            bind(&mut orders, Order::Points(row,p.min(q),p.max(q)), (pair,p>q));
                        }
                    }
                    for &p in f.difference(g) {
                        for &q in g.difference(f) {
                            bind(&mut orders, Order::Arms(p.min(q),p.max(q)), (pair,p>q));
                        }
                    }
                }
            }
        }
    }
    let forced = orders.conflict;
    for (a,b) in follow {orders.bind(a,b);}
    orders.conflict = forced;
    (pairs, orders)
}

/// Insert a stroke between the ones already passing this row. Maintain
/// a total order even when different mergers give conflicting preferences.
/// A choice shared by more comparisons has priority in that case.
fn opening(active: &[usize], before: &BTreeMap<usize,(bool,usize)>) -> usize {
    let (mut best, mut score, mut place) = (0isize, 0isize, 0);
    for (i, k) in active.iter().enumerate() {
        let (earlier, weight) = before[k];
        score += if earlier {weight as isize} else {-(weight as isize)};
        if score > best {best=score; place=i+1;}
    }
    place
}

fn assign(d: &mut crate::graph_lines::lines::Drawn, pairs: &[Pair], choices: &[(bool,usize)]) {
    if !choices.iter().any(|&(flip,_)| flip) {return;}
    let n = d.pieces.len();
    let mut before = vec![BTreeMap::new();n+d.dots.len()];
    for (p, &(flip,weight)) in pairs.iter().zip(choices) {
        before[p.left].insert(p.right,(flip,weight));
        before[p.right].insert(p.left,(!flip,weight));
    }
    let start = |i:usize| d.rows[&d.pieces[i].from];
    let end = |i:usize| d.rows[&d.pieces[i].to];
    // Start with the most widely shared comparisons at each fork.
    let mut by_row = (0..n).collect::<Vec<_>>();
    by_row.sort_by_cached_key(|&i| (start(i),std::cmp::Reverse(before[i].values().map(|&(_,w)|w).sum::<usize>())));
    let mut active = Vec::<usize>::new();
    let mut next = vec![vec![];n];
    let mut degree = vec![0;n];
    for i in by_row {
        active.retain(|&j| end(j) > start(i));
        let k = opening(&active,&before[i]);
        if k > 0 {next[active[k-1]].push(i); degree[i]+=1;}
        if let Some(&j) = active.get(k) {next[i].push(j); degree[j]+=1;}
        active.insert(k,i);
    }
    // Use the minimum width, keeping the preferred slot where possible.
    let mut order = Vec::with_capacity(n);
    let mut work = (0..n).filter(|&i| degree[i]==0).collect::<Vec<_>>();
    while let Some(i) = work.pop() {
        order.push(i);
        for &j in &next[i] {
            degree[j] -= 1;
            if degree[j] == 0 {work.push(j);}
        }
    }
    debug_assert_eq!(order.len(), n);
    let mut width = vec![1;n];
    for &i in order.iter().rev() {
        for &j in &next[i] {width[i] = width[i].max(1+width[j]);}
    }
    d.lanes = d.lanes.max(width.iter().copied().max().unwrap_or(1));
    let mut lane = vec![0;n];
    for &i in &order {
        lane[i] = d.pieces[i].lane.clamp(lane[i], d.lanes-width[i]);
        for &j in &next[i] {lane[j] = lane[j].max(lane[i]+1);}
    }
    // Permute the occupied slots of each row as a unit. A join,
    // its inlets and its dots must move together. In particular
    // two different ends cannot both take the leftmost slot.
    let mut wanted = BTreeMap::<usize, BTreeMap<usize, usize>>::new();
    for (p, &x) in d.pieces.iter().zip(&lane) {
        for node in [p.from, p.to] {
            let row = wanted.entry(d.rows[&node]).or_default();
            let slot = row.entry(d.meets[&node]).or_insert(x);
            *slot = (*slot).min(x);
        }
    }
    for (&node, xs) in &d.inlets {
        let row = wanted.entry(d.rows[&node]).or_default();
        for &x in xs {row.entry(x).or_insert(x);}
    }
    let mut dot_order = BTreeMap::<usize,Vec<usize>>::new();
    for (i, dot) in d.dots.iter().enumerate() {
        wanted.entry(dot.row).or_default().entry(dot.lane).or_insert(dot.lane);
        let order = dot_order.entry(dot.row).or_default();
        if order.iter().any(|&j| d.dots[j-n].lane == dot.lane) {continue;}
        let k = opening(order, &before[n+i]);
        order.insert(k,n+i);
    }
    let mut joint = BTreeMap::new();
    for (row, slots) in wanted {
        let mut used = BTreeSet::new();
        for (i, p) in d.pieces.iter().enumerate() {
            if start(i) < row && row < end(i) {
                joint.insert((row, p.lane), lane[i]);
                used.insert(lane[i]);
            }
        }
        let mut reserve = |preferred:usize, old:usize| {
            let x = (0..d.lanes).filter(|x| !used.contains(x))
                .min_by_key(|x| (x.abs_diff(preferred), x.abs_diff(old))).unwrap();
            used.insert(x);
            x
        };
        if let Some(dots) = dot_order.get(&row).filter(|xs| xs.len()>1) {
            let free = dots.iter().map(|&k| d.dots[k-n].lane)
                .filter(|&x| !joint.contains_key(&(row,x))).collect::<Vec<_>>();
            let mut places = free.iter().map(|&x| reserve(slots[&x],x)).collect::<Vec<_>>();
            places.sort_unstable();
            for (old,x) in free.into_iter().zip(places) {joint.insert((row, old),x);}
        }
        for (old, preferred) in slots {
            joint.entry((row, old)).or_insert_with(|| reserve(preferred, old));
        }
    }
    let at = |row, x| joint.get(&(row, x)).copied().unwrap_or(x);
    for (node,x) in &mut d.meets {if let Some(&row) = d.rows.get(node) {*x=at(row,*x);}}
    for (node,xs) in &mut d.inlets {*xs=xs.iter().map(|&x| at(d.rows[node],x)).collect();}
    for dot in &mut d.dots {dot.lane=at(dot.row,dot.lane);}
    d.side = d.pieces.iter().map(|p| p.lane!=0).collect();
    for (p,x) in d.pieces.iter_mut().zip(lane) {p.lane=x;}
}

/// A join on a row can follow several actions on that row. Do not
/// turn into the shared slot above the actions. Where the final
/// interval identifies an action, carry that leg down to its dot,
/// then take an inlet from the dot into the common continuation.
fn landings(c: &mut drawing::Shown) {
    let d=&mut c.drawn;
    if d.lanes<2 {return;}
    let mut slots=BTreeMap::<_,BTreeSet<_>>::new();
    for (dot, why) in d.dots.iter().zip(&c.dots) {
        for r in &why.causes {
            slots.entry((dot.row,r.at)).or_default().insert(dot.lane);
        }
    }
    for (i,p) in d.pieces.iter().enumerate() {
        let y=d.rows[&p.to];
        let Some(last)=c.lines[i].last() else {continue;};
        let Some(xs)=slots.get(&(y,last.site.at)) else {continue;};
        if xs.len()!=1 || !xs.contains(&p.lane) || p.lane==d.meets[&p.to] {continue;}
        d.landings.insert(i,p.lane);
        d.inlets.entry(p.to).or_default().insert(p.lane);
    }
}

/// Assign physical slots before placing any dots, brackets or arrows.
/// Grouping the captions still follows the original continuations.
pub(crate) fn positions(columns: &mut [drawing::Shown]) {
    // Prefer a single slot from one junction to the next. If that
    // would require comparing the same arms both ways, admit bends
    // where one input gives way to another. All of this precedes the
    // allocation of slots, before computing any physical positions.
    let plan = |cs:&[drawing::Shown]| {
        let (pairs, orders) = pair_orders(cs);
        let (choices, straight) = orders.preferences(cs, &pairs);
        (pairs, choices, straight)
    };
    let (mut pairs, mut choices, straight) = plan(columns);
    if !straight {
        for c in columns.iter_mut() {bends(c);}
        (pairs, choices, _) = plan(columns);
    }
    let mut start = 0;
    for (i,c) in columns.iter_mut().enumerate() {
        let mut end = start;
        while end<pairs.len() && pairs[end].column==i {end+=1;}
        assign(&mut c.drawn,&pairs[start..end],&choices[start..end]);
        landings(c);
        start=end;
    }
}

#[test]
fn comparisons_keep_their_direction_in_a_third_column() {
    let mut orders=Orders::default();
    let (a,b,c)=(orders.add(),orders.add(),orders.add());
    orders.bind((a,false),(b,true));
    orders.bind((b,false),(c,true));
    assert_eq!(orders.group(a), orders.group(c));
    assert_ne!(orders.group(a).1, orders.group(b).1);
    let before=BTreeMap::from([(a,(true,2)),(b,(false,4)),(c,(true,1))]);
    assert_eq!(opening(&[a,b,c], &before), 1);
    assert_eq!(opening(&[c,a,b], &before), 2);
}

#[test]
fn one_order_even_with_cyclic_votes() {
    let mut orders = Orders::default();
    let pairs = [(0, 0, 1), (0, 1, 2), (0, 0, 2), (1, 2, 1)]
        .map(|(column, left, right)| {
            orders.add();
            Pair {column, left, right}
        });
    orders.bind((1, false), (3, true));
    // Local preferences say a < b < c < a. Change the weakest
    // comparison globally, including a column seeing only c and b.
    let mut swap = [false, false, true, false];
    orders.reconcile(&pairs, &mut swap, &[3, 0, -4, 0]);
    assert_eq!(swap, [false, true, true, false]);
    let (g, reverse) = orders.group(3);
    assert!(!(swap[g] ^ reverse));
}
