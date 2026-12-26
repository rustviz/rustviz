//! The page's arrows, from the graph's list (`graph_lines::arrows`): each one
//! from the dot it names to the dot it names, or to the ƒ of a call, or to the
//! caller. Which arrows there are is said there alone.
use super::*;
use crate::plan::{Point,Arrow, End as Tip, What};

/// Where a dot is on the page: its row, and its middle.
pub(super) struct Position {
    pub row: usize,
    pub x: i64,
    pub y: i64,
    /// A distinct position for an assignment to the reference itself.
    pub other: Option<(i64, Vec<rustviz_words::Place>)>,
}

impl Position {
    fn for_arrow(&self, a: &Arrow) -> i64 {
        if let Some((left, roots)) = &self.other {
            // Incoming transfers name their actual write. A return
            // from the last holder leaves the binding itself.
            if !Writes::of(&a.mark, roots).referent { return *left; }
        }
        self.x
    }
}

pub(super) type Tips = BTreeMap<(BodyId, usize, usize), Position>;

/// What the page says of an arrow by itself.
fn event(what: What, from: ResourceTy, to: ResourceTy, id: usize) -> GivenArrow {
    let call = matches!(&to, ResourceTy::Value(r) if r.is_fn());
    match what {
        What::Move => GivenArrow::Move { from, to, id },
        What::Copy => GivenArrow::Copy { from, to, id },
        What::Lend { mutable: false } if call => GivenArrow::PassByStaticReference { from, to, id },
        What::Lend { .. } if call => GivenArrow::PassByMutableReference { from, to, id },
        What::Lend { mutable: false } => GivenArrow::StaticBorrow { from, to, id },
        What::Lend { .. } => GivenArrow::MutableBorrow { from, to, id },
        What::Back { mutable: false } => GivenArrow::StaticDie { from, to, id },
        What::Back { .. } => GivenArrow::MutableDie { from, to, id },
    }
}

/// Every body's arrows. (`place`: the page's row of a row of the program.)
pub(super) fn arrows(bodies: &[SingleBody], vd: &VisualizationData, tips: &Tips, place: &dyn Fn(usize) -> usize) -> ModelArrows {
    let mut out = ModelArrows::default();
    for body in bodies {
        for a in &body.graph.arrows {
            if matches!(a.from, Tip::Expression{..}) {continue;}
            arrow(&mut out,body,body.function.body,a,vd,tips,place)
                .expect("checked arrow lost a registered endpoint");
        }
    }
    out
}

fn arrow(out: &mut ModelArrows, body: &SingleBody, ix: BodyId, a: &Arrow, vd:&VisualizationData, tips: &Tips, place: &dyn Fn(usize) -> usize) -> Option<()> {
    let column = |c: usize| Some(ResourceTy::Value(vd.timelines.get(&body.graph.columns[c].drawn.hash)?.resource_access_point.clone()));
    let (tail, head) = (a.from, a.to);
    let dot = |t: Tip| if let Tip::Dot(c, d) = t { tips.get(&(ix, c, d)).map(|p| (body.graph.columns[c].drawn.hash, p.row, p.for_arrow(a), p.y)) } else { None };
    // (A dot the page has no column for.)
    let ends = [tail, head].map(|t| (t, dot(t)));
    if ends.iter().any(|(t, d)| matches!(t, Tip::Dot(..)) && d.is_none()) { return None; }
    let [(_, from), (_, to)] = ends;
    let sides = [tail, head].map(|t| if let Tip::Dot(c, _) = t { column(c) } else { None });
    let [mut f, mut t] = sides;
    let called = |l: Point| body.rows.get(l).map(|&r| place(r));
    // The transfer is made where the operand is used. The receiving
    // dot can be on another row, outside the source binding's scope.
    let mut row = from.or(to).map(|d| d.1);
    for (tip, side) in [(tail, &mut f), (head, &mut t)] {
        match tip {
            Tip::Call(l) => {
                *side = Some(ResourceTy::Value(ResourceAccessPoint::Function(body.calls.get(&l)?.clone())));
                if tip == tail { let at = called(l)?; row = Some(row.map_or(at, |r| r.min(at))); }
            }
            Tip::Caller => *side = Some(ResourceTy::Caller),
            Tip::Expression{..} => unreachable!("caller gutter"),
            Tip::Dot(..) => {}
        }
    }
    let row = row?;
    let id = GIVEN_ARROW_IDS + out.events.len();
    for (hash, _, x, y) in [from, to].into_iter().flatten() {
        out.ends.insert((id, hash), x);
        if y != get_y_axis_pos(row) { out.end_ys.insert((id, hash), y); }
    }
    out.identities.insert(id,Identity::of(ix.0,&a.mark));
    out.events.push((row, if tail == Tip::Caller { let ResourceTy::Value(param) = t? else { return None }; GivenArrow::InitParam { param, id } } else { event(a.what, f?, t?, id) }));
    Some(())
}
