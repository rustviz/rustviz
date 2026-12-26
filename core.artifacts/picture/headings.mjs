// Each heading covers one or more displayed items. Resolve a lone
// closing brace against the ends of the decisions behind that item.
export function evidence({checks:c}) {
    const bodies = new Map(c.witnesses.map(w=>[w.body,w]));
    const out = {};
    for (const [id,i] of c.marks.elements) {
        if (!c.bullets[i]) continue;
        const groups=c.bullets[i].map(sentences=>{
            const expected = [];
            for (const s of sentences) for (const [part,cause] of c.steps[i][s]) {
                const [body,reason] = c.marks.list[i].reason.parts[part];
                const r=reason.causes[cause], w=bodies.get(body);
                if (!r.piece || !w) continue;
                const [a,b]=r.piece;
                if (b-a!==1) continue;
                for (const index of r.arms) {
                    const arm=w.arms[index];
                    if (w.tests[index][0][1]===b && /pass$/.test(arm.lane))
                        expected.push([c.rows[arm.end],arm.lane,body,r.at,arm.row]);
                }
            }
            return expected;
        });
        if (groups.some(rows=>rows.length)) out[id]=groups;
    }
    return out;
}

export default function headings({marks,source,tooltip,fire,issue,count,plant}, expected) {
    const rows = new Map([...source.querySelectorAll('#code > text[data-rv-line]')]
        .map(row=>[+row.dataset.rvLine,row]));
    let tried=false;
    for (const mark of marks) {
        if (!mark.dataset.rvDetails) continue;
        const {items,pieces}=JSON.parse(mark.dataset.rvDetails);
        if (!items.some(item=>/pass$/.test(item.heading))) continue;
        count('marks with loop heading');
        fire(mark,'mouseenter');
        fire(mark,'mousemove');
        const headings = [...tooltip.querySelectorAll('strong')];
        let index=-1, reported=false;
        for (const [i,item] of items.entries()) {
            if (item.heading && items[i-1]?.heading!==item.heading) index++;
            if (!/pass$/.test(item.heading)) continue;
            const printed=headings[index];
            if (!printed) { issue('missing heading',mark); continue; }
            count('items with loop heading');
            for (const p of item.pieces) {
                const [[n,a,b]]=pieces[p-1];
                const row=rows.get(n);
                const lead=document.createRange();
                lead.setStart(row,0);
                lead.setEndAfter(row.querySelector('.line-number'));
                const offset=lead.toString().length;
                if (row.textContent.slice(offset+a,offset+b)!=='}') continue;
                const g=row.getExtentOfChar(offset+a);
                const centre=new DOMPoint(g.x+g.width/2,g.y+g.height/2).matrixTransform(row.getScreenCTM());
                const line=source.querySelector('.rv-pieces line[data-rv-piece="'+p+'"]')?.getBoundingClientRect();
                if (!line || line.left>centre.x || line.right<centre.x || Math.abs(line.top-centre.y)>16) {
                    issue('unmarked brace',mark,[n,a]);continue;
                }
                const ways = (expected[mark.dataset.rvId]?.[i] || []).filter(w=>w[0]===n);
                if (!ways.length) { count('brace without matching loop'); continue; }
                count('braces ending a loop');
                const agrees = () => ways.some(w=>w[1]===printed.textContent);
                if (!agrees() && !reported) {
                    issue('heading belongs to another loop',mark,[n,printed.textContent,ways[0]]);
                    reported=true;
                }
                if (!tried && agrees() && new Set(ways.map(w=>w[1])).size===1) {
                    plant('exchange loop heading',printed,e=>{
                        const old=e.textContent;
                        e.textContent=old==='On each pass' ? 'After the last pass' : 'On each pass';
                        return ()=>{e.textContent=old;};
                    },()=>!agrees());
                    tried=true;
                }
            }
        }
        fire(mark,'mouseleave');
    }
}
