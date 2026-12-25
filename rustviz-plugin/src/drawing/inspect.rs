//! Inspect the marks before the SVG renderer assigns any coordinates.
use super::*;
use super::graph_lines::{lines,svg,strokes::stretches};
use crate::checker::{self, inventory::Anchors};
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[derive(Default)]
pub(crate) struct Inspection {
    audit: super::structure::Audit,
    counts: BTreeMap<String,usize>,
    unknown: Vec<(String,String)>,
    bodies: Vec<Value>,
    missing: BTreeMap<String,usize>,
}

impl Inspection {
    pub fn body(&mut self, t:&checker::Table, anchors:Option<Anchors<'_>>) {
        let Self { audit, counts, unknown, bodies, missing } = self;
        let full = anchors.is_some();
        let mut p=match plan(t) {
            Ok(p)=>p,
            Err(cause)=>{
                unknown.push((t.name.clone(),format!("{cause:?}")));
                return;
            }
        };
        for a in &t.steps {
            if let Some(cause) = a.unlisted { *missing.entry(format!("{cause:?}")).or_default()+=1; }
        }
        if let Some(src) = anchors.as_ref().and_then(|a| a.source) {
            let data:Vec<_> = src.lines().collect();
            for (row,_,s) in &mut p.graph.source {
                if let Some(text)=data.get(row.saturating_sub(1)) { *s=text.to_string(); }
            }
        }
        let picture=match p.draw(t) {
            Ok(picture)=>picture,
            Err(cause)=>{
                unknown.push((t.name.clone(),format!("{cause:?}")));
                *counts.entry("structure.2.missing-end".into()).or_default()+=1;
                audit.examples.entry("2.missing-end").or_insert_with(||format!("{} {cause:?}",t.name));
                return;
            }
        };
        audit.body(t,&p,&picture);
        for (r,&n) in &picture.hidden.by { *counts.entry(format!("hidden.{r:?}")).or_default()+=n; }
        let mut marks=vec![];
        let mut positions=vec![];
        let mut record = |label:String,kind:&str,first:usize,last:usize,mark:&Mark| {
            let text=mark.text();
            let inside=matches!(&mark.causes[..],[r] if matches!(r.data,rustviz_words::Fact::State(
                rustviz_words::Stretch::Inside{above,below}) if above==first && below==last && kind=="line"));
            if text.is_empty()!=inside { unknown.push((t.name.clone(),format!("{label} {kind} L{first}-{last}"))); }
            for w in text.wordings() {
                *counts.entry(format!("kind.{}",w.number())).or_default()+=1;
                *counts.entry(format!("word.{}",w.id())).or_default()+=1;
            }
            *counts.entry(format!("mark.{kind}")).or_default()+=1;
            let words=text.words();
            if full { marks.push(json!([first,last,label,kind,words,{"proof":mark,"sentences":text}])); }
        };
        for col in &picture.columns {
            let d=&col.drawn;
            if !col.header.text().is_empty() {
                record(d.name.clone(),"header",t.vars[col.slot].row,t.vars[col.slot].row,&col.header);
            }
            for (dot,m) in d.dots.iter().zip(&col.dots) {
                record(d.name.clone(),"dot",dot.row,dot.row,m);
            }
            for (piece,ms) in d.pieces.iter().zip(&col.lines) {
                for ((first,last),m) in stretches(d,piece).into_iter().zip(ms) {
                    record(d.name.clone(),"line",first,last,&m.mark());
                    if full {
                        let r=&m.site;
                        let slot=col.slot;
                        let st=t.state(slot,m.point());
                        positions.push(json!([first,last,slot,t.vars[slot].label,t.vars[slot].row,r.at,r.way,
                            [st.readable,st.writable,st.movable,st.assignable],serde_json::to_value(m.mark().text()).unwrap()[0],piece.edges]));
                    }
                }
            }
        }
        for a in &picture.arrows {
            let n=a.at;
            let label=|tip| match tip {
                End::Dot(c,_)=>picture.columns[c].drawn.name.clone(),
                End::Call(q)=>explain::call_name(t,q).label().to_owned(),
                End::Caller=>"caller".to_string(),
                End::Expression{..}=>"return".to_string(),
            };
            record(format!("{} → {}",label(a.from),label(a.to)),"arrow",t.source.sites[n].row,t.source.sites[n].row,&a.mark);
        }
        if let Some(a) = anchors {
            let drawn:Vec<_> = picture.columns.into_iter().map(|c| c.drawn).collect();
            bodies.push(json!({"name":t.name,"gaps":t.source.gaps,"insertions":t.source.insertions,"bindings":a.bindings,"instructions":a.instructions,
                "arms":t.source.sites.iter().map(|s|&s.arms).collect::<Vec<_>>(),"ledger":p.ledger,"arrows":picture.arrows,
                "positions":positions,"graph":p.graph.to_text(),"lines":lines::to_text(&drawn),"marks":marks,
                "svg":svg::render(&p.graph,&drawn),"hidden":picture.hidden}));
        }
    }

