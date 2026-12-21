/* --------------------- SIMPLE DRIVER --------------------- */
function helpers(classname) {
    // create tooltip element before #page-wrapper
    let page = document.querySelector('#page-wrapper');
    let tooltip = document.getElementById('svg_tooltip');
    if (!tooltip) {
        tooltip = document.createElement('p');
        tooltip.id = 'svg_tooltip';
        tooltip.style.cssText = "position: absolute; padding: 0.5em; font-size: 0.75em; border-radius: 8px;" +
                                "font-family: 'Trebuchet MS', Helvetica, sans-serif;" +
                                "background: rgb(70, 70, 70, 0.6); color: white; z-index: 100; display: none;" +
                                "max-width: 360px; overflow-wrap: break-word;";
        page.parentNode.insertBefore(tooltip, page);
    }

    displayFn(classname);
    displayTooltip(tooltip, classname);
}

/* --------------------- FUNCTION HIGHLIGHT --------------------- */

// change function name color on hover
function displayFn(classname) {
    // get svg elements
    let vis_num = document.getElementsByClassName(classname);
    let code_obj = vis_num[0];
    let tl_obj = vis_num[1];
    let c_svg = code_obj.contentDocument.firstChild;
    let tl_svg = tl_obj.contentDocument.firstChild
    // get elements that will trigger function
    let triggers = tl_svg.getElementsByClassName('fn-trigger');
    var functions = c_svg.getElementsByClassName('fn');
    
    for (let i = 0; i < triggers.length; i++) {
        triggers[i].addEventListener('mouseover', showFn);
        triggers[i].addEventListener('mouseout', hideFn);
    }
    
    function showFn(evt) {
        // get target attributes
        let evt_hash = evt.target.dataset.hash;

        for (let i = 0; i < functions.length; i++) {
            // if hashes match, temporarily change color
            if (functions[i].getAttribute('hash') === evt_hash) {
                functions[i].dataset.hash = evt_hash;
            }
        }
    }

    function hideFn() {
        // reset to hash 0, styling to black on mouseout
        for (let i = 0; i < functions.length; i++) {
            functions[i].dataset.hash = 0;
        }
    }
}

/* --------------------- SVG CODE-RELATED FUNCTIONS --------------------- */

// resize code block to fit comments
function sizeToFit(object) {
    // Case for Chrome loading
    if (navigator.userAgent.indexOf("Chrome") !== -1) {
        object.addEventListener('load', function() {
            let svg_doc = object.contentDocument;
            let code_width = svg_doc.getElementById('code').getBBox().width;
            let new_width = Math.max(code_width + 30, 400);
            svg_doc.firstChild.setAttribute('width', new_width + 'px');
        }, {once: true});
    }
    else {
        if (object.contentDocument.readyState === "complete") {
            let svg_doc = object.contentDocument;
            let code_width = svg_doc.getElementById('code').getBBox().width;
            let new_width = Math.max(code_width + 30, 400);
            svg_doc.firstChild.setAttribute('width', new_width + 'px');
        }
    }
}

/* --------------------- TOOLTIP-RELATED FUNCTIONS --------------------- */

