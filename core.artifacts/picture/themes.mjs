// A figure can share a host page with other figures. In particular a
// colour reserved for a spelling here must not recolour that hash in
// an unrelated figure. Try all the palettes with the real cascade.
export default function themes({source,timeline,marks,count,issue}) {
    const headers = new Map(marks.filter(m=>m.dataset.rvKind==='header').map(h=>[h.dataset.hash,h]));
    const tokens = [...source.querySelectorAll('#code tspan[data-hash]')]
        .filter(t=>headers.has(t.dataset.hash) && t.textContent.trim());
    const shade = el=>getComputedStyle(el).fill;
    const ordinary=source.ownerDocument.createElementNS(source.namespaceURI,'svg');
    ordinary.style.cssText='position:absolute;top:0;left:0;visibility:hidden';
    const styles=document.createElement('style');
    const names=[];
    for (const tag of (source.dataset.rvColours||'').split(' ').filter(Boolean)) {
        const [h,c]=tag.split(':');
        const other=ordinary.appendChild(document.createElementNS(source.namespaceURI,'text'));
        other.setAttribute('data-hash',h);
        const example=ordinary.appendChild(document.createElementNS(source.namespaceURI,'text'));
        const base=(Number(h)-1)%12+1;
        example.style.fill='var(--rv-c'+base+')';
        styles.textContent+='[data-hash="'+h+'"] {fill:var(--rv-c'+base+');}';
        names.push({h,c,other,example});
    }
    document.body.append(ordinary,styles);
    for (const theme of ['light','coal','rust','navy','ayu']) {
        document.documentElement.dataset.rvTheme=theme;
        const keys=new Map();
        for (const [h,c] of headers) {
            const ink=shade(c);
            const key='column:'+c.textContent.split('|')[0].trim()+':'+ink;
            if (keys.has(key)) issue('themed columns coincide',c,[keys.get(key),theme]);
            keys.set(key,h);
        }
        for (const t of tokens) {
            const h=t.dataset.hash, c=headers.get(h);
            const ink=shade(t);
            const key='word:'+t.textContent+':'+ink;
            if (keys.has(key) && keys.get(key)!==h) issue('themed words coincide',c,[keys.get(key),theme]);
            if (ink!==shade(c)) issue('themed word lost column',c,theme);
            keys.set(key,h);
        }
        count('themed names',tokens.length);
        for (const {h,other,example} of names) {
            count('other inline figure');
            if (shade(other)!==shade(example)) issue('colour escaped figure',headers.get(h),theme);
        }
    }
    delete document.documentElement.dataset.rvTheme;
    ordinary.remove();
    styles.remove();
}
