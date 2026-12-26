// Compare active claims immediately above and below a change of
// state along one binding. A single path must be able to visit both
// places if there is no dot, fork or gap between them.
import {readFileSync} from 'node:fs';
import {gunzipSync} from 'node:zlib';
import {join} from 'node:path';
import {nextSteps} from './strands.mjs';

export function evidence({checks:c},{suite,key}) {
    let unrolled=new Map(c.passes);
    function pass(w) {
        // Older checks recorded occurrences only for bodies with
        // reference strands. Reuse the same compiler input.
        if (!unrolled.has(w.body) && process.env.RV_PASSES) {
            const path=join(process.env.RV_PASSES,suite,'pages',key+'.json.gz');
            unrolled=new Map(JSON.parse(gunzipSync(readFileSync(path))).checks.passes);
        }
        return nextSteps(w,unrolled.get(w.body));
    }
    const bodies=new Map(c.witnesses.map(w=>[w.body,w]));
    const graphs=new Map();
    function reach(w) {
        if (graphs.has(w.body)) return graphs.get(w.body);
        const n=w.locations.length+1;
        const next=Array.from({length:n+w.edges.length},()=>[]);
        w.edges.forEach(([a,b],i)=>{
            next[a].push(n+i);
            next[n+i].push(b);
        });
        // First visit every position reachable without going
        // round a loop. Then follow the back edges as well.
        const back=new Set(w.occurrences.backs.map(i=>n+i));
        const cache=new Map();
        const from=i=>{
            if (!cache.has(i)) {
                const seen=new Uint8Array(next.length), start=[i],later=[];
                seen[i]=1;
                for (const [todo,kind] of [[start,1],[later,2]]) {
                    for (const j of todo) {
                        if (kind===1 && back.has(j)) {later.push(j);continue;}
                        for (const k of next[j]||[]) {
                            if (!seen[k]) {seen[k]=kind;todo.push(k);}
                        }
                    }
                }
                cache.set(i,seen);
            }
            return cache.get(i);
        };
        const at=r=>{
            const where=r.fact?.Line?.[1];
            if (where?.Before!=null) return [where.Before];
            if (where?.Along!=null && w.edges[where.Along]) return [n+where.Along];
            if (where?.Entering) {
                const [gap,end]=where.Entering;
                return w.cuts[gap][3].filter(i=>w.edges[i]?.[1]===end).map(i=>i+n);
            }
            return [r.at];
        };
        let steps;
        function test(a,b) {
            const left=a.flatMap(at),right=b.flatMap(at);
            const goes=(l,r,n)=>l.some(i=>r.some(j=>from(i)[j]===n));
            if (goes(left,right,1)) return 'forward';
            if (goes(right,left,1)) return 'reverse';
            if (!goes(left,right,2) && !goes(right,left,2)) return 'exclusive';
            // One *drawn* pass may still include the final test
            // of a loop and its way out. Check its occurrence edges
            // against the compiler, including the repeated test.
            steps??=pass(w);
            const points=events=>events.flatMap(r=>steps.sites(r.fact.Line[1]));
            const one=points(a),two=points(b);
            const route=(a,b)=>{
                const seen=steps.reachable(a);
                return b.some(n=>seen.has(n));
            };
            if (!one.length || !two.length) return 'no occurrence';
            return route(one,two) || route(two,one)?'retest':'next pass';
        }
        graphs.set(w.body,test);
        return test;
    }
    const contacts=new Map();
    function contact(body,hash,row) {
        const k=[body,hash,row].join();
        if (!contacts.has(k)) contacts.set(k,{body,row,above:[],below:[],dots:[]});
        return contacts.get(k);
    }
    for (const [id,i] of c.marks.elements) {
        const m=c.marks.list[i],col=m.on?.Column;
        if (!col) continue;
        if (m.kind==='Dot') {
            contact(m.body,col.hash,m.rows[0]).dots.push(id);
            continue;
        }
        if (!m.kind.Line) continue;
        const spans=m.reason.parts.flatMap(([,part])=>part.causes).filter(r=>r.interval);
        if (!spans.length) continue;
        // An inlet can leave the middle of a longer stroke.
        // Keep the support at *each* possible joining height.
        for (const [side,i] of [['above',1],['below',0]]) {
            const at=new Map();
            for (const r of spans) {
                const row=r.interval[i];
                if (!at.has(row)) at.set(row,[]);
                at.get(row).push(r);
            }
            for (const [row,sites] of at) contact(m.body,col.hash,row)[side].push({id,sites});
        }
    }
    const results=[];
    const active=x=>x.sites.some(r=>r.data.State.Here);
    for (const {body,row,above,below,dots} of contacts.values()) {
        if (!above.some(active) || !below.some(active)) continue;
        const occurs=reach(bodies.get(body));
        const pairs=[];
        // One mark with the same claim across the row makes no
        // assertion of a change. A dashed wait explicitly refers
        // the reader to another path. Compare two active claims.
        for (const a of above.filter(active)) for (const b of below.filter(active)) {
            if (a.id===b.id) continue;
            const kind=occurs(a.sites,b.sites);
            pairs.push([a.id,b.id,kind]);
        }
        if (pairs.length)
            results.push([pairs,above.map(a=>a.id),below.map(b=>b.id),dots,c.rows[row]]);
    }
    return results;
}

