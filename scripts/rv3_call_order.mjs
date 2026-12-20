// Pointer text for coincident calls and dots, in execution order.
// c and d consume one sentence from the call and dot respectively.
// Read sentences from the actual SVG without interpreting proof IDs.
import {withViewer} from './rv3_chromium.mjs';
import {readFileSync} from 'node:fs';
import {inflateSync} from 'node:zlib';
import {join} from 'node:path';
import assert from 'node:assert/strict';

const [viewer, root] = process.argv.slice(2);
function shared(svg, id, attr, mutation) {
    document.body.replaceChildren();
    const input = new DOMParser().parseFromString(svg, 'image/svg+xml').documentElement;
    const panel = document.importNode(input, true);
    document.body.append(panel);
    const find = role => panel.querySelector('[data-rv-id^="' + id + ':' + role + ':"]');
    const call = find('call'), dot = find('dot');
    const edit = (m, key, re, to) => {
        const k = 'data-rv-' + key;
        const old = m.getAttribute(k), changed = old.replace(re, to);
        if (old === changed) throw Error(id + ' ' + mutation);
        m.setAttribute(k, changed);
    };
    switch (mutation) {
        case 'loan': edit(call, 'loan', /^\d+/, '99999'); break;
        case 'issue': edit(call, 'effect', /Borrow@bb\d+\[\d+\]\/loan/, 'Borrow@bb999[0]/loan'); break;
        case 'end': edit(dot, 'effect', /BorrowEnd@/g, 'Replaced@'); break;
        case 'index': edit(dot, 'loan', /.+/, '99999'); break;
        case 'binding': edit(dot, 'var', /.+/, 'unrelated'); break;
        case 'site': edit(call, 'from-site', /.+/, '99999:99999'); break;
        case 'line': edit(dot, 'line', /.+/, '99999'); break;
        case 'leg': dot.setAttribute('data-rv-leg', '99999.1'); break;
        case 'hash': call.setAttribute('data-hash', '99999'); break;
        case 'missing': call.removeAttribute('data-rv-before'); break;
        case 'anchor': edit(call, 'before', /^\d+/, '99999'); break;
        case 'count': edit(call, 'before', /^/, '99999 '); break;
        case 'dot': edit(dot, 'proofs', /:0-/g, ':1-'); break;
        case 'call': edit(call, 'proofs', /:0-/g, ':1-'); break;
        case 'sparse': edit(call, 'before', /-\d+/, '-99999'); break;
        case 'body': edit(call, 'before', /@\d+/, '@99999'); break;
        case 'arrow': edit(call, 'mark', /;b=\d+;/, ';b=99999;'); break;
        case 'field site': call.setAttribute('data-rv-from-site', '99999:1'); break;
        case 'projection': edit(call, 'before', /\+\d+:\d+$/, '+99999:1'); break;
        case 'index site': edit(call, 'from-site', /\d+:\d+$/, '99999:1'); break;
        case 'no loan':
            call.removeAttribute('data-rv-loan');
            call.removeAttribute('data-rv-effect');
            break;
        case 'parent': {
            const group = document.createElementNS('http://www.w3.org/2000/svg', 'g');
            call.before(group);
            group.append(call);
            break;
        }
        case 'geometry': call.setAttribute('transform', 'translate(8.25,0)'); break;
        case 'off':
            for (const m of panel.querySelectorAll('[data-rv-proofs]')) m.removeAttribute('data-rv-proofs');
            break;
        case 'positive': break;
        default: throw Error(mutation);
    }
    const initial = [dot, call].map(m => m.getAttribute(attr));
    bindSharedDotTooltips(panel);
    const after = [dot, call].map(m => m.getAttribute(attr));
    bindSharedDotTooltips(panel);
    return [initial, after, [dot, call].map(m => m.getAttribute(attr))];
}

