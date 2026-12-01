//! `RV3_SINGLE=1`: the single-source renderer (#1966, round B2).
//!
//! Draws a timeline panel from the fact layer's `DrawModel` alone (plus
//! the walk's labels and annotations): strokes are the model's intervals,
//! dots its boundaries, arm columns its per-place forks, arrows its
//! arrows, and the text comes from sentence templates over the boundary's
//! effects with the walk's syntax-only ingredients (`annotations.rs`).
//! Nothing here reads walk events, `event_order`'s binding, the
//! `end_placement` producers or the anchor lookups. The default renderer
//! is untouched; this module only runs when the variable is set.
//!
//! Layout reuses the default's rows (the code panel's row map) and column
//! positions (`compute_column_layout`), and the SVG primitives
//! (`append_line`, the dot and arrow markup, `Rv` attributes), so element
//! ids keep the `col@L{row}:{kind}:{detail}` scheme.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use super::*;
use crate::annotations::{Annotation, EffectKind as AnnKind, Ingredient};
use crate::facts::draw_model::{Arrow, BodyModel, EffectKind as Fx, Interval, Lender, ModelBoundary, Permission, Selection};

/// One function's model with what the renderer needs beside it: the
/// fork and join rows of each branch (by the leg label's branch key) and
/// the walk's annotations for the body.
pub(crate) struct SingleBody {
    pub fn_line: usize,
    pub model: BodyModel,
    pub branches: BTreeMap<String, (Option<usize>, Option<usize>)>,
    pub annotations: Vec<Annotation>,
}

thread_local! {
    static BODIES: RefCell<Vec<SingleBody>> = const { RefCell::new(Vec::new()) };
}

pub(crate) fn enabled() -> bool {
    std::env::var_os("RV3_SINGLE").is_some_and(|v| v == "1")
}

/// Hands the crate's models to the renderer (called once per crate,
/// before rendering).
pub(crate) fn set_bodies(bodies: Vec<SingleBody>) {
    BODIES.with(|cell| *cell.borrow_mut() = bodies);
}

/// The fork row (the branch's first test) and join row of every branch
/// of a body, keyed like `draw_model::leg_label`'s branch component.
pub(crate) fn branch_rows(
    tcx: rustc_middle::ty::TyCtxt<'_>, body: &rustc_middle::mir::Body<'_>, facts: &crate::facts::BodyFacts,
    table: &crate::facts::table::StateTable, def_id: rustc_span::def_id::DefId,
) -> BTreeMap<String, (Option<usize>, Option<usize>)> {
    let mut out: BTreeMap<String, (Option<usize>, Option<usize>)> = BTreeMap::new();
    let mut seen: Vec<rustc_hir::HirId> = Vec::new();
    for switch in &facts.switches {
        let Some(branch) = switch.branch else { continue };
        let span = body.source_info(switch.edge.switch).span.source_callsite();
        let line = tcx.sess.source_map().lookup_char_pos(span.lo()).line;
        let key = format!("{:?}", branch.local_id);
        let entry = out.entry(key).or_insert((Some(line), None));
        entry.0 = entry.0.map_or(Some(line), |row| Some(row.min(line)));
        if !seen.contains(&branch) {
            seen.push(branch);
            entry.1 = table.join_row(def_id, branch);
        }
    }
    out
}

const ARM_DX: f64 = 22.0;

fn has_value(p: &Permission) -> bool {
    matches!(p.init, "own" | "maybe" | "partly") && p.reference_live != Some(false)
}

/// `(branch key, arm index)` of each component of a leg label.
fn leg_arms(leg: &str) -> Vec<(String, usize)> {
    leg.split('/').filter(|c| !c.is_empty()).filter_map(|c| {
        let (branch, index) = c.rsplit_once('.')?;
        Some((branch.to_owned(), index.parse().ok()?))
    }).collect()
}

fn state_of(rap: &ResourceAccessPoint, p: &Permission) -> State {
    if p.init == "maybe" {
        State::FullPrivilege { s: LineState::Uninit }
    } else if p.mutable {
        State::RevokedPrivilege { to: ResourceTy::Anonymous, borrow_to: ResourceTy::Anonymous, prev_state: Box::new(State::FullPrivilege { s: LineState::Full }) }
    } else if p.shared || matches!(rap, ResourceAccessPoint::StaticRef(_)) {
        // Lent shared, or a shared reference: read-only.
        State::PartialPrivilege { s: LineState::Full }
    } else {
        State::FullPrivilege { s: LineState::Full }
    }
}

