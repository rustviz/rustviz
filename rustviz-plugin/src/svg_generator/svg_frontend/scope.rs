//! Drop wording inputs for the single renderer. Identities and outcomes
//! come from MIR occurrences and drop elaboration, not the drawn state.

use std::collections::{BTreeMap, BTreeSet};

use rustc_middle::mir::{Body, Local, Location};
use rustc_middle::ty::{TyCtxt, TypeVisitableExt};

use crate::facts::schema::{BodyFacts, DropRoute, Ev, Fact, ScopeEnd, ScopeEnds};
use crate::facts::draw_model::ModelBoundary;

pub(crate) struct DropFacts {
    ends: ScopeEnds,
    facts: Vec<(usize, Ev)>,
    generic: BTreeSet<Local>,
    moves: BTreeMap<(Local, String, Location), (usize, String)>,
    named_columns: BTreeSet<(Local, String)>,
    /// The bindings that share a display name (`same_name_bindings`).
    same_names: BTreeMap<String, Vec<(Local, (usize, usize))>>,
    exit_positions: BTreeMap<crate::facts::Occurrence, (usize, usize)>,
    pub(super) scope_notes: Vec<(Local, String, ScopeEnd)>,
}

impl DropFacts {
    pub(crate) fn new<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, facts: &BodyFacts) -> Self {
        let mut moves: BTreeMap<_, Vec<_>> = BTreeMap::new();
        for row in &facts.rows {
            for ev in &row.facts {
                if let (Some(local), Fact::Move { path, to, .. }) = (ev.place_local, &ev.fact) {
                    let sites = moves.entry((local, path.clone())).or_default();
                    let site = (ev.occurrence.at, row.line, to.clone());
                    if !sites.contains(&site) { sites.push(site); }
                }
            }
        }
        let dominators = body.basic_blocks.dominators();
        let mut known_moves = BTreeMap::new();
        for ((local, name), sites) in moves {
            let [(moved_at, row, to)] = sites.as_slice() else { continue };
            // (D19: an operand an overloaded operator takes by value moves
            // into the expression as written, not into its trait method.)
            // (D17: moved in as a method call's receiver, into that call
            // as written: `shoes.into_iter()`.)
            let receiver_call = || crate::facts::draw_model::written_callee_at(tcx, body, *moved_at)
                .filter(|w| w.strip_prefix(name.as_str()).and_then(|m| m.strip_prefix('.'))
                    .is_some_and(|m| !m.is_empty() && m.chars().all(|c| c.is_alphanumeric() || c == '_')))
                .filter(|w| to.strip_suffix("()").is_some_and(|callee| w.rsplit('.').next() == callee.rsplit("::").next()))
                .map(|w| format!("`{w}()`"));
            let to = crate::facts::draw_model::operator_consumer_at(tcx, body, *moved_at, to).map(|e| format!("`{e}`"))
                .or_else(receiver_call).unwrap_or_else(|| to.clone());
            for at in facts.rows.iter().flat_map(|r| &r.facts).flat_map(|e|
                [Some(e.occurrence.at), e.occurrence.exit, e.occurrence.successor].into_iter().flatten()) {
                if dominators.is_reachable(moved_at.block) && dominators.is_reachable(at.block) && dominators.dominates(moved_at.block, at.block)
                    && (moved_at.block != at.block || moved_at.statement_index <= at.statement_index) {
                    known_moves.insert((local, name.clone(), at), (*row, to.clone()));
                }
            }
        }
        Self {
            ends: facts.scope_ends.clone(),
            facts: facts.rows.iter().flat_map(|r| r.facts.iter()
                .filter(|ev| ev.drop_route != DropRoute::Unwind && matches!(ev.fact, Fact::Drop { .. } | Fact::TempDrop { .. }))
                .map(move |ev| (r.line, ev.clone()))).collect(),
            generic: body.local_decls.iter_enumerated().filter_map(|(l, d)| {
                let ty = tcx.erase_and_anonymize_regions(d.ty);
                ty.has_non_region_param().then_some(l)
            }).collect(),
            moves: known_moves,
            named_columns: facts.columns.iter().filter(|c| c.needs_drop).map(|c| (c.local, c.name.clone())).collect(),
            same_names: crate::facts::draw_model::same_name_bindings(tcx, body, facts),
            exit_positions: facts.rows.iter().flat_map(|r| &r.facts).filter_map(|ev| {
                let at = ev.occurrence.exit?;
                let span = body.source_info(at).span.source_callsite();
                let pos = tcx.sess.source_map().lookup_char_pos(span.lo());
                Some((ev.occurrence, (pos.line, pos.col.0 + 1)))
            }).collect(),
            scope_notes: facts.columns.iter().flat_map(|c| facts.scope_ends.for_place(c.local, &c.name).iter()
                .filter(|end| end.effect.runs() && !end.optional_unwind && end.input().is_some())
                .map(move |end| (c.local, c.name.clone(), end.clone()))).collect(),
        }
    }

    pub(super) fn generic(&self, local: Option<Local>) -> bool {
        local.is_some_and(|l| self.generic.contains(&l))
    }

    pub(super) fn exit_position_of(&self, occurrence: crate::facts::Occurrence) -> Option<(usize, usize)> {
        self.exit_positions.get(&occurrence).copied()
    }

    /// Only name a destination when this place has one move site. Multiple
    /// reaching moves need path provenance; the shorter explanation stays true.
    pub(super) fn moved(&self, local: Option<Local>, name: &str, at: Option<Location>, source_to_panel: &BTreeMap<usize, usize>) -> String {
        self.moved_site(local, name, at, source_to_panel).unwrap_or_else(|| ": its value was moved out earlier".to_owned())
    }

    /// `moved`, when the place's one move site is known.
    pub(super) fn moved_site(&self, local: Option<Local>, name: &str, at: Option<Location>, source_to_panel: &BTreeMap<usize, usize>) -> Option<String> {
        use crate::svg_generator::hover_messages::styled_name_html;
        let (row, to) = local.zip(at).and_then(|(l, at)| self.moves.get(&(l, name.to_owned(), at)))?;
        let line = source_to_panel.get(row).map(|row| format!(" at L{row}")).unwrap_or_default();
        let reason = if to == "<return>" {
            format!("its value was moved to the caller{line}")
        } else if let Some(expression) = crate::facts::draw_model::operator_written(to) {
            format!("its value was moved into {}{line}", styled_name_html(expression))
        } else if self.named_columns.iter().any(|(_, name)| name == to) || to.ends_with("()") {
            // (Into another binding of the same name: told apart.)
            let told = (crate::expr_visitor_utils::display_text(to) == crate::expr_visitor_utils::display_text(name))
                .then(|| crate::facts::draw_model::told_apart_at(&self.same_names, to, None, &local.into_iter().collect())).flatten();
            match told {
                Some(declared) => format!("its value was moved to {} (declared {declared}){line}", styled_name_html(to)),
                None => format!("its value was moved to {}{line}", styled_name_html(to)),
            }
        } else {
            format!("its value was moved out{line}")
        };
        Some(format!(": {reason}"))
    }

    pub(super) fn end(&self, local: Option<Local>, name: &str, at: Option<Location>) -> Option<ScopeEnd> {
        let at = at?;
        let ends: Vec<_> = self.ends.for_place(local?, name).iter().filter(|end| {
            end.inputs.iter().any(|input| match input {
                crate::facts::schema::ScopeInput::Normal { effect, .. } => effect.at == at,
                crate::facts::schema::ScopeInput::Exit(point) => match point {
                    crate::facts::schema::SegmentPoint::Before(l) | crate::facts::schema::SegmentPoint::After(l) => *l == at,
                    crate::facts::schema::SegmentPoint::Edge { from, .. } => *from == at,
                },
                crate::facts::schema::ScopeInput::Unlocated => false,
            })
        }).collect();
        ScopeEnd::across(&ends)
    }

    pub(super) fn how(&self, local: Option<Local>, name: &str, boundary: &ModelBoundary) -> Option<&'static str> {
        let local = local?;
        let at = boundary.at?;
        let how: BTreeSet<_> = self.facts.iter().filter_map(|(_, ev)| {
            if ev.place_local != Some(local) || ![Some(ev.occurrence.at), ev.occurrence.exit, ev.occurrence.successor].contains(&Some(at)) { return None; }
            match &ev.fact { Fact::Drop { path, how, .. } if path == name => Some(*how), _ => None }
        }).collect();
        how.first().copied().filter(|_| how.len() == 1)
    }

}

