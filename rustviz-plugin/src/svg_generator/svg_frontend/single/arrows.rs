//! Staged construction of `ModelArrows` for `single.rs`.
//!
//! Splits `model_arrow_events` into typed per-body setup, raw endpoint resolution,
//! dot/type resolution, call-title & site binding, `GivenArrow` event construction
//! (transfers/borrows vs releases), override-title selection, note/logo finalization,
//! and folded call-to-call note attachment.

use super::*;
#[path = "call_input.rs"]
mod call_input;

// Walk a unique chain of direct installations back to the loan
// being released. Each step must be a dereference of the previous
// holder followed only by field projections. A row alone can't tell
// us which value reached this use (reassignments, joins, loops).
fn reborrowed_field(
    vd: &VisualizationData,
    body: &SingleBody,
    holder: &PlaceId,
    original: usize,
) -> Option<String> {
    use crate::facts::schema::EndProjection;
    let mut current = holder.clone();
    let mut seen = BTreeSet::new();
    let mut tail = Vec::new();
    let mut through: Option<&[usize]> = None;
    while seen.insert(current.clone()) {
        // A subsequent assignment to the parent reference does not
        // change which loan was reborrowed when this field was taken.
        let mut loans = vd.state_table.loans(body.function)
            .filter(|(id, loan)| loan.direct_holders.contains(&current)
                && through.is_none_or(|ids| ids.contains(id)));
        let (id, loan) = loans.next()?;
        if loans.next().is_some() || !loan.via_call.is_empty() { return None; }
        let mut place = loan.lender_place.clone()?;
        if id == original {
            if tail.is_empty() { return None; }
            place.projection.extend(tail);
            return loan.place_phrase(&place).map(|p| p.to_html());
        }
        let [EndProjection::Deref, fields @ ..] = place.projection.as_slice() else { return None };
        if !fields.iter().all(|p| matches!(p, EndProjection::Field(_))) { return None; }
        tail.splice(0..0, fields.iter().cloned());
        current = PlaceId::local(place.local);
        through = Some(loan.made_through.as_slice());
    }
    None
}

// This override carries its own qualifier instead of using paths[id].
const BRANCH_VALUE: &str = "On the path where it is the branch's value";

/// Entry point for model-arrow event construction across all rendered bodies.
pub(super) fn model_arrow_events(
    bodies: &[SingleBody],
    vd: &VisualizationData,
    body_cols: &BodyColumns<'_>,
    y_of: &dyn Fn(usize) -> Option<(usize, i64)>,
    col_dots: &BTreeMap<(rustc_hir::def_id::DefIndex, DotColumn, i64), Vec<(i64, i64)>>,
    site_dots: &SiteDots,
    doers: &Doers,
    contract: &mut contract::ContractState,
) -> ModelArrows {
    let mut st = ArrowEmitState::new(vd, body_cols, y_of, col_dots, site_dots, doers, contract);
    for body in bodies {
        collect_body_arrows(body, &mut st);
    }
    if std::env::var_os("RV3_ARROW_ENDPOINTS").is_some() {
        for u in &st.unbound { eprintln!("RV3_UNBOUND_ENDPOINT\t{u}"); }
    }
    st.into_model_arrows()
}

/// Shared cross-body inputs and output accumulators for `model_arrow_events`.
struct ArrowEmitState<'a> {
    vd: &'a VisualizationData,
    body_cols: &'a BodyColumns<'a>,
    y_of: &'a dyn Fn(usize) -> Option<(usize, i64)>,
    col_dots: &'a BTreeMap<(rustc_hir::def_id::DefIndex, DotColumn, i64), Vec<(i64, i64)>>,
    site_dots: &'a SiteDots,
    doers: &'a Doers,
    contract: &'a mut contract::ContractState,
    next_hash: u64,
    made: std::collections::HashMap<MadeFnKey, u64>,
    out: Vec<(usize, crate::svg_generator::data::GivenArrow)>,
    ends: BTreeMap<(usize, u64), i64>,
    titles: BTreeMap<usize, String>,
    instances: BTreeMap<usize, InstanceKey>,
    loans: BTreeMap<usize, Vec<usize>>,
    named_ends: BTreeMap<usize, bool>,
    paths: BTreeMap<usize, String>,
    parent_arrow_paths: BTreeMap<(rustc_hir::def_id::DefIndex, PlaceId, usize), String>,
    end_ys: BTreeMap<(usize, u64), i64>,
    arm_tracks: BTreeMap<usize, i64>,
    identities: BTreeMap<usize, Identity>,
    call_titles: BTreeMap<usize, String>,
    call_claims: BTreeMap<usize, String>,
    reference_arguments: BTreeMap<usize, (ReferenceArgument, Option<String>)>,
    call_store_notes: BTreeMap<usize, String>,
    logo_notes: BTreeMap<usize, Vec<crate::svg_generator::svg_frontend::statement::LogoNote>>,
    logos: Vec<(rustc_hir::def_id::DefIndex, usize, usize, LogoSites)>,
    returns: BTreeSet<usize>,
    caller_arrows: Vec<(rustc_hir::def_id::DefIndex, usize, usize, BTreeSet<Location>, String)>,
    unhomed: Vec<UnhomedResult>,
    handoffs: Vec<(rustc_hir::def_id::DefIndex, BTreeSet<Location>, BTreeSet<Location>)>,
    census: Vec<(rustc_hir::def_id::DefIndex, BTreeSet<Arrow>, BTreeMap<Arrow, &'static str>)>,
    unbound: Vec<String>,
    next_id: usize,
}

impl<'a> ArrowEmitState<'a> {
    fn new(
        vd: &'a VisualizationData,
        body_cols: &'a BodyColumns<'a>,
        y_of: &'a dyn Fn(usize) -> Option<(usize, i64)>,
        col_dots: &'a BTreeMap<(rustc_hir::def_id::DefIndex, DotColumn, i64), Vec<(i64, i64)>>,
        site_dots: &'a SiteDots,
        doers: &'a Doers,
        contract: &'a mut contract::ContractState,
    ) -> Self {
        let next_hash = vd.timelines.keys().copied()
            .chain(vd.call_raps.values().map(|f| *f.hash()))
            .chain(vd.callee_raps.values().map(|f| *f.hash()))
            .chain(vd.macro_raps.values().map(|f| *f.hash()))
            .max().unwrap_or(0) + 1;
        Self {
            vd, body_cols, y_of, col_dots, site_dots, doers, contract, next_hash,
            made: std::collections::HashMap::new(),
            out: Vec::new(),
            ends: BTreeMap::new(),
            titles: BTreeMap::new(),
            instances: BTreeMap::new(),
            loans: BTreeMap::new(),
            named_ends: BTreeMap::new(),
            paths: BTreeMap::new(),
            parent_arrow_paths: BTreeMap::new(),
            end_ys: BTreeMap::new(),
            arm_tracks: BTreeMap::new(),
            identities: BTreeMap::new(),
            call_titles: BTreeMap::new(),
            call_claims: BTreeMap::new(),
            reference_arguments: BTreeMap::new(),
            call_store_notes: BTreeMap::new(),
            logo_notes: BTreeMap::new(),
            logos: Vec::new(),
            returns: BTreeSet::new(),
            caller_arrows: Vec::new(),
            unhomed: Vec::new(),
            handoffs: Vec::new(),
            census: Vec::new(),
            unbound: Vec::new(),
            next_id: GIVEN_ARROW_IDS,
        }
    }

    fn into_model_arrows(self) -> ModelArrows {
        ModelArrows {
            events: self.out,
            ends: self.ends,
            titles: self.titles,
            call_titles: self.call_titles,
            call_claims: self.call_claims,
            reference_arguments: self.reference_arguments,
            call_store_notes: self.call_store_notes,
            instances: self.instances,
            loans: self.loans,
            named_ends: self.named_ends,
            end_ys: self.end_ys,
            arm_tracks: self.arm_tracks,
            identities: self.identities,
            paths: self.paths,
            logos: self.logos,
            returns: self.returns,
            caller_arrows: self.caller_arrows,
            logo_notes: self.logo_notes,
            
            
            census: self.census,
        }
    }
}

/// Where an arrow arrives, and the dots it leaves and arrives at. (None: it
/// comes from a call's ƒ.) `loan`: the one it brings or gives back, and where.
#[derive(Clone, Copy)]
struct OnItsWay { into: Location, tail: Option<(i64, i64)>, head: (i64, i64), loan: Option<(usize, Location)> }

/// Per-body state and lookup tables used while emitting model arrows for one `SingleBody`.
struct BodyArrowCtx<'b> {
    body: &'b SingleBody,
    drawn: BTreeSet<Arrow>,
    skipped: BTreeMap<Arrow, &'static str>,
    return_arms: Vec<(usize, usize, Leg)>,
    folded: Vec<(BTreeSet<Location>, BTreeSet<Location>, String, Option<PathQualifier>, Arrow, &'static str)>,
    from_call: Vec<(usize, BTreeSet<Location>)>,
    into_call: Vec<(usize, BTreeSet<Location>)>,
    moved_into_call: BTreeSet<(usize, String, String, Option<Location>)>,
    named_parts: BTreeSet<(&'b Location, &'b String)>,
    place_reads: BTreeSet<(&'b Location, &'b String)>,
    call_moves: BTreeMap<(usize, String, String, Option<Location>), BTreeSet<(Endpoint, Endpoint)>>,
    synth: Vec<(Arrow, String)>,
    synth_parts: Vec<(Arrow, String)>,
    part_arrows: Vec<(Arrow, PlaceId)>,
    /// The way of the arrow at hand, where no record of the model has it
    /// (`values_on_their_way`).
    way: Option<OnItsWay>,
}

impl<'b> BodyArrowCtx<'b> {
    fn part_words(&self, recs: &[&crate::facts::draw_model::ArrowRecord]) -> Option<String> {
        let get = |at: &Location| self.body.condition_parts.get(at).or_else(|| self.body.chain_parts.get(at));
        let words: Option<BTreeSet<&String>> = recs.iter()
            .map(|r| r.at.as_ref().and_then(get).or_else(|| r.consumer.as_ref().and_then(get)))
            .collect();
        words.filter(|w| w.len() == 1 && !recs.is_empty()).and_then(|w| w.first().map(|w| (*w).clone()))
    }

    fn bound_endpoint<'s>(&self, vd: &'s VisualizationData, body_cols: &'s BodyColumns<'s>, endpoint: &Endpoint) -> Option<(&'s ResourceAccessPoint, Option<&'b crate::facts::draw_model::PlaceModel>)> {
        let body = self.body;
        let rap = match endpoint {
            Endpoint::Place(_) => {
                let slot = body.model.endpoint_column(endpoint)?;
                body_cols.column_for_place(body.function.body, slot)
                    .or_else(|| endpoint.deref_base().and_then(|b| {
                        let b = body.model.endpoint_columns.get(&b).unwrap_or(&b);
                        body_cols.column_for_place(body.function.body, b)
                    }))?
            }
            Endpoint::Temporary(p) => body_cols.column_for_synthetic(body.function.body, p)?,
            Endpoint::Static(def) => body_cols.column_for_static(body.function.body, *def)?,
            _ => return None,
        };
        let place = body.model.column_place(
            vd.column_places.get(rap.hash()).map_or(&[], Vec::as_slice),
            vd.synthetic_places.get(rap.hash()),
        ).map(|(p, _)| p);
        Some((rap, place))
    }

    fn column_endpoint(&self, vd: &VisualizationData, body_cols: &BodyColumns<'_>, endpoint: &Endpoint) -> Option<ResourceTy> {
        self.bound_endpoint(vd, body_cols, endpoint).map(|(r, place)|
            ResourceTy::Value(typed_rap(r, &vd.state_table, self.body, place)))
    }

    fn dot_key_ep(&self, vd: &VisualizationData, body_cols: &BodyColumns<'_>, endpoint: &Endpoint) -> Option<DotColumn> {
        self.bound_endpoint(vd, body_cols, endpoint)
            .and_then(|(r, p)| p.map(|p| DotColumn(p.place_ix, *r.hash())))
    }

    fn column_local_ep(&self, vd: &VisualizationData, body_cols: &BodyColumns<'_>, endpoint: &Endpoint) -> Option<rustc_middle::mir::Local> {
        self.bound_endpoint(vd, body_cols, endpoint).and_then(|(_, place)| place)
            .and_then(|p| p.locals.iter().copied().next().filter(|_| p.locals.len() == 1))
    }

    fn function_endpoint(&self, st: &mut ArrowEmitState<'_>, endpoint: &Endpoint, is_result: bool, inline_at: Option<Location>) -> Option<ResourceTy> {
        let body = self.body;
        let vd = st.vd;
        let next_hash = st.next_hash;
        let made = &mut st.made;
        if let Some(key) = inline_at {
            let next = next_hash + made.len() as u64;
            let hash = *made.entry(MadeFnKey::InlineClosure(key)).or_insert(next);
            return Some(ResourceTy::Value(ResourceAccessPoint::Function(crate::svg_generator::data::Function {
                call_kind: Some(crate::facts::semantics::CallKind::Unknown), mir_result: false, mir_constructor: false, operator: false, call_receiver: None,
                receiver_has_empty_args: false, inline_closure: true, callable_result: false, result_path: Vec::new(), result_is_resource: false, result_try: None,
                name: INLINE_CLOSURE.to_owned(), hash, rc_call: None, cast_to: None, inside: None, written: None, operator_phrase: None,
                // (intR9: lfN's D22 field; an inline closure call is no method chain.)
                chained_method: false,
            })));
        }
        let at = endpoint.call_at()?;
        let info = body.model.calls.get(&at)?;
        let identity = info.kind;
        let named_call = identity == crate::facts::semantics::CallKind::Function;
        let def_key = |d: rustc_hir::def_id::DefId| (d.krate.as_u32(), d.index.as_u32());
        let walk_rap = (!endpoint.is_closure_call()).then(|| {
            if info.is_macro {
                info.macro_def.and_then(|d| vd.macro_raps.get(&def_key(d)))
            } else {
                let site_rap = vd.call_raps.get(&(def_key(body.function.body), at, info.operator));
                let rc = body.model.rc_calls.get(&at).copied();
                let is_method = site_rap.and_then(|r| match r {
                    ResourceAccessPoint::Function(f) => Some(f.call_receiver.is_some()),
                    _ => None,
                });
                info.callee.and_then(|d| {
                    let dk = def_key(d);
                    let site_rc = site_rap.and_then(|r| match r {
                        ResourceAccessPoint::Function(f) => Some(f.rc_call),
                        _ => None,
                    }).unwrap_or(rc);
                    is_method.and_then(|m| vd.callee_raps.get(&(dk, info.operator, site_rc, m)))
                        .or_else(|| vd.callee_raps.get(&(dk, info.operator, site_rc, false)))
                        .or_else(|| vd.callee_raps.get(&(dk, info.operator, site_rc, true)))
                        .filter(|c| site_rap.is_none_or(|s| c.name() == s.name()))
                }).or(site_rap)
            }
        }).flatten();
        let mut rap = walk_rap.cloned().unwrap_or_else(|| {
            let key = if endpoint.is_closure_call() {
                info.callee.map_or(MadeFnKey::Site(body.function.body.index, at), MadeFnKey::ClosureCallee)
            } else if let Some(d) = info.macro_def {
                MadeFnKey::Macro(d)
            } else if let Some(d) = info.callee {
                MadeFnKey::Callee(d, info.operator)
            } else {
                MadeFnKey::Site(body.function.body.index, at)
            };
            let next = next_hash + made.len() as u64;
            let hash = *made.entry(key).or_insert(next);
            let name = if endpoint.is_closure_call() { format!("closure {}", info.name) } else { info.name.clone() };
            ResourceAccessPoint::Function(crate::svg_generator::data::Function {
                call_kind: Some(identity), mir_result: is_result && named_call, mir_constructor: identity == crate::facts::semantics::CallKind::Constructor, operator: info.operator, call_receiver: None, receiver_has_empty_args: false,
                inline_closure: false, callable_result: false, result_path: Vec::new(), result_is_resource: false, result_try: None,
                name, hash, rc_call: None, cast_to: None, inside: None, written: None, operator_phrase: None, chained_method: false,
            })
        });
        if let ResourceAccessPoint::Function(ref mut f) = rap {
            f.call_kind = Some(if f.mir_constructor { crate::facts::semantics::CallKind::Constructor } else { identity });
            if is_result && named_call && !f.mir_constructor { f.mir_result = true; }
            // Preserve the written HIR path when `walk_rap` dropped a module
            // qualifier from a local callee (e.g. `other::String::from` -> `String::from`).
            if !info.is_macro && !info.operator && !endpoint.is_closure_call()
                && info.callee.is_some_and(|d| d.is_local())
                && info.name.ends_with(&format!("::{}", f.name))
            {
                f.name = info.name.clone();
            }
        }
        Some(ResourceTy::Value(rap))
    }

    fn skip(&mut self, arrow: &Arrow, why: &'static str) {
        if std::env::var_os("RV3_SKIP_DUMP").is_some() { eprintln!("RV3_SKIP {why} {:?}", arrow); }
        self.skipped.entry(arrow.clone()).or_insert(why);
    }
}

/// Identifies whether an arrow instance borrows directly from `body.model.arrows`
/// (preserving pointer identity for `contract::ArrowRef::Model`) or is a derived arrow.
enum InstanceArrow {
    Model(usize),
    Derived(Arrow),
}

/// Runs all arrow-emission stages for a single function body: parameter entry arrows
/// and instance collection, per-instance arrow emission, and folded logo-note attachment.
fn collect_body_arrows(body: &SingleBody, st: &mut ArrowEmitState<'_>) {
    let (mut bctx, model_instances) = prepare_body_arrow_inputs(body, st);
    for (kind, indices, alternatives, exec) in model_instances {
        let arrow: &Arrow = match &kind {
            InstanceArrow::Model(i) => &body.model.arrows[*i],
            InstanceArrow::Derived(a) => a,
        };
        process_arrow_instance(&mut bctx, st, arrow, &indices, alternatives, exec);
    }
    values_on_their_way(&mut bctx, st);
    attach_folded_logo_notes(&mut bctx, st);
}

/// The values that go from column to column through temporaries without one
/// (`graph_lines::through`): an arrow each, from the dot that lets the value go
/// to the dot that gets it, where no arrow takes it on already.
fn values_on_their_way(bctx: &mut BodyArrowCtx<'_>, st: &mut ArrowEmitState<'_>) {
    use crate::facts::graph_lines::ends::leads;
    use crate::facts::graph_lines::through::{How, Source};
    use crate::facts::left::is_part;
    let body = bctx.body;
    let ix = body.function.body.index;
    let body_cols = st.body_cols;
    let place = |p: &PlaceId| if body_cols.column_for_synthetic(body.function.body, p).is_some() { Endpoint::Temporary(p.clone()) } else { Endpoint::Place(p.clone()) };
    let gone: BTreeSet<(u64, i64, i64)> = st.out.iter().filter_map(|(row, e)| {
        let (from, to) = e.endpoints();
        if !matches!(rv_attrs::given_arrow_event_name(e), rv_attrs::MOVE | "copy") && !to.extract_rap().is_some_and(|r| r.is_fn()) && !matches!(to, ResourceTy::Caller) || matches!(e, GivenArrow::PassByStaticReference { .. } | GivenArrow::PassByMutableReference { .. }) { return None; }
        let hash = *from.extract_rap()?.hash();
        let y = st.end_ys.get(&(e.id(), hash)).copied().unwrap_or(get_y_axis_pos(*row));
        Some((hash, *st.ends.get(&(e.id(), hash))?, y))
    }).collect();
    // (And what is lent to whom: from each dot, and to each.)
    let lent: BTreeSet<(u64, u64, i64)> = st.out.iter().flat_map(|(row, e)| {
        let (from, to) = e.endpoints();
        let (Some(from), Some(to)) = (from.extract_rap(), to.extract_rap()) else { return Vec::new() };
        let y = |hash: u64| st.end_ys.get(&(e.id(), hash)).copied().unwrap_or(get_y_axis_pos(*row));
        vec![(*from.hash(), *to.hash(), y(*from.hash())), (*from.hash(), *to.hash(), y(*to.hash()))]
    }).collect();
    let mut have: BTreeSet<(u64, (i64, i64), u64, (i64, i64))> = BTreeSet::new();
    let end = |bctx: &BodyArrowCtx<'_>, st: &ArrowEmitState<'_>, ep: &Endpoint, at: Location, what: super::Does| {
        let n = bctx.dot_key_ep(st.vd, st.body_cols, ep)?;
        let (_, x, y, _) = *st.doers.get(&(ix, n.clone()))?.iter().find(|d| d.0 == at && d.3 == what)?;
        Some((n.1, (x, y)))
    };
    for w in &body.graph.ways {
        use super::Does;
        let Source::Column(from) = &w.from else { continue };
        let (from, to) = (place(from), place(&w.to));
        let (Some(tail), Some(head)) = (end(bctx, st, &from, w.out, Does::Something), end(bctx, st, &to, w.into, Does::Gets).or_else(|| end(bctx, st, &to, w.lent?, Does::Something))) else { continue };
        let Some(&row) = body.graph.rows.get(&w.into) else { continue };
        let known = if w.how.lends() { lent.contains(&(tail.0, head.0, tail.1.1)) || lent.contains(&(tail.0, head.0, head.1.1)) } else { gone.contains(&(tail.0, tail.1.0, tail.1.1)) };
        if tail.0 == head.0 || known || !have.insert((tail.0, tail.1, head.0, head.1)) { continue; }
        let arrow = match w.how {
            How::Move => Arrow::Move { from, to, row },
            How::Copy => Arrow::Copy { from, to, row },
            How::Shared => Arrow::Borrow { lender: from, holder: to, kind: "shared", row },
            How::Mut => Arrow::Borrow { lender: from, holder: to, kind: "mut", row },
        };
        bctx.way = Some(OnItsWay { into: w.into, tail: Some(tail.1), head: head.1, loan: None });
        process_arrow_instance(bctx, st, &arrow, &[], false, None);
        bctx.way = None;
    }
    // A call's result that goes into a value being built: from the call's ƒ.
    let signs: BTreeSet<(Location, u64)> = st.logos.iter().filter(|l| l.0 == ix).flat_map(|l| {
        let to: Vec<u64> = st.out.iter().filter(|e| e.1.id() == l.2).filter_map(|e| Some(*e.1.endpoints().1.extract_rap()?.hash())).collect();
        l.3.endpoint.iter().chain(&l.3.records).flat_map(|at| to.iter().map(|h| (*at, *h))).collect::<Vec<_>>()
    }).collect();
    for w in body.graph.ways.iter().filter(|w| w.from == Source::Call && w.lent.is_none()) {
        let to = place(&w.to);
        let Some(call) = body.model.calls.get(&w.out).filter(|c| c.protocol.is_none() && !c.is_macro) else { continue };
        let (Some(head), Some(&row)) = (end(bctx, st, &to, w.into, super::Does::Gets), body.graph.rows.get(&w.out)) else { continue };
        if call.name.is_empty() || body.model.macro_sites.contains_key(&w.out) || signs.contains(&(w.out, head.0)) || !have.insert((0, (w.out.block.as_u32().into(), w.out.statement_index as i64), head.0, head.1)) { continue; }
        bctx.way = Some(OnItsWay { into: w.into, tail: None, head: head.1, loan: None });
        process_arrow_instance(bctx, st, &Arrow::Move { from: body.model.call_endpoint(w.out), to, row }, &[], false, None);
        bctx.way = None;
    }
    // Their loans end where the value that holds them is used last: the one
    // it went into first, or one it was handed on to.
    let handed: Vec<(u64, u64)> = st.out.iter().filter_map(|(_, e)| { let (f, t) = e.endpoints(); (!matches!(e, GivenArrow::StaticDie { .. } | GivenArrow::MutableDie { .. })).then_some((*f.extract_rap()?.hash(), *t.extract_rap()?.hash())) }).collect();
    for crate::facts::graph_lines::ends::End { at, by, holder, lender, loan, .. } in &body.graph.back {
        let (from, to) = (place(holder), place(lender));
        let Some(head) = end(bctx, st, &to, *at, super::Does::GetsBack) else { continue };
        let mut holds: Vec<u64> = bctx.dot_key_ep(st.vd, st.body_cols, &from).map(|n| n.1).into_iter().collect();
        let mut i = 0;
        while i < holds.len() {
            let on = holds[i];
            for &(_, t) in handed.iter().filter(|x| x.0 == on) { if t != head.0 && !holds.contains(&t) { holds.push(t); } }
            i += 1;
        }
        let used = holds.iter().find_map(|h| st.doers.iter().filter(|(k, _)| k.0 == ix && k.1.1 == *h)
            .find_map(|(k, all)| all.iter().find(|d| d.0 == *by && d.3 == super::Does::Something).map(|d| (k.1.0, (*h, (d.1, d.2))))));
        let Some((from, tail)) = used.and_then(|(ix, tail)| Some((place(body.model.sites.places[ix.0 as usize].typed.first()?), tail))) else { continue };
        let Some(&row) = body.graph.rows.get(at) else { continue };
        if lent.contains(&(tail.0, head.0, head.1.1)) || !have.insert((tail.0, tail.1, head.0, head.1)) { continue; }
        bctx.way = Some(OnItsWay { into: *at, tail: Some(tail.1), head: head.1, loan: Some((*loan, *at)) });
        process_arrow_instance(bctx, st, &Arrow::Release { holder: Some(from), lender: Some(Lender::Column(to)), loan: *loan, row }, &[], false, None);
        bctx.way = None;
    }
    // Who gives a loan back has got it. Where no way of arrows leads from where
    // the loan starts to the holder, one goes from there to who gets it on that
    // row, and if no one does, to where the holder itself gets it: from the
    // column that had it last before.
    // (A call is one step on a way, by its row. One that only borrows has no
    // arrow in: its ƒ is on the lender's dot. What it borrows mutably it can
    // put something into: `list.push(x)`.)
    let arrows = |st: &ArrowEmitState<'_>, back: bool| -> Vec<((u64, usize), (u64, usize), i64)> {
        st.out.iter().filter(|(_, e)| matches!(e, GivenArrow::StaticDie { .. } | GivenArrow::MutableDie { .. }) == back && !matches!(e, GivenArrow::PassByStaticReference { .. })).filter_map(|(row, e)| {
            let (from, to) = e.endpoints();
            let (from, to) = (from.extract_rap()?, to.extract_rap()?);
            let node = |r: &ResourceAccessPoint| (*r.hash(), if r.is_fn() { *row } else { usize::MAX });
            let y = st.end_ys.get(&(e.id(), *from.hash())).copied().unwrap_or(get_y_axis_pos(*row));
            Some(if matches!(e, GivenArrow::PassByMutableReference { .. }) { (node(to), node(from), y) } else { (node(from), node(to), y) })
        }).collect()
    };
    let returned = arrows(st, true);
    let hash = |bctx: &BodyArrowCtx<'_>, st: &ArrowEmitState<'_>, p: &PlaceId| bctx.dot_key_ep(st.vd, st.body_cols, &place(p)).map(|n| n.1);
    for own_row in [true, false] {
        for e in &body.graph.back {
            let Some(tail) = end(bctx, st, &place(&e.lender), e.made, super::Does::Something) else { continue };
            if !hash(bctx, st, &e.holder).is_some_and(|h| returned.iter().any(|r| r.0.0 == h && r.1.0 == tail.0)) { continue; }
            // (The part that holds it before the whole.)
            let mut held: Vec<&PlaceId> = e.held.iter().filter(|h| own_row || is_part(h, &e.holder) || is_part(&e.holder, h)).collect();
            held.sort_by_key(|p| std::cmp::Reverse(p.projection.len()));
            for holder in held {
                let Some(to) = hash(bctx, st, holder) else { continue };
                let on = arrows(st, false);
                let mut met = vec![(tail.0, usize::MAX)];
                let mut i = 0;
                while i < met.len() {
                    for (from, to, y) in &on { if *from == met[i] && (i > 0 || *y == tail.1.1) && !met.contains(to) { met.push(*to); } }
                    i += 1;
                }
                let has = |bctx: &BodyArrowCtx<'_>, st: &ArrowEmitState<'_>, p: &PlaceId| hash(bctx, st, p).is_some_and(|h| h != tail.0 && met.contains(&(h, usize::MAX)));
                // (Or to a part of it, or to what it is a part of.)
                if e.held.iter().filter(|p| is_part(p, holder) || is_part(holder, p)).chain([holder]).any(|p| has(bctx, st, p)) { continue; }
                // (The first it gets from there on: `*x += 1` further down
                // changes what it points to.)
                // (Or where a call puts it in.)
                let first = |what: super::Does| st.doers.iter().filter(|(k, _)| k.0 == ix && k.1.1 == to).flat_map(|(_, all)| all)
                    .filter(|d| d.3 == what && d.2 >= tail.1.1 && leads(&body.graph.onward, e.made, d.0)).min_by_key(|d| (d.2, d.1, d.0)).copied();
                let into = first(super::Does::Gets).filter(|d| !own_row || d.2 == tail.1.1).or_else(|| first(super::Does::Something).filter(|_| !own_row));
                let Some((into, &row)) = into.and_then(|l| Some((l, body.graph.rows.get(&l.0)?))) else { continue };
                let before = e.held.iter().filter(|p| !own_row && has(bctx, st, p)).filter_map(|p| {
                    let h = hash(bctx, st, p)?;
                    let does = || st.doers.iter().filter(|(k, _)| k.0 == ix && k.1.1 == h).flat_map(|(_, all)| all);
                    // (Not one that got it together with it.)
                    if !does().any(|d| d.3 == super::Does::Gets && d.2 < into.2 && leads(&body.graph.onward, d.0, into.0)) { return None; }
                    does().filter(|d| d.3 == super::Does::Something && d.2 <= into.2 && leads(&body.graph.onward, d.0, into.0)).max_by_key(|d| (d.2, d.0)).map(|d| (d.2, d.1, p))
                }).max();
                let (out, lender) = before.map_or((tail.1, &e.lender), |(y, x, p)| ((x, y), p));
                bctx.way = Some(OnItsWay { into: into.0, tail: Some(out), head: (into.1, into.2), loan: Some((e.loan, e.made)) });
                process_arrow_instance(bctx, st, &Arrow::Borrow { lender: place(lender), holder: place(holder), kind: if e.mutable { "mut" } else { "shared" }, row }, &[], false, None);
                bctx.way = None;
            }
        }
    }
}

