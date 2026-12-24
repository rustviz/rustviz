//! The outside strand belongs to the *reference*. Its geometry can run
//! past a reassignment, or alongside several lanes. A claim about its
//! target has to hold on every active stretch that the pointer covers.
use super::{explain,graph_lines::{lines::Drawn,strokes},ledger::*,plan::Line};
use crate::checker::{At,Slot,Table};
use rustviz_words::{Stretch,State};
use std::collections::{BTreeMap,BTreeSet};

#[derive(Clone,Debug)]
pub(crate) struct Section {
    pub above:usize,
    pub below:usize,
    pub line:Line,
    pub points:BTreeSet<At>,
}

/// Sweep the pieces of the *same column*. Split the outside strand
/// where the common answer changes, keeping all its supporting points.
pub(super) fn sections(t:&Table,s:Slot,d:&Drawn,lines:&[Vec<Line>]) -> Vec<Section> {
    if t.vars[s].ty.reference.is_none() {return vec![];}
    let mut edges=BTreeMap::<usize,Vec<(bool,usize,usize)>>::new();
    for (i,p) in d.pieces.iter().enumerate().filter(|(_,p)|strokes::bracketed(p)) {
        for (j,(a,b)) in strokes::stretches(d,p).into_iter().enumerate() {
            if a>=b {continue;}
            edges.entry(a).or_default().push((true,i,j));
            edges.entry(b).or_default().push((false,i,j));
        }
    }
    let mut out=Vec::<Section>::new();
    let mut active=BTreeSet::new();
    let mut cuts=edges.into_iter().peekable();
    while let Some((above,changes))=cuts.next() {
        for (start,i,j) in changes {
            if start {active.insert((i,j));} else {active.remove(&(i,j));}
        }
        let Some(&(below,_))=cuts.peek() else {break};
        if active.is_empty() {continue;}
        let all=||active.iter().map(|&(i,j)|&lines[i][j]);
        let point=Line::point;
        let mut points=all().filter(|l|matches!(l.stretch,Stretch::Here(_))).map(point).collect::<BTreeSet<_>>();
        let stretch=if points.is_empty() {
            points.extend(all().map(point));
            if all().any(|l|matches!(l.stretch,Stretch::Inside {..})) {
                Stretch::Inside {above,below}
            } else {Stretch::Elsewhere}
        } else {
            let mut states=points.iter().map(|&at|explain::reference(t,s,at));
            let first=states.next().unwrap();
            let same=states.all(|x|x==first);
            let common=if same {first}
                else if points.iter().any(|&at|!t.flow.value(&t.graph,s,at).whole()) {
                    State::Empty {what:explain::name(t,s),may:true}
                } else {explain::held(t,s)};
            Stretch::Here(common)
        };
        let key=|above|Key::Strand {slot:s,above,below};
        if let Some(prev)=out.last_mut().filter(|p|p.below==above && p.line.stretch==stretch) {
            prev.below=below;
            prev.points.extend(points);
            prev.line.site.fact=key(prev.above);
        } else {
            let first=points.first().unwrap();
            let (n,e)=(first.point(&t.graph),first.way());
            let site=Evidence::new(t,key(above),n,e);
            out.push(Section {above,below,line:Line {site,stretch},points});
        }
    }
    out
}
