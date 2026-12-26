// Inspect the final tooltip and the painted underlines in a browser.
// Use with still pages from pages.py. No Rust programs are executed.
// node hover_pieces.mjs HELPERS PAGES REPORT [inline|wrapper|objects] [FILTER]
import {readFileSync, readdirSync, writeFileSync} from 'node:fs';
import {gunzipSync} from 'node:zlib';
import {join} from 'node:path';
import {pathToFileURL} from 'node:url';

const {withBrowser} = await import(process.env.RV_CHROMIUM || '../../scripts/chromium.mjs');
const [script, pages, output, mode='wrapper', filter='.'] = process.argv.slice(2);
if (!output || !['wrapper','inline','objects'].includes(mode)) throw Error('missing viewer or input');
const [shard, parts] = (process.env.SHARD || '0/1').split('/').map(Number);
const files = readdirSync(pages).filter(f => f.endsWith('.json.gz') && new RegExp(filter).test(f))
    .sort().filter((_, i) => i % parts === shard);

function writePage(code, timeline, mode) {
    document.body.style.cssText='margin:0;display:flex;align-items:flex-start';
    document.body.replaceChildren();
    if (mode === 'objects') {
        for (const [i, kind] of ['code_panel','tl_panel'].entries()) {
            const obj = document.createElement('object');
            obj.type='image/svg+xml';
            obj.className='case ' + kind;
            obj.data=i+'.svg';
            document.body.append(obj);
        }
        return;
    }
    for (const [kind, source] of [['code_panel',code],['tl_panel',timeline]]) {
        const svg=document.importNode(new DOMParser().parseFromString(source,'image/svg+xml').documentElement,true);
        if (svg.localName !== 'svg') throw Error('malformed SVG');
        const panel=mode === 'inline' ? svg : document.createElement('div');
        if (panel !== svg) panel.append(svg);
        panel.classList.add('case', kind);
        document.body.append(panel);
    }
}

