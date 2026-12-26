// node run.mjs INPUT OUTPUT CHECK...  (each check lives next to this file)
// INPUT contains the main, rare and generated results of tools/pages.py --checks.
// The browser sees only the two renderings and any witnesses a check requests.
import {readFileSync, writeFileSync, mkdirSync, readdirSync} from 'node:fs';
import {gunzipSync} from 'node:zlib';
import {join} from 'node:path';
import {withBrowser} from '../../scripts/chromium.mjs';

const [input, output, ...names] = process.argv.slice(2);
if (!names.length) throw Error('supply input directory, output directory and checks');
const checks = await Promise.all(names.map(n => import('./' + n + '.mjs')));
const helpers = readFileSync(new URL('../../rustviz-lib/src/helpers.js', import.meta.url), 'utf8');
const workers = Math.max(1, Math.min(8, Number(process.env.STEVEDORE_THREADS || 1)));
const suites = process.env.RV_FOCUS ? {focus: null} : {main:4706, rare:73, generated:4510};
const scale = Number(process.env.RV_SCALE || 1);
const report = {};
const jobs = [];
mkdirSync(output, {recursive:true});
for (const [suite, count] of Object.entries(suites)) {
    const dir = join(input, suite, 'pages');
    const files = readdirSync(dir).filter(f => f.endsWith('.json.gz')).sort();
    if (count ? files.length !== count : !files.length) throw Error('unexpected page count for ' + dir);
    const source = JSON.parse(readFileSync(join(input,suite,'sources.json')));
    report[suite] = {pages:0, counts:{}, problems:{}, caught:{}};
    for (const f of files) {
        const key = f.slice(0,-8);
        if (!Object.hasOwn(source,key)) throw Error('page missing from sources ' + key);
        jobs.push({suite,key,path:join(dir,f)});
    }
}

async function inspect(code, time, witnesses, scale) {
    document.body.replaceChildren();
    document.body.style.cssText = 'margin:0;display:flex;align-items:flex-start;overflow:hidden';
    const panels = [code,time].map((src,i) => {
        const svg = new DOMParser().parseFromString(src,'image/svg+xml').documentElement;
        if (svg.localName !== 'svg') throw Error('invalid SVG');
        const panel = document.importNode(svg,true);
        panel.classList.add('case', i ? 'tl_panel' : 'code_panel');
        if (scale !== 1) panel.style.zoom = scale;
        document.body.append(panel);
        return panel;
    });
    helpers('case');
    await document.fonts.ready;
    const [source,timeline] = panels;
    const tooltip = document.getElementById('svg_tooltip');
    const marks = [...timeline.querySelectorAll('[data-rv-kind]')];
    const counts = {}, issues = [], caught = {};
    const count = (key, n=1) => { counts[key] = (counts[key] || 0) + n; };
    const issue = (key, mark, detail) => issues.push([key, mark?.dataset.rvId, detail]);
    // A mutation has to make the very same assertion fail on an otherwise
    // passing witness. Restore the DOM even on failure.
    function plant(key, element, change, detect) {
        const undo = change(element);
        try {
            if (!detect()) throw Error('undetected mutation ' + key);
            caught[key] = (caught[key] || 0) + 1;
        } finally { undo(); }
    }
    const hit = (x,y) => document.elementFromPoint(x,y)?.closest('.tooltip-trigger');
    const fire = (mark,type,x=0,y=0) => mark.dispatchEvent(new MouseEvent(type,
        {clientX:x,clientY:y,bubbles:type==='mousemove'}));
    for (const [i,check] of readers.entries()) {
        check({source,timeline,tooltip,marks,hit,fire,count,issue,plant}, witnesses[i]);
    }
    return {counts,issues,caught};
}

const js = helpers + '\nvar readers=[' + checks.map(c => c.default.toString()).join(',') + '];\n' + inspect;
const failures = [];
const begin = Date.now();
let taken = 0, finished = 0;
const add = (record, key, n=1) => { record[key] = (record[key] || 0) + n; };
function record({suite,key}, {counts,issues,caught}) {
    const r = report[suite];
    r.pages++;
    for (const [k,v] of Object.entries(counts)) add(r.counts,k,v);
    for (const [k,v] of Object.entries(caught)) add(r.caught,k,v);
    for (const kind of new Set(issues.map(i=>i[0]))) {
        const entry = r.problems[kind] ||= {hits:0,pages:0};
        entry.pages++;
        entry.hits += issues.filter(i=>i[0]===kind).length;
    }
    if (issues.length) failures.push([suite,key,issues]);
}

await withBrowser(async ({open}) => {
    async function worker() {
        const page = await open(800,600);
        await page.evaluate(js);
        while (taken < jobs.length) {
            const job = jobs[taken++];
            try {
                const data = JSON.parse(gunzipSync(readFileSync(job.path)));
                const panels = [data.code_panel,data.timeline_panel];
                const width = panels.reduce((sum,svg)=>sum+Number(svg.match(/<svg\s+width="(\d+)px"/)[1]),0);
                await page.resize(Math.max(800,Math.ceil(scale*width)), Math.max(600,Math.ceil(scale*data.height)));
                const witnesses = checks.map(c => c.evidence?.(data,job));
                const args = [...panels, witnesses, scale].map(a=>JSON.stringify(a)).join(',');
                const result = await page.evaluate('inspect(' + args + ')');
                if (page.errors.length) throw Error(JSON.stringify(page.errors));
                record(job,result);
            } catch (error) {
                throw Error(job.path + ' ' + error.stack);
            }
            if (++finished % 500 === 0 || finished === jobs.length)
                console.log(finished, Math.round((Date.now()-begin)/1000)+'s');
        }
        await page.close();
    }
    await Promise.all(Array.from({length:Math.min(workers,jobs.length)}, worker));
}, ['--disable-dev-shm-usage','--disable-renderer-backgrounding','--disable-background-timer-throttling']);

if (finished !== jobs.length) throw Error('unfinished pages');
failures.sort(([s,a],[t,b])=>s.localeCompare(t)||a.localeCompare(b));
writeFileSync(join(output,'failures.jsonl'), failures.map(f=>JSON.stringify(f)+'\n').join(''));
for (const r of Object.values(report)) {
    for (const name of ['counts','problems','caught']) {
        r[name] = Object.fromEntries(Object.keys(r[name]).sort().map(k=>[k,r[name][k]]));
    }
}
const summary = JSON.stringify({checks:names, scale, report}, null, 2);
writeFileSync(join(output,'summary.json'),summary+'\n');
console.log(summary);
if (failures.length) process.exitCode = 1;
