// Give the browser *identities*, never a desired lane or a coordinate.
// Include each separate cause of an uninterrupted pointer path.
export function evidence({checks:c}) {
    const arms = new Map(c.witnesses.map(w=>[w.body,w.arms]));
    const out = {};
    for (const [id,i] of c.marks.elements) {
        const m=c.marks.list[i];
        if (m.kind==='Dot' && m.on?.Column) {
            const ways=new Map();
            for (const [body,part] of m.reason.parts) for (const r of part.causes)
                for (const arm of r.arms) ways.set(arm,arms.get(body)[arm].group);
            if (ways.size) out[id]=[m.on.Column.hash,null,null,[...ways]];
            continue;
        }
        if (!m.kind.Line) continue;
        const column=m.on?.Column;
        if (!column) continue;
        const spans=[];
        for (const [body,part] of m.reason.parts) {
            for (const r of part.causes) {
                if (!r.interval) continue;
                const [a,b]=r.interval;
                const ways=r.arms.map(k=>[arms.get(body)[k].group,k]);
                spans.push([c.rows[a],c.rows[b],r.at,r.way,ways]);
            }
        }
        out[id]=[column.hash,column.places[0]?.local,spans];
    }
    return out;
}

export default function sides({source,marks,count,issue,plant},proof) {
    const y = new Map();
    for (const t of source.querySelectorAll('#code > text[data-rv-line]')) {
        const p=t.getStartPositionOfChar(0);
        y.set(+t.dataset.rvLine,new DOMPoint(p.x,p.y-5).matrixTransform(t.getScreenCTM()).y);
    }
    const xs = (mark,h) => {
        // The last polyline is the centre path, including any inlets.
        // For silent segments take the mean of the two visible strokes.
        const path = mark.lastElementChild;
        const parts = path.style.pointerEvents==='stroke' ? [path] : [...mark.children];
        const at=[];
        for (const line of parts) {
            const m=line.getScreenCTM();
            const points=[...line.points].map(p=>p.matrixTransform(m));
            for (const [i,p] of points.entries()) {
                const q=points[i+1];
                if (!q || Math.min(p.y,q.y)>h || Math.max(p.y,q.y)<=h) continue;
                at.push(p.x+(h-p.y)*(q.x-p.x)/(q.y-p.y));
            }
        }
        return at.length ? at.reduce((a,b)=>a+b,0)/at.length : undefined;
    };
    // Inspect the dashes and both strokes of a hollow line, not
    // just the coordinates of the transparent pointer polyline.
    const scale=source.getScreenCTM().d;
    function ink(mark,h,x) {
        const parent=getComputedStyle(mark);
        if (!+parent.opacity || parent.visibility!=='visible') return false;
        for (const line of mark.children) {
            const style=getComputedStyle(line);
            if (line.style.pointerEvents==='stroke' || style.visibility!=='visible' ||
                !+style.opacity || !+style.strokeOpacity || style.stroke==='none') continue;
            const mat=line.getScreenCTM(),inv=mat.inverse();
            const pts=[...line.points].map(p=>p.matrixTransform(mat));
            for (let i=1;i<pts.length;i++) {
                const a=pts[i-1],b=pts[i];
                if (a.y===b.y || a.y>h+5*scale || b.y<h-5*scale) continue;
                for (const step of [0,-1,1,-2,2,-3,3,-4,4,-5,5]) {
                    const y=h+step*scale;
                    if (a.y>y || b.y<y) continue;
                    const u=a.x+(y-a.y)*(b.x-a.x)/(b.y-a.y);
                    if (Math.abs(u-x)>4*scale ||
                        !line.isPointInStroke(new DOMPoint(u,y).matrixTransform(inv))) continue;
                    if (parent.clipPath==='none' || !mark.matches('.tooltip-trigger') ||
                        document.elementsFromPoint(u,y).some(el=>mark.contains(el))) return true;
                }
            }
        }
        return false;
    }
    const measured=new Map();
    let erased=false;
    function checkStroke(m,h) {
        if (!measured.has(m)) measured.set(m,new Set());
        if (measured.get(m).has(h)) return;
        measured.get(m).add(h);
        const x=xs(m,h);
        count('checked half rows');
        if (!ink(m,h,x)) issue('branch missing at gap',m,[x,h]);
        else if (!erased) {
            plant('hide path without moving it',m,path=>{
                const old=path.style.visibility;
                path.style.visibility='hidden';
                return ()=>{path.style.visibility=old;};
            },()=>!ink(m,h,x));
            erased=true;
        }
    }
    const groups=new Map(), starts=new Map(), gaps=new Map(), dots=new Map();
    const add = (map,k,s) => {
        if (!map.has(k)) map.set(k,[]);
        map.get(k).push(s);
    };
    for (const m of marks) {
        const id=m.dataset.rvId;
        if (!proof[id]) continue;
        const [hash,root,spans,ways] = proof[id];
        if (ways) {
            const body=m.dataset.rvBody,row=+m.dataset.rvLine;
            add(dots,[body,hash,row].join('/'),{m,hash,body,row,ways:new Map(ways)});
            continue;
        }
        const a=+m.dataset.rvLine, b=+m.dataset.rvLineEnd;
        const body=m.dataset.rvBody;
        const off=m.dataset.rvState==='full_privilege_gray';
        const site=m.dataset.rvSite;
        const ink={m,a,b,body,hash,root,site,off};
        if (site) add(starts,[body,hash,a].join('/'),ink);
        for (let row=a;row<b;row++) {
            const span=spans.find(([lo,hi])=>lo<=row && hi>row);
            if (!span) {count('gaps without mapped evidence');continue;}
            const [,,at,way,ways]=span;
            add(gaps,[body,hash,row].join('/'),{...ink,row,at,way,ways});
        }
    }
    function orientation(kind,k,l,r,row) {
        const h=(y.get(row)+y.get(row+1))/2;
        const order=()=>Math.sign(xs(l.m,h)-xs(r.m,h));
        checkStroke(l.m,h);
        checkStroke(r.m,h);
        const side=order();
        if (!side) {
            issue('no separate strokes at gap',l.m,[kind,r.m.dataset.rvId,row,h]);
            return;
        }
        count('comparisons '+kind);
        add(groups,[kind,l.body,row,...k].join('/'),{kind,l,r,side,order,row,h});
        if (kind==='arms') add(groups,['run',l.body,...k].join('/'),
            {kind:'run',l,r,side,order,row,h,dx:()=>xs(r.m,h)-xs(l.m,h)});
    }
    // Match both complete site lists at a two-way fork, as well as
    // individual sites across a gap when the two lengths differ.
    for (const group of starts.values()) {
        if (group.length!==2) continue;
        const [off,on]=group.sort((a,b)=>+b.off- +a.off);
        if (!off.off || on.off || off.site===on.site) continue;
        orientation('fork',[off.b,off.site,on.site],off,on,on.a);
    }
    for (const group of gaps.values()) {
        for (const [i,a] of group.entries()) for (const b of group.slice(0,i)) {
            count('simultaneous stroke pairs');
            // Two inputs from different arms can still be shown
            // separately after rustc joins them into the same site.
            // Compare the site on its own incoming arm. Otherwise
            // (site A, left arm) vs (site B, right arm) would be
            // equated with (site A, right) vs (site B, left).
            const site=p=>[p.at,...p.ways.map(([,arm])=>arm)].join('.');
            const x=site(a), z=site(b);
            if (x!==z) {
                const [l,r]=x<z?[a,b]:[b,a];
                orientation('sites',[site(l),site(r)],l,r,l.row);
            }
            for (const [x,arm] of a.ways) for (const [z,other] of b.ways) {
                if (x!==z || arm===other) continue;
                const [l,r]=arm<other?[a,b]:[b,a];
                orientation('arms',[x,Math.min(arm,other),Math.max(arm,other)],l,r,l.row);
            }
        }
    }
    // Keep following the decision through every row, including dots
    // on which the two paths can last be told apart.
    const cx=m=>{
        const c=m.matches('circle')?m:m.querySelector(':scope>circle');
        const b=c.getBoundingClientRect();
        return b.left+b.width/2;
    };
    for (const events of dots.values()) {
        for (const [i,a] of events.entries()) for (const b of events.slice(0,i)) {
            for (const [arm,x] of a.ways) for (const [other,z] of b.ways) {
                if (x!==z || a.ways.has(other) || b.ways.has(arm)) continue;
                const [l,r]=arm<other?[a,b]:[b,a];
                const dx=()=>cx(r.m)-cx(l.m);
                const order=()=>-Math.sign(dx());
                const key=['run',l.body,x,Math.min(arm,other),Math.max(arm,other)].join('/');
                add(groups,key,{kind:'run',l,r,order,dx,side:order(),row:l.row,dot:true});
            }
        }
    }
    const tried=new Set();
    for (const [key,group] of groups) {
        const first=group[0], {kind}=first;
        const columns=new Set(group.map(g=>g.l.hash));
        if (kind==='run') {
            const rows=new Set(group.map(g=>g.row));
            const withDots=group.some(g=>g.dot) && group.some(g=>!g.dot);
            if (rows.size===1 && !withDots) continue;
            if (withDots) count('dots and strokes');
        } else if (columns.size<2) continue;
        count('shared '+kind);
        const other=group.find(g=>g.side!==first.side);
        if (other) {
            issue('reversed '+kind,first.l.m,[key,first.r.m.dataset.rvId,other.l.m.dataset.rvId,other.r.m.dataset.rvId]);
            if (group.some(g=>g.l.root!=null && group.some(t=>t.side!==g.side &&
                t.l.root===g.l.root && t.l.hash!==g.l.hash))) count('reversed within root '+kind);
        } else if (!tried.has(kind)) {
            const second=group.find(g=>g.l.hash!==first.l.hash) ??
                group.find(g=>g.l.m!==first.l.m && g.l.m!==first.r.m);
            if (!second) continue;
            const {l,r,h,order}=second;
            const dx=2*(second.dx?second.dx():xs(r.m,h)-xs(l.m,h))/l.m.getScreenCTM().a;
            plant('reverse '+kind,l.m,m=>{
                const old=m.style.transform;
                m.style.transform='translateX('+dx+'px)';
                return ()=>{m.style.transform=old;};
            },()=>order()===-first.side);
            tried.add(kind);
        }
    }
}
