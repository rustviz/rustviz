// A headless Chromium over its own pipe, without a package: CHROME names the
// binary. Nothing but this machine can be reached from its pages.
import {spawn} from 'node:child_process';
import {readFileSync, writeFileSync, mkdtempSync, rmSync} from 'node:fs';
import {join} from 'node:path';
import {tmpdir} from 'node:os';
import {once} from 'node:events';

// `run` gets {open, profile}: open(width, height) is a new page, profile a
// folder that is gone afterwards.
export async function withBrowser(run, flags = []) {
    const profile = mkdtempSync(join(tmpdir(), 'rv3-hits-'));
    const chrome = spawn(process.env.CHROME || 'chromium', [
        ...flags,
        '--headless', '--disable-gpu', '--disable-background-networking', '--disable-extensions',
        '--log-level=3', '--no-first-run', '--disable-sync', '--disable-component-update', '--host-resolver-rules=MAP * ~NOTFOUND , EXCLUDE 127.0.0.1',
        '--remote-debugging-pipe', '--user-data-dir=' + profile, 'about:blank',
    ], {env: {...process.env, HOME: profile, XDG_CONFIG_HOME: profile, XDG_CACHE_HOME: profile}, stdio: ['ignore', 'ignore', 'inherit', 'pipe', 'pipe']});
    const pending = new Map(), errors = new Map();
    let id = 0, response = '';
    chrome.stdio[4].setEncoding('utf8');
    chrome.stdio[4].on('data', chunk => {
        const msgs = (response + chunk).split('\0');
        response = msgs.pop();
        for (const msg of msgs) {
            const m = JSON.parse(msg);
            if (m.method === 'Runtime.exceptionThrown') errors.get(m.sessionId)?.push(m.params.exceptionDetails.exception?.description || m.params.exceptionDetails.text);
            pending.get(m.id)?.(m);
            pending.delete(m.id);
        }
    });
    const fail = why => { for (const complete of pending.values()) complete({error: why}); pending.clear(); };
    chrome.on('error', e => fail('browser: ' + e.message));
    chrome.on('exit', code => fail('browser exited ' + code));
    chrome.stdio[3].on('error', () => {});
    async function call(method, params = {}, sessionId) {
        const m = await new Promise(resolve => {
            pending.set(++id, resolve);
            chrome.stdio[3].write(JSON.stringify({id, method, params, sessionId}) + '\0');
        });
        if (m.error || m.result?.exceptionDetails) throw Error(JSON.stringify(m));
        return m.result;
    }
    async function open(width, height) {
        const {targetId} = await call('Target.createTarget', {url: 'about:blank'});
        const {sessionId: s} = await call('Target.attachToTarget', {targetId, flatten: true});
        errors.set(s, []);
        await call('Runtime.enable', {}, s);
        const resize = (width, height) => call('Emulation.setDeviceMetricsOverride',
            {width, height, deviceScaleFactor: 1, mobile: false}, s);
        await resize(width, height);
        const page = {
            resize,
            errors: errors.get(s),
            evaluate: async expression => (await call('Runtime.evaluate', {expression, returnByValue: true, awaitPromise: true}, s)).result.value,
            move: (x, y) => call('Input.dispatchMouseEvent', {type: 'mouseMoved', x, y}, s),
            shot: async clip => (await call('Page.captureScreenshot', {format: 'png', clip: {...clip, scale: 1}}, s)).data,
            // Until `ready` (an expression) holds; false if it doesn't in time.
            async goto(url, ready, seconds = 30) {
                await call('Page.navigate', {url}, s);
                for (const end = Date.now() + seconds * 1000; Date.now() < end;) {
                    // (Between two documents there is nothing to ask.)
                    if (await page.evaluate(`document.readyState === 'complete' && !!(${ready})`).catch(() => false)) return true;
                    await new Promise(r => setTimeout(r, 20));
                }
                return false;
            },
            close: () => call('Target.closeTarget', {targetId}),
        };
        return page;
    }
    try {
        await run({open, profile});
    } finally {
        const closed = chrome.exitCode == null && chrome.pid ? once(chrome, 'exit') : null;
        chrome.kill();
        if (closed) await closed;
        rmSync(profile, {recursive: true, force: true});
    }
}

// One blank page with the script `helpers` and the function `check`; with
// `host`, a page beside whose file the panels lie as 0.svg, 1.svg, ...
export function withViewer(helpers, check, run, {host = false} = {}) {
    return withBrowser(async ({open, profile}) => {
        const page = await open(16000, 30000);
        if (host) {
            const path = join(profile, 'host.html');
            writeFileSync(path, '<!doctype html><title>SVG object host</title>');
            for (const [i, panel] of host.entries()) writeFileSync(join(profile, i + '.svg'), panel);
            if (!await page.goto('file://' + path, 'document.title === "SVG object host"')) throw Error('missing host');
        }
        await page.evaluate(readFileSync(helpers, 'utf8') + '\n' + check.toString());
        await run(page.evaluate, page.move);
    }, host ? ['--allow-file-access-from-files'] : []);
}
