//! Staged timeline rendering for `single.rs`.
//!
//! Splits `render_with` into typed per-column stages (boundary evaluation, dot
//! qualification, return/release/write/construction notes, site-anchor layout,
//! lane-span strokes, fork/join geometry, run flushing, floating-dot folding),
//! per-body margin/unhomed stages, and post-body homing and finalization.



#[path = "graph_page.rs"]
mod graph_page;

use super::*;

/// Entry point for single-source timeline rendering: draws every column's spans
/// and dots, emits model arrows, collects and homes margin/unhomed statements,
/// attaches supplemental notes, and paints dots and arrows into `output`.
#[allow(clippy::too_many_arguments)]
pub(super) fn render_with(
    bodies: &[SingleBody],
    output: &mut BTreeMap<i64, (TimelinePanelData, TimelinePanelData)>,
    vd: &VisualizationData,
    layout: &BTreeMap<u64, TimelineColumnData>,
    registry: &Handlebars,
    width: i32,
    plan_out: Option<&mut Option<PlannedArrows>>,
    rctx: &mut RenderCtx,
) -> (i64, i32) {
    let plan_only = plan_out.is_some();
    let mut rs = RenderState::new(bodies, output, vd, layout, registry, width, plan_only, rctx);
    graph_page::draw(&mut rs);
    let y_of_fn = |row: usize| rs.display.get(&ModelRow(row)).map(|&SvgRow(r)| (r, get_y_axis_pos(r)));
    let mut arrows = model_arrow_events(
        rs.bodies,
        rs.vd,
        &rs.layout_cols,
        &y_of_fn,
        &rs.col_dots,
        &rs.site_dots,
        &rs.doers,
        &mut rs.rctx.contract,
    );
    let (bodies, display) = (rs.bodies, &rs.display);
    graph_page::settle(&mut arrows, &|ix, at| {
        let body = bodies.iter().find(|b| b.function.body.index == ix)?;
        let rows: BTreeSet<usize> = at.iter().filter(|l| body.model.calls.contains_key(l)).filter_map(|l| body.graph.rows.get(l)).filter_map(|&r| display.get(&ModelRow(r))).map(|r| r.0).collect();
        rows.last().copied().filter(|_| rows.len() == 1)
    });
    if let Some(slot) = plan_out {
        *slot = Some(PlannedArrows {
            events: arrows.events,
            ends: arrows.ends,
            end_ys: arrows.end_ys,
            arm_tracks: arrows.arm_tracks,
            instances: arrows.instances,
            dots: rs.pending_dots.into_iter().map(|d| (d.hash, d.x, d.y, d.row)).collect(),
        });
        return (0, rs.width);
    }
    let mut logo_notes = std::mem::take(&mut arrows.logo_notes);
    graph_page::ways_out(&mut rs, &arrows, &mut logo_notes);
    finalize_dots_and_render_arrows(rs, arrows, logo_notes)
}

/// Shared cross-column and cross-body rendering state and accumulators for `render_with`.
struct RenderState<'a> {
    bodies: &'a [SingleBody],
    output: &'a mut BTreeMap<i64, (TimelinePanelData, TimelinePanelData)>,
    vd: &'a VisualizationData,
    layout: &'a BTreeMap<u64, TimelineColumnData>,
    registry: &'a Handlebars<'a>,
    width: i32,
    plan_only: bool,
    svg_rows: &'a SvgRows,
    display: BTreeMap<ModelRow, SvgRow>,
    source_to_panel: BTreeMap<usize, usize>,
    layout_cols: BodyColumns<'a>,
    rctx: &'a mut RenderCtx,
    bottom: i64,
    painted: PaintedMarks,
    col_dots: BTreeMap<(rustc_hir::def_id::DefIndex, DotColumn, i64), Vec<(i64, i64)>>,
    site_dots: SiteDots,
    doers: Doers,
    col_lanes: BTreeMap<u64, BTreeSet<i64>>,
    arrow_lanes: BTreeMap<u64, BTreeSet<i64>>,
    pending_dots: Vec<SingleDot>,
    pending_strokes: Vec<PendingStroke>,
    strokes: Vec<((f64, f64), (f64, f64))>,
    /// d46r1: the marks made for statements whose subject has no column
    /// and whose call or return the drawing has no mark of
    /// (`OwnMark`), with what each stands for: its body, its call's
    /// MIR location (none for a return mark), and the source row for
    /// line references when another statement shares this mark.
    own_marks: Vec<(rustc_hir::def_id::DefIndex, Option<Location>, usize, crate::svg_generator::svg_frontend::statement::OwnMark, MarkIdentity)>,
}

