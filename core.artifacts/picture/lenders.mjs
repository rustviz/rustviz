// A single assertion can say that a list of lenders regain their
// rights together. Compare their *issuance* points. Equal endpoints
// after a join do not tell us whether the lenders coexisted.
export function evidence({checks:c}) {
    const seen=new Map();
    function body(id) {
        if (seen.has(id)) return seen.get(id);
        const w=c.witnesses.find(w=>w.body===id);
        const raw=c.rustc.find(w=>w.body===id);
        const loc=new Map(w.locations.map((p,i)=>[p.join(','),i]));
        const issued=new Map(raw.loans.map(k=>[k.loan,loc.get(k.at.join(','))]));
        const next=new Map();
        for (const [a,b] of w.edges) {
            if (!next.has(a)) next.set(a,[]);
            next.get(a).push(b);
        }
        const paths=new Map();
        function reaches(i,j) {
            if (!paths.has(i)) {
                const all=new Set([i]);
                for (const n of all) for (const k of next.get(n)||[]) all.add(k);
                paths.set(i,all);
            }
            return paths.get(i).has(j);
        }
        const result={issued,reaches};
        seen.set(id,result);
        return result;
    }
    const tests=[];
    function subject(r) {
        const event=r.data.Event;
        const t=event?.what.Transfer?.Back;
        const who=t?.from.value||event?.what.End;
        const debt=t?.to.value||event?.what.End?.loan;
        // A time such as “After the last pass” qualifies both
        // lenders equally. It does not turn “and” into alternatives.
        if (!debt || event.may || !who?.last || who.branch) return;
        return {owner:who.last.text,name:debt.what.text,how:debt.how,loan:debt.loan,at:r.at,when:event.when};
    }
    for (const [id,i] of c.marks.elements) {
        const m=c.marks.list[i];
        if (m.kind!=='Dot') continue;
        const steps=c.steps[i]||[];
        const batches=[];
        for (const [item,list] of (c.bullets[i]||[]).entries()) {
            const holds=list.flatMap(k=>steps[k].map(([p,j])=>subject(m.reason.parts[p][1].causes[j])));
            if (!holds.length || !holds.every(s=>s && s.when===holds[0].when && s.how===holds[0].how && s.owner===holds[0].owner)) continue;
            const names=new Map();
            for (const {name,loan} of holds) {
                if (!names.has(name)) names.set(name,new Set());
                names.get(name).add(loan);
            }
            if (names.size===1) {batches.push([item,'single']);continue;}
            const {issued,reaches}=body(m.body);
            const lenders=[...names].map(([name,keys])=>{
                const [loan]=keys;
                return [name,loan,keys.size===1?issued.get(loan):null];
            });
            if (lenders.some(([,k,p])=>k==null || p==null)) {
                batches.push([item,'ambiguous']);continue;
            }
            const excludes=[];
            for (let k=1;k<lenders.length;k++) {
                const q=lenders[k][2];
                for (let j=0;j<k;j++) {
                    const p=lenders[j][2];
                    if (!reaches(p,q) && !reaches(q,p)) excludes.push([j,k]);
                }
            }
            batches.push([item,'group',lenders,excludes,holds.map(r=>r.at),holds[0].owner,holds[0].how,holds[0].when]);
        }
        if (batches.length) tests.push([id,m.body,batches]);
    }
    return tests;
}
export default function lenders({marks,fire,tooltip,count,issue,plant},tests) {
    const ids=new Map(marks.map(m=>[m.dataset.rvId,m]));
    const tried=new Set();
    for (const [id,body,batches] of tests) {
        const dot=ids.get(id);
        fire(dot,'mouseenter');
        fire(dot,'mousemove');
        const items=[...tooltip.querySelectorAll('li')];
        const groups=new Map();
        for (const [j,kind,lenders,pairs,end,holder,how,when] of batches) {
            const sentence=items.length?items[j]:j===0?tooltip:null;
            const visible=()=>sentence && getComputedStyle(sentence).visibility==='visible' &&
                sentence.getBoundingClientRect().width>0 && sentence.textContent.trim().length>0;
            if (!visible()) {issue('missing release claim',dot,[body,j]);continue;}
            count('definite release '+kind);
            if (!tried.has(kind)) {
                plant('hide release '+kind,sentence,n=>{
                    const old=n.style.visibility;
                    n.style.visibility='hidden';
                    return ()=>n.style.visibility=old;
                },()=>!visible());
                tried.add(kind);
            }
            if (kind!=='group') continue;
            const names=lenders.map(l=>l[0]);
            const present=()=>names.every(s=>sentence.textContent.includes(s));
            if (!present()) {issue('unreadable lenders',dot,[names,sentence.textContent]);continue;}
            count('lenders named together');
            if (when) count('lenders named together with a time');
            if (!tried.has('name')) {
                plant('erase lenders',sentence,n=>{
                    const saved=[...n.childNodes];
                    n.textContent='?';
                    return ()=>n.replaceChildren(...saved);
                },()=>!present());
                tried.add('name');
            }
            if (pairs.length) {
                if (when) count('incompatible with a time');
                issue('incompatible lenders',dot,[body,j,end,lenders,pairs]);
                const key=JSON.stringify([holder,how,names.sort()]);
                if (groups.has(key)) count('repeated incompatible list');
                groups.set(key,j);
            }
        }
        fire(dot,'mouseleave');
    }
}
