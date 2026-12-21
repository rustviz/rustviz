//! A proved change applies to the complete stroke. Keep every point and
//! hit target in place. Reuse the usual unavailable or available brush.
use super::*;
use crate::facts::availability::Init;
use crate::svg_generator::svg_frontend::timeline_panel::single::contract::MarkHandle;
use roxmltree::Node;

#[derive(Default)]
pub(in super::super) struct Paint {
    edits: BTreeMap<usize, (usize, String)>,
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
        let replacement = format!("{prefix}:branch_line:{new}{suffix}");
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
        p.init = if moved { Init::Partly } else { Init::Own };
        p.partial = moved;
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
                if !n.has_tag_name("line")
                    || !matches!(part, "side1" | "side2" | "bevel1" | "bevel2")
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
        if !["", "side1", "side2"].iter().all(|p| parts.contains(p))
            || parts.contains("bevel1") != parts.contains("bevel2")
        {
            return None;
        }
        if old != new {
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