function inspect(joined) {
    const counts = {}, problems = [];
    const add = (k,n=1) => {counts[k]=(counts[k]||0)+n;};
    const issue = (msg,mark,detail='') => {
        problems.push([msg,mark.getAttribute('data-rv-id'),detail]);
    };
    const [code,time]=[...document.querySelectorAll('.case')].map(panelRoot);
    const doc=time.ownerDocument;
    helpers('case');
    const tip=document.querySelector('#svg_tooltip');
    const lines=new Map();
    for (const t of code.querySelectorAll('#code > text[data-rv-line]')) {
        const before=t.ownerDocument.createRange();
        before.setStart(t,0);
        before.setEndAfter(t.querySelector('.line-number'));
        const offset=before.toString().length;
        lines.set(Number(t.getAttribute('data-rv-line')),{t, offset});
    }
    // Sample the centre, the path itself, and edges on either side. Keep
    // the original width check where there is another mark on top.
    function* points(mark) {
        const r=mark.getBoundingClientRect();
        yield [(r.left+r.right)/2,(r.top+r.bottom)/2];
        for (const e of mark.matches('g') ? mark.querySelectorAll('circle,path,polyline,polygon,line,rect') : [mark]) {
            if (!e.getTotalLength || e.matches('use,text')) continue;
            const length=e.getTotalLength(), m=e.getScreenCTM();
            for (const fraction of [.5,.25,.75,.1,.9,.01,.99,.375,.625]) {
                const p=e.getPointAtLength(length*fraction).matrixTransform(m);
                yield [p.x,p.y];
            }
        }
        for (const a of [.2,.5,.8,.05,.95]) for (const b of [.2,.5,.8,.05,.95])
            yield [r.left+r.width*a,r.top+r.height*b];
    }
    const hit=(x,y)=>doc.elementFromPoint(x,y)?.closest('.tooltip-trigger');
    function width(mark,x,y,dx,dy) {
        let far=0;
        for (const sign of [-1,1]) for(let d=.5;d<=3&&hit(x+sign*d*dx,y+sign*d*dy)===mark;d+=.5) far+=.5;
        return far;
    }
    function canReach(mark) {
        const others=new Set();
        let any=false;
        for (const [x,y] of points(mark)) {
            const target=hit(x,y);
            if (target!==mark) {
                if (target) others.add(target.getAttribute('data-rv-id'));
                continue;
            }
            any=true;
            if (!others.size || Math.min(width(mark,x,y,1,0),width(mark,x,y,0,1))>=3)
                return {clientX:x,clientY:y};
        }
        // Short bends and small exposed rims may fall entirely between
        // the samples. Record the first pass, then search for an actual
        // pointer position with the same width criterion.
        add(any?'sample thin':'sample covered');
        const r=mark.getBoundingClientRect();
        const step=Math.max(.5,Math.sqrt((r.width+8)*(r.height+8)/24000));
        for (let y=r.top-4;y<=r.bottom+4;y+=step) for (let x=r.left-4;x<=r.right+4;x+=step) {
            const target=hit(x,y);
            if (target!==mark) {
                if (target) others.add(target.getAttribute('data-rv-id'));
                continue;
            }
            any=true;
            if (Math.min(width(mark,x,y,1,0),width(mark,x,y,0,1))>=3) {
                add('grid witnesses');
                return {clientX:x,clientY:y};
            }
        }
        issue(any?'thin':'covered',mark,[...others]);
        return {};
    }
    const printed = (e) => [...e.childNodes].filter(c=>c.nodeType===3).map(c=>c.nodeValue).join('');
    const same = (a,b)=>JSON.stringify(a)===JSON.stringify(b);
    const close = (a,b)=>Math.abs(a-b)<.1;
    const read = document.createElement('textarea');
    const raw = (mark) => {
        read.innerHTML=mark.getAttribute('data-tooltip-text');
        return read.value;
    };
    // A single reachable point can hide a covered end. Check each of
    // the old targets independently on the *new* SVG. Use the earlier
    // vertices and the new mark's coordinate system.
    function reachPart(mark, id, points, expected) {
        add('former targets');
        const transform=mark.getScreenCTM();
        let found, thin=false;
        const blocks=new Set();
        const xy=points.map(p=>new DOMPoint(...p.split(',').map(Number)).matrixTransform(transform));
        for (const [i,p] of xy.entries()) {
            if (!i || found) continue;
            const from=xy[i-1];
            const n=Math.ceil(Math.hypot(p.x-from.x,p.y-from.y));
            for (let j=0;j<n;j++) {
                const f=(j+.5)/n, x=from.x+(p.x-from.x)*f, y=from.y+(p.y-from.y)*f;
                const actual=hit(x,y);
                if (actual!==mark) {
                    if (actual) blocks.add(actual.getAttribute('data-rv-id'));
                    continue;
                }
                if (Math.min(width(mark,x,y,1,0),width(mark,x,y,0,1))>=3) {
                    found={clientX:x,clientY:y};
                    break;
                }
                thin=true;
            }
        }
        if (!found) { issue(thin?'thin piece':'covered piece',mark,[id,...blocks]); return; }
        const at={...found,bubbles:true};
        mark.dispatchEvent(new MouseEvent('mouseenter',found));
        mark.dispatchEvent(new MouseEvent('mousemove',at));
        const {items}=JSON.parse(mark.getAttribute('data-rv-details'));
        // The default contract is one sentence. For separate field
        // losses the path proof supplies every expected bullet in order.
        const matches=expected ?
            expected.length>1 && same(items.map(e=>e.text),expected) &&
                same([...tip.querySelectorAll('li')].map(printed),expected) :
            items.length===1 && printed(tip)===items[0].text;
        if (!matches || tip.style.display==='none' || !code.querySelector('.emph'))
            issue('former target hover',mark,id);
        else add('reachable former targets');
        mark.dispatchEvent(new MouseEvent('mouseleave',found));
        if (code.querySelector('.emph,.rv-pieces') || tip.style.display!=='none' || tip.textContent)
            issue('stale after piece',mark,id);
    }
    const signs = new Set(['call','fn']);
    function verify(mark) {
        const kind=mark.getAttribute('data-rv-kind');
        add('triggers');
        add(kind);
        if (!mark.hasAttribute('data-rv-details')) {issue('no details',mark);return;}
        const {items,pieces}=JSON.parse(mark.getAttribute('data-rv-details'));
        add('pieces',pieces.length);
        add('items',items.length);
        const multiple=items.length>1, numbered=pieces.length>1;
        if (multiple) add('bullets');
        if (numbered) add('numbered');
        if (!items.length || !pieces.length) issue('empty',mark);
        const at=canReach(mark);
        mark.dispatchEvent(new MouseEvent('mouseenter',at));
        mark.dispatchEvent(new MouseEvent('mousemove',{...at,bubbles:true}));
        const displayed=multiple?[...tip.querySelectorAll('li')]:[tip];
        const heads=[...tip.querySelectorAll('strong')].map(e=>e.textContent);
        const headings=items.filter((x,i)=>x.heading && x.heading!==items[i-1]?.heading).map(x=>x.heading);
        if (headings.length) add('headings',headings.length);
        if (tip.style.display==='none' || !same(heads,headings)) issue('headings',mark,[heads,headings]);
        if (multiple !== !!tip.querySelector('ul') || displayed.length!==items.length) issue('list',mark);
        if (tip.querySelectorAll('*:not(ul,li,sup,strong)').length) issue('unexpected markup',mark);
        const ids = new Set();
        for (const [i,item] of items.entries()) {
            const row=displayed[i];
            if (!row || printed(row)!==item.text) issue('content',mark,[item.text,row&&printed(row)]);
            if (!item.text || !item.pieces.length) issue('empty bullet',mark,item);
            const badge=row?.querySelector('sup')?.textContent;
            if (badge!==(numbered ? item.pieces.join(', ') : undefined)) issue('badge',mark,[badge,item.pieces]);
            for (const n of item.pieces) ids.add(n);
        }
        if (!same([...ids].sort((a,b)=>a-b),pieces.map((_,i)=>i+1))) issue('piece index',mark);
        const fallback=raw(mark);
        if (!fallback) issue('empty fallback',mark);
        else if (signs.has(kind)) {
            if (fallback!==items.map(e=>e.text).join('\n')) issue('sign',mark,fallback);
        } else if (!headings.length && fallback!==items.map(e=>e.text).join(' ')) {
            issue('fallback',mark,[fallback,items.map(e=>e.text).join(' ')]);
        }
        const painted=[...code.querySelectorAll('.emph')];
        const labels=[...code.querySelectorAll('.rv-pieces text')];
        const labelsById=new Map(labels.map(t=>[+t.textContent,t]));
        // A code panel in an object reports coordinates in its own
        // document. Compare in the same viewport as the tooltip.
        const parent=code.ownerDocument===document ? {top:0,left:0} :
            code.ownerDocument.defaultView.frameElement.getBoundingClientRect();
        const tipBox=tip.getBoundingClientRect();
        for (const el of [...painted,...labels]) {
            const r=el.getBoundingClientRect();
            if (parent.left+r.left<tipBox.right && parent.left+r.right>tipBox.left &&
                parent.top+r.top<tipBox.bottom && parent.top+r.bottom>tipBox.top)
                issue('obscured source annotation',mark,el.tagName);
        }
        if (labels.length!==(numbered ? pieces.length : 0) || labels.length!==labelsById.size) issue('numbers',mark);
        let i=0;
        for (const [index,segments] of pieces.entries()) {
            if (!segments.length) issue('empty piece',mark);
            for (const [j,[n,start,end]] of segments.entries()) {
                const line=painted[i++];
                const data=lines.get(n);
                if (!data || !line || start<0 || end<=start || data.offset+end>data.t.getNumberOfChars()) {
                    issue('missing underline',mark,[n,start,end,!!line,data?.offset,data?.t.getNumberOfChars()]);
                    continue;
                }
                const {t,offset}=data;
                const chars=t.textContent.slice(offset+start,offset+end);
                if (!chars.trim() || /[\uD800-\uDFFF]/u.test(chars)) issue('invalid text range',mark,[n,chars]);
                const first=t.getStartPositionOfChar(start+offset);
                const last=t.getEndPositionOfChar(end+offset-1);
                const values=['x1','y1','x2','y2'].map(k=>+line.getAttribute(k));
                // Overlapping ranges have separate strokes below the
                // same glyphs. Check their band and both horizontal ends.
                const expected=[first.x,values[1],last.x,values[1]];
                if (+line.getAttribute('data-rv-piece')!==index+1 || values.some((x,k)=>!close(x,expected[k])) ||
                        values[1]<first.y+4 || values[1]>first.y+7 ||
                        values[0]===values[2]) issue('incorrect underline',mark,[n,chars,values,expected]);
                if (numbered && !j) {
                    const badge=labelsById.get(index+1);
                    const bounds=badge?.getBBox();
                    const y=Number(badge?.getAttribute('y'));
                    if (!bounds || y<first.y+11 || y>first.y+14.1 ||
                        bounds.x < first.x-.1 || bounds.x+bounds.width > last.x+.1)
                        issue('number position',mark,[index+1,n]);
                }
            }
        }
        if (painted.length!==i) issue('extra underlines',mark,[painted.length,i]);
        mark.dispatchEvent(new MouseEvent('mouseleave',at));
        if (code.querySelector('.emph,.rv-pieces') || tip.style.display!=='none' || tip.textContent) issue('stale',mark);
    }
    for (const mark of time.querySelectorAll('.tooltip-trigger')) {
        verify(mark);
        const id=mark.getAttribute('data-rv-id');
        if (joined && Object.hasOwn(joined,id)) {
            add('joined targets');
            for (const [prior,path,expected] of joined[id]) reachPart(mark,prior,path,expected);
            delete joined[id];
        }
    }
    if (joined && Object.keys(joined).length) throw Error('missing joined mark '+Object.keys(joined)[0]);
    for (const mark of time.querySelectorAll('[data-rv-details]:not(.tooltip-trigger)')) issue('missing trigger',mark);
    return {counts,problems};
}

