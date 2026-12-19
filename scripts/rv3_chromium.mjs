import {spawn} from 'node:child_process';
import {readFileSync, writeFileSync, mkdtempSync, rmSync} from 'node:fs';
import {join} from 'node:path';
import {tmpdir} from 'node:os';
import {once} from 'node:events';


export async function withViewer(helpers, check, run, {host=false}={}) {
const profile=mkdtempSync(join(tmpdir(), 'rv3-hits-'));
const chrome=spawn(process.env.CHROME||'chromium',[
    ...(host ? ['--allow-file-access-from-files'] : []),
    '--headless','--disable-gpu','--disable-background-networking','--disable-extensions',
    '--no-first-run','--disable-sync','--disable-component-update','--host-resolver-rules=MAP * ~NOTFOUND','--remote-debugging-pipe','--user-data-dir='+profile,'about:blank'
],{env:{...process.env,HOME:profile,XDG_CONFIG_HOME:profile,XDG_CACHE_HOME:profile},stdio:['ignore','ignore','inherit','pipe','pipe']});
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

try{
    const {targetId}=await call('Target.createTarget',{url:'about:blank'});
    const {sessionId:s}=await call('Target.attachToTarget',{targetId,flatten:true});
    await call('Emulation.setDeviceMetricsOverride',{width:16000,height:30000,deviceScaleFactor:1,mobile:false},s);
    async function evaluate(expression){
        return (await call('Runtime.evaluate',{expression,returnByValue:true,awaitPromise:true},s)).result.value;
    }
    if (host) {
        // Temporary local object fixture only. No server or network.
        const path = join(profile,'host.html');
        writeFileSync(path,'<!doctype html><title>SVG object host</title>');
        for(const [i,panel] of host.entries()) writeFileSync(join(profile,i+'.svg'),panel);
        await call('Page.navigate',{url:'file://'+path},s);
        for (let tries=0; tries<100; tries++) {
            if (await evaluate('document.readyState==="complete" && document.title==="SVG object host"')) break;
        }
        if (!await evaluate('document.title === "SVG object host"')) throw Error('missing host');
    }
    await evaluate(readFileSync(helpers,'utf8')+'\n'+check.toString());
    const move = (x, y) => call('Input.dispatchMouseEvent', {type:'mouseMoved', x, y}, s);
    await run(evaluate, move);
}finally{
    const closed=chrome.exitCode==null?once(chrome,'exit'):null;
    chrome.kill();
    if(closed)await closed;
    rmSync(profile,{recursive:true,force:true});
}
}
