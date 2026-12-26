// A branch can have separate dots on the same written row even
// when no two strokes continue together below that row.
export function evidence({checks:c}) {
    const arms=new Map(c.witnesses.map(w=>[w.body,w.arms]));
    const points={};
    for (const [id,i] of c.marks.elements) {
        const m=c.marks.list[i], col=m.on?.Column;
        if (m.kind!=='Dot' || !col) continue;
        const sites=new Set(),ways=new Map();
        for (const [body,ps] of m.reason.parts) for (const r of ps.causes) {
            sites.add([body,r.at,r.jump??'',...r.arms].join('.'));
            for (const arm of r.arms) ways.set(arm,arms.get(body)[arm].group);
        }
        points[id]=[col.hash,[...sites],[...ways]];
    }
    return points;
}

export default function points({marks,count,issue,plant},proof) {
    const rows=new Map();
    const put=(dict,key,x)=>{
        if (!dict.has(key)) dict.set(key,[]);
        dict.get(key).push(x);
    };
    const x=m=>{
        const circle=m.matches('circle')?m:m.querySelector(':scope > circle');
        const b=circle.getBoundingClientRect();
        return (b.left+b.right)/2;
    };
    for (const m of marks) {
        if (!proof[m.dataset.rvId]) continue;
        const [hash,sites,arms]=proof[m.dataset.rvId];
        const row=m.dataset.rvBody+'/'+m.dataset.rvLine;
        put(rows,row+'/'+hash,{m,hash,row,sites,arms:new Map(arms)});
    }
    const groups=new Map();
    function compare(a,b,kind,l,r) {
        if (l>r) return compare(b,a,kind,r,l);
        const side=()=>Math.sign(x(a.m)-x(b.m));
        put(groups,[a.row,kind,l,r].join('/'),{a,b,kind,side});
    }
    for (const marks of rows.values()) {
        for (const [i,a] of marks.entries()) for (const b of marks.slice(0,i)) {
            count('paired dots');
            for (const p of a.sites) {
                if (b.sites.includes(p)) continue;
                for (const q of b.sites) if (!a.sites.includes(q))
                    compare(a,b,'points',p,q);
            }
            for (const [p,g] of a.arms) {
                if (b.arms.has(p)) continue;
                for (const [q,h] of b.arms) if (g===h && !a.arms.has(q))
                    compare(a,b,'dot arms',p,q);
            }
        }
    }
    const tried=new Set();
    for (const [key,pairs] of groups) {
        const first=pairs[0], kind=first.kind;
        const second=pairs.find(p=>p.a.hash!==first.a.hash);
        if (!second) continue;
        count('shared '+kind);
        const other=pairs.find(p=>!p.side() || p.side()!==first.side());
        if (other) {
            issue('reversed '+kind,first.a.m,[key,first.b.m.dataset.rvId,
                other.a.m.dataset.rvId,other.b.m.dataset.rvId]);
        } else if (!tried.has(kind)) {
            const {a,b,side}=second;
            const dx=2*(x(b.m)-x(a.m))/a.m.getScreenCTM().a;
            plant('reverse '+kind,a.m,m=>{
                const old=m.style.transform;
                m.style.transform='translateX('+dx+'px)';
                return ()=>{m.style.transform=old;};
            },()=>side()===-first.side());
            tried.add(kind);
        }
    }
}
