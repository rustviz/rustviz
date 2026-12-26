//! A column from the control-flow graph: its strokes,
//! its dots, and what the arrows need to find the dots. Nothing here decides
//! what is drawn; that is said by the pieces and dots alone.
use super::*;
use crate::plan::Shown;

use crate::graph_lines::strokes::{brackets_at, strokes_at, Brush, Stroke};
use crate::data::LineState;

type Xy = (f64, f64);

/// How far from its middle each side of a hollow line lies.
const SIDE: f64 = 1.75;

fn points<'a>(p:impl IntoIterator<Item=&'a Xy>) -> String { p.into_iter().map(|(x, y)| format!("{x},{y}")).collect::<Vec<_>>().join(" ") }

/// The same line, `by` to its left (seen along it), its corners joined.
fn beside(p: &[Xy], by: f64) -> Vec<Xy> {
    let unit = |a: Xy, b: Xy| { let (x, y) = (b.0 - a.0, b.1 - a.1); let l = x.hypot(y).max(1e-9); (x / l, y / l) };
    (0..p.len()).map(|i| {
        let before = (i > 0).then(|| unit(p[i - 1], p[i]));
        let after = (i + 1 < p.len()).then(|| unit(p[i], p[i + 1]));
        let (a, b) = (before.or(after).unwrap_or((0.0, 1.0)), after.or(before).unwrap_or((0.0, 1.0)));
        // Along the bisector, as far as both sides stay `by` away.
        let (n, m) = ((-a.1, a.0), (-b.1, b.0));
        let half = (n.0 + m.0, n.1 + m.1);
        let far = by / (1.0 + n.0 * m.0 + n.1 * m.1).max(0.2);
        let at = (p[i].0 - half.0 * far, p[i].1 - half.1 * far);
        ((at.0 * 100.0).round() / 100.0, (at.1 * 100.0).round() / 100.0)
    }).collect()
}

/// Cut the hit path at the actual row height, including when the
/// change is in one of the long sloping ends of a reference strand.
fn rail_section(points:[Xy;4],top:f64,bottom:f64) -> String {
    let at=|y:f64| {
        let [(x0,y0),(x1,y1),(x2,y2),(x3,y3)]=points;
        if y<=y0 {x0}
        else if y>=y3 {x3}
        else if y<y1 {x0+(x1-x0)*(y-y0)/(y1-y0)}
        else if y>y2 {x2+(x3-x2)*(y-y2)/(y3-y2)}
        else {x1}
    };
    let mut path=format!("M {} {}",at(top),top);
    for &(x,y) in &points[1..3] {
        if top<y && y<bottom {path.push_str(&format!(" L {x} {y}"));}
    }
    path.push_str(&format!(" L {} {}",at(bottom),bottom));
    path
}

/// A caption can span several intervals with the same answer on
/// different paths. Compare *all* of the intervals, before grouping.
fn breaks(c:&Shown) -> BTreeSet<usize> {
    use crate::graph_lines::strokes::{bracketed,stretches};
    use crate::plan::At;
    use rustviz_words::Stretch;
    let d = &c.drawn;
    let mut changes = BTreeMap::<usize,Vec<_>>::new();
    for (i,p) in d.pieces.iter().enumerate().filter(|(_,p)|bracketed(p)) {
        for (j,(a,b)) in stretches(d,p).into_iter().enumerate() {
            if a>=b {continue;}
            changes.entry(a).or_default().push((true,i,j));
            changes.entry(b).or_default().push((false,i,j));
        }
    }
    let mut active = BTreeSet::new();
    let mut live = Vec::new();
    let mut cuts = BTreeSet::new();
    for (row,events) in changes {
        for (start,i,j) in events {
            if start {active.insert((i,j));} else {active.remove(&(i,j));}
        }
        // Only when there is no active reading does the caption
        // speak for the paths waiting beside this code.
        let here = |i:usize,j:usize| matches!(c.lines[i][j].stretch,Stretch::Here(_));
        let readable = active.iter().any(|&(i,j)|here(i,j));
        let mut sites = Vec::new();
        for &(i,j) in &active {
            if readable && !here(i,j) {continue;}
            match c.lines[i][j].point() {
                At::Before(n) => sites.extend(d.paths.before(n)),
                At::Along(e) => sites.extend(d.paths.along(e)),
                At::Entering(_,n) => d.paths.entering(&d.pieces[i], n, &mut sites),
            }
        }
        if !live.is_empty() && !sites.is_empty() {
            live = d.paths.continuing(live,&sites);
            if !live.is_empty() {continue;}
            cuts.insert(row);
        }
        live = sites;
    }
    cuts
}

