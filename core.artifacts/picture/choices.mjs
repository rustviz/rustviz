// Several statements at one dot can each describe a true action,
// but appear unconditional even when they cannot both take place.
// Keep all the compiler witnesses supporting one displayed item.
export function evidence({checks:c}) {
    const bodies=new Map(c.witnesses.map(w=>[w.body,w]));
    const paths=new Map();
    function reach(body) {
        if (!paths.has(body)) {
            const w=bodies.get(body);
            const next=Array.from({length:w.locations.length+1},()=>[]);
            for (const [a,b] of w.edges) next[a].push(b);
            const cache=new Map();
            paths.set(body,i=>{
                if (!cache.has(i)) {
                    const seen=new Set([i]);
                    for (const n of seen) for (const k of next[n]||[]) seen.add(k);
                    cache.set(i,seen);
                }
                return cache.get(i);
            });
        }
        return paths.get(body);
    }
    function action(r) {
        const event=r.data.Event;
        if (!event || event.may) return;
        const k=event.what;
        if (k.Transfer?.Give) return 'transfer';
        if (k.Transfer?.Lend) return 'lend';
        if (k.Store) return 'receipt';
        if (k.Inspect) return 'read';
    }
    const cases=[];
    for (const [id,i] of c.marks.elements) {
        const m=c.marks.list[i], bullets=c.bullets[i]||[];
        if (m.kind!=='Dot' || bullets.length<2) continue;
        const steps=(c.steps[i]||[]).map(step=>step.map(([p,k])=>
            m.reason.parts[p][1].causes[k]));
        const entries=bullets.map(group=>group.flatMap(k=>steps[k]));
        const pairs=[];
        for (let j=0;j<entries.length;j++) {
            const left=entries[j],kind=left.length && action(left[0]);
            if (!kind || !left.every(r=>action(r)===kind)) continue;
            for (let k=j+1;k<entries.length;k++) {
                const right=entries[k];
                if (!right.length || !right.every(r=>action(r)===kind)) continue;
                const from=reach(m.body);
                const possible=left.some(a=>right.some(b=>from(a.at).has(b.at) || from(b.at).has(a.at)));
                pairs.push([j,k,kind,possible,left.map(a=>a.at),right.map(a=>a.at)]);
            }
        }
        if (pairs.length) cases.push([id,pairs]);
    }
    return cases;
}

export default function choices({marks,fire,tooltip,count,issue,plant},cases) {
    if (!cases.length) return;
    const ids=new Map(marks.map(m=>[m.dataset.rvId,m]));
    const visible=m=>m && getComputedStyle(m).visibility==='visible' &&
        +getComputedStyle(m).opacity>0 && m.getBoundingClientRect().width>0;
    const heading=item=>{
        const prev=item.parentElement.previousElementSibling;
        return prev?.localName==='strong' && visible(prev)?prev:null;
    };
    const tried=new Set();
    for (const [id,pairs] of cases) {
        const m=ids.get(id);
        fire(m,'mouseenter');
        fire(m,'mousemove');
        const items=[...tooltip.querySelectorAll('li')];
        for (const [j,k,kind,possible,a,b] of pairs) {
            const left=items[j],right=items[k];
            const both=()=>visible(left) && visible(right);
            if (!both()) {issue('missing paired '+kind,m,[j,k]);continue;}
            if (possible) {
                count('compatible '+kind);
                if (!tried.has(kind)) {
                    plant('remove the other '+kind,right,el=>{
                        const old=el.style.display;
                        el.style.display='none';
                        return ()=>el.style.display=old;
                    },()=>!both());
                    tried.add(kind);
                }
                continue;
            }
            count('exclusive '+kind);
            const badge=li=>li.querySelector('sup')?.textContent;
            const keys=badge(left)!==badge(right)?'different numbers':
                badge(left)?'same numbers':'no numbers';
            count('exclusive '+kind+' '+keys);
            const different=()=>heading(left)?.textContent!==heading(right)?.textContent;
            if (!different()) issue('jointly impossible '+kind,m,[j,k,a,b]);
            else if (!tried.has('titles '+kind)) {
                const titles=[...new Set([heading(left),heading(right)].filter(Boolean))];
                plant('erase conditions '+kind,titles,els=>{
                    const old=els.map(el=>el.style.display);
                    for (const el of els) el.style.display='none';
                    return ()=>els.forEach((el,i)=>el.style.display=old[i]);
                },()=>!different());
                tried.add('titles '+kind);
            }
        }
        fire(m,'mouseleave');
    }
}
