// Look up the column by its stable identity, then discard the identity
// when asking which column a reader can recognise by spelling and ink.
export default function colours({source,marks,count,issue,plant}) {
    const headers = new Map(marks.filter(m=>m.dataset.rvKind==='header')
        .map(m=>[m.dataset.hash,m]));
    const tokens = [...source.querySelectorAll('#code tspan[data-hash]')]
        .filter(t=>headers.has(t.dataset.hash) && t.textContent.trim());
    const title = m => m.textContent.split('|')[0].trim();
    const baseline = m => m.getStartPositionOfChar(0).matrixTransform(m.getScreenCTM()).y;
    const shade = m => getComputedStyle(m).fill;
    const pairs = new Set();
    const repeated = (key, m, group) => {
        let others = group.get(key);
        if (!others) group.set(key,others=new Map());
        others.set(m.dataset.hash,m);
    };
    const names = new Map(), words = new Map();
    count('headers',headers.size);
    count('names in code',tokens.length);
    for (const m of headers.values()) repeated(title(m),m,names);
    for (const t of tokens) repeated(t.textContent,t,words);
    for (const [kind,groups] of [['header',names],['source',words]]) {
        let tried=false;
        for (const [key,group] of groups) {
            if (group.size<2) continue;
            count('repeated '+kind);
            const columns=[...group.values()];
            for (const [i,m] of columns.entries()) for (const n of columns.slice(0,i)) {
                const a=headers.get(m.dataset.hash), b=headers.get(n.dataset.hash);
                count('pairs '+kind);
                const level = baseline(a)===baseline(b);
                if (level) count('pairs on one row '+kind);
                const same = () => shade(m)===shade(n);
                if (same()) {
                    const pair = [kind,a.dataset.hash,b.dataset.hash].join('/');
                    if (pairs.has(pair)) continue;
                    pairs.add(pair);
                    const which = level ? 'same row' : 'other row';
                    issue(kind+' same ink '+which,a,[b.dataset.rvId,key,shade(m)]);
                } else if (!tried) {
                    plant('same ink '+kind,n,e=>{
                        const old=e.style.fill;
                        e.style.fill=shade(m);
                        return ()=>{e.style.fill=old;};
                    },same);
                    tried=true;
                }
            }
        }
    }
    let wrongLink=false;
    for (const token of tokens) {
        const header=headers.get(token.dataset.hash);
        const differs=()=>shade(token)!==shade(header);
        if (differs()) issue('name differs from column',header,token.textContent);
        else if (!wrongLink) {
            plant('word lost column',token,t=>{
                const old=t.style.fill;
                t.style.fill='transparent';
                return ()=>{t.style.fill=old;};
            },differs);
            wrongLink=true;
        }
    }
}