/// Stage 1: emits parameter entry arrows from the caller, builds per-body read/move/temp
/// lookup tables, and collects and sorts the deduplicated arrow instances to emit.
fn prepare_body_arrow_inputs<'b>(
    body: &'b SingleBody,
    st: &mut ArrowEmitState<'_>,
) -> (BodyArrowCtx<'b>, Vec<(InstanceArrow, Vec<usize>, bool, Option<(usize, usize)>)>) {
    let body_cols = st.body_cols;
    let y_of = st.y_of;
    let site_dots = st.site_dots;
    let out = &mut st.out;
    let ends = &mut st.ends;
    let end_ys = &mut st.end_ys;
    let identities = &mut st.identities;
    let contract = &*st.contract;
    let next_id = &mut st.next_id;
    let unbound = &mut st.unbound;
    let vd = st.vd;
    let bound_endpoint = |endpoint: &Endpoint| -> Option<(&ResourceAccessPoint, Option<&crate::facts::draw_model::PlaceModel>)> {
        let rap = match endpoint {
            Endpoint::Place(_) => {
                let slot = body.model.endpoint_column(endpoint)?;
                body_cols.column_for_place(body.function.body, slot)
                    .or_else(|| endpoint.deref_base().and_then(|b| {
                        let b = body.model.endpoint_columns.get(&b).unwrap_or(&b);
                        body_cols.column_for_place(body.function.body, b)
                    }))?
            }
            Endpoint::Temporary(p) => body_cols.column_for_synthetic(body.function.body, p)?,
            Endpoint::Static(def) => body_cols.column_for_static(body.function.body, *def)?,
            _ => return None,
        };
        let place = body.model.column_place(
            vd.column_places.get(rap.hash()).map_or(&[], Vec::as_slice),
            vd.synthetic_places.get(rap.hash()),
        ).map(|(p, _)| p);
        Some((rap, place))
    };
    // A parameter's value comes from the caller: the default's L into
    // its first dot.
    for place in body.model.places.values() {
        let name = &place.name;
        let Some(b) = place.boundaries.iter().find(|b| b.structure == "fn_entry" && b.effects.contains(&Fx::Init)) else { continue };
        // (txfix16 C037: the column as its dot words it, from the MIR
        // type, `typed_rap`: a generic `T` parameter is "bound to a value
        // from the caller", not said to take ownership of a resource its
        // concrete type may not have, `ignore(r)` with `r: &String`.)
        let Some(param) = body.model.sites.places[place.place_ix.0 as usize].typed.iter()
            .find_map(|p| body_cols.column_for_place(body.function.body, p))
            .map(|rap| super::typed_rap(rap, &vd.state_table, body, Some(place))) else { continue };
        let Some((r, y)) = y_of(b.row) else { continue };
        let id = *next_id;
        *next_id += 1;
        match painted_end(&body.model, site_dots.get(&(body.function.body.index, DotColumn(place.place_ix, *param.hash()))), std::slice::from_ref(&b.sites), y) {
            Ok((x, dy)) => {
                ends.insert((id, *param.hash()), x);
                if dy != y { end_ys.insert((id, *param.hash()), dy); }
            }
            Err(why) => unbound.push(format!("{}\t(caller)>{name}@{}\tto\t{why}", body.model.function, b.row)),
        }
        let mut identity = MarkIdentity::default();
        identity.boundary(&body.model, b);
        identity.origin("fn_entry");
        if contract.enabled() { identity.marks.push(contract::MarkHandle::Param { body: body.function.body.index.as_u32(), name: param.name().to_string() }.token()); }
        let mut identity = identity.identity(body.function.body.index.as_u32());
        if let [p] = body.model.sites.places[place.place_ix.0 as usize].typed.as_slice() {
            if p.projection.is_empty() && !param.is_ref() {
                use crate::svg_generator::svg_frontend::statement::Seg;
                let token = text_claims::Binding::Argument.token(body, p.local, param.name());
                identity.claims(&[Seg { tokens: vec![token], ..Default::default() }]);
            }
        }
        identities.insert(id, identity);
        out.push((r, crate::svg_generator::data::GivenArrow::InitParam { param, id }));
    }
    if std::env::var_os("RV3_ARROWS_DUMP").is_some() {
        for arrow in &body.model.arrows { eprintln!("RV3_ARROWS_DUMP fn {} {:?}", body.fn_line, arrow); }
        for rec in &body.model.arrow_records { eprintln!("RV3_RECORD_DUMP fn {} body {} {:?} at {:?} place {:?} label {:?} projected {} transfer {} edge {:?} call {:?} from_call {:?} via {:?} staged_branch_result {} dest {:?} call_result {:?} effect {:?}",
            body.fn_line, rec.body, rec.arrow, rec.at, rec.place, rec.place_label, rec.projected, rec.transfer, rec.edge, rec.call, rec.from_call, rec.via, rec.staged_branch_result, rec.destination_label, rec.call_result, rec.effect); }
        for t in &body.model.transfers { eprintln!("RV3_TRANSFER_DUMP fn {} {:?}", body.fn_line, t); }
        for t in &body.model.transfer_inventory { eprintln!("RV3_INVENTORY_DUMP fn {} {:?}", body.fn_line, t); }
    }
    // (RV3_CONTRACT: the model arrows drawn, and why each other one isn't.)
    let drawn: BTreeSet<Arrow> = BTreeSet::new();
    let skipped: BTreeMap<Arrow, &'static str> = BTreeMap::new();
    // (Each arrow to the caller with the one path it returns on: id,
    // row, the path's branches and arms.)
    let return_arms: Vec<(usize, usize, Leg)> = Vec::new();
    // D43: the transfers from a call into a call (no column at either
    // end), by the MIR locations of the producing calls and of the
    // receiving one, with their titles; and the drawn arrows that leave
    // a call, by its location.
    // (Each with its arrow's event kind, for its receiving call's ƒ.)
    let folded: Vec<(BTreeSet<Location>, BTreeSet<Location>, String, Option<PathQualifier>, Arrow, &'static str)> = Vec::new();
    let from_call: Vec<(usize, BTreeSet<Location>)> = Vec::new();
    let into_call: Vec<(usize, BTreeSet<Location>)> = Vec::new();
    // (D46: the columns drawn going into each call, by row.)
    // (One move, one arrow: the MIR places already drawn moving into a
    // call, by row. `drop(sl.a)` is `_3 = move (_1.0)` then `drop(move
    // _3)`, and the model files the statement and the call's operand as
    // two records of one move; `return s + "?"` likewise, `s>+` beside
    // `s>add`. The first one drawn stands for it. A move is one per call
    // occurrence it reaches, `consumer`: `take(s)` and `drop(s)` on one
    // row, in two arms, are two moves.)
    let moved_into_call: BTreeSet<(usize, String, String, Option<Location>)> = BTreeSet::new();
    // (K9: one read out of a temporary that holds a call's result can
    // have two records, by the MIR location and place they read: the
    // call result's (`res` of `let Ok(v) = res()`) and the place's
    // (`(res() as Ok).0`). One arrow is drawn: the call result's where it
    // names the part it takes, "the Ok payload of the value returned by
    // `res`" (D52), else the place's, "Partial move from (temporary)".)
    let reads = |call: bool, projected: bool| body.model.arrow_records.iter()
        .filter(move |r| r.from_call.is_some() == call && (!call || r.projected == projected) && matches!(r.arrow, Arrow::Move { .. } | Arrow::Copy { .. }))
        .filter(|r| r.source_place.as_ref().is_some_and(|p| body.drops.is_temp(p.local)))
        .filter_map(|r| r.at.as_ref().zip(r.place.as_ref())).collect::<BTreeSet<(&Location, &String)>>();
    let (named_parts, place_reads) = (reads(true, true), reads(false, false));
    // (The columns each such move into a call is drawn from, and the
    // call, by the same key.)
    let mut call_moves: BTreeMap<(usize, String, String, Option<Location>), BTreeSet<(Endpoint, Endpoint)>> = BTreeMap::new();
    for arrow in &body.model.arrows {
        let Arrow::Move { from, to, .. } = arrow else { continue };
        if !to.is_call() { continue; }
        for r in body.model.records_of(arrow) {
            let Some(p) = r.place.clone() else { continue };
            call_moves.entry((arrow_row(arrow), p, r.place_label.clone().unwrap_or_else(|| body.model.endpoint_wording(from).to_owned()), call_occurrence(r).or_else(|| to.call_at())))
                .or_default().insert((from.clone(), to.clone()));
        }
    }
    // (M0: the model arrows drawn, by identity, for the dispositions.)
    // D42: a call's result held by a compiler temporary (`t.summarize()` in
    // `println!`) is drawn into the temporary's column, from the call.
    let synth: Vec<(Arrow, String)> = body.model.temporaries.values()
        .filter_map(|t| t.returned_by.as_ref().zip(t.returned_by_call).filter(|(c, _)| !t.iterator && !c.ends_with('!')
            && !crate::facts::draw_model::macro_creates(c) && !c.is_empty()).map(|(c, call_at)| (t, c, call_at)))
        .filter(|(t, _, _)| !body.model.arrows.iter().any(|a| matches!(a, Arrow::Move { to, row, .. }
            if to.place().is_some_and(|p| p.local.index() == t.local && p.projection.is_empty()) && *row == t.row)))
        .filter_map(|(t, c, call_at)| {
            let temp_place = PlaceId::local(rustc_middle::mir::Local::from_usize(t.local));
            let (_, column) = bound_endpoint(&Endpoint::Temporary(temp_place.clone()))?;
            // A temporary can hold an earlier call's result because a
            // place moved into it. Only a store by the call itself gets
            // a result arrow. Anchor that arrow to the call's own Init,
            // even when the enclosing expression ends at a later drop.
            let mut row = t.row;
            if !t.created_at.contains(&call_at) { return None; }
            if let Some(place) = column {
                let mut receipts = place.boundaries.iter()
                    .filter(|b| b.at == Some(call_at) && b.effects.contains(&Fx::Init))
                    .map(|b| b.row);
                if let Some(first) = receipts.next().filter(|r| receipts.all(|s| s == *r)) {
                    row = first;
                }
            }
            Some((Arrow::Move { from: body.model.call_endpoint(call_at), to: Endpoint::Temporary(temp_place), row }, c.clone()))
        }).collect();
    // (vfix5: the `&&`/`||` part each such temporary is made in, by
    // where it is given its value.)
    let synth_parts: Vec<(Arrow, String)> = synth.iter().filter_map(|(a, _)| {
        let Arrow::Move { to: Endpoint::Temporary(p), .. } = a else { return None };
        let t = body.model.temporaries.get(&p.local.index())?;
        let words: BTreeSet<&String> = t.created_at.iter().map(|at| body.condition_parts.get(at)).collect::<Option<_>>()?;
        (words.len() == 1).then(|| (a.clone(), words.first().map(|w| (*w).clone()))).and_then(|(a, w)| Some((a, w?)))
    }).collect();
    // D42: a whole copy or move carries each drawn field along
    // (`whole_part_transfers`): an arrow per field, as rv3 drew it.
    let part_arrows: Vec<(Arrow, PlaceId)> = body_cols.body_places(body.function.body).into_iter()
        .flat_map(|(field, _)| whole_part_transfers(body, body_cols, &field).into_iter().map(move |t| (field.clone(), t)))
        .map(|(field, (parent, dest, row, copy))| (
            if copy { Arrow::Copy { from: Endpoint::Place(field), to: Endpoint::Place(dest), row } }
            else { Arrow::Move { from: Endpoint::Place(field), to: Endpoint::Place(dest), row } },
            parent,
        )).collect();
    // geo6 (d), D50: one drawn arrow per instance of a model arrow (one
    // per distinct effect, `ArrowInstance`), with only its records, and
    // where it runs (`ArrowInstance::exec`; a synthesized arrow's, its
    // records' first).
    let mut model_instances: Vec<(InstanceArrow, Vec<usize>, bool, Option<(usize, usize)>)> = Vec::new();
    let mut release_columns = BTreeMap::new();
    for instance in &body.model.arrow_instances {
        let arrow = &body.model.arrows[instance.arrow];
        // Registration can intentionally draw several compiler locals in
        // one column (including the repeated lowering of a guard binding).
        // Fold their releases by those registered places, retaining every
        // record and its exact endpoint. Distinct instance slots stay apart.
        let key = match arrow {
            Arrow::Release { holder: Some(holder), lender: Some(lender @ (Lender::Column(to) | Lender::Deref(to))), loan, row }
                if matches!(to, Endpoint::Place(_)) => {
                bound_endpoint(holder).and_then(|(_, p)| p).zip(bound_endpoint(to).and_then(|(_, p)| p))
                    .map(|(from, to)| (from.place_ix, to.place_ix, matches!(lender, Lender::Deref(_)),
                        body.loan_kinds.get(loan).copied(), *row, instance.slot))
            }
            _ => None,
        };
        if let Some(key) = key {
            if let Some(&index) = release_columns.get(&key) {
                let (_, records, _, exec): &mut (InstanceArrow, Vec<usize>, bool, Option<(usize, usize)>) = &mut model_instances[index];
                records.extend(&instance.records);
                *exec = (*exec).into_iter().chain(instance.exec).min();
                continue;
            }
            release_columns.insert(key, model_instances.len());
        }
        model_instances.push((InstanceArrow::Model(instance.arrow), instance.records.clone(), instance.folded, instance.exec));
    }
    call_input::combine(body,&mut model_instances);
    model_instances.sort_by(|(a, ..), (b, ..)| {
        let a = match a { InstanceArrow::Model(i) => &body.model.arrows[*i], InstanceArrow::Derived(a) => a };
        let b = match b { InstanceArrow::Model(i) => &body.model.arrows[*i], InstanceArrow::Derived(b) => b };
        arrow_presentation_cmp(&body.model, a, b)
    });
    model_instances.extend(synth.iter().map(|(a, _)| a).chain(part_arrows.iter().map(|(a, _)| a)).map(|a| {
        let recs: Vec<&crate::facts::draw_model::ArrowRecord> = body.model.records_of(a).collect();
        let indices: Vec<usize> = (0..body.model.arrow_records.len()).filter(|&i| recs.iter().any(|r| std::ptr::eq(*r, &body.model.arrow_records[i]))).collect();
        let exec = indices.iter().filter_map(|&i| body.model.record_exec.get(i).copied().flatten()).min();
        (InstanceArrow::Derived(a.clone()), indices, false, exec)
    }));
    let bctx = BodyArrowCtx {
        body, drawn, skipped, return_arms, folded, from_call, into_call,
        moved_into_call, named_parts, place_reads, call_moves, synth, synth_parts, part_arrows, way: None,
    };
    (bctx, model_instances)
}

/// Stage 3a output: raw endpoints, row/y coordinates, and projection/protocol flags
/// for an arrow instance before dot and `ResourceTy` resolution.
struct RawArrowEndpoints<'b> {
    recs: Vec<&'b crate::facts::draw_model::ArrowRecord>,
    try_call: Option<(String, Option<Location>)>,
    result_call: Option<String>,
    rec: Option<&'b crate::facts::draw_model::ArrowRecord>,
    via: Option<String>,
    named_phrase: Option<PlacePhrase>,
    named: Option<String>,
    to_place_phrase: Option<PlacePhrase>,
    to_place: Option<String>,
    unique: bool,
    from: Endpoint,
    to: Endpoint,
    is_release: bool,
    row: usize,
    projected_receiver: Option<PlacePhrase>,
    callable: Option<String>,
    inline_at: Option<Location>,
    loan_into_loop: bool,
    loop_iterator: Option<Endpoint>,
    tied_targets: Option<String>,
    r: usize,
    y: i64,
    t2_projected: bool,
    contract_from: Option<String>,
}

/// Stage 3b output: resolved `ResourceTy` endpoints, dot anchors, identity attributes,
/// and staging/call-chain metadata ready for event emission.
struct ResolvedArrow<'b> {
    recs: Vec<&'b crate::facts::draw_model::ArrowRecord>,
    try_call: Option<(String, Option<Location>)>,
    result_call: Option<String>,
    rec: Option<&'b crate::facts::draw_model::ArrowRecord>,
    via: Option<String>,
    named_phrase: Option<PlacePhrase>,
    named: Option<String>,
    to_place_phrase: Option<PlacePhrase>,
    to_place: Option<String>,
    unique: bool,
    row: usize,
    projected_receiver: Option<PlacePhrase>,
    callable: Option<String>,
    loop_iterator: Option<Endpoint>,
    tied_targets: Option<String>,
    r: usize,
    y: i64,
    contract_from: Option<String>,
    coercion: bool,
    from_base: ResourceTy,
    to_base: ResourceTy,
    from_name: String,
    to_name: String,
    written: Option<String>,
    below: bool,
    pattern: bool,
    capture_of: Option<String>,
    into_part: Option<PlacePhrase>,
    into_construct: Option<String>,
    from_fn: bool,
    to_fn: bool,
    call_to_call: bool,
    return_reborrow: bool,
    copied: bool,
    staged: bool,
    staged_binding: Option<crate::facts::draw_model::StagedBinding>,
    destination_part: Option<PlacePhrase>,
    from_ep: Endpoint,
    to_ep: Endpoint,
    target_callee: Option<String>,
    src_place: Option<String>,
    dst_place: Option<String>,
    source_places: Vec<PlaceId>,
    is_partial: bool,
    identity: Identity,
    from_sites: Vec<Vec<crate::facts::draw_model::sites::SiteId>>,
    to_sites: Vec<Vec<crate::facts::draw_model::sites::SiteId>>,
}

/// Conditions built into a title override have no separate paths entry.
/// An exit condition can include a particular loop visit, outside Leg.
enum MoveCondition {
    BranchValue,
    Exit(String),
}

/// Stage 3c output: allocated arrow id and cloned endpoints after deduplicating
/// repeated moves into calls, recording call-borrow titles, and binding dot coordinates.
struct PreparedArrow {
    condition: Option<MoveCondition>,
    id: usize,
    from: ResourceTy,
    to: ResourceTy,
    moved: Vec<(usize, String, String, Option<Location>)>,
}

/// Runs the six per-instance stages (3a–3f) for one arrow instance in `body`.
fn process_arrow_instance<'b>(
    bctx: &mut BodyArrowCtx<'b>,
    st: &mut ArrowEmitState<'_>,
    arrow: &Arrow,
    indices: &[usize],
    alternatives: bool,
    exec: Option<(usize, usize)>,
) {
    let Some(raw) = resolve_arrow_raw_endpoints(bctx, st, arrow, indices) else { return };
    let Some(resolved) = resolve_arrow_dots_and_types(bctx, st, arrow, raw, alternatives) else { return };
    let Some(mut prep) = prepare_arrow_call_titles_and_sites(bctx, st, arrow, &resolved) else { return };
    let ev = match arrow {
        Arrow::Release { lender, loan, .. } => build_release_event(bctx, st, arrow, lender, loan, &resolved, &prep),
        _ => build_transfer_or_borrow_event(bctx, st, arrow, &resolved, &prep),
    };
    build_arrow_override_title(bctx, st, arrow, &resolved, &mut prep, &ev);
    finalize_arrow_event_and_notes(bctx, st, arrow, indices, exec, &resolved, prep, ev);
}

/// Stage 3a: filters skipped/aliased records, resolves raw source and destination
/// `Endpoint`s (including try-calls, projected receivers, loop iterators, and temps),
/// and locates the arrow's source row and y-coordinate.
fn resolve_arrow_raw_endpoints<'b>(
    bctx: &mut BodyArrowCtx<'b>,
    st: &ArrowEmitState<'_>,
    arrow: &Arrow,
    indices: &[usize],
) -> Option<RawArrowEndpoints<'b>> {
    let body = bctx.body;
    let vd = st.vd;
    let body_cols = st.body_cols;
    let y_of = st.y_of;
    let col_dots = st.col_dots;
    let recs: Vec<&crate::facts::draw_model::ArrowRecord> = indices.iter().map(|&i| &body.model.arrow_records[i]).collect();
    // (bkfix 1, Book c10_02: a macro's own call handed a place, `p.y`
    // of `println!("{} {}", p.x(), p.y)`, that MIR names by the
    // enclosing value, `p`: drawn once, from that place's own column,
    // never as `p` passed. A place with no column of its own,
    // `self.data` through `self`, keeps its tr3 title.)
    if !recs.is_empty() && recs.iter().all(|r| drawn_by_alias(body, r, &|p: &PlaceId| vd.column_for_place(body.function.body, p).is_some())) {
        bctx.skip(arrow, "macro_alias");
        return None;
    }
    // (A reference to a constant holds no loan: nothing is released.)
    // (D34: nor does a holder's reborrow of static data, `*t` of a
    // string literal's reference.)
    if matches!(arrow, Arrow::Release { loan, .. } if vd.state_table.static_data(body.function, *loan)) {
        bctx.skip(arrow, "constant");
        return None;
    }
    // (A call's result exists only where the call returns: a
    // normal return edge, not `std::process::exit`.)
    // D42: a `?`'s success value (the desugaring's `Continue(val)`, no
    // column of its own) comes from the call the student wrote as
    // the `?`'s operand: drawn from that call, as rv3 drew it.
    let try_call = recs.iter().find_map(|r| r.source_place.as_ref().filter(|p| p.projection.is_empty())
        .and_then(|p| body.try_payloads.get(&p.local)).and_then(|(_, _, call, call_at, _)| Some((call.clone()?, *call_at))));
    let result_call = recs.iter().filter(|r| r.edge.is_some())
        .find_map(|r| r.from_call.clone().or_else(|| r.call.clone()))
        .or_else(|| bctx.synth.iter().find(|(a, _)| a == arrow).map(|(_, c)| c.clone()))
        .or_else(|| try_call.as_ref().map(|(c, _)| c.clone()));
    let rec = recs.iter().find(|r| r.call_result.as_ref().is_some_and(|o| !o.projection.is_empty() || o.borrow.is_some()))
        .or_else(|| recs.iter().find(|r| r.from_call.is_some() || r.via.is_some() || r.call.is_some() || r.projected))
        .or(recs.first()).copied();
    let via = recs.iter().find_map(|r| r.via.clone());
    // The place the record names, when the column it's drawn on is
    // another (a pointee `*b` drawn on `b`'s column, a field `p.a`
    // moved out of `p`), as the source writes it (`self.n`, not
    // `(*self).n`), compared with the drawn column below. A label
    // with no source form (`arr[_]`, `(opt as Some).0`) isn't named:
    // the title says it's part of the column.
    let named_phrase = rec.filter(|r| r.projected && matches!(arrow, Arrow::Move { .. } | Arrow::Copy { .. } | Arrow::Borrow { .. } | Arrow::Return { .. }))
        .and_then(|r| payload_source_phrase(body, arrow).or_else(|| r.place_words.clone()));
    let named = named_phrase.as_ref().map(PlacePhrase::to_plain);
    let to_place_phrase = match arrow {
        // (lfJ, K14: `*()` is the `*` operator's call, no place.)
        Arrow::Move { to, .. } | Arrow::Copy { to, .. } | Arrow::Borrow { holder: to, .. } if to.is_deref() =>
            to.place().and_then(|p| body.model.place_phrase(p)).cloned(),
        _ => None,
    };
    let to_place = to_place_phrase.as_ref().map(PlacePhrase::to_plain);

    let unique = rec.is_some_and(|r| r.transfer_kind() == TransferKind::Borrow(LoanKind::Unique))
        || matches!(arrow, Arrow::Borrow { kind, .. } if LoanKind::from_fact(kind) == LoanKind::Unique);
    let (from, to) = match arrow {
        Arrow::Move { from, to, .. } | Arrow::Copy { from, to, .. } => (from.clone(), to.clone()),
        Arrow::Return { from, .. } => (from.clone(), Endpoint::Caller),
        Arrow::Borrow { lender, holder, .. } => (lender.clone(), holder.clone()),
        Arrow::Release { holder: Some(holder), lender: Some(Lender::Column(l) | Lender::Deref(l)), .. }
            if matches!(l, Endpoint::Place(_)) => (holder.clone(), l.place().zip(holder.place())
                .and_then(|(l, h)| body.model.lent_part(l, h)).map_or_else(|| l.clone(), Endpoint::Place)),
        _ => return None,
    };
    let is_release = matches!(arrow, Arrow::Release { .. });
    let from = match &try_call {
        Some((_, Some(call_at))) if bctx.bound_endpoint(st.vd, st.body_cols, &from).is_none() && !to.is_call() => body.model.call_endpoint(*call_at),
        _ => from,
    };
    // D13: an arrow to or from a call the desugaring makes (the
    // `for` loop's `into_iter`/`next`, a closure's `Fn*` dispatch,
    // `?`'s `branch`/`from_residual`, an implicit `index` or `deref`)
    // is folded into the written construct's mark; a `()` handed
    // back to the caller isn't drawn.
    let row = arrow_row(arrow);
    // (A closure call's result is stated on the written call's mark,
    // the called closure's dot, or on its destination's bind.)
    // D42: a column lent through a deref coercion (`largest(&v)`
    // passes `&v` as a `&[T]`): lent to the written call the coerced
    // reference goes to, through the desugaring's `deref` calls.
    let mut projected_receiver = None;
    let to = if matches!(arrow, Arrow::Borrow { .. }) && bctx.bound_endpoint(st.vd, st.body_cols, &from).is_some() && bctx.bound_endpoint(st.vd, st.body_cols, &to).is_none()
        && protocol_of_endpoint(body, &to) == Some(Protocol::Deref) {
        let mut next = to.clone();
        let mut into: BTreeSet<Location> = recs.iter().filter_map(|r| r.consumer.clone())
            .chain(next.call_at()).collect();
        for _ in 0..4 {
            let by_occurrence = body.model.arrow_records.iter().find_map(|r| match &r.arrow {
                Arrow::Move { from: f, to: t, row: r_row } if *r_row == row && f.call_at().is_some_and(|at| into.contains(&at)) => {
                    projected_receiver = r.place_words.clone();
                    Some((t.clone(), r.consumer.clone()))
                }
                _ => None,
            });
            let Some((n, consumer)) = by_occurrence.or_else(|| body.model.arrows.iter().find_map(|a| match a {
                Arrow::Move { from: f, to: t, row: r } if *r == row && *f == next && *t != next => Some((t.clone(), None)),
                _ => None,
            })) else { break };
            next = n;
            into = consumer.into_iter().chain(next.call_at()).collect();
            if protocol_of_endpoint(body, &next) != Some(Protocol::Deref) { break; }
        }
        if next.is_call() && protocol_of_endpoint(body, &next).is_none() { next } else { to }
    } else { to };
    // D40.1: a closure call's result is drawn from the closure's
    // column, the way a function call's result is drawn from its
    // callee (the value `f` returns).
    let callable_place: Option<PlaceId> = recs.iter().find_map(|r| r.callable_place.clone())
        .filter(|p| bctx.bound_endpoint(st.vd, st.body_cols, &Endpoint::Place(p.clone())).is_some() && bctx.bound_endpoint(st.vd, st.body_cols, &from).is_none() && protocol_of_endpoint(body, &from).is_some());
    let callable: Option<String> = callable_place.as_ref().and_then(|p| body.model.place_wording(p).map(str::to_owned));
    let from = callable_place.as_ref().map_or(from, |p| Endpoint::Place(p.clone()));
    // (lfQ, R7: an inline closure's call result, `(|| 7)()`, has no
    // column to come from: it comes from its own function node, the
    // way a function call's result comes from its callee's.)
    let inline_at = (callable.is_none() && bctx.bound_endpoint(st.vd, st.body_cols, &from).is_none()).then(|| recs.iter()
        .find(|r| r.inline_closure).and_then(|r| r.producer_at().copied())).flatten();
    // D42/D22 (Book c8_15): what a `for` loop takes into its iterator
    // goes into the compiler temporary that holds it, a drawn column,
    // by the loop's call occurrence (`TempPlaceModel::for_loop_call`);
    // the call itself (`into_iter`) is the loop's, folded (D13).
    let loop_temps: Vec<&crate::facts::draw_model::TempPlaceModel> = if matches!(arrow, Arrow::Move { .. } | Arrow::Copy { .. })
        && bctx.bound_endpoint(st.vd, st.body_cols, &from).is_some() && bctx.bound_endpoint(st.vd, st.body_cols, &to).is_none() {
        let calls: BTreeSet<Location> = recs.iter().filter_map(|r| call_occurrence(r)).chain(recs.iter().filter_map(|r| r.at.clone())).collect();
        body.model.temporaries.values().filter(|t| t.for_loop_call.into_iter().chain(t.for_loop_inputs.iter().copied())
            .any(|c| calls.contains(&c))).collect()
    } else { Vec::new() };
    // (A loan into what the loop takes, `for r in [&e, &g]`: the
    // loop's iterator holds it, its call mark says so, D22.)
    let loan_into_loop = matches!(arrow, Arrow::Borrow { .. }) && recs.iter().any(|r| into_loop(body, r));
    // (The column a temporary is drawn as, by its MIR local, K9.)
    let temp_column = |local: rustc_middle::mir::Local| -> Option<Endpoint> {
        let p = PlaceId::local(local);
        body_cols.column_for_synthetic(body.function.body, &p).map(|_| Endpoint::Temporary(p))
    };
    let loop_iterator = loop_temps.iter().find_map(|t| temp_column(rustc_middle::mir::Local::from_usize(t.local)));
    if !loop_temps.is_empty() && loop_iterator.is_none() { bctx.skip(arrow, "protocol"); return None; }
    let to = loop_iterator.clone().unwrap_or(to);
    // D42 (K9, lanerev §3.3): a value moved or copied into a value
    // that has no column (`<temp>`: an aggregate being built, a
    // macro's value) goes into the first temporary its MIR store goes
    // on into that is drawn as a column (`DropFacts::temps_from`),
    // when every record of the arrow says the same one.
    let to = if matches!(arrow, Arrow::Move { .. } | Arrow::Copy { .. })
        && matches!(to, Endpoint::Temporary(_) | Endpoint::Scrutinee(_))
        && bctx.bound_endpoint(st.vd, st.body_cols, &to).is_none()
    {
        let into: BTreeSet<Option<Endpoint>> = recs.iter().map(|r| r.effect.as_ref()
            .and_then(|e| body.drops.temps_from(e.occurrence.at).into_iter().find_map(temp_column))).collect();
        match into.into_iter().collect::<Vec<_>>().as_slice() {
            [Some(temp)] => temp.clone(),
            _ => to,
        }
    } else { to };
    // (CR16: a column passed to a literal pattern's comparison keeps
    // its mark, "passed to the pattern comparison"; only a call's
    // result handed to it, `s.as_str()` into `eq`, folds.)
    let from_has_column = bctx.bound_endpoint(st.vd, st.body_cols, &from).is_some()
        || recs.iter().any(|r| r.from_call.is_none()
            && r.from_places.iter().any(|p| bctx.bound_endpoint(st.vd, st.body_cols, &Endpoint::Place(p.clone())).is_some()));
    let skip_protocol = |ep: &Endpoint, is_from: bool| {
        let is_inline = is_from && (inline_at.is_some() || try_call.is_some() || bctx.synth.iter().any(|(a, _)| a == arrow));
        if is_inline || bctx.bound_endpoint(st.vd, st.body_cols, ep).is_some() { return false; }
        match protocol_of_endpoint(body, ep) {
            None | Some(Protocol::Pattern) => false,
            // Indexing receives its container borrow and index operand (drawn
            // as "the indexing `v[i]`"), while its returned element folds.
            // A closure call receives its arguments and self move/borrow (`eat()`,
            // `f()`), while its returned value comes from the closure column
            // or folds (`callable_place` above).
            Some(Protocol::Index | Protocol::Call) => is_from || !from_has_column,
            Some(Protocol::ForLoop) => is_from || !(loan_into_loop && recs.iter().all(|r| r.call.is_none())),
            Some(_) => true,
        }
    };
    if !is_release && (skip_protocol(&from, true) || skip_protocol(&to, false)) {
        bctx.skip(arrow, if recs.iter().any(|r| r.callable.is_some()) { "closure_call_result" } else { "protocol" });
        return None;
    }
    if to.is_caller() && bctx.bound_endpoint(st.vd, st.body_cols, &from).is_none() && body.model.return_is_unit { bctx.skip(arrow, "unit_return"); return None; }
    // (G5: what the holder of a result tied to several lenders by its
    // call's signature alone can refer to: the model's typed targets
    // of its reference there, else the lenders.)
    let tied_targets: Option<String> = match arrow {
        Arrow::Borrow { holder, .. } => recs.iter().find(|r| r.tied_lenders.len() > 1).map(|r| {
            bctx.bound_endpoint(st.vd, st.body_cols, holder).and_then(|(_, p)| p).and_then(|p| p.contents.iter()
                .filter(|((_, r), _)| *r == row).find_map(|(_, t)| t.as_ref()))
                .filter(|t| t.len() > 1).map(|t| titles::reference_target_labels(t).into_iter().collect::<Vec<_>>())
                .unwrap_or_else(|| r.tied_lenders.iter().map(|l| styled_name_html(l)).collect()).join(" or ")
        }),
        _ => None,
    };
    // D42 (cx-rv3-lfC N8): a value MIR stores into a `let` binding's
    // slot before the `let` finishes (`let n = loop { … break if d
    // { a } else { b } }`, S2) goes into the binding where its `let`
    // finishes, the binding's first dot: drawn there, as rv3 draws
    // it, when the binding has no dot on the store's row.
    let dotted = |ep: &Endpoint, row: usize| y_of(row).is_some_and(|(_, y)| bctx.dot_key_ep(st.vd, st.body_cols, ep)
        .is_some_and(|n| col_dots.contains_key(&(body.function.body.index, n, y))));
    let staged_row = recs.first().and_then(|r| r.staged_binding).map(|sb| sb.row)
        .filter(|&finish| recs.iter().all(|r| r.staged_binding.is_some_and(|sb| sb.row == finish)))
        .filter(|&finish| matches!(arrow, Arrow::Move { .. } | Arrow::Copy { .. }) && finish != row
            && bctx.bound_endpoint(st.vd, st.body_cols, &to).is_some() && !dotted(&to, row) && dotted(&to, finish)
            && bctx.bound_endpoint(st.vd, st.body_cols, &from).is_some() && dotted(&from, finish));
    let Some((r, y)) = y_of(staged_row.unwrap_or(row)) else { bctx.skip(arrow, "no_row"); return None };
    // (A projected place with a column of its own, `p.a`, is drawn
    // from that column; one with no column of its own, `(opt as
    // Some).0` or `o.0`, from the drawn column of its MIR place.)
    // (A pointee, `*b`, is never its reference's own column.)
    let own_column_place = |p: &PlaceId| !p.projection.contains(&crate::facts::schema::EndProjection::Deref)
        && !p.projection.iter().any(|e| matches!(e, crate::facts::schema::EndProjection::Downcast(_)))
        && bctx.bound_endpoint(vd, body_cols, &Endpoint::Place(p.clone())).is_some()
        // (What a call lends out of the whole it was given comes from the whole.)
        && rec.is_none_or(|r| r.via.is_none());
    let mut t2_projected = false;
    let mut contract_from: Option<String> = None;
    let from = match rec.filter(|_| named.is_some()).and_then(|r| r.source_place.as_ref()) {
        Some(p) if own_column_place(p) => Endpoint::Place(p.clone()),
        _ if bctx.bound_endpoint(st.vd, st.body_cols, &from).is_none() || matches!(from, Endpoint::Temporary(_)) => {
            if bctx.bound_endpoint(st.vd, st.body_cols, &from).is_none() {
                match rec.filter(|r| r.from_call.is_none())
                    .and_then(|r| r.from_places.iter().find(|p| bctx.bound_endpoint(st.vd, st.body_cols, &Endpoint::Place((*p).clone())).is_some()).cloned()) {
                    Some(base) => {
                        t2_projected = rec.is_some_and(|r| r.projected);
                        Endpoint::Place(base)
                    }
                    None => match rec.filter(|_| matches!(arrow, Arrow::Move { .. } | Arrow::Copy { .. } | Arrow::Borrow { .. }))
                        .and_then(|r| r.source_place.as_ref()).filter(|p| body.drops.is_temp(p.local))
                        .and_then(|p| temp_column(p.local))
                        .filter(|t| bctx.dot_key_ep(st.vd, st.body_cols, t).is_some_and(|n| col_dots.contains_key(&(body.function.body.index, n, y)))) {
                        Some(_) if recs.iter().all(|r| r.at.as_ref().zip(r.place.as_ref()).is_some_and(|k|
                            if r.from_call.is_none() { bctx.named_parts.contains(&k) } else { !r.projected && bctx.place_reads.contains(&k) })) => {
                            bctx.skip(arrow, "one_read_of_a_temporary");
                            return None;
                        }
                        Some(temp) if rec.is_some_and(|r| r.from_call.is_some()) => {
                            contract_from = endpoint_callee(&body.model, &from).map(str::to_owned);
                            temp
                        }
                        Some(temp) => {
                            t2_projected = rec.and_then(|r| r.source_place.as_ref()).is_some_and(|p| !p.projection.is_empty());
                            temp
                        }
                        None => from,
                    },
                }
            } else if matches!(arrow, Arrow::Move { .. } | Arrow::Copy { .. } | Arrow::Borrow { .. })
                && rec.and_then(|r| r.source_place.as_ref()).is_some_and(|p| body.drops.is_temp(p.local))
                && bctx.dot_key_ep(st.vd, st.body_cols, &from).is_some_and(|n| col_dots.contains_key(&(body.function.body.index, n, y)))
                && recs.iter().all(|r| r.at.as_ref().zip(r.place.as_ref()).is_some_and(|k|
                    if r.from_call.is_none() { bctx.named_parts.contains(&k) } else { !r.projected && bctx.place_reads.contains(&k) }))
            {
                bctx.skip(arrow, "one_read_of_a_temporary");
                return None;
            } else {
                from
            }
        }
        _ => from,
    };
    Some(RawArrowEndpoints {
        recs, try_call, result_call, rec, via, named_phrase, named, to_place_phrase, to_place,
        unique, from, to, is_release, row, projected_receiver, callable, inline_at,
        loan_into_loop, loop_iterator, tied_targets, r, y, t2_projected, contract_from,
    })
}

