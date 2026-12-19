// Browser regression tests on actual paired call/dot marks.
// Usage: node scripts/rv3_brief_pairs.mjs helpers.js render-dir
import {withViewer} from './rv3_chromium.mjs';
import {readFileSync} from 'node:fs';
import {inflateSync} from 'node:zlib';
import {join} from 'node:path';
import assert from 'node:assert/strict';

const [viewer,root]=process.argv.slice(2);
function pair(svg,prefix,mutation) {
    document.body.replaceChildren();
    const input=new DOMParser().parseFromString(svg,'image/svg+xml').documentElement;
    const panel=document.importNode(input,true);
    document.body.append(panel);
    const find=role=>panel.querySelector('[data-rv-id^="'+prefix+role+':"]');
    const dot=find('dot'),call=find('call');
    const brief='data-tooltip-brief';
    const loan='data-rv-effect';
    const change=(n,a,pattern,replacement)=>{
        const old=n.getAttribute(a);
        const text=old.replace(pattern,replacement);
        if(text===old)throw Error('no change '+mutation);
        n.setAttribute(a,text);
    };
    if(mutation==='other binding')call.setAttribute('data-rv-var','wrong');
    if(mutation==='other label')call.setAttribute('data-rv-label','wrong');
    if(mutation==='other occurrence')change(call,loan,/Borrow@bb\d+/,'Borrow@bb999');
    if(mutation==='other loan')change(call,loan,/\/loan\d+/,'/loan999');
    if(mutation==='other end')change(dot,loan,/(BorrowEnd@\S+\/loan)\d+/,'$1999');
    if(mutation==='extra loan')call.setAttribute(loan,call.getAttribute(loan)+' Borrow@bb9[1]/loan77');
    if(mutation==='missing site')call.removeAttribute('data-rv-from-site');
    if(mutation==='wrong site')call.setAttribute('data-rv-from-site','99:99');
    if(mutation==='no call proof')call.removeAttribute('data-rv-proofs');
    if(mutation==='no dot proof')dot.removeAttribute('data-rv-proofs');
    if(mutation==='other condition')change(call,brief,/^Mutable/,'When flag is true, mutable');
    if(mutation==='other method')change(call,brief,/ for [^.]+\./,' for split_off.');
    if(mutation==='other subject')change(call,brief,/borrow of \S+ /,'borrow of wrong ');
    if(mutation==='other mut')change(dot,brief,/\(requires mut on [^)]+\)/,'(requires mut on unrelated)');
    if(mutation==='additional clause')call.setAttribute(brief,call.getAttribute(brief)+' Another operation.');
    const long=dot.getAttribute(brief),short=call.getAttribute(brief);
    if(!long || !short || !long.includes('(requires mut on ') ||
        !short.includes('borrow of ') || short.includes('(requires mut on '))throw Error(prefix);
    bindSharedDotTooltips(panel);
    return [long,short,dot.getAttribute(brief),call.getAttribute(brief)];
}
let tests=0;
await withViewer(viewer,pair,async evaluate=>{
    for(const [f,prefix,interval] of [
        ['c8_08_string_push_char','s@L3:',true],
        ['c13_10_iter_next','v1_iter@L4:',false],
        ['c13_10_iter_next','v1_iter@L5:',false],
        ['c8_01_vec_new_push','v@L4:',true],
        ['m_05_while_let_pop','stack@L3:',true],
    ]){
        const file=join(root,'book',f+'.rs.z');
        const svg=JSON.parse(inflateSync(readFileSync(file))).timeline_panel;
        for(const mutation of ['none','other binding','other label','other occurrence','other loan',
            'extra loan','missing site','wrong site','no call proof','no dot proof','other condition',
            'other method','other subject','other mut','additional clause',...(interval?['other end']:[])]){
            const args=[svg,prefix,mutation].map(x=>JSON.stringify(x)).join(',');
            const [long,short,a,b]=await evaluate('pair('+args+')');
            assert.equal(long.includes('until return.'),interval);
            const expected=mutation==='none'?long:long+' '+short;
            assert.equal(a,expected,f+' '+prefix+mutation);
            assert.equal(b,expected,f+' '+prefix+mutation);
            tests++;
        }
    }
});
console.log(tests+' paired Brief cases passed');