/// Leave four ordinary dash gaps at a change of path. The pointer
/// regions still meet at the original row and both slants remain.
fn rail_path(points:[Xy;4], cuts:impl Iterator<Item=f64>) -> String {
    let [p,q,r,s] = points;
    let mut start = p.1;
    let mut path = vec![];
    for row in cuts {
        let cut = row.max(q.1+6.).min(r.1-6.);
        path.push(rail_section(points,start,cut-6.));
        start = cut+6.;
    }
    path.push(rail_section(points,start,s.1));
    path.join(" ")
}

#[test]
fn a_target_can_change_on_the_slant() {
    let p=[(20.,10.),(40.,50.),(40.,80.),(20.,120.)];
    assert_eq!(rail_section(p,10.,30.),"M 20 10 L 30 30");
    assert_eq!(rail_section(p,30.,100.),"M 30 30 L 40 50 L 40 80 L 30 100");
    assert_eq!(rail_section(p,100.,120.),"M 30 100 L 20 120");
}

/// The words of `data-rv-state` for a stroke.
fn state(stroke:&Stroke) -> State {
    // A path which is waiting has no state, including on a
    // segment otherwise painted as unusable, partial or lent.
    if stroke.waits {
        return State::FullPrivilege { s: LineState::Gray };
    }
    let s=LineState::Full;
    match stroke.brush {
        Brush::Solid=>State::FullPrivilege { s },
        Brush::Hollow=>State::PartialPrivilege { s },
        Brush::Lent=>State::RevokedPrivilege,
        Brush::Part|Brush::Unusable=>State::FullPrivilege { s:LineState::Uninit },
    }
}

fn paint_run(s:&Stroke, hash:u64, ink:&mut String) {
    let dash = |d: &str| if d.is_empty() { String::new() } else { format!(" stroke-dasharray: {d};") };
    let waits = if s.waits { "9 5" } else { "" };
    let line = |class: &str, p: &[Xy], dash: String| format!("<polyline data-hash=\"{hash}\" class=\"{class}\" points=\"{}\" style=\"fill: none; stroke-linejoin: round;{dash}\"/>", points(p));
    let draw = |p:&[Xy]| match s.brush {
        Brush::Solid => line("solid", p, dash(waits)),
        Brush::Hollow | Brush::Unusable => {
            let dashes = if s.waits || s.brush == Brush::Hollow { waits } else { "4 4" };
            [-SIDE, SIDE].map(|by| line("hollow", &beside(p, by), dash(dashes))).concat()
        }
        Brush::Lent => line("lent", p, dash(waits)),
        Brush::Part => line("part", p, dash(waits)),
    };
    for leg in &s.inlets {ink.push_str(&draw(leg));}
    ink.push_str(&draw(&s.points));
}

/// A leg enters the main stroke just below a join. Visit it in
/// both directions so one continuous pointer path covers the whole
/// drawing, including when several legs meet at the same height.
fn pointer_path(runs:&[Stroke])->Vec<Xy> {
    let mut path=vec![runs[0].points[0]];
    for run in runs {
        let mut legs=run.inlets.iter().peekable();
        for &end in &run.points[1..] {
            while let Some(&[arm,join])=legs.next_if(|leg|leg[1].1<=end.1) {
                if path.last()!=Some(&join) {path.push(join);}
                path.extend([arm,join]);
            }
            if path.last()!=Some(&end) {path.push(end);}
        }
        debug_assert!(legs.next().is_none());
    }
    path
}

fn contact((x,y):Xy)->(i64,i64) { (x.round() as i64,y.round() as i64) }

fn starts(s:&Stroke)->impl Iterator<Item=Xy> + '_ {
    std::iter::once(s.points[0]).chain(s.inlets.iter().map(|leg|leg[0]))
}