/// If a second arrow takes a field out of a drawn aggregate into
/// the binding, the input stops at the aggregate's own receipt.
/// A different-row staging dot still needs its original arrow.
fn aggregate_receipt(
    bctx: &BodyArrowCtx<'_>,
    st: &ArrowEmitState<'_>,
    arrow: &Arrow,
    recs: &[&crate::facts::draw_model::ArrowRecord],
    to: &Endpoint,
    y: i64,
) -> Option<(Endpoint, SiteId)> {
    let body = bctx.body;
    let model = &body.model;
    let at_receipt = |endpoint: Endpoint, receipt| {
        let column = bctx.dot_key_ep(st.vd, st.body_cols, &endpoint)?;
        let dots = st.site_dots.get(&(body.function.body.index, column))?;
        let mut sites = dots.iter().filter_map(|(&site, points)| {
            let SiteOrigin::Effect { effect, .. } = model.sites.get(site).origin else { return None };
            let id = &model.effect_ids[effect.0 as usize].0;
            (id.role == Fx::Init && id.occurrence.at == receipt
                && points.iter().any(|&(_, _, row, _)| row == y)).then_some(site)
        });
        let site = sites.next()?;
        sites.next().is_none().then_some((endpoint, site))
    };
    // The drawn destination can be the whole temporary. A record
    // following a field to its consumption on just one later match
    // arm cannot supply that common endpoint.
    if let Arrow::Move { from: Endpoint::Place(_), to: Endpoint::Temporary(dest), .. } = arrow {
        if !dest.projection.is_empty() || to.place() != Some(dest) || recs.is_empty() { return None; }
        let temp = model.temporaries.get(&dest.local.index())?;
        let &[receipt] = temp.created_at.as_slice() else { return None };
        let extracted = |store| model.arrow_instances.iter().any(|i| matches!(&model.arrows[i.arrow],
            Arrow::Move { from: Endpoint::Temporary(p), .. }
            if p.local == dest.local && !p.projection.is_empty()
                && i.records.iter().any(|&idx| model.arrow_records[idx].at == Some(store))));
        if !recs.iter().all(|r| r.effect.as_ref().is_some_and(|e|
            body.drops.temps_from(e.occurrence.at).contains(&dest.local))
            && r.destination_stores.iter().copied().any(extracted)) {
            return None;
        }
        return at_receipt(to.clone(), receipt);
    }
    let Arrow::Move { from: Endpoint::Place(_), to: Endpoint::Place(dest), .. } = arrow else { return None };
    if to.place() != Some(dest) { return None; }
    let via = |r: &crate::facts::draw_model::ArrowRecord| {
        let effect = r.effect.as_ref()?;
        let holder = body.drops.temps_from(effect.occurrence.at).into_iter().find(|&l|
            st.body_cols.column_for_synthetic(body.function.body, &PlaceId::local(l)).is_some())?;
        let temp = model.temporaries.get(&holder.index())?;
        let &[receipt] = temp.created_at.as_slice() else { return None };
        let mut stores = model.transfers.iter().filter(|t| t.staged
            && t.proof.store.as_ref() == Some(dest) && t.proof.effects.contains(effect))
            .filter_map(|t| t.proof.final_at);
        let store = stores.next()?;
        if !stores.all(|at| at == store) { return None; }
        let outgoing = model.arrow_instances.iter().any(|i| matches!(&model.arrows[i.arrow],
            Arrow::Move { from: Endpoint::Temporary(p), to: binding, .. }
            if p.local == holder && !p.projection.is_empty() && binding == to
                && i.records.iter().any(|&idx| model.arrow_records[idx].at == Some(store))));
        if !outgoing { return None; }

        // Only redirect an input that already reaches this binding
        // on the same physical row. In particular, different match
        // arms may take different fields on a later row.
        let binding = bctx.dot_key_ep(st.vd, st.body_cols, to)?;
        let receives = st.site_dots.get(&(body.function.body.index, binding))?;
        if !receives.iter().any(|(&site, points)| {
            let SiteOrigin::Effect { effect, .. } = model.sites.get(site).origin else { return false };
            let id = &model.effect_ids[effect.0 as usize].0;
            id.role == Fx::Init && id.occurrence.at == store
                && points.iter().any(|&(_, _, row, _)| row == y)
        }) { return None; }

        // The same dot can carry both Init and Move. The target of
        // this input is the Init, never the later extraction.
        let endpoint = Endpoint::Temporary(PlaceId::local(holder));
        at_receipt(endpoint, receipt)
    };
    let (first, rest) = recs.split_first()?;
    let target = via(first)?;
    rest.iter().all(|r| via(r).as_ref() == Some(&target)).then_some(target)
}

/// Stage 3b: checks endpoint dot presence and macro/tied-only filters, constructs
/// `ResourceTy` endpoints (annotating call/capture/constructor/Rc metadata), and
/// computes arrow identity attributes and endpoint sites.
fn resolve_arrow_dots_and_types<'b>(
    bctx: &mut BodyArrowCtx<'b>,
    st: &mut ArrowEmitState<'_>,
    arrow: &Arrow,
    raw: RawArrowEndpoints<'b>,
    alternatives: bool,
) -> Option<ResolvedArrow<'b>> {
    let body = bctx.body;
    let vd = st.vd;
    let col_dots = st.col_dots;
    let site_dots = st.site_dots;
    let RawArrowEndpoints {
        recs, try_call, result_call, rec, via, named_phrase, named, to_place_phrase, to_place,
        unique, from, to, is_release, row, projected_receiver, callable, inline_at,
        loan_into_loop, loop_iterator, tied_targets, r, y, t2_projected, contract_from,
    } = raw;
    let temp_column = |local: rustc_middle::mir::Local| -> Option<Endpoint> {
        let p = PlaceId::local(local);
        bctx.bound_endpoint(st.vd, st.body_cols, &Endpoint::Temporary(p.clone())).map(|_| Endpoint::Temporary(p))
    };
    let (to, receipt) = match aggregate_receipt(bctx, st, arrow, &recs, &to, y) {
        Some((holder, site)) => (holder, Some(site)),
        None => (to, None),
    };
    let coercion = rec.and_then(|r| r.loan).and_then(|loan| vd.state_table.loan(body.function, loan))
        .is_some_and(|info| info.deref_coercion);
    let from_shown = bctx.bound_endpoint(st.vd, st.body_cols, &from).map(|(r, _)| r.name().clone()).or_else(|| endpoint_shown(&body.model, &from));
    let named = named.filter(|label| !is_release && (coercion || from_shown.as_deref() != Some(label.as_str())));
    // A staging aggregate can have no column (for example the
    // tuple assembled on one arm before a destructuring binding).
    // Its operand still has a result statement. Use the existing
    // result-home machinery, retaining the temporary's MIR identity;
    // do not pretend that the nearby binding receives this operand.
    if let Some(temp) = rec.and_then(|r| r.destination_temp.as_ref())
        .filter(|p| temp_column(p.local).is_none()) {
        if let Some(what) = body.temp_sources.get(&temp.local) {
            let producer = rec.and_then(|r| r.from_call.as_ref()).expect("temporary result operand");
            // M0/txfix9: a projected part of a call's result (e.g. `move (_6.0: String)` for
            // `make_q().name`) is never described as the whole result moving into the temporary.
            let origin = rec.and_then(|r| r.call_result.as_ref()).filter(|o| !o.projection.is_empty() || o.borrow.is_some());
            let value = match origin {
                Some(origin) => {
                    let call = styled_name_html(crate::facts::draw_model::operator_written(producer)
                        .unwrap_or_else(|| producer.strip_suffix("()").unwrap_or(producer)));
                    let part = match &origin.part {
                        Some(part) => with_code_spans(part).replace("{call}", &call),
                        None if origin.projection.is_empty() => format!("the {}", crate::facts::draw_model::result_noun_words("value", producer, &|n| styled_name_html(n))),
                        None => format!("part of the {}", crate::facts::draw_model::result_noun_words("value", producer, &|n| styled_name_html(n))),
                    };
                    match origin.borrow {
                        Some("mut") => format!("a mutable reference to {part}"),
                        Some(_) => format!("a shared reference to {part}"),
                        None => part,
                    }
                }
                None => format!("the {}", crate::facts::draw_model::result_noun_words("value", producer, &|n| styled_name_html(n))),
            };
            let how = if rec.is_some_and(|r| r.copy_value == Some(true)) { "copied" } else { "moved" };
            let title = if how=="moved" && origin.is_none() && rec.and_then(|r|r.at).is_some_and(|at|body.flow.indirect_store(at)) {
                let target = rec.and_then(|r| r.at).and_then(|at|
                    body.flow.slice_destination(&body.model, at, styled_name_html));
                match target {
                    Some(place) => format!("At the store, {value} moves into {place}"),
                    None => format!("At the store, {value} is moved into the place assigned through the temporary reference returned by {}", styled_name_html(what)),
                }
            } else {
                format!("When this operand is evaluated, {value} is {how} into the temporary created by {}", styled_name_html(what))
            };
            bctx.skip(arrow, "aggregate_temporary");
            bctx.folded.push((recs.iter().filter_map(|r| r.producer_at().copied()).collect(), BTreeSet::new(),
                title, None, arrow.clone(), rv_attrs::MOVE));
            return None;
        }
    }
    let to = rec.and_then(|r| r.destination_temp.as_ref()).and_then(|p| temp_column(p.local)).unwrap_or(to);
    // D42: a drawn place's value moved or copied into a struct
    // literal's field with a column of its own (`..user1`) goes into
    // that field's column (`Construction::fed`).
    let to = match arrow {
        Arrow::Move { .. } | Arrow::Copy { .. } => {
            let to_p = body.model.endpoint_column(&to);
            let from_p = body.model.endpoint_column(&from);
            body.model.constructions.iter().filter(|c| to_p == Some(&c.place) && arrow_row(arrow) == c_row(body, c))
                .flat_map(|c| &c.fed).find(|(source, _)| from_p == Some(source))
                .map_or(to, |(_, field)| Endpoint::Place(field.clone()))
        }
        _ => to,
    };
    // tr3: a copy or move into a part with no column of its own
    // (`h.r = t`, `whole.number = n`) ends on the column that
    // contains it, the part's deepest drawn container among the
    // facts' columns, and says it goes into the part.
    let mut into_part: Option<PlacePhrase> = None;
    // (Or through a reference that is such a part, `*slot.0 = x`.)
    let to = if matches!(arrow, Arrow::Copy { .. } | Arrow::Move { .. }) && bctx.bound_endpoint(st.vd, st.body_cols, &to).is_none() {
        if let Endpoint::Place(p) = &to {
            // Strip trailing Deref (`*slot.0` -> `slot.0`), but exclude
            // projections through Deref (`(*slot).0`) or enum Downcast.
            let mut proj = p.projection.clone();
            while proj.last() == Some(&crate::facts::schema::EndProjection::Deref) { proj.pop(); }
            // (A copied number that a value is made of: its text says so.)
            let lines = (matches!(arrow, Arrow::Move { .. })
                || bctx.bound_endpoint(st.vd, st.body_cols, &from).is_some_and(|(r, _)| r.is_ref()));
            let valid = !proj.is_empty()
                && (lines || !proj.iter().any(|e| matches!(e, crate::facts::schema::EndProjection::Downcast(_))));
            let mut container = None;
            if valid {
                while !proj.is_empty() {
                    proj.pop();
                    let cand = PlaceId { local: p.local, projection: proj.clone() };
                    let cand_ep = Endpoint::Place(cand);
                    if bctx.bound_endpoint(st.vd, st.body_cols, &cand_ep).is_some() { container = Some(cand_ep); break; }
                }
            }
            // (A store into a value that exists: not the `let` or the
            // aggregate that builds it, `let p = (a, b)`, whose own dot
            // says what it is built from.)
            let builds = |c: &Endpoint| recs.iter().any(|r| r.staged_binding.is_some()) || bctx.bound_endpoint(st.vd, st.body_cols, c).and_then(|(_, p)| p)
                .is_some_and(|p| p.boundaries.iter().any(|o| o.row == arrow_row(arrow) && o.effects.contains(&Fx::Init) && o.assigned_part.is_none()
                    && !matches!(o.structure, "fn_entry" | "fn_entry_field")));
            match container.filter(|c| lines || !builds(c)) {
                Some(c) => {
                    into_part = body.model.place_phrase(p).cloned().map(|mut ph| {
                        if let Some(crate::facts::place_wording::PhrasePart::Code(first)) = ph.parts.first_mut() {
                            *first = first.trim_start_matches('*').to_owned();
                            if first.is_empty() { ph.parts.remove(0); }
                        }
                        ph
                    });
                    c
                }
                None => to,
            }
        } else { to }
    } else { to };
    // D42: a column lent to a macro (`println!("{}", s)`) is drawn as rv3
    // draws it, the call's mark on the lender's dot; the macro's other
    // arrows (its result, its release) stay folded into that mark.
    let lent_to_macro = matches!(arrow, Arrow::Borrow { .. }) && bctx.bound_endpoint(st.vd, st.body_cols, &from).is_some() && endpoint_is_macro(&body.model, &to);
    // D46.1: a macro's value passed straight into a call the student
    // wrote (`RefCell::new(vec![1])`) is a result handed from call to
    // call (D43): stated on the receiving call's mark on its row, else
    // at D46's home there. (D21: `vec!` creates its value.)
    if !lent_to_macro && bctx.bound_endpoint(st.vd, st.body_cols, &from).is_none() && endpoint_is_macro(&body.model, &from) && to.is_call() && !endpoint_is_macro(&body.model, &to) {
        bctx.skip(arrow, "call_to_call");
        let from_callee = endpoint_callee(&body.model, &from).unwrap_or("");
        let to_callee = endpoint_callee(&body.model, &to).unwrap_or("");
        let value = crate::facts::draw_model::result_noun_words("value", from_callee, &|n: &str| styled_name_html(n));
        // (txfix14: a macro's value MIR moves into an aggregate built for
        // the argument, `Team { names: vec![], .. }.print_all()`: it is
        // a part of what the call gets, not the argument itself.)
        let into_aggregate = recs.iter().any(|r| {
            let (Some(consumer), Some(result)) = (r.consumer, r.call_result.as_ref().filter(|o| o.projection.is_empty() && o.borrow.is_none() && o.place.projection.is_empty())) else { return false };
            let args = body.local_call_args.get(&consumer);
            body.aggregated_into.get(&result.place.local).into_iter().flatten()
                .any(|built| args.is_some_and(|args| args.contains(&Some(*built))))
        });
        let text = if into_aggregate { format!("The {value} becomes part of the value passed to {}", styled_name_html(to_callee)) }
            else { format!("The {value} is passed to {}", styled_name_html(to_callee)) };
        bctx.folded.push((recs.iter().filter_map(|r| r.at.clone()).collect(), recs.iter().filter_map(|r| r.consumer.clone()).collect(),
            text, None, arrow.clone(), rv_attrs::MOVE));
        return None;
    }
    if (endpoint_is_macro(&body.model, &from) || endpoint_is_macro(&body.model, &to)) && !lent_to_macro { bctx.skip(arrow, "macro"); return None; }
    // (K2, D2: no give-back from a holder that never held the
    // reference, only the signature's tie, `BodyModel::tied_only`.)
    if matches!(arrow, Arrow::Release { holder: Some(_), loan, .. } if recs.iter().flat_map(|r| &r.from_places).any(|p| body.model.tied_only.contains(&(*loan, p.clone())))) { bctx.skip(arrow, "tied_only"); return None; }
    let dots_of = |ep: &Endpoint| bctx.dot_key_ep(st.vd, st.body_cols, ep).and_then(|n| col_dots.get(&(body.function.body.index, n, y)));
    let (from_dots, to_dots) = (dots_of(&from), dots_of(&to));
    // (lfJ, D42: a binding that gets the value on a later row,
    // `first_receipt_below`, is where the arrow ends.)
    let receipt_on_row = bctx.bound_endpoint(st.vd, st.body_cols, &to).and_then(|(_, p)| p).is_some_and(|p| p.boundaries.iter().any(|o| o.row == arrow_row(arrow)
        && o.effects.iter().any(|e| matches!(e, Fx::Init | Fx::Move | Fx::Copy | Fx::Borrow))));
    let from_word_str = bctx.bound_endpoint(st.vd, st.body_cols, &from).map(|(r, _)| r.name().as_str()).unwrap_or_else(|| body.model.endpoint_wording(&from));
    let to_word_str = bctx.bound_endpoint(st.vd, st.body_cols, &to).map(|(r, _)| r.name().as_str()).unwrap_or_else(|| body.model.endpoint_wording(&to));
    let one_destination = recs.iter().filter_map(|r| r.effect.as_ref()).all(|e| body.component_dests.iter()
        .filter(|c| c.at == e.occurrence.at && c.part == from_word_str).all(|c| c.dests.len() == 1 && c.dests[0] == to_word_str && !c.around && !c.through_part));
    let below = to_dots.is_none() && from_dots.is_some() && receipt_on_row && one_destination
        && matches!(arrow, Arrow::Move { .. } | Arrow::Copy { .. } | Arrow::Borrow { .. })
        && bctx.dot_key_ep(st.vd, st.body_cols, &to).is_some_and(|n| first_receipt_below(&body.model, site_dots.get(&(body.function.body.index, n)), y).is_some());
    let to_dots = if below { from_dots } else { to_dots };
    // (A pattern's binding, of a scrutinee tuple's part, of the
    // reference a scrutinee or a `let … else` tests: it gets the
    // value only where its pattern matches.)
    let pattern = below && (body.branches.iter().any(|(k, (fork, _))| *fork == Some(arrow_row(arrow))
            && body.branch_hirs.get(k).and_then(|h| body.branch_keywords.get(h)) == Some(&"match"))
        || recs.iter().filter_map(|r| r.loan).any(|l| body.scrutinee_loans.contains_key(&l))
        || bctx.column_local_ep(st.vd, st.body_cols, &to).is_some_and(|l| body.let_else_stores.iter().any(|s| s.local == l)));
    let no_dot = (bctx.bound_endpoint(st.vd, st.body_cols, &from).is_some() && from_dots.is_none(), bctx.bound_endpoint(st.vd, st.body_cols, &to).is_some() && to_dots.is_none());
    let from_ty = bctx.column_endpoint(st.vd, st.body_cols, &from).or_else(|| (!is_release).then(|| bctx.function_endpoint(st, &from, true, inline_at)).flatten());
    // (agg2, RESULT-WRAP: where inside the returned value a returned
    // call's result goes, `Some(m())`, from the value flow.)
    let from_ty = match from_ty {
        Some(ResourceTy::Value(ResourceAccessPoint::Function(mut f))) if f.mir_result && matches!(arrow, Arrow::Return { .. }) => {
            let returned = recs.iter().find_map(|r| r.producer_at().or(r.at.as_ref()).and_then(|at| body.returned_paths.get(at)));
            f.result_path = returned.map(|(p, _)| p.clone()).unwrap_or_default();
            f.result_is_resource = returned.is_some_and(|(_, resource)| *resource);
            Some(ResourceTy::Value(ResourceAccessPoint::Function(f)))
        }
        other => other,
    };
    let to_ty = if !is_release && to.is_caller() { Some(ResourceTy::Caller) }
        else { bctx.column_endpoint(st.vd, st.body_cols, &to).or_else(|| (!is_release).then(|| bctx.function_endpoint(st, &to, false, None)).flatten()) };
    let from_name = if inline_at.is_some() { INLINE_CLOSURE.to_owned() }
        else if let Some((r, _)) = bctx.bound_endpoint(st.vd, st.body_cols, &from) { r.name().clone() }
        else { body.model.endpoint_wording(&from).to_owned() };
    let to_name = if let Some((r, _)) = bctx.bound_endpoint(st.vd, st.body_cols, &to) { r.name().clone() }
        else if to.is_caller() { "the caller".to_owned() }
        else { body.model.endpoint_wording(&to).to_owned() };
    // D17: a call's result, named by its callee as written.
    let written = rec.and_then(|r| r.producer_at())
        .and_then(|at| body.model.written_calls.get(at)).cloned()
        // (lfQ, R7: an inline closure's call, as `transfers` names it.)
        .or_else(|| inline_at.is_some().then(|| "the inline closure call".to_owned()));
    let no_source = from_ty.is_none();
    let (Some(mut from_base), Some(mut to_base)) = (from_ty, to_ty) else { bctx.skip(arrow, if no_source { "no_source_endpoint" } else { "no_destination_endpoint" }); return None };
    if let ResourceTy::Value(ResourceAccessPoint::Function(f)) = &mut from_base {
        f.written = written.clone();
        f.chained_method = rec.and_then(|r| r.producer_at()).is_some_and(|at| body.model.chained_methods.contains(at));
    }
    // (D19: the call a borrow goes to is, for an operator the student
    // wrote, its expression: `the comparison `a == b``.)
    // (A closure's capture, `Endpoint::ClosureCall`: the closure passed
    // to the call, which is no function of that name.)
    let capture_of = match (arrow, &to_base) {
        (Arrow::Borrow { holder: Endpoint::ClosureCall(at), .. }, ResourceTy::Value(ResourceAccessPoint::Function(_))) =>
            body.model.calls.get(at).map(|c| c.name.clone()).filter(|c| !c.is_empty() && !c.contains(' ')),
        _ => None,
    };
    if let (ResourceTy::Value(ResourceAccessPoint::Function(f)), Some(call)) = (&mut to_base, &capture_of) {
        f.operator_phrase = Some(format!("the closure passed to `{call}`"));
    }
    if let (ResourceTy::Value(ResourceAccessPoint::Function(f)), Arrow::Borrow { holder, .. }, None) = (&mut to_base, arrow, &capture_of) {
        let phrase = |method: &String, expression: &Option<String>| match expression {
            Some(e) => Some(crate::facts::draw_model::operator_phrase(method, e)),
            // (A string pattern's comparison: no operator is written.)
            None if matches!(method.as_str(), "eq" | "ne") => Some("the pattern comparison".to_owned()),
            None => None,
        };
        f.operator_phrase = recs.iter().filter_map(|r| r.at.clone())
            .chain(recs.iter().filter_map(|r| r.effect.as_ref()).map(|e| e.occurrence.at))
            .find_map(|at| body.operator_borrows_at.get(&(at, holder.clone())))
            .and_then(|(method, expression)| phrase(method, expression));
        // (Lent through a deref coercion to an operator, `s1 + &s2`:
        // the operator's expression as written, where the coerced
        // reference goes into it.)
        // (nfix1, F5: never the call that produced the value moved
        // into it, a location other than the move's consumer: `v[0]`
        // in `v[0].push_str(&copy)`, which receives nothing of `copy`.)
        if f.operator_phrase.is_none() && to != *holder {
            f.operator_phrase = body.model.arrows.iter().filter(|a| matches!(a, Arrow::Move { to: t, row: r, .. } if *t == to && *r == row))
                .flat_map(|a| body.model.records_of(a))
                .find_map(|r| r.at.iter().chain(r.consumer.iter())
                    .find_map(|at| body.model.written_calls.get(at).map(|w| (r.consumer.as_ref().is_none_or(|c| c == at), w))))
                .filter(|&(consumed_here, _)| consumed_here)
                .and_then(|(_, w)| crate::facts::draw_model::operator_written(w))
                .map(|e| format!("the expression `{e}`"));
        }
        if f.operator_phrase.is_none() && f.name.ends_with("_assign") {
            if let Some(sym) = crate::facts::draw_model::operator_symbol_of(&f.name) {
                f.name = sym.to_owned();
                f.operator = true;
            }
        }
    }
    // (`Rc::clone`'s result is another owner of the same value, #373:
    // from the producer call's resolved callee.)
    if let Some(rc) = recs.iter().find_map(|r| r.call_result.as_ref()).and_then(|o| body.model.rc_calls.get(&o.at)) {
        if let ResourceTy::Value(rap @ ResourceAccessPoint::Function(_)) = &from_base {
            from_base = ResourceTy::Value(rap.with_rc_call(*rc));
        }
    }
    if let (ResourceTy::Value(ResourceAccessPoint::Function(f)), true) = (&mut to_base, loan_into_loop) {
        f.operator_phrase = Some(crate::svg_generator::hover_messages::LOOP_ITERATOR_HOLDER.to_owned());
    }
    // D19/D52: a value moved or copied into an overloaded operator's
    // or a protocol's call the student didn't write by name (`i`
    // into the indexing `s[0..i]`, MIR's `index`), or that call's
    // result: the call is named by the construct as written, its
    // logo and its arrow alike, never by the trait's method.
    let into_construct = match (arrow, &mut to_base) {
        // (One the logo already names by its operator, "The + operator", stays.)
        (Arrow::Move { .. } | Arrow::Copy { .. }, ResourceTy::Value(ResourceAccessPoint::Function(f))) if !f.operator => {
            let construct = recs.iter().flat_map(|r| r.at.iter().cloned().chain(r.effect.as_ref().map(|e| e.occurrence.at)))
                .find_map(|at| body.operator_borrows_at.get(&(at, to.clone())))
                .and_then(|(method, expression)| Some(construct_words(method, expression.as_deref()?)));
            if let Some(c) = &construct { f.operator_phrase = Some(c.clone()); }
            construct
        }
        _ => None,
    };
    if let ResourceTy::Value(ResourceAccessPoint::Function(f)) = &mut from_base {
        if let Some(e) = f.written.as_deref().and_then(crate::facts::draw_model::operator_written).filter(|_| !f.operator) {
            f.operator_phrase = Some(construct_words(&f.name, e));
        }
    }
    let from_fn = matches!(from_base, ResourceTy::Value(ResourceAccessPoint::Function(_)));
    let to_fn = matches!(to_base, ResourceTy::Value(ResourceAccessPoint::Function(_)));
    // A shared function icon identifies a callee, not an invocation:
    // `f(f(x))` still transfers between two distinct MIR calls.
    let distinct_calls = from_fn && to_fn && recs.iter().any(|r| r.consumer.is_some() && r.consumer != r.at);
    // D43: every arrow has an end on a drawn column. A call's result
    // handed straight to another call (`spawn(..).join()`) is stated in
    // the transfer's note, not drawn between two marks in the margin.
    // It is not drawn: its title goes into the tooltip of the
    // receiving call's logo, where the chain's last call is drawn
    // into a column (`folded`, below).
    let call_to_call = from_fn && to_fn;
    if call_to_call { bctx.skip(arrow, "call_to_call"); }
    if !matches!(arrow, Arrow::Release { .. }) && !distinct_calls
        && from_base.extract_rap().zip(to_base.extract_rap()).is_some_and(|(a, b)| a.hash() == b.hash()) { bctx.skip(arrow, "same_endpoint"); return None; }
    let return_reborrow = matches!(arrow, Arrow::Return { .. })
        && rec.is_some_and(|r| matches!(r.transfer_kind(), TransferKind::Borrow(_)));
    let copied = matches!(arrow, Arrow::Move { .. } | Arrow::Return { .. })
        && (return_reborrow || rec.is_some_and(|r| r.transfer_kind() == TransferKind::Copy));
    let staged = recs.iter().any(|r| r.staged_branch_result);
    // S2: every occurrence behind the arrow stores into a `let`
    // binding's slot before the binding exists, for the same `let`.
    let staged_binding = recs.first().and_then(|r| r.staged_binding)
        .filter(|first| recs.iter().all(|r| r.staged_binding == Some(*first)));
    // (One part, when every occurrence behind the arrow names the same.)
    let parts: BTreeSet<&PlacePhrase> = recs.iter().filter_map(|r| r.destination_part.as_ref()).collect();
    let destination_part = (parts.len() == 1 && recs.iter().all(|r| r.destination_part.is_some()))
        .then(|| parts.first().map(|p| (*p).clone())).flatten();

    // Pull syntax flags from `body.annotations` (never walk `external_events`).
    let (from_ep, to_ep) = (from, to);
    let target_callee = to_fn.then(|| endpoint_callee(&body.model, &to_ep).unwrap_or(&to_name).to_owned());
    let src_place = bctx.bound_endpoint(st.vd, st.body_cols, &from_ep).map(|(r, _)| r.name().clone()).or_else(|| endpoint_shown(&body.model, &from_ep));
    let dst_place = bctx.bound_endpoint(st.vd, st.body_cols, &to_ep).map(|(r, _)| r.name().clone()).or_else(|| endpoint_shown(&body.model, &to_ep));

    let source_places = from_base.extract_rap().map(|rap| registered_places(vd, body.function.body, rap)).unwrap_or_default();
    let is_partial = rec.and_then(|r| body.model.source_is_part(r, &source_places))
        .unwrap_or(t2_projected || rec.is_some_and(|r| r.projected));
    let (identity, from_sites, to_sites) = arrow_identity(&body.model, body.function.body.index.as_u32(), &recs,
        bctx.bound_endpoint(st.vd, st.body_cols, &from_ep).and_then(|(r, p)| Some((r.name().as_str(), p?))), bctx.bound_endpoint(st.vd, st.body_cols, &to_ep).and_then(|(r, p)| Some((r.name().as_str(), p?))),
        matches!(arrow, Arrow::Borrow { .. }), &vd.state_table, body.function, receipt);
    // (A call's result taken out of the temporary that holds it leaves there,
    // not where the call put it in.)
    let from_sites = if contract_from.is_some() {
        let left: BTreeSet<Location> = recs.iter().flat_map(|r| r.destination_stores.iter().copied()).collect();
        let taken: Vec<SiteId> = bctx.bound_endpoint(st.vd, st.body_cols, &from_ep).and_then(|(_, p)| p).into_iter()
            .flat_map(|p| body.model.sites.of_place(p.place_ix)).map(|s| s.id).filter(|&s| site_location(&body.model, s).is_some_and(|l| left.contains(&l))).collect();
        [vec![taken], from_sites].concat().into_iter().filter(|t| !t.is_empty()).collect()
    } else { from_sites };
    // (An end can stand on another row than the arrow's: a value made in an
    // arm arrives where the arms meet.)
    let elsewhere = |ep: &Endpoint, sites: &[Vec<SiteId>]| bctx.dot_key_ep(st.vd, st.body_cols, ep)
        .is_some_and(|n| painted_end(&body.model, site_dots.get(&(body.function.body.index, n)), sites, y).is_ok());
    // (A loan goes back to a lender whose line goes on. Where that has ended
    // there is nothing to go back to.)
    if matches!(arrow, Arrow::Release { .. }) {
        let at: BTreeSet<Location> = recs.iter().filter_map(|r| r.at).chain(bctx.way.map(|w| w.into)).collect();
        let goes_on = bctx.dot_key_ep(st.vd, st.body_cols, &to_ep).and_then(|n| st.doers.get(&(body.function.body.index, n)))
            .is_some_and(|all| all.iter().any(|d| at.contains(&d.0) && d.3 == super::Does::GetsBack));
        if !goes_on { bctx.skip(arrow, "lender_ended"); return None; }
    }
    if no_dot.0 && bctx.way.is_none() && !elsewhere(&from_ep, &from_sites) { bctx.skip(arrow, "no_source_dot"); return None; }
    if no_dot.1 && bctx.way.is_none() && !elsewhere(&to_ep, &to_sites) { bctx.skip(arrow, "no_destination_dot"); return None; }
    // Synthesized temporary arrows have no model ArrowRecord.
    // Retain their drawing identity only. The checker verifies the
    // actual call, destination and return edge from MIR.
    let identity = if recs.is_empty() {
        match (&from_ep, &to_ep) {
            (from, Endpoint::Temporary(p)) if p.projection.is_empty() && from.call_at().is_some()
                && body.model.temporaries.get(&p.local.index()).is_some_and(|t| t.returned_by_call == from.call_at()) => {
                let key = format!("{}:{}", body.function.body.index.as_u32(), p.local.as_u32());
                identity.with("v2-temp", key)
            }
            _ => identity,
        }
    } else { identity };
    // (D10: alternatives on exclusive paths folded into one arrow,
    // `ArrowInstance::folded`, cite the decision.)
    let identity = if alternatives { identity.with("fold", "D10") } else { identity };
    // (clos1: an inline closure's arrow names its body: its effect
    // tokens are its body's, as on the enclosing body's rows.)
    let identity = if body.closure_frame.is_some() {
        identity.with("body", body.function.body.index.as_u32())
    } else { identity };
    Some(ResolvedArrow {
        recs, try_call, result_call, rec, via, named_phrase, named, to_place_phrase, to_place,
        unique, row, projected_receiver, callable, loop_iterator, tied_targets, r, y,
        contract_from, coercion, from_base, to_base, from_name, to_name, written,
        below, pattern, capture_of, into_part, into_construct, from_fn, to_fn, call_to_call, return_reborrow,
        copied, staged, staged_binding, destination_part, from_ep, to_ep, target_callee,
        src_place, dst_place, source_places, is_partial, identity, from_sites, to_sites,
    })
}

