// Read the stroke's top and foot and the row baselines from the SVG,
// independently of how model rows were mapped to panel line numbers.
export default function beside({source,marks,count,fire,plant,issue}) {
    const scale = source.getScreenCTM().d;
    const y = m => m.getBoundingClientRect().top;
    const rows = [];
    for (const el of source.querySelectorAll('#code > text[data-rv-line]')) {
        const before = document.createRange();
        before.setStart(el,0);
        before.setEndAfter(el.querySelector('.line-number'));
        const n = before.toString().length;
        const s = el.textContent.slice(n);
        if (!s.trim()) continue;
        const start = n+s.length-s.trimStart().length;
        const end = n+s.trimEnd().length;
        const m = el.getScreenCTM();
        const a = el.getStartPositionOfChar(start).matrixTransform(m);
        const b = el.getEndPositionOfChar(end-1).matrixTransform(m);
        rows.push({n:+el.dataset.rvLine, x:a.x, end:b.x, y:a.y-5*scale});
    }
    const groups = new Map(), planted = new Set();
    for (const mark of marks) {
        if (mark.dataset.rvState!=='full_privilege_gray') continue;
        const kind = mark.dataset.rvKind==='bracket' ? 'strand' : 'line';
        count('inactive '+kind);
        const path = mark.lastElementChild;
        if (!path?.getTotalLength || !mark.matches('.tooltip-trigger')) {
            issue('inactive without target',mark);
            continue;
        }
        const {top,bottom} = path.getBoundingClientRect();
        const beside = rows.filter(r=>r.y>=top-0.5*scale && r.y<=bottom+0.5*scale);
        const inside = beside.filter(r=>r.y>top+0.5*scale && r.y<bottom-0.5*scale);
        const possible = inside.length ? inside : beside;
        if (!possible.length) {issue('stroke without adjacent code',mark,[top,bottom]);continue;}
        if (inside.length) count('passes a written row');
        const point = path.getPointAtLength(path.getTotalLength()/2).matrixTransform(path.getScreenCTM());
        fire(mark,'mouseenter',point.x,point.y);
        const selected = [...source.querySelectorAll('.rv-pieces line')];
        count('selected rows',selected.length);
        // Stroke centre to source baseline is 5px. The underlines are a
        // further 4 to 7px down. Check the rows and the written extents.
        const onRow = (line,r) => y(line)>=r.y+8*scale && y(line)<=r.y+13*scale;
        const related = () => selected.length>0 &&
            selected.every(line=>possible.some(r=>onRow(line,r))) &&
            inside.every(r=>selected.some(line=>onRow(line,r)));
        const full = selected.every(line=>possible.some(r=>{
            const b = line.getBoundingClientRect();
            return onRow(line,r) && Math.abs(b.left-r.x)<.25 && Math.abs(b.right-r.end)<.25;
        }));
        if (!related()) issue('points away from '+kind,mark,[top,bottom,selected.map(y)]);
        else if (!full) issue('only part of adjacent code',mark,[kind,possible.map(r=>r.n)]);
        else if (!planted.has(kind)) {
            const dest = rows.find(r=>!beside.includes(r))?.y ?? top-30*scale;
            plant('underline elsewhere '+kind,selected[0],el=>{
                const prior=el.style.transform;
                el.style.transform='translateY('+((dest-y(el))/scale+9)+'px)';
                return ()=>{el.style.transform=prior;};
            },()=>!related());
            planted.add(kind);
        }
        const key = [mark.dataset.rvBody,mark.dataset.rvVar,kind,
            ...selected.map(l=>[y(l),l.getBoundingClientRect().left,l.getBoundingClientRect().right])].join('/');
        const group = groups.get(key) || [];
        group.push({mark,top,bottom});
        groups.set(key,group);
        fire(mark,'mouseleave',point.x,point.y);
    }
    for (const group of groups.values()) {
        const first = group.reduce((a,b)=>a.bottom<b.bottom?a:b);
        const other = group.find(b=>b.top>first.bottom+.5*scale);
        if (other) issue('same pointer on disjoint stretches',first.mark,other.mark.dataset.rvId);
    }
}
