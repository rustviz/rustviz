// Exercise both views of a shared dot in the browser. Reordering
// must preserve the complete words, including the second action.
import {withViewer} from './rv3_chromium.mjs';
import {readFileSync} from 'node:fs';
import {inflateSync} from 'node:zlib';
import {join} from 'node:path';
import assert from 'node:assert/strict';
const [viewer,root]=process.argv.slice(2);
function pair(svg,prefix,attr,mutation) {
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
    if(mutation==='index')dot.setAttribute('data-rv-loan','12345');
    if(mutation==='issue')edit(call,effects,/Borrow@bb\d+\[\d+\]\//g,'Borrow@bb99[0]/');
    if(mutation==='end')edit(dot,effects,/(BorrowEnd@\S+\/loan)\d+/,'$199');
    if(mutation==='site')call.setAttribute('data-rv-from-site','999:888');
    if(mutation==='dot proof')dot.removeAttribute('data-rv-proofs');
    if(mutation==='call proof')call.removeAttribute('data-rv-proofs');
    if(mutation==='binding')dot.setAttribute('data-rv-var','r');
    if(mutation==='arm')edit(call,attr,/^/,'In the None arm, ');
    if(mutation==='other path')edit(dot,attr,/^/,'In the None arm, ');
    if(mutation==='other return')edit(dot,attr,/check/,'another');
    if(mutation==='subject')edit(call,attr,/(\bborrows |borrow of )\w+/,'$1another');
    if(mutation==='second issue')edit(call,effects,/$/,' Borrow@bb3[4]/loan4');
    if(mutation==='preceding use')edit(dot,attr,/^/,'A separate use. ');
    if(mutation==='later use')edit(call,attr,/$/,' A different use.');
    const end=dot.getAttribute(attr), start=call.getAttribute(attr);
    bindSharedDotTooltips(panel);
    return [end,start,dot.getAttribute(attr),call.getAttribute(attr)];
}
let total=0;
await withViewer(viewer,pair,async evaluate=>{
    for(const [file,prefix,folder='book'] of [
        ['c8_09_string_add','s2@L4:'],
        ['c8_12_hashmap_insert_get','scores@L7:'],
        ['c8_12_hashmap_insert_get','team_name@L7:'],
        ['c10_05_impl_trait_param','s@L9:'],
        // bb20[5] issues the reference consumed by check. bb20[7]
        // releases it on the normal edge to bb21, on the same path.
        ['match_guard_let_chain','s@b4_p1@L7:',''],
        ['vfix5_chain_operand_conditions','v@b22_p3@L54:',''],
    ]) {
        const svg=JSON.parse(inflateSync(readFileSync(join(root,folder,file+'.rs.z')))).timeline_panel;
        for(const attr of ['data-tooltip-text','data-tooltip-brief']){
            for(const mutation of ['original','loan','index','issue','end','site','dot proof','call proof',
                'binding','arm','other path','subject','second issue','preceding use','later use',
                ...(folder ? [] : ['other return'])]){
                const args=[svg,prefix,attr,mutation].map(x=>JSON.stringify(x)).join(',');
                const [a,b,c,d]=await evaluate('pair('+args+')');
                const expected=mutation==='original'?b+' '+a:a+' '+b;
                assert.equal(c,expected,file+' '+prefix+attr+' '+mutation);
                assert.equal(d,expected,file+' '+prefix+attr+' '+mutation);
                total++;
            }
        }
    }
});
console.log(total+' paired start and end cases passed');
