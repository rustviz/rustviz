// A binding can continue alongside a write through a reference. If
// the binding ends there, possibly in only one arm, it needs to meet
// its action. Check both rails of each hollow line in screen space.
export default function terminals({timeline,marks,count,issue,plant}) {
    const scale=timeline.getScreenCTM().a;
    const dots=new Map(),ends=new Map(),starts=new Map(),joins=new Map(),pairs=new Map();
    const add=(collection,hash,value)=>{
        if (!collection.has(hash)) collection.set(hash,[]);
        collection.get(hash).push(value);
    };
    const close=(a,b)=>Math.hypot(a.x-b.x,a.y-b.y)<.75*scale;
    for (const m of marks) {
        const kind=m.dataset.rvKind;
        if (kind==='dot') {
            const centres=m.matches('circle')?[m]:m.querySelectorAll(':scope > circle');
            for (const c of centres) add(dots,m.dataset.hash,c);
            if (centres.length===2) add(pairs,m.dataset.hash,[...centres]);
        }
        if (kind!=='line' && kind!=='branch_line') continue;
        const lines=[...m.children].filter(l=>l.style.pointerEvents!=='stroke');
        for (let i=0;i<lines.length;i++) {
            const a=lines[i],b=a.classList.contains('hollow')?lines[++i]:a;
            function corner(j) {
                const at=l=>l.points[j].matrixTransform(l.getScreenCTM());
                const p=at(a),q=at(b);
                return {x:(p.x+q.x)/2,y:(p.y+q.y)/2};
            }
            const last=a.points.length-1;
            add(starts,a.dataset.hash,corner(0));
            for (let j=1;j<last;j++) add(joins,a.dataset.hash,[m,corner(j)]);
            add(ends,a.dataset.hash,[m,corner(last)]);
        }
    }
    // Where both roles have a dot on the first or last row
    // of a strand, the strand should reach the referent itself.
    let moved=false;
    for (const path of timeline.querySelectorAll('path.mutref,path.staticref')) {
        const both=pairs.get(path.dataset.hash);
        if (!both) continue;
        for (const at of [0,path.getTotalLength()]) {
            const pt=path.getPointAtLength(at).matrixTransform(path.getScreenCTM());
            const centre=c=>new DOMPoint(c.cx.baseVal.value,c.cy.baseVal.value).matrixTransform(c.getScreenCTM());
            for (const pair of both) {
                const [holder,target]=pair.sort((a,b)=>centre(a).x-centre(b).x);
                if (Math.abs(pt.y-centre(target).y)>scale) continue;
                count('strand ends with both roles');
                const meets=()=>close(pt,centre(target));
                if (!meets()) issue('strand misses distinct target',holder.parentNode,[pt.x,pt.y,centre(target).x]);
                else if (!moved) {
                    plant('pull referent off its strand',target,c=>{
                        const old=c.style.transform;
                        c.style.transform='translateX(12px)';
                        return ()=>c.style.transform=old;
                    },()=>!meets());
                    moved=true;
                }
            }
        }
    }
    let tried=false;
    for (const [hash,points] of ends) {
        const targets=dots.get(hash)||[];
        const next=starts.get(hash);
        const centre=c=>new DOMPoint(c.cx.baseVal.value,c.cy.baseVal.value).matrixTransform(c.getScreenCTM());
        for (const [m,pt] of points) {
            // A side leg can also stop at the middle of another
            // segment. Only test an end on a row with its own dot.
            const onRow=targets.filter(c=>Math.abs(centre(c).y-pt.y)<scale);
            if (!onRow.length) continue;
            if (next.some(p=>close(p,pt))) {count('holder carries on');continue;}
            // A leg can join a passing line at an actual vertex
            // while another arm acts on the very same row.
            if (joins.get(hash)?.some(([n,p])=>n!==m && close(p,pt))) {
                count('meeting inside a line');continue;
            }
            count('end on a marked row');
            const reaches=()=>onRow.some(c=>close(centre(c),pt) && getComputedStyle(c).visibility==='visible');
            if (!reaches()) issue('line stops short of action',m,[pt.x,pt.y,onRow.map(c=>centre(c).x)]);
            else if (!tried) {
                plant('separate a terminal dot',onRow,cs=>{
                    const old=cs.map(c=>c.style.transform);
                    for (const c of cs) c.style.transform='translateX(12px)';
                    return ()=>cs.forEach((c,i)=>c.style.transform=old[i]);
                },()=>!reaches());
                tried=true;
            }
        }
    }
}
