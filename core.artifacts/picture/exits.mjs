// The heading is optional even on a jump. Read the actual scope exit,
// arm membership and transfer from the evidence for the combined dot.
export function evidence({checks:c}) {
    const arms=new Map(c.witnesses.map(w=>[w.body,w.arms]));
    const dots={};
    for (const [id,i] of c.marks.elements) {
        const m=c.marks.list[i];
        if (m.kind!=='Dot') continue;
        const jump=[], other=[], activity=[];
        for (const [body,part] of m.reason.parts) for (const r of part.causes) {
            const e=r.data.Event, kind=e?.what;
            if (!kind || typeof kind!=='object') continue;
            const who=kind.Leaves?.part ?? kind.Leaves?.what;
            const data={body,arms:r.arms,at:r.at,place:who?.place,heading:!!e.when};
            const leaves=kind.Leaves?.then;
            if (leaves?.Dropped || leaves==='IfPresent' || leaves?.IfPresent || kind.Destruction?.Part) {
                (r.jump!=null ? jump : other).push(data);
            } else if (kind.Destruction?.Old) other.push(data);
            else if (!kind.Leaves) {
                const give=kind.Transfer?.Give;
                activity.push({...data,move:give?.method==='Move',place:give?.from.value.place});
            }
        }
        if (!jump.length && !other.length) continue;
        const different=(a,b)=>a.body===b.body && a.arms.some(x=>b.arms.some(y=>
            x!==y && arms.get(a.body)[x].group===arms.get(a.body)[y].group));
        const conflicts=jump.concat(other).flatMap(a=>activity.filter(b=>different(a,b))
            .map(b=>b.move && a.place && JSON.stringify(a.place)===JSON.stringify(b.place)?'move':'activity'));
        const conflict=conflicts.includes('move')?'move':conflicts[0];
        dots[id]=[jump.length>0,other.length>0,conflict,jump.some(x=>!x.heading)];
    }
    return dots;
}

export default function exits({timeline,marks,count,issue,plant,hit},proof) {
    const at=(path,i)=>path.getPointAtLength(i).matrixTransform(path.getScreenCTM());
    const center=el=>{
        const b=el.getBoundingClientRect();
        return {x:b.left+b.width/2,y:b.top+b.height/2};
    };
    const dist=(p,q)=>Math.hypot(p.x-q.x,p.y-q.y);
    const scale=timeline.getScreenCTM().a;
    const ticks=[...timeline.querySelectorAll('path.tick')].map(el=>
        ({el,root:at(el,0),end:at(el,10)}));
    const ends=[...timeline.querySelectorAll('g.tick')].map(el=>
        ({el,pos:center(el.querySelector('circle')),tri:el.querySelector('polygon')}));
    const tried=new Set();
    for (const m of marks) {
        if (m.dataset.rvKind!=='dot') continue;
        const circle=m.matches('circle')?m:m.querySelector(':scope > circle');
        const a=center(circle);
        const edge=ticks.find(({el,root})=>el.dataset.hash===m.dataset.hash && dist(root,a)<.3*scale);
        const tip=edge && ends.find(({el,pos})=>el.dataset.hash===m.dataset.hash && dist(edge.end,pos)<6*scale);
        const p=proof[m.dataset.rvId];
        if (!p && !tip) continue;
        const [jump,other,conflict,noHeading]=p||[];
        const tris=[m.querySelector(':scope > polygon'),tip?.tri].filter(Boolean);
        const has=(at)=>tris.some(t=>{
            const s=getComputedStyle(t);
            return (s.fill!=='none' || s.stroke!=='none') && s.visibility==='visible' &&
                dist(center(t),at)<2*scale;
        });
        count('scope or replacement');
        if (conflict) count('different arm '+conflict);
        const separate=()=>{
            if (!edge) return false;
            const s=getComputedStyle(edge.el);
            return s.visibility==='visible' && s.stroke!=='none' &&
                +s.opacity>0 && +s.strokeOpacity>0 && dist(edge.root,edge.end)>8*scale;
        };
        if (conflict && jump && !other) {
            if (!separate()) issue('two ways without separate end '+conflict,m);
            else if (!tried.has('arm')) {
                plant('erase the departing stroke',edge.el,path=>{
                    const old=path.style.stroke;
                    path.style.stroke='none';
                    return ()=>{path.style.stroke=old;};
                },()=>!separate());
                tried.add('arm');
            }
        }
        if (jump && edge) {
            count('early exit on spur');
            if (noHeading) count('unheaded early exit');
            const valid=()=>tip && has(tip.pos) && has(a)===other;
            if (!valid()) {
                issue('exit at wrong end',m,[conflict,other,!!tip,has(a)]);
                if (!other && conflict && has(a)) issue('drop on other arm '+conflict,m);
            } else if (!tried.has('end')) {
                plant('give exit to main dot',tip.tri,t=>{
                    const old=t.style.transform;
                    t.style.transform='translate('+((a.x-tip.pos.x)/scale)+'px,'+((a.y-tip.pos.y)/scale)+'px)';
                    return ()=>{t.style.transform=old;};
                },()=>!valid());
                tried.add('end');
            }
        }
        if (!tip) continue;
        count('drop triangles on spur');
        const reaches=()=>hit(tip.pos.x,tip.pos.y)===m;
        if (!reaches()) issue('inaccessible exit triangle',m);
        else if (!tried.has('hit')) {
            plant('ignore exit hover',tip.el,t=>{
                const old=t.style.pointerEvents;
                t.style.pointerEvents='none';
                return ()=>{t.style.pointerEvents=old;};
            },()=>!reaches());
            tried.add('hit');
        }
    }
}
