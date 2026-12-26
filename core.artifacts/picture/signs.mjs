// Signs and column names use different fonts, baselines and pointer shapes.
// Check all pairs in browser coordinates, including across body boundaries.
export default function signs({marks,count,issue,plant}) {
    const box = e=>e.getBoundingClientRect();
    const headers = marks.filter(m=>m.dataset.rvKind==='header').map(m=>[m,box(m)]);
    const signs = marks.filter(m=>['call','fn'].includes(m.dataset.rvKind));
    const overlaps = (a,b) => a.left<b.right && b.left<a.right && a.top<b.bottom && b.top<a.bottom;
    function together(m,n) {
        const a=box(m),b=box(n);
        let count=0;
        for (let x=Math.ceil(Math.max(a.left,b.left));x<Math.min(a.right,b.right);x++) {
            for (let y=Math.ceil(Math.max(a.top,b.top));y<Math.min(a.bottom,b.bottom);y++) {
                const targets = document.elementsFromPoint(x,y).map(e=>e.closest('[data-rv-kind]'));
                if (targets.includes(m) && targets.includes(n)) count++;
            }
        }
        return count;
    }
    count('sign neighbours',headers.length);
    count('signs',signs.length);
    const tried = new Set();
    for (const sign of signs) {
        const a=box(sign), kind=sign.dataset.rvKind;
        count(kind);
        for (const [label,b] of headers) {
            count('sign and header');
            if (overlaps(a,b)) {
                issue('sign on header',sign,[label.dataset.rvId,kind,a.x,a.y,b.x,b.y]);
                const n=together(sign,label);
                if (n) issue('shared pointer',sign,[label.dataset.rvId,kind,n]);
            } else if (!tried.has(kind) && label.matches('.tooltip-trigger') && b.width>1) {
                plant('sign across a name '+kind,sign,m=>{
                    const old=m.style.transform;
                    const dx=(b.left+b.right-a.left-a.right)/2/m.getScreenCTM().a;
                    const dy=(b.top+b.bottom-a.top-a.bottom)/2/m.getScreenCTM().d;
                    m.style.transform='translate('+dx+'px,'+dy+'px)';
                    return ()=>{m.style.transform=old;};
                },()=>overlaps(box(sign),b) && together(sign,label)>0);
                tried.add(kind);
            }
        }
    }
}