// change tooltip text on hover
// A call glyph can cover most of its dot in Chromium, even with
// pointer-events="visibleStroke". The two parts are one hover target.
// Keep the serialized proof ranges local to their original marks. Only
// compose the displayed strings in the viewer, for both reading styles.
function bindSharedDotTooltips(svg) {
    if (!svg.querySelector('[data-rv-proofs]') || svg.hasAttribute('data-rv-hovers-bound')) return;
    // A zoom or a collapsed host can put every mark on one screen
    // pixel. Compare centres in drawing units. If the transform is
    // singular, leave both the original words and the binding flag
    // alone so the next layout can bind them.
    const invertible = m => m && ['a','b','c','d','e','f'].every(k => Number.isFinite(m[k])) &&
        m.a * m.d !== m.b * m.c;
    const screen = svg.getScreenCTM();
    if (!invertible(screen)) return;
    const local = screen.inverse();
    if (!invertible(local)) return;
    const groups = new Map();
    for (const mark of svg.querySelectorAll('[data-rv-kind="dot"], [data-rv-kind="call"]')) {
        const call = mark.getAttribute('data-rv-kind') === 'call';
        const shape = call ? 'use' : 'circle';
        const el = mark.matches(shape) ? mark : mark.querySelector(shape);
        if (!el) continue;
        const x = (call ? el.x : el.cx).baseVal.value;
        const y = (call ? el.y : el.cy).baseVal.value;
        const matrix = el.getScreenCTM();
        if (!invertible(matrix)) return;
        const pt = new DOMPoint(x, y).matrixTransform(matrix);
        const centre = new DOMPoint(x, y).matrixTransform(local.multiply(matrix));
        if (![centre.x, centre.y].every(Number.isFinite)) return;
        const key = centre.x.toFixed(3) + ',' + centre.y.toFixed(3);
        if (!groups.has(key)) groups.set(key, {calls: [], dots: [], centre: pt});
        const group = groups.get(key);
        (call ? group.calls : group.dots).push(mark);
    }
    // A raised glyph can also cover a dot on the preceding
    // row. Keep their facts separate. Give the visible dot the
    // foreground at the intersection, leaving both centres in place.
    for (const {calls, dots} of groups.values()) {
        if (dots.length) continue;
        for (const call of calls) {
            if (!call.matches('use')) continue;
            const box = call.getBoundingClientRect();
            const origin = new DOMPoint(call.x.baseVal.value, call.y.baseVal.value)
                .matrixTransform(call.getScreenCTM());
            for (const {dots: neighbours, centre} of groups.values()) {
                for (const dot of neighbours) {
                    if (dot.parentNode !== call.parentNode || !dot.hasAttribute('data-rv-proofs')) continue;
                    if (box.top <= centre.y && centre.y < origin.y &&
                        box.left <= centre.x && centre.x <= box.right) dot.before(call);
                }
            }
        }
    }
    for (const {calls, dots} of groups.values()) {
        if (!dots.length || calls.length + dots.length < 2) continue;
        // Two adjacent functions can end and start on one physical
        // row. A branch join can also occupy the next row's centre.
        // Keep each binding's words on its own mark. Let a transparent
        // tooltip layer pass the pointer through to the populated one.
        const marks = calls.concat(dots);
        if (marks.some(mark =>
            ['data-hash', 'data-rv-var', 'data-rv-leg', 'data-rv-line'].some(key =>
                mark.getAttribute(key) !== dots[0].getAttribute(key)))) {
            if (calls.length) continue;
            const populated = dots.filter(dot => dot.getAttribute('data-tooltip-text') &&
                dot.getAttribute('data-tooltip-brief') && dot.hasAttribute('data-rv-proofs'));
            if (populated.length === 1) {
                for (const dot of dots) {
                    if (dot.hasAttribute('data-rv-proofs') || dot.getAttribute('data-tooltip-text') ||
                        dot.getAttribute('data-tooltip-brief')) continue;
                    for (const el of [dot, ...dot.querySelectorAll('*')]) el.style.pointerEvents = 'none';
                    // A later column's stroke can also cover the
                    // centre. Raise just the speaking dot, never
                    // the enclosing timelines or labels.
                    const front = populated[0];
                    if (front.getAttribute('data-hash') === dot.getAttribute('data-hash') ||
                        !(front.compareDocumentPosition(dot) & Node.DOCUMENT_POSITION_FOLLOWING)) continue;
                    let layer = dot.parentNode;
                    while (layer && !layer.contains(front)) layer = layer.parentNode;
                    const a = front.parentNode.getScreenCTM?.(), b = layer?.getScreenCTM?.();
                    if (a && b && ['a', 'b', 'c', 'd', 'e', 'f'].every(k => a[k] === b[k])) {
                        layer.append(front);
                    }
                }
            }
            continue;
        }
        for (const attr of ['data-tooltip-text', 'data-tooltip-brief']) {
            // A short call sentence can be the beginning of the
            // dot's complete loan interval. Compare whole clauses
            // including the path. Keep unrelated clauses and repeated
            // operands within one mark intact.
            const sentences = t => t.split(/(?<=\.)\s+|\n+/).filter(Boolean);
            const parts = group => [...new Set(group.map(m => m.getAttribute(attr)).filter(Boolean))];
            const dotText = parts(dots);
            const spoken = dotText.flatMap(sentences);
            // A Brief call may omit the mut requirement, the end of
            // the interval, or both. Require identical path, exact
            // argument, issuing operation and source sites. A claim
            // about the end additionally needs that loan's end.
            const tokens = (m, key) => (m.getAttribute(key) || '').split(' ').filter(Boolean);
            const withinInterval = s => {
                const pattern = s.match(/^(.*?)(e?print(?:ln)?!) borrows (\S+) immutably( for formatting)?\.$/);
                if (!pattern && (attr !== 'data-tooltip-brief' || !s.endsWith('.') ||
                    !/\b[Mm]utable borrow of /.test(s))) return false;
                const stem = s.slice(0, -1);
                const copies = calls.filter(m => m.getAttribute(attr) === s);
                return copies.length > 0 && copies.every(call => {
                    const sites = tokens(call, 'data-rv-from-site');
                    const loans = tokens(call, 'data-rv-effect').filter(t => /^Borrow@bb\d+\[\d+\]\/loan\d+$/.test(t));
                    const source = call.getAttribute('data-rv-var');
                    if (!sites.length || loans.length !== 1 || !source ||
                        !call.hasAttribute('data-rv-proofs')) return false;
                    const loan = loans[0].split('/')[1];
                    const label = call.getAttribute('data-rv-label') || source;
                    const root = label.split('.')[0];
                    const requirement = stem + ' (requires mut on ' + root + ')';
                    return dots.some(dot => {
                        if (!dot.hasAttribute('data-rv-proofs') ||
                            source !== dot.getAttribute('data-rv-var') ||
                            label !== (dot.getAttribute('data-rv-label') || source)) return false;
                        const evidence = tokens(dot, 'data-rv-site');
                        const effects = tokens(dot, 'data-rv-effect');
                        if (!sites.every(site => evidence.includes(site)) ||
                            !effects.includes(loans[0])) return false;
                        const words = sentences(dot.getAttribute(attr) || '');
                        // A pattern reference can be used for formatting
                        // on its definition row. Its path heading scopes
                        // both sentences on the dot but only one on the
                        // call. Require the same issue and the whole pair.
                        if (pattern) {
                            const [, prefix, macro, holder, purpose] = pattern;
                            const full = attr === 'data-tooltip-text';
                            return holder === label && !!purpose === full &&
                                words[0]?.startsWith(prefix + holder + ' holds an immutable reference to ') &&
                                words[1] === s.slice(prefix.length) &&
                                words[2] === (full ? 'This is the last' : 'Last') + ' direct use of ' + holder + '.' &&
                                words[3] === 'Both borrows end when ' + macro + ' returns.' &&
                                effects.some(t => t.startsWith('BorrowEnd@') && t.endsWith('/' + loan));
                        }
                        const subject = stem.match(/\b[Mm]utable borrow of (.+?) for /);
                        const argument = subject && subject[1] === label &&
                            !stem.includes(' (requires mut on ');
                        if (argument && words.includes(requirement + '.')) return true;
                        return (words.includes(stem + ' until return.') ||
                                (argument && words.includes(requirement + ' until return.'))) &&
                            effects.some(t => t.startsWith('BorrowEnd@') && t.endsWith('/' + loan));
                    });
                });
            };
            const repeated = s => spoken.some(t => {
                if (s === t) return true;
                if (!s.endsWith('.') || !s.includes(' borrows ')) return false;
                const stem = s.slice(0, -1);
                return t.startsWith(stem + ' (requires mut on ') || t.startsWith(stem + ' until the call returns.');
            });
            const extra = parts(calls).filter(t => !withinInterval(t))
                .map(t => sentences(t).filter(s => !repeated(s)).join(' ')).filter(Boolean);
            // A pure end dot and its call share a hover. Read the
            // borrow before the end. Keep the existing order for a
            // choice, an additional issue or an unrelated statement.
            const startFirst = () => {
                if (dots.length !== 1 || calls.length !== 1 || spoken.length !== 1 ||
                    extra.length !== 1 || extra[0] !== calls[0].getAttribute(attr)) return false;
                const dot = dots[0], call = calls[0];
                const label = dot.getAttribute('data-rv-label') || dot.getAttribute('data-rv-var');
                const index = dot.getAttribute('data-rv-loan');
                if (!label || !/^\d+$/.test(index) ||
                    ![dot, call].every(m => m.hasAttribute('data-rv-proofs') &&
                        m.getAttribute('data-rv-loan') === index &&
                        m.getAttribute('data-rv-var') === dot.getAttribute('data-rv-var') &&
                        (m.getAttribute('data-rv-label') || m.getAttribute('data-rv-var')) === label))
                    return false;
                const sites = tokens(call, 'data-rv-from-site');
                const onDot = tokens(dot, 'data-rv-site');
                const effects = tokens(dot, 'data-rv-effect');
                const issues = tokens(call, 'data-rv-effect').filter(e => e.includes('/loan'));
                if (!sites.length || !sites.every(s => onDot.includes(s)) ||
                    issues.length !== 1 || !/^Borrow@bb\d+\[\d+\]\/loan\d+$/.test(issues[0]) ||
                    !issues[0].endsWith('/loan' + index) || effects.length !== 2 ||
                    !effects.includes(issues[0]) || !effects.some(e => e.startsWith('BorrowEnd@') &&
                        e.endsWith('/loan' + index))) return false;
                const action = sentences(extra[0]);
                // A conditional call can share the same path heading
                // with its release. Require both full headings, a single
                // reborrow and its return from the very same call.
                const path = spoken[0].match(/^((?:When .+|On this path), )the immutable borrow of /)?.[1];
                const brief = attr === 'data-tooltip-brief';
                if (path) {
                    const reborrow = path + (brief ? 'immutable borrow of ' + label + ', then reborrow for ' :
                        'Rust borrows ' + label + ' immutably, then reborrows it for ');
                    if (action.length !== 1 || !action[0].startsWith(reborrow)) return false;
                    const target = action[0].slice(reborrow.length).match(/^\S+ in (\S+)\.$/);
                    return !!target && spoken[0] === path + 'the immutable borrow of ' + label +
                        (brief ? ' ends on return from ' + target[1] + '.' : ' ends when ' + target[1] + ' returns.');
                }
                const end = 'The immutable borrow of ' + label + ' ends ';
                if (!spoken[0].startsWith(end) || action.length > 2) return false;
                const first = brief ? 'Immutable borrow of ' + label + ', then reborrow for ' :
                    'Rust borrows ' + label + ' immutably, then reborrows it for ';
                if (action[0].startsWith(first)) {
                    return action.length === 1 || (action[0] === first + 'the conversion.' &&
                        action[1] === (brief ? 'Reborrow of ' + label + '’s contents as &amp;str for +.' :
                            '+ receives a reborrow of ' + label + '’s contents as &amp;str.'));
                }
                const relay = action[1]?.match(/^(\w+)’s result goes to \w+\.$/);
                return !!relay && action[0] === (brief ?
                    'Immutable borrow of ' + label + ' for ' + relay[1] + '.' :
                    relay[1] + ' borrows ' + label + ' immutably.');
            };
            // The compiler can place a call before a particular proof on
            // its dot. Keep any preceding assignment, as well as the
            // original ranges in both marks. The offsets count UTF-8
            // bytes before the extra XML escaping used for the tooltip.
            const orderedCall = () => {
                if (dots.length !== 1 || calls.length !== 1 || extra.length !== 1) return;
                const dot = dots[0], call = calls[0];
                const plan = tokens(call, 'data-rv-before');
                const before = plan.filter(x => /^(?:a)?\d+$/.test(x));
                // A final transfer can be anchored immediately after
                // the last proof, beyond the paired loan's release.
                const after = before[1]?.match(/^a(\d+)$/)?.[1];
                if (before.some(x => x.startsWith('a')) &&
                    (!after || before.length !== 2 || before[0].startsWith('a'))) return;
                if (!before.length || dot.parentNode !== call.parentNode ||
                    !['data-hash', 'data-rv-var', 'data-rv-line'].every(k =>
                        dot.hasAttribute(k) && dot.getAttribute(k) === call.getAttribute(k))) return;
                const sites = tokens(call, 'data-rv-from-site'), onDot = tokens(dot, 'data-rv-site');
                const group = plan[plan.length - 1].match(/^@(\d+)$/);
                if (group) {
                    const arrows = tokens(call, 'data-rv-mark');
                    if (call.hasAttribute('data-rv-from-site') || !arrows.length ||
                        arrows.some(a => !a.startsWith('k=arrow;b=' + group[1] + ';')) ||
                        onDot.some(s => !s.startsWith(group[1] + ':'))) return;
                } else if (sites.length > 1 && sites.some(s => !onDot.includes(s))) {
                    // An index operation can have a second source site.
                    // Require the complete list carried by the proof
                    // and a matching anchor on this dot.
                    if (!sites.some(s => onDot.includes(s))) return;
                } else if (!sites.length || sites.some(s => !onDot.includes(s))) return;
                const effects = tokens(dot, 'data-rv-effect');
                const indices = tokens(dot, 'data-rv-loan');
                const issued = tokens(call, 'data-rv-effect').filter(e => e.includes('/loan'));
                const loans = tokens(call, 'data-rv-loan');
                const unpainted = loans.filter(i => !effects.some(e =>
                    e.startsWith('BorrowEnd@') && e.endsWith('/loan' + i)));
                const expected = before.concat(unpainted.map(i => '-' + i));
                if (group) expected.push(group[0]);
                else if (sites.some(s => !onDot.includes(s))) expected.push(...sites.map(s => '+' + s));
                if (plan.join(' ') !== expected.join(' ') || !loans.length ||
                    loans.length !== issued.length || issued.some(e => {
                    const issue = e.match(/^Borrow@bb\d+\[\d+\]\/loan(\d+)$/);
                    return !issue || !effects.includes(e) || !indices.includes(issue[1]) ||
                        !loans.includes(issue[1]);
                })) return;
                const decoder = new TextDecoder('utf-8', {fatal: true});
                const encoder = new TextEncoder();
                const xml = {'&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;'};
                const unquote = {'&amp;': '&', '&lt;': '<', '&gt;': '>', '&quot;': '"'};
                const pieces = m => {
                    const raw = m.getAttribute(attr) || '';
                    const bytes = encoder.encode(raw.replace(/&(?:amp|lt|gt|quot);/g, t => unquote[t]));
                    let cursor = 0;
                    const list = [];
                    for (const entry of tokens(m, 'data-rv-proofs')) {
                        const p = entry.match(/^(\d+):(\d+)-(\d+):(\d+)-(\d+)$/);
                        if (!p) return;
                        const i = attr === 'data-tooltip-text' ? 2 : 4;
                        const a = +p[i], z = +p[i + 1];
                        if (a !== cursor || z <= a || z > bytes.length) return;
                        let s;
                        try {
                            s = decoder.decode(bytes.subarray(a, z));
                        } catch {
                            return;
                        }
                        list.push([p[1], s.replace(/[&<>"]/g, t => xml[t])]);
                        cursor = z + 1;
                    }
                    if (cursor === bytes.length + 1 && list.map(x => x[1]).join(' ') === raw) return list;
                };
                const body = pieces(dot), actions = pieces(call);
                if (!body || actions?.length !== before.length) return;
                // Keep the existing duplicate suppression. It can hide
                // an earlier relay which the dot already describes.
                const inserts = actions.map(([, s]) =>
                    sentences(s).filter(x => !repeated(x)).join(' '));
                if (inserts.filter(Boolean).join(' ') !== extra[0]) return;
                const merged = [];
                let cursor = 0;
                for (const [id, text] of body) {
                    while (cursor < before.length && before[cursor] === id) {
                        if (inserts[cursor]) merged.push(inserts[cursor]);
                        cursor++;
                    }
                    merged.push(text);
                }
                if (after && body[body.length - 1]?.[0] === after && cursor === 1) {
                    if (inserts[cursor]) merged.push(inserts[cursor]);
                    cursor++;
                }
                if (cursor === before.length) return merged.join(' ');
            };
            const unique = [...new Set(startFirst() ? [...extra, ...dotText] : [...dotText, ...extra])];
            if (!unique.length) continue;
            const joined = orderedCall() || unique.join(' ');
            for (const m of marks) {
                m.setAttribute(attr, joined);
                m.classList.add('tooltip-trigger');
            }
        }
    }
    svg.setAttribute('data-rv-hovers-bound', 'true');
}

function displayTooltip(tooltip, classname) {
    // get svg elements
    let tl_obj = document.getElementsByClassName(classname)[1];
    let tl_svg = tl_obj.contentDocument.firstChild
    // get elements that will trigger function
    bindSharedDotTooltips(tl_svg);
    let triggers = tl_svg.getElementsByClassName('tooltip-trigger');

    // track time
    var time_start = null;

    for (let i = 0; i < triggers.length; i++) {
        // prevent adding duplicate listeners
        if (triggers[i].classList.contains('listener')) break;
        else triggers[i].classList.add('listener');

        triggers[i].addEventListener('mousemove', showTooltip);
        triggers[i].addEventListener('mouseleave', hideTooltip);
        triggers[i].addEventListener('mouseenter', insertUnderline);
    }
    
    function showTooltip(e) {
        // only set time once, prevent from changing every time mouse moves
        if (!time_start) time_start = Date.now();

        let mouse = mousePos(e, tl_obj);
        tooltip.style.transform = "translate(" + mouse.x + "px, " + mouse.y + "px)";
        tooltip.style.display = "block";
        
        let text = e.currentTarget.getAttributeNS(null, "data-tooltip-text");
        tooltip.innerHTML = text;
    }

    function hideTooltip(e) {
        tooltip.style.display = 'none';
        tooltip.innerHTML = '';

        // Telemetry hook, a no-op by default. RustViz 1 sent every hover
        // to Google Analytics here; that is gone. Only a page that loads
        // rv-telemetry.js (it is loaded only when a telemetry endpoint is
        // configured) defines window.rvTelemetry; it gets the hovered
        // element and when the hover started and ended.
        if (window.rvTelemetry && typeof window.rvTelemetry.tooltipHover === 'function') {
            window.rvTelemetry.tooltipHover(classname, e.currentTarget, time_start, Date.now());
        }
        time_start = null; // reset

        removeUnderline(e, classname);
    }

    /* ---- SHOW RELEVANT LINES ---- */
    function insertUnderline(e) {
        let doc = document.getElementsByClassName(classname + ' code_panel')[0].contentDocument; //code_panel
        let begin = 0, end = 0;
        if (e.currentTarget.tagName === 'path') {
            let arr = e.currentTarget.getAttribute('d').split(' ');
            if (e.currentTarget.parentNode.id === 'ref_line') {
                begin = parseInt(arr[2]);
                end = parseInt(begin) + 2*parseInt(arr[5]) + parseInt(arr[7]) + 5; // + 5 to include last line
            }
            else {
                let y1 = parseInt(arr[1].split(',')[1]);
                let y2 = parseInt(arr[3].split(',')[1]);
                begin = Math.min(y1, y2);
                end = Math.max(y1, y2);
            }
        }
        else if (e.currentTarget.tagName === 'line') {
            let y1 = e.currentTarget.getAttribute('y1');
            let y2 = e.currentTarget.getAttribute('y2');
            begin = Math.min(y1, y2);
            end = Math.max(y1, y2);
        }
        else {
            let pos;
            if (e.currentTarget.tagName === 'circle') {
                begin = end = parseInt(e.currentTarget.getAttribute('cy')) + 5;
            }
            else if (e.currentTarget.tagName === 'use') {
                begin = end = parseInt(e.currentTarget.getAttribute('y')) + 5;
            }
            else if (e.currentTarget.tagName === 'g') {
                // A group: a drop dot (circle + triangle), a merged call dot,
                // or an arrow (shaft + head). It has no y attribute of its
                // own: use its circle's centre, else the arrow's first point,
                // else (a hop arrow's path) the lines its box spans.
                let c = e.currentTarget.querySelector('circle');
                let pl = e.currentTarget.querySelector('polyline');
                if (c) {
                    begin = end = parseInt(c.getAttribute('cy')) + 5;
                } else if (pl) {
                    let arr = pl.getAttribute('points').split(' ');
                    begin = end = parseInt(arr[1]) + 5;
                } else {
                    let bb = e.currentTarget.getBBox();
                    begin = bb.y;
                    end = bb.y + bb.height + 5;
                }
            }
            else if (e.currentTarget.tagName === 'polyline') {
                let arr = e.currentTarget.getAttribute('points').split(' ');
                begin = end = parseInt(arr[1]) + 5;
            }
            else { // e.currentTarget.tagName === 'text'
                begin = end = parseInt(e.currentTarget.getAttribute('y'));
            }
        }

        // add underlining to every relevant line
        let lines = doc.getElementById('code').children;
        let len = lines.length; // prevent len from changing
        for (let i=0; i<len; ++i) {
            let ly = parseInt(lines[i].getAttribute('y'));
            if (ly >= begin && ly <= end) { // only underline relevant code
                // One SVG line across the code line's measured box (was a row of '_'
                // sized by assuming 8px per character, which fell short).
                let box = lines[i].getBBox();
                let emph = doc.createElementNS('http://www.w3.org/2000/svg', 'line');
                emph.setAttribute('class', 'code emph');
                emph.setAttribute('x1', box.x);
                emph.setAttribute('x2', box.x + box.width);
                emph.setAttribute('y1', ly + 4);
                emph.setAttribute('y2', ly + 4);
                emph.setAttribute('stroke', 'currentColor');
                emph.setAttribute('stroke-width', '1');
                doc.getElementById('code').appendChild(emph);
            }
        }
    }
}

// track mouse movement
function mousePos(evt, obj) {
    let x_pos = evt.clientX + obj.getBoundingClientRect().x + 15; // offset from svg start + svg offset
    let y_pos = evt.clientY + obj.getBoundingClientRect().y + window.scrollY + 45; // baseline hanging

    return {
        //object
        x: Math.round(x_pos),
        y: Math.round(y_pos)
    };
}

function removeUnderline(e, classname) {
    let doc = document.getElementsByClassName(classname + ' code_panel')[0].contentDocument; //code_panel
    let arr = doc.getElementsByClassName('emph');
    for (let i = arr.length-1; i >= 0; --i) {
        arr[i].remove();
    }
}

/* --------------- TOGGLE ALL SVGS --------------- */
function toggleAll(turn_on) {
    let evt = new MouseEvent("click", {
      bubbles: true,
      cancelable: true,
      view: window
    });

    let arr = document.getElementsByClassName('toggle-button');
    for (const obj of arr) {
        if (turn_on && obj.classList.contains('fa-toggle-off')) {
            obj.dispatchEvent(evt);
        }
        else if (!turn_on && obj.classList.contains('fa-toggle-on')) {
            obj.dispatchEvent(evt);
        }
    }
}

/* --------------- TOGGLE ALL STRUCTS --------------- */
function toggleStruct(turn_on) {
    var evt = new MouseEvent("click", {
      bubbles: true,
      cancelable: true,
      view: window
    });

    var arr = document.getElementsByClassName('non-struct');
    for (const obj of arr) {
        if (turn_on && obj.classList.contains('fa-toggle-off')) {
            obj.dispatchEvent(evt);
        }
        else if (!turn_on && obj.classList.contains('fa-toggle-on')) {
            obj.dispatchEvent(evt);
        }
    }
}

/*window.onload = function () {
    var correct_doc = (document.getElementsByClassName('active')[0].attributes.href.value === 'ch04-01-what-is-ownership.html'
            || document.getElementsByClassName('active')[0].attributes.href.value === 'ch04-02-references-and-borrowing.html');

    if (correct_doc) {
        let top_btns = document.getElementsByClassName('left-buttons');

        var eye = document.getElementById('viz-toggle');
        var struct_eye = document.getElementById('viz-struct-toggle')

        if (!eye) {
            eye = document.createElement('button');
            eye.id = 'viz-toggle';
            eye.className = 'icon-button fa fa-eye';
            eye.title = 'Toggle all visualizations';
            top_btns[0].insertBefore(eye, top_btns[0].lastElementChild);
        }

        eye.addEventListener('click', function (e) {
            if (e.currentTarget.classList.contains('fa-eye')) {
                // on button click, show all visualizations
                e.currentTarget.classList.remove('fa-eye');
                e.currentTarget.classList.add('fa-eye-slash');

                toggleAll(true);
            } else if (e.currentTarget.classList.contains('fa-eye-slash')) {
                // on button click, hide all visualizations
                e.currentTarget.classList.remove('fa-eye-slash');
                e.currentTarget.classList.add('fa-eye');

                toggleAll(false);
            }
        });
    }
};*/
