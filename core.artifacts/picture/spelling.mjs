// A correctly coloured token inside a correctly positioned underline
// can still identify a different binding from the action in the item.
export function evidence({checks:c}) {
    const dots={};
    for (const [id,i] of c.marks.elements) {
        const m=c.marks.list[i], col=m.on?.Column;
        if (m.kind!=='Dot' || !col || !c.bullets[i]) continue;
        const whole=col.places.filter(p=>!p.projection.length);
        if (!whole.length) continue;
        const items=c.bullets[i].map(item=>{
            const subjects=[];
            for (const s of item) for (const [a,b] of c.steps[i][s]) {
                const [body,part]=m.reason.parts[a], r=part.causes[b];
                const op=r.data.Event?.what?.Transfer;
                const who=op?.Give?.from?.value ?? op?.Lend?.from?.value?.what;
                if (!who?.place || !who.var || who.place.projection.length) continue;
                if (body!==col.body || !whole.some(p=>p.local===who.place.local)) continue;
                subjects.push([who.var,op.Give?.method||'Lend',r.at]);
            }
            return subjects;
        });
        if (items.some(a=>a.length)) dots[id]=[String(col.hash),items];
    }
    return dots;
}

export default function spelling({marks,source,count,issue,plant,fire},dots) {
    const headers=new Map(marks.filter(m=>m.dataset.rvKind==='header')
        .map(m=>[m.dataset.hash,m]));
    const byName=new Map();
    for (const t of source.querySelectorAll('#code > text tspan[data-hash]')) {
        if (t.querySelector('tspan[data-hash]') || !headers.has(t.dataset.hash)) continue;
        const name=t.textContent.trim().replace(/^r#/,'').normalize();
        if (!byName.has(name)) byName.set(name,[]);
        byName.get(name).push(t);
    }
    const fill=t=>getComputedStyle(t).fill;
    const tried=new Set();
    for (const m of marks) {
        const test=dots[m.dataset.rvId];
        if (!test) continue;
        const [hash,items]=test;
        const column=headers.get(hash);
        if (!column) continue;
        const info=JSON.parse(m.dataset.rvDetails);
        fire(m,'mouseenter');
        const lines=new Map();
        const under=source.querySelectorAll('.rv-pieces line');
        for (const line of under) {
            const key=+line.dataset.rvPiece;
            if (!lines.has(key)) lines.set(key,[]);
            const list=lines.get(key);
            const row=info.pieces[key-1][list.length][0];
            list.push([row,line]);
        }
        for (const [i,subjects] of items.entries()) for (const [name,method,at] of subjects) {
            const ranges=info.items[i].pieces.flatMap(k=>lines.get(k)||[]);
            const covers=t=>{
                const b=t.getBoundingClientRect(),mid=b.left+b.width/2;
                const n=+t.closest('text').dataset.rvLine;
                return ranges.some(([row,l])=>{
                    const r=l.getBoundingClientRect();
                    return row===n && r.left<mid && mid<r.right;
                });
            };
            count('whole sources '+method);
            // A closure may use its own field to show the capture of
            // a variable in the enclosing body. Compare spellings
            // which actually name a binding in the subject's body.
            const tokens=byName.get(name.normalize())?.filter(t=>
                headers.get(t.dataset.hash).dataset.rvBody===column.dataset.rvBody && covers(t)) || [];
            if (!tokens.length) continue;
            count('underlined names '+method);
            const matches=()=>tokens.some(t=>fill(t)===fill(column));
            if (!matches()) {
                issue('underline names another binding '+method,m,[i,at,hash,tokens.map(t=>t.dataset.hash)]);
            } else if (!tried.has(method)) {
                plant('show other colour under '+method,tokens,ts=>{
                    const was=ts.map(t=>t.style.fill);
                    for (const t of ts) t.style.fill=fill(column)==='rgb(2, 3, 4)'?'red':'rgb(2,3,4)';
                    return ()=>ts.forEach((t,i)=>t.style.fill=was[i]);
                },()=>!matches());
                tried.add(method);
            }
        }
        fire(m,'mouseleave');
    }
}
