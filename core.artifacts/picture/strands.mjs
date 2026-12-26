// Read the incidences before row contraction. A test can be repeated on
// the way out of a loop, and several exits can share a cleanup. Check
// the edges of every occurrence against the independent rustc witness.
import {readFileSync} from 'node:fs';
import {gunzipSync} from 'node:zlib';
import {join} from 'node:path';

export function nextSteps(w,{points,edges}) {
    const n=points.length;
    const next=Array.from({length:n+edges.length},()=>[]);
    const before=new Map(),along=new Map();
    const add=(map,k,i)=>{
        if (!map.has(k)) map.set(k,[]);
        map.get(k).push(i);
    };
    points.forEach((p,i)=>add(before,p,i));
    edges.forEach(([a,b,e],i)=>{
        const edge=w.edges[e],cut=w.occurrences.cuts[e];
        if (edge && !(points[a]===edge[0] || points[a]===cut))
            throw Error('wrong start of way '+e);
        if (edge && !(points[b]===edge[1] || points[b]===cut))
            throw Error('wrong end of way '+e);
        if (!edge && !(points[a]===w.locations.length && [0,w.locations.length].includes(points[b])))
            throw Error('unexpected edge outside compiler graph '+e);
        next[a].push(n+i);
        next[n+i].push(b);
        add(along,e,n+i);
    });
    function sites(at) {
        if ('Before' in at) return before.get(at.Before)||[];
        if ('Along' in at) return along.get(at.Along)||[];
        const [gap,end]=at.Entering;
        return w.cuts[gap][3].flatMap(e=>along.get(e)||[])
            .filter(i=>points[edges[i-n][1]]===end);
    }
    const reachable=from=>{
        const reached=new Set(from);
        for (const i of reached) for (const j of next[i]) reached.add(j);
        return reached;
    };
    return {sites,reachable};
}

export function evidence({checks:c},{suite,key}) {
    if (!c.strands.length) return [];
    // When measuring a saved page from before the graph was exported
    // use the occurrence list compiled for the identical input.
    const saved=()=>JSON.parse(gunzipSync(readFileSync(join(
        process.env.RV_PASSES,suite,'pages',key+'.json.gz')))).checks.passes;
    const located=new Map(c.passes||saved());
    const graphs=new Map(c.witnesses.filter(w=>located.has(w.body))
        .map(w=>[w.body,nextSteps(w,located.get(w.body))]));
    const ids=new Map(),lines=new Map();
    for (const [id,i] of c.marks.elements) {
        const m=c.marks.list[i];
        if (!(m.kind.Line || m.kind==='Bracket')) continue;
        const k=m.body+'/'+m.on.Column.hash;
        if (m.kind.Line) {
            if (!lines.has(k)) lines.set(k,[]);
            for (const [,part] of m.reason.parts) for (const r of part.causes)
                lines.get(k).push([...r.interval,r.fact.Line[1],!!r.data.State.Here]);
        } else {
            const r=m.reason.parts[0][1].causes[0];
            const f=r.fact.Strand;
            ids.set([k,f.above,f.below].join('/'),{
                id,off:r.data.State==='Elsewhere',
                target:r.data.State.Here?.Reference?.to.place,
            });
        }
    }
    const groups=new Map();
    for (const [body,hash,{Strand:{above,below}},support] of c.strands) {
        const k=body+'/'+hash;
        if (!groups.has(k)) groups.set(k,[]);
        const mark=ids.get([k,above,below].join('/'));
        if (!mark) throw Error('unmapped section '+k+' '+above);
        // Identical words can cover several intervals. Their union of
        // sites is too permissive at either end and inside the group.
        const has=new Set(support.map(s=>JSON.stringify(s)));
        const parts=lines.get(k).filter(([a,b,p])=>a<below && above<b && has.has(JSON.stringify(p)));
        const edges=[...new Set([above,below,...parts.flatMap(([a,b])=>[a,b])
            .filter(r=>above<r && r<below)])].sort((a,b)=>a-b);
        for (let i=1;i<edges.length;i++) {
            const a=edges[i-1],b=edges[i];
            let active=parts.filter(([x,y])=>x<=a && a<y);
            if (active.some(p=>p[3])) active=active.filter(p=>p[3]);
            const sites=active.flatMap(p=>graphs.get(body).sites(p[2]));
            if (!sites.length) throw Error('no occurrence for '+mark.id+' at '+a);
            groups.get(k).push({...mark,body,sites,above:a,below:b});
        }
    }
    const pairs=[];
    for (const group of groups.values()) {
        const {reachable}=graphs.get(group[0].body);
        let live=[],prev;
        for (const m of group.sort((a,b)=>a.above-b.above)) {
            if (m.above===prev?.below) {
                const next=reachable(live);
                live=m.sites.filter(x=>next.has(x));
                const named=prev.target && m.target && JSON.stringify(prev.target)!==JSON.stringify(m.target);
                const type=m.id===prev.id?'merged':m.off||prev.off?'waiting':named?'named':'other';
                const direct=reachable(prev.sites);
                const why=live.length?'possible':m.sites.some(x=>direct.has(x))?
                    'no single path through sequence':'no path across join';
                pairs.push([prev.id,m.id,type,why,c.rows[m.above]]);
            } else live=[];
            if (!live.length) live=m.sites;
            prev=m;
        }
    }
    return pairs;
}