/// What a column holds, for the sentences: a resource (a value that
/// needs drop) or a value.
fn noun(rap: &ResourceAccessPoint) -> &'static str {
    if rap.holds_value() { "value" } else { "resource" }
}

/// A stroke's sentence, from `hover_messages`'s state templates.
fn line_title(rap: &ResourceAccessPoint, p: &Permission) -> String {
    use crate::svg_generator::hover_messages as hm;
    let name = rap.name();
    let n = styled_name_html(name);
    if p.init == "maybe" {
        // (The fact's cause, moved or unassigned, isn't in the model's
        // permission yet: a gap for round C.)
        return format!("{n} may have no value here: it isn't given one on every path that reaches this point");
    }
    if p.partial || p.init == "partly" {
        return format!("Part of {n} was moved out, so {n} can't be used as a whole");
    }
    if p.mutable {
        return hm::state_resource_revoked(name);
    }
    if p.shared {
        return hm::state_partial_privilege(name, rap.holds_value());
    }
    match rap {
        ResourceAccessPoint::StaticRef(_) => hm::state_static_ref_full_privilege(name, rap.points_to_copy()),
        ResourceAccessPoint::MutRef(_) => hm::state_mut_ref_full_privilege(name, rap.points_to_copy()),
        _ if rap.is_copy_owner() => hm::state_full_privilege_copyable(name),
        _ if rap.is_plain_value() => hm::state_full_privilege_value(name),
        _ => hm::state_full_privilege(name),
    }
}

/// Display name of a fact place: a call result `f()` reads as `f`.
fn shown(name: &str) -> Option<String> {
    if name.starts_with('<') || name.starts_with('_') && name[1..].chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    Some(name.trim_end_matches("()").trim_start_matches('*').to_owned())
}

struct Ctx<'a> {
    body: &'a SingleBody,
    rap: &'a ResourceAccessPoint,
}