let count = 0;
await withViewer(viewer, shared, async evaluate => {
    for (const [file, id, order] of [
        ['advanced_deref2', 'y@L8', 'cdd'],
        ['alias_d_capture', 'a@L4', 'cddd'],
        ['arm_one_line_borrow_return_710', 'x@L4', 'dcddd'],
        ['bk1_book_pass', 'five@L51', 'ccd'],
        ['call_in_iter_loop', 't@L23', 'dccd'],
        ['ref_cast_borrow_1175', 'xs@L2', 'dccdd'],
        ['return_nested_place', 'ps@b30_p1@L60', 'cddd'],
        ['vfix5_chain_operand_conditions', 'self@b16_p1.0@L17', 'cd'],
        ['combos/closure_captures_ref_to_extended_temporary', 'get_len@L5', 'cdcd'],
        ['crfix2_repeat_array_slot', 'arr@L8', 'cdcd'],
        ['book/m_04_loop_break_string', 's@L9', 'cd'],
        ['rv3_closure_return_join', 'owned@b8_p2@L39', 'ccd'],
        ['p4_indexed_review', 'chosen@L11', 'ccdd'],
        ['struct_literal_moves_1143', 'b3@L30', 'cd'],
        ['borrow_elem_vec_of_refs_894', 'tags@L26', 'cd'],
        ['shapes/cr_n17b_slice_letelse', 'v@b5_p2@L13', 'ccdccd'],
    ]) {
        const svg = JSON.parse(inflateSync(readFileSync(join(root, file + '.rs.z')))).timeline_panel;
        const bad = file === 'advanced_deref2' ?
            ['loan', 'issue', 'end', 'index', 'binding', 'site', 'line', 'hash', 'leg',
                'missing', 'anchor', 'count', 'dot', 'call', 'parent', 'geometry', 'off', 'no loan'] :
            file === 'struct_literal_moves_1143' ? ['body', 'arrow', 'field site'] :
            file === 'borrow_elem_vec_of_refs_894' ? ['projection', 'index site'] :
            file === 'return_nested_place' ?
                ['missing', 'anchor', 'count', 'dot', 'call', 'sparse', 'geometry', 'off'] :
            file === 'vfix5_chain_operand_conditions' ? ['sparse'] : [];
        for (const attr of ['data-tooltip-text', 'data-tooltip-brief']) {
            for (const mutation of ['positive', ...bad]) {
                const args = [svg, id, attr, mutation].map(x => JSON.stringify(x)).join(',');
                const [initial, after, twice] = await evaluate('shared(' + args + ')');
                const label = [file, id, attr, mutation].join(' ');
                assert.deepEqual(twice, after, label);
                if (file === 'return_nested_place' && mutation === 'positive') {
                    // The successful IndexMut precedes the field borrow.
                    // StorageDead on its holder does not kill the return.
                    for (const words of after) {
                        for (const term of ['*ps', 'mutable reference to ps[0].x',
                            'indexing', 'a reborrow', 'through the temporary', 'before return'])
                            assert(words.includes(term), label + ' missing ' + term);
                        for (const term of ['borrow ends', 'may now use', 'ps[1]', 'ps[0].y'])
                            assert(!words.includes(term), label + ' unexpected ' + term);
                    }
                }
                if (['off', 'geometry', 'binding', 'line', 'hash', 'leg'].includes(mutation)) {
                    // A different binding, column, leg or source row
                    // invalidates even the unordered union.
                    assert.notEqual(initial[0], initial[1], label);
                    assert.deepEqual(after, initial, label);
                } else {
                    const [d, c] = initial.map(x => x.split(/(?<=\.) /));
                    // iter is already spoken on the dot before len.
                    if (file === 'call_in_iter_loop') assert.equal(c.shift(), d[0]);
                    const seq = mutation === 'positive' ? order : 'd'.repeat(d.length) + 'c'.repeat(c.length);
                    const expected = Array.from(seq, x => (x === 'c' ? c : d).shift());
                    assert(expected.every(Boolean) && !c.length && !d.length, label);
                    assert.deepEqual(after, [expected.join(' '), expected.join(' ')], label);
                }
                count++;
            }
        }
    }
});
console.log(count + ' shared call order cases passed');
