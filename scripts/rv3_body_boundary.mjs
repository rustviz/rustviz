// Two different ff parameters share a row and draw dots at the same
// coordinates. Only first_fn drops ff.b here. Exercise the viewer with
// the actual centre of each mark and a mouse event in each style.
import {withViewer} from './rv3_chromium.mjs';
import {readFileSync} from 'node:fs';
import {inflateSync} from 'node:zlib';
import {join} from 'node:path';
import assert from 'node:assert/strict';

const [viewer, root] = process.argv.slice(2);
function boundary(svg) {
    document.body.innerHTML = '<div class="test"></div>' +
        '<iframe class="test" width="900" height="1600"></iframe>' +
        '<div id="tip" style="position:fixed;pointer-events:none"></div>';
    // Both the embedded book and the standalone viewer handle an
    // embedded SVG document. Keep hit tests in its coordinate system.
    const doc = document.querySelector('iframe').contentDocument;
    const panel = doc.importNode(
        new DOMParser().parseFromString(svg, 'image/svg+xml').documentElement, true);
    doc.replaceChild(panel, doc.documentElement);
    const tip = document.getElementById('tip');
    function mark(id) {
        const nodes = panel.querySelectorAll('[data-rv-id="' + id + '"]');
        if (nodes.length !== 1) throw Error('Missing or duplicated mark ' + id);
        return nodes[0];
    }
    function centre(m) {
        const rect = m.getBoundingClientRect();
        return [(rect.left + rect.right) / 2, (rect.top + rect.bottom) / 2];
    }
    function at([x, y]) {
        return doc.elementFromPoint(x, y)?.closest('.tooltip-trigger.listener');
    }
    function show(m, [x, y]) {
        const words = m.getAttribute('data-tooltip-text');
        const result = [];
        for (const text of [words, m.getAttribute('data-tooltip-brief')]) {
            m.setAttribute('data-tooltip-text', text);
            tip.textContent = '';
            doc.elementFromPoint(x, y).dispatchEvent(
                new MouseEvent('mousemove', {clientX: x, clientY: y, bubbles: true}));
            result.push(tip.textContent);
        }
        m.setAttribute('data-tooltip-text', words);
        return result;
    }
    const ends = ['', '.b'].map((field, i) => {
        const drop = mark('ff@b6_p0' + field + '@L7:dot:owner_go_out_of_scope');
        const start = mark('ff@b7_p1' + field + '@L7:dot:' + (i ? 'move+acquire' : 'init_ref_param'));
        return {drop, start, point: centre(drop), other: centre(start)};
    });
    displayTooltip(tip, 'test');
    const hits = ends.map(({drop, start, point, other}) => {
        const same = p => JSON.stringify(p) === JSON.stringify(point);
        const top = at(point);
        return {
            stationary: same(other) && same(centre(drop)) && same(centre(start)),
            drop: top === drop,
            copied: !!(start.getAttribute('data-tooltip-text') || start.getAttribute('data-tooltip-brief')),
            shown: top && show(top, point)
        };
    });
    for (const id of ['hdr:ff@b6_p0','hdr:ff@b6_p0.b','hdr:ff@b7_p1','hdr:ff@b7_p1.b',
                      'ff@b7_p1@L7-8:line:full_privilege']) {
        const m = mark(id);
        if (at(centre(m)) !== m) throw Error('Lost neighbour ' + id);
    }
    return hits;
}
const path = join(root, 'rv3_issues/1773_fn_starts_on_previous_fn_end.rs.z');
const {timeline_panel: svg} = JSON.parse(inflateSync(readFileSync(path)));
await withViewer(viewer, boundary, async evaluate => {
    const got = await evaluate('boundary(' + JSON.stringify(svg) + ')');
    const owner = 'Rust drops ff.b. ff.a was moved out.';
    assert.deepEqual(got, [[owner, owner], ['The value in ff.b is dropped here.', 'ff.b dropped.']]
        .map(shown => ({stationary: true, drop: true, copied: false, shown})));
});
console.log('Both closing drops, both styles, four headers and the new parameter line passed');
