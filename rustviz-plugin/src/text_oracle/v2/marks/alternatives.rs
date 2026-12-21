//! A proved change applies to the complete stroke. Keep every point and
//! hit target in place. Reuse the usual unavailable or available brush.
use super::*;
use crate::facts::availability::Init;
use crate::svg_generator::svg_frontend::timeline_panel::single::contract::MarkHandle;
use roxmltree::Node;

#[derive(Default)]
pub(in super::super) struct Paint {
    pub(in super::super) fields: BTreeMap<usize, verify::FieldWrite>,
    edits: BTreeMap<usize, (usize, String)>,
    renamed: BTreeSet<String>,
}

impl Paint {
    // Collect the sides, optional bevels and the polygon together. Only
    // commit if their registered endpoints and their original paint agree.
    pub(in super::super) fn prepare(
        &mut self,
        nodes: &[Node<'_, '_>],
        center: Node<'_, '_>,
        moved: bool,
    ) -> Option<()> {
        self.update(nodes, center, if moved { Init::Partly } else { Init::Own })
    }

    pub(in super::super) fn possible_move(
        &mut self,
        nodes: &[Node<'_, '_>],
        center: Node<'_, '_>,
        partial: bool,
    ) -> Option<()> {
        self.update(
            nodes,
            center,
            if partial { Init::Partly } else { Init::Maybe },
        )
    }

    fn update(&mut self, nodes: &[Node<'_, '_>], center: Node<'_, '_>, init: Init) -> Option<()> {
        let moved = init != Init::Own;
        let full = ("full_privilege", "stroke-dasharray: none;");
        let partly = ("full_privilege_uninit", "stroke-dasharray: 4 4;");
        // Reversing the inner arms can leave the right brush but a
        // neutral caption. Validate that stroke without repainting it.
        let (old, before) = match center.attribute("data-rv-state")? {
            "full_privilege" if moved => full,
            "full_privilege_uninit" => partly,
            _ => return None,
        };
        let (new, after) = if moved { partly } else { full };
        let id = center.attribute("data-rv-id")?;
        let (prefix, state) = id.rsplit_once(":branch_line:")?;
        let suffix = state.strip_prefix(old)?;
        if !(suffix.is_empty() || suffix.strip_prefix('#')?.parse::<usize>().is_ok()) {
            return None;
        }
        let mut replacement = format!("{prefix}:branch_line:{new}{suffix}");
        // Two distinct arms can span the same rows. A converted piece
        // cannot take the identifier of a sibling already using this
        // brush, or one allocated to another piece of this entry.
        if init != Init::Own && old != new {
            let mut next = 2;
            while self.renamed.contains(&replacement)
                || nodes
                    .iter()
                    .any(|q| q.attribute("data-rv-id") == Some(&replacement))
            {
                replacement = format!("{prefix}:branch_line:{new}#{next}");
                next += 1;
            }
        }
        let mut handle = MarkHandle::parse(center.attribute("data-rv-mark")?)?;
        let MarkHandle::Stroke {
            state: Some(ref mut p),
            inactive: None,
            ..
        } = handle
        else {
            return None;
        };
        if !matches!(p.init, Init::Own | Init::Partly)
            || p.mutable
            || p.shared
            || p.reserved
            || p.reference_live.is_some()
        {
            return None;
        }
        p.init = init;
        p.partial = init == Init::Partly;
        let token = handle.token();
        let mut edits = Vec::new();
        let mut parts = BTreeSet::new();
        for n in nodes {
            let Some(target) = n.attribute("data-rv-id") else {
                continue;
            };
            let (base, part) = target.rsplit_once('/').unwrap_or((target, ""));
            if base != id && base == replacement {
                return None;
            }
            if base != id {
                continue;
            }
            if !parts.insert(part)
                || [
                    "data-rv-mark",
                    "data-hash",
                    "data-rv-kind",
                    "data-rv-line",
                    "data-rv-line-end",
                    "data-rv-from-site",
                    "data-rv-to-site",
                    "data-rv-rule",
                    "data-rv-var",
                ]
                .iter()
                .any(|&a| n.attribute(a) != center.attribute(a))
                || (!part.starts_with("bevel") || n.has_attribute("data-rv-leg"))
                    && n.attribute("data-rv-leg") != center.attribute("data-rv-leg")
                || n.attribute("data-rv-state") != Some(old)
                || n.attribute("data-rv-part").unwrap_or("") != part
            {
                return None;
            }
            let mut attr = |name: &str, value: &str| {
                let range = n.attribute_node(name)?.range();
                if self.edits.contains_key(&range.start) {
                    return None;
                }
                edits.push((
                    range.start,
                    (range.end, format!("{name}=\"{}\"", escape(value))),
                ));
                Some(())
            };
            if part.is_empty() {
                if *n != center || !n.has_tag_name("polygon") {
                    return None;
                }
            } else {
                let solid = part == "line"
                    && init == Init::Maybe
                    && n.attribute("class") == Some("solid tooltip-trigger");
                if !n.has_tag_name("line")
                    || !(solid || matches!(part, "side1" | "side2" | "bevel1" | "bevel2"))
                    || n.attribute("style") != Some(before)
                {
                    return None;
                }
                attr("style", after)?;
            }
            attr("data-rv-state", new)?;
            attr(
                "data-rv-id",
                &format!("{replacement}{}", &target[id.len()..]),
            )?;
            attr("data-rv-mark", &token)?;
        }
        if parts.contains("line") {
            if parts.len() != 2 || !parts.contains("") {
                return None;
            }
        } else if !["", "side1", "side2"].iter().all(|p| parts.contains(p))
            || parts.contains("bevel1") != parts.contains("bevel2")
        {
            return None;
        }
        if old != new {
            self.renamed.insert(replacement);
            self.edits.extend(edits);
        } else if center.attribute("data-rv-mark")? != token {
            return None;
        }
        Some(())
    }

