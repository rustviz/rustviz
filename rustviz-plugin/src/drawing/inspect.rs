//! Inspect the marks before the SVG renderer assigns any coordinates.
use super::*;
use super::graph_lines::{lines,svg,strokes::stretches};
use crate::{checker::{self,inventory::owners},portable,working_on};
use rustc_middle::ty::TyCtxt;
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub(crate) fn inspect(tcx:TyCtxt<'_>,full:bool) -> Value {
    let mut audit=super::structure::Audit::default();
    let mut counts = BTreeMap::<String,usize>::new();
    let mut unknown=vec![];
    let mut skipped=vec![];
    let mut bodies=vec![];
    let mut missing=BTreeMap::<String,usize>::new();
    for def in owners(tcx) {
        working_on(Some(def));
        if let Some(reason)=portable::left_out(tcx,def) {
            skipped.push(format!("{} {reason:?}",tcx.def_path_str(def)));
            continue;
        }
        let t=checker::read(tcx,def);
        let mut p=project(&t);
        for a in &t.steps {
            if let Some(cause) = a.unlisted { *missing.entry(format!("{cause:?}")).or_default()+=1; }
        }
        if full {
            let file = tcx.sess.source_map().lookup_source_file(t.source.span.lo());
            if let Some(src) = &file.src {
                let data:Vec<_> = src.lines().collect();
                for (row,_,s) in &mut p.graph.source {
                    if let Some(text)=data.get(row.saturating_sub(1)) { *s=text.to_string(); }
                }
            }
        }
        let picture=p.draw(&t);
        audit.body(&t,&p,&picture);
        for fact in &picture.unpaired { unknown.push((t.name.clone(),format!("missing endpoint {fact:?}"))); }
        for (r,&n) in &picture.hidden.by { *counts.entry(format!("hidden.{r:?}")).or_default()+=n; }
        let mut marks=vec![];
        let mut positions=vec![];
        let mut record = |label:String,kind:&str,first:usize,last:usize,mark:&Mark| {
            let text=mark.text();
            if text.is_empty() { unknown.push((t.name.clone(),format!("{label} {kind} L{first}-{last}"))); }
            for sentence in &text {
                let w=sentence.claim.wording();
                *counts.entry(format!("kind.{}",w.number())).or_default()+=1;
                *counts.entry(format!("word.{}",w.id())).or_default()+=1;
            }
            *counts.entry(format!("mark.{kind}")).or_default()+=1;
            let words=rustviz_words::print(&text);
            if full { marks.push(json!([first,last,label,kind,words,mark])); }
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
                    record(d.name.clone(),"line",first,last,m);
                    if full {
                        let r=&m.causes[0];
                        let slot=col.slot;
                        let st=t.state(slot,checker::At::Before(r.at));
                        positions.push(json!([first,last,slot,t.vars[slot].label,t.vars[slot].row,r.at,r.way,
                            [st.readable,st.writable,st.movable,st.assignable],r.text[0],piece.edges]));
                    }
                }
            }
        }
        for a in &picture.arrows {
            let n=a.at;
            let label=|tip| match tip {
                End::Dot(c,_)=>picture.columns[c].drawn.name.clone(),
                End::Call(q)=>explain::call_name(&t,q),
                End::Caller=>"caller".to_string(),
            };
            record(format!("{} → {}",label(a.from),label(a.to)),"arrow",t.source.sites[n].row,t.source.sites[n].row,&a.mark);
        }
        if full {
            let drawn:Vec<_> = picture.columns.into_iter().map(|c| c.drawn).collect();
            bodies.push(json!({"name":t.name,"ledger":p.ledger,"arrows":picture.arrows,
                "positions":positions,"graph":p.graph.to_text(),"lines":lines::to_text(&drawn),"marks":marks,
                "svg":svg::render(&p.graph,&drawn),"hidden":picture.hidden}));
        }
    }
    working_on(None);
    counts.extend(audit.totals);
    json!({"counts":counts,"violations":audit.examples,"unknown":unknown,"skipped":skipped,"missing":missing,"bodies":bodies})
}
