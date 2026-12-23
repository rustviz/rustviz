// What a student needs of a page, asked with a real mouse in a headless
// browser, on all three ways to it: `rustviz html`, an mdBook (from a server,
// one chapter for each program, in folders) and the playground.
//
//   CHROME=<chromium> [SHARD=0/4] node scripts/page_check.mjs [--width 1280] [--ways html,book,playground] [PROGRAM.rs ...]
//
// Without programs it takes those of page_check.list. It runs `rustviz`,
// `mdbook` with `mdbook-rustviz`, and target/release/rustviz-playground with
// the built front end (RUSTVIZ, MDBOOK, PLAYGROUND name others).
//
//   drawn   the page shows this program, and its script runs without an error
//   looks   the figure stays as it is when the mouse comes in
//   cut     every mark and both ends of every code line can be scrolled to
//   texts   a mouse on a mark shows this mark's text, in the window and beside
//           the mouse (and else only what other marks on the spot say)
//   hidden  no mark's words lie under another mark that doesn't say them too,
//           wholly or but for a strip under 3px
//   code    a mark underlines the code lines it names, and no other
//           (a slanted piece of a way to another lane may underline nothing)
//
// It ends with 1 if one fails.
import {withBrowser} from './chromium.mjs';
import {spawn, spawnSync} from 'node:child_process';
import {createServer} from 'node:http';
import {readFileSync, writeFileSync, mkdirSync, mkdtempSync, rmSync} from 'node:fs';
import {basename, dirname, extname, join, normalize, resolve} from 'node:path';
import {tmpdir} from 'node:os';
import {once} from 'node:events';
import {fileURLToPath} from 'node:url';

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const args = process.argv.slice(2);
const option = (name, otherwise) => { const i = args.indexOf(name); return i < 0 ? otherwise : args.splice(i, 2)[1]; };
const WIDTH = Number(option('--width', 1280)), HEIGHT = 900;
const ways = option('--ways', 'html,book,playground').split(',');
const [shard, parts] = (process.env.SHARD || '0/1').split('/').map(Number);
const listed = () => readFileSync(join(ROOT, 'scripts/page_check.list'), 'utf8').trim().split('\n').map(p => join(ROOT, p));
const programs = (args.length ? args : listed()).filter((_, i) => i % parts === shard).map(path => ({
    name: basename(path, '.rs'), folder: basename(dirname(resolve(path))), path, source: readFileSync(path, 'utf8'),
}));