/// Stage 3c: deduplicates repeated moves into calls, allocates the arrow id, records
/// call-borrow titles/store notes/reference arguments, and binds endpoint dot x/y anchors.
fn prepare_arrow_call_titles_and_sites<'b>(
    bctx: &mut BodyArrowCtx<'b>,
    st: &mut ArrowEmitState<'_>,
    arrow: &Arrow,
    res: &ResolvedArrow<'b>,
) -> Option<PreparedArrow> {
    let body = bctx.body;
    let vd = st.vd;
    let body_cols = st.body_cols;
    let col_dots = st.col_dots;
    let site_dots = st.site_dots;
    let st_doers = st.doers;
    let way = bctx.way;
    let recs = &res.recs;
    let copied = res.copied;
    let named = &res.named;
    let from_name = res.from_name.clone();
    let to_name = &res.to_name;
    let source_places = &res.source_places;
    let to_ep = &res.to_ep;
    let below = res.below;
    let target_callee = &res.target_callee;
    let titles = &mut st.titles;
    let rec = res.rec;
    let row = res.row;
    let matching_anns = |place: Option<&str>, kind: AnnKind| -> Vec<&BodyAnnotation> {
        let Some(place) = place else { return Vec::new() };
        body_annotations(body, place, row, kind)
            .into_iter()
            .filter(|a| ann_matches_callee(a, target_callee.as_deref()))
            .collect()
    };
    let y = res.y;
    let from_base = &res.from_base;
    let to_base = &res.to_base;
    let from_fn = res.from_fn;
    let to_fn = res.to_fn;
    let call_to_call = res.call_to_call;
    let pattern = res.pattern;
    let into_part = &res.into_part;
    let projected_receiver = &res.projected_receiver;
    let src_place = &res.src_place;
    let identity = &res.identity;
    let from_sites = &res.from_sites[..];
    let to_sites = &res.to_sites[..];
    let next_id = &mut st.next_id;
    let identities = &mut st.identities;
    let paths = &mut st.paths;
    let call_titles = &mut st.call_titles;
    let ends = &mut st.ends;
    let end_ys = &mut st.end_ys;
    let unbound = &mut st.unbound;
    let (from, to) = (from_base.clone(), to_base.clone());
    // (One move, one arrow, `moved_into_call`: a later record of a
    // move already drawn into a call on this row isn't drawn.)
    let moved: Vec<(usize, String, String, Option<Location>)> = match arrow {
        Arrow::Move { from, to, .. } if to.is_call() && !call_to_call =>
            recs.iter().filter_map(|r| r.place.clone().map(|p| (row, p, r.place_label.clone().unwrap_or_else(|| body.model.endpoint_wording(from).to_owned()), call_occurrence(r).or_else(|| to.call_at())))).collect(),
        _ => Vec::new(),
    };
    // (A record whose call occurrence the model doesn't give is
    // the move into any call occurrence on its row.)
    let drawn_move = |k: &(usize, String, String, Option<Location>)| bctx.moved_into_call.iter()
        .any(|m| m.0 == k.0 && m.1 == k.1 && m.2 == k.2 && (m.3 == k.3 || m.3.is_none() || k.3.is_none()));
    if !moved.is_empty() && moved.len() == recs.len() && moved.iter().all(drawn_move) {
        bctx.skip(arrow, "same_move");
        return None;
    }
    // (intO: of a parent's arrow and its drawn field's for one
    // move into one call, `q>drop` beside `q.a>drop` for
    // `drop(q.a)` (one MIR place), the field's column is the
    // moved place: the parent's isn't drawn.)
    if let Arrow::Move { from, to, .. } = arrow {
        let same = |m: &(usize, String, String, Option<Location>), k: &(usize, String, String, Option<Location>)|
            m.0 == k.0 && m.1 == k.1 && m.2 == k.2 && (m.3 == k.3 || m.3.is_none() || k.3.is_none());
        let parent_p = body.model.endpoint_column(from);
        if !moved.is_empty() && moved.iter().all(|k| bctx.call_moves.iter().filter(|(m, _)| same(m, k)).any(|(_, sources)| sources.iter()
            .any(|(f, t)| t == to && parent_p.zip(body.model.endpoint_column(f))
                .is_some_and(|(pp, fp)| fp != pp && pp.contains(fp) && body_cols.column_for_place(body.function.body, fp).is_some())))) {
            bctx.skip(arrow, "same_move");
            return None;
        }
    }
    let id = *next_id;
    *next_id += 1;
    let mut identity = identity.clone();
    if let Some((loan, at)) = way.and_then(|w| w.loan) {
        use crate::facts::effects::{BodyId, EffectId, EffectKind, EffectSlot, LoanId};
        let of = BodyId::new(rustc_hir::def_id::DefId::local(body.function.body.index), String::new());
        identity.effects.push(EffectId { body: of.clone(), occurrence: crate::facts::schema::Occurrence { at, exit: None, successor: None },
            slot: EffectSlot::Loan(LoanId { body: of, loan, origin: "borrowck" }), role: if matches!(arrow, Arrow::Release { .. }) { EffectKind::BorrowEnd } else { EffectKind::Borrow } });
    }
    identities.insert(id, identity);
    if let (Arrow::Borrow { kind, .. }, Some(receiver)) = (arrow, &projected_receiver) {
        let callee = styled_name_html(to.name().trim_end_matches("()"));
        let exclusive = LoanKind::from_fact(kind).exclusive();
        let (how, access) = if exclusive { ("mutable", "read or write") } else { ("shared", "read") };
        let implicit = matching_anns(src_place.as_deref(), AnnKind::Lend { mutable: exclusive }).iter()
            .flat_map(|a| &a.ingredients).any(|i| matches!(i,
                Ingredient::Implicit(crate::svg_generator::data::ImplicitRef::Receiver { autoref: true, .. })));
        let receiver_note = if implicit { "as self, implicitly borrowed" } else { "as self" };
        let reborrow = if exclusive && from.extract_rap().is_some_and(|r| r.is_mutref()) {
            format!(" (mutable reborrow — {} can't be used until {callee} returns)", styled_name_html(&from.name()))
        } else { String::new() };
        call_titles.insert(id, format!("A {how} reference to {} is passed to {callee} ({receiver_note}). {callee} may {access} it{reborrow}", receiver.to_html()));
    }
    // (lfJ, D42: the binding gets it only where its pattern
    // matches, as rv3 said.)
    if pattern { paths.insert(id, "If the pattern matches".to_owned()); }
    // (txfix25 C094: a call after a join, `touch(match flag { true => &mut
    // a, false => &mut b })`, is passed the loan of a only where it was
    // made: the leg of the lender column's mark at the loan's MIR issue,
    // where the call's own mark isn't on that arm.)
    // (Not a `break` value's, `take(loop { if c { break ra; } … })`: its
    // title says which `break` it came from, `BreakAlt`.)
    let break_alt = [true, false].into_iter().flat_map(|mutable| matching_anns(src_place.as_deref(), AnnKind::Lend { mutable }))
        .flat_map(|a| &a.ingredients).any(|i| matches!(i, Ingredient::BreakAlt(_)));
    if let (Arrow::Borrow { lender, holder, .. }, true, false, false) = (arrow, to_fn, pattern, break_alt) {
        let place = body.model.endpoint_column(lender).and_then(|p| body.model.place_at(p));
        let leg_at = |at: Location| place.and_then(|p| p.boundaries.iter().find(|b| b.at == Some(at))).map(|b| b.leg.clone());
        // (The loan this call is passed: its records', else that of the
        // lend of the same place into the same call on an earlier row,
        // "A mutable reference to a is made here for touch's argument".)
        let lends = || body.model.arrow_records.iter().filter(|r| matches!(&r.arrow, Arrow::Borrow { lender: l, holder: h, .. } if l == lender && h == holder));
        let own_loans = recs.iter().any(|r| r.loan.is_some());
        // (Only a loan some path reaches the call without: its end there
        // is `issued_on_some_paths`.)
        let some_paths = |loan: usize| body.model.ends.iter().any(|e| e.loan == loan && e.issued_on_some_paths);
        let issued: BTreeSet<(usize, Leg)> = recs.iter().copied().filter(|_| own_loans).chain(lends().filter(|_| !own_loans))
            .filter_map(|r| r.loan.filter(|&l| some_paths(l)).and_then(|l| vd.state_table.loan(body.function, l)).and_then(|l| l.issue))
            .filter_map(|at| place.and_then(|p| p.boundaries.iter().find(|b| b.at == Some(at))).map(|b| (b.row, b.leg.clone()))).collect();
        let own = rec.and_then(|r| r.at).and_then(leg_at);
        if let (1, Some((issue_row, leg)), Some(own)) = (issued.len(), issued.first(), own) {
            let own_arms = leg_arms(&own);
            let extra = leg_arms(leg).into_iter().any(|arm| !own_arms.contains(&arm));
            if *issue_row != row && extra && !leg_path_labels(body, leg).is_empty() {
                paths.insert(id, path_lead(body, leg));
            }
        }
    }
    if let (Some(part), Some(src)) = (&into_part, src_place.as_ref().filter(|_| !from_fn)) {
        let what = if matches!(arrow, Arrow::Move { .. }) && !copied { "Move" } else { "Copy" };
        let through = to.extract_rap().is_some_and(|r| r.is_ref());
        let whose = if through { format!(" (through {})", styled_name_html(&to.name())) } else { String::new() };
        // (An element MIR doesn't number, `xs[i]`: "an element of xs".)
        let into = if part.to_plain().contains("[_]") { format!("an element of {}", styled_name_html(&to.name())) } else { part.to_html() };
        titles.insert(id, format!("{what} from {} into {into}{whose}", styled_name_html(src)));
    }
    // Class 2: a reference coerced to a raw pointer (`*const T` / `*mut T`)
    // for a call parameter (e.g. `std::ptr::eq(x, &a)`, `raw(&place)`,
    // `read_raw_slot(&mut slot, ..)`): the temporary borrow ends at the
    // coercion, and the call receives a raw address rather than a borrow.
    let raw_ptr_call = to_fn && matches!(arrow, Arrow::Borrow { .. }) && !recs.is_empty()
        && recs.iter().all(|r| r.loan.and_then(|l| vd.state_table.loan(body.function, l)).is_some_and(|i| i.to_raw_ptr));
    if let (Arrow::Borrow { holder, .. }, true) = (arrow, raw_ptr_call) {
        let target = named.as_deref().or(src_place.as_deref()).unwrap_or(&from_name);
        let callee = styled_name_html(endpoint_callee(&body.model, holder).unwrap_or(&to_name));
        let addr = if target.starts_with('*') || target.contains('[') {
            format!("The address of {}", styled_name_html(target))
        } else {
            format!("{}'s address", styled_name_html(target))
        };
        call_titles.insert(id, format!("{addr} is passed to {callee} as a raw pointer"));
    }
    // tr3: a part with no column of its own passed to a call
    // (`grow(&mut b.name)` drawn on `b`): its icon names the
    // part, never the column as if it were passed.
    if let (Arrow::Borrow { holder, kind, .. }, true, Some(column_name), false) = (arrow, to_fn, src_place.as_ref(), raw_ptr_call) {
        let source_has_own_col = rec.and_then(|r| r.source_place.as_ref()).is_some_and(|p| body_cols.column_for_place(body.function.body, p).is_some());
        if let Some(part) = named.as_ref().filter(|l| !source_has_own_col
            && l.strip_prefix(column_name.as_str()).is_some_and(|rest| rest.starts_with(['.', '[']))) {
            let kind = LoanKind::from_fact(kind);
            let loans: BTreeSet<usize> = recs.iter().filter_map(|r| r.loan).collect();
            let by = part_borrower(body, &vd.state_table, row, holder, kind, &loans,
                &|l: &Endpoint| endpoint_shown(&body.model, l).is_some_and(|l| l == *part || l == *column_name));
            let through = from.extract_rap().is_some_and(|r| r.is_ref());
            // (A method's receiver, as rustc adjusted it.)
            let receiver = matching_anns(src_place.as_deref(), AnnKind::Lend { mutable: kind.exclusive() }).iter()
                .flat_map(|a| &a.ingredients).find_map(|i| match i {
                    Ingredient::Implicit(crate::svg_generator::data::ImplicitRef::Receiver { autoref, .. }) => Some(*autoref),
                    _ => None,
                });
            // (A method's receiver keeps its own icon title, which
            // names the part: `p.a is passed to push_str by mutable
            // reference (as self, …)`.)
            // (sp1 A1: through a desugared `Deref`, `self.b.iter()`'s
            // `deref(&self.b)`, `part_borrower` names the place that keeps
            // the reference the deref made, the loop binding `y` that holds
            // an element: a keeper, never a call the part "is passed to".
            // The written call's own icon, `iter`'s, says what is passed.)
            let keeper = protocol_of_endpoint(body, holder) == Some(Protocol::Deref);
            // (sp1 A1: a closure's capture, MIR's `{closure} { self: .. }`
            // aggregate, is the closure's own borrow: the part isn't passed
            // to the closure, the closure captures it, D8.)
            let capture = holder.is_closure_call();
            if kind != LoanKind::Unique && !by.is_empty() && receiver.is_none() && !keeper && capture {
                call_titles.insert(id, crate::svg_generator::hover_messages::capture_title_unseen_part(part, column_name, &by, kind, through));
            } else if kind != LoanKind::Unique && !by.is_empty() && receiver.is_none() && !keeper {
                call_titles.insert(id, crate::svg_generator::hover_messages::call_title_unseen_part(part, column_name, &by, kind, through, receiver));
            }
        }
    }
    // K1 (lfG1): a call given a reference through a reference the
    // column holds but isn't (`k1.push('!')`, `k1: Box<&mut
    // String>`): its icon says so, never that the column is passed.
    if let (Arrow::Borrow { holder, kind, .. }, true, Some(column_name), false) = (arrow, to_fn, src_place.as_ref(), raw_ptr_call) {
        let loans: BTreeSet<usize> = recs.iter().filter_map(|r| r.loan).collect();
        let is_ref = from.extract_rap().is_some_and(|r| r.is_ref());
        if let Some(held) = held_reference_in(&vd.state_table, body.function, is_ref, column_name, loans.iter().copied()) {
            let kind = LoanKind::from_fact(kind);
            let receiver = matching_anns(src_place.as_deref(), AnnKind::Lend { mutable: kind.exclusive() }).iter()
                .flat_map(|a| &a.ingredients).find_map(|i| match i {
                    Ingredient::Implicit(crate::svg_generator::data::ImplicitRef::Receiver { .. }) => Some(" (as self)"),
                    _ => None,
                }).unwrap_or("");
            let callee = styled_name_html(endpoint_callee(&body.model, holder).unwrap_or(&to_name));
            let (how, access) = if kind.exclusive() { ("mutable", "read or write") } else { ("shared", "read") };
            call_titles.insert(id, format!("A {how} reference through {held} is passed to {callee}{receiver}. {callee} may {access} through it"));
        }
    }
    // (lfS, P-lfR-4, D72.4: a reference made on an earlier row
    // for an argument of a call that runs on a later row, `look(loop
    // { break re; })`: every record of this arrow is the loan's
    // issue, and the loan reaches the call on a later row, whose
    // own arrow says it is passed. This row's mark says the
    // reference is made here for the call's argument.)
    if let (Arrow::Borrow { lender, holder, kind, row: made_row }, true, Some(column_name), false) = (arrow, to_fn, src_place.as_ref(), raw_ptr_call) {
        let is_index_op = protocol_of_endpoint(body, holder) == Some(Protocol::Index);
        let loans: BTreeSet<usize> = recs.iter().filter_map(|r| r.loan).collect();
        let call_row = (!is_index_op && !loans.is_empty() && recs.iter().all(|r| r.call.is_none())).then(|| body.model.arrow_records.iter()
            .filter(|r| matches!(&r.arrow, Arrow::Borrow { lender: l, holder: h, row: rr, .. } if l == lender && h == holder && rr != made_row)
                && recs.iter().any(|issue| match (body.model.record_pos(issue), body.model.record_pos(r)) {
                    (Some(a), Some(b)) => body.model.exec_order.strictly_can_reach(a, b),
                    _ => arrow_row(&r.arrow) > *made_row,
                })
                // (The call's operand record names no loan, `look(move
                // _5)`: it reads the reference the issue stored,
                // `one_transfer`'s `source_stores`.)
                && r.call.is_some() && (r.loan.is_some_and(|l| loans.contains(&l))
                    || recs.iter().any(|issue| crate::facts::draw_model::one_transfer(issue, r))))
            .min_by_key(|r| (body.model.record_pos(r).map_or(crate::facts::exec::ExecKey::MAX, |p| body.model.exec_order.key(p)), arrow_row(&r.arrow)))
            .map(|r| arrow_row(&r.arrow))
            // (bkfix 15: a method receiver's borrow whose call-row
            // record isn't drawn names that call's row itself.)
            .or_else(|| recs.iter().filter_map(|r| {
                let call_row = r.receiver_call_row?;
                let after = match (body.model.record_pos(r), r.receiver_call_at) {
                    (Some(a), Some(b)) => call_row != *made_row && body.model.exec_order.strictly_can_reach(a, b),
                    _ => call_row > *made_row,
                };
                after.then(|| (r.receiver_call_at.map_or(crate::facts::exec::ExecKey::MAX, |at| body.model.exec_order.key(at)), call_row))
            }).min().map(|(_, row)| row))).flatten();
        let kind = LoanKind::from_fact(kind);
        let anns = matching_anns(src_place.as_deref(), AnnKind::Lend { mutable: kind.exclusive() });
        // (Not a shared borrow of a value with interior
        // mutability, whose icon says what the call may do to
        // it, `cell.borrow()`, and says nothing is passed.)
        let read_only = holder.call_at().and_then(|at| body.interior_calls.get(&CallArgKey::Operand(at, 0)))
            .is_some_and(|a| *a == crate::svg_generator::data::InteriorAccess::ReadOnly);
        let interior = !kind.exclusive() && (from.extract_rap().is_some_and(|r| r.has_interior_mut())
            || (!read_only && matches!(&from, ResourceTy::Value(r) if r.is_ref())
                && source_places.iter().any(|p| p.projection.is_empty() && body.interior_mut_pointee_locals.contains(&p.local))));
        if let Some(call_row) = call_row.filter(|_| !interior) {
            // (A reborrow through the column's reference, `&mut *r`,
            // as the loan says; an autoref of the column itself,
            // `r.take(..)` taking `&mut r`, is a reference to it.)
            let is_ref = from.extract_rap().is_some_and(|r| r.is_ref())
                && loans.iter().filter_map(|&l| vd.state_table.loan(body.function, l)).any(|i| i.through.is_some());
            let receiver = anns.iter().flat_map(|a| &a.ingredients).find_map(|i| match i {
                Ingredient::Implicit(crate::svg_generator::data::ImplicitRef::Receiver { autoref: true, .. }) => Some(" (as self, implicitly borrowed)"),
                Ingredient::Implicit(crate::svg_generator::data::ImplicitRef::Receiver { .. }) => Some(" (as self)"),
                _ => None,
            }).unwrap_or("");
            let n = styled_name_html(column_name);
            let via = if is_ref { format!("through {n}") } else { format!("to {}", styled_name_html(named.as_deref().unwrap_or(column_name))) };
            let callee = styled_name_html(endpoint_callee(&body.model, holder).unwrap_or(&to_name));
            let (how, access) = if kind.exclusive() { ("mutable", "read or write") } else { ("shared", "read") };
            // (txfix28 C067: a two-phase borrow is only reserved until the
            // call starts: `r.len()` in `r.push(r.len())` reads through r
            // in between, as the borrow checker allows.)
            let two_phase = loans.iter().filter_map(|&l| vd.state_table.loan(body.function, l)).any(|i| i.two_phase);
            let cancellable = loans.iter().any(|k| body.cancelled_reservation(*k));
            let reborrow = if kind.exclusive() && is_ref && two_phase && cancellable {
                format!(". You can read {n} until {callee} starts. During the call's mutable reborrow, you can't use {n}")
            } else if kind.exclusive() && is_ref && two_phase {
                format!(" (mutable reborrow — until {callee} is called, {n} can still be read; after that, {n} can't be used while the reborrow is live)")
            } else if kind.exclusive() && is_ref { format!(" (mutable reborrow — {n} can't be used while the reborrow is live)") } else { String::new() };
            let line = crate::row_space::shown_line(call_row);
            let call = if cancellable {
                format!("If {callee} runs at L{line}, it may {access} through this reference")
            } else {
                format!("{callee} is called at L{line} and may {access} through it")
            };
            call_titles.insert(id, format!("A {how} reference {via} is made here for {callee}'s argument{receiver}. {call}{reborrow}"));
        }
    }
    // (CR25: a borrow of a payload of the column, `s.len()` in the
    // guard of `Some(s) if …`, which borrows o's `Some` payload:
    // its icon names the payload, the loan's projected place,
    // never the whole column as if it were passed.)
    let loan_payload = {
        let labels: Option<BTreeSet<PlacePhrase>> = recs.iter().filter(|r| r.loan.is_some()).map(|r| r.payload_label.clone()).collect();
        labels.filter(|l| l.len() == 1).and_then(|l| l.into_iter().next())
    };
    if let (Arrow::Borrow { holder, kind, .. }, true, Some(payload), false) = (arrow, to_fn, loan_payload, call_titles.contains_key(&id)) {
        let payload_has_col = recs.iter().filter(|r| r.loan.is_some())
            .any(|r| r.source_place.as_ref().is_some_and(|p| body_cols.column_for_place(body.function.body, p).is_some()));
        if !payload_has_col && src_place.as_ref().is_some_and(|c| *c != payload.to_plain()) {
            let kind = LoanKind::from_fact(kind);
            let receiver = matching_anns(src_place.as_deref(), AnnKind::Lend { mutable: kind.exclusive() }).iter()
                .flat_map(|a| &a.ingredients).find_map(|i| match i {
                    Ingredient::Implicit(crate::svg_generator::data::ImplicitRef::Receiver { .. }) => Some(" (as self)"),
                    _ => None,
                }).unwrap_or("");
            let callee = styled_name_html(endpoint_callee(&body.model, holder).unwrap_or(&to_name));
            let (how, access) = if kind.exclusive() { ("mutable", "read or write") } else { ("shared", "read") };
            call_titles.insert(id, format!("A {how} reference to {} is passed to {callee}{receiver}. {callee} may {access} it", payload.to_html()));
        }
    }
    // Task E: each column end at the dot of its exact sites
    // (`painted_end`).
    for (side, rap, sites) in [("from", from.extract_rap(), from_sites), ("to", to.extract_rap(), to_sites)] {
        // (A call's end is its logo, not a column's dot.)
        let Some(rap) = rap.filter(|r| !r.is_fn()) else { continue };
        let Some((place, _)) = body.model.column_place(vd.column_places.get(rap.hash()).map_or(&[], Vec::as_slice), vd.synthetic_places.get(rap.hash())) else { continue };
        let n = DotColumn(place.place_ix, *rap.hash());
        // (D42: a call's result prepared for a struct literal's
        // field, `FieldPrep`, goes into the field's mark on the
        // call's row, not the store's.)
        let prepared = side == "to" && body.model.constructions.iter().flat_map(|c| &c.prepared)
            .any(|p| p.column == *rap.name() && p.row == row && p.call.is_some());
        if let (true, Some(&[(x, dy)])) = (prepared, col_dots.get(&(body.function.body.index, n.clone(), y)).map(Vec::as_slice)) {
            ends.insert((id, *rap.hash()), x);
            if dy != y { end_ys.insert((id, *rap.hash()), dy); }
            continue;
        }
        // (lfR, R5, G6: a reference passed into a call whose
        // argument was made on an earlier row, `look(loop { break
        // re; })`, is passed on the call's row, where the call
        // runs. Its exact site is the reborrow's dot above; the
        // call's mark goes on the column's dot on the call's row,
        // the reborrow lane's end, never on the earlier one.)
        let call_row_dot = (side == "from" && matches!(arrow, Arrow::Borrow { .. }) && to_ep.is_call())
            .then(|| col_dots.get(&(body.function.body.index, n.clone(), y)))
            .flatten().and_then(|d| match d.as_slice() { [one] => Some(*one), _ => None });
        // (With the lines from rustc's graph a dot knows its instructions:
        // the value goes where the one that stores it is.)
        if let Some(w) = way {
            let Some((x, dy)) = (if side == "from" { w.tail } else { Some(w.head) }) else { continue };
            ends.insert((id, *rap.hash()), x);
            if dy != y { end_ys.insert((id, *rap.hash()), dy); }
            continue;
        }
        if !matches!(arrow, Arrow::Borrow { .. }) {
            use super::Does;
            let does = |at: &BTreeSet<Location>, what: Does| -> Option<(i64, i64)> {
                let found: BTreeSet<(i64, i64)> = st_doers.get(&(body.function.body.index, n.clone())).into_iter().flatten().filter(|d| at.contains(&d.0) && d.3 == what).map(|d| (d.1, d.2)).collect();
                match found.into_iter().collect::<Vec<_>>()[..] { [one] => Some(one), _ => None }
            };
            let set = |f: &dyn Fn(&crate::facts::draw_model::ArrowRecord) -> Vec<Location>| -> BTreeSet<Location> { recs.iter().flat_map(|r| f(r)).collect() };
            let found = match side {
                "to" if matches!(arrow, Arrow::Release { .. }) => does(&set(&|r| r.at.into_iter().collect()), Does::GetsBack),
                "to" => does(&set(&|r| r.at.into_iter().chain(r.producer_at().copied()).collect()), Does::Gets)
                    .or_else(|| does(&set(&|r| r.destination_stores.iter().copied().chain(r.result_store).collect()), Does::Gets))
                    .or_else(|| {
                        // (Through what has no column: where the arms meet.)
                        let made = set(&|r| r.producer_at().copied().into_iter().collect());
                        let to = res.to_ep.place()?;
                        does(&body.graph.ways.iter().filter(|w| !matches!(w.from, crate::facts::graph_lines::through::Source::Column(_)) && made.contains(&w.out) && w.to == *to).map(|w| w.into).collect(), Does::Gets)
                    }),
                _ => None,
            };
            if let Some((x, dy)) = found {
                ends.insert((id, *rap.hash()), x);
                if dy != y { end_ys.insert((id, *rap.hash()), dy); }
                continue;
            }
        }
        // (It leaves its source where the instruction that takes it acts on
        // the source.)
        if side == "from" && res.from_ep.call_at().is_none() && recs.iter().all(|r| r.from_call.is_none()) {
            let at: BTreeSet<Location> = recs.iter().filter_map(|r| r.at).collect();
            let found: BTreeSet<(i64, i64)> = st_doers.get(&(body.function.body.index, n.clone())).into_iter().flatten().filter(|d| at.contains(&d.0)).map(|d| (d.1, d.2)).collect();
            if let [(x, dy)] = found.into_iter().collect::<Vec<_>>()[..] {
                ends.insert((id, *rap.hash()), x);
                if dy != y { end_ys.insert((id, *rap.hash()), dy); }
                continue;
            }
        }
        match painted_end(&body.model, site_dots.get(&(body.function.body.index, n.clone())), sites, y)
            .map(|(x, dy)| match call_row_dot { Some((cx, cy)) if dy < y => (cx, cy), _ => (x, dy) }) {
            Ok((x, dy)) => {
                ends.insert((id, *rap.hash()), x);
                if dy != y { end_ys.insert((id, *rap.hash()), dy); }
            }
            Err(why) => {
                // lfJ (D42): a value or a reference a scrutinee or
                // a `let … else` test hands to a binding whose
                // column doesn't exist yet on the arrow's row (K17
                // draws no receipt there): the arrow ends at the
                // binding's first receipt below, where it gets the
                // value, as rv3 drew it. Only where the column has
                // no dot on or above the row, and one such dot.
                if side == "to" && below {
                    if let Some(at) = first_receipt_below(&body.model, site_dots.get(&(body.function.body.index, n.clone())), y) {
                        ends.insert((id, *rap.hash()), at.0);
                        end_ys.insert((id, *rap.hash()), at.1);
                        continue;
                    }
                }
                // (No painted dot stands for a site of the end: the
                // facts give the end no site, the residual the census
                // lists. Its transfer is still drawn, at the column's
                // one dot on the arrow's row when it has one, which is
                // no choice between marks; never at one of several.)
                if let Some(&[(x, dy)]) = col_dots.get(&(body.function.body.index, n.clone(), y)).map(Vec::as_slice) {
                    ends.insert((id, *rap.hash()), x);
                    if dy != y { end_ys.insert((id, *rap.hash()), dy); }
                }
                // (What the end's records name, and what the column's dots on the row stand for.)
                let rec_ids: Vec<String> = recs.iter().map(|r| format!("{}|at={:?}|loan={:?}|place={:?}",
                    r.effect.as_ref().map_or("-".to_owned(), effect_token), r.at, r.loan, r.place)).collect();
                let row_dots: BTreeSet<String> = site_dots.get(&(body.function.body.index, n.clone())).into_iter().flatten()
                    .filter(|(_, at)| at.iter().any(|p| p.2 == y && p.3 == 0))
                    .flat_map(|(s, _)| body.model.sites.get(*s).effects.iter().map(|e| effect_token(&body.model.effect_ids[e.0 as usize].0))).collect();
                let on_row = col_dots.get(&(body.function.body.index, n.clone(), y)).map_or(0, Vec::len);
                unbound.push(format!("{}\t{from_name}>{to_name}@{row}\t{side}\t{why}\t{}\trow_dots={}\tdots_on_row={on_row}", body.model.function, rec_ids.join(" "), row_dots.into_iter().collect::<Vec<_>>().join(" ")))
            }
        }
    }
    Some(PreparedArrow { id, from, to, moved, condition: None })
}

/// The components of `call`'s arguments the arrow's records put their
/// value or reference into, by the source-side transfers with the same
/// effect (`push((&b, &c))`: field 0 of the argument passed to push()), as
/// (source, component) phrases in HTML. Empty: each record's value is an
/// argument itself, or no transfer says.
fn argument_components(body: &SingleBody, recs: &[&crate::facts::draw_model::ArrowRecord], call: rustc_middle::mir::Location) -> BTreeSet<(String, String, bool)> {
    recs.iter().filter_map(|r| {
        let effect = r.effect.as_ref()?;
        body.model.transfers.iter().find(|t| t.source_side && t.proof.final_at == Some(call)
            && t.proof.argument.is_some() && !t.proof.destination_component.is_empty()
            && t.proof.effects.contains(effect))
            .map(|t| (t.source_phrase.to_html(), t.destination_phrase.to_html(), t.how == "mut"))
    }).collect()
}

