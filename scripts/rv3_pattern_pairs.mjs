// Exercise the actual dot and call overlay under Chromium. The same
// macro, row or binding alone cannot stand in for the same loan.
import {withViewer} from './rv3_chromium.mjs';
import {readFileSync} from 'node:fs';
import {inflateSync} from 'node:zlib';
import {join} from 'node:path';
import assert from 'node:assert/strict';

const [viewer,root]=process.argv.slice(2);
function pattern(svg,prefix,attr,mutation) {
    document.body.replaceChildren();
    const input=new DOMParser().parseFromString(svg,'image/svg+xml').documentElement;
    const panel=document.importNode(input,true);
    document.body.append(panel);
    const mark=role=>panel.querySelector('[data-rv-id^="'+prefix+role+':"]');
    const dot=mark('dot'), call=mark('call'), effects='data-rv-effect';
    function edit(m,key,re,replacement) {
        const old=m.getAttribute(key), changed=old.replace(re,replacement);
        if(old===changed)throw Error(prefix+mutation);
        m.setAttribute(key,changed);
    }
    if(mutation==='loan')edit(call,effects,/\/loan\d+/,'/loan99');
    if(mutation==='issue')edit(call,effects,/Borrow@bb\d+\[\d+\]\//g,'Borrow@bb99[0]/');
    if(mutation==='end'){
        const loan=call.getAttribute('data-rv-loan');
        edit(dot,effects,new RegExp('(BorrowEnd@\\S+/loan)'+loan+'\\b'),'$199');
    }
    if(mutation==='site')call.setAttribute('data-rv-from-site','999:888');
    if(mutation==='dot proof')dot.removeAttribute('data-rv-proofs');
    if(mutation==='call proof')call.removeAttribute('data-rv-proofs');
    if(mutation==='binding')dot.setAttribute('data-rv-var','r');
    if(mutation==='arm')edit(call,attr,/Some/,'None');
    if(mutation==='macro')edit(call,attr,/println!/,'eprintln!');
    if(mutation==='argument')edit(call,attr,/borrows s /,'borrows r ');
    if(mutation==='timing')edit(dot,attr,/Both borrows end/,'One borrow ends');
    if(mutation==='longer')call.setAttribute(attr,call.getAttribute(attr)+' Further details.');
    const full=dot.getAttribute(attr), short=call.getAttribute(attr);
    if(!short || !full?.includes('direct use of s.') || !short.includes(' borrows '))throw Error(mutation);
    bindSharedDotTooltips(panel);
    return [full,short,dot.getAttribute(attr),call.getAttribute(attr)];
}
let totals=0;
await withViewer(viewer,pattern,async evaluate=>{
    for(const [name,prefix] of [
        ['book/c6_05_match_on_ref','s@L4:'],
        ['iflet_one_line_ref_binding','s@L6:'],
        ['match_arm_macro_ref_binding','s@L9:'],
    ]) {
        const svg=JSON.parse(inflateSync(readFileSync(join(root,name+'.rs.z')))).timeline_panel;
        for(const attr of ['data-tooltip-text','data-tooltip-brief']){
            for(const mutation of ['original','loan','issue','end','site','dot proof','call proof',
                    'binding','arm','macro','argument','timing','longer']){
                const args=[svg,prefix,attr,mutation].map(x=>JSON.stringify(x)).join(',');
                const [full,short,a,b]=await evaluate('pattern('+args+')');
                const expected=mutation==='original'?full:full+' '+short;
                assert.equal(a,expected,name+' '+attr+' '+mutation);
                assert.equal(b,expected,name+' '+attr+' '+mutation);
                totals++;
            }
        }
    }
});
console.log(totals+' paired formatting cases passed');