impl Ctx<'_> {
    fn annotations(&self, row: usize, kind: AnnKind) -> impl Iterator<Item = &Annotation> {
        let name = self.rap.name().clone();
        self.body.annotations.iter().filter(move |a| a.line == row && a.key.place == name && a.key.kind.same_effect(kind))
    }

    fn macro_or_callee(&self, row: usize, kind: AnnKind) -> Option<(String, bool)> {
        self.annotations(row, kind).flat_map(|a| a.ingredients.iter()).find_map(|i| match i {
            Ingredient::Macro(m) => Some((m.clone(), true)),
            Ingredient::Callee(c) => Some((c.clone(), false)),
            _ => None,
        })
    }

    fn syntax(&self, row: usize, kind: AnnKind, field: &str) -> Option<String> {
        self.annotations(row, kind).flat_map(|a| a.ingredients.iter()).find_map(|i| match i {
            Ingredient::Syntax { field: f, value } if *f == field => Some(value.clone()),
            _ => None,
        })
    }

    fn arrows_at(&self, row: usize) -> impl Iterator<Item = &Arrow> {
        self.body.model.arrows.iter().filter(move |a| arrow_row(a) == row)
    }

    /// The dot's event names (`data-rv-event`) and sentences.
    fn dot(&self, b: &ModelBoundary, starts: bool, before: Option<&Permission>) -> (Vec<&'static str>, Vec<String>) {
        let name = self.rap.name();
        let n = styled_name_html(name);
        let res = noun(self.rap);
        let mut events = Vec::new();
        let mut lines = Vec::new();
        match b.structure {
            "fork" => { events.push("branch"); lines.push(format!("The branches below act on {n} differently, so its line splits here")); }
            "join" => { events.push("branch_join"); lines.push("The conditional above ends here".to_owned()); }
            _ => {}
        }
        let mine = |a: &&Arrow| match a {
            Arrow::Move { from, .. } | Arrow::Copy { from, .. } | Arrow::Return { from, .. } => from == name,
            _ => false,
        };
        for effect in &b.effects {
            match effect {
                Fx::Init if b.structure == "fn_entry" => {
                    events.push("init_ref_param");
                    lines.push(if self.rap.is_ref() {
                        format!("{n} is a parameter: it holds the reference the caller passed")
                    } else {
                        format!("{n} is a parameter: it holds the {res} the caller passed")
                    });
                }
                Fx::Init if !self.rap.is_ref() && !self.rap.holds_value() && !self.arrows_at(b.row).any(|a| matches!(a,
                    Arrow::Move { to, .. } | Arrow::Copy { to, .. } if to == name)) => {
                    events.push("acquire");
                    lines.push(crate::svg_generator::hover_messages::event_dot_acquire(name));
                }
                Fx::Init => {
                    events.push("acquire");
                    let from = self.arrows_at(b.row).find_map(|a| match a {
                        Arrow::Move { from, to, .. } | Arrow::Copy { from, to, .. } if to == name => shown(from),
                        _ => None,
                    });
                    lines.push(match (self.rap.is_ref(), from) {
                        (true, _) => format!("{n} is given a reference"),
                        (false, Some(f)) if self.rap.holds_value() => format!("{n} is given a copy of {}'s value", styled_name_html(&f)),
                        (false, Some(f)) => format!("{n} takes over {}'s {res}", styled_name_html(&f)),
                        (false, None) => format!("{n} acquires ownership of a {res}"),
                    });
                }
                Fx::Move => {
                    events.push("move");
                    let to = self.arrows_at(b.row).filter(mine).find_map(|a| match a {
                        Arrow::Return { .. } => Some("the caller".to_owned()),
                        Arrow::Move { to, .. } => shown(to),
                        _ => None,
                    }).or_else(|| self.macro_or_callee(b.row, AnnKind::Move).map(|(c, _)| c));
                    lines.push(match to {
                        Some(to) => format!("{n}'s {res} is moved to {}", styled_name_html(&to)),
                        None => crate::svg_generator::hover_messages::event_dot_move_to(name, self.rap.holds_value()),
                    });
                }
                Fx::Copy => {
                    let source = self.arrows_at(b.row).any(|a| matches!(a, Arrow::Copy { from, .. } | Arrow::Return { from, .. } if from == name));
                    if source {
                        events.push("duplicate");
                        lines.push(crate::svg_generator::hover_messages::event_dot_copy_to(name));
                    } else {
                        events.push("copy");
                        lines.push(format!("{n} is given a copy of a value"));
                    }
                }
                Fx::Borrow => {
                    let lend = self.arrows_at(b.row).find_map(|a| match a {
                        Arrow::Borrow { lender, holder, kind, .. } if shown(lender).as_deref() == Some(name.as_str()) => Some((holder.clone(), *kind)),
                        _ => None,
                    });
                    let hold = self.arrows_at(b.row).find_map(|a| match a {
                        Arrow::Borrow { holder, kind, .. } if holder == name => Some(*kind),
                        _ => None,
                    });
                    if let Some((holder, kind)) = lend {
                        let mutable = kind == "mut";
                        events.push(if mutable { "mutable_lend" } else { "static_lend" });
                        let by = self.macro_or_callee(b.row, AnnKind::Lend { mutable }).map(|(c, _)| c)
                            .or_else(|| shown(&holder)).unwrap_or_else(|| "a reference".to_owned());
                        lines.push(if mutable {
                            crate::svg_generator::hover_messages::event_dot_mut_lend(name, &by, self.rap.holds_value())
                        } else {
                            crate::svg_generator::hover_messages::event_dot_static_lend(name, &by, false, self.rap.holds_value())
                        });
                        if let Some(implicit) = self.syntax(b.row, AnnKind::Lend { mutable }, "implicit") {
                            let callee = self.macro_or_callee(b.row, AnnKind::Lend { mutable });
                            if implicit.starts_with("FormatArg") {
                                if let Some((m, _)) = callee {
                                    lines.push(format!("{} borrows {n} for formatting through an implicit shared reference, so {n} isn't moved", styled_name_html(&m)));
                                }
                            } else if implicit.starts_with("Receiver") {
                                if let Some((c, _)) = callee {
                                    let how = if mutable { "mutable" } else { "shared" };
                                    lines.push(format!("{n} is passed to {} by {how} reference (as self, implicitly borrowed)", styled_name_html(&c)));
                                }
                            }
                        }
                    } else if let Some(kind) = hold {
                        let mutable = kind == "mut";
                        events.push(if mutable { "mutable_borrow" } else { "static_borrow" });
                        let pointee_value = self.rap.points_to_copy();
                        lines.push(if mutable {
                            crate::svg_generator::hover_messages::event_dot_mut_borrow(name, pointee_value)
                        } else {
                            crate::svg_generator::hover_messages::event_dot_static_borrow(name, pointee_value)
                        });
                    } else {
                        events.push("static_lend");
                        lines.push(format!("{n} is borrowed here"));
                    }
                }
                Fx::BorrowEnd | Fx::HoldEnd => {
                    let holder_side = self.arrows_at(b.row).any(|a| matches!(a, Arrow::Release { holder: Some(h), .. } if h == name));
                    let lender_side = self.arrows_at(b.row).any(|a| matches!(a,
                        Arrow::Release { lender: Some(Lender::Column(l) | Lender::Deref(l)), .. } if l == name));
                    use crate::svg_generator::hover_messages as hm;
                    if holder_side || !lender_side && self.rap.is_ref() {
                        let mutable = matches!(self.rap, ResourceAccessPoint::MutRef(_));
                        events.push(if mutable { "mutable_die" } else { "static_die" });
                        lines.push(if mutable { hm::event_dot_mut_return(name) } else { hm::event_dot_static_return(name) });
                    }
                    if lender_side || !holder_side && !self.rap.is_ref() {
                        // The loan's kind: what restricted the place just before.
                        let mutable = before.is_some_and(|p| p.mutable);
                        events.push(if mutable { "mutable_reacquire" } else { "static_reacquire" });
                        lines.push(if mutable { hm::event_dot_mut_reacquire(name, self.rap.holds_value()) }
                            else { hm::event_dot_static_reacquire(name, self.rap.holds_value()) });
                    }
                }
                Fx::Repoint => { events.push("acquire"); lines.push(format!("{n} is given another reference")); }
                Fx::Drop if b.structure == "fn_exit" || b.effects.iter().any(|e| matches!(e, Fx::ScopeEnd | Fx::StorageDead)) => {}
                Fx::Drop => { events.push("owner_drop_at_reassign"); lines.push(format!("{n}'s {res} is dropped")); }
                Fx::ScopeEnd | Fx::StorageDead => {}
                Fx::TempDrop => { events.push("temporary_drop"); lines.push("The temporary value is dropped here".to_owned()); }
            }
        }
        // A scope end is stated only on a fact (ScopeEnd, StorageDead) or
        // a function exit: a cell that merely stops being observed on a leg
        // (a `Lifetime` boundary) is not proof that the place's scope ends.
        let _ = starts;
        let ends = b.structure == "fn_exit" || b.effects.iter().any(|e| matches!(e, Fx::ScopeEnd | Fx::StorageDead));
        if ends && !events.iter().any(|e| *e == "owner_drop_at_reassign") {
            let dropped = b.effects.contains(&Fx::Drop);
            events.push(if self.rap.is_ref() { "ref_go_out_of_scope" } else { "owner_go_out_of_scope" });
            let base = if self.rap.is_ref() {
                crate::svg_generator::hover_messages::event_dot_ref_go_out_of_scope(name)
            } else {
                crate::svg_generator::hover_messages::event_dot_owner_go_out_of_scope(name)
            };
            lines.push(if dropped { format!("{base}. Its {res} is dropped.") } else { base });
        }
        if b.selection == Selection::Unexplained && b.effects.is_empty() {
            events.push("unexplained");
            lines.push(format!("{n}'s access changes here"));
        }
        (events, lines)
    }
}

