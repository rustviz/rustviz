// Exercise the shipping event handlers at the centre of a mark, or along
// its stroke. Also sample each side of a dot. Read absolute rectangles
// after mousemove, i.e. after the viewer's horizontal and vertical flips.
export function evidence() {
    return !!process.env.RV_DENSE;
}

export default function tooltipCheck({source,marks,tooltip,hit,fire,count,issue,plant}, dense) {
    const rows = new Map([...source.querySelectorAll('#code > text[data-rv-line]')]
        .map(row=>[+row.dataset.rvLine,row]));
    const box = el => el.getBoundingClientRect();
    const touches = (a,b) => a.right>b.left && a.left<b.right && a.top<b.bottom && a.bottom>b.top;
    const covers = r => touches(box(tooltip),r);
    let planted = new Set();
    function* candidates(mark,b) {
        const x = b.left + b.width/2, y = b.top + b.height/2;
        yield [x,y];
        for (const node of mark.matches('g') ? mark.querySelectorAll('polyline,path,line,circle,rect') : [mark]) {
            if (!node.getTotalLength) continue;
            const m = node.getScreenCTM(), length = node.getTotalLength();
            for (const f of [.5,.25,.75,.1,.9,.03,.97]) {
                const at = node.getPointAtLength(length*f).matrixTransform(m);
                yield [at.x,at.y];
            }
        }
        for (const f of [.2,.5,.8]) for (const g of [.2,.5,.8]) yield [b.left+f*b.width,b.top+g*b.height];
        const step = Math.max(.5, Math.sqrt((b.width+8)*(b.height+8)/20000));
        for (let i=b.top-4;i<=b.bottom+4;i+=step) for (let j=b.left-4;j<=b.right+4;j+=step)
            yield [j,i];
    }
    for (const mark of marks) {
        if (!mark.matches('.tooltip-trigger')) continue;
        count('triggers');
        const b = box(mark), kind = mark.dataset.rvKind;
        let point;
        for (const [x,y] of candidates(mark,b)) {
            if (hit(x,y)===mark) { point=[x,y];break; }
        }
        if (!point) {
            issue('unreachable',mark,kind);
            // Still test the placement independently of its reach.
            point=[b.left+b.width/2,b.top+b.height/2];
        } else count('reached');
        const points = [point];
        if (kind==='dot') {
            const dot = mark.matches('circle') ? mark : mark.querySelector('circle');
            const r = box(dot || mark);
            if (dense) {
                for (let y=Math.floor(r.top)-1;y<=r.bottom+1;y++) {
                    for (let x=Math.floor(r.left)-1;x<=r.right+1;x++)
                        if (hit(x,y)===mark) points.push([x,y]);
                }
            } else for (const [u,v] of [[.5,.1],[.5,.9],[.1,.5],[.9,.5]]) {
                const x = Math.round(r.left+r.width*u), y = Math.round(r.top+r.height*v);
                if (hit(x,y)===mark) points.push([x,y]);
            }
        }
        fire(mark,'mouseenter',...point);
        const details = JSON.parse(mark.dataset.rvDetails);
        const glyphs = [];
        for (const [n,i,j] of details.pieces.flat()) {
            const row = rows.get(n);
            const start = document.createRange();
            start.setStart(row,0);
            start.setEndAfter(row.querySelector('.line-number'));
            const offset = start.toString().length;
            const a = row.getExtentOfChar(offset+i), z = row.getExtentOfChar(offset+j-1);
            const t = row.getScreenCTM();
            const tl = new DOMPoint(a.x,a.y).matrixTransform(t);
            const br = new DOMPoint(z.x+z.width,z.y+z.height).matrixTransform(t);
            glyphs.push({left:tl.x,top:tl.y,right:br.x,bottom:br.y});
        }
        const ranges = [...source.querySelectorAll('.rv-pieces line')].map(l=>{
            const r=box(l);
            const pad = parseFloat(getComputedStyle(l).strokeWidth)*l.getScreenCTM().a/2;
            return {left:r.left,top:r.y-pad,right:r.right,bottom:r.y+pad};
        });
        if (ranges.length!==glyphs.length || !ranges.length) issue('missing source',mark,kind);
        const labels = [...source.querySelectorAll('.rv-pieces text')].map(box);
        const groups = {text:glyphs,underline:ranges,key:labels};
        const reported = new Set();
        for (const [i,[x,y]] of points.entries()) {
            count('pointer positions');
            fire(mark,'mousemove',x,y);
            const tip = box(tooltip);
            if (tip.width<=0 || tip.height<=0) {issue('no visible tooltip',mark);break;}
            if (!i && (tip.left<0 || tip.right>innerWidth || tip.top<0 || tip.bottom>innerHeight))
                issue('tooltip outside window',mark,[tip.width,tip.height,innerWidth,innerHeight]);
            for (const [name,items] of Object.entries(groups)) {
                if (!items.length) continue;
                const hidden = items.find(r=>touches(tip,r));
                if (hidden) {
                    if (!reported.has(name)) {
                        issue('tooltip over '+name,mark,[kind,i,x,y]);
                        if (!i) count('initially covered '+name);
                        reported.add(name);
                    }
                } else if (!planted.has(name)) {
                    const r = items[0];
                    plant('cover '+name,tooltip,el=>{
                        const old = el.style.transform;
                        el.style.transform='translate('+r.left+'px,'+r.top+'px)';
                        return ()=>{el.style.transform=old;};
                    }, ()=>covers(r));
                    planted.add(name);
                }
            }
        }
        fire(mark,'mouseleave',...point);
    }
}