// Runs in the page. It reads and scrolls as a reader can, and changes nothing.
function reader() {
    const plain = html => { const d = document.createElement('div'); d.innerHTML = html; return d.textContent; };
    let code, timeline, marks, index;

    const root = p => p.contentDocument ? p.contentDocument.documentElement : p.matches('svg') ? p : p.querySelector('svg');
    // From a panel's own units to the window, where it is scrolled to now.
    function toWindow(panel, [x, y]) {
        const p = new DOMPoint(x, y).matrixTransform(root(panel).getScreenCTM());
        const frame = panel.contentDocument ? panel.getBoundingClientRect() : {x: 0, y: 0};
        return [p.x + frame.x, p.y + frame.y];
    }
    const own = (panel, x, y) => { const p = new DOMPoint(x, y).matrixTransform(root(panel).getScreenCTM().inverse()); return [p.x, p.y]; };

    // Scrolls a point into view, only where a reader can scroll too.
    function bring(panel, at) {
        const scrolls = o => /auto|scroll/.test(o);
        const by = (v, low, high) => v < low ? v - low : v > high ? v - high : 0;
        for (let a = panel; a && a !== document.body; a = a.parentElement) {
            if (a.namespaceURI !== document.body.namespaceURI) continue;
            const s = getComputedStyle(a), r = a.getBoundingClientRect(), [x, y] = toWindow(panel, at);
            const left = scrolls(s.overflowX) ? by(x, r.left + 2, r.left + a.clientWidth - 2) : 0;
            const top = scrolls(s.overflowY) ? by(y, r.top + 2, r.top + a.clientHeight - 2) : 0;
            if (left || top) a.scrollBy({left, top, behavior: 'instant'});
        }
        // (mdBook's menu lies over the head of the page.)
        const [x, y] = toWindow(panel, at), menu = document.querySelector('#mdbook-menu-bar, #menu-bar');
        const page = document.documentElement, s = getComputedStyle(document.body), t = getComputedStyle(page);
        const free = o => ![s[o], t[o]].some(v => /hidden|clip/.test(v));
        scrollBy({left: free('overflowX') ? by(x, 2, page.clientWidth - 2) : 0,
            top: free('overflowY') ? by(y, (menu?.offsetHeight || 0) + 2, page.clientHeight - 2) : 0, behavior: 'instant'});
        return toWindow(panel, at);
    }

    // What of the panel a mouse at this point of the window is on.
    function under(panel, x, y) {
        const e = document.elementFromPoint(x, y);
        if (!panel.contentDocument) return e && panel.contains(e) ? e : null;
        const r = panel.getBoundingClientRect();
        return e === panel ? panel.contentDocument.elementFromPoint(x - r.x, y - r.y) : null;
    }
    const hit = (x, y) => index.get(under(timeline, x, y)?.closest('.tooltip-trigger')) ?? -1;

    function* spots(mark) {
        const r = mark.getBoundingClientRect(), within = (a, b) => own(timeline, r.x + r.width * a, r.y + r.height * b);
        yield within(.5, .5);
        for (const e of mark.matches('g') ? mark.querySelectorAll('circle, path, polyline, polygon, line, rect') : [mark]) {
            if (!e.getTotalLength) continue;
            const m = e.getScreenCTM(), length = e.getTotalLength();
            for (const f of [.5, .3, .7, .15, .85, .05, .95, .4, .6]) {
                const p = e.getPointAtLength(f * length).matrixTransform(m);
                yield own(timeline, p.x, p.y);
            }
        }
        for (const a of [.5, .25, .75, .1, .9]) for (const b of [.5, .25, .75, .1, .9]) yield within(a, b);
    }

    window.reader = {
        figures: () => [...document.querySelectorAll('.tl_panel')].map(p => p.classList[0]),
        open(figure) {
            [code, timeline] = document.getElementsByClassName(figure);
            marks = [...root(timeline).querySelectorAll('.tooltip-trigger')];
            index = new Map(marks.map((m, i) => [m, i]));
            const boxes = marks.map(m => m.getBoundingClientRect());
            return marks.map((m, i) => {
                const at = k => m.getAttribute(k) || '', line = Number(at('data-rv-line'));
                const b = boxes[i], x = b.x + b.width / 2, y = b.y + b.height / 2;
                return {id: at('data-rv-id') || m.tagName, kind: at('data-rv-kind'), line, end: Number(at('data-rv-line-end')) || line, text: plain(at('data-tooltip-text')),
                    beside: marks.filter((_, j) => j !== i && x >= boxes[j].left && x <= boxes[j].right && y >= boxes[j].top && y <= boxes[j].bottom).map(o => plain(o.getAttribute('data-tooltip-text')))};
            });
        },
        // A free spot of the timeline, and the part of it in the window.
        corner() {
            const [x, y] = bring(timeline, [2, 2]), r = timeline.getBoundingClientRect(), page = document.documentElement;
            const left = Math.max(0, r.left), top = Math.max(0, r.top);
            return {x, y, clip: {x: left, y: top, width: Math.min(r.right, page.clientWidth) - left, height: Math.min(r.bottom, page.clientHeight) - top}};
        },
        // The largest difference of one colour in one pixel of two pictures.
        async differ(...pictures) {
            const [a, b] = await Promise.all(pictures.map(async p => {
                const image = await createImageBitmap(await (await fetch('data:image/png;base64,' + p)).blob());
                const to = new OffscreenCanvas(image.width, image.height).getContext('2d');
                to.drawImage(image, 0, 0);
                return to.getImageData(0, 0, image.width, image.height).data;
            }));
            return a.length !== b.length ? 255 : a.reduce((most, v, i) => Math.max(most, Math.abs(v - b[i])), 0);
        },
        // Where a mouse reaches a mark best, and what lies over it elsewhere.
        find(i) {
            let over = -1, thin = null;
            for (const spot of spots(marks[i])) {
                const [x, y] = bring(timeline, spot), h = hit(x, y);
                if (h !== i) { if (over < 0) over = h; continue; }
                const run = (dx, dy) => { let k = 0; while (k < 3 && hit(x + dx * (k + .5), y + dy * (k + .5)) === i) k += .5; return k; };
                if (over < 0 || Math.min(run(-1, 0) + run(1, 0), run(0, -1) + run(0, 1)) >= 3) return {x, y, over: -1};
                thin ??= spot;
            }
            if (!thin) return {over};
            const [x, y] = bring(timeline, thin);
            return {x, y, over};
        },
        // What the reader sees now.
        seen() {
            const box = document.getElementById('svg_tooltip'), shown = box && getComputedStyle(box).display !== 'none' && box.textContent;
            const r = shown ? box.getBoundingClientRect() : null, page = document.documentElement;
            const rows = new Map([...root(code).querySelectorAll('#code > text[data-rv-line]')].map(t => [parseInt(t.getAttribute('y')) + 4, Number(t.getAttribute('data-rv-line'))]));
            const lines = new Set([...root(code).querySelectorAll('.emph')].map(e => rows.get(Number(e.getAttribute('y1'))) || 0));
            return {text: shown || '', box: r && [r.left, r.top, r.right, r.bottom], lines: [...lines].sort((a, b) => a - b),
                inside: !!r && r.left >= 0 && r.top >= 0 && r.right <= page.clientWidth && r.bottom <= page.clientHeight};
        },
        // The code lines with an end that no scrolling brings into view.
        lost() {
            const out = [];
            for (const t of root(code).querySelectorAll('#code > text[data-rv-line]')) {
                if (!t.textContent.trim()) continue;
                // (From the line number to the last letter: a space after it may hang out.)
                const b = t.getBBox(), m = t.getScreenCTM(), last = t.getExtentOfChar(t.textContent.trimEnd().length - 1);
                const ends = [b.x + 1, last.x + last.width - 1].map(x => new DOMPoint(x, b.y + b.height / 2).matrixTransform(m)).map(p => own(code, p.x, p.y));
                for (const at of ends) {
                    if (!under(code, ...bring(code, at))) { out.push(Number(t.getAttribute('data-rv-line'))); break; }
                }
            }
            return out;
        },
        code: () => root(code).querySelector('#code').textContent.replace(/\s/g, ''),
    };
}