/// Stage 3d (non-release): constructs the `GivenArrow` (Move, Copy, StaticBorrow, or
/// MutableBorrow) and records any loan/title metadata for move, return, copy, and borrow arrows.
fn build_transfer_or_borrow_event<'b>(
    bctx: &BodyArrowCtx<'b>,
    st: &mut ArrowEmitState<'_>,
    arrow: &Arrow,
    res: &ResolvedArrow<'b>,
    prep: &PreparedArrow,
) -> crate::svg_generator::data::GivenArrow {
    let body = bctx.body;
    let vd = st.vd;
    let recs = &res.recs;
    let rec = res.rec;
    let row = res.row;
    let id = prep.id;
    let from = prep.from.clone();
    let to = prep.to.clone();
    let to_fn = res.to_fn;
    let copied = res.copied;
    let is_partial = res.is_partial;
    let to_ep = &res.to_ep;
    let named = &res.named;
    let target_callee = &res.target_callee;
    let src_place = &res.src_place;
    let dst_place = &res.dst_place;
    let source_places = &res.source_places;
    let capture_of = &res.capture_of;
    // An aggregate component is not itself the argument. Match
    // the same borrow effect and call operand as the source dot.
    let argument_part = || {
        let Arrow::Borrow { holder, .. } = arrow else { return None };
        let parts = argument_components(body, recs, holder.call_at()?);
        (!parts.is_empty()).then(|| crate::svg_generator::data::ImplicitRef::ArgumentParts(parts.into_iter().collect()))
    };
    // sp1 A3: the part of the column's own value the call's operand
    // borrows, by MIR: `set(&mut slots[0], ..)` borrows `_2[_7]`, "an
    // element of slots"; a guard's `c.to_lowercase()` the Some payload of
    // cmd. Every record agrees: a loan's issue names its place
    // (`place_words`, `payload_label`); the operand's own reborrow through
    // the reference that loan made, the place MIR flow says it refers to
    // (`source_place`). Only parts inside the column's value, no `Deref`:
    // a part reached through a reference keeps its "through r" wording.
    // The generic title names it, never the whole column as if it were
    // passed.
    let operand_part: Option<PlacePhrase> = {
        let projected_part = |p: &crate::facts::schema::PlaceId| {
            let prefix_len = source_places.iter()
                .filter(|sp| sp.local == p.local && p.projection.starts_with(&sp.projection))
                .map(|sp| sp.projection.len())
                .max()
                .unwrap_or(0);
            p.projection[prefix_len..].iter().any(|e| !matches!(e, crate::facts::schema::EndProjection::Deref))
        };
        let has_own_col = |p: &crate::facts::schema::PlaceId| st.body_cols.column_for_place(body.function.body, p).is_some();
        let phrases: Option<BTreeSet<PlacePhrase>> = recs.iter().map(|r| {
            let p = r.source_place.as_ref().filter(|p| projected_part(p) && !has_own_col(p))?;
            if r.loan.is_some() { r.payload_label.clone().or_else(|| r.place_words.clone().filter(|_| r.projected)) }
            else { body.model.place_phrase(p).cloned() }
        }).collect();
        phrases.filter(|l| l.len() == 1).and_then(|l| l.into_iter().next())
            .filter(|p| src_place.as_deref() != Some(p.to_plain().as_str()))
    };
    let operand_part = (matches!(arrow, Arrow::Borrow { .. }) && to_fn).then_some(operand_part).flatten().map(|p| p.to_html());
    let reference_arguments = &mut st.reference_arguments;
    let call_store_notes = &mut st.call_store_notes;
    let matching_anns = |place: Option<&str>, kind: AnnKind| -> Vec<&BodyAnnotation> {
        let Some(place) = place else { return Vec::new() };
        body_annotations(body, place, row, kind)
            .into_iter()
            .filter(|a| ann_matches_callee(a, target_callee.as_deref()))
            .collect()
    };
    let into_ctor_of = |anns: &[&BodyAnnotation]| -> Option<String> {
        anns.iter().flat_map(|a| &a.ingredients).find_map(|i| match i {
            Ingredient::IntoCtor(value) => Some(value.clone()),
            _ => None,
        })
    };
    let carried_with_of = |anns: &[&BodyAnnotation]| -> Option<(String, String)> {
        anns.iter().flat_map(|a| &a.ingredients).find_map(|i| match i {
            Ingredient::CarriedWith(a, b) => Some((a.clone(), b.clone())),
            _ => None,
        })
    };
    let break_alt_of = |anns: &[&BodyAnnotation]| -> Option<BreakAlt> {
        anns.iter().flat_map(|a| &a.ingredients).find_map(|i| match i {
            Ingredient::BreakAlt(alt) => Some((**alt).clone()),
            _ => None,
        })
    };
    match arrow {
        // The legacy Return drawing uses a Copy arrow even when
        // every transfer behind it is a borrow. Keep it only for a
        // bare immutable reference copied to the return place.
        Arrow::Return{..} if res.return_reborrow
            && body.model.return_is_ref
            && !recs.iter().all(|r|r.at.is_some_and(|at|body.named_shared_returns.contains(&at)))
            && rec.is_some_and(|head|recs.iter().all(|other|
                other.transfer_kind()==head.transfer_kind()))=>{
            let is_reborrow=from.is_ref();
            if rec.is_some_and(|r|matches!(r.transfer_kind(),TransferKind::Borrow(k) if k.exclusive())){
                GivenArrow::MutableBorrow{from,to,is_partial,is_reborrow,break_alt:None,via:None,id}
            }else{
                GivenArrow::StaticBorrow{from,to,is_partial,is_reborrow,break_alt:None,via:None,id}
            }
        }
        Arrow::Move { .. } | Arrow::Return { .. } if copied => {
            let anns = matching_anns(src_place.as_deref(), AnnKind::Copy);
            let dst_anns = matching_anns(dst_place.as_deref(), AnnKind::Init);
            // (rtfix1 F13: a call's result the function returns
            // inside a one-field variant, `Ok(buf.as_str())`: the
            // caller receives the `Ok` value, by the MIR value
            // flow from the call to the return place.)
            let returned_in = to_ep.is_caller().then(|| recs.iter().find_map(|r| r.producer_at()
                .and_then(|at| body.returned_paths.get(at)).and_then(|(path, _)| match path.as_slice() {
                    [crate::facts::value_flow::ReturnPart::Variant(variant, _, 1)] => Some(variant.clone()),
                    _ => None,
                }))).flatten();
            GivenArrow::Copy {
                from, to, is_partial,
                into_closure: to_fn && rec.is_some_and(|r| r.transfer == "capture"),
                closure_value: rec.is_some_and(|r| r.transfer != "capture"),
                into_ctor: into_ctor_of(&anns).or_else(|| into_ctor_of(&dst_anns)).or(returned_in),
                id,
                break_alt: break_alt_of(&anns).or_else(|| break_alt_of(&dst_anns)),
            }
        }
        Arrow::Move { .. } | Arrow::Return { .. } => {
            let anns = matching_anns(src_place.as_deref(), AnnKind::Move);
            let dst_anns = matching_anns(dst_place.as_deref(), AnnKind::Init);
            let carried_with = carried_with_of(&anns)
                .filter(|_| rec.and_then(|r| body.model.source_is_part(r, &source_places)) != Some(false));
            let loop_head = anns.iter().flat_map(|a| &a.ingredients).find_map(|i| match i {
                Ingredient::LoopHead(h) => Some(h.clone()),
                _ => None,
            }).unwrap_or_default();
            let via_try = anns.iter().flat_map(|a| &a.ingredients).find_map(|i| match i {
                Ingredient::ViaTry(t) => Some(*t),
                _ => None,
            });
            let capture_self_call = to_fn && recs.iter().any(|r| r.transfer == "capture")
                && matches!(to_ep, Endpoint::Call(_) | Endpoint::CallSite(_))
                && protocol_of_endpoint(body, &to_ep) == Some(Protocol::Call)
                && to_ep.call_at().and_then(|at| body.model.calls.get(&at)).is_some_and(|c| c.callable_place.is_none());
            GivenArrow::Move {
                carried_with, from, to, is_partial,
                into_closure: to_fn && rec.is_some_and(|r| r.transfer == "capture") && !capture_self_call,
                loop_head,
                via_try,
                id,
                break_alt: break_alt_of(&anns).or_else(|| break_alt_of(&dst_anns)),
                closure_value: rec.is_some_and(|r| r.transfer != "capture"),
            }
        }
        Arrow::Copy { .. } => {
            let anns = matching_anns(src_place.as_deref(), AnnKind::Copy);
            let dst_anns = matching_anns(dst_place.as_deref(), AnnKind::Init);
            let capture_self_call = to_fn && recs.iter().any(|r| r.transfer == "capture")
                && matches!(to_ep, Endpoint::Call(_) | Endpoint::CallSite(_))
                && protocol_of_endpoint(body, &to_ep) == Some(Protocol::Call)
                && to_ep.call_at().and_then(|at| body.model.calls.get(&at)).is_some_and(|c| c.callable_place.is_none());
            GivenArrow::Copy {
                from, to, is_partial,
                into_closure: to_fn && rec.is_some_and(|r| r.transfer == "capture") && !capture_self_call,
                closure_value: rec.is_some_and(|r| r.transfer != "capture"),
                into_ctor: into_ctor_of(&anns).or_else(|| into_ctor_of(&dst_anns)),
                id,
                break_alt: break_alt_of(&anns).or_else(|| break_alt_of(&dst_anns)),
            }
        }
        Arrow::Borrow { kind, .. } if to_fn && LoanKind::from_fact(kind).exclusive() => {
            let anns = matching_anns(src_place.as_deref(), AnnKind::Lend { mutable: true });
            let target = arrow_borrow_facts(body, &vd.state_table, arrow,
                &from.extract_rap().map(|r| registered_places(vd, body.function.body, r)).unwrap_or_default()).0;
            let is_reborrow = from.is_ref() && target == BorrowTarget::Referent && capture_of.is_none();
            let of_ref_var = from.is_ref() && target == BorrowTarget::BindingSlot;
            let implicit = capture_implicit(&capture_of, named.as_deref(), &from, kind, false).or_else(argument_part).unwrap_or_else(|| anns.iter().flat_map(|a| &a.ingredients).find_map(|i| match i {
                Ingredient::Implicit(imp) => Some(imp.clone()),
                _ => None,
            }).unwrap_or(crate::svg_generator::data::ImplicitRef::No));
            let deep = anns.iter().flat_map(|a| &a.ingredients).find_map(|i| match i {
                Ingredient::Deep(d) => Some((**d).clone()),
                _ => None,
            });
            // (`mem::swap` / `replace` / `take`, `ManuallyDrop::take`,
            // kept borrows, and through-argument slot transfers:
            // directly from MIR call occurrences.)
            let borrow_locs = |r: &&crate::facts::draw_model::ArrowRecord| {
                r.at.into_iter().chain(r.loan.and_then(|l| vd.state_table.loan(body.function, l)).and_then(|l| l.issue))
            };
            let operand_key = |r: &&crate::facts::draw_model::ArrowRecord| {
                r.effect.as_ref().and_then(|e| match e.slot {
                    crate::facts::effects::EffectSlot::Operand(index) => Some(CallArgKey::Operand(e.occurrence.at, index)),
                    _ => None,
                })
            };
            let matches_call_set = |set: &BTreeSet<CallArgKey>| {
                recs.iter().any(|r| {
                    operand_key(r).is_some_and(|k| set.contains(&k)) || borrow_locs(r).any(|b| match r.consumer {
                        Some(c) => set.contains(&CallArgKey::Borrow(c, b)),
                        None => set.iter().any(|k| matches!(k, CallArgKey::Borrow(_, b2) if *b2 == b)),
                    })
                })
            };
            // A borrow that outlives the call (e.g., `iter_mut` / `deref_mut`
            // feeding an iterator or returned ref, a same-row `IndexMut`
            // feeding an outer call, or a loop-bottom reborrow whose end is
            // reached at the loop's top) does NOT end when the call returns.
            let call_pos: Vec<_> = recs.iter().filter_map(|r| body.model.record_pos(r)).collect();
            let call_loans: BTreeSet<usize> = recs.iter().filter_map(|r| r.loan).collect();
            let released_later = if !call_loans.is_empty() {
                call_loans.iter().any(|&loan| {
                    vd.state_table.loan(body.function, loan)
                        .is_some_and(|info| !info.via_call.is_empty() || info.outlives_call)
                }) || body.model.ends.iter().any(|end| {
                    !end.hold_end && call_loans.contains(&end.loan) && end.row != row
                        && if !call_pos.is_empty() {
                            call_pos.iter().any(|&cp| body.model.exec_order.strictly_can_reach(cp, end.occurrence.at))
                        } else {
                            end.row > row
                        }
                })
            } else {
                from.extract_rap().is_some_and(|rap| {
                    let places = registered_places(vd, body.function.body, rap);
                    body.model.arrow_records.iter().any(|rec| {
                        let Arrow::Release { lender: Some(Lender::Column(l) | Lender::Deref(l)), row: rr, .. } = &rec.arrow else { return false };
                        if *rr == row || !l.place().is_some_and(|p| places.contains(p)) { return false; }
                        let rel_pos = body.model.record_pos(rec)
                            .or_else(|| rec.ends.iter().filter_map(|&e| body.model.ends.get(e))
                                .map(|e| crate::facts::exec::ExecPos::from(e.occurrence.at)).next());
                        match (call_pos.is_empty(), rel_pos) {
                            (false, Some(rp)) => call_pos.iter().any(|&cp| body.model.exec_order.strictly_can_reach(cp, rp)),
                            _ => *rr > row,
                        }
                    })
                })
            };
            let ends_at_call = capture_of.is_none() && !released_later;
            // (str8b / P01: a mutable reference binding whose MIR local
            // is assigned while the reborrow is live — e.g. cursor walks
            // `cur = &mut n.next` or in-place reslicing `slice = &mut slice[1..]`
            // — or repointed on a reachable path after the borrow can itself
            // be given a new reference while the borrow is live.)
            // (txfix25 C058: a reborrow that ends at the call but whose
            // reference is given a new one while it is live, in the call's
            // own arguments, `q.push({ q = &mut b; q.len() })`: MIR assigns
            // q while the two-phase loan of `*q` is in scope, so q itself is
            // usable before the call returns.)
            // (A field holding the reference, `h.r`, is assigned through
            // its base: MIR's assignment is the proof it can be.)
            let mut_binding = from.extract_rap().is_some_and(|r| r.is_mut());
            let repointed_reborrow = is_reborrow && from.extract_rap().is_some_and(|r| r.is_mutref()) && call_loans.iter().any(|&loan| {
                vd.state_table.loan(body.function, loan).is_some_and(|info| {
                    info.lender_reassigned_while_live || mut_binding && !ends_at_call && info.lender_local.zip(info.issue).is_some_and(|(local, issue)| {
                        let pass_local = body.model.pass_locals.contains(&local);
                        body.model.place_at(&PlaceId::local(local)).is_some_and(|place| {
                            place.boundaries.iter().any(|o| {
                                o.effects.contains(&Fx::Repoint) && body.model.boundary_pos(o).is_some_and(|op| {
                                    if pass_local {
                                        body.model.exec_order.strictly_acyclic_reaches(issue, op)
                                    } else {
                                        body.model.exec_order.strictly_can_reach(issue, op)
                                    }
                                })
                            })
                        })
                    })
                })
            });
            if let Some(effect) = recs.iter().find_map(|r| {
                operand_key(r).and_then(|k| body.mem_arg_effects.get(&k).cloned()).or_else(|| {
                    borrow_locs(r).find_map(|b| match r.consumer {
                        Some(c) => body.mem_arg_effects.get(&CallArgKey::Borrow(c, b)).cloned(),
                        None => body.mem_arg_effects.iter().find(|(k, _)| matches!(k, CallArgKey::Borrow(_, b2) if *b2 == b)).map(|(_, v)| v.clone()),
                    })
                })
            }) {
                reference_arguments.insert(id, effect);
            }
            if let Some((source, destination, lender)) = recs.iter().find_map(|r| {
                operand_key(r).and_then(|k| body.call_store_notes.get(&k)).or_else(|| {
                    borrow_locs(r).find_map(|b| match r.consumer {
                        Some(c) => body.call_store_notes.get(&CallArgKey::Borrow(c, b)),
                        None => body.call_store_notes.iter().find(|(k, _)| matches!(k, CallArgKey::Borrow(_, b2) if *b2 == b)).map(|(_, v)| v),
                    })
                })
            }) {
                let call_name = to.extract_rap().map(|r| r.name().as_str()).unwrap_or("");
                call_store_notes.insert(id, crate::svg_generator::hover_messages::reference_slot_transfer(
                    call_name, source, destination, lender.as_deref(),
                ));
            }
            let stored_in_lfl = if capture_of.is_none() && (!from.is_ref() || of_ref_var) { stored_in_of(body, &vd.state_table, &recs) } else { Default::default() };
            let reserved = is_reborrow && !call_loans.is_empty() && call_loans.iter().all(|&loan| vd.state_table.loan(body.function, loan)
                .is_some_and(|info| info.two_phase && info.reserved_uses.is_some() && info.reserved_repoint.is_none()));
            GivenArrow::PassByMutableReference {
                manually_takes: matches_call_set(&body.take_calls),
                from, to, is_reborrow, ends_at_call, repointed_reborrow, reserved,
                implicit, stored_in: stored_in_lfl,
                break_alt: break_alt_of(&anns),
                of_ref_var, deep, part: operand_part.clone(), id,
            }
        }
        Arrow::Borrow { kind, .. } if to_fn => {
            let anns = matching_anns(src_place.as_deref(), AnnKind::Lend { mutable: false });
            let target = arrow_borrow_facts(body, &vd.state_table, arrow,
                &from.extract_rap().map(|r| registered_places(vd, body.function.body, r)).unwrap_or_default()).0;
            let of_ref_var = from.is_ref() && target == BorrowTarget::BindingSlot;
            let implicit = capture_implicit(&capture_of, named.as_deref(), &from, kind, true).or_else(argument_part).unwrap_or_else(|| anns.iter().flat_map(|a| &a.ingredients).find_map(|i| match i {
                Ingredient::Implicit(imp) => Some(imp.clone()),
                _ => None,
            }).unwrap_or(crate::svg_generator::data::ImplicitRef::No));
            let deep = anns.iter().flat_map(|a| &a.ingredients).find_map(|i| match i {
                Ingredient::Deep(d) => Some((**d).clone()),
                _ => None,
            });
            let borrow_locs = |r: &&crate::facts::draw_model::ArrowRecord| {
                r.at.into_iter().chain(r.loan.and_then(|l| vd.state_table.loan(body.function, l)).and_then(|l| l.issue))
            };
            let operand_key = |r: &&crate::facts::draw_model::ArrowRecord| {
                r.effect.as_ref().and_then(|e| match e.slot {
                    crate::facts::effects::EffectSlot::Operand(index) => Some(CallArgKey::Operand(e.occurrence.at, index)),
                    _ => None,
                })
            };
            // (bkfix3: what the callee can do to contents with
            // interior mutability, by the arrow's operands and
            // borrows; a key no call has says nothing, MayChange.)
            let interior = recs.iter().flat_map(|r| {
                let by_borrow: Vec<crate::svg_generator::data::InteriorAccess> = borrow_locs(r).flat_map(|b| match r.consumer {
                    Some(c) => body.interior_calls.get(&CallArgKey::Borrow(c, b)).copied().into_iter().collect::<Vec<_>>(),
                    None => body.interior_calls.iter().filter(|(k, _)| matches!(k, CallArgKey::Borrow(_, b2) if *b2 == b)).map(|(_, a)| *a).collect(),
                }).collect();
                operand_key(r).and_then(|k| body.interior_calls.get(&k).copied()).into_iter().chain(by_borrow)
            }).chain(to_ep.call_at().and_then(|at| body.interior_calls.get(&CallArgKey::Operand(at, 0)).copied()))
                .max().unwrap_or(crate::svg_generator::data::InteriorAccess::MayChange);
            let pointee_interior_mut = !of_ref_var
                && interior != crate::svg_generator::data::InteriorAccess::ReadOnly
                && matches!(&from, ResourceTy::Value(r) if r.is_ref())
                && source_places.iter().any(|p| p.projection.is_empty() && body.interior_mut_pointee_locals.contains(&p.local));
            let stored_in_lfl = if capture_of.is_none() && (!from.is_ref() || of_ref_var) { stored_in_of(body, &vd.state_table, &recs) } else { Default::default() };
            GivenArrow::PassByStaticReference {
                from, to, implicit,
                interior,
                pointee_interior_mut,
                stored_in: stored_in_lfl,
                break_alt: break_alt_of(&anns),
                of_ref_var, deep, part: operand_part.clone(), id,
            }
        }
        Arrow::Borrow { kind, .. } if LoanKind::from_fact(kind).exclusive() => {
            let anns = matching_anns(src_place.as_deref(), AnnKind::Lend { mutable: true });
            let dst_anns = matching_anns(dst_place.as_deref(), AnnKind::Borrow { mutable: true });
            let target = arrow_borrow_facts(body, &vd.state_table, arrow,
                &from.extract_rap().map(|r| registered_places(vd, body.function.body, r)).unwrap_or_default()).0;
            let is_reborrow = from.is_ref() && matches!(target, BorrowTarget::Referent | BorrowTarget::Projected);
            let arrow_loans: Vec<usize> = recs.iter().filter_map(|r| r.loan).collect();
            let any_via_call = arrow_loans.is_empty() || arrow_loans.iter().any(|&l| {
                vd.state_table.loan(body.function, l).is_some_and(|info| !info.via_call.is_empty())
            });
            let via = anns.iter().chain(&dst_anns).flat_map(|a| &a.ingredients).find_map(|i| match i {
                Ingredient::Via(v) => {
                    let lender_ok = v.lenders.is_empty()
                        || src_place.as_deref().is_some_and(|s| {
                            v.lenders.iter().any(|l| l == s || l.strip_prefix(s).is_some_and(|rest| rest.starts_with('.')))
                        });
                    let is_call_result = !matches!(
                        v.carrier,
                        crate::svg_generator::data::ViaCarrier::Part
                            | crate::svg_generator::data::ViaCarrier::StoredBy
                            | crate::svg_generator::data::ViaCarrier::StoredThrough
                            | crate::svg_generator::data::ViaCarrier::ReturnedClosure { .. }
                            | crate::svg_generator::data::ViaCarrier::PatternBinding { from_call: false, .. }
                    );
                    (lender_ok && (!is_call_result || v.tie.constructs_variant || any_via_call)).then(|| (**v).clone())
                }
                _ => None,
            });
            GivenArrow::MutableBorrow {
                from, to, is_partial, is_reborrow,
                break_alt: break_alt_of(&anns).or_else(|| break_alt_of(&dst_anns)),
                via, id,
            }
        }
        Arrow::Borrow { .. } => {
            let anns = matching_anns(src_place.as_deref(), AnnKind::Lend { mutable: false });
            let dst_anns = matching_anns(dst_place.as_deref(), AnnKind::Borrow { mutable: false });
            let target = arrow_borrow_facts(body, &vd.state_table, arrow,
                &from.extract_rap().map(|r| registered_places(vd, body.function.body, r)).unwrap_or_default()).0;
            let is_reborrow = from.is_ref() && matches!(target, BorrowTarget::Referent | BorrowTarget::Projected);
            let arrow_loans: Vec<usize> = recs.iter().filter_map(|r| r.loan).collect();
            let any_via_call = arrow_loans.is_empty() || arrow_loans.iter().any(|&l| {
                vd.state_table.loan(body.function, l).is_some_and(|info| !info.via_call.is_empty())
            });
            let via = anns.iter().chain(&dst_anns).flat_map(|a| &a.ingredients).find_map(|i| match i {
                Ingredient::Via(v) => {
                    let lender_ok = v.lenders.is_empty()
                        || src_place.as_deref().is_some_and(|s| {
                            v.lenders.iter().any(|l| l == s || l.strip_prefix(s).is_some_and(|rest| rest.starts_with('.')))
                        });
                    let is_call_result = !matches!(
                        v.carrier,
                        crate::svg_generator::data::ViaCarrier::Part
                            | crate::svg_generator::data::ViaCarrier::StoredBy
                            | crate::svg_generator::data::ViaCarrier::StoredThrough
                            | crate::svg_generator::data::ViaCarrier::ReturnedClosure { .. }
                            | crate::svg_generator::data::ViaCarrier::PatternBinding { from_call: false, .. }
                    );
                    (lender_ok && (!is_call_result || v.tie.constructs_variant || any_via_call)).then(|| (**v).clone())
                }
                _ => None,
            });
            GivenArrow::StaticBorrow {
                from, to, is_partial, is_reborrow,
                break_alt: break_alt_of(&anns).or_else(|| break_alt_of(&dst_anns)),
                via, id,
            }
        }
        Arrow::Release { .. } => unreachable!("release arrows handled by build_release_event"),
    }
}

/// Stage 3d (release): constructs the `GivenArrow::ReturnLoan` event for an
/// `Arrow::Release`, recording release loans, named-end flags, path qualifiers, and
/// release tooltip wording.
fn build_release_event<'b>(
    bctx: &BodyArrowCtx<'b>,
    st: &mut ArrowEmitState<'_>,
    _arrow: &Arrow,
    lender: &Option<Lender>,
    loan: &usize,
    res: &ResolvedArrow<'b>,
    prep: &PreparedArrow,
) -> crate::svg_generator::data::GivenArrow {
    let body = bctx.body;
    let vd = st.vd;
    let recs = &res.recs;
    let id = prep.id;
    let from = prep.from.clone();
    let to = prep.to.clone();
    let from_ep = &res.from_ep;
    let to_ep = &res.to_ep;
    let to_ep_local = bctx.column_local_ep(st.vd, st.body_cols, to_ep);
    let from_name = res.from_name.clone();
    let titles = &mut st.titles;
    let loans = &mut st.loans;
    let named_ends = &mut st.named_ends;
    let paths = &mut st.paths;
    let ends: Vec<_> = recs.iter().flat_map(|rec| &rec.ends).map(|&i| &body.model.ends[i]).collect();
    loans.insert(id, ends.iter().map(|end| end.loan).collect());
    // (G3: the path every end it draws is on, where the row
    // doesn't show it.)
    let words: BTreeSet<Option<String>> = ends.iter().map(|end|
        (end.conditional || end.qualify_path).then(|| end_path_words(body, end, end.row)).flatten()).collect();
    // (One arrow for ends on several arms of a row, `if c { r.f() }
    // else { r.g() }`: each arm's path.)
    let arms: Option<BTreeSet<(&crate::facts::draw_model::PathId, String)>> = ends.iter().map(|end| (end.conditional || end.qualify_path)
        .then(|| end.path.as_ref().zip(end_arm_labels(body, end, end.row))).flatten()).collect();
    match (words.len(), words.first(), arms) {
        (1, Some(Some(words)), _) => { paths.insert(id, words.clone()); }
        (n, _, Some(arms)) if n > 1 && arms.len() > 1 => {
            let mut labels: Vec<String> = Vec::new();
            for (_, label) in &arms { if !labels.contains(label) { labels.push(label.clone()); } }
            // (D71.3: an `if` with no `else`, by its condition.)
            let no_else = labels.iter().find_map(|l| crate::svg_generator::data::no_else_case(l)).map(with_code_spans);
            let labels: Vec<_> = labels.iter().filter(|l| crate::svg_generator::data::no_else_case(l).is_none())
                .map(|l| crate::svg_generator::hover_messages::escape_tooltip_name(l)).collect();
            match (labels.split_last(), no_else.as_deref()) {
                (Some((only, [])), Some(case)) => { paths.insert(id, format!("On the {only} path and the path where {case}")); }
                (Some((last, rest)), _) if !rest.is_empty() => {
                    let tail = no_else.as_deref().map(|case| format!(" and the path where {case}")).unwrap_or_default();
                    paths.insert(id, format!("On the {} and {last} paths{tail}", rest.join(", ")));
                }
                _ => {}
            }
        }
        _ => {}
    }
    let loan_info = vd.state_table.loan(body.function, *loan);
    // A loan of the reference column itself (its slot), not of
    // what it points to: the model's `Lender::Column`.
    // (R6, lfP: or a reborrow `*returned` the model resolved
    // to the reference column it is, q with `returned =
    // &q`: a loan of q's own slot, never "the data behind q".)
    let rooted = |info: &crate::facts::LoanInfo| info.lender.starts_with('*')
        && info.lender_local.is_some() && to_ep_local.is_some_and(|l| Some(l) != info.lender_local);
    let of_ref_var = to.is_ref() && loan_info.is_some_and(|info|
        info.target_for(&to.extract_rap().map(|r| registered_places(vd, body.function.body, r)).unwrap_or_default()) == BorrowTarget::BindingSlot || rooted(info));
    if let Some(info) = loan_info {
        // The model proves the end when every loan the arrow
        // ends has this holder live and holding it there: by
        // the facts' proof, or (D13 equivalent alternatives)
        // as the loan's direct holder that holds nothing but
        // the loans ending here, one per path (`q = &p` in
        // each arm: on every path q's borrow of p ends).
        let ended: BTreeSet<usize> = ends.iter().map(|end| end.loan).collect();
        let direct = |loan: usize| vd.state_table.loan(body.function, loan).is_some_and(|i|
            from.extract_rap().is_some_and(|rap| registered_places(vd, body.function.body, rap).iter().any(|p| i.direct_holder.as_ref() == Some(p) || i.direct_holders.contains(p))));
        let holds_only_ended = |h: &crate::facts::draw_model::EndHolder| {
            let CellRef::Point(point) = h.before else { return false };
            let col = RowPlanColumn { places: &[h.place.id()], synthetic: None };
            vd.state_table.row_plan_cell(body.function, col, point)
                .and_then(|obs| obs.cell.ok()).is_some_and(|c| !c.holds.is_empty() && c.holds.iter().all(|l| ended.contains(l)))
        };
        // (Contract answer 1: or a reference whose value can
        // hold no other loan there, static data aside (D34):
        // what it refers to is that loan's, statically.)
        let holds_only_this = |h: &crate::facts::draw_model::EndHolder, loan: usize| {
            let CellRef::Point(point) = h.before else { return false };
            let col = RowPlanColumn { places: &[h.place.id()], synthetic: None };
            from.is_ref() && vd.state_table.row_plan_cell(body.function, col, point).and_then(|obs| obs.cell.ok())
                .is_some_and(|c| c.holds.iter().filter(|&&l| !vd.state_table.static_data(body.function, l)).eq([&loan]))
        };
        // (K10, lfG1: or a holder whose value can carry no
        // other loan, by the facts' holders: a reference
        // a call returns from this loan alone, `for s in &u`,
        // `let r = &s[..]`. Issued on every path, so no path
        // reaches the end without it; a field or a `mut`
        // binding can be given another value the holders
        // don't trace, `o.inner = mk(&t)`, so those keep the
        // hedge.)
        // (A whole variable bound without `mut`: nothing
        // but its one initialization gives it a value.)
        let fixed = !from_name.contains(['.', '[']) && from.extract_rap().is_some_and(|r| !r.is_mut());
        // (And the end is the holder's own: its last read on
        // this path is on the end's row, not a row above
        // while another holder kept the loan, `let r = refs[0]`;
        // no other holder ends it with it; and the lender is
        // free after it, as the title says, with no other loan
        // of it still live.)
        let carries_only = |h: &crate::facts::draw_model::EndHolder, end: &crate::facts::draw_model::EndOccurrence| fixed
            && h.last_use == Some(end.row) && !h.through_referent && !h.repointed_away && !h.reassigned_here
            && end.holders.iter().all(|o| o.place.name == from_name || !o.live)
            && end.remaining.as_ref().is_some_and(Vec::is_empty)
            && vd.state_table.loan(body.function, end.loan).is_some_and(|i| i.issuance_path.is_empty())
            && holder_loans(&vd.state_table, body.function, &from.extract_rap().map(|rap| registered_places(vd, body.function.body, rap)).unwrap_or_default()) == BTreeSet::from([end.loan])
            // (The holder's borrow is of the lender as a whole, or
            // of what it points to, "the data behind v", not a part
            // the title would leave out: `Some(s)` of `match &opt`
            // borrows the payload, `(opt as Some).0`.)
            && body.model.arrow_records.iter().filter(|r| r.loan == Some(end.loan)
                && matches!(&r.arrow, Arrow::Borrow { holder, .. } if body.model.endpoint_column(holder) == body.model.endpoint_column(&from_ep)))
                .all(|r| r.place_label.as_deref().is_none_or(|l| l.trim_start_matches('*') == to.name().as_str()));
        // (K3, G5: never where the holder's one reference can
        // refer to one of several lenders ending together,
        // `possible_lenders`: each lender's end keeps the "If q
        // holds …" hedge, the holder's dot says which can.)
        let mut holder_places: Vec<_> = ends.iter().filter_map(|end| match &end.endpoint {
            crate::facts::draw_model::EndEndpoint::Holder(p) => Some(p.id()),
            crate::facts::draw_model::EndEndpoint::LenderOnly => None,
        }).collect();
        if holder_places.is_empty() {
            holder_places = from.extract_rap().map(|rap| registered_places(vd, body.function.body, rap)).unwrap_or_default();
        }
        let alternatives = ends.first().is_some_and(|e| !possible_lenders(body, &vd.state_table, &from_name, &holder_places, from.is_ref(), e.row, true).is_empty());
        // (lfM, R1 inverse: or a loan the holder took directly,
        // on every path, `h.r = &s`, that the holder's lifetime
        // keeps until this row after the holder was given
        // another reference (D2's region end): the borrow is
        // known, so its end isn't hedged.)
        let region_direct = |end: &crate::facts::draw_model::EndOccurrence| direct(end.loan)
            && end.why.iter().any(|w| matches!(w, crate::facts::draw_model::EndWhy::Region(_)))
            && vd.state_table.loan(body.function, end.loan).is_some_and(|i| i.issuance_path.is_empty())
            && end.holders.iter().any(|h| h.place.name == from_name);
        let region_only = !alternatives && !ends.is_empty() && ends.iter().all(|end| region_direct(end));
        // (R6, lfP: a field the model resolved as the
        // holder of a loan stored, completely, only into it
        // and never written again (`field_holder`), `p.a`
        // of the live holder `p`: one reference, this loan.)
        let field_of = |h: &crate::facts::draw_model::EndHolder, _loan: usize| h.live
            && from_name.strip_prefix(h.place.name.as_str()).is_some_and(|rest| rest.starts_with('.'));
        // (bkfix 2: or a holder the model drew this very loan's
        // lend to, from this lender, `let v1_iter = v1.iter()`,
        // `Some(s)` of `match &opt`, `result = longest(..)`, that
        // borrowck says still holds it where it ends, at the
        // holder's last use, with no other live holder, no
        // store that replaced or repointed its value and no
        // region end (the holder given another reference since): the lend
        // arrow already states the borrow, so its end is
        // stated as definitely.)
        let lend_drawn = |h: &crate::facts::draw_model::EndHolder, end: &crate::facts::draw_model::EndOccurrence|
            h.last_use == Some(end.row) && !h.through_referent && !h.repointed_away && !h.reassigned_here
                // (intR10: never where MIR value flow says the
                // holder's slot no longer carries this loan, nor
                // where a mutable loan of a place containing the
                // holder could have given it another reference
                // that the drawing doesn't follow, `rh.r = &t`
                // through `rh = &mut hold` (#1361): say less. A
                // mutable loan of the holder itself,
                // `v1_iter.next()`, changes what it refers to only
                // through its own methods, which keep the loan; nor
                // does a reborrow through it, `&mut *a`.)
                && h.contents.as_ref().is_none_or(|c| c.contains(&end.loan))
                // (intR10: nor where another loan of the lender is
                // still live, `other17 = &v17[0]` beside x17's: no
                // give-back is stated then, #1694.)
                && end.remaining.as_ref().is_none_or(Vec::is_empty)
                && !vd.state_table.loans(body.function).any(|(l, i)| l != end.loan && i.kind == FactBorrowKind::Mut
                    && i.lender != from_name && i.through.as_deref() != Some(from_name.as_str())
                    && i.columns.contains(&h.place.id()))
                // (Never a loan the holder's lifetime kept after
                // it was given another reference, D2: the region
                // title says so.)
                && !end.why.iter().any(|w| matches!(w, crate::facts::draw_model::EndWhy::Region(_)))
                && end.holders.iter().all(|o| o.place.name == from_name || !o.live)
                && vd.state_table.loan(body.function, end.loan).is_some_and(|i| i.issuance_path.is_empty()
                    && from.extract_rap().is_some_and(|rap| registered_places(vd, body.function.body, rap).iter().any(|p| i.holders.contains(p))))
                // (K3, G5: and the holder holds no other loan, of
                // the body's: a reference that can refer to one of
                // several, `c = &x; if .. { c = &y }`, a swap,
                // `longest(&a, &b)`, keeps the hedge.)
                // (A loan of the holder itself, or taken through it,
                // `println!("{}", result)`, is no other one it holds;
                // nor is one of static data, `"xyz"`, which restricts
                // nothing.)
                && vd.state_table.loans(body.function).filter(|(l, i)| from.extract_rap().is_some_and(|rap| registered_places(vd, body.function.body, rap).iter().any(|p| i.holders.contains(p)))
                        && i.lender != from_name && i.through.as_deref() != Some(from_name.as_str())
                        && !vd.state_table.static_data(body.function, *l))
                    .all(|(l, _)| l == end.loan)
                // (K3, G5: never a lend a signature ties to several
                // lenders, `longest(&a, &b)`.)
                && body.model.arrow_records.iter().any(|r| r.loan == Some(end.loan) && r.tied_lenders.len() <= 1
                    && matches!(&r.arrow, Arrow::Borrow { holder, lender, row: lent, .. } if body.model.endpoint_column(holder) == body.model.endpoint_column(&from_ep) && body.model.endpoint_column(lender) == body.model.endpoint_column(&to_ep)
                        // (intR10: and the holder was given no other
                        // value since it received that lend, MIR's Init
                        // or Repoint of its column after the first one,
                        // the receipt (`Some(a)` binding the reference):
                        // `o.inner = mk(&t)` leaves the old loan kept only
                        // by the holder's lifetime, D2; the holder no
                        // longer points to it.)
                        && from.extract_rap().and_then(|rap| body.model.column_place(&registered_places(vd, body.function.body, rap), None).map(|(p, _)| p)).is_none_or(|p| p.boundaries.iter().filter(|b| {
                            let in_span = match (body.model.record_pos(r), body.model.boundary_pos(b)) {
                                (Some(lend_pos), Some(b_pos)) => body.model.exec_order.can_reach(b_pos, end.occurrence.at)
                                    && (body.model.exec_order.can_reach(lend_pos, b_pos)
                                        || !body.model.exec_order.strictly_acyclic_reaches(b_pos, lend_pos)),
                                _ => b.row >= *lent && b.row <= end.row,
                            };
                            in_span && (b.effects.contains(&Fx::Init) || b.effects.contains(&Fx::Repoint))
                        }).count() <= 1)));
        let definite = !alternatives && !ends.is_empty() && ends.iter().all(|end|
            end.holders.iter().any(|h| h.place.name == from_name && h.live
                && (h.proven || direct(end.loan) && holds_only_ended(h) || holds_only_this(h, end.loan) || carries_only(h, end) || lend_drawn(h, end))
                || field_of(h, end.loan)));
        // The legacy title adapter accepts one loan. For
        // coalesced occurrences, use their common typed
        // referent directly instead of dropping the proof.
        let same_borrowed = ends.first().is_some_and(|first| first.borrowed.is_some()
            && ends.iter().all(|end| end.borrowed == first.borrowed && end.kind == first.kind));
        // (lfM, R1 inverse: a loan the holder took directly and
        // then gave up, `h.r = &s; h.r = &t;`, whose end the
        // holder's lifetime decides (D2): neither "h.r's borrow
        // of s ends", which says h.r still holds it, nor the "If
        // h.r holds …" hedge, which doubts a known loan.)
        let region = ends.iter().find_map(|end| end.why.iter().find_map(|w| match w {
            crate::facts::draw_model::EndWhy::Region(r) => Some(r.clone()), _ => None }));
        // (fubatch1: the region holder is the arrow's own
        // holder; another's lifetime, `outer` for `other`'s
        // arrow, would mix two holders in one sentence.)
        let region_title = region.filter(|r| region_only && !definite
            && from_name.split(['.', '[']).next() == Some(r.as_str())).map(|region| {
            let (r, f, l) = (styled_name_html(&region), styled_name_html(&from_name), styled_name_html(&to.name()));
            format!("The borrow checker kept {l} borrowed until {r}'s last use, because {r}'s single lifetime also covered the reference {f} held before. That borrow ends here; it no longer restricts access to {l}")
        });
        // (bkfix 2: a holder whose drawn lend is of a part,
        // reborrowed through the loan of the whole, `Some(s)`
        // of `match &opt`, is named with that part: never
        // "s's shared borrow of opt", the whole s doesn't
        // point to.)
        let part_lend = {
            let loans: BTreeSet<usize> = ends.iter().map(|e| e.loan).collect();
            let mut lends = body.model.arrow_records.iter().filter(|r| r.loan.is_some_and(|l| loans.contains(&l))
                && matches!(&r.arrow, Arrow::Borrow { holder, .. } if body.model.endpoint_column(holder) == body.model.endpoint_column(&from_ep))).peekable();
            lends.peek().is_some() && lends.all(|r| r.payload_label.is_some())
        };
        // (D78: a release from one of several possible lenders,
        // `result = longest(&string1, &string2)`. The holder's
        // region contains each loan, so the borrow checker kept
        // each lender borrowed until the holder's last use,
        // whichever one it refers to: each end is definite, and
        // says why the lender stayed borrowed. Only where the
        // holder holds the loan at its end, at its last use, with
        // no other live holder and no region end.)
        let held: Vec<usize> = vd.state_table.loans(body.function).filter(|(l, i)| holder_places.iter().any(|p| i.holders.contains(p))
            && i.lender != from_name && i.through.as_deref() != Some(from_name.as_str())
            && !vd.state_table.static_data(body.function, *l)).map(|(l, _)| l).collect();
        let several = held.len() > 1 && ends.first().is_some_and(|first| held.iter().all(|&l| body.model.ends.iter().any(|e| e.loan == l
            && e.row == first.row && e.reason == crate::facts::draw_model::EndReason::LoanEnds
            && e.holders.iter().any(|h| h.place.name == from_name && h.live && h.last_use == Some(e.row)))));
        // (agg4, REL-HEDGE under D78: or a lender reached through
        // the reference column, `Lender::Deref`, "the data behind
        // p10": the holder's region holds that reborrow beside
        // its other loans just the same.)
        let behind = matches!(lender, Some(Lender::Deref(l)) if to.extract_rap().is_some_and(|rap| l.place().is_some_and(|p| registered_places(vd, body.function.body, rap).contains(p))));
        let shared_only_from = from.extract_rap().is_some_and(|rap| {
            (rap.is_ref() && !rap.is_mutref())
                || registered_places(vd, body.function.body, rap).iter()
                    .any(|p| vd.state_table.option_ref_copy(body.function, p, ends.first().map(|e| e.row)) == Some(true))
                || (!holder_places.is_empty() && holder_places.iter().all(|p| body.shared_only_holders.contains(p)))
        });
        let downgraded_end = info.kind == FactBorrowKind::Mut && shared_only_from;
        let possible_title = (!definite && (alternatives || several) && !ends.is_empty() && info.projected.is_none()
            && matches!(lender, Some(Lender::Column(l) | Lender::Deref(l)) if to.extract_rap().is_some_and(|rap| l.place().is_some_and(|p| registered_places(vd, body.function.body, rap).contains(p))))
            && ends.iter().all(|end| end.reason == crate::facts::draw_model::EndReason::LoanEnds
                && end.holders.iter().any(|h| h.place.name == from_name && h.live && h.last_use == Some(end.row)
                    && !h.through_referent && !h.repointed_away && !h.reassigned_here)
                && end.holders.iter().all(|o| o.place.name == from_name || !o.live)
                && !end.why.iter().any(|w| matches!(w, crate::facts::draw_model::EndWhy::Region(_)))))
            .then(|| crate::svg_generator::hover_messages::loan_kind_word(info)).flatten()
            .map(|kind| {
                let lender_html = if behind { crate::facts::place_wording::data_behind(&styled_name_html(&to.name())) }
                    else if of_ref_var { crate::facts::place_wording::reference_slot(&styled_name_html(&to.name())) }
                    else { styled_name_html(&to.name()) };
                let val = if of_ref_var || crate::svg_generator::data::holds_copy_value(&to) { "value" } else { "resource" };
                let conditional = ends.iter().any(|e| e.issued_on_some_paths);
                let still_live = ends.iter().any(|e| e.released_after_issue);
                use crate::svg_generator::hover_messages::ReleaseLink;
                let field = match (holder_places.as_slice(), info.lender_place.as_ref()) {
                    ([h], Some(_)) if from.is_ref() && ends.len() == 1 && !conditional =>
                        reborrowed_field(vd, body, h, ends[0].loan),
                    _ => None,
                };
                let link = if let Some(field) = field {
                    ReleaseLink::Field(field)
                } else if !info.via_call.is_empty() {
                    ReleaseLink::Call
                } else if holder_places.iter().any(|p| vd.state_table.option_ref_copy(body.function, p, Some(ends[0].row)).is_some()) {
                    ReleaseLink::Option
                } else if from.is_ref() && holder_places.iter().any(|p| ends.iter().any(|e|
                    super::holder_points_elsewhere(body, e, p, e.row).is_some())) {
                    ReleaseLink::Tracked
                } else if from.is_ref() && ends.iter().all(|end| direct(end.loan))
                    && !holder_places.iter().any(|p| body.flow.references.exposure.at.contains_key(&p.local)) {
                    ReleaseLink::Direct
                } else {
                    ReleaseLink::Tracked
                };
                crate::svg_generator::hover_messages::possible_lender_end_title(
                    &from_name, kind, &lender_html, val, conditional, still_live, downgraded_end, link)
            });
        // (bkfix2 9: no "On this path" where the holder is
        // given a value only by this loan, `Message::Write(s)`
        // binding `s = &(*self).0` in Book c6_11: it exists
        // only on the path the borrow was taken on.)
        let bound_by_loan = definite && fixed && (from.extract_rap().is_some_and(|rap| registered_places(vd, body.function.body, rap).iter().any(|p| info.direct_holder.as_ref() == Some(p)))
                || !info.direct_holders.is_empty() && from.extract_rap().is_some_and(|rap| info.direct_holders.iter().all(|p| registered_places(vd, body.function.body, rap).contains(p))))
            && from.extract_rap().and_then(|rap| body.model.column_place(&registered_places(vd, body.function.body, rap), None).map(|(p, _)| p)).is_some_and(|p| p.boundaries.iter().filter(|b| b.effects.contains(&Fx::Init)).map(|b| b.at).collect::<BTreeSet<_>>().len() == 1);
        if bound_by_loan { paths.entry(id).or_default(); }
        // (agg4, REL-HEDGE, D3/D78: a reborrow through a reference
        // column that MIR kills where that reference goes out of
        // scope, `StorageDead(r2)` at the end of the `else` that
        // declared it, `Some(r2)` stored in y: on this path the
        // holder surely holds it, so no "If y holds …" hedge. What
        // ends is r2 (and the loan's restriction through it); y keeps
        // the reborrowed reference, and the borrow r2 made goes on.)
        // (Any binding the column draws: two `r`s in sibling arms
        // share one.)
        let scope_locals: BTreeSet<rustc_middle::mir::Local> = to.extract_rap().into_iter().flat_map(|rap| registered_places(vd, body.function.body, rap)).filter(|p| p.projection.is_empty()).map(|p| p.local).collect();
        let scope_title = (behind && !ends.is_empty()
            && ends.iter().all(|end| scope_locals.iter().any(|local| body.scope_end_sites.get(local).is_some_and(|sites| sites.contains(&end.occurrence.at)))
                && end.holders.iter().any(|h| h.place.name == from_name && h.live)))
            .then(|| crate::svg_generator::hover_messages::loan_kind_word(info)).flatten().map(|kind| {
                let (h, r) = (styled_name_html(&from_name), styled_name_html(&to.name()));
                let made: BTreeSet<String> = vd.state_table.loans(body.function).filter(|(l, i)| !ended.contains(l)
                    && from.extract_rap().is_some_and(|rap| registered_places(vd, body.function.body, rap).iter().any(|p| i.holders.contains(p))) && to.extract_rap().is_some_and(|rap| registered_places(vd, body.function.body, rap).iter().any(|p| i.holders.contains(p)))
                    && i.lender != to.name() && !i.lender.starts_with('*'))
                    // (intR17: as the student writes it, `place_wording`.)
                    .map(|(_, i)| i.reference_phrase.as_ref().map_or_else(|| styled_name_html(&i.lender), PlacePhrase::to_html)).collect();
                let rest = match made.iter().collect::<Vec<_>>().as_slice() {
                    [lender] => format!(" {h} still holds the borrow of {lender} that {r} made, so {lender} stays borrowed"),
                    _ => String::new(),
                };
                // (txfix12: r goes out of scope, not the reborrow h holds:
                // the gate above requires h to be live after this point.)
                format!("{r} goes out of scope here, so the borrow checker no longer tracks {h}'s {kind} reborrow through {r}; {h} still holds the reference it made.{rest}")
            });
        let vector = match holder_places.as_slice() {
            [p] if p.projection.is_empty() => Some(p.local),
            _ => None,
        };
        let shared_vector = vector.is_some_and(|p| body.model.shared_vectors.contains(&p));
        let pair = vector.and_then(|p| body.model.mixed_pairs.get(&p));
        if let Some(title) = region_title.clone() {
            titles.insert(id, title);
        } else if let Some(title) = scope_title {
            titles.insert(id, title);
        } else if !definite && info.runs && !behind && info.kind == FactBorrowKind::Mut
            && (pair.is_some() || shared_vector && of_ref_var)
            && to.extract_rap().is_some_and(|rap| registered_places(vd, body.function.body, rap).iter().any(|p| info.whole.contains(p))) {
            let h = styled_name_html(&from_name);
            let l = styled_name_html(&to.name());
            let place = if of_ref_var { crate::facts::place_wording::reference_slot(&l) } else { l };
            let access = pair.map_or("Each entry is a shared reference",
                |&i| crate::svg_generator::hover_messages::pair_permissions(i));
            let movement = if of_ref_var { "" } else { " Ending the borrow doesn't move the value." };
            titles.insert(id, format!("If the mutable borrow of {place} is still live through {h}, it ends here and stops restricting access.{movement} {access}"));
        } else if let Some(title) = possible_title {
            titles.insert(id, title);
        } else if !definite && info.runs && !of_ref_var && !behind && info.kind == FactBorrowKind::Mut
            && to.extract_rap().is_some_and(|rap| registered_places(vd, body.function.body, rap).iter().any(|p| info.whole.contains(p)))
            && (shared_only_from || !holder_places.is_empty() && holder_places.iter()
                .all(|p| p.projection.is_empty() && (body.model.shared_vectors.contains(&p.local) || body.model.shared_tuple_vectors.contains(&p.local)))) {
            let h = styled_name_html(&from_name);
            let l = styled_name_html(&to.name());
            let value = if crate::svg_generator::data::holds_copy_value(&to) { "value" } else { "resource" };
            titles.insert(id, format!("If {h} holds a shared reference backed by the mutable borrow of {l}, that borrow ends here. It no longer restricts access to {l}. Ending the borrow doesn't move the {value}"));
        } else if info.projected.is_none() && !behind && !of_ref_var && !part_lend
            // Distinct issues for the same lender still prove the
            // lender. A loop or a conditional overwrite can instead
            // bring a reference to a different place to this release.
            && (held.iter().filter_map(|&loan| vd.state_table.loan(body.function, loan))
                .any(|other| other.whole.is_disjoint(&info.whole) && !other.whole.is_empty())
            && holder_places.iter().any(|p| ends.iter().any(|e| e.holders.iter().any(|h|
                h.place.id() == *p && h.carried_on_some_paths && (h.reassigned_here || h.proven))))
                // A field can instead hold a temporary from a sibling
                // arm. That temporary has no lender column of its own.
                || ends.iter().any(|end| end.issued_on_some_paths)
                    && vd.state_table.loans(body.function).any(|(_, alt)| alt.source == LoanSource::Temporary
                        && info.direct_holders.intersection(&alt.direct_holders).any(|p| !p.projection.is_empty())
                        && info.issuance_path.iter().any(|a| alt.issuance_path.iter().any(|b|
                            a.switch == b.switch && a.successor != b.successor))))
            && to.extract_rap().is_some_and(|rap| registered_places(vd, body.function.body, rap).iter().any(|p| info.whole.contains(p))) {
            let h = styled_name_html(&from_name);
            let l = styled_name_html(&to.name());
            let kind = crate::svg_generator::hover_messages::loan_kind_word(info).map_or(String::new(), |k| format!(" {k}"));
            let value = if crate::svg_generator::data::holds_copy_value(&to) { "value" } else { "resource" };
            titles.insert(id, format!("On paths where {h} holds this{kind} borrow of {l}, it ends here. This borrow no longer restricts access to {l}. Ending the borrow doesn't move the {value}"));
        } else if info.runs && to.extract_rap().is_some_and(|rap| registered_places(vd, body.function.body, rap).iter().any(|p| info.whole.contains(p))) && (ends.len() == 1 || !definite) && !(definite && part_lend) {
            // (txfix18 C072: a holder of a shared reference made from a
            // mutable borrow, `let k = r;` with `r: &String = &mut a`, holds
            // no mutable borrow of its own: "k's mutable borrow of a" would
            // say it does.)
            if downgraded_end && definite {
                let column = styled_name_html(&to.name());
                let val = if crate::svg_generator::data::holds_copy_value(&to) { "value" } else { "resource" };
                // (The loan's path, as `arrow_end_title` words a named end.)
                let path = if info.issued_on.is_some() || !info.issuance_path.is_empty() { "On this path, the" } else { "The" };
                titles.insert(id, format!("{path} mutable borrow of {column} that {}'s shared reference relies on ends. This borrow no longer restricts access to {column}. Ending the borrow doesn't move the {val}",
                    styled_name_html(&from_name)));
            } else {
                named_ends.insert(id, definite);
            }
        } else if let (true, None, Some(kind)) = (definite && (ends.len() == 1 || same_borrowed), &info.projected,
            crate::svg_generator::hover_messages::loan_kind_word(info)) {
            let column = styled_name_html(&to.name());
            let place = if !rooted(info) && (matches!(lender, Some(Lender::Deref(_)))
                || to.is_ref() && info.target_for(&to.extract_rap().map(|r| registered_places(vd, body.function.body, r)).unwrap_or_default()) == BorrowTarget::Referent) {
                crate::facts::place_wording::data_behind(&column)
            } else if of_ref_var {
                crate::facts::place_wording::reference_slot(&column)
            } else if to.extract_rap().is_some_and(|rap| registered_places(vd, body.function.body, rap).iter().any(|p| info.part_of.contains(p))) || part_lend {
                // (lfJ, K14: the part as its borrow names it,
                // `the Some payload of opt`, where every
                // borrow of the ending loans names one.)
                let loans: BTreeSet<usize> = ends.iter().map(|e| e.loan).collect();
                let labels: Option<BTreeSet<PlacePhrase>> = body.model.arrow_records.iter()
                    .filter(|r| r.loan.is_some_and(|l| loans.contains(&l)) && match &r.arrow {
                        // (bkfix 2: the holder's own lend, for a reborrow.)
                        Arrow::Borrow { holder, .. } => !part_lend || body.model.endpoint_column(holder) == body.model.endpoint_column(&from_ep),
                        _ => false,
                    })
                    .map(|r| r.payload_label.clone()).collect();
                match labels.as_ref().map(|l| l.iter().collect::<Vec<_>>()).as_deref() {
                    Some([one]) => one.to_html(),
                    _ => format!("part of {column}"),
                }
            } else if info.box_payload && to.extract_rap().is_some_and(|rap| registered_places(vd, body.function.body, rap).iter().any(|p| info.whole.contains(p))) {
                crate::facts::place_wording::contents_of(&column)
            } else { column };
            let plain = of_ref_var || crate::svg_generator::data::holds_copy_value(&to);
            let val = if plain { "value" } else { "resource" };
            let on_path = (info.issued_on.is_some() || !info.issuance_path.is_empty()) && !bound_by_loan;
            titles.insert(id, if downgraded_end {
                let prefix = if on_path { "On this path, the" } else { "The" };
                format!("{prefix} mutable borrow of {place} that {}'s shared reference relies on ends. This borrow no longer restricts access to {place}. Ending the borrow doesn't move the {val}",
                    styled_name_html(&from.name()))
            } else if (part_lend || to.extract_rap().is_some_and(|r| r.conditional_payload())) && kind=="shared" {
                let path=if on_path { "On this path, " } else { "" };
                format!("{path}{}'s shared borrow of {place} ends without moving the value",styled_name_html(&from.name()))
            } else {
                let issued = (on_path && info.line > 0 && ends.iter().all(|e| e.issued_on_some_paths && e.path.is_none() && e.row != info.line))
                    .then(|| crate::row_space::shown_line(info.line));
                let title = crate::svg_generator::hover_messages::proven_loan_end_title(&from.name(), kind, &place, val, on_path && issued.is_none());
                issued.map_or_else(|| title.clone(), |line| format!("If the borrow at L{line} was taken, {title}"))
            });
        } else if let Some(proj) = info.projected.as_ref().filter(|_| !alternatives && shared_vector && info.kind == FactBorrowKind::Mut) {
            let place = crate::svg_generator::hover_messages::projected_place_html(proj);
            titles.insert(id, format!("The mutable borrow of {place} tracked through {} ends. Each entry is a shared reference", styled_name_html(&from_name)));
        } else if let Some(proj) = info.projected.as_ref().filter(|_| !alternatives) {
            let kind = crate::svg_generator::hover_messages::loan_kind_word(info)
                .map_or(String::new(), |k| format!(" {k}"));
            titles.insert(
                id,
                format!(
                    "{}'s{kind} borrow of {} ends",
                    styled_name_html(&from.name()),
                    crate::svg_generator::hover_messages::projected_place_html(proj),
                ),
            );
        }
    }
    // lfT (R5, G3): an end after a loop, live on some of
    // its exits only (`EndOccurrence::bypassed` names the
    // others, where the borrow had already ended): the
    // holder's end says which exits, and the others.
    if let ([end], Some(holder)) = (ends.as_slice(), Some(from.name()).filter(|h| *h != to.name())) {
        if let (Some(words), Some(Lender::Column(lender @ Endpoint::Place(_)))) = (end.path.as_ref()
            .filter(|p| p.kind == crate::facts::draw_model::PathKind::LoopBreak).and_then(|p| p.words.clone()), &end.lender) {
            let kind = if end.kind.exclusive() { "mutable" } else { "shared" };
            let l = styled_name_html(body.model.endpoint_wording(lender));
            let when = end.call_return.as_deref().map_or_else(String::new, |c| format!(" when {} returns", styled_name_html(c)));
            let earlier = match end.bypassed.as_slice() {
                [] => String::new(),
                [(other, ..)] => format!(" The borrow has already ended, if {other}."),
                more => format!(" On each other way out of the loop ({}), the borrow has already ended.",
                    more.iter().map(|(w, ..)| w.strip_prefix("the loop ended with ").unwrap_or(w).to_owned()).collect::<Vec<_>>().join("; ")),
            };
            titles.insert(id, with_code_spans(&format!("{}'s {kind} borrow of {l} ends{when}, if {words}.{earlier} This borrow no longer restricts access to {l}",
                styled_name_html(&holder))));
        }
    }
    if body.loan_kinds.get(loan).is_some_and(|kind| kind.exclusive()) {
        GivenArrow::MutableDie { from, to, of_ref_var, id }
    } else {
        GivenArrow::StaticDie { from, to, of_ref_var, id }
    }
}