export default function chains({source,marks,timeline,count,plant,issue},groups) {
    if (!groups.length) return;
    const scale=timeline.getScreenCTM().a;
    const ids=new Map(marks.map(m=>[m.dataset.rvId,m]));
    const levels=new Map();
    for (const t of source.querySelectorAll('#code > text[data-rv-line]')) {
        const p=t.getStartPositionOfChar(0);
        levels.set(+t.dataset.rvLine,new DOMPoint(p.x,p.y-5).matrixTransform(t.getScreenCTM()).y);
    }
    function ends(id,last,y) {
        const m=ids.get(id),lines=[...m.children],points=[];
        for (let i=0;i<lines.length;i++) {
            const path=lines[i];
            if (path.style.pointerEvents==='stroke') continue;
            const end=l=>l.points[last?l.points.length-1:0].matrixTransform(l.getScreenCTM());
            const p=end(path);
            if (path.classList.contains('hollow')) {
                const b=end(lines[++i]);
                p.x=(p.x+b.x)/2;
                p.y=(p.y+b.y)/2;
            }
            points.push({id,p});
        }
        return points.filter(a=>Math.abs(a.p.y-y)<scale);
    }
    const dot=id=>{
        const m=ids.get(id), circle=m.matches('circle')?m:m.querySelector('circle');
        const r=circle.getBoundingClientRect();
        return {x:r.left+r.width/2,y:r.top+r.height/2};
    };
    const distance=(a,b)=>Math.hypot(a.x-b.x,a.y-b.y)/scale;
    const tried=new Set();
    for (const [pairs,above,below,dots,row] of groups) {
        const y=levels.get(row);
        if (y==null) { count('unprinted change row'); continue; }
        const top=above.flatMap(id=>ends(id,true,y)),bottom=below.flatMap(id=>ends(id,false,y));
        const events=dots.map(dot);
        for (const [a,b,kind] of pairs) {
            const one=ids.get(a),two=ids.get(b);
            for (const {id,p} of top) {
                if (id!==a || !bottom.some(t=>t.id===b && distance(p,t.p)<1)) continue;
                if (events.some(e=>distance(p,e)<1)) {count('change at dot');continue;}
                if (top.filter(t=>distance(p,t.p)<1).length!==1 ||
                    bottom.filter(t=>distance(p,t.p)<1).length!==1) {
                    count('change at branch');
                    continue;
                }
                count('active contact '+kind);
                const ends=[];
                for (const m of [one,two]) {
                    const target=m.lastElementChild;
                    const route=[...target.points].map(q=>q.matrixTransform(target.getScreenCTM()));
                    if (m===one) route.reverse();
                    const starts=[];
                    for (let i=0;i+1<route.length;i++) {
                        const start=route[i],end=route[i+1],len=distance(start,end);
                        if (distance(p,start)>=1 || len<1) continue;
                        for (const d of [1,3,4.5]) {
                            const f=Math.min(.9,d/len);
                            starts.push([start.x+(end.x-start.x)*f,start.y+(end.y-start.y)*f]);
                        }
                    }
                    if (!starts.length) throw Error('missing pointer path on '+m.dataset.rvId);
                    ends.push(()=>starts.some(([x,y])=>document.elementsFromPoint(x,y).some(el=>m.contains(el))));
                }
                const open=()=>ends.every(t=>!t());
                const joined=()=>ends.every(t=>t());
                const gap=open();
                count((gap?'open ':joined()?'touching ':'one-sided ')+kind);
                const separate=kind==='exclusive' || kind==='next pass';
                if (kind==='no occurrence') {
                    issue('missing witness of change',one,[b,row]);
                } else if (separate && !gap) {
                    issue(kind==='exclusive'?'active change between exclusive arms':
                        'change crosses loop iterations',one,[b,row]);
                } else if (!separate && !joined()) {
                    issue('cut through a possible change',one,[b,row,kind]);
                } else if (separate && !tried.has(kind)) {
                    plant('join incompatible changes '+kind,[one,two],ms=>{
                        const old=ms.map(m=>m.style.clipPath);
                        for (const m of ms) m.style.clipPath='none';
                        return ()=>ms.forEach((m,i)=>m.style.clipPath=old[i]);
                    },joined);
                    tried.add(kind);
                } else if (!separate && !tried.has('cut')) {
                    plant('divide a change on one path',[two],ms=>{
                        const old=ms.map(m=>m.style.clipPath);
                        for (const m of ms) {
                            const local=p.matrixTransform(m.getScreenCTM().inverse());
                            const size=timeline.getBoundingClientRect();
                            const a=size.width/scale, b=size.height/scale;
                            m.style.clipPath="path(evenodd,'M0 0H"+a+"V"+b+"H0Z M0 "+
                                (local.y-6)+"H"+a+"v12H0Z') view-box";
                        }
                        return ()=>ms.forEach((m,i)=>m.style.clipPath=old[i]);
                    },()=>!joined());
                    tried.add('cut');
                }
            }
        }
    }
}
