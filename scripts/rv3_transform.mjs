// Run on the same c13_06 rendered panels in all three shipping viewers.
// Compare the complete DOM readings before asking Chromium to hover the icon.
// No serialized producer records or hit cache are consulted.
import {withViewer} from './rv3_chromium.mjs';
import {readFileSync} from 'node:fs';
import {inflateSync} from 'node:zlib';
import {join} from 'node:path';
import {isDeepStrictEqual} from 'node:util';

const viewers = ['rustviz-lib/src/helpers.js', 'playground/frontend/public/ex-assets/helpers.js',
                 'mdbook-rustviz/test-book/mdbook_plugin/helpers.js'];
const [src, root = '.'] = process.argv.slice(2);
const data = JSON.parse(inflateSync(readFileSync(join(src, 'book/c13_06_iter_map_collect.rs.z'))));
const panels = [data.code_panel, data.timeline_panel];

async function prepare(panels, objects, transform, altered) {
    document.body.innerHTML = '<div id="page-wrapper"></div>';
    const page = document.getElementById('page-wrapper');
    const set = [];
    for (const [i, text] of panels.entries()) {
        const cls = i ? 'test tl_panel' : 'test code_panel';
        if (objects) {
            const el = document.createElement('object');
            el.className = cls;
            el.type = 'image/svg+xml';
            el.width = 650;
            el.height = 550;
            const loaded = new Promise((ok, err) => { el.onload = ok; el.onerror = err; });
            el.data = i+'.svg';
            page.append(el);
            await loaded;
            set.push(el.contentDocument.documentElement);
        } else {
            const doc = new DOMParser().parseFromString(text, 'image/svg+xml');
            const svg = document.importNode(doc.documentElement, true);
            const column = document.createElement('div');
            column.className = cls;
            column.append(svg);
            page.append(column);
            set.push(svg);
        }
    }
    const svg = set[1];
    const mark = kind => svg.querySelector('[data-rv-kind="' + kind + '"][data-rv-var=v1][data-rv-line="3"]');
    const pair = [mark('dot'),mark('call')];
    function words(targets) {
        return targets.map(m => [m.dataset.tooltipText, m.dataset.tooltipBrief]);
    }
    if (altered) pair[1].setAttribute(altered, 'mismatched');
    const initial = words(pair);
    const host = objects ? svg : page;
    host.style.transform = transform;
    helpers('test');
    const first = words(pair);
    host.style.transform = '';
    helpers('test');
    const el = pair[1];
    const p = new DOMPoint(el.x.baseVal.value, el.y.baseVal.value).matrixTransform(el.getScreenCTM());
    const rect = objects ? page.querySelector('.tl_panel').getBoundingClientRect() : {left:0,top:0};
    const all = words([...svg.querySelectorAll('[data-rv-kind="call"], [data-rv-kind="dot"]')]);
    const joined = words(pair);
    window.currentPair = pair;
    return {point:[p.x+rect.left,p.y+rect.top], initial, first, joined, all};
}

let n = 0, failures = 0;
for (const path of viewers) {
    await withViewer(join(root, path),prepare,async (evaluate, move) => {
        for (const objects of (path.startsWith('mdbook') ? [true] : [true,false])) {
            let reference;
            const cases = ['', 'scale(0)', 'scaleX(0)', 'scaleY(0)', 'scale(0.0000001)', 'scale(.5)']
                .map(t => [t,null]);
            for (const k of ['data-hash','data-rv-line','data-rv-var','data-rv-leg']) cases.push(['',k]);
            for (const [transform, altered] of cases) {
                const args = [panels, objects, transform, altered];
                const {point, initial, first, joined, all} = await evaluate('prepare(...'+JSON.stringify(args)+')');
                const shown = [];
                for (let i=0; i<2; i++) {
                    await move(1,1);
                    if (i) await evaluate('currentPair.forEach(e=>e.dataset.tooltipText=e.dataset.tooltipBrief)');
                    await move(...point);
                    shown.push(await evaluate('document.getElementById("svg_tooltip").innerText'));
                }
                if (!transform && !altered) reference = {all, shown};
                const ok = altered ? isDeepStrictEqual(initial,joined) && isDeepStrictEqual(first,initial) :
                    isDeepStrictEqual({all,shown},reference) && isDeepStrictEqual(joined[0],joined[1]) &&
                    isDeepStrictEqual(joined[1],shown) && (isDeepStrictEqual(first,initial) || isDeepStrictEqual(first,joined)) &&
                    shown.every(w => /iter/.test(w) && /map/.test(w) && /collect/.test(w) &&
                        !/v2|scope|dropped/.test(w));
                n++;
                if (!ok) failures++;
                console.log(JSON.stringify({path, objects, transform, altered, point, initial, first, joined, shown, ok}));
            }
        }
    }, {host:panels});
}
console.error(JSON.stringify({n,failures}));
if (failures || n !== 50) process.exitCode=1;
