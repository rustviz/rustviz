// The alternatives at one cleanup must be tested together. rustc gives
// each incoming block, then refines it through preceding straight-line
// blocks. Keep every maximal such arrival, including both sides of joins.
function ways(arrivals,glue) {
    const shorter=new Set();
    for (const {via} of arrivals) {
        for (let i=1;i+1<via.length;i++) shorter.add(via.slice(i).join());
    }
    const live=new Set(glue.map(p=>JSON.stringify(p)));
    return arrivals.filter(a=>!shorter.has(a.via.join())).map(a=>
        a.parts.filter(p=>p.init && !p.absent && live.has(JSON.stringify(p.place)))
          .map(p=>JSON.stringify(p.place)));
}

export function evidence({checks:c}) {
    const marked=new Map(), cleanups=new Map(), found=[];
    for (const [id,i] of c.marks.elements) {
        const m=c.marks.list[i], col=m.on?.Column;
        if (m.kind!=='Dot' || !col) continue;
        for (const [body,p] of m.reason.parts) for (const r of p.causes) {
            if (r.fact?.Cleanup==null && r.fact?.FieldEnd==null) continue;
            if (r.jump!=null) continue;
            for (const place of col.places) {
                const key=[body,r.at,place.local].join();
                if (!marked.has(key)) marked.set(key,new Set());
                marked.get(key).add(id);
                if (!cleanups.has(id)) cleanups.set(id,new Set());
                cleanups.get(id).add(r.at);
            }
        }
    }
    const reports=new Map(c.rustc.map(r=>[r.body,r]));
    for (const w of c.witnesses) {
        const rust=reports.get(w.body);
        if (!rust) continue;
        const locations=new Map(w.locations.map((p,i)=>[p.join(),i]));
        for (const e of rust.events) {
            if (e.k!=='DropSite' || e.replace || !e.glue || !e.arrivals.length || e.place.projection.length) continue;
            const at=locations.get(e.at.join()), local=e.place.local;
            const ids=marked.get([w.body,at,local].join());
            if (!ids) continue;
            const ending=w.cleanup.filter(k=>k.at===at && k.jump==null && k.whole.local===local);
            const actual=rust.runtime.filter(d=>d.glue && !d.cleanup && d.place?.local===local &&
                d.at?.join()===e.at.join());
            // An initialized field can itself contain an empty
            // variant. Its parent's move paths cannot establish
            // that the payload behind a discriminant test survives.
            const parts=actual.filter(d=>!d.variant_gate).map(d=>d.place)
                .filter(p=>p.projection.length);
            // Move data can mark a payload initialized even on an
            // arrival with a different discriminant. Only admit a
            // downcast proved here for every way into this drop.
            const certainVariant=p=>p.projection.every((q,i)=>q.downcast==null ||
                (i===0 && ending.length && ending.every(k=>
                    k.variants?.length===1 && k.variants[0]===q.downcast)));
            // A destructor-bearing field never moved on its own can
            // lack a move path. Follow the actual elaborated drop to
            // the nearest tracked prefix in the covering set. Other
            // initialized fields may be empty variants or lack glue.
            const tracked=e.arrivals[0].parts.map(p=>p.place);
            const prefix=(a,b)=>a.projection.length<=b.projection.length &&
                a.projection.every((v,i)=>JSON.stringify(v)===JSON.stringify(b.projection[i]));
            const keys=new Set(e.glue_paths.map(p=>JSON.stringify(p)));
            const cover=parts.filter(certainVariant).map(p=>
                tracked.filter(t=>prefix(t,p)).sort((a,b)=>b.projection.length-a.projection.length)[0])
                .filter(q=>q && (keys.has(JSON.stringify(q)) || parts.some(p=>prefix(p,q))));
            const alternatives=ways(e.arrivals,cover);
            const each=alternatives.every(a=>a.length);
            const common=each && alternatives[0].some(p=>alternatives.every(a=>a.includes(p)));
            const product=rust.vars[local]?.product_fields>1 &&
                actual.some(d=>!d.guard && !d.variant_gate && !d.place.projection.length) &&
                ending.some(k=>!k.member && k.ladder==='Always' && k.original==='Always');
            // The owner can have no move path for an untouched field.
            // The unconditional drop of the product survives in the
            // elaboration even when other parts were moved.
            // A dot can answer for other normal exits as well. One
            // unconditional cleanup does not make those unconditional.
            const shared=[...ids].some(id=>cleanups.get(id).size>1);
            const kind=product?(shared?'shared exits':e.arrivals.every(a=>a.whole)?
                'intact product':'retained product'):common?'same part':each?'different parts':null;
            if (kind || ending.some(k=>k.member)) found.push([[...ids],w.body,at,kind,alternatives.length]);
        }
    }
    return found;
}

export default function survivors({marks,count,issue,plant},sites) {
    const all=new Map(marks.map(m=>[m.dataset.rvId,m])), tried=new Set();
    for (const [ids,body,at,kind,n] of sites) {
        if (!kind) {
            count('no certain part from arrivals');
            continue;
        }
        const first=all.get(ids[0]);
        const shapes=ids.flatMap(id=>[...all.get(id).querySelectorAll(':scope > polygon')]);
        const painted=p=>{
            const b=p.getBoundingClientRect(),s=getComputedStyle(p);
            return s.visibility==='visible' && +s.opacity>0 && b.width>1 && b.height>1 &&
                (s.fill!=='none' || s.stroke!=='none');
        };
        const any=()=>shapes.some(painted);
        const filled=()=>shapes.some(p=>painted(p) && getComputedStyle(p).fill!=='none');
        count('certain '+kind);
        count('arrivals '+kind,n);
        if (!any()) issue('no sign for '+kind,first,[body,at,ids]);
        else if (!tried.has(kind)) {
            plant('remove signs for '+kind,shapes,ps=>{
                const old=ps.map(p=>p.style.visibility);
                for (const p of ps) p.style.visibility='hidden';
                return ()=>ps.forEach((p,i)=>p.style.visibility=old[i]);
            },()=>!any());
            tried.add(kind);
        }
        // Different conditional fields can answer together. Only a
        // single unconditional product here calls for a solid sign.
        if (!kind.endsWith('product') || !any()) continue;
        if (!filled()) issue('only conditional for '+kind,first,[body,at,ids]);
        else if (!tried.has('outline')) {
            plant('outline an unconditional product',shapes,ps=>{
                const old=ps.map(p=>p.getAttribute('style'));
                for (const p of ps) {p.style.fill='none';p.style.stroke='red';}
                return ()=>ps.forEach((p,i)=>p.setAttribute('style',old[i]));
            },()=>!filled());
            tried.add('outline');
        }
    }
}
