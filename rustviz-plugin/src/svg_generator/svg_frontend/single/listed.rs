//! The page's arrows, from the graph's list (`graph_lines::arrows`): each one
//! from the dot it names to the dot it names, or to the ƒ of a call, or to the
//! caller. Which arrows there are is said there alone.
use super::*;
use crate::facts::graph_lines::arrows::{Arrow, Tip, What};
use crate::svg_generator::data::Function;
use rustc_hir::def_id::DefIndex;

/// Where a dot is on the page: its row, and its middle.
pub(super) type Tips = BTreeMap<(DefIndex, usize, usize), (usize, i64, i64)>;

/// The ƒ of the page: each call's, by its place in the code panel (whose
/// words it lights up), a new one for a call the panel doesn't know.
struct Calls<'a> { vd: &'a VisualizationData, next: u64, made: BTreeMap<(String, bool), u64> }

impl Calls<'_> {
    fn of(&mut self, body: &SingleBody, at: Location) -> Option<ResourceTy> {
        let info = body.model.calls.get(&at)?;
        let vd = self.vd;
        let key = |d: rustc_hir::def_id::DefId| (d.krate.as_u32(), d.index.as_u32());
        let closure = info.protocol == Some("closure-call");
        let known = if closure { None } else if info.is_macro { info.macro_def.and_then(|d| vd.macro_raps.get(&key(d))) } else {
            // (One function called at several places is one word.)
            let site = vd.call_raps.get(&(key(body.function.body), at, info.operator));
            let (rc, method) = match site { Some(ResourceAccessPoint::Function(f)) => (f.rc_call, f.call_receiver.is_some()), _ => (body.model.rc_calls.get(&at).copied(), false) };
            let named = |method| vd.callee_raps.get(&(key(info.callee?), info.operator, rc, method)).filter(|c| site.is_none_or(|s| c.name() == s.name()));
            site.and_then(|_| named(method)).or_else(|| named(false)).or_else(|| named(true)).or(site)
        };
        let mut rap = known.cloned().unwrap_or_else(|| {
            let name = if closure { format!("closure {}", info.name) } else { info.name.clone() };
            let next = self.next + self.made.len() as u64;
            let hash = *self.made.entry((name.clone(), info.is_macro)).or_insert(next);
            ResourceAccessPoint::Function(Function { call_kind: Some(info.kind), mir_result: false, mir_constructor: false, operator: info.operator, call_receiver: None,
                receiver_has_empty_args: false, inline_closure: false, callable_result: false, result_path: Vec::new(), result_is_resource: false, result_try: None,
                name, hash, rc_call: None, cast_to: None, inside: None, written: None, operator_phrase: None, chained_method: false })
        });
        if let ResourceAccessPoint::Function(f) = &mut rap {
            f.call_kind = Some(info.kind);
            // (`other::make`, as it is written.)
            if info.callee.is_some_and(|d| d.is_local()) && info.name.ends_with(&format!("::{}", f.name)) { f.name.clone_from(&info.name); }
        }
        Some(ResourceTy::Value(rap))
    }
}

/// What the page says of an arrow by itself.
fn event(what: What, from: ResourceTy, to: ResourceTy, id: usize) -> GivenArrow {
    use crate::svg_generator::data::{ImplicitRef, InteriorAccess, LoopHead, StoredIn};
    let call = matches!(&to, ResourceTy::Value(r) if r.is_fn());
    match what {
        What::Move => GivenArrow::Move { carried_with: None, from, to, is_partial: false, into_closure: false, loop_head: LoopHead::default(), via_try: None, break_alt: None, closure_value: false, id },
        What::Copy => GivenArrow::Copy { from, to, is_partial: false, into_closure: false, closure_value: false, into_ctor: None, break_alt: None, id },
        What::Lend { mutable: false } if call => GivenArrow::PassByStaticReference { from, to, implicit: ImplicitRef::No, interior: InteriorAccess::ReadOnly, pointee_interior_mut: false, stored_in: StoredIn::default(), break_alt: None, of_ref_var: false, deep: None, part: None, id },
        What::Lend { .. } if call => GivenArrow::PassByMutableReference { manually_takes: false, from, to, is_reborrow: false, ends_at_call: false, repointed_reborrow: false, reserved: false, implicit: ImplicitRef::No, stored_in: StoredIn::default(), break_alt: None, of_ref_var: false, deep: None, part: None, id },
        What::Lend { mutable: false } => GivenArrow::StaticBorrow { from, to, is_partial: false, is_reborrow: false, break_alt: None, via: None, id },
        What::Lend { .. } => GivenArrow::MutableBorrow { from, to, is_partial: false, is_reborrow: false, break_alt: None, via: None, id },
        What::Back { mutable: false } => GivenArrow::StaticDie { from, to, of_ref_var: false, id },
        What::Back { .. } => GivenArrow::MutableDie { from, to, of_ref_var: false, id },
    }
}

