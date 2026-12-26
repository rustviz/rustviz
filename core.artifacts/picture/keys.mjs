// Read the painted key of each numbered item, including every segment of
// a multiline expression. A correct first character does not suffice.
export default function keys({source,marks,fire,issue,count,plant}) {
    const code = source.querySelector('#code');
    const box = el => el.getBoundingClientRect();
    const rows = new Map([...source.querySelectorAll('#code > text[data-rv-line]')]
        .map(row => [+row.dataset.rvLine,row]));
    const scale = source.getScreenCTM().a;
    const horizontal = (a,b) => Math.min(a.right,b.right)-Math.max(a.left,b.left);
    const intersects = (a,b) => horizontal(a,b) > 0 && Math.min(a.bottom,b.bottom)>Math.max(a.top,b.top);
    const misplaced = (label,range) => {
        const a = box(range), b = box(label);
        return b.left+.1 < a.left || b.right-.1 > a.right
            || b.bottom < a.y-16*scale || b.top > a.y+12*scale;
    };
    const buried = (one,other) => {
        const a=box(one), b=box(other);
        return horizontal(a,b) > scale/2 && Math.abs(a.y-b.y) < scale;
    };
    const translate = (dx,dy) => e => {
        const old = e.getAttribute('transform');
        e.setAttribute('transform','translate('+dx+','+dy+')');
        return () => old===null ? e.removeAttribute('transform') : e.setAttribute('transform',old);
    };
    let shifted=false, stacked=false;
    for (const mark of marks) {
        if (!mark.dataset.rvDetails) continue;
        const {pieces} = JSON.parse(mark.dataset.rvDetails);
        if (pieces.length < 2) continue;
        count('numbered marks');
        fire(mark,'mouseenter');
        const lines = [...code.querySelectorAll('.rv-pieces line')];
        const keys = [...code.querySelectorAll('.rv-pieces text')];
        count('underlines',lines.length);
        count('keys',keys.length);
        const seen = new Set();
        const flag = (name, data) => {
            if (!seen.has(name)) issue(name,mark,data);
            seen.add(name);
        };
        if (keys.length !== pieces.length || lines.length !== pieces.flat().length)
            flag('key count',[keys.length,lines.length,pieces]);
        for (const [i,ranges] of pieces.entries()) {
            const number = i+1;
            const label = keys.find(k=>k.textContent===String(number));
            const segments = lines.filter(l=>+l.dataset.rvPiece===number);
            if (!label || segments.length !== ranges.length) {
                flag('missing key or segment',number);
                continue;
            }
            const first = segments[0], rect = box(label), anchor = box(first);
            if (rect.left >= anchor.right) flag('key beyond end',number);
            if (misplaced(label,first)) flag('key off range',[number,rect.left,rect.right,anchor.left,anchor.right]);
            else if (!shifted) {
                plant('key past own end',label,translate((anchor.right-rect.left)/scale+1,0),
                    ()=>misplaced(label,first));
                shifted=true;
            }
            if (keys.some(k=>k!==label && intersects(box(k),rect))) flag('overprinted keys',number);
            const n = ranges[0][0];
            for (const row of [rows.get(n-1),rows.get(n),rows.get(n+1)]) {
                if (row && intersects(rect,box(row))) flag('key on code',[number,n,rect.y,box(row).y]);
            }
            for (const [j,segment] of segments.entries()) {
                const [line,from,to] = ranges[j];
                const row = rows.get(line);
                const before = document.createRange();
                before.setStart(row,0);
                before.setEndAfter(row.querySelector('.line-number'));
                const skip = before.toString().length;
                const start = row.getStartPositionOfChar(skip+from).matrixTransform(row.getScreenCTM());
                const end = row.getEndPositionOfChar(skip+to-1).matrixTransform(row.getScreenCTM());
                const a = box(segment);
                if (Math.abs(a.left-start.x)>.15 || Math.abs(a.right-end.x)>.15 || a.width<=0)
                    flag('underline off text',[line,from,to,a.left,a.right,start.x,end.x]);
                for (const other of lines) {
                    if (+other.dataset.rvPiece>=number || horizontal(a,box(other))<=scale/2) continue;
                    count('overlapping spans');
                    if (buried(segment,other)) flag('overprinted ranges',[number,+other.dataset.rvPiece]);
                    else if (!stacked) {
                        plant('shared underline',segment,translate(0,(box(other).y-a.y)/scale),
                            ()=>buried(segment,other));
                        stacked=true;
                    }
                }
            }
        }
        fire(mark,'mouseleave');
    }
}
