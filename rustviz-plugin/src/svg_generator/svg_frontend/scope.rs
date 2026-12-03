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

    pub(super) fn exit_position(&self, ev: &Ev) -> Option<(usize, usize)> {
        self.exit_position_of(ev.occurrence)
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
        } else if self.named_columns.iter().any(|(_, name)| name == to) || to.ends_with("()") {
            format!("its value was moved to {}{line}", styled_name_html(to))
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

    pub(super) fn temporaries(&self) -> impl Iterator<Item = (usize, &Ev)> {
        self.facts.iter().filter(|(_, ev)| matches!(ev.fact, Fact::TempDrop { .. })).map(|(r, ev)| (*r, ev))
    }

    pub(super) fn named(&self) -> impl Iterator<Item = (usize, Local, &str, &Ev)> {
        self.facts.iter().filter_map(|(row, ev)| {
            let Fact::Drop { path, how, early_exit, .. } = &ev.fact else { return None };
            let local = ev.place_local?;
            if *how == "nothing_to_drop" || !self.named_columns.contains(&(local, path.clone())) { return None; }
            // Refined scope inputs can prove an enum payload absent even
            // when a conservative drop fact still carries a drop flag.
            if self.end(Some(local), path, Some(ev.display_location)).is_some_and(|end| !end.effect.runs()) { return None; }
            Some((early_exit.unwrap_or(*row), local, path.as_str(), ev))
        })
    }
}

pub(super) fn named_text(name: &str, ev: &Ev, generic: bool) -> String {
    use crate::svg_generator::hover_messages::styled_name_html;
    let Fact::Drop { how, at_reassign, .. } = ev.fact else { unreachable!() };
    let n = styled_name_html(name);
    let value = if at_reassign { format!("the previous value of {n}") } else { n };
    let mut text = match how {
        "drops_rest" => format!("The initialized parts remaining in {value} are dropped here"),
        "drops_if_init" => format!("Any initialized parts still held in {value} are dropped here"),
        _ => format!("The value held in {value} is dropped here"),
    };
    if generic { text.push_str(" if its concrete type needs drop"); }
    text.push('.');
    text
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

/// A scope input and a drop fact describe the same compiler occurrence.
/// Sharing a source row is insufficient (two exits may be on that row).
pub(super) fn same_occurrence(end: &ScopeEnd, ev: &Ev) -> bool {
    matches_occurrence(end, ev.occurrence)
}

pub(super) fn matches_occurrence(end: &ScopeEnd, occurrence: crate::facts::Occurrence) -> bool {
    use crate::facts::schema::{ScopeInput, SegmentPoint};
    end.inputs.iter().any(|input| match input {
        ScopeInput::Normal { effect, .. } => occurrence.exit.is_none() && effect.at == occurrence.at,
        ScopeInput::Exit(SegmentPoint::Before(at) | SegmentPoint::After(at)) => occurrence.exit == Some(*at),
        ScopeInput::Exit(SegmentPoint::Edge { from, to }) => occurrence.exit == Some(*from) && occurrence.successor == Some(*to),
        ScopeInput::Unlocated => false,
    })
}

/// The outcome belongs to this MIR drop, including its projected place.
/// The expression is a label supplied by the fact layer, never parsed here.
pub(super) fn temporary_text(ev: &Ev, generic: bool) -> Option<String> {
    use crate::facts::schema::TempValue;
    use crate::svg_generator::hover_messages::styled_name_html;
    let Fact::TempDrop { what, place, remainder, extended, flag, .. } = &ev.fact else { return None };
    let subject = format!("the temporary created by {}", styled_name_html(what));
    let mut text = match remainder.value {
        TempValue::Empty => return None,
        TempValue::Whole if place.projection.is_empty() => format!("On this path, {subject} is dropped here"),
        TempValue::Whole => format!("On this path, an initialized part of {subject} is dropped here"),
        TempValue::Conditional => format!("On this path, {subject} is dropped here if it still holds a value{}", if *flag { " (a runtime drop flag decides)" } else { "" }),
        TempValue::Remaining => format!("On this path, the initialized parts remaining in {subject} are dropped here"),
    };
    if generic { text.push_str(", if the concrete type needs drop"); }
    text.push('.');
    if *extended { text.push_str(" A let binding extended this temporary's lifetime beyond its statement."); }
    Some(text)
}