impl<'a> RenderState<'a> {
    #[allow(clippy::too_many_arguments)]
    fn new(
        bodies: &'a [SingleBody],
        output: &'a mut BTreeMap<i64, (TimelinePanelData, TimelinePanelData)>,
        vd: &'a VisualizationData,
        layout: &'a BTreeMap<u64, TimelineColumnData>,
        registry: &'a Handlebars<'a>,
        width: i32,
        plan_only: bool,
        rctx: &'a mut RenderCtx,
    ) -> Self {
        let svg_rows = vd.svg_rows();
        let display = svg_rows.first_svg_rows();
        let source_to_panel: BTreeMap<usize, usize> = display.iter()
            .map(|(line, row)| (line.0, svg_rows.panel_line(*row).0)).collect();
        let layout_cols = BodyColumns::from_layout(vd, layout);
        Self {
            bodies, output, vd, layout, registry, width, plan_only,
             svg_rows, display, source_to_panel, layout_cols, rctx,
            bottom: 0,
            painted: PaintedMarks::default(),
            col_dots: BTreeMap::new(),
            site_dots: BTreeMap::new(),
            doers: BTreeMap::new(),
            col_lanes: BTreeMap::new(),
            arrow_lanes: BTreeMap::new(),
            pending_dots: Vec::new(),
            pending_strokes: Vec::new(),
            
            
            
            
            
            strokes: Vec::new(),
            
            own_marks: Vec::new(),
        }
    }

}