/// A change of claim at an ordinary contact on a binding has to fit
/// one execution. An event, fork, join or waiting interval is itself
/// a visible boundary. Test the raw intervals, before coalescing all
/// the consecutive ones that say the same thing.
fn changes(c:&Shown, strokes:&[Stroke], x:&dyn Fn(usize)->f64, y:&dyn Fn(usize)->f64) -> BTreeSet<(i64,i64)> {
    use rustviz_words::Stretch;
    use crate::plan::At;
    let d=&c.drawn;
    let mut ends=BTreeMap::<_,(Vec<_>,Vec<_>)>::new();
    for s in strokes {
        ends.entry(contact(*s.points.last().unwrap())).or_default().0.push(s);
        for p in starts(s) {
            ends.entry(contact(p)).or_default().1.push(s);
        }
    }
    for dot in &d.dots { ends.remove(&contact((x(dot.lane),y(dot.row)))); }
    let line=|s:&Stroke|&c.lines[s.of.0][s.of.1];
    let sites=|s:&Stroke|match line(s).point() {
        At::Before(n)=>d.paths.before(n).to_vec(),
        At::Along(e)=>d.paths.along(e).to_vec(),
        At::Entering(_,n)=>{
            let mut sites=vec![];
            d.paths.entering(&d.pieces[s.of.0],n,&mut sites);
            sites
        }
    };
    let mut cuts=BTreeSet::new();
    for (at,(a,b)) in ends {
        let ([top],[bottom])=(a.as_slice(),b.as_slice()) else {continue};
        let (above,below)=(&line(top).stretch,&line(bottom).stretch);
        if !matches!((above,below),(Stretch::Here(_),Stretch::Here(_))) || above.same_claim(below) {
            continue;
        }
        let (left,right)=(sites(top),sites(bottom));
        if !left.is_empty() && !right.is_empty() &&
            d.paths.continuing(left.clone(),&right).is_empty() &&
            d.paths.continuing(right,&left).is_empty() {
            cuts.insert(at);
        }
    }
    cuts
}

/// A path that splits in one column can be shared by several paths
/// elsewhere. Even after agreeing on the sides, not all such graphs
/// have a planar drawing with their rows fixed. Leave a clear opening
/// on one of the crossing legs. Do this for the pointer and ink alike.
fn crossings(sections:&[(Vec<Stroke>,drawing::Mark)], changes:&BTreeSet<(i64,i64)>) -> Vec<String> {
    use crate::svg::arrow_layout::{cross,seg_cross_pt};
    let mut legs=Vec::new();
    for (i,(runs,_)) in sections.iter().enumerate() {
        for s in runs {
            legs.extend(s.points.windows(2).map(|p|(i,(p[0],p[1]))));
            legs.extend(s.inlets.iter().map(|&[a,b]|(i,(a,b))));
        }
    }
    legs.sort_by(|(_,a),(_,b)|a.0.1.total_cmp(&b.0.1));
    let mut cuts=vec![Vec::new();sections.len()];
    for (i,(runs,_)) in sections.iter().enumerate() {
        for run in runs {
            let ends=starts(run).chain(run.points.last().copied());
            cuts[i].extend(ends.filter(|&p|changes.contains(&contact(p))));
        }
    }
    for (k,&(i,a)) in legs.iter().enumerate() {
        for &(j,b) in &legs[k+1..] {
            if b.0.1>=a.1.1 {break;}
            if i==j || !cross(a,b) {continue;}
            let Some(p)=seg_cross_pt(a,b) else {continue;};
            // Keep the short end of a branch visible. Take the gap
            // out of the leg with more room on either side.
            let dist=|(x,y):Xy|(x-p.0).hypot(y-p.1);
            let room=|(u,v)|dist(u).min(dist(v));
            cuts[if room(a)>room(b) {i} else {j}].push(p);
        }
    }
    let (right,bottom)=legs.iter().flat_map(|&(_, (a,b))|[a,b])
        .fold((0f64,0f64),|(x,y),(u,v)|(x.max(u+12.),y.max(v+12.)));
    cuts.iter().map(|ps|openings(ps,right,bottom)).collect()
}

/// Disjoint subpaths in an even-odd clip. Two close crossings must
/// not cancel each other's openings.
fn openings(cuts:&[Xy], right:f64, bottom:f64) -> String {
    use std::fmt::Write;
    if cuts.is_empty() {return String::new();}
    let mut path=format!("M0,0H{right}V{bottom}H0Z");
    let mut ys=cuts.iter().flat_map(|&(_,y)|[y-6.,y+6.]).collect::<Vec<_>>();
    ys.sort_by(f64::total_cmp);
    ys.dedup();
    for span in ys.windows(2) {
        let (a,b)=(span[0],span[1]);
        let mut xs=cuts.iter().filter(|&&(_,y)|y-6.<b && a<y+6.).map(|p|p.0).collect::<Vec<_>>();
        xs.sort_by(f64::total_cmp);
        let mut rest=xs.into_iter().peekable();
        while let Some(x)=rest.next() {
            let mut edge=x+6.;
            while let Some(next)=rest.next_if(|&v|v-6.<=edge) {edge=next+6.;}
            let left=x-6.;
            write!(path,"M{left},{a}H{edge}V{b}H{left}Z").unwrap();
        }
    }
    attribute("style",&format!("clip-path:path(evenodd,'{path}') view-box"))
}

fn attribute(name:&str,value:&str) -> String {
    format!(" {name}=\"{value}\"")
}

