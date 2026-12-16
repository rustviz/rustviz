//! Space for verified changes and calls with no appropriate hit target.
//! Layout consumes sealed facts. Each added mark has a compiler body,
//! occurrence, subject and role before geometry is assigned. Only the
//! layout step sees the conversion to expanded panel coordinates.
use super::replay::escape;
use super::*;
use std::fmt::Write;
pub(crate) type Columns=BTreeMap<u64,(u32,Vec<PlaceId>)>;
pub(crate) type Rows = BTreeMap<usize, (usize, i64)>;
pub(super) struct Extra<'a> {
    pub rows: &'a Rows,
    pub first: usize,
    pub timeline: bool,
    items: Vec<Item>,
    slots: BTreeMap<(u32, usize, Location, String, String), usize>,
}
#[derive(Clone)]
struct Item {
    body: u32,
    at: Location,
    line: usize,
    y: i64,
    event: &'static str,
}
impl<'a> Extra<'a> {
    pub fn new(rows: &'a Rows, first: usize, panel: &str) -> Self {
        Self {
            rows,
            first,
            timeline: panel == "timeline",
            items: vec![],
            slots: BTreeMap::new(),
        }
    }
    pub fn reserve(
        &mut self,
        body: u32,
        at: Location,
        row: usize,
        role: &'static str,
        event: &'static str,
        label: String,
    ) -> Option<usize> {
        if !self.timeline {
            return None;
        }
        let &(line, y) = self.rows.get(&row)?;
        let key = (body, row, at, role.to_owned(), label.clone());
        let node = *self.slots.entry(key).or_insert_with(|| {
            let i = self.first + self.items.len();
            self.items.push(Item {
                body,
                at,
                line,
                y,
                event,
            });
            i
        });
        Some(node)
    }
    pub fn layout(
        self,
        xml: &str,
        doc: &roxmltree::Document<'_>,
        proofs: &mut [verify::Proven],
        registered:&Columns,
        tcx: TyCtxt<'_>,
        facts: &CrateFacts,
    ) -> Result<String, &'static str> {
        let root = doc.root_element();
        let width = root.attribute_node("width").ok_or("missing panel width")?;
        let start = width
            .value()
            .trim_end_matches("px")
            .parse::<i64>()
            .map_err(|_| "bad panel width")?;
        let nodes: Vec<_> = doc.descendants().filter(|n| n.is_element()).collect();
        // Physical coordinates come from actual columns, never from
        // matching the spelling of a local. Two bindings can share a name.
        let mut headers = BTreeMap::new();
        for n in &nodes {
            if n.attribute("data-rv-kind") != Some("header") {
                continue;
            }
            if let (Some(hash), Some(x), Some(label)) = (
                n.attribute("data-hash"),
                n.attribute("x"),
                n.attribute("data-rv-var"),
            ) {
                headers.insert(hash, (x, label));
            }
        }
        let mut columns = BTreeMap::<_, BTreeSet<_>>::new();
        let mut dots = BTreeMap::<_, Vec<_>>::new();
        // A folded exit site may list places from several columns.
        // Only registration maps a RAP hash to its compiler identities.
        // Never reverse a label, even if the spelling looks unique.
        for (&hash, &(body,ref places)) in registered {
            let key=hash.to_string();
            let Some((&hash,_))=headers.get_key_value(key.as_str()) else{continue};
            for q in places {columns.entry((body,q.clone())).or_default().insert(hash);}
        }
        let mut physical=BTreeMap::new();
        for (i,n) in nodes.iter().enumerate(){
            if n.attribute("data-rv-kind")!=Some("dot"){continue}
            let Some(hash)=n.attribute("data-hash") else{continue};
            let Some(&(body,_))=hash.parse().ok().and_then(|h|registered.get(&h)) else{continue};
            if let Some(line)=n.attribute("data-rv-line").and_then(|s|s.parse::<usize>().ok()) {
                dots.entry((body,hash,line)).or_default().push(i);
                if let Some(circle)=n.descendants().find(|c|c.is_element() && c.has_tag_name("circle")){
                    if let (Some(x),Some(y))=(circle.attribute("cx"),circle.attribute("cy").and_then(|v|v.parse::<i64>().ok())){
                        physical.insert((x,y),i);
                    }
                }
            }
        }
        let bodies: BTreeMap<_, _> = facts
            .bodies
            .iter()
            .map(|b| (b.def_id.index.as_u32(), b.def_id.expect_local()))
            .collect();
        // Lowering clones the body of a guard for each or-pattern
        // alternative. The local numbers differ but the original
        // binding, its debug declaration and pattern spans are one.
        // Guard aliases additionally carry rustc's exact target Local.
        for (&body,&id) in &bodies {
            use rustc_middle::mir::{BindingForm,LocalInfo,VarDebugInfoContents};
            let mir=&crate::portable::get_body_with_borrowck_facts(tcx,id).body;
            let mut aliases=BTreeMap::<_,BTreeSet<_>>::new();
            for info in &mir.var_debug_info {
                let VarDebugInfoContents::Place(p)=info.value else{continue};
                let Some(l)=p.as_local() else{continue};
                let LocalInfo::User(BindingForm::Var(v))=mir.local_decls[l].local_info() else{continue};
                let span=info.source_info.span;
                if span.is_dummy() || span.from_expansion() || v.pat_span.is_dummy() || v.pat_span.from_expansion(){continue}
                aliases.entry((span.lo(),span.hi(),v.pat_span.lo(),v.pat_span.hi(),info.name.to_string())).or_default().insert(l);
            }
            let mut extend=|original:rustc_middle::mir::Local, alias:rustc_middle::mir::Local|{
                let mut initial=Vec::new();
                for ((b,q),hashes) in &columns {
                    if *b==body && q.local==original {
                        let mut key=q.clone();
                        key.local=alias;
                        initial.push((key,hashes.clone()));
                    }
                }
                for (q,h) in initial{columns.entry((body,q)).or_default().extend(h);}
            };
            for group in aliases.values().filter(|g|g.len()>1) {
                for &l in group{for &other in group{if l!=other{extend(l,other);}}}
            }
            for (l,decl) in mir.local_decls.iter_enumerated(){
                if let LocalInfo::User(BindingForm::RefForGuard(actual))=decl.local_info(){
                    extend(*actual,l);
                }
            }
        }
        let mut new = String::new();
        let mut next = self.first;
        let mut assigned = BTreeMap::new();
        let mut temporary:Vec<(i64,BTreeMap<i64,u32>)>=vec![];
        for p in proofs {
            let old=nodes.get(p.node());
            let Item {body,at,line,y,event}=if let Some(n)=old {
                if n.attribute("data-rv-kind")!=Some("dot") || p.capture().is_some() ||
                    !matches!(p.fact(),Fact::WriteThrough{..}|Fact::Move{..}|Fact::Copy{..}|Fact::Output{..}|Fact::End{..}|Fact::CallerBoundary{..}|Fact::Activate{..}|Fact::Borrow{..}|Fact::Reserve{..}|Fact::Drop{..}){continue}
                let at=match p.domain().witness {MarkWitness::Point(c)=>c.at(),MarkWitness::Edge(a,_)=>a,_=>continue};
                let Some(line)=n.attribute("data-rv-line").and_then(|s|s.parse().ok()) else{continue};
                let Some(&(_,y))=self.rows.values().find(|(l,_)|*l==line) else{continue};
                Item{body:p.domain().body.def_index(),at,line,y,event:"change"}
            }else{self.items[p.node()-self.first].clone()};
            if old.is_none() && (p.domain().body.def_index() != body
                || !p.context().iter().any(|c| match c {
                    Cut::OnEdge(from, _) => *from == at,
                    _ => c.at() == at,
                }))
            {
                return Err("added mark outside occurrence");
            }
            let mut candidates = subjects(p.fact());
            let column_body = if let Some(capture)=p.capture(){
                candidates=vec![capture.column.clone()];
                capture.outer
            }else{body};
            let owner = |q: &PlaceId| {
                let mut place = q.clone();
                loop {
                    if let Some(hashes) = columns.get(&(column_body, place.clone())) {
                        if hashes.len() == 1 {
                            return hashes.first().copied();
                        }
                    }
                    place.projection.pop()?;
                }
            };
            if let Some(n)=old {
                let Some(primary)=candidates.first().and_then(owner) else{continue};
                if n.attribute("data-hash")==Some(primary){continue}
            }
            // If no participant has a column, look only at operands of
            // the verified operations. An unrelated dot on the same line
            // cannot serve as an anchor.
            if column_body==body && !candidates.iter().any(|q| owner(q).is_some()) {
                if let Some(&id) = bodies.get(&body) {
                    let bwf = crate::portable::get_body_with_borrowck_facts(tcx, id);
                    let mut related = Participants(tcx, &mut candidates);
                    for &point in std::iter::once(&at).chain(p.route()) {
                        let block = &bwf.body[point.block];
                        use rustc_middle::mir::visit::Visitor;
                        if let Some(stmt) = block.statements.get(point.statement_index) {
                            related.visit_statement(stmt, point)
                        } else {
                            related.visit_terminator(block.terminator(), point)
                        }
                    }
                }
            }
            let column = candidates.iter().find_map(owner);
            if let Some(indices) = column.and_then(|hash| dots.get(&(column_body, hash, line))) {
                // Prefer an existing mark for this very operation. At
                // shared dots the authorization remains per occurrence.
                let mut matching = indices.iter().copied().filter(|&i| {
                    nodes[i].attribute("data-rv-effect").is_some_and(|s| {
                        s.split_whitespace()
                            .any(|k| k.contains(&format!("@{at:?}")))
                    })
                });
                if let Some(index) = matching
                    .next()
                    .or_else(|| (indices.len() == 1).then_some(indices[0]))
                {
                    p.placed(index);
                    continue;
                }
            }
            let (x, label, hash) = if let Some((hash, (x, label))) =
                column.and_then(|h| headers.get(&h).map(|v| (h, *v)))
            {
                (
                    x.to_owned(),
                    escape(label),
                    format!(r#" data-hash="{hash}""#),
                )
            } else {
                // Distinct bodies cannot share an ordering witness.
                // A closure and its enclosing call may need simultaneous
                // temporary dots. Reserve another column only on collision.
                let slot=temporary.iter().position(|(_,m)| m.get(&y).is_none_or(|b|*b==body)).unwrap_or(temporary.len());
                if slot==temporary.len(){temporary.push((y,BTreeMap::new()))}
                temporary[slot].0=temporary[slot].0.min(y);
                temporary[slot].1.insert(y,body);
                (
                    (start + 62 + 126*slot as i64).to_string(),
                    "(temporary)".to_owned(),
                    format!(r#" data-rv-temporary="{slot}""#),
                )
            };
            let cy = y - 5;
            if let Some(&i)=physical.get(&(x.as_str(),cy)){
                p.placed(i);
                continue;
            }
            let index=*assigned.entry((column_body,x.clone(),cy)).or_insert_with(||{
                let id=format!("{label}@L{line}:dot:{event}#occ-{body}-{next}");
                writeln!(new,r#"<circle cx="{x}" cy="{cy}" r="5"{hash} class="tooltip-trigger" fill="var(--rv-code)" data-tooltip-text="" data-rv-id="{id}" data-rv-kind="dot" data-rv-event="{event}" data-rv-var="{label}" data-rv-line="{line}" data-underline="none"/>"#).unwrap();
                next+=1;
                next-1
            });
            p.placed(index);
        }
        let mut extended = xml.to_owned();
        for (slot,(first,_)) in temporary.iter().enumerate() {
            let x = start + 62 + 126*slot as i64;
            let y = (first - 30).max(14);
            writeln!(new,r#"<text data-rv-temporary="{slot}" x="{x}" y="{y}" class="label" text-anchor="middle" fill="var(--rv-code)" data-rv-kind="header" data-rv-id="hdr:(temporary)-{slot}" data-rv-var="(temporary)">(temporary)</text>"#).unwrap();
        }
        let end = xml.rfind("</svg>").ok_or("missing panel end")?;
        extended.insert_str(end, &new);
        if !temporary.is_empty() {
            extended.replace_range(width.range_value(), &format!("{}px", start + 126*temporary.len() as i64));
        }
        Ok(extended)
    }
}
struct Participants<'a, 'tcx>(TyCtxt<'tcx>, &'a mut Vec<PlaceId>);
impl<'tcx> rustc_middle::mir::visit::Visitor<'tcx> for Participants<'_, 'tcx> {
    fn visit_place(
        &mut self,
        p: &rustc_middle::mir::Place<'tcx>,
        ctx: rustc_middle::mir::visit::PlaceContext,
        _: Location,
    ) {
        if ctx.is_use() {
            self.1.push(PlaceId::new(self.0, *p))
        }
    }
}
fn subjects(f: &Fact) -> Vec<PlaceId> {
    use Fact::*;
    let mut out = vec![];
    match f {
        Consumed { source, .. }
        | Move { source, .. }
        | Copy { source, .. }
        | Output { source, .. } => out.push(source.id.clone()),
        Drop {
            decision: DropDecision::Alongside { other, .. },
            place,
            ..
        } => out.extend([place.id.clone(), other.id.clone()]),
        Drop { place, .. }
        | CheckedUse { place,.. }
        | NoPayload { place, .. }
        | StorageEnd { place }
        | FieldsMoved { place, .. }
        | Join { place, .. }
        | Access { place, .. } => out.push(place.id.clone()),
        CallerBoundary { holder, .. } | LastUse { holder, .. } => out.push(holder.id.clone()),
        Parameter { dest, .. }
        | WriteThrough { dest, .. }
        | Result { dest, .. }
        | Store { dest, .. }
        | Constant { dest, .. }
        | StaticCopy { dest, .. }
        | Signature { dest, .. }
        | Yielded { dest, .. } => out.push(dest.id.clone()),
        Relay { passed, .. } => out.push(passed.clone()),
        MacroInput { loan, .. }
        | Borrow { loan, .. }
        | Reserve { loan, .. }
        | End { loan, .. }
        | Duration { loan, .. }
        | HeldThrough { loan, .. }
        | Activate { loan, .. } => {
            out.push(
                loan.via
                    .as_ref()
                    .map_or(&loan.source.id, |v| &v.base.id)
                    .clone(),
            );
            if let Some(receiver) = &loan.receiver {
                out.push(receiver.id.clone())
            }
        }
        Handoff { delivery: d } => {
            if let Recipient::Binding { dest, .. } = &d.destination {
                out.push(dest.id.clone())
            }
            if let ItemOrigin::Binding { place, .. }
            | ItemOrigin::Borrow { source: place, .. }
            | ItemOrigin::Projection { part: place, .. } = &d.origin
            {
                out.insert(if d.source_side { 0 } else { out.len() }, place.id.clone());
            }
            out.extend(d.input.iter().cloned());
        }
    }
    out
}
