// Does a visible end for a named loan ever reach a mark? Keep the
// loan's number through copies, reborrows and returns on the same row.
export function evidence({checks:c}) {
    const made=new Map(), ends=new Map();
    for (const [id,i] of c.marks.elements) {
        const m=c.marks.list[i];
        if (m.kind!=='Arrow' && m.kind!=='Dot') continue;
        for (const [body,part] of m.reason.parts) for (const r of part.causes) {
            const event=r.data.Event?.what;
            const lends=event?.Transfer?.Lend;
            const loan=lends?.from.value.loan;
            if (m.kind==='Arrow' && loan!=null && lends.to.value.Holder &&
                lends.duration?.Borrow?.then==='Made') made.set(body+'/'+loan,[id,r.at]);
            const back=event?.Transfer?.Back?.to.value.loan??event?.End?.loan?.loan;
            if (back==null) continue;
            const k=body+'/'+back;
            if (!ends.has(k)) ends.set(k,new Set());
            ends.get(k).add(id);
        }
    }
    const groups=[];
    for (const w of c.witnesses) {
        const tested=new Set();
        for (const r of w.releases) {
            if (!r.cause?.visible || !r.cause.unused_after || tested.has(r.loan)) continue;
            const k=w.body+'/'+r.loan;
            if (!made.has(k)) continue;
            tested.add(r.loan);
            const [id,start]=made.get(k);
            const when=r.during && !r.before && !r.after && r.from===start?'at creation':'later';
            groups.push([id,[...ends.get(k)||[]],when,w.body,r.loan,start,r.from,r.to]);
        }
    }
    return groups;
}

export default function releases({marks,count,issue,plant},groups) {
    if (!groups.length) return;
    const ids=new Map(marks.map(m=>[m.dataset.rvId,m]));
    const seen=m=>m && m.getBoundingClientRect().width>1 &&
        getComputedStyle(m).visibility==='visible' && +getComputedStyle(m).opacity>0;
    const tried=new Set();
    for (const [id,ends,when,...site] of groups) {
        const begin=ids.get(id);
        if (!seen(begin)) {issue('hidden loan',begin,site);continue;}
        count('visible unused end '+when);
        const back=ends.map(id=>ids.get(id));
        const onPage=()=>back.some(m=>seen(m) && m.dataset.tooltipText);
        if (!onPage()) issue('no unused end '+when,begin,site);
        else if (!tried.has(when)) {
            plant('remove unused end '+when,back,ms=>{
                const old=ms.map(m=>m.style.visibility);
                for (const m of ms) m.style.visibility='hidden';
                return ()=>ms.forEach((m,i)=>m.style.visibility=old[i]);
            },()=>!onPage());
            tried.add(when);
        }
    }
}
