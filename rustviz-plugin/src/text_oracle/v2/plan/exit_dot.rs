//! Carry the identity of an early terminal into the independent verifier.
//! A line can contain more than one exit, logical place or body.
use super::*;
use crate::facts::draw_model::ExitKind;
use crate::svg_generator::svg_frontend::timeline_panel::single::contract::MarkHandle;

impl Plan<'_> {
    pub(super) fn exit_dot(
        &self,
        node: usize,
        n: roxmltree::Node<'_, '_>,
        extra: &marks::Extra<'_>,
    ) -> Option<ExitDot> {
        let events = n
            .attribute("data-rv-event")?
            .split_whitespace()
            .collect::<Vec<_>>();
        let copy = match events.as_slice() {
            ["exit_path_scope_end"] => false,
            ["duplicate", "exit_path_scope_end"] | ["exit_path_scope_end", "duplicate"] => true,
            _ => return None,
        };
        let token = n.attribute("data-rv-mark")?;
        let mark = MarkHandle::parse(token)?;
        if mark.token() != token || n.attribute("data-rv-kind")? != "dot" {
            return None;
        }
        let MarkHandle::Dot {
            body,
            hash,
            members,
            row,
            leg,
            ..
        } = mark
        else {
            return None;
        };
        let (owner, subjects) = extra.columns.get(&hash)?;
        let [place] = subjects.as_slice() else {
            return None;
        };
        if body != *owner
            || body != self.model.body_id.def_index()
            || n.attribute("data-hash")?.parse::<u64>().ok()? != hash
        {
            return None;
        }
        let sites = ids(n, "data-rv-site")?;
        if sites.is_empty() || sites.iter().any(|&(b, _)| b != body) {
            return None;
        }
        // Match the same boundary index *and* its site, even when
        // several model views contain this compiler place.
        let mut hits = BTreeMap::new();
        for model in self
            .model
            .places
            .values()
            .chain(self.model.places_by_local.values())
            .chain(self.model.places_by_locals.values())
        {
            for &(part, index) in &members {
                if part {
                    continue;
                }
                let Some(boundary) = model.boundaries.get(index) else {
                    continue;
                };
                let Some(route) = &boundary.route else {
                    continue;
                };
                if route.outlived || boundary.imaginary || boundary.unbound || boundary.row != row {
                    continue;
                }
                // The mark handle records the painted lane. A hidden
                // branch (notably ?) still has a semantic leg.
                let lane = crate::facts::draw_model::mark_lane(&model.plan.branches, boundary);
                if lane != leg {
                    continue;
                }
                for &(_, id) in &sites {
                    let site = SiteId(id);
                    if !boundary.sites.contains(&site) || subject(self.model, site) != Some(place) {
                        continue;
                    }
                    let Some(end) = self.exit_point(site) else {
                        continue;
                    };
                    for exit in &self.model.exit_points {
                        if route.kind != Some(exit.kind)
                            || route.written != Some(exit.written)
                            || exit.row != row
                            || exit.stopped_at_code
                        {
                            continue;
                        }
                        hits.insert((exit.id, id), (exit, end));
                    }
                }
            }
        }
        // A dot may combine two written exits. Every terminal must
        // have one interpretation, on this lane and for this place.
        let terminals: BTreeSet<_> = sites
            .iter()
            .filter_map(|&(_, id)| {
                matches!(
                    self.model.sites.get(SiteId(id)).origin,
                    SiteOrigin::Terminal { .. }
                )
                .then_some(id)
            })
            .collect();
        if !(1..=2).contains(&hits.len())
            || hits.len() != terminals.len()
            || hits.keys().map(|&(_, site)| site).collect::<BTreeSet<_>>() != terminals
        {
            return None;
        }
        let mut exits = Vec::new();
        for ((_, site), (exit, end)) in hits {
            exits.push(ExitDot {
                node,
                subject: place.clone(),
                anchor: end,
                copy,
                domain: self.domain(MarkRef::DotEffect(SiteId(site))),
                line: n.attribute("data-rv-line")?.parse().ok()?,
                hir: exit.hir?,
                kind: match exit.kind {
                    ExitKind::Return => ExitCause::Return,
                    ExitKind::Try => ExitCause::Question,
                    ExitKind::Break => ExitCause::Break,
                    ExitKind::Continue => ExitCause::Continue,
                    ExitKind::Diverge => ExitCause::DivergingCall,
                },
                own: exit.own.clone(),
                tail: exit.tail.clone(),
                departures: exit.departure.clone(),
                other: None,
            });
        }
        if exits.len() == 2
            && (exits[0].hir == exits[1].hir
                || exits[0].anchor == exits[1].anchor
                || exits[0].kind != exits[1].kind
                || !matches!(exits[0].kind, ExitCause::Question | ExitCause::Return))
        {
            return None;
        }
        let mut written = exits.into_iter();
        let mut head = written.next()?;
        head.other = written.next().map(Box::new);
        Some(head)
    }
}