pub(super) fn scope_text(name: &str, end: &ScopeEnd, generic: bool) -> String {
    use crate::facts::schema::ScopeDrop;
    use crate::svg_generator::hover_messages::styled_name_html;
    let n = styled_name_html(name);
    let mut text = match end.effect {
        ScopeDrop::Whole => format!("{n}'s value is dropped here"),
        ScopeDrop::Remaining => format!("The initialized parts remaining in {n} are dropped here"),
        _ => format!("Any initialized value still held by {n} is dropped here"),
    };
    if generic { text.push_str(" if its concrete type needs drop"); }
    if end.box_has_allocation { text.push_str("; any Box allocation it still owns is freed"); }
    text.push('.');
    text
}

/// A scope input and an effect occurrence (an `EffectId`'s, task A)
/// describe the same compiler occurrence. Sharing a source row is
/// insufficient (two exits may be on that row).
pub(super) fn same_occurrence_at(end: &ScopeEnd, occurrence: &crate::facts::Occurrence) -> bool {
    use crate::facts::schema::{ScopeInput, SegmentPoint};
    end.inputs.iter().any(|input| match input {
        ScopeInput::Normal { effect, .. } => occurrence.exit.is_none() && effect.at == occurrence.at,
        ScopeInput::Exit(SegmentPoint::Before(at) | SegmentPoint::After(at)) => occurrence.exit == Some(*at),
        ScopeInput::Exit(SegmentPoint::Edge { from, to }) => occurrence.exit == Some(*from) && occurrence.successor == Some(*to),
        ScopeInput::Unlocated => false,
    })
}

