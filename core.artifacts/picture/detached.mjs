// Trace an earlier binding stroke to a later use. A hole immediately
// before an operation can be missed by tests of the marks that do exist.
export function evidence({checks:c}) {
    const bodies=new Map(c.rustc.map(b=>[b.body,b]));
    const tests={};
    for (const [id,i] of c.marks.elements) {
        const m=c.marks.list[i], column=m.on?.Column;
        if (m.kind!=='Dot' || !column) continue;
        const place=column.places.find(p=>!p.projection.length);
        if (!place) continue;
        const v=bodies.get(column.body).vars[place.local];
        const event=m.events.find(x=>['move','duplicate','borrow','test','use'].includes(x));
        if (event && !m.events.some(x=>x==='parameter'||x==='acquire')) {
            tests[id]=[column.hash,v.ref?'reference':'owner',event];
        } else if (m.events.includes('owner_go_out_of_scope')) {
            tests[id]=[column.hash,v.copy_type?'copy scope':'scope',null];
        }
    }
    return tests;
}

export default function detached({marks,timeline,count,issue,plant},sites) {
    const scale=timeline.getScreenCTM().a;
    const binding=(body,hash)=>body+'/'+hash;
    const strokes=new Map(),dots=new Map();
    const pointKeys=m=>(m.dataset.rvSite||'').split(' ').filter(Boolean);
    for (const dot of marks) {
        const t=sites[dot.dataset.rvId];
        if (!t) continue;
        const k=[dot.dataset.rvBody,t[0],dot.dataset.rvLine].join('/');
        if (!dots.has(k)) dots.set(k,[]);
        dots.get(k).push(dot);
    }
    for (const line of marks) {
        if (!['branch_line','line'].includes(line.dataset.rvKind)) continue;
        const k=binding(line.dataset.rvBody,line.firstElementChild.dataset.hash);
        if (!strokes.has(k)) strokes.set(k,[]);
        strokes.get(k).push(line);
    }
    function near(el,x,y) {
        const style=getComputedStyle(el);
        if (el.style.pointerEvents==='stroke' || style.visibility!=='visible' ||
            style.stroke==='none' || !+style.strokeOpacity || !+style.opacity) return false;
        const mat=el.getScreenCTM();
        const ps=Array.from(el.points,p=>p.matrixTransform(mat));
        for (let i=1;i<ps.length;i++) {
            const a=ps[i-1],b=ps[i], dx=b.x-a.x,dy=b.y-a.y;
            if (a.y>=y-4*scale || b.y<y-5*scale || dy<=0) continue;
            const t=Math.max(0,Math.min(1,((x-a.x)*dx+(y-a.y)*dy)/(dx*dx+dy*dy)));
            // One side of a hollow stroke may turn early. Include
            // the distance to the end of a dash in the tolerance.
            const length=Math.hypot(dx,dy), inv=mat.inverse();
            for (let step=0;step<=5;step++) {
                const f=Math.max(0,t-step*scale/length);
                const p=new DOMPoint(a.x+f*dx,a.y+f*dy);
                if (Math.hypot(p.x-x,p.y-y)<7*scale && el.isPointInStroke(p.matrixTransform(inv))) return true;
            }
        }
        return false;
    }
    const tried=new Set();
    for (const m of marks) {
        const test=sites[m.dataset.rvId];
        if (!test) continue;
        const [hash,kind,event]=test;
        const lines=strokes.get(binding(m.dataset.rvBody,hash))??[];
        const circle=m.matches('circle')?m:m.querySelector(':scope>circle');
        const b=circle.getBoundingClientRect(),x=b.left+b.width/2,y=b.top+b.height/2;
        const earlier=lines.filter(l=>l.getBoundingClientRect().top<y-8*scale);
        if (!earlier.length) continue;
        count('prior stroke '+kind);
        const arrivals=earlier.filter(l=>l.getBoundingClientRect().bottom>=y-6*scale);
        const reaches=l=>[...l.children].some(el=>near(el,x,y));
        const connected=()=>arrivals.some(reaches);
        // A second leg of the same binding can reach this dot.
        // Where the compiler site singles out a particular action
        // and a particular arrival, follow *that* leg as well.
        const row=dots.get([m.dataset.rvBody,hash,m.dataset.rvLine].join('/'));
        if (row.length>1 && event) {
            for (const point of pointKeys(m)) {
                if (row.some(d=>d!==m && pointKeys(d).includes(point))) continue;
                const matches=arrivals.filter(l=>pointKeys(l).includes(point) &&
                    Math.abs(l.getBoundingClientRect().bottom-y)<4*scale);
                if (matches.length!==1) continue;
                const line=matches[0];
                count('individual arrival');
                if (!reaches(line)) issue('wrong leg at dot',m,line.dataset.rvId);
                else if (!tried.has('leg')) {
                    plant('move individual leg',line,l=>{
                        const old=l.style.transform;
                        l.style.transform='translateX(25px)';
                        return ()=>{l.style.transform=old;};
                    },()=>!reaches(line));
                    tried.add('leg');
                }
            }
        }
        if (!connected()) {
            const last=Math.max(...earlier.map(l=>l.getBoundingClientRect().bottom));
            const detail=[event,m.dataset.rvLine,(y-last)/scale];
            if (event) issue('no incoming stroke '+kind,m,detail);
            else count('isolated '+kind);
        } else if (event && !tried.has(kind)) {
            plant('break line before '+kind,arrivals,ls=>{
                const old=ls.map(l=>l.style.visibility);
                for (const l of ls) l.style.visibility='hidden';
                return ()=>ls.forEach((l,i)=>l.style.visibility=old[i]);
            },()=>!connected());
            tried.add(kind);
        }
        // A leg can be fully visible yet stop short of its own dot.
        if (event && arrivals.length && !tried.has('short') &&
            arrivals.every(l=>l.getBoundingClientRect().bottom<y+3*scale) && connected()) {
            plant('end legs before dot',arrivals,ls=>{
                const old=ls.map(l=>l.style.transform);
                for (const l of ls) l.style.transform='translateY(-12px)';
                return ()=>ls.forEach((l,i)=>l.style.transform=old[i]);
            },()=>!connected());
            tried.add('short');
        }
    }
}
