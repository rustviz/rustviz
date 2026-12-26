// For the core. A short loan to a call may itself be the last event
// of the path. Read the exact item of the live tooltip and inspect
// the successor of its own terminator.
export function evidence({checks:c}) {
    const graphs=new Map(c.witnesses.map(w=>[w.body,w]));
    const code=new Map(c.rustc.map(b=>[b.body,b]));
    const dots={};
    for (const [id,i] of c.marks.elements) {
        const m=c.marks.list[i];
        if (m.kind!=='Dot' || !c.bullets[i]) continue;
        const tests=c.bullets[i].map(item=>{
            const events=[];
            for (const step of item) for (const [p,k] of c.steps[i][step]) {
                const [body,part]=m.reason.parts[p];
                const r=part.causes[k], transfer=r.data.Event?.what?.Transfer?.Lend;
                if (transfer?.duration?.Borrow?.then!=='OnlyHere') continue;
                const at=transfer.to.at.Call;
                if (at==null) continue;
                const [block,slot]=graphs.get(body).locations[at];
                const b=code.get(body).blocks[block], blocks=code.get(body).blocks;
                if (!b?.end || b.end[1]!==slot || b.end[0]!==block) continue;
                const ordinary=b.targets.some(([j])=>!blocks[j].cleanup);
                // A method invoked while evaluating a panic argument
                // can itself return. Is the named sign that very call
                // or the macro on whose failure path it is evaluated?
                const failure=r.forks?.some(f=>f.failure_only && f.kind==='Macro' &&
                    r.sign?.token?.[0]===f.source[0] && r.sign?.name.endsWith('!'));
                events.push({body,at,block,ordinary,failure});
            }
            return events;
        });
        if (tests.some(v=>v.length)) dots[id]=tests;
    }
    return dots;
}

export default function endpoints({marks,tooltip,count,issue,plant,fire},dots) {
    let tried=false;
    for (const m of marks) {
        const tests=dots[m.dataset.rvId];
        if (!tests) continue;
        fire(m,'mouseenter');
        fire(m,'mousemove');
        const items=tests.length>1?[...tooltip.querySelectorAll('li')]:[tooltip];
        for (const [i,events] of tests.entries()) {
            if (!events.length) continue;
            const ui=items[i];
            if (!ui) {issue('missing call explanation',m,i); continue;}
            const promises=()=>ui.textContent.includes('until it returns');
            for (const ev of events) {
                count('short loans to call');
                if (!promises()) continue;
                count('spoken short return');
                const backed=()=>!promises() || ev.ordinary && !ev.failure;
                if (!backed()) issue(ev.ordinary?'return of failure-only macro':'return without normal edge',m,ev);
                else if (!tried) {
                    plant('remove only ordinary successor',ev,e=>{
                        e.ordinary=false;
                        return ()=>e.ordinary=true;
                    },()=>!backed());
                    tried=true;
                }
            }
        }
        fire(m,'mouseleave');
    }
}
