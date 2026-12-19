// Run against both viewers with the very same rendered operator.
import {withViewer} from '../scripts/rv3_chromium.mjs';
import {readFileSync} from 'node:fs';
import {inflateSync} from 'node:zlib';
import {join} from 'node:path';
import assert from 'node:assert/strict';
const [helpers,tag] = process.argv.slice(2);
const base=join(process.env.RUNDIR,'big',tag);
const file=join(base,'field_compound_assign_through_ref.rs.z');
const svg=JSON.parse(inflateSync(readFileSync(file))).timeline_panel;
function changed(svg,mutant) {
    document.body.replaceChildren();
    const input=new DOMParser().parseFromString(svg,'image/svg+xml').documentElement;
    const panel=document.importNode(input,true);
    document.body.append(panel);
    const mark=role=>panel.querySelector('[data-rv-kind="'+role+'"][data-rv-line="12"][data-rv-label="p.name"]');
    const dot=mark('dot'), call=mark('call');
    if(!dot || !call)throw Error('no mark');
    const brief='data-tooltip-brief';
    if(mutant==='loan') call.setAttribute('data-rv-effect','Borrow@bb1[4]/loan8');
    if(mutant==='issue') call.setAttribute('data-rv-effect','Borrow@bb1[2]/loan0');
    if(mutant==='other source')call.setAttribute('data-rv-from-site','19:76');
    if(mutant==='no source')call.removeAttribute('data-rv-from-site');
    if(mutant==='missing certificate')call.removeAttribute('data-rv-proofs');
    if(mutant==='end')dot.setAttribute('data-rv-effect','Borrow@bb1[4]/loan0 BorrowEnd@bb1[9]~bb2[0]/loan8');
    if(mutant==='alias')dot.setAttribute('data-rv-var','other.name');
    if(mutant==='path')call.setAttribute(brief,'In the else branch, mutable borrow of p.name for add_assign.');
    if(mutant==='other method')call.setAttribute(brief,'Mutable borrow of p.name for sub_assign.');
    if(mutant==='second operation')call.setAttribute(brief,call.getAttribute(brief)+' Another operation.');
    if(mutant==='other duration')dot.setAttribute(brief,'Mutable borrow of p.name for add_assign until the end of the loop.');
    if(mutant==='repeated operand')dot.setAttribute(brief,dot.getAttribute(brief)+' '+dot.getAttribute(brief));
    const left=dot.getAttribute(brief), right=call.getAttribute(brief);
    bindSharedDotTooltips(panel);
    return [left,right,dot.getAttribute(brief),call.getAttribute(brief)];
}
await withViewer(helpers,changed,async evaluate=>{
    for (const mutation of ['none','repeated operand','loan','issue','other source','no source','missing certificate',
        'end','alias','path','other method','second operation','other duration']){
        const [left,right,a,b]=await evaluate('changed('+JSON.stringify(svg)+','+JSON.stringify(mutation)+')');
        const expected=mutation==='none'||mutation==='repeated operand'?left:left+' '+right;
        assert.equal(a,expected,mutation);
        assert.equal(b,expected,mutation);
        console.log(mutation,a);
    }
});