/// Wording for one model drop; its type and route belong to the projected
/// value, never to the column that carries the explanation.
pub(super) fn drop_text(drop: &crate::facts::draw_model::DropRecord) -> String {
    use crate::svg_generator::hover_messages::styled_name_html;
    let n = styled_name_html(&drop.label);
    let value = if drop.at_reassign { format!("the previous value of {n}") } else { n };
    let mut text = match drop.how {
        "nothing_to_drop" => return String::new(),
        "drops_rest" => format!("The initialized parts remaining in {value} are dropped here"),
        "drops_if_init" => format!("Any initialized parts still held in {value} are dropped here"),
        _ if drop.temporary => format!("{value} is dropped here"),
        _ => format!("The value held in {value} is dropped here"),
    };
    if drop.generic { text.push_str(" if its concrete type needs drop"); }
    if drop.flag && drop.how == "drops_if_init" { text.push_str(" (a runtime drop flag decides)"); }
    if drop.frees_box { text.push_str("; any Box allocation it still owns is freed"); }
    text.push('.');
    if drop.extended { text.push_str(" A let binding extended this temporary's lifetime beyond its statement."); }
    if drop.route == DropRoute::Unwind {
        let mut chars = text.chars();
        let text = chars.next().map_or_else(String::new, |c| c.to_lowercase().chain(chars).collect());
        format!("If this operation unwinds and cleanup completes, {text} Execution does not continue along the normal path.")
    } else { text }
}
