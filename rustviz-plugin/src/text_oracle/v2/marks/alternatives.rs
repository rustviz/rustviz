//! A proved change applies to the complete stroke. Keep every point and
//! hit target in place. Reuse the usual unavailable or available brush.
use super::*;
use crate::facts::availability::Init;
use crate::svg_generator::svg_frontend::timeline_panel::single::contract::MarkHandle;
use roxmltree::Node;
use rustc_middle::mir::Local;

#[derive(Default)]
pub(in super::super) struct Paint {
    pub(in super::super) unwind_owners: BTreeSet<usize>,
    pub(super) freed_boxes: BTreeSet<usize>,
    pub(super) empty_forks:BTreeSet<usize>,
    pub(in super::super) fields: BTreeMap<usize, verify::FieldWrite>,
    pub(in super::super) mutable: BTreeMap<usize, Option<i64>>,
    /// Lanes beside rows their path does not run: lent mutably there
    /// (`true`), or free to change.
    pub(in super::super) grey: BTreeMap<usize, bool>,
    pub(in super::super) parents: BTreeSet<usize>,
    pub(super) side_hits: BTreeSet<usize>,
    initializers: BTreeMap<(u32, Local), Initializer>,
    edits: BTreeMap<usize, (usize, String)>,
    renamed: BTreeSet<String>,
}

struct Initializer {
    first: usize,
    last: usize,
    finish: usize,
    closure: bool,
}

impl Paint {
    pub(in super::super) fn waiting(&self, def: u32, local: Local, row: usize) -> bool {
        self.initializers.get(&(def, local)).is_some_and(|s| row < s.last)
    }