/// Stage 6: merges co-located terminal dots, applies approximation notes and
/// per-column sentence tagging, paints all `pending_dots` into `output`, runs
/// contract censuses, and renders all `GivenArrow`s.
fn finalize_dots_and_render_arrows(
    rs: RenderState<'_>,
    arrows: ModelArrows,
    logo_notes: BTreeMap<usize, Vec<crate::svg_generator::svg_frontend::statement::LogoNote>>,
) -> (i64, i32) {
    let RenderState {
        bodies, output, vd, layout, registry, width, plan_only: _,
        svg_rows, source_to_panel, rctx, bottom, mut painted,
        col_lanes: _, arrow_lanes, mut pending_dots, pending_strokes, strokes, own_marks, ..
    } = rs;
    // A statement about the binding receiving a static reference
    // belongs on its dot. Other static operations have no local home.
    let mut marks = BTreeMap::<_, Vec<&str>>::new();
    let mut note_bodies = BTreeMap::<_, BTreeSet<_>>::new();
    for body in bodies {
        for s in &body.static_statements {
            let Some(&SvgRow(row)) = rs.display.get(&ModelRow(s.row)) else { continue };
            if let Some(i) = s.holder.and_then(|l| pending_dots.iter().position(|d|
                d.body == body.function.body.index && !d.dead && d.row == row && d.locals.contains(&l))) {
                append_drop_note(&mut pending_dots, i, &s.text, &MarkIdentity::default(), None);
            } else {
                let item = (s.item.krate.as_u32(), s.item.index.as_u32());
                marks.entry((item, &s.name, row)).or_default().push(&s.text);
                if crate::text_oracle::v2::enabled() && s.item.is_local() {
                    note_bodies.entry((item, row)).or_default().insert(body.function.body.index.as_u32());
                }
            }
        }
    }
    // Task C: scope ends of one column that land on one spot (each exit of
    // a row with two `?`s, drawn on lanes that share an x) are one painted
    // mark: each states every exit's clause, each with its own route. (Any
    // other marks sharing a spot are distinct phases the band layout doesn't
    // separate yet, a geometry D follow-up.)
    let spot = |d: &SingleDot| (d.body, d.locals.clone(), d.hash, d.row, d.x, d.y);
    let terminal = |d: &SingleDot| d.events.iter().all(|e| matches!(*e, "owner_go_out_of_scope" | "ref_go_out_of_scope" | "exit_path_scope_end" | "exit_path_drop"));
    let mut groups: BTreeMap<_, Vec<usize>> = BTreeMap::new();
    for (i, d) in pending_dots.iter().enumerate().filter(|(_, d)| terminal(d)) { groups.entry(spot(d)).or_default().push(i); }
    for group in groups.into_values().filter(|g| g.len() > 1) {
        let (mut lines, mut events): (Vec<String>, Vec<&'static str>) = (Vec::new(), Vec::new());
        for &i in &group {
            for line in &pending_dots[i].lines { if !lines.contains(line) { lines.push(line.clone()); } }
            for event in &pending_dots[i].events { if !events.contains(event) { events.push(event); } }
        }
        for &i in &group { pending_dots[i].lines = lines.clone(); pending_dots[i].events = events.clone(); }
    }
    // Attach `ApproxNote`s (source-row notes)
    // via `titles::apply_approx_notes`, then emit SVGs.
    titles::apply_approx_notes(&mut pending_dots, &vd.approx_notes, svg_rows);
    // An operation's note goes on its column's dot that states an effect
    // at the operation's MIR location.
    for note in &vd.approx_notes {
        let crate::svg_generator::data::ApproxNote::Operation { hash, at: Some(at), text } = note else { continue };
        for dot in pending_dots.iter_mut().filter(|d| d.hash == *hash && d.at.contains(at)) {
            dot.push_note_once(titles::DotNote::Other(text.clone()));
        }
    }
    for body in bodies {
        body_notes(body, &mut pending_dots, &source_to_panel, svg_rows);
    }
    // A column whose last mark neither moves it nor ends its scope still
    // has its end stated when, by MIR, no scope end of its place runs after
    // that mark (`runs_no_further`: its last use before a call that never
    // returns or a loop nothing leaves), or when the mark is an exit's scope
    // end and every scope end of the place that runs is an exit's, stated on
    // its marks (`exits_only`: no normal path reaches the scope end). The
    // tags tell the invariant checker so; they add no text.
    {
        let mut columns: BTreeMap<(rustc_hir::def_id::DefIndex, u64), Vec<usize>> = BTreeMap::new();
        for (i, d) in pending_dots.iter().enumerate() { columns.entry((d.body, d.hash)).or_default().push(i); }
        for ((index, _), dots) in columns {
            let Some(body) = bodies.iter().find(|b| b.function.body.index == index) else { continue };
            let Some(last_y) = dots.iter().map(|&i| pending_dots[i].y).max() else { continue };
            let last: Vec<usize> = dots.iter().copied().filter(|&i| pending_dots[i].y == last_y).collect();
            if last.iter().any(|&i| pending_dots[i].events.iter().any(|e| COLUMN_ENDS.contains(e))) { continue; }
            let locals = pending_dots[last[0]].locals.clone();
            if locals.is_empty() { continue; }
            let sites: BTreeSet<rustc_middle::mir::Location> = locals.iter().flat_map(|l| body.scope_end_sites.get(l).into_iter().flatten().copied()).collect();
            let none = BTreeSet::new();
            // (A place with no scope end that runs at all: only in a body
            // that never returns; elsewhere its MIR may simply mark none.)
            let tag = if sites.is_empty() && !body.returns || !sites.is_empty() && last.iter().all(|&i| !pending_dots[i].at.is_empty()
                && pending_dots[i].at.iter().all(|&at| body.sites_after(at, &sites, &none).is_empty())) {
                Some("runs_no_further")
            } else if last.iter().all(|&i| pending_dots[i].events.iter().any(|e| e.starts_with("exit_path_")))
                && !dots.iter().any(|&i| pending_dots[i].events.iter().any(|e| matches!(*e, "owner_go_out_of_scope" | "ref_go_out_of_scope")))
                // (A parameter's scope end at the closing brace is drawn
                // wherever a path reaches it, gd1: with none drawn, its
                // ends are its exits'.)
                {
                // (A scope end the marks state, and the rest of that exit's
                // scope end after it: its storage ending, up to the place's
                // next lifetime.)
                let stated: BTreeSet<Location> = dots.iter().flat_map(|&i| {
                    let d = &pending_dots[i];
                    d.at.iter().copied().chain(d.identity.effects.iter().map(|t| t.occurrence.at)).collect::<Vec<_>>()
                }).collect();
                let starts: BTreeSet<_> = locals.iter().flat_map(|l| body.storage_starts.get(l).into_iter().flatten().copied()).collect();
                let stated_sites: Vec<_> = sites.iter().copied().filter(|at| stated.contains(at)).collect();
                let mut covered: BTreeSet<_> = stated_sites.iter().copied().collect();
                for &at in &stated_sites { covered.extend(body.sites_after(at, &sites, &starts)); }
                (sites == covered).then_some("exits_only")
            } else { None };
            if let Some(tag) = tag {
                for i in last { pending_dots[i].events.push(tag); }
            }
        }
    }
    let plain_ends = BTreeMap::new();
    // tr2, S5: each sentence a dot states, tagged with the effects it
    // states: a line keyed to an effect's MIR occurrence (`LineKey`) with
    // that dot's effects there, any other with the dot's effects. The tags
    // go through serialization with their lines (`StmtTokens`) to the
    // dot's `data-rv-stmt`, where the contract check reads them.
    let effect_keys: BTreeMap<rustc_hir::def_id::DefIndex, BTreeMap<EffectId, ((usize, usize), bool)>> = if rctx.contract.enabled() {
        bodies.iter().map(|b| (b.function.body.index, b.model.effect_ids.iter().map(|(id, _)| (id.clone(),
            (b.model.exec_key(id.occurrence.at), matches!(id.role, Fx::BorrowEnd | Fx::HoldEnd)))).collect())).collect()
    } else { BTreeMap::new() };
    // (A dot split in two has a second disk, which arrows also hop.)
    let ports: Vec<_> = pending_dots.iter().filter(|d| !d.dead).filter_map(|d| d.exit_junction.filter(|&j| j == (d.x, d.y + 12))).collect();
    for dot in pending_dots {
        // (D41.1, lfH, Book c13_10: a dot whose every note is about a
        // macro's own panicking leg, narration that is off by default, adds
        // no mark: an unwind note is tooltip text, never a dot of its own.
        // `v1@L4`'s loan end on `assert_eq!`'s failure leg.)
        if !unwind_notes() && !dot.lines.is_empty()
            && !dot.metas.is_empty() && dot.metas.iter().all(|m| m.panic_leg) && dot.notes.is_empty()
        {
            continue;
        }
        let mut dot = dot;
        let mut note_tokens: Vec<String> = Vec::new();
        if let (true, Some(body), Some(keys)) = (rctx.contract.enabled(), bodies.iter().find(|b| b.function.body.index == dot.body), effect_keys.get(&dot.body)) {
            // (A parameter's entry dot: its arrival from the caller, which
            // has no fact effect, `param:<name>`.)
            let arrival = dot.identity.origins.contains(&"argument").then(|| format!("param:{}", crate::expr_visitor_utils::display_text(&dot.var)));
            let tag = |t: String| crate::facts::draw_model::sites::body_stmt(body.function.body.index.as_u32(), &t);
            // (An effect of the dot that no line's own key claims, a drop at
            // a scope end keyed to its storage end, is stated by the dot as a
            // whole: each of its lines may carry it.)
            let claimed: BTreeSet<&EffectId> = (0..dot.lines.len()).filter_map(|i| dot.keys.get(i).copied().flatten())
                .flat_map(|k| { let own = line_effects(&dot.identity.effects, Some(k), keys); if own.len() < dot.identity.effects.len() { own } else { Vec::new() } })
                .collect();
            // (S5d: or that a line's own tokens already carry: the scope note
            // or scope end that states it, `append_drop_note_meta`.)
            let carried: BTreeSet<&String> = dot.metas.iter().flat_map(|m| &m.tokens).collect();
            let unclaimed: Vec<String> = dot.identity.effects.iter().filter(|e| !claimed.contains(e)).map(crate::facts::draw_model::sites::effect_stmt)
                .filter(|t| !carried.contains(t)).collect();
            for i in 0..dot.lines.len() {
                let mut tokens = line_tokens(&dot.identity.effects, dot.keys.get(i).copied().flatten(), keys);
                if let Some(meta) = dot.metas.get(i) {
                    for &ek in &meta.extra_keys {
                        for t in line_tokens(&dot.identity.effects, Some(ek), keys) {
                            if !tokens.contains(&t) { tokens.push(t); }
                        }
                    }
                }
                let mut tokens: Vec<String> = tokens.into_iter().chain(arrival.clone().map(tag)).collect();
                absorb_tokens(&mut tokens, &unclaimed);
                if dot.metas.len() <= i { dot.metas.resize(i + 1, LineMeta::default()); }
                absorb_tokens(&mut dot.metas[i].tokens, &tokens);
            }
            note_tokens = dot.identity.effects.iter().map(crate::facts::draw_model::sites::effect_stmt).collect();
        }
        let (title, stmt_lines) = {
            let mut raw: Vec<(String, Option<LineKey>, LineMeta)> = dot.lines.into_iter().enumerate()
                .map(|(i, l)| (l, dot.keys.get(i).copied().flatten(), dot.metas.get(i).cloned().unwrap_or_default()))
                .collect();
            if !unwind_notes() {
                raw = crate::svg_generator::svg_frontend::statement::filter_panic_legs(raw, !dot.notes.is_empty(), |(_, _, m)| m.panic_leg);
            }
            let (raw_lines, (raw_keys, raw_metas)): (Vec<String>, (Vec<Option<LineKey>>, Vec<LineMeta>)) =
                raw.into_iter().map(|(l, k, m)| (l, (k, m))).unzip();
            let lines = exit_scope_subsumed(ordered_lines(raw_lines, &raw_keys, raw_metas));
            let mut lines = lines;
            if !dot.dead && lines.len() > 1 {
                if let Some(body) = bodies.iter().find(|b| b.function.body.index == dot.body) {
                    concise::fold(body, &dot.var, &dot.at, &dot.locals, dot.events.contains(&"branch_join"), &mut lines);
                }
            }
            merge_single_dot_lines(lines, &dot.notes, &note_tokens, dot.dead)
        };
        if rctx.contract.enabled() || crate::text_oracle::v2::enabled() {
            if let Some(h) = &dot.contract_mark { dot.identity.marks.push(h.token()); }
        }
        let mut identity = dot.identity.identity(dot.body.as_u32());
        if crate::text_oracle::v2::enabled() {
            if let Some((x, y)) = dot.exit_junction {
                identity.also("v2-exit-junction", format!("{x}:{y}"));
            }
            if dot.exit_spur {
                identity.also("v2-exit-spur", 1);
            }
            if let Some((x,hollow)) = dot.staged_stem {
                let brush = if hollow { "hollow" } else { "solid" };
                identity.also("v2-stem", format!("{x}:{brush}"));
            }
            if dot.locals.len() == 1 {
                let local = dot.locals.first().unwrap().as_u32();
                identity.also("v2-local", local);
                if let [i]=dot.identity.v2_captures.iter().copied().collect::<Vec<_>>().as_slice() {
                    identity.also("v2-capture", format!("{}:{}",dot.body.as_u32(),i));
                }
            }
            // The actual leg of this painted dot, independent of a
            // sample site that can be shared by several drawn paths.
            if let Some(contract::MarkHandle::Dot { leg, .. }) = &dot.contract_mark {
                if let Some((branch, arm)) = leg.0.last() {
                    identity.also("v2", format!("{}:{}:{}", dot.body.as_u32(), branch.0, arm));
                }
            }
        }
        let pale = dot.dead && dot.mark.is_some();
        let rv = rctx.drawing.slot(Rv::new(rv_attrs::DOT).events(&dot.events).var_for(dot.hash, &dot.var, &rctx.column_ids).row(dot.row).drop(dot.drop)
            .identity(&identity).stmts(&stmt_lines, rctx.contract.enabled()).standing_for(dot.mark));
        // (On a way that never runs it is as pale as its line.)
        let rv = if pale { format!("{rv} opacity=\"0.4\"") } else { rv };
        // (Written out with the calls' icons, `DotLayer::flush`: a call's
        // `f` on this dot is painted over it, D42.1.)
        ensure_owner_entry(output, dot.owner_key);
        // (Every dot painted is one the arrows keep clear of, an exit's
        // drop dot too: what the arrow invariants read, `arrow_cost`.)
        painted.dots.push((dot.hash, dot.x, dot.y, dot.row));
        painted.glyphs.push(PaintedGlyph { hash: dot.hash, x: dot.x, y: dot.y, owner_key: dot.owner_key,
            is_member: dot.is_member, drop: dot.drop, title, rv });
    }
    flush_pending_strokes(pending_strokes, output, registry, svg_rows, &rctx.column_ids, &rctx.drawing, &painted.dots, &plain_ends);
    if rctx.contract.enabled() { run_censuses(&mut rctx.contract, bodies, vd, &arrows.census); }
    // Arrows: the model's, drawn by the default's arrow pass (lanes, logo lanes, clearance and route
    // repair: `render_arrows_string_external_events_version`), run on the
    // model's arrows as the walk's event kinds, against these dots and
    // strokes.
    painted.positions = painted.dots.iter().map(|&(_, x, y, _)| (x, y)).chain(ports).collect();
    (painted.legs, painted.cols) = strokes.iter().copied().partition(|((x1, _), (x2, _))| (x1 - x2).abs() > 0.5);
    // Place Return OwnMarks ahead of Call OwnMarks on the same row so wide
    // return L-arrows take the inner gutter slot (bend_x = 44) rather than
    // being pushed out beside column 1 dots by call `f` icons on that row.
    let mut own_marks = own_marks;
    if crate::text_oracle::v2::enabled() {
        let tokens = &rctx.source_functions;
        own_marks.retain(|(body, call, _, glyph, id)| {
            use crate::facts::effects::{EffectKind, EffectSlot};
            use crate::svg_generator::svg_frontend::statement::OwnMarkKind;
            // A transfer out of the success binding of a question mark
            // does not establish a second function invocation. Protect
            // linked calls and marks with any independent witness.
            let OwnMarkKind::Call { hash, .. } = &glyph.kind else { return true };
            let [effect] = id.effects.as_slice() else { return true };
            let EffectSlot::Place(source) = &effect.slot else { return true };
            if call.is_none()
                || !matches!(effect.role, EffectKind::Move | EffectKind::Copy)
                || !source.projection.is_empty() || !id.loans.is_empty()
                || !id.v2_returns.is_empty() || !id.v2_captures.is_empty() {
                return true;
            }
            !bodies.iter().any(|b| b.function.body.index == *body
                && b.try_payloads.contains_key(&source.local)
                && (!tokens.contains(hash) || call.and_then(|at| b.model.calls.get(&at))
                    .is_some_and(|c| c.protocol == Some("try")))
                && b.model.arrow_records.iter().any(|r| r.effect.as_ref() == Some(effect)
                    && r.source_place.as_ref() == Some(source)))
        });
    }
    own_marks.sort_by_key(|(_, _, row, m, _)| {
        (*row, !matches!(m.kind, crate::svg_generator::svg_frontend::statement::OwnMarkKind::Return))
    });
    // Keep the actual endpoint of the ƒ. The arrow records may
    // describe earlier calls, and a per-column macro icon only
    // stands for its own argument.
    let call_key = |body: u32, at: Location| format!("{body}:{}:{}", at.block.as_u32(), at.statement_index);
    let mut identities = arrows.identities;
    let v2 = crate::text_oracle::v2::enabled();
    if v2 {
        for (body, _, id, sites) in &arrows.logos {
            if let Some(at) = sites.endpoint.filter(|_| sites.column.is_none()) {
                identities.entry(*id).or_default().also("v2-call", call_key(body.as_u32(),at));
            }
        }
    }
    let (painted, width) = render_given_arrows(output, vd, layout, registry, arrows.events, arrows.ends, arrows.titles, arrows.call_titles, arrows.call_claims, arrows.reference_arguments, arrows.call_store_notes, logo_notes, &arrows.instances, arrows.loans, arrows.named_ends, arrows.end_ys, arrows.arm_tracks, identities, arrows.paths, arrow_lanes, painted, width, rctx,
        own_marks.into_iter().map(|(b, at, _, m, id)| {
            let mut identity = id.identity(b.as_u32());
            if let Some(at) = at.filter(|_| v2) {
                identity.also("v2-call", call_key(b.as_u32(), at));
            } else if !id.v2_returns.is_empty() {
                let keys = id.v2_returns.iter().map(|i| format!("{}:{i}", b.as_u32())).collect::<Vec<_>>();
                identity.also("v2-return", keys.join(" "));
            }
            crate::svg_generator::svg_frontend::statement::OwnMark { identity, ..m }
        }).collect());
    // Statics have no local lifetime column. Give each static its
    // own labelled marks at the MIR operations, beyond the painted
    // lanes and call icons. Never attach a write to a nearby local.
    let mut right = width;
    let mut previous = None;
    let mut x = width;
    for ((item, name, row), lines) in marks {
        if previous != Some(item) {
            x = right + 8;
            right = x + 12 * name.chars().count() as i32 + 12;
            previous = Some(item);
        }
        let y = get_y_axis_pos(row) + 5;
        let title = crate::svg_generator::svg_frontend::statement::serialize_plain(&lines.join(". "));
        let mut identity = Identity::default();
        // The visible label is not an identity. Preserve the declaring
        // item and each using body through the proof step only.
        if let Some(bodies) = note_bodies.get(&(item,row)) {
            let ids = bodies.iter().map(|b|format!("{b}:{}",item.1)).collect::<Vec<_>>();
            identity.also("v2-static", ids.join(" "));
        }
        let rv = rctx.drawing.slot(Rv::new(rv_attrs::STATIC).on(Stands::Static, name).row(row).identity(&identity));
        let label = rv_attrs::escape(name);
        ensure_owner_entry(output, -1);
        output.get_mut(&-1).unwrap().0.dots.push_str(&format!(
            r#"<text x="{x}" y="{y}" class="label tooltip-trigger" data-tooltip-text="{title}"{rv} data-underline="none">{label}</text>"#));
    }
    (bottom.max(painted.ceil() as i64), right)
}