const sentences = text => text.split(/(?<=\.) /);

async function check(page, figure, program) {
    const bad = [], say = (what, text) => bad.push([what, text]);
    const ask = (name, ...given) => page.evaluate(`reader.${name}(${given.map(g => JSON.stringify(g)).join(',')})`);
    const marks = await ask('open', figure);
    if (!marks.length) say('drawn', 'no mark with a text');
    const drawn = await ask('code');
    const missing = program.source.split('\n').find(l => !drawn.includes(l.replace(/\s/g, '')));
    if (missing !== undefined) say('drawn', 'a line of the program is missing: ' + missing.trim());
    for (const line of await ask('lost')) say('cut', `an end of L${line} is out of reach`);
    // (A panel gets its listeners when the mouse comes in.)
    // (A book's page may still be at its last layout: from two equal pictures on.)
    const {x, y, clip} = await ask('corner');
    let before = await page.shot(clip);
    for (let tries = 0; tries < 20; tries++) {
        const again = await page.shot(clip);
        if (again === before) break;
        before = again;
    }
    await page.move(x, y);
    // (Painted again at a fraction of a pixel, an edge changes by up to 26; a new line by 128 and more.)
    if (await ask('differ', before, await page.shot(clip)) > 60) say('looks', 'the figure changes when the mouse comes in');

    const seen = new Map();
    async function visit(i) {
        if (seen.has(i)) return seen.get(i);
        const at = await ask('find', i);
        let what = {...at, text: ''};
        if (at.x !== undefined) {
            await page.move(at.x, at.y);
            what = {...what, ...await ask('seen')};
        }
        seen.set(i, what);
        return what;
    }
    for (const [i, m] of marks.entries()) {
        const s = await visit(i);
        if (s.over >= 0) {
            const says = (await visit(s.over)).text;
            if (!sentences(m.text).every(t => says.includes(t))) say('hidden', `${m.id} under ${marks[s.over].id}: ${m.text.slice(0, 90)}`);
        }
        if (s.x === undefined) {
            if (s.over < 0) say('cut', `${m.id} is out of reach`);
            continue;
        }
        const others = sentences(s.text).filter(t => !m.text.includes(t));
        if (!sentences(m.text).every(t => s.text.includes(t)) || !others.every(t => m.beside.some(b => b.includes(t)))) say('texts', `${m.id} shows ${s.text.slice(0, 60) || 'nothing'}`);
        else if (!s.inside) say('texts', `${m.id}: the box leaves the window`);
        else if (s.x >= s.box[0] && s.x <= s.box[2] && s.y >= s.box[1] && s.y <= s.box[3]) say('texts', `${m.id}: the box lies under the mouse`);
        if (!m.line || m.kind === 'header') continue;
        const wrong = s.lines.some(l => l < m.line || l > m.end);
        if (wrong || (!s.lines.length && m.kind !== 'branch_line')) say('code', `${m.id} underlines ${s.lines.join(' ') || 'nothing'}`);
    }
    return {marks: marks.length, bad};
}

