export function evidence({checks:c}) {
    const frames={},other={};
    for (const [id,i] of c.marks.elements) {
        const m=c.marks.list[i];
        if (!['Frame','Dot','Arrow','Function','Call','Header'].includes(m.kind)) continue;
        const causes=m.reason.parts.flatMap(([,p])=>p.causes);
        if (m.kind==='Frame') {
            const body=causes.find(r=>r.fact==='Closure');
            frames[id]=body?.piece ?? null;
        } else other[id]=causes.map(r=>r.piece).filter(Boolean);
    }
    return [frames,other];
}

export default function frames({marks,count,issue,plant,hit},[spans,pieces]) {
    const frames=marks.filter(m=>m.dataset.rvKind==='closure_frame');
    if (!frames.length) return;
    const span=m=>spans[m.dataset.rvId];
    const outer=(a,b)=>a && b && a[0]<=b[0] && b[1]<=a[1] && (a[0]<b[0] || b[1]<a[1]);
    const apart=(a,b)=>!!a && !!b && (a[1]<=b[0] || b[1]<=a[0]);
    const rect=m=>m.querySelector('rect.closure-frame');
    const box=m=>rect(m).getBoundingClientRect();
    const contains=(a,b)=>a.left<=b.left && a.right>=b.right && a.top<=b.top && a.bottom>=b.bottom;
    const overlap=(a,b)=>a.left<b.right && b.left<a.right && a.top<b.bottom && b.top<a.bottom;
    const inside=(b,{x,y})=>b.left<=x && b.right>=x && b.top<=y && b.bottom>=y;
    const center=el=>{
        const b=el.getBoundingClientRect();
        return {x:b.left+b.width/2,y:b.top+b.height/2};
    };
    const kind=m=>m.dataset.rvKind;
    const spot=m=>{
        if (kind(m)==='dot') return center(m.matches('circle')?m:m.querySelector('circle'));
        if (kind(m)==='arrow') return center(m.querySelector('.arrow-head') ?? m);
        return center(m);
    };
    const body=m=>m.dataset.rvBody;
    const events=marks.filter(m=>['dot','call','fn','arrow','header'].includes(kind(m)));
    // An arrow can leave the frame even if its head is safely inside.
    // Test the full outline of local marks. For an unrelated arrow or
    // lane, a corner of the bounding box could be quite empty. Trace
    // the individual strokes in the browser before counting an entry.
    const shapes=marks.filter(m=>['dot','call','fn','arrow','header','branch_line','line','bracket'].includes(kind(m)));
    function reaches(m,r) {
        if (!overlap(m.getBoundingClientRect(),r)) return false;
        if (!['arrow','branch_line','line','bracket'].includes(kind(m))) return true;
        for (const p of m.querySelectorAll('path,polyline,polygon')) {
            if (!overlap(p.getBoundingClientRect(),r)) continue;
            const total=p.getTotalLength(),mat=p.getScreenCTM();
            for (let n=0;n<=Math.ceil(total);n++) {
                const t=p.getPointAtLength(Math.min(total,n)).matrixTransform(mat);
                if (inside(r,t)) return true;
            }
        }
        return false;
    }
    const tried=new Set();
    count('frames',frames.length);
    for (const [i,f] of frames.entries()) {
        const a=span(f);
        if (!a) {issue('no source for frame',f);continue;}
        const frame=box(f);
        const child=new Set([body(f),...frames.filter(g=>outer(a,span(g))).map(body)]);
        // Check the displayed border and its pointer region separately.
        const accessible=()=>[frame.left,frame.right].some(x=>{
            for (let y=frame.top+5;y<frame.bottom-5;y+=1)
                if (hit(x,y)===f) return true;
            return false;
        });
        if (!accessible()) issue('both sides unreachable',f);
        else if (!tried.has('access')) {
            plant('leave frame without target',f,el=>{
                const border=el.lastElementChild;
                const old=border.style.pointerEvents;
                border.style.pointerEvents='none';
                return ()=>{border.style.pointerEvents=old;};
            },()=>!accessible());
            tried.add('access');
        }
        for (const g of frames.slice(0,i)) {
            const b=span(g);
            if (!b) continue;
            if (apart(a,b)) {
                count('unrelated frame pairs');
                if (overlap(frame,box(g))) issue('overlapping sibling frames',f,g.dataset.rvId);
                else if (!tried.has('overlap')) {
                    plant('nest unrelated frames',rect(g),el=>{
                        const old=el.style.transform;
                        const r=box(g);
                        const s=el.getScreenCTM().a;
                        el.style.transform='translate('+((frame.left-r.left)/s)+'px,'+((frame.top-r.top)/s)+'px)';
                        return ()=>{el.style.transform=old;};
                    },()=>overlap(frame,box(g)));
                    tried.add('overlap');
                }
            } else if (outer(a,b) || outer(b,a)) {
                const [parent,nested]=outer(a,b)?[f,g]:[g,f];
                count('nested frame pairs');
                const encloses=()=>contains(box(parent),box(nested));
                if (!encloses()) issue('child frame outside',nested,parent.dataset.rvId);
                else if (!tried.has('outside')) {
                    plant('child escapes parent',rect(nested),el=>{
                        const old=el.style.transform;
                        el.style.transform='translateY('+((frame.height+box(g).height)/el.getScreenCTM().a)+'px)';
                        return ()=>{el.style.transform=old;};
                    },()=>!encloses());
                    tried.add('outside');
                }
            } else count('other frame pairs');
        }
        for (const m of shapes) {
            const own=child.has(body(m));
            const b=m.getBoundingClientRect();
            const stroke=['branch_line','line','bracket'].includes(kind(m));
            if (!own && !overlap(frame,b)) {
                if (stroke && !tried.has('line')) {
                    const line=m.querySelector('path,polyline');
                    if (!line) continue;
                    const mat=line.getScreenCTM();
                    const p=line.getPointAtLength(line.getTotalLength()/2).matrixTransform(mat);
                    const x=(frame.left+frame.width/2-p.x)/mat.a;
                    const y=(frame.top+frame.height/2-p.y)/mat.d;
                    plant('run another line through frame',m,el=>{
                        const old=el.style.transform;
                        el.style.transform='translate('+x+'px,'+y+'px)';
                        return ()=>{el.style.transform=old;};
                    },()=>reaches(m,frame));
                    tried.add('line');
                }
                continue;
            }
            const full=()=>contains(frame,m.getBoundingClientRect());
            if (own) {
                count('whole marks in closure');
                if (!full()) {
                    if (stroke || inside(frame,spot(m)))
                        issue('protruding '+kind(m),m,f.dataset.rvId);
                } else if (!tried.has('extend') && kind(m)==='header' && b.width>3) {
                    plant('header leaves frame',m,el=>{
                        const old=el.style.transform;
                        el.style.transform='translateX('+((frame.right+2-b.right)/el.getScreenCTM().a)+'px)';
                        return ()=>el.style.transform=old;
                    },()=>!full());
                    tried.add('extend');
                }
            } else if ((stroke || !inside(frame,spot(m))) && reaches(m,frame)) {
                issue('foreign part of '+kind(m),m,f.dataset.rvId);
            }
        }
        for (const m of events) {
            const own=child.has(body(m));
            const at=spot(m);
            const near=frame.top<=at.y && at.y<=frame.bottom;
            if (!near && !own) continue;
            count((own?'own ':'foreign ')+kind(m));
            const insideFrame=()=>inside(frame,spot(m));
            if (insideFrame()!==own) {
                if (own) issue('outside closure '+kind(m),m,f.dataset.rvId);
                else {
                    issue('enclosed foreign '+kind(m),m,f.dataset.rvId);
                    const code=pieces[m.dataset.rvId];
                    if (code?.length && code.every(p=>apart(a,p)))
                        count('enclosed disjoint '+kind(m));
                }
            } else if (kind(m)==='dot' && !tried.has(own)) {
                plant(own?'move own dot out':'move unrelated dot in',m,el=>{
                    const old=el.style.transform;
                    const dx=(frame.left+(own?-20:10)-at.x)/el.getScreenCTM().a;
                    el.style.transform='translateX('+dx+'px)';
                    return ()=>{el.style.transform=old;};
                },()=>insideFrame()!==own);
                tried.add(own);
            }
        }
    }
}
