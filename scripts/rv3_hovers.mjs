// Read the final viewer, independent of the producer's record log.
// node scripts/rv3_hovers.mjs helpers.js input-root output-root
// A sample only credits the mark that actually received the event.
// The viewer reads data-tooltip-text. Brief is tested by supplying its
// joined attribute to the very same handler on the same pointer target.
import {withViewer} from './rv3_chromium.mjs';
import {readFileSync, writeFileSync, mkdirSync, readdirSync} from 'node:fs';
import {inflateSync,deflateSync} from 'node:zlib';
import {join,dirname} from 'node:path';
import {createHash} from 'node:crypto';

const [helpers,src,dest]=process.argv.slice(2);
if (!dest) throw Error('expected viewer, input root and output root');
async function inspect(svg, code) {
    document.body.innerHTML='<div id="page-wrapper"></div><div id="tip" style="position:fixed;pointer-events:none"></div>';
    const panel=new DOMParser().parseFromString(svg,'image/svg+xml').documentElement;
    if(panel.localName!=='svg')throw Error('bad SVG');
    const page = document.getElementById('page-wrapper');
    let host;
    if (code != null) {
        // mdBook reads the SVG document inside each <object>. Sample
        // that document's coordinates and dispatch to its actual element.
        for (const [i, text] of [code, svg].entries()) {
            const el = document.createElement('object');
            el.className = i ? 'test tl_panel' : 'test code_panel';
            el.type = 'image/svg+xml';
            el.width = 1600;
            el.height = 2000;
            const loaded = new Promise((ok, err) => { el.onload = ok; el.onerror = err; });
            el.data = URL.createObjectURL(new Blob([text], {type:el.type}));
            page.append(el);
            await loaded;
            URL.revokeObjectURL(el.data);
            host = el.contentDocument;
            if (host?.documentElement.localName !== 'svg') throw Error('missing SVG document');
        }
    } else {
        page.innerHTML='<div class="test"></div><div class="test"></div>';
        host=page.querySelectorAll('.test')[1];
        host.append(document.importNode(panel,true));
    }
    const surface = code == null ? document : host;
    const tip=document.getElementById('tip');
    const all=[...host.querySelectorAll('[data-rv-id], [data-tooltip-text], [data-tooltip-brief]')];
    const ids=new Map(all.map((el,i)=>[el,i]));
    displayTooltip(tip,'test');
    const entries=new Map();
    const plain=document.createElement('div');
    function read(text) {
        plain.innerHTML=text||'';
        return plain.textContent;
    }
    // Always record both joined strings, even for covered shapes.
    // The truth audit also checks what could be read on another device.
    for(const [i,n] of all.entries()) {
        const a=n.getAttribute('data-tooltip-text'), b=n.getAttribute('data-tooltip-brief');
        if (a || b) entries.set(i, {id:n.getAttribute('data-rv-id'),words:[read(a),read(b)]});
    }
    function *samples(n) {
        const r=n.getBoundingClientRect();
        const cx=(r.left+r.right)/2, cy=(r.top+r.bottom)/2;
        yield [cx,cy];
        const elements=n.matches('circle,use,path,polyline,polygon,line,rect,text')?[n]:
            n.querySelectorAll('circle,use,path,polyline,polygon,line,rect,text');
        for (const e of elements) {
            const mat=e.getScreenCTM();
            if(!mat) continue;
            if (e.matches('circle,use')) {
                const p=e.matches('circle')?new DOMPoint(e.cx.baseVal.value,e.cy.baseVal.value):
                    new DOMPoint(e.x.baseVal.value,e.y.baseVal.value);
                const pt=p.matrixTransform(mat);
                yield [pt.x,pt.y];
            }
            if (e.matches('line,polyline,path,polygon,circle')) {
                const length=e.getTotalLength();
                for(const f of [.5,.25,.75,.1,.9,.01,.99,.375,.625]) {
                    const p=e.getPointAtLength(f*length).matrixTransform(mat);
                    yield [p.x,p.y];
                }
            }
        }
        for(const a of [.2,.5,.8,.05,.95]) for(const b of [.2,.5,.8,.05,.95])
            yield [r.left+r.width*a,r.top+r.height*b];
    }
    function hit(x,y) {
        if(x<0 || y<0 || x>=surface.defaultView.innerWidth || y>=surface.defaultView.innerHeight)return;
        const target=surface.elementFromPoint(x,y);
        const mark=target?.closest('.tooltip-trigger.listener');
        const i=ids.get(mark), entry=entries.get(i);
        if (!entry || entry.hit) return i;
        const attrs=['data-tooltip-text','data-tooltip-brief'].map(k=>mark.getAttribute(k));
        const shown=[];
        for(const text of attrs) {
            if (text==null) {shown.push(''); continue;}
            mark.setAttribute('data-tooltip-text', text);
            tip.textContent='';
            target.dispatchEvent(new MouseEvent('mousemove',{clientX:x,clientY:y,bubbles:true}));
            shown.push(tip.textContent);
        }
        if (attrs[0]==null) mark.removeAttribute('data-tooltip-text');
        else mark.setAttribute('data-tooltip-text',attrs[0]);
        if (shown[0]!==entry.words[0] || shown[1]!==entry.words[1]) {
            entry.other=shown;
        } else {
            entry.hit=[x,y];
        }
        return i;
    }
    for(const [i,v] of entries) {
        if(v.hit)continue;
        const seen=new Set();
        const el=all[i];
        for(const [x,y] of samples(el)) {
            const key=x.toFixed(2)+','+y.toFixed(2);
            if(seen.has(key))continue;
            seen.add(key);
            const other=hit(x,y);
            if (other===i && v.hit)break;
            if(other!=null && other!==i)v.over=other;
        }
    }
    return [...entries];
}
const files=readdirSync(src,{recursive:true}).filter(f=>f.endsWith('.rs.z')).sort();
const [shard,parts]=(process.env.SHARD||'0/1').split('/').map(Number);
const hash=s=>createHash('sha256').update(s).digest('hex');
const helperHash=hash(readFileSync(helpers));
const embedded = helpers.includes('mdbook_plugin/');
const counts={files:0,marks:0,reached:0,other:0,noBrief:0};
await withViewer(helpers,inspect,async evaluate=>{
    for(const [i,f] of files.entries()){
        if(i%parts!==shard || process.env.FILTER&&!f.includes(process.env.FILTER))continue;
        const {timeline_panel:svg,code_panel:code}=JSON.parse(inflateSync(readFileSync(join(src,f))));
        if (!svg || !code)throw Error('no panels '+f);
        if (code.includes('data-tooltip-text='))throw Error('unmeasured code panel tooltip '+f);
        const list=await evaluate('inspect(...'+JSON.stringify(embedded?[svg,code]:[svg])+')');
        const out=join(dest,f);
        mkdirSync(dirname(out),{recursive:true});
        writeFileSync(out,deflateSync(JSON.stringify({hash:hash(svg),helperHash,list}),{level:2}));
        counts.files++;
        for (const [,m] of list) {
            counts.marks++;
            if(m.hit)counts.reached++;
            if(m.other)counts.other++;
            if(!m.words[1])counts.noBrief++;
        }
    }
}, {host:embedded ? [] : false});
console.log(JSON.stringify(counts));
if(!counts.files || counts.other || counts.noBrief) process.exitCode=1;