#[test]
fn nearby_crossings_leave_one_clear_opening() {
    let cuts=[(50.,60.),(58.,60.)];
    let clip=openings(&cuts,120.,120.);
    assert!(clip.contains("M44,54H64V66H44Z"));
    assert_eq!(clip.matches('M').count(),2);
    assert!(openings(&[],120.,120.).is_empty());
}

/// The waiting path keeps its own ink on either side of a dot.
/// One pointer target follows all of it, including a change of pen.
fn paint(runs:&[Stroke], hash:u64, rv:&str, interactive:bool, clip:&str)->String {
    let s=&runs[0];
    let mut ink=String::new();
    for run in runs { paint_run(run,hash,&mut ink); }
    if !interactive {
        return format!("        <g data-rv-hover=\"\"{rv}{clip}>{ink}</g>\n");
    }
    let path=pointer_path(runs);
    let dim = if s.dim { attribute("opacity","0.4") } else { String::new() };
    format!("        <g class=\"tooltip-trigger\" data-rv-hover=\"\"{rv}{dim}{clip}>{ink}<polyline points=\"{}\" style=\"fill: none; stroke: transparent; stroke-width: 7px; pointer-events: stroke;\"/></g>\n", points(&path))
}

/// A dot's events by the names the page uses.
fn events(what: &BTreeSet<String>, owns: bool) -> Vec<&'static str> {
    what.iter().filter_map(|w| Some(match w.as_str() {
        "param" => "parameter",
        "init" | "change" => "acquire",
        "move" | "part" => rv_attrs::MOVE,
        "copy" => "duplicate",
        "lend" | "borrow" => "borrow",
        "back" | "gives" => "return",
        "guard" | "raw" | "use" => "use",
        "old" | "old-if" => "drop",
        "test" => "test",
        "scope" | "drop" | "drop-if" => if owns { "owner_go_out_of_scope" } else { "ref_go_out_of_scope" },
        "never" => "no_drop",
        _ => return None,
    })).collect::<BTreeSet<_>>().into_iter().collect()
}

/// In a waiting lane both unavailable and read-only values have
/// the same pair of long dashes. The stroke still carries its own
/// state at each gap, including which way actually has the value.
fn pen(s:&Stroke)->Brush {
    match s.brush {
        Brush::Unusable if s.waits=>Brush::Hollow,
        other=>other,
    }
}

/// Follow a single claim through dots. A branch may move sideways
/// to make room for another branch. Where a lane splits or joins,
/// only an unambiguous continuation belongs to the same stroke.
fn stretches(c:&Shown, mut strokes:Vec<Stroke>)->Vec<(Vec<Stroke>,drawing::Mark)> {
    let line=|s:&Stroke|&c.lines[s.of.0][s.of.1];
    let d=&c.drawn;
    let follows=|a:&Stroke,b:&Stroke| {
        a.rows.1==b.rows.0 && a.points.last()==b.points.first() &&
            a.waits==b.waits && a.dim==b.dim && (a.waits || a.brush==b.brush) &&
            line(a).stretch.same_claim(&line(b).stretch)
    };
    strokes.sort_by_key(|s|s.rows.0);
    let mut nodes=BTreeMap::<(usize,bool),(Vec<&Stroke>,Vec<&Stroke>)>::new();
    for s in &strokes {
        let p=&d.pieces[s.of.0];
        // The main continuation and side trips have distinct marks
        // even when sharing an order changes their physical positions.
        let side=d.side.get(s.of.0).copied().unwrap_or(p.lane!=0);
        if s.rows.0==d.rows[&p.from] {
            nodes.entry((p.from,side)).or_default().1.push(s);
        }
        if s.rows.1==d.rows[&p.to] {
            nodes.entry((p.to,side)).or_default().0.push(s);
        }
    }
    let mut prior=BTreeMap::new();
    for (ends,starts) in nodes.values() {
        for b in starts {
            let mut matches=ends.iter().filter(|a|follows(a,b));
            let Some(a)=matches.next() else {continue};
            if matches.next().is_none() && starts.iter().filter(|s|follows(a,s)).nth(1).is_none() {
                prior.insert(b.of,a.of);
            }
        }
    }
    let mut sections=Vec::<(Vec<Stroke>,drawing::Mark)>::new();
    let mut tails=BTreeMap::new();
    for s in strokes {
        let (piece,k)=s.of;
        let prev=if k>0 {Some((piece,k-1))}else{prior.get(&s.of).copied()};
        let mut mark=line(&s).mark();
        for cause in &mut mark.causes {
            cause.site.interval=Some((ModelRow(s.rows.0),ModelRow(s.rows.1)));
        }
        if let Some(i)=prev.and_then(|p|tails.remove(&p)) {
            let (runs,why):&mut (Vec<Stroke>,drawing::Mark)=&mut sections[i];
            let above=runs.last_mut().unwrap();
            if follows(above,&s) {
                tails.insert(s.of,i);
                if pen(above)==pen(&s) {
                    above.points.extend(s.points.into_iter().skip(1));
                    above.inlets.extend(s.inlets);
                    above.rows.1=s.rows.1;
                } else {
                    runs.push(s);
                }
                why.causes.append(&mut mark.causes);
                continue;
            }
        }
        tails.insert(s.of,sections.len());
        sections.push((vec![s],mark));
    }
    sections
}

