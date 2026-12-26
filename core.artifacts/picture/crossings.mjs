// A crossing is not a junction. Trace every leg of each rendered
// polyline, including the return trip along inlets in the hit path.
export default function crossings({timeline,marks,count,issue,plant}) {
    const scale=timeline.getScreenCTM().a;
    const columns=new Map();
    for (const m of marks) {
        if (!['branch_line','line'].includes(m.dataset.rvKind)) continue;
        const key=m.dataset.rvBody+'/'+m.firstElementChild.dataset.hash;
        if (!columns.has(key)) columns.set(key,[]);
        columns.get(key).push(m);
    }
    function segments(m) {
        const edges=[];
        const paths=[...m.children], end=paths.at(-1);
        const route=path=>[...path.points].map(p=>p.matrixTransform(path.getScreenCTM()));
        function take(points) {
            for (let i=1;i<points.length;i++) {
                const a=points[i-1],b=points[i];
                // An inlet is visited twice in opposite directions.
                if (b.y>a.y) edges.push({a,b,dx:b.x-a.x,dy:b.y-a.y,m});
            }
        }
        if (end.style.pointerEvents==='stroke') take(route(end));
        else {
            for (let i=0;i<paths.length;i++) {
                const left=route(paths[i]);
                if (!paths[i].classList.contains('hollow')) {take(left);continue;}
                const right=route(paths[++i]);
                take(left.map((p,j)=>new DOMPoint((p.x+right[j].x)/2,(p.y+right[j].y)/2)));
            }
        }
        return edges;
    }
    const cross=(s,t)=>{
        const det=s.dx*t.dy-s.dy*t.dx;
        if (Math.abs(det)<.01) return;
        const x=t.a.x-s.a.x,y=t.a.y-s.a.y;
        const i=(x*t.dy-y*t.dx)/det,j=(x*s.dy-y*s.dx)/det;
        // A shared endpoint is a place to split or join.
        if (Math.min(i,j,1-i,1-j)<.001) return;
        return {x:s.a.x+i*s.dx,y:s.a.y+i*s.dy};
    };
    const hidden=(s,p)=>{
        const length=Math.hypot(s.dx,s.dy);
        // Even a stroke without a caption can obscure another. Ask
        // the browser for the actual painted hit region of its ink.
        // Save and restore the pointer setting, leaving the paint,
        // dash pattern and clip unchanged.
        const silent=[...s.m.children].filter(
            el=>getComputedStyle(el).pointerEvents==='none');
        const prev=silent.map(el=>el.style.pointerEvents);
        for (const el of silent) el.style.pointerEvents='visibleStroke';
        try {
            for (const u of [0,-2,2,-3.5,3.5]) for (const v of [0,-1.75,1.75]) {
                const x=p.x+scale*(u*s.dx+v*s.dy)/length;
                const y=p.y+scale*(u*s.dy-v*s.dx)/length;
                if (document.elementsFromPoint(x,y).some(el=>s.m.contains(el))) return false;
            }
            return true;
        } finally {
            silent.forEach((el,i)=>el.style.pointerEvents=prev[i]);
        }
    };
    // Give one stroke an extra leg running through a different
    // stroke. Measure the new pixels with both targets present.
    function addLeg(m,t,p) {
        const line=document.createElementNS(m.namespaceURI,'polyline');
        const to=m.getScreenCTM().inverse();
        const points=[-1,1].map(i=>{
            const dx=t.dx>0?-10:10;
            const q=new DOMPoint(p.x+dx*i*scale,p.y+4*i*scale).matrixTransform(to);
            return [q.x,q.y];
        });
        line.setAttribute('points',points.join(' '));
        line.style.cssText='stroke:black;stroke-width:5;pointer-events:stroke';
        m.appendChild(line);
        return ()=>line.remove();
    }
    let tried=false, ran=false;
    for (const group of columns.values()) {
        if (group.length<2) continue;
        const edges=group.flatMap(segments).sort((s,t)=>s.a.y-t.a.y);
        for (const [i,s] of edges.entries()) for (let j=i+1;j<edges.length;j++) {
            const t=edges[j];
            if (t.a.y>=s.b.y) break;
            if (s.m===t.m) continue;
            count('overlapping legs');
            const p=cross(s,t);
            if (!p) {
                if (ran || t.dy<8*scale || getComputedStyle(s.m).clipPath!=='none') continue;
                const mid={x:(t.a.x+t.b.x)/2,y:(t.a.y+t.b.y)/2};
                if (hidden(t,mid)) continue;
                plant('unrelated path across line',s.m,m=>addLeg(m,t,mid),()=>{
                    const damaged=segments(s.m)[0],q=cross(damaged,t);
                    return q && !hidden(damaged,q) && !hidden(t,q);
                });
                ran=true;
                continue;
            }
            count('path intersections');
            const gap=hidden(s,p)?s:hidden(t,p)?t:null;
            if (!gap) {
                issue('unmarked intersection',s.m,[t.m.dataset.rvId,p.x,p.y]);
            } else if (!tried && getComputedStyle(gap.m).clipPath!=='none') {
                plant('close crossing',[s.m,t.m],ms=>{
                    const saved=ms.map(m=>m.style.clipPath);
                    for (const m of ms) m.style.clipPath='none';
                    return ()=>ms.forEach((m,i)=>m.style.clipPath=saved[i]);
                },()=>!hidden(s,p)&&!hidden(t,p));
                tried=true;
            }
        }
    }
}