/// Every body's arrows. (`place`: the page's row of a row of the program.)
pub(super) fn arrows(bodies: &[SingleBody], vd: &VisualizationData, tips: &Tips, place: &dyn Fn(usize) -> usize) -> ModelArrows {
    let known = vd.call_raps.values().chain(vd.callee_raps.values()).chain(vd.macro_raps.values()).map(|f| *f.hash());
    let next = vd.timelines.keys().copied().chain(known).max().unwrap_or(0) + 1;
    let mut calls = Calls { vd, next, made: BTreeMap::new() };
    let mut out = ModelArrows::default();
    let given_back = |body: &SingleBody, l: Location| body.graph.rows.get(&l).map(|&r| place(r));
    // (A closure's number comes after that of the function around it.)
    let outer: BTreeSet<(usize, DefIndex)> = bodies.iter().flat_map(|b| b.graph.arrows.iter().filter_map(move |a| if let (Tip::Call(l), Tip::Caller) = (a.from, a.to) { Some((given_back(b, l)?, b.function.body.index)) } else { None })).collect();
    for body in bodies {
        let ix = body.function.body.index;
        for a in &body.graph.arrows {
            // (On the edge of a row stands what one function hands back. What a
            // closure written there gives goes to who calls the closure.)
            if let (Tip::Call(l), Tip::Caller) = (a.from, a.to) { if let Some(row) = given_back(body, l).filter(|&row| outer.iter().any(|&(at, o)| at == row && o < ix)) {
                out.to_caller.extend(a.at.iter().map(|at| (ix, at.1)));
                out.caller_rows.insert((ix, row));
                continue;
            } }
            arrow(&mut out, body, ix, a, &mut calls, tips, place);
        }
    }
    out
}

fn arrow(out: &mut ModelArrows, body: &SingleBody, ix: DefIndex, a: &Arrow, calls: &mut Calls<'_>, tips: &Tips, place: &dyn Fn(usize) -> usize) -> Option<()> {
    let column = |c: usize| Some(ResourceTy::Value(calls.vd.timelines.get(&body.graph.columns[c].drawn.hash)?.resource_access_point.clone()));
    let (tail, head) = (a.from, a.to);
    let dot = |t: Tip| if let Tip::Dot(c, d) = t { tips.get(&(ix, c, d)).map(|&(row, x, y)| (body.graph.columns[c].drawn.hash, row, x, y)) } else { None };
    // (A dot the page has no column for.)
    let ends = [tail, head].map(|t| (t, dot(t)));
    if ends.iter().any(|(t, d)| matches!(t, Tip::Dot(..)) && d.is_none()) { return None; }
    let [(_, from), (_, to)] = ends;
    let sides = [tail, head].map(|t| if let Tip::Dot(c, _) = t { column(c) } else { None });
    let [mut f, mut t] = sides;
    let called = |l: Location| body.graph.rows.get(&l).map(|&r| place(r));
    // It is on the row it arrives at; what a call gives, on the call's, if
    // that is above; to the caller, on the row it leaves.
    let mut row = to.or(from).map(|d| d.1);
    for (tip, side) in [(tail, &mut f), (head, &mut t)] {
        match tip {
            Tip::Call(l) => {
                *side = Some(calls.of(body, l)?);
                if tip == tail { let at = called(l)?; row = Some(row.map_or(at, |r| r.min(at))); }
            }
            Tip::Caller => *side = Some(ResourceTy::Caller),
            Tip::Dot(..) => {}
        }
    }
    let row = row?;
    let id = GIVEN_ARROW_IDS + out.events.len();
    for (hash, _, x, y) in [from, to].into_iter().flatten() {
        out.ends.insert((id, hash), x);
        if y != get_y_axis_pos(row) { out.end_ys.insert((id, hash), y); }
    }
    let mut identity = MarkIdentity::default();
    for e in &a.events { identity.effect(e.clone()); }
    let mut identity = identity.identity(ix.as_u32());
    identity.body = Some(ix.as_u32());
    for tip in [tail, head] { if let Tip::Call(l) = tip { identity.also("v2-call", format!("{}:{}:{}", ix.as_u32(), l.block.as_u32(), l.statement_index)); } }
    out.identities.insert(id, identity);
    if head == Tip::Caller { out.to_caller.extend(a.at.iter().map(|at| (ix, at.1))); out.caller_rows.insert((ix, row)); }
    out.events.push((row, if tail == Tip::Caller { let ResourceTy::Value(param) = t? else { return None }; GivenArrow::InitParam { param, id } } else { event(a.what, f?, t?, id) }));
    Some(())
}