export default function strands({source,timeline,marks,count,issue,plant},pairs) {
    if (!pairs.length) return;
    const y=new Map([...source.querySelectorAll('text[data-rv-line]')].map(t=>{
        const p=t.getStartPositionOfChar(0);
        return [+t.dataset.rvLine,new DOMPoint(0,p.y-5).matrixTransform(t.getScreenCTM()).y];
    }));
    const byId=new Map(marks.map(m=>[m.dataset.rvId,m]));
    const tried=new Set();
    for (const [a,b,type,why,row] of pairs) {
        const first=byId.get(a), last=byId.get(b);
        const p=first.lastElementChild, q=last.lastElementChild;
        const selector='path:is(.mutref,.staticref)[data-hash="'+p.dataset.hash+'"]';
        let end=p.getTotalLength(),start=0;
        if (a===b) {
            const mat=p.getScreenCTM();
            if (!y.has(row)) throw Error('missing code row '+row);
            while (end-start>.01) {
                const mid=(start+end)/2;
                if (p.getPointAtLength(mid).matrixTransform(mat).y<y.get(row)) start=mid;
                else end=mid;
            }
        }
        const sample=i=>{
            const e=i<0?p:q;
            return e.getPointAtLength((i<0?end:start)+i).matrixTransform(e.getScreenCTM());
        };
        const points=Array.from({length:33},(_,i)=>sample(i-16));
        if (Math.hypot(points[15].x-points[16].x,points[15].y-points[16].y)>2*p.getScreenCTM().d) {
            issue('displaced strand target',first,b);
            continue;
        }
        // A shared reference already has 3px dashes. Look for a break
        // appreciably wider than the spaces between them. Measure along
        // the two pointer paths, including either sloping end.
        const interrupted=()=>{
            const paths=[...timeline.querySelectorAll(selector)].filter(path=>{
                const s=getComputedStyle(path);
                return s.visibility==='visible' && s.stroke!=='none' && +s.opacity>0 && +s.strokeOpacity>0;
            }).map(path=>[path,path.getScreenCTM().inverse()]);
            let empty=0;
            for (const xy of points) {
                const ink=paths.some(([path,to])=>path.isPointInStroke(xy.matrixTransform(to)));
                empty=ink ? 0 : empty+1;
                if (empty>=8) return true;
            }
            return false;
        };
        const split=why!=='possible';
        count('touching '+type);
        if (split) count(why+' '+type);
        if (interrupted()!==split) {
            issue(split?'impossible unbroken '+type:'cut through possible sequence',first,[b,row,why]);
            continue;
        }
        if (tried.has(split+' '+(a===b))) continue;
        const path=[...timeline.querySelectorAll(selector)].find(el=>
            el.isPointInStroke(points[0].matrixTransform(el.getScreenCTM().inverse())) ||
            el.isPointInStroke(points.at(-1).matrixTransform(el.getScreenCTM().inverse())) );
        if (!path) continue;
        const to=path.getScreenCTM().inverse();
        const line=list=>list.map((pt,i)=>{
            const {x,y}=pt.matrixTransform(to);
            return (i?'L':'M')+' '+x+' '+y;
        }).join(' ');
        const d=split?line(points):line(points.slice(0,10))+' '+line(points.slice(-10));
        plant((split?'paint impossible bridge':'cut genuine continuation')+(a===b?' within mark':''),path,el=>{
            const old=el.getAttribute('d');
            el.setAttribute('d',d);
            return ()=>el.setAttribute('d',old);
        },()=>interrupted()!==split);
        tried.add(split+' '+(a===b));
    }
}