#[cfg(test)]
mod line_targets {
    use super::*;
    use crate::graph_lines::lines::{Drawn, Piece, State as Value};
    use crate::plan::{At, Evidence, Key, Line};
    use rustviz_words::Stretch;

    // Deliberately give the same screen coordinates to different nodes.
    fn example(paths:&[(usize,usize,usize,usize,usize,Brush)]) -> Vec<(Vec<Stroke>,drawing::Mark)> {
        let mut c=Shown {slot:0, drawn:Drawn::default(), header:Default::default(),
            lines:vec![], strand:vec![], dots:vec![]};
        let mut parts=vec![];
        for (i,&(from,to,top,bottom,lane,brush)) in paths.iter().enumerate() {
            c.drawn.rows.insert(from,top);
            c.drawn.rows.insert(to,bottom);
            c.drawn.pieces.push(Piece {from,to,lane,state:Value::NOTHING, rows:Default::default(),
                edges:Default::default(), approaches:Default::default(), passes:Default::default()});
            c.lines.push(vec![Line {stretch:Stretch::Elsewhere,site:Evidence { spot:crate::plan::Spot::Step,individual:None,supplier:None,copied:None,
                piece:None, entering:false, interval:None, sign:None, fact:Key::Line(0,At::Before(i)),
                at:i, way:None, arms:vec![],row:top,jump:None,
            }}]);
            parts.push(Stroke {of:(i,0), rows:(top,bottom), brush, waits:true, dim:false,
                points:vec![(5.,top as f64),(5.,bottom as f64)], inlets:vec![]});
        }
        stretches(&c,parts)
    }

    #[test]
    fn one_pointer_path_reaches_every_incoming_leg() {
        let mut lines=example(&[(5,7,1,31,2,Brush::Hollow),(7,8,31,61,1,Brush::Part)]);
        let runs=&mut lines[0].0;
        runs[0].inlets=vec![
            [(30.,1.),(5.,11.)],[(55.,1.),(5.,11.)],
        ];
        runs[1].inlets=vec![[(30.,31.),(5.,41.)]];
        assert_eq!(pointer_path(runs),[
            (5.,1.),(5.,11.),(30.,1.),(5.,11.),(55.,1.),(5.,11.),
            (5.,31.),(5.,41.),(30.,31.),(5.,41.),(5.,61.),
        ]);
        let visible=paint(runs,1,"",true,"");
        assert_eq!(visible.matches("pointer-events: stroke").count(),1);
        assert_eq!(visible.matches("tooltip-trigger").count(),1);
        let silent=paint(runs,1,"",false,"");
        assert!(!silent.contains("transparent"));
        assert!(!silent.contains("tooltip-trigger"));
    }

    #[test]
    fn a_break_reaches_the_side_leg_of_a_longer_line() {
        let mut lines=example(&[(5,7,1,31,1,Brush::Hollow),(7,8,31,61,1,Brush::Hollow)]);
        assert_eq!(lines[0].0.len(),1);
        lines[0].0[0].inlets.push([(30.,31.),(5.,41.)]);
        let cuts=BTreeSet::from([contact((30.,31.))]);
        assert_eq!(crossings(&lines,&cuts),[openings(&[(30.,31.)],42.,73.)]);
    }

    #[test]
    fn a_waiting_arm_can_move_sideways_and_change_ink() {
        let lines=example(&[(7,8,2,3,1,Brush::Part),(5,7,1,2,2,Brush::Hollow)]);
        let [(runs,why)]=lines.as_slice() else {panic!("one target expected")};
        let svg=paint(runs,1,"",true,"");
        assert_eq!(svg.matches("tooltip-trigger").count(),1);
        assert_eq!(svg.matches("class=\"hollow\"").count(),2);
        assert_eq!(svg.matches("class=\"part\"").count(),1);
        assert!(svg.contains("points=\"5,1 5,2 5,3\""));
        assert_eq!(why.causes.len(),2);
        assert_eq!(why.causes[0].site.interval,Some((ModelRow(1), ModelRow(2))));
        assert_eq!(why.causes[1].site.interval,Some((ModelRow(2), ModelRow(3))));
        assert_eq!(why.text().bullets()[0].inputs,[0,1]);
    }