    pub(in super::super) fn initializer(
        &mut self,
        binding: (u32, Local),
        (first, last): (usize, usize),
        finish: usize,
        closure: bool,
    ) {
        self.initializers.insert(
            binding,
            Initializer {
                first,
                last,
                finish,
                closure,
            },
        );
    }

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
        let waiting = init == Init::Unassigned;
        let full = ("full_privilege", "stroke-dasharray: none;");
        let partly = ("full_privilege_uninit", "stroke-dasharray: 4 4;");
        // Reversing the inner arms can leave the right brush but a
        // neutral caption. Validate that stroke without repainting it.
        let (old, before) = match center.attribute("data-rv-state")? {
            "full_privilege" if moved => full,
            "partial_privilege" if waiting => ("partial_privilege", full.1),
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
            || p.reference_live.is_some() && !waiting
        {
            return None;
        }
        let partial = p.init == Init::Partly && p.partial;
        // A staged store is initialized in MIR. Keep its exact
        // permission token. The brush describes source availability.
        if !waiting && !(partial && init==Init::Own) {
            p.init = init;
            p.partial = init == Init::Partly;
        }
        let token = handle.token();
        let mut edits = Vec::new();
        let mut sides = Vec::new();
        let mut parts = BTreeSet::new();
        for (index, n) in nodes.iter().enumerate() {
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
                    && (init == Init::Maybe || waiting || partial && init == Init::Partly)
                    && n.attribute("class") == Some("solid tooltip-trigger");
                if !n.has_tag_name("line")
                    || !(solid || matches!(part, "side1" | "side2" | "bevel1" | "bevel2"))
                    || n.attribute("style") != Some(before)
                {
                    return None;
                }
                if partial && init == Init::Partly && part.starts_with("side") {
                    sides.push(index);
                }
                attr("style", after)?;
            }
            attr("data-rv-state", new)?;
            attr(
                "data-rv-id",
                &format!("{replacement}{}", &target[id.len()..]),
            )?;
            if !waiting {
                attr("data-rv-mark", &token)?;
            }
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
            self.side_hits.extend(sides);
        } else if center.attribute("data-rv-mark")? != token {
            return None;
        }
        Some(())
    }

    pub(super) fn staged(&mut self, nodes: &[Node<'_, '_>], columns: &Columns, rows: &Rows) {
        if self.initializers.is_empty() {
            return;
        }
        for &n in nodes {
            if n.has_attribute("data-rv-part")
                || !matches!(n.attribute("data-rv-kind"), Some("line" | "branch_line"))
                || !matches!(
                    n.attribute("data-rv-state"),
                    Some("full_privilege" | "partial_privilege")
                )
            {
                continue;
            }
            self.waiting_line(nodes, n, columns, rows);
        }
    }

    // The table distinguishes Partly from Own. A conditional
    // payload move need not remove access to an ordinary sibling.
    // Keep the exact Partly permission when restoring the rails.
    fn restored_field(&mut self,nodes:&[Node<'_, '_>],index:usize,hash:u64)->Option<()> {
        let n=nodes[index];
        if n.attribute("data-rv-kind")?=="branch_line" {
            return self.update(nodes,n,Init::Own)
        }
        let current=n.attribute_node("data-rv-id")?;
        let state=n.attribute_node("data-rv-state")?;
        let (stem,suffix)=current.value().rsplit_once(":line:full_privilege_uninit")?;
        if !(suffix.is_empty() || suffix.strip_prefix('#')?.parse::<usize>().is_ok()) {
            return None;
        }
        let mut next=format!("{stem}:line:full_privilege{suffix}");
        let mut i=2;
        while self.renamed.contains(&next) || nodes.iter().any(|v|
            v.attribute("data-rv-id")==Some(&next)) {
            next=format!("{stem}:line:full_privilege#{i}");
            i+=1;
        }
        let mut edits=vec![
            (state.range(),r#"data-rv-state="full_privilege""#.to_owned()),
            (current.range(),format!(r#"data-rv-id="{}""#,escape(&next))),
        ];
        if n.has_tag_name("g") {
            let mut lines=Vec::new();
            let mut poly=false;
            for v in n.children().filter(|v|v.is_element()) {
                if v.attribute("data-hash")?.parse::<u64>().ok()?!=hash ||
                    v.has_attribute("transform") || v.has_attribute("data-rv-id") {return None}
                if v.has_tag_name("polygon") && !poly {poly=true; continue}
                if !v.has_tag_name("line") || v.attribute("class")?!="hollow" {return None}
                let style=v.attribute_node("style")?;
                if style.value()!="stroke-opacity: 1.0; stroke-dasharray: 4 4;" {return None}
                lines.push(v);
                edits.push((style.range(),r#"style="stroke-opacity: 1.0; stroke-dasharray: none;""#.to_owned()));
            }
            if lines.len()!=2 || !poly {return None}
        } else {
            if !n.has_tag_name("line") || n.attribute("class")?!="solid tooltip-trigger"
                || n.attribute("style")?!="opacity: 1.0; stroke-dasharray: 4 4;"
                || n.attribute("x1")?!=n.attribute("x2")? {return None}
            self.parents.insert(index);
        }
        self.renamed.insert(next);
        self.edits.extend(edits.into_iter().map(|(r,text)|(r.start,(r.end,text))));
        Some(())
    }


    pub(in super::super) fn owner(
        &mut self, nodes:&[Node<'_, '_>], index:usize, hash:u64, sibling:bool
    ) -> Option<()> {
        let n=nodes[index];
        let state=n.attribute_node("data-rv-state")?;
        if self.edits.contains_key(&state.range().start) { return None }
        if sibling && state.value()=="full_privilege_uninit" {
            return self.restored_field(nodes,index,hash)
        }
        if state.value()!="full_privilege" {
            return None;
        }
        if sibling {
            self.parents.insert(index);
            return Some(())
        }
        if n.attribute("data-rv-kind")?=="line" {
            return self.waiting_group(nodes,n,hash,true)
        }
        self.update(nodes,n,Init::Partly)
    }

    fn waiting_line(
        &mut self,
        nodes: &[Node<'_, '_>],
        n: Node<'_, '_>,
        columns: &Columns,
        rows: &Rows,
    ) -> Option<()> {
        let token = n.attribute("data-rv-mark")?;
        let h = MarkHandle::parse(token)?;
        if h.token() != token {
            return None;
        }
        let MarkHandle::Stroke {
            body,
            hash,
            row,
            end,
            leg,
            state: Some(p),
            inactive: None,
        } = h
        else {
            return None;
        };
        let (owner, places) = columns.get(&hash)?;
        let id = places.first()?;
        let &Initializer {
            first,
            last,
            finish,
            closure,
        } = self.initializers.get(&(body, id.local))?;
        let &(from, top) = rows.get(&row)?;
        let &(to, bottom) = rows.get(&end)?;
        if *owner != body
            || !places.iter().all(|q| q.local == id.local)
            || p.init != Init::Own
            || p.partial
            || p.mutable
            || p.shared
            || p.reserved
            || from < first
            || from >= to
            || from >= last
            || n.attribute("data-rv-line")?.parse::<usize>().ok()? != from
            || n.attribute("data-rv-line-end")?.parse::<usize>().ok()? != to
            || leg.0.is_empty() != (n.attribute("data-rv-kind")? == "line")
        {
            return None;
        }
        if to > last {
            let &(bound, y) = rows.get(&finish)?;
            if !closure
                || bound != last
                || !id.projection.is_empty()
                || !leg.0.is_empty()
                || !places.iter().all(|q| q == id)
                || p.reference_live.is_some()
            {
                return None;
            }
            // Rows store text baselines. Timeline centres are 5px above.
            return self.crossing(n, hash, top - 5, y - 5, bottom - 5);
        }
        if leg.0.is_empty() {
            self.waiting_group(nodes, n, hash, true)
        } else {
            if n.attribute("data-hash")?.parse::<u64>().ok()? != hash {
                return None;
            }
            self.update(nodes, n, Init::Unassigned)
        }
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
        self.alternatives.waiting_group(nodes, n, hash, false)
    }
}

impl Paint {
    fn tracks<'a, 'i>(n: Node<'a, 'i>, hash: u64) -> Option<Vec<Node<'a, 'i>>> {
        if n.has_tag_name("line") {
            if !matches!(
                n.attribute("class"),
                Some("solid" | "solid tooltip-trigger")
            ) || n.has_attribute("transform")
                || n.first_element_child().is_some()
                || n.attribute("data-hash")?.parse::<u64>().ok()? != hash
            {
                return None;
            }
            Some(vec![n])
        } else {
            Some(Vec::from(loans::joined_sides(n, hash)?))
        }
    }

    // Keep a single hit area across a closure definition. Use one
    // nonrepeating dash list up to the HIR end, then uninterrupted ink.
    fn crossing(
        &mut self,
        n: Node<'_, '_>,
        hash: u64,
        top: i64,
        y: i64,
        bottom: i64,
    ) -> Option<()> {
        if !(top < y && y < bottom) || n.attribute("data-rv-state")? != "full_privilege" {
            return None;
        }
        let (waiting, live) = (y - top, bottom - y);
        let mut dash = "4 4 ".repeat((waiting / 8) as usize);
        let tail = waiting % 8;
        if tail > 0 {
            write!(dash, "{} {} ", tail.min(4), (tail - 4).max(0)).ok()?;
        }
        write!(dash, "{live} 0").ok()?;
        let mut updates = Vec::new();
        for line in Self::tracks(n, hash)? {
            let val = |k| line.attribute(k)?.parse::<f64>().ok();
            if val("y1")? != top as f64 || val("y2")? != bottom as f64 || val("x1")? != val("x2")? {
                return None;
            }
            let attr = line.attribute_node("style")?;
            let old = attr.value();
            if old.matches("stroke-dasharray: none;").count() != 1
                || self.edits.contains_key(&attr.range().start)
            {
                return None;
            }
            let style = old.replace(
                "stroke-dasharray: none;",
                &format!("stroke-dasharray: {dash};"),
            );
            updates.push((
                attr.range().start,
                (attr.range().end, format!(r#"style="{}""#, escape(&style))),
            ));
        }
        self.edits.extend(updates);
        Some(())
    }

    fn waiting_group(
        &mut self,
        nodes: &[Node<'_, '_>],
        n: Node<'_, '_>,
        hash: u64,
        pending: bool,
    ) -> Option<()> {
        let id = n.attribute("data-rv-id")?;
        let state = n.attribute("data-rv-state")?;
        let (stem, suffix) = id.rsplit_once(&format!(":line:{state}"))?;
        if !suffix.is_empty() && suffix.strip_prefix('#')?.parse::<usize>().ok()? < 2 {
            return None;
        }
        let mut new = format!("{stem}:line:full_privilege_uninit{suffix}");
        let mut next = 2;
        while self.renamed.contains(&new)
            || nodes
                .iter()
                .any(|q| q.attribute("data-rv-id") == Some(new.as_str()))
        {
            if !pending {
                return None;
            }
            new = format!("{stem}:line:full_privilege_uninit#{next}");
            next += 1;
        }
        let tracks = if pending {
            Self::tracks(n, hash)?
        } else {
            Vec::from(loans::sides(n, hash)?)
        };
        let style = tracks.first()?.attribute("style")?;
        if !tracks.iter().all(|q| q.attribute("style") == Some(style))
            || style.matches("stroke-dasharray: none;").count() != 1
        {
            return None;
        }
        let painted = style.replace("stroke-dasharray: none;", "stroke-dasharray: 4 4;");
        let mut edits = vec![];
        for (target, key, value) in [
            (n, "data-rv-state", "full_privilege_uninit"),
            (n, "data-rv-id", new.as_str()),
        ]
        .into_iter()
        .chain(tracks.into_iter().map(|t| (t, "style", painted.as_str())))
        {
            let range = target.attribute_node(key)?.range();
            if self.edits.contains_key(&range.start) {
                return None;
            }
            edits.push((
                range.start,
                (range.end, format!(r#"{key}="{}""#, escape(value))),
            ));
        }
        self.renamed.insert(new);
        self.edits.extend(edits);
        Some(())
    }
}
