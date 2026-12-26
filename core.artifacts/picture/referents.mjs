// Use the destination in the compiler's copy, move or write, and
// the replaced place at a destruction. Both the reference and the
// address reached through it can belong to the same display column.
export function evidence({checks:c}) {
    const writes={},holders={};
    for (const [id,i] of c.marks.elements) {
        const m=c.marks.list[i];
        if (m.kind!=='Dot' && m.kind!=='Arrow') continue;
        const source=m.on?.Column;
        if (source) {
            for (const [,part] of m.reason.parts) for (const r of part.causes) {
                const last=r.data.Event?.what.Transfer?.Back?.from.value?.last?.place;
                if (last && source.places.some(b=>JSON.stringify(b)===JSON.stringify(last)))
                    holders[id]=source.hash;
            }
        }
        const column=(m.kind==='Dot'?m.on:m.to)?.Column;
        if (!column) continue;
        const paths=new Set();
        for (const [,part] of m.reason.parts) for (const r of part.causes) {
            const w=r.data.Event?.what;
            const give=w?.Transfer?.Give?.to?.value?.Place;
            const via=w?.Change?.through?.place;
            if (via && column.places.some(b=>JSON.stringify(b)===JSON.stringify(via)))
                paths.add('indirect store');
            const store=w?.Store || w?.Transfer?.Result?.to?.value;
            const lost=w?.Destruction?.Old?.of;
            const lend=w?.Transfer?.Lend?.to?.value?.Holder || store?.Borrow?.by?.Holder;
            const place=(give||store?.Into?.what||store?.Moved?.what||lend||lost||
                (!via && w?.Change?.what))?.place;
            if (!place) continue;
            const base=column.places.find(b=>b.local===place.local && b.projection.every((v,j)=>
                JSON.stringify(v)===JSON.stringify(place.projection[j])));
            if (!base) continue;
            const projections=place.projection.slice(base.projection.length);
            if (projections.length && projections[0]!=='deref') continue;
            paths.add((projections.length?'indirect ':'direct ')+(lost?'drop':lend?(m.kind==='Arrow'?'borrow arrow':'borrow store'):m.kind==='Arrow'?'arrow':'store'));
        }
        if (paths.size) writes[id]=[column.hash,[...paths]];
    }
    return {writes,holders};
}
export default function referents({timeline,marks,count,issue,plant,hit},{writes,holders}) {
    const scale=timeline.getScreenCTM().a;
    const rails=new Map();
    for (const path of timeline.querySelectorAll('path.mutref,path.staticref')) {
        const k=+path.dataset.hash;
        if (!rails.has(k)) rails.set(k,[]);
        rails.get(k).push(path);
    }
    const at=(path,y)=>{
        const mat=path.getScreenCTM();
        const p=x=>path.getPointAtLength(x).matrixTransform(mat);
        let lo=0,hi=path.getTotalLength();
        if (p(0).y>y || p(hi).y<y) return;
        while (hi-lo>.05) {
            const mid=(lo+hi)/2;
            if (p(mid).y<y) lo=mid; else hi=mid;
        }
        const point=p((lo+hi)/2);
        if (Math.abs(point.y-y)<.3*scale) return point.x;
    };
    // The column can live on just one row. Then there is no
    // intervening path, though the header still shows both roles.
    const split=new Set(marks.filter(m=>m.dataset.rvKind==='header' && m.textContent.includes('|*'))
        .map(m=>+m.dataset.hash));
    const tried=new Set(),pairs=new Map();
    const dots=m=>m.matches('circle')?[m]:[...m.querySelectorAll(':scope > circle')];
    const centre=c=>{
        const r=c.getBoundingClientRect();
        return {x:(r.left+r.right)/2,y:(r.top+r.bottom)/2};
    };
    // Reassigning r and writing through it on one line can have
    // one ordered tooltip. That need not merge their destinations.
    const dual=new Map();
    const key=(hash,y)=>hash+'/'+Math.round(y/(5*scale));
    for (const m of marks) {
        const record=writes[m.dataset.rvId];
        if (!record || m.dataset.rvKind!=='dot') continue;
        const [hash,events]=record;
        if (!(rails.has(hash) || split.has(hash)) || !events.some(k=>k.startsWith('indirect '))) continue;
        const direct=events.some(k=>k.startsWith('direct '));
        const end=holders[m.dataset.rvId]===hash;
        if (!direct && !end) continue;
        const ink=dots(m);
        const targets=()=>ink.map(centre).filter(p=>hit(p.x,p.y)===m).sort((a,b)=>a.x-b.x);
        const both=()=>{
            const group=targets();
            return group.length>=2 && group.at(-1).x-group[0].x>10*scale;
        };
        if (direct) count('two write destinations');
        if (end && !direct) count('write and outgoing return');
        if (!rails.has(hash)) count('combined without a vertical');
        if (!both()) issue(direct?'merged holder and target':'return merged with write',m,events);
        else {
            const group=targets();
            dual.set(key(hash,group[0].y),[group[0].x,group.at(-1).x]);
            if (!tried.has('merge')) {
                plant('lose second destination',ink.at(-1),c=>{
                    const old=c.style.display;
                    c.style.display='none';
                    return ()=>c.style.display=old;
                },()=>!both());
                tried.add('merge');
            }
        }
    }
    for (const m of marks) {
        const record=writes[m.dataset.rvId];
        if (!record) continue;
        const [hash,events]=record;
        if (!rails.has(hash) && !split.has(hash)) continue;
        for (const kind of events) {
            const arrow=kind.endsWith('arrow');
            const through=kind.startsWith('indirect');
            const circles=arrow?[]:dots(m).sort((a,b)=>centre(a).x-centre(b).x);
            const shape=arrow?m.querySelector('polygon.arrow-head'):
                kind.endsWith('drop')?m.querySelector(':scope > polygon'):
                    through?circles.at(-1):circles[0];
            if (!shape) {count('missing shape '+kind);continue;}
            const position=()=>{
                if (!arrow) return centre(shape);
                const [a,b,c]=[...shape.points].map(p=>p.matrixTransform(shape.getScreenCTM()));
                const dx=b.x-(a.x+c.x)/2,dy=b.y-(a.y+c.y)/2;
                const reach=5.25*scale/Math.hypot(dx,dy);
                return {x:b.x+reach*dx,y:b.y+reach*dy};
            };
            const point=position();
            const twin=dual.get(key(hash,point.y));
            if (twin) {
                const intended=twin[through?1:0];
                count('paired '+kind);
                if (Math.abs(point.x-intended)>3*scale)
                    issue('incorrect paired destination '+kind,m,[point.x,intended]);
            }
            const rail=(rails.get(hash)||[]).find(r=>{
                const a=at(r,point.y-4*scale),b=at(r,point.y+4*scale);
                return Math.abs(a-b)<.2*scale;
            });
            if (!rail) {count('no distinct through strand '+kind);continue;}
            const x=at(rail,point.y);
            const placed=()=>through?Math.abs(position().x-x)<3*scale:position().x<x-3*scale;
            count('strand beside '+kind);
            if (through) {
                const key=[hash,Math.round(point.y/(5*scale))].join('/');
                if (!pairs.has(key)) pairs.set(key,new Set());
                pairs.get(key).add(kind);
            }
            if (through && arrow && placed()) {
                // Even when the tip reaches the correct dot, the
                // base of a long head can sit astride the other line.
                const inv=shape.getScreenCTM();
                const crosses=()=>[...shape.points].some(q=>{
                    const p=q.matrixTransform(inv);
                    return document.elementsFromPoint(p.x,p.y).some(el=>{
                        const l=el.closest('[data-rv-kind]');
                        return l && ['line','branch_line'].includes(l.dataset.rvKind) &&
                            +l.firstElementChild.dataset.hash===hash;
                    });
                });
                count('through head');
                if (crosses()) issue('head over holder',m,[x,point.y]);
                else if (!tried.has('across')) {
                    plant('holder through head',timeline,root=>{
                        const p=shape.points[0].matrixTransform(inv).matrixTransform(root.getScreenCTM().inverse());
                        const g=document.createElementNS(root.namespaceURI,'g');
                        g.dataset.rvKind='line';
                        const leg=g.appendChild(document.createElementNS(root.namespaceURI,'polyline'));
                        leg.dataset.hash=hash;
                        leg.setAttribute('points',p.x+','+(p.y-6)+' '+p.x+','+(p.y+6));
                        leg.style.cssText='stroke:black;stroke-width:3;pointer-events:stroke';
                        root.append(g);
                        return ()=>g.remove();
                    },crosses);
                    tried.add('across');
                }
            }
            if (!placed()) issue('wrong side of bar '+kind,m,[point.x,x,point.y]);
            else if (!tried.has(kind)) {
                plant('exchange holder and target '+kind,shape,el=>{
                    const old=el.style.transform,dx=through?-15:(x-point.x)/scale;
                    el.style.transform='translateX('+dx+'px)';
                    return ()=>{el.style.transform=old;};
                },()=>!placed());
                tried.add(kind);
            }
        }
    }
    // A return from the last holder belongs to the binding. The
    // referent's dot can have an incoming transfer on that same row.
    if (dual.size) for (const m of marks) {
        const hash=holders[m.dataset.rvId];
        if (hash===undefined || m.dataset.rvKind!=='arrow') continue;
        const shaft=m.querySelector('.arrow-shaft');
        const start=()=>{
            const mat=shaft.getScreenCTM();
            const a=shaft.getPointAtLength(0).matrixTransform(mat);
            const b=shaft.getPointAtLength(1).matrixTransform(mat);
            const pull=5.25*scale/Math.hypot(a.x-b.x,a.y-b.y);
            return {x:a.x+(a.x-b.x)*pull,y:a.y+(a.y-b.y)*pull};
        };
        const point=start(),coords=dual.get(key(hash,point.y));
        if (!coords) continue;
        count('return from one of two destinations');
        const wrong=()=>Math.abs(start().x-coords[0])>3*scale;
        if (wrong()) issue('return from wrong destination',m,[point.x,...coords]);
        else if (!tried.has('return')) {
            plant('wrong holder on return',shaft,el=>{
                const old=el.style.transform;
                el.style.transform='translateX('+((coords[1]-point.x)/scale)+'px)';
                return ()=>el.style.transform=old;
            },wrong);
            tried.add('return');
        }
    }
    for (const pair of pairs.values()) if (pair.has('indirect arrow') && pair.has('indirect drop'))
        count('write and old value');
}