fn arrow_row(arrow: &Arrow) -> usize {
    match arrow {
        Arrow::Move { row, .. } | Arrow::Copy { row, .. } | Arrow::Borrow { row, .. } | Arrow::Release { row, .. } | Arrow::Return { row, .. } => *row,
    }
}

/// Renders every column from its model. Returns the lowest painted y.
pub(super) fn render(
    output: &mut BTreeMap<i64, (TimelinePanelData, TimelinePanelData)>,
    vd: &VisualizationData,
    layout: &BTreeMap<u64, TimelineColumnData>,
    registry: &Handlebars,
) -> i64 {
    BODIES.with(|cell| render_with(&cell.borrow(), output, vd, layout, registry))
}

fn render_with(
    bodies: &[SingleBody],
    output: &mut BTreeMap<i64, (TimelinePanelData, TimelinePanelData)>,
    vd: &VisualizationData,
    layout: &BTreeMap<u64, TimelineColumnData>,
    registry: &Handlebars,
) -> i64 {
    // Source line -> display row (the first row showing it).
    let mut display: BTreeMap<usize, usize> = BTreeMap::new();
    for (row, line) in vd.row_lines.iter().enumerate() {
        if let Some(line) = line { display.entry(*line).or_insert(row); }
    }
    let y_of = |line: usize| display.get(&line).map(|&row| (row, get_y_axis_pos(row)));
    let mut bottom = 0i64;
    // Column x by (function line, name), for arrows.
    let mut columns: BTreeMap<(usize, String), (u64, f64)> = BTreeMap::new();
    for (&hash, timeline) in &vd.timelines {
        if timeline.resource_access_point.is_fn() { continue; }
        let (Some(data), Some(&fn_line)) = (layout.get(&hash), vd.fn_start_lines.get(&hash)) else { continue };
        columns.insert((fn_line, timeline.resource_access_point.name().clone()), (hash, data.x_val as f64));
    }
    for (&hash, timeline) in &vd.timelines {
        let rap = &timeline.resource_access_point;
        if rap.is_fn() { continue; }
        let (Some(data), Some(&fn_line)) = (layout.get(&hash), vd.fn_start_lines.get(&hash)) else { continue };
        let Some(body) = bodies.iter().find(|b| b.fn_line == fn_line) else { continue };
        let Some(place) = body.model.places.get(rap.name()) else { continue };
        let ctx = Ctx { body, rap };
        let x0 = data.x_val as f64;
        // This place's forked branches: those whose join row it forks at.
        let forked: BTreeSet<&String> = body.branches.iter()
            .filter(|(_, (_, join))| place.forks.contains(join)).map(|(key, _)| key).collect();
        let x_of = |leg: &str| -> f64 {
            leg_arms(leg).iter().filter(|(branch, _)| forked.contains(branch))
                .map(|(_, index)| (*index as f64 + 1.0) * ARM_DX).sum::<f64>() + x0
        };
        let drawn_leg = |leg: &str| -> String {
            leg_arms(leg).into_iter().filter(|(branch, _)| forked.contains(branch))
                .map(|(b, i)| format!("{b}.{i}")).collect::<Vec<_>>().join("/")
        };
        // Dots: every boundary the selection rule draws, and the
        // structural ones, merged per (drawn leg, row). A fork or join
        // dot sits on the leg the branch leaves.
        let mut at: BTreeMap<(String, usize), (Vec<&'static str>, Vec<String>, bool)> = BTreeMap::new();
        for b in &place.boundaries {
            if !b.selection.is_dot() && !matches!(b.structure, "fork" | "join" | "fn_entry" | "fn_exit" | "cleanup") { continue; }
            let starts = place.legs.get(&b.leg).is_some_and(|ivs| ivs.iter().any(|iv| iv.from == b.row && has_value(&iv.state)));
            let before = place.legs.get(&b.leg).and_then(|ivs| ivs.iter().filter(|iv| iv.from < b.row).max_by_key(|iv| iv.from)).map(|iv| &iv.state);
            let (events, lines) = ctx.dot(b, starts, before);
            if events.is_empty() { continue; }
            let leg = if matches!(b.structure, "fork" | "join") { String::new() } else { drawn_leg(&b.leg) };
            let entry = at.entry((leg, b.row)).or_default();
            for e in events { if !entry.0.contains(&e) { entry.0.push(e); } }
            for l in lines { if !entry.1.contains(&l) { entry.1.push(l); } }
            entry.2 |= b.effects.contains(&Fx::Drop);
        }
        // Strokes, by construction between two anchors of one drawn leg:
        // its dots, and for an arm the fork it leaves and the join it
        // reaches (drawn as the slanted ends). Between two anchors the
        // stroke takes the model's state, split where the state changes;
        // a stretch before the first anchor or after the last is left
        // undrawn and counted as a hole.
        let mut by_leg: BTreeMap<String, Vec<Interval<Permission>>> = BTreeMap::new();
        for (leg, intervals) in &place.legs {
            by_leg.entry(drawn_leg(leg)).or_default().extend(intervals.iter().cloned());
        }
        let regions: Vec<(String, usize, usize)> = by_leg.keys().filter_map(|leg| {
            let (branch, _) = leg_arms(leg).pop()?;
            let parent = leg.rsplit_once('/').map_or(String::new(), |(p, _)| p.to_owned());
            let (Some(fork), Some(join)) = body.branches.get(&branch).copied()? else { return None };
            Some((parent, fork, join))
        }).collect();
        for (leg, mut intervals) in by_leg {
            intervals.sort_by_key(|iv| (iv.from, iv.to));
            let x = x_of(&leg);
            let arm = leg_arms(&leg).pop().and_then(|(branch, _)| body.branches.get(&branch).copied());
            let mut anchors: BTreeSet<usize> = at.keys().filter(|(l, _)| *l == leg).map(|(_, row)| *row).collect();
            if let Some((fork, join)) = arm {
                anchors.extend(fork);
                anchors.extend(join);
            }
            let state_at = |row: usize| intervals.iter().filter(|iv| iv.from <= row).max_by_key(|iv| (iv.from, iv.to)).map(|iv| &iv.state);
            let anchors: Vec<usize> = anchors.into_iter().collect();
            for pair in anchors.windows(2) {
                let (a, b) = (pair[0], pair[1]);
                // The parent leg doesn't run through an arm region of its own.
                if regions.iter().any(|(parent, fork, join)| *parent == leg && a >= *fork && b <= *join) { continue; }
                let mut cuts: Vec<usize> = vec![a];
                cuts.extend(intervals.iter().map(|iv| iv.from).filter(|&r| r > a && r < b));
                cuts.sort_unstable();
                cuts.dedup();
                cuts.push(b);
                for piece in cuts.windows(2) {
                    let (p, q) = (piece[0], piece[1]);
                    let Some(state) = state_at(p).filter(|st| has_value(st)) else { continue };
                    let (Some((r1, y1)), Some((r2, y2))) = (y_of(p), y_of(q)) else { continue };
                    if y2 <= y1 { continue; }
                    // An arm's ends at its fork and join are slanted back to
                    // the leg it leaves.
                    let parent_x = x_of(leg.rsplit_once('/').map_or("", |(p, _)| p));
                    let x1 = if arm.is_some_and(|(fork, _)| fork == Some(p)) { parent_x } else { x };
                    let x2 = if arm.is_some_and(|(_, join)| join == Some(q)) { parent_x } else { x };
                    bottom = bottom.max(y2);
                    let shown_state = state_of(rap, state);
                    let kind = if leg.is_empty() { rv_attrs::LINE } else { rv_attrs::BRANCH_LINE };
                    let rv = Rv::new(kind).state(&shown_state).var(rap.name()).rows(r1, r2).attrs();
                    let mut line = VerticalLineData {
                        line_class: String::new(), hash, x1, x2, y1, y2,
                        title: line_title(rap, state), opacity: 1.0, dasharray: "none".to_owned(),
                        rv: format!(" data-rv-leg=\"{leg}\"{rv}"),
                    };
                    append_line(&shown_state, &mut line, rap, data, output, registry);
                }
            }
        }
        let (owner_key, is_member) = if data.is_struct_group { (data.owner as i64, data.is_member) } else { (-1, false) };
        for ((leg, row), (mut events, mut lines, drop)) in at {
            let x = x_of(&leg) as i64;
            // A change the facts don't explain is only stated on a dot
            // that has nothing else to say.
            if events.len() > 1 {
                if let Some(i) = events.iter().position(|e| *e == "unexplained") {
                    events.remove(i);
                    let unexplained = format!("{}'s access changes here", styled_name_html(rap.name()));
                    lines.retain(|l| *l != unexplained);
                }
            }
            let Some((r, y)) = y_of(row) else { continue };
            bottom = bottom.max(y + 5);
            let title = merged_dot_title(&lines.into_iter().map(|l| (None, l)).collect::<Vec<_>>());
            let rv = Rv::new(rv_attrs::DOT).events(&events).var(rap.name()).row(r).drop(drop).attrs();
            let svg = if drop {
                let data = DropDotData { hash, dot_x: x, dot_y: y, title, p1x: x - 3, p1y: y - 1, p2x: x + 3, p2y: y - 1, p3x: x, p3y: y + 3 };
                registry.render("drop_dot_template", &WithRv { data: &data, rv }).unwrap()
            } else {
                let data = EventDotData { hash, dot_x: x, dot_y: y, title };
                registry.render("dot_template", &WithRv { data: &data, rv }).unwrap()
            };
            let entry = ensure_owner_entry(output, owner_key);
            let panel = if is_member { &mut entry.1 } else { &mut entry.0 };
            panel.dots.push_str(&svg);
        }
    }
    // Arrows: the model's, between two drawn columns of one function.
    for body in bodies {
        for arrow in &body.model.arrows {
            let (from, to, event, title) = match arrow {
                Arrow::Move { from, to, .. } => (from.clone(), to.clone(), "move", "Move"),
                Arrow::Copy { from, to, .. } => (from.clone(), to.clone(), "copy", "Copy"),
                Arrow::Borrow { lender, holder, kind, .. } =>
                    (lender.clone(), holder.clone(), if *kind == "mut" { "mutable_borrow" } else { "static_borrow" },
                        if *kind == "mut" { "Mutable borrow" } else { "Immutable borrow" }),
                Arrow::Release { holder: Some(holder), lender: Some(Lender::Column(l) | Lender::Deref(l)), .. } =>
                    (holder.clone(), l.clone(), "static_die", "Borrow ends"),
                _ => continue,
            };
            let (Some(from), Some(to)) = (shown(&from), shown(&to)) else { continue };
            let (Some(&(hash, x1)), Some(&(_, x2))) = (columns.get(&(body.fn_line, from.clone())), columns.get(&(body.fn_line, to.clone()))) else { continue };
            if (x1 - x2).abs() < 1.0 { continue; }
            let Some((r, y)) = y_of(arrow_row(arrow)) else { continue };
            let (y, dir) = (y as f64, if x2 > x1 { 1.0 } else { -1.0 });
            let (sx, ex) = (x1 + 5.0 * dir, x2 - 7.0 * dir);
            let head = format!("{},{} {},{} {},{}", ex, y - 4.0, ex, y + 4.0, x2 - 5.0 * dir, y);
            let rv = Rv::new(rv_attrs::ARROW).event(event).var(&from).to(&to).row(r).attrs();
            let tip = format!("{title} from {} to {}", styled_name_html(&from), styled_name_html(&to));
            let svg = format!(
                "        <g class=\"tooltip-trigger\" data-tooltip-text=\"{tip}\"{rv}>\n            <polyline class=\"arrow-shaft\" stroke-width=\"5px\" points=\"{sx} {y} {ex} {y} \" style=\"fill: none;\"/>\n            <polygon points=\"{head}\" class=\"arrow-head\"/>\n        </g>\n");
            let _ = hash;
            ensure_owner_entry(output, -1).0.arrows.push_str(&svg);
        }
    }
    bottom
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leg_labels_split_into_branch_and_arm() {
        assert_eq!(leg_arms(""), vec![]);
        assert_eq!(leg_arms("17.0/23.1"), vec![("17".to_owned(), 0), ("23".to_owned(), 1)]);
    }

    #[test]
    fn fact_names_read_as_written() {
        assert_eq!(shown("as_bytes()").as_deref(), Some("as_bytes"));
        assert_eq!(shown("*s").as_deref(), Some("s"));
        assert_eq!(shown("_0"), None);
        assert_eq!(shown("<operand>"), None);
    }

    #[test]
    fn only_values_in_use_are_stroked() {
        let p = |init, live| Permission { init, partial: false, shared: false, mutable: false, reference_live: live };
        assert!(has_value(&p("own", None)));
        assert!(has_value(&p("maybe", None)));
        assert!(!has_value(&p("moved", None)));
        assert!(!has_value(&p("own", Some(false))));
    }
}