    pub(super) fn changes(self) -> Vec<(std::ops::Range<usize>, String)> {
        self.edits
            .into_iter()
            .map(|(start, (end, value))| (start..end, value))
            .collect()
    }
}

impl Extra<'_> {
    // Called only after a proof of a missing member on the complete
    // interval. Validate the column independently of the displayed name.
    pub(in super::super) fn partial_owner(
        &mut self,
        nodes: &[Node<'_, '_>],
        n: Node<'_, '_>,
        owner: u32,
        place: &PlaceId,
    ) -> Option<()> {
        let token = n.attribute("data-rv-mark")?;
        let handle = MarkHandle::parse(token)?;
        if handle.token() != token
            || n.has_attribute("data-rv-part")
            || n.attribute("data-rv-state")? != "full_privilege"
            || !place.projection.is_empty()
        {
            return None;
        }
        let MarkHandle::Stroke {
            body,
            hash,
            row,
            end,
            leg,
            state: Some(permission),
            inactive: None,
        } = handle
        else {
            return None;
        };
        let (registered, subjects) = self.columns.get(&hash)?;
        let kind = n.attribute("data-rv-kind")?;
        if body != owner
            || *registered != body
            || !subjects.contains(place)
            || permission.init != Init::Partly
            || !permission.partial
            || permission.mutable
            || permission.shared
            || permission.reserved
            || permission.reference_live.is_some()
            || leg.0.is_empty() != (kind == "line")
            || self.rows.get(&row)?.0 != n.attribute("data-rv-line")?.parse::<usize>().ok()?
            || self.rows.get(&end)?.0 != n.attribute("data-rv-line-end")?.parse::<usize>().ok()?
            || end <= row
        {
            return None;
        }
        if kind == "branch_line" {
            return self.alternatives.prepare(nodes, n, true);
        }
        if kind != "line" {
            return None;
        }
        let id = n.attribute("data-rv-id")?;
        let (stem, suffix) = id.rsplit_once(":line:full_privilege")?;
        if !suffix.is_empty() && suffix.strip_prefix('#')?.parse::<usize>().ok()? < 2 {
            return None;
        }
        let new = format!("{stem}:line:full_privilege_uninit{suffix}");
        if nodes
            .iter()
            .any(|q| q.attribute("data-rv-id") == Some(new.as_str()))
        {
            return None;
        }
        let [a, b] = loans::sides(n, hash)?;
        let style = a.attribute("style")?;
        if b.attribute("style") != Some(style)
            || style.matches("stroke-dasharray: none;").count() != 1
        {
            return None;
        }
        let painted = style.replace("stroke-dasharray: none;", "stroke-dasharray: 4 4;");
        let mut edits = vec![];
        for (target, key, value) in [
            (n, "data-rv-state", "full_privilege_uninit"),
            (n, "data-rv-id", new.as_str()),
            (a, "style", painted.as_str()),
            (b, "style", painted.as_str()),
        ] {
            let range = target.attribute_node(key)?.range();
            if self.alternatives.edits.contains_key(&range.start) {
                return None;
            }
            edits.push((
                range.start,
                (range.end, format!(r#"{key}="{}""#, escape(value))),
            ));
        }
        self.alternatives.edits.extend(edits);
        Some(())
    }
}
