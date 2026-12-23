// Every text of finished pages, asked for with the pointer in a headless
// browser: does the box show the text of the mark, can the pointer reach the
// mark at all, and is the right code underlined?
//
//   CHROME=<chromium> [SHARD=0/4] node scripts/hovers.mjs HELPERS PAGES OUT
//
// PAGES has files of the plugin's JSON (`*.json`, or deflated `*.z`); OUT gets
// what was found, one line each: page, what, mark, by what it is covered.
// It ends with 1 if a text can't be reached or a wrong line is underlined.
import {withViewer} from './chromium.mjs';
import {readFileSync, writeFileSync, readdirSync} from 'node:fs';
import {inflateSync} from 'node:zlib';
import {join} from 'node:path';

const [helpers, pages, out] = process.argv.slice(2);
if (!out) throw Error('usage: hovers.mjs HELPERS PAGES OUT');

// Runs in the page.
function inspect(timeline, code) {
    document.body.innerHTML = '<div id="page-wrapper"></div>';
    const tip = document.body.appendChild(document.createElement('div'));
    tip.style.cssText = 'position:fixed;pointer-events:none';
    for (const [name, svg] of [['code_panel', code], ['tl_panel', timeline]]) {
        const div = document.body.appendChild(document.createElement('div'));
        div.className = 'test ' + name;
        div.append(document.importNode(new DOMParser().parseFromString(svg, 'image/svg+xml').documentElement, true));
    }
    const [left, right] = document.querySelectorAll('.test');
    displayTooltip(tip, 'test');
    const plain = document.createElement('div');
    const read = html => { plain.innerHTML = html; return plain.textContent; };
    const name = mark => mark?.getAttribute('data-rv-id') || mark?.tagName;
    const lineAt = new Map([...left.querySelectorAll('[data-rv-kind="code_line"]')].map(t => [parseInt(t.getAttribute('y')) + 4, +t.getAttribute('data-rv-line')]));

    function* spots(mark) {
        const r = mark.getBoundingClientRect();
        yield [(r.left + r.right) / 2, (r.top + r.bottom) / 2];
        for (const e of mark.matches('g') ? mark.querySelectorAll('circle,path,polyline,polygon,line') : [mark]) {
            if (!e.getTotalLength || e.matches('use,text')) continue;
            const m = e.getScreenCTM(), length = e.getTotalLength();
            for (const f of [.5, .25, .75, .1, .9, .01, .99, .375, .625]) {
                const p = e.getPointAtLength(f * length).matrixTransform(m);
                yield [p.x, p.y];
            }
        }
        for (const a of [.2, .5, .8, .05, .95]) for (const b of [.2, .5, .8, .05, .95]) yield [r.left + r.width * a, r.top + r.height * b];
    }

    // How wide the mark is to a pointer that goes through this point, up to 6px.
    function run(mark, x, y, dx, dy) {
        const on = k => document.elementFromPoint(x + dx * k, y + dy * k)?.closest('.tooltip-trigger') === mark;
        let far = 0;
        for (const way of [-1, 1]) for (let k = .5; k <= 3 && on(way * k); k += .5) far += .5;
        return far;
    }

    const shared = textsOfOneSpot(right.querySelectorAll('.tooltip-trigger'));
    const found = [];
    let texts = 0;
    for (const mark of right.querySelectorAll('.tooltip-trigger')) {
        const text = mark.getAttribute('data-tooltip-text');
        if (!text) { found.push(['a trigger without a text', name(mark), '']); continue; }
        texts++;
        let at = null, thin = false;
        const overs = new Set();
        for (const [x, y] of spots(mark)) {
            const target = document.elementFromPoint(x, y), hit = target?.closest('.tooltip-trigger');
            if (hit !== mark) { if (hit) overs.add(hit); continue; }
            // (Half hidden, a strip under 3px is as good as nothing.)
            thin = overs.size > 0 && Math.min(run(mark, x, y, 1, 0), run(mark, x, y, 0, 1)) < 3;
            if (!at || !thin) at = {target, clientX: x, clientY: y, bubbles: true};
            if (!thin) break;
        }
        if (!at || thin) {
            // Another mark on the very spot may say it too.
            const says = [...overs].map(o => {
                o.dispatchEvent(new MouseEvent('mousemove', {bubbles: true}));
                const text = tip.textContent;
                o.dispatchEvent(new MouseEvent('mouseleave'));
                return text;
            });
            if (!read(text).split(/(?<=\.) /).every(s => says.some(t => t.includes(s)))) found.push([at ? 'nearly covered' : 'covered', name(mark), [...overs].map(name).join(' ')]);
            if (!at) continue;
        }
        at.target.dispatchEvent(new MouseEvent('mousemove', at));
        // (On one spot with others it says theirs as well.)
        const says = shared.get(mark) || text;
        if (tip.textContent !== read(says) || !read(text).split(/(?<=\.) /).every(s => read(says).includes(s))) found.push(['another text', name(mark), tip.textContent]);
        // (`mouseenter` doesn't bubble: it is the mark's own.)
        mark.dispatchEvent(new MouseEvent('mouseenter', {...at, bubbles: false}));
        const lines = [...left.querySelectorAll('.emph')].map(l => lineAt.get(+l.getAttribute('y1')));
        mark.dispatchEvent(new MouseEvent('mouseleave', {...at, bubbles: false}));
        if (left.querySelector('.emph')) found.push(['stays underlined', name(mark), '']);
        const kind = mark.getAttribute('data-rv-kind'), first = +mark.getAttribute('data-rv-line');
        if (kind === 'header' || !first) continue;
        const last = +(mark.getAttribute('data-rv-line-end') || first), along = kind === 'line' || kind === 'branch_line';
        // (A stroke that only goes over to another lane has no line of its own.)
        const right_ = along ? lines.every(l => first <= l && (l < last || first === last)) && (lines.length > 0 || kind === 'branch_line')
            : kind === 'bracket' || kind === 'closure_frame' ? lines.length > 0 && lines.every(l => first <= l && l <= last)
            : lines.length === 1 && lines[0] === first;
        if (!right_) found.push(['underlines ' + (lines.join(' ') || 'nothing'), name(mark), '']);
    }
    return {texts, found};
}

const [shard, parts] = (process.env.SHARD || '0/1').split('/').map(Number);
const files = readdirSync(pages).filter(f => /\.(json|z)$/.test(f)).sort().filter((_, i) => i % parts === shard);
let texts = 0;
const all = [];
await withViewer(helpers, inspect, async evaluate => {
    // At the right edge the box goes to the left of the pointer, as far off.
    const gap = await evaluate('(() => { const x = document.documentElement.clientWidth - 50; return x - 200 - placeTooltip({offsetWidth: 200, offsetHeight: 20}, {x, y: 100}).x; })()');
    if (gap !== 12) all.push(['-', 'box beside the pointer', gap + 'px off'].join('\t'));
    for (const f of files) {
        const raw = readFileSync(join(pages, f));
        const page = JSON.parse(f.endsWith('.z') ? inflateSync(raw) : raw);
        const got = await evaluate('inspect(' + JSON.stringify(page.timeline_panel) + ',' + JSON.stringify(page.code_panel) + ')');
        texts += got.texts;
        all.push(...got.found.map(x => [f.replace(/\..*/, ''), ...x].join('\t')));
    }
});
writeFileSync(out, all.map(l => l + '\n').join(''));
console.log(`${files.length} pages, ${texts} texts, ${all.length} findings`);
if (!files.length || all.length) process.exitCode = 1;