    pub fn finish(self, skipped: Vec<String>) -> Value {
        let Self { audit, mut counts, unknown, bodies, missing } = self;
        counts.extend(audit.totals);
        json!({"counts":counts,"violations":audit.examples,"unknown":unknown,"skipped":skipped,"missing":missing,"bodies":bodies})
    }
}

/// Audit the gap table independently of the reasons selected for an
/// end. Include gaps inside a line where there is no room for a stroke.
impl Plan {
    /// Original event data, their occurrences and the row subgraphs.
    /// No verdicts from the intersection pass are exported here.
    pub fn inspected_paths(&self,p:&Picture)->Value {
        let proof=|slot:Option<usize>,roles:Vec<&str>,pins:&[ledger::Reason],paths:&BTreeMap<usize,Vec<lines::Visit>>| {
            let steps=paths.iter().map(|(row,v)| {
                let nodes=v.iter().map(|s|(s.point,s.jump,&s.inputs,&s.exits,&s.pins)).collect::<Vec<_>>();
                (row,nodes)
            }).collect::<Vec<_>>();
            json!([slot,pins,steps,roles])
        };
        let mut out=p.columns.iter().enumerate().map(|(c,d)|
            proof(Some(d.slot),self.graph.columns[c].marks.iter().map(|m|m.what.as_str()).collect(),&self.pins[c],&d.drawn.visits)).collect::<Vec<_>>();
        if !p.caller.is_empty() {out.push(proof(None,vec![],&self.returns(),&p.caller));}
        Value::Array(out)
    }
    /// Visits before any position is projected to a row. Indices
    /// refer to the same pins as inspected_paths, including the caller.
    pub fn evaluated(&self,groups:&BTreeMap<usize,Vec<lines::Visit>>)->Value {
        let parts=groups.iter().map(|(id,visits)| {
            let steps=visits.iter().map(|s|(s.point,s.jump,&s.inputs,&s.exits,&s.pins)).collect::<Vec<_>>();
            (id,steps)
        }).collect::<Vec<_>>();
        json!(parts)
    }
    pub fn occurrences(&self)->Value {
        let graph=&self.graph;
        let meetings=graph.nodes.iter().enumerate().filter_map(|(i,n)|
            (n.kind==super::graph_lines::rows::Kind::Meet).then_some(i)).collect::<Vec<_>>();
        let loops=graph.edges.iter().enumerate().filter_map(|(i,e)|e.2.then_some(i)).collect::<Vec<_>>();
        let storage=self.intervals.iter().zip(&graph.columns).map(|(column,rule)|{
            let mut on=false;
            column.iter().map(|q|q.state.value.stored).chain([rule.given])
                .enumerate().filter_map(|(e,v)|{
                    if on==v {None} else {on=v;Some(e)}
                }).collect::<Vec<_>>()
        }).collect::<Vec<_>>();
        json!({"tails":graph.tails,"meet":meetings,"backs":loops,"cuts":graph.cuts,"storage":storage})
    }
    /// Layout and raw values on the incoming edges, for the independent
    /// check of which ways each stretch stands for. No selected groups or
    /// verdicts. Kept out of the page unless inspection is requested.
    pub fn inspected_joins(&self,t:&checker::Table,p:&Picture)->Value {
        use checker::At;
        let mut out=Vec::new();
        for (c,col) in p.columns.iter().enumerate() {
            let d=&col.drawn;
            if d.pieces.is_empty() {continue;}
            let mut joins=BTreeMap::new();
            let values=|at| {
                let v=t.flow.certainty(&t.graph,col.slot,at);
                [v.present,v.absent,v.stored,v.ever,v.partial]
            };
            let mut paths=vec![];
            for (piece,parts) in d.pieces.iter().zip(&col.lines) {
                for &e in piece.edges.iter().chain(&piece.approaches) {
                    let Some(edge)=t.graph.edges.get(e) else {continue};
                    let n=edge.to;
                    let ways=&t.graph.nodes[n].before;
                    if ways.len()<2 {continue;}
                    joins.entry(n).or_insert_with(|| {
                        let inputs=ways.iter().map(|&w|(w,values(At::Along(w)))).collect::<Vec<_>>();
                        let loans=t.flow.loans(At::Before(n)).iter().map(|l|l.id).collect::<Vec<_>>();
                        let parts=ways.iter().map(|&e|t.flow.missing_parts(&t.graph,col.slot,At::Along(e))).collect::<Vec<_>>();
                        (inputs,values(At::Before(n)),loans,parts,t.flow.missing_parts(&t.graph,col.slot,At::Before(n)))
                    });
                }
                let spans=stretches(d,piece).into_iter().zip(parts).map(|((a,b),l)| {
                    let what=match &l.stretch {
                        rustviz_words::Stretch::Here(_)=>"here",
                        rustviz_words::Stretch::Inside{..}=>"inside",
                        rustviz_words::Stretch::Elsewhere=>"away",
                    };
                    (a,b,what,l.point(),values(l.point()))
                }).collect::<Vec<_>>();
                paths.push((piece.from,piece.to,piece.lane,d.meets[&piece.from],d.meets[&piece.to],
                    &piece.edges,&piece.approaches,spans));
            }
            if !paths.is_empty() {out.push(json!([self.slots[c],joins,paths]));}
        }
        Value::Array(out)
    }
    pub fn inspected_gaps(&self,t:&checker::Table) -> Value {
        use rustviz_words::{Fact,State,Stretch};
        let slots=t.relations.ends.iter().map(|r| {
            let s=t.borrows[r.loan].place;
            (self.column[s].map(|c|self.slots[c]),&t.vars[s].name.place)
        }).collect::<Vec<_>>();
        let gaps=self.gaps.borrow();
        let table=gaps.iter().map(|(&(c,at,row),answer)| {
            let state=&answer.status;
            let limit=if let State::Lent(_)=state {
                let fact=Fact::<()>::State(Stretch::Here(state.clone()));
                let say=rustviz_words::caption([&fact]);
                Some((say.words(),say))
            } else {None};
            (self.slots[c],at,limit,&answer.loans,row)
        }).collect::<Vec<_>>();
        let omitted=self.hidden.entries.iter().map(|(reason,e)|(e.fact,reason)).collect::<Vec<_>>();
        // The reader can distinguish a real gap from missing ink.
        // Record the actual incoming ways and the MIR stores even
        // when they are on the same row as another assignment.
        let stops=self.slots.iter().enumerate().filter_map(|(c,&s)| {
            let column=&self.graph.columns[c];
            if column.stopped.is_empty() { return None; }
            let place=&t.vars[s].key;
            let on=&self.intervals[c];
            let stopped=column.stopped.iter().map(|&e| {
                let state=&on[e].state;
                (e,&state.blocked,&state.carries)
            }).collect::<Vec<_>>();
            let joins=t.graph.nodes.iter().enumerate().filter_map(|(n,node)| {
                if node.before.len()<2 || !node.before.iter().any(|&e|on[e].state.spent()) {return None;}
                let usable=node.before.iter().copied().filter(|&e| {
                    let state=&on[e].state;
                    state.readable && !state.carries.is_empty()
                }).collect::<Vec<_>>();
                (!usable.is_empty()).then_some((n,usable))
            }).collect::<Vec<_>>();
            let stores=t.steps.iter().enumerate().filter_map(|(n,q)| {
                let k=&t.vars[q.dest()?].key;
                (k.contains(place) || place.contains(k)).then_some((n,k))
            }).collect::<Vec<_>>();
            Some((s,&column.name,column.hash,place,stopped,stores,joins))
        }).collect::<Vec<_>>();
        // A gap can exist for one column before the next
        // binding has storage. Keep that fact independent of the
        // set of lines that the drawing elected to put there.
        let idle=self.slots.iter().enumerate().flat_map(|(c,&s)| {
            self.graph.columns[c].idle.iter().copied().filter(|&e|t.source.ops.separates(e))
                .map(move|e|(s,e,t.live(s,t.graph.edges[e].to)))
        }).collect::<Vec<_>>();
        let cleanup_only=idle.iter().filter_map(|&(s,e,_)| {
            let n=t.graph.edges[e].to;
            let v=&t.vars[s];
            t.relations.cleanup_only.contains(&(n,s)).then_some((s,e,t.flow.local_live(s,n),&v.key))
        }).collect::<Vec<_>>();
        let mut unstored=Vec::new();
        for (i,at) in t.source.ops.positions(&t.graph) {
            let cut=&t.source.ops.cuts[i];
            if cut.first>cut.last {continue;}
            for &s in &self.slots {
                if !t.flow.certainty(&t.graph,s,at).stored {
                    unstored.push((s,i,t.graph.point(at)));
                }
            }
        }
        json!({"slots":slots,"states":table,"omitted":omitted,"stops":stops,"unstored":unstored,"idle":idle,"cleanup_only":cleanup_only})
    }
}
