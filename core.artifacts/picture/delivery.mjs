// A named loan on an arrow and the receipt at the reached store
// describe the same operation. Pair them by body, receiving column,
// compiler point and holder place. The selected token can be shared
// by multiple steps of a coercion.
export function evidence({checks:c}) {
    const bodies=new Map(c.rustc.map(w=>[w.body,w]));
    const arrow=new Map(),dot=new Map();
    for (const [id,i] of c.marks.elements) {
        const m=c.marks.list[i], outgoing=m.kind==='Arrow';
        const column=(outgoing?m.to:m.on)?.Column;
        if (!column || (!outgoing && m.kind!=='Dot')) continue;
        const order=(c.steps[i]||[]).map(step=>step.map(([p,j])=>
            m.reason.parts[p][1].causes[j]));
        for (const [item,list] of (c.bullets[i]||[]).entries()) {
            const all=list.flatMap(k=>order[k]);
            if (all.length!==1) continue;
            const r=all[0],ev=r.data.Event;
            if (!ev || ev.when || ev.may) continue;
            const lend=ev.what.Transfer?.Lend,store=ev.what.Store?.Borrow;
            if (outgoing ? !lend || lend.duration?.Borrow?.then!=='Made' : !store) continue;
            const loan=outgoing?lend.from.value:store.loan;
            const holder=(outgoing?lend.to.value:store.by)?.Holder?.place;
            const point=outgoing?lend.to.at?.Column?.[1]:r.at;
            if (!loan || !holder || point==null) continue;
            const where=JSON.stringify([m.body,column.hash,point,holder]);
            const destination=bodies.get(m.body).vars[holder.local];
            const immutable=!holder.projection.length && destination?.immutable_ref && loan.how==='Mutable';
            const map=outgoing?arrow:dot;
            if (!map.has(where)) map.set(where,[]);
            map.get(where).push({id,item,how:loan.how,point,immutable,body:m.body,
                behind:!!(outgoing?lend.duration.Borrow.reborrow:store.reborrow),
                place:loan.what.place});
        }
    }
    const tests=[];
    for (const [k,left] of arrow) {
        const right=dot.get(k);
        if (left.length!==1 || right?.length!==1) continue;
        const [a]=left,[b]=right;
        const cause=a.how!==b.how?'mode':a.behind!==b.behind?'reborrow':
            JSON.stringify(a.place)!==JSON.stringify(b.place)?'place':null;
        tests.push([a.id,a.item,b.id,b.item,a.body,a.point,cause,!!(a.immutable && b.immutable)]);
    }
    return tests;
}
export default function delivery({marks,tooltip,fire,count,issue,plant},tests) {
    const ids=new Map(marks.map(m=>[m.dataset.rvId,m]));
    function read(m,index) {
        fire(m,'mouseenter');
        fire(m,'mousemove');
        const items=[...tooltip.querySelectorAll('li')];
        const box=items.length?items[index]:tooltip;
        if (!box || !sentence(box) || box.getBoundingClientRect().width<=0)
            throw Error('missing hover item on '+m.dataset.rvId);
        return box;
    }
    // The sentence may contain marked names. Compare the rendered
    // words independently of the heading and the source keys.
    function sentence(box) {
        return [...box.childNodes].filter(n=>!['sup','strong'].includes(n.localName))
            .map(n=>n.textContent).join('');
    }
    let tried=false;
    for (const [id,i,end,j,body,at,cause,mode] of tests) {
        const arrow=ids.get(id),dot=ids.get(end);
        const first=sentence(read(arrow,i));
        fire(arrow,'mouseleave');
        const other=read(dot,j);
        count('arrow and receipt');
        const disagree=()=>first!==sentence(other);
        if (cause && disagree()) issue('receipt changes '+cause,dot,[id,body,at]);
        if (cause && !disagree()) count('different evidence for same words '+cause);
        if (!cause && disagree()) count('other wording difference');
        if (mode) count('exclusive loan to shared binding');
        if (!tried && !disagree()) {
            plant('replace one receipt',other,entry=>{
                const saved=[...entry.childNodes];
                entry.textContent='?';
                return ()=>entry.replaceChildren(...saved);
            },disagree);
            tried=true;
        }
        fire(dot,'mouseleave');
    }
}
