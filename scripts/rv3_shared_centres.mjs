// Enumerate shared pointer centres in Chromium including unnamed
// background layers and transforms. Read before and after binding.
import {withViewer} from './rv3_chromium.mjs';
import {readFileSync,readdirSync} from 'node:fs';
import {inflateSync} from 'node:zlib';
import {join} from 'node:path';
const [viewer,...roots]=process.argv.slice(2);
function centres(svg) {
    document.body.replaceChildren();
    const input=new DOMParser().parseFromString(svg,'image/svg+xml').documentElement;
    const panel=document.importNode(input,true);
    document.body.append(panel);
    const byPixel=new Map();
    for (const mark of panel.querySelectorAll('[data-rv-kind="dot"], [data-rv-kind="call"]')) {
        const call=mark.getAttribute('data-rv-kind')==='call';
        const shape=call?'use':'circle';
        const el=mark.matches(shape)?mark:mark.querySelector(shape);
        const matrix=el?.getScreenCTM();
        if (!matrix) continue;
        const x=el[call?'x':'cx'].baseVal.value;
        const y=el[call?'y':'cy'].baseVal.value;
        const point=new DOMPoint(x,y).matrixTransform(matrix);
        const key=[point.x,point.y].map(v=>v.toFixed(3)).join(',');
        if(!byPixel.has(key))byPixel.set(key,[]);
        const attr=k=>mark.getAttribute('data-'+k);
        byPixel.get(key).push({mark,id:attr('rv-id'),role:attr('rv-kind'),label:attr('rv-var'),
            handle:attr('hash'),row:attr('rv-line'),leg:attr('rv-leg'),site:attr('rv-site'),
            source:attr('rv-from-site'),body:attr('rv-mark'),original:[attr('tooltip-text'),attr('tooltip-brief')]});
    }
    bindSharedDotTooltips(panel);
    const details=[], stats={shared:0,distinct:0,borrowed:0};
    for(const [point, hits] of byPixel) {
        if(hits.length<2||!hits.some(m=>m.role==='dot'))continue;
        stats.shared++;
        const distinct=new Set(hits.map(x=>JSON.stringify([x.handle,x.label,x.row,x.leg]))).size>1;
        if (distinct)stats.distinct++;
        const group=hits.map(({mark,...entry})=>({...entry,
            text:[mark.getAttribute('data-tooltip-text'),mark.getAttribute('data-tooltip-brief')]}));
        const borrowed=group.some(x=>!x.original[0]&&x.text[0]);
        if(borrowed)stats.borrowed++;
        if(distinct || borrowed)details.push({point,distinct,borrowed,group});
    }
    return {details,stats};
}
const [shard,size]=(process.env.SHARD||'0/1').split('/').map(Number);
await withViewer(viewer,centres,async evaluate=>{
    for(const root of roots){
        const counts={files:0,shared:0,distinct:0,borrowed:0};
        const files=readdirSync(root,{recursive:true}).filter(x=>x.endsWith('.rs.z')).sort();
        for(const [k,file] of files.entries()){
            if(k%size!==shard)continue;
            const svg=JSON.parse(inflateSync(readFileSync(join(root,file)))).timeline_panel;
            const {details,stats}=await evaluate('centres('+JSON.stringify(svg)+')');
            for (const key of Object.keys(stats))counts[key]+=stats[key];
            counts.files++;
            for(const d of details)console.log(JSON.stringify({root,file,...d}));
        }
        console.error(JSON.stringify({root,shard,counts}));
    }
});