    #[test]
    fn a_meeting_on_screen_needs_one_continuation_in_the_graph() {
        let before=(1,2,1,2,1,Brush::Solid);
        let after=(2,4,2,3,1,Brush::Solid);
        assert_eq!(example(&[before,after]).len(),1);
        assert_eq!(example(&[before,(3,4,2,3,1,Brush::Solid)]).len(),2);
        assert_eq!(example(&[before,after,(3,2,1,2,2,Brush::Solid)]).len(),3);
        assert_eq!(example(&[before,after,(2,5,2,3,2,Brush::Solid)]).len(),3);
    }
}

/// A waiting line makes no assertion about a binding. Its input is the
/// code it passes over. A single gap has only endpoints, so favour the
/// expression naming the column, then a written row over punctuation.
fn passed_code(
    ctx: &RenderCtx,
    visible: &BTreeMap<ModelRow, SvgRow>,
    hash: u64,
    first: ModelRow,
    last: ModelRow,
) -> Option<drawing::Piece> {
    let mut inside: Option<drawing::Piece> = None;
    let mut edge = None;
    for (&row, _) in visible.range(first..=last) {
        let line = ctx.code.0.get(&row.0)?;
        let text = &line.text;
        if text.trim().is_empty() { continue; }
        let start = ctx.starts[row.0-1];
        let piece = drawing::Piece(start+text.len()-text.trim_start().len(), start+text.trim_end().len());
        if first < row && row < last {
            inside.get_or_insert(piece).1 = piece.1;
        } else {
            let names = line.words.iter().any(|word| !word.function && word.hash == hash);
            let letters = text.chars().filter(|c| c.is_alphanumeric()).count();
            let rank = (names, letters, row);
            if edge.as_ref().is_none_or(|&(prior, _)| rank > prior) {
                edge = Some((rank, piece));
            }
        }
    }
    inside.or_else(|| edge.map(|(_, p)| p))
}

/// One source and one number for the entire claim, including adjacent
/// intervals joined into a longer line. Keep the compiler sites and the
/// identities of the individual intervals.
fn stretch_mark(
    rs: &RenderState<'_>,
    hash: u64,
    top: usize,
    bottom: usize,
    mut mark: drawing::Mark,
) -> drawing::Mark {
    use rustviz_words::{Fact, Stretch};
    let mut passed = None;
    for r in &mut mark.causes {
        if !rs.plan_only && matches!(r.data, Fact::State(Stretch::Elsewhere)) {
            let piece = passed.get_or_insert_with(|| {
                let rows = rs.vd.svg_rows();
                passed_code(rs.rctx, &rs.display, hash, rows.model_row(SvgRow(top)), rows.model_row(SvgRow(bottom)))
            });
            if piece.is_some() { r.site.piece = *piece; }
        }
    }
    mark
}

#[cfg(test)]
mod passing {
    use super::*;

    #[test]
    fn use_only_written_rows_in_a_skipped_band() {
        let mut ctx = RenderCtx::default();
        let input = ["if c {", "\tuse_α();", "hidden();", "    next();  ", "}", ""];
        let mut visible = BTreeMap::new();
        let mut file = String::new();
        for (n, text) in input.iter().enumerate() {
            ctx.starts.push(file.len());
            file.push_str(text);
            file.push('\n');
            if n != 2 { visible.insert(ModelRow(n+1), SvgRow(2*n+1)); }
        }
        ctx.code = crate::code::CodeLines::new(&input.iter().enumerate()
            .map(|(n,t)| (n+1, t.to_string())).collect());
        let pick = |a, b| {
            let drawing::Piece(start, end) = passed_code(&ctx, &visible, 1, ModelRow(a), ModelRow(b)).unwrap();
            &file[start..end]
        };
        assert_eq!(pick(1,5), "use_α();\nhidden();\n    next();");
        // Hidden rows inside a piece are elided by Written::segments.
        assert_eq!(pick(1,4), "use_α();");
        assert_eq!(pick(4,5), "next();");
        assert_eq!(pick(4,4), "next();");
        assert_eq!(pick(5,6), "}");
    }
}

/// Draws the columns of every body and says where their dots are.
pub(super) fn draw(rs: &mut RenderState<'_>) {
    for body in rs.bodies {
        for (n, c) in body.graph.columns.iter().enumerate() { column(rs, body, n, c); }
    }
}