// A call may supply only one component of a staged result, e.g.
// `break 'blk Some(c())`. Follow the producer even across the wrapper.
fn callable_component(body: &SingleBody, res: &ResolvedArrow<'_>, ev: &GivenArrow) -> Option<String> {
    let part = res.destination_part.as_ref().or_else(|| {
        if res.to_ep.is_caller() { return None; }
        let prod = res.recs.iter().find_map(|r| r.producer_at().or(r.at.as_ref()))?;
        body.model.transfers.iter().find(|t| t.row == res.row && t.producer == Some(*prod)
            && !t.proof.destination_component.is_empty()).map(|t| &t.destination_phrase)
    })?;
    let copy = matches!(ev, GivenArrow::Copy { .. }) || res.copied
        || res.rec.is_some_and(|r| r.value_type.is_some_and(|t| t.copy));
    let how = if copy { "copied" } else { "moved" };
    Some(format!("is {how} into {}", part.to_html()))
}

/// Stage 3e: computes override arrow titles (array copies, wrapper/projected moves,
/// call-result parts, deref coercions, and staged branch bindings) into `st.titles`.
fn build_arrow_override_title<'b>(
    bctx: &BodyArrowCtx<'b>,
    st: &mut ArrowEmitState<'_>,
    arrow: &Arrow,
    res: &ResolvedArrow<'b>,
    prep: &mut PreparedArrow,
    ev: &crate::svg_generator::data::GivenArrow,
) {
    let body = bctx.body;
    let vd = st.vd;
    let body_cols = st.body_cols;
    let recs = &res.recs;
    let rec = res.rec;
    let row = res.row;
    let id = prep.id;
    let from_fn = res.from_fn;
    let to_fn = res.to_fn;
    let copied = res.copied;
    let staged = res.staged;
    let staged_binding = res.staged_binding;
    let unique = res.unique;
    let coercion = res.coercion;
    let to_ep = &res.to_ep;
    let from_name = res.from_name.clone();
    let to_name = &res.to_name;
    let written = &res.written;
    let named_phrase = &res.named_phrase;
    let to_place_phrase = &res.to_place_phrase;
    let to_place = &res.to_place;
    let via = &res.via;
    let destination_part = &res.destination_part;
    let from_base = &res.from_base;
    let result_call = &res.result_call;
    let return_reborrow = res.return_reborrow;
    let tied_targets = &res.tied_targets;
    let titles = &mut st.titles;
    let result_of = |noun: &str| match written {
        // (D19: an operator's result is named by its expression.)
        Some(w) if crate::facts::draw_model::operator_written(w).is_some() =>
            crate::facts::draw_model::result_words(w, &|n: &str| styled_name_html(n)),
        Some(w) if w == "the inline closure call" => format!("{noun} returned by the inline closure call"),
        Some(w) => crate::facts::draw_model::result_noun_words(noun, w, &|n: &str| styled_name_html(n)),
        None => format!("{noun} {}() returns", styled_name_html(&from_name)),
    };
    let component_move = |part: &PlacePhrase, preparing: bool| {
        let how = if matches!(&ev, GivenArrow::Copy { .. }) { "copied" } else { "moved" };
        let pending = if preparing { "the value being prepared for " } else { "" };
        format!("{} is {how} into {pending}{}", result_of("The value"), part.to_html())
    };
    let col_dots = st.col_dots;
    let y = res.y;
    let own_column_place = |p: &PlaceId| !p.projection.contains(&crate::facts::schema::EndProjection::Deref)
        && !p.projection.iter().any(|e| matches!(e, crate::facts::schema::EndProjection::Downcast(_)))
        && bctx.bound_endpoint(vd, body_cols, &Endpoint::Place(p.clone())).is_some()
        && (rec.is_none_or(|r| r.via.is_none())
            || bctx.dot_key_ep(vd, body_cols, &Endpoint::Place(p.clone())).is_some_and(|n| col_dots.contains_key(&(body.function.body.index, n, y))));
    // A closure's unique capture (`&uniq`, rustc's kind for a
    // closure writing through a `&mut` it captures) isn't an
    // ordinary shared borrow.
    // Never leak MIR downcast syntax like `(opt as Some).0` into tooltips.
    let named_phrase = named_phrase.clone().filter(|p| {
        let l = p.to_plain();
        let has_own = payload_source_phrase(body, arrow).is_none()
            && rec.and_then(|r| r.source_place.as_ref()).is_some_and(|p| !p.projection.is_empty() && own_column_place(p));
        (!has_own || coercion) && !l.starts_with('(') && !l.contains(" as ")
    });
    let named_phrase = named_phrase.or_else(|| to_place_phrase.is_some().then(|| PlacePhrase::code(ev.endpoints().0.name())));
    let named = named_phrase.as_ref().map(PlacePhrase::to_plain);
    // M0: a part of a call's result (an element, a subslice, a
    // payload, a field) is never described as the whole result.
    let call_part = rec.and_then(|r| r.call_result.as_ref()).filter(|o| !o.projection.is_empty());
    let wrapped_in = recs.iter().find_map(|r| r.wrapped_in.clone());
    let alternative = to_fn && !staged && !unique && recs.iter().any(|r| r.alternative.is_some());
    // (txfix19: a column's value MIR puts into an aggregate it builds for
    // a call's argument, `aggregate_destination_phrase`: no record of
    // this arrow is the call's own operand, and each names the aggregate.)
    let into_argument_part = (to_fn && !from_fn && !staged && !unique && !recs.is_empty()
        && recs.iter().all(|r| r.call.is_none() && r.protocol.is_none() && r.from_protocol.is_none() && r.operand_of.is_empty() && r.consumer.is_none()
            && r.destination_label.as_ref().is_some_and(|l| !l.to_plain().contains("returned to the caller"))))
        .then(|| recs.iter().find_map(|r| r.destination_label.clone().map(|l| (l, recs.iter().any(|r| r.destination_converted))))).flatten();
    let array_copy = matches!(ev, GivenArrow::Copy { .. }).then(|| recs.iter()
        .find_map(|r| body.array_copies.get(&(r.at.clone()?, to_name.clone())))).flatten();
    // The source read is a copy. The receiving operand is the
    // converted value, including for a cast into the return place.
    let conversions = recs.first().map(|r| &r.conversions)
        .filter(|c| !c.is_empty() && recs.iter().all(|r| &r.conversions == *c && r.destination_label.is_none()));
    if let (Some(types), GivenArrow::Copy { .. }) = (conversions, ev) {
        let src = recs[0].place_words.as_ref().or(named_phrase.as_ref())
            .map_or_else(|| styled_name_html(&from_name), PlacePhrase::to_html);
        let ty = types.iter().map(|t| styled_name_html(t)).collect::<Vec<_>>().join(", then to ");
        let dest = if to_ep.is_caller() { "The caller".to_owned() } else { styled_name_html(to_name) };
        titles.insert(id, format!("{dest} receives a copy of {src} converted to {ty}"));
    } else if let Some(title) = array_copy {
        titles.insert(id, title.clone());
    } else if let (Some(wrapper), GivenArrow::Move { .. } | GivenArrow::Copy { .. }, true, false, false) = (&wrapped_in, &ev, from_fn && to_fn && destination_part.is_none(), unique, staged) {
        let (_, to_ty) = ev.endpoints();
        let article = if wrapper.starts_with(['A', 'E', 'I', 'O', 'U']) { "an" } else { "a" };
        let what = match wrapper.as_str() { "tuple" => "a tuple".to_owned(), "array" => "an array".to_owned(), "value" => "a new value".to_owned(),
            w => format!("{article} {} value", styled_name_html(w)) };
        let verb = if matches!(ev, GivenArrow::Copy { .. }) { "copied" } else { "moved" };
        titles.insert(id, format!("{} is {verb} into {what}, which is passed to {}",
            result_of("The value"), styled_name_html(&to_ty.name())));
    } else if let (Some((label, converted)), GivenArrow::Move { .. } | GivenArrow::Copy { .. }) = (into_argument_part, &ev) {
        // (txfix19: the value goes into an aggregate MIR builds for the
        // argument, `takeh(Tag { label: u })`, `payload(Ok(bound as i32))`:
        // it becomes part of what the call gets, not the argument itself.)
        let (from_ty, to_ty) = ev.endpoints();
        let src = named_phrase.as_ref().map_or_else(|| styled_name_html(&from_ty.name()), PlacePhrase::to_html);
        let callee = styled_name_html(&to_ty.name());
        titles.insert(id, match (&ev, converted) {
            (GivenArrow::Copy { .. }, false) => format!("A copy of {src} is put into {} and becomes part of the value passed to {callee}", label.to_html()),
            (GivenArrow::Copy { .. }, true) => format!("A copy of {src}, converted with {}, is put into {} and becomes part of the value passed to {callee}", styled_name_html("as"), label.to_html()),
            _ => format!("{src}'s value is moved into {} and becomes part of the value passed to {callee}", label.to_html()),
        });
    } else if let (Some(parts), GivenArrow::Move { .. } | GivenArrow::Copy { .. }) = (to_ep.call_at().filter(|_| to_fn && !from_fn && !staged && !unique)
        .map(|call| argument_components(body, recs, call)).filter(|p| !p.is_empty()), &ev) {
        // (r57k1 A1: into a component of an aggregate MIR builds for the
        // argument, through a branch value or nested aggregates,
        // `take_opt(Some(if c { g } else { h }))`: the component, by the
        // transfer the source's dot states, never the call as receiver.)
        let verb = if matches!(ev, GivenArrow::Copy { .. }) { "Copy" } else { "Move" };
        titles.insert(id, parts.iter().map(|(src, part, _)| format!("{verb} from {src} to {part}")).collect::<Vec<_>>().join(". "));
    } else if let (true, GivenArrow::Move { .. } | GivenArrow::Copy { .. }) = (alternative, &ev) {
        let (from_ty, to_ty) = ev.endpoints();
        let src = named_phrase.as_ref().map_or_else(|| styled_name_html(&from_ty.name()), PlacePhrase::to_html);
        let verb = if matches!(ev, GivenArrow::Copy { .. }) { "copied" } else { "moved" };
        prep.condition = Some(MoveCondition::BranchValue);
        titles.insert(id, format!("{BRANCH_VALUE}, {src} is {verb} into it, and that value is passed to {}",
            styled_name_html(&to_ty.name())));
    } else if let (true, true, GivenArrow::Copy { .. }) = (named.is_none() && !from_fn
        && recs.iter().any(|r| r.projected && r.place_label.as_deref().is_some_and(|l| l != from_name)), to_fn, &ev) {
        let (from_ty, to_ty) = ev.endpoints();
        titles.insert(id, format!("Copy of part of {} to {}", styled_name_html(&from_ty.name()), styled_name_html(&to_ty.name())));
    } else if let Some(origin) = call_part.filter(|_| !unique && !staged) {
        let (from_ty, to_ty) = ev.endpoints();
        let call = written.as_ref().map_or_else(|| format!("{}()", styled_name_html(&from_ty.name())),
            |w| styled_name_html(crate::facts::draw_model::operator_written(w).unwrap_or(w)));
        let to = to_place_phrase.as_ref().map_or_else(|| styled_name_html(&to_ty.name()), PlacePhrase::to_html);
        let what = if matches!(ev, GivenArrow::Copy { .. }) { "Copy" } else { "Move" };
        let pattern = protocol_of_endpoint(body, &to_ep) == Some(Protocol::Pattern);
        let title = match (&origin.part, origin.borrow) {
            (Some(part), Some(_)) if pattern => format!("{} is compared with the string literal in the pattern",
                upper_first(&with_code_spans(part).replace("{call}", &call))),
            (Some(part), Some(kind)) => format!("{to} receives a {} reference to {}",
                if kind == "mut" { "mutable" } else { "shared" }, with_code_spans(part).replace("{call}", &call)),
            (Some(part), None) if part.ends_with("points to") && what == "Copy" =>
                format!("{to} receives a copy of {}", with_code_spans(part).replace("{call}", &call)),
            (Some(part), None) => format!("{what} of {} to {to}", with_code_spans(part).replace("{call}", &call)),
            (None, Some(_)) if origin.projection.first() == Some(&crate::facts::draw_model::ResultProjection::Deref) =>
                format!("{to} receives a reference into what the value returned by {call} points to"),
            (None, Some(_)) => format!("{to} receives a reference to part of the value returned by {call}"),
            (None, None) => format!("{what} of part of the value returned by {call} to {to}"),
        };
        titles.insert(id, title);
    } else if !unique && !to_fn && !recs.is_empty() && recs.iter().all(|r| r.preparing)
        && !(staged && matches!(arrow, Arrow::Borrow { .. }))
        && !staged_binding.is_some_and(|sb| matches!(sb.init,
            crate::facts::draw_model::LetInit::Loop | crate::facts::draw_model::LetInit::Block))
        && recs.iter().all(|r| match &r.arrow {
            Arrow::Move { to, .. } | Arrow::Copy { to, .. } | Arrow::Borrow { holder: to, .. } =>
                to.place().is_some_and(|p| !p.projection.is_empty() || r.preparing && !r.staged_branch_result && r.staged_binding.is_none()),
            _ => false,
        }) && via.is_none() {
        let (from_ty, to_ty) = ev.endpoints();
        let src = named_phrase.as_ref().map_or_else(|| styled_name_html(&from_ty.name()), PlacePhrase::to_html);
        let dst = to_place_phrase.as_ref().map_or_else(|| styled_name_html(&to_ty.name()), PlacePhrase::to_html);
        let when = if staged || staged_binding.is_some_and(|sb| sb.init == crate::facts::draw_model::LetInit::Branch) {
            ", which holds it after the branches join"
        } else { "" };
        let kind = match &ev {
            GivenArrow::StaticBorrow { .. } => "Immutable borrow",
            GivenArrow::MutableBorrow { .. } => "Mutable borrow",
            _ => &crate::svg_generator::hover_messages::arrow_title(&ev),
        };
        // A pending binding can itself contain a wrapper. Its typed
        // component still describes where the call result will go.
        let title = if let (true, Some(part)) = (from_fn, destination_part.as_ref()) {
            format!("{}{when}", component_move(part, true))
        } else {
            format!("{kind} from {src} to the value being prepared for {dst}{when}")
        };
        titles.insert(id, crate::svg_generator::hover_messages::arrow_qualifiers(&ev, title, &to_ty, false, true));
    } else if unique && staged {
        let (from_ty, to_ty) = ev.endpoints();
        let src = named_phrase.as_ref().map_or_else(|| styled_name_html(&from_ty.name()), PlacePhrase::to_html);
        let dst = to_place_phrase.as_ref().map_or_else(|| styled_name_html(&to_ty.name()), PlacePhrase::to_html);
        titles.insert(id, format!(
            "This branch's value uniquely captures {src}; {dst} holds it after the branches join"
        ));
    } else if unique {
        let (from_ty, to_ty) = ev.endpoints();
        // (The captured place's label: `*r` for a capture through a `&mut`
        // binding, the closure's mutable reborrow of what r points to.)
        let referent = rec.and_then(|r| r.place_label.as_deref()).filter(|l| l.starts_with('*'));
        titles.insert(id, crate::svg_generator::hover_messages::unique_closure_capture(from_ty, to_ty, referent));
    } else if let (Some(sb), GivenArrow::StaticBorrow { .. } | GivenArrow::MutableBorrow { .. } | GivenArrow::Move { .. } | GivenArrow::Copy { .. })
        = (staged_binding.filter(|_| !unique && !(matches!(arrow, Arrow::Borrow { .. }) && via.is_some())), &ev) {
        use crate::facts::draw_model::LetInit;
        let (from_ty, to_ty) = ev.endpoints();
        let src_name = named.unwrap_or_else(|| from_ty.name());
        let dst_name = to_place.clone().unwrap_or_else(|| to_ty.name());
        let src = named_phrase.as_ref().map_or_else(|| styled_name_html(&from_ty.name()), PlacePhrase::to_html);
        let value = match sb.init {
            LetInit::Branch => "this branch's value",
            LetInit::Block => "the block's value",
            LetInit::Loop => "the loop's value",
            LetInit::Expr => "the initializer's value",
        };
        let when = if sb.init == LetInit::Loop && sb.pattern.is_none() && recs.iter().all(|r|
            matches!(&r.arrow, Arrow::Move { to, .. } | Arrow::Copy { to, .. } if to.place().is_some_and(|p|
                matches!(p.projection.first(), Some(crate::facts::schema::EndProjection::Field(_)))))) {
            format!("{} receives that part when the loop ends", styled_name_html(&dst_name))
        } else {
            crate::svg_generator::hover_messages::staged_binding_when(&dst_name, staged_pattern(body, sb), sb.init)
        };
        let source_local = recs.first().and_then(|r| r.source_place.as_ref()).filter(|p| p.projection.is_empty()).map(|p| p.local);
        let (src, when) = match source_local.filter(|_| crate::expr_visitor_utils::display_text(&src_name) == crate::expr_visitor_utils::display_text(&dst_name)) {
            Some(local) => {
                let other = told_apart(body, &dst_name, None, &BTreeSet::from([local]));
                (told_apart(body, &src_name, Some(local), &BTreeSet::new()), when.replacen(&styled_name_html(&dst_name), &other, 1))
            }
            None => (src, when),
        };
        let mut chars = value.chars();
        let value_cap = chars.next().map(|c| c.to_ascii_uppercase().to_string() + chars.as_str()).unwrap_or_default();
        let cond = match (sb.init, body.exits.get(&row).map(Vec::as_slice)) {
            // (vfix14a2, NC5: which `break` stores it, and the test inside its
            // value that does, by the records' MIR locations.)
            (LetInit::Block, Some([exit @ Exit::BreakBlock])) | (LetInit::Loop, Some([exit @ Exit::BreakLoop])) =>
                body.break_value_condition(*exit, row, recs.iter().filter_map(|r| r.at)),
            _ => None,
        };
        let shared_only_to = to_ty.extract_rap().is_some_and(|rap| {
            (rap.is_ref() && !rap.is_mutref())
                || registered_places(vd, body.function.body, rap).iter()
                    .any(|p| vd.state_table.option_ref_copy(body.function, p, Some(row)) == Some(true))
        });
        let title = match &ev {
            GivenArrow::MutableBorrow { .. } if shared_only_to => format!("{value_cap} relies on a mutable borrow of {src}; {when}"),
            GivenArrow::MutableBorrow { .. } => format!("{value_cap} mutably borrows {src}; {when}"),
            GivenArrow::StaticBorrow { .. } => format!("{value_cap} immutably borrows {src}; {when}"),
            _ if let Some(transfer) = res.callable.as_ref().and_then(|_| callable_component(body, res, ev)) =>
                format!("The value returned by {src} {transfer}; {when}"),
            _ if res.callable.is_some() => {
                let noun = if rec.is_some_and(|r| r.value_type.is_some_and(|t| t.resource)) { "resource" } else { "value" };
                format!("The {noun} returned by {src} is {value}; {when}")
            }
            _ if from_fn => match &from_base {
                ResourceTy::Value(ResourceAccessPoint::Function(f)) if f.operator || f.written.as_deref().and_then(crate::facts::draw_model::operator_written).is_some() =>
                    format!("{} is {value}; {when}", crate::svg_generator::hover_messages::sentence_start(&crate::svg_generator::hover_messages::function_result_words(f))),
                _ => format!("The result of the call to {src} is {value}; {when}"),
            },
            GivenArrow::Copy { .. } => format!("{src} is copied into {value}; {when}"),
            _ => format!("{src} is moved into {value}; {when}"),
        };
        let title = match &cond {
            Some(cond) => format!("{cond}, {}", title[..1].to_ascii_lowercase() + &title[1..]),
            None => title,
        };
        let full = crate::svg_generator::hover_messages::arrow_full_title(&ev, &from_ty, &to_ty, false);
        let plain = format!("{} from {} to {}", crate::svg_generator::hover_messages::arrow_title(&ev),
            styled_name_html(&from_ty.name()), styled_name_html(&to_ty.name()));
        let title = if full != plain && res.callable.is_none() && !(from_fn && !matches!(arrow, Arrow::Borrow { .. })) {
            format!("{full}. {}", crate::svg_generator::hover_messages::staged_binding_gets(&to_place.clone().unwrap_or_else(|| to_ty.name()), staged_pattern(body, sb), sb.init))
        } else {
            prep.condition = cond.map(MoveCondition::Exit);
            title
        };
        titles.insert(id, title);
    } else if staged && matches!(&ev, GivenArrow::StaticBorrow { .. } | GivenArrow::MutableBorrow { .. } | GivenArrow::Move { .. } | GivenArrow::Copy { .. }) {
        let (from_ty, to_ty) = ev.endpoints();
        let src_html = named_phrase.as_ref().map_or_else(|| styled_name_html(&from_ty.name()), PlacePhrase::to_html);
        let dst_html = to_place_phrase.as_ref().map_or_else(|| styled_name_html(&to_ty.name()), PlacePhrase::to_html);
        let what = if to_ty.extract_rap().is_some_and(|r| r.is_ref()) { "reference" } else { "value" };
        let shared_only_to = to_ty.extract_rap().is_some_and(|rap| {
            (rap.is_ref() && !rap.is_mutref())
                || registered_places(vd, body.function.body, rap).iter()
                    .any(|p| vd.state_table.option_ref_copy(body.function, p, Some(row)) == Some(true))
        });
        let title = match &ev {
            GivenArrow::MutableBorrow { .. } if shared_only_to =>
                format!("This branch's {what} relies on a mutable borrow of {src_html}; {dst_html} holds it after the branches join"),
            GivenArrow::MutableBorrow { .. } =>
                format!("This branch's {what} mutably borrows {src_html}; {dst_html} holds it after the branches join"),
            GivenArrow::StaticBorrow { .. } =>
                format!("This branch's {what} immutably borrows {src_html}; {dst_html} holds it after the branches join"),
            GivenArrow::Move { .. } | GivenArrow::Copy { .. } if let Some(transfer) = res.callable.as_ref().and_then(|_| callable_component(body, res, ev)) =>
                format!("The value returned by {src_html} {transfer}. The assignment to {dst_html} takes place after the branches join."),
            GivenArrow::Move { .. } | GivenArrow::Copy { .. } if res.callable.is_some() || from_ty.extract_rap().is_some_and(|r| r.is_fn()) =>
                format!("The call to {src_html} supplies the branch result. The assignment to {dst_html} takes place after the branches join."),
            GivenArrow::Move { .. } =>
                format!("{src_html} is moved into the branch result. The assignment to {dst_html} takes place after the branches join."),
            GivenArrow::Copy { .. } =>
                format!("{src_html} is copied into the branch result. The assignment to {dst_html} takes place after the branches join."),
            _ => unreachable!(),
        };
        titles.insert(id, title);
    } else if rec.is_some_and(|r| r.coercion_input) && matches!(&ev, GivenArrow::MutableBorrow { .. })
        && ev.endpoints().1.extract_rap().is_some_and(|r| r.is_mutref()) && via.is_none() {
        let (src, dst) = (styled_name_html(&from_name), styled_name_html(to_name));
        titles.insert(id, format!("{dst} gets a mutable reborrow through {src}. This also borrows {src} mutably"));
    } else if matches!(&ev, GivenArrow::MutableBorrow { .. })
        && ev.endpoints().1.extract_rap().is_some_and(|r| r.is_ref() && !r.is_mutref())
        && via.is_none() {
        let src = named_phrase.as_ref().map_or_else(|| styled_name_html(&from_name), PlacePhrase::to_html);
        let dst = styled_name_html(to_name);
        titles.insert(id, format!("{dst} receives a shared reference that relies on a mutable borrow of {src}. You can read through {dst}, but can't assign to *{dst}"));
    } else if let Some(origin) = rec.and_then(|r| r.call_result.as_ref())
        .filter(|o| !o.projection.is_empty() || o.borrow.is_some()) {
        let (_, to_ty) = ev.endpoints();
        let to_name = if matches!(to_ty, ResourceTy::Caller) { "the caller".to_owned() } else { to_ty.name() };
        let alternatives: BTreeSet<_> = recs.iter().filter_map(|r| r.call_result.as_ref().map(|o|
            crate::svg_generator::hover_messages::projected_call_result(
                o, &body.model.written_calls.get(&o.at).cloned().unwrap_or_else(|| format!("{}()", r.from_call.as_deref().unwrap_or(&from_name))), &to_name,
                r.copy_value.unwrap_or(copied || matches!(arrow, Arrow::Copy { .. })),
            ))).collect();
        let title = if alternatives.len() > 1 {
            format!("Depending on the transfer, one of the following applies: {}", alternatives.into_iter().collect::<Vec<_>>().join("; or: "))
        } else {
            crate::svg_generator::hover_messages::projected_call_result(
                origin, &body.model.written_calls.get(&origin.at).cloned().unwrap_or_else(|| format!("{}()", result_call.as_deref().unwrap_or(&from_name))), &to_name, copied || matches!(arrow, Arrow::Copy { .. }),
            )
        };
        titles.insert(id, title);
    } else if matches!(arrow, Arrow::Return { .. }) && from_fn && rec.is_some_and(|r| !r.provenance_known) {
        let kind = match body.model.return_type.reference.or_else(|| rec.and_then(|r| r.value_type).and_then(|t| t.reference)) {
            Some(LoanKind::Mutable) => "mutable reference",
            Some(LoanKind::Shared) => "shared reference",
            _ => "reference",
        };
        titles.insert(id, format!("The caller receives a {kind} derived from {}; the data it points to is not copied. The reference remains subject to the call's lifetime constraints; its referent is not established here",
            written.as_ref().map_or_else(|| format!("{}()'s result", styled_name_html(&from_name)), |w| crate::facts::draw_model::result_words(w, &|n: &str| styled_name_html(n)))));
    } else if return_reborrow || matches!(arrow, Arrow::Return { .. }) && body.model.return_is_ref {
        let (from_ty, _) = ev.endpoints();
        let kind = if rec.is_some_and(|r| r.transfer_kind() == TransferKind::Borrow(LoanKind::Mutable)) { "a mutable reference" } else { "a reference" };
        let target = named_phrase.as_ref().map_or_else(|| styled_name_html(&from_ty.name()), PlacePhrase::to_html);
        let through = styled_name_html(&from_ty.name());
        let copied_return = recs.iter().find_map(|r| r.copied_reference.as_ref()).filter(|(y, _, x)| *x == rustc_middle::mir::RETURN_PLACE && *y == from_ty.name());
        let title = if !return_reborrow {
            format!("The reference from {through} is returned to the caller; the data it points to is not copied")
        } else if copied_return.is_some() && !body.model.return_is_ref {
            // (txfix19: the function returns no reference, so the copy is
            // a part of what it returns, `H { r }`: the caller receives
            // the H value, not the reference. intR49: txfix20 names that
            // part where it is known, else txfix19's wording.)
            // (txfix20: the copy is a part of the returned value, `Holder {
            // r: s, n: 0 }`'s field r, not the value: the part as the
            // returned reference transport of this arrow's reborrow names
            // it (the transport reads the reborrow's MIR holder, `_3 = &(*c)`
            // for `Two { a: c, b: d }`), else the row's only one.)
            let holders: BTreeSet<_> = recs.iter().filter_map(|r| r.loan)
                .filter_map(|loan| vd.state_table.loan(body.function, loan)?.direct_holder.as_ref().map(|p| p.local)).collect();
            let returned_refs = || body.model.transfers.iter()
                .filter(|t| t.row == row && t.returned && t.reference && t.destination != "the caller");
            let mut parts: BTreeSet<String> = returned_refs()
                .filter(|t| t.proof.source.as_ref().is_some_and(|p| holders.contains(&p.local)))
                .map(|t| t.destination_phrase.to_html()).collect();
            if parts.is_empty() { parts = returned_refs().map(|t| t.destination_phrase.to_html()).collect(); }
            match (parts.len(), parts.first()) {
                (1, Some(part)) => format!("A copy of {through} is returned to {part}; it refers to the same data as {through}; the data it points to is not copied"),
                _ => format!("A copy of {through} becomes part of the value returned to the caller; it refers to the same data as {through}; the data it points to is not copied"),
            }
        } else if copied_return.is_some() {
            format!("A copy of {through} is returned to the caller; it refers to the same data as {through}; the data it points to is not copied")
        } else { match &via {
            Some(v) => {
                // (bkfix 7, D52: a protocol call by the construct
                // written, "the indexing `s[0..i]`", never its
                // operator, "`[]`".)
                let written: BTreeSet<String> = body.model.arrow_records.iter()
                    .filter(|r| matches!(&r.arrow, Arrow::Borrow { holder, row: r_row, .. }
                        if (endpoint_callee(&body.model, holder) == Some(v.as_str())
                            || (v == "[]" && protocol_of_endpoint(body, holder) == Some(Protocol::Index)))
                            && *r_row == row))
                    .filter_map(|r| match &r.arrow {
                        Arrow::Borrow { holder, .. } => r.at.as_ref().and_then(|at| body.operator_borrows_at.get(&(at.clone(), holder.clone()))),
                        _ => None,
                    })
                    .map(|(method, expression)| crate::svg_generator::hover_messages::operator_borrower_phrase(method, expression.as_deref()).to_html()).collect();
                let from = match (written.len(), written.first()) {
                    (1, Some(html)) => html.clone(),
                    _ => styled_name_html(v),
                };
                format!("{kind} into {target} (from {from}), reborrowed through {through}, is returned to the caller; the data it points to is not copied")
            }
            None => format!("{kind} to {target}, reborrowed through {through}, is returned to the caller; the data it points to is not copied"),
        }
        };
        let title = if !body.model.return_is_ref && return_reborrow && copied_return.is_none() {
            let direct = recs.iter().filter_map(|r| r.loan)
                .any(|loan| body.returned_operand_loans.contains(&loan));
            if direct || via.is_some() { format!("If this operand reaches the returned value, {}", lower_first(&title)) }
            else { format!("{}. The reference is derived through {through}.",
                crate::svg_generator::hover_messages::aggregate_reference_return(None,
                    rec.is_some_and(|r| r.transfer_kind() == TransferKind::Borrow(LoanKind::Mutable)))) }
        } else { title };
        let title = if body.model.return_is_ref {
            format!("{title}. The caller receives a reference, so the borrow continues.")
        } else { title };
        titles.insert(id, title);
    } else if let (Arrow::Borrow { .. }, Some(v)) = (arrow, &via) {
        let (from_ty, to_ty) = ev.endpoints();
        let what = match &ev {
            GivenArrow::MutableBorrow { .. } | GivenArrow::PassByMutableReference { .. } => "Mutable borrow",
            _ => "Immutable borrow",
        };
        let source = named_phrase.as_ref().map_or_else(|| styled_name_html(&from_ty.name()), PlacePhrase::to_html);
        let to_name = to_place.clone().unwrap_or_else(|| to_ty.name());
        let tied = rec.map(|r| r.tied_lenders.as_slice()).filter(|t| t.len() > 1).zip(tied_targets.as_ref());
        // (rtfix1 F10: a mutable borrow whose result the holder
        // keeps as a Copy value, `&str` from `fn f(&mut self) ->
        // &str`, a `Result<&str, _>`: it holds no mutable
        // reference, and the borrow is of the whole place the
        // call took, `cache`, not only the part its result
        // points into.)
        let to_rap = to_ty.extract_rap();
        let shared_ref_holder = to_rap.is_some_and(|r| matches!(r, ResourceAccessPoint::StaticRef(_)));
        let mut_kept_shared = what == "Mutable borrow" && (shared_ref_holder || to_rap.is_some_and(|r| r.is_copy_owner()));
        let lender = styled_name_html(&from_ty.name());
        let borrowed = if matches!(&ev, GivenArrow::MutableBorrow { is_reborrow: true, .. } | GivenArrow::PassByMutableReference { is_reborrow: true, .. }) {
            &source
        } else {
            &lender
        };
        let store = rec.and_then(|r| body.flow.references.written_slot(r.at?))
            .filter(|r| matches!(arrow, Arrow::Borrow {holder:Endpoint::Place(p),..} if p.local==r.other_pointer))
            .and_then(|r| {
                if r.slot_stable {
                    Some(styled_name_html(body.model.place_wording(&PlaceId::local(r.slot))?))
                } else {
                    Some(styled_name_html(&format!("*{}", body.model.place_wording(&PlaceId::local(r.slot_pointer))?)))
                }
            });
        let title = if let Some(slot) = store {
            let mode = if what == "Mutable borrow" { "mutable" } else { "shared" };
            format!("{} ties the lifetime of {source}'s borrow to {}. It stores the {mode} reference in {slot}",
                styled_name_html(v), styled_name_html(&to_name))
        } else if let Some((tied, can)) = tied {
            let holder = styled_name_html(&to_name);
            let lenders: Vec<Option<String>> = tied.iter().map(|l| Some(styled_name_html(l))).collect();
            let all = if tied.len() == 2 { "both" } else { "all of them" };
            let head = if mut_kept_shared { format!("Mutable borrow of {borrowed} (via {})", styled_name_html(v)) } else { format!("{what} from {source} to {holder}") };
            format!("{head}: {holder} can refer to {can}. {}'s signature ties the reference it returns to {}, so {all} stay borrowed while {holder} is in use",
                styled_name_html(v), crate::svg_generator::hover_messages::place_list(&lenders, "and"))
        } else if mut_kept_shared && rec.is_some_and(|r| r.provenance_known && r.stored_shared.is_none() && r.stored_keeps.is_none()) {
            let holder = styled_name_html(&to_name);
            if shared_ref_holder {
                format!("Mutable borrow of {borrowed} (via {}): {holder} gets a shared reference into {source}, and {borrowed} stays mutably borrowed while {holder} is in use", styled_name_html(v))
            } else {
                format!("Mutable borrow of {borrowed} (via {}): {borrowed} stays mutably borrowed while {holder} is in use", styled_name_html(v))
            }
        } else if let Some(binding) = rec.and_then(|r| r.stored_shared) {
            let place = rec.and_then(|r| r.loan).and_then(|l| vd.state_table.loan(body.function, l))
                .map(stored_lender_words).unwrap_or_else(|| if binding { format!("the binding {source}") } else { source.clone() });
            let kept = if matches!(arrow, Arrow::Borrow { kind: "mut", .. }) { "mutable" } else { "shared" };
            let keeper = crate::svg_generator::hover_messages::stored_shared_reference(Some(v), &styled_name_html(&to_name), kept, &place);
            format!("{what} from {source} to {}: {keeper}", styled_name_html(&to_name))
        } else if let Some((storer, kept)) = rec.and_then(|r| r.stored_keeps.as_ref()) {
            let places: Vec<Option<String>> = kept.iter().map(|l| vd.state_table.loan(body.function, *l).map(stored_lender_words)).collect();
            let keeper = crate::svg_generator::hover_messages::stored_shared_reference(Some(storer), &styled_name_html(&to_name), "mutable",
                &crate::svg_generator::hover_messages::place_list(&places, "and"));
            format!("{what} from {source} to {}: {keeper}", styled_name_html(&to_name))
        } else if let Some(stored) = rec.and_then(|r| projected_store_title(body, &vd.state_table, r, &r.to_places, &to_name)) {
            format!("{what} from {source} to {} (via {v}): {stored}", styled_name_html(&to_name))
        } else if matches!(arrow, Arrow::Borrow { kind: "mut", .. }) && rec.is_some_and(|r|
            matches!(r.to_places.as_slice(), [p] if p.projection.is_empty() && body.model.shared_vectors.contains(&p.local))
            && r.stored_by.is_some() && r.loan.and_then(|k| vd.state_table.loan(body.function, k)).and_then(|l| l.issue)
                .zip(r.at).is_some_and(|(issue, call)| body.flow.reborrow_argument(call, issue, true).is_some())) {
            format!("{} takes a mutable reference to {source}. The borrow stays live through {}, whose entries are shared references",
                styled_name_html(v), styled_name_html(&to_name))
        } else if rec.is_some_and(|r| !r.provenance_known) {
            let kind = if matches!(arrow, Arrow::Borrow { kind: "mut", .. }) { "mutable" } else { "shared" };
            let source = if named.is_none() && from_ty.extract_rap().is_some_and(|r| r.is_ref()) {
                format!("the binding {source}")
            } else { source };
            if rec.is_some_and(|r| r.unwrap_reference) {
                format!("On success, {} extracts the reference in Some. The {kind} borrow of {source} stays live while {} is in use",
                    styled_name_html(v),styled_name_html(&to_name))
            } else if rec.is_some_and(|r| r.takes_option) {
                format!("The {kind} borrow of {source} stays live while {} is in use. The input to {} can already carry this borrow",
                    styled_name_html(&to_name), styled_name_html(v))
            } else {
                format!("The {kind} borrow of {} stays live while {} is in use because of {}'s lifetime constraint. The lifetime alone doesn't identify the referent",
                    source, styled_name_html(&to_name), styled_name_html(v))
            }
        } else {
            format!("{what} from {source} to {} (via {})", styled_name_html(&to_name), styled_name_html(v))
        };
        titles.insert(id, title);
    } else if let (true, Some(part)) = (from_fn, destination_part.as_ref()) {
        titles.insert(id, component_move(part, false));
    } else if let (true, Some(call)) = (matches!(&ev, GivenArrow::Move { .. } | GivenArrow::Copy { .. }),
        receiver_call(body, rec, &from_name)) {
        let what = if matches!(&ev, GivenArrow::Copy { .. }) { "Copy" } else { "Move" };
        titles.insert(id, format!("{what} from {} to {}", styled_name_html(&from_name), styled_name_html(&call)));
    } else if let Some(place) = named_phrase {
        let what = match &ev {
            GivenArrow::Copy { .. } => "Copy",
            GivenArrow::Move { .. } => "Move",
            GivenArrow::MutableBorrow { .. } | GivenArrow::PassByMutableReference { .. } => "Mutable borrow",
            _ => "Immutable borrow",
        };
        let (from_ty, to_ty) = ev.endpoints();
        let to_html = if matches!(to_ty, ResourceTy::Caller) { "the caller".to_owned() }
            else { to_place_phrase.as_ref().map_or_else(|| styled_name_html(&to_ty.name()), PlacePhrase::to_html) };
        let from_iterator = rec.and_then(|r| r.source_place.as_ref()).is_some_and(|p| p.projection.is_empty()
            && body.model.temporaries.values().any(|t| t.iterator && t.local == p.local.index()));
        titles.insert(id, if from_iterator && matches!(&ev, GivenArrow::Copy { .. } | GivenArrow::Move { .. }) {
            format!("{what} of {} from {}, {}, to {to_html}", place.to_html(), styled_name_html(&from_ty.name()),
                crate::svg_generator::hover_messages::LOOP_ITERATOR_HOLDER)
        } else { format!("{what} from {} to {to_html}", place.to_html()) });
    }
}