// Optional file of old line coordinates produced by joined_hovers.py.
const former=process.env.RV_JOINED ? JSON.parse(readFileSync(process.env.RV_JOINED)).targets : null;
if (process.env.RV_JOINED && !former) throw Error('missing former targets');
const flags=mode==='objects'?['--allow-file-access-from-files']:[];
const report={mode,counts:{pages:0},issues:{},failures:[]};
if (!files.length) throw Error('no input pages');
const source=readFileSync(script,'utf8')+'\n'+writePage.toString()+'\n'+inspect.toString();
await withBrowser(async ({open,profile})=>{
    const page=await open(16000,30000);
    if (mode!=='objects') await page.evaluate(source);
    for (const f of files) {
        const p=JSON.parse(gunzipSync(readFileSync(join(pages,f))));
        if (mode==='objects') {
            const host=join(profile,'host.html');
            writeFileSync(host,'<!doctype html><title>Two objects</title>');
            for (const [index,svg] of [p.code_panel,p.timeline_panel].entries()) writeFileSync(join(profile,index+'.svg'),svg);
            if (!await page.goto(pathToFileURL(host).href+'?'+report.counts.pages,'document.title==="Two objects"'))
                throw Error('host did not load');
            await page.evaluate(source);
            await page.evaluate('writePage(null,null,"objects")');
            if (!await page.evaluate('Promise.all([...document.querySelectorAll("object")].map(o=>o.contentDocument?.documentElement.localName==="svg" || new Promise(r=>{o.onload=()=>r(true);o.onerror=()=>r(false);}))).then(a=>a.every(Boolean))'))
                throw Error('an SVG object did not load');
        } else {
            await page.evaluate('writePage('+[p.code_panel,p.timeline_panel,mode].map(x=>JSON.stringify(x)).join(',')+')');
        }
        const joined=former?.[f.slice(0,-8)] || null;
        const {counts,problems}=await page.evaluate('inspect('+JSON.stringify(joined)+')');
        if (page.errors.length) throw Error(JSON.stringify(page.errors.slice(-3)));
        report.counts.pages++;
        for (const [k,n] of Object.entries(counts)) report.counts[k]=(report.counts[k]||0)+n;
        for (const [issue,mark,detail] of problems) {
            report.issues[issue]=(report.issues[issue]||0)+1;
            report.failures.push([f.slice(0,-8),issue,mark,detail]);
        }
    }
},flags);
writeFileSync(output,JSON.stringify(report)+'\n');
console.log(mode,JSON.stringify(report.counts),JSON.stringify(report.issues));
if (!report.counts.triggers || report.failures.length) process.exitCode=1;
