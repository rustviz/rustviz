// Compare the finished pages to a fixed reference drawing, including
// multiplicity, order within one hover, headings, names and source. Layout
// changes can rearrange marks in the SVG or give them different suffixes.
import {readFileSync} from 'node:fs';
import {gunzipSync} from 'node:zlib';
import {join} from 'node:path';

export function evidence(data, {suite,key}) {
    if (!process.env.RV_BASE) throw Error('words needs RV_BASE, the original drawing');
    const file = join(process.env.RV_BASE,suite,'pages',key+'.json.gz');
    const old = JSON.parse(gunzipSync(readFileSync(file)));
    return [old.code_panel,old.timeline_panel];
}

export default function words({source,timeline,marks,count,issue,plant}, before) {
    const roots = before.map(svg=>new DOMParser().parseFromString(svg,'image/svg+xml').documentElement);
    if (roots.some(r=>r.localName!=='svg')) throw Error('bad comparison SVG');
    const strings = root => [...root.querySelectorAll('text')].map(t=>t.textContent)
        .filter(t=>t.trim());
    const different = (x,y) => JSON.stringify(x)!==JSON.stringify(y);
    if (different(strings(source),strings(roots[0]))) issue('changed source');
    if (different(strings(timeline).sort(),strings(roots[1]).sort())) issue('changed labels');
    const caption = m => {
        const items=JSON.parse(m.dataset.rvDetails || 'null')?.items;
        // Lane zero and the lanes beside it have the same vocabulary.
        const kind=m.dataset.rvKind==='branch_line' ? 'line' : m.dataset.rvKind;
        return JSON.stringify([m.dataset.rvBody,m.dataset.rvVar,kind,m.dataset.tooltipText,
            items?.map(({heading,text})=>[heading,text])]);
    };
    const old = [...roots[1].querySelectorAll('[data-rv-kind]')].map(caption).sort();
    const same = () => !different(old,marks.map(caption).sort());
    count('timeline marks',old.length);
    if (!same()) {
        const now=marks.map(caption).sort();
        const first=old.findIndex((s,i)=>s!==now[i]);
        issue('changed captions',null,[old.length,now.length,old[first],now[first]]);
    } else {
        const trigger = marks.find(m=>m.dataset.rvDetails);
        if (trigger) plant('changed caption',trigger,m=>{
            const raw=m.dataset.rvDetails;
            const details=JSON.parse(raw);
            details.items[0].text+='#';
            m.dataset.rvDetails=JSON.stringify(details);
            return ()=>{m.dataset.rvDetails=raw;};
        },()=>!same());
    }
}