/// Stage 3f: applies post-title annotations (deref-store targets, return-arm tracking,
/// contract recording, path qualifiers, call-to-call folding, and logo/instance registration)
/// and pushes the finished `GivenArrow` onto `st.out`.
#[allow(clippy::too_many_arguments)]
fn finalize_arrow_event_and_notes<'b>(
    bctx: &mut BodyArrowCtx<'b>,
    st: &mut ArrowEmitState<'_>,
    arrow: &Arrow,
    indices: &[usize],
    exec: Option<(usize, usize)>,
    res: &ResolvedArrow<'b>,
    prep: PreparedArrow,
    ev: crate::svg_generator::data::GivenArrow,
) {
    let body = bctx.body;
    let vd = st.vd;
    let body_cols = st.body_cols;
    let recs = &res.recs;
    let rec = res.rec;
    let row = res.row;
    let r = res.r;
    let id = prep.id;
    let moved = prep.moved;
    let from_fn = res.from_fn;
    let staged = res.staged;
    let copied = res.copied;
    let to_place = &res.to_place;
    let src_place = &res.src_place;
    let to_fn = res.to_fn;
    let call_to_call = res.call_to_call;
    let staged_binding = res.staged_binding;
    let from_ep = &res.from_ep;
    let to_ep = &res.to_ep;
    let from_name = res.from_name.clone();
    let to_name = &res.to_name;
    let try_call = &res.try_call;
    let via = &res.via;
    let callable = &res.callable;
    let loop_iterator = &res.loop_iterator;
    let into_construct = &res.into_construct;
    let contract_from = &res.contract_from;
    let out = &mut st.out;
    let ends = &mut st.ends;
    let titles = &mut st.titles;
    let instances = &mut st.instances;
    let loans = &mut st.loans;
    let named_ends = &mut st.named_ends;
    let paths = &mut st.paths;
    let end_ys = &mut st.end_ys;
    let identities = &mut st.identities;
    let call_titles = &mut st.call_titles;
    let logos = &mut st.logos;
    let returns = &mut st.returns;
    let caller_arrows = &mut st.caller_arrows;
    let contract = &mut *st.contract;
    // K2 (lfG1, D23): a reference stored through another one, `*r =
    // &t` with `r = &mut x`: the borrower is the place that keeps
    // it (x, by the model's reference contents of r), never `*r`.
    if let (Arrow::Borrow { lender, kind, row: at_row, .. }, false) = (arrow, from_fn) {
        // (The borrowed place as the arrow's record writes it,
        // `**d`, else its lender.)
        let src = rec.and_then(|r| r.place_label.clone()).filter(|l| !l.starts_with('(') && !l.contains(" as ")).unwrap_or_else(|| body.model.endpoint_wording(lender).to_owned());
        if let Some((base, targets)) = deref_store_targets(body, &recs.iter().filter_map(|r| r.destination_place.clone()).collect::<Vec<_>>(), *at_row) {
            let owned: Vec<crate::facts::draw_model::ReferenceTarget> = targets.into_iter().cloned().collect();
            let keepers: Vec<String> = titles::reference_target_labels(&owned).into_iter().collect();
            let k = if LoanKind::from_fact(kind).exclusive() { "Mutable" } else { "Immutable" };
            titles.insert(id, format!("{k} borrow from {} to {} (stored through {})", styled_name_html(&src), keepers.join(" or "), styled_name_html(&base)));
        }
    }
    // (K2, lfL: a reference stored into an element, `v[0] = &u`:
    // the arrow ends on v's column, but the reference is stored in
    // the element as written; the label says so, never that v is
    // the borrower as a whole.)
    if let (Arrow::Borrow { holder, lender, kind, row: at_row }, false) = (arrow, from_fn || to_fn) {
        if let Some(written) = body.index_stores.get(&(*at_row, body.model.endpoint_wording(holder).to_owned())) {
            let src = rec.and_then(|r| r.place_label.clone()).filter(|l| !l.starts_with('(') && !l.contains(" as ")).unwrap_or_else(|| body.model.endpoint_wording(lender).to_owned());
            let k = if LoanKind::from_fact(kind).exclusive() { "Mutable" } else { "Immutable" };
            titles.insert(id, format!("{k} borrow of {}, stored in {}", styled_name_html(&src), styled_name_html(written)));
        }
    }
    // (D36: `x = y;` of a shared reference reads as the copy it
    // is, where MIR reborrows `*y` at a coercion site.)
    // (An arm's value is staged: it is copied into the branch
    // result, as D1 says of a copy there.)
    if let (Arrow::Borrow { kind: "shared", holder, .. }, Some((y, y_local, x_local))) = (arrow, rec.and_then(|r| r.copied_reference.as_ref())) {
        let holder_word = body.model.endpoint_wording(holder);
        titles.insert(id, if staged {
            format!("{} is copied into the branch result. The assignment to {} takes place after the branches join.", styled_name_html(y), styled_name_html(holder_word))
        } else { copied_reference_text(body, y, *y_local, holder_word, *x_local, row) });
    }
    if let (Some(construct), Arrow::Move { .. } | Arrow::Copy { .. }, false) = (&into_construct, arrow, titles.contains_key(&id)) {
        let what = if matches!(arrow, Arrow::Copy { .. }) || copied { "Copy" } else { "Move" };
        titles.insert(id, format!("{what} from {} into {}", styled_name_html(&from_name), with_code_spans(construct)));
    }
    // (S2: a borrow tied through a signature keeps its title and
    // says when the binding gets the value.)
    if let (Some(sb), Arrow::Borrow { .. }, Some(_)) = (staged_binding, arrow, &via) {
        let (_, to_ty) = ev.endpoints();
        let dst = to_place.clone().unwrap_or_else(|| to_ty.name());
        if let Some(title) = titles.get_mut(&id) {
            title.push_str(&format!(". {}", crate::svg_generator::hover_messages::staged_binding_gets(&dst, staged_pattern(body, sb), sb.init)));
        }
    }
    if matches!(arrow, Arrow::Return { .. }) {
        let legs: BTreeSet<&Leg> = body.model.return_paths.iter().filter(|path| path.own
            && recs.iter().any(|r| r.at.as_ref() == Some(&path.at))).map(|path| &path.leg).collect();
        if let (1, Some(leg)) = (legs.len(), legs.first()) {
            bctx.return_arms.push((id, row, (*leg).clone()));
        }
        let (from, _) = ev.endpoints();
        let mut clauses = Vec::new();
        for transfer in body.model.transfers.iter().filter(|t| t.returned && t.column == from.name()) {
            if !recs.iter().any(|r| r.at.as_ref() == Some(&transfer.at)) { continue; }
            let Some(boundary) = transfer.proof.source.as_ref().and_then(|p| body.model.column_id(p)).and_then(|p| body.model.place_at(p)).and_then(|p|
                p.boundaries.iter().find(|b| b.at == Some(transfer.at))) else { continue; };
            // Transport legs put enclosing decisions first. A column's
            // boundary can instead be sampled from the innermost arm out.
            let leg = if transfer.leg.is_empty() { &boundary.leg } else { &transfer.leg };
            let text = transfer_title(body, transfer, leg, None);
            if !clauses.contains(&text) { clauses.push(text); }
        }
        if !clauses.is_empty() {
            let more = if body.model.return_is_ref { ". The caller receives a reference, so the borrow continues." } else { "" };
            titles.insert(id, format!("{}{more}", clauses.join("; ")));
        } else if let Some(title) = titles.get(&id).cloned() {
            let legs: BTreeSet<_> = body.model.return_paths.iter().filter(|path| path.own
                && recs.iter().any(|r| r.at.as_ref() == Some(&path.at)))
                .map(|path| &path.leg).collect();
            if legs.iter().any(|leg| !leg.is_empty()) {
                titles.insert(id, legs.into_iter().map(|leg| on_path(body, leg, title.clone())).collect::<Vec<_>>().join("; "));
            }
        }
    }
    if !call_to_call {
        let (f, t) = ev.endpoints();
        // (S5d: the arrow's contract handle, `data-rv-mark`.)
        let handle = contract::MarkHandle::Arrow { body: body.function.body.index.as_u32(),
            arrow: match body.model.arrows.iter().position(|a| std::ptr::eq(a, arrow)) {
                Some(i) => contract::ArrowRef::Model(i),
                None if matches!(arrow, Arrow::Copy { .. }) => contract::ArrowRef::Copy,
                None => contract::ArrowRef::Move,
            },
            rec: rec.and_then(|r| body.model.arrow_records.iter().position(|o| std::ptr::eq(o, r))),
            from: contract_from.clone().unwrap_or_else(|| f.name().to_string()), to: t.name().to_string(), copied };
        if let Some(identity) = identities.get_mut(&id) { identity.also("mark", handle.token()); }
        if contract.enabled() {
            bctx.drawn.insert(arrow.clone());
            if matches!(arrow, Arrow::Release { .. }) || matches!(arrow, Arrow::Copy { .. } | Arrow::Move { .. }) { bctx.drawn.extend(recs.iter().map(|r| r.arrow.clone())); }
        }
    }
    // G3: a transfer on one outcome of a boolean test (an
    // or-pattern's alternative) says which.
    if matches!(arrow, Arrow::Move { .. } | Arrow::Copy { .. }) && !paths.contains_key(&id) {
        let conditions: BTreeSet<_> = recs.iter().map(|r| r.condition.clone()).collect();
        if let (1, Some(Some((place, value)))) = (conditions.len(), conditions.first()) {
            paths.insert(id, format!("When {} is {value}", styled_name_html(place)));
        }
    }
    // D42: a call's result held by a temporary says so, as the
    // temporary's own dot does, and how it gets there (ARROW.R1).
    if let Some((_, call)) = bctx.synth.iter().find(|(a, _)| a == arrow) {
        let how = if copied || matches!(arrow, Arrow::Copy { .. }) { "copied" } else { "moved" };
        titles.insert(id, format!("The value {} returns is {how} into {}, which holds it", styled_name_html(call), styled_name_html(&to_name)));
    }
    if let Some(iter_temp) = loop_iterator {
        let how = if copied || matches!(arrow, Arrow::Copy { .. }) { "Copy" } else { "Move" };
        let local_into_iter = iter_temp.place()
            .and_then(|p| body.model.temporaries.get(&p.local.index()))
            .and_then(|t| t.for_loop_call)
            .is_some_and(|call| body.flow.local_iter.contains(&call))
            || recs.iter().any(|r| {
                let to_call = match &r.arrow {
                    Arrow::Move { to, .. } | Arrow::Copy { to, .. } => to.call_at(),
                    _ => None,
                };
                to_call.or(r.at).is_some_and(|at| body.flow.local_iter.contains(&at))
            });
        if local_into_iter {
            let verb = if how == "Copy" { "copies" } else { "consumes" };
            titles.insert(id, format!("{} {verb} {} and returns the loop iterator", styled_name_html("into_iter"), styled_name_html(&from_name)));
        } else {
            titles.insert(id, format!("{how} from {} into {}, {}", styled_name_html(&from_name), styled_name_html(&to_name), crate::svg_generator::hover_messages::LOOP_ITERATOR_HOLDER));
        }
    }
    if let Some((_, parent)) = bctx.part_arrows.iter().find(|(a, _)| a == arrow) {
        let how = if matches!(arrow, Arrow::Copy { .. }) { "Copy" } else { "Move" };
        let parent_word = body.model.place_wording(parent).unwrap_or("the value");
        titles.insert(id, format!("{how} from {} to {}, as part of {}", styled_name_html(&from_name), styled_name_html(&to_name), styled_name_html(parent_word)));
    }
    // The staged title already identifies the producer and says
    // when the binding gets the result. A closure call is no exception.
    if let Some(f) = callable.as_ref().filter(|_| staged_binding.is_none() && !staged) {
        let receiver = if to_ep.is_caller() { "The caller".to_owned() } else { styled_name_html(&to_name) };
        let owned = !to_ep.is_caller() && matches!(arrow, Arrow::Move { .. }) && !copied
            && recs.iter().all(|r| r.wrapped_in.is_none() && r.destination_part.is_none() && r.destination_label.is_none()
                && !r.staged_branch_result && r.source_place.as_ref().is_none_or(|p| !body.try_payloads.contains_key(&p.local)))
            && rec.is_some_and(|r| r.call_result.as_ref().is_none_or(|o| o.projection.is_empty()) && r.value_type.is_some_and(|t| t.resource && !t.copy));
        let wrapped = to_ep.is_caller().then(|| recs.iter().find_map(|r| r.producer_at().or(r.at.as_ref())
            .and_then(|at| body.returned_paths.get(at)).filter(|(p, _)| !p.is_empty()))).flatten();
        let noun = if wrapped.is_some_and(|(_, resource)| *resource) { "resource" } else { "value" };
        let wrapped = wrapped.map(|(p, _)| p);
        let value = format!("the {noun} returned by {}", styled_name_html(f));
        titles.insert(id, if let Some(transfer) = callable_component(body, res, &ev) {
            format!("{} {transfer}", upper_first(&value))
        } else if owned { format!("{receiver} acquires ownership of the resource {} returns", styled_name_html(&format!("{f}()"))) }
            else if let Some(path) = wrapped { format!("{receiver} receives {}", crate::svg_generator::hover_messages::returned_value_containing(path, value)) }
            else { format!("{receiver} receives {value}") });
    }
    // (An inline closure immediately invoked, `(move || drop(s))()`:
    // `s` is captured by the closure itself, never "passed to" it.)
    if matches!(arrow, Arrow::Move { .. } | Arrow::Copy { .. })
        && to_fn && recs.iter().any(|r| r.transfer == "capture")
        && matches!(to_ep, Endpoint::Call(_) | Endpoint::CallSite(_))
        && protocol_of_endpoint(body, &to_ep) == Some(Protocol::Call)
        && to_ep.call_at().and_then(|at| body.model.calls.get(&at)).is_some_and(|c| c.callable_place.is_none())
    {
        let what = if matches!(arrow, Arrow::Move { .. }) { "Move" } else { "Copy" };
        titles.insert(id, format!("{what} from {} into the closure {}", styled_name_html(&from_name), styled_name_html(&to_name)));
    }
    // (A closure moved into its own call, `f()` or `(h.f)()` of an `FnOnce`.)
    // (Not a call's result into a column of the same name, `let
    // len = v.len()` or `let eq = r == &b`: the source is the call,
    // by the record, not the column.)
    let bypass = to_ep
        .call_at()
        .is_some_and(|call| body.teaching.bypassable.contains(&call));
    let replaced = to_ep.call_at().zip(from_ep.place()).is_some_and(|(call, src)| {
        src.projection.is_empty()
            && recs
                .iter()
                .filter_map(|r| r.at)
                .any(|at| body.flow.replaced(&body.model, at, call, src.local))
    });
    let call_targets_from = protocol_of_endpoint(body, &to_ep) == Some(Protocol::Call)
        && to_ep.call_at().and_then(|at| body.model.calls.get(&at))
            .and_then(|c| c.callable_place.as_ref())
            .is_some_and(|cp| from_ep.place() == Some(cp));
    if matches!(arrow, Arrow::Move { .. }) && !rec.is_some_and(|r| r.from_call.is_some())
        && (call_targets_from
            || bctx.bound_endpoint(vd, body_cols, &from_ep).is_some_and(|(r, _)| r.is_closure())
                && protocol_of_endpoint(body, &to_ep) == Some(Protocol::Call)
                && recs.iter().any(|r| r.callable_local.is_none_or(|l| bctx.column_local_ep(vd, body_cols, &from_ep) == Some(l)))
            || bctx.bound_endpoint(vd, body_cols, &from_ep).is_some()
                && src_place.as_deref().is_some_and(|n| endpoint_callee(&body.model, &to_ep) == Some(n)))
    {
        let n = styled_name_html(&from_name);
        let title = if bypass {
            format!("{n} moves before the arguments are evaluated. An early exit skips the call. Otherwise the call consumes the closure. You can't use the moved closure again")
        } else if replaced {
            format!("{n} is moved into a temporary for the call. Assigning a new closure to {n} in the argument makes {n} usable again. The call consumes the original closure")
        } else {
            format!("{n} is called here. The call takes {n} by value: {n} is moved into the call and can't be used after it")
        };
        titles.insert(id,title);
    }
    // (A `?`'s success value: as its destination's transport says it.)
    if try_call.is_some() {
        if let Some(t) = body.model.transfers.iter().find(|t| t.column == *to_name && t.row == row && recs.iter().any(|r| r.at.as_ref() == Some(&t.at))) {
            titles.insert(id, transfer_title(body, t, &t.leg, None));
        }
    }
    // (lfM, R7/D22: a closure call's result taken apart by `?`,
    // `return c()?` or `let text = (|| Some(…))()?`: only the
    // payload goes on, never "the result of c()" whole.)
    if let Some((variant, written, callee_is_closure)) = recs.iter().find_map(|r| r.source_place.as_ref().filter(|p| p.projection.is_empty())
            .and_then(|p| body.try_payloads.get(&p.local))).and_then(|(_, payload, call, _, is_closure)| {
            let variant = match *payload { "Ok value" => "Ok", "Some value" => "Some", _ => return None };
            Some((variant, call.clone()?, *is_closure))
        }) {
        let inline = written.starts_with('(') && written.contains('|');
        let call = match &callable {
            Some(c) if !inline => Some(styled_name_html(&format!("{c}()"))),
            _ if inline => Some("the inline closure".to_owned()),
            _ if callee_is_closure => Some(styled_name_html(&format!("{written}()"))),
            _ => None,
        };
        if let Some(call) = call {
            let caller = to_ep.is_caller();
            let receiver = if caller { "the caller".to_owned() } else { styled_name_html(&to_name) };
            let verb = if caller || copied || matches!(arrow, Arrow::Copy { .. }) { "receives" } else { "acquires ownership of" };
            let value = match recs.iter().find_map(|r| r.wrapped_in.clone()) {
                Some(w) => {
                    let a = if w.starts_with(['A', 'E', 'I', 'O', 'U']) { "an" } else { "a" };
                    format!("{a} {} value holding the value inside it", styled_name_html(&w))
                }
                // (Or a value built around it on the way to the caller,
                // `return Ok(c()?)`: "an Ok value returned to the caller".)
                None => match recs.iter().find_map(|r| r.destination_label.as_ref()?.to_plain().strip_suffix(" returned to the caller").map(str::to_owned)) {
                    Some(wrapper) if caller && (wrapper.starts_with("a ") || wrapper.starts_with("an ")) => format!("{wrapper} holding the value inside it"),
                    _ => "the value inside it".to_owned(),
                },
            };
            // (ARROW.R1: the transfer's kind, of the payload only.)
            let kind = if copied || matches!(arrow, Arrow::Copy { .. }) { "copies" } else { "moves" };
            titles.insert(id, format!("If {call} returns {variant}, {receiver} {verb} {value}. Otherwise the `?` exits early. This {kind} the payload, not the whole result."));
        }
    }
    // A call through a pointer has a call-site endpoint but no
    // callee DefId. Distinguish the result from the pointer value.
    if !titles.contains_key(&id) && matches!(arrow, Arrow::Move { .. } | Arrow::Copy { .. })
        && matches!(from_ep, Endpoint::CallSite(at) if body.model.calls.get(at).is_some_and(|c| c.callee.is_none() && !c.is_macro))
        && matches!(to_ep, Endpoint::Place(_)) {
        let how = if copied || matches!(arrow, Arrow::Copy { .. }) { "Copy" } else { "Move" };
        titles.insert(id, format!("{how} from the value returned by {} to {}", styled_name_html(&from_name), styled_name_html(&to_name)));
    }
    // (vfix5: a transfer, borrow or call in the right side of a
    // `&&`/`||`, `c && consume(s)`, runs only if the left side
    // allows it: "If `c` is true: Move from s to consume", as
    // its dots say, CR23. By each record's MIR location, where
    // no other path qualifier is given.)
    // (Not a title that names its path already, a returned
    // transfer's, `transfer_title`.)
    // For a derived field/part arrow (`plain.0 -> value.0.0.0`), inherit its
    // parent whole-transfer arrow's records so short-circuit and branch/try
    // qualifiers apply to the field arrow just as they do to the parent arrow.
    let parent_part_recs: Vec<&crate::facts::draw_model::ArrowRecord> = if recs.is_empty() {
        bctx.part_arrows.iter().find(|(a, _)| a == arrow).map(|(_, parent)| {
            body.model.arrow_records.iter().filter(|r| {
                matches!(&r.arrow, Arrow::Move { from, row: r_row, .. } | Arrow::Copy { from, row: r_row, .. }
                    if *r_row == row && from.place() == Some(parent))
            }).collect()
        }).unwrap_or_default()
    } else {
        Vec::new()
    };
    let qual_recs: &[&crate::facts::draw_model::ArrowRecord] = if recs.is_empty() && !parent_part_recs.is_empty() {
        &parent_part_recs
    } else {
        &recs
    };
    if !matches!(arrow, Arrow::Release { .. }) && !paths.contains_key(&id)
        && !titles.get(&id).is_some_and(|t| t.starts_with("If ") || t.starts_with("On ") || t.starts_with("When ")) {
        let words = bctx.part_words(qual_recs).or_else(|| qual_recs.is_empty().then(|| bctx.synth_parts.iter().find(|(a, _)| a == arrow).map(|(_, w)| w.clone())).flatten());
        if let Some(words) = words { paths.insert(id, with_code_spans(&format!("If {words}"))); }
    }
    // A result arrow can have no custom title. Carry its path separately
    // so the default title gets the same qualifier as the receipt. Every
    // contributing MIR occurrence must agree, including folded arrows.
    if !paths.contains_key(&id) && !call_to_call
        && !titles.get(&id).is_some_and(|t| t.starts_with("If ") || t.starts_with("On ") || t.starts_with("When "))
        && (matches!(arrow, Arrow::Return { .. } | Arrow::Borrow { .. } | Arrow::Move { .. } | Arrow::Copy { .. })
            || staged || qual_recs.iter().any(|r| r.staged_branch_result || r.call_result.is_some() || r.destination_part.is_some() || r.destination_label.is_some())) {
        let legs: Option<BTreeSet<Leg>> = (!qual_recs.is_empty()).then(|| qual_recs.iter().map(|r| {
            let at = r.at?;
            let staged_legs: BTreeSet<_> = body.model.transfers.iter()
                .filter(|t| t.staged && t.source_side && t.at == at && !t.leg.is_empty())
                .map(|t| &t.leg).collect();
            let path = match staged_legs.len() {
                0 => body.required_arms.get(&at.block)?,
                1 => staged_legs.first()?,
                _ => return None,
            };
            Some(Leg(path.0.iter().filter(|(br, arm)|
                body.arm_labels.contains_key(br) && !body.macro_branches.contains(br) && !body.loop_heads.contains_key(br)
                && !body.before_arm.get(&(br.clone(), *arm)).is_some_and(|blocks| blocks.contains(&at.block)))
                .cloned().collect()))
        }).collect()).flatten();
        if let Some(legs) = legs.filter(|ls| ls.len() == 1) {
            // An arrow across distinct arms needs a label on a shared
            // row. A staged result also has a destination after the join.
            let shared = |leg: &&Leg| staged || qual_recs.iter().any(|r| r.staged_branch_result)
                || leg.0.iter().any(|(br, arm)| body.model.arm_rows.iter().any(|((b, i), &(lo, hi))|
                    b == br && arm != i && lo <= row && row <= hi));
            if let Some(leg) = legs.first().filter(shared).filter(|l| !leg_path_labels(body, l).is_empty()) {
                paths.insert(id, path_lead(body, leg));
            }
        }
    }
    // An or-pattern can select a different field on each successful
    // alternative. Only name it for an unambiguous binding. The
    // comparison call itself also runs when the pattern fails.
    if !to_fn && !paths.contains_key(&id) && matches!(arrow, Arrow::Move { .. } | Arrow::Copy { .. } | Arrow::Borrow { .. }) {
        let labels: BTreeSet<_> = recs.iter().map(|r| r.at.and_then(|at| body.alternative_of(at))).collect();
        if let (1, Some(Some(label))) = (labels.len(), labels.first()) {
            paths.insert(id, crate::svg_generator::hover_messages::on_arm_path(label, styled_name_html));
        }
    }
    // (sp3 P1: into a pattern's binding that gets it only where its
    // pattern matches, the scrutinee made on the row on every edge of the
    // test, `if let (q, (Some(y), _)) = (d, (e, f))`: the arrow's path is
    // the binding's.)
    if !to_fn && !paths.contains_key(&id) && matches!(arrow, Arrow::Move { .. } | Arrow::Copy { .. } | Arrow::Borrow { .. }) {
        let receiver = match arrow { Arrow::Move { to, .. } | Arrow::Copy { to, .. } | Arrow::Borrow { holder: to, .. } => body.model.endpoint_column(to), _ => None };
        let froms: BTreeSet<Location> = recs.iter().filter_map(|r| r.at).collect();
        if let (Some(place), Some(&from), 1) = (receiver.and_then(|p| body.model.place_at(&p)), froms.first(), froms.len()) {
            if let Some(leg) = receipt_leg(body, place, row, from) {
                paths.insert(id, path_lead(body, &leg));
            }
        }
    }
    // Record qualified whole-transfer arrows and propagate their qualifier to
    // any derived field/part arrows (`plain.0 -> value.0.0.0`) on the same row.
    if let Arrow::Move { from: Endpoint::Place(p), .. } | Arrow::Copy { from: Endpoint::Place(p), .. } = arrow {
        if let Some(q) = paths.get(&id).cloned().or_else(|| {
            titles.get(&id).and_then(|t| {
                (t.starts_with("On ") || t.starts_with("If "))
                    .then(|| t.split_once(": ").map(|(q, _)| q.to_owned()))
                    .flatten()
            })
        }) {
            st.parent_arrow_paths.entry((body.function.body.index, p.clone(), row)).or_insert(q);
        } else if let Some((_, parent)) = bctx.part_arrows.iter().find(|(a, _)| a == arrow) {
            if let Some(q) = st.parent_arrow_paths.get(&(body.function.body.index, parent.clone(), row)) {
                paths.insert(id, q.clone());
            }
        }
    }
    if let (Arrow::Borrow { lender, holder, .. }, Some(r), Some(identity)) =
        (arrow, rec, identities.get_mut(&id))
    {
        if let (Some(src), Some(_), Some(k)) = (lender.place(), holder.place(), r.loan) {
            if let Some(at) = vd.state_table.loan(body.function, k).and_then(|i| i.issue) {
                let token = text_claims::Point::Issue(k).token(body, src.local, &from_name, at);
                identity.claims(&[crate::svg_generator::svg_frontend::statement::Seg { tokens: vec![token], ..Default::default() }]);
            }
        }
    }
    if let (Some(reg), Arrow::Release { holder: Some(h), loan, .. }, Some(identity)) =
        (&body.claims, arrow, identities.get_mut(&id))
    {
        if let Some(place) = h.place() {
            use crate::facts::claims::{fam1::P, ArrowId, MarkRef};
            use crate::svg_generator::svg_frontend::statement::Seg;
            let marks = indices.iter().map(|&i| MarkRef::Arrow(ArrowId(i as u32))).collect();
            let qualifier = paths.get(&id).cloned();
            let q = ClaimRequest {
                template: ClaimTemplate::Loan(*loan, P::End), local: place.local, marks, source_use: None, segment: None,
                leg: rec.and_then(|r| r.at).and_then(|at| body.required_arms.get(&at.block)).cloned().unwrap_or_default(),
                slot: styled_name_html(&from_name), qualifier: qualifier.clone(),
            };
            identity.claims(&[Seg { tokens: vec![reg.record(&body.model, q)],
                qualifier: qualifier.unwrap_or_default(), text: titles.get(&id).cloned().unwrap_or_default() }]);
        }
    }
    // The MIR operand and the value eventually installed in a binding
    // need not be identical. Preserve more specific, qualified titles.
    let mut relation = None;
    if !titles.contains_key(&id) && !paths.contains_key(&id) && matches!(arrow, Arrow::Move { .. } | Arrow::Copy { .. })
    {
        if let (Some(r), Some(dst)) = (rec, to_ep.place().filter(|p| p.projection.is_empty())) {
            let name = styled_name_html(to_name);
            let source = styled_name_html(&from_name);
            if let [at] = r.destination_stores.as_slice() {
                if let Some(call) = from_ep.call_at() {
                    if let Some(mutable) = body
                        .flow
                        .reborrow_of_call(*at, call)
                        .filter(|_| matches!(arrow, Arrow::Move { .. }) && !copied)
                    {
                        let kind = if mutable { "mutable" } else { "shared" };
                        titles.insert(
                            id,
                            format!("{name} receives a {kind} reborrow through the reference returned by {source}"),
                        );
                        relation = Some(Relation::Reborrow(mutable));
                    } else if try_call.is_some()
                        && r.source_place
                            .as_ref()
                            .is_some_and(|p| body.try_payloads.contains_key(&p.local))
                    {
                        let value = format!("the success value of `?` applied to the result of {source}");
                        let title = if copied || matches!(arrow, Arrow::Copy { .. }) {
                            format!("{name} receives a copy of {value}")
                        } else {
                            format!("Move {value} to {name}")
                        };
                        titles.insert(id, title);
                        relation = Some(Relation::Success);
                    }
                } else if let Some(src) = from_ep.place().filter(|p| p.projection.is_empty()) {
                    if dst.local != src.local && body.flow.swapped(*at, src) {
                        titles.insert(id, format!("Move from {source} to {name} on one branch"));
                    }
                }
            }
        }
    }
    // Direct move only. Keep the model record indices of every folded
    // alternative, including alternatives which don't move this local.
    if let (Some(reg), Arrow::Move { from, .. }, Some(identity)) = (&body.claims, arrow, identities.get_mut(&id)) {
        if !copied && !call_to_call && !from_fn {
            if let Some(source) = from.place().filter(|p| p.projection.is_empty()) {
                use crate::facts::claims::{ArrowId, MarkRef, TransferId};
                let indices: Vec<_> = recs
                    .iter()
                    .filter_map(|r| body.model.arrow_records.iter().position(|x| std::ptr::eq(*r, x)))
                    .collect();
                if let Some(&first) = indices.first() {
                    let condition = prep.condition.as_ref().filter(|c| {
                        let words = match c {
                            MoveCondition::BranchValue => BRANCH_VALUE,
                            MoveCondition::Exit(words) => words,
                        };
                        titles.get(&id).is_some_and(|title| title.starts_with(words))
                    });
                    let qualifier = match condition {
                        Some(MoveCondition::BranchValue) => Some(BRANCH_VALUE.to_owned()),
                        Some(MoveCondition::Exit(words)) => Some(words.clone()),
                        None => paths.get(&id).cloned(),
                    };
                    let marks = indices.iter().map(|&i| MarkRef::Arrow(ArrowId(i as u32))).collect();
                    // A common call block carries no branch restriction.
                    // Read the condition from the source operand's own block.
                    let source_record = match condition {
                        Some(MoveCondition::BranchValue) => recs.iter().copied()
                            .find(|r| r.source_place.as_ref() == Some(source)),
                        Some(MoveCondition::Exit(_)) => None,
                        None => rec,
                    };
                    let leg = source_record
                        .and_then(|r| r.at)
                        .and_then(|at| body.required_arms.get(&at.block))
                        .cloned()
                        .unwrap_or_default();
                    let q = ClaimRequest {
                        source_use: None,
                        segment: None,
                        template: ClaimTemplate::Moved(TransferId(first)),
                        local: source.local,
                        marks,
                        leg,
                        slot: styled_name_html(&from_name),
                        qualifier: qualifier.clone(),
                    };
                    // Attribute the actual producer variant. A prefix of
                    // a projected source (e.g. pair in pair.0) never
                    // qualifies. The call also makes a separate future
                    // assertion about this binding.
                    let slot = &q.slot;
                    let call = format!("{slot} is moved into the call");
                    let future = "can't be used after it";
                    let title = titles.get(&id).map(String::as_str).unwrap_or_default();
                    let by_value = title.contains(&format!("{call} and {future}"));
                    let fragment = if by_value {
                        call
                    } else if title.contains(&format!("{slot} is moved into ")) {
                        format!("{slot} is moved into")
                    } else {
                        format!("Move from {slot}")
                    };
                    use crate::svg_generator::svg_frontend::statement::Seg;
                    let mut call_segment = None;
                    let mut segments = vec![Seg {
                        tokens: vec![reg.record(&body.model, q.clone())],
                        qualifier: qualifier.clone().unwrap_or_default(),
                        text: fragment,
                    }];
                    if (bypass || replaced) && call_targets_from {
                        let call=to_ep.call_at().unwrap();
                        let pred=if replaced {FlowClaim::Replaced{call:flow_point(call)}}else{FlowClaim::Called{callee:flow_point(call)}};
                        let marks=recs.iter().filter_map(|r|r.at).filter(|&a| !replaced || a==call);
                        let token=reg.flow(&body.model,pred,source.local,marks,q.slot.clone(),&q.leg);
                        call_segment=Some(Seg{tokens:vec![token],qualifier:String::new(),text:String::new()});
                    } else if by_value {
                        if let Some(call_at) = to_ep.call_at() {
                            let token = reg.flow(&body.model, FlowClaim::Called {callee:flow_point(call_at)},
                                source.local, recs.iter().filter_map(|r|r.at), q.slot.clone(), &q.leg);
                            let called = Seg { tokens:vec![token], qualifier:qualifier.clone().unwrap_or_default(),
                                text:format!("{} is called here", q.slot) };
                            call_segment = Some(called);
                        }
                        let mut suffix = q;
                        suffix.template = ClaimTemplate::Unusable;
                        suffix.marks.retain(|mark| matches!(mark, MarkRef::Arrow(i)
                            if reg.is_call(&body.model.arrow_records[i.0 as usize])));
                        segments.push(Seg {tokens:vec![reg.record(&body.model,suffix)],
                            qualifier:qualifier.unwrap_or_default(), text:future.to_owned()});
                    }
                    segments.extend(call_segment);
                    identity.claims(&segments);
                }
            }
        }
    }
    // Decide the call argument from its actual MIR type. A borrow
    // made while preparing an aggregate is not a reference argument.
    if let (Some(r), Arrow::Borrow { lender, kind, .. }) = (rec, arrow) {
        use crate::facts::claims::fam2::{point, P};
        if let (Some(src), Some(call)) = (lender.place(), to_ep.call_at()) {
            let mut mutable = LoanKind::from_fact(kind).exclusive();
            let slot = styled_name_html(&from_name);
            let callee = styled_name_html(to_name);
            let direct = body.flow.single_input(call);
            // Preserve already specific templates (e.g. an argument
            // field or an implicit macro borrow), including permissions.
            let plain = !call_titles.contains_key(&id)
                && !paths.contains_key(&id)
                && src.projection.is_empty()
                && match ev.endpoints() {
                    (v, ResourceTy::Value(ResourceAccessPoint::Function(f))) => {
                        let kind = if mutable { "mutable" } else { "shared" };
                        let clauses = crate::svg_generator::hover_messages::arrow_call_title_clauses(&ev, f, v, false);
                        clauses.first().is_some_and(|c| {
                            c.text.trim_end_matches('.') == format!("{slot} is passed to {callee} by {kind} reference")
                                || c.text.trim_end_matches('.')
                                    == format!("The closure passed to {callee} captures {slot} by {kind} reference")
                        })
                    }
                    _ => false,
                };
            let issue = recs
                .iter()
                .filter_map(|r| r.at)
                .find(|&a| body.flow.borrow(a, src, mutable));
            let capture = matches!(to_ep, Endpoint::ClosureCall(_));
            let wrapped = plain && capture && body.flow.wrapped_closure(call);
            let prepared = plain
                && !capture
                && matches!(to_ep, Endpoint::Call(_))
                && issue.is_some()
                && (direct == Some(None)
                    || direct == Some(Some(mutable))
                        && issue.is_some_and(|a| !body.model.exec_order.dominates(a, call)));
            // A displayed projection can be wider than the MIR source.
            // Keep the precise part, path and storage suffix, but state
            // the permission of the argument that reaches the callee.
            let coerced = if mutable && !capture && !call_titles.contains_key(&id) {
                let issues: BTreeSet<_> = recs.iter().filter_map(|r| r.at).filter(|&at| at != call).collect();
                if let [at] = issues.into_iter().collect::<Vec<_>>().as_slice() {
                    body.flow.reborrow_argument(call, *at, false)
                } else { None }
            } else { None };
            if wrapped {
                let kind = if mutable { "mutable" } else { "shared" };
                call_titles.insert(id, format!("The closure captures {slot} by {kind} reference"));
            } else if prepared {
                let kind = if mutable { "mutable" } else { "shared" };
                let access = if mutable { "read or write" } else { "read" };
                let text = if direct == Some(None) {
                    format!("A {kind} reference derived from {slot} goes into the argument passed to {callee}. {callee} may {access} through it")
                } else {
                    format!("The arm borrowing {slot} would pass a {kind} reference to {callee}. In that case {callee} may {access} through it")
                };
                call_titles.insert(id, text);
            } else if coerced.is_some() && !plain {
                if let (v, ResourceTy::Value(ResourceAccessPoint::Function(f))) = ev.endpoints() {
                    mutable = false;
                    let clauses = crate::svg_generator::hover_messages::arrow_call_title_clauses(&ev, f, v, true);
                    call_titles.insert(id, clauses.into_iter().map(|c| c.text).collect::<Vec<_>>().join(" "));
                }
            } else if plain && !capture && mutable && (coerced.is_some() || direct == Some(Some(false)) && issue.is_some()) {
                mutable = false;
                call_titles.insert(
                    id,
                    format!("{slot} is passed to {callee} by shared reference. {callee} may read it"),
                );
            }
            if let Some(reg) = &body.claims {
                let pred=if capture {
                    r.at.and_then(|at|reg.closure_at(at)).map(|at|(P::Captured{by:point(at),mutable,call:(!wrapped).then(||point(call))},at))
                } else if prepared {
                    issue.map(|at|(P::Prepared{mutable,call:point(call)},at))
                } else {
                    let call=if mutable {call} else {reg.format_use(call,src).unwrap_or(call)};
                    let args: BTreeSet<_> = recs.iter().flat_map(|r| &r.operand_of)
                        .filter_map(|(o,i)| (o.at == call).then_some(*i)).collect();
                    let arg = coerced.or_else(|| (args.len() == 1).then(|| *args.first().unwrap())).or_else(|| reg.single_argument(call));
                    Some((P::PassedByRef { mutable, callee: point(call), arg }, call))
                };
                if let Some((p, at)) = pred {
                    let leg =
                        r.at.and_then(|a| body.required_arms.get(&a.block))
                            .cloned()
                            .unwrap_or_default();
                    st.call_claims
                        .insert(id, reg.flow(&body.model, p, src.local, [at], slot, &leg));
                }
            }
        }
    }
    if let (Some(reg), Some(r)) = (&body.claims, rec) {
        use crate::facts::claims::fam2::{point, P};
        use crate::svg_generator::svg_frontend::statement::Seg;
        let m = &body.model;
        let leg =
            r.at.and_then(|at| body.required_arms.get(&at.block))
                .cloned()
                .unwrap_or_default();
        if let (Arrow::Move { .. } | Arrow::Copy { .. }, Some(identity)) = (arrow, identities.get_mut(&id)) {
            let mut add = |p, l, ats: Vec<Location>, slot: String, text: String| {
                let token = reg.flow(m,p,l,ats,slot,&leg);
                identity.claims(&[Seg { tokens:vec![token],
                    qualifier:paths.get(&id).cloned().unwrap_or_default(),text }]);
            };
            if let (true, Some(call), Some(dst)) = (from_fn, from_ep.call_at(), to_ep.place()) {
                if dst.projection.is_empty() && !matches!(to_ep, Endpoint::Temporary(_)) {
                    let ats = r.result_store.into_iter().chain(r.destination_stores.iter().copied())
                        .filter(|a| reg.stores(dst.local).any(|b| b == *a)).collect::<Vec<_>>();
                    let ats = if ats.is_empty() { r.at.into_iter().collect() } else { ats };
                    let producer=Some(point(call));
                    let to=dst.local.index();
                    let pred=match relation {
                        Some(relation)=>P::Derived{producer,to,relation},
                        None=>P::Returned{producer,to},
                    };
                    add(pred, dst.local, ats,
                        styled_name_html(to_name), String::new());
                }
            } else if let (Some(src), Some(call)) = (from_ep.place(), to_ep.call_at()) {
                let from = r.source_place.clone().unwrap_or_else(||src.clone());
                let slot = styled_name_html(&from_name);
                if matches!(arrow, Arrow::Copy{..}) || copied {
                    add(P::Copied {from,to:None,callee:Some(point(call))},src.local,vec![call],slot,String::new());
                } else if r.projected {
                    add(P::Moved {from,to:None,part:true,callee:Some(point(call))},src.local,vec![call],slot,String::new());
                }
            } else if let (Some(src),Some(dst)) = (from_ep.place(),to_ep.place()) {
                if dst.projection.is_empty() && !matches!(to_ep, Endpoint::Temporary(_)) && r.transfer != "capture" {
                    let from = r.source_place.clone().unwrap_or_else(||src.clone());
                    let to = Some(dst.local.index());
                    let p = if matches!(arrow, Arrow::Copy{..}) || copied { P::Copied {from,to,callee:None} }
                        else { P::Moved {part:!from.projection.is_empty(),from,to,callee:None} };
                    let ats = recs.iter().flat_map(|r|r.at.into_iter().chain(r.destination_stores.iter().copied()))
                        .filter(|a|reg.stores(dst.local).any(|b|b==*a)).collect();
                    add(p,src.local,ats,styled_name_html(&from_name),String::new());
                }
            }
        }
    }
    let ats: BTreeSet<Location> = recs.iter().filter_map(|r| r.at.clone()).collect();
    bctx.moved_into_call.extend(moved.iter().cloned());
    if call_to_call {
        let consumers: BTreeSet<Location> = recs.iter().filter_map(|r| r.consumer.clone()).collect();
        let title = titles.remove(&id).unwrap_or_else(|| match ev.endpoints() {
            (ResourceTy::Value(ResourceAccessPoint::Function(f)), ResourceTy::Value(ResourceAccessPoint::Function(t))) =>
                rec.and_then(|r| r.producer_at()).and_then(|at| typed_handoff(body, at, &f, &t))
                    .unwrap_or_else(|| super::super::call_into_call_title(&f, &t)),
            (f, t) => crate::svg_generator::hover_messages::arrow_full_title(&ev, &f, &t, false),
        });
        let qual = bctx.part_words(&recs)
            .filter(|_| !title.starts_with("If ") && !title.starts_with("On "))
            .map(|words| cond_part_qual(&words));
        bctx.folded.push((ats, consumers, title, qual, arrow.clone(), rv_attrs::given_arrow_event_name(&ev)));
        identities.remove(&id);
        paths.remove(&id);
        call_titles.remove(&id);
        loans.remove(&id);
        named_ends.remove(&id);
        ends.retain(|(i, _), _| *i != id);
        end_ys.retain(|(i, _), _| *i != id);
        return;
    }
    instances.insert(id, InstanceKey { body: body.function.body.index, exec,
        
        });
    if to_ep.is_caller() && !from_fn {
        // (d46r1: a column's arrow to the caller, by the MIR locations of
        // its stores into the return place: that return's own mark.)
        caller_arrows.push((body.function.body.index, row, id, ats.clone(), from_name.clone()));
    }
    if from_fn {
        // (D58.1: and the call whose result it carries, by MIR
        // location, where the record's own is elsewhere.)
        let calls: BTreeSet<Location> = ats.iter().cloned().chain(recs.iter().filter_map(|r| r.producer_at().copied())).collect();
        logos.push((body.function.body.index, row, id, LogoSites { records: calls, endpoint: from_ep.call_at(), column: None }));
        if to_ep.is_caller() { returns.insert(id); }
        bctx.from_call.push((id, ats));
    } else if to_fn {
        let into: BTreeSet<Location> = recs.iter().filter_map(|r| r.consumer.clone()).collect();
        // (D46.4: a capture's logo is the call its closure goes to.)
        let call: BTreeSet<Location> = into.iter().cloned().chain(recs.iter().filter_map(|r| r.capture_call.clone())).collect();
        // (A closure's own call, `b()`, is drawn on b's column: that icon is
        // the call's mark too, "b is called here".)
        // (Only a macro's per-argument icon, `println!` borrowing r for
        // formatting: a method's receiver icon, `out.push(a.parse()?)`'s on
        // out, is the call's own mark, d46r2.)
        let macro_call = to_ep.call_at().and_then(|at| body.model.calls.get(&at)).map_or(to_name.ends_with('!'), |c| c.is_macro);
        let icon = matches!(ev, crate::svg_generator::data::GivenArrow::PassByStaticReference { .. } | crate::svg_generator::data::GivenArrow::PassByMutableReference { .. })
            && macro_call && to_name.trim_end_matches("()") != from_name.as_str();
        logos.push((body.function.body.index, row, id, LogoSites { records: call, endpoint: to_ep.call_at(), column: icon.then(|| from_name.clone()) }));
        bctx.into_call.push((id, into));
    }
    out.push((r, ev));
}

