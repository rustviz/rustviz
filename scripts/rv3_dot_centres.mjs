// Run the viewer in a headless Chromium tab. Check the *actual* pointer
// target. Do not infer coverage from identical data attributes or xy pairs.
// Usage: node scripts/rv3_dot_centres.mjs helper.js render-dir ... > hits.jsonl
import {withViewer} from './rv3_chromium.mjs';
import {readFileSync, readdirSync} from 'node:fs';
import {inflateSync} from 'node:zlib';
import {join} from 'node:path';

const [helpers,...dirs]=process.argv.slice(2);
function check(svg){
    document.body.innerHTML='<div class="test"></div><div class="test"></div><div id="tip" style="position:fixed;pointer-events:none"></div>';
    const host=document.querySelectorAll('.test')[1];
    const panel=new DOMParser().parseFromString(svg,'image/svg+xml').documentElement;
    if(panel.localName!=='svg')throw Error('bad SVG');
    host.append(document.importNode(panel,true));
    const tip=document.getElementById('tip');
    const dots=[...host.querySelectorAll('[data-rv-kind="dot"]')].map(d=>({
        d,c:d.matches('circle')?d:d.querySelector('circle'),
        text:d.getAttribute('data-tooltip-text'),brief:d.getAttribute('data-tooltip-brief')
    })).filter(v=>v.text);
    // Read the original ranges before invoking the viewer. Some calls
    // now belong between two facts on a dot. In that case expect the
    // entire ordered reading, including every byte of each dot range.
    // This is a display check only. No event receives ledger credit here.
    const calls=new Map();
    function key(el){
        return ['data-hash','data-rv-line','data-rv-var'].map(k=>el.getAttribute(k)).join('\0');
    }
    for(const el of host.querySelectorAll('use[data-rv-before]')){
        const k=key(el);
        if(!calls.has(k))calls.set(k,[]);
        calls.get(k).push(el);
    }
    function words(el,attr){
        const p=document.createElement('div');
        p.innerHTML=el.getAttribute(attr);
        return p.textContent;
    }
    function read(el,style){
        const full=style==='data-tooltip-text';
        const text=words(el,style);
        const raw=new TextEncoder().encode(text);
        const records=[];
        for(const token of el.getAttribute('data-rv-proofs').split(' ')){
            const [id,a,b,c,d]=token.split(/[:-]/).map(Number);
            const start=full?a:c, stop=full?b:d;
            if(!Number.isSafeInteger(id)||!(start>=0&&stop>start&&stop<=raw.length))throw Error(token);
            const value=new TextDecoder('utf-8',{fatal:true}).decode(raw.slice(start,stop));
            records.push({id,value});
        }
        if(records.map(q=>q.value).join(' ')!==text)throw Error('Incomplete original '+key(el));
        return records;
    }
    function expectation(dot){
        const call=(calls.get(key(dot.d))||[]).filter(c=>
            c.parentNode===dot.d.parentNode && c.getAttribute('x')===dot.c.getAttribute('cx') &&
            c.getAttribute('y')===dot.c.getAttribute('cy'));
        if(!call.length)return;
        if(call.length!==1)throw Error('Not a unique glyph '+key(dot.d));
        const [glyph]=call;
        const tokens=glyph.getAttribute('data-rv-before').split(' ');
        const ids=tokens.filter(t=>/^\d+$/.test(t)).map(Number);
        const after=tokens.filter(t=>/^a\d+$/.test(t));
        if(after.length && (after.length!==1 || ids.length!==1 || after[0]!==tokens[1]))throw Error('Invalid final call');
        const original=dot.d.getAttribute('data-rv-proofs');
        if(!after.length && (!original||ids.every(id=>original.startsWith(id+':'))))return;
        const expected=[];
        for(const style of ['data-tooltip-text','data-tooltip-brief']){
            const body=read(dot.d,style), actions=read(glyph,style);
            if(actions.length!==ids.length+after.length)throw Error('Unassigned call '+key(glyph));
            const clauses=s=>s.split(/(?<=\.)\s+|\n+/).filter(Boolean);
            const existing=clauses(words(dot.d,style));
            const emitted=[];
            let q=0;
            for(const part of body){
                while(q<ids.length && ids[q]===part.id){
                    const add=clauses(actions[q++].value);
                    emitted.push(...add.filter(t=>!existing.includes(t)));
                }
                emitted.push(part.value);
            }
            if(q!==ids.length)throw Error('Unmatched insertion '+key(glyph));
            if(after.length){
                if('a'+body[body.length-1].id!==after[0])throw Error('Wrong release '+key(glyph));
                emitted.push(...clauses(actions[q].value).filter(t=>!existing.includes(t)));
            }
            expected.push(emitted.join(' '));
        }
        return {glyph,expected};
    }
    for(const dot of dots)dot.inserted=expectation(dot);
    displayTooltip(tip,'test');
    const misses=[];
    let insertedCount=0;
    for(const {d,c,text,brief,inserted} of dots){
        if(!c)throw Error('dot without centre '+d.outerHTML.slice(0,200));
        const rect=c.getBoundingClientRect();
        const x=(rect.left+rect.right)/2,y=(rect.top+rect.bottom)/2;
        const t=document.elementFromPoint(x,y);
        const mark=t?.closest('.tooltip-trigger');
        tip.textContent='';
        t?.dispatchEvent(new MouseEvent('mousemove',{clientX:x,clientY:y,bubbles:true}));
        const shown=tip.textContent;
        const short=mark?.getAttribute('data-tooltip-brief')||'';
        const plain=document.createElement('div');
        plain.innerHTML=text;
        let ok;
        if(inserted){
            insertedCount++;
            const {glyph,expected}=inserted;
            // Every original range remains on the actual dot-centre
            // hit in order. Check both complete readings, including
            // the inserted action, on the event handler itself.
            const before=mark?.getAttribute('data-tooltip-text');
            mark?.setAttribute('data-tooltip-text',short);
            tip.textContent='';
            t?.dispatchEvent(new MouseEvent('mousemove',{clientX:x,clientY:y,bubbles:true}));
            const briefShown=tip.textContent;
            if(before!=null)mark.setAttribute('data-tooltip-text',before);
            ok=(mark===d||mark===glyph)&&shown===expected[0]&&briefShown===expected[1];
        }else{
            ok=shown.includes(plain.textContent)&&(!brief||short.includes(brief));
        }
        if(!ok){
            misses.push({dot:d.getAttribute('data-rv-id'),x,y,text,brief,
                top:mark?.getAttribute('data-rv-id')||t?.tagName,shown,short});
        }
    }
    return {total:dots.length,misses,insertedCount};
}

await withViewer(helpers, check, async evaluate => {
    const count={};
    for(const dir of dirs){
        for(const f of readdirSync(dir,{recursive:true}).filter(f=>f.endsWith('.rs.z')).sort()){
            if(process.env.FILTER&&!f.includes(process.env.FILTER))continue;
            const {timeline_panel:svg}=JSON.parse(inflateSync(readFileSync(join(dir,f))));
            const {total,misses,insertedCount}=await evaluate('check('+JSON.stringify(svg)+')');
            const suite=f.startsWith('book/')?'book':f.startsWith('combos/')?'combos':
                f.startsWith('generated/seed')?'generated':f.startsWith('generated/')?'focused':'other';
            const group=count[suite]??={figures:0,dots:0,missed:0,insertions:0};
            group.insertions+=insertedCount;
            group.figures++;group.dots+=total;group.missed+=misses.length;
            console.log(JSON.stringify({file:f.slice(0,-2),total,misses,insertedCount}));
        }
    }
    console.error(JSON.stringify(count));
    if(!Object.keys(count).length||Object.values(count).some(c=>c.missed))process.exitCode=1;
});