const work = mkdtempSync(join(tmpdir(), 'rv-pages-'));
const cleanup = [() => rmSync(work, {recursive: true, force: true})];
function command(program, given, options = {}) {
    const r = spawnSync(program, given, {encoding: 'utf8', ...options});
    if (r.error) throw Error(`${program}: ${r.error.message}`);
    if (r.status) throw Error(`${program} ended with ${r.status}: ${r.stderr.trim().slice(-600)}`);
}

// Each way: draws the programs, and gives the address of each one's page.
const ways_ = {
    html() {
        const file = p => join(work, 'html', p.folder, p.name + '.html');
        for (const p of programs) {
            mkdirSync(dirname(file(p)), {recursive: true});
            command(process.env.RUSTVIZ || 'rustviz', ['html', p.path, '-o', file(p)]);
        }
        return p => 'file://' + file(p);
    },
    async book() {
        const book = join(work, 'book');
        mkdirSync(join(book, 'src'), {recursive: true});
        writeFileSync(join(book, 'book.toml'), '[book]\ntitle = "Pages"\n[preprocessor.rustviz]\n[output.html]\n');
        writeFileSync(join(book, 'src/SUMMARY.md'), programs.map(p => `- [${p.name}](${p.folder}/${p.name}.md)\n`).join(''));
        for (const p of programs) {
            mkdirSync(join(book, 'src', p.folder), {recursive: true});
            writeFileSync(join(book, 'src', p.folder, p.name + '.md'), `# ${p.name}\n\nSome words before.\n\n\`\`\`rv\n${p.source.trimEnd()}\n\`\`\`\n\nAnd after.\n`);
        }
        command(process.env.MDBOOK || 'mdbook', ['build', book]);
        const types = {'.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css', '.svg': 'image/svg+xml'};
        const server = createServer((ask, answer) => {
            try {
                const path = normalize(decodeURIComponent(new URL(ask.url, 'http://x').pathname));
                const body = readFileSync(join(book, 'book', path));
                answer.writeHead(200, {'Content-Type': types[extname(path)] || 'application/octet-stream'}).end(body);
            } catch { answer.writeHead(404).end(); }
        }).listen(0, '127.0.0.1');
        await once(server, 'listening');
        cleanup.push(() => { server.closeAllConnections(); server.close(); });
        return p => `http://127.0.0.1:${server.address().port}/${p.folder}/${p.name}.html`;
    },
    async playground() {
        const free = createServer().listen(0, '127.0.0.1');
        await once(free, 'listening');
        const {port} = free.address();
        await new Promise(done => free.close(done));
        const server = spawn(process.env.PLAYGROUND || join(ROOT, 'target/release/rustviz-playground'), [], {
            cwd: join(ROOT, 'playground'), stdio: ['ignore', 'ignore', 'ignore'],
            env: {RV_RUNNER: 'local', ...process.env, RV_BIND: '127.0.0.1:' + port, RV_RATE_BURST: '100000'},
        });
        let ended = null;
        server.on('error', e => { ended = e.message; });
        server.on('exit', code => { ended ??= 'ended with ' + code; });
        cleanup.push(() => server.kill());
        const url = `http://127.0.0.1:${port}/`;
        for (let tries = 0; !await fetch(url).then(r => r.ok, () => false); tries++) {
            if (ended || tries > 100) throw Error('the playground does not start: ' + (ended || 'no page at ' + url + ' (is the front end built?)'));
            await new Promise(r => setTimeout(r, 100));
        }
        return p => url + '#code=' + Buffer.from(p.source).toString('base64url');
    },
};
// When the figure is there. (An <object>'s document comes after the page's;
// the playground shows its first example before it has drawn the program.)
const READY = {
    html: () => `document.querySelector('.tl_panel')`,
    book: () => `[...document.querySelectorAll('object.code_panel, object.tl_panel')].every(o => o.contentDocument?.documentElement.nodeName === 'svg')`,
    playground: p => `document.querySelector('.tl_panel svg') && !document.querySelector('.loading-status') && (code => ${JSON.stringify(p.source.split('\n').map(l => l.replace(/\s/g, '')))}.every(l => code.includes(l)))(document.querySelector('.code_panel #code').textContent.replace(/\\s/g, ''))`,
};