/// Stage 4: dumps skipped arrows if requested, computes one-line arm-return tracks,
/// attaches folded call-to-call notes to receiving/producing logos (or `st.unhomed`),
/// records handoffs, and records the body's contract census.
fn attach_folded_logo_notes(bctx: &mut BodyArrowCtx<'_>, st: &mut ArrowEmitState<'_>) {
    let body = bctx.body;
    let skipped = &bctx.skipped;
    let drawn = &bctx.drawn;
    let folded = &mut bctx.folded;
    let from_call = &bctx.from_call;
    let into_call = &bctx.into_call;
    let mut return_arms = bctx.return_arms.clone();
    let out = &st.out;
    let arm_tracks = &mut st.arm_tracks;
    let logos = &st.logos;
    let logo_notes = &mut st.logo_notes;
    let unhomed = &mut st.unhomed;
    let handoffs = &mut st.handoffs;
    let census = &mut st.census;
    let contract = &*st.contract;
    if std::env::var_os("RV3_ARROWS_DUMP").is_some() {
        for (arrow, why) in skipped { eprintln!("RV3_ARROW_SKIP fn {} {:?} {why}", body.fn_line, arrow); }
    }
    return_arms.retain(|(id, ..)| out.iter().any(|(_, ev)| ev.id() == *id));
    arm_tracks.extend(one_line_arm_returns(body, &return_arms));
    // (tr2, D25: two results of one callee passed into one call on one
    // row, `take_each(String::new(), String::new())`, are distinct
    // effects: each is told apart by its call's place in evaluation
    // order, which is the order they are written, never merged by text.)
    {
        let mut groups: BTreeMap<(String, BTreeSet<Location>), Vec<usize>> = BTreeMap::new();
        for (i, (_, consumers, title, _, _, _)) in folded.iter().enumerate() { groups.entry((title.clone(), consumers.clone())).or_default().push(i); }
        const ORDINALS: [&str; 10] = ["first", "second", "third", "fourth", "fifth", "sixth", "seventh", "eighth", "ninth", "tenth"];
        for (_, mut members) in groups.into_iter().filter(|(_, m)| m.len() > 1) {
            let key = |i: &usize| folded[*i].0.iter().map(|&l| body.model.exec_key(l)).min();
            // (Distinct producing calls only: no MIR location shared.)
            let distinct = members.iter().enumerate().all(|(k, i)| members[k + 1..].iter().all(|j| folded[*i].0.is_disjoint(&folded[*j].0)));
            if !distinct || members.iter().any(|i| key(i).is_none()) { continue; }
            members.sort_by_key(key);
            let n = members.len();
            for (k, &i) in members.iter().enumerate() {
                let Some(ordinal) = ORDINALS.get(k) else { break };
                let title = &folded[i].2;
                if let Some((noun, rest)) = title.strip_prefix("The ").and_then(|t| t.split_once(" returned by ")) {
                    if let Some((callee, tail)) = rest.split_once(" is passed to ") {
                        folded[i].2 = format!("The {noun} returned by the {ordinal} of the {n} calls to {callee} here is passed to {tail}");
                    }
                }
            }
        }
    }
    // D43: each folded transfer is stated by the call its value went
    // into: the logo on that call's arrow into a column, else its icon
    // beside a column it borrows; or, when that call's own result went
    // into another call, by that call's, along the chain (by MIR
    // location: a record's `at` is its producing call's, its
    // `consumer` the receiving call's).
    // (D46: only a call mark on the transfer's own row; one on another
    // row, the chain's last call `.unwrap()` a line below, would tell
    // it on the wrong row: that statement gets D46's home on its row.)
    let row_of = |id: usize| logos.iter().find(|(_, _, i, _)| *i == id).map(|(_, row, _, _)| *row);
    // Keep `folded` in its original order so `unhomed` logo placement/geometry
    // stays unchanged, while sorting each single logo's attached chain notes
    // chronologically by MIR execution order (`into_iter` -> `filter` -> `collect`).
    let mut staged_logo_notes: BTreeMap<usize, Vec<(Option<(usize, usize)>, Option<(usize, usize)>, String)>> = BTreeMap::new();
    for (ats, consumers, title, qual, arrow, _) in folded.iter() {
        let mut at = consumers.clone();
        let mut homed = false;
        let logo_text = qual.as_ref().map_or_else(|| title.clone(), |q| rendered_line(title, &LineMeta::qual(q.clone())));
        let p_key = ats.iter().map(|&l| body.model.exec_key(l)).min();
        let c_key = consumers.iter().map(|&l| body.model.exec_key(l)).min();
        for _ in 0..8 {
            if let Some((id, _)) = from_call.iter().find(|(_, ats)| !ats.is_disjoint(&at))
                .or_else(|| into_call.iter().find(|(_, into)| !into.is_disjoint(&at))) {
                if row_of(*id) == Some(arrow_row(arrow)) {
                    let entries = staged_logo_notes.entry(*id).or_default();
                    if !entries.iter().any(|(_, _, t)| *t == logo_text) {
                        entries.push((p_key, c_key, logo_text.clone()));
                    }
                    homed = true;
                }
                break;
            }
            let Some((_, next, _, _, _, _)) = folded.iter().find(|(ats, _, _, _, _, _)| !ats.is_disjoint(&at)) else { break };
            if next.is_empty() || *next == at { break; }
            at = next.clone();
        }
        if !homed {
            unhomed.push(UnhomedResult {     
                 });
        }
    }
    for (id, mut entries) in staged_logo_notes {
        entries.sort_by_key(|(p, c, _)| (*p, *c));
        let notes = logo_notes.entry(id).or_default();
        for (_, _, logo_text) in entries {
            if !notes.iter().any(|n| n.text == logo_text) {
                notes.push(crate::svg_generator::svg_frontend::statement::LogoNote::on_row(logo_text));
            }
        }
    }
    handoffs.extend(folded.iter().map(|(ats, consumers, _, _, _, _)| (body.function.body.index, ats.clone(), consumers.clone())));
    if contract.enabled() { census.push((body.function.body.index, drawn.clone(), skipped.clone())); }
}
