// Run the viewer in a headless Chromium tab. Check the *actual* pointer
// target. Do not infer coverage from identical data attributes or xy pairs.
// Usage: node scripts/rv3_dot_centres.mjs helper.js render-dir ... > hits.jsonl
import {spawn} from 'node:child_process';
import {readFileSync, mkdtempSync, rmSync, readdirSync} from 'node:fs';
import {inflateSync} from 'node:zlib';
import {join} from 'node:path';
import {tmpdir} from 'node:os';
import {once} from 'node:events';

const [helpers,...dirs]=process.argv.slice(2);
const profile=mkdtempSync(join(tmpdir(), 'rv3-hits-'));
const chrome=spawn(process.env.CHROME||'chromium',[
    '--headless','--disable-gpu','--disable-background-networking','--disable-extensions',
    '--no-first-run','--remote-debugging-pipe','--user-data-dir='+profile,'about:blank'
],{stdio:['ignore','ignore','inherit','pipe','pipe']});
let pending=new Map(), id=0, response='';
chrome.stdio[4].setEncoding('utf8');
chrome.stdio[4].on('data',chunk=>{
    const msgs=(response+chunk).split('\0');
    response=msgs.pop();
    for(const msg of msgs){
        const m=JSON.parse(msg);
        if(pending.has(m.id)){
            pending.get(m.id)(m);
            pending.delete(m.id);
        }
    }
});
chrome.on('exit',code=>{
    for(const complete of pending.values())complete({error:'browser exited '+code});
});
async function call(method,params={},sessionId){
    const m=await new Promise(resolve=>{
        pending.set(++id,resolve);
        chrome.stdio[3].write(JSON.stringify({id,method,params,sessionId})+'\0');
    });
    if(m.error||m.result?.exceptionDetails)throw Error(JSON.stringify(m));
    return m.result;
}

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
    displayTooltip(tip,'test');
    const misses=[];
    for(const {d,c,text,brief} of dots){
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
        if(!shown.includes(plain.textContent) || brief&&!short.includes(brief)){
            misses.push({dot:d.getAttribute('data-rv-id'),x,y,text,brief,
                top:mark?.getAttribute('data-rv-id')||t?.tagName,shown,short});
        }
    }
    return {total:dots.length,misses};
}

try{
    const {targetId}=await call('Target.createTarget',{url:'about:blank'});
    const {sessionId:s}=await call('Target.attachToTarget',{targetId,flatten:true});
    await call('Emulation.setDeviceMetricsOverride',{width:16000,height:30000,deviceScaleFactor:1,mobile:false},s);
    async function evaluate(expression){
        return (await call('Runtime.evaluate',{expression,returnByValue:true},s)).result.value;
    }
    await evaluate(readFileSync(helpers,'utf8')+'\n'+check.toString());
    const count={};
    for(const dir of dirs){
        for(const f of readdirSync(dir,{recursive:true}).filter(f=>f.endsWith('.rs.z')).sort()){
            if(process.env.FILTER&&!f.includes(process.env.FILTER))continue;
            const {timeline_panel:svg}=JSON.parse(inflateSync(readFileSync(join(dir,f))));
            const {total,misses}=await evaluate('check('+JSON.stringify(svg)+')');
            const suite=f.startsWith('book/')?'book':f.startsWith('combos/')?'combos':
                f.startsWith('generated/seed')?'generated':f.startsWith('generated/')?'focused':'other';
            const group=count[suite]??={figures:0,dots:0,missed:0};
            group.figures++;group.dots+=total;group.missed+=misses.length;
            console.log(JSON.stringify({file:f.slice(0,-2),total,misses}));
        }
    }
    console.error(JSON.stringify(count));
    if(!Object.keys(count).length||Object.values(count).some(c=>c.missed))process.exitCode=1;
}finally{
    const closed=chrome.exitCode==null?once(chrome,'exit'):null;
    chrome.kill();
    if(closed)await closed;
    rmSync(profile,{recursive:true,force:true});
}