let failed = 0, marks = 0, pages = 0;
try {
    if (!programs.length) throw Error('no programs');
    for (const way of ways) if (!ways_[way]) throw Error('no such way: ' + way);
    await withBrowser(async ({open}) => {
        for (const way of ways) {
            const address = await ways_[way]();
            for (const p of programs) {
                const page = await open(WIDTH, HEIGHT), bad = [];
                let count = 0;
                if (!await page.goto(address(p), READY[way](p))) bad.push(['drawn', 'no figure of this program']);
                else {
                    await page.evaluate(`(${reader})()`);
                    const figures = await page.evaluate('reader.figures()');
                    if (figures.length !== 1) bad.push(['drawn', figures.length + ' figures']);
                    for (const f of figures) {
                        const got = await check(page, f, p);
                        count += got.marks;
                        bad.push(...got.bad);
                    }
                }
                for (const e of page.errors) bad.push(['drawn', 'script error: ' + e.split('\n')[0]]);
                await page.close();
                pages++; marks += count;
                failed += bad.length > 0;
                console.log(`${bad.length ? 'FAIL' : 'ok  '} ${way} ${p.folder}/${p.name}: ${count} marks`);
                for (const kind of new Set(bad.map(b => b[0]))) {
                    const these = bad.filter(b => b[0] === kind);
                    for (const b of these.slice(0, 3)) console.log(`     ${kind}: ${b[1]}`);
                    if (these.length > 3) console.log(`     ${kind}: ${these.length} in all`);
                }
            }
        }
    });
} finally {
    for (const f of cleanup.reverse()) f();
}
console.log(`${pages} pages at ${WIDTH}px, ${marks} marks, ${failed} pages failed`);
if (failed) process.exitCode = 1;