fn column(rs: &mut RenderState<'_>, body: &SingleBody, n: usize, c: &Shown) {
    let d = &c.drawn;
    let Some(data) = rs.layout.get(&d.hash) else { return };
    if d.pieces.is_empty() && d.dots.is_empty() { return; }
    let (hash, index) = (d.hash, body.function.body);
    // (A row the author hid has no place: its marks stand on the next one.)
    let place = |row: usize| rs.display.range(ModelRow(row)..).next().or_else(|| rs.display.range(..ModelRow(row)).next_back()).map(|(_, &SvgRow(r))| r).unwrap_or(1);
    let y = |row: usize| get_y_axis_pos(place(row)) as f64;
    let x = |lane: usize| (data.x_val + lane as i64 * layout::BRANCH_WEIGHT) as f64;
    let owner_key = if data.is_struct_group { data.owner as i64 } else { -1 };
    let is_member = data.is_struct_group && data.is_member;
    let owns = d.reference == "own";

    let name = &d.name;
    let mut ink = String::new();
    let holders = rs.rctx.columns.get(&hash).filter(|_| !owns)
        .map_or(&[][..], |(_, p)| p.as_slice());
    let writes = c.dots.iter().map(|m| Writes::of(m, holders)).collect::<Vec<_>>();
    let combined = |w: Writes| w.binding && w.referent;
    let paired_at = |row| d.dots.iter().zip(&writes)
        .any(|(dot,w)| dot.row==row && combined(*w));
    let receives_head = |k| body.graph.arrows.iter()
        .any(|arrow| arrow.to==crate::plan::End::Dot(n,k));
    let offset = |a,b| {
        let enters = d.dots.iter().zip(&writes).enumerate()
            .any(|(k,(dot,w))| {
                let interior = a < dot.row && dot.row < b;
                let end = (a==dot.row || b==dot.row) && combined(*w);
                w.referent && (interior || end) && receives_head(k)
            });
        if enters { 24.0 } else { 15.0 }
    };
    let strands = brackets_at(d, &x, &y, &offset, &paired_at);
    // Choose the anchor before constructing the lines or routing any
    // arrows. A continuing binding keeps its stroke beside a write.
    // A line that ends (possibly just in this arm) must reach its dot.
    let position = |k:usize| {
        let dot=&d.dots[k];
        let (left, height) = (x(dot.lane), y(dot.row));
        let w = writes[k];
        let paired = combined(w);
        let side = strands.iter().find(|b| {
            let [first,p,q,last] = b.points;
            if paired { first.1 <= height && height <= last.1 }
            else { p.1 <= height && height <= q.1 }
        });
        let right = side.map(|b| b.points[1].0);
        // Even a column lasting only one row can have both roles.
        let cx = if paired { right.unwrap_or_else(|| x(d.lanes.saturating_sub(1)) + 24.) }
            else if w.referent { right.unwrap_or(left) }
            else { left };
        (cx, paired.then_some(left as i64))
    };
    let mut arrivals=BTreeSet::new();
    let mut departures=BTreeSet::new();
    let mut moved=BTreeMap::new();
    for (k,dot) in d.dots.iter().enumerate() {
        let (cx,binding)=position(k);
        if binding.is_none() && cx!=x(dot.lane) {
            moved.insert((dot.row,dot.lane),cx);
        }
    }
    if !moved.is_empty() {
        for (i,p) in d.pieces.iter().enumerate() {
            let last=*d.landings.get(&i).unwrap_or(&d.meets[&p.to]);
            arrivals.insert((d.rows[&p.to],last));
            departures.insert((d.rows[&p.from],d.meets[&p.from]));
            for &lane in d.inlets.get(&p.from).into_iter().flatten() {
                departures.insert((d.rows[&p.from],lane));
            }
        }
        moved.retain(|p,_| !(arrivals.contains(p) && departures.contains(p)));
    }
    let anchor=|row,lane|moved.get(&(row,lane)).copied().unwrap_or_else(|| x(lane));
    let strokes=strokes_at(d,&x,&y,&anchor);
    // Arrow layout uses exactly the unjoined segments, in their
    // original order, including the inlets at a meeting of paths.
    for s in &strokes {
        rs.strokes.extend(s.inlets.iter().map(|p|(p[0],p[1])));
        rs.strokes.extend(s.points.windows(2).map(|w| (w[0], w[1])));
    }
    let changes=changes(c,&strokes,&x,&y);
    let sections=stretches(c,strokes);
    let bridges=crossings(&sections,&changes);
    for ((runs,mark),clip) in sections.into_iter().zip(bridges) {
        let s=&runs[0];
        let end=runs.last().unwrap().rows.1;
        let line=&c.lines[s.of.0][s.of.1];
        let interactive=!matches!(line.stretch,rustviz_words::Stretch::Inside{..});
        let kind = if d.pieces[s.of.0].lane > 0 { rv_attrs::BRANCH_LINE } else { rv_attrs::LINE };
        let mark = stretch_mark(rs, hash, place(s.rows.0), place(end), mark);
        let rv = rs.rctx.drawing.slot(Rv::new(kind).state(&state(s)).var_for(hash, name, &rs.rctx.column_ids).rows(place(s.rows.0), place(end)).standing_for(Some(mark)));
        ink.push_str(&paint(&runs, hash, &rv,interactive,&clip));
    }
    let mut rails = String::new();
    let cuts = if c.strand.is_empty() {BTreeSet::new()} else {breaks(c)};
    for b in &strands {
        let [p,q,r,s]=b.points;
        rs.brackets.extend([(p, q), (q, r), (r, s)]);
        let (class,dash)=if b.dashed {("staticref",attribute("stroke-dasharray","3"))} else {("mutref",String::new())};
        let parts=|| c.strand.iter().filter(|part|b.rows.0<=part.above && part.below<=b.rows.1);
        let path=rail_path(b.points,cuts.range(b.rows.0+1..b.rows.1).map(|&r|y(r)));
        rails.push_str(&format!("        <path data-hash=\"{hash}\" class=\"{class}\" style=\"fill: none; stroke-width: 2px; pointer-events: none;\"{dash} d=\"{path}\"/>\n"));
        for section in parts() {
            let a=section.above;
            let z=section.below;
            let state=if section.line.stretch==rustviz_words::Stretch::Elsewhere {
                State::FullPrivilege {s:LineState::Gray}
            } else {State::PartialPrivilege {s:LineState::Full}};
            let mark = stretch_mark(rs, hash, place(a), place(z), section.line.mark());
            let rv=rs.rctx.drawing.slot(Rv::new(rv_attrs::BRACKET).state(&state)
                .var_for(hash,name,&rs.rctx.column_ids).rows(place(a),place(z)).standing_for(Some(mark)));
            let hit=rail_section(b.points,y(a),y(z));
            let (attr,events)=if matches!(section.line.stretch,rustviz_words::Stretch::Inside {..}) {
                ("pointer-events=\"none\"","none")
            } else {("class=\"tooltip-trigger\" data-rv-hover=\"\"","stroke")};
            rails.push_str(&format!("        <g {attr}{rv}><path data-hash=\"{hash}\" d=\"{hit}\" style=\"fill: none; stroke: transparent; stroke-width: 7px; pointer-events: {events};\"/></g>\n"));
        }
    }
    if !rs.plan_only {
        let entry = ensure_owner_entry(rs.output, owner_key);
        let panel = if is_member { &mut entry.1 } else { &mut entry.0 };
        panel.timelines.push_str(&ink);
        panel.ref_line.push_str(&rails);
    }
    rs.arrow_lanes.entry(hash).or_default().extend((0..d.lanes).map(|l| x(l) as i64));

    for (k,(dot,mark)) in d.dots.iter().zip(&c.dots).enumerate() {
        let height=y(dot.row);
        let (cx,binding)=position(k);
        if dot.spur {
            rs.painted.ticks.push(Tick {
                hash, owner_key, is_member, at: (cx, height), drops: dot.tick_falls,
            });
        }
        let (cx, cy) = (cx as i64, height as i64);
        rs.tips.insert((index, n, k), listed::Position {
            row: place(dot.row), x: cx, y: cy,
            other: binding.map(|x| (x, holders.to_vec())),
        });
        rs.bottom = rs.bottom.max(cy + 5);
        let identity=Identity::of(index.0,mark);
        rs.pending_dots.push(SingleDot {
            hash, x: cx, y: cy, binding, owner_key, is_member, var: name.clone(), row: place(dot.row),
            events: events(&dot.what, owns),
            drop: dot.falls, dead: dot.unrun,
            identity,
        });
    }
}

/// Expressions which give the caller a value without a named source.
/// Each has its own checked arrow, even when it shares its row with
/// another return (for example a closure on the same line).
pub(super) fn ways_out(bodies: &[SingleBody], marks: &mut Vec<OwnMark>, place: &dyn Fn(usize) -> usize) {
    for body in bodies {
        let ix=body.function.body;
        for arrow in &body.graph.arrows {
            let drawing::End::Expression {row,early} = arrow.from else { continue };
            marks.push(OwnMark {
                id: OWN_MARK_BASE+marks.len(), row: place(row), early,
                identity: Identity::of(ix.0,&arrow.mark),
            });
        }
    }
}
