//! Space for verified changes and calls with no appropriate hit target.
//! Layout consumes sealed facts. Each added mark has a compiler body,
//! occurrence, subject and role before geometry is assigned. Only the
//! layout step sees the conversion to expanded panel coordinates.
mod alternatives;
mod conditional_end;
mod corners;
mod arm_occurrences;
mod guard;
mod invalidation;
mod committed;
mod freed_box;
mod returned;
pub(super) mod variants;
mod departed;
mod loans;
pub(super) use loans::outlet;
use super::replay::escape;
use crate::svg_generator::svg_frontend::rv_attrs::id_token;
use super::*;
use std::fmt::Write;
pub(crate) type Columns=BTreeMap<u64,(u32,Vec<PlaceId>)>;
pub(crate) type Rows = BTreeMap<usize, (usize, i64)>;
pub(super) fn field_stroke(index:usize, p: &verify::FieldWrite, nodes: &[roxmltree::Node<'_, '_>], by_id: &BTreeMap<&str,usize>, extra: &Extra<'_>) -> bool {
    loans::field_rails(index, p.body, &p.place, nodes, by_id, extra.columns, extra.rows, None).is_some()
}
#[derive(Default)]
pub(super) struct Related {
    pub alongside:bool,
    pub places:Vec<PlaceId>,
    pub calls:Vec<(Location,String)>,
}
pub(super) struct Extra<'a> {
    pub exit_dots: Vec<ExitDot>,
    pub exits:BTreeMap<(u32,PlaceId,usize),usize>,
    pub scope_sites: BTreeMap<(u32, PlaceId), BTreeSet<(usize, crate::facts::Occurrence)>>,
    pub static_notes:BTreeMap<(u32,u32,usize),usize>,
    pub related:BTreeMap<(usize,String),Related>,
    pub tokens: &'a FunctionTokens,
    pub columns: &'a Columns,
    pub rows: &'a Rows,
    pub first: usize,
    pub timeline: bool,
    pub alternatives: alternatives::Paint,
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
    pub fn source_line(&self, node: usize, body: u32) -> Option<usize> {
        let item = self.items.get(node.checked_sub(self.first)?)?;
        (item.body == body).then_some(item.line)
    }
    pub fn has_call<'tcx>(&self,tcx:TyCtxt<'tcx>,mir:&rustc_middle::mir::Body<'tcx>,proof:&verify::Proven)->bool{
        self.items.get(proof.node().wrapping_sub(self.first))
            .is_some_and(|i|self.tokens.call(tcx,mir,proof,i.at,self.rows,None).is_some())
    }
    pub fn new(rows: &'a Rows, first: usize, panel: &str,tokens:&'a FunctionTokens,columns:&'a Columns) -> Self {
        Self {
            tokens,columns,
            rows,
            exits:BTreeMap::new(),
            scope_sites:BTreeMap::new(),
            exit_dots: Vec::new(),
            static_notes:BTreeMap::new(),
            related:BTreeMap::new(),
            first,
            timeline: panel == "timeline",
            alternatives: Default::default(),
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
    // A binding and its early end can have different dots on the same
    // line. The only alternative to the single-dot rule is the exact
    // terminal already registered for this local and result write.
    fn question_end(
        &self,
        p: &verify::Proven,
        row: &[usize],
        occupied: &BTreeSet<usize>,
    ) -> Option<(usize, crate::facts::Occurrence)> {
        let Fact::StorageEnd { place, parameter: false, initialized: Some(true) } = p.fact()
            else { return None };
        let &[(_, true, write)] = p.execution.early_exits.as_slice() else { return None };
        let MarkWitness::Point(Cut::At(at)) = p.domain().witness else { return None };
        if !place.id.projection.is_empty() || p.delivery() != Some(at)
            || p.execution.bound_returns.is_some()
        {
            return None;
        }
        let sites = self.scope_sites.get(&(p.domain().body.def_index(), place.id.clone()))?;
        let end = crate::facts::Occurrence { at, exit: Some(write), successor: None };
        let mut targets = row.iter().copied().filter(|&i| sites.contains(&(i, end)));
        let i = targets.next()?;
        (targets.next().is_none() && !occupied.contains(&i)).then_some((i, end))
    }

    pub fn layout(
        mut self,
        xml: &str,
        doc: &roxmltree::Document<'_>,
        proofs: &mut [verify::Proven],
        registered:&Columns,
        tcx: TyCtxt<'_>,
        facts: &CrateFacts,
        tokens: &FunctionTokens,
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
        let mut skipped=BTreeMap::new();
        let mut new = String::new();
        let mut next = self.first;
        let mut assigned = BTreeMap::new();
        let mut arm_dots = Vec::new();
        let mut icons=BTreeMap::new();
        let mut symbols=BTreeMap::new();
        // A free gutter slot can still touch the first column.
        // Keep the visible strokes, including both borders of a rail.
        let rails: Vec<_> = nodes.iter().filter_map(|n| {
            if !n.has_tag_name("line") || !matches!(n.attribute("data-rv-kind").or_else(|| n.parent_element()?.attribute("data-rv-kind")), Some("line" | "branch_line")) {
                return None;
            }
            let coord = |k| n.attribute(k)?.parse::<f64>().ok();
            Some((coord("x1")?, coord("y1")?, coord("x2")?, coord("y2")?))
        }).collect();
        let mut occupied=BTreeSet::new();
        for n in &nodes {
            if n.has_tag_name("text") || n.has_tag_name("circle") {
                let get=|attr| n.attribute(attr).and_then(|s|s.parse::<i64>().ok());
                if let (Some(x),Some(y))=(get("x").or_else(||get("cx")),get("y").or_else(||get("cy"))){
                    occupied.insert((x,y));
                }
            }
        }
        // Anchor both outcomes to the call whose result this exact
        // Try::branch consumes. Its location identifies the call even
        // with two identical operands on one row.
        let mut question_calls = BTreeMap::new();
        for p in proofs.iter() {
            let Fact::Relay { mode: RelayMode::QuestionMark(_), passed, .. } = p.fact() else { continue };
            let (Some(branch), Some(n)) = (p.delivery(), nodes.get(p.node())) else { continue };
            if n.attribute("data-rv-kind") != Some("fn") || p.capture().is_some() { continue }
            let Some(row) = n.attribute("data-rv-line").and_then(|s| s.parse::<usize>().ok()) else { continue };
            question_calls.entry((p.domain().body.def_index(), branch))
                .or_insert_with(BTreeSet::new).insert((row, passed, p.node()));
        }
        let question_calls: BTreeMap<_, _> = question_calls.into_iter().filter_map(|(k, sites)| {
            let (row, input, node) = sites.first()?;
            (sites.len() == 1).then(|| (k, (*row, (*input).clone(), *node)))
        }).collect();
        // When a successful payload is moved into an argument, another
        // argument or the receiver can already own a temporary on this
        // row. It may even drop on the opposite path. Keep the read and
        // both halves of its proved delivery with the producing call.
        let mut successes = BTreeMap::new();
        for p in proofs.iter() {
            let Fact::Handoff { delivery: d } = p.fact() else { continue };
            let Some(Parcel::Success { local, .. }) = &d.parcel else { continue };
            let ItemOrigin::Projection { producer, .. } = d.origin else { continue };
            if d.mode == Pass::Move && matches!(d.destination, Recipient::Argument { .. })
                && d.components.is_empty() && d.reborrow.is_none() && p.capture().is_none()
            {
                let body = p.domain().body.def_index();
                if let Some(&(row, _, node)) = question_calls.get(&(body, producer)) {
                    successes.insert((body, d.read, local.clone()), (row, node));
                }
            }
        }
        let guard_dots: BTreeMap<_,_> = proofs.iter().enumerate().filter_map(|(i,p)|
            guard::target(tcx, &self, &nodes, proofs, p).map(|target|(i,target))).collect();
        let reborrows: BTreeMap<_,_> = (0..proofs.len()).filter_map(|i|
            arm_occurrences::reborrow(tcx, facts, &nodes, proofs, registered, i).map(|target|(i,target))).collect();
        let freed = freed_box::targets(tcx, facts, &nodes, registered, proofs);
        let occupied_dots = proofs.iter().map(verify::Proven::node).collect();
        let mut after_issues=Vec::new();
        let mut activations = Vec::new();
        let mut pending_guards=Vec::new();
        for (position,p) in proofs.iter_mut().enumerate() {
            if let Some(&dot) = freed.get(&position) {
                p.placed(dot);
                self.alternatives.freed_boxes.insert(dot);
                continue;
            }
            // A fallible initializer may write the return place
            // and end the slot on the ? row. Reuse an unambiguous
            // dot of this binding there. Never create a mark for
            // this annotation or choose between lanes by spelling.
            if let Fact::StorageEnd{place,parameter:false,..}=p.fact(){
                let body=p.domain().body.def_index();
                if let Some(&(line,_,_))=p.execution.early_exits.first(){
                    if p.capture().is_none() && p.execution.early_exits.iter().all(|x|x.0==line){
                        if let Some(hash)=columns.get(&(body,place.id.clone())).filter(|h|h.len()==1).and_then(|h|h.first()){
                            if let Some(row)=dots.get(&(body,*hash,line)).map(Vec::as_slice){
                                let target = match row {
                                    &[i] => Some((i, None)),
                                    _ => self.question_end(p, row, &occupied_dots)
                                        .map(|(i, end)| (i, Some(end))),
                                };
                                if let Some((i, end)) = target.filter(|&(i, _)|
                                    nodes[i].attribute("data-rv-leg").is_none())
                                {
                                    p.placed(i);
                                    p.execution.question_end = end;
                                    p.execution.on_exit_row=true;
                                    continue
                                }
                            }
                        }
                    }
                }
            }
            if p.execution.message.is_some(){continue}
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
            if p.capture().is_none() {
                let question = match p.fact() {
                    Fact::Result { via: ResultPath::EarlyReturn { branch, input, .. }, .. } =>
                        question_calls.get(&(body, *branch))
                            .filter(|(_, place, _)| place == input).map(|&(row, _, n)| (row, n)),
                    Fact::Handoff { delivery: d } => match &d.parcel {
                        Some(Parcel::Success { local, .. }) =>
                            successes.get(&(body, d.read, local.clone())).copied(),
                        _ => None,
                    },
                    Fact::Consumed { source, .. } |
                    Fact::Move { source, to: Destination::Unspecified, .. } =>
                        successes.get(&(body, at, source.id.clone())).copied(),
                    _ => None,
                };
                if let Some((_, node)) = question.filter(|(row, _)| *row == line) {
                    p.placed(node);
                    continue;
                }
            }
            let related=(p.node()>=self.first).then(||self.related.get(&(p.node(),p.key()))).flatten();
            // An unnamed constructor belongs on the receiving call.
            // The function logo already attached to its arrow can
            // take this proof even when the arrow had no tooltip.
            // Never pick between two identically named calls by row.
            let receiving=match p.fact(){
                Fact::Constructed{..}=>Some(at),
                Fact::Relay{mode:RelayMode::Packed{..},..}=>p.delivery(),
                _=>None
            };
            if let (Some(goal),Some(&id))=(receiving,bodies.get(&body)){
                let bwf=crate::portable::get_body_with_borrowck_facts(tcx,id);
                if let Some((op,row,_,name,hash))=tokens.call(tcx,&bwf.body,p,at,self.rows,None){
                    if op==goal && tokens.unique(row,hash){
                        let mut matches=nodes.iter().enumerate().filter(|(_,n)|{
                            n.attribute("data-rv-kind")==Some("fn") &&
                            n.attribute("data-rv-line").and_then(|s|s.parse::<usize>().ok())==Some(row) &&
                            n.attribute("data-hash").and_then(|s|s.parse::<usize>().ok())==Some(hash) &&
                            [n.attribute("data-rv-var"),n.attribute("data-rv-to")].contains(&Some(name.as_str())) &&
                            n.attribute("data-tooltip-text").is_some() &&
                            n.attribute("class").is_some_and(|s|s.split_whitespace().any(|k|k=="tooltip-trigger"))
                        }).map(|(i,_)|i);
                        if let (Some(index),None)=(matches.next(),matches.next()){
                            icons.insert((body,op),index);
                            p.placed(index);
                            continue
                        }
                    }
                }
            }
            let mut candidates = subjects(p.fact());
            if let Some(origin)=related{
                // Keep an available call icon for a direct relay. A
                // secondary borrowing operand is a fallback only.
                if !origin.alongside || bodies.get(&body).is_some_and(|id| {
                    let bwf=crate::portable::get_body_with_borrowck_facts(tcx,*id);
                    tokens.call(tcx,&bwf.body,p,at,self.rows,None).is_none()
                }){
                    candidates.extend(origin.places.iter().cloned())
                }
            }
            let column_body = if let Fact::Drop{decision:DropDecision::Inside{future:Some((caller,_,dest,_)),..},..}=p.fact(){
                candidates=vec![dest.clone()];
                *caller
            }else if let Some(capture)=p.capture(){
                candidates=vec![capture.column.clone()];
                // When a captured variable has no column, the
                // environment holding that exact field can stand for it.
                if capture.through.is_empty(){candidates.extend(capture.environment.iter().cloned())}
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
            // The acquisition and a conditional drop may share a column
            // and row. Only the existing dot for this exact initializer
            // can receive the earlier loan, before checking other sites.
            if let (None, Some(_), Fact::Borrow { loan, .. }) =
                (old, &p.execution.tracking_cut, p.fact())
            {
                let site = (|| {
                    let [maker, issue] = p.route() else { return None };
                    if *issue != at || maker.successor_within_block() != at {
                        return None;
                    }
                    let hash = owner(&loan.source.id)?;
                    let effect = format!("Init@{maker:?}/{:?}", loan.source.id.local);
                    let mut matches = dots.get(&(body, hash, line))?.iter().copied().filter(|&i| {
                        nodes[i].attribute("data-rv-effect").is_some_and(|s|
                            s.split_whitespace().any(|e| e == effect))
                    });
                    let i = matches.next()?;
                    matches.next().is_none().then_some(i)
                })();
                p.placed(site.unwrap_or(usize::MAX));
                continue;
            }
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
            let mut borrow_dot = None;
            if let Some(indices) = column.and_then(|hash| dots.get(&(column_body, hash, line))) {
                if old.is_none() && column_body == body {
                    if let Some(index) = guard::residual_fork(p, &nodes, indices) {
                        p.placed(index);
                        continue;
                    }
                }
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
                // A borrow that a call activates has its own dot, on its
                // arm. The row can have others: a pattern that fails ends
                // the same loan on another arm.
                if let (Fact::Activate { .. }, [issue, _]) = (p.fact(), p.route()) {
                    let start = format!("Borrow@{issue:?}/");
                    let mut own = indices.iter().copied().filter(|&i| {
                        nodes[i].attribute("data-rv-effect").is_some_and(|s| {
                            s.split_whitespace().any(|k| k.starts_with(&start))
                        })
                    });
                    borrow_dot = own.next().filter(|_| own.next().is_none());
                }
            }
            // These writes have no new drawing site. The target (or
            // source of a static store) needs its own existing dot.
            if matches!(p.fact(),Fact::IndirectWrite{via:WriteRoute::Assignment,..}){
                p.placed(usize::MAX);
                continue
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
                // Do not reintroduce an explicitly hidden binding at
                // a synthetic call mark. A mixed operation has already
                // had its visible participant considered above.
                if column_body==body && matches!(p.fact(),Fact::Result{..}|Fact::Handoff{..}){
                    if let Some(&id)=bodies.get(&body) {
                        let mir=&crate::portable::get_body_with_borrowck_facts(tcx,id).body;
                        let lines=skipped.entry(body).or_insert_with(||{
                            let file=tcx.sess.source_map().lookup_source_file(mir.span.lo());
                            crate::utils::source_markers(file.src.as_deref().map_or("",String::as_str))
                        });
                        if !lines.is_empty() && candidates.iter().any(|q|{
                            let d=&mir.local_decls[q.local];
                            d.is_user_variable() && !d.source_info.span.from_expansion() &&
                                matches!(lines.get(&tcx.sess.source_map().lookup_char_pos(d.source_info.span.lo()).line),
                                    Some((_,crate::utils::SkipKind::Skip)))
                        }) {
                            p.placed(usize::MAX);
                            continue
                        }
                    }
                }
                // No column. Link a call only to the actual source
                // token on its own row. A request without a surface
                // remains missing instead of sharing a spare column.
                let index=(||{
                    // A drop in a hidden function is anchored in the
                    // *calling* body. Its local block number has no
                    // meaning there. Recheck the exact cross-body edge.
                    let visit=match p.fact(){
                        Fact::Drop{decision:DropDecision::Inside{visit:Some((caller,(bb,i))),frame,..},..}=>{
                            let point=Location{block:rustc_middle::mir::BasicBlock::from_u32(*bb),statement_index:*i as usize};
                            let target=bodies.get(&body)?.to_def_id();
                            let mir=&crate::portable::get_body_with_borrowck_facts(tcx,*bodies.get(caller)?).body;
                            if mir.terminator_loc(point.block)!=point{return None}
                            let rustc_middle::mir::TerminatorKind::Call{ref func,..}=mir[point.block].terminator().kind else{return None};
                            if func.const_fn_def()?.0!=target{return None}
                            Some((*caller,point,frame))
                        },
                        _=>None
                    };
                    let body=visit.map_or(body,|v|v.0);
                    let bwf=crate::portable::get_body_with_borrowck_facts(tcx,*bodies.get(&body)?);
                    let anchor=tokens.call(tcx,&bwf.body,p,at,self.rows,related);
                    if anchor.is_none(){
                        let symbol=match p.fact(){
                            Fact::Handoff{delivery} if matches!(&delivery.destination,Recipient::Binding{root,..} if root.local.index()==0)=> "↩",
                            Fact::Result{dest,..} if dest.id.local.index()==0=>"↩",
                            Fact::Copy{source,..}|Fact::Consumed{source,..}|Fact::Move{source,..}
                                if source.name=="the success value from ?"=>"?",
                            _=>return None,
                        };
                        if let Some(i)=symbols.get(&(body,line,symbol)){return Some(*i)}
                        let y=y-5;
                        let open = |x: &i64| occupied.iter().all(|(px, py)|
                            (y - py).abs() > 16 || (x - px).abs() > 19);
                        let slot = (14..start-15).step_by(23).find(open)?;
                        // After an exit dot moves aside the continuing line
                        // still occupies its old column. Keep the output
                        // glyph clear of both borders on that row.
                        let clear = |x: &i64| rails.iter().all(|&(a,b,c,d)| {
                            b.min(d) > y as f64 + 6.0 || b.max(d) < y as f64 - 18.0
                                || a.min(c) > *x as f64 + 12.0 || a.max(c) < *x as f64 - 12.0
                        });
                        // A return can share the row where the next arm starts.
                        // Leave the end of a dashed branch unobstructed even
                        // when this return has no cleanup dot.
                        let beside_branch = symbol == "↩" && nodes.iter().any(|n| {
                            n.has_tag_name("line")
                                && n.attribute("data-rv-kind") == Some("branch_line")
                                && n.attribute("data-rv-state") == Some("full_privilege_uninit")
                                && n.attribute("y2").and_then(|s| s.parse::<f64>().ok()) == Some(y as f64)
                                && n.attribute("x2").and_then(|s| s.parse::<f64>().ok())
                                    .is_some_and(|x| (x - slot as f64).abs() <= 12.0)
                        });
                        let x = if !clear(&slot) && (beside_branch || nodes.iter().any(|n| {
                            n.attribute("data-rv-v2-exit-spur") == Some("1")
                                && n.attribute("data-rv-line").and_then(|s| s.parse::<usize>().ok()) == Some(line)
                        })) {
                            let next = (slot+1..start-15).filter(open).find(clear).unwrap_or(slot);
                            // A later call must also skip the obstructed slot.
                            occupied.insert((slot, y));
                            next
                        } else { slot };
                        occupied.insert((x,y));
                        let id=format!("{}@L{line}:fn:output#occ-{body}-{next}",id_token(symbol));
                        writeln!(new,r#"<text x="{x}" y="{y}" text-anchor="middle" font-size="17" font-weight="bold" fill="var(--rv-code)" class="tooltip-trigger" data-tooltip-text="" data-rv-id="{id}" data-rv-kind="fn" data-rv-event="output" data-rv-var="{symbol}" data-rv-line="{line}" data-rv-exit="{body}:{symbol}">{symbol}</text>"#).unwrap();
                        let i=next;next+=1;symbols.insert((body,line,symbol),i);return Some(i)
                    }
                    let (op,row,baseline,name,hash)=anchor?;
                    if let Some(&index)=icons.get(&(body,op)){return Some(index)}
                    let label=escape(&name);
                    // Reuse an existing unambiguous icon for that call.
                    if tokens.unique(row,hash){
                        let matches=nodes.iter().enumerate().filter(|(_,n)|{
                            n.attribute("data-rv-kind")==Some("fn") &&
                            n.attribute("data-rv-line").and_then(|s|s.parse::<usize>().ok())==Some(row) &&
                            n.attribute("data-hash").and_then(|s|s.parse::<usize>().ok())==Some(hash) &&
                            n.attribute("data-tooltip-text").is_some() &&
                            n.attribute("class").is_some_and(|c|c.split_whitespace().any(|v|v=="tooltip-trigger"))
                        }).map(|(i,_)|i).collect::<Vec<_>>();
                        if let [i]=matches.as_slice(){icons.insert((body,op),*i);return Some(*i)}
                    }
                    let y=baseline-5;
                    let open = |x: &i64| occupied.iter().all(|(px, py)|
                        (y - py).abs() > 16 || (x - px).abs() > 18);
                    let slot = (14..start-15).step_by(23).find(open)?;
                    let x = (slot-4..=slot).rev().filter(open).find(|&x| rails.iter().all(|&(a,b,c,d)| {
                        b.min(d) > y as f64 + 6.0 || b.max(d) < y as f64 - 18.0
                            || a.min(c) > x as f64 + 12.0 || a.max(c) < x as f64 - 6.0
                    })).unwrap_or(slot);
                    occupied.insert((x,y));
                    let id=format!("{}&gt;@L{row}:fn:call#occ-{body}-{next}",id_token(&label));
                    writeln!(new,r#"<text x="{x}" y="{y}" data-hash="{hash}" fill="var(--rv-code)" class="functionLogo tooltip-trigger fn-trigger" data-tooltip-text="" data-rv-id="{id}" data-rv-kind="fn" data-rv-event="call" data-rv-var="{label}" data-rv-to="" data-rv-line="{row}" data-rv-call="{body}:{op:?}">f</text>"#).unwrap();
                    let i=next;next+=1;icons.insert((body,op),i);Some(i)
                })();
                p.placed(index.unwrap_or(usize::MAX));
                continue;
            };
            let cy = y - 5;
            if let Some(&i)=physical.get(&(x.as_str(),cy)){
                p.placed(i);
                continue;
            }
            if let (Some(target), Some(h))=(reborrows.get(&position),column) {
                if column_body==body && h.parse().ok()==Some(target.hash)
                    && dots.get(&(body,h,line)).is_some_and(|v|v.contains(&target.node))
                {
                    p.placed(target.node);
                    after_issues.push((position,target));
                    continue;
                }
            }
            if let (Some(target), Some(h))=(guard_dots.get(&position),column) {
                if column_body==body && h.parse().ok()==Some(target.hash)
                    && dots.get(&(body,h,line)).is_some_and(|v|v.contains(&target.dot))
                {
                    pending_guards.push((position,target,(column_body,x,cy)));
                    continue;
                }
            }
            if let Some(dot) = borrow_dot {
                activations.push((position, dot, (column_body, x, cy)));
                continue;
            }
            let index=*assigned.entry((column_body,x.clone(),cy)).or_insert_with(||{
                let id=format!("{}@L{line}:dot:{event}#occ-{body}-{next}",id_token(&label));
                new.push_str("<circle ");
                arm_dots.push(arm_occurrences::Dot {
                    offset: new.len(), node: next, body: column_body, hash: column, x: x.clone(), y: cy,
                });
                writeln!(new,r#"r="5"{hash} class="tooltip-trigger" fill="var(--rv-code)" data-tooltip-text="" data-rv-id="{id}" data-rv-kind="dot" data-rv-event="{event}" data-rv-var="{label}" data-rv-line="{line}" data-underline="none"/>"#).unwrap();
                next+=1;
                next-1
            });
            p.placed(index);
        }
        // An activation alone needs no auxiliary dot beside its arm: it
        // goes to the borrow's. One that other facts share stays whole.
        for (i, dot, key) in activations {
            proofs[i].placed(assigned.get(&key).copied().unwrap_or(dot));
        }
        // Keep any shared auxiliary dot intact. A restriction alone
        // at the wrong arm goes before the release and transfer, using
        // only those three positions in the original proof order.
        for (i,target,key) in pending_guards {
            if let Some(&dot)=assigned.get(&key) {
                proofs[i].placed(dot);
            } else {
                proofs[i].placed(target.dot);
                if i>target.take {
                    proofs.swap(i,target.take);
                }
                if i>target.end {
                    proofs.swap(i.min(target.take),target.end);
                }
            }
        }
        // A failed test can end the loan on the next arm's dot. Place
        // the restriction on the attempted pattern, before placing ends.
        let mut moves = Vec::new();
        for (index,proof) in proofs.iter().enumerate() {
            let Some(arm) = proof.execution.guard_attempt else { continue };
            let Some(node) = nodes.get(proof.node()) else { continue };
            let Some(hash) = node.attribute("data-hash") else { continue };
            let Some(line) = node.attribute("data-rv-line").and_then(|s|s.parse().ok()) else { continue };
            let body = proof.domain().body.def_index();
            let Some(indices) = dots.get(&(body, hash, line)) else { continue };
            if let Some(i) = guard_dot(arm, node, &nodes, indices).or_else(||
                guard_interval(tcx, arm, proof, node, &nodes, proofs)) {
                moves.push((index,i));
            }
        }
        for (index,i) in moves {
            proofs[index].placed(i);
        }
        // Resolve a later decision only after all projected columns
        // are final. A common dot can host either outcome. A dot in a
        // match arm may host its own guard's end, including on failure,
        // only when the exact guard borrow has been placed there.
        for i in 0..proofs.len(){
            let p=&proofs[i];
            let Some(row)=p.execution.test_row else{continue};
            let Some(hash)=nodes.get(p.node()).and_then(|n|n.attribute("data-hash")) else{continue};
            let Some(indices)=dots.get(&(p.domain().body.def_index(),hash,row)) else{continue};
            let Fact::End{loan,..}=p.fact() else{continue};
            let mut eligible=indices.iter().copied().filter(|&k|{
                let common=nodes[k].attribute("data-rv-leg").is_none() &&
                    nodes[k].attribute("data-rv-mark").is_some_and(|v|v.split(';').any(|f|f=="g="));
                common || proofs.iter().any(|start|start.node()==k && start.domain().body==p.domain().body &&
                    matches!(start.fact(),Fact::Borrow{loan:q,usage:Some(BorrowUse::Guard{..}),..} if q==loan))
            });
            if let (Some(target),None)=(eligible.next(),eligible.next()){
                proofs[i].placed(target);
            }
        }
        for (position, target) in after_issues {
            if proofs[position].node()==target.node && proofs[target.end].node()==target.node {
                proofs.swap(position, target.end);
            }
        }
        conditional_end::place(tcx,&bodies,&nodes,proofs,registered,&mut self.alternatives.empty_forks);
        let mut hops = Vec::new();
        returned::gutter_slots(&nodes, &mut hops, &occupied);
        hops.extend(arm_occurrences::place(&arm_dots, &mut new, tcx, facts, &nodes, proofs, occupied, self.rows));
        corners::fill(&nodes,&mut new);
        let mut extended = xml.to_owned();
        let end = xml.rfind("</svg>").ok_or("missing panel end")?;
        extended.insert_str(end, &new);
        returned::owners(&mut extended, &nodes, proofs, registered, self.rows, self.alternatives, hops)?;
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

/// A failure dot may be the *only* dot at the pattern. Use an
/// existing interval on the attempted arm only when its state proof
/// names this very loan and place. Leave the failed release on its
/// own dot. A nearby line or an inactive stub cannot stand in.
fn guard_interval(
    tcx: TyCtxt<'_>,
    arm: crate::facts::SourceArm,
    start: &verify::Proven,
    node: &roxmltree::Node<'_, '_>,
    nodes: &[roxmltree::Node<'_, '_>],
    proofs: &[verify::Proven],
) -> Option<usize> {
    use crate::row_space::RowOf;
    use crate::svg_generator::svg_frontend::timeline_panel::single::contract::MarkHandle;
    use rustc_hir::{self as hir, ExprKind};
    let Fact::Borrow { loan, usage: Some(BorrowUse::Guard { .. }), .. } = start.fact() else {
        return None;
    };
    let MarkHandle::Dot { body, hash, mut leg, row, .. } =
        MarkHandle::parse(node.attribute("data-rv-mark")?)? else { return None };
    let mut parts = leg.0.iter_mut().filter(|(br, _)| br.0 == arm.branch.local_id.as_u32());
    let (_, index) = parts.next()?;
    if parts.next().is_some() || *index == arm.index { return None }
    *index = arm.index;
    let hir::Node::Expr(expr) = tcx.hir_node(arm.branch) else { return None };
    let ExprKind::Match(_, arms, hir::MatchSource::Normal) = expr.kind else { return None };
    let which = arms.get(arm.index)?;
    let guard = which.guard?;
    if guard.span.from_expansion() || which.pat.span.from_expansion() { return None }
    let mut candidates = proofs.iter().filter_map(|q| {
        let Fact::Access { access: Access::Crossing { target, loan: id,
            mutable: false, through: false, reserved: false, carried: false,
            imaginary: false, .. }, .. } = q.fact() else { return None };
        if q.domain().body != start.domain().body || Some(*id) != loan.index
            || target.id != loan.source.id { return None }
        let cell = nodes.get(q.node())?;
        if cell.attribute("data-rv-kind") != Some("branch_line") { return None }
        let MarkHandle::Stroke { body: b, hash: h, leg: l, row: r, end, inactive: None, .. } =
            MarkHandle::parse(cell.attribute("data-rv-mark")?)? else { return None };
        (b == body && h == hash && leg == l && r == row && end > r
            && end <= tcx.end_row_of(guard.span).0).then_some(q.node())
    });
    let target = candidates.next()?;
    candidates.next().is_none().then_some(target)
}

/// Keep the column and all enclosing lanes. Only a sibling of the
/// very same match may replace the initial placement. Model handles
/// survive in V2 even when contract recording is off.
fn guard_dot(
    arm: crate::facts::SourceArm,
    current: &roxmltree::Node<'_, '_>,
    nodes: &[roxmltree::Node<'_, '_>],
    indices: &[usize],
) -> Option<usize> {
    use crate::svg_generator::svg_frontend::timeline_panel::single::contract::MarkHandle;
    let identity = |node: &roxmltree::Node<'_, '_>| {
        let MarkHandle::Dot { body, hash, leg, row, .. } =
            MarkHandle::parse(node.attribute("data-rv-mark")?)? else { return None };
        Some((body, hash, leg, row))
    };
    if indices.len() < 2 { return None }
    let mut expected = identity(current)?;
    let mut parts = expected.2.0.iter_mut()
        .filter(|(branch, _)| branch.0 == arm.branch.local_id.as_u32());
    let (_, index) = parts.next()?;
    if parts.next().is_some() || *index == arm.index { return None }
    *index = arm.index;
    let mut matches = indices.iter().copied()
        .filter(|&i| identity(&nodes[i]).as_ref() == Some(&expected));
    let target = matches.next()?;
    matches.next().is_none().then_some(target)
}

/// A dot and its overlaid call are one hover. When two successive
/// calls use the same column, the dot can carry the earlier interval
/// and the later release, with only the later issue on the call.
/// Let the later call carry its own release. Never move an end to a
/// different hit position, or leave a dot without an explanation.
pub(super) fn consecutive_calls(nodes: &[roxmltree::Node<'_, '_>], printed: &mut [verify::Proven]) {
    let direct = |p: &verify::Proven| p.arm().is_some() && p.cue().is_some() && p.capture().is_none()
        && p.execution.phrase.is_none() && p.execution.poll.is_none();
    if !printed.iter().any(|p| direct(p) &&
        matches!(p.fact(), Fact::End { returning: Some(CallEnd::Named(_)), .. })) {
        return;
    }
    // Keep just the last two records at each physical mark.
    let mut tails = BTreeMap::new();
    for (i, p) in printed.iter().enumerate() {
        tails.entry(p.node()).and_modify(|v: &mut (Option<usize>, usize)| *v = (Some(v.1), i))
            .or_insert((None, i));
    }
    let mut dots = BTreeMap::new();
    for (&node, &(prev, last)) in &tails {
        let point = nodes[node];
        if !point.has_tag_name("circle") || point.attribute("data-rv-kind") != Some("dot") { continue; }
        let (Some(hash), Some(x), Some(y)) =
            (point.attribute("data-hash"), point.attribute("cx"), point.attribute("cy")) else { continue };
        dots.entry((hash, x, y)).and_modify(|v| *v = None).or_insert(Some((node, prev, last)));
    }
    for (&call, &(prev, i)) in &tails {
        let start = &printed[i];
        let Fact::Borrow {
            loan, to: Some(Destination::Call { at: invoked, callee, .. }), usage: None, formatting: None,
        } = start.fact() else { continue };
        let MarkWitness::Point(Cut::At(issue)) = start.domain().witness else { continue };
        if prev.is_some() || !direct(start) || loan.index.is_none() || loan.kind != LoanKind::Shared { continue; }
        let glyph = nodes[call];
        if !glyph.has_tag_name("use") || glyph.attribute("data-rv-kind") != Some("call") { continue; }
        let (Some(hash), Some(x), Some(y)) =
            (glyph.attribute("data-hash"), glyph.attribute("x"), glyph.attribute("y")) else { continue };
        let Some(&Some((dot, Some(before), last))) = dots.get(&(hash, x, y)) else { continue };
        if last <= i || nodes[dot].parent() != glyph.parent() ||
            nodes[dot].has_attribute("transform") || glyph.has_attribute("transform") { continue; }
        let (earlier, end) = (&printed[before], &printed[last]);
        if end.node() != dot || ![earlier, end].iter().all(|p| direct(p) && p.domain().body == start.domain().body
            && p.arm() == start.arm() && p.cue() == start.cue()) { continue; }
        let Fact::End { loan: prior, returning: Some(CallEnd::Named(_)), .. } = earlier.fact() else { continue };
        let Fact::End { loan: released, returning: Some(CallEnd::Named(name)), .. } = end.fact() else { continue };
        let MarkWitness::Edge(_, entry) = earlier.domain().witness else { continue };
        let MarkWitness::Edge(exit, _) = end.domain().witness else { continue };
        if entry.block == issue.block && issue.successor_within_block() == exit
            && *invoked == format!("{exit:?}") && callee == name && prior.index != loan.index
            && prior.source == loan.source && released == loan {
            printed[last].placed(call);
        }
    }
}

fn subjects(f: &Fact) -> Vec<PlaceId> {
    use Fact::*;
    let mut out = vec![];
    match f {
        BreakInputs{alternatives,..}=>out.push(alternatives.dest.id.clone()),
        ReferenceType{place:dest}|Shadow{dest,..}=>out.push(dest.id.clone()),
        CopyBehavior{subject,..}=>out.push(subject.id.clone()),
        Caption{..}|Constructed{..}=>{},
        TestRead{source}=>out.push(source.id.clone()),
        RegionEnd{certificate}=>out.push(certificate.via.id.clone()),
        Copy{source,to:Destination::Place(dest),..}|Move{source,to:Destination::Place(dest),..}=>out.extend([source.id.clone(),dest.id.clone()]),
        Consumed { source, .. }
        | Move { source, .. }
        | Copy { source, .. }
        | Output { source, .. } => out.push(source.id.clone()),
        Drop{place,decision:DropDecision::Unwind{staged:Some(source),..},..}=>
            out.extend([place.id.clone(),source.id.clone()]),
        Drop {
            decision: DropDecision::Alongside { other, .. },
            place,
            ..
        } => out.extend([place.id.clone(), other.id.clone()]),
        Drop { place, .. }
        | CheckedUse { place,.. }
        | NoPayload { place, .. }
        | StorageEnd { place, .. }
        | PartTaken { place, .. }
        | FieldsMoved { place, .. }
        | Join { place, .. }
        | Access { place, .. } => out.push(place.id.clone()),
        GuardView { binding, .. } => out.push(binding.id.clone()),
        CallerBoundary { holder, .. } | DirectLimit { holder, .. } | LastUse { holder, .. } => out.push(holder.id.clone()),
        Result { via:ResultPath::Deref{receiver: Some(source),produced,..}, .. } => {
            out.push(source.id.clone());
            if let Some(q)=produced.as_ref().and_then(|p|p.through.as_ref()){out.push(q.id.clone())}
        },
        StaticAccess{place,..} => out.push(place.clone()),
        IndirectWrite { anchor:target, .. } | ReferentWrite { target, .. } => out.push(target.id.clone()),
        Parameter { dest, .. }
        | WriteThrough { dest, .. }
        | Result { dest, .. }
        | Store { dest, .. }
        | Constant { dest, .. }
        | StaticCopy { dest, .. }
        | StaticInit { dest, .. }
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

#[derive(Default)]
pub(super) struct FunctionTokens(pub BTreeMap<usize,Vec<(String,usize)>>);
impl FunctionTokens {
    pub fn read(code:&str)->Self{
        let mut map=Self::default();
        let Ok(doc)=roxmltree::Document::parse(code) else{return map};
        for n in doc.descendants().filter(|n|n.attribute("class")==Some("fn")){
            if let (Some(name),Some(hash),Some(row))=(n.text(),
                n.attribute("hash").and_then(|s|s.parse().ok()),
                n.ancestors().find_map(|p|p.attribute("data-rv-line")?.parse().ok())){
                map.0.entry(row).or_default().push((name.to_owned(),hash));
            }
        }
        map
    }
    fn unique(&self,row:usize,hash:usize)->bool{
        self.0.get(&row).is_some_and(|v|v.iter().filter(|(_,h)|*h==hash).count()==1)
    }
    fn call<'tcx>(&self,tcx:TyCtxt<'tcx>,mir:&rustc_middle::mir::Body<'tcx>,
        proof:&verify::Proven,at:Location,rows:&Rows,related:Option<&Related>)->Option<(Location,usize,i64,String,usize)>{
        use crate::row_space::RowOf;
        use rustc_middle::mir::TerminatorKind;
        use rustc_utils::BodyExt;
        // Try the recipient first. For desugared consumers such as
        // into_iter, the written producer is often the only real icon.
        let mut options=Vec::new();
        match proof.fact(){
            Fact::Drop{decision:DropDecision::Inside{visit:Some((_,(bb,i))),frame,..},..}=>{
                options.push((Location{block:rustc_middle::mir::BasicBlock::from_u32(*bb),statement_index:*i as usize},frame))
            }
            Fact::Constructed{passed,..}=>options.push((at,&passed.callee)),
            Fact::Relay{callee,receiver,..}=>{
                options.push((proof.delivery()?,receiver));
                if let Some(&produce)=proof.route().first(){options.push((produce,callee))}
            }
            Fact::Handoff{delivery:d}=>{
                if let (Recipient::Argument{callee,..}, Some(at))=(&d.destination,proof.delivery()){
                    options.push((at,callee))
                }
                match &d.origin{
                    ItemOrigin::Call{callee,producer,..}=>options.push((*producer,callee)),

                    _=>{}
                }
            }
            Fact::Result{callee,via,..}=>{
                if let ResultPath::Portion{call,..}=via{options.push((*call,callee))}
                options.push((at,callee));
                if let Some(&produce)=proof.route().first(){options.push((produce,callee))}
            }
            Fact::MacroInput{producer:Some(name),source_call,..}=>{
                let [create]=source_call.as_slice() else{return None};
                options.push((*create,name))
            }
            _=>{},
        }
        if let Some(r)=related{options.extend(r.calls.iter().map(|(at,name)|(*at,name)))}
        options.into_iter().find_map(|(target,label)|{
        // An expansion-internal operation has no student-visible
        // function token. Only its proven external result can point
        // at the written invocation. Check both span and macro name.
        if label.ends_with('!') {
            let span=mir.source_info(target).span;
            let written=crate::facts::syntax_notes::user_macro_name(span)?;
            if label.strip_prefix("a call in ").unwrap_or(label)!=written{return None}
            let (name,token)=crate::annotated_source_gen::macro_token(tcx,span)?;
            let &(row,y)=rows.get(&tcx.row_of(token).0)?;
            let mut hits=self.0.get(&row)?.iter().filter(|(t,_)|*t==name);
            let hash=hits.next()?.1;
            return hits.next().is_none().then_some((target,row,y,name,hash))
        }
        if target.statement_index!=mir[target.block].statements.len(){return None}
        let TerminatorKind::Call{fn_span,ref func,..}=mir[target.block].terminator().kind else{return None};
        if let Some((id,_))=func.const_fn_def(){
            let last=label.rsplit("::").next()?;
            if tcx.opt_item_name(id).is_some_and(|item|item.as_str()!=last){return None}
        }
        let hir=tcx.hir_node(mir.location_to_hir_id(target));
        let exact=match hir{
            rustc_hir::Node::Expr(expr)=>match expr.kind {
                rustc_hir::ExprKind::MethodCall(seg,..)=>Some(seg.ident.span),
                rustc_hir::ExprKind::Call(path,_)=>Some(path.span),
                _=>None,
            },
            _=>None,
        };
        for span in exact.into_iter().chain([fn_span]){
            let Some(&(row,y))=rows.get(&tcx.row_of(span.source_callsite()).0) else{continue};
            let Some(ts)=self.0.get(&row) else{continue};
            let exact=ts.iter().any(|(t,_)|t==label);
            let names=ts.iter().filter(|(t,_)|t==label || (!exact &&
                t.rsplit("::").next()==label.rsplit("::").next())).collect::<BTreeSet<_>>();
            if names.len()==1{
                let (token,h)=names.first()?;
                return Some((target,row,y,token.clone(),*h))
            }
        }
        None
        })
    }
}
